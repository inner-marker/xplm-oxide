//! Tests for `xplmwrap_processing` (flight loops).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::Poll;
use std::time::{Duration, Instant};

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("processing":
        flight_loop_fires_after_delay async(3),
        panicking_flight_loop_is_caught async(3),
        before_flight_model_phase_fires async(3),
        schedule_loops_waits_for_frames async(3),
        schedule_every_frame_runs_until_deactivated async(3),
        deactivated_flight_loop_can_be_rescheduled async(3),
        flight_loop_dropped_in_its_own_callback_stops async(3),
    )
}

/// How long after scheduling the flight loop should fire.
const DELAY: Duration = Duration::from_millis(500);
/// Frames are discrete, but the flight loop must not fire noticeably early.
const EARLIEST: Duration = Duration::from_millis(450);

struct FlightLoopFires {
    /// Dropping the handle destroys the flight loop when the test ends.
    _flight_loop: FlightLoop,
    scheduled: Instant,
    /// Set by the flight loop callback when it runs.
    fired: Rc<Cell<Option<Instant>>>,
}

fn flight_loop_fires_after_delay() -> Result<Box<dyn AsyncTest>, String> {
    let fired = Rc::new(Cell::new(None));
    let callback_fired = Rc::clone(&fired);
    let flight_loop = check_ok!(FlightLoop::create(
        FlightLoopPhase::AfterFlightModel,
        move |_, _, _| {
            callback_fired.set(Some(Instant::now()));
            0.0 // Run once.
        }
    ));

    let scheduled = Instant::now();
    flight_loop.schedule_seconds(DELAY.as_secs_f32(), true);
    Ok(Box::new(FlightLoopFires {
        _flight_loop: flight_loop,
        scheduled,
        fired,
    }))
}

impl AsyncTest for FlightLoopFires {
    fn poll(&mut self) -> Poll<TestResult> {
        match self.fired.get() {
            Some(fired) => Poll::Ready(check_delay(fired.duration_since(self.scheduled))),
            None => Poll::Pending,
        }
    }
}

fn check_delay(delay: Duration) -> TestResult {
    check!(
        delay >= EARLIEST,
        "flight loop fired after {:.0} ms, scheduled for {:.0} ms",
        delay.as_secs_f64() * 1000.0,
        DELAY.as_secs_f64() * 1000.0
    );
    Ok(())
}

/// A flight loop whose callback panics. The library catches the panic at the X-Plane boundary,
/// logs it, and deactivates the loop.
struct PanickingFlightLoop {
    /// Dropping the handle destroys the flight loop when the test ends.
    _flight_loop: FlightLoop,
    /// How many times the callback ran.
    calls: Rc<Cell<u32>>,
    /// When the callback first ran.
    first_call: Option<Instant>,
}

// The point of this test is to panic inside a flight loop callback.
#[allow(clippy::panic, clippy::panic_in_result_fn)]
fn panicking_flight_loop_is_caught() -> Result<Box<dyn AsyncTest>, String> {
    // One "panic in flight loop callback" line in Log.txt is expected.
    let calls = Rc::new(Cell::new(0_u32));
    let callback_calls = Rc::clone(&calls);
    let flight_loop = check_ok!(FlightLoop::create(
        FlightLoopPhase::AfterFlightModel,
        move |_, _, _| {
            callback_calls.set(callback_calls.get().saturating_add(1));
            panic!("expected panic from a flight loop");
        }
    ));
    flight_loop.schedule_every_frame();
    Ok(Box::new(PanickingFlightLoop {
        _flight_loop: flight_loop,
        calls,
        first_call: None,
    }))
}

impl AsyncTest for PanickingFlightLoop {
    fn poll(&mut self) -> Poll<TestResult> {
        if self.calls.get() == 0 {
            return Poll::Pending;
        }
        // Give a deactivated loop a few frames to prove it isn't called again.
        let first_call = *self.first_call.get_or_insert_with(Instant::now);
        if first_call.elapsed() < Duration::from_millis(200) {
            return Poll::Pending;
        }
        Poll::Ready(check_called_once(self.calls.get()))
    }

    fn progress(&self) -> Option<String> {
        Some(format!("the flight loop ran {} times", self.calls.get()))
    }
}

fn check_called_once(calls: u32) -> TestResult {
    check_eq!(calls, 1);
    Ok(())
}

/// A flight loop whose callback counts itself in `calls`. Dropping `flight_loop` destroys it.
struct Counting {
    flight_loop: FlightLoop,
    calls: Rc<Cell<u32>>,
}

