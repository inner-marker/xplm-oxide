//! Wrappers for the `XPStandardWidgets.h` header file: the widget classes X-Plane provides
//! (windows, buttons, text fields, scroll bars, captions, progress bars), their properties and
//! the messages they send.
//!
//! # Building a dialog
//!
//! Each class has a builder: [`MainWindow`] creates a root (an owning `Widget`), and the others
//! ([`SubWindow`], [`Button`], [`TextField`], [`ScrollBar`], [`Caption`], [`ProgressBar`]) create
//! children inside a parent. Geometry is in global desktop boxels, Y up, like the rest of the
//! widget API.
//!
//! # Events
//!
//! The standard widgets report what the user did by sending a message to themselves and then up
//! the widget tree, so a window sees its buttons' clicks. [`WidgetRef::on_event`] decodes them into
//! [`WidgetEvent`]s. It shares the widget's one closure with `on_message`: setting either replaces
//! the other.
//!
//! # Examples
//!
//! ```no_run
//! use xplm_oxide::prelude::*;
//!
//! # fn main() -> Result<(), WidgetError> {
//! let window = MainWindow::new("Fuel", Rect::new(100, 400, 360, 300)).close_box(true).create()?;
//! let go = Button::push("Plan", Rect::new(280, 330, 350, 310)).create(&window)?;
//! window.on_event(move |event, window| match event {
//!     WidgetEvent::PushButtonPressed { button } if button == go => {
//!         log!("plan!\n");
//!         MessageHandled::Handled
//!     }
//!     WidgetEvent::CloseButtonPushed => {
//!         if let Err(err) = window.hide() {
//!             log!("could not hide the window: {err}\n");
//!         }
//!         MessageHandled::Handled
//!     }
//!     _ => MessageHandled::NotHandled,
//! })?;
//! # Ok(())
//! # }
//! ```
//!
//! Not wrapped: the general graphics class (`xpWidgetClass_GeneralGraphics`), which shows one of a
//! fixed set of icons; see `PROGRESS.md`.

use std::ffi::{c_int, c_void};

use xplm_oxide_sys::xp_standard_widgets as std_widgets;

use crate::plugin::{PluginState, log_state_error};
use crate::wrappers::xplmwrap_display::Rect;
use crate::wrappers::xplmwrap_widget_defs::{MessageHandled, RawWidgetMessage};
use crate::wrappers::xplmwrap_widgets::{Widget, WidgetError, WidgetRef};

raw_enum! {
    /// A standard widget class (`XPWidgetClass`): which built-in widget to create.
    pub enum WidgetClass: std_widgets::XPWidgetClass {
        /// A window with a title bar: the usual root of a widget tree.
        MainWindow = std_widgets::xpWidgetClass_MainWindow.cast_signed(),
        /// A panel inside a window, to group other widgets.
        SubWindow = std_widgets::xpWidgetClass_SubWindow.cast_signed(),
        /// A push button, check box or radio button.
        Button = std_widgets::xpWidgetClass_Button.cast_signed(),
        /// An editable (or read-only) line of text.
        TextField = std_widgets::xpWidgetClass_TextField.cast_signed(),
        /// A scroll bar or slider.
        ScrollBar = std_widgets::xpWidgetClass_ScrollBar.cast_signed(),
        /// A line of static text.
        Caption = std_widgets::xpWidgetClass_Caption.cast_signed(),
        /// A progress bar.
        Progress = std_widgets::xpWidgetClass_Progress.cast_signed(),
    }
}

raw_enum! {
    /// How a main window looks (`xpProperty_MainWindowType`).
    pub enum MainWindowStyle: c_int {
        /// X-Plane's standard window.
        Standard = std_widgets::xpMainWindowStyle_MainWindow.cast_signed(),
        /// A translucent dark grey window.
        Translucent = std_widgets::xpMainWindowStyle_Translucent.cast_signed(),
    }
}

raw_enum! {
    /// How a sub-window looks (`xpProperty_SubWindowType`).
    pub enum SubWindowStyle: c_int {
        /// A panel inside a main window.
        Panel = std_widgets::xpSubWindowStyle_SubWindow.cast_signed(),
        /// A dark screen inside a panel, for showing text (use lit captions on it).
        Screen = std_widgets::xpSubWindowStyle_Screen.cast_signed(),
        /// A list view, for scrolling lists.
        ListView = std_widgets::xpSubWindowStyle_ListView.cast_signed(),
    }
}

