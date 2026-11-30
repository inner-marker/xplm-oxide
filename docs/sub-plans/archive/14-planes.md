# `xplmwrap_planes`: the user's aircraft, flights, and AI aircraft

From the task list in [TODO.md](../../TODO.md) ("Do `xplmwrap_planes` API").

**Status: done** (closed as is, 2026-11-27). Approved 2026-11-27 (see [Decisions](#decisions)). In-sim run: everything that ran passed; some steps weren't run, and the AI model slot order is open. See [In-sim run](#in-sim-run-2026-11-27).

## What `XPLMPlanes.h` has

Nothing is wrapped yet. A new module, `src/wrappers/xplmwrap_planes.rs`, re-exported at the crate root and in `prelude`.

| Section | SDK | Level | Plan |
| --- | --- | --- | --- |
| User aircraft | `XPLMInitResult`, `XPLMInitFlight`, `XPLMUpdateFlight` | 4.3 (`xplm430`) | Start or change a flight from JSON (question 1) |
| | `XPLMSetUsersAircraft` | 4.0 | Change the user's aircraft (full path) |
| | `XPLMPlaceUserAtAirport` | 4.0 | Place the user at an airport by ID |
| | `XPLMPlaceUserAtLocation` | 4.0 | Place the user in the air (always with engines running) |
| Global | `XPLM_USER_AIRCRAFT` (0) | 4.0 | A constant |
| | `XPLMCountAircraft` | 4.0 | Total, active, and which plugin controls them |
| | `XPLMGetNthAircraftModel` | 4.0 | An aircraft's file name and path |
| Exclusive access | `XPLMAcquirePlanes`, `XPLMPlanesAvailable_f`, `XPLMReleasePlanes` | 4.0 | Question 2 |
| | `XPLMSetActiveAircraftCount`, `XPLMSetAircraftModel`, `XPLMDisableAIForPlane` | 4.0 | Need exclusive access |
| Deprecated | `XPLMDrawAircraft`, `XPLMPlaneDrawState_t`, `XPLMReinitUsersPlane` | — | Not wrapped (already ❌ / deprecated in `PROGRESS.md`) |

## Rules from the header the wrapper must respect

- **Flights may only be started or changed from** command handlers, menu handlers, UI handlers (keyboard, mouse) and the *pre*-flight-model flight loop; **not** from the post-flight-model flight loop, dataref accessors or drawing callbacks. The wrapper can't check this; the docs say it prominently.
- `XPLMInitFlight` reports *why* it failed only through the plugin's error callback (`set_error_callback`, already wrapped). The docs point there.
- **Full paths:** `XPLMSetUsersAircraft`, `XPLMAcquirePlanes` and `XPLMSetAircraftModel` take full aircraft paths, not paths relative to the X-Plane folder.
- `XPLMSetAircraftModel` may not be given index 0 (the user's aircraft).
- Exclusive access is released for you when your plugin is disabled.
- There's no way to cancel the "planes available" callback once registered.

## Design

```rust
/// Requires XPLM 4.3 (`xplm430`).
raw_enum! { pub enum InitResult: XPLMInitResult { Success, Invalid, MissingAircraft, MissingLivery,
                                                  MissingAirport, MissingRamp, MissingRunway } }
/// `Err` for every result but `Success`; `Unknown(i32)` for a code this crate doesn't know.
pub enum InitFlightError { Invalid, MissingAircraft, …, ContainsNul, Unknown(i32) }

pub fn init_flight(flight: &Flight) -> Result<(), InitFlightError>;              // xplm430
pub fn update_flight(update: &FlightUpdate) -> Result<(), InitFlightError>;     // xplm430
// InitFlightError also carries FlightError (a field out of range) from before X-Plane is called.

pub fn set_users_aircraft(acf: &Path) -> Result<(), PlanesPathError>;
pub fn place_user_at_airport(airport_id: &str) -> Result<(), …>;
pub fn place_user_at_location(latitude: f64, longitude: f64, elevation_m_msl: f32,
                              heading_true: f32, speed_m_per_s: f32);

pub const USER_AIRCRAFT: usize = 0;
pub struct AircraftCount { pub total: usize, pub active: usize, pub controller: Option<XPLMPluginID> }
pub fn count_aircraft() -> AircraftCount;
pub struct AircraftModel { pub file_name: String, pub path: PathBuf }
pub fn aircraft_model(index: usize) -> Option<AircraftModel>;     // None for an empty slot
```

**Exclusive access** (question 2 picks the shape; this is the recommended one):

```rust
/// Exclusive access to the AI aircraft. Dropping it releases access (`XPLMReleasePlanes`).
pub struct PlanesAccess { … }
impl PlanesAccess {
    /// Try to take access, loading `models` into slots 1, 2, … (`None` leaves a slot as is).
    pub fn acquire(models: &[Option<&Path>]) -> Result<Self, AcquireError>;
    /// As `acquire`; if another plugin has access, `on_available` runs when it lets go.
    pub fn acquire_or_wait(models: …, on_available: impl FnOnce() + 'static) -> Result<Self, AcquireError>;
    pub fn set_active_aircraft_count(&self, count: usize);
    pub fn set_aircraft_model(&self, index: usize, acf: &Path) -> Result<(), …>;  // index 0 refused
    pub fn disable_ai(&self, index: usize);
}
```

- The methods that need exclusive access are on `PlanesAccess`, so the types make "call them only with access" a compile-time rule.
- **The "available" callback** can't be cancelled in the SDK, so its closure lives in a thread-local slot (one pending wait at a time; a new one replaces it), and the C callback gets no refcon. Nothing dangles if the plugin drops things in the meantime. Wrapped in `catch_panic`.
- `XPLM_MSG_RELEASE_PLANES` (another plugin asking for access) already arrives as `XPLMMessage::ReleasePlanes`; the docs say to drop the `PlanesAccess` then if you want to yield.
- Counts and indexes are `usize` in Rust, converted with the existing helpers (`len_to_c_int`), no `as`.
- `aircraft_model` reads the 256- and 512-byte buffers with `utils::c_buf_to_string`.
- Paths: `&Path`, turned into a C string; a path that isn't valid UTF-8 or contains NUL is an error.

## Flight descriptions (typed, decision 1)

Laminar's format: <https://developer.x-plane.com/article/flight-initialization-api/> (page version X-Plane 12.4.0, fetched 2026-11-27). Structs in a submodule, `xplmwrap_planes::flight`, behind `xplm430`, that serialize with `serde` / `serde_json` to exactly that JSON. **New dependencies** (approved with decision 1): `serde` (with `derive`) and `serde_json`; both are already in `Cargo.lock` through build tools, so no new crates enter the tree. `cargo deny check` runs.

**Two types, because the rules differ:**

- `Flight` (for `init_flight`): `aircraft` and one start are **required**; the rest optional, defaulting as X-Plane does.
- `FlightUpdate` (for `update_flight`): every field optional; **no** aircraft or start (an update can't change them, per the spec).

**Shapes that make the spec's rules compile-time:**

```rust
pub struct Flight {
    pub aircraft: AircraftSpec,                 // path relative to the X-Plane folder (unlike set_users_aircraft)
    pub start: Start,                           // exactly one start: an enum, not five optional fields
    pub weight: Option<Weight>,
    pub engines_running: Option<bool>,          // engine_status.all_engines.running
    pub time: Option<FlightTime>,               // exactly one time method: an enum
    pub weather: Option<FlightWeather>,         // real weather, or a preset scenario: an enum
}
pub enum Start {
    Runway { airport_id, runway, approach: RunwayApproach },   // Threshold | Final { nautical_miles } | Tow(TowType…)
    Ramp { airport_id, ramp },
    GroundLatLon { latitude, longitude, heading_true },
    AirLatLon { latitude, longitude, elevation_m, heading_true, speed: AirSpeed, pitch_degrees: Option<f64> },
    Boat { boat: Boat, position: Option<BoatPosition>, boat_location: Option<(f64, f64)>, final_nautical_miles: Option<f64> },
}
pub enum AirSpeed { MetersPerSecond(f64), ShortFieldApproach, NormalApproach, Cruise }
pub enum FlightTime { System, Local { day_of_year, hours }, Gmt { day_of_year, hours }, Preset(TimePreset) }
pub enum FlightWeather { Real, Scenario(WeatherScenario) }   // scenario: preset definition + the required fields
```

- "Final approach distance *and* tow", "both speed forms", "two starts", "two time methods" can't be written.
- **Checked before X-Plane is called** (`Flight::to_json() -> Result<String, FlightError>`): latitude −90…90, longitude −180…180, heading 0…360, 1–9 fuel tanks and ≤ 9 payload stations, ratios 0…1, finite numbers, a boat deck start has a position, `day_of_year` in range. Errors name the field.
- Serialization is unit tested against JSON written out from the spec (the page's two examples, rebuilt as structs).
- **Later** (decision 5; a TODO item): failures, weapons, AI / formation / incursion aircraft, custom weather (clouds and wind layers), slung loads and the other optional weight fields. The structs are `#[non_exhaustive]` so these can be added without breaking.

## Tests

- **Unit:** flight serialization (the spec's examples), every validation error, `InitResult` round trip; `InitResult` → `Result` mapping (including unknown codes); path conversion errors; index 0 refused by `set_aircraft_model` before X-Plane is called.
- **Test bench** (`tests/planes.rs`), none of which changes the user's flight:
  - `count_aircraft` is sane (total ≥ active ≥ 1);
  - `aircraft_model(USER_AIRCRAFT)` has a `.acf` file name and an existing path;
  - an out-of-range index gives `None`;
  - acquire and release (no models loaded): if no other plugin holds access, `acquire` succeeds and `count_aircraft().controller` is this plugin, then after the drop it isn't; if another plugin holds access, the test says so and fails;
  - X-Plane's own validation: a `Flight` that's valid to this crate but names an airport that doesn't exist (`ZZZZ`) is `Err(MissingAirport)`, and the flight carries on (decision 3; with typed structs, malformed JSON can't be produced, so this is the nearest test).
- **By hand** (`ex15_planes`, question 4): starting a flight from JSON, updating it, placing the user at an airport and in the air, changing aircraft, and AI aircraft (acquire, load a model in slot 1, disable its AI, release).

## As built

Chunk 1 (`src/wrappers/xplmwrap_planes.rs`, new; in `wrappers/mod.rs` and so the prelude):

- **Module docs:** where the user's flight may be changed (the header's rules), and full paths.
- **`PlanesError { PathNotUtf8(PathBuf), ContainsNul(String) }`:** inputs refused before X-Plane is called.
- **`set_users_aircraft(&Path)`**, **`place_user_at_airport(&str)`** → `Result<(), PlanesError>`; **`place_user_at_location(latitude, longitude, elevation_m_msl, heading_true, speed_m_per_s)`**. All XPLM 4.0, so ungated.
- **`USER_AIRCRAFT: usize = 0`**; **`count_aircraft()` → `AircraftCount { total, active, controller: Option<XPLMPluginID> }`** (no controller is `None`; a negative count reads as 0); **`aircraft_model(index)` → `Option<AircraftModel { file_name, path }>`** (`None` for an empty slot or an index too large for a C `int`), reading the header's 256- and 512-byte buffers with `c_buf_to_string`.
- Every `unsafe` block has a `// SAFETY:` comment.
- Unit tests: `model_is_read_from_the_buffers`, `empty_slot_has_no_model`, `nul_in_airport_id_is_refused_before_x_plane_is_called`, `nul_in_aircraft_path_is_refused_before_x_plane_is_called`, `non_utf8_path_is_refused_before_x_plane_is_called` (Unix).
- `PROGRESS.md`: the six symbols ✅.
- No new lint overrides.

Chunk 2:

- **Dependencies:** `serde` (`derive`) 1.0.229 and `serde_json` 1.0.154, **optional**, switched on by `xplm430` (so a plugin built for an older X-Plane doesn't compile them). Both were already in `Cargo.lock` through build tools; Cargo added the two edges itself. `cargo deny check` passes.
- **`xplmwrap_planes/flight.rs`** (private module, its types re-exported; all behind `xplm430`): `Flight` (`new(aircraft, start)`, then optional fields), `FlightUpdate` (`Default`, every field optional, no aircraft or start), `AircraftSpec` (`new`, `with_livery`), `FlightStart` (`Runway` / `Ramp` / `GroundLatLon` / `AirLatLon` / `Boat`), `RunwayApproach` (`Threshold` / `Final` / `Tow`), `RunwayTow`, `AirStartSpeed`, `BoatType`, `BoatPlacement` (`Default` / `OnDeck` / `Final`, so a deck position and a final distance can't both be given), `BoatPosition`, `FlightWeight`, `FlightTime`, `TimePreset`, `FlightWeather` (`Real` / `Scenario`), `WeatherScenario`, `WeatherDefinition` (`Preset` only for now), `WeatherPreset`, `TerrainState`, `WeatherEvolution`, `FlightError`.
  - `Flight`, `FlightUpdate`, `FlightStart` and `WeatherDefinition` are `#[non_exhaustive]`, so the later sections (failures, AI aircraft, custom weather, …) can be added without breaking.
  - The public types don't derive `Serialize`; private `Wire*` structs with Laminar's key names do, so the JSON layout stays out of the public API.
  - **Checks** (`to_json`): latitude, longitude, heading, pitch, distances, weights, day of year (0–365), hours (0 to just under 24), wave direction, region variation (0–100 %), finite numbers; 1–9 fuel tanks, up to 9 payload stations; non-empty aircraft path, airport, runway and ramp. Errors name the field.
- **`InitResult`** (`raw_enum!`, in a gated private module because `raw_enum!` can't gate its own `impl`), **`InitFlightError`** (`Flight(FlightError)` / `XPlane(InitResult)` / `Unknown(i32)`), **`init_flight(&Flight)`**, **`update_flight(&FlightUpdate)`**.
- **Feature tables** (crate docs and README): `xplm430` now lists the flight API and its dependencies.
- **Lint overrides (new, 2):** `#[expect(missing_docs, reason = …)]` on `TerrainState` and `WeatherEvolution`, whose 16 and 7 variant names say everything a doc line would (`LightlySnowyAndIcy`, `GraduallyDeteriorating`).
- Unit tests (9): the spec's two examples rebuilt as structs (`minimal_ramp_start_matches_the_spec`, `full_runway_start_matches_the_spec`; compared as parsed JSON, so key order doesn't matter), `other_starts_use_the_right_keys`, `time_and_real_weather_use_the_right_keys`, `update_has_no_aircraft_or_start`, `out_of_range_fields_are_named`, `bad_counts_and_empty_names_are_refused`, `init_results_become_results`, `invalid_flight_is_refused_before_x_plane_is_called`.
- **Not verified against X-Plane yet:** the JSON is built from the spec page; the test bench (chunk 4) and `ex15` are the first time X-Plane reads it.

Chunk 3:

- **`PlanesAccess`** (not `Send`, not `Clone`): `acquire(models)`, `acquire_or_wait(models, on_available)`, `set_active_aircraft_count`, `set_aircraft_model(index, acf)`, `disable_ai(index)`; `Drop` releases.
  - **One per plugin:** a thread-local flag; a second `acquire` while one is held is `AcquireError::AlreadyHeld` (otherwise dropping either would release the other's access).
  - **The available callback:** its closure is kept in a thread-local slot, not passed as a refcon (the SDK can't cancel it, so nothing X-Plane holds can dangle). The C callback is registered only when there's a closure; the trampoline takes the closure out before running it (in `catch_panic`), so it runs once. Acquiring successfully clears the slot.
  - **Models:** `&[Option<&Path>]`, full paths; `None` becomes the empty string the SDK uses for "don't load"; the array is NULL-terminated, and an empty slice passes NULL. **The SDK doesn't say whether the first entry is slot 1**; `ex15` finds out (chunk 4).
- **`AcquireError`** (`Unavailable` / `AlreadyHeld` / `Path`); **`PlanesError::InvalidIndex(usize)`** (slot 0, or too large for a C `int`) for `set_aircraft_model` and `disable_ai`.
- Docs: yielding on `XPLMMessage::ReleasePlanes`, and X-Plane releasing access when the plugin is disabled.
- Unit tests: `ai_slot_refuses_the_user_aircraft`, `models_become_c_strings_with_empty_for_none`, `planes_available_runs_the_waiting_closure_once`.
- `PROGRESS.md`: the exclusive-access rows.
- No new lint overrides.

Chunk 4:

- **Test bench** (`examples/ex0_testbench/tests/planes.rs`, group `planes`): `aircraft_count_is_sane`, `user_aircraft_model_is_an_acf`, `index_past_the_last_slot_has_no_model`, `ai_aircraft_access_is_taken_and_released` (fails with a message if another plugin holds the AI aircraft), `flight_at_unknown_airport_is_refused` (async: makes its own **before-flight-model** flight loop, because the test bench's runner is after-flight-model, where the SDK forbids starting flights; builds a valid `Flight` with this aircraft at a ramp of `ZZZZ` and expects `XPlane(MissingAirport)`).
- **`examples/ex15_planes.rs`** (`required-features = ["xplm430"]`; `check_xplane_version.py` reports XPLM 4.3): **Plugins → Planes Example** with one item per action (log aircraft; place at KSEA; place in the air here; new flight on KSEA 16L; new flight in the air near KSEA; update to night; update to real weather; reload this aircraft; take / release the AI aircraft; load this aircraft into AI slot 1; disable AI 1; two active aircraft). It uses the aircraft being flown, so it works with any installation, and logs the JSON it sends. It yields on `XPLMMessage::ReleasePlanes`, and drops its access in `plugin_disable`.
- **Found while writing `ex15`:** `FlightUpdate { …, ..FlightUpdate::default() }` doesn't compile outside the crate, because the type is `#[non_exhaustive]` (by design, so sections can be added later). Callers write `let mut update = FlightUpdate::default(); update.time = …;`. The example says why.
- `XPLMMessage::AirplaneCountChanged`'s docs named a function that doesn't exist (`count_planes`); now `count_aircraft`.
- **Docs:** README examples table and feature note, `docs/testbench.md` row, `docs/TODO.md` item for the rest of the flight description.
- One lint override in `ex15` (`to_f32`, the same narrowing `#[expect]` as `ex9`'s), listed in the summary.

## In-sim run (2026-11-27)

X-Plane 12.4.4, closed as is at the user's request.

- **Passed:** all 138 test bench tests, including the 5 `planes` tests. X-Plane's own reason for the refused test flight went to `Log.txt` (`Failed to parse ramp start, airport id 'ZZZZ' is not recognized`); the flight carried on.
- **Passed (from `Log.txt`):** Log aircraft; Take AI aircraft (controller became this plugin); a second Take refused with `AlreadyHeld`; Release (controller back to none); Update flight: night; Update flight: real weather; **New flight: KSEA runway 16L** (X-Plane logged `Init … type:'runway_start' apt:KSEA rwy:16L` from our JSON); Place in the air here. No `failed:` line.
- **Reported by the user, not in the `Log.txt` read:** Place at KSEA, and the in-air start (the log shows **Place in the air here**; **New flight: in the air near KSEA** has no line).
- **Not run:** AI aircraft 1: load this aircraft; AI aircraft 1: disable AI; Active aircraft: 2; Reload this aircraft.
- **Open: the slot order for `acquire`'s models.** `ex15` passed the user's C172 as the first model; slot 1 stayed the King Air C90B (still so 19 s later, so not a delayed load). Likely the first entry is slot 0 (the user's, skipped), so slot 1's model goes second (`[None, Some(path)]`), but one run doesn't settle it. `PlanesAccess::acquire`'s docs say "slot order", which is unconfirmed. Recorded in `docs/TODO.md`.

## In-sim checklist

Run once, after chunk 4. Steps 3 onward change your flight, so do them last.

1. **Intended behaviour:**
   - Every test passes, including the 5 `planes` tests; the flight isn't reset by them.
   - Each `ex15` menu item does what its name says; the JSON it logs is accepted by X-Plane.
   - Whether the first model given to `acquire` goes into slot 1 or slot 0 is recorded (the SDK doesn't say).
2. **Setup:**
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex14_shared_data
   python3 scripts/install_plugin.py ex15_planes
   ```
   No traffic or multiplayer plugin that takes the AI aircraft (or note which one). Start a flight anywhere, with **at least one AI aircraft** enabled (Settings → AI aircraft).
3. **Steps** (expected result after each; `Log.txt` lines start `planes:`):
   1. Test bench → **Run all tests**. Expected: 0 failed, 0 panics; the flight wasn't reset.
   2. Planes Example → **Log aircraft**. Expected: counts, and slot 0 is your aircraft's `.acf`.
   3. **Take AI aircraft**. Expected: `took the AI aircraft`, then the slot list. **Note which slot now shows your aircraft's `.acf`** (1 or another).
   4. **AI aircraft 1: load this aircraft**, then **AI aircraft 1: disable AI**, then **Active aircraft: 2**. Expected: slot 1 shows your aircraft; the AI aircraft stops flying itself (look at it in the map or an external view).
   5. **Release AI aircraft**. Expected: `released … (had them: true)`; **Log aircraft** shows `controller None`.
   6. **Update flight: night**, then **Update flight: real weather**. Expected: it gets dark; the weather changes to real weather. No `failed:` line.
   7. **New flight: KSEA runway 16L**. Expected: your aircraft on 16L at KSEA, engines running, daytime. `Log.txt` has the JSON it sent. No `failed:` line.
   8. **New flight: in the air near KSEA**. Expected: flying south near KSEA at about 900 m.
   9. **Place in the air here**, then **Place at KSEA**, then **Reload this aircraft**. Expected: each moves or reloads the aircraft as named.
4. **If a step fails, capture:** `Log.txt` (search for `planes:` and `[testbench]`; X-Plane's own reason for a refused flight goes to `Log.txt` too), the test bench's `results.json`, and a screenshot.

## Chunks

1. Module; the user's aircraft (`set_users_aircraft`, `place_user_at_*`), global access (`count_aircraft`, `aircraft_model`); unit tests.
2. Flight descriptions (`flight` submodule, `serde`), `init_flight`, `update_flight`; unit tests.
3. Exclusive access (`PlanesAccess`, the available callback); unit tests.
4. Test bench tests; `ex15_planes` (a menu item for each action); `PROGRESS.md`, README examples table, `docs/testbench.md`, TODO item for the later flight sections; in-sim checklist.

## Decisions

Answered 2026-11-27:

1. **Flight JSON:** typed structs serialized with `serde` / `serde_json` (new dependencies, approved with this answer), so mistakes are caught before X-Plane sees them. See [Flight descriptions](#flight-descriptions-typed-decision-1).
2. **Exclusive access:** the `PlanesAccess` guard.
3. **Test bench:** includes an `init_flight` error test that leaves the flight alone (now "an airport that doesn't exist", as typed structs can't produce malformed JSON).
4. **Example:** `ex15_planes`, with a menu item for each action.
5. **Flight JSON scope:** the core sections now (aircraft and livery, all five starts, weight and fuel, engines, time, weather real or preset); failures, weapons, AI / formation / incursion aircraft and custom weather later.
