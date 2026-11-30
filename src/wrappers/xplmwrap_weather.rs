//! Wrapper for the `XPLMWeather` C header: X-Plane 12's weather, read and (experimentally) set.
//!
//! # When to call
//!
//! The SDK says every weather call, reading included, "should be called only during the
//! pre-flight loop callback" (a flight loop in the *before flight model* phase), and not every
//! frame. This crate can't check that.
//!
//! # Reading isn't an echo
//!
//! [`weather_at_location`] returns the output of X-Plane's weather simulation, not any report fed
//! into it. Never expect to read back exactly what was set, even at the same place.
//!
//! # Units
//!
//! Numbers carry their unit in the field name: `_c` degrees Celsius, `_pa` pascals, `_m` metres,
//! `_ft` feet, `_nm` nautical miles, `_m_per_s` metres per second, `_true` degrees true, `_s`
//! seconds. Ratios are 0 to 1.

use std::ffi::{CString, c_char};

use xplm_oxide_sys::xplm_weather as xplmweather;

use crate::utils::c_buf_to_string;
use crate::wrappers::xplmwrap_utilities::{SdkVersion, get_versions};

/// The number of wind layers (`XPLM_NUM_WIND_LAYERS`).
pub const WIND_LAYERS: usize = 13;
/// The number of cloud layers (`XPLM_NUM_CLOUD_LAYERS`).
pub const CLOUD_LAYERS: usize = 3;
/// The number of temperature and dewpoint layers (`XPLM_NUM_TEMPERATURE_LAYERS`).
///
/// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
#[cfg(feature = "xplm420")]
pub const TEMPERATURE_LAYERS: usize = 13;
/// The default radius of a weather report set with `update_weather` (`XPLM_DEFAULT_WXR_RADIUS_NM`).
///
/// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
#[cfg(feature = "xplm420")]
pub const DEFAULT_REPORT_RADIUS_NM: f32 = 30.0;
/// The default height limit of a weather report set with `update_weather`
/// (`XPLM_DEFAULT_WXR_LIMIT_MSL_FT`).
///
/// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
#[cfg(feature = "xplm420")]
pub const DEFAULT_REPORT_LIMIT_MSL_FT: f32 = 10_000.0;

/// What this crate sends for "no temperature" (`XPLM_TEMP_UNDEFINED_LAYER`): below absolute zero.
const TEMPERATURE_UNDEFINED_C: f32 = -274.0;
/// Absolute zero. X-Plane ignores a temperature at or below it, and reports "none" that way.
const ABSOLUTE_ZERO_C: f32 = -273.15;
/// What this crate sends for "no wind layer" (`XPLM_WIND_UNDEFINED_LAYER`), as the layer's speed.
const WIND_UNDEFINED: f32 = -1.0;

/// Why a weather call was refused before reaching X-Plane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WeatherError {
    /// The airport ID contains a NUL byte, so it can't be passed to X-Plane.
    AirportIdContainsNul(String),
}

impl std::fmt::Display for WeatherError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AirportIdContainsNul(id) => write!(f, "airport ID contains a NUL byte: {id:?}"),
        }
    }
}

impl std::error::Error for WeatherError {}

fn airport_cstring(airport_id: &str) -> Result<CString, WeatherError> {
    CString::new(airport_id).map_err(|_| WeatherError::AirportIdContainsNul(airport_id.to_owned()))
}

// ==============================================================
// Types

/// A wind layer (`XPLMWeatherInfoWinds_t`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WindLayer {
    /// The layer's altitude, metres above mean sea level.
    pub altitude_msl_m: f32,
    /// Wind speed, metres per second.
    pub speed_m_per_s: f32,
    /// The direction the wind comes from, degrees true.
    pub direction_true: f32,
    /// Gust speed, metres per second: the total speed in a gust, not the increase.
    pub gust_speed_m_per_s: f32,
    /// Shear, degrees: the wind direction varies by half of this either way.
    pub shear_degrees: f32,
    /// Clear-air turbulence, ratio.
    pub turbulence: f32,
}

/// A cloud layer (`XPLMWeatherInfoClouds_t`). Coverage 0 is no cloud.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CloudLayer {
    /// The cloud type, as X-Plane's number (the header calls it a "float enum" and doesn't list the
    /// values).
    pub cloud_type: f32,
    /// Coverage, ratio.
    pub coverage: f32,
    /// The tops, metres above mean sea level.
    pub top_msl_m: f32,
    /// The base, metres above mean sea level.
    pub base_msl_m: f32,
}

