//! Datarefs backed by closures: values computed when they're read, a setting that checks what's
//! written to it, read-only datarefs, a dataref with two types, an array and a string.
//!
//! Watch them in `DataRefTool` (search for `xplm_oxide/ex20`), and edit `brightness` there:
//!
//! | Dataref | Type | Comes from |
//! |---|---|---|
//! | `flight_time` | float, read-only | Seconds since the plugin started, computed on every read |
//! | `airspeed_kt` | int **and** float, read-only | The sim's true airspeed (m/s), converted to knots on every read |
//! | `brightness` | float, writable | A setting in the plugin struct, kept between 0 and 1 by its write closure |
//! | `last_altitudes_ft` | float array, read-only | The last 10 altitudes, one a second, stored by the flight loop |
//! | `status` | bytes, read-only | "climbing", "descending" or "level", stored by the flight loop |
//!
//! Every 10 seconds the plugin logs how many times `airspeed_kt` was read (`ex20:` lines in
//! `Log.txt`), to show how often X-Plane and other plugins read a dataref they're watching.
//!
//! # What it shows
//!
//! - **Computed when read:** `flight_time` and `airspeed_kt` read a sim dataref and do a little
//!   arithmetic in the closure: nanoseconds, so fine to do on every read.
//! - **Stored by the flight loop, returned by the closure:** `last_altitudes_ft` and `status`.
//!   Work that isn't cheap (keeping a history, building text) happens once a second in the flight
//!   loop; the closures only copy the result. This is the pattern to use: a dataref can be read
//!   many times a frame, at any moment (by other plugins, object animations, dataref tools).
//! - **Checked writes:** `brightness`'s write closure clamps the value and logs the change.
//! - **The plugin struct from a closure:** `brightness` lives in the plugin struct, reached with
//!   `read_float_plugin_fn` / `write_float_plugin_fn`. The other closures keep their state in an
//!   `Rc` they capture, so they never need the plugin struct.
//! - **Unregistering:** the `PublishedDataRef` handles are kept in the plugin struct; dropping them
//!   (in `plugin_stop`) unregisters the datarefs.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use xplm_oxide::prelude::*;

/// Where this example's datarefs live.
const PREFIX: &str = "xplm_oxide/ex20";

/// Knots per metre per second.
const KNOTS_PER_MPS: f32 = 1.943_844;
/// Feet per metre.
const FEET_PER_METRE: f64 = 3.280_84;
/// How many altitudes `last_altitudes_ft` keeps.
const ALTITUDE_HISTORY: usize = 10;
/// A vertical speed beyond this (feet per minute) counts as climbing or descending.
const LEVEL_FPM: f32 = 100.0;
/// How often the read count is logged, in flight loop runs (one a second).
const READ_LOG_EVERY: u32 = 10;

/// State the flight loop writes and the closures read: shared through an `Rc`, outside the plugin
/// struct, so the closures work whenever they're called.
#[derive(Debug, Default)]
struct Readings {
    /// The last `ALTITUDE_HISTORY` altitudes, oldest first.
    altitudes_ft: RefCell<VecDeque<f32>>,
    /// "climbing", "descending" or "level".
    status: RefCell<String>,
    /// Reads of `airspeed_kt` since the last log line.
    airspeed_reads: Cell<u32>,
}

/// The plugin's state.
#[xplm_plugin(
    name = "Closure Datarefs Example",
    signature = "com.innermarker.xplm-oxide.ex20_closure_datarefs",
    description = "Datarefs backed by closures, demonstrating xplm-oxide.",
    new = ClosureDatarefsExample::new,
)]
pub struct ClosureDatarefsExample {
    /// The `brightness` setting, written and read through its dataref.
    brightness: f32,
    /// The published datarefs; dropping them unregisters them.
    published: Vec<PublishedDataRef>,
    flight_loop: Option<FlightLoop>,
}

impl ClosureDatarefsExample {
    fn new() -> Self {
        Self {
            brightness: 0.5,
            published: Vec::new(),
            flight_loop: None,
        }
    }

    /// `brightness`'s read closure.
    fn brightness(&mut self) -> f32 {
        self.brightness
    }

    /// `brightness`'s write closure: kept between 0 and 1.
    fn set_brightness(&mut self, value: f32) {
        let clamped = value.clamp(0.0, 1.0);
        if clamped.to_bits() != self.brightness.to_bits() {
            log!(
                "ex20: brightness {} -> {clamped} (written: {value})\n",
                self.brightness
            );
        }
        self.brightness = clamped;
    }
}

fn name(leaf: &str) -> String {
    format!("{PREFIX}/{leaf}")
}

/// `flight_time`: seconds since the plugin started, computed from the sim clock on every read.
fn publish_flight_time() -> Result<PublishedDataRef, String> {
    let clock = DataRefFloat::find("sim/time/total_running_time_sec").map_err(|e| e.to_string())?;
    let started = clock.get();
    PublishedDataRef::builder(&name("flight_time"))
        .read_float(move || clock.get() - started)
        .register()
        .map_err(|e| e.to_string())
}

