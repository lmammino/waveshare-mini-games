#!/bin/sh
# Build and flash the menu and all games.
#
#   tools/flash-games.sh                 # everything
#   tools/flash-games.sh music           # only what changed
#
# Set PORT if there is more than one board, for example PORT=/dev/cu.usbmodem1101.
set -e
cd "$(dirname "$0")/.."
command -v xtensa-esp32s3-elf-gcc >/dev/null || . "$HOME/export-esp.sh"
[ $# -gt 0 ] || set -- sand animals music feed menu

for part in "$@"; do
    case $part in menu) bin=games ;; sand | animals | music | feed) bin=$part ;; *) echo "unknown: $part" >&2; exit 1 ;; esac
    cargo build --release --bin "$bin"
done
for part in "$@"; do
    case $part in menu) bin=games ;; *) bin=$part ;; esac
    # Forget the chosen game, so that the menu starts.
    espflash flash ${PORT:+--port "$PORT"} --chip esp32s3 --flash-size 16mb --flash-freq 80mhz \
        --partition-table partitions-games.csv --erase-parts otadata --target-app-partition "$part" \
        "../target/xtensa-esp32s3-none-elf/release/$bin"
done
