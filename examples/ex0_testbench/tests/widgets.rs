//! Tests for the widget wrappers (`xplmwrap_widgets`, `xplmwrap_standard_widgets`,
//! `xplmwrap_widget_utils`).
//!
//! Every window is created **hidden**, except in `visibility_follows_show_and_hide`, which shows
//! one for a moment. Clicks and typing can't be simulated, so events are tested by sending the
//! standard widgets' own messages, as the widget library would; real clicks are in `ex19_widgets`'
//! in-sim checklist.
//!
//! Expected in `Log.txt`: one `panic in widget message callback` line, from
//! `panicking_widget_closure_is_caught`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("widgets":
        window_and_children_are_created,
        dropping_the_window_destroys_its_children,
        descriptor_round_trips,
        descriptor_with_nul_is_refused,
        text_field_keeps_its_text_with_a_limit,
        geometry_round_trips,
        move_by_moves_the_widget,
        properties_round_trip,
        enabled_round_trips,
        visibility_follows_show_and_hide,
        class_properties_round_trip,
        place_within_moves_a_child,
        a_root_cannot_be_placed,
        user_message_reaches_the_closure,
        push_button_event_reaches_the_window,
        check_box_event_carries_its_state,
        panicking_widget_closure_is_caught,
        closure_can_drop_its_own_window,
        children_keep_their_place_when_the_window_moves,
        children_keep_their_place_from_the_bottom_left,
        underlying_window_exists_with_native_widget_windows,
    )
}

/// Where the hidden test windows are: on screen near the bottom left, should one show.
const WINDOW: Rect = Rect::new(50, 350, 350, 50);

/// A hidden main window for a test; dropped (destroyed) when the test ends.
fn hidden_window() -> Result<Widget, String> {
    MainWindow::new("xplm-oxide test bench", WINDOW)
        .hidden()
        .create()
        .map_err(|err| format!("could not create a window: {err}"))
}

/// A rectangle inside `WINDOW`, `offset` boxels down from its top.
const fn row(offset: i32) -> Rect {
    Rect::new(
        60,
        330_i32.saturating_sub(offset),
        340,
        310_i32.saturating_sub(offset),
    )
}

/// `xpMsg_PushButtonPressed`, from `XPStandardWidgets.h`.
const PUSH_BUTTON_PRESSED: i32 = 1300;
/// `xpMsg_ButtonStateChanged`, from `XPStandardWidgets.h`.
const BUTTON_STATE_CHANGED: i32 = 1301;

/// A widget's ID as a message parameter, as the standard widgets send it.
fn id_param(widget: &WidgetRef) -> isize {
    widget.as_raw().expose_provenance().cast_signed()
}

fn window_and_children_are_created() -> TestResult {
    let window = hidden_window()?;
    let caption = check_ok!(Caption::new("caption", row(0)).create(&window));
    let button = check_ok!(Button::push("button", row(30)).create(&window));
    let field = check_ok!(TextField::new(row(60)).create(&window));
    check_eq!(check_ok!(window.children()), vec![caption, button, field]);
    check_eq!(check_ok!(caption.parent()), Some(window.handle()));
    check_eq!(check_ok!(field.root()), Some(window.handle()));
    check_eq!(check_ok!(window.parent()), None);
    Ok(())
}

fn dropping_the_window_destroys_its_children() -> TestResult {
    let window = hidden_window()?;
    let handle = window.handle();
    let button = check_ok!(Button::push("button", row(0)).create(&window));
    drop(window);
    check!(!handle.is_alive(), "the window's handle is still alive");
    check!(!button.is_alive(), "the child's handle is still alive");
    // Refused without calling X-Plane with a dead ID.
    check_eq!(button.descriptor(), Err(WidgetError::Destroyed));
    check_eq!(handle.show(), Err(WidgetError::Destroyed));
    Ok(())
}

fn descriptor_round_trips() -> TestResult {
    let window = hidden_window()?;
    check_eq!(check_ok!(window.descriptor()), "xplm-oxide test bench");
    let field = check_ok!(TextField::new(row(0)).text("first").create(&window));
    check_eq!(check_ok!(field.descriptor()), "first");
    check_ok!(field.set_descriptor("second, a little longer than the first"));
    check_eq!(
        check_ok!(field.descriptor()),
        "second, a little longer than the first"
    );
    check_ok!(field.set_descriptor(""));
    check_eq!(check_ok!(field.descriptor()), "");
    Ok(())
}

