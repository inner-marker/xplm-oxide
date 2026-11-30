//! This module contains the basic trait for an author-implimented struct
//! that holds all of the state for an X-Plane Plugin.

use crate::xplmwrap_defs::XPLMPluginID;
use crate::xplmwrap_utilities::SdkVersion;
use std::cell::RefCell;
use std::ffi::c_void;
use std::fmt;
use std::mem::ManuallyDrop;
use std::thread::LocalKey;

/// A message received from another plugin or X-Plane.
///
/// This provides a safe wrapper around the inter-plugin message parameters.
/// The `data` field contains an opaque pointer that plugins can use to exchange
/// data according to their own protocols.
#[derive(Debug, Clone, Copy)]
pub struct PluginMessage {
    /// The plugin ID of the sender.
    pub from: XPLMPluginID,
    /// The message ID/type.
    pub message: u32,
    /// Optional message data. The interpretation depends on the sender and message type.
    ///
    /// For a message from `send_plugin_message`, it points to the sender's value, lent for the
    /// call: valid while `plugin_receive_message` runs, and not after. Don't keep it.
    pub data: Option<*mut c_void>,
}

impl PluginMessage {
    /// Create a new plugin message.
    pub fn new(from: XPLMPluginID, message: u32, data: *mut c_void) -> Self {
        Self {
            from,
            message,
            data: if data.is_null() { None } else { Some(data) },
        }
    }

    /// Get the raw data pointer, if present.
    #[must_use]
    pub fn as_ptr(&self) -> *mut c_void {
        self.data.unwrap_or(std::ptr::null_mut())
    }
}

/// Plugin trait.
pub trait Plugin {
    /// The oldest SDK level the plugin runs on. Default: [`SdkVersion::V400`] (X-Plane 12.04).
    ///
    /// Checked in `XPluginStart`, before [`plugin_start`](Self::plugin_start). On an older
    /// X-Plane, the plugin logs why to `Log.txt` and reports that it failed to start, so X-Plane
    /// doesn't run it. Set it to the newest level whose wrappers the plugin calls, to match the
    /// features it's built with:
    ///
    /// ```ignore
    /// impl Plugin for MyPlugin {
    ///     // Built with `features = ["xplm420"]`: refuse to start below X-Plane 12.3.0.
    ///     const MINIMUM_SDK: SdkVersion = SdkVersion::V420;
    ///     // ...
    /// }
    /// ```
    ///
    /// A plugin that calls a function the running X-Plane doesn't have fails to load before
    /// this check can run, so the check only helps a plugin whose features match what it calls.
    const MINIMUM_SDK: SdkVersion = SdkVersion::V400;

    /// Called when the plugin is loaded by X-Plane.
    ///
    /// Use this function to retrieve dataref refrences, register flight
    /// loop callbacks, and perform any other initialization tasks.
    fn plugin_start(&mut self);

    /// Called when the plugin is unloaded by X-Plane.
    ///
    /// Use this function to perform any cleanup tasks, such as unregistering
    /// flight loop callbacks or freeing any resources allocated in `plugin_start`.
    fn plugin_stop(&mut self);

    /// Called when the user enables the plugin in X-Plane's plugin manager.
    fn plugin_enable(&mut self);

    /// Called when the user disables the plugin in X-Plane's plugin manager.
    fn plugin_disable(&mut self);

    /// Called when the plugin receives a message from another plugin.
    ///
    /// Use this to handle inter-plugin communication. The message structure contains
    /// the sender's plugin ID, message type, and optional data pointer.
    fn plugin_receive_message(&mut self, msg: PluginMessage);
}

/// Why the plugin struct couldn't be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateError {
    /// No plugin is stored: before `XPluginStart` stored it, after `XPluginStop` removed it, or
    /// on a thread other than the one X-Plane calls plugins on.
    NotLoaded,
    /// The plugin is already in use further up the call stack. This is a re-entrant call: for
    /// example, plugin code inside `with_state` ran `Command::once`, and X-Plane called this
    /// plugin's command handler before `once` returned.
    Busy,
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotLoaded => f.write_str("the plugin is not loaded on this thread"),
            Self::Busy => f.write_str("the plugin is already in use (re-entrant call)"),
        }
    }
}

