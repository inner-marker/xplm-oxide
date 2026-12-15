//! Wrappers for the `XPLMMenus` API.

use core::ffi::c_void;
use core::ptr::NonNull;
use std::cell::RefCell;
use std::ffi::{CString, NulError};

use xplm_oxide_sys::xplm_menus as xplmmenus;

use crate::Command;
use crate::utils::len_to_c_int;

/// Whether a menu item is checked or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItemChecked {
    /// Menu item has no check mark, nor is it intended to have one.
    NoCheck,
    /// Menu item has a check mark.
    Checked,
    /// Menu item has a greyed out "ghost" check mark.
    Unchecked,
}

impl MenuItemChecked {
    pub(crate) fn as_raw(self) -> xplmmenus::XPLMMenuCheck {
        match self {
            Self::NoCheck => xplmmenus::xplm_Menu_NoCheck.cast_signed(),
            Self::Checked => xplmmenus::xplm_Menu_Checked.cast_signed(),
            Self::Unchecked => xplmmenus::xplm_Menu_Unchecked.cast_signed(),
        }
    }

    fn from_raw(raw: xplmmenus::XPLMMenuCheck) -> Self {
        if raw == xplmmenus::xplm_Menu_Checked.cast_signed() {
            Self::Checked
        } else if raw == xplmmenus::xplm_Menu_Unchecked.cast_signed() {
            Self::Unchecked
        } else {
            Self::NoCheck
        }
    }
}

/// Opaque menu identifier from X-Plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuID(xplmmenus::XPLMMenuID);

impl MenuID {
    fn from_raw(raw: xplmmenus::XPLMMenuID) -> Option<Self> {
        if raw.is_null() { None } else { Some(Self(raw)) }
    }

    fn as_raw(self) -> xplmmenus::XPLMMenuID {
        self.0
    }
}

/// A menu item index inside one menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuItemIndex(i32);

impl MenuItemIndex {
    /// Creates a `MenuItemIndex` from a raw `i32` value.
    #[must_use]
    pub fn from_raw(raw: i32) -> Self {
        Self(raw)
    }

    /// Returns the raw `i32` value of the `MenuItemIndex`.
    #[must_use]
    pub fn as_raw(self) -> i32 {
        self.0
    }
}

/// Errors from menu creation.
///
/// This error type represents possible failures when creating a menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuCreateError {
    /// The name contains a NUL byte, so it can't be passed to X-Plane.
    NameContainsNul,
    /// X-Plane didn't create the menu (`XPLMCreateMenu` returned null).
    CreateFailed,
}

impl core::fmt::Display for MenuCreateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NameContainsNul => f.write_str("menu name contains an interior NUL byte"),
            Self::CreateFailed => f.write_str("XPLMCreateMenu returned NULL"),
        }
    }
}

impl std::error::Error for MenuCreateError {}

/// Errors from menu item operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItemError {
    /// The name contains a NUL byte, so it can't be passed to X-Plane.
    NameContainsNul,
    /// X-Plane didn't add the item (it returned a negative index).
    AppendFailed,
    /// No row of this menu has this index.
    InvalidIndex(i32),
}

impl core::fmt::Display for MenuItemError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NameContainsNul => f.write_str("menu item name contains an interior NUL byte"),
            Self::AppendFailed => f.write_str("failed to append menu item"),
            Self::InvalidIndex(index) => write!(f, "invalid menu item index: {index}"),
        }
    }
}

impl std::error::Error for MenuItemError {}

type MenuCallbackBox = Box<dyn FnMut(Option<MenuItemIndex>) + 'static>;
/// The handler state X-Plane gets as the menu refcon. The `RefCell` tells `Drop` whether the
/// handler is running (the menu is being dropped from inside it), so the state isn't freed under it.
type MenuCallbackState = RefCell<MenuCallbackBox>;

