#!/usr/bin/env bash
# Regenerate the spoken sentences in feed/assets/voices.
#
#   feed/tools/gen-voices.sh                           # default voice
#   VOICE="Fairy Godmother" feed/tools/gen-voices.sh   # `ollama show phonon` lists voices
#
# Needs ollama with the phonon model, and ffmpeg. The names and the number of
# sentences must match feed/src/menu.rs.
set -euo pipefail

VOICE="${VOICE:-default}"
cd "$(dirname "$0")/.."
LEVEL=../animals/tools/level.sh
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

say() { # file, text
    ollama run phonon --voice "$VOICE" "$2" >"$TMP/raw.wav" </dev/null
    # Trim silence at both ends, even out the level, convert to 16 kHz mono.
    local trim="silenceremove=start_periods=1:start_threshold=-45dB:start_silence=0.02"
    ffmpeg -v error -y -i "$TMP/raw.wav" \
        -af "$trim,areverse,$trim,areverse,acompressor=threshold=-24dB:ratio=3:attack=5:release=80,afade=t=in:d=0.005,apad=pad_dur=0.03" \
        -ar 16000 -ac 1 -c:a pcm_s16le "assets/voices/$1.wav"
}

for food in apple banana carrot strawberry watermelon bread cheese cookie corn broccoli pear orange; do
    name="$(tr '[:lower:]' '[:upper:]' <<<"${food:0:1}")${food:1}"
    say "$food.1" "Yum! $name!"
    say "$food.2" "Mmm! Yummy $food!"
done
for animal in cow pig dog cat monkey rabbit bear lion panda; do
    say "$animal.1" "The $animal is hungry!"
    say "$animal.2" "Can you feed the $animal?"
done
say thanks.1 "Thank you! That was yummy!"
say thanks.2 "All gone! Thank you!"
say thanks.3 "Yay! My tummy is full!"
say more.1 "More, please!"
say more.2 "I'm hungry!"
say more.3 "Hee hee! That tickles!"

# As loud as each other and as the animal game.
printf '%s\0' assets/voices/*.wav | xargs -0 -n 6 -P 6 "$LEVEL"
