#!/usr/bin/env python3
"""
Build an xplm-oxide example plugin and install it into X-Plane.

Superseded by `cargo xtask install` (docs/sub-plans/25-install-tool.md), which takes the same
options. Kept until the Rust tool has passed its checks (plan 25, chunk 5), then deleted.

Usage:
    python3 scripts/install_plugin.py                       # list available examples
    python3 scripts/install_plugin.py ex7_menus             # debug build + install
    python3 scripts/install_plugin.py ex7_menus --release   # optimized build + install
    python3 scripts/install_plugin.py --all --release --out-dir dist   # bundle every example (CI)

The plugin is installed using X-Plane's per-platform folder layout:

    X-Plane 12/Resources/plugins/<name>/mac_x64/<name>.xpl   (macOS)
    X-Plane 12/Resources/plugins/<name>/win_x64/<name>.xpl   (Windows)
    X-Plane 12/Resources/plugins/<name>/lin_x64/<name>.xpl   (Linux)

The X-Plane folder is taken from --xplane, then the XPLANE_DIR environment variable,
then the default install location ("~/X-Plane 12", or "C:\\X-Plane 12" on Windows).

With --out-dir, the same <name>/<platform>/<name>.xpl layout is written under that folder
instead, and no X-Plane folder is needed.

If the example has an assets folder, examples/<name>_assets/ (e.g. objects and textures), it's
copied to <name>/assets/ next to the platform folders. The plugin finds it at
Resources/plugins/<name>/assets/.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
EXAMPLES_DIR = REPO_ROOT / "examples"


def fail(message: str, code: int = 1) -> None:
    print(f"error: {message}", file=sys.stderr)
    sys.exit(code)


def list_examples() -> list[str]:
    """Example names, in natural order (ex2 before ex10).

    Covers single-file examples (examples/<name>.rs) and multi-file ones (examples/<name>/main.rs).
    """
    names = [path.stem for path in EXAMPLES_DIR.glob("*.rs")]
    names += [path.parent.name for path in EXAMPLES_DIR.glob("*/main.rs")]
    return sorted(names, key=lambda name: [int(part) if part.isdigit() else part for part in re.split(r"(\d+)", name)])


def print_examples() -> None:
    print("Available examples:")
    for name in list_examples():
        print(f"  {name}")


def platform_layout(name: str) -> tuple[str, str]:
    """Return (built library file name, X-Plane plugin subfolder) for this platform."""
    if sys.platform == "darwin":
        return f"lib{name}.dylib", "mac_x64"
    if sys.platform == "win32":
        return f"{name}.dll", "win_x64"
    if sys.platform.startswith("linux"):
        return f"lib{name}.so", "lin_x64"
    fail(f"unsupported platform: {sys.platform}")
    raise AssertionError  # unreachable; keeps type checkers happy


def resolve_xplane_dir(cli_value: str | None) -> Path:
    if cli_value:
        xplane = Path(cli_value)
    elif os.environ.get("XPLANE_DIR"):
        xplane = Path(os.environ["XPLANE_DIR"])
    elif sys.platform == "win32":
        xplane = Path("C:/X-Plane 12")
    else:
        xplane = Path.home() / "X-Plane 12"

    xplane = xplane.expanduser()
    if not (xplane / "Resources" / "plugins").is_dir():
        fail(
            f"'{xplane}' doesn't look like an X-Plane folder (no Resources/plugins inside).\n"
            "       Pass --xplane PATH or set the XPLANE_DIR environment variable."
        )
    return xplane


def cargo_target_dir() -> Path:
    """The Cargo target directory (respects CARGO_TARGET_DIR and .cargo/config.toml)."""
    result = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        fail(f"cargo metadata failed:\n{result.stderr}")
    return Path(json.loads(result.stdout)["target_directory"])


def required_features(name: str) -> list[str]:
    """The cargo features the example's [[example]] entry requires (its `required-features`)."""
    result = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        fail(f"cargo metadata failed:\n{result.stderr}")
    for package in json.loads(result.stdout)["packages"]:
        for target in package["targets"]:
            if target["name"] == name and "example" in target["kind"]:
                return target.get("required-features", [])
    return []


