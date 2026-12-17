//! Flight descriptions for `init_flight` and `update_flight` (XPLM 4.3), and the JSON they become.
//!
//! The format is Laminar's flight initialization JSON:
//! <https://developer.x-plane.com/article/flight-initialization-api/> (X-Plane 12.4.0). The types
//! here make most of its rules impossible to break: a [`Flight`] has exactly one start, one time
//! method and one kind of weather, and a runway start can't have both a final-approach distance and
//! a tow. The rest (ranges, counts, empty names) are checked by [`Flight::to_json`] before X-Plane
//! sees anything; the error names the field.
//!
//! Covered: the aircraft (and livery), all five starts, weight, fuel and the other loads (slung
//! load, JATO, de-ice fluid, …), engines, time, weather (real or a preset scenario), failures and
//! weapons, AI and incursion aircraft, and custom weather (cloud and wind layers).
//!
//! Where X-Plane 12.4.4 doesn't read what Laminar's page says (SDK discrepancy 21), the JSON uses
//! the names X-Plane reads, and the field's docs say so: an air start's preset speed
//! (`speed_mode`), the custom weather altimeter (`altimeter_setting_in_mbar`) and turbulence
//! (`clear_air_turbulence_ratio`), and the cumulonimbus cloud type.
//!
//! Left out: the formation aircraft. Laminar's page has a `formation_aircraft` key, but X-Plane
//! 12.4.4 ignores it, and no form tried gave a formation aircraft (SDK discrepancy 21). Send it
//! with `init_flight_json` if a later X-Plane supports it.
//!
//! Requires X-Plane 12.4.0 (XPLM 4.3, feature `xplm430`).

use serde::Serialize;

use super::livery::{Livery, LiveryError};

// ==============================================================
// Public types

/// An aircraft for a flight: its `.acf` file, and optionally a livery.
///
/// Build it with [`AircraftSpec::new`], then [`with_livery`](AircraftSpec::with_livery) or
/// [`with_livery_index`](AircraftSpec::with_livery_index).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AircraftSpec {
    /// The `.acf` file, **relative to the X-Plane folder**, with `/` separators, e.g.
    /// `"Aircraft/Laminar Research/Cessna 172SP/Cessna_172SP.acf"`. (Unlike `set_users_aircraft`,
    /// which takes a full path.)
    pub path: String,
    /// The livery, by name or number; `None` for the default.
    pub livery: Option<Livery>,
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

    /// The same aircraft with a livery, by its folder name in the aircraft's `liveries` folder.
    #[must_use]
    pub fn with_livery(mut self, name: impl Into<String>) -> Self {
        self.livery = Some(Livery::Name(name.into()));
        self
    }

    /// The same aircraft with a livery by number: 0 is the default, 1 onwards the folders in the
    /// order [`liveries`](super::liveries) lists them.
    ///
    /// `init_flight` and `update_flight` check the number against the aircraft's livery folders
    /// when the flight is sent, and refuse one that doesn't exist
    /// ([`FlightError::LiveryIndex`]); X-Plane itself would quietly use the default livery.
    /// `livery_index` is a key Laminar's format page doesn't list; X-Plane 12.4.4 reads it.
    #[must_use]
    pub fn with_livery_index(mut self, index: u32) -> Self {
        self.livery = Some(Livery::Index(index));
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

/// Payload, fuel and the other loads an aircraft carries.
///
/// X-Plane needs the payload and fuel tank lists every time, **in an update too**, even to change
/// only another field (SDK discrepancy 21), so [`FlightWeight::new`] takes them. (The payload list
/// may be empty when [`payload_total_kg`](Self::payload_total_kg) is set; then it isn't sent.) The other fields
/// are optional: `None` (or an empty list) leaves them to X-Plane.
///
/// # Examples
///
/// ```no_run
/// # use xplm_oxide::prelude::*;
/// let mut weight = FlightWeight::new(vec![80.0, 80.0], vec![50.0, 50.0]);
/// weight.slung_load = Some(SlungLoad::new("path/to/load.obj", 250.0));
/// let mut update = FlightUpdate::default();
/// update.weight = Some(weight);
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FlightWeight {
    /// Kilograms at each payload station, up to 9.
    pub payload_kg: Vec<f64>,
    /// Kilograms in each fuel tank, 1 to 9.
    pub fuel_tank_kg: Vec<f64>,
    /// Kilograms in each external (drop) tank; empty to leave them as they are.
    pub external_fuel_tank_kg: Vec<f64>,
    /// Weight of the JATO (jet-assisted take-off) system, kilograms.
    pub jato_kg: Option<f64>,
    /// Weight that can be jettisoned, kilograms.
    pub jettisonable_kg: Option<f64>,
    /// Weight that can be shifted for control (e.g. on a hang glider), kilograms.
    pub shiftable_kg: Option<f64>,
    /// The whole payload as one weight, kilograms, which X-Plane spreads over the payload
    /// stations itself; it overrides [`payload_kg`](Self::payload_kg). With it set and
    /// `payload_kg` empty, no payload list is sent: X-Plane doesn't need one then.
    ///
    /// Sends `legacy_payload_weight_in_kilograms`, a key Laminar's format page doesn't list;
    /// X-Plane 12.4.4 reads it.
    pub payload_total_kg: Option<f64>,
    /// Moves the centre of gravity by shifting [`payload_total_kg`](Self::payload_total_kg)
    /// between the stations, metres; positive moves it aft. Only with `payload_total_kg`.
    ///
    /// X-Plane 12.4.4 moves it much less than the offset, since it can only move the payload. In
    /// a C172 with 150 kg, +0.3 m moved it 0.074 m aft, but −0.3 m gave the same stations as no
    /// offset (maybe the payload was already as far forward as the stations allow). Sends
    /// `legacy_cg_offset_in_meters`, a key Laminar's format page doesn't list.
    pub payload_cg_offset_m: Option<f64>,
    /// A load hanging under the aircraft. See [`SlungLoad`] for what the aircraft needs.
    pub slung_load: Option<SlungLoad>,
    /// A slung load by weight only, kilograms: X-Plane hangs its own red and white checkered
    /// cube, sized from the weight. Not with [`slung_load`](Self::slung_load).
    ///
    /// The aircraft needs a slung load set up, X-Plane caps the weight, and a load already
    /// hanging stays, as for [`SlungLoad`].
    /// Sends `slung_weight_in_kilograms`, a key Laminar's format page doesn't list; X-Plane
    /// 12.4.4 reads it.
    pub slung_weight_kg: Option<f64>,
    /// How long the de-ice fluid protects the aircraft, minutes.
    pub deice_holdover_minutes: Option<f64>,
    /// De-ice fluid on board, litres.
    pub deice_fluid_liters: Option<f64>,
    /// Oxygen bottle pressure, millibars.
    pub oxygen_pressure_mbar: Option<f64>,
}

impl FlightWeight {
    /// Kilograms at each payload station (up to 9) and in each fuel tank (1 to 9), with nothing
    /// else set.
    #[must_use]
    pub fn new(payload_kg: Vec<f64>, fuel_tank_kg: Vec<f64>) -> Self {
        Self {
            payload_kg,
            fuel_tank_kg,
            external_fuel_tank_kg: Vec::new(),
            jato_kg: None,
            jettisonable_kg: None,
            shiftable_kg: None,
            payload_total_kg: None,
            payload_cg_offset_m: None,
            slung_load: None,
            slung_weight_kg: None,
            deice_holdover_minutes: None,
            deice_fluid_liters: None,
            oxygen_pressure_mbar: None,
        }
    }
}

/// A load hanging under the aircraft: an object and its weight. X-Plane needs both.
///
/// **The aircraft must be set up for a slung load** in Plane Maker (Weight & Balance: the
/// jettisonable load marked SLUNG, a maximum jettisonable load, an attach point and a cable
/// length). Otherwise X-Plane accepts the load and nothing hangs. **X-Plane caps the weight at the
/// aircraft's maximum jettisonable load, without an error:** in X-Plane 12.4.4, a 200 kg load on
/// an aircraft with a 200 lb maximum weighed 90.7 kg (plan 36).
///
/// **A slung load stays.** In X-Plane 12.4.4 a new flight started with the previous flight's
/// load still hanging, and a later [`slung_weight_kg`](FlightWeight::slung_weight_kg) hung X-Plane's
/// cube while that load stayed as well. Taking a load off hasn't been tried yet.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SlungLoad {
    /// The load's `.obj` file, **relative to the X-Plane folder**, with `/` separators, e.g.
    /// `"Resources/default scenery/sim objects/chocks/chock_large.obj"`. (Laminar's page doesn't
    /// say; seen in X-Plane 12.4.4.)
    pub obj_path: String,
    /// The load's weight, kilograms.
    pub weight_kg: f64,
}

