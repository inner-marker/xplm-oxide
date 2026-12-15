//! Wrappers for the `XPLMPanelGraphics` C header (new in SDK 4.4.0): native 2-D drawing for
//! windows and avionics screens.
//!
//! So far: [`Color`], filled polygons and quad strips, lines (plain, per-vertex colour and dashed), the transform and scissor (clipping) stacks,
//! TrueType text with [`Font`], and the SDK's IMGUI helpers: RGBA [`Texture`]s and textured
//! triangle meshes drawn with [`draw_calls`].
//!
//! Drawing functions only work inside a Panel Graphics draw callback, such as the draw callback of
//! a [`Window`](crate::wrappers::xplmwrap_display::Window). X-Plane buffers the drawing and
//! renders it after the callback returns. Coordinates are panel coordinates: X grows to the right
//! and Y grows upward.
//!
//! **In a window's draw callback, panel coordinates are global desktop boxels**, the same as the
//! window's geometry: (0, 0) is the bottom-left of the X-Plane desktop, not of the window (found in
//! the sim). Start the callback with [`TransformScope::window_local`] to draw relative to the
//! window's bottom-left corner instead, or [`TransformScope::window_top_left`] to draw with a
//! top-left origin and y growing downward (as Dear `ImGui` does).
//!
//! **In an avionics draw callback, panel coordinates are texels of the device's screen or bezel,**
//! from its bottom-left corner, so no transform is needed. Those callbacks are given with
//! [`BuiltInCallbacks`](crate::wrappers::xplmwrap_display::BuiltInCallbacks) (drawing over one of
//! X-Plane's devices) or [`DeviceCallbacks`](crate::wrappers::xplmwrap_display::DeviceCallbacks)
//! (a device the plugin creates); see the `ex22_avionics` example.
//!
//! # Example
//!
//! Panel Graphics calls go in a window's draw callback. The window is created in `plugin_start`
//! and kept in the plugin struct, as in the `xplmwrap_display` example. Load fonts and textures
//! once, also in `plugin_start` (loading a font face takes about 16 ms), and move them into the
//! draw closure:
//!
//! ```ignore
//! impl Plugin for MyPlugin {
//!     fn plugin_start(&mut self) {
//!         // 1. Load the font once, at start-up, and move it into the draw callback.
//!         let font = load_font();
//!         let callbacks = WindowCallbacks::new(move |window| draw_window(window, font.as_ref()));
//!         let options = WindowOptions::new("Hello", Rect::new(100, 400, 400, 200));
//!         match Window::create(&options, callbacks) {
//!             Ok(window) => self.window = Some(window),
//!             Err(err) => log!("could not create the window: {err}\n"),
//!         }
//!     }
//!     // plugin_stop, plugin_enable, ... as in the `xplmwrap_display` example
//! }
//!
//! /// `DejaVuSans.ttf`, which ships with X-Plane, or `None` if it can't be loaded.
//! fn load_font() -> Option<Font> {
//!     let mut font = Font::new(CharSet::Ascii).ok()?;
//!     let path = std::path::Path::new(&FilePathUtilities::new().get_system_path())
//!         .join("Resources/fonts/DejaVuSans.ttf");
//!     font.add_face(&path).ok()?;
//!     Some(font)
//! }
//!
//! /// 2. The draw callback: called every frame while the window is visible.
//! fn draw_window(window: WindowRef, font: Option<&Font>) {
//!     // Draw relative to the window's bottom-left corner (Y up).
//!     let _local = TransformScope::window_local(window);
//!     let triangle = [Vertex::new(10.0, 10.0), Vertex::new(110.0, 10.0), Vertex::new(60.0, 90.0)];
//!     if let Err(err) = polygon(Color::GREEN, &triangle) {
//!         log!("{err}\n");
//!     }
//!     if let Some(font) = font
//!         && let Err(err) =
//!             font.draw_string(Color::WHITE, 14.0, 10.0, 100.0, "Hello", Justification::Left)
//!     {
//!         log!("{err}\n");
//!     }
//!
//!     // The same triangle again, shifted right and clipped to a rectangle.
//!     let transform = TransformScope::push();
//!     transform.translate(120.0, 0.0);
//!     if let Ok(_clip) = ScissorScope::push(Rect::new(0, 60, 120, 0))
//!         && let Err(err) = polygon(Color::RED, &triangle)
//!     {
//!         log!("{err}\n");
//!     } // the scissor, then the transform, are popped here
//! }
//! ```
//!
//! For textured meshes (Dear `ImGui` draw data), call [`draw_calls`] inside
//! [`TransformScope::window_top_left`] in the same draw callback.

use core::ffi::{c_int, c_void};
use std::cell::Cell;
use std::ffi::CString;
use std::marker::PhantomData;
use std::path::Path;
use std::rc::Rc;

use bitflags::bitflags;
use xplm_oxide_sys::xplm_panel_graphics::{self as xplmpg, XPLMVertex_t};

use crate::utils::struct_size;
use crate::wrappers::xplmwrap_display::{Rect, WindowRef};
use crate::wrappers::xplmwrap_utilities::Command;

/// An error from a Panel Graphics call that was refused before reaching X-Plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelGraphicsError {
    /// Fewer vertices than the primitive needs.
    TooFewVertices {
        /// The minimum for this primitive.
        needed: usize,
        /// How many were given.
        got: usize,
    },
    /// Lines are drawn from pairs of vertices, so the count must be even.
    OddVertexCount(usize),
    /// More vertices than fit in a C `int`.
    TooManyVertices(usize),
    /// A scale factor of zero, which the SDK forbids.
    ZeroScale,
    /// A scissor rectangle or touch zone can't be set while a rotation is in effect.
    RotationInEffect,
    /// Every set bit in a stencil `bits` value must also be set in its `mask`.
    StencilBitsOutsideMask,
    /// A [`StencilRecorder`] is still alive; stencil testing can't change until it ends.
    StencilSetupInProgress,
    /// A [`RetainedRecorder`] is alive, so another can't start and touch zones can't be declared.
    RecordingInProgress,
    /// The retained drawing holds scissors or draw calls, which can't be replayed while rotated.
    AxisAlignedContent,
    /// X-Plane returned no handle where it should have returned one.
    CreateFailed,
    /// A scale that isn't a finite number above zero.
    BadScale,
}

impl core::fmt::Display for PanelGraphicsError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooFewVertices { needed, got } => {
                write!(f, "{got} vertices given, at least {needed} needed")
            }
            Self::OddVertexCount(count) => {
                write!(f, "lines need an even number of vertices, got {count}")
            }
            Self::TooManyVertices(count) => {
                write!(f, "{count} vertices is more than X-Plane accepts")
            }
            Self::ZeroScale => f.write_str("a scale factor can't be zero"),
            Self::RotationInEffect => f.write_str(
                "a scissor rectangle or touch zone can't be set while a rotation is in effect",
            ),
            Self::StencilBitsOutsideMask => {
                f.write_str("a stencil bit is set that the mask doesn't select")
            }
            Self::StencilSetupInProgress => f.write_str("a stencil mask is still being recorded"),
            Self::CreateFailed => f.write_str("X-Plane returned no handle"),
            Self::BadScale => f.write_str("the scale must be a finite number above zero"),
            Self::RecordingInProgress => f.write_str("a retained drawing is being recorded"),
            Self::AxisAlignedContent => f.write_str(
                "a retained drawing with scissors or draw calls can't be replayed while rotated",
            ),
        }
    }
}

impl std::error::Error for PanelGraphicsError {}

// ############################################################
// COLOR
// ############################################################

/// A colour, packed the way Panel Graphics expects: ABGR, with red in the low byte and alpha in
/// the high byte. Alpha is straight (not premultiplied).
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color(u32);

impl Color {
    /// Opaque white.
    pub const WHITE: Self = Self::from_rgba8(255, 255, 255, 255);
    /// Opaque black.
    pub const BLACK: Self = Self::from_rgba8(0, 0, 0, 255);
    /// Opaque red.
    pub const RED: Self = Self::from_rgba8(255, 0, 0, 255);
    /// Opaque green.
    pub const GREEN: Self = Self::from_rgba8(0, 255, 0, 255);
    /// Opaque blue.
    pub const BLUE: Self = Self::from_rgba8(0, 0, 255, 255);
    /// Fully transparent.
    pub const TRANSPARENT: Self = Self::from_rgba8(0, 0, 0, 0);

    /// A colour from 8-bit components.
    #[must_use]
    pub const fn from_rgba8(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self(u32::from_le_bytes([red, green, blue, alpha]))
    }

    /// A colour from components in `0.0..=1.0`, packed in Rust. Out-of-range values are clamped;
    /// NaN counts as `0.0`.
    #[must_use]
    pub fn rgba(red: f32, green: f32, blue: f32, alpha: f32) -> Self {
        Self::from_rgba8(
            unit_to_u8(red),
            unit_to_u8(green),
            unit_to_u8(blue),
            unit_to_u8(alpha),
        )
    }

    /// A colour from components in `0.0..=1.0`, packed by X-Plane (`XPLMMakeColor`).
    /// Out-of-range values are clamped.
    #[must_use]
    pub fn make(red: f32, green: f32, blue: f32, alpha: f32) -> Self {
        // SAFETY: plain float arguments; the SDK documents this call as thread-safe.
        Self(unsafe { xplmpg::XPLMMakeColor(red, green, blue, alpha) })
    }

    /// A colour from an already packed ABGR value.
    #[must_use]
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    /// The packed ABGR value.
    #[must_use]
    pub const fn as_raw(self) -> u32 {
        self.0
    }
}

/// A `0.0..=1.0` colour component as a rounded byte.
fn unit_to_u8(value: f32) -> u8 {
    let scaled = (value.clamp(0.0, 1.0) * 255.0).round();
    // `scaled` is a whole number in 0..=255 (or NaN, which `as` turns into 0), so nothing is lost;
    // std has no float-to-integer conversion without `as`.
    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let byte = scaled as u8;
    byte
}

// ############################################################
// PRIMITIVES
// ############################################################

/// A 2-D point in panel coordinates. Layout-compatible with `XPLMVertex_t`, so slices are passed
/// to X-Plane without copying.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vertex {
    /// Horizontal position, in pixels, growing to the right.
    pub x: f32,
    /// Vertical position, in pixels, growing upward.
    pub y: f32,
}

// `Vertex` slices are passed to X-Plane as `XPLMVertex_t` arrays.
const _: () = assert!(
    size_of::<Vertex>() == size_of::<XPLMVertex_t>()
        && align_of::<Vertex>() == align_of::<XPLMVertex_t>()
);

impl Vertex {
    /// A vertex at `(x, y)`.
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Check a vertex count for a primitive and convert it to a C `int`.
fn vertex_count(count: usize, minimum: usize, even: bool) -> Result<c_int, PanelGraphicsError> {
    if count < minimum {
        return Err(PanelGraphicsError::TooFewVertices {
            needed: minimum,
            got: count,
        });
    }
    if even && !count.is_multiple_of(2) {
        return Err(PanelGraphicsError::OddVertexCount(count));
    }
    c_int::try_from(count).map_err(|_| PanelGraphicsError::TooManyVertices(count))
}

/// Draw a filled convex polygon (`XPLMPolygon`). Only inside a Panel Graphics draw callback.
///
/// # Errors
///
/// - [`PanelGraphicsError::TooFewVertices`] for fewer than 3 vertices.
/// - [`PanelGraphicsError::TooManyVertices`] if the count doesn't fit a C `int`.
pub fn polygon(color: Color, vertices: &[Vertex]) -> Result<(), PanelGraphicsError> {
    let count = vertex_count(vertices.len(), 3, false)?;
    // SAFETY: `Vertex` has `XPLMVertex_t`'s layout (checked above), and `count` is the slice's length.
    unsafe {
        xplmpg::XPLMPolygon(
            color.as_raw(),
            vertices.as_ptr().cast::<XPLMVertex_t>(),
            count,
        );
    }
    Ok(())
}

/// Draw separate line segments, one per pair of vertices, `width` pixels wide
/// (`XPLMLinesWithWidth`). Only inside a Panel Graphics draw callback.
///
/// # Errors
///
/// - [`PanelGraphicsError::TooFewVertices`] for fewer than 2 vertices.
/// - [`PanelGraphicsError::OddVertexCount`] for an odd number of vertices.
/// - [`PanelGraphicsError::TooManyVertices`] if the count doesn't fit a C `int`.
pub fn lines_with_width(
    color: Color,
    width: f32,
    vertices: &[Vertex],
) -> Result<(), PanelGraphicsError> {
    let count = vertex_count(vertices.len(), 2, true)?;
    // SAFETY: `Vertex` has `XPLMVertex_t`'s layout (checked above), and `count` is the slice's length.
    unsafe {
        xplmpg::XPLMLinesWithWidth(
            color.as_raw(),
            width,
            vertices.as_ptr().cast::<XPLMVertex_t>(),
            count,
        );
    }
    Ok(())
}

/// A vertex with its own colour, for the per-vertex colour ("c") primitives. Colours are
/// interpolated across the primitive. Layout-compatible with `XPLMVertexColor_t`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorVertex {
    /// Horizontal position, in pixels, growing to the right.
    pub x: f32,
    /// Vertical position, in pixels, growing upward.
    pub y: f32,
    /// The colour at this vertex.
    pub color: Color,
}

// `ColorVertex` slices are passed to X-Plane as `XPLMVertexColor_t` arrays.
const _: () = assert!(
    size_of::<ColorVertex>() == size_of::<xplmpg::XPLMVertexColor_t>()
        && align_of::<ColorVertex>() == align_of::<xplmpg::XPLMVertexColor_t>()
);

impl ColorVertex {
    /// A vertex at `(x, y)` with `color`.
    #[must_use]
    pub const fn new(x: f32, y: f32, color: Color) -> Self {
        Self { x, y, color }
    }
}

/// How the vertices of a line primitive are joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineShape {
    /// Disconnected segments, one per pair of vertices (`XPLMLines`). The count must be even.
    Segments,
    /// Connected segments; the last vertex isn't joined to the first (`XPLMLineStrip`).
    Strip,
    /// Connected segments, and the last vertex is joined back to the first (`XPLMLineLoop`). The
    /// inside isn't filled.
    Loop,
}

impl LineShape {
    fn even(self) -> bool {
        self == Self::Segments
    }
}

/// How the ends of lines are drawn (`XPLMLineCap_t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineCap {
    /// Straight edges at the start and end points. The default at the start of each draw callback.
    #[default]
    Butt,
    /// Half circles centred on the start and end points.
    Round,
    /// Half squares centred on the start and end points.
    Square,
}

impl LineCap {
    fn as_raw(self) -> xplmpg::XPLMLineCap_t {
        match self {
            Self::Butt => xplmpg::xplm_LineCapButt.cast_signed(),
            Self::Round => xplmpg::xplm_LineCapRound.cast_signed(),
            Self::Square => xplmpg::xplm_LineCapSquare.cast_signed(),
        }
    }
}

/// Set the cap used for lines drawn after this call (`XPLMSetLineCap`). Only inside a Panel
/// Graphics draw callback.
pub fn set_line_cap(cap: LineCap) {
    // SAFETY: plain integer argument; the SDK documents this call for use in draw callbacks.
    unsafe { xplmpg::XPLMSetLineCap(cap.as_raw()) }
}

