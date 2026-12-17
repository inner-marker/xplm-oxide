//! Wrapper for the `XPLMPlanes` C header: the user's aircraft, and the other aircraft in the sim.
//!
//! # When you may change the user's flight
//!
//! X-Plane only allows the user's aircraft to be changed or moved from a command handler, a menu
//! handler, a UI handler (keyboard, mouse), or a flight loop in the *before flight model* phase.
//! **Not** from a flight loop after the flight model, a dataref accessor, or a drawing callback.
//! (SDK 4.4.0-r2's `XPLMProcessing.h` repeats this for `XPLMInitFlight`, `XPLMUpdateFlight`,
//! `XPLMSetUsersAircraft`, `XPLMPlaceUserAtAirport`, `XPLMPlaceUserAtLocation`, and loading a
//! situation or replay.) This crate can't check that; calling these from the wrong place is up to
//! X-Plane to handle.
//!
//! # Messages sent during these calls
//!
//! Loading an aircraft ([`set_users_aircraft`], [`PlanesAccess::set_aircraft_model`], and the
//! flight calls) makes X-Plane send its messages about it (e.g. `XPLM_MSG_PLANE_LOADED`) at once,
//! **before the call returns** (seen in X-Plane 12.4.4: 8 messages for one `set_users_aircraft`).
//! Called from inside one of your plugin's own callbacks (a menu or command handler, a flight
//! loop), the plugin struct is in use then, so the crate keeps the messages and delivers them to
//! `plugin_receive_message` **just after** that callback returns, in order. See
//! `Plugin::plugin_receive_message`.
//!
//! # Paths
//!
//! [`set_users_aircraft`] takes a **full** path to the `.acf` file (as the SDK requires), not one
//! relative to the X-Plane folder. With native paths on (the default, see `#[xplm_plugin]`),
//! that's an ordinary path such as `/Users/pilot/X-Plane 12/Aircraft/…/Cessna_172SP.acf`; build
//! it from `FilePathUtilities::get_system_path`.

use std::cell::{Cell, RefCell};
use std::ffi::{CString, c_char, c_void};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use xplm_oxide_sys::xplm_planes as xplmplanes;

use crate::utils::{c_buf_to_string, catch_panic, len_to_c_int};
use crate::wrappers::xplmwrap_defs::{XPLM_NO_PLUGIN_ID, XPLMPluginID};

// Flights from a description are new in XPLM 4.3.
#[cfg(feature = "xplm430")]
mod flight;
#[cfg(feature = "xplm430")]
pub use flight::*;
#[cfg(feature = "xplm430")]
mod livery;
#[cfg(feature = "xplm430")]
pub use livery::{Livery, LiveryError, liveries};

/// Why a planes call was refused before reaching X-Plane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanesError {
    /// The path isn't valid UTF-8, so it can't be passed to X-Plane.
    PathNotUtf8(PathBuf),
    /// A path or name contains a NUL byte, so it can't be passed to X-Plane.
    ContainsNul(String),
    /// An aircraft index that can't be used here: 0 (the user's aircraft) where only AI aircraft
    /// are allowed, or one too large for X-Plane.
    InvalidIndex(usize),
}

impl std::fmt::Display for PlanesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PathNotUtf8(path) => write!(f, "path is not valid UTF-8: {}", path.display()),
            Self::ContainsNul(text) => write!(f, "contains a NUL byte: {text:?}"),
            Self::InvalidIndex(index) => write!(f, "aircraft index {index} can't be used here"),
        }
    }
}

impl std::error::Error for PlanesError {}

/// A path as a C string for X-Plane.
fn path_to_cstring(path: &Path) -> Result<CString, PlanesError> {
    let text = path
        .to_str()
        .ok_or_else(|| PlanesError::PathNotUtf8(path.to_path_buf()))?;
    text_to_cstring(text)
}

/// Text as a C string for X-Plane.
fn text_to_cstring(text: &str) -> Result<CString, PlanesError> {
    CString::new(text).map_err(|_| PlanesError::ContainsNul(text.to_owned()))
}

// ==============================================================
// USER AIRCRAFT

