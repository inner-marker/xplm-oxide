//! Windows beyond drawing: popping out, VR, monitors, gravity, resizing limits, a hot key and a
//! key sniffer.
//!
//! Build and install it with `cargo xtask install ex21_windows`. A small blue window opens when the
//! plugin starts. **Plugins → Windows Example** has an item for each action, and every step is
//! logged to `Log.txt` with the prefix `ex21:`.
//!
//! - **Show or hide the window**, or press **Shift+F8**: a hot key, which X-Plane lists (with its
//!   description) in its keyboard settings, where it can be remapped.
//! - **Pop out** / **Back into X-Plane**: the window moves into its own operating-system window and
//!   back (`WindowPositioningMode::PopOut` and `Free`).
//! - **Popped out: make it 600 x 400**: resizes a popped-out window in OS pixels
//!   (`set_geometry_os`); refused, with a log line, when it isn't popped out.
//! - **Centre on the next monitor**: cycles through the monitors X-Plane is full screen on (or the
//!   main one, when X-Plane runs in a window).
//! - **Move to VR**: only does something with a VR headset on.
//! - **Log the window and the monitors**: the window's geometry in boxels, in OS pixels when popped
//!   out, its VR size when in VR, X-Plane's screen size, and both monitor lists.
//! - **Gravity: …**: how the window follows X-Plane's window when that's resized. Resize X-Plane's
//!   window (or go from windowed to full screen) to see it.
//! - **Resizing limits: 200 x 100 to 600 x 400**: dragging the window's corner stops at these.
//! - **Log all hot keys**: every plugin's hot keys, with their keys and descriptions.
//! - **Log keys (after windows)** / **(before windows)** / **Stop logging keys**: a key sniffer that
//!   logs each key and passes it on. After windows, keys typed into a focused text field aren't
//!   seen; before windows, they are.
//!
//! # How it fits together
//!
//! - The window, the hot key and the sniffer are handles in the plugin struct; dropping each one
//!   destroys or unregisters it.
//! - The hot key's closure can't reach the plugin struct's `Window` (it's not in a callback the
//!   crate hands the struct to), so it captures a copy of the window's `WindowRef`. That's fine as
//!   long as the hot key goes before the window: `plugin_stop` drops them in that order.
//! - The menu handler gets the plugin struct (`create_with_plugin_handler`), so it uses the window
//!   directly.

use xplm_oxide::prelude::*;

/// The window's starting size, in boxels.
const WIDTH: i32 = 300;
const HEIGHT: i32 = 200;
/// The window's colour.
const BACKGROUND: Color = Color::from_rgba8(40, 70, 120, 255);
/// The size **Popped out: make it 600 x 400** sets, in OS pixels.
const POPPED_OUT_SIZE: (i32, i32) = (600, 400);
/// The limits **Resizing limits** sets, as (width, height) in boxels.
const MIN_SIZE: (i32, i32) = (200, 100);
const MAX_SIZE: (i32, i32) = (600, 400);

/// What a menu item does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Action {
    ToggleWindow,
    PopOut,
    BackIn,
    ResizePoppedOut,
    CentreOnNextMonitor,
    MoveToVr,
    LogWindow,
    Gravity(WindowGravity),
    ResizingLimits,
    LogHotKeys,
    SniffKeys(SniffOrder),
    StopSniffing,
}

/// The menu, in order: each item's name and action.
const MENU: &[(&str, Action)] = &[
    ("Show or hide the window (Shift+F8)", Action::ToggleWindow),
    ("Pop out", Action::PopOut),
    ("Back into X-Plane", Action::BackIn),
    ("Popped out: make it 600 x 400", Action::ResizePoppedOut),
    ("Centre on the next monitor", Action::CentreOnNextMonitor),
    ("Move to VR", Action::MoveToVr),
    ("Log the window and the monitors", Action::LogWindow),
    (
        "Gravity: top left (X-Plane's default)",
        Action::Gravity(WindowGravity::TOP_LEFT),
    ),
    (
        "Gravity: top right",
        Action::Gravity(WindowGravity::TOP_RIGHT),
    ),
    ("Gravity: centred", Action::Gravity(WindowGravity::CENTRED)),
    (
        "Gravity: top, full width",
        Action::Gravity(WindowGravity::TOP_FULL_WIDTH),
    ),
    (
        "Resizing limits: 200 x 100 to 600 x 400",
        Action::ResizingLimits,
    ),
    ("Log all hot keys", Action::LogHotKeys),
    (
        "Log keys (after windows)",
        Action::SniffKeys(SniffOrder::AfterWindows),
    ),
    (
        "Log keys (before windows)",
        Action::SniffKeys(SniffOrder::BeforeWindows),
    ),
    ("Stop logging keys", Action::StopSniffing),
];

