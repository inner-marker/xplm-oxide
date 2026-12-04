//! Wrappers for the `XPWidgets.h` header file: X-Plane's native UI toolkit.
//!
//! A widget is a window, button, text field or other piece of UI. Widgets form trees: a **root**
//! widget (usually a main window) and its children. Create a root with [`Widget::create_root`],
//! and children with [`WidgetRef::create_child`]; the standard classes are listed in
//! `WidgetClass` (`xplmwrap_standard_widgets`).
//!
//! # Handles
//!
//! X-Plane destroys a widget's children when it destroys the widget, and passing X-Plane a
//! destroyed widget's ID can crash it. So:
//!
//! - [`Widget`] **owns** a root widget. Dropping it destroys the widget and all its children.
//! - [`WidgetRef`] is a `Copy` handle to any widget this plugin created, root or child, to keep
//!   wherever it's needed. **Every method checks the widget still exists** first, and returns
//!   [`WidgetError::Destroyed`] if it doesn't, rather than calling X-Plane. A widget X-Plane
//!   creates later at the same address doesn't make an old handle valid again.
//!
//! The check works because this crate adds its own callback to every widget it creates, which
//! sees each widget's destroy message. Handles aren't `Send`: use them on the main thread.
//!
//! # Messages
//!
//! X-Plane tells widgets about clicks, keys, changes and so on with messages.
//! [`WidgetRef::on_message`] sets a closure that receives every message sent to one widget, as a
//! [`RawWidgetMessage`]. It
//! runs inside `catch_panic`, and isn't called again while it's running (a message X-Plane sends
//! from inside it, to the same widget, is passed on as not handled). It's freed when the widget is
//! destroyed, after it has seen the `Destroy` message; it may drop the widget's own [`Widget`].
//!
//! # Not wrapped
//!
//! `XPCreateCustomWidget` and `XPGetWidgetClassFunc` (custom widget classes), and
//! `XPGetWidgetForLocation`. See `PROGRESS.md`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CString, c_char, c_int, c_void};
use std::fmt;
use std::ops::Deref;
use std::ptr::{self, NonNull};
use std::rc::Rc;

use xplm_oxide_sys::xp_widgets as xpw;

use crate::utils::{c_buf_to_string, catch_panic, len_to_c_int};
use crate::wrappers::xplmwrap_display::Rect;
#[cfg(feature = "xplm440")]
use crate::wrappers::xplmwrap_display::WindowRef;
use crate::wrappers::xplmwrap_standard_widgets::WidgetClass;
use crate::wrappers::xplmwrap_widget_defs::{
    DispatchMode, MessageHandled, RawWidgetMessage, WidgetMessage, WidgetProperty,
};

/// Why a widget operation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetError {
    /// The widget has been destroyed (with its root, or by its owner being dropped).
    Destroyed,
    /// X-Plane didn't create the widget (`XPCreateWidget` returned null).
    CreateFailed,
    /// The text contains a NUL byte, so it can't be passed to X-Plane.
    ContainsNul,
    /// A root widget can't be placed inside another widget (the SDK forbids it).
    IsRoot,
}

impl fmt::Display for WidgetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Destroyed => f.write_str("the widget has been destroyed"),
            Self::CreateFailed => f.write_str("X-Plane couldn't create the widget"),
            Self::ContainsNul => f.write_str("widget text contains a NUL byte"),
            Self::IsRoot => f.write_str("a root widget can't be placed inside another widget"),
        }
    }
}

impl std::error::Error for WidgetError {}

// ----------------------------------------------------------------------------
// The registry of live widgets

/// The closure [`WidgetRef::on_message`] sets.
type MessageCallback = Box<dyn FnMut(WidgetRef, RawWidgetMessage) -> MessageHandled>;

/// What the crate knows about one live widget.
struct Entry {
    /// Distinguishes this widget from earlier ones X-Plane created at the same address.
    generation: u64,
    /// Created as a root (`XPCreateWidget`'s `inIsRoot`), so it can't be placed in a parent.
    is_root: bool,
    /// `Some(eat_click)` to run `XPUDefocusKeyboard` on each message (`defocus_keyboard_on_click`
    /// in `xplmwrap_widget_utils`).
    defocus_keyboard: Option<bool>,
    /// The plugin's closure, if it set one. Shared so a running closure stays alive if the
    /// widget is destroyed (or the closure replaced) while it runs.
    on_message: Option<Rc<RefCell<MessageCallback>>>,
}

