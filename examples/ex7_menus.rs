//! Example plugin demonstrating the menu API.
//!
//! Creates a submenu under the X-Plane Plugins menu with two items:
//!   1. "Battery On" — a check mark that tracks `sim/cockpit/electrical/battery_on`.
//!      A 1-second flight loop keeps the check mark in sync with the sim value.
//!      Clicking the item toggles the battery and immediately updates the mark.
//!   2. "Say Hello" — clicking calls a plain function that logs a message.
//!   3. "Reload This Plugin" — reloads only this plugin (requires X-Plane 12.4.4+).
//!   4. "Remove This Menu" — drops the menu from inside its own handler, which is safe: the
//!      menu is destroyed, and its handler's state is kept (leaked, with a log line) rather than
//!      freed while it runs. The "Menus Example Plugin" entry stays in the Plugins menu, empty,
//!      until the plugin is reloaded.
//!
//! # Background
//! A `menu` contains multiple `items`. You add a menu to either the plugins menu (for a stand-along plugin)
//! or to the aircraft menu (for an aircraft plugin).
//!
//! A `menu` can contain submenus, which are just menus that are children of a parent menu item.
//!
//! A `menu` has one callback to handle events for its items. The callback receives the index of
//! the item that was clicked, and you can implement functionality based on that index. You, as the
//! plugin author, are responsible for keeping track of which index corresponds to which item: keep
//! the index `append_item` returns, and compare with it. Separators and command items take an
//! index too, so don't count items by hand.

use xplm_oxide::prelude::*;

/// The plugin's state: the menu, its items' indexes and the battery dataref.
#[xplm_plugin(
    name = "ex7 Menus Example",
    signature = "com.innermarker.xplm-oxide.ex7_menus",
    description = "Demonstrates the xplm-oxide menu API.",
    new = MenusExample::new,
)]
pub struct MenusExample {
    /// Menu handle
    menu: Option<Menu>,

    /// Menu item indecies
    battery_item: Option<MenuItemIndex>,
    hello_item: Option<MenuItemIndex>,
    reload_item: Option<MenuItemIndex>,
    remove_item: Option<MenuItemIndex>,

    /// Dataref handle for the battery dataref
    battery_on_dr: Option<DataRefInt>,

    /// Flight loop handle
    flight_loop: Option<FlightLoop>,
}

impl MenusExample {
    /// Make a new instance of our plugin
    fn new() -> Self {
        Self {
            menu: None,
            battery_item: None,
            hello_item: None,
            reload_item: None,
            remove_item: None,
            battery_on_dr: None,
            flight_loop: None,
        }
    }

    /// Update function called by the flight loop.
    ///
    /// Reads the battery dataref and updates the check mark on the "Battery On" item.
    /// Also used as the flight loop callback — the timing arguments are ignored for this example.
    fn sync_battery_checkmark(&mut self, _: f32, _: f32, _: i32) -> f32 {
        if let (Some(menu), Some(idx), Some(dr)) =
            (&self.menu, &self.battery_item, &self.battery_on_dr)
        {
            let checked = if dr.get() != 0 {
                MenuItemChecked::Checked
            } else {
                MenuItemChecked::Unchecked
            };
            menu.check_item(*idx, checked);
        }
        1.0 // reschedule in 1 second
    }

    /// Called when a menu item is selected. Dispatches based on the item index.
    fn menu_item_handler(&mut self, item_index: Option<MenuItemIndex>) {
        // What menu item (index) was clicked?
        let Some(index) = item_index else {
            return;
        };

        // If the battery item was clicked...
        if self.battery_item == Some(index) {
            // Toggle the battery dataref, then sync the check mark immediately.
            if let Some(dr) = &self.battery_on_dr {
                // toggle between 0 and 1: if the battery is off (0), the new value is 1,
                // otherwise it is 0. Converting the `bool` avoids arithmetic that could overflow.
                let new_val = i32::from(dr.get() == 0);

                // Set the dataref to the new value. `set` fails if the dataref isn't writable;
                // log that rather than ignore it.
                if let Err(err) = dr.set(new_val) {
                    log!("menus: could not set battery_on: {err}\n");
                }
            }

            // Sync the check mark immediately after toggling the dataref. (The return value is
            // the flight loop's next interval, not needed here.)
            let _ = self.sync_battery_checkmark(0.0, 0.0, 0);
        // else if the "Say Hello" item was clicked...
        } else if self.hello_item == Some(index) {
            say_hello();
        // else if the "Reload This Plugin" item was clicked...
        } else if self.reload_item == Some(index) {
            // X-Plane reloads the plugin after this callback returns.
            dbg_xp_msg!("Reloading this plugin");
            reload_this_plugin(false);
        // else if the "Remove This Menu" item was clicked...
        } else if self.remove_item == Some(index) {
            // Dropping the menu here, inside its own handler, destroys it in X-Plane. The
            // handler is still running, so the library keeps its state instead of freeing it.
            self.menu = None;
            log!("menus: removed the menu from its own handler\n");
        }
    }
}

