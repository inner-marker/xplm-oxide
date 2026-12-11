//! Wrapper for the `XPLMScenery` C header: terrain probes, magnetic variation, object loading, and
//! the scenery library.
//!
//! # Terrain probes
//!
//! [`create_probe`] makes a probe; [`probe_terrain`] asks it for the terrain under a point. Make
//! one probe and reuse it. Probing is relatively slow: see the
//! [XPLM Scenery API](https://developer.x-plane.com/sdk/XPLMScenery/) documentation for how often
//! to probe. This crate wraps the calls; it doesn't make them faster. `examples/ex13_instances.rs`
//! probes the terrain under each giant it places, so they stand on the ground.
//!
//! # Objects
//!
//! `XPLMDrawObjects` is deprecated in favour of the instance API, so it isn't wrapped. Load objects
//! with [`load_object`] (or [`load_object_async`]) to get an [`ObjectRef`], then draw them with the
//! instance API (`xplmwrap_instance`), positioned with [`ObjectDrawInfo`] or
//! [`ObjectDrawInfoDouble`].
//!
//! A chapter on object drawing is planned for the [XPLM Oxide Book](https://inner-marker.github.io/xplm-oxide-book/).

// ======================================================
// Y-Testing Terrain

use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::NonNull;

use xplm_oxide_sys::xplm_scenery as xplmscenery;

raw_enum! {
    /// The kind of terrain probe (`XPLMProbeType`).
    ///
    /// The SDK defines only one, but suggests more may come.
    pub enum ProbeType: xplmscenery::XPLMProbeType {
        /// Probe straight down (along the Y axis) for the terrain height (`xplm_ProbeY`).
        ProbeY = xplmscenery::xplm_ProbeY.cast_signed(),
    }
}

impl std::fmt::Display for ProbeType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

raw_enum! {
    /// What `XPLMProbeTerrainXYZ` reports (`XPLMProbeResult`).
    ///
    /// [`probe_terrain`] turns a hit into [`ProbeInfo`] and the rest into [`ProbeError`]; this is
    /// the raw value.
    pub enum ProbeResult: xplmscenery::XPLMProbeResult {
        /// The probe hit terrain (`xplm_ProbeHitTerrain`).
        ProbeHitTerrain = xplmscenery::xplm_ProbeHitTerrain.cast_signed(),
        /// The call failed: a bad probe, or the wrong type for the query (`xplm_ProbeError`).
        ProbeError = xplmscenery::xplm_ProbeError.cast_signed(),
        /// The call worked, but there's no terrain under the point (`xplm_ProbeMissed`).
        ProbeMissedTerrain = xplmscenery::xplm_ProbeMissed.cast_signed(),
    }
}

impl std::fmt::Display for ProbeResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

/// Why [`probe_terrain`] found no terrain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeError {
    /// The query worked, but there's no terrain under the point ("perhaps off the side of the
    /// planet", says the SDK).
    Missed,
    /// The query failed (a bad probe, or the wrong probe type for the query), or X-Plane returned
    /// a result this crate doesn't know.
    Failed,
}

impl std::fmt::Display for ProbeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missed => f.write_str("no terrain under the probed point"),
            Self::Failed => f.write_str("the terrain probe failed"),
        }
    }
}

impl std::error::Error for ProbeError {}

/// Why [`create_probe`] couldn't make a probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeCreateError {
    /// X-Plane returned no probe (`XPLMCreateProbe` returned null).
    CreateFailed,
}

impl std::fmt::Display for ProbeCreateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CreateFailed => f.write_str("XPLMCreateProbe returned null"),
        }
    }
}

impl std::error::Error for ProbeCreateError {}

/// A terrain probe. Dropping it destroys the probe (`XPLMDestroyProbe`).
///
/// Make one with [`create_probe`] and reuse it for every query: X-Plane recommends reusing
/// probes rather than creating one per query.
#[derive(Debug, PartialEq)]
pub struct ProbeRef {
    /// From a successful `XPLMCreateProbe`, so never null.
    handle: NonNull<c_void>,
}

impl ProbeRef {
    fn as_raw(&self) -> xplmscenery::XPLMProbeRef {
        self.handle.as_ptr()
    }
}

