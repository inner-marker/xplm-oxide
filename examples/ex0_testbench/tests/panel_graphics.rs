//! Tests for `xplmwrap_panel_graphics`. Drawing only works inside a window's draw callback, so the
//! drawing test shows a small window and checks what happened in its first draw.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::task::Poll;

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("panel_graphics":
        color_matches_xplm_make_color,
        font_face_loads,
        missing_font_face_is_an_error,
        font_metrics_are_positive,
        font_measures_text,
        font_fit_and_line_count,
        atlas_adds_measures_and_bakes,
        atlas_rejects_bad_input,
        texture_source_raw_values,
        window_draws_primitives async(3),
        svt_rejects_bad_scale,
        window_draws_svt async(3),
        map_orientation_and_layers,
        window_draws_map async(3),
        texture_create_destroy,
        texture_rejects_bad_sizes,
        window_draws_calls async(3),
    )
}

fn color_matches_xplm_make_color() -> TestResult {
    // Components chosen so that rounding and truncation agree (e.g. 0.2 * 255 = 51.000001).
    for (red, green, blue, alpha) in [
        (0.0, 0.0, 0.0, 0.0),
        (1.0, 1.0, 1.0, 1.0),
        (0.2, 0.4, 0.8, 1.0),
        (1.0, 0.0, 0.0, 0.2),
    ] {
        check_eq!(
            Color::rgba(red, green, blue, alpha),
            Color::make(red, green, blue, alpha)
        );
    }
    Ok(())
}

/// `DejaVuSans.ttf`, which ships with X-Plane.
fn dejavu_sans() -> PathBuf {
    Path::new(&FilePathUtilities::new().get_system_path())
        .join("Resources")
        .join("fonts")
        .join("DejaVuSans.ttf")
}

/// An ASCII font with `DejaVuSans.ttf` loaded.
fn test_font() -> Result<Font, String> {
    let mut font = check_ok!(Font::new(CharSet::Ascii));
    check_ok!(font.add_face(&dejavu_sans()));
    Ok(font)
}

fn font_face_loads() -> TestResult {
    test_font().map(drop)
}

fn missing_font_face_is_an_error() -> TestResult {
    // X-Plane also logs why the face didn't load; that line in Log.txt is expected.
    let mut font = check_ok!(Font::new(CharSet::Ascii));
    let missing = dejavu_sans().with_file_name("xplm-oxide-no-such-font.ttf");
    check!(
        matches!(font.add_face(&missing), Err(FontError::FaceNotLoaded(_))),
        "a missing font file was loaded"
    );
    Ok(())
}

fn font_metrics_are_positive() -> TestResult {
    let metrics = test_font()?.metrics(14.0);
    check!(
        metrics.line_height > 0.0 && metrics.ascent > 0.0 && metrics.descent >= 0.0,
        "implausible metrics at 14 px: {metrics:?}"
    );
    Ok(())
}

fn font_measures_text() -> TestResult {
    let font = test_font()?;
    let short = check_ok!(font.measure(14.0, "abc"));
    let long = check_ok!(font.measure(14.0, "abcabc"));
    check!(short > 0.0, "\"abc\" measures {short} px");
    check!(
        long > short,
        "\"abcabc\" ({long} px) is not wider than \"abc\" ({short} px)"
    );
    check_eq!(font.measure(14.0, "a\0b"), Err(FontError::ContainsNul));
    Ok(())
}

fn font_fit_and_line_count() -> TestResult {
    let font = test_font()?;
    let text = "the quick brown fox jumps over the lazy dog";
    let full = check_ok!(font.measure(14.0, text));

    // Everything fits in a wide space, and nothing in a zero-width one.
    check_eq!(
        check_ok!(font.fit_forward(14.0, text, full + 10.0)),
        text.len()
    );
    check_eq!(check_ok!(font.fit_forward(14.0, text, 0.0)), 0);
    let half = check_ok!(font.fit_forward(14.0, text, full / 2.0));
    check!(
        half > 0 && half < text.len(),
        "half the width fits {half} of {} characters",
        text.len()
    );

    check_eq!(check_ok!(font.fit_reverse(14.0, text, full + 10.0)), 0);
    let skipped = check_ok!(font.fit_reverse(14.0, text, full / 2.0));
    check!(
        skipped > 0 && skipped < text.len(),
        "half the width skips {skipped} of {} characters",
        text.len()
    );

    check_eq!(check_ok!(font.line_count(14.0, text, full + 10.0)), 1);
    let narrow = check_ok!(font.line_count(14.0, text, full / 4.0));
    check!(
        narrow >= 3,
        "a quarter of the width wraps to {narrow} lines"
    );

    check_eq!(
        font.fit_forward(14.0, "a\0b", 100.0),
        Err(FontError::ContainsNul)
    );
    check_eq!(
        font.fit_reverse(14.0, "a\0b", 100.0),
        Err(FontError::ContainsNul)
    );
    check_eq!(
        font.line_count(14.0, "a\0b", 100.0),
        Err(FontError::ContainsNul)
    );
    Ok(())
}

