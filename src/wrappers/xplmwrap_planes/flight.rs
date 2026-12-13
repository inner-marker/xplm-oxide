//! Flight descriptions for `init_flight` and `update_flight` (XPLM 4.3), and the JSON they become.
//!
//! The format is Laminar's flight initialization JSON:
//! <https://developer.x-plane.com/article/flight-initialization-api/> (X-Plane 12.4.0). The types
//! here make most of its rules impossible to break: a [`Flight`] has exactly one start, one time
//! method and one kind of weather, and a runway start can't have both a final-approach distance and
//! a tow. The rest (ranges, counts, empty names) are checked by [`Flight::to_json`] before X-Plane
//! sees anything; the error names the field.
//!
//! Covered: the aircraft (and livery), all five starts, weight and fuel, engines, time, and weather
//! (real or a preset scenario). Not yet: failures, weapons, AI / formation / incursion aircraft,
//! custom weather layers, slung loads and the other optional weight fields.
//!
//! Requires X-Plane 12.4.0 (XPLM 4.3, feature `xplm430`).

use serde::Serialize;

// ==============================================================
// Public types

/// An aircraft for a flight: its `.acf` file, and optionally a livery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AircraftSpec {
    /// The `.acf` file, **relative to the X-Plane folder**, with `/` separators, e.g.
    /// `"Aircraft/Laminar Research/Cessna 172SP/Cessna_172SP.acf"`. (Unlike `set_users_aircraft`,
    /// which takes a full path.)
    pub path: String,
    /// A folder name in the aircraft's `liveries` folder; `None` for the default.
    pub livery: Option<String>,
}

impl AircraftSpec {
    /// The aircraft at `path` (relative to the X-Plane folder), default livery.
    #[must_use]
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            livery: None,
        }
    }

    /// The same aircraft with a livery.
    #[must_use]
    pub fn with_livery(mut self, livery: impl Into<String>) -> Self {
        self.livery = Some(livery.into());
        self
    }
}

/// Where a new flight starts. Exactly one, so it's an enum.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum FlightStart {
    /// On a runway (`runway_start`).
    Runway {
        /// The airport's X-Plane ID, e.g. `"KBOS"`.
        airport_id: String,
        /// The runway, e.g. `"22L"`.
        runway: String,
        /// At the threshold, on final, or towed.
        approach: RunwayApproach,
    },
    /// At a ramp start (`ramp_start`).
    Ramp {
        /// The airport's X-Plane ID.
        airport_id: String,
        /// The ramp start's name at that airport, e.g. `"A1"`.
        ramp: String,
    },
    /// On the ground at a position (`lle_ground_start`).
    GroundLatLon {
        /// Degrees, −90 to 90.
        latitude: f64,
        /// Degrees, −180 to 180.
        longitude: f64,
        /// Degrees true, 0 to 360.
        heading_true: f64,
    },
    /// In the air at a position (`lle_air_start`).
    AirLatLon {
        /// Degrees, −90 to 90.
        latitude: f64,
        /// Degrees, −180 to 180.
        longitude: f64,
        /// Metres above mean sea level.
        elevation_m_msl: f64,
        /// Degrees true, 0 to 360.
        heading_true: f64,
        /// The starting speed.
        speed: AirStartSpeed,
        /// Pitch in degrees; `None` for X-Plane's default (0).
        pitch_degrees: Option<f64>,
    },
    /// On a boat (`boat_start`).
    Boat {
        /// Which boat.
        boat: BoatType,
        /// Where on (or near) the boat.
        placement: BoatPlacement,
        /// Move the boat to this latitude and longitude (degrees) first; `None` leaves it.
        location: Option<(f64, f64)>,
    },
}

/// How a runway start begins.
#[derive(Debug, Clone, PartialEq)]
pub enum RunwayApproach {
    /// At the runway threshold.
    Threshold,
    /// On final approach, this many nautical miles out.
    Final {
        /// Distance from the runway, nautical miles.
        nautical_miles: f64,
    },
    /// On the runway, being towed (gliders).
    Tow(RunwayTow),
}

/// How a glider is towed for a runway start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunwayTow {
    /// By a winch.
    Winch,
    /// By a tug aircraft.
    Tug {
        /// The tug.
        aircraft: AircraftSpec,
    },
}

/// The speed for an air start: a number, or one of X-Plane's presets for the aircraft.
///
/// A preset is sent as `speed_mode`, the key X-Plane reads. Laminar's format page says
/// `speed_enum`, which X-Plane 12.4.4 refuses (see `docs/sdk-discrepancies.md`, entry 21).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AirStartSpeed {
    /// Metres per second.
    MetersPerSecond(f64),
    /// The aircraft's short-field approach speed.
    ShortFieldApproach,
    /// The aircraft's normal approach speed.
    NormalApproach,
    /// The aircraft's cruise speed.
    Cruise,
}

/// Which boat a boat start uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoatType {
    /// The aircraft carrier.
    Carrier,
    /// The frigate.
    Frigate,
}

/// Where a boat start puts the aircraft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BoatPlacement {
    /// Wherever X-Plane chooses for that boat.
    Default,
    /// On the deck, at a position.
    OnDeck(BoatPosition),
    /// On final approach to the boat, this many nautical miles out.
    Final {
        /// Distance from the boat, nautical miles.
        nautical_miles: f64,
    },
}

