//! Safe wrappers around X-Plane data access APIs.
//!
//! # Examples
//! See the `examples/ex5_three_position_switch.rs` example plugin for a demonstration
//! of using these APIs to find and create datarefs, read and write their values, and
//! handle errors.
//!
//! To publish a dataref whose reads and writes run closures (computed, checked, read-only, or with
//! several types), see [`PublishedDataRef`].

use core::ptr;
use std::cell::RefCell;
use std::ffi::{CString, NulError, c_void};
use std::fmt;
use std::os::raw::c_int;
use std::ptr::NonNull;

use xplm_oxide_sys::xplm_data_access::{self as xplmdata, XPLMDataRef};

use crate::utils::len_to_c_int;

mod published;
pub use published::{PublishError, PublishedDataRef, PublishedDataRefBuilder};

// Why the X-Plane calls in this file are sound. The SAFETY comments below refer to these by name.
//
// - HANDLE: every typed wrapper's `xplm_data_ref` is non-null. It comes from `XPLMFindDataRef` or
//   `XPLMRegisterDataAccessor`, and both results are checked for null. X-Plane never destroys a
//   dataref during a run (one whose owner unloads is "orphaned" and reads as 0), so the handle
//   stays valid for as long as the wrapper exists. The wrappers hold raw pointers, so they aren't
//   `Send`: they stay on the thread that made them, X-Plane's main thread.
// - OWNED VALUE: a dataref this plugin creates gives X-Plane a `Box`ed value (or `Vec`) as both
//   accessor refcons. The box is freed only in `Drop`, after `XPLMUnregisterDataAccessor`, so the
//   accessors never see a freed value. The plugin's own wrapper keeps only the raw pointer, so
//   nothing else references the value while X-Plane runs an accessor.

/// Enum representing the different types of datarefs that can be accessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataRefType {
    /// A single `int` (`i32`).
    Int,
    /// A single `float` (`f32`).
    Float,
    /// A single `double` (`f64`).
    Double,
    /// An array of `int`s.
    IntArray,
    /// An array of `float`s.
    FloatArray,
    /// Raw bytes (often a string).
    ByteArray,
    /// None of the types above, or not known.
    Unknown,
}

impl DataRefType {
    /// Returns the corresponding XPLM data type mask for this `DataRefType`.
    fn xplm_mask(self) -> xplmdata::XPLMDataTypeID {
        // bindgen emits the flags as `u32`; X-Plane's mask type is a C int. They are bit flags,
        // so reinterpreting the bits is exactly what's wanted.
        match self {
            Self::Int => xplmdata::xplmType_Int.cast_signed(),
            Self::Float => xplmdata::xplmType_Float.cast_signed(),
            Self::Double => xplmdata::xplmType_Double.cast_signed(),
            Self::IntArray => xplmdata::xplmType_IntArray.cast_signed(),
            Self::FloatArray => xplmdata::xplmType_FloatArray.cast_signed(),
            Self::ByteArray => xplmdata::xplmType_Data.cast_signed(),
            Self::Unknown => 0,
        }
    }

    /// Returns a Vec of all possible `DataRefType` values.
    #[must_use]
    pub fn all() -> Vec<Self> {
        vec![
            Self::Int,
            Self::Float,
            Self::Double,
            Self::IntArray,
            Self::FloatArray,
            Self::ByteArray,
            Self::Unknown,
        ]
    }
}

impl From<i32> for DataRefType {
    fn from(value: i32) -> Self {
        let Ok(value) = u32::try_from(value) else {
            return Self::Unknown;
        };
        match value {
            xplmdata::xplmType_Int => Self::Int,
            xplmdata::xplmType_Float => Self::Float,
            xplmdata::xplmType_Double => Self::Double,
            xplmdata::xplmType_IntArray => Self::IntArray,
            xplmdata::xplmType_FloatArray => Self::FloatArray,
            xplmdata::xplmType_Data => Self::ByteArray,
            _ => Self::Unknown,
        }
    }
}

/// A dynamic dataref handle used for discovery before converting to a typed wrapper.
#[derive(Debug, PartialEq)]
pub enum DataRef {
    /// An int dataref.
    Int(DataRefInt),
    /// A float dataref.
    Float(DataRefFloat),
    /// A double dataref.
    Double(DataRefDouble),
    /// An int array dataref.
    IntArray(DataRefIntArray),
    /// A float array dataref.
    FloatArray(DataRefFloatArray),
    /// A byte array dataref.
    ByteArray(DataRefByteArray),
    /// A dataref whose type isn't one of the above.
    Unknown,
}

impl DataRef {
    /// Find a dataref by name, returning a dynamically-typed handle to it.
    ///
    /// # Errors
    ///
    /// - [`DataRefFindError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`DataRefFindError::NotFound`] if no dataref has that name.
    /// - [`DataRefFindError::TypeMismatch`] if X-Plane reports none of the types this crate supports.
    pub fn find(name: &str) -> Result<Self, DataRefFindError> {
        let c_name = to_cstring(name).map_err(|_| DataRefFindError::NameContainsNul)?;
        // SAFETY: `c_name` is a NUL-terminated C string that outlives the call.
        let xplm_data_ref = unsafe { xplmdata::XPLMFindDataRef(c_name.as_ptr()) };
        if xplm_data_ref.is_null() {
            return Err(DataRefFindError::NotFound {
                name: name.to_owned(),
            });
        }

        // SAFETY: `xplm_data_ref` came from `XPLMFindDataRef` and was checked for null just above.
        let actual_mask = unsafe { xplmdata::XPLMGetDataRefTypes(xplm_data_ref) };
        if (actual_mask & DataRefType::Int.xplm_mask()) != 0 {
            return Ok(Self::Int(DataRefInt::from_raw(name, xplm_data_ref)));
        }
        if (actual_mask & DataRefType::Float.xplm_mask()) != 0 {
            return Ok(Self::Float(DataRefFloat::from_raw(name, xplm_data_ref)));
        }
        if (actual_mask & DataRefType::Double.xplm_mask()) != 0 {
            return Ok(Self::Double(DataRefDouble::from_raw(name, xplm_data_ref)));
        }
        if (actual_mask & DataRefType::IntArray.xplm_mask()) != 0 {
            return Ok(Self::IntArray(DataRefIntArray::from_raw(
                name,
                xplm_data_ref,
            )));
        }
        if (actual_mask & DataRefType::FloatArray.xplm_mask()) != 0 {
            return Ok(Self::FloatArray(DataRefFloatArray::from_raw(
                name,
                xplm_data_ref,
            )));
        }
        if (actual_mask & DataRefType::ByteArray.xplm_mask()) != 0 {
            return Ok(Self::ByteArray(DataRefByteArray::from_raw(
                name,
                xplm_data_ref,
            )));
        }

        Err(DataRefFindError::TypeMismatch {
            name: name.to_owned(),
            expected: DataRefType::Int,
            actual_mask,
        })
    }

