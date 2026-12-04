//! Tests for `PublishedDataRef` (datarefs backed by closures, plan 21).
//!
//! Each test publishes a dataref under `xplm_oxide/testbench/published/`, reads or writes it
//! through X-Plane with the ordinary typed handles (`DataRefInt::find` and the others), and drops
//! it at the end, which unregisters it.
//!
//! Expected in `Log.txt`: one `panic in published dataref read` line, and two "logged once"
//! fallback lines (the re-entrant read and the busy plugin).

use std::cell::{Cell, RefCell};
use std::hint::black_box;
use std::rc::Rc;
use std::thread;
use std::time::Instant;

use xplm_oxide::prelude::*;

use super::cases;
use crate::TestBench;
use crate::harness::{TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("published_datarefs":
        read_reaches_the_closure,
        write_reaches_the_closure,
        read_only_refuses_writes,
        int_and_float_reads_as_both,
        float_array_reads_and_writes,
        byte_array_round_trips,
        dropped_dataref_stops_calling,
        panicking_read_is_caught,
        closure_reading_its_own_dataref_gets_its_last_value,
        closures_run_on_the_main_thread,
        plugin_fn_read_reaches_the_plugin,
        plugin_fn_read_while_busy_gets_the_last_value,
        plugin_fn_write_reaches_the_plugin,
        read_timing_is_logged,
    )
}

/// A name for this group's datarefs.
fn name(leaf: &str) -> String {
    format!("xplm_oxide/testbench/published/{leaf}")
}

fn read_reaches_the_closure() -> TestResult {
    let reads = Rc::new(Cell::new(0_i32));
    let counter = Rc::clone(&reads);
    let published = check_ok!(
        PublishedDataRef::builder(&name("counter"))
            .read_int(move || {
                counter.set(counter.get().saturating_add(1));
                counter.get()
            })
            .register()
    );
    let handle = check_ok!(DataRefInt::find(published.name()));
    // Each read runs the closure again.
    check_eq!(handle.get(), 1);
    check_eq!(handle.get(), 2);
    check_eq!(reads.get(), 2);
    Ok(())
}

fn write_reaches_the_closure() -> TestResult {
    let level = Rc::new(Cell::new(0.5_f32));
    let (read, write) = (Rc::clone(&level), Rc::clone(&level));
    let published = check_ok!(
        PublishedDataRef::builder(&name("level"))
            .read_float(move || read.get())
            .write_float(move |value| write.set(value.clamp(0.0, 1.0)))
            .register()
    );
    check!(published.is_writable(), "not writable");
    let handle = check_ok!(DataRefFloat::find(published.name()));
    check_ok!(handle.set(0.25));
    check_eq!(level.get(), 0.25);
    // The write closure clamps, and the read closure reports what it kept.
    check_ok!(handle.set(5.0));
    check_eq!(handle.get(), 1.0);
    Ok(())
}

fn read_only_refuses_writes() -> TestResult {
    let published = check_ok!(
        PublishedDataRef::builder(&name("read_only"))
            .read_double(|| 3.5)
            .register()
    );
    check!(!published.is_writable(), "writable without a write closure");
    let dataref = check_ok!(DataRef::find(published.name()));
    check!(!can_write_dataref(&dataref), "X-Plane says it's writable");
    let handle = check_ok!(DataRefDouble::find(published.name()));
    check!(
        handle.set(1.0).is_err(),
        "writing a read-only dataref succeeded"
    );
    check_eq!(handle.get(), 3.5);
    Ok(())
}

fn int_and_float_reads_as_both() -> TestResult {
    let published = check_ok!(
        PublishedDataRef::builder(&name("int_and_float"))
            .read_int(|| 7)
            .read_float(|| 7.5)
            .register()
    );
    check_eq!(
        published.data_types(),
        &[DataRefType::Int, DataRefType::Float]
    );
    let dataref = check_ok!(DataRef::find(published.name()));
    check_eq!(
        get_dataref_types(&dataref),
        vec![DataRefType::Int, DataRefType::Float]
    );
    check_eq!(check_ok!(DataRefInt::find(published.name())).get(), 7);
    check_eq!(check_ok!(DataRefFloat::find(published.name())).get(), 7.5);
    Ok(())
}

