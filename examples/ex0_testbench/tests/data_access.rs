//! Tests for `xplmwrap_data_access`.

use std::cell::Cell;
use std::rc::Rc;
use std::task::Poll;
use std::time::{Duration, Instant};

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("data_access":
        sim_dataref_is_readable,
        read_only_sim_dataref_rejects_writes,
        unknown_dataref_is_an_error,
        wrong_type_is_an_error,
        custom_int_round_trips,
        custom_float_round_trips,
        custom_double_round_trips,
        custom_int_array_round_trips,
        custom_float_array_round_trips,
        custom_byte_array_round_trips,
        dataref_types_match_xplane,
        dataref_info_is_reported,
        dataref_count_is_large,
        shared_int_round_trips,
        sharing_with_another_type_is_refused,
        shared_float_array_round_trips,
        own_write_notifies_at_once,
        message_to_ex14_is_handled_before_send_returns,
        other_plugins_write_notifies async(3),
        dropped_shared_data_stops_notifications async(3),
    )
}

const RUNNING_TIME: &str = "sim/time/total_running_time_sec";
/// Read-only according to DataRefs.txt. (Unlike `RUNNING_TIME`, which is writable.)
const INTERNAL_VERSION: &str = "sim/version/xplane_internal_version";

fn sim_dataref_is_readable() -> TestResult {
    let running_time = check_ok!(DataRefFloat::find(RUNNING_TIME));
    check!(
        running_time.get() > 0.0,
        "{RUNNING_TIME} = {}",
        running_time.get()
    );
    Ok(())
}

fn read_only_sim_dataref_rejects_writes() -> TestResult {
    let version = check_ok!(DataRefInt::find(INTERNAL_VERSION));
    let before = version.get();
    check!(
        version.set(0).is_err(),
        "writing read-only {INTERNAL_VERSION} succeeded"
    );
    check_eq!(version.get(), before);
    Ok(())
}

fn unknown_dataref_is_an_error() -> TestResult {
    check!(
        DataRef::find("xplm_oxide/testbench/does_not_exist").is_err(),
        "finding a non-existent dataref succeeded"
    );
    Ok(())
}

fn wrong_type_is_an_error() -> TestResult {
    // total_running_time_sec is a float, not an int array.
    check!(
        DataRefIntArray::find(RUNNING_TIME).is_err(),
        "found a float dataref as an int array"
    );
    Ok(())
}

fn custom_int_round_trips() -> TestResult {
    let name = "xplm_oxide/testbench/int";
    let owned = check_ok!(DataRefInt::create(name, 7));
    check_eq!(owned.get(), 7);
    check_ok!(owned.set(42));
    check_eq!(owned.get(), 42);

    // A second, non-owning handle found by name sees the same value.
    let found = check_ok!(DataRefInt::find(name));
    check_eq!(found.get(), 42);
    Ok(())
}

fn custom_float_round_trips() -> TestResult {
    let owned = check_ok!(DataRefFloat::create("xplm_oxide/testbench/float", 1.5));
    check_eq!(owned.get(), 1.5);
    check_ok!(owned.set(-2.25));
    check_eq!(owned.get(), -2.25);
    Ok(())
}

fn custom_double_round_trips() -> TestResult {
    let owned = check_ok!(DataRefDouble::create("xplm_oxide/testbench/double", 1.0e9));
    check_eq!(owned.get(), 1.0e9);
    check_ok!(owned.set(-0.125));
    check_eq!(owned.get(), -0.125);
    Ok(())
}

fn custom_int_array_round_trips() -> TestResult {
    let owned = check_ok!(DataRefIntArray::create(
        "xplm_oxide/testbench/int_array",
        vec![1, 2, 3]
    ));
    check_eq!(owned.get(0, 3), vec![1, 2, 3]);
    check_ok!(owned.set(&[9], 1));
    check_eq!(owned.get(0, 3), vec![1, 9, 3]);
    check_eq!(owned.get(2, 1), vec![3]);
    Ok(())
}

fn custom_float_array_round_trips() -> TestResult {
    let owned = check_ok!(DataRefFloatArray::create(
        "xplm_oxide/testbench/float_array",
        vec![0.5, 1.5]
    ));
    check_eq!(owned.get(0, 2), vec![0.5, 1.5]);
    check_ok!(owned.set(&[4.0, 8.0], 0));
    check_eq!(owned.get(0, 2), vec![4.0, 8.0]);
    check_eq!(owned.get(1, 1), vec![8.0]);
    check_eq!(owned.get(1, 10), vec![8.0]); // clamped to what is available
    Ok(())
}

fn custom_byte_array_round_trips() -> TestResult {
    let owned = check_ok!(DataRefByteArray::create(
        "xplm_oxide/testbench/bytes",
        b"hello".to_vec()
    ));
    check_eq!(owned.get(0, 5), b"hello".to_vec());
    check_ok!(owned.set(b"J", 0));
    check_eq!(owned.get(0, 5), b"Jello".to_vec());
    check_eq!(owned.get(1, 3), b"ell".to_vec());
    check_eq!(owned.get(5, 1), Vec::<u8>::new()); // past the end
    Ok(())
}