raw_enum! {
    /// How a button looks (`xpProperty_ButtonType`); how it behaves is [`ButtonBehavior`].
    pub enum ButtonType: c_int {
        /// An "OK" or "Cancel" style push button.
        PushButton = std_widgets::xpPushButton.cast_signed(),
        /// A check box or radio button (X-Plane draws both the same way).
        CheckOrRadio = std_widgets::xpRadioButton.cast_signed(),
        /// A window close box.
        WindowCloseBox = std_widgets::xpWindowCloseBox.cast_signed(),
        /// A small down arrow.
        LittleDownArrow = std_widgets::xpLittleDownArrow.cast_signed(),
        /// A small up arrow.
        LittleUpArrow = std_widgets::xpLittleUpArrow.cast_signed(),
    }
}

raw_enum! {
    /// How a button responds to clicks (`xpProperty_ButtonBehavior`), and which event it sends.
    pub enum ButtonBehavior: c_int {
        /// Highlights while held; sends [`WidgetEvent::PushButtonPressed`] when released over it.
        PushButton = std_widgets::xpButtonBehaviorPushButton.cast_signed(),
        /// Toggles on each click; sends [`WidgetEvent::ButtonStateChanged`].
        CheckBox = std_widgets::xpButtonBehaviorCheckBox.cast_signed(),
        /// Turns on when clicked (if it wasn't); sends [`WidgetEvent::ButtonStateChanged`]. The
        /// plugin turns the group's other radio buttons off.
        RadioButton = std_widgets::xpButtonBehaviorRadioButton.cast_signed(),
    }
}

raw_enum! {
    /// How a text field looks (`xpProperty_TextFieldType`).
    pub enum TextFieldStyle: c_int {
        /// A standard text entry field.
        Entry = std_widgets::xpTextEntryField.cast_signed(),
        /// Text only, with no background.
        Transparent = std_widgets::xpTextTransparent.cast_signed(),
        /// A translucent dark grey field.
        Translucent = std_widgets::xpTextTranslucent.cast_signed(),
    }
}

raw_enum! {
    /// How a scroll bar looks (`xpProperty_ScrollBarType`).
    pub enum ScrollBarStyle: c_int {
        /// A scroll bar, with arrows at the ends.
        ScrollBar = std_widgets::xpScrollBarTypeScrollBar.cast_signed(),
        /// A slider, without arrows.
        Slider = std_widgets::xpScrollBarTypeSlider.cast_signed(),
    }
}

// The standard widgets' property numbers, as `XPWidgetPropertyID`s.
const MAIN_WINDOW_TYPE: c_int = std_widgets::xpProperty_MainWindowType.cast_signed();
const MAIN_WINDOW_HAS_CLOSE_BOXES: c_int =
    std_widgets::xpProperty_MainWindowHasCloseBoxes.cast_signed();
const SUB_WINDOW_TYPE: c_int = std_widgets::xpProperty_SubWindowType.cast_signed();
const BUTTON_TYPE: c_int = std_widgets::xpProperty_ButtonType.cast_signed();
const BUTTON_BEHAVIOR: c_int = std_widgets::xpProperty_ButtonBehavior.cast_signed();
const BUTTON_STATE: c_int = std_widgets::xpProperty_ButtonState.cast_signed();
const TEXT_SELECTION_START: c_int = std_widgets::xpProperty_EditFieldSelStart.cast_signed();
const TEXT_SELECTION_END: c_int = std_widgets::xpProperty_EditFieldSelEnd.cast_signed();
const TEXT_FIELD_TYPE: c_int = std_widgets::xpProperty_TextFieldType.cast_signed();
const PASSWORD_MODE: c_int = std_widgets::xpProperty_PasswordMode.cast_signed();
const MAX_CHARACTERS: c_int = std_widgets::xpProperty_MaxCharacters.cast_signed();
const SCROLL_POSITION: c_int = std_widgets::xpProperty_ScrollBarSliderPosition.cast_signed();
const SCROLL_MIN: c_int = std_widgets::xpProperty_ScrollBarMin.cast_signed();
const SCROLL_MAX: c_int = std_widgets::xpProperty_ScrollBarMax.cast_signed();
const SCROLL_PAGE_AMOUNT: c_int = std_widgets::xpProperty_ScrollBarPageAmount.cast_signed();
const SCROLL_BAR_TYPE: c_int = std_widgets::xpProperty_ScrollBarType.cast_signed();
const CAPTION_LIT: c_int = std_widgets::xpProperty_CaptionLit.cast_signed();
const PROGRESS_POSITION: c_int = std_widgets::xpProperty_ProgressPosition.cast_signed();
const PROGRESS_MIN: c_int = std_widgets::xpProperty_ProgressMin.cast_signed();
const PROGRESS_MAX: c_int = std_widgets::xpProperty_ProgressMax.cast_signed();

