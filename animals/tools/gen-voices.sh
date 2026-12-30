#!/usr/bin/env bash
# Regenerate the spoken sentences in animals/assets/voices.
#
#   animals/tools/gen-voices.sh                           # default voice
#   VOICE="Fairy Godmother" animals/tools/gen-voices.sh   # `ollama show phonon` lists voices
#
# Needs ollama with the phonon model, and ffmpeg. Run tools/gen-sounds.sh
# afterwards, because it appends the animal's name to its sound.
#
# Toddlers pick up the last word of a sentence best, so most end in the name.
# The number of sentences must match HELLOS in animals/src/zoo.rs.
set -euo pipefail

VOICE="${VOICE:-default}"
OUT="$(cd "$(dirname "$0")/.." && pwd)/assets/voices"
LEVEL="$(cd "$(dirname "$0")" && pwd)/level.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$OUT"

ANIMALS="${*:-cow horse pig sheep dog cat duck rooster frog goat donkey owl mouse monkey chick bat fly crab elephant giraffe kangaroo dolphin badger bird deer}"

say() { # file, text
    ollama run phonon --voice "$VOICE" "$2" >"$TMP/raw.wav" </dev/null
    # Trim silence at both ends, even out the level, convert to 16 kHz mono.
    local trim="silenceremove=start_periods=1:start_threshold=-45dB:start_silence=0.02"
    ffmpeg -v error -y -i "$TMP/raw.wav" \
        -af "$trim,areverse,$trim,areverse,acompressor=threshold=-24dB:ratio=3:attack=5:release=80,afade=t=in:d=0.005,apad=pad_dur=0.03" \
        -ar 16000 -ac 1 -c:a pcm_s16le "$TMP/trim.wav"
    "$LEVEL" "$TMP/trim.wav"
    cp "$TMP/trim.wav" "$OUT/$1.wav"
}

for name in $ANIMALS; do
    case "$name" in [aeiou]*) a=an ;; *) a=a ;; esac
    say "$name.1" "This is $a $name."
    say "$name.2" "Here comes the $name!"
    say "$name.3" "A funny little $name appeared!"
    say "$name.4" "Look! It's $a $name!"
    say "$name.5" "Hello, little $name!"
    say "$name.6" "Peekaboo! It's $a $name!"
    say "$name.name" "$(tr '[:lower:]' '[:upper:]' <<<"${name:0:1}")${name:1}!"
    echo "$name"
done
