# SDK discrepancies

Places where X-Plane behaves differently from what the XPLM 4.4.0 headers (`crates/xplm-oxide-sys/SDK/CHeaders/`) say, or where the headers don't say and we had to find out. Each entry gives the header text, what we saw, and where we saw it, so it can become a bug report to Laminar Research.

Nothing here has been reported yet.

**Adding an entry:** quote the header exactly, say what was observed and on which X-Plane version and platform, and link the plan, test or example that showed it. Mark it **confirmed** only once an in-sim run has shown it; otherwise **suspected**. When one is reported, record the date and any reply under **Reported**.

All observations are on X-Plane 12.4.4 on macOS (Apple Silicon) unless an entry says otherwise. Windows and Linux are untested.

## Summary

| # | API | Kind | Status | Worth reporting |
|---|---|---|---|---|
| 1 | `XPLMDrawCalls` | Header wrong | Fixed in SDK 4.4.0-r2 | No ([report](laminar-report-xplmdrawcalls.md) not needed) |
| 2 | `XPLMGetVersions` on 12.4.0 | Wrong value | Confirmed | Yes (fixed in 12.4.1; an erratum note would help) |
| 3 | `XPLMUnshareData` | Header wrong | Confirmed | Yes |
| 4 | `XPLMShareData` / `XPLMDataChanged_f` | Header contradicts itself | Confirmed | Yes |
| 5 | `XPLMShareData` array size | Undocumented | Confirmed | Yes (docs) |
| 6 | `XPLMReloadPlugins` | Undocumented | Confirmed | Yes (docs) |
| 7 | `XPLMGetPluginInfo` during `XPluginStart` | Undocumented | Confirmed | Yes (docs) |
| 8 | `XPLMMapExists` / map lifetime | Undocumented, misleading | Confirmed | Yes (docs) |
| 9 | `xplm_ControlFlag` on macOS | Header wrong | Confirmed | Yes |
| 10 | `XPLMSendMessageToPlugin` | Undocumented | Confirmed | Maybe (docs) |
| 11 | `XPLMAppendMenuSeparator` | Undocumented | Confirmed | Yes (docs) |
| 12 | Mouse wheel and modifiers in windows | Missing events | Confirmed | Yes |
| 13 | Panel Graphics origin in a window | Undocumented (hinted at in 4.4.0-r2) | Confirmed | Yes (docs) |
| 14 | `XPLMWeatherInfo_t` fields | Ambiguous | Open | Yes (docs) |
| 15 | `XPLMAcquirePlanes` model list | Ignored | Confirmed | Yes |
| 16 | `XPUFixedLayout` | Undocumented | Confirmed | Yes (docs) |
| 17 | `XPLMFindFirstNavAidOfType` before the navaids load | Undocumented, sticky | Confirmed | Yes |
| 18 | `XPLMDisableAIForPlane` freeze | Hang | Suspected | After reproducing |
| 19 | Message 116 (`0x74`) | Undocumented | Solved: SDK 4.4.0-r2 documents it | No |
| 20 | `XPLMRegisterHotKey` flags | Undocumented | Confirmed | Yes (docs) |
| 21 | `XPLMInitFlight` / `XPLMUpdateFlight` JSON format | Spec page wrong | Confirmed | Yes |
| 22 | `XPLMDataFileType` replay extension | Header out of date | Confirmed | Yes (docs) |
| 23 | `XPLMCommandOnce` phases | Undocumented | Confirmed | Yes (docs) |

## 1. `XPLMDrawCalls` coordinates

**Header** (`XPLMPanelGraphics.h`, "IMGUI HELPERS"): "positions are in window-LOCAL pixels with TOP-LEFT origin … The host translates these against the current panel-graphics origin and flips Y for you."

**Observed:** positions are Y-up, relative to the current panel-graphics transform; no flip happens. With no transform they're relative to the bottom-left of the global desktop.

**Found by:** [plan 03](sub-plans/archive/03-imgui-drawing.md), the `ImguiWindow` renderer.

