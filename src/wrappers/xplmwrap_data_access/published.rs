//! Datarefs this plugin publishes whose reads and writes call Rust closures
//! ([`PublishedDataRef`], built with [`PublishedDataRefBuilder`]; `XPLMRegisterDataAccessor`).
//!
//! The value-backed datarefs (`DataRefInt::create` and the others) store a value for X-Plane to
//! read and write. A published dataref instead runs a closure on every read, and another on every
//! write, so its value can be computed, writes can be checked or acted on, it can be read-only,
//! and one dataref can have several types (e.g. readable as both int and float).
//!
//! Plan: `docs/sub-plans/21-closure-datarefs.md`.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::fmt;
use std::os::raw::c_int;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::thread::{self, ThreadId};

use xplm_oxide_sys::xplm_data_access as xplmdata;

use super::{DataRefType, to_cstring};
use crate::plugin::{PluginState, StateError};

// Why the X-Plane calls in this file are sound. The SAFETY comments below refer to this by name.
//
// - SHARED: `register` gives X-Plane a leaked `Box<Shared>` as both accessor refcons. Only
//   `PublishedDataRef`'s `Drop` frees it, after `XPLMUnregisterDataAccessor`, so the trampolines
//   never see a freed `Shared`. The trampolines only take shared references to it; the closures
//   are reached through its `RefCell`, so a re-entrant call can't alias them. On a thread other
//   than the one that registered it, a trampoline touches only `owner_thread` (never written after
//   `register`) and the atomics, so a call there (which the SDK rules out) can't race.

/// A read closure, as stored: plain closures always succeed; `*_plugin_fn` ones fail when the
/// plugin struct can't be reached.
type ReadFn<V> = Box<dyn FnMut() -> Result<V, StateError>>;
/// A write closure, as stored; see [`ReadFn`].
type WriteFn<V> = Box<dyn FnMut(V) -> Result<(), StateError>>;

/// One type's closures. A type is published if it has a read closure.
struct Accessor<V> {
    read: Option<ReadFn<V>>,
    write: Option<WriteFn<V>>,
}

impl<V> Default for Accessor<V> {
    fn default() -> Self {
        Self {
            read: None,
            write: None,
        }
    }
}

impl<V> Accessor<V> {
    const fn has_read(&self) -> bool {
        self.read.is_some()
    }

    const fn has_write(&self) -> bool {
        self.write.is_some()
    }
}

/// Every type's closures.
#[derive(Default)]
struct Accessors {
    int: Accessor<i32>,
    float: Accessor<f32>,
    double: Accessor<f64>,
}

/// Which closures a dataref has, per type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Has {
    data_type: DataRefType,
    read: bool,
    write: bool,
}

impl Accessors {
    /// Which closures there are, for every type in the order X-Plane's mask lists them.
    fn has(&self) -> [Has; 3] {
        [
            Has {
                data_type: DataRefType::Int,
                read: self.int.has_read(),
                write: self.int.has_write(),
            },
            Has {
                data_type: DataRefType::Float,
                read: self.float.has_read(),
                write: self.float.has_write(),
            },
            Has {
                data_type: DataRefType::Double,
                read: self.double.has_read(),
                write: self.double.has_write(),
            },
        ]
    }
}

/// The last value each read returned, given to readers when the closure can't run. Atomics, so a
/// call from the wrong thread can read them without a data race; floats are stored as their bits.
#[derive(Debug, Default)]
struct LastValues {
    int: AtomicI32,
    float: AtomicU32,
    double: AtomicU64,
}

/// The value types a published dataref can have, with where each keeps its closures and last
/// value.
trait Scalar: Copy + Default + 'static {
    fn accessor(accessors: &mut Accessors) -> &mut Accessor<Self>;
    fn load_last(last: &LastValues) -> Self;
    fn store_last(last: &LastValues, value: Self);
}