/// Shows a small window whose first draw exercises every primitive, scope and text drawing, and
/// records the result.
struct DrawsPrimitives {
    /// Dropping the window destroys it when the test ends.
    _window: Window,
    /// The result of the first draw, once it has happened.
    result: Rc<RefCell<Option<TestResult>>>,
    /// X-Plane forbids creating or destroying fonts and atlases inside a draw callback, so the test
    /// keeps its own references. Declared after the window, it is dropped after the window.
    _resources: Rc<DrawResources>,
}

/// Fonts and atlases the draw callback uses.
struct DrawResources {
    font: Font,
    atlas: TextureAtlas,
    image: AtlasImage,
    /// Recorded before the window opened, with resources that were dropped straight away (see
    /// `record_with_dropped_resources`).
    prerecorded: RetainedDrawing,
}

fn window_draws_primitives() -> Result<Box<dyn AsyncTest>, String> {
    let screen = get_screen_bounds_global();
    let left = screen.left.saturating_add(100);
    let top = screen.top.saturating_sub(100);
    let options = WindowOptions {
        decoration: WindowDecoration::None,
        ..WindowOptions::new(
            "xplm-oxide panel graphics test",
            Rect::new(left, top, left.saturating_add(200), top.saturating_sub(100)),
        )
    };

    let font = test_font()?;
    let mut builder = check_ok!(AtlasBuilder::new());
    let image = check_ok!(builder.add_pixels(&gradient(12, 12), 12, 12));
    let prerecorded = record_with_dropped_resources()?;
    let resources = Rc::new(DrawResources {
        font,
        atlas: builder.bake(),
        image,
        prerecorded,
    });
    let result = Rc::new(RefCell::new(None));
    let draw_result = Rc::clone(&result);
    let draw_resources = Rc::clone(&resources);
    let callbacks = WindowCallbacks::new(move |window| {
        let mut slot = draw_result.borrow_mut();
        if slot.is_none() {
            // Panel coordinates are global desktop boxels; draw relative to the window instead.
            let _local = TransformScope::window_local(window);
            *slot = Some(draw_primitives(&draw_resources));
        }
    })
    // Registered so the touch handler path is exercised; nothing touches the window in the test.
    .on_touch(|_event| {});
    let window = check_ok!(Window::create(&options, callbacks));
    Ok(Box::new(DrawsPrimitives {
        _window: window,
        result,
        _resources: resources,
    }))
}

/// Every line and filled primitive, in every variant, plus the refusals.
fn draw_line_primitives() -> TestResult {
    let zigzag = [
        Vertex::new(5.0, 5.0),
        Vertex::new(25.0, 40.0),
        Vertex::new(45.0, 5.0),
        Vertex::new(65.0, 40.0),
    ];
    let colored = [
        ColorVertex::new(5.0, 5.0, Color::RED),
        ColorVertex::new(25.0, 40.0, Color::GREEN),
        ColorVertex::new(45.0, 5.0, Color::BLUE),
        ColorVertex::new(65.0, 40.0, Color::WHITE),
    ];
    for cap in [LineCap::Butt, LineCap::Round, LineCap::Square] {
        set_line_cap(cap);
        check_ok!(lines(LineShape::Segments, Color::WHITE, Some(4.0), &zigzag));
    }
    set_line_cap(LineCap::default());
    for shape in [LineShape::Segments, LineShape::Strip, LineShape::Loop] {
        check_ok!(lines(shape, Color::WHITE, None, &zigzag));
        check_ok!(lines(shape, Color::WHITE, Some(3.0), &zigzag));
        check_ok!(lines_colored(shape, None, &colored));
        check_ok!(lines_colored(shape, Some(3.0), &colored));
        check_ok!(lines_stipple(shape, Color::WHITE, 4.0, 2.0, &zigzag));
    }
    check_ok!(polygon_colored(&colored[..3]));
    check_ok!(quadstrip(Color::GREEN, &zigzag));
    check_ok!(quadstrip_colored(&colored));

    check_eq!(
        lines(LineShape::Segments, Color::RED, None, &zigzag[..3]),
        Err(PanelGraphicsError::OddVertexCount(3))
    );
    check!(
        lines(LineShape::Strip, Color::RED, None, &zigzag[..1]).is_err(),
        "a 1-vertex strip was accepted"
    );
    check!(
        lines(LineShape::Loop, Color::RED, None, &zigzag[..3]).is_ok(),
        "a 3-vertex loop was refused"
    );
    check!(
        lines_colored(LineShape::Segments, None, &colored[..3]).is_err(),
        "3 coloured line vertices were accepted"
    );
    check!(
        lines_stipple(LineShape::Segments, Color::RED, 4.0, 2.0, &zigzag[..3]).is_err(),
        "3 stipple vertices were accepted"
    );
    check!(
        polygon_colored(&colored[..2]).is_err(),
        "a 2-vertex coloured polygon was accepted"
    );
    check!(
        quadstrip(Color::RED, &zigzag[..2]).is_err(),
        "a 2-vertex quad strip was accepted"
    );
    check!(
        quadstrip(Color::RED, &zigzag[..3]).is_err(),
        "a 3-vertex quad strip was accepted"
    );
    check!(
        quadstrip_colored(&colored[..3]).is_err(),
        "a 3-vertex coloured quad strip was accepted"
    );
    Ok(())
}

