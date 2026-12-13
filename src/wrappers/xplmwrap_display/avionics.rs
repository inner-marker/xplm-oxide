//! Cockpit devices: the `AVIONICS API` section of `XPLMDisplay.h`, plus
//! `XPLMAvionicsSetTouchEventHandler` from `XPLMPanelGraphics.h`.
//!
//! - [`AvionicsRef`] is a handle to a cockpit device, used to control its pop-up window and read
//!   its state. [`AvionicsRef::built_in`] gets one for X-Plane's own devices (the GNS430/530,
//!   G1000, CDUs, Primus and Airbus MCDU) without changing how they behave.
//! - `CustomizedAvionics` draws over (or instead of) a built-in device's screen with Panel
//!   Graphics, and takes its clicks, wheel, cursor, keys and touch zones. Dropping it gives the
//!   device back to X-Plane.
//!
//! Drawing is done with Panel Graphics only; the SDK's legacy OpenGL bridge is not wrapped, and
//! browser (CEF) content is not wrapped yet (see `PROGRESS.md`).
//!
//! # Coordinates
//!
//! Avionics coordinates are **texels** of the device's screen or bezel, not desktop boxels: X grows
//! to the right and Y grows upward, with the origin at the bottom-left of the screen (in screen
//! callbacks) or of the bezel (in bezel callbacks). That applies to Panel Graphics drawing in the
//! draw callbacks and to the positions passed to the input callbacks. X-Plane scales a popped-out
//! device itself, so always draw at the device's own size.
//!
//! Mouse events reach a device from its pop-up window. In the 3-D cockpit, they need an
//! `ATTR_manip_device` manipulator over the screen in the aircraft's OBJ.
//!
//! # SDK levels
//!
//! - [`DeviceId`] and [`AvionicsRef::built_in`] work on any X-Plane 12 (XPLM 4.0).
//! - The [`AvionicsRef`] state and pop-up methods require X-Plane 12.1.0 (XPLM 4.1, feature
//!   `xplm410`).
//! - `CustomizedAvionics` requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`), the first SDK
//!   that draws avionics with Panel Graphics.
//!
//! # Example
//!
//! ```ignore
//! use xplm_oxide::prelude::*;
//!
//! // Draw a box over the pilot's G1000 PFD, after X-Plane has drawn it, and log screen clicks
//! // without taking them from X-Plane. Keep the handle (e.g. in the plugin struct): dropping it
//! // gives the device back to X-Plane.
//! let callbacks = BuiltInCallbacks::new()
//!     .draw_after(|_pfd| {
//!         // Panel Graphics calls go here, in the screen's texels.
//!     })
//!     .on_screen_click(|_pfd, x, y, status| {
//!         log!("PFD click at {x}, {y}: {status:?}\n");
//!         false
//!     });
//! let pfd = CustomizedAvionics::register(DeviceId::G1000PfdPilot, callbacks)?;
//! pfd.set_popup_visible(true);
//! ```

#[cfg(feature = "xplm410")]
use core::ffi::c_int;

use xplm_oxide_sys::xplm_display::{self, XPLMAvionicsID};

// The state and pop-up methods need XPLM 4.1.
#[cfg(feature = "xplm410")]
use super::Rect;

// Customizing a device needs XPLM 4.4 (Panel Graphics content).
#[cfg(feature = "xplm440")]
use {
    super::{KeyEvent, MouseWheel, TouchEvent, WindowContentType, key_event, touch_event},
    crate::utils::{catch_panic, free_unless_in_use, struct_size},
    crate::wrappers::xplmwrap_defs::{CursorStatus, MouseStatus},
    core::ffi::{c_char, c_void},
    std::{
        cell::{Cell, RefCell},
        ops::Deref,
        ptr::NonNull,
    },
    xplm_oxide_sys::xplm_defs::{XPLMCursorStatus, XPLMKeyFlags, XPLMMouseStatus},
    xplm_oxide_sys::xplm_display::XPLMDeviceID,
    xplm_oxide_sys::xplm_panel_graphics as xplmpg,
};