/// The weather at a point (`XPLMWeatherInfo_t`).
///
/// When reading, X-Plane fills in everything it knows. When setting (with `update_weather`), the
/// fields marked *read only* are ignored, and `None` means "not given": X-Plane derives the value
/// from the rest. [`WeatherInfo::default`] has nothing given.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherInfo {
    /// Temperature at the altitude. When setting, used with the altitude to offset the standard
    /// atmosphere at every height.
    pub temperature_c: Option<f32>,
    /// Dewpoint at the altitude, as for `temperature_c`.
    pub dewpoint_c: Option<f32>,
    /// Pressure at the altitude (when setting: the station's QNH). `None` when setting uses
    /// `pressure_sea_level_pa` instead.
    pub pressure_pa: Option<f32>,
    /// Precipitation rate at the altitude. *Read only.*
    pub precipitation_rate: f32,
    /// Wind direction at the altitude, degrees true. *Read only.*
    pub wind_direction_true: f32,
    /// Wind speed at the altitude. *Read only.*
    pub wind_speed_m_per_s: f32,
    /// Turbulence at the altitude, ratio. *Read only.*
    pub turbulence: f32,
    /// Wave height.
    pub wave_height_m: f32,
    /// Wave length. *Read only.*
    pub wave_length_m: f32,
    /// The direction waves come from, degrees true.
    pub wave_direction_true: i32,
    /// How fast waves advance. *Read only.*
    pub wave_speed_m_per_s: f32,
    /// Visibility at the surface.
    pub visibility_m: f32,
    /// Precipitation at the surface, ratio.
    pub precipitation_ratio: f32,
    /// Climb rate in thermals.
    pub thermal_climb_m_per_s: f32,
    /// Sea-level pressure. Used when setting only if `pressure_pa` is `None`.
    pub pressure_sea_level_pa: f32,
    /// The wind layers; `None` is a layer that isn't defined.
    pub wind_layers: [Option<WindLayer>; WIND_LAYERS],
    /// The cloud layers.
    pub cloud_layers: [CloudLayer; CLOUD_LAYERS],
    /// Temperatures at fixed heights (the same everywhere: see the dataref
    /// `sim/weather/region/atmosphere_alt_levels_m`); `None` is not given.
    ///
    /// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`). On an older X-Plane, reads leave it
    /// all `None` and sets ignore it.
    #[cfg(feature = "xplm420")]
    pub temperature_layers_c: [Option<f32>; TEMPERATURE_LAYERS],
    /// Dewpoints at the same heights, as for `temperature_layers_c`.
    ///
    /// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
    #[cfg(feature = "xplm420")]
    pub dewpoint_layers_c: [Option<f32>; TEMPERATURE_LAYERS],
    /// The tropopause's altitude, metres above mean sea level; `None` when setting derives it.
    ///
    /// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
    #[cfg(feature = "xplm420")]
    pub troposphere_altitude_msl_m: Option<f32>,
    /// The tropopause's temperature (derived along with the altitude when that's `None`).
    ///
    /// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
    #[cfg(feature = "xplm420")]
    pub troposphere_temperature_c: f32,
    /// The report's age; older reports affect the weather less.
    ///
    /// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
    #[cfg(feature = "xplm420")]
    pub age_s: f32,
    /// How far the report reaches, nautical miles.
    ///
    /// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
    #[cfg(feature = "xplm420")]
    pub radius_nm: f32,
    /// How high the report reaches, feet above mean sea level.
    ///
    /// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
    #[cfg(feature = "xplm420")]
    pub max_altitude_msl_ft: f32,
    /// Snow coverage, ratio (the header says "percent (0-1)").
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
    #[cfg(feature = "xplm440")]
    pub snow_coverage: f32,
}

impl Default for WeatherInfo {
    /// Nothing given: every optional value `None`, every layer undefined, no cloud, and the SDK's
    /// default radius and height limit.
    fn default() -> Self {
        Self {
            temperature_c: None,
            dewpoint_c: None,
            pressure_pa: None,
            precipitation_rate: 0.0,
            wind_direction_true: 0.0,
            wind_speed_m_per_s: 0.0,
            turbulence: 0.0,
            wave_height_m: 0.0,
            wave_length_m: 0.0,
            wave_direction_true: 0,
            wave_speed_m_per_s: 0.0,
            visibility_m: 0.0,
            precipitation_ratio: 0.0,
            thermal_climb_m_per_s: 0.0,
            pressure_sea_level_pa: 0.0,
            wind_layers: [None; WIND_LAYERS],
            cloud_layers: [CloudLayer::default(); CLOUD_LAYERS],
            #[cfg(feature = "xplm420")]
            temperature_layers_c: [None; TEMPERATURE_LAYERS],
            #[cfg(feature = "xplm420")]
            dewpoint_layers_c: [None; TEMPERATURE_LAYERS],
            #[cfg(feature = "xplm420")]
            troposphere_altitude_msl_m: None,
            #[cfg(feature = "xplm420")]
            troposphere_temperature_c: 0.0,
            #[cfg(feature = "xplm420")]
            age_s: 0.0,
            #[cfg(feature = "xplm420")]
            radius_nm: DEFAULT_REPORT_RADIUS_NM,
            #[cfg(feature = "xplm420")]
            max_altitude_msl_ft: DEFAULT_REPORT_LIMIT_MSL_FT,
            #[cfg(feature = "xplm440")]
            snow_coverage: 0.0,
        }
    }
}

