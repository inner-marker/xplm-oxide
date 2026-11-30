# Finish `xplmwrap_defs`: virtual keys, key codes, key flags

From the task list in [TODO.md](../../TODO.md) ("Complete `xplmwrap_defs` API").

**Status: approved 2026-11-27 (see [Decisions](#decisions)); chunks 1–3 done. In-sim checklist passed 2026-11-27 after one fix (Cmd shortcuts) and one corrected expectation (Tab); see below.**

## What `XPLMDefs.h` has, and what Rust needs

| SDK section | Today | Needed |
| --- | --- | --- |
| DLL macros (`XPLM_API`, `PLUGIN_API`) | — | Nothing (C only) |
| `XPLMPluginID`, `XPLM_NO_PLUGIN_ID`, `XPLM_PLUGIN_XPLANE` | Type alias and constants | Keep: public functions use them. A `PluginId` newtype would be nicer, but it touches about 30 places and every plugin-messaging call; **not in this plan**. |
| `kXPLM_Version` | `XPLM_VERSION: i32` (440) | Question 4 |
| `XPLMKeyFlags` | `KeyFlags` bitflags; also the `XPLMKeyFlags` alias, raw constants `XPLM_KEY_SHIFT`, `_OPTION`, `_CONTROL`, `_UP`, `_DOWN`, `_CAPS_LOCK`, and `key_flags_from_raw` / `key_flags_to_raw` | `KeyFlags` is the API. The raw constants and the two functions repeat it (`KeyFlags::from` / `XPLMKeyFlags::from` do the same). **`XPLM_KEY_UP` / `XPLM_KEY_DOWN` are a trap:** ours are the key-phase flags (16, 8); in the C SDK the same names are the arrow-key codes (30, 31). Question 3. |
| `XPLMCursorStatus`, `XPLMMouseStatus` | `CursorStatus`, `MouseStatus` enums | Done |
| `XPLMFixedString150_t` | — | Nothing here: only `XPLMGetMETARForAirport` (weather) uses it, and that wrapper can return a `String`. |
| ASCII control key codes (`XPLM_KEY_RETURN` … `XPLM_KEY_DECIMAL`) | `ASCII_*: i32` | **Wrong type:** `KeyEvent::key` is a `u8`, so `event.key == ASCII_RETURN` doesn't compile. `ASCII_0` … `ASCII_9` and `ASCII_DECIMAL` are just `b'0'` … `b'9'` and `b'.'`. Question 2. |
| Virtual key codes (`XPLM_VK_*`, 111 of them) | — | **The real gap.** `KeyEvent::virtual_key` is a raw `u8` with no Rust names; users (and the ImGui backend, `src/imgui/platform.rs`) reach into `xplm_oxide_sys`. Question 1. |

Nothing outside `xplmwrap_defs.rs` uses the `ASCII_*` constants, the raw key-flag constants, the two functions or `XPLM_VERSION` (checked with `rg`).

## Plan

**1. `VirtualKey`** (`raw_enum!`, raw type `u32` as in the bindings, so no casts), all 111 keys, each with a one-line doc. Naming per question 1.

- `KeyEvent` gets the typed key per question 1.
- `VirtualKey::description(self) -> Option<String>` wraps `XPLMGetVirtualKeyDescription` (XPLMUtilities, not wrapped yet): the key's name as the user's keyboard shows it, `None` for an empty or null result. Small, and it's the SDK's only other use of virtual keys. (Hot keys and key sniffers in XPLMDisplay also take virtual keys; wrapping them is separate work, and will use `VirtualKey`.)
- The ImGui backend's `imgui_key` matches on `VirtualKey` instead of `xplm_oxide_sys` constants.

**2. ASCII control codes** per question 2.

**3. Key flags** per question 3. `XPLMKeyFlags` (the raw type alias) stays: it's the raw type of `KeyFlags`.

**4. `XPLM_VERSION`** per question 4.

**Docs:** module docs for `xplmwrap_defs` (the key-flags example uses the removed functions today; it becomes a `KeyEvent` example), `KeyEvent`'s field docs, `PROGRESS.md` (Defs section: virtual keys ✅, ASCII codes; `XPLMGetVirtualKeyDescription` ✅), the README if it mentions any of them (it doesn't today).

**Tests:**

- Unit: every `VirtualKey` round-trips through `as_raw` / `from_raw`; 111 variants; values outside the list are `None`; a few spot checks against the SDK values (`Tab` = 0x09, `NumpadEnter` = 0xBC). The ImGui `virtual_keys_map` test uses `VirtualKey`. The new `u8` ASCII constants equal the bindings' values.
- Test bench: `utilities::virtual_key_description_is_readable` (`VirtualKey::A` describes as something non-empty; logs a few descriptions).
- In-sim checklist: `ex11_imgui`'s text box still takes Tab, arrows, Backspace, Delete, Home/End, Enter and Ctrl+A/C/V/X/Z (the keys `imgui_key` maps), and the test bench passes.

## As built

Chunk 1:

- **`VirtualKey`** in `xplmwrap_defs` (`raw_enum!`, raw type `u32` as in the bindings): all 111 `XPLM_VK_*` codes, Rust-style names (`Backspace`, `PageUp`, `PageDown`, `PrintScreen`, `Digit0`…`Digit9`, `Numpad0`…`Numpad9`, `NumpadAdd`, `NumpadEnter`, `NumpadEqual`, `LeftBracket`/`RightBracket` for the SDK's `LBRACE`/`RBRACE`, `Backquote`, …). Each variant's doc names the SDK constant and its value. The enum's docs carry the header's notes (physical keys; no modifier keys; not interchangeable with Microsoft's codes).
- `VirtualKey::from_event_byte(u8)`: the key for the byte a key event delivers.
- **`KeyEvent::virtual_key`** is now `Option<VirtualKey>` (breaking); the window key trampoline converts.
- **ImGui backend:** `imgui_key` takes a `VirtualKey` and looks it up in a table (`IMGUI_KEYS`), instead of matching `xplm_oxide_sys` constants. A table, so the 90-odd unmapped keys need no catch-all `match` arm (`wildcard_enum_match_arm`). Same keys as before.
- Unit tests: `virtual_keys_round_trip` (111 keys), `virtual_keys_match_the_sdk_values` (spot checks, and gaps in the SDK's numbering are `None`); `virtual_keys_map` uses `VirtualKey`.
- No new lint overrides.

Chunk 2:

- **`VirtualKey::description() -> Option<String>`** (in `xplmwrap_utilities`, beside the other XPLMUtilities wrappers): wraps `XPLMGetVirtualKeyDescription`. `None` for a null or empty result; the string is copied. Every key code fits in a byte (the largest is 0xBD), converted to the SDK's `char` without `as`. `unsafe` blocks have `// SAFETY:` comments.
- Test bench: `utilities::virtual_key_description_is_readable` checks `A`, `Digit1`, `F1`, `PageUp` and `NumpadEnter` have descriptions, and logs them (`[testbench] virtual key … describes as …`), since the names depend on the platform and keyboard.
- `PROGRESS.md`: Virtual Keys and `XPLMGetVirtualKeyDescription` ✅.
- No new lint overrides.

Chunk 3:

- **ASCII codes:** `ASCII_RETURN`, `_ESCAPE`, `_TAB`, `_BACKSPACE`, `_LEFT`, `_RIGHT`, `_UP`, `_DOWN` are `u8` (breaking), so they compare with `KeyEvent::key`. Written as literals: the bindings' `u32` can't become a `u8` in a `const` without `as` or a panic; `ascii_codes_match_the_sdk_values` checks each against the SDK. `ASCII_0` … `ASCII_9` and `ASCII_DECIMAL` are removed (breaking).
- **Removed (breaking):** `XPLM_KEY_SHIFT`, `_OPTION`, `_CONTROL`, `_UP`, `_DOWN`, `_CAPS_LOCK`, `key_flags_from_raw`, `key_flags_to_raw`. `XPLMKeyFlags` stays (the raw type, with `From` both ways); `XPLM_VERSION` stays.
- **Module docs:** a `no_run` example reading a `KeyEvent` (flags, `VirtualKey`, an `ASCII_*` code), replacing the example that used the removed functions. Its function is behind `#[cfg(feature = "xplm440")]`, as `KeyEvent` is.
- `PROGRESS.md`: XPLMDefs ticked; the Defs section says what's wrapped and why the rest isn't.
- No new lint overrides.

## First in-sim run (2026-11-27)

**Reported:** in the test bench's Filter box, Command-key shortcuts (Cmd+A/C/V/X/Z) do nothing, and Tab does nothing.

**Not a regression from this plan:** chunk 1 changed only how the backend looks keys up (the same keys map to the same `ImGui` keys, unit tested); the modifier code is unchanged. No earlier in-sim run checked shortcuts or Tab.

**Shortcuts, cause found in Dear ImGui's source** (`imgui.cpp`, `ImGuiIO::AddKeyEvent`, Dear ImGui 1.93.1 in `dear-imgui-sys` 0.21.0): with `io.ConfigMacOSXBehaviors` (on by default on macOS), `ImGui` swaps `ModCtrl` ↔ `ModSuper` in every key event, and its shortcuts check Ctrl after the swap. The backend sent X-Plane's one `CONTROL` flag as `ModCtrl`, which `ImGui` turned into Super, so no shortcut could match, whichever physical key X-Plane reports as Control.

- **Fix:** `platform::modifiers(flags, mac_behaviors)` sends the flag as `ModSuper` when `io.config_macosx_behaviors()` is on (so `ImGui` swaps it to its shortcut key), `ModCtrl` otherwise. Both call sites (key events, and the per-frame polled modifiers) pass the setting. Test first: `control_is_the_shortcut_key_with_mac_behaviors` (didn't compile against the old signature, then passed).
- **Still unknown:** which physical key X-Plane reports as `CONTROL` on macOS. The SDK says "the control flag is mapped to the control flag on Macintosh … Generally X-Plane uses the control key and not the command key". So the shortcuts may need **Control**+C rather than Cmd+C; the second run checks both.

**Tab, cause not found yet.** Tab is in the key table (unit tested), and `ImGui` moves focus on Tab when Ctrl isn't held. Either X-Plane doesn't deliver Tab to the window, or it arrives but isn't acted on.

- **Diagnostic:** the test bench toolbar now shows **last key**: the last of the editing and shortcut keys that `ImGui` saw pressed, with the modifiers it saw (after its swap, so "Ctrl+" is the shortcut key), e.g. `last key: Ctrl+C`. If pressing Tab never shows `Tab`, X-Plane isn't delivering it.

## Second in-sim run (2026-11-27)

- **Shortcuts:** Cmd+A/C/V/X/Z all work, so on macOS X-Plane reports Command as its control flag (despite the SDK header's wording), and the fix above was the whole story.
- **Tab:** **last key** shows `Tab`, so X-Plane delivers it and `ImGui` sees it, but the cursor stays in the Filter box. **Not a bug:** Dear `ImGui`'s rule (`imgui.cpp`, `NavProcessItemForTabbingRequest`) is that without `ImGuiConfigFlags_NavEnableKeyboard`, Tab moves only between *inputable* items (text fields, sliders, drags). The test bench window has one text field, so Tab wraps around to it. The checklist's expectation was wrong.
- **Decided (asked):** document it, no code change. `ImguiWindow`'s docs now list the keys, say Tab reaches only text fields, sliders and drags, and show turning on keyboard navigation with `ImguiConfig::setup`. The checklist step is corrected below.
- Everything else in the checklist passed.

## In-sim checklist

Run once, after chunk 3. **Passed 2026-11-27** (second run, after the shortcut fix; step 5 corrected).

1. **Intended behaviour:**
   - Every test passes, including `utilities::virtual_key_description_is_readable`, which logs X-Plane's names for five keys.
   - The ImGui backend passes the same keys as before (it now goes through `VirtualKey`): text editing, navigation and shortcuts work in an ImGui text box.
2. **Setup:**
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex14_shared_data
   python3 scripts/install_plugin.py ex11_imgui
   ```
   Start any flight.
3. **Steps** (expected result after each):
   1. Plugins → XPLM Oxide Test Bench → **Run all tests**. Expected: 0 failed and 0 panics. `Log.txt` has five `[testbench] virtual key … describes as Some("…")` lines; copy them into your report.
   2. Open the test bench's ImGui window (**Show/hide Test Bench**), click in the **Filter** box and type `menus`. Expected: the tree shows only the `menus` tests.
   3. In the Filter box: **Left** / **Right** arrows move the cursor; **Home** / **End** jump to the start and end; **Backspace** and **Delete** remove characters. Expected: each does what it says, and the toolbar's **last key** shows each key.
   4. Shortcuts: try **Control+A**, then **Control+C**, **Backspace**, **Control+V**, **Control+Z**. Then the same with **Cmd** instead of Control. Expected: one of the two sets selects, copies, pastes and undoes, and **last key** shows `Ctrl+A` etc. for it. Note what **last key** shows for each set.
   5. **Tab**: **last key** shows `Tab`; the cursor stays in the box (it's the window's only text field, and Tab only moves between text fields, sliders and drags). **Escape** clears focus. No crash.
   6. Plugins → ImGui Example: in its window, use the slider and button. Expected: they work as before.
4. **If a step fails, capture:** `Log.txt` (search for `[testbench]`), the test bench's `results.json`, and which key did what.

## Chunks

1. `VirtualKey`, `KeyEvent`'s typed key, the ImGui backend, unit tests.
2. `VirtualKey::description` and its test bench test.
3. ASCII codes, key flags, `XPLM_VERSION`; module docs, `PROGRESS.md`; in-sim checklist.

## Decisions

Answered 2026-11-27:

1. **`VirtualKey` names:** Rust-style, for what the key is (`PageUp`, `Backspace`, `NumpadEnter`, `Digit0`, …); each variant's doc names the SDK constant.
2. **`KeyEvent`:** the field becomes `virtual_key: Option<VirtualKey>` (breaking; `None` for a code the SDK doesn't define).
3. **ASCII codes:** `ASCII_RETURN`, `_ESCAPE`, `_TAB`, `_BACKSPACE`, `_LEFT`, `_RIGHT`, `_UP`, `_DOWN` become `u8`; `ASCII_0` … `ASCII_9` and `ASCII_DECIMAL` are removed (breaking).
4. **Key flags:** the raw `XPLM_KEY_*` flag constants and `key_flags_from_raw` / `key_flags_to_raw` are removed (breaking). `XPLM_VERSION` stays as it is.
