//! Tests for the avionics part of `xplmwrap_display`.
//!
//! None of them needs a particular aircraft: tests that need a device the aircraft uses (or
//! doesn't use) look for one, and pass with a log line if there's none.

use std::cell::Cell;
use std::rc::Rc;
use std::task::Poll;

use xplm_oxide::prelude::*;

use super::cases;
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
        // Logged for the in-sim run: is a built-in device's handle stable?
        let again = AvionicsRef::built_in(device);
        if again != Some(handle) {
            log!("avionics: {device:?} gave a different handle the second time\n");
        }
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

    // Not checked, only logged for the in-sim run: can one plugin customize a device twice?
    let second = CustomizedAvionics::register(DeviceId::Gns430Pilot, callbacks());
    log!(
        "avionics: customizing the GNS430 a second time: {}\n",
        match &second {
            Ok(_) => "accepted".to_owned(),
            Err(err) => format!("refused ({err})"),
        }
    );
    drop(second);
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
    // An unused device keeps its own setting, so the aircraft's brightness datarefs aren't touched.
    let Some((device, handle)) = first_device(false) else {
        log!("avionics: the aircraft uses every built-in device; brightness not checked\n");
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
