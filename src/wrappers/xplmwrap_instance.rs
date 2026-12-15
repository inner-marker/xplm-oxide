//! Wrapper for the `XPLMInstance` C header: drawing objects as instances.
//!
//! An instance draws a loaded object ([`ObjectRef`], from `xplmwrap_scenery`) somewhere in the
//! world, without a drawing callback. Create it once, then move and animate it from a flight
//! loop with [`Instance::set_position`]. Dropping the [`Instance`] removes it.
//!
//! # Animating an instance with datarefs
//!
//! Each instance keeps its own copy of the datarefs listed when it's created, and
//! `set_position` pushes one `f32` per dataref, in the same order. So several instances of one
//! object can animate independently. From Laminar's
//! [XPLMInstance: Two Tricks](https://developer.x-plane.com/2020/04/xplminstance-two-tricks/):
//!
//! 1. **Register custom datarefs before loading the object.** Otherwise X-Plane disables the
//!    animations that use them.
//! 2. **List them on the instance.** The instance only reads its own copies: X-Plane never calls
//!    the dataref's accessors for it (they can just return 0), and `DataRefTool` can't show an
//!    instance's values.
//!
//! Sim datarefs an object uses but the instance doesn't list are read from the sim as usual, and
//! are the same for every instance.
//!
//! # Rules
//!
//! - Call [`Instance::set_position`] from a flight loop or another non-drawing callback, **never
//!   from a drawing callback** (the SDK says the result is undefined).
//! - Create and drop instances **outside an after-flight-model flight loop**: from a
//!   `FlightLoopPhase::BeforeFlightModel` flight loop, a command or menu handler, or plugin start
//!   or enable. X-Plane 12.4.4 logs "created an instance … during a post-flightloop callback.
//!   This is discouraged - please update the plugin to create and destroy instances
//!   pre-flightloop" when one is created after the flight model.
//! - Instanced objects can't have manipulators or `ATTR_hard`, nor anything else that needs the
//!   object to be part of a DSF or an aircraft (solid walls, cockpit textures, draped geometry).
//! - An instance keeps its own reference to its object, so the [`ObjectRef`] may be dropped once
//!   the instance exists.
//!
//! # Example
//!
//! ```ignore
//! // In `plugin_start`, after registering any custom datarefs the object uses:
//! let object = load_object("Resources/plugins/MyPlugin/assets/thing.obj")?;
//! let instance = Instance::create(&object, &["myplugin/thing/arm_angle"])?;
//! self.instance = Some(instance);
//!
//! // In a flight loop, every frame:
//! if let Some(instance) = &self.instance {
//!     let at = ObjectDrawInfo::new(x, y, z, 0.0, heading, 0.0);
//!     instance.set_position(&at, &[arm_angle])?;
//! }
//! ```

use std::ffi::{CString, c_char, c_void};
use std::ptr::NonNull;

use xplm_oxide_sys::xplm_instance as xplminst;

use crate::xplmwrap_scenery::{ObjectDrawInfo, ObjectRef};
// Double-precision positions are new in XPLM 4.2; coordinate spaces and `XPLMCreateInstanceEx`
// (which use `c_int`) in 4.4.
#[cfg(feature = "xplm420")]
use crate::xplmwrap_scenery::ObjectDrawInfoDouble;
#[cfg(feature = "xplm440")]
use std::ffi::c_int;

/// Why an instance couldn't be created or updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceError {
    /// The dataref name at `index` contains a NUL byte, so it can't be passed to X-Plane.
    DatarefNameContainsNul {
        /// Position of the name in the list given to `create`.
        index: usize,
    },
    /// X-Plane returned no instance.
    CreateFailed,
    /// `InstanceBuilder::build` (XPLM 4.4) was called without any objects.
    NoObjects,
    /// More objects than X-Plane's object count (a C `int`) can hold.
    TooManyObjects,
    /// The aircraft index in a `CoordinateSpace` (XPLM 4.4) doesn't fit X-Plane's aircraft index (a C
    /// `int`).
    AircraftIndexOutOfRange,
    /// `set_position` got the wrong number of dataref values: it needs exactly one per dataref
    /// the instance was created with.
    WrongValueCount {
        /// The number of datarefs the instance was created with.
        expected: usize,
        /// The number of values given.
        got: usize,
    },
}

