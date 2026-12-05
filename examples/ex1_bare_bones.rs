//! Entirely bare-bones plugin example.
//!
//! This plugin loads into X-Plane, logs a few messages to the
//! X-Plane log file and console, and then does nothing else.
//! It serves as a starting point for building more complex plugins.

use xplm_oxide::prelude::*;

/// Minimal plugin struct.
///
/// `#[xplm_plugin(...)]` makes it a plugin: it reports the name, signature and description to
/// X-Plane, and generates the five entry points X-Plane calls. With no `new = ...` argument, the
/// plugin is built with `Default::default()`.
#[xplm_plugin(
    name = "Barebones Plugin in Rust",
    signature = "com.innermarker.xplm-oxide.barebones",
    description = "A bare-bones plugin example in Rust, demonstrating the use of the xplm-oxide crate."
)]
#[derive(Default)]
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
