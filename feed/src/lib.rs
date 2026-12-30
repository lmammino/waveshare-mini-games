//! Feed the hungry animals, for toddlers. An animal sits at a table with three
//! things to eat. Touching one makes it fly into the animal's mouth, which eats
//! it and says what it was. After the last one it says thank you, and another
//! hungry animal comes.
//!
//! No hardware code lives here. The platform passes on touches, calls
//! [`Game::update`] with accelerometer readings, sends the bands reported dirty
//! to the display, and plays the returned sound.

#![no_std]

mod art;
mod menu;
mod shake;

use core::f32::consts::{PI, TAU};

pub use art::Art;
pub use menu::{ANIMALS, Animal, FOODS, Food, SOUND_SAMPLE_RATE};
use menu::{MORE, THANKS, clip_ms};
use pack::{Clip, Samples};
use shake::ShakeDetector;
use sprites::{Pose, Sprite, rgb565};

/// Screen size in pixels.
pub const WIDTH: usize = sprites::WIDTH;
pub const HEIGHT: usize = 448;
/// The screen is redrawn in horizontal bands of this many pixel rows.
pub const BAND: usize = sprites::BAND;
pub const BANDS: usize = HEIGHT / BAND;
/// Bytes in one band of RGB565 pixels.
pub const BAND_BYTES: usize = WIDTH * BAND * 2;
const ALL_BANDS: u32 = (1 << BANDS) - 1;

const MIDDLE: f32 = WIDTH as f32 / 2.0;
/// Largest size of a face. Its chin is a little behind the table.
const FACE: f32 = 276.0;
const CHIN: f32 = 338.0;
const TABLE: i32 = 326;
const TABLE_EDGE: i32 = 7;
/// Middles of the plates, and the row where the food stands.
const PLATES: [f32; 3] = [64.0, 184.0, 304.0];
const PLATE: f32 = 419.0;
/// Touches below this row are meant for the food.
const FOOD_TOP: i32 = 312;

/// Time for the food to reach the mouth, and to be eaten; the sounds have four bites.
const FLIGHT_MS: u32 = 380;
const CHEW_MS: u32 = 1050;
const BITE_S: f32 = 0.265;
const LEAVE_MS: u32 = 220;
const MIN_HAPPY_MS: u32 = 2200;
/// Shakes are ignored until the new animal has been there for this long.
const MIN_VISIT_MS: u32 = 1000;
/// Dim the screen after this long without a touch or movement above this many g.
const DIM_AFTER_MS: u32 = 60_000;
const ACTIVITY_G: f32 = 0.12;

const CRUMBS: usize = 8;
const CRUMBS_MS: u32 = 620;
const HEARTS: usize = 5;

/// Accelerometer reading in g. `x` points right and `y` down the screen,
/// positive in the direction things fall.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Accel {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// One clip, or two in a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sound(pub Clip, pub Option<Clip>);

impl Sound {
    pub fn samples(self) -> SoundSamples {
        SoundSamples {
            now: self.0.samples(),
            then: self.1,
        }
    }

    fn ms(self) -> u32 {
        clip_ms(self.0) + self.1.map_or(0, clip_ms)
    }
}

/// Unpacks a [`Sound`] while it plays.
pub struct SoundSamples {
    now: Samples,
    then: Option<Clip>,
}

impl Iterator for SoundSamples {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        self.now.next().or_else(|| {
            self.now = self.then.take()?.samples();
            self.now.next()
        })
    }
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

#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Plate,
    /// Touched, but the animal is still busy with the one before.
    Waiting,
    /// On its way for this many milliseconds.
    Flying(u32),
    Eaten,
}

