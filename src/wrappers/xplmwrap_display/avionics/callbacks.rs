//! The closures X-Plane calls for cockpit devices: the public builders ([`BuiltInCallbacks`],
//! [`DeviceCallbacks`]), the state given to X-Plane as the refcon, and the `extern "C"`
//! trampolines that run the closures.
//!
//! Everything here requires XPLM 4.4 (the module is behind `xplm440`), the first SDK that draws
//! avionics with Panel Graphics.

use core::ffi::{c_char, c_int, c_void};
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

use xplm_oxide_sys::xplm_defs::{XPLMCursorStatus, XPLMKeyFlags, XPLMMouseStatus};
use xplm_oxide_sys::xplm_display::{self, XPLMDeviceID};
use xplm_oxide_sys::xplm_panel_graphics as xplmpg;

use super::super::{KeyEvent, MouseWheel, TouchEvent, key_event, touch_event};
use super::{AvionicsRef, bus_volts_from_raw, clamp_ratio};
use crate::utils::{catch_panic, free_unless_in_use};
use crate::wrappers::xplmwrap_defs::{CursorStatus, MouseStatus};

/// What X-Plane should do after a built-in device's "before" draw callback.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltInDrawing {
    /// X-Plane draws the screen as usual, over what the callback drew.
    Draw,
    /// X-Plane doesn't draw the screen: the callback's drawing replaces it.
    Suppress,
}

impl BuiltInDrawing {
    /// The SDK's return value for a "before" draw callback: true lets X-Plane draw.
    const fn as_raw(self) -> c_int {
        match self {
            Self::Draw => 1,
            Self::Suppress => 0,
        }
    }
}

/// The ambient light colour passed to a device's bezel draw callback, for tinting the bezel.
/// Each component is `0.0` to `1.0`.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BezelLight {
    /// Red.
    pub red: f32,
    /// Green.
    pub green: f32,
    /// Blue.
    pub blue: f32,
}

/// What X-Plane passes to a device's brightness callback.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrightnessInputs {
    /// The brightness setting of the rheostat the device is bound to, `0.0` to `1.0`.
    pub rheostat: f32,
    /// The brightness that keeps the screen readable in the current ambient light, `0.0` to
    /// `1.0`: what a screen with a photo cell would return.
    pub ambient: f32,
    /// The bus voltage ratio, as [`AvionicsRef::bus_volts_ratio`] returns it: `None` when the
    /// current aircraft doesn't use the device.
    pub bus_volts_ratio: Option<f32>,
}

type BeforeDrawCallback = Box<dyn FnMut(AvionicsRef) -> BuiltInDrawing>;
type DrawCallback = Box<dyn FnMut(AvionicsRef)>;
type BezelCallback = Box<dyn FnMut(AvionicsRef, BezelLight)>;
type BrightnessCallback = Box<dyn FnMut(AvionicsRef, BrightnessInputs) -> f32>;
type ClickCallback = Box<dyn FnMut(AvionicsRef, i32, i32, MouseStatus) -> bool>;
type WheelCallback = Box<dyn FnMut(AvionicsRef, MouseWheel) -> bool>;
type CursorCallback = Box<dyn FnMut(AvionicsRef, i32, i32) -> CursorStatus>;
type KeyCallback = Box<dyn FnMut(AvionicsRef, KeyEvent) -> bool>;
type TouchCallback = Box<dyn FnMut(AvionicsRef, TouchEvent)>;

/// The mouse callbacks for one surface of a device: its screen or its bezel.
#[derive(Default)]
struct SurfaceCallbacks {
    click: Option<ClickCallback>,
    right_click: Option<ClickCallback>,
    wheel: Option<WheelCallback>,
    cursor: Option<CursorCallback>,
}

/// A device's input callbacks.
#[derive(Default)]
struct InputCallbacks {
    screen: SurfaceCallbacks,
    bezel: SurfaceCallbacks,
    key: Option<KeyCallback>,
    touch: Option<TouchCallback>,
}

