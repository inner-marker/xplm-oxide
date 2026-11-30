//! Wrapper for the `XPLMCamera` C header: taking control of the camera.
//!
//! A [`CameraControlHandle`] controls the camera while it exists: X-Plane calls its callback once
//! per frame, and the callback says where the camera goes. Dropping the handle gives the camera
//! back to X-Plane. Keep the handle in the plugin struct, and reach the plugin from the callback
//! with [`CameraControlHandle::create_plugin_fn`].
//!
//! # Example
//!
//! ```no_run
//! use xplm_oxide::prelude::*;
//!
//! // Put the camera 100 m above the local origin, looking north, until the user picks a view.
//! let handle = CameraControlHandle::create(
//!     CameraControlDuration::UntilViewChanges,
//!     |position, is_losing_control| {
//!         if is_losing_control {
//!             return false; // X-Plane is taking the camera back
//!         }
//!         *position = CameraPosition { y: 100.0, ..CameraPosition::default() };
//!         true // keep control
//!     },
//! );
//! // ... later: give the camera back.
//! drop(handle);
//! ```

use core::ffi::{c_int, c_void};
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

use xplm_oxide_sys::xplm_camera::{self as xplmcam, XPLMCameraPosition_t};

/// The closure a [`CameraControlHandle`] runs each frame.
type CameraCallback = Box<dyn FnMut(&mut CameraPosition, bool) -> bool>;

/// How long a plugin wants control of the camera (`XPLMCameraControlDuration`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CameraControlDuration {
    /// Until the user picks another view; X-Plane then takes the camera back.
    UntilViewChanges,
    /// Until the plugin gives it up (its callback returns `false`, or the handle is dropped).
    Forever,
}

impl CameraControlDuration {
    /// The raw XPLM value.
    fn as_raw(self) -> xplmcam::XPLMCameraControlDuration {
        match self {
            Self::UntilViewChanges => xplmcam::xplm_ControlCameraUntilViewChanges.cast_signed(),
            Self::Forever => xplmcam::xplm_ControlCameraForever.cast_signed(),
        }
    }

    /// The variant for a raw XPLM value, or `None` if it isn't one.
    fn from_raw(raw: xplmcam::XPLMCameraControlDuration) -> Option<Self> {
        [Self::UntilViewChanges, Self::Forever]
            .into_iter()
            .find(|duration| duration.as_raw() == raw)
    }
}

/// A camera position and zoom (`XPLMCameraPosition_t`).
///
/// `x`, `y` and `z` are local OpenGL coordinates in metres, not latitude, longitude and
/// elevation; convert with `world_to_local_coordinates`. +X is east, +Y up and +Z south.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraPosition {
    /// Local X (east), in metres.
    pub x: f32,
    /// Local Y (up), in metres.
    pub y: f32,
    /// Local Z (south), in metres.
    pub z: f32,
    /// Pitch in degrees; positive is up.
    pub pitch: f32,
    /// Heading in degrees true; 0 is north, increasing clockwise.
    pub heading: f32,
    /// Roll in degrees; positive is right wing down.
    pub roll: f32,
    /// Zoom: 1.0 is normal, above 1.0 zooms in, below 1.0 zooms out.
    pub zoom: f32,
}

impl Default for CameraPosition {
    /// At the local origin, level, looking north, with normal zoom.
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            pitch: 0.0,
            heading: 0.0,
            roll: 0.0,
            zoom: 1.0,
        }
    }
}

impl CameraPosition {
    fn as_raw(&self) -> XPLMCameraPosition_t {
        XPLMCameraPosition_t {
            x: self.x,
            y: self.y,
            z: self.z,
            pitch: self.pitch,
            heading: self.heading,
            roll: self.roll,
            zoom: self.zoom,
        }
    }

    fn from_raw(raw: XPLMCameraPosition_t) -> Self {
        Self {
            x: raw.x,
            y: raw.y,
            z: raw.z,
            pitch: raw.pitch,
            heading: raw.heading,
            roll: raw.roll,
            zoom: raw.zoom,
        }
    }
}

// ==================================
// Which handle controls the camera
// ==================================

thread_local! {
    // X-Plane runs camera callbacks on its main thread only, so per-thread state is enough.
    // `Cell<u64>` has no destructor, so these register no thread-exit hook.

    /// The id of the newest handle, which is the one X-Plane is calling; 0 when none is.
    static NEWEST_HANDLE: Cell<u64> = const { Cell::new(0) };
    /// The id the next handle gets. Starts at 1, as 0 means "none".
    static NEXT_HANDLE_ID: Cell<u64> = const { Cell::new(1) };
}

