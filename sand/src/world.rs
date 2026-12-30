//! Sand that flows: a FLIP fluid simulation.
//!
//! Particles carry position and velocity. Each tick their velocities are
//! averaged onto a coarse grid, the grid is made incompressible (this is the
//! pressure that makes the sand slosh and fill corners), and the *change* is
//! handed back to the particles. Lengths are in grid squares unless noted.
//!
//! The method follows Matthias Müller's "How to write a FLIP water simulator".

use crate::{BAND, HEIGHT, WIDTH};

/// Side of a pressure-grid square in pixels.
const SQUARE: usize = 16;
const NX: usize = WIDTH / SQUARE;
const NY: usize = HEIGHT / SQUARE;
const PX: f32 = 1.0 / SQUARE as f32;

/// Grains keep this distance from each other.
const SPACING_PX: f32 = 9.0;
const SPACING: f32 = SPACING_PX * PX;
/// Multiplying by this is far cheaper on the ESP32 than dividing by the spacing.
const PER_SPACING: f32 = 1.0 / SPACING;
const RADIUS: f32 = SPACING / 2.0;
/// Grains that fill the screen to about 35 %.
pub const GRAINS: usize = 820;
/// Grains per square when packed as tightly as [`SPACING`] allows.
const PACKED: f32 = 1.0 / (0.866 * SPACING * SPACING);

/// Acceleration at a pull of 1 g. Not realistic, but fun.
const GRAVITY: f32 = 5000.0 * PX;
const MAX_SPEED: f32 = 3000.0 * PX;
/// Pull below this is sensor noise on a device that lies flat.
const MIN_PULL_G: f32 = 0.05;
const MAX_PULL_G: f32 = 4.0;
/// Fraction of speed lost per second: normally, and when lying flat.
const DRAG: f32 = 0.4;
const FLAT_DRAG: f32 = 3.0;
/// 1.0 is a pure splashy FLIP fluid, 0.0 a thick syrupy one.
const LIVELINESS: f32 = 0.93;
/// Same for sand that has come to rest, so that it does not jitter.
const REST_LIVELINESS: f32 = 0.0;
/// Average speed below which the sand starts to calm down.
const CALM_SPEED: f32 = 110.0 * PX;
/// Sand slower than this on average for so many ticks falls asleep, until it is
/// hit or the pull changes by this many g.
const SLEEP_SPEED: f32 = 80.0 * PX;
const SLEEP_TICKS: u32 = 40;
const WAKE_G: f32 = 0.04;
const PRESSURE_ROUNDS: usize = 20;
const OVER_RELAXATION: f32 = 1.8;
/// Speed with which overfull squares push grains out.
const UNPACK: f32 = 2.5;
/// How long an explosion keeps expanding, and how fast its squares grow.
const BOOM_S: f32 = 0.07;
const BOOM_RATE: f32 = 40.0;

/// Longest time one tick may cover. Slower frames run in slow motion instead of
/// catching up, because a second tick would make the next frame slow as well.
const TICK_MS: u32 = 34;
/// Only frames slower than this, which no tick can explain, get two ticks.
const SPLIT_MS: u32 = 50;

/// Squares of the neighbour search; one spacing wide, so only 3 × 3 matter.
const BX: usize = (NX as f32 / SPACING) as usize + 1;
const BY: usize = (NY as f32 / SPACING) as usize + 1;
const NONE: u16 = u16::MAX;

/// A drawn grain is a disc this many pixels wide, in rows from the top.
const DISC: [i32; 11] = [5, 7, 9, 11, 11, 11, 11, 11, 9, 7, 5];
const DISC_R: i32 = DISC.len() as i32 / 2;
/// Grains are redrawn once they moved this far, so resting sand does not shimmer.
const REDRAW_PX: f32 = 2.5;

#[derive(Clone, Copy)]
struct Grain {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    /// Where it is drawn, in pixels.
    shown: (i16, i16),
}

/// An explosion in progress.
#[derive(Clone, Copy)]
struct Boom {
    x: f32,
    y: f32,
    radius: f32,
    left_s: f32,
}

