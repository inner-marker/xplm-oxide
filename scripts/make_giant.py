#!/usr/bin/env python3
"""
Generate the "giant": an animated, textured OBJ8 test object for the instance API.

Usage:
    python3 scripts/make_giant.py

Writes, into examples/ex13_instances_assets/ and examples/ex17_jumping_giant_assets/ (the same
files in both, so each example installs its own copy):
    giant.obj      the object (OBJ8, X-Plane 12)
    giant.png      albedo texture, 512 x 512
    giant_LIT.png  night (emissive) texture, 512 x 512

The output is checked in, so building the examples doesn't need Python. Re-run this script after
changing it, and commit the new files. Standard library only.

The giant is about 30 m tall, built from boxes, standing on its origin and facing south (+Z).
See docs/sub-plans/archive/05-instance.md ("Test object") for the design. Its parts:

    legs                squat: knees bend     custom   xplm_oxide/giant/crouch     (0 to 1)
    torso and above     sink as the knees bend (same dataref), so the feet stay planted
    head                turns +-60 degrees     custom   xplm_oxide/giant/head_turn  (-1 to 1)
    antenna on the head hidden below 0.5       custom   xplm_oxide/giant/antenna    (0 or 1)
    left arm (+X side)  waves forever          default  sim/time/total_running_time_sec (looped)
    right arm (-X side) raises and waves       custom   xplm_oxide/giant/wave       (0 to 1)
    eyes, chest panel   glow (lit texture)     custom   xplm_oxide/giant/glow       (0 to 1)
    lights              obs_red_day on the antenna; airplane_beacon on the right hand

The five custom datarefs are meant to be an instance's datarefs, in this order:
head_turn, wave, antenna, glow, crouch. (crouch is last so the first four keep their places.)

The squat: each leg is a shin (ankle to knee) and a thigh (knee to hip) of the same length. The
shin turns forward about the ankle by up to 60 degrees; the thigh, inside it, turns back about the
knee by twice that; so the hip stays straight above the ankle, at 2 * 6 m * cos(angle), and the
feet don't move. Everything above the hips moves down to meet it.

OBJ8 conventions used (https://developer.x-plane.com/article/obj8-file-format-specification/):
- metres; +X east, +Y up, +Z south; the origin is the point on the ground the object stands on
- a triangle's front face is the side its vertices appear clockwise from (checked against the
  stock windsock, and checked again for this file before it's written)
- texture t = 0 is the bottom of the image
- a part rotates about a joint by: translate to the joint, rotate, translate back
- a positive rotation is counterclockwise looking back down the axis (right-hand rule)
"""

import math
import struct
import sys
import zlib
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
OUT_DIRS = [
    REPO_ROOT / "examples" / "ex13_instances_assets",
    REPO_ROOT / "examples" / "ex17_jumping_giant_assets",
]

# Datarefs. Keep the custom ones in this order: it's the order an instance lists them in.
HEAD_TURN = "xplm_oxide/giant/head_turn"
WAVE = "xplm_oxide/giant/wave"
ANTENNA = "xplm_oxide/giant/antenna"
GLOW = "xplm_oxide/giant/glow"
CROUCH = "xplm_oxide/giant/crouch"
TIME = "sim/time/total_running_time_sec"

# ---------------------------------------------------------------------------------------------
# Texture atlas: a 4 x 4 grid of 128-pixel cells. Each region is (column, row), row 0 at the top
# of the image.

TEX_SIZE = 512
CELL = 128
GRID = TEX_SIZE // CELL
REGIONS = {
    "body": (0, 0),
    "chest": (1, 0),
    "legs": (2, 0),
    "head": (3, 0),
    "face": (0, 1),
    "arm": (1, 1),
    "hand": (2, 1),
    "antenna": (3, 1),
    "top": (0, 2),
}
# UVs are inset this many pixels from each cell edge, so filtering doesn't bleed in neighbours.
INSET = 2


def region_uv(name: str) -> tuple[float, float, float, float]:
    """(s0, t0, s1, t1) of a region, with t = 0 at the bottom of the image."""
    col, row = REGIONS[name]
    s0 = (col * CELL + INSET) / TEX_SIZE
    s1 = ((col + 1) * CELL - INSET) / TEX_SIZE
    # Row 0 is the top of the image, which is t = 1.
    t1 = 1.0 - (row * CELL + INSET) / TEX_SIZE
    t0 = 1.0 - ((row + 1) * CELL - INSET) / TEX_SIZE
    return s0, t0, s1, t1


