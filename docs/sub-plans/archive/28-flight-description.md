# The rest of the flight description

**Status:** done (2026-12-13); in-sim checklist passed (incursion execute and clear: no visible effect, retried later from the TODO). Scope: everything on Laminar's page but the formation aircraft (decision 5).

| Chunk | Status |
|---|---|
| 1. In-sim probe | Done (2026-12-13): runs 1–4; discrepancy 21 confirmed |
| 2. Fix the existing keys | Done (2026-12-13): preset air speeds are sent as `speed_mode`; test `preset_air_speed_is_sent_as_speed_mode`. In-sim: `ex15`'s **New flight: in the air near KSEA** goes on the chunk 7 checklist (probe A2 already showed X-Plane accepts this JSON) |
| 3. Weight | Done (2026-12-13): `FlightWeight` is `#[non_exhaustive]` with `FlightWeight::new(payload, fuel)` (breaking) and gains external tanks, JATO, jettisonable, shiftable, de-ice holdover and fluid, oxygen pressure and `SlungLoad`; tests `every_weight_field_matches_the_spec`, `weight_always_has_both_lists`, `negative_or_unnamed_loads_are_refused`. In-sim (chunk 7): a slung load, to find what `obj_path` is relative to |
| 4. Failures and weapons | Done (2026-12-13): `Failures` (`new(fix_everything)`, always sent), `Failure` (`new(name, mode)`), `FailureMode` (a value only on the timed and threshold modes), `Weapon` (`new(hardpoint, file_name)`); `weapons` and `failures` on `Flight` and `FlightUpdate`, sharing one check-and-write path (`Shared`). Tests `failures_and_weapons_match_the_spec`, `untimed_failures_have_no_value`, `bad_failures_and_weapons_are_refused`. In-sim (chunk 7): a timed failure through the typed API; the dataref values 1–4 that `FailureMode`'s docs give (0, 5 and 6 were seen in the probe) |
| 5. AI and incursion aircraft | Done (2026-12-13): `AiAircraft` (`new(aircraft, mission)`), `AiMission`, `Incursion` (`Clear` carries no aircraft); `ai_aircraft` and `incursion` on `Flight` and `FlightUpdate`; module docs say why formation is left out. Tests `ai_aircraft_and_incursion_match_the_spec`, `clearing_an_incursion_sends_no_aircraft`, `other_aircraft_need_a_path`. In-sim (chunk 7): a combat-team AI aircraft and a runway incursion (arm, execute, clear) |
| 6. Custom weather | Done (2026-12-13): `WeatherDefinition::Custom(CustomWeather)` (`WeatherDefinition` loses `Copy` / `Eq`); `CustomWeather::new(lat, lon, elevation, visibility)`, `FlightCloudLayer` (≤ 3), `CloudType`, `FlightWindLayer` (≤ 13); `WeatherScenario` is `#[non_exhaustive]` with `WeatherScenario::new(definition)` (calm defaults) and `FlightWeather` `#[non_exhaustive]` (breaking). The layer types have a `Flight` prefix: the weather module already has `CloudLayer` / `WindLayer` (different units). Sent with X-Plane's names: `altimeter_setting_in_mbar`, `clear_air_turbulence_ratio`, `cumulonimbus`. Tests `custom_weather_uses_x_planes_names`, `cumulonimbus_is_spelled_as_x_plane_reads_it`, `bad_custom_weather_is_refused`. In-sim (chunk 7): a custom weather update (cloud, pressure, wind, turbulence datarefs) |
| 7. Example, docs, in-sim checklist | Done (2026-12-13): the probe is removed; `ex15`'s **Flight description** submenu uses the typed API; README, `PROGRESS.md`, TODO; [in-sim checklist](#in-sim-checklist) passed |

Plan [14](14-planes.md) wrapped `XPLMInitFlight` / `XPLMUpdateFlight` with typed `Flight` / `FlightUpdate` structs for part of Laminar's [flight initialization format](https://developer.x-plane.com/article/flight-initialization-api/). This plan adds the rest: failures, weapons, AI / formation / incursion aircraft, custom weather (clouds and wind layers), the slung load and the other weight fields.