// The standard widgets' messages, as `XPWidgetMessage`s.
const MSG_CLOSE_BUTTON_PUSHED: c_int = std_widgets::xpMessage_CloseButtonPushed.cast_signed();
const MSG_PUSH_BUTTON_PRESSED: c_int = std_widgets::xpMsg_PushButtonPressed.cast_signed();
const MSG_BUTTON_STATE_CHANGED: c_int = std_widgets::xpMsg_ButtonStateChanged.cast_signed();
const MSG_TEXT_FIELD_CHANGED: c_int = std_widgets::xpMsg_TextFieldChanged.cast_signed();
const MSG_SCROLL_BAR_MOVED: c_int = std_widgets::xpMsg_ScrollBarSliderPositionChanged.cast_signed();

/// An `i32` as a property value. Lossless: `isize` is at least 32 bits on every platform X-Plane
/// runs on (64-bit only).
fn property_value(value: i32) -> isize {
    isize::try_from(value).unwrap_or(0)
}

/// A property value as an `i32`, or 0 if the widget doesn't have it (or it doesn't fit).
fn property_i32(widget: &WidgetRef, property: c_int) -> Result<i32, WidgetError> {
    Ok(widget
        .property_raw(property)?
        .and_then(|value| i32::try_from(value).ok())
        .unwrap_or(0))
}

// ----------------------------------------------------------------------------
// Builders

/// A main window: the usual root of a dialog. [`create`](Self::create) returns the owning
/// `Widget`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MainWindow {
    title: String,
    geometry: Rect,
    style: MainWindowStyle,
    close_box: bool,
    visible: bool,
}

impl MainWindow {
    /// A standard, visible window with `title`, and no close box.
    #[must_use]
    pub fn new(title: &str, geometry: Rect) -> Self {
        Self {
            title: title.to_owned(),
            geometry,
            style: MainWindowStyle::Standard,
            close_box: false,
            visible: true,
        }
    }

    /// How the window looks.
    #[must_use]
    pub fn style(mut self, style: MainWindowStyle) -> Self {
        self.style = style;
        self
    }

    /// Whether the window has close boxes; clicking one sends [`WidgetEvent::CloseButtonPushed`]
    /// (the window doesn't close by itself).
    #[must_use]
    pub fn close_box(mut self, close_box: bool) -> Self {
        self.close_box = close_box;
        self
    }

    /// Create the window hidden; `show` it later.
    #[must_use]
    pub fn hidden(mut self) -> Self {
        self.visible = false;
        self
    }

    /// Create the window.
    ///
    /// # Errors
    ///
    /// - [`WidgetError::ContainsNul`] if the title contains a NUL byte.
    /// - [`WidgetError::CreateFailed`] if X-Plane doesn't create it.
    pub fn create(&self) -> Result<Widget, WidgetError> {
        let window = Widget::create_root(
            WidgetClass::MainWindow,
            self.geometry,
            &self.title,
            self.visible,
        )?;
        window.set_property_raw(MAIN_WINDOW_TYPE, property_value(self.style.as_raw()))?;
        window.set_property_raw(MAIN_WINDOW_HAS_CLOSE_BOXES, isize::from(self.close_box))?;
        Ok(window)
    }
}

/// A sub-window: a panel, screen or list area inside a window, to group other widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubWindow {
    geometry: Rect,
    style: SubWindowStyle,
}

impl SubWindow {
    /// A panel.
    #[must_use]
    pub fn new(geometry: Rect) -> Self {
        Self {
            geometry,
            style: SubWindowStyle::Panel,
        }
    }

