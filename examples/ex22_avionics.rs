//! Cockpit devices: drawing over X-Plane's G1000 PFD, and a device of the plugin's own with a
//! bezel, buttons, a touch zone, the mouse wheel and the keyboard. Everything is drawn with Panel
//! Graphics.
//!
//! Build and install it with `cargo xtask install ex22_avionics`. **Plugins → Avionics Example**
//! has an item for each action, and every step is logged to `Log.txt` with the prefix `ex22:`.
//!
//! **The pilot's G1000 PFD** (fly an aircraft with a G1000, e.g. the Cessna 172 G1000):
//!
//! - A red square is drawn at the screen's bottom-left corner, after X-Plane draws, with the label
//!   "xplm-oxide". Clicks on the screen and bezel are logged and passed on to X-Plane, so the PFD
//!   still works.
//! - **PFD: suppress X-Plane's drawing** switches to drawing before X-Plane and stopping it; the
//!   same item switches back.
//! - **PFD: show or hide the pop-up** opens X-Plane's own PFD pop-up window.
//!
//! **The example's own device** ("Avionics Example Display", ID `xplm_oxide_ex22`), shown in its
//! pop-up window:
//!
//! - The screen has a coloured square in each corner (red bottom-left, green bottom-right, blue
//!   top-left, white top-right), so its orientation is easy to check. It shows a counter, the text
//!   typed into it, and a **Tap me** button (a touch zone, with a hand cursor over it).
//! - The bezel has **−** and **+** buttons under the screen that change the counter; the cursor
//!   becomes a hand over them. The mouse wheel over the screen changes it too.
//! - A right click on the screen logs its position, in screen texels.
//! - **Device: take keyboard focus**, then type: the keys appear on the screen. **Device: give
//!   the keyboard back to X-Plane** releases it (`release_avionics_keyboard_focus`;
//!   `release_keyboard_focus` only covers plugin windows).
//! - **Device: pop out**, and **Device: back into X-Plane**. The SDK has no call to bring a
//!   popped-out device back; hiding its pop-up and showing it again does. (Setting its geometry
//!   doesn't: it only moves the pop-up within X-Plane.)
//! - **Device: VR** maps it to a VR window and back (only with a headset).
//! - **Device: show on a screen in front of the aircraft** loads `assets/screen.obj` (a panel
//!   whose front is an `ATTR_cockpit_device` screen with the device's ID), draws it 10 m ahead of
//!   the aircraft with an instance, and binds the device to it: the device's screen appears on
//!   the panel. The same item removes it.
//! - **Device: log its state** / **PFD: log its state**: geometry, pop-up, focus, bus volts and
//!   brightness.
//!
//! # How it fits together
//!
//! - The customized PFD and the device are handles in the plugin struct, made in `plugin_enable`
//!   and dropped in `plugin_disable`. Dropping them gives the PFD back to X-Plane and destroys
//!   the device, so a disabled plugin leaves nothing on screen. (X-Plane stops calling a disabled
//!   plugin's callbacks but keeps its devices: a device kept while disabled stays on screen,
//!   frozen.)
//! - The device's callbacks are separate closures that share one `DisplayState` (an `Rc` of
//!   `Cell`s): the bezel buttons, the wheel and the keyboard change it, and the screen draws it.
//!   They all run on the main thread, so `Cell` and `RefCell` are enough.
//! - The font is made in `plugin_start`, outside any draw callback (X-Plane refuses to create one
//!   while drawing), and shared by the draw closures through an `Rc`.
//! - Avionics coordinates are texels of the screen or bezel, from its bottom-left corner, so no
//!   transform is needed (unlike a window, whose panel coordinates are desktop boxels).

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use xplm_oxide::prelude::*;

