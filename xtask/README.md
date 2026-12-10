# xtask

xplm-oxide's repository tasks, run with `cargo xtask <task>` from anywhere in the repository. The alias is in [`.cargo/config.toml`](../.cargo/config.toml) (`xtask = "run --package xtask --"`); it follows the [cargo xtask](https://github.com/matklad/cargo-xtask) convention, so the tasks need only Rust and no other tools.

There's one task so far, `install`, which builds the example plugins and installs them into X-Plane. It's not published (`publish = false`).

## `cargo xtask install`

```sh
cargo xtask install                                          # list the examples
cargo xtask install ex1_bare_bones                           # debug build; the picker asks where
cargo xtask install ex1_bare_bones --global                  # into Resources/plugins/
cargo xtask install ex0_testbench --global --release         # optimized test bench
cargo xtask install ex13_instances --aircraft "Laminar Research/Cessna 172 SP"
cargo xtask install ex18_map_trail --scenery "KSEA Demo Area"
cargo xtask install --all --release --out-dir dist           # every example, into dist/ (CI)
```

The example name can also be given as its file name (`ex7_menus.rs`, as tab completion gives it). An unknown name lists the examples and fails.

It's a thin layer over [cargo-xplm-install](../crates/cargo-xplm-install/README.md), the subcommand for users' plugins, so both behave the same: the X-Plane folder search, the install scopes, the picker, recent targets, the atomic replace (reinstalling while X-Plane runs is safe), `--out-dir` and `--universal` are described there. What the xtask adds is this repository's conventions for examples:

- **The examples are examples of the root package** (`xplm-oxide`), built with `cargo build --example <name>`. Only `cdylib` examples are listed, in natural order (`ex2` before `ex10`).
- **Features:** each example's `required-features` (from its `[[example]]` entry in `Cargo.toml`) are turned on, e.g. `imgui` for `ex0_testbench` and `ex11_imgui`.
- **Assets:** an example's assets live in `examples/<name>_assets/` (for example `examples/ex13_instances_assets/giant.obj`), and are copied to the plugin's `assets/` folder. The examples find them there with `plugin_folder()`, so they work in every scope.
- **`--all`** builds every example in turn. The recent targets are updated only after all of them are installed.

## Options

| Option | Meaning |
| --- | --- |
| `<example>` | The example to build; omit it to list them |
| `--all` | Build every example |
| `--release` | Build with the release profile |
| `--universal` | macOS: an Apple Silicon + Intel plugin (needs `rustup target add x86_64-apple-darwin`) |
| `--xplane <path>` | The X-Plane folder |
| `--out-dir <path>` | Write the plugin folders under `<path>` instead of installing |
| `--global` | Install into `Resources/plugins/` |
| `--aircraft <path>` | Install into this aircraft (its folder under `Aircraft/`) |
| `--scenery <package>` | Install into this scenery package |
| `--exact` | Picker: substring matching instead of fuzzy |

`cargo xtask install --help` lists them too.

## Where it's used

- **By hand,** to try an example or run the in-sim test bench ([docs/testbench.md](../docs/testbench.md)).
- **CI:** the `bundle` job in [`.github/workflows/rust.yml`](../.github/workflows/rust.yml) runs `cargo xtask install --all --release --out-dir dist` (with `--universal` on macOS) on each platform, then checks the plugins with `scripts/check_exports.py` and `scripts/check_xplane_version.py`.

It replaces `scripts/install_plugin.py`, which takes the same options and is kept until [plan 25](../docs/sub-plans/25-install-tool.md) is finished.

## Adding a task

Add a variant to the `Task` enum in [`src/main.rs`](src/main.rs), with its own `clap` arguments, and a function that runs it. Put shared logic in a library crate (as `install` does with `cargo-xplm-install`), not in the xtask.
