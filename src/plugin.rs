//! This module contains the basic trait for an author-implemented struct
//! that holds all of the state for an X-Plane Plugin.

use crate::xplmwrap_defs::XPLMPluginID;
use crate::xplmwrap_utilities::SdkVersion;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::{CString, c_char, c_int, c_void};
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
    /// Use this function to retrieve dataref references, register flight
    /// loop callbacks, and perform any other initialization tasks.
    fn plugin_start(&mut self);

    /// Called when the plugin is unloaded by X-Plane.
    ///
    /// Use this function to perform any cleanup tasks, such as unregistering
    /// flight loop callbacks or freeing any resources allocated in `plugin_start`.
    fn plugin_stop(&mut self);

    /// Called when the plugin is enabled.
    ///
    /// X-Plane calls it right after [`plugin_start`](Self::plugin_start), and again each time
    /// the user re-enables the plugin in the plugin manager.
    fn plugin_enable(&mut self);

    /// Called when the plugin is disabled.
    ///
    /// X-Plane calls it when the user disables the plugin in the plugin manager, and just before
    /// [`plugin_stop`](Self::plugin_stop) if the plugin is still enabled then.
    fn plugin_disable(&mut self);

    /// Called when the plugin receives a message from another plugin, or from X-Plane.
    ///
    /// Use this to handle inter-plugin communication and X-Plane's events (e.g. an aircraft
    /// loaded). The message structure contains the sender's plugin ID, message type, and optional
    /// data pointer.
    ///
    /// **Messages that arrive while the plugin is in use** (further up the call stack) can't be
    /// delivered then:
    ///
    /// - **X-Plane's own** are delivered **just after**, when that use ends, in the order they
    ///   came, before control returns to X-Plane. For example, `set_users_aircraft` called from
    ///   your menu handler makes X-Plane send "plane loaded" during the call; this method gets it
    ///   as soon as the menu handler returns. (`XPLM_MSG_DATAREFS_ADDED` is the exception: its
    ///   data is only valid during the call, so it's dropped.)
    /// - **Other plugins'** are dropped, with a log line: their data is usually a pointer lent for
    ///   the call only, so they can't be kept.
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
/// if let Err(err) = MyPlugin::with_state(|plugin| plugin.menu_item_handler(item)) {
///     // `Busy` if the plugin is already in use further up the call stack.
///     log!("menu: could not reach the plugin: {err}\n");
/// }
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
    ///
    /// When `f` has run, any of X-Plane's messages that arrived while the plugin was in use (and
    /// so couldn't reach `plugin_receive_message` then) are delivered, before this returns. See
    /// [`Plugin::plugin_receive_message`].
    fn with_state<R>(f: impl FnOnce(&mut Self) -> R) -> Result<R, StateError> {
        let result = Self::cell()
            .try_with(|cell| cell.with(f))
            .unwrap_or(Err(StateError::NotLoaded));
        // Only an outermost call succeeds (a nested one is `Busy`), so the plugin is free now.
        if result.is_ok() {
            deliver_waiting_messages();
        }
        result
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

// Entry points. `#[xplm_plugin(...)]` generates the `XPlugin*` functions, which call these, each
// inside `catch_panic`. They live here, not in the macro, so the logic is ordinary, linted Rust.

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
    // Nothing is delivered to a stopping plugin: forget what's waiting, and call `plugin_stop`
    // through the cell directly, so `with_state` doesn't deliver what `plugin_stop` causes.
    waiting_messages::clear();
    let stopped = T::cell()
        .try_with(|cell| cell.with(Plugin::plugin_stop))
        .unwrap_or(Err(StateError::NotLoaded));
    if let Err(err) = stopped {
        log_state_error("XPluginStop", err);
    }
    waiting_messages::clear();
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
///
/// If the plugin is in use further up the call stack, one of X-Plane's own messages is kept and
/// delivered when that use ends (see `waiting_messages` in this module); any other message is dropped, with a
/// log line saying why.
pub fn run_plugin_receive_message<T: Plugin + PluginState>(msg: PluginMessage) {
    match T::with_state(|plugin| plugin.plugin_receive_message(msg)) {
        Ok(()) => {}
        Err(StateError::Busy) if waiting_messages::can_wait(&msg) => {
            waiting_messages::push(msg, deliver_waiting::<T>);
        }
        Err(StateError::Busy) => crate::utils::log(&format!(
            "[xplm-oxide] XPluginReceiveMessage: message {:#x} from plugin {} dropped: the plugin \
             is in use, and a message from another plugin can't be kept for later (its data is \
             only lent for the call)\n",
            msg.message, msg.from
        )),
        Err(err) => log_state_error("XPluginReceiveMessage", err),
    }
}

/// Deliver the messages that arrived while a plugin was in use (`run_plugin_receive_message`
/// registers this, for its plugin type, when it keeps one).
fn deliver_waiting_messages() {
    if let Some(deliver) = waiting_messages::deliverer() {
        deliver();
    }
}

/// Deliver waiting messages to plugin `T`, oldest first, until none are left or
/// [`waiting_messages::MAX_IN_A_ROW`] have been delivered (the rest wait for the next
/// `with_state`), so messages that cause more messages can't loop forever.
///
/// Each goes through the cell directly, not `with_state`, so this loop is the only one
/// delivering. A message that arrives meanwhile (the handler made X-Plane send another) finds the
/// plugin in use and joins the queue, and this loop delivers it too.
fn deliver_waiting<T: Plugin + PluginState>() {
    for _ in 0..waiting_messages::MAX_IN_A_ROW {
        let Some(msg) = waiting_messages::pop() else {
            return;
        };
        let delivered = T::cell()
            .try_with(|cell| {
                cell.with(|plugin| {
                    crate::utils::catch_panic("plugin_receive_message", (), || {
                        plugin.plugin_receive_message(msg);
                    });
                })
            })
            .unwrap_or(Err(StateError::NotLoaded));
        match delivered {
            Ok(()) => {}
            // In use after all: put it back for the next `with_state`.
            Err(StateError::Busy) => {
                waiting_messages::push_front(msg);
                return;
            }
            // Gone (stopped): nothing more to deliver to.
            Err(StateError::NotLoaded) => {
                waiting_messages::clear();
                return;
            }
        }
    }
}

/// X-Plane's messages that arrived while the plugin was in use, waiting to be delivered.
///
/// X-Plane sends some messages *during* calls a plugin makes: `set_users_aircraft` from a menu
/// handler makes it send "plane unloaded", "plane loaded" and more before the call returns. The
/// plugin struct is in use then, so the message can't reach `plugin_receive_message`. X-Plane's
/// own messages carry a plain number (a plane index, a bank ID) or nothing, so they can be kept
/// and delivered once the plugin is free: [`PluginState::with_state`] does that when its closure
/// has run. Other plugins' messages usually lend a pointer to their data for the call only, so
/// they can't be kept.
///
/// Per thread, like the plugin itself (X-Plane calls plugins on its main thread only).
pub(crate) mod waiting_messages {
    use super::{Cell, PluginMessage, RefCell, VecDeque};
    use crate::wrappers::xplmwrap_defs::XPLM_PLUGIN_XPLANE;

    /// Plugin-defined messages start here; X-Plane's own are below (`XPLMPlugin.h`).
    const PLUGIN_MESSAGES_START: u32 = 0x0100_0000;

    /// The most waiting messages delivered in one go.
    pub(super) const MAX_IN_A_ROW: usize = 64;

    thread_local! {
        static QUEUE: RefCell<VecDeque<PluginMessage>> = const { RefCell::new(VecDeque::new()) };
        /// Delivers the queue to the plugin; set when a message is queued.
        static DELIVER: Cell<Option<fn()>> = const { Cell::new(None) };
    }

    /// Whether `msg` can wait to be delivered: one of X-Plane's own messages, whose parameter is
    /// a plain number (or unused), so it means the same later. `XPLM_MSG_DATAREFS_ADDED` is the
    /// exception: its parameter points at X-Plane's count, valid during the call only.
    #[must_use]
    pub(crate) fn can_wait(msg: &PluginMessage) -> bool {
        msg.from == XPLM_PLUGIN_XPLANE
            && msg.message < PLUGIN_MESSAGES_START
            && msg.message != xplm_oxide_sys::xplm_plugin::XPLM_MSG_DATAREFS_ADDED
    }

    /// Queue `msg`, to be delivered by `deliver` when the plugin is free.
    pub(super) fn push(msg: PluginMessage, deliver: fn()) {
        DELIVER.with(|slot| slot.set(Some(deliver)));
        QUEUE.with(|queue| queue.borrow_mut().push_back(msg));
    }

    /// Put `msg` back at the front (it couldn't be delivered yet).
    pub(super) fn push_front(msg: PluginMessage) {
        QUEUE.with(|queue| queue.borrow_mut().push_front(msg));
    }

    /// The oldest waiting message.
    pub(super) fn pop() -> Option<PluginMessage> {
        QUEUE.with(|queue| queue.borrow_mut().pop_front())
    }

    /// The function that delivers the queue, if anything is waiting.
    pub(super) fn deliverer() -> Option<fn()> {
        let waiting = QUEUE.with(|queue| !queue.borrow().is_empty());
        if waiting {
            DELIVER.with(Cell::get)
        } else {
            None
        }
    }

    /// Forget every waiting message.
    pub(super) fn clear() {
        QUEUE.with(|queue| queue.borrow_mut().clear());
    }

    /// How many messages are waiting.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn len() -> usize {
        QUEUE.with(|queue| queue.borrow().len())
    }
}

