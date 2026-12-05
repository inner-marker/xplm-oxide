//! Panel Graphics example plugin: a round airspeed gauge in a window, drawn with X-Plane's native
//! 2-D drawing. It shows polygons, lines, text, transforms, a scissor and a touch zone, and is a
//! starting point for your own instruments.
//!
//! Build and install it with `python3 scripts/install_plugin.py ex12_panel_graphics`. The window
//! opens when the plugin starts. Fly, or move the airspeed in the sim, and the needle follows.
//! Click the button under the dial to switch between knots and kilometres per hour.
//!
//! # How it fits together
//!
//! - **Draw callback.** Panel Graphics drawing is only allowed inside a draw callback, such as the
//!   one a [`Window`] has. X-Plane calls it every frame, so the whole gauge is redrawn each time
//!   from the current dataref value. Nothing is remembered between frames except the state the
//!   closure keeps (the font and the units switch).
//! - **Window-local coordinates.** Inside a window's draw callback, panel coordinates are desktop
//!   coordinates. [`TransformScope::window_local`] moves the origin to the window's bottom-left
//!   corner, so the gauge can be drawn at (0, 0) to (width, height) wherever the window is.
//! - **Scopes.** [`TransformScope`] and [`ScissorScope`] undo themselves when dropped, so a
//!   transform or clip can't leak into later drawing. The needle's rotation lives in its own
//!   block for that reason, and because touch zones and scissors are refused while a rotation is
//!   in effect.
//! - **Clipping.** A window can be resized, so the draw callback reads its size each frame and
//!   scissors to it; the gauge stays pinned to the top-left corner and is cropped, not spilled.
//! - **Fonts are made outside the callback.** X-Plane refuses to create or destroy a font (or a
//!   texture atlas) while drawing, and drops that frame's work. The font is made in
//!   `create_window` and moved into the closure, so it is destroyed with the window.
//! - **Touch zones** are declared every frame, with the same numbers as the button they sit on.
//!   X-Plane tells the window's touch handler when the zone is pressed.

use std::cell::Cell;
use std::f32::consts::TAU;
use std::path::Path;
use std::rc::Rc;

use xplm_oxide::prelude::*;

/// Indicated airspeed, in knots.
const AIRSPEED: &str = "sim/flightmodel/position/indicated_airspeed";
/// The window's size, in pixels.
const WIDTH: i32 = 240;
const HEIGHT: i32 = 280;
/// The dial's centre and radius, in window-local pixels.
const CENTER: (f32, f32) = (120.0, 170.0);
const RADIUS: f32 = 100.0;
/// The top of the scale, in knots. The needle sweeps 270 degrees from zero to here.
const MAX_KNOTS: f32 = 200.0;
/// The id this example gives its one touch zone. Any number works; it comes back in the event.
const UNITS_BUTTON: i32 = 1;
const KNOTS_TO_KPH: f32 = 1.852;

const FACE: Color = Color::from_rgba8(25, 25, 30, 255);
const RING: Color = Color::from_rgba8(200, 200, 210, 255);
const NEEDLE: Color = Color::from_rgba8(255, 170, 0, 255);
const BUTTON: Color = Color::from_rgba8(60, 90, 140, 255);
const BUTTON_HELD: Color = Color::from_rgba8(100, 140, 200, 255);

/// The plugin's state: the gauge window and the datarefs it shows.
#[xplm_plugin(
    name = "Panel Graphics Example",
    signature = "com.innermarker.xplm-oxide.ex12_panel_graphics",
    description = "An airspeed gauge drawn with Panel Graphics: shapes, text, a rotated needle and a touch button.",
    new = PanelGraphicsExample::new,
)]
pub struct PanelGraphicsExample {
    /// The gauge window; dropping it destroys the window, and with it the font its closure holds.
    window: Option<Window>,
}

impl PanelGraphicsExample {
    fn new() -> Self {
        Self { window: None }
    }

    fn create_window() -> Result<Window, String> {
        let airspeed = DataRefFloat::find(AIRSPEED).map_err(|err| err.to_string())?;
        // Made here, outside the draw callback, because X-Plane forbids it inside one.
        let mut font = Font::new(CharSet::Ascii).map_err(|err| err.to_string())?;
        // A font draws nothing until it has a face. X-Plane ships DejaVu Sans. The path must be in
        // native form (see `plugin_start`).
        let face = Path::new(&FilePathUtilities::new().get_system_path())
            .join("Resources")
            .join("fonts")
            .join("DejaVuSans.ttf");
        font.add_face(&face).map_err(|err| err.to_string())?;

        // The draw callback and the touch handler are separate closures that both need the
        // switch, so it is shared. `Cell` is enough: both run on the main thread.
        let use_kph = Rc::new(Cell::new(false));
        let touch_use_kph = Rc::clone(&use_kph);
        // Logging an error every frame would flood `Log.txt`, so say it once.
        let mut reported = false;

        let screen = get_screen_bounds_global();
        let left = screen.left.saturating_add(150);
        let top = screen.top.saturating_sub(150);
        let options = WindowOptions::new(
            "Panel Graphics Example",
            Rect::new(
                left,
                top,
                left.saturating_add(WIDTH),
                top.saturating_sub(HEIGHT),
            ),
        );

        let callbacks = WindowCallbacks::new(move |window| {
            if let Err(err) = draw_gauge(window, &font, airspeed.get(), use_kph.get())
                && !reported
            {
                reported = true;
                log!("ex12_panel_graphics: drawing failed: {err}\n");
            }
        })
        .on_touch(move |event| {
            if event.identifier == UNITS_BUTTON && event.status == MouseStatus::Down {
                touch_use_kph.set(!touch_use_kph.get());
            }
        });
        Window::create(&options, callbacks).map_err(|err| err.to_string())
    }
}

