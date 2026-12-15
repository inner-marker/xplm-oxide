# Test bench plan (`ex0_testbench`)

`cargo test` can only cover pure-Rust logic. Anything that calls XPLM needs a running X-Plane. `examples/ex0_testbench` is an in-sim test bench plugin that runs runtime tests against the real wrappers, and will eventually show results in a Dear ImGui window.

Every phase ends with something that can be installed and run in X-Plane:

```sh
python3 scripts/install_plugin.py ex0_testbench
```

## Status

| Phase | Scope | Status |
| --- | --- | --- |
| 1 | Harness + synchronous tests, results in `Log.txt` | ✅ Done |
| 2 | Multi-frame tests, result files, manual runs only | ✅ Done |
| 3 | Window + Panel Graphics wrappers, native results window | ✅ Done |
| 4 | Dear ImGui UI (library `imgui` feature + test bench UI) | ✅ Done |
| 5 | Coverage and docs | ✅ Done (needs an in-sim run; instance and weather tests wait for those wrappers) |

---

## Design rules (apply to every phase)

- **Test runs are always started manually.** For now that's the Plugins menu; from Phase 4, the GUI. Nothing runs tests automatically: no run on airport load, no auto-run marker files, no unattended "launch X-Plane, run, quit" mode. Load a flight first, then start a run, since most tests need an aircraft, scenery and nav data.
- **Never reach the runner through `plugin_state()`.** `#[xplm_plugin]` (`crates/xplm-oxide-macro/src/lib.rs`) keeps the plugin in a global, non-reentrant `std::sync::Mutex`. Tests often trigger X-Plane callbacks synchronously (e.g. `Command::once` → command handler). If both the test and the callback lock `plugin_state()`, the mutex deadlocks. So:
  - the runner and its results live in a `thread_local!` (`harness.rs`);
  - the flight loop uses `FlightLoop::create(phase, closure)`, not `create_plugin_fn`;
  - menu and window handlers only *queue* work, and the flight loop runs it;
  - the plugin struct only owns handles (menu, flight loop, window).
- **Tests can never unwind into X-Plane.** Each test (and each async `start`, `poll` and cleanup `Drop`) runs inside `std::panic::catch_unwind`, with a temporary panic hook that captures the message and location.
- **One test action per flight-loop tick.** A sync test runs, an async test starts, or the async test in progress is polled. A slow test never stalls a frame, and a crash is easy to pin to the test that caused it.
- **Lints apply to examples.** `[lints.clippy]` in `Cargo.toml` covers the test bench too. Use the `check!` / `check_eq!` / `check_ok!` macros, which return `Err` instead of panicking.
- **Tests that change the sim put it back.** Save the original state in the test and restore it in `Drop`, so it's restored on timeout or panic too.
- **Only use read-only sim datarefs to test write rejection.** Check `DataRefs.txt`: many datarefs that look read-only (e.g. `sim/time/total_running_time_sec`) are writable, and a test would actually change the sim.

### Lessons from the first in-sim run

Phase 1's first run found four real wrapper bugs that `cargo test` could not:
- path getters returned NUL-padded buffers;
- array dataref `get(start, count)` returned the wrong length.

It also found two wrong assumptions in the tests: the X-Plane version encoding (12.4.4 reports `12441`), and which datarefs are writable. **When a test fails, check the test's assumption as carefully as the wrapper.**

---

## Phase 1 — Harness + synchronous tests ✅

Implemented in `examples/ex0_testbench/`:
- `main.rs` — the plugin.
  - Menu **Plugins → XPLM Oxide Test Bench → Run all tests**.
  - Phase 1 also auto-ran once on `XPLM_MSG_AIRPORT_LOADED`; Phase 2 removed that, so the menu is the only way to start a run.
  - Enables `XPLM_USE_NATIVE_PATHS`.
- `harness.rs` — `TestCase`, `TestResult`, the `check!`-style macros, and the runner.
  - Logs `[testbench] PASS/FAIL/PANIC group::name (ms)`, then a summary line.
- `tests/` — one module per wrapper area (plugin, utilities, data_access, navigation, scenery, camera). Each has a `cases()` list, collected by `tests::registry()`.

Supporting changes:
- the `[[example]]` entry with `path = "examples/ex0_testbench/main.rs"`;
- `install_plugin.py` recognises `examples/<name>/main.rs`.

---

## Phase 2 — Multi-frame tests, result files, manual runs only ✅

**Goal:** test things that take time, save each run's results to a file, and make every run manual.

