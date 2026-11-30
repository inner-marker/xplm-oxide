//! Tests for `xplmwrap_instance`.
//!
//! These create instances of a stock object and check the wrapper's results. Whether an instance
//! is *drawn* in the right place can't be checked from code; `ex13_instances` and the plan 05
//! checklist cover that by eye. Every instance is dropped (removed) before its test ends.

use xplm_oxide::prelude::*;

use super::cases;
use super::scenery::STOCK_OBJECT;
use crate::harness::{TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("instance":
        instance_is_created_and_destroyed,
        set_position_checks_value_count,
        instance_with_custom_dataref_takes_values,
        position_double_and_auto_shift_work,
        multi_object_instance_is_created,
        coordinate_space_can_change,
        camera_space_instance_is_created,
    )
}

/// A custom dataref only these tests use.
const TEST_DATAREF: &str = "xplm_oxide/testbench/instance_value";

/// The aircraft's position in local coordinates, to place test instances somewhere sensible.
fn near_aircraft() -> Result<ObjectDrawInfoDouble, String> {
    let read = |name: &str| -> Result<f64, String> {
        DataRefDouble::find(name)
            .map(|dataref| dataref.get())
            .map_err(|err| format!("{name}: {err}"))
    };
    Ok(ObjectDrawInfoDouble::new(
        read("sim/flightmodel/position/local_x")?,
        read("sim/flightmodel/position/local_y")?,
        read("sim/flightmodel/position/local_z")?,
        0.0,
        0.0,
        0.0,
    ))
}

fn instance_is_created_and_destroyed() -> TestResult {
    let object = check_ok!(load_object(STOCK_OBJECT));
    let instance = check_ok!(Instance::create(&object, &[]));
    check_eq!(instance.dataref_count(), 0);
    check!(!instance.as_raw().is_null(), "instance has a null handle");
    // The instance keeps its own reference to the object, so the object can go first.
    drop(object);
    check_ok!(instance.set_position_double(&near_aircraft()?, &[]));
    Ok(()) // dropping `instance` destroys it
}

fn set_position_checks_value_count() -> TestResult {
    let object = check_ok!(load_object(STOCK_OBJECT));
    let instance = check_ok!(Instance::create(
        &object,
        &["sim/time/total_running_time_sec"]
    ));
    let at = ObjectDrawInfo::default();
    check_eq!(
        instance.set_position(&at, &[]),
        Err(InstanceError::WrongValueCount {
            expected: 1,
            got: 0
        })
    );
    check_eq!(
        instance.set_position(&at, &[1.0, 2.0]),
        Err(InstanceError::WrongValueCount {
            expected: 1,
            got: 2
        })
    );
    check_ok!(instance.set_position(&at, &[1.0]));
    Ok(())
}

fn instance_with_custom_dataref_takes_values() -> TestResult {
    // Register the dataref before loading the object (Laminar's first trick).
    let dataref = check_ok!(DataRefFloat::create(TEST_DATAREF, 0.0));
    let object = check_ok!(load_object(STOCK_OBJECT));
    let instance = check_ok!(Instance::create(&object, &[TEST_DATAREF]));
    check_eq!(instance.dataref_count(), 1);
    check_ok!(instance.set_position_double(&near_aircraft()?, &[0.5]));
    // The instance keeps its own copy of the value; the dataref itself isn't changed.
    check_eq!(dataref.get(), 0.0);
    Ok(())
}

fn position_double_and_auto_shift_work() -> TestResult {
    let object = check_ok!(load_object(STOCK_OBJECT));
    let instance = check_ok!(Instance::create(&object, &[]));
    instance.set_auto_shift();
    check_ok!(instance.set_position_double(&near_aircraft()?, &[]));
    Ok(())
}

fn multi_object_instance_is_created() -> TestResult {
    let object = check_ok!(load_object(STOCK_OBJECT));
    let instance = check_ok!(
        Instance::builder()
            .object(&object, ObjectDrawInfo::default())
            .object(&object, ObjectDrawInfo::new(5.0, 0.0, 0.0, 0.0, 90.0, 0.0))
            .datarefs(&["sim/time/total_running_time_sec"])
            .auto_shift(true)
            .build()
    );
    check_eq!(instance.dataref_count(), 1);
    check_ok!(instance.set_position_double(&near_aircraft()?, &[0.0]));
    Ok(())
}

fn coordinate_space_can_change() -> TestResult {
    let object = check_ok!(load_object(STOCK_OBJECT));
    let instance = check_ok!(Instance::create(&object, &[]));
    check_ok!(instance.set_position_double(&near_aircraft()?, &[]));
    check_ok!(instance.set_coordinate_space(CoordinateSpace::AircraftExterior { aircraft: 0 }));
    // In aircraft space, positions are relative to the aircraft: 10 m off the right wing.
    check_ok!(instance.set_position(&ObjectDrawInfo::new(10.0, 0.0, 0.0, 0.0, 0.0, 0.0), &[]));
    check_ok!(instance.set_coordinate_space(CoordinateSpace::World));
    Ok(())
}

fn camera_space_instance_is_created() -> TestResult {
    let object = check_ok!(load_object(STOCK_OBJECT));
    let instance = check_ok!(
        Instance::builder()
            .object(&object, ObjectDrawInfo::default())
            .coordinate_space(CoordinateSpace::Camera)
            .build()
    );
    // 20 m in front of the camera (the camera looks along -Z).
    check_ok!(instance.set_position(&ObjectDrawInfo::new(0.0, 0.0, -20.0, 0.0, 0.0, 0.0), &[]));
    Ok(())
}