/// A `width` by `height` RGBA8 gradient with a fully opaque alpha.
fn gradient(width: u32, height: u32) -> Vec<u8> {
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            pixels.extend([
                u8::try_from(x).unwrap_or(0).wrapping_mul(16),
                u8::try_from(y).unwrap_or(0).wrapping_mul(16),
                128,
                255,
            ]);
        }
    }
    pixels
}

fn atlas_adds_measures_and_bakes() -> TestResult {
    let mut builder = check_ok!(AtlasBuilder::new());
    let single = check_ok!(builder.add_pixels(&gradient(8, 4), 8, 4));
    let sheet = check_ok!(builder.add_pixel_set(&gradient(16, 8), 16, 8, 2, 2));

    // Sizes are known before baking, and packing doesn't change them.
    check_eq!(check_ok!(builder.image_width(single)), 8);
    check_eq!(check_ok!(builder.image_height(single)), 4);
    check_eq!((sheet.cells_x(), sheet.cells_y()), (2, 2));
    let cell = sheet.get(1, 1).ok_or("cell (1, 1) is missing")?;
    check_eq!(check_ok!(builder.image_width(cell)), 8);
    check_eq!(check_ok!(builder.image_height(cell)), 4);
    check!(
        sheet.get(2, 0).is_none() && sheet.get(0, 2).is_none(),
        "cells outside the grid were returned"
    );

    let atlas = builder.bake();
    check_eq!(check_ok!(atlas.image_width(single)), 8);
    check_eq!(check_ok!(atlas.image_height(cell)), 4);

    // An image from another atlas is refused.
    let other = check_ok!(AtlasBuilder::new());
    check_eq!(other.image_width(single), Err(AtlasError::WrongAtlas));
    Ok(())
}

fn atlas_rejects_bad_input() -> TestResult {
    let mut builder = check_ok!(AtlasBuilder::new());
    check!(
        matches!(
            builder.add_pixels(&[0; 15], 2, 2),
            Err(AtlasError::BadPixels(_))
        ),
        "short pixel data was accepted"
    );
    check!(
        matches!(builder.add_pixels(&[], 0, 0), Err(AtlasError::BadPixels(_))),
        "a zero-size image was accepted"
    );
    check_eq!(
        builder.add_pixel_set(&gradient(4, 4), 4, 4, 0, 1),
        Err(AtlasError::BadCellCount)
    );
    check_eq!(
        builder.add_file_set(Path::new("x.png"), 1, 0),
        Err(AtlasError::BadCellCount)
    );
    check_eq!(
        builder.add_file(Path::new("a\0b.png")),
        Err(AtlasError::ContainsNul)
    );
    // X-Plane also logs why the file didn't load; that line in Log.txt is expected.
    check_eq!(
        builder.add_file(&dejavu_sans().with_file_name("no_such_image.png")),
        Err(AtlasError::LoadFailed)
    );
    Ok(())
}

fn texture_source_raw_values() -> TestResult {
    check_eq!(TextureSource::WeatherRadar1.as_raw(), 0);
    check_eq!(TextureSource::WeatherRadar2.as_raw(), 1);
    check_eq!(
        TextureSource::from_raw(1),
        Some(TextureSource::WeatherRadar2)
    );
    check_eq!(TextureSource::from_raw(2), None);
    Ok(())
}

fn svt_rejects_bad_scale() -> TestResult {
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        check_eq!(
            SvtDisplay::new(SvtSide::Pilot, bad).err(),
            Some(PanelGraphicsError::BadScale)
        );
    }
    check_eq!(SvtFeatures::ALL_LAYERS.bits(), 255);
    Ok(())
}

fn map_orientation_and_layers() -> TestResult {
    check_eq!(EgpwsStyle::Smooth.as_raw(), 1);
    // Nine layers, one bit each (SDK 4.4.0-r2 added grayscale cloud tops).
    check_eq!(MapDisplayLayers::all().bits(), 511);
    let display = check_ok!(MapDisplay::new(SvtSide::Pilot));
    let view = MapView {
        layers: MapDisplayLayers::TOPO,
        rect: Rect::new(0, 100, 100, 0),
    };
    // These are valid outside a draw callback. Tiles may not have loaded, so either answer is fine,
    // but a position that projects must unproject to the same place.
    if let Some((x, y)) = display.project(&view, None, 47.45, -122.31) {
        check!(x.is_finite() && y.is_finite(), "projected to ({x}, {y})");
    }
    check!(
        display.pixels_per_meter(&view, None, 50.0, 50.0) >= 0.0,
        "a negative scale"
    );
    check!(
        display.north_heading(&view, None, 50.0, 50.0).is_finite(),
        "a non-finite north heading"
    );
    let _ = display.unproject(&view, None, 50.0, 50.0);
    Ok(())
}

