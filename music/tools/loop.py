#!/usr/bin/env python3
"""Make a held note repeatable: loop.py in.wav out.wav

The result ends where it fits onto the sample at LOOP_FROM (see src/synth.rs),
so that playing on from there again and again sounds like one long note.
Mono, 16 bits, 32 kHz.
"""
import array
import math
import sys
import wave

RATE = 32_000
LOOP_FROM = 12_800
SHORTEST, LONGEST = 16_000, 50_000  # length of the repeated part
BLEND = 1_600

with wave.open(sys.argv[1]) as w:
    assert (w.getnchannels(), w.getsampwidth(), w.getframerate()) == (1, 2, RATE)
    s = [float(v) for v in array.array("h", w.readframes(-1))]
assert len(s) > LOOP_FROM + LONGEST + 800, "too short"

# Even out the loudness of the held part, or every repeat would pulse.
half = 1_600
squares = [0.0]
for v in s:
    squares.append(squares[-1] + v * v)
def level(i):
    a, b = max(0, i - half), min(len(s), i + half)
    return math.sqrt((squares[b] - squares[a]) / (b - a)) + 1.0
goal = level(LOOP_FROM)
s = [v * (goal / level(i)) ** min(1.0, max(0.0, (i - LOOP_FROM / 2) / (LOOP_FROM / 2))) for i, v in enumerate(s)]

# Where does the sound look most like it does at LOOP_FROM?
def alike(end, step):
    x = s[LOOP_FROM - BLEND:LOOP_FROM:step]
    y = s[end - BLEND:end:step]
    return sum(a * b for a, b in zip(x, y)) / math.sqrt(sum(b * b for b in y) + 1.0)
ends = range(LOOP_FROM + SHORTEST, LOOP_FROM + LONGEST)
rough = max(ends[::3], key=lambda e: alike(e, 5))
end = max(range(rough - 4, rough + 5), key=lambda e: alike(e, 1))
fit = alike(end, 1) / math.sqrt(sum(a * a for a in s[LOOP_FROM - BLEND:LOOP_FROM]))
for i in range(BLEND):
    t = (i + 1) / BLEND
    s[end - BLEND + i] = s[end - BLEND + i] * (1 - t) + s[LOOP_FROM - BLEND + i] * t

with wave.open(sys.argv[2], "w") as w:
    w.setnchannels(1)
    w.setsampwidth(2)
    w.setframerate(RATE)
    w.writeframes(array.array("h", (max(-32_768, min(32_767, round(v))) for v in s[:end])).tobytes())
print(f"{sys.argv[2]}: repeats after {(end - LOOP_FROM) / RATE:.2f} s, match {fit:.3f}")