def paint(region: str, u: int, v: int, lit: bool) -> tuple[int, int, int]:
    """Colour of pixel (u, v) inside a region's cell, v = 0 at the top of the cell."""
    black = (0, 0, 0)
    # Eyes and the chest panel are the only parts that glow.
    eye = (28 <= v <= 56) and (20 <= u <= 50 or 78 <= u <= 108)
    panel = 34 <= u <= 94 and 30 <= v <= 98
    if lit:
        if region == "face" and eye:
            return (255, 230, 80)
        if region == "chest" and panel:
            return (80, 230, 255)
        return black
    edge = u < 4 or v < 4 or u >= CELL - 4 or v >= CELL - 4
    if region == "body":
        return (55, 75, 125) if (u % 32 < 2 or v % 32 < 2) else (35, 55, 105)
    if region == "chest":
        if panel:
            return (60, 170, 200) if not (u % 12 < 2) else (40, 120, 150)
        return (35, 55, 105)
    if region == "legs":
        return (90, 90, 100) if v % 16 < 3 else (125, 125, 135)
    if region == "head":
        return (150, 150, 160) if edge else (195, 195, 205)
    if region == "face":
        if eye:
            return (240, 210, 60)
        if 84 <= v <= 92 and 30 <= u <= 98:
            return (60, 50, 50)
        return (195, 195, 205)
    if region == "arm":
        return (120, 60, 20) if 56 <= v <= 72 else (225, 125, 40)
    if region == "hand":
        return (235, 205, 70)
    if region == "antenna":
        return (210, 40, 40) if (v // 16) % 2 == 0 else (240, 240, 240)
    if region == "top":
        return (70, 70, 78)
    raise ValueError(f"no painter for region {region!r}")


def make_texture(lit: bool) -> bytes:
    """The atlas as PNG bytes (8-bit RGB)."""
    by_cell = {cell: name for name, cell in REGIONS.items()}
    rows = []
    for y in range(TEX_SIZE):
        row = bytearray([0])  # filter type 0 (none) for this scanline
        for x in range(TEX_SIZE):
            cell = (x // CELL, y // CELL)
            name = by_cell.get(cell)
            if name:
                colour = paint(name, x % CELL, y % CELL, lit)
            else:
                # Unused cells match the dark "top" region, so nothing bright bleeds into
                # neighbouring cells in X-Plane's smaller (mipmap) versions of the texture.
                colour = (0, 0, 0) if lit else (70, 70, 78)
            row += bytes(colour)
        rows.append(bytes(row))
    return png(TEX_SIZE, TEX_SIZE, b"".join(rows))


def png(width: int, height: int, raw_scanlines: bytes) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)  # 8-bit RGB, no interlace
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw_scanlines, 9))
        + chunk(b"IEND", b"")
    )


# ---------------------------------------------------------------------------------------------
# Geometry


def sub(a, b):
    return tuple(a[i] - b[i] for i in range(3))


def add(a, b):
    return tuple(a[i] + b[i] for i in range(3))


def scale(a, k):
    return tuple(a[i] * k for i in range(3))


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def dot(a, b):
    return sum(a[i] * b[i] for i in range(3))


# Each face: (outward normal, "up" direction on the face as seen from outside).
FACES = {
    "front": ((0, 0, 1), (0, 1, 0)),
    "back": ((0, 0, -1), (0, 1, 0)),
    "east": ((1, 0, 0), (0, 1, 0)),
    "west": ((-1, 0, 0), (0, 1, 0)),
    "top": ((0, 1, 0), (0, 0, -1)),
    "bottom": ((0, -1, 0), (0, 0, 1)),
}


