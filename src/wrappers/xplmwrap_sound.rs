//! Wrapper for the `XPLMSound` C header: play sounds through X-Plane's FMOD audio system.
//!
//! [`PcmSound`] holds 16-bit PCM samples (load a file with [`PcmSound::from_wav`], or the
//! compressed formats below). Playing
//! it on an [`AudioBus`] returns a [`PlayingSound`], to place it in 3-D, fade it with distance,
//! change its volume or pitch, point it, or stop it. X-Plane starts the sound at the next refresh
//! of its sound system (usually the next frame), so it can be placed first.
//!
//! # Formats
//!
//! | Format | Function | Cargo feature |
//! |---|---|---|
//! | WAV (PCM or float) | [`PcmSound::from_wav`] | always |
//! | MP3 | `PcmSound::from_mp3` | `mp3` |
//! | Ogg Vorbis | `PcmSound::from_ogg` | `ogg` |
//! | FLAC | `PcmSound::from_flac` | `flac` |
//!
//! The compressed formats are decoded with [symphonia](https://crates.io/crates/symphonia), and
//! each feature builds only its own decoder. Every function reads one format only, and gives
//! [`SoundError::BadFormat`] for anything else. A file is decoded whole when it's loaded, so a
//! long music file costs its full size in memory as 16-bit samples (about 10 MB a minute in
//! stereo at 44.1 kHz). Load such files once, at start-up. They need no particular X-Plane
//! version.
//!
//! # Lifetimes
//!
//! X-Plane reads the samples while it plays them, so they're kept alive until X-Plane says the
//! sound is over (its completion callback). Dropping a `PlayingSound` doesn't stop the sound;
//! it's only a handle for controlling it. Once the sound has ended (it finished, was stopped, or
//! X-Plane rebuilt its sound system, e.g. when an aircraft reloads), every call on the handle
//! returns [`SoundError::Finished`] instead of touching a channel that's gone.
//!
//! # Not wrapped
//!
//! `XPLMGetFMODStudio` and `XPLMGetFMODChannelGroup` hand out raw FMOD pointers. They need FMOD's
//! own headers and SDK, which aren't part of the X-Plane SDK, so they aren't in the bindings.
//!
//! Every call here is main thread only.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::Duration;

use xplm_oxide_sys::xplm_sound as xplmsound;

use crate::utils::catch_panic;

#[cfg(any(feature = "mp3", feature = "ogg", feature = "flac"))]
mod compressed;
#[cfg(any(feature = "mp3", feature = "ogg", feature = "flac"))]
use compressed::CompressedFormat;

raw_enum! {
    /// Where a sound plays (`XPLMAudioBus`): the part of the simulated world it belongs to.
    ///
    /// The radio buses (COM1, COM2, pilot, copilot, ground) are in a separate FMOD bank, and may
    /// use a separate output device if the user picked a headset.
    pub enum AudioBus: xplmsound::XPLMAudioBus {
        /// Incoming speech on COM1.
        RadioCom1 = xplmsound::xplm_AudioRadioCom1.cast_signed(),
        /// Incoming speech on COM2.
        RadioCom2 = xplmsound::xplm_AudioRadioCom2.cast_signed(),
        /// The pilot's own speech.
        RadioPilot = xplmsound::xplm_AudioRadioPilot.cast_signed(),
        /// The copilot's own speech.
        RadioCopilot = xplmsound::xplm_AudioRadioCopilot.cast_signed(),
        /// Outside the aircraft: the aircraft's own sounds.
        ExteriorAircraft = xplmsound::xplm_AudioExteriorAircraft.cast_signed(),
        /// Outside the aircraft: the world around it.
        ExteriorEnvironment = xplmsound::xplm_AudioExteriorEnvironment.cast_signed(),
        /// Outside the aircraft, without X-Plane's processing.
        ExteriorUnprocessed = xplmsound::xplm_AudioExteriorUnprocessed.cast_signed(),
        /// Inside the aircraft.
        Interior = xplmsound::xplm_AudioInterior.cast_signed(),
        /// User interface sounds.
        Ui = xplmsound::xplm_AudioUI.cast_signed(),
        /// The ground-crew cable.
        Ground = xplmsound::xplm_AudioGround.cast_signed(),
        /// The master bus. Not normally used directly.
        Master = xplmsound::xplm_Master.cast_signed(),
    }
}

