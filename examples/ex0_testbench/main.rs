//! In-sim test bench for xplm-oxide.
//!
//! `cargo test` can only test pure Rust code. This plugin runs tests that need a running X-Plane:
//! each test calls the real wrappers and checks the results.
//!
//! - Tests only run when you start them from **Plugins → XPLM Oxide Test Bench → Run all tests**.
//!   Nothing runs automatically. Load a flight first: most tests need an aircraft, scenery and
//!   navigation data.
//! - Results are written to `Log.txt` as `[testbench] PASS/FAIL/PANIC group::name` lines, followed by
//!   a summary line, and to `results.json` and `results.tap` in `Output/xplm-oxide-testbench/` in
//!   the X-Plane folder (see `report.rs`).
//! - **Plugins → XPLM Oxide Test Bench → Show/hide results window** shows the results live, in a
//!   window drawn with Panel Graphics (see `results_window.rs`).
//! - **Reload plugins** reloads every plugin (X-Plane 12 has no Developer menu item for it); the
//!   `ImGui` window has the same button.
//! - **Show/hide draw calls demo** shows a visual check of `draw_calls` (see `draw_calls_demo.rs`).
//! - **Show/hide `ImGui` window** shows the interactive results UI, built with Dear `ImGui`
//!   (`xplm_oxide::imgui`; see `imgui_window.rs` and `imgui_ui.rs`): run all / failed / selected,
//!   a filter, the tests in a tree by group, a details pane and a log tail. The test bench needs the `imgui` feature: `cargo build --example
//!   ex0_testbench --features imgui`, or `cargo xtask install ex0_testbench`, which
//!   adds it.
//!
//! One test runs per flight-loop tick, so a slow test never stalls a frame, and a crash is easy to
//! pin to the test that caused it.
//!
//! # Adding a test
//!
//! Write a `fn() -> TestResult` in the matching module under `tests/`, using the `check!`,
//! `check_eq!` and `check_ok!` macros from `harness.rs`, and add it to that module's `cases()` list.
//!
//! For a test that spans frames, implement `harness::AsyncTest` on a state struct (cleanup goes in
//! its `Drop`), write a start function returning it, and list it as `name async(timeout_secs)`.

// Like the other examples, tests import the whole crate API.
#![allow(clippy::wildcard_imports)]

mod draw_calls_demo;
#[macro_use]
mod harness;
mod imgui_ui;
mod imgui_window;
mod report;
mod results_window;
mod tests;

use std::cell::Cell;
use std::rc::Rc;

use xplm_oxide::prelude::*;

/// Plugin signature, as in the `#[xplm_plugin]` attribute below (which needs a literal). The
/// `plugin` tests check X-Plane reports this one, so the two can't drift apart unnoticed.
pub const SIGNATURE: &str = "com.innermarker.xplm-oxide.ex0_testbench";

/// A message the `plugin` tests send to this plugin: its parameter is an `i32`, which the
/// receiver adds 1 to. (Plugin messages must be above `0x00FF_FFFF`.)
pub const ADD_ONE_MESSAGE: u32 = 0x0100_0E01;

/// The test bench menu's items, as `append_item` returned them. The handler compares the item it's
/// given with these.
#[derive(Clone, Copy)]
struct MenuItems {
    run_all: MenuItemIndex,
    testbench_window: MenuItemIndex,
    results_window: MenuItemIndex,
    draw_calls_demo: MenuItemIndex,
    reload_plugins: MenuItemIndex,
}

impl MenuItems {
    /// Do what the chosen item asks.
    fn dispatch(self, item: MenuItemIndex) {
        if item == self.run_all {
            harness::queue_all();
        } else if item == self.testbench_window {
            imgui_window::toggle();
        } else if item == self.results_window {
            results_window::toggle();
        } else if item == self.draw_calls_demo {
            draw_calls_demo::toggle();
        } else if item == self.reload_plugins {
            reload_plugins();
        }
    }
}

