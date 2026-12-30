#!/usr/bin/env bash
# Prepare the recorded notes and the spoken names in music/assets/sounds:
# trimmed to start at once, equally loud, 32 kHz mono.
#
#   music/tools/gen-sounds.sh           # everything
#   music/tools/gen-sounds.sh notes     # only the recorded notes
#   VOICE="Fairy Godmother" music/tools/gen-sounds.sh
#
# Needs ffmpeg and python3, and ollama with the phonon model for the names.
# The names in use were made by tools/gen-voices.py instead.
set -euo pipefail

VOICE="${VOICE:-default}"
cd "$(dirname "$0")/../assets"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p sounds

loudness() { # LUFS; short clips are padded because the meter works in blocks of 400 ms
    ffmpeg -hide_banner -nostats -i "$1" -af "aresample=48000,adelay=400,apad=pad_dur=0.5,ebur128" -f null - 2>&1 |
        sed -n 's/^ *I: *\(.*\) LUFS/\1/p' | tail -1
}

finish() { # in, out, LUFS, filters
    ffmpeg -v error -y -i "$1" -af "$4" -ar 32000 -ac 1 -c:a pcm_f32le "$TMP/a.wav"
    local gain
    gain="$(awk -v t="$3" -v l="$(loudness "$TMP/a.wav")" 'BEGIN { print t - l }')"
    ffmpeg -v error -y -i "$TMP/a.wav" -af "volume=${gain}dB,alimiter=limit=0.89:level=false:attack=1:release=40:latency=true" \
        -ar 32000 -ac 1 -c:a pcm_s16le -map_metadata -1 -fflags +bitexact -flags:a +bitexact "sounds/$2.wav"
    echo "$2: $(loudness "sounds/$2.wav") LUFS"
}

START="silenceremove=start_periods=1:start_threshold=-32dB:start_silence=0.003,afade=t=in:d=0.001"
for n in C4 Db4 D4 Eb4 E4 F4 Gb4 G4; do
    finish "recordings/piano.$n.flac" "piano.$n" -20 "volume=20dB,highpass=f=120,$START,atrim=0:2.8,afade=t=out:st=0.6:d=2.2:curve=qsin"
done
for n in C5 D5 E5 G5 A5 C6; do
    finish "recordings/xylophone.$n.flac" "xylophone.$n" -20 "volume=20dB,highpass=f=300,$START,atrim=0:1.0,afade=t=out:st=0.4:d=0.6"
done
for n in C5 D5 E5 G5 A5 C6; do
    finish "recordings/bell.$n.flac" "bell.$n" -20 "volume=10dB,highpass=f=300,$START,atrim=0:2.6,afade=t=out:st=0.8:d=1.8:curve=qsin"
done
finish recordings/cymbal.flac cymbal -20 "highpass=f=250,$START,atrim=0:2.6,afade=t=out:st=0.4:d=2.2:curve=qsin"
for n in C4 D4 E4 G4 A4 C5; do
    finish "recordings/trumpet.$n.flac" "trumpet.$n" -21 "volume=12dB,highpass=f=150,$START,atrim=0:2.1"
    python3 ../tools/loop.py "sounds/trumpet.$n.wav" "$TMP/loop.wav"
    mv "$TMP/loop.wav" "sounds/trumpet.$n.wav"
done

[[ "${1:-}" != notes ]] || exit 0

say() { # name, text
    ollama run phonon --voice "$VOICE" "$2" >"$TMP/raw.wav" </dev/null
    local trim="silenceremove=start_periods=1:start_threshold=-45dB:start_silence=0.02"
    finish "$TMP/raw.wav" "$1" -17 "$trim,areverse,$trim,areverse,acompressor=threshold=-24dB:ratio=3:attack=5:release=80"
}
say piano "Piano!"
say xylophone "Xylophone!"
say guitar "Guitar!"
# Spelled as it sounds, or it might be read like the fish.
say bass "Base guitar!"
say maracas "Maracas!"
say drums "Drums!"
say bells "Bells!"
say trumpet "Trumpet!"
say harp "Harp!"
say bongos "Bongos!"
say handpan "Hand pan!"
