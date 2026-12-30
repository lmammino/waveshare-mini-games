# Rust launcher + apps for the Waveshare ESP32-S3-Touch-AMOLED-1.8

Bare-metal (`no_std`) Rust for the [Waveshare ESP32-S3-Touch-AMOLED-1.8](https://docs.waveshare.com/ESP32-S3-Touch-AMOLED-1.8)
using [esp-hal](https://github.com/esp-rs/esp-hal) 1.1, [Embassy](https://embassy.dev) via `esp-rtos`,
the [display-driver](https://github.com/decaday/display-driver) CO5300 panel driver and
[embedded-graphics](https://github.com/embedded-graphics/embedded-graphics).

The UI is a small "launcher + apps" shell that runs unchanged on the board and in a desktop window:

| Launcher | Clock | Tilt | Settings |
| --- | --- | --- | --- |
| ![](docs/screenshots/apps.png) | ![](docs/screenshots/clock.png) | ![](docs/screenshots/tilt.png) | ![](docs/screenshots/settings.png) |

## Layout

```
ui/        portable no_std crate: shell, launcher, apps, gesture detection. No hardware code.
sand/      portable no_std crate: the sand toy (simulation, shake detection, voice clips).
animals/   portable no_std crate: the animal game (pictures, animation, sounds).
music/     portable no_std crate: the musical instruments (sound engine, touch, pictures).
feed/      portable no_std crate: the feeding game (animals, food, sounds).
sprites/   no_std crate: stretching pictures, shared by the animal and feeding games.
games/     portable no_std crate: the menu of the kids' games, with the battery status.
pack/      no_std crate: packing of pictures and sounds (exact, or voices slightly rounded), so that all games fit in flash.
firmware/  esp-hal crate: pin map, QSPI/DMA glue, I2C sensor readers, `launcher` binary + examples.
sim/       std crate: runs `ui` in an SDL2 window, mouse = finger. Also renders screenshots.
```

`ui::Shell` is the integration point. The platform feeds it `TouchEvent`s and an `Env`
(uptime, RTC time, battery, accelerometer) and asks it to draw into any `embedded-graphics`
`DrawTarget<Color = Rgb565>`. It answers with `Action`s the platform must perform (currently
just `SetBrightness`). Adding an app means implementing `ui::apps::App` and adding a tile in
`ui/src/apps/launcher.rs` and a variant in `ui::Screen`.

Navigation: tap a tile to open an app; swipe right or tap `<` in the status bar to go back.

## Setup (once)

```sh
cargo install espup espflash
espup install --targets esp32s3
brew install sdl2            # simulator only
```

`espup` writes `~/export-esp.sh`, which puts the Xtensa GCC linker on `PATH`. Source it in every
shell you build firmware from (for fish, `source ~/export-esp.fish`).

The workspace mixes two toolchains, so **run cargo from inside the crate directory**: `firmware/`
carries its own `rust-toolchain.toml` (the `esp` channel) and `.cargo/config.toml` (Xtensa target);
`ui/` and `sim/` build with your default stable toolchain.

## Run on the desktop

```sh
cd sim
cargo run                          # SCALE=2 cargo run for a bigger window
cargo run -- screenshots out/      # headless: one PNG per screen
cd ../ui && cargo test             # unit tests for gestures / hit-testing
```

Keys in the window: arrows tilt the virtual IMU, Space levels it, C toggles charging,
B cycles the battery level, Esc quits.

## Run on the board

```sh
cd firmware
source ~/export-esp.sh             # or ~/export-esp.fish
cargo run --bin launcher           # the launcher + apps
cargo run --example hello          # plain display smoke test
cargo run --example i2c_scan       # lists I2C devices, reports V1 vs V2
```

`cargo run` builds, flashes over the USB-C port (`/dev/cu.usbmodem*`) and opens a `defmt` serial
monitor. `Ctrl-C` exits the monitor, `Ctrl-R` resets the chip.

## All games together (for kids)

A menu that starts the four games below, and shows the battery. **Press both side buttons (BOOT and PWR)
together to leave a game.**

**Hold the gear for two seconds to open the settings**: volume, brightness, the language of the voices (English or Italian), and turning the board off. They
apply to all games and stay after a restart. **Press PWR alone for standby**, and again to go on. Standby starts
by itself after 5 minutes without a touch or a movement, and after 10 more minutes the board turns off. PWR starts it again.

![](docs/screenshots/games-settings.png)

| ![](docs/screenshots/games-menu.png) | ![](docs/screenshots/games-charging.png) | ![](docs/screenshots/games-chosen.png) |
| --- | --- | --- |

```sh
firmware/tools/flash-games.sh          # the menu and all games (replaces what is on the board)
firmware/tools/flash-games.sh music    # only one of them, after a change
cd sim && cargo run --bin games        # desktop: click = start, hold the gear = settings, B and C change the battery
```

Each game is a program of its own in its own flash partition (`firmware/partitions-games.csv`). The menu
writes down which one the boot loader should start, and the game erases that note first thing, so any
restart leads back to the menu; see `firmware/src/home.rs`. The menu appears once
BOOT is released. Do not keep holding PWR: the power chip switches the board off after several seconds.

The cards are drawn by `games/tools/draw-menu.sh` from `games/tools/menu.html`. To add a game, add a
partition, a `Game` and a card, and call `home::menu_comes_next`, `home::read_settings` and `home::Buttons` in its binary.

`cargo run --release --bin <game>` still puts a single game on the board. That replaces the menu.

## Sand toy (for kids)

A stand-alone alternative to the launcher. The sand is a small fluid simulation: tilt the board and
it pours and sloshes. Shake the board, or tap the sand to make a little explosion there; both change
the colour and say its name.

| ![](docs/screenshots/sand-blue.png) | ![](docs/screenshots/sand-orange.png) |
| --- | --- |

```sh
cd firmware && cargo run --release --bin sand   # on the board (replaces the launcher until reflashed)
cd sim && cargo run --bin sand                  # desktop: arrows tilt, Space = flat, S = shake, click = tap
cd sand && cargo test
```

The voices in all games were made with Eleven v4 through the `higgsfield` command (paid; `<game>/tools/gen-voices.py`).
The Italian ones are in the folder `it` next to the English ones. The desktop versions speak Italian with
`cargo run --release -p sim --bin animals -- italian`.
For free, but with less feeling, `gen-voices.sh` makes the English ones with the `phonon` model in [Ollama](https://ollama.com).
To use another voice (`ollama show phonon` lists them), run
`VOICE="Fairy Godmother" sand/tools/gen-voices.sh` and rebuild.

Things to tune: `VOLUME`, `BRIGHTNESS` and `to_screen` (tilt axes) in `firmware/src/bin/sand.rs`; shake
sensitivity (`JOLT_G`, `JOLTS`) in `sand/src/shake.rs`; explosions (`TAP_BLAST`, `TAP_RADIUS`,
`SHAKE_BLAST`) in `sand/src/lib.rs`; how the sand flows (`GRAVITY`, `LIVELINESS`) in `sand/src/world.rs`; colours in `sand/src/palette.rs`.

## Animals (for toddlers)

Another stand-alone program. An animal pops up and is introduced ("Here comes the cow!"); touching
the screen anywhere squashes it like jelly and plays its sound and name; shaking brings the next one.
All 25 animals appear once, in random order, before any comes back.

| ![](docs/screenshots/animals-cow.png) | ![](docs/screenshots/animals-frog.png) | ![](docs/screenshots/animals-owl.png) |
| --- | --- | --- |

```sh
cd firmware && cargo run --release --bin animals   # on the board (replaces the launcher until reflashed)
cd sim && cargo run --bin animals                  # desktop: click = tap, Space = next animal, arrows tilt
cd animals && cargo test
```

The sentences are in `animals/tools/gen-voices.py`, the cuts of the recordings in
`animals/tools/gen-sounds.sh`; the game says the name after the sound. Authors and licences are listed in
[`animals/assets/CREDITS.md`](animals/assets/CREDITS.md). Things to tune: `VOLUME` and `BRIGHTNESS`
in `firmware/src/bin/animals.rs`, shake sensitivity in `animals/src/shake.rs`, animation in
`Game::animate` in `animals/src/lib.rs`.

## Music (for toddlers)

Another stand-alone program, held sideways: piano, xylophone, guitar, bass, maracas,
drums, bells, trumpet, harp, bongos and handpan. Touching plays, sliding strums or runs along the keys, and shaking brings the next instrument and says its name.
The picture turns around when the board does.

| ![](docs/screenshots/music-piano.png) | ![](docs/screenshots/music-xylophone.png) | ![](docs/screenshots/music-guitar.png) |
| --- | --- | --- |
| ![](docs/screenshots/music-bass.png) | ![](docs/screenshots/music-maracas.png) | ![](docs/screenshots/music-drums.png) |
| ![](docs/screenshots/music-bells.png) | ![](docs/screenshots/music-trumpet.png) | ![](docs/screenshots/music-harp.png) |
| ![](docs/screenshots/music-bongos.png) | ![](docs/screenshots/music-handpan.png) | |

```sh
cd firmware && cargo run --release --bin music   # on the board (replaces what is on it until reflashed)
cd sim && cargo run --release --bin music        # desktop: click and drag, Space = next instrument
cd music && cargo test
```

The piano, xylophone, bells, trumpet and cymbal are recordings; the strings, drums, handpan and maracas are
simulated while they play. A trumpet note lasts as long as the finger stays, up to 7 seconds. Sound is
computed in an interrupt (`audio::run_live`), at most 24 ms ahead, so that drawing never delays a note.
The touch controller reports one finger at a time.

Things to tune: `VOLUME` in `firmware/src/bin/music.rs`; tuning and how long strings ring (`GUITAR`,
`BASS`, `HARP`) and the drums (`DRUMS`) in `music/src/synth.rs`; shake sensitivity in `music/src/shake.rs`; the look in
`music/examples/draw-pictures.rs`. Credits are in `music/assets/CREDITS.md`.

## Feed the animals (for toddlers)

Another stand-alone program, "Yum yum" in the menu. A hungry animal sits at a table with three things to eat.
Touching one makes it fly into the animal's mouth: crunch, crunch, "Yum! Banana!" When everything is
gone it says thank you, and the next one comes. Quick fingers can order ahead; every name is still said to the end.
Touching the animal tickles it, and shaking brings the next one.

| ![](docs/screenshots/feed-cow.png) | ![](docs/screenshots/feed-panda.png) | ![](docs/screenshots/feed-monkey.png) |
| --- | --- | --- |

```sh
cd firmware && cargo run --release --bin feed   # on the board, without the menu
cd sim && cargo run --bin feed                  # desktop: click = touch, Space = next animal
cd feed && cargo test
```

Animals, their mouths and the food are listed in `feed/src/menu.rs`; the sentences are in
`feed/tools/gen-voices.py` (Eleven v4 through the `higgsfield` command; paid), and `feed/tools/gen-effects.py` makes the crunching. Credits are in
`feed/assets/CREDITS.md`.

## Hardware

| Part | Chip | Bus / pins |
| --- | --- | --- |
| Display | CO5300 AMOLED 368×448 (V2 boards; original boards use SH8601) | QSPI on SPI2: SCLK GPIO11, D0–D3 GPIO4/5/6/7, CS GPIO12, no reset pin |
| Touch | CST820 @ 0x15 (V2) / FT3168 @ 0x38 (original) | I2C0: SDA GPIO15, SCL GPIO14, INT GPIO21 |
| PMU | AXP2101 @ 0x34 | I2C0 |
| RTC | PCF85063 @ 0x51 | I2C0 |
| IMU | QMI8658 @ 0x6B | I2C0 |
| IO expander | TCA9554 @ 0x20 | I2C0 |
| Audio codec | ES8311 @ 0x18 | I2C0 + I2S (MCLK 16, BCLK 9, WS 45, DOUT 10, DIN 8, PA 46) |
| microSD | SDMMC 1-bit | CLK GPIO2, CMD GPIO1, D0 GPIO3 |

See `firmware/src/board.rs` for the same information in code, and `firmware/src/sensors.rs` for
the tiny register-level readers used for touch, RTC, battery and accelerometer.

## Notes

- The display reset line is not wired to a GPIO; the driver uses the software reset command instead,
  the same as Waveshare's ESP-IDF example.
- A full RGB565 frame is ~330 KB, so the firmware renders in 32-line bands from a small static
  framebuffer. The CO5300 requires every row range written to start and end on even lines.
- The launcher firmware clocks QSPI at 40 MHz (the `hello` example stays at a conservative 10 MHz).
- The factory demo can be restored from Waveshare's repo (`Firmware/`, flash at offset 0x0).

## Licence

The code is under MIT or Apache-2.0, at your choice. The pictures and sounds are not all: they keep the
licences of their authors, listed in [`animals/assets/CREDITS.md`](animals/assets/CREDITS.md),
[`feed/assets/CREDITS.md`](feed/assets/CREDITS.md) and [`music/assets/CREDITS.md`](music/assets/CREDITS.md).
Most animal recordings need attribution, some are share-alike, and the chick, the bat and the dolphin are
for non-commercial use only. The spoken voices, also those in `sand/assets/voices`, were made with Eleven v4 on Higgsfield.