/// The plugin's state.
#[xplm_plugin(
    name = "Windows Example",
    signature = "com.innermarker.xplm-oxide.ex21_windows",
    description = "Window placement, monitors, gravity, resizing limits, a hot key and a key sniffer.",
    new = WindowsExample::new,
)]
pub struct WindowsExample {
    /// Dropped after `hot_key`, whose closure uses the window.
    window: Option<Window>,
    /// Shift+F8: shows or hides the window.
    hot_key: Option<HotKey>,
    /// Logs keys while on.
    sniffer: Option<KeySniffer>,
    menu: Option<Menu>,
    /// Each menu item's index and action.
    items: Vec<(MenuItemIndex, Action)>,
    /// Which monitor **Centre on the next monitor** uses next, as a position in the list.
    next_monitor: usize,
}

impl WindowsExample {
    fn new() -> Self {
        Self {
            window: None,
            hot_key: None,
            sniffer: None,
            menu: None,
            items: Vec::new(),
            next_monitor: 0,
        }
    }

    /// The menu handler: find the item's action and run it.
    fn on_menu_item(&mut self, item: Option<MenuItemIndex>) {
        let action = self
            .items
            .iter()
            .find(|(index, _)| Some(*index) == item)
            .map(|&(_, action)| action);
        if let Some(action) = action {
            log!("ex21: {action:?}\n");
            self.run(action);
        }
    }

    fn run(&mut self, action: Action) {
        match action {
            Action::LogHotKeys => log_hot_keys(),
            Action::SniffKeys(order) => self.start_sniffing(order),
            Action::StopSniffing => {
                // Dropping the sniffer unregisters it.
                self.sniffer = None;
                log!("ex21: no longer logging keys\n");
            }
            Action::ToggleWindow
            | Action::PopOut
            | Action::BackIn
            | Action::ResizePoppedOut
            | Action::CentreOnNextMonitor
            | Action::MoveToVr
            | Action::LogWindow
            | Action::Gravity(_)
            | Action::ResizingLimits => match self.window.as_deref().copied() {
                Some(window) => self.run_on_window(window, action),
                None => log!("ex21: there is no window\n"),
            },
        }
    }

    /// The actions that change the window.
    fn run_on_window(&mut self, window: WindowRef, action: Action) {
        match action {
            Action::ToggleWindow => toggle(window),
            Action::PopOut => window.set_positioning_mode(WindowPositioningMode::PopOut, None),
            Action::BackIn => window.set_positioning_mode(WindowPositioningMode::Free, None),
            Action::ResizePoppedOut => resize_popped_out(window),
            Action::CentreOnNextMonitor => self.centre_on_next_monitor(window),
            Action::MoveToVr => {
                window.set_positioning_mode(WindowPositioningMode::VR, None);
                // Without a headset, X-Plane leaves the window where it is.
                log!("ex21: in VR: {}\n", window.is_in_vr());
            }
            Action::LogWindow => log_window(window),
            Action::Gravity(gravity) => log_err(window.set_gravity(gravity)),
            Action::ResizingLimits => log_err(window.set_resizing_limits(MIN_SIZE, MAX_SIZE)),
            Action::LogHotKeys | Action::SniffKeys(_) | Action::StopSniffing => {}
        }
    }

    /// Centre the window on the next full-screen monitor, or the main one if there are none.
    fn centre_on_next_monitor(&mut self, window: WindowRef) {
        let monitors = monitors_global();
        // `None` means X-Plane's main monitor.
        let monitor = monitors
            .get(self.next_monitor.checked_rem(monitors.len()).unwrap_or(0))
            .map(|monitor| monitor.index);
        self.next_monitor = self.next_monitor.wrapping_add(1);
        log!("ex21: centring on monitor {monitor:?} (None: the main one)\n");
        window.set_positioning_mode(WindowPositioningMode::CenterOnMonitor, monitor);
    }