    /// Return the name of the dataref.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Int(dr) => dr.name(),
            Self::Float(dr) => dr.name(),
            Self::Double(dr) => dr.name(),
            Self::IntArray(dr) => dr.name(),
            Self::FloatArray(dr) => dr.name(),
            Self::ByteArray(dr) => dr.name(),
            Self::Unknown => "",
        }
    }

    /// Create a dataref with a given name, type, and initial value.
    ///
    /// This function will also register the dataref with X-Plane.
    ///
    /// # Errors
    ///
    /// - [`DataRefCreateError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`DataRefCreateError::RegisterFailed`] if X-Plane does not return a handle for the new dataref.
    /// - [`DataRefCreateError::UnknownType`] if `data_type` is [`DataRefType::Unknown`]; refused
    ///   before X-Plane is called.
    pub fn create(name: &str, data_type: DataRefType) -> Result<Self, DataRefCreateError> {
        match data_type {
            DataRefType::Int => Ok(Self::Int(DataRefInt::create(name, 0)?)),
            DataRefType::Float => Ok(Self::Float(DataRefFloat::create(name, 0.0)?)),
            DataRefType::Double => Ok(Self::Double(DataRefDouble::create(name, 0.0)?)),
            DataRefType::IntArray => Ok(Self::IntArray(DataRefIntArray::create(name, vec![])?)),
            DataRefType::FloatArray => {
                Ok(Self::FloatArray(DataRefFloatArray::create(name, vec![])?))
            }
            DataRefType::ByteArray => Ok(Self::ByteArray(DataRefByteArray::create(name, vec![])?)),
            DataRefType::Unknown => Err(DataRefCreateError::UnknownType),
        }
    }

    /// Get the dataref's type.
    #[must_use]
    pub fn data_type(&self) -> DataRefType {
        match self {
            Self::Int(_) => DataRefType::Int,
            Self::Float(_) => DataRefType::Float,
            Self::Double(_) => DataRefType::Double,
            Self::IntArray(_) => DataRefType::IntArray,
            Self::FloatArray(_) => DataRefType::FloatArray,
            Self::ByteArray(_) => DataRefType::ByteArray,
            Self::Unknown => DataRefType::Unknown,
        }
    }

    /// Try to convert this dynamic dataref handle into a typed wrapper,
    /// returning an error if the type does not match.
    ///
    /// # Errors
    ///
    /// Returns a [`DataRefConversionError`] if this is not an int dataref; its `actual` field reports the real type.
    pub fn try_into_int(self) -> Result<DataRefInt, DataRefConversionError> {
        // Any other variant is a mismatch, including any added later, so `if let` rather than a
        // `match` with a catch-all arm.
        if let Self::Int(v) = self {
            Ok(v)
        } else {
            Err(DataRefConversionError {
                expected: DataRefType::Int,
                actual: self.data_type(),
            })
        }
    }

    /// Try to convert this dynamic dataref handle into a typed wrapper,
    /// returning an error if the type does not match.
    ///
    /// # Errors
    ///
    /// Returns a [`DataRefConversionError`] if this is not a float dataref; its `actual` field reports the real type.
    pub fn try_into_float(self) -> Result<DataRefFloat, DataRefConversionError> {
        if let Self::Float(v) = self {
            Ok(v)
        } else {
            Err(DataRefConversionError {
                expected: DataRefType::Float,
                actual: self.data_type(),
            })
        }
    }

    /// Try to convert this dynamic dataref handle into a [`DataRefDouble`].
    ///
    /// # Errors
    ///
    /// Returns a [`DataRefConversionError`] if this is not a double dataref; its `actual` field reports the real type.
    pub fn try_into_double(self) -> Result<DataRefDouble, DataRefConversionError> {
        if let Self::Double(v) = self {
            Ok(v)
        } else {
            Err(DataRefConversionError {
                expected: DataRefType::Double,
                actual: self.data_type(),
            })
        }
    }

    /// Try to convert this dynamic dataref handle into a [`DataRefIntArray`].
    ///
    /// # Errors
    ///
    /// Returns a [`DataRefConversionError`] if this is not an int array dataref; its `actual` field reports the real type.
    pub fn try_into_int_array(self) -> Result<DataRefIntArray, DataRefConversionError> {
        if let Self::IntArray(v) = self {
            Ok(v)
        } else {
            Err(DataRefConversionError {
                expected: DataRefType::IntArray,
                actual: self.data_type(),
            })
        }
    }

    /// Try to convert this dynamic dataref handle into a [`DataRefFloatArray`].
    ///
    /// # Errors
    ///
    /// Returns a [`DataRefConversionError`] if this is not a float array dataref; its `actual` field reports the real type.
    pub fn try_into_float_array(self) -> Result<DataRefFloatArray, DataRefConversionError> {
        if let Self::FloatArray(v) = self {
            Ok(v)
        } else {
            Err(DataRefConversionError {
                expected: DataRefType::FloatArray,
                actual: self.data_type(),
            })
        }
    }

    /// Try to convert this dynamic dataref handle into a [`DataRefByteArray`].
    ///
    /// # Errors
    ///
    /// Returns a [`DataRefConversionError`] if this is not a byte array dataref; its `actual` field reports the real type.
    pub fn try_into_byte_array(self) -> Result<DataRefByteArray, DataRefConversionError> {
        if let Self::ByteArray(v) = self {
            Ok(v)
        } else {
            Err(DataRefConversionError {
                expected: DataRefType::ByteArray,
                actual: self.data_type(),
            })
        }
    }

    /// Return an `XPLMDataRef` handle for this dataref.
    #[must_use]
    pub fn as_xplm_raw(&self) -> xplmdata::XPLMDataRef {
        match self {
            Self::Int(v) => v.as_xplm_raw(),
            Self::Float(v) => v.as_xplm_raw(),
            Self::Double(v) => v.as_xplm_raw(),
            Self::IntArray(v) => v.as_xplm_raw(),
            Self::FloatArray(v) => v.as_xplm_raw(),
            Self::ByteArray(v) => v.as_xplm_raw(),
            Self::Unknown => std::ptr::null_mut(),
        }
    }

    /// Return the value of the underlying dataref as a float (f32), regardless of its original type.
    ///
    /// Doubles are rounded to the nearest `f32`, and ints above 2^24 in magnitude lose precision.
    ///
    /// # Errors
    ///
    /// Returns a [`DataRefConversionError`] for array datarefs and [`DataRef::Unknown`], which have no single numeric value.
    pub fn as_float(&self) -> Result<f32, DataRefConversionError> {
        match self {
            Self::Int(v) => Ok(v.as_float()),
            Self::Float(v) => Ok(v.get()),
            // Rounding to f32 is the purpose of this function, and std has no non-`as`
            // lossy float conversion.
            #[expect(
                clippy::as_conversions,
                clippy::cast_possible_truncation,
                reason = "rounding f64 to f32 is the point; std has no lossy conversion without `as`"
            )]
            Self::Double(v) => Ok(v.get() as f32),
            Self::IntArray(_) | Self::FloatArray(_) | Self::ByteArray(_) | Self::Unknown => {
                Err(DataRefConversionError {
                    expected: DataRefType::Float,
                    actual: self.data_type(),
                })
            }
        }
    }

    /// Ask X-Plane for a dataref's info.
    ///
    /// # Safety
    ///
    /// `dataref` must be a valid, non-null dataref handle.
    unsafe fn get_dataref_info(dataref: XPLMDataRef) -> DataRefInfo {
        // X-Plane fills this in; it only reads `structSize`, which must be set to the struct's
        // size.
        let mut raw = xplmdata::XPLMDataRefInfo_t {
            structSize: crate::utils::struct_size::<xplmdata::XPLMDataRefInfo_t>(),
            name: ptr::null(),
            type_: 0,
            writable: 0,
            owner: 0,
        };

        // SAFETY: the caller passes a valid, non-null handle (this function's contract), and `raw`
        // is a live `XPLMDataRefInfo_t` with `structSize` set, for X-Plane to fill in.
        unsafe {
            xplmdata::XPLMGetDataRefInfo(dataref, &raw mut raw);
        }

        DataRefInfo::from_xplm_raw(raw)
    }

    /// Get X-Plane's information about this dataref: name, type, writability and owner.
    ///
    /// Returns `None` for [`DataRef::Unknown`], which has no X-Plane handle.
    #[must_use]
    pub fn info(&self) -> Option<DataRefInfo> {
        let handle = self.as_xplm_raw();
        if handle.is_null() {
            return None;
        }
        // SAFETY: `handle` was checked for null above, and comes from one of the typed wrappers:
        // HANDLE (see the top of this file).
        Some(unsafe { Self::get_dataref_info(handle) })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Returned when a [`DataRef`] is converted to a typed handle of the wrong type.
pub struct DataRefConversionError {
    /// The type asked for.
    pub expected: DataRefType,
    /// The dataref's real type.
    pub actual: DataRefType,
}

impl fmt::Display for DataRefConversionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "dataref conversion failed: expected {:?}, got {:?}",
            self.expected, self.actual
        )
    }
}

impl std::error::Error for DataRefConversionError {}

#[derive(Debug)]
/// Why a dataref couldn't be found.
pub enum DataRefFindError {
    /// The name contains a NUL byte, so it can't be passed to X-Plane.
    NameContainsNul,
    /// No dataref has this name.
    NotFound {
        /// The name looked up.
        name: String,
    },
    /// The dataref exists, but not with the type asked for.
    TypeMismatch {
        /// The dataref's name.
        name: String,
        /// The type asked for.
        expected: DataRefType,
        /// The types X-Plane reports for it, as an `XPLMDataTypeID` bit mask.
        actual_mask: xplmdata::XPLMDataTypeID,
    },
}

impl fmt::Display for DataRefFindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NameContainsNul => f.write_str("dataref name contains an interior NUL byte"),
            Self::NotFound { name } => {
                write!(f, "dataref not found: {name}")
            }
            Self::TypeMismatch {
                name,
                expected,
                actual_mask,
            } => {
                write!(
                    f,
                    "dataref type mismatch for {name}: expected {expected:?}, got type mask {actual_mask}"
                )
            }
        }
    }
}

impl std::error::Error for DataRefFindError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Why a dataref couldn't be written.
pub enum DataRefWriteError {
    /// The dataref is read-only.
    NotWritable,
    /// The offset or number of values doesn't fit in a C `int`.
    OutOfRange,
}

impl fmt::Display for DataRefWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotWritable => f.write_str("dataref is not writable"),
            Self::OutOfRange => f.write_str("array offset or length does not fit in a C int"),
        }
    }
}

impl std::error::Error for DataRefWriteError {}

#[derive(Debug)]
/// Why a dataref couldn't be created.
pub enum DataRefCreateError {
    /// The name contains a NUL byte, so it can't be passed to X-Plane.
    NameContainsNul,
    /// X-Plane refused to register the dataref (`XPLMRegisterDataAccessor` returned null).
    RegisterFailed,
    /// [`DataRefType::Unknown`] isn't a type a dataref can be created with.
    UnknownType,
}

impl fmt::Display for DataRefCreateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NameContainsNul => f.write_str("dataref name contains an interior NUL byte"),
            Self::RegisterFailed => f.write_str("XPLMRegisterDataAccessor returned null"),
            Self::UnknownType => f.write_str("a dataref can't be created with an unknown type"),
        }
    }
}

impl std::error::Error for DataRefCreateError {}

/// Trait specifying metadata common to all typed dataref wrappers.
pub trait DataRefTrait {
    /// The dataref's name.
    fn name(&self) -> &str;
    /// The dataref's type.
    fn data_type(&self) -> DataRefType;
    /// The raw `XPLMDataRef` handle, for calling the SDK directly.
    fn xplm_data_ref_ptr(&self) -> *mut c_void;
}

/// Wrapper for integer datarefs.
#[derive(Debug, PartialEq)]
pub struct DataRefInt {
    name: String,
    xplm_data_ref: xplmdata::XPLMDataRef,
    owned_value: Option<*mut c_int>,
}

impl DataRefInt {
    /// Create a `DataRefInt` from a raw `XPLMDataRef` pointer. This is used internally when
    /// finding existing datarefs, and the resulting `DataRefInt` does not own the underlying
    /// dataref or its value.
    fn from_raw(name: &str, xplm_data_ref: xplmdata::XPLMDataRef) -> Self {
        Self {
            name: name.to_owned(),
            xplm_data_ref,
            owned_value: None,
        }
    }

    /// Return the raw `XPLMDataRef` pointer for this dataref.
    #[must_use]
    pub fn as_xplm_raw(&self) -> xplmdata::XPLMDataRef {
        self.xplm_data_ref
    }

    /// Find the dataref given a `&str` input
    ///
    /// # Errors
    ///
    /// - [`DataRefFindError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`DataRefFindError::NotFound`] if no dataref has that name.
    /// - [`DataRefFindError::TypeMismatch`] if the dataref exists but is not an int dataref.
    pub fn find(name: &str) -> Result<Self, DataRefFindError> {
        let xplm_data_ref = find_data_ref(name, DataRefType::Int)?;
        Ok(Self::from_raw(name, xplm_data_ref))
    }

    /// Get the underlying `int (i32)` value
    #[must_use]
    pub fn get(&self) -> i32 {
        // SAFETY: HANDLE (see the top of this file).
        unsafe { xplmdata::XPLMGetDatai(self.xplm_data_ref) }
    }

    /// Set the value of this dataref, returning an error if the dataref is not writable.
    ///
    /// # Errors
    ///
    /// Returns [`DataRefWriteError::NotWritable`] if the dataref is read-only.
    pub fn set(&self, value: i32) -> Result<(), DataRefWriteError> {
        ensure_writable(self.xplm_data_ref)?;
        // SAFETY: HANDLE (see the top of this file). `ensure_writable` checked it isn't read-only.
        unsafe {
            xplmdata::XPLMSetDatai(self.xplm_data_ref, value);
        }
        Ok(())
    }