impl std::error::Error for StateError {}

/// Holds the plugin struct, for one thread.
///
/// `#[xplm_plugin]` keeps one in a `thread_local!`. X-Plane calls every plugin entry point and
/// callback on its main thread, one at a time, so per-thread storage is all the synchronisation
/// needed, and the plugin's fields don't have to be `Send`. On any other thread the cell is
/// simply empty.
///
/// Access goes through a `RefCell`, so a re-entrant call (one that arrives while the plugin is
/// already borrowed) gets [`StateError::Busy`] instead of deadlocking, and a panic inside
/// [`with`](Self::with) releases the borrow as it unwinds.
///
/// The plugin is held in a `ManuallyDrop`, so the cell has no destructor and the `thread_local!`
/// registers none. The plugin is only dropped when [`take`](Self::take) removes it (in
/// `XPluginStop`, while X-Plane is still running), never at thread exit, when the SDK may be gone.
pub struct PluginCell<T> {
    inner: RefCell<Option<ManuallyDrop<T>>>,
}

impl<T> PluginCell<T> {
    /// An empty cell.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            inner: RefCell::new(None),
        }
    }

    /// Store `value`, if the cell is empty and not borrowed.
    ///
    /// # Errors
    ///
    /// Returns `value` back if the cell already holds a plugin or is borrowed.
    pub fn set(&self, value: T) -> Result<(), T> {
        let Ok(mut slot) = self.inner.try_borrow_mut() else {
            return Err(value);
        };
        if slot.is_some() {
            return Err(value);
        }
        *slot = Some(ManuallyDrop::new(value));
        Ok(())
    }

    /// Remove and return the plugin, so the caller decides where it's dropped.
    ///
    /// Returns `None` if the cell is empty or borrowed.
    pub fn take(&self) -> Option<T> {
        let mut slot = self.inner.try_borrow_mut().ok()?;
        slot.take().map(ManuallyDrop::into_inner)
    }

    /// Run `f` with mutable access to the plugin.
    ///
    /// # Errors
    ///
    /// - [`StateError::NotLoaded`] if the cell is empty.
    /// - [`StateError::Busy`] if the plugin is already borrowed (a re-entrant call).
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> Result<R, StateError> {
        let mut slot = self.inner.try_borrow_mut().map_err(|_| StateError::Busy)?;
        let plugin = slot.as_mut().ok_or(StateError::NotLoaded)?;
        Ok(f(plugin))
    }
}

impl<T> Default for PluginCell<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// Access to a plugin struct stored by `#[xplm_plugin]`.
///
/// The macro implements this for the plugin struct; only [`cell`](Self::cell) is generated, the
/// rest are provided. Plugin code uses [`with_state`](Self::with_state):
///
/// ```ignore
/// let _ = MyPlugin::with_state(|plugin| plugin.menu_item_handler(item));
/// ```
pub trait PluginState: Sized + 'static {
    /// The `thread_local!` that holds this plugin. Generated by `#[xplm_plugin]`.
    fn cell() -> &'static LocalKey<PluginCell<Self>>;

    /// Run `f` with mutable access to the plugin.
    ///
    /// # Errors
    ///
    /// - [`StateError::NotLoaded`] if the plugin isn't stored on this thread (not started yet,
    ///   already stopped, or called from a thread X-Plane didn't call the plugin on).
    /// - [`StateError::Busy`] if the plugin is already in use further up the call stack. Code that
    ///   runs inside `with_state` and makes X-Plane call back synchronously (`Command::once`,
    ///   writing a dataref that has an accessor) gets this in the callback.
    fn with_state<R>(f: impl FnOnce(&mut Self) -> R) -> Result<R, StateError> {
        Self::cell()
            .try_with(|cell| cell.with(f))
            .unwrap_or(Err(StateError::NotLoaded))
    }

    /// Store the plugin. Used by `XPluginStart`.
    ///
    /// # Errors
    ///
    /// Returns `value` back if a plugin is already stored or in use.
    fn store_state(value: Self) -> Result<(), Self> {
        // `value` stays in this `Option` unless the cell accepts it, so it can be handed back if
        // `set` refuses it, or if `try_with` fails (only possible during thread teardown).
        let mut value = Some(value);
        let _ = Self::cell().try_with(|cell| {
            if let Some(v) = value.take()
                && let Err(v) = cell.set(v)
            {
                value = Some(v);
            }
        });
        value.map_or(Ok(()), Err)
    }

    /// Remove and return the plugin, so it can be dropped. Used by `XPluginStop`.
    ///
    /// Returns `None` if no plugin is stored or it's in use.
    #[must_use]
    fn take_state() -> Option<Self> {
        Self::cell().try_with(PluginCell::take).ok().flatten()
    }
}