/// Everything that moves, as it is on the screen.
#[derive(Clone, Copy, Default, PartialEq)]
struct Scene {
    face: Pose,
    mouth: Mouth,
    food: [Option<Pose>; 3],
    crumbs: [Option<(f32, f32)>; CRUMBS],
    hearts: [Option<Pose>; HEARTS],
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Mouth {
    x: f32,
    y: f32,
    rx: f32,
    /// 0 when it is closed.
    ry: f32,
}

pub struct Game {
    animal: usize,
    /// Animals and foods in the order they appear; shuffled again after each round.
    animals: Bag<{ ANIMALS.len() }>,
    foods: Bag<{ FOODS.len() }>,
    food: [(usize, Place); 3],
    /// The food that was eaten last.
    eaten: usize,
    rng: u32,
    /// Time since this animal appeared, was touched, got food in its mouth, had
    /// eaten everything, and began to leave.
    here_ms: u32,
    tickled_ms: Option<u32>,
    chewing_ms: Option<u32>,
    happy_ms: Option<u32>,
    leaving_ms: Option<u32>,
    /// Time until the sound ends, and until the name of the food has been said.
    sound_ms: u32,
    naming_ms: u32,
    idle_ms: u32,
    lean: f32,
    shake: ShakeDetector,
    play: Option<Sound>,
    scene: Scene,
    redraw_all: bool,
    art: Art,
}

impl Game {
    pub fn new(seed: u32, art: Art) -> Self {
        let mut game = Self {
            animal: 0,
            animals: Bag::new(),
            foods: Bag::new(),
            food: [(0, Place::Plate); 3],
            eaten: 0,
            rng: seed | 1,
            here_ms: 0,
            tickled_ms: None,
            chewing_ms: None,
            happy_ms: None,
            leaving_ms: None,
            sound_ms: 0,
            naming_ms: 0,
            idle_ms: 0,
            lean: 0.0,
            shake: ShakeDetector::new(),
            play: None,
            scene: Scene::default(),
            redraw_all: false,
            art,
        };
        game.appear();
        game
    }

    pub fn animal(&self) -> &'static Animal {
        &ANIMALS[self.animal]
    }

    /// The foods that have not been eaten, from left to right.
    pub fn foods(&self) -> [Option<&'static Food>; 3] {
        self.food
            .map(|(f, place)| (place != Place::Eaten).then_some(&FOODS[f]))
    }

