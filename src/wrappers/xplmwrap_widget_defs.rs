//! Wrappers for the `XPWidgetDefs.h` header file: the message, dispatch mode and property numbers
//! the widget API uses.
//!
//! The widgets themselves are in `xplmwrap_widgets` (`Widget`, `WidgetRef`); the standard widget
//! classes and their own messages and properties are in `xplmwrap_standard_widgets`.
//!
//! Not wrapped: `XPMouseState_t`, `XPKeyState_t` and `XPWidgetGeometryChange_t`, the structs some
//! messages point to in their parameters. A raw message ([`RawWidgetMessage`]) passes its
//! parameters on as numbers.

use xplm_oxide_sys::xp_widget_defs as defs;

raw_enum! {
    /// A message the widget library sends to a widget's callbacks (`XPWidgetMessage`).
    ///
    /// Only the messages the core library defines; the standard widgets add their own, and
    /// plugins can define more from `xpMsg_UserStart` (10 000) up. A [`RawWidgetMessage`] carries
    /// any of them.
    pub enum WidgetMessage: defs::XPWidgetMessage {
        /// The widget was created, or a callback was added to it (param 1: 1 if added).
        Create = defs::xpMsg_Create.cast_signed(),
        /// The widget is being destroyed (param 1: 1 if its parent is being destroyed with it).
        Destroy = defs::xpMsg_Destroy.cast_signed(),
        /// Draw the widget and its children, clipping and all.
        Paint = defs::xpMsg_Paint.cast_signed(),
        /// Draw the widget itself (sent when nothing handled `Paint`).
        Draw = defs::xpMsg_Draw.cast_signed(),
        /// A key was pressed while the widget had keyboard focus (param 1: an `XPKeyState_t *`).
        KeyPress = defs::xpMsg_KeyPress.cast_signed(),
        /// The widget is being offered keyboard focus; handle it to accept.
        KeyTakeFocus = defs::xpMsg_KeyTakeFocus.cast_signed(),
        /// The widget lost keyboard focus.
        KeyLoseFocus = defs::xpMsg_KeyLoseFocus.cast_signed(),
        /// A mouse button went down over the widget (param 1: an `XPMouseState_t *`).
        MouseDown = defs::xpMsg_MouseDown.cast_signed(),
        /// The mouse moved with the button held, after a handled `MouseDown`.
        MouseDrag = defs::xpMsg_MouseDrag.cast_signed(),
        /// The mouse button was released, after a handled `MouseDown`.
        MouseUp = defs::xpMsg_MouseUp.cast_signed(),
        /// The widget's geometry changed (param 2: an `XPWidgetGeometryChange_t *`).
        Reshape = defs::xpMsg_Reshape.cast_signed(),
        /// The part of the widget inside its parents changed.
        ExposedChanged = defs::xpMsg_ExposedChanged.cast_signed(),
        /// A child was placed in the widget (param 1: the child's ID).
        AcceptChild = defs::xpMsg_AcceptChild.cast_signed(),
        /// A child was taken out of the widget (param 1: the child's ID).
        LoseChild = defs::xpMsg_LoseChild.cast_signed(),
        /// The widget was placed in a parent (param 1: the parent's ID).
        AcceptParent = defs::xpMsg_AcceptParent.cast_signed(),
        /// The widget, or one of its parents, was shown.
        Shown = defs::xpMsg_Shown.cast_signed(),
        /// The widget, or one of its parents, was hidden.
        Hidden = defs::xpMsg_Hidden.cast_signed(),
        /// The widget's descriptor (its text) changed.
        DescriptorChanged = defs::xpMsg_DescriptorChanged.cast_signed(),
        /// One of the widget's properties changed (param 1: the property, param 2: the value).
        PropertyChanged = defs::xpMsg_PropertyChanged.cast_signed(),
        /// The mouse wheel turned over the widget (param 1: an `XPMouseState_t *`).
        MouseWheel = defs::xpMsg_MouseWheel.cast_signed(),
        /// The mouse is over the widget; it may choose the cursor (param 1: an `XPMouseState_t *`).
        CursorAdjust = defs::xpMsg_CursorAdjust.cast_signed(),
    }
}

raw_enum! {
    /// Which widgets a message sent with `WidgetRef::send_message` reaches (`XPDispatchMode`).
    pub enum DispatchMode: defs::XPDispatchMode {
        /// Only the widget it's sent to.
        Direct = defs::xpMode_Direct.cast_signed(),
        /// The widget, then its parent, and so on up, until one handles it.
        UpChain = defs::xpMode_UpChain.cast_signed(),
        /// The widget and every widget under it.
        Recursive = defs::xpMode_Recursive.cast_signed(),
        /// The widget only, but every one of its callbacks, even after one handles it.
        DirectAllCallbacks = defs::xpMode_DirectAllCallbacks.cast_signed(),
        /// The widget only, and only its most recently added callback.
        Once = defs::xpMode_Once.cast_signed(),
    }
}

