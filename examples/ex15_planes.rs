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
//! - **Slung load: a wheel chock**: X-Plane's `chock_large.obj`, hung under the aircraft. Only an
//!   aircraft with a slung load set up in Plane Maker carries one (none of the default aircraft
//!   tried had it; see `SlungLoad`), and X-Plane caps the weight at that aircraft's maximum.
//!
//! **Planes Example → Undocumented flight keys** sends the keys X-Plane reads but Laminar's format
//! page doesn't list, then logs the datarefs that show their effect (**Log the datarefs again**
//! logs them later, e.g. once the engines have spooled):
//!
//! - **Liveries**: list this aircraft's livery folders with their indexes (`liveries`), then start
//!   a flight with each index in turn, or with the last listed index. Delete a folder after
//!   listing and the last index is refused (`FlightError::LiveryIndex`). **AI aircraft: add this
//!   aircraft, livery index 1**.
//! - **Real weather and engines**: real weather for the sim's clock or the real world's time; new
//!   flights on a runway and on the ground with `start_with_running_engines` or `engines_running`,
//!   each on and off, to compare them.
//! - **Weight**: the payload as one 150 kg total, with the CG moved 0.3 m forward or aft; a slung
//!   load given as a weight only (X-Plane hangs a red and white checkered cube); and a weight with
//!   an object as well, which is refused (`FlightError::ConflictingFields`).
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
    /// The Undocumented flight keys submenu and its own submenus, kept alive while the plugin
    /// runs (each submenu before the menu it hangs from, so they're dropped in that order); and
    /// each item's group letter (`-` for the Undocumented flight keys submenu itself), its index
    /// in that menu, and what it does. Each menu numbers its items from 0, so the group tells
    /// them apart.
    keys_menus: Vec<Menu>,
    keys_items: Vec<(char, MenuItemIndex, keys::Item)>,
    /// What the last livery listing found.
    livery_cursor: keys::LiveryCursor,
}

impl PlanesExample {
    fn new() -> Self {
        Self {
            menu: None,
            items: Vec::new(),
            access: None,
            description_menu: None,
            description_items: Vec::new(),
            keys_menus: Vec::new(),
            keys_items: Vec::new(),
            livery_cursor: keys::LiveryCursor::default(),
        }
    }

    /// The handler for group `GROUP`'s submenu (`-` is the Undocumented flight keys submenu
    /// itself). One function serves every group: the letter picks its items.
    fn on_keys_item<const GROUP: char>(&mut self, item: Option<MenuItemIndex>) {
        let found = self
            .keys_items
            .iter()
            .find(|&&(group, index, _)| group == GROUP && Some(index) == item)
            .map(|&(_, _, found)| found);
        if let Some(found) = found {
            log!("planes: {found:?}\n");
            keys::run(found, &mut self.livery_cursor);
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
        self.add_keys_menu(&mut menu);
        self.menu = Some(menu);
    }

    /// Add the Undocumented flight keys submenu to `menu`: **Log the datarefs again**, then a
    /// submenu per topic, so no menu runs off the screen.
    fn add_keys_menu(&mut self, menu: &mut Menu) {
        type Handler = fn(&mut PlanesExample, Option<MenuItemIndex>);
        type Items = &'static [(&'static str, keys::Item)];
        /// Each submenu's group letter, title, handler and items.
        const GROUPS: [(char, &str, Handler, Items); 3] = [
            (
                'L',
                "Liveries",
                PlanesExample::on_keys_item::<'L'>,
                keys::LIVERY_MENU,
            ),
            (
                'E',
                "Real weather and engines",
                PlanesExample::on_keys_item::<'E'>,
                keys::WEATHER_ENGINES_MENU,
            ),
            (
                'W',
                "Weight",
                PlanesExample::on_keys_item::<'W'>,
                keys::WEIGHT_MENU,
            ),
        ];
        let Some(mut keys_menu) =
            submenu_of(menu, "Undocumented flight keys", Self::on_keys_item::<'-'>)
        else {
            return;
        };
        match keys_menu.append_item("Log the datarefs again") {
            Ok(index) => self.keys_items.push(('-', index, keys::Item::LogState)),
            Err(err) => log!("planes: could not add \"Log the datarefs again\": {err}\n"),
        }
        keys_menu.append_separator();
        for (group, title, handler, items) in GROUPS {
            let Some(mut submenu) = submenu_of(&mut keys_menu, title, handler) else {
                continue;
            };
            for &(name, item) in items {
                match submenu.append_item(name) {
                    Ok(index) => self.keys_items.push((group, index, item)),
                    Err(err) => log!("planes: could not add {name:?}: {err}\n"),
                }
            }
            self.keys_menus.push(submenu);
        }
        self.keys_menus.push(keys_menu);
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

/// Append `title` to `menu` and make it a submenu with `handler`.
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

/// X-Plane's large wheel chock, for the slung load items: relative to the X-Plane folder, like
/// the aircraft paths.
const CHOCK: &str = "Resources/default scenery/sim objects/chocks/chock_large.obj";

/// The first nine entries of a weight array dataref (payload stations or fuel tanks; X-Plane has
/// nine of each), for a `FlightWeight` that keeps the current values. Empty if it can't be read.
fn weight_array(name: &str) -> Vec<f64> {
    DataRefFloatArray::find(name).map_or_else(
        |_| Vec::new(),
        |dataref| dataref.get(0, 9).into_iter().map(f64::from).collect(),
    )
}

impl Plugin for PlanesExample {
    fn plugin_start(&mut self) {
        self.create_menu();
    }

