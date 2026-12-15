//! Wrappers for the XPLM Navigation C Header.
//!
//! # Wait until the navaid database has loaded
//!
//! X-Plane loads its navaid database in the background during start-up, so a search made from
//! `plugin_start` or the first `plugin_enable` can find nothing. Worse, as seen in X-Plane 12.4.4:
//! if [`find_first_navaid_of_type`] (or [`find_last_navaid_of_type`], or [`navaids_of_type`],
//! which uses them) runs before the load finishes, the type searches keep finding no navaids of
//! that type **for the rest of the session, for every plugin**. Searches by name, ID or position
//! recover once the load is done. So search from a flight loop, a menu or command handler, or
//! after `XPLM_MSG_PLANE_LOADED`, not during start-up; `ex10_navigation` waits for its first
//! flight loop. See `docs/sdk-discrepancies.md`, entry 17.
//!
//! # Navaid Database Example
//!
//! ```ignore
//! // Count every VOR in the database.
//! let vor_count = navaids_of_type(NavType::VOR).count();
//!
//! // Find the airport nearest to a position.
//! let criteria = NavRefCriteria {
//!     latitude: Some(47.45),
//!     longitude: Some(-122.31),
//!     nav_type: NavType::AIRPORT,
//!     ..Default::default()
//! };
//! if let Ok(nav_ref) = criteria.find_navaid() {
//!     let info = nav_ref.get_info();
//!     log!("Nearest airport: {} ({})\n", info.id, info.name);
//! }
//! ```

use core::ffi::{c_char, c_int};
use std::ffi::CString;

use crate::utils::c_buf_to_string;
use bitflags::bitflags;
use uom::si::f64::Frequency;
use uom::si::frequency::kilohertz;
use xplm_oxide_sys::xplm_navigation::{
    self as xplmnav, XPLM_NAV_NOT_FOUND, XPLMNavRef, XPLMNavType,
};
// Flight plans are new in XPLM 4.1.
#[cfg(feature = "xplm410")]
use xplm_oxide_sys::xplm_navigation::XPLMNavFlightPlan;

bitflags! {
    /// Navaid Type bitflags (wraps `XPLMNavType`)
    ///
    /// X-Plane provides a bitmask indicating the type of each navaid. A navaid may
    /// have multiple types simultaneously (e.g., a VOR+DME+TACAN = VORTAC).
    ///
    /// `xplm_Nav_Unknown` (`0`) is represented by [`NavType::empty()`], which is also the
    /// `Default`.
    ///
    /// # Table
    ///
    /// | Flag | SDK Name | Int Value |
    /// | --- | --- | --- |
    /// | `empty()` | `xplm_Nav_Unknown` | `0` |
    /// | `AIRPORT` | `xplm_Nav_Airport` | `1` |
    /// | `NDB` | `xplm_Nav_NDB` | `2` |
    /// | `VOR` | `xplm_Nav_VOR` | `4` |
    /// | `ILS` | `xplm_Nav_ILS` | `8` |
    /// | `LOCALIZER` | `xplm_Nav_Localizer` | `16` |
    /// | `GLIDE_SLOPE` | `xplm_Nav_GlideSlope` | `32` |
    /// | `OUTER_MARKER` | `xplm_Nav_OuterMarker` | `64` |
    /// | `MIDDLE_MARKER` | `xplm_Nav_MiddleMarker` | `128` |
    /// | `INNER_MARKER` | `xplm_Nav_InnerMarker` | `256` |
    /// | `FIX` | `xplm_Nav_Fix` | `512` |
    /// | `DME` | `xplm_Nav_DME` | `1024` |
    /// | `LAT_LON` | `xplm_Nav_LatLon` | `2048` |
    /// | `TACAN` | `xplm_Nav_TACAN` | `4096` |
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct NavType: XPLMNavType {
        /// An airport.
        const AIRPORT       = xplmnav::xplm_Nav_Airport.cast_signed();
        /// A non-directional beacon.
        const NDB           = xplmnav::xplm_Nav_NDB.cast_signed();
        /// A VOR.
        const VOR           = xplmnav::xplm_Nav_VOR.cast_signed();
        /// An ILS localizer.
        const ILS           = xplmnav::xplm_Nav_ILS.cast_signed();
        /// A localizer (with no ILS glide slope).
        const LOCALIZER     = xplmnav::xplm_Nav_Localizer.cast_signed();
        /// A glide slope.
        const GLIDE_SLOPE   = xplmnav::xplm_Nav_GlideSlope.cast_signed();
        /// An outer marker beacon.
        const OUTER_MARKER  = xplmnav::xplm_Nav_OuterMarker.cast_signed();
        /// A middle marker beacon.
        const MIDDLE_MARKER = xplmnav::xplm_Nav_MiddleMarker.cast_signed();
        /// An inner marker beacon.
        const INNER_MARKER  = xplmnav::xplm_Nav_InnerMarker.cast_signed();
        /// A named fix (intersection).
        const FIX           = xplmnav::xplm_Nav_Fix.cast_signed();
        /// A DME.
        const DME           = xplmnav::xplm_Nav_DME.cast_signed();
        /// A lat/lon point entered into the FMS. Not in the navaid database.
        const LAT_LON       = xplmnav::xplm_Nav_LatLon.cast_signed();
        /// A TACAN.
        const TACAN         = xplmnav::xplm_Nav_TACAN.cast_signed();
    }
}

impl NavType {
    /// `NavType` from a raw `XPLMNavType` bitmask, retaining any unknown bits.
    #[must_use]
    pub const fn from_raw(raw: XPLMNavType) -> Self {
        Self::from_bits_retain(raw)
    }