    /// Create and register an int dataref owned by this plugin, with the given initial value.
    ///
    /// # Errors
    ///
    /// - [`DataRefCreateError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`DataRefCreateError::RegisterFailed`] if X-Plane does not return a handle for the new dataref.
    pub fn create(name: &str, initial_value: i32) -> Result<Self, DataRefCreateError> {
        let c_name = to_cstring(name).map_err(|_| DataRefCreateError::NameContainsNul)?;
        // `c_int` is `i32`, so no conversion is needed.
        let value_ptr: *mut c_int = Box::into_raw(Box::new(initial_value));

        // SAFETY: `c_name` is a valid C string for the call. The accessors match the type, and both
        // refcons are the boxed value, which stays alive until `Drop` unregisters the dataref
        // (OWNED VALUE).
        let xplm_data_ref = unsafe {
            xplmdata::XPLMRegisterDataAccessor(
                c_name.as_ptr(),
                DataRefType::Int.xplm_mask(),
                1,
                Some(read_int_accessor),
                Some(write_int_accessor),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                value_ptr.cast::<c_void>(),
                value_ptr.cast::<c_void>(),
            )
        };

        if xplm_data_ref.is_null() {
            // SAFETY: from `Box::into_raw` above; X-Plane refused the registration, so it kept no
            // copy.
            unsafe {
                drop(Box::from_raw(value_ptr));
            }
            return Err(DataRefCreateError::RegisterFailed);
        }

        Ok(Self {
            name: name.to_owned(),
            xplm_data_ref,
            owned_value: Some(value_ptr),
        })
    }

    /// Return the `float (f32)` equivalent of the underlying `int (i32)` value.
    ///
    /// Values above 2^24 in magnitude are rounded to the nearest `f32`.
    #[must_use]
    // Converting to f32 is the purpose of this function, and std has no non-`as` lossy
    // int-to-float conversion.
    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "converting i32 to f32 is the point; std has no lossy conversion without `as`"
    )]
    pub fn as_float(&self) -> f32 {
        self.get() as f32
    }
}

impl Drop for DataRefInt {
    fn drop(&mut self) {
        if let Some(value_ptr) = self.owned_value.take() {
            // SAFETY: only a wrapper that registered the dataref owns a value, so the handle is its
            // own. Unregistering first means X-Plane won't call the accessors again, so the box
            // (from `Box::into_raw` in `create`) can be freed; `take()` makes sure it happens once.
            unsafe {
                xplmdata::XPLMUnregisterDataAccessor(self.xplm_data_ref);
                drop(Box::from_raw(value_ptr));
            }
        }
    }
}

impl DataRefTrait for DataRefInt {
    fn name(&self) -> &str {
        &self.name
    }

    fn data_type(&self) -> DataRefType {
        DataRefType::Int
    }

    fn xplm_data_ref_ptr(&self) -> *mut c_void {
        self.xplm_data_ref
    }
}

/// Wrapper for float datarefs.
#[derive(Debug, PartialEq)]
pub struct DataRefFloat {
    name: String,
    xplm_data_ref: xplmdata::XPLMDataRef,
    owned_value: Option<*mut f32>,
}

impl DataRefFloat {
    /// Create a `DataRefFloat` from a raw `XPLMDataRef` pointer. This is used internally when
    /// finding existing datarefs, and the resulting `DataRefFloat` does not own the underlying
    /// dataref or its value.
    fn from_raw(name: &str, xplm_data_ref: xplmdata::XPLMDataRef) -> Self {
        Self {
            name: name.to_owned(),
            xplm_data_ref,
            owned_value: None,
        }
    }

    /// Return the raw `XPLMDataRef` pointer for this dataref.
    #[must_use]
    pub fn as_xplm_raw(&self) -> xplmdata::XPLMDataRef {
        self.xplm_data_ref
    }

    /// Find a Float dataref by name
    ///
    /// # Errors
    ///
    /// - [`DataRefFindError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`DataRefFindError::NotFound`] if no dataref has that name.
    /// - [`DataRefFindError::TypeMismatch`] if the dataref exists but is not a float dataref.
    pub fn find(name: &str) -> Result<Self, DataRefFindError> {
        let xplm_data_ref = find_data_ref(name, DataRefType::Float)?;
        Ok(Self::from_raw(name, xplm_data_ref))
    }

    #[must_use]
    /// Get the underlying `float (f32)` value.
    pub fn get(&self) -> f32 {
        // SAFETY: HANDLE (see the top of this file).
        unsafe { xplmdata::XPLMGetDataf(self.xplm_data_ref) }
    }

    /// Set the value of this dataref.
    ///
    /// # Errors
    ///
    /// Returns [`DataRefWriteError::NotWritable`] if the dataref is read-only.
    pub fn set(&self, value: f32) -> Result<(), DataRefWriteError> {
        ensure_writable(self.xplm_data_ref)?;
        // SAFETY: HANDLE (see the top of this file). `ensure_writable` checked it isn't read-only.
        unsafe {
            xplmdata::XPLMSetDataf(self.xplm_data_ref, value);
        }
        Ok(())
    }

    /// Create and register a float dataref owned by this plugin, with the given initial value.
    ///
    /// # Errors
    ///
    /// - [`DataRefCreateError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`DataRefCreateError::RegisterFailed`] if X-Plane does not return a handle for the new dataref.
    pub fn create(name: &str, initial_value: f32) -> Result<Self, DataRefCreateError> {
        let c_name = to_cstring(name).map_err(|_| DataRefCreateError::NameContainsNul)?;
        let value_ptr = Box::into_raw(Box::new(initial_value));

        // SAFETY: `c_name` is a valid C string for the call. The accessors match the type, and both
        // refcons are the boxed value, which stays alive until `Drop` unregisters the dataref
        // (OWNED VALUE).
        let xplm_data_ref = unsafe {
            xplmdata::XPLMRegisterDataAccessor(
                c_name.as_ptr(),
                DataRefType::Float.xplm_mask(),
                1,
                None,
                None,
                Some(read_float_accessor),
                Some(write_float_accessor),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                value_ptr.cast::<c_void>(),
                value_ptr.cast::<c_void>(),
            )
        };

        if xplm_data_ref.is_null() {
            // SAFETY: from `Box::into_raw` above; X-Plane refused the registration, so it kept no
            // copy.
            unsafe {
                drop(Box::from_raw(value_ptr));
            }
            return Err(DataRefCreateError::RegisterFailed);
        }

        Ok(Self {
            name: name.to_owned(),
            xplm_data_ref,
            owned_value: Some(value_ptr),
        })
    }
}

impl Drop for DataRefFloat {
    fn drop(&mut self) {
        if let Some(value_ptr) = self.owned_value.take() {
            // SAFETY: only a wrapper that registered the dataref owns a value, so the handle is its
            // own. Unregistering first means X-Plane won't call the accessors again, so the box
            // (from `Box::into_raw` in `create`) can be freed; `take()` makes sure it happens once.
            unsafe {
                xplmdata::XPLMUnregisterDataAccessor(self.xplm_data_ref);
                drop(Box::from_raw(value_ptr));
            }
        }
    }
}

impl DataRefTrait for DataRefFloat {
    fn name(&self) -> &str {
        &self.name
    }

    fn data_type(&self) -> DataRefType {
        DataRefType::Float
    }

    fn xplm_data_ref_ptr(&self) -> *mut c_void {
        self.xplm_data_ref
    }
}

/// Wrapper for double datarefs.
#[derive(Debug, PartialEq)]
pub struct DataRefDouble {
    name: String,
    xplm_data_ref: xplmdata::XPLMDataRef,
    owned_value: Option<*mut f64>,
}

impl DataRefDouble {
    /// Return the raw `XPLMDataRef` pointer for this dataref.
    #[must_use]
    pub fn as_xplm_raw(&self) -> xplmdata::XPLMDataRef {
        self.xplm_data_ref
    }
}

impl DataRefDouble {
    /// Create a `DataRefDouble` from a raw `XPLMDataRef` pointer. This is used internally when
    /// finding existing datarefs, and the resulting `DataRefDouble` does not own the underlying
    /// dataref or its value.
    fn from_raw(name: &str, xplm_data_ref: xplmdata::XPLMDataRef) -> Self {
        Self {
            name: name.to_owned(),
            xplm_data_ref,
            owned_value: None,
        }
    }

    /// Find a Double dataref by name
    ///
    /// # Errors
    ///
    /// - [`DataRefFindError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`DataRefFindError::NotFound`] if no dataref has that name.
    /// - [`DataRefFindError::TypeMismatch`] if the dataref exists but is not a double dataref.
    pub fn find(name: &str) -> Result<Self, DataRefFindError> {
        let xplm_data_ref = find_data_ref(name, DataRefType::Double)?;
        Ok(Self::from_raw(name, xplm_data_ref))
    }

    #[must_use]
    /// Get the underlying `double (f64)` value.
    pub fn get(&self) -> f64 {
        // SAFETY: HANDLE (see the top of this file).
        unsafe { xplmdata::XPLMGetDatad(self.xplm_data_ref) }
    }

    /// Set the value of this dataref.
    ///
    /// # Errors
    ///
    /// Returns [`DataRefWriteError::NotWritable`] if the dataref is read-only.
    pub fn set(&self, value: f64) -> Result<(), DataRefWriteError> {
        ensure_writable(self.xplm_data_ref)?;
        // SAFETY: HANDLE (see the top of this file). `ensure_writable` checked it isn't read-only.
        unsafe {
            xplmdata::XPLMSetDatad(self.xplm_data_ref, value);
        }
        Ok(())
    }

    /// Create and register a double dataref owned by this plugin, with the given initial value.
    ///
    /// # Errors
    ///
    /// - [`DataRefCreateError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`DataRefCreateError::RegisterFailed`] if X-Plane does not return a handle for the new dataref.
    pub fn create(name: &str, initial_value: f64) -> Result<Self, DataRefCreateError> {
        let c_name = to_cstring(name).map_err(|_| DataRefCreateError::NameContainsNul)?;
        let value_ptr = Box::into_raw(Box::new(initial_value));

        // SAFETY: `c_name` is a valid C string for the call. The accessors match the type, and both
        // refcons are the boxed value, which stays alive until `Drop` unregisters the dataref
        // (OWNED VALUE).
        let xplm_data_ref = unsafe {
            xplmdata::XPLMRegisterDataAccessor(
                c_name.as_ptr(),
                DataRefType::Double.xplm_mask(),
                1,
                None,
                None,
                None,
                None,
                Some(read_double_accessor),
                Some(write_double_accessor),
                None,
                None,
                None,
                None,
                None,
                None,
                value_ptr.cast::<c_void>(),
                value_ptr.cast::<c_void>(),
            )
        };

        if xplm_data_ref.is_null() {
            // SAFETY: from `Box::into_raw` above; X-Plane refused the registration, so it kept no
            // copy.
            unsafe {
                drop(Box::from_raw(value_ptr));
            }
            return Err(DataRefCreateError::RegisterFailed);
        }

        Ok(Self {
            name: name.to_owned(),
            xplm_data_ref,
            owned_value: Some(value_ptr),
        })
    }
}

