//! Tests for `xplmwrap_navigation`: the navaid database and the FMS.

use std::path::Path;
use std::task::Poll;

use uom::si::frequency::megahertz;
use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("navigation":
        first_navaid_exists,
        next_navaid_follows_first,
        vors_are_listed,
        first_and_last_vor_are_vors,
        ksea_is_found_by_ident,
        nearest_airport_to_ksea_is_ksea,
        vor_frequency_is_in_vor_band,
        unknown_ident_is_not_found,
        fms_plan_loads_and_resolves async(3),
        fms_plan_round_trips async(3),
        legacy_fms_entries_match_flight_plan async(3),
        legacy_fms_entries_can_be_set_and_cleared async(3),
        flight_plan_latlon_entry_is_set_and_cleared async(3),
        flight_plan_latlon_entry_keeps_its_id async(3),
        flight_plan_navaid_entry_is_set_and_cleared async(3),
        destination_and_displayed_entries_round_trip async(3),
        direct_to_selects_the_entry async(3),
        gps_destination_type_matches_destination,
    )
}

/// Seattle-Tacoma International (KSEA) reference point.
const KSEA_LAT: f32 = 47.449_83;
const KSEA_LON: f32 = -122.311_83;

fn first_navaid_exists() -> TestResult {
    let _ = check_ok!(get_first_navaid());
    Ok(())
}

fn next_navaid_follows_first() -> TestResult {
    let first = check_ok!(get_first_navaid());
    let next = check_ok!(get_next_navaid(first));
    check!(next != first, "get_next_navaid returned the same navaid");
    Ok(())
}

fn vors_are_listed() -> TestResult {
    let count = navaids_of_type(NavType::VOR).count();
    check!(count > 100, "only {count} VORs in the database");
    Ok(())
}

fn first_and_last_vor_are_vors() -> TestResult {
    let first = check_ok!(find_first_navaid_of_type(NavType::VOR)).get_info();
    let last = check_ok!(find_last_navaid_of_type(NavType::VOR)).get_info();
    check!(
        first.nav_type.contains(NavType::VOR),
        "first VOR has type {}",
        first.nav_type
    );
    check!(
        last.nav_type.contains(NavType::VOR),
        "last VOR has type {}",
        last.nav_type
    );
    Ok(())
}

fn ksea_is_found_by_ident() -> TestResult {
    let criteria = NavRefCriteria {
        ident_fragment: Some("KSEA".to_owned()),
        nav_type: NavType::AIRPORT,
        ..NavRefCriteria::default()
    };
    let info = check_ok!(criteria.find_navaid()).get_info();
    check_eq!(info.id, "KSEA");
    check!(
        info.nav_type.contains(NavType::AIRPORT),
        "KSEA has type {}",
        info.nav_type
    );
    check!(
        (info.latitude - KSEA_LAT).abs() < 0.1 && (info.longitude - KSEA_LON).abs() < 0.1,
        "KSEA at unexpected position {}, {}",
        info.latitude,
        info.longitude
    );
    Ok(())
}

fn nearest_airport_to_ksea_is_ksea() -> TestResult {
    let criteria = NavRefCriteria {
        latitude: Some(KSEA_LAT),
        longitude: Some(KSEA_LON),
        nav_type: NavType::AIRPORT,
        ..NavRefCriteria::default()
    };
    let info = check_ok!(criteria.find_navaid()).get_info();
    check_eq!(info.id, "KSEA");
    Ok(())
}

fn vor_frequency_is_in_vor_band() -> TestResult {
    let info = check_ok!(find_first_navaid_of_type(NavType::VOR)).get_info();
    let mhz = info.frequency.get::<megahertz>();
    check!(
        (108.0..=118.0).contains(&mhz),
        "VOR {} has frequency {mhz} MHz",
        info.id
    );
    Ok(())
}

fn unknown_ident_is_not_found() -> TestResult {
    let criteria = NavRefCriteria {
        ident_fragment: Some("XQZXQZ".to_owned()),
        nav_type: NavType::AIRPORT,
        ..NavRefCriteria::default()
    };
    check!(
        criteria.find_navaid().is_err(),
        "found a navaid with ident XQZXQZ"
    );
    Ok(())
}