fn dataref_types_match_xplane() -> TestResult {
    // A float dataref must report exactly Float. (A bug once compared the type bits against the
    // enum's position, which reported floats as Int + Float and ints as nothing.)
    let running_time = check_ok!(DataRef::find(RUNNING_TIME));
    check_eq!(get_dataref_types(&running_time), vec![DataRefType::Float]);

    let version = check_ok!(DataRef::find(INTERNAL_VERSION));
    check_eq!(get_dataref_types(&version), vec![DataRefType::Int]);
    Ok(())
}

fn dataref_info_is_reported() -> TestResult {
    let running_time = check_ok!(DataRef::find(RUNNING_TIME));
    let info = check_ok!(running_time.info().ok_or("info() returned None"));
    check_eq!(info.name, RUNNING_TIME);
    check_eq!(info.data_type, DataRefType::Float);
    check!(info.writable, "{RUNNING_TIME} should be writable");

    // A sim dataref is owned by X-Plane itself.
    check_eq!(info.owner, XPLM_PLUGIN_XPLANE);
    Ok(())
}

fn dataref_count_is_large() -> TestResult {
    // X-Plane 12 publishes several thousand datarefs.
    let count = count_datarefs();
    check!(count > 1000, "count_datarefs() returned {count}");
    Ok(())
}

// ----------------------------------------------------------------------------
// Shared data (`SharedData`)
//
// Shared data stays in X-Plane after it's unshared, so a second run of the test bench finds the
// values the first one left. The tests don't assume a starting value.

/// The counter `ex14_shared_data` shares, and the message that asks it to increment it. Both must
/// match `examples/ex14_shared_data.rs`.
const EX14_COUNTER: &str = "xplm_oxide/example/shared_counter";
const EX14_INCREMENT_MESSAGE: u32 = 0x0100_1401;
const EX14_SIGNATURE: &str = "com.innermarker.xplm-oxide.ex14_shared_data";

/// How long to wait for notifications that may come a frame or two late, or not at all.
const SETTLE: Duration = Duration::from_millis(200);

fn shared_int_round_trips() -> TestResult {
    let shared = check_ok!(SharedData::share(
        "xplm_oxide/testbench/shared_int",
        DataRefType::Int
    ));
    check_eq!(shared.data_type(), DataRefType::Int);
    let value = check_ok!(DataRefInt::find(shared.name()));
    check_ok!(value.set(1234));
    check_eq!(value.get(), 1234);
    check_ok!(value.set(-5));
    check_eq!(value.get(), -5);
    Ok(())
}

fn sharing_with_another_type_is_refused() -> TestResult {
    let name = "xplm_oxide/testbench/shared_type_mismatch";
    let _as_int = check_ok!(SharedData::share(name, DataRefType::Int));
    check_eq!(
        SharedData::share(name, DataRefType::Float).err(),
        Some(ShareError::TypeMismatch {
            name: name.to_owned()
        })
    );
    Ok(())
}

fn shared_float_array_round_trips() -> TestResult {
    let shared = check_ok!(SharedData::share(
        "xplm_oxide/testbench/shared_float_array",
        DataRefType::FloatArray
    ));
    let array = check_ok!(DataRefFloatArray::find(shared.name()));
    // The SDK doesn't say how big a shared array is. X-Plane 12.4.4 starts it with one element
    // and grows it to fit writes (a second run finds the three values the first left).
    check!(!array.get(0, 1000).is_empty(), "the shared array is empty");
    check_ok!(array.set(&[1.5, 2.5, 3.5], 0));
    check_eq!(array.get(0, 1000).len(), 3);
    check_eq!(array.get(0, 3), vec![1.5, 2.5, 3.5]);
    Ok(())
}

/// A shared-data callback that counts its calls in the returned cell.
fn counting_callback() -> (Rc<Cell<u32>>, impl FnMut() + 'static) {
    let calls = Rc::new(Cell::new(0_u32));
    let counter = Rc::clone(&calls);
    (calls, move || counter.set(counter.get().saturating_add(1)))
}

// ----------------------------------------------------------------------------
// A plugin's own writes

/// The SDK contradicts itself on whether a plugin is told about its own writes. X-Plane 12.4.4
/// tells it, inside the write; `SharedData`'s docs say so, and this test keeps them honest.
fn own_write_notifies_at_once() -> TestResult {
    let (calls, callback) = counting_callback();
    let shared = check_ok!(SharedData::share_with_callback(
        "xplm_oxide/testbench/shared_own_write",
        DataRefType::Int,
        callback
    ));
    let value = check_ok!(DataRefInt::find(shared.name()));
    check_ok!(value.set(value.get().wrapping_add(1)));
    check_eq!(calls.get(), 1);
    Ok(())
}