/// The input builder methods, shared by [`BuiltInCallbacks`] and [`DeviceCallbacks`] (both have an
/// `input: InputCallbacks` field). A macro, so the methods are written once but each type keeps
/// its own by-value builder signature.
macro_rules! input_methods {
    () => {
        /// Handle left clicks on the screen: `(device, x, y, status)`.
        #[must_use]
        pub fn on_screen_click(
            mut self,
            callback: impl FnMut(AvionicsRef, i32, i32, MouseStatus) -> bool + 'static,
        ) -> Self {
            self.input.screen.click = Some(Box::new(callback));
            self
        }

        /// Handle right clicks on the screen, like [`on_screen_click`](Self::on_screen_click).
        #[must_use]
        pub fn on_screen_right_click(
            mut self,
            callback: impl FnMut(AvionicsRef, i32, i32, MouseStatus) -> bool + 'static,
        ) -> Self {
            self.input.screen.right_click = Some(Box::new(callback));
            self
        }

        /// Handle the mouse wheel over the screen.
        #[must_use]
        pub fn on_screen_wheel(
            mut self,
            callback: impl FnMut(AvionicsRef, MouseWheel) -> bool + 'static,
        ) -> Self {
            self.input.screen.wheel = Some(Box::new(callback));
            self
        }

        /// Choose the cursor while the mouse is over the screen: `(device, x, y)`.
        #[must_use]
        pub fn on_screen_cursor(
            mut self,
            callback: impl FnMut(AvionicsRef, i32, i32) -> CursorStatus + 'static,
        ) -> Self {
            self.input.screen.cursor = Some(Box::new(callback));
            self
        }

        /// Handle left clicks on the pop-up's bezel: `(device, x, y, status)`.
        #[must_use]
        pub fn on_bezel_click(
            mut self,
            callback: impl FnMut(AvionicsRef, i32, i32, MouseStatus) -> bool + 'static,
        ) -> Self {
            self.input.bezel.click = Some(Box::new(callback));
            self
        }

        /// Handle right clicks on the pop-up's bezel, like
        /// [`on_bezel_click`](Self::on_bezel_click).
        #[must_use]
        pub fn on_bezel_right_click(
            mut self,
            callback: impl FnMut(AvionicsRef, i32, i32, MouseStatus) -> bool + 'static,
        ) -> Self {
            self.input.bezel.right_click = Some(Box::new(callback));
            self
        }

        /// Handle the mouse wheel over the pop-up's bezel.
        #[must_use]
        pub fn on_bezel_wheel(
            mut self,
            callback: impl FnMut(AvionicsRef, MouseWheel) -> bool + 'static,
        ) -> Self {
            self.input.bezel.wheel = Some(Box::new(callback));
            self
        }

        /// Choose the cursor while the mouse is over the pop-up's bezel: `(device, x, y)`.
        #[must_use]
        pub fn on_bezel_cursor(
            mut self,
            callback: impl FnMut(AvionicsRef, i32, i32) -> CursorStatus + 'static,
        ) -> Self {
            self.input.bezel.cursor = Some(Box::new(callback));
            self
        }

        /// Handle key presses while the pop-up has keyboard focus (see
        /// [`AvionicsRef::take_keyboard_focus`]), and the loss of focus.
        #[must_use]
        pub fn on_key(
            mut self,
            callback: impl FnMut(AvionicsRef, KeyEvent) -> bool + 'static,
        ) -> Self {
            self.input.key = Some(Box::new(callback));
            self
        }

        /// Handle touch events for zones the draw callbacks declared with
        /// `TouchAction::Identifier` (`XPLMAvionicsSetTouchEventHandler`).
        #[must_use]
        pub fn on_touch(mut self, callback: impl FnMut(AvionicsRef, TouchEvent) + 'static) -> Self {
            self.input.touch = Some(Box::new(callback));
            self
        }
    };
}

/// The closures X-Plane calls for a `CustomizedAvionics`: optional draw callbacks before and
/// after X-Plane draws the screen, and optional input callbacks, all added with builder methods.
///
/// Only the callbacks given are registered: X-Plane handles everything else as usual. Each
/// callback gets the device's [`AvionicsRef`] first. Positions are in texels of the screen or
/// bezel, from its bottom-left corner. Input callbacks return `true` to consume the event, or
/// `false` to let X-Plane handle it.
///
/// Callbacks run on the main thread. A panic inside one is caught and logged; then, as for a
/// callback X-Plane calls while another of the same device's callbacks is still running, X-Plane
/// draws as usual and the event isn't consumed.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Default)]
pub struct BuiltInCallbacks {
    before: Option<BeforeDrawCallback>,
    after: Option<DrawCallback>,
    input: InputCallbacks,
}