// `Relaxed` throughout: each value stands alone, and it's only ever written on the main thread.
impl Scalar for i32 {
    fn accessor(accessors: &mut Accessors) -> &mut Accessor<Self> {
        &mut accessors.int
    }
    fn load_last(last: &LastValues) -> Self {
        last.int.load(Ordering::Relaxed)
    }
    fn store_last(last: &LastValues, value: Self) {
        last.int.store(value, Ordering::Relaxed);
    }
}

impl Scalar for f32 {
    fn accessor(accessors: &mut Accessors) -> &mut Accessor<Self> {
        &mut accessors.float
    }
    fn load_last(last: &LastValues) -> Self {
        Self::from_bits(last.float.load(Ordering::Relaxed))
    }
    fn store_last(last: &LastValues, value: Self) {
        last.float.store(value.to_bits(), Ordering::Relaxed);
    }
}

impl Scalar for f64 {
    fn accessor(accessors: &mut Accessors) -> &mut Accessor<Self> {
        &mut accessors.double
    }
    fn load_last(last: &LastValues) -> Self {
        Self::from_bits(last.double.load(Ordering::Relaxed))
    }
    fn store_last(last: &LastValues, value: Self) {
        last.double.store(value.to_bits(), Ordering::Relaxed);
    }
}

/// Why a closure couldn't run, so the reader got the last value (or the write was dropped).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fallback {
    /// One of this dataref's own closures is running: it read or wrote its own dataref.
    Reentrant,
    /// A `*_plugin_fn` closure couldn't reach the plugin struct.
    Plugin(StateError),
    /// X-Plane asked for a type the dataref doesn't have (it shouldn't).
    NoClosure,
}

impl fmt::Display for Fallback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reentrant => f.write_str("used from inside one of its own closures"),
            Self::Plugin(err) => write!(f, "the plugin couldn't be reached ({err})"),
            Self::NoClosure => f.write_str("X-Plane asked for a type it doesn't publish"),
        }
    }
}

/// What X-Plane's refcon points to: the closures and what the trampolines need around them.
struct Shared {
    /// The dataref's name, for log lines.
    name: String,
    /// The thread that registered the dataref: X-Plane's main thread.
    owner_thread: ThreadId,
    last: LastValues,
    /// Set by a call on another thread, which is refused; logged by the next call on the main
    /// thread.
    off_thread_call: AtomicBool,
    /// Main thread only: whether a fallback, or an off-thread call, has been logged already.
    fallback_logged: Cell<bool>,
    off_thread_logged: Cell<bool>,
    accessors: RefCell<Accessors>,
}

impl Shared {
    fn new(name: &str, accessors: Accessors) -> Self {
        Self {
            name: name.to_owned(),
            owner_thread: thread::current().id(),
            last: LastValues::default(),
            off_thread_call: AtomicBool::new(false),
            fallback_logged: Cell::new(false),
            off_thread_logged: Cell::new(false),
            accessors: RefCell::new(accessors),
        }
    }

    /// Whether this call is on the main thread; if not, it's noted (to log later) and refused.
    fn on_owner_thread(&self) -> bool {
        let on_owner = thread::current().id() == self.owner_thread;
        if !on_owner {
            self.off_thread_call.store(true, Ordering::Relaxed);
        }
        on_owner
    }

    /// Run the read closure for `V`, and keep its value as the last value.
    fn read<V: Scalar>(&self) -> Result<V, Fallback> {
        let mut accessors = self
            .accessors
            .try_borrow_mut()
            .map_err(|_| Fallback::Reentrant)?;
        let read = V::accessor(&mut accessors)
            .read
            .as_mut()
            .ok_or(Fallback::NoClosure)?;
        let value = read().map_err(Fallback::Plugin)?;
        V::store_last(&self.last, value);
        Ok(value)
    }

    /// Run the write closure for `V`.
    fn write<V: Scalar>(&self, value: V) -> Result<(), Fallback> {
        let mut accessors = self
            .accessors
            .try_borrow_mut()
            .map_err(|_| Fallback::Reentrant)?;
        let write = V::accessor(&mut accessors)
            .write
            .as_mut()
            .ok_or(Fallback::NoClosure)?;
        write(value).map_err(Fallback::Plugin)
    }

