//! Sharing data between plugins: a counter any plugin can read, change, and be told about.
//!
//! The plugin shares `xplm_oxide/example/shared_counter` (an int) and logs every change to it.
//! **Plugins → Shared Data Example** has:
//!
//! 1. **Increment counter**: adds 1 to the shared counter.
//! 2. **Log counter**: logs its value.
//!
//! It also increments the counter when another plugin sends it [`INCREMENT_MESSAGE`]; the test
//! bench does this to check that a change made by one plugin reaches another. Every step is logged
//! to `Log.txt` with the prefix `shared_data:`.
//!
//! # Shared data in short
//!
//! Shared data has no owner: whichever plugin shares a name first makes X-Plane create it, and
//! any plugin can then share it too. Every sharer reads and writes it as an ordinary dataref
//! (here, `DataRefInt`). Plugins must agree on the type: sharing a name that exists with another
//! type fails. A sharer can ask to be told when the data changes. Dropping the `SharedData`
//! handle unshares it.

use xplm_oxide::prelude::*;

/// The shared counter's name. Any plugin that shares this name as an int sees the same value.
const COUNTER_NAME: &str = "xplm_oxide/example/shared_counter";

/// The message another plugin sends to ask this one to increment the counter.
///
/// Plugin messages below `0x00FF_FFFF` are reserved for X-Plane, so plugin-defined ones go above.
/// The test bench uses the same value (`examples/ex0_testbench/tests/data_access.rs`).
const INCREMENT_MESSAGE: u32 = 0x0100_1401;

/// The plugin's state: its share of the counter, and its menu.
#[xplm_plugin(
    name = "Shared Data Example",
    signature = "com.innermarker.xplm-oxide.ex14_shared_data",
    description = "Shares a counter with other plugins, demonstrating the xplm-oxide shared data API.",
    new = SharedDataExample::new,
)]
pub struct SharedDataExample {
    /// This plugin's share of the counter. Dropping it unshares, and stops the change callback.
    shared: Option<SharedData>,
    /// The counter, read and written like any other int dataref.
    counter: Option<DataRefInt>,

    /// The plugin's menu, and its items' indexes.
    menu: Option<Menu>,
    increment_item: Option<MenuItemIndex>,
    log_item: Option<MenuItemIndex>,
}

impl SharedDataExample {
    fn new() -> Self {
        Self {
            shared: None,
            counter: None,
            menu: None,
            increment_item: None,
            log_item: None,
        }
    }

    /// Share the counter, then find it as an int dataref. Logs and gives up on any failure.
    fn share_counter(&mut self) {
        // The change callback is a plain closure, not a method on the plugin struct
        // (`share_plugin_fn`). This plugin changes the counter from inside its own callbacks (the
        // menu and the message handler), and X-Plane may run the change callback straight away,
        // while the plugin struct is still in use: a method would get `StateError::Busy`. The
        // closure needs nothing from the plugin struct, so it can't hit that.
        let shared =
            match SharedData::share_with_callback(COUNTER_NAME, DataRefType::Int, log_change) {
                Ok(shared) => shared,
                Err(err) => {
                    log_msg(&format!(
                        "shared_data: could not share {COUNTER_NAME}: {err}\n"
                    ));
                    return;
                }
            };
        log_msg(&format!("shared_data: sharing {}\n", shared.name()));

        // `share` created the data if no other plugin had, so `find` succeeds now.
        match DataRefInt::find(shared.name()) {
            Ok(counter) => self.counter = Some(counter),
            Err(err) => log_msg(&format!(
                "shared_data: could not find {COUNTER_NAME}: {err}\n"
            )),
        }
        self.shared = Some(shared);
    }

    /// Add 1 to the counter. Every plugin sharing it with a callback is told.
    fn increment(&self) {
        let Some(counter) = &self.counter else {
            log_msg("shared_data: no counter to increment\n");
            return;
        };
        let new_value = counter.get().wrapping_add(1);
        match counter.set(new_value) {
            Ok(()) => log_msg(&format!("shared_data: set the counter to {new_value}\n")),
            Err(err) => log_msg(&format!("shared_data: could not set the counter: {err}\n")),
        }
    }

    /// The menu handler: dispatch on the chosen item.
    fn on_menu_item(&mut self, item: Option<MenuItemIndex>) {
        let Some(item) = item else {
            return;
        };
        if Some(item) == self.increment_item {
            self.increment();
        } else if Some(item) == self.log_item {
            match &self.counter {
                Some(counter) => log_msg(&format!("shared_data: counter is {}\n", counter.get())),
                None => log_msg("shared_data: no counter\n"),
            }
        }
    }

    /// Build Plugins → Shared Data Example. Logs and gives up on any failure.
    fn create_menu(&mut self) {
        let Some(plugins_menu) = get_plugin_menu_id() else {
            log_msg("shared_data: plugins menu unavailable\n");
            return;
        };
        let parent_item = match append_item_to(plugins_menu, "Shared Data Example") {
            Ok(item) => item,
            Err(err) => {
                log_msg(&format!("shared_data: could not add the menu: {err}\n"));
                return;
            }
        };
        let mut menu = match Menu::create_with_plugin_handler(
            "Shared Data Example",
            Some(plugins_menu),
            parent_item.as_raw(),
            Self::on_menu_item,
        ) {
            Ok(menu) => menu,
            Err(err) => {
                log_msg(&format!("shared_data: could not create the menu: {err}\n"));
                return;
            }
        };
        self.increment_item = menu.append_item("Increment counter").ok();
        self.log_item = menu.append_item("Log counter").ok();
        self.menu = Some(menu);
    }
}

/// The change callback: X-Plane calls it when the shared counter changes.
///
/// It looks the counter up each time rather than keeping a handle, so it needs no state.
fn log_change() {
    match DataRefInt::find(COUNTER_NAME) {
        Ok(counter) => log_msg(&format!(
            "shared_data: counter changed to {}\n",
            counter.get()
        )),
        Err(err) => log_msg(&format!(
            "shared_data: counter changed, but can't be read: {err}\n"
        )),
    }
}

impl Plugin for SharedDataExample {
    fn plugin_start(&mut self) {
        self.share_counter();
        self.create_menu();
    }

    fn plugin_stop(&mut self) {
        self.menu = None;
        self.counter = None;
        // Unshares: this plugin's change callback stops. The counter itself stays while any
        // other plugin still shares it.
        self.shared = None;
    }

    fn plugin_enable(&mut self) {}
    fn plugin_disable(&mut self) {}

    /// Increment the counter when another plugin asks with `INCREMENT_MESSAGE`; ignore the rest
    /// (X-Plane's own messages, such as "plane loaded", arrive here too).
    fn plugin_receive_message(&mut self, msg: PluginMessage) {
        if msg.message == INCREMENT_MESSAGE {
            log_msg(&format!(
                "shared_data: plugin {} asked for an increment\n",
                msg.from
            ));
            self.increment();
        }
    }
}