/// A position on a boat's deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoatPosition {
    /// Catapult 1.
    Catapult1,
    /// Catapult 2.
    Catapult2,
    /// Catapult 3.
    Catapult3,
    /// Catapult 4.
    Catapult4,
    /// On the deck.
    Deck,
}

/// Payload and fuel.
#[derive(Debug, Clone, PartialEq)]
pub struct FlightWeight {
    /// Kilograms at each payload station, up to 9.
    pub payload_kg: Vec<f64>,
    /// Kilograms in each fuel tank, 1 to 9.
    pub fuel_tank_kg: Vec<f64>,
}

/// When the flight is: exactly one way of saying it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FlightTime {
    /// The computer's clock.
    System,
    /// Local time at the start.
    Local {
        /// 0 is 1 January.
        day_of_year: u16,
        /// Hours since midnight, e.g. 13.5 for 1:30 pm.
        hours: f64,
    },
    /// GMT (UTC).
    Gmt {
        /// 0 is 1 January.
        day_of_year: u16,
        /// Hours since midnight.
        hours: f64,
    },
    /// One of X-Plane's presets.
    Preset(TimePreset),
}

/// X-Plane's time-of-day presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimePreset {
    /// Daytime.
    Day,
    /// Sunset.
    Sunset,
    /// Evening.
    Evening,
    /// Night.
    Night,
}

/// The weather: real-world weather, or a scenario.
#[derive(Debug, Clone, PartialEq)]
pub enum FlightWeather {
    /// Download and use real weather.
    Real,
    /// A weather scenario.
    Scenario(WeatherScenario),
}

/// A weather scenario. Every field is required by the format.
#[derive(Debug, Clone, PartialEq)]
pub struct WeatherScenario {
    /// The weather itself.
    pub definition: WeatherDefinition,
    /// Vertical speed in thermals, feet per minute.
    pub thermal_vertical_speed_fpm: f64,
    /// Wave height, metres.
    pub wave_height_m: f64,
    /// Wave direction, degrees true, 0 to 360.
    pub wave_direction_true: f64,
    /// Runway and ground conditions.
    pub terrain: TerrainState,
    /// How much the weather varies across the region, percent.
    pub variation_across_region_percent: f64,
    /// How the weather changes over time.
    pub evolution: WeatherEvolution,
}

/// What a weather scenario is made of. Only presets for now; custom layers come later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum WeatherDefinition {
    /// One of X-Plane's presets.
    Preset(WeatherPreset),
}

/// X-Plane's weather presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherPreset {
    /// VFR, few clouds.
    VfrFewClouds,
    /// VFR, scattered clouds.
    VfrScattered,
    /// VFR, broken clouds.
    VfrBroken,
    /// Marginal VFR, overcast.
    MarginalVfrOvercast,
    /// IFR, non-precision approach minimums.
    IfrNonPrecision,
    /// IFR, precision approach minimums.
    IfrPrecision,
    /// Convective weather.
    Convective,
    /// Large-cell thunderstorms.
    LargeCellThunderstorm,
}

/// Runway and ground conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    missing_docs,
    reason = "the names say it: dry, wet, puddly, snowy, icy, at three levels"
)]
pub enum TerrainState {
    Dry,
    LightlyWet,
    MediumWet,
    VeryWet,
    LightlyPuddly,
    MediumPuddly,
    VeryPuddly,
    LightlySnowy,
    MediumSnowy,
    VerySnowy,
    LightlyIcy,
    MediumIcy,
    VeryIcy,
    LightlySnowyAndIcy,
    MediumSnowyAndIcy,
    VerySnowyAndIcy,
}

/// How the weather changes during the flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it")]
pub enum WeatherEvolution {
    RapidlyImproving,
    Improving,
    GraduallyImproving,
    Static,
    GraduallyDeteriorating,
    Deteriorating,
    RapidlyDeteriorating,
}

/// A new flight, for `init_flight`: the aircraft and a start are required; the rest default to
/// what X-Plane does (default fuel and payload, engines off, the current time and weather).
///
/// Build it with [`Flight::new`], then set the optional fields.
///
/// # Examples
///
/// ```no_run
/// use xplm_oxide::prelude::*;
///
/// # fn start() -> Result<(), InitFlightError> {
/// let mut flight = Flight::new(
///     AircraftSpec::new("Aircraft/Laminar Research/Cessna 172SP/Cessna_172SP.acf"),
///     FlightStart::Runway {
///         airport_id: "KBOS".to_owned(),
///         runway: "22L".to_owned(),
///         approach: RunwayApproach::Threshold,
///     },
/// );
/// flight.engines_running = Some(true);
/// flight.time = Some(FlightTime::Preset(TimePreset::Day));
/// init_flight(&flight)?; // from a menu or command handler
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Flight {
    /// The user's aircraft.
    pub aircraft: AircraftSpec,
    /// Where the flight starts.
    pub start: FlightStart,
    /// Payload and fuel; `None` for the aircraft's defaults.
    pub weight: Option<FlightWeight>,
    /// Whether every engine starts running; `None` for X-Plane's default (off).
    pub engines_running: Option<bool>,
    /// When; `None` for X-Plane's default.
    pub time: Option<FlightTime>,
    /// The weather; `None` for X-Plane's default.
    pub weather: Option<FlightWeather>,
}