// Implement the plugin trait functions.
impl Plugin for MenusExample {
    /// Called when the plugin starts. Sets up the menu and flight loop.
    fn plugin_start(&mut self) {
        // local time
        // `dbg_xp_msg!` (and `dbg_xp!`) log the plugin's name, file and line, but only in debug
        // builds: these progress messages vanish from a release build. Errors use `log!`, so
        // they're always logged.
        dbg_xp_msg!("Starting Plugin");

        // Find the battery dataref.
        self.battery_on_dr = match DataRefInt::find("sim/cockpit/electrical/battery_on") {
            Ok(dr) => Some(dr),
            Err(e) => {
                log!("menus: battery_on not found: {e}\n");
                None
            }
        };

        // Get the reference to X-Plane's Plugins menu to act as the submenu's parent.
        let Some(plugins_menu) = get_plugin_menu_id() else {
            log!("menus: plugins menu unavailable\n");
            return;
        };

        // Append a new item to the Plugins menu that will act as the parent for our submenu.
        let parent_item = match append_item_to(plugins_menu, "Menus Example Plugin") {
            Ok(idx) => idx, // save the index of the new item
            Err(e) => {
                log!("menus: failed to add plugins menu entry: {e}\n");
                return;
            }
        };

        // Create the submenu. `create_with_plugin_handler` calls a method on the plugin struct
        // (`menu_item_handler`) with the chosen item's index, so the handler can use the
        // plugin's fields directly.
        let mut menu = match Menu::create_with_plugin_handler(
            "Menus Example Plugin",
            Some(plugins_menu),
            parent_item.as_raw(),
            Self::menu_item_handler,
        ) {
            Ok(m) => m,
            Err(e) => {
                log!("menus: failed to create menu: {e}\n");
                return;
            }
        };

        // Append items. Battery is index 0, Say Hello is index 1, Reload is index 2, Remove is
        // index 3.
        self.battery_item = menu.append_item("Battery On?").ok();
        self.hello_item = menu.append_item("Say Hello").ok();
        self.reload_item = menu.append_item("Reload This Plugin").ok();
        self.remove_item = menu.append_item("Remove This Menu").ok();
        self.menu = Some(menu);

        // Set the initial check mark state before the flight loop starts.
        let _ = self.sync_battery_checkmark(0.0, 0.0, 0);

        // Start a flight loop to keep the check mark in sync.
        let fl = match FlightLoop::create_plugin_fn(
            FlightLoopPhase::AfterFlightModel,
            MenusExample::sync_battery_checkmark,
        ) {
            Ok(fl) => fl,
            Err(e) => {
                log!("menus: failed to create flight loop: {e}\n");
                return;
            }
        };
        fl.schedule_seconds(1.0, true); // schedule the first call in 1 second
        self.flight_loop = Some(fl);

        dbg_xp_msg!("plugin started.");
    }

    /// Called when the plugin is unloaded.
    ///
    /// Release all the references to X-Plane objects. The Drop implementations will
    /// clean up the menu and flight loop.
    fn plugin_stop(&mut self) {
        self.flight_loop = None; // cancels the loop
        self.menu = None; // Drop destroys the X-Plane menu and frees callbacks
        self.battery_item = None;
        self.hello_item = None;
        self.reload_item = None;
        self.battery_on_dr = None;
        dbg_xp_msg!("plugin stopped.");
    }

    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}
    fn plugin_receive_message(&mut self, _msg: PluginMessage) {}
}

/// Called when the user clicks "Say Hello".
fn say_hello() {
    log!("menus: Hello from the menu!\n");
}
