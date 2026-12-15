//! Example plugin that demonstrates finding, creating, and handling commands.
//!
//! Note that there is not flight loop code in this example. If all you want to do
//! is create, find, and handle commands, no flight loop is needed. You define a command
//! handler function and register it with a Command, and then that function will be called
//! whenever the command is executed, regardless of whether you have a flight loop or not.
//!
//! **Plugins → Commands Example → Toggle pause** runs X-Plane's built-in
//! `sim/operation/pause_toggle` command once (`Command::once`), to show running a command that
//! X-Plane or another plugin defined. It only runs when chosen: running it in `plugin_start`
//! would pause X-Plane every time the plugin loads.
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
    /// Plugins → Commands Example. Dropping it removes the menu.
    menu: Option<Menu>,
    /// The **Toggle pause** item's index, to recognise it in the menu handler.
    pause_item: Option<MenuItemIndex>,
}

impl CommandsExample {
    /// Constructor for our plugin struct. We initialize all fields to `None`
    /// here and then populate them in `plugin_start()`.
    fn new() -> Self {
        Self {
            sim_pause_toggle_cmd: None,
            custom_command: None,
            custom_handler: None,
            menu: None,
            pause_item: None,
        }
    }

    /// The menu handler: **Toggle pause** runs X-Plane's pause command once.
    fn on_menu_item(&mut self, item: Option<MenuItemIndex>) {
        if item.is_none() || item != self.pause_item {
            return;
        }
        match &self.sim_pause_toggle_cmd {
            // `once` begins and ends the command straight away, like a quick key press.
            Some(pause_cmd) => pause_cmd.once(),
            None => log!("commands_example: the pause command wasn't found\n"),
        }
    }

    /// Build Plugins → Commands Example → Toggle pause. Logs and gives up on any failure.
    fn create_menu(&mut self) {
        let Some(plugins_menu) = get_plugin_menu_id() else {
            log!("commands_example: plugins menu unavailable\n");
            return;
        };
        let parent = match append_item_to(plugins_menu, "Commands Example") {
            Ok(item) => item,
            Err(err) => {
                log!("commands_example: could not add the menu: {err}\n");
                return;
            }
        };
        let mut menu = match Menu::create_with_plugin_handler(
            "Commands Example",
            Some(plugins_menu),
            parent.as_raw(),
            Self::on_menu_item,
        ) {
            Ok(menu) => menu,
            Err(err) => {
                log!("commands_example: could not create the menu: {err}\n");
                return;
            }
        };
        match menu.append_item("Toggle pause") {
            Ok(index) => self.pause_item = Some(index),
            Err(err) => log!("commands_example: could not add Toggle pause: {err}\n"),
        }
        self.menu = Some(menu);
    }
}

/// Example command callback handler function. This will be called when our custom
/// command is executed.
fn custom_command_handler(phase: CommandPhase) -> CommandHandlerResult {
    // if the command is just starting (as opposed to ending), log a message.
    if phase == CommandPhase::Begin {
        log!("commands_example: custom command BEGIN\n");
    } else if phase == CommandPhase::End {
        log!("commands_example: custom command END\n");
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
                log!("commands_example: failed to find pause command: {err}\n");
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
                log!("commands_example: failed to create command: {err}\n");
                None
            }
        };

        // Register a function callback for our custom command.
        if let Some(custom_command) = &self.custom_command {
            self.custom_handler =
                Some(custom_command.register_handler_fn(true, custom_command_handler));
        }

        // The pause command runs from the menu (see `on_menu_item`), not here.
        self.create_menu();
    }

    fn plugin_stop(&mut self) {
        self.menu = None;
        self.custom_handler = None;
        self.custom_command = None;
        self.sim_pause_toggle_cmd = None;
    }

    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