    fn plugin_stop(&mut self) {
        self.access = None;
        // Submenus before the menu they hang from.
        self.keys_menus.clear();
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

    use super::{
        CHOCK, DescriptionAction, IncursionStep, log_err, read_double, this_aircraft, weight_array,
    };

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
    pub fn send_with(set: impl FnOnce(&mut FlightUpdate)) {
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
        let mut weight = FlightWeight::new(
            weight_array("sim/flightmodel/weight/m_stations"),
            weight_array("sim/flightmodel/weight/m_fuel"),
        );
        weight.slung_load = Some(SlungLoad::new(CHOCK, 200.0));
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

/// The Undocumented flight keys submenus: the keys X-Plane 12.4.4 reads but Laminar's format page
/// doesn't list, sent through the typed `Flight` and `FlightUpdate` fields. Each item logs its
/// JSON, X-Plane's answer, and then the datarefs that show whether the key did anything.
mod keys {
    use xplm_oxide::prelude::*;

    use super::{CHOCK, description, start_flight, this_aircraft, weight_array};

    /// An item in one of the submenus.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum Item {
        /// Log the datarefs again (some change a moment after the call, e.g. engines spooling).
        LogState,
        ListLiveries,
        NextLivery,
        LastListedLivery,
        AiWithLivery,
        RealWeather(RealWeatherClock),
        /// A new flight with one engine key set.
        Engines {
            start: Start,
            key: EngineKey,
            on: bool,
        },
        /// The payload as one total, with this CG offset in metres (positive is aft).
        PayloadTotal {
            cg_offset_m: Option<f64>,
        },
        SlungWeight,
        BothSlungForms,
    }

    /// Where an engine key's new flight starts.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Start {
        Runway,
        Ground,
    }

    /// The two keys that start a flight with the engines running or not.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum EngineKey {
        /// `Flight::start_with_running_engines`, the undocumented one.
        StartWithRunningEngines,
        /// `Flight::engines_running`, the documented one.
        EnginesRunning,
    }

    /// The Liveries submenu.
    pub const LIVERY_MENU: &[(&str, Item)] = &[
        ("List this aircraft's liveries", Item::ListLiveries),
        ("New flight: the next livery index", Item::NextLivery),
        (
            "New flight: the last listed livery index",
            Item::LastListedLivery,
        ),
        (
            "AI aircraft: add this aircraft, livery index 1",
            Item::AiWithLivery,
        ),
    ];

    /// The Real weather and engines submenu: each engine key on and off, on a runway and on the
    /// ground, to compare the two keys.
    pub const WEATHER_ENGINES_MENU: &[(&str, Item)] = &[
        (
            "Real weather: sim clock",
            Item::RealWeather(RealWeatherClock::SimClock),
        ),
        (
            "Real weather: real world",
            Item::RealWeather(RealWeatherClock::RealWorld),
        ),
        (
            "Runway: start_with_running_engines on",
            engines(Start::Runway, EngineKey::StartWithRunningEngines, true),
        ),
        (
            "Runway: start_with_running_engines off",
            engines(Start::Runway, EngineKey::StartWithRunningEngines, false),
        ),
        (
            "Runway: engines_running on",
            engines(Start::Runway, EngineKey::EnginesRunning, true),
        ),
        (
            "Runway: engines_running off",
            engines(Start::Runway, EngineKey::EnginesRunning, false),
        ),
        (
            "Ground: start_with_running_engines on",
            engines(Start::Ground, EngineKey::StartWithRunningEngines, true),
        ),
        (
            "Ground: start_with_running_engines off",
            engines(Start::Ground, EngineKey::StartWithRunningEngines, false),
        ),
        (
            "Ground: engines_running on",
            engines(Start::Ground, EngineKey::EnginesRunning, true),
        ),
        (
            "Ground: engines_running off",
            engines(Start::Ground, EngineKey::EnginesRunning, false),
        ),
    ];