class Mesh:
    """Vertices (VT) and indices (IDX) for the whole object, with a named index range per part."""

    def __init__(self):
        self.vertices = []  # (x, y, z, nx, ny, nz, s, t)
        self.indices = []
        self.parts = {}  # name -> (first index, index count)

    def part(self, name: str, boxes) -> None:
        start = len(self.indices)
        for box in boxes:
            self.box(*box)
        self.parts[name] = (start, len(self.indices) - start)

    def box(self, centre, size, regions: dict) -> None:
        """A box at `centre` with `size` (x, y, z); `regions` maps a face name to an atlas region
        (missing faces use "top")."""
        half = scale(size, 0.5)
        for face, (normal, up) in FACES.items():
            # The viewer looks at the face from outside, along -normal. Right = forward x up.
            right = cross(scale(normal, -1), up)
            centre_of_face = add(centre, tuple(normal[i] * half[i] for i in range(3)))
            half_right = abs(dot(right, half))
            half_up = abs(dot(up, half))
            r = scale(right, half_right)
            u = scale(up, half_up)
            # Clockwise as seen from outside: top-left, top-right, bottom-right, bottom-left.
            corners = [
                add(sub(centre_of_face, r), u),
                add(add(centre_of_face, r), u),
                sub(add(centre_of_face, r), u),
                sub(sub(centre_of_face, r), u),
            ]
            s0, t0, s1, t1 = region_uv(regions.get(face, "top"))
            uvs = [(s0, t1), (s1, t1), (s1, t0), (s0, t0)]
            base = len(self.vertices)
            for corner, (s, t) in zip(corners, uvs):
                self.vertices.append((*corner, *normal, s, t))
            self.indices += [base, base + 1, base + 2, base, base + 2, base + 3]

    def check_winding(self) -> None:
        """Every triangle must be clockwise seen from the side its normal points to: the edge
        cross product points against the normal (as in every triangle of the stock windsock)."""
        for i in range(0, len(self.indices), 3):
            a, b, c = (self.vertices[j] for j in self.indices[i : i + 3])
            e1 = sub(b[:3], a[:3])
            e2 = sub(c[:3], a[:3])
            if dot(cross(e1, e2), a[3:6]) >= 0:
                raise SystemExit(f"winding check failed at triangle {i // 3}")


def side_faces(region: str, front: str | None = None) -> dict:
    faces = {"front": front or region, "back": region, "east": region, "west": region}
    return faces


# Dimensions (metres).
LEG_X = 1.6  # each leg's centre, either side of the origin
SHIN_LEN = THIGH_LEN = 6.0  # equal, so the hip stays over the ankle in a squat (see the docstring)
KNEE_Y = SHIN_LEN
HIP_Y = SHIN_LEN + THIGH_LEN  # the torso's bottom
SHIN = (2.4, SHIN_LEN, 2.6)
THIGH = (2.4, THIGH_LEN, 2.6)
MAX_KNEE_DEGREES = 60.0  # how far a shin tips forward at crouch = 1
TORSO_CENTRE, TORSO = (0.0, 17.0, 0.0), (9.0, 10.0, 4.0)
HEAD_CENTRE, HEAD = (0.0, 24.0, 0.0), (4.0, 4.0, 4.0)
ANTENNA_CENTRE, ANTENNA_SIZE = (0.0, 27.5, 0.0), (0.3, 3.0, 0.3)
ANTENNA_LIGHT = (0.0, 29.3, 0.0)
ARM_X = 5.25  # shoulder x; the left arm is at +X, the right arm at -X (the giant faces +Z)
SHOULDER_Y, ELBOW_Y = 20.75, 16.5
UPPER_ARM = (1.5, 5.5, 1.5)
UPPER_ARM_Y = 18.5
FOREARM = (1.3, 5.0, 1.3)
FOREARM_Y = 14.0
HAND = (1.8, 1.8, 1.8)
HAND_Y = 10.8
HAND_LIGHT_Y = 9.7


def build_mesh() -> Mesh:
    mesh = Mesh()
    for side, x in (("left", LEG_X), ("right", -LEG_X)):
        mesh.part(f"{side}_shin", [((x, SHIN_LEN / 2, 0.0), SHIN, side_faces("legs"))])
        mesh.part(f"{side}_thigh", [((x, KNEE_Y + THIGH_LEN / 2, 0.0), THIGH, side_faces("legs"))])
    mesh.part("torso", [(TORSO_CENTRE, TORSO, side_faces("body", front="chest"))])
    mesh.part("head", [(HEAD_CENTRE, HEAD, {**side_faces("head", front="face"), "top": "head"})])
    mesh.part("antenna", [(ANTENNA_CENTRE, ANTENNA_SIZE, {**side_faces("antenna"), "top": "antenna"})])
    for side, x in (("left", ARM_X), ("right", -ARM_X)):
        mesh.part(f"{side}_upper_arm", [((x, UPPER_ARM_Y, 0.0), UPPER_ARM, side_faces("arm"))])
        mesh.part(
            f"{side}_forearm",
            [
                ((x, FOREARM_Y, 0.0), FOREARM, side_faces("arm")),
                ((x, HAND_Y, 0.0), HAND, {**side_faces("hand"), "bottom": "hand"}),
            ],
        )
    mesh.check_winding()
    return mesh


