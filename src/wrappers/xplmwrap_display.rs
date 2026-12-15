//! Wrappers for the `XPLMDisplay` C header.
//!
//! So far: `Window`s, screen, monitor and mouse queries, the live modifier keys, key sniffers and
//! hot keys (in the `keys` submodule), and cockpit devices (`AvionicsRef`, `CustomizedAvionics`,
//! `AvionicsDevice`, in the `avionics` submodule); both submodules are re-exported here. Windows and devices are
//! drawn with Panel Graphics, the only `WindowContentType` so far; the legacy OpenGL bridge is not
//! wrapped (see `PROGRESS.md`).
//!
//! Windows and the modifier keys require X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`); the
//! screen, monitor and mouse queries, key sniffers and hot keys work on any X-Plane 12. The
//! avionics calls need different levels; see `AvionicsRef`.
//!
//! The `ex21_windows` example shows window placement, monitors, gravity, resizing limits, a hot key
//! and a key sniffer.
//!
//! Coordinates are in global desktop *boxels*: X grows to the right and Y grows upward, and the
//! origin is not guaranteed to be (0, 0) on multi-monitor setups. The exception is the functions
//! with `_os` in their name (e.g. `WindowRef::geometry_os` for popped-out windows), which use
//! the operating system's pixels; a boxel can be bigger than a pixel when the OS scales the
//! display.
//!
//! # Window example
//!
//! A window is created once, in `plugin_start`, and kept in the plugin struct: dropping the
//! `Window` destroys it. A `Window` may only be used on X-Plane's main thread, and the plugin
//! struct lives on that thread, so it's stored as it is. X-Plane calls its callbacks on the main
//! thread. A callback that needs the plugin struct reaches it with
//! `MyPlugin::with_state`, and must handle `StateError::Busy`: X-Plane may call it while plugin
//! code further up the call stack is already using the plugin.
//!
//! ```ignore
//! use xplm_oxide::prelude::*;
//!
//! #[xplm_plugin(
//!     name = "My Plugin",
//!     signature = "com.example.my-plugin",
//!     description = "Shows a window.",
//! )]
//! #[derive(Default)]
//! pub struct MyPlugin {
//!     /// Keeps the window alive; `None` until `plugin_start` creates it.
//!     window: Option<Window>,
//! }
//!
//! impl Plugin for MyPlugin {
//!     fn plugin_start(&mut self) {
//!         // 1. Create the window once, at start-up.
//!         let options = WindowOptions::new("Hello", Rect::new(100, 400, 400, 200));
//!         let callbacks = WindowCallbacks::new(draw_window).on_mouse_click(on_click);
//!         match Window::create(&options, callbacks) {
//!             Ok(window) => self.window = Some(window),
//!             Err(err) => log!("could not create the window: {err}\n"),
//!         }
//!     }
//!
//!     fn plugin_stop(&mut self) {
//!         // 2. Dropping the window destroys it.
//!         self.window = None;
//!     }
//!
//!     fn plugin_enable(&mut self) {}
//!     fn plugin_disable(&mut self) {}
//!     fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
//! }
//!
//! /// 3. The draw callback: called every frame while the window is visible. Draw with Panel
//! /// Graphics here (see the `xplmwrap_panel_graphics` example). `window` gives the geometry,
//! /// visibility, focus, etc.
//! fn draw_window(window: WindowRef) {
//!     let _local = TransformScope::window_local(window);
//!     // ... drawing ...
//! }
//!
//! /// 4. The left-click callback: `x` and `y` are global boxels. Return `true` to consume the click.
//! fn on_click(_window: WindowRef, x: i32, y: i32, status: MouseStatus) -> bool {
//!     log!("click at {x}, {y}: {status:?}\n");
//!     true
//! }
//! ```
//!
//! # Screen and mouse example
//!
//! These are queries for any main-thread callback: a window callback, a flight loop, a menu or
//! command handler. Here, inside the click callback above, a shift-click is told apart from a plain
//! click:
//!
//! ```ignore
//! fn on_click(_window: WindowRef, x: i32, y: i32, status: MouseStatus) -> bool {
//!     if status == MouseStatus::Down && get_modifier_keys().contains(KeyFlags::SHIFT) {
//!         let screen = get_screen_bounds_global();
//!         let (mouse_x, mouse_y) = get_mouse_location_global();
//!         log!("shift-click at {x}, {y}; mouse {mouse_x}, {mouse_y} on a desktop of {screen:?}\n");
//!     }
//!     true
//! }
//! ```

use core::ffi::{c_char, c_int, c_void};

use xplm_oxide_sys::xplm_display;

mod avionics;
mod keys;
pub use avionics::*;
pub use keys::*;

// Used only by windows, which need XPLM 4.4.
#[cfg(feature = "xplm440")]
use {
    crate::utils::struct_size,
    crate::wrappers::xplmwrap_defs::{CursorStatus, KeyFlags, MouseStatus, VirtualKey},
    std::{cell::RefCell, ffi::CString, ops::Deref, ptr::NonNull},
    xplm_oxide_sys::xplm_defs::{XPLMCursorStatus, XPLMKeyFlags, XPLMMouseStatus},
    xplm_oxide_sys::{xplm_display::XPLMWindowID, xplm_panel_graphics as xplmpg},
};

raw_enum! {
    /// Which layer a window is drawn in (`XPLMWindowLayer`). Later layers draw over earlier ones.
    pub enum WindowLayer: xplm_display::XPLMWindowLayer {
        /// Drawn over the 3-D world but under X-Plane's own floating windows.
        FlightOverlay = xplm_display::xplm_WindowLayerFlightOverlay.cast_signed(),
        /// The layer for ordinary floating windows, like X-Plane's own.
        FloatingWindows = xplm_display::xplm_WindowLayerFloatingWindows.cast_signed(),
        /// Modal windows, drawn over floating windows; they block input to lower layers.
        Modal = xplm_display::xplm_WindowLayerModal.cast_signed(),
        /// Notifications, drawn over everything.
        GrowlNotifications = xplm_display::xplm_WindowLayerGrowlNotifications.cast_signed(),
    }
}

