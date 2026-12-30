//! Menu of the kids' games: starts the sand, animals, music and feeding programs,
//! which lead back here when both buttons are pressed together, and has the settings.
//!
//! The menu lives in the `games` crate; this binary owns the hardware. How the
//! programs hand over to each other is explained in `src/home.rs`.
//!
//! ```bash
//! tools/flash-games.sh   # this and all games
//! ```

#![no_std]
#![no_main]

use defmt::{debug, info, warn};
use embassy_executor::Spawner;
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
use games::{Action, BAND, BAND_BYTES, BANDS, Menu, WIDTH};
use ui::TouchEvent;

const FRAME: Duration = Duration::from_millis(20);
const READ_POWER: Duration = Duration::from_secs(2);
/// The amplifier stays on for this long after a chime.
const CHIME: Duration = Duration::from_millis(900);

const _: () =
    assert!(WIDTH == board::LCD_WIDTH as usize && games::HEIGHT == board::LCD_HEIGHT as usize);

/// How a string of a harp moves: each sample follows from the last two.
struct Chime {
    last: [f32; 2],
    left: u32,
}

impl Chime {
    /// 2 r cos(w) and r * r for 880 Hz at 16 kHz, where r makes it fade to a third in 0.12 s.
    const FOLLOW: [f32; 2] = [1.880_78, 0.998_96];
    const LENGTH: u32 = audio::SAMPLE_RATE * 6 / 10;

    fn new() -> Self {
        // As loud as the voices: 0.3 of full scale, times sin(w).
        let first = 0.3 * 0.338_74 * 32_767.0;
        Self {
            last: [first, 0.0],
            left: Self::LENGTH,
        }
    }
}

impl Iterator for Chime {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        self.left = self.left.checked_sub(1)?;
        let [a, b] = self.last;
        self.last = [Self::FOLLOW[0] * a - Self::FOLLOW[1] * b, a];
        Some(b as i16)
    }
}

static PLAYER: audio::Player<Chime> = audio::Player::new();

esp_bootloader_esp_idf::esp_app_desc!();

#[embassy_executor::task]
async fn audio_task(tx: I2sTx<'static, Blocking>, ring: &'static mut [u8; audio::DMA_BYTES]) {
    audio::run(tx, ring, &PLAYER).await
}

#[esp_rtos::main]
async fn main(spawner: Spawner) {
    info!("=== Games (Waveshare ESP32-S3-Touch-AMOLED-1.8) ===");

    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let mut flash = peripherals.FLASH;
    let settings = home::read_settings(flash.reborrow());
    info!("{}", defmt::Debug2Format(&settings));

    let sw_int = SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, sw_int.software_interrupt0);

    // ── I2C: touch, battery, codec control ────────────────────────────────
    let mut i2c = I2c::new(
        peripherals.I2C0,
        I2cConfig::default().with_frequency(Rate::from_khz(400)),
    )
    .unwrap()
    .with_sda(peripherals.GPIO15)
    .with_scl(peripherals.GPIO14);

    let mut touch = sensors::Cst820::new();
    if !touch.init(&mut i2c) {
        warn!("CST820 touch did not answer; no game can be started");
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

    // The amplifier is only on while a sound shows how loud the games are.
    let mut amplifier = Output::new(peripherals.GPIO46, Level::Low, OutputConfig::default());
    let codec = audio::init_codec(&mut i2c, &mut Delay::new(), settings.codec_volume());
    if let Err(e) = codec {
        warn!("ES8311 codec did not answer; no sound: {}", e);
    }

    // ── QSPI display ──────────────────────────────────────────────────────
    let (rx_buffer, rx_descriptors, _, _) = dma_buffers!(256, 0);
    let dma_rx_buf = DmaRxBuf::new(rx_descriptors, rx_buffer).unwrap();

    // 8 descriptors cover 8 * 4092 = 32,736 bytes; one band is 32 * 368 * 2 = 23,552.
    static TX_DESCRIPTORS: StaticCell<[esp_hal::dma::DmaDescriptor; 8]> = StaticCell::new();
    static BOUNCE_BUF: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
    static PIXELS: ConstStaticCell<[u8; BAND_BYTES]> = ConstStaticCell::new([0; BAND_BYTES]);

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
    let pixels = PIXELS.take();

    // ── Main loop ─────────────────────────────────────────────────────────
    let mut menu = Menu::new(settings);
    let mut power_at = Instant::MIN;
    let mut quiet_at = Instant::MIN;
    let mut brightness = 0;
    let mut last = Instant::now();

    loop {
        let start = Instant::now();
        let dt_ms = (start - last).as_millis() as u32;
        last = start;

        // There is no menu to go back to from here.
        if buttons.check(&mut i2c) == Some(Wish::Rest) {
            amplifier.set_low();
            let _ = display.set_brightness(0).await;
            buttons.rest(&mut i2c).await;
            // The next frame lights up the screen.
            brightness = 0;
            last = Instant::now();
            continue;
        }

        if start >= power_at {
            power_at = start + READ_POWER;
            if let Some(power) = home::read_power(&mut i2c) {
                debug!("battery: {} %, charging: {}", power.battery, power.charging);
                menu.set_power(power);
            }
        }
        let action = match touch.poll(&mut i2c) {
            Some(TouchEvent::Down(p)) => {
                buttons.touched();
                menu.touch(p.x, p.y)
            }
            Some(TouchEvent::Up(_)) => {
                menu.release();
                None
            }
            _ => None,
        };

        let update = menu.update(dt_ms);
        let settings = menu.settings();
        if update.chime {
            let _ = audio::set_volume(&mut i2c, settings.codec_volume());
            if codec.is_ok() && settings.codec_volume() > 0 {
                amplifier.set_high();
                PLAYER.signal(Chime::new());
            }
            quiet_at = start + CHIME;
        }
        if start >= quiet_at {
            amplifier.set_low();
        }
        if update.save {
            info!("storing {}", defmt::Debug2Format(&settings));
            home::save_settings(flash.reborrow(), settings);
        }
        for band in (0..BANDS).filter(|b| update.dirty_bands & (1 << b) != 0) {
            menu.render_band(band, pixels);
            let area = Area::new(0, (band * BAND) as u16, WIDTH as u16, BAND as u16);
            display
                .write_pixels(area, FrameControl::new_standalone(), pixels)
                .await
                .unwrap();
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

        match action {
            Some(Action::Start(game)) => {
                info!("starting {}", defmt::Debug2Format(&game));
                // Long enough to see the choice.
                Timer::after_millis(250).await;
                home::start(flash.reborrow(), game);
                menu = Menu::new(settings);
            }
            Some(Action::TurnOff) => {
                amplifier.set_low();
                let _ = display.set_brightness(0).await;
                home::turn_off(&mut i2c).await;
            }
            None => {}
        }
        Timer::at(start + FRAME).await;
    }
}
