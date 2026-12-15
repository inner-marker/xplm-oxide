//! Cockpit devices: the `AVIONICS API` section of `XPLMDisplay.h`, plus
//! `XPLMAvionicsSetTouchEventHandler` from `XPLMPanelGraphics.h`.
//!
//! - [`AvionicsRef`] is a handle to a cockpit device, used to control its pop-up window and read
//!   its state. [`AvionicsRef::built_in`] gets one for X-Plane's own devices (the GNS430/530,
//!   G1000, CDUs, Primus and Airbus MCDU) without changing how they behave.
//! - `CustomizedAvionics` draws over (or instead of) a built-in device's screen with Panel
//!   Graphics, and takes its clicks, wheel, cursor, keys and touch zones. Dropping it gives the
//!   device back to X-Plane.
//! - `AvionicsDevice` is a new device the plugin creates, with its own screen, bezel, brightness
//!   and input callbacks. Aircraft show it where their OBJ names its ID; it also has a pop-up
//!   window. Dropping it destroys the device.
//!
//! The `ex22_avionics` example does both: it draws over the G1000 PFD, and creates a device with a
//! bezel, buttons, a touch zone, the mouse wheel and the keyboard.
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
//! # Best practice: create in `plugin_enable`, drop in `plugin_disable`
//!
//! Make `CustomizedAvionics` and `AvionicsDevice` handles in `plugin_enable`, and drop them in
//! `plugin_disable`, not `plugin_start` and `plugin_stop`. X-Plane stops calling a disabled
//! plugin's callbacks but keeps its devices. A device kept while the plugin is disabled stays
//! on screen as a frozen copy of its last picture that doesn't respond to input. Dropping the
//! handles on disable gives built-in devices back to X-Plane and removes created ones. Things
//! that don't show anything, such as fonts, can stay in `plugin_start`.
//!
//! # SDK levels
//!
//! - [`DeviceId`] and [`AvionicsRef::built_in`] work on any X-Plane 12 (XPLM 4.0).
//! - The [`AvionicsRef`] state and pop-up methods require X-Plane 12.1.0 (XPLM 4.1, feature
//!   `xplm410`).
//! - `CustomizedAvionics` and `AvionicsDevice` require X-Plane 12.4.4 (XPLM 4.4, feature
//!   `xplm440`), the first SDK that draws avionics with Panel Graphics.
//!
//! # Examples
//!
//! Customizing a built-in device:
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
//!
//! Creating a device with a bezel, shown in its pop-up window:
//!
//! ```ignore
//! use xplm_oxide::prelude::*;
//!
//! let mut options = DeviceOptions::new("my_plugin_display", "My Display", (400, 300));
//! options.bezel_size = (440, 340);
//! options.screen_offset = (20, 20);
//! let callbacks = DeviceCallbacks::new(|_display| {
//!     // Draw the whole 400 x 300 screen with Panel Graphics.
//! })
//! .draw_bezel(|_display, _light| {
//!     // Draw the 440 x 340 bezel, tinted by `_light` if you like.
//! })
//! .on_screen_click(|_display, x, y, status| {
//!     log!("click at {x}, {y}: {status:?}\n");
//!     true
//! });
//! // Keep the device (e.g. in the plugin struct): dropping it destroys it.
//! let display = AvionicsDevice::create(&options, callbacks)?;
//! display.set_popup_visible(true);
//! ```

#[cfg(feature = "xplm410")]
use core::ffi::c_int;

use xplm_oxide_sys::xplm_display::{self, XPLMAvionicsID};

// The state and pop-up methods need XPLM 4.1.
#[cfg(feature = "xplm410")]
use super::Rect;