Implemented in `examples/ex0_testbench/`:
- **No auto-run.** The airport-load trigger is gone from `main.rs`. **Plugins → XPLM Oxide Test Bench → Run all tests** is the only way to start a run.
- **Async tests** (`harness.rs`). A test is either `TestKind::Sync(fn() -> TestResult)` or:
  ```rust
  TestKind::Async {
      start: fn() -> Result<Box<dyn AsyncTest>, String>,
      timeout: Duration,
  }

  pub trait AsyncTest {
      /// Called once per tick until it returns `Ready`.
      fn poll(&mut self) -> Poll<TestResult>;
      /// What the test is still waiting for, added to the timeout message.
      fn progress(&self) -> Option<String> { None }
  }
  ```
  `start` returns a boxed state struct, so each test keeps typed state, and cleanup goes in that struct's `Drop`, so it runs however the test ends. The runner polls once per tick; past the timeout the test fails with `timed out after N s: <progress>`. An async test's duration is wall-clock time from `start` to the end. In a module's `cases!` list, an async test is written `name async(timeout_secs)`.
- **Async tests so far:**
  - `processing::flight_loop_fires_after_delay`: a `FlightLoop` scheduled for 0.5 s fires no earlier than 0.45 s.
  - `navigation::fms_plan_loads_and_resolves` and `navigation::fms_plan_round_trips`: load a KSEA → KPDX plan, poll until both entries' `nav_ref`s resolve, then check the entries and the `get_fms_flight_plan` text. `FmsPlanGuard` saves the aircraft's plan and restores it afterwards. The plan's `CYCLE` is read from `Custom Data/cycle_info.txt`, never hard-coded.
  - `utilities::battery_toggle_changes_dataref`: `sim/electrical/battery_1_toggle` changes `sim/cockpit2/electrical/battery_on[0]` on a later frame; the test toggles it back and waits for the original value.
  - `reload_this_plugin` is excluded: it would kill the run, so it stays manual-only.
- **Result files** (`report.rs`), written at the end of every run to `<X-Plane>/Output/xplm-oxide-testbench/` and overwritten each time:
  - `results.json`: start time (ISO-8601 UTC), X-Plane and XPLM versions, run duration, pass and fail counts, and per-test group, name, status, duration and message. Written by hand (no serde or chrono).
  - `results.tap`: TAP 14, with a YAML block (message, status, duration) for each failure.

  The last log line of a run gives the folder.

**Run in X-Plane:**
1. Load a flight (the default C172 works: the FMS tests need a GPS or FMS, and the battery test needs the default battery switch).
2. Choose **Plugins → XPLM Oxide Test Bench → Run all tests**.
3. The run takes a second or two. Check the summary in `Log.txt` and the files in `Output/xplm-oxide-testbench/`.

Starting X-Plane on its own must not run anything.

### Lessons from the Phase 2 in-sim runs

- **Clear the FMS before loading a test plan.** X-Plane saves an empty flight plan as text it then refuses to load (a "no point of departure" alert). Restoring that text left the test plan loaded, so the next test passed on stale data. `FmsPlanGuard` now only saves a plan that has entries, and clears the pilot plan before loading and when restoring.
- **Known limitation: the active leg isn't restored.** The aircraft's flight plan comes back intact, but the GPS's active leg doesn't: on a Garmin 430 with the leg from waypoint 1 to 2 active, after a run the active leg runs from a non-existent waypoint 0 to waypoint 1. A fix would save `get_destination_fms_flight_plan_entry` in `FmsPlanGuard` and set it again with `set_destination_fms_flight_plan_entry` after reloading.
- **The battery test relies on the aircraft following the default command.** An aircraft with custom electrical logic may ignore `battery_1_toggle`; the test then times out with a progress message saying what it was waiting for.

---

## Phase 3 — Window + Panel Graphics wrappers, native results window ✅

**Goal:** add the windowing and drawing wrappers that ImGui needs, and show a simple native results window built with them.

Done in chunks. Each chunk passes clippy, tests and docs; there's one in-sim run at the end of the phase.

| Chunk | Scope | Status |
| --- | --- | --- |
| 1 | Display basics: `Rect`, window and mouse/cursor enums, screen bounds, mouse location, modifier keys, `KeyFlags::CAPS_LOCK` | ✅ Done |
| 2 | `Window` (create/destroy, callbacks with panic-safe trampolines, `WindowRef` methods) | ✅ Done |
| 3 | Panel Graphics primitives: `Color`, `Vertex`, `polygon`, `lines_with_width`, `TransformScope`, `ScissorScope` | ✅ Done |
| 4 | `Font` (faces, metrics, measure, draw) | ✅ Done |
| 5 | Native results window in the test bench, menu toggle | ✅ Done |
| 6 | Docs and wrap-up, in-sim run | ✅ Done |

**Coordinate origin (checked in-sim):** the header only says panel coordinates have Y increasing upward. The first in-sim run showed that inside a window's draw callback they are **global desktop boxels**: (0, 0) is the bottom-left of the desktop, not of the window. The results window's content was drawn at the bottom-left of the screen, apart from its frame. `TransformScope::window_local(window)` now moves the origin to the window's bottom-left corner, and the results window and `window_draws_primitives` start their draws with it. Y-up was confirmed: the text was upright, with the header on top. (`XPLMDrawCalls` is documented separately as window-local, top-left; that's Phase 4.)