pub struct World {
    grains: [Grain; GRAINS],
    /// Horizontal speed on the left/right edges of the squares, and vertical on the top/bottom ones.
    u: [[f32; NX + 1]; NY],
    v: [[f32; NX]; NY + 1],
    /// Copies from before the pressure solve; first used to add up weights.
    u_old: [[f32; NX + 1]; NY],
    v_old: [[f32; NX]; NY + 1],
    /// Grains per square, and which squares hold any.
    density: [[f32; NX]; NY],
    wet: [[bool; NX]; NY],
    /// Neighbour search: first grain of each bucket, and the next one after each grain.
    bucket: [[u16; BX]; BY],
    next: [u16; GRAINS],
    boom: Option<Boom>,
    /// Unit vector against the last pull; zero when lying flat.
    up: (f32, f32),
    /// Ticks the sand has been calm for, and the pull when it last was not.
    calm_ticks: u32,
    calm_pull: (f32, f32),
    rng: u32,
    dirty_bands: u32,
}

impl World {
    /// A world without sand; call [`Self::fill`] next. Being `const`, it can be
    /// a static and never has to fit on the stack.
    pub const fn new() -> Self {
        Self {
            grains: [Grain {
                x: 0.0,
                y: 0.0,
                vx: 0.0,
                vy: 0.0,
                shown: (0, 0),
            }; GRAINS],
            u: [[0.0; NX + 1]; NY],
            v: [[0.0; NX]; NY + 1],
            u_old: [[0.0; NX + 1]; NY],
            v_old: [[0.0; NX]; NY + 1],
            density: [[0.0; NX]; NY],
            wet: [[false; NX]; NY],
            bucket: [[0; BX]; BY],
            next: [0; GRAINS],
            boom: None,
            up: (0.0, 0.0),
            calm_ticks: 0,
            calm_pull: (0.0, 0.0),
            rng: 0,
            dirty_bands: 0,
        }
    }

    /// Spread the sand all over the screen.
    pub fn fill(&mut self, seed: u32) {
        self.rng = seed | 1;
        for i in 0..GRAINS {
            let (rx, ry) = (self.signed(), self.signed());
            let g = &mut self.grains[i];
            g.x = NX as f32 * (0.5 + 0.48 * rx);
            g.y = NY as f32 * (0.5 + 0.48 * ry);
            (g.vx, g.vy) = (0.0, 0.0);
        }
        self.show();
    }

    pub(crate) fn take_dirty_bands(&mut self) -> u32 {
        core::mem::take(&mut self.dirty_bands)
    }

    /// Draw the grains touching pixel rows `top..top + BAND` into `out`, two bytes per pixel.
    pub(crate) fn draw_band(&self, top: usize, shades: &[u16; 4], out: &mut [u8]) {
        let top = top as i32;
        for (i, g) in self.grains.iter().enumerate() {
            let (cx, cy) = (i32::from(g.shown.0), i32::from(g.shown.1) - top);
            if cy + DISC_R < 0 || cy - DISC_R >= BAND as i32 {
                continue;
            }
            let color = shades[i % 4].to_be_bytes();
            for (row, width) in DISC.iter().enumerate() {
                let y = cy - DISC_R + row as i32;
                if (0..BAND as i32).contains(&y) {
                    let from = (cx - width / 2).max(0) as usize;
                    let to = (cx + width / 2 + 1).clamp(0, WIDTH as i32) as usize;
                    let line = y as usize * WIDTH;
                    for p in out[(line + from) * 2..(line + to) * 2]
                        .as_chunks_mut::<2>()
                        .0
                    {
                        p.copy_from_slice(&color);
                    }
                }
            }
        }
    }

