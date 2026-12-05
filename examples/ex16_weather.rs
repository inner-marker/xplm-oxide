//! The weather API: read the weather and METARs, and set (then erase) weather of your own.
//!
//! **Plugins → Weather Example** has an item for each action. Every step is logged to `Log.txt`
//! with the prefix `weather:`.
//!
//! - **Log weather here**: the simulated weather at the aircraft.
//! - **Log nearest METAR**: the last downloaded METAR for the nearest airport (none unless real
//!   weather is on).
//! - **Fog at nearest airport** / **Erase nearest airport**: replace that airport's weather with
//!   fog, then give it back to its other sources.
//! - **Storm here** / **Erase storm**: add a rainy, windy report at the aircraft, then remove it
//!   (from exactly the same coordinates, as the SDK requires).
//!
//! # Why a flight loop
//!
//! The SDK wants every weather call made from a flight loop in the *before flight model* phase,
//! not from a menu handler. So the menu handler only records what to do, and schedules that flight
//! loop for the next frame; the flight loop does it. Setting weather is **experimental** in the
//! SDK.

use xplm_oxide::prelude::*;

/// What a menu item asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    LogWeatherHere,
    LogNearestMetar,
    FogAtNearestAirport,
    EraseNearestAirport,
    StormHere,
    EraseStorm,
}

/// The menu, in order: each item's name and action.
const MENU: &[(&str, Action)] = &[
    ("Log weather here", Action::LogWeatherHere),
    ("Log nearest METAR", Action::LogNearestMetar),
    ("Fog at nearest airport", Action::FogAtNearestAirport),
    ("Erase nearest airport", Action::EraseNearestAirport),
    ("Storm here", Action::StormHere),
    ("Erase storm", Action::EraseStorm),
];

/// Add to this plugin's reports, and change the weather now rather than at the next
/// recalculation, so the result is visible straight away.
const NOW: WeatherUpdateMode = WeatherUpdateMode {
    incremental: true,
    immediately: true,
};

/// The plugin's state.
#[xplm_plugin(
    name = "Weather Example",
    signature = "com.innermarker.xplm-oxide.ex16_weather",
    description = "Reads the weather and METARs, and sets and erases weather, demonstrating xplm-oxide.",
    new = WeatherExample::new,
)]
pub struct WeatherExample {
    menu: Option<Menu>,
    /// Each menu item's index and action.
    items: Vec<(MenuItemIndex, Action)>,
    /// The before-flight-model flight loop that does the actions.
    flight_loop: Option<FlightLoop>,
    /// The action waiting for the flight loop.
    pending: Option<Action>,
    /// Where the storm was set, so it can be erased at exactly the same coordinates.
    storm_at: Option<(f64, f64)>,
    /// The airport given fog, so it can be erased.
    fog_at: Option<String>,
}

impl WeatherExample {
    fn new() -> Self {
        Self {
            menu: None,
            items: Vec::new(),
            flight_loop: None,
            pending: None,
            storm_at: None,
            fog_at: None,
        }
    }

    /// The menu handler: record the action and run the flight loop on the next frame.
    fn on_menu_item(&mut self, item: Option<MenuItemIndex>) {
        let action = self
            .items
            .iter()
            .find(|(index, _)| Some(*index) == item)
            .map(|&(_, action)| action);
        if let (Some(action), Some(flight_loop)) = (action, &self.flight_loop) {
            self.pending = Some(action);
            flight_loop.schedule_loops(1, true);
        }
    }

    /// The before-flight-model flight loop: do the pending action, then stop until the next one.
    fn on_flight_loop(&mut self, _: f32, _: f32, _: i32) -> f32 {
        if let Some(action) = self.pending.take() {
            log!("weather: {action:?}\n");
            self.run(action);
        }
        0.0 // don't call again until the menu schedules it
    }

    fn run(&mut self, action: Action) {
        let Some(here) = aircraft_position() else {
            log!("weather: couldn't read the aircraft's position\n");
            return;
        };
        match action {
            Action::LogWeatherHere => log_weather(&weather_at_location(here.0, here.1, here.2)),
            Action::LogNearestMetar => {
                if let Some(id) = nearest_airport(here) {
                    match metar_for_airport(&id) {
                        Ok(Some(metar)) => log!("weather: METAR {metar}\n"),
                        Ok(None) => log!("weather: no METAR for {id} (is real weather on?)\n"),
                        Err(err) => log!("weather: {err}\n"),
                    }
                }
            }
            Action::FogAtNearestAirport => self.fog_at_nearest_airport(here),
            Action::EraseNearestAirport => self.erase_fog(),
            Action::StormHere => self.storm_here(here),
            Action::EraseStorm => self.erase_storm(),
        }
    }

    fn fog_at_nearest_airport(&mut self, here: (f64, f64, f64)) {
        let Some(id) = nearest_airport(here) else {
            return;
        };
        // Fog: little visibility, and the dewpoint at the temperature (saturated air).
        let fog = WeatherInfo {
            temperature_c: Some(10.0),
            dewpoint_c: Some(10.0),
            visibility_m: 300.0,
            ..WeatherInfo::default()
        };
        update_weather(NOW, |batch| {
            if let Err(err) = batch.set_at_airport(&id, &fog) {
                log!("weather: {err}\n");
            }
        });
        log!("weather: fog set at {id}\n");
        self.fog_at = Some(id);
    }

