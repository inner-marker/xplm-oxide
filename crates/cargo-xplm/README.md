# cargo-xplm

[![crates.io](https://img.shields.io/crates/v/cargo-xplm.svg)](https://crates.io/crates/cargo-xplm)

A cargo subcommand for X-Plane 12 plugins written with [xplm-oxide](https://crates.io/crates/xplm-oxide). `cargo xplm install` builds your plugin and installs it into X-Plane: globally, into an aircraft, or into a scenery package.

```sh
cargo install cargo-xplm      # once
cargo xplm install            # in your plugin's folder: build, then pick where to install
```

**Status:** tested in X-Plane 12.4.4 on macOS. **On Windows and Linux it builds and lays out plugins in CI, but hasn't been tried with X-Plane yet.** Reports are welcome as [issues](https://github.com/inner-marker/xplm-oxide/issues). Changes are listed in the [CHANGELOG](CHANGELOG.md).

## Contents

- [Install the command](#install-the-command)
- [Set up your plugin](#set-up-your-plugin)
- [Use](#use)
- [Where it installs](#where-it-installs)
- [Which X-Plane](#which-x-plane)
- [The picker](#the-picker)
- [Recent targets](#recent-targets)
- [Assets](#assets)
- [Scripts and CI](#scripts-and-ci)
- [Options](#options)
- [Limits](#limits)
- [Moving from cargo-xplm-install](#moving-from-cargo-xplm-install)
- [As a library](#as-a-library)

## Install the command

```sh
cargo install cargo-xplm
```

Cargo puts `cargo-xplm` in `~/.cargo/bin`, and then runs it as `cargo xplm`. Running the same command again updates it; `cargo uninstall cargo-xplm` removes it. `cargo xplm` on its own lists the subcommands (so far, `install`).

To try unreleased changes, install it from GitHub (`cargo install --git https://github.com/inner-marker/xplm-oxide cargo-xplm`) or from a clone of the repository (`cargo install --path crates/cargo-xplm`).

It builds for the computer it runs on: a Mac builds the macOS plugin, Windows the Windows one, Linux the Linux one. There's no cross-compiling.

## Set up your plugin

Your plugin is a library crate that builds a `cdylib` (see the [Quick start](https://github.com/inner-marker/xplm-oxide/blob/master/README.md#quick-start)):

```toml
# Cargo.toml
[lib]
crate-type = ["cdylib"]

[dependencies]
xplm-oxide = "0.1"

# Optional: a folder installed next to the plugin as `assets/` (objects, textures, sounds).
[package.metadata.xplm]
assets = "assets"
```

The plugin is named after the library: a package `my-plugin` builds `my_plugin.xpl`, in a folder called `my_plugin`.

## Use

Run it in your plugin's folder:

```sh
cargo xplm install                                                # debug build; the picker asks where
cargo xplm install --release --global                             # optimized, into Resources/plugins/
cargo xplm install --aircraft "Laminar Research/Cessna 172 SP"    # into that aircraft
cargo xplm install --scenery "KSEA Demo Area"                     # into that scenery package
cargo xplm install --out-dir dist                                 # into dist/, not X-Plane
```

What happens:

1. It finds X-Plane ([Which X-Plane](#which-x-plane)) and where in it to install (a flag, or [the picker](#the-picker)), before building, so a wrong folder is reported before a long build. It prints both, e.g. `X-Plane: /Users/pilot/X-Plane 12/ (from the X-Plane installer's …)` and `Installing: aircraft Laminar Research/Cessna 172 SP`.
2. It runs `cargo build` (with `--release`, `--features` and so on, if given), and reads cargo's output to find the built library, wherever the target folder is.
3. It copies the library into place as `<name>/<platform>/<name>.xpl`, and the assets folder (if there is one) as `<name>/assets/`.
4. It prints the paths it wrote, and adds the target to the [recent targets](#recent-targets).

Then restart X-Plane, or reload plugins in a running X-Plane (for example with `reload_this_plugin` from a menu).

**Reinstalling while X-Plane runs is safe:** the new `.xpl` is written to a temporary file next to the old one and renamed over it. On macOS that gives it a new file, so X-Plane, which still has the old one loaded, isn't killed for a code-signature mismatch. On Windows a loaded plugin can't be replaced at all: the tool says so, and you quit X-Plane (or disable the plugin) and try again.

## Where it installs

| Scope | Plugins folder | Flag | X-Plane loads it |
| --- | --- | --- | --- |
| Global | `Resources/plugins/` | `--global` | for every flight |
| Aircraft | `Aircraft/<path>/plugins/` | `--aircraft <path>` | with that aircraft |
| Scenery | `Custom Scenery/<package>/plugins/` | `--scenery <package>` | with that scenery package |

Inside the plugins folder, every plugin uses X-Plane's layout:

```text
<plugins folder>/
  my_plugin/
    mac_x64/my_plugin.xpl      (macOS; win_x64/ on Windows, lin_x64/ on Linux)
    assets/                    (if the plugin has assets)
```

- **An aircraft** is any folder under `Aircraft/` that holds an `.acf` file. Aircraft are nested and folder names repeat, so `--aircraft` takes the path under `Aircraft/`, with `/` on every platform: `--aircraft "Laminar Research/Cessna 172 SP"`.
- **A scenery package** is a folder directly in `Custom Scenery/`; `--scenery` takes its name. Symlinks (and Windows junctions) to folders count.
- **No scope flag:** the picker asks if there's a terminal; otherwise the install is global.

## Which X-Plane

The first of these that applies wins:

1. `--xplane <path>`
2. the `XPLANE_DIR` environment variable
3. the X-Plane installer's list of installs, `x-plane_install_12.txt`:
   - macOS: `~/Library/Preferences/`
   - Windows: `%LOCALAPPDATA%\`
   - Linux: `~/.x-plane/`
4. `~/X-Plane 12` (`C:\X-Plane 12` on Windows)

A folder counts as X-Plane if it has `Resources/plugins/` inside. A folder given with `--xplane` or `XPLANE_DIR` must be one, or it's an error, so a typo never installs somewhere else. If the installer lists several X-Plane folders, the picker asks which one; without a terminal, the first is used. A leading `~` in `XPLANE_DIR` is expanded.

Only X-Plane 12 is looked for: xplm-oxide's SDK (XPLM 4.x) needs it.

## The picker

With no scope flag and a terminal, the tool asks:

```text
? Install where?
> Recent: aircraft Laminar Research/Cessna 172 SP
  Recent: global (Resources/plugins)
  Global (Resources/plugins)
  An aircraft…
  A scenery package…
```

- **Type to filter** the list; it updates on every key, backspace included. Matching is fuzzy (`lr172` finds `Laminar Research/Cessna 172 SP`); with `--exact` it's a plain, case-insensitive substring.
- **↑ ↓ and Enter** choose. **An aircraft…** and **A scenery package…** open a second, filterable list.
- **Esc or Ctrl-C** cancels: nothing is built or installed.
- **Recent targets** for this X-Plane folder come first. A recent aircraft or scenery package that's been removed is reported, not installed into.

## Recent targets

The last 5 targets (X-Plane folder and scope), newest first, without repeats. They're written after a successful install, to `recent.toml` in your config folder:

| OS | Folder |
| --- | --- |
| macOS | `~/Library/Application Support/cargo-xplm/` |
| Linux | `~/.config/cargo-xplm/` (or `$XDG_CONFIG_HOME/cargo-xplm/`) |
| Windows | `%APPDATA%\cargo-xplm\config\` |

Delete the file to start a new list. If it can't be read, the tool warns and carries on without it.

## Assets

`[package.metadata.xplm] assets = "<folder>"`, relative to your `Cargo.toml`, is copied to the plugin's `assets/` folder on every install. Files are overwritten; files you've removed from your folder are left in the installed copy.

Your plugin should find its assets **next to itself**, not at a fixed `Resources/plugins/...` path, so it works in every scope. xplm-oxide has two helpers for that:

```rust
use xplm_oxide::prelude::*;

// A file the plugin reads itself (e.g. a sound): a full path is fine.
let wav = plugin_folder().map(|folder| folder.join("assets").join("thud.wav"));

// A file X-Plane loads (`load_object`, `IconSheet::new`): those take a path relative to the
// X-Plane folder.
let giant = plugin_folder()
    .map(|folder| folder.join("assets").join("giant.obj"))
    .and_then(|path| FilePathUtilities::new().xplane_relative_path(&path));
```

Both work during `plugin_start`. The examples `ex13_instances`, `ex17_jumping_giant` and `ex18_map_trail` use them.

## Scripts and CI

- **Without a terminal** (a script, CI) there's no picker: with no scope flag the install is global. Pass `--global`, `--aircraft` or `--scenery` to be explicit.
- **`--out-dir <path>`** writes the same layout under `<path>` instead of into X-Plane, and needs no X-Plane folder: use it to build plugins for release. `--out-dir` can't be combined with `--xplane` or a scope flag.
- **`--universal`** (macOS) builds for Apple Silicon and Intel and joins the two with `lipo`. It needs `rustup target add x86_64-apple-darwin` (and `aarch64-apple-darwin` on an Intel Mac).
- The exit code is non-zero on any error, including a cancelled picker.

## Options

| Option | Meaning |
| --- | --- |
| `-p`, `--package <name>` | The package to build, in a workspace (default: the one whose folder you're in) |
| `--manifest-path <path>` | The package's `Cargo.toml` |
| `--example <name>` | Build this example (which must be a `cdylib`) instead of the library |
| `--release` | Build with the release profile |
| `-F`, `--features <list>` | Features to turn on (comma-separated, or the flag repeated). An example's `required-features` are added for you. |
| `--no-default-features` | Don't turn on the package's default features |
| `--universal` | macOS: an Apple Silicon + Intel plugin |
| `--xplane <path>` | The X-Plane folder |
| `--out-dir <path>` | Write the plugin folder under `<path>` instead of installing |
| `--global` | Install into `Resources/plugins/` |
| `--aircraft <path>` | Install into this aircraft (its folder under `Aircraft/`) |
| `--scenery <package>` | Install into this scenery package |
| `--exact` | Picker: substring matching instead of fuzzy |

`cargo xplm install --help` lists them too.

## Limits

- Builds for the computer it runs on only.
- Tested in X-Plane 12.4.4 on macOS: global, aircraft and scenery installs, the picker, and reinstalling while X-Plane runs. Windows and Linux installs haven't been tried with X-Plane yet. Whether X-Plane on Windows accepts the `/` separators of `xplane_relative_path` is unknown.
- Windows `.lnk` shortcuts and macOS Finder aliases in `Custom Scenery/` aren't followed (they're files, not folders). Use symlinks or junctions.
- Old "fat" plugins (`mac.xpl`, `win.xpl` and `lin.xpl` side by side in one folder) aren't produced.

## Moving from cargo-xplm-install

Before its first release, the tool was installed from GitHub as `cargo-xplm-install` and run as `cargo xplm-install`. To move:

1. `cargo uninstall cargo-xplm-install`, then `cargo install cargo-xplm`.
2. Run `cargo xplm install` with the same options as before.
3. Rename `[package.metadata.xplm-install]` to `[package.metadata.xplm]` in your `Cargo.toml`. Until you do, the old table still works, with a warning. If both set `assets`, the new one is used.

Your recent targets carry over: until the new config folder has a `recent.toml`, the one in the old `xplm-install` folder is read. The old folder is left in place; delete it when you like.

## As a library

The crate is also a library, used by the binary and by the xplm-oxide repository's [`cargo xtask install`](https://github.com/inner-marker/xplm-oxide/blob/master/xtask/README.md), which installs the examples. **It's meant for those two, and its API may change in any release.** Semver applies to the command line and the `[package.metadata.xplm]` settings, not the library.

| Module | What it does |
| --- | --- |
| `destination` | `Destination::choose`: X-Plane folder and scope (or output folder), from `DestinationArgs` (the shared `clap` flags) and the picker; `remember` adds it to the recent targets |
| `builder` | `build`: runs cargo and finds the built library; `plugin_examples` lists a package's plugin examples |
| `install` | `install`: the atomic replace and the assets copy |
| `xplane` | Finding the X-Plane folder |
| `scope` | Scopes, and finding aircraft and scenery packages |
| `picker` | The interactive lists |
| `recent` | The recent targets file |

`cargo doc -p cargo-xplm --open` has the API documentation.