/// The device's ID: an aircraft's OBJ shows the device on screens marked
/// `ATTR_cockpit_device xplm_oxide_ex22`.
const DEVICE_ID: &str = "xplm_oxide_ex22";
/// The device's screen, bezel, and where the screen sits in the bezel, in texels. The bezel is 20
/// texels wider on each side, with 60 texels below the screen for the buttons.
const SCREEN: (i32, i32) = (320, 240);
const BEZEL: (i32, i32) = (360, 320);
const SCREEN_OFFSET: (i32, i32) = (20, 60);
/// The bezel buttons, in bezel texels.
const MINUS_BUTTON: Rect = Rect::new(20, 50, 100, 10);
const PLUS_BUTTON: Rect = Rect::new(260, 50, 340, 10);
/// The screen's **Tap me** button, in screen texels, and its touch zone's identifier (any number;
/// it comes back in the touch event).
const TAP_BUTTON: Rect = Rect::new(100, 70, 220, 30);
const TAP_ZONE: i32 = 1;
/// The size of the corner squares, in texels.
const CORNER: i32 = 24;
/// How many typed characters the screen keeps.
const MAX_TYPED: usize = 24;

const SCREEN_BACKGROUND: Color = Color::from_rgba8(10, 20, 40, 255);
const BUTTON: Color = Color::from_rgba8(70, 70, 80, 255);
const BUTTON_HELD: Color = Color::from_rgba8(110, 110, 130, 255);
const TAPPED: Color = Color::from_rgba8(30, 140, 60, 255);
const PFD_MARK: Color = Color::from_rgba8(220, 30, 30, 255);
const PFD_NOTE: Color = Color::from_rgba8(0, 0, 0, 200);

/// What a menu item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    TogglePfdSuppressed,
    TogglePfdPopup,
    LogPfd,
    ToggleDevicePopup,
    PopOut,
    BackIn,
    TakeKeyboardFocus,
    ReleaseKeyboardFocus,
    ToggleVr,
    LogDevice,
    ToggleScreen,
}

/// The menu, in order: each item's name and action.
const MENU: &[(&str, Action)] = &[
    (
        "PFD: suppress X-Plane's drawing (or stop)",
        Action::TogglePfdSuppressed,
    ),
    ("PFD: show or hide the pop-up", Action::TogglePfdPopup),
    ("PFD: log its state", Action::LogPfd),
    ("Device: show or hide the pop-up", Action::ToggleDevicePopup),
    ("Device: pop out", Action::PopOut),
    (
        "Device: back into X-Plane (hide, then show)",
        Action::BackIn,
    ),
    ("Device: take keyboard focus", Action::TakeKeyboardFocus),
    (
        "Device: give the keyboard back to X-Plane",
        Action::ReleaseKeyboardFocus,
    ),
    ("Device: VR (on or off)", Action::ToggleVr),
    ("Device: log its state", Action::LogDevice),
    (
        "Device: show on a screen in front of the aircraft (or remove it)",
        Action::ToggleScreen,
    ),
];

/// What the device's input callbacks change and its screen shows.
#[derive(Default)]
struct DisplayState {
    /// Changed by the bezel buttons and the mouse wheel.
    counter: Cell<i32>,
    /// Toggled by the **Tap me** touch zone.
    tapped: Cell<bool>,
    /// The keys typed while the device has keyboard focus.
    typed: RefCell<String>,
}

/// The plugin's state.
#[xplm_plugin(
    name = "Avionics Example",
    signature = "com.innermarker.xplm-oxide.ex22_avionics",
    description = "Drawing over the G1000 PFD, and a cockpit device of its own, with Panel Graphics.",
    new = AvionicsExample::new,
)]
pub struct AvionicsExample {
    /// The font for every draw callback, made in `plugin_start`.
    font: Option<Rc<Font>>,
    /// The pilot's G1000 PFD, customized while the plugin is enabled. Dropping it gives the PFD
    /// back to X-Plane.
    pfd: Option<CustomizedAvionics>,
    /// Whether the PFD's "before" callback stops X-Plane drawing; shared with that callback.
    pfd_suppressed: Rc<Cell<bool>>,
    /// The example's own device, while the plugin is enabled. Dropping it destroys the device.
    device: Option<AvionicsDevice>,
    /// The instance drawing the screen object the device is bound to, while it's shown.
    screen: Option<Instance>,
    menu: Option<Menu>,
    /// Each menu item's index and action.
    items: Vec<(MenuItemIndex, Action)>,
}

impl AvionicsExample {
    fn new() -> Self {
        Self {
            font: None,
            pfd: None,
            pfd_suppressed: Rc::new(Cell::new(false)),
            device: None,
            screen: None,
            menu: None,
            items: Vec::new(),
        }
    }

