//! Wrappers and a basic plugin archetecture for the X-Plane Plugin SDK, written in Rust.
//!
//! # XPLM Oxide Book
//!
//! Read the [XPLM Oxide Book](https://inner-marker.github.io/xplm-oxide-book/) to learn how to use this crate to write
//! X-Plane plugins in Rust.
//!
//! # Cargo features
//!
//! | Feature | Default | What it adds |
//! | --- | --- | --- |
//! | `xplm410` | on | Wrappers new in XPLM 4.1 (X-Plane 12.1.0): the FMS flight plan functions. |
//! | `xplm420` | on | XPLM 4.2 (X-Plane 12.3.0): double-precision instance positions, instance auto-shift, the extra cursors, setting the weather (`update_weather`) and the layered fields of `WeatherInfo`. Turns on `xplm410`. |
//! | `xplm430` | on | XPLM 4.3 (X-Plane 12.4.0): `init_flight` / `update_flight` from a typed `Flight` description (adds the `serde` and `serde_json` dependencies). Turns on `xplm420`. |
//! | `xplm440` | on | XPLM 4.4 (X-Plane 12.4.4): Panel Graphics, `Window`, multi-object instances and coordinate spaces, `get_modifier_keys`, `reload_this_plugin`. Turns on `xplm430`. |
//! | `imgui` | off | Dear `ImGui` windows in X-Plane: `ImguiWindow` in the `xplm_oxide::imgui` module with fonts, style and input; see `examples/ex11_imgui.rs`. Turns on `xplm440`. Builds Dear `ImGui`'s C++ source, so it needs a C++ compiler. |
//!
//! Enable a feature in your plugin's `Cargo.toml`:
//!
//! ```toml
//! [dependencies]
//! xplm-oxide = { version = "0.1", features = ["imgui"] }
//! ```
//!
//! # X-Plane versions
//!
//! A plugin needs the X-Plane version of the newest SDK function it calls: if X-Plane doesn't
//! have that function, the whole plugin fails to load. The crate itself doesn't raise the
//! version, as the linker leaves out every wrapper a plugin doesn't call. Items newer than XPLM
//! 4.0 say so in their documentation ("Requires X-Plane 12.x (XPLM 4.y, feature `xplm4N0`)").
//!
//! With the default features every wrapper is available. To support an older X-Plane, turn them
//! off and pick a level; using a newer wrapper is then a compile error:
//!
//! ```toml
//! [dependencies]
//! # Runs on X-Plane 12.3.0 or newer. With no level at all, X-Plane 12.04.
//! xplm-oxide = { version = "0.1", default-features = false, features = ["xplm420"] }
//! ```
//!
//! Then set [`Plugin::MINIMUM_SDK`] to the same level, so the plugin logs why and refuses to
//! start on anything older, or call [`require_sdk_version`] for a check of your own. A `Window`
//! needs X-Plane 12.4.4, as it draws with Panel Graphics.
//!
//! The README's "X-Plane versions and Cargo features" section has the details and limits.

use std::sync::OnceLock;

// Plugin metadata storage
/// The plugin's name, signature and description, set once by `x_plugin_start!`. Read it with
/// [`plugin_info`].
pub static PLUGIN_METADATA: OnceLock<(&'static str, &'static str, &'static str)> = OnceLock::new();

/// Get the plugin name, signature, and description.
pub fn plugin_info() -> (&'static str, &'static str, &'static str) {
    *PLUGIN_METADATA.get_or_init(|| ("Unnamed Plugin", "com.example.unnamed", "An unnamed plugin"))
}

pub mod utils;
#[allow(unused_imports)]
pub use utils::*;

pub mod macros;
#[allow(unused_imports)]
pub use macros::*;

pub mod plugin;
#[allow(unused_imports)]
pub use plugin::*;

pub mod wrappers;
#[allow(unused_imports)]
pub use wrappers::*;

#[cfg(feature = "imgui")]
pub mod imgui;

// Compile-time checks, run as doc tests only.
#[cfg(doctest)]
mod doctests;

// Re-export the procedural macro
pub use xplm_oxide_macro::xplm_plugin;

/// Commonly used items, for `use xplm_oxide::prelude::*;` in plugins.
pub mod prelude {
    #[cfg(feature = "imgui")]
    pub use crate::imgui::{
        ImguiConfig, ImguiError, ImguiWindow, KeyboardFocus, dear_imgui, focus_ring,
    };
    pub use crate::{
        dbg_xp, dbg_xp_msg, log, log_plugin, log_to, log_xplane, x_plugin_disable, x_plugin_enable,
        x_plugin_receive_message, x_plugin_start, x_plugin_stop,
    };
    pub use crate::{plugin::*, utils::*, wrappers::*};
    pub use crate::{plugin_info, xplm_plugin};
}