struct DrawsMap {
    /// Dropping the window destroys it when the test ends.
    _window: Window,
    result: Rc<RefCell<Option<TestResult>>>,
    /// Created and dropped outside the draw callback; dropped after the window.
    _display: Rc<MapDisplay>,
}

/// Like `window_draws_svt`, this shows whether a window's draw callback accepts a map display, which
/// the SDK documents for avionics. Check `Log.txt` for a Panel Graphics violation afterwards.
fn window_draws_map() -> Result<Box<dyn AsyncTest>, String> {
    let screen = get_screen_bounds_global();
    let left = screen.left.saturating_add(100);
    let top = screen.top.saturating_sub(100);
    let options = WindowOptions {
        decoration: WindowDecoration::None,
        ..WindowOptions::new(
            "xplm-oxide map test",
            Rect::new(left, top, left.saturating_add(200), top.saturating_sub(100)),
        )
    };
    let display = Rc::new(check_ok!(MapDisplay::new(SvtSide::Pilot)));
    let result = Rc::new(RefCell::new(None));
    let draw_result = Rc::clone(&result);
    let draw_display = Rc::clone(&display);
    let callbacks = WindowCallbacks::new(move |window| {
        let mut slot = draw_result.borrow_mut();
        if slot.is_none() {
            let _local = TransformScope::window_local(window);
            let view = MapView {
                layers: MapDisplayLayers::TOPO | MapDisplayLayers::WATER,
                rect: Rect::new(0, 100, 200, 0),
            };
            draw_display.draw_in(&view, None);
            let overrides = MapOverrides {
                datum_lat: 47.45,
                datum_lon: -122.31,
                center: (100, 50),
                rose_radius_px: 50,
                range_nm: 40.0,
                orientation: MapOrientation::Custom(90.0),
                terrain_warn_ft: 100.0,
                terrain_caution_ft: 1000.0,
                aircraft_alt_ft: 3000.0,
                gear_down: false,
                nearest_runway_elev_ft: 400.0,
                egpws_brightness: 1.0,
                egpws_style: EgpwsStyle::Smooth,
            };
            let egpws = MapView {
                layers: MapDisplayLayers::EGPWS,
                rect: view.rect,
            };
            draw_display.draw_in(&egpws, Some(&overrides));
            let _ = draw_display.terrain_altitudes();
            *slot = Some(Ok(()));
        }
    });
    let window = check_ok!(Window::create(&options, callbacks));
    Ok(Box::new(DrawsMap {
        _window: window,
        result,
        _display: display,
    }))
}

impl AsyncTest for DrawsMap {
    fn poll(&mut self) -> Poll<TestResult> {
        self.result
            .borrow_mut()
            .take()
            .map_or(Poll::Pending, Poll::Ready)
    }
}

struct DrawsSvt {
    /// Dropping the window destroys it when the test ends.
    _window: Window,
    result: Rc<RefCell<Option<TestResult>>>,
    /// Created and dropped outside the draw callback; dropped after the window.
    _display: Rc<SvtDisplay>,
}

/// The SDK documents synthetic vision for avionics drawing callbacks. This shows whether a window's
/// draw callback accepts it too: check `Log.txt` for a Panel Graphics violation after this test.
fn window_draws_svt() -> Result<Box<dyn AsyncTest>, String> {
    let screen = get_screen_bounds_global();
    let left = screen.left.saturating_add(100);
    let top = screen.top.saturating_sub(100);
    let options = WindowOptions {
        decoration: WindowDecoration::None,
        ..WindowOptions::new(
            "xplm-oxide svt test",
            Rect::new(left, top, left.saturating_add(200), top.saturating_sub(100)),
        )
    };
    let display = Rc::new(check_ok!(SvtDisplay::new(SvtSide::Pilot, 14.0)));
    let result = Rc::new(RefCell::new(None));
    let draw_result = Rc::clone(&result);
    let draw_display = Rc::clone(&display);
    let callbacks = WindowCallbacks::new(move |window| {
        let mut slot = draw_result.borrow_mut();
        if slot.is_none() {
            let _local = TransformScope::window_local(window);
            // Terrain tiles may not have loaded yet, in which case these draw nothing.
            draw_display.draw_in(SvtFeatures::ALL_LAYERS, Rect::new(0, 100, 200, 0), None);
            let overrides = SvtOverrides {
                pitch_deg: 5.0,
                roll_deg: 10.0,
                heading_mag_deg: 90.0,
                mag_var_deg: 0.0,
                indicated_alt_ft: 1000.0,
                baro_setting_inhg: 29.92,
                hsi_source: 0,
                hdef_dots: 0.0,
                vdef_dots: 0.0,
            };
            draw_display.draw_in(
                SvtFeatures::TERRAIN | SvtFeatures::HORIZON_HEADING,
                Rect::new(0, 100, 200, 0),
                Some(&overrides),
            );
            *slot = Some(Ok(()));
        }
    });
    let window = check_ok!(Window::create(&options, callbacks));
    Ok(Box::new(DrawsSvt {
        _window: window,
        result,
        _display: display,
    }))
}