impl Drop for DataRefDouble {
    fn drop(&mut self) {
        if let Some(value_ptr) = self.owned_value.take() {
            // SAFETY: only a wrapper that registered the dataref owns a value, so the handle is its
            // own. Unregistering first means X-Plane won't call the accessors again, so the box
            // (from `Box::into_raw` in `create`) can be freed; `take()` makes sure it happens once.
            unsafe {
                xplmdata::XPLMUnregisterDataAccessor(self.xplm_data_ref);
                drop(Box::from_raw(value_ptr));
            }
        }
    }
}

impl DataRefTrait for DataRefDouble {
    fn name(&self) -> &str {
        &self.name
    }

    fn data_type(&self) -> DataRefType {
        DataRefType::Double
    }

    fn xplm_data_ref_ptr(&self) -> *mut c_void {
        self.xplm_data_ref
    }
}

/// Wrapper for int array datarefs.
#[derive(Debug, PartialEq)]
pub struct DataRefIntArray {
    name: String,
    xplm_data_ref: xplmdata::XPLMDataRef,
    owned_values: Option<*mut Vec<c_int>>,
}

impl DataRefIntArray {
    /// Return the raw `XPLMDataRef` pointer for this dataref.
    #[must_use]
    pub fn as_xplm_raw(&self) -> xplmdata::XPLMDataRef {
        self.xplm_data_ref
    }

    /// Create a `DataRefIntArray` from a raw `XPLMDataRef` pointer. This is used internally when
    /// finding existing datarefs, and the resulting `DataRefIntArray` does not own the underlying
    /// dataref or its values.
    fn from_raw(name: &str, xplm_data_ref: xplmdata::XPLMDataRef) -> Self {
        Self {
            name: name.to_owned(),
            xplm_data_ref,
            owned_values: None,
        }
    }

    /// Find an Int Array dataref by name
    ///
    /// # Errors
    ///
    /// - [`DataRefFindError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`DataRefFindError::NotFound`] if no dataref has that name.
    /// - [`DataRefFindError::TypeMismatch`] if the dataref exists but is not an int array dataref.
    pub fn find(name: &str) -> Result<Self, DataRefFindError> {
        let xplm_data_ref = find_data_ref(name, DataRefType::IntArray)?;
        Ok(Self::from_raw(name, xplm_data_ref))
    }

    /// Get the values of an Int Array dataref as a `Vec<i32>`.
    ///
    /// # Arguments
    /// - `start_index`: The index of the first element to read.
    /// - `count`: The number of elements to read.
    ///
    /// # For Example
    /// Given an Int Array: `[0, 1, 2, 3, 4, 5, 6]`
    ///
    /// Calling `get(1, 3)` would return a Vec containing `[1, 2, 3]`
    ///
    /// Calling `get(4, 10)` would return a Vec containing `[4, 5, 6]`
    /// - even though we requested 10 elements, only 3 are available after index 4.
    #[must_use]
    pub fn get(&self, start_index: usize, count: usize) -> Vec<i32> {
        // SAFETY: HANDLE (see the top of this file). A null buffer asks for the array's length;
        // nothing is written.
        let total = unsafe { xplmdata::XPLMGetDatavi(self.xplm_data_ref, ptr::null_mut(), 0, 0) };
        let Some(window) = ArrayReadWindow::new(total, start_index, count) else {
            return Vec::new();
        };

        let mut out = vec![0i32; window.len];
        // SAFETY: HANDLE (see the top of this file). `out` holds `window.len` elements, and X-Plane
        // copies at most `window.max`, the same number.
        let copied = unsafe {
            xplmdata::XPLMGetDatavi(
                self.xplm_data_ref,
                out.as_mut_ptr(),
                window.offset,
                window.max,
            )
        };
        window.truncate_to_copied(&mut out, copied);
        out
    }

    /// Set the values of a an Int Array
    ///
    /// # Arguements
    /// - `values`: A slice of i32 values to set the dataref to.
    /// - `offset`: The index of the first element to set.
    ///
    /// # For Example
    /// Given an Int Array: `[0,0,0,0,0]`
    ///
    /// Calling `set(&[1,2], 1)` would update the dataref to `[0,1,2,0,0]`
    ///
    /// # Errors
    ///
    /// - [`DataRefWriteError::NotWritable`] if the dataref is read-only.
    /// - [`DataRefWriteError::OutOfRange`] if `offset` or `values.len()` does not fit in a C `int`.
    pub fn set(&self, values: &[i32], offset: usize) -> Result<(), DataRefWriteError> {
        ensure_writable(self.xplm_data_ref)?;
        if values.is_empty() {
            return Ok(());
        }
        let (offset, len) = array_write_range(offset, values.len())?;
        // SAFETY: HANDLE (see the top of this file). X-Plane reads `len` (`values.len()`) values
        // and doesn't write to them, so casting away `const` is sound.
        unsafe {
            xplmdata::XPLMSetDatavi(self.xplm_data_ref, values.as_ptr().cast_mut(), offset, len);
        }
        Ok(())
    }

    /// Create and register an int array dataref owned by this plugin, with the given initial value.
    ///
    /// # Errors
    ///
    /// - [`DataRefCreateError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`DataRefCreateError::RegisterFailed`] if X-Plane does not return a handle for the new dataref.
    pub fn create(name: &str, initial_values: Vec<i32>) -> Result<Self, DataRefCreateError> {
        let c_name = to_cstring(name).map_err(|_| DataRefCreateError::NameContainsNul)?;
        // `c_int` is `i32`, so the values can be stored as-is.
        let converted: Vec<c_int> = initial_values;
        let values_ptr: *mut Vec<c_int> = Box::into_raw(Box::new(converted));

        // SAFETY: `c_name` is a valid C string for the call. The accessors match the type, and both
        // refcons are the boxed value, which stays alive until `Drop` unregisters the dataref
        // (OWNED VALUE).
        let xplm_data_ref = unsafe {
            xplmdata::XPLMRegisterDataAccessor(
                c_name.as_ptr(),
                DataRefType::IntArray.xplm_mask(),
                1,
                None,
                None,
                None,
                None,
                None,
                None,
                Some(read_int_array_accessor),
                Some(write_int_array_accessor),
                None,
                None,
                None,
                None,
                values_ptr.cast::<c_void>(),
                values_ptr.cast::<c_void>(),
            )
        };

        if xplm_data_ref.is_null() {
            // SAFETY: from `Box::into_raw` above; X-Plane refused the registration, so it kept no
            // copy.
            unsafe {
                drop(Box::from_raw(values_ptr));
            }
            return Err(DataRefCreateError::RegisterFailed);
        }

        Ok(Self {
            name: name.to_owned(),
            xplm_data_ref,
            owned_values: Some(values_ptr),
        })
    }
}

impl Drop for DataRefIntArray {
    fn drop(&mut self) {
        if let Some(values_ptr) = self.owned_values.take() {
            // SAFETY: only a wrapper that registered the dataref owns a value, so the handle is its
            // own. Unregistering first means X-Plane won't call the accessors again, so the box
            // (from `Box::into_raw` in `create`) can be freed; `take()` makes sure it happens once.
            unsafe {
                xplmdata::XPLMUnregisterDataAccessor(self.xplm_data_ref);
                drop(Box::from_raw(values_ptr));
            }
        }
    }
}

impl DataRefTrait for DataRefIntArray {
    fn name(&self) -> &str {
        &self.name
    }

    fn data_type(&self) -> DataRefType {
        DataRefType::IntArray
    }

    fn xplm_data_ref_ptr(&self) -> *mut c_void {
        self.xplm_data_ref
    }
}

/// Wrapper for float array datarefs.
#[derive(Debug, PartialEq)]
pub struct DataRefFloatArray {
    name: String,
    xplm_data_ref: xplmdata::XPLMDataRef,
    owned_values: Option<*mut Vec<f32>>,
}

impl DataRefFloatArray {
    /// Create a `DataRefFloatArray` from a raw `XPLMDataRef` pointer. This is used internally when
    /// finding existing datarefs, and the resulting `DataRefFloatArray` does not own the underlying
    /// dataref or its values.
    fn from_raw(name: &str, xplm_data_ref: xplmdata::XPLMDataRef) -> Self {
        Self {
            name: name.to_owned(),
            xplm_data_ref,
            owned_values: None,
        }
    }

    /// Return the raw `XPLMDataRef` pointer for this dataref.
    #[must_use]
    pub fn as_xplm_raw(&self) -> xplmdata::XPLMDataRef {
        self.xplm_data_ref
    }

    /// Find a Float Array dataref by name
    ///
    /// # Errors
    ///
    /// - [`DataRefFindError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`DataRefFindError::NotFound`] if no dataref has that name.
    /// - [`DataRefFindError::TypeMismatch`] if the dataref exists but is not a float array dataref.
    pub fn find(name: &str) -> Result<Self, DataRefFindError> {
        let xplm_data_ref = find_data_ref(name, DataRefType::FloatArray)?;
        Ok(Self::from_raw(name, xplm_data_ref))
    }

    /// Get the values of a Float Array dataref as a `Vec<f32>`.
    ///
    /// # Arguments
    /// - `start_index`: The index of the first element to read.
    /// - `count`: The number of elements to read.
    ///
    /// # For Example
    /// Given a Float Array: `[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]`
    ///
    /// Calling `get(1, 3)` would return a Vec containing `[1.0, 2.0, 3.0]`
    ///
    /// Calling `get(4, 10)` would return a Vec containing `[4.0, 5.0, 6.0]` - the function should handle out-of-bounds reads gracefully by returning only the available elements.
    #[must_use]
    pub fn get(&self, start_index: usize, count: usize) -> Vec<f32> {
        // SAFETY: HANDLE (see the top of this file). A null buffer asks for the array's length;
        // nothing is written.
        let total = unsafe { xplmdata::XPLMGetDatavf(self.xplm_data_ref, ptr::null_mut(), 0, 0) };
        let Some(window) = ArrayReadWindow::new(total, start_index, count) else {
            return Vec::new();
        };

        let mut out = vec![0.0f32; window.len];
        // SAFETY: HANDLE (see the top of this file). `out` holds `window.len` elements, and X-Plane
        // copies at most `window.max`, the same number.
        let copied = unsafe {
            xplmdata::XPLMGetDatavf(
                self.xplm_data_ref,
                out.as_mut_ptr(),
                window.offset,
                window.max,
            )
        };
        window.truncate_to_copied(&mut out, copied);
        out
    }