// `raw_enum!` puts a `cfg` given before `pub enum` on the enum only, not on the `impl` it also
// writes, so the whole thing goes in a gated module and is re-exported.
#[cfg(feature = "xplm430")]
mod init_result {
    use super::xplmplanes;

    raw_enum! {
        /// What `XPLMInitFlight` / `XPLMUpdateFlight` reported (`XPLMInitResult`).
        ///
        /// Requires X-Plane 12.4.0 (XPLM 4.3, feature `xplm430`).
        pub enum InitResult: xplmplanes::XPLMInitResult {
            /// It worked.
            Success = xplmplanes::xplm_Init_Success.cast_signed(),
            /// The description was invalid (e.g. an unknown runway name).
            Invalid = xplmplanes::xplm_Init_Invalid.cast_signed(),
            /// An aircraft couldn't be found or loaded.
            MissingAircraft = xplmplanes::xplm_Init_MissingAircraft.cast_signed(),
            /// A livery couldn't be found or loaded.
            MissingLivery = xplmplanes::xplm_Init_MissingLivery.cast_signed(),
            /// The airport isn't in X-Plane's airport database.
            MissingAirport = xplmplanes::xplm_Init_MissingAirport.cast_signed(),
            /// The ramp start isn't at that airport.
            MissingRamp = xplmplanes::xplm_Init_MissingRamp.cast_signed(),
            /// The runway isn't at that airport.
            MissingRunway = xplmplanes::xplm_Init_MissingRunway.cast_signed(),
        }
    }
}
#[cfg(feature = "xplm430")]
pub use init_result::InitResult;

/// Why [`init_flight`] or [`update_flight`] didn't work.
///
/// X-Plane sends a human-readable reason to the plugin's error callback (see
/// `set_error_callback`); it's for debugging, not for code to parse.
///
/// Requires X-Plane 12.4.0 (XPLM 4.3, feature `xplm430`).
#[cfg(feature = "xplm430")]
#[derive(Debug, Clone, PartialEq)]
pub enum InitFlightError {
    /// The description was refused before X-Plane was called.
    Flight(FlightError),
    /// X-Plane refused it ([`InitResult`], never `Success`).
    XPlane(InitResult),
    /// X-Plane returned a code this crate doesn't know.
    Unknown(i32),
}

#[cfg(feature = "xplm430")]
impl std::fmt::Display for InitFlightError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Flight(err) => write!(f, "invalid flight: {err}"),
            Self::XPlane(result) => write!(f, "X-Plane refused the flight: {result:?}"),
            Self::Unknown(code) => write!(f, "X-Plane returned unknown result {code}"),
        }
    }
}

#[cfg(feature = "xplm430")]
impl std::error::Error for InitFlightError {}

#[cfg(feature = "xplm430")]
impl From<FlightError> for InitFlightError {
    fn from(err: FlightError) -> Self {
        Self::Flight(err)
    }
}

/// Start a new flight, ending the user's current one (`XPLMInitFlight`).
///
/// Only call it where the [module docs](self) allow (e.g. a menu or command handler).
///
/// # Errors
///
/// - [`InitFlightError::Flight`] if `flight` fails its checks (see [`Flight::to_json`]); X-Plane
///   isn't called.
/// - [`InitFlightError::Flight`] with [`FlightError::LiveryIndex`] if a [`Livery::Index`] (the
///   user's aircraft, an AI or an incursion aircraft) is past that aircraft's livery folders as
///   they are now, or [`FlightError::Liveries`] if a `liveries` folder can't be read; X-Plane
///   isn't called.
/// - [`InitFlightError::XPlane`] if X-Plane refuses it, e.g. `MissingAirport`. The current flight
///   carries on.
/// - [`InitFlightError::Unknown`] for a result code this crate doesn't know.
///
/// Requires X-Plane 12.4.0 (XPLM 4.3, feature `xplm430`).
#[cfg(feature = "xplm430")]
pub fn init_flight(flight: &Flight) -> Result<(), InitFlightError> {
    let json = flight.to_json()?;
    livery::check_livery_indexes(flight.aircraft_specs())?;
    init_flight_json(&json)
}