/// Every widget this plugin created that X-Plane hasn't destroyed, by address.
#[derive(Default)]
struct Registry {
    widgets: HashMap<usize, Entry>,
    /// The next generation to hand out; never reused.
    next_generation: u64,
}

thread_local! {
    static REGISTRY: RefCell<Registry> = RefCell::new(Registry::default());
}

/// The registry key for a widget ID.
fn key(id: NonNull<c_void>) -> usize {
    id.as_ptr().addr()
}

/// Record a newly created widget and return its handle. Replaces any entry left at the same
/// address (X-Plane reuses addresses after a destroy).
pub(crate) fn register(id: NonNull<c_void>, is_root: bool) -> WidgetRef {
    let (generation, stale) = REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        let generation = registry.next_generation;
        registry.next_generation = generation.saturating_add(1);
        let stale = registry.widgets.insert(
            key(id),
            Entry {
                generation,
                is_root,
                defocus_keyboard: None,
                on_message: None,
            },
        );
        (generation, stale)
    });
    // Dropped outside the borrow: a stale closure's captures may call back into the registry.
    drop(stale);
    WidgetRef { id, generation }
}

/// The handle for a widget ID this plugin created, if it's still alive.
fn lookup(id: NonNull<c_void>) -> Option<WidgetRef> {
    REGISTRY.with(|registry| {
        registry
            .borrow()
            .widgets
            .get(&key(id))
            .map(|entry| WidgetRef {
                id,
                generation: entry.generation,
            })
    })
}

/// Forget a widget X-Plane is destroying. Its closure is dropped here unless it's running, in
/// which case the running call's clone frees it when it returns.
fn forget(id: NonNull<c_void>) {
    let removed = REGISTRY.with(|registry| registry.borrow_mut().widgets.remove(&key(id)));
    // Dropped outside the borrow: the closure's captures (even a `Widget`) may call X-Plane,
    // which may send messages back here.
    drop(removed);
}

/// Set (or clear, with `None`) whether a widget runs `XPUDefocusKeyboard`.
pub(crate) fn set_defocus_keyboard(
    widget: WidgetRef,
    eat_click: Option<bool>,
) -> Result<(), WidgetError> {
    REGISTRY.with(
        |registry| match registry.borrow_mut().widgets.get_mut(&key(widget.id)) {
            Some(entry) if entry.generation == widget.generation => {
                entry.defocus_keyboard = eat_click;
                Ok(())
            }
            _ => Err(WidgetError::Destroyed),
        },
    )
}

// ----------------------------------------------------------------------------
// The callback X-Plane calls

/// The `XPWidgetFunc_t` this crate adds to every widget it creates: tracks destruction and runs
/// the plugin's closure.
unsafe extern "C" fn widget_trampoline(
    message: c_int,
    widget: xpw::XPWidgetID,
    param1: isize,
    param2: isize,
) -> c_int {
    catch_panic("widget message", 0, || {
        let raw = RawWidgetMessage {
            message,
            param1,
            param2,
        };
        dispatch(widget, raw).as_raw()
    })
}

