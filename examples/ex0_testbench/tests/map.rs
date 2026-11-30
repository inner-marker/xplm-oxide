//! Tests for `xplmwrap_map`.
//!
//! `layer_draws_when_the_map_opens` needs the map window showing for the layer to draw. If nothing
//! draws within a second, the window must be closed, so the test opens it (`sim/map/show_current`;
//! it **flashes up for a moment**) and closes it again at the end. (It can't ask: X-Plane's map
//! window map exists, for `map_exists`, while the window is closed.) Two lines in `Log.txt` are
//! expected from it: one `panic in map icon callback`, and one `MapLayer deleted inside its own
//! callback`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::Poll;
use std::time::{Duration, Instant};

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("map":
        layer_in_closed_map_is_refused,
        layer_draws_when_the_map_opens async(10),
    )
}

/// The instructor station is normally closed, so it's the map this test can count on.
fn layer_in_closed_map_is_refused() -> TestResult {
    if map_exists(MapId::Ios) {
        return Err("the IOS is open; close it and run again".to_owned());
    }
    let spec = MapLayerSpec::new(MapId::Ios, MapLayerType::Markings, "test bench");
    check_eq!(
        MapLayer::create(spec).err(),
        Some(MapError::MapNotCreated(MapId::Ios))
    );
    Ok(())
}

// ----------------------------------------------------------------------------
// Drawing, in the map window

/// The command that opens and closes the map window.
const TOGGLE_MAP: &str = "sim/map/show_current";

/// What the kept layer's closures saw.
#[derive(Default)]
struct Seen {
    icon_calls: u32,
    label_calls: u32,
    /// The aircraft's position, projected and back again, by the icon closure.
    round_trip: Option<((f64, f64), (f64, f64))>,
}

/// How long to wait for drawing before deciding the window is closed and opening it.
const OPEN_AFTER: Duration = Duration::from_secs(1);
/// How long to watch, after dropping the kept layer, for its closures to be called again.
const SETTLE: Duration = Duration::from_millis(300);

/// Where the test is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Waiting for the kept layer's closures to run (opening the window if they don't start).
    Drawing,
    /// A second layer is waiting to drop itself from its own label closure.
    SelfDrop,
    /// The kept layer has been dropped at this many icon calls; checking no more come.
    Dropped(u32),
}

struct MapDraws {
    toggle: Command,
    kept: Option<KeptMapLayer>,
    seen: Rc<RefCell<Seen>>,
    /// The layer that drops itself; `None` once it has.
    self_dropping: Rc<RefCell<Option<MapLayer>>>,
    stage: Stage,
    /// When the current stage started.
    since: Instant,
    /// Whether this test opened the map window (and so must close it).
    opened_window: bool,
}

fn layer_draws_when_the_map_opens() -> Result<Box<dyn AsyncTest>, String> {
    let toggle = Command::find(TOGGLE_MAP).map_err(|err| format!("{TOGGLE_MAP}: {err}"))?;
    let here = aircraft_position()?;
    let seen = Rc::new(RefCell::new(Seen::default()));
    // The map window's map usually exists (even with the window closed), so the layer is created
    // at once; if it doesn't yet, `keep_in` creates it when X-Plane creates the map.
    let kept = kept_layer(&seen, here);
    Ok(Box::new(MapDraws {
        toggle,
        kept: Some(kept),
        seen,
        self_dropping: Rc::new(RefCell::new(None)),
        stage: Stage::Drawing,
        since: Instant::now(),
        opened_window: false,
    }))
}

/// The aircraft's latitude and longitude.
fn aircraft_position() -> Result<(f64, f64), String> {
    let read = |name: &str| {
        DataRefDouble::find(name)
            .map(|dataref| dataref.get())
            .map_err(|err| format!("{name}: {err}"))
    };
    Ok((
        read("sim/flightmodel/position/latitude")?,
        read("sim/flightmodel/position/longitude")?,
    ))
}

/// A layer kept in the map window. Its icon closure panics on its first call (it must be caught,
/// and the layer keep working), then records a projection round trip of `here`; its label closure
/// counts its calls. Neither draws anything.
#[expect(
    clippy::panic,
    reason = "the test checks a panicking map closure is caught"
)]
fn kept_layer(seen: &Rc<RefCell<Seen>>, here: (f64, f64)) -> KeptMapLayer {
    let icons = Rc::clone(seen);
    let labels = Rc::clone(seen);
    MapLayerSpec::new(
        MapId::UserInterface,
        MapLayerType::Markings,
        "xplm-oxide test bench",
    )
    .on_icons(move |map| {
        let mut seen = icons.borrow_mut();
        seen.icon_calls = seen.icon_calls.saturating_add(1);
        if seen.icon_calls == 1 {
            drop(seen); // not borrowed while unwinding
            panic!("expected panic from a map icon closure");
        }
        let (x, y) = map.view.projection.project(here.0, here.1);
        seen.round_trip = Some((here, map.view.projection.unproject(x, y)));
    })
    .on_labels(move |_| {
        let mut seen = labels.borrow_mut();
        seen.label_calls = seen.label_calls.saturating_add(1);
    })
    .keep_in()
}