**Status:** fixed in the header by SDK 4.4.0-r2 (11/6/2026), which now describes what we saw: "positions and scissors are in panel coordinates under the current transform … Nothing is translated or flipped for you", with the translate-and-flip setup to use. It also says each draw call's scissor is intersected with the one in force. The [report](laminar-report-xplmdrawcalls.md) was never sent and isn't needed. Behaviour unchanged, so the crate's code stays as it is ([plan 32](sub-plans/archive/32-sdk-440-r2.md)).

## 2. X-Plane 12.4.0 reports XPLM 4.2.1

**Header** (`XPLMUtilities.h`, `XPLMGetVersions`): returns "the revision of both X-Plane and the XPLM DLL". 12.4.0 ships the 4.3 API (`XPLMInitFlight`, `XPLMUpdateFlight`).

**Observed:** 12.4.0 reports XPLM version 421, though every 4.3 function is there. 12.4.1 and later report 430. A plugin that checks the version before using 4.3 refuses to run on 12.4.0.

**Found by:** [plan 06](sub-plans/archive/06-minimum-xplane-version.md) (minimum X-Plane version).

**Status:** confirmed; fixed in 12.4.1. Worth asking Laminar to note it in the SDK release notes.

## 3. `XPLMUnshareData` returns false without a callback

**Header** (`XPLMDataAccess.h`): "This routine removes your notification function for shared data. … This will return true if data was unshared, false otherwise."

**Observed:** unsharing data that was shared with a null `inNotificationFunc` returns false, though the share is removed. With a callback it returns true. So the result says whether a callback was removed, not whether the data was unshared.

**Found by:** [plan 08](sub-plans/archive/08-shared-data.md): every unshare without a callback logged a failure in the test bench run.

**Status:** confirmed. `SharedData`'s `Drop` only logs a false result when it shared with a callback.

## 4. Who is notified of a shared-data change

**Header** (`XPLMDataAccess.h`): the overview says "every plugin that is sharing the data is notified"; `XPLMDataChanged_f` says it's called "whenever any other plug-in modifies shared data".

**Observed:** a plugin's own write notifies it too, and the notification runs synchronously, inside the write call. That matches the overview, not the callback's comment.

**Found by:** [plan 08](sub-plans/archive/08-shared-data.md), test bench group `data_access` (shared data).

**Status:** confirmed. The synchronous call matters: a callback that needs state the writer is holding finds it busy.

## 5. Shared array size

**Header:** says nothing about the size of a shared array dataref.

**Observed:** a shared float array has one element when first shared, and grows to fit a write past its end.

**Found by:** [plan 08](sub-plans/archive/08-shared-data.md), test bench group `data_access` (shared data).

**Status:** confirmed.

## 6. `XPLMReloadPlugins` shows a dialog

**Header** (`XPLMPlugin.h`): "This routine reloads all plug-ins. Once this routine is called and you return from the callback … your DLL will be unloaded, then the start process happens as if the sim was starting up."

**Observed:** X-Plane first shows a modal dialog, "Please place your new plugin in the plugins folder. I will then reload all plugins.", and reloads when it's dismissed. A plugin can't reload silently.

**Found by:** [plan 08](sub-plans/archive/08-shared-data.md), the test bench's Reload Plugins menu item.

**Status:** confirmed. (Separately, the reload hung while a third-party plugin was installed; not an SDK issue.)

## 7. `XPLMGetPluginInfo` for yourself during `XPluginStart`

**Header** (`XPLMPlugin.h`): returns the name, file path, signature and description; it doesn't say when they're available.

**Observed:** called for the calling plugin during `XPluginStart`, the name, signature and description are empty: `XPluginStart` is what hands them to X-Plane, so they aren't known until it returns. Asking for the path only is the way to find the plugin's folder that early.

**Found by:** [plan 16](sub-plans/archive/16-sound.md): `ex17_jumping_giant` couldn't find its sound file from `plugin_start`.

**Status:** confirmed for the name, signature and description. Whether the path is filled in during `XPluginStart` was logged by `ex17` but not yet recorded here.

## 8. A map exists while its window is closed