/// Creates a flight loop that counts its calls and doesn't reschedule itself.
fn counting_loop(phase: FlightLoopPhase) -> Result<Counting, String> {
    let calls = Rc::new(Cell::new(0_u32));
    let callback_calls = Rc::clone(&calls);
    let flight_loop = check_ok!(FlightLoop::create(phase, move |_, _, _| {
        callback_calls.set(callback_calls.get().saturating_add(1));
        0.0
    }));
    Ok(Counting { flight_loop, calls })
}

fn before_flight_model_phase_fires() -> Result<Box<dyn AsyncTest>, String> {
    let counting = counting_loop(FlightLoopPhase::BeforeFlightModel)?;
    counting.flight_loop.schedule_every_frame();
    Ok(Box::new(counting))
}

impl AsyncTest for Counting {
    fn poll(&mut self) -> Poll<TestResult> {
        if self.calls.get() == 0 {
            return Poll::Pending;
        }
        Poll::Ready(Ok(()))
    }

    fn progress(&self) -> Option<String> {
        Some(format!("the flight loop ran {} times", self.calls.get()))
    }
}

/// Counts flight loop callbacks with an every-loop flight loop, to compare with `schedule_loops`.
struct LoopsWait {
    target: Counting,
    frames: Counting,
}

/// How many flight loops the target waits for.
///
/// A flight loop is one flight model iteration, not one frame. X-Plane's "Flight Models per Frame"
/// setting runs 2 to 10 of them per frame, and no dataref reports it, so the test can't know the
/// setting. An every-loop flight loop is called once per frame (seen in-sim at 2 per frame: a
/// 10-loop wait fired after 5 callbacks). So waiting 10 loops takes 10 / N frames: 5 at N = 2, down
/// to 1 at N = 10.
const WAIT_LOOPS: u32 = 10;
/// The fewest callbacks the wait can take: 10 flight models per frame.
const MIN_CALLBACKS: u32 = 1;
/// The most callbacks the wait can take: 2 flight models per frame (5), plus a frame of slack.
const MAX_CALLBACKS: u32 = 6;

fn schedule_loops_waits_for_frames() -> Result<Box<dyn AsyncTest>, String> {
    let target = counting_loop(FlightLoopPhase::AfterFlightModel)?;
    let frame_count = Rc::new(Cell::new(0_u32));
    let callback_count = Rc::clone(&frame_count);
    let frame_loop = check_ok!(FlightLoop::create(
        FlightLoopPhase::BeforeFlightModel,
        move |_, _, _| {
            callback_count.set(callback_count.get().saturating_add(1));
            -1.0
        }
    ));
    frame_loop.schedule_every_frame();
    target.flight_loop.schedule_loops(WAIT_LOOPS, true);
    let frames = Counting {
        flight_loop: frame_loop,
        calls: frame_count,
    };
    Ok(Box::new(LoopsWait { target, frames }))
}

impl AsyncTest for LoopsWait {
    fn poll(&mut self) -> Poll<TestResult> {
        if self.target.calls.get() == 0 {
            return Poll::Pending;
        }
        Poll::Ready(check_frames(self.frames.calls.get()))
    }

    fn progress(&self) -> Option<String> {
        Some(format!(
            "{} callbacks counted, target ran {} times",
            self.frames.calls.get(),
            self.target.calls.get()
        ))
    }
}

fn check_frames(callbacks: u32) -> TestResult {
    check!(
        (MIN_CALLBACKS..=MAX_CALLBACKS).contains(&callbacks),
        "fired after {callbacks} callbacks of an every-loop flight loop, expected {MIN_CALLBACKS} to {MAX_CALLBACKS} \
         (for 2 to 10 flight models per frame)"
    );
    Ok(())
}

/// The callback runs each frame until the test calls `deactivate`, then must stop.
struct EveryFrameThenStop {
    counting: Counting,
    /// Set when `deactivate` was called: the call count then, and when.
    stopped: Option<(u32, Instant)>,
}

fn schedule_every_frame_runs_until_deactivated() -> Result<Box<dyn AsyncTest>, String> {
    let calls = Rc::new(Cell::new(0_u32));
    let callback_calls = Rc::clone(&calls);
    let flight_loop = check_ok!(FlightLoop::create(
        FlightLoopPhase::AfterFlightModel,
        move |_, _, _| {
            callback_calls.set(callback_calls.get().saturating_add(1));
            -1.0
        }
    ));
    flight_loop.schedule_every_frame();
    Ok(Box::new(EveryFrameThenStop {
        counting: Counting { flight_loop, calls },
        stopped: None,
    }))
}