Implemented:
- **`src/wrappers/xplmwrap_display.rs`:**
  - `Rect` (left, top, right, bottom in global boxels; checked `width` / `height`, `is_empty`, `contains`).
  - Enums `WindowLayer`, `WindowDecoration` and `WindowPositioningMode`.
  - `get_screen_bounds_global()`, `get_mouse_location_global()`, `get_modifier_keys() -> KeyFlags`, `release_keyboard_focus()`.
  - `Window::create(&WindowOptions, WindowCallbacks) -> Result<Window, WindowError>`. The content type is `WindowOptions::content_type` (`WindowContentType`, Panel Graphics by default; added later in [03-imgui-drawing.md](03-imgui-drawing.md) chunk 5). `Drop` destroys the window.
  - `WindowCallbacks::new(draw)` plus `on_mouse_click`, `on_right_click`, `on_cursor`, `on_mouse_wheel` (`MouseWheel`) and `on_key` (`KeyEvent`). Only the callbacks you add are registered, so other events pass through.
  - Every trampoline catches panics (logged; the event counts as not handled) and skips re-entrant calls. Dropping a `Window` inside its own callback leaks the callbacks instead of freeing them while they run.
  - `WindowRef`, a copyable handle passed to callbacks (`Window` derefs to it): `geometry` / `set_geometry`, `is_visible` / `set_visible`, `set_title`, `set_positioning_mode`, `take_keyboard_focus`, `has_keyboard_focus`, `bring_to_front`, `is_in_front`.
- **`src/wrappers/xplmwrap_defs.rs`:** `KeyFlags::CAPS_LOCK`, and the `MouseStatus` and `CursorStatus` enums. They're defined in `XPLMDefs.h`, so they live here rather than in the display module.
- **`src/wrappers/xplmwrap_panel_graphics.rs`:**
  - `Color`: `from_rgba8`, consts, `rgba` (packed in Rust, unit-tested) and `make` (`XPLMMakeColor`).
  - `Vertex`, layout-checked against `XPLMVertex_t` and passed without copying.
  - `polygon` and `lines_with_width`, which check vertex counts first.
  - `TransformScope` (`translate`, `scale`, `rotate`; zero scale refused) and `ScissorScope::push(rect)`. A scissor is refused while a rotation is in effect, as the SDK requires.
  - `Font` (`new`, `add_face`, `metrics`, `measure`, `draw_string`) with `CharSet` and `Justification`.
  - `TransformScope::window_local(window)`: a transform scope translated to the window's bottom-left corner, for window-local drawing.
  - All refusals are `PanelGraphicsError` / `FontError` values, caught before X-Plane sees the call.
- **`src/wrappers/mod.rs`:** a private `raw_enum!` macro generates `as_raw`, `from_raw` and `ALL` for the new C enums.
- **Test bench:**
  - `tests/display.rs`: screen bounds, mouse location, modifier keys, and window create/destroy, geometry, visibility, title and draw callback.
  - `tests/panel_graphics.rs`: `Color` against `XPLMMakeColor`, font loading, a missing face, metrics and measuring. Also `window_draws_primitives`, a window whose first draw exercises every primitive, scope and text call.
  - `results_window.rs`: the results window, toggled from **Plugins → XPLM Oxide Test Bench → Show/hide results window**. It's kept in a `thread_local`, like the runner, so the menu handler never locks `plugin_state()`. It shows counts, the running test, rows with a marker and duration, and failure messages. It's clipped below the header and scrolls with the wheel. `harness::with_results` gives it read-only access to the run.

Unit tests (`cargo test`) cover the enums, `Rect`, colour packing and vertex-count checks.

**Run in X-Plane** (`python3 scripts/install_plugin.py ex0_testbench`, load a flight in the default C172):
1. **Run all tests**: all pass. One font error in `Log.txt` for `xplm-oxide-no-such-font.ttf` is expected (from `missing_font_face_is_an_error`); any other Panel Graphics error is not.
2. Two small windows flash near the top-left during the run. In the drawing one, the green triangle should point up, the red one should be clipped, and "xplm-oxide" should be upright.
3. **Show/hide results window** opens and closes the window. The frame's close button hides it too.
4. Before a run it says "No results yet"; during a run the counts, rows and "Running ..." line update live.
5. The content is inside the window frame (not at the bottom-left of the screen), with upright text and the header at the top.
6. Resizing keeps the header at the top and durations right-aligned; the wheel scrolls the list, which stays clipped and stops at both ends.
7. A failed test's message shows in red under its row (optional: temporarily break a test).
8. Carried over from Phase 2: a GPS flight plan of your own is back after the run; with no plan, the GPS is empty afterwards. (The active-leg bug in `docs/TODO.md` is known.)