// Devices with callbacks need XPLM 4.4 (Panel Graphics content).
#[cfg(feature = "xplm440")]
mod callbacks;
#[cfg(feature = "xplm440")]
pub use callbacks::{
    BezelLight, BrightnessInputs, BuiltInCallbacks, BuiltInDrawing, DeviceCallbacks,
};
#[cfg(feature = "xplm440")]
use {
    super::WindowContentType,
    crate::utils::struct_size,
    crate::xplmwrap_scenery::ObjectRef,
    callbacks::AvionicsState,
    core::ffi::c_void,
    std::{ffi::CString, ops::Deref, ptr::NonNull},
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
    /// A device ID that is empty, longer than 64 bytes, or contains whitespace or a NUL byte.
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
    #[cfg(feature = "xplm440")]
    InvalidId,
    /// A device name that contains a NUL byte, so it can't be passed to X-Plane.
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
    #[cfg(feature = "xplm440")]
    NameContainsNul,
    /// A device screen with no area, or that doesn't fit in the bezel at its offset.
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
    #[cfg(feature = "xplm440")]
    InvalidSize,
    /// X-Plane didn't create the device (`XPLMCreateAvionicsEx` returned no handle), for example
    /// because its ID is already used.
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
    #[cfg(feature = "xplm440")]
    CreateFailed,
    /// The object has no screen for this device: no `ATTR_cockpit_device` with the device's ID
    /// (`XPLMSetObjectAvionics` returned 0).
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
    #[cfg(feature = "xplm440")]
    NoMatchingScreen,
    /// The device is already bound to this object. (Loading the same OBJ file twice gives the
    /// same object, so a second load counts as the same object.)
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
    #[cfg(feature = "xplm440")]
    AlreadyBound,
}

#[cfg(feature = "xplm410")]
impl core::fmt::Display for AvionicsError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidBrightness => f.write_str("a brightness value is NaN"),
            Self::NotPoppedOut => f.write_str("the device's pop-up window isn't popped out"),
            #[cfg(feature = "xplm440")]
            Self::RegisterFailed => f.write_str("X-Plane refused the avionics callbacks"),
            #[cfg(feature = "xplm440")]
            Self::InvalidId => {
                f.write_str("a device ID must be 1 to 64 bytes, without whitespace or NUL bytes")
            }
            #[cfg(feature = "xplm440")]
            Self::NameContainsNul => f.write_str("the device name contains a NUL byte"),
            #[cfg(feature = "xplm440")]
            Self::InvalidSize => {
                f.write_str("the device's screen has no area or doesn't fit in its bezel")
            }
            #[cfg(feature = "xplm440")]
            Self::CreateFailed => f.write_str("X-Plane could not create the device"),
            #[cfg(feature = "xplm440")]
            Self::NoMatchingScreen => {
                f.write_str("the object has no ATTR_cockpit_device screen with the device's ID")
            }
            #[cfg(feature = "xplm440")]
            Self::AlreadyBound => f.write_str("the device is already bound to this object"),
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
    /// release. The handle belongs to this plugin: X-Plane gives the same one every time (and to a
    /// `CustomizedAvionics` of the same device), and it stays valid until the plugin is unloaded,
    /// whatever other plugins do with the device. Other plugins can't use it.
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
    /// setting, according to the SDK header. (In X-Plane 12.4.4, a built-in device the aircraft
    /// doesn't use was seen to read `0.0` whatever had been set.)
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

    /// Show or hide the device's pop-up window (`XPLMSetAvionicsPopupVisible`).
    ///
    /// The SDK has no call to bring a popped-out device back into X-Plane. Hiding the pop-up and
    /// showing it again does: in X-Plane 12.4.4 it comes back inside X-Plane's window.
    ///
    /// Requires X-Plane 12.1.0 (XPLM 4.1, feature `xplm410`).
    pub fn set_popup_visible(&self, visible: bool) {
        // SAFETY: `id` is a live device handle.
        unsafe { xplm_display::XPLMSetAvionicsPopupVisible(self.id, c_int::from(visible)) }
    }

    /// Pop the device's pop-up window out into its own operating-system window
    /// (`XPLMPopOutAvionics`). To bring it back, hide and show it with
    /// [`set_popup_visible`](Self::set_popup_visible).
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
    /// (`XPLMTakeAvionicsKeyboardFocus`). If the pop-up is hidden, nothing happens.
    ///
    /// To give the keyboard back to X-Plane, call `release_avionics_keyboard_focus`;
    /// [`release_keyboard_focus`](super::release_keyboard_focus) only affects plugin windows.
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
    /// While the device is popped out, X-Plane 12.4.4 reports an all-zero rectangle; use
    /// [`geometry_os`](Self::geometry_os) then.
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
    /// This is its place inside X-Plane's window: it doesn't bring a popped-out device back (in
    /// X-Plane 12.4.4). Use [`set_geometry_os`](Self::set_geometry_os) for the popped-out window.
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
// DEVICES WITH CALLBACKS (XPLM 4.4: drawn with Panel Graphics)
// ############################################################

