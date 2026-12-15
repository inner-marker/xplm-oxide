//! Tests for `xplmwrap_utilities`.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::task::Poll;

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("utilities":
        versions_meet_sdk_440,
        running_xplane_meets_every_enabled_sdk_level,
        system_path_is_a_directory,
        system_path_has_no_nul_padding,
        prefs_path_is_absolute,
        extract_file_and_path_splits,
        directory_separator_matches_platform,
        directory_contents_lists_resources,
        builtin_command_is_found,
        unknown_command_is_an_error,
        custom_command_handler_fires,
        panicking_command_handler_is_caught,
        command_handler_dropped_in_its_own_callback_stops,
        reentrant_command_handler_is_passed_on,
        battery_toggle_changes_dataref async(3),
        virtual_key_description_is_readable,
        pro_license_status_is_settled,
    )
}

fn versions_meet_sdk_440() -> TestResult {
    let (xplane, xplm, host) = get_versions();
    // X-Plane 12.4.4 reports 12441.
    check!(
        xplane >= 12_440,
        "X-Plane version {xplane} is older than 12.4.4"
    );
    check!(xplm >= 440, "XPLM version {xplm} is older than 4.4.0");
    check!(
        matches!(host, Some(HostApplicationID::XPlane)),
        "unexpected host application: {host:?}"
    );
    Ok(())
}

/// `require_sdk_version` accepts every level up to the one the test bench is built with (4.4, as
/// it needs `imgui`), using the version X-Plane reports.
fn running_xplane_meets_every_enabled_sdk_level() -> TestResult {
    check_eq!(SdkVersion::ENABLED, SdkVersion::V440);
    let levels = [
        SdkVersion::V400,
        SdkVersion::V410,
        SdkVersion::V420,
        SdkVersion::V430,
        SdkVersion::V440,
    ];
    for level in levels {
        check_ok!(require_sdk_version(level));
    }
    Ok(())
}

fn system_path_is_a_directory() -> TestResult {
    let path = FilePathUtilities::new().get_system_path();
    check!(
        Path::new(&path).is_dir(),
        "system path is not a directory: {path:?}"
    );
    check!(
        Path::new(&path).join("Resources").is_dir(),
        "no Resources folder in {path:?}"
    );
    Ok(())
}

fn system_path_has_no_nul_padding() -> TestResult {
    let path = FilePathUtilities::new().get_system_path();
    check!(
        !path.contains('\0'),
        "system path contains NUL bytes ({} chars)",
        path.len()
    );
    Ok(())
}

fn prefs_path_is_absolute() -> TestResult {
    let path = FilePathUtilities::new().get_prefs_path();
    check!(
        !path.contains('\0'),
        "prefs path contains NUL bytes ({} chars)",
        path.len()
    );
    check!(
        Path::new(&path).is_absolute(),
        "prefs path is not absolute: {path:?}"
    );
    Ok(())
}

fn extract_file_and_path_splits() -> TestResult {
    let (path, file) = FilePathUtilities::new().extract_file_and_path("/one/two/three.txt");
    check_eq!(path, "/one/two");
    check_eq!(file, "three.txt");
    Ok(())
}

fn directory_separator_matches_platform() -> TestResult {
    check_eq!(
        FilePathUtilities::new().get_directory_separator(),
        std::path::MAIN_SEPARATOR_STR
    );
    Ok(())
}

fn directory_contents_lists_resources() -> TestResult {
    let utils = FilePathUtilities::new();
    let entries = check_ok!(utils.get_directory_contents(&utils.get_system_path()));
    check!(
        entries.iter().any(|entry| entry == "Resources"),
        "Resources not listed in {entries:?}"
    );
    Ok(())
}

fn builtin_command_is_found() -> TestResult {
    let command = check_ok!(Command::find("sim/operation/quit"));
    check_eq!(command.name(), "sim/operation/quit");
    Ok(())
}

fn unknown_command_is_an_error() -> TestResult {
    check!(
        Command::find("xplm_oxide/testbench/does_not_exist").is_err(),
        "finding a non-existent command succeeded"
    );
    Ok(())
}