    /// Returns the raw `XPLMNavType` bitmask.
    #[must_use]
    pub const fn as_raw(&self) -> XPLMNavType {
        self.bits()
    }

    /// `&str` Representation of the `NavType`
    ///
    /// This function takes into account some of the common combinations of navaid types and provides a
    /// human-readable string representation. Other combinations are named after their first flag.
    #[must_use]
    pub fn as_str(&self) -> &'static str {
        const NAMES: [(NavType, &str); 16] = [
            (
                NavType::VOR.union(NavType::DME).union(NavType::TACAN),
                "VORTAC",
            ),
            (NavType::VOR.union(NavType::DME), "VOR/DME"),
            (NavType::NDB.union(NavType::DME), "NDB/DME"),
            (NavType::AIRPORT, "Airport"),
            (NavType::NDB, "NDB"),
            (NavType::VOR, "VOR"),
            (NavType::ILS, "ILS"),
            (NavType::LOCALIZER, "Localizer"),
            (NavType::GLIDE_SLOPE, "Glide Slope"),
            (NavType::OUTER_MARKER, "Outer Marker"),
            (NavType::MIDDLE_MARKER, "Middle Marker"),
            (NavType::INNER_MARKER, "Inner Marker"),
            (NavType::FIX, "Fix"),
            (NavType::DME, "DME"),
            (NavType::LAT_LON, "Lat/Lon"),
            (NavType::TACAN, "TACAN"),
        ];

        NAMES
            .iter()
            .find(|(flags, _)| self.contains(*flags))
            .map_or("Unknown", |(_, name)| name)
    }
}

impl From<NavType> for XPLMNavType {
    fn from(nav_type: NavType) -> Self {
        nav_type.bits()
    }
}

impl From<XPLMNavType> for NavType {
    fn from(raw: XPLMNavType) -> Self {
        // retain unknown future bits instead of dropping them
        NavType::from_bits_retain(raw)
    }
}

impl std::fmt::Display for NavType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Navaid Info struct, returned by [`NavRef::get_info()`].
#[derive(Debug, Clone, PartialEq)]
pub struct NavaidInfo {
    /// `NavRef` of the navaid
    pub nav_ref: NavRef,

    /// Navaid Type
    pub nav_type: NavType,

    /// Latitude in decimal degrees
    pub latitude: f32,

    /// Longitude in decimal degrees
    pub longitude: f32,

    /// Height (elevation) of the navaid, as reported by X-Plane.
    ///
    /// The SDK does not document the unit. It is believed to be metres MSL; check the output of the
    /// `ex10_navigation` example against a known navaid before relying on it.
    pub height: f32,

    /// Frequency of the navaid, decoded from the nav.dat convention (see [`NavRefCriteria::frequency`]).
    ///
    /// Zero for navaids without a frequency (airports, fixes, etc.).
    pub frequency: Frequency,

    /// Heading in degrees, as reported by X-Plane.
    ///
    /// Only meaningful for navaids with a direction, e.g. the localizer course of an ILS. The SDK does
    /// not document whether this is true or magnetic.
    pub heading: f32,

    /// Ident (a few characters)
    pub id: String,

    /// Name
    pub name: String,

    /// Is the navaid within the local "region" of loaded DSFs?
    pub in_loaded_dsf_region: bool,
}

/// Owning handle for the `XPLMNavRef`
///
/// From the XPLM API:
/// > `XPLMNavRef` is an iterator into the navigation database. The navigation database is essentially an array, but it is not necessarily densely populated. The only assumption you can safely make is that like-typed nav-aids are grouped together.
///
/// > Use `XPLMNavRef` to refer to a nav-aid.
///
/// > `XPLM_NAV_NOT_FOUND` is returned by functions that return an `XPLMNavRef` when the iterator must be invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NavRef {
    raw: XPLMNavRef,
}

impl NavRef {
    /// Creates a new `NavRef` from a raw `XPLMNavRef`.
    #[must_use]
    pub fn new(raw: XPLMNavRef) -> Self {
        Self { raw }
    }

    /// Returns the raw `XPLMNavRef`.
    #[must_use]
    pub fn as_raw(&self) -> XPLMNavRef {
        self.raw
    }

    /// Get the info on the referenced navaid.
    #[must_use]
    pub fn get_info(&self) -> NavaidInfo {
        let mut nav_type: XPLMNavType = 0;
        let mut latitude: f32 = 0.0;
        let mut longitude: f32 = 0.0;
        let mut height: f32 = 0.0;
        let mut frequency: c_int = 0;
        let mut heading: f32 = 0.0;
        let mut id: [c_char; 32] = [0; 32];
        let mut name: [c_char; 256] = [0; 256];
        // a single byte, 1 for true or 0 for false (not a C string)
        let mut reg: c_char = 0;

        // SAFETY: every pointer is to a live local; `id` and `name` are the 32 and 256 bytes the
        // header asks for, and `reg` is the single byte it writes.
        unsafe {
            xplmnav::XPLMGetNavAidInfo(
                self.raw,
                &raw mut nav_type,
                &raw mut latitude,
                &raw mut longitude,
                &raw mut height,
                &raw mut frequency,
                &raw mut heading,
                id.as_mut_ptr(),
                name.as_mut_ptr(),
                &raw mut reg,
            );
        }

        let nav_type = NavType::from_raw(nav_type);
        NavaidInfo {
            nav_ref: *self,
            nav_type,
            latitude,
            longitude,
            height,
            frequency: decode_nav_frequency(frequency, nav_type),
            heading,
            id: c_buf_to_string(&id),
            name: c_buf_to_string(&name),
            in_loaded_dsf_region: reg != 0,
        }
    }
}