All of it is behind `xplm430`, like the rest of `xplmwrap_planes/flight.rs`. No new SDK symbols, so `PROGRESS.md` only gets a note.

## What X-Plane actually parses

Laminar's page (X-Plane 12.4.0, last updated 2026-07-28) and the X-Plane 12.4.4 binary don't agree. The binary's parser keeps its key names and error messages as plain strings (found with `strings` on the Mac executable). Where they differ, the binary is probably right, but the in-sim probe (chunk 1) decides.

| Page says | Binary has | Affects |
|---|---|---|
| `speed_enum` | `speed_mode` (and no `speed_enum` at all) | **Existing code.** Air starts with a preset speed are probably refused. |
| `"weather": "use_real_weather"` | "`use_real_weather` must be true, with an optional `time_source` string" (`sim_clock` / `real_world`) | **Existing code** (`FlightWeather::Real`). Plan 14's in-sim run reported real weather working, so maybe both forms are accepted. |
| `formation_aircraft` | `formation` | New |
| `altimeter_setting_in_hpa` | `altimeter_setting_in_mbar` | New |
| `turbulence_ratio` (wind layer) | `clear_air_turbulence_ratio` | New |
| `cumulunimbus` | `cumulonimbus` | New |
| failure names `fuel_water`, `inverter0` | `rel_fuel_water`, `rel_inverter0`, … (about 780; note `rel_inverter0`, while the dataref is `rel_invert0`) | New |
| `fix_everything` optional, default true | "fix_everything field is missing" is an error | New |
| `value` needed only for some failure types | "Required key 'value' not found" (for which types?) | New |
| `clear_incursion` is a type | The error message lists only the other three; the string exists | New |
| A custom weather definition has no scenario fields | The parser requires `definition` plus all six scenario fields | New: a custom definition goes **inside** `WeatherScenario` |
| (not on the page) | `livery_index`, `start_with_running_engines`, `legacy_payload_weight_in_kilograms`, `legacy_cg_offset_in_meters`, `slung_weight_in_kilograms`, `time_source` | Not wrapped (decision 3) |