    /// How the sub-window looks.
    #[must_use]
    pub fn style(mut self, style: SubWindowStyle) -> Self {
        self.style = style;
        self
    }

    /// Create it inside `parent`.
    ///
    /// # Errors
    ///
    /// - [`WidgetError::Destroyed`] if `parent` has been destroyed.
    /// - [`WidgetError::CreateFailed`] if X-Plane doesn't create it.
    pub fn create(&self, parent: &WidgetRef) -> Result<WidgetRef, WidgetError> {
        let panel = parent.create_child(WidgetClass::SubWindow, self.geometry, "", true)?;
        panel.set_property_raw(SUB_WINDOW_TYPE, property_value(self.style.as_raw()))?;
        Ok(panel)
    }
}

/// A button: a push button, check box, radio button, close box or arrow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    label: String,
    geometry: Rect,
    kind: ButtonType,
    behavior: ButtonBehavior,
    checked: bool,
}

impl Button {
    /// A button of any look and behaviour (they're independent).
    #[must_use]
    pub fn new(label: &str, geometry: Rect, kind: ButtonType, behavior: ButtonBehavior) -> Self {
        Self {
            label: label.to_owned(),
            geometry,
            kind,
            behavior,
            checked: false,
        }
    }

    /// An "OK" style push button; clicks send [`WidgetEvent::PushButtonPressed`].
    #[must_use]
    pub fn push(label: &str, geometry: Rect) -> Self {
        Self::new(
            label,
            geometry,
            ButtonType::PushButton,
            ButtonBehavior::PushButton,
        )
    }

    /// A check box; clicks toggle it and send [`WidgetEvent::ButtonStateChanged`]. The label is
    /// drawn next to the box.
    #[must_use]
    pub fn check_box(label: &str, geometry: Rect) -> Self {
        Self::new(
            label,
            geometry,
            ButtonType::CheckOrRadio,
            ButtonBehavior::CheckBox,
        )
    }

    /// A radio button; a click turns it on and sends [`WidgetEvent::ButtonStateChanged`]. Turn
    /// the group's others off yourself (`set_checked(false)`).
    #[must_use]
    pub fn radio(label: &str, geometry: Rect) -> Self {
        Self::new(
            label,
            geometry,
            ButtonType::CheckOrRadio,
            ButtonBehavior::RadioButton,
        )
    }

    /// Start checked (check boxes and radio buttons).
    #[must_use]
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Create it inside `parent`.
    ///
    /// # Errors
    ///
    /// - [`WidgetError::Destroyed`] if `parent` has been destroyed.
    /// - [`WidgetError::ContainsNul`] if the label contains a NUL byte.
    /// - [`WidgetError::CreateFailed`] if X-Plane doesn't create it.
    pub fn create(&self, parent: &WidgetRef) -> Result<WidgetRef, WidgetError> {
        let button = parent.create_child(WidgetClass::Button, self.geometry, &self.label, true)?;
        button.set_property_raw(BUTTON_TYPE, property_value(self.kind.as_raw()))?;
        button.set_property_raw(BUTTON_BEHAVIOR, property_value(self.behavior.as_raw()))?;
        button.set_property_raw(BUTTON_STATE, isize::from(self.checked))?;
        Ok(button)
    }
}

/// A line of text the user can edit. Its text is its descriptor (`descriptor` /
/// `set_descriptor`); edits send [`WidgetEvent::TextFieldChanged`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextField {
    geometry: Rect,
    text: String,
    style: TextFieldStyle,
    password: bool,
    max_characters: usize,
}

impl TextField {
    /// An empty entry field with no length limit.
    #[must_use]
    pub fn new(geometry: Rect) -> Self {
        Self {
            geometry,
            text: String::new(),
            style: TextFieldStyle::Entry,
            password: false,
            max_characters: 0,
        }
    }

    /// The starting text.
    #[must_use]
    pub fn text(mut self, text: &str) -> Self {
        text.clone_into(&mut self.text);
        self
    }

    /// How the field looks.
    #[must_use]
    pub fn style(mut self, style: TextFieldStyle) -> Self {
        self.style = style;
        self
    }