    /// Replace any sniffer with one in `order` that logs every key and passes it on.
    fn start_sniffing(&mut self, order: SniffOrder) {
        // Drop the old one first, so only one logs at a time.
        self.sniffer = None;
        let sniffer = KeySniffer::register(order, move |key| {
            log!(
                "ex21: key {:?} (byte {}, {:?}) {order:?}\n",
                key.virtual_key,
                key.key,
                key.flags
            );
            // Pass every key on: consuming them would stop X-Plane's own keyboard shortcuts.
            SniffResult::PassOn
        });
        match sniffer {
            Ok(sniffer) => {
                self.sniffer = Some(sniffer);
                log!("ex21: logging keys, {order:?}\n");
            }
            Err(err) => log!("ex21: could not register the key sniffer: {err}\n"),
        }
    }

    /// Build Plugins → Windows Example. Logs and gives up on any failure.
    fn create_menu(&mut self) {
        let Some(plugins_menu) = get_plugin_menu_id() else {
            log!("ex21: plugins menu unavailable\n");
            return;
        };
        let parent = match append_item_to(plugins_menu, "Windows Example") {
            Ok(item) => item,
            Err(err) => {
                log!("ex21: could not add the menu: {err}\n");
                return;
            }
        };
        let mut menu = match Menu::create_with_plugin_handler(
            "Windows Example",
            Some(plugins_menu),
            parent.as_raw(),
            Self::on_menu_item,
        ) {
            Ok(menu) => menu,
            Err(err) => {
                log!("ex21: could not create the menu: {err}\n");
                return;
            }
        };
        for &(name, action) in MENU {
            match menu.append_item(name) {
                Ok(index) => self.items.push((index, action)),
                Err(err) => log!("ex21: could not add {name:?}: {err}\n"),
            }
        }
        self.menu = Some(menu);
    }
}

/// Create the window: a plain blue rectangle near the top left of X-Plane's desktop.
fn create_window() -> Result<Window, WindowError> {
    let screen = get_screen_bounds_global();
    let left = screen.left.saturating_add(100);
    let top = screen.top.saturating_sub(100);
    let geometry = Rect::new(
        left,
        top,
        left.saturating_add(WIDTH),
        top.saturating_sub(HEIGHT),
    );
    let options = WindowOptions::new("Windows Example", geometry);
    // Logging an error every frame would flood `Log.txt`, so say it once.
    let mut reported = false;
    // X-Plane's desktop last frame, to log when it changes (that's when gravity moves the window).
    let mut last_desktop = None;
    let callbacks = WindowCallbacks::new(move |window| {
        log_desktop_change(window, &mut last_desktop);
        if let Err(err) = draw_background(window)
            && !reported
        {
            reported = true;
            log!("ex21: drawing failed: {err}\n");
        }
    });
    Window::create(&options, callbacks)
}

/// Log X-Plane's desktop and the window's geometry when the desktop changes size (X-Plane's own
/// window resized, or full screen turned on or off), so the effect of gravity shows in the log.
fn log_desktop_change(window: WindowRef, last_desktop: &mut Option<Rect>) {
    let desktop = get_screen_bounds_global();
    if last_desktop.is_some_and(|last| last != desktop) {
        log!(
            "ex21: X-Plane's desktop is now {desktop:?}; the window is at {:?}\n",
            window.geometry()
        );
    }
    *last_desktop = Some(desktop);
}

/// Fill the window with its colour, so its size and position are easy to see.
fn draw_background(window: WindowRef) -> Result<(), PanelGraphicsError> {
    let _local = TransformScope::window_local(window);
    let size = window.geometry();
    let (w, h) = (
        px(size.width().unwrap_or(0)),
        px(size.height().unwrap_or(0)),
    );
    polygon(
        BACKGROUND,
        &[
            Vertex::new(0.0, 0.0),
            Vertex::new(w, 0.0),
            Vertex::new(w, h),
            Vertex::new(0.0, h),
        ],
    )
}

