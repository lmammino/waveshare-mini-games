#!/usr/bin/env python3
"""Regenerate the spoken colour names in sand/assets/voices with Eleven v4 on Higgsfield.

    sand/tools/gen-voices.py            # everything (about 4 credits)
    sand/tools/gen-voices.py red blue   # only these, recorded anew

See animals/tools/eleven.py for what it needs. File names must match
sand/src/palette.rs.
`gen-voices.sh` makes the same clips for free on this computer, with less feeling.
"""
import pathlib, sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[2] / "animals/tools"))
import eleven

COLORS = "red orange yellow green blue purple pink white".split()

# What is in [brackets] says how to speak and isn't spoken.
LINES = {c: f"[happily] {c.capitalize()}!" for c in COLORS}
COLORS_IT = "rosso arancione giallo verde blu viola rosa bianco".split()
LINES |= {f"it/{c}": f"[happily] {it.capitalize()}!" for c, it in zip(COLORS, COLORS_IT, strict=True)}


def voice(name):
    return eleven.turn(name, COLORS.index(name.removeprefix(eleven.ITALIAN)))


if __name__ == "__main__":
    eleven.main(__file__, LINES, voice, eleven.to_peak)
