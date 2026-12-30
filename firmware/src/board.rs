//! Pin map and panel geometry for the Waveshare ESP32-S3-Touch-AMOLED-1.8.
//!
//! Taken from Waveshare's `pin_config.h` (Arduino) and
//! `13_display_colorbar` (ESP-IDF) examples.
//!
//! ```text
//!   AMOLED (CO5300 on V2, SH8601 on V1) over QSPI on SPI2
//!     GPIO11  SCLK
//!     GPIO4   D0 / SIO0
//!     GPIO5   D1 / SIO1
//!     GPIO6   D2 / SIO2
//!     GPIO7   D3 / SIO3
//!     GPIO12  CS
//!     (no reset GPIO; the panel is reset via software command)
//!
//!   I2C0 (touch, AXP2101 PMU, PCF85063 RTC, QMI8658 IMU, TCA9554 expander)
//!     GPIO15  SDA
//!     GPIO14  SCL
//!     GPIO21  touch interrupt
//!
//!   ES8311 codec (I2S)
//!     GPIO16 MCLK, GPIO9 BCLK, GPIO45 WS, GPIO10 DOUT, GPIO8 DIN, GPIO46 PA enable
//!
//!   microSD (SDMMC 1-bit)
//!     GPIO2 CLK, GPIO1 CMD, GPIO3 D0
//! ```

/// Native panel width in pixels.
pub const LCD_WIDTH: u16 = 368;
/// Native panel height in pixels.
pub const LCD_HEIGHT: u16 = 448;

/// I2C address of the CST820 touch controller (V2 boards).
pub const CST820_ADDR: u8 = 0x15;
/// I2C address of the FT3168 touch controller (original boards).
pub const FT3168_ADDR: u8 = 0x38;
/// I2C address of the ES8311 audio codec.
pub const ES8311_ADDR: u8 = 0x18;
/// I2C address of the TCA9554 I/O expander.
pub const TCA9554_ADDR: u8 = 0x20;
/// I2C address of the AXP2101 power-management IC.
pub const AXP2101_ADDR: u8 = 0x34;
/// I2C address of the PCF85063 real-time clock.
pub const PCF85063_ADDR: u8 = 0x51;
/// I2C address of the QMI8658 IMU.
pub const QMI8658_ADDR: u8 = 0x6B;

/// Human-readable name for a known on-board I2C address.
pub fn describe_i2c_addr(addr: u8) -> &'static str {
    match addr {
        CST820_ADDR => "CST820 touch (V2 board)",
        ES8311_ADDR => "ES8311 audio codec",
        TCA9554_ADDR => "TCA9554 IO expander",
        AXP2101_ADDR => "AXP2101 PMU",
        FT3168_ADDR => "FT3168 touch (V1 board)",
        PCF85063_ADDR => "PCF85063 RTC",
        QMI8658_ADDR => "QMI8658 IMU",
        _ => "unknown",
    }
}