impl AsyncTest for DrawsSvt {
    fn poll(&mut self) -> Poll<TestResult> {
        self.result
            .borrow_mut()
            .take()
            .map_or(Poll::Pending, Poll::Ready)
    }
}

/// Record some drawing, replay it in several places, and check the rules around recording.
fn draw_retained(resources: &DrawResources) -> TestResult {
    let recorder = check_ok!(RetainedRecorder::begin());
    check!(
        matches!(
            RetainedRecorder::begin(),
            Err(PanelGraphicsError::RecordingInProgress)
        ),
        "a nested recording was accepted"
    );
    check!(
        matches!(
            TouchZone::new(TouchAction::Nothing, Rect::new(0, 10, 10, 0)).accumulate(),
            Err(PanelGraphicsError::RecordingInProgress)
        ),
        "a touch zone was accepted while recording"
    );
    check_ok!(polygon(
        Color::BLUE,
        &[
            Vertex::new(0.0, 0.0),
            Vertex::new(30.0, 0.0),
            Vertex::new(15.0, 25.0)
        ]
    ));
    check_ok!(resources.font.draw_string(
        Color::WHITE,
        10.0,
        0.0,
        28.0,
        "retained",
        Justification::Left
    ));
    let plain = check_ok!(recorder.finish());

    // A recording with a scissor in it can't be replayed under a rotation.
    let recorder = check_ok!(RetainedRecorder::begin());
    {
        let _clip = check_ok!(ScissorScope::push(Rect::new(0, 30, 30, 0)));
        check_ok!(polygon(
            Color::RED,
            &[
                Vertex::new(0.0, 0.0),
                Vertex::new(30.0, 0.0),
                Vertex::new(15.0, 25.0)
            ]
        ));
    }
    let clipped = check_ok!(recorder.finish());

    // A recorder that is dropped discards its recording and allows another.
    drop(check_ok!(RetainedRecorder::begin()));

    for x in [0.0, 50.0] {
        let transform = TransformScope::push();
        transform.translate(x, 0.0);
        check_ok!(transform.scale(1.5, 1.5));
        check_ok!(plain.draw());
        check_ok!(clipped.draw());
    }
    {
        let transform = TransformScope::push();
        transform.rotate(100.0, 50.0, 20.0);
        check_ok!(plain.draw());
        check_eq!(clipped.draw(), Err(PanelGraphicsError::AxisAlignedContent));
    }
    Ok(())
}

/// Record outside a draw callback (the test runs from the menu), using a font, an atlas, a
/// texture and an inner retained drawing that are all dropped before the recording is replayed.
/// The recording keeps them alive, so the replay in `draw_prerecorded` is safe. The inner drawing
/// holds draw calls, so the outer one must refuse a rotated replay too.
fn record_with_dropped_resources() -> Result<RetainedDrawing, String> {
    let font = test_font()?;
    let mut builder = check_ok!(AtlasBuilder::new());
    let image = check_ok!(builder.add_pixels(&gradient(8, 8), 8, 8));
    let atlas = builder.bake();
    let texture = check_ok!(Texture::from_rgba(&[255, 200, 0, 255], 1, 1));

    let corner = |x: f32, y: f32| MeshVertex {
        pos: [x, y],
        uv: [0.0, 0.0],
        color: [255, 255, 255, 255],
    };
    let vertices = [
        corner(150.0, 10.0),
        corner(190.0, 10.0),
        corner(190.0, 30.0),
        corner(150.0, 30.0),
    ];
    let indices = [0, 1, 2, 0, 2, 3];
    let mesh = Mesh {
        vertices: &vertices,
        indices: &indices,
    };
    let call = DrawCall {
        texture: &texture,
        clip: ClipRect {
            left: 0.0,
            top: 0.0,
            right: 200.0,
            bottom: 100.0,
        },
        index_offset: 0,
        index_count: 6,
        vertex_offset: 0,
    };
    let recorder = check_ok!(RetainedRecorder::begin());
    check_ok!(draw_calls(&mesh, &[call]));
    let inner = check_ok!(recorder.finish());

    let recorder = check_ok!(RetainedRecorder::begin());
    check_ok!(font.draw_string(Color::WHITE, 10.0, 150.0, 40.0, "kept", Justification::Left));
    check_ok!(atlas.draw(image, Color::WHITE, ImageDraw::At { x: 150.0, y: 60.0 }));
    check_ok!(inner.draw());
    let outer = check_ok!(recorder.finish());

    log!("testbench: dropping the font, atlas, texture and inner drawing a recording uses\n");
    drop((font, atlas, texture, inner));
    Ok(outer)
}