/// The longest device ID X-Plane accepts, in bytes (the header: "maximum 64 characters").
#[cfg(feature = "xplm440")]
const MAX_DEVICE_ID_LEN: usize = 64;

/// How a new [`AvionicsDevice`] is set up (`XPLMCreateAvionics_t`).
///
/// Sizes are in texels, as `(width, height)`. The bezel surrounds the screen in the pop-up window;
/// `screen_offset` places the screen's bottom-left corner in the bezel.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Clone, PartialEq)]
#[cfg(feature = "xplm440")]
pub struct DeviceOptions {
    /// The device's unique ID: the name an OBJ's `ATTR_cockpit_device` uses. At most 64 bytes, no
    /// spaces, and not one X-Plane or another plugin already uses.
    pub id: String,
    /// The name shown in X-Plane's UI.
    pub name: String,
    /// The screen's size.
    pub screen_size: (i32, i32),
    /// The bezel's size, in the pop-up window. At least the screen's size plus its offset.
    pub bezel_size: (i32, i32),
    /// The position of the screen's bottom-left corner in the bezel.
    pub screen_offset: (i32, i32),
    /// Draw the screen only after [`AvionicsRef::needs_drawing`], instead of every frame.
    pub draw_on_demand: bool,
    /// Draw the pop-up's close and pop-out buttons outside the bezel, instead of over it.
    pub window_with_chrome: bool,
    /// How the screen is drawn: Panel Graphics (the default and, for now, the only choice).
    pub content_type: WindowContentType,
}

#[cfg(feature = "xplm440")]
impl DeviceOptions {
    /// Options for a device with just a screen: the bezel is the screen's size, drawn every frame,
    /// with Panel Graphics.
    #[must_use]
    pub fn new(id: &str, name: &str, screen_size: (i32, i32)) -> Self {
        Self {
            id: id.to_owned(),
            name: name.to_owned(),
            screen_size,
            bezel_size: screen_size,
            screen_offset: (0, 0),
            draw_on_demand: false,
            window_with_chrome: false,
            content_type: WindowContentType::PanelGraphics,
        }
    }
}

/// The device ID as a C string, if X-Plane would accept it: not empty, at most 64 bytes, no NUL,
/// and no whitespace (the header forbids spaces; an OBJ attribute can't hold other whitespace
/// either).
#[cfg(feature = "xplm440")]
fn device_id_c_string(id: &str) -> Result<CString, AvionicsError> {
    if id.is_empty() || id.len() > MAX_DEVICE_ID_LEN || id.chars().any(char::is_whitespace) {
        return Err(AvionicsError::InvalidId);
    }
    CString::new(id).map_err(|_| AvionicsError::InvalidId)
}

/// Check the screen has an area and fits in the bezel at its offset.
#[cfg(feature = "xplm440")]
fn check_sizes(options: &DeviceOptions) -> Result<(), AvionicsError> {
    // One axis: a positive screen size, a non-negative offset, and the screen's far edge inside
    // the bezel (without overflowing).
    let fits = |screen: i32, offset: i32, bezel: i32| {
        screen > 0 && offset >= 0 && offset.checked_add(screen).is_some_and(|end| end <= bezel)
    };
    let (screen_width, screen_height) = options.screen_size;
    let (offset_x, offset_y) = options.screen_offset;
    let (bezel_width, bezel_height) = options.bezel_size;
    if fits(screen_width, offset_x, bezel_width) && fits(screen_height, offset_y, bezel_height) {
        Ok(())
    } else {
        Err(AvionicsError::InvalidSize)
    }
}

/// What both owning handles hold: the device's handle, its callback state (the refcon), and
/// whether a touch handler was set.
#[derive(Debug)]
#[cfg(feature = "xplm440")]
struct Registration {
    avionics: AvionicsRef,
    state: *mut AvionicsState,
    touch_handler_set: bool,
}

