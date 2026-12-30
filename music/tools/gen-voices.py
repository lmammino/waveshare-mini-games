#!/usr/bin/env python3
"""Regenerate the spoken names of the instruments in music/assets/sounds with Eleven v4 on Higgsfield.

    music/tools/gen-voices.py              # everything (about 6 credits)
    music/tools/gen-voices.py harp bells   # only these, recorded anew

See animals/tools/eleven.py for what it needs. File names must match NAMES in
music/src/synth.rs. `gen-sounds.sh` makes the same clips for free on this
computer, with less feeling; `gen-sounds.sh notes` leaves the names alone.
"""
import pathlib, re, subprocess, sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[2] / "animals/tools"))
import eleven

INSTRUMENTS = "piano xylophone guitar bass maracas drums bells trumpet harp bongos handpan".split()

# What is in [brackets] says how to speak and isn't spoken.
LINES = {i: f"[excited] {i.capitalize()}!" for i in INSTRUMENTS}
# Spelled as it sounds, or it might be read like the fish.
LINES["bass"] = "[excited] Base guitar!"
LINES["handpan"] = "[excited] Hand pan!"

INSTRUMENTS_IT = """pianoforte xilofono chitarra basso maracas batteria campanelle tromba arpa bonghi
handpan""".split()
LINES |= {f"it/{i}": f"[excited] {it.capitalize()}!" for i, it in zip(INSTRUMENTS, INSTRUMENTS_IT, strict=True)}


def voice(name):
    if name == "handpan":
        return "Archie"  # Pixie makes it sound like "hand pen"
    return eleven.turn(name, INSTRUMENTS.index(name.removeprefix(eleven.ITALIAN)))


def to_notes(wav):
    """-17 LUFS, like `finish` in gen-sounds.sh, so that the name fits the notes."""
    said = subprocess.run(["ffmpeg", "-hide_banner", "-nostats", "-i", wav, "-af",
                           "aresample=48000,adelay=400,apad=pad_dur=0.5,ebur128", "-f", "null", "-"],
                          capture_output=True, text=True).stderr
    gain = -17 - float(re.findall(r"^ *I: *(.*) LUFS", said, re.M)[-1])
    out = wav.with_suffix(".tmp.wav")
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", wav, "-af",
                    f"volume={gain}dB,alimiter=limit=0.89:level=false:attack=1:release=40:latency=true",
                    "-ar", "32000", "-ac", "1", "-c:a", "pcm_s16le", "-map_metadata", "-1",
                    "-fflags", "+bitexact", "-flags:a", "+bitexact", out], check=True)
    out.replace(wav)


if __name__ == "__main__":
    eleven.main(__file__, LINES, voice, to_notes, folder="sounds", rate=32000)
