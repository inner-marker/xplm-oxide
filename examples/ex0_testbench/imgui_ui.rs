//! The test bench's Dear `ImGui` results UI: a toolbar (run buttons, filter, results folder,
//! reload plugins), the
//! tests in a tree by group, a details pane for the selected test, and a log tail.
//!
//! The harness clears its results when a new run starts, so the UI keeps its own record of every
//! test's latest result. During a run, tests that haven't run again yet still show their previous
//! result and "last run" time.
//!
//! The UI never calls into the runner while it reads the results (`harness::with_results` borrows
//! the runner): a click on a run button is remembered as a [`Run`], and the run is started at
//! the beginning of the next frame, before the results are read.

use std::collections::HashMap;
use std::process::Command;
use std::time::{Duration, SystemTime};

use xplm_oxide::prelude::*;

use crate::harness::{self, ResultsView, Status, TestCase};

const PASS: [f32; 4] = [0.24, 0.78, 0.35, 1.0];
const FAIL: [f32; 4] = [0.90, 0.27, 0.24, 1.0];
const PANIC: [f32; 4] = [1.00, 0.55, 0.10, 1.0];
const RUNNING: [f32; 4] = [0.95, 0.85, 0.25, 1.0];
const NOT_RUN: [f32; 4] = [0.55, 0.55, 0.55, 1.0];

/// A test's latest result, as the UI remembers it.
struct Record {
    status: RecordStatus,
    duration: Duration,
    finished: SystemTime,
}

#[derive(Clone, PartialEq, Eq)]
enum RecordStatus {
    Pass,
    Fail(String),
    Panic(String),
}

/// How a test looks right now: its latest result, or running, or never run.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Shown {
    // Ordered by severity, so a group shows its worst test's colour.
    NotRun,
    Pass,
    Running,
    Fail,
    Panic,
}

impl Shown {
    const fn tag(self) -> &'static str {
        match self {
            Self::NotRun => "----",
            Self::Pass => "PASS",
            Self::Running => "RUN",
            Self::Fail => "FAIL",
            Self::Panic => "PANIC",
        }
    }

    const fn color(self) -> [f32; 4] {
        match self {
            Self::NotRun => NOT_RUN,
            Self::Pass => PASS,
            Self::Running => RUNNING,
            Self::Fail => FAIL,
            Self::Panic => PANIC,
        }
    }
}

/// The test's identity: group and name.
type Key = (&'static str, &'static str);

/// A run button click, applied at the start of the next frame.
#[derive(Clone, Copy)]
enum Run {
    All,
    Failed,
    Selected,
    /// Not a test run: reload every plugin (see `crate::reload_plugins`).
    ReloadPlugins,
}

/// Height of the log tail pane, in pixels.
const LOG_HEIGHT: f32 = 140.0;

/// The results UI's state, owned by the `ImguiWindow`'s UI closure.
pub struct ResultsUi {
    /// Every registered test, in run order.
    cases: Vec<TestCase>,
    /// The latest result of each test that has run.
    records: HashMap<Key, Record>,
    /// The test shown in the details pane.
    selected: Option<Key>,
    /// A run button click, acted on at the start of the next frame.
    pending: Option<Run>,
    /// The filter box's text; tests whose `group::name` contains it (ignoring case) are shown.
    filter: String,
    /// Whether the log tail is shown.
    show_log: bool,
    /// Set by **Expand all** / **Collapse all**: open or close every group header next frame.
    set_all_open: Option<bool>,
    /// The last non-zero `[horizontal, vertical]` wheel delta `ImGui` received, shown in the
    /// toolbar for checking wheel input in the sim.
    last_wheel: [f32; 2],
    /// The last key press `ImGui` saw from `WATCHED_KEYS`, with the modifiers held, shown in the
    /// toolbar for checking keyboard input in the sim.
    last_key: Option<String>,
}

/// The keys the toolbar's "last key" readout watches: the ones text editing and shortcuts need.
const WATCHED_KEYS: &[dear_imgui::Key] = &[
    dear_imgui::Key::Tab,
    dear_imgui::Key::Enter,
    dear_imgui::Key::Escape,
    dear_imgui::Key::Backspace,
    dear_imgui::Key::Delete,
    dear_imgui::Key::LeftArrow,
    dear_imgui::Key::RightArrow,
    dear_imgui::Key::Home,
    dear_imgui::Key::End,
    dear_imgui::Key::A,
    dear_imgui::Key::C,
    dear_imgui::Key::V,
    dear_imgui::Key::X,
    dear_imgui::Key::Z,
];