raw_enum! {
    /// One of X-Plane's built-in cockpit devices (`XPLMDeviceID`).
    ///
    /// "Pilot" and "copilot" are the SDK's pilot-side and copilot-side units. This enum is
    /// `#[non_exhaustive]`, since newer SDKs add devices.
    #[non_exhaustive]
    pub enum DeviceId: xplm_display::XPLMDeviceID {
        /// GNS430, pilot side (`xplm_device_GNS430_1`).
        Gns430Pilot = xplm_display::xplm_device_GNS430_1.cast_signed(),
        /// GNS430, copilot side (`xplm_device_GNS430_2`).
        Gns430Copilot = xplm_display::xplm_device_GNS430_2.cast_signed(),
        /// GNS530, pilot side (`xplm_device_GNS530_1`).
        Gns530Pilot = xplm_display::xplm_device_GNS530_1.cast_signed(),
        /// GNS530, copilot side (`xplm_device_GNS530_2`).
        Gns530Copilot = xplm_display::xplm_device_GNS530_2.cast_signed(),
        /// Generic airliner CDU, pilot side (`xplm_device_CDU739_1`).
        Cdu739Pilot = xplm_display::xplm_device_CDU739_1.cast_signed(),
        /// Generic airliner CDU, copilot side (`xplm_device_CDU739_2`).
        Cdu739Copilot = xplm_display::xplm_device_CDU739_2.cast_signed(),
        /// G1000 primary flight display, pilot side (`xplm_device_G1000_PFD_1`).
        G1000PfdPilot = xplm_display::xplm_device_G1000_PFD_1.cast_signed(),
        /// G1000 multifunction display (`xplm_device_G1000_MFD`).
        G1000Mfd = xplm_display::xplm_device_G1000_MFD.cast_signed(),
        /// G1000 primary flight display, copilot side (`xplm_device_G1000_PFD_2`).
        G1000PfdCopilot = xplm_display::xplm_device_G1000_PFD_2.cast_signed(),
        /// Primus CDU, pilot side (`xplm_device_CDU815_1`).
        Cdu815Pilot = xplm_display::xplm_device_CDU815_1.cast_signed(),
        /// Primus CDU, copilot side (`xplm_device_CDU815_2`).
        Cdu815Copilot = xplm_display::xplm_device_CDU815_2.cast_signed(),
        /// Primus primary flight display, pilot side (`xplm_device_Primus_PFD_1`).
        PrimusPfdPilot = xplm_display::xplm_device_Primus_PFD_1.cast_signed(),
        /// Primus primary flight display, copilot side (`xplm_device_Primus_PFD_2`).
        PrimusPfdCopilot = xplm_display::xplm_device_Primus_PFD_2.cast_signed(),
        /// Primus multifunction display, pilot side (`xplm_device_Primus_MFD_1`).
        PrimusMfdPilot = xplm_display::xplm_device_Primus_MFD_1.cast_signed(),
        /// Primus multifunction display, copilot side (`xplm_device_Primus_MFD_2`).
        PrimusMfdCopilot = xplm_display::xplm_device_Primus_MFD_2.cast_signed(),
        /// Primus multifunction display, central (`xplm_device_Primus_MFD_3`).
        PrimusMfdCentral = xplm_display::xplm_device_Primus_MFD_3.cast_signed(),
        /// Primus radio management unit, pilot side (`xplm_device_Primus_RMU_1`).
        PrimusRmuPilot = xplm_display::xplm_device_Primus_RMU_1.cast_signed(),
        /// Primus radio management unit, copilot side (`xplm_device_Primus_RMU_2`).
        PrimusRmuCopilot = xplm_display::xplm_device_Primus_RMU_2.cast_signed(),
        /// Airbus MCDU, pilot side (`xplm_device_MCDU_1`).
        McduPilot = xplm_display::xplm_device_MCDU_1.cast_signed(),
        /// Airbus MCDU, copilot side (`xplm_device_MCDU_2`).
        McduCopilot = xplm_display::xplm_device_MCDU_2.cast_signed(),
        /// Airbus MCDU 3 (`xplm_device_MCDU_3`).
        ///
        /// Requires X-Plane 12.4.0 (XPLM 4.3, feature `xplm430`).
        #[cfg(feature = "xplm430")]
        Mcdu3 = xplm_display::xplm_device_MCDU_3.cast_signed(),
    }
}