/// Run `widget`'s closure for `raw`, and forget the widget if it's being destroyed.
fn dispatch(widget: xpw::XPWidgetID, raw: RawWidgetMessage) -> MessageHandled {
    let Some(id) = NonNull::new(widget) else {
        return MessageHandled::NotHandled;
    };
    // Look up and clone the closure without holding the registry borrow while it runs.
    let Some((widget_ref, defocus_keyboard, callback)) = REGISTRY.with(|registry| {
        registry.borrow().widgets.get(&key(id)).map(|entry| {
            (
                WidgetRef {
                    id,
                    generation: entry.generation,
                },
                entry.defocus_keyboard,
                entry.on_message.clone(),
            )
        })
    }) else {
        return MessageHandled::NotHandled;
    };

    // The SDK's "defocus" behaviour has to be called from the widget's own callback, first.
    if let Some(eat_click) = defocus_keyboard
        && crate::wrappers::xplmwrap_widget_utils::defocus_keyboard(id, raw, eat_click)
            == MessageHandled::Handled
    {
        return MessageHandled::Handled;
    }

    let handled = callback.map_or(MessageHandled::NotHandled, |callback| {
        // Busy: X-Plane sent this message from inside the same closure (e.g. it set the
        // widget's text, and X-Plane reported the change straight away). Pass it on.
        callback
            .try_borrow_mut()
            .map_or(MessageHandled::NotHandled, |mut on_message| {
                on_message(widget_ref, raw)
            })
    });

    if raw.known() == Some(WidgetMessage::Destroy) {
        forget(id);
        // Never claim the destroy message: X-Plane's own class callback still needs it.
        return MessageHandled::NotHandled;
    }
    handled
}

// ----------------------------------------------------------------------------
// Creating widgets

/// Create a widget, register it and add the crate's callback to it.
fn create(
    class: WidgetClass,
    geometry: Rect,
    descriptor: &str,
    visible: bool,
    container: Option<NonNull<c_void>>,
) -> Result<WidgetRef, WidgetError> {
    let c_descriptor = CString::new(descriptor).map_err(|_| WidgetError::ContainsNul)?;
    let is_root = container.is_none();
    let container = container.map_or(ptr::null_mut(), NonNull::as_ptr);
    // SAFETY: `c_descriptor` is a valid C string for the call, and `container` is null (a root)
    // or a live widget (the caller checked it).
    let id = unsafe {
        xpw::XPCreateWidget(
            geometry.left,
            geometry.top,
            geometry.right,
            geometry.bottom,
            c_int::from(visible),
            c_descriptor.as_ptr(),
            c_int::from(is_root),
            container,
            class.as_raw(),
        )
    };
    let id = NonNull::new(id).ok_or(WidgetError::CreateFailed)?;
    let widget = register(id, is_root);
    // SAFETY: `id` was just created. X-Plane sends the trampoline `Create` straight away; the
    // widget is already registered, so it's handled like any other message.
    unsafe { xpw::XPAddWidgetCallback(id.as_ptr(), Some(widget_trampoline)) };
    Ok(widget)
}

/// A root widget this plugin owns, usually a main window. Dropping it destroys the widget and
/// all its children.
///
/// It derefs to [`WidgetRef`], which has all the operations; copy that handle out to keep
/// references to it elsewhere.
///
/// # Examples
///
/// ```no_run
/// use xplm_oxide::prelude::*;
///
/// # fn main() -> Result<(), WidgetError> {
/// let window = Widget::create_root(
///     WidgetClass::MainWindow,
///     Rect::new(100, 500, 400, 300),
///     "Hello",
///     true,
/// )?;
/// window.create_child(WidgetClass::Caption, Rect::new(110, 470, 390, 450), "Hi there", true)?;
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct Widget {
    widget: WidgetRef,
}

impl Widget {
    /// Create a root widget.
    ///
    /// # Errors
    ///
    /// - [`WidgetError::ContainsNul`] if `descriptor` contains a NUL byte.
    /// - [`WidgetError::CreateFailed`] if X-Plane doesn't create it.
    pub fn create_root(
        class: WidgetClass,
        geometry: Rect,
        descriptor: &str,
        visible: bool,
    ) -> Result<Self, WidgetError> {
        create(class, geometry, descriptor, visible, None).map(|widget| Self { widget })
    }

    /// A copyable handle to this widget.
    #[must_use]
    pub fn handle(&self) -> WidgetRef {
        self.widget
    }
}

impl Deref for Widget {
    type Target = WidgetRef;

    fn deref(&self) -> &WidgetRef {
        &self.widget
    }
}

impl Drop for Widget {
    fn drop(&mut self) {
        // Already gone (e.g. destroyed through the raw SDK): nothing to do.
        if let Ok(id) = self.widget.live_id() {
            // SAFETY: `id` is live (just checked). `1` destroys the children too; the
            // trampoline forgets each one as X-Plane sends it `Destroy`.
            unsafe { xpw::XPDestroyWidget(id, 1) };
        }
    }
}

