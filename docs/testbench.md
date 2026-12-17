# The in-sim test bench

`cargo test` can only check pure-Rust logic. Anything that calls XPLM needs a running X-Plane, so `examples/ex0_testbench` is a plugin that runs runtime tests against the real wrappers inside the sim. How it was built: [01-testbench.md](sub-plans/archive/01-testbench.md).

## Running it

```sh
cargo xtask install ex0_testbench --global
```

Install it globally (`Resources/plugins/`): it should load for every aircraft, and some tests talk to `ex14_shared_data`, also installed globally. Without `--global`, `cargo xtask install` asks where ([xtask/README.md](../xtask/README.md)).

Start X-Plane and **load a flight first**: most tests need an aircraft, scenery and nav data. The FMS tests need an aircraft with a GPS or FMS. Runs are always started by hand; nothing runs automatically.

- **Menu:** Plugins → XPLM Oxide Test Bench → **Run all tests**. The same menu shows or hides the results window, the draw calls demo and the ImGui window. **Reload plugins** (in the menu and the ImGui window's toolbar) reloads every plugin, since X-Plane 12 has no Developer menu item for it; use it for the "reload plugins" steps of in-sim checklists. Remove Java-based plugins (e.g. XJet) first: X-Plane hangs when they start again after a reload.
- **GUI** (ImGui window): **Run all**, **Run failed** and **Run selected**, a filter box (matches `group::name`), the details pane for a failed test's message, and **Open results folder**.

Results go to:
- `Log.txt`: `[testbench] PASS/FAIL/PANIC group::name (ms)` lines and a summary line;
- `Output/xplm-oxide-testbench/results.json` (whole run, for scripts) and `results.tap` (TAP 14).

Two tests deliberately panic inside a callback, so `Log.txt` shows two expected "panic in ..." lines.

## Adding a test

Put it in the module for its wrapper area, `examples/ex0_testbench/tests/<area>.rs`, and list it in that module's `cases!` macro. A new module also needs `mod <area>;` and an entry in `registry()` in `tests/mod.rs`.

**Sync test:** a `fn() -> TestResult` that finishes in one call.

```rust
cases!("menus": append_item_returns_sequential_indices)

fn append_item_returns_sequential_indices() -> TestResult {
    let mut menu = scratch_menu()?;
    let first = check_ok!(menu.append_item("first"));
    check_eq!(first.as_raw(), 0);
    Ok(())
}
```

**Async test:** for anything that needs frames to pass. Write `fn() -> Result<Box<dyn AsyncTest>, String>` that sets up and returns a state struct, and list it as `name async(secs)` (the timeout). The runner calls `AsyncTest::poll` once per tick until it returns `Ready`. Implement `progress` to say what a timed-out test was waiting for. Put cleanup in `Drop`.

Use `check!`, `check_eq!` and `check_ok!`, which return `Err` instead of panicking.

## Design rules

1. **Runs start manually.** Never add automatic runs.
2. **Never reach the runner through `TestBench::with_state`.** The plugin is borrowed while it's in use, and tests trigger X-Plane callbacks synchronously, so a callback that needs the plugin would get `StateError::Busy`. The runner lives in a `thread_local!`; handlers only queue work.
3. **Tests can't unwind into X-Plane.** Each test runs under `catch_unwind`, and a panic is reported as PANIC.
4. **One test action per flight-loop tick**, so a slow test never stalls a frame and a crash is easy to pin down.
5. **Tests that change the sim put it back**, in `Drop`, so it's restored on timeout or panic too.
6. **Only use read-only datarefs to test write rejection.** Check `DataRefs.txt`.
7. **Lints apply.** No `unwrap`/`expect`/`panic!` in tests.
8. When a test fails, check the test's assumption as carefully as the wrapper.

## What's tested

Tests are named `group::name` (the group is the module). Runtime tests by wrapper area, with the XPLM symbols they exercise:

| Group | Wrapper | Symbols exercised |
| --- | --- | --- |
| `menus` | `xplmwrap_menus` | `XPLMFindPluginsMenu`, `XPLMFindAircraftMenu`, `XPLMCreateMenu`, `XPLMAppendMenuItem`, `XPLMAppendMenuItemWithCommand`, `XPLMAppendMenuSeparator`, `XPLMClearAllMenuItems`, `XPLMSetMenuItemName`, `XPLMCheckMenuItem`, `XPLMCheckMenuItemState`, `XPLMEnableMenuItem`, `XPLMRemoveMenuItem` (including after a separator, and a command item: separators and command items take an index too) |
| `processing` | `xplmwrap_processing` | `XPLMCreateFlightLoop`, `XPLMScheduleFlightLoop` (seconds, loops, every frame, deactivate, reschedule), `XPLMDestroyFlightLoop` (including from inside the loop's own callback: the closure is leaked, and one `FlightLoop dropped inside its own callback` line is expected in `Log.txt`); both flight loop phases |
| `navigation` | `xplmwrap_navigation` | navaid lookup (`XPLMGetFirstNavAid`, `XPLMGetNextNavAid`, `XPLMFindFirstNavAidOfType`, `XPLMFindLastNavAidOfType`, `XPLMFindNavAid`, `XPLMGetNavAidInfo`); legacy FMS entry functions (`XPLMCountFMSEntries`, `XPLMGet/SetDisplayedFMSEntry`, `XPLMGet/SetDestinationFMSEntry`, `XPLMGet/SetFMSEntryInfo`, `XPLMSetFMSEntryLatLon`, `XPLMClearFMSEntry`); flight plan entry functions (count, displayed, destination, direct-to, info, set info, lat/lon with and without ID, clear); `XPLMLoadFMSFlightPlan`, `XPLMSaveFMSFlightPlan`; `XPLMGetGPSDestination(Type)` (consistency only) |
| `plugin` (state) | `plugin` (`PluginState`, `#[xplm_plugin]`) | Plugin state from callbacks: a `register_plugin_handler` command handler and a `create_plugin_fn` flight loop change the plugin struct; a callback run while the plugin is borrowed gets `StateError::Busy` instead of deadlocking; another thread sees `NotLoaded`. `XPLMSendMessageToPlugin` to this plugin lends its parameter, and the receiver has run when the send returns (`message_lends_data_to_the_receiver`; `data_access::message_to_ex14_is_handled_before_send_returns` checks the same with another plugin). `plugin_path` (path only) agrees with `get_plugin_info` and is the `.xpl` (`plugin_path_is_this_plugins_file`). Passed in-sim 2026-11-26. Plan 24: a plugin's message that arrives while this plugin is in use is dropped, not delivered later (`message_from_a_plugin_while_busy_is_dropped`; one "dropped" line in `Log.txt`); `XPLM_MSG_DATAREFS_ADDED`'s parameter is logged as the count or a pointer to it (`datarefs_added_message_carries_the_count`, with `XPLM_WANTS_DATAREF_NOTIFICATIONS` on for the test). |
| `scenery` (objects) | `xplmwrap_scenery` | `XPLMLoadObject` (stock file, missing file, NUL in path), `XPLMUnloadObject` (on drop), `XPLMLookupObjects` (stock library path near the aircraft; unknown path), `XPLMLoadObjectAsync` (delivers the object; a missing file delivers an error). Passed in-sim 2026-11-24. |
| `instance` | `xplmwrap_instance` | `XPLMCreateInstance` (no datarefs; a sim dataref; a custom dataref registered before loading), `XPLMInstanceSetPosition` / `…Double` (including the value-count check), `XPLMInstanceSetAutoShift`, `XPLMCreateInstanceEx` (two objects; camera space), `XPLMInstanceSetCoordinateSpace` (world → aircraft exterior → world), `XPLMDestroyInstance` (on drop). Uses the stock `ramp_pylon.obj`. Whether instances are *drawn* correctly is checked by eye with `ex13_instances`. Passed in-sim 2026-11-24. |
| `camera` | `xplmwrap_camera` | `XPLMIsCameraBeingControlled` at rest; `XPLMControlCamera` (callback runs, handle in control) and `XPLMDontControlCamera` on drop (camera free, callback stops); a second handle replacing the first (dropping the replaced one leaves the camera alone); a panicking callback is caught and gives the camera up. The callbacks hold the camera where it was, so the view doesn't move. Passed in-sim 2026-11-25. |
| `map` | `xplmwrap_map` | `XPLMMapExists` and `XPLMCreateMapLayer` in a map X-Plane hasn't created (the IOS, normally closed: `MapNotCreated`, X-Plane not asked). `keep_in` creates a layer in the map window's map (which exists even while the window is closed; otherwise `XPLMRegisterMapCreationHook` creates it later). **If nothing draws within a second, the test opens the map window itself** (`sim/map/show_current`; it flashes up) and closes it at the end. Checks: the icon and label callbacks run, `XPLMMapProject` / `XPLMMapUnproject` round-trip the aircraft's position, a panicking icon closure is caught and the layer keeps drawing, a layer that drops itself from its own label callback is handled, and dropping the kept layer destroys it (no more callbacks). Expected in `Log.txt`: one `panic in map icon callback`, one `MapLayer deleted inside its own callback`. The first run (2026-11-28) found the map window's map exists while the window is closed; reworked, and the second run passed. |
| `widgets` | `xplmwrap_widgets`, `xplmwrap_standard_widgets`, `xplmwrap_widget_utils` | Hidden windows (one is shown for a moment). `XPCreateWidget` (a window and children; `XPCountChildWidgets`, `XPGetNthChildWidget`, `XPGetParentWidget`, `XPFindRootWidget`), `XPDestroyWidget` (dropping the window makes every handle `Destroyed`, without calling X-Plane), descriptor, geometry and property round trips (`XPSetWidgetProperty` / `XPGetWidgetProperty`, enabled, a plugin's own property), `XPShowWidget` / `XPHideWidget` / `XPIsWidgetVisible`, the standard classes' properties (check box, slider, progress bar, text selection), `XPPlaceWidgetWithin` (and a root refused), `XPSendMessageToWidget` (a user message, handled and not), **events without clicks** (the push button and check box messages sent up the chain, as the widgets do, reach the window's `on_event`), a panicking closure caught, a closure that drops its own window, `XPUMoveWidgetBy`, `XPUFixedLayout` (children follow the window, keeping to its bottom left), `XPGetWidgetUnderlyingWindow` (with `XPLM_USE_NATIVE_WIDGET_WINDOWS` on for the test, then restored). Expected in `Log.txt`: one `panic in widget message callback`. |
| `sound` | `xplmwrap_sound` | `XPLMPlayPCMOnBus` (`beep.wav` from the test bench's `assets/`, loaded with `PcmSound::from_wav`, on the UI bus: **audible**, with a `[testbench] playing the beep (…)` line; the completion callback runs once with success, then the handle refuses calls), `XPLMSetAudioVolume` and `XPLMStopAudio` (the beep looping at volume 0, stopped: the callback runs once). Passed in-sim 2026-11-28. Then the 0.25 s, 440 Hz test tone as MP3, Ogg Vorbis (660 Hz on the right) and FLAC, loaded with `from_mp3`, `from_ogg` and `from_flac` (the test bench turns on those features): each must decode as 44.1 kHz, the right channel count and 0.25 s, then play to the end, **audibly**, with a `[testbench] playing the MP3 tone (…)` line. Passed in-sim 2026-12-16 ([plan 35](sub-plans/archive/35-compressed-audio.md)). |
| `weather` | `xplmwrap_weather` | `XPLMGetWeatherAtLocation` (at the aircraft: pressure, temperature and visibility in plausible ranges; logged), `XPLMGetMETARForAirport` (the nearest airport: no METAR without real weather; a METAR names the airport). Read only, never sets the weather; each call runs in its own before-flight-model flight loop (`OnceBeforeFlightModel` in `harness.rs`), as the SDK asks. Setting is checked by hand with `ex16_weather`. Passed in-sim 2026-11-28. |
| `planes` | `xplmwrap_planes` | `XPLMCountAircraft` (sane counts), `XPLMGetNthAircraftModel` (the user's `.acf` exists; past the last slot is empty), `XPLMAcquirePlanes` / `XPLMReleasePlanes` (`PlanesAccess`: this plugin becomes the controller, a second acquire is refused, the drop releases; fails if another plugin holds the AI aircraft), `XPLMInitFlight` (a valid flight to airport `ZZZZ` is `MissingAirport`, run from its own before-flight-model flight loop as the SDK requires; the flight carries on). Passed in-sim 2026-11-27. |
| `data_access` (shared data) | `xplmwrap_data_access` (`SharedData`) | `XPLMShareData` (int round trip; a second type is `TypeMismatch`; a float array starts non-empty and grows to fit a write), `XPLMDataChanged_f` (a plugin's own write notifies it, inside the write; another plugin's write notifies it), `XPLMUnshareData` (on drop; the callback stops). The two cross-plugin tests need `ex14_shared_data` installed: they send it a message asking it to increment its counter. Passed in-sim 2026-11-26. |
| `published_datarefs` | `xplmwrap_data_access` (`PublishedDataRef`, plan 21) | Datarefs backed by closures, read and written through X-Plane with the ordinary typed handles: a read runs the closure each time; a write reaches the write closure (which clamps); read-only refuses writes (`XPLMCanWriteDataRef` false); an int-and-float dataref reads as both (`XPLMGetDataRefTypes`); a float array (length, offset, clamped and past-the-end reads, an offset write) and byte data; `XPLMUnregisterDataAccessor` on drop (the handle reads 0 and the closure isn't called); a panicking read gives the last value; a closure reading its own dataref gets its last value; closures run on the main thread; `*_plugin_fn` read and write reach the plugin struct, and a read while it's borrowed gets the last value. `read_timing_is_logged` logs ns per read for a sim dataref, a value-backed one, a closure, a `plugin_fn` closure and an 8-value closure array (no pass limit; run a `--release` build for real numbers). Expected in `Log.txt`: one `panic in published dataref read`, and two `logged once` fallback lines. Passed in-sim 2026-12-04. |
| `plugin`, `utilities`, `data_access`, `scenery`, `camera`, `display`, `panel_graphics`, `imgui` | the matching wrapper | see each module in `examples/ex0_testbench/tests/` |
| `panel_graphics` (fonts, atlas, radar, stencil, touch, retained, SVT, map) | `xplmwrap_panel_graphics` | Drawn in a short-lived window; most also check `Log.txt` for a `Panel graphics violation` line. `window_draws_svt` and `window_draws_map` show whether a window accepts those displays (the SDK documents avionics). Needs a first in-sim run. |

Menu item *clicks* can't be simulated, so `Menu::create_with_plugin_handler` is checked by hand with `ex7_menus`; try the test bench's own menu by hand too (it has separators, so it also checks that the handler's indexes match `append_item`'s).