/// An error from an avionics call.
///
/// This enum is `#[non_exhaustive]`, so a `match` needs a `_` arm.
///
/// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[cfg(feature = "xplm410")]
pub enum AvionicsError {
    /// A brightness value is NaN.
    InvalidBrightness,
    /// The call needs a popped-out pop-up window, and this device's isn't.
    NotPoppedOut,
    /// X-Plane refused the callbacks (`XPLMRegisterAvionicsCallbacksEx` returned no handle).
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
    #[cfg(feature = "xplm440")]
    RegisterFailed,
}

#[cfg(feature = "xplm410")]
impl core::fmt::Display for AvionicsError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidBrightness => f.write_str("a brightness value is NaN"),
            Self::NotPoppedOut => f.write_str("the device's pop-up window isn't popped out"),
            #[cfg(feature = "xplm440")]
            Self::RegisterFailed => f.write_str("X-Plane refused the avionics callbacks"),
        }
    }
}

#[cfg(feature = "xplm410")]
impl std::error::Error for AvionicsError {}

/// A brightness ratio clamped to `0.0`–`1.0`, or `None` if it's NaN.
#[cfg(feature = "xplm410")]
fn clamp_ratio(ratio: f32) -> Option<f32> {
    (!ratio.is_nan()).then(|| ratio.clamp(0.0, 1.0))
}

/// The SDK's bus volts ratio as an `Option`: its `-1` (any negative value) means the device isn't
/// bound to the current aircraft.
#[cfg(feature = "xplm410")]
fn bus_volts_from_raw(raw: f32) -> Option<f32> {
    (raw >= 0.0).then_some(raw)
}

/// A non-owning handle to a cockpit device (`XPLMAvionicsID`), used to control its pop-up window
/// and read its state.
///
/// Get one for a built-in device with [`built_in`](Self::built_in); a `CustomizedAvionics`
/// derefs to one, and its callbacks are given one. Call its methods from the main thread only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AvionicsRef {
    id: XPLMAvionicsID,
}

impl AvionicsRef {
    /// A handle to one of X-Plane's built-in devices, without changing how it draws or behaves
    /// (`XPLMGetAvionicsHandle`), or `None` if X-Plane returns no handle.
    ///
    /// The device needn't be in the current aircraft. Nothing is registered, so there's nothing to
    /// release.
    #[must_use]
    pub fn built_in(device: DeviceId) -> Option<Self> {
        // SAFETY: the argument is a device ID the SDK defines; main thread (documented).
        let id = unsafe { xplm_display::XPLMGetAvionicsHandle(device.as_raw()) };
        (!id.is_null()).then_some(Self { id })
    }

    /// The raw `XPLMAvionicsID`.
    #[must_use]
    pub fn as_raw(&self) -> XPLMAvionicsID {
        self.id
    }
}

// The rest of `AvionicsRef` needs XPLM 4.1. Each method notes it in its docs.
#[cfg(feature = "xplm410")]
impl AvionicsRef {
    /// Whether the current aircraft uses this device (`XPLMIsAvionicsBound`).
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    #[must_use]
    pub fn is_bound(&self) -> bool {
        // SAFETY: `id` is a live device handle.
        unsafe { xplm_display::XPLMIsAvionicsBound(self.id) != 0 }
    }

    /// The screen's brightness setting, `0.0` to `1.0` (`XPLMGetAvionicsBrightnessRheo`).
    ///
    /// For a device in the current aircraft, this is its slot of the
    /// `sim/cockpit2/switches/instrument_brightness_ratio` dataref; otherwise the device's own
    /// setting.
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    #[must_use]
    pub fn brightness_rheo(&self) -> f32 {
        // SAFETY: `id` is a live device handle.
        unsafe { xplm_display::XPLMGetAvionicsBrightnessRheo(self.id) }
    }

    /// Set the screen's brightness setting (`XPLMSetAvionicsBrightnessRheo`). Values outside
    /// `0.0`–`1.0` are clamped.
    ///
    /// For a device in the current aircraft, this writes its slot of the
    /// `sim/cockpit2/switches/instrument_brightness_ratio` dataref.
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    ///
    /// # Errors
    ///
    /// [`AvionicsError::InvalidBrightness`] if `ratio` is NaN.
    pub fn set_brightness_rheo(&self, ratio: f32) -> Result<(), AvionicsError> {
        let ratio = clamp_ratio(ratio).ok_or(AvionicsError::InvalidBrightness)?;
        // SAFETY: `id` is a live device handle; the argument is a plain float.
        unsafe { xplm_display::XPLMSetAvionicsBrightnessRheo(self.id, ratio) }
        Ok(())
    }