fn custom_command_handler_fires() -> TestResult {
    let command = check_ok!(Command::create(
        "xplm_oxide/testbench/test_command",
        "xplm-oxide test bench command"
    ));

    let calls = Rc::new(Cell::new(0_u32));
    let handler_calls = Rc::clone(&calls);
    let handler = command.register_handler(true, move |_phase| {
        handler_calls.set(handler_calls.get().saturating_add(1));
        CommandHandlerResult::Consume
    });

    command.once();
    drop(handler); // unregisters the handler

    check!(calls.get() >= 1, "handler was not called by Command::once");
    Ok(())
}

// Observed sim change: fire a built-in command and watch a dataref react over the next frames.
// Names from `Commands.txt` and `DataRefs.txt`. Needs an aircraft whose battery switch follows
// the default command (e.g. the default C172); a custom one may ignore it and time out.

const BATTERY_1_TOGGLE: &str = "sim/electrical/battery_1_toggle";
/// `int[8]`, one per battery, 0 or 1. Battery 1 is index 0.
const BATTERY_ON: &str = "sim/cockpit2/electrical/battery_on";

/// Toggles battery 1, waits for `battery_on` to change, then toggles it back and waits for the
/// original value.
struct BatteryToggle {
    battery_on: DataRefIntArray,
    toggle: Command,
    original: i32,
    /// `false`: waiting for the first toggle to show. `true`: toggled back, waiting for `original`.
    restoring: bool,
}

impl BatteryToggle {
    /// Battery 1's current state, or `None` if the array read came back empty.
    fn battery_1(&self) -> Option<i32> {
        self.battery_on.get(0, 1).first().copied()
    }
}

fn battery_toggle_changes_dataref() -> Result<Box<dyn AsyncTest>, String> {
    let battery_on = check_ok!(DataRefIntArray::find(BATTERY_ON));
    let toggle = check_ok!(Command::find(BATTERY_1_TOGGLE));
    let Some(original) = battery_on.get(0, 1).first().copied() else {
        return Err(format!("{BATTERY_ON}[0] could not be read"));
    };

    toggle.once();
    Ok(Box::new(BatteryToggle {
        battery_on,
        toggle,
        original,
        restoring: false,
    }))
}

impl AsyncTest for BatteryToggle {
    fn poll(&mut self) -> Poll<TestResult> {
        let Some(now) = self.battery_1() else {
            return Poll::Ready(Err(format!("{BATTERY_ON}[0] could not be read")));
        };
        if !self.restoring {
            // The change may already show on the first poll; either way, switch it back now.
            if now != self.original {
                self.toggle.once();
                self.restoring = true;
            }
            Poll::Pending
        } else if now == self.original {
            Poll::Ready(Ok(()))
        } else {
            Poll::Pending
        }
    }

    fn progress(&self) -> Option<String> {
        let now = self
            .battery_1()
            .map_or_else(|| "unreadable".to_owned(), |now| now.to_string());
        let waiting = if self.restoring {
            "waiting for it to switch back"
        } else {
            "waiting for the toggle"
        };
        Some(format!(
            "battery 1 is {now}, original {}, {waiting}",
            self.original
        ))
    }
}

impl Drop for BatteryToggle {
    /// Put the battery back if the test ended (timeout or panic) with it still toggled.
    fn drop(&mut self) {
        if self.battery_1().is_some_and(|now| now != self.original) {
            self.toggle.once();
        }
    }
}

// The point of this test is to panic inside a command handler.
#[allow(clippy::panic, clippy::panic_in_result_fn)]
fn panicking_command_handler_is_caught() -> TestResult {
    // The library catches the panic at the X-Plane boundary and logs it: one
    // "panic in command handler callback" line in Log.txt is expected.
    let command = check_ok!(Command::create(
        "xplm_oxide/testbench/panicking_command",
        "xplm-oxide test bench panicking command"
    ));
    let calls = Rc::new(Cell::new(0_u32));
    let handler_calls = Rc::clone(&calls);
    let handler = command.register_handler(true, move |_phase| {
        handler_calls.set(handler_calls.get().saturating_add(1));
        panic!("expected panic from a command handler");
    });

    command.once(); // would abort X-Plane if the panic escaped
    drop(handler);

    check!(calls.get() >= 1, "the panicking handler was not called");
    Ok(())
}