/// A text field's text survives a character limit (the builder sets it after the properties).
fn text_field_keeps_its_text_with_a_limit() -> TestResult {
    let window = hidden_window()?;
    let field = check_ok!(
        TextField::new(row(0))
            .text("short")
            .max_characters(10)
            .password(true)
            .create(&window)
    );
    check_eq!(check_ok!(field.descriptor()), "short");
    Ok(())
}

fn descriptor_with_nul_is_refused() -> TestResult {
    let window = hidden_window()?;
    check_eq!(window.set_descriptor("a\0b"), Err(WidgetError::ContainsNul));
    check_eq!(
        Caption::new("a\0b", row(0)).create(&window).err(),
        Some(WidgetError::ContainsNul)
    );
    Ok(())
}

fn geometry_round_trips() -> TestResult {
    let window = hidden_window()?;
    check_eq!(check_ok!(window.geometry()), WINDOW);
    let moved = Rect::new(70, 340, 330, 60);
    check_ok!(window.set_geometry(moved));
    check_eq!(check_ok!(window.geometry()), moved);
    Ok(())
}

fn move_by_moves_the_widget() -> TestResult {
    let window = hidden_window()?;
    let caption = check_ok!(Caption::new("caption", row(0)).create(&window));
    check_ok!(window.move_by(10, -20));
    check_eq!(check_ok!(window.geometry()), Rect::new(60, 330, 360, 30));
    // XPUMoveWidgetBy moves the children too.
    check_eq!(check_ok!(caption.geometry()), Rect::new(70, 310, 350, 290));
    Ok(())
}

fn properties_round_trip() -> TestResult {
    let window = hidden_window()?;
    let mine = WIDGET_PROPERTY_USER_START;
    check_eq!(check_ok!(window.property_raw(mine)), None);
    check_ok!(window.set_property_raw(mine, 42));
    check_eq!(check_ok!(window.property_raw(mine)), Some(42));
    check_ok!(window.set_property(WidgetProperty::Hilited, 1));
    check_eq!(check_ok!(window.property(WidgetProperty::Hilited)), Some(1));
    Ok(())
}

fn enabled_round_trips() -> TestResult {
    let window = hidden_window()?;
    let button = check_ok!(Button::push("button", row(0)).create(&window));
    check!(check_ok!(button.is_enabled()), "a new button isn't enabled");
    check_ok!(button.set_enabled(false));
    check!(
        !check_ok!(button.is_enabled()),
        "set_enabled(false) didn't stick"
    );
    check_ok!(button.set_enabled(true));
    check!(
        check_ok!(button.is_enabled()),
        "set_enabled(true) didn't stick"
    );
    Ok(())
}

/// Shows a window for a moment.
fn visibility_follows_show_and_hide() -> TestResult {
    let window = hidden_window()?;
    let caption = check_ok!(Caption::new("caption", row(0)).create(&window));
    check!(
        !check_ok!(window.is_visible()),
        "a hidden window is visible"
    );
    check!(
        !check_ok!(caption.is_visible()),
        "a child of a hidden window is visible"
    );
    check_ok!(window.show());
    let shown = (
        check_ok!(window.is_visible()),
        check_ok!(caption.is_visible()),
    );
    check_ok!(window.hide());
    check_eq!(shown, (true, true));
    check!(!check_ok!(window.is_visible()), "hide didn't hide it");
    Ok(())
}

fn class_properties_round_trip() -> TestResult {
    let window = hidden_window()?;
    let check_box = check_ok!(
        Button::check_box("check", row(0))
            .checked(true)
            .create(&window)
    );
    check!(
        check_ok!(check_box.is_checked()),
        "checked(true) didn't stick"
    );
    check_ok!(check_box.set_checked(false));
    check!(
        !check_ok!(check_box.is_checked()),
        "set_checked(false) didn't stick"
    );

    let slider = check_ok!(
        ScrollBar::new(row(30), 0, 100)
            .slider()
            .position(25)
            .create(&window)
    );
    check_eq!(check_ok!(slider.scroll_range()), (0, 100));
    check_eq!(check_ok!(slider.scroll_position()), 25);
    check_ok!(slider.set_scroll_position(75));
    check_eq!(check_ok!(slider.scroll_position()), 75);

    let progress = check_ok!(ProgressBar::new(row(60), 0, 10).position(3).create(&window));
    check_eq!(check_ok!(progress.progress_range()), (0, 10));
    check_eq!(check_ok!(progress.progress_position()), 3);

    let field = check_ok!(TextField::new(row(90)).text("hello world").create(&window));
    check_ok!(field.set_text_selection(0, 5));
    check_eq!(check_ok!(field.text_selection()), (0, 5));
    Ok(())
}

