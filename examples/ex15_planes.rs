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
//! **Planes Example → Flight description** changes the current flight with the rest of the flight
//! description, and logs the datarefs that show it worked:
//!
//! - **Failures: one of each timed mode** / **Failures: fix everything**: four systems failing at a
//!   mean time, an exact time, a speed and an altitude (their failure datarefs become 1 to 4).
//! - **Weapons: Sidewinder on hardpoint 0**: for the F-14 (or any aircraft with that hardpoint).
//! - **AI aircraft: add a red-team one**: this aircraft again, as a combat AI aircraft.
//! - **Incursion: arm** / **execute** / **clear**: an aircraft (this one) holding short of the
//!   runway, then crossing it. In X-Plane 12.4.4 only arming had a visible effect (see
//!   `Incursion`).
//! - **Weather: storm here**: custom weather at the aircraft (a cumulonimbus layer, low pressure,
//!   gusty turbulent wind). **Update flight: real weather** puts the weather back.
//! - **Slung load: a wheel chock**: X-Plane's `chock_large.obj`, hung under the aircraft.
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

/// What an item in the Flight description submenu does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DescriptionAction {
    FailEachTimedMode,
    FixEverything,
    LoadSidewinder,
    AddRedTeamAi,
    Incursion(IncursionStep),
    StormHere,
    SlungLoad,
}

/// The three steps of a runway incursion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IncursionStep {
    Arm,
    Execute,
    Clear,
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

/// The Flight description submenu, in order. It's a submenu so the main menu fits on a small
/// screen.
const DESCRIPTION_MENU: &[(&str, DescriptionAction)] = &[
    (
        "Failures: one of each timed mode",
        DescriptionAction::FailEachTimedMode,
    ),
    ("Failures: fix everything", DescriptionAction::FixEverything),
    (
        "Weapons: Sidewinder on hardpoint 0",
        DescriptionAction::LoadSidewinder,
    ),
    (
        "AI aircraft: add a red-team one",
        DescriptionAction::AddRedTeamAi,
    ),
    (
        "Incursion: arm",
        DescriptionAction::Incursion(IncursionStep::Arm),
    ),
    (
        "Incursion: execute",
        DescriptionAction::Incursion(IncursionStep::Execute),
    ),
    (
        "Incursion: clear",
        DescriptionAction::Incursion(IncursionStep::Clear),
    ),
    ("Weather: storm here", DescriptionAction::StormHere),
    ("Slung load: a wheel chock", DescriptionAction::SlungLoad),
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
    /// The Flight description submenu, and each of its items' index and action. The submenu
    /// has its own handler: a handler only gets the item's index, and each menu numbers its items
    /// from 0.
    description_menu: Option<Menu>,
    description_items: Vec<(MenuItemIndex, DescriptionAction)>,
}

impl PlanesExample {
    fn new() -> Self {
        Self {
            menu: None,
            items: Vec::new(),
            access: None,
            description_menu: None,
            description_items: Vec::new(),
        }
    }