**Header** (`XPLMMap.h`): `XPLMMapExists` "Returns true if the map with the specified identifier already exists"; `XPLMCreateMapLayer` fails "most frequently because the map … doesn't exist", and `XPLMRegisterMapCreationHook` gives "a notification each time a new map is opened". This reads as though maps come and go with their window. The header doesn't say when a map is created or destroyed.

**Observed:**

- The map window's map (`XPLM_MAP_USER_INTERFACE`) **doesn't exist until the window is first opened**: the creation hook fires as X-Plane logs `Opened window Map Window`.
- After that it **stays for the session**: `XPLMMapExists` stays true, and a layer in it stays alive, through closing and reopening the window, a new flight in a different aircraft, and a scenery reload. So "opened" in the hook's description means *first* opened.
- The instructor station's map (`XPLM_MAP_IOS`) didn't exist while the IOS hadn't been opened; its lifetime after that hasn't been checked.

**Found by:** [plan 17](sub-plans/archive/17-map.md), test bench group `map` (the map existed with its window closed, after it had been opened once); [plan 23](sub-plans/archive/23-quick-in-sim-checks.md), `ex18`'s map lifetime log (2026-12-05).

**Status:** confirmed for the map window. Worth asking Laminar to document each map's lifetime.

## 9. `xplm_ControlFlag` is the Command key on macOS

**Header** (`XPLMDefs.h`, `XPLMKeyFlags`): "The control flag is mapped to the control flag on Macintosh and PC. Generally X-Plane uses the control key and not the command key on Macintosh."

**Observed:** in a plugin window's key callback, holding Command sets `xplm_ControlFlag`.

**Found by:** [plan 12](sub-plans/archive/12-defs.md): Cmd+A/C/V/X/Z in the test bench's search box.

**Status:** confirmed. Whether the physical Control key also sets it wasn't checked.

## 10. `XPLMSendMessageToPlugin` delivery

**Header** (`XPLMPlugin.h`): "This function sends a message to another plug-in or X-Plane." It doesn't say whether delivery is synchronous, or what happens if a plugin sends to itself.

**Observed:** delivery is synchronous (the receiver has run before the call returns), and a plugin can send a message to itself.

**Found by:** [plan 09](sub-plans/archive/09-menu-indexes-and-plugin-messages.md), test bench test `plugin::message_lends_data_to_the_receiver`.

**Status:** confirmed. Synchronous delivery is widely relied on, so documenting it would help.

## 11. Menu separators take an item index

**Header** (`XPLMMenus.h`, `XPLMAppendMenuSeparator`): "This routine adds a separator to the end of a menu." It returns nothing.

**Observed:** a separator takes an item index, like an item: the items after it are numbered one higher in the menu handler, `XPLMSetMenuItemName`, `XPLMCheckMenuItem` and `XPLMRemoveMenuItem`. Since the function doesn't return the index, a plugin has to count separators itself.

**Found by:** [plan 09](sub-plans/archive/09-menu-indexes-and-plugin-messages.md), test bench group `menus` and the test bench's own menu.

**Status:** confirmed.

## 12. Mouse wheel and modifiers in plugin windows

**Header** (`XPLMDisplay.h`, `XPLMHandleMouseWheel_f`): "The wheel is 0 for the vertical axis or 1 for the horizontal axis".

**Observed:**

- no horizontal wheel events reach a plugin window: a sideways two-finger trackpad swipe never arrives with `wheel = 1`;
- sideways scrolling does arrive, but as `wheel = 0` with `clicks = 0`, so its direction and amount are lost. On macOS, Shift + mouse wheel (which the system turns into a sideways scroll) arrived 89 times in one run, every time as `wheel 0, clicks 0` with Shift held; trackpad swipes gave many more `clicks 0` events. No plain wheel event with Option held arrived either (X-Plane 12.4.4, macOS; [plan 30](sub-plans/archive/30-imgui-and-results-window-bugs.md));
- mouse events don't carry the modifier keys, so a plugin has to poll `XPLMGetModifierKeys` to see Shift-click or Ctrl-click.

