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
        screen_size_is_positive,
        monitors_global_are_inside_the_screen_bounds,
        monitors_os_are_listed,
        modifier_keys_have_no_event_bits,
        window_create_destroy,
        window_geometry_round_trips,
        window_visibility_toggles,
        window_title_rejects_nul,
        window_draw_callback_runs async(3),
        new_window_is_not_popped_out_or_in_vr,
        geometry_os_of_a_floating_window_is_none,
        set_geometry_os_refuses_a_floating_window,
        vr_size_refuses_a_window_outside_vr,
        window_pops_out_and_back async(5),
        gravity_and_resizing_limits_are_accepted,
        invalid_gravity_and_limits_are_refused,
        hot_key_registers_and_is_listed,
        invalid_hot_key_descriptions_are_refused,
        key_sniffer_registers_and_unregisters,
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

fn screen_size_is_positive() -> TestResult {
    let (width, height) = get_screen_size();
    check!(width > 0 && height > 0, "screen size {width} x {height}");
    Ok(())
}

fn monitors_global_are_inside_the_screen_bounds() -> TestResult {
    // Empty when X-Plane runs in a window (only full-screen monitors are listed), which passes.
    let screen = get_screen_bounds_global();
    let monitors = monitors_global();
    log!(
        "display: {} full-screen monitor(s) in boxels: {monitors:?}\n",
        monitors.len()
    );
    for monitor in &monitors {
        let bounds = monitor.bounds;
        let inside = screen.contains(bounds.left, bounds.top)
            && screen.contains(bounds.right, bounds.bottom);
        check!(
            inside && !bounds.is_empty(),
            "monitor {monitor:?} is empty or outside the global desktop {screen:?}"
        );
    }
    Ok(())
}

fn monitors_os_are_listed() -> TestResult {
    // X-Plane is on at least one monitor, and every full-screen monitor has the same index in
    // both lists (the header says the indexes match).
    let os = monitors_os();
    log!("display: {} monitor(s) in OS pixels: {os:?}\n", os.len());
    check!(!os.is_empty(), "no monitors listed");
    for monitor in &os {
        check!(!monitor.bounds.is_empty(), "monitor {monitor:?} is empty");
    }
    for global in monitors_global() {
        check!(
            os.iter().any(|monitor| monitor.index == global.index),
            "full-screen monitor {} isn't in the OS list {os:?}",
            global.index
        );
    }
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

/// A hidden test window with no callbacks but a draw callback that does nothing.
fn plain_window(visible: bool) -> Result<Window, String> {
    Window::create(&test_options(visible), WindowCallbacks::new(|_| {}))
        .map_err(|err| format!("could not create the test window: {err}"))
}

fn new_window_is_not_popped_out_or_in_vr() -> TestResult {
    let window = plain_window(false)?;
    check!(
        !window.is_popped_out(),
        "a new floating window says it's popped out"
    );
    check!(!window.is_in_vr(), "a new floating window says it's in VR");
    Ok(())
}

fn geometry_os_of_a_floating_window_is_none() -> TestResult {
    let window = plain_window(false)?;
    check_eq!(window.geometry_os(), None);
    Ok(())
}

fn set_geometry_os_refuses_a_floating_window() -> TestResult {
    let window = plain_window(false)?;
    check_eq!(
        window.set_geometry_os(Rect::new(100, 300, 300, 100)),
        Err(WindowError::NotPoppedOut)
    );
    // The refused call must not have moved the window.
    check_eq!(window.geometry(), test_rect(100));
    Ok(())
}

fn vr_size_refuses_a_window_outside_vr() -> TestResult {
    let window = plain_window(false)?;
    check_eq!(window.vr_size(), None);
    check_eq!(window.set_vr_size(400, 300), Err(WindowError::NotInVr));
    Ok(())
}

/// Where [`WindowPopsOutAndBack`] has got to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PopOutStage {
    /// Waiting for the window to report it's popped out.
    PoppingOut,
    /// Popped out and checked; waiting for it to come back into X-Plane's window.
    ComingBack,
}

/// Pops a visible window out into its own OS window, checks the OS geometry, and puts it back.
/// X-Plane may only pop the window out when it next draws, so each step waits for a frame.
struct WindowPopsOutAndBack {
    window: Window,
    stage: PopOutStage,
}

fn window_pops_out_and_back() -> Result<Box<dyn AsyncTest>, String> {
    let window = plain_window(true)?;
    window.set_positioning_mode(WindowPositioningMode::PopOut, None);
    Ok(Box::new(WindowPopsOutAndBack {
        window,
        stage: PopOutStage::PoppingOut,
    }))
}

