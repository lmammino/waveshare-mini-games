//! # I2C Scanner for Waveshare ESP32-S3-Touch-AMOLED-1.8
//!
//! Scans the onboard I2C bus (SDA: GPIO15, SCL: GPIO14) and logs every device
//! that answers. Use it to find out which hardware revision you have: the V2
//! board has a CST820 touch controller at 0x15, the original board an FT3168
//! at 0x38.
//!
//! ```bash
//! cargo run --example i2c_scan
//! ```

#![no_std]
#![no_main]

use defmt::info;
use embassy_executor::Spawner;
use embassy_time::{Duration, Timer};
use esp_backtrace as _;
use esp_hal::{
    i2c::master::{Config as I2cConfig, I2c},
    interrupt::software::SoftwareInterruptControl,
    time::Rate,
    timer::timg::TimerGroup,
};
use esp_println as _;

use amoled18_firmware::board;

esp_bootloader_esp_idf::esp_app_desc!();

#[esp_rtos::main]
async fn main(_spawner: Spawner) {
    info!("=== I2C scanner (Waveshare ESP32-S3-Touch-AMOLED-1.8) ===");

    let peripherals = esp_hal::init(esp_hal::Config::default());

    let sw_int = SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, sw_int.software_interrupt0);

    let mut i2c = I2c::new(
        peripherals.I2C0,
        I2cConfig::default().with_frequency(Rate::from_khz(400)),
    )
    .unwrap()
    .with_sda(peripherals.GPIO15)
    .with_scl(peripherals.GPIO14);

    info!("Scanning I2C0 (SDA: GPIO15, SCL: GPIO14)...");

    let mut found = 0usize;
    let mut is_v2 = false;
    for addr in 0x08u8..=0x77 {
        let mut dummy = [0u8; 1];
        let present = i2c.write_read(addr, &[0x00], &mut dummy).is_ok()
            || i2c.write(addr, &[0x00]).is_ok()
            || i2c.read(addr, &mut dummy).is_ok();
        if present {
            info!("  0x{:02X}  {}", addr, board::describe_i2c_addr(addr));
            found += 1;
            if addr == board::CST820_ADDR {
                is_v2 = true;
            }
        }
    }

    info!("Scan complete: {} device(s)", found);
    info!(
        "Board revision: {}",
        if is_v2 {
            "V2 (CO5300 + CST820)"
        } else {
            "original (SH8601 + FT3168)"
        }
    );

    loop {
        Timer::after(Duration::from_secs(5)).await;
    }
}