impl Drop for ProbeRef {
    fn drop(&mut self) {
        // SAFETY: a non-null probe from `XPLMCreateProbe`, destroyed only here, once.
        unsafe {
            xplmscenery::XPLMDestroyProbe(self.as_raw());
        }
    }
}

/// Where a terrain probe hit: the result of [`probe_terrain`].
///
/// Positions and vectors are in local OpenGL coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ProbeInfo {
    /// X location of the terrain point hit.
    pub loc_x: f32,
    /// Y location (height) of the terrain point hit.
    pub loc_y: f32,
    /// Z location of the terrain point hit.
    pub loc_z: f32,

    /// X component of the terrain's normal vector.
    pub norm_vec_x: f32,
    /// Y component of the terrain's normal vector.
    pub norm_vec_y: f32,
    /// Z component of the terrain's normal vector.
    pub norm_vec_z: f32,

    /// X component of the terrain's velocity (e.g. a moving carrier deck).
    pub velocity_x: f32,
    /// Y component of the terrain's velocity.
    pub velocity_y: f32,
    /// Z component of the terrain's velocity.
    pub velocity_z: f32,

    /// Whether the surface hit is water (otherwise land).
    pub is_wet: bool,
}

impl ProbeInfo {
    /// Copy the fields of the SDK's `XPLMProbeInfo_t`.
    fn from_raw(raw: &xplmscenery::XPLMProbeInfo_t) -> Self {
        Self {
            loc_x: raw.locationX,
            loc_y: raw.locationY,
            loc_z: raw.locationZ,
            norm_vec_x: raw.normalX,
            norm_vec_y: raw.normalY,
            norm_vec_z: raw.normalZ,
            velocity_x: raw.velocityX,
            velocity_y: raw.velocityY,
            velocity_z: raw.velocityZ,
            is_wet: raw.is_wet != 0,
        }
    }
}

impl std::fmt::Display for ProbeInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "ProbeInfo {{ location: ({}, {}, {}), normal: ({}, {}, {}), velocity: ({}, {}, {}), is_wet: {} }}",
            self.loc_x,
            self.loc_y,
            self.loc_z,
            self.norm_vec_x,
            self.norm_vec_y,
            self.norm_vec_z,
            self.velocity_x,
            self.velocity_y,
            self.velocity_z,
            self.is_wet
        )
    }
}

/// Create a terrain probe of `probe_type`.
///
/// Main thread only. Keep it and reuse it for every query.
///
/// # Errors
///
/// [`ProbeCreateError::CreateFailed`] if X-Plane returns no probe.
pub fn create_probe(probe_type: ProbeType) -> Result<ProbeRef, ProbeCreateError> {
    // SAFETY: plain call with a probe type from `ProbeType`; X-Plane returns a probe or null.
    let raw = unsafe { xplmscenery::XPLMCreateProbe(probe_type.as_raw()) };
    NonNull::new(raw)
        .map(|handle| ProbeRef { handle })
        .ok_or(ProbeCreateError::CreateFailed)
}

/// Probe the terrain at a point, in local OpenGL coordinates.
///
/// For a `ProbeY` probe, X-Plane looks straight down (or up) from the point for the terrain.
///
/// # Errors
///
/// - [`ProbeError::Missed`] if there's no terrain under the point.
/// - [`ProbeError::Failed`] if the query failed (or X-Plane reported a result this crate
///   doesn't know).
pub fn probe_terrain(probe: &ProbeRef, x: f32, y: f32, z: f32) -> Result<ProbeInfo, ProbeError> {
    let mut raw = xplmscenery::XPLMProbeInfo_t {
        structSize: crate::utils::struct_size::<xplmscenery::XPLMProbeInfo_t>(),
        locationX: 0.0,
        locationY: 0.0,
        locationZ: 0.0,
        normalX: 0.0,
        normalY: 0.0,
        normalZ: 0.0,
        velocityX: 0.0,
        velocityY: 0.0,
        velocityZ: 0.0,
        is_wet: 0,
    };
    // SAFETY: a live probe, and `raw` is a writable `XPLMProbeInfo_t` with `structSize` set, as
    // the SDK requires.
    let result = unsafe { xplmscenery::XPLMProbeTerrainXYZ(probe.as_raw(), x, y, z, &raw mut raw) };
    probe_outcome(ProbeResult::from_raw(result), &raw)
}