// FMS tests. Loading a flight plan is asynchronous: X-Plane looks the waypoints up over the next
// frames (the SDK header says up to about a second), so these tests poll until both airports
// resolve. They need an aircraft with a GPS or FMS, and they put the aircraft's own flight plan
// back afterwards.

/// Portland International (KPDX) reference point.
const KPDX_LAT: f32 = 45.588_67;
const KPDX_LON: f32 = -122.596_83;

/// The AIRAC cycle of the installed navigation data, e.g. `"2503"`.
///
/// Read from the first `AIRAC cycle    : 2503` line of `Custom Data/cycle_info.txt` in the X-Plane
/// folder, so the test flight plan always matches the nav data actually installed.
fn installed_airac_cycle() -> Result<String, String> {
    let path = Path::new(&FilePathUtilities::new().get_system_path())
        .join("Custom Data")
        .join("cycle_info.txt");
    let text = std::fs::read_to_string(&path)
        .map_err(|err| format!("could not read {}: {err}", path.display()))?;
    text.lines()
        .find_map(|line| line.strip_prefix("AIRAC cycle")?.split_once(':'))
        .map(|(_, cycle)| cycle.trim())
        .filter(|cycle| cycle.len() == 4 && cycle.bytes().all(|byte| byte.is_ascii_digit()))
        .map(str::to_owned)
        .ok_or_else(|| format!("no `AIRAC cycle : NNNN` line in {}", path.display()))
}

/// A two-airport flight plan, KSEA to KPDX, in X-Plane 11 `.fms` format.
fn ksea_to_kpdx(cycle: &str) -> String {
    format!(
        "I\n1100 Version\nCYCLE {cycle}\nADEP KSEA\nADES KPDX\nNUMENR 2\n\
         1 KSEA ADEP 0.000000 {KSEA_LAT:.6} {KSEA_LON:.6}\n\
         1 KPDX ADES 0.000000 {KPDX_LAT:.6} {KPDX_LON:.6}\n"
    )
}

/// Loads the test flight plan, and puts the aircraft's original flight plan back when dropped.
struct FmsPlanGuard {
    /// The original flight plan as text, or `None` if it had no entries. X-Plane saves an empty
    /// plan as text it then refuses to load ("no point of departure"), so that is never reloaded.
    original: Option<String>,
    /// The active leg's index when the guard was created. Reloading the plan resets it.
    destination: i32,
}

impl FmsPlanGuard {
    fn load() -> Result<Self, String> {
        let plan = ksea_to_kpdx(&installed_airac_cycle()?);
        let destination = get_destination_fms_flight_plan_entry(FlightPlan::PilotPrimary);
        let original = (count_fms_flight_plan_entries(FlightPlan::PilotPrimary) > 0)
            .then(|| get_fms_flight_plan(Side::Pilot));
        // Start from an empty plan, so a KSEA to KPDX plan left over from an earlier run can't make
        // the test pass if this load fails.
        clear_pilot_plan();
        check_ok!(load_fms_flight_plan(Side::Pilot, &plan));
        Ok(Self {
            original,
            destination,
        })
    }
}

impl Drop for FmsPlanGuard {
    fn drop(&mut self) {
        clear_pilot_plan();
        if let Some(original) = &self.original
            && let Err(err) = load_fms_flight_plan(Side::Pilot, original)
        {
            log!("[testbench] could not restore the original flight plan: {err}\n");
        }
        if self.original.is_some() {
            set_destination_fms_flight_plan_entry(FlightPlan::PilotPrimary, self.destination);
        }
    }
}

/// Remove every entry from the pilot's flight plan.
fn clear_pilot_plan() {
    for index in (0..count_fms_flight_plan_entries(FlightPlan::PilotPrimary)).rev() {
        clear_fms_flight_plan_entry(FlightPlan::PilotPrimary, index);
    }
}

/// The first two entries of the pilot's flight plan, once X-Plane has resolved both of them.
fn resolved_entries() -> Option<(FmsEntry, FmsEntry)> {
    if count_fms_flight_plan_entries(FlightPlan::PilotPrimary) < 2 {
        return None;
    }
    let first = get_fms_flight_plan_entry_info(FlightPlan::PilotPrimary, 0);
    let second = get_fms_flight_plan_entry_info(FlightPlan::PilotPrimary, 1);
    (first.nav_ref.is_some() && second.nav_ref.is_some()).then_some((first, second))
}