    /// Set the values of a Float Array
    ///
    /// # Arguements
    /// - `values`: A slice of f32 values to set the dataref to.
    /// - `offset`: The index of the first element to set.
    ///
    /// # For Example
    /// Given a Float Array: `[0.0, 0.0, 0.0, 0.0, 0.0]`
    ///
    /// Calling `set(&[1.0, 2.0], 1)` would update the dataref to `[0.0, 1.0, 2.0, 0.0, 0.0]`
    ///
    /// # Errors
    ///
    /// - [`DataRefWriteError::NotWritable`] if the dataref is read-only.
    /// - [`DataRefWriteError::OutOfRange`] if `offset` or `values.len()` does not fit in a C `int`.
    pub fn set(&self, values: &[f32], offset: usize) -> Result<(), DataRefWriteError> {
        ensure_writable(self.xplm_data_ref)?;
        if values.is_empty() {
            return Ok(());
        }
        let (offset, len) = array_write_range(offset, values.len())?;
        // SAFETY: HANDLE (see the top of this file). X-Plane reads `len` (`values.len()`) values
        // and doesn't write to them, so casting away `const` is sound.
        unsafe {
            xplmdata::XPLMSetDatavf(self.xplm_data_ref, values.as_ptr().cast_mut(), offset, len);
        }
        Ok(())
    }

    /// Create a new Float Array dataref with the given name and initial values.
    ///
    /// # Errors
    /// `DataRefCreateError` if the dataref could not be created.
    ///
    /// # Returns
    /// A `DataRefFloatArray` instance that owns the created dataref and its values.
    /// The dataref will be automatically unregistered and its memory freed when
    /// the instance is dropped.
    pub fn create(name: &str, initial_values: Vec<f32>) -> Result<Self, DataRefCreateError> {
        let c_name = to_cstring(name).map_err(|_| DataRefCreateError::NameContainsNul)?;
        let values_ptr = Box::into_raw(Box::new(initial_values));

        // SAFETY: `c_name` is a valid C string for the call. The accessors match the type, and both
        // refcons are the boxed value, which stays alive until `Drop` unregisters the dataref
        // (OWNED VALUE).
        let xplm_data_ref = unsafe {
            xplmdata::XPLMRegisterDataAccessor(
                c_name.as_ptr(),
                DataRefType::FloatArray.xplm_mask(),
                1,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Some(read_float_array_accessor),
                Some(write_float_array_accessor),
                None,
                None,
                values_ptr.cast::<c_void>(),
                values_ptr.cast::<c_void>(),
            )
        };

        if xplm_data_ref.is_null() {
            // SAFETY: from `Box::into_raw` above; X-Plane refused the registration, so it kept no
            // copy.
            unsafe {
                drop(Box::from_raw(values_ptr));
            }
            return Err(DataRefCreateError::RegisterFailed);
        }

        Ok(Self {
            name: name.to_owned(),
            xplm_data_ref,
            owned_values: Some(values_ptr),
        })
    }
}

impl Drop for DataRefFloatArray {
    fn drop(&mut self) {
        if let Some(values_ptr) = self.owned_values.take() {
            // SAFETY: only a wrapper that registered the dataref owns a value, so the handle is its
            // own. Unregistering first means X-Plane won't call the accessors again, so the box
            // (from `Box::into_raw` in `create`) can be freed; `take()` makes sure it happens once.
            unsafe {
                xplmdata::XPLMUnregisterDataAccessor(self.xplm_data_ref);
                drop(Box::from_raw(values_ptr));
            }
        }
    }
}

impl DataRefTrait for DataRefFloatArray {
    fn name(&self) -> &str {
        &self.name
    }

    fn data_type(&self) -> DataRefType {
        DataRefType::FloatArray
    }

    fn xplm_data_ref_ptr(&self) -> *mut c_void {
        self.xplm_data_ref
    }
}

/// Wrapper for byte array datarefs.
#[derive(Debug, PartialEq)]
pub struct DataRefByteArray {
    name: String,
    xplm_data_ref: xplmdata::XPLMDataRef,
    owned_values: Option<*mut Vec<u8>>,
}

impl DataRefByteArray {
    /// Create a `DataRefByteArray` from a raw `XPLMDataRef` pointer. This is used internally when
    /// finding existing datarefs, and the resulting `DataRefByteArray` does not own the underlying
    /// dataref or its values.
    fn from_raw(name: &str, xplm_data_ref: xplmdata::XPLMDataRef) -> Self {
        Self {
            name: name.to_owned(),
            xplm_data_ref,
            owned_values: None,
        }
    }

    /// Return the raw `XPLMDataRef` pointer for this dataref.
    #[must_use]
    pub fn as_xplm_raw(&self) -> xplmdata::XPLMDataRef {
        self.xplm_data_ref
    }

    /// Find a Byte Array dataref by name
    ///
    /// # Errors
    /// `DataRefFindError` if the dataref does not exist or is not a Byte Array.
    pub fn find(name: &str) -> Result<Self, DataRefFindError> {
        let xplm_data_ref = find_data_ref(name, DataRefType::ByteArray)?;
        Ok(Self::from_raw(name, xplm_data_ref))
    }

    /// Get the values of a Byte Array dataref as a `Vec<u8>`.
    ///
    /// # Arguments
    /// - `start_index`: The index of the first element to read.
    /// - `count`: The number of elements to read.
    ///
    /// # For Example
    /// Given a Byte Array: `[0, 1, 2, 3, 4, 5, 6]`
    ///
    /// Calling `get(1, 3)` would return a `Vec<u8>` containing `[1, 2, 3]`
    ///
    /// Calling `get(4, 10)` would return a `Vec<u8>` containing `[4, 5, 6]`
    /// - the function should handle out-of-bounds reads gracefully by returning
    ///   only the available elements.
    #[must_use]
    pub fn get(&self, start_index: usize, count: usize) -> Vec<u8> {
        // SAFETY: HANDLE (see the top of this file). A null buffer asks for the array's length;
        // nothing is written.
        let total = unsafe { xplmdata::XPLMGetDatab(self.xplm_data_ref, ptr::null_mut(), 0, 0) };
        let Some(window) = ArrayReadWindow::new(total, start_index, count) else {
            return Vec::new();
        };

        let mut out = vec![0u8; window.len];
        // SAFETY: HANDLE (see the top of this file). `out` holds `window.len` elements, and X-Plane
        // copies at most `window.max`, the same number.
        let copied = unsafe {
            xplmdata::XPLMGetDatab(
                self.xplm_data_ref,
                out.as_mut_ptr().cast::<c_void>(),
                window.offset,
                window.max,
            )
        };
        window.truncate_to_copied(&mut out, copied);
        out
    }

    /// Set `values` into the byte array, starting at element `offset`.
    ///
    /// # Errors
    ///
    /// - [`DataRefWriteError::NotWritable`] if the dataref is read-only.
    /// - [`DataRefWriteError::OutOfRange`] if `offset` or `values.len()` does not fit in a C `int`.
    pub fn set(&self, values: &[u8], offset: usize) -> Result<(), DataRefWriteError> {
        ensure_writable(self.xplm_data_ref)?;
        if values.is_empty() {
            return Ok(());
        }
        let (offset, len) = array_write_range(offset, values.len())?;
        // SAFETY: HANDLE (see the top of this file). X-Plane reads `len` (`values.len()`) values
        // and doesn't write to them, so casting away `const` is sound.
        unsafe {
            xplmdata::XPLMSetDatab(
                self.xplm_data_ref,
                values.as_ptr().cast_mut().cast::<c_void>(),
                offset,
                len,
            );
        }
        Ok(())
    }

    /// Create and register a byte array dataref owned by this plugin, with the given initial value.
    ///
    /// # Errors
    ///
    /// - [`DataRefCreateError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`DataRefCreateError::RegisterFailed`] if X-Plane does not return a handle for the new dataref.
    pub fn create(name: &str, initial_values: Vec<u8>) -> Result<Self, DataRefCreateError> {
        let c_name = to_cstring(name).map_err(|_| DataRefCreateError::NameContainsNul)?;
        let values_ptr = Box::into_raw(Box::new(initial_values));

        // SAFETY: `c_name` is a valid C string for the call. The accessors match the type, and both
        // refcons are the boxed value, which stays alive until `Drop` unregisters the dataref
        // (OWNED VALUE).
        let xplm_data_ref = unsafe {
            xplmdata::XPLMRegisterDataAccessor(
                c_name.as_ptr(),
                DataRefType::ByteArray.xplm_mask(),
                1,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                Some(read_byte_array_accessor),
                Some(write_byte_array_accessor),
                values_ptr.cast::<c_void>(),
                values_ptr.cast::<c_void>(),
            )
        };

        if xplm_data_ref.is_null() {
            // SAFETY: from `Box::into_raw` above; X-Plane refused the registration, so it kept no
            // copy.
            unsafe {
                drop(Box::from_raw(values_ptr));
            }
            return Err(DataRefCreateError::RegisterFailed);
        }

        Ok(Self {
            name: name.to_owned(),
            xplm_data_ref,
            owned_values: Some(values_ptr),
        })
    }
}

impl Drop for DataRefByteArray {
    fn drop(&mut self) {
        if let Some(values_ptr) = self.owned_values.take() {
            // SAFETY: only a wrapper that registered the dataref owns a value, so the handle is its
            // own. Unregistering first means X-Plane won't call the accessors again, so the box
            // (from `Box::into_raw` in `create`) can be freed; `take()` makes sure it happens once.
            unsafe {
                xplmdata::XPLMUnregisterDataAccessor(self.xplm_data_ref);
                drop(Box::from_raw(values_ptr));
            }
        }
    }
}

impl DataRefTrait for DataRefByteArray {
    fn name(&self) -> &str {
        &self.name
    }

    fn data_type(&self) -> DataRefType {
        DataRefType::ByteArray
    }

    fn xplm_data_ref_ptr(&self) -> *mut c_void {
        self.xplm_data_ref
    }
}

fn to_cstring(name: &str) -> Result<CString, NulError> {
    CString::new(name)
}

fn find_data_ref(
    name: &str,
    expected: DataRefType,
) -> Result<xplmdata::XPLMDataRef, DataRefFindError> {
    let c_name = to_cstring(name).map_err(|_| DataRefFindError::NameContainsNul)?;
    // SAFETY: `c_name` is a NUL-terminated C string that outlives the call.
    let xplm_data_ref = unsafe { xplmdata::XPLMFindDataRef(c_name.as_ptr()) };
    if xplm_data_ref.is_null() {
        return Err(DataRefFindError::NotFound {
            name: name.to_owned(),
        });
    }

    // SAFETY: `xplm_data_ref` came from `XPLMFindDataRef` and was checked for null just above.
    let actual_mask = unsafe { xplmdata::XPLMGetDataRefTypes(xplm_data_ref) };
    if (actual_mask & expected.xplm_mask()) == 0 {
        return Err(DataRefFindError::TypeMismatch {
            name: name.to_owned(),
            expected,
            actual_mask,
        });
    }

    Ok(xplm_data_ref)
}

