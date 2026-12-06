//! The planes API: the user's aircraft, starting and changing flights, and the AI aircraft.
//!
//! **Plugins → Planes Example** has an item for each action. Every step is logged to `Log.txt` with
//! the prefix `planes:`.
//!
//! - **Log aircraft**: how many aircraft there are, who controls the AI ones, and each one's model.
//! - **Place at KSEA**, **Place in the air here**: move the user's aircraft.
//! - **New flight: KSEA runway 16L** / **New flight: in the air near KSEA**: start a new flight in
//!   this aircraft from a typed [`Flight`] description.
//! - **Update flight: night** / **Update flight: real weather**: change the current flight.
//! - **Reload this aircraft**: `set_users_aircraft` with the aircraft's own path.
//! - **Take AI aircraft: this aircraft as entry 0** / **… as entry 1**: take the AI aircraft,
//!   asking X-Plane to load this aircraft as the first or the second entry of the model list (an
//!   empty entry first). The log shows each slot's model afterwards. In X-Plane 12.4.4 neither
//!   loaded anything (see `PlanesAccess::acquire`); **AI aircraft 1: load this aircraft**
//!   (`set_aircraft_model`) is the way to load a model.
//! - **Release AI aircraft**, **AI aircraft 1: load this aircraft**, **AI aircraft 1: disable AI**,
//!   **Active aircraft: 2**.
//!
//! X-Plane's messages are logged as they arrive (`planes: X-Plane says PlaneLoaded(1)`, …). Loading
//! an aircraft makes X-Plane send them during the call, while the menu handler is still running;
//! the crate delivers them just after it returns.
//!
//! The aircraft used everywhere is the one you're flying, so the example works with any
//! installation. Starting or changing a flight is allowed from a menu handler, which is where all
//! of these run (see the `xplmwrap_planes` module docs for where else).

use std::path::{Path, PathBuf};

use xplm_oxide::prelude::*;

/// What a menu item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    LogAircraft,
    PlaceAtAirport,
    PlaceInAir,
    NewFlightRunway,
    NewFlightInAir,
    UpdateNight,
    UpdateRealWeather,
    ReloadAircraft,
    /// Take the AI aircraft, loading this aircraft as model list entry `entry`.
    TakeAiAircraft {
        entry: usize,
    },
    ReleaseAiAircraft,
    /// Needs the access `TakeAiAircraft` gets.
    WithAccess(AccessAction),
}

/// The actions that need access to the AI aircraft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AccessAction {
    LoadAiAircraft,
    DisableAi,
    SetActiveCount,
}

/// The menu, in order: each item's name and action.
const MENU: &[(&str, Action)] = &[
    ("Log aircraft", Action::LogAircraft),
    ("Place at KSEA", Action::PlaceAtAirport),
    ("Place in the air here", Action::PlaceInAir),
    ("New flight: KSEA runway 16L", Action::NewFlightRunway),
    ("New flight: in the air near KSEA", Action::NewFlightInAir),
    ("Update flight: night", Action::UpdateNight),
    ("Update flight: real weather", Action::UpdateRealWeather),
    ("Reload this aircraft", Action::ReloadAircraft),
    (
        "Take AI aircraft: this aircraft as entry 0",
        Action::TakeAiAircraft { entry: 0 },
    ),
    (
        "Take AI aircraft: this aircraft as entry 1",
        Action::TakeAiAircraft { entry: 1 },
    ),
    ("Release AI aircraft", Action::ReleaseAiAircraft),
    (
        "AI aircraft 1: load this aircraft",
        Action::WithAccess(AccessAction::LoadAiAircraft),
    ),
    (
        "AI aircraft 1: disable AI",
        Action::WithAccess(AccessAction::DisableAi),
    ),
    (
        "Active aircraft: 2",
        Action::WithAccess(AccessAction::SetActiveCount),
    ),
];

/// The plugin's state: its menu, and its access to the AI aircraft while it has it.
#[xplm_plugin(
    name = "Planes Example",
    signature = "com.innermarker.xplm-oxide.ex15_planes",
    description = "Starts flights, moves the user's aircraft and takes the AI aircraft, demonstrating xplm-oxide.",
    new = PlanesExample::new,
)]
pub struct PlanesExample {
    menu: Option<Menu>,
    /// Each menu item's index and action.
    items: Vec<(MenuItemIndex, Action)>,
    /// Exclusive access to the AI aircraft. Dropping it gives access back.
    access: Option<PlanesAccess>,
}

impl PlanesExample {
    fn new() -> Self {
        Self {
            menu: None,
            items: Vec::new(),
            access: None,
        }
    }

