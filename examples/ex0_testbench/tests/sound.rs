//! Tests for `xplmwrap_sound`.
//!
//! They play sounds from the test bench's `assets/` folder (written by `scripts/make_sounds.py`,
//! copied by `cargo xtask install`): `beep.wav`, then the same 440 Hz test tone as MP3, Ogg Vorbis
//! and FLAC (`PcmSound::from_mp3`, `from_ogg`, `from_flac`; the test bench turns on the `mp3`,
//! `ogg` and `flac` features). Each is meant to be heard, one after another; the stopped loop is
//! silent.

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
        mp3_sound_plays_to_the_end async(3),
        ogg_sound_plays_to_the_end async(3),
        flac_sound_plays_to_the_end async(3),
    )
}

/// The beep, read from `<this plugin's folder>/assets/beep.wav`.
fn beep() -> Result<PcmSound, String> {
    load("beep.wav", PcmSound::from_wav)
}

/// Reads `<this plugin's folder>/assets/<file>` and decodes it with `decode`.
fn load(file: &str, decode: fn(&[u8]) -> Result<PcmSound, SoundError>) -> Result<PcmSound, String> {
    let path = plugin_folder()
        .ok_or("X-Plane has no path for this plugin")?
        .join("assets")
        .join(file);
    let bytes = std::fs::read(&path).map_err(|err| {
        format!(
            "{}: {err} (install with `cargo xtask install`, which copies the assets)",
            path.display()
        )
    })?;
    decode(&bytes).map_err(|err| format!("{}: {err}", path.display()))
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
// Audible sounds, played to the end

/// A sound played once, audibly, until its completion callback runs.
struct PlaysToEnd {
    /// What it is, for the progress message ("the beep", "the MP3 tone").
    what: &'static str,
    sound: PlayingSound,
    ending: Rc<RefCell<Ending>>,
}

/// Plays `sound` once on the UI bus, logging a line so whoever runs the test bench knows what
/// they should hear.
fn play_to_end(sound: &PcmSound, what: &'static str) -> Result<Box<dyn AsyncTest>, String> {
    let ending = Rc::new(RefCell::new(Ending::default()));
    log!(
        "[testbench] playing {what} ({:.2} s, {} channel(s), {} Hz) on the UI bus; you should \
         hear it\n",
        sound.duration().as_secs_f32(),
        sound.channels(),
        sound.sample_rate_hz()
    );
    let sound = sound
        .play_then(AudioBus::Ui, false, record_into(&ending))
        .map_err(|err| format!("could not play {what}: {err}"))?;
    Ok(Box::new(PlaysToEnd {
        what,
        sound,
        ending,
    }))
}

impl AsyncTest for PlaysToEnd {
    fn poll(&mut self) -> Poll<TestResult> {
        let ending = self.ending.borrow();
        if ending.calls == 0 {
            return Poll::Pending;
        }
        Poll::Ready(check_ended(&ending, Some(&self.sound)))
    }

    fn progress(&self) -> Option<String> {
        Some(format!("{}'s completion callback hasn't run", self.what))
    }
}

fn beep_plays_and_completes() -> Result<Box<dyn AsyncTest>, String> {
    play_to_end(&beep()?, "the beep")
}

/// The test tones (`scripts/make_sounds.py`): 0.25 s at 44.1 kHz, so 11,025 frames. They decode
/// to exactly that in the unit tests; this allows 5 ms either way for a differently built decoder.
const TONE_SECONDS: f32 = 0.25;
const TONE_TOLERANCE_SECONDS: f32 = 0.005;

/// Loads a test tone and checks it decoded as made: 44.1 kHz, `channels`, 0.25 s.
fn tone(
    file: &str,
    decode: fn(&[u8]) -> Result<PcmSound, SoundError>,
    channels: u16,
) -> Result<PcmSound, String> {
    let sound = load(file, decode)?;
    let seconds = sound.duration().as_secs_f32();
    if sound.sample_rate_hz() != 44_100
        || sound.channels() != channels
        || (seconds - TONE_SECONDS).abs() > TONE_TOLERANCE_SECONDS
    {
        return Err(format!(
            "{file} decoded as {} Hz, {} channel(s), {seconds:.3} s; expected 44100 Hz, \
             {channels} channel(s), {TONE_SECONDS} s",
            sound.sample_rate_hz(),
            sound.channels()
        ));
    }
    Ok(sound)
}

fn mp3_sound_plays_to_the_end() -> Result<Box<dyn AsyncTest>, String> {
    play_to_end(
        &tone("tone_mono.mp3", PcmSound::from_mp3, 1)?,
        "the MP3 tone",
    )
}

fn ogg_sound_plays_to_the_end() -> Result<Box<dyn AsyncTest>, String> {
    play_to_end(
        &tone("tone_stereo.ogg", PcmSound::from_ogg, 2)?,
        "the Ogg Vorbis tone (440 Hz left, 660 Hz right)",
    )
}

fn flac_sound_plays_to_the_end() -> Result<Box<dyn AsyncTest>, String> {
    play_to_end(
        &tone("tone_mono.flac", PcmSound::from_flac, 1)?,
        "the FLAC tone",
    )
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