/// Draw one frame of the gauge.
fn draw_gauge(window: WindowRef, font: &Font, knots: f32, use_kph: bool) -> Result<(), String> {
    let (cx, cy) = CENTER;
    let local = TransformScope::window_local(window);

    // The window can be resized, so ask for its size every frame.
    let size = window.geometry();
    let (width, height) = (
        size.right.saturating_sub(size.left),
        size.top.saturating_sub(size.bottom),
    );
    let (w, h) = (px(width), px(height));

    // Clip everything to the window, or a shrunken window shows the gauge hanging out of it.
    let _window_clip =
        ScissorScope::push(Rect::new(0, height, width, 0)).map_err(|err| err.to_string())?;

    // A filled background. Polygons must be convex; a rectangle is.
    polygon(
        FACE,
        &[
            Vertex::new(0.0, 0.0),
            Vertex::new(w, 0.0),
            Vertex::new(w, h),
            Vertex::new(0.0, h),
        ],
    )
    .map_err(|err| err.to_string())?;

    // Pin the gauge to the window's top-left corner, so a smaller window crops it from the
    // bottom and right. The translation applies to everything below, touch zone included.
    local.translate(0.0, h - px(HEIGHT));

    // The ring: a closed loop of short segments around the centre.
    let ring: Vec<Vertex> = (0..64_u16)
        .map(|step| {
            let angle = TAU * f32::from(step) / 64.0;
            Vertex::new(cx + RADIUS * angle.cos(), cy + RADIUS * angle.sin())
        })
        .collect();
    lines(LineShape::Loop, RING, Some(2.0), &ring).map_err(|err| err.to_string())?;

    // Tick marks every 20 knots, along the 270-degree sweep.
    for tick in 0..=10_u8 {
        let angle =
            needle_angle(f32::from(tick) * 20.0).to_radians() + core::f32::consts::FRAC_PI_2;
        let (outer, inner) = (RADIUS, RADIUS - 12.0);
        let ends = [
            Vertex::new(cx + inner * angle.cos(), cy + inner * angle.sin()),
            Vertex::new(cx + outer * angle.cos(), cy + outer * angle.sin()),
        ];
        lines(LineShape::Segments, RING, Some(2.0), &ends).map_err(|err| err.to_string())?;
    }

    // The needle is drawn pointing straight up, then the rotation turns it. The rotation belongs
    // to this block's scope, so nothing drawn after the block is turned.
    {
        let turn = TransformScope::push();
        turn.rotate(cx, cy, needle_angle(knots.clamp(0.0, MAX_KNOTS)));
        let needle = [
            Vertex::new(cx - 4.0, cy),
            Vertex::new(cx + 4.0, cy),
            Vertex::new(cx, cy + RADIUS - 8.0),
        ];
        polygon(NEEDLE, &needle).map_err(|err| err.to_string())?;
    }

    // The readout. `draw_string` positions by its baseline; `Center` puts x in the middle.
    let reading = if use_kph {
        format!("{:.0} km/h", knots * KNOTS_TO_KPH)
    } else {
        format!("{knots:.0} kt")
    };
    font.draw_string(
        Color::WHITE,
        24.0,
        cx,
        cy - 50.0,
        &reading,
        Justification::Center,
    )
    .map_err(|err| err.to_string())?;

    // The button. A scissor, intersected with the window's, clips the label to the button.
    let button = Rect::new(60, 50, 180, 14);
    let held = TouchZone::new(TouchAction::Identifier(UNITS_BUTTON), button)
        .accumulate()
        .map_err(|err| err.to_string())?;
    let (left, top, right, bottom) = (
        px(button.left),
        px(button.top),
        px(button.right),
        px(button.bottom),
    );
    let colour = if held { BUTTON_HELD } else { BUTTON };
    polygon(
        colour,
        &[
            Vertex::new(left, bottom),
            Vertex::new(right, bottom),
            Vertex::new(right, top),
            Vertex::new(left, top),
        ],
    )
    .map_err(|err| err.to_string())?;
    let _clip = ScissorScope::push_intersect(button).map_err(|err| err.to_string())?;
    let label = if use_kph { "Show knots" } else { "Show km/h" };
    font.draw_string(
        Color::WHITE,
        14.0,
        f32::midpoint(left, right),
        bottom + 6.0,
        label,
        Justification::Center,
    )
    .map_err(|err| err.to_string())?;
    Ok(())
}

/// A pixel count as a float. Window sizes are small, so the fallback never applies.
fn px(value: i32) -> f32 {
    f32::from(i16::try_from(value).unwrap_or(0))
}

/// The needle's counterclockwise rotation from straight up, in degrees, for a speed in knots. Zero
/// sits at the lower left and the needle sweeps clockwise through 270 degrees.
fn needle_angle(knots: f32) -> f32 {
    135.0 - 270.0 * (knots / MAX_KNOTS)
}

impl Plugin for PanelGraphicsExample {
    fn plugin_start(&mut self) {
        match Self::create_window() {
            Ok(window) => self.window = Some(window),
            Err(err) => log!("ex12_panel_graphics: could not create the window: {err}\n"),
        }
    }

    fn plugin_stop(&mut self) {
        self.window = None;
    }

    fn plugin_enable(&mut self) {}

    fn plugin_disable(&mut self) {}

    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