impl std::fmt::Display for InstanceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DatarefNameContainsNul { index } => {
                write!(f, "dataref name {index} contains an interior NUL byte")
            }
            Self::CreateFailed => f.write_str("X-Plane returned no instance"),
            Self::NoObjects => f.write_str("an instance needs at least one object"),
            Self::TooManyObjects => f.write_str("too many objects for one instance"),
            Self::AircraftIndexOutOfRange => f.write_str("aircraft index out of range"),
            Self::WrongValueCount { expected, got } => write!(
                f,
                "got {got} dataref values for an instance with {expected} datarefs"
            ),
        }
    }
}

impl std::error::Error for InstanceError {}

/// The coordinate space an instance's positions are given in (`XPLMCoordinateSpace_t`, XPLM 4.4).
///
/// Set it when building the instance ([`InstanceBuilder::coordinate_space`]) or change it later
/// ([`Instance::set_coordinate_space`]). Instances made with [`Instance::create`] are in world
/// space.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg(feature = "xplm440")]
pub enum CoordinateSpace {
    /// The sim's local OpenGL coordinates, as for every instance before XPLM 4.4 (the default).
    #[default]
    World,
    /// Relative to an aircraft's centre of gravity and body axes (+X right wing, +Y up, +Z
    /// tail), for objects inside the cockpit or cabin.
    AircraftInterior {
        /// Which aircraft: 0 is the user's.
        aircraft: usize,
    },
    /// Relative to an aircraft's centre of gravity and body axes (+X right wing, +Y up, +Z
    /// tail), for objects mounted outside it. (Today X-Plane treats it like the interior space;
    /// the difference is for lighting in a future release.)
    AircraftExterior {
        /// Which aircraft: 0 is the user's.
        aircraft: usize,
    },
    /// Relative to the camera's position and orientation.
    Camera,
}

#[cfg(feature = "xplm440")]
impl CoordinateSpace {
    /// The SDK's space value and aircraft index. The index is 0 for world and camera space,
    /// where X-Plane ignores it.
    ///
    /// # Errors
    ///
    /// [`InstanceError::AircraftIndexOutOfRange`] if the aircraft index doesn't fit a C `int`.
    pub fn to_raw(self) -> Result<(xplminst::XPLMCoordinateSpace_t, c_int), InstanceError> {
        let aircraft_index = |aircraft: usize| {
            c_int::try_from(aircraft).map_err(|_| InstanceError::AircraftIndexOutOfRange)
        };
        Ok(match self {
            Self::World => (xplminst::xplm_CoordSpace_World.cast_signed(), 0),
            Self::AircraftInterior { aircraft } => (
                xplminst::xplm_CoordSpace_AircraftInterior.cast_signed(),
                aircraft_index(aircraft)?,
            ),
            Self::AircraftExterior { aircraft } => (
                xplminst::xplm_CoordSpace_AircraftExterior.cast_signed(),
                aircraft_index(aircraft)?,
            ),
            Self::Camera => (xplminst::xplm_CoordSpace_Camera.cast_signed(), 0),
        })
    }
}

/// An object instance (`XPLMInstanceRef`). Dropping it destroys the instance
/// (`XPLMDestroyInstance`).
///
/// See the [module docs](self) for how instances are animated, and the rules for using them.
#[derive(Debug)]
pub struct Instance {
    raw: NonNull<c_void>,
    /// The dataref names, kept for the instance's lifetime. X-Plane probably copies them
    /// (`XPPython3` frees its copies straight after creating an instance), but no SDK document
    /// says so, and keeping them costs a few bytes.
    dataref_names: Vec<CString>,
}

impl Instance {
    /// Create an instance of `object` (`XPLMCreateInstance`).
    ///
    /// `datarefs` are the names of the datarefs this instance animates, in the order
    /// [`set_position`](Self::set_position) takes their values. Pass `&[]` for none. Custom
    /// datarefs must have been registered before `object` was loaded.
    ///
    /// The instance isn't drawn until its position is set.
    ///
    /// # Errors
    ///
    /// - [`InstanceError::DatarefNameContainsNul`] if a name contains a NUL byte.
    /// - [`InstanceError::CreateFailed`] if X-Plane returns no instance.
    pub fn create(object: &ObjectRef, datarefs: &[&str]) -> Result<Self, InstanceError> {
        let dataref_names = to_c_names(datarefs)?;
        let mut name_list = null_terminated(&dataref_names);
        // SAFETY: `object` is a loaded, non-null object. `name_list` is a NULL-terminated array
        // of pointers into `dataref_names`, which outlive the call (and the instance). X-Plane
        // returns a new instance we own, or null.
        let raw = unsafe { xplminst::XPLMCreateInstance(object.as_raw(), name_list.as_mut_ptr()) };
        let raw = NonNull::new(raw).ok_or(InstanceError::CreateFailed)?;
        Ok(Self { raw, dataref_names })
    }

