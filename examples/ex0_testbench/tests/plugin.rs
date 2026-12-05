//! Tests for `xplmwrap_plugin`.

use std::task::Poll;

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, TestCase, TestResult};
use crate::{ADD_ONE_MESSAGE, SIGNATURE, TestBench};

pub fn cases() -> Vec<TestCase> {
    cases!("plugin":
        my_id_is_valid,
        plugin_info_matches_signature,
        find_by_signature_returns_my_id,
        this_plugin_is_enabled,
        plugin_count_includes_this_plugin,
        features_are_enumerated,
        native_paths_feature_is_enabled,
        command_plugin_handler_reaches_state,
        reentrant_callback_gets_busy,
        other_thread_sees_no_plugin,
        flight_loop_plugin_fn_reaches_state async(3),
        message_lends_data_to_the_receiver,
        plugin_path_is_this_plugins_file,
    )
}

fn my_id_is_valid() -> TestResult {
    check!(get_plugin_id() >= 0, "got plugin ID {}", get_plugin_id());
    Ok(())
}

fn plugin_info_matches_signature() -> TestResult {
    let info = check_ok!(get_plugin_info(get_plugin_id()));
    check_eq!(info.signature, SIGNATURE);
    check!(
        info.path.contains("ex0_testbench"),
        "unexpected plugin path: {}",
        info.path
    );
    Ok(())
}

fn find_by_signature_returns_my_id() -> TestResult {
    check_eq!(find_plugin_by_signature(SIGNATURE), get_plugin_id());
    Ok(())
}

fn this_plugin_is_enabled() -> TestResult {
    check!(
        is_plugin_enabled(get_plugin_id()),
        "this plugin reports as disabled"
    );
    Ok(())
}

fn plugin_count_includes_this_plugin() -> TestResult {
    let count = count_plugins();
    check!(count >= 1, "count_plugins() returned {count}");
    let found = (0..count).any(|index| get_plugin_by_index(index) == get_plugin_id());
    check!(found, "this plugin was not found among {count} plugins");
    Ok(())
}

fn features_are_enumerated() -> TestResult {
    let features = check_ok!(enumerate_features());
    check!(
        features
            .iter()
            .any(|feature| feature == "XPLM_USE_NATIVE_PATHS"),
        "XPLM_USE_NATIVE_PATHS missing from {features:?}"
    );
    Ok(())
}

fn native_paths_feature_is_enabled() -> TestResult {
    // Enabled by the generated `XPluginStart` before `plugin_start`; the test bench doesn't enable it itself.
    check!(
        XPLMFeature::UseNativePaths.is_supported(),
        "native paths not supported"
    );
    check_eq!(XPLMFeature::UseNativePaths.is_enabled(), Ok(true));
    Ok(())
}

// Plugin state (`#[xplm_plugin]`, `PluginState`). The test runner isn't reached through
// `TestBench::with_state` (see `harness.rs`), so the plugin isn't borrowed while these tests run,
// and they can borrow it themselves.

/// A command only these tests use. `Command::create` returns the existing command if it's already
/// been created, so running the tests again reuses it.
const STATE_TEST_COMMAND: &str = "xplm_oxide/testbench/plugin_state_command";

impl TestBench {
    /// Plugin handler for `STATE_TEST_COMMAND`: counts `Begin` phases in the plugin struct.
    fn count_command_begin(&mut self, phase: CommandPhase) -> CommandHandlerResult {
        if phase == CommandPhase::Begin {
            self.probe.command_begins = self.probe.command_begins.saturating_add(1);
        }
        CommandHandlerResult::Consume
    }

    /// Plugin flight loop handler: records that it ran, then deactivates itself.
    fn mark_flight_loop_ran(&mut self, _: f32, _: f32, _: i32) -> f32 {
        self.probe.flight_loop_ran = true;
        0.0
    }
}

/// The current `command_begins` count, read through `with_state`.
fn command_begins() -> Result<u32, StateError> {
    TestBench::with_state(|bench| bench.probe.command_begins)
}