/// A new handle id, recorded as the newest: `XPLMControlCamera` replaces any earlier callback.
fn register_newest_handle() -> u64 {
    let id = NEXT_HANDLE_ID.get();
    // A u64 never wraps in practice; wrapping keeps the arithmetic lints happy.
    NEXT_HANDLE_ID.set(id.wrapping_add(1));
    NEWEST_HANDLE.set(id);
    id
}

/// Whether `id` is the newest handle; if so, forget it, as the camera is being released.
fn take_newest_handle(id: u64) -> bool {
    let newest = NEWEST_HANDLE.get() == id;
    if newest {
        NEWEST_HANDLE.set(0);
    }
    newest
}

// ==================================
// The handle
// ==================================

/// What X-Plane's refcon points to: the plugin's callback, and whether it still has the camera.
struct CameraState {
    callback: CameraCallback,
    /// False once the callback gave the camera up, X-Plane took it away, or the callback panicked.
    in_control: bool,
}

impl CameraState {
    /// Run the callback for one frame. `position` is `None` when X-Plane is taking control away.
    /// Returns whether to keep control.
    fn run(&mut self, position: Option<&mut CameraPosition>) -> bool {
        let callback = &mut self.callback;
        let keep = if let Some(position) = position {
            // A panic is caught and logged, and gives the camera up.
            crate::utils::catch_panic("camera control", false, || callback(position, false))
        } else {
            // X-Plane passes no position here; the callback gets a default one to ignore.
            let mut ignored = CameraPosition::default();
            let _ =
                crate::utils::catch_panic("camera control", false, || callback(&mut ignored, true));
            false
        };
        if !keep {
            self.in_control = false;
        }
        keep
    }
}

/// Controls the camera while it exists (`XPLMControlCamera`). Dropping it gives the camera back
/// to X-Plane (`XPLMDontControlCamera`).
///
/// Each frame, X-Plane calls the callback with the camera position to fill in, and whether it's
/// taking control away:
///
/// - Set **every field** of the position and return `true` to keep control. The position passed
///   in may hold anything (the SDK leaves it undefined).
/// - Return `false` to give the camera back. The callback isn't called again.
/// - When X-Plane takes the camera away (e.g. the user picks a view, with
///   [`CameraControlDuration::UntilViewChanges`]), the callback is called once with
///   `is_losing_control` set; the position is a default one, and the return value is ignored.
///
/// Only one camera controller runs at a time. Creating a second handle replaces the first: X-Plane
/// stops calling the first one's callback, and dropping it then does nothing to the camera.
///
/// Create, use and drop it on the main thread. It isn't `Send`, so the compiler stops it reaching
/// another thread. Don't drop it from inside its own callback: the camera is released, but the
/// callback is leaked rather than freed while it's running.
#[derive(Debug)]
pub struct CameraControlHandle {
    /// The refcon given to X-Plane. Owned by this handle; freed in `Drop`.
    state: NonNull<RefCell<CameraState>>,
    /// This handle's id (see `NEWEST_HANDLE`).
    id: u64,
}

impl CameraControlHandle {
    /// Take control of the camera, calling `callback` every frame (see [`CameraControlHandle`]).
    pub fn create(
        duration: CameraControlDuration,
        callback: impl FnMut(&mut CameraPosition, bool) -> bool + 'static,
    ) -> Self {
        let state = Box::new(RefCell::new(CameraState {
            callback: Box::new(callback),
            in_control: true,
        }));
        let state = NonNull::from(Box::leak(state));
        let id = register_newest_handle();
        // SAFETY: `camera_trampoline` matches `XPLMCameraControl_f`. The refcon points to the
        // state, which this handle owns until `Drop`; `Drop` stops X-Plane calling it first (or a
        // newer handle already replaced it), so X-Plane never sees a freed pointer.
        unsafe {
            xplmcam::XPLMControlCamera(
                duration.as_raw(),
                Some(camera_trampoline),
                state.as_ptr().cast::<c_void>(),
            );
        }
        Self { state, id }
    }

