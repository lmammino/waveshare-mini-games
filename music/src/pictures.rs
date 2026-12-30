//! Pictures and drawing. Everything works on one column of the sideways
//! screen at a time, because that is one row for the display.

use crate::layout::{
    LONG, MARACA_AT, MARACA_GRIP, MARACA_HEIGHT, MARACA_TILT, MARACA_WIDTH, SHORT,
};

/// A pixel as the display expects it: big-endian RGB565.
pub type Pixel = [u8; 2];

/// The full-screen pictures, in the order in which `build.rs` stores them.
#[derive(Clone, Copy)]
pub enum Screen {
    PianoUp,
    PianoDown,
    XylophoneFrame,
    Xylophone,
    Guitar,
    Bass,
    Maracas,
    DrumsFrame,
    Drums,
    BellsFrame,
    Bells,
    TrumpetUp,
    TrumpetDown,
    Harp,
    BongosFrame,
    Bongos,
    HandpanFrame,
    Handpan,
}

const SCREENS: usize = 18;
const SCREEN_BYTES: usize = LONG * SHORT * 2;
const MARACA_PIXELS: usize = MARACA_WIDTH * MARACA_HEIGHT;
const BYTES: usize = SCREENS * SCREEN_BYTES + 2 * MARACA_PIXELS * 4;

static PICTURES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/pictures.packed"));

/// All pictures: screens of RGB565 pixels stored column by column, then the
/// maracas as premultiplied RGBA, also column by column.
#[derive(Clone, Copy)]
pub struct Art(&'static [u32]);

impl Art {
    /// Bytes of memory that the pictures need, wherever it starts.
    pub const MEMORY: usize = BYTES + 3;

    /// Unpack the pictures. Returns `None` if the memory is smaller than [`Art::MEMORY`].
    pub fn unpacked(memory: &'static mut [u8]) -> Option<Self> {
        // SAFETY: any bit pattern is a valid u32.
        let (_, words, _) = unsafe { memory.align_to_mut::<u32>() };
        let words = words.get_mut(..BYTES / 4)?;
        // SAFETY: these are the same bytes, and any bit pattern is a valid u8.
        let bytes = unsafe { core::slice::from_raw_parts_mut(words.as_mut_ptr().cast(), BYTES) };
        pack::unpack(PICTURES, bytes).then_some(Self(words))
    }

    fn bytes(&self) -> &'static [u8] {
        // SAFETY: as above.
        unsafe { core::slice::from_raw_parts(self.0.as_ptr().cast(), BYTES) }
    }

    #[inline]
    pub fn column(&self, screen: Screen, x: usize) -> &'static [Pixel] {
        let at = screen as usize * SCREEN_BYTES + x * SHORT * 2;
        self.bytes()[at..at + SHORT * 2].as_chunks::<2>().0
    }

    fn maraca(&self, which: usize) -> &'static [u32] {
        &self.0[SCREENS * SCREEN_BYTES / 4 + which * MARACA_PIXELS..][..MARACA_PIXELS]
    }
}

/// Spread RGB565 out so that all three channels can be multiplied at once.
#[inline(always)]
fn spread(p: Pixel) -> u32 {
    let c = u32::from(u16::from_be_bytes(p));
    (c | c << 16) & 0x07E0_F81F
}

/// Undo [`spread`] after multiplying by weights that add up to 32.
#[inline(always)]
fn unspread(c: u32) -> Pixel {
    let c = c >> 5 & 0x07E0_F81F;
    ((c | c >> 16) as u16).to_be_bytes()
}

/// Mix `over` onto `under`; `alpha` is 0..=32.
#[inline(always)]
pub fn blend(under: Pixel, over: Pixel, alpha: u32) -> Pixel {
    unspread(spread(under) * (32 - alpha) + spread(over) * alpha)
}

pub const WHITE: Pixel = [0xFF, 0xFF];

/// How a string looks.
pub struct StringLook {
    radius: f32,
    /// Colours from the top edge to the bottom edge. The second set is for the
    /// grooves of a string wrapped in wire, like all but the thinnest ones.
    shades: [[Pixel; SHADES]; 2],
}

const SHADES: usize = 17;

