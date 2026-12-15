//! Tests for the avionics part of `xplmwrap_display`.
//!
//! None of them needs a particular aircraft: tests that need a device the aircraft uses (or
//! doesn't use) look for one, and pass with a log line if there's none.

use std::cell::Cell;
use std::rc::Rc;
use std::task::Poll;

use xplm_oxide::prelude::*;

use super::cases;
use super::scenery::STOCK_OBJECT;
use crate::harness::{AsyncTest, TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("avionics":
        built_in_handles_are_available,
        built_in_device_callbacks_register_and_unregister,
        customized_built_in_device_draws async(3),
        bus_volts_follow_is_bound,
        brightness_rheo_round_trips,
        invalid_brightness_is_refused,
        geometry_os_is_none_unless_popped_out,
        device_is_created_and_destroyed,
        duplicate_device_id_is_refused,
        new_device_is_not_bound_shown_or_in_vr,
        device_popup_shows_moves_and_hides async(5),
        on_demand_device_draws_after_needs_drawing async(5),
        object_without_the_device_screen_is_refused,
        device_binds_to_its_screen_and_unbinds,
    )
}

/// The first built-in device the current aircraft uses (`bound`) or doesn't use (`!bound`).
fn first_device(bound: bool) -> Option<(DeviceId, AvionicsRef)> {
    DeviceId::ALL.iter().find_map(|&device| {
        AvionicsRef::built_in(device)
            .filter(|handle| handle.is_bound() == bound)
            .map(|handle| (device, handle))
    })
}

fn built_in_handles_are_available() -> TestResult {
    for &device in DeviceId::ALL {
        let Some(handle) = AvionicsRef::built_in(device) else {
            return Err(format!("no handle for {device:?}"));
        };
        // SDK 4.4.0-r2: each plugin gets one handle per device, the same every time.
        check_eq!(AvionicsRef::built_in(device), Some(handle));
    }
    Ok(())
}

fn built_in_device_callbacks_register_and_unregister() -> TestResult {
    let callbacks = || {
        BuiltInCallbacks::new()
            .draw_before(|_| BuiltInDrawing::Draw)
            .draw_after(|_| {})
            .on_screen_click(|_, _, _, _| false)
            .on_bezel_click(|_, _, _, _| false)
            .on_screen_wheel(|_, _| false)
            .on_screen_cursor(|_, _, _| CursorStatus::Default)
            .on_key(|_, _| false)
            .on_touch(|_, _| {})
    };
    let first = check_ok!(CustomizedAvionics::register(
        DeviceId::Gns430Pilot,
        callbacks()
    ));

    // SDK 4.4.0-r2: one plugin can customize a device only once at a time. The handle is the
    // plugin's own handle for the device, the same one `built_in` gives.
    check!(
        matches!(
            CustomizedAvionics::register(DeviceId::Gns430Pilot, callbacks()),
            Err(AvionicsError::RegisterFailed)
        ),
        "the GNS430 was customized twice by one plugin"
    );
    check_eq!(AvionicsRef::built_in(DeviceId::Gns430Pilot), Some(*first));
    drop(first);

    // Once unregistered, the device can be customized again.
    let again = check_ok!(CustomizedAvionics::register(
        DeviceId::Gns430Pilot,
        callbacks()
    ));
    drop(again);
    Ok(())
}

struct CustomizedDeviceDraws {
    /// `None` when the aircraft uses no built-in device: the test passes at once.
    _customized: Option<CustomizedAvionics>,
    drawn: Rc<Cell<bool>>,
}

fn customized_built_in_device_draws() -> Result<Box<dyn AsyncTest>, String> {
    let drawn = Rc::new(Cell::new(false));
    let Some((device, _)) = first_device(true) else {
        log!("avionics: the aircraft uses no built-in device; draw callback not checked\n");
        drawn.set(true);
        return Ok(Box::new(CustomizedDeviceDraws {
            _customized: None,
            drawn,
        }));
    };
    log!("avionics: checking the draw callback on {device:?}\n");
    let draw_flag = Rc::clone(&drawn);
    let callbacks = BuiltInCallbacks::new().draw_after(move |_| draw_flag.set(true));
    let customized = check_ok!(CustomizedAvionics::register(device, callbacks));
    Ok(Box::new(CustomizedDeviceDraws {
        _customized: Some(customized),
        drawn,
    }))
}

impl AsyncTest for CustomizedDeviceDraws {
    fn poll(&mut self) -> Poll<TestResult> {
        if self.drawn.get() {
            Poll::Ready(Ok(()))
        } else {
            Poll::Pending
        }
    }

    fn progress(&self) -> Option<String> {
        Some("the device's draw-after callback hasn't been called".to_owned())
    }
}

