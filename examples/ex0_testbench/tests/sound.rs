//! Tests for `xplmwrap_sound`.
//!
//! They play `beep.wav` from the test bench's `assets/` folder (written by
//! `scripts/make_sounds.py`, copied by `install_plugin.py`). The first is meant to be heard; the
//! second plays it silently.

use std::cell::RefCell;
use std::rc::Rc;
use std::task::Poll;

use xplm_oxide::prelude::*;

use super::cases;
use crate::harness::{AsyncTest, TestCase, TestResult};

pub fn cases() -> Vec<TestCase> {
    cases!("sound":
        beep_plays_and_completes async(3),
        stopped_sound_completes async(3),
    )
}

/// The beep, read from `<this plugin's folder>/assets/beep.wav`.
fn beep() -> Result<PcmSound, String> {
    let plugin = plugin_path(get_plugin_id()).ok_or("X-Plane has no path for this plugin")?;
    // The plugin is `<folder>/<platform>/ex0_testbench.xpl`, and its assets are in `<folder>/assets`.
    let folder = plugin
        .parent()
        .and_then(|platform| platform.parent())
        .map(|folder| folder.join("assets").join("beep.wav"))
        .ok_or_else(|| format!("can't find the plugin folder from {}", plugin.display()))?;
    let bytes = std::fs::read(&folder).map_err(|err| {
        format!(
            "{}: {err} (install with scripts/install_plugin.py, which copies the assets)",
            folder.display()
        )
    })?;
    PcmSound::from_wav(&bytes).map_err(|err| format!("{}: {err}", folder.display()))
}

/// How a sound ended, and how many times the completion closure ran.
#[derive(Default)]
struct Ending {
    calls: u32,
    result: Option<SoundResult>,
}

/// A completion closure that records into `ending`.
fn record_into(ending: &Rc<RefCell<Ending>>) -> impl FnOnce(SoundResult) + 'static {
    let ending = Rc::clone(ending);
    move |result| {
        let mut ending = ending.borrow_mut();
        ending.calls = ending.calls.saturating_add(1);
        ending.result = Some(result);
    }
}

/// Once the sound has ended: it ended once, normally, and its handle refuses further calls.
fn check_ended(ending: &Ending, sound: Option<&PlayingSound>) -> TestResult {
    check_eq!(ending.calls, 1);
    check_eq!(ending.result, Some(Ok(())));
    if let Some(sound) = sound {
        check!(!sound.is_playing(), "the sound still reports playing");
        check_eq!(sound.set_volume(0.5), Err(SoundError::Finished));
    }
    Ok(())
}

// ----------------------------------------------------------------------------
// An audible beep, played to the end

struct Beep {
    sound: PlayingSound,
    ending: Rc<RefCell<Ending>>,
}

fn beep_plays_and_completes() -> Result<Box<dyn AsyncTest>, String> {
    let beep = beep()?;
    let ending = Rc::new(RefCell::new(Ending::default()));
    log!("[testbench] playing a short beep on the UI bus; you should hear it\n");
    let sound = beep
        .play_then(AudioBus::Ui, false, record_into(&ending))
        .map_err(|err| format!("could not play the beep: {err}"))?;
    Ok(Box::new(Beep { sound, ending }))
}

impl AsyncTest for Beep {
    fn poll(&mut self) -> Poll<TestResult> {
        let ending = self.ending.borrow();
        if ending.calls == 0 {
            return Poll::Pending;
        }
        Poll::Ready(check_ended(&ending, Some(&self.sound)))
    }

    fn progress(&self) -> Option<String> {
        Some("the beep's completion callback hasn't run".to_owned())
    }
}

// ----------------------------------------------------------------------------
// A silent loop, stopped

/// Plays the beep looping at volume 0, stops it on the next tick, and waits for the callback.
struct StoppedLoop {
    sound: Option<PlayingSound>,
    ending: Rc<RefCell<Ending>>,
}

fn stopped_sound_completes() -> Result<Box<dyn AsyncTest>, String> {
    let beep = beep()?;
    let ending = Rc::new(RefCell::new(Ending::default()));
    let sound = beep
        .play_then(AudioBus::Ui, true, record_into(&ending))
        .map_err(|err| format!("could not play the loop: {err}"))?;
    sound
        .set_volume(0.0)
        .map_err(|err| format!("could not silence the loop: {err}"))?;
    Ok(Box::new(StoppedLoop {
        sound: Some(sound),
        ending,
    }))
}

impl AsyncTest for StoppedLoop {
    fn poll(&mut self) -> Poll<TestResult> {
        if let Some(sound) = self.sound.take() {
            // A loop never ends by itself: stopping it is the only way the callback runs.
            if let Err(err) = sound.stop() {
                return Poll::Ready(Err(format!("could not stop the loop: {err}")));
            }
        }
        let ending = self.ending.borrow();
        if ending.calls == 0 {
            return Poll::Pending;
        }
        Poll::Ready(check_ended(&ending, None))
    }

    fn progress(&self) -> Option<String> {
        Some("the stopped loop's completion callback hasn't run".to_owned())
    }
}