impl SlungLoad {
    /// The object at `obj_path`, weighing `weight_kg` kilograms.
    #[must_use]
    pub fn new(obj_path: impl Into<String>, weight_kg: f64) -> Self {
        Self {
            obj_path: obj_path.into(),
            weight_kg,
        }
    }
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
#[non_exhaustive]
pub enum FlightWeather {
    /// Download and use real weather.
    Real,
    /// Download and use real weather, for the sim's own date and time or for the real world's.
    ///
    /// Sends `time_source`, a key Laminar's format page doesn't list; X-Plane 12.4.4 reads it
    /// (`sim/weather/region/rwx_time_source` follows it).
    RealAt(RealWeatherClock),
    /// A weather scenario.
    Scenario(WeatherScenario),
}

/// Whose clock real weather follows: the weather for the sim's date and time, or for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RealWeatherClock {
    /// The weather at the sim's date and time (`"sim_clock"`).
    SimClock,
    /// The weather now, in the real world (`"real_world"`).
    RealWorld,
}

/// A weather scenario: a preset or custom definition, plus the conditions X-Plane needs with
/// either. Every field is sent: X-Plane refuses a scenario without them, a custom one too (SDK
/// discrepancy 21).
///
/// # Examples
///
/// ```no_run
/// # use xplm_oxide::prelude::*;
/// let mut scenario = WeatherScenario::new(WeatherDefinition::Preset(WeatherPreset::VfrBroken));
/// scenario.terrain = TerrainState::LightlyWet;
/// let mut update = FlightUpdate::default();
/// update.weather = Some(FlightWeather::Scenario(scenario));
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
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

impl WeatherScenario {
    /// `definition` in calm conditions: no thermals or waves, dry ground, the same weather
    /// everywhere, and no change over time. Set the fields to change them.
    #[must_use]
    pub fn new(definition: WeatherDefinition) -> Self {
        Self {
            definition,
            thermal_vertical_speed_fpm: 0.0,
            wave_height_m: 0.0,
            wave_direction_true: 0.0,
            terrain: TerrainState::Dry,
            variation_across_region_percent: 0.0,
            evolution: WeatherEvolution::Static,
        }
    }
}

/// What a weather scenario is made of: a preset, or layers of your own.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum WeatherDefinition {
    /// One of X-Plane's presets.
    Preset(WeatherPreset),
    /// Your own clouds and wind.
    Custom(CustomWeather),
}

/// Weather of your own: visibility, temperature, pressure, rain, clouds and wind, at a point.
///
/// # Examples
///
/// ```no_run
/// # use xplm_oxide::prelude::*;
/// let mut weather = CustomWeather::new(47.45, -122.31, 130.0, 20.0);
/// weather.altimeter_mbar = Some(1005.0);
/// weather.clouds.push(FlightCloudLayer::new(CloudType::Cumulus, 0.4, 4000.0, 7000.0));
/// let mut wind = FlightWindLayer::new(3000.0, 15.0, 260.0);
/// wind.gust_increase_kt = Some(10.0);
/// weather.wind.push(wind);
/// let scenario = WeatherScenario::new(WeatherDefinition::Custom(weather));
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct CustomWeather {
    /// Where the weather is defined: latitude, degrees, -90 to 90.
    pub latitude: f64,
    /// Longitude, degrees, -180 to 180.
    pub longitude: f64,
    /// Elevation of that point, metres.
    pub elevation_m: f64,
    /// Visibility, kilometres.
    pub visibility_km: f64,
    /// Temperature, °C; `None` for the standard atmosphere (15 °C at sea level).
    pub temperature_c: Option<f64>,
    /// Altimeter setting (QNH), millibars (the same as hectopascals); `None` for 1013.25.
    ///
    /// Sent as `altimeter_setting_in_mbar`. Laminar's page says `altimeter_setting_in_hpa`,
    /// which X-Plane 12.4.4 ignores (SDK discrepancy 21).
    pub altimeter_mbar: Option<f64>,
    /// How hard it rains, 0 to 1; `None` for none.
    pub precipitation_ratio: Option<f64>,
    /// Cloud layers, at most 3.
    pub clouds: Vec<FlightCloudLayer>,
    /// Wind layers, at most 13.
    pub wind: Vec<FlightWindLayer>,
}

impl CustomWeather {
    /// Weather defined at `latitude`, `longitude` (degrees) and `elevation_m` (metres), with
    /// `visibility_km` kilometres of visibility and nothing else set.
    #[must_use]
    pub fn new(latitude: f64, longitude: f64, elevation_m: f64, visibility_km: f64) -> Self {
        Self {
            latitude,
            longitude,
            elevation_m,
            visibility_km,
            temperature_c: None,
            altimeter_mbar: None,
            precipitation_ratio: None,
            clouds: Vec::new(),
            wind: Vec::new(),
        }
    }
}

/// A layer of cloud in a flight's custom weather. X-Plane needs every field.
///
/// (Not the weather module's `CloudLayer`, which is what `XPLMGetWeatherAtLocation` reports, in
/// metres.)
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct FlightCloudLayer {
    /// The kind of cloud.
    pub kind: CloudType,
    /// How much of the sky it covers, 0 to 1.
    pub cover_ratio: f64,
    /// Its base, feet above sea level.
    pub base_ft_msl: f64,
    /// Its top, feet above sea level; at least the base.
    pub top_ft_msl: f64,
}

impl FlightCloudLayer {
    /// `kind` covering `cover_ratio` (0 to 1) of the sky, from `base_ft_msl` to `top_ft_msl`.
    #[must_use]
    pub fn new(kind: CloudType, cover_ratio: f64, base_ft_msl: f64, top_ft_msl: f64) -> Self {
        Self {
            kind,
            cover_ratio,
            base_ft_msl,
            top_ft_msl,
        }
    }
}

/// A kind of cloud.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudType {
    /// High, thin ice cloud.
    Cirrus,
    /// Flat, layered cloud.
    Stratus,
    /// Heaped cloud.
    Cumulus,
    /// Thunderstorm cloud. (Sent as `cumulonimbus`; Laminar's page spells it `cumulunimbus`,
    /// which X-Plane 12.4.4 refuses, SDK discrepancy 21.)
    Cumulonimbus,
}

/// A layer of wind in a flight's custom weather.
///
/// (Not the weather module's `WindLayer`, which is what `XPLMGetWeatherAtLocation` reports, in
/// metres and metres per second, with the total gust speed.)
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct FlightWindLayer {
    /// The layer's altitude, feet above sea level.
    pub altitude_ft_msl: f64,
    /// Wind speed, knots.
    pub speed_kt: f64,
    /// Where it blows from, degrees true, 0 to 360.
    pub direction_true: f64,
    /// How much stronger the gusts are, knots; `None` for no gusts.
    pub gust_increase_kt: Option<f64>,
    /// Wind shear, degrees, 0 to 360: the wind direction varies by half of this either way.
    /// `None` for none.
    pub shear_degrees: Option<f64>,
    /// Clear-air turbulence, 0 to 1; `None` for none.
    ///
    /// Sent as `clear_air_turbulence_ratio`. Laminar's page says `turbulence_ratio`, which
    /// X-Plane 12.4.4 ignores (SDK discrepancy 21).
    pub turbulence_ratio: Option<f64>,
}

impl FlightWindLayer {
    /// Wind at `altitude_ft_msl` feet, `speed_kt` knots from `direction_true` degrees, with no
    /// gusts, shear or turbulence.
    #[must_use]
    pub fn new(altitude_ft_msl: f64, speed_kt: f64, direction_true: f64) -> Self {
        Self {
            altitude_ft_msl,
            speed_kt,
            direction_true,
            gust_increase_kt: None,
            shear_degrees: None,
            turbulence_ratio: None,
        }
    }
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

/// Failures to set up: what to fix first, random failures, and individual systems.
///
/// # Examples
///
/// ```no_run
/// # use xplm_oxide::prelude::*;
/// let mut failures = Failures::new(true);
/// failures
///     .failures
///     .push(Failure::new("fuel_water", FailureMode::AtAltitudeFeet(5000.0)));
/// let mut update = FlightUpdate::default();
/// update.failures = Some(failures);
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Failures {
    /// Whether to fix every system before setting these failures. X-Plane needs it said either
    /// way (Laminar's page says it defaults to `true`; X-Plane 12.4.4 refuses failures without
    /// it, SDK discrepancy 21).
    pub fix_everything: bool,
    /// Mean time between random failures, hours; 0 turns random failures off. `None` leaves it as
    /// it is.
    pub mean_time_between_failures_hours: Option<f64>,
    /// Individual systems to fail (or keep working).
    pub failures: Vec<Failure>,
}

impl Failures {
    /// Fix every system first, or not, with nothing else set.
    #[must_use]
    pub fn new(fix_everything: bool) -> Self {
        Self {
            fix_everything,
            mean_time_between_failures_hours: None,
            failures: Vec::new(),
        }
    }
}

/// One system's failure: its name and when it fails.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Failure {
    /// X-Plane's name for the system, e.g. `"fuel_water"`. Usually the failure dataref's name
    /// without `sim/operation/failures/rel_` (`fuel_water` for `…/rel_fuel_water`), but not
    /// always: inverter 1 is `inverter0`, while its dataref is `rel_invert0`. X-Plane **ignores a
    /// name it doesn't know** without refusing the flight, so check the dataref afterwards.
    pub name: String,
    /// When it fails.
    pub mode: FailureMode,
}