### Lessons from the Phase 3 in-sim runs

- **Panel Graphics in a window's draw callback uses global desktop coordinates.** The first run drew the results window's content at the bottom-left of the screen, apart from its frame. Every window draw should start with `TransformScope::window_local(window)`. Y-up was confirmed.
- **Loading a font face costs about 16 ms** (`XPLMFontAddFace` with `DejaVuSans.ttf`). Load fonts once, e.g. at plugin start, never per frame. The results window does this.
- The two runs passed all 60 tests. The only `E/PLG` line was the expected one from `missing_font_face_is_an_error`. Scrolling, resizing, show/hide, and restoring the GPS flight plan all worked.
- The empty outlined rectangle seen near the top of the screen is X-Plane's own UI (shown when no USB joystick is connected), not the test bench.

---

## Phase 4 — Dear ImGui UI ✅

**Goal:** give xplm-oxide an ergonomic Dear ImGui integration, so plugin developers write only UI code, and use it for an interactive results window in the test bench.

**Decided 2026-10-23: the backend lives in the library, behind an optional `imgui` cargo feature.** Plugin developers shouldn't have to do the texture, rendering and input legwork themselves. With the feature on, a plugin writes:

```rust
let window = ImguiWindow::create(&WindowOptions::new("Hello", rect), |ui| {
    ui.text("Hello from Dear ImGui");
})?;
```

and xplm-oxide handles everything else (the IMGUI helpers from [03-imgui-drawing.md](03-imgui-drawing.md) underneath). Plugins that don't enable the feature don't build ImGui at all.

**The native results window stays** (decided in chunk 7, after the in-sim run). It's the working example of the Panel Graphics primitives, and a fallback that doesn't need the `imgui` feature's ImGui code. The ImGui window has its own menu item. (The original plan said "replace".)

Done in chunks. Each chunk passes clippy, tests and docs and ends with a report and a suggested commit; there's one in-sim run at the end of the phase.

| Chunk | Scope | Status |
| --- | --- | --- |
| 1 | `imgui` feature and dependency; texture store for ImGui's texture requests (unit-tested) | ✅ Done |
| 2 | Renderer and `ImguiWindow` (drawing only); a test bench "Hello" window and test | ✅ Done |
| 3 | Input in `ImguiWindow`: mouse, wheel, cursor, keyboard, keyboard focus | ✅ Done |
| 4 | Public API polish: context setup (fonts, style), docs, a standalone example plugin | ✅ Done |
| 5 | Test bench UI part 1: test tree by group, details pane, **Run all** | ✅ Done |
| 6 | Test bench UI part 2: **Run failed**, **Run selected**, filter, log tail, **Open results folder** | ✅ Done |
| 7 | Docs, wrap-up, in-sim run | ✅ Done |

- **Dependency (crate approved 2026-10-21; library placement approved 2026-10-23):** in `Cargo.toml`:

  ```toml
  [dependencies]
  dear-imgui-rs = { version = "=0.21.0", features = ["build-from-source"], optional = true }

  [features]
  imgui = ["dep:dear-imgui-rs"]
  ```

  The test bench requires it through its `[[example]]` entry's `required-features = ["imgui"]`, and `scripts/install_plugin.py` adds `--features` for whatever an example requires (decided in chunk 2). Plain `cargo build --examples` skips the test bench; CI's `--all-features` clippy and tests still cover it.
  - **Why this crate:** it's maintained and tracks current Dear ImGui (1.92.9, docking branch). `imgui` (imgui-rs) 0.12 hasn't been released since May 2024.
  - **Pinned exactly:** it's pre-1.0 and releases breaking changes often, so upgrades are deliberate. The library re-exports it as `xplm_oxide::imgui::dear_imgui`, so plugins use the same version without adding it themselves. Upgrading it is therefore a breaking change for xplm-oxide when the `imgui` feature is on.
  - **`build-from-source`:** always compiles the bundled Dear ImGui with `cc`, never a prebuilt library. It uses its own ready-made bindings, so no libclang is needed.
  - **Layout checked** in `dear-imgui-sys` 0.21.0: `ImDrawIdx` is 16-bit and `ImDrawVert` is `pos`, `uv`, `col: u32` (20 bytes), matching `XPLMMesh_t`.
  - **CI:** clippy runs with `--all-features`, so CI compiles Dear ImGui's C++ on all three platforms. Chunk 1 checks the build time and any CI changes needed, and runs `cargo deny` (licences: MIT or Apache-2.0).