/// Draw lines in one colour (`XPLMLines`, `XPLMLineStrip`, `XPLMLineLoop` and their `WithWidth`
/// variants). Only inside a Panel Graphics draw callback.
///
/// `width` is the line width in pixels; `None` uses the default width. (The existing
/// [`lines_with_width`] is the same as `lines(LineShape::Segments, color, Some(width), ..)`.)
///
/// # Errors
///
/// - [`PanelGraphicsError::TooFewVertices`] for fewer than 2 vertices.
/// - [`PanelGraphicsError::OddVertexCount`] for [`LineShape::Segments`] with an odd count.
/// - [`PanelGraphicsError::TooManyVertices`] if the count doesn't fit a C `int`.
pub fn lines(
    shape: LineShape,
    color: Color,
    width: Option<f32>,
    vertices: &[Vertex],
) -> Result<(), PanelGraphicsError> {
    let count = vertex_count(vertices.len(), 2, shape.even())?;
    let points = vertices.as_ptr().cast::<XPLMVertex_t>();
    let color = color.as_raw();
    // SAFETY: `Vertex` has `XPLMVertex_t`'s layout (checked above), and `count` is the slice's length.
    unsafe {
        match (shape, width) {
            (LineShape::Segments, None) => xplmpg::XPLMLines(color, points, count),
            (LineShape::Segments, Some(width)) => {
                xplmpg::XPLMLinesWithWidth(color, width, points, count);
            }
            (LineShape::Strip, None) => xplmpg::XPLMLineStrip(color, points, count),
            (LineShape::Strip, Some(width)) => {
                xplmpg::XPLMLineStripWithWidth(color, width, points, count);
            }
            (LineShape::Loop, None) => xplmpg::XPLMLineLoop(color, points, count),
            (LineShape::Loop, Some(width)) => {
                xplmpg::XPLMLineLoopWithWidth(color, width, points, count);
            }
        }
    }
    Ok(())
}

/// Draw lines with a colour per vertex, interpolated along each line (`XPLMLinesc`,
/// `XPLMLineStripc`, `XPLMLineLoopc` and their `WithWidth` variants). Only inside a Panel
/// Graphics draw callback.
///
/// `width` is the line width in pixels; `None` uses the default width.
///
/// # Errors
///
/// The same as [`lines`].
pub fn lines_colored(
    shape: LineShape,
    width: Option<f32>,
    vertices: &[ColorVertex],
) -> Result<(), PanelGraphicsError> {
    let count = vertex_count(vertices.len(), 2, shape.even())?;
    let points = vertices.as_ptr().cast::<xplmpg::XPLMVertexColor_t>();
    // SAFETY: `ColorVertex` has `XPLMVertexColor_t`'s layout (checked above), and `count` is the
    // slice's length.
    unsafe {
        match (shape, width) {
            (LineShape::Segments, None) => xplmpg::XPLMLinesc(points, count),
            (LineShape::Segments, Some(width)) => xplmpg::XPLMLinescWithWidth(width, points, count),
            (LineShape::Strip, None) => xplmpg::XPLMLineStripc(points, count),
            (LineShape::Strip, Some(width)) => {
                xplmpg::XPLMLineStripcWithWidth(width, points, count);
            }
            (LineShape::Loop, None) => xplmpg::XPLMLineLoopc(points, count),
            (LineShape::Loop, Some(width)) => xplmpg::XPLMLineLoopcWithWidth(width, points, count),
        }
    }
    Ok(())
}

/// Draw dashed lines (`XPLMLinesStipple`, `XPLMLineStripStipple`, `XPLMLineLoopStipple`). Dashes
/// and gaps are each `dash_length` pixels long. Only inside a Panel Graphics draw callback.
///
/// # Errors
///
/// The same as [`lines`].
pub fn lines_stipple(
    shape: LineShape,
    color: Color,
    dash_length: f32,
    width: f32,
    vertices: &[Vertex],
) -> Result<(), PanelGraphicsError> {
    let count = vertex_count(vertices.len(), 2, shape.even())?;
    let points = vertices.as_ptr().cast::<XPLMVertex_t>();
    let color = color.as_raw();
    // SAFETY: `Vertex` has `XPLMVertex_t`'s layout (checked above), and `count` is the slice's length.
    unsafe {
        match shape {
            LineShape::Segments => {
                xplmpg::XPLMLinesStipple(color, points, count, dash_length, width);
            }
            LineShape::Strip => {
                xplmpg::XPLMLineStripStipple(color, points, count, dash_length, width);
            }
            LineShape::Loop => {
                xplmpg::XPLMLineLoopStipple(color, points, count, dash_length, width);
            }
        }
    }
    Ok(())
}

/// Draw a filled convex polygon with a colour per vertex, interpolated across the inside
/// (`XPLMPolygonc`). Only inside a Panel Graphics draw callback.
///
/// # Errors
///
/// - [`PanelGraphicsError::TooFewVertices`] for fewer than 3 vertices.
/// - [`PanelGraphicsError::TooManyVertices`] if the count doesn't fit a C `int`.
pub fn polygon_colored(vertices: &[ColorVertex]) -> Result<(), PanelGraphicsError> {
    let count = vertex_count(vertices.len(), 3, false)?;
    // SAFETY: `ColorVertex` has `XPLMVertexColor_t`'s layout (checked above), and `count` is the
    // slice's length.
    unsafe { xplmpg::XPLMPolygonc(vertices.as_ptr().cast::<xplmpg::XPLMVertexColor_t>(), count) }
    Ok(())
}

/// Draw a strip of connected filled quadrilaterals (`XPLMQuadstrip`). Vertices come in pairs: the
/// first quad uses vertices 0 to 3, the next shares its leading edge and uses 2 to 5, and so on.
/// Only inside a Panel Graphics draw callback.
///
/// # Errors
///
/// - [`PanelGraphicsError::TooFewVertices`] for fewer than 4 vertices.
/// - [`PanelGraphicsError::OddVertexCount`] for an odd number of vertices.
/// - [`PanelGraphicsError::TooManyVertices`] if the count doesn't fit a C `int`.
pub fn quadstrip(color: Color, vertices: &[Vertex]) -> Result<(), PanelGraphicsError> {
    let count = vertex_count(vertices.len(), 4, true)?;
    // SAFETY: `Vertex` has `XPLMVertex_t`'s layout (checked above), and `count` is the slice's length.
    unsafe {
        xplmpg::XPLMQuadstrip(
            color.as_raw(),
            vertices.as_ptr().cast::<XPLMVertex_t>(),
            count,
        );
    }
    Ok(())
}

/// Draw a quad strip with a colour per vertex, interpolated across each quad (`XPLMQuadstripc`).
/// Vertices are used as in [`quadstrip`]. Only inside a Panel Graphics draw callback.
///
/// # Errors
///
/// The same as [`quadstrip`].
pub fn quadstrip_colored(vertices: &[ColorVertex]) -> Result<(), PanelGraphicsError> {
    let count = vertex_count(vertices.len(), 4, true)?;
    // SAFETY: `ColorVertex` has `XPLMVertexColor_t`'s layout (checked above), and `count` is the
    // slice's length.
    unsafe { xplmpg::XPLMQuadstripc(vertices.as_ptr().cast::<xplmpg::XPLMVertexColor_t>(), count) }
    Ok(())
}

// ############################################################
// TRANSFORM AND SCISSOR SCOPES
// ############################################################

/// A desktop position in boxels as a drawing coordinate.
pub(crate) fn boxels_to_f32(value: i32) -> f32 {
    // Exact for anything under 2^24 boxels, far beyond any desktop; std has no `i32` to `f32`
    // conversion without `as`.
    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    let converted = value as f32;
    converted
}

thread_local! {
    /// How many live `TransformScope`s have applied a rotation. While this is above zero, the SDK
    /// forbids scissor rectangles.
    static ROTATED_SCOPES: Cell<u32> = const { Cell::new(0) };
    /// Whether a `StencilRecorder` is alive.
    static STENCIL_RECORDING: Cell<bool> = const { Cell::new(false) };
    /// Whether a `RetainedRecorder` is alive.
    static RETAINED_RECORDING: Cell<bool> = const { Cell::new(false) };
    /// Whether the live recording has captured something axis-aligned (a scissor or draw calls).
    static RECORDED_AXIS_ALIGNED: Cell<bool> = const { Cell::new(false) };
    /// The resources the live recording has drawn with, handed to its `RetainedDrawing` so they
    /// outlive it. A `Cell` (taken and put back) rather than a `RefCell`, so it can't panic.
    static RECORDED_RESOURCES: Cell<Vec<RetainedResource>> = const { Cell::new(Vec::new()) };
}

/// A pushed transform (`XPLMTransformPush`), popped when dropped (`XPLMTransformPop`).
///
/// Translate, rotate and scale apply to all drawing until the scope ends; the SDK only allows them
/// inside a push/pop pair, which this guarantees. Only inside a Panel Graphics draw callback.
/// Scopes must be dropped in reverse order of creation, which normal scoping does.
#[derive(Debug)]
pub struct TransformScope {
    rotated: Cell<bool>,
    /// Main thread only; also stops the scope being sent elsewhere.
    _not_send: PhantomData<*const ()>,
}

impl TransformScope {
    /// Push the current transform.
    #[must_use = "the transform is popped as soon as the scope is dropped"]
    pub fn push() -> Self {
        // SAFETY: no arguments; balanced by the pop in `Drop`.
        unsafe { xplmpg::XPLMTransformPush() }
        Self {
            rotated: Cell::new(false),
            _not_send: PhantomData,
        }
    }

    /// Push a transform that moves the origin to `window`'s bottom-left corner, so drawing inside
    /// its draw callback can use window-local coordinates: (0, 0) to (width, height).
    ///
    /// Scissor rectangles set inside the scope are window-local too, since they go through the
    /// transform.
    #[must_use = "the transform is popped as soon as the scope is dropped"]
    pub fn window_local(window: WindowRef) -> Self {
        let geometry = window.geometry();
        let scope = Self::push();
        scope.translate(boxels_to_f32(geometry.left), boxels_to_f32(geometry.bottom));
        scope
    }

    /// Push a transform that moves the origin to `window`'s **top-left** corner and flips Y, so
    /// drawing inside its draw callback uses top-left coordinates: x to the right, y **downward**,
    /// from (0, 0) to (width, height). This is the layout Dear `ImGui` produces.
    ///
    /// Use it around [`draw_calls`]: X-Plane draws mesh positions and clip rectangles in the
    /// current panel coordinates (Y up), without flipping them, so Dear `ImGui`'s top-left data
    /// needs this transform. (This is the setup the SDK 4.4.0-r2 header describes; the earlier
    /// beta header said X-Plane flipped Y itself.) Inside this scope, `ImGui`'s positions and clip
    /// rectangles can be passed through unchanged.
    /// Text drawn here would be upside down; draw text in a [`window_local`](Self::window_local)
    /// scope instead.
    #[must_use = "the transform is popped as soon as the scope is dropped"]
    pub fn window_top_left(window: WindowRef) -> Self {
        let geometry = window.geometry();
        let scope = Self::push();
        scope.translate(boxels_to_f32(geometry.left), boxels_to_f32(geometry.top));
        // Neither factor is zero, so this can't fail.
        let _ = scope.scale(1.0, -1.0);
        scope
    }

    /// Offset subsequent drawing by `(dx, dy)` pixels (right and up).
    pub fn translate(&self, dx: f32, dy: f32) {
        // SAFETY: plain float arguments, inside this scope's push/pop pair.
        unsafe { xplmpg::XPLMTransformTranslate(dx, dy) }
    }

    /// Scale subsequent drawing about the current origin. Negative factors mirror it.
    ///
    /// # Errors
    ///
    /// [`PanelGraphicsError::ZeroScale`] if either factor is zero.
    pub fn scale(&self, scale_x: f32, scale_y: f32) -> Result<(), PanelGraphicsError> {
        if scale_x == 0.0 || scale_y == 0.0 {
            return Err(PanelGraphicsError::ZeroScale);
        }
        // SAFETY: plain float arguments, inside this scope's push/pop pair.
        unsafe { xplmpg::XPLMTransformScale(scale_x, scale_y) }
        Ok(())
    }

    /// Rotate subsequent drawing by `degrees` (counterclockwise) around `(center_x, center_y)`.
    ///
    /// Until this scope ends, [`ScissorScope::push`] returns an error: the SDK forbids scissors
    /// while any rotation (even 0°) is in effect. Keep rotated scopes small.
    pub fn rotate(&self, center_x: f32, center_y: f32, degrees: f32) {
        if !self.rotated.replace(true) {
            ROTATED_SCOPES.set(ROTATED_SCOPES.get().saturating_add(1));
        }
        // SAFETY: plain float arguments, inside this scope's push/pop pair.
        unsafe { xplmpg::XPLMTransformRotate(center_x, center_y, degrees) }
    }
}

impl Drop for TransformScope {
    fn drop(&mut self) {
        if self.rotated.get() {
            ROTATED_SCOPES.set(ROTATED_SCOPES.get().saturating_sub(1));
        }
        // SAFETY: balances the push in `push`.
        unsafe { xplmpg::XPLMTransformPop() }
    }
}

/// A pushed scissor rectangle (`XPLMScissorPush` + `XPLMScissorSet`), popped when dropped
/// (`XPLMScissorPop`). Drawing is clipped to the rectangle until the scope ends.
///
/// The rectangle is in panel coordinates and goes through the transform in effect when it is set.
/// Only inside a Panel Graphics draw callback.
#[derive(Debug)]
pub struct ScissorScope {
    /// Main thread only; also stops the scope being sent elsewhere.
    _not_send: PhantomData<*const ()>,
}

impl ScissorScope {
    /// Push the current scissor rectangle and clip to `rect` (left, top, right, bottom).
    ///
    /// # Errors
    ///
    /// [`PanelGraphicsError::RotationInEffect`] if a [`TransformScope`] has a rotation applied.
    pub fn push(rect: Rect) -> Result<Self, PanelGraphicsError> {
        if ROTATED_SCOPES.get() > 0 {
            return Err(PanelGraphicsError::RotationInEffect);
        }
        RECORDED_AXIS_ALIGNED.set(true);
        // SAFETY: plain integer arguments; the push is balanced by the pop in `Drop`.
        unsafe {
            xplmpg::XPLMScissorPush();
            xplmpg::XPLMScissorSet(rect.left, rect.top, rect.right, rect.bottom);
        }
        Ok(Self {
            _not_send: PhantomData,
        })
    }

    /// Push the current scissor rectangle and clip to the overlap of it and `rect`
    /// (`XPLMScissorIntersect`). The result is never larger than the current rectangle, so nested
    /// clips can only shrink the drawable area.
    ///
    /// # Errors
    ///
    /// [`PanelGraphicsError::RotationInEffect`] if a [`TransformScope`] has a rotation applied.
    pub fn push_intersect(rect: Rect) -> Result<Self, PanelGraphicsError> {
        if ROTATED_SCOPES.get() > 0 {
            return Err(PanelGraphicsError::RotationInEffect);
        }
        RECORDED_AXIS_ALIGNED.set(true);
        // SAFETY: plain integer arguments; the push is balanced by the pop in `Drop`.
        unsafe {
            xplmpg::XPLMScissorPush();
            xplmpg::XPLMScissorIntersect(rect.left, rect.top, rect.right, rect.bottom);
        }
        Ok(Self {
            _not_send: PhantomData,
        })
    }
}