    /// The menu handler: find the item's action and run it.
    fn on_menu_item(&mut self, item: Option<MenuItemIndex>) {
        let action = self
            .items
            .iter()
            .find(|(index, _)| Some(*index) == item)
            .map(|&(_, action)| action);
        if let Some(action) = action {
            log!("planes: {action:?}\n");
            self.run(action);
        }
    }

    fn run(&mut self, action: Action) {
        match action {
            Action::LogAircraft => log_aircraft(),
            Action::PlaceAtAirport => log_err(place_user_at_airport("KSEA")),
            Action::PlaceInAir => place_in_air_here(),
            Action::NewFlightRunway => start_flight(runway_start()),
            Action::NewFlightInAir => start_flight(air_start()),
            Action::UpdateNight => {
                // `FlightUpdate` can gain fields later, so it's built from `default()`, then set.
                let mut night = FlightUpdate::default();
                night.time = Some(FlightTime::Preset(TimePreset::Night));
                update(&night);
            }
            Action::UpdateRealWeather => {
                let mut real_weather = FlightUpdate::default();
                real_weather.weather = Some(FlightWeather::Real);
                update(&real_weather);
            }
            Action::ReloadAircraft => {
                if let Some(model) = aircraft_model(USER_AIRCRAFT) {
                    log_err(set_users_aircraft(&model.path));
                }
            }
            Action::TakeAiAircraft { entry } => self.take_ai_aircraft(entry),
            Action::ReleaseAiAircraft => {
                // Dropping the access releases it.
                let had_it = self.access.take().is_some();
                log!("planes: released the AI aircraft (had them: {had_it})\n");
            }
            Action::WithAccess(action) => self.with_access(action),
        }
    }

    /// Take the AI aircraft, asking X-Plane to load this aircraft as model list entry `entry`
    /// (the entries before it empty, so they load nothing). Log which slot it went into: the SDK
    /// doesn't say whether entry 0 is the user's slot (0) or the first AI aircraft (1).
    fn take_ai_aircraft(&mut self, entry: usize) {
        let Some(model) = aircraft_model(USER_AIRCRAFT) else {
            log!("planes: the user's aircraft has no model\n");
            return;
        };
        let mut models: Vec<Option<&Path>> = vec![None; entry];
        models.push(Some(model.path.as_path()));
        let wait = || log!("planes: another plugin released the AI aircraft; take them again\n");
        match PlanesAccess::acquire_or_wait(&models, wait) {
            Ok(access) => {
                self.access = Some(access);
                log!(
                    "planes: took the AI aircraft, with {} as entry {entry}; slots now (a model may \
                     take a moment to load; Log aircraft again):\n",
                    model.file_name
                );
                log_aircraft();
            }
            Err(err) => log!("planes: could not take the AI aircraft: {err}\n"),
        }
    }

    /// The actions that need access to the AI aircraft.
    fn with_access(&self, action: AccessAction) {
        let Some(access) = &self.access else {
            log!("planes: take the AI aircraft first\n");
            return;
        };
        match action {
            AccessAction::LoadAiAircraft => {
                if let Some(model) = aircraft_model(USER_AIRCRAFT) {
                    log_err(access.set_aircraft_model(1, &model.path));
                }
            }
            AccessAction::DisableAi => log_err(access.disable_ai(1)),
            AccessAction::SetActiveCount => access.set_active_aircraft_count(2),
        }
        log_aircraft();
    }

    /// Build Plugins → Planes Example. Logs and gives up on any failure.
    fn create_menu(&mut self) {
        let Some(plugins_menu) = get_plugin_menu_id() else {
            log!("planes: plugins menu unavailable\n");
            return;
        };
        let parent = match append_item_to(plugins_menu, "Planes Example") {
            Ok(item) => item,
            Err(err) => {
                log!("planes: could not add the menu: {err}\n");
                return;
            }
        };
        let mut menu = match Menu::create_with_plugin_handler(
            "Planes Example",
            Some(plugins_menu),
            parent.as_raw(),
            Self::on_menu_item,
        ) {
            Ok(menu) => menu,
            Err(err) => {
                log!("planes: could not create the menu: {err}\n");
                return;
            }
        };
        for &(name, action) in MENU {
            match menu.append_item(name) {
                Ok(index) => self.items.push((index, action)),
                Err(err) => log!("planes: could not add {name:?}: {err}\n"),
            }
        }
        self.menu = Some(menu);
    }
}

/// Log the aircraft counts and every slot's model.
fn log_aircraft() {
    let count = count_aircraft();
    log!(
        "planes: {} aircraft, {} active, controller {:?}\n",
        count.total,
        count.active,
        count.controller
    );
    for index in 0..count.total {
        match aircraft_model(index) {
            Some(model) => log!(
                "planes:   {index}: {} ({})\n",
                model.file_name,
                model.path.display()
            ),
            None => log!("planes:   {index}: empty\n"),
        }
    }
}