/// Ensures that the given data reference is writable. Returns an error if it is not.
/// Convert an array offset and length for `XPLMSetDatav*`, failing rather than wrapping if either
/// doesn't fit in a C int.
fn array_write_range(offset: usize, len: usize) -> Result<(c_int, c_int), DataRefWriteError> {
    let offset = c_int::try_from(offset).map_err(|_| DataRefWriteError::OutOfRange)?;
    let len = c_int::try_from(len).map_err(|_| DataRefWriteError::OutOfRange)?;
    Ok((offset, len))
}

/// The slice of an array dataref that an array `get(start_index, count)` should read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ArrayReadWindow {
    /// Number of elements to allocate: `count`, clamped to the elements available after `start_index`.
    len: usize,
    /// `start_index` as a C int, for the `inOffset` argument.
    offset: c_int,
    /// `len` as a C int, for the `inMax` argument.
    max: c_int,
}

impl ArrayReadWindow {
    /// `total` is the array length X-Plane reports. Returns `None` if there is nothing to read.
    fn new(total: c_int, start_index: usize, count: usize) -> Option<Self> {
        let total = usize::try_from(total).ok()?;
        let len = count.min(total.saturating_sub(start_index));
        if len == 0 {
            return None;
        }
        Some(Self {
            len,
            offset: c_int::try_from(start_index).ok()?,
            max: c_int::try_from(len).ok()?,
        })
    }

    /// Shrink `out` to the number of elements X-Plane actually copied.
    fn truncate_to_copied<T>(self, out: &mut Vec<T>, copied: c_int) {
        out.truncate(usize::try_from(copied).unwrap_or(0).min(self.len));
    }
}

fn ensure_writable(xplm_data_ref: xplmdata::XPLMDataRef) -> Result<(), DataRefWriteError> {
    // SAFETY: callers pass their wrapper's handle: HANDLE (see the top of this file).
    let can_write = unsafe { xplmdata::XPLMCanWriteDataRef(xplm_data_ref) } != 0;
    if can_write {
        Ok(())
    } else {
        Err(DataRefWriteError::NotWritable)
    }
}

unsafe extern "C" fn read_int_accessor(in_refcon: *mut c_void) -> c_int {
    crate::utils::catch_panic("dataref read accessor", 0, || {
        if in_refcon.is_null() {
            return 0;
        }
        // SAFETY: the refcon is the boxed value from `create`, checked for null above, and alive
        // until the wrapper unregisters (OWNED VALUE).
        unsafe { *in_refcon.cast::<c_int>() }
    })
}

unsafe extern "C" fn write_int_accessor(in_refcon: *mut c_void, in_value: c_int) {
    crate::utils::catch_panic("dataref write accessor", (), || {
        if in_refcon.is_null() {
            return;
        }
        // SAFETY: the refcon is the boxed value from `create`, checked for null above, and alive
        // until the wrapper unregisters (OWNED VALUE). Nothing else references it while X-Plane
        // runs this callback.
        unsafe {
            *in_refcon.cast::<c_int>() = in_value;
        }
    });
}

unsafe extern "C" fn read_float_accessor(in_refcon: *mut c_void) -> f32 {
    crate::utils::catch_panic("dataref read accessor", 0.0, || {
        if in_refcon.is_null() {
            return 0.0;
        }
        // SAFETY: the refcon is the boxed value from `create`, checked for null above, and alive
        // until the wrapper unregisters (OWNED VALUE).
        unsafe { *in_refcon.cast::<f32>() }
    })
}

unsafe extern "C" fn write_float_accessor(in_refcon: *mut c_void, in_value: f32) {
    crate::utils::catch_panic("dataref write accessor", (), || {
        if in_refcon.is_null() {
            return;
        }
        // SAFETY: the refcon is the boxed value from `create`, checked for null above, and alive
        // until the wrapper unregisters (OWNED VALUE). Nothing else references it while X-Plane
        // runs this callback.
        unsafe {
            *in_refcon.cast::<f32>() = in_value;
        }
    });
}

unsafe extern "C" fn read_double_accessor(in_refcon: *mut c_void) -> f64 {
    crate::utils::catch_panic("dataref read accessor", 0.0, || {
        if in_refcon.is_null() {
            return 0.0;
        }
        // SAFETY: the refcon is the boxed value from `create`, checked for null above, and alive
        // until the wrapper unregisters (OWNED VALUE).
        unsafe { *in_refcon.cast::<f64>() }
    })
}

unsafe extern "C" fn write_double_accessor(in_refcon: *mut c_void, in_value: f64) {
    crate::utils::catch_panic("dataref write accessor", (), || {
        if in_refcon.is_null() {
            return;
        }
        // SAFETY: the refcon is the boxed value from `create`, checked for null above, and alive
        // until the wrapper unregisters (OWNED VALUE). Nothing else references it while X-Plane
        // runs this callback.
        unsafe {
            *in_refcon.cast::<f64>() = in_value;
        }
    });
}

/// The `(start, count)` window of an owned array that an accessor callback should copy.
///
/// `count` is 0 (nothing to copy) if `offset` or `max` is negative or `offset` is past the end.
fn array_window(len: usize, offset: c_int, max: c_int) -> (usize, usize) {
    let (Ok(start), Ok(requested)) = (usize::try_from(offset), usize::try_from(max)) else {
        return (0, 0);
    };
    let available = len.saturating_sub(start);
    (start, requested.min(available))
}

unsafe extern "C" fn read_int_array_accessor(
    in_refcon: *mut c_void,
    out_values: *mut c_int,
    in_offset: c_int,
    in_max: c_int,
) -> c_int {
    crate::utils::catch_panic("dataref read accessor", 0, || {
        if in_refcon.is_null() {
            return 0;
        }

        // SAFETY: the refcon is the boxed `Vec` from `create`, checked for null above, and alive
        // until the wrapper unregisters (OWNED VALUE).
        let values = unsafe { &*in_refcon.cast::<Vec<c_int>>() };
        if out_values.is_null() {
            return len_to_c_int(values.len());
        }

        let (start, count) = array_window(values.len(), in_offset, in_max);
        if count == 0 {
            return 0;
        }

        // SAFETY: `array_window` keeps `start + count` within `values`, and X-Plane's buffer has
        // room for `in_max` elements, at least `count`. The two buffers don't overlap.
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr().add(start), out_values, count);
        }
        len_to_c_int(count)
    })
}

unsafe extern "C" fn write_int_array_accessor(
    in_refcon: *mut c_void,
    in_values: *mut c_int,
    in_offset: c_int,
    in_count: c_int,
) {
    crate::utils::catch_panic("dataref write accessor", (), || {
        if in_refcon.is_null() || in_values.is_null() {
            return;
        }

        // SAFETY: the refcon is the boxed `Vec` from `create`, checked for null above, and alive
        // until the wrapper unregisters (OWNED VALUE). Nothing else references it while X-Plane
        // runs this callback.
        let values = unsafe { &mut *in_refcon.cast::<Vec<c_int>>() };
        let (start, count) = array_window(values.len(), in_offset, in_count);
        if count == 0 {
            return;
        }

        // SAFETY: X-Plane passes at least `count` values (`array_window` caps `count` at what it
        // says it passes), and `start + count` is within `values`. The two buffers don't overlap.
        unsafe {
            ptr::copy_nonoverlapping(in_values, values.as_mut_ptr().add(start), count);
        }
    });
}

unsafe extern "C" fn read_float_array_accessor(
    in_refcon: *mut c_void,
    out_values: *mut f32,
    in_offset: c_int,
    in_max: c_int,
) -> c_int {
    crate::utils::catch_panic("dataref read accessor", 0, || {
        if in_refcon.is_null() {
            return 0;
        }

        // SAFETY: the refcon is the boxed `Vec` from `create`, checked for null above, and alive
        // until the wrapper unregisters (OWNED VALUE).
        let values = unsafe { &*in_refcon.cast::<Vec<f32>>() };
        if out_values.is_null() {
            return len_to_c_int(values.len());
        }

        let (start, count) = array_window(values.len(), in_offset, in_max);
        if count == 0 {
            return 0;
        }

        // SAFETY: `array_window` keeps `start + count` within `values`, and X-Plane's buffer has
        // room for `in_max` elements, at least `count`. The two buffers don't overlap.
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr().add(start), out_values, count);
        }
        len_to_c_int(count)
    })
}

unsafe extern "C" fn write_float_array_accessor(
    in_refcon: *mut c_void,
    in_values: *mut f32,
    in_offset: c_int,
    in_count: c_int,
) {
    crate::utils::catch_panic("dataref write accessor", (), || {
        if in_refcon.is_null() || in_values.is_null() {
            return;
        }

        // SAFETY: the refcon is the boxed `Vec` from `create`, checked for null above, and alive
        // until the wrapper unregisters (OWNED VALUE). Nothing else references it while X-Plane
        // runs this callback.
        let values = unsafe { &mut *in_refcon.cast::<Vec<f32>>() };
        let (start, count) = array_window(values.len(), in_offset, in_count);
        if count == 0 {
            return;
        }

        // SAFETY: X-Plane passes at least `count` values (`array_window` caps `count` at what it
        // says it passes), and `start + count` is within `values`. The two buffers don't overlap.
        unsafe {
            ptr::copy_nonoverlapping(in_values, values.as_mut_ptr().add(start), count);
        }
    });
}

unsafe extern "C" fn read_byte_array_accessor(
    in_refcon: *mut c_void,
    out_value: *mut c_void,
    in_offset: c_int,
    in_max_length: c_int,
) -> c_int {
    crate::utils::catch_panic("dataref read accessor", 0, || {
        if in_refcon.is_null() {
            return 0;
        }

        // SAFETY: the refcon is the boxed `Vec` from `create`, checked for null above, and alive
        // until the wrapper unregisters (OWNED VALUE).
        let values = unsafe { &*in_refcon.cast::<Vec<u8>>() };
        if out_value.is_null() {
            return len_to_c_int(values.len());
        }

        let (start, count) = array_window(values.len(), in_offset, in_max_length);
        if count == 0 {
            return 0;
        }

        // SAFETY: `array_window` keeps `start + count` within `values`, and X-Plane's buffer has
        // room for `in_max` elements, at least `count`. The two buffers don't overlap.
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr().add(start), out_value.cast::<u8>(), count);
        }
        len_to_c_int(count)
    })
}