impl Drop for ScissorScope {
    fn drop(&mut self) {
        // SAFETY: balances the push in `push`.
        unsafe { xplmpg::XPLMScissorPop() }
    }
}

// ############################################################
// STENCIL MASKS
// ############################################################

/// Records a stencil mask (`XPLMBeginSetupStencilMask`); the recording ends when this is dropped
/// (`XPLMEndSetupStencilMask`).
///
/// While it is alive, drawing writes `bits` into the stencil buffer instead of the screen. Polygons
/// and quad strips mark the stencil whatever their colour; atlas draws mark it only where the
/// texel's alpha (times the tint's) is not exactly zero. The buffer is 8 bits wide, so up to eight
/// masks can be recorded, one per bit, and chosen between with [`Stencil::use_mask`].
///
/// Stencil testing must be off when recording starts; X-Plane reports an error if it isn't. Only
/// inside a Panel Graphics draw callback.
#[derive(Debug)]
pub struct StencilRecorder {
    /// Main thread only; also stops the recorder being sent elsewhere.
    _not_send: PhantomData<*const ()>,
}

impl StencilRecorder {
    /// Start recording: drawn pixels write `bits` into the stencil bits selected by `mask`.
    ///
    /// # Errors
    ///
    /// - [`PanelGraphicsError::StencilBitsOutsideMask`] if `bits` has a bit that `mask` lacks.
    /// - [`PanelGraphicsError::StencilSetupInProgress`] if another recorder is alive.
    pub fn begin(bits: u8, mask: u8) -> Result<Self, PanelGraphicsError> {
        if bits & !mask != 0 {
            return Err(PanelGraphicsError::StencilBitsOutsideMask);
        }
        if STENCIL_RECORDING.get() {
            return Err(PanelGraphicsError::StencilSetupInProgress);
        }
        // SAFETY: plain integer arguments within the SDK's 0..=255 range; balanced by `Drop`.
        unsafe { xplmpg::XPLMBeginSetupStencilMask(u32::from(bits), u32::from(mask)) };
        STENCIL_RECORDING.set(true);
        Ok(Self {
            _not_send: PhantomData,
        })
    }
}

impl Drop for StencilRecorder {
    fn drop(&mut self) {
        // SAFETY: balances the begin in `begin`.
        unsafe { xplmpg::XPLMEndSetupStencilMask() };
        STENCIL_RECORDING.set(false);
    }
}

/// Stencil testing and clearing, for drawing through masks recorded with [`StencilRecorder`].
///
/// X-Plane turns stencil testing off at the end of each draw callback, so there is nothing to
/// undo; call [`Stencil::stop`] only to stop clipping part-way through.
#[derive(Debug, Clone, Copy)]
pub struct Stencil;

impl Stencil {
    /// Clip later drawing to pixels where the stencil buffer, under `mask`, equals `bits`
    /// (`XPLMUseStencilMask`). Each call replaces the previous test.
    ///
    /// # Errors
    ///
    /// - [`PanelGraphicsError::StencilBitsOutsideMask`] if `bits` has a bit that `mask` lacks.
    /// - [`PanelGraphicsError::StencilSetupInProgress`] if a [`StencilRecorder`] is alive.
    pub fn use_mask(bits: u8, mask: u8) -> Result<(), PanelGraphicsError> {
        if bits & !mask != 0 {
            return Err(PanelGraphicsError::StencilBitsOutsideMask);
        }
        if STENCIL_RECORDING.get() {
            return Err(PanelGraphicsError::StencilSetupInProgress);
        }
        // SAFETY: plain integer arguments within the SDK's 0..=255 range.
        unsafe { xplmpg::XPLMUseStencilMask(u32::from(bits), u32::from(mask)) };
        Ok(())
    }

    /// Stop clipping to the stencil (`XPLMUseStencilMask(0, 0)`). Recorded masks are kept.
    ///
    /// # Errors
    ///
    /// [`PanelGraphicsError::StencilSetupInProgress`] if a [`StencilRecorder`] is alive.
    pub fn stop() -> Result<(), PanelGraphicsError> {
        Self::use_mask(0, 0)
    }

    /// Erase the whole stencil buffer, discarding all eight masks (`XPLMClearStencilMask`).
    /// Stencil testing must be off (see [`Stencil::stop`]); X-Plane reports an error if it isn't.
    ///
    /// # Errors
    ///
    /// [`PanelGraphicsError::StencilSetupInProgress`] if a [`StencilRecorder`] is alive.
    pub fn clear() -> Result<(), PanelGraphicsError> {
        if STENCIL_RECORDING.get() {
            return Err(PanelGraphicsError::StencilSetupInProgress);
        }
        // SAFETY: no arguments.
        unsafe { xplmpg::XPLMClearStencilMask() };
        Ok(())
    }
}

// ############################################################
// TOUCH ZONES
// ############################################################

/// What a [`TouchZone`] does when the user clicks or touches it.
#[derive(Debug, Clone, Copy)]
pub enum TouchAction<'a> {
    /// Nothing; the zone only reports whether it is held (`xplm_TouchZone_Nothing`).
    Nothing,
    /// Begin the command on mouse-down and end it on mouse-up (`xplm_TouchZone_Command`).
    Command(&'a Command),
    /// Deliver events carrying this identifier to the handler set with
    /// [`WindowCallbacks::on_touch`](crate::wrappers::xplmwrap_display::WindowCallbacks::on_touch),
    /// or for an avionics device
    /// [`BuiltInCallbacks::on_touch`](crate::wrappers::xplmwrap_display::BuiltInCallbacks::on_touch)
    /// or [`DeviceCallbacks::on_touch`](crate::wrappers::xplmwrap_display::DeviceCallbacks::on_touch)
    /// (`xplm_TouchZone_Identifier`).
    Identifier(i32),
}

/// A rectangular interactive zone on the panel (`XPLMTouchZoneSpec_t`).
///
/// Declare it every frame, inside the draw callback, with the same numbers and under the same
/// transform as the button it sits on. X-Plane applies the transform, so don't offset or scale the
/// rectangle yourself. Zones declared later take priority where they overlap.
#[derive(Debug, Clone, Copy)]
pub struct TouchZone<'a> {
    /// What touching the zone does.
    pub action: TouchAction<'a>,
    /// The zone, in the coordinates you are drawing in.
    pub rect: Rect,
}

impl<'a> TouchZone<'a> {
    /// A zone covering `rect` that does `action`.
    #[must_use]
    pub const fn new(action: TouchAction<'a>, rect: Rect) -> Self {
        Self { action, rect }
    }

    /// Declare the zone for this frame (`XPLMAccumulateTouchZone`). Returns whether the user is
    /// clicking or holding it now, e.g. to draw the button pressed. Only inside a Panel Graphics
    /// draw callback.
    ///
    /// # Errors
    ///
    /// - [`PanelGraphicsError::RotationInEffect`] if a [`TransformScope`] has a rotation applied.
    /// - [`PanelGraphicsError::RecordingInProgress`] if a [`RetainedRecorder`] is alive; declare
    ///   zones outside the recording.
    pub fn accumulate(&self) -> Result<bool, PanelGraphicsError> {
        if ROTATED_SCOPES.get() > 0 {
            return Err(PanelGraphicsError::RotationInEffect);
        }
        if RETAINED_RECORDING.get() {
            return Err(PanelGraphicsError::RecordingInProgress);
        }
        let (kind, command, identifier) = match self.action {
            TouchAction::Nothing => (xplmpg::xplm_TouchZone_Nothing, core::ptr::null_mut(), 0),
            TouchAction::Command(command) => {
                (xplmpg::xplm_TouchZone_Command, command.command_ref_ptr(), 0)
            }
            TouchAction::Identifier(identifier) => (
                xplmpg::xplm_TouchZone_Identifier,
                core::ptr::null_mut(),
                identifier,
            ),
        };
        let mut spec = xplmpg::XPLMTouchZoneSpec_t {
            structSize: struct_size::<xplmpg::XPLMTouchZoneSpec_t>(),
            type_: kind.cast_signed(),
            command,
            identifier,
            left: self.rect.left,
            top: self.rect.top,
            right: self.rect.right,
            bottom: self.rect.bottom,
        };
        // SAFETY: `spec` is fully initialised with the size of the struct we compiled against, and
        // X-Plane reads it only during the call. The command ref is live for the whole session.
        let held = unsafe { xplmpg::XPLMAccumulateTouchZone(&raw mut spec) };
        Ok(held != 0)
    }
}

// ############################################################
// RETAINED DRAWING
// ############################################################

/// A resource that a retained drawing refers to. X-Plane's retained drawings keep references to the
/// fonts, atlases, textures and other retained drawings used while recording, and replaying one
/// after any of those is destroyed is undefined behaviour. So each recording keeps a shared owner of
/// every resource it used, and the resource is only destroyed once nothing uses it.
#[derive(Debug, Clone)]
enum RetainedResource {
    Font(Rc<FontHandle>),
    Atlas(Rc<AtlasHandle>),
    Texture(Rc<TextureHandle>),
    Drawing(Rc<RetainedHandle>),
}

impl RetainedResource {
    /// Whether both refer to the same resource, so a recording keeps each one only once.
    fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Font(a), Self::Font(b)) => Rc::ptr_eq(a, b),
            (Self::Atlas(a), Self::Atlas(b)) => Rc::ptr_eq(a, b),
            (Self::Texture(a), Self::Texture(b)) => Rc::ptr_eq(a, b),
            (Self::Drawing(a), Self::Drawing(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// If a recording is open, note that it drew with `resource`, so its `RetainedDrawing` keeps the
/// resource alive. `resource` is a closure so nothing is cloned when no recording is open.
fn keep_for_recording(resource: impl FnOnce() -> RetainedResource) {
    if !RETAINED_RECORDING.get() {
        return;
    }
    let resource = resource();
    let mut kept = RECORDED_RESOURCES.take();
    if !kept.iter().any(|known| known.is_same(&resource)) {
        kept.push(resource);
    }
    RECORDED_RESOURCES.set(kept);
}

/// Records Panel Graphics calls instead of drawing them (`XPLMBeginRetainedDrawing`). Call
/// [`finish`](Self::finish) to get a [`RetainedDrawing`] that replays them cheaply, which suits
/// parts of a display that rarely change. Dropping the recorder without finishing discards the
/// recording.
///
/// Recording works anywhere on the main thread: inside a draw callback, or outside one (for
/// example in `plugin_enable` or a flight loop). Either way, **finish or drop the recorder before
/// that same callback returns**: X-Plane reports a recording left open and discards it. Recordings
/// can't nest, and touch zones can't be declared during one. Main thread only.
#[derive(Debug)]
pub struct RetainedRecorder {
    /// Main thread only; also stops the recorder being sent elsewhere.
    _not_send: PhantomData<*const ()>,
}

impl RetainedRecorder {
    /// Start recording.
    ///
    /// # Errors
    ///
    /// [`PanelGraphicsError::RecordingInProgress`] if another recorder is alive.
    pub fn begin() -> Result<Self, PanelGraphicsError> {
        if RETAINED_RECORDING.get() {
            return Err(PanelGraphicsError::RecordingInProgress);
        }
        // SAFETY: no arguments; balanced by `finish` or `Drop`.
        unsafe { xplmpg::XPLMBeginRetainedDrawing() };
        RETAINED_RECORDING.set(true);
        RECORDED_AXIS_ALIGNED.set(false);
        RECORDED_RESOURCES.set(Vec::new());
        Ok(Self {
            _not_send: PhantomData,
        })
    }

    /// Stop recording and return what was captured (`XPLMEndRetainedDrawing`).
    ///
    /// # Errors
    ///
    /// [`PanelGraphicsError::CreateFailed`] if X-Plane returns no drawing.
    pub fn finish(self) -> Result<RetainedDrawing, PanelGraphicsError> {
        let _this = core::mem::ManuallyDrop::new(self);
        // SAFETY: a recording is in progress, started by `begin`; `Drop` is suppressed above.
        let raw = unsafe { xplmpg::XPLMEndRetainedDrawing() };
        RETAINED_RECORDING.set(false);
        let resources = RECORDED_RESOURCES.take();
        if raw.is_null() {
            return Err(PanelGraphicsError::CreateFailed);
        }
        Ok(RetainedDrawing {
            handle: Rc::new(RetainedHandle {
                raw,
                _resources: resources,
            }),
            axis_aligned: RECORDED_AXIS_ALIGNED.get(),
        })
    }
}

impl Drop for RetainedRecorder {
    fn drop(&mut self) {
        // SAFETY: a recording is in progress, started by `begin`; the result is discarded.
        let raw = unsafe { xplmpg::XPLMEndRetainedDrawing() };
        RETAINED_RECORDING.set(false);
        // Destroy the discarded drawing before the resources it used (dropped at the end).
        let resources = RECORDED_RESOURCES.take();
        if !raw.is_null() {
            // SAFETY: the handle was just returned and isn't used anywhere else.
            unsafe { xplmpg::XPLMDestroyRetainedDrawing(raw) };
        }
        drop(resources);
    }
}

/// Owns an `XPLMRetainedDrawing_t` and the resources it was recorded with.
#[derive(Debug)]
struct RetainedHandle {
    raw: xplmpg::XPLMRetainedDrawing_t,
    /// Only held, never read: dropped after `Drop` has destroyed the drawing, as the SDK requires
    /// (a drawing goes before anything it uses, including retained drawings replayed into it).
    _resources: Vec<RetainedResource>,
}

impl Drop for RetainedHandle {
    fn drop(&mut self) {
        // SAFETY: `raw` came from `XPLMEndRetainedDrawing` and is destroyed only here; the
        // resources it refers to are still alive (they're dropped after this).
        unsafe { xplmpg::XPLMDestroyRetainedDrawing(self.raw) }
    }
}

/// A recorded sequence of drawing commands (`XPLMRetainedDrawing_t`), made by
/// [`RetainedRecorder::finish`]. Dropping it destroys it (`XPLMDestroyRetainedDrawing`).
///
/// It keeps alive every [`Font`], [`TextureAtlas`], [`Texture`] and other `RetainedDrawing` it was
/// recorded with, so those can be dropped in any order: X-Plane only destroys one once no drawing
/// uses it. That moves when a font or atlas is destroyed: if this drawing is the last user, it goes
/// with this drawing, and X-Plane forbids destroying fonts and atlases inside a draw callback (it
/// logs a violation). So drop a drawing that might be the last user outside draw callbacks.
///
/// Replaying draws where it is replayed, in the transform, scissor and stencil in force, so
/// translate and scale it to place it. Main thread only.
#[derive(Debug)]
pub struct RetainedDrawing {
    /// Shared, so a drawing replayed while recording another stays alive as long as that one.
    /// `Rc` also keeps it on the main thread.
    handle: Rc<RetainedHandle>,
    axis_aligned: bool,
}

impl RetainedDrawing {
    /// Replay the recording (`XPLMDrawRetained`), any number of times per frame, in a Panel
    /// Graphics draw callback or while recording another drawing.
    ///
    /// # Errors
    ///
    /// [`PanelGraphicsError::AxisAlignedContent`] if the recording holds scissors or draw calls and
    /// a [`TransformScope`] has a rotation applied. Translate and scale are always fine.
    pub fn draw(&self) -> Result<(), PanelGraphicsError> {
        if self.axis_aligned && ROTATED_SCOPES.get() > 0 {
            return Err(PanelGraphicsError::AxisAlignedContent);
        }
        // A drawing replayed into another passes on its scissors and draw calls, and must live
        // as long as the other.
        if self.axis_aligned {
            RECORDED_AXIS_ALIGNED.set(true);
        }
        keep_for_recording(|| RetainedResource::Drawing(Rc::clone(&self.handle)));
        // SAFETY: `handle` is a live retained drawing, and so is everything it was recorded with.
        unsafe { xplmpg::XPLMDrawRetained(self.handle.raw) };
        Ok(())
    }
}

// ############################################################
// SYNTHETIC VISION
// ############################################################

bitflags! {
    /// Which layers a synthetic vision draw renders (`XPLMSVTFeatures`). Chosen per draw call.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct SvtFeatures: xplmpg::XPLMSVTFeatures {
        /// 3-D terrain mesh with elevation colouring.
        const TERRAIN = xplmpg::xplm_SVT_Terrain.cast_signed();
        /// Runway outlines, centre lines and numbers.
        const RUNWAYS = xplmpg::xplm_SVT_Runways.cast_signed();
        /// Obstacle markers.
        const OBSTACLES = xplmpg::xplm_SVT_Obstacles.cast_signed();
        /// Flight path guidance hoops along the active route.
        const FLIGHT_PATH = xplmpg::xplm_SVT_FlightPath.cast_signed();
        /// TCAS traffic symbols.
        const TRAFFIC = xplmpg::xplm_SVT_Traffic.cast_signed();
        /// Airport identification signs.
        const AIRPORT_SIGNS = xplmpg::xplm_SVT_AirportSigns.cast_signed();
        /// ILS approach guidance hoops.
        const ILS_HOOPS = xplmpg::xplm_SVT_ILSHoops.cast_signed();
        /// Horizon line and heading reference.
        const HORIZON_HEADING = xplmpg::xplm_SVT_HorizonHeading.cast_signed();
    }
}

impl SvtFeatures {
    /// Every layer (`xplm_SVT_All`).
    pub const ALL_LAYERS: Self = Self::all();
}

/// Which AHRS a synthetic vision display takes its attitude from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvtSide {
    /// The pilot-side AHRS.
    Pilot,
    /// The copilot-side AHRS.
    Copilot,
}