    /// The voltage of the electrical bus powering the device, as a ratio of its nominal voltage
    /// (`XPLMGetAvionicsBusVoltsRatio`), or `None` if the current aircraft doesn't use the device.
    ///
    /// `Some(0.0)` means no usable power (no bus it's wired to is above the low-voltage limit).
    /// `Some(1.0)` is also returned for a device the aircraft author wired to no bus at all, which
    /// X-Plane treats as always powered.
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    #[must_use]
    pub fn bus_volts_ratio(&self) -> Option<f32> {
        // SAFETY: `id` is a live device handle.
        bus_volts_from_raw(unsafe { xplm_display::XPLMGetAvionicsBusVoltsRatio(self.id) })
    }

    /// Where the mouse is over the device's screen, in screen texels, or `None` if it isn't over
    /// the screen (`XPLMIsCursorOverAvionics`).
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    #[must_use]
    pub fn cursor_position(&self) -> Option<(i32, i32)> {
        let (mut x, mut y): (c_int, c_int) = (0, 0);
        // SAFETY: `id` is a live device handle; both pointers point at writable `c_int`s.
        let over =
            unsafe { xplm_display::XPLMIsCursorOverAvionics(self.id, &raw mut x, &raw mut y) };
        (over != 0).then_some((x, y))
    }

    /// Ask X-Plane to redraw the screen before the next frame (`XPLMAvionicsNeedsDrawing`). Only
    /// does something for a device that draws on demand.
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    pub fn needs_drawing(&self) {
        // SAFETY: `id` is a live device handle.
        unsafe { xplm_display::XPLMAvionicsNeedsDrawing(self.id) }
    }

    /// Whether the device's pop-up window is shown (`XPLMIsAvionicsPopupVisible`).
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    #[must_use]
    pub fn is_popup_visible(&self) -> bool {
        // SAFETY: `id` is a live device handle.
        unsafe { xplm_display::XPLMIsAvionicsPopupVisible(self.id) != 0 }
    }

    /// Show or hide the device's pop-up window (`XPLMSetAvionicsPopupVisible`). It stays where it
    /// was last put: inside X-Plane, popped out, or in VR.
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    pub fn set_popup_visible(&self, visible: bool) {
        // SAFETY: `id` is a live device handle.
        unsafe { xplm_display::XPLMSetAvionicsPopupVisible(self.id, c_int::from(visible)) }
    }

    /// Pop the device's pop-up window out into its own operating-system window
    /// (`XPLMPopOutAvionics`).
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    pub fn pop_out(&self) {
        // SAFETY: `id` is a live device handle.
        unsafe { xplm_display::XPLMPopOutAvionics(self.id) }
    }

    /// Whether the device's pop-up window is popped out into its own operating-system window
    /// (`XPLMIsAvionicsPoppedOut`).
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    #[must_use]
    pub fn is_popped_out(&self) -> bool {
        // SAFETY: `id` is a live device handle.
        unsafe { xplm_display::XPLMIsAvionicsPoppedOut(self.id) != 0 }
    }

    /// Send keyboard input to the device's key callback, if its pop-up window is visible
    /// (`XPLMTakeAvionicsKeyboardFocus`).
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    pub fn take_keyboard_focus(&self) {
        // SAFETY: `id` is a live device handle.
        unsafe { xplm_display::XPLMTakeAvionicsKeyboardFocus(self.id) }
    }

    /// Whether the device's pop-up window has keyboard focus (`XPLMHasAvionicsKeyboardFocus`).
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    #[must_use]
    pub fn has_keyboard_focus(&self) -> bool {
        // SAFETY: `id` is a live device handle.
        unsafe { xplm_display::XPLMHasAvionicsKeyboardFocus(self.id) != 0 }
    }

    /// Position and size of the device's pop-up window, in global desktop boxels
    /// (`XPLMGetAvionicsGeometry`).
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    #[must_use]
    pub fn geometry(&self) -> Rect {
        let mut rect = Rect::default();
        // SAFETY: `id` is a live device handle; the four pointers point at writable `c_int`s.
        unsafe {
            xplm_display::XPLMGetAvionicsGeometry(
                self.id,
                &raw mut rect.left,
                &raw mut rect.top,
                &raw mut rect.right,
                &raw mut rect.bottom,
            );
        }
        rect
    }

