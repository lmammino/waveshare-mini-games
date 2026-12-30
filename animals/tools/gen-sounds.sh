#!/usr/bin/env bash
# Cut the recordings in animals/assets/recordings to the best few seconds, even
# out their loudness and append the animal's name: "Moo! ... Cow!".
#
#   animals/tools/gen-sounds.sh [animal...]
#
# Needs ffmpeg, and the names made by tools/gen-voices.py.
set -euo pipefail

cd "$(dirname "$0")/../assets"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p sounds

# name : start and end in seconds : recordings, played one after the other : extra filter
CUTS=(
    "cow:0.1:2.15:cow.ogg"
    "horse:0.7:2.9:horse.oga"
    "pig:0:1:pig1.ogg pig2.ogg pig3.ogg pig1.ogg"
    "sheep:5.5:7.2:sheep.ogg"
    "dog:0.15:2.4:dog.ogg"
    "cat:0:1.3:cat.wav"
    "duck:0.29:1.52:duck.wav"
    "rooster:2.85:5.45:rooster.ogg"
    "frog:0:2.2:frog.oga"
    "goat:4.1:5.4:goat.ogg"
    "donkey:3.8:7.4:donkey.ogg"
    # Hooting is too low for the small speaker: play it half an octave higher.
    "owl:2.2:5.1:owl.mp3:lowpass=f=700,lowpass=f=700,afftdn=nr=30:nt=w,aresample=48000,asetrate=70000,aresample=48000"
    "mouse:0.3:0.49:mouse.flac mouse.flac mouse.flac"
    "monkey:2.55:4.85:monkey.wav"
    "chick:0:0.85:chick.wav chick.wav"
    "bat:0.4:2.4:bat.wav:highpass=f=3000"
    "fly:2.5:4.05:fly.wav"
    # Made by tools/gen-effects.py.
    "crab:0:1.5:crab.wav"
    "elephant:0.15:1.5:elephant.wav"
    # A real hum, but at 100 Hz: three times higher and as long as before.
    "giraffe:0.7:2.1:giraffe.oga:lowpass=f=700,aresample=48000,asetrate=144000,aresample=48000,atempo=0.5,atempo=0.6667"
    # Made by tools/gen-effects.py.
    "kangaroo:0:1.9:kangaroo.wav"
    # Higher and faster: the recording sounds slowed down.
    "dolphin:0.2:4.4:dolphin.wav:aresample=48000,asetrate=86400,aresample=48000"
    "badger:3.9:6.45:badger.ogg"
    "bird:25.1:27.8:bird.ogg"
    "deer:36.05:37.55:deer.ogg"
)

peak() { ffmpeg -hide_banner -i "$1" -af volumedetect -f null - 2>&1 | sed -n 's/.*max_volume: \(.*\) dB/\1/p'; }

for cut in "${CUTS[@]}"; do
    IFS=: read -r name from to files extra <<<"$cut"
    [[ $# -eq 0 || " $* " == *" $name "* ]] || continue
    i=0
    : >"$TMP/list"
    for f in $files; do
        i=$((i + 1))
        # The board's speaker cannot play rumble, and it only costs loudness.
        ffmpeg -v error -y -ss "$from" -to "$to" -i "recordings/$f" \
            -af "${extra:+$extra,}highpass=f=180,afftdn=nr=12,afade=t=in:d=0.02,areverse,afade=t=in:d=0.06,areverse,apad=pad_dur=0.12" \
            -ar 16000 -ac 1 "$TMP/$i.wav"
        echo "file '$TMP/$i.wav'" >>"$TMP/list"
    done
    ffmpeg -v error -y -f concat -safe 0 -i "$TMP/list" "$TMP/a.wav"
    # Bring everything to full scale first, so that the thresholds below fit.
    ffmpeg -v error -y -i "$TMP/a.wav" -af "volume=$(awk -v p="$(peak "$TMP/a.wav")" 'BEGIN { print -1 - p }')dB" "$TMP/b.wav"
    ffmpeg -v error -y -i "$TMP/b.wav" -c:a pcm_s16le "$TMP/c.wav"
    # As loud as the voice and all the others, so that none is startling.
    ../tools/level.sh "$TMP/c.wav"
    ffmpeg -v error -y -i "$TMP/c.wav" -i "voices/$name.name.wav" -filter_complex \
        "[0]apad=pad_dur=0.2[s];[s][1]concat=n=2:v=0:a=1" \
        -ar 16000 -ac 1 -c:a pcm_s16le -map_metadata -1 -fflags +bitexact -flags:a +bitexact "sounds/$name.wav"
    echo "$name: $(ffprobe -v error -show_entries format=duration -of csv=p=0 "sounds/$name.wav")s"
done