    /// Draw the text as `*`s (the descriptor still holds the real text).
    #[must_use]
    pub fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    /// The most characters the user can type; 0 (the default) for no limit, in which case the
    /// property isn't set at all.
    #[must_use]
    pub fn max_characters(mut self, max_characters: usize) -> Self {
        self.max_characters = max_characters;
        self
    }

    /// Create it inside `parent`.
    ///
    /// # Errors
    ///
    /// - [`WidgetError::Destroyed`] if `parent` has been destroyed.
    /// - [`WidgetError::ContainsNul`] if the text contains a NUL byte.
    /// - [`WidgetError::CreateFailed`] if X-Plane doesn't create it.
    pub fn create(&self, parent: &WidgetRef) -> Result<WidgetRef, WidgetError> {
        let field = parent.create_child(WidgetClass::TextField, self.geometry, "", true)?;
        field.set_property_raw(TEXT_FIELD_TYPE, property_value(self.style.as_raw()))?;
        field.set_property_raw(PASSWORD_MODE, isize::from(self.password))?;
        if self.max_characters > 0 {
            // A limit too big for `isize` is no limit in practice.
            let max = isize::try_from(self.max_characters).unwrap_or(isize::MAX);
            field.set_property_raw(MAX_CHARACTERS, max)?;
        }
        // The text goes in last: in X-Plane 12.4.4 a field created with text read back empty once
        // its properties were set (seen in the test bench, plan 20), so no property change may
        // follow it.
        field.set_descriptor(&self.text)?;
        Ok(field)
    }
}

/// A scroll bar or slider with a range of whole numbers; dragging it sends
/// [`WidgetEvent::ScrollBarMoved`], continuously.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollBar {
    geometry: Rect,
    style: ScrollBarStyle,
    min: i32,
    max: i32,
    position: i32,
    page_amount: i32,
}

impl ScrollBar {
    /// A scroll bar from `min` to `max`, at `min`, moving 1 per click beside the thumb.
    #[must_use]
    pub fn new(geometry: Rect, min: i32, max: i32) -> Self {
        Self {
            geometry,
            style: ScrollBarStyle::ScrollBar,
            min,
            max,
            position: min,
            page_amount: 1,
        }
    }

    /// Draw it as a slider, without arrows.
    #[must_use]
    pub fn slider(mut self) -> Self {
        self.style = ScrollBarStyle::Slider;
        self
    }

    /// The starting position.
    #[must_use]
    pub fn position(mut self, position: i32) -> Self {
        self.position = position;
        self
    }

    /// How far a click beside the thumb moves it (the arrows always move it 1).
    #[must_use]
    pub fn page_amount(mut self, page_amount: i32) -> Self {
        self.page_amount = page_amount;
        self
    }

    /// Create it inside `parent`.
    ///
    /// # Errors
    ///
    /// - [`WidgetError::Destroyed`] if `parent` has been destroyed.
    /// - [`WidgetError::CreateFailed`] if X-Plane doesn't create it.
    pub fn create(&self, parent: &WidgetRef) -> Result<WidgetRef, WidgetError> {
        let bar = parent.create_child(WidgetClass::ScrollBar, self.geometry, "", true)?;
        bar.set_property_raw(SCROLL_BAR_TYPE, property_value(self.style.as_raw()))?;
        bar.set_scroll_range(self.min, self.max)?;
        bar.set_property_raw(SCROLL_PAGE_AMOUNT, property_value(self.page_amount))?;
        bar.set_scroll_position(self.position)?;
        Ok(bar)
    }
}

/// A line of static text: a label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caption {
    text: String,
    geometry: Rect,
    lit: bool,
}

impl Caption {
    /// A caption showing `text`.
    #[must_use]
    pub fn new(text: &str, geometry: Rect) -> Self {
        Self {
            text: text.to_owned(),
            geometry,
            lit: false,
        }
    }

    /// Draw it lit: for captions on a [`SubWindowStyle::Screen`].
    #[must_use]
    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    /// Create it inside `parent`.
    ///
    /// # Errors
    ///
    /// - [`WidgetError::Destroyed`] if `parent` has been destroyed.
    /// - [`WidgetError::ContainsNul`] if the text contains a NUL byte.
    /// - [`WidgetError::CreateFailed`] if X-Plane doesn't create it.
    pub fn create(&self, parent: &WidgetRef) -> Result<WidgetRef, WidgetError> {
        let caption = parent.create_child(WidgetClass::Caption, self.geometry, &self.text, true)?;
        caption.set_property_raw(CAPTION_LIT, isize::from(self.lit))?;
        Ok(caption)
    }
}