// ==============================================================
// Conversions to and from the SDK struct

/// A temperature as X-Plane reports it: at or below absolute zero means none.
fn temperature_from_raw(value: f32) -> Option<f32> {
    (value > ABSOLUTE_ZERO_C).then_some(value)
}

fn temperature_to_raw(value: Option<f32>) -> f32 {
    value.unwrap_or(TEMPERATURE_UNDEFINED_C)
}

fn wind_from_raw(raw: &xplmweather::XPLMWeatherInfoWinds_t) -> Option<WindLayer> {
    // A negative speed is an undefined layer.
    (raw.speed >= 0.0).then_some(WindLayer {
        altitude_msl_m: raw.alt_msl,
        speed_m_per_s: raw.speed,
        direction_true: raw.direction,
        gust_speed_m_per_s: raw.gust_speed,
        shear_degrees: raw.shear,
        turbulence: raw.turbulence,
    })
}

fn wind_to_raw(layer: Option<WindLayer>) -> xplmweather::XPLMWeatherInfoWinds_t {
    let layer = layer.unwrap_or(WindLayer {
        speed_m_per_s: WIND_UNDEFINED,
        ..WindLayer::default()
    });
    xplmweather::XPLMWeatherInfoWinds_t {
        alt_msl: layer.altitude_msl_m,
        speed: layer.speed_m_per_s,
        direction: layer.direction_true,
        gust_speed: layer.gust_speed_m_per_s,
        shear: layer.shear_degrees,
        turbulence: layer.turbulence,
    }
}

fn cloud_from_raw(raw: &xplmweather::XPLMWeatherInfoClouds_t) -> CloudLayer {
    CloudLayer {
        cloud_type: raw.cloud_type,
        coverage: raw.coverage,
        top_msl_m: raw.alt_top,
        base_msl_m: raw.alt_base,
    }
}

fn cloud_to_raw(layer: CloudLayer) -> xplmweather::XPLMWeatherInfoClouds_t {
    xplmweather::XPLMWeatherInfoClouds_t {
        cloud_type: layer.cloud_type,
        coverage: layer.coverage,
        alt_top: layer.top_msl_m,
        alt_base: layer.base_msl_m,
    }
}

/// The V2 (XPLM 4.2) fields of `XPLMWeatherInfo_t`, filled in from a `WeatherInfo`.
struct RawV2 {
    temp_layers: [f32; 13],
    dewp_layers: [f32; 13],
    troposphere_alt: f32,
    troposphere_temp: f32,
    age: f32,
    radius_nm: f32,
    max_altitude_msl_ft: f32,
}

#[cfg(not(feature = "xplm420"))]
impl RawV2 {
    /// Without the `xplm420` feature: nothing given.
    const NOT_GIVEN: Self = Self {
        temp_layers: [TEMPERATURE_UNDEFINED_C; 13],
        dewp_layers: [TEMPERATURE_UNDEFINED_C; 13],
        troposphere_alt: 0.0,
        troposphere_temp: 0.0,
        age: 0.0,
        radius_nm: 0.0,
        max_altitude_msl_ft: 0.0,
    };
}

impl WeatherInfo {
    /// This weather as the SDK struct, with `struct_size` set (see `info_struct_size`).
    fn to_raw(self, struct_size: i32) -> xplmweather::XPLMWeatherInfo_t {
        let v2 = raw_v2(&self);
        xplmweather::XPLMWeatherInfo_t {
            structSize: struct_size,
            temperature_alt: temperature_to_raw(self.temperature_c),
            dewpoint_alt: temperature_to_raw(self.dewpoint_c),
            // 0 tells X-Plane to use the sea-level pressure.
            pressure_alt: self.pressure_pa.unwrap_or(0.0),
            precip_rate_alt: self.precipitation_rate,
            wind_dir_alt: self.wind_direction_true,
            wind_spd_alt: self.wind_speed_m_per_s,
            turbulence_alt: self.turbulence,
            wave_height: self.wave_height_m,
            wave_length: self.wave_length_m,
            wave_dir: self.wave_direction_true,
            wave_speed: self.wave_speed_m_per_s,
            visibility: self.visibility_m,
            precip_rate: self.precipitation_ratio,
            thermal_climb: self.thermal_climb_m_per_s,
            pressure_sl: self.pressure_sea_level_pa,
            wind_layers: self.wind_layers.map(wind_to_raw),
            cloud_layers: self.cloud_layers.map(cloud_to_raw),
            temp_layers: v2.temp_layers,
            dewp_layers: v2.dewp_layers,
            troposphere_alt: v2.troposphere_alt,
            troposphere_temp: v2.troposphere_temp,
            age: v2.age,
            radius_nm: v2.radius_nm,
            max_altitude_msl_ft: v2.max_altitude_msl_ft,
            snow_coverage_pct: raw_snow_coverage(&self),
        }
    }

