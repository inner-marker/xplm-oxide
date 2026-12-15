//! Runtime tests, one module per wrapper area.

mod avionics;
mod camera;
mod data_access;
mod display;
mod imgui;
mod instance;
mod map;
mod menus;
mod navigation;
mod panel_graphics;
mod planes;
mod plugin;
mod processing;
mod published_datarefs;
mod scenery;
mod sound;
mod utilities;
mod weather;
mod widgets;

use crate::harness::TestCase;

/// Shorthand for building a `TestCase` list in each module's `cases()`.
///
/// A plain name is a sync test (`fn() -> TestResult`). `name async(secs)` is an async test: `name`
/// is its `AsyncStart` function, and it fails if it hasn't finished after `secs` seconds.
macro_rules! cases {
    (@kind $test:ident) => {
        crate::harness::TestKind::Sync($test)
    };
    (@kind $test:ident $secs:literal) => {
        crate::harness::TestKind::Async { start: $test, timeout: std::time::Duration::from_secs($secs) }
    };
    ($group:literal: $($test:ident $(async($secs:literal))?),+ $(,)?) => {
        vec![$(crate::harness::TestCase {
            group: $group,
            name: stringify!($test),
            kind: cases!(@kind $test $($secs)?),
        }),+]
    };
}
pub(crate) use cases;

/// Every registered test, in run order.
pub fn registry() -> Vec<TestCase> {
    [
        plugin::cases(),
        utilities::cases(),
        data_access::cases(),
        published_datarefs::cases(),
        navigation::cases(),
        scenery::cases(),
        planes::cases(),
        weather::cases(),
        sound::cases(),
        map::cases(),
        instance::cases(),
        camera::cases(),
        display::cases(),
        avionics::cases(),
        panel_graphics::cases(),
        imgui::cases(),
        menus::cases(),
        widgets::cases(),
        processing::cases(),
    ]
    .into_iter()
    .flatten()
    .collect()
}