/// A progress bar, filled from `min` (empty) to `max` (full).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressBar {
    geometry: Rect,
    min: i32,
    max: i32,
    position: i32,
}

impl ProgressBar {
    /// An empty progress bar from `min` to `max`.
    #[must_use]
    pub fn new(geometry: Rect, min: i32, max: i32) -> Self {
        Self {
            geometry,
            min,
            max,
            position: min,
        }
    }

    /// The starting position.
    #[must_use]
    pub fn position(mut self, position: i32) -> Self {
        self.position = position;
        self
    }

    /// Create it inside `parent`.
    ///
    /// # Errors
    ///
    /// - [`WidgetError::Destroyed`] if `parent` has been destroyed.
    /// - [`WidgetError::CreateFailed`] if X-Plane doesn't create it.
    pub fn create(&self, parent: &WidgetRef) -> Result<WidgetRef, WidgetError> {
        let bar = parent.create_child(WidgetClass::Progress, self.geometry, "", true)?;
        bar.set_progress_range(self.min, self.max)?;
        bar.set_progress_position(self.position)?;
        Ok(bar)
    }
}

// ----------------------------------------------------------------------------
// Class operations

/// Operations for the standard classes' own properties. They work on any widget (X-Plane stores
/// any property on any widget), but only mean something on the class named in each.
impl WidgetRef {
    /// Whether a check box or radio button is checked.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn is_checked(&self) -> Result<bool, WidgetError> {
        Ok(self
            .property_raw(BUTTON_STATE)?
            .is_some_and(|state| state != 0))
    }

    /// Check or uncheck a check box or radio button. Doesn't send
    /// [`WidgetEvent::ButtonStateChanged`]: that's only for the user's clicks.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn set_checked(&self, checked: bool) -> Result<(), WidgetError> {
        self.set_property_raw(BUTTON_STATE, isize::from(checked))
    }

    /// A scroll bar's position.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn scroll_position(&self) -> Result<i32, WidgetError> {
        property_i32(self, SCROLL_POSITION)
    }

    /// Move a scroll bar's thumb.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn set_scroll_position(&self, position: i32) -> Result<(), WidgetError> {
        self.set_property_raw(SCROLL_POSITION, property_value(position))
    }

    /// A scroll bar's range, `(min, max)`.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn scroll_range(&self) -> Result<(i32, i32), WidgetError> {
        Ok((
            property_i32(self, SCROLL_MIN)?,
            property_i32(self, SCROLL_MAX)?,
        ))
    }

    /// Set a scroll bar's range.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn set_scroll_range(&self, min: i32, max: i32) -> Result<(), WidgetError> {
        self.set_property_raw(SCROLL_MIN, property_value(min))?;
        self.set_property_raw(SCROLL_MAX, property_value(max))
    }

    /// A progress bar's position.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn progress_position(&self) -> Result<i32, WidgetError> {
        property_i32(self, PROGRESS_POSITION)
    }

    /// Set a progress bar's position.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn set_progress_position(&self, position: i32) -> Result<(), WidgetError> {
        self.set_property_raw(PROGRESS_POSITION, property_value(position))
    }

    /// A progress bar's range, `(min, max)`.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn progress_range(&self) -> Result<(i32, i32), WidgetError> {
        Ok((
            property_i32(self, PROGRESS_MIN)?,
            property_i32(self, PROGRESS_MAX)?,
        ))
    }

    /// Set a progress bar's range.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn set_progress_range(&self, min: i32, max: i32) -> Result<(), WidgetError> {
        self.set_property_raw(PROGRESS_MIN, property_value(min))?;
        self.set_property_raw(PROGRESS_MAX, property_value(max))
    }

    /// A text field's selection, `(start, end)`, as character positions from 0; equal when it's
    /// just the insertion point.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn text_selection(&self) -> Result<(usize, usize), WidgetError> {
        let position = |property| {
            property_i32(self, property).map(|value| usize::try_from(value).unwrap_or(0))
        };
        Ok((
            position(TEXT_SELECTION_START)?,
            position(TEXT_SELECTION_END)?,
        ))
    }

    /// Select characters `start..end` of a text field (or put the insertion point at `start`, if
    /// they're equal).
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn set_text_selection(&self, start: usize, end: usize) -> Result<(), WidgetError> {
        let value = |position: usize| isize::try_from(position).unwrap_or(isize::MAX);
        self.set_property_raw(TEXT_SELECTION_START, value(start))?;
        self.set_property_raw(TEXT_SELECTION_END, value(end))
    }
}