fn bus_volts_follow_is_bound() -> TestResult {
    // The header: the bus volts ratio is -1 (`None`) exactly when the aircraft doesn't use the
    // device.
    for &device in DeviceId::ALL {
        let Some(handle) = AvionicsRef::built_in(device) else {
            continue;
        };
        let volts = handle.bus_volts_ratio();
        check!(
            volts.is_some() == handle.is_bound(),
            "{device:?}: bound {}, bus volts {volts:?}",
            handle.is_bound()
        );
    }
    Ok(())
}

fn brightness_rheo_round_trips() -> TestResult {
    log_unused_device_brightness();
    // A device the aircraft uses: this writes its slot of the brightness dataref, restored below.
    // (An unused device was meant to keep its own setting, per the header, but X-Plane 12.4.4
    // reads 0 back; see `log_unused_device_brightness`.)
    let Some((device, handle)) = first_device(true) else {
        log!("avionics: the aircraft uses no built-in device; brightness not checked\n");
        return Ok(());
    };
    let original = handle.brightness_rheo();
    let result = (|| {
        check_ok!(handle.set_brightness_rheo(0.25));
        check!(
            (handle.brightness_rheo() - 0.25).abs() < 1e-6,
            "{device:?}: brightness {} after setting 0.25",
            handle.brightness_rheo()
        );
        // Out of range is clamped.
        check_ok!(handle.set_brightness_rheo(3.0));
        check!(
            (handle.brightness_rheo() - 1.0).abs() < 1e-6,
            "{device:?}: brightness {} after setting 3.0 (clamped to 1.0)",
            handle.brightness_rheo()
        );
        Ok(())
    })();
    // Restore whatever happened above.
    check_ok!(handle.set_brightness_rheo(original));
    result
}

/// Log what a device the aircraft doesn't use reads back after a brightness is set. The header says
/// it keeps its own setting, but in X-Plane 12.4.4 the GNS430 in the Cessna 172 G1000 read 0 after
/// 0.25, so this is logged rather than checked.
fn log_unused_device_brightness() {
    let Some((device, handle)) = first_device(false) else {
        return;
    };
    let original = handle.brightness_rheo();
    if handle.set_brightness_rheo(0.25).is_ok() {
        log!(
            "avionics: unused {device:?}: brightness {} after setting 0.25 (was {original})\n",
            handle.brightness_rheo()
        );
    }
    let _ = handle.set_brightness_rheo(original);
}

fn invalid_brightness_is_refused() -> TestResult {
    let Some(handle) = AvionicsRef::built_in(DeviceId::Gns430Pilot) else {
        return Err("no handle for the GNS430".to_owned());
    };
    let before = handle.brightness_rheo();
    check_eq!(
        handle.set_brightness_rheo(f32::NAN),
        Err(AvionicsError::InvalidBrightness)
    );
    check!(
        handle.brightness_rheo().to_bits() == before.to_bits(),
        "a refused brightness changed it from {before} to {}",
        handle.brightness_rheo()
    );
    Ok(())
}

fn geometry_os_is_none_unless_popped_out() -> TestResult {
    let Some(handle) = AvionicsRef::built_in(DeviceId::Gns430Pilot) else {
        return Err("no handle for the GNS430".to_owned());
    };
    if handle.is_popped_out() {
        log!("avionics: the GNS430 is popped out; OS geometry refusal not checked\n");
        return Ok(());
    }
    check_eq!(handle.geometry_os(), None);
    check_eq!(
        handle.set_geometry_os(Rect::new(0, 100, 100, 0)),
        Err(AvionicsError::NotPoppedOut)
    );
    Ok(())
}

// ############################################################
// CREATED DEVICES
// ############################################################

/// A device ID no aircraft or other plugin uses: `xplm_oxide_testbench_<suffix>`. Each test uses
/// its own, so a failed test can't leave one behind for the next.
fn test_device_id(suffix: &str) -> String {
    format!("xplm_oxide_testbench_{suffix}")
}

/// Options for a 200 x 100 test device with a 20-texel bezel on every side.
fn test_options(suffix: &str) -> DeviceOptions {
    let mut options = DeviceOptions::new(
        &test_device_id(suffix),
        "xplm-oxide test bench device",
        (200, 100),
    );
    options.bezel_size = (240, 140);
    options.screen_offset = (20, 20);
    options
}

/// A test device whose callbacks do nothing.
fn plain_device(suffix: &str) -> Result<AvionicsDevice, String> {
    AvionicsDevice::create(&test_options(suffix), DeviceCallbacks::new(|_| {}))
        .map_err(|err| format!("could not create the test device: {err}"))
}

fn device_is_created_and_destroyed() -> TestResult {
    let device = plain_device("create")?;
    check!(!device.as_raw().is_null(), "the device's handle is null");
    drop(device);
    // Destroying the device frees its ID, so it can be created again.
    let again = plain_device("create")?;
    drop(again);
    Ok(())
}

