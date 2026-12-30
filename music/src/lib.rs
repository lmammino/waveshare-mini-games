//! Musical instruments for toddlers: piano, xylophone, guitar, bass, maracas,
//! drums, bells, trumpet, harp, bongos and handpan. Touching plays them, and shaking the board brings the next one.
//!
//! No hardware code lives here. The platform passes touches to [`Toy::touch`]
//! as soon as they happen and accelerometer readings to [`Toy::update`], hands
//! the [`Command`]s that come out to a [`Synth`], and draws the [`View`].

#![no_std]

pub mod layout;
mod pictures;
mod shake;
mod synth;

use core::f32::consts::TAU;

use layout::{
    BARS, BASS_STRINGS, BONGOS, BRIDGE, DRUMS, GUITAR_STRINGS, HARP_STRINGS, LONG, PAN_NOTES,
    SHORT, STRING_LENGTH,
};
pub use pictures::Art;
use pictures::{Move, Pixel, Screen, Shape, StringLook, look};
use shake::ShakeDetector;
pub use synth::{Command, SAMPLE_RATE, Synth};

/// Screen size in pixels, held upright, which is how the display is wired.
pub const WIDTH: usize = SHORT;
pub const HEIGHT: usize = LONG;
/// The screen is redrawn in horizontal bands of this many pixel rows.
pub const BAND: usize = 32;
pub const BANDS: usize = HEIGHT / BAND;
/// Bytes in one band of RGB565 pixels.
pub const BAND_BYTES: usize = WIDTH * BAND * 2;
const ALL_BANDS: u32 = (1 << BANDS) - 1;

/// A new instrument slides in for this long.
const SLIDE_MS: u32 = 280;
/// A piano key stays down for at least this long, or a quick tap would not be seen.
const KEY_DOWN_MS: u32 = 130;
/// Nobody can blow a trumpet for longer than this.
const BREATH_MS: u32 = 7_000;
/// Distance a finger has to slide on a maraca to rattle it again.
const RUB: i32 = 45;
/// Dim the screen after this long without a touch or movement above this many g.
const DIM_AFTER_MS: u32 = 60_000;
const ACTIVITY_G: f32 = 0.12;
/// Turn the picture around when the other long side has pointed down for this long.
const TURN_AFTER_MS: u32 = 350;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instrument {
    Piano,
    Xylophone,
    Guitar,
    Bass,
    Maracas,
    Drums,
    Bells,
    Trumpet,
    Harp,
    Bongos,
    Handpan,
}

impl Instrument {
    /// In the order in which shaking brings them.
    pub const ALL: [Self; 11] = [
        Self::Piano,
        Self::Xylophone,
        Self::Guitar,
        Self::Bass,
        Self::Maracas,
        Self::Drums,
        Self::Bells,
        Self::Trumpet,
        Self::Harp,
        Self::Bongos,
        Self::Handpan,
    ];

    pub fn name(self) -> &'static str {
        [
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
            "handpan",
        ][self as usize]
    }

    fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    /// Middle and radius of the drums, bongos and handpan notes.
    fn skins(self) -> &'static [(f32, f32, f32)] {
        match self {
            Self::Drums => &DRUMS,
            Self::Bongos => &BONGOS,
            Self::Handpan => &PAN_NOTES,
            _ => &[],
        }
    }

    /// Rows of the strings on the sideways screen, or columns for the harp.
    fn strings(self) -> &'static [f32] {
        static HARP: [f32; HARP_STRINGS] = {
            let mut at = [0.0; HARP_STRINGS];
            let mut i = 0;
            while i < HARP_STRINGS {
                at[i] = layout::harp_string(i);
                i += 1;
            }
            at
        };
        match self {
            Self::Harp => &HARP,
            Self::Guitar => &GUITAR_STRINGS,
            Self::Bass => &BASS_STRINGS,
            _ => &[],
        }
    }
}

/// What a finger does, in pixels of the upright screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    Down(i32, i32),
    Move(i32, i32),
    Up,
}

/// Accelerometer reading in g. `x` points right and `y` down the upright
/// screen, positive in the direction things fall.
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
    /// Nobody is playing: dim the screen.
    pub dim: bool,
}

/// Most keys, bars or strings that an instrument has.
const PARTS: usize = 12;

pub struct Toy {
    instrument: Instrument,
    /// The one before, while it slides out, and for how long it has.
    leaving: Option<(Instrument, u32)>,
    /// Time since each key, bar, string or maraca was last played.
    played_ms: [Option<u32>; PARTS],
    finger: Option<Finger>,
    greeted: bool,
    flipped: bool,
    turned_ms: u32,
    idle_ms: u32,
    shake: ShakeDetector,
    drawn: Option<View>,
}

struct Finger {
    x: i32,
    y: i32,
    part: usize,
    /// How far it has slid since it last made a sound.
    slid: i32,
}

