//! A "flight notes" dialog built from X-Plane's own widgets: the widget API.
//!
//! **Plugins → Widgets Example → Show flight notes** opens a window with one of each standard
//! widget: a text field for notes, a check box, two radio buttons, a slider that drives a progress
//! bar and a caption, a **Log notes** button that writes the form to `Log.txt`, and a **Pop out**
//! button that moves the window into its own operating-system window. The close box hides the
//! window; the menu shows it again. Steps are logged with the prefix `widgets:`.
//!
//! # What it shows
//!
//! - **Builders:** each widget is made with its class's builder (`MainWindow`, `Caption`,
//!   `TextField`, `Button`, `ScrollBar`, `ProgressBar`), inside the window.
//! - **Ownership:** the window is a [`Widget`], kept in the plugin struct; dropping it (when the
//!   plugin stops) destroys the window and every widget in it. The other widgets are
//!   [`WidgetRef`]s: cheap, copyable handles that check the widget still exists before each call.
//! - **Events:** the standard widgets report clicks by sending messages *up* the widget tree, so
//!   one [`WidgetRef::on_event`] closure on the window hears every control. It runs without the
//!   plugin struct (its state is the handles it captured), so X-Plane can call it at any time.
//! - **Radio buttons:** X-Plane turns a radio button on when it's clicked, but leaves the others
//!   on too; the closure turns them off.
//! - **Pop out:** with `XPLM_USE_NATIVE_WIDGET_WINDOWS` on (set in `plugin_start`, before any
//!   widget is made), a widget window is backed by a modern X-Plane window
//!   ([`WidgetRef::underlying_window`]), which can pop out or go into VR.
//!   [`WidgetRef::keep_children_in_place`] keeps the controls in place, from the window's bottom
//!   left, when the popped-out window is resized. Once it's been popped out and closed,
//!   **Show flight notes** brings it back inside X-Plane, at its first size, centred on the screen.
//! - **Keyboard focus:** clicking the window's background gives typing back to X-Plane
//!   ([`WidgetRef::defocus_keyboard_on_click`]), so the notes field stops taking keys.

use std::cell::Cell;
use std::rc::Rc;

use xplm_oxide::prelude::*;

// Where everything goes, in global desktop boxels (Y up). The window is 360 x 280, near the
// lower left of the screen; the controls are rows inside it, below its title bar.
const WINDOW: Rect = Rect::new(100, 620, 460, 340);
const NOTES_LABEL: Rect = Rect::new(110, 590, 170, 570);
const NOTES: Rect = Rect::new(175, 590, 450, 570);
const NIGHT: Rect = Rect::new(110, 560, 300, 540);
const VFR: Rect = Rect::new(110, 530, 200, 510);
const IFR: Rect = Rect::new(210, 530, 300, 510);
const FUEL_LABEL: Rect = Rect::new(110, 500, 170, 480);
const FUEL: Rect = Rect::new(175, 500, 390, 480);
const FUEL_VALUE: Rect = Rect::new(395, 500, 450, 480);
const FUEL_BAR: Rect = Rect::new(110, 470, 450, 455);
const LOG_BUTTON: Rect = Rect::new(110, 370, 220, 350);
const POP_OUT_BUTTON: Rect = Rect::new(230, 370, 340, 350);

/// The fuel slider's range and starting value, in percent.
const FUEL_MAX: i32 = 100;
const FUEL_START: i32 = 50;

/// The dialog's controls: copyable handles, captured by the window's event closure.
#[derive(Debug, Clone, Copy)]
struct Controls {
    notes: WidgetRef,
    night: WidgetRef,
    vfr: WidgetRef,
    ifr: WidgetRef,
    fuel: WidgetRef,
    fuel_value: WidgetRef,
    fuel_bar: WidgetRef,
    log_button: WidgetRef,
    pop_out_button: WidgetRef,
}