pub const fn look(radius: f32, color: [f32; 3], wound: bool) -> StringLook {
    let mut shades = [[[0; 2]; SHADES]; 2];
    let mut i = 0;
    while i < 2 * SHADES {
        // Round, and lit from above.
        let n = (i % SHADES) as f32 / (SHADES / 2) as f32 - 1.0;
        let light = 1.12 - 0.75 * (n + 0.4) * (n + 0.4);
        let light = if light < 0.18 { 0.18 } else { light };
        let light = if wound && i >= SHADES {
            0.72 * light
        } else {
            light
        };
        // Numbers above 255 become 255 in the conversion.
        let r = (color[0] * light) as u8 as u16;
        let g = (color[1] * light) as u8 as u16;
        let b = (color[2] * light) as u8 as u16;
        shades[i / SHADES][i % SHADES] = (r >> 3 << 11 | g >> 2 << 5 | b >> 3).to_be_bytes();
        i += 1;
    }
    StringLook { radius, shades }
}

/// The pixels within `reach` of row `c`, each with its distance from there. In 1/256 pixels.
#[inline(always)]
fn near(out: &mut [Pixel], c: i32, reach: i32) -> impl Iterator<Item = (&mut Pixel, i32)> {
    let to = (((c + reach) >> 8) + 1).clamp(0, out.len() as i32);
    let from = ((c - reach) >> 8).clamp(0, to);
    let mut d = (from << 8) - c - 256;
    out[from as usize..to as usize].iter_mut().map(move |px| {
        d += 256;
        (px, d)
    })
}

/// Draw where a string crosses column `x`: resting at `y`, `off` pixels away
/// from there right now, and swinging `reach` pixels to both sides.
///
/// While strings ring, this makes up most of the work, hence the integers.
pub fn draw_string(out: &mut [Pixel], x: usize, y: f32, off: f32, reach: f32, look: &StringLook) {
    let fixed = |v: f32| (v * 256.0) as i32;
    let r = fixed(look.radius);
    let c = fixed(y + off);
    let shades = &look.shades[usize::from(x % 4 < 2)];

    // Shadow on the wood.
    for (px, d) in near(out, c + fixed(9.0), r + 512) {
        let dark = ((r + 640 - d.abs()) * 11 / 768).clamp(0, 11) as u32;
        *px = unspread(spread(*px) * (32 - dark));
    }
    // The eye sees a fast string as a blur between its turning points.
    if reach > 0.7 {
        let reach = fixed(reach) + r;
        let ghost = spread(shades[SHADES / 2 - 2]);
        // It is slowest, and so looks densest, where it turns around.
        let denser = (5 << 16) / ((reach >> 4).pow(2) >> 4);
        for (px, d) in near(out, fixed(y), reach) {
            let alpha = 8 + (((((d >> 4) * (d >> 4)) >> 4) * denser) >> 16).min(6) as u32;
            *px = unspread(spread(*px) * (32 - alpha) + ghost * alpha);
        }
    }
    let per_shade = ((SHADES as i32 / 2) << 16) / r;
    for (px, d) in near(out, c, r + 256) {
        let shade = shades
            [(((d * per_shade) >> 16) + SHADES as i32 / 2).clamp(0, SHADES as i32 - 1) as usize];
        let cover = r + 128 - d.abs();
        if cover >= 256 {
            *px = shade;
        } else if cover > 0 {
            *px = blend(*px, shade, cover as u32 >> 3);
        }
    }
}

/// Something in a picture that can move: a round or a rectangular part of it.
pub enum Shape {
    Round {
        x: f32,
        y: f32,
        r: f32,
    },
    /// Everything between these columns and rows.
    Box {
        columns: (usize, usize),
        rows: (f32, f32),
    },
}

impl Shape {
    /// The rows in column `x` that surely belong to it, without any background.
    fn solid(&self, x: i32) -> (i32, i32) {
        match *self {
            Self::Round { x: middle, y, r } => Self::Round {
                x: middle,
                y,
                r: r - 3.0,
            }
            .rows(x),
            Self::Box { .. } => (0, 0),
        }
    }