// ----------------------------------------------------------------------------
// Handles

/// A copyable handle to a widget this plugin created. Every method checks the widget still
/// exists, and returns [`WidgetError::Destroyed`] if it doesn't. See the module docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WidgetRef {
    id: NonNull<c_void>,
    generation: u64,
}

impl WidgetRef {
    /// The widget's ID, if it's still alive.
    pub(crate) fn live_id(&self) -> Result<xpw::XPWidgetID, WidgetError> {
        match lookup(self.id) {
            Some(current) if current.generation == self.generation => Ok(self.id.as_ptr()),
            _ => Err(WidgetError::Destroyed),
        }
    }

    /// The handle for a widget ID X-Plane returned, if this plugin created it and it's alive.
    pub(crate) fn from_raw_id(id: xpw::XPWidgetID) -> Option<Self> {
        NonNull::new(id).and_then(lookup)
    }

    /// Whether the widget still exists.
    #[must_use]
    pub fn is_alive(&self) -> bool {
        self.live_id().is_ok()
    }

    /// The raw `XPWidgetID`, for calling the SDK directly. Valid only while the widget is
    /// alive.
    #[must_use]
    pub fn as_raw(&self) -> xpw::XPWidgetID {
        self.id.as_ptr()
    }

    /// Whether this widget was created as a root (with `Widget::create_root`).
    fn is_root(&self) -> bool {
        REGISTRY.with(|registry| {
            registry
                .borrow()
                .widgets
                .get(&key(self.id))
                .is_some_and(|entry| entry.is_root)
        })
    }

    /// Move this widget (and its children) into `parent`, as its last (frontmost) child, or out
    /// of any parent with `None` (it then isn't drawn until placed again). It isn't moved on
    /// screen: set its geometry too.
    ///
    /// A widget moved into another tree is destroyed with that tree.
    ///
    /// # Errors
    ///
    /// - [`WidgetError::Destroyed`] if this widget or `parent` has been destroyed.
    /// - [`WidgetError::IsRoot`] if this widget is a root, which the SDK doesn't allow.
    pub fn place_within(&self, parent: Option<Self>) -> Result<(), WidgetError> {
        let id = self.live_id()?;
        if self.is_root() {
            return Err(WidgetError::IsRoot);
        }
        let parent_id = match parent {
            Some(parent) => parent.live_id()?,
            None => ptr::null_mut(),
        };
        // SAFETY: `id` is live and not a root; `parent_id` is live, or null to take it out.
        unsafe { xpw::XPPlaceWidgetWithin(id, parent_id) };
        Ok(())
    }

    /// Create a widget inside this one.
    ///
    /// # Errors
    ///
    /// - [`WidgetError::Destroyed`] if this widget has been destroyed.
    /// - [`WidgetError::ContainsNul`] if `descriptor` contains a NUL byte.
    /// - [`WidgetError::CreateFailed`] if X-Plane doesn't create it.
    pub fn create_child(
        &self,
        class: WidgetClass,
        geometry: Rect,
        descriptor: &str,
        visible: bool,
    ) -> Result<Self, WidgetError> {
        let parent = self.live_id()?;
        create(class, geometry, descriptor, visible, NonNull::new(parent))
    }