/// What went wrong with a sound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SoundError {
    /// The sound has ended, so its channel is gone.
    Finished,
    /// X-Plane didn't start the sound.
    PlayFailed,
    /// FMOD reported an error (an `FMOD_RESULT` code).
    Fmod(i32),
    /// The samples or file can't be played: the reason says what was found.
    BadFormat(String),
    /// The sound is too long for X-Plane (its size doesn't fit a C `int`).
    TooLong,
}

impl std::fmt::Display for SoundError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Finished => f.write_str("the sound has ended"),
            Self::PlayFailed => f.write_str("X-Plane didn't start the sound"),
            Self::Fmod(code) => write!(f, "FMOD error {code}"),
            Self::BadFormat(reason) => write!(f, "can't play this sound: {reason}"),
            Self::TooLong => f.write_str("the sound is too long for X-Plane"),
        }
    }
}

impl std::error::Error for SoundError {}

/// How a sound ended, as given to [`PcmSound::play_then`]'s closure: `Ok` when it finished or
/// was stopped normally, `Err(SoundError::Fmod(code))` otherwise.
pub type SoundResult = Result<(), SoundError>;

fn fmod_result(code: xplmsound::FMOD_RESULT) -> SoundResult {
    if code == xplmsound::FMOD_OK.cast_signed() {
        Ok(())
    } else {
        Err(SoundError::Fmod(code))
    }
}

// ==============================================================
// Sounds

/// 16-bit PCM samples, ready to play. Cheap to clone and to play many times: the samples are
/// shared, not copied.
///
/// For a sound placed in 3-D, use mono: a stereo sound is already spread between the speakers.
#[derive(Debug, Clone, PartialEq)]
pub struct PcmSound {
    /// Interleaved samples (left, right, left, … for stereo).
    samples: Rc<[i16]>,
    sample_rate_hz: u32,
    channels: u16,
}

impl PcmSound {
    /// Samples (interleaved for stereo) at `sample_rate_hz`, with 1 or 2 `channels`.
    ///
    /// # Errors
    ///
    /// - [`SoundError::BadFormat`] for a rate of 0, a channel count other than 1 or 2, or a
    ///   sample count that isn't a whole number of frames.
    /// - [`SoundError::TooLong`] if the sound's size doesn't fit a C `int`.
    pub fn new(samples: Vec<i16>, sample_rate_hz: u32, channels: u16) -> Result<Self, SoundError> {
        if sample_rate_hz == 0 {
            return Err(SoundError::BadFormat("a sample rate of 0".to_owned()));
        }
        if !(1..=2).contains(&channels) {
            return Err(SoundError::BadFormat(format!("{channels} channels")));
        }
        if !samples.len().is_multiple_of(usize::from(channels)) {
            return Err(SoundError::BadFormat(
                "a sample count that isn't a whole number of frames".to_owned(),
            ));
        }
        let _bytes = byte_len(samples.len())?;
        let _rate = i32::try_from(sample_rate_hz).map_err(|_| SoundError::TooLong)?;
        Ok(Self {
            samples: samples.into(),
            sample_rate_hz,
            channels,
        })
    }

    /// The samples, interleaved.
    #[must_use]
    pub fn samples(&self) -> &[i16] {
        &self.samples
    }

    /// Samples per second, per channel.
    #[must_use]
    pub fn sample_rate_hz(&self) -> u32 {
        self.sample_rate_hz
    }

    /// 1 (mono) or 2 (stereo).
    #[must_use]
    pub fn channels(&self) -> u16 {
        self.channels
    }

    /// How long the sound lasts, played once.
    #[must_use]
    pub fn duration(&self) -> Duration {
        let frames = self
            .samples
            .len()
            .checked_div(usize::from(self.channels))
            .unwrap_or(0);
        let frames = u32::try_from(frames).map_or(f64::from(u32::MAX), f64::from);
        Duration::from_secs_f64(frames / f64::from(self.sample_rate_hz))
    }

    /// Play the sound on `bus` (`XPLMPlayPCMOnBus`), once or `looping` until stopped.
    ///
    /// # Errors
    ///
    /// [`SoundError::PlayFailed`] if X-Plane didn't start it.
    pub fn play(&self, bus: AudioBus, looping: bool) -> Result<PlayingSound, SoundError> {
        self.play_with(bus, looping, None)
    }