**Found by:** [plan 01](sub-plans/archive/01-testbench.md), phase 4 (input in `ImguiWindow`); still open in [TODO](TODO.md#bugs) (horizontal scrolling).

**Status:** confirmed for a trackpad and for Shift + wheel on macOS (2026-12-14). A mouse with a real horizontal wheel, and Windows and Linux, weren't tried.

## 13. Panel Graphics origin in a window's draw callback

**Header** (`XPLMPanelGraphics.h`): "All drawing is expressed in panel coordinates: X increases to the right and Y increases upward." It doesn't say where the origin is in a window's draw callback.

**Observed:** the origin is the bottom-left of the global desktop, not of the window, until a window-local transform is pushed. The first test bench run drew its window's content at the bottom-left of the screen, apart from its frame.

**Found by:** [plan 01](sub-plans/archive/01-testbench.md), phase 3.

**Status:** confirmed. Related to entry 1. SDK 4.4.0-r2's IMGUI section now shows the window translate (`XPLMTransformTranslate(left, top)` from `XPLMGetWindowGeometry`), which implies the desktop origin, but the general "panel coordinates" text still doesn't say where the origin is in a window. Still worth a docs report.

## 14. `XPLMWeatherInfo_t` fields

**Header** (`XPLMWeather.h`):

- `snow_coverage_pct`: "Snow coverage, percent (0-1)." Percent or a ratio?
- `cloud_type`: "Cloud type, float enum". The values aren't listed.

**Observed:** not checked yet. The wrapper treats snow coverage as a ratio from 0 to 1, and passes the cloud type on as X-Plane's number.

**Found by:** [plan 15](sub-plans/archive/15-weather.md).

**Status:** open: worth asking Laminar for the meaning and the values.

## 15. `XPLMAcquirePlanes` ignores its model list

**Header** (`XPLMPlanes.h`): `inAircraft` – "pass in an array of pointers to strings specifying the planes you want loaded. For any plane index you do not want loaded, pass a 0-length string. Other strings should be full paths with the .acf extension." It doesn't say which plane index the first string is.

**Observed:** with two AI aircraft already loaded, neither `["…/Cirrus SR22.acf"]` nor `["", "…/Cirrus SR22.acf"]` loaded anything: no `I/ACF: Loading airplane number …` line in `Log.txt`, and every slot's model unchanged, straight away and seconds later. Access was granted both times. `XPLMSetAircraftModel(1, path)` with access loads the model at once. (Plan 14's first sighting, that the first model "didn't reach slot 1", was this, not a slot-order question.)

**Found by:** [plan 14](sub-plans/archive/14-planes.md); [plan 23](sub-plans/archive/23-quick-in-sim-checks.md), `ex15`'s two **Take AI aircraft** items (2026-12-05, two runs).

**Status:** confirmed (X-Plane 12.4.4, AI aircraft already loaded; not tried with none). Worth reporting: either the list should load, or the header should say when it doesn't.

## 16. `XPUFixedLayout` keeps the bottom left

**Header** (`XPWidgetUtils.h`): "This function causes the widget to maintain its children in fixed position relative to itself as it is resized." Which corner they keep to isn't said.

**Observed:** the children keep their place relative to the window's **bottom-left** corner. In `ex19`, a popped-out widget window made taller gained empty space above its controls; for a dialog laid out from the top down, the top left would be the natural corner.

**Found by:** [plan 20](sub-plans/archive/20-widgets.md), `ex19` (in-sim run 2, checklist step 8); test bench test `widgets::children_keep_their_place_from_the_bottom_left`.

**Status:** confirmed by eye; the test bench test checks it on the next run.

## 17. A navaid type search during start-up stays empty

**Header** (`XPLMNavigation.h`): `XPLMFindFirstNavAidOfType` "returns the ref of the first navaid of the given type in the database or XPLM_NAV_NOT_FOUND if there are no navaids of that type in the database" (and the same for `XPLMFindLastNavAidOfType`). Nothing says when the database is ready, or that an early call has lasting effects.