    /// Log the first fallback, and the first refused call from another thread; later ones go
    /// unlogged, as a dataref can be read every frame. Main thread only.
    fn log_once(&self, fallback: Option<Fallback>) {
        if let Some(why) = fallback
            && !self.fallback_logged.replace(true)
        {
            crate::utils::log(&format!(
                "[xplm-oxide] published dataref {}: {why}; readers get its last value and writes \
                 are dropped (logged once)\n",
                self.name
            ));
        }
        if self.off_thread_call.load(Ordering::Relaxed) && !self.off_thread_logged.replace(true) {
            crate::utils::log(&format!(
                "[xplm-oxide] published dataref {}: X-Plane called it from another thread; \
                 refused (logged once)\n",
                self.name
            ));
        }
    }
}

/// The read accessor X-Plane calls for type `V`: runs the read closure, or gives the last value.
unsafe extern "C" fn read_trampoline<V: Scalar>(refcon: *mut c_void) -> V {
    // SAFETY: SHARED (see the top of this file).
    let Some(shared) = (unsafe { refcon.cast::<Shared>().as_ref() }) else {
        return V::default();
    };
    let last = V::load_last(&shared.last);
    if !shared.on_owner_thread() {
        return last;
    }
    crate::utils::catch_panic("published dataref read", last, || {
        let result = shared.read::<V>();
        shared.log_once(result.err());
        result.unwrap_or(last)
    })
}

/// The write accessor X-Plane calls for type `V`: runs the write closure.
unsafe extern "C" fn write_trampoline<V: Scalar>(refcon: *mut c_void, value: V) {
    // SAFETY: SHARED (see the top of this file).
    let Some(shared) = (unsafe { refcon.cast::<Shared>().as_ref() }) else {
        return;
    };
    if !shared.on_owner_thread() {
        return;
    }
    crate::utils::catch_panic("published dataref write", (), || {
        shared.log_once(shared.write(value).err());
    });
}

/// `read_trampoline::<V>` as the accessor pointer for `XPLMRegisterDataAccessor`, or `None`
/// (NULL) if the dataref has no read closure for `V`.
fn reader<V: Scalar>(present: bool) -> Option<unsafe extern "C" fn(*mut c_void) -> V> {
    let read: unsafe extern "C" fn(*mut c_void) -> V = read_trampoline::<V>;
    present.then_some(read)
}

/// `write_trampoline::<V>`, or `None`; see [`reader`].
fn writer<V: Scalar>(present: bool) -> Option<unsafe extern "C" fn(*mut c_void, V)> {
    let write: unsafe extern "C" fn(*mut c_void, V) = write_trampoline::<V>;
    present.then_some(write)
}

/// Why a dataref couldn't be published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublishError {
    /// The name contains a NUL byte, so it can't be passed to X-Plane.
    NameContainsNul,
    /// No read closure was given: a dataref needs at least one type to read.
    NoReadClosure,
    /// A write closure was given for a type that has no read closure.
    WriteWithoutRead(DataRefType),
    /// X-Plane refused to register the dataref (`XPLMRegisterDataAccessor` returned null).
    RegisterFailed,
}

impl fmt::Display for PublishError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NameContainsNul => f.write_str("dataref name contains an interior NUL byte"),
            Self::NoReadClosure => f.write_str("a published dataref needs a read closure"),
            Self::WriteWithoutRead(data_type) => {
                write!(
                    f,
                    "a {data_type:?} write closure needs a {data_type:?} read closure"
                )
            }
            Self::RegisterFailed => f.write_str("XPLMRegisterDataAccessor returned null"),
        }
    }
}

impl std::error::Error for PublishError {}

