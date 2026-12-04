# Widgets: X-Plane's native UI toolkit

From the task list in [TODO.md](../../TODO.md) ("Do `xplmwrap_widgets` API").

**Status: done.** Approved 2026-12-01 (see [Decisions](#decisions-2026-12-01)); chunks 1–4 built; in-sim checklist passed 2026-12-04 (run 2, after the fixes from run 1).

## Why wrap widgets when we have Dear ImGui

- **Every X-Plane 12 can show widgets.** Our `imgui` feature needs X-Plane 12.4.4 (its renderer uses the 4.4 draw calls), so a plugin with a UI on 12.0–12.4.3 has only widgets.
- **They come with X-Plane:** no C++ toolchain, nothing added to the binary. Dear ImGui is compiled from C++ source and makes plugins much bigger.
- **They look like X-Plane's own dialogs,** and many existing plugins use them, so people porting a plugin to Rust will look for them.
- **They can pop out and go into VR:** `XPGetWidgetUnderlyingWindow` hands a widget window to the modern window API (our `WindowRef`).

Against: about 50 functions in 5 headers, dozens of message and property numbers, and behaviour driven by C callbacks that get raw widget IDs. So this plan wraps a **useful subset**, safely, and leaves the rest.

## What the SDK has (all XPLM 2.x or older, so no feature gates)

| Header | Contents | This plan |
|---|---|---|
| `XPWidgetDefs.h` | Message numbers (`xpMsg_*`), property numbers (`xpProperty_*`), dispatch modes, the callback type `XPWidgetFunc_t` | The ones the wrapped widgets use, as `raw_enum!`s |
| `XPWidgets.h` | 28 functions: create and destroy, parent and children, show and hide, geometry, descriptor (the text), properties, keyboard focus, sending messages, adding callbacks, the underlying window | All but `XPCreateCustomWidget`, `XPGetWidgetClassFunc` and `XPGetWidgetForLocation` |
| `XPStandardWidgets.h` | 8 classes: main window, sub-window, button (push, check box, radio), text field, scroll bar (and slider), caption, general graphics, progress bar; their properties and messages | All but general graphics |
| `XPWidgetUtils.h` | 6 helpers: bulk creation from a table, fixed layout, dragging, select-if-needed, defocus | `XPUFixedLayout`, `XPUMoveWidgetBy`, `XPUDefocusKeyboard` |
| `XPUIGraphics.h` | 7 functions that draw X-Plane's UI elements (for custom widgets) | Left out |

Left out, with the reason recorded in `PROGRESS.md`: custom widget classes and `XPUIGraphics` (they need raw drawing; Panel Graphics or Dear ImGui do it better), `XPUCreateWidgets` (the builders replace it), `XPUSelectIfNeeded` and `XPUDragWidget` (niche), and the general graphics class (a fixed set of icons; static decoration). Any can be added later.

Included from `XPWidgetUtils.h`: `XPUFixedLayout` (a window keeps its children in place when resized, which matters once it's popped out), `XPUMoveWidgetBy`, and `XPUDefocusKeyboard` (give keyboard focus back to X-Plane), as methods on `WidgetRef` / builder options. They're in `xplmwrap_widget_utils.rs`, one module per header.

## Design

### Modules

One per header, as `AGENTS.md` asks: `xplmwrap_widget_defs.rs` (messages, properties), `xplmwrap_widgets.rs` (the core: handles, geometry, properties, callbacks), `xplmwrap_standard_widgets.rs` (the classes, builders and typed events), `xplmwrap_widget_utils.rs` (the three utilities). All re-exported at the crate root and in `prelude`.

### Handles (decision 1)

A widget ID is a raw pointer, and X-Plane destroys a widget's children when it destroys the widget, so a handle can outlive its widget. Using a destroyed widget's ID crashes X-Plane. The proposal:

- **`Widget`** owns a **root** widget (one created without a parent, e.g. a main window). Dropping it destroys the widget and all its children (`XPDestroyWidget(id, 1)`).
- **`WidgetRef`** is a `Copy` handle to any widget, root or child, for the plugin to keep. **Every call checks the widget is still alive first** and returns `WidgetError::Destroyed` (or `None`) if it isn't, rather than passing X-Plane a dead ID.
- The check: the crate adds its own callback to every widget it creates (`XPAddWidgetCallback`), which sees `xpMsg_Destroy`. A thread-local registry maps each live ID to a generation number; a `WidgetRef` holds both, so an ID X-Plane reuses after a destroy doesn't make an old handle valid again.
- Not `Send` (main thread only), like the other handles.

### Building widgets

Builders, one per class, so a widget is created with its class's properties in one expression:

```rust
let window = MainWindow::new("Fuel planner", Rect::new(100, 600, 400, 300))
    .close_box(true)
    .create()?;                       // Widget (owning, a root)
let name = TextField::new(window.as_ref(), Rect::new(…)).max_chars(20).create()?;   // WidgetRef
let go = Button::push(window.as_ref(), Rect::new(…), "Plan").create()?;             // WidgetRef
```

Geometry uses the crate's existing `Rect` (global boxels, as the widget API does). Common operations on `WidgetRef`: `show`/`hide`/`is_visible`, `geometry`/`set_geometry`, `descriptor`/`set_descriptor` (the text), `is_enabled`/`set_enabled`, `parent`, `children`, `bring_to_front`, `take_keyboard_focus`, and `underlying_window()` (for pop-out and VR). Class-specific ones on typed wrappers or via properties: a button's state, a text field's selection and password mode, a scroll bar's range and position, a progress bar's range and position, a caption's lit state.

### Events (decision 2)

The standard widgets report what happened by sending a message **up the widget tree** (a button press goes to its parent window), so plugins handle events on the window. The proposal:

- **Typed events:** `window.on_event(|event, window| …)` with `WidgetEvent::PushButtonPressed(button)`, `ButtonStateChanged { button, on }`, `TextFieldChanged(field)`, `ScrollBarMoved(bar)`, `CloseBoxPushed`, and `Other(message)`. The closure returns whether it handled the event (`Handled` / `NotHandled`), as X-Plane needs.
- **Raw access** for anything else: `on_message(|message, param1, param2, widget| …)`, with the message as a `raw_enum!` and the params as X-Plane sends them.
- Closures live in the same thread-local registry, freed when the widget is destroyed. Each call runs in `catch_panic`. A closure that destroys its own widget (e.g. "Close" dropping the window) is handled: the state is freed after the closure returns, the way `free_callback_state` does it.
- `with_state` callers: a plugin-method helper (`on_event_plugin_fn::<MyPlugin>`) like the other modules' `*_plugin_*` helpers, with the same `StateError::Busy` rules.

### Example: `ex19_widgets` (decision 3)

A small "flight notes" dialog from a menu item, showing each wrapped class once: a main window with a close box, a caption, a text field, a check box, two radio buttons, a slider driving a progress bar, a push button that logs the form's values, and a **Pop out** button that moves it into its own OS window (the underlying window's positioning mode). Teaching comments, as the other examples.

### Testing

- **Unit tests:** the registry (generations, a reused ID doesn't revive a handle, state freed on destroy), message and property round trips, event decoding from raw messages.
- **Test bench** (group `widgets`): create and destroy a window with children; geometry, descriptor, property and visibility round trips; a child's `WidgetRef` reports `Destroyed` after its root is dropped; **events without clicks**, by sending the standard messages with `XPSendMessageToWidget` (a push button press reaches the window's closure; a panicking closure is caught; a closure that drops its own window is handled).
- **In-sim checklist** (clicks, typing and looks can't be simulated): `ex19`'s dialog by hand, including pop-out, and VR if available.

### Chunks

1. `xplmwrap_widget_defs` (messages, properties) and the core of `xplmwrap_widgets`: `Widget`, `WidgetRef`, the registry, common operations; unit tests.
2. `xplmwrap_standard_widgets`: builders, class operations, typed events; `xplmwrap_widget_utils`; unit tests.
3. Test bench tests (`widgets` group); `docs/testbench.md`.
4. `ex19_widgets`; README, `PROGRESS.md`; in-sim checklist.

Each chunk: the full checks from `AGENTS.md`.

## As built

Chunk 1 (`xplmwrap_widget_defs`, the core of `xplmwrap_widgets`, and `WidgetClass`):

- **`xplmwrap_widget_defs.rs`:** `WidgetMessage` (the 21 core messages, each documented with its parameters), `DispatchMode`, `WidgetProperty` (the 8 core properties), `WIDGET_MESSAGE_USER_START`, `WIDGET_PROPERTY_USER_START`, `RawWidgetMessage` (number and two params; `known()`), `MessageHandled`. The mouse, key and geometry-change structs aren't wrapped.
- **`xplmwrap_standard_widgets.rs`** has only `WidgetClass` so far (the 7 classes; not general graphics), needed to create widgets. Chunk 2 adds the rest.
- **`xplmwrap_widgets.rs`:**
  - **The registry:** a thread-local map from widget address to its generation, whether it's a root, and its closure. The crate adds its callback (`widget_trampoline`, in `catch_panic`) to every widget it creates; on `Destroy` the widget is forgotten.
  - **`Widget`** owns a root (`create_root`); dropping it calls `XPDestroyWidget(id, 1)` if the widget is still alive. It derefs to `WidgetRef`, and `handle()` copies one out. (The plan's sketch used `as_ref()`; `Deref` matches `Window` → `WindowRef`.)
  - **`WidgetRef`** (`Copy`): every method checks the registry (address *and* generation) first and returns `WidgetError::Destroyed`, without calling X-Plane, for a destroyed widget. Methods: `create_child`, `place_within` (refuses a root: `WidgetError::IsRoot`), `on_message`, `show`/`hide`/`is_visible`, `geometry`/`set_geometry`/`exposed_geometry`, `descriptor`/`set_descriptor`, `property`/`set_property` and `*_raw`, `is_enabled`/`set_enabled`, `parent`/`root`/`children` (only widgets this plugin created), `bring_to_front`/`is_in_front`, `take_keyboard_focus`/`lose_keyboard_focus`/`has_keyboard_focus`, `send_message`, `underlying_window` (feature `xplm440`, as `WindowRef` is), `is_alive`, `as_raw`. Free function `widget_with_keyboard_focus`.
  - **Closures:** one per widget (`on_message` replaces it). Shared (`Rc`) so one that's running survives its widget being destroyed or itself being replaced; freed when the widget is destroyed, after it has seen `Destroy`. A message X-Plane sends from inside a running closure, to the same widget, is passed on as not handled. `Destroy` is never reported handled, so X-Plane's own class callback still gets it.
  - **`XPPlaceWidgetWithin`** is wrapped (`place_within`); while writing it I first left it out, then added it with the root check the SDK needs, so the plan's scope holds.
- `WindowRef::from_raw` (`pub(crate)`) added to `xplmwrap_display`, for `underlying_window`.
- **Unit tests (15):** the four enums' round trips, `known()`, `MessageHandled`; and with fake IDs (no X-Plane calls): alive until destroyed, a destroyed handle refuses before calling X-Plane, a reused address doesn't revive an old handle, messages reach the closure, the closure sees `Destroy` but never claims it, destroying frees the closure, a message from inside the closure is passed on, a root can't be placed in a parent, an unknown widget isn't handled.
- `PROGRESS.md`: tables for `XPWidgetDefs` and `XPWidgets`; the header list updated.
- **Not yet checked in X-Plane:** everything that calls it (chunk 3's test bench), including whether destroying a window from inside its own callback is safe.
- **Lint overrides:** none.

Chunk 2 (`xplmwrap_standard_widgets`, `xplmwrap_widget_utils`):

- **Style enums** (`raw_enum!`): `MainWindowStyle`, `SubWindowStyle`, `ButtonType` (`CheckOrRadio` for the shared check box / radio look), `ButtonBehavior`, `TextFieldStyle`, `ScrollBarStyle`.
- **Builders:** `MainWindow` (`style`, `close_box`, `hidden`; `create()` → owning `Widget`), and `SubWindow`, `Button` (`push`, `check_box`, `radio`, `new`; `checked`), `TextField` (`text`, `style`, `password`, `max_characters`), `ScrollBar` (`slider`, `position`, `page_amount`), `Caption` (`lit`), `ProgressBar` (`position`), each with `create(&parent)` → `WidgetRef`. `&Widget` coerces to `&WidgetRef`, so `create(&window)` works.
- **Class operations on `WidgetRef`:** `is_checked`/`set_checked`, `scroll_position`/`set_scroll_position`, `scroll_range`/`set_scroll_range`, `progress_position`/`set_progress_position`, `progress_range`/`set_progress_range`, `text_selection`/`set_text_selection`. Property values are `i32` (`isize` is 64-bit on every X-Plane platform).
- **Events:** `WidgetEvent` (`PushButtonPressed`, `ButtonStateChanged { checked }`, `TextFieldChanged`, `ScrollBarMoved`, `CloseButtonPushed`, `Other(raw)`), decoded from parameter 1 by looking the widget up in the registry (an unknown or destroyed widget stays `Other`). `WidgetRef::on_event` shares the widget's one closure with `on_message` (setting either replaces the other). `on_event_plugin_fn::<T>` reaches the plugin struct, passing the event on as not handled if the plugin is busy, and logging that unless it's an `Other` (drawing and mouse-over messages come many times a second).
- **`xplmwrap_widget_utils`:** `WidgetRef::move_by` (`XPUMoveWidgetBy`), `keep_children_in_place` (adds `XPUFixedLayout` as a widget callback), `defocus_keyboard_on_click(Option<bool>)` (a flag in the registry; the crate's trampoline calls `XPUDefocusKeyboard` first, as the SDK says it must be called from the widget's own function). Plus `give_keyboard_focus_to_xplane()` in `xplmwrap_widgets`. The module has only methods, so it isn't glob re-exported.
- The fake-ID test helper moved to `xplmwrap_widgets::test_support`, shared by both modules' tests.
- **Unit tests (5 more, 20 in all):** the style enums' round trips; the button shortcuts' look and behaviour; standard messages decode to events; an unknown widget's event stays raw; core messages are `Other`.
- `PROGRESS.md`: tables for `XPStandardWidgets` and `XPWidgetUtils`.
- **Lint overrides:** none.

Chunk 3 (test bench group `widgets`, `examples/ex0_testbench/tests/widgets.rs`; 19 tests, all synchronous):

- Every window is created hidden, except in `visibility_follows_show_and_hide` (shown for a moment).
- **Structure:** a window and children (children, parent, root); dropping the window makes the window's and a child's handles `Destroyed`, refused without calling X-Plane.
- **Round trips:** descriptor (and a NUL refused), geometry, `move_by` (children move too), properties (a plugin's own, `Hilited`), enabled, visibility, the standard classes' properties (check box, slider range and position, progress bar, text selection).
- **Tree changes:** `place_within` moves a caption between sub-windows and out of the tree (and back, so it's destroyed with the window); a root is refused (`IsRoot`).
- **Messages and events, without clicks:** a user message reaches `on_message` (handled, and a second one not); `xpMsg_PushButtonPressed` and `xpMsg_ButtonStateChanged` sent up the chain from a button, as the widgets do, reach the window's `on_event` as `PushButtonPressed` / `ButtonStateChanged { checked: true }`.
- **Safety:** a panicking closure is caught (the message reported not handled; the closure works again afterwards); a "Close" closure drops its own window from inside X-Plane's dispatch, and both handles are then dead.
- **Utilities:** `keep_children_in_place` (`XPUFixedLayout`): the window moved 10 right and 20 down, and its caption followed. `underlying_window` returns a window with `XPLM_USE_NATIVE_WIDGET_WINDOWS` turned on for the test (restored in `Drop`).
- **Unknown until the run:** whether X-Plane copes with a window destroyed from inside its own callback (`closure_can_drop_its_own_window`), and whether `XPUFixedLayout` moves the children straight away.
- **Lint overrides:** one, test bench: `#[expect(clippy::panic_in_result_fn, reason = "the test checks a panicking widget closure is caught")]` on `panicking_widget_closure_is_caught` (an `assert!` in its closure panics on purpose).
- `docs/testbench.md`: the `widgets` row.

Chunk 4 (`examples/ex19_widgets.rs`):

- **Plugins → Widgets Example → Show flight notes** creates the dialog the first time, then shows it and brings it to the front. The close box hides it. Steps are logged with `widgets:`.
- **Controls:** a "Notes:" caption and text field (60 characters at most), a "Night flight" check box, "VFR" / "IFR" radio buttons (the closure turns the other off), a "Fuel:" slider (0–100, page 10) driving a caption ("50%") and a progress bar, **Log notes** (writes the form to `Log.txt`) and **Pop out**.
- **One `on_event` closure on the window**, capturing a `Copy` struct of the controls' handles, not the plugin struct (so it never meets `StateError::Busy`).
- `XPLM_USE_NATIVE_WIDGET_WINDOWS` is turned on in `plugin_start`, before any widget, so **Pop out** can use `underlying_window` → `set_positioning_mode(PopOut)`. `keep_children_in_place` on the window, for when the popped-out window is resized; `defocus_keyboard_on_click(Some(false))` on the window, so clicking its background ends typing.
- `Cargo.toml`: `required-features = ["xplm440"]` (for `WindowRef`). `check_xplane_version.py` says the built plugin imports only XPLM 4.0 functions (X-Plane 12.04): the feature is the crate's gate on `WindowRef`, not something the example's calls need.
- README: the examples table, and the list of examples that need `xplm440`.
- **Lint overrides:** none.

## In-sim checklist

Run once, after chunk 4. It also covers chunk 3's test bench group.

1. **Intended behaviour:**
   - Every test passes, including the 19 `widgets` tests (one window flashes up for a moment); exactly one `panic in widget message callback` in `Log.txt`, and X-Plane doesn't crash in `closure_can_drop_its_own_window`.
   - The dialog looks like X-Plane's own; each control works; events reach the window's closure; the radio buttons act as a group; the slider moves the caption and the bar; the close box hides the window and the menu brings it back; **Pop out** moves it into its own OS window, where resizing keeps the controls in place; clicking the background ends typing.
2. **Setup:**
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex19_widgets
   ```
   Start a flight.
3. **Steps** (`Log.txt` lines start `widgets:`):
   1. Test bench → **Run all tests**. Expected: 0 failed, 0 panics; one `panic in widget message callback` line; no crash.
   2. **Plugins → Widgets Example → Show flight notes**. Expected: a "Flight notes" window near the lower left, with every control listed above and `widgets: created the dialog` in the log. "VFR" is on, the slider is at half, the caption says `50%`, the bar is half full.
   3. Click in the notes field and type `test notes`. Expected: the text appears, and X-Plane doesn't react to the keys. Click the window's grey background, then press a key X-Plane uses (e.g. `b` for brakes). Expected: the field stops taking keys, and X-Plane responds.
   4. Tick **Night flight**; click **IFR**, then **VFR**. Expected: the check box toggles; only one of VFR / IFR is ever on.
   5. Drag the slider, and click beside its thumb. Expected: the caption and the bar follow (a click beside the thumb moves it by 10).
   6. Click **Log notes**. Expected: `widgets: notes "test notes", night flight true, VFR, fuel NN%` with what's shown.
   7. Click a close box. Expected: the window hides. **Show flight notes** again. Expected: it comes back as you left it.
   8. Click **Pop out**. Expected: `widgets: popped out`, and the window moves into its own OS window. Resize that window. Expected: the controls stay in place relative to the **bottom left** (`XPUFixedLayout`; a taller window gains space above them). Click the close box, then **Show flight notes**. Expected: `widgets: brought the window back inside X-Plane`; the window is inside X-Plane at its first size, centred on the screen, and its title bar can be dragged.
   9. Disable and re-enable the plugin in **Plugin Admin** (or **Reload plugins** from the test bench). Expected: no crash; the dialog is gone until **Show flight notes**.
4. **If a step fails, capture:** `Log.txt` (search for `widgets:`, `[testbench]`, `[xplm-oxide]`), the test bench's `results.json`, and a screenshot of the dialog.

## In-sim run 1 (2026-12-02)

- **Test bench: 163 passed, 1 failed.** Every `widgets` test passed but `descriptor_round_trips`: a text field created with `"first"` read back `""`. The window's own descriptor read back fine in the same test.
  - Passed, and worth noting: `closure_can_drop_its_own_window` (X-Plane copes with a window destroyed from inside its own callback); `children_keep_their_place_when_the_window_moves` (`XPUFixedLayout` moves the children straight away); `underlying_window_exists_with_native_widget_windows`; one `panic in widget message callback`, as expected.
- **Cause (most likely):** `TextField::create` set its properties after creating the field with its text, including `xpProperty_MaxCharacters = 0` (the builder's default, "unlimited" in the header). X-Plane's text field seems to trim its text to the new limit when the property changes.
- **Fix:** `TextField::create` creates the field empty, sets its properties, sets the text **last**, and doesn't set the limit at all when it's 0. New test bench test `text_field_keeps_its_text_with_a_limit` (text `"short"`, limit 10, password mode): if it passes and `descriptor_round_trips` passes too, the fix holds; the cause (limit 0 vs. another property) is then confirmed only if a later check isolates it, so it isn't added to `sdk-discrepancies.md` yet.
- `ex19`: `widgets: created the dialog` and `widgets: popped out` in the log. The rest of the manual steps: see the user's report.

## In-sim run 2 (2026-12-04)

- **Re-run after the step 8 fixes: everything passed** (the test bench, including `children_keep_their_place_from_the_bottom_left`, and every `ex19` step, including reopening after a pop-out).

- **Test bench: all passed,** including `descriptor_round_trips` and `text_field_keeps_its_text_with_a_limit`: the `TextField` fix holds.
- **`ex19` steps 1–7 and 9 passed.**
- **Step 8, layout:** the controls kept their place relative to the window's **bottom left**, not its top left as the checklist said. That's what `XPUFixedLayout` does; the header doesn't say which corner. Decision (2026-12-04): keep wrapping `XPUFixedLayout` as it is and correct the docs. `keep_children_in_place`'s docs and `ex19`'s comments now say bottom left; new test bench test `children_keep_their_place_from_the_bottom_left`; [SDK discrepancy 16](../../sdk-discrepancies.md#16-xpufixedlayout-keeps-the-bottom-left).
- **Step 8, reopening:** after **Pop out**, the close box and **Show flight notes**, the window came back inside X-Plane but at the popped-out (taller) size, pinned to the top of the screen, with its title bar under X-Plane's menu bar, so it couldn't be dragged. Fix in `ex19`: the closure records that the window was popped out; **Show flight notes** then sets the native window's positioning mode back to `Free` and puts the window back at its first size, centred on `get_screen_bounds_global()` (the whole X-Plane desktop, so on several monitors it centres across them).

## Decisions (2026-12-01)

1. **Handles:** checked. An owning `Widget` for roots, and a `Copy` `WidgetRef` whose every call checks the registry (ID and generation) and returns `Destroyed` rather than crash.
2. **Events:** typed `WidgetEvent`s through `on_event`, plus raw messages through `on_message`.
3. **Example:** the "flight notes" dialog.
4. **Scope:** the core API and the standard widgets (not general graphics), plus `XPUFixedLayout`, `XPUMoveWidgetBy` and `XPUDefocusKeyboard`. Custom widgets, `XPUIGraphics`, the other utilities and the general graphics class are left out for now.