    /// The screen was touched. The next [`Game::update`] reports what to do.
    pub fn touch(&mut self, x: i32, y: i32) {
        self.idle_ms = 0;
        if self.leaving_ms.is_some() {
            return;
        }
        // The nearest food: small fingers are not precise.
        let distance = |i: usize| (PLATES[i] - x as f32).abs() as i32;
        let nearest = (0..3)
            .filter(|&i| self.food[i].1 == Place::Plate)
            .min_by_key(|&i| distance(i));
        if let Some(i) = nearest.filter(|_| y >= FOOD_TOP) {
            self.food[i].1 = Place::Waiting;
            return;
        }
        self.tickled_ms = Some(0);
        if self.sound_ms == 0 && nearest.is_some() {
            let n = self.random(MORE.len());
            self.say(Sound(MORE[n], None));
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
        self.idle_ms = self.idle_ms.saturating_add(dt_ms);
        self.sound_ms = self.sound_ms.saturating_sub(dt_ms);
        self.naming_ms = self.naming_ms.saturating_sub(dt_ms);
        for t in [
            &mut self.tickled_ms,
            &mut self.chewing_ms,
            &mut self.happy_ms,
            &mut self.leaving_ms,
        ] {
            *t = t.map(|t| t.saturating_add(dt_ms));
        }
        if let Some(a) = accel {
            let k = dt_ms as f32 / (180.0 + dt_ms as f32);
            self.lean += (a.x.clamp(-1.0, 1.0) * 0.12 - self.lean) * k;
            if self.shake.feed(dt_ms, a) && self.here_ms > MIN_VISIT_MS {
                self.next();
            }
            if self.shake.movement > ACTIVITY_G {
                self.idle_ms = 0;
            }
        }
        if self.leaving_ms.is_some_and(|t| t >= LEAVE_MS) {
            self.appear();
        } else if self.leaving_ms.is_none() {
            self.eat(dt_ms);
        }

        let before = self.scene;
        self.scene = self.arrange();
        let dirty_bands = if core::mem::take(&mut self.redraw_all) {
            ALL_BANDS
        } else {
            self.changes(&before, &self.scene)
        };
        Update {
            dirty_bands,
            play: self.play.take(),
            dim: self.idle_ms >= DIM_AFTER_MS,
        }
    }

    /// Move the food along, and be happy once there is none left.
    fn eat(&mut self, dt_ms: u32) {
        for i in 0..3 {
            if let (food, Place::Flying(t)) = self.food[i] {
                self.food[i].1 = Place::Flying(t + dt_ms);
                if t + dt_ms >= FLIGHT_MS {
                    self.food[i].1 = Place::Eaten;
                    self.eaten = food;
                    self.chewing_ms = Some(0);
                    self.tickled_ms = None;
                    let yum = FOODS[food].yum[self.random(2)];
                    self.say(Sound(FOODS[food].bites, Some(yum)));
                    self.naming_ms = self.sound_ms;
                }
            }
        }
        // One at a time, so that every name is heard to its end.
        let flying = self.food.iter().any(|f| matches!(f.1, Place::Flying(_)));
        if !flying
            && self.naming_ms <= FLIGHT_MS
            && let Some(next) = self.food.iter_mut().find(|f| f.1 == Place::Waiting)
        {
            next.1 = Place::Flying(0);
        }
        if self.sound_ms > 0 || self.food.iter().any(|f| f.1 != Place::Eaten) {
            return;
        }
        match self.happy_ms {
            None => {
                self.happy_ms = Some(0);
                let n = self.random(THANKS.len());
                self.say(Sound(THANKS[n], None));
            }
            Some(MIN_HAPPY_MS..) => self.next(),
            Some(_) => {}
        }
    }

    fn say(&mut self, sound: Sound) {
        self.play = Some(sound);
        self.sound_ms = sound.ms();
    }

    fn appear(&mut self) {
        self.animal = self.animals.take(&mut self.rng);
        self.food = core::array::from_fn(|_| (self.foods.take(&mut self.rng), Place::Plate));
        (
            self.tickled_ms,
            self.chewing_ms,
            self.happy_ms,
            self.leaving_ms,
        ) = (None, None, None, None);
        (self.here_ms, self.naming_ms) = (0, 0);
        let n = self.random(2);
        self.say(Sound(self.animal().hungry[n], None));
        self.redraw_all = true;
    }

    /// A number below `n`.
    fn random(&mut self, n: usize) -> usize {
        random(&mut self.rng) as usize % n
    }

    /// How far the mouth is open, 0..=1.
    fn hunger(&self) -> f32 {
        if let Some(Place::Flying(t)) = self
            .food
            .iter()
            .map(|f| f.1)
            .find(|p| matches!(p, Place::Flying(_)))
        {
            return (t as f32 / 140.0).min(1.0);
        }
        // Closed at every bite.
        if let Some(t) = self.chewing_ms.filter(|&t| t < CHEW_MS) {
            return 0.3 - 0.3 * libm::cosf(TAU * t as f32 / 1000.0 / BITE_S);
        }
        if let Some(t) = self.happy_ms {
            // It talks.
            let talking = if self.sound_ms > 0 { 1.0 } else { 0.0 };
            return talking * (0.25 - 0.25 * libm::cosf(TAU * 3.4 * t as f32 / 1000.0));
        }
        // "Aah!", every few seconds.
        let t = (self.here_ms % 2600) as f32 / 1000.0;
        if (1.0..2.2).contains(&t) {
            0.75 * libm::sinf((t - 1.0) / 1.2 * PI).min(0.8) / 0.8
        } else {
            0.0
        }
    }

    fn arrange(&self) -> Scene {
        let t = self.here_ms as f32 / 1000.0;
        let seconds = |ms: Option<u32>| ms.map(|t| t as f32 / 1000.0);
        // Pop up with a little overshoot, then breathe and sway.
        let mut size = 1.0 - libm::expf(-7.0 * t) * libm::cosf(TAU * 1.6 * t);
        if let Some(gone) = self.leaving_ms {
            size *= 1.0 - gone.min(LEAVE_MS) as f32 / LEAVE_MS as f32;
        }
        let mut stretch = 0.012 * libm::sinf(TAU * 0.45 * t);
        let mut lean = self.lean + 0.02 * libm::sinf(TAU * 0.27 * t);
        let mut lift = 0.0;
        if let Some(t) = seconds(self.tickled_ms) {
            // Squash like jelly.
            let press = (t / 0.05).min(1.0);
            stretch -= 0.2 * press * libm::expf(-4.2 * t) * libm::cosf(TAU * 2.4 * t);
        }
        if let Some(t) = seconds(self.chewing_ms.filter(|&t| t < CHEW_MS)) {
            stretch -= 0.035 * libm::cosf(TAU * t / BITE_S);
        }
        if let Some(t) = seconds(self.happy_ms) {
            // Dance.
            lift = 22.0 * libm::fabsf(libm::sinf(PI * 1.9 * t));
            lean += 0.09 * libm::sinf(PI * 1.9 * t);
        }
        let animal = self.animal();
        let s = animal.face;
        let scale = (FACE / s.width as f32).min(FACE / s.height as f32) * size;
        let sy = scale * (1.0 + stretch);
        let face = Pose {
            x: MIDDLE,
            y: CHIN - lift,
            sx: scale * (1.0 - 0.7 * stretch),
            sy,
            lean,
        };

        let (mx, my, half) = animal.mouth;
        let up = (s.height as f32 - (my - f32::from(s.crop.1))) * face.sy;
        let open = self.hunger();
        let mouth = Mouth {
            x: face.x + up * lean + (mx - f32::from(s.crop.0) - s.width as f32 / 2.0) * face.sx,
            y: face.y - up,
            rx: half * face.sx * (0.7 + 0.3 * open),
            ry: if open < 0.06 {
                0.0
            } else {
                half * face.sy * 0.92 * open
            },
        };

        let food = core::array::from_fn(|i| {
            let (food, place) = self.food[i];
            let s = FOODS[food].picture;
            // On whole pixels, where it is sharp and quick to draw.
            let x = PLATES[i] + if s.width % 2 == 1 { 0.5 } else { 0.0 };
            let rest = Pose {
                x,
                y: PLATE,
                sx: size,
                sy: size,
                lean: 0.0,
            };
            match place {
                Place::Eaten => None,
                Place::Plate => {
                    // One after the other hops: "Take me!"
                    let turn = ((self.here_ms + 2600 - 870 * i as u32) % 2600) as f32 / 1000.0;
                    let hop = if self.here_ms > 1500 && turn < 0.34 {
                        libm::sinf(turn / 0.34 * PI)
                    } else {
                        0.0
                    };
                    Some(Pose {
                        y: PLATE - 13.0 * hop,
                        sy: size * (1.0 + 0.05 * hop),
                        ..rest
                    })
                }
                Place::Waiting => Some(Pose {
                    y: PLATE - 10.0,
                    lean: 0.14 * libm::sinf(TAU * 5.0 * t),
                    ..rest
                }),
                Place::Flying(ms) => {
                    let p = (ms as f32 / FLIGHT_MS as f32).min(1.0);
                    let shrink = 1.0 - 0.6 * p * p;
                    let half = s.height as f32 / 2.0;
                    let y =
                        (PLATE - half) + (mouth.y - (PLATE - half)) * p - 46.0 * libm::sinf(p * PI);
                    Some(Pose {
                        x: rest.x + (mouth.x - rest.x) * p,
                        y: y + half * shrink,
                        sx: shrink,
                        sy: shrink,
                        lean: 0.0,
                    })
                }
            }
        });

        let crumbs = core::array::from_fn(|i| {
            let t = seconds(self.chewing_ms.filter(|&t| t < CRUMBS_MS))?;
            // Two showers, half of them with the second bite.
            let t = t - if i % 2 == 0 { 0.0 } else { BITE_S / 2.0 };
            let aside = (i as f32 - (CRUMBS - 1) as f32 / 2.0) * 34.0;
            let up = 150.0 + 50.0 * ((i * 5) % 4) as f32;
            (t > 0.0).then_some((
                mouth.x + aside * (0.4 + 1.6 * t),
                mouth.y - up * t + 620.0 * t * t,
            ))
        });
        let hearts = core::array::from_fn(|i| {
            let t = seconds(self.happy_ms.filter(|_| self.leaving_ms.is_none()))? - 0.28 * i as f32;
            if !(0.0..1.5).contains(&t) {
                return None;
            }
            let size = (t / 0.2).min((1.5 - t) / 0.3).min(1.0) * if i % 2 == 0 { 1.0 } else { 0.7 };
            let side = [-138.0, 132.0, -92.0, 104.0, -140.0][i];
            let x = MIDDLE + side + 9.0 * libm::sinf(TAU * 0.9 * t + i as f32);
            Some(Pose {
                x,
                y: 250.0 - 130.0 * t,
                sx: size,
                sy: size,
                lean: 0.0,
            })
        });
        Scene {
            face,
            mouth,
            food,
            crumbs,
            hearts,
        }
    }

    /// Bands that differ between two scenes.
    fn changes(&self, a: &Scene, b: &Scene) -> u32 {
        let mut dirty = 0;
        let mut mark = |(top, bottom): (i32, i32)| {
            let (top, bottom) = (top.max(0), bottom.min(HEIGHT as i32 - 1));
            for band in top / BAND as i32..=bottom / BAND as i32 {
                dirty |= 1 << band;
            }
        };
        if (a.face, a.mouth) != (b.face, b.mouth) {
            for s in [a, b] {
                mark(self.animal().face.rows(&s.face));
                mark(s.mouth.rows());
            }
        }
        let foods = a
            .food
            .iter()
            .zip(&b.food)
            .zip(self.food.iter().map(|f| FOODS[f.0].picture));
        let hearts = a.hearts.iter().zip(&b.hearts).zip([&art::HEART; HEARTS]);
        for ((old, new), sprite) in foods.chain(hearts) {
            if old != new {
                [old, new]
                    .into_iter()
                    .flatten()
                    .for_each(|p| mark(sprite.rows(p)));
            }
        }
        for (old, new) in a.crumbs.iter().zip(&b.crumbs) {
            if old != new {
                [old, new]
                    .into_iter()
                    .flatten()
                    .for_each(|c| mark((c.1 as i32 - 6, c.1 as i32 + 7)));
            }
        }
        dirty
    }

    /// What is on the screen now.
    pub fn view(&self) -> View {
        View {
            scene: self.scene,
            animal: self.animal(),
            foods: self.food.map(|f| &FOODS[f.0]),
            crumbs: FOODS[self.eaten].crumbs,
            art: self.art,
        }
    }
}

/// The screen at one moment, which can be drawn by both cores at the same time.
#[derive(Clone, Copy)]
pub struct View {
    scene: Scene,
    animal: &'static Animal,
    foods: [&'static Food; 3],
    crumbs: [u8; 3],
    art: Art,
}

impl View {
    /// Render one band as big-endian RGB565, the byte order the panel expects.
    pub fn render_band(&self, band: usize, out: &mut [u8; BAND_BYTES]) {
        let top = band * BAND;
        let (animal, scene) = (self.animal, &self.scene);
        for (y, line) in (top as i32..).zip(out.as_chunks_mut::<{ WIDTH * 2 }>().0) {
            fill(line, if y < TABLE { animal.wall } else { [0; 3] });
        }
        let draw =
            |s: &Sprite, p: &Pose, out: &mut [u8; BAND_BYTES]| s.draw(self.art.0, p, top, out);
        draw(animal.face, &scene.face, out);
        scene.mouth.draw(top, out);
        for (y, line) in (top as i32..).zip(out.as_chunks_mut::<{ WIDTH * 2 }>().0) {
            if y >= TABLE {
                fill(
                    line,
                    if y < TABLE + TABLE_EDGE {
                        [250, 205, 150]
                    } else {
                        [222, 160, 104]
                    },
                );
            }
        }
        for x in PLATES {
            ellipse(top, out, (x, PLATE - 3.0, 57.0, 17.0), [180, 122, 76], None);
            ellipse(
                top,
                out,
                (x, PLATE - 7.0, 56.0, 16.0),
                [250, 250, 255],
                None,
            );
            ellipse(
                top,
                out,
                (x, PLATE - 7.0, 41.0, 10.0),
                [222, 228, 240],
                None,
            );
        }
        for (pose, food) in scene.food.iter().zip(self.foods) {
            if let Some(pose) = pose {
                draw(food.picture, pose, out);
            }
        }
        for (i, crumb) in scene.crumbs.iter().enumerate() {
            if let Some((x, y)) = *crumb {
                let r = 3.0 + (i % 3) as f32;
                ellipse(top, out, (x, y, r, r), self.crumbs, None);
            }
        }
        for heart in scene.hearts.iter().flatten() {
            draw(&art::HEART, heart, out);
        }
    }
}

type Ellipse = (f32, f32, f32, f32);

impl Mouth {
    fn rows(&self) -> (i32, i32) {
        ((self.y - self.ry) as i32 - 4, (self.y + self.ry) as i32 + 5)
    }

