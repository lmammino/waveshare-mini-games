//! Minimal register-level readers for the on-board I2C devices.
//!
//! They are deliberately tiny and blocking so one loop can own the bus and
//! poll touch, RTC, PMU and IMU in turn without a shared-bus abstraction.

use embedded_graphics::prelude::Point;
use embedded_hal::i2c::I2c;
use ui::{Accel, Battery, Clock, TouchEvent};

use crate::board::{AXP2101_ADDR, CST820_ADDR, PCF85063_ADDR, QMI8658_ADDR};

fn bcd(v: u8) -> u8 {
    (v >> 4) * 10 + (v & 0x0F)
}

/// CST820 capacitive touch controller, polled rather than interrupt driven.
#[derive(Default)]
pub struct Cst820 {
    down: Option<Point>,
}

impl Cst820 {
    pub fn new() -> Self {
        Self::default()
    }

    /// Disable auto-sleep and ask for periodic reports while a finger is down.
    pub fn init<I: I2c>(&mut self, i2c: &mut I) -> bool {
        let a = i2c.write(CST820_ADDR, &[0xFE, 0x01]).is_ok();
        let b = i2c.write(CST820_ADDR, &[0xFA, 0x40]).is_ok();
        a && b
    }

    pub fn chip_id<I: I2c>(&mut self, i2c: &mut I) -> Option<u8> {
        let mut id = [0u8];
        i2c.write_read(CST820_ADDR, &[0xA7], &mut id).ok()?;
        Some(id[0])
    }

    pub fn poll<I: I2c>(&mut self, i2c: &mut I) -> Option<TouchEvent> {
        let mut b = [0u8; 5];
        i2c.write_read(CST820_ADDR, &[0x02], &mut b).ok()?;
        let fingers = b[0] & 0x0F;
        let p = Point::new(
            (((b[1] & 0x0F) as i32) << 8) | b[2] as i32,
            (((b[3] & 0x0F) as i32) << 8) | b[4] as i32,
        );
        match (self.down, fingers > 0) {
            (None, true) => {
                self.down = Some(p);
                Some(TouchEvent::Down(p))
            }
            (Some(prev), true) if prev != p => {
                self.down = Some(p);
                Some(TouchEvent::Move(p))
            }
            (Some(prev), false) => {
                self.down = None;
                Some(TouchEvent::Up(prev))
            }
            _ => None,
        }
    }
}

/// PCF85063 RTC. Returns `None` if the oscillator-stop flag is set, i.e. the time was never set.
pub fn read_rtc<I: I2c>(i2c: &mut I) -> Option<Clock> {
    let mut b = [0u8; 7];
    i2c.write_read(PCF85063_ADDR, &[0x04], &mut b).ok()?;
    if b[0] & 0x80 != 0 {
        return None;
    }
    Some(Clock {
        second: bcd(b[0] & 0x7F),
        minute: bcd(b[1] & 0x7F),
        hour: bcd(b[2] & 0x3F),
        day: bcd(b[3] & 0x3F),
        weekday: b[4] & 0x07,
        month: bcd(b[5] & 0x1F),
        year: 2000 + bcd(b[6]) as u16,
    })
}

/// PCF85063: write all time registers and clear the oscillator-stop flag.
pub fn set_rtc<I: I2c>(i2c: &mut I, c: &Clock) -> bool {
    let bcd = |v: u8| ((v / 10) << 4) | (v % 10);
    i2c.write(
        PCF85063_ADDR,
        &[
            0x04,
            bcd(c.second) & 0x7F,
            bcd(c.minute),
            bcd(c.hour),
            bcd(c.day),
            c.weekday & 0x07,
            bcd(c.month),
            bcd((c.year - 2000) as u8),
        ],
    )
    .is_ok()
}

/// Convert a local-time Unix timestamp into calendar fields (Howard Hinnant's civil-from-days).
pub fn clock_from_unix(local_secs: i64) -> Clock {
    let days = local_secs.div_euclid(86_400);
    let secs = local_secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400 + if month <= 2 { 1 } else { 0 }) as u16;
    Clock {
        hour: (secs / 3600) as u8,
        minute: (secs / 60 % 60) as u8,
        second: (secs % 60) as u8,
        day,
        month,
        year,
        weekday: (days + 4).rem_euclid(7) as u8,
    }
}

/// AXP2101 PMU: fuel-gauge percentage and whether a charge cycle is in progress.
pub fn read_battery<I: I2c>(i2c: &mut I) -> Option<Battery> {
    let mut pct = [0u8];
    i2c.write_read(AXP2101_ADDR, &[0xA4], &mut pct).ok()?;
    let mut st = [0u8];
    i2c.write_read(AXP2101_ADDR, &[0x01], &mut st).ok()?;
    Some(Battery {
        percent: pct[0].min(100),
        charging: matches!((st[0] >> 5) & 0x07, 1..=3),
    })
}

/// QMI8658 IMU: enable the accelerometer at ±2 g. Returns false if the chip does not answer.
pub fn init_imu<I: I2c>(i2c: &mut I) -> bool {
    let mut who = [0u8];
    if i2c.write_read(QMI8658_ADDR, &[0x00], &mut who).is_err() || who[0] != 0x05 {
        return false;
    }
    i2c.write(QMI8658_ADDR, &[0x02, 0x40]).is_ok()
        && i2c.write(QMI8658_ADDR, &[0x03, 0x05]).is_ok()
        && i2c.write(QMI8658_ADDR, &[0x08, 0x01]).is_ok()
}

pub fn read_accel<I: I2c>(i2c: &mut I) -> Option<Accel> {
    let mut b = [0u8; 6];
    i2c.write_read(QMI8658_ADDR, &[0x35], &mut b).ok()?;
    let axis = |lo: u8, hi: u8| i16::from_le_bytes([lo, hi]) as f32 / 16384.0;
    Some(Accel {
        x: axis(b[0], b[1]),
        y: axis(b[2], b[3]),
        z: axis(b[4], b[5]),
    })
}