    /// The weather in the SDK struct X-Plane filled in.
    fn from_raw(raw: &xplmweather::XPLMWeatherInfo_t) -> Self {
        Self {
            temperature_c: temperature_from_raw(raw.temperature_alt),
            dewpoint_c: temperature_from_raw(raw.dewpoint_alt),
            pressure_pa: (raw.pressure_alt > 0.0).then_some(raw.pressure_alt),
            precipitation_rate: raw.precip_rate_alt,
            wind_direction_true: raw.wind_dir_alt,
            wind_speed_m_per_s: raw.wind_spd_alt,
            turbulence: raw.turbulence_alt,
            wave_height_m: raw.wave_height,
            wave_length_m: raw.wave_length,
            wave_direction_true: raw.wave_dir,
            wave_speed_m_per_s: raw.wave_speed,
            visibility_m: raw.visibility,
            precipitation_ratio: raw.precip_rate,
            thermal_climb_m_per_s: raw.thermal_climb,
            pressure_sea_level_pa: raw.pressure_sl,
            wind_layers: raw.wind_layers.each_ref().map(wind_from_raw),
            cloud_layers: raw.cloud_layers.each_ref().map(cloud_from_raw),
            #[cfg(feature = "xplm420")]
            temperature_layers_c: raw.temp_layers.map(temperature_from_raw),
            #[cfg(feature = "xplm420")]
            dewpoint_layers_c: raw.dewp_layers.map(temperature_from_raw),
            #[cfg(feature = "xplm420")]
            troposphere_altitude_msl_m: (raw.troposphere_alt > 0.0).then_some(raw.troposphere_alt),
            #[cfg(feature = "xplm420")]
            troposphere_temperature_c: raw.troposphere_temp,
            #[cfg(feature = "xplm420")]
            age_s: raw.age,
            #[cfg(feature = "xplm420")]
            radius_nm: raw.radius_nm,
            #[cfg(feature = "xplm420")]
            max_altitude_msl_ft: raw.max_altitude_msl_ft,
            #[cfg(feature = "xplm440")]
            snow_coverage: raw.snow_coverage_pct,
        }
    }
}

// The bindings always have every field. Without the feature that adds a field to `WeatherInfo`,
// the raw field gets its "not given" value, and `info_struct_size` keeps X-Plane from reading it
// anyway.

/// The V2 (XPLM 4.2) fields of `info`, as the SDK wants them.
#[cfg(feature = "xplm420")]
fn raw_v2(info: &WeatherInfo) -> RawV2 {
    RawV2 {
        temp_layers: info.temperature_layers_c.map(temperature_to_raw),
        dewp_layers: info.dewpoint_layers_c.map(temperature_to_raw),
        // 0 tells X-Plane to derive the tropopause.
        troposphere_alt: info.troposphere_altitude_msl_m.unwrap_or(0.0),
        troposphere_temp: info.troposphere_temperature_c,
        age: info.age_s,
        radius_nm: info.radius_nm,
        max_altitude_msl_ft: info.max_altitude_msl_ft,
    }
}

#[cfg(not(feature = "xplm420"))]
fn raw_v2(_info: &WeatherInfo) -> RawV2 {
    RawV2::NOT_GIVEN
}

#[cfg(feature = "xplm440")]
fn raw_snow_coverage(info: &WeatherInfo) -> f32 {
    info.snow_coverage
}

#[cfg(not(feature = "xplm440"))]
fn raw_snow_coverage(_info: &WeatherInfo) -> f32 {
    0.0
}

// ==============================================================
// Struct versions