    /// The menu handler: find the item's action and run it.
    fn on_menu_item(&mut self, item: Option<MenuItemIndex>) {
        let action = self
            .items
            .iter()
            .find(|(index, _)| Some(*index) == item)
            .map(|&(_, action)| action);
        match action {
            Some(action) => {
                log!("ex22: {action:?}\n");
                self.run(action);
            }
            None => log!("ex22: menu item {item:?} has no action\n"),
        }
    }

    fn run(&mut self, action: Action) {
        match action {
            Action::TogglePfdSuppressed => {
                self.pfd_suppressed.set(!self.pfd_suppressed.get());
                log!(
                    "ex22: PFD drawing suppressed: {}\n",
                    self.pfd_suppressed.get()
                );
            }
            Action::TogglePfdPopup => match self.pfd.as_deref() {
                Some(pfd) => pfd.set_popup_visible(!pfd.is_popup_visible()),
                None => log!("ex22: the PFD isn't customized\n"),
            },
            Action::LogPfd => match self.pfd.as_deref() {
                Some(pfd) => log_state("PFD", *pfd),
                None => log!("ex22: the PFD isn't customized\n"),
            },
            Action::ToggleDevicePopup
            | Action::PopOut
            | Action::BackIn
            | Action::TakeKeyboardFocus
            | Action::ReleaseKeyboardFocus
            | Action::ToggleVr
            | Action::LogDevice => match self.device.as_ref() {
                Some(device) => run_on_device(device, action),
                None => log!("ex22: there is no device\n"),
            },
            Action::ToggleScreen => self.toggle_screen(),
        }
    }

    /// Show the device on a screen object in front of the aircraft, or remove the screen.
    fn toggle_screen(&mut self) {
        let Some(device) = self.device.as_mut() else {
            log!("ex22: there is no device\n");
            return;
        };
        if self.screen.take().is_some() {
            // The instance is dropped above; unbinding gives the object back, and dropping it
            // unloads it.
            drop(device.unbind_object(0));
            log!("ex22: screen removed\n");
            return;
        }
        match show_screen(device) {
            Ok(instance) => self.screen = Some(instance),
            Err(err) => log!("ex22: could not show the screen: {err}\n"),
        }
    }

    /// Build Plugins → Avionics Example. Logs and gives up on any failure.
    fn create_menu(&mut self) {
        let Some(plugins_menu) = get_plugin_menu_id() else {
            log!("ex22: plugins menu unavailable\n");
            return;
        };
        let parent = match append_item_to(plugins_menu, "Avionics Example") {
            Ok(item) => item,
            Err(err) => {
                log!("ex22: could not add the menu: {err}\n");
                return;
            }
        };
        let mut menu = match Menu::create_with_plugin_handler(
            "Avionics Example",
            Some(plugins_menu),
            parent.as_raw(),
            Self::on_menu_item,
        ) {
            Ok(menu) => menu,
            Err(err) => {
                log!("ex22: could not create the menu: {err}\n");
                return;
            }
        };
        for &(name, action) in MENU {
            match menu.append_item(name) {
                Ok(index) => self.items.push((index, action)),
                Err(err) => log!("ex22: could not add {name:?}: {err}\n"),
            }
        }
        self.menu = Some(menu);
    }
}

/// The menu actions on the example's own device.
fn run_on_device(device: &AvionicsDevice, action: Action) {
    match action {
        Action::ToggleDevicePopup => device.set_popup_visible(!device.is_popup_visible()),
        Action::PopOut => device.pop_out(),
        Action::BackIn => {
            device.set_popup_visible(false);
            device.set_popup_visible(true);
            log!(
                "ex22: popped out after hiding and showing: {}\n",
                device.is_popped_out()
            );
        }
        Action::TakeKeyboardFocus => {
            device.take_keyboard_focus();
            log!("ex22: keyboard focus: {}\n", device.has_keyboard_focus());
        }
        Action::ReleaseKeyboardFocus => {
            // Releases whichever cockpit device has the keyboard; this one should lose it.
            release_avionics_keyboard_focus();
            log!(
                "ex22: keyboard released; device focus: {}\n",
                device.has_keyboard_focus()
            );
        }
        Action::ToggleVr => {
            device.set_mapped_to_vr(!device.is_mapped_to_vr());
            // Without a headset, X-Plane leaves it where it is (and logs a warning).
            log!("ex22: in VR: {}\n", device.is_mapped_to_vr());
        }
        Action::LogDevice => log_state("device", **device),
        Action::TogglePfdSuppressed
        | Action::TogglePfdPopup
        | Action::LogPfd
        | Action::ToggleScreen => {}
    }
}

