//! Tests for `xplmwrap_weather`.
//!
//! They only read the weather, never set it. The SDK wants weather calls made in a
//! before-flight-model flight loop, so each test runs its call there (`OnceBeforeFlightModel`).

use std::task::Poll;

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, OnceBeforeFlightModel, TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("weather":
        weather_at_aircraft_is_plausible async(3),
        nearest_metar_matches_weather_source async(3),
    )
}

/// The aircraft's latitude, longitude (degrees) and elevation (metres MSL).
fn aircraft_position() -> Result<(f64, f64, f64), String> {
    let read = |name: &str| {
        DataRefDouble::find(name)
            .map(|dataref| dataref.get())
            .map_err(|err| format!("{name}: {err}"))
    };
    Ok((
        read("sim/flightmodel/position/latitude")?,
        read("sim/flightmodel/position/longitude")?,
        read("sim/flightmodel/position/elevation")?,
    ))
}

// ----------------------------------------------------------------------------
// The weather at the aircraft

struct WeatherHere {
    read: OnceBeforeFlightModel<WeatherAtLocation>,
}

fn weather_at_aircraft_is_plausible() -> Result<Box<dyn AsyncTest>, String> {
    let (latitude, longitude, elevation) = aircraft_position()?;
    let read =
        OnceBeforeFlightModel::start(move || weather_at_location(latitude, longitude, elevation))?;
    Ok(Box::new(WeatherHere { read }))
}

impl AsyncTest for WeatherHere {
    fn poll(&mut self) -> Poll<TestResult> {
        match self.read.take() {
            Some(weather) => Poll::Ready(check_plausible(&weather)),
            None => Poll::Pending,
        }
    }
}

/// Ranges no real weather leaves: the point is catching a misread struct, not judging the sky.
fn check_plausible(weather: &WeatherAtLocation) -> TestResult {
    let info = &weather.info;
    log!(
        "[testbench] weather here: detailed {}, {:?} C, {:?} Pa, visibility {} m, sea level {} Pa\n",
        weather.detailed,
        info.temperature_c,
        info.pressure_pa,
        info.visibility_m,
        info.pressure_sea_level_pa
    );
    let pressure = check_ok!(info.pressure_pa.ok_or("no pressure at the aircraft"));
    check!(
        (50_000.0..=110_000.0).contains(&pressure),
        "pressure {pressure} Pa"
    );
    let temperature = check_ok!(info.temperature_c.ok_or("no temperature at the aircraft"));
    check!(
        (-90.0..=60.0).contains(&temperature),
        "temperature {temperature} C"
    );
    check!(
        info.visibility_m > 0.0,
        "visibility {} m",
        info.visibility_m
    );
    Ok(())
}

// ----------------------------------------------------------------------------
// The nearest airport's METAR

/// `sim/weather/region/weather_source` (DataRefs.txt): 0 preset, 1 real weather, 2 control pad,
/// 3 plugin.
const WEATHER_SOURCE_REAL: i32 = 1;

struct NearestMetar {
    airport_id: String,
    real_weather: bool,
    read: OnceBeforeFlightModel<Result<Option<String>, WeatherError>>,
}

fn nearest_metar_matches_weather_source() -> Result<Box<dyn AsyncTest>, String> {
    let airport_id = nearest_airport()?;
    let source = DataRefInt::find("sim/weather/region/weather_source")
        .map_err(|err| format!("weather source: {err}"))?
        .get();
    let id = airport_id.clone();
    let read = OnceBeforeFlightModel::start(move || metar_for_airport(&id))?;
    Ok(Box::new(NearestMetar {
        airport_id,
        real_weather: source == WEATHER_SOURCE_REAL,
        read,
    }))
}

/// The ID of the airport nearest the aircraft.
fn nearest_airport() -> Result<String, String> {
    let (latitude, longitude, _) = aircraft_position()?;
    let criteria = NavRefCriteria {
        latitude: Some(to_f32(latitude)),
        longitude: Some(to_f32(longitude)),
        nav_type: NavType::AIRPORT,
        ..NavRefCriteria::default()
    };
    let navaid = criteria
        .find_navaid()
        .map_err(|err| format!("no airport found near the aircraft: {err:?}"))?;
    Ok(navaid.get_info().id)
}

// The navaid search takes f32 degrees, and Rust has no lossy f64-to-f32 conversion without `as`.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the navaid search takes f32 degrees"
)]
fn to_f32(value: f64) -> f32 {
    value as f32
}

impl AsyncTest for NearestMetar {
    fn poll(&mut self) -> Poll<TestResult> {
        match self.read.take() {
            Some(result) => Poll::Ready(self.check(result)),
            None => Poll::Pending,
        }
    }
}

impl NearestMetar {
    /// Without real weather there's no METAR. With it, a small airport may still have none, so
    /// only a METAR that is there is checked: it starts with the airport's ID, as METARs do.
    fn check(&self, result: Result<Option<String>, WeatherError>) -> TestResult {
        let metar = check_ok!(result);
        log!(
            "[testbench] METAR for {} (real weather: {}): {metar:?}\n",
            self.airport_id,
            self.real_weather
        );
        match metar {
            None => Ok(()),
            Some(metar) => {
                check!(self.real_weather, "a METAR without real weather: {metar}");
                check!(
                    metar.contains(&self.airport_id),
                    "METAR doesn't name {}: {metar}",
                    self.airport_id
                );
                Ok(())
            }
        }
    }
}