/// A window size in boxels as Panel Graphics' `f32` (0 if it doesn't fit an `i16`, which no
/// window does).
fn px(value: i32) -> f32 {
    f32::from(i16::try_from(value).unwrap_or(0))
}

fn toggle(window: WindowRef) {
    window.set_visible(!window.is_visible());
}

/// Resize a popped-out window to `POPPED_OUT_SIZE`, keeping its top-left corner.
fn resize_popped_out(window: WindowRef) {
    let Some(rect) = window.geometry_os() else {
        log!("ex21: not popped out: {}\n", WindowError::NotPoppedOut);
        return;
    };
    let (width, height) = POPPED_OUT_SIZE;
    // The header doesn't say which way Y grows in OS pixels, so keep the window's own orientation:
    // the bottom goes on the same side of the top as it is now.
    let bottom = if rect.top >= rect.bottom {
        rect.top.saturating_sub(height)
    } else {
        rect.top.saturating_add(height)
    };
    let resized = Rect::new(rect.left, rect.top, rect.left.saturating_add(width), bottom);
    log!("ex21: OS geometry {rect:?} -> {resized:?}\n");
    log_err(window.set_geometry_os(resized));
}

/// Log the window's geometry in every coordinate system that applies, and the screen.
fn log_window(window: WindowRef) {
    log!(
        "ex21: window {:?} (boxels), visible {}, popped out {}, in VR {}\n",
        window.geometry(),
        window.is_visible(),
        window.is_popped_out(),
        window.is_in_vr()
    );
    if let Some(rect) = window.geometry_os() {
        log!("ex21: window {rect:?} (OS pixels)\n");
    }
    if let Some((width, height)) = window.vr_size() {
        log!("ex21: VR size {width} x {height} (boxels)\n");
    }
    let (width, height) = get_screen_size();
    log!(
        "ex21: screen {width} x {height} (pixels), global desktop {:?} (boxels)\n",
        get_screen_bounds_global()
    );
    for monitor in monitors_global() {
        log!(
            "ex21: full-screen monitor {}: {:?} (boxels)\n",
            monitor.index,
            monitor.bounds
        );
    }
    for monitor in monitors_os() {
        log!(
            "ex21: monitor {}: {:?} (OS pixels)\n",
            monitor.index,
            monitor.bounds
        );
    }
}

/// Log every plugin's hot keys.
fn log_hot_keys() {
    let hot_keys = all_hot_keys();
    log!("ex21: {} hot keys\n", hot_keys.len());
    for hot_key in hot_keys {
        match hot_key.info() {
            Ok(info) => log!(
                "ex21:   {:?} + {:?}: {:?} (plugin {})\n",
                info.flags,
                info.virtual_key,
                info.description,
                info.plugin
            ),
            Err(err) => log!("ex21:   {err}\n"),
        }
    }
}

/// Log a window call's error, if any.
fn log_err(result: Result<(), WindowError>) {
    if let Err(err) = result {
        log!("ex21: {err}\n");
    }
}

impl Plugin for WindowsExample {
    fn plugin_start(&mut self) {
        let window = match create_window() {
            Ok(window) => window,
            Err(err) => {
                log!("ex21: could not create the window: {err}\n");
                return;
            }
        };
        // The hot key's closure keeps a copy of the window's handle (see the module docs).
        let window_ref = *window;
        // `DOWN` makes it fire once when the key goes down. Without it, X-Plane only matches the
        // repeat events it sends while the key is held, so a quick press did nothing.
        let hot_key = HotKey::register(
            VirtualKey::F8,
            KeyFlags::SHIFT | KeyFlags::DOWN,
            "Windows Example: show or hide the window",
            move || {
                // Logged, so a key press that does nothing visible still shows up in `Log.txt`.
                log!("ex21: hot key pressed\n");
                toggle(window_ref);
            },
        );
        match hot_key {
            Ok(hot_key) => self.hot_key = Some(hot_key),
            Err(err) => log!("ex21: could not register the hot key: {err}\n"),
        }
        self.window = Some(window);
        self.create_menu();
    }

    fn plugin_stop(&mut self) {
        // The hot key first: its closure uses the window.
        self.sniffer = None;
        self.hot_key = None;
        self.window = None;
        self.menu = None;
    }

    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