/// `airspeed_kt`: the true airspeed in knots, readable as a float or a whole number.
fn publish_airspeed(readings: &Rc<Readings>) -> Result<PublishedDataRef, String> {
    let find =
        || DataRefFloat::find("sim/flightmodel/position/true_airspeed").map_err(|e| e.to_string());
    // One handle per closure: each closure owns what it uses.
    let (for_float, for_int) = (find()?, find()?);
    let counter = Rc::clone(readings);
    PublishedDataRef::builder(&name("airspeed_kt"))
        .read_float(move || {
            counter
                .airspeed_reads
                .set(counter.airspeed_reads.get().saturating_add(1));
            for_float.get() * KNOTS_PER_MPS
        })
        .read_int(move || rounded(for_int.get() * KNOTS_PER_MPS))
        .register()
        .map_err(|e| e.to_string())
}

/// `brightness`: a setting in the plugin struct, checked when written.
fn publish_brightness() -> Result<PublishedDataRef, String> {
    PublishedDataRef::builder(&name("brightness"))
        .read_float_plugin_fn::<ClosureDatarefsExample>(ClosureDatarefsExample::brightness)
        .write_float_plugin_fn::<ClosureDatarefsExample>(ClosureDatarefsExample::set_brightness)
        .register()
        .map_err(|e| e.to_string())
}

/// `last_altitudes_ft` and `status`: copied from what the flight loop stored.
fn publish_history(readings: &Rc<Readings>) -> Result<[PublishedDataRef; 2], String> {
    let altitudes = Rc::clone(readings);
    let history = PublishedDataRef::builder(&name("last_altitudes_ft"))
        .read_float_array(move |out| out.extend(altitudes.altitudes_ft.borrow().iter()))
        .register()
        .map_err(|e| e.to_string())?;
    let status = Rc::clone(readings);
    let text = PublishedDataRef::builder(&name("status"))
        .read_byte_array(move |out| {
            out.extend_from_slice(status.status.borrow().as_bytes());
            // A C string's end, for readers that expect one.
            out.push(0);
        })
        .register()
        .map_err(|e| e.to_string())?;
    Ok([history, text])
}

/// The flight loop, once a second: store the altitude and the status for the closures, and every
/// `READ_LOG_EVERY` runs log how often `airspeed_kt` was read.
fn create_flight_loop(readings: Rc<Readings>) -> Result<FlightLoop, String> {
    let elevation =
        DataRefDouble::find("sim/flightmodel/position/elevation").map_err(|e| e.to_string())?;
    let climb =
        DataRefFloat::find("sim/flightmodel/position/vh_ind_fpm").map_err(|e| e.to_string())?;
    let mut runs = 0_u32;
    let flight_loop = FlightLoop::create(FlightLoopPhase::AfterFlightModel, move |_, _, _| {
        record(
            &readings,
            to_f32(elevation.get() * FEET_PER_METRE),
            climb.get(),
        );
        runs = runs.saturating_add(1);
        if runs.is_multiple_of(READ_LOG_EVERY) {
            log!(
                "ex20: airspeed_kt read {} times in the last {READ_LOG_EVERY} s\n",
                readings.airspeed_reads.replace(0)
            );
        }
        1.0
    })
    .map_err(|e| e.to_string())?;
    flight_loop.schedule_seconds(1.0, true);
    Ok(flight_loop)
}

/// Add an altitude to the history (dropping the oldest), and set the status from the climb rate.
fn record(readings: &Readings, altitude_ft: f32, climb_fpm: f32) {
    let mut altitudes = readings.altitudes_ft.borrow_mut();
    if altitudes.len() == ALTITUDE_HISTORY {
        let _ = altitudes.pop_front();
    }
    altitudes.push_back(altitude_ft);
    let status = if climb_fpm > LEVEL_FPM {
        "climbing"
    } else if climb_fpm < -LEVEL_FPM {
        "descending"
    } else {
        "level"
    };
    let mut text = readings.status.borrow_mut();
    text.clear();
    text.push_str(status);
}

/// A float to the nearest whole number (saturating at `i32`'s limits; NaN gives 0).
// Rust has no float-to-int conversion without `as`; `as` rounds toward zero and saturates.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "deliberately converting a float to the nearest i32 for the int dataref"
)]
fn rounded(value: f32) -> i32 {
    value.round() as i32
}

/// Narrow the sim's `f64` altitude to the `f32` a float array holds.
// Rust has no lossy float conversion without `as`, and `f32::from` only widens.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "deliberately narrowing f64 to f32 for the float array"
)]
fn to_f32(value: f64) -> f32 {
    value as f32
}

impl Plugin for ClosureDatarefsExample {
    fn plugin_start(&mut self) {
        let readings = Rc::new(Readings::default());
        let published = [
            publish_flight_time().map(|one| vec![one]),
            publish_airspeed(&readings).map(|one| vec![one]),
            publish_brightness().map(|one| vec![one]),
            publish_history(&readings).map(Vec::from),
        ];
        for result in published {
            match result {
                Ok(mut datarefs) => self.published.append(&mut datarefs),
                Err(err) => log!("ex20: could not publish a dataref: {err}\n"),
            }
        }
        log!(
            "ex20: published {} datarefs under {PREFIX}\n",
            self.published.len()
        );
        match create_flight_loop(readings) {
            Ok(flight_loop) => self.flight_loop = Some(flight_loop),
            Err(err) => log!("ex20: could not start the flight loop: {err}\n"),
        }
    }

    fn plugin_stop(&mut self) {
        // Stop the flight loop, then unregister the datarefs.
        self.flight_loop = None;
        self.published.clear();
    }

    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
