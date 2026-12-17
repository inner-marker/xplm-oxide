# Compressed audio for `PcmSound`

Load MP3, Ogg Vorbis and FLAC files into a `PcmSound`, next to `PcmSound::from_wav`, each behind its own Cargo feature. Decoding uses [symphonia](https://crates.io/crates/symphonia) 0.6.1. TODO item: "Compressed audio formats for `PcmSound`" (first noted in [plan 16](archive/16-sound.md)).

**Status: approved 2026-12-16; chunks 1 and 2 done.**

| Chunk | Status |
|---|---|
| 1. Dependency, features and test files | Done 2026-12-16: `symphonia` 0.6.1 (optional, default features off) and the `mp3`, `ogg` and `flac` features; MPL-2.0 allowed in `deny.toml`. New in `Cargo.lock`: the symphonia crates (MPL-2.0), and `bytemuck`, `lazy_static`, `num-complex` and `regex-lite` (all MIT or Apache-2.0); `cargo deny check` passes. The test tones come from `scripts/make_sounds.py` (extended rather than a second script; `thud.wav` and `beep.wav` come out unchanged). `tests/fixtures/sound/` has `tone_mono.wav`, `tone_stereo.wav` (440/660 Hz), `tone_mono.flac` and `tone_6ch.flac` (afconvert). `tone_mono.mp3` (libmp3lame, 64 kbit/s) and `tone_stereo.ogg` came from ffmpeg 9.1 (Homebrew). Homebrew's ffmpeg has no libvorbis, so the Ogg uses ffmpeg's own Vorbis encoder (`-strict experimental`, stereo only); the script says so, and prints an encoder's error instead of a traceback. `ffprobe`: all four are 44.1 kHz, 0.25 s, with the right codec and channel count. The fixtures aren't packaged. All AGENTS.md checks pass, plus clippy with each new feature on its own. |
| 2. `from_mp3`, `from_ogg`, `from_flac` | Done 2026-12-16: the decoder is a private child module, `src/wrappers/xplmwrap_sound/compressed.rs` (as `xplmwrap_planes/` does), with a local probe and codec registry per format; the three functions call one shared `from_compressed`. Module docs have a "Formats" table and the memory note. 11 unit tests: decoding each format (all three tones come out at exactly 11,025 frames, so MP3 and Ogg padding is trimmed exactly), FLAC equal to its WAV sample for sample, the Ogg channels not swapped, 6 channels refused, wrong formats refused (`from_ogg` also refuses a WAV), a truncated FLAC ("can't read FLAC file (unexpected end of file)") and empty bytes. Clippy and tests pass with each feature alone, with SDK levels off plus `flac`, and plus `mp3,ogg`. |
| 3. Test bench, example, docs; in-sim checklist | Not started |

## Decisions (2026-12-16)

1. **Decoder:** symphonia 0.6.1 (pure Rust, `#![forbid(unsafe_code)]`), with `default-features = false`, so only the decoders asked for are built.
   - It's **MPL-2.0**, so MPL-2.0 is added to `deny.toml`'s allowed licences.
   - MPL-2.0 is file-level copyleft. A closed-source plugin may use it, as long as any changes to symphonia's own files are published; we don't change them.
   - The alternatives (lewton, claxon, nanomp3) were turned down: two are unmaintained since 2020/21, and they're three different APIs.
2. **API:** one function per format, next to `from_wav`:
   - `PcmSound::from_mp3(bytes: &[u8]) -> Result<PcmSound, SoundError>`
   - `PcmSound::from_ogg(bytes: &[u8]) -> Result<PcmSound, SoundError>`
   - `PcmSound::from_flac(bytes: &[u8]) -> Result<PcmSound, SoundError>`

   There's no automatic detection. Each function reads only its own format; anything else is `SoundError::BadFormat`.
3. **Features:** `mp3`, `ogg` and `flac`, off by default, with no umbrella feature (one can be added later without breaking anything). Each turns on only the symphonia parts it needs:

   | Feature | symphonia features |
   |---|---|
   | `mp3` | `mp3` (the MPEG audio reader and decoder) |
   | `ogg` | `ogg` (the container) and `vorbis` (the codec) |
   | `flac` | `flac` (the FLAC reader and decoder) |

## How decoding works (symphonia 0.6.1, checked in its source)

This was read from the 0.6.1 source, not from memory: the API changed a lot from 0.5.

1. **Read the file:** the bytes are wrapped in a `MediaSourceStream` over an `io::Cursor<&[u8]>`. `Cursor` implements `MediaSource`, so nothing is copied.
2. **One format only:** the reader comes from a local `Probe` with only that format registered (`register_format::<MpaReader>()`, `OggReader` or `FlacReader`). We don't use symphonia's global `default::get_probe()`, which registers every format turned on anywhere in the build. That way `from_mp3` refuses a FLAC file even when both features are on.
3. **The track and decoder:** take `default_track(TrackType::Audio)`, and make the decoder from a local `CodecRegistry` with only that codec registered (`make_audio_decoder`).
4. **The samples:** loop on `next_packet()` until it returns `Ok(None)`. Decode each packet, and append its samples as interleaved `i16` with `copy_to_vec_interleaved` (symphonia converts the sample format).
   - A packet that fails to decode (`Error::DecodeError`) is skipped, as symphonia's own player does, and counted. If no packet decodes at all, the file is `BadFormat`.
5. **What `PcmSound` can hold:** mono or stereo, at the file's sample rate (X-Plane resamples). More channels, or a sample rate or channel count that changes partway (a chained Ogg stream), is `BadFormat`, naming what was found (e.g. "6 channels").
6. **Errors:** symphonia's errors become `SoundError::BadFormat` with symphonia's message, so `SoundError`'s variants don't change. No panics: symphonia returns `Result` throughout, and our code uses checked conversions only.

The shared steps live in one private helper, so each `from_*` function only says which reader and decoder to use. Each one's docs name its feature and give an example (`no_run`).

## Chunk 1: dependency, features and test files

- **`Cargo.toml`:**
  - Add `symphonia = { version = "0.6.1", default-features = false, optional = true }`.
  - Add the three features, e.g. `mp3 = ["dep:symphonia", "symphonia/mp3"]`.
  - Add a comment saying why it's optional and why MPL-2.0 is acceptable.
- **`deny.toml`:** allow MPL-2.0, with a comment naming symphonia. Then `cargo deny check`, and look through the new dependency tree for anything else new.
- **CI and docs.rs:** check that `--all-features` (clippy, tests, docs.rs's `all-features = true`) builds the decoders. Nothing needs to change if it does.
- **Test files** in `tests/fixtures/sound/`. They're used only by unit tests and not packaged, since the root crate's `include` list only takes `src/**/*.rs`.
  - Each is a short tone made by us, so there's no licence question: 0.25 s, 440 Hz, about 2–10 KB each.
  - Files: `tone_mono.mp3`, `tone_stereo.ogg`, `tone_mono.flac`, plus a 6-channel FLAC to check it's refused.
  - **Making them:** a script, `scripts/make_sound_fixtures.py`, writes the tone as a WAV (Python standard library only), then calls the encoders.
    - **FLAC:** `afconvert`, which is already on the Mac.
    - **MP3 and Ogg:** this Mac has no encoder. You'd install one (`brew install ffmpeg`; the script uses it if it's on the `PATH`) or export the WAV from an audio editor.
    - The files are committed, so this is only done once.

## Chunk 2: `from_mp3`, `from_ogg`, `from_flac`

- The private decoding helper and the three functions in `src/wrappers/xplmwrap_sound.rs`, each gated with `#[cfg(feature = "…")]`.
  - Gated imports get their own gated `use`.
  - Docs that are always built name the functions in backticks, not as links.
- Module docs: a "Formats" section listing WAV (always) and the three features.
- **Unit tests,** pure Rust with no X-Plane needed. Each has the same `cfg` as its feature:
  - `mp3_tone_decodes_to_mono_samples`
  - `ogg_tone_decodes_to_stereo_samples`
  - `flac_tone_decodes_to_mono_samples`

  Each checks the sample rate, the channel count, a duration within a few milliseconds of 0.25 s (MP3 adds encoder padding, which symphonia's gapless support should trim), and that the samples aren't silent.
- **Wrong format, bad files and the channel limit:**
  - `from_mp3_refuses_a_flac_file` (needs both features), and the same idea for the others;
  - `six_channel_flac_is_refused`;
  - `truncated_file_is_bad_format`;
  - `empty_bytes_are_bad_format`.
- **Checks:** clippy, tests and docs with each of the three features on its own, as well as the usual runs. That's three extra `cargo clippy -F <feature>` runs, so each gate is complete on its own.

## Chunk 3: test bench, example, docs; in-sim checklist

- **Test bench (`examples/ex0_testbench/tests/sound.rs`):**
  - The test bench turns on `mp3`, `ogg` and `flac` (through its `required-features`).
  - For each format, a test loads a short file from the test bench's assets, plays it at a low volume on the UI bus, and checks it finishes (`play_then` reports success) within its length plus a margin. Names: `mp3_sound_plays_to_the_end` and the same for `ogg` and `flac`.
  - The files are the same tones, copied into `examples/ex0_testbench_assets/`.
- **`ex17_jumping_giant`:** unchanged. It keeps its WAV, so it builds without the new features.
- **Docs:**
  - README feature list and "X-Plane versions and Cargo features": the three features. They're not SDK levels, and need no particular X-Plane.
  - `PROGRESS.md`: a note under sound (not new SDK symbols).
  - `CHANGELOG.md` "Unreleased": "Added".
  - `docs/TODO.md`: tick the item.
  - A note for the book.
- **In-sim checklist (Mac), for the user:**
  1. **Intended behaviour:** each format plays to the end through X-Plane's sound system, sounding the same as the WAV tone; a refused file is logged, never a crash.
  2. **Setup:** X-Plane 12.4.4, any aircraft, sound on; the test bench installed with `cargo xtask install ex0_testbench --global`.
  3. **Steps:** run the test bench. The three new tests pass, and the summary line shows them. Then listen: each tone is heard once, short and clean, with no clicks at the start or end (a click would mean MP3 padding wasn't trimmed).
  4. **If it fails, capture:** `Log.txt` and the test bench result file.

## Not in this plan

- Other formats symphonia has (AAC, ALAC; it has no Opus decoder in 0.6), and autodetection (decision 2).
- Streaming or decoding on another thread. Files are decoded whole, at load time, as `from_wav` does. For long music files, that's memory and load time the docs mention.
- A new xplm-oxide release. The features go out in the next minor or patch release, whenever that is.