raw_enum! {
    /// The frame X-Plane draws around a window (`XPLMWindowDecoration`).
    pub enum WindowDecoration: xplm_display::XPLMWindowDecoration {
        /// No frame; the window is just its content, and clicks outside it pass through.
        None = xplm_display::xplm_WindowDecorationNone.cast_signed(),
        /// X-Plane's standard floating-window frame, with a title bar and close button.
        RoundRectangle = xplm_display::xplm_WindowDecorationRoundRectangle.cast_signed(),
        /// The plugin draws its own frame; X-Plane doesn't let the user resize it.
        SelfDecorated = xplm_display::xplm_WindowDecorationSelfDecorated.cast_signed(),
        /// The plugin draws its own frame, and X-Plane lets the user resize it.
        SelfDecoratedResizable = xplm_display::xplm_WindowDecorationSelfDecoratedResizable.cast_signed(),
    }
}

raw_enum! {
    /// How X-Plane positions a window (`XPLMWindowPositioningMode`).
    pub enum WindowPositioningMode: xplm_display::XPLMWindowPositioningMode {
        /// The window stays where it is put; the user can move it.
        Free = xplm_display::xplm_WindowPositionFree.cast_signed(),
        /// Kept centred on a monitor.
        CenterOnMonitor = xplm_display::xplm_WindowCenterOnMonitor.cast_signed(),
        /// Fills one monitor.
        FullScreenOnMonitor = xplm_display::xplm_WindowFullScreenOnMonitor.cast_signed(),
        /// Fills every monitor.
        FullScreenOnAllMonitors = xplm_display::xplm_WindowFullScreenOnAllMonitors.cast_signed(),
        /// In its own operating-system window, outside the X-Plane window.
        PopOut = xplm_display::xplm_WindowPopOut.cast_signed(),
        /// In virtual reality, when VR is enabled.
        VR = xplm_display::xplm_WindowVR.cast_signed(),
    }
}

// Window content types are new in XPLM 4.4.
#[cfg(feature = "xplm440")]
raw_enum! {
    /// How a window's content is drawn (`XPLMWindowContentType`). Set in
    /// [`WindowOptions::content_type`]; the default is [`PanelGraphics`](Self::PanelGraphics).
    ///
    /// Only Panel Graphics is supported for now. The SDK also has the legacy OpenGL bridge (not
    /// planned, see `PROGRESS.md`) and browser (CEF) content, which needs its own wrappers first.
    /// This enum is `#[non_exhaustive]`, so they can be added later without breaking `match`es.
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
    #[non_exhaustive]
    pub enum WindowContentType: xplm_display::XPLMWindowContentType {
        /// Drawn by the plugin's draw callback with Panel Graphics
        /// (`xplm_WindowContentTypePanelGraphics`).
        PanelGraphics = xplm_display::xplm_WindowContentTypePanelGraphics.cast_signed(),
    }
}

/// A rectangle in global desktop boxels, as used for screen bounds and window geometry.
///
/// Y grows upward, so `top` is normally greater than `bottom`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rect {
    /// Left edge.
    pub left: i32,
    /// Top edge.
    pub top: i32,
    /// Right edge.
    pub right: i32,
    /// Bottom edge.
    pub bottom: i32,
}

impl Rect {
    /// A rectangle from its edges, in the SDK's left, top, right, bottom order.
    #[must_use]
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// `right - left`, or `None` if that overflows `i32`.
    #[must_use]
    pub const fn width(&self) -> Option<i32> {
        self.right.checked_sub(self.left)
    }

    /// `top - bottom`, or `None` if that overflows `i32`.
    #[must_use]
    pub const fn height(&self) -> Option<i32> {
        self.top.checked_sub(self.bottom)
    }

    /// Whether the rectangle has no area: zero or negative width or height.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.right <= self.left || self.top <= self.bottom
    }

    /// Whether a point is inside the rectangle, edges included.
    #[must_use]
    pub const fn contains(&self, x: i32, y: i32) -> bool {
        self.left <= x && x <= self.right && self.bottom <= y && y <= self.top
    }
}

/// The bounds of X-Plane's global desktop, in boxels.
///
/// This covers every full-screen X-Plane window, including any wasted space between monitors, but
/// not popped-out windows. The origin isn't necessarily (0, 0). Call from the main thread only.
#[must_use]
pub fn get_screen_bounds_global() -> Rect {
    let mut bounds = Rect::default();
    // SAFETY: the four pointers point at live, writable `c_int`s for the duration of the call.
    unsafe {
        xplm_display::XPLMGetScreenBoundsGlobal(
            &raw mut bounds.left,
            &raw mut bounds.top,
            &raw mut bounds.right,
            &raw mut bounds.bottom,
        );
    }
    bounds
}

/// The mouse position in global desktop boxels, as `(x, y)`.
///
/// Unlike the legacy `XPLMGetMouseLocation`, this follows the mouse onto secondary monitors and
/// popped-out windows. Call from the main thread only.
#[must_use]
pub fn get_mouse_location_global() -> (i32, i32) {
    let (mut x, mut y): (c_int, c_int) = (0, 0);
    // SAFETY: both pointers point at live, writable `c_int`s for the duration of the call.
    unsafe {
        xplm_display::XPLMGetMouseLocationGlobal(&raw mut x, &raw mut y);
    }
    (x, y)
}

/// The size of X-Plane's main window, as `(width, height)` in pixels.
///
/// This knows only about the main window. For multi-monitor setups and window placement, use
/// [`get_screen_bounds_global`] and [`monitors_global`] instead. Call from the main thread only.
#[must_use]
pub fn get_screen_size() -> (i32, i32) {
    let (mut width, mut height): (c_int, c_int) = (0, 0);
    // SAFETY: both pointers point at live, writable `c_int`s for the duration of the call.
    unsafe {
        xplm_display::XPLMGetScreenSize(&raw mut width, &raw mut height);
    }
    (width, height)
}

/// One monitor, from [`monitors_global`] or [`monitors_os`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Monitor {
    /// X-Plane's index for the monitor: the same in both lists, and the one
    /// `WindowRef::set_positioning_mode` takes.
    pub index: i32,
    /// The monitor's bounds: boxels in X-Plane's global desktop from [`monitors_global`], OS
    /// pixels from [`monitors_os`].
    pub bounds: Rect,
}

/// The monitors X-Plane is running full screen on, with their bounds in X-Plane's global desktop
/// (boxels, the coordinates windows use).
///
/// A monitor without a full-screen X-Plane window isn't listed, so this is empty when X-Plane runs
/// in a window. Call from the main thread only.
#[must_use]
pub fn monitors_global() -> Vec<Monitor> {
    let mut monitors = Vec::new();
    // SAFETY: X-Plane calls the trampoline synchronously, once per monitor, before returning; the
    // refcon is `monitors`, which outlives the call and isn't otherwise used meanwhile.
    unsafe {
        xplm_display::XPLMGetAllMonitorBoundsGlobal(
            Some(receive_monitor),
            (&raw mut monitors).cast::<c_void>(),
        );
    }
    monitors
}