/// Errors that might arise when looking up a navaid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavRefError {
    /// The navaid was not found (X-Plane returned `XPLM_NAV_NOT_FOUND`).
    NotFound,
    /// The `XPLMNavRef` or `XPLMNavType` is outside the valid range.
    Invalid,
    /// A string argument contains an interior NUL byte.
    ContainsNul,
}

impl NavRefError {
    /// Converts a raw `i32` value to a `NavRefError` if it matches a known error code.
    #[must_use]
    pub fn from_raw(raw: i32) -> Option<Self> {
        navref_from_raw(raw).err()
    }

    /// Converts the `NavRefError` to its raw `i32` representation for use as an `XPLMNavRef`.
    ///
    /// # Note
    ///
    /// * Only `NavRefError::NotFound` has an equivalent SDK value. All other variants are represented as `-2`, which is an invalid `XPLMNavRef`.
    #[must_use]
    pub fn as_raw(&self) -> i32 {
        match self {
            Self::NotFound => XPLM_NAV_NOT_FOUND,
            Self::Invalid | Self::ContainsNul => -2,
        }
    }
}

impl core::fmt::Display for NavRefError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotFound => f.write_str("navaid not found"),
            Self::Invalid => f.write_str("navaid reference or type is outside the valid range"),
            Self::ContainsNul => f.write_str("string argument contains an interior NUL byte"),
        }
    }
}

impl std::error::Error for NavRefError {}

/// Map a raw `XPLMNavRef` returned by X-Plane to a `NavRef`.
fn navref_from_raw(raw: XPLMNavRef) -> Result<NavRef, NavRefError> {
    match raw {
        XPLM_NAV_NOT_FOUND => Err(NavRefError::NotFound),
        i32::MIN..=-2 => Err(NavRefError::Invalid),
        _ => Ok(NavRef::new(raw)),
    }
}

/// Decode a nav.dat convention frequency: NDB frequencies are exact kHz, all others are multiplied by 100
/// (i.e. are in units of 10 kHz).
fn decode_nav_frequency(raw: i32, nav_type: NavType) -> Frequency {
    let raw = f64::from(raw);
    if nav_type.contains(NavType::NDB) {
        Frequency::new::<kilohertz>(raw)
    } else {
        Frequency::new::<kilohertz>(raw * 10.0)
    }
}

/// Get the `NavRef` of the first navaid in the database.
///
/// # Errors
///
/// Returns `Err(NavRefError::NotFound)` if X-Plane's nav database is empty.
pub fn get_first_navaid() -> Result<NavRef, NavRefError> {
    // SAFETY: takes no arguments.
    navref_from_raw(unsafe { xplmnav::XPLMGetFirstNavAid() })
}

/// Get the next navaid in the nav database
///
/// # Errors
///
/// * `Err(NavRefError::Invalid)` if the input is not a valid `XPLMNavRef`.
/// * `Err(NavRefError::NotFound)` if the input was the last navaid in the database, or X-Plane rejected it.
pub fn get_next_navaid(ref_in: NavRef) -> Result<NavRef, NavRefError> {
    if ref_in.as_raw() <= -2 {
        return Err(NavRefError::Invalid);
    }

    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    navref_from_raw(unsafe { xplmnav::XPLMGetNextNavAid(ref_in.as_raw()) })
}

/// Find the first navaid of a specific type in the nav database.
///
/// You must pass exactly one navaid type (a single flag).
///
/// Don't call it during start-up: before the navaid database has loaded, it can leave the type
/// searches empty for the whole session (see the module docs).
///
/// # Errors
///
/// * `Err(NavRefError::NotFound)` if no navaid of that type exists.
/// * `Err(NavRefError::Invalid)` if the input is invalid.
///
/// # Example
///
/// ```ignore
/// // Find the NavRef of the first VOR in the nav database
/// let first_vor_ref = find_first_navaid_of_type(NavType::VOR);
/// ```
pub fn find_first_navaid_of_type(nav_type: NavType) -> Result<NavRef, NavRefError> {
    if nav_type.as_raw() < 0 {
        return Err(NavRefError::Invalid);
    }

    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    navref_from_raw(unsafe { xplmnav::XPLMFindFirstNavAidOfType(nav_type.as_raw()) })
}

/// Find the last navaid of a specific type in the nav database.
///
/// You must pass exactly one navaid type (a single flag).
///
/// Don't call it during start-up: before the navaid database has loaded, it can leave the type
/// searches empty for the whole session (see the module docs).
///
/// # Errors
///
/// * `Err(NavRefError::NotFound)` if no navaid of that type exists.
/// * `Err(NavRefError::Invalid)` if the input is invalid.
///
/// # Example
///
/// ```ignore
/// // Find the NavRef of the last VOR in the nav database
/// let last_vor_ref = find_last_navaid_of_type(NavType::VOR);
/// ```
pub fn find_last_navaid_of_type(nav_type: NavType) -> Result<NavRef, NavRefError> {
    if nav_type.as_raw() < 0 {
        return Err(NavRefError::Invalid);
    }

    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    navref_from_raw(unsafe { xplmnav::XPLMFindLastNavAidOfType(nav_type.as_raw()) })
}

/// Iterator over `NavRef`s in the nav database. Created by [`navaids()`] or [`navaids_of_type()`].
#[derive(Debug, Clone)]
pub struct NavaidIter {
    next: Option<NavRef>,
    last: Option<NavRef>,
}