raw_enum! {
    /// A property every widget has (`XPWidgetPropertyID`).
    ///
    /// The standard widgets add their own (`xplmwrap_standard_widgets`), and plugins can define
    /// more from [`WIDGET_PROPERTY_USER_START`] up; the raw property methods take any number.
    pub enum WidgetProperty: defs::XPWidgetPropertyID {
        /// A value for the plugin's own use.
        Refcon = defs::xpProperty_Refcon.cast_signed(),
        /// Set while the widget is being dragged (used by the widget utilities).
        Dragging = defs::xpProperty_Dragging.cast_signed(),
        /// The drag's x offset (used by the widget utilities).
        DragXOff = defs::xpProperty_DragXOff.cast_signed(),
        /// The drag's y offset (used by the widget utilities).
        DragYOff = defs::xpProperty_DragYOff.cast_signed(),
        /// Whether the widget is highlighted.
        Hilited = defs::xpProperty_Hilited.cast_signed(),
        /// A C++ object attached to the widget (for C++ wrappers; not used by this crate).
        Object = defs::xpProperty_Object.cast_signed(),
        /// Whether the widget clips drawing to its bounds.
        Clip = defs::xpProperty_Clip.cast_signed(),
        /// Whether the widget is enabled (accepts input); widgets start enabled.
        Enabled = defs::xpProperty_Enabled.cast_signed(),
    }
}

/// The first property number free for plugins' own properties (`xpProperty_UserStart`).
pub const WIDGET_PROPERTY_USER_START: defs::XPWidgetPropertyID =
    defs::xpProperty_UserStart.cast_signed();

/// The first message number free for plugins' own messages (`xpMsg_UserStart`).
pub const WIDGET_MESSAGE_USER_START: defs::XPWidgetMessage = defs::xpMsg_UserStart.cast_signed();

/// A message as X-Plane delivers it to a widget callback: its number and two parameters, whose
/// meaning depends on the message (see [`WidgetMessage`]'s variants).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RawWidgetMessage {
    /// The message number (`XPWidgetMessage`).
    pub message: defs::XPWidgetMessage,
    /// The first parameter.
    pub param1: isize,
    /// The second parameter.
    pub param2: isize,
}

impl RawWidgetMessage {
    /// The message, if it's one the core library defines; `None` for the standard widgets' own
    /// messages and plugin-defined ones.
    #[must_use]
    pub const fn known(&self) -> Option<WidgetMessage> {
        WidgetMessage::from_raw(self.message)
    }
}

/// What a widget callback did with a message: X-Plane passes an unhandled message on to the
/// widget's older callbacks (and, for some dispatch modes, to its parent).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageHandled {
    /// The callback dealt with it; stop here.
    Handled,
    /// The callback didn't; pass it on.
    NotHandled,
}

impl MessageHandled {
    /// From the `int` a widget callback (or `XPSendMessageToWidget`) returns: non-zero is handled.
    pub(crate) const fn from_raw(raw: std::os::raw::c_int) -> Self {
        if raw == 0 {
            Self::NotHandled
        } else {
            Self::Handled
        }
    }

    /// As the `int` a widget callback returns.
    pub(crate) const fn as_raw(self) -> std::os::raw::c_int {
        match self {
            Self::Handled => 1,
            Self::NotHandled => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widget_messages_round_trip() {
        for &message in WidgetMessage::ALL {
            assert_eq!(WidgetMessage::from_raw(message.as_raw()), Some(message));
        }
        // 0 is `xpMsg_None`, which is never sent, so it isn't wrapped.
        assert_eq!(WidgetMessage::from_raw(0), None);
    }

    #[test]
    fn dispatch_modes_round_trip() {
        for &mode in DispatchMode::ALL {
            assert_eq!(DispatchMode::from_raw(mode.as_raw()), Some(mode));
        }
    }

    #[test]
    fn widget_properties_round_trip() {
        for &property in WidgetProperty::ALL {
            assert_eq!(WidgetProperty::from_raw(property.as_raw()), Some(property));
        }
        assert_eq!(WidgetProperty::from_raw(WIDGET_PROPERTY_USER_START), None);
    }

    #[test]
    fn standard_and_user_messages_are_not_core_messages() {
        // 1300 is the standard push button's `xpMsg_PushButtonPressed`.
        for number in [1300, WIDGET_MESSAGE_USER_START] {
            let raw = RawWidgetMessage {
                message: number,
                param1: 0,
                param2: 0,
            };
            assert_eq!(raw.known(), None);
        }
    }

    #[test]
    fn handled_is_one_and_not_handled_zero() {
        assert_eq!(MessageHandled::Handled.as_raw(), 1);
        assert_eq!(MessageHandled::NotHandled.as_raw(), 0);
    }
}
