//! The test bench's results window, drawn with Panel Graphics.
//!
//! **Plugins → XPLM Oxide Test Bench → Show/hide results window** toggles it. It shows the pass,
//! fail and queued counts, the async test in progress, and one row per finished test, with failure
//! messages under failed rows. It updates live during a run and scrolls with the mouse wheel.
//!
//! Like the runner, the window lives in a `thread_local` rather than in the plugin struct, so the
//! menu handler can toggle it without borrowing the plugin (see `harness.rs`).
//!
//! Panel coordinates in a window's draw callback are global desktop boxels, so `draw` starts with
//! `TransformScope::window_local`: layout is then window-local, with the origin at the window's
//! bottom-left and Y growing upward. All layout maths is in whole pixels (`i32`), converted to
//! `f32` only for drawing.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use xplm_oxide::prelude::*;

use crate::harness::{self, ResultsView, Status};

const FONT_SIZE: f32 = 14.0;
const SMALL_FONT_SIZE: f32 = 12.0;
/// Space around the edges, in pixels.
const PAD: i32 = 8;
/// Height of a row of `FONT_SIZE` text.
const LINE: i32 = 18;
/// Height of a line of `SMALL_FONT_SIZE` text (failure messages).
const SMALL_LINE: i32 = 16;
/// Distance from the top of a line down to its text baseline.
const BASELINE: i32 = 14;
/// Height of the header: padding, two lines, padding.
const HEADER: i32 = 52;
/// Size of a row's pass/fail marker square.
const MARKER: i32 = 10;
/// Where row text starts, right of the marker.
const TEXT_X: i32 = 24;
/// The smallest space between a test's name and its duration; closer, the duration is left out.
const DURATION_GAP: f32 = 12.0;

const BACKGROUND: Color = Color::from_rgba8(20, 24, 28, 235);
const TEXT: Color = Color::WHITE;
const DIM_TEXT: Color = Color::from_rgba8(170, 170, 170, 255);
const PASS: Color = Color::from_rgba8(60, 200, 90, 255);
const FAIL: Color = Color::from_rgba8(230, 70, 60, 255);

thread_local! {
    static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) };
}

/// Create the window, hidden. Called from `plugin_start`.
pub fn create() {
    match build() {
        Ok(window) => WINDOW.set(Some(window)),
        Err(err) => log!("[testbench] could not create the results window: {err}\n"),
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
        None => log!("[testbench] the results window was not created; see the earlier log line\n"),
    });
}

/// State shared by the draw and wheel callbacks.
#[derive(Default)]
struct Scroll {
    /// How far the list is scrolled down, in pixels.
    offset: Cell<i32>,
    /// Height of the whole list, measured in the last draw.
    content: Cell<i32>,
    /// Height of the visible list area, measured in the last draw.
    visible: Cell<i32>,
}

impl Scroll {
    /// The largest useful offset.
    fn max_offset(&self) -> i32 {
        self.content.get().saturating_sub(self.visible.get()).max(0)
    }
}

/// Log a wheel event exactly as X-Plane sent it, with the modifier keys held, to find out what
/// reaches a plugin window (plan 30: Shift + wheel, sideways swipes). Temporary: removed in plan
/// 30's chunk 2.
fn log_wheel(wheel: MouseWheel) {
    let keys = get_modifier_keys();
    log!(
        "[testbench] wheel: wheel {}, clicks {}, shift {}, option {}\n",
        wheel.wheel,
        wheel.clicks,
        keys.contains(KeyFlags::SHIFT),
        keys.contains(KeyFlags::OPTION)
    );
}

fn build() -> Result<Window, String> {
    let font = load_font();
    let scroll = Rc::new(Scroll::default());

    let draw_scroll = Rc::clone(&scroll);
    let callbacks = WindowCallbacks::new(move |window| draw(window, font.as_ref(), &draw_scroll))
        .on_mouse_wheel(move |_, wheel| {
            log_wheel(wheel);
            if wheel.wheel != 0 {
                return false; // horizontal wheel: not used
            }
            // Positive clicks scroll up, towards the top of the list.
            let offset = scroll
                .offset
                .get()
                .saturating_sub(wheel.clicks.saturating_mul(LINE));
            scroll.offset.set(offset.clamp(0, scroll.max_offset()));
            true
        });

    let screen = get_screen_bounds_global();
    let left = screen.left.saturating_add(60);
    let top = screen.top.saturating_sub(120);
    let geometry = Rect::new(left, top, left.saturating_add(520), top.saturating_sub(420));
    let options = WindowOptions {
        visible: false,
        ..WindowOptions::new("XPLM Oxide Test Bench", geometry)
    };
    Window::create(&options, callbacks).map_err(|err| err.to_string())
}

