# The rest of the window API, key sniffers and hot keys

From the task list in [TODO.md](../TODO.md) ("Finish the window API"). Everything in `XPLMDisplay.h` that isn't wrapped yet, except browser (CEF) windows, which are [plan 28](../TODO.md) (decided 2026-12-10), and the avionics API (a later plan).

**Status: approved 2026-12-10 (decisions all as recommended). Chunks 1–4 built 2026-12-10; waiting for the [in-sim checklist](#in-sim-checklist).**

## What's missing

From `PROGRESS.md` (XPLMDisplay), checked against the code on 2026-12-10:

- **Window placement:** `XPLMWindowIsPoppedOut`, `XPLMWindowIsInVR`, `XPLMGetWindowGeometryOS` / `XPLMSetWindowGeometryOS` (popped-out windows, OS pixels), `XPLMGetWindowGeometryVR` / `XPLMSetWindowGeometryVR` (size in VR, boxels).
- **Window behaviour:** `XPLMSetWindowGravity` (how the edges follow X-Plane's window when it's resized), `XPLMSetWindowResizingLimits` (minimum and maximum size).
- **Screen:** `XPLMGetScreenSize` (main X-Plane window, pixels), `XPLMGetAllMonitorBoundsGlobal` (boxels, full-screen X-Plane monitors only) and `XPLMGetAllMonitorBoundsOS` (pixels, every monitor), with their callback types.
- **Key sniffers:** `XPLMKeySniffer_f`, `XPLMRegisterKeySniffer`, `XPLMUnregisterKeySniffer`.
- **Hot keys:** `XPLMHotKey_f`, `XPLMHotKeyID`, `XPLMRegisterHotKey`, `XPLMUnregisterHotKey`, `XPLMCountHotKeys`, `XPLMGetNthHotKey`, `XPLMGetHotKeyInfo`, `XPLMSetHotKeyCombination`.

**Not wrapped (marked ❌ in `PROGRESS.md`, with the reason):**

- `XPLMCreateWindow` and `XPLMGetMouseLocation`: legacy (pre-XPLM300 windows; the header says to use `XPLMCreateWindowEx` and `XPLMGetMouseLocationGlobal`, both wrapped).
- `XPLMGetWindowRefCon` / `XPLMSetWindowRefCon`: the crate uses a window's refcon for its callbacks, so setting it would break them. Closures capture what they need instead.

**SDK levels:** all of these are XPLM 3.0 or older, so they need no feature of their own. The new `WindowRef` methods are behind `xplm440` only because windows are (`Window::create` needs the 4.4 `XPLMCreateWindow_t`). The screen queries, key sniffers and hot keys work on any X-Plane 12.

## Design

### Window placement and behaviour (`WindowRef` methods)

- `is_popped_out() -> bool`, `is_in_vr() -> bool`.
- `geometry_os() -> Option<Rect>` and `set_geometry_os(rect) -> Result<(), WindowError>`: `None` / an error when the window isn't popped out. The header leaves that check to the caller ("you are responsible for ensuring…"), so the wrapper does it.
- `vr_size() -> Option<(i32, i32)>` and `set_vr_size(width, height) -> Result<(), WindowError>`: the same, for VR.
- `set_gravity(WindowGravity)`: `WindowGravity { left, top, right, bottom: f32 }`, each 0.0 (follow the left or bottom edge) to 1.0 (follow the right or top edge). Constants for the common cases: `WindowGravity::TOP_LEFT` (X-Plane's default, `(0, 1, 0, 1)`), `TOP_RIGHT`, `CENTRED`, and `TOP_FULL_WIDTH` (the header's example, `(0, 1, 1, 1)`). Values outside 0–1 are clamped, and NaN is refused (`WindowError::InvalidGravity`).
- `set_resizing_limits(min: (i32, i32), max: (i32, i32)) -> Result<(), WindowError>`: refused if a minimum is bigger than its maximum or a value is negative.
- New `WindowError` variants (decision 2): `NotPoppedOut`, `NotInVr`, `InvalidGravity`, `InvalidLimits`.

### Screen and monitors (free functions)

- `get_screen_size() -> (i32, i32)`: the main X-Plane window in pixels (not deprecated, but the docs point to `get_screen_bounds_global` for multi-monitor setups).
- `monitors_global() -> Vec<Monitor>` and `monitors_os() -> Vec<Monitor>`: `Monitor { index: i32, bounds: Rect }`. The SDK calls back synchronously once per monitor; the trampoline pushes into a `Vec` passed as the refcon (inside `catch_panic`). The index is the one `set_positioning_mode` takes.
- The units differ: `monitors_global` is boxels in X-Plane's desktop, `monitors_os` and `geometry_os` are OS pixels. See decision 1.

### Key sniffers (`KeySniffer`)

- `KeySniffer::register(order: SniffOrder, callback: impl FnMut(SniffedKey) -> SniffResult + 'static) -> Result<KeySniffer, KeyError>`. `SniffOrder::AfterWindows` (the header: "you should ALMOST ALWAYS sniff … after the window system") or `BeforeWindows`.
- `SniffedKey { key: u8, flags: KeyFlags, virtual_key: Option<VirtualKey> }` (decision 3), converted the same way as `KeyEvent` (the existing `c_char_to_u8` and `VirtualKey::from_event_byte`; the header warns that the vkey arrives as a signed `char`).
- `SniffResult::{PassOn, Consume}`, like `CommandHandlerResult`, so nobody has to remember that the SDK's `1` means "pass on".
- The closure lives in a boxed `RefCell` used as the refcon. Dropping the `KeySniffer` unregisters it (same function, order and refcon, as the header requires) and frees the closure with `utils::free_callback_state`. Not `Send`. The trampoline runs the closure in `catch_panic`; a panic or a re-entrant call passes the key on.

### Hot keys (`HotKey`, `HotKeyRef`)

- `HotKey::register(virtual_key: VirtualKey, flags: KeyFlags, description: &str, callback: impl FnMut() + 'static) -> Result<HotKey, KeyError>`: `KeyError::DescriptionContainsNul`, `DescriptionTooLong` (the SDK's `XPLMGetHotKeyInfo` buffer is 512 bytes, so at most 511), `RegisterFailed` (a null ID). Dropping it unregisters the hot key and frees the closure. Needs `VirtualKey::as_event_byte() -> u8` (the reverse of `from_event_byte`; no `as`).
- `HotKey` derefs to `HotKeyRef`, a copyable handle that works for **any plugin's** hot key:
  - `all_hot_keys() -> Vec<HotKeyRef>` (`XPLMCountHotKeys` + `XPLMGetNthHotKey`).
  - `HotKeyRef::info() -> Result<HotKeyInfo, KeyError>`: `HotKeyInfo { virtual_key: Option<VirtualKey>, flags: KeyFlags, description: String, plugin: XPLMPluginID }` (`utils::c_buf_to_string` for the description).
  - `HotKeyRef::set_combination(virtual_key, flags) -> Result<(), KeyError>`: the header allows remapping another plugin's hot key.
  - **Checked, like `WidgetRef`:** another plugin can unregister its hot key at any time, and X-Plane has no "is this a hot key" call. So each `HotKeyRef` method first checks the ID is still in X-Plane's list (count + nth, a handful of calls) and returns `KeyError::HotKeyGone` if not, instead of passing a stale pointer to X-Plane.
- `KeyError` is a new error type for sniffers and hot keys, `#[non_exhaustive]`.

### Where it goes

All in `src/wrappers/xplmwrap_display.rs` (one module per header). The file is about 1000 lines and would grow by about 600. If that's too long, the key sniffers and hot keys can move to a private submodule (`xplmwrap_display/keys.rs`), re-exported from `xplmwrap_display`; the public paths don't change.

## Decisions (made 2026-12-10)

1. **OS pixel rectangles:** reuse `Rect` for `geometry_os` and `monitors_os` (and say in the docs which unit each function uses), or add an `OsRect` type so pixels and boxels can't be mixed up? **Decided: reuse `Rect`.** The SDK uses the same four ints for both, and the method names already say `_os`.
2. **New `WindowError` variants:** adding variants to `WindowError`, which isn't `#[non_exhaustive]`, is a breaking change for anyone who `match`es on it. Add them and mark it `#[non_exhaustive]` now (breaking once, then never again), or return `bool` / `Option` instead of errors from the new setters? **Decided: add them and mark it `#[non_exhaustive]`** (0.1.0, and `match`ing on window errors is rare).
3. **The sniffed key's type:** a new `SniffedKey` (the key, flags and vkey), or reuse `KeyEvent` (its `losing_focus` would always be `false`)? **Decided: `SniffedKey`**, so there's no field that's meaningless.

## Testing

- **Unit tests** (no X-Plane): `WindowGravity` clamping and NaN, resizing-limit checks, `VirtualKey::as_event_byte` round-trips with `from_event_byte` for every key, the description length check, `SniffResult` to the SDK's int.
- **Test bench** (`tests/display.rs`; restores everything it changes):
  - `screen_size_is_positive`; `monitors_global_are_inside_the_screen_bounds`; `monitors_os_are_not_empty`.
  - `window_is_not_popped_out_or_in_vr` (a new window); `geometry_os_of_a_floating_window_is_none`; `set_geometry_os_refuses_a_floating_window`.
  - `pop_out_and_back` (async: `set_positioning_mode(PopOut)`, wait a frame, `is_popped_out`, `geometry_os` is `Some`, back to `Free`).
  - `gravity_and_resizing_limits_are_accepted`; `invalid_resizing_limits_are_refused`.
  - `hot_key_registers_and_is_listed` (registers one with an unusual combination, finds it in `all_hot_keys`, checks `info()`, remaps it, drops it, checks it's gone and its old `HotKeyRef` gives `HotKeyGone`).
  - `key_sniffer_registers_and_unregisters` (X-Plane can't be made to type a key from a test, so the callback itself is checked in-sim).
- **Example `ex21_windows`:** a window with menu items to pop it out and back, centre it on each monitor (listed in the log with both coordinate systems), move it to VR when VR is on, toggle "stick to the top, full width" gravity, and set resizing limits. A hot key (Shift+F8, remappable in X-Plane's keyboard settings) shows and hides it. A menu item turns on a key sniffer that logs keys for 10 seconds without consuming them.
- **In-sim checklist** at the end: pop out and back, monitors listed, gravity seen when resizing X-Plane's window, the limits stop a resize, the hot key toggles the window and shows up (with its description) in X-Plane's keyboard settings, remapping it there still works, the sniffer logs keys typed into X-Plane and into a focused text field (before/after windows). VR only if a headset is available.

## Chunks

1. **Done 2026-12-10.** **Window placement and behaviour:** the `WindowRef` methods, `WindowGravity`, the `WindowError` changes (decision 2), unit tests, test bench tests, `PROGRESS.md`.
2. **Done 2026-12-10.** **Screen and monitors:** `get_screen_size`, `monitors_global`, `monitors_os`, `Monitor`, test bench tests, `PROGRESS.md` (including the ❌ rows for the legacy calls and the refcon).
3. **Done 2026-12-10.** **Key sniffers and hot keys:** `KeySniffer`, `HotKey`, `HotKeyRef`, `all_hot_keys`, `KeyError`, `VirtualKey::as_event_byte`, unit and test bench tests, `PROGRESS.md`.
4. **Done 2026-12-10.** **`ex21_windows`**, module docs, README examples list, the in-sim checklist.

## As built

Chunk 1 (`src/wrappers/xplmwrap_display.rs`):

- **`WindowRef`:** `is_popped_out`, `is_in_vr`, `geometry_os` / `set_geometry_os` (OS pixels; `None` / `NotPoppedOut` unless popped out), `vr_size` / `set_vr_size` (`None` / `NotInVr` unless in VR), `set_gravity`, `set_resizing_limits`. All behind `xplm440`, like the rest of `WindowRef`.
- **`WindowGravity`:** public `f32` fields, `new`, the four presets, `Default` (`TOP_LEFT`). `set_gravity` clamps to 0–1 and refuses NaN.
- **`WindowError`:** now `#[non_exhaustive]` (breaking), with `NotPoppedOut`, `NotInVr`, `InvalidGravity`, `InvalidLimits`. Nothing in the repository matched on it exhaustively.
- Module docs: which functions use OS pixels instead of boxels.
- **Unit tests (4):** gravity clamping, NaN refused, the default gravity, the resizing-limit checks.
- **Test bench (7, group `display`):** `new_window_is_not_popped_out_or_in_vr`, `geometry_os_of_a_floating_window_is_none`, `set_geometry_os_refuses_a_floating_window`, `vr_size_refuses_a_window_outside_vr`, `window_pops_out_and_back` (async, 5 s: pops a visible window out, checks and re-sets its OS geometry, puts it back; a window briefly appears on screen), `gravity_and_resizing_limits_are_accepted` (X-Plane has no getters, so only that the calls are accepted and don't move the window), `invalid_gravity_and_limits_are_refused`.

Chunk 2 (`src/wrappers/xplmwrap_display.rs`):

- **`get_screen_size() -> (i32, i32)`**, **`Monitor { index, bounds }`**, **`monitors_global()`** and **`monitors_os()`**. Not feature-gated (XPLM 3.0). One trampoline, `receive_monitor`, serves both SDK calls (their callback types have the same signature); it pushes into the `Vec` passed as the refcon, inside `catch_panic`.
- `PROGRESS.md`: the five rows ticked; `XPLMCreateWindow`, `XPLMGetMouseLocation` and the two window refcon calls marked ❌ with the reason.
- **Test bench (3, group `display`):** `screen_size_is_positive`; `monitors_global_are_inside_the_screen_bounds` (passes when empty, i.e. X-Plane in a window); `monitors_os_are_listed` (at least one, none empty, every full-screen monitor's index is in the OS list). Both monitor tests log the lists, for the in-sim run.

Chunk 3 (`src/wrappers/xplmwrap_display/keys.rs`, a private submodule re-exported from `xplmwrap_display`, so the public paths are as planned):

- **`KeySniffer`** (`register(SniffOrder, closure)`, unregisters and frees on drop), **`SniffOrder`**, **`SniffResult`** (`PassOn` / `Consume`), **`SniffedKey`** (decision 3). A panic or a re-entrant call passes the key on.
- **`HotKey`** (`register(virtual_key, flags, description, closure)`, unregisters and frees on drop; derefs to `HotKeyRef`), **`HotKeyRef`** (`as_raw`, `is_registered`, `info`, `set_combination`; each checks the hot key is still in X-Plane's list), **`HotKeyInfo`**, **`all_hot_keys()`**, **`KeyError`** (`#[non_exhaustive]`).
- **`VirtualKey::as_event_byte()`** in `xplmwrap_defs` (the reverse of `from_event_byte`; no `as`).
- `c_char_to_u8` in `xplmwrap_display` is no longer behind `xplm440` (the sniffers use it, and they aren't gated).
- **Unit tests (5):** `SniffResult` and `SniffOrder` match the SDK's ints, the description checks, every virtual key survives the C `char`, every virtual key fits in a byte.
- **Test bench (3, group `display`):** `hot_key_registers_and_is_listed` (Control+Option+Shift+F12: listed, `info` matches, remapped to F11, gone after drop with `HotKeyGone`), `invalid_hot_key_descriptions_are_refused`, `key_sniffer_registers_and_unregisters` (both orders; the callback itself is checked in-sim).

Chunk 4:

- **`examples/ex21_windows.rs`** (`required-features = ["xplm440"]`): a blue window, **Plugins → Windows Example** (show/hide, pop out, back in, resize a popped-out window to 600 x 400 OS pixels, centre on the next monitor, VR, log window and monitors, four gravities, resizing limits, log all hot keys, log keys after/before windows, stop), and the Shift+F8 hot key. The hot key's closure captures a copy of the `WindowRef`; `plugin_stop` drops the hot key before the window.
- The header doesn't say which way Y grows in OS pixels, so the resize keeps the window's own orientation (bottom on the same side of top as now). The log line shows both rectangles: the in-sim run answers it.
- README examples table and the `xplm440` list; the module docs of `xplmwrap_display` point to the example.

## In-sim checklist

1. **Intended behaviour:**
   - The 13 new `display` test bench tests pass.
   - A window pops out into its own OS window and comes back; its OS geometry can be read and set only while popped out.
   - Monitors are listed in both coordinate systems with matching indexes.
   - Gravity changes how the window follows X-Plane's window when that's resized; resizing limits stop a drag.
   - The hot key toggles the window, is listed with its description in X-Plane's keyboard settings, and still works after being remapped there.
   - A key sniffer logs keys and passes them on; after windows it doesn't see keys typed into a focused text field, before windows it does.
   - Refused: OS resize of a window that isn't popped out (a log line, nothing moves).
2. **Setup:** `cargo xtask install ex0_testbench --global` and `cargo xtask install ex21_windows --global`. Any aircraft, any flight. X-Plane in a window for steps 1–7; step 8 needs X-Plane full screen; step 10 needs a VR headset (skip if none).
3. **Steps:**
   1. Test bench → **Run all tests**. Expected: 0 failed, including the 13 new `display` tests. During `window_pops_out_and_back`, a small window briefly appears outside X-Plane. In `Log.txt`: `display: popped-out window at …` and the two monitor lists.
   2. The blue **Windows Example** window is open at start-up. Press **Shift+F8** twice. Expected: it hides, then shows.
   3. **Log all hot keys.** Expected: a line with `SHIFT` + `Some(F8)` and `"Windows Example: show or hide the window"`, and the plugin's ID. Open X-Plane's **Settings → Keyboard**, search for "Windows Example". Expected: the hot key is listed there. Remap it to another key, close settings, press the new key. Expected: the window toggles. **Log all hot keys** again. Expected: the new key. (Remap it back afterwards.)
   4. **Pop out.** Expected: the window moves into its own OS window. **Log the window and the monitors.** Expected: `popped out true` and a `(OS pixels)` window line. **Popped out: make it 600 x 400.** Expected: the OS window becomes 600 x 400 with its top-left corner in place (note whether it grew down or up; the log shows both rectangles). **Back into X-Plane.** Expected: back inside X-Plane, `popped out false` when logged.
   5. With the window inside X-Plane, **Popped out: make it 600 x 400.** Expected: `ex21: not popped out: the window isn't popped out`, nothing moves.
   6. **Gravity: top right**, then resize X-Plane's own window (drag its corner). Expected: the blue window keeps its distance from X-Plane's right edge. **Gravity: top, full width**, resize again. Expected: the window gets wider and narrower with X-Plane's window. **Gravity: top left** restores the default.
   7. **Resizing limits: 200 x 100 to 600 x 400**, then drag the blue window's corner. Expected: it can't be made smaller than 200 x 100 or larger than 600 x 400.
   8. Full screen (one or more monitors): **Log the window and the monitors**, then **Centre on the next monitor** a few times. Expected: the full-screen monitors are listed in boxels and in OS pixels with the same indexes, and the window centres on each in turn. (In a window, the full-screen list is empty and the window centres on the main monitor.)
   9. **Log keys (after windows)**, type a few keys in the sim, then click into a text field that takes keyboard focus and type: the search box in **Settings → Keyboard**, and (if installed) `ex19_widgets`' text field, a plugin window. Note which of the two the sniffer sees. Expected: `ex21: key …` lines for the sim keys but not for the text field; X-Plane's own shortcuts still work. **Log keys (before windows)** and repeat. Expected: lines for both. **Stop logging keys.** Expected: no more lines.
   10. VR only: **Move to VR.** Expected: `in VR: true`, the window in the headset; **Log the window and the monitors** shows a `VR size` line. Without a headset: `in VR: false`, nothing moves.
4. **If a step fails, capture:** `Log.txt` (search `ex21:`, `display:`, `[testbench]`, `[xplm-oxide]`), the test bench's `results.json`, and a screenshot for steps 4, 6 and 7.