    /// Advance by `dt_ms` with a pull of `(gx, gy)` g along the screen.
    pub(crate) fn advance(&mut self, dt_ms: u32, gx: f32, gy: f32) {
        if self.calm_ticks < SLEEP_TICKS / 2 {
            self.calm_pull = (gx, gy);
        } else if libm::hypotf(gx - self.calm_pull.0, gy - self.calm_pull.1) > WAKE_G {
            self.calm_ticks = 0;
        } else if self.calm_ticks >= SLEEP_TICKS {
            return;
        }
        let pull = libm::hypotf(gx, gy);
        let (scale, drag) = if pull < MIN_PULL_G {
            self.up = (0.0, 0.0);
            (0.0, FLAT_DRAG)
        } else {
            self.up = (-gx / pull, -gy / pull);
            // Boost gentle tilts (0.25 g pulls like 0.5 g), so the sand always feels lively.
            let boost = if pull < 1.0 {
                1.0 / libm::sqrtf(pull)
            } else {
                (MAX_PULL_G / pull).min(1.0)
            };
            (GRAVITY * boost, DRAG)
        };
        let ticks = if dt_ms > SPLIT_MS { 2 } else { 1 };
        let dt = (dt_ms.max(1) as f32 / ticks as f32).min(TICK_MS as f32) / 1000.0;
        for _ in 0..ticks {
            self.move_grains(dt, gx * scale, gy * scale, 1.0 - drag * dt);
            self.separate();
            self.grains_to_grid();
            self.solve_pressure(dt);
            self.grid_to_grains();
        }
        self.show();
    }

    /// Fling all the sand up, against the pull `(gx, gy)`, at up to `speed`
    /// pixels/s and spreading out sideways. Without a pull it bursts from the middle.
    pub(crate) fn explode(&mut self, speed: f32, gx: f32, gy: f32) {
        let pull = libm::hypotf(gx, gy);
        if pull < MIN_PULL_G {
            self.blast(WIDTH as f32 / 2.0, HEIGHT as f32 / 2.0, WIDTH as f32, speed);
            return;
        }
        self.calm_ticks = 0;
        let (ux, uy) = (-gx / pull, -gy / pull);
        for i in 0..GRAINS {
            let up = speed * PX * (0.6 + 0.4 * self.signed());
            let side = speed * PX * 0.5 * self.signed();
            let g = &mut self.grains[i];
            g.vx = ux * up - uy * side;
            g.vy = uy * up + ux * side;
        }
    }

    /// Explode at pixel `(x, y)`: blow the grains within `radius` pixels away,
    /// and up a little so that it erupts even from deep inside the sand.
    pub(crate) fn blast(&mut self, x: f32, y: f32, radius: f32, speed: f32) {
        let (x, y, radius, speed) = (x * PX, y * PX, radius * PX, speed * PX);
        let up = self.up;
        for i in 0..GRAINS {
            let (dx, dy) = (self.grains[i].x - x, self.grains[i].y - y);
            let d = libm::hypotf(dx, dy);
            if d >= radius {
                continue;
            }
            let near = 1.0 - d / radius;
            let push = speed * near / d.max(0.2);
            let (rx, ry) = (self.signed(), self.signed());
            let g = &mut self.grains[i];
            g.vx += dx * push + (rx * 0.4 + up.0 * 0.8) * speed * near;
            g.vy += dy * push + (ry * 0.4 + up.1 * 0.8) * speed * near;
        }
        self.calm_ticks = 0;
        self.boom = Some(Boom {
            x,
            y,
            radius: radius * 0.5,
            left_s: BOOM_S,
        });
    }

    fn move_grains(&mut self, dt: f32, ax: f32, ay: f32, keep: f32) {
        for g in &mut self.grains {
            g.vx = ((g.vx + ax * dt) * keep).clamp(-MAX_SPEED, MAX_SPEED);
            g.vy = ((g.vy + ay * dt) * keep).clamp(-MAX_SPEED, MAX_SPEED);
            g.x += g.vx * dt;
            g.y += g.vy * dt;
            g.stay_inside();
        }
    }

