//! Entirely bare-bones plugin example.
//!
//! This plugin loads into X-Plane, logs a few messages to the
//! X-Plane log file and console, and then does nothing else.
//! It serves as a starting point for building more complex plugins.

use xplm_oxide::prelude::*;

/// Minimal plugin struct
#[xplm_plugin]
pub struct BareBonesPlugin;

impl Plugin for BareBonesPlugin {
    fn plugin_start(&mut self) {
        log!("barebones: logging to default destination log\n");
        log_xplane!("barebones: X-Plane log.txt only\n");
        log_plugin!("barebones: plugin log file only\n");

        log_to!(LogDestination::Both, "barebones: both sinks\n");
    }
    fn plugin_stop(&mut self) {}
    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {
        // log!("barebones: received message: {:?}\n", _msg);
        // log_to!(LogDestination::Both, "Logging to both log files: X-Plane and this plugin's.\n");
    }
}

// Initialize the plugin with metadata.
// `#[xplm_plugin]` generates 4 of the 5 required C FFI callbacks; `x_plugin_start!` generates the
// fifth, `XPluginStart`, which stores the plugin and calls `plugin_start`.
x_plugin_start!(
    BareBonesPlugin,
    "Barebones Plugin in Rust",
    "com.innermarker.xplm-oxide.barebones",
    "A bare-bones plugin example in Rust, demonstrating the use of the xplm-oxide crate."
);