def cargo_build(name: str, release: bool, target: str | None = None) -> None:
    command = ["cargo", "build", "--example", name]
    features = required_features(name)
    if features:
        command += ["--features", ",".join(features)]
    if release:
        command.append("--release")
    if target:
        command += ["--target", target]

    print(f"$ {' '.join(command)}", flush=True)
    result = subprocess.run(command, cwd=REPO_ROOT)
    if result.returncode != 0:
        if target:
            print(f"hint: if the target is missing, run: rustup target add {target}", file=sys.stderr)
        sys.exit(result.returncode)


def build(name: str, library: str, release: bool, universal: bool, work_dir: Path) -> Path:
    """Build the example and return the path of the library to install."""
    profile = "release" if release else "debug"
    target_dir = cargo_target_dir()

    if not universal:
        cargo_build(name, release)
        built = target_dir / profile / "examples" / library
    else:
        if sys.platform != "darwin":
            fail("--universal is only supported on macOS")
        slices = []
        for target in ("aarch64-apple-darwin", "x86_64-apple-darwin"):
            cargo_build(name, release, target)
            slices.append(str(target_dir / target / profile / "examples" / library))
        built = work_dir / library
        print("$ lipo -create (arm64 + x86_64)", flush=True)
        subprocess.run(["lipo", "-create", "-output", str(built), *slices], check=True)

    if not built.is_file():
        fail(f"build succeeded but the library wasn't found at {built}")
    return built


def install(built: Path, destination: Path) -> None:
    """Copy `built` to `destination`, replacing any existing file atomically.

    The new file is written next to the destination and then renamed over it. On macOS this
    gives it a fresh inode, so a running X-Plane that has the old plugin loaded is not killed
    for a code-signature mismatch.
    """
    destination.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(dir=destination.parent, prefix=".install-", suffix=".xpl")
    os.close(fd)
    tmp_path = Path(tmp_name)
    try:
        shutil.copy2(built, tmp_path)
        os.replace(tmp_path, destination)
    except PermissionError:
        tmp_path.unlink(missing_ok=True)
        fail(f"can't replace {destination}: it's in use.\n       Quit X-Plane (or disable the plugin) and retry.")
    except BaseException:
        tmp_path.unlink(missing_ok=True)
        raise


def install_assets(name: str, plugin_dir: Path) -> Path | None:
    """Copy examples/<name>_assets/ to <plugin_dir>/assets/, if the example has one.

    Files are overwritten; files that were removed from the assets folder are left in place.
    Returns the destination, or None if the example has no assets.
    """
    source = EXAMPLES_DIR / f"{name}_assets"
    if not source.is_dir():
        return None
    destination = plugin_dir / "assets"
    shutil.copytree(source, destination, dirs_exist_ok=True)
    return destination


def main() -> None:
    parser = argparse.ArgumentParser(description="Build an xplm-oxide example plugin and install it into X-Plane.")
    parser.add_argument("example", nargs="?", help="example name, e.g. ex7_menus (omit to list examples)")
    parser.add_argument("--release", action="store_true", help="build with the optimized release profile")
    parser.add_argument("--xplane", metavar="PATH", help="X-Plane folder (default: $XPLANE_DIR or ~/X-Plane 12)")
    parser.add_argument("--universal", action="store_true", help="macOS only: build an arm64 + x86_64 universal plugin")
    parser.add_argument("--out-dir", metavar="PATH", help="write <name>/<platform>/<name>.xpl under PATH instead of installing into X-Plane")
    parser.add_argument("--all", action="store_true", help="build every example")
    args = parser.parse_args()

    if args.all:
        names = list_examples()
    elif args.example:
        names = [args.example.removesuffix(".rs")]
    else:
        print_examples()
        return

    for name in names:
        if name not in list_examples():
            print(f"error: unknown example '{name}'", file=sys.stderr)
            print_examples()
            sys.exit(1)

    plugins_dir = Path(args.out_dir) if args.out_dir else resolve_xplane_dir(args.xplane) / "Resources" / "plugins"

    for name in names:
        library, subfolder = platform_layout(name)
        destination = plugins_dir / name / subfolder / f"{name}.xpl"

        with tempfile.TemporaryDirectory() as work:
            built = build(name, library, args.release, args.universal, Path(work))
            install(built, destination)

        print(f"\nInstalled {built.name} as:\n  {destination}")
        assets = install_assets(name, plugins_dir / name)
        if assets:
            print(f"Copied its assets to:\n  {assets}")

    if not args.out_dir:
        print("Restart X-Plane to load it (or reload a running plugin via reload_this_plugin(true)).")


if __name__ == "__main__":
    main()