impl Failure {
    /// The system called `name`, failing as `mode` says.
    #[must_use]
    pub fn new(name: impl Into<String>, mode: FailureMode) -> Self {
        Self {
            name: name.into(),
            mode,
        }
    }
}

/// When a system fails (the failure dataref's value in brackets).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FailureMode {
    /// Never fails (0).
    AlwaysWork,
    /// Fails at random, on average after this many hours (1).
    MeanTimeHours(f64),
    /// Fails after exactly this many hours (2).
    ExactTimeHours(f64),
    /// Fails at this indicated airspeed, knots (3).
    AtSpeedKnots(f64),
    /// Fails at this altitude, feet (4).
    AtAltitudeFeet(f64),
    /// Fails when its trigger command runs (5).
    AtCommandTrigger,
    /// Failed now (6).
    Inoperative,
}

/// A weapon to load on a hardpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Weapon {
    /// The hardpoint's index, as numbered in Plane Maker.
    pub hardpoint: u32,
    /// The `.wpn` file's name, e.g. `"AIM_9M_Sidewinder.wpn"`. X-Plane looks in the aircraft's
    /// folder first, then in its own.
    pub file_name: String,
}

impl Weapon {
    /// The weapon in `file_name` on hardpoint `hardpoint`.
    #[must_use]
    pub fn new(hardpoint: u32, file_name: impl Into<String>) -> Self {
        Self {
            hardpoint,
            file_name: file_name.into(),
        }
    }
}

/// An AI aircraft to add, and what it does.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct AiAircraft {
    /// The aircraft (relative to the X-Plane folder, as for the user's).
    pub aircraft: AircraftSpec,
    /// What it does.
    pub mission: AiMission,
}

impl AiAircraft {
    /// `aircraft`, flying `mission`.
    #[must_use]
    pub fn new(aircraft: AircraftSpec, mission: AiMission) -> Self {
        Self { aircraft, mission }
    }
}

/// What an AI aircraft does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiMission {
    /// Flies under air traffic control.
    Atc,
    /// Fights on the red team.
    CombatRed,
    /// Fights on the blue team.
    CombatBlue,
    /// Fights on the green team.
    CombatGreen,
    /// Fights on the gold team.
    CombatGold,
}

/// An aircraft that gets in the user's way, for practising emergencies; or clearing one.
///
/// In X-Plane 12.4.4 only arming was seen to work: `RunwayArm` places the aircraft on the ground
/// holding short of the runway, but `RunwayExecute` didn't move it onto the runway (on the runway
/// or on final), and `Clear` didn't remove it. X-Plane accepts all three; Laminar's page doesn't
/// say when an incursion runs (SDK discrepancy 21). The incursion failure datarefs
/// (`sim/operation/failures/rel_rwy_incursion_1`, …) stay 0 throughout.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Incursion {
    /// An aircraft crosses the user's path in the air.
    Flight(AircraftSpec),
    /// An aircraft waits near the runway, holding short, ready to cross it.
    RunwayArm(AircraftSpec),
    /// The armed aircraft crosses the runway. (No visible effect in X-Plane 12.4.4.)
    RunwayExecute(AircraftSpec),
    /// Clear the incursion. Needs no aircraft (X-Plane 12.4.4 accepts it without one, but left the
    /// armed aircraft in place).
    Clear,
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
    /// Whether the flight starts with the engines running, for a new flight only; `None` for
    /// X-Plane's default.
    ///
    /// Sends `start_with_running_engines`, a key Laminar's format page doesn't list. X-Plane
    /// 12.4.4 reads it at the top level of a new flight (`false` gave cold engines on a runway
    /// and a ground start), but ignores it in an update. In every case tried (runway and ground
    /// starts, on and off) it did the same as [`engines_running`](Self::engines_running), in the
    /// engine datarefs and in what could be seen (plan 36); no reason to prefer it was found.
    pub start_with_running_engines: Option<bool>,
    /// When; `None` for X-Plane's default.
    pub time: Option<FlightTime>,
    /// The weather; `None` for X-Plane's default.
    pub weather: Option<FlightWeather>,
    /// Failures; `None` for X-Plane's default.
    pub failures: Option<Failures>,
    /// Weapons to load; empty for the aircraft's defaults.
    pub weapons: Vec<Weapon>,
    /// AI aircraft to add; empty for X-Plane's own (from its AI aircraft settings).
    pub ai_aircraft: Vec<AiAircraft>,
    /// An incursion; `None` for none.
    pub incursion: Option<Incursion>,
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
            start_with_running_engines: None,
            time: None,
            weather: None,
            failures: None,
            weapons: Vec::new(),
            ai_aircraft: Vec::new(),
            incursion: None,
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
        validate_shared(&self.shared())
    }

    /// Every aircraft in the flight: the user's, then the AI and incursion aircraft. For the
    /// livery check when the flight is sent.
    pub(crate) fn aircraft_specs(&self) -> Vec<&AircraftSpec> {
        let mut specs = vec![&self.aircraft];
        specs.extend(self.shared().aircraft_specs());
        specs
    }

    fn shared(&self) -> Shared<'_> {
        Shared {
            weight: self.weight.as_ref(),
            engines_running: self.engines_running,
            time: self.time.as_ref(),
            weather: self.weather.as_ref(),
            failures: self.failures.as_ref(),
            weapons: &self.weapons,
            ai_aircraft: &self.ai_aircraft,
            incursion: self.incursion.as_ref(),
        }
    }

    fn to_wire(&self) -> WireFlight {
        let mut wire = WireFlight {
            aircraft: Some(WireAircraft::from(&self.aircraft)),
            start_with_running_engines: self.start_with_running_engines,
            ..WireFlight::default()
        };
        wire.set_start(&self.start);
        wire.set_shared(&self.shared());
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
    /// Failures to set.
    pub failures: Option<Failures>,
    /// Weapons to load; empty to leave them as they are.
    pub weapons: Vec<Weapon>,
    /// AI aircraft to add; empty to leave them as they are.
    pub ai_aircraft: Vec<AiAircraft>,
    /// An incursion to start, or `Incursion::Clear` to end one.
    pub incursion: Option<Incursion>,
}

impl FlightUpdate {
    /// The update as Laminar's JSON, after checking it.
    ///
    /// # Errors
    ///
    /// A [`FlightError`] naming the first field that's out of range.
    pub fn to_json(&self) -> Result<String, FlightError> {
        let shared = self.shared();
        validate_shared(&shared)?;
        let mut wire = WireFlight::default();
        wire.set_shared(&shared);
        to_json_string(&wire)
    }

    /// The AI and incursion aircraft in the update. For the livery check when it's sent.
    pub(crate) fn aircraft_specs(&self) -> Vec<&AircraftSpec> {
        self.shared().aircraft_specs()
    }

    fn shared(&self) -> Shared<'_> {
        Shared {
            weight: self.weight.as_ref(),
            engines_running: self.engines_running,
            time: self.time.as_ref(),
            weather: self.weather.as_ref(),
            failures: self.failures.as_ref(),
            weapons: &self.weapons,
            ai_aircraft: &self.ai_aircraft,
            incursion: self.incursion.as_ref(),
        }
    }
}

/// The fields a new flight and an update share, borrowed, so they're checked and written by
/// the same code.
struct Shared<'a> {
    weight: Option<&'a FlightWeight>,
    engines_running: Option<bool>,
    time: Option<&'a FlightTime>,
    weather: Option<&'a FlightWeather>,
    failures: Option<&'a Failures>,
    weapons: &'a [Weapon],
    ai_aircraft: &'a [AiAircraft],
    incursion: Option<&'a Incursion>,
}