// ############################################################
// THE SCREEN IN FRONT OF THE AIRCRAFT
// ############################################################

/// The screen object, in this plugin's `assets` folder. Its front is an `ATTR_cockpit_device`
/// screen for `xplm_oxide_ex22`.
const SCREEN_OBJECT: &str = "screen.obj";
/// How far in front of the aircraft the screen stands, in metres.
const SCREEN_DISTANCE_M: f64 = 10.0;

/// Load the screen object, draw it in front of the aircraft facing it, and bind the device to it.
/// Returns the instance, which keeps the object drawn until it's dropped.
fn show_screen(device: &mut AvionicsDevice) -> Result<Instance, String> {
    let object = load_screen_object()?;
    // The instance is made first: it keeps its own reference to the object, and binding hands
    // the object to the device.
    let instance = Instance::create(&object, &[]).map_err(|err| err.to_string())?;
    let at = in_front_of_the_aircraft().map_err(|err| err.to_string())?;
    instance
        .set_position_double(&at, &[])
        .map_err(|err| err.to_string())?;
    device.bind_object(object).map_err(|err| err.to_string())?;
    log!("ex22: screen shown at {at}\n");
    Ok(instance)
}

/// `assets/screen.obj` in this plugin's folder, loaded.
fn load_screen_object() -> Result<ObjectRef, String> {
    let file = plugin_folder()
        .ok_or("X-Plane has no path for this plugin")?
        .join("assets")
        .join(SCREEN_OBJECT);
    let path = FilePathUtilities::new()
        .xplane_relative_path(&file)
        .ok_or_else(|| format!("{} isn't inside the X-Plane folder", file.display()))?;
    load_object(&path).map_err(|err| {
        format!(
            "{path}: {err} (was it installed with `cargo xtask install`, which copies the assets?)"
        )
    })
}

/// A spot `SCREEN_DISTANCE_M` ahead of the aircraft, at its height, turned to face it.
fn in_front_of_the_aircraft() -> Result<ObjectDrawInfoDouble, DataRefFindError> {
    let x = DataRefDouble::find("sim/flightmodel/position/local_x")?.get();
    let y = DataRefDouble::find("sim/flightmodel/position/local_y")?.get();
    let z = DataRefDouble::find("sim/flightmodel/position/local_z")?.get();
    // The heading is measured clockwise from the local -Z axis (north), so "ahead" is
    // (sin, -cos). The screen's front faces +Z at heading 0, so turning it by the aircraft's
    // heading makes it face back towards the aircraft.
    let heading = f64::from(DataRefFloat::find("sim/flightmodel/position/psi")?.get());
    let (sin, cos) = heading.to_radians().sin_cos();
    Ok(ObjectDrawInfoDouble::new(
        x + SCREEN_DISTANCE_M * sin,
        y,
        z - SCREEN_DISTANCE_M * cos,
        0.0,
        heading,
        0.0,
    ))
}

/// Log everything `AvionicsRef` can report about a device.
fn log_state(name: &str, device: AvionicsRef) {
    log!(
        "ex22: {name}: geometry {:?} (boxels), OS geometry {:?} (pixels)\n",
        device.geometry(),
        device.geometry_os()
    );
    log!(
        "ex22: {name}: pop-up visible {}, popped out {}, keyboard focus {}\n",
        device.is_popup_visible(),
        device.is_popped_out(),
        device.has_keyboard_focus()
    );
    log!(
        "ex22: {name}: in this aircraft {}, bus volts {:?}, brightness {}, cursor {:?}\n",
        device.is_bound(),
        device.bus_volts_ratio(),
        device.brightness_rheo(),
        device.cursor_position()
    );
}