unsafe extern "C" fn write_byte_array_accessor(
    in_refcon: *mut c_void,
    in_value: *mut c_void,
    in_offset: c_int,
    in_length: c_int,
) {
    crate::utils::catch_panic("dataref write accessor", (), || {
        if in_refcon.is_null() || in_value.is_null() {
            return;
        }

        // SAFETY: the refcon is the boxed `Vec` from `create`, checked for null above, and alive
        // until the wrapper unregisters (OWNED VALUE). Nothing else references it while X-Plane
        // runs this callback.
        let values = unsafe { &mut *in_refcon.cast::<Vec<u8>>() };
        let (start, count) = array_window(values.len(), in_offset, in_length);
        if count == 0 {
            return;
        }

        // SAFETY: X-Plane passes at least `count` values (`array_window` caps `count` at what it
        // says it passes), and `start + count` is within `values`. The two buffers don't overlap.
        unsafe {
            ptr::copy_nonoverlapping(in_value.cast::<u8>(), values.as_mut_ptr().add(start), count);
        }
    });
}

// ==================================
// Shared data (XPLMShareData)
// ==================================

/// The closure a [`SharedData`] runs when the data changes.
type ChangeCallback = Box<dyn FnMut()>;

/// Why data couldn't be shared. Returned by [`SharedData::share`] and friends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareError {
    /// The name contains a NUL byte, so it can't be passed to X-Plane.
    NameContainsNul,
    /// [`DataRefType::Unknown`] can't be shared; refused before X-Plane is called.
    UnsupportedType,
    /// Another plugin already shares this name with a different type.
    TypeMismatch {
        /// The shared data's name.
        name: String,
    },
}

impl fmt::Display for ShareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NameContainsNul => write!(f, "shared data name contains a NUL byte"),
            Self::UnsupportedType => write!(f, "shared data needs a known data type"),
            Self::TypeMismatch { name } => {
                write!(f, "{name} is already shared with a different type")
            }
        }
    }
}

impl std::error::Error for ShareError {}

/// This plugin's share of a piece of data shared between plugins (`XPLMShareData`). Dropping it
/// unshares the data (`XPLMUnshareData`).
///
/// Shared data has no owner: X-Plane creates it when the first plugin shares the name, and any
/// plugin can share it, read it and write it. Read and write it with the typed dataref handles,
/// e.g. `DataRefInt::find(shared.name())`. Plugins must agree on each name's type: sharing a name
/// that already exists with a different type fails.
///
/// With a callback ([`share_with_callback`](Self::share_with_callback) or
/// [`share_plugin_fn`](Self::share_plugin_fn)), X-Plane calls it when the data changes; read the
/// new value there. Dropping the handle stops the callback. The data itself stays in X-Plane,
/// with its value, after every plugin has unshared it.
///
/// What X-Plane 12.4.4 does, where the SDK doesn't say (checked by the test bench):
///
/// - **Callbacks run straight away, inside the write** (`set`), before it returns.
/// - **A plugin is told about its own writes too,** not only other plugins' writes.
/// - **A shared array starts with one element** and grows to fit what's written to it.
///
/// Create, use and drop it on the main thread; it isn't `Send`. Don't drop it from inside its own
/// callback: the data is unshared, but the callback is leaked rather than freed while running.
///
/// # Examples
///
/// ```no_run
/// use xplm_oxide::prelude::*;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// // Share a counter with other plugins, and log when one of them changes it.
/// let shared = SharedData::share_with_callback("myteam/shared/counter", DataRefType::Int, || {
///     if let Ok(counter) = DataRefInt::find("myteam/shared/counter") {
///         log!("counter is now {}\n", counter.get());
///     }
/// })?;
/// let counter = DataRefInt::find(shared.name())?;
/// counter.set(counter.get() + 1)?;
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct SharedData {
    name: String,
    /// `name` for X-Plane; `XPLMUnshareData` needs the same name back.
    c_name: CString,
    data_type: DataRefType,
    /// The callback, passed to X-Plane as the refcon; `None` when sharing without one.
    on_change: Option<NonNull<RefCell<ChangeCallback>>>,
}

impl SharedData {
    /// Share `name` as `data_type`, without change notifications.
    ///
    /// # Errors
    ///
    /// - [`ShareError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`ShareError::UnsupportedType`] if `data_type` is [`DataRefType::Unknown`].
    /// - [`ShareError::TypeMismatch`] if `name` is already shared with another type.
    pub fn share(name: &str, data_type: DataRefType) -> Result<Self, ShareError> {
        Self::share_raw(name, data_type, None)
    }

    /// Share `name` as `data_type`, and call `on_change` whenever the data changes.
    ///
    /// # Errors
    ///
    /// As for [`share`](Self::share).
    pub fn share_with_callback(
        name: &str,
        data_type: DataRefType,
        on_change: impl FnMut() + 'static,
    ) -> Result<Self, ShareError> {
        Self::share_raw(name, data_type, Some(Box::new(on_change)))
    }

    /// Share `name` as `data_type`, and call a method on the plugin struct whenever the data
    /// changes.
    ///
    /// `T` is the plugin struct (marked `#[xplm_plugin]`), e.g. `share_plugin_fn::<MyPlugin>(…)`.
    /// If the plugin can't be reached (not loaded, or already in use further up the call stack),
    /// that's logged and this notification is skipped.
    ///
    /// The callback runs inside the write, and a plugin is told about its own writes. So if the
    /// plugin writes the data from its own callbacks (a menu handler, a flight loop), the
    /// notification finds the plugin struct in use (`StateError::Busy`) and is skipped. Use
    /// [`share_with_callback`](Self::share_with_callback), with state kept outside the plugin
    /// struct, if the plugin writes the data itself.
    ///
    /// # Errors
    ///
    /// As for [`share`](Self::share).
    pub fn share_plugin_fn<T: crate::plugin::PluginState>(
        name: &str,
        data_type: DataRefType,
        handler: fn(&mut T),
    ) -> Result<Self, ShareError> {
        Self::share_with_callback(name, data_type, move || {
            if let Err(err) = T::with_state(handler) {
                crate::plugin::log_state_error("shared data change", err);
            }
        })
    }

    /// The shared data's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The type it's shared as.
    #[must_use]
    pub fn data_type(&self) -> DataRefType {
        self.data_type
    }

    fn share_raw(
        name: &str,
        data_type: DataRefType,
        on_change: Option<ChangeCallback>,
    ) -> Result<Self, ShareError> {
        if data_type == DataRefType::Unknown {
            return Err(ShareError::UnsupportedType);
        }
        let c_name = to_cstring(name).map_err(|_| ShareError::NameContainsNul)?;
        let on_change =
            on_change.map(|callback| NonNull::from(Box::leak(Box::new(RefCell::new(callback)))));
        let (func, refcon) = notification_args(on_change);

        // SAFETY: `c_name` is a valid C string for the call. `func` and `refcon` are either both
        // null, or the trampoline and a live `RefCell<ChangeCallback>`, which stays alive until
        // `Drop` unshares (X-Plane's last use of it).
        let shared = unsafe {
            xplmdata::XPLMShareData(c_name.as_ptr(), data_type.xplm_mask(), func, refcon)
        };
        if shared == 0 {
            if let Some(callback) = on_change {
                // SAFETY: leaked just above, and X-Plane refused the share, so it kept no copy.
                drop(unsafe { Box::from_raw(callback.as_ptr()) });
            }
            return Err(ShareError::TypeMismatch {
                name: name.to_owned(),
            });
        }
        Ok(Self {
            name: name.to_owned(),
            c_name,
            data_type,
            on_change,
        })
    }
}

impl Drop for SharedData {
    fn drop(&mut self) {
        let (func, refcon) = notification_args(self.on_change);
        // SAFETY: the same name, type, function and refcon as the `XPLMShareData` call, as the SDK
        // requires. X-Plane stops calling the callback.
        let unshared = unsafe {
            xplmdata::XPLMUnshareData(
                self.c_name.as_ptr(),
                self.data_type.xplm_mask(),
                func,
                refcon,
            )
        };
        // X-Plane returns false when there's no callback to remove, so a share without one always
        // "fails" here (seen in X-Plane 12.4.4); only a failure to remove a callback is worth a
        // log.
        if unshared == 0 && self.on_change.is_some() {
            crate::utils::log(&format!(
                "[xplm-oxide] XPLMUnshareData failed for {}\n",
                self.name
            ));
        }
        if let Some(callback) = self.on_change {
            // SAFETY: from `Box::leak` in `share_raw`, freed only here, and unshared above.
            let _ = unsafe { crate::utils::free_callback_state(callback, "SharedData") };
        }
    }
}

/// The notification function and refcon to pass to `XPLMShareData` / `XPLMUnshareData`: both
/// null without a callback.
fn notification_args(
    on_change: Option<NonNull<RefCell<ChangeCallback>>>,
) -> (xplmdata::XPLMDataChanged_f, *mut c_void) {
    match on_change {
        Some(callback) => (
            Some(data_changed_trampoline),
            callback.as_ptr().cast::<c_void>(),
        ),
        None => (None, ptr::null_mut()),
    }
}

/// The `XPLMDataChanged_f` X-Plane calls when shared data changes; runs the `SharedData`'s
/// callback.
unsafe extern "C" fn data_changed_trampoline(refcon: *mut c_void) {
    crate::utils::catch_panic("shared data change", (), || {
        // SAFETY: the refcon is the `RefCell<ChangeCallback>` from `share_raw`, alive until the
        // `SharedData`'s `Drop`, which unshares first.
        let Some(shared) = (unsafe { refcon.cast::<RefCell<ChangeCallback>>().as_ref() }) else {
            return;
        };
        match shared.try_borrow_mut() {
            Ok(mut callback) => callback(),
            // The callback changed the data itself, and X-Plane notified again straight away.
            Err(_) => crate::utils::log(
                "[xplm-oxide] shared data callback called re-entrantly; notification skipped\n",
            ),
        }
    });
}

/// Get the total number of Datarefs Currently Registered
///
/// From the XPLM API:
/// > Returns the total number of datarefs that have been registered in X-Plane.
#[must_use]
pub fn count_datarefs() -> u32 {
    // SAFETY: takes no arguments.
    let out = unsafe { xplm_oxide_sys::xplm_data_access::XPLMCountDataRefs() };
    // A count is never negative; treat a bogus negative value as "none".
    u32::try_from(out).unwrap_or(0)
}

