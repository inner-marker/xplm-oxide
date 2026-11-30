# Dear ImGui drawing plan (library wrappers)

X-Plane 4.4.0 can draw Dear ImGui frames natively: `XPLMCreateTexture`, `XPLMDestroyTexture` and `XPLMDrawCalls` take textured, indexed triangle meshes in exactly the layout of ImGui's `ImDrawData`. This plan wraps them safely in `src/wrappers/xplmwrap_panel_graphics.rs`.

**Scope:** library wrappers only, with **no ImGui dependency**. The ImGui backend (texture requests, `ImDrawData` conversion, input) and the ImGui UI are [test bench Phase 4](01-testbench.md#phase-4--dear-imgui-ui-), which added `xplm_oxide::imgui::ImguiWindow` behind the optional `imgui` feature (`dear-imgui-rs`, pinned `=0.21.0`, `build-from-source`). You chose that crate on 2026-10-21 and the library placement on 2026-10-23; see Phase 4.

Done in chunks. Each chunk passes clippy, tests and docs and ends with a report and a suggested commit; there's one in-sim run at the end.

| Chunk | Scope | Status |
| --- | --- | --- |
| 1 | `Texture` (create from RGBA8, destroy) | ✅ Done |
| 2 | `MeshVertex`, `Mesh`, `DrawCall`, `ClipRect`, validated `draw_calls` | ✅ Done |
| 3 | Test bench: draw-calls tests and a "Draw calls demo" window | ✅ Done |
| 4 | Docs and wrap-up, in-sim run | ✅ Done |
| 5 | `WindowContentType` in `WindowOptions` (Panel Graphics by default) | ✅ Done |

## SDK facts (vendored `XPLMPanelGraphics.h`, "IMGUI HELPERS")

- **Coordinates:** draw-call positions and scissors are window-local pixels with a **top-left** origin (like ImGui). The host "translates these against the current panel-graphics origin and flips Y".
- **Vertices:** 20 bytes each, laid out as `pos.x, pos.y, uv.x, uv.y` (`f32`) followed by an RGBA8 colour as a little-endian `u32` (R in the low byte). This is exactly `ImDrawVert`.
- **Indices:** `u16` (ImGui's default `ImDrawIdx`).
- **Alpha:** straight (not premultiplied), both for vertex colours and texture pixels.
- **Sampler:** bilinear, clamp-to-edge, no mipmaps.
- **`XPLMDrawCall_t`** has:
  - `tex_ref`: must come from `XPLMCreateTexture`; anything else is undefined behaviour;
  - `scissors[4]`: {left, top, right, bottom}, top-left origin; an empty rect draws nothing;
  - `idx_offset`;
  - `element_count`: a multiple of 3; 0 is a no-op;
  - `vtx_offset`: added to each index, like `glDrawElementsBaseVertex`.
- **`XPLMDrawCalls`** saves and restores the scissor state. It is an error while a rotation is in effect, and it only works inside a Panel Graphics window's draw callback.
- **`XPLMCreateTexture(rgba, width, height)`:** rows run top to bottom; any size is accepted, including non-power-of-two. Creating and destroying textures every frame is safe.

**Open question for the in-sim run.** Phase 3 found that panel coordinates in a window are global desktop boxels unless a `TransformScope::window_local` is active. Is the "current panel-graphics origin" that `XPLMDrawCalls` translates against the desktop corner, or the transform's origin? Chunk 3's demo window answers this, and chunk 4 documents the answer on `draw_calls`.

**Answered (first demo run):** neither, as documented. Positions are used **Y-up, relative to the current transform**: with no transform they land at the desktop's bottom-left, and inside `window_local` they're measured up from the window's bottom. The header's "flips Y for you" doesn't happen, and textures come out upside down. **Second demo run:** clip rectangles use the same coordinates as positions, in either order. Use `TransformScope::window_top_left`. Write-up for Laminar: [laminar-report-xplmdrawcalls.md](../../laminar-report-xplmdrawcalls.md).

---

## Chunk 1: `Texture`

In `xplmwrap_panel_graphics.rs`:
- `Texture::from_rgba(pixels: &[u8], width: u32, height: u32) -> Result<Texture, TextureError>`:
  - checks that `width` and `height` are non-zero and fit `c_int`, and that `pixels.len() == width * height * 4` (checked arithmetic);
  - a null handle from X-Plane → `TextureError::CreateFailed`.
- `Drop` → `XPLMDestroyTexture`. `Texture` is `!Send` (main thread only).
- Accessors: `width()`, `height()`, and `as_raw()` for debugging.
- `TextureError`: `ZeroSize`, `TooLarge`, `WrongLength { expected, got }`, `CreateFailed`.
- Unit tests: the size validation is a pure helper, tested for zero, overflow and wrong length.
- `PROGRESS.md`: `XPLMCreateTexture`, `XPLMDestroyTexture`.

## Chunk 2: meshes and `draw_calls`

In `xplmwrap_panel_graphics.rs`:
- **`MeshVertex`**: `#[repr(C)]` with `pos: [f32; 2]`, `uv: [f32; 2]`, `color: [u8; 4]` (RGBA). It has a compile-time check that it is 20 bytes, so it matches both the SDK layout and `ImDrawVert`. Slices go to X-Plane without copying.
- **`Mesh<'a>`**: `vertices: &'a [MeshVertex]`, `indices: &'a [u16]`.
- **`ClipRect`**: `left`, `top`, `right`, `bottom` (`f32`), window-local with a top-left origin.
- **`DrawCall<'a>`**:
  - `texture: &'a Texture`, so the borrow checker guarantees a valid texture for the whole call (the SDK says any other pointer is undefined behaviour);
  - `clip: ClipRect`;
  - `index_offset`, `index_count` and `vertex_offset` (`usize`).
- **`draw_calls(&Mesh, &[DrawCall]) -> Result<(), DrawCallsError>`** checks everything before calling X-Plane:
  - the vertex and index counts fit `c_int`;
  - for each call: `index_count` is a multiple of 3, `index_offset + index_count` is within the indices, and `vertex_offset` fits `c_int`;
  - every index used, plus `vertex_offset`, is within the vertices. This is an O(indices) scan per frame; ImGui frames have a few thousand indices, which is cheap;
  - no rotation is in effect (it reuses the `ScissorScope` rotation counter).

  Then it builds the `XPLMDrawCall_t` array and calls `XPLMDrawCalls`. An empty call list is a no-op.
- **`DrawCallsError`**, saying which call failed and why: `TooManyVertices`, `TooManyIndices`, `IndexCountNotTriangles { call, count }`, `IndexRangeOutOfBounds { call }`, `VertexIndexOutOfBounds { call, index }`, `OffsetTooLarge { call }`, `RotationInEffect`.
- The validation is a pure function, unit-tested with valid meshes and with each error case.
- `PROGRESS.md`: `XPLMDrawCall_t`, `XPLMMesh_t`, `XPLMDrawCalls`.

## Chunk 3: test bench

- **`tests/panel_graphics.rs`:**
  - `texture_create_destroy` (2×2 RGBA);
  - `texture_rejects_bad_sizes` (zero size, wrong length);
  - `window_draws_calls async(3)`: a window whose first draw makes a 1×1 white texture and a 2×2 checkerboard, draws two quads with `draw_calls`, and checks that invalid input (an index out of range, an index count that isn't a multiple of 3) is refused.
- **"Draw calls demo" window**, a new menu item **Show/hide draw calls demo** in `examples/ex0_testbench/draw_calls_demo.rs`, kept in a `thread_local` like the results window. It persists, so you can look at it, and it answers the open question:
  - a **red** square drawn with `draw_calls` and **no** transform, at (10, 10)–(60, 60) top-left coordinates;
  - a **blue** square drawn with `draw_calls` **inside** `TransformScope::window_local`, at (80, 10)–(130, 60);
  - a **textured** checkerboard quad and a quad half-cut by its `ClipRect`, drawn whichever way turns out to be right;
  - a label (with `Font`) naming each square, so a screenshot is easy to read.

## Chunk 4: docs and wrap-up ✅

- **Done:**
  - `TransformScope::window_top_left(window)`: a transform with its origin at the window's top-left and Y flipped.
  - Corrected docs on `draw_calls`, `MeshVertex` and `ClipRect`.
  - The demo and `window_draws_calls` use the new transform.
  - The Laminar note is complete.
- **Mapping `ImDrawData` onto these types** (for test bench Phase 4):
  - Draw inside `let _top_left = TransformScope::window_top_left(window);`, then:
  - **One `Mesh` per draw list:** `vertices` = the list's `vtx_buffer` and `indices` = its `idx_buffer`. `ImDrawVert` and `MeshVertex` have the same 20-byte layout, so a slice can be reinterpreted after a size check, or copied.
  - **One `DrawCall` per `DrawCmd::Elements`:**
    - `index_offset` = `idx_offset`, `index_count` = `count`, `vertex_offset` = `vtx_offset`;
    - `texture` = the `&Texture` registered for the command's texture ID.
  - **Clip:** `clip_rect` minus `display_pos`, as a `ClipRect { left, top, right, bottom }` passed through unchanged. Top-left coordinates are fine inside `window_top_left`.
  - **Text** (if any is drawn with `Font` rather than ImGui) goes in a separate `window_local` scope; inside `window_top_left` it would be upside down.

---

## Chunk 5: `WindowContentType` in `WindowOptions` ✅

Added from `docs/TODO.md`: make a window's content type an option, so OpenGL or browser (CEF) windows can be supported later, with Panel Graphics as the default.

- **`xplmwrap_display.rs`:** a `WindowContentType` enum, made with the module's `raw_enum!` macro.
  - It's marked `#[non_exhaustive]`, so adding variants later doesn't break users' `match`es.
  - For now it has a single variant, `PanelGraphics` (`xplm_WindowContentTypePanelGraphics`).
  - `OpenGL` is not planned (`PROGRESS.md`), and `Browser` needs its own wrappers (`XPLMWindowSetURL` etc.). Adding a variant now would let a plugin create a window it can't drive.
- **`WindowOptions`** gains `pub content_type: WindowContentType`. `WindowOptions::new` sets `PanelGraphics`, and `Window::create` passes `options.content_type.as_raw()` instead of the hard-coded constant.
  - **API impact:** code that builds `WindowOptions` with a struct literal, without `..WindowOptions::new(..)`, must add the field. Everything in this repo already uses `..WindowOptions::new(..)`.
- **Docs:** the `Window`, `WindowOptions` and module docs mention the option, and `docs/sub-plans/archive/01-testbench.md` Phase 3's "the content type isn't an option" note is updated.
- **Unit tests:** `WindowOptions::new` defaults to `PanelGraphics`; the enum round-trips through `as_raw` / `from_raw`.
- **Test bench:** no new test needed. Every window test already creates windows through `WindowOptions::new`, so they cover the default path in the sim.
- **`PROGRESS.md`:** tick `XPLMWindowContentType` and `xplm_WindowContentTypePanelGraphics`, and update the `XPLMCreateWindow_t.contentType` note. `OpenGL` stays ❌; `Browser` stays open.
- **`docs/TODO.md`:** tick the ContentType sub-item, then the Dear ImGui drawing item.

## In-sim checklist (built up per chunk; run at the end)

`python3 scripts/install_plugin.py ex0_testbench`, load a flight, then:
1. **Run all tests**: all pass, and `Log.txt` has no Panel Graphics errors except the expected missing-font line.
2. **Show/hide draw calls demo**: screenshot the window. Say where the red and blue squares are (inside the window near its top-left corner, elsewhere, or missing), and whether the checkerboard and the clipped quad look right.