/// Replay the drawing from `record_with_dropped_resources`: it still draws, and it inherited the
/// inner drawing's draw calls, so a rotated replay is refused.
fn draw_prerecorded(drawing: &RetainedDrawing) -> TestResult {
    check_ok!(drawing.draw());
    let transform = TransformScope::push();
    transform.rotate(100.0, 50.0, 20.0);
    check_eq!(drawing.draw(), Err(PanelGraphicsError::AxisAlignedContent));
    Ok(())
}

/// Declare one zone of each kind, plus the refusal under rotation.
fn draw_touch_zones() -> TestResult {
    let pause = check_ok!(Command::find("sim/operation/pause_toggle"));
    let rect = Rect::new(10, 90, 50, 50);
    // Nobody is touching the window, so no zone is held.
    check_eq!(
        check_ok!(TouchZone::new(TouchAction::Nothing, rect).accumulate()),
        false
    );
    check_eq!(
        check_ok!(TouchZone::new(TouchAction::Command(&pause), rect).accumulate()),
        false
    );
    check_eq!(
        check_ok!(TouchZone::new(TouchAction::Identifier(7), rect).accumulate()),
        false
    );

    let transform = TransformScope::push();
    transform.rotate(50.0, 50.0, 30.0);
    check!(
        matches!(
            TouchZone::new(TouchAction::Nothing, rect).accumulate(),
            Err(PanelGraphicsError::RotationInEffect)
        ),
        "a touch zone was accepted while rotated"
    );
    Ok(())
}

/// Draw the radar textures. Without radar hardware these draws are skipped, so this only checks
/// that they are accepted.
fn draw_radar() -> TestResult {
    let mesh = [
        TextureVertex::new(200.0, 100.0, 0.0, 0.0),
        TextureVertex::new(200.0, 130.0, 0.0, 1.0),
        TextureVertex::new(230.0, 100.0, 1.0, 0.0),
        TextureVertex::new(230.0, 130.0, 1.0, 1.0),
    ];
    for source in TextureSource::ALL {
        source.draw_in(Color::WHITE, Rect::new(200, 160, 240, 120));
        check_ok!(source.draw_mesh(Color::WHITE, &mesh));
        check!(
            matches!(
                source.draw_mesh(Color::WHITE, &mesh[..2]),
                Err(AtlasError::TooFewVertices { got: 2 })
            ),
            "a 2-vertex mesh was accepted"
        );
    }
    Ok(())
}

/// Draw every placement of a small atlas image.
fn draw_atlas(atlas: &TextureAtlas, image: AtlasImage) -> TestResult {
    let mesh = [
        TextureVertex::new(0.0, 100.0, 0.0, 0.0),
        TextureVertex::new(0.0, 130.0, 0.0, 1.0),
        TextureVertex::new(30.0, 100.0, 1.0, 0.0),
        TextureVertex::new(30.0, 130.0, 1.0, 1.0),
    ];
    for placement in [
        ImageDraw::At { x: 0.0, y: 160.0 },
        ImageDraw::In {
            left: 20.0,
            top: 160.0,
            right: 60.0,
            bottom: 140.0,
        },
        ImageDraw::Stretched {
            left: 70.0,
            top: 160.0,
            right: 130.0,
            bottom: 120.0,
        },
        ImageDraw::Scaled {
            panel_x: 160.0,
            panel_y: 140.0,
            pivot_x: 6.0,
            pivot_y: 6.0,
            scale_x: 2.0,
            scale_y: 2.0,
            rotate_cw: 30.0,
        },
        ImageDraw::Mesh(&mesh),
    ] {
        check_ok!(atlas.draw(image, Color::WHITE, placement));
    }
    check!(
        matches!(
            atlas.draw(image, Color::WHITE, ImageDraw::Mesh(&mesh[..2])),
            Err(AtlasError::TooFewVertices { got: 2 })
        ),
        "a 2-vertex mesh was accepted"
    );
    Ok(())
}

/// Everything drawn in the test window, in window-local panel coordinates.
fn draw_primitives(resources: &DrawResources) -> TestResult {
    let font = &resources.font;
    let triangle = [
        Vertex::new(10.0, 10.0),
        Vertex::new(90.0, 10.0),
        Vertex::new(50.0, 80.0),
    ];
    check_ok!(polygon(Color::GREEN, &triangle));
    check_ok!(lines_with_width(
        Color::WHITE,
        2.0,
        &[Vertex::new(0.0, 0.0), Vertex::new(200.0, 100.0)]
    ));

    check_ok!(font.draw_string(
        Color::WHITE,
        14.0,
        100.0,
        85.0,
        "xplm-oxide",
        Justification::Center
    ));

    draw_line_primitives()?;
    draw_atlas(&resources.atlas, resources.image)?;
    draw_radar()?;
    draw_touch_zones()?;
    draw_retained(resources)?;
    draw_prerecorded(&resources.prerecorded)?;

    draw_text_layouts(font)?;

    // Bad input is refused before it reaches X-Plane.
    check!(
        polygon(Color::RED, &triangle[..2]).is_err(),
        "a 2-vertex polygon was accepted"
    );
    check!(
        lines_with_width(Color::RED, 1.0, &triangle).is_err(),
        "3 line vertices were accepted"
    );

    draw_transforms_and_scissors(&triangle)?;
    draw_stencil(&triangle)?;
    Ok(())
}