fn command_plugin_handler_reaches_state() -> TestResult {
    let command = check_ok!(Command::create(
        STATE_TEST_COMMAND,
        "xplm-oxide test bench plugin state command"
    ));
    let handler =
        command.register_plugin_handler::<TestBench>(true, TestBench::count_command_begin);

    let before = check_ok!(command_begins());
    command.once();
    let after = check_ok!(command_begins());
    drop(handler); // unregisters the handler

    check_eq!(after, before.saturating_add(1));
    Ok(())
}

fn reentrant_callback_gets_busy() -> TestResult {
    let command = check_ok!(Command::create(
        STATE_TEST_COMMAND,
        "xplm-oxide test bench plugin state command"
    ));
    let handler =
        command.register_plugin_handler::<TestBench>(true, TestBench::count_command_begin);

    let before = check_ok!(command_begins());
    // Run the command while the plugin is borrowed. X-Plane calls the handler before `once`
    // returns; the handler can't borrow the plugin again, so it gets `Busy` (logged as
    // "command handler: the plugin is already in use") and passes the command on. Before plan 04
    // this deadlocked and froze X-Plane.
    check_ok!(TestBench::with_state(|_| command.once()));
    let after = check_ok!(command_begins());
    drop(handler);

    check_eq!(after, before);
    Ok(())
}

fn other_thread_sees_no_plugin() -> TestResult {
    // The plugin lives in a thread-local on X-Plane's main thread. Another thread has its own,
    // empty, slot. (The spawned thread makes no XPLM calls.)
    let elsewhere = std::thread::spawn(|| TestBench::with_state(|_| ())).join();
    check!(elsewhere.is_ok(), "the spawned thread panicked");
    check_eq!(elsewhere.ok(), Some(Err(StateError::NotLoaded)));
    check_ok!(TestBench::with_state(|_| ()));
    Ok(())
}

/// Waits for a `create_plugin_fn` flight loop to set `flight_loop_ran` in the plugin struct.
struct FlightLoopReachesState {
    /// Dropping the handle destroys the flight loop when the test ends.
    _flight_loop: FlightLoop,
}

fn flight_loop_plugin_fn_reaches_state() -> Result<Box<dyn AsyncTest>, String> {
    check_ok!(TestBench::with_state(
        |bench| bench.probe.flight_loop_ran = false
    ));
    let flight_loop = check_ok!(FlightLoop::create_plugin_fn::<TestBench>(
        FlightLoopPhase::AfterFlightModel,
        TestBench::mark_flight_loop_ran,
    ));
    flight_loop.schedule_loops(1, true);
    Ok(Box::new(FlightLoopReachesState {
        _flight_loop: flight_loop,
    }))
}

impl AsyncTest for FlightLoopReachesState {
    fn poll(&mut self) -> Poll<TestResult> {
        match TestBench::with_state(|bench| bench.probe.flight_loop_ran) {
            Ok(true) => Poll::Ready(Ok(())),
            Ok(false) => Poll::Pending,
            Err(err) => Poll::Ready(Err(format!("could not reach the plugin: {err}"))),
        }
    }

    fn progress(&self) -> Option<String> {
        Some("the plugin flight loop hasn't run".to_owned())
    }
}

/// `send_plugin_message` lends its parameter to the receiver, which can change it, and delivery is
/// synchronous: the receiver (this plugin's `plugin_receive_message`) has run when it returns.
/// Tests run from a flight loop that doesn't hold the plugin struct, so the receiver can reach it.
fn message_lends_data_to_the_receiver() -> TestResult {
    let mut value: i32 = 41;
    send_plugin_message(get_plugin_id(), ADD_ONE_MESSAGE, Some(&mut value));
    check_eq!(value, 42);
    Ok(())
}

/// `plugin_path` asks for the path alone, and agrees with `get_plugin_info`.
fn plugin_path_is_this_plugins_file() -> TestResult {
    let path = check_ok!(plugin_path(get_plugin_id()).ok_or("no path for this plugin"));
    check!(path.is_file(), "{} isn't a file", path.display());
    check!(
        path.extension().is_some_and(|extension| extension == "xpl"),
        "{} isn't an .xpl",
        path.display()
    );
    let info = check_ok!(get_plugin_info(get_plugin_id()));
    check_eq!(path.to_string_lossy(), info.path);
    // An ID no plugin has.
    check_eq!(plugin_path(XPLM_NO_PLUGIN_ID), None);
    Ok(())
}
