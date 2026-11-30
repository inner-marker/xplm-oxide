# Plugin state

How a plugin keeps its state between X-Plane's calls, and how callbacks reach it. Replaces the global `Mutex` that `#[xplm_plugin]` generates today, and removes every `unsafe impl Send` on handle types.

**Status: done 2026-11-23** (option C, thread-local `RefCell`). In-sim checklist passed on the second run. See [Decisions](#decisions).

## Status

| Chunk | Status |
| --- | --- |
| 1. `PluginCell<T>` and unit tests | Done (11 unit tests in `src/plugin.rs`) |
| 2. Macro: thread-local storage, `PluginState` trait | Done (with chunk 3, so the repo builds after each step) |
| 3. Callback helpers (flight loop, command, camera, menu) | Done; examples' callback code updated |
| 4. Remove `unsafe impl Send`; update examples | Done (and `MainThread` removed; `compile_fail` tests in `src/doctests.rs`) |
| 5. Docs | Done (mostly alongside chunks 2 to 4) |
| 6. In-sim tests and checklist | Done. First run 2026-11-23: 103 of 104 passed (`ex5` was forcing the battery off; fixed). Second run: all tests and checklist steps passed |

## The problem

`#[xplm_plugin]` stores the plugin struct in a global `OnceLock<Mutex<Option<T>>>`. A global static must be `Sync`, so `T`, and every field, must be `Send`. That causes three problems:

1. **Unsound `Send`.** To fit in the struct, 11 handle types (`FlightLoop`, `Menu`, `Command`, `CommandHandler`, `CameraControlHandle`, the six `DataRef*` types) have `unsafe impl Send`. Nothing stops one being used or dropped on another thread, and a `FlightLoop`'s closure may hold an `Rc`. Types that aren't marked (`Window`, `ImguiWindow`, `ObjectRef`, `InstanceRef`) must be wrapped in `MainThread<T>`, or can't be stored at all.
2. **Deadlock on re-entry.** X-Plane often calls back *synchronously*: `Command::once` runs the command's handlers before it returns, and writing a dataref runs its accessor. If plugin code holding the lock (for example a `create_plugin_fn` flight loop) triggers a callback that locks `plugin_state()` again (for example a `register_plugin_handler` command handler, as in `ex5` and `ex8`), the non-reentrant `Mutex` deadlocks, and X-Plane freezes. Today the only defence is a rule in `AGENTS.md` and the test bench's design rules.
3. **The `Mutex` buys nothing.** The SDK says XPLM is "NOT thread-safe. Use ONLY from the main thread" (`XPLMProcessing.h`), and X-Plane calls every plugin entry point and callback on the main thread. There is never a second thread to lock against.

Also, `x_plugin_start!` calls `plugin_start` *before* storing the instance, so a callback that fires during `plugin_start` finds no plugin.

## Threading: what X-Plane guarantees

Checked 2026-11-23, before deciding to remove `MainThread`. Removing it is only safe if X-Plane calls plugins on one thread.

- **SDK headers (4.4.0, vendored):** every function with a threading note says "NOT thread-safe. Use ONLY from the main thread, in callbacks", except three registration calls in `XPLMPanelGraphics.h` (`XPLMMakeColor`, `XPLMWindowSetTouchEventHandler`, `XPLMAvionicsSetTouchEventHandler`). For those, the header adds that the touch callback "is always called on the main thread". `XPLMSound.h`: the sound-finished callback "will be called on the main thread".
- **Drawing callbacks:** every drawing function (`XPLMDrawPolygon`, window and Panel Graphics calls) is main-thread-only *and* only valid inside a drawing callback, so drawing callbacks must run on the main thread. X-Plane's multithreaded rendering happens inside X-Plane, after the callback has returned.
- **[The Plugin SDK Is Not Even Remotely Thread-Safe](https://developer.x-plane.com/2019/02/the-plugin-sdk-is-not-even-remotely-thread-safe/)** (Ben Supnik, 2019): "You can only call plugin APIs on the thread that called you. No exceptions!" In the comments: "the callbacks are always delivered on the main thread … We are probably never going to change that." Plugins are run "synchronously on the main thread", one at a time. The SDK "has no locks or handling of re-entrancy". Worker threads must not call XPLM; they hand results back through a queue that the main thread reads.
- **[SDK News: 12.4.1](https://developer.x-plane.com/2026/04/sdk-news-12-4-1-a-quick-check-in/)** (2026): X-Plane now does multithreaded rendering and will "enforce thread safety on XPLMDataAccess and hard assert" on wrong-thread access. The rule has got stricter, not looser.
- **In practice:** the test bench already keeps its results window and ImGui window in a `thread_local`. They're created in `plugin_start` or a menu handler and used inside drawing callbacks, and this worked in the in-sim runs.

**Conclusion:** every entry point and callback runs on one thread, the main thread, so per-thread storage on that thread is enough. If X-Plane ever broke this, the design fails safely: a call on another thread sees an empty thread-local, so `with_state` returns `NotLoaded`, the callback helper logs it, and nothing unsound happens. `MainThread<T>` isn't needed in plugin structs, so it can be removed.

## Options compared

| | Fields must be `Send` | Re-entrant call | Used off the main thread | Notes |
| --- | --- | --- | --- | --- |
| **A. Today:** `static Mutex<Option<T>>` | Yes (faked with `unsafe impl Send`) | Deadlock | Allowed, unsound | |
| **B. `static Mutex<Option<MainThread<T>>>`** | No | Deadlock | Refused (`MainThread::get` is `None`) | Sound, but keeps the deadlock and adds a `.get()` step to every access |
| **C. `thread_local!` + `RefCell` (chosen)** | No | Refused, reported as `Busy`; no deadlock | Impossible: another thread sees its own empty slot | Sound; simplest; re-entry becomes a recoverable, loggable error |
| D. `static` + `UnsafeCell` + main-thread check | No | **Undefined behaviour** (two `&mut` to the plugin) | Refused | Rejected |
| E. No global: every closure owns its state (`Rc<RefCell<…>>`) | No | Caller's choice | Impossible (`Rc` isn't `Send`) | Not a replacement: the five `XPlugin*` entry points still need a global. Becomes possible under C, and worth documenting as a pattern |

You chose "wrap the whole plugin" (B), so that no field needs `Send`. **C gives the same result** (the whole plugin is main-thread-only, and every `unsafe impl Send` goes) and also fixes the deadlock, so this plan uses C (approved). On the main thread, a thread-local `RefCell` gives exactly the right guarantees. `try_borrow_mut` turns the deadlock into an error the library can handle, and a panic inside a borrow releases it when it unwinds (no poisoning).

## Design (option C)

### `PluginCell<T>` (library, `src/plugin.rs`)

A small, pure-Rust type that holds the plugin. It's unit-testable without X-Plane.

```rust
pub struct PluginCell<T> {
    inner: RefCell<Option<ManuallyDrop<T>>>,
}

impl<T> PluginCell<T> {
    pub const fn new() -> Self;
    /// Store the plugin. Err(value) if the cell already holds one or is borrowed.
    pub fn set(&self, value: T) -> Result<(), T>;
    /// Remove and return the plugin (for `XPluginStop`). None if empty or borrowed.
    pub fn take(&self) -> Option<T>;
    /// Run `f` with the plugin.
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> Result<R, StateError>;
}

pub enum StateError {
    /// No plugin stored: before `XPluginStart` finished, or after `XPluginStop`.
    NotLoaded,
    /// The plugin is already in use further up the call stack (a re-entrant callback).
    Busy,
}
```

- **`ManuallyDrop` inside:** the cell has no drop glue, so the thread-local registers no destructor. The plugin is only ever dropped by `XPluginStop`, on the main thread, while X-Plane is still running, never at thread exit after the SDK is gone. This also keeps "Reload plugins" safe, because no destructor is left registered in an unloaded library.
- No `unsafe`: `RefCell` and `ManuallyDrop::into_inner` are safe.

### Generated by `#[xplm_plugin]`

```rust
thread_local! {
    static PLUGIN: PluginCell<MyPlugin> = const { PluginCell::new() };
}

impl ::xplm_oxide::plugin::PluginState for MyPlugin {
    fn cell() -> &'static ::std::thread::LocalKey<PluginCell<Self>> {
        &PLUGIN
    }
}
```

- `PluginState` is a library trait. Only `cell()` is generated; the trait provides `with_state`, and `store_state` / `take_state` for the entry points. They use `LocalKey::try_with`, never `with`, so they can't panic. The entry points and callback helpers are generic over it, so nothing takes a `state_accessor` function any more.
- **`XPluginStart`** (`x_plugin_start!`) stores the instance **first**, then calls `plugin_start` through `with_state`. A callback that fires during `plugin_start` then gets `Busy` instead of `NotLoaded`, and is handled the same way as any other re-entry.
- **`XPluginStop`** calls `plugin_stop` through `with_state`, then `take`s the plugin and drops it, so every handle is destroyed on the main thread.
- `plugin_state()` and `init_plugin_instance()` are removed.
- **As built:** the entry-point logic lives in the library (`run_plugin_start`, `run_plugin_stop`, `run_plugin_enable`, `run_plugin_disable`, `run_plugin_receive_message` in `src/plugin.rs`), and the macros only call it, so `#[xplm_plugin]` and the separate macros share one implementation. If `plugin_start` panics, `run_plugin_start` removes and drops the half-started plugin, so anything it registered is unregistered (X-Plane doesn't call `XPluginStop` after a failed start).
- **As built:** `x_plugin_stop!`, `x_plugin_enable!` and `x_plugin_disable!` now take the plugin type (`x_plugin_stop!(MyPlugin)`). Before, they called `plugin_state()`, which only existed alongside `#[xplm_plugin]`, and that attribute already generates the same functions, so they couldn't have been used. `x_plugin_receive_message!` never touched plugin state and is unchanged.

### What plugin code looks like

Before:

```rust
let fl = FlightLoop::create_plugin_fn(phase, MyPlugin::on_loop, plugin_state)?;
let mut state = plugin_state();
if let Some(plugin) = state.as_mut() { plugin.menu_item_handler(item); }
```

After:

```rust
let fl = FlightLoop::create_plugin_fn::<MyPlugin>(phase, MyPlugin::on_loop)?;
let _ = MyPlugin::with_state(|plugin| plugin.menu_item_handler(item));
```

Plugin structs hold handles directly (`window: Option<Window>`, `object: Option<ObjectRef>`), with no `MainThread` wrapping.

### Callback helpers

| Helper | `NotLoaded` | `Busy` (re-entry) |
| --- | --- | --- |
| `FlightLoop::create_plugin_fn` | Return `0.0` (deactivate), as today | Log; return `-1.0` (try again next frame) |
| `Command::register_plugin_handler` | `Continue` | Log; `Continue` |
| `CameraControlHandle::create_plugin_fn` | Release control, as today | Log; keep control, no change this frame |
| `Menu::create_with_plugin_handler` (new) | Nothing | Log; nothing |

A `Busy` is always a bug in the plugin's call pattern, so it's logged every time with the callback's name, never silently skipped.

### Removing `unsafe impl Send` and `MainThread`

All 11 `unsafe impl Send` go. Plugin fields no longer need `Send`, and the handles become `!Send`, so the compiler stops them reaching another thread.

`MainThread<T>` (`src/main_thread.rs`) is removed (user's decision, after the [threading check](#threading-what-x-plane-guarantees)). The library uses it only in doc examples. `ex11`, `ex12` and the docs in `imgui`, `xplmwrap_display` and `xplmwrap_panel_graphics` store windows directly instead.

Regression tests: `compile_fail` doc tests in `src/doctests.rs` that each former `Send` type is no longer `Send`, next to the existing "not `Clone`" tests.

## Breaking changes

- `plugin_state()` and `init_plugin_instance()` are removed; use `MyPlugin::with_state(|p| …)`.
- `FlightLoop::create_plugin_fn`, `CameraControlHandle::create_plugin_fn` and `Command::register_plugin_handler` lose their `state_accessor` parameter and take the plugin type instead.
- The 11 handle types are no longer `Send`.
- `MainThread<T>` is removed.

The root crate is pre-1.0 (`0.1.0`), so this is a minor-version bump at the next release.

## Chunks

1. **`PluginCell<T>`, `StateError`, `PluginState`** in `src/plugin.rs`, with unit tests:
   - empty cell → `NotLoaded`; after `set` → `Ok`;
   - nested `with` → `Busy`, and the outer call still completes;
   - a panic inside `with` (under `catch_unwind`) releases the borrow, and the next `with` works;
   - `take` returns the value; `set`/`take` while borrowed fail;
   - `!std::mem::needs_drop::<PluginCell<String>>()`.
2. **Macro and entry points:** `#[xplm_plugin]` generates the thread-local and the `PluginState` impl; `x_plugin_start!` and the generated `XPluginStop`, `XPluginEnable`, `XPluginDisable`, `XPluginReceiveMessage` use `with_state`.
3. **Callback helpers** as in the table above, including the new `Menu::create_with_plugin_handler` (used by `ex7`). Update the unused `x_plugin_stop!`, `x_plugin_enable!`, `x_plugin_disable!` and `x_plugin_receive_message!` macros for the new storage (they're kept).
4. **Remove `unsafe impl Send`** from the 11 types and **remove `MainThread`**. Add the `compile_fail` tests, and update every example: `ex3`, `ex5`, `ex7`, `ex8`, `ex9`, `ex11`, `ex12` and the test bench.
5. **Docs:** README quick start (the "must be `Send`" paragraph), `AGENTS.md` (the `plugin_state()` callback rule becomes "handle `Busy`"), `docs/testbench.md` design rule 2, module docs in `xplmwrap_display`, `xplmwrap_panel_graphics`, `xplmwrap_processing`, `xplmwrap_utilities`, `xplmwrap_camera` and `imgui`, `PROGRESS.md` if needed.
6. **In-sim tests** (test bench) and the checklist below.

Each chunk ends with formatting, Clippy, tests and docs passing.

## In-sim tests

New test bench tests in the `plugin` group (`examples/ex0_testbench/tests/plugin.rs`), using a `probe` field added to the test bench's plugin struct:

- `command_plugin_handler_reaches_state`: a `register_plugin_handler` command handler changes the plugin struct when `Command::once` runs it.
- `reentrant_callback_gets_busy`: the same command, run from inside `TestBench::with_state`. The handler gets `Busy` and doesn't run, and X-Plane doesn't freeze.
- `other_thread_sees_no_plugin`: `with_state` on a spawned thread returns `NotLoaded`.
- `flight_loop_plugin_fn_reaches_state` (async): a `create_plugin_fn` flight loop changes the plugin struct.

`Menu::create_with_plugin_handler` can't be tested automatically (menu clicks can't be simulated), so it's checked by hand with `ex7_menus`.

## In-sim checklist

Run once, after chunk 6. It also covers the other changes waiting for their first in-sim run, so everything can be checked in one session.

1. **Intended behaviour:**
   - every plugin loads, works and unloads as before plan 04, now with its state in a thread-local;
   - a re-entrant callback is refused with a logged `Busy`, never a freeze;
   - nothing crashes on Reload plugins or on quit.
2. **Setup:**
   - Install the test bench and four examples:
     ```sh
     python3 scripts/install_plugin.py ex0_testbench
     python3 scripts/install_plugin.py ex5_three_position_switch
     python3 scripts/install_plugin.py ex7_menus
     python3 scripts/install_plugin.py ex8_utilities
     python3 scripts/install_plugin.py ex11_imgui
     ```
   - Install the rebuilt `ex5`. The first run (2026-11-23) used a version that forced the battery off every frame while its switch was at OFF, which failed `utilities::battery_toggle_changes_dataref` and filled `Log.txt`. It now writes only when its switch moves.
   - Start a flight with the default Cessna 172 at any airport, with a flight plan loaded in the GPS that has an active leg *after* the first one (for the FMS check).
3. **Steps** (expected result after each):
   1. Plugins → XPLM Oxide Test Bench → **Run all tests**. Expected: the summary line in `Log.txt` shows 0 failed and 0 panics. In particular:
      - `plugin::command_plugin_handler_reaches_state`, `plugin::reentrant_callback_gets_busy`, `plugin::other_thread_sees_no_plugin` and `plugin::flight_loop_plugin_fn_reaches_state` pass, and `Log.txt` has `command handler: the plugin is already in use` lines from the re-entry test (one per command phase X-Plane runs; 3 in the first run);
      - `plugin::native_paths_feature_is_enabled` passes (native paths are now on by default);
      - the `panel_graphics` tests pass (their first in-sim run).
   2. After the run, check the GPS. Expected: the flight plan *and* its active leg are as before the run (the FMS fix).
   3. `ex5`: first click the C172's own battery switch. Expected: it stays where you put it. Then bind keys to `example_plugin/switches/master_switch_up` and `…/master_switch_down` (Settings → Keyboard) and press each. Expected: the battery and alternator follow the switch, `Log.txt` gets one line per move (not one per frame), and there are no `already in use` lines.
   4. `ex7`: Plugins → Menus Example Plugin → click each item. Expected: each logs its action, and the battery check mark follows the battery (this uses `Menu::create_with_plugin_handler`).
   5. `ex8`: bind and press `example_plugin/say_hello` and `example_plugin/reload_scenery`. Expected: X-Plane says hello, and the scenery reloads.
   6. `ex11`: Plugins → ImGui Example → Show window. Expected: the window opens in X-Plane's own font (native paths), and the slider changes its dataref.
   7. Developer → Reload plugins, twice. Expected: no crash; each plugin logs that it started again.
   8. Quit X-Plane. Expected: no crash on exit.
4. **If a step fails, capture:** `Log.txt`, the plugin's own log file, and the test bench's `results.json` (in `Output/xplm-oxide-testbench/`); for a freeze, which step it froze on.

Not in this run: `ex9` (camera control), which can't work until the camera bug in `docs/TODO.md` is fixed.

## Decisions

Answered 2026-11-23:

- **Merge `x_plugin_start!` into the attribute** (one macro instead of two): not in this plan. A later, separate plan.
- **Add `Menu::create_with_plugin_handler`:** yes.
- **Remove `MainThread<T>`:** yes, after checking the SDK and developer.x-plane.com (see [Threading](#threading-what-x-plane-guarantees)). This depends on option C: under option B, `MainThread` is the mechanism, so it would have to stay.
- **Unused `x_plugin_stop!`, `x_plugin_enable!`, `x_plugin_disable!`, `x_plugin_receive_message!`:** kept (not chosen for removal), and updated for the new storage.
- **Storage: option C, a thread-local `RefCell`** (not B, a `Mutex` around `MainThread`).