/// Owning handle for a created menu.
///
/// Dropping this handle destroys the X-Plane menu and frees callback/item state. Dropping it from
/// inside its own handler is safe: the menu is destroyed, but the handler (and whatever it
/// captured) is leaked, with a line in the log.
///
///
/// # Dropping
/// Note that the `Menu` struct implements the `Drop` trait. That means that when a `Menu` value goes out of scope, its `Drop`
/// implementation will be called, automatically destroying the menu and freeing associated resources.
///
/// For example:
/// ```ignore
/// // Declare an `Option<Menu>`, similar to how it is created in a real plugin
/// let mut menu_option = match Menu::create("My Menu", None, 0) {
///     Ok(menu) => Some(menu),
///     Err(err) => {
///         log!("could not create the menu: {err}\n");
///         None
///     }
/// };
///
/// // Setting the menu option to `None` will drop the `Menu` and destroy the X-Plane menu
/// menu_option = None; // <- `Drop::drop()` is automatically called
/// ```
#[derive(Debug)]
pub struct Menu {
    id: MenuID,
    /// The boxed handler, passed to X-Plane as the menu refcon (`None` for a menu without one).
    /// Freed (or leaked) in `Drop`.
    callback: Option<NonNull<MenuCallbackState>>,
    /// What X-Plane holds at each index of this menu, and each item's refcon.
    rows: MenuRows,
}

impl Menu {
    /// Create a menu without a callback handler.
    ///
    /// # Arguments
    ///
    /// * `name: &str` - The name of the menu to create.
    /// * `parent_menu: Option<MenuID>` - An optional parent menu ID.
    /// * `parent_item_index: i32` - The index of the parent menu item under which to create this menu.
    ///
    /// # Errors
    ///
    /// - [`MenuCreateError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`MenuCreateError::CreateFailed`] if X-Plane does not return a menu ID.
    pub fn create(
        name: &str,
        parent_menu: Option<MenuID>,
        parent_item_index: i32,
    ) -> Result<Self, MenuCreateError> {
        let c_name = to_cstring(name).map_err(|_| MenuCreateError::NameContainsNul)?;

        // SAFETY: `c_name` is NUL-terminated and outlives the call; the parent is a menu ID from
        // X-Plane, or null for a top-level menu; no handler, so a null refcon.
        let raw_id = unsafe {
            xplmmenus::XPLMCreateMenu(
                c_name.as_ptr(),
                parent_menu.map_or(core::ptr::null_mut(), MenuID::as_raw),
                parent_item_index,
                None,
                core::ptr::null_mut(),
            )
        };

        let Some(id) = MenuID::from_raw(raw_id) else {
            return Err(MenuCreateError::CreateFailed);
        };

        Ok(Self {
            id,
            callback: None,
            rows: MenuRows::default(),
        })
    }

    /// Create a menu with a callback handler.
    ///
    /// # Arguments
    ///
    /// * `name: &str` - The name of the menu to create.
    /// * `parent_menu: Option<MenuID>` - An optional parent menu ID.
    /// * `parent_item_index: i32` - The index of the parent menu item under which to create this menu.
    /// * `callback: F` - The callback handler for the menu.
    ///
    /// # Example
    ///
    /// Example with a closure as the callback handler.
    /// ```ignore
    /// let menu = Menu::create_with_handler(
    ///     "My Menu",
    ///     None,
    ///     0,
    ///     |item_index| {
    ///         // Do some stuff here when the menu item is clicked
    ///     },
    /// );
    /// ```
    ///
    /// Example with a function as the callback handler.
    /// ```ignore
    /// fn my_callback(item_index: Option<MenuItemIndex>) {
    ///     // Do some stuff here when the menu item is clicked
    /// }
    ///
    /// let menu = Menu::create_with_handler(
    ///     "My Menu",
    ///     None,
    ///     0,
    ///     my_callback,
    /// );
    /// ```
    ///
    /// # Errors
    ///
    /// - [`MenuCreateError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`MenuCreateError::CreateFailed`] if X-Plane does not return a menu ID.
    pub fn create_with_handler<F>(
        name: &str,
        parent_menu: Option<MenuID>,
        parent_item_index: i32,
        callback: F,
    ) -> Result<Self, MenuCreateError>
    where
        F: FnMut(Option<MenuItemIndex>) + 'static,
    {
        Self::create_with_optional_handler(name, parent_menu, parent_item_index, Some(callback))
    }

