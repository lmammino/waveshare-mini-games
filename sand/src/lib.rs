//! Falling-sand toy for kids: tilt to pour the sand, shake or tap to change
//! its colour and hear the new colour's name.
//!
//! No hardware code lives here. The platform calls [`Game::update`] with
//! accelerometer readings, sends the bands reported dirty to the display, and
//! plays the returned colour's voice clip.

#![no_std]

mod palette;
mod shake;
mod world;

pub use palette::{COLORS, SandColor, VOICE_SAMPLE_RATE, wav_pcm};
pub use shake::ShakeDetector;
use world::World;

/// Screen size in pixels.
pub const WIDTH: usize = 368;
pub const HEIGHT: usize = 448;
/// The screen is redrawn in horizontal bands of this many pixel rows.
pub const BAND: usize = 32;
pub const BANDS: usize = HEIGHT / BAND;
/// Bytes in one band of RGB565 pixels.
pub const BAND_BYTES: usize = WIDTH * BAND * 2;

const ALL_BANDS: u32 = (1 << BANDS) - 1;
/// Speed of the explosion caused by a shake, in pixels/s.
const SHAKE_BLAST: f32 = 3000.0;
/// Speed and radius (in pixels) of the explosion under a finger.
const TAP_BLAST: f32 = 2200.0;
const TAP_RADIUS: f32 = 88.0;
/// Time constant of the smoothing applied to the reading that moves the sand.
const PULL_TAU_MS: f32 = 20.0;
/// Taps closer together than this count as one.
const TAP_DEBOUNCE_MS: u32 = 300;

/// Accelerometer reading in g. `x` points right and `y` points down the
/// screen, positive in the direction the sand should fall.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Accel {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// What the platform has to do after an update.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Update {
    /// Bit `n` is set when band `n` changed and must be redrawn.
    pub dirty_bands: u32,
    /// Set when a shake or tap picked a new colour: index into [`COLORS`] to announce.
    pub announce: Option<usize>,
}

pub struct Game {
    world: World,
    shake: ShakeDetector,
    color: usize,
    pull: (f32, f32),
    tap_wait_ms: u32,
    announce: Option<usize>,
    redraw_all: bool,
}

impl Game {
    /// A game without sand; call [`Self::start`] next. Being `const`, it can
    /// live in a static: it is too big to build on a small stack.
    pub const fn new() -> Self {
        Self {
            world: World::new(),
            shake: ShakeDetector::new(),
            color: 0,
            pull: (0.0, 0.0),
            tap_wait_ms: 0,
            announce: None,
            redraw_all: false,
        }
    }

    pub fn start(&mut self, seed: u32) {
        self.world.fill(seed);
        self.redraw_all = true;
    }

    pub fn color(&self) -> &'static SandColor {
        &COLORS[self.color]
    }

    /// A finger touched the screen at pixel `(x, y)`: change colour and blow the
    /// sand away from there. The next [`Game::update`] reports it.
    pub fn tap(&mut self, x: i32, y: i32) {
        if self.tap_wait_ms == 0 {
            self.tap_wait_ms = TAP_DEBOUNCE_MS;
            self.next_color();
            self.world.blast(x as f32, y as f32, TAP_RADIUS, TAP_BLAST);
        }
    }

    fn next_color(&mut self) {
        self.color = (self.color + 1) % COLORS.len();
        self.announce = Some(self.color);
        self.redraw_all = true;
    }

    /// Advance by `dt_ms`. Pass `None` when the sensor could not be read; the
    /// sand then keeps falling the way it last did.
    pub fn update(&mut self, dt_ms: u32, accel: Option<Accel>) -> Update {
        self.tap_wait_ms = self.tap_wait_ms.saturating_sub(dt_ms);
        if let Some(a) = accel {
            let k = dt_ms as f32 / (PULL_TAU_MS + dt_ms as f32);
            self.pull.0 += (a.x - self.pull.0) * k;
            self.pull.1 += (a.y - self.pull.1) * k;
            if self.shake.feed(dt_ms, a) {
                let down = self.shake.gravity();
                self.world.explode(SHAKE_BLAST, down.x, down.y);
                self.next_color();
            }
        }

        self.world.advance(dt_ms, self.pull.0, self.pull.1);

        let mut dirty_bands = self.world.take_dirty_bands();
        if core::mem::take(&mut self.redraw_all) {
            dirty_bands = ALL_BANDS;
        }
        Update {
            dirty_bands,
            announce: self.announce.take(),
        }
    }

    /// Render one band as big-endian RGB565, the byte order the panel expects.
    pub fn render_band(&self, band: usize, out: &mut [u8; BAND_BYTES]) {
        out.fill(0);
        self.world.draw_band(band * BAND, &self.color().shades, out);
    }
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: u32 = 25;

    fn game(seed: u32) -> Game {
        let mut g = Game::new();
        g.start(seed);
        g
    }

    const DOWN: Accel = Accel {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    };

    fn shake(g: &mut Game) -> Option<usize> {
        let mut said = None;
        for i in 0..24 {
            let x = if (i / 3) % 2 == 0 { 2.0 } else { -2.0 };
            let u = g.update(DT, Some(Accel { x, ..DOWN }));
            said = said.or(u.announce);
        }
        said
    }

    #[test]
    fn shaking_visits_every_colour_then_wraps() {
        let mut g = game(1);
        for i in 1..=COLORS.len() {
            assert_eq!(shake(&mut g), Some(i % COLORS.len()));
            for _ in 0..60 {
                assert_eq!(g.update(DT, Some(DOWN)).announce, None);
            }
        }
    }

    #[test]
    fn tapping_changes_colour_once_per_tap() {
        let mut g = game(1);
        g.tap(180, 220);
        g.tap(180, 220);
        let u = g.update(DT, None);
        assert_eq!((u.announce, u.dirty_bands), (Some(1), ALL_BANDS));
        assert_eq!(g.update(DT, None).announce, None);
        for _ in 0..12 {
            g.update(DT, None);
        }
        g.tap(180, 220);
        assert_eq!(g.update(DT, None).announce, Some(2));
    }

    #[test]
    fn first_frame_is_full_and_settled_sand_stops_redrawing() {
        let mut g = game(1);
        assert_eq!(g.update(DT, Some(DOWN)).dirty_bands, ALL_BANDS);
        for _ in 0..400 {
            g.update(DT, Some(DOWN));
        }
        assert_eq!(g.update(DT, Some(DOWN)), Update::default());
    }

    #[test]
    fn a_band_not_marked_dirty_renders_the_same() {
        let mut g = game(3);
        g.update(DT, Some(DOWN));
        let mut before = [[0u8; BAND_BYTES]; BANDS];
        for (b, buf) in before.iter_mut().enumerate() {
            g.render_band(b, buf);
        }
        let mut after = [0u8; BAND_BYTES];
        for f in 0..120 {
            let a = Accel {
                x: if f < 60 { 0.7 } else { -0.7 },
                y: 0.7,
                z: 0.0,
            };
            let u = g.update(DT, Some(a));
            for (b, buf) in before.iter_mut().enumerate() {
                g.render_band(b, &mut after);
                if u.dirty_bands & (1 << b) == 0 {
                    assert!(*buf == after, "band {b} changed without being dirty");
                }
                *buf = after;
            }
        }
    }
}