/// Get datarefs by index
///
/// Given a start index and a count, this function returns a `Vec<XPLMDataRef>` of
/// datarefs. A negative `count` returns an empty `Vec`.
///
/// This function wraps `XPLMGetDataRefsByIndex` from the XPLM API.
#[must_use]
pub fn get_datarefs_by_index(offset: i32, count: i32) -> Vec<XPLMDataRef> {
    // A negative count would otherwise become a huge allocation; return nothing instead.
    let Ok(len) = usize::try_from(count) else {
        return Vec::new();
    };

    // buffer that XPLM will fill
    let mut buffer: Vec<XPLMDataRef> = vec![ptr::null_mut(); len];
    // SAFETY: `buffer` holds `count` handles (`len` is `count`), the most X-Plane writes.
    unsafe {
        xplm_oxide_sys::xplm_data_access::XPLMGetDataRefsByIndex(
            offset,
            count,
            buffer.as_mut_ptr(),
        );
    };
    buffer

    // Vec::<i32>::new() // placeholder
}

/// Information about a dataref
#[derive(Debug, Clone, PartialEq)]
pub struct DataRefInfo {
    /// Name of the dataref
    pub name: String,

    /// Type of the dataref
    pub data_type: DataRefType,

    /// Writable?
    ///
    /// True if the dataref can be written to, false otherwise.
    pub writable: bool,

    /// Owner of the dataref
    ///
    /// This is the plugin ID of the plugin that owns the dataref.
    pub owner: xplm_oxide_sys::xplm_plugin::XPLMPluginID,

    /// Size of this struct
    pub size: i32,
}

impl DataRefInfo {
    #[must_use]
    /// Empty info: no name, `Unknown` type, not writable, owned by X-Plane.
    pub fn new() -> Self {
        Self {
            name: String::new(),
            data_type: DataRefType::Unknown,
            writable: false,
            owner: 0,
            size: 0,
        }
    }

    /// Copy the SDK's `XPLMDataRefInfo_t` into a `DataRefInfo`. The name is copied, not taken.
    ///
    /// Crate-private: it reads `raw.name` as a C string, so `raw` must come from
    /// `XPLMGetDataRefInfo` (or have a null or valid name). It was a safe `pub fn`, which let any
    /// caller pass a bad pointer.
    #[must_use]
    pub(crate) fn from_xplm_raw(raw: xplm_oxide_sys::xplm_data_access::XPLMDataRefInfo_t) -> Self {
        // `raw.name` points at a string owned by X-Plane, so copy it; taking ownership with
        // `CString::from_raw` would free X-Plane's memory.
        let name = if raw.name.is_null() {
            String::new()
        } else {
            // SAFETY: `raw.name` is non-null (checked above). The only caller passes the struct
            // `XPLMGetDataRefInfo` filled in, whose name points at X-Plane's NUL-terminated copy.
            unsafe { std::ffi::CStr::from_ptr(raw.name) }
                .to_string_lossy()
                .into_owned()
        };

        Self {
            name,
            data_type: DataRefType::from(raw.type_),
            writable: raw.writable != 0,
            owner: raw.owner,
            size: raw.structSize,
        }
    }
}

impl core::default::Default for DataRefInfo {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for DataRefInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "DataRefInfo {{ name: {}, data_type: {:?}, writable: {}, owner: {:?}, size: {} }}",
            self.name, self.data_type, self.writable, self.owner, self.size
        )
    }
}

/// Can the dataref be written to?
///
/// From the XPLM API:
/// > Given a dataref, this routine returns true if you can successfully set the data, false otherwise. Some datarefs are read-only.
/// >
/// > NOTE: even if a dataref is marked writable, it may not act writable. This can happen for datarefs that X-Plane writes to on every frame of simulation. In some cases, the dataref is writable but you have to set a separate “override” dataref to 1 to stop X-Plane from writing it.
#[must_use]
pub fn can_write_dataref(dataref: &DataRef) -> bool {
    // SAFETY: the handle is a wrapper's (HANDLE, see the top of this file), or null for
    // `DataRef::Unknown`, which the SDK accepts.
    unsafe { xplm_oxide_sys::xplm_data_access::XPLMCanWriteDataRef(dataref.as_xplm_raw()) != 0 }
}

/// Is the dataref good?
///
/// From the XPLM API:
/// > This function returns true if the passed in handle is a valid dataref that is not orphaned.
/// >
/// > Note: there is normally no need to call this function; datarefs returned by XPLMFindDataRef remain valid (but possibly orphaned) unless there is a complete plugin reload (in which case your plugin is reloaded anyway). Orphaned datarefs can be safely read and return 0. Therefore you never need to call XPLMIsDataRefGood to ‘check’ the safety of a dataref. (XPLMIsDataRefGood performs some slow checking of the handle validity, so it has a perormance cost.)
#[must_use]
pub fn is_dataref_good(dataref: &DataRef) -> bool {
    // SAFETY: the handle is a wrapper's (HANDLE, see the top of this file), or null for
    // `DataRef::Unknown`, which the SDK accepts.
    unsafe { xplm_oxide_sys::xplm_data_access::XPLMIsDataRefGood(dataref.as_xplm_raw()) != 0 }
}

/// Get a Vec of the dataref types for which a dataref is valid
///
/// The XPLM API function returns a bitmack, but this implementation converts it into a Vec of `DataRefType` enums.
#[must_use]
pub fn get_dataref_types(dataref: &DataRef) -> Vec<DataRefType> {
    let types_bitmask =
        // SAFETY: the handle is a wrapper's (HANDLE, see the top of this file), or null for
        // `DataRef::Unknown`, which the SDK accepts.
        unsafe { xplm_oxide_sys::xplm_data_access::XPLMGetDataRefTypes(dataref.as_xplm_raw()) };
    let mut types = Vec::new();
    for data_type in DataRefType::all() {
        // Compare against X-Plane's type bit, not the enum's position.
        if types_bitmask & data_type.xplm_mask() != 0 {
            types.push(data_type);
        }
    }
    types
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn array_window_reads_requested_slice() {
        // [0, 1, 2, 3, 4, 5, 6]: get(1, 3) -> 3 elements from index 1
        assert_eq!(
            ArrayReadWindow::new(7, 1, 3),
            Some(ArrayReadWindow {
                len: 3,
                offset: 1,
                max: 3
            })
        );
    }

    #[test]
    fn array_window_clamps_to_available() {
        // get(4, 10) on a 7-element array -> only 3 elements are available
        assert_eq!(
            ArrayReadWindow::new(7, 4, 10),
            Some(ArrayReadWindow {
                len: 3,
                offset: 4,
                max: 3
            })
        );
    }

    #[test]
    fn array_window_empty_cases() {
        assert_eq!(ArrayReadWindow::new(0, 0, 5), None); // empty array
        assert_eq!(ArrayReadWindow::new(-1, 0, 5), None); // error from X-Plane
        assert_eq!(ArrayReadWindow::new(7, 7, 1), None); // start at the end
        assert_eq!(ArrayReadWindow::new(7, 9, 1), None); // start past the end
        assert_eq!(ArrayReadWindow::new(7, 0, 0), None); // nothing requested
    }

    #[test]
    fn array_write_range_converts_or_errors() {
        assert_eq!(array_write_range(1, 2), Ok((1, 2)));
        let too_big = usize::try_from(c_int::MAX)
            .unwrap_or(usize::MAX)
            .saturating_add(1);
        assert_eq!(
            array_write_range(too_big, 1),
            Err(DataRefWriteError::OutOfRange)
        );
        assert_eq!(
            array_write_range(0, too_big),
            Err(DataRefWriteError::OutOfRange)
        );
    }

    #[test]
    fn accessor_array_window() {
        assert_eq!(array_window(5, 1, 3), (1, 3)); // in range
        assert_eq!(array_window(5, 3, 10), (3, 2)); // clamped to available
        assert_eq!(array_window(5, 5, 1).1, 0); // at the end: nothing to copy
        assert_eq!(array_window(5, 9, 1).1, 0); // past the end
        assert_eq!(array_window(5, 0, 0).1, 0); // nothing requested
        assert_eq!(array_window(5, -1, 3), (0, 0)); // negative offset
        assert_eq!(array_window(5, 0, -3), (0, 0)); // negative max
    }

    #[test]
    fn len_to_c_int_saturates() {
        assert_eq!(len_to_c_int(5), 5);
        assert_eq!(len_to_c_int(usize::MAX), c_int::MAX);
    }

    #[test]
    fn array_window_truncates_to_copied() {
        let window = ArrayReadWindow {
            len: 3,
            offset: 0,
            max: 3,
        };
        let mut out = vec![1, 2, 3];
        window.truncate_to_copied(&mut out, 2);
        assert_eq!(out, vec![1, 2]);
        window.truncate_to_copied(&mut out, -1);
        assert!(out.is_empty());
    }

    // ----- SharedData -----

    #[test]
    fn data_changed_trampoline_runs_the_callback() {
        use std::cell::Cell;
        use std::rc::Rc;
        let calls = Rc::new(Cell::new(0_u32));
        let counter = Rc::clone(&calls);
        let callback: ChangeCallback =
            Box::new(move || counter.set(counter.get().saturating_add(1)));
        let state = NonNull::from(Box::leak(Box::new(RefCell::new(callback))));
        let (func, refcon) = notification_args(Some(state));
        assert!(func.is_some());
        // SAFETY: `refcon` is the live state, as X-Plane would pass it.
        unsafe { data_changed_trampoline(refcon) };
        assert_eq!(calls.get(), 1);
        // SAFETY: from `Box::leak` above; nothing else uses it.
        assert!(unsafe { crate::utils::free_callback_state(state, "test") });
        assert_eq!(
            Rc::strong_count(&calls),
            1,
            "freeing the state drops the closure"
        );
    }

    #[test]
    fn data_changed_trampoline_ignores_a_null_refcon() {
        // SAFETY: a null refcon is checked before anything is dereferenced.
        unsafe { data_changed_trampoline(ptr::null_mut()) };
    }

    #[test]
    fn sharing_without_a_callback_passes_nulls() {
        let (func, refcon) = notification_args(None);
        assert!(func.is_none());
        assert!(refcon.is_null());
    }

    #[test]
    fn unknown_type_is_refused_before_x_plane_is_called() {
        assert_eq!(
            SharedData::share("a/b", DataRefType::Unknown).err(),
            Some(ShareError::UnsupportedType)
        );
    }

    #[test]
    fn creating_an_unknown_type_dataref_is_refused() {
        assert!(matches!(
            DataRef::create("a/b", DataRefType::Unknown),
            Err(DataRefCreateError::UnknownType)
        ));
    }

    #[test]
    fn shared_data_name_with_nul_is_refused() {
        assert_eq!(
            SharedData::share("a\0b", DataRefType::Int).err(),
            Some(ShareError::NameContainsNul)
        );
    }
}