// ----------------------------------------------------------------------------
// Another plugin's writes (needs `ex14_shared_data`)

/// Find `ex14_shared_data`, or explain how to install it.
fn require_ex14() -> Result<XPLMPluginID, String> {
    let id = find_plugin_by_signature(EX14_SIGNATURE);
    if id == XPLM_NO_PLUGIN_ID {
        return Err("ex14_shared_data isn't loaded; install it with \
             `python3 scripts/install_plugin.py ex14_shared_data` and restart X-Plane"
            .to_owned());
    }
    if !is_plugin_enabled(id) {
        return Err("ex14_shared_data is loaded but disabled; enable it".to_owned());
    }
    Ok(id)
}

/// Ask `ex14_shared_data` to add 1 to the shared counter. It answers synchronously, inside this
/// call (`message_to_ex14_is_handled_before_send_returns` checks that).
fn ask_ex14_to_increment(ex14: XPLMPluginID) {
    // No parameter: `None` sends a null pointer.
    send_plugin_message::<()>(ex14, EX14_INCREMENT_MESSAGE, None);
}

/// Another plugin handles a message before `send_plugin_message` returns: `ex14` has incremented
/// its counter by then.
fn message_to_ex14_is_handled_before_send_returns() -> TestResult {
    let ex14 = require_ex14()?;
    let _shared = check_ok!(SharedData::share(EX14_COUNTER, DataRefType::Int));
    let counter = check_ok!(DataRefInt::find(EX14_COUNTER));
    let before = counter.get();
    ask_ex14_to_increment(ex14);
    check_incremented(&counter, before)
}

/// Shares the counter with a callback, asks `ex14` to increment it, and waits for the callback.
struct OtherPluginWrite {
    _shared: SharedData,
    counter: DataRefInt,
    calls: Rc<Cell<u32>>,
    before: i32,
}

fn other_plugins_write_notifies() -> Result<Box<dyn AsyncTest>, String> {
    let ex14 = require_ex14()?;
    let (calls, callback) = counting_callback();
    let shared = SharedData::share_with_callback(EX14_COUNTER, DataRefType::Int, callback)
        .map_err(|err| format!("could not share {EX14_COUNTER}: {err}"))?;
    let counter =
        DataRefInt::find(EX14_COUNTER).map_err(|err| format!("could not find it: {err}"))?;
    let before = counter.get();
    ask_ex14_to_increment(ex14);
    Ok(Box::new(OtherPluginWrite {
        _shared: shared,
        counter,
        calls,
        before,
    }))
}

impl AsyncTest for OtherPluginWrite {
    fn poll(&mut self) -> Poll<TestResult> {
        if self.calls.get() == 0 {
            return Poll::Pending;
        }
        Poll::Ready(check_incremented(&self.counter, self.before))
    }

    fn progress(&self) -> Option<String> {
        Some(format!(
            "the callback hasn't run; the counter went from {} to {}",
            self.before,
            self.counter.get()
        ))
    }
}

fn check_incremented(counter: &DataRefInt, before: i32) -> TestResult {
    check_eq!(counter.get(), before.wrapping_add(1));
    Ok(())
}

/// Shares the counter with a callback, drops it, then asks `ex14` to increment: the counter
/// changes, and the dropped callback doesn't run.
struct DroppedThenWritten {
    /// Keeps the counter shared (without a callback) after the watched share is dropped.
    _keep: SharedData,
    counter: DataRefInt,
    calls: Rc<Cell<u32>>,
    before: i32,
    written: Instant,
}

fn dropped_shared_data_stops_notifications() -> Result<Box<dyn AsyncTest>, String> {
    let ex14 = require_ex14()?;
    let keep = SharedData::share(EX14_COUNTER, DataRefType::Int)
        .map_err(|err| format!("could not share {EX14_COUNTER}: {err}"))?;
    let (calls, callback) = counting_callback();
    let watched = SharedData::share_with_callback(EX14_COUNTER, DataRefType::Int, callback)
        .map_err(|err| format!("could not share {EX14_COUNTER} again: {err}"))?;
    drop(watched);
    let counter =
        DataRefInt::find(EX14_COUNTER).map_err(|err| format!("could not find it: {err}"))?;
    let before = counter.get();
    ask_ex14_to_increment(ex14);
    Ok(Box::new(DroppedThenWritten {
        _keep: keep,
        counter,
        calls,
        before,
        written: Instant::now(),
    }))
}

impl AsyncTest for DroppedThenWritten {
    fn poll(&mut self) -> Poll<TestResult> {
        if self.written.elapsed() < SETTLE {
            return Poll::Pending;
        }
        Poll::Ready(check_not_notified(self))
    }
}

fn check_not_notified(test: &DroppedThenWritten) -> TestResult {
    check_incremented(&test.counter, test.before)?;
    check_eq!(test.calls.get(), 0);
    Ok(())
}