impl Default for Toy {
    fn default() -> Self {
        Self::new(Instrument::Piano)
    }
}

impl Toy {
    pub fn new(instrument: Instrument) -> Self {
        Self {
            instrument,
            leaving: None,
            played_ms: [None; PARTS],
            finger: None,
            greeted: false,
            flipped: false,
            turned_ms: 0,
            idle_ms: 0,
            shake: ShakeDetector::new(),
            drawn: None,
        }
    }

    pub fn instrument(&self) -> Instrument {
        self.instrument
    }

    /// A finger touched the screen, slid or left. Call this as soon as it
    /// happens; the sound must not wait for the picture.
    pub fn touch(&mut self, touch: Touch, mut play: impl FnMut(Command)) {
        self.idle_ms = 0;
        let (x, y, down) = match touch {
            Touch::Up => {
                if self.finger.take().is_some() && self.instrument == Instrument::Trumpet {
                    play(Command::Stop);
                }
                return;
            }
            Touch::Down(x, y) => {
                self.shake.forget();
                (x, y, true)
            }
            Touch::Move(x, y) => (x, y, false),
        };
        // Hold it sideways.
        let (x, y) = if self.flipped {
            (HEIGHT as i32 - 1 - y, x)
        } else {
            (y, WIDTH as i32 - 1 - x)
        };
        let (x, y) = (x.clamp(0, LONG as i32 - 1), y.clamp(0, SHORT as i32 - 1));
        let part = self.part_at(x, y);
        let before = self.finger.take().filter(|_| !down);
        let mut slid = before
            .as_ref()
            .map_or(0, |f| f.slid + (f.x - x).abs() + (f.y - y).abs());
        let entered = before.as_ref().is_none_or(|f| f.part != part);
        let mut played = |part: usize, command| {
            self.played_ms[part] = Some(0);
            play(command);
        };
        match self.instrument {
            Instrument::Piano if entered => {
                played(
                    part,
                    Command::Strike(self.instrument, layout::KEY_NOTES[part]),
                );
            }
            Instrument::Xylophone if entered => {
                played(part, Command::Strike(self.instrument, part as u8))
            }
            Instrument::Maracas if entered || slid > RUB => {
                played(
                    part,
                    Command::Rattle(part as u8, if before.is_none() { 1.0 } else { 0.6 }),
                );
                slid = 0;
            }
            Instrument::Bells if entered => {
                played(part, Command::Strike(self.instrument, part as u8))
            }
            Instrument::Trumpet if entered => played(part, Command::Blow(part as u8)),
            Instrument::Drums | Instrument::Bongos | Instrument::Handpan if entered => {
                let (cx, cy, r) = self.instrument.skins()[part];
                let edge = libm::hypotf(x as f32 - cx, y as f32 - cy) / r;
                played(
                    part,
                    Command::Hit(self.instrument, part as u8, edge.min(1.0)),
                );
            }
            Instrument::Guitar | Instrument::Bass | Instrument::Harp => {
                let harp = self.instrument == Instrument::Harp;
                // Along the string, and across all of them.
                let spot = if harp {
                    let (top, bottom) = layout::harp_ends(x as f32);
                    (y as f32 - top) / (bottom - top)
                } else {
                    (BRIDGE - x as f32) / STRING_LENGTH
                };
                let across = |x: i32, y: i32| if harp { x } else { y };
                let to = across(x, y);
                let mut pluck =
                    |i| played(i, Command::Pluck(self.instrument, i as u8, spot.max(0.0)));
                match before {
                    // A tap always finds a string: small fingers do not aim well.
                    None => pluck(part),
                    // Sliding plucks the strings that it crosses, in that order.
                    Some(f) => {
                        let rows = self.instrument.strings();
                        let from = across(f.x, f.y);
                        let crossed =
                            |i: &usize| (rows[*i] > from as f32) != (rows[*i] > to as f32);
                        if to > from {
                            (0..rows.len()).filter(crossed).for_each(&mut pluck);
                        } else {
                            (0..rows.len()).rev().filter(crossed).for_each(&mut pluck);
                        }
                    }
                }
            }
            _ => {}
        }
        self.finger = Some(Finger { x, y, part, slid });
    }