    /// Move and resize the device's pop-up window, in global desktop boxels
    /// (`XPLMSetAvionicsGeometry`).
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    pub fn set_geometry(&self, rect: Rect) {
        // SAFETY: `id` is a live device handle; the arguments are plain integers.
        unsafe {
            xplm_display::XPLMSetAvionicsGeometry(
                self.id,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
            );
        }
    }

    /// Position and size of the popped-out window, in **operating-system pixels** (not boxels), or
    /// `None` if the pop-up isn't popped out (`XPLMGetAvionicsGeometryOS`).
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    #[must_use]
    pub fn geometry_os(&self) -> Option<Rect> {
        // The OS window only exists while popped out, as for `WindowRef::geometry_os`.
        if !self.is_popped_out() {
            return None;
        }
        let mut rect = Rect::default();
        // SAFETY: `id` is a live device handle; the four pointers point at writable `c_int`s.
        unsafe {
            xplm_display::XPLMGetAvionicsGeometryOS(
                self.id,
                &raw mut rect.left,
                &raw mut rect.top,
                &raw mut rect.right,
                &raw mut rect.bottom,
            );
        }
        Some(rect)
    }

    /// Move and resize the popped-out window, in **operating-system pixels** (not boxels)
    /// (`XPLMSetAvionicsGeometryOS`).
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    ///
    /// # Errors
    ///
    /// [`AvionicsError::NotPoppedOut`] if the pop-up isn't popped out. (Inside X-Plane, use
    /// [`set_geometry`](Self::set_geometry).)
    pub fn set_geometry_os(&self, rect: Rect) -> Result<(), AvionicsError> {
        if !self.is_popped_out() {
            return Err(AvionicsError::NotPoppedOut);
        }
        // SAFETY: `id` is a live device handle; the arguments are plain integers.
        unsafe {
            xplm_display::XPLMSetAvionicsGeometryOS(
                self.id,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
            );
        }
        Ok(())
    }
}

// ############################################################
// CALLBACKS (XPLM 4.4: drawn with Panel Graphics)
// ############################################################

/// What X-Plane should do after a built-in device's "before" draw callback.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg(feature = "xplm440")]
pub enum BuiltInDrawing {
    /// X-Plane draws the screen as usual, over what the callback drew.
    Draw,
    /// X-Plane doesn't draw the screen: the callback's drawing replaces it.
    Suppress,
}

#[cfg(feature = "xplm440")]
impl BuiltInDrawing {
    /// The SDK's return value for a "before" draw callback: true lets X-Plane draw.
    const fn as_raw(self) -> c_int {
        match self {
            Self::Draw => 1,
            Self::Suppress => 0,
        }
    }
}

#[cfg(feature = "xplm440")]
type BeforeDrawCallback = Box<dyn FnMut(AvionicsRef) -> BuiltInDrawing>;
#[cfg(feature = "xplm440")]
type AfterDrawCallback = Box<dyn FnMut(AvionicsRef)>;
#[cfg(feature = "xplm440")]
type ClickCallback = Box<dyn FnMut(AvionicsRef, i32, i32, MouseStatus) -> bool>;
#[cfg(feature = "xplm440")]
type WheelCallback = Box<dyn FnMut(AvionicsRef, MouseWheel) -> bool>;
#[cfg(feature = "xplm440")]
type CursorCallback = Box<dyn FnMut(AvionicsRef, i32, i32) -> CursorStatus>;
#[cfg(feature = "xplm440")]
type KeyCallback = Box<dyn FnMut(AvionicsRef, KeyEvent) -> bool>;
#[cfg(feature = "xplm440")]
type TouchCallback = Box<dyn FnMut(AvionicsRef, TouchEvent)>;

/// The mouse callbacks for one surface of a device: its screen or its bezel.
#[derive(Default)]
#[cfg(feature = "xplm440")]
struct SurfaceCallbacks {
    click: Option<ClickCallback>,
    right_click: Option<ClickCallback>,
    wheel: Option<WheelCallback>,
    cursor: Option<CursorCallback>,
}

/// A device's input callbacks.
#[derive(Default)]
#[cfg(feature = "xplm440")]
struct InputCallbacks {
    screen: SurfaceCallbacks,
    bezel: SurfaceCallbacks,
    key: Option<KeyCallback>,
    touch: Option<TouchCallback>,
}