/// Change the current flight: weight, engines, time or weather (`XPLMUpdateFlight`).
///
/// Only call it where the [module docs](self) allow.
///
/// # Errors
///
/// As for [`init_flight`].
///
/// Requires X-Plane 12.4.0 (XPLM 4.3, feature `xplm430`).
#[cfg(feature = "xplm430")]
pub fn update_flight(update: &FlightUpdate) -> Result<(), InitFlightError> {
    let json = update.to_json()?;
    livery::check_livery_indexes(update.aircraft_specs())?;
    update_flight_json(&json)
}

/// Start a new flight from Laminar's JSON, passed to X-Plane as it is (`XPLMInitFlight`).
///
/// Prefer [`init_flight`], which checks a typed [`Flight`] first. This is for keys the types don't
/// cover yet, e.g. ones X-Plane reads that Laminar's
/// [format page](https://developer.x-plane.com/article/flight-initialization-api/) doesn't list.
/// Nothing is checked here: X-Plane parses the JSON, and refuses it (with its reason in `Log.txt`,
/// or the plugin's error callback) if it's malformed. X-Plane may also **ignore a key it doesn't
/// know** without saying so.
///
/// Only call it where the [module docs](self) allow (e.g. a menu or command handler).
///
/// # Errors
///
/// - [`InitFlightError::Flight`] with [`FlightError::Json`] if `json` contains a NUL byte; X-Plane
///   isn't called.
/// - [`InitFlightError::XPlane`] if X-Plane refuses it (`Invalid` for malformed JSON or an unknown
///   value). The current flight carries on.
/// - [`InitFlightError::Unknown`] for a result code this crate doesn't know.
///
/// Requires X-Plane 12.4.0 (XPLM 4.3, feature `xplm430`).
///
/// # Examples
///
/// ```no_run
/// # use xplm_oxide::prelude::*;
/// # fn main() -> Result<(), InitFlightError> {
/// init_flight_json(
///     r#"{"aircraft": {"path": "Aircraft/Laminar Research/Boeing 737-800/b738.acf"},
///         "ramp_start": {"airport_id": "KPDX", "ramp": "A1"}}"#,
/// )?; // from a menu or command handler
/// # Ok(())
/// # }
/// ```
#[cfg(feature = "xplm430")]
pub fn init_flight_json(json: &str) -> Result<(), InitFlightError> {
    let json = json_cstring(json)?;
    // SAFETY: a valid C string for the call; X-Plane parses it before returning.
    init_result(unsafe { xplmplanes::XPLMInitFlight(json.as_ptr()) })
}

/// Change the current flight from Laminar's JSON, passed to X-Plane as it is (`XPLMUpdateFlight`).
///
/// Prefer [`update_flight`]. As for [`init_flight_json`], nothing is checked here, and X-Plane
/// may ignore a key it doesn't know. The aircraft and start can't be changed this way.
///
/// Only call it where the [module docs](self) allow.
///
/// # Errors
///
/// As for [`init_flight_json`].
///
/// Requires X-Plane 12.4.0 (XPLM 4.3, feature `xplm430`).
#[cfg(feature = "xplm430")]
pub fn update_flight_json(json: &str) -> Result<(), InitFlightError> {
    let json = json_cstring(json)?;
    // SAFETY: a valid C string for the call; X-Plane parses it before returning.
    init_result(unsafe { xplmplanes::XPLMUpdateFlight(json.as_ptr()) })
}

/// The JSON as a C string. JSON from the typed descriptions never contains a NUL (`serde_json`
/// escapes one in a string as `\u0000`), but JSON given to the raw functions might.
#[cfg(feature = "xplm430")]
fn json_cstring(json: &str) -> Result<CString, InitFlightError> {
    CString::new(json).map_err(|err| InitFlightError::Flight(FlightError::Json(err.to_string())))
}

/// X-Plane's result code as a `Result`.
#[cfg(feature = "xplm430")]
fn init_result(raw: xplmplanes::XPLMInitResult) -> Result<(), InitFlightError> {
    match InitResult::from_raw(raw) {
        Some(InitResult::Success) => Ok(()),
        Some(result) => Err(InitFlightError::XPlane(result)),
        None => Err(InitFlightError::Unknown(raw)),
    }
}

