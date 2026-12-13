# The avionics API

From the task list in [TODO.md](../TODO.md) ("Avionics API"). The AVIONICS API section of `XPLMDisplay.h`, drawn with Panel Graphics only, plus `XPLMAvionicsSetTouchEventHandler` from `XPLMPanelGraphics.h`, the last Panel Graphics call left.

**Status: in progress.** Approved 2026-12-13 (decisions all as recommended); chunks 1 and 2 built 2026-12-13.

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
3. **`ex22_avionics`** (without the object), the module docs (`xplmwrap_display`, `xplmwrap_panel_graphics`), the README examples list, and the in-sim checklist.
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

Notes for chunk 3: the SDK has no call to bring a popped-out pop-up back into X-Plane; check in-sim whether `set_geometry`, or hiding and showing it, does. Check that a created device's screen isn't cleared between draws (the header says so for OpenGL), and what `window_with_chrome` looks like.