// ----------------------------------------------------------------------------
// Events

/// What the user did, decoded from the standard widgets' messages. See the module docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetEvent {
    /// A push button was clicked and released over it.
    PushButtonPressed {
        /// The button.
        button: WidgetRef,
    },
    /// A check box or radio button was clicked and its state changed.
    ButtonStateChanged {
        /// The button.
        button: WidgetRef,
        /// Its new state.
        checked: bool,
    },
    /// The user changed a text field's text.
    TextFieldChanged {
        /// The text field.
        field: WidgetRef,
    },
    /// A scroll bar's thumb moved (sent continuously while it's dragged).
    ScrollBarMoved {
        /// The scroll bar.
        scroll_bar: WidgetRef,
    },
    /// A main window's close box was clicked. The window stays open: hide it (or drop its
    /// `Widget`) to close it.
    CloseButtonPushed,
    /// Any other message, or one about a widget this plugin didn't create.
    Other(RawWidgetMessage),
}

impl WidgetEvent {
    /// Decode a message. The standard widgets put the widget the event is about in parameter 1.
    #[must_use]
    pub fn from_raw(raw: RawWidgetMessage) -> Self {
        // Parameter 1 holds the widget's ID; look it up rather than trust it.
        let about = || {
            let address = raw.param1.cast_unsigned();
            WidgetRef::from_raw_id(std::ptr::with_exposed_provenance_mut::<c_void>(address))
        };
        let event = match raw.message {
            MSG_CLOSE_BUTTON_PUSHED => Some(Self::CloseButtonPushed),
            MSG_PUSH_BUTTON_PRESSED => about().map(|button| Self::PushButtonPressed { button }),
            MSG_BUTTON_STATE_CHANGED => about().map(|button| Self::ButtonStateChanged {
                button,
                checked: raw.param2 != 0,
            }),
            MSG_TEXT_FIELD_CHANGED => about().map(|field| Self::TextFieldChanged { field }),
            MSG_SCROLL_BAR_MOVED => about().map(|scroll_bar| Self::ScrollBarMoved { scroll_bar }),
            _ => None,
        };
        event.unwrap_or(Self::Other(raw))
    }
}

