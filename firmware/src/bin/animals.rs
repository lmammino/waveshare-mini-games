//! Animal names and sounds for toddlers: an animal appears and is introduced, a
//! tap makes it bounce and call, a shake brings the next one. Stand-alone
//! alternative to the `launcher` binary.
//!
//! The game itself lives in the `animals` crate; this binary owns the hardware.
//!
//! ```bash
//! cargo run --release --bin animals
//! ```

#![no_std]
#![no_main]

use defmt::{debug, info, warn};
use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_time::{Duration, Instant, Timer};
use esp_backtrace as _;
use esp_hal::{
    Blocking,
    clock::CpuClock,
    delay::Delay,
    dma::DmaRxBuf,
    dma_buffers, dma_circular_buffers_chunk_size,
    gpio::{Level, Output, OutputConfig},
    i2c::master::{Config as I2cConfig, I2c},
    i2s::master::{I2s, I2sTx},
    interrupt::software::SoftwareInterruptControl,
    psram::{Psram, PsramConfig, PsramMode, SpiRamFreq},
    rng::Rng,
    spi::{
        Mode,
        master::{Config as SpiConfig, Spi},
    },
    time::Rate,
    timer::timg::TimerGroup,
};
use esp_println as _;
use static_cell::{ConstStaticCell, StaticCell};

use display_driver::{
    Area, ColorFormat, DisplayDriver, FrameControl,
    panel::reset::{LCDResetOption, NoResetPin},
};
use display_driver_co5300::{Co5300, spec::AM178Q368448LK_178};
use display_driver_qspi::{QspiConfig, QspiDisplayBus};

use amoled18_firmware::{
    audio, board,
    home::{self, Wish},
    qspi::EspHalQspiDevice,
    sensors,
};
use animals::{Accel, Art, BAND, BAND_BYTES, BANDS, Game, SOUND_SAMPLE_RATE, WIDTH};
use ui::TouchEvent;

/// Time the display needs to be told which band comes next.
const SEND_SETUP: Duration = Duration::from_micros(100);
const FRAME: Duration = Duration::from_millis(33);

const _: () = assert!(SOUND_SAMPLE_RATE == audio::SAMPLE_RATE);
const _: () =
    assert!(WIDTH == board::LCD_WIDTH as usize && animals::HEIGHT == board::LCD_HEIGHT as usize);

static PLAYER: audio::Player<animals::SoundSamples> = audio::Player::new();

esp_bootloader_esp_idf::esp_app_desc!();

#[embassy_executor::task]
async fn audio_task(tx: I2sTx<'static, Blocking>, ring: &'static mut [u8; audio::DMA_BYTES]) {
    audio::run(tx, ring, &PLAYER).await
}

/// Switch the accelerometer from ±2 g to ±8 g: shaking goes well past 2 g.
fn set_accel_range_8g(i2c: &mut I2c<'_, Blocking>) -> bool {
    i2c.write(board::QMI8658_ADDR, &[0x08, 0x00]).is_ok()
        && i2c.write(board::QMI8658_ADDR, &[0x03, 0x25]).is_ok()
        && i2c.write(board::QMI8658_ADDR, &[0x08, 0x01]).is_ok()
}

/// Full scale in g, and how close to it a reading counts as saturated.
const FULL_SCALE_G: f32 = 8.0;
const SATURATED_G: f32 = 7.99;
/// A shake never holds an axis at full scale for this many readings in a row.
const STUCK_READINGS: u32 = 12;

/// Notices accelerometer axes that hang at full scale, which a hard shake can cause.
#[derive(Default)]
struct StuckAxes {
    readings: [u32; 3],
    resets: u32,
}

impl StuckAxes {
    /// Zero the axes that hang. Returns true when it is time to reset the IMU.
    fn filter(&mut self, a: &mut Accel) -> bool {
        let mut reset = false;
        for (n, v) in self.readings.iter_mut().zip([&mut a.x, &mut a.y, &mut a.z]) {
            *n = if v.abs() >= SATURATED_G { *n + 1 } else { 0 };
            if *n >= STUCK_READINGS {
                *v = 0.0;
                // Try again every so often in case one reset was not enough.
                reset |= (*n - STUCK_READINGS).is_multiple_of(40);
            }
        }
        reset
    }
}

/// Soft-reset the IMU and set it up again. It keeps its power when the ESP32
/// restarts, so nothing short of this clears a hung axis.
async fn reset_imu(i2c: &mut I2c<'_, Blocking>) -> bool {
    let sent = i2c.write(board::QMI8658_ADDR, &[0x60, 0xB0]).is_ok();
    Timer::after_millis(20).await;
    sent && sensors::init_imu(i2c) && set_accel_range_8g(i2c)
}