/// A plugin's name, signature and description, as given to `#[xplm_plugin(...)]`, which reports
/// them to X-Plane when it loads the plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginMetadata {
    /// The name shown in **Plugin Admin**.
    pub name: &'static str,
    /// The plugin's unique identifier, reverse-DNS style (e.g. `com.example.my_plugin`). Other
    /// plugins find this one by it (`XPLMFindPluginBySignature`).
    pub signature: &'static str,
    /// A one-line description, shown in **Plugin Admin**.
    pub description: &'static str,
}

/// The size of each buffer X-Plane passes to `XPluginStart`, including the terminating NUL.
const XPLUGIN_START_BUFFER: usize = 256;

impl PluginMetadata {
    /// The three strings as C strings, or why one can't be given to X-Plane: it contains a NUL
    /// byte, or doesn't fit X-Plane's 256-byte buffer with its NUL. (`#[xplm_plugin]` checks
    /// both at compile time; this is the run-time guard.)
    fn to_c_strings(self) -> Result<[CString; 3], String> {
        let fields = [
            ("name", self.name),
            ("signature", self.signature),
            ("description", self.description),
        ];
        let mut out = Vec::with_capacity(fields.len());
        for (field, text) in fields {
            if text.len() >= XPLUGIN_START_BUFFER {
                return Err(format!(
                    "the plugin {field} is {} bytes; X-Plane takes at most {}",
                    text.len(),
                    XPLUGIN_START_BUFFER.saturating_sub(1)
                ));
            }
            let c_text = CString::new(text)
                .map_err(|_| format!("the plugin {field} contains a NUL byte"))?;
            out.push(c_text);
        }
        <[CString; 3]>::try_from(out).map_err(|_| "three strings expected".to_owned())
    }
}

