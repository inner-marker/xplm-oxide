# The avionics API

From the task list in [TODO.md](../TODO.md) ("Avionics API"). The AVIONICS API section of `XPLMDisplay.h`, drawn with Panel Graphics only, plus `XPLMAvionicsSetTouchEventHandler` from `XPLMPanelGraphics.h`, the last Panel Graphics call left.

**Status: in progress.** Approved 2026-12-13 (decisions all as recommended); chunks 1 to 3 built 2026-12-13; in-sim runs 1 to 3 done (results at the end): chunks 1 to 3 pass; chunk 4 is next.

## What's missing

Everything in the AVIONICS API section of `PROGRESS.md`; none of it is wrapped (checked 2026-12-13). From the header (`crates/xplm-oxide-sys/SDK/CHeaders/XPLM/XPLMDisplay.h`):

- **Customizing X-Plane's built-in devices** (GNS430/530, G1000, the CDUs, Primus, the Airbus MCDU): `XPLMDeviceID`, `XPLMCustomizeAvionics_t`, `XPLMRegisterAvionicsCallbacksEx`, `XPLMUnregisterAvionicsCallbacks`, and the draw callback `XPLMAvionicsCallback_f`, which runs before and/or after X-Plane draws the screen; returning false before X-Plane suppresses its drawing.
- **A handle to a built-in device without callbacks:** `XPLMGetAvionicsHandle`, for controlling its pop-up.
- **Creating new devices:** `XPLMCreateAvionics_t`, `XPLMCreateAvionicsEx`, `XPLMDestroyAvionics`, and the screen, bezel and brightness callbacks.
- **Input callbacks**, for both kinds: screen and bezel clicks, right clicks, wheel and cursor, and the keyboard (`XPLMAvionicsMouse_f`, `…MouseWheel_f`, `…Cursor_f`, `…Keyboard_f`).
- **Device state:** `XPLMIsAvionicsBound`, the brightness rheostat get and set, `XPLMGetAvionicsBusVoltsRatio`, `XPLMIsCursorOverAvionics`, `XPLMAvionicsNeedsDrawing`.
- **The pop-up window:** visible, popped out, keyboard focus, geometry (X-Plane boxels and OS pixels), and VR mapping 🆕.
- **Binding a device to a 3-D object** 🆕: `XPLMSetObjectAvionics`, `XPLMClearObjectAvionics` (EFBs and other displays drawn with the instance API).
- **Touch zones:** `XPLMAvionicsSetTouchEventHandler` (`XPLMPanelGraphics.h`).

**Not in this plan:**

- **Browser (CEF) content:** `XPLMAvionicsSetURL`, `XPLMAvionicsRefresh`, `XPLMAvionicsInjectScript`, `XPLMAvionicsAddBrowserFunction`, `XPLMAvionicsBrowserCallback_f`, the two page-load callbacks and their struct fields. They wait for the CEF item in the TODO, which is on hold. `WindowContentType` stays `#[non_exhaustive]` so browser content can be added without breaking anything.
- **OpenGL content** (`xplm_WindowContentTypeOpenGL`): not planned. Every device is drawn with Panel Graphics.

**SDK levels in the header:** the section is XPLM 4.0. `XPLMGetAvionicsHandle`, `XPLMRegisterAvionicsCallbacksEx` and the before/after draw callback are 4.0; the input callbacks, device creation and every state and pop-up call are 4.1; `contentType`, VR mapping and object binding are 4.4; the `MCDU_3` device is 4.3. Drawing with Panel Graphics needs `contentType`, so **anything that draws needs `xplm440`** (see decision 1).

## Design

### Where it goes

A private submodule, `src/wrappers/xplmwrap_display/avionics.rs`, re-exported from `xplmwrap_display` (like `keys.rs`), so the public paths are `xplm_oxide::Avionics…` and in the prelude. `xplmwrap_display.rs` is already 1350 lines. The touch handler goes here too, though it's in the Panel Graphics header, because it needs the avionics handle and callback state.

### Types