/// Change the user's aircraft (`XPLMSetUsersAircraft`). X-Plane then puts the user on the first
/// runway of the nearest airport.
///
/// `acf` is the **full** path to the `.acf` file (see the [module docs](self#paths)). Only call
/// it where the module docs allow. For full control over the new flight (where, when, fuel,
/// weather), use `init_flight` instead (X-Plane 12.4.0, feature `xplm430`).
///
/// # Errors
///
/// - [`PlanesError::PathNotUtf8`] if the path isn't valid UTF-8.
/// - [`PlanesError::ContainsNul`] if it contains a NUL byte.
///
/// X-Plane's messages about the reload are sent during the call; from your own callback they
/// reach `plugin_receive_message` just after it (see the [module docs](self#messages-sent-during-these-calls)).
pub fn set_users_aircraft(acf: &Path) -> Result<(), PlanesError> {
    let c_path = path_to_cstring(acf)?;
    // SAFETY: a valid C string for the call; X-Plane copies what it needs.
    unsafe { xplmplanes::XPLMSetUsersAircraft(c_path.as_ptr()) };
    Ok(())
}

/// Place the user at an airport, by its X-Plane airport ID, e.g. `"KBOS"`
/// (`XPLMPlaceUserAtAirport`).
///
/// Only call it where the [module docs](self) allow. X-Plane doesn't report an unknown ID.
///
/// # Errors
///
/// [`PlanesError::ContainsNul`] if `airport_id` contains a NUL byte.
pub fn place_user_at_airport(airport_id: &str) -> Result<(), PlanesError> {
    let c_id = text_to_cstring(airport_id)?;
    // SAFETY: a valid C string for the call.
    unsafe { xplmplanes::XPLMPlaceUserAtAirport(c_id.as_ptr()) };
    Ok(())
}

/// Place the user in the air (`XPLMPlaceUserAtLocation`), after X-Plane loads the scenery there.
///
/// As with an air start from X-Plane's own menus, the engines are always running, whatever the
/// user's preferences say. Only call it where the [module docs](self) allow.
///
/// - `latitude`, `longitude`: degrees.
/// - `elevation_m_msl`: metres above mean sea level.
/// - `heading_true`: degrees true.
/// - `speed_m_per_s`: metres per second.
pub fn place_user_at_location(
    latitude: f64,
    longitude: f64,
    elevation_m_msl: f32,
    heading_true: f32,
    speed_m_per_s: f32,
) {
    // SAFETY: plain call with numbers.
    unsafe {
        xplmplanes::XPLMPlaceUserAtLocation(
            latitude,
            longitude,
            elevation_m_msl,
            heading_true,
            speed_m_per_s,
        );
    }
}

// ==============================================================
// GLOBAL AIRCRAFT ACCESS

/// The user's aircraft's index (`XPLM_USER_AIRCRAFT`): always 0. Other aircraft are 1, 2, ….
pub const USER_AIRCRAFT: usize = 0;

/// How many aircraft X-Plane has room for and is flying, and who controls them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AircraftCount {
    /// How many aircraft X-Plane can have, including the user's.
    pub total: usize,
    /// How many are active now, including the user's.
    pub active: usize,
    /// The plugin with exclusive access to the AI aircraft, if any.
    pub controller: Option<XPLMPluginID>,
}

/// Count the aircraft (`XPLMCountAircraft`).
#[must_use]
pub fn count_aircraft() -> AircraftCount {
    let (mut total, mut active, mut controller) = (0, 0, XPLM_NO_PLUGIN_ID);
    // SAFETY: three writable locals of the types the SDK writes.
    unsafe {
        xplmplanes::XPLMCountAircraft(&raw mut total, &raw mut active, &raw mut controller);
    }
    AircraftCount {
        // A negative count would be an X-Plane bug; read it as 0.
        total: usize::try_from(total).unwrap_or(0),
        active: usize::try_from(active).unwrap_or(0),
        controller: (controller != XPLM_NO_PLUGIN_ID).then_some(controller),
    }
}

