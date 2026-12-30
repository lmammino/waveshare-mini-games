//! # Hello World for Waveshare ESP32-S3-Touch-AMOLED-1.8
//!
//! Drives the 368×448 CO5300 AMOLED over hardware QSPI (1-1-4 mode) and draws a
//! few `embedded-graphics` primitives.
//!
//! A full RGB565 frame is ~330 KB, more than we want to keep in internal SRAM,
//! so the screen is rendered in 32-line bands: each band is drawn into a small
//! framebuffer and flushed over DMA before the next one. The CO5300 needs the
//! row range of every write to start and end on even lines, which 32-line bands
//! satisfy.
//!
//! ```bash
//! cargo run --example hello
//! ```

#![no_std]
#![no_main]

use defmt::info;
use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};
use esp_backtrace as _;
use esp_hal::{
    clock::CpuClock,
    dma::DmaRxBuf,
    dma_buffers,
    interrupt::software::SoftwareInterruptControl,
    spi::{
        Mode,
        master::{Config, Spi},
    },
    time::Rate,
    timer::timg::TimerGroup,
};
use esp_println as _;

use embedded_graphics::{
    draw_target::{DrawTarget, DrawTargetExt},
    framebuffer::{Framebuffer, buffer_size},
    geometry::{Point, Size},
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    pixelcolor::{
        Rgb565,
        raw::{BigEndian, RawU16},
    },
    prelude::*,
    primitives::{Circle, PrimitiveStyle, Rectangle},
    text::{Alignment, Text},
};

use amoled18_firmware::{board, qspi::EspHalQspiDevice};
use display_driver::{
    Area, ColorFormat, DisplayDriver, FrameControl,
    eg::FrameBufferedDisplayDriver,
    panel::reset::{LCDResetOption, NoResetPin},
};
use display_driver_co5300::{Co5300, spec::AM178Q368448LK_178};
use display_driver_qspi::{QspiConfig, QspiDisplayBus};

const WIDTH: usize = board::LCD_WIDTH as usize;
const HEIGHT: usize = board::LCD_HEIGHT as usize;
const BAND: usize = 32;

type BandFb =
    Framebuffer<Rgb565, RawU16, BigEndian, WIDTH, BAND, { buffer_size::<Rgb565>(WIDTH, BAND) }>;

fn draw_scene<D: DrawTarget<Color = Rgb565>>(d: &mut D) {
    Rectangle::new(Point::new(24, 90), Size::new(160, 160))
        .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
        .draw(d)
        .ok();
    Rectangle::new(Point::new(184, 190), Size::new(160, 160))
        .into_styled(PrimitiveStyle::with_fill(Rgb565::GREEN))
        .draw(d)
        .ok();
    Circle::new(Point::new(84, 230), 200)
        .into_styled(PrimitiveStyle::with_fill(Rgb565::BLUE))
        .draw(d)
        .ok();

    let title = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    Text::with_alignment(
        "Hello from Rust!",
        Point::new(184, 50),
        title,
        Alignment::Center,
    )
    .draw(d)
    .ok();
    let sub = MonoTextStyle::new(&FONT_10X20, Rgb565::CYAN);
    Text::with_alignment(
        "AMOLED 1.8\" 368x448",
        Point::new(184, 420),
        sub,
        Alignment::Center,
    )
    .draw(d)
    .ok();
}

esp_bootloader_esp_idf::esp_app_desc!();

#[esp_rtos::main]
async fn main(_spawner: Spawner) {
    info!("=== Hello (Waveshare ESP32-S3-Touch-AMOLED-1.8) ===");

    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));

    let sw_int = SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, sw_int.software_interrupt0);

    // QSPI wiring, see `board.rs`.
    let sclk = peripherals.GPIO11;
    let sio0 = peripherals.GPIO4;
    let sio1 = peripherals.GPIO5;
    let sio2 = peripherals.GPIO6;
    let sio3 = peripherals.GPIO7;
    let cs = peripherals.GPIO12;

    let (rx_buffer, rx_descriptors, _, _) = dma_buffers!(256, 0);
    let dma_rx_buf = DmaRxBuf::new(rx_descriptors, rx_buffer).unwrap();

    // 8 descriptors cover 8 * 4092 = 32,736 bytes; one band is 32 * 368 * 2 = 23,552.
    static TX_DESCRIPTORS: static_cell::StaticCell<[esp_hal::dma::DmaDescriptor; 8]> =
        static_cell::StaticCell::new();
    let tx_descriptors = TX_DESCRIPTORS.init([esp_hal::dma::DmaDescriptor::EMPTY; 8]);

    static BOUNCE_BUF: static_cell::StaticCell<[u8; 256]> = static_cell::StaticCell::new();
    let bounce_buf = BOUNCE_BUF.init([0; 256]);

    let spi = Spi::new(
        peripherals.SPI2,
        Config::default()
            .with_frequency(Rate::from_mhz(10))
            .with_mode(Mode::_0),
    )
    .unwrap()
    .with_sck(sclk)
    .with_sio0(sio0)
    .with_sio1(sio1)
    .with_sio2(sio2)
    .with_sio3(sio3)
    .with_cs(cs)
    .with_dma(peripherals.DMA_CH0)
    .into_async();

    let device = EspHalQspiDevice {
        spi: Some(spi),
        rx_buf: Some(dma_rx_buf),
        tx_descriptors: Some(tx_descriptors),
        bounce_buf: Some(bounce_buf),
    };
    let bus = QspiDisplayBus::new(device, QspiConfig::default());

    // The panel's reset line is not wired to a GPIO on this board.
    let panel = Co5300::<AM178Q368448LK_178, NoResetPin, _>::new(LCDResetOption::new_software());

    static mut FB_DATA: core::mem::MaybeUninit<BandFb> = core::mem::MaybeUninit::uninit();
    let fb = unsafe {
        let ptr = core::ptr::addr_of_mut!(FB_DATA) as *mut BandFb;
        core::ptr::write_bytes(ptr, 0, 1);
        &mut *ptr
    };

    let disp = DisplayDriver::builder(bus, panel)
        .with_color_format(ColorFormat::RGB565)
        .init(&mut embassy_time::Delay)
        .await
        .unwrap();
    info!("Display initialised");

    let mut fb_disp = FrameBufferedDisplayDriver::new_partial(
        disp,
        Area::new(0, 0, WIDTH as u16, BAND as u16),
        fb,
    )
    .unwrap();
    fb_disp.set_brightness(200).await.unwrap();

    info!("Rendering {} bands of {} lines", HEIGHT / BAND, BAND);
    for y in (0..HEIGHT).step_by(BAND) {
        fb_disp
            .set_area(Area::new(0, y as u16, WIDTH as u16, BAND as u16))
            .unwrap();
        fb_disp.clear(Rgb565::BLACK).unwrap();
        draw_scene(&mut fb_disp.translated(Point::new(0, -(y as i32))));
        let frame = FrameControl {
            first: y == 0,
            last: y + BAND >= HEIGHT,
        };
        fb_disp.flush_with_frame_control(frame).await.unwrap();
    }
    info!("Done");

    loop {
        Timer::after(Duration::from_secs(5)).await;
    }
}