    /// Create a menu whose handler is a method on the plugin struct.
    ///
    /// The menu equivalent of `FlightLoop::create_plugin_fn` and
    /// `Command::register_plugin_handler`. `T` is the plugin struct (marked `#[xplm_plugin]`).
    /// When an item is chosen, the plugin is reached with
    /// [`PluginState::with_state`](crate::plugin::PluginState::with_state) and `handler` is called
    /// with the item's index. If no plugin is loaded, or it's already in use further up the call
    /// stack (a re-entrant call), that's logged and the click is ignored.
    ///
    /// ```ignore
    /// impl MyPlugin {
    ///     fn on_menu(&mut self, item: Option<MenuItemIndex>) { /* ... */ }
    /// }
    ///
    /// let menu = Menu::create_with_plugin_handler::<MyPlugin>("My Menu", None, 0, MyPlugin::on_menu)?;
    /// ```
    ///
    /// # Errors
    ///
    /// - [`MenuCreateError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`MenuCreateError::CreateFailed`] if X-Plane does not return a menu ID.
    pub fn create_with_plugin_handler<T: crate::plugin::PluginState>(
        name: &str,
        parent_menu: Option<MenuID>,
        parent_item_index: i32,
        handler: fn(&mut T, Option<MenuItemIndex>),
    ) -> Result<Self, MenuCreateError> {
        Self::create_with_handler(name, parent_menu, parent_item_index, move |item| {
            if let Err(err) = T::with_state(|plugin| handler(plugin, item)) {
                crate::plugin::log_state_error("menu handler", err);
            }
        })
    }

    /// Create a menu with an optional callback handler.
    ///
    /// # Arguments
    ///
    /// * `name: &str` - The name of the menu to create.
    /// * `parent_menu: Option<MenuID>` - An optional parent menu ID.
    /// * `parent_item_index: i32` - The index of the parent menu item under which to create this menu.
    /// * `callback: Option<F>` - An optional callback handler for the menu.
    fn create_with_optional_handler<F>(
        name: &str,
        parent_menu: Option<MenuID>,
        parent_item_index: i32,
        callback: Option<F>,
    ) -> Result<Self, MenuCreateError>
    where
        F: FnMut(Option<MenuItemIndex>) + 'static,
    {
        let c_name = to_cstring(name).map_err(|_| MenuCreateError::NameContainsNul)?;

        let callback = callback.map(|callback| {
            let callback_box: MenuCallbackBox = Box::new(callback);
            NonNull::from(Box::leak(Box::new(RefCell::new(callback_box))))
        });
        let (handler, refcon): (xplmmenus::XPLMMenuHandler_f, *mut c_void) = match callback {
            Some(state) => (
                Some(menu_handler_trampoline),
                state.as_ptr().cast::<c_void>(),
            ),
            None => (None, core::ptr::null_mut()),
        };

        // SAFETY: `c_name` is NUL-terminated and outlives the call; the parent is a menu ID from
        // X-Plane, or null for a top-level menu. The refcon (null without a handler) stays valid
        // until `Drop` has destroyed the menu.
        let raw_id = unsafe {
            xplmmenus::XPLMCreateMenu(
                c_name.as_ptr(),
                parent_menu.map_or(core::ptr::null_mut(), MenuID::as_raw),
                parent_item_index,
                handler,
                refcon,
            )
        };

        let Some(id) = MenuID::from_raw(raw_id) else {
            if let Some(state) = callback {
                // SAFETY: leaked just above, and X-Plane has no menu that could call it.
                drop(unsafe { Box::from_raw(state.as_ptr()) });
            }
            return Err(MenuCreateError::CreateFailed);
        };

        Ok(Self {
            id,
            callback,
            rows: MenuRows::default(),
        })
    }

    /// Returns the Raw menu identifier.
    /// Raw menu identifier.
    ///
    /// # Returns
    ///
    /// * `MenuID` - The raw menu identifier.
    #[must_use]
    pub fn id(&self) -> MenuID {
        self.id
    }

    /// Append a regular menu item and return its index.
    ///
    /// # Errors
    ///
    /// - [`MenuItemError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`MenuItemError::AppendFailed`] if X-Plane rejects the new item.
    pub fn append_item(&mut self, name: &str) -> Result<MenuItemIndex, MenuItemError> {
        let c_name = to_cstring(name).map_err(|_| MenuItemError::NameContainsNul)?;

        // The refcon is what the handler receives: the item's index. It's set to the index
        // X-Plane returns, and kept up to date as rows are removed.
        let refcon = MenuRows::new_refcon();
        // SAFETY: the menu ID came from X-Plane and the name is a valid C string. The refcon is
        // a live allocation, freed only after X-Plane removes the item (`remove_item`,
        // `clear_all_items`, or `Drop` after destroying the menu).
        let index = unsafe {
            xplmmenus::XPLMAppendMenuItem(
                self.id.as_raw(),
                c_name.as_ptr(),
                refcon.as_ptr().cast::<c_void>(),
                0,
            )
        };

        // A negative index means X-Plane rejected the item.
        let Ok(position) = usize::try_from(index) else {
            // SAFETY: from `new_refcon` just above; X-Plane rejected the item, so kept no copy.
            unsafe { MenuRows::free_refcon(refcon) };
            return Err(MenuItemError::AppendFailed);
        };
        self.rows.record(position, Row::Item(refcon));
        Ok(MenuItemIndex::from_raw(index))
    }