/// An aircraft's model: its `.acf` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AircraftModel {
    /// The `.acf` file's name, e.g. `Cessna_172SP.acf`.
    pub file_name: String,
    /// The full path to it.
    pub path: PathBuf,
}

/// The buffer sizes `XPLMGetNthAircraftModel` needs, from the header.
const MODEL_FILE_NAME_LEN: usize = 256;
const MODEL_PATH_LEN: usize = 512;

/// The model of aircraft `index` (`XPLMGetNthAircraftModel`). [`USER_AIRCRAFT`] is the user's.
///
/// `None` if the slot has no aircraft (X-Plane returns an empty name), or the index is too large
/// for X-Plane.
#[must_use]
pub fn aircraft_model(index: usize) -> Option<AircraftModel> {
    let index = i32::try_from(index).ok()?;
    let mut file_name: [c_char; MODEL_FILE_NAME_LEN] = [0; MODEL_FILE_NAME_LEN];
    let mut path: [c_char; MODEL_PATH_LEN] = [0; MODEL_PATH_LEN];
    // SAFETY: the buffers are the sizes the header asks for (256 and 512 bytes), and X-Plane
    // writes NUL-terminated strings into them.
    unsafe {
        xplmplanes::XPLMGetNthAircraftModel(index, file_name.as_mut_ptr(), path.as_mut_ptr());
    }
    model_from_buffers(&file_name, &path)
}

/// An [`AircraftModel`] from the buffers X-Plane filled in; `None` for an empty slot.
fn model_from_buffers(file_name: &[c_char], path: &[c_char]) -> Option<AircraftModel> {
    let file_name = c_buf_to_string(file_name);
    (!file_name.is_empty()).then(|| AircraftModel {
        file_name,
        path: PathBuf::from(c_buf_to_string(path)),
    })
}

// ==============================================================
// EXCLUSIVE AIRCRAFT ACCESS

/// Why [`PlanesAccess`] couldn't be had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcquireError {
    /// Another plugin has access. With `acquire_or_wait`, the callback runs when it lets go.
    Unavailable,
    /// This plugin already holds a [`PlanesAccess`]; use that one.
    AlreadyHeld,
    /// A model path was refused before X-Plane was called.
    Path(PlanesError),
}

impl std::fmt::Display for AcquireError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable => f.write_str("another plugin has access to the AI aircraft"),
            Self::AlreadyHeld => f.write_str("this plugin already has access to the AI aircraft"),
            Self::Path(err) => write!(f, "bad model path: {err}"),
        }
    }
}

impl std::error::Error for AcquireError {}

thread_local! {
    /// Whether this plugin holds a `PlanesAccess`, so a second one isn't handed out (dropping
    /// either would release the other's access).
    static ACCESS_HELD: Cell<bool> = const { Cell::new(false) };

    /// The closure waiting for `XPLMPlanesAvailable_f`. The SDK can't cancel that callback, so the
    /// closure is kept here rather than passed to X-Plane as a refcon: nothing X-Plane holds can
    /// dangle. One wait at a time; a new one replaces it.
    static ON_AVAILABLE: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
}

/// Exclusive access to the AI aircraft (`XPLMAcquirePlanes`). Dropping it releases access
/// (`XPLMReleasePlanes`).
///
/// Only one plugin has access at a time. While you hold it you can set how many aircraft are
/// active, load their models, and turn their AI off; those are methods here, so they can't be
/// called without access.
///
/// - Another plugin can ask for access: you get `XPLMMessage::ReleasePlanes` in
///   `plugin_receive_message`. Drop this to yield. (Synthetic traffic should yield; a network
///   with real pilots may not.)
/// - X-Plane releases access for you if your plugin is disabled.
/// - Main thread only; not `Send`.
#[derive(Debug)]
pub struct PlanesAccess {
    _main_thread_only: PhantomData<*const ()>,
}

