//! The sound engine: simulated strings and maracas, recorded piano and
//! xylophone notes, and a voice that names the instruments, all mixed together.
//!
//! [`Synth::render`] is called for a few milliseconds of sound at a time, from
//! a different task than the drawing. The two only share [`Command`]s.

use core::f32::consts::TAU;

use pack::{Clip as Packed, Language, Samples};

use crate::{
    Instrument,
    layout::{HARP_STRINGS, PAN_NOTES},
};

pub const SAMPLE_RATE: u32 = 32_000;
const RATE: f32 = SAMPLE_RATE as f32;

/// Something the player did that makes a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// Silence what is ringing and say the name of the instrument.
    Switch(Instrument),
    /// Press a piano key (0..8, black ones included) or hit a xylophone bar (0..6).
    Strike(Instrument, u8),
    /// Pluck a guitar or bass string at this fraction of its length from the bridge.
    Pluck(Instrument, u8, f32),
    /// Hit a drum, the cymbal, a bongo or a handpan note this far from its middle (0..=1).
    Hit(Instrument, u8, f32),
    /// Blow the trumpet: note 0..6, until [`Command::Stop`] or another note.
    Blow(u8),
    Stop,
    /// Shake one of the maracas this hard (0..=1).
    Rattle(u8, f32),
}

macro_rules! clips {
    ($($name:literal),*) => {
        [$(Packed::new(include_bytes!(concat!(env!("OUT_DIR"), "/sounds/", $name, ".clip")))),*]
    };
}

/// C4 to G4, in the order of the keyboard.
static PIANO: [Packed; 8] = clips![
    "piano.C4",
    "piano.Db4",
    "piano.D4",
    "piano.Eb4",
    "piano.E4",
    "piano.F4",
    "piano.Gb4",
    "piano.G4"
];
static XYLOPHONE: [Packed; 6] = clips![
    "xylophone.C5",
    "xylophone.D5",
    "xylophone.E5",
    "xylophone.G5",
    "xylophone.A5",
    "xylophone.C6"
];
static BELLS: [Packed; 6] = clips![
    "bell.C5", "bell.D5", "bell.E5", "bell.G5", "bell.A5", "bell.C6"
];
static TRUMPET: [Packed; 6] = clips![
    "trumpet.C4",
    "trumpet.D4",
    "trumpet.E4",
    "trumpet.G4",
    "trumpet.A4",
    "trumpet.C5"
];
/// A held trumpet note repeats from this sample to its end, see `tools/loop.py`.
const LOOP_FROM: u32 = 12_800;
static CYMBAL: [Packed; 1] = clips!["cymbal"];
static NAMES: [[Packed; Instrument::ALL.len()]; Language::COUNT] = [
    clips![
        "piano",
        "xylophone",
        "guitar",
        "bass",
        "maracas",
        "drums",
        "bells",
        "trumpet",
        "harp",
        "bongos",
        "handpan"
    ],
    clips![
        "it/piano",
        "it/xylophone",
        "it/guitar",
        "it/bass",
        "it/maracas",
        "it/drums",
        "it/bells",
        "it/trumpet",
        "it/harp",
        "it/bongos",
        "it/handpan"
    ],
];

/// How a string is made and what it sounds like.
pub struct StringKind {
    /// Pitch in Hz.
    pub pitch: f32,
    /// Seconds until the vibration has shrunk to 37 %. The picture uses this too.
    pub ring: f32,
    /// How quickly the high overtones die, 0..=0.5.
    damping: f32,
    /// How sharp the pluck is, 0..=1: a finger on a thick string is dull.
    attack: f32,
}

const fn string(pitch: f32, ring: f32, damping: f32, attack: f32) -> StringKind {
    StringKind {
        pitch,
        ring,
        damping,
        attack,
    }
}

/// Standard tuning, from the thickest string: E2 A2 D3 G3 B3 E4.
pub static GUITAR: [StringKind; 6] = [
    string(82.41, 1.5, 0.20, 0.55),
    string(110.0, 1.4, 0.20, 0.55),
    string(146.83, 1.3, 0.22, 0.60),
    string(196.0, 1.1, 0.24, 0.60),
    string(246.94, 0.9, 0.26, 0.65),
    string(329.63, 0.8, 0.28, 0.65),
];
/// E A D G, an octave higher than a real bass: the small speaker plays nothing below 200 Hz or so.
pub static BASS: [StringKind; 4] = [
    string(82.41, 1.5, 0.30, 0.30),
    string(110.0, 1.4, 0.32, 0.30),
    string(146.83, 1.3, 0.36, 0.30),
    string(196.0, 1.1, 0.40, 0.32),
];