/// A command handler that drops its own handle, then keeps using its captured values.
///
/// Freeing the closure while it runs would be a use-after-free: the library leaks its state
/// instead (one "`CommandHandler` dropped inside its own callback" line in `Log.txt` is expected),
/// and the handler isn't called for the command's end phase.
fn command_handler_dropped_in_its_own_callback_stops() -> TestResult {
    let command = check_ok!(Command::create(
        "xplm_oxide/testbench/self_dropping_command",
        "xplm-oxide test bench command whose handler drops itself"
    ));
    let slot: Rc<RefCell<Option<CommandHandler>>> = Rc::new(RefCell::new(None));
    let calls = Rc::new(Cell::new(0_u32));
    let handler_slot = Rc::clone(&slot);
    let handler_calls = Rc::clone(&calls);
    let handler = command.register_handler(true, move |_phase| {
        let own_handle = handler_slot.borrow_mut().take();
        drop(own_handle);
        // Uses the closure's captures after the drop: freed memory, before the fix.
        handler_calls.set(handler_calls.get().saturating_add(1));
        CommandHandlerResult::Consume
    });
    *slot.borrow_mut() = Some(handler);

    command.once(); // begin (the handler drops itself), then end (no handler left)

    check!(
        slot.borrow().is_none(),
        "the handler didn't drop its handle"
    );
    check_eq!(calls.get(), 1);
    Ok(())
}

/// A command handler that runs its own command: X-Plane calls the handler again while it's
/// running. The inner calls can't borrow the closure a second time, so they're passed on to
/// X-Plane, and only the outer phases reach the closure, in order.
///
/// `Command::once` sends three phases, begin, one continue and end (seen in-sim: plan 31's first
/// run), so three "command handler called while it's already running" lines in `Log.txt` are
/// expected, one per inner phase.
fn reentrant_command_handler_is_passed_on() -> TestResult {
    const NAME: &str = "xplm_oxide/testbench/reentrant_command";
    let command = check_ok!(Command::create(
        NAME,
        "xplm-oxide test bench command whose handler runs it again"
    ));
    // Every phase that reaches the closure. An inner call getting through would show up as a
    // second `Begin` (or an extra phase) between the outer ones.
    let phases: Rc<RefCell<Vec<CommandPhase>>> = Rc::new(RefCell::new(Vec::new()));
    let handler_phases = Rc::clone(&phases);
    let handler = command.register_handler(true, move |phase| {
        handler_phases.borrow_mut().push(phase);
        if phase == CommandPhase::Begin
            && let Ok(again) = Command::find(NAME)
        {
            again.once(); // re-enters this handler, for each of its phases
        }
        CommandHandlerResult::Consume
    });

    command.once();
    drop(handler);

    let seen = phases.borrow().clone();
    check_eq!(
        seen,
        vec![
            CommandPhase::Begin,
            CommandPhase::Continue,
            CommandPhase::End
        ]
    );
    Ok(())
}

/// `VirtualKey::description` returns X-Plane's name for a key. The exact names depend on the
/// platform and keyboard layout, so the test only checks they're there, and logs a few.
fn virtual_key_description_is_readable() -> TestResult {
    let keys = [
        VirtualKey::A,
        VirtualKey::Digit1,
        VirtualKey::F1,
        VirtualKey::PageUp,
        VirtualKey::NumpadEnter,
    ];
    for key in keys {
        let description = key.description();
        log!("[testbench] virtual key {key:?} describes as {description:?}\n");
        check!(description.is_some(), "{key:?} has no description");
    }
    Ok(())
}

/// The test bench runs from its menu, long after start-up, so X-Plane's licence check has
/// finished: the status is a known value other than `Unknown`.
fn pro_license_status_is_settled() -> TestResult {
    let status = get_pro_license_status();
    log!("testbench: Pro licence status is {status:?}\n");
    check!(
        matches!(
            status,
            Some(ProLicenseStatus::NotLicensed | ProLicenseStatus::Licensed)
        ),
        "expected a settled Pro licence status, got {status:?}"
    );
    Ok(())
}
