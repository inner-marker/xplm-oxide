//! The "draw calls demo" window: a visual check of `draw_calls` (the SDK's IMGUI helpers).
//!
//! **Plugins → XPLM Oxide Test Bench → Show/hide draw calls demo** toggles it.
//!
//! The SDK 4.4.0-b1 header said draw-call positions were window-local with a top-left origin. The
//! first in-sim run showed otherwise (and the 4.4.0-r2 header now agrees): like all panel
//! graphics, they're relative to the current transform with **Y growing upward**. Dear `ImGui` gives top-left positions, so they must be flipped. This
//! window compares two ways of flipping, and checks which way round a draw call's clip rectangle
//! goes:
//!
//! - **Row 1, green:** top-left positions as given, inside `TransformScope::window_top_left`
//!   (origin at the window's top-left, then `scale(1, -1)`).
//! - **Row 2, yellow:** inside `window_local`, with each position's y flipped in Rust
//!   (`height - y`).
//!
//! Each row has, left to right:
//! - a solid square;
//! - a 2×2 checkerboard, whose texture's top row is white, black;
//! - two checkerboards clipped to their **top half**:
//!   - **A** gives the clip rectangle's top and bottom in the row's own coordinates;
//!   - **B** swaps them.
//!
//! A correct row has its squares under its label, the checkerboard's top row white, black, and the
//! top half visible in whichever of A and B handles the clip correctly.
//!
//! **Result (2026-10-23, X-Plane 12.4.4):** both rows are correct and stay put when the window is
//! resized, and A and B both show the top half. So clip rectangles use the same coordinates as the
//! positions, and X-Plane accepts their top and bottom in either order. `window_top_left` (row 1)
//! is the documented way to call `draw_calls`, since it needs no copying.
//!
//! Like the results window, the window lives in a `thread_local` so the menu handler never
//! borrows the plugin.

use std::cell::{Cell, RefCell};

use xplm_oxide::prelude::*;

use crate::results_window::{load_font, px};

const WIDTH: i32 = 420;
const HEIGHT: i32 = 280;
/// Side of each square, in pixels.
const SIZE: f32 = 50.0;
/// Top of each row's squares, in top-left coordinates.
const ROW_TOPS: [f32; 2] = [50.0, 170.0];
/// Left edges of the solid, checkerboard, clip A and clip B squares.
const COLUMNS: [f32; 4] = [20.0, 90.0, 160.0, 230.0];

const BACKGROUND: Color = Color::from_rgba8(20, 24, 28, 235);

thread_local! {
    static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) };
}

/// Create the window, hidden. Called from `plugin_start`.
pub fn create() {
    match build() {
        Ok(window) => WINDOW.set(Some(window)),
        Err(err) => log!("[testbench] could not create the draw calls demo: {err}\n"),
    }
}

/// Destroy the window. Called from `plugin_stop`.
pub fn destroy() {
    drop(WINDOW.take());
}

/// Show the window if it is hidden, hide it if it is shown. Called from the menu handler.
pub fn toggle() {
    WINDOW.with_borrow(|window| match window {
        Some(window) => {
            let show = !window.is_visible();
            window.set_visible(show);
            if show {
                window.bring_to_front();
            }
        }
        None => log!("[testbench] the draw calls demo was not created; see the earlier log line\n"),
    });
}

/// The textures the demo draws with, made once.
struct Textures {
    /// 1×1 white: with a vertex colour, draws a solid colour.
    white: Texture,
    /// 2×2 black-and-white checkerboard.
    checker: Texture,
}

fn make_textures() -> Result<Textures, TextureError> {
    const W: u8 = 255;
    let checker_pixels = [W, W, W, W, 0, 0, 0, W, 0, 0, 0, W, W, W, W, W];
    Ok(Textures {
        white: Texture::from_rgba(&[W, W, W, W], 1, 1)?,
        checker: Texture::from_rgba(&checker_pixels, 2, 2)?,
    })
}

fn build() -> Result<Window, String> {
    let textures = make_textures().map_err(|err| err.to_string())?;
    let font = load_font();
    // Log the first drawing error only, rather than every frame.
    let logged = Cell::new(false);
    let callbacks = WindowCallbacks::new(move |window| {
        if let Err(err) = draw(window, &textures, font.as_ref())
            && !logged.replace(true)
        {
            log!("[testbench] draw calls demo: {err}\n");
        }
    });

    let screen = get_screen_bounds_global();
    let left = screen.left.saturating_add(120);
    let top = screen.top.saturating_sub(160);
    let geometry = Rect::new(
        left,
        top,
        left.saturating_add(WIDTH),
        top.saturating_sub(HEIGHT),
    );
    let options = WindowOptions {
        visible: false,
        ..WindowOptions::new("Draw calls demo", geometry)
    };
    Window::create(&options, callbacks).map_err(|err| err.to_string())
}

