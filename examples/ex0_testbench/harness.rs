//! Test runner for the in-sim test bench.
//!
//! The runner and its results live in a `thread_local`, **not** in the plugin struct. Tests often
//! trigger X-Plane callbacks synchronously (e.g. `Command::once` calls the command handler right
//! away). If the runner were reached through `TestBench::with_state`, the plugin would already be
//! borrowed while a test runs, and a callback that also needs plugin state would get
//! `StateError::Busy`. X-Plane calls plugins on the main thread only, so a `thread_local` is all
//! the synchronisation needed.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::panic::{self, AssertUnwindSafe};
use std::task::Poll;
use std::time::{Duration, Instant, SystemTime};

use xplm_oxide::log;

/// The result of one test: `Ok(())` to pass, `Err(message)` to fail.
pub type TestResult = Result<(), String>;

/// Fail the test with `msg` (and the source location) unless `cond` is true.
macro_rules! check {
    ($cond:expr, $($msg:tt)+) => {
        let passed: bool = $cond;
        if !passed {
            return Err(format!("{}:{}: {}", file!(), line!(), format!($($msg)+)));
        }
    };
}

/// Fail the test unless `left == right`, showing both values.
macro_rules! check_eq {
    ($left:expr, $right:expr) => {{
        let (left, right) = (&$left, &$right);
        // Exact float equality is intended: tests compare values that round-trip unchanged.
        #[allow(clippy::float_cmp)]
        let equal = left == right;
        if !equal {
            return Err(format!(
                "{}:{}: `{}` != `{}`: {:?} != {:?}",
                file!(),
                line!(),
                stringify!($left),
                stringify!($right),
                left,
                right
            ));
        }
    }};
}

/// Unwrap an `Ok` value, or fail the test with the `Err` value.
macro_rules! check_ok {
    ($expr:expr) => {
        match $expr {
            Ok(value) => value,
            Err(err) => {
                return Err(format!(
                    "{}:{}: `{}` failed: {:?}",
                    file!(),
                    line!(),
                    stringify!($expr),
                    err
                ));
            }
        }
    };
}

/// A test that spans several frames.
///
/// `start` (see [`TestKind::Async`]) sets the test up and returns its state. The runner then calls
/// [`poll`](AsyncTest::poll) once per flight-loop tick until it returns `Ready`, or fails the test
/// at the timeout. Put any cleanup (restoring sim state, destroying handles) in `Drop`: it runs
/// however the test ends, including on timeout or panic.
pub trait AsyncTest {
    /// Check whether the test has finished. Called once per tick.
    fn poll(&mut self) -> Poll<TestResult>;

    /// What the test is still waiting for, added to the failure message if it times out.
    fn progress(&self) -> Option<String> {
        None
    }
}

/// Runs a closure once, in a before-flight-model flight loop on the next frame, and keeps its
/// result for an async test to poll.
///
/// Some SDK calls (starting a flight, reading or setting the weather) are only allowed there. The
/// runner's own flight loop is before the flight model too, but these tests keep their own loop
/// so they don't depend on the runner's phase.
pub struct OnceBeforeFlightModel<T> {
    _flight_loop: xplm_oxide::prelude::FlightLoop,
    result: std::rc::Rc<RefCell<Option<T>>>,
}

impl<T: 'static> OnceBeforeFlightModel<T> {
    /// Schedule `run` for the next frame.
    pub fn start(run: impl FnOnce() -> T + 'static) -> Result<Self, String> {
        use xplm_oxide::prelude::{FlightLoop, FlightLoopPhase};
        let result = std::rc::Rc::new(RefCell::new(None));
        let slot = std::rc::Rc::clone(&result);
        let mut run = Some(run);
        let flight_loop = FlightLoop::create(FlightLoopPhase::BeforeFlightModel, move |_, _, _| {
            if let Some(run) = run.take() {
                *slot.borrow_mut() = Some(run());
            }
            0.0 // once
        })
        .map_err(|err| format!("could not create the flight loop: {err}"))?;
        flight_loop.schedule_loops(1, true);
        Ok(Self {
            _flight_loop: flight_loop,
            result,
        })
    }

    /// The result, once the flight loop has run (taken: later calls get `None`).
    pub fn take(&self) -> Option<T> {
        self.result.borrow_mut().take()
    }
}

/// Sets up an async test: returns its state, or `Err(message)` to fail straight away.
pub type AsyncStart = fn() -> Result<Box<dyn AsyncTest>, String>;

/// How a test runs.
#[derive(Clone, Copy)]
pub enum TestKind {
    /// Runs to completion in a single call.
    Sync(fn() -> TestResult),
    /// Runs over several frames; fails if it hasn't finished after `timeout`.
    Async {
        start: AsyncStart,
        timeout: Duration,
    },
}

