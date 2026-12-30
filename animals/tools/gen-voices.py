#!/usr/bin/env python3
"""Regenerate the spoken sentences in animals/assets/voices with Eleven v4 on Higgsfield.

    animals/tools/gen-voices.py            # everything (about 80 credits)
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
import italian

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

    this, funny, appeared = ("Questa", "buffa buffa", "apparsa") if italian.is_feminine(name) else ("Questo", "buffo buffo", "apparso")
    it, un = italian.NAMES[name], italian.a(name)
    LINES[f"it/{name}.1"] = f"[warmly] {this} è {un}."
    LINES[f"it/{name}.2"] = f"[excited] Arriva {italian.the(name)}!"
    LINES[f"it/{name}.3"] = f"[playfully] È {appeared} {un} {funny}!"
    LINES[f"it/{name}.4"] = f"[excited] Guarda! È {un}!"
    LINES[f"it/{name}.5"] = f"[warmly] Ciao, {it}!"
    LINES[f"it/{name}.6"] = f"[playfully] Cucù! È {un}!"
    LINES[f"it/{name}.name"] = f"[happily] {it.capitalize()}!"


def voice(name):
    animal, n = name.removeprefix(eleven.ITALIAN).split(".")
    sentence = 6 if n == "name" else int(n) - 1
    return eleven.turn(name, ANIMALS.index(animal) + sentence)


if __name__ == "__main__":
    eleven.main(__file__, LINES, voice)