    /// As [`play`](Self::play); `on_complete` runs once when the sound ends (it finished, was
    /// stopped, or X-Plane stopped it), with how it ended.
    ///
    /// # Errors
    ///
    /// As for [`play`](Self::play). If X-Plane fails to start it, `on_complete` may still be run
    /// with the FMOD error.
    pub fn play_then(
        &self,
        bus: AudioBus,
        looping: bool,
        on_complete: impl FnOnce(SoundResult) + 'static,
    ) -> Result<PlayingSound, SoundError> {
        self.play_with(bus, looping, Some(Box::new(on_complete)))
    }

    fn play_with(
        &self,
        bus: AudioBus,
        looping: bool,
        on_complete: Option<CompletionCallback>,
    ) -> Result<PlayingSound, SoundError> {
        // Checked in `new`, so these can't fail; kept as errors rather than assumed.
        let size = byte_len(self.samples.len())?;
        let rate = i32::try_from(self.sample_rate_hz).map_err(|_| SoundError::TooLong)?;
        let playing = Rc::new(Cell::new(true));
        let state = Box::new(PlayState {
            _samples: Rc::clone(&self.samples),
            playing: Rc::clone(&playing),
            on_complete,
        });
        let refcon = Box::into_raw(state).cast::<c_void>();

        // SAFETY: the buffer is `size` bytes of 16-bit samples, kept alive by the `Rc` in the
        // state box until the completion callback frees it; X-Plane only reads it (the SDK
        // takes `void *`, hence `cast_mut`). The callback and refcon are the trampoline and that
        // box. Looping and the bus are plain values.
        let channel = unsafe {
            xplmsound::XPLMPlayPCMOnBus(
                self.samples.as_ptr().cast_mut().cast::<c_void>(),
                size,
                xplmsound::FMOD_SOUND_FORMAT_PCM16.cast_signed(),
                rate,
                i32::from(self.channels),
                i32::from(looping),
                bus.as_raw(),
                Some(sound_complete_trampoline),
                refcon,
            )
        };
        // On failure X-Plane may still call the callback (with the FMOD error), which frees the
        // state, so it isn't freed here. If it never does, the box leaks; that's the safe side.
        let channel = NonNull::new(channel).ok_or(SoundError::PlayFailed)?;
        Ok(PlayingSound { channel, playing })
    }

    /// Read a WAV file: 8-, 16-, 24- or 32-bit integer PCM, or 32-bit float, mono or stereo.
    /// Other sample sizes become 16-bit (float samples are clamped to −1…1 first).
    ///
    /// # Errors
    ///
    /// [`SoundError::BadFormat`] for anything else (not a WAV file, compressed audio, more than
    /// two channels, missing chunks), saying what was found; [`SoundError::TooLong`] as for
    /// [`new`](Self::new).
    pub fn from_wav(bytes: &[u8]) -> Result<Self, SoundError> {
        let wav = parse_wav(bytes)?;
        let samples = to_pcm16(&wav);
        Self::new(samples, wav.sample_rate_hz, wav.channels)
    }

    /// Read an MP3 file, mono or stereo. The encoder's added silence at the start and end is
    /// trimmed when the file records it (as LAME and most encoders do), so a sound starts on time.
    ///
    /// Requires the `mp3` Cargo feature.
    ///
    /// # Errors
    ///
    /// [`SoundError::BadFormat`] if the bytes aren't an MP3 file, have more than two channels,
    /// change sample rate partway, or have no audio that decodes; [`SoundError::TooLong`] as for
    /// [`new`](Self::new). Damaged frames are skipped, not reported.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use xplm_oxide::prelude::*;
    ///
    /// // In `plugin_start`: load the sound once, from the plugin's assets folder.
    /// let sound = plugin_folder()
    ///     .and_then(|folder| std::fs::read(folder.join("assets").join("chime.mp3")).ok())
    ///     .map(|bytes| PcmSound::from_mp3(&bytes));
    /// match sound {
    ///     Some(Ok(sound)) => log!("chime: {:.2} s", sound.duration().as_secs_f32()),
    ///     Some(Err(error)) => log!("chime.mp3: {error}"),
    ///     None => log!("chime.mp3 not found"),
    /// }
    /// ```
    #[cfg(feature = "mp3")]
    pub fn from_mp3(bytes: &[u8]) -> Result<Self, SoundError> {
        Self::from_compressed(bytes, CompressedFormat::Mp3)
    }