    /// The key, bar, string or maraca nearest to this point of the sideways screen.
    fn part_at(&self, x: i32, y: i32) -> usize {
        let x = x as usize;
        match self.instrument {
            Instrument::Piano => layout::key_at(x, (y as f32) < layout::BLACK_END),
            Instrument::Xylophone => (0..BARS)
                .find(|b| layout::bar_columns(*b).contains(&x))
                .unwrap_or(BARS - 1),
            Instrument::Maracas => usize::from(x >= LONG / 2),
            Instrument::Bells => (x as f32 / layout::BELL_PITCH) as usize,
            Instrument::Trumpet => (x as f32 / layout::NOTE_PITCH) as usize,
            Instrument::Drums | Instrument::Bongos | Instrument::Handpan => {
                let skins = self.instrument.skins();
                let away = |i: &usize| {
                    let (cx, cy, r) = skins[*i];
                    libm::hypotf(x as f32 - cx, y as f32 - cy) - r
                };
                (0..skins.len())
                    .min_by(|a, b| away(a).total_cmp(&away(b)))
                    .unwrap_or(0)
            }
            Instrument::Guitar | Instrument::Bass | Instrument::Harp => {
                let at = if self.instrument == Instrument::Harp {
                    x as f32
                } else {
                    y as f32
                };
                let away = |i: &usize| (self.instrument.strings()[*i] - at).abs();
                (0..self.instrument.strings().len())
                    .min_by(|a, b| away(a).total_cmp(&away(b)))
                    .unwrap_or(0)
            }
        }
    }

    /// Put this instrument away and bring the next one.
    pub fn next(&mut self, mut play: impl FnMut(Command)) {
        self.leaving = Some((self.instrument, 0));
        self.instrument = self.instrument.next();
        self.played_ms = [None; PARTS];
        self.finger = None;
        play(Command::Switch(self.instrument));
    }

    pub fn update(
        &mut self,
        dt_ms: u32,
        accel: Option<Accel>,
        mut play: impl FnMut(Command),
    ) -> Update {
        for t in self.played_ms.iter_mut().flatten() {
            *t = t.saturating_add(dt_ms);
        }
        // Out of breath.
        if self.instrument == Instrument::Trumpet
            && self
                .finger
                .as_ref()
                .is_some_and(|f| self.played_ms[f.part] > Some(BREATH_MS))
        {
            self.finger = None;
            play(Command::Stop);
        }
        if let Some((_, t)) = &mut self.leaving {
            *t += dt_ms;
        }
        self.leaving = self.leaving.filter(|l| l.1 < SLIDE_MS);
        self.idle_ms = self.idle_ms.saturating_add(dt_ms);
        if !self.greeted {
            self.greeted = true;
            play(Command::Switch(self.instrument));
        }
        if let Some(a) = accel {
            if self.shake.feed(dt_ms, a) {
                self.next(&mut play);
            }
            if self.shake.movement > ACTIVITY_G {
                self.idle_ms = 0;
            }
            // Down is the side of the screen where x is 0, or the other one when flipped.
            let upside_down = if self.flipped {
                a.x < -0.45
            } else {
                a.x > 0.45
            };
            let steady = upside_down && self.shake.movement < 0.5 && self.finger.is_none();
            self.turned_ms = if steady { self.turned_ms + dt_ms } else { 0 };
            if self.turned_ms > TURN_AFTER_MS {
                self.flipped = !self.flipped;
                self.turned_ms = 0;
            }
        }
        let view = self.view();
        let dirty_bands = self
            .drawn
            .as_ref()
            .map_or(ALL_BANDS, |before| before.changes(&view));
        self.drawn = Some(view);
        Update {
            dirty_bands,
            dim: self.idle_ms >= DIM_AFTER_MS,
        }
    }

    /// What the screen shows after the latest [`Toy::update`]. A copy, so that
    /// touches can be handled while it is being drawn.
    pub fn view(&self) -> View {
        let slide = self.leaving.map(|(from, t)| {
            let rest = 1.0 - t as f32 / SLIDE_MS as f32;
            (from, (LONG as f32 * (1.0 - rest * rest)) as usize)
        });
        let parts = core::array::from_fn(|i| {
            let held = self.finger.as_ref().is_some_and(|f| f.part == i);
            motion(self.instrument, i, held, self.played_ms[i])
        });
        View {
            instrument: self.instrument,
            slide,
            flipped: self.flipped,
            parts,
        }
    }
}

/// How a key, bar, string or maraca is moving. All zero at rest.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Motion {
    /// How strongly, 0..=1. A pressed key has 1.
    size: f32,
    /// Where it is right now: pixels for bars and strings, radians for maracas.
    at: f32,
}

