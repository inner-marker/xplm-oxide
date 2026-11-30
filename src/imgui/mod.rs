//! Dear `ImGui` windows for X-Plane plugins. Needs the **`imgui`** cargo feature.
//!
//! [Dear `ImGui`](https://github.com/ocornut/imgui) is an immediate-mode UI library: each frame,
//! the plugin describes its UI in code (buttons, sliders, text, tables), and Dear `ImGui` handles
//! layout and interaction. This module connects it to X-Plane, so a plugin only writes the UI. Under
//! the hood it uses the SDK's IMGUI helpers (`XPLMCreateTexture`, `XPLMDrawCalls`), wrapped in
//! [`xplmwrap_panel_graphics`](crate::wrappers::xplmwrap_panel_graphics), inside a Panel Graphics
//! [`Window`](crate::wrappers::xplmwrap_display::Window).
//!
//! # Enabling it
//!
//! ```toml
//! [dependencies]
//! xplm-oxide = { version = "0.1", features = ["imgui"] }
//! ```
//!
//! The feature builds Dear `ImGui`'s C++ source (with the [`cc`](https://crates.io/crates/cc)
//! crate), so it needs a C++ compiler. Plugins that don't enable it don't build Dear `ImGui` at all.
//!
//! # Which Dear `ImGui`
//!
//! The Rust bindings are the [`dear-imgui-rs`](https://crates.io/crates/dear-imgui-rs) crate (Dear
//! `ImGui` 1.92), re-exported here as [`dear_imgui`]. Use that re-export rather than adding
//! `dear-imgui-rs` yourself, so your plugin uses the same version xplm-oxide was built against.
//! xplm-oxide pins it exactly; upgrading it is a breaking change of xplm-oxide's `imgui` feature.
//!
//! # Example
//!
//! An [`ImguiWindow`] is created in `plugin_start` and kept in the plugin struct. (A window may
//! only be used on X-Plane's main thread; the plugin struct lives on that thread.) Its closure
//! builds the UI every frame. [`ImguiConfig`] sets up fonts,
//! style and layout; here, X-Plane's own font:
//!
//! ```ignore
//! use xplm_oxide::prelude::*;
//!
//! #[xplm_plugin]
//! pub struct MyPlugin {
//!     /// Keeps the window alive; dropping it destroys the window.
//!     window: Option<ImguiWindow>,
//! }
//!
//! impl Plugin for MyPlugin {
//!     fn plugin_start(&mut self) {
//!         let options = WindowOptions::new("Hello", Rect::new(100, 500, 500, 200));
//!         let config = ImguiConfig::new().xplane_font(16.0);
//!         let mut clicks = 0;
//!         // The closure runs once per frame while the window is visible, and its UI fills the
//!         // X-Plane window.
//!         let window = ImguiWindow::create_with(&options, config, move |ui| {
//!             ui.text("Hello from Dear ImGui");
//!             if ui.button("Click me") {
//!                 clicks += 1;
//!             }
//!             ui.text(format!("Clicked {clicks} times"));
//!         });
//!         match window {
//!             Ok(window) => self.window = Some(window),
//!             Err(err) => log!("could not create the ImGui window: {err}\n"),
//!         }
//!     }
//!
//!     fn plugin_stop(&mut self) {
//!         self.window = None; // destroys the window
//!     }
//!
//!     fn plugin_enable(&mut self) {}
//!     fn plugin_disable(&mut self) {}
//!     fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
//! }
//! ```
//!
//! A complete plugin is in `examples/ex11_imgui.rs`.

/// The Dear `ImGui` Rust bindings ([`dear-imgui-rs`](https://docs.rs/dear-imgui-rs)), at the version
/// xplm-oxide is built against.
pub use dear_imgui_rs as dear_imgui;

mod config;
mod platform;
mod renderer;
mod textures;
mod window;

pub use config::{ImguiConfig, KeyboardFocus};
pub use window::ImguiWindow;

/// The default colour of [`focus_ring`]: a light grey, distinct from the window's blue
/// keyboard-focus outline.
pub const FOCUS_RING_GREY: [f32; 4] = [0.75, 0.75, 0.75, 1.0];

/// Draw a focus ring (a thin outline) around the last widget while it is active, e.g. a text
/// field being edited. Call it right after the widget:
///
/// ```ignore
/// ui.text("Name");
/// ui.same_line();
/// ui.input_text("##name", &mut name).build();
/// focus_ring(ui);
/// ```
///
/// The ring is drawn around the widget's whole item, which for a text field includes a visible
/// label. To ring only the field, give it a hidden label (`"##name"`) and draw the label
/// separately, as above. Dear `ImGui` already shows a blinking text cursor in an active field; the
/// ring makes it visible at a glance, the usual desktop convention.
pub fn focus_ring(ui: &dear_imgui_rs::Ui) {
    focus_ring_with_color(ui, FOCUS_RING_GREY);
}

/// [`focus_ring`] in another colour (RGBA, `0.0..=1.0`).
pub fn focus_ring_with_color(ui: &dear_imgui_rs::Ui, color: [f32; 4]) {
    if !ui.is_item_active() {
        return;
    }
    let ([left, top], [right, bottom]) = (ui.item_rect_min(), ui.item_rect_max());
    let rounding = ui.clone_style().frame_rounding();
    ui.get_window_draw_list()
        .add_rect([left - 1.0, top - 1.0], [right + 1.0, bottom + 1.0], color)
        .rounding(rounding)
        .thickness(1.0)
        .build();
}

use crate::wrappers::xplmwrap_display::WindowError;
use crate::wrappers::xplmwrap_panel_graphics::DrawCallsError;

/// An error from an [`ImguiWindow`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImguiError {
    /// Dear `ImGui` couldn't be set up for the window.
    Setup(String),
    /// The X-Plane window couldn't be created.
    Window(WindowError),
    /// A Dear `ImGui` frame couldn't be rendered.
    Frame(String),
    /// A Dear `ImGui` texture couldn't be stored or uploaded.
    Texture(String),
    /// X-Plane refused a frame's draw calls.
    Draw(DrawCallsError),
}

impl core::fmt::Display for ImguiError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Setup(message) => write!(f, "Dear ImGui setup failed: {message}"),
            Self::Window(err) => write!(f, "could not create the window: {err}"),
            Self::Frame(message) => write!(f, "Dear ImGui frame failed: {message}"),
            Self::Texture(message) => write!(f, "Dear ImGui texture failed: {message}"),
            Self::Draw(err) => write!(f, "Dear ImGui draw calls failed: {err}"),
        }
    }
}

impl std::error::Error for ImguiError {}