/// Values that replace the simulator's own for one synthetic vision draw (`XPLMSVTCustomData_t`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SvtOverrides {
    /// Pitch, in degrees.
    pub pitch_deg: f32,
    /// Roll or bank, in degrees.
    pub roll_deg: f32,
    /// Magnetic heading, in degrees.
    pub heading_mag_deg: f32,
    /// Magnetic variation, in degrees.
    pub mag_var_deg: f32,
    /// Indicated altitude, in feet.
    pub indicated_alt_ft: f32,
    /// Altimeter setting, in inHg.
    pub baro_setting_inhg: f32,
    /// HSI source; the SDK doesn't list the values.
    pub hsi_source: i32,
    /// Horizontal CDI deviation, in dots.
    pub hdef_dots: f32,
    /// Vertical glideslope deviation, in dots.
    pub vdef_dots: f32,
}

/// A synthetic vision (SVT) display (`XPLMCreateSVTDisplay`): a 3-D terrain view centred on the
/// user aircraft. Dropping it destroys it (`XPLMDestroySVTDisplay`).
///
/// It starts loading terrain at once, and drawing does nothing until the tiles are ready. Each
/// display keeps its own tiles and GPU state, so make one per view. The SDK says to draw it from an
/// avionics drawing callback. Create and drop it outside draw callbacks. Main thread only.
#[derive(Debug)]
pub struct SvtDisplay {
    handle: xplmpg::XPLMSVTDisplayRef,
    /// Main thread only.
    _not_send: PhantomData<*const ()>,
}

impl SvtDisplay {
    /// Create a display. `pixels_per_degree` is the vertical scale at the centre of the view (the
    /// G1000 PFD uses 14). It sets the field of view together with the draw rectangle: a bigger
    /// rectangle at the same scale shows more of the world rather than zooming in.
    ///
    /// # Errors
    ///
    /// - [`PanelGraphicsError::BadScale`] if `pixels_per_degree` isn't finite and above zero.
    /// - [`PanelGraphicsError::CreateFailed`] if X-Plane returns no display.
    pub fn new(side: SvtSide, pixels_per_degree: f32) -> Result<Self, PanelGraphicsError> {
        if !pixels_per_degree.is_finite() || pixels_per_degree <= 0.0 {
            return Err(PanelGraphicsError::BadScale);
        }
        let mut params = xplmpg::XPLMCreateSVT_t {
            structSize: struct_size::<xplmpg::XPLMCreateSVT_t>(),
            pilotIndex: match side {
                SvtSide::Pilot => 0,
                SvtSide::Copilot => 1,
            },
            pixelsPerDegree: pixels_per_degree,
        };
        // SAFETY: `params` is fully initialised with the size of the struct we compiled against.
        let handle = unsafe { xplmpg::XPLMCreateSVTDisplay(&raw mut params) };
        if handle.is_null() {
            return Err(PanelGraphicsError::CreateFailed);
        }
        Ok(Self {
            handle,
            _not_send: PhantomData,
        })
    }

    /// Draw the display into `rect` with the layers in `features` (`XPLMSVTDisplayDrawIn`). It sets
    /// up its own projection, so no transform is needed. `overrides` replaces the simulator's values
    /// for this draw; pass `None` to use the sim's own. Does nothing until terrain has loaded.
    ///
    /// Only inside a Panel Graphics draw callback. A retained drawing that holds this can't be
    /// replayed under a rotation.
    pub fn draw_in(&self, features: SvtFeatures, rect: Rect, overrides: Option<&SvtOverrides>) {
        RECORDED_AXIS_ALIGNED.set(true);
        let mut raw = overrides.map(|values| xplmpg::XPLMSVTCustomData_t {
            structSize: struct_size::<xplmpg::XPLMSVTCustomData_t>(),
            pitchDeg: values.pitch_deg,
            rollDeg: values.roll_deg,
            headingMagDeg: values.heading_mag_deg,
            magVarDeg: values.mag_var_deg,
            indicatedAltFt: values.indicated_alt_ft,
            baroSettingInHg: values.baro_setting_inhg,
            hsiSource: values.hsi_source,
            hdefDots: values.hdef_dots,
            vdefDots: values.vdef_dots,
        });
        let pointer = raw
            .as_mut()
            .map_or(core::ptr::null_mut(), core::ptr::from_mut);
        // SAFETY: `handle` is a live display; `pointer` is null or points at `raw`, which outlives the call.
        unsafe {
            xplmpg::XPLMSVTDisplayDrawIn(
                self.handle,
                features.bits(),
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                pointer,
            );
        }
    }
}

impl Drop for SvtDisplay {
    fn drop(&mut self) {
        // SAFETY: `handle` came from `XPLMCreateSVTDisplay` and is destroyed only here.
        unsafe { xplmpg::XPLMDestroySVTDisplay(self.handle) }
    }
}

// ############################################################
// MAP DISPLAY
// ############################################################

bitflags! {
    /// Which layers a map display draws (`XPLMMapLayers`). Not every mix works: weather radar and
    /// EGPWS exclude each other, and only one of [`NEXRAD`](Self::NEXRAD),
    /// [`CLOUDS`](Self::CLOUDS) and [`COLOR_IR`](Self::COLOR_IR) can be shown at a time. Airport
    /// layouts only show when zoomed in close.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct MapDisplayLayers: xplmpg::XPLMMapLayers {
        /// Radar composite reflectivity.
        const NEXRAD = xplmpg::xplm_Map_Nexrad.cast_signed();
        /// Grayscale cloud tops.
        const CLOUDS = xplmpg::xplm_Map_clouds.cast_signed();
        /// Infrared false-colour cloud tops (a satellite-style image).
        const COLOR_IR = xplmpg::xplm_Map_color_IR.cast_signed();
        /// Topography: an elevation colour scale that ignores aircraft altitude.
        const TOPO = xplmpg::xplm_Map_Topo.cast_signed();
        /// Terrain elevation relative to aircraft altitude.
        const TERRAIN = xplmpg::xplm_Map_Terrain.cast_signed();
        /// Bodies of water.
        const WATER = xplmpg::xplm_Map_Water.cast_signed();
        /// Terrain warnings, relative to altitude, trajectory and gear position.
        const EGPWS = xplmpg::xplm_Map_EGPWS.cast_signed();
        /// A raw 0 to 255 terrain elevation texture, for plugin use.
        const RAW_ELEVATION = xplmpg::xplm_Map_raw_elev.cast_signed();
        /// Airport runway and taxiway layouts.
        const SAFE_TAXI = xplmpg::xplm_Map_safe_taxi.cast_signed();
    }
}

raw_enum! {
    /// How the EGPWS layer is drawn (`XPLMEGPWSStyle`).
    pub enum EgpwsStyle: xplmpg::XPLMEGPWSStyle {
        /// Small dithered blocks, as on most airliners.
        Blocky = xplmpg::xplm_EGPWS_Style_Blocky.cast_signed(),
        /// Smooth, curved contours, as on modern avionics.
        Smooth = xplmpg::xplm_EGPWS_Style_Smooth.cast_signed(),
    }
}

/// Which way up a map is turned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MapOrientation {
    /// North at the top.
    NorthUp,
    /// The aircraft's track at the top.
    TrackUp,
    /// The aircraft's heading at the top.
    HeadingUp,
    /// This true heading, in degrees, at the top; 90 puts east at the top.
    Custom(f32),
}

/// What a map draws and where (`XPLMMapDrawInfo_t`). Pass the same value to
/// [`MapDisplay::draw_in`] and the projection calls, so symbols match the map under them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapView {
    /// The layers to draw.
    pub layers: MapDisplayLayers,
    /// Where on the panel, in panel coordinates.
    pub rect: Rect,
}

/// Replaces the simulator's own navigation display settings for a map (`XPLMMapCustomData_t`).
/// Without it the map follows the sim: centred on the user aircraft, with the EFIS range knob.
///
/// Pass the same value to every draw and projection call for one map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapOverrides {
    /// Datum latitude, in degrees.
    pub datum_lat: f32,
    /// Datum longitude, in degrees.
    pub datum_lon: f32,
    /// The map's centre and rotation point, in the same panel coordinates as the view's rectangle
    /// (not relative to it). It can sit on or outside the rectangle's edge.
    pub center: (i32, i32),
    /// Distance from the centre out to the compass rose, in pixels.
    pub rose_radius_px: i32,
    /// The same distance in nautical miles, like the EFIS range knob.
    pub range_nm: f32,
    /// Which way up the map is turned.
    pub orientation: MapOrientation,
    /// Terrain warning (red) altitude, in feet.
    pub terrain_warn_ft: f32,
    /// Terrain caution (yellow) altitude, in feet.
    pub terrain_caution_ft: f32,
    /// Ownship altitude, in feet.
    pub aircraft_alt_ft: f32,
    /// Whether the gear is down.
    pub gear_down: bool,
    /// Altitude of the nearest runway, in feet, for the EGPWS display.
    pub nearest_runway_elev_ft: f32,
    /// Brightness of the EGPWS overlay.
    pub egpws_brightness: f32,
    /// How the EGPWS overlay is drawn.
    pub egpws_style: EgpwsStyle,
}

fn raw_map_view(view: &MapView) -> xplmpg::XPLMMapDrawInfo_t {
    xplmpg::XPLMMapDrawInfo_t {
        structSize: struct_size::<xplmpg::XPLMMapDrawInfo_t>(),
        layers: view.layers.bits(),
        left: view.rect.left,
        top: view.rect.top,
        right: view.rect.right,
        bottom: view.rect.bottom,
    }
}

fn raw_map_overrides(values: &MapOverrides) -> xplmpg::XPLMMapCustomData_t {
    let (orientation, true_rotation) = match values.orientation {
        MapOrientation::NorthUp => (0, 0.0),
        MapOrientation::TrackUp => (1, 0.0),
        MapOrientation::HeadingUp => (2, 0.0),
        MapOrientation::Custom(heading) => (3, heading),
    };
    xplmpg::XPLMMapCustomData_t {
        structSize: struct_size::<xplmpg::XPLMMapCustomData_t>(),
        datLat: values.datum_lat,
        datLon: values.datum_lon,
        centerX: values.center.0,
        centerY: values.center.1,
        roseRadius: values.rose_radius_px,
        mapRange: values.range_nm,
        orientation,
        terrainWarn: values.terrain_warn_ft,
        terrainCaution: values.terrain_caution_ft,
        acfAlt: values.aircraft_alt_ft,
        gearDown: c_int::from(values.gear_down),
        trueRotation: true_rotation,
        nearestRwyElev: values.nearest_runway_elev_ft,
        egpwsBrightness: values.egpws_brightness,
        egpwsStyle: values.egpws_style.as_raw(),
    }
}

/// A base map display for a navigation display or MFD (`XPLMCreateMapDisplay`): terrain, water,
/// weather, EGPWS and airport layouts in a transverse Mercator projection. Dropping it destroys
/// it (`XPLMDestroyMapDisplay`).
///
/// It starts loading terrain at once, and drawing does nothing until the tiles are ready. Draw your
/// own symbols on top, placed with [`project`](Self::project). The SDK says to draw it from an
/// avionics drawing callback. Create and drop it outside draw callbacks. Main thread only.
///
/// **Colours:** the topography, EGPWS and NEXRAD layers take their colours from PNG "colour
/// stripes" that the user's aircraft can replace with files of the same name in its
/// `cockpit/EFIS/` folder: `g1000_land.png` ([`TOPO`](MapDisplayLayers::TOPO)), `EGPWS.png`
/// ([`EGPWS`](MapDisplayLayers::EGPWS)) and `NEXRAD.png` ([`NEXRAD`](MapDisplayLayers::NEXRAD),
/// which must have alpha). Otherwise X-Plane uses its own, in `Resources/bitmaps/world/maps/`;
/// copy those as templates, keeping their size. No other layer's colours can be changed. X-Plane
/// reads the stripes once, from the user's aircraft at the time [`new`](Self::new) runs: to pick up
/// another aircraft's, drop the display and create a new one.
#[derive(Debug)]
pub struct MapDisplay {
    handle: xplmpg::XPLMMapDisplayRef,
    /// Main thread only.
    _not_send: PhantomData<*const ()>,
}

impl MapDisplay {
    /// Create a map that uses the GPS position, range and altitude of `side`.
    ///
    /// # Errors
    ///
    /// [`PanelGraphicsError::CreateFailed`] if X-Plane returns no display.
    pub fn new(side: SvtSide) -> Result<Self, PanelGraphicsError> {
        let mut params = xplmpg::XPLMCreateMap_t {
            structSize: struct_size::<xplmpg::XPLMCreateMap_t>(),
            pilotIndex: match side {
                SvtSide::Pilot => 0,
                SvtSide::Copilot => 1,
            },
        };
        // SAFETY: `params` is fully initialised with the size of the struct we compiled against.
        let handle = unsafe { xplmpg::XPLMCreateMapDisplay(&raw mut params) };
        if handle.is_null() {
            return Err(PanelGraphicsError::CreateFailed);
        }
        Ok(Self {
            handle,
            _not_send: PhantomData,
        })
    }

