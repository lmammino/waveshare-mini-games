//! QMI8658 accelerometer set up for shaking: a wide range, and recovery from
//! axes that hang at full scale after a hard shake.

use defmt::warn;
use embassy_time::Timer;
use embedded_hal::i2c::I2c;

use crate::{board::QMI8658_ADDR, sensors};

/// Full scale in g, and how close to it a reading counts as saturated.
const FULL_SCALE_G: f32 = 8.0;
const SATURATED_G: f32 = 7.99;
/// A shake never holds an axis at full scale for this many readings in a row.
const STUCK_READINGS: u32 = 12;

/// Accelerometer that reports which way things fall, in g: `x` right and `y`
/// down the upright screen, `z` through it.
#[derive(Default)]
pub struct ShakeSensor {
    stuck: [u32; 3],
    /// Readings until the next reset is allowed, and how many in a row did not help.
    wait: u32,
    failed: u32,
    /// How often it had to be reset.
    pub resets: u32,
}

impl ShakeSensor {
    pub fn init<I: I2c>(&mut self, i2c: &mut I) -> bool {
        // `init_imu` selects ±2 g; shaking goes well past that.
        sensors::init_imu(i2c)
            && [[0x08, 0x00], [0x03, 0x25], [0x08, 0x01]]
                .iter()
                .all(|w| i2c.write(QMI8658_ADDR, w).is_ok())
    }

    pub async fn read<I: I2c>(&mut self, i2c: &mut I) -> Option<[f32; 3]> {
        // `read_accel` assumes ±2 g.
        const SCALE: f32 = FULL_SCALE_G / 2.0;
        let a = sensors::read_accel(i2c)?;
        let mut raw = [a.x * SCALE, a.y * SCALE, a.z * SCALE];
        let mut hung = false;
        for (n, v) in self.stuck.iter_mut().zip(&mut raw) {
            *n = if v.abs() >= SATURATED_G { *n + 1 } else { 0 };
            if *n >= STUCK_READINGS {
                *v = 0.0;
                hung = true;
            }
        }
        self.wait = self.wait.saturating_sub(1);
        if !hung && self.wait == 0 {
            self.failed = 0;
        }
        // Some hangs only end when the power goes off. A reset holds up the
        // picture, so try less and less often: after 1, 2, 4... up to 64 seconds.
        if hung && self.wait == 0 {
            self.wait = 40 << self.failed.min(6);
            self.failed += 1;
            // The chip keeps its power when the ESP32 restarts; only this clears a hung axis.
            self.resets += 1;
            let sent = i2c.write(QMI8658_ADDR, &[0x60, 0xB0]).is_ok();
            Timer::after_millis(20).await;
            let ok = sent && self.init(i2c);
            warn!("accelerometer hung; reset {}, ok: {}", self.resets, ok);
        }
        // The chip sits a quarter turn from the screen: its x axis points up the
        // screen and its y axis right. At rest it reads +1 g on the axis pointing up.
        let [x, y, z] = raw;
        Some([-y, x, z])
    }
}
