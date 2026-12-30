//! Where things are on the screen, held sideways: `x` runs along the long side
//! and `y` down the short one. `examples/draw-pictures.rs` draws them there.

use core::ops::Range;

/// Size of the screen held sideways.
pub const LONG: usize = 448;
pub const SHORT: usize = 368;

pub const WHITE_KEYS: usize = 5;
pub const WHITE_WIDTH: f32 = LONG as f32 / WHITE_KEYS as f32;
/// Left edges of the black keys: like on a real piano, not quite centred on the gaps.
pub const BLACK_LEFT: [f32; 3] = [58.0, 153.0, 326.0];
pub const BLACK_WIDTH: f32 = 54.0;
/// The keys start below the lid; black ones end here.
pub const KEYS_TOP: f32 = 46.0;
pub const BLACK_END: f32 = 226.0;
/// Place of each key in the scale from C to G, white ones first.
pub const KEY_NOTES: [u8; 8] = [0, 2, 4, 5, 7, 1, 3, 6];

pub const BARS: usize = 6;
pub const BAR_PITCH: f32 = LONG as f32 / BARS as f32;
pub const BAR_WIDTH: f32 = 62.0;
pub const BAR_MIDDLE: f32 = 184.0;
/// Length of each bar, the lowest note first.
pub const BAR_LENGTH: [f32; BARS] = [316.0, 296.0, 278.0, 254.0, 238.0, 216.0];
/// Furthest a bar jumps when hit.
pub const BAR_JUMP: f32 = 9.0;

pub const GUITAR_STRINGS: [f32; 6] = [49.0, 103.0, 157.0, 211.0, 265.0, 319.0];
pub const BASS_STRINGS: [f32; 4] = [58.0, 142.0, 226.0, 310.0];
/// The strings are fixed here, at the bridge, and run off the left side.
pub const BRIDGE: f32 = 424.0;
/// Length of the strings, most of it off screen.
pub const STRING_LENGTH: f32 = 700.0;

pub const MARACA_WIDTH: usize = 172;
pub const MARACA_HEIGHT: usize = 344;
/// The point of the picture around which it turns, and where that is on the screen.
pub const MARACA_GRIP: (f32, f32) = (86.0, 296.0);
pub const MARACA_AT: [(f32, f32); 2] = [(150.0, 314.0), (298.0, 314.0)];
pub const MARACA_TILT: [f32; 2] = [-0.21, 0.21];

/// Columns taken up by a piano key, white ones first.
pub fn key_columns(key: usize) -> Range<usize> {
    if key < WHITE_KEYS {
        (key * LONG / WHITE_KEYS)..((key + 1) * LONG / WHITE_KEYS)
    } else {
        let left = BLACK_LEFT[key - WHITE_KEYS];
        left as usize..(left + BLACK_WIDTH) as usize
    }
}

/// The piano key at this column, above or below the end of the black ones.
pub fn key_at(x: usize, among_black: bool) -> usize {
    (WHITE_KEYS..WHITE_KEYS + BLACK_LEFT.len())
        .find(|k| among_black && key_columns(*k).contains(&x))
        .unwrap_or_else(|| {
            (0..WHITE_KEYS)
                .find(|k| key_columns(*k).contains(&x))
                .unwrap_or(WHITE_KEYS - 1)
        })
}

/// Columns of a xylophone bar and the gaps beside it.
pub fn bar_columns(bar: usize) -> Range<usize> {
    (bar * LONG / BARS)..((bar + 1) * LONG / BARS)
}

/// Middle and radius of the big drum, the snare drum and the cymbal, seen from above.
pub const DRUMS: [(f32, f32, f32); 3] = [
    (134.0, 224.0, 126.0),
    (352.0, 268.0, 90.0),
    (334.0, 90.0, 80.0),
];
/// The same for the two bongos, the lower one first.
pub const BONGOS: [(f32, f32, f32); 2] = [(130.0, 184.0, 118.0), (346.0, 184.0, 95.0)];

/// The handpan, and its notes from the lowest up: the dome in the middle, then
/// from the side of the player on alternating sides, as on a real one.
pub const PAN: (f32, f32, f32) = (224.0, 184.0, 178.0);
pub const PAN_NOTES: [(f32, f32, f32); 9] = [
    (224.0, 184.0, 46.0),
    (177.3, 296.7, 42.0),
    (270.7, 296.7, 41.0),
    (111.3, 230.7, 40.0),
    (336.7, 230.7, 39.0),
    (111.3, 137.3, 38.0),
    (336.7, 137.3, 37.0),
    (177.3, 71.3, 36.0),
    (270.7, 71.3, 35.0),
];

pub const BELLS: usize = 6;
pub const BELL_PITCH: f32 = LONG as f32 / BELLS as f32;
/// The bells hang from here, and this is where each of them ends.
pub const BELL_TOP: f32 = 42.0;
pub const BELL_END: [f32; BELLS] = [278.0, 268.0, 257.0, 244.0, 233.0, 222.0];
/// Furthest a bell swings, in radians, and how many pixels that is at most.
pub const BELL_SWING: f32 = 0.16;
pub const BELL_REACH: usize = 38;

pub const NOTES: usize = 6;
pub const NOTE_PITCH: f32 = LONG as f32 / NOTES as f32;
/// The trumpet is above this line, its coloured buttons are below.
pub const BUTTONS_TOP: usize = 250;
pub const VALVES: [f32; 3] = [188.0, 228.0, 268.0];
/// Valves above this line move when pressed.
pub const VALVE_TOP: usize = 72;
/// Which valves a trumpeter presses for C D E G A C. (A trumpet's C sounds like a B flat.)
pub const FINGERING: [[bool; 3]; NOTES] = [
    [true, false, true],
    [true, true, false],
    [false, true, false],
    [true, true, false],
    [false, true, false],
    [true, false, false],
];

pub const HARP_STRINGS: usize = 12;
/// Column of each harp string, the lowest note first.
pub const fn harp_string(i: usize) -> f32 {
    66.0 + 31.5 * i as f32
}
/// Where the harp string at column `x` starts at the neck and ends on the soundboard.
pub fn harp_ends(x: f32) -> (f32, f32) {
    let t = (x - 40.0) / 380.0;
    // Dips towards the middle like a real harp's neck.
    (44.0 + 150.0 * t * t * (1.15 - t), 336.0 - 118.0 * t)
}

/// Columns of one of several equally wide things next to each other.
pub fn slot(i: usize, pitch: f32) -> Range<usize> {
    (pitch * i as f32 + 0.5) as usize..(pitch * (i + 1) as f32 + 0.5) as usize
}

pub fn valve_columns(valve: usize) -> Range<usize> {
    VALVES[valve] as usize - 19..VALVES[valve] as usize + 19
}