impl Flight {
    /// A flight with `aircraft` at `start`, and everything else left to X-Plane.
    #[must_use]
    pub fn new(aircraft: AircraftSpec, start: FlightStart) -> Self {
        Self {
            aircraft,
            start,
            weight: None,
            engines_running: None,
            time: None,
            weather: None,
        }
    }

    /// The flight as Laminar's JSON, after checking it.
    ///
    /// # Errors
    ///
    /// A [`FlightError`] naming the first field that's out of range or empty.
    pub fn to_json(&self) -> Result<String, FlightError> {
        self.validate()?;
        to_json_string(&self.to_wire())
    }

    fn validate(&self) -> Result<(), FlightError> {
        check_not_empty("aircraft.path", &self.aircraft.path)?;
        validate_start(&self.start)?;
        validate_options(
            self.weight.as_ref(),
            self.time.as_ref(),
            self.weather.as_ref(),
        )
    }

    fn to_wire(&self) -> WireFlight {
        let mut wire = WireFlight {
            aircraft: Some(WireAircraft::from(&self.aircraft)),
            ..WireFlight::default()
        };
        wire.set_start(&self.start);
        wire.set_options(
            self.weight.as_ref(),
            self.engines_running,
            self.time.as_ref(),
            self.weather.as_ref(),
        );
        wire
    }
}

/// Changes to the current flight, for `update_flight`. Every field is optional; `None` leaves it
/// as it is. The aircraft and start can't be changed this way (start a new flight instead).
///
/// Build it with `FlightUpdate::default()`, then set the fields to change.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct FlightUpdate {
    /// New payload and fuel.
    pub weight: Option<FlightWeight>,
    /// Start or stop every engine.
    pub engines_running: Option<bool>,
    /// A new time.
    pub time: Option<FlightTime>,
    /// New weather.
    pub weather: Option<FlightWeather>,
}

impl FlightUpdate {
    /// The update as Laminar's JSON, after checking it.
    ///
    /// # Errors
    ///
    /// A [`FlightError`] naming the first field that's out of range.
    pub fn to_json(&self) -> Result<String, FlightError> {
        validate_options(
            self.weight.as_ref(),
            self.time.as_ref(),
            self.weather.as_ref(),
        )?;
        let mut wire = WireFlight::default();
        wire.set_options(
            self.weight.as_ref(),
            self.engines_running,
            self.time.as_ref(),
            self.weather.as_ref(),
        );
        to_json_string(&wire)
    }
}

/// Why a [`Flight`] or [`FlightUpdate`] was refused before reaching X-Plane.
#[derive(Debug, Clone, PartialEq)]
pub enum FlightError {
    /// A number is outside its allowed range, or isn't finite.
    OutOfRange {
        /// The field, e.g. `"start.latitude"`.
        field: &'static str,
        /// The value given.
        value: f64,
        /// The smallest allowed value.
        min: f64,
        /// The largest allowed value.
        max: f64,
    },
    /// A list has too few or too many entries.
    Count {
        /// The field, e.g. `"weight.fuel_tank_kg"`.
        field: &'static str,
        /// How many were given.
        count: usize,
        /// The fewest allowed.
        min: usize,
        /// The most allowed.
        max: usize,
    },
    /// A name or path is empty.
    Empty {
        /// The field, e.g. `"start.airport_id"`.
        field: &'static str,
    },
    /// The JSON couldn't be written (shouldn't happen once the checks pass), or JSON given to
    /// `init_flight_json` / `update_flight_json` contains a NUL byte.
    Json(String),
}

impl std::fmt::Display for FlightError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OutOfRange {
                field,
                value,
                min,
                max,
            } => write!(f, "{field} is {value}; it must be from {min} to {max}"),
            Self::Count {
                field,
                count,
                min,
                max,
            } => write!(
                f,
                "{field} has {count} entries; it must have {min} to {max}"
            ),
            Self::Empty { field } => write!(f, "{field} is empty"),
            Self::Json(err) => write!(f, "could not write the flight JSON: {err}"),
        }
    }
}

impl std::error::Error for FlightError {}

// ==============================================================
// Checks

/// The widest range for a number with no stated limits: any finite value.
const ANY: (f64, f64) = (f64::MIN, f64::MAX);
/// Payload stations and fuel tanks, from the format.
const MAX_STATIONS: usize = 9;

fn check_range(field: &'static str, value: f64, (min, max): (f64, f64)) -> Result<(), FlightError> {
    if value.is_finite() && (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(FlightError::OutOfRange {
            field,
            value,
            min,
            max,
        })
    }
}

fn check_not_empty(field: &'static str, text: &str) -> Result<(), FlightError> {
    if text.is_empty() {
        Err(FlightError::Empty { field })
    } else {
        Ok(())
    }
}

fn check_count(
    field: &'static str,
    count: usize,
    (min, max): (usize, usize),
) -> Result<(), FlightError> {
    if (min..=max).contains(&count) {
        Ok(())
    } else {
        Err(FlightError::Count {
            field,
            count,
            min,
            max,
        })
    }
}

