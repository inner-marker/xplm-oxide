//! Tests for `xplmwrap_display`.

use std::cell::Cell;
use std::rc::Rc;
use std::task::Poll;

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("display":
        screen_bounds_are_not_empty,
        mouse_location_is_reported,
        modifier_keys_have_no_event_bits,
        window_create_destroy,
        window_geometry_round_trips,
        window_visibility_toggles,
        window_title_rejects_nul,
        window_draw_callback_runs async(3),
    )
}

fn screen_bounds_are_not_empty() -> TestResult {
    let bounds = get_screen_bounds_global();
    check!(!bounds.is_empty(), "screen bounds are empty: {bounds:?}");
    Ok(())
}

fn mouse_location_is_reported() -> TestResult {
    // The mouse can be anywhere, even outside X-Plane's desktop (e.g. on a monitor without an
    // X-Plane window), so only check the call returns a position X-Plane could represent.
    let (x, y) = get_mouse_location_global();
    check!(
        x.checked_abs().is_some() && y.checked_abs().is_some(),
        "implausible mouse location {x}, {y}"
    );
    Ok(())
}

fn modifier_keys_have_no_event_bits() -> TestResult {
    // The SDK only ever reports modifiers here; UP and DOWN belong to key events.
    let keys = get_modifier_keys();
    check!(
        !keys.intersects(KeyFlags::UP | KeyFlags::DOWN),
        "modifier keys include event bits: {keys:?}"
    );
    Ok(())
}

/// A small rectangle near the top-left of the screen, `offset` boxels in from the corner.
fn test_rect(offset: i32) -> Rect {
    let screen = get_screen_bounds_global();
    let left = screen.left.saturating_add(offset);
    let top = screen.top.saturating_sub(offset);
    Rect::new(left, top, left.saturating_add(200), top.saturating_sub(100))
}

/// Options for a test window: undecorated, so X-Plane doesn't adjust the geometry for a frame.
fn test_options(visible: bool) -> WindowOptions {
    WindowOptions {
        visible,
        decoration: WindowDecoration::None,
        ..WindowOptions::new("xplm-oxide test bench window", test_rect(100))
    }
}

fn window_create_destroy() -> TestResult {
    let window = check_ok!(Window::create(
        &test_options(false),
        WindowCallbacks::new(|_| {})
    ));
    check!(!window.as_raw().is_null(), "window has a null ID");
    drop(window); // destroys the window
    Ok(())
}

fn window_geometry_round_trips() -> TestResult {
    let window = check_ok!(Window::create(
        &test_options(false),
        WindowCallbacks::new(|_| {})
    ));
    check_eq!(window.geometry(), test_rect(100));
    let moved = test_rect(150);
    window.set_geometry(moved);
    check_eq!(window.geometry(), moved);
    Ok(())
}

fn window_visibility_toggles() -> TestResult {
    let window = check_ok!(Window::create(
        &test_options(false),
        WindowCallbacks::new(|_| {})
    ));
    check!(!window.is_visible(), "window created hidden is visible");
    window.set_visible(true);
    check!(
        window.is_visible(),
        "window is hidden after set_visible(true)"
    );
    window.set_visible(false);
    check!(
        !window.is_visible(),
        "window is visible after set_visible(false)"
    );
    Ok(())
}

fn window_title_rejects_nul() -> TestResult {
    let options = WindowOptions {
        title: "bad\0title".to_owned(),
        ..test_options(false)
    };
    check!(
        matches!(
            Window::create(&options, WindowCallbacks::new(|_| {})),
            Err(WindowError::TitleContainsNul)
        ),
        "a title with a NUL byte was accepted by Window::create"
    );
    let window = check_ok!(Window::create(
        &test_options(false),
        WindowCallbacks::new(|_| {})
    ));
    check_eq!(
        window.set_title("bad\0title"),
        Err(WindowError::TitleContainsNul)
    );
    check_ok!(window.set_title("renamed"));
    Ok(())
}

/// Shows a small window and waits for X-Plane to call its draw callback.
struct DrawCallbackRuns {
    /// Dropping the window destroys it when the test ends.
    _window: Window,
    drawn: Rc<Cell<bool>>,
}

fn window_draw_callback_runs() -> Result<Box<dyn AsyncTest>, String> {
    let drawn = Rc::new(Cell::new(false));
    let draw_flag = Rc::clone(&drawn);
    let window = check_ok!(Window::create(
        &test_options(true),
        WindowCallbacks::new(move |_| draw_flag.set(true))
    ));
    Ok(Box::new(DrawCallbackRuns {
        _window: window,
        drawn,
    }))
}

impl AsyncTest for DrawCallbackRuns {
    fn poll(&mut self) -> Poll<TestResult> {
        if self.drawn.get() {
            Poll::Ready(Ok(()))
        } else {
            Poll::Pending
        }
    }

    fn progress(&self) -> Option<String> {
        Some("the draw callback hasn't been called".to_owned())
    }
}