/// A quad's four vertices from its top-left corner, full texture, one colour. `flip_height` flips
/// each y to `height - y` (row 2).
fn quad(left: f32, top: f32, color: [u8; 4], flip_height: Option<f32>) -> [MeshVertex; 4] {
    let y = |value: f32| flip_height.map_or(value, |height| height - value);
    let (right, bottom) = (left + SIZE, top + SIZE);
    [
        MeshVertex {
            pos: [left, y(top)],
            uv: [0.0, 0.0],
            color,
        },
        MeshVertex {
            pos: [right, y(top)],
            uv: [1.0, 0.0],
            color,
        },
        MeshVertex {
            pos: [right, y(bottom)],
            uv: [1.0, 1.0],
            color,
        },
        MeshVertex {
            pos: [left, y(bottom)],
            uv: [0.0, 1.0],
            color,
        },
    ]
}

/// One row: a solid square in `color`, a checkerboard, and two checkerboards clipped to their top
/// half (A: the clip's top and bottom in the row's coordinates; B: swapped). All four share one
/// 6-index quad, offset with `vertex_offset`.
fn draw_row(
    textures: &Textures,
    top: f32,
    color: [u8; 4],
    flip_height: Option<f32>,
) -> Result<(), DrawCallsError> {
    const WHITE: [u8; 4] = [255, 255, 255, 255];
    let [solid, checker, clip_a, clip_b] = COLUMNS;
    let vertices: Vec<MeshVertex> = [
        quad(solid, top, color, flip_height),
        quad(checker, top, WHITE, flip_height),
        quad(clip_a, top, WHITE, flip_height),
        quad(clip_b, top, WHITE, flip_height),
    ]
    .into_iter()
    .flatten()
    .collect();
    let indices = [0, 1, 2, 0, 2, 3];
    let mesh = Mesh {
        vertices: &vertices,
        indices: &indices,
    };

    // The top half of the square, in the row's own y coordinates.
    let y = |value: f32| flip_height.map_or(value, |height| height - value);
    let (half_top, half_bottom) = (y(top), y(top + SIZE / 2.0));
    let clip = |left: f32, top: f32, bottom: f32| ClipRect {
        left,
        top,
        right: left + SIZE,
        bottom,
    };
    // Large enough to contain everything whichever way the clip's y runs.
    let everything = ClipRect {
        left: -10_000.0,
        top: -10_000.0,
        right: 10_000.0,
        bottom: 10_000.0,
    };
    let call = |texture, clip, vertex_offset| DrawCall {
        texture,
        clip,
        index_offset: 0,
        index_count: 6,
        vertex_offset,
    };
    draw_calls(
        &mesh,
        &[
            call(&textures.white, everything, 0),
            call(&textures.checker, everything, 4),
            call(&textures.checker, clip(clip_a, half_top, half_bottom), 8),
            call(&textures.checker, clip(clip_b, half_bottom, half_top), 12),
        ],
    )
}

fn draw(window: WindowRef, textures: &Textures, font: Option<&Font>) -> Result<(), String> {
    let geometry = window.geometry();
    let (Some(width), Some(height)) = (geometry.width(), geometry.height()) else {
        return Ok(());
    };
    let (width_f, height_f) = (px(width), px(height));
    let [first, second] = ROW_TOPS;

    {
        // Background and labels are ordinary panel graphics: window-local, bottom-left origin.
        let _local = TransformScope::window_local(window);
        let _ = polygon(
            BACKGROUND,
            &[
                Vertex::new(0.0, 0.0),
                Vertex::new(width_f, 0.0),
                Vertex::new(width_f, height_f),
                Vertex::new(0.0, height_f),
            ],
        );
        if let Some(font) = font {
            // A label's baseline sits 8 px above its row; panel y = height - top-left y.
            let label = |top: f32, text: &str| {
                let _ = font.draw_string(
                    Color::WHITE,
                    14.0,
                    20.0,
                    height_f - (top - 8.0),
                    text,
                    Justification::Left,
                );
            };
            label(first, "Row 1 (green): window_top_left         A       B");
            label(second, "Row 2 (yellow): y flipped in Rust      A       B");
        }
    }

    {
        let _top_left = TransformScope::window_top_left(window);
        draw_row(textures, first, [60, 200, 90, 255], None)
            .map_err(|err| format!("row 1: {err}"))?;
    }

    let _local = TransformScope::window_local(window);
    draw_row(textures, second, [230, 200, 50, 255], Some(height_f))
        .map_err(|err| format!("row 2: {err}"))
}
