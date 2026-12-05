//! Example plugin that demonstrates flight loops plus dataref creation,
//! lookup, read, and write operations.
//!
//! This plugin finds X-Planes dataref for elevation in meters. Also, it
//! creates a new dataref for elevation in feet. Every five seconds, the
//! plugin reads the elevation in meters, converts it to feet, writes the
//! converted value to the new dataref, and logs (to Log.txt) the elevation in feet.

use xplm_oxide::prelude::*;

/// The plugin's state: the flight loop and the datarefs it uses.
#[xplm_plugin(
    name = "Flight Loop with Datarefs Example in Rust",
    signature = "com.innermarker.xplm-oxide.flight_loop_with_datarefs_example",
    description = "A flight loop example that demonstrates creating, finding, reading, and writing datarefs.",
    new = FlightLoopWithDatarefsExample::new,
)]
pub struct FlightLoopWithDatarefsExample {
    // We want a flight loop. This will let us do some processing every so often
    // durring X-Plane's run. We can have the flight loop run every so many frames,
    // every so many seconds, or not at all.
    flight_loop: Option<FlightLoop>,

    // Datarefs are declared as fields of our plugin struct.
    elevation_meters_dr: Option<DataRefDouble>,

    // Here is a dataref that we will create/register outselves
    // I am using th style `_dr` suffix to indicate that this field is a dataref handle,
    // but this is just a convention and not required by xplm-oxide.
    elevation_feet_dr: Option<DataRefDouble>,
}

impl FlightLoopWithDatarefsExample {
    /// Called every 5 seconds by X-Plane.
    ///
    /// This callback has direct access to `&mut self`, allowing it to use cached
    /// dataref handles stored in plugin state without incurring the overhead of
    /// calling `DataRef::find()` on each invocation.
    fn flight_loop_callback_handler(
        &mut self,
        _elapsed_since_last_call: f32,
        _elapsed_since_any_loop: f32,
        _counter: i32,
    ) -> f32 {
        // Get the elevation dataref handle from the plugin state. If it is unavailable, log a message and skip this callback.
        let Some(elevation_meters_dr_h) = &self.elevation_meters_dr else {
            log_msg(
                "flight_loop_with_datarefs: elevation dataref unavailable; skipping callback\n",
            );
            return -1.0;
        };

        let elevation_meters_val: f64 = elevation_meters_dr_h.get();

        // The elevation dataref is in meters. Lets convert it to feet and log it.
        let elev_ft_val: f64 = elevation_meters_val * 3.28084;

        // Write the elevation in feet to our custom dataref.
        if let Some(elev_feet_dr) = &self.elevation_feet_dr {
            let _ = elev_feet_dr.set(elev_ft_val);
        }

        log_msg(&format!(
            "[5-second] callback called, elevation: {elev_ft_val} ft\n"
        ));

        -1.0
    }

    fn new() -> Self {
        Self {
            // In `new()`, we initialize our flight loop fields to `None`. We
            // will populate them in `plugin_start()`.
            flight_loop: None,

            // In `new()`, we initialize our dataref fields to `None`. We
            // will populate them in `plugin_start()`.
            elevation_meters_dr: None,
            elevation_feet_dr: None,
        }
    }
}

impl Plugin for FlightLoopWithDatarefsExample {
    fn plugin_start(&mut self) {
        // Find the dataref and store the handle in the plugin's state.
        self.elevation_meters_dr = match DataRefDouble::find("sim/flightmodel/position/elevation") {
            Ok(dr) => Some(dr),
            Err(err) => {
                log_msg(&format!(
                    "flight_loop_with_datarefs: failed to bind sim elevation dataref: {err}\n"
                ));
                None
            }
        };

        // register a new dataref for elevation in feet, and set it to the current
        // elevation in feet.
        self.elevation_feet_dr = match DataRefDouble::create(
            "innermarker/flight_loop_example/elevation_feet", // name
            0.0,                                              // initial value
        ) {
            Ok(dr) => Some(dr),
            Err(err) => {
                log_msg(&format!(
                    "flight_loop_with_datarefs: failed to create elevation_feet dataref: {err}\n"
                ));
                None
            }
        };

        // Create a flight loop that has access to the plugin state.
        //
        // As with the datarefs above, creating the flight loop can fail. Rather than
        // panicking (which would crash X-Plane), we log the error and return early.
        let flight_loop_callback = match FlightLoop::create_plugin_fn(
            FlightLoopPhase::AfterFlightModel,
            Self::flight_loop_callback_handler,
        ) {
            Ok(flight_loop) => flight_loop,
            Err(err) => {
                log_msg(&format!(
                    "flight_loop_with_datarefs: failed to create 5-second flight loop: {err}\n"
                ));
                return;
            }
        };

        // schedule the first call to happen in 5 seconds.
        flight_loop_callback.schedule_seconds(5.0, true);

        // Store the flight loop handle in the plugin's state
        self.flight_loop = Some(flight_loop_callback);
    }

    fn plugin_stop(&mut self) {
        self.flight_loop = None;
    }

    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