impl Iterator for NavaidIter {
    type Item = NavRef;

    fn next(&mut self) -> Option<NavRef> {
        let current = self.next?;
        self.next = if Some(current) == self.last {
            None
        } else {
            get_next_navaid(current).ok()
        };
        Some(current)
    }
}

/// Iterate over the entire nav database.
///
/// # Example
///
/// ```ignore
/// let total = navaids().count();
/// ```
#[must_use]
pub fn navaids() -> NavaidIter {
    NavaidIter {
        next: get_first_navaid().ok(),
        last: None,
    }
}

/// Iterate over every navaid of a single type.
///
/// This relies on the SDK guarantee that like-typed navaids are grouped together in the database, so
/// `nav_type` should be a single flag (e.g. `NavType::VOR`, not `NavType::VOR | NavType::DME`).
///
/// Don't call it during start-up: before the navaid database has loaded, it can leave the type
/// searches empty for the whole session (see the module docs).
///
/// # Example
///
/// ```ignore
/// let vor_count = navaids_of_type(NavType::VOR).count();
/// ```
#[must_use]
pub fn navaids_of_type(nav_type: NavType) -> NavaidIter {
    let last = find_last_navaid_of_type(nav_type).ok();
    NavaidIter {
        next: last.and(find_first_navaid_of_type(nav_type).ok()),
        last,
    }
}

/// Search criteria for [`NavRefCriteria::find_navaid()`] (wraps `XPLMFindNavAid`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NavRefCriteria {
    /// Name fragment (e.g. "Chic" for "Chicago")
    pub name_fragment: Option<String>,
    /// Ident Fragment (e.g. "OR" for "ORD" (Chicago O'Hare))
    pub ident_fragment: Option<String>,
    /// Latitude (decimal degrees). With `longitude`, the nearest matching navaid is returned.
    pub latitude: Option<f32>,
    /// Longitude (decimal degrees). With `latitude`, the nearest matching navaid is returned.
    pub longitude: Option<f32>,
    /// Frequency of the navaid in nav.dat units: NDB frequencies are exact kHz, all others are
    /// multiplied by 100 (e.g. `11030` for a VOR on 110.30 MHz).
    pub frequency: Option<i32>,
    /// Navaid types to search. Multiple flags may be combined. `NavType::empty()` (the default)
    /// is passed through to X-Plane unchanged.
    pub nav_type: NavType,
}

impl NavRefCriteria {
    /// Creates a new `NavRefCriteria` with no criteria set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Find a navaid (or airport) based on the criteria specified in this `NavRefCriteria`.
    ///
    /// # Errors
    ///
    /// * `Err(NavRefError::NotFound)` if no such navaid exists.
    /// * `Err(NavRefError::ContainsNul)` if a name or ident fragment contains a NUL byte.
    ///
    /// # Example
    ///
    /// ```ignore
    /// let criteria = NavRefCriteria {
    ///     name_fragment: Some("Chicago".to_string()),
    ///     nav_type: NavType::AIRPORT,
    ///     ..Default::default()
    /// };
    /// let nav_ref = criteria.find_navaid();
    /// ```
    pub fn find_navaid(&self) -> Result<NavRef, NavRefError> {
        let to_cstring = |s: &Option<String>| {
            s.as_deref()
                .map(CString::new)
                .transpose()
                .map_err(|_| NavRefError::ContainsNul)
        };
        let name_frag = to_cstring(&self.name_fragment)?;
        let ident_frag = to_cstring(&self.ident_fragment)?;

        let mut lat = self.latitude;
        let mut lon = self.longitude;
        let mut freq = self.frequency;

        // SAFETY: each pointer is null (allowed by the header for every one) or points to a live
        // NUL-terminated string or local, all outliving the call.
        let raw = unsafe {
            xplmnav::XPLMFindNavAid(
                name_frag.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
                ident_frag.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
                lat.as_mut()
                    .map_or(std::ptr::null_mut(), std::ptr::from_mut),
                lon.as_mut()
                    .map_or(std::ptr::null_mut(), std::ptr::from_mut),
                freq.as_mut()
                    .map_or(std::ptr::null_mut(), std::ptr::from_mut),
                self.nav_type.as_raw(),
            )
        };
        navref_from_raw(raw)
    }
}

// ############################################################
// FLIGHT MANAGEMENT COMPUTER
// ############################################################

/// An entry in the FMS, returned by [`get_fms_entry_info()`] and `get_fms_flight_plan_entry_info()` (XPLM 4.1).
#[derive(Debug, Clone, PartialEq)]
pub struct FmsEntry {
    /// Type of the entry (`NavType::LAT_LON` for a lat/lon waypoint).
    pub nav_type: NavType,

    /// Display ID of the entry.
    pub id: String,

    /// `NavRef` of the navaid, if the entry is an airport or navaid.
    ///
    /// This is `None` for lat/lon entries, and may be `None` for up to a second after the flight plan
    /// changes, while X-Plane looks the navaid up asynchronously. Use [`NavRef::get_info()`] for more
    /// information (frequency, name, etc.).
    pub nav_ref: Option<NavRef>,

    /// Altitude in feet.
    pub altitude_ft: i32,

    /// Latitude in decimal degrees.
    pub latitude: f32,

    /// Longitude in decimal degrees.
    pub longitude: f32,
}