/// Every monitor the operating system knows about, with its bounds in OS pixels, including
/// monitors with no X-Plane window on them.
///
/// The indexes match [`monitors_global`]'s, but the coordinates don't: the OS desktop may be laid
/// out differently, and a boxel can be bigger than a pixel when the OS scales the display. Call
/// from the main thread only.
#[must_use]
pub fn monitors_os() -> Vec<Monitor> {
    let mut monitors = Vec::new();
    // SAFETY: as in `monitors_global`.
    unsafe {
        xplm_display::XPLMGetAllMonitorBoundsOS(
            Some(receive_monitor),
            (&raw mut monitors).cast::<c_void>(),
        );
    }
    monitors
}

/// Collects one monitor for [`monitors_global`] and [`monitors_os`] (both SDK callback types have
/// the same signature). `refcon` is the `Vec<Monitor>` being filled.
unsafe extern "C" fn receive_monitor(
    index: c_int,
    left: c_int,
    top: c_int,
    right: c_int,
    bottom: c_int,
    refcon: *mut c_void,
) {
    // SAFETY: the refcon is the `Vec<Monitor>` the caller is waiting on (see `monitors_global`);
    // no other reference to it exists during the call.
    let Some(monitors) = (unsafe { refcon.cast::<Vec<Monitor>>().as_mut() }) else {
        return;
    };
    let monitor = Monitor {
        index,
        bounds: Rect::new(left, top, right, bottom),
    };
    crate::utils::catch_panic("monitor bounds", (), || monitors.push(monitor));
}

/// The modifier keys held down right now.
///
/// Only `SHIFT`, `OPTION`, `CONTROL` and `CAPS_LOCK` are ever set; `UP` and `DOWN` describe key
/// events and are never returned. On macOS, Command is reported as `CONTROL`. Useful for
/// modifier-sensitive clicks (e.g. shift-click). Call from the main thread only.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[must_use]
#[cfg(feature = "xplm440")]
pub fn get_modifier_keys() -> KeyFlags {
    // SAFETY: takes no arguments and returns a plain integer.
    KeyFlags::from(unsafe { xplm_display::XPLMGetModifierKeys() })
}

// ############################################################
// WINDOWS
// ############################################################

/// An error from creating or changing a [`Window`].
///
/// This enum is `#[non_exhaustive]`: new window calls may add variants, so a `match` needs a
/// `_` arm.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[cfg(feature = "xplm440")]
pub enum WindowError {
    /// The title contains a NUL byte, so it can't be passed to X-Plane.
    TitleContainsNul,
    /// `XPLMCreateWindowEx` returned no window.
    CreateFailed,
    /// The call needs a popped-out window ([`WindowPositioningMode::PopOut`]), and this one isn't.
    NotPoppedOut,
    /// The call needs a window in VR ([`WindowPositioningMode::VR`]), and this one isn't.
    NotInVr,
    /// A [`WindowGravity`] value is NaN.
    InvalidGravity,
    /// Resizing limits with a negative size, or a minimum bigger than its maximum.
    InvalidLimits,
}

#[cfg(feature = "xplm440")]
impl core::fmt::Display for WindowError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TitleContainsNul => f.write_str("window title contains a NUL byte"),
            Self::CreateFailed => f.write_str("X-Plane could not create the window"),
            Self::NotPoppedOut => f.write_str("the window isn't popped out"),
            Self::NotInVr => f.write_str("the window isn't in VR"),
            Self::InvalidGravity => f.write_str("a window gravity value is NaN"),
            Self::InvalidLimits => f.write_str(
                "resizing limits must not be negative, and each minimum must not exceed its maximum",
            ),
        }
    }
}

#[cfg(feature = "xplm440")]
impl std::error::Error for WindowError {}

/// How a [`Window`] starts out.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg(feature = "xplm440")]
pub struct WindowOptions {
    /// Title, shown in the title bar of decorated windows.
    pub title: String,
    /// Position and size, in global desktop boxels.
    pub geometry: Rect,
    /// Whether the window is shown straight away.
    pub visible: bool,
    /// Which layer the window is drawn in.
    pub layer: WindowLayer,
    /// The frame around the window.
    pub decoration: WindowDecoration,
    /// How the window's content is drawn.
    pub content_type: WindowContentType,
}

#[cfg(feature = "xplm440")]
impl WindowOptions {
    /// A visible floating window with X-Plane's standard frame, drawn with Panel Graphics.
    #[must_use]
    pub fn new(title: &str, geometry: Rect) -> Self {
        Self {
            title: title.to_owned(),
            geometry,
            visible: true,
            layer: WindowLayer::FloatingWindows,
            decoration: WindowDecoration::RoundRectangle,
            content_type: WindowContentType::PanelGraphics,
        }
    }
}

/// How a window's edges follow X-Plane's window when that is resized (`XPLMSetWindowGravity`).
///
/// Each value is from `0.0` to `1.0`. For `left` and `right`, `0.0` keeps the edge at the same
/// distance from the left of X-Plane's window, `1.0` from the right, and `0.5` keeps it centred.
/// For `top` and `bottom`, `1.0` follows the top and `0.0` the bottom. When both edges of a pair
/// follow the same side, the window keeps its size; when they follow opposite sides, it stretches.
///
/// Set with [`WindowRef::set_gravity`]. Values outside `0.0`–`1.0` are clamped.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg(feature = "xplm440")]
pub struct WindowGravity {
    /// Which side of X-Plane's window the left edge follows: `0.0` left, `1.0` right.
    pub left: f32,
    /// Which side of X-Plane's window the top edge follows: `0.0` bottom, `1.0` top.
    pub top: f32,
    /// Which side of X-Plane's window the right edge follows: `0.0` left, `1.0` right.
    pub right: f32,
    /// Which side of X-Plane's window the bottom edge follows: `0.0` bottom, `1.0` top.
    pub bottom: f32,
}

