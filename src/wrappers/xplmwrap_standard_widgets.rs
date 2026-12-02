//! Wrappers for the `XPStandardWidgets.h` header file: the widget classes X-Plane provides
//! (windows, buttons, text fields, scroll bars, captions, progress bars).
//!
//! Create them with `Widget::create_root` and `WidgetRef::create_child` (`xplmwrap_widgets`).
//!
//! Not wrapped: the general graphics class (`xpWidgetClass_GeneralGraphics`), which shows one of a
//! fixed set of icons; see `PROGRESS.md`.

use xplm_oxide_sys::xp_standard_widgets as std_widgets;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widget_classes_round_trip() {
        for &class in WidgetClass::ALL {
            assert_eq!(WidgetClass::from_raw(class.as_raw()), Some(class));
        }
        // 0 is `xpWidgetClass_None` and 7 the general graphics class; neither is wrapped.
        assert_eq!(WidgetClass::from_raw(0), None);
        assert_eq!(WidgetClass::from_raw(7), None);
    }
}