    /// Draw the map (`XPLMMapDisplayDrawIn`). It sets up its own projection, so no transform is
    /// needed. Does nothing until terrain has loaded.
    ///
    /// Only inside a Panel Graphics draw callback. A retained drawing that holds this can't be
    /// replayed under a rotation.
    pub fn draw_in(&self, view: &MapView, overrides: Option<&MapOverrides>) {
        RECORDED_AXIS_ALIGNED.set(true);
        let mut raw_view = raw_map_view(view);
        let mut raw_overrides = overrides.map(raw_map_overrides);
        let pointer = raw_overrides
            .as_mut()
            .map_or(core::ptr::null_mut(), core::ptr::from_mut);
        // SAFETY: `handle` is a live display; both pointers are valid for the call.
        unsafe { xplmpg::XPLMMapDisplayDrawIn(self.handle, &raw mut raw_view, pointer) }
    }

    /// The panel position of a latitude and longitude on the map `view` describes
    /// (`XPLMMapDisplayProject`), or `None` if the tiles haven't loaded or the point has no
    /// position on this map. The position is in the view's coordinates, not transformed: hand it to
    /// a drawing call, which applies the transform. Works outside draw callbacks too.
    #[must_use]
    pub fn project(
        &self,
        view: &MapView,
        overrides: Option<&MapOverrides>,
        latitude: f64,
        longitude: f64,
    ) -> Option<(f32, f32)> {
        let mut raw_view = raw_map_view(view);
        let mut raw_overrides = overrides.map(raw_map_overrides);
        let pointer = raw_overrides
            .as_mut()
            .map_or(core::ptr::null_mut(), core::ptr::from_mut);
        let (mut x, mut y) = (0.0_f32, 0.0_f32);
        // SAFETY: `handle` is a live display; all pointers are valid for the call.
        let ok = unsafe {
            xplmpg::XPLMMapDisplayProject(
                self.handle,
                &raw mut raw_view,
                pointer,
                latitude,
                longitude,
                &raw mut x,
                &raw mut y,
            )
        };
        (ok != 0).then_some((x, y))
    }

    /// The latitude and longitude at a position on the map `view` describes
    /// (`XPLMMapDisplayUnproject`), or `None` if the tiles haven't loaded or the point isn't on the
    /// earth. Use it to turn a click into a place. `x` and `y` are in the view's coordinates, such
    /// as those a touch event delivers; don't undo the transform yourself.
    #[must_use]
    pub fn unproject(
        &self,
        view: &MapView,
        overrides: Option<&MapOverrides>,
        x: f32,
        y: f32,
    ) -> Option<(f64, f64)> {
        let mut raw_view = raw_map_view(view);
        let mut raw_overrides = overrides.map(raw_map_overrides);
        let pointer = raw_overrides
            .as_mut()
            .map_or(core::ptr::null_mut(), core::ptr::from_mut);
        let (mut latitude, mut longitude) = (0.0_f64, 0.0_f64);
        // SAFETY: `handle` is a live display; all pointers are valid for the call.
        let ok = unsafe {
            xplmpg::XPLMMapDisplayUnproject(
                self.handle,
                &raw mut raw_view,
                pointer,
                x,
                y,
                &raw mut latitude,
                &raw mut longitude,
            )
        };
        (ok != 0).then_some((latitude, longitude))
    }

    /// How many pixels are one metre at `(x, y)` on the map `view` describes
    /// (`XPLMMapDisplayScaleMeter`), for sizing symbols and range rings. `0` until the tiles load.
    #[must_use]
    pub fn pixels_per_meter(
        &self,
        view: &MapView,
        overrides: Option<&MapOverrides>,
        x: f32,
        y: f32,
    ) -> f32 {
        let mut raw_view = raw_map_view(view);
        let mut raw_overrides = overrides.map(raw_map_overrides);
        let pointer = raw_overrides
            .as_mut()
            .map_or(core::ptr::null_mut(), core::ptr::from_mut);
        // SAFETY: `handle` is a live display; both pointers are valid for the call.
        unsafe { xplmpg::XPLMMapDisplayScaleMeter(self.handle, &raw mut raw_view, pointer, x, y) }
    }

    /// The angle, in degrees clockwise from straight up, at which true north lies at `(x, y)`
    /// (`XPLMMapDisplayGetNorthHeading`). Add it to a true heading to get the angle to draw that
    /// heading at. It includes the map's rotation and the projection's convergence. `0` until the
    /// tiles load.
    #[must_use]
    pub fn north_heading(
        &self,
        view: &MapView,
        overrides: Option<&MapOverrides>,
        x: f32,
        y: f32,
    ) -> f32 {
        let mut raw_view = raw_map_view(view);
        let mut raw_overrides = overrides.map(raw_map_overrides);
        let pointer = raw_overrides
            .as_mut()
            .map_or(core::ptr::null_mut(), core::ptr::from_mut);
        // SAFETY: `handle` is a live display; both pointers are valid for the call.
        unsafe {
            xplmpg::XPLMMapDisplayGetNorthHeading(self.handle, &raw mut raw_view, pointer, x, y)
        }
    }

    /// The lowest and highest altitude, in feet, shown on the EGPWS terrain display
    /// (`XPLMMapDisplayGetTerrainAltitudes`). `None` unless the map was drawn with
    /// [`MapDisplayLayers::EGPWS`]. The SDK says to call it from an avionics drawing callback.
    #[must_use]
    pub fn terrain_altitudes(&self) -> Option<(f32, f32)> {
        let (mut min, mut max) = (0.0_f32, 0.0_f32);
        // SAFETY: `handle` is a live display; both pointers are valid for the call.
        let ok = unsafe {
            xplmpg::XPLMMapDisplayGetTerrainAltitudes(self.handle, &raw mut min, &raw mut max)
        };
        (ok != 0).then_some((min, max))
    }
}

impl Drop for MapDisplay {
    fn drop(&mut self) {
        // SAFETY: `handle` came from `XPLMCreateMapDisplay` and is destroyed only here.
        unsafe { xplmpg::XPLMDestroyMapDisplay(self.handle) }
    }
}

// ############################################################
// FONTS
// ############################################################

raw_enum! {
    /// Which glyphs a [`Font`] makes available (`XPLMCharSet_t`).
    pub enum CharSet: xplmpg::XPLMCharSet_t {
        /// Digits 0-9 and common numeric punctuation only.
        Digits = xplmpg::xplm_CharSetDigits.cast_signed(),
        /// Printable ASCII (codes 32-126).
        Ascii = xplmpg::xplm_CharSetASCII.cast_signed(),
        /// Full Unicode; glyphs are rasterised on demand.
        Unicode = xplmpg::xplm_CharSetUnicode.cast_signed(),
    }
}

raw_enum! {
    /// Where the `x` passed to [`Font::draw_string`] sits on the text (`XPLMJustification_t`).
    pub enum Justification: xplmpg::XPLMJustification_t {
        /// `x` is the left edge.
        Left = xplmpg::xplm_JustLeft.cast_signed(),
        /// `x` is the horizontal centre.
        Center = xplmpg::xplm_JustCenter.cast_signed(),
        /// `x` is the right edge.
        Right = xplmpg::xplm_JustRight.cast_signed(),
    }
}

/// An error from creating or using a [`Font`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontError {
    /// `XPLMCreateFont` returned no font.
    CreateFailed,
    /// The font file path isn't valid UTF-8.
    PathNotUtf8,
    /// A path or string contains a NUL byte, so it can't be passed to X-Plane.
    ContainsNul,
    /// X-Plane couldn't load the face; the reason is in `Log.txt`.
    FaceNotLoaded(String),
}

impl core::fmt::Display for FontError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::CreateFailed => f.write_str("X-Plane could not create the font"),
            Self::PathNotUtf8 => f.write_str("font path is not valid UTF-8"),
            Self::ContainsNul => f.write_str("text or path contains a NUL byte"),
            Self::FaceNotLoaded(path) => write!(
                f,
                "X-Plane could not load the font face {path} (see Log.txt)"
            ),
        }
    }
}

impl std::error::Error for FontError {}

/// Vertical line measurements for a font at one size, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FontMetrics {
    /// Total line height, including leading.
    pub line_height: f32,
    /// Baseline to the top of the tallest glyph.
    pub ascent: f32,
    /// Baseline to the bottom of the lowest descender (positive).
    pub descent: f32,
}

/// A TrueType font for Panel Graphics (`XPLMCreateFont`). Dropping it destroys it, unless a
/// [`RetainedDrawing`] recorded with it is still alive: then the font goes with the last such
/// drawing.
///
/// Add at least one face with [`add_face`](Self::add_face); later faces are fallbacks for glyphs
/// missing from earlier ones. A font with no faces draws nothing. Create and use it on the main
/// thread only; drawing only works inside a Panel Graphics draw callback.
///
/// X-Plane forbids creating or destroying a font inside a draw callback (it logs a violation), so
/// keep the font somewhere that outlives the callback and is dropped elsewhere (and the same for a
/// retained drawing that may be the font's last user).
#[derive(Debug)]
pub struct Font {
    /// Shared with any retained drawing recorded with this font, which keeps it alive.
    handle: Rc<FontHandle>,
}

/// Owns an `XPLMFontHandle`; dropping the last owner destroys the font.
#[derive(Debug)]
struct FontHandle(xplmpg::XPLMFontHandle);

impl Drop for FontHandle {
    fn drop(&mut self) {
        // SAFETY: the handle came from `XPLMCreateFont` and is destroyed only here, once nothing
        // (no `Font`, no retained drawing) uses it.
        unsafe { xplmpg::XPLMDestroyFont(self.0) }
    }
}

impl Font {
    /// Create a font with no faces yet.
    ///
    /// # Errors
    ///
    /// [`FontError::CreateFailed`] if X-Plane returns no font.
    pub fn new(char_set: CharSet) -> Result<Self, FontError> {
        // SAFETY: a plain integer argument.
        let handle = unsafe { xplmpg::XPLMCreateFont(char_set.as_raw()) };
        if handle.is_null() {
            return Err(FontError::CreateFailed);
        }
        Ok(Self {
            handle: Rc::new(FontHandle(handle)),
        })
    }

    /// Add a `.ttf` or `.otf` face. If it fails, the font is unchanged, so another path can be
    /// tried.
    ///
    /// # Errors
    ///
    /// - [`FontError::PathNotUtf8`] or [`FontError::ContainsNul`] if the path can't be passed on.
    /// - [`FontError::FaceNotLoaded`] if X-Plane couldn't load the file.
    pub fn add_face(&mut self, path: &Path) -> Result<(), FontError> {
        let path = path.to_str().ok_or(FontError::PathNotUtf8)?;
        let c_path = CString::new(path).map_err(|_| FontError::ContainsNul)?;
        // SAFETY: `handle` is a live font; `c_path` is NUL-terminated and outlives the call.
        let added = unsafe { xplmpg::XPLMFontAddFace(self.handle.0, c_path.as_ptr()) };
        if added == 0 {
            return Err(FontError::FaceNotLoaded(path.to_owned()));
        }
        Ok(())
    }

    /// Line measurements at `size` pixels.
    #[must_use]
    pub fn metrics(&self, size: f32) -> FontMetrics {
        let mut raw = xplmpg::XPLMFontMetrics_t {
            structSize: struct_size::<xplmpg::XPLMFontMetrics_t>(),
            lineHeight: 0.0,
            lineAscent: 0.0,
            lineDescent: 0.0,
        };
        // SAFETY: `handle` is a live font; `raw` is writable with its `structSize` set.
        unsafe { xplmpg::XPLMFontGetMetrics(self.handle.0, size, &raw mut raw) }
        FontMetrics {
            line_height: raw.lineHeight,
            ascent: raw.lineAscent,
            descent: raw.lineDescent,
        }
    }

    /// The width `text` would take at `size` pixels, without drawing it.
    ///
    /// # Errors
    ///
    /// [`FontError::ContainsNul`] if `text` contains a NUL byte.
    pub fn measure(&self, size: f32, text: &str) -> Result<f32, FontError> {
        let c_text = CString::new(text).map_err(|_| FontError::ContainsNul)?;
        // SAFETY: `handle` is a live font; `c_text` is NUL-terminated and outlives the call.
        Ok(unsafe { xplmpg::XPLMFontMeasureString(self.handle.0, size, c_text.as_ptr()) })
    }

    /// Draw `text` with its baseline at `(x, y)` in panel coordinates. `justification` says which
    /// part of the text `x` is. Only inside a Panel Graphics draw callback.
    ///
    /// # Errors
    ///
    /// [`FontError::ContainsNul`] if `text` contains a NUL byte.
    pub fn draw_string(
        &self,
        color: Color,
        size: f32,
        x: f32,
        y: f32,
        text: &str,
        justification: Justification,
    ) -> Result<(), FontError> {
        let c_text = CString::new(text).map_err(|_| FontError::ContainsNul)?;
        keep_for_recording(|| RetainedResource::Font(Rc::clone(&self.handle)));
        // SAFETY: `handle` is a live font; `c_text` is NUL-terminated and outlives the call.
        unsafe {
            xplmpg::XPLMFontDrawString(
                self.handle.0,
                color.as_raw(),
                size,
                x,
                y,
                c_text.as_ptr(),
                justification.as_raw(),
            );
        }
        Ok(())
    }

    /// How many lines `text` takes when word-wrapped to `width` pixels (`XPLMFontGetLineCount`).
    ///
    /// # Errors
    ///
    /// [`FontError::ContainsNul`] if `text` contains a NUL byte.
    pub fn line_count(&self, size: f32, text: &str, width: f32) -> Result<usize, FontError> {
        let c_text = CString::new(text).map_err(|_| FontError::ContainsNul)?;
        // SAFETY: `handle` is a live font; `c_text` is NUL-terminated and outlives the call.
        let lines =
            unsafe { xplmpg::XPLMFontGetLineCount(self.handle.0, size, c_text.as_ptr(), width) };
        Ok(usize::try_from(lines).unwrap_or(0))
    }

    /// How many characters from the start of `text` fit in `width` pixels (`XPLMFontFitForward`).
    /// Use it to truncate text on the right.
    ///
    /// # Errors
    ///
    /// [`FontError::ContainsNul`] if `text` contains a NUL byte.
    pub fn fit_forward(&self, size: f32, text: &str, width: f32) -> Result<usize, FontError> {
        let c_text = CString::new(text).map_err(|_| FontError::ContainsNul)?;
        // SAFETY: `handle` is a live font; `c_text` is NUL-terminated and outlives the call.
        let fit =
            unsafe { xplmpg::XPLMFontFitForward(self.handle.0, size, c_text.as_ptr(), width) };
        Ok(usize::try_from(fit).unwrap_or(0))
    }