    fn erase_fog(&mut self) {
        let Some(id) = self.fog_at.take() else {
            log!("weather: no fog to erase\n");
            return;
        };
        update_weather(NOW, |batch| {
            if let Err(err) = batch.erase_at_airport(&id) {
                log!("weather: {err}\n");
            }
        });
        log!("weather: erased {id}\n");
    }

    fn storm_here(&mut self, (latitude, longitude, elevation): (f64, f64, f64)) {
        let mut storm = WeatherInfo {
            visibility_m: 2_000.0,
            precipitation_ratio: 0.8,
            ..WeatherInfo::default()
        };
        // A strong, gusty wind from the south-west, 1 000 m above the aircraft.
        storm.wind_layers[0] = Some(WindLayer {
            altitude_msl_m: to_f32(elevation) + 1_000.0,
            speed_m_per_s: 20.0,
            direction_true: 225.0,
            gust_speed_m_per_s: 30.0,
            shear_degrees: 20.0,
            turbulence: 0.5,
        });
        update_weather(NOW, |batch| {
            batch.set_at_location(latitude, longitude, elevation, &storm);
        });
        log!("weather: storm set at {latitude}, {longitude}\n");
        self.storm_at = Some((latitude, longitude));
    }

    fn erase_storm(&mut self) {
        let Some((latitude, longitude)) = self.storm_at.take() else {
            log!("weather: no storm to erase\n");
            return;
        };
        update_weather(NOW, |batch| batch.erase_at_location(latitude, longitude));
        log!("weather: storm erased at {latitude}, {longitude}\n");
    }

    /// Build Plugins → Weather Example. Logs and gives up on any failure.
    fn create_menu(&mut self) {
        let Some(plugins_menu) = get_plugin_menu_id() else {
            log!("weather: plugins menu unavailable\n");
            return;
        };
        let parent = match append_item_to(plugins_menu, "Weather Example") {
            Ok(item) => item,
            Err(err) => {
                log!("weather: could not add the menu: {err}\n");
                return;
            }
        };
        let mut menu = match Menu::create_with_plugin_handler(
            "Weather Example",
            Some(plugins_menu),
            parent.as_raw(),
            Self::on_menu_item,
        ) {
            Ok(menu) => menu,
            Err(err) => {
                log!("weather: could not create the menu: {err}\n");
                return;
            }
        };
        for &(name, action) in MENU {
            match menu.append_item(name) {
                Ok(index) => self.items.push((index, action)),
                Err(err) => log!("weather: could not add {name:?}: {err}\n"),
            }
        }
        self.menu = Some(menu);
    }
}

/// Log the main numbers, and the defined wind layers.
fn log_weather(weather: &WeatherAtLocation) {
    let info = &weather.info;
    log!(
        "weather: detailed {}; temperature {:?} C, dewpoint {:?} C, pressure {:?} Pa (sea level {} \
         Pa); visibility {} m, precipitation {}; wind {} m/s from {}\n",
        weather.detailed,
        info.temperature_c,
        info.dewpoint_c,
        info.pressure_pa,
        info.pressure_sea_level_pa,
        info.visibility_m,
        info.precipitation_ratio,
        info.wind_speed_m_per_s,
        info.wind_direction_true
    );
    for (index, layer) in info.wind_layers.iter().enumerate() {
        if let Some(layer) = layer {
            log!(
                "weather:   wind layer {index}: {} m/s from {} at {} m\n",
                layer.speed_m_per_s,
                layer.direction_true,
                layer.altitude_msl_m
            );
        }
    }
}

/// The aircraft's latitude, longitude (degrees) and elevation (metres MSL).
fn aircraft_position() -> Option<(f64, f64, f64)> {
    let read = |name: &str| DataRefDouble::find(name).ok().map(|dataref| dataref.get());
    Some((
        read("sim/flightmodel/position/latitude")?,
        read("sim/flightmodel/position/longitude")?,
        read("sim/flightmodel/position/elevation")?,
    ))
}

/// The ID of the airport nearest `(latitude, longitude, _)`, logging when there's none.
fn nearest_airport((latitude, longitude, _): (f64, f64, f64)) -> Option<String> {
    let criteria = NavRefCriteria {
        latitude: Some(to_f32(latitude)),
        longitude: Some(to_f32(longitude)),
        nav_type: NavType::AIRPORT,
        ..NavRefCriteria::default()
    };
    match criteria.find_navaid() {
        Ok(navaid) => Some(navaid.get_info().id),
        Err(err) => {
            log!("weather: no airport found nearby: {err:?}\n");
            None
        }
    }
}

/// Narrow to the `f32` the navaid search and wind layers take; well within their precision.
// Rust has no lossy float conversion without `as`, and `f32::from` only widens.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "deliberately narrowing f64 to f32 for the SDK"
)]
fn to_f32(value: f64) -> f32 {
    value as f32
}

impl Plugin for WeatherExample {
    fn plugin_start(&mut self) {
        // The flight loop reaches the plugin struct through `create_plugin_fn`; it only runs when
        // the menu schedules it, never inside the menu handler, so the struct is free then.
        match FlightLoop::create_plugin_fn(FlightLoopPhase::BeforeFlightModel, Self::on_flight_loop)
        {
            Ok(flight_loop) => self.flight_loop = Some(flight_loop),
            Err(err) => log!("weather: could not create the flight loop: {err}\n"),
        }
        self.create_menu();
    }

    fn plugin_stop(&mut self) {
        self.menu = None;
        self.flight_loop = None;
    }

    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
