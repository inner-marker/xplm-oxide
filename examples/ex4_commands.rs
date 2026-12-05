//! Example plugin that demonstrates finding, creating, and handling commands.
//!
//! Note that there is not flight loop code in this example. If all you want to do
//! is create, find, and handle commands, no flight loop is needed. You define a command
//! handler function and register it with a Command, and then that function will be called
//! whenever the command is executed, regardless of whether you have a flight loop or not.
//!
//! A future example will demonstrate keeping track of datarefs in a flight loop
//! while modifying those datarefs in a command handler.

use xplm_oxide::prelude::*;

/// The plugin's state: the commands it created or handles.
#[xplm_plugin(
    name = "Commands Example in Rust",
    signature = "com.innermarker.xplm-oxide.commands_example",
    description = "An example plugin demonstrating command find/create/callback handling.",
    new = CommandsExample::new,
)]
pub struct CommandsExample {
    sim_pause_toggle_cmd: Option<Command>,
    custom_command: Option<Command>,
    custom_handler: Option<CommandHandler>,
}

impl CommandsExample {
    /// Constructor for our plugin struct. We initialize all fields to `None`
    /// here and then populate them in `plugin_start()`.
    fn new() -> Self {
        Self {
            sim_pause_toggle_cmd: None,
            custom_command: None,
            custom_handler: None,
        }
    }
}

/// Example command callback handler function. This will be called when our custom
/// command is executed.
fn custom_command_handler(phase: CommandPhase) -> CommandHandlerResult {
    // if the command is just starting (as opposed to ending), log a message.
    if phase == CommandPhase::Begin {
        log_msg("commands_example: custom command BEGIN\n");
    } else if phase == CommandPhase::End {
        log_msg("commands_example: custom command END\n");
    }

    // We must return a CommandHandlerResult from this function to indicate whether
    // we want to X-Plane continue processing the command or not.
    CommandHandlerResult::Continue
}

// Implement the Plugin trait for our CommandsExample struct.
// This is where we set up our plugin's lifecycle methods.
impl Plugin for CommandsExample {
    /// This method is called when the plugin starts.
    /// We use it to find/create commands and register handlers.
    fn plugin_start(&mut self) {
        // Find an existing built-in command.
        self.sim_pause_toggle_cmd = match Command::find("sim/operation/pause_toggle") {
            Ok(cmd) => Some(cmd),
            Err(err) => {
                log_msg(&format!(
                    "commands_example: failed to find pause command: {err}\n"
                ));
                None
            }
        };

        // Create a plugin-defined command (i.e. not one from X-Plane or another plugin).
        // If the creation failed, log a message.
        self.custom_command = match Command::create(
            "innermarker/commands_example/do_thing",
            "Run the xplm-oxide commands example action",
        ) {
            Ok(cmd) => Some(cmd),
            Err(err) => {
                dbg_xp!("commands_example: failed to create command: {err}\n");
                None
            }
        };

        // Register a function callback for our custom command.
        if let Some(custom_command) = &self.custom_command {
            self.custom_handler =
                Some(custom_command.register_handler_fn(true, custom_command_handler));
        }

        // Trigger the built-in command once during startup just as a demo.
        if let Some(pause_cmd) = &self.sim_pause_toggle_cmd {
            pause_cmd.once();
        }
    }

    fn plugin_stop(&mut self) {
        self.custom_handler = None;
        self.custom_command = None;
        self.sim_pause_toggle_cmd = None;
    }

    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