impl WindowPopsOutAndBack {
    /// The window is popped out: check its OS geometry and send it back.
    fn check_popped_out(&mut self) -> TestResult {
        let Some(rect) = self.window.geometry_os() else {
            return Err("a popped-out window has no OS geometry".to_owned());
        };
        check!(
            !rect.is_empty(),
            "a popped-out window's OS geometry is empty: {rect:?}"
        );
        check_eq!(self.window.set_geometry_os(rect), Ok(()));
        log!("display: popped-out window at {rect:?} (OS pixels)\n");
        self.window
            .set_positioning_mode(WindowPositioningMode::Free, None);
        self.stage = PopOutStage::ComingBack;
        Ok(())
    }
}

impl AsyncTest for WindowPopsOutAndBack {
    fn poll(&mut self) -> Poll<TestResult> {
        match self.stage {
            PopOutStage::PoppingOut if self.window.is_popped_out() => match self.check_popped_out()
            {
                Ok(()) => Poll::Pending,
                Err(err) => Poll::Ready(Err(err)),
            },
            PopOutStage::ComingBack if !self.window.is_popped_out() => Poll::Ready(Ok(())),
            PopOutStage::PoppingOut | PopOutStage::ComingBack => Poll::Pending,
        }
    }

    fn progress(&self) -> Option<String> {
        Some(match self.stage {
            PopOutStage::PoppingOut => "the window hasn't popped out".to_owned(),
            PopOutStage::ComingBack => "the window hasn't come back from popped out".to_owned(),
        })
    }
}

fn gravity_and_resizing_limits_are_accepted() -> TestResult {
    // X-Plane has no getters for these, so this only checks the calls are accepted; their effect
    // is in the in-sim checklist.
    let window = plain_window(false)?;
    for gravity in [
        WindowGravity::TOP_LEFT,
        WindowGravity::TOP_RIGHT,
        WindowGravity::CENTRED,
        WindowGravity::TOP_FULL_WIDTH,
        WindowGravity::new(-1.0, 2.0, 0.5, 0.5), // clamped
    ] {
        check_eq!(window.set_gravity(gravity), Ok(()));
    }
    check_eq!(window.set_resizing_limits((100, 50), (800, 600)), Ok(()));
    // Setting limits mustn't move the window.
    check_eq!(window.geometry(), test_rect(100));
    Ok(())
}

fn invalid_gravity_and_limits_are_refused() -> TestResult {
    let window = plain_window(false)?;
    check_eq!(
        window.set_gravity(WindowGravity::new(f32::NAN, 1.0, 0.0, 1.0)),
        Err(WindowError::InvalidGravity)
    );
    check_eq!(
        window.set_resizing_limits((900, 50), (800, 600)),
        Err(WindowError::InvalidLimits)
    );
    check_eq!(
        window.set_resizing_limits((-1, 50), (800, 600)),
        Err(WindowError::InvalidLimits)
    );
    Ok(())
}

/// Every modifier at once, so the test hot key is unlikely to clash with a real one.
fn all_modifiers() -> KeyFlags {
    KeyFlags::SHIFT | KeyFlags::OPTION | KeyFlags::CONTROL
}

fn hot_key_registers_and_is_listed() -> TestResult {
    let description = "xplm-oxide test bench: test hot key";
    let hot_key = check_ok!(HotKey::register(
        VirtualKey::F12,
        all_modifiers(),
        description,
        || {}
    ));
    let handle = *hot_key;
    check!(
        all_hot_keys().contains(&handle),
        "the new hot key isn't in all_hot_keys()"
    );

    let info = check_ok!(hot_key.info());
    check_eq!(info.virtual_key, Some(VirtualKey::F12));
    check_eq!(info.flags, all_modifiers());
    check_eq!(info.description.as_str(), description);
    check_eq!(info.plugin, get_plugin_id());

    check_ok!(hot_key.set_combination(VirtualKey::F11, all_modifiers()));
    check_eq!(check_ok!(hot_key.info()).virtual_key, Some(VirtualKey::F11));

    drop(hot_key); // unregisters it
    check!(
        !handle.is_registered(),
        "the hot key is still registered after drop"
    );
    check_eq!(handle.info(), Err(KeyError::HotKeyGone));
    check_eq!(
        handle.set_combination(VirtualKey::F12, all_modifiers()),
        Err(KeyError::HotKeyGone)
    );
    Ok(())
}

fn invalid_hot_key_descriptions_are_refused() -> TestResult {
    let register = |description: &str| {
        HotKey::register(VirtualKey::F12, all_modifiers(), description, || {}).map(|_| ())
    };
    check_eq!(
        register("bad\0description"),
        Err(KeyError::DescriptionContainsNul)
    );
    check_eq!(
        register(&"x".repeat(512)),
        Err(KeyError::DescriptionTooLong)
    );
    Ok(())
}

fn key_sniffer_registers_and_unregisters() -> TestResult {
    // X-Plane can't be made to type a key from a test, so the callback is checked in-sim
    // (`ex21_windows`). This checks both orders register, and that dropping unregisters cleanly.
    for order in [SniffOrder::AfterWindows, SniffOrder::BeforeWindows] {
        let sniffer = check_ok!(KeySniffer::register(order, |_| SniffResult::PassOn));
        drop(sniffer);
    }
    Ok(())
}