/// `DejaVuSans.ttf` from X-Plane's `Resources/fonts`, or `None` (logged) if it can't be loaded;
/// windows then draw without text. Also used by the draw calls demo.
pub fn load_font() -> Option<Font> {
    let path = Path::new(&FilePathUtilities::new().get_system_path())
        .join("Resources")
        .join("fonts")
        .join("DejaVuSans.ttf");
    let loaded = Font::new(CharSet::Ascii).and_then(|mut font| font.add_face(&path).map(|()| font));
    match loaded {
        Ok(font) => Some(font),
        Err(err) => {
            log!("[testbench] font not loaded, drawing without text: {err}\n");
            None
        }
    }
}

/// One finished test, copied out of the runner for drawing.
struct Row {
    label: String,
    passed: bool,
    duration_ms: f64,
    message: Option<String>,
}

/// Everything the window shows, copied out of the runner.
struct Snapshot {
    rows: Vec<Row>,
    passed: usize,
    failed: usize,
    queued: usize,
    running: Option<String>,
}

fn snapshot(view: &ResultsView<'_>) -> Snapshot {
    let rows: Vec<Row> = view
        .outcomes
        .iter()
        .map(|outcome| {
            let message = match &outcome.status {
                Status::Pass => None,
                Status::Fail(message) => Some(message.clone()),
                Status::Panic(message) => Some(format!("PANIC: {message}")),
            };
            Row {
                label: format!("{}::{}", outcome.case.group, outcome.case.name),
                passed: message.is_none(),
                duration_ms: outcome.duration.as_secs_f64() * 1000.0,
                message,
            }
        })
        .collect();
    let passed = rows.iter().filter(|row| row.passed).count();
    Snapshot {
        failed: rows.len().saturating_sub(passed),
        passed,
        queued: view.queued,
        running: view
            .running
            .map(|case| format!("{}::{}", case.group, case.name)),
        rows,
    }
}

fn draw(window: WindowRef, font: Option<&Font>, scroll: &Scroll) {
    let geometry = window.geometry();
    let (Some(width), Some(height)) = (geometry.width(), geometry.height()) else {
        return;
    };
    let Some(snapshot) = harness::with_results(snapshot) else {
        return;
    };

    // Draw relative to the window's bottom-left corner; the scissor below is window-local too.
    let _local = TransformScope::window_local(window);
    // Everything is clipped to the window, so text on a narrow window stops at its edge.
    let Ok(_window_clip) = ScissorScope::push(Rect::new(0, height, width, 0)) else {
        return;
    };
    fill_rect(BACKGROUND, 0, height, width, 0);
    draw_header(font, &snapshot, width, height);

    // The list: everything below the header, clipped to that too, scrolled by `offset`.
    let list_top = height.saturating_sub(HEADER);
    scroll.visible.set(list_top);
    let Ok(_list_clip) = ScissorScope::push_intersect(Rect::new(0, list_top, width, 0)) else {
        return;
    };
    let mut top = list_top.saturating_add(scroll.offset.get());
    for row in &snapshot.rows {
        top = draw_row(font, row, top, width, list_top);
    }

    // Remember the list height for the wheel callback, and keep the offset valid if it shrank.
    scroll.content.set(
        list_top
            .saturating_add(scroll.offset.get())
            .saturating_sub(top),
    );
    scroll
        .offset
        .set(scroll.offset.get().min(scroll.max_offset()));
}

fn draw_header(font: Option<&Font>, snapshot: &Snapshot, width: i32, height: i32) {
    let first = height.saturating_sub(PAD);
    let second = first.saturating_sub(LINE);
    let counts = format!(
        "{} passed, {} failed, {} queued",
        snapshot.passed, snapshot.failed, snapshot.queued
    );
    let counts_color = if snapshot.failed == 0 { PASS } else { FAIL };
    text(
        font,
        counts_color,
        FONT_SIZE,
        PAD,
        first.saturating_sub(BASELINE),
        &counts,
        Justification::Left,
    );

    let status = match &snapshot.running {
        Some(running) => format!("Running {running}"),
        None if snapshot.queued > 0 => "Starting...".to_owned(),
        None if snapshot.rows.is_empty() => {
            "No results yet. Run the tests from the Plugins menu.".to_owned()
        }
        None => "Run finished.".to_owned(),
    };
    text(
        font,
        DIM_TEXT,
        FONT_SIZE,
        PAD,
        second.saturating_sub(BASELINE),
        &status,
        Justification::Left,
    );

    let rule = height.saturating_sub(HEADER).saturating_add(2);
    fill_rect(
        DIM_TEXT,
        PAD,
        rule,
        width.saturating_sub(PAD),
        rule.saturating_sub(1),
    );
}