fn float_array_reads_and_writes() -> TestResult {
    let values = Rc::new(RefCell::new(vec![1.0_f32, 2.0, 3.0]));
    let (read, write) = (Rc::clone(&values), Rc::clone(&values));
    let published = check_ok!(
        PublishedDataRef::builder(&name("float_array"))
            .read_float_array(move |out| out.extend_from_slice(&read.borrow()))
            .write_float_array(move |offset, new| {
                // Overwrite what's there; ignore anything past the end.
                let mut values = write.borrow_mut();
                for (slot, value) in values.iter_mut().skip(offset).zip(new) {
                    *slot = *value;
                }
            })
            .register()
    );
    let handle = check_ok!(DataRefFloatArray::find(published.name()));
    check_eq!(handle.get(0, 3), vec![1.0, 2.0, 3.0]);
    check_eq!(handle.get(1, 1), vec![2.0]);
    check_eq!(handle.get(1, 10), vec![2.0, 3.0]); // clamped to what's there
    check_eq!(handle.get(3, 1), Vec::<f32>::new()); // past the end
    check_ok!(handle.set(&[9.0, 8.0], 1));
    check_eq!(*values.borrow(), vec![1.0, 9.0, 8.0]);
    check_eq!(handle.get(0, 3), vec![1.0, 9.0, 8.0]);
    Ok(())
}

fn byte_array_round_trips() -> TestResult {
    let text = Rc::new(RefCell::new(b"hello".to_vec()));
    let (read, write) = (Rc::clone(&text), Rc::clone(&text));
    let published = check_ok!(
        PublishedDataRef::builder(&name("bytes"))
            .read_byte_array(move |out| out.extend_from_slice(&read.borrow()))
            .write_byte_array(move |offset, new| {
                let mut text = write.borrow_mut();
                for (slot, byte) in text.iter_mut().skip(offset).zip(new) {
                    *slot = *byte;
                }
            })
            .register()
    );
    let handle = check_ok!(DataRefByteArray::find(published.name()));
    check_eq!(handle.get(0, 5), b"hello".to_vec());
    check_ok!(handle.set(b"J", 0));
    check_eq!(handle.get(0, 5), b"Jello".to_vec());
    check_eq!(handle.get(1, 3), b"ell".to_vec());
    Ok(())
}

fn dropped_dataref_stops_calling() -> TestResult {
    let reads = Rc::new(Cell::new(0_u32));
    let counter = Rc::clone(&reads);
    let published = check_ok!(
        PublishedDataRef::builder(&name("dropped"))
            .read_int(move || {
                counter.set(counter.get().saturating_add(1));
                42
            })
            .register()
    );
    let handle = check_ok!(DataRefInt::find(published.name()));
    check_eq!(handle.get(), 42);
    drop(published);
    // The handle stays valid but orphaned: X-Plane reads it as 0, without calling the closure.
    check_eq!(handle.get(), 0);
    check_eq!(reads.get(), 1);
    Ok(())
}

// The point of this test is a panic inside a read closure; the library catches it.
#[expect(
    clippy::panic_in_result_fn,
    reason = "the test checks a panicking read closure is caught"
)]
fn panicking_read_is_caught() -> TestResult {
    // One "panic in published dataref read" line in Log.txt is expected.
    let reads = Rc::new(Cell::new(0_u32));
    let counter = Rc::clone(&reads);
    let published = check_ok!(
        PublishedDataRef::builder(&name("panics"))
            .read_int(move || {
                counter.set(counter.get().saturating_add(1));
                assert!(counter.get() != 2, "expected panic from a read closure");
                10
            })
            .register()
    );
    let handle = check_ok!(DataRefInt::find(published.name()));
    check_eq!(handle.get(), 10);
    // The second read panics: the reader gets the last value.
    check_eq!(handle.get(), 10);
    // The closure still runs afterwards.
    check_eq!(handle.get(), 10);
    check_eq!(reads.get(), 3);
    Ok(())
}

fn closure_reading_its_own_dataref_gets_its_last_value() -> TestResult {
    // One "used from inside one of its own closures" line in Log.txt is expected.
    let own_name = name("reads_itself");
    let inner_name = own_name.clone();
    let published = check_ok!(
        PublishedDataRef::builder(&own_name)
            .read_int(move || {
                // Re-entrant: X-Plane calls this dataref's accessor again, which can't run the
                // closure, so it gives the last value.
                let inner = DataRefInt::find(&inner_name).map_or(-100, |own| own.get());
                inner.saturating_add(1)
            })
            .register()
    );
    let handle = check_ok!(DataRefInt::find(published.name()));
    // 0 (no last value yet) + 1, then 1 + 1.
    check_eq!(handle.get(), 1);
    check_eq!(handle.get(), 2);
    Ok(())
}

fn closures_run_on_the_main_thread() -> TestResult {
    // The tests run on X-Plane's main thread (from a flight loop), and X-Plane calls accessors
    // inside the read, on the reader's thread.
    let here = thread::current().id();
    let seen = Rc::new(Cell::new(None));
    let record = Rc::clone(&seen);
    let published = check_ok!(
        PublishedDataRef::builder(&name("thread"))
            .read_int(move || {
                record.set(Some(thread::current().id()));
                0
            })
            .register()
    );
    let _ = check_ok!(DataRefInt::find(published.name())).get();
    check_eq!(seen.get(), Some(here));
    Ok(())
}

