  # XPLM Oxide

XPLM Oxide is a Rust library for writing [X-Plane](https://www.x-plane.com/) plugins. It provides safe, idiomatic Rust wrappers around the X-Plane Plugin SDK (XPLM), plus an `#[xplm_plugin]` attribute macro that generates the five C entry points (`XPluginStart`, `XPluginStop`, `XPluginEnable`, `XPluginDisable`, `XPluginReceiveMessage`) for you, so you never write FFI boilerplate by hand.

[![crates.io](https://img.shields.io/crates/v/xplm-oxide.svg)](https://crates.io/crates/xplm-oxide)
[![docs.rs](https://img.shields.io/docsrs/xplm-oxide)](https://docs.rs/xplm-oxide)

- **Guide:** the [XPLM Oxide Book](https://inner-marker.github.io/xplm-oxide-book/)
- **API reference:** [docs.rs/xplm-oxide](https://docs.rs/xplm-oxide) (every feature, including `imgui`)
- **API coverage:** [PROGRESS.md](PROGRESS.md) (every SDK symbol and its status; symbols new in SDK 4.4.0 are marked 🆕)

## AI Usage

Generatve AI was used to write parts of this crate. You are welcome to use that information how you like.

## Requirements

- Rust, edition 2024
- X-Plane 12.4.4 or newer with the default features. A plugin can target X-Plane versions back to 12.04 by turning off the newer SDK levels: see [X-Plane versions and Cargo features](#x-plane-versions-and-cargo-features).
- macOS, Windows, or Linux

## Quick start

Create a library crate and make it build a dynamic library:

```toml
# Cargo.toml
[lib]
crate-type = ["cdylib"]

[dependencies]
xplm-oxide = "0.2"
```

To try changes that haven't been released yet, depend on the repository instead: `xplm-oxide = { git = "https://github.com/inner-marker/xplm-oxide" }`. What has changed since the last release is under "Unreleased" in the [CHANGELOG](CHANGELOG.md).

Then mark your plugin struct with `#[xplm_plugin(...)]` and implement the `Plugin` trait:

```rust
// src/lib.rs
use xplm_oxide::prelude::*;

#[xplm_plugin(
    name = "Hello Plugin",                // shown in Plugin Admin
    signature = "com.example.hello",      // unique, reverse-DNS style
    description = "A minimal xplm-oxide plugin.",
)]
#[derive(Default)]                        // or `new = HelloPlugin::new` above
pub struct HelloPlugin;

impl Plugin for HelloPlugin {
    fn plugin_start(&mut self) {
        log!("hello: plugin started\n");
    }
    fn plugin_stop(&mut self) {}
    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
```

The attribute generates the five entry points X-Plane calls (`XPluginStart` and the rest). Its strings are checked when the plugin compiles: the signature must be reverse-DNS (at least two dot-separated parts of letters, digits, `-` and `_`), and each string must fit X-Plane's 255-byte limit.

Build it and install it into X-Plane with the `cargo xplm install` subcommand (see [Building and installing](#building-and-installing)):

```sh
cargo install cargo-xplm   # once
cargo xplm install         # in your plugin's folder
```

The logging macros are `log!` (default destination), `log_xplane!` (X-Plane's `Log.txt` only), `log_plugin!` (this plugin's log file only), and `log_to!(LogDestination::Both, ...)`. The plugin's log file is `<signature>_plugin_log.txt` in the X-Plane folder, next to `Log.txt` (e.g. `com.example.hello_plugin_log.txt`; characters other than letters, digits, `-`, `_` and `.` become `_`).

**Paths are native by default.** `#[xplm_plugin]` enables X-Plane's `XPLM_USE_NATIVE_PATHS` feature before calling `plugin_start`, so every path the SDK returns or accepts is in native form (POSIX on macOS, e.g. `/Users/pilot/X-Plane 12/`), and works with Rust's file APIs. Without it, macOS paths come as old-style `Disk:Folder:` paths. To use those instead, call `XPLMFeature::UseNativePaths.set_enabled(false)` at the start of `plugin_start`.

**Plugin state.** `#[xplm_plugin]` keeps the plugin struct in a thread-local on X-Plane's main thread, the only thread X-Plane calls plugins on. Its fields don't have to be `Send`: store handles such as a `Window`, `FlightLoop` or `Menu` directly (e.g. `window: Option<Window>`). Callbacks reach the struct with `MyPlugin::with_state(|plugin| ...)`, or with helpers such as `FlightLoop::create_plugin_fn::<MyPlugin>(phase, MyPlugin::on_loop)`. A callback that X-Plane runs while plugin code is already inside `with_state` (e.g. one triggered by `Command::once`) gets `StateError::Busy` instead of the plugin; the helpers log that rather than freezing X-Plane.

## Cargo features

| Feature | Default | What it adds | Needs |
| --- | --- | --- | --- |
| `xplm410` | on | Wrappers new in XPLM 4.1: the FMS flight plan functions. | X-Plane 12.1.0 |
| `xplm420` | on | XPLM 4.2: double-precision instance positions, instance auto-shift, the extra cursors, setting the weather (`update_weather`) and the layered fields of `WeatherInfo`. Turns on `xplm410`. | X-Plane 12.3.0 |
| `xplm430` | on | XPLM 4.3: `init_flight` / `update_flight` from a typed `Flight` description, or from raw JSON (adds the `serde` and `serde_json` dependencies). Turns on `xplm420`. | X-Plane 12.4.0 |
| `xplm440` | on | XPLM 4.4: Panel Graphics, `Window`, multi-object instances and coordinate spaces, `get_modifier_keys`, `reload_this_plugin`. Turns on `xplm430`. | X-Plane 12.4.4 |
| `imgui` | off | [Dear ImGui](https://github.com/ocornut/imgui) windows in X-Plane: `ImguiWindow` in the `xplm_oxide::imgui` module. Drawing, mouse and keyboard input (with X-Plane's keyboard-focus conventions), fonts and style; see `examples/ex11_imgui.rs`. Background: [Phase 4 of the test bench plan](docs/sub-plans/archive/01-testbench.md#phase-4--dear-imgui-ui-). Turns on `xplm440`. | X-Plane 12.4.4, and a C++ compiler: the feature builds Dear ImGui from source. |
| `mp3` | off | `PcmSound::from_mp3`: MP3 sounds, decoded with [symphonia](https://crates.io/crates/symphonia) (pure Rust, MPL-2.0). | any X-Plane 12 |
| `ogg` | off | `PcmSound::from_ogg`: Ogg Vorbis sounds (symphonia). | any X-Plane 12 |
| `flac` | off | `PcmSound::from_flac`: FLAC sounds (symphonia). | any X-Plane 12 |

Enable a feature in your plugin's `Cargo.toml`:

```toml
[dependencies]
xplm-oxide = { version = "0.2", features = ["imgui"] }
```

With `imgui`, use the Dear ImGui bindings through `xplm_oxide::imgui::dear_imgui` rather than adding `dear-imgui-rs` yourself. xplm-oxide pins one exact version, and your plugin must use the same one.

### X-Plane versions and Cargo features

**A plugin needs the X-Plane version of the newest SDK function it calls.** xplm-oxide itself doesn't raise it: the linker leaves out every wrapper a plugin doesn't call. A plugin that only uses datarefs, commands, menus and flight loops runs on X-Plane 12.04. If a plugin calls a function the running X-Plane doesn't have, the whole plugin fails to load, before any of its code runs, and `Log.txt` shows only an error from the operating system's loader.

The `xplm4N0` features make this visible at compile time. Each turns on the wrappers new in that SDK level (and the levels below it); each gated item's documentation says "Requires X-Plane 12.x (XPLM 4.y, feature `xplm4N0`)". All four are on by default, so by default every wrapper is available and a plugin needs whatever its newest call needs.

To support an older X-Plane, turn the default features off and pick a level:

```toml
[dependencies]
# Runs on X-Plane 12.3.0 or newer. Using a 4.4 wrapper is now a compile error.
xplm-oxide = { version = "0.2", default-features = false, features = ["xplm420"] }
```

With `default-features = false` and no level at all, a plugin runs on X-Plane 12.04 (XPLM 4.0). Note that `Window` needs 12.4.4: it draws with Panel Graphics, and xplm-oxide doesn't wrap the old OpenGL drawing, so a plugin for an older X-Plane can't draw windows with this crate.

Then have the plugin refuse to start cleanly on anything older, with `Plugin::MINIMUM_SDK`:

```rust
impl Plugin for MyPlugin {
    // Built with `features = ["xplm420"]`: on X-Plane older than 12.3.0, log why and don't start.
    const MINIMUM_SDK: SdkVersion = SdkVersion::V420;
    // ...
}
```

`XPluginStart` checks it before `plugin_start`; on an older X-Plane the plugin writes a line such as `My Plugin: needs X-Plane 12.3.0 (XPLM 4.2); this X-Plane reports version 12102 (XPLM 4.1.2). Not starting.` to `Log.txt`. The default is `SdkVersion::V400`, which every X-Plane 12.04 or newer passes. For a check of your own (e.g. to use an optional feature only when it's there), call `require_sdk_version(SdkVersion::V420)`.

To see what a built plugin actually needs, run:

```sh
python3 scripts/check_xplane_version.py path/to/plugin.xpl     # or a folder of .xpl files
```

It lists the plugin's imported SDK functions newer than XPLM 4.0, by level, and the X-Plane version the plugin needs. With `--max-level 420`, it fails if a plugin needs more than XPLM 4.2, e.g. in CI. (So far only checked on macOS.)

Some limits:

- The check only runs if the plugin loads, so it only helps a plugin whose features match what it calls.
- Newer SDKs also add enum values and grow structs. Those are gated with the functions that use them.
- So far, plugins built this way have only been run on X-Plane 12.4.4 (last checked on the 12.4.4 release candidate, 2026-11-25). Loading on older versions follows from how the linkers and loaders work, but hasn't been tested.

## Building and installing

X-Plane loads a plugin from a `plugins/` folder, as `<name>/<platform>/<name>.xpl`. **`cargo xplm install`** builds your plugin and puts it there. Install the command once:

```sh
cargo install cargo-xplm
```

Then, in your plugin's folder:

```sh
cargo xplm install                                              # debug build; asks where to install
cargo xplm install --release --global                           # optimized, into Resources/plugins/
cargo xplm install --aircraft "Laminar Research/Cessna 172 SP"  # loaded with that aircraft only
cargo xplm install --scenery "KSEA Demo Area"                   # loaded with that scenery package
cargo xplm install --release --out-dir dist                     # a plugin folder to ship, not installed
```

- **Where:** without a flag, a picker asks: globally, an aircraft, or a scenery package, with your recent choices first. Type to filter the lists. Without a terminal (scripts, CI) it installs globally.
- **Which X-Plane:** `--xplane PATH`, then `XPLANE_DIR`, then the X-Plane installer's list of installs, then `~/X-Plane 12` (`C:\X-Plane 12` on Windows). It prints the one it chose, and why.
- **Assets:** objects, textures or sounds in a folder named by `[package.metadata.xplm] assets = "assets"` in your `Cargo.toml` are installed as the plugin's `assets/` folder. Find them from the plugin with `plugin_folder()` (and `FilePathUtilities::xplane_relative_path` for paths X-Plane loads, such as `load_object`), so the plugin works in every scope.
- **Reinstalling while X-Plane runs** is safe on macOS (the old `.xpl` is replaced, not overwritten). Then restart X-Plane, or reload plugins.

The [cargo-xplm README](crates/cargo-xplm/README.md) has everything else: the options, the picker, where recent targets are kept, `--universal` for macOS, and the limits. So far it's been tried with X-Plane on macOS only.

### The layout, by hand

To install without the tool, build with `cargo build --release` and copy the build output from `target/release/`, renamed:

| Platform | Build output | Install as |
| --- | --- | --- |
| macOS | `lib<name>.dylib` | `<plugins folder>/<name>/mac_x64/<name>.xpl` |
| Windows | `<name>.dll` | `<plugins folder>/<name>/win_x64/<name>.xpl` |
| Linux | `lib<name>.so` | `<plugins folder>/<name>/lin_x64/<name>.xpl` |

The plugins folder is `X-Plane 12/Resources/plugins/` (every flight), `Aircraft/<aircraft>/plugins/` or `Custom Scenery/<package>/plugins/`. On macOS, copy to a new file and rename it over the old one rather than overwriting it in place, or a running X-Plane is killed.

If the plugin doesn't show up in **Plugins → Plugin Admin**, check `X-Plane 12/Log.txt` for load errors.

## Examples

Each example is a complete plugin in [`examples/`](examples):

| Example | Demonstrates |
| --- | --- |
| `ex0_testbench` | In-sim test bench: runs xplm-oxide's runtime tests inside X-Plane (results in `Log.txt`). Needs the `imgui`, `mp3`, `ogg` and `flac` features. |
| `ex1_bare_bones` | The minimum plugin: lifecycle callbacks and logging |
| `ex2_flight_loop` | Registering a flight loop callback |
| `ex3_flight_loop_with_datarefs` | Flight loops plus dataref creation, lookup, read, and write |
| `ex4_commands` | Finding, creating, and handling commands |
| `ex5_three_position_switch` | Combining commands and datarefs into a three-position master switch |
| `ex6_file_path_utilities` | File path utilities from XPLMUtilities |
| `ex7_menus` | Creating a submenu under the Plugins menu, and reloading the plugin |
| `ex8_utilities` | Miscellaneous XPLMUtilities functions |
| `ex9_camera_control` | Taking and releasing the camera from a menu (until the view changes, or forever), placing it next to the aircraft each frame |
| `ex10_navigation` | Navaid database queries and FMS flight plans |
| `ex11_imgui` | A Dear ImGui window: a button, a slider bound to a custom dataref, a live sim value. Needs the `imgui` feature. |
| `ex12_panel_graphics` | An airspeed gauge in a window: polygons, lines, text, a rotated needle, a scissor and a touch button |
| `ex13_instances` | Animated 30 m giants drawn with the instance API: per-instance dataref values, a multi-object instance and one in aircraft space. A terrain probe stands each giant on the ground. Uses the generated object in `examples/ex13_instances_assets/` (copied by `cargo xtask install`). |
| `ex14_shared_data` | Sharing a counter with other plugins: change notifications, a menu item to increment it, and a plugin message that asks it to (used by the test bench) |
| `ex15_planes` | Starting a flight from a typed description, updating it, moving the user's aircraft, and taking the AI aircraft (load a model, disable its AI). A **Flight description** submenu sets failures, weapons, an AI aircraft, a runway incursion, custom weather and a slung load; **Undocumented flight keys** tries the keys Laminar's page doesn't list (livery index, real weather's clock, the engine and payload keys, the slung weight). Needs `xplm430`. |
| `ex16_weather` | Reading the weather and the nearest METAR, and setting then erasing weather (fog at an airport, a storm at the aircraft), from a before-flight-model flight loop. Needs `xplm420`. |
| `ex17_jumping_giant` | The sound API: a giant squats, jumps and lands with a 3-D thud from its feet (`PcmSound::from_wav`, `set_position`, `set_fade_distance`). Uses the giant and `thud.wav` from `examples/ex17_jumping_giant_assets/` (copied by `cargo xtask install`). Needs `xplm420`. |
| `ex18_map_trail` | The map API: a breadcrumb trail of the aircraft's path in the map window and the IOS, with icons from a generated sheet (`examples/ex18_map_trail_assets/`), an arrow turned to the aircraft's track, two labels, and a layer checkbox. |
| `ex19_widgets` | The widget API: a "flight notes" dialog from X-Plane's own widgets (a text field, a check box, radio buttons, a slider driving a progress bar, push buttons), with events on the window, and a Pop out button that moves it into its own OS window. Needs `xplm440` (for `WindowRef`). |
| `ex20_closure_datarefs` | Datarefs backed by closures (`PublishedDataRef`): values computed when read, a setting whose write closure clamps it (in the plugin struct, via `*_plugin_fn`), read-only datarefs, one readable as both int and float, a float array and a string stored by a flight loop, and a log of how often a dataref is read. Watch them in `DataRefTool`. |
| `ex21_windows` | Windows beyond drawing: pop out and back, resize a popped-out window in OS pixels, centre on each monitor, VR, gravity and resizing limits, all from a menu; a Shift+F8 hot key that shows and hides the window; a key sniffer that logs keys before or after windows; and logs of the monitors and every plugin's hot keys. Needs `xplm440`. |
| `ex22_avionics` | Cockpit devices drawn with Panel Graphics: a mark drawn over the G1000 PFD (or instead of X-Plane's drawing), logged PFD clicks, and a device of its own in a pop-up window, with a bezel, buttons that change a counter, a touch zone, the mouse wheel and typed keys; pop out, VR and state logging from a menu. Needs `xplm440`. |

Build and install one with `cargo xtask install`, the repository's version of `cargo xplm install` for its examples (see the [xtask README](xtask/README.md)):

```sh
cargo xtask install                                  # list the examples
cargo xtask install ex1_bare_bones                   # debug build; asks where to install
cargo xtask install ex1_bare_bones --global          # into Resources/plugins/
cargo xtask install ex0_testbench --global --release # the in-sim test bench, optimized
```

It takes the same destination options as `cargo xplm install` (`--global`, `--aircraft`, `--scenery`, `--xplane`, `--out-dir`, `--universal`), and turns on the cargo features each example needs (its `required-features` in `Cargo.toml`, e.g. `imgui`, `mp3`, `ogg` and `flac` for `ex0_testbench`). An example's assets in `examples/<name>_assets/` are installed as its `assets/` folder. Building by hand, add the features yourself: `cargo build --example ex0_testbench --features imgui,mp3,ogg,flac`. Plain `cargo build --examples` skips examples whose features aren't enabled.

With the default features every example builds. Some need a feature: `ex10_navigation` needs `xplm410`; `ex16_weather` and `ex17_jumping_giant` need `xplm420` (X-Plane 12.3.0); `ex15_planes` needs `xplm430` (X-Plane 12.4.0); `ex7_menus`, `ex12_panel_graphics`, `ex13_instances`, `ex19_widgets`, `ex21_windows` and `ex22_avionics` need `xplm440` (so X-Plane 12.4.4); `ex0_testbench` needs `imgui`, `mp3`, `ogg` and `flac`, and `ex11_imgui` needs `imgui`.

**Run the examples on the newest X-Plane.** They're weak-linked to the X-Plane libraries (macOS), or delay-load them (Windows), because they're built in the same package as the crate's unit tests, which need that to start outside X-Plane (see `build.rs`). So on an X-Plane older than an example needs, the example loads, and then crashes X-Plane when it calls a function that X-Plane doesn't have, instead of X-Plane refusing to load it. **Your own plugin isn't affected:** in its own crate, it links normally, and X-Plane refuses to load it if a function it uses is missing (or, with `Plugin::MINIMUM_SDK`, it refuses to start and says why).

Restart X-Plane to load a newly installed plugin.

## Workspace layout

| Path | Contents |
| --- | --- |
| `src/wrappers/xplmwrap_*.rs` | Safe wrappers, one module per SDK header (e.g. `xplmwrap_processing.rs` wraps `XPLMProcessing.h`). Everything is re-exported at the crate root. |
| `src/plugin.rs`, `src/macros.rs` | The `Plugin` trait, what the generated entry points call, and the logging macros |
| `crates/xplm-oxide-sys` | Raw bindgen FFI bindings and the bundled X-Plane SDK ([crates.io](https://crates.io/crates/xplm-oxide-sys)) |
| `crates/xplm-oxide-macro` | The `#[xplm_plugin(...)]` attribute: plugin storage and the five entry points ([crates.io](https://crates.io/crates/xplm-oxide-macro); use it through `xplm-oxide`) |
| `crates/cargo-xplm` | `cargo xplm install`: builds a plugin and installs it into X-Plane ([crates.io](https://crates.io/crates/cargo-xplm)). See its [README](crates/cargo-xplm/README.md) |
| `xtask/` | Repository tasks: `cargo xtask install` builds and installs the examples. See its [README](xtask/README.md) |
| `scripts/` | Developer scripts, e.g. `check_xplane_version.py` |
| `docs/` | Developer notes |

Not every C API will be wrapped. Legacy and deprecated functionality (for example the old flight loop registration and simulated key presses) is deliberately left out in favour of the modern APIs. See [PROGRESS.md](PROGRESS.md) for the per-symbol status and reasoning.

## Testing

```sh
cargo test --workspace --all-features
```

`--all-features` includes the tests of optional features such as `imgui`. Plain `cargo test` skips them.

To check the crate with the newer SDK levels turned off, also run `cargo test --workspace --no-default-features` (and `cargo clippy --workspace --all-targets --no-default-features`), or pick a level with `--features xplm420`.

Tests run outside of X-Plane. The crate's `build.rs` makes the X-Plane libraries optional at load time: weak-linked on macOS, delay-loaded on Windows (MSVC), and left unresolved on Linux. Test executables can start without the simulator.

This means pure-Rust logic (type conversions, string handling, error mapping) can be unit-tested normally. Code that actually calls an XPLM function needs a running X-Plane, so exercise it with a plugin such as the examples.

The in-sim test bench, `examples/ex0_testbench`, runs runtime tests against the real wrappers inside X-Plane: menus, flight loops, navigation and FMS, datarefs and more. Install it with `cargo xtask install ex0_testbench --global` and start a run from the Plugins menu. See [docs/testbench.md](docs/testbench.md).

## Lint policy

The crate builds with `clippy::pedantic` and denies panicking constructs: `unwrap`, `expect`, `panic!`, unchecked indexing, `as` conversions, and more (see `[workspace.lints]` in [Cargo.toml](Cargo.toml)). A panic that unwinds across the FFI boundary would take X-Plane down with it, so wrappers return `Result` or `Option` instead. Every public item needs a doc comment (`missing_docs`), results can't be silently dropped (`unused_results`), and broken doc links fail the build. The lints apply to the root crate, its examples and `xplm-oxide-macro`; `xplm-oxide-sys`, whose bindings are generated, has none.

## Status

XPLM Oxide is pre-1.0, and its API may change between versions: a breaking change raises the minor version (0.1 → 0.2). Changes are listed in the [CHANGELOG](CHANGELOG.md), and coverage is tracked in [PROGRESS.md](PROGRESS.md). How a release is made: [RELEASING.md](RELEASING.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

The X-Plane SDK files in `crates/xplm-oxide-sys/SDK` are provided by Laminar Research under their own license; see [crates/xplm-oxide-sys/SDK/license.txt](crates/xplm-oxide-sys/SDK/license.txt).

XPLM Oxide is an independent project. It isn't affiliated with, or endorsed by, Laminar Research. X-Plane is a trademark of Laminar Research.

`xplm-oxide-sys` is a fork of the original `xplm-sys` crate by samcrow, mkreu, and other contributors.

### Contribution

To set up a computer for working on XPLM Oxide, see [CONTRIBUTING.md](CONTRIBUTING.md). Report security problems privately: see [SECURITY.md](SECURITY.md).


Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