impl BuiltInCallbacks {
    /// No callbacks yet; add them with the builder methods.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Draw with Panel Graphics before X-Plane draws the screen. Return
    /// [`BuiltInDrawing::Suppress`] to stop X-Plane drawing it this frame.
    #[must_use]
    pub fn draw_before(
        mut self,
        callback: impl FnMut(AvionicsRef) -> BuiltInDrawing + 'static,
    ) -> Self {
        self.before = Some(Box::new(callback));
        self
    }

    /// Draw with Panel Graphics after X-Plane has drawn the screen, over it.
    #[must_use]
    pub fn draw_after(mut self, callback: impl FnMut(AvionicsRef) + 'static) -> Self {
        self.after = Some(Box::new(callback));
        self
    }

    input_methods!();

    /// The trampolines to register, and the callbacks boxed as the refcon.
    pub(super) fn into_state(self) -> (BuiltInTrampolines, *mut AvionicsState) {
        let trampolines = BuiltInTrampolines {
            before: self.before.is_some().then_some(built_in_draw_trampoline),
            after: self.after.is_some().then_some(built_in_draw_trampoline),
            input: InputTrampolines::for_callbacks(&self.input),
        };
        let draw = DrawCallbacks::BuiltIn {
            before: self.before,
            after: self.after,
        };
        (trampolines, AvionicsState::into_raw(draw, self.input))
    }
}

/// The closures X-Plane calls for an `AvionicsDevice`: a required screen draw callback, plus an
/// optional bezel draw callback, brightness callback and input callbacks, added with builder
/// methods.
///
/// As for [`BuiltInCallbacks`], only the callbacks given are registered, each gets the device's
/// [`AvionicsRef`] first, positions are texels from the bottom-left of the screen or bezel, and
/// input callbacks return `true` to consume the event. A panic is caught and logged.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
pub struct DeviceCallbacks {
    screen: DrawCallback,
    bezel: Option<BezelCallback>,
    brightness: Option<BrightnessCallback>,
    input: InputCallbacks,
}

impl DeviceCallbacks {
    /// Callbacks with just the screen draw callback. Draw the screen with Panel Graphics, at the
    /// size given in `DeviceOptions`.
    ///
    /// The header says X-Plane doesn't clear the screen between calls, so draw all of it each
    /// time (or keep what's unchanged on purpose). It's called every frame, or only after
    /// [`AvionicsRef::needs_drawing`] for a device created with `draw_on_demand`.
    #[must_use]
    pub fn new(screen: impl FnMut(AvionicsRef) + 'static) -> Self {
        Self {
            screen: Box::new(screen),
            bezel: None,
            brightness: None,
            input: InputCallbacks::default(),
        }
    }

    /// Draw the pop-up's bezel with Panel Graphics, optionally tinted by the ambient light. Called
    /// only while the pop-up is visible.
    #[must_use]
    pub fn draw_bezel(mut self, callback: impl FnMut(AvionicsRef, BezelLight) + 'static) -> Self {
        self.bezel = Some(Box::new(callback));
        self
    }

    /// Decide the screen's brightness in the 3-D cockpit, as a ratio of its maximum (`0.0` to
    /// `1.0`; other values are clamped, NaN gives [`BrightnessInputs::ambient`]). Without this
    /// callback, X-Plane decides.
    #[must_use]
    pub fn brightness(
        mut self,
        callback: impl FnMut(AvionicsRef, BrightnessInputs) -> f32 + 'static,
    ) -> Self {
        self.brightness = Some(Box::new(callback));
        self
    }

    input_methods!();

    /// The trampolines to register, and the callbacks boxed as the refcon.
    pub(super) fn into_state(self) -> (DeviceTrampolines, *mut AvionicsState) {
        let trampolines = DeviceTrampolines {
            screen: Some(screen_draw_trampoline),
            bezel: self.bezel.is_some().then_some(bezel_draw_trampoline),
            brightness: self.brightness.is_some().then_some(brightness_trampoline),
            input: InputTrampolines::for_callbacks(&self.input),
        };
        let draw = DrawCallbacks::Device {
            screen: self.screen,
            bezel: self.bezel,
            brightness: self.brightness,
        };
        (trampolines, AvionicsState::into_raw(draw, self.input))
    }
}

/// The drawing callbacks of either kind of device.
enum DrawCallbacks {
    BuiltIn {
        before: Option<BeforeDrawCallback>,
        after: Option<DrawCallback>,
    },
    Device {
        screen: DrawCallback,
        bezel: Option<BezelCallback>,
        brightness: Option<BrightnessCallback>,
    },
}