/// The `structSize` to send: the largest struct version both this build and the running X-Plane
/// know. V1 (XPLM 4.0) ends before `temp_layers`; V2 (4.2) before `snow_coverage_pct`; 4.4 is
/// the whole struct.
fn info_struct_size(enabled: SdkVersion, running_xplm: i32) -> i32 {
    let knows = |level: SdkVersion| enabled >= level && level.is_supported_by(running_xplm);
    let size = if knows(SdkVersion::V440) {
        size_of::<xplmweather::XPLMWeatherInfo_t>()
    } else if knows(SdkVersion::V420) {
        std::mem::offset_of!(xplmweather::XPLMWeatherInfo_t, snow_coverage_pct)
    } else {
        std::mem::offset_of!(xplmweather::XPLMWeatherInfo_t, temp_layers)
    };
    crate::utils::len_to_c_int(size)
}

thread_local! {
    /// `info_struct_size` for this build and the running X-Plane, worked out once.
    static STRUCT_SIZE: std::cell::OnceCell<i32> = const { std::cell::OnceCell::new() };
}

/// The `structSize` to send to the running X-Plane.
fn struct_size_for_running_xplane() -> i32 {
    STRUCT_SIZE.with(|size| {
        *size.get_or_init(|| {
            let (_, running_xplm, _) = get_versions();
            info_struct_size(SdkVersion::ENABLED, running_xplm)
        })
    })
}

// ==============================================================
// Reading

/// The buffer size `XPLMGetMETARForAirport` needs (`XPLMFixedString150_t`).
const METAR_LEN: usize = 150;

/// The last METAR X-Plane downloaded for an airport (`XPLMGetMETARForAirport`), e.g. for
/// `"KBOS"`.
///
/// **Not the current weather there:** it may have changed a lot since. `None` if X-Plane has no
/// METAR for it, which is always the case unless real weather is on. Call it from a
/// before-flight-model flight loop (see the [module docs](self)), not every frame.
///
/// # Errors
///
/// [`WeatherError::AirportIdContainsNul`] if `airport_id` contains a NUL byte.
pub fn metar_for_airport(airport_id: &str) -> Result<Option<String>, WeatherError> {
    let c_id = airport_cstring(airport_id)?;
    let mut metar = xplmweather::XPLMFixedString150_t {
        buffer: [0; METAR_LEN],
    };
    // SAFETY: a valid C string, and a 150-byte buffer as the header requires; X-Plane writes a
    // NUL-terminated string into it.
    unsafe { xplmweather::XPLMGetMETARForAirport(c_id.as_ptr(), &raw mut metar) };
    Ok(metar_from_buffer(&metar.buffer))
}

/// The METAR in the buffer X-Plane filled in; `None` for an empty one.
fn metar_from_buffer(buffer: &[c_char]) -> Option<String> {
    let metar = c_buf_to_string(buffer);
    (!metar.trim().is_empty()).then_some(metar)
}

/// The weather at a point, and whether it's from a nearby airport's METAR.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeatherAtLocation {
    /// The simulated weather there.
    pub info: WeatherInfo,
    /// Whether X-Plane found detailed weather (an airport's METAR) for the point. Either way,
    /// `info` is the best X-Plane has.
    pub detailed: bool,
}

/// The weather X-Plane is simulating at a point (`XPLMGetWeatherAtLocation`).
///
/// `latitude` and `longitude` in degrees, `altitude_m` above mean sea level. It only works within
/// the region around the user; further away the numbers aren't meaningful. Call it from a
/// before-flight-model flight loop (see the [module docs](self)), not every frame.
#[must_use]
pub fn weather_at_location(latitude: f64, longitude: f64, altitude_m: f64) -> WeatherAtLocation {
    let mut raw = WeatherInfo::default().to_raw(struct_size_for_running_xplane());
    // SAFETY: a writable `XPLMWeatherInfo_t` with `structSize` set to a version this X-Plane
    // knows, so it writes no further than that.
    let detailed = unsafe {
        xplmweather::XPLMGetWeatherAtLocation(latitude, longitude, altitude_m, &raw mut raw)
    };
    WeatherAtLocation {
        info: WeatherInfo::from_raw(&raw),
        detailed: detailed != 0,
    }
}

// ==============================================================
// Setting (experimental in the SDK), in batches

/// How a batch of weather changes is applied when it ends (`XPLMEndWeatherUpdate`).
///
/// `WeatherUpdateMode::default()` replaces everything this plugin set before, from the next time
/// X-Plane recalculates the weather.
///
/// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
#[cfg(feature = "xplm420")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WeatherUpdateMode {
    /// `true` adds to (or changes) the reports this plugin set before; `false` erases them all
    /// first.
    pub incremental: bool,
    /// `true` recalculates the weather now; `false` uses the new reports from the next
    /// recalculation (currently in one to two minutes), so the weather doesn't jump.
    pub immediately: bool,
}

