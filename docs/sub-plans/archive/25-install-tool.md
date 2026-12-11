# Plugin build and install tool

From the task list in [TODO.md](../../TODO.md) ("A Rust tool to build and install plugins").

**Status: done** (2026-12-10). Decisions made 2026-12-10 (see [Decisions](#decisions-2026-12-10)); [in-sim checklist](#in-sim-checklist-mac) passed 2026-12-10; CI run 48628460657 built the bundles with `cargo xtask install` on all three platforms (after [plan 26](26-ci-green.md) fixed CI), and `scripts/install_plugin.py` is deleted. The published name and publishing are a separate task in the TODO list.

## Goal

Replace `scripts/install_plugin.py` with a Rust tool that builds a plugin and installs it into X-Plane: globally, into an aircraft, or into a scenery package. One implementation serves this repository's examples (through `cargo xtask`) and, later, crate users' own plugins (as a published cargo subcommand).

## Decisions (2026-12-10)

1. **Name:** decided later. The working name is `cargo-xplm-install`, run as `cargo xplm-install`. A crate named `cargo-<x>` is run as `cargo <x>`, so the tool installs by default, with no inner `install` subcommand (`cargo xplm-install install` would read badly). Settle the name before publishing.
2. **Example assets:** ex13, ex17 and ex18 find their assets next to the plugin (from `plugin_path`), not at a fixed `Resources/plugins/<name>/assets/` path, so they work in every scope.
3. **No scope flag and no terminal** (CI, scripts): install globally, as the Python script does. The picker appears only when stdin and stdout are a terminal.
4. **Retiring the Python script:** delete it after a Mac in-sim pass and a manual CI bundle run that passes on all three platforms. Installs into X-Plane on Windows and Linux stay untested until a machine is available.
5. **Dependencies (approved):** `clap` (derive), `inquire`, `directories`, `serde` + `toml`, `cargo_metadata`. Only the new crates use them, not `xplm-oxide`. `cargo deny check` runs when they're added.
6. **Users' plugin assets:** declared in the plugin's `Cargo.toml`:

   ```toml
   [package.metadata.xplm-install]
   assets = "assets"   # copied to <plugin folder>/assets/
   ```

## Crates

| Crate | Path | Role |
|---|---|---|
| `cargo-xplm-install` (working name) | `crates/cargo-xplm-install/` | Library with the build/install logic, plus the `cargo-xplm-install` binary (`clap`). |
| `xtask` | `xtask/` | `publish = false`. Thin wrapper for the examples; calls the library. |

- Neither depends on `xplm-oxide` or `xplm-oxide-sys`, so `cargo xtask` doesn't run bindgen or link XPLM.
- Both use `[lints] workspace = true`, so the no-panic rules apply. Clippy's `exit` lint is denied, so `main` returns `ExitCode` instead of calling `process::exit`. A command-line tool's output goes to stdout and stderr; the `log!` rule is for plugins.
- `.cargo/config.toml` (new) adds the alias:

  ```toml
  [alias]
  xtask = "run --package xtask --"
  ```

## Behaviour

### Building

- `cargo build` with `--message-format=json-render-diagnostics`, read with `cargo_metadata`. This gives the exact path of the built library, without assuming where the target folder is. Cargo's own diagnostics still show as usual.
- **What to build:** the package's `cdylib` by default. `-p <package>`, `--example <name>`, `--release` and `--features <list>` are passed through to cargo.
- **macOS `--universal`:** build for `aarch64-apple-darwin` and `x86_64-apple-darwin`, then join the two with `lipo -create`. If a target is missing, the error suggests `rustup target add`.

### Plugin layout

X-Plane 11+ layout, the same as the Python script and CI:

```
<plugins folder>/<name>/mac_x64/<name>.xpl   (macOS: lib<name>.dylib renamed)
<plugins folder>/<name>/win_x64/<name>.xpl   (Windows: <name>.dll renamed)
<plugins folder>/<name>/lin_x64/<name>.xpl   (Linux: lib<name>.so renamed)
<plugins folder>/<name>/assets/              (if the plugin has assets)
```

`<name>` is the cargo target name.

- **Atomic replace:** write to a temporary file in the destination folder, then rename it over the old `.xpl`. On macOS this gives the file a new inode, so a running X-Plane that has the old plugin loaded isn't killed for a code-signature mismatch. If the file is in use (Windows), the error says to quit X-Plane or disable the plugin.
- **Assets:** the folder from `[package.metadata.xplm-install] assets` (users' plugins) or `examples/<name>_assets/` (examples) is copied to `<name>/assets/`. Files are overwritten; files removed from the source are left in place.
- `--out-dir <path>`: write the same layout under `<path>` instead of an X-Plane folder (CI bundles). No X-Plane folder is needed.
- Afterwards, print the full install path.

### Finding the X-Plane folder

First match wins:

1. `--xplane <path>`
2. the `XPLANE_DIR` environment variable
3. the installer's list of X-Plane 12 installs, `x-plane_install_12.txt` (one path per line):
   - macOS: `~/Library/Preferences/`
   - Linux: `~/.x-plane/`
   - Windows: `%LOCALAPPDATA%\`
4. `~/X-Plane 12` (`C:\X-Plane 12` on Windows), as the Python script does.

- A folder counts as X-Plane if it contains `Resources/plugins/`.
- From the installer list, the first valid folder is used. If there are several and the picker is in use, the user chooses.
- Always print which X-Plane folder was chosen and why (flag, variable, installer file, default).
- X-Plane 11's `x-plane_install_11.txt` isn't read: the crate supports X-Plane 12 only.

### Install scopes

| Scope | Destination | Flag |
|---|---|---|
| Global | `Resources/plugins/` | `--global` |
| Aircraft | `Aircraft/<path>/plugins/` | `--aircraft <path>` |
| Scenery | `Custom Scenery/<package>/plugins/` | `--scenery <package>` |

- **Aircraft:** any folder under `Aircraft/` that contains an `.acf` file (aircraft are nested, e.g. `Aircraft/Laminar Research/Cessna 172 SP/`). Several `.acf` files in one folder are one aircraft. `--aircraft` takes the path under `Aircraft/`, since folder names alone aren't unique.
- **Scenery:** the top-level folders in `Custom Scenery/`, including symlinks (and Windows junctions) to folders. Windows `.lnk` shortcuts and macOS Finder aliases are files, so they're skipped: resolving them would need another dependency (changed in chunk 4).
- **No scope flag:** the picker if there's a terminal (decision 3), otherwise global.

### Picker

- `inquire` `Select`: it filters again on every keystroke, backspace included. Fuzzy matching by default; `--exact` switches to plain substring matching.
- First the scope (Global / Aircraft / Scenery), then the aircraft or scenery package. Recent targets are listed first.
- `ratatui` was considered and left out: a full-screen browser isn't needed.

### Recent targets

- The last 5 install targets (X-Plane folder, scope, path), newest first, without repeats.
- Stored in `recent.toml` in the OS config folder (`directories::ProjectDirs`). This is runtime state outside the repository; nothing is tracked.
- Written only after a successful install. A missing or unreadable file means no recent targets, with a warning; it never stops an install.

### xtask (examples)

`cargo xtask install <example> [--release] [--universal] [--xplane <path>] [scope flags]`, plus:

- `cargo xtask install --all --release --out-dir dist` builds every example (CI).
- `cargo xtask install` with no example lists them in natural order (ex2 before ex10).
- Each example's `required-features` are read from `cargo metadata` and passed to cargo.
- Assets come from `examples/<name>_assets/`.

## Testing

- **Unit tests** (each with its own temporary folder, no network, no shared state):
  - the installer file: several paths, blank lines, invalid entries skipped;
  - the X-Plane folder resolution order;
  - finding aircraft (nested folders, several `.acf` files in one folder) and scenery packages;
  - the destination path for each scope and platform;
  - the atomic replace (the old file is replaced; no temporary file is left after an error);
  - copying assets;
  - the recent list (order, no repeats, limit, unreadable file);
  - reading `[package.metadata.xplm-install]`;
  - natural sort of example names.
- **Not automated:** the picker (needs a terminal), the cargo build and `lipo`. Checked by hand in the checklist.
- **CI:** a manual bundle run (the Run workflow button) on all three platforms checks building and the layout on Windows and Linux.

## In-sim checklist (Mac)

**Passed 2026-12-10** (all items, reported by the user). Item 4 answers the open question: X-Plane 12.4.4 loads a plugin from a scenery package's `plugins/` folder, and ex18 found its icon sheet there.

Run at the end of chunk 4, on a Mac with X-Plane 12.4.4 and the `dev` branch with chunks 1–4. The commands run in the repository folder, in Terminal (the picker needs a real terminal).

**Common setup:** quit X-Plane unless a step says otherwise. Note which X-Plane folder the tool prints in step 1.1; the other steps use the same one. The recent targets are kept in `~/Library/Application Support/xplm-install/recent.toml`; delete it first for a clean start.

**If anything fails, capture:** the terminal output, `Log.txt` (X-Plane's folder), and for the test bench its result file and the `[testbench]` lines.

### 1. The picker

**Intended behaviour:** with no scope flag and a terminal, the tool asks where to install: recent targets first, then Global, An aircraft…, A scenery package…. Typing filters each list on every keystroke (fuzzy; `--exact` makes it a plain substring); backspace widens it again. Esc cancels without installing. Nothing is installed into a folder that doesn't hold an aircraft.

1. Run `cargo xtask install ex1_bare_bones`. **Expected:** the first lines say `X-Plane: <folder> (from …)`, naming where it was found (the installer's list, `XPLANE_DIR`, or the default). Then a list: `Global (Resources/plugins)`, `An aircraft…`, `A scenery package…` (no `Recent:` rows with a fresh `recent.toml`).
2. Choose **An aircraft…** and type `172`. **Expected:** the list shrinks to the Cessna 172 (and any other aircraft matching). Press backspace three times: the full list is back.
3. Type `172` again and press Enter on `Laminar Research/Cessna 172 SP`. **Expected:** `Installing: aircraft Laminar Research/Cessna 172 SP`, then `Installed ex1_bare_bones as:` a path ending `Aircraft/Laminar Research/Cessna 172 SP/plugins/ex1_bare_bones/mac_x64/ex1_bare_bones.xpl`.
4. Run `cargo xtask install ex1_bare_bones` again. **Expected:** the first row is `Recent: aircraft Laminar Research/Cessna 172 SP`. Press Esc. **Expected:** `error: cancelled; nothing was installed`, and no build ran.
5. Run `cargo xtask install ex1_bare_bones --exact`, choose **An aircraft…**, type `lr172`. **Expected:** no rows (it's not a substring of any name). Without `--exact`, the same typing matches `Laminar Research/Cessna 172 SP` (fuzzy). Esc to cancel.
6. **Clean-up:** delete `Aircraft/Laminar Research/Cessna 172 SP/plugins/ex1_bare_bones/` (and the aircraft's `plugins/` folder, if the tool created it).

### 2. No terminal

**Intended behaviour:** without a terminal (CI, scripts) there's no prompt, and the install is global.

1. Run `cargo xtask install ex1_bare_bones < /dev/null | cat`. **Expected:** no prompt; `Installing: global (Resources/plugins)`; installed under `Resources/plugins/ex1_bare_bones/mac_x64/`.
2. Run `cargo xtask install ex1_bare_bones --aircraft "No Such Plane"`. **Expected:** `error: no aircraft at …/Aircraft/No Such Plane (a folder under Aircraft/ that holds an .acf file)`, and no build.

### 3. A plugin in an aircraft (ex13)

**Intended behaviour:** a plugin in an aircraft's `plugins/` folder loads with that aircraft only, and finds its assets in its own folder (plan 25 decision 2).

1. **Setup:** if `Resources/plugins/ex13_instances/` exists, move it out of `Resources/plugins/` (so only the aircraft's copy can load). Run `cargo xtask install ex13_instances --aircraft "Laminar Research/Cessna 172 SP"`. **Expected:** the `.xpl` and `assets/` (giant.obj and two PNGs) under the aircraft's `plugins/ex13_instances/`.
2. Start X-Plane and a flight in the Cessna 172 SP. **Expected:** the giants appear ahead of the aircraft; **Plugins → Instances Example** exists; `Log.txt` has no `ex13_instances: could not load` or `can't find this plugin's folder` line.
3. Change aircraft to another one. **Expected:** the Instances Example menu goes away (the plugin is unloaded with the aircraft).
4. **Clean-up:** quit X-Plane, delete the aircraft's `plugins/ex13_instances/`, and move the global copy back if you moved one.

### 4. A plugin in a scenery package (ex18)

**Intended behaviour:** a plugin in a scenery package's `plugins/` folder loads with the package and finds its icon sheet. (Confirmed by this item, 2026-12-10: X-Plane 12.4.4 loads plugins from scenery packages.)

1. **Setup:** move `Resources/plugins/ex18_map_trail/` out of `Resources/plugins/` if it exists. Run `cargo xtask install ex18_map_trail` and pick **A scenery package…**, then any package (for example one you use at the airport you'll fly from). **Expected:** installed under `Custom Scenery/<package>/plugins/ex18_map_trail/`, with `assets/trail_icons.png`.
2. Start X-Plane and a flight. **Expected:** **Plugins → Map Trail Example** exists. Open the map: the **Breadcrumb trail** layer is listed and draws the arrow icon at the aircraft (not a blank or missing icon). `Log.txt` has no `map_trail: bad icon sheet path` or `can't find this plugin's folder` line. Note whether `Log.txt` mentions the plugin being loaded from the scenery package.
3. **If the plugin doesn't load at all:** capture `Log.txt` and the package's name; that answers the open question above.
4. **Clean-up:** quit X-Plane, delete `Custom Scenery/<package>/plugins/ex18_map_trail/`, and move the global copy back if you moved one.

### 5. ex17 and the test bench, globally

**Intended behaviour:** global installs still work, and the plan 25 chunk 3 changes pass in-sim.

1. Run `cargo xtask install ex17_jumping_giant --global` and `cargo xtask install ex0_testbench --global`. Start X-Plane and a flight. **Expected:** ex17's giant jumps and its thud is heard (`jumping_giant: loaded the thud` in `Log.txt`).
2. Run the whole test bench. **Expected:** everything passes, including `plugin::plugin_folder_holds_this_plugin` and `sound::beep_plays_and_completes` (the beep is heard).

### 6. Reinstalling while X-Plane runs

**Intended behaviour:** the `.xpl` is replaced atomically, so a running X-Plane that has it loaded isn't killed.

1. With X-Plane still running from step 5, run `cargo xtask install ex0_testbench --global`. **Expected:** it installs; X-Plane keeps running.
2. In the test bench, use **Reload plugins**. **Expected:** the test bench loads again (its start-up lines in `Log.txt` after the reload), and a run passes.

### 7. Universal build (optional)

Needs `rustup target add x86_64-apple-darwin` first (changes your Rust setup, not the repository).

1. Run `cargo xtask install ex1_bare_bones --global --release --universal`. **Expected:** two `cargo build` lines (aarch64 and x86_64) and a `lipo` line; `lipo -archs` on the installed `.xpl` prints `x86_64 arm64`.
2. Start X-Plane. **Expected:** ex1 loads (its line in `Log.txt`).

## Chunks

| # | Chunk | Status |
|---|---|---|
| 1 | Core crate: building (`cargo_metadata`, `--universal`), layout, atomic replace, assets, X-Plane folder resolution, global scope, `--out-dir`. Unit tests. | Done (2026-12-10): 21 unit tests. Checked with `--out-dir`: ex1 and ex17 build (ex17's `required-features` added automatically), and `check_exports.py` passes on the `.xpl`. `--universal` not yet run: `x86_64-apple-darwin` isn't installed on this Mac. |
| 2 | `xtask` with everything the Python script does; `.cargo/config.toml` alias. Switch CI's bundle job and the docs to `cargo xtask` (README, CONTRIBUTING, AGENTS.md, `docs/testbench.md`, doc comments in ex0, ex11, ex12, ex13, ex17 and ex18, `02-ci.md`). The Python script stays for now. | Done (2026-12-10). Parity checked on macOS: `--all --out-dir` gives the same files and assets as the Python script, and the same example list; `check_exports.py` passes on every plugin. CI's bundle job runs `cargo xtask install` (not yet run on GitHub). |
| 3 | ex13, ex17, ex18 find their assets from `plugin_path` (decision 2). Object and map icon paths must be relative to the X-Plane folder (`XPLMScenery.h`, `XPLMMap.h`), so the plugin folder is made relative to `get_system_path()`. Works in every scope, since aircraft and scenery are inside the X-Plane folder. | Code done (2026-12-10). `plugin_folder()` and `FilePathUtilities::xplane_relative_path` (decision 7), unit tests, test bench test `plugin::plugin_folder_holds_this_plugin`. ex13, ex17 and ex18 build their asset paths from them and still load in `plugin_start` (X-Plane knows the plugin's path there: ex17 logged `Some(…/Resources/plugins/ex17_jumping_giant/mac_x64/ex17_jumping_giant.xpl)`); ex17's thud and the test bench's beep use `plugin_folder()`. In-sim: the new test and the beep need a run with a fresh test bench; ex13, ex17, ex18 in an aircraft and a scenery package go in the chunk 4 checklist. |
| 4 | Aircraft and scenery scopes, picker, recent targets. Write the in-sim checklist. | Done (2026-12-10); in-sim checklist passed. Documented: [crates/cargo-xplm-install/README.md](../../../crates/cargo-xplm-install/README.md), [xtask/README.md](../../../xtask/README.md); the main README's Quick start, Building and installing, and Examples sections; the `xplm-oxide` crate docs; CONTRIBUTING, AGENTS.md and `docs/testbench.md`. |
| 5 | After the Mac in-sim pass and a CI bundle run on all three platforms: delete `scripts/install_plugin.py` and remove what's left of its mentions. | Done (2026-12-10; CI run 48628460657). Archived plans keep their `install_plugin.py` commands as history. |

`scripts/check_exports.py` and `scripts/check_xplane_version.py` stay in Python. They could become subcommands later; that isn't part of this plan.

## Decision 7 (2026-12-10): asset helpers

The examples are separate crates, so finding "this plugin's folder" once means public API in `xplm-oxide` (additive, nothing renamed or removed):

- `plugin_folder() -> Option<PathBuf>` (`xplmwrap_plugin.rs`): `plugin_path` two levels up, `<folder>/<platform>/<name>.xpl` → `<folder>`.
- `FilePathUtilities::xplane_relative_path(&Path) -> Option<String>` (`xplmwrap_utilities.rs`): the path relative to `get_system_path()`, parts joined with `/`, for `load_object` and `IconSheet::new` (which want paths relative to the X-Plane folder). Needs native paths (on by default).

Checked first (2026-12-10): X-Plane knows the plugin's path during `plugin_start` (ex17 logged `plugin_path during plugin_start: Some(…)`), so ex13, ex17's object and ex18 keep loading there. ex17's diagnostic log line is removed.

Not known: whether X-Plane on Windows accepts the `/`-joined relative paths (it's the form X-Plane's own relative paths use). Needs a Windows in-sim run.

## Notes from chunks 1 to 4

- `cargo xplm-install` (no `--package`) builds the package whose folder contains the current folder, the innermost one, as cargo does. `cargo metadata --no-deps` alone would give the workspace's root package.
- An example's `required-features` are added by the library, so `cargo xplm-install --example …` gets them too, not just the xtask.
- `--global` comes with the other scope flags in chunk 4; until then every install is global.
- The library gained what the xtask needs, so the two front ends share it: `plugin_examples` (an example list in natural order), `Destination` (X-Plane or `--out-dir`, and what to print) and a `Display` for `Installed`.
- Chunk 4: `Destination` moved to its own module; scopes are named `aircraft <path>` / `scenery package <name>` in the output. Without a terminal, if the installer lists several X-Plane folders, the first valid one is used (as before); with one, the picker asks.
- Chunk 4: adding `serde` moved it from 1.0.229 (yanked, which `cargo deny` reported) to 1.0.230. The three `serde_json` 1.0.154 advisories are still there (not part of this plan).
- Adding `clap` also moved `syn` (3.0.3 → 3.0.10) and `proc-macro2` (1.0.106 → 1.0.107) in `Cargo.lock`: `clap_derive` 4.6.9 needs them.

## Still open

- The published name (decision 1), and when to publish the crate.