    fn draw(&self, top: usize, out: &mut [u8; BAND_BYTES]) {
        let Self { x, y, rx, ry } = *self;
        if ry <= 0.0 {
            return;
        }
        let inside = (x, y, rx, ry);
        ellipse(top, out, (x, y, rx + 2.5, ry + 2.5), [70, 25, 35], None);
        ellipse(top, out, inside, [130, 25, 50], None);
        ellipse(
            top,
            out,
            (x, y + ry * 0.75, rx * 0.72, ry * 0.62),
            [250, 120, 140],
            Some(inside),
        );
    }
}

/// Draw the part of an ellipse (middle and half axes) that is in the band
/// starting at row `top`, and inside another ellipse.
fn ellipse(
    top: usize,
    out: &mut [u8; BAND_BYTES],
    shape: Ellipse,
    color: [u8; 3],
    within: Option<Ellipse>,
) {
    let (cx, cy, rx, ry) = shape;
    // How much of a pixel is covered, 0..=1.
    let cover = |(cx, cy, rx, ry): Ellipse, x: f32, y: f32| {
        let (dx, dy) = ((x - cx) / rx, (y - cy) / ry);
        ((1.0 - libm::sqrtf(dx * dx + dy * dy)) * rx.min(ry) + 0.5).clamp(0.0, 1.0)
    };
    let from = ((cy - ry) as i32 - 1).max(top as i32);
    let to = ((cy + ry) as i32 + 2).min((top + BAND) as i32);
    for y in from..to {
        let line = &mut out[(y as usize - top) * WIDTH * 2..][..WIDTH * 2];
        let y = y as f32 + 0.5;
        // The ends of this row, a pixel further out.
        let d = (1.0 - ((y - cy) / (ry + 1.0)) * ((y - cy) / (ry + 1.0))).max(0.0);
        let half = (rx + 1.0) * libm::sqrtf(d) + 1.0;
        let (x0, x1) = (
            (cx - half).max(0.0) as usize,
            ((cx + half) as usize + 1).min(WIDTH),
        );
        // Everything between the edges is filled at once; only those need the square roots.
        let mut solid = x1..x1;
        if within.is_none() && ry > 1.0 {
            let d = 1.0 - ((y - cy) / (ry - 1.0)) * ((y - cy) / (ry - 1.0));
            if d > 0.0 {
                let half = (rx - 1.0) * libm::sqrtf(d) - 1.0;
                let from = (cx - half).max(0.0) as usize;
                solid = from..((cx + half).max(0.0) as usize).clamp(from, x1);
                let [r, g, b] = color.map(u32::from);
                line[from * 2..solid.end * 2]
                    .as_chunks_mut::<2>()
                    .0
                    .fill(rgb565(r, g, b).to_be_bytes());
            }
        }
        for x in (x0..solid.start).chain(solid.end..x1) {
            let middle = x as f32 + 0.5;
            let alpha = within
                .map_or(1.0, |w| cover(w, middle, y))
                .min(cover(shape, middle, y));
            blend(&mut line[x * 2..][..2], color, (alpha * 256.0) as u32);
        }
    }
}

/// Mix a colour into a pixel; `alpha` is 0..=256.
fn blend(px: &mut [u8], color: [u8; 3], alpha: u32) {
    if alpha == 0 {
        return;
    }
    let under = u32::from(u16::from_be_bytes([px[0], px[1]]));
    let under = [
        (under >> 11) << 3,
        (under >> 5 & 0x3F) << 2,
        (under & 0x1F) << 3,
    ];
    let mix = |i: usize| (u32::from(color[i]) * alpha + under[i] * (256 - alpha)) >> 8;
    px.copy_from_slice(&rgb565(mix(0), mix(1), mix(2)).to_be_bytes());
}

fn fill(line: &mut [u8; WIDTH * 2], [r, g, b]: [u8; 3]) {
    line.as_chunks_mut::<2>()
        .0
        .fill(rgb565(r.into(), g.into(), b.into()).to_be_bytes());
}

/// Hands out the numbers below `N` in random order, all of them before any comes again.
struct Bag<const N: usize> {
    order: [u8; N],
    left: usize,
}

impl<const N: usize> Bag<N> {
    fn new() -> Self {
        Self {
            order: core::array::from_fn(|i| i as u8),
            left: N,
        }
    }