/// Log that a callback couldn't reach the plugin. `context` names the callback.
///
/// Used by the callback helpers (`FlightLoop::create_plugin_fn` and others). Both errors point to
/// a bug in the plugin's call pattern, so they're logged every time, never skipped silently.
pub(crate) fn log_state_error(context: &str, err: StateError) {
    crate::utils::log(&format!("[xplm-oxide] {context}: {err}\n"));
}

// Entry points. `x_plugin_start!` and `#[xplm_plugin]` generate the `XPlugin*` functions, which
// call these, each inside `catch_panic`. They live here, not in the macros, so both macro styles
// share one implementation.

/// `XPluginStart`: check the X-Plane version, store the plugin, then call its `plugin_start`.
///
/// Returns whether the plugin started. If X-Plane is older than `T::MINIMUM_SDK`, logs why and
/// returns `false` without storing the plugin or calling `plugin_start`. If `plugin_start` panics, the plugin is removed and
/// dropped before returning `false`. X-Plane doesn't call `XPluginStop` for a plugin that failed to
/// start, and dropping it here unregisters anything `plugin_start` created (flight loops,
/// commands, menus) before X-Plane could call into a plugin it considers not loaded.
pub fn run_plugin_start<T: Plugin + PluginState>(instance: T) -> bool {
    if let Err(err) = crate::wrappers::xplmwrap_utilities::require_sdk_version(T::MINIMUM_SDK) {
        let (name, _, _) = crate::plugin_info();
        crate::utils::log(&format!("{name}: {err}. Not starting.\n"));
        return false;
    }
    if T::store_state(instance).is_err() {
        crate::utils::log("[xplm-oxide] XPluginStart: a plugin is already stored\n");
        return false;
    }
    let started = crate::utils::catch_panic("plugin_start", None, || {
        Some(T::with_state(Plugin::plugin_start))
    });
    match started {
        Some(Ok(())) => true,
        Some(Err(err)) => {
            log_state_error("XPluginStart", err);
            false
        }
        None => {
            // `plugin_start` panicked (already logged). Drop the half-started plugin now.
            crate::utils::catch_panic("dropping the plugin", (), || drop(T::take_state()));
            false
        }
    }
}

/// `XPluginStop`: call the plugin's `plugin_stop`, then remove and drop it, so every handle it
/// owns is destroyed while X-Plane is still running.
pub fn run_plugin_stop<T: Plugin + PluginState>() {
    if let Err(err) = T::with_state(Plugin::plugin_stop) {
        log_state_error("XPluginStop", err);
    }
    drop(T::take_state());
}

/// `XPluginEnable`: call the plugin's `plugin_enable`.
pub fn run_plugin_enable<T: Plugin + PluginState>() {
    if let Err(err) = T::with_state(Plugin::plugin_enable) {
        log_state_error("XPluginEnable", err);
    }
}

