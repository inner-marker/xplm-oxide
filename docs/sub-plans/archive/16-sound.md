# `xplmwrap_sound`: playing sounds, and a jumping giant

From the task list in [TODO.md](../../TODO.md) ("Do `xplmwrap_sound` API").

**Status: done.** Approved 2026-11-28 (see [Decisions](#decisions)); in-sim checklist passed 2026-11-28 on the second run (the thud seemed slightly late on Bluetooth headphones; on the speakers, 2026-12-01, it's in time with the landing: see [Thud timing](#thud-timing)).

## What `XPLMSound.h` has (all XPLM 4.0)

Nothing is wrapped yet. A new module, `src/wrappers/xplmwrap_sound.rs`, re-exported at the crate root and in `prelude`.

- **The simple path (wrapped):** `XPLMPlayPCMOnBus` plays an in-memory buffer of 16-bit PCM on one of X-Plane's audio buses; X-Plane's own FMOD does the rest. While it plays: `XPLMSetAudioPosition` (3-D, local coordinates, with a velocity for Doppler), `XPLMSetAudioFadeDistance`, `XPLMSetAudioVolume`, `XPLMSetAudioPitch`, `XPLMSetAudioCone`, `XPLMStopAudio`. `XPLMPCMComplete_f` reports the end.
- **The advanced path (not wrapped):** `XPLMGetFMODStudio` and `XPLMGetFMODChannelGroup` return raw FMOD pointers. They only exist when FMOD's own headers are included, which they aren't (the vendored SDK has stubs only), so the bindings don't have them; using them needs FMOD's SDK and licence. Marked ❌ in `PROGRESS.md`.
- `XPLMAudioBus` (COM1, COM2, pilot, copilot, exterior aircraft, exterior environment, exterior unprocessed, interior, UI, ground, master), `XPLMBankID` (master, radio; the `FmodBankLoaded` / `FmodBankUnloading` messages already exist).

## Rules from the header the wrapper must respect

- **The buffer must outlive the sound.** The completion callback is there "if you need to deallocate memory"; X-Plane reads the buffer while playing.
- **The channel pointer dies** when the sound completes or X-Plane stops it (e.g. when the sound system is rebuilt on a bank or aircraft reload). Any later call with it is invalid. The callback is the only notice, called once, on the main thread.
- A sound starts at the next sound-system refresh (usually the next frame), so its position can be set first.
- If the play call fails and there's a callback, the callback gets the FMOD error.

## Design

```rust
raw_enum! { pub enum AudioBus: XPLMAudioBus { RadioCom1, RadioCom2, RadioPilot, RadioCopilot,
    ExteriorAircraft, ExteriorEnvironment, ExteriorUnprocessed, Interior, Ui, Ground, Master } }

/// 16-bit PCM, owned and shared (`Rc<[i16]>`): playing it again doesn't copy it.
pub struct PcmSound { samples: Rc<[i16]>, sample_rate_hz: u32, channels: u16 }
impl PcmSound {
    pub fn new(samples: Vec<i16>, sample_rate_hz: u32, channels: u16) -> Result<Self, SoundError>;
    pub fn from_wav(bytes: &[u8]) -> Result<Self, SoundError>;   // every PCM WAV variant (decision 4)
    pub fn duration(&self) -> Duration;
    pub fn play(&self, bus: AudioBus, looping: bool) -> Result<PlayingSound, SoundError>;
    pub fn play_then(&self, bus, looping, on_complete: impl FnOnce(SoundResult) + 'static) -> Result<PlayingSound, SoundError>;
}

/// A sound X-Plane is playing. Every method fails with `SoundError::Finished` once it has ended.
pub struct PlayingSound { … }
impl PlayingSound {
    pub fn is_playing(&self) -> bool;
    pub fn set_position(&self, position: [f32; 3], velocity: [f32; 3]) -> Result<(), SoundError>;  // local coordinates, m and m/s
    pub fn set_fade_distance(&self, min_m: f32, max_m: f32) -> Result<(), SoundError>;
    pub fn make_2d(&self) -> Result<(), SoundError>;            // negative fade distances, per the header
    pub fn set_volume(&self, volume: f32) -> Result<(), SoundError>;
    pub fn set_pitch(&self, pitch_hz: f32) -> Result<(), SoundError>;
    pub fn set_cone(&self, inside_degrees, outside_degrees, outside_volume, orientation: [f32; 3]) -> Result<(), SoundError>;
    pub fn stop(self) -> Result<(), SoundError>;
}
pub enum SoundError { Finished, Fmod(i32), BadFormat(…), TooLong }   // FMOD_RESULT codes as numbers
```

- **WAV (decision 4):** `from_wav` reads 8-, 16-, 24- and 32-bit integer PCM and 32-bit float WAV, mono or stereo, converting to the 16-bit samples X-Plane takes (float clamped to −1…1). Anything else (compressed WAV, other formats) is `SoundError::BadFormat` naming what it found. No new dependencies. Docs: use mono for 3-D sounds.
- **Lifetime:** each play leaks a small state box (the `Rc` to the samples, a shared "still playing" flag, and the optional closure) as the callback's refcon; the completion trampoline (in `catch_panic`) clears the flag, runs the closure and frees the box. So the samples live exactly as long as X-Plane plays them, and `PlayingSound` can't use a dead channel. What dropping a `PlayingSound` does is question 2.
- Buffer sizes and rates go through the existing `len_to_c_int` (no `as`); a buffer too big for a C `int` is `TooLong`.

## Sounds: generated `.wav` files (decided)

`scripts/make_sounds.py` (standard library only: `wave`, `math`, `random` with a fixed seed), like `make_giant.py`; its output is checked in.

- `thud.wav`: about 0.6 s, mono, 44.1 kHz: a falling 55 → 35 Hz sine with a fast attack and exponential decay, plus a short burst of low-passed noise for the impact.
- `beep.wav`: 0.2 s, 880 Hz, with 10 ms fades so it doesn't click.

## The giant gets knees (decision 5)

`scripts/make_giant.py` changes; the new giant goes into **both** `examples/ex13_instances_assets/` and `examples/ex17_jumping_giant_assets/` (decision 3: two copies, written by the script, so they can't drift).

- Each 12 m leg becomes a **shin** (0–6 m) and a **thigh** (6–12 m).
- A new custom dataref, **`xplm_oxide/giant/crouch`** (0 to 1, the fifth in the instance's list), drives a squat: each shin rotates forward about its ankle by up to about 60°, each thigh back about its knee by twice that, and everything above the hips (torso, arms, head, antenna, lights) moves down to match. Thigh and shin are the same length, so the hips stay over the feet: **the feet stay planted, and the origin stays on the ground.** The drop isn't linear in the angle, so it's keyframed (`ANIM_trans_begin` / `ANIM_trans_key`) at several crouch values.
- The script's front-face and texture checks cover the new boxes. `ex13` registers `crouch` too and leaves it at 0, so its giants stand as before and nothing is logged about an unknown dataref.
- In-sim check: `ex13`'s giants look exactly as before; `ex17`'s squats with its feet on the ground.

## The jumping giant: `ex17_jumping_giant`

- One giant (the plan 05 `giant.obj`) on the ground about 40 m ahead of the aircraft (`probe_terrain` for the height), facing it.
- It **jumps**, every few seconds: it **squats** (crouch 0 → 1, about 0.5 s), **springs** (crouch back to 0 as it leaves the ground), flies a parabola (about 8 m high, about 1.3 s in the air; the instance's position, set every frame in a flight loop), **lands into a squat**, and **stands up**. During the jump its right arm goes up (`xplm_oxide/giant/wave`), and its head looks around.
- **When it lands, it thuds**, the sound coming from its feet: `thud.wav` on the exterior-environment bus, positioned at the instance's origin (the point on the ground it stands on), with a fade distance so it's loud close by and quiet far away. A logged line per landing.
- Menu: **Place giant here**, **Start jumping** / **Stop jumping**, **Jump now**, **Log sound state**.
- **Assets:** `examples/ex17_jumping_giant_assets/`: the giant (written there by `make_giant.py`) and `thud.wav` (by `make_sounds.py`). `install_plugin.py` copies them as for any example; no change to it.

## Test bench

`tests/sound.rs`, group `sound`:

- `beep_plays_and_completes` (async): logs `[testbench] playing a short beep on the UI bus; you should hear it`, plays `beep.wav` (loaded with `from_wav` from the test bench's own `assets/` folder), and passes when the completion callback reports success, once.
- `stopped_sound_completes` (async): plays the beep looping at volume 0 (silent), stops it, and checks the callback ran once and a later `set_volume` is `Finished`.
- `wav_with_wrong_format_is_refused`: a unit test, not in-sim (8-bit, or not a WAV).

**Unit tests:** `from_wav` on the generated files and on bad input; `AudioBus` round trip; durations; the completion trampoline clears the flag, runs the closure once and frees the state (no X-Plane call needed); a finished `PlayingSound` refuses every call before X-Plane is called.

## As built

Chunk 1 (`src/wrappers/xplmwrap_sound.rs`, new; in `wrappers/mod.rs` and so the prelude):

- **`AudioBus`** (`raw_enum!`, 11 buses), **`SoundError`** (`Finished`, `PlayFailed`, `Fmod(i32)`, `BadFormat(String)`, `TooLong`), **`SoundResult`**.
- **`PcmSound`** (`Rc<[i16]>` samples, rate, 1 or 2 channels; `Clone` shares the samples): `new` (checks rate, channels, whole frames, size fits a C `int`), `samples`, `sample_rate_hz`, `channels`, `duration`, `play(bus, looping)`, `play_then(bus, looping, on_complete)`, `from_wav(bytes)`.
- **`from_wav`:** finds the `fmt ` and `data` chunks (skipping others, with the RIFF even-padding); reads 8-bit unsigned, 16-, 24- and 32-bit signed integer PCM (keeping the top 16 bits) and 32-bit float (clamped), including `WAVE_FORMAT_EXTENSIBLE`; anything else is `BadFormat` with what it found (`"compressed or unknown audio (format tag 0x0002)"`, `"12-bit samples"`, `"3 channels"`, a truncated chunk). Slices read with `get` and `try_into`, no indexing.
- **`PlayingSound`:** `is_playing`, `set_position`, `set_fade_distance`, `make_2d`, `set_volume`, `set_pitch`, `set_cone`, `stop(self)`; every one checks the shared "still playing" flag first and returns `Finished` without calling X-Plane. Dropping it doesn't stop the sound.
- **Lifetime:** each play boxes a `PlayState` (an `Rc` to the samples, the flag, the closure) as the completion refcon; `sound_complete_trampoline` (in `catch_panic`) clears the flag, runs the closure with `Ok` / `Fmod(code)`, and frees the box. If `XPLMPlayPCMOnBus` returns null the box isn't freed here (X-Plane may still call back with the error); the docs say so.
- Every `unsafe` block has a `// SAFETY:` comment.
- **Lint override (new, 1):** `#[expect(clippy::as_conversions, clippy::cast_possible_truncation, reason = …)]` on `float_to_pcm16`: Rust has no float-to-integer conversion without `as`, and `as` saturates, which is what a clamped sample wants.
- Unit tests (7): `wav_16_bit_is_read_as_is`, `other_wav_sample_sizes_become_16_bit`, `unsupported_wavs_are_refused_with_a_reason`, `duration_counts_frames`, `audio_bus_round_trips`, `completion_marks_the_end_runs_the_closure_once_and_frees_the_state` (checks the samples' `Rc` count drops back), `finished_sound_refuses_every_call_before_x_plane_is_called`.
- `PROGRESS.md`: the sound rows (the two FMOD pointer functions ❌, with the reason).

Chunk 2:

- **`scripts/make_sounds.py`** (standard library; fixed noise seed, so the files are byte-identical on every run; checked by running it twice): writes `examples/ex17_jumping_giant_assets/thud.wav` (0.6 s: a 55 → 35 Hz falling tone with a 5 ms attack and 0.15 s decay, plus a low-passed noise burst for the impact) and `examples/ex0_testbench_assets/beep.wav` (0.2 s, 880 Hz, 10 ms fades). Both mono 16-bit 44.1 kHz, normalised to 90 % of full scale. The first version's thud clicked (the noise had no attack; first sample −3132); both parts now fade in, and the first sample is 0.
- **Unit test** `generated_sounds_load`: both files load with `from_wav` as mono 44.1 kHz, the right length, starting at 0.
- **Test bench** (`tests/sound.rs`, group `sound`): `beep_plays_and_completes` (logs `[testbench] playing a short beep on the UI bus; you should hear it`; passes when the completion closure has run once with `Ok`, and the handle then says not playing and refuses `set_volume` with `Finished`), `stopped_sound_completes` (the beep looping at volume 0, stopped on the next tick; the closure runs once with `Ok`). The beep is read from `<plugin folder>/assets/beep.wav`, found from the plugin's own path; a missing file says to install with `install_plugin.py`.
- `install_plugin.py` needed no change: it already copies `examples/<name>_assets/`, so `ex0_testbench_assets/` goes to the test bench's `assets/`.
- `docs/testbench.md`: the `sound` row.
- No new lint overrides.

Chunk 3:

- **`scripts/make_giant.py`:**
  - each leg is now a shin (0–6 m) and a thigh (6–12 m);
  - the new custom dataref **`xplm_oxide/giant/crouch`** (0–1, **fifth** in the instance's list, so the first four keep their places) drives a squat: `ANIM_rotate 1 0 0 0 60 0 1 crouch` on each shin (about its ankle, which is on the X axis, so no pivot), and inside it `ANIM_rotate 1 0 0 0 -120 0 1 crouch` on the thigh about the knee;
  - everything above the hips (torso, head, antenna, arms, both lights) is wrapped in one animation that moves down by 12 (1 − cos θ), keyframed (`ANIM_trans_begin` / `ANIM_trans_key`) at nine crouch values, 1/8 apart.
- **Checked numerically:** the nested rotations keep the hip exactly over the ankle (error 2 × 10⁻¹⁵ m), so the feet stay planted and the origin stays on the ground; at a full squat the knees are 5.2 m forward and the hips 6 m lower. Five keyframes left the torso up to 10 cm off the hips between keys, so there are nine (2.6 cm at worst).
- **Writes both asset folders** (`examples/ex13_instances_assets/`, `examples/ex17_jumping_giant_assets/`) with identical files; the textures are unchanged (byte for byte), only `giant.obj` changes. 312 vertices, 156 triangles (two more boxes). The winding and `ANIM_begin` / `ANIM_end` balance checks still pass.
- **`ex13_instances`:** `GIANT_DATAREFS` has five entries; every style sends `crouch` 0, so its giants stand as before; docs say five datarefs.
- Not changed: plan 05's archived design table (four datarefs), as it records that plan.

Chunk 4:

- **`examples/ex17_jumping_giant.rs`** (`required-features = ["xplm420"]`, for `set_position_double`; `check_xplane_version.py` reports XPLM 4.2):
  - registers the five giant datarefs before loading `assets/giant.obj`; loads `assets/thud.wav` with `PcmSound::from_wav` (found from the plugin's own path; a missing file is logged and the giant lands silently);
  - places one giant 40 m ahead of the aircraft, facing it, on the ground (`probe_terrain`), stored as world coordinates so origin shifts don't move it;
  - a **before-flight-model** flight loop (X-Plane warned about `ex13` creating instances after the flight model) runs the jump: standing 2.5 s → squat 0.5 s → airborne 1.3 s (legs straighten in the first 0.15 s, a parabola 8 m high, a small tuck at the top, the right arm up, the head looking around) → landing 0.25 s (crouch to 0.8) → rising 0.7 s;
  - **on landing:** plays the thud on `ExteriorEnvironment`, `set_position` at the giant's origin (its feet), `set_fade_distance(20, 600)`, logs `thud N at its feet (x, y, z)`; keeps the `PlayingSound` only to report on it;
  - menu: **Place giant here**, **Start jumping**, **Stop jumping**, **Jump now** (only from standing), **Log sound state** (the thud's length, rate and channels; how many played; whether the last is still playing).
  - Checked: the crouch value is continuous across every phase change (a first version snapped by 0.09 when the spring ended).
- **Docs:** README examples table and feature note; `docs/TODO.md` item for compressed audio formats.
- **Lint override (new, 1):** `#[expect(clippy::as_conversions, clippy::cast_possible_truncation, reason = …)]` on `ex17`'s `to_f32` (probe, sound position and dataref values take `f32`), as in the other examples.

## First in-sim run (2026-11-28)

- **Passed:** all tests, and the beep was heard. `ex17`'s giant squats and jumps as designed; Start, Stop and Jump now work.
- **Failed: no thud.** `Log.txt`: `jumping_giant: no thud, so the giant lands silently: plugin info: PluginInfoUnavailable("information for at least one field is unavailable")`, then `no thud loaded` from **Log sound state**.
  - **Cause:** `ex17` loaded the sound in `plugin_start`, finding its folder with `get_plugin_info`, which fails if *any* of name, path, signature or description is empty. During `XPluginStart` X-Plane doesn't yet have the plugin's own name, signature and description (`XPluginStart` is what hands them over). The test bench's beep used the same lookup but during a test run, long after start, so it worked.
  - **Fix (asked):**
    - `ex17` loads the thud on its first frame (`load_thud_once`), when it places the giant;
    - a new crate function, **`plugin_path(id) -> Option<PathBuf>`**, asks `XPLMGetPluginInfo` for the path only (the other fields null, which the header allows); `ex17` and the test bench's beep use it; `get_plugin_info`'s docs warn about `plugin_start` and point to it;
    - `ex17` logs `plugin_path during plugin_start: …`, to find out whether X-Plane knows the path that early;
    - test bench test `plugin::plugin_path_is_this_plugins_file` (an `.xpl` that exists, the same as `get_plugin_info`'s path; `None` for `XPLM_NO_PLUGIN_ID`).
- **Also in the log:** `Dataref xplm_oxide/giant/head_turn is already registered by Instances Example` (and the other four): with `ex13` and `ex17` both installed, each registered the giant's datarefs. Harmless. **Fixed (asked):** both examples register a giant dataref only if `DataRef::find` doesn't find it, so the second plugin uses the first's.
- No new lint overrides.

## Second in-sim run (2026-11-28)

All tests pass, including `plugin_path_is_this_plugins_file`; the thud is heard on every landing. It seemed to come a fraction of a second after the feet touch, on Bluetooth headphones.

## Thud timing

Traced in the code, from the frame the feet touch down to the first audible sample:

- **Detection: no delay against the picture.** `on_frame` calls `advance` (which switches to `Landing` and plays the thud) before `move_giant`, in the same before-flight-model callback, so the frame that first draws the giant on the ground is the frame that starts the sound. (The frame before, it's still about 0.4 m up at 60 fps: the parabola's last step.)
- **Start: about one frame.** The SDK: a sound "will be started the next time X-Plane refreshes the sound system, typically at the start of the next frame". X-Plane's behaviour; `set_position` is called before it, so the position is right from the start.
- **The file: 1–5 ms.** Measured: `thud.wav` reaches 10 % of its peak at 1.2 ms, half at 3.9 ms, the peak at 5.3 ms (the 5 ms fade-in that stops it clicking).
- **Total from the code and the file: about 20 ms**, below the roughly 45–100 ms at which a sound starts to seem late. X-Plane's own output buffering may add a little; **Bluetooth headphones typically add 100–300 ms**, which matches "a fraction of a second".

**Resolved (2026-12-01):** heard without headphones, the thud lands exactly when the feet hit the ground. The delay was the Bluetooth headphones, not the code.

## In-sim checklist

Run once, after chunk 4.

1. **Intended behaviour:**
   - Every test passes, including the 2 `sound` tests; you hear one short beep, with its log line.
   - `ex13`'s giants look and move exactly as before (straight legs).
   - `ex17`'s giant squats with its feet on the ground, jumps, lands into a squat with a thud that comes from where it lands, and stands up; louder close by, quieter far away.
2. **Setup:**
   ```sh
   python3 scripts/install_plugin.py ex0_testbench
   python3 scripts/install_plugin.py ex14_shared_data
   python3 scripts/install_plugin.py ex13_instances
   python3 scripts/install_plugin.py ex17_jumping_giant
   ```
   Start a flight on a runway, sound on.
3. **Steps** (expected result after each; `Log.txt` lines start `jumping_giant:`):
   1. Test bench → **Run all tests**. Expected: 0 failed, 0 panics; one short beep when `sound::beep_plays_and_completes` runs, and `[testbench] playing a short beep on the UI bus; you should hear it` in `Log.txt`; nothing heard from `stopped_sound_completes`.
   2. Look at `ex13`'s giants (external view). Expected: as before: standing straight, waving, no gaps at the knees.
   3. In `Log.txt`: `jumping_giant: loaded the thud (0.60 s)`, and **note what `plugin_path during plugin_start:` says** (`Some(…)` or `None`). No `already registered` lines.
   4. Look at `ex17`'s giant, 40 m ahead. Expected: every few seconds it squats (feet stay put, knees forward, body lower), springs up about 8 m with its arm raised, lands into a squat, and stands. **A thud on each landing**, in time with it; `thud N at its feet (…)` in `Log.txt`.
   5. Move the view (external, or walk the camera) to one side of the giant, then the other. Expected: the thud comes from the giant's side. Move far away (a few hundred metres). Expected: it gets quieter, then inaudible.
   6. **Stop jumping**; wait. Expected: it stands still. **Jump now**. Expected: one jump and one thud. **Start jumping**. Expected: it jumps on its own again.
   7. **Log sound state**. Expected: `thud is 0.60 s, 44100 Hz, 1 channel(s); N played; …`.
   8. Taxi elsewhere, **Place giant here**. Expected: it moves to 40 m ahead, on the ground there.
4. **If a step fails, capture:** `Log.txt` (search for `jumping_giant:`, `[testbench]`, `ex13_instances`), the test bench's `results.json`, and a screenshot (or a note of what was heard and from where).

## Chunks

1. Module, `AudioBus`, `PcmSound` (with `from_wav`), `PlayingSound`, the completion trampoline; unit tests.
2. `scripts/make_sounds.py` and the two `.wav` files; test bench tests.
3. The jointed giant (`make_giant.py`, both asset folders); `ex13` registers `crouch`.
4. `ex17_jumping_giant`; `PROGRESS.md`, README, `docs/testbench.md`, a TODO item for compressed formats; in-sim checklist.

## Decisions

Answered 2026-11-28:

1. **WAV reading:** a public helper, `PcmSound::from_wav`.
2. **Dropping a `PlayingSound`:** the sound plays on; the handle is only for control.
3. **The giant's files:** two copies, both written by `make_giant.py`.
4. **Formats:** every PCM WAV variant now (8/16/24/32-bit integer, 32-bit float), no new dependencies. Compressed formats (MP3, Ogg, FLAC) later, behind optional Cargo features so plugins that don't use them don't build them; a TODO item.
5. **The squat:** one jointed giant, used by both examples; `ex13` keeps `crouch` at 0.