These are recorded, as suspected, in [SDK discrepancy 21](../../sdk-discrepancies.md#21-the-flight-json-page-and-x-planes-parser-disagree). The probe confirms or clears each row, and the entry is updated with the results. **Rule for the wrappers:** the types follow the page; where the probe shows the page is wrong, the wire format follows what X-Plane accepts, and the item's doc comment and the discrepancy entry say so.

## The new types (sketch)

Same approach as plan 14: the types rule out what the format forbids, `to_json` checks ranges and counts and names the field, and private `Wire*` structs carry Laminar's key names.

```rust
// Flight and FlightUpdate both gain these (unless the probe shows an update refuses one):
pub failures: Option<Failures>,
pub weapons: Vec<Weapon>,                    // empty: leave as is
pub ai_aircraft: Vec<AiAircraft>,
pub incursion: Option<Incursion>,

pub struct Failures {                         // #[non_exhaustive], Failures::new(fix_everything)
    pub fix_everything: bool,
    pub mean_time_between_failures_hours: Option<f64>,   // 0 turns random failures off
    pub failures: Vec<Failure>,
}
pub struct Failure { pub name: String, pub mode: FailureMode }   // name: decision 4
pub enum FailureMode {
    AlwaysWork, Inoperative, AtCommandTrigger,            // value sent as 0 if X-Plane needs one
    MeanTimeHours(f64), ExactTimeHours(f64), AtSpeedKnots(f64), AtAltitudeFeet(f64),
}
pub struct Weapon { pub hardpoint: u32, pub file_name: String }  // .wpn, aircraft folder first
pub struct AiAircraft { pub aircraft: AircraftSpec, pub mission: AiMission }
pub enum AiMission { Atc, CombatRed, CombatBlue, CombatGreen, CombatGold }
pub enum Incursion {                          // "clear" carries no aircraft, if the probe allows
    Flight(AircraftSpec), RunwayArm(AircraftSpec), RunwayExecute(AircraftSpec), Clear,
}

// FlightWeight gains (decision 1: #[non_exhaustive] + FlightWeight::new(payload, fuel)):
pub jato_kg, jettisonable_kg, shiftable_kg: Option<f64>,
pub deice_holdover_minutes, deice_fluid_liters, oxygen_pressure_mbar: Option<f64>,
pub external_fuel_tank_kg: Vec<f64>,
pub slung_load: Option<SlungLoad>,            // { obj_path: String, weight_kg: f64 }, both required

// WeatherDefinition gains (decision 1: loses Copy and Eq):
Custom(CustomWeather),
pub struct CustomWeather {                    // #[non_exhaustive], CustomWeather::new(lat, lon, elev, vis)
    pub latitude, longitude, elevation_m, visibility_km: f64,
    pub temperature_c, altimeter_mbar, precipitation_ratio: Option<f64>,
    pub clouds: Vec<FlightCloudLayer>,              // at most 3
    pub wind: Vec<FlightWindLayer>,                 // at most 13
}
pub struct FlightCloudLayer { pub kind: CloudType, pub cover_ratio, base_ft_msl, top_ft_msl: f64 }
pub enum CloudType { Cirrus, Stratus, Cumulus, Cumulonimbus }
pub struct FlightWindLayer {                        // #[non_exhaustive], FlightWindLayer::new(alt, speed, dir)
    pub altitude_ft_msl, speed_kt, direction_true: f64,
    pub gust_increase_kt, shear_degrees, turbulence_ratio: Option<f64>,
}
```

**Checked by `to_json`:** finite numbers; ratios 0–1; headings 0–360; latitude and longitude; non-negative weights, distances and times; at most 3 clouds and 13 wind layers; a cloud's base below its top; non-empty names and paths. Not checked: whether a failure name, `.wpn` file or hardpoint exists (only X-Plane knows; its reason goes to `Log.txt`).

## Chunks

1. **In-sim probe** (needs one X-Plane run, early, before the types are fixed). A temporary **Probe** submenu in `ex15_planes` sends hand-written JSON and logs X-Plane's result and reason, one item per question: `speed_mode` vs `speed_enum`; the two real-weather forms; `rel_fuel_water` vs `fuel_water`; a failure with no `value` for `always_work` / `inoperative` / `fail_at_command_trigger`; `formation` vs `formation_aircraft`; `altimeter_setting_in_mbar` vs `_hpa`; `cumulonimbus`; `clear_incursion` with and without an aircraft; and which new sections `update_flight` accepts (and whether an update's weight still needs both arrays). The JSON goes through the new raw functions (decision 2), which this chunk adds.
2. **Fix the existing keys** the probe shows are wrong (`speed_mode`, real weather), starting with a failing unit test; sdk-discrepancies entries.
3. **Weight:** the extra fields and the slung load.
4. **Failures and weapons.**
5. **AI and incursion aircraft** (formation left out, decision 5).
6. **Custom weather:** clouds and wind layers.
7. **`ex15_planes`** menu items for each new section (replacing the probe menu); unit tests (serialization of every new section compared as parsed JSON, every new check); module docs; README if needed; `docs/TODO.md`; in-sim checklist.

Test bench: nothing new is planned. Every new section changes the flight, and test bench tests leave the sim as they found it. The one refusal test that plan 14 has (an unknown airport) already covers the error path.

## Chunk 1: probe run

**Built:** `init_flight_json` / `update_flight_json` (the typed functions now call them), a unit test (`raw_json_with_a_nul_is_refused_before_x_plane_is_called`), and a temporary `probe` module in `ex15_planes`: 25 probes (A existing keys, B failures, C custom weather, D other aircraft, E weight and weapons) and **Probe: log state again**. Each logs `planes: probe <name>`, the JSON, `planes: probe result: …`, then `planes: probe state: …` (`rel_fuel_water`, `weather_source`, `sealevel_pressure_pas`, `turbulence[0..3]`, `cloud_type[0..3]`, aircraft count).

**How to read the results:** a refused probe gives `probe result: X-Plane refused the flight: Invalid`, and X-Plane's own reason just before it in `Log.txt`. An accepted probe may still have had a key ignored, which the state line shows: `rel_fuel_water` 6 is inoperative and 0 working; in C3 / C4 `sealevel_pressure_pas` about 99000 means the `hpa` key worked and about 97000 the `mbar` key, and turbulence about 3 or 9 the same for the two turbulence keys (the dataref is 0–10); `cloud_type[0]` 3 is cumulonimbus; `weather_source` 1 is real weather.