impl AsyncTest for MapDraws {
    fn poll(&mut self) -> Poll<TestResult> {
        match self.stage {
            Stage::Drawing => self.poll_drawing(),
            Stage::SelfDrop => self.poll_self_drop(),
            Stage::Dropped(calls) => self.poll_dropped(calls),
        }
    }

    fn progress(&self) -> Option<String> {
        let seen = self.seen.borrow();
        Some(format!(
            "at {:?}: icon closure ran {} times, label closure {}, layer shown {}, window opened by the test {}",
            self.stage,
            seen.icon_calls,
            seen.label_calls,
            self.kept.as_ref().is_some_and(KeptMapLayer::is_shown),
            self.opened_window
        ))
    }
}

impl MapDraws {
    /// Wait for both closures to have run (the icon one twice: once panicking, once not), then
    /// check the round trip and add the self-dropping layer.
    fn poll_drawing(&mut self) -> Poll<TestResult> {
        let (ready, drawing) = {
            let seen = self.seen.borrow();
            (
                seen.icon_calls >= 2 && seen.label_calls >= 1 && seen.round_trip.is_some(),
                seen.icon_calls > 0,
            )
        };
        if !ready {
            // Nothing drawn yet: the window must be closed. Open it, once.
            if !drawing && !self.opened_window && self.since.elapsed() >= OPEN_AFTER {
                self.toggle.once();
                self.opened_window = true;
            }
            return Poll::Pending;
        }
        if let Err(err) = self.check_drawing() {
            return Poll::Ready(Err(err));
        }
        match self_dropping_layer(&self.self_dropping) {
            Ok(layer) => *self.self_dropping.borrow_mut() = Some(layer),
            Err(err) => return Poll::Ready(Err(format!("could not create a second layer: {err}"))),
        }
        self.stage = Stage::SelfDrop;
        Poll::Pending
    }

    fn check_drawing(&self) -> TestResult {
        check!(
            self.kept.as_ref().is_some_and(KeptMapLayer::is_shown),
            "the kept layer isn't shown while the map is open"
        );
        let Some((there, back)) = self.seen.borrow().round_trip else {
            return Err("no projection round trip".to_owned());
        };
        // Map units are `f32`, so the round trip loses a little; 1e-4 degrees is about 10 m.
        check!(
            (there.0 - back.0).abs() < 1e-4 && (there.1 - back.1).abs() < 1e-4,
            "project then unproject: {there:?} came back as {back:?}"
        );
        Ok(())
    }

    /// Wait for the second layer to drop itself, then drop the kept layer: that destroys it.
    fn poll_self_drop(&mut self) -> Poll<TestResult> {
        if self.self_dropping.borrow().is_some() {
            return Poll::Pending;
        }
        self.kept = None;
        self.stage = Stage::Dropped(self.seen.borrow().icon_calls);
        self.since = Instant::now();
        Poll::Pending
    }

    /// The dropped layer was deleted: its closures aren't called any more, though the map is
    /// still drawing.
    fn poll_dropped(&mut self, calls_at_drop: u32) -> Poll<TestResult> {
        if self.since.elapsed() < SETTLE {
            return Poll::Pending;
        }
        let calls_now = self.seen.borrow().icon_calls;
        Poll::Ready(if calls_now == calls_at_drop {
            Ok(())
        } else {
            Err(format!(
                "the icon closure ran {} more times after the layer was dropped",
                calls_now.saturating_sub(calls_at_drop)
            ))
        })
    }
}

/// A plain layer whose label closure takes the layer out of `slot` and drops it: a layer
/// destroyed from inside its own callback. Its state is leaked, with a log line, not freed from
/// under the running closure.
fn self_dropping_layer(slot: &Rc<RefCell<Option<MapLayer>>>) -> Result<MapLayer, MapError> {
    let slot = Rc::clone(slot);
    let done = Rc::new(Cell::new(false));
    MapLayer::create(
        MapLayerSpec::new(
            MapId::UserInterface,
            MapLayerType::Fill,
            "xplm-oxide self-drop",
        )
        .on_labels(move |_| {
            if done.replace(true) {
                return;
            }
            let layer = slot.borrow_mut().take();
            drop(layer);
        }),
    )
}

impl Drop for MapDraws {
    /// Close the map window if this test opened it, however the test ended.
    fn drop(&mut self) {
        if self.opened_window {
            self.toggle.once();
        }
    }
}