- **`DeviceId`** (`raw_enum!`, `#[non_exhaustive]`): the built-in devices. `Mcdu3` behind `xplm430`.
- **`AvionicsRef`**: a copyable, non-owning handle (`XPLMAvionicsID`), like `WindowRef`. Use it only while the device exists. Callbacks receive one.
  - `AvionicsRef::built_in(DeviceId) -> Option<AvionicsRef>` (`XPLMGetAvionicsHandle`; `None` for a null handle). Registers nothing, so there's nothing to drop.
  - Methods (decision 2 says which go here and which only on `AvionicsDevice`): `is_bound`, `brightness_rheo` / `set_brightness_rheo`, `bus_volts_ratio` (an enum or `Option`, so the SDK's `-1` for "not bound to this aircraft" isn't a magic number), `cursor_position() -> Option<(i32, i32)>` (`XPLMIsCursorOverAvionics`), `needs_drawing`, `is_popup_visible` / `set_popup_visible`, `pop_out` / `is_popped_out`, `take_keyboard_focus` / `has_keyboard_focus`, `geometry` / `set_geometry` (boxels), `geometry_os` / `set_geometry_os` (OS pixels; `None` / `AvionicsError::NotPoppedOut` unless popped out, as `WindowRef` does).
- **`CustomizedAvionics`**: owns a registration for a built-in device (`XPLMRegisterAvionicsCallbacksEx`). Dropping it unregisters the callbacks and frees them with `utils::free_callback_state`. Derefs to `AvionicsRef`. Not `Send`.
  - `CustomizedAvionics::register(DeviceId, BuiltInCallbacks) -> Result<Self, AvionicsError>`.
  - `BuiltInCallbacks`: an optional `before(AvionicsRef) -> BuiltInDrawing` (`BuiltInDrawing::{Draw, Suppress}`, so nobody has to remember what the SDK's return value means), an optional `after(AvionicsRef)`, and the input callbacks below. `contentType` is always Panel Graphics (the header says browser content isn't valid here).
- **`AvionicsDevice`**: owns a device the plugin created (`XPLMCreateAvionicsEx`). Dropping it destroys the device (which also clears its object bindings, says the header) and frees the callbacks. Derefs to `AvionicsRef`. Not `Send`.
  - `AvionicsDevice::create(&DeviceOptions, DeviceCallbacks) -> Result<Self, AvionicsError>`.
  - `DeviceOptions`: `id` (the string an OBJ's `ATTR_cockpit_device` names), `name` (shown in X-Plane's UI), screen size, bezel size, screen offset in the bezel, `draw_on_demand`, `window_with_chrome` (4.4: the close and pop-out buttons outside the bezel) and `content_type` (Panel Graphics only for now, like `WindowOptions`).
  - Checked before calling X-Plane: the ID is not empty, at most 64 bytes, no spaces, no NUL; the name has no NUL; sizes are positive. Uniqueness can't be checked beforehand: X-Plane returns a null handle, which becomes `AvionicsError::CreateFailed`.
  - `DeviceCallbacks`: a required `screen(AvionicsRef)` draw callback, an optional `bezel(AvionicsRef, BezelLight)` (`BezelLight { red, green, blue }`, the ambient tint), an optional `brightness(BrightnessInputs) -> f32` (`BrightnessInputs { rheostat, ambient, bus_volts_ratio }`), and the input callbacks below.
  - Object binding (decision 3): `bind_to_object(&ObjectRef) -> Result<(), AvionicsError>` (`AvionicsError::NoMatchingScreen` when the object has no `ATTR_cockpit_device` with this ID) and `unbind_from_object(&ObjectRef)`.
  - VR (decision 2): `set_mapped_to_vr(bool)`, `is_mapped_to_vr()`. Untestable without a headset, as for windows; documented as such.
