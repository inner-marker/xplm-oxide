//! Tests for `xplmwrap_camera`.
//!
//! The camera tests take the camera for a few frames. Their callbacks hold it where it was when
//! the test started, so the view doesn't jump. Each needs the camera free at the start (no other
//! plugin controlling it), and gives it back however it ends: the handle is dropped with the test.

use std::cell::Cell;
use std::rc::Rc;
use std::task::Poll;
use std::time::{Duration, Instant};

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("camera":
        camera_is_not_controlled_at_rest,
        control_runs_callback_and_drop_releases async(3),
        second_handle_replaces_first async(3),
        panicking_camera_callback_is_caught async(3),
    )
}

/// How many frames' callbacks to wait for before checking a handle is in control.
const FRAMES_IN_CONTROL: u32 = 3;
/// How long to wait after a release, to show the callback isn't called again.
const SETTLE: Duration = Duration::from_millis(200);

fn camera_is_not_controlled_at_rest() -> TestResult {
    check!(
        is_camera_being_controlled().is_none(),
        "camera is being controlled by a plugin"
    );
    Ok(())
}

/// Fail straight away if another plugin has the camera: the tests would fight it.
fn require_free_camera() -> Result<(), String> {
    match is_camera_being_controlled() {
        None => Ok(()),
        Some(duration) => Err(format!(
            "another plugin controls the camera ({duration:?}); free it and run again"
        )),
    }
}

/// Take the camera `Forever` with a callback that counts its calls in `calls` and holds the
/// camera where it is now.
fn hold_camera(calls: &Rc<Cell<u32>>) -> CameraControlHandle {
    let here = read_camera_position();
    let counter = Rc::clone(calls);
    CameraControlHandle::create(CameraControlDuration::Forever, move |position, losing| {
        counter.set(counter.get().saturating_add(1));
        *position = here;
        !losing
    })
}

/// Check this handle has the camera, as X-Plane and the handle both see it.
fn check_in_control(handle: &CameraControlHandle) -> TestResult {
    check_eq!(
        is_camera_being_controlled(),
        Some(CameraControlDuration::Forever)
    );
    check!(handle.is_in_control(), "the handle doesn't report control");
    Ok(())
}

// ----------------------------------------------------------------------------
// Taking the camera, then dropping the handle

/// Waits for the callback to run, drops the handle, then checks the camera is free and the
/// callback stopped.
struct ControlThenRelease {
    handle: Option<CameraControlHandle>,
    calls: Rc<Cell<u32>>,
    /// When the handle was dropped, and the call count then.
    released: Option<(Instant, u32)>,
}

fn control_runs_callback_and_drop_releases() -> Result<Box<dyn AsyncTest>, String> {
    require_free_camera()?;
    let calls = Rc::new(Cell::new(0));
    let handle = hold_camera(&calls);
    Ok(Box::new(ControlThenRelease {
        handle: Some(handle),
        calls,
        released: None,
    }))
}

impl AsyncTest for ControlThenRelease {
    fn poll(&mut self) -> Poll<TestResult> {
        if let Some((at, calls_then)) = self.released {
            if at.elapsed() < SETTLE {
                return Poll::Pending;
            }
            return Poll::Ready(check_released(self.calls.get(), calls_then));
        }
        if self.calls.get() < FRAMES_IN_CONTROL {
            return Poll::Pending;
        }
        if let Some(handle) = &self.handle
            && let Err(err) = check_in_control(handle)
        {
            return Poll::Ready(Err(err));
        }
        self.handle = None; // drop: gives the camera back
        self.released = Some((Instant::now(), self.calls.get()));
        Poll::Pending
    }

    fn progress(&self) -> Option<String> {
        Some(format!(
            "the camera callback ran {} times",
            self.calls.get()
        ))
    }
}

/// After a release: the camera is free, and the callback wasn't called again.
fn check_released(calls_now: u32, calls_at_release: u32) -> TestResult {
    check!(
        is_camera_being_controlled().is_none(),
        "the camera is still controlled after the handle was dropped"
    );
    check_eq!(calls_now, calls_at_release);
    Ok(())
}

// ----------------------------------------------------------------------------
// A second handle replaces the first