/// The weather changes in one batch: given to the closure of [`update_weather`].
///
/// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
#[cfg(feature = "xplm420")]
pub struct WeatherBatch<'a> {
    backend: &'a mut dyn WeatherBackend,
}

#[cfg(feature = "xplm420")]
impl WeatherBatch<'_> {
    /// Add a weather report at a point (`XPLMSetWeatherAtLocation`): one sample for X-Plane's
    /// simulation, not an override.
    ///
    /// `ground_altitude_msl_m` is the reporting station's elevation, used to calibrate QNH; the
    /// report reaches from sea level up to `info.max_altitude_msl_ft`, and out to `info.radius_nm`.
    /// Erase it later with exactly the same `latitude` and `longitude`.
    pub fn set_at_location(
        &mut self,
        latitude: f64,
        longitude: f64,
        ground_altitude_msl_m: f64,
        info: &WeatherInfo,
    ) {
        let mut raw = info.to_raw(struct_size_for_running_xplane());
        self.backend
            .set_at_location(latitude, longitude, ground_altitude_msl_m, &mut raw);
    }

    /// Remove the report this plugin set at a point (`XPLMEraseWeatherAtLocation`). The
    /// coordinates must be exactly those it was set with. It doesn't make the weather there
    /// clear.
    pub fn erase_at_location(&mut self, latitude: f64, longitude: f64) {
        self.backend.erase_at_location(latitude, longitude);
    }

    /// Set an airport's weather (`XPLMSetWeatherAtAirport`), replacing reports from other sources
    /// (e.g. downloaded METARs) for it.
    ///
    /// # Errors
    ///
    /// [`WeatherError::AirportIdContainsNul`] if `airport_id` contains a NUL byte.
    pub fn set_at_airport(
        &mut self,
        airport_id: &str,
        info: &WeatherInfo,
    ) -> Result<(), WeatherError> {
        let c_id = airport_cstring(airport_id)?;
        let mut raw = info.to_raw(struct_size_for_running_xplane());
        self.backend.set_at_airport(&c_id, &mut raw);
        Ok(())
    }

    /// Remove the weather this plugin set at an airport (`XPLMEraseWeatherAtAirport`), so other
    /// sources are used again. It doesn't make the weather there clear.
    ///
    /// # Errors
    ///
    /// [`WeatherError::AirportIdContainsNul`] if `airport_id` contains a NUL byte.
    pub fn erase_at_airport(&mut self, airport_id: &str) -> Result<(), WeatherError> {
        let c_id = airport_cstring(airport_id)?;
        self.backend.erase_at_airport(&c_id);
        Ok(())
    }
}

/// Change the weather: `changes` sets and erases weather reports in one batch
/// (`XPLMBeginWeatherUpdate` … `XPLMEndWeatherUpdate`).
///
/// The batch always ends before this returns, even if `changes` panics, as the SDK requires (a
/// batch must begin and end in the same callback, or it's discarded). **Experimental** in the
/// SDK. Call it from a before-flight-model flight loop (see the [module docs](self)), not every
/// frame.
///
/// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
///
/// # Examples
///
/// ```no_run
/// use xplm_oxide::prelude::*;
///
/// // Fog at KSEA from now on, replacing whatever this plugin set before.
/// let fog = WeatherInfo { visibility_m: 300.0, ..WeatherInfo::default() };
/// let immediately = WeatherUpdateMode { incremental: false, immediately: true };
/// update_weather(immediately, |batch| {
///     if let Err(err) = batch.set_at_airport("KSEA", &fog) {
///         log!("could not set the weather: {err}\n");
///     }
/// });
/// ```
#[cfg(feature = "xplm420")]
pub fn update_weather(mode: WeatherUpdateMode, changes: impl FnOnce(&mut WeatherBatch<'_>)) {
    run_batch(&mut XPlaneWeather, mode, changes);
}

/// `update_weather` with the X-Plane calls behind `backend`, so the batching can be unit tested.
#[cfg(feature = "xplm420")]
fn run_batch(
    backend: &mut dyn WeatherBackend,
    mode: WeatherUpdateMode,
    changes: impl FnOnce(&mut WeatherBatch<'_>),
) {
    backend.begin();
    // Ends the batch when dropped: after `changes` returns, or while a panic in it unwinds.
    let guard = EndBatch { backend, mode };
    changes(&mut WeatherBatch {
        backend: &mut *guard.backend,
    });
}

/// Ends a weather batch when dropped.
#[cfg(feature = "xplm420")]
struct EndBatch<'a> {
    backend: &'a mut dyn WeatherBackend,
    mode: WeatherUpdateMode,
}

#[cfg(feature = "xplm420")]
impl Drop for EndBatch<'_> {
    fn drop(&mut self) {
        self.backend.end(self.mode);
    }
}