    fn take(&mut self, rng: &mut u32) -> usize {
        // Handed-out numbers move to the end, the latest to the front of those.
        let mut choices = self.left;
        if self.left == 0 {
            self.left = N;
            // Not one of the latest three: that would be the same food twice on a table.
            self.order.rotate_left(3);
            choices = N - 3;
        } else if self.left > N - 3 {
            choices = N - 3;
        }
        let i = random(rng) as usize % choices;
        self.left -= 1;
        self.order[i..=self.left].rotate_left(1);
        usize::from(self.order[self.left])
    }
}

/// xorshift32
fn random(state: &mut u32) -> u32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    const DT: u32 = 30;
    const STILL: Option<Accel> = Some(Accel {
        x: 0.0,
        y: 1.0,
        z: 0.0,
    });

    fn new_game(seed: u32) -> Game {
        static ART: std::sync::OnceLock<Art> = std::sync::OnceLock::new();
        let unpack = || Art::unpacked(std::vec![0; Art::MEMORY].leak()).unwrap();
        Game::new(seed, *ART.get_or_init(unpack))
    }

    fn run(g: &mut Game, ms: u32) -> Vec<Sound> {
        (0..ms / DT)
            .filter_map(|_| g.update(DT, STILL).play)
            .collect()
    }

    fn names(g: &Game, said: &[Sound]) -> Vec<&'static str> {
        let _ = g;
        let name = |s: &Sound| {
            FOODS
                .iter()
                .find(|f| f.yum.iter().any(|&y| Some(y) == s.1))
                .map(|f| f.name)
        };
        said.iter().filter_map(name).collect()
    }