- **What the backend has to do** (`dear-imgui-rs` 0.21, from its `examples/custom_renderer_headless.rs`). All of this is internal to `ImguiWindow`; plugin developers never see it.
  - Set `BackendFlags::RENDERER_HAS_TEXTURES | RENDERER_HAS_VTX_OFFSET` and create a `SynchronousRendererConsumer`.
  - Per frame:
    1. `prepare_frame`;
    2. `begin_frame` → build the UI (the plugin's closure) → `try_render(consumer)`, which gives a `PendingFrame` (`Context::render` panics on error, so it's never used);
    3. answer **every** texture request (`TextureOp::Create`, `Update`, `Destroy`) with one outcome;
    4. `reconcile_texture_feedback` → a `ReconciledFrame` whose `draw_data()` is drawn.
  - Texture formats are `RGBA32` or `Alpha8`. Alpha8 is expanded to white RGBA with that alpha, since `XPLMCreateTexture` only takes RGBA8.
  - `Update` changes rectangles of an existing texture. X-Plane can't update part of a texture, so the backend keeps a CPU copy of each texture's pixels, patches it, and re-creates the `Texture` (the SDK says per-frame create/destroy is safe).
  - Dropping the `ImguiWindow` resets ImGui's textures (`prepare_renderer_texture_reset`) and destroys the window.
- **Design rules:**
  - Everything lives in `src/imgui/`, compiled only with the feature, re-exported in the prelude under the same `cfg`. It isn't an SDK header, so it doesn't follow the `xplmwrap_<header>` naming.
  - The ImGui context, textures and input state are owned by the `ImguiWindow`'s callbacks, so plugins don't need `thread_local`s or `plugin_state()` for them.
  - The library never writes `imgui.ini` (`set_ini_filename(None)` by default; a plugin can opt in).
  - The test bench keeps its `ImguiWindow` in a `thread_local`, like the results window, so the menu handler can toggle it. Its UI never calls into the runner while holding `harness::with_results`: clicks are collected during the frame and applied at the start of the next.

---

### Chunk 1: feature, dependency and texture store

- `Cargo.toml`: the optional dependency and the `imgui` feature above, plus whatever the test bench needs to enable it.
  - Report the first build time, `cargo deny`, and any CI changes needed.
- **New `src/imgui/mod.rs`** (feature-gated) and **`src/imgui/textures.rs`**: a crate-private `TextureStore` keyed by ImGui's texture ID, holding each texture's CPU pixels (RGBA8) and its X-Plane `Texture`.
  - `create(format, width, height, row_pitch, pixels)`: copy tight rows, expand Alpha8.
  - `update(rects)`: patch the CPU copy, mark the texture dirty.
  - `destroy`.
  - Upload to X-Plane is a separate step (`Texture::from_rgba`), so everything else is pure.
- **Unit tests**, in the library, so `cargo test --workspace --all-features` runs them: Alpha8 expansion, tight-row copy with padded `row_pitch`, rect updates (in range, out of range, bad pitch).
  - `cargo test --workspace` without features skips them, so CI, `docs/sub-plans/02-ci.md` and AGENTS.md now use `cargo test --workspace --all-features` (approved 2026-10-23).

### Chunk 2: renderer and `ImguiWindow` (drawing) ✅