/// Timeout detail shared by the FMS tests.
fn fms_progress() -> String {
    let count = count_fms_flight_plan_entries(FlightPlan::PilotPrimary);
    if count == 0 {
        return "the flight plan has no entries (does the aircraft have a GPS or FMS?)".to_owned();
    }
    let first = get_fms_flight_plan_entry_info(FlightPlan::PilotPrimary, 0);
    format!("{count} entries, but they haven't resolved (first entry: {first:?})")
}

struct FmsPlanResolves {
    _plan: FmsPlanGuard,
}

fn fms_plan_loads_and_resolves() -> Result<Box<dyn AsyncTest>, String> {
    Ok(Box::new(FmsPlanResolves {
        _plan: FmsPlanGuard::load()?,
    }))
}

impl AsyncTest for FmsPlanResolves {
    fn poll(&mut self) -> Poll<TestResult> {
        match resolved_entries() {
            Some((first, second)) => Poll::Ready(check_resolved_entries(&first, &second)),
            None => Poll::Pending,
        }
    }

    fn progress(&self) -> Option<String> {
        Some(fms_progress())
    }
}

fn check_resolved_entries(first: &FmsEntry, second: &FmsEntry) -> TestResult {
    check_eq!(first.id, "KSEA");
    check_eq!(second.id, "KPDX");
    check!(
        first.nav_type.contains(NavType::AIRPORT),
        "KSEA entry has type {}",
        first.nav_type
    );
    // The resolved `NavRef` must point at the same airport in the navaid database.
    let nav_ref = check_ok!(first.nav_ref.ok_or("KSEA entry has no NavRef"));
    check_eq!(nav_ref.get_info().id, "KSEA");
    Ok(())
}

struct FmsPlanRoundTrips {
    _plan: FmsPlanGuard,
}

fn fms_plan_round_trips() -> Result<Box<dyn AsyncTest>, String> {
    Ok(Box::new(FmsPlanRoundTrips {
        _plan: FmsPlanGuard::load()?,
    }))
}

impl AsyncTest for FmsPlanRoundTrips {
    fn poll(&mut self) -> Poll<TestResult> {
        if resolved_entries().is_none() {
            return Poll::Pending;
        }
        Poll::Ready(check_saved_plan(&get_fms_flight_plan(Side::Pilot)))
    }

    fn progress(&self) -> Option<String> {
        Some(fms_progress())
    }
}

fn check_saved_plan(text: &str) -> TestResult {
    check!(
        text.contains("KSEA") && text.contains("KPDX"),
        "saved flight plan doesn't contain KSEA and KPDX:\n{text}"
    );
    Ok(())
}

/// An FMS test that loads the KSEA to KPDX plan, waits for it to resolve, then runs `check` once.
struct FmsCheck {
    _plan: FmsPlanGuard,
    check: fn() -> TestResult,
}

fn fms_check(check: fn() -> TestResult) -> Result<Box<dyn AsyncTest>, String> {
    Ok(Box::new(FmsCheck {
        _plan: FmsPlanGuard::load()?,
        check,
    }))
}

impl AsyncTest for FmsCheck {
    fn poll(&mut self) -> Poll<TestResult> {
        if resolved_entries().is_none() {
            return Poll::Pending;
        }
        Poll::Ready((self.check)())
    }

    fn progress(&self) -> Option<String> {
        Some(fms_progress())
    }
}

const PILOT: FlightPlan = FlightPlan::PilotPrimary;
/// A waypoint south of KPDX, used as a third plan entry.
const EXTRA_LAT: f32 = 45.0;
const EXTRA_LON: f32 = -122.5;

fn legacy_fms_entries_match_flight_plan() -> Result<Box<dyn AsyncTest>, String> {
    fms_check(|| {
        check_eq!(count_fms_waypoints(), count_fms_flight_plan_entries(PILOT));
        check_eq!(get_fms_entry_info(0).id, "KSEA");
        check_eq!(get_fms_entry_info(1).id, "KPDX");
        Ok(())
    })
}

