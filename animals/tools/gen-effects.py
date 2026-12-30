#!/usr/bin/env python3
"""Make sounds for the animals without a usable recording: the kangaroo's
"boing boing" hops and the crab's "snip snap" claws.

    animals/tools/gen-effects.py

Run tools/gen-sounds.sh afterwards.
"""
import math
import random
import struct
import wave
from pathlib import Path

RATE = 16_000
OUT = Path(__file__).resolve().parent.parent / "assets/recordings"


def boing(seconds=0.55):
    """A spring: a rising tone whose wobble dies away."""
    phase, out = 0.0, []
    for i in range(int(seconds * RATE)):
        t = i / RATE
        wobble = 1 + 0.22 * math.exp(-4 * t) * math.sin(math.tau * 17 * t)
        phase += math.tau * (230 + 260 * t / seconds) * wobble / RATE
        tone = math.sin(phase) + 0.5 * math.sin(2 * phase) + 0.25 * math.sin(3 * phase)
        out.append(tone * min(1, t / 0.006) * math.exp(-5 * t))
    return out


def snip(pitch, rng, seconds=0.13):
    """Two hard shells knocking together, twice in quick succession."""
    out = [0.0] * int(seconds * RATE)
    for start, level in ((0, 0.6), (0.035, 1.0)):
        for i in range(int(start * RATE), len(out)):
            t = i / RATE - start
            ring = math.sin(math.tau * pitch * t) + 0.6 * math.sin(math.tau * pitch * 1.62 * t)
            out[i] += level * (ring + 0.8 * rng.uniform(-1, 1) * math.exp(-150 * t)) * math.exp(-75 * t)
    return out


def save(name, parts, gap):
    samples = [s for part in parts for s in part + [0.0] * int(gap * RATE)]
    peak = max(map(abs, samples))
    with wave.open(str(OUT / f"{name}.wav"), "wb") as w:
        w.setparams((1, 2, RATE, 0, "NONE", ""))
        w.writeframes(b"".join(struct.pack("<h", round(s / peak * 26_000)) for s in samples))


rng = random.Random(1)
save("kangaroo", [boing()] * 3, 0.08)
save("crab", [snip(p, rng) for p in (1500, 1900) * 3], 0.13)