    /// Read an Ogg Vorbis file, mono or stereo.
    ///
    /// Requires the `ogg` Cargo feature.
    ///
    /// # Errors
    ///
    /// [`SoundError::BadFormat`] if the bytes aren't an Ogg Vorbis file (Opus in Ogg isn't read),
    /// have more than two channels, change sample rate or channel count partway (a chained
    /// stream), or have no audio that decodes; [`SoundError::TooLong`] as for [`new`](Self::new).
    /// Damaged packets are skipped, not reported.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use xplm_oxide::prelude::*;
    ///
    /// # fn load(bytes: &[u8]) -> Result<(), SoundError> {
    /// let wind = PcmSound::from_ogg(bytes)?;
    /// let _playing = wind.play(AudioBus::ExteriorEnvironment, true)?; // loops until stopped
    /// # Ok(())
    /// # }
    /// ```
    #[cfg(feature = "ogg")]
    pub fn from_ogg(bytes: &[u8]) -> Result<Self, SoundError> {
        Self::from_compressed(bytes, CompressedFormat::Ogg)
    }

    /// Read a FLAC file, mono or stereo. FLAC is lossless: the samples are the ones that were
    /// encoded (as 16-bit; other sample sizes are converted).
    ///
    /// Requires the `flac` Cargo feature.
    ///
    /// # Errors
    ///
    /// [`SoundError::BadFormat`] if the bytes aren't a FLAC file, have more than two channels,
    /// or have no audio that decodes; [`SoundError::TooLong`] as for [`new`](Self::new). Damaged
    /// frames are skipped, not reported.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use xplm_oxide::prelude::*;
    ///
    /// # fn load(bytes: &[u8]) -> Result<(), SoundError> {
    /// let click = PcmSound::from_flac(bytes)?;
    /// let _playing = click.play(AudioBus::Interior, false)?;
    /// # Ok(())
    /// # }
    /// ```
    #[cfg(feature = "flac")]
    pub fn from_flac(bytes: &[u8]) -> Result<Self, SoundError> {
        Self::from_compressed(bytes, CompressedFormat::Flac)
    }

    /// Decodes a compressed file of `format` (the shared part of `from_mp3`, `from_ogg` and
    /// `from_flac`).
    #[cfg(any(feature = "mp3", feature = "ogg", feature = "flac"))]
    fn from_compressed(bytes: &[u8], format: CompressedFormat) -> Result<Self, SoundError> {
        let decoded = compressed::decode(bytes, format)?;
        Self::new(decoded.samples, decoded.sample_rate_hz, decoded.channels)
    }
}

/// The size of `samples` 16-bit samples in bytes, as X-Plane takes it.
fn byte_len(samples: usize) -> Result<i32, SoundError> {
    samples
        .checked_mul(size_of::<i16>())
        .and_then(|bytes| i32::try_from(bytes).ok())
        .ok_or(SoundError::TooLong)
}

// ==============================================================
// Playing sounds

/// The closure `play_then` runs when the sound ends.
type CompletionCallback = Box<dyn FnOnce(SoundResult)>;

/// What X-Plane holds as the completion callback's refcon while a sound plays.
struct PlayState {
    /// Keeps the samples alive while X-Plane reads them.
    _samples: Rc<[i16]>,
    /// Shared with the `PlayingSound`; cleared when the sound ends.
    playing: Rc<Cell<bool>>,
    on_complete: Option<CompletionCallback>,
}

/// A sound X-Plane is playing. Dropping it doesn't stop the sound.
///
/// Every method returns [`SoundError::Finished`] once the sound has ended, without calling
/// X-Plane.
#[derive(Debug)]
pub struct PlayingSound {
    /// The FMOD channel, valid while `playing` is set.
    channel: NonNull<c_void>,
    playing: Rc<Cell<bool>>,
}

