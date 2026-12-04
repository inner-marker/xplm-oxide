//! Wrappers for the `XPWidgetUtils.h` header file: helpers for moving widgets, keeping a
//! window's layout when it's resized, and giving keyboard focus back to X-Plane.
//!
//! They're methods on `WidgetRef`: [`WidgetRef::move_by`], [`WidgetRef::keep_children_in_place`]
//! and [`WidgetRef::defocus_keyboard_on_click`].
//!
//! Not wrapped: `XPUCreateWidgets` (the builders in `xplmwrap_standard_widgets` do its job),
//! `XPUSelectIfNeeded` and `XPUDragWidget`. See `PROGRESS.md`.

use std::ffi::{c_int, c_void};
use std::ptr::NonNull;

use xplm_oxide_sys::xp_widget_utils as utils;

use crate::wrappers::xplmwrap_widget_defs::{MessageHandled, RawWidgetMessage};
use crate::wrappers::xplmwrap_widgets::{WidgetError, WidgetRef, set_defocus_keyboard};

impl WidgetRef {
    /// Move the widget and its children by `dx` boxels right and `dy` up, without resizing it.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn move_by(&self, dx: i32, dy: i32) -> Result<(), WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        unsafe { utils::XPUMoveWidgetBy(id, dx, dy) };
        Ok(())
    }

    /// Keep the widget's children where they are, relative to its **bottom-left** corner, when
    /// it's resized (`XPUFixedLayout`). Use it on a window that can be resized, e.g. one popped
    /// out into its own OS window: making the window taller adds space above the children. It
    /// stays on for the widget's life.
    ///
    /// The SDK header only says "fixed position relative to itself"; bottom-left is what X-Plane
    /// does (seen in-sim, plan 20).
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn keep_children_in_place(&self) -> Result<(), WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live, and `XPUFixedLayout` is the SDK's own widget callback, made to be
        // added this way. It needs no state of ours.
        unsafe { xplm_oxide_sys::xp_widgets::XPAddWidgetCallback(id, Some(utils::XPUFixedLayout)) };
        Ok(())
    }

    /// When the widget is clicked, give keyboard focus back to X-Plane (`XPUDefocusKeyboard`),
    /// so typing stops going to a text field. With `eat_click`, the click then goes no further;
    /// without it, the widget (and its closure) still sees it. `None` turns it off.
    ///
    /// Typical use: on a window's background, so clicking outside its text fields ends editing.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn defocus_keyboard_on_click(&self, eat_click: Option<bool>) -> Result<(), WidgetError> {
        set_defocus_keyboard(*self, eat_click)
    }
}

/// Run `XPUDefocusKeyboard` for a message to a widget that asked for it. Called by the widget
/// trampoline, first, as the SDK requires ("called from your widget function").
pub(crate) fn defocus_keyboard(
    id: NonNull<c_void>,
    raw: RawWidgetMessage,
    eat_click: bool,
) -> MessageHandled {
    // SAFETY: `id` is the live widget X-Plane is sending `raw` to; the message and parameters are
    // passed back exactly as X-Plane gave them.
    let handled = unsafe {
        utils::XPUDefocusKeyboard(
            raw.message,
            id.as_ptr(),
            raw.param1,
            raw.param2,
            c_int::from(eat_click),
        )
    };
    MessageHandled::from_raw(handled)
}