    /// Push grains apart that are closer than [`SPACING`].
    fn separate(&mut self) {
        self.bucket = [[NONE; BX]; BY];
        for (i, g) in self.grains.iter().enumerate() {
            let b = &mut self.bucket[(g.y * PER_SPACING) as usize][(g.x * PER_SPACING) as usize];
            self.next[i] = *b;
            *b = i as u16;
        }
        for i in 0..GRAINS {
            let (mut x, mut y) = (self.grains[i].x, self.grains[i].y);
            let (bx, by) = ((x * PER_SPACING) as usize, (y * PER_SPACING) as usize);
            for row in &self.bucket[by.saturating_sub(1)..(by + 2).min(BY)] {
                for &first in &row[bx.saturating_sub(1)..(bx + 2).min(BX)] {
                    let mut j = first;
                    while j != NONE {
                        let o = &mut self.grains[j as usize];
                        let (dx, dy) = (x - o.x, y - o.y);
                        let d2 = dx * dx + dy * dy;
                        // Handle each pair once.
                        if (j as usize) < i && d2 < SPACING * SPACING {
                            // Half the overlap: 0.5 * (s - d) / d, with d close to s
                            // approximated so that it needs no square root.
                            let q = d2 * PER_SPACING * PER_SPACING;
                            let f = 0.5 * (1.0 - q) / (1.0 + q);
                            // Exactly on top of each other: any direction will do.
                            let (px, py) = if d2 < 1e-6 {
                                (0.1 * SPACING, 0.05 * SPACING)
                            } else {
                                (dx * f, dy * f)
                            };
                            x += px;
                            y += py;
                            o.x -= px;
                            o.y -= py;
                        }
                        j = self.next[j as usize];
                    }
                }
            }
            self.grains[i].x = x;
            self.grains[i].y = y;
        }
        for g in &mut self.grains {
            g.stay_inside();
        }
    }

    /// Average the grains' speeds onto the grid.
    fn grains_to_grid(&mut self) {
        self.u = [[0.0; NX + 1]; NY];
        self.v = [[0.0; NX]; NY + 1];
        self.density = [[0.0; NX]; NY];
        self.wet = [[false; NX]; NY];
        // The old speeds are not needed any more: collect weights in their place.
        self.u_old = [[0.0; NX + 1]; NY];
        self.v_old = [[0.0; NX]; NY + 1];
        for g in &self.grains {
            self.wet[g.y as usize][g.x as usize] = true;
            let (i, j, w) = corners(g.x, g.y - 0.5, NX + 1, NY);
            add(&mut self.u, i, j, w, g.vx);
            add(&mut self.u_old, i, j, w, 1.0);
            let (i, j, w) = corners(g.x - 0.5, g.y, NX, NY + 1);
            add(&mut self.v, i, j, w, g.vy);
            add(&mut self.v_old, i, j, w, 1.0);
            let (i, j, w) = corners(g.x - 0.5, g.y - 0.5, NX, NY);
            add(&mut self.density, i, j, w, 1.0);
        }
        let speeds = self
            .u
            .as_flattened_mut()
            .iter_mut()
            .chain(self.v.as_flattened_mut());
        let weights = self
            .u_old
            .as_flattened()
            .iter()
            .chain(self.v_old.as_flattened());
        for (speed, &weight) in speeds.zip(weights) {
            if weight > 0.0 {
                *speed /= weight;
            }
        }
        // Nothing flows through the edges of the screen.
        for row in &mut self.u {
            (row[0], row[NX]) = (0.0, 0.0);
        }
        self.v[0] = [0.0; NX];
        self.v[NY] = [0.0; NX];
        self.u_old = self.u;
        self.v_old = self.v;
    }