/// `XPluginDisable`: call the plugin's `plugin_disable`.
pub fn run_plugin_disable<T: Plugin + PluginState>() {
    if let Err(err) = T::with_state(Plugin::plugin_disable) {
        log_state_error("XPluginDisable", err);
    }
}

/// `XPluginReceiveMessage`: pass the message to the plugin's `plugin_receive_message`.
pub fn run_plugin_receive_message<T: Plugin + PluginState>(msg: PluginMessage) {
    if let Err(err) = T::with_state(|plugin| plugin.plugin_receive_message(msg)) {
        log_state_error("XPluginReceiveMessage", err);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{self, AssertUnwindSafe};
    use std::rc::Rc;

    #[test]
    fn empty_cell_is_not_loaded() {
        let cell = PluginCell::<u32>::new();
        assert_eq!(cell.with(|v| *v), Err(StateError::NotLoaded));
        assert_eq!(cell.take(), None);
    }

    #[test]
    fn stored_value_is_reachable_and_mutable() {
        let cell = PluginCell::new();
        assert_eq!(cell.set(1), Ok(()));
        assert_eq!(cell.with(|v| *v += 1), Ok(()));
        assert_eq!(cell.with(|v| *v), Ok(2));
    }

    #[test]
    fn set_refuses_when_already_stored() {
        let cell = PluginCell::new();
        assert_eq!(cell.set(1), Ok(()));
        assert_eq!(cell.set(2), Err(2));
        assert_eq!(cell.with(|v| *v), Ok(1));
    }

    #[test]
    fn nested_access_is_busy_and_outer_call_completes() {
        let cell = PluginCell::new();
        assert_eq!(cell.set(1), Ok(()));
        let outer = cell.with(|v| {
            // A re-entrant call while the plugin is borrowed.
            let inner = cell.with(|w| *w);
            *v += 1;
            inner
        });
        assert_eq!(outer, Ok(Err(StateError::Busy)));
        assert_eq!(cell.with(|v| *v), Ok(2));
    }

    #[test]
    fn set_and_take_are_refused_while_borrowed() {
        let cell = PluginCell::new();
        assert_eq!(cell.set(1), Ok(()));
        let result = cell.with(|_| (cell.take(), cell.set(5)));
        assert_eq!(result, Ok((None, Err(5))));
        assert_eq!(cell.with(|v| *v), Ok(1));
    }

    #[test]
    fn panic_inside_access_releases_the_borrow() {
        let cell = PluginCell::new();
        assert_eq!(cell.set(1), Ok(()));
        let caught = panic::catch_unwind(AssertUnwindSafe(|| {
            let _ = cell.with(|_| panic!("plugin code panicked"));
        }));
        assert!(caught.is_err());
        assert_eq!(cell.with(|v| *v), Ok(1));
    }

    #[test]
    fn take_removes_the_value() {
        let cell = PluginCell::new();
        assert_eq!(cell.set(String::from("plugin")), Ok(()));
        assert_eq!(cell.take(), Some(String::from("plugin")));
        assert_eq!(cell.with(|v| v.len()), Err(StateError::NotLoaded));
    }

    #[test]
    fn value_is_dropped_only_when_taken() {
        let marker = Rc::new(());
        let cell = PluginCell::new();
        assert!(cell.set(Rc::clone(&marker)).is_ok());
        assert_eq!(Rc::strong_count(&marker), 2);
        drop(cell.take());
        assert_eq!(Rc::strong_count(&marker), 1);
    }

    #[test]
    fn cell_registers_no_destructor() {
        // No drop glue means a `thread_local!` holding the cell registers no thread-exit
        // destructor, even for a plugin type that has one.
        assert!(!std::mem::needs_drop::<PluginCell<String>>());
    }

    /// A stand-in for a plugin struct, with the `cell` that `#[xplm_plugin]` would generate.
    #[derive(Debug, PartialEq)]
    struct TestPlugin {
        counter: u32,
    }

    thread_local! {
        static TEST_PLUGIN: PluginCell<TestPlugin> = const { PluginCell::new() };
    }

    impl PluginState for TestPlugin {
        fn cell() -> &'static LocalKey<PluginCell<Self>> {
            &TEST_PLUGIN
        }
    }

    #[test]
    fn plugin_state_round_trip() {
        assert_eq!(
            TestPlugin::with_state(|p| p.counter),
            Err(StateError::NotLoaded)
        );
        assert_eq!(TestPlugin::store_state(TestPlugin { counter: 0 }), Ok(()));
        assert_eq!(
            TestPlugin::store_state(TestPlugin { counter: 9 }),
            Err(TestPlugin { counter: 9 })
        );
        assert_eq!(TestPlugin::with_state(|p| p.counter += 1), Ok(()));
        assert_eq!(
            TestPlugin::with_state(|_| TestPlugin::with_state(|p| p.counter)),
            Ok(Err(StateError::Busy))
        );
        assert_eq!(TestPlugin::take_state(), Some(TestPlugin { counter: 1 }));
        assert_eq!(TestPlugin::take_state(), None);
    }

    #[test]
    fn another_thread_sees_no_plugin() {
        assert_eq!(TestPlugin::store_state(TestPlugin { counter: 0 }), Ok(()));
        let elsewhere = std::thread::spawn(|| TestPlugin::with_state(|p| p.counter)).join();
        assert_eq!(elsewhere.ok(), Some(Err(StateError::NotLoaded)));
        assert_eq!(TestPlugin::with_state(|p| p.counter), Ok(0));
    }

    /// A plugin that records which lifecycle methods ran. Its `Rc` isn't `Send`: the thread-local
    /// storage doesn't need it to be.
    struct LifecyclePlugin {
        calls: Rc<RefCell<Vec<&'static str>>>,
    }

    impl Plugin for LifecyclePlugin {
        fn plugin_start(&mut self) {
            self.calls.borrow_mut().push("start");
        }
        fn plugin_stop(&mut self) {
            self.calls.borrow_mut().push("stop");
        }
        fn plugin_enable(&mut self) {
            self.calls.borrow_mut().push("enable");
        }
        fn plugin_disable(&mut self) {
            self.calls.borrow_mut().push("disable");
        }
        fn plugin_receive_message(&mut self, _msg: PluginMessage) {
            self.calls.borrow_mut().push("message");
        }
    }

    impl Drop for LifecyclePlugin {
        fn drop(&mut self) {
            self.calls.borrow_mut().push("drop");
        }
    }

    thread_local! {
        static LIFECYCLE_PLUGIN: PluginCell<LifecyclePlugin> = const { PluginCell::new() };
    }

    impl PluginState for LifecyclePlugin {
        fn cell() -> &'static LocalKey<PluginCell<Self>> {
            &LIFECYCLE_PLUGIN
        }
    }

    #[test]
    fn entry_points_run_the_lifecycle_in_order() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let plugin = LifecyclePlugin {
            calls: Rc::clone(&calls),
        };

        assert!(run_plugin_start(plugin));
        // Stored before `plugin_start` ran, and still stored after.
        assert_eq!(LifecyclePlugin::with_state(|_| ()), Ok(()));

        run_plugin_enable::<LifecyclePlugin>();
        run_plugin_receive_message::<LifecyclePlugin>(PluginMessage::new(
            0,
            0,
            std::ptr::null_mut(),
        ));
        run_plugin_disable::<LifecyclePlugin>();
        run_plugin_stop::<LifecyclePlugin>();

        // `plugin_stop` runs, then the plugin is dropped, and nothing is left stored.
        assert_eq!(
            *calls.borrow(),
            ["start", "enable", "message", "disable", "stop", "drop"]
        );
        assert_eq!(
            LifecyclePlugin::with_state(|_| ()),
            Err(StateError::NotLoaded)
        );
    }
}
