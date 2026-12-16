# Publish the install tool as `cargo-xplm`

Rename the install tool from its working name, `cargo-xplm-install` (run as `cargo xplm-install`), to `cargo-xplm` (run as `cargo xplm install`), and publish it to crates.io. The user publishes; agents only prepare, as in [plan 33](33-first-crates-io-release.md).

**Status: done 2026-12-16. `cargo-xplm` 0.1.0 is on crates.io (tag `cargo-xplm-v0.1.0`).**

| Chunk | Status |
|---|---|
| 1. Rename to `cargo-xplm` | Done 2026-12-16: folder moved by the user (`git mv`); package `cargo-xplm`, library `cargo_xplm`; `cargo xplm install` (same options), bare `cargo xplm` prints help (exit 2); `[package.metadata.xplm]` with the old table still read and a warning (to rename it, or that it's ignored when both set `assets`); settings folder `cargo-xplm`, recent targets read from the old `xplm-install` folder until the first save; universal output under `target/cargo-xplm/`; library docs say it's internal. xtask, READMEs, crate docs, `AGENTS.md`, `CONTRIBUTING.md` and `RELEASING.md` use the new name (install lines still point at git until chunk 2). 8 new unit tests (329 with all features, 257 without); all AGENTS.md checks pass. |
| 2. Ready for crates.io | Done 2026-12-16: `publish = false` removed; `rust-version`, `repository`, `documentation`, `keywords`, `categories` and an `include` list (`.rs` files, README, CHANGELOG, licences); licence files copied in; new `crates/cargo-xplm/CHANGELOG.md` (`0.1.0 - Unreleased`). The tool's README installs from crates.io, says Windows and Linux are untested in X-Plane, has a "Moving from cargo-xplm-install" section and the library note, and links the repository with absolute URLs (they render on crates.io). The root README, the crate docs (`src/lib.rs`) and the workspace table use `cargo install cargo-xplm`. `RELEASING.md`: the tool's row, version bump, its own `cargo-xplm-vX.Y.Z` tag, publish steps, the fresh-install check; `cargo package` now excludes only `xtask`. `AGENTS.md` names its changelog. `cargo package -p cargo-xplm` (with `--allow-dirty` before the commit) packages 20 files and builds them; all AGENTS.md checks and `cargo deny check` pass. |
| 3. In-sim check (Mac), then publish | Done 2026-12-16: every checklist step passed (the user); published by the user, see [Release results](#release-results-2026-12-16). |

## Decisions (2026-12-16)

1. **Name:** `cargo-xplm`, run as `cargo xplm install`. Other subcommands can be added later (e.g. `new`, or a check of the oldest X-Plane a plugin loads in) without renaming again.
2. **When:** now, tested on a Mac only. The README says installs on Windows and Linux are built in CI but not yet tried in X-Plane.
3. **Plugins' settings:** `[package.metadata.xplm]` (was `[package.metadata.xplm-install]`). The old table is still read for now, with a warning saying to rename it.
4. **`cargo xplm` with no subcommand** prints help. It doesn't install.
5. **Settings folder:** `cargo-xplm` (was `xplm-install`, e.g. `~/Library/Application Support/xplm-install/`). If the new `recent.toml` doesn't exist yet, the recent targets are read from the old folder once. They're saved to the new one, and the old folder is left in place.
6. **The library:** it's published with the binary, since `xtask` uses it. Its docs and README say it's meant for the binary and this repository's `xtask`, and may change in any release. Semver applies to the command line and the `[package.metadata.xplm]` settings.

## What was found (2026-12-16)

- `cargo-xplm`, `cargo-xplm-install`, `cargo-xplane` and `xplm-install` are all free on crates.io.
- The tool doesn't depend on `xplm-oxide`, so it can be released on its own.
- **The name appears in:**
  - the crate's code and README;
  - `xtask` (path dependency, `use cargo_xplm_install`, README);
  - the root `Cargo.toml` (workspace members);
  - the root README, `src/lib.rs` (crate docs) and `src/wrappers/xplmwrap_plugin.rs` (one doc line);
  - `AGENTS.md`, `CONTRIBUTING.md`, `RELEASING.md` and `docs/TODO.md`.
  - Archived plans keep the old name, since they're history.
- **People who installed it from git** (`cargo install --git … cargo-xplm-install`) keep the old binary until they install `cargo-xplm`. The changelog and README say so, including `cargo uninstall cargo-xplm-install`.

## Chunk 1: rename to `cargo-xplm`

**User step first:** move the folder, so git records it as a rename:

```sh
git mv crates/cargo-xplm-install crates/cargo-xplm
```

**Then:**

- **Package and library:** the package becomes `cargo-xplm`, and the library `cargo_xplm`.
- **Workspace and xtask:** update the workspace `members`, and `xtask`'s dependency and `use` lines.
- **Command line (`main.rs`):**
  - The `clap` layout becomes `cargo xplm <subcommand>`, with `install` taking today's options unchanged.
  - With no subcommand, it prints help (`arg_required_else_help`).
  - Update the module docs and the `--help` text.
- **Metadata (`builder.rs`):**
  - `METADATA_TABLE` becomes `"xplm"`.
  - If only the old `xplm-install` table has `assets`, it's still used, and a warning asks for it to be renamed.
  - If both tables have it, `xplm` wins, and the warning says the old one is ignored.
  - The warning is printed the same way as the tool's other warnings.
- **Recent targets (`recent.rs`):**
  - The settings folder becomes `cargo-xplm`.
  - When the new file is missing, the old `xplm-install` file is read (decision 5).
- **The universal build's output folder** under `target/` becomes `cargo-xplm`.
- **Tests (unit tests, no X-Plane needed):**
  - `assets_are_read_from_the_xplm_table`
  - `old_xplm_install_table_still_works_with_a_warning`
  - `xplm_table_wins_over_the_old_one`
  - `recent_targets_fall_back_to_the_old_folder`
  - `recent_targets_are_saved_to_the_new_folder`
  - a `clap` test that the bare command asks for a subcommand (`Cargo::command().debug_assert()`, and that parsing `["cargo", "xplm"]` fails with help)
- **Docs:** update every current mention listed under "What was found".

## Chunk 2: ready for crates.io

- **`Cargo.toml`:**
  - Remove `publish = false`.
  - Add `repository`, `documentation`, `rust-version = "1.95"`, `keywords` (`x-plane`, `xplm`, `plugin`, `cargo-subcommand`, `flight-simulator`) and `categories` (`development-tools::cargo-plugins`, `game-development`).
  - Add an `include` list: `src/**/*.rs`, `README.md`, `CHANGELOG.md` and the licences, so no `.DS_Store` is packaged (the plan 33 lesson).
  - The version stays `0.1.0`.
- **Licence files:** copy `LICENSE-MIT` and `LICENSE-APACHE` into the crate, as was done for the macro.
- **`CHANGELOG.md` (new):** the tool's own changelog, with `## 0.1.0 - Unreleased`. It covers what it does, the rename from the git-only `cargo-xplm-install`, and the two old names still read (decisions 3 and 5).
- **The crate's README:**
  - Install with `cargo install cargo-xplm`.
  - Commands read `cargo xplm install …`.
  - Say that Windows and Linux installs are untested in X-Plane.
  - Add the library note (decision 6), the crates.io badge, and how to move from `cargo-xplm-install`.
- **The root README:** the quick start, "Building and installing" and the workspace table use `cargo install cargo-xplm`, and drop "not yet on crates.io".
- **`RELEASING.md`:**
  - Add `cargo-xplm` to the table. It has its own version and changelog, is released when it changes, and needs nothing else published first.
  - It's tagged `cargo-xplm-vX.Y.Z`.
  - The package command excludes only `xtask`.
  - Add a dry run and publish step for it.
- **Check:** `cargo package -p cargo-xplm`, plus the full AGENTS.md checks. `cargo deny check` too, since the published dependency set is new, though no dependency changes.

## Chunk 3: in-sim check (Mac), then publish

Agents can't run X-Plane. The user runs this checklist, then publishes.

### In-sim checklist

1. **Intended behaviour:**
   - `cargo xplm` with no subcommand prints help and installs nothing.
   - `cargo xplm install` builds and installs as `cargo xplm-install` did.
   - Assets come from `[package.metadata.xplm]`. The old table still works, with a warning.
   - The picker shows the recent targets saved by the old tool.
   - `cargo xtask install` is unchanged.
2. **Setup:**
   - X-Plane 12.4.4 on the Mac, not running.
   - The old tool installed (`cargo-xplm-install`), with at least one recent target.
   - A small test plugin project that uses an assets folder. A copy of `examples/ex13_instances` (which has assets) works, or any plugin with `[package.metadata.xplm-install] assets = "assets"`.
3. **Steps:**

| Done | Step | Action | Expected result |
|---|---|---|---|
| [x] | 3.1 | `cargo install --path crates/cargo-xplm` | Installs `cargo-xplm` into `~/.cargo/bin`. |
| [x] | 3.2 | `cargo xplm` | Prints help listing `install`; nothing is built. |
| [x] | 3.3 | `cargo xplm install --help` | The same options as the old tool (`--release`, `--global`, `--aircraft`, `--scenery`, `--out-dir`, `--universal`, …). |
| [x] | 3.4 | In the test project (still on the old `xplm-install` table): `cargo xplm install` | A warning asks you to rename the table to `[package.metadata.xplm]`. The picker lists your old recent targets first. |
| [x] | 3.5 | Choose **Globally** | Installs `<name>/mac_x64/<name>.xpl` and `<name>/assets/` into `Resources/plugins/`. |
| [x] | 3.6 | Rename the table to `[package.metadata.xplm]`, then `cargo xplm install --global` | No warning; the assets are installed again. |
| [x] | 3.7 | Start X-Plane | The plugin loads and finds its assets (as before the rename). |
| [x] | 3.8 | Quit X-Plane. In this repository: `cargo xtask install ex1_bare_bones --global` | Installs as before. |
| [x] | 3.9 | `cargo uninstall cargo-xplm-install` | Removes the old binary; `cargo xplm` still works. |

4. **If it fails, capture:**
   - the terminal output of the failing command;
   - for 3.7, `Log.txt`;
   - for 3.4, whether `~/Library/Application Support/xplm-install/recent.toml` exists.

### Publish (the user)

- Date the tool's changelog, then commit and merge `dev` into `master`, as in `RELEASING.md`.
- `cargo publish -p cargo-xplm --dry-run`, then `cargo publish -p cargo-xplm`, then tag `cargo-xplm-v0.1.0`.
- **After:** in a new folder, run `cargo install cargo-xplm`, then `cargo xplm --version`. Check the crates.io page and docs.rs.

## Release results (2026-12-16)

- **Published:** `cargo-xplm` 0.1.0 is on crates.io, published by the user from `dev` at commit 297f104 (not from `master`), and tagged `cargo-xplm-v0.1.0` there.
- **The published copy's CHANGELOG** still says `0.1.0 - Unreleased`, since it wasn't dated before publishing. Dated afterwards in the repository; the next release's package will have it right.
- **Fresh install:** `cargo install cargo-xplm` into an empty folder built 0.1.0. `cargo xplm --version` printed `cargo-xplm 0.1.0`, and `cargo xplm` printed the help.
- **docs.rs:** not built yet when checked (404 shortly after publishing).
- **A new crates.io token** was needed: the old one was limited to `xplm-oxide*`. `RELEASING.md`'s first-time setup now lists both patterns.

## Not in this plan

- New subcommands (`new`, a version check). The name leaves room for them.
- Trying installs on Windows and Linux in X-Plane (no machine available; see the TODO list).
- Releasing `xplm-oxide` again: nothing in it changes except one doc line, which can wait for its next release.
