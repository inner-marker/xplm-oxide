//! Decoding compressed audio (MP3, Ogg Vorbis, FLAC) into 16-bit samples for [`PcmSound`], with
//! symphonia. Each format is behind its own Cargo feature (`mp3`, `ogg`, `flac`).
//!
//! Each call reads one format only: the reader and decoder come from a probe and a codec registry
//! with just that format in them, not symphonia's global ones (which hold every format turned on
//! anywhere in the build). So `from_mp3` refuses a FLAC file even when both features are on.
//!
//! The whole file is decoded at once, as [`PcmSound::from_wav`] reads a whole WAV file.
//!
//! [`PcmSound`]: super::PcmSound
//! [`PcmSound::from_wav`]: super::PcmSound::from_wav

use std::io::Cursor;

use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::{Hint, Probe};
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;

use super::SoundError;

/// A compressed audio format `PcmSound` can read; one variant per Cargo feature turned on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CompressedFormat {
    /// MPEG audio layer 3 (feature `mp3`).
    #[cfg(feature = "mp3")]
    Mp3,
    /// Vorbis in an Ogg container (feature `ogg`).
    #[cfg(feature = "ogg")]
    Ogg,
    /// FLAC (feature `flac`).
    #[cfg(feature = "flac")]
    Flac,
}

impl CompressedFormat {
    /// The format's name, for error messages.
    fn name(self) -> &'static str {
        match self {
            #[cfg(feature = "mp3")]
            Self::Mp3 => "MP3",
            #[cfg(feature = "ogg")]
            Self::Ogg => "Ogg Vorbis",
            #[cfg(feature = "flac")]
            Self::Flac => "FLAC",
        }
    }

    /// A probe that recognises this format's container only.
    //
    // Every arm is a block ending in `;`: with one feature on, the match is the last statement,
    // and Clippy wants the `;` there.
    fn probe(self) -> Probe {
        let mut probe = Probe::new();
        match self {
            #[cfg(feature = "mp3")]
            Self::Mp3 => {
                probe.register_format::<symphonia::default::formats::MpaReader<'_>>();
            }
            #[cfg(feature = "ogg")]
            Self::Ogg => {
                probe.register_format::<symphonia::default::formats::OggReader<'_>>();
            }
            #[cfg(feature = "flac")]
            Self::Flac => {
                probe.register_format::<symphonia::default::formats::FlacReader<'_>>();
            }
        }
        probe
    }

    /// A codec registry with this format's decoder only.
    fn codecs(self) -> CodecRegistry {
        let mut codecs = CodecRegistry::new();
        match self {
            #[cfg(feature = "mp3")]
            Self::Mp3 => {
                codecs.register_audio_decoder::<symphonia::default::codecs::MpaDecoder>();
            }
            #[cfg(feature = "ogg")]
            Self::Ogg => {
                codecs.register_audio_decoder::<symphonia::default::codecs::VorbisDecoder>();
            }
            #[cfg(feature = "flac")]
            Self::Flac => {
                codecs.register_audio_decoder::<symphonia::default::codecs::FlacDecoder>();
            }
        }
        codecs
    }
}

/// A whole file's samples, interleaved, ready for [`PcmSound::new`](super::PcmSound::new).
#[derive(Debug)]
pub(super) struct Decoded {
    pub samples: Vec<i16>,
    pub sample_rate_hz: u32,
    pub channels: u16,
}

/// Decodes all of `bytes`, which must be a `format` file with mono or stereo audio.
///
/// Packets the decoder reports as damaged are skipped, as symphonia's own player does: a glitch
/// is better than no sound. (They aren't logged: this runs in unit tests too, outside X-Plane.)
///
/// # Errors
///
/// [`SoundError::BadFormat`] if the bytes aren't that format, have no audio track, have more
/// than two channels, change their sample rate or channel count partway (a chained Ogg stream),
/// or have no packet that decodes. The message says which, with symphonia's reason.
pub(super) fn decode(bytes: &[u8], format: CompressedFormat) -> Result<Decoded, SoundError> {
    let mut reader = open(bytes, format)?;
    let (track_id, params) = audio_track(reader.as_ref(), format)?;
    let mut decoder = format
        .codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|error| symphonia_error(format, "can't decode", &error))?;
    decode_packets(reader.as_mut(), decoder.as_mut(), track_id, format)
}

/// Opens `bytes` as a `format` file, without copying them.
fn open(bytes: &[u8], format: CompressedFormat) -> Result<Box<dyn FormatReader + '_>, SoundError> {
    let source = MediaSourceStream::new(
        Box::new(Cursor::new(bytes)),
        MediaSourceStreamOptions::default(),
    );
    format
        .probe()
        .probe(
            &Hint::new(),
            source,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|error| symphonia_error(format, "not a readable", &error))
}

