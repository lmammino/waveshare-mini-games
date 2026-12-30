#!/usr/bin/env python3
"""Make the sound of eating, in assets/sounds: `crunch.wav` for hard food and
`munch.wav` for soft food. Each has four bites.

    feed/tools/gen-effects.py

A crunch is made like the real one: hundreds of tiny cracks at random moments,
dense at first and then fewer.
"""
import math
import random
import subprocess
import wave
from array import array
from pathlib import Path

RATE = 16_000
ROOT = Path(__file__).resolve().parent.parent
BITES = ((0.0, 1.0), (0.27, 0.8), (0.53, 0.9), (0.78, 0.65))


def bite(rng, seconds, cracks, pitch, decay, thump):
    out = [0.0] * int(seconds * RATE)
    for _ in range(cracks):
        start = seconds * rng.random() ** 2
        level = rng.random() ** 3 * (1 - start / seconds)
        ring = pitch * rng.uniform(0.6, 1.8)
        first = int(start * RATE)
        for i in range(first, min(len(out), first + int(6 / decay * RATE))):
            t = (i - first) / RATE
            out[i] += level * math.exp(-decay * t) * (math.sin(math.tau * ring * t) + 0.7 * rng.uniform(-1, 1))
    # The jaw closing.
    for i in range(len(out)):
        t = i / RATE
        out[i] += thump * math.sin(math.tau * (330 - 500 * t) * t) * math.exp(-28 * t) * min(1, t / 0.004)
    return out


def save(name, seed, *kind):
    rng = random.Random(seed)
    out = [0.0] * int(1.0 * RATE)
    for start, level in BITES:
        for i, s in enumerate(bite(rng, *kind)):
            at = int(start * RATE) + i
            if at < len(out):
                out[at] += level * s
    peak = max(map(abs, out))
    path = ROOT / f"assets/sounds/{name}.wav"
    with wave.open(str(path), "wb") as w:
        w.setparams((1, 2, RATE, 0, "NONE", ""))
        w.writeframes(array("h", (round(s / peak * 26_000) for s in out)).tobytes())
    subprocess.run([ROOT.parent / "animals/tools/level.sh", path], check=True)


save("crunch", 1, 0.19, 170, 2600, 420, 1.2)
save("munch", 2, 0.21, 60, 850, 130, 2.2)