    /// How many characters must be skipped from the start of `text` so the rest fits in `width`
    /// pixels (`XPLMFontFitReverse`). Use it to right-align text that is truncated on the left.
    ///
    /// # Errors
    ///
    /// [`FontError::ContainsNul`] if `text` contains a NUL byte.
    pub fn fit_reverse(&self, size: f32, text: &str, width: f32) -> Result<usize, FontError> {
        let c_text = CString::new(text).map_err(|_| FontError::ContainsNul)?;
        // SAFETY: `handle` is a live font; `c_text` is NUL-terminated and outlives the call.
        let skip =
            unsafe { xplmpg::XPLMFontFitReverse(self.handle.0, size, c_text.as_ptr(), width) };
        Ok(usize::try_from(skip).unwrap_or(0))
    }

    /// Draw `text` with a [`TextLayout`] other than the plain one. `x` and `y` are the anchor, as in
    /// [`draw_string`](Self::draw_string). Only inside a Panel Graphics draw callback.
    ///
    /// # Errors
    ///
    /// [`FontError::ContainsNul`] if `text` contains a NUL byte.
    #[allow(clippy::too_many_arguments)] // Mirrors the SDK's drawing calls; a struct would only move the list.
    pub fn draw_text(
        &self,
        layout: TextLayout,
        color: Color,
        size: f32,
        x: f32,
        y: f32,
        text: &str,
        justification: Justification,
    ) -> Result<(), FontError> {
        let c_text = CString::new(text).map_err(|_| FontError::ContainsNul)?;
        keep_for_recording(|| RetainedResource::Font(Rc::clone(&self.handle)));
        let (handle, color, text, justification) = (
            self.handle.0,
            color.as_raw(),
            c_text.as_ptr(),
            justification.as_raw(),
        );
        // SAFETY: `handle` is a live font; `c_text` is NUL-terminated and outlives the call.
        unsafe {
            match layout {
                TextLayout::Normal => {
                    xplmpg::XPLMFontDrawString(handle, color, size, x, y, text, justification);
                }
                TextLayout::FixedSpacing(spacing) => {
                    xplmpg::XPLMFontDrawStringFixedSpacing(
                        handle,
                        color,
                        size,
                        x,
                        y,
                        text,
                        spacing,
                        justification,
                    );
                }
                TextLayout::WordWrapped { width } => {
                    xplmpg::XPLMFontDrawStringWordWrapped(
                        handle,
                        color,
                        size,
                        x,
                        y,
                        text,
                        width,
                        justification,
                    );
                }
                TextLayout::Rotated { degrees } => {
                    xplmpg::XPLMFontDrawStringRotated(
                        handle,
                        color,
                        size,
                        x,
                        y,
                        text,
                        degrees,
                        justification,
                    );
                }
            }
        }
        Ok(())
    }
}

/// How [`Font::draw_text`] lays out a string.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextLayout {
    /// Proportional spacing on one line, the same as [`Font::draw_string`].
    Normal,
    /// Every character takes this many pixels, so digits in a readout don't shift as they change
    /// (`XPLMFontDrawStringFixedSpacing`).
    FixedSpacing(i32),
    /// Break lines at word boundaries to fit `width` pixels, stacking them downward from `y` by
    /// the font's line height (`XPLMFontDrawStringWordWrapped`).
    WordWrapped {
        /// The widest a line may be, in pixels.
        width: i32,
    },
    /// Rotate around the anchor point, in degrees, clockwise (`XPLMFontDrawStringRotated`).
    Rotated {
        /// The angle in degrees; positive is clockwise.
        degrees: f32,
    },
}

// ############################################################
// TEXTURE ATLASES
// ############################################################

thread_local! {
    /// Hands out an identity to each atlas, so an image can't be used with one it didn't come from.
    static NEXT_ATLAS_ID: Cell<u64> = const { Cell::new(1) };
}

/// An error from a texture atlas call that was refused before reaching X-Plane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtlasError {
    /// The file path isn't valid UTF-8.
    PathNotUtf8,
    /// The file path contains a NUL byte.
    ContainsNul,
    /// X-Plane couldn't load the image (`-1`), e.g. a missing or invalid PNG.
    LoadFailed,
    /// The raw pixels don't match the stated size.
    BadPixels(TextureError),
    /// A grid needs at least one cell in each direction, and a count that fits a C `int`.
    BadCellCount,
    /// The image or image set belongs to a different atlas.
    WrongAtlas,
    /// `XPLMCreateTextureAtlas` returned no atlas.
    CreateFailed,
    /// A mesh needs at least 3 vertices.
    TooFewVertices {
        /// How many were given.
        got: usize,
    },
    /// More vertices than fit in a C `int`.
    TooManyVertices(usize),
}

impl core::fmt::Display for AtlasError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::PathNotUtf8 => f.write_str("image path is not valid UTF-8"),
            Self::ContainsNul => f.write_str("image path contains a NUL byte"),
            Self::LoadFailed => f.write_str("X-Plane could not load the image"),
            Self::BadPixels(err) => write!(f, "bad pixel data: {err}"),
            Self::BadCellCount => {
                f.write_str("an image set needs at least one cell in each direction")
            }
            Self::WrongAtlas => f.write_str("the image belongs to a different atlas"),
            Self::CreateFailed => f.write_str("X-Plane could not create the texture atlas"),
            Self::TooFewVertices { got } => {
                write!(f, "{got} mesh vertices given, at least 3 needed")
            }
            Self::TooManyVertices(count) => {
                write!(f, "{count} vertices is more than X-Plane accepts")
            }
        }
    }
}

impl std::error::Error for AtlasError {}

impl From<TextureError> for AtlasError {
    fn from(err: TextureError) -> Self {
        Self::BadPixels(err)
    }
}

/// One image in a texture atlas, as returned when it was added. It can only be used with that atlas
/// (and the [`TextureAtlas`] its builder bakes into).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasImage {
    atlas: u64,
    index: u32,
}

/// A grid of images added together, such as a sprite sheet. Cells are numbered in row-major order
/// from the top-left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasImageSet {
    atlas: u64,
    first: u32,
    cells_x: u32,
    cells_y: u32,
}

impl AtlasImageSet {
    /// Columns in the grid.
    #[must_use]
    pub fn cells_x(&self) -> u32 {
        self.cells_x
    }

    /// Rows in the grid.
    #[must_use]
    pub fn cells_y(&self) -> u32 {
        self.cells_y
    }

    /// The cell at column `x`, row `y` (both from zero, top-left first), or `None` if outside the grid.
    #[must_use]
    pub fn get(&self, x: u32, y: u32) -> Option<AtlasImage> {
        if x >= self.cells_x || y >= self.cells_y {
            return None;
        }
        let offset = y.checked_mul(self.cells_x)?.checked_add(x)?;
        Some(AtlasImage {
            atlas: self.atlas,
            index: self.first.checked_add(offset)?,
        })
    }
}

/// A vertex for textured mesh drawing (`XPLMTextureVertex_t`): a panel position plus a position
/// within the image. Texture coordinates are relative to the image, not the atlas sheet. Keep them
/// within 0 to 1, or the draw samples neighbouring images.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextureVertex {
    /// Horizontal position, in pixels.
    pub x: f32,
    /// Vertical position, in pixels.
    pub y: f32,
    /// Horizontal texture coordinate, 0 (left) to 1 (right).
    pub s: f32,
    /// Vertical texture coordinate, 0 (bottom) to 1 (top).
    pub t: f32,
}

// `TextureVertex` slices are passed to X-Plane as `XPLMTextureVertex_t` arrays.
const _: () = assert!(
    size_of::<TextureVertex>() == size_of::<xplmpg::XPLMTextureVertex_t>()
        && align_of::<TextureVertex>() == align_of::<xplmpg::XPLMTextureVertex_t>()
);

impl TextureVertex {
    /// A vertex at panel position `(x, y)` showing image position `(s, t)`.
    #[must_use]
    pub const fn new(x: f32, y: f32, s: f32, t: f32) -> Self {
        Self { x, y, s, t }
    }
}

/// How [`TextureAtlas::draw`] places an image. Panel coordinates grow upward, so `top` is greater
/// than `bottom`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ImageDraw<'a> {
    /// Native size with the top-left corner at `(x, y)` (`XPLMTextureAtlasDrawAt`).
    At {
        /// Left edge.
        x: f32,
        /// Top edge.
        y: f32,
    },
    /// Stretched to fill the rectangle (`XPLMTextureAtlasDrawIn`).
    In {
        /// Left edge.
        left: f32,
        /// Top edge.
        top: f32,
        /// Right edge.
        right: f32,
        /// Bottom edge.
        bottom: f32,
    },
    /// Nine-slice scaled: corners stay native size, edges stretch along one axis and the centre
    /// along both (`XPLMTextureAtlasDrawStretched`). Good for buttons and frames.
    Stretched {
        /// Left edge.
        left: f32,
        /// Top edge.
        top: f32,
        /// Right edge.
        right: f32,
        /// Bottom edge.
        bottom: f32,
    },
    /// Scaled and rotated about a pivot (`XPLMTextureAtlasDrawScaled`).
    Scaled {
        /// Where the pivot lands, in panel coordinates.
        panel_x: f32,
        /// Where the pivot lands, in panel coordinates.
        panel_y: f32,
        /// The pivot within the image, in pixels from its bottom-left corner.
        pivot_x: f32,
        /// The pivot within the image, in pixels from its bottom-left corner.
        pivot_y: f32,
        /// Horizontal scale; 1 is native size.
        scale_x: f32,
        /// Vertical scale; 1 is native size.
        scale_y: f32,
        /// Clockwise rotation about the pivot, in degrees.
        rotate_cw: f32,
    },
    /// Mapped onto a triangle strip (`XPLMTextureAtlasDrawMesh`). At least 3 vertices.
    Mesh(&'a [TextureVertex]),
}

/// Convert an image reference to the SDK's index, checking it came from atlas `atlas_id`.
fn atlas_image_index(atlas_id: u64, image: AtlasImage) -> Result<c_int, AtlasError> {
    if image.atlas != atlas_id {
        return Err(AtlasError::WrongAtlas);
    }
    c_int::try_from(image.index).map_err(|_| AtlasError::WrongAtlas)
}

/// Convert the SDK's "index or -1" result.
fn added_index(raw: c_int) -> Result<u32, AtlasError> {
    u32::try_from(raw).map_err(|_| AtlasError::LoadFailed)
}

fn atlas_path(path: &Path) -> Result<CString, AtlasError> {
    let path = path.to_str().ok_or(AtlasError::PathNotUtf8)?;
    CString::new(path).map_err(|_| AtlasError::ContainsNul)
}

fn atlas_cells(cells_x: u32, cells_y: u32) -> Result<(c_int, c_int), AtlasError> {
    if cells_x == 0 || cells_y == 0 || cells_x.checked_mul(cells_y).is_none() {
        return Err(AtlasError::BadCellCount);
    }
    let x = c_int::try_from(cells_x).map_err(|_| AtlasError::BadCellCount)?;
    let y = c_int::try_from(cells_y).map_err(|_| AtlasError::BadCellCount)?;
    Ok((x, y))
}

/// A texture atlas that is still being filled (`XPLMCreateTextureAtlas`). Add images, then
/// [`bake`](Self::bake) it into a [`TextureAtlas`] to draw them.
///
/// X-Plane requires images to be added before baking and drawing only after, and gives no defined
/// result otherwise. Splitting the two stages into two types makes the wrong order impossible.
/// Dropping the builder destroys the atlas. Main thread only.
///
/// X-Plane forbids creating or destroying an atlas inside a Panel Graphics draw callback (it logs a
/// violation). Make the atlas beforehand and keep it alive until after the drawing stops.
#[derive(Debug)]
pub struct AtlasBuilder {
    handle: xplmpg::XPLMTextureAtlasRef,
    id: u64,
    /// Main thread only.
    _not_send: PhantomData<*const ()>,
}

impl AtlasBuilder {
    /// Create an empty atlas.
    ///
    /// # Errors
    ///
    /// [`AtlasError::CreateFailed`] if X-Plane returns no atlas.
    pub fn new() -> Result<Self, AtlasError> {
        // SAFETY: no arguments; the atlas is destroyed in `Drop` (or handed on by `bake`).
        let handle = unsafe { xplmpg::XPLMCreateTextureAtlas() };
        if handle.is_null() {
            return Err(AtlasError::CreateFailed);
        }
        let id = NEXT_ATLAS_ID.get();
        NEXT_ATLAS_ID.set(id.saturating_add(1));
        Ok(Self {
            handle,
            id,
            _not_send: PhantomData,
        })
    }

    /// Add a PNG file as one image (`XPLMTextureAtlasAddImageFile`).
    ///
    /// # Errors
    ///
    /// - [`AtlasError::PathNotUtf8`] or [`AtlasError::ContainsNul`] if the path can't be passed on.
    /// - [`AtlasError::LoadFailed`] if X-Plane couldn't load the file.
    pub fn add_file(&mut self, path: &Path) -> Result<AtlasImage, AtlasError> {
        let c_path = atlas_path(path)?;
        // SAFETY: `handle` is a live, unbaked atlas; `c_path` is NUL-terminated and outlives the call.
        let raw = unsafe { xplmpg::XPLMTextureAtlasAddImageFile(self.handle, c_path.as_ptr()) };
        Ok(AtlasImage {
            atlas: self.id,
            index: added_index(raw)?,
        })
    }

    /// Add a PNG file cut into a `cells_x` by `cells_y` grid, one image per cell
    /// (`XPLMTextureAtlasAddImageFileSet`).
    ///
    /// # Errors
    ///
    /// - [`AtlasError::PathNotUtf8`] or [`AtlasError::ContainsNul`] if the path can't be passed on.
    /// - [`AtlasError::BadCellCount`] if either count is zero or too large.
    /// - [`AtlasError::LoadFailed`] if X-Plane couldn't load the file.
    pub fn add_file_set(
        &mut self,
        path: &Path,
        cells_x: u32,
        cells_y: u32,
    ) -> Result<AtlasImageSet, AtlasError> {
        let c_path = atlas_path(path)?;
        let (c_x, c_y) = atlas_cells(cells_x, cells_y)?;
        // SAFETY: `handle` is a live, unbaked atlas; `c_path` is NUL-terminated and outlives the call.
        let raw = unsafe {
            xplmpg::XPLMTextureAtlasAddImageFileSet(self.handle, c_path.as_ptr(), c_x, c_y)
        };
        Ok(AtlasImageSet {
            atlas: self.id,
            first: added_index(raw)?,
            cells_x,
            cells_y,
        })
    }

    /// Add `width * height` RGBA8 pixels (bytes R, G, B, A per pixel, rows top to bottom) as one
    /// image (`XPLMTextureAtlasAddImage`).
    ///
    /// # Errors
    ///
    /// - [`AtlasError::BadPixels`] if the size is zero, too large, or doesn't match `pixels`.
    /// - [`AtlasError::LoadFailed`] if X-Plane rejected the image.
    pub fn add_pixels(
        &mut self,
        pixels: &[u8],
        width: u32,
        height: u32,
    ) -> Result<AtlasImage, AtlasError> {
        let (c_width, c_height) = texture_size(pixels.len(), width, height)?;
        // SAFETY: `handle` is a live, unbaked atlas; `pixels` holds `width * height * 4` bytes
        // (checked above), which X-Plane copies during the call.
        let raw = unsafe {
            xplmpg::XPLMTextureAtlasAddImage(self.handle, pixels.as_ptr(), c_width, c_height)
        };
        Ok(AtlasImage {
            atlas: self.id,
            index: added_index(raw)?,
        })
    }

