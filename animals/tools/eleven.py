"""Speak sentences with Eleven v4 on Higgsfield, for the gen-voices.py of the games.

Needs the `higgsfield` command (signed in) and ffmpeg. Every recording is paid
for (about 0.23 credits), so they are kept in $RAW and used again; naming a clip
on the command line buys it anew.
"""
import concurrent.futures as cf
import json, os, pathlib, re, subprocess, sys, tempfile, urllib.request

LEVEL = pathlib.Path(__file__).resolve().parent / "level.sh"
# They take turns, so that each thing is heard in more than one voice.
VOICES = ["Gracie", "Pixie", "Archie"]
ITALIAN_VOICES = ["Gracie", "Leo"]
# Names of Italian clips start with this. It is also their folder.
ITALIAN = "it/"


def higgsfield(*args):
    r = subprocess.run(["higgsfield", *args, "--json"], capture_output=True, text=True, stdin=subprocess.DEVNULL)
    if r.returncode:
        raise RuntimeError((r.stdout + r.stderr).strip()[:300])
    return json.loads(r.stdout)


def results(o, inside=False):
    """The addresses of what was made (not of the voice's own demo, which is listed too)."""
    if isinstance(o, dict):
        for k, v in o.items():
            yield from results(v, inside or "result" in k.lower())
    elif isinstance(o, list):
        for v in o:
            yield from results(v, inside)
    elif inside and isinstance(o, str) and re.search(r"^https.*\.(wav|mp3|ogg|flac|m4a)", o):
        yield o


def to_peak(wav):
    """Raise the peak to -1.5 dB."""
    said = subprocess.run(["ffmpeg", "-hide_banner", "-i", wav, "-af", "volumedetect", "-f", "null", "-"],
                          capture_output=True, text=True).stderr
    gain = -1.5 - float(re.search(r"max_volume: (.*) dB", said)[1])
    out = wav.with_suffix(".tmp.wav")
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", wav, "-af", f"volume={gain}dB", "-c:a", "pcm_s16le",
                    "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact", out], check=True)
    out.replace(wav)


def to_level(wav):
    """As loud as each other and as the animals."""
    subprocess.run([LEVEL, wav], check=True)


def record(raw, wav, sentence, voice_id, again, loudness, rate):
    if again or not raw.exists():
        said = [{"text": sentence, "voice_id": voice_id, "voice_type": "preset"}]
        job = higgsfield("generate", "create", "elevenlabs_v4", "--dialogue", json.dumps(said), "--wait")
        ask = urllib.request.Request(next(results(job)), headers={"User-Agent": "curl/8"})
        data = urllib.request.urlopen(ask, timeout=60).read()
        raw.write_bytes(data)
    # Trim silence at both ends, even out the level, convert to mono.
    trim = "silenceremove=start_periods=1:start_threshold=-45dB:start_silence=0.02"
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-i", raw, "-af",
         f"{trim},areverse,{trim},areverse,acompressor=threshold=-24dB:ratio=3:attack=5:release=80,"
         "afade=t=in:d=0.005,apad=pad_dur=0.03",
         "-ar", str(rate), "-ac", "1", "-c:a", "pcm_s16le", wav], check=True)
    loudness(wav)


def turn(name, n):
    """The voice whose turn it is, in the language of the clip."""
    voices = ITALIAN_VOICES if name.startswith(ITALIAN) else VOICES
    return voices[n % len(voices)]


def main(script, lines, voice, loudness=to_level, folder="voices", rate=16000):
    """`lines`: file name to sentence; `voice`: file name to the name of the voice."""
    game = pathlib.Path(script).resolve().parents[1]
    out = game / "assets" / folder
    keep = pathlib.Path(os.environ.get("RAW", tempfile.gettempdir() + "/voices")) / game.name
    for folder in (out, keep):
        (folder / ITALIAN).mkdir(parents=True, exist_ok=True)
    listed = higgsfield("voices", "list")
    listed = listed if isinstance(listed, list) else next(v for v in listed.values() if isinstance(v, list))
    ids = {v["name"]: v["id"] for v in listed if v["name"] in VOICES + ITALIAN_VOICES}
    names = sys.argv[1:] or list(lines)
    failed = 0
    with cf.ThreadPoolExecutor(5) as pool:  # the plan allows six at a time
        jobs = {}
        for n in names:
            raw = keep / f"{n}.{voice(n)}"
            jobs[pool.submit(record, raw, out / f"{n}.wav", lines[n], ids[voice(n)], bool(sys.argv[1:]),
                             loudness, rate)] = n
        for job in cf.as_completed(jobs):
            if job.exception():
                failed += 1
                print(f"{jobs[job]}: {job.exception()}", file=sys.stderr)
    print(f"{len(names) - failed} of {len(names)} made")
    sys.exit(failed > 0)
