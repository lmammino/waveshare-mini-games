#!/bin/sh
# Draw assets/menu.png, assets/glyphs.png and assets/settings.png from menu.html. Needs Chrome and ImageMagick.
set -e
cd "$(dirname "$0")/.."
chrome="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$chrome" --headless=new --user-data-dir="$work/profile" --allow-file-access-from-files --hide-scrollbars \
    --force-device-scale-factor=1 --window-size=368,800 --screenshot="$work/all.png" "file://$PWD/tools/menu.html" 2>/dev/null
magick "$work/all.png" -crop 368x448+0+0 +repage -alpha off -depth 8 -strip PNG24:assets/menu.png
# White on black: the brightness is the opacity. 13 glyphs of 24 x 32.
magick "$work/all.png" -crop 312x32+0+448 +repage -alpha off -colorspace Gray -depth 8 -strip PNG24:assets/glyphs.png
magick "$work/all.png" -crop 280x168+0+508 +repage -alpha off -colorspace Gray -depth 8 -strip PNG24:assets/settings.png