fn motion(on: Instrument, part: usize, held: bool, played_ms: Option<u32>) -> Motion {
    let Some(ms) = played_ms else {
        return Motion::default();
    };
    let t = ms as f32 / 1000.0;
    let (size, at) = match on {
        Instrument::Piano | Instrument::Trumpet => {
            (if held || ms < KEY_DOWN_MS { 1.0 } else { 0.0 }, 0.0)
        }
        Instrument::Xylophone => {
            let size = libm::expf(-t / 0.17);
            (size, layout::BAR_JUMP * size * libm::cosf(TAU * 7.0 * t))
        }
        // Growing and shrinking; the cymbal tilts instead.
        Instrument::Drums if part == 2 => {
            let size = libm::expf(-t / 0.45);
            (size, size * libm::sinf(TAU * 3.4 * t))
        }
        Instrument::Drums | Instrument::Bongos => {
            let size = libm::expf(-t / 0.12);
            (size, size * libm::cosf(TAU * 9.0 * t))
        }
        // Steel hardly moves, but it shines for a while.
        Instrument::Handpan => {
            let size = libm::expf(-t / 0.4);
            (size, 0.6 * size * libm::cosf(TAU * 6.0 * t))
        }
        Instrument::Bells => {
            let size = libm::expf(-t / 0.8);
            (size, layout::BELL_SWING * size * libm::sinf(TAU * 1.7 * t))
        }
        Instrument::Guitar | Instrument::Bass | Instrument::Harp => {
            let Some(kind) = synth::kinds(on).get(part) else {
                return Motion::default();
            };
            let size = synth::settled(kind, ms);
            // Far slower than the real vibration, which no eye could follow.
            let hz = if on == Instrument::Bass { 5.0 } else { 8.0 };
            (
                size,
                reach(on, part) * size * libm::cosf(TAU * (hz + 0.7 * part as f32) * t),
            )
        }
        Instrument::Maracas => {
            let size = libm::expf(-t / 0.2);
            (size, 0.24 * size * libm::sinf(TAU * 4.6 * t))
        }
    };
    if size < 0.02 {
        Motion::default()
    } else {
        Motion { size, at }
    }
}

/// Furthest a freshly plucked string swings, in pixels. Thin ones swing less.
fn reach(on: Instrument, string: usize) -> f32 {
    match on {
        Instrument::Guitar => 12.0 - 0.9 * string as f32,
        Instrument::Harp => 9.0 - 0.4 * string as f32,
        _ => 19.0 - 2.0 * string as f32,
    }
}

const BRONZE: [f32; 3] = [224.0, 168.0, 96.0];
const STEEL: [f32; 3] = [226.0, 230.0, 238.0];
const GUITAR_LOOKS: [StringLook; 6] = [
    look(4.6, BRONZE, true),
    look(4.0, BRONZE, true),
    look(3.4, BRONZE, true),
    look(2.8, BRONZE, true),
    look(2.2, STEEL, false),
    look(1.8, STEEL, false),
];
const BASS_LOOKS: [StringLook; 4] = [
    look(8.0, STEEL, true),
    look(6.8, STEEL, true),
    look(5.8, STEEL, true),
    look(4.8, STEEL, true),
];

/// Everything that decides what the screen looks like.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    instrument: Instrument,
    /// The previous instrument, and how many pixels it has slid out.
    slide: Option<(Instrument, usize)>,
    flipped: bool,
    parts: [Motion; PARTS],
}

impl View {
    /// Bands that look different in `next`.
    fn changes(&self, next: &Self) -> u32 {
        let whole = |v: &Self| (v.instrument, v.slide, v.flipped);
        if whole(self) != whole(next) || next.slide.is_some() {
            return ALL_BANDS;
        }
        let mut bands = 0;
        for (i, _) in self
            .parts
            .iter()
            .zip(&next.parts)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
        {
            let columns = match self.instrument {
                Instrument::Piano => layout::key_columns(i),
                Instrument::Xylophone => layout::bar_columns(i),
                Instrument::Maracas => i * LONG / 2..(i + 1) * LONG / 2,
                Instrument::Guitar | Instrument::Bass => return ALL_BANDS,
                Instrument::Drums | Instrument::Bongos | Instrument::Handpan => {
                    let (x, _, r) = self.instrument.skins()[i];
                    (x - 1.1 * r).max(0.0) as usize..LONG.min((x + 1.1 * r) as usize + 1)
                }
                Instrument::Bells => {
                    let slot = layout::slot(i, layout::BELL_PITCH);
                    slot.start.saturating_sub(layout::BELL_REACH)
                        ..LONG.min(slot.end + layout::BELL_REACH)
                }
                Instrument::Trumpet => {
                    bands |= self
                        .bands_of(layout::VALVES[0] as usize - 19..layout::VALVES[2] as usize + 19);
                    layout::slot(i, layout::NOTE_PITCH)
                }
                Instrument::Harp => {
                    let (x, far) = (layout::harp_string(i), reach(self.instrument, i) + 8.0);
                    (x - far).max(0.0) as usize..LONG.min((x + far) as usize + 1)
                }
            };
            bands |= self.bands_of(columns);
        }
        bands
    }

    /// Bands that contain some of these columns of the sideways screen.
    fn bands_of(&self, columns: core::ops::Range<usize>) -> u32 {
        let (first, last) = (columns.start, columns.end - 1);
        let (first, last) = if self.flipped {
            (LONG - 1 - last, LONG - 1 - first)
        } else {
            (first, last)
        };
        (first / BAND..=last / BAND).fold(0, |bands, b| bands | 1 << b)
    }

