//! Tests for `xplm_oxide::imgui` (the `imgui` feature).

use std::cell::Cell;
use std::rc::Rc;
use std::task::Poll;

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("imgui":
        imgui_frame_renders async(3),
        imgui_missing_font_is_an_error,
    )
}

/// How many frames to wait for: the first frames create the font atlas texture, later ones only
/// draw, so a few frames exercise both paths.
const FRAMES: u32 = 5;

/// Shows a small `ImguiWindow` (with X-Plane's font, filling the window) and waits for it to draw a
/// few frames without errors.
struct FrameRenders {
    window: ImguiWindow,
    /// How many times the UI closure ran.
    frames: Rc<Cell<u32>>,
}

fn imgui_frame_renders() -> Result<Box<dyn AsyncTest>, String> {
    let screen = get_screen_bounds_global();
    let left = screen.left.saturating_add(100);
    let top = screen.top.saturating_sub(100);
    let options = WindowOptions {
        decoration: WindowDecoration::None,
        ..WindowOptions::new(
            "xplm-oxide ImGui test",
            Rect::new(left, top, left.saturating_add(240), top.saturating_sub(120)),
        )
    };

    let frames = Rc::new(Cell::new(0_u32));
    let ui_frames = Rc::clone(&frames);
    let config = ImguiConfig::new().xplane_font(14.0);
    let window = check_ok!(ImguiWindow::create_with(&options, config, move |ui| {
        ui_frames.set(ui_frames.get().saturating_add(1));
        ui.text("xplm-oxide ImGui test");
        let _ = ui.button("A button");
    }));
    Ok(Box::new(FrameRenders { window, frames }))
}

impl AsyncTest for FrameRenders {
    fn poll(&mut self) -> Poll<TestResult> {
        if let Some(err) = self.window.frame_error() {
            return Poll::Ready(Err(format!("a frame failed: {err}")));
        }
        if self.frames.get() < FRAMES {
            return Poll::Pending;
        }
        Poll::Ready(Ok(()))
    }

    fn progress(&self) -> Option<String> {
        Some(format!("{} of {FRAMES} frames drawn", self.frames.get()))
    }
}

fn imgui_missing_font_is_an_error() -> TestResult {
    let options = WindowOptions {
        visible: false,
        ..WindowOptions::new("xplm-oxide ImGui font test", Rect::new(0, 100, 100, 0))
    };
    let config = ImguiConfig::new().font("/xplm-oxide/no-such-font.ttf", 14.0);
    let result = ImguiWindow::create_with(&options, config, |_| {});
    check!(
        matches!(result, Err(ImguiError::Setup(_))),
        "a missing font didn't give a setup error"
    );
    Ok(())
}