/// Load X-Plane's `DejaVu Sans`. The path is in native form (the plugin macro turns native paths on).
fn load_font() -> Result<Font, String> {
    let mut font = Font::new(CharSet::Ascii).map_err(|err| err.to_string())?;
    let face = Path::new(&FilePathUtilities::new().get_system_path())
        .join("Resources")
        .join("fonts")
        .join("DejaVuSans.ttf");
    font.add_face(&face).map_err(|err| err.to_string())?;
    Ok(font)
}

// ############################################################
// THE G1000 PFD
// ############################################################

/// Customize the pilot's G1000 PFD: a mark after X-Plane draws, or a note instead of X-Plane's
/// drawing while `suppressed` is set, and logged clicks.
fn customize_pfd(
    font: Rc<Font>,
    suppressed: Rc<Cell<bool>>,
) -> Result<CustomizedAvionics, AvionicsError> {
    let after_font = Rc::clone(&font);
    let after_suppressed = Rc::clone(&suppressed);
    let callbacks = BuiltInCallbacks::new()
        .draw_before(move |_| {
            if !suppressed.get() {
                return BuiltInDrawing::Draw;
            }
            report_once(draw_pfd_note(&font));
            BuiltInDrawing::Suppress
        })
        .draw_after(move |_| {
            // While suppressed, the note drawn before is all there is.
            if !after_suppressed.get() {
                report_once(draw_pfd_mark(&after_font));
            }
        })
        // `false`: logged, then passed on, so the PFD's own buttons still work.
        .on_screen_click(|_, x, y, status| {
            log_click("PFD screen", x, y, status);
            false
        })
        .on_bezel_click(|_, x, y, status| {
            log_click("PFD bezel", x, y, status);
            false
        });
    CustomizedAvionics::register(DeviceId::G1000PfdPilot, callbacks)
}

/// A red square at the PFD screen's bottom-left corner, labelled.
fn draw_pfd_mark(font: &Font) -> Result<(), String> {
    fill(PFD_MARK, Rect::new(0, 40, 40, 0))?;
    font.draw_string(
        Color::WHITE,
        16.0,
        50.0,
        14.0,
        "xplm-oxide",
        Justification::Left,
    )
    .map_err(|err| err.to_string())
}

/// A note at the bottom-left of the PFD screen, drawn instead of X-Plane's PFD.
fn draw_pfd_note(font: &Font) -> Result<(), String> {
    fill(PFD_NOTE, Rect::new(0, 40, 360, 0))?;
    font.draw_string(
        Color::WHITE,
        16.0,
        10.0,
        14.0,
        "X-Plane's PFD drawing is suppressed",
        Justification::Left,
    )
    .map_err(|err| err.to_string())
}

fn log_click(what: &str, x: i32, y: i32, status: MouseStatus) {
    // Only the press, so a drag doesn't flood the log.
    if status == MouseStatus::Down {
        log!("ex22: {what} click at {x}, {y} (texels)\n");
    }
}

// ############################################################
// THE EXAMPLE'S OWN DEVICE
// ############################################################

/// Create the example's device; see the module docs for what each callback does.
fn create_device(font: Rc<Font>) -> Result<AvionicsDevice, AvionicsError> {
    let mut options = DeviceOptions::new(DEVICE_ID, "Avionics Example Display", SCREEN);
    options.bezel_size = BEZEL;
    options.screen_offset = SCREEN_OFFSET;

    let state = Rc::new(DisplayState::default());
    let (screen_state, bezel_state, wheel_state, key_state, touch_state) = (
        Rc::clone(&state),
        Rc::clone(&state),
        Rc::clone(&state),
        Rc::clone(&state),
        state,
    );
    let bezel_font = Rc::clone(&font);

    let callbacks = DeviceCallbacks::new(move |_| report_once(draw_screen(&font, &screen_state)))
        .draw_bezel(move |_, light| report_once(draw_bezel(&bezel_font, light)))
        .on_bezel_click(move |_, x, y, status| click_bezel(&bezel_state, x, y, status))
        .on_bezel_cursor(|_, x, y| {
            if MINUS_BUTTON.contains(x, y) || PLUS_BUTTON.contains(x, y) {
                CursorStatus::Button
            } else {
                CursorStatus::Default
            }
        })
        // A hand over **Tap me**, in the pop-up and on the screen object alike: on the object,
        // this callback decides the cursor (the cursor named in the OBJ's `ATTR_manip_device`
        // doesn't show).
        .on_screen_cursor(|_, x, y| {
            if TAP_BUTTON.contains(x, y) {
                CursorStatus::Button
            } else {
                CursorStatus::Default
            }
        })
        .on_screen_wheel(move |_, wheel| {
            let counter = wheel_state.counter.get().saturating_add(wheel.clicks);
            wheel_state.counter.set(counter);
            true
        })
        .on_screen_right_click(|_, x, y, status| {
            log_click("device screen (right)", x, y, status);
            true
        })
        .on_key(move |_, key| type_key(&key_state, key))
        .on_touch(move |_, touch| {
            if touch.identifier == TAP_ZONE && touch.status == MouseStatus::Down {
                touch_state.tapped.set(!touch_state.tapped.get());
            }
        })
        // In the 3-D cockpit, follow the brightness knob; the pop-up isn't dimmed.
        .brightness(|_, inputs| inputs.rheostat);
    AvionicsDevice::create(&options, callbacks)
}