impl PlayingSound {
    /// Whether X-Plane is still playing it.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.playing.get()
    }

    /// The channel, if the sound is still playing.
    fn channel(&self) -> Result<*mut c_void, SoundError> {
        if self.playing.get() {
            Ok(self.channel.as_ptr())
        } else {
            Err(SoundError::Finished)
        }
    }

    /// Place the sound in 3-D (`XPLMSetAudioPosition`), in local coordinates: `position` in
    /// metres, `velocity` in metres per second (for the Doppler effect).
    ///
    /// # Errors
    ///
    /// [`SoundError::Finished`] once it has ended; [`SoundError::Fmod`] if FMOD refuses.
    pub fn set_position(&self, position: [f32; 3], velocity: [f32; 3]) -> SoundResult {
        let channel = self.channel()?;
        let mut position = fmod_vector(position);
        let mut velocity = fmod_vector(velocity);
        // SAFETY: a live channel (the sound hasn't ended), and two readable vectors.
        fmod_result(unsafe {
            xplmsound::XPLMSetAudioPosition(channel, &raw mut position, &raw mut velocity)
        })
    }

    /// Set the distances, in metres, over which the sound fades (`XPLMSetAudioFadeDistance`):
    /// full volume within `min_m`, fading out towards `max_m`. Makes the sound 3-D.
    ///
    /// # Errors
    ///
    /// As for [`set_position`](Self::set_position).
    pub fn set_fade_distance(&self, min_m: f32, max_m: f32) -> SoundResult {
        let channel = self.channel()?;
        // SAFETY: a live channel; plain numbers.
        fmod_result(unsafe { xplmsound::XPLMSetAudioFadeDistance(channel, min_m, max_m) })
    }

    /// Make a 3-D sound 2-D again (negative fade distances, as the SDK describes).
    ///
    /// # Errors
    ///
    /// As for [`set_position`](Self::set_position).
    pub fn make_2d(&self) -> SoundResult {
        self.set_fade_distance(-1.0, -1.0)
    }

    /// Set the sound's own volume (`XPLMSetAudioVolume`): 0 to 1 is normal, above 1 amplifies.
    /// For fading with distance, use [`set_fade_distance`](Self::set_fade_distance).
    ///
    /// # Errors
    ///
    /// As for [`set_position`](Self::set_position).
    pub fn set_volume(&self, volume: f32) -> SoundResult {
        let channel = self.channel()?;
        // SAFETY: a live channel; a plain number.
        fmod_result(unsafe { xplmsound::XPLMSetAudioVolume(channel, volume) })
    }

    /// Change the sound's pitch (`XPLMSetAudioPitch`), in hertz: its sample rate, so the
    /// sound's own rate is normal pitch and twice that is an octave up.
    ///
    /// # Errors
    ///
    /// As for [`set_position`](Self::set_position).
    pub fn set_pitch(&self, pitch_hz: f32) -> SoundResult {
        let channel = self.channel()?;
        // SAFETY: a live channel; a plain number.
        fmod_result(unsafe { xplmsound::XPLMSetAudioPitch(channel, pitch_hz) })
    }

    /// Make the sound directional (`XPLMSetAudioCone`): full volume within `inside_degrees` of
    /// `orientation` (local coordinates), `outside_volume` beyond `outside_degrees`. Makes the
    /// sound 3-D.
    ///
    /// # Errors
    ///
    /// As for [`set_position`](Self::set_position).
    pub fn set_cone(
        &self,
        inside_degrees: f32,
        outside_degrees: f32,
        outside_volume: f32,
        orientation: [f32; 3],
    ) -> SoundResult {
        let channel = self.channel()?;
        let mut orientation = fmod_vector(orientation);
        // SAFETY: a live channel, and a readable vector.
        fmod_result(unsafe {
            xplmsound::XPLMSetAudioCone(
                channel,
                inside_degrees,
                outside_degrees,
                outside_volume,
                &raw mut orientation,
            )
        })
    }

    /// Stop the sound (`XPLMStopAudio`). Its completion closure, if any, runs.
    ///
    /// # Errors
    ///
    /// [`SoundError::Finished`] if it had already ended; [`SoundError::Fmod`] if FMOD refuses.
    pub fn stop(self) -> SoundResult {
        let channel = self.channel()?;
        // SAFETY: a live channel; after this X-Plane calls the completion callback and the
        // channel is gone, which `playing` records.
        fmod_result(unsafe { xplmsound::XPLMStopAudio(channel) })
    }
}

fn fmod_vector([x, y, z]: [f32; 3]) -> xplmsound::FMOD_VECTOR {
    xplmsound::FMOD_VECTOR { x, y, z }
}

/// The `XPLMPCMComplete_f` X-Plane calls once when a sound ends: marks it ended, runs the
/// closure, and frees the state (and with it this play's hold on the samples).
unsafe extern "C" fn sound_complete_trampoline(
    refcon: *mut c_void,
    status: xplmsound::FMOD_RESULT,
) {
    catch_panic("sound completion callback", (), || {
        if refcon.is_null() {
            return;
        }
        // SAFETY: the refcon is the `PlayState` box from `play_with`, and X-Plane calls this once
        // per sound, so the box is taken back exactly once.
        let state = unsafe { Box::from_raw(refcon.cast::<PlayState>()) };
        state.playing.set(false);
        if let Some(on_complete) = state.on_complete {
            on_complete(fmod_result(status));
        }
    });
}

