//! Result files for a finished test run, in `Output/xplm-oxide-testbench/` in the X-Plane folder.
//!
//! - `results.json`: the whole run, for scripts and CI.
//! - `results.tap`: [TAP 14](https://testanything.org/tap-version-14-specification.html), for
//!   test-report tools and quick reading.
//!
//! Both are overwritten on every run. The JSON is written by hand to avoid adding a dependency.
//! Errors are logged; a report that can't be written never fails the run.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use xplm_oxide::prelude::*;

use crate::harness::{Outcome, Status};

/// Write `results.json` and `results.tap` for a run that started at `started` and took `elapsed`.
pub fn write(started: SystemTime, elapsed: Duration, outcomes: &[Outcome]) {
    let dir = results_dir();
    match write_files(&dir, started, elapsed, outcomes) {
        Ok(()) => crate::harness::log_line(&format!(
            "[testbench] results written to {}\n",
            dir.display()
        )),
        Err(err) => crate::harness::log_line(&format!(
            "[testbench] could not write results to {}: {err}\n",
            dir.display()
        )),
    }
}

/// The folder the result files are written to: `<X-Plane>/Output/xplm-oxide-testbench/`.
pub fn results_dir() -> PathBuf {
    Path::new(&FilePathUtilities::new().get_system_path())
        .join("Output")
        .join("xplm-oxide-testbench")
}

fn write_files(
    dir: &Path,
    started: SystemTime,
    elapsed: Duration,
    outcomes: &[Outcome],
) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("results.json"), json(started, elapsed, outcomes))?;
    std::fs::write(dir.join("results.tap"), tap(outcomes))
}

/// The status as written to the files.
fn status_name(status: &Status) -> &'static str {
    match status {
        Status::Pass => "pass",
        Status::Fail(_) => "fail",
        Status::Panic(_) => "panic",
    }
}

/// The failure or panic message, if any.
fn message(status: &Status) -> Option<&str> {
    match status {
        Status::Pass => None,
        Status::Fail(message) | Status::Panic(message) => Some(message),
    }
}

fn duration_ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn json(started: SystemTime, elapsed: Duration, outcomes: &[Outcome]) -> String {
    let (xplane_version, xplm_version, _) = get_versions();
    let passed = outcomes
        .iter()
        .filter(|o| matches!(o.status, Status::Pass))
        .count();
    let failed = outcomes.len().saturating_sub(passed);

    // `write!` into a `String` can't fail, so its results are ignored.
    let mut out = String::from("{\n");
    let _ = writeln!(out, "  \"started\": {},", json_string(&iso_8601(started)));
    let _ = writeln!(out, "  \"xplane_version\": {xplane_version},");
    let _ = writeln!(out, "  \"xplm_version\": {xplm_version},");
    let _ = writeln!(out, "  \"duration_s\": {:.3},", elapsed.as_secs_f64());
    let _ = writeln!(out, "  \"passed\": {passed},");
    let _ = writeln!(out, "  \"failed\": {failed},");
    out.push_str("  \"tests\": [");
    for (i, outcome) in outcomes.iter().enumerate() {
        let separator = if i == 0 { "\n" } else { ",\n" };
        let message = message(&outcome.status).map_or_else(|| "null".to_owned(), json_string);
        let _ = write!(
            out,
            "{separator}    {{ \"group\": {}, \"name\": {}, \"status\": \"{}\", \"duration_ms\": {:.3}, \"message\": {message} }}",
            json_string(outcome.case.group),
            json_string(outcome.case.name),
            status_name(&outcome.status),
            duration_ms(outcome.duration),
        );
    }
    out.push_str(if outcomes.is_empty() {
        "]\n}\n"
    } else {
        "\n  ]\n}\n"
    });
    out
}

fn tap(outcomes: &[Outcome]) -> String {
    let mut out = format!("TAP version 14\n1..{}\n", outcomes.len());
    for (i, outcome) in outcomes.iter().enumerate() {
        let number = i.saturating_add(1);
        let (group, name) = (outcome.case.group, outcome.case.name);
        let ms = duration_ms(outcome.duration);
        match message(&outcome.status) {
            None => {
                let _ = writeln!(out, "ok {number} - {group}::{name} # {ms:.2} ms");
            }
            Some(message) => {
                // A JSON string is also a valid YAML double-quoted string.
                let _ = writeln!(out, "not ok {number} - {group}::{name}");
                let _ = writeln!(out, "  ---");
                let _ = writeln!(out, "  message: {}", json_string(message));
                let _ = writeln!(out, "  status: {}", status_name(&outcome.status));
                let _ = writeln!(out, "  duration_ms: {ms:.2}");
                let _ = writeln!(out, "  ...");
            }
        }
    }
    out
}

/// `text` as a quoted JSON string.
fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len().saturating_add(2));
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `time` as an ISO-8601 UTC timestamp, e.g. `2026-10-17T19:28:29Z`.
fn iso_8601(time: SystemTime) -> String {
    // A clock set before 1970 is reported as the epoch.
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (year, month, day) = civil_from_days(secs / 86_400);
    let secs_of_day = secs % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        secs_of_day / 3600,
        secs_of_day % 3600 / 60,
        secs_of_day % 60
    )
}

/// Convert days since 1970-01-01 to a (year, month, day) date.
///
/// Howard Hinnant's `civil_from_days` (<https://howardhinnant.github.io/date_algorithms.html>),
/// for dates from 1970 on. Eras are 400-year cycles starting on 0000-03-01, so the leap day falls
/// at the end of each year; months are counted from March.
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let z = days.saturating_add(719_468); // days since 0000-03-01
    let era = z / 146_097;
    let doe = z % 146_097; // day of era, 0..=146096
    let yoe = doe
        .saturating_sub(doe / 1460)
        .saturating_add(doe / 36_524)
        .saturating_sub(doe / 146_096)
        / 365; // year of era, 0..=399
    let doy = doe.saturating_sub(
        yoe.saturating_mul(365)
            .saturating_add(yoe / 4)
            .saturating_sub(yoe / 100),
    ); // 0..=365
    let mp = doy.saturating_mul(5).saturating_add(2) / 153; // month from March, 0..=11
    let day = doy
        .saturating_sub(mp.saturating_mul(153).saturating_add(2) / 5)
        .saturating_add(1);
    let month = if mp < 10 {
        mp.saturating_add(3)
    } else {
        mp.saturating_sub(9)
    };
    let year = era
        .saturating_mul(400)
        .saturating_add(yoe)
        .saturating_add(u64::from(month <= 2));
    (year, month, day)
}
