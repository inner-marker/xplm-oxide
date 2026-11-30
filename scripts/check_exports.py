#!/usr/bin/env python3
"""
Check that every built plugin exports the five X-Plane entry points.

Usage:
    python3 scripts/check_exports.py dist     # checks every .xpl under dist/

X-Plane won't load a plugin that is missing any of them, so CI runs this on each platform's
bundle. The symbol table is read with `nm` on macOS and Linux, and `llvm-readobj` (or
`dumpbin`) on Windows.
"""

import re
import shutil
import subprocess
import sys
from pathlib import Path

ENTRY_POINTS = ("XPluginStart", "XPluginStop", "XPluginEnable", "XPluginDisable", "XPluginReceiveMessage")


def fail(message: str) -> None:
    print(f"error: {message}", file=sys.stderr)
    sys.exit(1)


def windows_symbol_command(plugin: Path, llvm_flag: str, dumpbin_flag: str) -> list[str]:
    """The command that lists one kind of symbol in a Windows DLL: `llvm-readobj` with
    `llvm_flag` if it's installed, otherwise `dumpbin` with `dumpbin_flag`.

    Shared with `check_xplane_version.py`.
    """
    readobj = shutil.which("llvm-readobj")
    default = Path("C:/Program Files/LLVM/bin/llvm-readobj.exe")
    if readobj is None and default.is_file():
        readobj = str(default)
    if readobj:
        return [readobj, llvm_flag, str(plugin)]
    if shutil.which("dumpbin"):
        return ["dumpbin", dumpbin_flag, str(plugin)]
    fail("neither llvm-readobj nor dumpbin was found")
    raise AssertionError  # unreachable; keeps type checkers happy


def export_command(plugin: Path) -> list[str]:
    """The command that lists `plugin`'s exported symbols on this platform."""
    if sys.platform == "darwin":
        return ["nm", "-gU", str(plugin)]
    if sys.platform.startswith("linux"):
        return ["nm", "-D", "--defined-only", str(plugin)]
    if sys.platform == "win32":
        return windows_symbol_command(plugin, "--coff-exports", "/exports")
    fail(f"unsupported platform: {sys.platform}")
    raise AssertionError  # unreachable; keeps type checkers happy


def missing_exports(plugin: Path) -> list[str]:
    result = subprocess.run(export_command(plugin), capture_output=True, text=True)
    if result.returncode != 0:
        fail(f"listing exports of {plugin} failed:\n{result.stderr}")
    # Mach-O symbols carry a leading underscore.
    return [name for name in ENTRY_POINTS if not re.search(rf"\b_?{name}\b", result.stdout)]


def main() -> None:
    if len(sys.argv) != 2:
        fail("usage: check_exports.py DIR")

    plugins = sorted(Path(sys.argv[1]).rglob("*.xpl"))
    if not plugins:
        fail(f"no .xpl files found under {sys.argv[1]}")

    failed = False
    for plugin in plugins:
        missing = missing_exports(plugin)
        if missing:
            failed = True
            print(f"FAIL {plugin}: missing {', '.join(missing)}")
        else:
            print(f"ok   {plugin}")

    if failed:
        sys.exit(1)


if __name__ == "__main__":
    main()