#[cfg(feature = "xplm440")]
impl Registration {
    /// Finish registering, once X-Plane has returned the device's handle `id` (not null): give the
    /// callbacks the handle, and set the touch handler if there is one.
    ///
    /// # Safety
    ///
    /// `id` is the live handle X-Plane returned for callbacks whose refcon is `state`, a box from
    /// `into_state` that isn't freed before `release`.
    unsafe fn new(
        id: XPLMAvionicsID,
        state: *mut AvionicsState,
        touch: xplmpg::XPLMTouchEvent_f,
    ) -> Self {
        let avionics = AvionicsRef { id };
        // SAFETY: `state` is a live box (caller's guarantee); only shared references are taken.
        unsafe { &*state }.set_handle(avionics);
        let touch_handler_set = touch.is_some();
        if touch_handler_set {
            // SAFETY: `id` is live; the refcon outlives the handler, which `release` removes first.
            unsafe { xplmpg::XPLMAvionicsSetTouchEventHandler(id, touch, state.cast()) }
        }
        Self {
            avionics,
            state,
            touch_handler_set,
        }
    }

    /// Remove the touch handler, run `end` (which stops X-Plane calling the callbacks: unregister
    /// or destroy), then free the callback state. Called once, from the owner's `Drop`.
    fn release(&mut self, end: impl FnOnce(XPLMAvionicsID), owner: &str) {
        let id = self.avionics.id;
        if self.touch_handler_set {
            // The touch handler belongs to the device's handle, not to the registration, so it's
            // removed before its refcon is freed.
            // SAFETY: `id` is still live; a null handler removes it.
            unsafe { xplmpg::XPLMAvionicsSetTouchEventHandler(id, None, core::ptr::null_mut()) }
        }
        end(id);
        if let Some(state) =
            NonNull::new(core::mem::replace(&mut self.state, core::ptr::null_mut()))
        {
            // SAFETY: `state` came from `into_state`, is freed only here (the field is now null),
            // and `end` stopped X-Plane calling its callbacks.
            unsafe { AvionicsState::free(state, owner) }
        }
    }
}

/// Take keyboard focus away from whichever cockpit device's pop-up has it, so keystrokes go to
/// X-Plane again (`XPLMTakeAvionicsKeyboardFocus` with no device).
///
/// [`release_keyboard_focus`](super::release_keyboard_focus) doesn't do this: it only affects
/// plugin windows.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`). The call exists since XPLM 4.1, but
/// passing no device is only documented from SDK 4.4.0, so older X-Plane versions aren't trusted
/// with it.
#[cfg(feature = "xplm440")]
pub fn release_avionics_keyboard_focus() {
    // SAFETY: a null device is documented (SDK 4.4.0-r2) to release the focus.
    unsafe { xplm_display::XPLMTakeAvionicsKeyboardFocus(core::ptr::null_mut()) }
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
/// Create it in `plugin_enable` and drop it in `plugin_disable`, not `plugin_start` and
/// `plugin_stop`. X-Plane stops calling a disabled plugin's callbacks but keeps its devices, so one
/// kept while disabled stays on screen as a frozen copy of its last picture.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug)]
#[cfg(feature = "xplm440")]
pub struct CustomizedAvionics {
    registration: Registration,
}

#[cfg(feature = "xplm440")]
impl CustomizedAvionics {
    /// Register `callbacks` for a built-in device.
    ///
    /// The device needn't be in the current aircraft: the callbacks run whenever X-Plane draws it,
    /// or the user interacts with it. Other plugins can customize the same device; every plugin's
    /// callbacks run. One plugin can customize a device only once at a time.
    ///
    /// # Errors
    ///
    /// [`AvionicsError::RegisterFailed`] if X-Plane refuses the callbacks, for example because
    /// this plugin already has a `CustomizedAvionics` for the device.
    pub fn register(device: DeviceId, callbacks: BuiltInCallbacks) -> Result<Self, AvionicsError> {
        let (trampolines, state) = callbacks.into_state();
        let input = &trampolines.input;
        let mut params = xplm_display::XPLMCustomizeAvionics_t {
            structSize: struct_size::<xplm_display::XPLMCustomizeAvionics_t>(),
            deviceId: device.as_raw(),
            drawCallbackBefore: trampolines.before,
            drawCallbackAfter: trampolines.after,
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
            free_unused_state(state, "CustomizedAvionics");
            return Err(AvionicsError::RegisterFailed);
        }
        // SAFETY: `id` is the handle just returned for `state`, which `Drop` frees via `release`.
        let registration = unsafe { Registration::new(id, state, input.touch) };
        Ok(Self { registration })
    }
}

#[cfg(feature = "xplm440")]
impl Deref for CustomizedAvionics {
    type Target = AvionicsRef;

    fn deref(&self) -> &AvionicsRef {
        &self.registration.avionics
    }
}

#[cfg(feature = "xplm440")]
impl Drop for CustomizedAvionics {
    fn drop(&mut self) {
        self.registration.release(
            // SAFETY: `id` came from `XPLMRegisterAvionicsCallbacksEx` and is unregistered only
            // here.
            |id| unsafe { xplm_display::XPLMUnregisterAvionicsCallbacks(id) },
            "CustomizedAvionics",
        );
    }
}

/// A cockpit device the plugin created (`XPLMCreateAvionicsEx`), drawn with Panel Graphics.
/// Dropping it destroys the device.
///
/// An aircraft shows it on the screens its OBJ marks with `ATTR_cockpit_device` and the device's
/// ID, even if the aircraft was loaded first. It also has a pop-up window, controlled through
/// [`AvionicsRef`], which it derefs to.
///
/// Don't drop it from inside one of its own callbacks. (If that happens, the device is destroyed
/// but its callbacks are leaked rather than freed while in use.) Create, use and drop it on the
/// main thread, for example in the plugin struct; it isn't `Send`.
///
/// Create it in `plugin_enable` and drop it in `plugin_disable`, not `plugin_start` and
/// `plugin_stop`. X-Plane stops calling a disabled plugin's callbacks but keeps its devices, so one
/// kept while disabled stays on screen as a frozen copy of its last picture.
///
/// It can also be shown on objects the plugin loads, for example ones it draws with instances:
/// see [`bind_object`](Self::bind_object).
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug)]
#[cfg(feature = "xplm440")]
pub struct AvionicsDevice {
    registration: Registration,
    /// The objects the device is bound to. The device keeps them loaded while bound: X-Plane
    /// isn't told when an object is unloaded, so a bound object must outlive its binding. They
    /// are dropped (unloaded) after `Drop` destroys the device, which clears its bindings.
    objects: Vec<ObjectRef>,
}