    /// Render one band as big-endian RGB565, the byte order the panel expects.
    pub fn render_band(&self, art: &Art, band: usize, out: &mut [u8; BAND_BYTES]) {
        let (pixels, _) = out.as_chunks_mut::<2>();
        for (i, row) in pixels.as_chunks_mut::<WIDTH>().0.iter_mut().enumerate() {
            let y = band * BAND + i;
            let x = if self.flipped { LONG - 1 - y } else { y };
            match self.slide {
                Some((from, gone)) if x + gone < LONG => {
                    draw_column(art, from, &[Motion::default(); PARTS], x + gone, row)
                }
                Some((_, gone)) => {
                    draw_column(art, self.instrument, &self.parts, x + gone - LONG, row)
                }
                None => draw_column(art, self.instrument, &self.parts, x, row),
            }
            if !self.flipped {
                row.reverse();
            }
        }
    }
}

/// Draw column `x` of the sideways screen from top to bottom.
fn draw_column(art: &Art, on: Instrument, parts: &[Motion; PARTS], x: usize, out: &mut [Pixel]) {
    match on {
        Instrument::Piano => {
            let picture = |key: usize| {
                if parts[key].size > 0.0 {
                    Screen::PianoDown
                } else {
                    Screen::PianoUp
                }
            };
            const SPLIT: usize = layout::BLACK_END as usize;
            out[..SPLIT].copy_from_slice(&art.column(picture(layout::key_at(x, true)), x)[..SPLIT]);
            out[SPLIT..]
                .copy_from_slice(&art.column(picture(layout::key_at(x, false)), x)[SPLIT..]);
        }
        Instrument::Xylophone => {
            let bar = (0..BARS)
                .find(|b| layout::bar_columns(*b).contains(&x))
                .unwrap_or(0);
            let Motion { size, at } = parts[bar];
            let still = art.column(Screen::Xylophone, x);
            if size == 0.0 {
                out.copy_from_slice(still);
                return;
            }
            out.copy_from_slice(art.column(Screen::XylophoneFrame, x));
            let middle = layout::BAR_PITCH * (bar as f32 + 0.5);
            if (x as f32 + 0.5 - middle).abs() > layout::BAR_WIDTH / 2.0 {
                return;
            }
            let half = layout::BAR_LENGTH[bar] / 2.0;
            let (top, bottom) = (
                (layout::BAR_MIDDLE - half) as usize,
                (layout::BAR_MIDDLE + half) as usize,
            );
            let to = (top as i32 + libm::roundf(at) as i32) as usize;
            let shine = (size * 13.0) as u32;
            for (o, s) in out[to..to + bottom - top]
                .iter_mut()
                .zip(&still[top..bottom])
            {
                *o = pictures::blend(*s, pictures::WHITE, shine);
            }
        }
        Instrument::Guitar | Instrument::Bass => {
            let (picture, looks) = match on {
                Instrument::Guitar => (Screen::Guitar, &GUITAR_LOOKS[..]),
                _ => (Screen::Bass, &BASS_LOOKS[..]),
            };
            out.copy_from_slice(art.column(picture, x));
            if x as f32 > BRIDGE {
                return;
            }
            let bow = synth::bow((BRIDGE - x as f32) / STRING_LENGTH);
            for (i, (y, look)) in on.strings().iter().zip(looks).enumerate() {
                pictures::draw_string(
                    out,
                    x,
                    *y,
                    parts[i].at * bow,
                    reach(on, i) * parts[i].size * bow,
                    look,
                );
            }
        }
        Instrument::Maracas => {
            out.copy_from_slice(art.column(Screen::Maracas, x));
            let which = usize::from(x >= LONG / 2);
            pictures::draw_maraca(art, out, x, which, parts[which].at);
        }
        Instrument::Drums | Instrument::Bongos | Instrument::Handpan | Instrument::Bells => {
            let pictures = match on {
                Instrument::Drums => (Screen::Drums, Screen::DrumsFrame),
                Instrument::Bongos => (Screen::Bongos, Screen::BongosFrame),
                Instrument::Handpan => (Screen::Handpan, Screen::HandpanFrame),
                _ => (Screen::Bells, Screen::BellsFrame),
            };
            out.copy_from_slice(art.column(pictures.0, x));
            let moving = || (0..PARTS).filter(|i| parts[*i].size > 0.0);
            for i in moving() {
                pictures::clear(art, out, x, pictures.1, &shape(on, i));
            }
            for i in moving() {
                draw_moving(art, out, x, pictures, on, i, parts[i]);
            }
        }
        Instrument::Trumpet => {
            let picture = |down: bool| {
                if down {
                    Screen::TrumpetDown
                } else {
                    Screen::TrumpetUp
                }
            };
            let note = (0..layout::NOTES).find(|i| parts[*i].size > 0.0);
            let valve = (0..3).find(|v| layout::valve_columns(*v).contains(&x));
            let pressed = matches!((note, valve), (Some(n), Some(v)) if layout::FINGERING[n][v]);
            let button = (x as f32 / layout::NOTE_PITCH) as usize;
            let button = parts[button.min(layout::NOTES - 1)].size > 0.0;
            out.copy_from_slice(art.column(picture(button), x));
            const VALVES: usize = layout::VALVE_TOP;
            out[..VALVES].copy_from_slice(&art.column(picture(pressed), x)[..VALVES]);
        }
        Instrument::Harp => {
            out.copy_from_slice(art.column(Screen::Harp, x));
            for (i, at) in on.strings().iter().enumerate() {
                let Motion { size, at: off } = parts[i];
                // Harpists find their way by the red C strings.
                let color = if i % 5 == 0 { HARP_RED } else { HARP_CREAM };
                pictures::draw_upright_string(
                    out,
                    x,
                    *at,
                    layout::harp_ends(*at),
                    (off, reach(on, i) * size),
                    2.6 - 0.1 * i as f32,
                    color,
                );
            }
        }
    }
}