**Run 1** (2026-12-13, X-Plane 12.4.4, macOS; the RV-10):

- `speed_enum` refused ("required to either have a 'speed_in_meters_per_second' or a 'speed_mode' field"); `speed_mode` works. The page is wrong, and **the crate's preset-speed air starts are broken** (chunk 2).
- Real weather: the string form and `{"use_real_weather": true}` both work.
- Failure names: the page's `fuel_water` works (dataref 6, inoperative); `rel_fuel_water` is silently ignored. B3–B5 used `rel_fuel_water`, so they were inconclusive; run 2 repeats them with `fuel_water`.
- Custom weather: without the scenario fields, refused; `cumulunimbus` refused; `altimeter_setting_in_hpa` and `turbulence_ratio` silently ignored; `altimeter_setting_in_mbar` (pressure 97030 Pa) and `clear_air_turbulence_ratio` (turbulence 0.9) work.
- `clear_incursion`: accepted with or without an aircraft.
- Formation: `formation_aircraft` silently ignored in an update; `formation` refused with "aircraft spec is missing path member: null", so it probably wants `{"aircraft": {…}}` (D8, D9 in run 2). D6 (init with `formation_aircraft`) inconclusive: the second aircraft may have been D5's AI aircraft.
- `ai_aircraft` works in an update.
- Not run (the menu was too tall for the screen): B6, D7, E1–E3. Run 2 has one submenu per group.

**Run 2** (2026-12-13):

- Failure `value`: not needed for `inoperative` (dataref 6), `always_work` (0) or `fail_at_command_trigger` (5); **required** for `fail_mean_time_in_hours` ("Required key 'value' not found"), and so presumably for the other timed and threshold modes.
- `fix_everything` is **required** ("fix_everything field is missing"); the page says optional, default true.
- Weight: both arrays are **required**, even in an update ("field 'fueltank_weight_in_kilograms' and/or 'payload_weight_in_kilograms' missing"); with them, the extra fields are accepted.
- `formation` (plain spec) refused again in an init (D7). Formation otherwise inconclusive: AI aircraft were set to 1, and slot 1 was re-placed airborne after both D6 and D9.
- `weapons` accepted in an update (E3).

**Run 3** (2026-12-13, AI aircraft 0):

- D6, D9 and D8 were all accepted, and the aircraft count stayed at 1: no formation aircraft. With no AI slot, perhaps there's nowhere to put one.
- E3: the Sidewinder appeared on the F-14 (seen by the user). `weapons` works in an update.
- Next (run 4): D10–D12 use the Cessna 172 as the formation aircraft with AI aircraft at 1, so `Log aircraft` shows whether slot 1 became the Cessna.