/// A probe's result and filled-in struct, as `probe_terrain` returns them.
fn probe_outcome(
    result: Option<ProbeResult>,
    raw: &xplmscenery::XPLMProbeInfo_t,
) -> Result<ProbeInfo, ProbeError> {
    match result {
        Some(ProbeResult::ProbeHitTerrain) => Ok(ProbeInfo::from_raw(raw)),
        Some(ProbeResult::ProbeMissedTerrain) => Err(ProbeError::Missed),
        Some(ProbeResult::ProbeError) | None => Err(ProbeError::Failed),
    }
}

// ======================================================
// Magnetic Variation Calculations

/// The magnetic variation at a point, in degrees (`XPLMGetMagneticVariation`).
///
/// X-Plane returns an `f32`; it's widened to `f64` to match the inputs.
#[must_use]
pub fn get_magnetic_variation(latitude: f64, longitude: f64) -> f64 {
    // SAFETY: plain call with two numbers.
    f64::from(unsafe { xplmscenery::XPLMGetMagneticVariation(latitude, longitude) })
}

/// A true heading as a magnetic heading **at the user's aircraft**, in degrees
/// (`XPLMDegTrueToDegMagnetic`).
#[must_use]
pub fn degrees_true_to_magnetic(heading_degrees_true: f32) -> f32 {
    // SAFETY: plain call with a number.
    unsafe { xplmscenery::XPLMDegTrueToDegMagnetic(heading_degrees_true) }
}

/// A magnetic heading as a true heading **at the user's aircraft**, in degrees
/// (`XPLMDegMagneticToDegTrue`).
#[must_use]
pub fn degrees_magnetic_to_true(heading_degrees_magnetic: f32) -> f32 {
    // SAFETY: plain call with a number.
    unsafe { xplmscenery::XPLMDegMagneticToDegTrue(heading_degrees_magnetic) }
}

// ======================================================
// Object Drawing

/// A loaded OBJ file. Dropping it unloads the object (`XPLMUnloadObject`).
///
/// Only [`load_object`] creates one, from a successful load, so it never holds a null handle.
/// X-Plane counts loads: every `ObjectRef` is one load, and its drop is the matching unload. An
/// instance keeps its own reference to its objects, so an `ObjectRef` may be dropped once the
/// instance exists.
#[derive(Debug, PartialEq)]
pub struct ObjectRef {
    object: NonNull<c_void>,
    path: String,
}

impl ObjectRef {
    /// Wrap a handle from a successful `XPLMLoadObject` (or async load), taking over that load:
    /// dropping the result unloads it. Returns `None` for a null handle (a failed load).
    ///
    /// Crate-private: wrapping any other pointer would make `Drop` unload something this
    /// `ObjectRef` doesn't own.
    pub(crate) fn from_raw(
        object: xplm_oxide_sys::xplm_scenery::XPLMObjectRef,
        path: String,
    ) -> Option<Self> {
        NonNull::new(object).map(|object| Self { object, path })
    }

    /// Convert to raw `XPLMObjectRef`. Never null.
    ///
    /// Borrows rather than consumes: taking `self` by value would drop the `ObjectRef` at the end
    /// of the call, which unloads the object.
    #[must_use]
    pub fn as_raw(&self) -> xplm_oxide_sys::xplm_scenery::XPLMObjectRef {
        self.object.as_ptr()
    }

    /// Get the file path of the object.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }
}

impl std::fmt::Display for ObjectRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ObjectRef({:?}, {})", self.object, self.path)
    }
}

impl Drop for ObjectRef {
    fn drop(&mut self) {
        // SAFETY: `object` is a non-null handle from a successful load that this `ObjectRef`
        // owns (only `from_raw` creates one, and it isn't `Clone`), so this is the one unload
        // that balances that load.
        unsafe {
            xplm_oxide_sys::xplm_scenery::XPLMUnloadObject(self.object.as_ptr());
        }
    }
}