    /// Add RGBA8 pixels cut into a `cells_x` by `cells_y` grid, one image per cell
    /// (`XPLMTextureAtlasAddImageSet`).
    ///
    /// # Errors
    ///
    /// - [`AtlasError::BadPixels`] if the size is zero, too large, or doesn't match `pixels`.
    /// - [`AtlasError::BadCellCount`] if either count is zero or too large.
    /// - [`AtlasError::LoadFailed`] if X-Plane rejected the image.
    pub fn add_pixel_set(
        &mut self,
        pixels: &[u8],
        width: u32,
        height: u32,
        cells_x: u32,
        cells_y: u32,
    ) -> Result<AtlasImageSet, AtlasError> {
        let (c_width, c_height) = texture_size(pixels.len(), width, height)?;
        let (c_x, c_y) = atlas_cells(cells_x, cells_y)?;
        // SAFETY: `handle` is a live, unbaked atlas; `pixels` holds `width * height * 4` bytes
        // (checked above), which X-Plane copies during the call.
        let raw = unsafe {
            xplmpg::XPLMTextureAtlasAddImageSet(
                self.handle,
                pixels.as_ptr(),
                c_width,
                c_height,
                c_x,
                c_y,
            )
        };
        Ok(AtlasImageSet {
            atlas: self.id,
            first: added_index(raw)?,
            cells_x,
            cells_y,
        })
    }

    /// Width in pixels of `image`. Packing never resizes images, so the answer is the same before
    /// and after baking.
    ///
    /// # Errors
    ///
    /// [`AtlasError::WrongAtlas`] if `image` came from a different atlas.
    pub fn image_width(&self, image: AtlasImage) -> Result<u32, AtlasError> {
        atlas_image_width(self.handle, self.id, image)
    }

    /// Height in pixels of `image`; see [`image_width`](Self::image_width).
    ///
    /// # Errors
    ///
    /// [`AtlasError::WrongAtlas`] if `image` came from a different atlas.
    pub fn image_height(&self, image: AtlasImage) -> Result<u32, AtlasError> {
        atlas_image_height(self.handle, self.id, image)
    }

    /// Pack the images into a GPU texture (`XPLMTextureAtlasBake`). An atlas is baked once and
    /// takes no more images afterwards.
    #[must_use]
    pub fn bake(self) -> TextureAtlas {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `handle` is a live, unbaked atlas. Ownership moves to the `TextureAtlas`; the
        // builder's `Drop` is suppressed by `ManuallyDrop`.
        unsafe { xplmpg::XPLMTextureAtlasBake(this.handle) };
        TextureAtlas {
            handle: Rc::new(AtlasHandle(this.handle)),
            id: this.id,
        }
    }
}

impl Drop for AtlasBuilder {
    fn drop(&mut self) {
        // SAFETY: `handle` came from `XPLMCreateTextureAtlas` and is destroyed only here.
        unsafe { xplmpg::XPLMDestroyTextureAtlas(self.handle) }
    }
}

fn atlas_image_width(
    handle: xplmpg::XPLMTextureAtlasRef,
    id: u64,
    image: AtlasImage,
) -> Result<u32, AtlasError> {
    let index = atlas_image_index(id, image)?;
    // SAFETY: `handle` is a live atlas and `index` was returned by one of its add calls.
    let width = unsafe { xplmpg::XPLMTextureAtlasGetImageWidth(handle, index) };
    Ok(u32::try_from(width).unwrap_or(0))
}

fn atlas_image_height(
    handle: xplmpg::XPLMTextureAtlasRef,
    id: u64,
    image: AtlasImage,
) -> Result<u32, AtlasError> {
    let index = atlas_image_index(id, image)?;
    // SAFETY: `handle` is a live atlas and `index` was returned by one of its add calls.
    let height = unsafe { xplmpg::XPLMTextureAtlasGetImageHeight(handle, index) };
    Ok(u32::try_from(height).unwrap_or(0))
}

/// A baked texture atlas, ready to draw from. Made by [`AtlasBuilder::bake`]. Dropping it destroys
/// the atlas (`XPLMDestroyTextureAtlas`), unless a [`RetainedDrawing`] recorded with it is still
/// alive: then the atlas goes with the last such drawing. Main thread only.
#[derive(Debug)]
pub struct TextureAtlas {
    /// Shared with any retained drawing recorded with this atlas, which keeps it alive. `Rc` also
    /// keeps the atlas on the main thread.
    handle: Rc<AtlasHandle>,
    id: u64,
}

/// Owns a baked `XPLMTextureAtlasRef`; dropping the last owner destroys the atlas.
#[derive(Debug)]
struct AtlasHandle(xplmpg::XPLMTextureAtlasRef);

impl Drop for AtlasHandle {
    fn drop(&mut self) {
        // SAFETY: the handle came from `XPLMCreateTextureAtlas` and is destroyed only here, once
        // nothing (no `TextureAtlas`, no retained drawing) uses it.
        unsafe { xplmpg::XPLMDestroyTextureAtlas(self.0) }
    }
}

impl TextureAtlas {
    /// Width in pixels of `image`.
    ///
    /// # Errors
    ///
    /// [`AtlasError::WrongAtlas`] if `image` came from a different atlas.
    pub fn image_width(&self, image: AtlasImage) -> Result<u32, AtlasError> {
        atlas_image_width(self.handle.0, self.id, image)
    }

    /// Height in pixels of `image`.
    ///
    /// # Errors
    ///
    /// [`AtlasError::WrongAtlas`] if `image` came from a different atlas.
    pub fn image_height(&self, image: AtlasImage) -> Result<u32, AtlasError> {
        atlas_image_height(self.handle.0, self.id, image)
    }

    /// Draw `image`, multiplied by `tint` (use [`Color::WHITE`] for none), as `placement` says.
    /// Only inside a Panel Graphics draw callback.
    ///
    /// # Errors
    ///
    /// - [`AtlasError::WrongAtlas`] if `image` came from a different atlas.
    /// - [`AtlasError::TooFewVertices`] or [`AtlasError::TooManyVertices`] for a bad mesh.
    pub fn draw(
        &self,
        image: AtlasImage,
        tint: Color,
        placement: ImageDraw<'_>,
    ) -> Result<(), AtlasError> {
        let index = atlas_image_index(self.id, image)?;
        keep_for_recording(|| RetainedResource::Atlas(Rc::clone(&self.handle)));
        let (handle, tint) = (self.handle.0, tint.as_raw());
        // SAFETY: `handle` is a live, baked atlas and `index` came from its builder. The mesh pointer
        // and count describe a live slice of layout-compatible vertices (checked below).
        unsafe {
            match placement {
                ImageDraw::At { x, y } => xplmpg::XPLMTextureAtlasDrawAt(handle, index, tint, x, y),
                ImageDraw::In {
                    left,
                    top,
                    right,
                    bottom,
                } => {
                    xplmpg::XPLMTextureAtlasDrawIn(handle, index, tint, left, top, right, bottom);
                }
                ImageDraw::Stretched {
                    left,
                    top,
                    right,
                    bottom,
                } => {
                    xplmpg::XPLMTextureAtlasDrawStretched(
                        handle, index, tint, left, top, right, bottom,
                    );
                }
                ImageDraw::Scaled {
                    panel_x,
                    panel_y,
                    pivot_x,
                    pivot_y,
                    scale_x,
                    scale_y,
                    rotate_cw,
                } => {
                    xplmpg::XPLMTextureAtlasDrawScaled(
                        handle, index, tint, panel_x, panel_y, pivot_x, pivot_y, scale_x, scale_y,
                        rotate_cw,
                    );
                }
                ImageDraw::Mesh(vertices) => {
                    if vertices.len() < 3 {
                        return Err(AtlasError::TooFewVertices {
                            got: vertices.len(),
                        });
                    }
                    let count = c_int::try_from(vertices.len())
                        .map_err(|_| AtlasError::TooManyVertices(vertices.len()))?;
                    xplmpg::XPLMTextureAtlasDrawMesh(
                        handle,
                        index,
                        tint,
                        vertices.as_ptr().cast(),
                        count,
                    );
                }
            }
        }
        Ok(())
    }
}

// ############################################################
// RADAR TEXTURE (STOCK TEXTURE SOURCES)
// ############################################################

raw_enum! {
    /// A live texture that X-Plane renders every frame (`XPLMTextureSource`).
    ///
    /// If the aircraft doesn't have the matching hardware, drawing it does nothing.
    pub enum TextureSource: xplmpg::XPLMTextureSource {
        /// The pilot-side weather radar display.
        WeatherRadar1 = xplmpg::xplm_Texture_WeatherRadar1.cast_signed(),
        /// The copilot-side weather radar display.
        WeatherRadar2 = xplmpg::xplm_Texture_WeatherRadar2.cast_signed(),
    }
}

impl TextureSource {
    /// Draw the texture stretched to fill `rect`, multiplied by `tint` (use [`Color::WHITE`] for
    /// none) (`XPLMTextureSourceDrawIn`). Only inside a Panel Graphics draw callback.
    pub fn draw_in(self, tint: Color, rect: Rect) {
        // SAFETY: plain value arguments.
        unsafe {
            xplmpg::XPLMTextureSourceDrawIn(
                self.as_raw(),
                tint.as_raw(),
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
            );
        }
    }

    /// Draw the texture onto a triangle strip (`XPLMTextureSourceDrawMesh`). Texture coordinates run
    /// 0 to 1 across the whole texture. Only inside a Panel Graphics draw callback.
    ///
    /// # Errors
    ///
    /// [`AtlasError::TooFewVertices`] if there are fewer than 3 vertices, or
    /// [`AtlasError::TooManyVertices`] if the count doesn't fit a C `int`.
    pub fn draw_mesh(self, tint: Color, vertices: &[TextureVertex]) -> Result<(), AtlasError> {
        if vertices.len() < 3 {
            return Err(AtlasError::TooFewVertices {
                got: vertices.len(),
            });
        }
        let count = c_int::try_from(vertices.len())
            .map_err(|_| AtlasError::TooManyVertices(vertices.len()))?;
        // SAFETY: the pointer and count describe a live slice of `XPLMTextureVertex_t`-compatible
        // vertices (see the layout assertion on `TextureVertex`).
        unsafe {
            xplmpg::XPLMTextureSourceDrawMesh(
                self.as_raw(),
                tint.as_raw(),
                vertices.as_ptr().cast(),
                count,
            );
        };
        Ok(())
    }
}

// ############################################################
// TEXTURES (DEAR IMGUI HELPERS)
// ############################################################

/// An error from creating a [`Texture`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureError {
    /// The width or height is zero.
    ZeroSize,
    /// The width or height doesn't fit a C `int`, or the byte count overflows.
    TooLarge,
    /// The pixel buffer isn't `width * height * 4` bytes long.
    WrongLength {
        /// `width * height * 4`.
        expected: usize,
        /// The buffer's length.
        got: usize,
    },
    /// `XPLMCreateTexture` returned no texture.
    CreateFailed,
}

impl core::fmt::Display for TextureError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ZeroSize => f.write_str("texture width and height must be non-zero"),
            Self::TooLarge => f.write_str("texture is too large"),
            Self::WrongLength { expected, got } => {
                write!(
                    f,
                    "texture data is {got} bytes, expected {expected} (width * height * 4)"
                )
            }
            Self::CreateFailed => f.write_str("X-Plane could not create the texture"),
        }
    }
}

impl std::error::Error for TextureError {}

/// Check a texture's size against its RGBA8 buffer length, and convert the size to C `int`s.
fn texture_size(len: usize, width: u32, height: u32) -> Result<(c_int, c_int), TextureError> {
    if width == 0 || height == 0 {
        return Err(TextureError::ZeroSize);
    }
    let c_width = c_int::try_from(width).map_err(|_| TextureError::TooLarge)?;
    let c_height = c_int::try_from(height).map_err(|_| TextureError::TooLarge)?;
    let expected = usize::try_from(width)
        .ok()
        .zip(usize::try_from(height).ok())
        .and_then(|(width, height)| width.checked_mul(height)?.checked_mul(4))
        .ok_or(TextureError::TooLarge)?;
    if len != expected {
        return Err(TextureError::WrongLength { expected, got: len });
    }
    Ok((c_width, c_height))
}

/// A GPU texture made from RGBA8 pixels (`XPLMCreateTexture`), for use in draw calls with the SDK's
/// IMGUI helpers. Dropping it destroys it (`XPLMDestroyTexture`).
///
/// X-Plane samples it bilinearly, clamped to the edges, without mipmaps. Alpha is straight (not
/// premultiplied). Main thread only.
///
/// It can be created and dropped anywhere, every frame if need be, including inside a draw
/// callback right after drawing with it: X-Plane keeps it until that drawing has been rendered. A
/// [`RetainedDrawing`] recorded with it keeps it alive until the drawing is dropped.
#[derive(Debug)]
pub struct Texture {
    /// Shared with any retained drawing recorded with this texture, which keeps it alive. `Rc`
    /// also keeps the texture on the main thread.
    handle: Rc<TextureHandle>,
    width: u32,
    height: u32,
}

/// Owns a texture from `XPLMCreateTexture`; dropping the last owner destroys it.
#[derive(Debug)]
struct TextureHandle(*mut c_void);

impl Drop for TextureHandle {
    fn drop(&mut self) {
        // SAFETY: the handle came from `XPLMCreateTexture` and is destroyed only here, once nothing
        // (no `Texture`, no retained drawing) uses it. X-Plane keeps it until any drawing already
        // queued with it this frame has been rendered.
        unsafe { xplmpg::XPLMDestroyTexture(self.0) }
    }
}

impl Texture {
    /// Create a texture from `width * height` pixels of RGBA8 (bytes R, G, B, A per pixel), rows
    /// from top to bottom. Any size is accepted, including non-power-of-two.
    ///
    /// # Errors
    ///
    /// - [`TextureError::ZeroSize`] if `width` or `height` is zero.
    /// - [`TextureError::TooLarge`] if the size doesn't fit X-Plane's C `int`s.
    /// - [`TextureError::WrongLength`] if `pixels` isn't `width * height * 4` bytes.
    /// - [`TextureError::CreateFailed`] if X-Plane returns no texture.
    pub fn from_rgba(pixels: &[u8], width: u32, height: u32) -> Result<Self, TextureError> {
        let (c_width, c_height) = texture_size(pixels.len(), width, height)?;
        // SAFETY: `pixels` holds exactly `width * height * 4` bytes (checked above), which X-Plane
        // copies to the GPU during the call.
        let handle = unsafe { xplmpg::XPLMCreateTexture(pixels.as_ptr(), c_width, c_height) };
        if handle.is_null() {
            return Err(TextureError::CreateFailed);
        }
        Ok(Self {
            handle: Rc::new(TextureHandle(handle)),
            width,
            height,
        })
    }

    /// Width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The raw texture handle, e.g. for logging. Only X-Plane's draw calls can use it.
    #[must_use]
    pub fn as_raw(&self) -> *mut c_void {
        self.handle.0
    }
}

// ############################################################
// MESHES AND DRAW CALLS (DEAR IMGUI HELPERS)
// ############################################################