- **Input callbacks**, the same `on_*` methods on `BuiltInCallbacks` and `DeviceCallbacks` (a shared private struct inside both): `on_screen_click`, `on_screen_right_click`, `on_screen_wheel`, `on_screen_cursor`, the four `on_bezel_*` equivalents, `on_key` and `on_touch`. Each gets the `AvionicsRef` first, as window callbacks get the `WindowRef`. Click and wheel callbacks return `true` to consume the event. Types reused from windows (decision 4): `MouseStatus`, `CursorStatus`, `MouseWheel`, `KeyEvent`, `TouchEvent`. Coordinates are **texels** from the bottom-left of the screen or bezel, not boxels.
- **`AvionicsError`**, `#[non_exhaustive]`: `InvalidId`, `NameContainsNul`, `InvalidSize`, `RegisterFailed`, `CreateFailed`, `NotPoppedOut`, `NoMatchingScreen`.

### Callbacks and the handle

The SDK's input, screen, bezel and brightness callbacks get only the refcon, not the device. The callback state (a boxed `RefCell`, as for windows) also holds the device's `XPLMAvionicsID`, written once register or create returns, so every closure can be given an `AvionicsRef`. A callback that arrives before that (if X-Plane ever calls one during creation) gets the fallback. Every trampoline runs inside `catch_panic`. A panic or a re-entrant call gives the fallback: X-Plane draws (`Draw`), events aren't consumed, the cursor is the default, and the brightness is X-Plane's ambient value.

Only callbacks that exist are registered (null function pointers otherwise), so X-Plane handles the rest itself, as `Window::create` does. The touch handler is set right after register or create, when `on_touch` was given.

### Drawing