    /// The Weight submenu. The CG offsets are the ones the plan 36 probe tried.
    pub const WEIGHT_MENU: &[(&str, Item)] = &[
        (
            "Payload: 150 kg total",
            Item::PayloadTotal { cg_offset_m: None },
        ),
        (
            "Payload: 150 kg total, CG 0.3 m forward",
            Item::PayloadTotal {
                cg_offset_m: Some(-0.3),
            },
        ),
        (
            "Payload: 150 kg total, CG 0.3 m aft",
            Item::PayloadTotal {
                cg_offset_m: Some(0.3),
            },
        ),
        ("Slung load: 50 kg, weight only", Item::SlungWeight),
        (
            "Slung load: weight and object (refused)",
            Item::BothSlungForms,
        ),
    ];

    /// The payload total the Weight items send, in kilograms.
    const PAYLOAD_TOTAL_KG: f64 = 150.0;
    /// The slung weight the slung load items send, in kilograms: under the 90.7 kg (200 lb) the
    /// probe's S-76 was set up for, so X-Plane doesn't cap it.
    const SLUNG_WEIGHT_KG: f64 = 50.0;

    const fn engines(start: Start, key: EngineKey, on: bool) -> Item {
        Item::Engines { start, key, on }
    }

    /// What List this aircraft's liveries found, for the two items that start a flight with a
    /// livery index.
    #[derive(Debug, Default)]
    pub struct LiveryCursor {
        /// How many livery folders the last listing found; `None` before the first listing.
        listed: Option<u32>,
        /// The index the next "the next livery index" flight uses.
        next: u32,
    }

    pub fn run(item: Item, cursor: &mut LiveryCursor) {
        match item {
            Item::LogState => {}
            Item::ListLiveries => list_liveries(cursor),
            Item::NextLivery => next_livery(cursor),
            Item::LastListedLivery => {
                // The last folder's index is the folder count (index 0 is the default livery).
                // If a folder was deleted since the listing, this index is past the end now.
                if let Some(count) = listed(cursor) {
                    livery_flight(count);
                }
            }
            Item::AiWithLivery => ai_with_livery(),
            Item::RealWeather(clock) => description::send_with(|update| {
                update.weather = Some(FlightWeather::RealAt(clock));
            }),
            Item::Engines { start, key, on } => engines_flight(start, key, on),
            Item::PayloadTotal { cg_offset_m } => payload_total(cg_offset_m),
            Item::SlungWeight => slung_weight(false),
            Item::BothSlungForms => slung_weight(true),
        }
        log_state();
    }

    /// Log this aircraft's livery folders with their indexes, and remember how many there are.
    fn list_liveries(cursor: &mut LiveryCursor) {
        let Some(aircraft) = this_aircraft() else {
            log!("planes: couldn't describe this aircraft\n");
            return;
        };
        match liveries(&aircraft.path) {
            Ok(names) => {
                log!(
                    "planes: {} livery folders; index 0 is the default livery\n",
                    names.len()
                );
                for (index, name) in (1..).zip(&names) {
                    log!("planes:   {index}: {name}\n");
                }
                cursor.listed = u32::try_from(names.len()).ok();
                cursor.next = 0;
            }
            Err(err) => log!("planes: couldn't list the liveries: {err}\n"),
        }
    }

    /// The folder count from the last listing, or a log line asking for one.
    fn listed(cursor: &LiveryCursor) -> Option<u32> {
        if cursor.listed.is_none() {
            log!("planes: list this aircraft's liveries first\n");
        }
        cursor.listed
    }

    /// Start a flight with the next livery index: 0 (the default), then each folder, then 0
    /// again.
    fn next_livery(cursor: &mut LiveryCursor) {
        let Some(count) = listed(cursor) else {
            return;
        };
        let index = cursor.next;
        cursor.next = if index >= count {
            0
        } else {
            index.saturating_add(1)
        };
        livery_flight(index);
    }