    /// Append a command-backed menu item and return its index.
    ///
    /// # Errors
    ///
    /// - [`MenuItemError::NameContainsNul`] if `name` contains a NUL byte.
    /// - [`MenuItemError::AppendFailed`] if X-Plane rejects the new item.
    pub fn append_item_with_command(
        &mut self,
        name: &str,
        command: &Command,
    ) -> Result<MenuItemIndex, MenuItemError> {
        let c_name = to_cstring(name).map_err(|_| MenuItemError::NameContainsNul)?;
        // SAFETY: the menu ID came from X-Plane, the name is a valid C string, and the command
        // ref came from X-Plane.
        let index = unsafe {
            xplmmenus::XPLMAppendMenuItemWithCommand(
                self.id.as_raw(),
                c_name.as_ptr(),
                command.command_ref_ptr(),
            )
        };

        // A negative index means X-Plane rejected the item.
        let Ok(position) = usize::try_from(index) else {
            return Err(MenuItemError::AppendFailed);
        };
        // X-Plane runs the command when it's chosen; the handler isn't called, so no refcon.
        self.rows.record(position, Row::Other);
        Ok(MenuItemIndex::from_raw(index))
    }

    /// Append a separator line to this menu.
    ///
    /// A separator takes an index, like an item: after `item` (index 0) and a separator (1), the
    /// next item is index 2.
    ///
    /// # Example
    /// ```ignore
    /// // Make a menu
    /// let mut menu = Menu::create("My Menu", None, 0)?;
    ///
    /// // append some menu items ...
    /// menu.append_separator();
    /// // append more menu items ...
    /// ```
    pub fn append_separator(&mut self) {
        // SAFETY: the menu ID came from X-Plane.
        unsafe {
            xplmmenus::XPLMAppendMenuSeparator(self.id.as_raw());
        }
        // The SDK doesn't return the separator's index; it goes at the end.
        self.rows.record(self.rows.len(), Row::Other);
    }

    /// Remove all menu items.
    pub fn clear_all_items(&mut self) {
        // SAFETY: the menu ID came from X-Plane.
        unsafe {
            xplmmenus::XPLMClearAllMenuItems(self.id.as_raw());
        }
        // X-Plane no longer holds any item's refcon.
        self.rows.clear();
    }

    /// Rename an existing menu item.
    ///
    /// # Errors
    ///
    /// Returns [`MenuItemError::NameContainsNul`] if `name` contains a NUL byte.
    pub fn set_item_name(&self, index: MenuItemIndex, name: &str) -> Result<(), MenuItemError> {
        let c_name = to_cstring(name).map_err(|_| MenuItemError::NameContainsNul)?;
        // SAFETY: `id` is this live menu's ID from X-Plane; `c_name` is NUL-terminated and outlives
        // the call.
        unsafe {
            xplmmenus::XPLMSetMenuItemName(self.id.as_raw(), index.as_raw(), c_name.as_ptr(), 0);
        }
        Ok(())
    }

    /// Set checked state for a menu item.
    pub fn check_item(&self, index: MenuItemIndex, checked: MenuItemChecked) {
        // SAFETY: `id` is this live menu's ID from X-Plane; the rest are integers.
        unsafe {
            xplmmenus::XPLMCheckMenuItem(self.id.as_raw(), index.as_raw(), checked.as_raw());
        }
    }

    /// Read checked state for a menu item.
    ///
    /// # Arguments
    /// - `index: MenuItemIndex` - The index of the menu item to read the checked state for.
    #[must_use]
    pub fn check_item_state(&self, index: MenuItemIndex) -> MenuItemChecked {
        let mut raw: xplmmenus::XPLMMenuCheck = xplmmenus::xplm_Menu_NoCheck.cast_signed();
        // SAFETY: `id` is this live menu's ID from X-Plane; `raw` is a live local for X-Plane to
        // write to.
        unsafe {
            xplmmenus::XPLMCheckMenuItemState(self.id.as_raw(), index.as_raw(), &raw mut raw);
        }
        MenuItemChecked::from_raw(raw)
    }