    /// The raw `XPLMInstanceRef`. Never null.
    #[must_use]
    pub fn as_raw(&self) -> xplminst::XPLMInstanceRef {
        self.raw.as_ptr()
    }

    /// The number of datarefs this instance was created with, and so the number of values
    /// [`set_position`](Self::set_position) takes.
    #[must_use]
    pub fn dataref_count(&self) -> usize {
        self.dataref_names.len()
    }

    /// Move the instance and set its dataref values (`XPLMInstanceSetPosition`).
    ///
    /// `values` must have exactly one value per dataref, in the order they were listed in
    /// [`create`](Self::create). Call this from a flight loop or another non-drawing callback,
    /// never from a drawing callback.
    ///
    /// # Errors
    ///
    /// [`InstanceError::WrongValueCount`] if `values` doesn't have one value per dataref. X-Plane
    /// would otherwise read past the end of a short slice.
    pub fn set_position(&self, at: &ObjectDrawInfo, values: &[f32]) -> Result<(), InstanceError> {
        check_value_count(self.dataref_count(), values.len())?;
        let position = xplminst::XPLMDrawInfo_t {
            structSize: crate::utils::struct_size::<xplminst::XPLMDrawInfo_t>(),
            x: at.x,
            y: at.y,
            z: at.z,
            pitch: at.pitch,
            heading: at.heading,
            roll: at.roll,
        };
        // SAFETY: `self.raw` is a live instance. `position` is valid for the call. `values` has
        // exactly one `f32` per registered dataref (checked above); for none, `as_ptr` is still
        // non-null, which X-Plane needs (a null pointer crashed animated objects in older
        // versions).
        unsafe {
            xplminst::XPLMInstanceSetPosition(self.as_raw(), &raw const position, values.as_ptr());
        };
        Ok(())
    }

    /// Like [`set_position`](Self::set_position), with a double-precision position
    /// (`XPLMInstanceSetPositionDouble`, XPLM 4.2). Use it for positions far from the local
    /// origin, where `f32` loses precision.
    ///
    /// # Errors
    ///
    /// [`InstanceError::WrongValueCount`] if `values` doesn't have one value per dataref.
    ///
    /// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
    #[cfg(feature = "xplm420")]
    pub fn set_position_double(
        &self,
        at: &ObjectDrawInfoDouble,
        values: &[f32],
    ) -> Result<(), InstanceError> {
        check_value_count(self.dataref_count(), values.len())?;
        let position = xplminst::XPLMDrawInfoDouble_t {
            structSize: crate::utils::struct_size::<xplminst::XPLMDrawInfoDouble_t>(),
            x: at.x,
            y: at.y,
            z: at.z,
            pitch: at.pitch,
            heading: at.heading,
            roll: at.roll,
        };
        // SAFETY: as in `set_position`.
        unsafe {
            xplminst::XPLMInstanceSetPositionDouble(
                self.as_raw(),
                &raw const position,
                values.as_ptr(),
            );
        }
        Ok(())
    }

    /// Have X-Plane move the instance whenever the sim's local coordinate system shifts
    /// (`XPLMInstanceSetAutoShift`, XPLM 4.2), so a static instance only has to be positioned
    /// once. Without it, the plugin must move the instance itself after a shift.
    ///
    /// Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`).
    #[cfg(feature = "xplm420")]
    pub fn set_auto_shift(&self) {
        // SAFETY: `self.raw` is a live instance.
        unsafe { xplminst::XPLMInstanceSetAutoShift(self.as_raw()) };
    }

    /// Start building an instance of one or more objects, with a coordinate space and
    /// auto-shift (`XPLMCreateInstanceEx`, XPLM 4.4). See [`InstanceBuilder`].
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
    #[must_use]
    #[cfg(feature = "xplm440")]
    pub fn builder<'a>() -> InstanceBuilder<'a> {
        InstanceBuilder::default()
    }

    /// Change the coordinate space the instance's positions are given in
    /// (`XPLMInstanceSetCoordinateSpace`, XPLM 4.4).
    ///
    /// The instance doesn't jump: X-Plane re-expresses its current place in the new space, and
    /// then it follows its new parent. From then on, positions passed to
    /// [`set_position`](Self::set_position) must be in the new space. Auto-shift stays set, but
    /// only has an effect in world space.
    ///
    /// # Errors
    ///
    /// [`InstanceError::AircraftIndexOutOfRange`] if the aircraft index doesn't fit a C `int`.
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
    #[cfg(feature = "xplm440")]
    pub fn set_coordinate_space(&self, space: CoordinateSpace) -> Result<(), InstanceError> {
        let (raw_space, aircraft_index) = space.to_raw()?;
        // SAFETY: `self.raw` is a live instance; the space and index are plain values.
        unsafe {
            xplminst::XPLMInstanceSetCoordinateSpace(self.as_raw(), raw_space, aircraft_index);
        };
        Ok(())
    }
}

