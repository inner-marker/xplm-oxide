# Fixes from the book review

The book's agent, updating the XPLM Oxide Book against the library (its Phase A), found problems in the library itself. Each was checked here before this plan (2026-12-14); all are real.

**Status: done 2026-12-14.** All four chunks built; the in-sim checklist passed (run 2).

## What's wrong

**Behaviour**

1. **`dbg_xp!` and `dbg_xp_msg!` log in release builds** (`src/macros.rs`). Their docs say "only called in debug builds", but `#[cfg(debug_assertions)]` is commented out in both.
2. **`ex3_flight_loop_with_datarefs` runs every frame,** not every five seconds: it schedules the first call in 5 s, then returns `-1.0` (next frame) from the callback, on success and on error.
3. **`ex4_commands` pauses X-Plane as soon as it loads:** `plugin_start` runs `sim/operation/pause_toggle` once "as a demo".

**Docs that don't match the SDK or X-Plane**

4. **`Command::once`** says "Continue this command for one event cycle". The SDK: `XPLMCommandOnce` begins and ends the command straight away.
5. **The flight loop `counter`** is described as the callback's call count (`xplmwrap_processing.rs`). The SDK: "a monotonically increasing counter, bumped once per flight loop dispatch", that is X-Plane's flight loops, not this callback's calls.
6. **`Plugin::plugin_enable` / `plugin_disable`** say only "when the user enables/disables the plugin in X-Plane's plugin manager". X-Plane also calls `enable` right after `start` and `disable` just before `stop`. (Plan 29's best practice, making things in `enable` and dropping them in `disable`, depends on this.)
7. **Replay file extension:** some docs in `xplmwrap_utilities.rs` say `.smo`, others `.rep`. X-Plane 12 saves replays as `.rep` (seen in `Output/replays/`); the SDK header still says `.smo`. The docs will say `.rep`, and the header's `.smo` becomes a new entry in `docs/sdk-discrepancies.md`.
8. **Where the plugin log file goes isn't documented.** It's `<signature>_plugin_log.txt` in X-Plane's own folder (the path is relative, and X-Plane runs from its folder; seen there for every example). Document it on `LoggerConfig` and `log!`, and in the README.
9. **The README's Quick start** uses `use xplm_oxide::*;`; the examples and the rules use `use xplm_oxide::prelude::*;`.
10. **Typos** in the docs (e.g. "implimentation", "Arguements", "wither" in the files above). Fixed in the files this plan touches; the book agent can send its list, or a later pass covers the rest.

**The library's own code rules**

11. **`unsafe` blocks without a `// SAFETY:` comment:** the book agent found `Command::begin`, `once`, `end` and `register_handler`. A search finds about **100** across six files: `xplmwrap_utilities.rs` (28), `xplmwrap_navigation.rs` (31), `xplmwrap_plugin.rs` (21), `xplmwrap_menus.rs` (14), `xplmwrap_processing.rs` (6) and `utils.rs` (2). (Earlier tidy-ups covered the other modules.)
12. **Doc examples and examples that break the sample rules:**
    - `.expect()` and `log_msg` in the flight loop docs (`xplmwrap_processing.rs`), `println!` in `get_language`'s docs, and about 13 such lines in all;
    - `let _ = dataref.set(…)` in `ex3` (1) and `ex5` (8), which drops a `Result` without a word. They'll log the error instead.

## Decisions

1. **`ex4`'s pause on load.** Either:
   - **(a) A menu item (recommended):** **Plugins → Commands Example → Toggle pause** runs `sim/operation/pause_toggle` once. It still shows `Command::once`, but only when asked.
   - **(b) Remove it,** leaving `ex4` with only its own command.
   - **(c) Keep it,** with a note in the module docs that loading the plugin pauses X-Plane.

   **Decided (2026-12-14): (a), a menu item.**

## Chunks

1. **Behaviour and doc accuracy (items 1–10):** the two macros, `ex3`'s interval (return `5.0`, and say so), `ex4` (decision 1), and the doc fixes. Unit test: none is possible for `cfg(debug_assertions)` in a macro beyond building in both profiles; `cargo build --release --examples` is added to this chunk's checks.
2. **Sample rules (item 12):** every doc example and example line that breaks them, rewritten to follow them (`log!`, `?` or `match` instead of `expect`, logged errors instead of `let _ =`). Also: `ex7`, `ex8` and `ex10` report errors with `dbg_xp!`, which chunk 1 made silent in release builds (and `cargo xtask install` and CI build release). Their error lines become `log!`; `dbg_xp!` stays only where an example demonstrates it.
3. **`// SAFETY:` comments (item 11):** `xplmwrap_utilities.rs`, `xplmwrap_processing.rs`, `xplmwrap_plugin.rs` and `utils.rs`.
4. **`// SAFETY:` comments, continued:** `xplmwrap_navigation.rs` and `xplmwrap_menus.rs`. Also `Menu`'s handler state, which has the use-after-free chunk 3 found in `FlightLoop` and `CommandHandler` (a menu dropped from its own handler frees the closure under itself): the same fix, with a test bench test first. Each comment says why the call is sound (the handle is live, the buffer is the size X-Plane writes, the string outlives the call); a block that isn't sound gets fixed, not commented, and is reported.

No public API changes. `dbg_xp!` going quiet in release builds changes behaviour, but to what its docs already promise.

## As built

**Chunk 1 (2026-12-14):**

- `dbg_xp!` / `dbg_xp_msg!` (`src/macros.rs`): the body is inside `if cfg!(debug_assertions)`, so release builds compile it away (without unused-variable warnings, which `#[cfg]` on the block would give). Docs rewritten, typos fixed.
- `ex3`: `INTERVAL_SECONDS = 5.0`, used for the first schedule and both returns, with a comment on what the return value means.
- `ex4`: no pause on load; **Plugins → Commands Example → Toggle pause** runs `sim/operation/pause_toggle` with `Command::once`. Its create-command error uses `log!`.
- Docs: `Command::once` (begins and ends straight away), the flight loop counter (X-Plane's flight loops, on `FlightLoop::create` and `create_plugin_fn`), `plugin_enable` / `plugin_disable` (also right after start and before stop), replays are `.rep` (`DataFileType`, `DataFileAction`, `load_data_file`), the plugin log file's place (`LoggerConfig`, `log!`, README), the README's `prelude` import.
- New `docs/sdk-discrepancies.md` entry 22: the header's `.smo`.
- Typos fixed repo-wide: "Arguements", "impliment…", "refrence…", "wither".
- Checks: all of AGENTS.md's, plus `cargo build --release --examples --all-features` (no warnings).

**Chunk 2 (2026-12-14):**

- Doc examples: the flight loop ones (`create`, `create_fn`, `create_plugin_fn`) use `log!` and `match` / `?` instead of `log_msg` and `expect`; `load_data_file` and `save_data_file` log failures instead of `let _ =`; `get_language` uses `log!`, not `println!`; `enumerate_features` logs instead of `assert_eq!(….unwrap(), …)`; `Menu`'s drop example, `PluginState`, the standard widgets and Panel Graphics module examples handle their `Result`s; `write_c_buffer`'s uses a `c"…"` literal (no `unwrap`, no `as`) and has a `// SAFETY:` comment; the navigation module example uses `log!`.
- Examples: `log_msg` became `log!` everywhere (`ex2`, `ex3`, `ex4`, `ex5`, `ex9`, `ex14`; 41 lines; `log_msg` is the old "backward-compatible" entry point). `ex3`, `ex5` and `ex7` log a failed dataref `set` instead of dropping it; `ex5` gained `set_power`, which sets the battery and alternator and logs failures (replacing six `let _ =` lines).
- `dbg_xp!`: `ex8` and `ex10` now log with `log!` (their output is the point of the example, and `dbg_xp!` is silent in release builds); `ex8` keeps `dbg_xp!` in its debug-only error callback. `ex7` keeps `dbg_xp_msg!` for its start, stop and reload progress lines, with a comment saying they're debug-only, and uses `log!` for errors and "Say Hello".
- Left alone: `let _ =` on values that aren't `Result`s (`pop`, `pop_front`, an `f32`), and in the test bench, where a restore or a `black_box` result is dropped on purpose.

**Chunk 3 (2026-12-14):** every `unsafe` block in `utils.rs`, `xplmwrap_processing.rs`, `xplmwrap_plugin.rs` and `xplmwrap_utilities.rs` has a `// SAFETY:` comment (57 blocks). Writing them found four problems, fixed here:

- **`FlightLoop` dropped inside its own callback freed the closure while it ran** (use-after-free). Easy to hit: a `create_plugin_fn` handler that sets `self.flight_loop = None`. The state is now a `RefCell`, and `Drop` uses `utils::free_callback_state`, which leaks it (with a log line) if the callback is running. Test bench test first: `processing::flight_loop_dropped_in_its_own_callback_stops`.
- **`CommandHandler`: the same,** plus **re-entrancy:** a handler that runs its own command was called again while running, making a second `&mut` to the closure. The `RefCell` refuses the inner calls; they're logged and passed on (`Continue`). Test bench tests: `utilities::command_handler_dropped_in_its_own_callback_stops`, `utilities::reentrant_command_handler_is_passed_on`.
- **`write_c_buffer` could write past X-Plane's 256-byte buffer:** its docs promised to stay inside it, but it copied the whole string. Now it cuts the text to 255 bytes and a NUL. (The `#[xplm_plugin]` strings are checked at compile time, so the plugin's own use was safe.) Unit test first: `long_text_is_cut_to_fit_the_256_byte_buffer`.
- **`XPLMFeature` leaked a `CString` on every call** (`into_raw`, never freed). Now `'static` `c"…"` names.

Also: `get_plugin_info` reads its buffers with `utils::c_buf_to_string` (no `unsafe`, and no trust that X-Plane terminated them), and the feature enumerator reaches its state with `as_mut` (null-checked).

Not changed: `Menu` has the same use-after-free; it's in chunk 4's files.

**Chunk 4 (2026-12-14):** every `unsafe` block in `xplmwrap_navigation.rs` and `xplmwrap_menus.rs` has a `// SAFETY:` comment; the crate has none left without one.

- **`Menu` dropped from its own handler freed the handler while it ran,** fixed the same way as `FlightLoop` (a `RefCell`, freed through `utils::free_callback_state`). The trampoline reads the item's index before the handler runs, since the handler may remove the item (freeing its refcon).
- **Decision (2026-12-14):** the test bench can't click a menu item (the SDK has no call for it), so the reproduction is a new **Remove This Menu** item in `ex7_menus`, whose handler drops the menu. It also shows that this is safe. Checked in-sim (below).
- The `XPLMSaveFMSFlightPlan` size query passes a null buffer with length 0: the header doesn't say null is allowed, but it says X-Plane writes at most the length given, so nothing is written. Left as is.

## In-sim checklist

1. **Intended behaviour:** `ex3` writes its dataref every 5 seconds, not every frame; `ex4` doesn't pause X-Plane when it loads, and its menu item (decision 1) toggles pause; `ex10` logs its results in a release build; nothing else changes.
2. **Setup:** `cargo xtask install ex3_flight_loop_with_datarefs --global`, `cargo xtask install ex4_commands --global`, `cargo xtask install ex10_navigation --release --global` (a release build, where `dbg_xp!` is silent), `cargo xtask install ex7_menus --global` and `cargo xtask install ex0_testbench --global`. Any aircraft.
3. **Steps:** change `[ ]` to `[x]` as each passes.

| Done | Step | Action | Expected result |
|---|---|---|---|
| [x] | 1 | Start X-Plane and load a flight. | X-Plane isn't paused by `ex4`. |
| [x] | 2 | Wait 20 seconds, then look at `Log.txt`. | `ex3`'s `[5-second] callback called` lines come about every 5 seconds (4 or so), not every frame. |
| [x] | 3 | **Plugins → Commands Example → Toggle pause**, twice. | X-Plane pauses, then runs again. |
| [x] | 4 | Look at `Log.txt` after the flight has loaded. | `ex10`'s `navigation:` lines are there (first navaid, VOR count, nearest airport, flight plan), from a release build. |
| [x] | 5 | Test bench → **Run all tests**. | 0 failed, including the three new tests (`processing::flight_loop_dropped_in_its_own_callback_stops`, `utilities::command_handler_dropped_in_its_own_callback_stops`, `utilities::reentrant_command_handler_is_passed_on`). X-Plane doesn't crash. |
| [x] | 6 | **Plugins → Menus Example Plugin → Remove This Menu.** Then open **Plugins → Menus Example Plugin** again. | X-Plane doesn't crash. `Log.txt` has `menus: removed the menu from its own handler` and one `Menu dropped inside its own callback…leaked` line. The submenu is gone (its Plugins entry stays, empty, until the plugin is reloaded). |
| [x] | 7 | Search `Log.txt` for `dropped inside its own callback` and `already running`. | One `FlightLoop dropped inside its own callback…leaked` line, one `CommandHandler dropped inside its own callback…leaked` line, and three `command handler called while it's already running` lines (one per phase of the inner `once`: begin, continue, end). |

4. **If a step fails, capture:** `Log.txt` (search `[5-second]`, `commands_example`, `navigation:`, `dropped inside its own callback`, `already running`, `menus:`, `[testbench]`).

## Results

**Run 1 (2026-12-14):** test bench 212 passed, 1 failed; every other row passed (rows 1 and 3 ticked by the user; `ex4` logs nothing for them).

- **Passed:** `ex3` logs every 5 seconds (19:12:46, :51, :56, …); `ex10`'s `navigation:` lines are there; `processing::flight_loop_dropped_in_its_own_callback_stops` and `utilities::command_handler_dropped_in_its_own_callback_stops` pass, each with its "dropped inside its own callback … leaked" line; **Remove This Menu** logged `Menu dropped inside its own callback` and `menus: removed the menu from its own handler`, and X-Plane carried on.
- **Failed:** `utilities::reentrant_command_handler_is_passed_on`: 3 calls, not 2. The library was right (all three inner calls were refused: three "already running" lines); the test's assumption was wrong. `XPLMCommandOnce` sends **three** phases, begin, one continue and end: the panicking-handler test, just before, logged three panics from one `once`. The test now checks the outer phases are exactly begin, continue, end; `Command::once` documents the three phases, and it's [SDK discrepancy 23](../../sdk-discrepancies.md#23-xplmcommandonce-sends-a-continue-phase-too). Row 7's expected count corrected to three.
- **To re-run:** row 5 (the test bench), for the corrected test.

**Run 2 (2026-12-14):** test bench 213 passed, 0 failed, including `utilities::reentrant_command_handler_is_passed_on`.

