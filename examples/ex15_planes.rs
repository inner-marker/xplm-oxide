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
    /// TEMPORARY (plan 28 probe): send `probe::PROBES[index]`.
    Probe(usize),
    /// TEMPORARY (plan 28 probe): log the datarefs the probes change.
    ProbeState,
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
    /// TEMPORARY (plan 28 probe): the probe submenus, kept alive while the plugin runs.
    probe_menus: Vec<Menu>,
    /// TEMPORARY (plan 28 probe): each probe item's group, its index in that group's submenu,
    /// and its index in `probe::PROBES`.
    probe_items: Vec<(char, MenuItemIndex, usize)>,
}

/// TEMPORARY (plan 28 probe): a probe submenu's handler.
type ProbeHandler = fn(&mut PlanesExample, Option<MenuItemIndex>);

/// TEMPORARY (plan 28 probe): one submenu per probe group (the probes whose names start with the
/// letter), so each fits on a small screen. Each has its own handler: a handler only gets the
/// item's index, and every submenu numbers its items from 0.
const PROBE_GROUPS: &[(char, &str, ProbeHandler)] = &[
    (
        'A',
        "Probes A: existing keys",
        PlanesExample::on_probe_item::<'A'>,
    ),
    (
        'B',
        "Probes B: failures",
        PlanesExample::on_probe_item::<'B'>,
    ),
    (
        'C',
        "Probes C: custom weather",
        PlanesExample::on_probe_item::<'C'>,
    ),
    (
        'D',
        "Probes D: other aircraft",
        PlanesExample::on_probe_item::<'D'>,
    ),
    (
        'E',
        "Probes E: weight and weapons",
        PlanesExample::on_probe_item::<'E'>,
    ),
];

impl PlanesExample {
    fn new() -> Self {
        Self {
            menu: None,
            items: Vec::new(),
            access: None,
            probe_menus: Vec::new(),
            probe_items: Vec::new(),
        }
    }

