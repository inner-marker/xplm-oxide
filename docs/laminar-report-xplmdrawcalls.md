# Report for Laminar: `XPLMDrawCalls` coordinates don't match the SDK header

A note to report to Laminar Research (X-Plane SDK) about the 4.4.0 IMGUI helpers. Sections 1–7 and 9 are written to be pasted into a bug report more or less as they are. Section 8 is a related, secondary point, and section 10 is for this project only. Nothing has been sent yet.

Status: **no longer needed.** SDK 4.4.0-r2 (11/6/2026) rewrote the header's IMGUI section to match what this report found: positions and scissors are in panel coordinates under the current transform, nothing is flipped, and the draw call's scissor is intersected with the one in force. Kept for history; never sent. (Was: not yet reported; all findings in, including the scissor behaviour, section 7.)

---

## 1. Summary

- `XPLMDrawCalls` treats `XPLMMesh_t` vertex positions as ordinary panel coordinates: **Y grows upward**, relative to the current panel-graphics transform. The header says they are window-local with a **top-left** origin.
- The header says "the host … flips Y for you". **No flip happens**: geometry and textures come out upside down relative to what Dear ImGui expects.
- With no transform, positions are relative to the **bottom-left corner of the global desktop**, not of the window.

## 2. Environment

- X-Plane **12.4.4-b4** (build 124414, Apple Silicon, Metal)
- SDK headers: XPLM **4.4.0** (`XPLM440` defined)
- macOS 26.6.2 (25G83), Apple M4 Pro, 24 GB
- Window: `XPLMCreateWindowEx` with:
  - `contentType = xplm_WindowContentTypePanelGraphics`
  - `decorateAsFloatingWindow = xplm_WindowDecorationRoundRectangle`
  - `layer = xplm_WindowLayerFloatingWindows`
  - 420 × 260 boxels, near the top-left of the screen

## 3. What the header says

From `XPLMPanelGraphics.h`, section "IMGUI HELPERS":

> Coordinate system: positions are in window-LOCAL pixels with TOP-LEFT origin (matches Dear ImGui). Scissors are in the same coordinate space. The host translates these against the current panel-graphics origin and flips Y for you.

And on `XPLMDrawCall_t::scissors`:

> Clip rect: {left, top, right, bottom} in window-local top-left coords.

## 4. The calls made

All inside the window's draw callback (`XPLMDrawWindow_f`).

**Textures** (RGBA8, rows top to bottom):
- `XPLMCreateTexture(white, 1, 1)`, where `white = {255, 255, 255, 255}`;
- `XPLMCreateTexture(checker, 2, 2)`, where `checker` is a 2×2 checkerboard:
  - row 0: white, black;
  - row 1: black, white.

**Mesh:** one quad of four 20-byte vertices `{x, y, u, v, rgba}` (`rgba` little-endian, R in the low byte). A solid square uses the white texture with a vertex colour; the checkerboard square uses white vertices.

| Vertex | x | y | u | v |
| --- | --- | --- | --- | --- |
| 0 | 20 | `top` | 0 | 0 |
| 1 | 70 | `top` | 1 | 0 |
| 2 | 70 | `top + 50` | 1 | 1 |
| 3 | 20 | `top + 50` | 0 | 1 |

Indices: `{0, 1, 2, 0, 2, 3}`.

```c
XPLMMesh_t     mesh = { 4, (const float *)verts, 6, indices };
XPLMDrawCall_t call = { texture, { 0, 0, width, height }, 0, 6, 0 };
//                      tex_ref  scissors (l, t, r, b)   idx_offset, element_count, vtx_offset
XPLMDrawCalls(&mesh, 1, &call);
```

`width` and `height` are the window's size, from `XPLMGetWindowGeometry`.

**Two cases:**
- **Case A:** `XPLMDrawCalls` directly in the draw callback, with no transform. `top = 40`; red square.
- **Case B:** the same call wrapped so the panel origin is the window's bottom-left corner. `top = 160`; blue square.

  ```c
  int l, t, r, b;
  XPLMGetWindowGeometry(window, &l, &t, &r, &b);
  XPLMTransformPush();
  XPLMTransformTranslate((float)l, (float)b);
  XPLMDrawCalls(&mesh, 1, &call);
  XPLMTransformPop();
  ```

## 5. Expected vs observed

| Case | Expected (per header) | Observed |
| --- | --- | --- |
| A, no transform, `top = 40` | inside the window, 40 px below its top edge | **near the bottom-left corner of the desktop**, outside the window. y is counted upward from the desktop's bottom edge. |
| B, origin at the window's bottom-left, `top = 160` | inside the window, 160 px below its top edge | inside the window, but **160 px above its bottom edge**. Resizing the window keeps it a constant distance from the bottom edge; it reaches the expected place only when the window is about 320 px tall. |

Also, **the checkerboard is vertically flipped** in both cases: texture row 0 (white, black) is drawn at the **bottom** of the quad. That is what you'd expect if the positions are used as Y-up and never flipped, since each vertex's `v` stays with its position.