/// Why an object couldn't be loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadObjectError {
    /// The path contains a NUL byte, so it can't be passed to X-Plane.
    PathContainsNul,
    /// X-Plane couldn't load the object: the file wasn't found, or isn't a valid OBJ.
    LoadFailed,
}

impl std::fmt::Display for LoadObjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PathContainsNul => f.write_str("object path contains an interior NUL byte"),
            Self::LoadFailed => {
                f.write_str("XPLMLoadObject returned NULL (file not found or not a valid OBJ)")
            }
        }
    }
}

impl std::error::Error for LoadObjectError {}

/// Where an object is drawn, and how it's turned, in 32-bit precision (`XPLMDrawInfo_t`).
///
/// Used by the instance API (`xplmwrap_instance`). `Default` is the origin, unrotated.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ObjectDrawInfo {
    /// The X coordinate of the object in local (OpenGL) coordinates.
    pub x: f32,

    /// The Y coordinate of the object in local (OpenGL) coordinates.
    pub y: f32,

    /// The Z coordinate of the object in local (OpenGL) coordinates.
    pub z: f32,

    /// The pitch of the object in degrees. Positive is up.
    pub pitch: f32,

    /// The heading of the object in degrees. Positive is clockwise.
    pub heading: f32,

    /// The roll of the object in degrees.
    pub roll: f32,
}

impl ObjectDrawInfo {
    /// Create a new `ObjectDrawInfo` with the given parameters.
    #[must_use]
    pub fn new(x: f32, y: f32, z: f32, pitch: f32, heading: f32, roll: f32) -> Self {
        Self {
            x,
            y,
            z,
            pitch,
            heading,
            roll,
        }
    }
}

impl std::fmt::Display for ObjectDrawInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "ObjectDrawInfo {{ x: {}, y: {}, z: {}, pitch: {}, heading: {}, roll: {} }}",
            self.x, self.y, self.z, self.pitch, self.heading, self.roll
        )
    }
}

/// Where an object is drawn, and how it's turned, in 64-bit precision (`XPLMDrawInfoDouble_t`).
///
/// Used by the instance API (`xplmwrap_instance`). `Default` is the origin, unrotated.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ObjectDrawInfoDouble {
    /// The X coordinate of the object in local (OpenGL) coordinates.
    pub x: f64,

    /// The Y coordinate of the object in local (OpenGL) coordinates.
    pub y: f64,

    /// The Z coordinate of the object in local (OpenGL) coordinates.
    pub z: f64,

    /// The pitch of the object in degrees. Positive is up.
    pub pitch: f64,

    /// The heading of the object in degrees. Positive is clockwise.
    pub heading: f64,

    /// The roll of the object in degrees.
    pub roll: f64,
}

impl ObjectDrawInfoDouble {
    /// Create a new `ObjectDrawInfoDouble` with the given parameters.
    #[must_use]
    pub fn new(x: f64, y: f64, z: f64, pitch: f64, heading: f64, roll: f64) -> Self {
        Self {
            x,
            y,
            z,
            pitch,
            heading,
            roll,
        }
    }
}

impl std::fmt::Display for ObjectDrawInfoDouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "ObjectDrawInfoDouble {{ x: {}, y: {}, z: {}, pitch: {}, heading: {}, roll: {} }}",
            self.x, self.y, self.z, self.pitch, self.heading, self.roll
        )
    }
}