Inside avionics draw callbacks, Panel Graphics coordinates are texels with the origin at the bottom-left of the screen (or bezel), says the header. So, unlike windows, no `TransformScope` is needed. X-Plane scales a popped-out device itself. Checked in-sim (the screen's corners drawn in four colours). The Panel Graphics module docs gain an avionics paragraph.

## Decisions (made 2026-12-13)

1. **SDK levels.** Anything that draws needs `xplm440` (Panel Graphics needs `contentType`). The rest is 4.0 or 4.1. Either:
   - **(a) Per call (recommended):** `AvionicsRef::built_in` with no feature, the state and pop-up methods behind `xplm410`, and register, create, VR and object binding behind `xplm440`. A plugin can control a built-in device's pop-up on X-Plane 12.1. This follows the project rule (a feature per header guard).
   - **(b) Everything behind `xplm440`**, as windows are. Simpler, but stricter than the SDK.

   **Decided: (a), per call.**
2. **Device-only calls.** VR mapping and object binding work only on devices the plugin created; X-Plane ignores them (and logs a warning) for built-in devices. Either:
   - **(a) Only on `AvionicsDevice` (recommended):** the compiler stops them on built-in devices. A callback, which only has an `AvionicsRef`, can't call them.
   - **(b) On `AvionicsRef`**, documented as doing nothing for built-in devices.

   **Decided: (a), only on `AvionicsDevice`.**
3. **Object binding** needs a test OBJ with an `ATTR_cockpit_device` screen, written by hand (the OBJ8 syntax checked against Laminar's spec, not from memory), and an in-sim probe first. Either:
   - **(a) In this plan (recommended),** as its own chunk at the end.
   - **(b) A later plan.**

   **Decided: (a), in this plan, as chunk 4.**
4. **Event types.** Avionics clicks are in texels, window clicks in boxels. Either:
   - **(a) Reuse `MouseWheel`, `KeyEvent` and `TouchEvent` (recommended),** with their docs changed to say the units depend on the callback. No new public types.
   - **(b) New `Avionics…` event types** with texel docs.

   **Decided: (a), reuse the window types.**

## Testing

- **Unit tests** (no X-Plane): the device ID and name checks, size checks, `DeviceId` and `BuiltInDrawing` against the SDK's ints, the bus volts conversion.
- **Test bench** (`tests/avionics.rs`, new group `avionics`; restores what it changes). No test needs a particular aircraft:
  - `built_in_handle_is_available` (GNS430 pilot side).
  - `device_is_created_and_destroyed`; `duplicate_device_id_is_refused` (a second device with the same ID gives `CreateFailed`); `invalid_device_options_are_refused`.
  - `new_device_is_not_bound` (`is_bound` false, bus volts "not bound").
  - `brightness_rheo_round_trips` (on a created, unbound device, so the aircraft's `instrument_brightness_ratio` isn't touched).
  - `popup_shows_and_hides` (async; a pop-up briefly appears) and `popup_geometry_round_trips`; `geometry_os_of_a_popup_inside_x_plane_is_none`.
  - `on_demand_device_draws_after_needs_drawing` (async: the screen callback counts frames; nothing until `needs_drawing`, then once).
  - `built_in_device_callbacks_register_and_unregister` (whether they're called depends on the aircraft, so that's in-sim).
  - `vr_mapping_is_off_without_vr`.
- **Example `ex22_avionics`** (`required-features = ["xplm440"]`), menu **Plugins → Avionics Example**:
  - Customize the pilot's G1000 PFD: an overlay drawn after X-Plane (a box and text), and a menu item that switches to "suppress X-Plane's drawing" and back. Screen clicks logged and passed on.
  - Create a device (`xplm_oxide_ex22`) with a bezel: buttons drawn on the bezel that respond to clicks, a screen with touch zones, the wheel and the keyboard, a brightness callback. Menu items: show or hide the pop-up, pop out, back in, take keyboard focus, log its state, draw on demand.
  - Chunk 4 (decision 3): a small OBJ with a screen, placed in front of the aircraft with an instance, showing the device.
- **In-sim checklist** at the end of the plan (written in chunk 4). Aircraft: the Cessna 172 G1000 (built-in device) and any aircraft for the created device.

## Chunks

1. **Done 2026-12-13.** **Handles and built-in devices:** `DeviceId`, `AvionicsRef` and its methods, `CustomizedAvionics`, `BuiltInCallbacks`, the input callbacks, `on_touch` (the touch handler), `AvionicsError`, unit and test bench tests, `PROGRESS.md` (and the Panel Graphics touch row ✅).
2. **Done 2026-12-13.** **Created devices:** `AvionicsDevice`, `DeviceOptions`, `DeviceCallbacks` (screen, bezel, brightness), on-demand drawing, VR, unit and test bench tests, `PROGRESS.md`.
3. **Done 2026-12-13.** **`ex22_avionics`** (without the object), the module docs (`xplmwrap_display`, `xplmwrap_panel_graphics`), the README examples list, and the in-sim checklist.
4. **Object binding** (decision 3): an in-sim probe with a hand-written OBJ first, then `bind_to_object` / `unbind_from_object`, the object in `ex22`, test bench tests, `PROGRESS.md`, and the checklist steps.

Then: tick the Avionics API and Panel Graphics items in `docs/TODO.md` and the Priorities checklist in `PROGRESS.md`, and archive this plan.

## As built

Chunk 1 (`src/wrappers/xplmwrap_display/avionics.rs`, a private submodule re-exported from `xplmwrap_display`):

- **`DeviceId`** (`raw_enum!`, `#[non_exhaustive]`; `Mcdu3` behind `xplm430`). No feature.
- **`AvionicsRef`**: `built_in`, `as_raw` (no feature); `is_bound`, `brightness_rheo` / `set_brightness_rheo` (clamped to 0–1, NaN refused), `bus_volts_ratio` (`None` when the aircraft doesn't use the device), `cursor_position`, `needs_drawing`, `is_popup_visible` / `set_popup_visible`, `pop_out` / `is_popped_out`, `take_keyboard_focus` / `has_keyboard_focus`, `geometry` / `set_geometry`, `geometry_os` / `set_geometry_os` (`None` / `NotPoppedOut` unless popped out), all behind `xplm410`.
- **`AvionicsError`** (`xplm410`, `#[non_exhaustive]`): `InvalidBrightness` (not in the plan: for NaN brightness), `NotPoppedOut`, and `RegisterFailed` (`xplm440`). Chunks 2 and 4 add theirs.
- **`CustomizedAvionics`** (`xplm440`): `register(DeviceId, BuiltInCallbacks)`, derefs to `AvionicsRef`; `Drop` removes the touch handler (it belongs to the device's handle, so it would outlive the registration with a freed refcon), unregisters, then frees the state with `free_unless_in_use`.
- **`BuiltInCallbacks`** (`xplm440`): `draw_before` (returns **`BuiltInDrawing::{Draw, Suppress}`**), `draw_after`, `on_screen_click` / `_right_click` / `_wheel` / `_cursor`, the four `on_bezel_*`, `on_key` (returns `bool`: the avionics key callback can consume, unlike a window's) and `on_touch` (gets the `AvionicsRef` too, unlike `WindowCallbacks::on_touch`). Only given callbacks are registered.
- The callback state holds the handle in a `Cell` (filled in once `register` returns) next to the `RefCell` of callbacks, so every closure gets the `AvionicsRef` and writing the handle can't fail.
- `xplmwrap_display`: `key_event` and `touch_event` are shared by the window and avionics trampolines (they were built inline in the window ones); `KeyEvent` and `MouseWheel` docs say the units depend on the callback (decision 4).
- **Unit tests (4):** device IDs round-trip, brightness clamping, bus volts conversion, `BuiltInDrawing`'s SDK value.
- **Test bench (7, group `avionics`):** `built_in_handles_are_available` (logs if a second call gives a different handle), `built_in_device_callbacks_register_and_unregister` (logs whether a second registration for the same device is accepted), `customized_built_in_device_draws` (async, 3 s; on the first device the aircraft uses, or passes with a log line), `bus_volts_follow_is_bound`, `brightness_rheo_round_trips` (on a device the aircraft doesn't use; restored), `invalid_brightness_is_refused`, `geometry_os_is_none_unless_popped_out`.
- `PROGRESS.md`: the rows above, and `XPLMAvionicsSetTouchEventHandler` ✅ (the Panel Graphics header is now fully wrapped).

Chunk 2:

- **Split:** the callback builders, their state and every trampoline moved to a private submodule, `src/wrappers/xplmwrap_display/avionics/callbacks.rs` (behind `xplm440`; its public types are re-exported, so the paths don't change). `avionics.rs` keeps `DeviceId`, `AvionicsError`, `AvionicsRef`, `DeviceOptions` and the two owning types.
- **`AvionicsDevice`** (`xplm440`): `create(&DeviceOptions, DeviceCallbacks)`, derefs to `AvionicsRef`, `set_mapped_to_vr` / `is_mapped_to_vr` (decision 2: only here). `Drop` destroys the device.
- **`DeviceOptions`**: `id`, `name`, `screen_size`, `bezel_size`, `screen_offset` (tuples, as `set_resizing_limits` takes), `draw_on_demand`, `window_with_chrome`, `content_type`; `new(id, name, screen_size)` gives a bezel the screen's size. Checked first: the ID (1–64 bytes, no whitespace or NUL; whitespace, not just spaces, because an OBJ attribute can't hold any), the name (no NUL), and that the screen has an area and fits in the bezel at its offset.
- **`DeviceCallbacks`**: `new(screen)`, `draw_bezel` (**`BezelLight { red, green, blue }`**), `brightness` (**`BrightnessInputs { rheostat, ambient, bus_volts_ratio: Option<f32> }`**; the result is clamped to 0–1, and NaN, a panic or a re-entrant call gives `ambient`), and the same ten input methods as `BuiltInCallbacks`, written once in a private macro (`input_methods!`).
- **`AvionicsError`** gains `InvalidId`, `NameContainsNul`, `InvalidSize`, `CreateFailed` (`xplm440`).
- Both owning types hold a private `Registration` (handle, state, touch flag) whose `release` removes the touch handler, unregisters or destroys, then frees the state, in that order.
- **Unit tests (2 more, 6 in all):** device ID checks, screen-in-bezel checks.
- **Test bench (5 more, 12 in all):** `device_is_created_and_destroyed` (the ID is free again after drop), `duplicate_device_id_is_refused`, `new_device_is_not_bound_shown_or_in_vr`, `device_popup_shows_moves_and_hides` (async, 5 s: waits for the pop-up to be visible and its screen and bezel drawn, moves it 10 boxels and checks the geometry, hides it; a pop-up briefly appears), `on_demand_device_draws_after_needs_drawing` (async, 5 s: shows the pop-up, logs how often the screen is drawn unasked in 10 frames, then checks `needs_drawing` gives a draw).
- Not done: the planned brightness round trip on a created device, since chunk 1's `brightness_rheo_round_trips` already runs on a device the aircraft doesn't use.

Chunk 3:

- **`examples/ex22_avionics.rs`** (`required-features = ["xplm440"]`), menu **Plugins → Avionics Example**:
  - The pilot's G1000 PFD: a red square and "xplm-oxide" at the screen's bottom-left, drawn after X-Plane; **PFD: suppress X-Plane's drawing** draws a note before X-Plane and returns `Suppress`. Screen and bezel clicks are logged and passed on. Show or hide its pop-up; log its state.
  - Its own device, `xplm_oxide_ex22` (screen 320 x 240 in a 360 x 320 bezel): a coloured square in each screen corner (to check the orientation), a counter changed by **−** / **+** bezel buttons (hand cursor over them) and the wheel, typed keys shown on the screen, a **Tap me** touch zone, right clicks logged in texels, a brightness callback that follows the rheostat. Pop-up opened at start-up. Menu: show or hide, pop out, back into X-Plane (hide then show; a second item that set the geometry was removed after in-sim run 3 showed it doesn't work), take keyboard focus, VR on or off, log its state.
  - Not in it: a draw-on-demand item (planned). `on_demand_device_draws_after_needs_drawing` covers it, and the device would have to be recreated to switch.
- Docs: the Panel Graphics module docs say avionics coordinates are texels and name the two callback builders; `TouchAction::Identifier` names the avionics `on_touch` methods; the avionics module docs point to `ex22`; README examples table and the `xplm440` list.
- `scripts/check_xplane_version.py` on the debug build: 35 SDK functions, needs XPLM 4.4.

## In-sim checklist

Chunks 1 to 3. Chunk 4 (object binding) adds its own steps.

1. **Intended behaviour:**
   - The 12 `avionics` test bench tests pass.
   - The G1000 PFD shows the example's mark over X-Plane's drawing, or only the example's note when suppressed; its clicks still work and are logged.
   - The example's device shows in its pop-up: screen the right way up (red square bottom-left), bezel buttons, touch zone, wheel, keyboard and right clicks all work, with positions in texels.
   - Pop-out, the pop-up toggle and state logging work; VR does nothing without a headset.
   - Disabling the plugin gives the PFD back and removes the device without a crash.
   - Refused: the device's keys while it doesn't have focus (they go to X-Plane).
2. **Setup:** `cargo xtask install ex0_testbench --global` and `cargo xtask install ex22_avionics --global`. The Cessna 172 SP with the G1000, any airport, engine running (so the avionics have power). X-Plane in a window.
3. **Steps:**
   1. Test bench → **Run all tests**. Expected: 0 failed, including the 12 `avionics` tests. A small pop-up briefly appears twice. In `Log.txt`, note the `avionics:` lines: whether a second GNS430 customization is accepted, which device the draw test used, where the test pop-up was shown, and how often the on-demand screen was drawn unasked.
   2. In the 3-D cockpit, look at the pilot's PFD. Expected: a red square at the screen's bottom-left corner with "xplm-oxide" beside it; the PFD otherwise normal. (Screenshot.)
   3. **PFD: show or hide the pop-up.** Expected: X-Plane's PFD pop-up opens, with the mark. Click a softkey on its bezel, then the screen. Expected: `ex22: PFD bezel click at …` and `ex22: PFD screen click at …`, and the softkey still does its job.
   4. **PFD: suppress X-Plane's drawing (or stop).** Expected: `PFD drawing suppressed: true`; the PFD shows only the note "X-Plane's PFD drawing is suppressed" at the bottom-left. Note whether the rest of the screen is black or keeps its last picture. (Screenshot.) Same item again: the PFD is back to normal.
   5. **PFD: log its state.** Expected: `in this aircraft true`, bus volts `Some(…)` above 0, a brightness between 0 and 1.
   6. The **Avionics Example Display** pop-up (open at start-up; **Device: show or hide the pop-up** if not). Expected: a dark grey bezel with **−** and **+** buttons under the screen; a dark blue screen (on a black area of the bezel) with a red square bottom-left, green bottom-right, blue top-left and white top-right; "Count: 0", "Typed:" and a grey **Tap me** button. Note where the pop-up's close and pop-out buttons are drawn (over the bezel is expected). (Screenshot.)
   7. Click **+** three times and **−** once. Expected: "Count: 2"; the cursor is a hand over the buttons. Scroll the wheel over the screen. Expected: the count changes by one per wheel click (note which way is up).
   8. Click **Tap me**. Expected: lighter while held, green once released; click again: grey.
   9. Right-click the screen inside the red square, then inside the white one. Expected: `ex22: device screen (right) click at x, y (texels)` with x and y from 0 to 24 for red, x from 296 to 320 and y from 216 to 240 for white.
   10. Type a key with the pop-up not focused. Expected: X-Plane gets it (nothing on the screen). **Device: take keyboard focus**, then type `abc 1` and one backspace. Expected: `keyboard focus: true`, and "Typed: abc " on the screen; X-Plane doesn't act on the keys. Click in the 3-D view. Expected: `ex22: the device lost keyboard focus`.
   11. **Device: pop out.** Expected: the pop-up moves into its own OS window, drawn the same, just scaled. **Device: log its state.** Expected: `popped out true` and an OS geometry `Some(…)`. Then **Device: back into X-Plane (hide, then show)**. Expected: `popped out after hiding and showing: false`, and the pop-up is back inside X-Plane.
   12. **Device: VR (on or off).** Expected without a headset: `in VR: false`, and nothing moves.
   13. **Plugins → Plugin Admin**, disable **Avionics Example**. Expected: `ex22: disabled; …`, the PFD mark disappears, the device's pop-up closes, no crash. Enable it again. Expected: `ex22: enabled`, and the mark and the pop-up are back (the count and typed text start again from empty).
4. **If a step fails, capture:** `Log.txt` (search `ex22:`, `avionics:`, `[testbench]`, `[xplm-oxide]`), the test bench's `results.json`, and screenshots of steps 2, 4, 6 and 11.


### Run 1 (2026-12-13): results

X-Plane 12.4.4 on a Mac, Cessna 172 SP G1000.

- **Step 1:** 207 of 208 passed. `brightness_rheo_round_trips` failed: the GNS430 (not used by this aircraft) read `0` after setting `0.25`. The wrapper passes the value through, so X-Plane doesn't keep an unused built-in device's own setting, as the header says it does. **Fixed in the test:** it now round-trips on a device the aircraft uses (and restores it), and logs what an unused one reads back (`avionics: unused … brightness …`). The `brightness_rheo` docs note it. Other answers from the log:
  - Built-in handles are stable (no "different handle" line).
  - A second customization of the GNS430 is refused.
  - The draw test used `G1000PfdPilot`.
  - The test pop-up was shown at `(0, 140, 240, 0)`: the bottom-left corner of X-Plane's window.
  - The on-demand screen was drawn once in 10 frames unasked (its first draw).
- **Step 2:** pass (screenshot): red square and label at the PFD's bottom-left.
- **Step 3:** bezel clicks logged in texels (`1347, 276`); no `PFD screen click` line and no `TogglePfdPopup` in the log, so the PFD pop-up and screen clicks are **not yet checked**.
- **Step 4:** pass. While suppressed, the screen shows the bezel texture's dark screen area with the note; X-Plane doesn't keep its last picture.
- **Step 5:** pass: `in this aircraft true`, bus volts `0.89`, brightness `0.75`.
- **Step 6:** layout right (screenshot): corners the right way up, buttons, **Tap me**. The close and pop-out buttons are drawn over the bezel's top corners. **But the screen was grey, not dark blue:** close to the bezel's own grey. With the bezel gone (step 13), the cockpit showed through the screen's dark parts. So X-Plane appears to light the screen over the bezel rather than cover it. **Changed in `ex22`:** the bezel is black behind the screen. Check again: the screen should now be dark blue.
- **Step 7:** the count reached 3 (screenshots); the hand cursor and the wheel direction weren't reported. **Not yet checked.**
- **Step 8:** pass: the **Tap me** colours are as described.
- **Step 9:** no right-click lines in the log. **Not yet checked** (or failed).
- **Step 10:** pass: keys typed after taking focus appear ("dddaawwwww"); focus loss logged.
- **Step 11:** the pop-out works (screenshot: its own OS window, drawn the same). Hiding and showing it was done with **Device: show or hide the pop-up**, and **Device: log its state** wasn't used, so whether it comes back into X-Plane is **not yet checked**.
- **Step 12:** pass: `in VR: false`. X-Plane logs `E/VR: Warning: a plugin tried to put a window into VR mode when VR is disabled.`
- **Step 13:** the PFD mark disappeared, but the device's pop-up stayed as a "ghost": its last screen picture, no bezel, not responding. Cause: `ex22` creates the device in `plugin_start` and drops it in `plugin_stop`, so a disabled plugin still owns it; X-Plane just stops calling its callbacks. No crash. **Changed in `ex22` (your choice, 2026-12-13):** the PFD customization and the device are now made in `plugin_enable` and dropped in `plugin_disable` (logged as `ex22: enabled` / `ex22: disabled; …`); the font and menu stay in `plugin_start`.

### Re-run (run 2)

Reinstall both plugins, same setup. Only these steps:

- **Step 1**, or just the `avionics` group: 0 failed. Note the `avionics: unused … brightness …` line.
- **Step 3:** use the menu item **PFD: show or hide the pop-up**; click a softkey and the screen.
- **Step 6:** the screen is now dark blue (screenshot).
- **Step 7:** as written; note the hand cursor and the wheel direction.
- **Step 9:** as written; the right-click lines.
- **Step 11:** as written, using the two **Device: back into X-Plane** items and **Device: log its state**.
- **Step 13:** disabling closes the pop-up and gives the PFD back (`ex22: disabled; …`); enabling brings both back (`ex22: enabled`).

### Run 2 (2026-12-13): results

- **Step 1:** pass, 208 of 208. An unused GNS430 reads `0` after setting `0.25` (it was `0`), so X-Plane 12.4.4 doesn't keep an unused built-in device's own brightness.
- **Step 3:** pass. The PFD pop-up opens from the menu; screen clicks (e.g. `616, 357`) and bezel clicks (e.g. `1372, 269`) are logged in texels.
- **Step 6:** pass (screenshot): the screen is dark blue on the black area of the bezel. So the screen is lit over the bezel: a device's bezel should be dark behind the screen.
- **Step 7:** the cursor is a hand over the buttons (pass). The wheel direction **isn't checked yet**.
- **Step 9:** pass: red `17, 11`, white `305, 223` (and blue `16, 227`, green `312, 12`). Each corner was logged 4 times at the same position because it was right-clicked several times (confirmed), so one line per press.
- **Step 11:** pass: popped out, the device reports `popped out true` with OS geometry `Some(67, 448, 427, 128)`. Its boxel geometry is all zeros while popped out. **Hiding and showing brings it back** (`popped out … false`). Setting the geometry didn't, but `ex22` had set it to that all-zero rectangle; **fixed:** it now uses a fixed rectangle inside X-Plane's window. The docs now say how to bring a device back and that `geometry` is all zeros while popped out (`set_popup_visible` had said the pop-up stays popped out, which was wrong).
- **Step 13:** pass: `disabled` / `enabled` logged twice, no ghost.

Left for run 3: step 7's wheel direction and step 11's **Device: back into X-Plane (set its geometry)** with the fixed rectangle.

### Run 3 (2026-12-13): results

- **Step 7:** pass: scrolling up (wheel top away from you) increases the counter.
- **Step 11:** setting the geometry to `(100, 420, 460, 100)` leaves the device popped out (three tries, including after reloading the plugin); hiding and showing still brings it back. `XPLMSetAvionicsGeometry` only places the pop-up inside X-Plane, so this is X-Plane's behaviour. **Changed:** the **set its geometry** item is gone from `ex22`; the `set_geometry` docs say it doesn't bring a device back.

Every step of the checklist for chunks 1 to 3 has now passed.