fn duplicate_device_id_is_refused() -> TestResult {
    let first = plain_device("duplicate")?;
    let second = AvionicsDevice::create(&test_options("duplicate"), DeviceCallbacks::new(|_| {}));
    check_eq!(second.err(), Some(AvionicsError::CreateFailed));
    drop(first);
    Ok(())
}

fn new_device_is_not_bound_shown_or_in_vr() -> TestResult {
    let device = plain_device("new")?;
    check!(!device.is_bound(), "a new device says an aircraft uses it");
    check_eq!(device.bus_volts_ratio(), None);
    check!(
        !device.is_popup_visible(),
        "a new device's pop-up is visible"
    );
    check!(
        !device.is_popped_out(),
        "a new device's pop-up is popped out"
    );
    check!(!device.is_mapped_to_vr(), "a new device's pop-up is in VR");
    Ok(())
}

/// Counts of a device's draw callbacks, shared with the closures.
#[derive(Default)]
struct DrawCounts {
    screen: Cell<u32>,
    bezel: Cell<u32>,
}

/// A test device that counts its screen and bezel draws.
fn counting_device(options: &DeviceOptions) -> Result<(AvionicsDevice, Rc<DrawCounts>), String> {
    let counts = Rc::new(DrawCounts::default());
    let screen_counts = Rc::clone(&counts);
    let bezel_counts = Rc::clone(&counts);
    let callbacks = DeviceCallbacks::new(move |_| {
        screen_counts
            .screen
            .set(screen_counts.screen.get().saturating_add(1));
    })
    .draw_bezel(move |_, _| {
        bezel_counts
            .bezel
            .set(bezel_counts.bezel.get().saturating_add(1));
    });
    let device = AvionicsDevice::create(options, callbacks)
        .map_err(|err| format!("could not create the test device: {err}"))?;
    Ok((device, counts))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PopupStage {
    /// Shown; waiting for it to be visible and drawn.
    Showing,
    /// Hidden; waiting for it to be hidden.
    Hiding,
}

struct DevicePopupShowsMovesAndHides {
    device: AvionicsDevice,
    counts: Rc<DrawCounts>,
    stage: PopupStage,
}

fn device_popup_shows_moves_and_hides() -> Result<Box<dyn AsyncTest>, String> {
    let (device, counts) = counting_device(&test_options("popup"))?;
    device.set_popup_visible(true);
    Ok(Box::new(DevicePopupShowsMovesAndHides {
        device,
        counts,
        stage: PopupStage::Showing,
    }))
}

impl DevicePopupShowsMovesAndHides {
    /// The pop-up is visible and has been drawn: move it, check the move, and hide it.
    fn check_shown(&mut self) -> TestResult {
        let shown_at = self.device.geometry();
        log!("avionics: test device pop-up shown at {shown_at:?}\n");
        // Move it 10 boxels right and down, keeping its size.
        let moved = Rect::new(
            shown_at.left.saturating_add(10),
            shown_at.top.saturating_sub(10),
            shown_at.right.saturating_add(10),
            shown_at.bottom.saturating_sub(10),
        );
        self.device.set_geometry(moved);
        check_eq!(self.device.geometry(), moved);

        // The visible pop-up can take the keyboard, and give it back to X-Plane.
        self.device.take_keyboard_focus();
        check!(
            self.device.has_keyboard_focus(),
            "the visible pop-up didn't take keyboard focus"
        );
        release_avionics_keyboard_focus();
        check!(
            !self.device.has_keyboard_focus(),
            "release_avionics_keyboard_focus left the pop-up with keyboard focus"
        );
        self.device.set_popup_visible(false);
        self.stage = PopupStage::Hiding;
        Ok(())
    }
}

impl AsyncTest for DevicePopupShowsMovesAndHides {
    fn poll(&mut self) -> Poll<TestResult> {
        let drawn = self.counts.screen.get() > 0 && self.counts.bezel.get() > 0;
        match self.stage {
            PopupStage::Showing if self.device.is_popup_visible() && drawn => {
                match self.check_shown() {
                    Ok(()) => Poll::Pending,
                    Err(err) => Poll::Ready(Err(err)),
                }
            }
            PopupStage::Hiding if !self.device.is_popup_visible() => Poll::Ready(Ok(())),
            PopupStage::Showing | PopupStage::Hiding => Poll::Pending,
        }
    }

    fn progress(&self) -> Option<String> {
        Some(match self.stage {
            PopupStage::Showing => format!(
                "pop-up visible: {}, screen drawn {} times, bezel drawn {} times",
                self.device.is_popup_visible(),
                self.counts.screen.get(),
                self.counts.bezel.get()
            ),
            PopupStage::Hiding => "the pop-up hasn't hidden".to_owned(),
        })
    }
}

/// Frames to wait with the pop-up shown before asking for a redraw, so the draws X-Plane makes
/// when the pop-up appears are over.
const SETTLE_FRAMES: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OnDemandStage {
    /// Counting frames until `SETTLE_FRAMES`.
    Settling(u32),
    /// `needs_drawing` was called when the screen had been drawn this many times.
    Asked(u32),
}

struct OnDemandDeviceDraws {
    device: AvionicsDevice,
    counts: Rc<DrawCounts>,
    stage: OnDemandStage,
}

fn on_demand_device_draws_after_needs_drawing() -> Result<Box<dyn AsyncTest>, String> {
    let mut options = test_options("on_demand");
    options.draw_on_demand = true;
    let (device, counts) = counting_device(&options)?;
    // Shown, so X-Plane has a reason to draw it.
    device.set_popup_visible(true);
    Ok(Box::new(OnDemandDeviceDraws {
        device,
        counts,
        stage: OnDemandStage::Settling(0),
    }))
}

impl AsyncTest for OnDemandDeviceDraws {
    fn poll(&mut self) -> Poll<TestResult> {
        let screen_draws = self.counts.screen.get();
        match self.stage {
            OnDemandStage::Settling(frames) if frames >= SETTLE_FRAMES => {
                // Logged, not checked: how often X-Plane draws an on-demand screen unasked.
                log!(
                    "avionics: on-demand screen drawn {screen_draws} times in {SETTLE_FRAMES} frames without asking\n"
                );
                self.device.needs_drawing();
                self.stage = OnDemandStage::Asked(screen_draws);
                Poll::Pending
            }
            OnDemandStage::Settling(frames) => {
                self.stage = OnDemandStage::Settling(frames.saturating_add(1));
                Poll::Pending
            }
            OnDemandStage::Asked(before) if screen_draws > before => Poll::Ready(Ok(())),
            OnDemandStage::Asked(_) => Poll::Pending,
        }
    }

    fn progress(&self) -> Option<String> {
        Some(match self.stage {
            OnDemandStage::Settling(frames) => format!("only {frames} frames have passed"),
            OnDemandStage::Asked(before) => {
                format!("the screen wasn't drawn after needs_drawing (drawn {before} times before)")
            }
        })
    }
}

impl Drop for OnDemandDeviceDraws {
    fn drop(&mut self) {
        self.device.set_popup_visible(false);
    }
}

/// The test bench's screen object, `assets/avionics_screen.obj`: a panel whose front is an
/// `ATTR_cockpit_device` screen for the device `xplm_oxide_testbench_bind`.
fn screen_object() -> Result<ObjectRef, String> {
    let file = plugin_folder()
        .ok_or("X-Plane has no path for this plugin")?
        .join("assets")
        .join("avionics_screen.obj");
    let path = FilePathUtilities::new()
        .xplane_relative_path(&file)
        .ok_or_else(|| format!("{} isn't inside the X-Plane folder", file.display()))?;
    load_object(&path).map_err(|err| {
        format!("{path}: {err} (install with `cargo xtask install`, which copies the assets)")
    })
}

fn object_without_the_device_screen_is_refused() -> TestResult {
    let mut device = plain_device("bind")?;
    let object = check_ok!(load_object(STOCK_OBJECT));
    let Err(refused) = device.bind_object(object) else {
        return Err("a stock object with no device screen was bound".to_owned());
    };
    check_eq!(refused.error, AvionicsError::NoMatchingScreen);
    // The object comes back, still loaded.
    check_eq!(refused.object.path(), STOCK_OBJECT);
    check!(
        device.bound_objects().is_empty(),
        "a refused object is listed"
    );
    Ok(())
}

fn device_binds_to_its_screen_and_unbinds() -> TestResult {
    let mut device = plain_device("bind")?;
    if let Err(err) = device.bind_object(screen_object()?) {
        return Err(format!("binding to its screen: {err}"));
    }
    check_eq!(device.bound_objects().len(), 1);

    // A second load of the same file is the same object to X-Plane, so it's refused.
    match device.bind_object(screen_object()?) {
        Ok(()) => return Err("the same object was bound twice".to_owned()),
        Err(refused) => check_eq!(refused.error, AvionicsError::AlreadyBound),
    }
    check_eq!(device.bound_objects().len(), 1);

    // Unbinding gives the object back; it can be bound again.
    let Some(object) = device.unbind_object(0) else {
        return Err("unbind_object(0) gave nothing back".to_owned());
    };
    check!(device.unbind_object(0).is_none(), "unbound twice");
    if let Err(err) = device.bind_object(object) {
        return Err(format!("binding again after unbinding: {err}"));
    }
    // Dropping the device destroys it (clearing the binding), then unloads the object.
    Ok(())
}
