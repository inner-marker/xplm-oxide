#!/usr/bin/env python3
"""
Report the oldest X-Plane version a built plugin can load in.

Usage:
    python3 scripts/check_xplane_version.py PLUGIN.xpl            # one plugin
    python3 scripts/check_xplane_version.py dist                  # every .xpl under dist/
    python3 scripts/check_xplane_version.py dist --max-level 420  # fail if any needs more than 4.2

A plugin needs the X-Plane version of the newest SDK function it imports: if X-Plane doesn't have
one of them, the plugin fails to load. This lists the plugin's imported SDK functions that are
newer than XPLM 4.0, grouped by SDK level, and the X-Plane version that level needs.

Each function's level comes from the `#if defined(XPLM4N0)` guard around it in the SDK headers
(crates/xplm-oxide-sys/SDK/CHeaders), so it stays right when the SDK is updated. Imports are read
with `nm` on macOS and Linux, and `llvm-readobj` (or `dumpbin`) on Windows.

Only checked on macOS so far; the Windows and Linux paths follow the tools' documented output.
"""

import argparse
import re
import subprocess
import sys
from pathlib import Path

from check_exports import fail, windows_symbol_command

REPO_ROOT = Path(__file__).resolve().parent.parent
HEADERS_DIR = REPO_ROOT / "crates" / "xplm-oxide-sys" / "SDK" / "CHeaders"

# The first X-Plane version with each SDK level, from the SDK's release notes
# (crates/xplm-oxide-sys/SDK/README.txt). Same table as `SdkVersion::xplane_version` in Rust.
XPLANE_FOR_LEVEL = {400: "12.04", 410: "12.1.0", 420: "12.3.0", 430: "12.4.0", 440: "12.4.4"}

# Every X-Plane xplm-oxide supports has XPLM 4.0, so older guards (XPLM200 ... XPLM303) count as
# 4.0 too.
BASE_LEVEL = 400

GUARD_OPEN = re.compile(r"#\s*if\s+defined\s*\(\s*XPLM(\d+)\s*\)")
FUNCTION_DECLARATION = re.compile(r"(?:XPLM_API|WIDGET_API)\s+.*?\b(XP\w+)\s*\(")
SYMBOL = re.compile(r"\b_?(XP[A-Za-z]\w*)\b")


def describe(level: int) -> str:
    """E.g. "XPLM 4.2 (X-Plane 12.3.0)"."""
    known = max(known for known in XPLANE_FOR_LEVEL if known <= level)
    return f"XPLM {level // 100}.{level // 10 % 10} (X-Plane {XPLANE_FOR_LEVEL[known]})"


def header_levels(headers_dir: Path) -> dict[str, int]:
    """Map every SDK function declared in the headers to its SDK level (e.g. 420).

    Tracks the stack of `#if` blocks in each header; a function's level is the innermost
    `XPLMnnn` guard around it, or BASE_LEVEL with none. Other `#if`s (e.g. platform checks) are
    pushed as None, so their `#endif`s pop the right entry.
    """
    levels: dict[str, int] = {}
    for header in sorted(headers_dir.rglob("*.h")):
        if "Wrappers" in header.parts:  # C++ wrapper classes; not part of the C API
            continue
        guards: list[int | None] = []
        for line in header.read_text(errors="ignore").splitlines():
            stripped = line.strip()
            if stripped.startswith("#if"):
                match = GUARD_OPEN.match(stripped)
                guards.append(int(match.group(1)) if match else None)
            elif stripped.startswith("#endif") and guards:
                guards.pop()
            declaration = FUNCTION_DECLARATION.match(stripped)
            if declaration:
                version_guards = [guard for guard in guards if guard is not None]
                innermost = version_guards[-1] if version_guards else BASE_LEVEL
                levels[declaration.group(1)] = max(innermost, BASE_LEVEL)
    return levels


def import_command(plugin: Path) -> list[str]:
    """The command that lists `plugin`'s imported (undefined) symbols on this platform."""
    if sys.platform == "darwin":
        return ["nm", "-u", str(plugin)]
    if sys.platform.startswith("linux"):
        return ["nm", "-D", "--undefined-only", str(plugin)]
    if sys.platform == "win32":
        return windows_symbol_command(plugin, "--coff-imports", "/imports")
    fail(f"unsupported platform: {sys.platform}")
    raise AssertionError  # unreachable; keeps type checkers happy


def imported_sdk_functions(plugin: Path, levels: dict[str, int]) -> set[str]:
    """The SDK functions `plugin` imports. Any `XP…` name in the tool's output that the headers
    declare counts, so the different output formats of nm, llvm-readobj and dumpbin all work."""
    result = subprocess.run(import_command(plugin), capture_output=True, text=True)
    if result.returncode != 0:
        fail(f"listing imports of {plugin} failed:\n{result.stderr}")
    return {name for name in SYMBOL.findall(result.stdout) if name in levels}


def report(plugin: Path, levels: dict[str, int]) -> int:
    """Print the plugin's newer-than-4.0 imports by level; return the level it needs."""
    imports = imported_sdk_functions(plugin, levels)
    needed = max((levels[name] for name in imports), default=BASE_LEVEL)
    print(f"{plugin}: {len(imports)} SDK functions imported")
    for level in sorted({levels[name] for name in imports if levels[name] > BASE_LEVEL}):
        names = sorted(name for name in imports if levels[name] == level)
        print(f"  {describe(level)}: {', '.join(names)}")
    print(f"  needs {describe(needed)}")
    return needed


def plugins_in(paths: list[str]) -> list[Path]:
    """The plugin files named, with directories searched for .xpl files."""
    plugins: list[Path] = []
    for name in paths:
        path = Path(name)
        if path.is_dir():
            plugins += sorted(path.rglob("*.xpl"))
        elif path.is_file():
            plugins.append(path)
        else:
            fail(f"no such file or folder: {name}")
    if not plugins:
        fail(f"no plugins found in {', '.join(paths)}")
    return plugins


def main() -> None:
    parser = argparse.ArgumentParser(description="Report the oldest X-Plane version a built plugin can load in.")
    parser.add_argument("paths", nargs="+", help="plugin files (.xpl, .dylib, .so, .dll), or folders to search for .xpl files")
    parser.add_argument("--max-level", type=int, metavar="LEVEL", help="fail if a plugin needs a newer SDK level than this, e.g. 420 for XPLM 4.2")
    args = parser.parse_args()

    if args.max_level is not None and args.max_level < BASE_LEVEL:
        fail(f"--max-level must be at least {BASE_LEVEL} (XPLM 4.0)")

    levels = header_levels(HEADERS_DIR)
    if not levels:
        fail(f"no SDK functions found in {HEADERS_DIR}")

    # Report every plugin, then list the ones that need more than --max-level.
    needed = {plugin: report(plugin, levels) for plugin in plugins_in(args.paths)}
    too_new = [plugin for plugin, level in needed.items() if args.max_level is not None and level > args.max_level]
    if too_new:
        print(f"\nFAIL: needs more than {describe(args.max_level)}: {', '.join(map(str, too_new))}")
        sys.exit(1)


if __name__ == "__main__":
    main()