**Observed:** X-Plane loads the navaid database in the background at start-up (`I/NAVT: Navaids are done loading async...` in `Log.txt`). `ex10_navigation` searched from `XPluginEnable`, before that: it found no navaids (`VOR count: 0`, an empty first navaid). After that, **for the rest of the session**, `XPLMFindFirstNavAidOfType(xplm_Nav_VOR)` returned `XPLM_NAV_NOT_FOUND` for every plugin: the test bench's three VOR tests failed a minute later, and again on a re-run. In the same session, searches by ident (`KSEA`) and by position (the nearest airport), and `XPLMGetFirstNavAid`, worked. With `ex10` removed, all three tests passed. It looks as if the per-type range is worked out on the first call and kept, even when the database was still empty.

**Found by:** [plan 22](sub-plans/archive/22-one-plugin-macro.md)'s in-sim run (the first run with every example installed); test bench `navigation::vors_are_listed`, `first_and_last_vor_are_vors`, `vor_frequency_is_in_vor_band`.

**Status:** confirmed (fails with `ex10` searching at start-up; passes without it). Worth reporting: one plugin searching too early breaks type searches for every other plugin, silently. `ex10` now waits for its first flight loop, and the navigation module's docs warn against searching during start-up.

## 18. X-Plane froze after `XPLMDisableAIForPlane`

**Header** (`XPLMPlanes.h`): `XPLMDisableAIForPlane` "turns off X-Plane's AI for a given plane. The plane will continue to draw and be a real plane in X-Plane, but will not move itself."

**Observed:** once, X-Plane stopped responding (a spinning cursor for minutes, then force-quit) just after `XPLMDisableAIForPlane(1)` had returned: the plugin's next log lines were written, then nothing more. AI aircraft 1 had been reloaded with `XPLMSetAircraftModel` 16 seconds before, **in the air** (`lle_air_start`, about 5,900 ft). In a second run it worked twice, both times with AI aircraft 1 **on the ground**. macOS saved no hang report.

**Found by:** [plan 23](sub-plans/archive/23-quick-in-sim-checks.md), `ex15` (2026-12-05).

**Status:** suspected (one occurrence; the in-the-air link is a guess). Reproduce with an airborne AI aircraft, and take a `sample` of the frozen process, before reporting. In [TODO](TODO.md).

## 19. X-Plane sends an undocumented message, 116

**Header** (`XPLMPlugin.h`): X-Plane's own messages are numbered 101 (`XPLM_MSG_PLANE_CRASHED`) to 115 (`XPLM_MSG_WEATHER_DELIVERED`, XPLM 4.3); nothing above.

**Observed:** at start-up, X-Plane 12.4.4 sent a plugin message **116** (`0x74`) from `XPLM_PLUGIN_XPLANE`. Its meaning and parameter are unknown; it arrived before the flight loaded. The crate passes it on as a plain `PluginMessage` (`XPLMMessage::from_raw` gives `None`), and, being from X-Plane, it would wait like the others if it arrived while the plugin was busy (plan 24's rule: any X-Plane message below `0x0100_0000` except 114).

**Found by:** [plan 24](sub-plans/archive/24-deferred-messages.md), `ex15` logging every message from X-Plane (2026-12-05).

**Status:** solved by SDK 4.4.0-r2 (2026-12-14): it is `XPLM_MSG_PRO_LICENSE_CHANGED`, and its parameter is the new `XPLMProLicenseStatus`, a number. Decoded as `XPLMMessage::ProLicenseChanged` since [plan 32](sub-plans/archive/32-sdk-440-r2.md). Was: seen once. Worth asking Laminar what it is, and whether its parameter is a number (safe to keep) or a pointer.

## 20. A hot key's flags must include `xplm_DownFlag`

**Header** (`XPLMDisplay.h`, `XPLMRegisterHotKey`): "You specify your preferred key stroke virtual key/flag combination". Nothing says how the flags are matched, or that the key-down flag is needed.

**Observed:** X-Plane compares the hot key's flags with each key event's flags, `xplm_DownFlag` and `xplm_UpFlag` included. Registered as Shift+F8 with `xplm_ShiftFlag` alone, a quick press (events `Shift | Down`, then `Shift | Up`) never fired it, but holding the keys fired it on every auto-repeat event (`Shift` alone, no Down or Up). Registered with `xplm_ShiftFlag | xplm_DownFlag`, it fires once per press. (The SDK's own hot key sample uses `xplm_DownFlag`, but the header doesn't say why.) Plugin hot keys also don't appear in **Settings → Keyboard**, which lists commands only.

**Found by:** [plan 27](sub-plans/archive/27-window-api.md), in-sim run 2: `ex21_windows` with a key sniffer logging the same key presses (2026-12-11). `HotKey::register` documents it.

**Status:** confirmed. Worth a sentence in the header.

## 21. The flight JSON page and X-Plane's parser disagree

**Header** (`XPLMPlanes.h`, `XPLMInitFlight` and `XPLMUpdateFlight`): "The flight config is provided as json string. See https://developer.x-plane.com/article/flight-initialization-api/ for the JSON format specification." So the page is the specification. (Page version X-Plane 12.4.0, last updated 2026-07-28.)

**Observed:** the page and X-Plane 12.4.4 disagree. Each row was sent both ways through `init_flight_json` / `update_flight_json`, and the result read from X-Plane's return code, its reason in `Log.txt`, and datarefs (X-Plane **silently ignores** a key it doesn't know, so "accepted" alone proves nothing).

