# Undocumented flight JSON keys

Find out what the flight JSON keys that X-Plane 12.4.4 reads, but Laminar's page doesn't list, actually do. Then decide which to type in `Flight` / `FlightUpdate`. TODO item: "Undocumented flight JSON keys" ([SDK discrepancy 21](../../sdk-discrepancies.md#21-the-flight-json-page-and-x-planes-parser-disagree); the keys were first noted in [plan 28](28-flight-description.md), decision 3).

**Status: done 2026-12-17.** Chunk 1 (four in-sim probe rounds) and part 2 (the types, and its in-sim checklist) are finished; merged into `dev` and archived. Goes out in 0.2.0.

| Chunk | Status |
|---|---|
| 1. In-sim probe | Done: four rounds (results below). The probe submenu was replaced in chunk 2c by `ex15`'s **Undocumented flight keys** submenu, which uses the typed fields |
| 2. Types for the keys that work (after a decision) | Done 2026-12-17: part 2 below, in-sim checklist run the same day |

## What the binary says (2026-12-16)

These come from `strings` on X-Plane 12.4.4-r2's Mac executable. The parser's key names and error messages are kept as plain strings, roughly in source order, so where a key sits among them hints at which JSON object reads it. These are hypotheses; the probe decides.

| Key | Where it seems to be read | Evidence | How to tell it worked |
|---|---|---|---|
| `livery_index` | the aircraft spec, next to `path` and `livery` | It sits between "Failed to parse aircraft_spec: no aircraft file…" and "…livery %s not found for aircraft at path: %s". | `sim/aircraft/view/acf_livery_index` |
| `time_source` | real weather: `{"use_real_weather": true, "time_source": "sim_clock" \| "real_world"}` | It's spelled out by X-Plane's own errors: "'use_real_weather' must be true, with an optional 'time_source' string" and "Valid options are: 'sim_clock', 'real_world'". There's also an internal `rwx_time_source` type. | `sim/weather/region/rwx_time_source` (0 real time, 1 sim time) |
| `start_with_running_engines` | the top level, or a start object | It comes after the top-level keys (`engine_status`, `use_system_time`) and before the runway start's `final_distance_in_nautical_miles`. | `sim/flightmodel/engine/ENGN_running[0]` |
| `legacy_payload_weight_in_kilograms`, `legacy_cg_offset_in_meters` | `weight`, as an alternative to the payload array | They're listed with the weight keys. An assertion string, `std::holds_alternative<weight_spec::payload_array>(weight.current_payload)`, shows the payload is a variant: probably an array, or one total plus a CG offset, as in X-Plane 11. | `sim/flightmodel/weight/m_fixed` (the payload total), `sim/flightmodel/misc/cgz_ref_to_default` (the CG) |
| `slung_weight_in_kilograms` | `weight`, with `slung_load_obj_path` (also not on the page), as a flat form of `slung_load`; or inside `slung_load` instead of `weight_in_kilograms` | It sits right before "Slung load spec invalid, missing 'path_to_obj' and/or 'weight_in_kilograms'". `slung_load_obj_path` is among the top-level keys. | `sim/flightmodel/weight/m_jettison`, `sim/aircraft/overflow/acf_jett_is_slung`, and seeing the load |

**New:** `slung_load_obj_path` is also undocumented. It's added to the list here and to discrepancy 21.

## Chunk 1: in-sim probe

The same method as [plan 28's probe](28-flight-description.md#chunk-1-probe-run):
- A temporary **Probe** submenu in `ex15_planes` sends hand-written JSON through `init_flight_json` / `update_flight_json`.
- For each probe it logs `planes: probe <name>`, the JSON, X-Plane's result, and a state line with the datarefs above.
- X-Plane silently ignores keys it doesn't know, so only the datarefs show whether a key did anything.
- The submenu is removed after the run.

Each probe starts from the C172 at KSEA, to keep runs comparable (a ramp start: engines cold, unless a probe says otherwise).

| Probe | JSON (the part that changes) | Question |
|---|---|---|
| L1 | `"aircraft": {"path": "<C172>", "livery_index": 1}` | Does it pick a livery by number? (`acf_livery_index` 1) |
| L2 | `livery_index: 99` | Is a missing index refused ("livery … not found"), or ignored? |
| L3 | `livery: "<a name>"` and `livery_index: 1` together | Which wins? |
| T1 | `"weather": {"use_real_weather": true, "time_source": "sim_clock"}` | Is `rwx_time_source` 1? |
| T2 | the same with `"real_world"` | Is it 0? |
| T3 | `"time_source": "tomorrow"` | Refused with X-Plane's message? (Confirms the key's place.) |
| E1 | top-level `"start_with_running_engines": true`, ramp start | Are the engines running? |
| E2 | the same inside `ramp_start` | Same question, the other place |
| E3 | `false` on a runway start, if E1 or E2 worked | Does it stop running engines (runway starts usually run)? How does it differ from `engine_status`? |
| W1 | `weight`: the fuel array, plus `legacy_payload_weight_in_kilograms: 150` and `legacy_cg_offset_in_meters: 0.1`, **without** the payload array | Accepted? `m_fixed` 150, the CG moved by 0.1 m? |
| W2 | W1 **plus** the payload array | Which wins, or refused? |
| W3 | `legacy_payload_weight_in_kilograms` without `legacy_cg_offset_in_meters` | Is the CG key optional? |
| S1 | `weight`: `slung_load_obj_path` + `slung_weight_in_kilograms` (no `slung_load` object) | Does a slung load appear? (`m_jettison`, `acf_jett_is_slung`) |
| S2 | `slung_load: {"path_to_obj": …, "slung_weight_in_kilograms": 250}` | Or is it a second name inside `slung_load`? |
| U1 | The working forms above, through `update_flight_json` | Does an update read them too? |

Each probe that's refused gives X-Plane's reason in `Log.txt` just before the result line, as in plan 28.

**As built** (the table above, with controls added):
- **E0** and **E3** are controls: the same starts without the key, to see X-Plane's default.
- **E1** and **E2** try `false` on a runway start, which normally starts with the engines running.
- **E4** and **E5** try `true` on a ground start, which normally starts cold.
- **E6** tries it in an update.
- **S3** tries the flat slung load at the top level.
- The L and E probes load Laminar's C172 (`Aircraft/Laminar Research/Cessna 172 SP/`). The W and S probes keep the current fuel and payload.

### In-sim checklist (chunk 1)

1. **Intended behaviour:** each probe logs `planes: probe <ID> …`, its JSON, `planes: probe result: accepted` (or X-Plane's refusal, with X-Plane's reason on a line just before it), then a `planes: probe state:` line. The state line shows the livery index and path, `rwx_time_source`, `weather_source`, `ENGN_running[0..2]`, `m_fixed`, `m_stations[0..4]`, `cgz_ref_to_default`, `m_jettison`, `acf_jett_is_slung` and `slung_load_max_xyz`. X-Plane never crashes; a refusal is a result, not a failure.
2. **Setup:**
   - X-Plane 12.4.4 with Laminar's Cessna 172 SP installed (it comes with X-Plane), any flight to start from.
   - `cargo xtask install ex15_planes --global`.
   - The menu is **Plugins → Planes Example → Probe (plan 36)**.
3. **Steps:** for each row, choose the item, wait until the aircraft has loaded (a few seconds for the init probes), then choose **Log state again**. Glance at the result where the row says so. The log is what's needed, so a row is done when you've run it.

| Done | Step | Action | Expected result |
|---|---|---|---|
| [x] | L1 | **L1** | Probably the C172 in livery 1: `livery_index 1`, and its livery path. Glance at the paint. |
| [x] | L2 | **L2** | Either a refusal ("livery … not found"), or the default livery. |
| [x] | L3 | **L3** | Shows which wins: the `waves` livery's path, or index 1. |
| [x] | T1 | **T1**, wait about 10 s, then **Log state again** | `rwx_time_source 1`, `weather_source 1`. |
| [x] | T2 | **T2**, wait, then **Log state again** | `rwx_time_source 0`. |
| [x] | T3 | **T3** | Refused, with "unknown real weather 'time_source' 'tomorrow'" just before the result. |
| [x] | E0 | **E0**, wait for the load, then **Log state again** | The runway default: probably `ENGN_running [1, 0]` (the C172 has one engine). |
| [x] | E1 | **E1**, wait, **Log state again** | If the top-level key works: `ENGN_running [0, 0]`, the engine off. |
| [x] | E2 | **E2**, wait, **Log state again** | The same question, with the key inside `runway_start`. |
| [x] | E3 | **E3**, wait, **Log state again** | The ground-start default: probably the engine off. Check that the aircraft is near the start of 16L, not somewhere odd. (The position is approximate, typed by hand. In the run, the aircraft sat to the right of the threshold markings, off the centreline; that doesn't affect the engine test.) |
| [x] | E4 | **E4**, wait, **Log state again** | If the top-level key works: the engine running. (Same approximate position as E3: right of the threshold markings in the run.) |
| [x] | E5 | **E5**, wait, **Log state again** | The same question, with the key inside `lle_ground_start`. (Same approximate position as E3: right of the threshold markings in the run.) |
| [x] | E6 | **E6** (engine running from E4 or E5, if either worked) | Does an update stop the engine? |
| [x] | W1 | **W1** | Accepted with `m_fixed` about 150, and `cgz_ref_to_default` moved? Or refused for the missing payload array? |
| [x] | W2 | **W2** | Accepted or refused; if accepted, which payload won (`m_fixed`, `m_stations`). |
| [x] | W3 | **W3** | Is the CG key optional? |
| [x] | S1 | **S1**, then look under the aircraft | A chock hanging below, `m_jettison` 200, `acf_jett_is_slung` 1, `slung_load_max_xyz` non-zero? |
| [x] | S2 | **S2**, then look | The same question, with `slung_weight_in_kilograms` inside `slung_load`. |
| [x] | S3 | **S3**, then look | The same, at the top level. |

4. **If it fails, capture:** `Log.txt` (all the `planes:` lines and X-Plane's lines just before each result), and a screenshot of anything odd: the paint, the aircraft's position, the slung load.

### Run 1 results (2026-12-16)

The log's state lines, read probe by probe. An init that keeps the same aircraft returns before the livery has loaded, so a livery change shows on the next state line.

| Key | Result |
|---|---|
| `livery_index` | **Works.** L1: index 1 (`full_white`). L2 (99): accepted, no error; the default livery (index 0, empty path). L3 (`livery: "waves"` + `livery_index: 1`): index 1, so the index wins over the name. |
| `time_source` | **Works.** T2 set `rwx_time_source` from 1 to 0. T1 is inconclusive on its own (it was already 1). T3 was refused: "weather json invalid: unknown real weather 'time_source' 'tomorrow'. Valid options are: 'sim_clock', 'real_world'". |
| `start_with_running_engines` | **Works at the top level of an init.** E0 (runway, control): running. E1 (top-level `false`): stopped, and still stopped on the log-again. E2 (inside `runway_start`): ignored. E6 (update): ignored. E3 (ground, control) already started running, so E4 and E5 (`true`) say nothing; E7 in round 2 tries `false` on the ground. |
| `legacy_payload_weight_in_kilograms` | **Works, without the payload array** (X-Plane's error message says both arrays are required). W1: accepted, `m_fixed` 150, spread over the stations. W2 (with the payload array too): the legacy total won, and the stations were spread again. W3: the CG key is optional. |
| `legacy_cg_offset_in_meters` | **Unclear.** W1 (150 kg, CG 0.1) and W3 (120 kg, no CG) spread the load in exactly the same proportions, so the CG change seen probably came from the payload alone. W4 and W5 in round 2 try −0.3 and +0.3. |
| `slung_weight_in_kilograms`, `slung_load_obj_path` | S2 was refused: "Slung load spec invalid, missing 'path_to_obj' and/or 'weight_in_kilograms'", so it's not another name inside `slung_load`. S1 (flat in `weight`) and S3 (top level) were accepted with no visible load and no dataref change. It's not yet known whether the C172 takes a slung load at all: round 2's S0 is the control. |

A livery change at 20:40:02 came from X-Plane's Flight Configuration screen (it applied an air start for aircraft 1), not from a probe.

### Round 2 checklist

Run after round 1, with the same setup. The Probe submenu now has **Log state again** at the top, then one submenu per group (L, T, E, W, S); the new items are at the end of each group's submenu.

| Done | Step | Action | Expected result |
|---|---|---|---|
| [x] | L4 | **L4**, wait, **Log state again** | Control for the name: the `waves` livery's path. If it isn't, the `livery` name doesn't work either. |
| [x] | L5 | **L5**, wait, **Log state again** | Index 2, and which livery that is (its path). |
| [x] | T4 | **T4** (after T2 left it at 0), wait about 10 s, **Log state again** | `rwx_time_source` 1. |
| [x] | E7 | **E7**, wait, **Log state again** | The engine stopped (`ENGN_running [0, 0]`), so the top-level key works for ground starts too. |
| [x] | W4 | **W4** | 150 kg; note `cgz_ref_to_default` and `m_stations`. |
| [x] | W5 | **W5** | 150 kg. If the CG key works, `cgz_ref_to_default` and the stations differ from W4. |
| [x] | S0 | **S0**, then look under the aircraft from outside | Control: does the C172 take the documented slung load? A chock below, and the datarefs that change. |
| [x] | S4 | **S4** (after S0), **Log state again** | Does `slung_weight_in_kilograms` change the load's weight (compare with S0's state line)? |

**Run 2, first try (2026-12-16): X-Plane crashed after L4.**

- The startup flight was at LOWS with an AI RV-10 (aircraft 1) on an air start. X-Plane loaded it from the flight configuration, not from this example.
- L4 moved the user's aircraft to KSEA and was accepted. X-Plane re-created aircraft 1 too.
- Moments later aircraft 1's flight model failed with "value is nan or inf" (`vx_wrl` in `fm_wind_acf.cpp:729`), followed by a fatal assert.
- The L4 JSON has no AI section and matches round 1's working probes. The NaN is in an AI aircraft our JSON doesn't mention, so this looks like an X-Plane bug in re-placing AI aircraft on a flight start. It's a candidate for a Laminar report if it reproduces with a plain `runway_start` and no undocumented keys.
- The crash also logged "An unknown plugin has bypassed XPLM". That line came inside the crash, after the fatal assert. It's probably part of the failure, not its cause, but it's worth checking if the crash comes back with AI aircraft off.
- **Rerun with AI aircraft set to 0** in the Flight Configuration screen.
- L4's state line was logged before the livery finished loading (`livery_path ""`), so **Log state again** after each L probe is needed, as the checklist says.

**Run 2 (2026-12-16), with AI aircraft set to 0: no crash.** Read from the state lines (each probe's own line, then its **Log state again** line):

| Key | Result |
|---|---|
| `livery` (documented, control) | **Works.** L4 (`waves`): index 4, path `liveries/waves/`. So in L3 the index really did win over a working name. |
| `livery_index` | **Works,** confirmed. L5 (2): index 2, path `liveries/old_style/`. The index counts the liveries alphabetically from 1, after the default (0): `full_white` 1, `old_style` 2, `scratches` 3, `waves` 4. |
| `time_source` | **Works,** both ways. T4 (`sim_clock` after T2's `real_world`): `rwx_time_source` went from 0 to 1. |
| `start_with_running_engines` | **Works at the top level of an init, for ground starts too.** E7 (ground, `false`): `ENGN_running [0, 0]`, where E3 (control) started running. |
| `legacy_cg_offset_in_meters` | **Works.** W4 (−0.3): `cgz_ref_to_default` 0.111, stations [37.9, 34.0, 27.8, 31.7]. W5 (+0.3): 0.185, stations [16.7, 34.0, 27.8, 11.1]. A positive offset moves the CG aft. It moves less than the offset (0.074 m for 0.6 m), probably because it only shifts the payload between stations. In round 1, W1's 0.1 was too small to see. |
| `slung_load` (documented, control) | **The C172 doesn't hang it.** S0 was accepted and `slung_load_max_xyz` became the chock's size [0.254, 0.152, 0.102]. But no chock appeared, `m_jettison` stayed 0 and `acf_jett_is_slung` 0. No default aircraft has `_jett_is_slung` set in its `.acf`, so slung loads are probably for helicopters only. |
| `slung_weight_in_kilograms` | S4 (after S0, without `slung_load`): `slung_load_max_xyz` went back to 0. A `weight` update without `slung_load` seems to remove the load, so S4 couldn't change its weight. Still unknown; round 3 tries a helicopter. |

The crash before this run didn't come back with AI aircraft off, which supports the AI aircraft explanation (one run only).

### Round 3 checklist

1. **Intended behaviour:** on a helicopter the documented slung load hangs below, and the state line shows its weight. Then the same tests as before tell whether `slung_weight_in_kilograms` and `slung_load_obj_path` do anything. The state line now also shows `jett_len` (the cable length) and `sling_hook_force` (the pull on the hook, about 9.8 N per kg once the load is off the ground).
2. **Setup:** as before, AI aircraft at 0. The aircraft must be set up for a slung load: the default S-76 isn't, so the human added one to it in Plane Maker before this run. A slung load on an aircraft without one is accepted but never hangs (round 2's S0). Reinstall the example first (`cargo xtask install ex15_planes --global`).
3. **Steps:**

| Done | Step | Action | Expected result |
|---|---|---|---|
| [x] | 1 | **S: S5** (loads the S-76 on KSEA 16L), wait for it to load | An S-76 on the runway. |
| [x] | 2 | **S: S0**, then look under the helicopter from outside | A chock below, on a cable. Note `m_jettison` and `acf_jett_is_slung`. |
| [x] | 3 | Lift into a hover until the chock is off the ground, **Log state again** | `sling_hook_force` about 2,000 N (200 kg). Skip the hover if it's too hard; say so. |
| [x] | 4 | **S: S4**, then look | Is the chock still there? If so, does `sling_hook_force` (or `m_jettison`) drop to about 50 kg's worth? |
| [x] | 5 | Land, **S: S1**, then look | Does a chock appear from the flat keys in `weight`? |
| [x] | 6 | **S: S3**, then look | The same, from the flat keys at the top level. |

4. **If it fails, capture:** `Log.txt`, and a screenshot from outside showing what's under the helicopter.

**Run 3 (2026-12-16), S-76 with a slung load point added in Plane Maker (`_jett_is_slung 1`; `_m_jett` still 0):**

- S5 loaded it; `acf_jett_is_slung` 1.
- S0 (twice): accepted, `slung_load_max_xyz` the chock's size, but `m_jettison`, `jett_len` and `sling_hook_force` all 0.
- S4 (twice): the size went back to 0, as on the C172. S3: no change. S1 and the hover weren't run.
- **No chock has ever been seen under any aircraft, in any run.** Plan 28's in-sim step 7 only checked `slung_load_max_xyz` ("the chock itself wasn't looked for"). So the documented `slung_load`, which `SlungLoad` wraps, has never been seen working. Until it is, the undocumented slung keys can't be judged.

**Next: a control from X-Plane's own screen.** Set up a slung load on the S-76 in the Flight Configuration screen, check whether it appears, and **Log state again**. Which datarefs change, and to what, shows what a working load looks like. Then compare that with S0.

### Round 4 checklist

**Why run 3 showed nothing:** the S-76's file had a slung load point (`_jett_is_slung 1`), but its jettisonable load, attach point and cable length were all 0. Before this round, the human set them in Plane Maker (**Weight & Balance → Weight/Bal**): jettisonable load 200 lb, attach point long 15.00 ft, lat 0.00 ft, vert −2.50 ft, and a cable length of 20.00 ft. A `diff` against Plane Maker's backup (`S-76C.acf~`) shows the keys (`_m_jett`, `_jett_xyz`, `_slung_len`), recorded in [plan 37](../37-acf-format.md) on `dev`.

1. **Intended behaviour:**
   - The documented `slung_load` (S0) hangs a chock on a 20 ft (6.1 m) cable under the S-76.
   - The state line shows its weight (`m_jettison`), the cable length (`jett_len`) and, in a hover, the pull on the hook (`sling_hook_force`, about 9.8 N per kg).
   - The aircraft's maximum is 200 **lb** (90.7 kg) and S0 asks for 200 **kg**. If `m_jettison` shows about 90.7, X-Plane caps the JSON's weight at the aircraft's maximum.
   - Then S4, S1 and S3 show whether the undocumented slung keys do anything.
2. **Setup:**
   - AI aircraft at 0.
   - The S-76 saved with the Plane Maker settings above; leave them as they are for this round.
   - The installed ex15 still has the probe menu, so there's nothing to reinstall.
3. **Steps:**

| Done | Step | Action | Expected result |
|---|---|---|---|
| [x] | 1 | **S: S5**, wait for the S-76 to load, **Log state again** | `jett_len` about 6.1 (20 ft). Note `m_jettison`: 0, or the aircraft's 200 lb already loaded? |
| [x] | 2 | **S: S0**, look from outside, **Log state again** | A chock on a cable under the helicopter, or on the ground below it. `m_jettison` 200, or about 90.7 if capped. |
| [x] | 3 | Hover until the chock is off the ground, **Log state again** | `sling_hook_force` about 1,960 N (200 kg), or about 890 N if capped. Skip if awkward; say so. |
| [x] | 4 | **S: S4**, look, **Log state again** | Is the chock still there? Does `m_jettison` or the hook force change to 50 kg's worth (about 490 N)? |
| [x] | 5 | Land, **S: S1**, look, **Log state again** | Does a chock appear from the flat keys in `weight` (`slung_load_obj_path`, `slung_weight_in_kilograms`)? |
| [x] | 6 | **S: S3**, look, **Log state again** | The same, from the flat keys at the top level. |
| [x] | 7 | Only if S0 showed nothing: open **Flight Configuration**, set a slung load in X-Plane's own weight screen, look, **Log state again** | The control: what a load set X-Plane's own way looks like in the state line. |

4. **If it fails, capture:** `Log.txt`, a screenshot from outside showing what's under the helicopter (or isn't), and which step first looked wrong.

**Run 4 (2026-12-17): the slung load works.** All seven steps run; step 7 too, though S0 had worked.

| Step | State line | Seen |
|---|---|---|
| S5 | `jett_len` 6.096 (20 ft, from Plane Maker), `m_jettison` 0 | |
| S0 | `m_jettison` **90.7185** (exactly 200 lb, the aircraft's maximum, not the 200 kg asked for); `slung_load_max_xyz` the chock's size | **The chock, hanging on its cable.** |
| S4 | `m_jettison` **50.0**; size a 0.294 m cube | A red and white checkered cube replaced the chock. |
| S1 | `m_jettison` 90.7185 (200 kg, capped); size a 0.358 m cube | The cube, not the chock. |
| S3 (twice) | no change | The cube. |
| 7 (X-Plane's own screen, a cargo box) | size [0.77, 1.622, 0.78] | The cargo box. |

`sling_hook_force` varied from 745 to 2,178 N with the weight unchanged (the load swinging, or resting on the ground), so it can't measure the weight.

| Key | Result |
|---|---|
| `slung_load` (documented) | **Works,** on an aircraft set up for it in Plane Maker: jettisonable load SLUNG (`_jett_is_slung`), a non-zero maximum (`_m_jett`), and an attach point and cable length (`_jett_xyz`, `_slung_len`). The weight is **capped at the aircraft's maximum,** with no error. On an aircraft without a slung load point (the C172) it's accepted and nothing hangs. |
| `slung_weight_in_kilograms` (in `weight`) | **Works:** it sets the load's weight on its own (S4: 50 kg), capped like the documented one. It replaces the object with X-Plane's own red and white checkered cube, sized from the weight at a constant density: 0.294 m at 50 kg and 0.358 m at 90.7 kg, a ratio equal to the cube root of the weight ratio. |
| `slung_load_obj_path` (in `weight`) | **No visible effect:** S1 kept the cube, sized from the weight, with the same path that works in S0. |
| Both, at the top level (S3) | **No visible effect.** It's inconclusive for the weight, because S1 had already set the same capped value. |

**This explains rounds 2 and 3:** on the C172 and the unprepared S-76 the aircraft's maximum was 0. The weight was capped to 0, so the S4 cube had size 0, which looked as if the load had been "removed".

**Follow-up for `SlungLoad`** (on `dev`, to decide in chunk 2): its docs should say the aircraft needs a slung load set up in Plane Maker, and that X-Plane caps the weight at the aircraft's maximum without an error. Plan 28's in-sim step only checked the size; this run is the first to see a load hang.

**Then:** the results go into discrepancy 21, row by row.

## Part 2: types (decided 2026-12-17)

**Status:** done 2026-12-17. Chunks 2a, 2b and 2c built, and the in-sim checklist run (results below). `FlightError` is `#[non_exhaustive]` too (decided 2026-12-17), so later variants aren't breaking.

### Decisions

| Key | Decision |
|---|---|
| `livery_index` | **Typed, as a breaking change:** `livery` becomes an enum (name or index). A helper lists an aircraft's liveries in X-Plane's order, and the index is checked against the livery folders **when the flight is sent**, in case a folder was deleted after the plugin listed them. |
| `time_source` | **Typed:** a new `FlightWeather` variant (not breaking; the enum is `#[non_exhaustive]`). |
| `legacy_payload_weight_in_kilograms`, `legacy_cg_offset_in_meters` | **Typed:** optional fields on `FlightWeight` (not breaking). |
| `start_with_running_engines` | **Typed:** a field on `Flight` (init only). |
| `slung_weight_in_kilograms` | **Typed:** an optional field on `FlightWeight`. |
| `slung_load_obj_path` | Not typed: no visible effect. |
| Release | **0.2.0 after part 2**, with compressed audio, the new keys and the livery enum. `AircraftSpec` becomes `#[non_exhaustive]` in the same break. |
| The AI aircraft crash | A TODO item: reproduce it with a plain `runway_start`, and report it to Laminar if it repeats. |

### Proposed API (names to confirm)

**Liveries** (breaking):

```rust
#[non_exhaustive]
pub struct AircraftSpec {
    pub path: String,
    pub livery: Option<Livery>,          // was Option<String>
}
impl AircraftSpec {
    pub fn with_livery(self, name: impl Into<String>) -> Self;   // unchanged: Livery::Name
    pub fn with_livery_index(self, index: u32) -> Self;          // new: Livery::Index
}

pub enum Livery {
    /// A folder name in the aircraft's `liveries` folder.
    Name(String),
    /// 0 is the default livery; 1 onwards the folders in X-Plane's order (see `liveries`).
    Index(u32),
}

/// The aircraft's livery folder names, in X-Plane's order: entry 0 is index 1.
pub fn liveries(aircraft_path: &str) -> Result<Vec<String>, LiveryError>;
```

- **The check when the flight is sent:** `init_flight` reads the livery folders again for each `Livery::Index`, for the user's aircraft and any AI aircraft. An index past the end is refused with a new `FlightError::LiveryIndex { index, count }`; X-Plane would quietly use the default livery instead. A folder that can't be read gives `FlightError::Liveries(String)`.
- `Flight::to_json` stays pure: it doesn't touch the disk. So the check sits in `init_flight`, and `init_flight_json` (raw JSON) passes the index through unchecked.
- **The order:** the probe saw alphabetical order (`full_white` 1, `old_style` 2, `waves` 4). Upper case, digits, and folders without textures are still to check in-sim (step 1 below). The sorting rule is a pure function, unit-tested with made-up names.

**Weather** (not breaking):

```rust
pub enum FlightWeather {
    Real,
    /// Real weather, for the sim's clock or the real world's time.
    RealAt(RealWeatherClock),            // new
    Scenario(WeatherScenario),
}
pub enum RealWeatherClock { SimClock, RealWorld }
```

`RealAt` sends `{"use_real_weather": true, "time_source": "sim_clock" | "real_world"}`, the object form the probe confirmed. `Real` keeps sending the string.

**Weight** (not breaking; `FlightWeight` is `#[non_exhaustive]`):

```rust
pub payload_total_kg: Option<f64>,       // legacy_payload_weight_in_kilograms
pub payload_cg_offset_m: Option<f64>,    // legacy_cg_offset_in_meters; positive moves the CG aft
pub slung_weight_kg: Option<f64>,        // slung_weight_in_kilograms
```

- **`payload_total_kg`:** X-Plane spreads it over the stations, and it overrides `payload_kg`. When it's set and `payload_kg` is empty, no payload array is sent.
- **`payload_cg_offset_m`:** sent only with `payload_total_kg`. On its own it's refused (`FlightError`), because the probe only tried it with a total.
- **`slung_weight_kg`:** X-Plane draws its own red and white checkered cube, sized from the weight. If it's set together with `slung_load`, it's refused: which one wins hasn't been tested.
- **Docs:** for both slung fields, the aircraft needs a slung load set up in Plane Maker, and X-Plane caps the weight at the aircraft's maximum without an error.
- **Checks:** finite, and not negative for the weights.

**Engines** (not breaking; `Flight` is `#[non_exhaustive]`):

```rust
pub start_with_running_engines: Option<bool>,   // top level of an init only; not on FlightUpdate
```

Its docs say how it differs from `engines_running` (`engine_status`), once step 4 below has compared them.

### Chunks

| Chunk | What | Tests |
|---|---|---|
| 2a (**done**) | `Livery`, `liveries`, the check in `init_flight` and `update_flight` (AI and incursion aircraft too), the two new `FlightError` variants, `AircraftSpec` `#[non_exhaustive]` | Unit: livery sorting and index bounds with made-up names; the JSON for `Name` and `Index`. |
| 2b (**done**) | `RealAt`, the three weight fields, `start_with_running_engines`; the refusals are two new `FlightError` variants, `NeedsField` and `ConflictingFields`. `SlungLoad`'s docs (moved up from 2c) | Unit: each key's JSON, the refusals (CG without a total, both slung forms, negative or non-finite numbers). |
| 2c (**done**) | Docs: `SlungLoad` (aircraft setup, the weight cap), discrepancy 21 row by row, `PROGRESS.md`, CHANGELOG (Unreleased, with the breaking change). ex15: replace the probe menu with items for the typed keys. The TODO item for the AI aircraft crash. The in-sim checklist below. | The full check suite. |

### In-sim checklist (part 2, run after chunk 2c)

**Intended behaviour:**

- `liveries` lists an aircraft's livery folders in the order X-Plane numbers them, and each index starts the livery listed for it.
- An index past the last folder is refused before X-Plane sees it (`FlightError::LiveryIndex`), even when a folder was deleted after the listing. The current flight carries on.
- `RealAt` sets real weather's clock; the payload total and CG offset and the slung weight behave as the probe saw; sending a slung weight and a slung load object together is refused (`ConflictingFields`).
- Unknown: whether the listed order holds for capitals, digits and an empty folder (`liveries` sorts by byte, so `10_test`, `Alpha`, `beta`); whether an AI aircraft takes a livery index; how `start_with_running_engines` differs from `engines_running`.

**Setup:**

- Install the example: `cargo xtask install ex15_planes --global`.
- **AI aircraft set to 0** in the Flight Configuration screen (the crash in run 2), except in step L6.
- For the livery steps: copy the `Cessna 172 SP` folder to `Aircraft/Scratch/C172 livery test/` and add four folders to its `liveries` folder: `Alpha` and `beta` (copies of an existing livery), `10_test` (a copy too), and `empty` (nothing in it). Fly the copy.
- For the slung load steps: the S-76 with the slung load set up in Plane Maker (round 4).
- Everything is under **Plugins → Planes Example → Undocumented flight keys**. Each item logs `planes: state: …` to `Log.txt`; **Log the datarefs again** logs it later.

| Done | Step | Action | Expected result |
|---|---|---|---|
| [x] | L1 | **Liveries → List this aircraft's liveries** | The log lists `1: 10_test`, `2: Alpha`, … with every folder, including `empty`. |
| [x] | L2 | **New flight: the next livery index**, repeatedly, until it comes back to 0. After each, **Log the datarefs again** | Each flight shows the livery listed for its index (`livery_path` in the state line). Note any index where X-Plane loads a different livery, and what it does with `empty`. |
| [x] | L3 | Delete the `beta` folder in Finder, then **New flight: the last listed livery index** | Refused: `planes: failed: livery 4 doesn't exist; the aircraft has liveries 0 to 3` (or the numbers for this copy; `LiveryIndex`). No new flight; the current one carries on. |
| [x] | L4 | **List this aircraft's liveries** again, then **New flight: the last listed livery index** | The list no longer has `beta`; the flight starts with the last folder's livery. |
| [x] | L5 | Put `beta` back (so the copy matches L1 again) | — |
| [x] | L6 | Set AI aircraft to 1, then **AI aircraft: add this aircraft, livery index 1**, and look at the AI aircraft | Accepted. Note whether the AI aircraft wears livery 1 (`10_test`) or the default. Set AI aircraft back to 0. |
| [x] | T1 | **Real weather and engines → Real weather: real world** | Accepted; `rwx_time_source 0`. |
| [x] | T2 | **Real weather: sim clock** | Accepted; `rwx_time_source 1`. |
| [x] | E1 | **Runway: start_with_running_engines on**; after a few seconds, **Log the datarefs again** | Engines running (`ENGN_running [1, …]`). |
| [x] | E2 | **Runway: start_with_running_engines off**, then log again | Engines off. |
| [x] | E3 | **Runway: engines_running on**, then log again | Engines running. Note any difference from E1 (e.g. avionics, fuel pump, mixture). |
| [x] | E4 | **Runway: engines_running off**, then log again | Engines off. Note any difference from E2. |
| [x] | E5 | **Ground: start_with_running_engines on**, then log again | Engines running. |
| [x] | E6 | **Ground: start_with_running_engines off**, then log again | Engines off. |
| [x] | E7 | **Ground: engines_running on**, then log again | Engines running? Note any difference from E5. |
| [x] | E8 | **Ground: engines_running off**, then log again | Engines off. Note any difference from E6. |
| [x] | W1 | **Weight → Payload: 150 kg total** | Accepted; the JSON has no `payload_weight_in_kilograms`; the stations add up to about 150 kg. Note `cgz_ref_to_default`. |
| [ ] | W2 | **Payload: 150 kg total, CG 0.3 m forward** | `cgz_ref_to_default` lower than W1 (the probe saw 0.111). |
| [x] | W3 | **Payload: 150 kg total, CG 0.3 m aft** | Higher than W1 (the probe saw 0.185). |
| [x] | S1 | Fly the prepared S-76. **Slung load: 50 kg, weight only**, then look under it from outside | Accepted; a red and white checkered cube hangs on the cable; `m_jettison` 50. |
| [x] | S2 | **Slung load: weight and object (refused)** | Refused before X-Plane sees it: `planes: invalid update: weight.slung_weight_kg can't be used with weight.slung_load` (`ConflictingFields`). The cube from S1 stays. |

**If it fails, capture:** `Log.txt` (the `planes:` lines, and X-Plane's own lines just after a refused flight), a screenshot of the aircraft or the cube, and for L2 a listing of the `liveries` folder (`ls -la`).

### Part 2 run results (2026-12-17)

From `Log.txt` (X-Plane 12.4.4-r2, a C172 G1000 copy with livery folders `10_test`, `alpha`, `beta` and `empty`; then the prepared S-76). No crash. The human's observations are included.

| Step | Result |
|---|---|
| L1 | **Passed.** `1: 10_test`, `2: alpha`, `3: beta`, `4: empty`. The folder was `alpha`, not `Alpha`, so capitals weren't tested. |
| L2 | **Partly run:** only index 0 was started (the default livery, `livery_path ""`). The flight X-Plane started with had index 2, `alpha`, matching the listing. |
| L3 | **Passed.** After deleting `beta`, index 4 was refused: `livery 4 doesn't exist; the aircraft has liveries 0 to 3`. No new flight. |
| L4 | **Passed.** The new listing had 3 folders; index 3 loaded `liveries/empty/`. **X-Plane counts an empty folder**, as `liveries` does. |
| L6 | **Accepted;** AI aircraft 1 loaded the C172 copy. Which livery it wore wasn't seen, so whether AI aircraft take a livery index is **still unknown**. |
| T1, T2 | **Passed.** `rwx_time_source` 0 for `real_world`, 1 for `sim_clock`. |
| E1–E4 | Runway: `start_with_running_engines` and `engines_running` gave the same `ENGN_running` (`[1, 0]` on, `[0, 0]` off), in the first state line and after **Log the datarefs again**. The human saw no difference either. |
| E5 | **Not in the log** (the ground runs were E6, E7, E8); not rerun (decided 2026-12-17). |
| E6–E8 | Ground: the same as the runway; both keys agree. |
| W1 | **Passed.** No payload array in the JSON; `m_fixed` 150; stations [37.9, 34.0, 27.8, 31.7]; CG 0.111. |
| W2 | **Not as expected:** −0.3 m gave exactly W1's stations and CG. So in round 2, W4's 0.111 was simply the no-offset value. Maybe the payload is already as far forward as the stations allow. Docs corrected (`payload_cg_offset_m`, discrepancy 21). |
| W3 | **Passed.** +0.3 m: stations [16.7, 34.0, 27.8, 11.1], CG 0.185. |
| S1 | **Passed.** `m_jettison` 50, `slung_load_max_xyz` 0.294 m. **The human saw** that the flight had started with the previous run's baggage container still slung, and after S1 the container stayed and the cube appeared as well: **slung loads persist** across new flights and later slung loads. Now in `SlungLoad`'s docs and discrepancy 21. |
| S2 | **Passed.** Refused before X-Plane saw it (`ConflictingFields`); the cube's datarefs didn't change. |

Also from the log: X-Plane warns that `sim/flightmodel/misc/cgz_ref_to_default` "has been replaced". `ex15` now logs `sim/flightmodel2/misc/cg_offset_z` (which includes the fuel, so its numbers differ from the ones above).

### Then

Archive this plan (the probe is already gone, replaced in chunk 2c), and merge `research/flight-json-keys` into `dev` (done 2026-12-17). Release 0.2.0 by `RELEASING.md`.

Not rerun (decided 2026-12-17): E5, L2's full cycle through every index, a capitalised livery folder, an AI aircraft's livery, and taking a slung load off.

## Notes for the book

- **Undocumented flight keys, now typed** (in 0.2.0): `Livery::Index` with `liveries()` (the folders in alphabetical order; index 0 is the default; an empty folder counts), `FlightWeather::RealAt`, `FlightWeight::payload_total_kg` / `payload_cg_offset_m` / `slung_weight_kg`, `Flight::start_with_running_engines`. Raw JSON (`init_flight_json`) still reaches anything else.
- **A livery index is checked when the flight is sent**, against the folders on disk then, because X-Plane silently gives the default livery for an index past the end. Deleting a folder between `liveries()` and `init_flight` is caught.
- **Slung loads:** the aircraft must have one set up in Plane Maker, or nothing hangs; X-Plane caps the weight at that aircraft's maximum without an error; and **a slung load persists**: a new flight started with the previous load still hanging, and a later slung weight added X-Plane's checkered cube while the old load stayed. Tell readers not to expect a new flight to clear it.
- **The CG offset** only shifts the payload between stations, so it moves the CG much less than asked, and a forward offset may do nothing.
- `start_with_running_engines` and `engines_running` gave the same engine state in every case tried.
- Breaking in 0.2.0: `AircraftSpec::livery` is a `Livery`; `AircraftSpec` and `FlightError` are `#[non_exhaustive]`.

## Not in this plan

- Keys that are on the page (plan 28 covered them).
- The incursion retry (its own TODO item).


## Human Notes

- for the last run, I will note that the flight started with the previous baggage container still slung. When I ran S1, the baggage container stayed there and the red and white cube showed up. It looks like the slung objects are persistant. That would be a good thing to note for the docs and especially the book. Note that to pass to the book agents.
- 