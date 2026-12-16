# cargo-xplm changelog

Changes to `cargo-xplm`, the `cargo xplm` subcommand. It has its own version, separate from `xplm-oxide`'s. How a release is made: [RELEASING.md](https://github.com/inner-marker/xplm-oxide/blob/master/RELEASING.md).

Semver covers the command line and the `[package.metadata.xplm]` settings. The library API is meant for the binary and the repository's `xtask`, and may change in any release. It's pre-1.0: a breaking change raises the minor version (0.1 → 0.2), and anything else raises the patch version.

## Unreleased

## 0.1.0 - 2026-12-16

The first release on crates.io.

- **`cargo xplm install`** builds an X-Plane plugin written with `xplm-oxide` and installs it as `<name>/<platform>/<name>.xpl`:
  - globally (`--global`), into an aircraft (`--aircraft <path>`) or into a scenery package (`--scenery <package>`);
  - or under a folder of your choice (`--out-dir`), to ship.
- **Finding X-Plane:** `--xplane`, `XPLANE_DIR`, the X-Plane installer's list of installs, then `~/X-Plane 12`.
- **The picker:** without a scope flag and with a terminal, an interactive, filterable picker asks where to install, with the last 5 targets first.
- **Assets:** a folder named by `[package.metadata.xplm] assets` is installed as the plugin's `assets/` folder.
- **Safe reinstall:** the plugin is replaced atomically, so reinstalling while X-Plane runs is safe on macOS.
- **macOS universal plugins:** `--universal` builds a combined Apple Silicon + Intel plugin.
- `cargo xplm` on its own prints help.
- **Tested** in X-Plane 12.4.4 on macOS. On Windows and Linux it's built and run in CI, but not yet tried with X-Plane.

**Renamed from `cargo-xplm-install`**, its working name when it was only on GitHub (`cargo xplm-install`):

- The old `[package.metadata.xplm-install]` table is still read, with a warning to rename it.
- Recent targets are read from the old `xplm-install` config folder until the new `cargo-xplm` one has its own.
