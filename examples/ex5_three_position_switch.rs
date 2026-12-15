//! This example combines multiple concepts to implement a three-position switch.
//!
//! Some Cessna airplanes have a three-position master switch. The positions are:
//! - Off: battery and alternator are off
//! - Battery: battery is on, alternator is off
//! - Both: battery and alternator are both on
//!
//! In order to simulate this functiuonality in the plugin and the 3D model, we will need a few things.
//! 1. a dataref to track the switch positon. Blender visual animations will use this dataref.
//! 2. Write access to he battery and alternator (generator) datarefs from X-Plane. As the pilot moves
//!    the switch, we will update the battery and alternator datarefs to match the switch position.
//! 3. Commands to move the switch up or down one position. A designer in Blender would attach these commands
//!    to a manipulator in the 3D `cockpit.obj` file.
//!
//! Note that the handlers for the two commands change only the value of our custom dataref
//! for our three-position switch. In the flight loop is where we update the values for
//! the battery (`DataRefInt`) and the alternator (`DataRefIntArray`) based on the value of the
//! custom switch position dataref.
//!
//! The flight loop runs every frame, but only writes the battery and alternator when the switch
//! *moves*. Writing them every frame would take them away from everything else: the aircraft's
//! own battery switch would snap back as soon as it's clicked, and so would any other plugin's
//! change. (It would also log a line every frame.)
//!
//! The alternator dataref is called `generator_on` because it is used for both generators and
//! alternators in X-Plane. Also, the generator dataref refers to an integer array. We only care about
//! Alternator #1, which is the first element of that array. Setting that element to 1 turns the
//! alternator on, and setting it to 0 turns the alternator off.

use xplm_oxide::prelude::*;

#[xplm_plugin(
    name = "Three Position Switch Example",
    signature = "com.innermarker.xplm-oxide.three_position_switch_example",
    description = "An example plugin that demonstrates a three position switch using datarefs, commands, and a flight loop.",
    new = ThreePositionSwitchPlugin::new,
)]
struct ThreePositionSwitchPlugin {
    // Datarefs
    battery_on_dr: Option<DataRefInt>,
    alternator_on_dr: Option<DataRefIntArray>,
    switch_position_dr: Option<DataRefInt>,

    // Commands and handlers
    switch_up_cmd: Option<Command>,
    switch_down_cmd: Option<Command>,

    switch_up_cmd_handler: Option<CommandHandler>,
    switch_down_cmd_handler: Option<CommandHandler>,

    // Flight Loop
    flight_loop: Option<FlightLoop>,
    /// The switch position the flight loop last applied to the battery and alternator, so it only
    /// writes them when the switch moves. `None` until the first frame.
    applied_position: Option<i32>,
}

impl ThreePositionSwitchPlugin {
    pub fn new() -> Self {
        Self {
            // Datarefs
            battery_on_dr: None,
            alternator_on_dr: None,
            switch_position_dr: None,

            // Commands and handlers
            switch_up_cmd: None,
            switch_down_cmd: None,
            switch_up_cmd_handler: None,
            switch_down_cmd_handler: None,

            // Flight Loop
            flight_loop: None,
            applied_position: None,
        }
    }

    /// Switch up command handler.
    ///
    /// This moves the switch up one position, unless it's already in the top position.
    fn switch_up_command_handler(&mut self, phase: CommandPhase) -> CommandHandlerResult {
        // A good practice, dependng on what you are simulating, is to only handle commands on the "End" phase.
        // This way, if a command is held down, you only get one response when the command starts, and one
        // response when the command ends, rather than multiple responses as the command is held down.
        if phase == CommandPhase::End {
            // get the value for our custom switch position dataref. If it's unavailable, log a message and return.
            let Some(switch_position_dr) = &self.switch_position_dr else {
                log!(
                    "three_position_switch: switch up command handler: switch position dataref unavailable\n",
                );
                return CommandHandlerResult::Continue;
            };
            let current_position = switch_position_dr.get();

            // Adjust the switch position up or log a message if we are already in the top position.
            if current_position < 2 {
                // `saturating_add` can't overflow or panic, unlike the `+` operator. We already
                // know the switch isn't in the top position, so it always adds 1 here.
                let new_position = current_position.saturating_add(1);

                // update the dataref value
                match switch_position_dr.set(new_position) {
                    Ok(()) => {
                        log!("three_position_switch: switch moved up to position {new_position}\n");
                    }
                    Err(err) => {
                        log!("three_position_switch: could not move the switch up: {err}\n");
                    }
                }
            } else {
                log_to(
                    LogDestination::Both,
                    "three_position_switch: switch is already in top position; cannot move up\n",
                );
            }
        }

        CommandHandlerResult::Continue
    }

