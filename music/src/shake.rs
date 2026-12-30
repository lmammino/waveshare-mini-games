use crate::Accel;

/// Movement (gravity removed) that counts as a jolt, in g. Toddlers are not strong.
const JOLT_G: f32 = 0.7;
/// Back-and-forth jolts needed. Patting the screen only gives one or two.
const JOLTS: u8 = 3;
/// Longest pause between two jolts of the same shake.
const MAX_GAP_MS: u32 = 320;
/// Shortest one: the ringing after a knock is faster than any arm.
const MIN_GAP_MS: u32 = 50;
/// Ignore movement for this long after a shake, so one shake is one instrument.
const COOLDOWN_MS: u32 = 1800;
/// Time constant of the low-pass filter that tracks gravity.
const GRAVITY_TAU_MS: f32 = 400.0;

/// Recognises shaking: several jolts in alternating directions.
pub struct ShakeDetector {
    gravity: Option<Accel>,
    last: Accel,
    jolts: u8,
    gap_ms: u32,
    cooldown_ms: u32,
    /// Movement has died down since the last jolt, so a new shake can start. A
    /// long slow tilt is one jolt, not several.
    calm: bool,
    /// Strength of the current movement in g.
    pub movement: f32,
}

impl ShakeDetector {
    pub const fn new() -> Self {
        let last = Accel {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        Self {
            gravity: None,
            last,
            jolts: 0,
            gap_ms: 0,
            cooldown_ms: 0,
            calm: true,
            movement: 0.0,
        }
    }

    /// The screen was tapped, so the jolts so far were probably drumming.
    pub fn forget(&mut self) {
        self.jolts = 0;
    }

    /// Feed one reading taken `dt_ms` after the previous one. Returns true once per shake.
    pub fn feed(&mut self, dt_ms: u32, a: Accel) -> bool {
        let g = self.gravity.get_or_insert(a);
        let k = dt_ms as f32 / (GRAVITY_TAU_MS + dt_ms as f32);
        g.x += (a.x - g.x) * k;
        g.y += (a.y - g.y) * k;
        g.z += (a.z - g.z) * k;
        let m = Accel {
            x: a.x - g.x,
            y: a.y - g.y,
            z: a.z - g.z,
        };
        self.movement = libm::sqrtf(dot(m, m));

        self.cooldown_ms = self.cooldown_ms.saturating_sub(dt_ms);
        self.gap_ms = self.gap_ms.saturating_add(dt_ms);
        if self.gap_ms > MAX_GAP_MS {
            self.jolts = 0;
        }
        self.calm |= self.movement < JOLT_G;
        let fresh = (self.jolts == 0 && self.calm)
            || (self.jolts > 0 && self.gap_ms >= MIN_GAP_MS && dot(m, self.last) < 0.0);
        if self.cooldown_ms > 0 || self.movement < JOLT_G || !fresh {
            return false;
        }
        self.last = m;
        self.calm = false;
        self.gap_ms = 0;
        self.jolts += 1;
        if self.jolts < JOLTS {
            return false;
        }
        self.jolts = 0;
        self.cooldown_ms = COOLDOWN_MS;
        true
    }
}

fn dot(a: Accel, b: Accel) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f32::consts::TAU;

    const DT: u32 = 30;

    fn run(ms: u32, f: impl Fn(f32) -> Accel) -> usize {
        let mut d = ShakeDetector::new();
        (0..ms / DT)
            .filter(|i| d.feed(DT, f((i * DT) as f32 / 1000.0)))
            .count()
    }

    #[test]
    fn gentle_shakes_are_detected_once() {
        for hz in [2.0, 3.0, 5.0] {
            let shake = |t: f32| Accel {
                x: 1.0 * libm::sinf(t * hz * TAU),
                y: 0.0,
                z: 1.0,
            };
            assert_eq!(run(1700, shake), 1, "{hz} Hz");
        }
    }

    #[test]
    fn tilting_and_patting_are_not_shaking() {
        let rock = |t: f32| {
            let a = libm::sinf(t * TAU * 0.7) * 1.0;
            Accel {
                x: libm::sinf(a),
                y: 0.0,
                z: libm::cosf(a),
            }
        };
        assert_eq!(run(10_000, rock), 0);
        // A pat every half second that pushes the board away and rings briefly.
        let pat = |t: f32| {
            let since = t % 0.5;
            Accel {
                x: 0.0,
                y: 0.0,
                z: if since < 0.03 {
                    2.2
                } else if since < 0.06 {
                    0.2
                } else {
                    1.0
                },
            }
        };
        assert_eq!(run(10_000, pat), 0);
    }
}