# ---------------------------------------------------------------------------------------------
# The OBJ file


def f(value: float) -> str:
    return f"{value:.6f}".rstrip("0").rstrip(".") if value != 0 else "0"


def pivot(x: float, y: float, z: float = 0.0) -> tuple[str, str]:
    """ANIM_trans lines that move to a joint and back, around a rotation."""
    there = f"ANIM_trans {f(x)} {f(y)} {f(z)} {f(x)} {f(y)} {f(z)} 0 0 none"
    back = f"ANIM_trans {f(-x)} {f(-y)} {f(-z)} {f(-x)} {f(-y)} {f(-z)} 0 0 none"
    return there, back


def tris(mesh: Mesh, part: str) -> str:
    start, count = mesh.parts[part]
    return f"TRIS {start} {count}"


def commands(mesh: Mesh) -> list[str]:
    left_shoulder = pivot(ARM_X, SHOULDER_Y)
    left_elbow = pivot(ARM_X, ELBOW_Y)
    right_shoulder = pivot(-ARM_X, SHOULDER_Y)
    right_elbow = pivot(-ARM_X, ELBOW_Y)
    return [
        "# The eyes and chest panel glow with the instance's glow value (lit texture).",
        f"ATTR_light_level 0 1 {GLOW}",
        "",
        *leg_commands(mesh),
        "",
        "# Everything above the hips sinks as the knees bend, so the feet stay on the ground.",
        "ANIM_begin",
        *hip_drop_keys(),
        tris(mesh, "torso"),
        "",
        "# Head: turns about the vertical axis through the origin. +60 degrees is towards +X.",
        "ANIM_begin",
        f"ANIM_rotate 0 1 0 -60 60 -1 1 {HEAD_TURN}",
        tris(mesh, "head"),
        "# Antenna: turns with the head; hidden while antenna < 0.5. Its light hides with it.",
        "ANIM_begin",
        f"ANIM_hide 0 0.5 {ANTENNA}",
        tris(mesh, "antenna"),
        f"LIGHT_NAMED obs_red_day {f(ANTENNA_LIGHT[0])} {f(ANTENNA_LIGHT[1])} {f(ANTENNA_LIGHT[2])}",
        "ANIM_end",
        "ANIM_end",
        "",
        "# Left arm (+X side): waves forever, driven by sim time (a default dataref), so every",
        "# instance waves together. Shoulder: a 4 s loop; elbow: a 1 s loop.",
        "ANIM_begin",
        left_shoulder[0],
        f"ANIM_rotate_begin 0 0 1 {TIME}",
        "ANIM_rotate_key 0 10",
        "ANIM_rotate_key 1 160",
        "ANIM_rotate_key 1.5 130",
        "ANIM_rotate_key 2 160",
        "ANIM_rotate_key 2.5 130",
        "ANIM_rotate_key 3 160",
        "ANIM_rotate_key 4 10",
        "ANIM_rotate_end",
        "ANIM_keyframe_loop 4",
        left_shoulder[1],
        tris(mesh, "left_upper_arm"),
        "ANIM_begin",
        left_elbow[0],
        f"ANIM_rotate_begin 0 0 1 {TIME}",
        "ANIM_rotate_key 0 0",
        "ANIM_rotate_key 0.5 40",
        "ANIM_rotate_key 1 0",
        "ANIM_rotate_end",
        "ANIM_keyframe_loop 1",
        left_elbow[1],
        tris(mesh, "left_forearm"),
        "ANIM_end",
        "ANIM_end",
        "",
        "# Right arm (-X side): raised by the instance's wave value (0 = down, 1 = up and bent).",
        "# A plugin waves it by moving wave between about 0.6 and 1. The hand carries a beacon",
        "# that flashes when the user's aircraft's beacon is on.",
        "ANIM_begin",
        right_shoulder[0],
        f"ANIM_rotate 0 0 1 -10 -160 0 1 {WAVE}",
        right_shoulder[1],
        tris(mesh, "right_upper_arm"),
        "ANIM_begin",
        right_elbow[0],
        f"ANIM_rotate 0 0 1 0 -45 0 1 {WAVE}",
        right_elbow[1],
        tris(mesh, "right_forearm"),
        f"LIGHT_NAMED airplane_beacon {f(-ARM_X)} {f(HAND_LIGHT_Y)} 0",
        "ANIM_end",
        "ANIM_end",
        "# (end of everything above the hips)",
        "ANIM_end",
    ]