impl WidgetRef {
    /// Set the closure that receives this widget's events (its own, and its children's, which
    /// travel up the tree), replacing its `on_message` closure. Return
    /// [`MessageHandled::Handled`] for the events it deals with.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn on_event(
        &self,
        mut callback: impl FnMut(WidgetEvent, Self) -> MessageHandled + 'static,
    ) -> Result<(), WidgetError> {
        self.on_message(move |widget, raw| callback(WidgetEvent::from_raw(raw), widget))
    }

    /// Like [`on_event`](Self::on_event), but calls a method on the plugin struct `T` (marked
    /// `#[xplm_plugin]`), e.g. `on_event_plugin_fn::<MyPlugin>(MyPlugin::on_dialog)`.
    ///
    /// If the plugin can't be reached (not loaded, or already in use: a message X-Plane sends
    /// while plugin code is running, e.g. from `set_descriptor`), the event is passed on as not
    /// handled, and logged unless it's [`WidgetEvent::Other`].
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn on_event_plugin_fn<T: PluginState>(
        &self,
        handler: fn(&mut T, WidgetEvent, Self) -> MessageHandled,
    ) -> Result<(), WidgetError> {
        self.on_event(move |event, widget| {
            match T::with_state(|plugin| handler(plugin, event, widget)) {
                Ok(outcome) => outcome,
                Err(err) => {
                    // `Other` covers drawing and mouse-over messages, many a second: don't
                    // log those.
                    if !matches!(event, WidgetEvent::Other(_)) {
                        log_state_error("widget event", err);
                    }
                    MessageHandled::NotHandled
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wrappers::xplmwrap_widgets::test_support::FakeId;

    fn raw(message: c_int, widget: &WidgetRef, param2: isize) -> RawWidgetMessage {
        RawWidgetMessage {
            message,
            param1: widget.as_raw().expose_provenance().cast_signed(),
            param2,
        }
    }

    #[test]
    fn widget_classes_round_trip() {
        for &class in WidgetClass::ALL {
            assert_eq!(WidgetClass::from_raw(class.as_raw()), Some(class));
        }
        // 0 is `xpWidgetClass_None` and 7 the general graphics class; neither is wrapped.
        assert_eq!(WidgetClass::from_raw(0), None);
        assert_eq!(WidgetClass::from_raw(7), None);
    }

    #[test]
    fn style_enums_round_trip() {
        for &style in MainWindowStyle::ALL {
            assert_eq!(MainWindowStyle::from_raw(style.as_raw()), Some(style));
        }
        for &style in SubWindowStyle::ALL {
            assert_eq!(SubWindowStyle::from_raw(style.as_raw()), Some(style));
        }
        for &kind in ButtonType::ALL {
            assert_eq!(ButtonType::from_raw(kind.as_raw()), Some(kind));
        }
        for &behavior in ButtonBehavior::ALL {
            assert_eq!(ButtonBehavior::from_raw(behavior.as_raw()), Some(behavior));
        }
        for &style in TextFieldStyle::ALL {
            assert_eq!(TextFieldStyle::from_raw(style.as_raw()), Some(style));
        }
        for &style in ScrollBarStyle::ALL {
            assert_eq!(ScrollBarStyle::from_raw(style.as_raw()), Some(style));
        }
    }

    #[test]
    fn button_shortcuts_pick_look_and_behaviour() {
        let at = Rect::default();
        let push = Button::push("OK", at);
        assert_eq!(
            (push.kind, push.behavior),
            (ButtonType::PushButton, ButtonBehavior::PushButton)
        );
        let check = Button::check_box("On", at);
        assert_eq!(
            (check.kind, check.behavior),
            (ButtonType::CheckOrRadio, ButtonBehavior::CheckBox)
        );
        let radio = Button::radio("A", at);
        assert_eq!(
            (radio.kind, radio.behavior),
            (ButtonType::CheckOrRadio, ButtonBehavior::RadioButton)
        );
    }

    #[test]
    fn standard_messages_decode_to_events() {
        let fake = FakeId::new();
        let widget = fake.register(false);
        assert_eq!(
            WidgetEvent::from_raw(raw(MSG_PUSH_BUTTON_PRESSED, &widget, 0)),
            WidgetEvent::PushButtonPressed { button: widget }
        );
        assert_eq!(
            WidgetEvent::from_raw(raw(MSG_BUTTON_STATE_CHANGED, &widget, 1)),
            WidgetEvent::ButtonStateChanged {
                button: widget,
                checked: true
            }
        );
        assert_eq!(
            WidgetEvent::from_raw(raw(MSG_TEXT_FIELD_CHANGED, &widget, 0)),
            WidgetEvent::TextFieldChanged { field: widget }
        );
        assert_eq!(
            WidgetEvent::from_raw(raw(MSG_SCROLL_BAR_MOVED, &widget, 0)),
            WidgetEvent::ScrollBarMoved { scroll_bar: widget }
        );
        assert_eq!(
            WidgetEvent::from_raw(raw(MSG_CLOSE_BUTTON_PUSHED, &widget, 0)),
            WidgetEvent::CloseButtonPushed
        );
    }

    #[test]
    fn events_about_unknown_widgets_stay_raw() {
        // A push button this plugin didn't create (or one already destroyed).
        let fake = FakeId::new();
        let message = RawWidgetMessage {
            message: MSG_PUSH_BUTTON_PRESSED,
            param1: fake.id().as_ptr().expose_provenance().cast_signed(),
            param2: 0,
        };
        assert_eq!(WidgetEvent::from_raw(message), WidgetEvent::Other(message));
    }

    #[test]
    fn core_messages_are_other_events() {
        let message = RawWidgetMessage {
            message: crate::wrappers::xplmwrap_widget_defs::WidgetMessage::Draw.as_raw(),
            param1: 0,
            param2: 0,
        };
        assert_eq!(WidgetEvent::from_raw(message), WidgetEvent::Other(message));
    }
}
