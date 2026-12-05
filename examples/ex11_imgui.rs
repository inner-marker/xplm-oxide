//! Dear `ImGui` example plugin: a window with a button, a slider bound to a custom dataref, and a
//! live sim value. A starting point for your own `ImGui` UI.
//!
//! Build and install it with `python3 scripts/install_plugin.py ex11_imgui` (it needs the `imgui`
//! cargo feature, which the script enables). The window opens when the plugin starts;
//! **Plugins → `ImGui` Example → Show window** brings it back after you close it.
//!
//! # How it fits together
//!
//! - **`ImguiWindow`** (from `xplm_oxide::imgui`, in the prelude with the `imgui` feature) is an
//!   X-Plane window that runs a Dear `ImGui` UI. Create it in `plugin_start` and keep it in the plugin
//!   struct. A window may only be used and destroyed on X-Plane's main thread; the plugin struct
//!   lives on that thread, so the window can be stored as it is. Dropping it (in `plugin_stop`)
//!   destroys the window.
//! - **The UI closure** runs once per frame while the window is visible. It builds the whole UI
//!   from scratch each time ("immediate mode"): a widget exists because the closure calls it, and
//!   `ui.button(..)` returns `true` on the frame it's clicked. State that must last between frames
//!   (the click count, the dataref) is captured by the closure with `move`.
//! - **`ImguiConfig`** sets the window up: here, X-Plane's own font (`DejaVu Sans`), which is easier to
//!   read than Dear `ImGui`'s small built-in one.
//! - **The menu handler** only needs to show the window, so it captures a copy of the window's
//!   `WindowRef` instead of reaching into the plugin struct (with `ImguiExample::with_state`). The
//!   menu is dropped before the window in `plugin_stop`, so the copy is never
//!   used after the window is gone.

use xplm_oxide::prelude::*;

/// The custom dataref the slider writes. Watch it change in `DataRefTool`.
const SLIDER_DATAREF: &str = "xplm_oxide/ex11_imgui/slider";
/// A sim dataref the window displays.
const RUNNING_TIME: &str = "sim/time/total_running_time_sec";

/// The plugin's state: the window and its menu.
#[xplm_plugin(
    name = "ImGui Example",
    signature = "com.innermarker.xplm-oxide.ex11_imgui",
    description = "A Dear ImGui window: a button, a slider bound to a custom dataref, and a live sim value.",
    new = ImguiExample::new,
)]
pub struct ImguiExample {
    /// The Plugins menu entry. Declared (and dropped) before the window, because its handler
    /// holds a `WindowRef` to it.
    menu: Option<Menu>,
    /// The `ImGui` window; dropping it destroys the window.
    window: Option<ImguiWindow>,
}

impl ImguiExample {
    fn new() -> Self {
        Self {
            menu: None,
            window: None,
        }
    }

    /// Create the window and the dataref its slider controls.
    fn create_window() -> Result<ImguiWindow, String> {
        // The dataref is owned by the UI closure below, so it lives as long as the window.
        let slider_dataref =
            DataRefFloat::create(SLIDER_DATAREF, 0.5).map_err(|err| err.to_string())?;
        let running_time = DataRefFloat::find(RUNNING_TIME).map_err(|err| err.to_string())?;

        let screen = get_screen_bounds_global();
        let left = screen.left.saturating_add(150);
        let top = screen.top.saturating_sub(150);
        let options = WindowOptions::new(
            "ImGui Example",
            Rect::new(left, top, left.saturating_add(380), top.saturating_sub(220)),
        );
        let config = ImguiConfig::new().xplane_font(16.0);

        // State that lasts between frames.
        let mut clicks: u32 = 0;
        let mut slider_value = slider_dataref.get();

        ImguiWindow::create_with(&options, config, move |ui| {
            ui.text("Hello from Dear ImGui in X-Plane");
            ui.separator();

            if ui.button("Click me") {
                clicks = clicks.saturating_add(1);
            }
            ui.same_line();
            ui.text(format!("Clicked {clicks} times"));

            // The slider edits a local value; write it to the dataref when it changes.
            if ui.slider_f32("Slider", &mut slider_value, 0.0, 1.0)
                && let Err(err) = slider_dataref.set(slider_value)
            {
                log!("ex11_imgui: could not write {SLIDER_DATAREF}: {err}\n");
            }
            ui.text(format!("{SLIDER_DATAREF} = {:.2}", slider_dataref.get()));

            ui.separator();
            ui.text(format!("Sim running for {:.0} s", running_time.get()));
        })
        .map_err(|err| err.to_string())
    }

    /// A Plugins menu entry whose only item shows `window`.
    fn create_menu(window: WindowRef) -> Option<Menu> {
        let plugins_menu = get_plugin_menu_id()?;
        let parent_item = append_item_to(plugins_menu, "ImGui Example").ok()?;
        let mut menu = Menu::create_with_handler(
            "ImGui Example",
            Some(plugins_menu),
            parent_item.as_raw(),
            move |_item| {
                window.set_visible(true);
                window.bring_to_front();
            },
        )
        .ok()?;
        // The only item, so the handler doesn't need its index.
        let _ = menu.append_item("Show window").ok()?;
        Some(menu)
    }
}

impl Plugin for ImguiExample {
    fn plugin_start(&mut self) {
        match Self::create_window() {
            Ok(window) => {
                self.menu = Self::create_menu(*window);
                self.window = Some(window);
            }
            Err(err) => log!("ex11_imgui: could not create the window: {err}\n"),
        }
    }

    fn plugin_stop(&mut self) {
        // The menu first: its handler holds a `WindowRef` to the window.
        self.menu = None;
        self.window = None;
    }

    fn plugin_enable(&mut self) {}

    fn plugin_disable(&mut self) {}

    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