#[cfg(feature = "xplm440")]
impl WindowGravity {
    /// Stays in place relative to the top left, at the same size. X-Plane's default.
    pub const TOP_LEFT: Self = Self::new(0.0, 1.0, 0.0, 1.0);
    /// Stays in place relative to the top right, at the same size.
    pub const TOP_RIGHT: Self = Self::new(1.0, 1.0, 1.0, 1.0);
    /// Stays centred, at the same size.
    pub const CENTRED: Self = Self::new(0.5, 0.5, 0.5, 0.5);
    /// Sticks to the top at the same height, and stretches to keep its distance from both sides.
    pub const TOP_FULL_WIDTH: Self = Self::new(0.0, 1.0, 1.0, 1.0);

    /// A gravity from its four values, in the SDK's left, top, right, bottom order.
    #[must_use]
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// The gravity with every value clamped to `0.0`–`1.0`, or `None` if any is NaN.
    fn clamped(self) -> Option<Self> {
        let values = [self.left, self.top, self.right, self.bottom];
        if values.iter().any(|value| value.is_nan()) {
            return None;
        }
        let [left, top, right, bottom] = values.map(|value| value.clamp(0.0, 1.0));
        Some(Self::new(left, top, right, bottom))
    }
}

#[cfg(feature = "xplm440")]
impl Default for WindowGravity {
    /// [`WindowGravity::TOP_LEFT`], X-Plane's default.
    fn default() -> Self {
        Self::TOP_LEFT
    }
}

/// Check resizing limits, given as `(width, height)` in boxels: no negative sizes, and each
/// minimum no bigger than its maximum.
#[cfg(feature = "xplm440")]
fn check_resizing_limits(min: (i32, i32), max: (i32, i32)) -> Result<(), WindowError> {
    let (min_width, min_height) = min;
    let (max_width, max_height) = max;
    let valid =
        min_width >= 0 && min_height >= 0 && min_width <= max_width && min_height <= max_height;
    if valid {
        Ok(())
    } else {
        Err(WindowError::InvalidLimits)
    }
}

/// A key press, or the loss of keyboard focus, passed to the key callback of a window or an
/// avionics device.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(feature = "xplm440")]
pub struct KeyEvent {
    /// The character typed, as a byte (ASCII or one of the `ASCII_*` control codes).
    pub key: u8,
    /// Modifiers, plus `DOWN` or `UP` for the key's phase.
    pub flags: KeyFlags,
    /// The physical key, or `None` for a code the SDK doesn't define.
    pub virtual_key: Option<VirtualKey>,
    /// `true` when the window or device is losing keyboard focus; then the other fields carry no
    /// key.
    pub losing_focus: bool,
}

/// A mouse wheel event, passed to the wheel callback of a window or an avionics device.
///
/// The position is in the callback's coordinates: global desktop boxels for a window, texels of the
/// screen or bezel for an avionics device.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(feature = "xplm440")]
pub struct MouseWheel {
    /// Mouse position (see the type's docs for the units).
    pub x: i32,
    /// Mouse position (see the type's docs for the units).
    pub y: i32,
    /// Which wheel: `0` is vertical, `1` is horizontal.
    pub wheel: i32,
    /// How far it turned, in clicks; positive is up (or right).
    pub clicks: i32,
}

#[cfg(feature = "xplm440")]
type DrawCallback = Box<dyn FnMut(WindowRef)>;
#[cfg(feature = "xplm440")]
type ClickCallback = Box<dyn FnMut(WindowRef, i32, i32, MouseStatus) -> bool>;
#[cfg(feature = "xplm440")]
type CursorCallback = Box<dyn FnMut(WindowRef, i32, i32) -> CursorStatus>;
#[cfg(feature = "xplm440")]
type WheelCallback = Box<dyn FnMut(WindowRef, MouseWheel) -> bool>;
#[cfg(feature = "xplm440")]
type KeyCallback = Box<dyn FnMut(WindowRef, KeyEvent)>;
#[cfg(feature = "xplm440")]
type TouchCallback = Box<dyn FnMut(TouchEvent)>;

/// A mouse event on a touch zone that was accumulated with an identifier
/// ([`TouchAction::Identifier`](crate::wrappers::xplmwrap_panel_graphics::TouchAction)).
///
/// `x` and `y` are in the coordinates in force when the zone was declared, so they compare directly
/// with the numbers the zone was drawn with. The coordinate system is fixed when a gesture begins.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(feature = "xplm440")]
pub struct TouchEvent {
    /// The identifier of the zone that was touched.
    pub identifier: i32,
    /// Whether this is a press, drag or release.
    pub status: MouseStatus,
    /// Current position, in the zone's coordinates.
    pub x: i32,
    /// Current position, in the zone's coordinates.
    pub y: i32,
    /// Distance moved since the press (scaled, never translated).
    pub dx: i32,
    /// Distance moved since the press (scaled, never translated).
    pub dy: i32,
    /// The mouse button: `0` is left, `1` is right.
    pub button: i32,
}

/// The closures X-Plane calls for a [`Window`]: a required draw callback, plus optional input
/// callbacks added with the `on_*` methods.
///
/// A window without a click or wheel callback lets those events pass through to whatever is
/// underneath (unless its decoration stops them), and one without a cursor callback gets the
/// default cursor.
///
/// Callbacks run on the main thread. A panic inside one is caught and logged, and the event is
/// treated as not handled. A callback that X-Plane calls while another callback of the same window
/// is still running (e.g. from a call it makes) is skipped.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[cfg(feature = "xplm440")]
pub struct WindowCallbacks {
    draw: DrawCallback,
    mouse_click: Option<ClickCallback>,
    right_click: Option<ClickCallback>,
    cursor: Option<CursorCallback>,
    mouse_wheel: Option<WheelCallback>,
    key: Option<KeyCallback>,
    touch: Option<TouchCallback>,
}

#[cfg(feature = "xplm440")]
impl WindowCallbacks {
    /// Callbacks with just a draw callback, called every frame the window is visible. Draw with
    /// Panel Graphics.
    #[must_use]
    pub fn new(draw: impl FnMut(WindowRef) + 'static) -> Self {
        Self {
            draw: Box::new(draw),
            mouse_click: None,
            right_click: None,
            cursor: None,
            mouse_wheel: None,
            key: None,
            touch: None,
        }
    }

    /// Handle left clicks: `(window, x, y, status)`, in global boxels. Return `true` to consume the
    /// click, `false` to pass it through.
    #[must_use]
    pub fn on_mouse_click(
        mut self,
        callback: impl FnMut(WindowRef, i32, i32, MouseStatus) -> bool + 'static,
    ) -> Self {
        self.mouse_click = Some(Box::new(callback));
        self
    }