#[cfg(feature = "xplm440")]
impl AvionicsDevice {
    /// Create a device.
    ///
    /// # Errors
    ///
    /// - [`AvionicsError::InvalidId`] if the ID is empty, longer than 64 bytes, or contains
    ///   whitespace or a NUL byte.
    /// - [`AvionicsError::NameContainsNul`] if the name contains a NUL byte.
    /// - [`AvionicsError::InvalidSize`] if the screen has no area, or doesn't fit in the bezel at
    ///   its offset.
    /// - [`AvionicsError::CreateFailed`] if X-Plane doesn't create the device (for example, the ID
    ///   is already used).
    pub fn create(
        options: &DeviceOptions,
        callbacks: DeviceCallbacks,
    ) -> Result<Self, AvionicsError> {
        let device_id = device_id_c_string(&options.id)?;
        let name =
            CString::new(options.name.as_str()).map_err(|_| AvionicsError::NameContainsNul)?;
        check_sizes(options)?;

        let (trampolines, state) = callbacks.into_state();
        let input = &trampolines.input;
        let mut params = xplm_display::XPLMCreateAvionics_t {
            structSize: struct_size::<xplm_display::XPLMCreateAvionics_t>(),
            screenWidth: options.screen_size.0,
            screenHeight: options.screen_size.1,
            bezelWidth: options.bezel_size.0,
            bezelHeight: options.bezel_size.1,
            screenOffsetX: options.screen_offset.0,
            screenOffsetY: options.screen_offset.1,
            drawOnDemand: c_int::from(options.draw_on_demand),
            bezelDrawCallback: trampolines.bezel,
            drawCallback: trampolines.screen,
            bezelClickCallback: input.bezel_click,
            bezelRightClickCallback: input.bezel_right_click,
            bezelScrollCallback: input.bezel_wheel,
            bezelCursorCallback: input.bezel_cursor,
            screenTouchCallback: input.screen_click,
            screenRightTouchCallback: input.screen_right_click,
            screenScrollCallback: input.screen_wheel,
            screenCursorCallback: input.screen_cursor,
            keyboardCallback: input.key,
            brightnessCallback: trampolines.brightness,
            deviceID: device_id.as_ptr(),
            deviceName: name.as_ptr(),
            refcon: state.cast::<c_void>(),
            contentType: options.content_type.as_raw(),
            windowWithChrome: c_int::from(options.window_with_chrome),
            // Browser content isn't wrapped yet.
            browserLoadFinishedFunc: None,
            browserLoadErrorFunc: None,
        };

        // SAFETY: `params` is fully initialised with the size of the struct we compiled against;
        // the ID and name are NUL-terminated and outlive the call (X-Plane copies them).
        let id = unsafe { xplm_display::XPLMCreateAvionicsEx(&raw mut params) };
        if id.is_null() {
            free_unused_state(state, "AvionicsDevice");
            return Err(AvionicsError::CreateFailed);
        }
        // SAFETY: `id` is the device just created for `state`, which `Drop` frees via `release`.
        let registration = unsafe { Registration::new(id, state, input.touch) };
        Ok(Self {
            registration,
            objects: Vec::new(),
        })
    }