fn legacy_fms_entries_can_be_set_and_cleared() -> Result<Box<dyn AsyncTest>, String> {
    fms_check(|| {
        set_fms_entry_latlon(2, EXTRA_LAT, EXTRA_LON, 4000);
        check_eq!(count_fms_waypoints(), 3);
        check_eq!(get_fms_entry_info(2).altitude_ft, 4000);
        clear_fms_entry(2);
        check_eq!(count_fms_waypoints(), 2);

        let kpdx = check_ok!(
            get_fms_entry_info(1)
                .nav_ref
                .ok_or("KPDX entry has no NavRef")
        );
        set_fms_entry_info(2, kpdx, 3000);
        check_eq!(get_fms_entry_info(2).id, "KPDX");
        clear_fms_entry(2);

        set_destination_fms_entry(1);
        check_eq!(get_destination_fms_entry(), 1);
        set_displayed_fms_entry(1);
        check_eq!(get_fms_current_entry(), 1);
        Ok(())
    })
}

fn flight_plan_latlon_entry_is_set_and_cleared() -> Result<Box<dyn AsyncTest>, String> {
    fms_check(|| {
        set_fms_flight_plan_entry_latlon(PILOT, 2, EXTRA_LAT, EXTRA_LON, 5000);
        check_eq!(count_fms_flight_plan_entries(PILOT), 3);
        let entry = get_fms_flight_plan_entry_info(PILOT, 2);
        check!(
            entry.nav_type.contains(NavType::LAT_LON),
            "entry has type {}",
            entry.nav_type
        );
        check_eq!(entry.altitude_ft, 5000);
        check!(
            (entry.latitude - EXTRA_LAT).abs() < 0.01 && (entry.longitude - EXTRA_LON).abs() < 0.01,
            "entry is at {}, {}",
            entry.latitude,
            entry.longitude
        );
        clear_fms_flight_plan_entry(PILOT, 2);
        check_eq!(count_fms_flight_plan_entries(PILOT), 2);
        Ok(())
    })
}

fn flight_plan_latlon_entry_keeps_its_id() -> Result<Box<dyn AsyncTest>, String> {
    fms_check(|| {
        check_ok!(set_fms_flight_plan_entry_latlon_with_id(
            PILOT, 2, EXTRA_LAT, EXTRA_LON, 5000, "TESTWP"
        ));
        check_eq!(get_fms_flight_plan_entry_info(PILOT, 2).id, "TESTWP");
        check_eq!(
            set_fms_flight_plan_entry_latlon_with_id(
                PILOT, 2, EXTRA_LAT, EXTRA_LON, 5000, "BAD\0ID"
            ),
            Err(NavRefError::ContainsNul)
        );
        clear_fms_flight_plan_entry(PILOT, 2);
        Ok(())
    })
}

fn flight_plan_navaid_entry_is_set_and_cleared() -> Result<Box<dyn AsyncTest>, String> {
    fms_check(|| {
        let kpdx = check_ok!(
            get_fms_flight_plan_entry_info(PILOT, 1)
                .nav_ref
                .ok_or("KPDX entry has no NavRef")
        );
        set_fms_flight_plan_entry_info(PILOT, 2, kpdx, 3000);
        check_eq!(count_fms_flight_plan_entries(PILOT), 3);
        let entry = get_fms_flight_plan_entry_info(PILOT, 2);
        check_eq!(entry.id, "KPDX");
        check_eq!(entry.altitude_ft, 3000);
        clear_fms_flight_plan_entry(PILOT, 2);
        check_eq!(count_fms_flight_plan_entries(PILOT), 2);
        Ok(())
    })
}

fn destination_and_displayed_entries_round_trip() -> Result<Box<dyn AsyncTest>, String> {
    fms_check(|| {
        for index in [1, 0, 1] {
            set_destination_fms_flight_plan_entry(PILOT, index);
            check_eq!(get_destination_fms_flight_plan_entry(PILOT), index);
            set_displayed_fms_flight_plan_entry(PILOT, index);
            check_eq!(get_displayed_fms_flight_plan_entry(PILOT), index);
        }
        Ok(())
    })
}

fn direct_to_selects_the_entry() -> Result<Box<dyn AsyncTest>, String> {
    fms_check(|| {
        set_direct_to_fms_flight_plan_entry(PILOT, 1);
        check_eq!(get_destination_fms_flight_plan_entry(PILOT), 1);
        Ok(())
    })
}

fn gps_destination_type_matches_destination() -> TestResult {
    // Without a GPS destination both getters report nothing; with one, the type must be set.
    if get_gps_destination().is_some() {
        check!(
            get_gps_destination_type().is_some(),
            "GPS has a destination but no destination type"
        );
    }
    Ok(())
}