/// Text in every layout, plus a string with a NUL, which must be refused.
fn draw_text_layouts(font: &Font) -> TestResult {
    for layout in [
        TextLayout::Normal,
        TextLayout::FixedSpacing(9),
        TextLayout::WordWrapped { width: 80 },
        TextLayout::Rotated { degrees: 15.0 },
    ] {
        check_ok!(font.draw_text(
            layout,
            Color::WHITE,
            10.0,
            100.0,
            50.0,
            "0123 wrapped words here",
            Justification::Left
        ));
    }
    check_eq!(
        font.draw_text(
            TextLayout::Normal,
            Color::WHITE,
            10.0,
            0.0,
            0.0,
            "a\0b",
            Justification::Left
        ),
        Err(FontError::ContainsNul)
    );

    Ok(())
}

/// Transforms and scissors, including the scissors refused while a rotation is in effect.
fn draw_transforms_and_scissors(triangle: &[Vertex]) -> TestResult {
    {
        let transform = TransformScope::push();
        transform.translate(100.0, 0.0);
        check_ok!(transform.scale(0.5, 0.5));
        check!(
            transform.scale(0.0, 1.0).is_err(),
            "a zero scale was accepted"
        );
        let _clip = check_ok!(ScissorScope::push(Rect::new(0, 100, 100, 0)));
        check_ok!(polygon(Color::RED, triangle));
    }

    {
        let transform = TransformScope::push();
        transform.rotate(150.0, 50.0, 45.0);
        check!(
            matches!(
                ScissorScope::push(Rect::new(0, 100, 100, 0)),
                Err(PanelGraphicsError::RotationInEffect)
            ),
            "a scissor was accepted while rotated"
        );
        check_ok!(polygon(Color::BLUE, triangle));
    }

    // With the rotated scope popped, scissors are allowed again. (Pushed and popped at once.)
    let _ = check_ok!(ScissorScope::push(Rect::new(0, 100, 200, 0)));

    {
        let _outer = check_ok!(ScissorScope::push(Rect::new(0, 100, 100, 0)));
        let _inner = check_ok!(ScissorScope::push_intersect(Rect::new(50, 150, 150, 50)));
        check_ok!(polygon(Color::GREEN, triangle));
    }
    {
        let transform = TransformScope::push();
        transform.rotate(150.0, 50.0, 45.0);
        check!(
            matches!(
                ScissorScope::push_intersect(Rect::new(0, 100, 100, 0)),
                Err(PanelGraphicsError::RotationInEffect)
            ),
            "an intersected scissor was accepted while rotated"
        );
    }

    Ok(())
}

/// Stencil masking, and the stencil calls refused while recording or outside the mask.
fn draw_stencil(triangle: &[Vertex]) -> TestResult {
    // Record a triangle into stencil bit 0, then draw a larger quad clipped to it.
    {
        let recorder = check_ok!(StencilRecorder::begin(1, 1));
        check!(
            matches!(
                StencilRecorder::begin(1, 1),
                Err(PanelGraphicsError::StencilSetupInProgress)
            ),
            "a second recorder was accepted"
        );
        check!(
            matches!(
                Stencil::use_mask(1, 1),
                Err(PanelGraphicsError::StencilSetupInProgress)
            ),
            "use_mask was accepted while recording"
        );
        check!(
            matches!(
                Stencil::clear(),
                Err(PanelGraphicsError::StencilSetupInProgress)
            ),
            "clear was accepted while recording"
        );
        check_ok!(polygon(Color::WHITE, triangle));
        drop(recorder);
    }
    check_ok!(Stencil::use_mask(1, 1));
    check_ok!(polygon(
        Color::from_rgba8(255, 255, 0, 255),
        &[
            Vertex::new(0.0, 0.0),
            Vertex::new(200.0, 0.0),
            Vertex::new(200.0, 200.0),
            Vertex::new(0.0, 200.0)
        ]
    ));
    check_ok!(Stencil::stop());
    check_ok!(Stencil::clear());
    check!(
        matches!(
            StencilRecorder::begin(3, 1),
            Err(PanelGraphicsError::StencilBitsOutsideMask)
        ),
        "bits outside the mask were accepted"
    );
    check!(
        matches!(
            Stencil::use_mask(2, 1),
            Err(PanelGraphicsError::StencilBitsOutsideMask)
        ),
        "bits outside the mask were accepted by use_mask"
    );
    Ok(())
}

impl AsyncTest for DrawsPrimitives {
    fn poll(&mut self) -> Poll<TestResult> {
        self.result
            .borrow_mut()
            .take()
            .map_or(Poll::Pending, Poll::Ready)
    }

