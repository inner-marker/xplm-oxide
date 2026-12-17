#!/usr/bin/env python3
"""
Generate the test sounds for the sound API: synthesized, so they're licence-free and repeatable.

Usage:
    python3 scripts/make_sounds.py

Writes:
    examples/ex17_jumping_giant_assets/thud.wav   the jumping giant landing
    examples/ex0_testbench_assets/beep.wav        the test bench's audible check
    tests/fixtures/sound/tone_*.wav               test tones for the compressed formats (the
                                                  lossless FLAC must decode to the same samples)
    tests/fixtures/sound/tone_*.{mp3,ogg,flac}    the same tones encoded (plan 35), also copied
                                                  to examples/ex0_testbench_assets/ for the
                                                  test bench's sound tests

The WAVs are 16-bit PCM, 44.1 kHz. The output is checked in, so building and testing don't need
Python or the encoders. Re-run this script after changing it, and commit the new files. Standard
library only; the noise uses a fixed seed, so the WAVs come out the same every time.

Encoders (only for the compressed test tones; anything missing is skipped with a message):
    FLAC         afconvert (comes with macOS)
    MP3, Ogg     ffmpeg (`brew install ffmpeg`): libmp3lame for MP3, and ffmpeg's own Vorbis
                 encoder for Ogg (Homebrew's ffmpeg has no libvorbis)
"""

import math
import random
import shutil
import struct
import subprocess
import sys
import tempfile
import wave
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
RATE = 44_100  # samples per second
PEAK = 0.9  # normalise to this fraction of full scale, leaving headroom


def thud() -> list[float]:
    """A heavy landing: a low tone falling from 55 to 35 Hz, with a short low-passed noise burst
    for the impact. About 0.6 s."""
    length = 0.6
    attack = 0.005  # seconds to full volume, so it doesn't click
    decay = 0.15  # time constant of the tone's exponential decay, seconds
    noise_decay = 0.03  # the impact burst dies away much faster
    rng = random.Random(1)
    samples = []
    phase = 0.0
    low_passed = 0.0
    for n in range(int(length * RATE)):
        t = n / RATE
        # The pitch falls exponentially from 55 to 35 Hz; integrate it for the phase.
        frequency = 35.0 + 20.0 * math.exp(-t / 0.1)
        phase += 2.0 * math.pi * frequency / RATE
        rise = min(1.0, t / attack)  # both parts fade in, so the first sample is silent
        envelope = rise * math.exp(-t / decay)
        # A one-pole low-pass keeps the noise a dull thump rather than a hiss.
        low_passed += 0.08 * (rng.uniform(-1.0, 1.0) - low_passed)
        impact = rise * 2.5 * math.exp(-t / noise_decay) * low_passed
        samples.append(envelope * math.sin(phase) + impact)
    return samples


def beep() -> list[float]:
    """A short 880 Hz beep, 0.2 s, with 10 ms fades in and out so it doesn't click."""
    length = 0.2
    fade = 0.01
    count = int(length * RATE)
    samples = []
    for n in range(count):
        t = n / RATE
        envelope = min(1.0, t / fade, (length - t) / fade)
        samples.append(0.5 * envelope * math.sin(2.0 * math.pi * 880.0 * t))
    return samples


TONE_LENGTH = 0.25  # seconds: the unit tests check the decoded length against this
TONE_FADE = 0.01  # seconds of fade in and out, so the tones don't click


def tone(frequency: float) -> list[float]:
    """A `TONE_LENGTH` sine at `frequency` Hz, with short fades."""
    samples = []
    for n in range(int(TONE_LENGTH * RATE)):
        t = n / RATE
        envelope = min(1.0, t / TONE_FADE, (TONE_LENGTH - t) / TONE_FADE)
        samples.append(0.5 * envelope * math.sin(2.0 * math.pi * frequency * t))
    return samples


def write_wav(path: Path, samples: list[float]) -> None:
    """Normalise to `PEAK` and write mono 16-bit PCM."""
    write_wav_channels(path, [samples])