    /// Adjust the grid speeds until as much flows into every square as out of it.
    fn solve_pressure(&mut self, dt: f32) {
        // Reuse `density` for the net outflow each square should have.
        for d in self.density.as_flattened_mut() {
            *d = (*d - PACKED).max(0.0) * UNPACK;
        }
        if let Some(b) = &mut self.boom {
            for (j, row) in self.density.iter_mut().enumerate() {
                for (i, d) in row.iter_mut().enumerate() {
                    let (dx, dy) = (i as f32 + 0.5 - b.x, j as f32 + 0.5 - b.y);
                    if dx * dx + dy * dy < b.radius * b.radius {
                        *d += BOOM_RATE;
                    }
                }
            }
            b.left_s -= dt;
            if b.left_s <= 0.0 {
                self.boom = None;
            }
        }
        for _ in 0..PRESSURE_ROUNDS {
            for j in 0..NY {
                for i in 0..NX {
                    if !self.wet[j][i] {
                        continue;
                    }
                    let (left, right) = ((i > 0) as u8 as f32, (i < NX - 1) as u8 as f32);
                    let (top, bottom) = ((j > 0) as u8 as f32, (j < NY - 1) as u8 as f32);
                    const SHARE: [f32; 5] = [0.0, 1.0, 0.5, 1.0 / 3.0, 0.25];
                    let open = (i > 0) as usize
                        + (i < NX - 1) as usize
                        + (j > 0) as usize
                        + (j < NY - 1) as usize;
                    let out = self.u[j][i + 1] - self.u[j][i] + self.v[j + 1][i] - self.v[j][i];
                    let p = (self.density[j][i] - out) * SHARE[open] * OVER_RELAXATION;
                    self.u[j][i] -= left * p;
                    self.u[j][i + 1] += right * p;
                    self.v[j][i] -= top * p;
                    self.v[j + 1][i] += bottom * p;
                }
            }
        }
    }

    /// Hand the solved speeds back to the grains.
    fn grid_to_grains(&mut self) {
        // Average of the squared speeds, which needs no square roots.
        let energy = self
            .grains
            .iter()
            .map(|g| g.vx * g.vx + g.vy * g.vy)
            .sum::<f32>()
            / GRAINS as f32;
        self.calm_ticks = if energy < SLEEP_SPEED * SLEEP_SPEED {
            self.calm_ticks + 1
        } else {
            0
        };
        let awake = (energy / (CALM_SPEED * CALM_SPEED)).min(1.0);
        let liveliness = REST_LIVELINESS + (LIVELINESS - REST_LIVELINESS) * awake;
        for g in &mut self.grains {
            let (i, j, w) = corners(g.x, g.y - 0.5, NX + 1, NY);
            let (new, old) = (sample(&self.u, i, j, w), sample(&self.u_old, i, j, w));
            g.vx = new + liveliness * (g.vx - old);
            let (i, j, w) = corners(g.x - 0.5, g.y, NX, NY + 1);
            let (new, old) = (sample(&self.v, i, j, w), sample(&self.v_old, i, j, w));
            g.vy = new + liveliness * (g.vy - old);
        }
    }

    /// Update the drawn positions and note which bands changed.
    fn show(&mut self) {
        for g in &mut self.grains {
            let (x, y) = (g.x * SQUARE as f32, g.y * SQUARE as f32);
            let (dx, dy) = (x - f32::from(g.shown.0), y - f32::from(g.shown.1));
            if dx * dx + dy * dy >= REDRAW_PX * REDRAW_PX {
                self.dirty_bands |= bands(g.shown.1);
                g.shown = (x as i16, y as i16);
                self.dirty_bands |= bands(g.shown.1);
            }
        }
    }

    /// xorshift32
    fn random(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }

    /// Random number in -1.0..1.0.
    fn signed(&mut self) -> f32 {
        self.random() as i32 as f32 * (1.0 / 2_147_483_648.0)
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl Grain {
    fn stay_inside(&mut self) {
        if self.x < RADIUS {
            self.x = RADIUS;
            self.vx = self.vx.max(0.0);
        } else if self.x > NX as f32 - RADIUS {
            self.x = NX as f32 - RADIUS;
            self.vx = self.vx.min(0.0);
        }
        if self.y < RADIUS {
            self.y = RADIUS;
            self.vy = self.vy.max(0.0);
        } else if self.y > NY as f32 - RADIUS {
            self.y = NY as f32 - RADIUS;
            self.vy = self.vy.min(0.0);
        }
    }
}

/// Bands touched by a grain drawn at pixel row `y`.
fn bands(y: i16) -> u32 {
    let top = (i32::from(y) - DISC_R).max(0) as usize / BAND;
    let bottom = (i32::from(y) + DISC_R).clamp(0, HEIGHT as i32 - 1) as usize / BAND;
    1 << top | 1 << bottom
}

/// The four grid points around `(x, y)` on a `w` × `h` grid: the first one and all weights.
#[inline(always)]
fn corners(x: f32, y: f32, w: usize, h: usize) -> (usize, usize, [f32; 4]) {
    let (x, y) = (x.max(0.0), y.max(0.0));
    let (i, j) = ((x as usize).min(w - 2), (y as usize).min(h - 2));
    let (fx, fy) = ((x - i as f32).min(1.0), (y - j as f32).min(1.0));
    let (gx, gy) = (1.0 - fx, 1.0 - fy);
    (i, j, [gx * gy, fx * gy, gx * fy, fx * fy])
}

#[inline(always)]
fn add<const W: usize, const H: usize>(
    grid: &mut [[f32; W]; H],
    i: usize,
    j: usize,
    w: [f32; 4],
    value: f32,
) {
    grid[j][i] += w[0] * value;
    grid[j][i + 1] += w[1] * value;
    grid[j + 1][i] += w[2] * value;
    grid[j + 1][i + 1] += w[3] * value;
}

#[inline(always)]
fn sample<const W: usize, const H: usize>(
    grid: &[[f32; W]; H],
    i: usize,
    j: usize,
    w: [f32; 4],
) -> f32 {
    grid[j][i] * w[0] + grid[j][i + 1] * w[1] + grid[j + 1][i] * w[2] + grid[j + 1][i + 1] * w[3]
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    const DT: u32 = 25;

    fn settled(gx: f32, gy: f32) -> World {
        let mut w = World::new();
        w.fill(9);
        for _ in 0..240 {
            w.advance(DT, gx, gy);
        }
        w
    }

    /// Average position along `(dx, dy)`, relative to the middle, as a fraction of the screen.
    fn side(w: &World, dx: f32, dy: f32) -> f32 {
        let sum: f32 = w
            .grains
            .iter()
            .map(|g| (g.x / NX as f32 - 0.5) * dx + (g.y / NY as f32 - 0.5) * dy)
            .sum();
        sum / GRAINS as f32
    }

    fn above(w: &World, y: f32) -> usize {
        w.grains.iter().filter(|g| g.y < y * NY as f32).count()
    }

    fn check(w: &World) {
        for g in &w.grains {
            assert!(g.x >= RADIUS && g.x <= NX as f32 - RADIUS, "x {}", g.x);
            assert!(g.y >= RADIUS && g.y <= NY as f32 - RADIUS, "y {}", g.y);
            assert!(g.vx.is_finite() && g.vy.is_finite());
        }
    }

    /// How far the surface is from level: difference between the highest grain
    /// (ignoring a few strays) in the left and right quarter, in pixels.
    fn slope(w: &World) -> f32 {
        let top = |left: bool| {
            let mut ys: std::vec::Vec<f32> = w
                .grains
                .iter()
                .filter(|g| {
                    if left {
                        g.x < NX as f32 / 4.0
                    } else {
                        g.x > NX as f32 * 0.75
                    }
                })
                .map(|g| g.y)
                .collect();
            ys.sort_by(f32::total_cmp);
            ys[ys.len() / 20] * SQUARE as f32
        };
        (top(true) - top(false)).abs()
    }

    #[test]
    fn flipping_drops_the_sand_to_the_other_side_quickly() {
        for (gx, gy) in [(0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 0.3)] {
            let mut w = settled(gx, gy);
            let (dx, dy) = (
                gx.signum() * (gx != 0.0) as u8 as f32,
                gy.signum() * (gy != 0.0) as u8 as f32,
            );
            assert!(side(&w, dx, dy) > 0.25, "{gx},{gy}: {}", side(&w, dx, dy));
            let mut ms = 0;
            while side(&w, dx, dy) > -0.25 {
                w.advance(DT, -gx, -gy);
                ms += DT;
                assert!(ms < 1500, "{gx},{gy}: still at {}", side(&w, dx, dy));
            }
            std::println!("flip against {gx},{gy}: {ms} ms");
            check(&w);
        }
    }

    #[test]
    fn sand_finds_its_level_like_a_fluid() {
        // Piled up in a corner, then held upright.
        let mut w = settled(0.35, 0.9);
        assert!(slope(&w) > 60.0, "{} px", slope(&w));
        for _ in 0..120 {
            w.advance(DT, 0.0, 1.0);
        }
        std::println!("slope after levelling: {} px", slope(&w));
        assert!(slope(&w) < 16.0, "{} px", slope(&w));
    }

    #[test]
    fn sand_sloshes_past_level_before_it_rests() {
        let mut w = settled(0.8, 0.6);
        let mut lean = 0.0f32;
        for _ in 0..80 {
            w.advance(DT, 0.0, 1.0);
            lean = lean.min(side(&w, 1.0, 0.0));
        }
        std::println!("slosh to the far side: {lean}");
        assert!(lean < -0.01);
    }

    #[test]
    fn resting_sand_keeps_its_volume_and_stops_moving() {
        let mut w = settled(0.0, 1.0);
        // Centre of mass of a level fill: half the filled height above the floor.
        let height = (0.5 - side(&w, 0.0, 1.0)) * 2.0;
        std::println!("filled height: {height}");
        assert!((0.27..0.42).contains(&height), "{height}");
        w.take_dirty_bands();
        let before: std::vec::Vec<_> = w.grains.iter().map(|g| g.shown).collect();
        for _ in 0..40 {
            w.advance(DT, 0.0, 1.0);
        }
        let moved = w
            .grains
            .iter()
            .zip(&before)
            .filter(|(g, b)| g.shown != **b)
            .count();
        std::println!("redrawn within a second of rest: {moved}");
        assert_eq!(moved, 0);

        // Sensor noise lets it sleep; a small tilt wakes it.
        w.advance(DT, 0.01, 0.99);
        assert_eq!(w.take_dirty_bands(), 0);
        for _ in 0..40 {
            w.advance(DT, 0.15, 0.99);
        }
        assert!(slope(&w) > 15.0, "{}", slope(&w));
    }

    #[test]
    fn explosions_throw_settled_sand_into_the_air() {
        for tap in [false, true] {
            let mut w = settled(0.0, 1.0);
            assert_eq!(above(&w, 0.5), 0);
            if tap {
                w.blast(WIDTH as f32 / 2.0, HEIGHT as f32 * 0.8, 88.0, 2200.0);
            } else {
                w.explode(3000.0, 0.0, 1.0);
            }
            let mut airborne = 0;
            for _ in 0..30 {
                w.advance(DT, 0.0, 1.0);
                airborne = airborne.max(above(&w, 0.5));
            }
            std::println!("tap {tap}: {airborne} airborne");
            assert!(
                airborne > GRAINS / if tap { 25 } else { 4 },
                "tap {tap}: only {airborne} grains flew"
            );
            check(&w);
        }
    }

    #[test]
    fn wild_motion_stays_on_screen() {
        let mut w = World::new();
        w.fill(5);
        for i in 0..400 {
            let a = i as f32 * 0.37;
            w.advance(i % 90, 4.0 * libm::cosf(a), 4.0 * libm::sinf(a * 1.7));
            if i % 50 == 0 {
                w.explode(4000.0, libm::cosf(a), libm::sinf(a));
                w.blast(40.0, 40.0, 240.0, 4000.0);
            }
            check(&w);
        }
    }

    #[test]
    fn falls_asleep_at_any_angle() {
        for deg in (0..360).step_by(15) {
            let (s, c) = (deg as f32).to_radians().sin_cos();
            let mut w = World::new();
            w.fill(9);
            let mut ms = 0;
            while w.calm_ticks < SLEEP_TICKS {
                w.advance(DT, c, s);
                ms += DT;
                assert!(ms < 15_000, "still restless at {deg} degrees");
            }
            std::println!("{deg} degrees: asleep after {ms} ms");
        }
    }

    #[test]
    fn lying_flat_lets_the_sand_glide_to_a_stop() {
        let mut w = settled(0.0, 1.0);
        w.explode(1500.0, 0.0, 0.0);
        for _ in 0..240 {
            w.advance(DT, 0.01, -0.02);
        }
        w.take_dirty_bands();
        w.advance(DT, 0.01, -0.02);
        assert_eq!(w.take_dirty_bands(), 0);
    }
}