    /// Set the closure that receives every message sent to this widget, replacing any earlier
    /// one. See the module docs for when it runs.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn on_message(
        &self,
        callback: impl FnMut(Self, RawWidgetMessage) -> MessageHandled + 'static,
    ) -> Result<(), WidgetError> {
        let callback: MessageCallback = Box::new(callback);
        let callback = Rc::new(RefCell::new(callback));
        let replaced = REGISTRY.with(|registry| {
            let mut registry = registry.borrow_mut();
            match registry.widgets.get_mut(&key(self.id)) {
                Some(entry) if entry.generation == self.generation => {
                    Ok(entry.on_message.replace(callback))
                }
                _ => Err(WidgetError::Destroyed),
            }
        })?;
        // Dropped outside the borrow, as in `forget`.
        drop(replaced);
        Ok(())
    }

    /// Show the widget. It's only seen if its parents are shown too.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn show(&self) -> Result<(), WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        unsafe { xpw::XPShowWidget(id) };
        Ok(())
    }

    /// Hide the widget, and with it its children.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn hide(&self) -> Result<(), WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        unsafe { xpw::XPHideWidget(id) };
        Ok(())
    }

    /// Whether the user can see the widget: it and all its parents are shown.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn is_visible(&self) -> Result<bool, WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        Ok(unsafe { xpw::XPIsWidgetVisible(id) } != 0)
    }

    /// The widget's bounds, in global desktop boxels.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn geometry(&self) -> Result<Rect, WidgetError> {
        let id = self.live_id()?;
        let mut rect = Rect::default();
        // SAFETY: `id` is live; the four pointers point at writable `c_int`s.
        unsafe {
            xpw::XPGetWidgetGeometry(
                id,
                &raw mut rect.left,
                &raw mut rect.top,
                &raw mut rect.right,
                &raw mut rect.bottom,
            );
        }
        Ok(rect)
    }

    /// Move or resize the widget. Its children don't move with it (see `move_by` in
    /// `xplmwrap_widget_utils`, which moves them too).
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn set_geometry(&self, geometry: Rect) -> Result<(), WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        unsafe {
            xpw::XPSetWidgetGeometry(
                id,
                geometry.left,
                geometry.top,
                geometry.right,
                geometry.bottom,
            );
        }
        Ok(())
    }

    /// The part of the widget inside all its parents: where it can draw and be clicked.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn exposed_geometry(&self) -> Result<Rect, WidgetError> {
        let id = self.live_id()?;
        let mut rect = Rect::default();
        // SAFETY: `id` is live; the four pointers point at writable `c_int`s.
        unsafe {
            xpw::XPGetWidgetExposedGeometry(
                id,
                &raw mut rect.left,
                &raw mut rect.top,
                &raw mut rect.right,
                &raw mut rect.bottom,
            );
        }
        Ok(rect)
    }

    /// The widget's descriptor: a window's title, a button's label, a text field's text.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn descriptor(&self) -> Result<String, WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live; a null buffer asks for the length only.
        let len = unsafe { xpw::XPGetWidgetDescriptor(id, ptr::null_mut(), 0) };
        // Room for the text and its NUL. X-Plane copies at most the buffer's length, and the
        // buffer starts zeroed, so it's NUL-terminated however much X-Plane writes.
        let mut buffer: Vec<c_char> = vec![0; usize::try_from(len).unwrap_or(0).saturating_add(1)];
        // SAFETY: `id` is live; `buffer` holds as many `c_char`s as the length passed.
        let _length = unsafe {
            xpw::XPGetWidgetDescriptor(id, buffer.as_mut_ptr(), len_to_c_int(buffer.len()))
        };
        Ok(c_buf_to_string(&buffer))
    }

    /// Set the widget's descriptor (see [`descriptor`](Self::descriptor)).
    ///
    /// # Errors
    ///
    /// - [`WidgetError::Destroyed`] if the widget has been destroyed.
    /// - [`WidgetError::ContainsNul`] if `text` contains a NUL byte.
    pub fn set_descriptor(&self, text: &str) -> Result<(), WidgetError> {
        let id = self.live_id()?;
        let c_text = CString::new(text).map_err(|_| WidgetError::ContainsNul)?;
        // SAFETY: `id` is live, and `c_text` is a valid C string for the call.
        unsafe { xpw::XPSetWidgetDescriptor(id, c_text.as_ptr()) };
        Ok(())
    }

    /// A core property's value, or `None` if the widget doesn't have it.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn property(&self, property: WidgetProperty) -> Result<Option<isize>, WidgetError> {
        self.property_raw(property.as_raw())
    }

    /// Set a core property.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn set_property(&self, property: WidgetProperty, value: isize) -> Result<(), WidgetError> {
        self.set_property_raw(property.as_raw(), value)
    }

    /// Any property's value by number (a standard widget's, or the plugin's own from
    /// `WIDGET_PROPERTY_USER_START`), or `None` if the widget doesn't have it.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn property_raw(&self, property: c_int) -> Result<Option<isize>, WidgetError> {
        let id = self.live_id()?;
        let mut exists: c_int = 0;
        // SAFETY: `id` is live; `exists` is a writable `c_int`.
        let value = unsafe { xpw::XPGetWidgetProperty(id, property, &raw mut exists) };
        Ok((exists != 0).then_some(value))
    }

    /// Set any property by number (see [`property_raw`](Self::property_raw)).
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn set_property_raw(&self, property: c_int, value: isize) -> Result<(), WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        unsafe { xpw::XPSetWidgetProperty(id, property, value) };
        Ok(())
    }

    /// Whether the widget accepts input. Widgets start enabled.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn is_enabled(&self) -> Result<bool, WidgetError> {
        // A widget that never had the property set is enabled.
        Ok(self
            .property(WidgetProperty::Enabled)?
            .is_none_or(|enabled| enabled != 0))
    }

    /// Enable or disable the widget.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn set_enabled(&self, enabled: bool) -> Result<(), WidgetError> {
        self.set_property(WidgetProperty::Enabled, isize::from(enabled))
    }

    /// The widget's parent, or `None` for a root (or a parent this plugin didn't create).
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn parent(&self) -> Result<Option<Self>, WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        Ok(Self::from_raw_id(unsafe { xpw::XPGetParentWidget(id) }))
    }

    /// The root of the widget's tree (itself, for a root), or `None` if it isn't in a tree with a
    /// root.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn root(&self) -> Result<Option<Self>, WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        Ok(Self::from_raw_id(unsafe { xpw::XPFindRootWidget(id) }))
    }

    /// The widget's children, in X-Plane's order (the last is drawn on top). Only widgets this
    /// plugin created are listed.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn children(&self) -> Result<Vec<Self>, WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        let count = unsafe { xpw::XPCountChildWidgets(id) };
        // Each index below the count is a child; `from_raw_id` skips any this plugin didn't make.
        Ok((0..count)
            // SAFETY: `id` is live and `index` is below the child count.
            .filter_map(|index| Self::from_raw_id(unsafe { xpw::XPGetNthChildWidget(id, index) }))
            .collect())
    }

    /// Bring the widget's tree in front of the other widget windows.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn bring_to_front(&self) -> Result<(), WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        unsafe { xpw::XPBringRootWidgetToFront(id) };
        Ok(())
    }

    /// Whether the widget's tree is in front of the other widget windows.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn is_in_front(&self) -> Result<bool, WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        Ok(unsafe { xpw::XPIsWidgetInFront(id) } != 0)
    }

    /// Give the widget keyboard focus. Returns whether it took it: a widget that doesn't want
    /// keys passes focus on to its parent.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn take_keyboard_focus(&self) -> Result<bool, WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        let focused = unsafe { xpw::XPSetKeyboardFocus(id) };
        Ok(focused == id)
    }

    /// Give up keyboard focus, to the widget's parent (or the next one up that accepts it).
    /// Does nothing if the widget doesn't have focus.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn lose_keyboard_focus(&self) -> Result<(), WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        unsafe { xpw::XPLoseKeyboardFocus(id) };
        Ok(())
    }

    /// Whether the widget has keyboard focus.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn has_keyboard_focus(&self) -> Result<bool, WidgetError> {
        let id = self.live_id()?;
        // SAFETY: takes no arguments.
        Ok(unsafe { xpw::XPGetWidgetWithFocus() } == id)
    }

    /// Send the widget a message, and return whether a callback handled it.
    ///
    /// Mostly for plugins' own messages (from `WIDGET_MESSAGE_USER_START`); the SDK advises
    /// against faking the standard widgets' messages.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    pub fn send_message(
        &self,
        message: RawWidgetMessage,
        mode: DispatchMode,
    ) -> Result<MessageHandled, WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live. The parameters are passed through as numbers; a plugin sending a
        // message whose parameters are pointers is responsible for them.
        let handled = unsafe {
            xpw::XPSendMessageToWidget(
                id,
                message.message,
                mode.as_raw(),
                message.param1,
                message.param2,
            )
        };
        Ok(MessageHandled::from_raw(handled))
    }

    /// The X-Plane window behind the widget's tree, to pop it out into its own OS window or move
    /// it into VR (`WindowRef::set_positioning_mode`). Needs the
    /// `XPLMFeature::UseNativeWidgetWindows` feature enabled before the widget was created;
    /// `None` if there's no window (the widget isn't in a tree with a root).
    ///
    /// The `WindowRef` is valid while the widget's root exists.
    ///
    /// Requires X-Plane 12.4.4 (XPLM 4.4, feature `xplm440`), for `WindowRef`.
    ///
    /// # Errors
    ///
    /// [`WidgetError::Destroyed`] if the widget has been destroyed.
    #[cfg(feature = "xplm440")]
    pub fn underlying_window(&self) -> Result<Option<WindowRef>, WidgetError> {
        let id = self.live_id()?;
        // SAFETY: `id` is live.
        let window = unsafe { xpw::XPGetWidgetUnderlyingWindow(id) };
        Ok((!window.is_null()).then(|| WindowRef::from_raw(window)))
    }
}