/// Call an `XPLMGet*FMS*EntryInfo` function with real out-parameters and collect the results.
fn read_fms_entry(
    fill: impl FnOnce(*mut XPLMNavType, *mut c_char, *mut XPLMNavRef, *mut c_int, *mut f32, *mut f32),
) -> FmsEntry {
    let mut nav_type: XPLMNavType = 0;
    let mut id: [c_char; 256] = [0; 256];
    // Prior to X-Plane 11.31 the ref is left untouched while no data is available, so it must
    // start out as XPLM_NAV_NOT_FOUND.
    let mut nav_ref: XPLMNavRef = XPLM_NAV_NOT_FOUND;
    let mut altitude: c_int = 0;
    let mut latitude: f32 = 0.0;
    let mut longitude: f32 = 0.0;

    fill(
        &raw mut nav_type,
        id.as_mut_ptr(),
        &raw mut nav_ref,
        &raw mut altitude,
        &raw mut latitude,
        &raw mut longitude,
    );

    FmsEntry {
        nav_type: NavType::from_raw(nav_type),
        id: c_buf_to_string(&id),
        nav_ref: navref_from_raw(nav_ref).ok(),
        altitude_ft: altitude,
        latitude,
        longitude,
    }
}

/// Count the number of entries in the FMS.
#[must_use]
pub fn count_fms_waypoints() -> i32 {
    // SAFETY: takes no arguments.
    unsafe { xplmnav::XPLMCountFMSEntries() }
}

/// returns the index of the entry the pilot is viewing
#[must_use]
pub fn get_fms_current_entry() -> i32 {
    // SAFETY: takes no arguments.
    unsafe { xplmnav::XPLMGetDisplayedFMSEntry() }
}

/// returns the index of the entry the FMS is flying to.
///
/// NOTE: this is a slight misnomer, as the FMS is actually flying the aircraft from the n-1’th point to the n’th point.
/// So, this is the index of the currently active waypoint, **not** the final waypoint.
#[must_use]
pub fn get_destination_fms_entry() -> i32 {
    // SAFETY: takes no arguments.
    unsafe { xplmnav::XPLMGetDestinationFMSEntry() }
}

/// changes the displayed FMS entry to the specified index.
pub fn set_displayed_fms_entry(index: i32) {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe { xplmnav::XPLMSetDisplayedFMSEntry(index) }
}

/// changes which entry the FMS is flying the aircraft toward.
///
/// The track is from the n-1’th point to the n’th point.
pub fn set_destination_fms_entry(index: i32) {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe { xplmnav::XPLMSetDestinationFMSEntry(index) }
}

/// returns information about a given FMS entry.
///
/// You can use the `NavRef` in the `nav_ref` field to get more information about the navaid using the
/// [`NavRef::get_info()`] method.
#[must_use]
pub fn get_fms_entry_info(index: i32) -> FmsEntry {
    // SAFETY: every pointer is to one of `read_fms_entry`'s live locals, and the ID buffer holds
    // the 256 bytes the header asks for.
    read_fms_entry(|nav_type, id, nav_ref, altitude, lat, lon| unsafe {
        xplmnav::XPLMGetFMSEntryInfo(index, nav_type, id, nav_ref, altitude, lat, lon);
    })
}

/// set FMS entry info
///
/// From the XPLM API:
/// > This routine changes an entry in the FMS to have the destination navaid passed in and the altitude specified. Use this only for airports, fixes, and radio-beacon navaids. Currently of radio beacons, the FMS can only support VORs and NDBs. Use the routines below to clear or fly to a lat/lon.
///
/// **NOTE:** You are responsible for ensuring that the `NavRef` you pass in refers only to one of these:
/// * Airport
/// * Fix
/// * VOR
/// * NDB
///
/// # Arguments
/// * `index` - The index of the FMS entry to set.
/// * `nav_ref` - The `NavRef` of the navaid to set for the FMS entry.
/// * `altitude` - The altitude to set for the FMS entry (in feet).
pub fn set_fms_entry_info(index: i32, nav_ref: NavRef, altitude: i32) {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe { xplmnav::XPLMSetFMSEntryInfo(index, nav_ref.as_raw(), altitude) }
}

/// Sets the FMS entry at the specified index to a latitude/longitude point with the given altitude.
///
/// # Arguments
/// * `index` - The index of the FMS entry to set.
/// * `latitude` - The latitude of the point (in decimal degrees).
/// * `longitude` - The longitude of the point (in decimal degrees).
/// * `altitude` - The altitude of the point (in feet).
pub fn set_fms_entry_latlon(index: i32, latitude: f32, longitude: f32, altitude: i32) {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe { xplmnav::XPLMSetFMSEntryLatLon(index, latitude, longitude, altitude) }
}

/// clears the given entry, potentially shortening the flight plan.
///
/// # Arguments
/// * `index` - The index of the FMS entry to clear.
pub fn clear_fms_entry(index: i32) {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe { xplmnav::XPLMClearFMSEntry(index) }
}

/// Which flight plan are we referencing?
///
/// From the XPLM API:
/// > An airplane can have up to two navigation devices (GPS or FMS) and each device can have two flightplans.
/// > A GPS has an enroute and an approach flightplan.
/// > An FMS has an active and a temporary flightplan.
/// > If you are trying to access a flightplan that doesn't exist in your aircraft, e.g. asking a GPS for a temp flightplan, `FMSFlighPlan` functions have no effect and will return no information.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg(feature = "xplm410")]
pub enum FlightPlan {
    /// The pilot's primary flight plan (enroute on a GPS, active on an FMS).
    PilotPrimary,
    /// The copilot's primary flight plan.
    CopilotPrimary,
    /// The pilot's approach flight plan (GPS only).
    PilotApproach,
    /// The copilot's approach flight plan (GPS only).
    CopilotApproach,
    /// The pilot's temporary flight plan (FMS only).
    PilotTemporary,
    /// The copilot's temporary flight plan (FMS only).
    CopilotTemporary,
}