/// The SDK's weather-setting calls; `XPlaneWeather` makes them, tests record them.
#[cfg(feature = "xplm420")]
trait WeatherBackend {
    fn begin(&mut self);
    fn end(&mut self, mode: WeatherUpdateMode);
    fn set_at_location(
        &mut self,
        latitude: f64,
        longitude: f64,
        ground_altitude_msl_m: f64,
        info: &mut xplmweather::XPLMWeatherInfo_t,
    );
    fn erase_at_location(&mut self, latitude: f64, longitude: f64);
    fn set_at_airport(&mut self, airport_id: &CString, info: &mut xplmweather::XPLMWeatherInfo_t);
    fn erase_at_airport(&mut self, airport_id: &CString);
}

/// The real weather calls.
#[cfg(feature = "xplm420")]
struct XPlaneWeather;

#[cfg(feature = "xplm420")]
impl WeatherBackend for XPlaneWeather {
    fn begin(&mut self) {
        // SAFETY: plain call; `run_batch` always pairs it with `end` before returning.
        unsafe { xplmweather::XPLMBeginWeatherUpdate() };
    }

    fn end(&mut self, mode: WeatherUpdateMode) {
        // SAFETY: plain call, after `begin` in the same callback.
        unsafe {
            xplmweather::XPLMEndWeatherUpdate(
                i32::from(mode.incremental),
                i32::from(mode.immediately),
            );
        }
    }

    fn set_at_location(
        &mut self,
        latitude: f64,
        longitude: f64,
        ground_altitude_msl_m: f64,
        info: &mut xplmweather::XPLMWeatherInfo_t,
    ) {
        // SAFETY: a valid `XPLMWeatherInfo_t` with `structSize` set to a version this X-Plane
        // knows; X-Plane reads it during the call.
        unsafe {
            xplmweather::XPLMSetWeatherAtLocation(latitude, longitude, ground_altitude_msl_m, info);
        }
    }

    fn erase_at_location(&mut self, latitude: f64, longitude: f64) {
        // SAFETY: plain call with numbers.
        unsafe { xplmweather::XPLMEraseWeatherAtLocation(latitude, longitude) };
    }

    fn set_at_airport(&mut self, airport_id: &CString, info: &mut xplmweather::XPLMWeatherInfo_t) {
        // SAFETY: a valid C string, and a valid `XPLMWeatherInfo_t` as in `set_at_location`.
        unsafe { xplmweather::XPLMSetWeatherAtAirport(airport_id.as_ptr(), info) };
    }