/// Load an OBJ file (`XPLMLoadObject`).
///
/// `path` is relative to the X-Plane folder, e.g. `"Resources/plugins/MyPlugin/assets/thing.obj"`.
/// It isn't affected by the native-paths setting. Loading blocks until the object is ready; for a
/// large object, consider `load_object_async`.
///
/// If X-Plane has already loaded the object, the existing object is shared. Each successful load
/// must be balanced by an unload, which dropping the returned [`ObjectRef`] does.
///
/// Register any custom datarefs the object animates with *before* loading it: otherwise X-Plane
/// disables those animations.
///
/// # Errors
///
/// - [`LoadObjectError::PathContainsNul`] if `path` contains a NUL byte.
/// - [`LoadObjectError::LoadFailed`] if X-Plane couldn't load it (not found, or not a valid OBJ).
///
/// # Example
///
/// ```ignore
/// #[xplm_plugin]
/// struct MyPlugin {
///     object: Option<ObjectRef>,
/// }
///
/// // in `plugin_start()`. The path is relative to the X-Plane folder; for an object in the
/// // plugin's own `assets/` folder, wherever the plugin is installed, build it with
/// // `plugin_folder()` and `FilePathUtilities::xplane_relative_path`.
/// match load_object("Resources/plugins/MyPlugin/assets/thing.obj") {
///     Ok(object) => self.object = Some(object),
///     Err(err) => log!("could not load the object: {err}\n"),
/// }
///
/// // in `plugin_stop()`: dropping the `ObjectRef` unloads it
/// self.object = None;
/// ```
pub fn load_object(path: &str) -> Result<ObjectRef, LoadObjectError> {
    let c_path = CString::new(path).map_err(|_| LoadObjectError::PathContainsNul)?;
    // SAFETY: `c_path` is a valid NUL-terminated string that outlives the call. X-Plane returns
    // a handle we now own (one load), or null on failure, which `from_raw` turns into `None`.
    let raw_object = unsafe { xplm_oxide_sys::xplm_scenery::XPLMLoadObject(c_path.as_ptr()) };
    ObjectRef::from_raw(raw_object, path.to_owned()).ok_or(LoadObjectError::LoadFailed)
}

/// The closure `load_object_async` runs when the load finishes.
type ObjectLoadedCallback = Box<dyn FnOnce(Result<ObjectRef, LoadObjectError>)>;

/// What `load_object_async` hands X-Plane as the refcon: the path (for the `ObjectRef`) and the
/// closure to run.
struct PendingLoad {
    path: String,
    on_loaded: ObjectLoadedCallback,
}

/// Load an OBJ file without stopping the sim (`XPLMLoadObjectAsync`).
///
/// Returns at once. When X-Plane has loaded the object (for a large object, several seconds
/// later), it calls `on_loaded` once, on the main thread, with the [`ObjectRef`], or with
/// [`LoadObjectError::LoadFailed`] if the file wasn't found or isn't a valid OBJ. `path` is
/// relative to the X-Plane folder, as for [`load_object`].
///
/// - A load can't be cancelled. If the object isn't needed any more when it arrives, drop it.
/// - If the plugin is disabled, X-Plane delivers the result when it's enabled again.
/// - If the plugin is unloaded first, X-Plane never calls back and releases the object itself;
///   the closure is then never run or freed (a small, one-off leak).
/// - A panic in `on_loaded` is caught and logged. An `ObjectRef` it was given is dropped, which
///   unloads it.
///
/// `on_loaded` usually stores the object in the plugin struct with `MyPlugin::with_state`.
///
/// # Errors
///
/// [`LoadObjectError::PathContainsNul`] if `path` contains a NUL byte; `on_loaded` is then never
/// called.
pub fn load_object_async(
    path: &str,
    on_loaded: impl FnOnce(Result<ObjectRef, LoadObjectError>) + 'static,
) -> Result<(), LoadObjectError> {
    let c_path = CString::new(path).map_err(|_| LoadObjectError::PathContainsNul)?;
    let pending = Box::new(PendingLoad {
        path: path.to_owned(),
        on_loaded: Box::new(on_loaded),
    });
    let refcon = Box::into_raw(pending).cast::<c_void>();
    // SAFETY: `c_path` is a valid NUL-terminated string that outlives the call. `refcon` is a
    // leaked `Box<PendingLoad>`; X-Plane passes it back exactly once, to `object_loaded`, which
    // takes ownership of it again.
    unsafe {
        xplm_oxide_sys::xplm_scenery::XPLMLoadObjectAsync(
            c_path.as_ptr(),
            Some(object_loaded),
            refcon,
        );
    }
    Ok(())
}