    #[test]
    fn a_meal() {
        let mut g = new_game(5);
        let animal = g.animal;
        let said = run(&mut g, 2000);
        assert!(said.len() == 1 && g.animal().hungry.contains(&said[0].0));
        for i in [2, 0, 1] {
            let food = g.foods()[i].unwrap().name;
            g.touch(PLATES[i] as i32 + 20, 380);
            let said = run(&mut g, 600);
            assert_eq!(names(&g, &said), [food], "it is eaten at once");
            assert!(g.foods()[i].is_none());
            run(&mut g, 4500);
        }
        assert!(g.happy_ms.is_some() && g.animal == animal);
        run(&mut g, 3000);
        assert!(
            g.animal != animal && g.foods().iter().all(Option::is_some),
            "the next one is hungry"
        );
    }

    #[test]
    fn impatient_fingers_still_hear_every_name() {
        let mut g = new_game(8);
        run(&mut g, 300);
        let mut wanted = g.foods().map(|f| f.unwrap().name).to_vec();
        for _ in 0..12 {
            g.touch(100, 400);
        }
        let (mut said, mut quiet_at) = (Vec::new(), 0);
        for now in (0..11_000).step_by(DT as usize) {
            if let Some(s) = g.update(DT, STILL).play {
                assert!(now + 60 >= quiet_at, "cuts the previous one short");
                if s.1.is_some() {
                    quiet_at = now + s.ms();
                }
                said.push(s);
            }
        }
        let mut heard = names(&g, &said);
        heard.sort();
        wanted.sort();
        assert_eq!(heard, wanted);
    }