/// A dataref this plugin publishes, whose reads and writes call Rust closures. Dropping it
/// unregisters the dataref (`XPLMUnregisterDataAccessor`).
///
/// Build one with [`PublishedDataRef::builder`]: each `read_*` closure adds a type, each
/// `write_*` closure makes that type writable. With no write closures, the dataref is read-only.
///
/// # When the closures run
///
/// **Whenever anyone reads or writes the dataref,** inside their `XPLMGetData*` /
/// `XPLMSetData*` call: other plugins, X-Plane itself (object animations, cockpit instruments,
/// instances), dataref tools, and this plugin. So a closure can run before or after this plugin's
/// flight loop in a frame, while X-Plane is drawing, or inside another plugin's callback, and a
/// dataref an object animation uses is read once per object, every frame.
///
/// **Keep read closures cheap.** The crate's own cost is a few nanoseconds a call, but a closure
/// that allocates, formats, logs or looks a dataref up by name costs microseconds, and a thousand
/// reads a frame of that is a stutter. Do the work in a flight loop and have the closure return
/// the stored result (e.g. from a `Cell`).
///
/// # When a closure can't run
///
/// - **Re-entrant:** a closure reads or writes its own dataref (directly, or by something it
///   calls).
/// - **The plugin struct can't be reached** by a `*_plugin_fn` closure: the plugin reads its own
///   dataref from inside its own callback (`StateError::Busy`), or isn't loaded.
/// - **A panic:** caught and logged (every time), as for every callback.
///
/// Then a read gets the **last value** the closure returned (0 before the first read), and a
/// write is dropped. The first such case is logged; later ones aren't, as a dataref can be read
/// every frame. A call from a thread other than the one that registered the dataref (the SDK
/// says it's main-thread only) is refused the same way, and logged once.
///
/// Create, use and drop it on the main thread; it isn't `Send`. If it's dropped inside one of its
/// own closures, the dataref is unregistered, but the closures are leaked rather than freed while
/// running.
///
/// # Examples
///
/// ```no_run
/// use std::cell::Cell;
/// use std::rc::Rc;
/// use xplm_oxide::prelude::*;
///
/// # fn main() -> Result<(), PublishError> {
/// // A brightness setting other plugins can read and set, kept between 0 and 1.
/// let brightness = Rc::new(Cell::new(0.5_f32));
/// let (read, write) = (Rc::clone(&brightness), Rc::clone(&brightness));
/// let published = PublishedDataRef::builder("myteam/myplugin/brightness")
///     .read_float(move || read.get())
///     .write_float(move |value| write.set(value.clamp(0.0, 1.0)))
///     .register()?;
/// # drop(published);
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct PublishedDataRef {
    name: String,
    /// The handle from `XPLMRegisterDataAccessor`, needed to unregister.
    xplm_data_ref: NonNull<c_void>,
    data_types: Vec<DataRefType>,
    writable: bool,
    /// The refcon given to X-Plane (SHARED).
    shared: NonNull<Shared>,
}

impl PublishedDataRef {
    /// Start building a dataref called `name`. Add closures, then call
    /// [`register`](PublishedDataRefBuilder::register).
    ///
    /// Pick a prefix of your own for the name: `sim/` is X-Plane's.
    pub fn builder(name: &str) -> PublishedDataRefBuilder {
        PublishedDataRefBuilder {
            name: name.to_owned(),
            accessors: Accessors::default(),
        }
    }

    /// The dataref's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The types it can be read as (those with a read closure).
    #[must_use]
    pub fn data_types(&self) -> &[DataRefType] {
        &self.data_types
    }

    /// Whether it can be written (it has at least one write closure).
    #[must_use]
    pub const fn is_writable(&self) -> bool {
        self.writable
    }
}

impl Drop for PublishedDataRef {
    fn drop(&mut self) {
        // SAFETY: the handle from `register`, unregistered only here. Afterwards X-Plane doesn't
        // call the trampolines again (the SDK: "your function pointer will not be called
        // anymore"), so the refcon can be freed below.
        unsafe { xplmdata::XPLMUnregisterDataAccessor(self.xplm_data_ref.as_ptr()) };
        // SAFETY: SHARED: the box from `register`, freed only here, after unregistering.
        let _ = unsafe {
            crate::utils::free_unless_in_use(
                self.shared,
                |shared| shared.accessors.try_borrow_mut().is_err(),
                "PublishedDataRef",
            )
        };
    }
}

