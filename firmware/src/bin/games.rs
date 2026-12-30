//! Menu of the kids' games: starts the sand, animals, music and feeding programs,
//! which lead back here when both buttons are pressed together.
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
    clock::CpuClock,
    dma::DmaRxBuf,
    dma_buffers,
    gpio::{Level, Output, OutputConfig},
    i2c::master::{Config as I2cConfig, I2c},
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

use amoled18_firmware::{board, home, qspi::EspHalQspiDevice, sensors};
use games::{BAND, BAND_BYTES, BANDS, Menu, WIDTH};
use ui::TouchEvent;

const BRIGHTNESS: u8 = 190;
/// Brightness once nobody has touched it for a while.
const DIMMED: u8 = 40;
const FRAME: Duration = Duration::from_millis(20);
const READ_POWER: Duration = Duration::from_secs(2);

const _: () =
    assert!(WIDTH == board::LCD_WIDTH as usize && games::HEIGHT == board::LCD_HEIGHT as usize);

esp_bootloader_esp_idf::esp_app_desc!();

#[esp_rtos::main]
async fn main(_spawner: Spawner) {
    info!("=== Games (Waveshare ESP32-S3-Touch-AMOLED-1.8) ===");

    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    let mut flash = peripherals.FLASH;

    let sw_int = SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, sw_int.software_interrupt0);

    // The speaker is not used here.
    let _amplifier = Output::new(peripherals.GPIO46, Level::Low, OutputConfig::default());

    // ── I2C: touch, battery ───────────────────────────────────────────────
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
    let mut menu = Menu::default();
    let mut power_at = Instant::MIN;
    let mut brightness = 0;
    let mut last = Instant::now();

    loop {
        let start = Instant::now();
        let dt_ms = (start - last).as_millis() as u32;
        last = start;

        if start >= power_at {
            power_at = start + READ_POWER;
            if let Some(power) = home::read_power(&mut i2c) {
                debug!("battery: {} %, charging: {}", power.battery, power.charging);
                menu.set_power(power);
            }
        }
        let game = match touch.poll(&mut i2c) {
            Some(TouchEvent::Down(p)) => menu.touch(p.x, p.y),
            _ => None,
        };

        let update = menu.update(dt_ms);
        for band in (0..BANDS).filter(|b| update.dirty_bands & (1 << b) != 0) {
            menu.render_band(band, pixels);
            let area = Area::new(0, (band * BAND) as u16, WIDTH as u16, BAND as u16);
            display
                .write_pixels(area, FrameControl::new_standalone(), pixels)
                .await
                .unwrap();
        }
        // Lights up only now, so the panel never shows power-on noise.
        let wanted = if update.dim { DIMMED } else { BRIGHTNESS };
        if brightness != wanted {
            display.set_brightness(wanted).await.unwrap();
            brightness = wanted;
        }

        if let Some(game) = game {
            info!("starting {}", defmt::Debug2Format(&game));
            // Long enough to see the choice.
            Timer::after_millis(250).await;
            home::start(flash.reborrow(), game);
            menu = Menu::default();
        }
        Timer::at(start + FRAME).await;
    }
}