/// `XPLMObjectLoaded_f` for `load_object_async`: wraps the object and runs the plugin's closure.
unsafe extern "C" fn object_loaded(
    object: xplm_oxide_sys::xplm_scenery::XPLMObjectRef,
    refcon: *mut c_void,
) {
    if refcon.is_null() {
        // Never happens with `load_object_async`, but don't leak a successful load if it does.
        if !object.is_null() {
            // SAFETY: a non-null handle from a successful async load, owned by nobody else.
            unsafe { xplm_oxide_sys::xplm_scenery::XPLMUnloadObject(object) };
        }
        return;
    }
    // SAFETY: `refcon` is the `Box<PendingLoad>` leaked by `load_object_async`, and X-Plane calls
    // this once per load, so it's reclaimed exactly once.
    let pending = unsafe { Box::from_raw(refcon.cast::<PendingLoad>()) };
    let PendingLoad { path, on_loaded } = *pending;
    let result = ObjectRef::from_raw(object, path).ok_or(LoadObjectError::LoadFailed);
    crate::utils::catch_panic("object loaded", (), || on_loaded(result));
}

/// Why a library lookup couldn't run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookupObjectsError {
    /// The virtual path contains a NUL byte, so it can't be passed to X-Plane.
    PathContainsNul,
}

impl std::fmt::Display for LookupObjectsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PathContainsNul => f.write_str("library path contains an interior NUL byte"),
        }
    }
}

impl std::error::Error for LookupObjectsError {}

/// Look a virtual path up in X-Plane's library (`XPLMLookupObjects`).
///
/// Returns every file the library maps `virtual_path` to (e.g.
/// `"lib/airport/Ramp_Equipment/Chocks_1.obj"`), as paths relative to the X-Plane folder, ready
/// for [`load_object`]. Scenery packages can limit objects to certain areas, so give the
/// latitude and longitude where the object will be used. An unknown path gives an empty list.
///
/// # Errors
///
/// [`LookupObjectsError::PathContainsNul`] if `virtual_path` contains a NUL byte.
pub fn lookup_objects(
    virtual_path: &str,
    latitude: f32,
    longitude: f32,
) -> Result<Vec<String>, LookupObjectsError> {
    let c_path = CString::new(virtual_path).map_err(|_| LookupObjectsError::PathContainsNul)?;
    let mut paths: Vec<String> = Vec::new();
    // SAFETY: `c_path` is a valid NUL-terminated string. The enumerator is "fully synchronous"
    // (XPLMScenery.h): every call to `collect_library_path` completes before `XPLMLookupObjects`
    // returns, so the `&mut paths` passed as its refcon is valid for all of them.
    let _count = unsafe {
        xplm_oxide_sys::xplm_scenery::XPLMLookupObjects(
            c_path.as_ptr(),
            latitude,
            longitude,
            Some(collect_library_path),
            (&raw mut paths).cast::<c_void>(),
        )
    };
    Ok(paths)
}