/// Builds an instance of one or more objects (`XPLMCreateInstanceEx`, XPLM 4.4). Start with
/// [`Instance::builder`].
///
/// The objects move together as one rigid group: each sits at a fixed offset from the instance's
/// origin, and [`Instance::set_position`] moves the origin. They share one dataref list. The set
/// of objects can't change after the instance is built.
///
/// ```ignore
/// let pair = Instance::builder()
///     .object(&giant, ObjectDrawInfo::default())
///     .object(&giant, ObjectDrawInfo::new(15.0, 0.0, 0.0, 0.0, 0.0, 0.0))
///     .datarefs(&["myplugin/giant/wave"])
///     .coordinate_space(CoordinateSpace::AircraftExterior { aircraft: 0 })
///     .build()?;
/// ```
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Default)]
#[cfg(feature = "xplm440")]
pub struct InstanceBuilder<'a> {
    objects: Vec<(&'a ObjectRef, ObjectDrawInfo)>,
    datarefs: Vec<String>,
    space: CoordinateSpace,
    auto_shift: bool,
}

#[cfg(feature = "xplm440")]
impl<'a> InstanceBuilder<'a> {
    /// Add `object` at `offset` from the instance's origin (in the instance's own coordinates).
    /// Use `ObjectDrawInfo::default()` for no offset. The same object may be added more than
    /// once.
    #[must_use]
    pub fn object(mut self, object: &'a ObjectRef, offset: ObjectDrawInfo) -> Self {
        self.objects.push((object, offset));
        self
    }

    /// The datarefs the instance animates, in the order [`Instance::set_position`] takes their
    /// values, shared by all its objects. Replaces any set before.
    #[must_use]
    pub fn datarefs(mut self, names: &[&str]) -> Self {
        self.datarefs = names.iter().map(|name| (*name).to_owned()).collect();
        self
    }

    /// The coordinate space positions are given in. The default is [`CoordinateSpace::World`].
    #[must_use]
    pub fn coordinate_space(mut self, space: CoordinateSpace) -> Self {
        self.space = space;
        self
    }

    /// Whether X-Plane moves the instance when the local coordinate system shifts (see
    /// [`Instance::set_auto_shift`]). Only has an effect in world space. Off by default.
    #[must_use]
    pub fn auto_shift(mut self, on: bool) -> Self {
        self.auto_shift = on;
        self
    }

    /// Create the instance.
    ///
    /// # Errors
    ///
    /// - [`InstanceError::NoObjects`] if no object was added.
    /// - [`InstanceError::TooManyObjects`] if there are more objects than a C `int` can count.
    /// - [`InstanceError::DatarefNameContainsNul`] if a dataref name contains a NUL byte.
    /// - [`InstanceError::AircraftIndexOutOfRange`] if the aircraft index doesn't fit a C `int`.
    /// - [`InstanceError::CreateFailed`] if X-Plane returns no instance.
    pub fn build(self) -> Result<Instance, InstanceError> {
        if self.objects.is_empty() {
            return Err(InstanceError::NoObjects);
        }
        let object_count =
            c_int::try_from(self.objects.len()).map_err(|_| InstanceError::TooManyObjects)?;
        let names: Vec<&str> = self.datarefs.iter().map(String::as_str).collect();
        let dataref_names = to_c_names(&names)?;
        let (coordinate_space, aircraft_index) = self.space.to_raw()?;

        let objects: Vec<xplminst::XPLMInstanceObject_t> = self
            .objects
            .iter()
            .map(|(object, offset)| xplminst::XPLMInstanceObject_t {
                object: object.as_raw(),
                x: offset.x,
                y: offset.y,
                z: offset.z,
                pitch: offset.pitch,
                heading: offset.heading,
                roll: offset.roll,
            })
            .collect();
        let mut name_list = null_terminated(&dataref_names);
        let params = xplminst::XPLMCreateInstance_t {
            structSize: crate::utils::struct_size::<xplminst::XPLMCreateInstance_t>(),
            objects: objects.as_ptr(),
            objectCount: object_count,
            datarefs: name_list.as_mut_ptr(),
            coordinateSpace: coordinate_space,
            aircraftIndex: aircraft_index,
            autoShift: c_int::from(self.auto_shift),
        };
        // SAFETY: `params` is valid for the call. `objects` holds `object_count` entries, each a
        // loaded, non-null object borrowed for `'a` (X-Plane takes its own reference to each).
        // `name_list` is a NULL-terminated array of pointers into `dataref_names`, which outlive
        // the call (and the instance). X-Plane returns a new instance we own, or null.
        let raw = unsafe { xplminst::XPLMCreateInstanceEx(&raw const params) };
        let raw = NonNull::new(raw).ok_or(InstanceError::CreateFailed)?;
        Ok(Instance { raw, dataref_names })
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: `self.raw` is a live instance this `Instance` owns (it isn't `Clone`), so it's
        // destroyed exactly once. Its objects are released by X-Plane with it.
        unsafe { xplminst::XPLMDestroyInstance(self.as_raw()) };
    }
}

/// Copy the dataref names into `CString`s.
fn to_c_names(names: &[&str]) -> Result<Vec<CString>, InstanceError> {
    names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            CString::new(*name).map_err(|_| InstanceError::DatarefNameContainsNul { index })
        })
        .collect()
}