/// Takes the camera twice. Dropping the first (replaced) handle must leave the second in control;
/// dropping the second releases the camera.
struct Replaced {
    first: Option<CameraControlHandle>,
    second: Option<CameraControlHandle>,
    first_calls: Rc<Cell<u32>>,
    second_calls: Rc<Cell<u32>>,
    /// When the second handle was dropped, and its call count then.
    released: Option<(Instant, u32)>,
}

fn second_handle_replaces_first() -> Result<Box<dyn AsyncTest>, String> {
    require_free_camera()?;
    let first_calls = Rc::new(Cell::new(0));
    let second_calls = Rc::new(Cell::new(0));
    let first = hold_camera(&first_calls);
    let second = hold_camera(&second_calls);
    Ok(Box::new(Replaced {
        first: Some(first),
        second: Some(second),
        first_calls,
        second_calls,
        released: None,
    }))
}

impl AsyncTest for Replaced {
    fn poll(&mut self) -> Poll<TestResult> {
        if let Some((at, calls_then)) = self.released {
            if at.elapsed() < SETTLE {
                return Poll::Pending;
            }
            return Poll::Ready(check_released(self.second_calls.get(), calls_then));
        }
        if self.second_calls.get() < FRAMES_IN_CONTROL {
            return Poll::Pending;
        }
        if let Err(err) = self.check_replaced() {
            return Poll::Ready(Err(err));
        }
        self.second = None; // now drop the one in control: gives the camera back
        self.released = Some((Instant::now(), self.second_calls.get()));
        Poll::Pending
    }

    fn progress(&self) -> Option<String> {
        Some(format!(
            "callbacks ran: first {}, second {}",
            self.first_calls.get(),
            self.second_calls.get()
        ))
    }
}

impl Replaced {
    /// The second handle runs, not the first; dropping the first leaves the second in control.
    fn check_replaced(&mut self) -> TestResult {
        check_eq!(self.first_calls.get(), 0);
        if let Some(first) = &self.first {
            check!(
                !first.is_in_control(),
                "the replaced handle reports control"
            );
        }
        self.first = None;
        let Some(second) = &self.second else {
            return Err("the second handle is gone".to_owned());
        };
        check_in_control(second)
    }
}

// ----------------------------------------------------------------------------
// A panicking callback

/// A camera callback that panics on its first call.
struct PanickingCamera {
    handle: CameraControlHandle,
    calls: Rc<Cell<u32>>,
    first_call: Option<Instant>,
}

// The point of this test is to panic inside a camera callback.
#[expect(
    clippy::panic,
    clippy::panic_in_result_fn,
    reason = "the test checks that a panicking camera callback is caught"
)]
fn panicking_camera_callback_is_caught() -> Result<Box<dyn AsyncTest>, String> {
    require_free_camera()?;
    // One "panic in camera control callback" line in Log.txt is expected.
    let calls = Rc::new(Cell::new(0_u32));
    let counter = Rc::clone(&calls);
    let handle = CameraControlHandle::create(CameraControlDuration::Forever, move |_, _| {
        counter.set(counter.get().saturating_add(1));
        panic!("expected panic from a camera callback");
    });
    Ok(Box::new(PanickingCamera {
        handle,
        calls,
        first_call: None,
    }))
}

impl AsyncTest for PanickingCamera {
    fn poll(&mut self) -> Poll<TestResult> {
        if self.calls.get() == 0 {
            return Poll::Pending;
        }
        // Give X-Plane a few frames to prove it isn't called again: the panic gave the camera up.
        let first_call = *self.first_call.get_or_insert_with(Instant::now);
        if first_call.elapsed() < SETTLE {
            return Poll::Pending;
        }
        Poll::Ready(check_gave_up(self.calls.get(), &self.handle))
    }

    fn progress(&self) -> Option<String> {
        Some(format!(
            "the camera callback ran {} times",
            self.calls.get()
        ))
    }
}

fn check_gave_up(calls: u32, handle: &CameraControlHandle) -> TestResult {
    check_eq!(calls, 1);
    check!(!handle.is_in_control(), "the handle still reports control");
    check!(
        is_camera_being_controlled().is_none(),
        "the camera is still controlled after the callback panicked"
    );
    Ok(())
}