impl PlanesAccess {
    /// Take access, asking X-Plane to load `models` (full `.acf` paths; `None` for a slot to
    /// leave as it is). An empty slice asks for nothing.
    ///
    /// **X-Plane 12.4.4 loaded none of them** in our tests: with two AI aircraft already loaded,
    /// a model given as entry 0, or as entry 1 after an empty entry, loaded nothing at all (no
    /// `Loading airplane` line in `Log.txt`). To load a model, take access with an empty slice,
    /// then use [`set_aircraft_model`](Self::set_aircraft_model), which works. See
    /// `docs/sdk-discrepancies.md`, entry 15.
    ///
    /// # Errors
    ///
    /// - [`AcquireError::Unavailable`] if another plugin has access.
    /// - [`AcquireError::AlreadyHeld`] if this plugin already holds a `PlanesAccess`.
    /// - [`AcquireError::Path`] if a path can't be passed to X-Plane.
    pub fn acquire(models: &[Option<&Path>]) -> Result<Self, AcquireError> {
        Self::acquire_with(models, None)
    }

    /// As [`acquire`](Self::acquire); if another plugin has access, `on_available` runs once when
    /// it lets go (then call `acquire` again). Replaces any earlier waiting closure.
    ///
    /// # Errors
    ///
    /// As for [`acquire`](Self::acquire). With `Unavailable`, `on_available` is kept for later.
    pub fn acquire_or_wait(
        models: &[Option<&Path>],
        on_available: impl FnOnce() + 'static,
    ) -> Result<Self, AcquireError> {
        Self::acquire_with(models, Some(Box::new(on_available)))
    }

    fn acquire_with(
        models: &[Option<&Path>],
        on_available: Option<Box<dyn FnOnce()>>,
    ) -> Result<Self, AcquireError> {
        if ACCESS_HELD.with(Cell::get) {
            return Err(AcquireError::AlreadyHeld);
        }
        let model_paths = model_cstrings(models).map_err(AcquireError::Path)?;
        // X-Plane wants a NULL-terminated array of C strings, or NULL for no models.
        let mut model_ptrs: Vec<*const c_char> =
            model_paths.iter().map(|path| path.as_ptr()).collect();
        model_ptrs.push(std::ptr::null());
        let models_arg = if model_paths.is_empty() {
            std::ptr::null_mut()
        } else {
            model_ptrs.as_mut_ptr()
        };

        let callback: xplmplanes::XPLMPlanesAvailable_f = if on_available.is_some() {
            Some(planes_available_trampoline)
        } else {
            None
        };
        ON_AVAILABLE.with(|slot| *slot.borrow_mut() = on_available);

        // SAFETY: `models_arg` is null or a NULL-terminated array of C strings that outlive the
        // call (`model_paths`, `model_ptrs`). The callback, if any, takes no state from its
        // refcon (null); its closure is in `ON_AVAILABLE`.
        let acquired =
            unsafe { xplmplanes::XPLMAcquirePlanes(models_arg, callback, std::ptr::null_mut()) };
        if acquired == 0 {
            return Err(AcquireError::Unavailable);
        }
        // With access, X-Plane won't call the callback, so drop the waiting closure.
        ON_AVAILABLE.with(|slot| *slot.borrow_mut() = None);
        ACCESS_HELD.with(|held| held.set(true));
        Ok(Self {
            _main_thread_only: PhantomData,
        })
    }

    /// Set how many aircraft are active, including the user's (`XPLMSetActiveAircraftCount`).
    /// X-Plane uses at most [`count_aircraft`]`().total`.
    ///
    /// The slots past the new count stay in [`count_aircraft`]`().total`, but report no model
    /// ([`aircraft_model`] gives `None`; seen in X-Plane 12.4.4).
    pub fn set_active_aircraft_count(&self, count: usize) {
        // SAFETY: plain call, with access held; X-Plane clamps the count.
        unsafe { xplmplanes::XPLMSetActiveAircraftCount(len_to_c_int(count)) };
    }