def leg_commands(mesh: Mesh) -> list[str]:
    """The legs: each shin tips forward about its ankle, and its thigh back about the knee by
    twice as much. Both rotations are about the X axis; the ankle is on it, so the shin needs no
    pivot. A positive angle tips the knee towards +Z, the way the giant faces."""
    knee = pivot(0.0, KNEE_Y)
    lines = ["# Legs: a squat, driven by the instance's crouch value (0 = standing, 1 = full squat)."]
    for side in ("left", "right"):
        lines += [
            "ANIM_begin",
            f"ANIM_rotate 1 0 0 0 {f(MAX_KNEE_DEGREES)} 0 1 {CROUCH}",
            tris(mesh, f"{side}_shin"),
            "ANIM_begin",
            knee[0],
            f"ANIM_rotate 1 0 0 0 {f(-2 * MAX_KNEE_DEGREES)} 0 1 {CROUCH}",
            knee[1],
            tris(mesh, f"{side}_thigh"),
            "ANIM_end",
            "ANIM_end",
        ]
    return lines


# Crouch values at which the hip drop is keyframed. The drop goes with 1 - cos(angle), not linearly,
# so nine keys, 1/8 apart, keep the torso within about 3 cm of the hips (checked: 2.6 cm at worst).
HIP_DROP_KEYS = [i / 8 for i in range(9)]


def hip_drop(crouch: float) -> float:
    """How far the hips drop at `crouch`: from HIP_Y to 2 * 6 m * cos(angle)."""
    angle = math.radians(MAX_KNEE_DEGREES * crouch)
    return HIP_Y - (SHIN_LEN + THIGH_LEN) * math.cos(angle)


def hip_drop_keys() -> list[str]:
    lines = [f"ANIM_trans_begin {CROUCH}"]
    lines += [f"ANIM_trans_key {f(c)} 0 {f(-hip_drop(c))} 0" for c in HIP_DROP_KEYS]
    lines.append("ANIM_trans_end")
    return lines


def obj_text(mesh: Mesh) -> str:
    lines = [
        "I",
        "800",
        "OBJ",
        "",
        "# The giant: an animated, textured test object for xplm-oxide's instance API.",
        "# Generated by scripts/make_giant.py; edit that script, not this file.",
        "",
        "TEXTURE giant.png",
        "TEXTURE_LIT giant_LIT.png",
        "",
        f"POINT_COUNTS {len(mesh.vertices)} 0 0 {len(mesh.indices)}",
        "",
    ]
    for x, y, z, nx, ny, nz, s, t in mesh.vertices:
        lines.append(f"VT {f(x)} {f(y)} {f(z)} {f(nx)} {f(ny)} {f(nz)} {f(s)} {f(t)}")
    lines.append("")
    full = len(mesh.indices) // 10 * 10
    for i in range(0, full, 10):
        lines.append("IDX10 " + " ".join(str(n) for n in mesh.indices[i : i + 10]))
    for n in mesh.indices[full:]:
        lines.append(f"IDX {n}")
    lines.append("")
    body = commands(mesh)
    if body.count("ANIM_begin") != body.count("ANIM_end"):
        raise SystemExit("ANIM_begin / ANIM_end don't balance")
    lines += body
    return "\n".join(lines) + "\n"


def main() -> None:
    mesh = build_mesh()
    obj = obj_text(mesh)
    albedo, lit = make_texture(lit=False), make_texture(lit=True)
    triangles = len(mesh.indices) // 3
    for out_dir in OUT_DIRS:
        out_dir.mkdir(parents=True, exist_ok=True)
        (out_dir / "giant.obj").write_text(obj)
        (out_dir / "giant.png").write_bytes(albedo)
        (out_dir / "giant_LIT.png").write_bytes(lit)
        print(f"wrote {out_dir.relative_to(REPO_ROOT)}/: giant.obj ({len(mesh.vertices)} vertices, {triangles} triangles), giant.png, giant_LIT.png")


if __name__ == "__main__":
    if sys.version_info < (3, 10):
        raise SystemExit("needs Python 3.10 or later")
    main()