/// The test bench plugin's state.
#[xplm_plugin(
    name = "XPLM Oxide Test Bench",
    signature = "com.innermarker.xplm-oxide.ex0_testbench",
    description = "Runs xplm-oxide's runtime tests inside X-Plane.",
    new = TestBench::new,
)]
pub struct TestBench {
    /// Keeps the menu (and its handler) alive.
    menu: Option<Menu>,
    /// Drives the test runner.
    flight_loop: Option<FlightLoop>,
    /// Changed by callbacks in the `plugin` tests, to show they reached the plugin struct
    /// (see `tests/plugin.rs`).
    probe: StateProbe,
}

/// Fields the `plugin` state tests change from callbacks.
#[derive(Default)]
pub struct StateProbe {
    /// Command `Begin` phases seen by the test command's plugin handler.
    command_begins: u32,
    /// Whether the test flight loop's plugin handler ran.
    flight_loop_ran: bool,
    /// Read and written by the `published_datarefs` tests' `*_plugin_fn` closures.
    published_value: i32,
    /// What the last `XPLM_MSG_DATAREFS_ADDED` carried (`plugin::datarefs_added_message_*`).
    datarefs_added: Option<DatarefsAddedSeen>,
}

/// What an `XPLM_MSG_DATAREFS_ADDED` message carried, read when it arrived.
///
/// The header says its parameter is "a pointer to an integer containing the new number of
/// datarefs" (confirmed in plan 24, so `XPLMMessage::DatarefsAdded` carries no count). This
/// records both readings, so the test notices if X-Plane ever passes the number instead.
#[derive(Debug, Clone, Copy)]
pub struct DatarefsAddedSeen {
    /// The parameter, as a number.
    raw: usize,
    /// The `int` it points to, read during the call, if it can be a pointer at all.
    pointed_to: Option<i32>,
    /// `count_datarefs()` when it arrived.
    count: u32,
}

/// On 64-bit macOS the lowest 4 GiB of an app's address space are never mapped (`__PAGEZERO`),
/// so a parameter below this is a number, not a pointer.
const LOWEST_POINTER: usize = 0x1_0000_0000;

impl DatarefsAddedSeen {
    fn read(msg: &PluginMessage) -> Self {
        let pointer = msg.as_ptr();
        let raw = pointer.addr();
        let pointed_to = (raw >= LOWEST_POINTER && raw.is_multiple_of(4)).then(|| {
            // SAFETY: test code finding out what X-Plane passes. Above `LOWEST_POINTER` and
            // aligned, it can only be a pointer; the header says it points to an `int` valid
            // during this call, which this is.
            unsafe { *pointer.cast::<i32>() }
        });
        Self {
            raw,
            pointed_to,
            count: count_datarefs(),
        }
    }
}

impl TestBench {
    fn new() -> Self {
        Self {
            menu: None,
            flight_loop: None,
            probe: StateProbe::default(),
        }
    }

    fn create_menu() -> Option<Menu> {
        let plugins_menu = get_plugin_menu_id()?;
        let parent_item = append_item_to(plugins_menu, "XPLM Oxide Test Bench").ok()?;

        // The handler is made before the items exist, so it reads their indexes from a cell
        // filled in once they're appended. It only queues a run (the flight loop runs the tests),
        // toggles a window or reloads plugins; it doesn't borrow the plugin (see `harness.rs`).
        let items: Rc<Cell<Option<MenuItems>>> = Rc::new(Cell::new(None));
        let handler_items = Rc::clone(&items);
        let mut menu = Menu::create_with_handler(
            "XPLM Oxide Test Bench",
            Some(plugins_menu),
            parent_item.as_raw(),
            move |item| {
                if let (Some(items), Some(item)) = (handler_items.get(), item) {
                    items.dispatch(item);
                }
            },
        )
        .ok()?;

        let run_all = menu.append_item("Run all tests").ok()?;
        menu.append_separator();
        // The main test bench UI, built with Dear ImGui.
        let testbench_window = menu.append_item("Show/hide Test Bench").ok()?;
        menu.append_separator();
        // A results window drawn with Panel Graphics. No buttons.
        let results_window = menu.append_item("Show/hide results window").ok()?;
        // A visual check of draw calls. No buttons.
        let draw_calls_demo = menu.append_item("Show/hide draw calls demo").ok()?;
        menu.append_separator();
        // X-Plane 12 has no Developer → Reload plugins menu item, so the test bench has its own.
        let reload_plugins = menu.append_item("Reload plugins").ok()?;

        items.set(Some(MenuItems {
            run_all,
            testbench_window,
            results_window,
            draw_calls_demo,
            reload_plugins,
        }));
        Some(menu)
    }
}