fn place_within_moves_a_child() -> TestResult {
    let window = hidden_window()?;
    let left = check_ok!(SubWindow::new(row(0)).create(&window));
    let right = check_ok!(SubWindow::new(row(60)).create(&window));
    let caption = check_ok!(Caption::new("caption", row(0)).create(&left));
    check_ok!(caption.place_within(Some(right)));
    check_eq!(check_ok!(caption.parent()), Some(right));
    check_eq!(check_ok!(left.children()), Vec::<WidgetRef>::new());
    check_ok!(caption.place_within(None));
    check_eq!(check_ok!(caption.parent()), None);
    // Out of every tree, so not destroyed with the window: put it back before the window goes.
    check_ok!(caption.place_within(Some(left)));
    Ok(())
}

fn a_root_cannot_be_placed() -> TestResult {
    let window = hidden_window()?;
    let other = hidden_window()?;
    check_eq!(
        window.place_within(Some(other.handle())),
        Err(WidgetError::IsRoot)
    );
    Ok(())
}

fn user_message_reaches_the_closure() -> TestResult {
    let window = hidden_window()?;
    let seen = Rc::new(Cell::new(None));
    let record = Rc::clone(&seen);
    check_ok!(window.on_message(move |_, raw| {
        if raw.message == WIDGET_MESSAGE_USER_START {
            record.set(Some((raw.param1, raw.param2)));
            MessageHandled::Handled
        } else {
            MessageHandled::NotHandled
        }
    }));
    let message = RawWidgetMessage {
        message: WIDGET_MESSAGE_USER_START,
        param1: 7,
        param2: -3,
    };
    check_eq!(
        check_ok!(window.send_message(message, DispatchMode::Direct)),
        MessageHandled::Handled
    );
    check_eq!(seen.get(), Some((7, -3)));
    // A message nothing handles comes back as not handled.
    let other = RawWidgetMessage {
        message: WIDGET_MESSAGE_USER_START.saturating_add(1),
        ..message
    };
    check_eq!(
        check_ok!(window.send_message(other, DispatchMode::Direct)),
        MessageHandled::NotHandled
    );
    Ok(())
}

/// Records the window's events.
fn record_events(window: &Widget) -> Result<Rc<RefCell<Vec<WidgetEvent>>>, String> {
    let events = Rc::new(RefCell::new(Vec::new()));
    let record = Rc::clone(&events);
    check_ok!(window.on_event(move |event, _| {
        if matches!(event, WidgetEvent::Other(_)) {
            return MessageHandled::NotHandled;
        }
        record.borrow_mut().push(event);
        MessageHandled::Handled
    }));
    Ok(events)
}

fn push_button_event_reaches_the_window() -> TestResult {
    let window = hidden_window()?;
    let button = check_ok!(Button::push("button", row(0)).create(&window));
    let events = record_events(&window)?;
    // As the button does when clicked: to itself, then up to its parents.
    let pressed = RawWidgetMessage {
        message: PUSH_BUTTON_PRESSED,
        param1: id_param(&button),
        param2: 0,
    };
    check_eq!(
        check_ok!(button.send_message(pressed, DispatchMode::UpChain)),
        MessageHandled::Handled
    );
    check_eq!(
        events.borrow().clone(),
        vec![WidgetEvent::PushButtonPressed { button }]
    );
    Ok(())
}

fn check_box_event_carries_its_state() -> TestResult {
    let window = hidden_window()?;
    let check_box = check_ok!(Button::check_box("check", row(0)).create(&window));
    let events = record_events(&window)?;
    let changed = RawWidgetMessage {
        message: BUTTON_STATE_CHANGED,
        param1: id_param(&check_box),
        param2: 1,
    };
    let _ = check_ok!(check_box.send_message(changed, DispatchMode::UpChain));
    check_eq!(
        events.borrow().clone(),
        vec![WidgetEvent::ButtonStateChanged {
            button: check_box,
            checked: true
        }]
    );
    Ok(())
}