/// The file's audio track: its ID (to pick its packets) and its codec parameters.
fn audio_track(
    reader: &dyn FormatReader,
    format: CompressedFormat,
) -> Result<(u32, AudioCodecParameters), SoundError> {
    let track = reader
        .default_track(TrackType::Audio)
        .ok_or_else(|| bad(format, "has no audio track"))?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or_else(|| bad(format, "has no audio codec parameters"))?;
    Ok((track.id, params.clone()))
}

/// Reads and decodes every packet of track `track_id`, appending the samples as interleaved
/// 16-bit integers (symphonia converts from the decoder's sample format).
fn decode_packets(
    reader: &mut dyn FormatReader,
    decoder: &mut dyn AudioDecoder,
    track_id: u32,
    format: CompressedFormat,
) -> Result<Decoded, SoundError> {
    let mut samples = Vec::new();
    // Each packet's samples; `copy_to_vec_interleaved` resizes it, so it's reused, not grown.
    let mut packet_samples: Vec<i16> = Vec::new();
    // The sample rate and channel count of the first decoded packet; later ones must match.
    let mut layout: Option<(u32, u16)> = None;

    loop {
        let packet = match reader.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(error) => return Err(symphonia_error(format, "can't read", &error)),
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buffer) => {
                let spec = buffer.spec();
                let this = (spec.rate(), channel_count(spec.channels().count(), format)?);
                check_layout(&mut layout, this, format)?;
                buffer.copy_to_vec_interleaved(&mut packet_samples);
                samples.extend_from_slice(&packet_samples);
            }
            // A damaged packet: skip it (see `decode`).
            Err(SymphoniaError::DecodeError(_) | SymphoniaError::IoError(_)) => {}
            Err(error) => return Err(symphonia_error(format, "can't decode", &error)),
        }
    }

    let (sample_rate_hz, channels) =
        layout.ok_or_else(|| bad(format, "has no audio that could be decoded"))?;
    Ok(Decoded {
        samples,
        sample_rate_hz,
        channels,
    })
}

/// The channel count as `PcmSound` takes it: 1 or 2.
fn channel_count(count: usize, format: CompressedFormat) -> Result<u16, SoundError> {
    u16::try_from(count)
        .ok()
        .filter(|channels| (1..=2).contains(channels))
        .ok_or_else(|| {
            bad(
                format,
                &format!("has {count} channels (mono or stereo only)"),
            )
        })
}

/// Records the first packet's sample rate and channel count in `layout`, or checks a later
/// packet's against it.
fn check_layout(
    layout: &mut Option<(u32, u16)>,
    this: (u32, u16),
    format: CompressedFormat,
) -> Result<(), SoundError> {
    match *layout {
        None => {
            *layout = Some(this);
            Ok(())
        }
        Some(first) if first == this => Ok(()),
        Some((rate, channels)) => Err(bad(
            format,
            &format!(
                "changes from {rate} Hz, {channels} channel(s) to {} Hz, {} channel(s) partway",
                this.0, this.1
            ),
        )),
    }
}

/// A `BadFormat` error: "MP3 file <what>".
fn bad(format: CompressedFormat, what: &str) -> SoundError {
    SoundError::BadFormat(format!("{} file {what}", format.name()))
}

