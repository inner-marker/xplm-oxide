//! Tests for `xplmwrap_planes`.
//!
//! None of these changes the user's flight. Taking the AI aircraft is released before the test
//! ends, and the one `init_flight` call names an airport that doesn't exist, which X-Plane refuses
//! without touching the current flight.

use std::path::Path;
use std::task::Poll;

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, OnceBeforeFlightModel, TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("planes":
        aircraft_count_is_sane,
        user_aircraft_model_is_an_acf,
        index_past_the_last_slot_has_no_model,
        ai_aircraft_access_is_taken_and_released,
        flight_at_unknown_airport_is_refused async(3),
    )
}

fn aircraft_count_is_sane() -> TestResult {
    let count = count_aircraft();
    check!(count.active >= 1, "no active aircraft: {count:?}");
    check!(
        count.total >= count.active,
        "more active than total: {count:?}"
    );
    Ok(())
}

fn user_aircraft_model_is_an_acf() -> TestResult {
    let model = check_ok!(aircraft_model(USER_AIRCRAFT).ok_or("the user's aircraft has no model"));
    check!(
        model.file_name.to_ascii_lowercase().ends_with(".acf"),
        "file name {:?} isn't an .acf",
        model.file_name
    );
    check!(
        model.path.is_file(),
        "path {} isn't a file",
        model.path.display()
    );
    Ok(())
}

fn index_past_the_last_slot_has_no_model() -> TestResult {
    let total = count_aircraft().total;
    check_eq!(aircraft_model(total), None);
    Ok(())
}

/// Needs no other plugin (e.g. a traffic or multiplayer plugin) holding the AI aircraft.
fn ai_aircraft_access_is_taken_and_released() -> TestResult {
    if let Some(controller) = count_aircraft().controller {
        return Err(format!(
            "plugin {controller} holds the AI aircraft; disable it and run again"
        ));
    }
    let access = check_ok!(PlanesAccess::acquire(&[]));
    check_eq!(count_aircraft().controller, Some(get_plugin_id()));
    // A second one would release the first's access when dropped, so it's refused.
    check_eq!(
        PlanesAccess::acquire(&[]).err(),
        Some(AcquireError::AlreadyHeld)
    );
    drop(access);
    check_eq!(count_aircraft().controller, None);
    Ok(())
}

// ----------------------------------------------------------------------------
// init_flight, from a before-flight-model flight loop

/// The flight: this aircraft, at a ramp of an airport that doesn't exist.
fn flight_at_unknown_airport() -> Result<Flight, String> {
    let model = aircraft_model(USER_AIRCRAFT).ok_or("the user's aircraft has no model")?;
    let system_path = FilePathUtilities::new().get_system_path();
    // The flight format wants the path relative to the X-Plane folder, with `/` separators.
    let relative = model
        .path
        .strip_prefix(Path::new(&system_path))
        .map_err(|_| format!("{} isn't in {system_path}", model.path.display()))?;
    let relative: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    Ok(Flight::new(
        AircraftSpec::new(relative.join("/")),
        FlightStart::Ramp {
            // Four letters, not in X-Plane's airport database.
            airport_id: "ZZZZ".to_owned(),
            ramp: "A1".to_owned(),
        },
    ))
}

/// X-Plane only allows flights to be started from a menu, command or UI handler, or a
/// before-flight-model flight loop, so the test runs it in one of its own
/// (`OnceBeforeFlightModel`) rather than relying on the runner's phase.
struct UnknownAirport {
    init: OnceBeforeFlightModel<Result<(), InitFlightError>>,
}

fn flight_at_unknown_airport_is_refused() -> Result<Box<dyn AsyncTest>, String> {
    let flight = flight_at_unknown_airport()?;
    let init = OnceBeforeFlightModel::start(move || init_flight(&flight))?;
    Ok(Box::new(UnknownAirport { init }))
}

impl AsyncTest for UnknownAirport {
    fn poll(&mut self) -> Poll<TestResult> {
        match self.init.take() {
            Some(result) => Poll::Ready(check_missing_airport(&result)),
            None => Poll::Pending,
        }
    }
}

fn check_missing_airport(result: &Result<(), InitFlightError>) -> TestResult {
    check_eq!(
        *result,
        Err(InitFlightError::XPlane(InitResult::MissingAirport))
    );
    Ok(())
}