// The point of this test is a panic inside a widget closure; the library catches it.
#[expect(
    clippy::panic_in_result_fn,
    reason = "the test checks a panicking widget closure is caught"
)]
fn panicking_widget_closure_is_caught() -> TestResult {
    // One "panic in widget message callback" line in Log.txt is expected.
    let window = hidden_window()?;
    let calls = Rc::new(Cell::new(0_u32));
    let record = Rc::clone(&calls);
    check_ok!(window.on_message(move |_, raw| {
        if raw.message != WIDGET_MESSAGE_USER_START {
            return MessageHandled::NotHandled;
        }
        record.set(record.get().saturating_add(1));
        assert!(record.get() != 1, "expected panic from a widget closure");
        MessageHandled::Handled
    }));
    let message = RawWidgetMessage {
        message: WIDGET_MESSAGE_USER_START,
        param1: 0,
        param2: 0,
    };
    // The panic is caught, and the message reported as not handled.
    check_eq!(
        check_ok!(window.send_message(message, DispatchMode::Direct)),
        MessageHandled::NotHandled
    );
    // The closure still works afterwards.
    check_eq!(
        check_ok!(window.send_message(message, DispatchMode::Direct)),
        MessageHandled::Handled
    );
    check_eq!(calls.get(), 2);
    Ok(())
}

/// A "Close" handler that drops its own window: the window is destroyed from inside its own
/// callback, while X-Plane is still dispatching to it.
fn closure_can_drop_its_own_window() -> TestResult {
    let slot: Rc<RefCell<Option<Widget>>> = Rc::new(RefCell::new(Some(hidden_window()?)));
    let Some(handle) = slot.borrow().as_ref().map(Widget::handle) else {
        return Err("no window".to_owned());
    };
    let button = check_ok!(Button::push("close", row(0)).create(&handle));
    let closure_slot = Rc::clone(&slot);
    check_ok!(handle.on_event(move |event, _| {
        if let WidgetEvent::PushButtonPressed { .. } = event {
            let window = closure_slot.borrow_mut().take();
            drop(window);
            return MessageHandled::Handled;
        }
        MessageHandled::NotHandled
    }));
    let pressed = RawWidgetMessage {
        message: PUSH_BUTTON_PRESSED,
        param1: id_param(&button),
        param2: 0,
    };
    let _ = check_ok!(button.send_message(pressed, DispatchMode::UpChain));
    check!(
        slot.borrow().is_none(),
        "the closure didn't drop the window"
    );
    check!(!handle.is_alive(), "the window is still alive");
    check!(!button.is_alive(), "its button is still alive");
    Ok(())
}

/// `keep_children_in_place` (`XPUFixedLayout`): when the window moves, its children move with
/// it. (Its height doesn't change here; see the next test for which corner they keep to.)
fn children_keep_their_place_when_the_window_moves() -> TestResult {
    let window = hidden_window()?;
    check_ok!(window.keep_children_in_place());
    let caption = check_ok!(Caption::new("caption", row(0)).create(&window));
    // 10 right and 20 down, and wider.
    check_ok!(window.set_geometry(Rect::new(60, 330, 400, 30)));
    check_eq!(check_ok!(caption.geometry()), Rect::new(70, 310, 350, 290));
    Ok(())
}

/// `keep_children_in_place` (`XPUFixedLayout`) keeps the children's place relative to the
/// window's bottom left, not its top left: growing the window upwards leaves them where they were.
/// (Seen in `ex19` in-sim run 1, plan 20; the header doesn't say which corner.)
fn children_keep_their_place_from_the_bottom_left() -> TestResult {
    let window = hidden_window()?;
    check_ok!(window.keep_children_in_place());
    let caption = check_ok!(Caption::new("caption", row(0)).create(&window));
    // The same bottom left, 100 taller.
    check_ok!(window.set_geometry(Rect::new(
        WINDOW.left,
        WINDOW.top.saturating_add(100),
        WINDOW.right,
        WINDOW.bottom
    )));
    check_eq!(check_ok!(caption.geometry()), row(0));
    Ok(())
}

/// Turns `XPLM_USE_NATIVE_WIDGET_WINDOWS` off again however the test ends.
struct NativeWidgetWindows {
    was_enabled: bool,
}

impl Drop for NativeWidgetWindows {
    fn drop(&mut self) {
        let _ = XPLMFeature::UseNativeWidgetWindows.set_enabled(self.was_enabled);
    }
}

fn underlying_window_exists_with_native_widget_windows() -> TestResult {
    let feature = XPLMFeature::UseNativeWidgetWindows;
    let _restore = NativeWidgetWindows {
        was_enabled: check_ok!(feature.is_enabled()),
    };
    check_ok!(feature.set_enabled(true));
    let window = hidden_window()?;
    let Some(native) = check_ok!(window.underlying_window()) else {
        return Err("no underlying window with native widget windows on".to_owned());
    };
    log!(
        "[testbench] widget window's native window: {:?}\n",
        native.geometry()
    );
    Ok(())
}