    /// Switch down command handler.
    ///
    /// This moves the switch down one position, unless it's already in the bottom position.
    fn switch_down_command_handler(&mut self, phase: CommandPhase) -> CommandHandlerResult {
        if phase == CommandPhase::End {
            // If the dataref is Some(...), get the dataref handle. If the dataref is None, log a message and return.
            let Some(switch_position_dr) = &self.switch_position_dr else {
                log!(
                    "three_position_switch: switch down command handler: switch position dataref unavailable\n",
                );
                return CommandHandlerResult::Continue;
            };

            // get the switch position value
            let current_position = switch_position_dr.get();
            if current_position > 0 {
                // As in the up handler, `saturating_sub` avoids any chance of overflow.
                let new_position = current_position.saturating_sub(1);

                // update the dataref value
                match switch_position_dr.set(new_position) {
                    Ok(()) => {
                        log!(
                            "three_position_switch: switch moved down to position {new_position}\n"
                        );
                    }
                    Err(err) => {
                        log!("three_position_switch: could not move the switch down: {err}\n");
                    }
                }
            } else {
                log_to(
                    LogDestination::Both,
                    "three_position_switch: switch is already in bottom position; cannot move down\n",
                );
            }
        }

        CommandHandlerResult::Continue
    }

    /// Set the battery and the first alternator (`1` on, `0` off).
    ///
    /// A dataref's `set` returns a `Result` (it fails if the dataref isn't writable), so each
    /// failure is logged rather than ignored.
    fn set_power(&self, battery: i32, alternator: i32) {
        if let Some(battery_on_dr) = &self.battery_on_dr
            && let Err(err) = battery_on_dr.set(battery)
        {
            log!("three_position_switch: could not set battery_on: {err}\n");
        }

        // Here, we are setting the first element (position 0) of an integer array dataref.
        if let Some(alternator_on_dr) = &self.alternator_on_dr
            && let Err(err) = alternator_on_dr.set(&[alternator], 0)
        {
            log!("three_position_switch: could not set generator_on[0]: {err}\n");
        }
    }

    /// Flight loop callback.
    fn flight_loop_handler(
        &mut self,
        _sec_last_call: f32,
        _sec_last_fl: f32,
        _counter: i32,
    ) -> f32 {
        // Get the current value of our custom switch position dataref. If it's unavailable,
        // log a message and return.
        let Some(switch_position_dr) = &self.switch_position_dr else {
            log!(
                "three_position_switch: flight loop handler: switch position dataref unavailable\n",
            );
            return 1.0; // try again in 1 second
        };
        let switch_pos_val = switch_position_dr.get();

        // Only act when the switch has moved since the last frame.
        match self.applied_position {
            // Unchanged: leave the battery and alternator alone.
            Some(applied) if applied == switch_pos_val => return -1.0,
            // First frame: remember the position without writing anything, so loading the plugin
            // doesn't switch off a battery the aircraft started with. (A real aircraft would set
            // the switch dataref from the battery state here instead.)
            None => {
                self.applied_position = Some(switch_pos_val);
                return -1.0;
            }
            Some(_) => self.applied_position = Some(switch_pos_val),
        }

        // Depending on the switch position, set the battery and alternator datarefs accordingly.
        if switch_pos_val == 0 {
            log_to!(
                LogDestination::Both,
                "three_position_switch: switch in OFF position\n"
            );
            // Off position: battery and alternator off
            self.set_power(0, 0);
        } else if switch_pos_val == 1 {
            log_to!(
                LogDestination::Both,
                "three_position_switch: switch in BATTERY position\n"
            );
            // Battery position: battery on, alternator off
            self.set_power(1, 0);
        } else if switch_pos_val == 2 {
            log_to!(
                LogDestination::Both,
                "three_position_switch: switch in BOTH position\n"
            );
            // Both position: battery and alternator on
            self.set_power(1, 1);
        } else {
            log_to(
                LogDestination::Both,
                &format!(
                    "three_position_switch: flight loop handler: invalid switch position value {switch_pos_val}\n"
                ),
            );
        }

        -1.0 // schedule next frame
    }
}

