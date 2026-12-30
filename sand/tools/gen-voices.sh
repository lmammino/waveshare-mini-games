#!/usr/bin/env bash
# Regenerate the spoken colour names in sand/assets/voices.
#
#   sand/tools/gen-voices.sh                           # default voice
#   VOICE="Fairy Godmother" sand/tools/gen-voices.sh   # `ollama show phonon` lists voices
#
# Needs ollama with the phonon model, and ffmpeg. File names must match
# sand/src/palette.rs; to use other words, change only what is spoken.
set -euo pipefail

VOICE="${VOICE:-default}"
OUT="$(cd "$(dirname "$0")/.." && pwd)/assets/voices"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# file name : spoken text
WORDS=(red:Red orange:Orange yellow:Yellow green:Green blue:Blue purple:Purple pink:Pink white:White)

for entry in "${WORDS[@]}"; do
    name="${entry%%:*}"
    ollama run phonon --voice "$VOICE" "${entry#*:}" >"$TMP/$name.raw.wav" </dev/null

    # Trim silence at both ends, even out the level, convert to 16 kHz mono.
    trim="silenceremove=start_periods=1:start_threshold=-45dB:start_silence=0.02"
    ffmpeg -v error -y -i "$TMP/$name.raw.wav" \
        -af "$trim,areverse,$trim,areverse,acompressor=threshold=-24dB:ratio=3:attack=5:release=80,afade=t=in:d=0.005,apad=pad_dur=0.03" \
        -ar 16000 -ac 1 "$TMP/$name.trim.wav"

    # Raise the peak to -1.5 dB: the board's speaker is tiny.
    peak="$(ffmpeg -hide_banner -i "$TMP/$name.trim.wav" -af volumedetect -f null - 2>&1 | sed -n 's/.*max_volume: \(.*\) dB/\1/p')"
    gain="$(awk -v p="$peak" 'BEGIN { print -1.5 - p }')"
    ffmpeg -v error -y -i "$TMP/$name.trim.wav" -af "volume=${gain}dB" \
        -c:a pcm_s16le -map_metadata -1 -fflags +bitexact -flags:a +bitexact "$OUT/$name.wav"
    echo "$name: $(ffprobe -v error -show_entries format=duration -of csv=p=0 "$OUT/$name.wav")s"
done