/// Give keyboard focus back to X-Plane, from whichever widget has it. Typing then goes to the sim
/// again rather than a text field.
pub fn give_keyboard_focus_to_xplane() {
    // SAFETY: a null widget is the SDK's way of saying "X-Plane".
    let _focused = unsafe { xpw::XPSetKeyboardFocus(ptr::null_mut()) };
}

/// The widget with keyboard focus, if it's one this plugin created; `None` if X-Plane (or another
/// plugin's window) has focus.
#[must_use]
pub fn widget_with_keyboard_focus() -> Option<WidgetRef> {
    // SAFETY: takes no arguments.
    WidgetRef::from_raw_id(unsafe { xpw::XPGetWidgetWithFocus() })
}

/// Fake widget IDs for unit tests, which can't call X-Plane.
#[cfg(test)]
pub(crate) mod test_support {
    use std::ffi::c_void;
    use std::ptr::NonNull;

    use super::{WidgetRef, register};

    /// A fake widget ID: a real heap address, freed on drop, so each test has distinct IDs.
    /// Nothing here is passed to X-Plane.
    pub(crate) struct FakeId(NonNull<u8>);

    impl FakeId {
        pub(crate) fn new() -> Self {
            Self(NonNull::from(Box::leak(Box::new(0_u8))))
        }