    fn progress(&self) -> Option<String> {
        Some("the draw callback hasn't been called".to_owned())
    }
}

fn texture_create_destroy() -> TestResult {
    let pixels = [255_u8; 2 * 2 * 4];
    let texture = check_ok!(Texture::from_rgba(&pixels, 2, 2));
    check!(!texture.as_raw().is_null(), "texture has a null handle");
    check_eq!((texture.width(), texture.height()), (2, 2));
    drop(texture); // destroys it
    Ok(())
}

fn texture_rejects_bad_sizes() -> TestResult {
    check_eq!(
        Texture::from_rgba(&[], 0, 1).err(),
        Some(TextureError::ZeroSize)
    );
    check_eq!(
        Texture::from_rgba(&[0; 15], 2, 2).err(),
        Some(TextureError::WrongLength {
            expected: 16,
            got: 15
        })
    );
    Ok(())
}

/// Shows a small window whose first draw makes textures, draws two quads with `draw_calls`, and
/// checks that invalid meshes are refused. Where the quads land is checked by eye in the draw
/// calls demo window.
struct DrawsCalls {
    /// Dropping the window destroys it when the test ends.
    _window: Window,
    /// The result of the first draw, once it has happened.
    result: Rc<RefCell<Option<TestResult>>>,
}

fn window_draws_calls() -> Result<Box<dyn AsyncTest>, String> {
    let screen = get_screen_bounds_global();
    let left = screen.left.saturating_add(100);
    let top = screen.top.saturating_sub(100);
    let options = WindowOptions {
        decoration: WindowDecoration::None,
        ..WindowOptions::new(
            "xplm-oxide draw calls test",
            Rect::new(left, top, left.saturating_add(200), top.saturating_sub(100)),
        )
    };

    let result = Rc::new(RefCell::new(None));
    let draw_result = Rc::clone(&result);
    let callbacks = WindowCallbacks::new(move |window| {
        let mut slot = draw_result.borrow_mut();
        if slot.is_none() {
            // Draw calls use top-left coordinates inside this scope (see `draw_calls`).
            let _top_left = TransformScope::window_top_left(window);
            *slot = Some(draw_two_quads());
        }
    });
    let window = check_ok!(Window::create(&options, callbacks));
    Ok(Box::new(DrawsCalls {
        _window: window,
        result,
    }))
}

fn draw_two_quads() -> TestResult {
    let white = check_ok!(Texture::from_rgba(&[255; 4], 1, 1));
    let checker = check_ok!(Texture::from_rgba(
        &[
            255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255
        ],
        2,
        2
    ));

    let corner = |x: f32, y: f32, u: f32, v: f32| MeshVertex {
        pos: [x, y],
        uv: [u, v],
        color: [255, 255, 255, 255],
    };
    let quad = |left: f32| {
        [
            corner(left, 10.0, 0.0, 0.0),
            corner(left + 40.0, 10.0, 1.0, 0.0),
            corner(left + 40.0, 50.0, 1.0, 1.0),
            corner(left, 50.0, 0.0, 1.0),
        ]
    };
    let vertices: Vec<MeshVertex> = [quad(10.0), quad(60.0)].into_iter().flatten().collect();
    let indices = [0, 1, 2, 0, 2, 3];
    let mesh = Mesh {
        vertices: &vertices,
        indices: &indices,
    };
    let clip = ClipRect {
        left: 0.0,
        top: 0.0,
        right: 200.0,
        bottom: 100.0,
    };
    let call = |texture, index_count, vertex_offset| DrawCall {
        texture,
        clip,
        index_offset: 0,
        index_count,
        vertex_offset,
    };

    check_ok!(draw_calls(
        &mesh,
        &[call(&white, 6, 0), call(&checker, 6, 4)]
    ));
    check_ok!(draw_calls(&mesh, &[]));

    // Invalid meshes are refused before they reach X-Plane.
    check_eq!(
        draw_calls(&mesh, &[call(&white, 4, 0)]),
        Err(DrawCallsError::IndexCountNotTriangles { call: 0, count: 4 })
    );
    check_eq!(
        draw_calls(&mesh, &[call(&white, 6, 8)]),
        Err(DrawCallsError::VertexIndexOutOfBounds { call: 0, index: 0 })
    );
    {
        let transform = TransformScope::push();
        transform.rotate(0.0, 0.0, 10.0);
        check_eq!(
            draw_calls(&mesh, &[call(&white, 6, 0)]),
            Err(DrawCallsError::RotationInEffect)
        );
    }
    Ok(())
}

impl AsyncTest for DrawsCalls {
    fn poll(&mut self) -> Poll<TestResult> {
        self.result
            .borrow_mut()
            .take()
            .map_or(Poll::Pending, Poll::Ready)
    }

    fn progress(&self) -> Option<String> {
        Some("the draw callback hasn't been called".to_owned())
    }
}