Ordinary panel-graphics calls in the same callback behave consistently with this. `XPLMFontDrawString` and `XPLMPolygon` inside the same `XPLMTransformPush` / `XPLMTransformTranslate(l, b)` land where expected for Y-up, window-local coordinates.

*(Attach the two screenshots from the in-sim runs: the original demo with both cases, and the window resized taller.)*

## 6. Minimal reproduction (C)

A complete plugin showing both cases. It draws a label at the place the header says each square should appear. Written against the 4.4.0 headers; **not compiled here** (this project is Rust), but it follows the vendored header declarations.

Build it as a normal plugin with `XPLM200`, `XPLM210`, `XPLM300`, `XPLM301`, `XPLM400`, `XPLM410` and `XPLM440` defined, plus `APL=1` (or `IBM=1` / `LIN=1`), linked against the XPLM library.

```c
#include <stdint.h>
#include <string.h>
#include "XPLMDisplay.h"
#include "XPLMPanelGraphics.h"
#include "XPLMPlugin.h"
#include "XPLMUtilities.h"

/* 20-byte vertex: x, y, u, v, RGBA8 (R in the low byte). Matches XPLMMesh_t / ImDrawVert. */
typedef struct { float x, y, u, v; uint32_t rgba; } Vert;

#define RGBA(r, g, b, a) ((uint32_t)(r) | ((uint32_t)(g) << 8) | ((uint32_t)(b) << 16) | ((uint32_t)(a) << 24))

static XPLMWindowID   g_window;
static void *         g_white;
static void *         g_checker;
static XPLMFontHandle g_font;

/* One textured quad from (left, top) to (left + 50, top + 50), in the header's top-left coords. */
static void draw_quad(void * tex, float left, float top, uint32_t rgba, float w, float h)
{
    Vert verts[4] = {
        { left,         top,         0.0f, 0.0f, rgba },
        { left + 50.0f, top,         1.0f, 0.0f, rgba },
        { left + 50.0f, top + 50.0f, 1.0f, 1.0f, rgba },
        { left,         top + 50.0f, 0.0f, 1.0f, rgba },
    };
    uint16_t indices[6] = { 0, 1, 2, 0, 2, 3 };
    XPLMMesh_t     mesh = { 4, (const float *)verts, 6, indices };
    XPLMDrawCall_t call = { tex, { 0.0f, 0.0f, w, h }, 0, 6, 0 };
    XPLMDrawCalls(&mesh, 1, &call);
}

/* A solid square in `rgba` and a checkerboard next to it, `top` px below the window's top. */
static void draw_row(float top, uint32_t rgba, float w, float h)
{
    draw_quad(g_white,   20.0f, top, rgba,                     w, h);
    draw_quad(g_checker, 90.0f, top, RGBA(255, 255, 255, 255), w, h);
}

static void draw(XPLMWindowID window, void * refcon)
{
    (void)refcon;
    int l, t, r, b;
    XPLMGetWindowGeometry(window, &l, &t, &r, &b);
    float w = (float)(r - l);
    float h = (float)(t - b);

    /* Case A: no transform. Header: window-local, top-left, so 40 px below the window's top. */
    draw_row(40.0f, RGBA(230, 60, 50, 255), w, h);

    /* Move the panel origin to the window's bottom-left corner. */
    XPLMTransformPush();
    XPLMTransformTranslate((float)l, (float)b);

    /* Case B: 160 px below the window's top, per the header. */
    draw_row(160.0f, RGBA(60, 110, 230, 255), w, h);

    /* Labels (ordinary panel graphics: window-local, Y up) where the header says each row goes. */
    uint32_t white = XPLMMakeColor(1.0f, 1.0f, 1.0f, 1.0f);
    XPLMFontDrawString(g_font, white, 14.0f, 20.0f, h - 32.0f,  "Case A (red) should be just below this line",  xplm_JustLeft);
    XPLMFontDrawString(g_font, white, 14.0f, 20.0f, h - 152.0f, "Case B (blue) should be just below this line", xplm_JustLeft);

    XPLMTransformPop();
}

PLUGIN_API int XPluginStart(char * outName, char * outSig, char * outDesc)
{
    strcpy(outName, "XPLMDrawCalls coordinate repro");
    strcpy(outSig, "example.xplmdrawcalls.repro");
    strcpy(outDesc, "Shows where XPLMDrawCalls puts window-local, top-left positions.");
    XPLMEnableFeature("XPLM_USE_NATIVE_PATHS", 1);

    static const unsigned char white[4]    = { 255, 255, 255, 255 };
    static const unsigned char checker[16] = { 255, 255, 255, 255,   0,   0,   0, 255,   /* row 0: white, black */
                                                 0,   0,   0, 255, 255, 255, 255, 255 }; /* row 1: black, white */
    g_white   = XPLMCreateTexture(white, 1, 1);
    g_checker = XPLMCreateTexture(checker, 2, 2);

    char path[512 + 64];
    XPLMGetSystemPath(path);
    strcat(path, "Resources/fonts/DejaVuSans.ttf");
    g_font = XPLMCreateFont(xplm_CharSetASCII);
    XPLMFontAddFace(g_font, path);

    int sl, st, sr, sb;
    XPLMGetScreenBoundsGlobal(&sl, &st, &sr, &sb);

    XPLMCreateWindow_t params;
    memset(&params, 0, sizeof params);
    params.structSize               = sizeof params;
    params.left                     = sl + 120;
    params.top                      = st - 160;
    params.right                    = params.left + 420;
    params.bottom                   = params.top - 260;
    params.visible                  = 1;
    params.drawWindowFunc           = draw;
    params.decorateAsFloatingWindow = xplm_WindowDecorationRoundRectangle;
    params.layer                    = xplm_WindowLayerFloatingWindows;
    params.contentType              = xplm_WindowContentTypePanelGraphics;
    g_window = XPLMCreateWindowEx(&params);
    return g_window != NULL;
}

PLUGIN_API void XPluginStop(void)
{
    XPLMDestroyWindow(g_window);
    XPLMDestroyTexture(g_white);
    XPLMDestroyTexture(g_checker);
    XPLMDestroyFont(g_font);
}

PLUGIN_API int  XPluginEnable(void)  { return 1; }
PLUGIN_API void XPluginDisable(void) { }
PLUGIN_API void XPluginReceiveMessage(XPLMPluginID from, int msg, void * param) { (void)from; (void)msg; (void)param; }
```