fn check_lat_lon(latitude: f64, longitude: f64) -> Result<(), FlightError> {
    check_range("start.latitude", latitude, (-90.0, 90.0))?;
    check_range("start.longitude", longitude, (-180.0, 180.0))
}

fn check_heading(heading_true: f64) -> Result<(), FlightError> {
    check_range("start.heading_true", heading_true, (0.0, 360.0))
}

fn validate_start(start: &FlightStart) -> Result<(), FlightError> {
    match start {
        FlightStart::Runway {
            airport_id,
            runway,
            approach,
        } => {
            check_not_empty("start.airport_id", airport_id)?;
            check_not_empty("start.runway", runway)?;
            validate_approach(approach)
        }
        FlightStart::Ramp { airport_id, ramp } => {
            check_not_empty("start.airport_id", airport_id)?;
            check_not_empty("start.ramp", ramp)
        }
        FlightStart::GroundLatLon {
            latitude,
            longitude,
            heading_true,
        } => {
            check_lat_lon(*latitude, *longitude)?;
            check_heading(*heading_true)
        }
        FlightStart::AirLatLon {
            latitude,
            longitude,
            elevation_m_msl,
            heading_true,
            speed,
            pitch_degrees,
        } => {
            check_lat_lon(*latitude, *longitude)?;
            check_range("start.elevation_m_msl", *elevation_m_msl, ANY)?;
            check_heading(*heading_true)?;
            if let AirStartSpeed::MetersPerSecond(speed) = speed {
                check_range("start.speed", *speed, (0.0, f64::MAX))?;
            }
            pitch_degrees.map_or(Ok(()), |pitch| {
                check_range("start.pitch_degrees", pitch, (-90.0, 90.0))
            })
        }
        FlightStart::Boat {
            placement,
            location,
            ..
        } => {
            if let BoatPlacement::Final { nautical_miles } = placement {
                check_range(
                    "start.final_nautical_miles",
                    *nautical_miles,
                    (0.0, f64::MAX),
                )?;
            }
            location.map_or(Ok(()), |(latitude, longitude)| {
                check_lat_lon(latitude, longitude)
            })
        }
    }
}

fn validate_approach(approach: &RunwayApproach) -> Result<(), FlightError> {
    match approach {
        RunwayApproach::Threshold | RunwayApproach::Tow(RunwayTow::Winch) => Ok(()),
        RunwayApproach::Final { nautical_miles } => check_range(
            "start.final_nautical_miles",
            *nautical_miles,
            (0.0, f64::MAX),
        ),
        RunwayApproach::Tow(RunwayTow::Tug { aircraft }) => {
            check_not_empty("start.tow.aircraft.path", &aircraft.path)
        }
    }
}

fn validate_options(
    weight: Option<&FlightWeight>,
    time: Option<&FlightTime>,
    weather: Option<&FlightWeather>,
) -> Result<(), FlightError> {
    if let Some(weight) = weight {
        validate_weight(weight)?;
    }
    if let Some(time) = time {
        validate_time(*time)?;
    }
    if let Some(FlightWeather::Scenario(scenario)) = weather {
        validate_scenario(scenario)?;
    }
    Ok(())
}

fn validate_weight(weight: &FlightWeight) -> Result<(), FlightError> {
    check_count(
        "weight.payload_kg",
        weight.payload_kg.len(),
        (0, MAX_STATIONS),
    )?;
    check_count(
        "weight.fuel_tank_kg",
        weight.fuel_tank_kg.len(),
        (1, MAX_STATIONS),
    )?;
    for &kg in &weight.payload_kg {
        check_range("weight.payload_kg", kg, (0.0, f64::MAX))?;
    }
    for &kg in &weight.fuel_tank_kg {
        check_range("weight.fuel_tank_kg", kg, (0.0, f64::MAX))?;
    }
    Ok(())
}

/// The last day of a leap year, counting 1 January as 0.
const LAST_DAY_OF_YEAR: f64 = 365.0;

fn validate_time(time: FlightTime) -> Result<(), FlightError> {
    match time {
        FlightTime::Local { day_of_year, hours } | FlightTime::Gmt { day_of_year, hours } => {
            check_range(
                "time.day_of_year",
                f64::from(day_of_year),
                (0.0, LAST_DAY_OF_YEAR),
            )?;
            // Up to, not including, midnight: 24 would be the next day.
            check_range("time.hours", hours, (0.0, 24.0 - f64::EPSILON * 32.0))
        }
        FlightTime::System | FlightTime::Preset(_) => Ok(()),
    }
}

fn validate_scenario(scenario: &WeatherScenario) -> Result<(), FlightError> {
    check_range(
        "weather.thermal_vertical_speed_fpm",
        scenario.thermal_vertical_speed_fpm,
        ANY,
    )?;
    check_range(
        "weather.wave_height_m",
        scenario.wave_height_m,
        (0.0, f64::MAX),
    )?;
    check_range(
        "weather.wave_direction_true",
        scenario.wave_direction_true,
        (0.0, 360.0),
    )?;
    check_range(
        "weather.variation_across_region_percent",
        scenario.variation_across_region_percent,
        (0.0, 100.0),
    )
}

// ==============================================================
// The JSON (Laminar's key names), built from the types above