    /// Enable or disable a menu item.
    ///
    /// # Arguments
    /// - `index: MenuItemIndex` - The index of the menu item to enable or disable.
    /// - `enabled: bool` - `true` to enable the item, `false` to disable it.
    pub fn enable_item(&self, index: MenuItemIndex, enabled: bool) {
        // SAFETY: `id` is this live menu's ID from X-Plane; the rest are integers.
        unsafe {
            xplmmenus::XPLMEnableMenuItem(self.id.as_raw(), index.as_raw(), i32::from(enabled));
        }
    }

    /// Remove one menu item (a regular item, a command item, or a separator).
    ///
    /// All indices below the removed item shift down by one, including the ones the handler
    /// receives.
    ///
    /// # Arguments
    /// - `index: MenuItemIndex` - The index of the menu item to remove.
    ///
    /// # Errors
    ///
    /// Returns [`MenuItemError::InvalidIndex`] if `index` does not refer to an item in this menu.
    pub fn remove_item(&mut self, index: MenuItemIndex) -> Result<(), MenuItemError> {
        let idx = index.as_raw();
        let Some(position) = usize::try_from(idx)
            .ok()
            .filter(|&position| position < self.rows.len())
        else {
            return Err(MenuItemError::InvalidIndex(idx));
        };

        // SAFETY: the menu ID came from X-Plane, and `idx` is one of its rows.
        unsafe {
            xplmmenus::XPLMRemoveMenuItem(self.id.as_raw(), idx);
        }
        // X-Plane no longer holds the removed item's refcon.
        self.rows.remove(position);
        Ok(())
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: `id` is this menu's ID from `XPLMCreateMenu`, destroyed only here.
        unsafe { xplmmenus::XPLMDestroyMenu(self.id.as_raw()) };

        if let Some(state) = self.callback.take() {
            // SAFETY: the box leaked when the menu was created, freed only here, and X-Plane no
            // longer calls the destroyed menu's handler. If the handler is running (the menu is
            // dropped from inside it), it's leaked instead.
            let _ = unsafe { crate::utils::free_callback_state(state, "Menu") };
        }

        // The item refcons are freed when `rows` drops, after this: the menu is destroyed above,
        // so X-Plane no longer holds them.
    }
}

/// What X-Plane holds at one index of a menu.
#[derive(Debug)]
enum Row {
    /// A regular item. X-Plane passes its refcon to the menu handler; it holds the item's index.
    Item(NonNull<i32>),
    /// A command item or a separator: the handler is never called for it, so no refcon.
    Other,
}

impl Row {
    /// Free a removed row's refcon, if it has one.
    fn free(self) {
        if let Self::Item(refcon) = self {
            // SAFETY: from `MenuRows::new_refcon`, owned by the row list, and no longer recorded.
            // The callers (`MenuRows::remove`, `MenuRows::clear`) run only after X-Plane let go
            // of the row.
            drop(unsafe { Box::from_raw(refcon.as_ptr()) });
        }
    }
}

/// A menu's rows, in X-Plane's order, so a row's position is its X-Plane index.
///
/// X-Plane numbers every row, separators and command items included. Each regular item's refcon
/// (what the handler receives) is kept equal to its row's position, so the index `append_item`
/// returns and the index the handler gets are the same number, before and after removals.
///
/// It owns the item refcons, and frees them when they're removed, cleared or dropped. Call those
/// only after X-Plane has let go of the rows (removed them, or destroyed the menu).
#[derive(Debug, Default)]
struct MenuRows {
    rows: Vec<Row>,
}

impl MenuRows {
    /// A new item refcon for X-Plane, not yet recorded. Free it with `free_refcon` if X-Plane
    /// rejects the item; otherwise pass it to `record`.
    fn new_refcon() -> NonNull<i32> {
        NonNull::from(Box::leak(Box::new(0)))
    }

    /// Free a refcon from `new_refcon` that was never recorded.
    ///
    /// # Safety
    ///
    /// `refcon` came from `new_refcon`, isn't recorded, and X-Plane doesn't hold it.
    unsafe fn free_refcon(refcon: NonNull<i32>) {
        // SAFETY: from `Box::leak` in `new_refcon`, and (the caller guarantees) used nowhere else.
        drop(unsafe { Box::from_raw(refcon.as_ptr()) });
    }