/// The closures X-Plane calls for a [`CustomizedAvionics`]: optional draw callbacks before and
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
#[cfg(feature = "xplm440")]
pub struct BuiltInCallbacks {
    before: Option<BeforeDrawCallback>,
    after: Option<AfterDrawCallback>,
    input: InputCallbacks,
}

#[cfg(feature = "xplm440")]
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

    /// Handle right clicks on the pop-up's bezel, like [`on_bezel_click`](Self::on_bezel_click).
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
    pub fn on_key(mut self, callback: impl FnMut(AvionicsRef, KeyEvent) -> bool + 'static) -> Self {
        self.input.key = Some(Box::new(callback));
        self
    }

    /// Handle touch events for zones the draw callbacks declared with `TouchAction::Identifier`
    /// (`XPLMAvionicsSetTouchEventHandler`).
    #[must_use]
    pub fn on_touch(mut self, callback: impl FnMut(AvionicsRef, TouchEvent) + 'static) -> Self {
        self.input.touch = Some(Box::new(callback));
        self
    }
}

/// The callback state given to X-Plane as the refcon.
///
/// The handle is only known once X-Plane has registered the callbacks, so it's filled in then
/// (a `Cell`, so writing it can't fail); callbacks that arrive before that are ignored.
#[cfg(feature = "xplm440")]
struct AvionicsState {
    handle: Cell<Option<AvionicsRef>>,
    callbacks: RefCell<BuiltInCallbacks>,
}

/// A built-in device customized with Panel Graphics drawing and input callbacks
/// (`XPLMRegisterAvionicsCallbacksEx`). Dropping it unregisters the callbacks, giving the device
/// back to X-Plane.
///
/// Derefs to [`AvionicsRef`] for the device's pop-up and state. Don't drop it from inside one of
/// its own callbacks. (If that happens, the callbacks are unregistered but leaked rather than freed
/// while in use.) Create, use and drop it on the main thread, for example in the plugin struct; it
/// isn't `Send`.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug)]
#[cfg(feature = "xplm440")]
pub struct CustomizedAvionics {
    avionics: AvionicsRef,
    state: *mut AvionicsState,
    touch_handler_set: bool,
}

#[cfg(feature = "xplm440")]
impl CustomizedAvionics {
    /// Register `callbacks` for a built-in device.
    ///
    /// The device needn't be in the current aircraft: the callbacks run whenever X-Plane draws it,
    /// or the user interacts with it.
    ///
    /// # Errors
    ///
    /// [`AvionicsError::RegisterFailed`] if X-Plane refuses the callbacks.
    pub fn register(device: DeviceId, callbacks: BuiltInCallbacks) -> Result<Self, AvionicsError> {
        // Only register trampolines for callbacks that exist, so X-Plane handles the rest itself.
        let input = InputTrampolines::for_callbacks(&callbacks.input);
        let before: xplm_display::XPLMAvionicsCallback_f =
            callbacks.before.is_some().then_some(draw_trampoline);
        let after: xplm_display::XPLMAvionicsCallback_f =
            callbacks.after.is_some().then_some(draw_trampoline);

        let state = Box::into_raw(Box::new(AvionicsState {
            handle: Cell::new(None),
            callbacks: RefCell::new(callbacks),
        }));
        let mut params = xplm_display::XPLMCustomizeAvionics_t {
            structSize: struct_size::<xplm_display::XPLMCustomizeAvionics_t>(),
            deviceId: device.as_raw(),
            drawCallbackBefore: before,
            drawCallbackAfter: after,
            bezelClickCallback: input.bezel_click,
            bezelRightClickCallback: input.bezel_right_click,
            bezelScrollCallback: input.bezel_wheel,
            bezelCursorCallback: input.bezel_cursor,
            screenTouchCallback: input.screen_click,
            screenRightTouchCallback: input.screen_right_click,
            screenScrollCallback: input.screen_wheel,
            screenCursorCallback: input.screen_cursor,
            keyboardCallback: input.key,
            refcon: state.cast::<c_void>(),
            // The header: browser content isn't valid for built-in devices.
            contentType: WindowContentType::PanelGraphics.as_raw(),
        };

        // SAFETY: `params` is fully initialised with the size of the struct we compiled against.
        let id = unsafe { xplm_display::XPLMRegisterAvionicsCallbacksEx(&raw mut params) };
        if id.is_null() {
            // SAFETY: X-Plane didn't take the refcon, so this is still the only pointer to the box.
            drop(unsafe { Box::from_raw(state) });
            return Err(AvionicsError::RegisterFailed);
        }

        let avionics = AvionicsRef { id };
        // SAFETY: `state` is the live box created above; only shared references are taken.
        unsafe { &*state }.handle.set(Some(avionics));
        let touch_handler_set = input.touch.is_some();
        if touch_handler_set {
            // SAFETY: `id` is the handle just registered; the refcon outlives the handler, which
            // `Drop` removes before freeing it.
            unsafe { xplmpg::XPLMAvionicsSetTouchEventHandler(id, input.touch, state.cast()) }
        }
        Ok(Self {
            avionics,
            state,
            touch_handler_set,
        })
    }
}

