#!/usr/bin/env python3
"""
Generate the map icon sheet for ex18_map_trail.

Usage:
    python3 scripts/make_map_icons.py

Writes examples/ex18_map_trail_assets/trail_icons.png: a 192 x 64 RGBA sheet of three 64-pixel
cells, in a 3 x 1 grid (the layout XPLMDrawMapIconFromSheet reads; row 0 is the bottom row):

    column 0   a dot: a breadcrumb on the trail
    column 1   an arrow pointing up: the aircraft, turned to its track
    column 2   a ring: spare

Each is magenta with a dark outline, so it shows on every map style. The background is
transparent. Edges are anti-aliased by sampling each pixel 4 x 4 times. The output is checked in,
so building the example doesn't need Python. Standard library only.
"""

import math
import struct
import sys
import zlib
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
OUT = REPO_ROOT / "examples" / "ex18_map_trail_assets" / "trail_icons.png"

CELL = 64
COLUMNS = 3
FILL = (230, 60, 200)  # magenta
OUTLINE = (40, 20, 40)  # nearly black
SAMPLES = 4  # per axis, per pixel


def dot(x: float, y: float):
    """A filled circle with an outline; x, y in -1..1, y up."""
    r = math.hypot(x, y)
    if r <= 0.42:
        return FILL
    if r <= 0.55:
        return OUTLINE
    return None


def ring(x: float, y: float):
    r = math.hypot(x, y)
    if 0.45 <= r <= 0.62:
        return FILL
    if 0.36 <= r <= 0.72:
        return OUTLINE
    return None


def inside_triangle(x: float, y: float, a, b, c) -> bool:
    def side(p, q, r):
        return (r[0] - q[0]) * (p[1] - q[1]) - (r[1] - q[1]) * (p[0] - q[0])

    d1, d2, d3 = side((x, y), a, b), side((x, y), b, c), side((x, y), c, a)
    has_neg = d1 < 0 or d2 < 0 or d3 < 0
    has_pos = d1 > 0 or d2 > 0 or d3 > 0
    return not (has_neg and has_pos)


def arrow(x: float, y: float):
    """An arrowhead pointing up (+y), with an outline."""
    outer = ((0.0, 0.92), (-0.68, -0.72), (0.68, -0.72))
    inner = ((0.0, 0.62), (-0.46, -0.55), (0.46, -0.55))
    if inside_triangle(x, y, *inner):
        return FILL
    if inside_triangle(x, y, *outer):
        return OUTLINE
    return None


SHAPES = [dot, arrow, ring]


def pixel(shape, px: int, py: int) -> tuple[int, int, int, int]:
    """One pixel of a cell, averaged over SAMPLES x SAMPLES points. py = 0 is the top row."""
    rgb = [0, 0, 0]
    covered = 0
    for sy in range(SAMPLES):
        for sx in range(SAMPLES):
            # -1..1 across the cell, y up.
            x = (px + (sx + 0.5) / SAMPLES) / CELL * 2 - 1
            y = 1 - (py + (sy + 0.5) / SAMPLES) / CELL * 2
            colour = shape(x, y)
            if colour:
                covered += 1
                rgb = [rgb[i] + colour[i] for i in range(3)]
    if covered == 0:
        return (0, 0, 0, 0)
    alpha = round(255 * covered / SAMPLES**2)
    return (*(round(c / covered) for c in rgb), alpha)


def png_rgba(width: int, height: int, rows: list[bytes]) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)  # 8-bit RGBA, no interlace
    raw = b"".join(b"\x00" + row for row in rows)  # filter type 0 on every scanline
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def main() -> int:
    rows = []
    for py in range(CELL):
        row = bytearray()
        for column in range(COLUMNS):
            for px in range(CELL):
                row += bytes(pixel(SHAPES[column], px, py))
        rows.append(bytes(row))
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_bytes(png_rgba(CELL * COLUMNS, CELL, rows))
    print(f"wrote {OUT.relative_to(REPO_ROOT)}: {CELL * COLUMNS} x {CELL}, {COLUMNS} cells")
    return 0


if __name__ == "__main__":
    sys.exit(main())