// ==============================================================
// WAV files

/// The parts of a WAV file the conversion needs.
struct Wav<'a> {
    encoding: SampleEncoding,
    channels: u16,
    sample_rate_hz: u32,
    /// The `data` chunk: the samples, little-endian, interleaved.
    data: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SampleEncoding {
    /// Integer PCM with this many bits per sample (8 is unsigned; the rest are signed).
    Int(u16),
    /// 32-bit IEEE float.
    Float32,
}

/// WAV format tags (`wFormatTag`): PCM, IEEE float, and "extensible" (the real tag is then the
/// first two bytes of the sub-format GUID).
const WAVE_FORMAT_PCM: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

fn read_u16(bytes: &[u8], at: usize) -> Option<u16> {
    let pair = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(pair.try_into().ok()?))
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let quad = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(quad.try_into().ok()?))
}

fn bad(reason: &str) -> SoundError {
    SoundError::BadFormat(reason.to_owned())
}

/// Find the `fmt ` and `data` chunks of a RIFF/WAVE file and read the format.
fn parse_wav(bytes: &[u8]) -> Result<Wav<'_>, SoundError> {
    if bytes.get(0..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err(bad("not a WAV file (no RIFF/WAVE header)"));
    }
    let (mut format, mut data) = (None, None);
    // Chunks follow the 12-byte header: a 4-byte ID, a 4-byte size, the body, padded to even.
    let mut at: usize = 12;
    while let (Some(id), Some(size)) = (
        bytes.get(at..at.saturating_add(4)),
        read_u32(bytes, at.saturating_add(4)),
    ) {
        let size = usize::try_from(size).map_err(|_| bad("a chunk too large"))?;
        let start = at.saturating_add(8);
        let body = bytes
            .get(start..start.saturating_add(size))
            .ok_or_else(|| bad("a chunk runs past the end of the file"))?;
        match id {
            b"fmt " => format = Some(body),
            b"data" => data = Some(body),
            _ => {}
        }
        at = start.saturating_add(size).saturating_add(size % 2);
    }
    let format = format.ok_or_else(|| bad("no fmt chunk"))?;
    let data = data.ok_or_else(|| bad("no data chunk"))?;
    read_format(format, data)
}

/// Read the `fmt ` chunk.
fn read_format<'a>(format: &[u8], data: &'a [u8]) -> Result<Wav<'a>, SoundError> {
    let short = || bad("a fmt chunk too short");
    let mut tag = read_u16(format, 0).ok_or_else(short)?;
    let channels = read_u16(format, 2).ok_or_else(short)?;
    let sample_rate_hz = read_u32(format, 4).ok_or_else(short)?;
    let bits = read_u16(format, 14).ok_or_else(short)?;
    if tag == WAVE_FORMAT_EXTENSIBLE {
        // The sub-format GUID starts at byte 24; its first two bytes are the real format tag.
        tag = read_u16(format, 24).ok_or_else(short)?;
    }
    let encoding = match (tag, bits) {
        (WAVE_FORMAT_PCM, 8 | 16 | 24 | 32) => SampleEncoding::Int(bits),
        (WAVE_FORMAT_IEEE_FLOAT, 32) => SampleEncoding::Float32,
        (WAVE_FORMAT_PCM | WAVE_FORMAT_IEEE_FLOAT, _) => {
            return Err(SoundError::BadFormat(format!("{bits}-bit samples")));
        }
        _ => {
            return Err(SoundError::BadFormat(format!(
                "compressed or unknown audio (format tag {tag:#06x})"
            )));
        }
    };
    Ok(Wav {
        encoding,
        channels,
        sample_rate_hz,
        data,
    })
}