        pub(crate) fn id(&self) -> NonNull<c_void> {
            self.0.cast()
        }

        /// Register it as a widget X-Plane just created, as `create` does.
        pub(crate) fn register(&self, is_root: bool) -> WidgetRef {
            register(self.id(), is_root)
        }
    }

    impl Drop for FakeId {
        fn drop(&mut self) {
            // SAFETY: from `Box::leak` in `new`, freed only here.
            drop(unsafe { Box::from_raw(self.0.as_ptr()) });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::test_support::FakeId;
    use super::*;

    fn message(message: WidgetMessage) -> RawWidgetMessage {
        RawWidgetMessage {
            message: message.as_raw(),
            param1: 0,
            param2: 0,
        }
    }

    #[test]
    fn a_widget_is_alive_until_destroyed() {
        let fake = FakeId::new();
        let widget = register(fake.id(), false);
        assert!(widget.is_alive());
        let _ = dispatch(fake.id().as_ptr(), message(WidgetMessage::Destroy));
        assert!(!widget.is_alive());
    }

    #[test]
    fn a_destroyed_widgets_handle_refuses_before_calling_x_plane() {
        let fake = FakeId::new();
        let widget = register(fake.id(), false);
        let _ = dispatch(fake.id().as_ptr(), message(WidgetMessage::Destroy));
        // These would call X-Plane (and hang a unit test) if the check didn't come first.
        assert_eq!(widget.show(), Err(WidgetError::Destroyed));
        assert_eq!(widget.descriptor(), Err(WidgetError::Destroyed));
        assert_eq!(
            widget.create_child(WidgetClass::Caption, Rect::default(), "", true),
            Err(WidgetError::Destroyed)
        );
        assert_eq!(
            widget.on_message(|_, _| MessageHandled::NotHandled),
            Err(WidgetError::Destroyed)
        );
    }

    #[test]
    fn a_reused_address_does_not_revive_an_old_handle() {
        let fake = FakeId::new();
        let old = register(fake.id(), false);
        let _ = dispatch(fake.id().as_ptr(), message(WidgetMessage::Destroy));
        // X-Plane creates a new widget at the same address.
        let new = register(fake.id(), false);
        assert!(new.is_alive());
        assert!(!old.is_alive());
        assert_ne!(old, new);
    }

    #[test]
    fn messages_reach_the_closure() {
        let fake = FakeId::new();
        let widget = register(fake.id(), false);
        let seen = Rc::new(Cell::new(0_i32));
        let record = Rc::clone(&seen);
        let set = widget.on_message(move |from, raw| {
            assert_eq!(from, widget);
            record.set(raw.message);
            MessageHandled::Handled
        });
        assert!(set.is_ok());
        let handled = dispatch(fake.id().as_ptr(), message(WidgetMessage::Shown));
        assert_eq!(handled, MessageHandled::Handled);
        assert_eq!(seen.get(), WidgetMessage::Shown.as_raw());
    }

    #[test]
    fn the_closure_sees_destroy_but_never_claims_it() {
        let fake = FakeId::new();
        let widget = register(fake.id(), false);
        let saw_destroy = Rc::new(Cell::new(false));
        let record = Rc::clone(&saw_destroy);
        let set = widget.on_message(move |_, raw| {
            record.set(raw.known() == Some(WidgetMessage::Destroy));
            MessageHandled::Handled
        });
        assert!(set.is_ok());
        let handled = dispatch(fake.id().as_ptr(), message(WidgetMessage::Destroy));
        assert!(saw_destroy.get());
        assert_eq!(handled, MessageHandled::NotHandled);
    }

    #[test]
    fn destroying_a_widget_frees_its_closure() {
        let fake = FakeId::new();
        let widget = register(fake.id(), false);
        let captured = Rc::new(());
        let held = Rc::clone(&captured);
        let set = widget.on_message(move |_, _| {
            let _ = &held;
            MessageHandled::NotHandled
        });
        assert!(set.is_ok());
        assert_eq!(Rc::strong_count(&captured), 2);
        let _ = dispatch(fake.id().as_ptr(), message(WidgetMessage::Destroy));
        assert_eq!(Rc::strong_count(&captured), 1, "the closure was dropped");
    }

    #[test]
    fn a_message_sent_from_inside_the_closure_is_passed_on() {
        let fake = FakeId::new();
        let widget = register(fake.id(), false);
        let inner = Rc::new(Cell::new(None));
        let record = Rc::clone(&inner);
        let raw_id = fake.id().as_ptr();
        let set = widget.on_message(move |_, raw| {
            if raw.known() == Some(WidgetMessage::Shown) {
                // As if X-Plane sent another message while this one is being handled.
                record.set(Some(dispatch(
                    raw_id,
                    message(WidgetMessage::DescriptorChanged),
                )));
            }
            MessageHandled::Handled
        });
        assert!(set.is_ok());
        let _ = dispatch(raw_id, message(WidgetMessage::Shown));
        assert_eq!(inner.get(), Some(MessageHandled::NotHandled));
    }

    #[test]
    fn a_root_widget_cannot_be_placed_in_a_parent() {
        let root = FakeId::new();
        let other = FakeId::new();
        let root = register(root.id(), true);
        let other = register(other.id(), false);
        // Refused before X-Plane is called.
        assert_eq!(root.place_within(Some(other)), Err(WidgetError::IsRoot));
        assert_eq!(root.place_within(None), Err(WidgetError::IsRoot));
    }

    #[test]
    fn an_unknown_widget_is_not_handled() {
        let fake = FakeId::new();
        assert_eq!(
            dispatch(fake.id().as_ptr(), message(WidgetMessage::Shown)),
            MessageHandled::NotHandled
        );
        assert_eq!(
            dispatch(ptr::null_mut(), message(WidgetMessage::Shown)),
            MessageHandled::NotHandled
        );
    }
}