/// The whole JSON document. Only the keys that are `Some` are written.
#[derive(Debug, Default, Serialize)]
struct WireFlight {
    #[serde(skip_serializing_if = "Option::is_none")]
    aircraft: Option<WireAircraft>,
    #[serde(skip_serializing_if = "Option::is_none")]
    runway_start: Option<WireRunwayStart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ramp_start: Option<WireRampStart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lle_ground_start: Option<WireGroundStart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lle_air_start: Option<WireAirStart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    boat_start: Option<WireBoatStart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    weight: Option<WireWeight>,
    #[serde(skip_serializing_if = "Option::is_none")]
    engine_status: Option<WireEngineStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    use_system_time: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    local_time: Option<WireTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gmt_time: Option<WireTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    time_enum: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    weather: Option<WireWeather>,
}

#[derive(Debug, Serialize)]
struct WireAircraft {
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    livery: Option<String>,
}

impl From<&AircraftSpec> for WireAircraft {
    fn from(aircraft: &AircraftSpec) -> Self {
        Self {
            path: aircraft.path.clone(),
            livery: aircraft.livery.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
struct WireRunwayStart {
    airport_id: String,
    runway: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    final_distance_in_nautical_miles: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tow_type: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tow_aircraft: Option<WireAircraft>,
}

#[derive(Debug, Serialize)]
struct WireRampStart {
    airport_id: String,
    ramp: String,
}

#[derive(Debug, Serialize)]
struct WireGroundStart {
    latitude: f64,
    longitude: f64,
    heading_true: f64,
}

#[derive(Debug, Serialize)]
struct WireAirStart {
    latitude: f64,
    longitude: f64,
    elevation_in_meters: f64,
    heading_true: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    speed_in_meters_per_second: Option<f64>,
    /// Laminar's page calls this `speed_enum`, but X-Plane refuses that and reads `speed_mode`
    /// (SDK discrepancy 21).
    #[serde(skip_serializing_if = "Option::is_none")]
    speed_mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pitch_in_degrees: Option<f64>,
}

#[derive(Debug, Serialize)]
struct WireBoatStart {
    boat_name: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_position: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    boat_location: Option<WireLatLon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    final_distance_in_nautical_miles: Option<f64>,
}

#[derive(Debug, Serialize)]
struct WireLatLon {
    latitude: f64,
    longitude: f64,
}

#[derive(Debug, Serialize)]
struct WireWeight {
    payload_weight_in_kilograms: Vec<f64>,
    fueltank_weight_in_kilograms: Vec<f64>,
}

#[derive(Debug, Serialize)]
struct WireEngineStatus {
    all_engines: WireAllEngines,
}

#[derive(Debug, Serialize)]
struct WireAllEngines {
    running: bool,
}

#[derive(Debug, Serialize)]
struct WireTime {
    day_of_year: u16,
    time_in_24_hours: f64,
}

/// `"use_real_weather"`, or a scenario object.
#[derive(Debug, Serialize)]
#[serde(untagged)]
enum WireWeather {
    Real(&'static str),
    Scenario(WireScenario),
}

#[derive(Debug, Serialize)]
struct WireScenario {
    definition: &'static str,
    vertical_speed_in_thermal_in_feet_per_minute: f64,
    wave_height_in_meters: f64,
    wave_direction_in_degrees: f64,
    terrain_state: &'static str,
    variation_across_region_percentage: f64,
    evolution_over_time_enum: &'static str,
}

impl WireFlight {
    fn set_start(&mut self, start: &FlightStart) {
        match start {
            FlightStart::Runway {
                airport_id,
                runway,
                approach,
            } => self.runway_start = Some(wire_runway_start(airport_id, runway, approach)),
            FlightStart::Ramp { airport_id, ramp } => {
                self.ramp_start = Some(WireRampStart {
                    airport_id: airport_id.clone(),
                    ramp: ramp.clone(),
                });
            }
            FlightStart::GroundLatLon {
                latitude,
                longitude,
                heading_true,
            } => {
                self.lle_ground_start = Some(WireGroundStart {
                    latitude: *latitude,
                    longitude: *longitude,
                    heading_true: *heading_true,
                });
            }
            FlightStart::AirLatLon {
                latitude,
                longitude,
                elevation_m_msl,
                heading_true,
                speed,
                pitch_degrees,
            } => {
                let (speed_in_meters_per_second, speed_mode) = air_speed(*speed);
                self.lle_air_start = Some(WireAirStart {
                    latitude: *latitude,
                    longitude: *longitude,
                    elevation_in_meters: *elevation_m_msl,
                    heading_true: *heading_true,
                    speed_in_meters_per_second,
                    speed_mode,
                    pitch_in_degrees: *pitch_degrees,
                });
            }
            FlightStart::Boat {
                boat,
                placement,
                location,
            } => self.boat_start = Some(wire_boat_start(*boat, *placement, *location)),
        }
    }

    fn set_options(
        &mut self,
        weight: Option<&FlightWeight>,
        engines_running: Option<bool>,
        time: Option<&FlightTime>,
        weather: Option<&FlightWeather>,
    ) {
        self.weight = weight.map(|weight| WireWeight {
            payload_weight_in_kilograms: weight.payload_kg.clone(),
            fueltank_weight_in_kilograms: weight.fuel_tank_kg.clone(),
        });
        self.engine_status = engines_running.map(|running| WireEngineStatus {
            all_engines: WireAllEngines { running },
        });
        if let Some(time) = time {
            self.set_time(*time);
        }
        self.weather = weather.map(wire_weather);
    }

    fn set_time(&mut self, time: FlightTime) {
        match time {
            FlightTime::System => self.use_system_time = Some(true),
            FlightTime::Local { day_of_year, hours } => {
                self.local_time = Some(WireTime {
                    day_of_year,
                    time_in_24_hours: hours,
                });
            }
            FlightTime::Gmt { day_of_year, hours } => {
                self.gmt_time = Some(WireTime {
                    day_of_year,
                    time_in_24_hours: hours,
                });
            }
            FlightTime::Preset(preset) => self.time_enum = Some(preset.json_name()),
        }
    }
}

fn wire_runway_start(airport_id: &str, runway: &str, approach: &RunwayApproach) -> WireRunwayStart {
    let mut wire = WireRunwayStart {
        airport_id: airport_id.to_owned(),
        runway: runway.to_owned(),
        final_distance_in_nautical_miles: None,
        tow_type: None,
        tow_aircraft: None,
    };
    match approach {
        RunwayApproach::Threshold => {}
        RunwayApproach::Final { nautical_miles } => {
            wire.final_distance_in_nautical_miles = Some(*nautical_miles);
        }
        RunwayApproach::Tow(RunwayTow::Winch) => wire.tow_type = Some("winch"),
        RunwayApproach::Tow(RunwayTow::Tug { aircraft }) => {
            wire.tow_type = Some("tug");
            wire.tow_aircraft = Some(WireAircraft::from(aircraft));
        }
    }
    wire
}

/// An air start's speed: a number, or a preset's name. Exactly one is `Some`.
fn air_speed(speed: AirStartSpeed) -> (Option<f64>, Option<&'static str>) {
    match speed {
        AirStartSpeed::MetersPerSecond(meters_per_second) => (Some(meters_per_second), None),
        AirStartSpeed::ShortFieldApproach => (None, Some("short_field_approach")),
        AirStartSpeed::NormalApproach => (None, Some("normal_approach")),
        AirStartSpeed::Cruise => (None, Some("cruise")),
    }
}

fn wire_boat_start(
    boat: BoatType,
    placement: BoatPlacement,
    location: Option<(f64, f64)>,
) -> WireBoatStart {
    let (start_position, final_distance_in_nautical_miles) = match placement {
        BoatPlacement::Default => (None, None),
        BoatPlacement::OnDeck(position) => (Some(position.json_name()), None),
        BoatPlacement::Final { nautical_miles } => (None, Some(nautical_miles)),
    };
    WireBoatStart {
        boat_name: match boat {
            BoatType::Carrier => "carrier",
            BoatType::Frigate => "frigate",
        },
        start_position,
        boat_location: location.map(|(latitude, longitude)| WireLatLon {
            latitude,
            longitude,
        }),
        final_distance_in_nautical_miles,
    }
}

fn wire_weather(weather: &FlightWeather) -> WireWeather {
    match weather {
        FlightWeather::Real => WireWeather::Real("use_real_weather"),
        FlightWeather::Scenario(scenario) => WireWeather::Scenario(WireScenario {
            definition: match scenario.definition {
                WeatherDefinition::Preset(preset) => preset.json_name(),
            },
            vertical_speed_in_thermal_in_feet_per_minute: scenario.thermal_vertical_speed_fpm,
            wave_height_in_meters: scenario.wave_height_m,
            wave_direction_in_degrees: scenario.wave_direction_true,
            terrain_state: scenario.terrain.json_name(),
            variation_across_region_percentage: scenario.variation_across_region_percent,
            evolution_over_time_enum: scenario.evolution.json_name(),
        }),
    }
}

fn to_json_string(wire: &WireFlight) -> Result<String, FlightError> {
    serde_json::to_string(wire).map_err(|err| FlightError::Json(err.to_string()))
}

impl BoatPosition {
    fn json_name(self) -> &'static str {
        match self {
            Self::Catapult1 => "catapult_1",
            Self::Catapult2 => "catapult_2",
            Self::Catapult3 => "catapult_3",
            Self::Catapult4 => "catapult_4",
            Self::Deck => "deck",
        }
    }
}

impl TimePreset {
    fn json_name(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Sunset => "sunset",
            Self::Evening => "evening",
            Self::Night => "night",
        }
    }
}

impl WeatherPreset {
    fn json_name(self) -> &'static str {
        match self {
            Self::VfrFewClouds => "vfr_few_clouds",
            Self::VfrScattered => "vfr_scattered",
            Self::VfrBroken => "vfr_broken",
            Self::MarginalVfrOvercast => "marginal_vfr_overcast",
            Self::IfrNonPrecision => "ifr_non_precision",
            Self::IfrPrecision => "ifr_precision",
            Self::Convective => "convective",
            Self::LargeCellThunderstorm => "large_cell_thunderstorm",
        }
    }
}

impl TerrainState {
    fn json_name(self) -> &'static str {
        match self {
            Self::Dry => "dry",
            Self::LightlyWet => "lightly_wet",
            Self::MediumWet => "medium_wet",
            Self::VeryWet => "very_wet",
            Self::LightlyPuddly => "lightly_puddly",
            Self::MediumPuddly => "medium_puddly",
            Self::VeryPuddly => "very_puddly",
            Self::LightlySnowy => "lightly_snowy",
            Self::MediumSnowy => "medium_snowy",
            Self::VerySnowy => "very_snowy",
            Self::LightlyIcy => "lightly_icy",
            Self::MediumIcy => "medium_icy",
            Self::VeryIcy => "very_icy",
            Self::LightlySnowyAndIcy => "lightly_snowy_and_icy",
            Self::MediumSnowyAndIcy => "medium_snowy_and_icy",
            Self::VerySnowyAndIcy => "very_snowy_and_icy",
        }
    }
}