impl TestBench {
    /// `read_int_plugin_fn` handler for these tests.
    fn published_value(&mut self) -> i32 {
        self.probe.published_value
    }

    /// `write_int_plugin_fn` handler for these tests.
    fn set_published_value(&mut self, value: i32) {
        self.probe.published_value = value;
    }
}

/// Set the plugin struct's `published_value`.
fn set_probe(value: i32) -> TestResult {
    check_ok!(TestBench::with_state(
        |bench| bench.probe.published_value = value
    ));
    Ok(())
}

fn plugin_fn_read_reaches_the_plugin() -> TestResult {
    let published = check_ok!(
        PublishedDataRef::builder(&name("plugin_read"))
            .read_int_plugin_fn::<TestBench>(TestBench::published_value)
            .register()
    );
    let handle = check_ok!(DataRefInt::find(published.name()));
    set_probe(11)?;
    check_eq!(handle.get(), 11);
    Ok(())
}

fn plugin_fn_read_while_busy_gets_the_last_value() -> TestResult {
    // One "the plugin couldn't be reached" line in Log.txt is expected.
    let published = check_ok!(
        PublishedDataRef::builder(&name("plugin_busy"))
            .read_int_plugin_fn::<TestBench>(TestBench::published_value)
            .register()
    );
    let handle = check_ok!(DataRefInt::find(published.name()));
    set_probe(5)?;
    check_eq!(handle.get(), 5);
    set_probe(6)?;
    // Read while the plugin is borrowed (as from the plugin's own callback): `Busy`.
    check_eq!(check_ok!(TestBench::with_state(|_| handle.get())), 5);
    // Reachable again.
    check_eq!(handle.get(), 6);
    Ok(())
}

fn plugin_fn_write_reaches_the_plugin() -> TestResult {
    let published = check_ok!(
        PublishedDataRef::builder(&name("plugin_write"))
            .read_int_plugin_fn::<TestBench>(TestBench::published_value)
            .write_int_plugin_fn::<TestBench>(TestBench::set_published_value)
            .register()
    );
    let handle = check_ok!(DataRefInt::find(published.name()));
    check_ok!(handle.set(23));
    check_eq!(
        check_ok!(TestBench::with_state(|bench| bench.probe.published_value)),
        23
    );
    Ok(())
}

/// Reads per timing run: enough to average out the clock, small enough to stay well under a frame
/// or two (about 5 ms per run at 50 ns a read).
const TIMED_READS: u32 = 100_000;

/// Time `TIMED_READS` calls of `read`, and log the average in nanoseconds.
fn time_reads(label: &str, mut read: impl FnMut()) {
    let start = Instant::now();
    for _ in 0..TIMED_READS {
        read();
    }
    let per_read = start
        .elapsed()
        .as_nanos()
        .checked_div(u128::from(TIMED_READS))
        .unwrap_or(0);
    log!("[testbench] published_datarefs timing: {label}: {per_read} ns per read\n");
}

/// Logs what a read costs, for plan 21's performance section. There's no limit to pass: times
/// depend on the machine.
fn read_timing_is_logged() -> TestResult {
    let sim = check_ok!(DataRefFloat::find("sim/time/total_running_time_sec"));
    let value_backed = check_ok!(DataRefFloat::create(&name("timing_value"), 1.0));
    let closure = check_ok!(
        PublishedDataRef::builder(&name("timing_closure"))
            .read_float(|| 1.0)
            .register()
    );
    let plugin_fn = check_ok!(
        PublishedDataRef::builder(&name("timing_plugin_fn"))
            .read_float_plugin_fn::<TestBench>(|_| 1.0)
            .register()
    );
    let array = check_ok!(
        PublishedDataRef::builder(&name("timing_array"))
            .read_float_array(|out| out.extend_from_slice(&[1.0; 8]))
            .register()
    );
    let closure_handle = check_ok!(DataRefFloat::find(closure.name()));
    let plugin_fn_handle = check_ok!(DataRefFloat::find(plugin_fn.name()));
    let array_handle = check_ok!(DataRefFloatArray::find(array.name()));

    time_reads("sim dataref", || {
        let _ = black_box(sim.get());
    });
    time_reads("value-backed dataref", || {
        let _ = black_box(value_backed.get());
    });
    time_reads("closure dataref", || {
        let _ = black_box(closure_handle.get());
    });
    time_reads("plugin_fn closure dataref", || {
        let _ = black_box(plugin_fn_handle.get());
    });
    // `get` asks for the length, then the values, and allocates the result: the closure runs
    // twice.
    time_reads("closure float array (8 values)", || {
        let _ = black_box(array_handle.get(0, 8));
    });
    Ok(())
}