Done as planned, plus:
- **One active context at a time.** `dear-imgui-rs` allows only one active Dear ImGui context per thread. Each `ImguiWindow` keeps a `SuspendedContext` and activates it only for its frame (`try_with_active`), so several ImGui windows can coexist. `try_with_active` also closes a frame left open and re-raises a UI panic, which the window boundary catches.
- **No panicking calls:** `SuspendedContext::try_create`, `FrameToken::try_render` and `try_with_active` are used; the panicking `create` / `render` are not.
- **`ImguiWindow::frame_error()`** returns the first frame error (also logged once), so a plugin, or the test bench, can tell whether frames succeed.
- **Positions and clip rectangles** have `display_pos` subtracted (it's (0, 0) for a single window).

Planned details:

- **`src/imgui/renderer.rs`:**
  - handle the texture requests through `TextureStore`, with one feedback outcome each: `uploaded`, `destroyed`, `superseded`, or `retry` (for an update to a texture we don't know);
  - convert `draw_data()` to `Mesh` / `DrawCall`:
    - one `Mesh` per draw list, `DrawVert` copied to `MeshVertex` (`col.to_le_bytes()`);
    - one `DrawCall` per `DrawCmd::Elements`, with `clip_rect` minus `display_pos`;
  - draw inside `TransformScope::window_top_left`;
  - `RawCallback` commands aren't supported: checked up front with `draw_requirements()` and skipped with a logged warning.
- **`src/imgui/window.rs`:** `ImguiWindow::create(&WindowOptions, ui: impl FnMut(&Ui) + 'static) -> Result<ImguiWindow, ImguiError>`.
  - It wraps a Panel Graphics `Window` and owns the ImGui `Context`.
  - Each draw callback runs one ImGui frame, using the window size and the time since the last frame.
  - It derefs to `WindowRef` for visibility, geometry, etc.
  - `ImguiError`: window creation, ImGui renderer setup.
- **Test bench:**
  - menu item **Show/hide ImGui window**, showing a "Hello from Dear ImGui" `ImguiWindow`;
  - test `imgui_frame_renders async(3)`: a small visible `ImguiWindow` renders one frame, and the test checks the frame completed without errors.

### Chunk 3: input ✅

Done as planned, with these changes:
- **The mouse position is polled every frame** (`get_mouse_location_global`) instead of using the cursor callback: hover works anywhere over the window, and when the mouse leaves, `ImGui` is told there's no mouse, so highlights clear.
- **Clicks:** a press is consumed only when `io.want_capture_mouse()`; the drag and release after a consumed press are always consumed, so `ImGui` sees the whole click.
- **Keyboard focus** is taken after a frame in which `want_text_input()` is set (followed by `add_focus_event(true)`) and released (`release_keyboard_focus()`) when it clears.
- **The horizontal wheel's sign** is a guess (X-Plane positive = right, so it's negated for `ImGui`); to confirm in the sim.
- The test bench's `ImGui` window gained a button, checkbox, slider and text field for the in-sim input check.

Planned details:

- **`src/imgui/platform.rs`**, pure conversions, unit-tested:
  - X-Plane global boxels → ImGui window-local top-left: `(x - left, top - y)`;
  - `MouseStatus` → button down/up (a drag is a position update);
  - the wheel's `clicks` → `add_mouse_wheel_event` (vertical or horizontal);
  - X-Plane virtual keys (`XPLM_VK_*`) → `dear_imgui::Key` for Tab, the arrows, Home/End, Page Up/Down, Backspace, Delete, Enter, Escape, and the modifiers from `KeyFlags`;
  - printable characters → `add_input_character`.
- **`ImguiWindow` registers the window callbacks itself:**
  - `on_mouse_click`, `on_right_click`, `on_cursor` (hover updates the mouse position), `on_mouse_wheel` and `on_key`;
  - a click or wheel event is consumed only when `io.want_capture_mouse()` is set, otherwise it passes through to X-Plane;
  - `on_key` with `losing_focus` → `add_focus_event(false)`.
- **Keyboard focus:** after each frame, `take_keyboard_focus()` while `io.want_text_input()` is set, and `release_keyboard_focus()` when it clears, so X-Plane gets its keys back.

### Chunk 4: public API polish ✅

Done:
- **`ImguiConfig`** (`src/imgui/config.rs`), used with `ImguiWindow::create_with(&options, config, ui)` (`create` uses the defaults):
  - `fill_window(bool)`, default `true`: the UI runs inside a borderless `ImGui` window covering the X-Plane window;
  - `font(path, size)` and `xplane_font(size)` (X-Plane's `DejaVuSans.ttf`). Font loading errors, and a panic in `add_font`, become `ImguiError::Setup`;
  - `setup(|context| ..)` for style, colours, IO flags or an ini file. A panic there also becomes `ImguiError::Setup`.
- **`MainThread<T>`** (`src/main_thread.rs`, in the prelude). Found while writing `ex11_imgui`: `#[xplm_plugin]` needs the plugin struct to be `Send`, but `Window` and `ImguiWindow` aren't (raw pointers, `Rc`s), so they couldn't be kept in it as the docs said. `MainThread` is `Send`, gives access only on the thread that created it, and leaks rather than drops on any other thread. All docs and `ex11_imgui` now use `Option<MainThread<…>>`. The other handle types' unchecked `unsafe impl Send` is a TODO item.
- **`examples/ex11_imgui.rs`**: the starter plugin. It has a button, a slider writing the custom dataref `xplm_oxide/ex11_imgui/slider`, a live sim value, X-Plane's font, and a Plugins menu item that re-shows the window (its handler captures a `WindowRef`, so it doesn't need `plugin_state()`). It has `required-features = ["imgui"]`.
- The test bench's ImGui window and `imgui_frame_renders` use `xplane_font`; a new test, `imgui_missing_font_is_an_error`, checks that a bad font path is a `Setup` error.
- **Docs:** module docs with full plugin examples; README (examples table, feature status, a `MainThread` note in Quick start); crate root feature table.

Planned details:

- **The UI fills the X-Plane window by default.** Today the closure's widgets land in Dear `ImGui`'s implicit "Debug" window, a separate draggable panel inside the X-Plane window. `ImguiWindow` should wrap the closure in a full-size, undecorated `ImGui` window that matches the X-Plane window (with an option to opt out and manage `ImGui` windows yourself).
- **Setup hook:** `ImguiWindow::create_with(&WindowOptions, setup: impl FnOnce(&mut Context), ui)`, for fonts (e.g. X-Plane's `DejaVuSans.ttf`), style and opting in to an ini file.
- **Re-export** `dear_imgui_rs` as `xplm_oxide::imgui::dear_imgui`.
- **Docs:**
  - module docs with a full plugin example: where `ImguiWindow` is created (`plugin_start`), stored (plugin struct) and dropped;
  - the README's feature list and how to enable the feature.
- **New example `examples/ex11_imgui.rs`:** a minimal plugin with an `ImguiWindow`: a button, a slider bound to a custom dataref, and some text. It's the copy-paste starting point for plugin developers. `install_plugin.py` installs it like the others.
- **`PROGRESS.md`:** a note in the Panel Graphics / drawing notes that `ImguiWindow` builds on the IMGUI helpers.

### Chunk 5: test bench UI part 1 ✅

Done (`examples/ex0_testbench/imgui_ui.rs`, shown by `imgui_window.rs`):
- `Outcome.finished` (`SystemTime`) and `ResultsView.in_progress` in the harness. The registry is read once, with `tests::registry()`.
- **The UI keeps its own record of each test's latest result**, because the harness clears its outcomes when a run starts. During a run, tests not yet re-run keep their previous result and time.
- **Toolbar:** **Run all**, passed / failed / queued counts, and the running test (or "run finished").
- **Tree:** each group is a collapsing header (open by default) coloured by its worst status, with "n/m passed". Each row shows a status tag (PASS / FAIL / PANIC / RUN / ----), the name (selectable), the duration and the local finish time (`jiff`).
- **Details pane:** the selected test's name, status, duration, finish time and full message (wrapped).
- **Run all** is applied at the start of the next frame, before `with_results` borrows the runner.
- The chunk 2–3 input-check widgets are gone; chunk 6's filter box is the keyboard check.

Planned details:

- **`harness.rs`:**
  - record each outcome's finish time (`SystemTime`) for the "last run" column;
  - expose the full test registry (`tests::registry()`), so tests that haven't run yet are listed too.
- **The ImGui UI** (`examples/ex0_testbench/imgui_ui.rs`):
  - a toolbar with **Run all** and the pass / fail / queued counts;
  - a **tree by group**: each group header shows its pass/fail counts and the colour of its worst status; each test row shows a status colour, name, duration and last-run time;
  - clicking a row selects it, and a **details pane** shows the selected test's full message (wrapped), group, name, duration and finish time.

### Chunk 6: test bench UI part 2 ✅

Done:
- **`harness.rs`:**
  - `queue(cases)` (`queue_all` now calls it). An empty list logs "nothing to run".
  - `log_line(&str)` logs and keeps the last 200 `[testbench]` lines in a `LOG_TAIL` `thread_local`, read with `with_log_tail`. It's separate from `RUNNER` because lines are logged while the runner is borrowed (the result files). The harness and `report.rs` log through it.
- **`report.rs`:** `results_dir()`.
- **The UI:**
  - **Run failed** (disabled until something has failed) and **Run selected** (disabled until a test is selected). Clicks are queued as a `Run` and applied at the start of the next frame.
  - A **filter** box (hint "group::name", case-insensitive substring); groups with no matches are hidden.
  - A **Show log** checkbox and a 140 px log pane under the tree and details. It auto-scrolls while you're at the bottom.
  - **Open results folder**: creates the folder if needed, opens it with `open` / `explorer` / `xdg-open`, and waits for the child on another thread, so it's reaped without blocking X-Plane.

Planned details:

- **`harness.rs`:**
  - `queue(cases)`: queue a chosen list of tests, using the same "ignored if a run is in progress" rule as `queue_all`. Used by **Run failed** and **Run selected**;
  - a bounded **log tail**: the last ~200 `[testbench]` lines, recorded where the harness logs them.
- **The UI:**
  - **Run failed** (disabled when nothing failed), **Run selected**, and a **filter** box matching `group::name` as you type;
  - a collapsible **log tail** panel that auto-scrolls;
  - **Open results folder**: opens `Output/xplm-oxide-testbench/` with the OS's file browser (`open` on macOS, `explorer` on Windows, `xdg-open` on Linux, via `std::process::Command`). A failure is logged.

### Chunk 7: docs, wrap-up, in-sim run ✅

- Every chunk section above records what was done, so this section wasn't rewritten wholesale; the lessons from the in-sim runs are below.
- The native results window stays (see the top of this section).
- `main.rs` module doc: the ImGui window. `docs/TODO.md`: Phase 4 ticked. README: the `imgui` feature is no longer "in progress".

### Lessons from the Phase 4 in-sim runs

All 67 tests passed, and the checklist below passed after these fixes:
- **Clicking away didn't give the keyboard back.** X-Plane doesn't tell a window about clicks elsewhere, so `ImGui`'s text field stayed active and kept the keyboard (the filter collected `q`/`e` view keys). Keyboard focus now follows the mouse (`KeyboardFocus::WhileHovered`, the default; `WhileTyping` is the opt-in alternative). Leaving the window calls `SetWindowFocus(NULL)`, which ends the edit, releases the keyboard, and sends `add_focus_event(false)`.
- **Showing focus, a plugin convention:** a blue outline around the window while it has the keyboard (`ImguiConfig::focus_outline`), and a thin grey **focus ring** around an active text field (`imgui::focus_ring`, called after the field; `ImGui` can't tell the library which widget is active).
- **X-Plane sends no horizontal wheel events** to plugin windows: two-finger sideways swipes on a trackpad never arrive (`XPLMHandleMouseWheel_f` with `wheel = 1`; X-Plane 12.4.4, macOS). Shift + vertical wheel was mapped to horizontal as a workaround, but it doesn't work on macOS either: macOS turns it into a sideways scroll, which X-Plane passes on as wheel 0 with 0 clicks (found in [plan 30](30-imgui-and-results-window-bugs.md), 2026-12-14; on hold until after release). The toolbar's "last wheel" readout is how this was found, and it's kept as an input check.
- **X-Plane doesn't report modifiers with mouse events**, so they're polled every frame (`get_modifier_keys`); Shift-click and Ctrl-click work.
- **`ex11_imgui` didn't open:** without `XPLM_USE_NATIVE_PATHS`, `get_system_path` returns an old-style macOS path, so `xplane_font` couldn't load DejaVu Sans and `create_with` failed (logged only). Fixed in the example; the font error now names the cause; enabling native paths by default is a TODO item.
- **Fixed column positions don't survive a font change.** The tree now uses an `ImGui` table per group, with fixed columns sized by `calc_text_size` and a stretching name column; labels of full-width fields need explicit room (`set_next_item_width`).
- **The plugin struct must be `Send`**, so windows go in `MainThread<T>` (chunk 4).

### In-sim checklist (run at the end of the phase)

`python3 scripts/install_plugin.py ex0_testbench` and `python3 scripts/install_plugin.py ex11_imgui`, load a flight, then:
1. **Run all tests**: all pass, including `imgui_frame_renders`; no unexpected Panel Graphics errors in `Log.txt`.
2. **Show/hide ImGui window**: it opens with crisp, upright text, and closes again.
3. Resizing the X-Plane window resizes the ImGui UI; nothing draws outside the frame.
4. Mouse: hover highlights, clicks select rows and press buttons, the wheel scrolls, and tree nodes expand and collapse. Clicks outside ImGui's widgets still reach X-Plane.
5. Keyboard: with the pointer over the window, the blue focus outline shows and X-Plane's keys don't work. Click the filter box (grey focus ring) and type: the list filters. Move the pointer away: both outlines disappear and X-Plane gets its keys back (e.g. the view keys work).
5a. Shift + scroll over the log scrolls it sideways (trackpad sideways swipes don't reach plugins).
6. **Run all**, **Run failed** and **Run selected** start the right tests; the tree and log tail update live.
7. A failed test's message shows in the details pane (optional: temporarily break a test).
8. **Open results folder** opens `Output/xplm-oxide-testbench/` in Finder.
9. **`ex11_imgui`:** its window opens; the button responds, and the slider changes the dataref (check it in DataRefTool).

## Phase 5 — Coverage and docs ✅

Done: menu, processing and FMS tests, [testbench.md](../../testbench.md) (with the symbol-to-test table, instead of a `PROGRESS.md` column) and the README section. Still to do when the wrappers land: instance `set_position` and weather tests. The first in-sim run of the new tests is still to be done.

- Add tests for each wrapper area as it lands:
  - menus: create, append, check state;
  - processing: phase variants, `schedule_loops`;
  - the remaining navigation / FMS functions;
  - instance, once `set_position` is done;
  - weather, once it's wrapped.
- Map tested symbols to test names: either a "Runtime tests" column in `PROGRESS.md` or a table in this document.
- Write `docs/testbench.md`, covering:
  - starting a run from the menu or the GUI, and where the results go;
  - adding a test, sync or async;
  - the design rules above.
- Mention the in-sim test bench in the README's "Testing" section.

---

## Verification (every phase)

1. `cargo build --example ex0_testbench` and `cargo test` pass. To check the test bench's own code with clippy despite the library's existing lint errors:
   ```sh
   cargo clippy --example ex0_testbench --message-format=short -- --cap-lints warn | rg examples/ex0_testbench
   ```
   The only expected finding comes from the library's `x_plugin_start!` macro.
2. `python3 scripts/install_plugin.py ex0_testbench` installs to `plugins/ex0_testbench/mac_x64/ex0_testbench.xpl`.
3. Run the phase-specific checks in X-Plane.
4. Sanity-check failure handling: temporarily add a test that returns `Err` and one that panics. Both must be reported as FAIL/PANIC while X-Plane keeps running.