    /// How many rows the menu has.
    fn len(&self) -> usize {
        self.rows.len()
    }

    /// Record a row X-Plane appended at `position`.
    ///
    /// X-Plane appends at the end, so `position` is normally `len()`. If it's further on, rows
    /// were added without this `Menu` (e.g. `append_item_to(menu.id(), …)`); those are recorded
    /// as `Other`, so later indexes still match.
    fn record(&mut self, position: usize, row: Row) {
        while self.rows.len() < position {
            self.rows.push(Row::Other);
        }
        let position = position.min(self.rows.len());
        self.rows.insert(position, row);
        self.renumber_from(position);
    }

    /// Remove the row at `position` (X-Plane has already removed it); later rows move up one.
    fn remove(&mut self, position: usize) {
        if position >= self.rows.len() {
            return;
        }
        let removed = self.rows.remove(position);
        removed.free();
        self.renumber_from(position);
    }

    /// Remove every row (X-Plane has already cleared the menu).
    fn clear(&mut self) {
        for row in self.rows.drain(..) {
            row.free();
        }
    }

    /// Set each item refcon from `position` on to its row's index.
    fn renumber_from(&mut self, position: usize) {
        for (index, row) in self.rows.iter_mut().enumerate().skip(position) {
            if let Row::Item(refcon) = row {
                // SAFETY: a live refcon owned by this list. X-Plane only reads it, in the menu
                // handler, on the main thread, never during this write.
                unsafe { *refcon.as_ptr() = len_to_c_int(index) };
            }
        }
    }

    /// The index each row's refcon would give the handler (`None` for rows without one).
    #[cfg(test)]
    fn handler_indexes(&self) -> Vec<Option<i32>> {
        self.rows
            .iter()
            .map(|row| match row {
                // SAFETY: a live refcon owned by this list.
                Row::Item(refcon) => Some(unsafe { *refcon.as_ptr() }),
                Row::Other => None,
            })
            .collect()
    }
}

impl Drop for MenuRows {
    fn drop(&mut self) {
        self.clear();
    }
}

unsafe extern "C" fn menu_handler_trampoline(in_menu_ref: *mut c_void, in_item_ref: *mut c_void) {
    // SAFETY: the menu refcon is the `RefCell` from `Menu::create_with_optional_handler`, which
    // lives until the menu's `Drop` has destroyed it (or forever, if leaked). Null is refused.
    let Some(cell) = (unsafe { in_menu_ref.cast::<MenuCallbackState>().as_ref() }) else {
        return;
    };
    // X-Plane doesn't call a menu handler from inside itself; if it ever did, skip the call
    // rather than make a second `&mut` to the closure.
    let Ok(mut callback) = cell.try_borrow_mut() else {
        return;
    };
    // Read before the handler runs: it may remove the item, which frees its refcon.
    let item_index = if in_item_ref.is_null() {
        None
    } else {
        // SAFETY: not null, so an item refcon from `MenuRows::new_refcon` (an `i32`), alive while
        // X-Plane holds the item.
        let raw_index = unsafe { *in_item_ref.cast::<i32>() };
        Some(MenuItemIndex::from_raw(raw_index))
    };
    // A panic must never unwind into X-Plane; it is caught and logged.
    crate::utils::catch_panic("menu handler", (), || callback(item_index));
}

/// Return the plugin menu ID if available.
#[must_use]
pub fn get_plugin_menu_id() -> Option<MenuID> {
    // SAFETY: takes no arguments.
    let raw = unsafe { xplmmenus::XPLMFindPluginsMenu() };
    MenuID::from_raw(raw)
}

/// Return the aircraft menu ID if available to this plugin.
#[must_use]
pub fn get_aircraft_menu_id() -> Option<MenuID> {
    // SAFETY: takes no arguments.
    let raw = unsafe { xplmmenus::XPLMFindAircraftMenu() };
    MenuID::from_raw(raw)
}

/// Create a menu with no callback handler.
///
/// # Errors
///
/// Returns the same errors as [`Menu::create`].
pub fn create_menu(
    name: &str,
    parent_menu_id: Option<MenuID>,
    parent_item_index: i32,
) -> Result<Menu, MenuCreateError> {
    Menu::create(name, parent_menu_id, parent_item_index)
}