def write_wav_channels(path: Path, channels: list[list[float]]) -> None:
    """Normalise every channel by the same factor (to `PEAK`) and write them as interleaved
    16-bit PCM, one channel per list (all the same length)."""
    loudest = max(abs(s) for channel in channels for s in channel) or 1.0
    scale = PEAK * 32767 / loudest
    # Interleave: the first sample of every channel, then the second of every channel, and so on.
    frames = b"".join(
        struct.pack("<h", round(sample * scale)) for frame in zip(*channels) for sample in frame
    )
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as out:
        out.setnchannels(len(channels))
        out.setsampwidth(2)
        out.setframerate(RATE)
        out.writeframes(frames)
    seconds = len(channels[0]) / RATE
    shown = path.relative_to(REPO_ROOT) if path.is_relative_to(REPO_ROOT) else path.name
    print(f"wrote {shown}: {len(channels)} channel(s), {seconds:.2f} s")


def encode(command: list[str], output: Path) -> bool:
    """Run an encoder, if it's installed, and report what happened. Returns whether it worked."""
    shown = output.relative_to(REPO_ROOT)
    if shutil.which(command[0]) is None:
        print(f"skipped {shown}: `{command[0]}` isn't installed")
        return True
    result = subprocess.run(command, capture_output=True, text=True)
    if result.returncode != 0:
        print(f"FAILED {shown}: `{command[0]}` exited with {result.returncode}:")
        print((result.stderr or result.stdout).strip())
        return False
    print(f"wrote {shown}: {output.stat().st_size} bytes")
    return True


def make_fixtures() -> bool:
    """The compressed-format test tones (plan 35): an MP3 and a FLAC in mono, an Ogg in stereo
    (a different pitch on each side, so a swapped or merged channel shows), and a 6-channel FLAC
    that `PcmSound` must refuse (it takes mono or stereo only)."""
    folder = REPO_ROOT / "tests" / "fixtures" / "sound"
    mono = folder / "tone_mono.wav"
    stereo = folder / "tone_stereo.wav"
    write_wav(mono, tone(440.0))
    write_wav_channels(stereo, [tone(440.0), tone(660.0)])
    # Only the encoded 6-channel file is needed (130 KB as a WAV), so its WAV is temporary.
    scratch = tempfile.TemporaryDirectory()
    six = Path(scratch.name) / "tone_6ch.wav"
    write_wav_channels(six, [tone(220.0 * (n + 1)) for n in range(6)])

    def path(name: str) -> str:
        return str(folder / name)

    ok = True
    # afconvert: `-f flac` is the file type and `-d flac` the data format.
    for source, name in [(mono, "tone_mono.flac"), (six, "tone_6ch.flac")]:
        command = ["afconvert", "-f", "flac", "-d", "flac", str(source), path(name)]
        ok &= encode(command, folder / name)
    # ffmpeg: `-y` overwrites. `bitexact`, given after `-i` so it applies to the output, leaves
    # out what changes from run to run (the encoder's version string, the Ogg stream's random
    # serial number), so re-running doesn't change committed files. A low bit rate keeps the MP3
    # small (a tone doesn't need more).
    ffmpeg = ["ffmpeg", "-y", "-loglevel", "error"]
    bitexact = ["-fflags", "+bitexact", "-flags:a", "+bitexact"]
    ok &= encode(
        [*ffmpeg, "-i", str(mono), *bitexact,
         "-codec:a", "libmp3lame", "-b:a", "64k", path("tone_mono.mp3")],
        folder / "tone_mono.mp3",
    )
    # ffmpeg's own Vorbis encoder, since Homebrew's ffmpeg is built without libvorbis. It's
    # marked experimental (hence `-strict experimental`) and only takes stereo, but it writes
    # standard Ogg Vorbis, which is all a test tone needs.
    ok &= encode(
        [*ffmpeg, "-i", str(stereo), *bitexact,
         "-codec:a", "vorbis", "-strict", "experimental", path("tone_stereo.ogg")],
        folder / "tone_stereo.ogg",
    )

    # The test bench plays the encoded tones in X-Plane (its `sound` tests).
    assets = REPO_ROOT / "examples" / "ex0_testbench_assets"
    for name in ["tone_mono.mp3", "tone_stereo.ogg", "tone_mono.flac"]:
        if (folder / name).exists():
            shutil.copyfile(folder / name, assets / name)
            print(f"copied {name} to {assets.relative_to(REPO_ROOT)}")
    return ok


def main() -> int:
    write_wav(REPO_ROOT / "examples" / "ex17_jumping_giant_assets" / "thud.wav", thud())
    write_wav(REPO_ROOT / "examples" / "ex0_testbench_assets" / "beep.wav", beep())
    return 0 if make_fixtures() else 1


if __name__ == "__main__":
    sys.exit(main())