const HARP_RED: Pixel = 0xE126u16.to_be_bytes();
const HARP_CREAM: Pixel = 0xF75Au16.to_be_bytes();

/// What moves when this drum, bongo or bell is played.
fn shape(on: Instrument, part: usize) -> Shape {
    match on.skins().get(part) {
        // One more pixel for the soft edge.
        Some(&(x, y, r)) => Shape::Round { x, y, r: r + 1.0 },
        None => {
            let slot = layout::slot(part, layout::BELL_PITCH);
            Shape::Box {
                columns: (slot.start, slot.end),
                rows: (layout::BELL_TOP - 1.0, layout::BELL_END[part]),
            }
        }
    }
}

fn draw_moving(
    art: &Art,
    out: &mut [Pixel],
    x: usize,
    pictures: (Screen, Screen),
    on: Instrument,
    part: usize,
    Motion { size, at }: Motion,
) {
    let shine = match on {
        Instrument::Bells => 5.0,
        Instrument::Handpan => 15.0,
        _ => 9.0,
    };
    let shine = (size * shine) as u32;
    let how = if let Some(&(cx, cy, r)) = on.skins().get(part) {
        if (x as f32 - cx).abs() > 1.1 * r {
            return;
        }
        let (across, down) = if (on, part) == (Instrument::Drums, 2) {
            // Seen from above, a tilted disc is narrower one way.
            (1.0 + 0.16 * at.abs(), 1.0 + 0.05 * size)
        } else {
            (1.0 - 0.05 * at, 1.0 - 0.05 * at)
        };
        Move {
            around: (cx, cy),
            right: (across, 0.0),
            down: (0.0, down),
            shine,
        }
    } else {
        let slot = layout::slot(part, layout::BELL_PITCH);
        if x + layout::BELL_REACH < slot.start || x > slot.end + layout::BELL_REACH {
            return;
        }
        // Turned around the hook; good enough for such small angles.
        let (sin, cos) = (at, 1.0 - at * at / 2.0);
        let middle = layout::BELL_PITCH * (part as f32 + 0.5);
        Move {
            around: (middle, layout::BELL_TOP),
            right: (cos, -sin),
            down: (sin, cos),
            shine,
        }
    };
    pictures::draw_moved(art, out, x, pictures, &shape(on, part), &how);
}

