//! This example plugin demonstrates a few utility functions from the `XPLMUtilities` API.
//!
//! This plugin demonstrates a few items:
//! - Reload the scenery via a command.
//! - Get the language.
//! - Demonstrate the Error Callback API.
//! - Speak a string via a command.
//! - Read the Pro licence status, and hear when it changes.

use xplm_oxide::prelude::*;

/// Minimal plugin struct
#[xplm_plugin(
    name = "XPLM Utilities Demo",
    signature = "com.innermarker.xplm-oxide.utilities_demo",
    description = "A plugin showing some of the assorted utility functions in XPLMUtilities.h.",
    new = UtilitiesDemoPlugin::new,
)]
pub struct UtilitiesDemoPlugin {
    /// Flight loop handle
    flight_loop: Option<FlightLoop>,

    /// Reference for the command to reload the scenery
    reload_scenery_cmd: Option<Command>,
    reload_scenery_handler: Option<CommandHandler>,

    text_to_speak: String,
    speak_string_cmd: Option<Command>,
    speak_string_handler: Option<CommandHandler>,
}

impl Default for UtilitiesDemoPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl UtilitiesDemoPlugin {
    /// A plugin with nothing set up yet; `plugin_start` does the rest.
    #[must_use]
    pub fn new() -> Self {
        Self {
            flight_loop: None,

            reload_scenery_cmd: None,
            reload_scenery_handler: None,

            text_to_speak: String::new(),
            speak_string_cmd: None,
            speak_string_handler: None,
        }
    }

    /// Function to reload the scenery using the API in XPLM Utilities.
    // `register_plugin_handler` requires a `&mut self` method, even though this one doesn't use `self`.
    #[allow(clippy::unused_self)]
    fn reload_scenery_handler(&mut self, phase: CommandPhase) -> CommandHandlerResult {
        if phase == CommandPhase::End {
            log!("utilities_demo: Will reload scenery\n");
            xplmwrap_utilities::reload_scenery();
        }

        CommandHandlerResult::Consume
    }

    /// Say hello via text-to-speech.
    fn say_hello_handler(&mut self, phase: CommandPhase) -> CommandHandlerResult {
        if phase == CommandPhase::End {
            log!("utilities_demo: Will speak a string.\n");
            "Hello from the plugin.".clone_into(&mut self.text_to_speak);
            xplmwrap_utilities::speak_string(self.text_to_speak.clone());
        }

        CommandHandlerResult::Consume
    }

    /// Flight Loop Callback
    // `create_plugin_fn` requires a `&mut self` method, even though this one doesn't use `self`.
    #[allow(clippy::unused_self)]
    fn flight_loop_callback(
        &mut self,
        _sec_last_call: f32,
        _sec_last_fl: f32,
        _counter: i32,
    ) -> f32 {
        // Get the language code and log it.
        if let Some(language_code) = get_language() {
            log!("utilities_demo: X-Plane's Language is: {}\n", language_code);
        } else {
            log!("utilities_demo: No language code found.\n");
        }
        5.0 // next call in 5 seconds
    }
}

impl Plugin for UtilitiesDemoPlugin {
    fn plugin_start(&mut self) {
        log!("utilities_demo: ==================================\n");
        log!("utilities_demo: == Starting Anew\n");

        // Error callback registration is global in XPLM; keep it debug-only for demo use.
        #[cfg(debug_assertions)]
        set_error_callback(|error_string: String| {
            dbg_xp_msg!("\n!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!");
            dbg_xp!("X-Plane debugging error:\n{}", error_string);
            dbg_xp_msg!("!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!\n");
        });

        // Create a command to reload the scenery.
        self.reload_scenery_cmd = match Command::create(
            "example_plugin/reload_scenery",
            "Reload the scenery. Same as the default menu item.",
        ) {
            Ok(cmd) => Some(cmd),
            Err(e) => {
                log!("utilities_demo: Failed to create command: {}\n", e);
                None
            }
        };
        // Register the callback for the scenery reload command.
        if let Some(reload_scenery_cmd) = &self.reload_scenery_cmd {
            self.reload_scenery_handler = Some(
                reload_scenery_cmd.register_plugin_handler(true, Self::reload_scenery_handler),
            );
        }

        // Create a command to Say hello.
        self.speak_string_cmd =
            match Command::create("example_plugin/say_hello", "Say hello via text-to-speech.") {
                Ok(cmd) => Some(cmd),
                Err(e) => {
                    log!("utilities_demo: Failed to create command: {}\n", e);
                    None
                }
            };
        // Register the callback for the scenery reload command.
        if let Some(speak_string_cmd) = &self.speak_string_cmd {
            self.speak_string_handler =
                Some(speak_string_cmd.register_plugin_handler(true, Self::say_hello_handler));
        }

        // Get the verions.
        let (xplane_v, xplm_v, host_app_id) = get_versions();
        log!("utilities_demo: X-Plane Version: {}\n", xplane_v);
        log!("utilities_demo: XPLM API Version: {}\n", xplm_v);
        if let Some(host_app_id) = host_app_id {
            log!("utilities_demo: Host Application ID: {}\n", host_app_id);
        } else {
            log!("utilities_demo: No Host Application ID Returned\n");
        }

        // Crate a flight loop an register it's callback.
        //
        // Creating a flight loop can fail. A panic would crash X-Plane, so instead of
        // calling `.expect()` we log the error and return early. The commands above
        // keep working; only the periodic language logging is lost.
        let flight_loop_cb = match FlightLoop::create_plugin_fn(
            FlightLoopPhase::AfterFlightModel,
            Self::flight_loop_callback,
        ) {
            Ok(flight_loop) => flight_loop,
            Err(err) => {
                log!("utilities_demo: Failed to create flight loop: {}\n", err);
                return;
            }
        };
        flight_loop_cb.schedule_seconds(1.0, true);
        self.flight_loop = Some(flight_loop_cb);
    }

    fn plugin_stop(&mut self) {
        self.speak_string_handler = None;
        self.speak_string_cmd = None;
        self.reload_scenery_handler = None;
        self.reload_scenery_cmd = None;

        #[cfg(debug_assertions)]
        clear_error_callback();
    }
    fn plugin_enable(&mut self) {
        // A global plugin usually sees `Unknown` here: X-Plane finishes its licence check after
        // enabling global plugins, then sends `ProLicenseChanged` (below).
        log!(
            "utilities_demo: Pro licence status at enable: {:?}\n",
            get_pro_license_status()
        );
    }
    fn plugin_disable(&mut self) {}

    /// Logs the Pro licence status whenever X-Plane says it changed.
    fn plugin_receive_message(&mut self, msg: PluginMessage) {
        if msg.from != XPLM_PLUGIN_XPLANE {
            return;
        }
        if let Some(XPLMMessage::ProLicenseChanged(status)) =
            XPLMMessage::from_raw(msg.message, msg.as_ptr())
        {
            log!("utilities_demo: Pro licence status changed to {status:?}\n");
        }
    }
}