impl<'a> Shared<'a> {
    /// The AI aircraft, then the incursion's aircraft (`Clear` has none).
    fn aircraft_specs(&self) -> Vec<&'a AircraftSpec> {
        let ai = self.ai_aircraft.iter().map(|ai| &ai.aircraft);
        let incursion = self.incursion.and_then(|incursion| match incursion {
            Incursion::Flight(spec)
            | Incursion::RunwayArm(spec)
            | Incursion::RunwayExecute(spec) => Some(spec),
            Incursion::Clear => None,
        });
        ai.chain(incursion).collect()
    }
}

/// Why a [`Flight`] or [`FlightUpdate`] was refused before reaching X-Plane.
///
/// More reasons may be added in minor releases, so a `match` on it needs a `_` arm.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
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
    /// A field was set without another one it needs.
    NeedsField {
        /// The field set, e.g. `"weight.payload_cg_offset_m"`.
        field: &'static str,
        /// The field it needs, e.g. `"weight.payload_total_kg"`.
        needs: &'static str,
    },
    /// Two fields were set that can't be used together.
    ConflictingFields {
        /// One field, e.g. `"weight.slung_weight_kg"`.
        field: &'static str,
        /// The other, e.g. `"weight.slung_load"`.
        other: &'static str,
    },
    /// A livery number is past the aircraft's last livery folder, checked when the flight is
    /// sent (`init_flight`, `update_flight`).
    LiveryIndex {
        /// The number given.
        index: u32,
        /// How many livery folders the aircraft has now (the highest valid number).
        count: usize,
    },
    /// An aircraft's `liveries` folder couldn't be read, to check a livery number.
    Liveries(LiveryError),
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
            Self::NeedsField { field, needs } => write!(f, "{field} needs {needs} too"),
            Self::ConflictingFields { field, other } => {
                write!(f, "{field} can't be used with {other}")
            }
            Self::LiveryIndex { index, count } => write!(
                f,
                "livery {index} doesn't exist; the aircraft has liveries 0 to {count}"
            ),
            Self::Liveries(err) => write!(f, "{err}"),
            Self::Json(err) => write!(f, "could not write the flight JSON: {err}"),
        }
    }
}

impl std::error::Error for FlightError {}

// ==============================================================
// Checks

/// The widest range for a number with no stated limits: any finite value.
const ANY: (f64, f64) = (f64::MIN, f64::MAX);
/// Any finite amount from zero up.
const NON_NEGATIVE: (f64, f64) = (0.0, f64::MAX);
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

fn validate_shared(shared: &Shared<'_>) -> Result<(), FlightError> {
    if let Some(weight) = shared.weight {
        validate_weight(weight)?;
    }
    if let Some(time) = shared.time {
        validate_time(*time)?;
    }
    if let Some(FlightWeather::Scenario(scenario)) = shared.weather {
        validate_scenario(scenario)?;
    }
    if let Some(failures) = shared.failures {
        validate_failures(failures)?;
    }
    for weapon in shared.weapons {
        check_not_empty("weapons.file_name", &weapon.file_name)?;
    }
    for ai in shared.ai_aircraft {
        check_not_empty("ai_aircraft.aircraft.path", &ai.aircraft.path)?;
    }
    if let Some((_, Some(aircraft))) = shared.incursion.map(incursion_type) {
        check_not_empty("incursion.aircraft.path", &aircraft.path)?;
    }
    Ok(())
}