    /// Handle right clicks, like [`on_mouse_click`](Self::on_mouse_click).
    #[must_use]
    pub fn on_right_click(
        mut self,
        callback: impl FnMut(WindowRef, i32, i32, MouseStatus) -> bool + 'static,
    ) -> Self {
        self.right_click = Some(Box::new(callback));
        self
    }

    /// Choose the cursor while the mouse is over the window: `(window, x, y)`, in global boxels.
    #[must_use]
    pub fn on_cursor(
        mut self,
        callback: impl FnMut(WindowRef, i32, i32) -> CursorStatus + 'static,
    ) -> Self {
        self.cursor = Some(Box::new(callback));
        self
    }

    /// Handle the mouse wheel. Return `true` to consume the event.
    #[must_use]
    pub fn on_mouse_wheel(
        mut self,
        callback: impl FnMut(WindowRef, MouseWheel) -> bool + 'static,
    ) -> Self {
        self.mouse_wheel = Some(Box::new(callback));
        self
    }

    /// Handle touch events for zones this window's draw callback declared with
    /// `TouchAction::Identifier` (`XPLMWindowSetTouchEventHandler`).
    #[must_use]
    pub fn on_touch(mut self, callback: impl FnMut(TouchEvent) + 'static) -> Self {
        self.touch = Some(Box::new(callback));
        self
    }

    /// Handle key presses while the window has keyboard focus, and the loss of focus.
    #[must_use]
    pub fn on_key(mut self, callback: impl FnMut(WindowRef, KeyEvent) + 'static) -> Self {
        self.key = Some(Box::new(callback));
        self
    }
}

/// A non-owning handle to a window, used to query and change it.
///
/// Callbacks receive one, since they can't reach the owning [`Window`]. [`Window`] derefs to it.
/// Use it only while the window exists. Call its methods from the main thread only.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg(feature = "xplm440")]
pub struct WindowRef {
    id: XPLMWindowID,
}

#[cfg(feature = "xplm440")]
impl WindowRef {
    /// A handle for a window ID X-Plane returned (e.g. a widget tree's window). The caller makes
    /// sure the window exists while the handle is used.
    pub(crate) fn from_raw(id: XPLMWindowID) -> Self {
        Self { id }
    }

    /// The raw `XPLMWindowID`.
    #[must_use]
    pub fn as_raw(&self) -> XPLMWindowID {
        self.id
    }

    /// Position and size, in global desktop boxels.
    #[must_use]
    pub fn geometry(&self) -> Rect {
        let mut rect = Rect::default();
        // SAFETY: `id` is a live window; the four pointers point at writable `c_int`s.
        unsafe {
            xplm_display::XPLMGetWindowGeometry(
                self.id,
                &raw mut rect.left,
                &raw mut rect.top,
                &raw mut rect.right,
                &raw mut rect.bottom,
            );
        }
        rect
    }

    /// Move and resize the window, in global desktop boxels.
    pub fn set_geometry(&self, rect: Rect) {
        // SAFETY: `id` is a live window; the arguments are plain integers.
        unsafe {
            xplm_display::XPLMSetWindowGeometry(
                self.id,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
            );
        }
    }

    /// Whether the window is shown.
    #[must_use]
    pub fn is_visible(&self) -> bool {
        // SAFETY: `id` is a live window.
        unsafe { xplm_display::XPLMGetWindowIsVisible(self.id) != 0 }
    }

    /// Show or hide the window.
    pub fn set_visible(&self, visible: bool) {
        // SAFETY: `id` is a live window.
        unsafe { xplm_display::XPLMSetWindowIsVisible(self.id, c_int::from(visible)) }
    }

    /// Change the title.
    ///
    /// # Errors
    ///
    /// [`WindowError::TitleContainsNul`] if `title` contains a NUL byte.
    pub fn set_title(&self, title: &str) -> Result<(), WindowError> {
        let title = CString::new(title).map_err(|_| WindowError::TitleContainsNul)?;
        // SAFETY: `id` is a live window; `title` is NUL-terminated and outlives the call.
        unsafe { xplm_display::XPLMSetWindowTitle(self.id, title.as_ptr()) }
        Ok(())
    }

    /// Set how X-Plane positions the window. `monitor` is a monitor index for the modes that
    /// apply to one monitor; `None` means X-Plane's main monitor.
    pub fn set_positioning_mode(&self, mode: WindowPositioningMode, monitor: Option<i32>) {
        // SAFETY: `id` is a live window; the arguments are plain integers.
        unsafe {
            xplm_display::XPLMSetWindowPositioningMode(
                self.id,
                mode.as_raw(),
                monitor.unwrap_or(-1),
            );
        }
    }

    /// Whether the window is popped out into its own operating-system window, which is the case
    /// exactly when its positioning mode is [`WindowPositioningMode::PopOut`].
    #[must_use]
    pub fn is_popped_out(&self) -> bool {
        // SAFETY: `id` is a live window.
        unsafe { xplm_display::XPLMWindowIsPoppedOut(self.id) != 0 }
    }

    /// Whether the window is in the VR headset, which is the case exactly when its positioning
    /// mode is [`WindowPositioningMode::VR`].
    ///
    /// Not yet tested in VR (no headset was available); only the not-in-VR case has been run.
    #[must_use]
    pub fn is_in_vr(&self) -> bool {
        // SAFETY: `id` is a live window.
        unsafe { xplm_display::XPLMWindowIsInVR(self.id) != 0 }
    }

    /// Position and size of a popped-out window, in **operating-system pixels** (not boxels), or
    /// `None` if the window isn't popped out.
    #[must_use]
    pub fn geometry_os(&self) -> Option<Rect> {
        // The SDK leaves this check to the caller.
        if !self.is_popped_out() {
            return None;
        }
        let mut rect = Rect::default();
        // SAFETY: `id` is a live window; the four pointers point at writable `c_int`s.
        unsafe {
            xplm_display::XPLMGetWindowGeometryOS(
                self.id,
                &raw mut rect.left,
                &raw mut rect.top,
                &raw mut rect.right,
                &raw mut rect.bottom,
            );
        }
        Some(rect)
    }