    fn erase_at_airport(&mut self, airport_id: &CString) {
        // SAFETY: a valid C string for the call.
        unsafe { xplmweather::XPLMEraseWeatherAtAirport(airport_id.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_info_sends_nothing() {
        let raw = WeatherInfo::default().to_raw(0);
        assert!(raw.temperature_alt <= ABSOLUTE_ZERO_C);
        assert!(raw.dewpoint_alt <= ABSOLUTE_ZERO_C);
        assert_eq!(raw.pressure_alt.to_bits(), 0.0_f32.to_bits());
        assert!(raw.wind_layers.iter().all(|layer| layer.speed < 0.0));
        assert!(raw.temp_layers.iter().all(|&t| t <= ABSOLUTE_ZERO_C));
        assert_eq!(raw.troposphere_alt.to_bits(), 0.0_f32.to_bits());
    }

    #[test]
    fn info_round_trips_through_the_sdk_struct() {
        let mut info = WeatherInfo {
            temperature_c: Some(15.0),
            dewpoint_c: Some(-2.5),
            pressure_pa: Some(101_325.0),
            visibility_m: 9_999.0,
            wave_direction_true: 270,
            ..WeatherInfo::default()
        };
        info.wind_layers[0] = Some(WindLayer {
            altitude_msl_m: 1_000.0,
            speed_m_per_s: 5.0,
            direction_true: 250.0,
            gust_speed_m_per_s: 8.0,
            shear_degrees: 10.0,
            turbulence: 0.1,
        });
        info.cloud_layers[1] = CloudLayer {
            cloud_type: 2.0,
            coverage: 0.5,
            top_msl_m: 3_000.0,
            base_msl_m: 1_500.0,
        };
        #[cfg(feature = "xplm420")]
        {
            info.temperature_layers_c[3] = Some(-10.0);
            info.troposphere_altitude_msl_m = Some(11_000.0);
        }
        assert_eq!(WeatherInfo::from_raw(&info.to_raw(0)), info);
    }

    #[test]
    fn undefined_markers_read_as_none() {
        let mut raw = WeatherInfo::default().to_raw(0);
        raw.temperature_alt = ABSOLUTE_ZERO_C;
        raw.wind_layers[2].speed = -0.5;
        let info = WeatherInfo::from_raw(&raw);
        assert_eq!(info.temperature_c, None);
        assert_eq!(info.wind_layers[2], None);
        assert_eq!(info.pressure_pa, None);
    }

    #[test]
    fn struct_size_is_the_newest_both_sides_know() {
        let v1 = crate::utils::len_to_c_int(std::mem::offset_of!(
            xplmweather::XPLMWeatherInfo_t,
            temp_layers
        ));
        let v2 = crate::utils::len_to_c_int(std::mem::offset_of!(
            xplmweather::XPLMWeatherInfo_t,
            snow_coverage_pct
        ));
        let full = crate::utils::len_to_c_int(size_of::<xplmweather::XPLMWeatherInfo_t>());
        assert!(v1 < v2 && v2 < full);
        // The running X-Plane limits it…
        assert_eq!(info_struct_size(SdkVersion::V440, 412), v1);
        assert_eq!(info_struct_size(SdkVersion::V440, 430), v2);
        assert_eq!(info_struct_size(SdkVersion::V440, 440), full);
        // …and so does the build.
        assert_eq!(info_struct_size(SdkVersion::V400, 440), v1);
        assert_eq!(info_struct_size(SdkVersion::V420, 440), v2);
    }

    #[test]
    fn metar_is_read_from_the_buffer() {
        let text = "KBOS 271554Z 25010KT 10SM FEW050 12/03 A3001";
        let mut buffer: [c_char; METAR_LEN] = [0; METAR_LEN];
        for (slot, byte) in buffer.iter_mut().zip(text.bytes()) {
            *slot = c_char::from_ne_bytes(byte.to_ne_bytes());
        }
        assert_eq!(metar_from_buffer(&buffer), Some(text.to_owned()));
        assert_eq!(metar_from_buffer(&[0; METAR_LEN]), None);
    }

    #[test]
    fn nul_in_airport_id_is_refused_before_x_plane_is_called() {
        assert_eq!(
            metar_for_airport("KB\0S"),
            Err(WeatherError::AirportIdContainsNul("KB\0S".to_owned()))
        );
    }

    /// Records the weather calls instead of making them.
    #[cfg(feature = "xplm420")]
    #[derive(Default)]
    struct Recorder {
        calls: Vec<String>,
    }

    #[cfg(feature = "xplm420")]
    impl WeatherBackend for Recorder {
        fn begin(&mut self) {
            self.calls.push("begin".to_owned());
        }
        fn end(&mut self, mode: WeatherUpdateMode) {
            self.calls
                .push(format!("end {} {}", mode.incremental, mode.immediately));
        }
        fn set_at_location(
            &mut self,
            latitude: f64,
            longitude: f64,
            _: f64,
            info: &mut xplmweather::XPLMWeatherInfo_t,
        ) {
            self.calls.push(format!(
                "set {latitude} {longitude} vis {}",
                info.visibility
            ));
        }
        fn erase_at_location(&mut self, latitude: f64, longitude: f64) {
            self.calls.push(format!("erase {latitude} {longitude}"));
        }
        fn set_at_airport(&mut self, airport_id: &CString, _: &mut xplmweather::XPLMWeatherInfo_t) {
            self.calls.push(format!("set {airport_id:?}"));
        }
        fn erase_at_airport(&mut self, airport_id: &CString) {
            self.calls.push(format!("erase {airport_id:?}"));
        }
    }

    #[cfg(feature = "xplm420")]
    #[test]
    fn batch_begins_runs_and_ends_in_order() {
        let mut recorder = Recorder::default();
        let mode = WeatherUpdateMode {
            incremental: true,
            immediately: false,
        };
        run_batch(&mut recorder, mode, |batch| {
            batch.erase_at_location(1.0, 2.0);
            let _ = batch.erase_at_airport("KSEA");
            // Refused before the backend is called.
            assert!(batch.erase_at_airport("K\0SEA").is_err());
        });
        assert_eq!(
            recorder.calls,
            ["begin", "erase 1 2", "erase \"KSEA\"", "end true false"]
        );
    }

    #[cfg(feature = "xplm420")]
    #[test]
    fn batch_ends_even_if_the_closure_panics() {
        let mut recorder = Recorder::default();
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_batch(&mut recorder, WeatherUpdateMode::default(), |_| {
                panic!("expected panic inside a weather batch");
            });
        }));
        assert!(unwound.is_err());
        assert_eq!(recorder.calls, ["begin", "end false false"]);
    }
}
