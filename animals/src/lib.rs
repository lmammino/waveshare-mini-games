//! Animal names and sounds for toddlers. An animal pops up and is introduced;
//! a tap makes it bounce and call; a shake brings the next one.
//!
//! No hardware code lives here. The platform calls [`Game::update`] with
//! accelerometer readings, sends the bands reported dirty to the display, and
//! plays the returned clip.

#![no_std]

mod art;
mod shake;
mod zoo;

use core::f32::consts::TAU;

pub use art::Art;
pub use pack::{Language, Sound, SoundSamples};
use shake::ShakeDetector;
use sprites::{Pose, rgb565};
use zoo::Home;
pub use zoo::{ANIMALS, Animal, SOUND_SAMPLE_RATE};

/// Screen size in pixels.
pub const WIDTH: usize = 368;
pub const HEIGHT: usize = 448;
/// The screen is redrawn in horizontal bands of this many pixel rows.
pub const BAND: usize = 32;
pub const BANDS: usize = HEIGHT / BAND;
/// Bytes in one band of RGB565 pixels.
pub const BAND_BYTES: usize = WIDTH * BAND * 2;
const ALL_BANDS: u32 = (1 << BANDS) - 1;

/// Largest size of a resting animal, and where its feet are.
const MAX_WIDTH: f32 = 296.0;
const MAX_HEIGHT: f32 = 300.0;
const FEET: f32 = 392.0;
/// Animals with a tail below their feet stand further back, to leave this much room for it.
const FEET_BEHIND_TAIL: f32 = 368.0;
const TAIL_ROOM: f32 = 62.0;
const MIDDLE: f32 = WIDTH as f32 / 2.0;
/// The ground is the top of a wide ellipse.
const HILL_TOP: f32 = 350.0;
const HILL_RX: f32 = 420.0;
const HILL_RY: f32 = 190.0;

struct Wave {
    /// Mean height of its surface, and how far the crests rise above that.
    y: f32,
    height: f32,
    length: usize,
    /// Pixels per second; negative moves right.
    speed: f32,
    /// Brightness relative to the colour of the ground.
    percent: u32,
}

impl Wave {
    /// First row that is water all along.
    const fn calm(&self) -> i32 {
        (self.y + self.height) as i32 + 1 + FOAM
    }
}

const fn wave(y: f32, height: f32, length: usize, speed: f32, percent: u32) -> Wave {
    Wave {
        y,
        height,
        length,
        speed,
        percent,
    }
}

/// Behind and in front of the animal, back to front.
const FAR_WAVES: [Wave; 2] = [
    wave(337.0, 6.0, 74, 16.0, 78),
    wave(357.0, 7.0, 98, -22.0, 89),
];
const NEAR_WAVES: [Wave; 2] = [
    wave(379.0, 8.0, 124, 30.0, 100),
    wave(403.0, 7.0, 150, -38.0, 110),
];
const LONGEST_WAVE: usize = 150;
const FOAM: i32 = 4;
/// Rows between which waves move.
const SEA_TOP: usize = 330;
const SEA_CALM: usize = 415;

const LEAVE_MS: u32 = 200;
/// Shakes are ignored until the new animal has been introduced for this long.
const MIN_VISIT_MS: u32 = 1000;
/// Dim the screen after this long without a touch or movement above this many g.
const DIM_AFTER_MS: u32 = 60_000;
const ACTIVITY_G: f32 = 0.12;

/// Accelerometer reading in g. `x` points right and `y` down the screen,
/// positive in the direction things fall.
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
    /// Sound to play now, replacing whatever is playing.
    pub play: Option<Sound>,
    /// Nobody is playing: dim the screen.
    pub dim: bool,
}

pub struct Game {
    animal: usize,
    /// Animals in the order they appear; shuffled again after each round.
    order: [u8; ANIMALS.len()],
    turn: usize,
    /// Which introduction was used last.
    hello: usize,
    rng: u32,
    /// Time since this animal appeared, since the last tap, and since it began to leave.
    here_ms: u32,
    tapped_ms: Option<u32>,
    leaving_ms: Option<u32>,
    /// Time until the animal's own sound ends.
    sound_ms: u32,
    idle_ms: u32,
    lean: f32,
    pose: Pose,
    lift: f32,
    shake: ShakeDetector,
    play: Option<Sound>,
    language: Language,
    redraw_all: bool,
    art: Art,
}