/// A single test.
#[derive(Clone, Copy)]
pub struct TestCase {
    /// Group, usually the wrapper module under test (e.g. "navigation").
    pub group: &'static str,
    /// Test name, unique within its group.
    pub name: &'static str,
    /// The test body.
    pub kind: TestKind,
}

/// How a test finished.
pub enum Status {
    Pass,
    Fail(String),
    Panic(String),
}

/// The outcome of one test run.
pub struct Outcome {
    pub case: TestCase,
    pub status: Status,
    pub duration: Duration,
    /// When the test finished, for the results window's "last run" column.
    pub finished: SystemTime,
}

/// The async test in progress.
struct Running {
    case: TestCase,
    test: Box<dyn AsyncTest>,
    timeout: Duration,
    started: Instant,
}

/// When the run in progress started.
#[derive(Clone, Copy)]
struct RunStart {
    /// For the run's duration.
    instant: Instant,
    /// Wall-clock time, for the result files.
    time: SystemTime,
}

#[derive(Default)]
struct Runner {
    queue: VecDeque<TestCase>,
    current: Option<Running>,
    outcomes: Vec<Outcome>,
    started: Option<RunStart>,
}

/// How many `[testbench]` log lines the results window's log tail keeps.
const LOG_TAIL_LINES: usize = 200;

thread_local! {
    static RUNNER: RefCell<Runner> = RefCell::new(Runner::default());
    /// The latest `[testbench]` log lines, for the results window. Separate from `RUNNER`, because
    /// lines are logged while `RUNNER` is borrowed (e.g. by the result files).
    static LOG_TAIL: RefCell<VecDeque<String>> = const { RefCell::new(VecDeque::new()) };
    /// Message captured by the panic hook while a test is running.
    static LAST_PANIC: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// A read-only view of the current or last run, for the results window.
pub struct ResultsView<'a> {
    /// Finished tests, in run order.
    pub outcomes: &'a [Outcome],
    /// The async test in progress, if any. (A sync test starts and finishes within one tick, so it
    /// is never seen running.)
    pub running: Option<TestCase>,
    /// Tests still waiting to run.
    pub queued: usize,
    /// Whether a run is in progress (tests queued or running, summary not yet logged).
    pub in_progress: bool,
}