    /// Load the model at `acf` (a full `.acf` path) into AI slot `index`
    /// (`XPLMSetAircraftModel`). Slot 0 is the user's: use [`set_users_aircraft`] for that.
    ///
    /// The model loads at once, during the call, and X-Plane sends its messages about it then too;
    /// from your own callback they reach `plugin_receive_message` just after it (see the
    /// [module docs](self#messages-sent-during-these-calls)).
    ///
    /// # Errors
    ///
    /// - [`PlanesError::InvalidIndex`] for slot 0, or one too large for X-Plane.
    /// - [`PlanesError::PathNotUtf8`] / [`PlanesError::ContainsNul`] for a path X-Plane can't take.
    pub fn set_aircraft_model(&self, index: usize, acf: &Path) -> Result<(), PlanesError> {
        let slot = ai_slot(index)?;
        let c_path = path_to_cstring(acf)?;
        // SAFETY: a valid C string for the call, with access held, and not slot 0.
        unsafe { xplmplanes::XPLMSetAircraftModel(slot, c_path.as_ptr()) };
        Ok(())
    }

    /// Turn off X-Plane's AI for AI aircraft `index` (`XPLMDisableAIForPlane`): it's still drawn
    /// and still a real aircraft, but doesn't move itself.
    ///
    /// **Suspected X-Plane freeze:** once in X-Plane 12.4.4, X-Plane stopped responding just after
    /// this call (which had returned), on an AI aircraft reloaded in the air seconds before with
    /// [`set_aircraft_model`](Self::set_aircraft_model). With the aircraft on the ground it worked
    /// every time. Not reproduced yet; see `docs/sdk-discrepancies.md`, entry 18.
    ///
    /// # Errors
    ///
    /// [`PlanesError::InvalidIndex`] for slot 0 (the user's), or one too large for X-Plane.
    pub fn disable_ai(&self, index: usize) -> Result<(), PlanesError> {
        let slot = ai_slot(index)?;
        // SAFETY: plain call, with access held.
        unsafe { xplmplanes::XPLMDisableAIForPlane(slot) };
        Ok(())
    }
}

impl Drop for PlanesAccess {
    fn drop(&mut self) {
        // SAFETY: plain call. Harmless if X-Plane already took access back (plugin disabled).
        unsafe { xplmplanes::XPLMReleasePlanes() };
        ACCESS_HELD.with(|held| held.set(false));
    }
}

/// An AI aircraft's slot for X-Plane: 1 or more, and fits a C `int`.
fn ai_slot(index: usize) -> Result<i32, PlanesError> {
    if index == USER_AIRCRAFT {
        return Err(PlanesError::InvalidIndex(index));
    }
    i32::try_from(index).map_err(|_| PlanesError::InvalidIndex(index))
}

/// The models for `XPLMAcquirePlanes` as C strings: `None` becomes an empty string ("don't load
/// this slot").
fn model_cstrings(models: &[Option<&Path>]) -> Result<Vec<CString>, PlanesError> {
    models
        .iter()
        .map(|model| model.map_or_else(|| Ok(CString::default()), path_to_cstring))
        .collect()
}