/// The body of the `XPluginStart` entry point that `#[xplm_plugin(...)]` generates. Not for
/// direct use.
///
/// Inside `catch_panic`: reports `metadata` to X-Plane, keeps it for [`plugin_info`](crate::plugin_info),
/// starts the plugin's file logger, turns on native paths (see the README), then builds the
/// plugin with `make_plugin` and starts it ([`run_plugin_start`]). Returns 1 if the plugin
/// started, 0 if not, as X-Plane expects.
///
/// # Safety
///
/// The three pointers must each point to a writable buffer of at least 256 `c_char`s, as X-Plane
/// passes to `XPluginStart`.
#[doc(hidden)]
pub unsafe fn run_xplugin_start<T: Plugin + PluginState>(
    out_name: *mut c_char,
    out_signature: *mut c_char,
    out_description: *mut c_char,
    metadata: PluginMetadata,
    make_plugin: impl FnOnce() -> T,
) -> c_int {
    // A panic (e.g. in `plugin_start`) must never unwind into X-Plane: it's caught and logged,
    // and the plugin reports that it failed to start.
    let started = crate::utils::catch_panic("XPluginStart", false, || {
        let [name, signature, description] = match metadata.to_c_strings() {
            Ok(strings) => strings,
            Err(err) => {
                crate::utils::xplane_log(&format!("[xplm-oxide] XPluginStart: {err}\n"));
                return false;
            }
        };
        // SAFETY: the caller guarantees 256-byte buffers, and `to_c_strings` checked each string
        // fits with its NUL. X-Plane copies them before the plugin can change anything.
        unsafe {
            crate::utils::write_c_buffer(out_name, &name);
            crate::utils::write_c_buffer(out_signature, &signature);
            crate::utils::write_c_buffer(out_description, &description);
        }
        let _ =
            crate::PLUGIN_METADATA.set((metadata.name, metadata.signature, metadata.description));

        if let Err(err) = crate::utils::init_default_plugin_logger(metadata.signature) {
            crate::utils::xplane_log(&format!(
                "failed to initialize plugin file logger for {}: {err}\n",
                metadata.name
            ));
        }

        // Report paths in native form (POSIX on macOS) rather than old `Disk:Folder:` paths,
        // which Rust's file APIs can't open. X-Plane expects features to be set in
        // `XPluginStart`; a plugin that wants the old form can turn it off in `plugin_start`.
        if let Err(err) =
            crate::wrappers::xplmwrap_plugin::XPLMFeature::UseNativePaths.set_enabled(true)
        {
            crate::utils::xplane_log(&format!(
                "{}: could not enable native paths: {err}\n",
                metadata.name
            ));
        }

        run_plugin_start(make_plugin())
    });
    c_int::from(started)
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

    fn metadata(name: &'static str, signature: &'static str) -> PluginMetadata {
        PluginMetadata {
            name,
            signature,
            description: "A test plugin",
        }
    }

    #[test]
    fn metadata_becomes_c_strings() {
        let strings = metadata("Test", "com.example.test").to_c_strings();
        let texts: Option<Vec<String>> = strings.ok().map(|strings| {
            strings
                .iter()
                .map(|text| text.to_string_lossy().into_owned())
                .collect()
        });
        assert_eq!(
            texts,
            Some(vec![
                "Test".to_owned(),
                "com.example.test".to_owned(),
                "A test plugin".to_owned()
            ])
        );
    }

    #[test]
    fn metadata_with_nul_is_refused() {
        let err = metadata("Te\0st", "com.example.test").to_c_strings().err();
        assert_eq!(err.as_deref(), Some("the plugin name contains a NUL byte"));
    }

    #[test]
    fn metadata_must_fit_xplanes_buffers() {
        // 255 bytes fit with the NUL; 256 don't.
        static LONGEST: &str = concat!(
            "0123456789012345678901234567890123456789012345678901234567890123456789",
            "0123456789012345678901234567890123456789012345678901234567890123456789",
            "0123456789012345678901234567890123456789012345678901234567890123456789",
            "012345678901234567890123456789012345678901234"
        );
        static TOO_LONG: &str = concat!(
            "0123456789012345678901234567890123456789012345678901234567890123456789",
            "0123456789012345678901234567890123456789012345678901234567890123456789",
            "0123456789012345678901234567890123456789012345678901234567890123456789",
            "0123456789012345678901234567890123456789012345"
        );
        assert_eq!(LONGEST.len(), 255);
        assert_eq!(TOO_LONG.len(), 256);
        assert!(metadata(LONGEST, "com.example.test").to_c_strings().is_ok());
        assert_eq!(
            metadata("Test", TOO_LONG).to_c_strings().err().as_deref(),
            Some("the plugin signature is 256 bytes; X-Plane takes at most 255")
        );
    }

    // Messages that arrive while the plugin is busy. These tests make no X-Plane calls: the
    // queue's paths don't log (only a dropped message does, and that's tested through
    // `can_wait`).

    /// Records each message number it receives; `reply` makes it "send" another X-Plane message
    /// from inside its handler, as X-Plane would during a call the handler makes: once, or every
    /// time with `keep_replying`.
    struct MessagePlugin {
        received: Rc<RefCell<Vec<u32>>>,
        reply: Option<u32>,
        keep_replying: bool,
    }

    impl Plugin for MessagePlugin {
        fn plugin_start(&mut self) {}
        fn plugin_stop(&mut self) {
            // As if stopping made X-Plane send something: it mustn't be delivered.
            run_plugin_receive_message::<Self>(from_xplane(PLANE_UNLOADED));
        }
        fn plugin_enable(&mut self) {}
        fn plugin_disable(&mut self) {}
        fn plugin_receive_message(&mut self, msg: PluginMessage) {
            self.received.borrow_mut().push(msg.message);
            let reply = if self.keep_replying {
                self.reply
            } else {
                self.reply.take()
            };
            if let Some(reply) = reply {
                run_plugin_receive_message::<Self>(from_xplane(reply));
            }
        }
    }

    thread_local! {
        static MESSAGE_PLUGIN: PluginCell<MessagePlugin> = const { PluginCell::new() };
    }

    impl PluginState for MessagePlugin {
        fn cell() -> &'static LocalKey<PluginCell<Self>> {
            &MESSAGE_PLUGIN
        }
    }

    const PLANE_LOADED: u32 = xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_LOADED;
    const PLANE_UNLOADED: u32 = xplm_oxide_sys::xplm_plugin::XPLM_MSG_PLANE_UNLOADED;
    const LIVERY_LOADED: u32 = xplm_oxide_sys::xplm_plugin::XPLM_MSG_LIVERY_LOADED;

    fn from_xplane(message: u32) -> PluginMessage {
        PluginMessage::new(
            crate::wrappers::xplmwrap_defs::XPLM_PLUGIN_XPLANE,
            message,
            std::ptr::null_mut(),
        )
    }

    /// Store a `MessagePlugin`; returns what it receives.
    fn store_message_plugin(reply: Option<u32>, keep_replying: bool) -> Rc<RefCell<Vec<u32>>> {
        let received = Rc::new(RefCell::new(Vec::new()));
        let plugin = MessagePlugin {
            received: Rc::clone(&received),
            reply,
            keep_replying,
        };
        assert!(MessagePlugin::store_state(plugin).is_ok());
        received
    }

    #[test]
    fn xplane_messages_while_busy_arrive_when_the_plugin_is_free() {
        let received = store_message_plugin(None, false);
        let during = MessagePlugin::with_state(|_| {
            // X-Plane sends these during a call the plugin makes (e.g. reloading an aircraft).
            run_plugin_receive_message::<MessagePlugin>(from_xplane(PLANE_UNLOADED));
            run_plugin_receive_message::<MessagePlugin>(from_xplane(PLANE_LOADED));
            received.borrow().len()
        });
        assert_eq!(during, Ok(0));
        assert_eq!(*received.borrow(), vec![PLANE_UNLOADED, PLANE_LOADED]);
        assert_eq!(waiting_messages::len(), 0);
        drop(MessagePlugin::take_state());
    }

    #[test]
    fn a_message_delivered_later_can_cause_another() {
        // Delivered later, the plane message's handler makes X-Plane send a livery message,
        // which is delivered in the same go.
        let received = store_message_plugin(Some(LIVERY_LOADED), false);
        let _ = MessagePlugin::with_state(|_| {
            run_plugin_receive_message::<MessagePlugin>(from_xplane(PLANE_LOADED));
        });
        assert_eq!(*received.borrow(), vec![PLANE_LOADED, LIVERY_LOADED]);
        assert_eq!(waiting_messages::len(), 0);
        drop(MessagePlugin::take_state());
    }

    #[test]
    fn a_message_loop_stops_at_the_limit() {
        // Every message causes another: the loop stops after `MAX_IN_A_ROW`, one left waiting.
        let received = store_message_plugin(Some(PLANE_LOADED), true);
        let _ = MessagePlugin::with_state(|_| {
            run_plugin_receive_message::<MessagePlugin>(from_xplane(PLANE_LOADED));
        });
        assert_eq!(received.borrow().len(), waiting_messages::MAX_IN_A_ROW);
        assert_eq!(waiting_messages::len(), 1);
        waiting_messages::clear();
        drop(MessagePlugin::take_state());
    }

    #[test]
    fn stopping_forgets_waiting_messages() {
        let received = store_message_plugin(None, false);
        waiting_messages::push(from_xplane(PLANE_LOADED), deliver_waiting::<MessagePlugin>);
        run_plugin_stop::<MessagePlugin>();
        // Neither the waiting message nor the one `plugin_stop` caused was delivered.
        assert!(received.borrow().is_empty());
        assert_eq!(waiting_messages::len(), 0);
    }

    #[test]
    fn only_xplanes_own_messages_can_wait() {
        assert!(waiting_messages::can_wait(&from_xplane(PLANE_LOADED)));
        // Another plugin's message (sender 7): its data may be a lent pointer.
        assert!(!waiting_messages::can_wait(&PluginMessage::new(
            7,
            PLANE_LOADED,
            std::ptr::null_mut()
        )));
        // A plugin-defined number, even from X-Plane's ID.
        assert!(!waiting_messages::can_wait(&from_xplane(0x0100_0000)));
        // Its parameter points at X-Plane's count, valid during the call only.
        assert!(!waiting_messages::can_wait(&from_xplane(
            xplm_oxide_sys::xplm_plugin::XPLM_MSG_DATAREFS_ADDED
        )));
    }
}