/// Log an error, if there is one.
fn log_err<E: std::fmt::Display>(result: Result<(), E>) {
    if let Err(err) = result {
        log!("planes: failed: {err}\n");
    }
}

/// Place the user 600 m above where they are, flying at 60 m/s on their heading.
fn place_in_air_here() {
    let read = |name: &str| DataRefDouble::find(name).map(|dataref| dataref.get());
    let (Ok(latitude), Ok(longitude), Ok(elevation)) = (
        read("sim/flightmodel/position/latitude"),
        read("sim/flightmodel/position/longitude"),
        read("sim/flightmodel/position/elevation"),
    ) else {
        log!("planes: couldn't read the aircraft's position\n");
        return;
    };
    let heading = DataRefFloat::find("sim/flightmodel/position/psi").map_or(0.0, |psi| psi.get());
    place_user_at_location(
        latitude,
        longitude,
        to_f32(elevation + 600.0),
        heading,
        60.0,
    );
}

/// Narrow an elevation to the `f32` the SDK takes; metres keep well under a metre of precision.
// Rust has no lossy float conversion without `as`, and `f32::from` only widens.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "deliberately narrowing f64 to f32 for the SDK call"
)]
fn to_f32(value: f64) -> f32 {
    value as f32
}

/// The user's aircraft for a flight description: its path relative to the X-Plane folder, with
/// `/` separators (the flight format's convention, unlike `set_users_aircraft`'s full path).
fn this_aircraft() -> Option<AircraftSpec> {
    let model = aircraft_model(USER_AIRCRAFT)?;
    let system_path = PathBuf::from(FilePathUtilities::new().get_system_path());
    let relative = model.path.strip_prefix(&system_path).ok()?;
    Some(AircraftSpec::new(slash_separated(relative)))
}

fn slash_separated(path: &Path) -> String {
    let parts: Vec<String> = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.join("/")
}

/// This aircraft at the start of KSEA 16L, engines running, by day.
fn runway_start() -> Option<Flight> {
    let mut flight = Flight::new(
        this_aircraft()?,
        FlightStart::Runway {
            airport_id: "KSEA".to_owned(),
            runway: "16L".to_owned(),
            approach: RunwayApproach::Threshold,
        },
    );
    flight.engines_running = Some(true);
    flight.time = Some(FlightTime::Preset(TimePreset::Day));
    Some(flight)
}

/// This aircraft 900 m up, north of KSEA, heading south at its normal approach speed.
fn air_start() -> Option<Flight> {
    Some(Flight::new(
        this_aircraft()?,
        FlightStart::AirLatLon {
            latitude: 47.55,
            longitude: -122.31,
            elevation_m_msl: 900.0,
            heading_true: 180.0,
            speed: AirStartSpeed::NormalApproach,
            pitch_degrees: None,
        },
    ))
}

fn start_flight(flight: Option<Flight>) {
    let Some(flight) = flight else {
        log!("planes: couldn't describe this aircraft (is it outside the X-Plane folder?)\n");
        return;
    };
    match flight.to_json() {
        Ok(json) => log!("planes: starting {json}\n"),
        Err(err) => log!("planes: invalid flight: {err}\n"),
    }
    log_err(init_flight(&flight));
}

fn update(update: &FlightUpdate) {
    log_err(update_flight(update));
}

impl Plugin for PlanesExample {
    fn plugin_start(&mut self) {
        self.create_menu();
    }

    fn plugin_stop(&mut self) {
        self.access = None;
        self.menu = None;
    }

    fn plugin_enable(&mut self) {}

    /// X-Plane takes the AI aircraft back when the plugin is disabled; drop the handle to match.
    fn plugin_disable(&mut self) {
        self.access = None;
    }

    /// Another plugin asking for the AI aircraft: an example yields.
    fn plugin_receive_message(&mut self, msg: PluginMessage) {
        let message = XPLMMessage::from_raw(msg.message, msg.as_ptr());
        // X-Plane's messages about the aircraft (loaded, unloaded, livery). Those sent during a
        // menu action (e.g. Reload this aircraft) arrive just after the action finishes.
        if msg.from == XPLM_PLUGIN_XPLANE {
            match message {
                Some(known) => log!("planes: X-Plane says {known:?}\n"),
                None => log!("planes: X-Plane sent message {:#x}\n", msg.message),
            }
        }
        if matches!(message, Some(XPLMMessage::ReleasePlanes)) {
            log!(
                "planes: plugin {} asked for the AI aircraft; releasing\n",
                msg.from
            );
            self.access = None;
        }
    }
}