/// Builds a [`PublishedDataRef`]: add read (and write) closures, then
/// [`register`](Self::register).
///
/// Giving a closure for a type that already has one replaces it.
#[must_use = "call `register` to publish the dataref"]
pub struct PublishedDataRefBuilder {
    name: String,
    accessors: Accessors,
}

impl fmt::Debug for PublishedDataRefBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PublishedDataRefBuilder")
            .field("name", &self.name)
            .field("closures", &self.accessors.has())
            .finish()
    }
}

impl PublishedDataRefBuilder {
    fn with_read<V: Scalar>(mut self, read: ReadFn<V>) -> Self {
        V::accessor(&mut self.accessors).read = Some(read);
        self
    }

    fn with_write<V: Scalar>(mut self, write: WriteFn<V>) -> Self {
        V::accessor(&mut self.accessors).write = Some(write);
        self
    }

    /// Readable as an int: `read` gives the value.
    pub fn read_int(self, mut read: impl FnMut() -> i32 + 'static) -> Self {
        self.with_read(Box::new(move || Ok(read())))
    }

    /// Writable as an int: `write` gets the value written. Needs [`read_int`](Self::read_int).
    pub fn write_int(self, mut write: impl FnMut(i32) + 'static) -> Self {
        self.with_write(Box::new(move |value| {
            write(value);
            Ok(())
        }))
    }

    /// Readable as a float: `read` gives the value.
    pub fn read_float(self, mut read: impl FnMut() -> f32 + 'static) -> Self {
        self.with_read(Box::new(move || Ok(read())))
    }

    /// Writable as a float: `write` gets the value written. Needs
    /// [`read_float`](Self::read_float).
    pub fn write_float(self, mut write: impl FnMut(f32) + 'static) -> Self {
        self.with_write(Box::new(move |value| {
            write(value);
            Ok(())
        }))
    }

    /// Readable as a double: `read` gives the value.
    pub fn read_double(self, mut read: impl FnMut() -> f64 + 'static) -> Self {
        self.with_read(Box::new(move || Ok(read())))
    }

    /// Writable as a double: `write` gets the value written. Needs
    /// [`read_double`](Self::read_double).
    pub fn write_double(self, mut write: impl FnMut(f64) + 'static) -> Self {
        self.with_write(Box::new(move |value| {
            write(value);
            Ok(())
        }))
    }

    /// Readable as an int, from a method on the plugin struct `T` (marked `#[xplm_plugin]`),
    /// e.g. `read_int_plugin_fn::<MyPlugin>(MyPlugin::gear_count)`.
    ///
    /// If the plugin can't be reached (it reads this dataref from inside its own callback, so
    /// it's `Busy`), the reader gets the last value; see [`PublishedDataRef`].
    pub fn read_int_plugin_fn<T: PluginState>(self, read: fn(&mut T) -> i32) -> Self {
        self.with_read(Box::new(move || T::with_state(read)))
    }

    /// Writable as an int, through a method on the plugin struct `T`. If the plugin can't be
    /// reached, the write is dropped; see [`PublishedDataRef`].
    pub fn write_int_plugin_fn<T: PluginState>(self, write: fn(&mut T, i32)) -> Self {
        self.with_write(Box::new(move |value| {
            T::with_state(|plugin| write(plugin, value))
        }))
    }

    /// Readable as a float, from a method on the plugin struct `T`; see
    /// [`read_int_plugin_fn`](Self::read_int_plugin_fn).
    pub fn read_float_plugin_fn<T: PluginState>(self, read: fn(&mut T) -> f32) -> Self {
        self.with_read(Box::new(move || T::with_state(read)))
    }

    /// Writable as a float, through a method on the plugin struct `T`; see
    /// [`write_int_plugin_fn`](Self::write_int_plugin_fn).
    pub fn write_float_plugin_fn<T: PluginState>(self, write: fn(&mut T, f32)) -> Self {
        self.with_write(Box::new(move |value| {
            T::with_state(|plugin| write(plugin, value))
        }))
    }

    /// Readable as a double, from a method on the plugin struct `T`; see
    /// [`read_int_plugin_fn`](Self::read_int_plugin_fn).
    pub fn read_double_plugin_fn<T: PluginState>(self, read: fn(&mut T) -> f64) -> Self {
        self.with_read(Box::new(move || T::with_state(read)))
    }