/// Call `read` with a view of the results. Returns `None` instead of panicking if the runner is
/// busy (borrowed), which can't happen from a draw callback but costs nothing to handle.
pub fn with_results<R>(read: impl FnOnce(&ResultsView<'_>) -> R) -> Option<R> {
    RUNNER.with(|runner| {
        let runner = runner.try_borrow().ok()?;
        let view = ResultsView {
            outcomes: &runner.outcomes,
            running: runner.current.as_ref().map(|running| running.case),
            queued: runner.queue.len(),
            in_progress: runner.started.is_some(),
        };
        Some(read(&view))
    })
}

/// Write `line` to the log, and keep it for the results window's log tail.
pub fn log_line(line: &str) {
    log!("{line}");
    let _ = LOG_TAIL.try_with(|tail| {
        if let Ok(mut tail) = tail.try_borrow_mut() {
            if tail.len() >= LOG_TAIL_LINES {
                let _ = tail.pop_front();
            }
            tail.push_back(line.trim_end().to_owned());
        }
    });
}

/// Call `read` with the log tail (oldest line first). `None` if it's busy.
pub fn with_log_tail<R>(read: impl FnOnce(&VecDeque<String>) -> R) -> Option<R> {
    LOG_TAIL.with(|tail| tail.try_borrow().ok().map(|tail| read(&tail)))
}

/// Queue every registered test. Ignored if a run is already in progress.
pub fn queue_all() {
    queue(crate::tests::registry());
}

/// Queue `cases` as a new run (e.g. only the failed or the selected tests). Ignored if a run is
/// already in progress, or if `cases` is empty.
pub fn queue(cases: Vec<TestCase>) {
    if cases.is_empty() {
        log_line("[testbench] nothing to run\n");
        return;
    }
    let started = RUNNER.with_borrow_mut(|runner| {
        if runner.started.is_some() {
            return false;
        }
        runner.queue = cases.into_iter().collect();
        runner.outcomes.clear();
        runner.started = Some(RunStart {
            instant: Instant::now(),
            time: SystemTime::now(),
        });
        true
    });

    if started {
        log_line(&format!(
            "[testbench] starting run of {} tests\n",
            RUNNER.with_borrow(|runner| runner.queue.len())
        ));
    } else {
        log_line("[testbench] a run is already in progress; ignoring request\n");
    }
}

/// Advance the run by one step: poll the async test in progress, or start the next queued test.
/// Called from the flight loop.
///
/// Returns the flight loop interval: every frame while a run is in progress, otherwise twice a second.
pub fn tick() -> f32 {
    // Take the async test out of the runner, so no borrow is held while it is polled.
    let running = RUNNER.with_borrow_mut(|runner| runner.current.take());
    if let Some(running) = running {
        if let Some(pending) = poll_running(running) {
            RUNNER.with_borrow_mut(|runner| runner.current = Some(pending));
        }
        return -1.0;
    }

    let next = RUNNER.with_borrow_mut(|runner| runner.queue.pop_front());
    if let Some(case) = next {
        start_case(case);
        return -1.0;
    }

    let finished = RUNNER.with_borrow_mut(|runner| runner.started.take());
    if let Some(started) = finished {
        let elapsed = started.instant.elapsed();
        log_summary(elapsed);
        RUNNER.with_borrow(|runner| crate::report::write(started.time, elapsed, &runner.outcomes));
    }
    0.5
}

/// Run a sync test, or start an async one (which is then polled on the following ticks).
fn start_case(case: TestCase) {
    let started = Instant::now();
    match case.kind {
        TestKind::Sync(run) => {
            let status = status_of(catch(run));
            finish(case, status, started.elapsed());
        }
        TestKind::Async { start, timeout } => match catch(start) {
            Ok(Ok(test)) => {
                let running = Running {
                    case,
                    test,
                    timeout,
                    started,
                };
                RUNNER.with_borrow_mut(|runner| runner.current = Some(running));
            }
            Ok(Err(message)) => finish(case, Status::Fail(message), started.elapsed()),
            Err(message) => finish(case, Status::Panic(message), started.elapsed()),
        },
    }
}

/// Poll an async test once. Returns it again if it is still pending; otherwise records the outcome.
fn poll_running(mut running: Running) -> Option<Running> {
    let mut status = match catch(|| running.test.poll()) {
        Ok(Poll::Pending) if running.started.elapsed() < running.timeout => return Some(running),
        Ok(Poll::Pending) => {
            let seconds = running.timeout.as_secs_f64();
            Status::Fail(match running.test.progress() {
                Some(progress) => format!("timed out after {seconds:.1} s: {progress}"),
                None => format!("timed out after {seconds:.1} s"),
            })
        }
        Ok(Poll::Ready(result)) => status_of(Ok(result)),
        Err(message) => Status::Panic(message),
    };
    let duration = running.started.elapsed();

    // Dropping the test runs its cleanup, which could panic too.
    let Running { case, test, .. } = running;
    if let Err(message) = catch(move || drop(test)) {
        if matches!(status, Status::Pass) {
            status = Status::Panic(format!("in cleanup: {message}"));
        } else {
            log_line(&format!(
                "[testbench] cleanup of {}::{} panicked: {message}\n",
                case.group, case.name
            ));
        }
    }

    finish(case, status, duration);
    None
}

/// Run `f`, converting a panic into `Err(message)` so it can never unwind into X-Plane.
fn catch<R>(f: impl FnOnce() -> R) -> Result<R, String> {
    let previous_hook = panic::take_hook();
    panic::set_hook(Box::new(|info| {
        LAST_PANIC.set(Some(info.to_string()));
    }));

    let result = panic::catch_unwind(AssertUnwindSafe(f));

    panic::set_hook(previous_hook);

    result.map_err(|_| LAST_PANIC.take().unwrap_or_else(|| "panicked".to_owned()))
}

/// Convert a caught test result into a `Status`.
fn status_of(result: Result<TestResult, String>) -> Status {
    match result {
        Ok(Ok(())) => Status::Pass,
        Ok(Err(message)) => Status::Fail(message),
        Err(message) => Status::Panic(message),
    }
}

/// Log and record a finished test.
fn finish(case: TestCase, status: Status, duration: Duration) {
    let outcome = Outcome {
        case,
        status,
        duration,
        finished: SystemTime::now(),
    };
    log_outcome(&outcome);
    RUNNER.with_borrow_mut(|runner| runner.outcomes.push(outcome));
}

fn log_outcome(outcome: &Outcome) {
    let ms = outcome.duration.as_secs_f64() * 1000.0;
    let TestCase { group, name, .. } = outcome.case;
    match &outcome.status {
        Status::Pass => log_line(&format!("[testbench] PASS  {group}::{name} ({ms:.2} ms)\n")),
        Status::Fail(message) => log_line(&format!(
            "[testbench] FAIL  {group}::{name} ({ms:.2} ms): {message}\n"
        )),
        Status::Panic(message) => log_line(&format!(
            "[testbench] PANIC {group}::{name} ({ms:.2} ms): {message}\n"
        )),
    }
}

fn log_summary(elapsed: Duration) {
    let (passed, failed) = RUNNER.with_borrow(|runner| {
        let passed = runner
            .outcomes
            .iter()
            .filter(|o| matches!(o.status, Status::Pass))
            .count();
        (passed, runner.outcomes.len().saturating_sub(passed))
    });
    let verdict = if failed == 0 { "OK" } else { "FAILED" };
    log_line(&format!(
        "[testbench] {verdict}: {passed} passed, {failed} failed ({:.2} s)\n",
        elapsed.as_secs_f64()
    ));
}