    #[test]
    fn touching_the_animal_makes_it_ask_for_more() {
        let mut g = new_game(3);
        run(&mut g, 2500);
        g.touch(180, 150);
        let said = run(&mut g, DT);
        assert!(said.len() == 1 && MORE.contains(&said[0].0));
        g.touch(180, 150);
        assert!(run(&mut g, DT).is_empty(), "not all the time");
        assert!(g.foods().iter().all(Option::is_some));
    }

    #[test]
    fn everybody_gets_a_turn_and_no_food_is_twice_on_the_table() {
        for seed in 0..60 {
            let mut g = new_game(seed);
            let mut previous = usize::MAX;
            for _ in 0..4 {
                let mut seen = [false; ANIMALS.len()];
                for _ in 0..ANIMALS.len() {
                    assert!(!seen[g.animal] && g.animal != previous);
                    (seen[g.animal], previous) = (true, g.animal);
                    let f = g.food.map(|f| f.0);
                    assert!(f[0] != f[1] && f[1] != f[2] && f[0] != f[2]);
                    g.appear();
                }
            }
        }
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
        g.touch(100, 100);
        assert!(!g.update(DT, STILL).dim);
    }

    #[test]
    fn two_clips_play_in_a_row() {
        let (a, b) = (THANKS[0], MORE[0]);
        assert!(
            Sound(a, Some(b))
                .samples()
                .eq(a.samples().chain(b.samples()))
        );
        assert!(Sound(a, None).samples().eq(a.samples()));
    }

    #[test]
    fn a_band_not_marked_dirty_renders_the_same() {
        for first in 0..ANIMALS.len() {
            let mut g = new_game(3 + first as u32);
            g.animal = first;
            let mut before = std::vec![[0u8; BAND_BYTES]; BANDS];
            let mut after = [0u8; BAND_BYTES];
            for f in 0..620 {
                match f {
                    40 => g.touch(60, 400),
                    60 => g.touch(300, 400),
                    65 | 90 => g.touch(180, 100),
                    120 => g.touch(180, 400),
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
                    g.view().render_band(b, &mut after);
                    assert!(
                        u.dirty_bands & (1 << b) != 0 || *buf == after,
                        "frame {f}: band {b}"
                    );
                    *buf = after;
                }
            }
            assert_ne!(g.animal, first, "the meal is over");
        }
    }
}