/// Build the dialog: the window (owned) and its controls. `popped_out` is set when the window is
/// popped out.
fn create_dialog(popped_out: Rc<Cell<bool>>) -> Result<(Widget, Controls), WidgetError> {
    let window = MainWindow::new("Flight notes", WINDOW)
        .close_box(true)
        .create()?;
    let _ = Caption::new("Notes:", NOTES_LABEL).create(&window)?;
    let notes = TextField::new(NOTES).max_characters(60).create(&window)?;
    let night = Button::check_box("Night flight", NIGHT).create(&window)?;
    let vfr = Button::radio("VFR", VFR).checked(true).create(&window)?;
    let ifr = Button::radio("IFR", IFR).create(&window)?;
    let _ = Caption::new("Fuel:", FUEL_LABEL).create(&window)?;
    let fuel = ScrollBar::new(FUEL, 0, FUEL_MAX)
        .slider()
        .position(FUEL_START)
        .page_amount(10)
        .create(&window)?;
    let fuel_value = Caption::new(&percent(FUEL_START), FUEL_VALUE).create(&window)?;
    let fuel_bar = ProgressBar::new(FUEL_BAR, 0, FUEL_MAX)
        .position(FUEL_START)
        .create(&window)?;
    let log_button = Button::push("Log notes", LOG_BUTTON).create(&window)?;
    let pop_out_button = Button::push("Pop out", POP_OUT_BUTTON).create(&window)?;

    // Clicking the background ends typing in the notes field; the click still reaches the window.
    window.defocus_keyboard_on_click(Some(false))?;
    // A popped-out window can be resized; keep the controls where they are, from its bottom left.
    window.keep_children_in_place()?;

    let controls = Controls {
        notes,
        night,
        vfr,
        ifr,
        fuel,
        fuel_value,
        fuel_bar,
        log_button,
        pop_out_button,
    };
    window.on_event(move |event, window| on_dialog_event(controls, &popped_out, event, window))?;
    Ok((window, controls))
}

fn percent(value: i32) -> String {
    format!("{value}%")
}

/// The window's event closure: every control's events arrive here.
fn on_dialog_event(
    controls: Controls,
    popped_out: &Cell<bool>,
    event: WidgetEvent,
    window: WidgetRef,
) -> MessageHandled {
    let result = match event {
        WidgetEvent::PushButtonPressed { button } if button == controls.log_button => {
            log_notes(controls)
        }
        WidgetEvent::PushButtonPressed { button } if button == controls.pop_out_button => {
            pop_out(window, popped_out)
        }
        // A radio button was turned on: turn its partner off.
        WidgetEvent::ButtonStateChanged {
            button,
            checked: true,
        } if button == controls.vfr || button == controls.ifr => {
            let other = if button == controls.vfr {
                controls.ifr
            } else {
                controls.vfr
            };
            other.set_checked(false)
        }
        WidgetEvent::ScrollBarMoved { scroll_bar } if scroll_bar == controls.fuel => {
            show_fuel(controls)
        }
        // The window stays open until it's hidden (or its `Widget` dropped).
        WidgetEvent::CloseButtonPushed => window.hide(),
        // Not ours to deal with: X-Plane's own handling carries on (drawing, typing, ...).
        WidgetEvent::PushButtonPressed { .. }
        | WidgetEvent::ButtonStateChanged { .. }
        | WidgetEvent::TextFieldChanged { .. }
        | WidgetEvent::ScrollBarMoved { .. }
        | WidgetEvent::Other(_) => return MessageHandled::NotHandled,
    };
    if let Err(err) = result {
        log!("widgets: {event:?} failed: {err}\n");
    }
    MessageHandled::Handled
}

/// Copy the slider's value to the caption and the progress bar.
fn show_fuel(controls: Controls) -> Result<(), WidgetError> {
    let fuel = controls.fuel.scroll_position()?;
    controls.fuel_value.set_descriptor(&percent(fuel))?;
    controls.fuel_bar.set_progress_position(fuel)
}

/// Write the form to `Log.txt`.
fn log_notes(controls: Controls) -> Result<(), WidgetError> {
    let rules = if controls.ifr.is_checked()? {
        "IFR"
    } else {
        "VFR"
    };
    log!(
        "widgets: notes {:?}, night flight {}, {rules}, fuel {}\n",
        controls.notes.descriptor()?,
        controls.night.is_checked()?,
        percent(controls.fuel.scroll_position()?)
    );
    Ok(())
}

/// Move the window into its own operating-system window.
fn pop_out(window: WidgetRef, popped_out: &Cell<bool>) -> Result<(), WidgetError> {
    match window.underlying_window()? {
        Some(native) => {
            native.set_positioning_mode(WindowPositioningMode::PopOut, None);
            popped_out.set(true);
            log!("widgets: popped out\n");
        }
        // Without native widget windows (see `plugin_start`) there's nothing to pop out.
        None => log!("widgets: no native window to pop out\n"),
    }
    Ok(())
}