#[cfg(feature = "xplm410")]
impl FlightPlan {
    /// Converts the `FlightPlan` to its raw `XPLMNavFlightPlan` representation for use with XPLM functions.
    #[must_use]
    pub const fn as_raw(&self) -> XPLMNavFlightPlan {
        match self {
            Self::PilotPrimary => xplmnav::xplm_Fpl_Pilot_Primary.cast_signed(),
            Self::CopilotPrimary => xplmnav::xplm_Fpl_CoPilot_Primary.cast_signed(),
            Self::PilotApproach => xplmnav::xplm_Fpl_Pilot_Approach.cast_signed(),
            Self::CopilotApproach => xplmnav::xplm_Fpl_CoPilot_Approach.cast_signed(),
            Self::PilotTemporary => xplmnav::xplm_Fpl_Pilot_Temporary.cast_signed(),
            Self::CopilotTemporary => xplmnav::xplm_Fpl_CoPilot_Temporary.cast_signed(),
        }
    }
}

/// Count the number of entries in the specified flight plan.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[must_use]
#[cfg(feature = "xplm410")]
pub fn count_fms_flight_plan_entries(flight_plan: FlightPlan) -> i32 {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe { xplmnav::XPLMCountFMSFlightPlanEntries(flight_plan.as_raw()) }
}

/// Get the index of the entry the pilot is viewing in the specified flight plan.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[must_use]
#[cfg(feature = "xplm410")]
pub fn get_displayed_fms_flight_plan_entry(flight_plan: FlightPlan) -> i32 {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe { xplmnav::XPLMGetDisplayedFMSFlightPlanEntry(flight_plan.as_raw()) }
}

/// Get the index of the entry the FMS is flying to in the specified flight plan.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[must_use]
#[cfg(feature = "xplm410")]
pub fn get_destination_fms_flight_plan_entry(flight_plan: FlightPlan) -> i32 {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe { xplmnav::XPLMGetDestinationFMSFlightPlanEntry(flight_plan.as_raw()) }
}

/// Set the index of the entry the pilot is viewing in the specified flight plan.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[cfg(feature = "xplm410")]
pub fn set_displayed_fms_flight_plan_entry(flight_plan: FlightPlan, index: i32) {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe { xplmnav::XPLMSetDisplayedFMSFlightPlanEntry(flight_plan.as_raw(), index) }
}

/// Set the index of the entry the FMS is flying to in the specified flight plan.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[cfg(feature = "xplm410")]
pub fn set_destination_fms_flight_plan_entry(flight_plan: FlightPlan, index: i32) {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe { xplmnav::XPLMSetDestinationFMSFlightPlanEntry(flight_plan.as_raw(), index) }
}

/// Set the direct-to entry in the specified flight plan.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[cfg(feature = "xplm410")]
pub fn set_direct_to_fms_flight_plan_entry(flight_plan: FlightPlan, index: i32) {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe { xplmnav::XPLMSetDirectToFMSFlightPlanEntry(flight_plan.as_raw(), index) }
}

/// Get information about a specific entry in the specified flight plan.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[must_use]
#[cfg(feature = "xplm410")]
pub fn get_fms_flight_plan_entry_info(flight_plan: FlightPlan, index: i32) -> FmsEntry {
    // SAFETY: every pointer is to one of `read_fms_entry`'s live locals, and the ID buffer holds
    // the 256 bytes the header asks for.
    read_fms_entry(|nav_type, id, nav_ref, altitude, lat, lon| unsafe {
        xplmnav::XPLMGetFMSFlightPlanEntryInfo(
            flight_plan.as_raw(),
            index,
            nav_type,
            id,
            nav_ref,
            altitude,
            lat,
            lon,
        );
    })
}

/// Set information for a specific entry in the specified flight plan.
///
/// # Arguments
/// * `flight_plan` - The flight plan to modify.
/// * `index` - The index of the entry to modify.
/// * `nav_ref` - The `NavRef` of the navaid to set for the FMS entry.
/// * `altitude` - The altitude to set for the FMS entry (in feet).
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[cfg(feature = "xplm410")]
pub fn set_fms_flight_plan_entry_info(
    flight_plan: FlightPlan,
    index: i32,
    nav_ref: NavRef,
    altitude: i32,
) {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe {
        xplmnav::XPLMSetFMSFlightPlanEntryInfo(
            flight_plan.as_raw(),
            index,
            nav_ref.as_raw(),
            altitude,
        );
    }
}

/// Set a specific entry in the specified flight plan to a latitude/longitude point with the given altitude.
///
/// # Arguments
/// * `flight_plan` - The flight plan to modify.
/// * `index` - The index of the entry to modify.
/// * `latitude` - The latitude of the point (in decimal degrees).
/// * `longitude` - The longitude of the point (in decimal degrees).
/// * `altitude` - The altitude of the point (in feet).
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[cfg(feature = "xplm410")]
pub fn set_fms_flight_plan_entry_latlon(
    flight_plan: FlightPlan,
    index: i32,
    latitude: f32,
    longitude: f32,
    altitude: i32,
) {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe {
        xplmnav::XPLMSetFMSFlightPlanEntryLatLon(
            flight_plan.as_raw(),
            index,
            latitude,
            longitude,
            altitude,
        );
    }
}

