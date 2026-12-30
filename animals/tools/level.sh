#!/usr/bin/env bash
# Bring WAV files to the same perceived loudness, in place.
#
#   animals/tools/level.sh file.wav...
#
# gen-voices.sh and gen-sounds.sh call this for every clip, so that no animal
# is louder than another or than the voice. Needs ffmpeg.
set -euo pipefail

TARGET=-17 # LUFS (EBU R128)
PEAK=0.84  # -1.5 dBFS

loudness() {
    # The meter works in blocks of 400 ms: pad short clips. Its gate ignores the silence.
    ffmpeg -hide_banner -nostats -i "$1" -af "aresample=48000,adelay=400,apad=pad_dur=0.5,ebur128" -f null - 2>&1 |
        sed -n 's/^ *I: *\(.*\) LUFS/\1/p' | tail -1
}

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
for f in "$@"; do
    gain=0
    # Limiting the peaks takes away a little loudness: correct for that.
    cp "$f" "$TMP/out.wav"
    for _ in 1 2 3 4 5; do
        off="$(awk -v t="$TARGET" -v l="$(loudness "$TMP/out.wav")" 'BEGIN { print t - l }')"
        awk -v o="$off" 'BEGIN { exit !(o < 0.2 && o > -0.2) }' && break
        gain="$(awk -v g="$gain" -v o="$off" 'BEGIN { print g + o }')"
        ffmpeg -v error -y -i "$f" \
            -af "volume=${gain}dB:precision=double,aresample=48000,alimiter=limit=$PEAK:level=false:attack=2:release=40:latency=true,aresample=16000" \
            -ar 16000 -ac 1 -c:a pcm_s16le -map_metadata -1 -fflags +bitexact -flags:a +bitexact "$TMP/out.wav"
    done
    cp "$TMP/out.wav" "$f"
done