impl Game {
    pub fn new(seed: u32, art: Art, language: Language) -> Self {
        let mut game = Self {
            animal: 0,
            order: core::array::from_fn(|i| i as u8),
            turn: 0,
            hello: 0,
            rng: seed | 1,
            here_ms: 0,
            tapped_ms: None,
            leaving_ms: None,
            sound_ms: 0,
            idle_ms: 0,
            lean: 0.0,
            pose: Pose::default(),
            lift: 0.0,
            shake: ShakeDetector::new(),
            play: None,
            language,
            redraw_all: false,
            art,
        };
        game.shuffle();
        game.appear();
        game
    }

    pub fn animal(&self) -> &'static Animal {
        &ANIMALS[self.animal]
    }

    /// The screen was touched, anywhere. The next [`Game::update`] reports what to do.
    pub fn tap(&mut self) {
        self.idle_ms = 0;
        if self.leaving_ms.is_some() {
            return;
        }
        self.tapped_ms = Some(0);
        // Drumming on the screen keeps it bouncing but lets the sound finish.
        if self.sound_ms == 0 {
            let sound = self.animal().sound(self.language);
            self.play = Some(sound);
            self.sound_ms = zoo::sound_ms(sound);
        }
    }

    /// Send the animal away and bring the next one.
    pub fn next(&mut self) {
        if self.leaving_ms.is_none() {
            self.leaving_ms = Some(0);
        }
    }

    pub fn update(&mut self, dt_ms: u32, accel: Option<Accel>) -> Update {
        self.here_ms = self.here_ms.saturating_add(dt_ms);
        self.tapped_ms = self.tapped_ms.map(|t| t.saturating_add(dt_ms));
        self.sound_ms = self.sound_ms.saturating_sub(dt_ms);
        self.idle_ms = self.idle_ms.saturating_add(dt_ms);
        if let Some(a) = accel {
            let k = dt_ms as f32 / (180.0 + dt_ms as f32);
            self.lean += (a.x.clamp(-1.0, 1.0) * 0.14 - self.lean) * k;
            if self.shake.feed(dt_ms, a) && self.here_ms > MIN_VISIT_MS {
                self.next();
            }
            if self.shake.movement > ACTIVITY_G {
                self.idle_ms = 0;
            }
        }
        if let Some(t) = &mut self.leaving_ms {
            *t += dt_ms;
            if *t >= LEAVE_MS {
                self.turn += 1;
                self.appear();
            }
        }

        let before = self.dirty_rows();
        (self.pose, self.lift) = self.animate();
        let dirty_bands = if core::mem::take(&mut self.redraw_all) {
            ALL_BANDS
        } else {
            before | self.dirty_rows()
        };
        Update {
            dirty_bands,
            play: self.play.take(),
            dim: self.idle_ms >= DIM_AFTER_MS,
        }
    }

    /// Render one band as big-endian RGB565, the byte order the panel expects.
    pub fn render_band(&self, band: usize, out: &mut [u8; BAND_BYTES]) {
        let top = band * BAND;
        let a = self.animal();
        let color = |c: [u8; 3], percent: u32| {
            let [r, g, b] = c.map(|v| (u32::from(v) * percent / 100).min(255));
            rgb565(r, g, b).to_be_bytes()
        };
        let (sky, ground, shade) = (color(a.sky, 100), color(a.ground, 100), color(a.ground, 78));
        if self.at_sea() {
            for line in out
                .as_chunks_mut::<{ WIDTH * 2 }>()
                .0
                .iter_mut()
                .take(rows_above(FAR_WAVES[0].calm(), top))
            {
                fill(line, WIDTH as f32, sky);
            }
            self.draw_waves(&FAR_WAVES, top, out);
            a.sprite.draw(self.art.0, &self.pose, top, out);
            self.draw_waves(&NEAR_WAVES, top, out);
            return;
        }
        // The shadow shrinks as the animal jumps.
        let shadow = a.sprite.width as f32 * self.pose.sx * 0.42 * (1.0 - self.lift / 160.0);
        for (i, line) in out
            .as_chunks_mut::<{ WIDTH * 2 }>()
            .0
            .iter_mut()
            .enumerate()
        {
            let y = (top + i) as f32;
            fill(line, WIDTH as f32, sky);
            fill(
                line,
                half_width(y, HILL_TOP + HILL_RY, HILL_RX, HILL_RY),
                ground,
            );
            fill(line, half_width(y, self.feet() - 3.0, shadow, 13.0), shade);
        }
        a.sprite.draw(self.art.0, &self.pose, top, out);
    }

    fn feet(&self) -> f32 {
        if self.animal().below_feet > 0.0 {
            FEET_BEHIND_TAIL
        } else {
            FEET
        }
    }

    fn at_sea(&self) -> bool {
        matches!(self.animal().home, Home::Water | Home::Leaping)
    }

    fn draw_waves(&self, waves: &[Wave], top: usize, out: &mut [u8; BAND_BYTES]) {
        let ground = self.animal().ground;
        for (n, w) in waves.iter().enumerate() {
            let highest = (w.y - w.height) as i32;
            if ((top + BAND) as i32) <= highest {
                continue;
            }
            let body = ground.map(|v| (u32::from(v) * w.percent / 100).min(255));
            let [r, g, b] = body;
            let water = rgb565(r, g, b).to_be_bytes();
            let [r, g, b] = body.map(|v| (v + 255) / 2);
            let foam = rgb565(r, g, b).to_be_bytes();

            let calm = w.calm();
            // The next wave hides the rest.
            let hidden = waves.get(n + 1).map_or(HEIGHT as i32, Wave::calm);
            let mut surface = [0i32; LONGEST_WAVE];
            if (top as i32) < calm {
                for (i, s) in surface[..w.length].iter_mut().enumerate() {
                    *s = (w.y + w.height * libm::sinf(TAU * i as f32 / w.length as f32)) as i32;
                }
            }
            let length = w.length as i64;
            let moved = (self.here_ms as i64 * w.speed as i64 / 1000).rem_euclid(length) as usize;
            for (i, line) in out
                .as_chunks_mut::<{ WIDTH * 2 }>()
                .0
                .iter_mut()
                .take(rows_above(hidden, top))
                .enumerate()
            {
                let y = (top + i) as i32;
                if y >= calm {
                    fill(line, WIDTH as f32, water);
                } else if y >= highest {
                    // The first piece is the rest of a wavelength, the others whole ones.
                    let (first, others) = line.split_at_mut((w.length - moved) * 2);
                    let pieces = core::iter::once((first, &surface[moved..w.length])).chain(
                        others
                            .chunks_mut(w.length * 2)
                            .map(|piece| (piece, &surface[..w.length])),
                    );
                    for (piece, surface) in pieces {
                        for (px, &s) in piece.as_chunks_mut::<2>().0.iter_mut().zip(surface) {
                            if y >= s {
                                px.copy_from_slice(if y < s + FOAM { &foam } else { &water });
                            }
                        }
                    }
                }
            }
        }
    }

    fn introduction(&self) -> Sound {
        Sound(
            self.animal().hellos[self.language as usize][self.hello],
            None,
        )
    }

    fn appear(&mut self) {
        if self.turn == self.order.len() {
            self.turn = 0;
            self.shuffle();
        }
        self.animal = self.order[self.turn] as usize;
        (self.here_ms, self.tapped_ms, self.leaving_ms, self.sound_ms) = (0, None, None, 0);
        // Any introduction but the previous one.
        self.hello = (self.hello + 1 + self.random() as usize % (zoo::HELLOS - 1)) % zoo::HELLOS;
        self.play = Some(self.introduction());
        self.redraw_all = true;
    }

    /// Fisher-Yates, and never the same animal twice in a row.
    fn shuffle(&mut self) {
        let last = self.order[self.order.len() - 1];
        for i in (1..self.order.len()).rev() {
            let j = self.random() as usize % (i + 1);
            self.order.swap(i, j);
        }
        if self.order[0] == last {
            let end = self.order.len() - 1;
            self.order.swap(0, end);
        }
    }

    fn animate(&self) -> (Pose, f32) {
        let t = self.here_ms as f32 / 1000.0;
        // Pop up with a little overshoot, then breathe and sway.
        let mut size = 1.0 - libm::expf(-7.0 * t) * libm::cosf(TAU * 1.6 * t);
        if let Some(gone) = self.leaving_ms {
            size *= 1.0 - gone.min(LEAVE_MS) as f32 / LEAVE_MS as f32;
        }
        let mut stretch = 0.014 * libm::sinf(TAU * 0.45 * t);
        let sway = 0.022 * libm::sinf(TAU * 0.27 * t);
        let mut lift = match self.animal().home {
            Home::Land => 0.0,
            Home::Water => 4.0 * libm::sinf(TAU * 0.4 * t),
            Home::Air => 34.0 + 9.0 * libm::sinf(TAU * 0.55 * t),
            Home::Leaping => 14.0 + 12.0 * libm::sinf(TAU * 0.35 * t),
        };
        if let Some(tapped) = self.tapped_ms {
            // Squash like jelly, and spring back with a small hop.
            let t = tapped as f32 / 1000.0;
            let press = (t / 0.05).min(1.0);
            stretch -= 0.26 * press * libm::expf(-4.2 * t) * libm::cosf(TAU * 2.4 * t);
            if (0.12..0.42).contains(&t) {
                lift += 30.0 * libm::sinf((t - 0.12) / 0.3 * TAU / 2.0);
            }
            if self.sound_ms > 0 {
                stretch += 0.018 * libm::sinf(TAU * 4.0 * t);
            }
        }
        let s = self.animal().sprite;
        let below = self.animal().below_feet;
        let mut scale = (MAX_WIDTH / s.width as f32).min(MAX_HEIGHT / s.height as f32);
        if below > 0.0 {
            scale = scale.min(TAIL_ROOM / below);
        }
        scale *= size;
        let sy = scale * (1.0 + stretch);
        let lean = self.lean + sway;
        let pose = Pose {
            // The feet stay in place, whatever happens to the tail below them.
            x: MIDDLE - below * sy * lean,
            y: self.feet() + below * sy - lift,
            sx: scale * (1.0 - 0.75 * stretch),
            sy,
            lean,
        };
        (pose, lift)
    }

    /// Bands covered by the animal and its shadow.
    fn dirty_rows(&self) -> u32 {
        let (top, bottom) = self.animal().sprite.rows(&self.pose);
        let bottom = bottom.clamp(FEET as i32 + 14, HEIGHT as i32 - 1) as usize;
        let (highest, lowest) = if self.at_sea() {
            (SEA_TOP, SEA_CALM)
        } else {
            (HEIGHT - 1, bottom)
        };
        let first = top.clamp(0, highest as i32) as usize / BAND;
        let last = lowest / BAND;
        (first..=last).fold(0, |bands, b| bands | 1 << b)
    }

    /// xorshift32
    fn random(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }
}