impl ResultsUi {
    pub fn new() -> Self {
        Self {
            cases: crate::tests::registry(),
            records: HashMap::new(),
            selected: None,
            pending: None,
            filter: String::new(),
            show_log: true,
            set_all_open: None,
            last_wheel: [0.0, 0.0],
            last_key: None,
        }
    }

    /// Build one frame of the UI.
    pub fn draw(&mut self, ui: &dear_imgui::Ui) {
        let io = ui.io();
        let wheel = [io.mouse_wheel_h(), io.mouse_wheel()];
        if wheel.iter().any(|delta| delta.abs() > 0.0) {
            self.last_wheel = wheel;
        }
        if let Some(key) = WATCHED_KEYS.iter().find(|&&key| ui.is_key_pressed(key)) {
            // `ImGui`'s modifier state after its macOS Ctrl/Super swap: "Ctrl" is the shortcut key.
            let held = [
                (io.key_ctrl(), "Ctrl+"),
                (io.key_super(), "Super+"),
                (io.key_shift(), "Shift+"),
                (io.key_alt(), "Alt+"),
            ];
            let modifiers: String = held
                .iter()
                .filter(|(down, _)| *down)
                .map(|(_, name)| *name)
                .collect();
            self.last_key = Some(format!("{modifiers}{key:?}"));
        }

        // Act on last frame's click before borrowing the runner's results.
        if let Some(action) = self.pending.take() {
            self.run(action);
        }
        let _ = harness::with_results(|view| {
            self.update_records(view);
            self.draw_toolbar(ui, view);
            ui.separator();
            self.draw_panes(ui, view);
        });
    }

    /// Start the run `action` asks for.
    fn run(&self, action: Run) {
        match action {
            Run::All => harness::queue_all(),
            Run::Failed => harness::queue(
                self.cases
                    .iter()
                    .filter(|case| {
                        self.records
                            .get(&(case.group, case.name))
                            .is_some_and(|record| record.status != RecordStatus::Pass)
                    })
                    .copied()
                    .collect(),
            ),
            Run::Selected => harness::queue(
                self.cases
                    .iter()
                    .filter(|case| self.selected == Some((case.group, case.name)))
                    .copied()
                    .collect(),
            ),
            Run::ReloadPlugins => crate::reload_plugins(),
        }
    }

    /// Whether test `key` matches the filter box.
    fn matches_filter(&self, key: Key) -> bool {
        self.filter.is_empty()
            || format!("{}::{}", key.0, key.1)
                .to_lowercase()
                .contains(&self.filter.to_lowercase())
    }

    /// Copy any new results into `records`.
    fn update_records(&mut self, view: &ResultsView<'_>) {
        for outcome in view.outcomes {
            let key = (outcome.case.group, outcome.case.name);
            if self
                .records
                .get(&key)
                .is_some_and(|record| record.finished >= outcome.finished)
            {
                continue;
            }
            let status = match &outcome.status {
                Status::Pass => RecordStatus::Pass,
                Status::Fail(message) => RecordStatus::Fail(message.clone()),
                Status::Panic(message) => RecordStatus::Panic(message.clone()),
            };
            let _ = self.records.insert(
                key,
                Record {
                    status,
                    duration: outcome.duration,
                    finished: outcome.finished,
                },
            );
        }
    }

    /// How test `key` looks right now.
    fn shown(&self, key: Key, view: &ResultsView<'_>) -> Shown {
        if view
            .running
            .is_some_and(|case| (case.group, case.name) == key)
        {
            return Shown::Running;
        }
        match self.records.get(&key).map(|record| &record.status) {
            None => Shown::NotRun,
            Some(RecordStatus::Pass) => Shown::Pass,
            Some(RecordStatus::Fail(_)) => Shown::Fail,
            Some(RecordStatus::Panic(_)) => Shown::Panic,
        }
    }