/// The closures, in the `RefCell` that stops a re-entrant call.
struct Callbacks {
    draw: DrawCallbacks,
    input: InputCallbacks,
}

/// The callback state given to X-Plane as the refcon.
///
/// The handle is only known once X-Plane has registered the callbacks, so it's filled in then
/// (a `Cell`, so writing it can't fail); callbacks that arrive before that are ignored.
pub(super) struct AvionicsState {
    handle: Cell<Option<AvionicsRef>>,
    callbacks: RefCell<Callbacks>,
}

impl AvionicsState {
    fn into_raw(draw: DrawCallbacks, input: InputCallbacks) -> *mut Self {
        Box::into_raw(Box::new(Self {
            handle: Cell::new(None),
            callbacks: RefCell::new(Callbacks { draw, input }),
        }))
    }

    /// Give the callbacks their device's handle, once X-Plane has returned it.
    pub(super) fn set_handle(&self, handle: AvionicsRef) {
        self.handle.set(Some(handle));
    }

    /// Free the state, unless one of its callbacks is running (then it's leaked, with a log line
    /// naming `owner`).
    ///
    /// # Safety
    ///
    /// `state` must come from `into_state` and not have been freed, and X-Plane must no longer
    /// call its callbacks.
    pub(super) unsafe fn free(state: NonNull<Self>, owner: &str) {
        // SAFETY: passed on from the caller, whose guarantees are the same.
        let _ = unsafe {
            free_unless_in_use(
                state,
                |state| state.callbacks.try_borrow_mut().is_err(),
                owner,
            )
        };
    }
}

/// The trampolines to register for a built-in device.
pub(super) struct BuiltInTrampolines {
    pub(super) before: xplm_display::XPLMAvionicsCallback_f,
    pub(super) after: xplm_display::XPLMAvionicsCallback_f,
    pub(super) input: InputTrampolines,
}

/// The trampolines to register for a created device.
pub(super) struct DeviceTrampolines {
    pub(super) screen: xplm_display::XPLMAvionicsScreenCallback_f,
    pub(super) bezel: xplm_display::XPLMAvionicsBezelCallback_f,
    pub(super) brightness: xplm_display::XPLMAvionicsBrightness_f,
    pub(super) input: InputTrampolines,
}

/// The trampolines to register for a device's input callbacks: one for each callback given, and
/// `None` (null) for the rest.
pub(super) struct InputTrampolines {
    pub(super) screen_click: xplm_display::XPLMAvionicsMouse_f,
    pub(super) screen_right_click: xplm_display::XPLMAvionicsMouse_f,
    pub(super) screen_wheel: xplm_display::XPLMAvionicsMouseWheel_f,
    pub(super) screen_cursor: xplm_display::XPLMAvionicsCursor_f,
    pub(super) bezel_click: xplm_display::XPLMAvionicsMouse_f,
    pub(super) bezel_right_click: xplm_display::XPLMAvionicsMouse_f,
    pub(super) bezel_wheel: xplm_display::XPLMAvionicsMouseWheel_f,
    pub(super) bezel_cursor: xplm_display::XPLMAvionicsCursor_f,
    pub(super) key: xplm_display::XPLMAvionicsKeyboard_f,
    pub(super) touch: xplmpg::XPLMTouchEvent_f,
}

impl InputTrampolines {
    fn for_callbacks(input: &InputCallbacks) -> Self {
        Self {
            screen_click: input
                .screen
                .click
                .is_some()
                .then_some(screen_click_trampoline),
            screen_right_click: input
                .screen
                .right_click
                .is_some()
                .then_some(screen_right_click_trampoline),
            screen_wheel: input
                .screen
                .wheel
                .is_some()
                .then_some(screen_wheel_trampoline),
            screen_cursor: input
                .screen
                .cursor
                .is_some()
                .then_some(screen_cursor_trampoline),
            bezel_click: input
                .bezel
                .click
                .is_some()
                .then_some(bezel_click_trampoline),
            bezel_right_click: input
                .bezel
                .right_click
                .is_some()
                .then_some(bezel_right_click_trampoline),
            bezel_wheel: input
                .bezel
                .wheel
                .is_some()
                .then_some(bezel_wheel_trampoline),
            bezel_cursor: input
                .bezel
                .cursor
                .is_some()
                .then_some(bezel_cursor_trampoline),
            key: input.key.is_some().then_some(key_trampoline),
            touch: input.touch.is_some().then_some(touch_trampoline),
        }
    }
}

