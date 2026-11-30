//! Example plugin that demonstrates registering a flight loop callback
//! and using the callback to process then output data.

use xplm_oxide::prelude::*;

/// Basic Plugin
///
/// The macro `#[xplm_plugin]` generates the required C FFI callbacks and
/// plugin metadata for us, so we just need to implement the `Plugin` trait
/// for our struct. The only exception is that we need to call the macro
/// `x_plugin_start!` to initialize the plugin with metadata.
#[xplm_plugin]
pub struct FlightLoopPluginExample {
    every_frame_loop: Option<FlightLoop>,
    every_five_seconds_loop: Option<FlightLoop>,
}

/// Implement my example plugin.
///
/// We use the `new()` constructor to initialize our plugin struct with default values.
/// Specifically, we will have two `Option<FlightLoop>` fields that we will initialize
/// to `None` here and then populate with actual flight loop callbacks in `plugin_start()`.
///
/// `new()` is called by th e `x_plugin_start!` macro when we initialize the plugin, and
/// the resulting struct is passed to the macro to set up the plugin behind the scenes.
impl FlightLoopPluginExample {
    fn new() -> Self {
        Self {
            every_frame_loop: None,
            every_five_seconds_loop: None,
        }
    }
}

/// Handler for the every-frame flight loop callback.
fn every_frame_handler(
    _elapsed_since_last_call: f32,
    _elapsed_since_any_loop: f32,
    counter: i32,
) -> f32 {
    log_msg(&format!(
        "[every-frame] callback called, counter: {counter}\n"
    ));
    -1.0 // returning -1 tells X-Plane to call this callback again at the next flight loop
}

/// Handler for the every-5-seconds flight loop callback.
fn every_two_seconds_handler(
    _elapsed_since_last_call: f32,
    _elapsed_since_any_loop: f32,
    counter: i32,
) -> f32 {
    log_msg(&format!("[5-second] callback called, counter: {counter}\n"));
    log_plugin!("Scheduled next 2-second callback, logged in plugin log only\n");
    2.0 // returning 2 tells X-Plane to call this callback again after 2 seconds
}

// We need to implement the `Plugin` trait for our plugin struct, which requires
// us to define all 5 mandatory plugin callbacks. These functions could be empty stubs,
// but in this example we will use `plugin_start()` to create and schedule our flight
// loop callbacks, and `plugin_stop()` to clean them up.
impl Plugin for FlightLoopPluginExample {
    /// Called when X-Plane loads the plugin.
    fn plugin_start(&mut self) {
        // Create a flight loop callback. We pass in:
        // - The phase we want to run in (after flight model calculations)
        // - A handler function that will be called at the specified phase.
        //     This can be a named function or a closure.
        //
        // At this time, we do not specify the schedueling interval for the callback;
        // we will do that separately below.
        //
        // Creating a flight loop returns a `Result`, because X-Plane can refuse to
        // create the callback. A panic inside a plugin would crash X-Plane, so instead
        // of calling `.expect()` we handle the error: log it and return early, which
        // leaves the plugin loaded but inactive.
        let every_frame_loop =
            match FlightLoop::create_fn(FlightLoopPhase::AfterFlightModel, every_frame_handler) {
                Ok(flight_loop) => flight_loop,
                Err(err) => {
                    log_msg(&format!(
                        "Failed to create every-frame flight loop: {err}\n"
                    ));
                    return;
                }
            };

        // Same as above, but for a 5-second callback.
        let every_five_seconds_loop = match FlightLoop::create_fn(
            FlightLoopPhase::AfterFlightModel,
            every_two_seconds_handler,
        ) {
            Ok(flight_loop) => flight_loop,
            Err(err) => {
                log_msg(&format!("Failed to create 5-second flight loop: {err}\n"));
                return;
            }
        };

        // Start every-frame callback at the next flight loop.
        every_frame_loop.schedule_every_frame();

        // Start 5-second callback after 5 seconds.
        every_five_seconds_loop.schedule_seconds(5.0, true);

        // Store the flight loop handles in our plugin struct so they stay alive and we
        // can manage their lifecycle.
        self.every_frame_loop = Some(every_frame_loop);
        self.every_five_seconds_loop = Some(every_five_seconds_loop);
    }

    // Called when X-Plane unloads the plugin.
    //
    // Here, we simply drop the flight loop callbacks by setting their `Option`s to `None`.
    // This will call the `Drop` implementation for `FlightLoop`, which destroys the
    // underlying X-Plane flight loop callback.
    fn plugin_stop(&mut self) {
        self.every_frame_loop = None;
        self.every_five_seconds_loop = None;
    }

    // No special handling for the other three mandatory callbacks.
    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}

// Initialize the plugin with metadata.
// `#[xplm_plugin]` generates 4 of the 5 required C FFI callbacks. `x_plugin_start!` generates the
// fifth, `XPluginStart`: it takes our plugin struct and metadata, stores the struct, and calls
// `plugin_start`.
x_plugin_start!(
    FlightLoopPluginExample::new(),
    "Flight Loop Plugin Example in Rust",
    "com.innermarker.xplm-oxide.flight_loop_example",
    "A flight loop plugin example in Rust, demonstrating the use of the xplm-oxide crate."
);
