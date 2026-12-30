#!/usr/bin/env python3
"""Regenerate the spoken sentences in feed/assets/voices with Eleven v4 on Higgsfield.

    feed/tools/gen-voices.py            # everything (about 11 credits)
    feed/tools/gen-voices.py banana.1 more.2   # only these, recorded anew

See animals/tools/eleven.py for what it needs. The names and the number of
sentences must match feed/src/menu.rs.
`gen-voices.sh` makes the same clips for free on this computer, with less feeling.
"""
import pathlib, sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[2] / "animals/tools"))
import eleven

FOODS = "apple banana carrot strawberry watermelon bread cheese cookie corn broccoli pear orange".split()
ANIMALS = "cow pig dog cat monkey rabbit bear lion panda".split()

# File: sentence. What is in [brackets] says how to speak and isn't spoken.
LINES = {}
for f in FOODS:
    LINES[f"{f}.1"] = f"[excited] Yum! {f.capitalize()}!"
    LINES[f"{f}.2"] = f"[happily] Mmm! Yummy {f}!"
for a in ANIMALS:
    LINES[f"{a}.1"] = f"[warmly] The {a} is hungry!"
    LINES[f"{a}.2"] = f"[playfully] Can you feed the {a}?"
LINES |= {
    "thanks.1": "[happily] Thank you! That was yummy!",
    "thanks.2": "[happily] All gone! Thank you!",
    "thanks.3": "[excited] Yay! My tummy is full!",
    "more.1": "[playfully] More, please!",
    "more.2": "[playfully] I'm hungry!",
    "more.3": "[giggles] Hee hee! That tickles!",
}


def voice(name):
    """The voices take turns, so that each food and animal is heard in two of them."""
    what, n = name.split(".")
    group = next((g for g in (FOODS, ANIMALS) if what in g), [what])
    return eleven.VOICES[(group.index(what) + int(n) - 1) % len(eleven.VOICES)]


if __name__ == "__main__":
    eleven.main(__file__, LINES, voice)