    /// The Flight description submenu's handler.
    fn on_description_item(&mut self, item: Option<MenuItemIndex>) {
        let action = self
            .description_items
            .iter()
            .find(|(index, _)| Some(*index) == item)
            .map(|&(_, action)| action);
        if let Some(action) = action {
            log!("planes: {action:?}\n");
            description::run(action);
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
        menu.append_separator();
        self.add_description_menu(&mut menu);
        self.menu = Some(menu);
    }

    /// Add the Flight description submenu to `menu`.
    fn add_description_menu(&mut self, menu: &mut Menu) {
        const TITLE: &str = "Flight description";
        let parent = match menu.append_item(TITLE) {
            Ok(parent) => parent,
            Err(err) => {
                log!("planes: could not add {TITLE:?}: {err}\n");
                return;
            }
        };
        let mut submenu = match Menu::create_with_plugin_handler(
            TITLE,
            Some(menu.id()),
            parent.as_raw(),
            Self::on_description_item,
        ) {
            Ok(submenu) => submenu,
            Err(err) => {
                log!("planes: could not create {TITLE:?}: {err}\n");
                return;
            }
        };
        for &(name, action) in DESCRIPTION_MENU {
            match submenu.append_item(name) {
                Ok(index) => self.description_items.push((index, action)),
                Err(err) => log!("planes: could not add {name:?}: {err}\n"),
            }
        }
        self.description_menu = Some(submenu);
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

/// A `double` dataref's value, if it exists.
fn read_double(name: &str) -> Option<f64> {
    DataRefDouble::find(name).ok().map(|dataref| dataref.get())
}

/// Place the user 600 m above where they are, flying at 60 m/s on their heading.
fn place_in_air_here() {
    let (Some(latitude), Some(longitude), Some(elevation)) = (
        read_double("sim/flightmodel/position/latitude"),
        read_double("sim/flightmodel/position/longitude"),
        read_double("sim/flightmodel/position/elevation"),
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
        // The submenu before the menu it hangs from.
        self.description_menu = None;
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

/// The Flight description submenu's actions: each builds a `FlightUpdate` with one part of the
/// flight description, sends it, and logs the datarefs that show whether X-Plane used it.
mod description {
    use xplm_oxide::prelude::*;

    use super::{DescriptionAction, IncursionStep, log_err, read_double, this_aircraft};

    pub fn run(action: DescriptionAction) {
        match action {
            DescriptionAction::FailEachTimedMode => fail_each_timed_mode(),
            DescriptionAction::FixEverything => {
                send_with(|update| {
                    update.failures = Some(Failures::new(true));
                });
                log_failures();
            }
            DescriptionAction::LoadSidewinder => send_with(|update| {
                update.weapons = vec![Weapon::new(0, "AIM_9M_Sidewinder.wpn")];
            }),
            DescriptionAction::AddRedTeamAi => add_red_team_ai(),
            DescriptionAction::Incursion(step) => incursion(step),
            DescriptionAction::StormHere => storm_here(),
            DescriptionAction::SlungLoad => slung_load(),
        }
    }

    /// Send an update with the fields `set` sets. `FlightUpdate` is `#[non_exhaustive]` (it gains
    /// fields as the format grows), so it's built from `default()`, then changed.
    fn send_with(set: impl FnOnce(&mut FlightUpdate)) {
        let mut update = FlightUpdate::default();
        set(&mut update);
        send(&update);
    }

    /// Check an update, log its JSON, and send it.
    fn send(update: &FlightUpdate) {
        match update.to_json() {
            Ok(json) => log!("planes: updating {json}\n"),
            Err(err) => log!("planes: invalid update: {err}\n"),
        }
        log_err(update_flight(update));
    }

    /// The failures this example sets, each with its dataref.
    const FAILURES: [(&str, &str); 4] = [
        ("vasi", "sim/operation/failures/rel_vasi"),
        ("rwy_lites", "sim/operation/failures/rel_rwy_lites"),
        ("fuel_water", "sim/operation/failures/rel_fuel_water"),
        ("door_open", "sim/operation/failures/rel_door_open"),
    ];

    /// Fix everything, then give four systems one timed mode each. The thresholds are far off,
    /// so nothing fails yet; the datarefs show the modes (1 to 4).
    fn fail_each_timed_mode() {
        let modes = [
            FailureMode::MeanTimeHours(1000.0),
            FailureMode::ExactTimeHours(1000.0),
            FailureMode::AtSpeedKnots(600.0),
            FailureMode::AtAltitudeFeet(45_000.0),
        ];
        let mut failures = Failures::new(true);
        failures.failures = FAILURES
            .iter()
            .zip(modes)
            .map(|(&(name, _), mode)| Failure::new(name, mode))
            .collect();
        send_with(|update| {
            update.failures = Some(failures);
        });
        log_failures();
    }

    fn log_failures() {
        for (name, dataref) in FAILURES {
            let mode = DataRefInt::find(dataref).ok().map(|dataref| dataref.get());
            log!("planes:   failure {name}: {mode:?}\n");
        }
    }

    fn add_red_team_ai() {
        let Some(aircraft) = this_aircraft() else {
            log!("planes: couldn't describe this aircraft\n");
            return;
        };
        send_with(|update| {
            update.ai_aircraft = vec![AiAircraft::new(aircraft, AiMission::CombatRed)];
        });
        super::log_aircraft();
    }

    fn incursion(step: IncursionStep) {
        let incursion = match (step, this_aircraft()) {
            (IncursionStep::Clear, _) => Incursion::Clear,
            (IncursionStep::Arm, Some(aircraft)) => Incursion::RunwayArm(aircraft),
            (IncursionStep::Execute, Some(aircraft)) => Incursion::RunwayExecute(aircraft),
            (_, None) => {
                log!("planes: couldn't describe this aircraft\n");
                return;
            }
        };
        send_with(|update| {
            update.incursion = Some(incursion);
        });
        // Arming loads the incursion aircraft into an AI slot, holding short of the runway.
        super::log_aircraft();
    }

    /// A storm defined at the aircraft: 5 km visibility, 995 mbar, a cumulonimbus layer and a
    /// gusty, turbulent wind.
    fn storm_here() {
        let (Some(latitude), Some(longitude)) = (
            read_double("sim/flightmodel/position/latitude"),
            read_double("sim/flightmodel/position/longitude"),
        ) else {
            log!("planes: couldn't read the aircraft's position\n");
            return;
        };
        let mut storm = CustomWeather::new(latitude, longitude, 0.0, 5.0);
        storm.altimeter_mbar = Some(995.0);
        storm.precipitation_ratio = Some(0.6);
        storm.clouds.push(FlightCloudLayer::new(
            CloudType::Cumulonimbus,
            0.6,
            3000.0,
            30_000.0,
        ));
        let mut wind = FlightWindLayer::new(2000.0, 20.0, 250.0);
        wind.gust_increase_kt = Some(10.0);
        wind.turbulence_ratio = Some(0.5);
        storm.wind.push(wind);
        let mut scenario = WeatherScenario::new(WeatherDefinition::Custom(storm));
        scenario.terrain = TerrainState::MediumWet;
        send_with(|update| {
            update.weather = Some(FlightWeather::Scenario(scenario));
        });
        // Expected: about 99500 Pa, cloud type 3 (cumulonimbus) in layer 0, and turbulence 0.5.
        log_dataref("sim/weather/region/sealevel_pressure_pas", 0);
        log_dataref("sim/weather/region/cloud_type", 3);
        log_dataref("sim/weather/region/turbulence", 3);
    }

    /// Hang X-Plane's large wheel chock under the aircraft, keeping the current payload and fuel
    /// (X-Plane needs both lists with any weight change).
    fn slung_load() {
        let nine = |name: &str| {
            DataRefFloatArray::find(name).map_or_else(
                |_| Vec::new(),
                |dataref| dataref.get(0, 9).into_iter().map(f64::from).collect(),
            )
        };
        let mut weight = FlightWeight::new(
            nine("sim/flightmodel/weight/m_stations"),
            nine("sim/flightmodel/weight/m_fuel"),
        );
        // Relative to the X-Plane folder, like the aircraft paths.
        weight.slung_load = Some(SlungLoad::new(
            "Resources/default scenery/sim objects/chocks/chock_large.obj",
            200.0,
        ));
        send_with(|update| {
            update.weight = Some(weight);
        });
        // The load's bounding box: all zeros if X-Plane didn't load the object.
        log_dataref("sim/flightmodel/misc/slung_load_max_xyz", 3);
    }

    /// Log a dataref: a float array's first `count` values, or (with `count` 0) a single int or
    /// float.
    fn log_dataref(name: &str, count: usize) {
        if count > 0 {
            let values = DataRefFloatArray::find(name)
                .ok()
                .map(|dataref| dataref.get(0, count));
            log!("planes:   {name}: {values:?}\n");
        } else if let Ok(dataref) = DataRefInt::find(name) {
            log!("planes:   {name}: {}\n", dataref.get());
        } else {
            let value = DataRefFloat::find(name).ok().map(|dataref| dataref.get());
            log!("planes:   {name}: {value:?}\n");
        }
    }
}
