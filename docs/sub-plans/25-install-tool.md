# Plugin build and install tool

From the task list in [TODO.md](../TODO.md) ("A Rust tool to build and install plugins").

**Status: in progress.** Decisions made 2026-12-10 (see [Decisions](#decisions-2026-12-10)); approved 2026-12-10; chunks 1–3 built (chunk 3 waits for an in-sim run).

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
- **Scenery:** the top-level folders in `Custom Scenery/`, including symlinks and Windows shortcuts that resolve to folders.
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

Written out in full (intended behaviour, setup, steps with expected results, what to capture) when chunk 4 is done. It will cover:

- `cargo xtask install ex0_testbench` installs globally, and the test bench runs.
- Reinstalling ex0 while X-Plane is running doesn't crash X-Plane (atomic replace), and **Reload plugins** loads the new build.
- ex13, ex17 and ex18 installed globally, into an aircraft and into a scenery package each find their assets.
- The picker: filtering, backspace, recent targets listed first, the chosen X-Plane folder printed.
- `--universal --release` produces a plugin that loads.
- No terminal (`cargo xtask install ex1_bare_bones < /dev/null | cat`) installs globally without prompting.

## Chunks

| # | Chunk | Status |
|---|---|---|
| 1 | Core crate: building (`cargo_metadata`, `--universal`), layout, atomic replace, assets, X-Plane folder resolution, global scope, `--out-dir`. Unit tests. | Done (2026-12-10): 21 unit tests. Checked with `--out-dir`: ex1 and ex17 build (ex17's `required-features` added automatically), and `check_exports.py` passes on the `.xpl`. `--universal` not yet run: `x86_64-apple-darwin` isn't installed on this Mac. |
| 2 | `xtask` with everything the Python script does; `.cargo/config.toml` alias. Switch CI's bundle job and the docs to `cargo xtask` (README, CONTRIBUTING, AGENTS.md, `docs/testbench.md`, doc comments in ex0, ex11, ex12, ex13, ex17 and ex18, `02-ci.md`). The Python script stays for now. | Done (2026-12-10). Parity checked on macOS: `--all --out-dir` gives the same files and assets as the Python script, and the same example list; `check_exports.py` passes on every plugin. CI's bundle job runs `cargo xtask install` (not yet run on GitHub). |
| 3 | ex13, ex17, ex18 find their assets from `plugin_path` (decision 2). Object and map icon paths must be relative to the X-Plane folder (`XPLMScenery.h`, `XPLMMap.h`), so the plugin folder is made relative to `get_system_path()`. Works in every scope, since aircraft and scenery are inside the X-Plane folder. | Code done (2026-12-10). `plugin_folder()` and `FilePathUtilities::xplane_relative_path` (decision 7), unit tests, test bench test `plugin::plugin_folder_holds_this_plugin`. ex13, ex17 and ex18 build their asset paths from them and still load in `plugin_start` (X-Plane knows the plugin's path there: ex17 logged `Some(…/Resources/plugins/ex17_jumping_giant/mac_x64/ex17_jumping_giant.xpl)`); ex17's thud and the test bench's beep use `plugin_folder()`. In-sim: the new test and the beep need a run with a fresh test bench; ex13, ex17, ex18 in an aircraft and a scenery package go in the chunk 4 checklist. |
| 4 | Aircraft and scenery scopes, picker, recent targets. Write the in-sim checklist. | Not started |
| 5 | After the Mac in-sim pass and a CI bundle run on all three platforms: delete `scripts/install_plugin.py` and remove what's left of its mentions. | Not started |

`scripts/check_exports.py` and `scripts/check_xplane_version.py` stay in Python. They could become subcommands later; that isn't part of this plan.

## Decision 7 (2026-12-10): asset helpers

The examples are separate crates, so finding "this plugin's folder" once means public API in `xplm-oxide` (additive, nothing renamed or removed):

- `plugin_folder() -> Option<PathBuf>` (`xplmwrap_plugin.rs`): `plugin_path` two levels up, `<folder>/<platform>/<name>.xpl` → `<folder>`.
- `FilePathUtilities::xplane_relative_path(&Path) -> Option<String>` (`xplmwrap_utilities.rs`): the path relative to `get_system_path()`, parts joined with `/`, for `load_object` and `IconSheet::new` (which want paths relative to the X-Plane folder). Needs native paths (on by default).

Checked first (2026-12-10): X-Plane knows the plugin's path during `plugin_start` (ex17 logged `plugin_path during plugin_start: Some(…)`), so ex13, ex17's object and ex18 keep loading there. ex17's diagnostic log line is removed.

Not known: whether X-Plane on Windows accepts the `/`-joined relative paths (it's the form X-Plane's own relative paths use). Needs a Windows in-sim run.

## Notes from chunks 1 and 2

- `cargo xplm-install` (no `--package`) builds the package whose folder contains the current folder, the innermost one, as cargo does. `cargo metadata --no-deps` alone would give the workspace's root package.
- An example's `required-features` are added by the library, so `cargo xplm-install --example …` gets them too, not just the xtask.
- `--global` comes with the other scope flags in chunk 4; until then every install is global.
- The library gained what the xtask needs, so the two front ends share it: `plugin_examples` (an example list in natural order), `Destination` (X-Plane or `--out-dir`, and what to print) and a `Display` for `Installed`.
- Adding `clap` also moved `syn` (3.0.3 → 3.0.10) and `proc-macro2` (1.0.106 → 1.0.107) in `Cargo.lock`: `clap_derive` 4.6.9 needs them.

## Still open

- The published name (decision 1), and when to publish the crate.