/// A textured, coloured vertex for [`draw_calls`]: 20 bytes, laid out exactly like the SDK's
/// mesh vertices and Dear `ImGui`'s `ImDrawVert`.
///
/// Positions are in the current panel coordinates, like every Panel Graphics call: Y grows upward
/// unless the transform flips it. Inside [`TransformScope::window_top_left`] they are top-left
/// window coordinates, as Dear `ImGui` produces. Colours are RGBA8 with straight (not
/// premultiplied) alpha, multiplied with the texture.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MeshVertex {
    /// Position, in pixels (see the type's docs for the coordinate system).
    pub pos: [f32; 2],
    /// Texture coordinates, `0.0..=1.0` (outside that, the edge texels are used).
    pub uv: [f32; 2],
    /// Colour as R, G, B, A bytes.
    pub color: [u8; 4],
}

// X-Plane reads mesh vertices as 5 x 4-byte values: x, y, u, v, and a little-endian RGBA8 `u32`,
// which is exactly R, G, B, A in memory.
const _: () =
    assert!(size_of::<MeshVertex>() == 20 && align_of::<MeshVertex>() == align_of::<f32>());

/// The vertices and 16-bit indices shared by the draw calls of one [`draw_calls`] call.
#[derive(Debug, Clone, Copy)]
pub struct Mesh<'a> {
    /// The vertices.
    pub vertices: &'a [MeshVertex],
    /// Triangle indices into `vertices` (plus each draw call's `vertex_offset`).
    pub indices: &'a [u16],
}

/// A draw call's clip rectangle, in the same coordinates as the mesh's positions: inside
/// [`TransformScope::window_top_left`], top-left window coordinates. It is two opposite corners,
/// so `top` and `bottom` may come in either order (Dear `ImGui`'s `ClipRect` as it is). X-Plane
/// intersects it with the scissor already in force (e.g. a [`ScissorScope`]), so a draw call can
/// narrow the clip but never escape it. An empty rectangle draws nothing.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ClipRect {
    /// Left edge.
    pub left: f32,
    /// Top edge.
    pub top: f32,
    /// Right edge.
    pub right: f32,
    /// Bottom edge.
    pub bottom: f32,
}

/// One draw call: a texture and clip rectangle, and a range of a [`Mesh`]'s indices to draw as
/// triangles.
#[derive(Debug, Clone, Copy)]
pub struct DrawCall<'a> {
    /// The texture to sample. Borrowed, so it stays alive for the call.
    pub texture: &'a Texture,
    /// Drawing is clipped to this rectangle.
    pub clip: ClipRect,
    /// First index (into the mesh's `indices`) to draw.
    pub index_offset: usize,
    /// How many indices to draw: a multiple of 3. Zero draws nothing.
    pub index_count: usize,
    /// Added to each index before looking up the vertex.
    pub vertex_offset: usize,
}

/// An error from [`draw_calls`]: the mesh or a draw call is invalid, so nothing was drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawCallsError {
    /// More vertices than fit a C `int`.
    TooManyVertices(usize),
    /// More indices than fit a C `int`.
    TooManyIndices(usize),
    /// More draw calls than fit a C `int`.
    TooManyCalls(usize),
    /// A call's `index_count` isn't a multiple of 3.
    IndexCountNotTriangles {
        /// The draw call's position in the slice.
        call: usize,
        /// Its `index_count`.
        count: usize,
    },
    /// A call's index range runs past the end of the mesh's indices.
    IndexRangeOutOfBounds {
        /// The draw call's position in the slice.
        call: usize,
    },
    /// A call's offset or count doesn't fit a C `int`.
    OffsetTooLarge {
        /// The draw call's position in the slice.
        call: usize,
    },
    /// An index, plus the call's `vertex_offset`, is past the end of the vertices.
    VertexIndexOutOfBounds {
        /// The draw call's position in the slice.
        call: usize,
        /// The offending index (before `vertex_offset` is added).
        index: u16,
    },
    /// Draw calls can't be made while a rotation is in effect.
    RotationInEffect,
}

impl core::fmt::Display for DrawCallsError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooManyVertices(count) => {
                write!(f, "{count} vertices is more than X-Plane accepts")
            }
            Self::TooManyIndices(count) => {
                write!(f, "{count} indices is more than X-Plane accepts")
            }
            Self::TooManyCalls(count) => {
                write!(f, "{count} draw calls is more than X-Plane accepts")
            }
            Self::IndexCountNotTriangles { call, count } => {
                write!(
                    f,
                    "draw call {call}: index count {count} is not a multiple of 3"
                )
            }
            Self::IndexRangeOutOfBounds { call } => write!(
                f,
                "draw call {call}: index range is past the end of the indices"
            ),
            Self::OffsetTooLarge { call } => {
                write!(f, "draw call {call}: an offset or count is too large")
            }
            Self::VertexIndexOutOfBounds { call, index } => {
                write!(
                    f,
                    "draw call {call}: index {index} plus the vertex offset is past the end of the vertices"
                )
            }
            Self::RotationInEffect => {
                f.write_str("draw calls can't be made while a rotation is in effect")
            }
        }
    }
}

impl std::error::Error for DrawCallsError {}

/// A draw call's index range, as validated for X-Plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CallRange {
    index_offset: usize,
    index_count: usize,
    vertex_offset: usize,
}

/// A validated call range, converted to the SDK's C `int`s: index offset, index count, vertex
/// offset.
type CRange = (c_int, c_int, c_int);

/// Check a mesh and its call ranges: everything must fit C `int`s, index counts must be triangles,
/// and every index used must land on a vertex. Pure, so it is unit-tested.
fn check_draw_calls(
    vertex_count: usize,
    indices: &[u16],
    ranges: impl ExactSizeIterator<Item = CallRange>,
) -> Result<Vec<CRange>, DrawCallsError> {
    let _ =
        c_int::try_from(vertex_count).map_err(|_| DrawCallsError::TooManyVertices(vertex_count))?;
    let _ = c_int::try_from(indices.len())
        .map_err(|_| DrawCallsError::TooManyIndices(indices.len()))?;
    let _ =
        c_int::try_from(ranges.len()).map_err(|_| DrawCallsError::TooManyCalls(ranges.len()))?;

    ranges
        .enumerate()
        .map(|(call, range)| {
            if !range.index_count.is_multiple_of(3) {
                return Err(DrawCallsError::IndexCountNotTriangles {
                    call,
                    count: range.index_count,
                });
            }
            let used = range
                .index_offset
                .checked_add(range.index_count)
                .and_then(|end| indices.get(range.index_offset..end))
                .ok_or(DrawCallsError::IndexRangeOutOfBounds { call })?;
            let too_large = DrawCallsError::OffsetTooLarge { call };
            let converted = (
                c_int::try_from(range.index_offset).map_err(|_| too_large)?,
                c_int::try_from(range.index_count).map_err(|_| too_large)?,
                c_int::try_from(range.vertex_offset).map_err(|_| too_large)?,
            );
            if let Some(&index) = used.iter().find(|&&index| {
                usize::from(index)
                    .checked_add(range.vertex_offset)
                    .is_none_or(|vertex| vertex >= vertex_count)
            }) {
                return Err(DrawCallsError::VertexIndexOutOfBounds { call, index });
            }
            Ok(converted)
        })
        .collect()
}

/// Draw textured triangles from `mesh` (`XPLMDrawCalls`): each call binds its texture and clip
/// rectangle and draws a range of the mesh's indices. This is the SDK's IMGUI helper: the mesh
/// layout matches Dear `ImGui`'s `ImDrawData` exactly. Only inside a Panel Graphics window's draw
/// callback.
///
/// **Coordinates:** positions and clip rectangles are in the current panel coordinates: Y up,
/// relative to the current transform (the desktop's bottom-left with none). Nothing is translated
/// or flipped. Call it inside [`TransformScope::window_top_left`] to pass Dear `ImGui`'s top-left
/// data through unchanged. (The SDK 4.4.0-r2 header says the same; the beta header said X-Plane
/// flipped Y, see SDK discrepancy 1 in `docs/sdk-discrepancies.md`.) Each clip rectangle is
/// intersected with the scissor in force.
///
/// Works in a Panel Graphics draw callback, or while recording a [`RetainedRecorder`] anywhere.
///
/// The scissor state is saved and restored around the call. Everything is validated first, so a bad mesh is refused
/// instead of being drawn; checking every index is a linear scan, which is cheap at `ImGui`'s
/// usual few thousand indices.
///
/// # Errors
///
/// A [`DrawCallsError`] if a count or offset doesn't fit X-Plane's C `int`s, an index count isn't a
/// multiple of 3, an index range or vertex index is out of bounds, or a rotation is in effect.
pub fn draw_calls(mesh: &Mesh<'_>, calls: &[DrawCall<'_>]) -> Result<(), DrawCallsError> {
    if ROTATED_SCOPES.get() > 0 {
        return Err(DrawCallsError::RotationInEffect);
    }
    RECORDED_AXIS_ALIGNED.set(true);
    let ranges = calls.iter().map(|call| CallRange {
        index_offset: call.index_offset,
        index_count: call.index_count,
        vertex_offset: call.vertex_offset,
    });
    let checked = check_draw_calls(mesh.vertices.len(), mesh.indices, ranges)?;
    if calls.is_empty() {
        return Ok(());
    }
    for call in calls {
        keep_for_recording(|| RetainedResource::Texture(Rc::clone(&call.texture.handle)));
    }

    let raw_calls: Vec<xplmpg::XPLMDrawCall_t> = calls
        .iter()
        .zip(checked)
        .map(
            |(call, (idx_offset, element_count, vtx_offset))| xplmpg::XPLMDrawCall_t {
                tex_ref: call.texture.as_raw(),
                scissors: [
                    call.clip.left,
                    call.clip.top,
                    call.clip.right,
                    call.clip.bottom,
                ],
                idx_offset,
                element_count,
                vtx_offset,
            },
        )
        .collect();

    // The counts were checked to fit `c_int` above; these conversions can't fail.
    let (Ok(vertex_count), Ok(index_count), Ok(call_count)) = (
        c_int::try_from(mesh.vertices.len()),
        c_int::try_from(mesh.indices.len()),
        c_int::try_from(raw_calls.len()),
    ) else {
        return Err(DrawCallsError::TooManyCalls(raw_calls.len()));
    };
    let raw_mesh = xplmpg::XPLMMesh_t {
        vertex_count,
        vertices: mesh.vertices.as_ptr().cast::<f32>(),
        index_count,
        indices: mesh.indices.as_ptr(),
    };
    // SAFETY: `MeshVertex` is the 20-byte layout X-Plane expects (checked at compile time); every
    // index range and vertex index was checked against the slices, which outlive the call; every
    // `tex_ref` comes from a `Texture` borrowed for the call.
    unsafe { xplmpg::XPLMDrawCalls(&raw const raw_mesh, call_count, raw_calls.as_ptr()) }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_packs_abgr() {
        assert_eq!(
            Color::from_rgba8(0x11, 0x22, 0x33, 0x44).as_raw(),
            0x4433_2211
        );
        assert_eq!(Color::RED.as_raw(), 0xFF00_00FF);
    }

    #[test]
    fn color_rgba_rounds_and_clamps() {
        assert_eq!(Color::rgba(1.0, 0.0, 0.0, 1.0), Color::RED);
        assert_eq!(
            Color::rgba(2.0, -1.0, f32::NAN, 1.5),
            Color::from_rgba8(255, 0, 0, 255)
        );
        assert_eq!(
            Color::rgba(0.2, 0.4, 0.8, 0.5),
            Color::from_rgba8(51, 102, 204, 128)
        );
    }

    #[test]
    fn font_enums_round_trip() {
        for &char_set in CharSet::ALL {
            assert_eq!(CharSet::from_raw(char_set.as_raw()), Some(char_set));
        }
        for &justification in Justification::ALL {
            assert_eq!(
                Justification::from_raw(justification.as_raw()),
                Some(justification)
            );
        }
    }

    #[test]
    fn texture_sizes_are_checked() {
        assert_eq!(texture_size(16, 2, 2), Ok((2, 2)));
        assert_eq!(texture_size(0, 0, 2), Err(TextureError::ZeroSize));
        assert_eq!(texture_size(0, 2, 0), Err(TextureError::ZeroSize));
        assert_eq!(
            texture_size(15, 2, 2),
            Err(TextureError::WrongLength {
                expected: 16,
                got: 15
            })
        );
        assert_eq!(texture_size(0, u32::MAX, 1), Err(TextureError::TooLarge));
    }

    fn range(index_offset: usize, index_count: usize, vertex_offset: usize) -> CallRange {
        CallRange {
            index_offset,
            index_count,
            vertex_offset,
        }
    }

    #[test]
    fn valid_draw_calls_pass() {
        // Two quads: indices written relative to each quad's own first vertex.
        let indices = [0, 1, 2, 0, 2, 3, 0, 1, 2, 0, 2, 3];
        let ranges = [range(0, 6, 0), range(6, 6, 4), range(0, 0, 0)];
        assert_eq!(
            check_draw_calls(8, &indices, ranges.into_iter()),
            Ok(vec![(0, 6, 0), (6, 6, 4), (0, 0, 0)])
        );
        assert_eq!(check_draw_calls(0, &[], [].into_iter()), Ok(vec![]));
    }

    #[test]
    fn draw_call_errors_are_reported() {
        let indices = [0, 1, 2, 0, 2, 3];
        assert_eq!(
            check_draw_calls(4, &indices, [range(0, 6, 0), range(0, 4, 0)].into_iter()),
            Err(DrawCallsError::IndexCountNotTriangles { call: 1, count: 4 })
        );
        assert_eq!(
            check_draw_calls(4, &indices, [range(3, 6, 0)].into_iter()),
            Err(DrawCallsError::IndexRangeOutOfBounds { call: 0 })
        );
        assert_eq!(
            check_draw_calls(4, &indices, [range(usize::MAX, 3, 0)].into_iter()),
            Err(DrawCallsError::IndexRangeOutOfBounds { call: 0 })
        );
        // Index 3 plus a vertex offset of 1 is vertex 4, past the end of 4 vertices.
        assert_eq!(
            check_draw_calls(4, &indices, [range(0, 6, 1)].into_iter()),
            Err(DrawCallsError::VertexIndexOutOfBounds { call: 0, index: 3 })
        );
        assert_eq!(
            check_draw_calls(4, &indices, [range(0, 3, usize::MAX)].into_iter()),
            Err(DrawCallsError::OffsetTooLarge { call: 0 })
        );
        assert_eq!(
            check_draw_calls(usize::MAX, &indices, [].into_iter()),
            Err(DrawCallsError::TooManyVertices(usize::MAX))
        );
    }

    #[test]
    fn vertex_counts_are_checked() {
        assert_eq!(vertex_count(3, 3, false), Ok(3));
        assert_eq!(
            vertex_count(2, 3, false),
            Err(PanelGraphicsError::TooFewVertices { needed: 3, got: 2 })
        );
        assert_eq!(vertex_count(4, 2, true), Ok(4));
        assert_eq!(
            vertex_count(3, 2, true),
            Err(PanelGraphicsError::OddVertexCount(3))
        );
        assert_eq!(
            vertex_count(usize::MAX - 1, 2, true),
            Err(PanelGraphicsError::TooManyVertices(usize::MAX - 1))
        );
    }
}
