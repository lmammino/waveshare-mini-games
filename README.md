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