/// A click on the bezel: the **−** and **+** buttons change the counter. Returns whether the click
/// hit a button (so it's consumed).
fn click_bezel(state: &DisplayState, x: i32, y: i32, status: MouseStatus) -> bool {
    let step = if MINUS_BUTTON.contains(x, y) {
        -1
    } else if PLUS_BUTTON.contains(x, y) {
        1
    } else {
        return false;
    };
    if status == MouseStatus::Down {
        state.counter.set(state.counter.get().saturating_add(step));
    }
    true
}

/// A key typed while the device has keyboard focus: printable characters are added to the text on
/// the screen; backspace removes one. Returns `true` to consume every key while focused.
fn type_key(state: &DisplayState, key: KeyEvent) -> bool {
    if key.losing_focus {
        log!("ex22: the device lost keyboard focus\n");
        return true;
    }
    if !key.flags.contains(KeyFlags::DOWN) {
        return true;
    }
    let mut typed = state.typed.borrow_mut();
    if key.key == ASCII_BACKSPACE {
        let _ = typed.pop();
    } else if key.key.is_ascii_graphic() || key.key == b' ' {
        if typed.len() >= MAX_TYPED {
            typed.clear();
        }
        typed.push(char::from(key.key));
    }
    true
}

/// Draw the device's screen: the background, the corner squares, the counter, the typed text and
/// the **Tap me** button.
fn draw_screen(font: &Font, state: &DisplayState) -> Result<(), String> {
    let (width, height) = SCREEN;
    fill(SCREEN_BACKGROUND, Rect::new(0, height, width, 0))?;

    // One square in each corner, to show which way up the screen is.
    let corners = [
        (Color::RED, 0, 0),
        (Color::GREEN, width.saturating_sub(CORNER), 0),
        (Color::BLUE, 0, height.saturating_sub(CORNER)),
        (
            Color::WHITE,
            width.saturating_sub(CORNER),
            height.saturating_sub(CORNER),
        ),
    ];
    for (colour, left, bottom) in corners {
        fill(
            colour,
            Rect::new(
                left,
                bottom.saturating_add(CORNER),
                left.saturating_add(CORNER),
                bottom,
            ),
        )?;
    }

    let centre = px(width) / 2.0;
    let text = |size: f32, y: i32, text: &str| {
        font.draw_string(
            Color::WHITE,
            size,
            centre,
            px(y),
            text,
            Justification::Center,
        )
        .map_err(|err| err.to_string())
    };
    text(28.0, 170, &format!("Count: {}", state.counter.get()))?;
    text(16.0, 130, &format!("Typed: {}", state.typed.borrow()))?;

    // The button: a touch zone with the same rectangle, declared every frame.
    let held = TouchZone::new(TouchAction::Identifier(TAP_ZONE), TAP_BUTTON)
        .accumulate()
        .map_err(|err| err.to_string())?;
    let colour = match (held, state.tapped.get()) {
        (true, _) => BUTTON_HELD,
        (false, true) => TAPPED,
        (false, false) => BUTTON,
    };
    fill(colour, TAP_BUTTON)?;
    text(16.0, TAP_BUTTON.bottom.saturating_add(14), "Tap me")
}