/// C D E G A over two octaves and a bit: whatever strings a child plays, it sounds nice.
pub static HARP: [StringKind; HARP_STRINGS] = [
    string(261.63, 1.5, 0.24, 0.36),
    string(293.66, 1.5, 0.24, 0.36),
    string(329.63, 1.4, 0.24, 0.38),
    string(392.0, 1.3, 0.24, 0.38),
    string(440.0, 1.3, 0.24, 0.40),
    string(523.25, 1.2, 0.17, 0.42),
    string(587.33, 1.2, 0.14, 0.44),
    string(659.26, 1.1, 0.11, 0.46),
    string(783.99, 1.0, 0.08, 0.48),
    string(880.0, 1.0, 0.06, 0.50),
    string(1046.5, 0.9, 0.04, 0.55),
    string(1174.66, 0.9, 0.03, 0.60),
];

/// The strings of an instrument; empty if it has none.
pub(crate) fn kinds(on: Instrument) -> &'static [StringKind] {
    match on {
        Instrument::Guitar => &GUITAR,
        Instrument::Bass => &BASS,
        Instrument::Harp => &HARP,
        _ => &[],
    }
}

/// Longest string: the lowest pitch needs 389 samples.
const LINE: usize = 400;

/// A plucked string after Karplus and Strong: a wave runs around a delay line
/// as long as one period and loses a little, mostly treble, on every round.
struct Str {
    line: [f32; LINE],
    len: usize,
    at: usize,
    damping: f32,
    gain: f32,
    /// All-pass filter for the fraction of a sample that `len` cannot express.
    tune: f32,
    tune_x: f32,
    tune_y: f32,
    before: f32,
    /// Samples until it is too quiet to matter; 0 when at rest.
    left: u32,
}

impl Str {
    const REST: Self = Self {
        line: [0.0; LINE],
        len: 1,
        at: 0,
        damping: 0.0,
        gain: 0.0,
        tune: 0.0,
        tune_x: 0.0,
        tune_y: 0.0,
        before: 0.0,
        left: 0,
    };

    /// `spot` is how far along the string it is plucked: close to the end sounds bright.
    fn pluck(&mut self, kind: &StringKind, spot: f32, rng: &mut Rng) {
        let period = RATE / kind.pitch;
        // The filter delays by about `damping` samples; keep the all-pass between 0.2 and 1.2.
        let len = (period - kind.damping - 0.2) as usize;
        let rest = period - kind.damping - len as f32;
        let ringing = self.left > 0 && self.len == len;
        self.len = len;
        self.damping = kind.damping;
        self.gain = libm::expf(-1.0 / (kind.pitch * kind.ring));
        self.tune = (1.0 - rest) / (1.0 + rest);
        self.left = (kind.ring * 6.0 * RATE) as u32;
        if !ringing {
            self.line = [0.0; LINE];
            (self.at, self.tune_x, self.tune_y, self.before) = (0, 0.0, 0.0, 0.0);
        }

        // A string pulled aside at `spot` and let go pushes on the bridge in
        // rectangular pulses. Some noise stands for the scrape of the finger.
        let spot = spot.clamp(0.06, 0.5);
        let edge = (spot * len as f32) as usize;
        let level = 1.0 / libm::sqrtf(spot * (1.0 - spot));
        let mut pulse = [0.0f32; LINE];
        for (i, p) in pulse[..len].iter_mut().enumerate() {
            *p = level * (if i < edge { 1.0 - spot } else { -spot }) + 0.35 * rng.signed();
        }
        // Smooth it, twice around so that the ends meet.
        let mut sum = 0.0;
        for _ in 0..2 {
            for y in &mut [0.0f32, 0.0] {
                for p in &mut pulse[..len] {
                    *y += (*p - *y) * kind.attack;
                    *p = *y;
                }
            }
        }
        for p in &pulse[..len] {
            sum += p * p;
        }
        let level = 0.24 / libm::sqrtf(sum / len as f32).max(1e-3);
        // The finger stops most of the old vibration.
        for (i, p) in pulse[..len].iter().enumerate() {
            let old = &mut self.line[(self.at + i) % len];
            *old = *old * 0.25 + p * level;
        }
    }

    #[inline(always)]
    fn next(&mut self) -> f32 {
        let out = self.line[self.at];
        let soft = out + (self.before - out) * self.damping;
        self.before = out;
        self.tune_y = self.tune * (soft - self.tune_y) + self.tune_x;
        self.tune_x = soft;
        self.line[self.at] = self.tune_y * self.gain;
        self.at += 1;
        if self.at == self.len {
            self.at = 0;
        }
        out
    }
}

/// A resonance: rings at `pitch`, for longer with a higher `q`.
struct Resonance {
    a1: f32,
    a2: f32,
    b: f32,
    x: [f32; 2],
    y: [f32; 2],
}

impl Resonance {
    fn new(pitch: f32, q: f32) -> Self {
        let w = TAU * pitch / RATE;
        let alpha = libm::sinf(w) / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            a1: -2.0 * libm::cosf(w) / a0,
            a2: (1.0 - alpha) / a0,
            b: alpha / a0,
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }

    #[inline(always)]
    fn next(&mut self, x: f32) -> f32 {
        let y = self.b * (x - self.x[1]) - self.a1 * self.y[0] - self.a2 * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// Beads in a gourd, after Perry Cook's shaker model: each sample there is a
/// small chance that a bead hits the shell; every hit is a tiny burst of noise
/// that makes the shell ring.
struct Maraca {
    /// How fast the beads fly.
    energy: f32,
    hits: f32,
    shell: Resonance,
    /// Force and time of the beads hitting the far side, and then the near side.
    swings: [(f32, u32); 2],
}

impl Maraca {
    /// Chance per sample that one of the beads hits the shell.
    const HIT: f32 = 1600.0 / RATE;

    fn new(pitch: f32) -> Self {
        Self {
            energy: 0.0,
            hits: 0.0,
            shell: Resonance::new(pitch, 3.2),
            swings: [(0.0, 0); 2],
        }
    }

    fn shake(&mut self, force: f32) {
        self.swings = [(force, 1), (0.6 * force, (0.115 * RATE) as u32)];
    }

    fn silent(&self) -> bool {
        self.energy < 1e-4 && self.hits < 1e-4 && self.swings.iter().all(|s| s.1 == 0)
    }

    #[inline(always)]
    fn next(&mut self, rng: &mut Rng) -> f32 {
        for (force, wait) in &mut self.swings {
            if *wait > 0 {
                *wait -= 1;
                if *wait == 0 {
                    self.energy = self.energy.max(*force);
                }
            }
        }
        self.energy *= 0.99925;
        if rng.unit() < Self::HIT {
            self.hits += self.energy;
        }
        let noise = self.hits * rng.signed();
        self.hits *= 0.965;
        self.shell.next(noise)
    }
}

/// How a drum is made. A skin rings at several pitches that do not form a chord.
struct DrumKind {
    /// Pitch in Hz and seconds to ring, when hit in the middle.
    pitch: f32,
    ring: f32,
    /// How much higher it starts: a hard hit stretches the skin.
    bend: f32,
    /// The hiss of the snares, or just the slap of the hand.
    noise: f32,
    noise_ring: f32,
    level: f32,
}

/// Big drum, snare drum, low bongo, high bongo. The big one is higher than a real
/// one, for the sake of the small speaker.
static DRUMS: [DrumKind; 4] = [
    DrumKind {
        pitch: 118.0,
        ring: 0.22,
        bend: 1.1,
        noise: 0.16,
        noise_ring: 0.012,
        level: 0.55,
    },
    DrumKind {
        pitch: 196.0,
        ring: 0.09,
        bend: 0.25,
        noise: 0.50,
        noise_ring: 0.075,
        level: 0.36,
    },
    DrumKind {
        pitch: 236.0,
        ring: 0.17,
        bend: 0.10,
        noise: 0.16,
        noise_ring: 0.006,
        level: 0.46,
    },
    DrumKind {
        pitch: 345.0,
        ring: 0.13,
        bend: 0.10,
        noise: 0.16,
        noise_ring: 0.005,
        level: 0.46,
    },
];

/// Pitches of a round skin compared to its lowest, and how loud each is when
/// the skin is hit in the middle and at the edge.
const SKIN: [(f32, f32, f32); 5] = [
    (1.0, 1.0, 0.30),
    (1.59, 0.22, 0.55),
    (2.14, 0.12, 0.60),
    (2.30, 0.30, 0.28),
    (2.92, 0.05, 0.42),
];

#[derive(Clone, Copy)]
struct Drum {
    /// Each mode turns around a circle that shrinks.
    modes: [[f32; 2]; SKIN.len()],
    bend: f32,
    noise: f32,
    low: f32,
    /// Hits do not start from one sample to the next; that would click.
    onset: f32,
    left: u32,
}

impl Drum {
    const REST: Self = Self {
        modes: [[0.0; 2]; SKIN.len()],
        bend: 0.0,
        noise: 0.0,
        low: 0.0,
        onset: 0.0,
        left: 0,
    };

    fn hit(&mut self, kind: &DrumKind, edge: f32) {
        let edge = edge.clamp(0.0, 1.0);
        for (m, (_, middle, rim)) in self.modes.iter_mut().zip(SKIN) {
            // The hand stops most of the old sound.
            *m = [
                m[0] * 0.3,
                m[1] * 0.3 + kind.level * (middle + (rim - middle) * edge * edge),
            ];
        }
        self.bend = kind.bend;
        self.noise = kind.noise * (1.0 + 0.8 * edge);
        self.onset = 0.0;
        self.left = (kind.ring * 9.0 * RATE) as u32;
    }

    /// Add the next samples to `mix`, at most 64.
    fn render(&mut self, kind: &DrumKind, mix: &mut [f32], rng: &mut Rng) {
        for (i, (m, (ratio, ..))) in self.modes.iter_mut().zip(SKIN).enumerate() {
            let w = TAU * kind.pitch * ratio * (1.0 + self.bend) / RATE;
            // High modes die sooner.
            let keep = libm::expf(-(1.0 + 0.55 * i as f32) / (kind.ring * RATE));
            let (sin, cos) = (keep * libm::sinf(w), keep * libm::cosf(w));
            let [mut x, mut y] = *m;
            for out in mix.iter_mut() {
                (x, y) = (x * cos + y * sin, y * cos - x * sin);
                *out += x;
            }
            *m = [x, y];
        }
        let fade = libm::expf(-1.0 / (kind.noise_ring * RATE));
        for out in mix.iter_mut() {
            let hiss = rng.signed();
            self.low += (hiss - self.low) * 0.25;
            self.onset += (1.0 - self.onset) * 0.05;
            *out += (hiss - self.low) * self.noise * self.onset;
            self.noise *= fade;
        }
        self.bend *= libm::expf(-(mix.len() as f32) / (0.028 * RATE));
        self.left = self.left.saturating_sub(mix.len() as u32);
    }
}

/// A minor pentatonic, the notes C D E G A again: whatever is played together fits.
pub(crate) static PAN: [f32; PAN_NOTES.len()] = [
    220.0, 261.63, 293.66, 329.63, 392.0, 440.0, 523.25, 587.33, 659.26,
];

/// Handpan makers tune three pitches into every note: the note itself, its
/// octave and the fifth above that. Two of them come in pairs slightly apart,
/// which makes them shimmer. The rest is the clang of the steel around the
/// note, and in tune with nothing: that is what sounds like metal.
/// Pitch, loudness when hit in the middle and at the edge, seconds to ring.
const STEEL: [(f32, f32, f32, f32); 9] = [
    (1.0, 0.26, 0.14, 1.6),
    (1.996, 0.085, 0.10, 1.4),
    (2.007, 0.065, 0.09, 1.2),
    (2.991, 0.045, 0.075, 1.0),
    (3.012, 0.030, 0.055, 0.9),
    (4.17, 0.045, 0.080, 0.65),
    (5.43, 0.042, 0.080, 0.50),
    (6.79, 0.032, 0.068, 0.36),
    (8.93, 0.025, 0.058, 0.20),
];
/// How much a note sets off those that share a pitch with it.
const HUM: f32 = 0.10;

/// One note of the handpan.
#[derive(Clone, Copy)]
struct Steel {
    /// Each pitch turns around a circle that shrinks.
    modes: [[f32; 2]; STEEL.len()],
    /// Sine and cosine of a step on those circles, shrinking included.
    steps: [[f32; 2]; STEEL.len()],
    left: u32,
}

impl Steel {
    const REST: Self = Self {
        modes: [[0.0; 2]; STEEL.len()],
        steps: [[0.0; 2]; STEEL.len()],
        left: 0,
    };

    /// `keep` is how much of the old sound goes on; a finger stops most of it.
    fn hit(&mut self, pitch: f32, edge: f32, force: f32, keep: f32) {
        // High notes are smaller and do not ring as long.
        let length = libm::sqrtf(220.0 / pitch);
        for ((m, step), (ratio, middle, rim, ring)) in
            self.modes.iter_mut().zip(&mut self.steps).zip(STEEL)
        {
            *m = [
                m[0] * keep,
                m[1] * keep + force * (middle + (rim - middle) * edge * edge),
            ];
            let w = TAU * pitch * ratio / RATE;
            let shrink = libm::expf(-1.0 / (ring * length * RATE));
            *step = [shrink * libm::sinf(w), shrink * libm::cosf(w)];
        }
        self.left = (STEEL[0].3 * length * 8.0 * RATE) as u32;
    }

    fn render(&mut self, mix: &mut [f32]) {
        for (m, [sin, cos]) in self.modes.iter_mut().zip(self.steps) {
            let [mut x, mut y] = *m;
            // The high ones are soon too quiet to hear.
            if x.abs() + y.abs() < 2e-5 {
                continue;
            }
            for out in mix.iter_mut() {
                (x, y) = (x * cos + y * sin, y * cos - x * sin);
                *out += x;
            }
            *m = [x, y];
        }
        self.left = self.left.saturating_sub(mix.len() as u32);
    }
}

/// A recording being played.
struct Clip {
    samples: Samples,
    /// Once only this many samples are left, `again` starts there; 0 if it doesn't repeat.
    repeats: usize,
    /// Goes on with this when it ends, for as long as it is held.
    again: Option<Samples>,
    level: f32,
    /// Multiplies `level` for every sample: 1.0, or less to fade out quickly.
    fade: f32,
    /// Which key it belongs to.
    key: u8,
}

const SILENCE: Clip = Clip {
    samples: Packed::new(&[0; 4]).samples(),
    repeats: 0,
    again: None,
    level: 0.0,
    fade: 1.0,
    key: u8::MAX,
};

impl Clip {
    fn next(&mut self) -> Option<i16> {
        if self.repeats > 0 && self.samples.len() == self.repeats {
            self.again = Some(self.samples.clone());
        }
        self.samples.next().or_else(|| {
            self.samples = self.again.clone()?;
            self.samples.next()
        })
    }

    fn stop_repeating(&mut self) {
        (self.repeats, self.again) = (0, None);
    }
}
/// Fades to nothing in about 20 ms.
const STOP: f32 = 0.99;
/// The same for a trumpet, more gently, and in a room.
const RELEASE: f32 = 0.9985;
/// `key` of trumpet notes: this plus the number of the note.
const BLOWN: u8 = 0x40;

/// xorshift32
struct Rng(u32);

impl Rng {
    #[inline(always)]
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    /// 0..1
    #[inline(always)]
    fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }

    /// -1..1
    #[inline(always)]
    fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

pub struct Synth {
    strings: [Str; HARP_STRINGS],
    /// Whose strings those are.
    strung: Instrument,
    body: [Resonance; 3],
    /// Slow average of the bass, see [`Self::render`].
    middle: f32,
    maracas: [Maraca; 2],
    drums: [Drum; DRUMS.len()],
    pan: [Steel; PAN.len()],
    clips: [Clip; 10],
    /// Strings and maracas fade out after switching instruments.
    ringing: f32,
    ringing_fade: f32,
    /// Peak level that the limiter follows, and by how much it turns the sound down.
    peak: f32,
    gain: f32,
    rng: Rng,
    language: Language,
}

impl Synth {
    pub fn new(language: Language) -> Self {
        Self {
            strings: [Str::REST; HARP_STRINGS],
            strung: Instrument::Guitar,
            // What makes a guitar sound wooden: the air in the box and the top board.
            body: [
                Resonance::new(205.0, 5.0),
                Resonance::new(410.0, 6.0),
                Resonance::new(730.0, 5.0),
            ],
            middle: 0.0,
            maracas: [Maraca::new(2700.0), Maraca::new(3500.0)],
            drums: [Drum::REST; DRUMS.len()],
            pan: [Steel::REST; PAN.len()],
            clips: [const { SILENCE }; 10],
            ringing: 1.0,
            ringing_fade: 1.0,
            peak: 0.0,
            gain: 1.0,
            rng: Rng(0x2545_F491),
            language,
        }
    }

    pub fn command(&mut self, command: Command) {
        match command {
            Command::Switch(to) => {
                self.ringing_fade = STOP;
                for c in &mut self.clips {
                    c.fade = STOP;
                    c.stop_repeating();
                }
                self.play(NAMES[self.language as usize][to as usize], u8::MAX, 1.0);
            }
            Command::Strike(on, key) => {
                let notes: &[Packed] = match on {
                    Instrument::Piano => &PIANO,
                    Instrument::Bells => &BELLS,
                    _ => &XYLOPHONE,
                };
                let Some(&note) = notes.get(usize::from(key)) else {
                    return;
                };
                // The hammer stops the same string's old vibration.
                for c in self.clips.iter_mut().filter(|c| c.key == key) {
                    c.fade = STOP;
                }
                // Nobody hits twice exactly as hard.
                let level = 0.9 + 0.15 * self.rng.unit();
                // Bells ring on over each other and would drown the rest.
                let level = if on == Instrument::Bells {
                    0.7 * level
                } else {
                    level
                };
                self.play(note, key, level);
            }
            Command::Pluck(on, string, spot) => {
                let Some(kind) = kinds(on).get(usize::from(string)) else {
                    return;
                };
                self.sound_again(on);
                self.strings[usize::from(string)].pluck(kind, spot, &mut self.rng);
            }
            Command::Hit(Instrument::Drums, 2, _) => {
                for c in self.clips.iter_mut().filter(|c| c.key == 2) {
                    c.fade = 0.9995;
                }
                let level = 0.9 + 0.15 * self.rng.unit();
                self.play(CYMBAL[0], 2, level);
            }
            Command::Hit(Instrument::Handpan, note, edge) => {
                let Some(pitch) = PAN.get(usize::from(note)) else {
                    return;
                };
                self.sound_again(Instrument::Handpan);
                // They ring for long, over each other: each has to be quiet.
                let force = 0.6 + 0.1 * self.rng.unit();
                let edge = edge.clamp(0.0, 1.0);
                for (i, (steel, other)) in self.pan.iter_mut().zip(&PAN).enumerate() {
                    let ratio = if other > pitch {
                        other / pitch
                    } else {
                        pitch / other
                    };
                    if i == usize::from(note) {
                        steel.hit(*pitch, edge, force, 0.4);
                    } else if (ratio - 2.0).abs() < 0.02 || (ratio - 3.0).abs() < 0.02 {
                        steel.hit(*other, 0.0, force * HUM, 1.0);
                    }
                }
            }
            Command::Hit(on, which, edge) => {
                let which = usize::from(which & 1) + if on == Instrument::Bongos { 2 } else { 0 };
                self.sound_again(on);
                self.drums[which].hit(&DRUMS[which], edge);
            }
            Command::Blow(note) => {
                let Some(&clip) = TRUMPET.get(usize::from(note)) else {
                    return;
                };
                self.stop_blowing();
                if let Some(c) = self.play(clip, BLOWN + note, 1.5) {
                    c.repeats = clip.len().saturating_sub(LOOP_FROM) as usize;
                }
            }
            Command::Stop => self.stop_blowing(),
            Command::Rattle(which, force) => {
                self.sound_again(Instrument::Maracas);
                self.maracas[usize::from(which & 1)].shake(force * (0.85 + 0.15 * self.rng.unit()));
            }
        }
    }

    fn stop_blowing(&mut self) {
        for c in self
            .clips
            .iter_mut()
            .filter(|c| c.key & BLOWN != 0 && c.key != u8::MAX)
        {
            c.fade = c.fade.min(RELEASE);
        }
    }

    /// Strings, drums and maracas may still be fading out from before.
    fn sound_again(&mut self, on: Instrument) {
        if self.ringing_fade != 1.0 || self.strung != on {
            for s in &mut self.strings {
                s.left = 0;
            }
            self.drums = [Drum::REST; DRUMS.len()];
            self.pan = [Steel::REST; PAN.len()];
            (self.ringing, self.ringing_fade, self.strung) = (1.0, 1.0, on);
        }
    }

    fn play(&mut self, clip: Packed, key: u8, level: f32) -> Option<&mut Clip> {
        // Take a free place, or the one closest to its end.
        let c = self.clips.iter_mut().min_by_key(|c| c.samples.len())?;
        *c = Clip {
            samples: clip.samples(),
            repeats: 0,
            again: None,
            level,
            fade: 1.0,
            key,
        };
        Some(c)
    }

    /// Compute the next samples of the mix.
    pub fn render(&mut self, out: &mut [i16]) {
        for block in out.chunks_mut(64) {
            let mut mix = [0.0f32; 64];
            let mix = &mut mix[..block.len()];
            let n = mix.len();

            for s in self.strings.iter_mut().filter(|s| s.left > 0) {
                if self.strung == Instrument::Bass {
                    // Bending the wave a little to one side adds overtones, by which
                    // the ear finds notes too low for the speaker. Each string on its
                    // own: together they would make tones that belong to neither.
                    for m in mix.iter_mut() {
                        let x = s.next();
                        *m += x + 0.9 * x * x / (1.0 + x.abs());
                    }
                } else {
                    for m in mix.iter_mut() {
                        *m += s.next();
                    }
                }
                s.left = s.left.saturating_sub(n as u32);
            }
            if self.strung == Instrument::Bass {
                // The bending also moves the middle of the wave; take that out again.
                for m in mix.iter_mut() {
                    self.middle += (*m - self.middle) * 0.004;
                    *m = 0.95 * (*m - self.middle);
                }
            } else if self.strung == Instrument::Harp {
                for m in mix.iter_mut() {
                    // A big, light soundboard: hardly any sound of its own.
                    let [_, b, _] = &mut self.body;
                    *m = 0.44 * *m + 0.24 * b.next(*m);
                }
            } else if self.strung == Instrument::Guitar {
                for m in mix.iter_mut() {
                    let [a, b, c] = &mut self.body;
                    *m = 0.42 * *m + 0.6 * a.next(*m) + 0.5 * b.next(*m) + 0.32 * c.next(*m);
                }
            }
            for (drum, kind) in self.drums.iter_mut().zip(&DRUMS).filter(|d| d.0.left > 0) {
                drum.render(kind, mix, &mut self.rng);
            }
            for note in self.pan.iter_mut().filter(|n| n.left > 0) {
                note.render(mix);
            }
            for shaker in self.maracas.iter_mut().filter(|m| !m.silent()) {
                for m in mix.iter_mut() {
                    *m += 1.2 * shaker.next(&mut self.rng);
                }
            }
            if self.ringing_fade != 1.0 {
                for m in mix.iter_mut() {
                    self.ringing *= self.ringing_fade;
                    *m *= self.ringing;
                }
                if self.ringing < 1e-4 {
                    self.ringing = 0.0;
                    self.strings.iter_mut().for_each(|s| s.left = 0);
                    self.drums = [Drum::REST; DRUMS.len()];
                    self.pan = [Steel::REST; PAN.len()];
                }
            }
            for c in self.clips.iter_mut().filter(|c| c.samples.len() > 0) {
                for m in mix.iter_mut() {
                    let Some(s) = c.next() else {
                        break;
                    };
                    *m += f32::from(s) * (c.level / 32_768.0);
                    c.level *= c.fade;
                }
                if c.level < 1e-3 {
                    *c = SILENCE;
                }
            }

            // Many notes at once must be neither louder than one nor distorted.
            for (o, m) in block.iter_mut().zip(mix.iter()) {
                const MOST: f32 = 0.8;
                self.peak = (self.peak * 0.99985).max(m.abs());
                let gain = if self.peak > MOST {
                    MOST / self.peak
                } else {
                    1.0
                };
                // Gently, over a millisecond or two: a sudden step would click.
                self.gain += (gain - self.gain) * 0.02;
                let v = m * self.gain;
                // What slips through meanwhile is rounded off instead of cut.
                let over = (v.abs() - MOST).max(0.0);
                let v = if over > 0.0 {
                    (MOST + 0.18 * over / (over + 0.18)).copysign(v)
                } else {
                    v
                };
                *o = (v * 32_767.0) as i16;
            }
        }
    }
}

/// How far a string has settled after `ms`: 1.0 when just plucked. For the picture.
pub(crate) fn settled(kind: &StringKind, ms: u32) -> f32 {
    libm::expf(-(ms as f32) / 1000.0 / kind.ring)
}

/// Shape of a vibrating string between its ends (0..=1).
pub(crate) fn bow(at: f32) -> f32 {
    // A parabola, hard to tell from half a sine wave and much cheaper.
    let at = at.clamp(0.0, 1.0);
    4.0 * at * (1.0 - at)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{vec, vec::Vec};

    fn play(commands: &[Command], ms: usize) -> Vec<f32> {
        let mut s = Synth::new(Language::English);
        commands.iter().for_each(|c| s.command(*c));
        let mut out = vec![0i16; ms * SAMPLE_RATE as usize / 1000];
        s.render(&mut out);
        out.into_iter().map(|v| f32::from(v) / 32_768.0).collect()
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
    }

    /// Pitch near `about` by comparing the sound with itself some periods later.
    fn pitch(s: &[f32], about: f32) -> f32 {
        const PERIODS: f32 = 10.0;
        let lag = |f: f32| PERIODS * RATE / f;
        let like = |l: usize| {
            (0..12_000)
                .map(|i| f64::from(s[i]) * f64::from(s[i + l]))
                .sum::<f64>()
        };
        let best = (lag(about * 1.03) as usize..lag(about * 0.97) as usize)
            .max_by(|a, b| like(*a).total_cmp(&like(*b)))
            .unwrap();
        let (a, b, c) = (like(best - 1), like(best), like(best + 1));
        PERIODS * RATE / (best as f32 + (0.5 * (a - c) / (a - 2.0 * b + c)) as f32)
    }

    fn all_strings() -> Vec<(Instrument, u8, &'static StringKind)> {
        let guitar = GUITAR
            .iter()
            .enumerate()
            .map(|(i, k)| (Instrument::Guitar, i as u8, k));
        let harp = HARP
            .iter()
            .enumerate()
            .map(|(i, k)| (Instrument::Harp, i as u8, k));
        guitar
            .chain(harp)
            .chain(
                BASS.iter()
                    .enumerate()
                    .map(|(i, k)| (Instrument::Bass, i as u8, k)),
            )
            .collect()
    }

    #[test]
    fn strings_are_in_tune_wherever_they_are_plucked() {
        for (on, i, kind) in all_strings() {
            for spot in [0.1, 0.25, 0.5] {
                let s = play(&[Command::Pluck(on, i, spot)], 700);
                let cents = 1200.0 * (pitch(&s[3000..], kind.pitch) / kind.pitch).log2();
                assert!(
                    cents.abs() < 6.0,
                    "{on:?} string {i} at {spot}: {cents} cents"
                );
            }
        }
    }

    #[test]
    fn strings_ring_and_then_fall_silent() {
        for (on, i, kind) in all_strings() {
            let s = play(&[Command::Pluck(on, i, 0.3)], 12_000);
            let sec = SAMPLE_RATE as usize;
            assert!(rms(&s[..sec / 4]) > 0.05, "{on:?} {i} is too quiet");
            assert!(
                rms(&s[sec..sec + sec / 4]) > 0.004,
                "{on:?} {i} stops too soon"
            );
            assert!((kind.ring * 6.0) < 11.9 && s[s.len() - 1000..].iter().all(|v| v.abs() < 1e-3));
        }
    }

    #[test]
    fn plucking_near_the_end_is_brighter() {
        // Treble: how much the signal changes from sample to sample.
        let treble = |spot| {
            let s = play(&[Command::Pluck(Instrument::Guitar, 0, spot)], 300);
            rms(&s.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>()) / rms(&s)
        };
        assert!(
            treble(0.08) > 1.2 * treble(0.5),
            "{} {}",
            treble(0.08),
            treble(0.5)
        );
    }

    #[test]
    fn the_loudest_mess_does_not_clip_or_blow_up() {
        let mut s = Synth::new(Language::English);
        let mut out = [0i16; 320];
        let mut rng = Rng(7);
        for i in 0..3000u32 {
            let k = (rng.next() % 8) as u8;
            s.command(match rng.next() % 10 {
                0 => Command::Strike(Instrument::Piano, k),
                1 => Command::Strike(Instrument::Xylophone, k),
                2 => Command::Pluck(Instrument::Guitar, k, rng.unit()),
                3 => Command::Rattle(k, 1.0),
                4 => Command::Strike(Instrument::Bells, k),
                5 => Command::Hit(Instrument::Drums, k % 3, rng.unit()),
                6 if k < 4 => Command::Hit(Instrument::Bongos, k % 2, rng.unit()),
                6 => Command::Hit(Instrument::Handpan, k, rng.unit()),
                7 => Command::Blow(k),
                8 => Command::Pluck(Instrument::Harp, k, rng.unit()),
                _ if i % 50 == 0 => Command::Switch(Instrument::ALL[usize::from(k)]),
                _ => Command::Pluck(Instrument::Bass, k, rng.unit()),
            });
            s.render(&mut out);
            assert!(out.iter().all(|v| v.unsigned_abs() <= 32_200));
        }
        s.command(Command::Stop);
        for _ in 0..1500 {
            s.render(&mut out);
        }
        assert!(out.iter().all(|v| v.unsigned_abs() < 30), "does not settle");
    }

    #[test]
    fn notes_start_at_once() {
        let struck = |on, n: u8| (0..n).map(move |i| Command::Strike(on, i));
        let commands = struck(Instrument::Piano, 8)
            .chain(struck(Instrument::Xylophone, 6))
            .chain(struck(Instrument::Bells, 6))
            .chain([
                Command::Rattle(0, 1.0),
                Command::Pluck(Instrument::Guitar, 5, 0.2),
                Command::Pluck(Instrument::Harp, 5, 0.3),
                Command::Hit(Instrument::Drums, 0, 0.1),
                Command::Hit(Instrument::Drums, 1, 0.1),
                Command::Hit(Instrument::Drums, 2, 0.1),
                Command::Hit(Instrument::Bongos, 0, 0.1),
                Command::Hit(Instrument::Bongos, 1, 0.9),
                Command::Hit(Instrument::Handpan, 0, 0.1),
                Command::Hit(Instrument::Handpan, 8, 0.9),
            ]);
        for c in commands {
            let s = play(&[c], 100);
            let most = s.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            let start =
                s.iter().position(|v| v.abs() > 0.2 * most).unwrap() * 1000 / SAMPLE_RATE as usize;
            assert!(start <= 12, "{c:?} starts after {start} ms");
        }
    }

    #[test]
    fn handpan_notes_are_in_tune_and_die_away() {
        for (i, wanted) in PAN.iter().enumerate() {
            let s = play(&[Command::Hit(Instrument::Handpan, i as u8, 0.2)], 13_000);
            let cents = 1200.0 * (pitch(&s[3000..], *wanted) / wanted).log2();
            assert!(cents.abs() < 6.0, "note {i}: {cents} cents");
            assert!(rms(&s[32_000..40_000]) > 0.01, "note {i} stops too soon");
            assert!(s[s.len() - 1000..].iter().all(|v| v.abs() < 1e-3));
        }
    }

    #[test]
    fn trumpet_notes_go_on_evenly_until_stopped() {
        for note in 0..6 {
            let mut s = Synth::new(Language::English);
            s.command(Command::Blow(note));
            let mut out = vec![0i16; 6 * SAMPLE_RATE as usize];
            s.render(&mut out);
            let out: Vec<f32> = out.into_iter().map(|v| f32::from(v) / 32_768.0).collect();
            let levels: Vec<f32> = out[16_000..].chunks(3200).map(rms).collect();
            let (low, high) = levels
                .iter()
                .fold((1.0f32, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
            assert!(
                low > 0.03 && high < 1.3 * low,
                "note {note}: {low} to {high}"
            );
            s.command(Command::Stop);
            let mut out = vec![0i16; 9600];
            s.render(&mut out);
            assert!(out[9000..].iter().all(|v| v.unsigned_abs() < 40));
        }
    }

    #[test]
    fn switching_silences_the_strings() {
        let mut s = Synth::new(Language::English);
        s.command(Command::Pluck(Instrument::Guitar, 0, 0.3));
        let mut out = [0i16; 3200];
        s.render(&mut out);
        s.command(Command::Switch(Instrument::Bass));
        s.clips = [const { SILENCE }; 10];
        s.render(&mut out);
        assert!(out[2000..].iter().all(|v| v.unsigned_abs() < 10));
    }
}