    fn draw_toolbar(&mut self, ui: &dear_imgui::Ui, view: &ResultsView<'_>) {
        if ui.button("Run all") {
            self.pending = Some(Run::All);
        }
        ui.same_line();
        let any_failed = self
            .records
            .values()
            .any(|record| record.status != RecordStatus::Pass);
        {
            let _disabled = (!any_failed).then(|| ui.begin_disabled());
            if ui.button("Run failed") {
                self.pending = Some(Run::Failed);
            }
        }
        ui.same_line();
        {
            let _disabled = self.selected.is_none().then(|| ui.begin_disabled());
            if ui.button("Run selected") {
                self.pending = Some(Run::Selected);
            }
        }
        ui.same_line();
        if ui.button("Open results folder") {
            open_results_folder();
        }
        ui.same_line();
        if ui.button("Reload plugins") {
            self.pending = Some(Run::ReloadPlugins);
        }
        ui.same_line();
        let _ = ui.checkbox("Show log", &mut self.show_log);

        if ui.button("Expand all") {
            self.set_all_open = Some(true);
        }
        ui.same_line();
        if ui.button("Collapse all") {
            self.set_all_open = Some(false);
        }
        ui.same_line();

        // The label is drawn separately, so the focus ring surrounds just the field.
        ui.text("Filter");
        ui.same_line();
        ui.set_next_item_width(-1.0);
        let _ = ui
            .input_text("##filter", &mut self.filter)
            .hint("group::name")
            .build();
        focus_ring(ui);

        let (mut passed, mut failed) = (0_usize, 0_usize);
        for record in self.records.values() {
            if record.status == RecordStatus::Pass {
                passed = passed.saturating_add(1);
            } else {
                failed = failed.saturating_add(1);
            }
        }
        ui.text_colored(PASS, format!("{passed} passed"));
        ui.same_line();
        ui.text_colored(
            if failed == 0 { NOT_RUN } else { FAIL },
            format!("{failed} failed"),
        );
        ui.same_line();
        ui.text_disabled(format!("{} queued", view.queued));
        ui.same_line();
        match (view.running, view.in_progress) {
            (Some(case), _) => {
                ui.text_colored(RUNNING, format!("running {}::{}", case.group, case.name));
            }
            (None, true) => ui.text_colored(RUNNING, "running..."),
            (None, false) if self.records.is_empty() => ui.text_disabled("no results yet"),
            (None, false) => ui.text_disabled("run finished"),
        }
        ui.same_line();
        let [horizontal, vertical] = self.last_wheel;
        ui.text_disabled(format!("last wheel: h {horizontal:+.1}, v {vertical:+.1}"));
        ui.same_line();
        ui.text_disabled(format!(
            "last key: {}",
            self.last_key.as_deref().unwrap_or("none")
        ));
    }

    /// The test tree on the left, the details pane on the right, and the log tail below.
    fn draw_panes(&mut self, ui: &dear_imgui::Ui, view: &ResultsView<'_>) {
        let [width, height] = ui.content_region_avail();
        let tree_width = (width * 0.6).max(200.0);
        // Leave room for the log tail (and the spacing above it) when it's shown.
        let panes_height = if self.show_log {
            (height - LOG_HEIGHT - 8.0).max(100.0)
        } else {
            0.0
        };
        let _ = ui
            .child_window("tests")
            .size([tree_width, panes_height])
            .border(true)
            .build(ui, || self.draw_tree(ui, view));
        ui.same_line();
        let _ = ui
            .child_window("details")
            .size([0.0, panes_height])
            .border(true)
            .build(ui, || self.draw_details(ui, view));
        if self.show_log {
            // A horizontal scrollbar for long lines (and for checking horizontal wheel scrolling).
            let _ = ui
                .child_window("log")
                .size([0.0, 0.0])
                .border(true)
                .flags(dear_imgui::WindowFlags::HORIZONTAL_SCROLLBAR)
                .build(ui, || draw_log(ui));
        }
    }

