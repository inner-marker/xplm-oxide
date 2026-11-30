# Minimum X-Plane version

Decide which X-Plane versions a plugin built with xplm-oxide runs on, and what happens on an older X-Plane when a plugin uses a newer SDK function. From the bug in [TODO.md](../../TODO.md#bugs), found while planning [05-instance.md](05-instance.md).

**Status: done.** Approved 2026-11-24; in-sim checklist passed 2026-11-25 on X-Plane 12.4.4 RC (every step; all tests pass). Chunk 1 (Windows and Linux) wasn't done, as only a Mac is available and CI is off; it's carried to [TODO.md](../../TODO.md) as an open item.

## Status

| Chunk | Status |
| --- | --- |
| 1. Confirm the import behaviour on Windows and Linux | **Not done; carried to `docs/TODO.md`**: planned via CI (the "Check X-Plane versions" step of the Windows and Linux `bundle` jobs), but CI is disabled since 2026-11-25 (artifact storage limit) |
| 2. Cargo features and `cfg` gates | Done (fmt, clippy, tests and docs clean at every level; 1 new unit test). The per-item "Requires" doc lines from chunk 4 were added here too |
| 3. `SdkVersion`, `require_sdk_version` and `Plugin::MINIMUM_SDK` | Done (3 unit tests; 1 test bench test, needs an in-sim run) |
| 4. Documentation: README, root rustdoc, `AGENTS.md`, `PROGRESS.md` | Done (per-item lines in chunk 2) |
| 5. `scripts/check_xplane_version.py` | Done (checked on macOS; Windows and Linux untested) |
| 6. CI: check every feature level | Done (`sdk-levels` job; version step in `bundle`); not run yet: CI is disabled. Its commands pass locally |
| 7. In-sim test, checklist, close the bug | Done: checklist passed 2026-11-25 on X-Plane 12.4.4 RC; TODO bug closed |

## What we know

### SDK versions and the X-Plane they need

From the release notes in `crates/xplm-oxide-sys/SDK/README.txt`:

| SDK (guard macro) | Needs X-Plane | Adds (relevant here) |
| --- | --- | --- |
| 4.0 (`XPLM400`) | 12.04 (12.00 if no weather, sound or dataref introspection) | avionics, sound, weather, dataref introspection |
| 4.1 (`XPLM410`) | 12.1.0 | FMS flight plan functions |
| 4.2 (`XPLM420`) | 12.3.0 | `XPLMInstanceSetPositionDouble`, `XPLMInstanceSetAutoShift`, weather extensions, more cursor and texture enum values |
| 4.3 (`XPLM430`) | 12.4.0 | `XPLMInitFlight`, `XPLMUpdateFlight` |
| 4.4 (`XPLM440`) | 12.4.4 | Panel Graphics, window content types, `XPLMCreateInstanceEx`, coordinate spaces, `XPLMReloadThisPlugin`, `XPLMGetModifierKeys`, CEF |

`build.rs` defines every guard up to `XPLM440`, so the bindings declare all 389 SDK functions. By the innermost guard around each declaration: 174 are older than any guard, 58 are in 2.x and 3.x guards, and 157 are in 4.x guards (4.0: 17, 4.1: 31, 4.2: 8, 4.3: 2, 4.4: 99).

SDK erratum: X-Plane 12.4.0 reports XPLM version 421, though it has all the 4.3 functions. 12.4.1 and later report 430.

### A plugin imports only what it calls (checked on macOS)

Debug builds of the examples (`nm -u` on each `.dylib`), counting imports newer than 4.0:

| Plugin | XPLM imports | Newer than 4.0 |
| --- | --- | --- |
| `ex1_bare_bones` | 3 | 0 |
| `ex4_commands` | 8 | 0 |
| `ex7_menus` | 18 | 1 (`XPLMReloadThisPlugin`, 4.4) |
| `ex13_instances` | 27 | 2 (`XPLMInstanceSetPositionDouble` 4.2, `XPLMCreateInstanceEx` 4.4) |
| `ex11_imgui` | 35 | 10 (all 4.4: textures, draw calls, transforms, modifier keys, touch) |
| `ex12_panel_graphics` | 34 | 21 (all 4.4) |
| `ex0_testbench` | 200 | 100 |

The linker drops wrappers a plugin never calls, so the crate itself doesn't raise the minimum. **A plugin's minimum X-Plane version is set by the newest SDK function it calls.** But a missing import stops the whole plugin loading, before `XPluginStart`, with only an OS loader error in `Log.txt`, and nothing tells the author which version they now need.

### What in the crate is newer than 4.0

Functions called, by wrapper module (from the header guards):

| Module | 4.1 | 4.2 | 4.3 | 4.4 |
| --- | --- | --- | --- | --- |
| `xplmwrap_navigation` | 13 FMS flight plan functions; the flight plan enum | | | |
| `xplmwrap_instance` | | `set_position_double`, `set_auto_shift` | | `InstanceBuilder` (`XPLMCreateInstanceEx`), `CoordinateSpace`, `set_coordinate_space` |
| `xplmwrap_defs` | | the nine `Rotate*` cursor values | | `CAPS_LOCK` key flag |
| `xplmwrap_display` | | | | `Window` and everything for it (`XPLMCreateWindow_t` with `contentType`, `WindowContentType`, touch), `get_modifier_keys` |
| `xplmwrap_panel_graphics` | | | | the whole module (81 functions) |
| `xplmwrap_plugin` | | | | `reload_this_plugin` |
| `imgui` | | | | the whole module (built on Panel Graphics and `Window`) |

4.0's dataref introspection (`XPLMCountDataRefs` and friends, in `xplmwrap_data_access`) is the newest thing below that, so the floor without any feature is **X-Plane 12.04**.

**`Window` needs 4.4.** It always creates a Panel Graphics window, and the crate doesn't wrap the old OpenGL drawing (deprecated; see `PROGRESS.md`). So below 12.4.4 a plugin can't draw a window with xplm-oxide. Menus, commands, datarefs, flight loops and the rest still work.

**Struct sizes.** Newer SDKs grow some structs, and the bindings have the 4.4 layout. Of the structs the crate fills in, the ones that grew after 4.0 (`XPLMCreateWindow_t`, `XPLMCreateInstance_t`, `XPLMDrawInfoDouble_t`) are only used by 4.2 or 4.4 code, so they're gated with it. Future wrappers (weather, avionics) will need the older size below their level; that's for their own plans.

## Design

### Features (option B)

In the root crate's `Cargo.toml`, one feature per SDK level from 4.1, each enabling the one below:

```toml
[features]
default = ["xplm440"]
xplm410 = []            # X-Plane 12.1.0
xplm420 = ["xplm410"]   # X-Plane 12.3.0
xplm430 = ["xplm420"]   # X-Plane 12.4.0
xplm440 = ["xplm430"]   # X-Plane 12.4.4
imgui = ["dep:dear-imgui-rs", "xplm440"]
```

- Named after the SDK's own guard macros, so a wrapper's gate matches the header it wraps.
- Default all on, so nothing changes for existing plugins.
- A plugin for an older X-Plane uses `default-features = false, features = ["xplm420"]`. With no level at all it targets 12.04.
- Each item in the table above gets `#[cfg(feature = "xplm4N0")]`: functions, methods, enum variants, constants and types. The re-exports and `prelude` follow automatically. Using a gated item without its feature is a compile error ("cannot find…"); the docs say which feature to enable.
- The `xplm-oxide-sys` crate doesn't change: it keeps declaring everything, and unused declarations aren't imported.
- Examples that need a level get `required-features` in `Cargo.toml`, so `cargo build --examples --no-default-features` skips them instead of failing.

### Version check (the approved helper)

In `xplmwrap_utilities`, next to `get_versions()`:

```rust
/// An XPLM SDK level, and the X-Plane version that first has it.
pub enum SdkVersion { V400, V410, V420, V430, V440 }

impl SdkVersion {
    /// The newest level enabled by this build's features (`V400` with none).
    pub const ENABLED: SdkVersion = …;
    /// The X-Plane version that first supports this level, e.g. "12.4.4".
    pub fn xplane_version(self) -> &'static str;
}

/// Checks the running X-Plane supports `minimum`.
///
/// # Errors
/// `SdkVersionError` (with the running and required versions) if it doesn't.
pub fn require_sdk_version(minimum: SdkVersion) -> Result<(), SdkVersionError>;
```

- **Refusing to start** (decided 2026-11-24, after finding that `plugin_start` returns nothing): a provided trait constant, `const MINIMUM_SDK: SdkVersion = SdkVersion::V400;` on `Plugin`. The generated `XPluginStart` (`run_plugin_start`) checks it before storing the plugin or calling `plugin_start`. If X-Plane is too old, it logs e.g. "My Plugin: needs X-Plane 12.3.0 (XPLM 4.2); this X-Plane reports version 12102 (XPLM 4.1.2). Not starting." and reports failure, so X-Plane doesn't run the plugin. Not breaking: the default is the crate's floor.
- **Not automatic from the features.** With the default features, `ENABLED` is 4.4 for every plugin, including ones that call nothing newer than 4.0; using it as the default minimum would refuse those on an older X-Plane for no reason. A plugin built with a lower level sets `MINIMUM_SDK` to match.
- It only helps if the plugin *loads*, so it's for plugins whose features match what they call. The docs say so.
- `require_sdk_version(SdkVersion::V400)` returns `Ok` without calling X-Plane: every X-Plane the crate runs in has 4.0. This also keeps `run_plugin_start` usable in unit tests, where calling XPLM hangs.
- The comparison is a pure function, unit tested, and handles the erratum (12.4.0 reports 421 but has 4.3).

### Documentation (option A)

- **README:** a section "X-Plane versions and Cargo features":
  - the rule: a plugin needs the X-Plane version of the newest function it calls;
  - the feature table, with each level's X-Plane version and what it adds;
  - how to target an older X-Plane (`default-features = false`), and that `Window` and `imgui` need 12.4.4;
  - `require_sdk_version`;
  - the checking script.

  The "X-Plane 12.4.4 or newer" requirement becomes "12.04 or newer; 12.4.4 for the default features".
- **Root rustdoc** (`src/lib.rs`): the "Cargo features" table gains the four levels, with a short version of the README section and a link to it.
- **Per item:** each gated item's doc comment gets a line "Requires X-Plane 12.3.0 (XPLM 4.2, feature `xplm420`)." This works on stable rustdoc. Also `doc(cfg)` badges on docs.rs, if the nightly feature is right for the pinned toolchain when we get there (adds `[package.metadata.docs.rs]` to `Cargo.toml`). I'll check that and report before adding it.
- **`AGENTS.md`:** a code rule that new wrappers newer than 4.0 are gated by their SDK guard's feature, and the new CI check command.
- **`PROGRESS.md`:** a note on the feature for each 🆕 section.

### Checking script (option A)

`scripts/check_xplane_version.py <built plugin>`:
- reads the header guards from `crates/xplm-oxide-sys/SDK/CHeaders`, so it stays right when the SDK is updated;
- lists the plugin's XPLM imports by SDK level, and prints its minimum X-Plane version;
- uses `nm` on macOS and Linux, and `dumpbin /imports` on Windows (if chunk 1 shows imports work the same there).

## As built

Chunk 2:

- `raw_enum!` (`src/wrappers/mod.rs`) accepts `#[cfg(...)]` after a variant's doc comment and repeats it on the variant's entries in `ALL`, `as_raw` and `from_raw`. Used for the 21 cursors new in 4.2. Test: `newer_cursors_are_unknown_without_their_feature`.
- Gated: `xplmwrap_navigation` flight plans (`xplm410`); `Instance::set_position_double` and `set_auto_shift` (`xplm420`); `CoordinateSpace`, `InstanceBuilder`, `Instance::builder` and `set_coordinate_space`, the window section of `xplmwrap_display`, `WindowContentType`, `get_modifier_keys`, the caps-lock flag, `reload_this_plugin` and the whole `xplmwrap_panel_graphics` module (`xplm440`). Imports used only by gated code have their own gated `use`.
- Not gated: pure-Rust types the gated functions take (`ObjectDrawInfoDouble`, `FmsEntry`) and the `InstanceError` variants only 4.4 code returns. They call nothing.
- Examples: `required-features` on `ex7_menus` (its reload item), `ex12_panel_graphics` and `ex13_instances` (`xplm440`), and `ex10_navigation` (`xplm410`). `ex0` and `ex11` already need `imgui`, which now turns on `xplm440`.
- Rustdoc can't link to a gated item from documentation that's always built, so those six links are now plain code names with the version (e.g. the `xplmwrap_display` module docs). The `AGENTS.md` rule in chunk 4 should say this.

Chunk 3:

- `SdkVersion` (`V400` … `V440`, ordered, with `ENABLED`, `xplm_version()`, `xplane_version()` and `Display`), `SdkVersionError` (public fields: `required`, `running_xplm`, `running_xplane`) and `require_sdk_version` are in `xplmwrap_utilities`, next to `get_versions()`.
- `Plugin::MINIMUM_SDK`, checked first in `run_plugin_start` (`src/plugin.rs`).
- Unit tests: `sdk_levels_are_supported_by_their_own_and_newer_versions`, `xplane_12_4_0_reporting_421_counts_as_xplm_4_3`, `version_error_names_both_versions`. Test bench: `utilities::running_xplane_meets_every_enabled_sdk_level`.
- Found while testing: calling XPLM from a unit test (outside X-Plane) hangs rather than failing, so `plugin::tests::entry_points_run_the_lifecycle_in_order` hung until the `V400` shortcut above.

Chunk 4:

- README: "Requirements" now says 12.4.4 with the default features, older with fewer; the "Cargo features" table has the four levels; a new "X-Plane versions and Cargo features" section (the rule, targeting an older X-Plane, `MINIMUM_SDK`, `require_sdk_version`, limits, untested on older versions); which examples need which feature; the `--no-default-features` test and clippy runs.
- Root rustdoc (`src/lib.rs`): the features table with the levels, and an "X-Plane versions" section linking to the README.
- `AGENTS.md`: an "SDK levels" code rule (gate by the header's guard, the "Requires" doc line, `raw_enum!` `cfg`, gated imports, no links to gated items from ungated docs, `required-features`), and the `--no-default-features` clippy, test and doc runs in the commands and the "before done" list.
- `PROGRESS.md`: one note in the header on the features, instead of a note per section (the level of each symbol is already in the wrapper's docs).
- **Found:** the root `build.rs` weak-links XPLM for every target of the package, including the examples. So *this repo's examples* would load on an older X-Plane and crash on a missing call, rather than fail to load. User plugins (their own crates) aren't affected, so the README rule stands. Recorded as a bug in `docs/TODO.md`, outside this plan.

Chunk 5:

- `scripts/check_xplane_version.py PLUGIN-or-FOLDER… [--max-level N]`: lists each plugin's imported SDK functions newer than 4.0 by level, and the X-Plane version it needs; `--max-level` makes it exit 1 if a plugin needs more. Levels come from the header guards at run time.
- The Windows tool lookup (`llvm-readobj`, else `dumpbin`) moved from `check_exports.py` into `windows_symbol_command()` there, and both scripts use it.
- Checked on macOS: the examples report as in the table above; `ex1` and `ex4` built with `--no-default-features` need only XPLM 4.0; `--max-level` fails and passes as expected; `check_exports.py` still passes.
- **Chunk 1 without a Windows or Linux machine:** CI already builds and bundles the examples on all three platforms and runs `check_exports.py` on them ([02-ci.md](../02-ci.md)). Running this script in the same job would print each platform's imports. Chunk 6 can add that.

Chunk 6:

- New Linux-only `sdk-levels` job: clippy (`-D warnings`) with no features and at `xplm410`, `xplm420` and `xplm430`; tests and docs (`-D warnings`) with no features. `release` needs it. Linux only because the gates don't differ by platform. All its commands pass locally on macOS.
- The `bundle` job runs `check_xplane_version.py dist` after `check_exports.py` on every platform. Informational (no `--max-level`), since the examples use the default features.
- Checked locally: the script reads a stripped `--release` build. A macOS universal (fat) binary isn't checked locally (the x86_64 target isn't installed here); CI builds one.
- Recorded in [02-ci.md](../02-ci.md).

**Chunk 1 from CI** (decided 2026-11-25). After the next CI run, compare the "Check X-Plane versions" output of the Windows and Linux `bundle` jobs with the macOS table above. If each platform lists only the functions the example calls, the README rule holds there. Limits:

- The examples aren't linked like a user's plugin: the root `build.rs` delay-loads XPLM on Windows and adds `-z lazy` on Linux for every target of the package (see the TODO bug). The *list* of imports still shows whether the linker drops unused wrappers. But whether a missing function stops a *user's* Linux plugin at load or at its first call (`BIND_NOW`) still can't be seen from them.
- On Windows the imports come from the delay-load table; the script reads any SDK name in the tool's output, so both tables count.

Chunk 7:

- The test bench sets `const MINIMUM_SDK: SdkVersion = SdkVersion::V440;` (`examples/ex0_testbench/main.rs`), so every start runs the version check, and it's an example of setting it.
- The in-sim checklist is below. The refusal branch can't be reached on 12.4.4 (no newer level exists), so it's covered only by the unit tests of the comparison.

Chunk 2 checks:

- Checked at no features, `xplm410`, `xplm420`, `xplm430` and the default: `cargo clippy --workspace --all-targets` (0 warnings), `cargo test --workspace` (41 unit tests without features, 68 with all), `cargo doc --workspace --no-deps` (0 warnings).

## Chunks

1. **Confirm the import behaviour on Windows and Linux.** *Deferred (2026-11-24): no Windows or Linux machine yet. Ask the user at each major phase whether one is available.* Until then, the script's Windows support and the README rule are written from the linkers' documented behaviour, and say so. List the imports of `ex1` and `ex13` built for each (from CI artefacts or your machines), and check Linux for `BIND_NOW`. If a platform imports *every* declared function, the design still works (the gates stop calls), but the README rule needs a note for that platform. No code.
2. **Features and `cfg` gates.** `Cargo.toml` features, the gates in the six modules above, `imgui` → `xplm440`, examples' `required-features`. Check `cargo clippy` and `cargo test` at each level (`--no-default-features`, then each feature) on macOS.
3. **`SdkVersion` and `require_sdk_version`.** With unit tests for the comparison (including 421 → 4.3), and a test bench test (the running X-Plane satisfies `ENABLED`).
4. **Documentation.** README, root rustdoc, per-item lines, `AGENTS.md`, `PROGRESS.md`.
5. **Checking script.**
6. **CI.** A job that runs `cargo clippy` and `cargo test` with `--no-default-features` and at each level. Recorded in [02-ci.md](../02-ci.md) too.
7. **In-sim run and close the bug.** In the checklist below; then tick the TODO bug, correcting its wording.

## Breaking changes

- None for plugins using the default features.
- A plugin that already sets `default-features = false` (allowed today, though there are no default features yet) loses every wrapper newer than 4.0 until it enables a level. Noted in `CHANGELOG.md` at release.
- `imgui` now enables `xplm440`, which it needed anyway.

## In-sim checklist

Run once, after chunk 7, on X-Plane 12.4.4 or newer (macOS). **Passed 2026-11-25** on X-Plane 12.4.4 RC: every step passed, and every test bench test.

1. **Intended behaviour:**
   - With `MINIMUM_SDK = SdkVersion::V440` (the test bench), the version check in `XPluginStart` passes on 12.4.4 and the plugin starts normally.
   - `require_sdk_version` accepts every level up to 4.4 on 12.4.4.
   - `ex1_bare_bones` built **without** the default features imports nothing newer than XPLM 4.0, and loads and runs as before.
   - Nothing else changes: the test bench's other tests pass as before.
2. **Setup:**
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex1_bare_bones
   ```
   Then replace the installed `ex1` with a build without the default features (`install_plugin.py` always uses them). If X-Plane isn't in `~/X-Plane 12`, change the path in the last line:
   ```sh
   cargo build --example ex1_bare_bones --no-default-features
   python3 scripts/check_xplane_version.py target/debug/examples/libex1_bare_bones.dylib --max-level 400
   cp target/debug/examples/libex1_bare_bones.dylib ~/"X-Plane 12/Resources/plugins/ex1_bare_bones/mac_x64/ex1_bare_bones.xpl"
   ```
   Expected from the second command: `needs XPLM 4.0 (X-Plane 12.04)`, and no `FAIL` line.
   Start a flight with any aircraft.
3. **Steps** (expected result after each):
   1. Open `Log.txt` (X-Plane folder) and search for `Not starting`. Expected: not found. Search for `XPLM Oxide Test Bench` or `[testbench]` lines: the test bench started as usual.
   2. Plugins → XPLM Oxide Test Bench → **Run all tests**. Expected: 0 failed and 0 panics, including `utilities::running_xplane_meets_every_enabled_sdk_level`.
   3. In `Log.txt`, search for `barebones:`. Expected: the bare-bones plugin's start-up lines are there, as before (it loaded and started).
   4. Plugins → Plugin Admin: expected: both plugins listed and enabled.
   5. Developer → Reload plugins; then quit. Expected: no crash; after the reload, step 1's checks still hold.
4. **If it fails, capture:** `Log.txt` (search for `Not starting`, `barebones:` and `[testbench]`), the test bench's `results.json`, and the output of the two setup commands.

**Not covered here:** refusing to start on an older X-Plane. No SDK level is newer than the 12.4.4 this runs on, so the refusal branch can't be reached; the comparison it uses is unit tested (`sdk_levels_are_supported_by_their_own_and_newer_versions`, `xplane_12_4_0_reporting_421_counts_as_xplm_4_3`). Loading on X-Plane 12.04 to 12.4.3 isn't tested either, as no older X-Plane is available; the README says so.

## Decisions

Answered 2026-11-24:

- **Options:** A (documentation and checking script) and B (Cargo features per SDK level), plus the version check helper.
- **Default features:** all on (`default = ["xplm440"]`).
- **Documentation:** clear feature documentation in the README and the root rustdoc.

- **Names:** features `xplm410`, `xplm420`, `xplm430`, `xplm440`; `SdkVersion`, `require_sdk_version`, `SdkVersionError`.
- **Refusing to start:** a `Plugin::MINIMUM_SDK` constant, checked in `XPluginStart` (rather than only the helper, or changing `plugin_start` to return a `Result`).
- **Floor:** X-Plane 12.04 (SDK 4.0) with no features; no `xplm400` feature; X-Plane 11 not supported.
- **Older X-Plane:** not available, so the older-version in-sim steps are dropped; the README says behaviour on older versions is untested.
- **Order:** start with chunk 2; chunk 1 (Windows and Linux) later, when a machine is available.
- **Finishing without chunk 1** (2026-11-25, still Mac only): archive the plan after the macOS in-sim run, and carry chunk 1 to `docs/TODO.md` as an open item.