/// Reload every plugin (`XPLMReloadPlugins`). Used by the menu and the `ImGui` window, to check
/// plugins unload and start again cleanly.
///
/// X-Plane does the reload after the current callback returns: this plugin's `plugin_disable` and
/// `plugin_stop` run, then it's loaded and started again. Results not yet saved are lost.
pub fn reload_plugins() {
    log!("[testbench] reloading all plugins\n");
    reload_all_plugins();
}

impl Plugin for TestBench {
    // The test bench is built with `imgui`, which needs XPLM 4.4. On an older X-Plane it would
    // fail to load anyway; this check is here so every test bench start runs it (and as an
    // example of setting it).
    const MINIMUM_SDK: SdkVersion = SdkVersion::V440;

    fn plugin_start(&mut self) {
        self.menu = Self::create_menu();
        if self.menu.is_none() {
            log!("[testbench] could not create the menu\n");
        }

        // Create the windows before the flight loop starts,
        // so they can register their draw callbacks.
        results_window::create();
        draw_calls_demo::create();
        imgui_window::create();

        // Not `FlightLoop::create_plugin_fn`: that would borrow the plugin while tests run, so a
        // callback a test triggers couldn't reach it (`StateError::Busy`).
        //
        // Before the flight model: tests create instances, move aircraft and change datarefs,
        // and SDK 4.4.0 says not to change the flight after the flight model (X-Plane 12.4.4
        // warns when an instance is created there).
        match FlightLoop::create(FlightLoopPhase::BeforeFlightModel, |_, _, _| {
            harness::tick()
        }) {
            Ok(flight_loop) => {
                flight_loop.schedule_seconds(0.5, true);
                self.flight_loop = Some(flight_loop);
            }
            Err(err) => log!("[testbench] could not create the flight loop: {err}\n"),
        }
    }

    fn plugin_stop(&mut self) {
        results_window::destroy();
        draw_calls_demo::destroy();
        imgui_window::destroy();
        self.flight_loop = None;
        self.menu = None;
    }

    fn plugin_enable(&mut self) {}

    fn plugin_disable(&mut self) {}

    // Test runs are only ever started from the menu, so no message starts one. The only message
    // handled is the `plugin` tests' `ADD_ONE_MESSAGE`.
    fn plugin_receive_message(&mut self, msg: PluginMessage) {
        if matches!(
            XPLMMessage::from_raw(msg.message, msg.as_ptr()),
            Some(XPLMMessage::DatarefsAdded)
        ) {
            self.probe.datarefs_added = Some(DatarefsAddedSeen::read(&msg));
            return;
        }
        if msg.message != ADD_ONE_MESSAGE {
            return;
        }
        let Some(param) = msg.data else {
            log!("[testbench] ADD_ONE_MESSAGE arrived without its i32\n");
            return;
        };
        // SAFETY: only the `plugin` tests send `ADD_ONE_MESSAGE`, always with `Some(&mut i32)`,
        // and `send_plugin_message` lends it until every receiver has returned.
        let value = unsafe { &mut *param.cast::<i32>() };
        *value = value.wrapping_add(1);
    }
}