/// How many rows of the band starting at `top` are above row `y`.
fn rows_above(y: i32, top: usize) -> usize {
    (y - top as i32).clamp(0, BAND as i32) as usize
}

/// Half the width of an ellipse around `(MIDDLE, cy)` at row `y`; 0 outside.
fn half_width(y: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    let d = (y - cy) / ry;
    if d.abs() >= 1.0 {
        0.0
    } else {
        rx * libm::sqrtf(1.0 - d * d)
    }
}

/// Fill the pixels within `half` of the middle of a row.
fn fill(line: &mut [u8], half: f32, color: [u8; 2]) {
    let from = (MIDDLE - half).max(0.0) as usize;
    let to = ((MIDDLE + half) as usize).min(WIDTH);
    if from < to {
        // Copying ever longer pieces is faster than going pixel by pixel.
        let part = &mut line[from * 2..to * 2];
        part[..2].copy_from_slice(&color);
        let mut done = 2;
        while done < part.len() {
            let n = done.min(part.len() - done);
            part.copy_within(..n, done);
            done += n;
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    const DT: u32 = 30;
    const STILL: Option<Accel> = Some(Accel {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    });

    fn run(g: &mut Game, ms: u32) -> std::vec::Vec<Sound> {
        (0..ms / DT)
            .filter_map(|_| g.update(DT, STILL).play)
            .collect()
    }

    fn new_game(seed: u32) -> Game {
        static ART: std::sync::OnceLock<Art> = std::sync::OnceLock::new();
        let unpack = || Art::unpacked(std::vec![0; Art::MEMORY].leak()).unwrap();
        Game::new(seed, *ART.get_or_init(unpack), Language::Italian)
    }

    #[test]
    fn every_animal_is_introduced_before_any_comes_back() {
        for seed in 0..50 {
            let mut g = new_game(seed);
            let mut previous = usize::MAX;
            for _ in 0..3 {
                let mut seen = [false; ANIMALS.len()];
                for _ in 0..ANIMALS.len() {
                    let said = run(&mut g, 1200);
                    assert!(said.len() == 1 && said[0] == g.introduction());
                    assert!(!seen[g.animal] && g.animal != previous);
                    (seen[g.animal], previous) = (true, g.animal);
                    g.next();
                    while g.leaving_ms.is_some() {
                        // The introduction of the next one belongs to the next round.
                        let u = g.update(DT, STILL);
                        if u.play.is_some() {
                            g.play = u.play;
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn introductions_vary() {
        let mut g = new_game(7);
        let mut used = [0; zoo::HELLOS];
        for _ in 0..120 {
            let before = g.hello;
            g.turn += 1;
            g.appear();
            assert_ne!(g.hello, before);
            used[g.hello] += 1;
        }
        assert!(used.iter().all(|&n| n > 8), "{used:?}");
    }

    #[test]
    fn tapping_plays_the_sound_once_until_it_ends() {
        let mut g = new_game(5);
        run(&mut g, 300);
        g.tap();
        let said = run(&mut g, DT);
        assert!(
            said.len() == 1 && said[0] == g.animal().sound(Language::Italian),
            "cuts the introduction short"
        );
        g.tap();
        assert_eq!(run(&mut g, DT).len(), 0);
        run(&mut g, 6000);
        g.tap();
        assert_eq!(run(&mut g, DT).len(), 1);
    }

    #[test]
    fn shaking_brings_another_animal() {
        let mut g = new_game(5);
        run(&mut g, 2000);
        let first = g.animal;
        for i in 0..40 {
            let x = libm::sinf(i as f32 * 0.03 * 3.0 * TAU);
            g.update(DT, Some(Accel { x, y: 1.0, z: 0.0 }));
        }
        assert_ne!(g.animal, first);
    }

    #[test]
    fn dims_when_left_alone_and_wakes_on_touch() {
        let mut g = new_game(5);
        run(&mut g, DIM_AFTER_MS + 60);
        assert!(g.update(DT, STILL).dim);
        g.tap();
        assert!(!g.update(DT, STILL).dim);
    }

    #[test]
    fn a_band_not_marked_dirty_renders_the_same() {
        for first in 0..ANIMALS.len() {
            let mut g = new_game(3);
            g.animal = first;
            let mut before = std::vec![[0u8; BAND_BYTES]; BANDS];
            let mut after = [0u8; BAND_BYTES];
            for f in 0..130 {
                match f {
                    40 | 45 | 110 => g.tap(),
                    80 => g.next(),
                    _ => {}
                }
                let x = if (f / 30) % 2 == 0 { 1.0 } else { -1.0 };
                let u = g.update(
                    DT,
                    Some(Accel {
                        x: x * 0.3,
                        y: 0.9,
                        z: 0.0,
                    }),
                );
                for (b, buf) in before.iter_mut().enumerate() {
                    g.render_band(b, &mut after);
                    assert!(
                        u.dirty_bands & (1 << b) != 0 || *buf == after,
                        "frame {f}: band {b}"
                    );
                    *buf = after;
                }
            }
        }
    }
}
