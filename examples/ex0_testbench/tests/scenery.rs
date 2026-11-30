//! Tests for `xplmwrap_scenery` (terrain probes, magnetic variation, object loading and the
//! library).

use std::cell::RefCell;
use std::rc::Rc;
use std::task::Poll;

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, TestCase, TestResult};

/// A stock object file, in every X-Plane 12 install (relative to the X-Plane folder).
pub const STOCK_OBJECT: &str = "Resources/default scenery/900 roads/ramp_pylon.obj";
/// A stock library path, exported by the default scenery.
const STOCK_LIBRARY_PATH: &str = "lib/airport/Ramp_Equipment/Chocks_1.obj";
/// A path that doesn't exist.
const MISSING_OBJECT: &str = "Resources/plugins/xplm_oxide_testbench_missing.obj";

pub fn cases() -> Vec<TestCase> {
    cases!("scenery":
        probe_hits_terrain_below_aircraft,
        magnetic_conversion_round_trips,
        magnetic_variation_at_ksea_is_plausible,
        stock_object_loads,
        missing_object_is_an_error,
        object_path_with_nul_is_an_error,
        library_lookup_finds_stock_object,
        unknown_library_path_finds_nothing,
        async_load_delivers_object async(10),
        async_load_of_missing_object_delivers_error async(10),
    )
}

fn probe_hits_terrain_below_aircraft() -> TestResult {
    let read = |name: &str| -> Result<f64, String> {
        DataRefDouble::find(name)
            .map(|dataref| dataref.get())
            .map_err(|err| format!("{name}: {err}"))
    };
    let (x, y, z) = (
        read("sim/flightmodel/position/local_x")?,
        read("sim/flightmodel/position/local_y")?,
        read("sim/flightmodel/position/local_z")?,
    );

    // The probe API takes f32 local coordinates, and Rust has no lossy f64-to-f32 conversion
    // without `as`. Local coordinates near the aircraft keep about 1 cm precision in f32.
    #[expect(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        reason = "probe_terrain takes f32 local coordinates"
    )]
    let (x, y, z) = (x as f32, y as f32, z as f32);

    let probe = check_ok!(create_probe(ProbeType::ProbeY));
    let hit = probe_terrain(&probe, x, y, z)
        .map_err(|err| format!("probe did not hit terrain: {err}"))?;

    // The aircraft is on or above the ground, so the terrain is at or below it (1 m tolerance).
    check!(
        hit.loc_y <= y + 1.0,
        "terrain y {} is above aircraft y {y}",
        hit.loc_y
    );

    // The same probe can be reused (it used to be destroyed after one query).
    let _ = check_ok!(probe_terrain(&probe, x, y, z));
    Ok(())
}

fn magnetic_conversion_round_trips() -> TestResult {
    let magnetic = degrees_true_to_magnetic(90.0);
    let back = degrees_magnetic_to_true(magnetic);
    check!(
        (back - 90.0).abs() < 0.01,
        "90° true -> {magnetic}° magnetic -> {back}° true"
    );
    Ok(())
}

fn magnetic_variation_at_ksea_is_plausible() -> TestResult {
    // Seattle's declination is roughly 15° east; the sign convention is X-Plane's.
    let variation = get_magnetic_variation(47.449, -122.309);
    check!(
        (10.0..=20.0).contains(&variation.abs()),
        "variation at KSEA is {variation}°"
    );
    Ok(())
}

fn stock_object_loads() -> TestResult {
    let object = check_ok!(load_object(STOCK_OBJECT));
    check_eq!(object.path(), STOCK_OBJECT);
    check!(
        !object.as_raw().is_null(),
        "loaded object has a null handle"
    );
    Ok(()) // dropping `object` unloads it
}

fn missing_object_is_an_error() -> TestResult {
    check_eq!(
        load_object(MISSING_OBJECT).err(),
        Some(LoadObjectError::LoadFailed)
    );
    Ok(())
}

fn object_path_with_nul_is_an_error() -> TestResult {
    check_eq!(
        load_object("Resources/bad\0path.obj").err(),
        Some(LoadObjectError::PathContainsNul)
    );
    Ok(())
}

/// The aircraft's latitude and longitude, as `f32` for `lookup_objects`.
fn aircraft_lat_lon() -> Result<(f32, f32), String> {
    let read = |name: &str| -> Result<f64, String> {
        DataRefDouble::find(name)
            .map(|dataref| dataref.get())
            .map_err(|err| format!("{name}: {err}"))
    };
    let (lat, lon) = (
        read("sim/flightmodel/position/latitude")?,
        read("sim/flightmodel/position/longitude")?,
    );
    // `lookup_objects` takes f32 degrees, like the SDK; that's about 1 m of precision.
    #[expect(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        reason = "XPLMLookupObjects takes f32 degrees"
    )]
    Ok((lat as f32, lon as f32))
}

fn library_lookup_finds_stock_object() -> TestResult {
    let (lat, lon) = aircraft_lat_lon()?;
    let paths = check_ok!(lookup_objects(STOCK_LIBRARY_PATH, lat, lon));
    check!(!paths.is_empty(), "{STOCK_LIBRARY_PATH} matched no objects");
    // Each result is a real file path, relative to the X-Plane folder, that loads.
    for path in &paths {
        let is_obj = std::path::Path::new(path)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("obj"));
        check!(is_obj, "unexpected library result {path}");
        // Loaded, then unloaded at once: only checks the path loads.
        let _ = check_ok!(load_object(path));
    }
    Ok(())
}

fn unknown_library_path_finds_nothing() -> TestResult {
    let (lat, lon) = aircraft_lat_lon()?;
    let paths = check_ok!(lookup_objects(
        "lib/xplm_oxide/testbench/no_such_object.obj",
        lat,
        lon
    ));
    check!(
        paths.is_empty(),
        "an unknown library path matched {paths:?}"
    );
    Ok(())
}

/// Waits for a `load_object_async` callback; `expect_object` says whether it should succeed.
struct AsyncLoad {
    /// Set by the callback: `Ok(path)` for a loaded object, or the error.
    result: Rc<RefCell<Option<Result<String, LoadObjectError>>>>,
    expect_object: bool,
}

fn start_async_load(path: &str, expect_object: bool) -> Result<Box<dyn AsyncTest>, String> {
    let result = Rc::new(RefCell::new(None));
    let callback_result = Rc::clone(&result);
    check_ok!(load_object_async(path, move |loaded| {
        // Record the outcome; the `ObjectRef` is dropped (unloaded) here.
        let outcome = loaded.map(|object| object.path().to_owned());
        *callback_result.borrow_mut() = Some(outcome);
    }));
    Ok(Box::new(AsyncLoad {
        result,
        expect_object,
    }))
}

fn async_load_delivers_object() -> Result<Box<dyn AsyncTest>, String> {
    start_async_load(STOCK_OBJECT, true)
}

fn async_load_of_missing_object_delivers_error() -> Result<Box<dyn AsyncTest>, String> {
    start_async_load(MISSING_OBJECT, false)
}

impl AsyncTest for AsyncLoad {
    fn poll(&mut self) -> Poll<TestResult> {
        let Some(outcome) = self.result.borrow_mut().take() else {
            return Poll::Pending;
        };
        Poll::Ready(match (outcome, self.expect_object) {
            (Ok(path), true) if path == STOCK_OBJECT => Ok(()),
            (Err(LoadObjectError::LoadFailed), false) => Ok(()),
            (other, _) => Err(format!("unexpected async load result: {other:?}")),
        })
    }

    fn progress(&self) -> Option<String> {
        Some("the async load callback hasn't run".to_owned())
    }
}