/// The NULL-terminated array of name pointers X-Plane takes. For no names it's `{ NULL }`: the
/// SDK requires a valid array, never a null pointer (and never a dummy `""` name).
fn null_terminated(names: &[CString]) -> Vec<*const c_char> {
    names
        .iter()
        .map(|name| name.as_ptr())
        .chain(std::iter::once(std::ptr::null()))
        .collect()
}

/// Check that `got` dataref values match the `expected` number of datarefs.
fn check_value_count(expected: usize, got: usize) -> Result<(), InstanceError> {
    if expected == got {
        Ok(())
    } else {
        Err(InstanceError::WrongValueCount { expected, got })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    #[test]
    fn dataref_names_become_a_null_terminated_list() {
        let names = to_c_names(&["a/b", "c/d[2]"]).unwrap();
        let list = null_terminated(&names);
        assert_eq!(list.len(), 3);
        // SAFETY: the first two pointers point into `names`, which is still alive.
        let first = unsafe { CStr::from_ptr(list[0]) };
        let second = unsafe { CStr::from_ptr(list[1]) };
        assert_eq!(first.to_str(), Ok("a/b"));
        assert_eq!(second.to_str(), Ok("c/d[2]"));
        assert!(list[2].is_null());
    }

    #[test]
    fn no_datarefs_is_a_list_holding_only_null() {
        let names = to_c_names(&[]).unwrap();
        let list = null_terminated(&names);
        assert_eq!(list.len(), 1);
        assert!(list[0].is_null());
    }

    #[test]
    fn dataref_name_with_nul_reports_its_index() {
        assert_eq!(
            to_c_names(&["ok", "bad\0name"]),
            Err(InstanceError::DatarefNameContainsNul { index: 1 })
        );
    }

    #[test]
    #[cfg(feature = "xplm440")]
    fn coordinate_spaces_map_to_sdk_values() {
        assert_eq!(CoordinateSpace::default(), CoordinateSpace::World);
        assert_eq!(CoordinateSpace::World.to_raw(), Ok((0, 0)));
        assert_eq!(
            CoordinateSpace::AircraftInterior { aircraft: 3 }.to_raw(),
            Ok((1, 3))
        );
        assert_eq!(
            CoordinateSpace::AircraftExterior { aircraft: 0 }.to_raw(),
            Ok((2, 0))
        );
        assert_eq!(CoordinateSpace::Camera.to_raw(), Ok((3, 0)));
    }

    #[test]
    #[cfg(feature = "xplm440")]
    fn aircraft_index_too_large_for_c_int_is_an_error() {
        assert_eq!(
            CoordinateSpace::AircraftExterior {
                aircraft: usize::MAX
            }
            .to_raw(),
            Err(InstanceError::AircraftIndexOutOfRange)
        );
    }

    #[test]
    #[cfg(feature = "xplm440")]
    fn builder_without_objects_is_refused_before_x_plane_is_called() {
        assert_eq!(
            Instance::builder().datarefs(&["a/b"]).build().err(),
            Some(InstanceError::NoObjects)
        );
    }

    #[test]
    fn value_count_must_match_dataref_count() {
        assert_eq!(check_value_count(2, 2), Ok(()));
        assert_eq!(check_value_count(0, 0), Ok(()));
        assert_eq!(
            check_value_count(2, 1),
            Err(InstanceError::WrongValueCount {
                expected: 2,
                got: 1
            })
        );
        assert_eq!(
            check_value_count(0, 3),
            Err(InstanceError::WrongValueCount {
                expected: 0,
                got: 3
            })
        );
    }
}