    /// Move and resize a popped-out window, in **operating-system pixels** (not boxels).
    ///
    /// Make sure a monitor exists at those coordinates: X-Plane doesn't check.
    ///
    /// # Errors
    ///
    /// [`WindowError::NotPoppedOut`] if the window isn't popped out. (For a floating window, use
    /// [`set_geometry`](Self::set_geometry).)
    pub fn set_geometry_os(&self, rect: Rect) -> Result<(), WindowError> {
        // The SDK leaves this check to the caller.
        if !self.is_popped_out() {
            return Err(WindowError::NotPoppedOut);
        }
        // SAFETY: `id` is a live window; the arguments are plain integers.
        unsafe {
            xplm_display::XPLMSetWindowGeometryOS(
                self.id,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
            );
        }
        Ok(())
    }

    /// Size of a window in VR, as `(width, height)` in boxels, or `None` if the window isn't in VR.
    ///
    /// Not yet tested in VR (no headset was available); only the not-in-VR case has been run.
    #[must_use]
    pub fn vr_size(&self) -> Option<(i32, i32)> {
        // The SDK leaves this check to the caller.
        if !self.is_in_vr() {
            return None;
        }
        let (mut width, mut height): (c_int, c_int) = (0, 0);
        // SAFETY: `id` is a live window; both pointers point at writable `c_int`s.
        unsafe { xplm_display::XPLMGetWindowGeometryVR(self.id, &raw mut width, &raw mut height) }
        Some((width, height))
    }

    /// Resize a window in VR, in boxels.
    ///
    /// Not yet tested in VR (no headset was available); only the not-in-VR case has been run.
    ///
    /// # Errors
    ///
    /// [`WindowError::NotInVr`] if the window isn't in VR.
    pub fn set_vr_size(&self, width: i32, height: i32) -> Result<(), WindowError> {
        // The SDK leaves this check to the caller.
        if !self.is_in_vr() {
            return Err(WindowError::NotInVr);
        }
        // SAFETY: `id` is a live window; the arguments are plain integers.
        unsafe { xplm_display::XPLMSetWindowGeometryVR(self.id, width, height) }
        Ok(())
    }

    /// Set how the window's edges follow X-Plane's window when it's resized. Values outside
    /// `0.0`–`1.0` are clamped.
    ///
    /// # Errors
    ///
    /// [`WindowError::InvalidGravity`] if a value is NaN.
    pub fn set_gravity(&self, gravity: WindowGravity) -> Result<(), WindowError> {
        let gravity = gravity.clamped().ok_or(WindowError::InvalidGravity)?;
        // SAFETY: `id` is a live window; the arguments are plain floats.
        unsafe {
            xplm_display::XPLMSetWindowGravity(
                self.id,
                gravity.left,
                gravity.top,
                gravity.right,
                gravity.bottom,
            );
        }
        Ok(())
    }

    /// Set the smallest and largest size the window can be resized to, each as `(width, height)`
    /// in boxels. The sizes are of the window's content, not counting X-Plane's frame.
    ///
    /// # Errors
    ///
    /// [`WindowError::InvalidLimits`] if a size is negative, or a minimum is bigger than its
    /// maximum.
    pub fn set_resizing_limits(&self, min: (i32, i32), max: (i32, i32)) -> Result<(), WindowError> {
        check_resizing_limits(min, max)?;
        // SAFETY: `id` is a live window; the arguments are plain integers.
        unsafe { xplm_display::XPLMSetWindowResizingLimits(self.id, min.0, min.1, max.0, max.1) }
        Ok(())
    }

    /// Send keyboard input to this window's key callback.
    pub fn take_keyboard_focus(&self) {
        // SAFETY: `id` is a live window.
        unsafe { xplm_display::XPLMTakeKeyboardFocus(self.id) }
    }

    /// Whether this window has keyboard focus.
    #[must_use]
    pub fn has_keyboard_focus(&self) -> bool {
        // SAFETY: `id` is a live window.
        unsafe { xplm_display::XPLMHasKeyboardFocus(self.id) != 0 }
    }

    /// Bring the window to the front of its layer. Only for this plugin's own windows: X-Plane
    /// reports an error for another plugin's window and does nothing.
    pub fn bring_to_front(&self) {
        // SAFETY: `id` is a live window.
        unsafe { xplm_display::XPLMBringWindowToFront(self.id) }
    }

    /// Whether the window is in front of the others in its layer.
    #[must_use]
    pub fn is_in_front(&self) -> bool {
        // SAFETY: `id` is a live window.
        unsafe { xplm_display::XPLMIsWindowInFront(self.id) != 0 }
    }
}

/// Give keyboard focus back to X-Plane, from whichever plugin window has it.
///
/// This doesn't release a cockpit device's pop-up: use `release_avionics_keyboard_focus` (XPLM
/// 4.4, feature `xplm440`) for that.
pub fn release_keyboard_focus() {
    // SAFETY: a null window ID is documented to return focus to X-Plane.
    unsafe { xplm_display::XPLMTakeKeyboardFocus(core::ptr::null_mut()) }
}

/// A window (`XPLMCreateWindowEx`), drawn as set in [`WindowOptions::content_type`] (Panel Graphics
/// by default). Dropping it destroys the window.
///
/// Don't drop a `Window` from inside one of its own callbacks. (If that happens, the window is
/// destroyed but its callbacks are leaked rather than freed while in use.) Create, use and drop it
/// on the main thread, for example in the plugin struct, which lives there. A `Window` isn't
/// `Send`, so the compiler stops it reaching another thread.
///
/// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`).
#[derive(Debug)]
#[cfg(feature = "xplm440")]
pub struct Window {
    window: WindowRef,
    callbacks: *mut RefCell<WindowCallbacks>,
}