/// Read the accelerometer in its own axes. `sensors::read_accel` assumes ±2 g, hence the factor.
fn read_raw_accel(i2c: &mut I2c<'_, Blocking>) -> Option<Accel> {
    let a = sensors::read_accel(i2c)?;
    const SCALE: f32 = FULL_SCALE_G / 2.0;
    Some(Accel {
        x: a.x * SCALE,
        y: a.y * SCALE,
        z: a.z * SCALE,
    })
}

/// Turn an IMU reading into the direction things fall, in screen axes.
///
/// The IMU sits a quarter turn from the screen: its x axis points up the
/// screen and its y axis right. At rest it reads +1 g on the axis pointing
/// *up*, the opposite of where things fall.
fn to_screen(a: Accel) -> Accel {
    Accel {
        x: -a.y,
        y: a.x,
        z: a.z,
    }
}

#[esp_rtos::main]
async fn main(spawner: Spawner) {
    info!("=== Animals (Waveshare ESP32-S3-Touch-AMOLED-1.8) ===");

    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    // Before the second core, the external RAM and the interrupts are in use.
    let mut flash = peripherals.FLASH;
    home::menu_comes_next(flash.reborrow());
    let settings = home::read_settings(flash);

    let sw_int = SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, sw_int.software_interrupt0);

    // ── I2C: touch, IMU, codec control ────────────────────────────────────
    let mut i2c = I2c::new(
        peripherals.I2C0,
        I2cConfig::default().with_frequency(Rate::from_khz(400)),
    )
    .unwrap()
    .with_sda(peripherals.GPIO15)
    .with_scl(peripherals.GPIO14);

    let mut touch = sensors::Cst820::new();
    if !touch.init(&mut i2c) {
        warn!("CST820 touch did not answer; tapping will not work");
    }
    if !(sensors::init_imu(&mut i2c) && set_accel_range_8g(&mut i2c)) {
        warn!("QMI8658 IMU did not answer; tilting and shaking will not work");
    }

    let mut buttons = home::Buttons::new(peripherals.GPIO0, &mut i2c);

    // ── Audio: I2S first, because the codec needs MCLK to start ───────────
    let (_, _, ring, tx_descriptors) =
        dma_circular_buffers_chunk_size!(0, audio::DMA_BYTES, audio::DMA_CHUNK);
    let i2s_tx = I2s::new(peripherals.I2S0, peripherals.DMA_CH1, audio::i2s_config())
        .unwrap()
        .with_mclk(peripherals.GPIO16)
        .i2s_tx
        .with_bclk(peripherals.GPIO9)
        .with_ws(peripherals.GPIO45)
        .with_dout(peripherals.GPIO8)
        .build(tx_descriptors);
    spawner.spawn(audio_task(i2s_tx, ring).unwrap());
    // Let the audio task run once so the clocks are on.
    Timer::after_millis(20).await;

    // The amplifier stays off until the codec is quiet, to avoid a pop.
    let mut speaker = Level::Low;
    let mut amplifier = Output::new(peripherals.GPIO46, Level::Low, OutputConfig::default());
    match audio::init_codec(&mut i2c, &mut Delay::new(), settings.codec_volume()) {
        Ok(()) if settings.codec_volume() == 0 => {}
        Ok(()) => speaker = Level::High,
        Err(e) => warn!("ES8311 codec did not answer; no sound: {}", e),
    }
    amplifier.set_level(speaker);

    // ── QSPI display ──────────────────────────────────────────────────────
    let (rx_buffer, rx_descriptors, _, _) = dma_buffers!(256, 0);
    let dma_rx_buf = DmaRxBuf::new(rx_descriptors, rx_buffer).unwrap();

    // 8 descriptors cover 8 * 4092 = 32,736 bytes; one band is 32 * 368 * 2 = 23,552.
    static TX_DESCRIPTORS: StaticCell<[esp_hal::dma::DmaDescriptor; 8]> = StaticCell::new();
    static BOUNCE_BUF: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
    static BAND_BUFS: ConstStaticCell<[[u8; BAND_BYTES]; 2]> =
        ConstStaticCell::new([[0; BAND_BYTES]; 2]);

    let spi = Spi::new(
        peripherals.SPI2,
        SpiConfig::default()
            .with_frequency(Rate::from_mhz(40))
            .with_mode(Mode::_0),
    )
    .unwrap()
    .with_sck(peripherals.GPIO11)
    .with_sio0(peripherals.GPIO4)
    .with_sio1(peripherals.GPIO5)
    .with_sio2(peripherals.GPIO6)
    .with_sio3(peripherals.GPIO7)
    .with_cs(peripherals.GPIO12)
    .with_dma(peripherals.DMA_CH0)
    .into_async();

    let device = EspHalQspiDevice {
        spi: Some(spi),
        rx_buf: Some(dma_rx_buf),
        tx_descriptors: Some(TX_DESCRIPTORS.init([esp_hal::dma::DmaDescriptor::EMPTY; 8])),
        bounce_buf: Some(BOUNCE_BUF.take()),
    };
    let bus = QspiDisplayBus::new(device, QspiConfig::default());
    let panel = Co5300::<AM178Q368448LK_178, NoResetPin, _>::new(LCDResetOption::new_software());
    let mut display = DisplayDriver::builder(bus, panel)
        .with_color_format(ColorFormat::RGB565)
        .init(&mut embassy_time::Delay)
        .await
        .unwrap();
    let [mut sending, mut drawing] = BAND_BUFS.take().each_mut();

    // ── Pictures: unpack them into external RAM ──────────────────────────
    let psram = Psram::new(
        peripherals.PSRAM,
        PsramConfig {
            mode: PsramMode::OctalSpi,
            ram_frequency: SpiRamFreq::Freq80m,
            ..Default::default()
        },
    );
    let (memory, size) = psram.raw_parts();
    let unpacking = Instant::now();
    // SAFETY: this is all of the external RAM, and nothing else uses it.
    let art = Art::unpacked(unsafe { core::slice::from_raw_parts_mut(memory, size) });
    let art = art.expect("the pictures need external RAM");
    info!(
        "unpacked the pictures in {} ms",
        unpacking.elapsed().as_millis()
    );

    // ── Main loop ─────────────────────────────────────────────────────────
    let mut game = Game::new(Rng::new().random(), art, home::language(settings));
    let mut frames = 0u32;
    let mut stats_at = Instant::now();
    let mut brightness = 0;
    let mut stuck = StuckAxes::default();
    let mut last = Instant::now();

    loop {
        let start = Instant::now();
        let dt_ms = (start - last).as_millis().min(100) as u32;
        last = start;

        if let Some(wish) = buttons.check(&mut i2c) {
            amplifier.set_low();
            let _ = display.set_brightness(0).await;
            if wish == Wish::Menu {
                buttons.go_to_menu().await;
            }
            buttons.rest(&mut i2c).await;
            amplifier.set_level(speaker);
            // The next frame lights up the screen.
            brightness = 0;
            last = Instant::now();
            continue;
        }

        let mut raw = read_raw_accel(&mut i2c);
        if let Some(a) = &mut raw {
            let before = *a;
            if stuck.filter(a) {
                stuck.resets += 1;
                let ok = reset_imu(&mut i2c).await;
                warn!(
                    "accelerometer hung at {}; reset {}, ok: {}",
                    (before.x, before.y, before.z),
                    stuck.resets,
                    ok
                );
            }
        }
        if let Some(TouchEvent::Down(p)) = touch.poll(&mut i2c) {
            debug!("tap at {}", (p.x, p.y));
            buttons.touched();
            game.tap();
        }
        if let Some(a) = raw {
            buttons.moved([a.x, a.y, a.z]);
        }
        let accel = raw.map(to_screen);
        let update = game.update(dt_ms, accel);

        if let Some(clip) = update.play {
            info!("playing a clip for: {}", game.animal().name);
            PLAYER.signal(clip.samples());
        }

        // Draw each band while the previous one is on its way to the display.
        let mut bands = (0..BANDS).filter(|b| update.dirty_bands & (1 << b) != 0);
        let mut band = bands.next();
        if let Some(first) = band {
            game.render_band(first, sending);
        }
        while let Some(current) = band {
            band = bands.next();
            let area = Area::new(0, (current * BAND) as u16, WIDTH as u16, BAND as u16);
            let send = display.write_pixels(area, FrameControl::new_standalone(), sending);
            let draw = async {
                if let Some(next) = band {
                    // Let `send` get past its short commands and into the long transfer.
                    Timer::after(SEND_SETUP).await;
                    game.render_band(next, drawing);
                }
            };
            join(send, draw).await.0.unwrap();
            core::mem::swap(&mut sending, &mut drawing);
        }
        // Lights up only now, so the panel never shows power-on noise.
        let wanted = if update.dim {
            settings.dim_light()
        } else {
            settings.light()
        };
        if brightness != wanted {
            display.set_brightness(wanted).await.unwrap();
            brightness = wanted;
        }

        // `DEFMT_LOG=info,animals=debug cargo run ...` shows these once a second.
        frames += 1;
        if stats_at.elapsed() >= Duration::from_secs(1) {
            debug!(
                "{} fps, frame {} us, IMU resets {}, accel {}",
                frames,
                start.elapsed().as_micros(),
                stuck.resets,
                accel.map(|a| (a.x, a.y, a.z))
            );
            frames = 0;
            stats_at = Instant::now();
        }

        // Drawing awaits DMA, so the audio task gets its turns even if a frame runs long.
        Timer::at(start + FRAME).await;
    }
}