    /// Its rows in column `x`; empty where it is not.
    fn rows(&self, x: i32) -> (i32, i32) {
        match *self {
            Self::Round { x: middle, y, r } => {
                let dx = x as f32 + 0.5 - middle;
                let half = libm::sqrtf((r * r - dx * dx).max(0.0));
                if half == 0.0 {
                    (0, 0)
                } else {
                    clip(y - half, y + half)
                }
            }
            Self::Box {
                columns: (from, to),
                rows,
            } if (from as i32..to as i32).contains(&x) => clip(rows.0, rows.1),
            Self::Box { .. } => (0, 0),
        }
    }
}

fn clip(from: f32, to: f32) -> (i32, i32) {
    (
        (from as i32).clamp(0, SHORT as i32),
        (to as i32 + 1).clamp(0, SHORT as i32),
    )
}

/// How a [`Shape`] has moved.
pub struct Move {
    /// This point stays where it is.
    pub around: (f32, f32),
    /// Where in the picture to look, seen from there, for a step to the right
    /// and for a step down.
    pub right: (f32, f32),
    pub down: (f32, f32),
    /// White mixed in, 0..=32.
    pub shine: u32,
}

/// Take away what is at rest in column `x`, before drawing it with [`draw_moved`].
pub fn clear(art: &Art, out: &mut [Pixel], x: usize, without: Screen, shape: &Shape) {
    let (from, to) = shape.rows(x as i32);
    let (from, to) = (from as usize, to as usize);
    out[from..to].copy_from_slice(&art.column(without, x)[from..to]);
}

/// Draw where the moved `shape` crosses column `x`. It consists of the pixels
/// that are different in the pictures `with` and `without` it.
pub fn draw_moved(
    art: &Art,
    out: &mut [Pixel],
    x: usize,
    (with, without): (Screen, Screen),
    shape: &Shape,
    how: &Move,
) {
    const ONE: f32 = 65_536.0;
    let (px, py) = how.around;
    let dx = x as f32 + 0.5 - px;
    let (from, to) = match *shape {
        // Up to a tenth larger than at rest.
        Shape::Round { y, r, .. } => clip(y - 1.1 * r, y + 1.1 * r),
        // It swings a little lower and higher.
        Shape::Box { rows, .. } => clip(rows.0 - 6.0, rows.1 + 6.0),
    };
    let dy = from as f32 + 0.5 - py;
    let mut u = ((px + dx * how.right.0 + dy * how.down.0) * ONE) as i32;
    let mut v = ((py + dx * how.right.1 + dy * how.down.1) * ONE) as i32;
    let (du, dv) = ((how.down.0 * ONE) as i32, (how.down.1 * ONE) as i32);
    let mut now = i32::MIN;
    let (mut rows, mut solid, mut there, mut away) = ((0, 0), (0, 0), &[][..], &[][..]);
    for px in &mut out[from as usize..to as usize] {
        let (i, j) = (u >> 16, v >> 16);
        if i != now {
            now = i;
            rows = if (0..LONG as i32).contains(&i) {
                shape.rows(i)
            } else {
                (0, 0)
            };
            if rows.1 > rows.0 {
                solid = shape.solid(i);
                (there, away) = (
                    art.column(with, i as usize),
                    art.column(without, i as usize),
                );
            }
        }
        if j >= rows.0 && j < rows.1 {
            let color = there[j as usize];
            if (j > solid.0 && j < solid.1) || color != away[j as usize] {
                *px = if how.shine > 0 {
                    blend(color, WHITE, how.shine)
                } else {
                    color
                };
            }
        }
        u += du;
        v += dv;
    }
}

/// Draw the upright string at `middle` where it crosses column `x`; like [`draw_string`].
pub fn draw_upright_string(
    out: &mut [Pixel],
    x: usize,
    middle: f32,
    (top, bottom): (f32, f32),
    (off, reach): (f32, f32),
    radius: f32,
    color: Pixel,
) {
    let d = x as f32 + 0.5 - middle;
    if d.abs() > radius + reach + 5.0 {
        return;
    }
    let (from, to) = clip(top, bottom);
    let step = 1.0 / (bottom - top);
    let mut t = (from as f32 - top) * step;
    for px in &mut out[from as usize..to as usize] {
        // How far from its ends: no swing there, all of it in the middle.
        let bow = 4.0 * t * (1.0 - t);
        t += step;
        let d = d - off * bow;
        // Shadow, then blur, then the string itself, lit from the left.
        let shadow = radius + 1.0 - (d - 3.0).abs();
        if shadow > 0.0 {
            *px = unspread(spread(*px) * (32 - (shadow * 5.0).min(9.0) as u32));
        }
        if reach > 0.7 && (d + off * bow).abs() < reach * bow {
            *px = blend(*px, color, 8);
        }
        let cover = radius + 0.5 - d.abs();
        if cover > 0.0 {
            let lit = if d < -0.3 * radius {
                blend(color, WHITE, 13)
            } else {
                color
            };
            let dark = if d > 0.4 * radius { 9 } else { 0 };
            let lit = unspread(spread(lit) * (32 - dark));
            *px = blend(*px, lit, (cover.min(1.0) * 32.0) as u32);
        }
    }
}