| Page | What X-Plane does |
|---|---|
| `lle_air_start.speed_enum` | **Refused:** "It is required to either have a 'speed_in_meters_per_second' or a 'speed_mode' field". `speed_mode` works. |
| custom weather `altimeter_setting_in_hpa` | **Ignored** (sea-level pressure stayed at the default). `altimeter_setting_in_mbar` works (970 gave 97030 Pa). |
| wind layer `turbulence_ratio` | **Ignored** (turbulence stayed 0). `clear_air_turbulence_ratio` works (0.9 gave `sim/weather/region/turbulence[0]` 0.9). |
| cloud type `cumulunimbus` | **Refused:** "Valid options are: 'cirrus', 'stratus', 'cumulus' or 'cumulonimbus'". |
| a custom `definition` on its own (the page's example) | **Refused:** every scenario field (`vertical_speed_in_thermal_in_feet_per_minute`, `wave_height_in_meters`, `wave_direction_in_degrees`, `terrain_state`, `variation_across_region_percentage`, `evolution_over_time_enum`) is required with any definition. |
| `failures.fix_everything` optional, default true | **Required:** "fix_everything field is missing". |
| a failure's `value` (no rule given) | Required for `fail_mean_time_in_hours` ("Required key 'value' not found"); not needed for `inoperative`, `always_work` or `fail_at_command_trigger`. |
| `weight`: only the arrays are listed as required | Both arrays are required **in an update too**, even to change only another weight field. |
| `formation_aircraft` | **Ignored**, in an init and in an update. The parser knows a `formation` key, but refuses a plain aircraft spec there ("aircraft spec is missing path member: null"), and accepts `{"aircraft": {…}}` without loading anything: with AI aircraft at 0 the count stayed 1; with 1, the AI slot kept its own model (a Cessna 172 was asked for). **No form found that gives a formation aircraft.** |
| `incursion` types `runway_incursion_execute` and `clear_incursion` (no rule for when they run) | **Suspected no effect.** `runway_incursion_arm` works: it loads the aircraft into an AI slot on the ground, holding short of the runway. `runway_incursion_execute` was accepted three times (the user on the runway, then twice on a 3 nm final) and the aircraft never entered the runway; `clear_incursion` was accepted and the aircraft stayed. The incursion failure datarefs (`rel_rwy_incursion_1`, `_2`) stayed 0 throughout. Maybe execute needs a condition the page doesn't give. |

Where the page is right: failure names are the short ones (`fuel_water`; the dataref-style `rel_fuel_water` is silently ignored); `clear_incursion` needs no aircraft; real weather works both as `"weather": "use_real_weather"` and as `{"use_real_weather": true}`; `ai_aircraft` and `weapons` work in an update (a Sidewinder appeared on the F-14).

The executable (found with `strings`) also reads keys the page doesn't list. [Plan 36](sub-plans/archive/36-undocumented-flight-keys.md) tried each, with the same method (2026-12-16 and 17):

| Key (not on the page) | What X-Plane does |
|---|---|
| aircraft `livery_index` | **Works:** 0 is the default livery, then the `liveries` folders in alphabetical order. An index past the end **quietly gives the default** livery, with no error. Given with `livery`, the index wins. |
| real weather `time_source` | **Works**, in the object form `{"use_real_weather": true, "time_source": …}`: `sim_clock` and `real_world` set `rwx_time_source` (1 and 0). Any other value is refused. |
| `start_with_running_engines` | **Works at the top level of a new flight** (runway and ground starts). Ignored inside `runway_start` or `lle_ground_start`, and in an update. |
| `weight.legacy_payload_weight_in_kilograms` | **Works**, spread over the stations, and overrides `payload_weight_in_kilograms`. **It works without the payload array**, although X-Plane's own error message for a missing array says the array is required. |
| `weight.legacy_cg_offset_in_meters` | **Works** with a payload total, aft only in the test: in a C172 with 150 kg, +0.3 moved `cgz_ref_to_default` from 0.111 m to 0.185 m (positive is aft; the CG moves less than the offset). −0.3 gave the same stations and CG as no offset. |
| `weight.slung_weight_in_kilograms` | **Works**, but only on an aircraft with a slung load set up in Plane Maker: X-Plane hangs its own red and white checkered cube of that weight, sized from it (0.29 m at 50 kg). |
| `slung_load_obj_path` (in `weight` or at the top level) | **No visible effect.** |

Two findings about keys that are on the page:

- **`slung_load` needs the aircraft set up for it.** On an aircraft without a slung load in Plane Maker (the C172; the S-76 as it ships) the documented `slung_load` is accepted and nothing appears: its maximum weight is 0. With one set up (jettisonable load, SLUNG, an attach point and a cable length), the object hangs on the cable. The page doesn't say so.
- **The slung weight is capped silently:** 200 kg on an S-76 set up for 200 lb gave `m_jettison` 90.7 kg, with no error.
- **A slung load outlives its flight:** a new flight started with the previous flight's load (a baggage container) still hanging, and a slung weight sent afterwards hung X-Plane's cube while the container stayed too. The page says nothing about how long a load lasts or how to remove one.

**Found by:** [plan 28](sub-plans/archive/28-flight-description.md), the `ex15_planes` probe, runs 1–4, and its in-sim checklist (2026-12-13). Plan 14's in-sim run probably hit the first row: its "New flight: in the air near KSEA" left no line in `Log.txt`.

**Status:** confirmed, except the incursion row (suspected: retry in [TODO](TODO.md)). Worth reporting: the speed key, the ignored keys and the formation aircraft make the page unusable as written for those sections.

## 22. Replays are `.rep` files, not `.smo`

**Header** (`XPLMUtilities.h`, `XPLMDataFileType`): "`xplm_DataFile_ReplayMovie`: A situation movie (.smo) file, which replays a past flight."

**Observed:** X-Plane 12 saves replays as `.rep` files in `Output/replays/`; no `.smo` files are written.

**Found by:** [plan 31](sub-plans/archive/31-book-review-fixes.md), from the book review (2026-12-14). `DataFileType::ReplayMovie` documents it.

**Status:** confirmed. Worth a word in the header.

## 23. `XPLMCommandOnce` sends a continue phase too

**Header** (`XPLMUtilities.h`, `XPLMCommandOnce`): "This executes a given command momentarily, that is, the command begins and ends immediately. This is the equivalent of calling XPLMCommandBegin() and XPLMCommandEnd() back to back."

**Observed:** a handler is called three times during one `XPLMCommandOnce`, before it returns: `xplm_CommandBegin`, one `xplm_CommandContinue`, then `xplm_CommandEnd`. Nothing in the header says a continue phase comes between them. (Whether `XPLMCommandBegin` then `XPLMCommandEnd` back to back also send one wasn't checked.)

**Found by:** [plan 31](sub-plans/archive/31-book-review-fixes.md), in-sim run 1 (2026-12-14): `utilities::panicking_command_handler_is_caught` logged three caught panics from one `once`, and `utilities::reentrant_command_handler_is_passed_on` saw three outer calls. `Command::once` documents it.

**Status:** confirmed. Worth a sentence in the header, for handlers that count phases.

## Reported

Nothing yet.