/// The WAV's samples as 16-bit PCM. A trailing partial sample is ignored.
fn to_pcm16(wav: &Wav<'_>) -> Vec<i16> {
    match wav.encoding {
        // 8-bit WAV is unsigned, centred on 128: re-centre, then scale up by 256.
        SampleEncoding::Int(8) => wav
            .data
            .iter()
            .map(|&byte| i16::from_le_bytes([0, byte ^ 0x80]))
            .collect(),
        // Integers of 16 bits or more: keep the top 16 bits, which are the last two bytes of each
        // little-endian sample (for 16-bit, the whole sample).
        SampleEncoding::Int(bits) => {
            let width = usize::from(bits / 8);
            wav.data
                .chunks_exact(width)
                .map(|sample| top_two_bytes(sample).map_or(0, i16::from_le_bytes))
                .collect()
        }
        SampleEncoding::Float32 => wav
            .data
            .chunks_exact(4)
            .map(|quad| {
                // `chunks_exact(4)` gives four bytes, so the conversion can't fail.
                <[u8; 4]>::try_from(quad)
                    .map_or(0, |bytes| float_to_pcm16(f32::from_le_bytes(bytes)))
            })
            .collect(),
    }
}

/// The last two bytes of a sample (its top 16 bits); `None` for a sample shorter than that.
fn top_two_bytes(sample: &[u8]) -> Option<[u8; 2]> {
    sample.get(sample.len().checked_sub(2)?..)?.try_into().ok()
}