impl WeatherEvolution {
    fn json_name(self) -> &'static str {
        match self {
            Self::RapidlyImproving => "rapidly_improving",
            Self::Improving => "improving",
            Self::GraduallyImproving => "gradually_improving",
            Self::Static => "static",
            Self::GraduallyDeteriorating => "gradually_deteriorating",
            Self::Deteriorating => "deteriorating",
            Self::RapidlyDeteriorating => "rapidly_deteriorating",
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn parsed(json: &str) -> Value {
        serde_json::from_str(json).unwrap_or(Value::Null)
    }

    fn c172() -> AircraftSpec {
        AircraftSpec::new("Aircraft/Laminar Research/Cessna 172SP/Cessna_172SP.acf")
    }

    fn kbos_22l(approach: RunwayApproach) -> FlightStart {
        FlightStart::Runway {
            airport_id: "KBOS".to_owned(),
            runway: "22L".to_owned(),
            approach,
        }
    }

    /// The spec's minimal example: a 737 at a KPDX ramp, everything else default.
    #[test]
    fn minimal_ramp_start_matches_the_spec() {
        let flight = Flight::new(
            AircraftSpec::new("Aircraft/Laminar Research/Boeing 737-800/b738.acf"),
            FlightStart::Ramp {
                airport_id: "KPDX".to_owned(),
                ramp: "A1".to_owned(),
            },
        );
        assert_eq!(
            flight.to_json().map(|json| parsed(&json)),
            Ok(json!({
                "aircraft": { "path": "Aircraft/Laminar Research/Boeing 737-800/b738.acf" },
                "ramp_start": { "airport_id": "KPDX", "ramp": "A1" }
            }))
        );
    }

    /// The spec's fuller example: a C172 on KBOS 22L, with weight, engines, local time and a
    /// weather scenario.
    #[test]
    fn full_runway_start_matches_the_spec() {
        let mut flight = Flight::new(
            c172().with_livery("default"),
            kbos_22l(RunwayApproach::Threshold),
        );
        flight.weight = Some(FlightWeight {
            payload_kg: vec![80.0, 80.0],
            fuel_tank_kg: vec![50.0, 50.0],
        });
        flight.engines_running = Some(true);
        flight.time = Some(FlightTime::Local {
            day_of_year: 150,
            hours: 14.5,
        });
        flight.weather = Some(FlightWeather::Scenario(WeatherScenario {
            definition: WeatherDefinition::Preset(WeatherPreset::VfrScattered),
            thermal_vertical_speed_fpm: 200.0,
            wave_height_m: 1.0,
            wave_direction_true: 270.0,
            terrain: TerrainState::Dry,
            variation_across_region_percent: 10.0,
            evolution: WeatherEvolution::Static,
        }));
        assert_eq!(
            flight.to_json().map(|json| parsed(&json)),
            Ok(json!({
                "aircraft": {
                    "path": "Aircraft/Laminar Research/Cessna 172SP/Cessna_172SP.acf",
                    "livery": "default"
                },
                "runway_start": { "airport_id": "KBOS", "runway": "22L" },
                "weight": {
                    "payload_weight_in_kilograms": [80.0, 80.0],
                    "fueltank_weight_in_kilograms": [50.0, 50.0]
                },
                "engine_status": { "all_engines": { "running": true } },
                "local_time": { "day_of_year": 150, "time_in_24_hours": 14.5 },
                "weather": {
                    "definition": "vfr_scattered",
                    "vertical_speed_in_thermal_in_feet_per_minute": 200.0,
                    "wave_height_in_meters": 1.0,
                    "wave_direction_in_degrees": 270.0,
                    "terrain_state": "dry",
                    "variation_across_region_percentage": 10.0,
                    "evolution_over_time_enum": "static"
                }
            }))
        );
    }

    #[test]
    fn other_starts_use_the_right_keys() {
        let air = Flight::new(
            c172(),
            FlightStart::AirLatLon {
                latitude: 47.5,
                longitude: -122.3,
                elevation_m_msl: 1500.0,
                heading_true: 90.0,
                speed: AirStartSpeed::Cruise,
                pitch_degrees: None,
            },
        );
        assert_eq!(
            air.to_json()
                .map(|json| parsed(&json)["lle_air_start"].clone()),
            Ok(json!({
                "latitude": 47.5, "longitude": -122.3, "elevation_in_meters": 1500.0,
                "heading_true": 90.0, "speed_mode": "cruise"
            }))
        );
        let boat = Flight::new(
            c172(),
            FlightStart::Boat {
                boat: BoatType::Carrier,
                placement: BoatPlacement::OnDeck(BoatPosition::Catapult2),
                location: Some((36.0, -76.0)),
            },
        );
        assert_eq!(
            boat.to_json()
                .map(|json| parsed(&json)["boat_start"].clone()),
            Ok(json!({
                "boat_name": "carrier", "start_position": "catapult_2",
                "boat_location": { "latitude": 36.0, "longitude": -76.0 }
            }))
        );
        let towed = Flight::new(
            c172(),
            kbos_22l(RunwayApproach::Tow(RunwayTow::Tug { aircraft: c172() })),
        );
        assert_eq!(
            towed
                .to_json()
                .map(|json| parsed(&json)["runway_start"]["tow_type"].clone()),
            Ok(json!("tug"))
        );
    }

    /// Laminar's page says `speed_enum`, which X-Plane 12.4.4 refuses; it reads `speed_mode`
    /// (SDK discrepancy 21).
    #[test]
    fn preset_air_speed_is_sent_as_speed_mode() {
        for (speed, name) in [
            (AirStartSpeed::ShortFieldApproach, "short_field_approach"),
            (AirStartSpeed::NormalApproach, "normal_approach"),
            (AirStartSpeed::Cruise, "cruise"),
        ] {
            let flight = Flight::new(
                c172(),
                FlightStart::AirLatLon {
                    latitude: 47.5,
                    longitude: -122.3,
                    elevation_m_msl: 1500.0,
                    heading_true: 90.0,
                    speed,
                    pitch_degrees: None,
                },
            );
            let start = flight
                .to_json()
                .map(|json| parsed(&json)["lle_air_start"].clone());
            assert_eq!(
                start.as_ref().map(|start| start["speed_mode"].clone()),
                Ok(json!(name))
            );
            assert_eq!(
                start.map(|start| start.get("speed_enum").is_none()),
                Ok(true)
            );
        }
    }

    #[test]
    fn time_and_real_weather_use_the_right_keys() {
        let mut flight = Flight::new(
            c172(),
            kbos_22l(RunwayApproach::Final {
                nautical_miles: 5.0,
            }),
        );
        flight.time = Some(FlightTime::Preset(TimePreset::Night));
        flight.weather = Some(FlightWeather::Real);
        let json = flight.to_json().map(|json| parsed(&json));
        assert_eq!(
            json.as_ref().map(|json| json["time_enum"].clone()),
            Ok(json!("night"))
        );
        assert_eq!(
            json.as_ref().map(|json| json["weather"].clone()),
            Ok(json!("use_real_weather"))
        );
        assert_eq!(
            json.map(|json| json["runway_start"]["final_distance_in_nautical_miles"].clone()),
            Ok(json!(5.0))
        );
    }

    #[test]
    fn update_has_no_aircraft_or_start() {
        let update = FlightUpdate {
            engines_running: Some(false),
            ..FlightUpdate::default()
        };
        assert_eq!(
            update.to_json().map(|json| parsed(&json)),
            Ok(json!({ "engine_status": { "all_engines": { "running": false } } }))
        );
        assert_eq!(FlightUpdate::default().to_json(), Ok("{}".to_owned()));
    }

    #[test]
    fn out_of_range_fields_are_named() {
        let bad_latitude = Flight::new(
            c172(),
            FlightStart::GroundLatLon {
                latitude: 91.0,
                longitude: 0.0,
                heading_true: 0.0,
            },
        );
        assert!(matches!(
            bad_latitude.to_json(),
            Err(FlightError::OutOfRange {
                field: "start.latitude",
                ..
            })
        ));
        let nan_heading = Flight::new(
            c172(),
            FlightStart::GroundLatLon {
                latitude: 0.0,
                longitude: 0.0,
                heading_true: f64::NAN,
            },
        );
        assert!(matches!(
            nan_heading.to_json(),
            Err(FlightError::OutOfRange {
                field: "start.heading_true",
                ..
            })
        ));
        let mut late = Flight::new(c172(), kbos_22l(RunwayApproach::Threshold));
        late.time = Some(FlightTime::Gmt {
            day_of_year: 366,
            hours: 1.0,
        });
        assert!(matches!(
            late.to_json(),
            Err(FlightError::OutOfRange {
                field: "time.day_of_year",
                ..
            })
        ));
    }

    #[test]
    fn bad_counts_and_empty_names_are_refused() {
        let mut no_fuel = Flight::new(c172(), kbos_22l(RunwayApproach::Threshold));
        no_fuel.weight = Some(FlightWeight {
            payload_kg: vec![],
            fuel_tank_kg: vec![],
        });
        assert_eq!(
            no_fuel.to_json(),
            Err(FlightError::Count {
                field: "weight.fuel_tank_kg",
                count: 0,
                min: 1,
                max: 9
            })
        );
        let no_ramp = Flight::new(
            c172(),
            FlightStart::Ramp {
                airport_id: "KPDX".to_owned(),
                ramp: String::new(),
            },
        );
        assert_eq!(
            no_ramp.to_json(),
            Err(FlightError::Empty {
                field: "start.ramp"
            })
        );
        let no_path = Flight::new(AircraftSpec::new(""), kbos_22l(RunwayApproach::Threshold));
        assert_eq!(
            no_path.to_json(),
            Err(FlightError::Empty {
                field: "aircraft.path"
            })
        );
    }
}