/// Set a specific entry in the specified flight plan to a latitude/longitude point with the given altitude, with a custom ID.
///
/// # Arguments
/// * `flight_plan` - The flight plan to modify.
/// * `index` - The index of the entry to modify.
/// * `latitude` - The latitude of the point (in decimal degrees).
/// * `longitude` - The longitude of the point (in decimal degrees).
/// * `altitude` - The altitude of the point (in feet).
/// * `id` - The custom display ID to set for the FMS entry.
///
/// # Errors
///
/// * `Err(NavRefError::ContainsNul)` if `id` contains a NUL byte.
/// * `Err(NavRefError::Invalid)` if `id` is longer than `u32::MAX` bytes.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[cfg(feature = "xplm410")]
pub fn set_fms_flight_plan_entry_latlon_with_id(
    flight_plan: FlightPlan,
    index: i32,
    latitude: f32,
    longitude: f32,
    altitude: i32,
    id: &str,
) -> Result<(), NavRefError> {
    let c_id = CString::new(id).map_err(|_| NavRefError::ContainsNul)?;
    let id_length = u32::try_from(c_id.as_bytes().len()).map_err(|_| NavRefError::Invalid)?;
    // SAFETY: `c_id` is NUL-terminated and outlives the call, and `id_length` is its length without
    // the NUL.
    unsafe {
        xplmnav::XPLMSetFMSFlightPlanEntryLatLonWithId(
            flight_plan.as_raw(),
            index,
            latitude,
            longitude,
            altitude,
            c_id.as_ptr(),
            id_length,
        );
    }
    Ok(())
}

/// Clear a specific entry in the specified flight plan, potentially shortening the flight plan.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[cfg(feature = "xplm410")]
pub fn clear_fms_flight_plan_entry(flight_plan: FlightPlan, index: i32) {
    // SAFETY: only integer or float arguments, so there's no pointer to keep valid.
    unsafe { xplmnav::XPLMClearFMSFlightPlanEntry(flight_plan.as_raw(), index) }
}

/// Which side's navigation device (FMS or GPS) to load/save a flight plan from.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg(feature = "xplm410")]
pub enum Side {
    /// The pilot's device.
    Pilot,
    /// The copilot's device.
    Copilot,
}

#[cfg(feature = "xplm410")]
impl Side {
    /// The raw device index expected by X-Plane (`0` for pilot, `1` for co-pilot).
    #[must_use]
    pub const fn as_raw(&self) -> c_int {
        match self {
            Self::Pilot => 0,
            Self::Copilot => 1,
        }
    }
}

/// Loads a flight plan into the FMS or GPS.
///
/// # Arguments
/// * `side` - The side of the aircraft to load the flight plan into (Pilot or Copilot).
/// * `flight_plan_text` - The flight plan text to load. This must be in X-Plane 11 (or later) format.
///
/// See [https://developer.x-plane.com/article/flightplan-files-v11-fms-file-format/](https://developer.x-plane.com/article/flightplan-files-v11-fms-file-format/) for more information on the flight plan format.
///
/// # Errors
///
/// * `Err(NavRefError::ContainsNul)` if `flight_plan_text` contains a NUL byte.
/// * `Err(NavRefError::Invalid)` if `flight_plan_text` is longer than `u32::MAX` bytes.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[cfg(feature = "xplm410")]
pub fn load_fms_flight_plan(side: Side, flight_plan_text: &str) -> Result<(), NavRefError> {
    let c_text = CString::new(flight_plan_text).map_err(|_| NavRefError::ContainsNul)?;
    let text_length = u32::try_from(c_text.as_bytes().len()).map_err(|_| NavRefError::Invalid)?;
    // SAFETY: `c_text` is NUL-terminated and outlives the call, and `text_length` is its length
    // without the NUL.
    unsafe { xplmnav::XPLMLoadFMSFlightPlan(side.as_raw(), c_text.as_ptr(), text_length) }
    Ok(())
}

/// Save the flight plan into a buffer of `buffer_len` chars. Returns the text and the size X-Plane needed.
#[cfg(feature = "xplm410")]
fn save_fms_flight_plan(side: Side, buffer_len: u32) -> (String, u32) {
    let Ok(len) = usize::try_from(buffer_len) else {
        return (String::new(), buffer_len);
    };
    let mut buffer: Vec<c_char> = vec![0; len];
    // SAFETY: `buffer` is writable for the `buffer_len` chars passed, and outlives the call.
    let needed =
        unsafe { xplmnav::XPLMSaveFMSFlightPlan(side.as_raw(), buffer.as_mut_ptr(), buffer_len) };
    (c_buf_to_string(&buffer), needed)
}

/// Retrieves the current flight plan from the FMS or GPS.
///
/// You can save this flight plan to a file or manipulate it as needed. The flight plan is returned in X-Plane 11 format,
/// which can be loaded back into the FMS or GPS using the [`load_fms_flight_plan()`] function.
///
/// See [https://developer.x-plane.com/article/flightplan-files-v11-fms-file-format/](https://developer.x-plane.com/article/flightplan-files-v11-fms-file-format/) for more information on the flight plan format.
///
/// # Arguments
/// * `side` - The side of the aircraft to retrieve the flight plan from (Pilot or Copilot).
///
/// # Returns
/// A `String` containing the flight plan text in X-Plane 11 format.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[must_use]
#[cfg(feature = "xplm410")]
pub fn get_fms_flight_plan(side: Side) -> String {
    // Ask X-Plane how big the buffer needs to be (including the NUL terminator).
    // SAFETY: the header says X-Plane writes at most the length passed, 0 here, so the null
    // buffer is never written; only the size needed comes back.
    let buffer_len =
        unsafe { xplmnav::XPLMSaveFMSFlightPlan(side.as_raw(), std::ptr::null_mut(), 0) };
    if buffer_len == 0 {
        return String::new();
    }

    let (text, needed) = save_fms_flight_plan(side, buffer_len);
    if needed <= buffer_len {
        return text;
    }

    // The flight plan grew between the two calls; retry once with the new size.
    save_fms_flight_plan(side, needed).0
}