impl AsyncTest for EveryFrameThenStop {
    fn poll(&mut self) -> Poll<TestResult> {
        let calls = self.counting.calls.get();
        let Some((calls_at_stop, stopped_at)) = self.stopped else {
            if calls >= 3 {
                self.counting.flight_loop.deactivate();
                self.stopped = Some((calls, Instant::now()));
            }
            return Poll::Pending;
        };
        if stopped_at.elapsed() < Duration::from_millis(200) {
            return Poll::Pending;
        }
        Poll::Ready(check_eq_calls(calls, calls_at_stop))
    }

    fn progress(&self) -> Option<String> {
        Some(format!(
            "the flight loop ran {} times",
            self.counting.calls.get()
        ))
    }
}

fn check_eq_calls(calls: u32, calls_at_stop: u32) -> TestResult {
    check_eq!(calls, calls_at_stop);
    Ok(())
}

/// After a one-shot callback finishes, scheduling the same handle again must run it again.
struct Reschedule {
    counting: Counting,
    rescheduled: bool,
}

fn deactivated_flight_loop_can_be_rescheduled() -> Result<Box<dyn AsyncTest>, String> {
    let counting = counting_loop(FlightLoopPhase::AfterFlightModel)?;
    counting.flight_loop.schedule_every_frame();
    Ok(Box::new(Reschedule {
        counting,
        rescheduled: false,
    }))
}

impl AsyncTest for Reschedule {
    fn poll(&mut self) -> Poll<TestResult> {
        let calls = self.counting.calls.get();
        if !self.rescheduled {
            if calls == 1 {
                self.counting.flight_loop.schedule_every_frame();
                self.rescheduled = true;
            }
            return Poll::Pending;
        }
        if calls >= 2 {
            Poll::Ready(Ok(()))
        } else {
            Poll::Pending
        }
    }

    fn progress(&self) -> Option<String> {
        Some(format!(
            "the flight loop ran {} times",
            self.counting.calls.get()
        ))
    }
}

/// A flight loop whose callback drops its own handle, then keeps using its captured values.
///
/// Freeing the closure while it runs would be a use-after-free: the library leaks its state
/// instead (one "`FlightLoop` dropped inside its own callback" line in `Log.txt` is expected), and
/// X-Plane doesn't call the destroyed loop again.
struct DropsItself {
    /// Holds the handle until the callback takes it out and drops it.
    slot: Rc<RefCell<Option<FlightLoop>>>,
    calls: Rc<Cell<u32>>,
    first_call: Option<Instant>,
}

fn flight_loop_dropped_in_its_own_callback_stops() -> Result<Box<dyn AsyncTest>, String> {
    let slot: Rc<RefCell<Option<FlightLoop>>> = Rc::new(RefCell::new(None));
    let calls = Rc::new(Cell::new(0_u32));
    let callback_slot = Rc::clone(&slot);
    let callback_calls = Rc::clone(&calls);
    let flight_loop = check_ok!(FlightLoop::create(
        FlightLoopPhase::AfterFlightModel,
        move |_, _, _| {
            let own_handle = callback_slot.borrow_mut().take();
            drop(own_handle);
            // Uses the closure's captures after the drop: freed memory, before the fix.
            callback_calls.set(callback_calls.get().saturating_add(1));
            -1.0 // Next frame, if the loop still existed.
        }
    ));
    flight_loop.schedule_every_frame();
    *slot.borrow_mut() = Some(flight_loop);
    Ok(Box::new(DropsItself {
        slot,
        calls,
        first_call: None,
    }))
}

impl AsyncTest for DropsItself {
    fn poll(&mut self) -> Poll<TestResult> {
        if self.calls.get() == 0 {
            return Poll::Pending;
        }
        // Give the destroyed loop a few frames to prove it isn't called again.
        let first_call = *self.first_call.get_or_insert_with(Instant::now);
        if first_call.elapsed() < Duration::from_millis(200) {
            return Poll::Pending;
        }
        Poll::Ready(check_dropped_itself(
            self.calls.get(),
            self.slot.borrow().is_none(),
        ))
    }

    fn progress(&self) -> Option<String> {
        Some(format!("the flight loop ran {} times", self.calls.get()))
    }
}

fn check_dropped_itself(calls: u32, handle_dropped: bool) -> TestResult {
    check!(handle_dropped, "the callback didn't drop its handle");
    check_eq!(calls, 1);
    Ok(())
}
