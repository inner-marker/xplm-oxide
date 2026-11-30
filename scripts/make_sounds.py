#!/usr/bin/env python3
"""
Generate the test sounds for the sound API: synthesized, so they're licence-free and repeatable.

Usage:
    python3 scripts/make_sounds.py

Writes:
    examples/ex17_jumping_giant_assets/thud.wav   the jumping giant landing
    examples/ex0_testbench_assets/beep.wav        the test bench's audible check

Both are mono, 16-bit PCM, 44.1 kHz. The output is checked in, so building the examples doesn't
need Python. Re-run this script after changing it, and commit the new files. Standard library
only; the noise uses a fixed seed, so the files come out the same every time.
"""

import math
import random
import struct
import sys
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


def write_wav(path: Path, samples: list[float]) -> None:
    """Normalise to `PEAK` and write mono 16-bit PCM."""
    loudest = max(abs(s) for s in samples) or 1.0
    scale = PEAK * 32767 / loudest
    frames = b"".join(struct.pack("<h", round(s * scale)) for s in samples)
    path.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(path), "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(RATE)
        out.writeframes(frames)
    print(f"wrote {path.relative_to(REPO_ROOT)}: {len(samples) / RATE:.2f} s")


def main() -> int:
    write_wav(REPO_ROOT / "examples" / "ex17_jumping_giant_assets" / "thud.wav", thud())
    write_wav(REPO_ROOT / "examples" / "ex0_testbench_assets" / "beep.wav", beep())
    return 0


if __name__ == "__main__":
    sys.exit(main())