/// A `BadFormat` error from one of symphonia's: "<doing> MP3 file (<symphonia's reason>)".
fn symphonia_error(format: CompressedFormat, doing: &str, error: &SymphoniaError) -> SoundError {
    SoundError::BadFormat(format!("{doing} {} file ({error})", format.name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The test tones (made by `scripts/make_sounds.py`): 0.25 s at 44.1 kHz.
    const TONE_FRAMES: usize = 11_025;
    #[cfg(any(feature = "mp3", feature = "ogg"))]
    /// How far a lossy format's length may be from the tone's: 5 ms at 44.1 kHz. Encoder delay
    /// and padding should be trimmed exactly, so this only allows for a codec's frame rounding.
    const LENGTH_TOLERANCE_FRAMES: usize = 220;

    #[cfg(feature = "mp3")]
    const MONO_MP3: &[u8] = include_bytes!("../../../tests/fixtures/sound/tone_mono.mp3");
    #[cfg(feature = "ogg")]
    const STEREO_OGG: &[u8] = include_bytes!("../../../tests/fixtures/sound/tone_stereo.ogg");
    #[cfg(any(feature = "mp3", feature = "flac"))]
    const MONO_FLAC: &[u8] = include_bytes!("../../../tests/fixtures/sound/tone_mono.flac");
    #[cfg(feature = "flac")]
    const SIX_CHANNEL_FLAC: &[u8] = include_bytes!("../../../tests/fixtures/sound/tone_6ch.flac");

    /// Frames (samples per channel) in `decoded`.
    fn frames(decoded: &Decoded) -> usize {
        decoded
            .samples
            .len()
            .checked_div(usize::from(decoded.channels))
            .unwrap_or(0)
    }

    #[cfg(any(feature = "mp3", feature = "ogg"))]
    /// The loudest sample, as a magnitude.
    fn peak(samples: impl Iterator<Item = i16>) -> u16 {
        samples.map(i16::unsigned_abs).max().unwrap_or(0)
    }

    #[cfg(feature = "ogg")]
    /// How often a channel's samples change sign: about twice its pitch times its length.
    fn sign_changes(samples: impl Iterator<Item = i16>) -> usize {
        let samples: Vec<i16> = samples.collect();
        samples
            .windows(2)
            .filter(|pair| (pair[0] < 0) != (pair[1] < 0))
            .count()
    }

    #[cfg(any(feature = "mp3", feature = "ogg"))]
    fn assert_tone_length(decoded: &Decoded) {
        let length = frames(decoded);
        assert!(
            length.abs_diff(TONE_FRAMES) <= LENGTH_TOLERANCE_FRAMES,
            "{length} frames, expected about {TONE_FRAMES}"
        );
    }

    fn assert_bad_format(result: Result<Decoded, SoundError>, expected: &str) {
        match result {
            Err(SoundError::BadFormat(reason)) => {
                assert!(
                    reason.contains(expected),
                    "{reason:?} doesn't mention {expected:?}"
                );
            }
            other => panic!("expected BadFormat mentioning {expected:?}, got {other:?}"),
        }
    }

    #[cfg(feature = "mp3")]
    #[test]
    fn mp3_tone_decodes_to_mono_samples() {
        let decoded = decode(MONO_MP3, CompressedFormat::Mp3).unwrap();
        assert_eq!((decoded.sample_rate_hz, decoded.channels), (44_100, 1));
        assert_tone_length(&decoded);
        assert!(peak(decoded.samples.iter().copied()) > 10_000);
    }

    #[cfg(feature = "ogg")]
    #[test]
    fn ogg_tone_decodes_to_stereo_samples() {
        let decoded = decode(STEREO_OGG, CompressedFormat::Ogg).unwrap();
        assert_eq!((decoded.sample_rate_hz, decoded.channels), (44_100, 2));
        assert_tone_length(&decoded);
        // Left is 440 Hz and right 660 Hz, so the right channel changes sign more often. This
        // catches swapped or merged channels.
        let left = sign_changes(decoded.samples.iter().step_by(2).copied());
        let right = sign_changes(decoded.samples.iter().skip(1).step_by(2).copied());
        assert!(left < right, "left {left} sign changes, right {right}");
        assert!(peak(decoded.samples.iter().copied()) > 10_000);
    }

    #[cfg(feature = "flac")]
    #[test]
    fn flac_tone_decodes_to_mono_samples() {
        let decoded = decode(MONO_FLAC, CompressedFormat::Flac).unwrap();
        assert_eq!((decoded.sample_rate_hz, decoded.channels), (44_100, 1));
        assert_eq!(frames(&decoded), TONE_FRAMES);
    }

    #[cfg(feature = "flac")]
    #[test]
    fn flac_is_lossless_against_the_wav_it_came_from() {
        let wav = super::super::PcmSound::from_wav(include_bytes!(
            "../../../tests/fixtures/sound/tone_mono.wav"
        ))
        .unwrap();
        let decoded = decode(MONO_FLAC, CompressedFormat::Flac).unwrap();
        assert_eq!(decoded.samples.as_slice(), wav.samples());
    }

    #[cfg(feature = "flac")]
    #[test]
    fn six_channel_flac_is_refused() {
        assert_bad_format(
            decode(SIX_CHANNEL_FLAC, CompressedFormat::Flac),
            "has 6 channels",
        );
    }

    #[cfg(feature = "mp3")]
    #[test]
    fn from_mp3_refuses_a_flac_file() {
        assert_bad_format(decode(MONO_FLAC, CompressedFormat::Mp3), "MP3");
    }

    #[cfg(feature = "ogg")]
    #[test]
    fn from_ogg_refuses_a_wav_file() {
        let wav = include_bytes!("../../../tests/fixtures/sound/tone_stereo.wav");
        assert_bad_format(decode(wav, CompressedFormat::Ogg), "Ogg Vorbis");
    }

    #[cfg(all(feature = "ogg", feature = "mp3"))]
    #[test]
    fn from_ogg_refuses_an_mp3_file() {
        assert_bad_format(decode(MONO_MP3, CompressedFormat::Ogg), "Ogg Vorbis");
    }

    #[cfg(all(feature = "flac", feature = "ogg"))]
    #[test]
    fn from_flac_refuses_an_ogg_file() {
        assert_bad_format(decode(STEREO_OGG, CompressedFormat::Flac), "FLAC");
    }

    #[cfg(feature = "flac")]
    #[test]
    fn truncated_file_is_bad_format() {
        let half = MONO_FLAC.get(..MONO_FLAC.len() / 2).unwrap();
        assert_bad_format(decode(half, CompressedFormat::Flac), "FLAC");
    }

    #[cfg(feature = "flac")]
    #[test]
    fn empty_bytes_are_bad_format() {
        assert_bad_format(
            decode(&[], CompressedFormat::Flac),
            "not a readable FLAC file",
        );
    }
}