    fn draw_tree(&mut self, ui: &dear_imgui::Ui, view: &ResultsView<'_>) {
        // Fixed columns sized for their widest content in the current font; the name column takes
        // the rest of the width, and the table clips long names to it.
        let tag_width = ui.calc_text_size("PANIC")[0];
        let duration_width = ui.calc_text_size("0000.00 ms")[0];
        let time_width = ui.calc_text_size("00:00:00")[0];

        // Expand all / Collapse all apply to this frame's headers only.
        let set_all_open = self.set_all_open.take();
        for group in groups(&self.cases) {
            let tests: Vec<Key> = self
                .cases
                .iter()
                .filter(|case| case.group == group)
                .map(|case| (case.group, case.name))
                .filter(|&key| self.matches_filter(key))
                .collect();
            if tests.is_empty() {
                continue;
            }
            let worst = tests
                .iter()
                .map(|&key| self.shown(key, view))
                .max()
                .unwrap_or(Shown::NotRun);
            let passed = tests
                .iter()
                .filter(|&&key| self.shown(key, view) == Shown::Pass)
                .count();
            let label = format!("{group}  ({passed}/{} passed)###{group}", tests.len());
            if let Some(open) = set_all_open {
                ui.set_next_item_open(open);
            }
            let open = {
                let _color = ui.push_style_color(dear_imgui::StyleColor::Text, worst.color());
                ui.collapsing_header(label, dear_imgui::TreeNodeFlags::DEFAULT_OPEN)
            };
            if !open {
                continue;
            }
            let Some(_table) = ui.begin_table_with_flags(
                format!("table##{group}"),
                4,
                dear_imgui::TableFlags::NONE,
            ) else {
                continue;
            };
            // `TableColumnWidth::Fixed` / `Stretch` set each column's sizing.
            let flags = dear_imgui::TableColumnFlags::NONE;
            ui.table_setup_column(
                "status",
                flags,
                Some(dear_imgui::TableColumnWidth::fixed(tag_width)),
            );
            ui.table_setup_column(
                "name",
                flags,
                Some(dear_imgui::TableColumnWidth::stretch(1.0)),
            );
            ui.table_setup_column(
                "duration",
                flags,
                Some(dear_imgui::TableColumnWidth::fixed(duration_width)),
            );
            ui.table_setup_column(
                "last run",
                flags,
                Some(dear_imgui::TableColumnWidth::fixed(time_width)),
            );
            for key in tests {
                let shown = self.shown(key, view);
                ui.table_next_row();
                let _ = ui.table_next_column();
                ui.text_colored(shown.color(), shown.tag());
                let _ = ui.table_next_column();
                // The selectable spans the whole row, so clicking anywhere on it selects the test.
                let label = format!("{}##{}::{}", key.1, key.0, key.1);
                if ui
                    .selectable_config(label)
                    .selected(self.selected == Some(key))
                    .span_all_columns(true)
                    .build()
                {
                    self.selected = Some(key);
                }
                if let Some(record) = self.records.get(&key) {
                    let _ = ui.table_next_column();
                    ui.text_disabled(format_duration(record.duration));
                    let _ = ui.table_next_column();
                    ui.text_disabled(format_time(record.finished));
                }
            }
        }
    }

    fn draw_details(&self, ui: &dear_imgui::Ui, view: &ResultsView<'_>) {
        let Some(key) = self.selected else {
            ui.text_disabled("Select a test to see its details.");
            return;
        };
        let shown = self.shown(key, view);
        ui.text(format!("{}::{}", key.0, key.1));
        ui.text_colored(shown.color(), shown.tag());
        let Some(record) = self.records.get(&key) else {
            ui.text_disabled("Not run yet.");
            return;
        };
        ui.text_disabled(format!(
            "{}, finished {}",
            format_duration(record.duration),
            format_time(record.finished)
        ));
        ui.separator();
        match &record.status {
            RecordStatus::Pass => ui.text_disabled("Passed."),
            RecordStatus::Fail(message) | RecordStatus::Panic(message) => ui.text_wrapped(message),
        }
    }
}

/// The log tail: the latest `[testbench]` lines, scrolled to the bottom unless the user scrolled up.
fn draw_log(ui: &dear_imgui::Ui) {
    let _ = harness::with_log_tail(|lines| {
        for line in lines {
            ui.text_disabled(line);
        }
    });
    if ui.scroll_y() >= ui.scroll_max_y() {
        ui.set_scroll_here_y(1.0);
    }
}

/// Open the result files' folder in the operating system's file browser.
fn open_results_folder() {
    let dir = crate::report::results_dir();
    if let Err(err) = std::fs::create_dir_all(&dir) {
        harness::log_line(&format!(
            "[testbench] could not create {}: {err}\n",
            dir.display()
        ));
        return;
    }
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    match Command::new(program).arg(&dir).spawn() {
        // Wait for it on another thread, so the child process is reaped without blocking X-Plane.
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(err) => harness::log_line(&format!(
            "[testbench] could not open {}: {err}\n",
            dir.display()
        )),
    }
}

/// The groups in `cases`, in first-appearance order.
fn groups(cases: &[TestCase]) -> Vec<&'static str> {
    let mut groups: Vec<&'static str> = Vec::new();
    for case in cases {
        if !groups.contains(&case.group) {
            groups.push(case.group);
        }
    }
    groups
}

fn format_duration(duration: Duration) -> String {
    format!("{:.2} ms", duration.as_secs_f64() * 1000.0)
}

/// A finish time as local `HH:MM:SS`.
fn format_time(time: SystemTime) -> String {
    jiff::Timestamp::try_from(time).map_or_else(
        |_| "?".to_owned(),
        |timestamp| {
            timestamp
                .to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%H:%M:%S")
                .to_string()
        },
    )
}
