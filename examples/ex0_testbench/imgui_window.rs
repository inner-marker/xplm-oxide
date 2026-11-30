//! The test bench's Dear `ImGui` window, built with `xplm_oxide::imgui::ImguiWindow`.
//!
//! **Plugins → XPLM Oxide Test Bench → Show/hide `ImGui` window** toggles it. It shows the
//! interactive results UI (`imgui_ui.rs`): run buttons, a filter, the tests in a tree by group, a
//! details pane for the selected test, and a log tail.
//!
//! Like the results window, the `ImguiWindow` lives in a `thread_local` rather than in the plugin
//! struct, so the menu handler can toggle it without borrowing the plugin (see `harness.rs`).

use std::cell::RefCell;

use xplm_oxide::prelude::*;

use crate::imgui_ui::ResultsUi;

thread_local! {
    static WINDOW: RefCell<Option<ImguiWindow>> = const { RefCell::new(None) };
}

/// Create the window, hidden. Called from `plugin_start`.
pub fn create() {
    match build() {
        Ok(window) => WINDOW.set(Some(window)),
        Err(err) => log!("[testbench] could not create the ImGui window: {err}\n"),
    }
}

/// Destroy the window. Called from `plugin_stop`.
pub fn destroy() {
    drop(WINDOW.take());
}

/// Show the window if it is hidden, hide it if it is shown. Called from the menu handler.
pub fn toggle() {
    WINDOW.with_borrow(|window| match window {
        Some(window) => {
            let show = !window.is_visible();
            window.set_visible(show);
            if show {
                window.bring_to_front();
            }
        }
        None => log!("[testbench] the ImGui window was not created; see the earlier log line\n"),
    });
}

fn build() -> Result<ImguiWindow, ImguiError> {
    let screen = get_screen_bounds_global();
    let left = screen.left.saturating_add(200);
    let top = screen.top.saturating_sub(150);
    let geometry = Rect::new(left, top, left.saturating_add(760), top.saturating_sub(460));
    let options = WindowOptions {
        visible: false,
        ..WindowOptions::new("XPLM Oxide Test Bench (Dear ImGui)", geometry)
    };

    // The UI's state lives in the closure. X-Plane's own font also exercises `ImguiConfig`'s font
    // loading.
    let mut results = ResultsUi::new();
    ImguiWindow::create_with(&options, ImguiConfig::new().xplane_font(16.0), move |ui| {
        results.draw(ui);
    })
}