/// A float sample (−1 to 1) as 16-bit PCM, clamped.
// Rust has no float-to-integer conversion without `as`; `as` saturates (and maps NaN to 0),
// which is exactly what's wanted after the clamp.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a clamped float sample to i16: `as` saturates"
)]
fn float_to_pcm16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A WAV file with `tag`, `channels`, `rate`, `bits` and `data`.
    fn wav(tag: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut fmt = Vec::new();
        fmt.extend_from_slice(&tag.to_le_bytes());
        fmt.extend_from_slice(&channels.to_le_bytes());
        fmt.extend_from_slice(&rate.to_le_bytes());
        fmt.extend_from_slice(&0_u32.to_le_bytes()); // byte rate: not read
        fmt.extend_from_slice(&0_u16.to_le_bytes()); // block align: not read
        fmt.extend_from_slice(&bits.to_le_bytes());
        let mut out = b"RIFF\0\0\0\0WAVE".to_vec();
        for (id, body) in [(b"fmt ", fmt.as_slice()), (b"data", data)] {
            out.extend_from_slice(id);
            out.extend_from_slice(&u32::try_from(body.len()).unwrap_or(0).to_le_bytes());
            out.extend_from_slice(body);
            if body.len() % 2 == 1 {
                out.push(0);
            }
        }
        out
    }

    fn samples(bytes: &[u8]) -> Result<Vec<i16>, SoundError> {
        PcmSound::from_wav(bytes).map(|sound| sound.samples().to_vec())
    }

    #[test]
    fn wav_16_bit_is_read_as_is() {
        let data: Vec<u8> = [0_i16, 1000, -1000, i16::MAX]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let sound = PcmSound::from_wav(&wav(WAVE_FORMAT_PCM, 2, 22_050, 16, &data));
        assert_eq!(
            sound
                .as_ref()
                .map(|s| (s.samples().to_vec(), s.sample_rate_hz(), s.channels())),
            Ok((vec![0, 1000, -1000, i16::MAX], 22_050, 2))
        );
    }

    #[test]
    fn other_wav_sample_sizes_become_16_bit() {
        // 8-bit unsigned: 128 is silence, 255 nearly full positive, 0 full negative.
        assert_eq!(
            samples(&wav(WAVE_FORMAT_PCM, 1, 8_000, 8, &[128, 255, 0])),
            Ok(vec![0, 32_512, -32_768])
        );
        // 24-bit: the top two bytes.
        assert_eq!(
            samples(&wav(WAVE_FORMAT_PCM, 1, 8_000, 24, &[0xAA, 0x34, 0x12])),
            Ok(vec![0x1234])
        );
        // 32-bit integer: the top two bytes.
        assert_eq!(
            samples(&wav(
                WAVE_FORMAT_PCM,
                1,
                8_000,
                32,
                &[0xAA, 0xBB, 0x00, 0x80]
            )),
            Ok(vec![i16::MIN])
        );
        // 32-bit float, clamped.
        let floats: Vec<u8> = [0.0_f32, 1.0, -2.0, 0.5]
            .iter()
            .flat_map(|f| f.to_le_bytes())
            .collect();
        assert_eq!(
            samples(&wav(WAVE_FORMAT_IEEE_FLOAT, 1, 8_000, 32, &floats)),
            Ok(vec![0, i16::MAX, -i16::MAX, 16_384])
        );
    }

    #[test]
    fn unsupported_wavs_are_refused_with_a_reason() {
        assert!(matches!(
            samples(b"not a wav"),
            Err(SoundError::BadFormat(_))
        ));
        assert_eq!(
            samples(&wav(2, 1, 8_000, 4, &[0, 0])),
            Err(SoundError::BadFormat(
                "compressed or unknown audio (format tag 0x0002)".to_owned()
            ))
        );
        assert_eq!(
            samples(&wav(WAVE_FORMAT_PCM, 1, 8_000, 12, &[0, 0])),
            Err(SoundError::BadFormat("12-bit samples".to_owned()))
        );
        assert_eq!(
            samples(&wav(WAVE_FORMAT_PCM, 3, 8_000, 16, &[0; 6])),
            Err(SoundError::BadFormat("3 channels".to_owned()))
        );
        let truncated = wav(WAVE_FORMAT_PCM, 1, 8_000, 16, &[0; 8]);
        assert!(matches!(
            samples(truncated.get(..truncated.len() - 4).unwrap_or(&[])),
            Err(SoundError::BadFormat(_))
        ));
    }

    /// The files `scripts/make_sounds.py` writes for the examples load as it says they are.
    #[test]
    fn generated_sounds_load() {
        let thud = PcmSound::from_wav(include_bytes!(
            "../../examples/ex17_jumping_giant_assets/thud.wav"
        ));
        let beep = PcmSound::from_wav(include_bytes!(
            "../../examples/ex0_testbench_assets/beep.wav"
        ));
        for (sound, seconds) in [(thud, 0.6), (beep, 0.2)] {
            let sound = sound.unwrap_or_else(|err| panic!("{err}"));
            assert_eq!((sound.sample_rate_hz(), sound.channels()), (44_100, 1));
            assert!((sound.duration().as_secs_f64() - seconds).abs() < 0.001);
            assert_eq!(sound.samples().first(), Some(&0)); // fades in: no click
        }
    }

    #[test]
    fn duration_counts_frames() {
        let stereo = PcmSound::new(vec![0; 44_100 * 2], 44_100, 2);
        assert_eq!(stereo.map(|s| s.duration()), Ok(Duration::from_secs(1)));
        assert!(matches!(
            PcmSound::new(vec![0; 3], 44_100, 2),
            Err(SoundError::BadFormat(_))
        ));
        assert!(matches!(
            PcmSound::new(vec![], 0, 1),
            Err(SoundError::BadFormat(_))
        ));
    }

    #[test]
    fn audio_bus_round_trips() {
        assert_eq!(AudioBus::ALL.len(), 11);
        for &bus in AudioBus::ALL {
            assert_eq!(AudioBus::from_raw(bus.as_raw()), Some(bus));
        }
    }

    #[test]
    fn completion_marks_the_end_runs_the_closure_once_and_frees_the_state() {
        let samples: Rc<[i16]> = vec![0_i16; 4].into();
        let playing = Rc::new(Cell::new(true));
        let ended_with = Rc::new(Cell::new(None));
        let record = Rc::clone(&ended_with);
        let state = Box::new(PlayState {
            _samples: Rc::clone(&samples),
            playing: Rc::clone(&playing),
            on_complete: Some(Box::new(move |result| record.set(Some(result)))),
        });
        // SAFETY: a `PlayState` box, as `play_with` passes, given back once.
        unsafe { sound_complete_trampoline(Box::into_raw(state).cast(), 0) };
        assert!(!playing.get());
        assert_eq!(ended_with.take(), Some(Ok(())));
        // The state (and its hold on the samples) is gone.
        assert_eq!(Rc::strong_count(&samples), 1);
    }

    #[test]
    fn finished_sound_refuses_every_call_before_x_plane_is_called() {
        let sound = PlayingSound {
            channel: NonNull::dangling(),
            playing: Rc::new(Cell::new(false)),
        };
        assert_eq!(sound.set_volume(1.0), Err(SoundError::Finished));
        assert_eq!(sound.set_pitch(1.0), Err(SoundError::Finished));
        assert_eq!(
            sound.set_position([0.0; 3], [0.0; 3]),
            Err(SoundError::Finished)
        );
        assert_eq!(sound.set_fade_distance(1.0, 2.0), Err(SoundError::Finished));
        assert_eq!(sound.make_2d(), Err(SoundError::Finished));
        assert_eq!(
            sound.set_cone(1.0, 2.0, 0.5, [0.0; 3]),
            Err(SoundError::Finished)
        );
        assert!(!sound.is_playing());
        assert_eq!(sound.stop(), Err(SoundError::Finished));
    }
}
