//! This example plugin demonstrates the `XPLMNavigation` API.
//!
//! Once the sim is running (on the first flight loop after the plugin is enabled), it logs:
//! - The info of the first navaid in the database.
//! - The number of VORs in the database.
//! - The airport nearest to the user's aircraft.
//! - Every entry of the pilot's primary flight plan, and the pilot side flight plan text.
//!
//! To re-run the queries (e.g. after loading a flight plan into the FMS/GPS), disable and
//! re-enable the plugin from the Plugin Admin window.
//!
//! # Why not straight away
//!
//! X-Plane enables plugins during start-up, before it has finished loading the navaid database
//! (it loads it in the background). A search made then finds nothing, and, as seen in X-Plane
//! 12.4.4, the type searches (`find_first_navaid_of_type` and the others) then keep finding no
//! navaids of that type for the rest of the session, for every plugin. So the queries wait for the
//! first flight loop, which X-Plane runs only once a flight is loaded.

use xplm_oxide::prelude::*;

/// The plugin's state.
#[xplm_plugin(
    name = "Navigation Example",
    signature = "com.innermarker.xplm-oxide.navigation_demo",
    description = "A plugin showing the navaid database, FMS and GPS functions in XPLMNavigation.h.",
    new = NavigationDemoPlugin::new,
)]
pub struct NavigationDemoPlugin {
    /// Lat, Lon datarefs of the user's aircraft
    plane_lat: Option<DataRefDouble>,
    plane_lon: Option<DataRefDouble>,
    /// Runs the queries once, on the first flight loop after the plugin is enabled.
    query_loop: Option<FlightLoop>,
}

impl NavigationDemoPlugin {
    fn new() -> Self {
        Self {
            plane_lat: None,
            plane_lon: None,
            query_loop: None,
        }
    }

    /// The flight loop: run the queries once, then stop (returning 0 deactivates it).
    fn run_queries_once(&mut self, _: f32, _: f32, _: i32) -> f32 {
        self.log_navigation();
        0.0
    }

    /// Log a navaid's info.
    fn log_navaid(label: &str, info: &NavaidInfo) {
        dbg_xp!(
            "{label}: [{}] {} '{}' ({}) lat {:.4} lon {:.4} height {:.1} (unit unverified, metres?) freq {:.3} MHz / {:.1} kHz heading {:.1} in DSF region: {}",
            info.nav_ref.as_raw(),
            info.id,
            info.name,
            info.nav_type,
            info.latitude,
            info.longitude,
            info.height,
            info.frequency.get::<uom::si::frequency::megahertz>(),
            info.frequency.get::<uom::si::frequency::kilohertz>(),
            info.heading,
            info.in_loaded_dsf_region,
        );
    }

    /// The user's aircraft position, if the datarefs were found.
    // The SDK takes f32 lat/lon for nav searches, but the datarefs are doubles.
    #[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
    fn plane_position(&self) -> Option<(f32, f32)> {
        let lat = self.plane_lat.as_ref()?.get();
        let lon = self.plane_lon.as_ref()?.get();
        Some((lat as f32, lon as f32))
    }

    fn log_navigation(&self) {
        // First navaid in the database.
        match get_first_navaid() {
            Ok(nav_ref) => Self::log_navaid("First navaid", &nav_ref.get_info()),
            Err(e) => dbg_xp!("No first navaid: {e}"),
        }

        // Count the VORs, and log the first one to check frequency decoding.
        let mut vors = navaids_of_type(NavType::VOR);
        if let Some(first_vor) = vors.next() {
            Self::log_navaid("First VOR", &first_vor.get_info());
        }
        dbg_xp!("VOR count: {}", navaids_of_type(NavType::VOR).count());

        // Nearest airport to the user's aircraft.
        if let Some((latitude, longitude)) = self.plane_position() {
            let criteria = NavRefCriteria {
                latitude: Some(latitude),
                longitude: Some(longitude),
                nav_type: NavType::AIRPORT,
                ..Default::default()
            };
            match criteria.find_navaid() {
                Ok(nav_ref) => Self::log_navaid("Nearest airport", &nav_ref.get_info()),
                Err(e) => dbg_xp!("No nearest airport: {e}"),
            }
        } else {
            dbg_xp_msg!("Aircraft position datarefs unavailable.");
        }

        // Pilot primary flight plan.
        let count = count_fms_flight_plan_entries(FlightPlan::PilotPrimary);
        dbg_xp!(
            "Pilot primary flight plan: {count} entries, displayed {}, destination {}",
            get_displayed_fms_flight_plan_entry(FlightPlan::PilotPrimary),
            get_destination_fms_flight_plan_entry(FlightPlan::PilotPrimary),
        );
        for index in 0..count {
            let entry = get_fms_flight_plan_entry_info(FlightPlan::PilotPrimary, index);
            dbg_xp!(
                "  #{index}: {} ({}) alt {} ft lat {:.4} lon {:.4} nav_ref {:?}",
                entry.id,
                entry.nav_type,
                entry.altitude_ft,
                entry.latitude,
                entry.longitude,
                entry.nav_ref.map(|r| r.as_raw()),
            );
        }

        dbg_xp!(
            "Pilot flight plan text:\n{}",
            get_fms_flight_plan(Side::Pilot)
        );

        if let Some(nav_ref) = get_gps_destination() {
            Self::log_navaid("GPS destination", &nav_ref.get_info());
        } else {
            dbg_xp_msg!("No GPS destination.");
        }
    }
}

impl Plugin for NavigationDemoPlugin {
    fn plugin_start(&mut self) {
        self.plane_lat = match DataRefDouble::find("sim/flightmodel/position/latitude") {
            Ok(dr) => Some(dr),
            Err(e) => {
                dbg_xp!("Failed to find latitude dataref: {e}");
                None
            }
        };
        self.plane_lon = match DataRefDouble::find("sim/flightmodel/position/longitude") {
            Ok(dr) => Some(dr),
            Err(e) => {
                dbg_xp!("Failed to find longitude dataref: {e}");
                None
            }
        };
        self.query_loop = match FlightLoop::create_plugin_fn(
            FlightLoopPhase::AfterFlightModel,
            Self::run_queries_once,
        ) {
            Ok(flight_loop) => Some(flight_loop),
            Err(e) => {
                dbg_xp!("Failed to create the query flight loop: {e}");
                None
            }
        };
    }

    fn plugin_stop(&mut self) {
        self.query_loop = None;
        self.plane_lat = None;
        self.plane_lon = None;
    }

    fn plugin_enable(&mut self) {
        // Not now: at start-up the navaid database may still be loading (see the module docs).
        if let Some(query_loop) = &self.query_loop {
            query_loop.schedule_loops(1, true);
        }
    }

    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