// ############################################################
// TRAMPOLINES
// ############################################################

/// Run `call` on a device's callbacks with its handle and return its result, or `fallback` if the
/// refcon is null, the handle isn't known yet, the callbacks are already in use (a re-entrant
/// call), or `call` panics. A panic is logged and never unwinds into X-Plane.
fn with_callbacks<R>(
    refcon: *mut c_void,
    fallback: R,
    call: impl FnOnce(AvionicsRef, &mut Callbacks) -> R,
) -> R {
    if refcon.is_null() {
        return fallback;
    }
    // SAFETY: the refcon is an `AvionicsState` box from `into_state`, which lives until its owner
    // has unregistered or destroyed the device; X-Plane only calls back before that.
    let state = unsafe { &*refcon.cast::<AvionicsState>() };
    let Some(handle) = state.handle.get() else {
        return fallback;
    };
    let Ok(mut callbacks) = state.callbacks.try_borrow_mut() else {
        return fallback;
    };
    catch_panic("avionics", fallback, || call(handle, &mut callbacks))
}

/// A built-in device's draw trampoline, registered for both the "before" and "after" callbacks;
/// `is_before` says which. Returns whether X-Plane should draw (ignored after X-Plane has drawn).
unsafe extern "C" fn built_in_draw_trampoline(
    _device: XPLMDeviceID,
    is_before: c_int,
    refcon: *mut c_void,
) -> c_int {
    let draw = BuiltInDrawing::Draw.as_raw();
    with_callbacks(refcon, draw, |handle, callbacks| {
        let DrawCallbacks::BuiltIn { before, after } = &mut callbacks.draw else {
            return draw;
        };
        if is_before != 0 {
            before
                .as_mut()
                .map_or(draw, |before| before(handle).as_raw())
        } else {
            if let Some(after) = after.as_mut() {
                after(handle);
            }
            draw
        }
    })
}

unsafe extern "C" fn screen_draw_trampoline(refcon: *mut c_void) {
    with_callbacks(refcon, (), |handle, callbacks| {
        if let DrawCallbacks::Device { screen, .. } = &mut callbacks.draw {
            screen(handle);
        }
    });
}

unsafe extern "C" fn bezel_draw_trampoline(red: f32, green: f32, blue: f32, refcon: *mut c_void) {
    let light = BezelLight { red, green, blue };
    with_callbacks(refcon, (), |handle, callbacks| {
        if let DrawCallbacks::Device {
            bezel: Some(bezel), ..
        } = &mut callbacks.draw
        {
            bezel(handle, light);
        }
    });
}

/// Returns the brightness ratio, clamped; the ambient brightness if the callback can't run or
/// returns NaN.
unsafe extern "C" fn brightness_trampoline(
    rheostat: f32,
    ambient: f32,
    bus_volts_ratio: f32,
    refcon: *mut c_void,
) -> f32 {
    let inputs = BrightnessInputs {
        rheostat,
        ambient,
        bus_volts_ratio: bus_volts_from_raw(bus_volts_ratio),
    };
    with_callbacks(refcon, ambient, |handle, callbacks| {
        let DrawCallbacks::Device {
            brightness: Some(brightness),
            ..
        } = &mut callbacks.draw
        else {
            return ambient;
        };
        clamp_ratio(brightness(handle, inputs)).unwrap_or(ambient)
    })
}

/// Picks one of a device's click callbacks (screen or bezel, left or right).
type PickClick = fn(&mut InputCallbacks) -> Option<&mut ClickCallback>;

/// Shared body of the four click trampolines. Returns 1 to consume the click.
fn handle_click(
    x: c_int,
    y: c_int,
    status: XPLMMouseStatus,
    refcon: *mut c_void,
    pick: PickClick,
) -> c_int {
    let Some(status) = MouseStatus::from_raw(status) else {
        return 0;
    };
    with_callbacks(refcon, 0, |handle, callbacks| {
        pick(&mut callbacks.input).map_or(0, |callback| c_int::from(callback(handle, x, y, status)))
    })
}

/// Shared body of the two wheel trampolines. Returns 1 to consume the event.
fn handle_wheel(
    event: MouseWheel,
    refcon: *mut c_void,
    pick: fn(&mut InputCallbacks) -> Option<&mut WheelCallback>,
) -> c_int {
    with_callbacks(refcon, 0, |handle, callbacks| {
        pick(&mut callbacks.input).map_or(0, |callback| c_int::from(callback(handle, event)))
    })
}