impl Plugin for ThreePositionSwitchPlugin {
    fn plugin_start(&mut self) {
        // Find the battery and alternator datarefs from X-Plane.
        self.battery_on_dr = match DataRefInt::find("sim/cockpit/electrical/battery_on") {
            Ok(dr) => Some(dr),
            Err(err) => {
                log_to(
                    LogDestination::Both,
                    &format!("three_position_switch: failed to find battery dataref: {err}\n"),
                );
                None
            }
        };

        // Note: there is not dataref for alternators. X-Plane uses the same dataref
        // for both generators and alternators
        self.alternator_on_dr = match DataRefIntArray::find("sim/cockpit/electrical/generator_on") {
            Ok(dr) => Some(dr),
            Err(err) => {
                log_to(
                    LogDestination::Both,
                    &format!("three_position_switch: failed to find alternator dataref: {err}\n"),
                );
                None
            }
        };

        // Create our custom dataref to track the switch position.
        self.switch_position_dr = match DataRefInt::create(
            "example_plugin/switches/master_switch_position",
            0,
        ) {
            Ok(dr) => Some(dr),
            Err(err) => {
                log_to(
                    LogDestination::Both,
                    &format!(
                        "three_position_switch: failed to create switch position dataref: {err}\n"
                    ),
                );
                None
            }
        };

        // Create commands and handlers for moving the switch up and down.
        self.switch_down_cmd = match Command::create(
            "example_plugin/switches/master_switch_down",
            "Move master switch down",
        ) {
            Ok(cmd) => Some(cmd),
            Err(err) => {
                log_to(
                    LogDestination::Both,
                    &format!(
                        "three_position_switch: failed to create switch down command: {err}\n"
                    ),
                );
                None
            }
        };
        // register handler
        if let Some(switch_down_cmd) = &self.switch_down_cmd {
            self.switch_down_cmd_handler = Some(
                switch_down_cmd.register_plugin_handler(true, Self::switch_down_command_handler),
            );
        }

        // Create a new commsnd
        self.switch_up_cmd = match Command::create(
            "example_plugin/switches/master_switch_up",
            "Move master switch up",
        ) {
            Ok(cmd) => Some(cmd),
            Err(err) => {
                log_to(
                    LogDestination::Both,
                    &format!("three_position_switch: failed to create switch up command: {err}\n"),
                );
                None
            }
        };
        // register handler
        if let Some(switch_up_cmd) = &self.switch_up_cmd {
            self.switch_up_cmd_handler =
                Some(switch_up_cmd.register_plugin_handler(true, Self::switch_up_command_handler));
        }

        // Create a flight loop that has access to the plugin state.
        //
        // Creating the flight loop can fail. A panic would crash X-Plane, so we log
        // the error and return early instead of calling `.expect()`. The commands
        // above still work; only the battery/alternator syncing is lost.
        let flight_loop_callback = match FlightLoop::create_plugin_fn(
            FlightLoopPhase::AfterFlightModel,
            Self::flight_loop_handler,
        ) {
            Ok(flight_loop) => flight_loop,
            Err(err) => {
                log_to(
                    LogDestination::Both,
                    &format!("three_position_switch: failed to create flight loop: {err}\n"),
                );
                return;
            }
        };

        // schedule the first call to happen in 5 seconds.
        flight_loop_callback.schedule_every_frame();

        // Store the flight loop handle in the plugin's state
        self.flight_loop = Some(flight_loop_callback);
    }

    fn plugin_stop(&mut self) {
        self.flight_loop = None;
        self.switch_up_cmd_handler = None;
        self.switch_down_cmd_handler = None;
        self.switch_up_cmd = None;
        self.switch_down_cmd = None;
        self.switch_position_dr = None;
        self.battery_on_dr = None;
        self.alternator_on_dr = None;
    }

    fn plugin_enable(&mut self) {}

    fn plugin_disable(&mut self) {}

    fn plugin_receive_message(&mut self, msg: xplm_oxide::PluginMessage) {
        log_to(
            LogDestination::Both,
            &format!("three_position_switch: received message:\n{msg:?}\n"),
        );
    }
}