/// `XPLMLibraryEnumerator_f` for `lookup_objects`: appends one path to the `Vec<String>` refcon.
unsafe extern "C" fn collect_library_path(file_path: *const c_char, refcon: *mut c_void) {
    if file_path.is_null() || refcon.is_null() {
        return;
    }
    // SAFETY: `refcon` is the `&mut Vec<String>` from `lookup_objects`, valid for the whole
    // lookup and not otherwise used while X-Plane runs this callback.
    let paths = unsafe { &mut *refcon.cast::<Vec<String>>() };
    // SAFETY: X-Plane passes a valid NUL-terminated path, valid for this call.
    let path = unsafe { CStr::from_ptr(file_path) }
        .to_string_lossy()
        .into_owned();
    crate::utils::catch_panic("library lookup", (), || paths.push(path));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A raw probe result as X-Plane would fill it in.
    fn raw_probe_info() -> xplmscenery::XPLMProbeInfo_t {
        xplmscenery::XPLMProbeInfo_t {
            structSize: 0,
            locationX: 1.0,
            locationY: 2.0,
            locationZ: 3.0,
            normalX: 0.0,
            normalY: 1.0,
            normalZ: 0.0,
            velocityX: 4.0,
            velocityY: 5.0,
            velocityZ: 6.0,
            is_wet: 1,
        }
    }

    #[test]
    fn probe_enums_round_trip() {
        for &probe_type in ProbeType::ALL {
            assert_eq!(ProbeType::from_raw(probe_type.as_raw()), Some(probe_type));
        }
        for &result in ProbeResult::ALL {
            assert_eq!(ProbeResult::from_raw(result.as_raw()), Some(result));
        }
        // Unknown values are no longer turned into a variant.
        assert_eq!(ProbeType::from_raw(7), None);
        assert_eq!(ProbeResult::from_raw(7), None);
    }

    #[test]
    fn probe_hit_copies_every_field() {
        let info = probe_outcome(Some(ProbeResult::ProbeHitTerrain), &raw_probe_info());
        assert_eq!(
            info,
            Ok(ProbeInfo {
                loc_x: 1.0,
                loc_y: 2.0,
                loc_z: 3.0,
                norm_vec_x: 0.0,
                norm_vec_y: 1.0,
                norm_vec_z: 0.0,
                velocity_x: 4.0,
                velocity_y: 5.0,
                velocity_z: 6.0,
                is_wet: true,
            })
        );
    }

    #[test]
    fn probe_misses_and_failures_are_errors() {
        let raw = raw_probe_info();
        assert_eq!(
            probe_outcome(Some(ProbeResult::ProbeMissedTerrain), &raw),
            Err(ProbeError::Missed)
        );
        assert_eq!(
            probe_outcome(Some(ProbeResult::ProbeError), &raw),
            Err(ProbeError::Failed)
        );
        // A result this crate doesn't know is a failure, not a hit.
        assert_eq!(probe_outcome(None, &raw), Err(ProbeError::Failed));
    }

    #[test]
    fn null_object_handle_is_not_wrapped() {
        assert!(ObjectRef::from_raw(std::ptr::null_mut(), String::from("missing.obj")).is_none());
    }

    #[test]
    fn library_paths_are_collected_by_the_enumerator() {
        let mut paths: Vec<String> = Vec::new();
        let first = CString::new("Resources/default scenery/a.obj").unwrap();
        let second = CString::new("Resources/default scenery/b.obj").unwrap();
        let refcon = (&raw mut paths).cast::<c_void>();
        // SAFETY: valid NUL-terminated strings and a valid `&mut Vec<String>` refcon, as
        // `XPLMLookupObjects` would pass them. A null path is skipped.
        unsafe {
            collect_library_path(first.as_ptr(), refcon);
            collect_library_path(std::ptr::null(), refcon);
            collect_library_path(second.as_ptr(), refcon);
        }
        assert_eq!(
            paths,
            [
                "Resources/default scenery/a.obj",
                "Resources/default scenery/b.obj"
            ]
        );
    }

    #[test]
    fn failed_async_load_reaches_the_closure_as_an_error() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let seen: Rc<RefCell<Option<Result<(), LoadObjectError>>>> = Rc::new(RefCell::new(None));
        let closure_seen = Rc::clone(&seen);
        let pending = Box::new(PendingLoad {
            path: String::from("missing.obj"),
            on_loaded: Box::new(move |result| {
                *closure_seen.borrow_mut() = Some(result.map(|_| ()));
            }),
        });
        // SAFETY: a leaked `Box<PendingLoad>` refcon and a null object, as X-Plane passes them
        // for a failed load. No XPLM call is made for a null object.
        unsafe {
            object_loaded(
                std::ptr::null_mut(),
                Box::into_raw(pending).cast::<c_void>(),
            );
        };
        assert_eq!(*seen.borrow(), Some(Err(LoadObjectError::LoadFailed)));
    }

    #[test]
    fn library_path_with_nul_is_rejected_before_lookup() {
        assert_eq!(
            lookup_objects("lib/bad\0path.obj", 0.0, 0.0),
            Err(LookupObjectsError::PathContainsNul)
        );
    }

    #[test]
    fn object_path_with_nul_is_rejected_before_loading() {
        // Returns before calling X-Plane, so this runs outside the sim.
        assert_eq!(
            load_object("bad\0path.obj"),
            Err(LoadObjectError::PathContainsNul)
        );
    }
}