/// Shared body of the two cursor trampolines.
fn handle_cursor(
    x: c_int,
    y: c_int,
    refcon: *mut c_void,
    pick: fn(&mut InputCallbacks) -> Option<&mut CursorCallback>,
) -> XPLMCursorStatus {
    let default = CursorStatus::Default.as_raw();
    with_callbacks(refcon, default, |handle, callbacks| {
        pick(&mut callbacks.input).map_or(default, |callback| callback(handle, x, y).as_raw())
    })
}

unsafe extern "C" fn screen_click_trampoline(
    x: c_int,
    y: c_int,
    status: XPLMMouseStatus,
    refcon: *mut c_void,
) -> c_int {
    handle_click(x, y, status, refcon, |input| input.screen.click.as_mut())
}

unsafe extern "C" fn screen_right_click_trampoline(
    x: c_int,
    y: c_int,
    status: XPLMMouseStatus,
    refcon: *mut c_void,
) -> c_int {
    handle_click(x, y, status, refcon, |input| {
        input.screen.right_click.as_mut()
    })
}

unsafe extern "C" fn bezel_click_trampoline(
    x: c_int,
    y: c_int,
    status: XPLMMouseStatus,
    refcon: *mut c_void,
) -> c_int {
    handle_click(x, y, status, refcon, |input| input.bezel.click.as_mut())
}

unsafe extern "C" fn bezel_right_click_trampoline(
    x: c_int,
    y: c_int,
    status: XPLMMouseStatus,
    refcon: *mut c_void,
) -> c_int {
    handle_click(x, y, status, refcon, |input| {
        input.bezel.right_click.as_mut()
    })
}

unsafe extern "C" fn screen_wheel_trampoline(
    x: c_int,
    y: c_int,
    wheel: c_int,
    clicks: c_int,
    refcon: *mut c_void,
) -> c_int {
    let event = MouseWheel {
        x,
        y,
        wheel,
        clicks,
    };
    handle_wheel(event, refcon, |input| input.screen.wheel.as_mut())
}

unsafe extern "C" fn bezel_wheel_trampoline(
    x: c_int,
    y: c_int,
    wheel: c_int,
    clicks: c_int,
    refcon: *mut c_void,
) -> c_int {
    let event = MouseWheel {
        x,
        y,
        wheel,
        clicks,
    };
    handle_wheel(event, refcon, |input| input.bezel.wheel.as_mut())
}

unsafe extern "C" fn screen_cursor_trampoline(
    x: c_int,
    y: c_int,
    refcon: *mut c_void,
) -> XPLMCursorStatus {
    handle_cursor(x, y, refcon, |input| input.screen.cursor.as_mut())
}

unsafe extern "C" fn bezel_cursor_trampoline(
    x: c_int,
    y: c_int,
    refcon: *mut c_void,
) -> XPLMCursorStatus {
    handle_cursor(x, y, refcon, |input| input.bezel.cursor.as_mut())
}

/// Returns 1 to consume the key.
unsafe extern "C" fn key_trampoline(
    key: c_char,
    flags: XPLMKeyFlags,
    virtual_key: c_char,
    refcon: *mut c_void,
    losing_focus: c_int,
) -> c_int {
    let event = key_event(key, flags, virtual_key, losing_focus);
    with_callbacks(refcon, 0, |handle, callbacks| {
        callbacks
            .input
            .key
            .as_mut()
            .map_or(0, |callback| c_int::from(callback(handle, event)))
    })
}

unsafe extern "C" fn touch_trampoline(
    identifier: c_int,
    status: XPLMMouseStatus,
    x: c_int,
    y: c_int,
    dx: c_int,
    dy: c_int,
    button: c_int,
    refcon: *mut c_void,
) {
    let Some(event) = touch_event(identifier, status, x, y, dx, dy, button) else {
        return;
    };
    with_callbacks(refcon, (), |handle, callbacks| {
        if let Some(callback) = callbacks.input.touch.as_mut() {
            callback(handle, event);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn before_draw_result_matches_the_sdk() {
        // The header: "return true to let X-Plane draw or false to suppress X-Plane drawing".
        assert_eq!(BuiltInDrawing::Draw.as_raw(), 1);
        assert_eq!(BuiltInDrawing::Suppress.as_raw(), 0);
    }
}