What you'll see with this plugin on the build above:
- the red square and its checkerboard are at the desktop's bottom-left;
- the blue square and its checkerboard are about 40 px below the window's top (i.e. 160 px above its 260 px-high bottom), not under their label;
- both checkerboards have their black-and-white rows swapped.

## 7. Scissors use the same coordinates as the positions

The second demo run answered both scissor questions. It ran with the window at its default size and again resized taller, on X-Plane 12.4.4-b4.

**Setup.** Each of two rows draws a solid square, a checkerboard, and two checkerboards clipped to their **top half** (`top` to `top + 25` of a 50 px square). For clipped square A the scissor's top and bottom are given in the row's own coordinates; for B they're swapped. The two rows flip positions in two ways:
- **Row 1:** positions in top-left coordinates, inside `XPLMTransformPush()`, `XPLMTransformTranslate(left, top)` (the window's top-left, from `XPLMGetWindowGeometry`), then `XPLMTransformScale(1, -1)`.
- **Row 2:** positions flipped by the plugin (`y' = height - y`) inside `XPLMTransformTranslate(left, bottom)`, with the scissor flipped the same way.

**Result.**
- Both rows land in the right place, with the checkerboard the right way up, and they stay put when the window is resized.
- In both rows, **A and B both show exactly the top half**.

**Conclusions.**
1. `XPLMDrawCall_t::scissors` is in the **same coordinate space as the vertex positions**: the current panel coordinates, through the current transform (including a negative scale). It is not window-local top-left as documented.
2. The scissor's `top` and `bottom` are accepted **in either order**.

## 8. Related documentation gap (secondary)

In a **window's** draw callback, every panel-graphics primitive (`XPLMPolygon`, `XPLMLinesWithWidth`, `XPLMFontDrawString`, `XPLMScissorSet`) uses **global desktop boxels**, the same space as `XPLMGetWindowGeometry`. (0, 0) is the desktop's bottom-left, not the window's.

Plugins have to `XPLMTransformTranslate(left, bottom)` themselves to draw window-local. The header's introduction describes panel coordinates only in terms of avionics callbacks, so this is worth a sentence in the docs. (Found while building the test bench's results window, whose content first appeared at the desktop's bottom-left, apart from its frame.)

## 9. Questions for Laminar

1. Is the header's description ("window-local … top-left … flips Y for you") the intended behaviour, making the current behaviour a bug?
2. If the current behaviour is intended, what should plugins rely on for positions and for scissors: the origin (window or current transform) and the Y direction?
3. Is a fix planned? Plugins that work around the current behaviour (by flipping Y themselves) would draw upside down once it's fixed. A way to detect the behaviour, or a note in the release notes, would help.

---

## 10. In xplm-oxide (not for the report)

- **The workaround:** `TransformScope::window_top_left(window)`, in `src/wrappers/xplmwrap_panel_graphics.rs`. It pushes a transform translated to the window's top-left corner and scaled by (1, −1). Inside it, Dear `ImGui`'s top-left positions **and** clip rectangles go to `draw_calls` unchanged, without copying. Row 1 of the demo proves it; flipping y in Rust (row 2) also works, but needs a copy.
- **Docs:** `draw_calls`, `MeshVertex` and `ClipRect` now describe the observed behaviour and point here.
- **If Laminar fixes the behaviour,** `window_top_left` must not be used around `draw_calls` on fixed versions: the data would be flipped twice. Check `get_versions()` and re-run the demo (**Plugins → XPLM Oxide Test Bench → Show/hide draw calls demo**).