/// The samples of a 16-bit mono WAV file as little-endian bytes; empty if malformed.
fn wav_pcm(wav: &[u8]) -> &[u8] {
    let mut rest = wav.get(12..).unwrap_or(&[]);
    while let Some((head, body)) = rest.split_at_checked(8) {
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if &head[..4] == b"data" {
            return &body[..len.min(body.len()) & !1];
        }
        rest = body.get(len.saturating_add(len & 1)..).unwrap_or(&[]);
    }
    &[]
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{vec, vec::Vec};

    const DT: u32 = 30;
    /// Held sideways, the way up that is not flipped.
    const STILL: Accel = Accel {
        x: -1.0,
        y: 0.0,
        z: 0.0,
    };

    fn toy(on: Instrument) -> Toy {
        let mut t = Toy::new(on);
        t.update(DT, Some(STILL), |_| {});
        t
    }

    /// Touch a point of the sideways screen.
    fn touch(t: &mut Toy, make: fn(i32, i32) -> Touch, x: f32, y: f32) -> Vec<Command> {
        let (x, y) = (x as i32, y as i32);
        let mut out = vec![];
        let at = if t.flipped {
            make(y, HEIGHT as i32 - 1 - x)
        } else {
            make(WIDTH as i32 - 1 - y, x)
        };
        t.touch(at, |c| out.push(c));
        out
    }

    fn tap(t: &mut Toy, x: f32, y: f32) -> Vec<Command> {
        let out = touch(t, Touch::Down, x, y);
        t.touch(Touch::Up, |_| {});
        out
    }

    #[test]
    fn piano_keys_play_their_note() {
        let mut t = toy(Instrument::Piano);
        for flipped in [false, true] {
            t.flipped = flipped;
            let strike = |n| vec![Command::Strike(Instrument::Piano, n)];
            for (i, note) in [0, 2, 4, 5, 7].into_iter().enumerate() {
                assert_eq!(
                    tap(&mut t, layout::WHITE_WIDTH * (i as f32 + 0.5), 310.0),
                    strike(note)
                );
            }
            for (left, note) in layout::BLACK_LEFT.into_iter().zip([1, 3, 6]) {
                assert_eq!(
                    tap(&mut t, left + layout::BLACK_WIDTH / 2.0, 140.0),
                    strike(note)
                );
            }
        }
    }

    #[test]
    fn sliding_along_the_keys_plays_each_once() {
        for (on, notes) in [
            (Instrument::Piano, vec![0, 2, 4, 5, 7]),
            (Instrument::Xylophone, vec![0, 1, 2, 3, 4, 5]),
            (Instrument::Bells, vec![0, 1, 2, 3, 4, 5]),
        ] {
            let mut t = toy(on);
            let mut played = touch(&mut t, Touch::Down, 5.0, 300.0);
            for x in (10..440).step_by(7) {
                played.extend(touch(&mut t, Touch::Move, x as f32, 300.0));
            }
            assert_eq!(
                played,
                notes
                    .into_iter()
                    .map(|n| Command::Strike(on, n))
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn strings_are_plucked_and_strummed_in_order() {
        for on in [Instrument::Guitar, Instrument::Bass] {
            let mut t = toy(on);
            let rows = on.strings();
            for (i, y) in rows.iter().enumerate() {
                assert!(
                    matches!(tap(&mut t, 200.0, y + 15.0)[..], [Command::Pluck(o, n, _)] if (o, n) == (on, i as u8))
                );
            }
            // A quick strum only reports a few points on the way.
            let strum = |t: &mut Toy, ys: [f32; 4]| {
                let mut out = touch(t, Touch::Down, 250.0, ys[0]);
                ys[1..]
                    .iter()
                    .for_each(|y| out.extend(touch(t, Touch::Move, 260.0, *y)));
                out.iter()
                    .map(|c| {
                        if let Command::Pluck(_, n, _) = c {
                            *n
                        } else {
                            99
                        }
                    })
                    .collect::<Vec<_>>()
            };
            let n = rows.len() as u8;
            // The tap plucks the first string; crossing it plucks it again.
            assert_eq!(
                strum(&mut t, [60.0, 150.0, 290.0, 367.0]).last(),
                Some(&(n - 1))
            );
            let up = strum(&mut t, [367.0, 290.0, 150.0, 5.0]);
            assert_eq!(up[1..], (0..n).rev().collect::<Vec<_>>());
        }
    }

    #[test]
    fn a_trumpet_note_lasts_as_long_as_the_finger_or_the_breath() {
        let mut t = toy(Instrument::Trumpet);
        assert_eq!(touch(&mut t, Touch::Down, 40.0, 300.0), [Command::Blow(0)]);
        assert_eq!(touch(&mut t, Touch::Move, 50.0, 310.0), []);
        assert_eq!(touch(&mut t, Touch::Move, 100.0, 310.0), [Command::Blow(1)]);
        assert_eq!(touch(&mut t, |_, _| Touch::Up, 0.0, 0.0), [Command::Stop]);
        assert_eq!(touch(&mut t, |_, _| Touch::Up, 0.0, 0.0), []);
        touch(&mut t, Touch::Down, 440.0, 20.0);
        let mut said = vec![];
        for _ in 0..2 * BREATH_MS / DT {
            t.update(DT, Some(STILL), |c| said.push(c));
        }
        assert_eq!(said, [Command::Stop]);
        assert!(t.view().parts.iter().all(|p| p.size == 0.0));
    }

    #[test]
    fn harp_strings_are_plucked_in_order() {
        let mut t = toy(Instrument::Harp);
        let mut out = touch(&mut t, Touch::Down, 0.0, 180.0);
        for x in [100.0, 210.0, 330.0, 447.0] {
            out.extend(touch(&mut t, Touch::Move, x, 180.0));
        }
        let notes: Vec<_> = out
            .iter()
            .map(|c| {
                if let Command::Pluck(Instrument::Harp, n, _) = c {
                    *n
                } else {
                    99
                }
            })
            .collect();
        assert_eq!(notes[1..], (0..HARP_STRINGS as u8).collect::<Vec<_>>());
    }

    #[test]
    fn round_things_know_where_they_are_hit() {
        for on in [Instrument::Drums, Instrument::Bongos, Instrument::Handpan] {
            let mut t = toy(on);
            for (i, (x, y, r)) in on.skins().iter().enumerate() {
                assert!(
                    matches!(tap(&mut t, *x, *y)[..], [Command::Hit(o, n, e)] if (o, n) == (on, i as u8) && e < 0.05)
                );
                assert!(
                    matches!(tap(&mut t, x + 0.6 * r, y - 0.6 * r)[..], [Command::Hit(_, n, e)] if n == i as u8 && e > 0.8)
                );
            }
        }
    }

    #[test]
    fn maracas_rattle_when_tapped_or_rubbed() {
        let mut t = toy(Instrument::Maracas);
        assert_eq!(tap(&mut t, 100.0, 100.0), [Command::Rattle(0, 1.0)]);
        assert_eq!(
            touch(&mut t, Touch::Down, 350.0, 100.0),
            [Command::Rattle(1, 1.0)]
        );
        assert_eq!(touch(&mut t, Touch::Move, 350.0, 110.0), []);
        assert_eq!(
            touch(&mut t, Touch::Move, 350.0, 160.0),
            [Command::Rattle(1, 0.6)]
        );
    }

    #[test]
    fn shaking_brings_every_instrument_in_turn_and_names_it() {
        let mut t = Toy::default();
        let mut said = vec![];
        t.update(DT, Some(STILL), |c| said.push(c));
        for _ in Instrument::ALL {
            for i in 0..90 {
                // Shake for a second, then hold still.
                let push = if i < 33 {
                    1.2 * libm::sinf(i as f32 * DT as f32 / 1000.0 * 3.0 * TAU)
                } else {
                    0.0
                };
                t.update(DT, Some(Accel { y: push, ..STILL }), |c| said.push(c));
            }
        }
        let expected = Instrument::ALL
            .into_iter()
            .chain([Instrument::Piano])
            .map(Command::Switch);
        assert_eq!(said, expected.collect::<Vec<_>>());
    }

    #[test]
    fn drumming_on_the_screen_does_not_switch() {
        let mut t = toy(Instrument::Maracas);
        for i in 0..400 {
            if i % 9 == 0 {
                tap(&mut t, 100.0, 100.0);
            }
            let z = if i % 9 == 0 {
                1.6
            } else if i % 9 == 1 {
                -0.8
            } else {
                0.0
            };
            t.update(DT, Some(Accel { z, ..STILL }), |_| panic!("switched"));
        }
    }

    #[test]
    fn turns_with_the_board_but_not_when_flat() {
        let mut t = toy(Instrument::Piano);
        let mut hold = |x: f32, z: f32| {
            for _ in 0..60 {
                t.update(DT, Some(Accel { x, y: 0.0, z }), |_| {});
            }
            t.flipped
        };
        assert!(
            !hold(-1.0, 0.0)
                && hold(1.0, 0.0)
                && hold(0.1, 1.0)
                && hold(-0.2, 1.0)
                && !hold(-0.8, 0.6)
        );
    }

    #[test]
    fn dims_when_left_alone_and_wakes_on_touch() {
        let mut t = toy(Instrument::Guitar);
        for _ in 0..DIM_AFTER_MS / DT {
            t.update(DT, Some(STILL), |_| {});
        }
        assert!(t.update(DT, Some(STILL), |_| {}).dim);
        tap(&mut t, 10.0, 10.0);
        assert!(!t.update(DT, Some(STILL), |_| {}).dim);
    }

    #[test]
    fn pictures_need_the_right_amount_of_memory() {
        // Odd start: the pictures have to align themselves.
        let memory = vec![0; Art::MEMORY + 1].leak();
        assert!(Art::unpacked(&mut memory[1..]).is_some());
        assert!(Art::unpacked(vec![0; Art::MEMORY - 4].leak()).is_none());
    }

    #[test]
    fn a_band_not_marked_dirty_renders_the_same() {
        let art = Art::unpacked(vec![0; Art::MEMORY].leak()).unwrap();
        for (on, flipped) in Instrument::ALL
            .into_iter()
            .flat_map(|i| [(i, false), (i, true)])
        {
            let mut t = Toy::new(on);
            t.flipped = flipped;
            let accel = Accel {
                x: if flipped { 1.0 } else { -1.0 },
                y: 0.0,
                z: 0.0,
            };
            let mut before = vec![[0u8; BAND_BYTES]; BANDS];
            let mut after = [0u8; BAND_BYTES];
            for f in 0..110 {
                match f {
                    5 | 40 => drop(tap(&mut t, 80.0, 100.0)),
                    12 => drop(tap(&mut t, 440.0, 300.0)),
                    20 => drop(touch(&mut t, Touch::Down, 230.0, 200.0)),
                    30 => t.touch(Touch::Up, |_| {}),
                    90 => t.next(|_| {}),
                    _ => {}
                }
                let u = t.update(DT, Some(accel), |_| {});
                let view = t.view();
                for (b, old) in before.iter_mut().enumerate() {
                    view.render_band(&art, b, &mut after);
                    assert!(
                        u.dirty_bands & (1 << b) != 0 || *old == after,
                        "{on:?}: frame {f}, band {b}"
                    );
                    *old = after;
                }
            }
        }
    }
}