/// Draw the bezel: a frame tinted by the ambient light, black behind the screen, and the two
/// buttons.
fn draw_bezel(font: &Font, light: BezelLight) -> Result<(), String> {
    let (width, height) = BEZEL;
    // A dark grey, darker still at night.
    let frame = Color::rgba(0.3 * light.red, 0.3 * light.green, 0.32 * light.blue, 1.0);
    fill(frame, Rect::new(0, height, width, 0))?;
    // Black behind the screen. The first in-sim run showed the screen's dark blue as a grey close
    // to the frame's, and with the bezel gone the cockpit showed through its dark parts, so X-Plane
    // seems to light the screen over the bezel rather than cover it (as a real display's glow).
    // On black, the screen's own colours show as drawn.
    let (screen_width, screen_height) = SCREEN;
    let (left, bottom) = SCREEN_OFFSET;
    fill(
        Color::BLACK,
        Rect::new(
            left,
            bottom.saturating_add(screen_height),
            left.saturating_add(screen_width),
            bottom,
        ),
    )?;
    for (button, label) in [(MINUS_BUTTON, "-"), (PLUS_BUTTON, "+")] {
        fill(BUTTON, button)?;
        font.draw_string(
            Color::WHITE,
            24.0,
            f32::midpoint(px(button.left), px(button.right)),
            px(button.bottom.saturating_add(10)),
            label,
            Justification::Center,
        )
        .map_err(|err| err.to_string())?;
    }
    Ok(())
}

// ############################################################
// HELPERS
// ############################################################

/// Fill a rectangle (polygons must be convex; a rectangle is).
fn fill(colour: Color, rect: Rect) -> Result<(), String> {
    let (left, top, right, bottom) = (px(rect.left), px(rect.top), px(rect.right), px(rect.bottom));
    polygon(
        colour,
        &[
            Vertex::new(left, bottom),
            Vertex::new(right, bottom),
            Vertex::new(right, top),
            Vertex::new(left, top),
        ],
    )
    .map_err(|err| err.to_string())
}

/// A texel coordinate as Panel Graphics' `f32` (0 if it doesn't fit an `i16`, which none here do).
fn px(value: i32) -> f32 {
    f32::from(i16::try_from(value).unwrap_or(0))
}

thread_local! {
    /// Whether a drawing error has been logged. Draw callbacks run every frame, so an error is
    /// logged once rather than flooding `Log.txt`.
    static REPORTED: Cell<bool> = const { Cell::new(false) };
}

/// Log a drawing error, the first time one happens.
fn report_once(result: Result<(), String>) {
    if let Err(err) = result
        && !REPORTED.replace(true)
    {
        log!("ex22: drawing failed: {err}\n");
    }
}

impl Plugin for AvionicsExample {
    fn plugin_start(&mut self) {
        // The font is made here, outside any draw callback, and kept while the plugin is loaded.
        match load_font() {
            Ok(font) => self.font = Some(Rc::new(font)),
            Err(err) => log!("ex22: could not load the font: {err}\n"),
        }
        self.create_menu();
    }

    fn plugin_stop(&mut self) {
        self.menu = None;
        self.font = None;
    }

    // The PFD customization and the device exist only while the plugin is enabled. X-Plane stops
    // calling a disabled plugin's callbacks but keeps its devices, so a device kept while
    // disabled would stay on screen showing its last picture.
    fn plugin_enable(&mut self) {
        let Some(font) = self.font.clone() else {
            return;
        };
        match customize_pfd(Rc::clone(&font), Rc::clone(&self.pfd_suppressed)) {
            Ok(pfd) => self.pfd = Some(pfd),
            Err(err) => log!("ex22: could not customize the PFD: {err}\n"),
        }
        match create_device(font) {
            Ok(device) => {
                // Open its pop-up, so there's something to see straight away.
                device.set_popup_visible(true);
                self.device = Some(device);
            }
            Err(err) => log!("ex22: could not create the device: {err}\n"),
        }
        log!("ex22: enabled\n");
    }

    fn plugin_disable(&mut self) {
        // Give the PFD back to X-Plane and destroy the device (closing its pop-up). The screen's
        // instance goes first; dropping the device then unbinds and unloads the screen object.
        self.screen = None;
        self.pfd = None;
        self.device = None;
        log!("ex22: disabled; the PFD is X-Plane's again and the device is destroyed\n");
    }

    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}