/// Get the type of the current GPS destination.
///
/// # Returns
/// An `Option<NavType>` representing the type of the current GPS destination. If there is no current GPS destination, `None` is returned.
#[must_use]
pub fn get_gps_destination_type() -> Option<NavType> {
    // SAFETY: takes no arguments.
    let nav_type = NavType::from_raw(unsafe { xplmnav::XPLMGetGPSDestinationType() });
    if nav_type.is_empty() {
        None
    } else {
        Some(nav_type)
    }
}

/// Get the `NavRef` of the current GPS destination.
///
/// # Returns
/// An `Option<NavRef>` representing the current GPS destination. If there is no current GPS destination, `None` is returned.
#[must_use]
pub fn get_gps_destination() -> Option<NavRef> {
    // SAFETY: takes no arguments.
    navref_from_raw(unsafe { xplmnav::XPLMGetGPSDestination() }).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uom::si::frequency::megahertz;

    const ALL_FLAGS: [(NavType, u32); 13] = [
        (NavType::AIRPORT, xplmnav::xplm_Nav_Airport),
        (NavType::NDB, xplmnav::xplm_Nav_NDB),
        (NavType::VOR, xplmnav::xplm_Nav_VOR),
        (NavType::ILS, xplmnav::xplm_Nav_ILS),
        (NavType::LOCALIZER, xplmnav::xplm_Nav_Localizer),
        (NavType::GLIDE_SLOPE, xplmnav::xplm_Nav_GlideSlope),
        (NavType::OUTER_MARKER, xplmnav::xplm_Nav_OuterMarker),
        (NavType::MIDDLE_MARKER, xplmnav::xplm_Nav_MiddleMarker),
        (NavType::INNER_MARKER, xplmnav::xplm_Nav_InnerMarker),
        (NavType::FIX, xplmnav::xplm_Nav_Fix),
        (NavType::DME, xplmnav::xplm_Nav_DME),
        (NavType::LAT_LON, xplmnav::xplm_Nav_LatLon),
        (NavType::TACAN, xplmnav::xplm_Nav_TACAN),
    ];

    #[test]
    fn nav_type_raw_round_trip() {
        for (flag, sdk) in ALL_FLAGS {
            assert_eq!(u32::try_from(flag.as_raw()), Ok(sdk));
            assert_eq!(NavType::from_raw(flag.as_raw()), flag);
            assert_eq!(NavType::from(XPLMNavType::from(flag)), flag);
        }
        assert_eq!(NavType::from_raw(0), NavType::empty());
        assert_eq!(NavType::default(), NavType::empty());
        // unknown bits are retained
        assert_eq!(NavType::from_raw(0x10000).as_raw(), 0x10000);
    }

    #[test]
    fn nav_type_as_str() {
        assert_eq!(
            (NavType::VOR | NavType::DME | NavType::TACAN).as_str(),
            "VORTAC"
        );
        assert_eq!((NavType::VOR | NavType::DME).as_str(), "VOR/DME");
        assert_eq!((NavType::NDB | NavType::DME).as_str(), "NDB/DME");
        assert_eq!(NavType::empty().as_str(), "Unknown");
        assert_eq!(NavType::from_raw(0x10000).as_str(), "Unknown");
        assert_eq!(NavType::AIRPORT.as_str(), "Airport");
        assert_eq!(NavType::VOR.as_str(), "VOR");
        assert_eq!(NavType::FIX.as_str(), "Fix");
        assert_eq!(NavType::TACAN.as_str(), "TACAN");
        assert_eq!(NavType::LAT_LON.to_string(), "Lat/Lon");
    }

    #[test]
    fn nav_frequency_decoding() {
        let ndb = decode_nav_frequency(362, NavType::NDB);
        assert!((ndb.get::<kilohertz>() - 362.0).abs() < 1e-9);

        let vor = decode_nav_frequency(11030, NavType::VOR);
        assert!((vor.get::<megahertz>() - 110.30).abs() < 1e-9);

        let ndb_dme = decode_nav_frequency(362, NavType::NDB | NavType::DME);
        assert!((ndb_dme.get::<kilohertz>() - 362.0).abs() < 1e-9);
    }

    #[test]
    fn c_buf_conversion() {
        let terminated: [c_char; 8] = [0x4B, 0x53, 0x45, 0x41, 0, 0x58, 0x58, 0];
        assert_eq!(c_buf_to_string(&terminated), "KSEA");

        let unterminated: [c_char; 3] = [0x42, 0x4F, 0x53];
        assert_eq!(c_buf_to_string(&unterminated), "BOS");

        assert_eq!(c_buf_to_string(&[]), "");
        assert_eq!(c_buf_to_string(&[0; 4]), "");
    }

    #[test]
    fn navref_mapping() {
        assert_eq!(navref_from_raw(-1), Err(NavRefError::NotFound));
        assert_eq!(navref_from_raw(-5), Err(NavRefError::Invalid));
        assert_eq!(navref_from_raw(0), Ok(NavRef::new(0)));
        assert_eq!(navref_from_raw(i32::MAX), Ok(NavRef::new(i32::MAX)));
    }
}