/// Bring a window that was popped out back inside X-Plane, at its first size and centred on the
/// screen. (Left alone, X-Plane brings it back at the popped-out size, which can put its title
/// bar under the menu bar, where it can't be dragged.)
fn bring_back_inside(window: &Widget) -> Result<(), WidgetError> {
    if let Some(native) = window.underlying_window()? {
        native.set_positioning_mode(WindowPositioningMode::Free, None);
    }
    match centred(WINDOW, get_screen_bounds_global()) {
        Some(geometry) => window.set_geometry(geometry),
        // Only if the sizes overflow `i32`; the window keeps its place.
        None => Ok(()),
    }
}

/// A rectangle the size of `size`, centred in `screen` (Y up); `None` if the arithmetic overflows.
fn centred(size: Rect, screen: Rect) -> Option<Rect> {
    let width = size.width()?;
    let height = size.height()?;
    // Half the space left over on each side.
    let left = screen
        .left
        .checked_add(screen.width()?.checked_sub(width)?.checked_div(2)?)?;
    let top = screen
        .top
        .checked_sub(screen.height()?.checked_sub(height)?.checked_div(2)?)?;
    Some(Rect::new(
        left,
        top,
        left.checked_add(width)?,
        top.checked_sub(height)?,
    ))
}

/// The plugin's state.
#[xplm_plugin(
    name = "Widgets Example",
    signature = "com.innermarker.xplm-oxide.ex19_widgets",
    description = "A flight notes dialog built from X-Plane's widgets, demonstrating xplm-oxide.",
    new = WidgetsExample::new,
)]
pub struct WidgetsExample {
    /// The dialog, once it's been opened. Dropping the window destroys every widget in it.
    dialog: Option<(Widget, Controls)>,
    /// Set by the dialog's closure when the window is popped out; cleared when it's brought back.
    popped_out: Rc<Cell<bool>>,
    menu: Option<Menu>,
    show_item: Option<MenuItemIndex>,
}

impl WidgetsExample {
    fn new() -> Self {
        Self {
            dialog: None,
            popped_out: Rc::new(Cell::new(false)),
            menu: None,
            show_item: None,
        }
    }

    /// **Show flight notes**: create the dialog the first time, then show it again (back inside
    /// X-Plane and centred, if it was popped out).
    fn on_menu_item(&mut self, item: Option<MenuItemIndex>) {
        if item.is_none() || item != self.show_item {
            return;
        }
        match &self.dialog {
            Some((window, _)) => {
                if self.popped_out.replace(false) {
                    match bring_back_inside(window) {
                        Ok(()) => log!("widgets: brought the window back inside X-Plane\n"),
                        Err(err) => log!("widgets: could not bring the window back: {err}\n"),
                    }
                }
                if let Err(err) = window.show().and_then(|()| window.bring_to_front()) {
                    log!("widgets: could not show the dialog: {err}\n");
                }
            }
            None => match create_dialog(Rc::clone(&self.popped_out)) {
                Ok(dialog) => {
                    log!("widgets: created the dialog\n");
                    self.dialog = Some(dialog);
                }
                Err(err) => log!("widgets: could not create the dialog: {err}\n"),
            },
        }
    }

    fn create_menu(&mut self) {
        let Some(plugins_menu) = get_plugin_menu_id() else {
            log!("widgets: plugins menu unavailable\n");
            return;
        };
        let parent = match append_item_to(plugins_menu, "Widgets Example") {
            Ok(item) => item,
            Err(err) => {
                log!("widgets: could not add the menu: {err}\n");
                return;
            }
        };
        let mut menu = match Menu::create_with_plugin_handler(
            "Widgets Example",
            Some(plugins_menu),
            parent.as_raw(),
            Self::on_menu_item,
        ) {
            Ok(menu) => menu,
            Err(err) => {
                log!("widgets: could not create the menu: {err}\n");
                return;
            }
        };
        match menu.append_item("Show flight notes") {
            Ok(index) => self.show_item = Some(index),
            Err(err) => log!("widgets: could not add the menu item: {err}\n"),
        }
        self.menu = Some(menu);
    }
}

impl Plugin for WidgetsExample {
    fn plugin_start(&mut self) {
        // Widget windows made from now on are modern X-Plane windows, which can pop out and go
        // into VR. It must be on before the first widget is created.
        if let Err(err) = XPLMFeature::UseNativeWidgetWindows.set_enabled(true) {
            log!("widgets: could not enable native widget windows: {err}\n");
        }
        self.create_menu();
    }

    fn plugin_stop(&mut self) {
        // Destroys the window and all its widgets.
        self.dialog = None;
        self.menu = None;
    }

    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