#[cfg(feature = "xplm440")]
impl Window {
    /// Create a window.
    ///
    /// # Errors
    ///
    /// - [`WindowError::TitleContainsNul`] if the title contains a NUL byte.
    /// - [`WindowError::CreateFailed`] if X-Plane doesn't create the window.
    pub fn create(
        options: &WindowOptions,
        callbacks: WindowCallbacks,
    ) -> Result<Self, WindowError> {
        let title =
            CString::new(options.title.as_str()).map_err(|_| WindowError::TitleContainsNul)?;

        // Only register the trampolines for callbacks that exist, so X-Plane passes other events
        // through to whatever is under the window.
        let mouse_click: xplm_display::XPLMHandleMouseClick_f = callbacks
            .mouse_click
            .is_some()
            .then_some(mouse_click_trampoline);
        let right_click: xplm_display::XPLMHandleMouseClick_f = callbacks
            .right_click
            .is_some()
            .then_some(right_click_trampoline);
        let cursor: xplm_display::XPLMHandleCursor_f =
            callbacks.cursor.is_some().then_some(cursor_trampoline);
        let mouse_wheel: xplm_display::XPLMHandleMouseWheel_f = callbacks
            .mouse_wheel
            .is_some()
            .then_some(mouse_wheel_trampoline);
        let key: xplm_display::XPLMHandleKey_f = callbacks.key.is_some().then_some(key_trampoline);
        let touch: xplmpg::XPLMTouchEvent_f = callbacks.touch.is_some().then_some(touch_trampoline);

        let callbacks = Box::into_raw(Box::new(RefCell::new(callbacks)));
        let geometry = options.geometry;
        let mut params = xplm_display::XPLMCreateWindow_t {
            structSize: struct_size::<xplm_display::XPLMCreateWindow_t>(),
            left: geometry.left,
            top: geometry.top,
            right: geometry.right,
            bottom: geometry.bottom,
            visible: c_int::from(options.visible),
            drawWindowFunc: Some(draw_trampoline),
            handleMouseClickFunc: mouse_click,
            handleKeyFunc: key,
            handleCursorFunc: cursor,
            handleMouseWheelFunc: mouse_wheel,
            refcon: callbacks.cast::<c_void>(),
            decorateAsFloatingWindow: options.decoration.as_raw(),
            layer: options.layer.as_raw(),
            handleRightClickFunc: right_click,
            contentType: options.content_type.as_raw(),
            browserLoadFinishedFunc: None,
            browserLoadErrorFunc: None,
        };

        // SAFETY: `params` is fully initialised with the size of the struct we compiled against.
        let id = unsafe { xplm_display::XPLMCreateWindowEx(&raw mut params) };
        if id.is_null() {
            // SAFETY: X-Plane didn't take the refcon, so this is still the only pointer to the box.
            drop(unsafe { Box::from_raw(callbacks) });
            return Err(WindowError::CreateFailed);
        }

        // SAFETY: `id` is the window just created; `title` is NUL-terminated and outlives the call.
        unsafe { xplm_display::XPLMSetWindowTitle(id, title.as_ptr()) }
        if touch.is_some() {
            // SAFETY: `id` is the window just created; the refcon outlives the window (see `Drop`).
            unsafe { xplmpg::XPLMWindowSetTouchEventHandler(id, touch, callbacks.cast::<c_void>()) }
        }
        Ok(Self {
            window: WindowRef { id },
            callbacks,
        })
    }
}

#[cfg(feature = "xplm440")]
impl Deref for Window {
    type Target = WindowRef;

    fn deref(&self) -> &WindowRef {
        &self.window
    }
}

#[cfg(feature = "xplm440")]
impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: `id` is the window created in `create`, destroyed only here.
        unsafe { xplm_display::XPLMDestroyWindow(self.window.id) }

        if let Some(callbacks) = NonNull::new(self.callbacks) {
            // SAFETY: `callbacks` came from `Box::into_raw` in `create` and is freed only here, and
            // the window is destroyed, so X-Plane no longer calls into it. (If one of its callbacks
            // is running, the helper leaks it instead.)
            let _ = unsafe { crate::utils::free_callback_state(callbacks, "Window") };
        }
    }
}

/// Run `call` on a window's callbacks and return its result, or `fallback` if the refcon is null,
/// the callbacks are already in use (a re-entrant call), or `call` panics. A panic is logged and
/// never unwinds into X-Plane.
#[cfg(feature = "xplm440")]
fn with_callbacks<R>(
    refcon: *mut c_void,
    fallback: R,
    call: impl FnOnce(&mut WindowCallbacks) -> R,
) -> R {
    if refcon.is_null() {
        return fallback;
    }
    // SAFETY: the refcon is the `RefCell<WindowCallbacks>` box from `Window::create`, which lives
    // until the window is destroyed; X-Plane only calls back while the window exists.
    let shared = unsafe { &*refcon.cast::<RefCell<WindowCallbacks>>() };
    let Ok(mut callbacks) = shared.try_borrow_mut() else {
        return fallback;
    };
    crate::utils::catch_panic("window", fallback, || call(&mut callbacks))
}

/// The byte value of a C `char`, which is signed on some platforms and unsigned on others.
fn c_char_to_u8(value: c_char) -> u8 {
    u8::from_ne_bytes(value.to_ne_bytes())
}

/// A [`KeyEvent`] from the arguments of an SDK key callback (windows and avionics devices).
#[cfg(feature = "xplm440")]
fn key_event(
    key: c_char,
    flags: XPLMKeyFlags,
    virtual_key: c_char,
    losing_focus: c_int,
) -> KeyEvent {
    KeyEvent {
        key: c_char_to_u8(key),
        flags: KeyFlags::from(flags),
        virtual_key: VirtualKey::from_event_byte(c_char_to_u8(virtual_key)),
        losing_focus: losing_focus != 0,
    }
}

/// A [`TouchEvent`] from the arguments of an `XPLMTouchEvent_f` (windows and avionics devices), or
/// `None` for a mouse status the SDK doesn't define.
#[cfg(feature = "xplm440")]
fn touch_event(
    identifier: c_int,
    status: XPLMMouseStatus,
    x: c_int,
    y: c_int,
    dx: c_int,
    dy: c_int,
    button: c_int,
) -> Option<TouchEvent> {
    Some(TouchEvent {
        identifier,
        status: MouseStatus::from_raw(status)?,
        x,
        y,
        dx,
        dy,
        button,
    })
}