#[cfg(feature = "xplm440")]
impl Deref for CustomizedAvionics {
    type Target = AvionicsRef;

    fn deref(&self) -> &AvionicsRef {
        &self.avionics
    }
}

#[cfg(feature = "xplm440")]
impl Drop for CustomizedAvionics {
    fn drop(&mut self) {
        let id = self.avionics.id;
        if self.touch_handler_set {
            // The touch handler belongs to the device, not to the registration, so remove it
            // before its refcon is freed.
            // SAFETY: `id` is the handle registered in `register`; a null handler removes it.
            unsafe { xplmpg::XPLMAvionicsSetTouchEventHandler(id, None, core::ptr::null_mut()) }
        }
        // SAFETY: `id` came from `XPLMRegisterAvionicsCallbacksEx` and is unregistered only here.
        unsafe { xplm_display::XPLMUnregisterAvionicsCallbacks(id) }

        if let Some(state) = NonNull::new(self.state) {
            // SAFETY: `state` came from `Box::into_raw` in `register` and is freed only here, and
            // X-Plane no longer calls the callbacks. (If one is running, the helper leaks it.)
            let _ = unsafe {
                free_unless_in_use(
                    state,
                    |state| state.callbacks.try_borrow_mut().is_err(),
                    "CustomizedAvionics",
                )
            };
        }
    }
}

/// The trampolines to register for a device's input callbacks: one for each callback given, and
/// `None` (null) for the rest.
#[cfg(feature = "xplm440")]
struct InputTrampolines {
    screen_click: xplm_display::XPLMAvionicsMouse_f,
    screen_right_click: xplm_display::XPLMAvionicsMouse_f,
    screen_wheel: xplm_display::XPLMAvionicsMouseWheel_f,
    screen_cursor: xplm_display::XPLMAvionicsCursor_f,
    bezel_click: xplm_display::XPLMAvionicsMouse_f,
    bezel_right_click: xplm_display::XPLMAvionicsMouse_f,
    bezel_wheel: xplm_display::XPLMAvionicsMouseWheel_f,
    bezel_cursor: xplm_display::XPLMAvionicsCursor_f,
    key: xplm_display::XPLMAvionicsKeyboard_f,
    touch: xplmpg::XPLMTouchEvent_f,
}

#[cfg(feature = "xplm440")]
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

/// Run `call` on a device's callbacks with its handle and return its result, or `fallback` if the
/// refcon is null, the handle isn't known yet, the callbacks are already in use (a re-entrant
/// call), or `call` panics. A panic is logged and never unwinds into X-Plane.
#[cfg(feature = "xplm440")]
fn with_callbacks<R>(
    refcon: *mut c_void,
    fallback: R,
    call: impl FnOnce(AvionicsRef, &mut BuiltInCallbacks) -> R,
) -> R {
    if refcon.is_null() {
        return fallback;
    }
    // SAFETY: the refcon is the `AvionicsState` box from `CustomizedAvionics::register`, which
    // lives until the callbacks are unregistered; X-Plane only calls back while they're registered.
    let state = unsafe { &*refcon.cast::<AvionicsState>() };
    let Some(handle) = state.handle.get() else {
        return fallback;
    };
    let Ok(mut callbacks) = state.callbacks.try_borrow_mut() else {
        return fallback;
    };
    catch_panic("avionics", fallback, || call(handle, &mut callbacks))
}

