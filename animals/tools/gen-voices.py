#!/usr/bin/env python3
"""Regenerate the spoken sentences in animals/assets/voices with Eleven v4 on Higgsfield.

    animals/tools/gen-voices.py            # everything (about 40 credits)
    animals/tools/gen-voices.py cow.1 cow.name   # only these, recorded anew

See animals/tools/eleven.py for what it needs. Run tools/gen-sounds.sh
afterwards, because it appends the name to the sound. The number of sentences must
match HELLOS in animals/src/zoo.rs.
`gen-voices.sh` makes the same clips for free on this computer, with less feeling.
"""
import pathlib, sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[2] / "animals/tools"))
import eleven

ANIMALS = """cow horse pig sheep dog cat duck rooster frog goat donkey owl mouse monkey chick bat fly
crab elephant giraffe kangaroo dolphin badger bird deer""".split()

# File: sentence. What is in [brackets] says how to speak and isn't spoken.
# Toddlers pick up the last word of a sentence best, so most end in the name.
LINES = {}
for name in ANIMALS:
    a = "an" if name[0] in "aeiou" else "a"
    LINES[f"{name}.1"] = f"[warmly] This is {a} {name}."
    LINES[f"{name}.2"] = f"[excited] Here comes the {name}!"
    LINES[f"{name}.3"] = f"[playfully] A funny little {name} appeared!"
    LINES[f"{name}.4"] = f"[excited] Look! It's {a} {name}!"
    LINES[f"{name}.5"] = f"[warmly] Hello, little {name}!"
    LINES[f"{name}.6"] = f"[playfully] Peekaboo! It's {a} {name}!"
    LINES[f"{name}.name"] = f"[happily] {name.capitalize()}!"


def voice(name):
    animal, n = name.split(".")
    turn = 6 if n == "name" else int(n) - 1
    return eleven.VOICES[(ANIMALS.index(animal) + turn) % len(eleven.VOICES)]


if __name__ == "__main__":
    eleven.main(__file__, LINES, voice)