    /// This aircraft on KSEA 16L with livery `index`. An index past the last folder is refused
    /// before X-Plane sees it (X-Plane would quietly use the default livery).
    fn livery_flight(index: u32) {
        log!("planes: livery index {index}\n");
        let flight = super::runway_start().map(|mut flight| {
            flight.aircraft = flight.aircraft.with_livery_index(index);
            flight
        });
        start_flight(flight);
    }

    /// Add this aircraft as an AI aircraft with livery index 1, to see whether AI aircraft take
    /// an index too (the probe only tried the user's aircraft). Look at it to check.
    fn ai_with_livery() {
        let Some(aircraft) = this_aircraft() else {
            log!("planes: couldn't describe this aircraft\n");
            return;
        };
        description::send_with(|update| {
            update.ai_aircraft = vec![AiAircraft::new(
                aircraft.with_livery_index(1),
                AiMission::CombatRed,
            )];
        });
        super::log_aircraft();
    }

    /// A new flight in this aircraft with only one engine key set.
    fn engines_flight(start: Start, key: EngineKey, on: bool) {
        let Some(aircraft) = this_aircraft() else {
            log!("planes: couldn't describe this aircraft\n");
            return;
        };
        let start = match start {
            Start::Runway => FlightStart::Runway {
                airport_id: "KSEA".to_owned(),
                runway: "16L".to_owned(),
                approach: RunwayApproach::Threshold,
            },
            // Beside the start of KSEA 16L, facing down the runway.
            Start::Ground => FlightStart::GroundLatLon {
                latitude: 47.4637,
                longitude: -122.3080,
                heading_true: 163.0,
            },
        };
        let mut flight = Flight::new(aircraft, start);
        match key {
            EngineKey::StartWithRunningEngines => flight.start_with_running_engines = Some(on),
            EngineKey::EnginesRunning => flight.engines_running = Some(on),
        }
        start_flight(Some(flight));
    }

    /// The payload as one total (X-Plane spreads it over the stations), keeping the fuel.
    fn payload_total(cg_offset_m: Option<f64>) {
        let mut weight =
            FlightWeight::new(Vec::new(), weight_array("sim/flightmodel/weight/m_fuel"));
        weight.payload_total_kg = Some(PAYLOAD_TOTAL_KG);
        weight.payload_cg_offset_m = cg_offset_m;
        description::send_with(|update| {
            update.weight = Some(weight);
        });
    }

    /// The slung load as a weight only (X-Plane hangs its checkered cube), keeping the payload
    /// and fuel. With `with_object`, a slung load object too, which is refused before X-Plane
    /// sees it.
    fn slung_weight(with_object: bool) {
        let mut weight = FlightWeight::new(
            weight_array("sim/flightmodel/weight/m_stations"),
            weight_array("sim/flightmodel/weight/m_fuel"),
        );
        weight.slung_weight_kg = Some(SLUNG_WEIGHT_KG);
        if with_object {
            weight.slung_load = Some(SlungLoad::new(CHOCK, SLUNG_WEIGHT_KG));
        }
        description::send_with(|update| {
            update.weight = Some(weight);
        });
    }

    /// Log the datarefs that show each key's effect.
    fn log_state() {
        log!(
            "planes: state: livery_index {:?}, livery_path {:?}, rwx_time_source {:?} \
             (0 real world, 1 sim clock), ENGN_running[0..2] {:?}, m_fixed {:?}, \
             m_stations[0..4] {:?}, cg_offset_z {:?}, m_jettison {:?}, \
             slung_load_max_xyz {:?}\n",
            int("sim/aircraft/view/acf_livery_index"),
            text("sim/aircraft/view/acf_livery_path"),
            int("sim/weather/region/rwx_time_source"),
            DataRefIntArray::find("sim/flightmodel/engine/ENGN_running")
                .ok()
                .map(|dataref| dataref.get(0, 2)),
            float("sim/flightmodel/weight/m_fixed"),
            floats("sim/flightmodel/weight/m_stations", 4),
            // X-Plane 12 replaced `misc/cgz_ref_to_default` (the zero-fuel CG) with this one,
            // which includes the fuel. Only its changes matter here.
            float("sim/flightmodel2/misc/cg_offset_z"),
            float("sim/flightmodel/weight/m_jettison"),
            floats("sim/flightmodel/misc/slung_load_max_xyz", 3),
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
}