/// Append a menu item to any menu by its raw [`MenuID`].
///
/// Use this to add items to menus your plugin does not own, such as the Plugins menu
/// returned by [`get_plugin_menu_id`]. The `inItemRef` refcon is set to null; items
/// added this way are typically used only as submenu parent triggers.
///
/// # Errors
///
/// - [`MenuItemError::NameContainsNul`] if `name` contains a NUL byte.
/// - [`MenuItemError::AppendFailed`] if X-Plane rejects the new item.
pub fn append_item_to(menu_id: MenuID, name: &str) -> Result<MenuItemIndex, MenuItemError> {
    let c_name = to_cstring(name).map_err(|_| MenuItemError::NameContainsNul)?;
    // SAFETY: `menu_id` came from X-Plane; `c_name` is NUL-terminated and outlives the call; the
    // item refcon is null, which the menu handler reads as "no item".
    let index = unsafe {
        xplmmenus::XPLMAppendMenuItem(menu_id.as_raw(), c_name.as_ptr(), core::ptr::null_mut(), 0)
    };
    if index < 0 {
        return Err(MenuItemError::AppendFailed);
    }
    Ok(MenuItemIndex::from_raw(index))
}

/// Remove an item from any menu by its raw [`MenuID`].
///
/// This is the counterpart of [`append_item_to`], for items added to menus your plugin does not
/// own (such as the Plugins menu). Destroying a submenu does not remove the item it hangs from, so
/// remove that item here. All items below it move up one.
pub fn remove_item_from(menu_id: MenuID, index: MenuItemIndex) {
    // SAFETY: `menu_id` came from X-Plane, and X-Plane ignores an index that is out of range.
    unsafe {
        xplmmenus::XPLMRemoveMenuItem(menu_id.as_raw(), index.as_raw());
    }
}

fn to_cstring(input: &str) -> Result<CString, NulError> {
    CString::new(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Record a regular item at the end, as `append_item` does.
    fn push_item(rows: &mut MenuRows) {
        rows.record(rows.len(), Row::Item(MenuRows::new_refcon()));
    }

    fn push_other(rows: &mut MenuRows) {
        rows.record(rows.len(), Row::Other);
    }

    /// item, separator, item, command item, item.
    fn mixed_menu() -> MenuRows {
        let mut rows = MenuRows::default();
        push_item(&mut rows);
        push_other(&mut rows);
        push_item(&mut rows);
        push_other(&mut rows);
        push_item(&mut rows);
        rows
    }

    #[test]
    fn handler_indexes_count_separators_and_command_items() {
        assert_eq!(
            mixed_menu().handler_indexes(),
            vec![Some(0), None, Some(2), None, Some(4)]
        );
    }

    #[test]
    fn removing_a_separator_moves_later_items_up() {
        let mut rows = mixed_menu();
        rows.remove(1);
        assert_eq!(
            rows.handler_indexes(),
            vec![Some(0), Some(1), None, Some(3)]
        );
    }

    #[test]
    fn removing_an_item_moves_later_items_up() {
        let mut rows = mixed_menu();
        rows.remove(2);
        assert_eq!(rows.handler_indexes(), vec![Some(0), None, None, Some(3)]);
    }

    #[test]
    fn removing_a_command_item_moves_later_items_up() {
        let mut rows = mixed_menu();
        rows.remove(3);
        assert_eq!(
            rows.handler_indexes(),
            vec![Some(0), None, Some(2), Some(3)]
        );
    }

    #[test]
    fn removing_out_of_range_changes_nothing() {
        let mut rows = mixed_menu();
        rows.remove(5);
        assert_eq!(rows.len(), 5);
    }

    #[test]
    fn rows_added_elsewhere_are_padded() {
        // Two rows appended to the menu without this list (e.g. `append_item_to`), then an item.
        let mut rows = MenuRows::default();
        push_item(&mut rows);
        rows.record(3, Row::Item(MenuRows::new_refcon()));
        assert_eq!(rows.handler_indexes(), vec![Some(0), None, None, Some(3)]);
    }

    #[test]
    fn clear_empties_the_list() {
        let mut rows = mixed_menu();
        rows.clear();
        assert_eq!(rows.len(), 0);
        push_item(&mut rows);
        assert_eq!(rows.handler_indexes(), vec![Some(0)]);
    }
}
