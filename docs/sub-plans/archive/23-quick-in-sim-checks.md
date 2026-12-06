# Quick in-sim checks: AI aircraft slots and map lifetime

From the task list in [TODO.md](../../TODO.md): the open item under "Do `xplmwrap_planes` API" (which slot `PlanesAccess::acquire`'s first model goes to, and the planes calls not yet run by hand), and "Find out when X-Plane destroys its maps".

**Status: done.** Approved 2026-12-05; chunk 1 built; in-sim runs 2026-12-05 (two); chunk 2 (the write-up) done.

Both are questions only X-Plane can answer. Each gets a small change to its example so the answer shows up in `Log.txt`, an in-sim checklist, and then a doc fix based on what's seen. No library API changes unless the answers call for one.

## 1. Which slot `acquire`'s models go to (`ex15_planes`)

**Known:** `XPLMAcquirePlanes` takes "an array of pointers to strings specifying the planes you want loaded. For any plane index you do not want loaded, pass a 0-length string." It doesn't say whether the first string is plane index 0 (the user's aircraft) or 1 (the first AI aircraft). In plan 14's run, the user's aircraft given first didn't appear in slot 1 ([SDK discrepancy 15](../../sdk-discrepancies.md#15-xplmacquireplanes-ignores-its-model-list)).

**Change:** **Take AI aircraft** becomes two items:

- **Take AI aircraft: this aircraft as entry 0** (`[Some(path)]`, as now);
- **Take AI aircraft: this aircraft as entry 1** (`[None, Some(path)]`).

Each logs every slot's model straight away, as now. **Log aircraft** logs them again later, in case loading takes a moment.

**Expected answer:** if entry 0 is the user's slot (skipped), only the second item puts this aircraft in slot 1.

**Then:** fix `acquire`'s docs (and `ex15`'s) to say which index the first entry is, and update discrepancy 15 (confirmed, or not a discrepancy).

The checklist also runs the planes items never run by hand: **AI aircraft 1: load this aircraft** (`set_aircraft_model`), **AI aircraft 1: disable AI** (`disable_ai`), **Active aircraft: 2** (`set_active_aircraft_count`) and **Reload this aircraft** (`set_users_aircraft`).

## 2. When X-Plane destroys its maps (`ex18_map_trail`)