    /// Show the device on an object the plugin loaded (`XPLMSetObjectAvionics`), and keep the
    /// object loaded while it's bound.
    ///
    /// The object shows the device on the triangles its OBJ marks with `ATTR_cockpit_device` and
    /// the device's ID; the device's screen replaces their lit texture. The binding belongs to the
    /// object, so every instance of it shows the device. The object's brightness follows the
    /// device's brightness callback, not an aircraft's electrical system. For clicks on the object
    /// to reach the device's screen callbacks, the OBJ also needs `ATTR_manip_device` on the
    /// screen's triangles (see `ex22_avionics`). The cursor over the object comes from the device's
    /// screen cursor callback, not the cursor named in `ATTR_manip_device`.
    ///
    /// The device owns the object from now on (it's listed in
    /// [`bound_objects`](Self::bound_objects)): [`unbind_object`](Self::unbind_object) gives it
    /// back, and dropping the device unloads it, after destroying the device. Create the
    /// object's instances before binding it, or from `bound_objects`.
    ///
    /// # Errors
    ///
    /// The object is given back in the error, with:
    ///
    /// - [`AvionicsError::AlreadyBound`] if the device is already bound to this object (or to
    ///   another load of the same OBJ file, which X-Plane treats as the same object).
    /// - [`AvionicsError::NoMatchingScreen`] if the object has no `ATTR_cockpit_device` screen
    ///   with the device's ID.
    pub fn bind_object(&mut self, object: ObjectRef) -> Result<(), BindObjectError> {
        if self.position_of(&object).is_some() {
            return Err(BindObjectError {
                error: AvionicsError::AlreadyBound,
                object,
            });
        }
        // SAFETY: `object` is a loaded object, kept loaded by `self.objects` while bound; the
        // device is the live one this handle owns.
        let bound = unsafe { xplm_display::XPLMSetObjectAvionics(object.as_raw(), self.as_raw()) };
        if bound == 0 {
            return Err(BindObjectError {
                error: AvionicsError::NoMatchingScreen,
                object,
            });
        }
        self.objects.push(object);
        Ok(())
    }

    /// The objects the device is bound to, in the order they were bound.
    #[must_use]
    pub fn bound_objects(&self) -> &[ObjectRef] {
        &self.objects
    }

    /// Unbind the object at `index` in [`bound_objects`](Self::bound_objects)
    /// (`XPLMClearObjectAvionics`) and give it back; its device screen goes black. Returns `None`
    /// if there's no object at `index`. Later objects move down one place.
    pub fn unbind_object(&mut self, index: usize) -> Option<ObjectRef> {
        if index >= self.objects.len() {
            return None;
        }
        let object = self.objects.remove(index);
        // SAFETY: `object` is still loaded (owned here) and bound to this live device.
        unsafe { xplm_display::XPLMClearObjectAvionics(object.as_raw(), self.as_raw()) }
        Some(object)
    }

    /// Where `object` (or another load of the same file, which has the same handle) is in
    /// `objects`.
    fn position_of(&self, object: &ObjectRef) -> Option<usize> {
        self.objects
            .iter()
            .position(|bound| bound.as_raw() == object.as_raw())
    }

