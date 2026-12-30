//! Launcher + apps firmware for the Waveshare ESP32-S3-Touch-AMOLED-1.8.
//!
//! All UI lives in the `ui` crate; this binary owns the hardware: it polls the
//! CST820 touch controller, reads the RTC / PMU / IMU, and renders the shell
//! to the CO5300 in 32-line bands.
//!
//! ```bash
//! cargo run --bin launcher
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

use embedded_graphics::{
    draw_target::DrawTargetExt,
    framebuffer::{Framebuffer, buffer_size},
    geometry::Point,
    pixelcolor::{
        Rgb565,
        raw::{BigEndian, RawU16},
    },
};

use display_driver::{
    Area, ColorFormat, DisplayDriver, FrameControl,
    eg::FrameBufferedDisplayDriver,
    panel::reset::{LCDResetOption, NoResetPin},
};
use display_driver_co5300::{Co5300, spec::AM178Q368448LK_178};
use display_driver_qspi::{QspiConfig, QspiDisplayBus};

use amoled18_firmware::{board, qspi::EspHalQspiDevice, sensors};
use ui::{Action, Env, Shell};

const WIDTH: usize = board::LCD_WIDTH as usize;
const HEIGHT: usize = board::LCD_HEIGHT as usize;
const BAND: usize = 32;
const INITIAL_BRIGHTNESS: u8 = 200;
const TOUCH_POLL: Duration = Duration::from_millis(20);
const SLOW_POLL_MS: u64 = 1000;

type BandFb =
    Framebuffer<Rgb565, RawU16, BigEndian, WIDTH, BAND, { buffer_size::<Rgb565>(WIDTH, BAND) }>;

esp_bootloader_esp_idf::esp_app_desc!();

#[esp_rtos::main]
async fn main(_spawner: Spawner) {
    info!("=== Launcher (Waveshare ESP32-S3-Touch-AMOLED-1.8) ===");

    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));

    let sw_int = SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, sw_int.software_interrupt0);

    // ── I2C: touch, RTC, PMU, IMU ─────────────────────────────────────────
    let mut i2c = I2c::new(
        peripherals.I2C0,
        I2cConfig::default().with_frequency(Rate::from_khz(400)),
    )
    .unwrap()
    .with_sda(peripherals.GPIO15)
    .with_scl(peripherals.GPIO14);

    let mut touch = sensors::Cst820::new();
    if touch.init(&mut i2c) {
        info!("CST820 touch ready, chip id {=?}", touch.chip_id(&mut i2c));
    } else {
        warn!("CST820 touch did not answer");
    }
    let imu_ok = sensors::init_imu(&mut i2c);
    info!("QMI8658 IMU: {}", if imu_ok { "ok" } else { "not found" });
    match sensors::read_rtc(&mut i2c) {
        Some(c) => info!(
            "RTC: {}-{:02}-{:02} {:02}:{:02}:{:02}",
            c.year, c.month, c.day, c.hour, c.minute, c.second
        ),
        None => {
            // Seed an unset RTC with this build's local time; it then keeps running on the battery.
            let build: i64 = env!("BUILD_UNIX_TIME").parse().unwrap_or(0);
            let tz: i64 = env!("BUILD_TZ_OFFSET_SECS").parse().unwrap_or(0);
            let c = sensors::clock_from_unix(build + tz);
            let ok = sensors::set_rtc(&mut i2c, &c);
            info!(
                "RTC was not set; seeded with build time {}-{:02}-{:02} {:02}:{:02}:{:02} (ok={})",
                c.year, c.month, c.day, c.hour, c.minute, c.second, ok
            );
        }
    }
    info!(
        "Battery: {=?}",
        sensors::read_battery(&mut i2c).map(|b| (b.percent, b.charging))
    );

    // ── QSPI display ──────────────────────────────────────────────────────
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
        tx_descriptors: Some(tx_descriptors),
        bounce_buf: Some(bounce_buf),
    };
    let bus = QspiDisplayBus::new(device, QspiConfig::default());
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
    let mut fb_disp = FrameBufferedDisplayDriver::new_partial(
        disp,
        Area::new(0, 0, WIDTH as u16, BAND as u16),
        fb,
    )
    .unwrap();
    fb_disp.set_brightness(INITIAL_BRIGHTNESS).await.unwrap();
    info!("Display ready");

    // ── Main loop ─────────────────────────────────────────────────────────
    let mut shell = Shell::new(INITIAL_BRIGHTNESS);
    let mut clock = None;
    let mut battery = None;
    let mut last_slow = 0u64;

    loop {
        let now = Instant::now().as_millis();

        if let Some(ev) = touch.poll(&mut i2c) {
            debug!("touch {=?}", defmt::Debug2Format(&ev));
            if let Action::SetBrightness(b) = shell.touch(ev) {
                let _ = fb_disp.set_brightness(b).await;
            }
        }

        if now - last_slow >= SLOW_POLL_MS {
            last_slow = now;
            clock = sensors::read_rtc(&mut i2c);
            battery = sensors::read_battery(&mut i2c);
        }
        let accel = if imu_ok && shell.wants_accel() {
            sensors::read_accel(&mut i2c)
        } else {
            None
        };

        shell.update(Env {
            uptime_ms: now,
            clock,
            battery,
            accel,
        });

        if shell.needs_redraw() {
            for y in (0..HEIGHT).step_by(BAND) {
                fb_disp
                    .set_area(Area::new(0, y as u16, WIDTH as u16, BAND as u16))
                    .unwrap();
                let _ = shell.draw(&mut fb_disp.translated(Point::new(0, -(y as i32))));
                let frame = FrameControl {
                    first: y == 0,
                    last: y + BAND >= HEIGHT,
                };
                fb_disp.flush_with_frame_control(frame).await.unwrap();
            }
        }

        Timer::after(TOUCH_POLL).await;
    }
}
