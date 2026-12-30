use crate::Accel;

/// Movement (gravity removed) that counts as a jolt, in g.
const JOLT_G: f32 = 0.9;
/// Back-and-forth jolts needed. A knock or a drop only gives one or two.
const JOLTS: u8 = 4;
/// Longest pause between two jolts of the same shake.
const MAX_GAP_MS: u32 = 400;
/// Ignore movement for this long after a shake, so one shake is one colour.
const COOLDOWN_MS: u32 = 1100;
/// Time constant of the low-pass filter that tracks gravity.
const GRAVITY_TAU_MS: f32 = 400.0;

/// Recognises shaking: several strong jolts in alternating directions.
#[derive(Default)]
pub struct ShakeDetector {
    gravity: Option<Accel>,
    last: Accel,
    jolts: u8,
    gap_ms: u32,
    cooldown_ms: u32,
}

impl ShakeDetector {
    pub const fn new() -> Self {
        Self {
            gravity: None,
            last: Accel {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            jolts: 0,
            gap_ms: 0,
            cooldown_ms: 0,
        }
    }

    /// Direction of gravity with the shaking averaged out, in g.
    pub fn gravity(&self) -> Accel {
        self.gravity.unwrap_or_default()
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

        if self.cooldown_ms > 0 {
            self.cooldown_ms = self.cooldown_ms.saturating_sub(dt_ms);
            return false;
        }
        self.gap_ms = self.gap_ms.saturating_add(dt_ms);
        if self.gap_ms > MAX_GAP_MS {
            self.jolts = 0;
        }
        if dot(m, m) < JOLT_G * JOLT_G || (self.jolts > 0 && dot(m, self.last) >= 0.0) {
            return false;
        }
        self.last = m;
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

    const DT: u32 = 25;

    fn run(ms: u32, f: impl Fn(f32) -> Accel) -> usize {
        let mut d = ShakeDetector::new();
        (0..ms / DT)
            .filter(|i| d.feed(DT, f((i * DT) as f32 / 1000.0)))
            .count()
    }

    fn wobble(hz: f32, amp: f32) -> impl Fn(f32) -> Accel {
        move |t| Accel {
            x: amp * libm::sinf(t * hz * core::f32::consts::TAU),
            y: 0.0,
            z: 1.0,
        }
    }

    #[test]
    fn child_strength_shakes_are_detected() {
        for hz in [2.5, 4.0, 6.0] {
            assert!(run(1500, wobble(hz, 1.6)) >= 1, "{hz} Hz");
        }
    }

    #[test]
    fn one_second_of_shaking_is_one_colour() {
        assert_eq!(run(1000, wobble(4.0, 2.0)), 1);
    }

    #[test]
    fn tilting_is_not_shaking() {
        // Rocking the device fully from side to side, once a second.
        let rock = |t: f32| {
            let a = libm::sinf(t * core::f32::consts::TAU) * 1.4;
            Accel {
                x: libm::sinf(a),
                y: 0.0,
                z: libm::cosf(a),
            }
        };
        assert_eq!(run(10_000, rock), 0);
    }

    #[test]
    fn a_single_knock_is_not_shaking() {
        let knock = |t: f32| Accel {
            x: if (0.5..0.55).contains(&t) {
                4.0
            } else if (0.55..0.6).contains(&t) {
                -3.0
            } else {
                0.0
            },
            y: 0.0,
            z: 1.0,
        };
        assert_eq!(run(2000, knock), 0);
    }
}