/// Shared body of the left- and right-click trampolines.
#[cfg(feature = "xplm440")]
fn handle_click(
    id: XPLMWindowID,
    x: c_int,
    y: c_int,
    status: XPLMMouseStatus,
    refcon: *mut c_void,
    pick: fn(&mut WindowCallbacks) -> Option<&mut ClickCallback>,
) -> c_int {
    let Some(status) = MouseStatus::from_raw(status) else {
        return 0;
    };
    with_callbacks(refcon, 0, |callbacks| {
        pick(callbacks).map_or(0, |callback| {
            c_int::from(callback(WindowRef { id }, x, y, status))
        })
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
    with_callbacks(refcon, (), |callbacks| {
        if let Some(callback) = callbacks.touch.as_mut() {
            callback(event);
        }
    });
}

#[cfg(feature = "xplm440")]
unsafe extern "C" fn draw_trampoline(id: XPLMWindowID, refcon: *mut c_void) {
    with_callbacks(refcon, (), |callbacks| (callbacks.draw)(WindowRef { id }));
}

#[cfg(feature = "xplm440")]
unsafe extern "C" fn mouse_click_trampoline(
    id: XPLMWindowID,
    x: c_int,
    y: c_int,
    status: XPLMMouseStatus,
    refcon: *mut c_void,
) -> c_int {
    handle_click(id, x, y, status, refcon, |callbacks| {
        callbacks.mouse_click.as_mut()
    })
}

#[cfg(feature = "xplm440")]
unsafe extern "C" fn right_click_trampoline(
    id: XPLMWindowID,
    x: c_int,
    y: c_int,
    status: XPLMMouseStatus,
    refcon: *mut c_void,
) -> c_int {
    handle_click(id, x, y, status, refcon, |callbacks| {
        callbacks.right_click.as_mut()
    })
}

#[cfg(feature = "xplm440")]
unsafe extern "C" fn cursor_trampoline(
    id: XPLMWindowID,
    x: c_int,
    y: c_int,
    refcon: *mut c_void,
) -> XPLMCursorStatus {
    let default = CursorStatus::Default.as_raw();
    with_callbacks(refcon, default, |callbacks| {
        callbacks.cursor.as_mut().map_or(default, |callback| {
            callback(WindowRef { id }, x, y).as_raw()
        })
    })
}

#[cfg(feature = "xplm440")]
unsafe extern "C" fn mouse_wheel_trampoline(
    id: XPLMWindowID,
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
    with_callbacks(refcon, 0, |callbacks| {
        callbacks
            .mouse_wheel
            .as_mut()
            .map_or(0, |callback| c_int::from(callback(WindowRef { id }, event)))
    })
}

#[cfg(feature = "xplm440")]
unsafe extern "C" fn key_trampoline(
    id: XPLMWindowID,
    key: c_char,
    flags: XPLMKeyFlags,
    virtual_key: c_char,
    refcon: *mut c_void,
    losing_focus: c_int,
) {
    let event = key_event(key, flags, virtual_key, losing_focus);
    with_callbacks(refcon, (), |callbacks| {
        if let Some(callback) = callbacks.key.as_mut() {
            callback(WindowRef { id }, event);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_enums_round_trip() {
        for &layer in WindowLayer::ALL {
            assert_eq!(WindowLayer::from_raw(layer.as_raw()), Some(layer));
        }
        for &decoration in WindowDecoration::ALL {
            assert_eq!(
                WindowDecoration::from_raw(decoration.as_raw()),
                Some(decoration)
            );
        }
        for &mode in WindowPositioningMode::ALL {
            assert_eq!(WindowPositioningMode::from_raw(mode.as_raw()), Some(mode));
        }
        assert_eq!(WindowLayer::from_raw(99), None);
    }

    #[cfg(feature = "xplm440")]
    #[test]
    fn window_content_types_round_trip() {
        for &content_type in WindowContentType::ALL {
            assert_eq!(
                WindowContentType::from_raw(content_type.as_raw()),
                Some(content_type)
            );
        }
        assert_eq!(
            WindowContentType::from_raw(xplm_display::xplm_WindowContentTypeOpenGL.cast_signed()),
            None
        );
    }

    #[test]
    fn rect_size() {
        let rect = Rect::new(100, 500, 400, 200);
        assert_eq!(rect.width(), Some(300));
        assert_eq!(rect.height(), Some(300));
        assert!(!rect.is_empty());
        assert!(rect.contains(100, 200) && rect.contains(400, 500) && !rect.contains(401, 300));
    }

    #[test]
    fn rect_size_overflow_is_none() {
        let rect = Rect::new(i32::MIN, i32::MAX, i32::MAX, i32::MIN);
        assert_eq!(rect.width(), None);
        assert_eq!(rect.height(), None);
    }

    #[test]
    fn c_char_bytes_survive_sign() {
        assert_eq!(c_char_to_u8(c_char::from_ne_bytes([0xE9])), 0xE9);
        assert_eq!(c_char_to_u8(c_char::from_ne_bytes([b'a'])), b'a');
    }

    #[cfg(feature = "xplm440")]
    #[test]
    fn window_options_defaults() {
        let options = WindowOptions::new("Test", Rect::new(0, 100, 100, 0));
        assert!(options.visible);
        assert_eq!(options.content_type, WindowContentType::PanelGraphics);
        assert_eq!(options.layer, WindowLayer::FloatingWindows);
        assert_eq!(options.decoration, WindowDecoration::RoundRectangle);
    }

    #[cfg(feature = "xplm440")]
    #[test]
    fn gravity_is_clamped_to_zero_to_one() {
        let gravity = WindowGravity::new(-1.0, 2.0, 0.25, f32::INFINITY).clamped();
        assert_eq!(gravity, Some(WindowGravity::new(0.0, 1.0, 0.25, 1.0)));
        assert_eq!(
            WindowGravity::TOP_FULL_WIDTH.clamped(),
            Some(WindowGravity::TOP_FULL_WIDTH)
        );
    }

    #[cfg(feature = "xplm440")]
    #[test]
    fn nan_gravity_is_refused() {
        assert_eq!(WindowGravity::new(0.0, f32::NAN, 0.0, 1.0).clamped(), None);
    }

    #[cfg(feature = "xplm440")]
    #[test]
    fn default_gravity_is_top_left() {
        assert_eq!(
            WindowGravity::default(),
            WindowGravity::new(0.0, 1.0, 0.0, 1.0)
        );
    }

    #[cfg(feature = "xplm440")]
    #[test]
    fn resizing_limits_are_checked() {
        assert_eq!(check_resizing_limits((100, 50), (800, 600)), Ok(()));
        assert_eq!(check_resizing_limits((100, 50), (100, 50)), Ok(()));
        assert_eq!(check_resizing_limits((0, 0), (0, 0)), Ok(()));
        let invalid = Err(WindowError::InvalidLimits);
        assert_eq!(check_resizing_limits((-1, 50), (800, 600)), invalid);
        assert_eq!(check_resizing_limits((100, -1), (800, 600)), invalid);
        assert_eq!(check_resizing_limits((900, 50), (800, 600)), invalid);
        assert_eq!(check_resizing_limits((100, 700), (800, 600)), invalid);
    }

    #[test]
    fn inverted_rect_is_empty() {
        assert!(Rect::new(10, 0, 0, 10).is_empty());
        assert!(Rect::default().is_empty());
    }
}