/// The `XPLMPlanesAvailable_f` X-Plane calls when another plugin releases the AI aircraft: runs
/// the waiting closure, once.
unsafe extern "C" fn planes_available_trampoline(_refcon: *mut c_void) {
    // Take the closure out first, so the slot isn't borrowed while it runs (it may wait again).
    let Some(on_available) = ON_AVAILABLE.with(|slot| slot.borrow_mut().take()) else {
        return;
    };
    catch_panic("planes available callback", (), on_available);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A C buffer holding `text`, NUL-padded to `len`.
    fn c_buffer(text: &str, len: usize) -> Vec<c_char> {
        let mut buf: Vec<c_char> = text
            .bytes()
            .map(|byte| c_char::from_ne_bytes(byte.to_ne_bytes()))
            .collect();
        buf.resize(len, 0);
        buf
    }

    #[test]
    fn model_is_read_from_the_buffers() {
        let model = model_from_buffers(
            &c_buffer("Cessna_172SP.acf", MODEL_FILE_NAME_LEN),
            &c_buffer("/X-Plane 12/Aircraft/C172/Cessna_172SP.acf", MODEL_PATH_LEN),
        );
        assert_eq!(
            model,
            Some(AircraftModel {
                file_name: "Cessna_172SP.acf".to_owned(),
                path: PathBuf::from("/X-Plane 12/Aircraft/C172/Cessna_172SP.acf"),
            })
        );
    }

    #[test]
    fn empty_slot_has_no_model() {
        let empty = c_buffer("", MODEL_FILE_NAME_LEN);
        assert_eq!(model_from_buffers(&empty, &empty), None);
    }

    #[test]
    fn nul_in_airport_id_is_refused_before_x_plane_is_called() {
        assert_eq!(
            place_user_at_airport("KB\0S"),
            Err(PlanesError::ContainsNul("KB\0S".to_owned()))
        );
    }

    #[test]
    fn nul_in_aircraft_path_is_refused_before_x_plane_is_called() {
        assert!(matches!(
            set_users_aircraft(Path::new("/a\0b.acf")),
            Err(PlanesError::ContainsNul(_))
        ));
    }

    #[test]
    fn ai_slot_refuses_the_user_aircraft() {
        assert_eq!(ai_slot(0), Err(PlanesError::InvalidIndex(0)));
        assert_eq!(ai_slot(3), Ok(3));
        assert_eq!(
            ai_slot(usize::MAX),
            Err(PlanesError::InvalidIndex(usize::MAX))
        );
    }

    #[test]
    fn models_become_c_strings_with_empty_for_none() {
        let models = model_cstrings(&[Some(Path::new("/a/b.acf")), None]);
        assert_eq!(
            models,
            Ok(vec![CString::from(c"/a/b.acf"), CString::default()])
        );
        assert!(matches!(
            model_cstrings(&[Some(Path::new("/a\0b.acf"))]),
            Err(PlanesError::ContainsNul(_))
        ));
    }

    #[test]
    fn planes_available_runs_the_waiting_closure_once() {
        let ran = std::rc::Rc::new(Cell::new(0_u32));
        let counter = std::rc::Rc::clone(&ran);
        ON_AVAILABLE.with(|slot| {
            *slot.borrow_mut() = Some(Box::new(move || counter.set(counter.get() + 1)));
        });
        // SAFETY: the trampoline ignores its refcon. Called twice: the second finds nothing.
        unsafe {
            planes_available_trampoline(std::ptr::null_mut());
            planes_available_trampoline(std::ptr::null_mut());
        }
        assert_eq!(ran.get(), 1);
    }

    #[cfg(feature = "xplm430")]
    #[test]
    fn init_results_become_results() {
        for &result in InitResult::ALL {
            assert_eq!(InitResult::from_raw(result.as_raw()), Some(result));
        }
        assert_eq!(init_result(InitResult::Success.as_raw()), Ok(()));
        assert_eq!(
            init_result(InitResult::MissingAirport.as_raw()),
            Err(InitFlightError::XPlane(InitResult::MissingAirport))
        );
        assert_eq!(init_result(99), Err(InitFlightError::Unknown(99)));
    }

    #[cfg(feature = "xplm430")]
    #[test]
    fn raw_json_with_a_nul_is_refused_before_x_plane_is_called() {
        let with_nul = "{\"weather\": \"use_real_weather\"}\0";
        assert!(matches!(
            init_flight_json(with_nul),
            Err(InitFlightError::Flight(FlightError::Json(_)))
        ));
        assert!(matches!(
            update_flight_json(with_nul),
            Err(InitFlightError::Flight(FlightError::Json(_)))
        ));
    }

    #[cfg(feature = "xplm430")]
    #[test]
    fn invalid_flight_is_refused_before_x_plane_is_called() {
        let flight = Flight::new(
            AircraftSpec::new(""),
            FlightStart::Ramp {
                airport_id: "KPDX".to_owned(),
                ramp: "A1".to_owned(),
            },
        );
        assert_eq!(
            init_flight(&flight),
            Err(InitFlightError::Flight(FlightError::Empty {
                field: "aircraft.path"
            }))
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_path_is_refused_before_x_plane_is_called() {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(std::ffi::OsStr::from_bytes(b"/bad\xFF.acf"));
        assert_eq!(
            set_users_aircraft(path),
            Err(PlanesError::PathNotUtf8(path.to_path_buf()))
        );
    }
}