/// A picker for one of a device's click callbacks (screen or bezel, left or right).
#[cfg(feature = "xplm440")]
type PickClick = fn(&mut InputCallbacks) -> Option<&mut ClickCallback>;

/// Shared body of the four click trampolines. Returns 1 to consume the click.
#[cfg(feature = "xplm440")]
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
#[cfg(feature = "xplm440")]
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
#[cfg(feature = "xplm440")]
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

/// The draw trampoline, registered for both the "before" and "after" callbacks; `is_before` says
/// which. Returns whether X-Plane should draw (ignored after X-Plane has drawn).
#[cfg(feature = "xplm440")]
unsafe extern "C" fn draw_trampoline(
    _device: XPLMDeviceID,
    is_before: c_int,
    refcon: *mut c_void,
) -> c_int {
    let draw = BuiltInDrawing::Draw.as_raw();
    with_callbacks(refcon, draw, |handle, callbacks| {
        if is_before != 0 {
            callbacks
                .before
                .as_mut()
                .map_or(draw, |before| before(handle).as_raw())
        } else {
            if let Some(after) = callbacks.after.as_mut() {
                after(handle);
            }
            draw
        }
    })
}

#[cfg(feature = "xplm440")]
unsafe extern "C" fn screen_click_trampoline(
    x: c_int,
    y: c_int,
    status: XPLMMouseStatus,
    refcon: *mut c_void,
) -> c_int {
    handle_click(x, y, status, refcon, |input| input.screen.click.as_mut())
}

#[cfg(feature = "xplm440")]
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

#[cfg(feature = "xplm440")]
unsafe extern "C" fn bezel_click_trampoline(
    x: c_int,
    y: c_int,
    status: XPLMMouseStatus,
    refcon: *mut c_void,
) -> c_int {
    handle_click(x, y, status, refcon, |input| input.bezel.click.as_mut())
}

#[cfg(feature = "xplm440")]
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

#[cfg(feature = "xplm440")]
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

#[cfg(feature = "xplm440")]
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

#[cfg(feature = "xplm440")]
unsafe extern "C" fn screen_cursor_trampoline(
    x: c_int,
    y: c_int,
    refcon: *mut c_void,
) -> XPLMCursorStatus {
    handle_cursor(x, y, refcon, |input| input.screen.cursor.as_mut())
}

#[cfg(feature = "xplm440")]
unsafe extern "C" fn bezel_cursor_trampoline(
    x: c_int,
    y: c_int,
    refcon: *mut c_void,
) -> XPLMCursorStatus {
    handle_cursor(x, y, refcon, |input| input.bezel.cursor.as_mut())
}

/// Returns 1 to consume the key.
#[cfg(feature = "xplm440")]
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

#[cfg(feature = "xplm440")]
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
    fn device_ids_round_trip_through_the_sdk_values() {
        for &device in DeviceId::ALL {
            assert_eq!(DeviceId::from_raw(device.as_raw()), Some(device));
        }
        // The SDK skips 20-23: MCDU 3 is 24.
        assert_eq!(DeviceId::from_raw(20), None);
    }

    #[cfg(feature = "xplm410")]
    #[test]
    fn brightness_is_clamped_and_nan_refused() {
        assert_eq!(clamp_ratio(0.5), Some(0.5));
        assert_eq!(clamp_ratio(-1.0), Some(0.0));
        assert_eq!(clamp_ratio(2.0), Some(1.0));
        assert_eq!(clamp_ratio(f32::NAN), None);
    }

    #[cfg(feature = "xplm410")]
    #[test]
    fn negative_bus_volts_mean_not_bound() {
        assert_eq!(bus_volts_from_raw(-1.0), None);
        assert_eq!(bus_volts_from_raw(0.0), Some(0.0));
        assert_eq!(bus_volts_from_raw(1.0), Some(1.0));
        assert_eq!(bus_volts_from_raw(f32::NAN), None);
    }

    #[cfg(feature = "xplm440")]
    #[test]
    fn before_draw_result_matches_the_sdk() {
        // The header: "return true to let X-Plane draw or false to suppress X-Plane drawing".
        assert_eq!(BuiltInDrawing::Draw.as_raw(), 1);
        assert_eq!(BuiltInDrawing::Suppress.as_raw(), 0);
    }
}