fn validate_failures(failures: &Failures) -> Result<(), FlightError> {
    if let Some(hours) = failures.mean_time_between_failures_hours {
        check_range(
            "failures.mean_time_between_failures_hours",
            hours,
            NON_NEGATIVE,
        )?;
    }
    for failure in &failures.failures {
        check_not_empty("failures.name", &failure.name)?;
        match failure.mode {
            // An altitude can be below sea level.
            FailureMode::AtAltitudeFeet(feet) => check_range("failures.value", feet, ANY)?,
            FailureMode::MeanTimeHours(amount)
            | FailureMode::ExactTimeHours(amount)
            | FailureMode::AtSpeedKnots(amount) => {
                check_range("failures.value", amount, NON_NEGATIVE)?;
            }
            FailureMode::AlwaysWork | FailureMode::AtCommandTrigger | FailureMode::Inoperative => {}
        }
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
    // Every weight, volume, time and pressure here is a non-negative amount.
    let lists = [
        ("weight.payload_kg", &weight.payload_kg),
        ("weight.fuel_tank_kg", &weight.fuel_tank_kg),
        (
            "weight.external_fuel_tank_kg",
            &weight.external_fuel_tank_kg,
        ),
    ];
    for (field, list) in lists {
        for &amount in list {
            check_range(field, amount, NON_NEGATIVE)?;
        }
    }
    let optional = [
        ("weight.payload_total_kg", weight.payload_total_kg),
        ("weight.slung_weight_kg", weight.slung_weight_kg),
        ("weight.jato_kg", weight.jato_kg),
        ("weight.jettisonable_kg", weight.jettisonable_kg),
        ("weight.shiftable_kg", weight.shiftable_kg),
        (
            "weight.deice_holdover_minutes",
            weight.deice_holdover_minutes,
        ),
        ("weight.deice_fluid_liters", weight.deice_fluid_liters),
        ("weight.oxygen_pressure_mbar", weight.oxygen_pressure_mbar),
    ];
    for (field, amount) in optional {
        if let Some(amount) = amount {
            check_range(field, amount, NON_NEGATIVE)?;
        }
    }
    if let Some(load) = &weight.slung_load {
        check_not_empty("weight.slung_load.obj_path", &load.obj_path)?;
        check_range("weight.slung_load.weight_kg", load.weight_kg, NON_NEGATIVE)?;
    }
    validate_weight_pairs(weight)
}

/// The weight fields that only make sense with, or without, another one.
fn validate_weight_pairs(weight: &FlightWeight) -> Result<(), FlightError> {
    if let Some(offset) = weight.payload_cg_offset_m {
        // Only tried with a payload total (plan 36), so it isn't sent without one.
        if weight.payload_total_kg.is_none() {
            return Err(FlightError::NeedsField {
                field: "weight.payload_cg_offset_m",
                needs: "weight.payload_total_kg",
            });
        }
        check_range("weight.payload_cg_offset_m", offset, ANY)?;
    }
    // Which of the two X-Plane uses isn't known, so both together are refused.
    if weight.slung_weight_kg.is_some() && weight.slung_load.is_some() {
        return Err(FlightError::ConflictingFields {
            field: "weight.slung_weight_kg",
            other: "weight.slung_load",
        });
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
    )?;
    match &scenario.definition {
        WeatherDefinition::Preset(_) => Ok(()),
        WeatherDefinition::Custom(custom) => validate_custom_weather(custom),
    }
}

/// Cloud and wind layers, from the format.
const MAX_CLOUD_LAYERS: usize = 3;
const MAX_WIND_LAYERS: usize = 13;
/// A ratio: 0 to 1.
const RATIO: (f64, f64) = (0.0, 1.0);
/// A compass direction, degrees.
const DIRECTION: (f64, f64) = (0.0, 360.0);

fn validate_custom_weather(custom: &CustomWeather) -> Result<(), FlightError> {
    check_range("weather.latitude", custom.latitude, (-90.0, 90.0))?;
    check_range("weather.longitude", custom.longitude, (-180.0, 180.0))?;
    check_range("weather.elevation_m", custom.elevation_m, ANY)?;
    check_range("weather.visibility_km", custom.visibility_km, NON_NEGATIVE)?;
    let optional = [
        ("weather.temperature_c", custom.temperature_c, ANY),
        (
            "weather.altimeter_mbar",
            custom.altimeter_mbar,
            NON_NEGATIVE,
        ),
        (
            "weather.precipitation_ratio",
            custom.precipitation_ratio,
            RATIO,
        ),
    ];
    for (field, value, range) in optional {
        if let Some(value) = value {
            check_range(field, value, range)?;
        }
    }
    check_count("weather.clouds", custom.clouds.len(), (0, MAX_CLOUD_LAYERS))?;
    check_count("weather.wind", custom.wind.len(), (0, MAX_WIND_LAYERS))?;
    for cloud in &custom.clouds {
        check_range("weather.clouds.cover_ratio", cloud.cover_ratio, RATIO)?;
        check_range("weather.clouds.base_ft_msl", cloud.base_ft_msl, ANY)?;
        // The top can't be below the base.
        check_range(
            "weather.clouds.top_ft_msl",
            cloud.top_ft_msl,
            (cloud.base_ft_msl, f64::MAX),
        )?;
    }
    for wind in &custom.wind {
        validate_wind_layer(wind)?;
    }
    Ok(())
}

fn validate_wind_layer(wind: &FlightWindLayer) -> Result<(), FlightError> {
    check_range("weather.wind.altitude_ft_msl", wind.altitude_ft_msl, ANY)?;
    check_range("weather.wind.speed_kt", wind.speed_kt, NON_NEGATIVE)?;
    check_range(
        "weather.wind.direction_true",
        wind.direction_true,
        DIRECTION,
    )?;
    let optional = [
        (
            "weather.wind.gust_increase_kt",
            wind.gust_increase_kt,
            NON_NEGATIVE,
        ),
        ("weather.wind.shear_degrees", wind.shear_degrees, DIRECTION),
        (
            "weather.wind.turbulence_ratio",
            wind.turbulence_ratio,
            RATIO,
        ),
    ];
    for (field, value, range) in optional {
        if let Some(value) = value {
            check_range(field, value, range)?;
        }
    }
    Ok(())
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
    /// Not on Laminar's page; X-Plane 12.4.4 reads it in a new flight (plan 36).
    #[serde(skip_serializing_if = "Option::is_none")]
    start_with_running_engines: Option<bool>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    failures: Option<WireFailures>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    weapons: Vec<WireWeapon>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    ai_aircraft: Vec<WireAiAircraft>,
    #[serde(skip_serializing_if = "Option::is_none")]
    incursion: Option<WireIncursion>,
}

#[derive(Debug, Serialize)]
struct WireAiAircraft {
    aircraft: WireAircraft,
    mission: &'static str,
}

impl From<&AiAircraft> for WireAiAircraft {
    fn from(ai: &AiAircraft) -> Self {
        Self {
            aircraft: WireAircraft::from(&ai.aircraft),
            mission: ai.mission.json_name(),
        }
    }
}

#[derive(Debug, Serialize)]
struct WireIncursion {
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    aircraft: Option<WireAircraft>,
}

impl From<&Incursion> for WireIncursion {
    fn from(incursion: &Incursion) -> Self {
        let (kind, aircraft) = incursion_type(incursion);
        Self {
            kind,
            aircraft: aircraft.map(WireAircraft::from),
        }
    }
}

/// An incursion's `type` name, and its aircraft (none for clearing one).
fn incursion_type(incursion: &Incursion) -> (&'static str, Option<&AircraftSpec>) {
    match incursion {
        Incursion::Flight(aircraft) => ("flight_incursion", Some(aircraft)),
        Incursion::RunwayArm(aircraft) => ("runway_incursion_arm", Some(aircraft)),
        Incursion::RunwayExecute(aircraft) => ("runway_incursion_execute", Some(aircraft)),
        Incursion::Clear => ("clear_incursion", None),
    }
}

#[derive(Debug, Serialize)]
struct WireFailures {
    fix_everything: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    mean_time_between_failures_in_hours: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    operation_failures: Vec<WireFailure>,
}

impl From<&Failures> for WireFailures {
    fn from(failures: &Failures) -> Self {
        Self {
            fix_everything: failures.fix_everything,
            mean_time_between_failures_in_hours: failures.mean_time_between_failures_hours,
            operation_failures: failures.failures.iter().map(WireFailure::from).collect(),
        }
    }
}

#[derive(Debug, Serialize)]
struct WireFailure {
    name: String,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<f64>,
}

impl From<&Failure> for WireFailure {
    fn from(failure: &Failure) -> Self {
        let (status, value) = failure_status(failure.mode);
        Self {
            name: failure.name.clone(),
            status,
            value,
        }
    }
}

/// A failure mode's `status` name, and its `value` for the modes that have one. X-Plane needs a
/// value for the timed ones; it accepts the others without one (SDK discrepancy 21).
fn failure_status(mode: FailureMode) -> (&'static str, Option<f64>) {
    match mode {
        FailureMode::AlwaysWork => ("always_work", None),
        FailureMode::MeanTimeHours(hours) => ("fail_mean_time_in_hours", Some(hours)),
        FailureMode::ExactTimeHours(hours) => ("fail_exact_time_in_hours", Some(hours)),
        FailureMode::AtSpeedKnots(knots) => ("fail_at_speed_in_knots", Some(knots)),
        FailureMode::AtAltitudeFeet(feet) => ("fail_at_altitude_in_feet", Some(feet)),
        FailureMode::AtCommandTrigger => ("fail_at_command_trigger", None),
        FailureMode::Inoperative => ("inoperative", None),
    }
}

#[derive(Debug, Serialize)]
struct WireWeapon {
    index: u32,
    filename: String,
}

impl From<&Weapon> for WireWeapon {
    fn from(weapon: &Weapon) -> Self {
        Self {
            index: weapon.hardpoint,
            filename: weapon.file_name.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
struct WireAircraft {
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    livery: Option<String>,
    /// Not on Laminar's page; X-Plane 12.4.4 reads it (plan 36).
    #[serde(skip_serializing_if = "Option::is_none")]
    livery_index: Option<u32>,
}

impl From<&AircraftSpec> for WireAircraft {
    fn from(aircraft: &AircraftSpec) -> Self {
        let (livery, livery_index) = match &aircraft.livery {
            None => (None, None),
            Some(Livery::Name(name)) => (Some(name.clone()), None),
            Some(Livery::Index(index)) => (None, Some(*index)),
        };
        Self {
            path: aircraft.path.clone(),
            livery,
            livery_index,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    payload_weight_in_kilograms: Option<Vec<f64>>,
    fueltank_weight_in_kilograms: Vec<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    external_fueltank_weight_in_kilograms: Vec<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    jato_weight_in_kilograms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    jettisonable_weight_in_kilograms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shiftable_weight_in_kilograms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    legacy_payload_weight_in_kilograms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    legacy_cg_offset_in_meters: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slung_load: Option<WireSlungLoad>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slung_weight_in_kilograms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    deice_holdover_time_in_minutes: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    deice_fluid_in_liters: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    oxygen_pressure_in_millibars: Option<f64>,
}

impl From<&FlightWeight> for WireWeight {
    fn from(weight: &FlightWeight) -> Self {
        // X-Plane needs the payload list unless the payload is given as one total (plan 36).
        let total_only = weight.payload_total_kg.is_some() && weight.payload_kg.is_empty();
        Self {
            payload_weight_in_kilograms: (!total_only).then(|| weight.payload_kg.clone()),
            fueltank_weight_in_kilograms: weight.fuel_tank_kg.clone(),
            external_fueltank_weight_in_kilograms: weight.external_fuel_tank_kg.clone(),
            jato_weight_in_kilograms: weight.jato_kg,
            jettisonable_weight_in_kilograms: weight.jettisonable_kg,
            shiftable_weight_in_kilograms: weight.shiftable_kg,
            legacy_payload_weight_in_kilograms: weight.payload_total_kg,
            legacy_cg_offset_in_meters: weight.payload_cg_offset_m,
            slung_load: weight.slung_load.as_ref().map(|load| WireSlungLoad {
                path_to_obj: load.obj_path.clone(),
                weight_in_kilograms: load.weight_kg,
            }),
            slung_weight_in_kilograms: weight.slung_weight_kg,
            deice_holdover_time_in_minutes: weight.deice_holdover_minutes,
            deice_fluid_in_liters: weight.deice_fluid_liters,
            oxygen_pressure_in_millibars: weight.oxygen_pressure_mbar,
        }
    }
}

#[derive(Debug, Serialize)]
struct WireSlungLoad {
    path_to_obj: String,
    weight_in_kilograms: f64,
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

/// `"use_real_weather"`, real weather with a time source, or a scenario object.
#[derive(Debug, Serialize)]
#[serde(untagged)]
enum WireWeather {
    Real(&'static str),
    RealAt(WireRealWeather),
    Scenario(WireScenario),
}

/// Real weather in the object form, the only one that takes a time source (plan 36).
#[derive(Debug, Serialize)]
struct WireRealWeather {
    use_real_weather: bool,
    time_source: &'static str,
}

#[derive(Debug, Serialize)]
struct WireScenario {
    definition: WireDefinition,
    vertical_speed_in_thermal_in_feet_per_minute: f64,
    wave_height_in_meters: f64,
    wave_direction_in_degrees: f64,
    terrain_state: &'static str,
    variation_across_region_percentage: f64,
    evolution_over_time_enum: &'static str,
}

/// A preset's name, or a custom definition object.
#[derive(Debug, Serialize)]
#[serde(untagged)]
enum WireDefinition {
    Preset(&'static str),
    Custom(WireCustomWeather),
}

/// The key names are X-Plane's, not the page's, where they differ (SDK discrepancy 21).
#[derive(Debug, Serialize)]
struct WireCustomWeather {
    latitude_in_degrees: f64,
    longitude_in_degrees: f64,
    elevation_in_meters: f64,
    visibility_in_kilometers: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature_in_degrees_celsius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    altimeter_setting_in_mbar: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    precipitation_ratio: Option<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    clouds: Vec<WireCloud>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    wind: Vec<WireWind>,
}

impl From<&CustomWeather> for WireCustomWeather {
    fn from(custom: &CustomWeather) -> Self {
        Self {
            latitude_in_degrees: custom.latitude,
            longitude_in_degrees: custom.longitude,
            elevation_in_meters: custom.elevation_m,
            visibility_in_kilometers: custom.visibility_km,
            temperature_in_degrees_celsius: custom.temperature_c,
            altimeter_setting_in_mbar: custom.altimeter_mbar,
            precipitation_ratio: custom.precipitation_ratio,
            clouds: custom.clouds.iter().map(WireCloud::from).collect(),
            wind: custom.wind.iter().map(WireWind::from).collect(),
        }
    }
}

#[derive(Debug, Serialize)]
struct WireCloud {
    #[serde(rename = "type")]
    kind: &'static str,
    cover_ratio: f64,
    bases_in_feet_msl: f64,
    tops_in_feet_msl: f64,
}

impl From<&FlightCloudLayer> for WireCloud {
    fn from(cloud: &FlightCloudLayer) -> Self {
        Self {
            kind: cloud.kind.json_name(),
            cover_ratio: cloud.cover_ratio,
            bases_in_feet_msl: cloud.base_ft_msl,
            tops_in_feet_msl: cloud.top_ft_msl,
        }
    }
}

#[derive(Debug, Serialize)]
struct WireWind {
    altitude_in_feet_msl: f64,
    speed_in_knots: f64,
    direction_in_degrees_true: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    gust_increase_in_knots: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shear_in_degrees: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    clear_air_turbulence_ratio: Option<f64>,
}

impl From<&FlightWindLayer> for WireWind {
    fn from(wind: &FlightWindLayer) -> Self {
        Self {
            altitude_in_feet_msl: wind.altitude_ft_msl,
            speed_in_knots: wind.speed_kt,
            direction_in_degrees_true: wind.direction_true,
            gust_increase_in_knots: wind.gust_increase_kt,
            shear_in_degrees: wind.shear_degrees,
            clear_air_turbulence_ratio: wind.turbulence_ratio,
        }
    }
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

    fn set_shared(&mut self, shared: &Shared<'_>) {
        self.weight = shared.weight.map(WireWeight::from);
        self.engine_status = shared.engines_running.map(|running| WireEngineStatus {
            all_engines: WireAllEngines { running },
        });
        if let Some(time) = shared.time {
            self.set_time(*time);
        }
        self.weather = shared.weather.map(wire_weather);
        self.failures = shared.failures.map(WireFailures::from);
        self.weapons = shared.weapons.iter().map(WireWeapon::from).collect();
        self.ai_aircraft = shared
            .ai_aircraft
            .iter()
            .map(WireAiAircraft::from)
            .collect();
        self.incursion = shared.incursion.map(WireIncursion::from);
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
        FlightWeather::RealAt(clock) => WireWeather::RealAt(WireRealWeather {
            use_real_weather: true,
            time_source: clock.json_name(),
        }),
        FlightWeather::Scenario(scenario) => WireWeather::Scenario(WireScenario {
            definition: match &scenario.definition {
                WeatherDefinition::Preset(preset) => WireDefinition::Preset(preset.json_name()),
                WeatherDefinition::Custom(custom) => {
                    WireDefinition::Custom(WireCustomWeather::from(custom))
                }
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

impl CloudType {
    fn json_name(self) -> &'static str {
        match self {
            Self::Cirrus => "cirrus",
            Self::Stratus => "stratus",
            Self::Cumulus => "cumulus",
            Self::Cumulonimbus => "cumulonimbus",
        }
    }
}

impl AiMission {
    fn json_name(self) -> &'static str {
        match self {
            Self::Atc => "atc",
            Self::CombatRed => "combat_team_red",
            Self::CombatBlue => "combat_team_blue",
            Self::CombatGreen => "combat_team_green",
            Self::CombatGold => "combat_team_gold",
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

impl RealWeatherClock {
    fn json_name(self) -> &'static str {
        match self {
            Self::SimClock => "sim_clock",
            Self::RealWorld => "real_world",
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

    #[test]
    fn livery_by_number_is_written_as_livery_index() {
        let flight = Flight::new(
            c172().with_livery_index(2),
            kbos_22l(RunwayApproach::Threshold),
        );
        let json = flight.to_json().map(|json| parsed(&json));
        assert_eq!(
            json.map(|json| json["aircraft"].clone()),
            Ok(json!({
                "path": "Aircraft/Laminar Research/Cessna 172SP/Cessna_172SP.acf",
                "livery_index": 2,
            }))
        );
    }

    #[test]
    fn aircraft_specs_lists_the_user_ai_and_incursion_aircraft() {
        let ai = AircraftSpec::new("ai.acf").with_livery_index(1);
        let crossing = AircraftSpec::new("crossing.acf");
        let mut flight = Flight::new(c172(), kbos_22l(RunwayApproach::Threshold));
        flight
            .ai_aircraft
            .push(AiAircraft::new(ai.clone(), AiMission::Atc));
        flight.incursion = Some(Incursion::RunwayArm(crossing.clone()));
        assert_eq!(flight.aircraft_specs(), [&c172(), &ai, &crossing]);

        let update = FlightUpdate {
            incursion: Some(Incursion::Clear),
            ..FlightUpdate::default()
        };
        assert!(update.aircraft_specs().is_empty());
    }

    /// An update's JSON, parsed, or its error.
    fn update_json(update: &FlightUpdate) -> Result<Value, FlightError> {
        update.to_json().map(|json| parsed(&json))
    }

    /// An update setting only `weight`.
    fn weight_update(weight: FlightWeight) -> FlightUpdate {
        FlightUpdate {
            weight: Some(weight),
            ..FlightUpdate::default()
        }
    }

    #[test]
    fn real_weather_with_a_clock_is_written_as_an_object() {
        let update = FlightUpdate {
            weather: Some(FlightWeather::RealAt(RealWeatherClock::SimClock)),
            ..FlightUpdate::default()
        };
        assert_eq!(
            update_json(&update).map(|json| json["weather"].clone()),
            Ok(json!({"use_real_weather": true, "time_source": "sim_clock"}))
        );
        let update = FlightUpdate {
            weather: Some(FlightWeather::RealAt(RealWeatherClock::RealWorld)),
            ..FlightUpdate::default()
        };
        assert_eq!(
            update_json(&update).map(|json| json["weather"]["time_source"].clone()),
            Ok(json!("real_world"))
        );
    }

    #[test]
    fn payload_total_without_stations_sends_no_payload_list() {
        let mut weight = FlightWeight::new(Vec::new(), vec![40.0, 40.0]);
        weight.payload_total_kg = Some(150.0);
        weight.payload_cg_offset_m = Some(-0.3);
        assert_eq!(
            update_json(&weight_update(weight)).map(|json| json["weight"].clone()),
            Ok(json!({
                "fueltank_weight_in_kilograms": [40.0, 40.0],
                "legacy_payload_weight_in_kilograms": 150.0,
                "legacy_cg_offset_in_meters": -0.3,
            }))
        );
    }

    #[test]
    fn payload_total_with_stations_sends_both() {
        let mut weight = FlightWeight::new(vec![80.0], vec![40.0]);
        weight.payload_total_kg = Some(150.0);
        let json = update_json(&weight_update(weight));
        assert_eq!(
            json.as_ref()
                .map(|json| json["weight"]["payload_weight_in_kilograms"].clone()),
            Ok(json!([80.0]))
        );
        assert_eq!(
            json.map(|json| json["weight"]["legacy_payload_weight_in_kilograms"].clone()),
            Ok(json!(150.0))
        );
    }

    #[test]
    fn empty_payload_list_is_still_sent_without_a_total() {
        let weight = FlightWeight::new(Vec::new(), vec![40.0]);
        assert_eq!(
            update_json(&weight_update(weight))
                .map(|json| json["weight"]["payload_weight_in_kilograms"].clone()),
            Ok(json!([]))
        );
    }

    #[test]
    fn cg_offset_without_payload_total_is_refused() {
        let mut weight = FlightWeight::new(Vec::new(), vec![40.0]);
        weight.payload_cg_offset_m = Some(0.3);
        assert_eq!(
            update_json(&weight_update(weight)),
            Err(FlightError::NeedsField {
                field: "weight.payload_cg_offset_m",
                needs: "weight.payload_total_kg",
            })
        );
    }

    #[test]
    fn non_finite_cg_offset_is_refused() {
        let mut weight = FlightWeight::new(Vec::new(), vec![40.0]);
        weight.payload_total_kg = Some(150.0);
        weight.payload_cg_offset_m = Some(f64::NAN);
        assert!(matches!(
            update_json(&weight_update(weight)),
            Err(FlightError::OutOfRange {
                field: "weight.payload_cg_offset_m",
                ..
            })
        ));
    }

    #[test]
    fn negative_payload_total_and_slung_weight_are_refused() {
        let mut weight = FlightWeight::new(Vec::new(), vec![40.0]);
        weight.payload_total_kg = Some(-1.0);
        assert!(matches!(
            update_json(&weight_update(weight)),
            Err(FlightError::OutOfRange {
                field: "weight.payload_total_kg",
                ..
            })
        ));
        let mut weight = FlightWeight::new(Vec::new(), vec![40.0]);
        weight.slung_weight_kg = Some(-1.0);
        assert!(matches!(
            update_json(&weight_update(weight)),
            Err(FlightError::OutOfRange {
                field: "weight.slung_weight_kg",
                ..
            })
        ));
    }

    #[test]
    fn slung_weight_is_written_on_its_own() {
        let mut weight = FlightWeight::new(vec![80.0], vec![40.0]);
        weight.slung_weight_kg = Some(50.0);
        assert_eq!(
            update_json(&weight_update(weight))
                .map(|json| json["weight"]["slung_weight_in_kilograms"].clone()),
            Ok(json!(50.0))
        );
    }

    #[test]
    fn slung_weight_with_a_slung_load_is_refused() {
        let mut weight = FlightWeight::new(vec![80.0], vec![40.0]);
        weight.slung_weight_kg = Some(50.0);
        weight.slung_load = Some(SlungLoad::new("load.obj", 200.0));
        assert_eq!(
            update_json(&weight_update(weight)),
            Err(FlightError::ConflictingFields {
                field: "weight.slung_weight_kg",
                other: "weight.slung_load",
            })
        );
    }

    #[test]
    fn start_with_running_engines_is_a_top_level_key_of_a_new_flight() {
        let mut flight = Flight::new(c172(), kbos_22l(RunwayApproach::Threshold));
        flight.start_with_running_engines = Some(false);
        let json = flight.to_json().map(|json| parsed(&json));
        assert_eq!(
            json.as_ref()
                .map(|json| json["start_with_running_engines"].clone()),
            Ok(json!(false))
        );
        // Not engine_status: that's engines_running, a separate field.
        assert_eq!(
            json.map(|json| json.get("engine_status").is_none()),
            Ok(true)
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
        flight.weight = Some(FlightWeight::new(vec![80.0, 80.0], vec![50.0, 50.0]));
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

    /// The weight example from Laminar's page, every field set.
    #[test]
    fn every_weight_field_matches_the_spec() {
        let stations = vec![
            100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0,
        ];
        let mut weight = FlightWeight::new(stations.clone(), stations);
        weight.jato_kg = Some(500.0);
        weight.slung_load = Some(SlungLoad::new("path/to/slung/load.obj", 100.0));
        weight.jettisonable_kg = Some(250.0);
        weight.shiftable_kg = Some(75.0);
        weight.deice_holdover_minutes = Some(60.0);
        weight.oxygen_pressure_mbar = Some(3000.0);
        weight.deice_fluid_liters = Some(1500.0);
        weight.external_fuel_tank_kg = vec![1000.0, 1000.0];
        let update = FlightUpdate {
            weight: Some(weight),
            ..FlightUpdate::default()
        };
        assert_eq!(
            update.to_json().map(|json| parsed(&json)),
            Ok(json!({ "weight": {
                "payload_weight_in_kilograms": [100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0],
                "fueltank_weight_in_kilograms": [100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0],
                "jato_weight_in_kilograms": 500.0,
                "slung_load": {
                    "path_to_obj": "path/to/slung/load.obj",
                    "weight_in_kilograms": 100.0
                },
                "jettisonable_weight_in_kilograms": 250.0,
                "shiftable_weight_in_kilograms": 75.0,
                "deice_holdover_time_in_minutes": 60.0,
                "oxygen_pressure_in_millibars": 3000.0,
                "deice_fluid_in_liters": 1500.0,
                "external_fueltank_weight_in_kilograms": [1000.0, 1000.0]
            }}))
        );
    }

    /// X-Plane refuses a weight without both lists, so both are always written, even an empty
    /// payload list.
    #[test]
    fn weight_always_has_both_lists() {
        let update = FlightUpdate {
            weight: Some(FlightWeight::new(vec![], vec![40.0])),
            ..FlightUpdate::default()
        };
        assert_eq!(
            update.to_json().map(|json| parsed(&json)),
            Ok(json!({ "weight": {
                "payload_weight_in_kilograms": [],
                "fueltank_weight_in_kilograms": [40.0]
            }}))
        );
    }

    #[test]
    fn negative_or_unnamed_loads_are_refused() {
        let mut update = FlightUpdate::default();
        let mut weight = FlightWeight::new(vec![], vec![40.0]);
        weight.deice_fluid_liters = Some(-1.0);
        update.weight = Some(weight.clone());
        assert_eq!(
            update.to_json(),
            Err(FlightError::OutOfRange {
                field: "weight.deice_fluid_liters",
                value: -1.0,
                min: 0.0,
                max: f64::MAX
            })
        );
        weight.deice_fluid_liters = None;
        weight.external_fuel_tank_kg = vec![f64::NAN];
        update.weight = Some(weight.clone());
        assert!(matches!(
            update.to_json(),
            Err(FlightError::OutOfRange {
                field: "weight.external_fuel_tank_kg",
                ..
            })
        ));
        weight.external_fuel_tank_kg = vec![];
        weight.slung_load = Some(SlungLoad::new("", 10.0));
        update.weight = Some(weight);
        assert_eq!(
            update.to_json(),
            Err(FlightError::Empty {
                field: "weight.slung_load.obj_path"
            })
        );
    }

    /// The failures and weapons examples from Laminar's page.
    #[test]
    fn failures_and_weapons_match_the_spec() {
        let mut failures = Failures::new(false);
        failures.mean_time_between_failures_hours = Some(5000.0);
        failures.failures = vec![
            Failure::new("fuel_water", FailureMode::AtSpeedKnots(150.0)),
            Failure::new("inverter0", FailureMode::AtAltitudeFeet(5000.0)),
        ];
        let update = FlightUpdate {
            failures: Some(failures),
            weapons: vec![
                Weapon::new(0, "AIM7-Sparrow.wpn"),
                Weapon::new(1, "AIM9-Sidewinder.wpn"),
            ],
            ..FlightUpdate::default()
        };
        assert_eq!(
            update.to_json().map(|json| parsed(&json)),
            Ok(json!({
                "failures": {
                    "fix_everything": false,
                    "mean_time_between_failures_in_hours": 5000.0,
                    "operation_failures": [
                        { "name": "fuel_water", "status": "fail_at_speed_in_knots", "value": 150.0 },
                        { "name": "inverter0", "status": "fail_at_altitude_in_feet", "value": 5000.0 }
                    ]
                },
                "weapons": [
                    { "index": 0, "filename": "AIM7-Sparrow.wpn" },
                    { "index": 1, "filename": "AIM9-Sidewinder.wpn" }
                ]
            }))
        );
    }

    /// X-Plane accepts these three without a value (probe run 2), and `fix_everything` is always
    /// written, since X-Plane refuses failures without it.
    #[test]
    fn untimed_failures_have_no_value() {
        let mut failures = Failures::new(true);
        failures.failures = vec![
            Failure::new("fuel_water", FailureMode::Inoperative),
            Failure::new("vasi", FailureMode::AlwaysWork),
            Failure::new("rwy_lites", FailureMode::AtCommandTrigger),
        ];
        let update = FlightUpdate {
            failures: Some(failures),
            ..FlightUpdate::default()
        };
        assert_eq!(
            update.to_json().map(|json| parsed(&json)),
            Ok(json!({ "failures": {
                "fix_everything": true,
                "operation_failures": [
                    { "name": "fuel_water", "status": "inoperative" },
                    { "name": "vasi", "status": "always_work" },
                    { "name": "rwy_lites", "status": "fail_at_command_trigger" }
                ]
            }}))
        );
    }

    #[test]
    fn bad_failures_and_weapons_are_refused() {
        let with_failure = |failure: Failure| {
            let mut failures = Failures::new(true);
            failures.failures.push(failure);
            FlightUpdate {
                failures: Some(failures),
                ..FlightUpdate::default()
            }
            .to_json()
        };
        assert_eq!(
            with_failure(Failure::new("", FailureMode::Inoperative)),
            Err(FlightError::Empty {
                field: "failures.name"
            })
        );
        assert!(matches!(
            with_failure(Failure::new("fuel_water", FailureMode::AtSpeedKnots(-1.0))),
            Err(FlightError::OutOfRange {
                field: "failures.value",
                ..
            })
        ));
        // Below sea level is a real altitude.
        assert!(
            with_failure(Failure::new(
                "fuel_water",
                FailureMode::AtAltitudeFeet(-100.0)
            ))
            .is_ok()
        );
        let mut failures = Failures::new(true);
        failures.mean_time_between_failures_hours = Some(f64::INFINITY);
        let random = FlightUpdate {
            failures: Some(failures),
            ..FlightUpdate::default()
        };
        assert!(matches!(
            random.to_json(),
            Err(FlightError::OutOfRange {
                field: "failures.mean_time_between_failures_hours",
                ..
            })
        ));
        let mut flight = Flight::new(c172(), kbos_22l(RunwayApproach::Threshold));
        flight.weapons.push(Weapon::new(0, ""));
        assert_eq!(
            flight.to_json(),
            Err(FlightError::Empty {
                field: "weapons.file_name"
            })
        );
    }

    /// The AI aircraft and incursion examples from Laminar's page.
    #[test]
    fn ai_aircraft_and_incursion_match_the_spec() {
        let update = FlightUpdate {
            ai_aircraft: vec![
                AiAircraft::new(
                    AircraftSpec::new("Aircraft/Laminar Research/Van's Aircraft RV-10/RV-10.acf"),
                    AiMission::Atc,
                ),
                AiAircraft::new(
                    AircraftSpec::new("Aircraft/Laminar Research/F-4 Phantom II/F-4.acf"),
                    AiMission::CombatRed,
                ),
            ],
            incursion: Some(Incursion::RunwayArm(AircraftSpec::new(
                "Aircraft/Laminar Research/Boeing 737-800/b738.acf",
            ))),
            ..FlightUpdate::default()
        };
        assert_eq!(
            update.to_json().map(|json| parsed(&json)),
            Ok(json!({
                "ai_aircraft": [
                    {
                        "aircraft": { "path": "Aircraft/Laminar Research/Van's Aircraft RV-10/RV-10.acf" },
                        "mission": "atc"
                    },
                    {
                        "aircraft": { "path": "Aircraft/Laminar Research/F-4 Phantom II/F-4.acf" },
                        "mission": "combat_team_red"
                    }
                ],
                "incursion": {
                    "aircraft": { "path": "Aircraft/Laminar Research/Boeing 737-800/b738.acf" },
                    "type": "runway_incursion_arm"
                }
            }))
        );
    }

    #[test]
    fn clearing_an_incursion_sends_no_aircraft() {
        let update = FlightUpdate {
            incursion: Some(Incursion::Clear),
            ..FlightUpdate::default()
        };
        assert_eq!(
            update.to_json().map(|json| parsed(&json)),
            Ok(json!({ "incursion": { "type": "clear_incursion" } }))
        );
    }

    #[test]
    fn other_aircraft_need_a_path() {
        let mut flight = Flight::new(c172(), kbos_22l(RunwayApproach::Threshold));
        flight
            .ai_aircraft
            .push(AiAircraft::new(AircraftSpec::new(""), AiMission::Atc));
        assert_eq!(
            flight.to_json(),
            Err(FlightError::Empty {
                field: "ai_aircraft.aircraft.path"
            })
        );
        let update = FlightUpdate {
            incursion: Some(Incursion::Flight(AircraftSpec::new(""))),
            ..FlightUpdate::default()
        };
        assert_eq!(
            update.to_json(),
            Err(FlightError::Empty {
                field: "incursion.aircraft.path"
            })
        );
    }

    /// The page's custom weather example, rebuilt; the scenario's other fields too.
    fn page_custom_weather() -> CustomWeather {
        let mut weather = CustomWeather::new(42.2342, -72.342_423, 500.0, 10.0);
        weather.temperature_c = Some(15.0);
        weather.altimeter_mbar = Some(1013.25);
        weather.precipitation_ratio = Some(0.5);
        weather.clouds.push(FlightCloudLayer::new(
            CloudType::Cumulus,
            0.2,
            5000.0,
            8000.0,
        ));
        let mut wind = FlightWindLayer::new(3000.0, 15.0, 260.0);
        wind.gust_increase_kt = Some(10.0);
        wind.shear_degrees = Some(30.0);
        wind.turbulence_ratio = Some(0.2);
        weather.wind.push(wind);
        weather
    }

    fn update_with_weather(weather: CustomWeather) -> FlightUpdate {
        FlightUpdate {
            weather: Some(FlightWeather::Scenario(WeatherScenario::new(
                WeatherDefinition::Custom(weather),
            ))),
            ..FlightUpdate::default()
        }
    }

    /// The page's example, with X-Plane's names where the page's are ignored
    /// (`altimeter_setting_in_mbar`, `clear_air_turbulence_ratio`), and the scenario fields X-Plane
    /// needs with any definition (SDK discrepancy 21).
    #[test]
    fn custom_weather_uses_x_planes_names() {
        assert_eq!(
            update_with_weather(page_custom_weather())
                .to_json()
                .map(|json| parsed(&json)),
            Ok(json!({ "weather": {
                "definition": {
                    "latitude_in_degrees": 42.2342,
                    "longitude_in_degrees": -72.342_423,
                    "elevation_in_meters": 500.0,
                    "visibility_in_kilometers": 10.0,
                    "temperature_in_degrees_celsius": 15.0,
                    "altimeter_setting_in_mbar": 1013.25,
                    "precipitation_ratio": 0.5,
                    "clouds": [{
                        "type": "cumulus",
                        "cover_ratio": 0.2,
                        "bases_in_feet_msl": 5000.0,
                        "tops_in_feet_msl": 8000.0
                    }],
                    "wind": [{
                        "altitude_in_feet_msl": 3000.0,
                        "speed_in_knots": 15.0,
                        "direction_in_degrees_true": 260.0,
                        "gust_increase_in_knots": 10.0,
                        "shear_in_degrees": 30.0,
                        "clear_air_turbulence_ratio": 0.2
                    }]
                },
                "vertical_speed_in_thermal_in_feet_per_minute": 0.0,
                "wave_height_in_meters": 0.0,
                "wave_direction_in_degrees": 0.0,
                "terrain_state": "dry",
                "variation_across_region_percentage": 0.0,
                "evolution_over_time_enum": "static"
            }}))
        );
    }

    /// The page spells it `cumulunimbus`, which X-Plane refuses.
    #[test]
    fn cumulonimbus_is_spelled_as_x_plane_reads_it() {
        let mut weather = CustomWeather::new(0.0, 0.0, 0.0, 10.0);
        weather.clouds.push(FlightCloudLayer::new(
            CloudType::Cumulonimbus,
            0.5,
            5000.0,
            30000.0,
        ));
        let json = update_with_weather(weather)
            .to_json()
            .map(|json| parsed(&json));
        assert_eq!(
            json.map(|json| json["weather"]["definition"]["clouds"][0]["type"].clone()),
            Ok(json!("cumulonimbus"))
        );
    }

    #[test]
    fn bad_custom_weather_is_refused() {
        let check = |change: fn(&mut CustomWeather)| {
            let mut weather = page_custom_weather();
            change(&mut weather);
            update_with_weather(weather).to_json()
        };
        assert!(matches!(
            check(|weather| weather.latitude = 91.0),
            Err(FlightError::OutOfRange {
                field: "weather.latitude",
                ..
            })
        ));
        assert_eq!(
            check(|weather| weather.clouds = vec![weather.clouds[0]; 4]),
            Err(FlightError::Count {
                field: "weather.clouds",
                count: 4,
                min: 0,
                max: 3
            })
        );
        assert_eq!(
            check(|weather| weather.wind = vec![weather.wind[0]; 14]),
            Err(FlightError::Count {
                field: "weather.wind",
                count: 14,
                min: 0,
                max: 13
            })
        );
        assert!(matches!(
            check(|weather| weather.clouds[0].top_ft_msl = 4000.0),
            Err(FlightError::OutOfRange {
                field: "weather.clouds.top_ft_msl",
                ..
            })
        ));
        assert!(matches!(
            check(|weather| weather.wind[0].turbulence_ratio = Some(1.5)),
            Err(FlightError::OutOfRange {
                field: "weather.wind.turbulence_ratio",
                ..
            })
        ));
        assert!(matches!(
            check(|weather| weather.precipitation_ratio = Some(-0.1)),
            Err(FlightError::OutOfRange {
                field: "weather.precipitation_ratio",
                ..
            })
        ));
    }

    #[test]
    fn bad_counts_and_empty_names_are_refused() {
        let mut no_fuel = Flight::new(c172(), kbos_22l(RunwayApproach::Threshold));
        no_fuel.weight = Some(FlightWeight::new(vec![], vec![]));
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