    /// Show the device's pop-up window in a VR floating window, or bring it back
    /// (`XPLMSetAvionicsMappedToVR`). Mapping it to VR un-pops it; popping it out unmaps it.
    ///
    /// Does nothing (X-Plane logs a warning) unless VR is running. Not yet tested in VR (no headset
    /// was available).
    pub fn set_mapped_to_vr(&self, mapped: bool) {
        // SAFETY: `id` is the live device this handle owns.
        unsafe { xplm_display::XPLMSetAvionicsMappedToVR(self.as_raw(), c_int::from(mapped)) }
    }

    /// Whether the device's pop-up window is in a VR floating window (`XPLMIsAvionicsMappedToVR`).
    #[must_use]
    pub fn is_mapped_to_vr(&self) -> bool {
        // SAFETY: `id` is the live device this handle owns.
        unsafe { xplm_display::XPLMIsAvionicsMappedToVR(self.as_raw()) != 0 }
    }
}

#[cfg(feature = "xplm440")]
impl Deref for AvionicsDevice {
    type Target = AvionicsRef;

    fn deref(&self) -> &AvionicsRef {
        &self.registration.avionics
    }
}

#[cfg(feature = "xplm440")]
impl Drop for AvionicsDevice {
    fn drop(&mut self) {
        self.registration.release(
            // SAFETY: `id` came from `XPLMCreateAvionicsEx` and is destroyed only here. Destroying
            // the device also clears its object bindings (the header).
            |id| unsafe { xplm_display::XPLMDestroyAvionics(id) },
            "AvionicsDevice",
        );
    }
}

/// Why [`AvionicsDevice::bind_object`] failed, with the object it was given.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug)]
#[cfg(feature = "xplm440")]
pub struct BindObjectError {
    /// What went wrong: [`AvionicsError::AlreadyBound`] or [`AvionicsError::NoMatchingScreen`].
    pub error: AvionicsError,
    /// The object, given back unbound.
    pub object: ObjectRef,
}

#[cfg(feature = "xplm440")]
impl core::fmt::Display for BindObjectError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "could not bind {}: {}", self.object.path(), self.error)
    }
}

#[cfg(feature = "xplm440")]
impl std::error::Error for BindObjectError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

/// Free callback state X-Plane refused (register or create returned null), so never called.
#[cfg(feature = "xplm440")]
fn free_unused_state(state: *mut AvionicsState, owner: &str) {
    if let Some(state) = NonNull::new(state) {
        // SAFETY: `state` came from `into_state` and X-Plane didn't take it, so nothing calls its
        // callbacks and this is the only pointer to it.
        unsafe { AvionicsState::free(state, owner) }
    }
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
    fn invalid_device_ids_are_refused() {
        assert!(device_id_c_string("xplm_oxide_test").is_ok());
        assert!(device_id_c_string(&"a".repeat(MAX_DEVICE_ID_LEN)).is_ok());
        for id in [
            "",
            "has space",
            "tab\there",
            "nul\0",
            &"a".repeat(MAX_DEVICE_ID_LEN + 1),
        ] {
            assert_eq!(
                device_id_c_string(id),
                Err(AvionicsError::InvalidId),
                "{id:?}"
            );
        }
    }

    #[cfg(feature = "xplm440")]
    #[test]
    fn screen_must_fit_in_the_bezel() {
        let mut options = DeviceOptions::new("test", "Test", (200, 100));
        assert_eq!(check_sizes(&options), Ok(()));

        options.bezel_size = (240, 140);
        options.screen_offset = (20, 20);
        assert_eq!(check_sizes(&options), Ok(()));

        // One texel too far right, a negative offset, no area, and an overflowing offset.
        options.screen_offset = (41, 20);
        assert_eq!(check_sizes(&options), Err(AvionicsError::InvalidSize));
        options.screen_offset = (-1, 0);
        assert_eq!(check_sizes(&options), Err(AvionicsError::InvalidSize));
        options.screen_offset = (0, 0);
        options.screen_size = (0, 100);
        assert_eq!(check_sizes(&options), Err(AvionicsError::InvalidSize));
        options.screen_size = (200, 100);
        options.screen_offset = (i32::MAX, 0);
        assert_eq!(check_sizes(&options), Err(AvionicsError::InvalidSize));
    }
}