/// Draw where one of the maracas, turned by `angle` more than usual, crosses column `x`.
pub fn draw_maraca(art: &Art, out: &mut [Pixel], x: usize, which: usize, angle: f32) {
    const ONE: f32 = 65_536.0;
    let pixels = art.maraca(which);
    let turn = MARACA_TILT[which] + angle;
    // Good to five digits for such small angles, and far cheaper than the real thing.
    let t2 = turn * turn;
    let (sin, cos) = (
        turn * (1.0 - t2 / 6.0 * (1.0 - t2 / 20.0)),
        1.0 - t2 / 2.0 * (1.0 - t2 / 12.0),
    );
    let dx = x as f32 - MARACA_AT[which].0;
    let dy = -MARACA_AT[which].1;
    // Walk through the picture along the turned column.
    let mut u = ((MARACA_GRIP.0 + dx * cos + dy * sin) * ONE) as i32;
    let mut v = ((MARACA_GRIP.1 - dx * sin + dy * cos) * ONE) as i32;
    let (du, dv) = ((sin * ONE) as i32, (cos * ONE) as i32);
    for px in out.iter_mut() {
        let (i, j) = ((u >> 16) as usize, (v >> 16) as usize);
        if i < MARACA_WIDTH - 1 && j < MARACA_HEIGHT - 1 {
            let at = i * MARACA_HEIGHT + j;
            let (a, c) = (pixels[at], pixels[at + 1]);
            let (b, d) = (pixels[at + MARACA_HEIGHT], pixels[at + MARACA_HEIGHT + 1]);
            if a | b | c | d != 0 {
                let color = mix4(a, b, c, d, (u as u32 >> 8) & 0xFF, (v as u32 >> 8) & 0xFF);
                let keep = 255 - (color >> 24);
                if keep == 0 {
                    // Solid, like most of the maraca.
                    let solid =
                        ((color & 0xF8) << 8 | (color >> 5 & 0x07E0) | (color >> 19 & 0x1F)) as u16;
                    *px = solid.to_be_bytes();
                    u += du;
                    v += dv;
                    continue;
                }
                let under = u32::from(u16::from_be_bytes(*px));
                let r = (color & 0xFF) + (under >> 11 << 3) * keep / 255;
                let g = (color >> 8 & 0xFF) + ((under >> 5 & 0x3F) << 2) * keep / 255;
                let b = (color >> 16 & 0xFF) + ((under & 0x1F) << 3) * keep / 255;
                *px = ((r.min(255) >> 3 << 11 | g.min(255) >> 2 << 5 | b.min(255) >> 3) as u16)
                    .to_be_bytes();
            }
        }
        u += du;
        v += dv;
    }
}

/// Blend four neighbouring pixels, two colour channels at a time; `fx` and `fy` are 0..256.
#[inline(always)]
fn mix4(a: u32, b: u32, c: u32, d: u32, fx: u32, fy: u32) -> u32 {
    const M: u32 = 0x00FF_00FF;
    let wd = (fx * fy) >> 8;
    let (wb, wc) = (fx - wd, fy - wd);
    let wa = 256 - wb - wc - wd;
    let low = ((a & M) * wa + (b & M) * wb + (c & M) * wc + (d & M) * wd) >> 8;
    let high =
        ((a >> 8) & M) * wa + ((b >> 8) & M) * wb + ((c >> 8) & M) * wc + ((d >> 8) & M) * wd;
    (low & M) | (high & !M)
}