/// Draw one row starting at `top` (and its failure message, if any). Returns the top of the next row.
fn draw_row(font: Option<&Font>, row: &Row, top: i32, width: i32, list_top: i32) -> i32 {
    let message_lines = row
        .message
        .as_deref()
        .map_or(0, |message| message.lines().count());
    let message_height =
        SMALL_LINE.saturating_mul(i32::try_from(message_lines).unwrap_or(i32::MAX));
    let next = top.saturating_sub(LINE).saturating_sub(message_height);

    // Skip rows entirely outside the visible list; the scissor would hide them anyway.
    if next > list_top || top < 0 {
        return next;
    }

    let marker_top = top.saturating_sub((LINE.saturating_sub(MARKER)) / 2);
    fill_rect(
        if row.passed { PASS } else { FAIL },
        PAD,
        marker_top,
        PAD.saturating_add(MARKER),
        marker_top.saturating_sub(MARKER),
    );
    let baseline = top.saturating_sub(BASELINE);
    text(
        font,
        TEXT,
        FONT_SIZE,
        TEXT_X,
        baseline,
        &row.label,
        Justification::Left,
    );
    let duration = format!("{:.2} ms", row.duration_ms);
    let duration_right = width.saturating_sub(PAD);
    if duration_fits(font, &row.label, &duration, duration_right) {
        text(
            font,
            DIM_TEXT,
            FONT_SIZE,
            duration_right,
            baseline,
            &duration,
            Justification::Right,
        );
    }

    if let Some(message) = &row.message {
        let mut line_top = top.saturating_sub(LINE);
        for line in message.lines() {
            text(
                font,
                FAIL,
                SMALL_FONT_SIZE,
                TEXT_X,
                line_top.saturating_sub(BASELINE.saturating_sub(1)),
                line,
                Justification::Left,
            );
            line_top = line_top.saturating_sub(SMALL_LINE);
        }
    }
    next
}

/// Whether a row's duration, right-aligned at `duration_right`, leaves at least `DURATION_GAP`
/// after its test's name; on a narrow window it would be drawn over the name. False without a font
/// (nothing is drawn then anyway) or if either can't be measured.
fn duration_fits(font: Option<&Font>, label: &str, duration: &str, duration_right: i32) -> bool {
    let Some(font) = font else {
        return false;
    };
    let (Ok(label_width), Ok(duration_width)) = (
        font.measure(FONT_SIZE, label),
        font.measure(FONT_SIZE, duration),
    ) else {
        return false;
    };
    px(TEXT_X) + label_width + DURATION_GAP <= px(duration_right) - duration_width
}

/// Draw `text` if there is a font. Drawing errors (a NUL byte in a message) are skipped.
fn text(
    font: Option<&Font>,
    color: Color,
    size: f32,
    x: i32,
    baseline: i32,
    text: &str,
    justification: Justification,
) {
    if let Some(font) = font {
        let _ = font.draw_string(color, size, px(x), px(baseline), text, justification);
    }
}

/// Fill the rectangle from `(left, top)` to `(right, bottom)`.
fn fill_rect(color: Color, left: i32, top: i32, right: i32, bottom: i32) {
    let corners = [
        Vertex::new(px(left), px(bottom)),
        Vertex::new(px(right), px(bottom)),
        Vertex::new(px(right), px(top)),
        Vertex::new(px(left), px(top)),
    ];
    let _ = polygon(color, &corners);
}

/// A layout position as a drawing coordinate. Window positions fit in `i16` many times over;
/// anything beyond is clamped (std has no lossless `i32` to `f32` conversion).
pub fn px(value: i32) -> f32 {
    let clamped = i16::try_from(value).unwrap_or(if value < 0 { i16::MIN } else { i16::MAX });
    f32::from(clamped)
}