**Known:** the map window's map exists while its window is closed; the IOS map didn't exist while the IOS was closed ([discrepancy 8](../../sdk-discrepancies.md#8-a-map-exists-while-its-window-is-closed)). When either is destroyed is unknown.

**Change:** `ex18` logs map lifetime events, with the prefix `map_trail: map`:

- each map X-Plane creates (`on_map_created`);
- once a second (a light flight loop), each map's state, **only when it changes**: whether it exists (`map_exists`) and whether the trail layer is in it (`KeptMapLayer::is_shown`; false once X-Plane deletes the layer with its map).

`ex18`'s module docs say what it logs and why.

**Then:** the user opens and closes the map window and the IOS, and starts a new flight, changes aircraft and reloads scenery. Each answer goes into the map module docs (`map_exists`, `keep_in`), `ex18`'s docs and discrepancy 8.

## In-sim checklist

1. **Intended behaviour:** the log shows which slot each `acquire` entry fills, the four other planes calls work, and when each map is created and destroyed.
2. **Setup:**
   - Install both examples:
     ```sh
     python3 scripts/install_plugin.py ex15_planes
     python3 scripts/install_plugin.py ex18_map_trail
     ```
   - In X-Plane's flight configuration, set **at least 2 AI aircraft** of a type other than the one you fly, so a model change is visible.
   - Start a flight.
3. **Steps** (`Log.txt` lines start `planes:` or `map_trail: map`):
   1. **Planes Example → Log aircraft.** Note each slot's model.
   2. **Take AI aircraft: this aircraft as entry 0**, wait a few seconds, **Log aircraft**. Note which slots changed. Then **Release AI aircraft**.
   3. **Take AI aircraft: this aircraft as entry 1**, wait, **Log aircraft**. Note which slots changed. Keep access for the next steps.
   4. **AI aircraft 1: load this aircraft.** Expected: slot 1 shows this aircraft.
   5. **AI aircraft 1: disable AI.** Expected: no error. Note whether AI aircraft 1 stops flying (if it can be seen).
   6. **Active aircraft: 2.** Expected: the log shows 2 active.
   7. **Release AI aircraft**, then **Reload this aircraft.** Expected: the aircraft reloads, with no error.
   8. Map: after the flight loads, note the `map_trail: map` lines. Open and close the **map window**, then the **IOS** (instructor station). Then start a **new flight**, **change aircraft** and **reload scenery** (Developer menu), noting the lines after each.
4. **If a step fails, capture:** `Log.txt` (search `planes:`, `map_trail:` and `[xplm-oxide]`), and a screenshot of the flight configuration's AI aircraft.

## As built (chunk 1)

- **`ex15`:** `Action::TakeAiAircraft { entry }`, with two menu items, **… as entry 0** (`[Some(path)]`) and **… as entry 1** (`[None, Some(path)]`). The model list is `entry` empty entries, then this aircraft. After taking access it logs `took the AI aircraft, with <file> as entry <n>` and every slot's model. The module docs describe both items.
- **`ex18`:** `on_map_created` logs `map_trail: map <Map>: created by X-Plane`. A second flight loop, once a second (`WATCH_INTERVAL_S`), logs `map_trail: map <Map>: exists <bool>, trail layer shown <bool>` for each map whose state changed since the last line (both maps on the first check). The module docs say what it logs and why.

## In-sim runs (2026-12-05)

**Run 1** (froze): both **Take AI aircraft** items loaded nothing; **load this aircraft** loaded the SR22 into slot 1 at once (in the air), with 2 messages dropped as re-entrant; **disable AI** returned, then X-Plane froze for minutes (force-quit; no macOS hang report).

**Run 2** (no freeze):

- **Take, entry 1:** loaded nothing again. **Disable AI** on slot 1 (the King Air, on the ramp): fine. **Take** while holding access: refused (`AlreadyHeld`), as designed.
- **Load this aircraft:** loaded at once, on the ground this time; 2 messages dropped. **Disable AI:** fine.
- **Active aircraft: 2:** `2 active`; slot 2 now reports no model. **Release:** X-Plane re-placed AI aircraft 1 and 2 in the air. **Reload this aircraft:** fine; 8 messages dropped.
- **Map:** both maps `exists false` after the flight loaded. The map window's map was created when the window was first opened (`created by X-Plane` with X-Plane's `Opened window Map Window`), the layer shown at once; no change after closing and reopening it, a new flight in the SF50, or a scenery reload. The IOS wasn't opened (not tested; not needed for this plan).

**Findings and decisions:**

1. `acquire`'s model list is ignored (with AI aircraft already loaded): [SDK discrepancy 15](../../sdk-discrepancies.md#15-xplmacquireplanes-ignores-its-model-list), confirmed. `acquire`'s docs now point to `set_aircraft_model`; `ex15`'s docs say so.
2. The freeze after `disable_ai`: **recorded as suspected** (decided), [discrepancy 18](../../sdk-discrepancies.md#18-x-plane-froze-after-xplmdisableaiforplane); `disable_ai`'s docs warn; a TODO to reproduce it with a `sample`.
3. X-Plane's messages sent during the plugin's own callbacks are dropped: documented in the planes module docs, `set_users_aircraft`, `set_aircraft_model` and `Plugin::plugin_receive_message`; **the fix is the next plan** (decided).
4. `set_active_aircraft_count`: slots past the count report no model; documented.
5. Map lifetime: the map docs (`xplmwrap_map`, `map_exists`), `ex18` and [discrepancy 8](../../sdk-discrepancies.md#8-a-map-exists-while-its-window-is-closed) updated.

## Chunks

1. The `ex15` and `ex18` changes and this checklist.
2. After the run: the doc fixes and the discrepancy updates, from what's seen.