    /// Writable as a double, through a method on the plugin struct `T`; see
    /// [`write_int_plugin_fn`](Self::write_int_plugin_fn).
    pub fn write_double_plugin_fn<T: PluginState>(self, write: fn(&mut T, f64)) -> Self {
        self.with_write(Box::new(move |value| {
            T::with_state(|plugin| write(plugin, value))
        }))
    }

    /// The types to publish, and whether the dataref is writable, or why the closures given
    /// don't make a dataref.
    fn check(&self) -> Result<(Vec<DataRefType>, bool), PublishError> {
        let has = self.accessors.has();
        if let Some(orphan) = has.iter().find(|has| has.write && !has.read) {
            return Err(PublishError::WriteWithoutRead(orphan.data_type));
        }
        let data_types: Vec<DataRefType> = has
            .iter()
            .filter(|has| has.read)
            .map(|has| has.data_type)
            .collect();
        if data_types.is_empty() {
            return Err(PublishError::NoReadClosure);
        }
        let writable = has.iter().any(|has| has.write);
        Ok((data_types, writable))
    }

    /// Register the dataref with X-Plane. Other plugins can find it straight away.
    ///
    /// # Errors
    ///
    /// - [`PublishError::NameContainsNul`] if the name contains a NUL byte.
    /// - [`PublishError::NoReadClosure`] if no read closure was given.
    /// - [`PublishError::WriteWithoutRead`] if a write closure has no read closure of its type.
    /// - [`PublishError::RegisterFailed`] if X-Plane refuses to register it.
    pub fn register(self) -> Result<PublishedDataRef, PublishError> {
        let (data_types, writable) = self.check()?;
        let c_name = to_cstring(&self.name).map_err(|_| PublishError::NameContainsNul)?;
        let mask = data_types
            .iter()
            .fold(0, |mask, data_type| mask | data_type.xplm_mask());
        let [int, float, double] = self.accessors.has();
        let shared = NonNull::from(Box::leak(Box::new(Shared::new(&self.name, self.accessors))));
        let refcon = shared.as_ptr().cast::<c_void>();

        // SAFETY: `c_name` is a valid C string for the call. Each accessor is the trampoline for
        // its own type, given only for a type with that closure; the refcon is the `Shared` they
        // expect, alive until `Drop` unregisters (SHARED). Arrays come in chunk 2 of plan 21.
        let handle = unsafe {
            xplmdata::XPLMRegisterDataAccessor(
                c_name.as_ptr(),
                mask,
                c_int::from(writable),
                reader::<c_int>(int.read),
                writer::<c_int>(int.write),
                reader::<f32>(float.read),
                writer::<f32>(float.write),
                reader::<f64>(double.read),
                writer::<f64>(double.write),
                None,
                None,
                None,
                None,
                None,
                None,
                refcon,
                refcon,
            )
        };
        let Some(xplm_data_ref) = NonNull::new(handle) else {
            // SAFETY: leaked just above, and X-Plane refused the registration, so it kept no copy.
            drop(unsafe { Box::from_raw(shared.as_ptr()) });
            return Err(PublishError::RegisterFailed);
        };
        Ok(PublishedDataRef {
            name: self.name,
            xplm_data_ref,
            data_types,
            writable,
            shared,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // `register` and the trampolines call X-Plane, so they're tested in the test bench; these
    // cover the checks before registering and the closures' bookkeeping.

    fn check(builder: &PublishedDataRefBuilder) -> Result<(Vec<DataRefType>, bool), PublishError> {
        builder.check()
    }

    #[test]
    fn a_dataref_needs_a_read_closure() {
        let builder = PublishedDataRef::builder("test/none");
        assert_eq!(check(&builder), Err(PublishError::NoReadClosure));
    }

    #[test]
    fn a_write_needs_a_read_of_its_type() {
        let builder = PublishedDataRef::builder("test/orphan")
            .read_int(|| 1)
            .write_float(|_| ());
        assert_eq!(
            check(&builder),
            Err(PublishError::WriteWithoutRead(DataRefType::Float))
        );
    }

    #[test]
    fn types_come_from_the_read_closures() {
        let builder = PublishedDataRef::builder("test/two")
            .read_int(|| 1)
            .read_double(|| 2.0);
        assert_eq!(
            check(&builder),
            Ok((vec![DataRefType::Int, DataRefType::Double], false))
        );
    }

    #[test]
    fn a_write_closure_makes_it_writable() {
        let builder = PublishedDataRef::builder("test/rw")
            .read_float(|| 1.0)
            .write_float(|_| ());
        assert_eq!(check(&builder), Ok((vec![DataRefType::Float], true)));
    }

    #[test]
    fn the_name_is_checked_for_nul() {
        let result = PublishedDataRef::builder("test/\0nul")
            .read_int(|| 1)
            .register();
        assert_eq!(result.err(), Some(PublishError::NameContainsNul));
    }

    fn shared(builder: PublishedDataRefBuilder) -> Shared {
        Shared::new(&builder.name, builder.accessors)
    }

    #[test]
    fn a_read_runs_its_closure_and_keeps_the_value() {
        let mut next = 0.0_f32;
        let shared = shared(PublishedDataRef::builder("test/read").read_float(move || {
            next += 1.5;
            next
        }));
        assert_eq!(shared.read::<f32>(), Ok(1.5));
        assert_eq!(shared.read::<f32>(), Ok(3.0));
        assert_eq!(f32::load_last(&shared.last).to_bits(), 3.0_f32.to_bits());
    }

    #[test]
    fn a_read_inside_its_own_closure_is_refused() {
        let shared = shared(PublishedDataRef::builder("test/reentrant").read_int(|| 7));
        assert_eq!(shared.read::<i32>(), Ok(7));
        let _running = shared.accessors.borrow_mut();
        assert_eq!(shared.read::<i32>(), Err(Fallback::Reentrant));
        assert_eq!(i32::load_last(&shared.last), 7);
    }

    #[test]
    fn an_unreachable_plugin_keeps_the_last_value() {
        let mut builder = PublishedDataRef::builder("test/busy");
        let mut calls = 0;
        builder.accessors.double.read = Some(Box::new(move || {
            calls += 1;
            if calls == 1 {
                Ok(2.5)
            } else {
                Err(StateError::Busy)
            }
        }));
        let shared = shared(builder);
        assert_eq!(shared.read::<f64>(), Ok(2.5));
        assert_eq!(
            shared.read::<f64>(),
            Err(Fallback::Plugin(StateError::Busy))
        );
        assert_eq!(f64::load_last(&shared.last).to_bits(), 2.5_f64.to_bits());
    }

    #[test]
    fn a_write_reaches_its_closure() {
        let written = std::rc::Rc::new(Cell::new(0));
        let sink = std::rc::Rc::clone(&written);
        let shared = shared(
            PublishedDataRef::builder("test/write")
                .read_int(|| 0)
                .write_int(move |value| sink.set(value)),
        );
        assert_eq!(shared.write(42_i32), Ok(()));
        assert_eq!(written.get(), 42);
        assert_eq!(shared.write(1.0_f32), Err(Fallback::NoClosure));
    }

    #[test]
    fn last_values_start_at_zero_and_round_trip_exactly() {
        let last = LastValues::default();
        assert_eq!(f32::load_last(&last).to_bits(), 0.0_f32.to_bits());
        f32::store_last(&last, -0.25);
        f64::store_last(&last, 1e300);
        assert_eq!(f32::load_last(&last).to_bits(), (-0.25_f32).to_bits());
        assert_eq!(f64::load_last(&last).to_bits(), 1e300_f64.to_bits());
    }

    #[test]
    fn the_registering_thread_is_the_owner() {
        let shared = shared(PublishedDataRef::builder("test/thread").read_int(|| 0));
        assert!(shared.on_owner_thread());
        assert!(!shared.off_thread_call.load(Ordering::Relaxed));
    }
}