**Run 4** (2026-12-13, AI aircraft 1, a third-party C-130 in slot 1): D10, D11 (each twice) and D12 accepted; slot 1 stayed the C-130 and no Cessna appeared on the map. The C-130 was re-placed on each new flight, as X-Plane does with any AI aircraft. **No form gives a formation aircraft.** All results are in [SDK discrepancy 21](../../sdk-discrepancies.md#21-the-flight-json-page-and-x-planes-parser-disagree) (confirmed).

## In-sim checklist

Run once, after chunk 7. Every step logs to `Log.txt` with the prefix `planes:`; each update logs the JSON it sent (`planes: updating …`), then `failed: …` if X-Plane refused it.

**Intended behaviour:** each part of the description reaches X-Plane through the typed API and has its effect: the datarefs logged after each step change as expected. Refusals: none expected; X-Plane's reason for any refusal is in `Log.txt` just before the `failed:` line.

**Setup:** install with `cargo xtask install ex15_planes --global`. **Settings → AI aircraft** at 0. Start a flight in the RV-10 (or any Laminar aircraft) on the ground at any airport. Steps 6–7 need the F-14 later.

**Steps** (menu: **Plugins → Planes Example**):

1. **New flight: in the air near KSEA** (the typed air start, chunk 2). Expected: you're flying south near KSEA at about 900 m, at approach speed; no `failed:` line.
2. **Flight description → Failures: one of each timed mode.** Expected: `failure vasi: Some(1)`, `rwy_lites: Some(2)`, `fuel_water: Some(3)`, `door_open: Some(4)`. (Checks the values `FailureMode`'s docs give.)
3. **Flight description → Failures: fix everything.** Expected: all four `Some(0)`.
4. **Flight description → Weather: storm here.** Expected: `sealevel_pressure_pas` about 99500, `cloud_type` starting `3.0`, `turbulence` starting `0.5`; a storm cloud layer outside (give it a few seconds). Then **Update flight: real weather** to put the weather back.
5. **Flight description → AI aircraft: add a red-team one.** Expected: the log shows `2 aircraft`, slot 1 this aircraft.
6. **Flight description → Incursion: arm**, then **Incursion: execute**, then **Incursion: clear**. Best on a runway (e.g. **New flight: KSEA runway 16L** first). Expected: the incursion datarefs change from 0 after arm or execute and go back to 0 after clear; an aircraft near or on the runway. Note what you see.
7. **Flight description → Slung load: a wheel chock.** Expected: `slung_load_max_xyz` not all zeros, and a chock hanging under the aircraft (easiest to see from outside). If it's all zeros, X-Plane didn't find the object at a path relative to the X-Plane folder: note it.
8. Load the **F-14**, then **Flight description → Weapons: Sidewinder on hardpoint 0.** Expected: a Sidewinder on hardpoint 0; no `failed:` line.

**If a step fails, capture:** `Log.txt` (the `planes:` lines, and X-Plane's lines just before each `failed:`), and a screenshot for the visual steps (4, 6, 7, 8).

**Run 1** (2026-12-13, X-Plane 12.4.4, macOS):

- **Passed:** 1 (X-Plane logged `Init … lle_air_start … ele(ft):2952`; no `failed:`), 2 (failure datarefs 1, 2, 3, 4: `FailureMode`'s docs are right), 3 (all 0), 4 (99530 Pa, cloud type 3, turbulence 0.5; the storm seen), 5 (`2 aircraft`), 7 (`slung_load_max_xyz` `[0.254, 0.152, 0.102]`, a chock's size, so **`obj_path` is relative to the X-Plane folder**; the chock itself wasn't looked for), 8 (the Sidewinder seen).
- **Not run:** 6 (incursion); run 2 below.
- Also seen: X-Plane's message 116 again at start-up ([SDK discrepancy 19](../../sdk-discrepancies.md#19-x-plane-sends-an-undocumented-message-116)).

**Run 2** (2026-12-13, step 6 only, the Cessna 172 G1000): **arm** loaded the incursion aircraft into slot 2 on the ground east of 16L, facing west, holding short (seen). **Execute**, sent three times (on the runway, then twice on a 3 nm final), was accepted but the aircraft never entered the runway. **Clear** was accepted; the aircraft stayed. The incursion failure datarefs stayed 0 throughout, so the example now logs the aircraft slots instead. Decided: document and close; `Incursion`'s docs say what was seen, discrepancy 21 has it as suspected, and a TODO item retries it.

## Decisions (answered 2026-12-13)

1. **Breaking changes: future-proof now.** `FlightWeight`, `WeatherScenario` and `FlightWeather` become `#[non_exhaustive]` with constructors, so later additions aren't breaking; `WeatherDefinition` drops `Copy` and `Eq`.
2. **Raw JSON: public.** `init_flight_json(&str)` / `update_flight_json(&str)` are an escape hatch for keys the types don't cover; the probe uses them. They're added in chunk 1.
3. **Undocumented keys: none wrapped for now.** Only what Laminar documents gets types; the others (`livery_index`, `start_with_running_engines`, `legacy_*`, `slung_weight_in_kilograms`, `time_source`) stay reachable through the raw JSON functions. A TODO item records them for later. If the probe shows real weather needs the object form, `FlightWeather::Real` sends `{"use_real_weather": true}` without `time_source`.
4. **Failure names: `String`.** The docs say where the names come from; the probe settles whether `rel_` is needed.
5. **Formation aircraft: left out** (decided 2026-12-13, after run 4). No form works in X-Plane 12.4.4 (discrepancy 21), so there's no typed field; the module docs say why, and `init_flight_json` can still send it. Revisit if a newer X-Plane makes it work.
