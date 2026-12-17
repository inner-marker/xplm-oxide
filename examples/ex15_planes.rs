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
    /// TEMPORARY (plan 36 probe): the Probe submenu and its group submenus, kept alive while the
    /// plugin runs; and each item's group letter (`-` for the Probe submenu itself), its index in
    /// that menu, and what it does. Each menu numbers its items from 0, so the group tells them
    /// apart.
    probe_menus: Vec<Menu>,
    probe_items: Vec<(char, MenuItemIndex, probe::Item)>,
}

impl PlanesExample {
    fn new() -> Self {
        Self {
            menu: None,
            items: Vec::new(),
            access: None,
            description_menu: None,
            description_items: Vec::new(),
            probe_menus: Vec::new(),
            probe_items: Vec::new(),
        }
    }

    /// TEMPORARY (plan 36 probe): the handler for group `GROUP`'s submenu (`-` is the Probe
    /// submenu itself).
    fn on_probe_item<const GROUP: char>(&mut self, item: Option<MenuItemIndex>) {
        let found = self
            .probe_items
            .iter()
            .find(|&&(group, index, _)| group == GROUP && Some(index) == item)
            .map(|&(_, _, found)| found);
        if let Some(found) = found {
            probe::run(found);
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
        self.add_probe_menu(&mut menu);
        self.menu = Some(menu);
    }

    /// TEMPORARY (plan 36 probe): add the Probe submenu to `menu`: **Log state again**, then a
    /// submenu per probe group (the probes whose IDs start with that letter), so no menu runs off
    /// the screen.
    fn add_probe_menu(&mut self, menu: &mut Menu) {
        /// Each group's letter, title, and its submenu's handler.
        type Handler = fn(&mut PlanesExample, Option<MenuItemIndex>);
        const GROUPS: [(char, &str, Handler); 5] = [
            ('L', "L: livery_index", PlanesExample::on_probe_item::<'L'>),
            (
                'T',
                "T: real weather time_source",
                PlanesExample::on_probe_item::<'T'>,
            ),
            (
                'E',
                "E: start_with_running_engines",
                PlanesExample::on_probe_item::<'E'>,
            ),
            (
                'W',
                "W: legacy payload and CG",
                PlanesExample::on_probe_item::<'W'>,
            ),
            ('S', "S: slung load", PlanesExample::on_probe_item::<'S'>),
        ];
        let Some(mut probe_menu) = submenu_of(menu, "Probe (plan 36)", Self::on_probe_item::<'-'>)
        else {
            return;
        };
        match probe_menu.append_item("Log state again") {
            Ok(index) => self.probe_items.push(('-', index, probe::Item::LogState)),
            Err(err) => log!("planes: could not add \"Log state again\": {err}\n"),
        }
        probe_menu.append_separator();
        for (group, title, handler) in GROUPS {
            let Some(mut submenu) = submenu_of(&mut probe_menu, title, handler) else {
                continue;
            };
            for (name, item) in probe::items(group) {
                match submenu.append_item(name) {
                    Ok(index) => self.probe_items.push((group, index, item)),
                    Err(err) => log!("planes: could not add {name:?}: {err}\n"),
                }
            }
            self.probe_menus.push(submenu);
        }
        self.probe_menus.push(probe_menu);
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

/// TEMPORARY (plan 36 probe): append `title` to `menu` and make it a submenu with `handler`.
/// Logs and returns `None` on failure.
fn submenu_of(
    menu: &mut Menu,
    title: &str,
    handler: fn(&mut PlanesExample, Option<MenuItemIndex>),
) -> Option<Menu> {
    let parent = menu
        .append_item(title)
        .map_err(|err| log!("planes: could not add {title:?}: {err}\n"))
        .ok()?;
    Menu::create_with_plugin_handler(title, Some(menu.id()), parent.as_raw(), handler)
        .map_err(|err| log!("planes: could not create {title:?}: {err}\n"))
        .ok()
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

/// TEMPORARY (plan 36): sends hand-written flight JSON with the keys X-Plane reads but Laminar's
/// page doesn't list, and logs X-Plane's answer and the datarefs that show whether a key did
/// anything (X-Plane silently ignores keys it doesn't know). Removed after the in-sim run.
mod probe {
    use serde_json::{Value, json};
    use xplm_oxide::prelude::*;

    /// A Probe submenu item: one probe, or logging the datarefs again.
    #[derive(Debug, Clone, Copy)]
    pub enum Item {
        Probe(usize),
        LogState,
    }

    /// Whether a probe starts a new flight or changes the current one.
    #[derive(Clone, Copy)]
    enum Call {
        Init,
        Update,
    }

    /// One probe: its menu name (starting with its ID from plan 36, which the log repeats), the
    /// call, and its JSON.
    struct Probe {
        name: &'static str,
        call: Call,
        body: fn() -> Value,
    }

    /// Laminar's Cessna 172 SP, relative to the X-Plane folder. Its liveries (in its `liveries/`
    /// folder) are `full_white`, `old_style`, `scratches`, `waves` and `xplane10`.
    const C172: &str = "Aircraft/Laminar Research/Cessna 172 SP/Cessna_172SP.acf";
    /// Laminar's Sikorsky S-76, a helicopter, for the slung load probes (round 2 showed the C172
    /// takes the load's object but doesn't hang it).
    const S76: &str = "Aircraft/Laminar Research/Sikorsky S-76/S-76C.acf";
    /// X-Plane's large wheel chock, the slung load `ex15` already uses.
    const CHOCK: &str = "Resources/default scenery/sim objects/chocks/chock_large.obj";

    // One probe per line reads as a table; rustfmt would spread each over five lines.
    #[rustfmt::skip]
    const PROBES: &[Probe] = &[
        Probe { name: "L1 init: C172 on 16L, livery_index 1", call: Call::Init, body: || runway(&json!({"path": C172, "livery_index": 1}), &[]) },
        Probe { name: "L2 init: C172 on 16L, livery_index 99", call: Call::Init, body: || runway(&json!({"path": C172, "livery_index": 99}), &[]) },
        Probe { name: "L3 init: C172 on 16L, livery waves + livery_index 1", call: Call::Init, body: || runway(&json!({"path": C172, "livery": "waves", "livery_index": 1}), &[]) },
        Probe { name: "T1 update: real weather, time_source sim_clock", call: Call::Update, body: || json!({"weather": {"use_real_weather": true, "time_source": "sim_clock"}}) },
        Probe { name: "T2 update: real weather, time_source real_world", call: Call::Update, body: || json!({"weather": {"use_real_weather": true, "time_source": "real_world"}}) },
        Probe { name: "T3 update: real weather, time_source tomorrow (invalid)", call: Call::Update, body: || json!({"weather": {"use_real_weather": true, "time_source": "tomorrow"}}) },
        Probe { name: "E0 init: C172 on 16L, no engine keys (control)", call: Call::Init, body: || runway(&json!({"path": C172}), &[]) },
        Probe { name: "E1 init: C172 on 16L, top-level start_with_running_engines false", call: Call::Init, body: || runway(&json!({"path": C172}), &[("start_with_running_engines", json!(false))]) },
        Probe { name: "E2 init: C172 on 16L, runway_start.start_with_running_engines false", call: Call::Init, body: || json!({"aircraft": {"path": C172}, "runway_start": {"airport_id": "KSEA", "runway": "16L", "start_with_running_engines": false}}) },
        Probe { name: "E3 init: C172 on the ground at 16L (lle), no engine keys (control)", call: Call::Init, body: || ground(&[], &[]) },
        Probe { name: "E4 init: C172 on the ground (lle), top-level start_with_running_engines true", call: Call::Init, body: || ground(&[("start_with_running_engines", json!(true))], &[]) },
        Probe { name: "E5 init: C172 on the ground (lle), lle_ground_start.start_with_running_engines true", call: Call::Init, body: || ground(&[], &[("start_with_running_engines", json!(true))]) },
        Probe { name: "E6 update: top-level start_with_running_engines false", call: Call::Update, body: || json!({"start_with_running_engines": false}) },
        Probe { name: "W1 update: weight, fuel + legacy payload 150 kg, CG 0.1 m (no payload array)", call: Call::Update, body: || weight(false, &[("legacy_payload_weight_in_kilograms", 150.0), ("legacy_cg_offset_in_meters", 0.1)]) },
        Probe { name: "W2 update: weight, both arrays + legacy payload 150 kg, CG 0.1 m", call: Call::Update, body: || weight(true, &[("legacy_payload_weight_in_kilograms", 150.0), ("legacy_cg_offset_in_meters", 0.1)]) },
        Probe { name: "W3 update: weight, fuel + legacy payload 120 kg only (no CG)", call: Call::Update, body: || weight(false, &[("legacy_payload_weight_in_kilograms", 120.0)]) },
        Probe { name: "S1 update: weight, both arrays + flat slung_load_obj_path, slung_weight 200 kg", call: Call::Update, body: || with(weight(true, &[("slung_weight_in_kilograms", 200.0)]), &["weight"], "slung_load_obj_path", json!(CHOCK)) },
        Probe { name: "S2 update: weight, both arrays + slung_load {path_to_obj, slung_weight 200 kg}", call: Call::Update, body: || with(weight(true, &[]), &["weight"], "slung_load", json!({"path_to_obj": CHOCK, "slung_weight_in_kilograms": 200.0})) },
        Probe { name: "S3 update: top-level slung_load_obj_path + slung_weight 200 kg", call: Call::Update, body: || json!({"slung_load_obj_path": CHOCK, "slung_weight_in_kilograms": 200.0}) },
        // Round 2 (after the first run): controls and the questions it left open.
        Probe { name: "L4 init: C172 on 16L, livery waves only (control for the name)", call: Call::Init, body: || runway(&json!({"path": C172, "livery": "waves"}), &[]) },
        Probe { name: "L5 init: C172 on 16L, livery_index 2", call: Call::Init, body: || runway(&json!({"path": C172, "livery_index": 2}), &[]) },
        Probe { name: "T4 update: real weather, time_source sim_clock (after T2's 0)", call: Call::Update, body: || json!({"weather": {"use_real_weather": true, "time_source": "sim_clock"}}) },
        Probe { name: "E7 init: C172 on the ground (lle), top-level start_with_running_engines false", call: Call::Init, body: || ground(&[("start_with_running_engines", json!(false))], &[]) },
        Probe { name: "W4 update: weight, fuel + legacy payload 150 kg, CG -0.3 m", call: Call::Update, body: || weight(false, &[("legacy_payload_weight_in_kilograms", 150.0), ("legacy_cg_offset_in_meters", -0.3)]) },
        Probe { name: "W5 update: weight, fuel + legacy payload 150 kg, CG +0.3 m", call: Call::Update, body: || weight(false, &[("legacy_payload_weight_in_kilograms", 150.0), ("legacy_cg_offset_in_meters", 0.3)]) },
        Probe { name: "S0 update: documented slung_load {path_to_obj, weight_in_kilograms 200} (control)", call: Call::Update, body: || with(weight(true, &[]), &["weight"], "slung_load", json!({"path_to_obj": CHOCK, "weight_in_kilograms": 200.0})) },
        Probe { name: "S4 update: after S0, weight arrays + slung_weight 50 kg (changes the load's weight?)", call: Call::Update, body: || weight(true, &[("slung_weight_in_kilograms", 50.0)]) },
        // Round 3: the slung load probes again, on a helicopter.
        Probe { name: "S5 init: S-76 helicopter on 16L (then rerun S0, S4, S1, S3)", call: Call::Init, body: || runway(&json!({"path": S76}), &[]) },
    ];

    /// Group `group`'s submenu: the probes whose IDs start with that letter.
    pub fn items(group: char) -> Vec<(&'static str, Item)> {
        PROBES
            .iter()
            .enumerate()
            .filter(|(_, probe)| probe.name.starts_with(group))
            .map(|(index, probe)| (probe.name, Item::Probe(index)))
            .collect()
    }

    /// Run a submenu item.
    pub fn run(item: Item) {
        match item {
            Item::Probe(index) => send(index),
            Item::LogState => log_state(),
        }
    }

    /// Send probe `index`, then log X-Plane's result and the datarefs.
    fn send(index: usize) {
        let Some(probe) = PROBES.get(index) else {
            return;
        };
        let json = (probe.body)().to_string();
        log!("planes: probe {}\nplanes: probe json {json}\n", probe.name);
        let result = match probe.call {
            Call::Init => init_flight_json(&json),
            Call::Update => update_flight_json(&json),
        };
        match result {
            Ok(()) => log!("planes: probe result: accepted\n"),
            Err(err) => log!("planes: probe result: {err}\n"),
        }
        log_state();
    }

    /// Log the datarefs that show each key's effect.
    fn log_state() {
        log!(
            "planes: probe state: livery_index {:?}, livery_path {:?}, rwx_time_source {:?} \
             (0 real world, 1 sim clock), weather_source {:?}, ENGN_running[0..2] {:?}, \
             m_fixed {:?}, m_stations[0..4] {:?}, cgz_ref_to_default {:?}, m_jettison {:?}, \
             acf_jett_is_slung {:?}, slung_load_max_xyz {:?}, jett_len {:?}, \
             sling_hook_force {:?}\n",
            int("sim/aircraft/view/acf_livery_index"),
            text("sim/aircraft/view/acf_livery_path"),
            int("sim/weather/region/rwx_time_source"),
            int("sim/weather/region/weather_source"),
            DataRefIntArray::find("sim/flightmodel/engine/ENGN_running")
                .ok()
                .map(|dataref| dataref.get(0, 2)),
            float("sim/flightmodel/weight/m_fixed"),
            floats("sim/flightmodel/weight/m_stations", 4),
            float("sim/flightmodel/misc/cgz_ref_to_default"),
            float("sim/flightmodel/weight/m_jettison"),
            int("sim/aircraft/overflow/acf_jett_is_slung"),
            floats("sim/flightmodel/misc/slung_load_max_xyz", 3),
            float("sim/flightmodel/misc/jett_len"),
            float("sim/flightmodel/misc/sling_hook_force"),
        );
    }

    fn int(name: &str) -> Option<i32> {
        DataRefInt::find(name).ok().map(|dataref| dataref.get())
    }

    fn float(name: &str) -> Option<f32> {
        DataRefFloat::find(name).ok().map(|dataref| dataref.get())
    }

    fn floats(name: &str, count: usize) -> Option<Vec<f32>> {
        DataRefFloatArray::find(name)
            .ok()
            .map(|dataref| dataref.get(0, count))
    }

    /// A byte-array dataref holding a string, up to its first NUL (256 bytes is plenty for a
    /// livery path).
    fn text(name: &str) -> Option<String> {
        let bytes = DataRefByteArray::find(name).ok()?.get(0, 256);
        let end = bytes
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(bytes.len());
        Some(String::from_utf8_lossy(bytes.get(..end)?).into_owned())
    }

    /// `value` with `key` set to `entry` inside the object at `path` (a list of keys from the
    /// top). Only objects get keys; anything else is left as it is (indexing would panic).
    fn with(mut value: Value, path: &[&str], key: &str, entry: Value) -> Value {
        let mut object = value.as_object_mut();
        for step in path {
            object = object
                .and_then(|map| map.get_mut(*step))
                .and_then(Value::as_object_mut);
        }
        if let Some(map) = object {
            let _previous = map.insert(key.to_owned(), entry);
        }
        value
    }

    /// `aircraft` at the start of KSEA 16L, with `top_level` keys added to the flight.
    fn runway(aircraft: &Value, top_level: &[(&str, Value)]) -> Value {
        let flight = json!({
            "aircraft": aircraft,
            "runway_start": {"airport_id": "KSEA", "runway": "16L"},
        });
        top_level.iter().fold(flight, |flight, (key, entry)| {
            with(flight, &[], key, entry.clone())
        })
    }

    /// The C172 on the ground near the start of KSEA 16L (an `lle_ground_start`, which usually
    /// starts cold), with `top_level` keys added to the flight and `in_start` keys to the start.
    fn ground(top_level: &[(&str, Value)], in_start: &[(&str, Value)]) -> Value {
        let start = json!({"latitude": 47.4637, "longitude": -122.3080, "heading_true": 163.0});
        let start = in_start.iter().fold(start, |start, (key, entry)| {
            with(start, &[], key, entry.clone())
        });
        let flight = json!({"aircraft": {"path": C172}, "lle_ground_start": start});
        top_level.iter().fold(flight, |flight, (key, entry)| {
            with(flight, &[], key, entry.clone())
        })
    }

    /// The current fuel (and payload, if `with_payload`) arrays as a `weight` update, with each
    /// `(key, number)` added to it.
    fn weight(with_payload: bool, extra: &[(&str, f64)]) -> Value {
        let mut weight =
            json!({"fueltank_weight_in_kilograms": nine("sim/flightmodel/weight/m_fuel")});
        if with_payload {
            weight = with(
                weight,
                &[],
                "payload_weight_in_kilograms",
                nine("sim/flightmodel/weight/m_stations"),
            );
        }
        let weight = extra.iter().fold(weight, |weight, &(key, number)| {
            with(weight, &[], key, json!(number))
        });
        json!({"weight": weight})
    }

    /// All nine entries of a weight array, as JSON numbers.
    fn nine(name: &str) -> Value {
        let values: Vec<f64> = DataRefFloatArray::find(name).map_or_else(
            |_| Vec::new(),
            |dataref| dataref.get(0, 9).into_iter().map(f64::from).collect(),
        );
        json!(values)
    }
}