    /// Take control of the camera with a function that gets the plugin struct.
    ///
    /// `T` is the plugin struct (marked `#[xplm_plugin]`), e.g. `create_plugin_fn::<MyPlugin>(…)`.
    /// If no plugin is loaded, camera control is released. If the plugin is already in use
    /// further up the call stack (a re-entrant call), that's logged and control is kept, with the
    /// camera unchanged this frame.
    pub fn create_plugin_fn<T: crate::plugin::PluginState>(
        duration: CameraControlDuration,
        handler: fn(&mut T, &mut CameraPosition, bool) -> bool,
    ) -> Self {
        Self::create(
            duration,
            move |position, is_losing_control| match T::with_state(|plugin| {
                handler(plugin, position, is_losing_control)
            }) {
                Ok(keep) => keep,
                Err(crate::plugin::StateError::NotLoaded) => false,
                Err(err @ crate::plugin::StateError::Busy) => {
                    crate::plugin::log_state_error("camera control", err);
                    true
                }
            },
        )
    }

    /// Whether this handle still controls the camera: it's the newest handle, and its callback
    /// hasn't given the camera up or been told X-Plane took it.
    #[must_use]
    pub fn is_in_control(&self) -> bool {
        // SAFETY: the state lives as long as `self`.
        let shared = unsafe { self.state.as_ref() };
        // Borrowed means its own callback is running right now, so it has the camera.
        let in_control = shared.try_borrow().map_or(true, |state| state.in_control);
        in_control && NEWEST_HANDLE.get() == self.id
    }
}

impl Drop for CameraControlHandle {
    fn drop(&mut self) {
        // SAFETY: the state lives until the end of this function.
        let shared = unsafe { self.state.as_ref() };
        let inside_own_callback = shared.try_borrow_mut().is_err();
        let in_control = inside_own_callback || shared.borrow().in_control;

        // Release only a camera this handle still has. A newer handle replaced this one's
        // callback, and releasing then would stop the newer one.
        if take_newest_handle(self.id) && in_control {
            // SAFETY: plain call; X-Plane stops calling this handle's callback from now on.
            unsafe { xplmcam::XPLMDontControlCamera() };
        }

        // SAFETY: the state came from `Box::leak` in `create` and is freed only here, and X-Plane
        // no longer calls this handle's callback (released above, replaced by a newer handle, or
        // given up). If the callback is running, the helper leaks it instead.
        let _ = unsafe { crate::utils::free_callback_state(self.state, "CameraControlHandle") };
    }
}

/// The `XPLMCameraControl_f` X-Plane calls; runs the handle's callback.
unsafe extern "C" fn camera_trampoline(
    out_position: *mut XPLMCameraPosition_t,
    is_losing_control: c_int,
    refcon: *mut c_void,
) -> c_int {
    // A panic must never unwind into X-Plane; this gives the camera up if one gets this far.
    crate::utils::catch_panic("camera control", 0, || {
        // SAFETY: the refcon is the `RefCell<CameraState>` from `create`, alive until the handle's
        // `Drop`, which stops X-Plane calling this first.
        let Some(shared) = (unsafe { refcon.cast::<RefCell<CameraState>>().as_ref() }) else {
            return 0;
        };
        let Ok(mut state) = shared.try_borrow_mut() else {
            // X-Plane doesn't call this while it's already running, so this shouldn't happen.
            crate::utils::log(
                "[xplm-oxide] camera callback called re-entrantly; giving the camera up\n",
            );
            return 0;
        };
        // SAFETY: X-Plane passes either null or a position struct that's valid for this call.
        let raw_position = unsafe { out_position.as_mut() };
        let keep = match raw_position {
            Some(raw) if is_losing_control == 0 => {
                let mut position = CameraPosition::from_raw(*raw);
                let keep = state.run(Some(&mut position));
                *raw = position.as_raw();
                keep
            }
            // Losing control: the SDK passes a null position.
            _ => state.run(None),
        };
        c_int::from(keep)
    })
}

// ==================================
// Other camera functions
// ==================================

/// Give the camera back to X-Plane (`XPLMDontControlCamera`), without dropping the handle.
///
/// Does nothing if no plugin controls the camera. The SDK warns against calling this unless you
/// have the camera; dropping your [`CameraControlHandle`] is usually better, as it only releases
/// a camera it still has.
pub fn dont_control_camera() {
    if is_camera_being_controlled().is_none() {
        return;
    }
    // No handle of this plugin is in control any more, so their `Drop`s mustn't release again.
    NEWEST_HANDLE.set(0);
    // SAFETY: plain call.
    unsafe { xplmcam::XPLMDontControlCamera() };
}