    /// TEMPORARY (plan 28 probe): the handler for group `GROUP`'s submenu.
    fn on_probe_item<const GROUP: char>(&mut self, item: Option<MenuItemIndex>) {
        let probe = self
            .probe_items
            .iter()
            .find(|&&(group, index, _)| group == GROUP && Some(index) == item)
            .map(|&(_, _, probe)| probe);
        if let Some(probe) = probe {
            self.run(Action::Probe(probe));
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
            Action::Probe(index) => match probe_context() {
                Some(context) => probe::run(index, &context),
                None => log!("planes: couldn't describe this aircraft or read its position\n"),
            },
            Action::ProbeState => probe::log_state(),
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
        // TEMPORARY (plan 28 probe): after a separator, an item to log the probes' datarefs
        // again.
        let probe_state = [("Probe: log state again", Action::ProbeState)];
        for &(name, action) in MENU.iter().chain(&probe_state) {
            if action == Action::ProbeState {
                menu.append_separator();
            }
            match menu.append_item(name) {
                Ok(index) => self.items.push((index, action)),
                Err(err) => log!("planes: could not add {name:?}: {err}\n"),
            }
        }
        for &(group, title, handler) in PROBE_GROUPS {
            self.add_probe_submenu(&mut menu, group, title, handler);
        }
        self.menu = Some(menu);
    }

    /// TEMPORARY (plan 28 probe): add `title` to `menu`, with a submenu of group `group`'s probes.
    fn add_probe_submenu(
        &mut self,
        menu: &mut Menu,
        group: char,
        title: &str,
        handler: ProbeHandler,
    ) {
        let parent = match menu.append_item(title) {
            Ok(parent) => parent,
            Err(err) => {
                log!("planes: could not add {title:?}: {err}\n");
                return;
            }
        };
        let mut submenu = match Menu::create_with_plugin_handler(
            title,
            Some(menu.id()),
            parent.as_raw(),
            handler,
        ) {
            Ok(submenu) => submenu,
            Err(err) => {
                log!("planes: could not create {title:?}: {err}\n");
                return;
            }
        };
        let in_group = probe::PROBES
            .iter()
            .enumerate()
            .filter(|(_, probe)| probe.name.starts_with(group));
        for (probe_index, probe) in in_group {
            match submenu.append_item(probe.name) {
                Ok(index) => self.probe_items.push((group, index, probe_index)),
                Err(err) => log!("planes: could not add {:?}: {err}\n", probe.name),
            }
        }
        self.probe_menus.push(submenu);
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

/// TEMPORARY (plan 28 probe): this aircraft and where it is, for the probes' JSON.
fn probe_context() -> Option<probe::Context> {
    let aircraft = this_aircraft()?;
    let read = |name: &str| DataRefDouble::find(name).ok().map(|dataref| dataref.get());
    Some(probe::Context {
        aircraft: serde_json::json!({ "path": aircraft.path }),
        latitude: read("sim/flightmodel/position/latitude")?,
        longitude: read("sim/flightmodel/position/longitude")?,
    })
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
        // Submenus before the menu they hang from.
        self.probe_menus.clear();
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

// ==============================================================
// TEMPORARY: the plan 28 probe (docs/sub-plans/28-flight-description.md, chunk 1). Removed in
// chunk 7, once the typed descriptions are written.
//
// Laminar's flight JSON page and X-Plane's parser disagree on some key names (SDK discrepancy 21).
// Each probe sends one hand-written variant through `init_flight_json` / `update_flight_json` and
// logs X-Plane's result. X-Plane may ignore a key it doesn't know without refusing the JSON, so
// each probe also logs datarefs that show whether the value took effect.
mod probe {
    use serde_json::{Value, json};
    use xplm_oxide::prelude::*;

    /// What a probe's JSON is built from: this aircraft and where it is.
    pub struct Context {
        /// This aircraft as an aircraft spec (`{"path": …}`).
        pub aircraft: Value,
        pub latitude: f64,
        pub longitude: f64,
    }

    /// Whether a probe starts a new flight or changes the current one.
    #[derive(Clone, Copy)]
    enum Call {
        Init,
        Update,
    }

    /// One probe: its menu name (starting with its ID, which the log lines repeat), the call, and
    /// its JSON.
    pub struct Probe {
        pub name: &'static str,
        call: Call,
        body: fn(&Context) -> Value,
    }

    /// The probes, grouped by letter: A existing keys, B failures, C custom weather, D other
    /// aircraft, E weight and weapons. "(page)" is Laminar's form, "(parser)" the form found in
    /// X-Plane's binary.
    // One probe per line reads as a table; rustfmt would spread each over five lines.
    #[rustfmt::skip]
    pub const PROBES: &[Probe] = &[
        Probe { name: "A1 init: air start, speed_enum (page)", call: Call::Init, body: |c| air_start(c, "speed_enum") },
        Probe { name: "A2 init: air start, speed_mode (parser)", call: Call::Init, body: |c| air_start(c, "speed_mode") },
        Probe { name: "A3 update: real weather as a string (page)", call: Call::Update, body: |_| json!({"weather": "use_real_weather"}) },
        Probe { name: "A4 update: real weather as an object (parser)", call: Call::Update, body: |_| json!({"weather": {"use_real_weather": true}}) },
        Probe { name: "B1 update: fail fuel_water, value 0 (page name)", call: Call::Update, body: |_| failure("fuel_water", "inoperative", Some(0.0)) },
        Probe { name: "B2 update: fail rel_fuel_water, value 0 (parser name)", call: Call::Update, body: |_| failure("rel_fuel_water", "inoperative", Some(0.0)) },
        Probe { name: "B3 update: fuel_water inoperative, no value", call: Call::Update, body: |_| failure("fuel_water", "inoperative", None) },
        Probe { name: "B4 update: fuel_water always_work, no value", call: Call::Update, body: |_| failure("fuel_water", "always_work", None) },
        Probe { name: "B5 update: fuel_water fail_at_command_trigger, no value", call: Call::Update, body: |_| failure("fuel_water", "fail_at_command_trigger", None) },
        Probe { name: "B6 update: fuel_water fail_mean_time_in_hours, no value", call: Call::Update, body: |_| failure("fuel_water", "fail_mean_time_in_hours", None) },
        Probe { name: "B7 update: no fix_everything", call: Call::Update, body: |_| json!({"failures": {"operation_failures": [{"name": "fuel_water", "status": "inoperative", "value": 0.0}]}}) },
        Probe { name: "B8 update: fix everything (restores)", call: Call::Update, body: |_| json!({"failures": {"fix_everything": true}}) },
        Probe { name: "C1 update: custom weather, no scenario fields (page)", call: Call::Update, body: |c| json!({"weather": {"definition": definition(c, &[], &[])}}) },
        Probe { name: "C2 update: cloud cumulunimbus (page)", call: Call::Update, body: |c| custom_weather(c, "cumulunimbus", &[]) },
        Probe { name: "C3 update: cumulonimbus, hpa 990, turbulence_ratio 0.3 (page)", call: Call::Update, body: |c| custom_weather(c, "cumulonimbus", &[("altimeter_setting_in_hpa", 990.0), ("turbulence_ratio", 0.3)]) },
        Probe { name: "C4 update: cumulonimbus, mbar 970, clear_air_turbulence 0.9 (parser)", call: Call::Update, body: |c| custom_weather(c, "cumulonimbus", &[("altimeter_setting_in_mbar", 970.0), ("clear_air_turbulence_ratio", 0.9)]) },
        Probe { name: "D1 update: clear_incursion, no aircraft", call: Call::Update, body: |_| json!({"incursion": {"type": "clear_incursion"}}) },
        Probe { name: "D2 update: clear_incursion, with aircraft", call: Call::Update, body: |c| json!({"incursion": {"type": "clear_incursion", "aircraft": c.aircraft}}) },
        Probe { name: "D3 update: formation_aircraft (page)", call: Call::Update, body: |c| json!({"formation_aircraft": c.aircraft}) },
        Probe { name: "D4 update: formation (parser)", call: Call::Update, body: |c| json!({"formation": c.aircraft}) },
        Probe { name: "D5 update: one ATC AI aircraft", call: Call::Update, body: |c| json!({"ai_aircraft": [{"aircraft": c.aircraft, "mission": "atc"}]}) },
        Probe { name: "D6 init: KSEA 16L with formation_aircraft (page)", call: Call::Init, body: |c| with_runway_start(c, "formation_aircraft", c.aircraft.clone()) },
        Probe { name: "D7 init: KSEA 16L with formation (parser)", call: Call::Init, body: |c| with_runway_start(c, "formation", c.aircraft.clone()) },
        Probe { name: "D8 update: formation {aircraft: …} (nested guess)", call: Call::Update, body: |c| json!({"formation": {"aircraft": c.aircraft}}) },
        Probe { name: "D9 init: KSEA 16L with formation {aircraft: …} (nested guess)", call: Call::Init, body: |c| with_runway_start(c, "formation", json!({"aircraft": c.aircraft})) },
        Probe { name: "D10 init: KSEA 16L, formation_aircraft = C172 (page)", call: Call::Init, body: |c| with_runway_start(c, "formation_aircraft", cessna()) },
        Probe { name: "D11 init: KSEA 16L, formation {aircraft: C172} (nested guess)", call: Call::Init, body: |c| with_runway_start(c, "formation", json!({"aircraft": cessna()})) },
        Probe { name: "D12 update: formation {aircraft: C172} (nested guess)", call: Call::Update, body: |_| json!({"formation": {"aircraft": cessna()}}) },
        Probe { name: "E1 update: weight with only jato (no arrays)", call: Call::Update, body: |_| json!({"weight": {"jato_weight_in_kilograms": 0.0}}) },
        Probe { name: "E2 update: weight, current arrays + jato 0", call: Call::Update, body: |_| json!({"weight": {"payload_weight_in_kilograms": floats("sim/flightmodel/weight/m_stations"), "fueltank_weight_in_kilograms": floats("sim/flightmodel/weight/m_fuel"), "jato_weight_in_kilograms": 0.0}}) },
        Probe { name: "E3 update: weapon AIM_9M_Sidewinder.wpn on hardpoint 0 (fly the F-14)", call: Call::Update, body: |_| json!({"weapons": [{"index": 0, "filename": "AIM_9M_Sidewinder.wpn"}]}) },
    ];

    /// Send probe `index`, then log X-Plane's result and the datarefs.
    pub fn run(index: usize, context: &Context) {
        let Some(probe) = PROBES.get(index) else {
            return;
        };
        let json = (probe.body)(context).to_string();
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

    /// Log the datarefs the probes change. Weather can take a few seconds to settle, so the menu
    /// has an item to log them again.
    pub fn log_state() {
        log!(
            "planes: probe state: rel_fuel_water {:?}, weather_source {:?}, \
             sealevel_pressure_pas {:?}, turbulence[0..3] {:?}, cloud_type[0..3] {:?}, \
             aircraft {:?} ({:?} active)\n",
            int("sim/operation/failures/rel_fuel_water"),
            int("sim/weather/region/weather_source"),
            DataRefFloat::find("sim/weather/region/sealevel_pressure_pas")
                .ok()
                .map(|dataref| dataref.get()),
            first_three("sim/weather/region/turbulence"),
            first_three("sim/weather/region/cloud_type"),
            count_aircraft().total,
            count_aircraft().active,
        );
    }

    fn int(name: &str) -> Option<i32> {
        DataRefInt::find(name).ok().map(|dataref| dataref.get())
    }

    fn first_three(name: &str) -> Option<Vec<f32>> {
        DataRefFloatArray::find(name)
            .ok()
            .map(|dataref| dataref.get(0, 3))
    }

    /// All nine entries of a weight array, as JSON numbers.
    fn floats(name: &str) -> Value {
        let values = DataRefFloatArray::find(name).map_or_else(
            |_| Vec::new(),
            |dataref| dataref.get(0, 9).into_iter().map(f64::from).collect(),
        );
        json!(values)
    }

    /// `value` with `key` set to `entry`. Only objects get keys; anything else is returned as it
    /// is (every caller passes an object, and indexing would panic on anything else).
    fn with(mut value: Value, key: &str, entry: Value) -> Value {
        if let Some(object) = value.as_object_mut() {
            let _previous = object.insert(key.to_owned(), entry);
        }
        value
    }

    /// This aircraft 900 m up north of KSEA, heading south, with a preset speed under `speed_key`.
    fn air_start(context: &Context, speed_key: &str) -> Value {
        let start = json!({
            "latitude": 47.55, "longitude": -122.31, "elevation_in_meters": 900.0,
            "heading_true": 180.0,
        });
        let start = with(start, speed_key, json!("normal_approach"));
        json!({"aircraft": context.aircraft, "lle_air_start": start})
    }

    /// Laminar's Cessna 172 SP: a formation aircraft that differs from the AI aircraft X-Plane
    /// loads by itself (the user's aircraft), so `Log aircraft` shows whether it was used.
    fn cessna() -> Value {
        json!({"path": "Aircraft/Laminar Research/Cessna 172 SP/Cessna_172SP.acf"})
    }

    /// This aircraft on KSEA 16L, with `formation` (a formation aircraft) under `key`.
    fn with_runway_start(context: &Context, key: &str, formation: Value) -> Value {
        let flight = json!({
            "aircraft": context.aircraft,
            "runway_start": {"airport_id": "KSEA", "runway": "16L"},
        });
        with(flight, key, formation)
    }

    /// Fix everything, then set failure `name` to `status`, with `value` if given.
    fn failure(name: &str, status: &str, value: Option<f64>) -> Value {
        let mut entry = json!({"name": name, "status": status});
        if let Some(value) = value {
            entry = with(entry, "value", json!(value));
        }
        json!({"failures": {"fix_everything": true, "operation_failures": [entry]}})
    }

    /// A custom definition at the aircraft: 10 km visibility, the `clouds` layers, and one wind
    /// layer with `wind_extra` added to it.
    fn definition(context: &Context, clouds: &[Value], wind_extra: &[(&str, f64)]) -> Value {
        let wind = wind_extra.iter().fold(
            json!({"altitude_in_feet_msl": 3000.0, "speed_in_knots": 15.0,
                   "direction_in_degrees_true": 260.0}),
            |wind, &(key, value)| with(wind, key, json!(value)),
        );
        let definition = json!({
            "latitude_in_degrees": context.latitude,
            "longitude_in_degrees": context.longitude,
            "elevation_in_meters": 0.0,
            "visibility_in_kilometers": 10.0,
            "wind": [wind],
        });
        if clouds.is_empty() {
            definition
        } else {
            with(definition, "clouds", json!(clouds))
        }
    }

    /// A JSON key and its number.
    type Field<'a> = (&'a str, f64);

    /// A full weather scenario with a custom definition: a `cloud_type` layer at 5,000–8,000 ft,
    /// and each `(key, value)` added to the definition, or to its wind layer if the key has
    /// "turbulence" in it.
    fn custom_weather(context: &Context, cloud_type: &str, extra: &[(&str, f64)]) -> Value {
        let cloud = json!({"type": cloud_type, "cover_ratio": 0.5,
                           "bases_in_feet_msl": 5000.0, "tops_in_feet_msl": 8000.0});
        let (wind_extra, definition_extra): (Vec<Field>, Vec<Field>) = extra
            .iter()
            .partition(|(key, _)| key.contains("turbulence"));
        let definition = definition_extra.iter().fold(
            definition(context, &[cloud], &wind_extra),
            |definition, &(key, value)| with(definition, key, json!(value)),
        );
        json!({"weather": {
            "definition": definition,
            "vertical_speed_in_thermal_in_feet_per_minute": 200.0,
            "wave_height_in_meters": 1.0,
            "wave_direction_in_degrees": 180.0,
            "terrain_state": "dry",
            "variation_across_region_percentage": 0.0,
            "evolution_over_time_enum": "static",
        }})
    }
}