/// Whether any plugin controls the camera (`XPLMIsCameraBeingControlled`), and for how long.
///
/// `None` if none does. The SDK can't say *which* plugin; use
/// [`CameraControlHandle::is_in_control`] for your own handle.
#[must_use]
pub fn is_camera_being_controlled() -> Option<CameraControlDuration> {
    let mut duration: xplmcam::XPLMCameraControlDuration = 0;
    // SAFETY: `duration` is a valid place for X-Plane to write the duration.
    let controlled = unsafe { xplmcam::XPLMIsCameraBeingControlled(&raw mut duration) };
    if controlled == 0 {
        None
    } else {
        CameraControlDuration::from_raw(duration)
    }
}

/// The camera's current position (`XPLMReadCameraPosition`).
#[must_use]
pub fn read_camera_position() -> CameraPosition {
    let mut raw = CameraPosition::default().as_raw();
    // SAFETY: `raw` is a valid position struct for X-Plane to fill in.
    unsafe { xplmcam::XPLMReadCameraPosition(&raw mut raw) };
    CameraPosition::from_raw(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    /// A boxed state like `create` makes, with a callback that records its calls and returns
    /// `keep`. No X-Plane calls involved.
    fn test_state(keep: bool) -> (Box<RefCell<CameraState>>, Rc<Cell<u32>>) {
        let calls = Rc::new(Cell::new(0_u32));
        let counter = Rc::clone(&calls);
        let state = RefCell::new(CameraState {
            callback: Box::new(move |position: &mut CameraPosition, _losing| {
                counter.set(counter.get().saturating_add(1));
                position.y = 123.0;
                keep
            }),
            in_control: true,
        });
        (Box::new(state), calls)
    }

    fn call_trampoline(
        state: &RefCell<CameraState>,
        position: Option<&mut XPLMCameraPosition_t>,
        losing: bool,
    ) -> c_int {
        let out = position.map_or(core::ptr::null_mut(), core::ptr::from_mut);
        let refcon = core::ptr::from_ref(state).cast_mut().cast::<c_void>();
        // SAFETY: `state` and `out` are valid for the call, as X-Plane's would be.
        unsafe { camera_trampoline(out, c_int::from(losing), refcon) }
    }

    #[test]
    fn trampoline_runs_the_callback_and_writes_the_position() {
        let (state, calls) = test_state(true);
        let mut raw = CameraPosition::default().as_raw();
        assert_eq!(call_trampoline(&state, Some(&mut raw), false), 1);
        assert_eq!(calls.get(), 1);
        // Exact: the callback wrote 123.0 and nothing rounds it, so compare the bits.
        assert_eq!(raw.y.to_bits(), 123.0_f32.to_bits());
        assert!(state.borrow().in_control);
    }

    #[test]
    fn returning_false_gives_the_camera_up() {
        let (state, _) = test_state(false);
        let mut raw = CameraPosition::default().as_raw();
        assert_eq!(call_trampoline(&state, Some(&mut raw), false), 0);
        assert!(!state.borrow().in_control);
    }

    #[test]
    fn losing_control_tells_the_callback_and_clears_in_control() {
        let (state, calls) = test_state(true);
        // The SDK passes a null position when X-Plane takes the camera away.
        assert_eq!(call_trampoline(&state, None, true), 0);
        assert_eq!(calls.get(), 1);
        assert!(!state.borrow().in_control);
    }

    // A panicking callback is tested in-sim (`camera::panicking_camera_callback_is_caught`):
    // `catch_panic` logs through `XPLMDebugString`, which can't run outside X-Plane.

    #[test]
    fn null_refcon_gives_the_camera_up() {
        let mut raw = CameraPosition::default().as_raw();
        // SAFETY: a null refcon is handled before anything is dereferenced.
        let keep = unsafe { camera_trampoline(&raw mut raw, 0, core::ptr::null_mut()) };
        assert_eq!(keep, 0);
    }

    #[test]
    fn only_the_newest_handle_releases_the_camera() {
        let first = register_newest_handle();
        let second = register_newest_handle();
        assert!(
            !take_newest_handle(first),
            "a replaced handle must not release"
        );
        assert!(take_newest_handle(second));
        assert!(!take_newest_handle(second), "released once only");
    }

    #[test]
    fn durations_round_trip() {
        for duration in [
            CameraControlDuration::UntilViewChanges,
            CameraControlDuration::Forever,
        ] {
            assert_eq!(
                CameraControlDuration::from_raw(duration.as_raw()),
                Some(duration)
            );
        }
        assert_eq!(CameraControlDuration::from_raw(99), None);
    }
}
