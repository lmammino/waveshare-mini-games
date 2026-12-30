//! The menu of the kids' games: a card for each game, and the battery.
//!
//! No hardware code lives here. The platform passes on touches and the state of
//! the battery, sends the bands reported dirty to the display, and starts the
//! game that [`Menu::touch`] returns.

#![no_std]

/// Screen size in pixels.
pub const WIDTH: usize = 368;
pub const HEIGHT: usize = 448;
/// The screen is redrawn in horizontal bands of this many pixel rows.
pub const BAND: usize = 32;
pub const BANDS: usize = HEIGHT / BAND;
/// Bytes in one band of RGB565 pixels.
pub const BAND_BYTES: usize = WIDTH * BAND * 2;
const ALL_BANDS: u32 = (1 << BANDS) - 1;

static MENU: &[u8; WIDTH * HEIGHT * 2] = include_bytes!(concat!(env!("OUT_DIR"), "/menu.rgb565"));

/// Characters of the battery status: the digits, then these.
const PERCENT: usize = 10;
const BOLT: usize = 11;
const PLUG: usize = 12;
const GLYPHS: usize = 13;
const GLYPH: (usize, usize) = (24, 32);
/// Distance between characters.
const ADVANCE: i32 = 16;
static GLYPH_PIXELS: &[u8; GLYPHS * GLYPH.0 * GLYPH.1] =
    include_bytes!(concat!(env!("OUT_DIR"), "/glyphs.alpha"));

/// Two by two cards: the top left corner of the first one, their size, and the
/// distance to the next, as in `tools/menu.html`.
const CARD_AT: (i32, i32) = (12, 58);
const CARD: (i32, i32) = (167, 184);
const CARD_STEP: (i32, i32) = (177, 194);

/// The battery on the screen: left, top, right and bottom edge, and the row of the text.
const BATTERY: (i32, i32, i32, i32) = (294, 17, 340, 41);
const TEXT_TOP: i32 = 14;

/// Dim the screen after this long without a touch.
const DIM_AFTER_MS: u32 = 60_000;
/// Charge in percent from which the battery is orange, and red.
const LOW: u8 = 30;
const VERY_LOW: u8 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Game {
    Sand,
    Animals,
    Music,
    Feed,
}

impl Game {
    /// Row by row, which is also the order of their partitions in flash.
    pub const ALL: [Self; 4] = [Self::Sand, Self::Animals, Self::Music, Self::Feed];
}

/// Where the power comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Power {
    /// Charge of the battery in percent, if there is one.
    pub battery: Option<u8>,
    pub charging: bool,
}

/// What the platform has to do after an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Update {
    /// Bit `n` is set when band `n` changed and must be redrawn.
    pub dirty_bands: u32,
    /// Nobody is choosing: dim the screen.
    pub dim: bool,
}

pub struct Menu {
    /// Unknown at first.
    power: Option<Power>,
    chosen: Option<Game>,
    idle_ms: u32,
    dirty_bands: u32,
}

impl Default for Menu {
    fn default() -> Self {
        Self {
            power: None,
            chosen: None,
            idle_ms: 0,
            dirty_bands: ALL_BANDS,
        }
    }
}

impl Menu {
    /// A finger came down. Returns the game to start, once: draw the menu one
    /// last time, which highlights the choice, and then start it.
    pub fn touch(&mut self, x: i32, y: i32) -> Option<Game> {
        self.idle_ms = 0;
        if self.chosen.is_some() {
            return None;
        }
        // The gaps between the cards belong to the nearest one: small fingers are not precise.
        if y >= CARD_AT.1 - 5 {
            let after =
                |v: i32, at: i32, size: i32, step: i32| usize::from(v >= at + (size + step) / 2);
            let column = after(x, CARD_AT.0, CARD.0, CARD_STEP.0);
            let row = after(y, CARD_AT.1, CARD.1, CARD_STEP.1);
            self.chosen = Some(Game::ALL[row * 2 + column]);
        }
        if self.chosen.is_some() {
            self.dirty_bands = ALL_BANDS;
        }
        self.chosen
    }

    pub fn set_power(&mut self, power: Power) {
        if self.power != Some(power) {
            self.power = Some(power);
            self.dirty_bands |= 0b11;
        }
    }

    pub fn update(&mut self, dt_ms: u32) -> Update {
        self.idle_ms = self.idle_ms.saturating_add(dt_ms);
        Update {
            dirty_bands: core::mem::take(&mut self.dirty_bands),
            dim: self.idle_ms >= DIM_AFTER_MS,
        }
    }

    /// Render one band as big-endian RGB565, the byte order the panel expects.
    pub fn render_band(&self, band: usize, out: &mut [u8; BAND_BYTES]) {
        out.copy_from_slice(&MENU[band * BAND_BYTES..][..BAND_BYTES]);
        let top = (band * BAND) as i32;
        if let Some(power) = self.power {
            draw_power(power, top, out);
        }
        if let Some(game) = self.chosen {
            // Everything else goes dark.
            let (column, row) = (game as i32 % 2, game as i32 / 2);
            let (left, upper) = (
                CARD_AT.0 + CARD_STEP.0 * column,
                CARD_AT.1 + CARD_STEP.1 * row,
            );
            for (y, line) in (top..).zip(out.as_chunks_mut::<{ WIDTH * 2 }>().0) {
                let beside = !(upper..upper + CARD.1).contains(&y);
                for (x, px) in (0..).zip(line.as_chunks_mut::<2>().0) {
                    if beside || !(left..left + CARD.0).contains(&x) {
                        // A quarter of each channel.
                        *px = (u16::from_be_bytes(*px) >> 2 & 0x39E7).to_be_bytes();
                    }
                }
            }
        }
    }
}

type Color = [u8; 3];
const WHITE: Color = [255; 3];
const BLACK: Color = [0; 3];
const GREEN: Color = [70, 210, 90];
const ORANGE: Color = [255, 165, 30];
const RED: Color = [255, 60, 50];

fn draw_power(power: Power, top: i32, out: &mut [u8; BAND_BYTES]) {
    let (left, upper, right, lower) = BATTERY;
    let Some(percent) = power.battery else {
        return draw_glyph(PLUG, right - GLYPH.0 as i32, TEXT_TOP, WHITE, top, out);
    };
    let percent = percent.min(100);
    let color = match percent {
        _ if power.charging => GREEN,
        p if p <= VERY_LOW => RED,
        p if p <= LOW => ORANGE,
        _ => GREEN,
    };
    // The outline is a white shape with a smaller black one on top.
    draw_box(
        (right + 1, upper + 7, right + 5, lower - 7),
        2.0,
        WHITE,
        top,
        out,
    );
    draw_box((left, upper, right, lower), 7.0, WHITE, top, out);
    draw_box(
        (left + 2, upper + 2, right - 2, lower - 2),
        5.0,
        BLACK,
        top,
        out,
    );
    // Never quite empty, or there would be no colour to see.
    let full = right - left - 8;
    let width = (full * i32::from(percent) / 100).max(5);
    draw_box(
        (left + 4, upper + 4, left + 4 + width, lower - 4),
        3.0,
        color,
        top,
        out,
    );
    if power.charging {
        draw_glyph(
            BOLT,
            (left + right - GLYPH.0 as i32) / 2,
            (upper + lower - GLYPH.1 as i32) / 2,
            WHITE,
            top,
            out,
        );
    }

    let mut x = left - 8 - GLYPH.0 as i32;
    draw_glyph(PERCENT, x, TEXT_TOP, WHITE, top, out);
    x -= 4;
    let mut rest = percent as usize;
    loop {
        x -= ADVANCE;
        draw_glyph(rest % 10, x, TEXT_TOP, WHITE, top, out);
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
}

/// Fill the part of a rounded box (left, top, right, bottom) that is in the band starting at row `top`.
fn draw_box(
    (x0, y0, x1, y1): (i32, i32, i32, i32),
    radius: f32,
    color: Color,
    top: i32,
    out: &mut [u8; BAND_BYTES],
) {
    for y in y0.max(top)..y1.min(top + BAND as i32) {
        for x in x0..x1 {
            // Distance to the box that is `radius` smaller on every side.
            let outside = |v: i32, from: i32, to: i32| {
                let v = v as f32 + 0.5;
                (from as f32 + radius - v)
                    .max(v - (to as f32 - radius))
                    .max(0.0)
            };
            let (dx, dy) = (outside(x, x0, x1), outside(y, y0, y1));
            // Close enough to `radius - distance` near the edge, without a square root.
            let inside = (radius * radius - dx * dx - dy * dy) / (2.0 * radius) + 0.5;
            blend(
                out,
                x,
                y - top,
                color,
                (inside.clamp(0.0, 1.0) * 255.0) as u8,
            );
        }
    }
}

fn draw_glyph(
    glyph: usize,
    left: i32,
    upper: i32,
    color: Color,
    top: i32,
    out: &mut [u8; BAND_BYTES],
) {
    for y in upper.max(top)..(upper + GLYPH.1 as i32).min(top + BAND as i32) {
        let row = (y - upper) as usize * GLYPHS * GLYPH.0 + glyph * GLYPH.0;
        for (x, &alpha) in (left..).zip(&GLYPH_PIXELS[row..][..GLYPH.0]) {
            blend(out, x, y - top, color, alpha);
        }
    }
}

fn blend(out: &mut [u8; BAND_BYTES], x: i32, y: i32, color: Color, alpha: u8) {
    if alpha == 0 {
        return;
    }
    let at = (y as usize * WIDTH + x as usize) * 2;
    let under = u32::from(u16::from_be_bytes([out[at], out[at + 1]]));
    let under = [
        under >> 11 << 3,
        (under >> 5 & 0x3F) << 2,
        (under & 0x1F) << 3,
    ];
    let alpha = u32::from(alpha);
    let mix = |i: usize| (u32::from(color[i]) * alpha + under[i] * (255 - alpha)) / 255;
    let c = (mix(0) >> 3 << 11 | mix(1) >> 2 << 5 | mix(2) >> 3) as u16;
    out[at..at + 2].copy_from_slice(&c.to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_card_starts_its_game_once() {
        for (x, y, game) in [
            (0, 55, Game::Sand),
            (180, 246, Game::Sand),
            (367, 60, Game::Animals),
            (100, 260, Game::Music),
            (200, 447, Game::Feed),
        ] {
            let mut menu = Menu::default();
            assert_eq!(menu.touch(180, 20), None, "the status is not a game");
            menu.update(20);
            assert_eq!(menu.touch(x, y), Some(game));
            assert_eq!(menu.update(20).dirty_bands, ALL_BANDS);
            assert_eq!(menu.touch(x, y), None);
        }
    }

    #[test]
    fn only_changes_are_redrawn_and_they_stay_in_their_bands() {
        let mut menu = Menu::default();
        assert_eq!(menu.update(20).dirty_bands, ALL_BANDS);
        assert_eq!(menu.update(20).dirty_bands, 0);
        let empty = Menu::default();
        let (mut a, mut b) = ([0; BAND_BYTES], [0; BAND_BYTES]);
        for battery in (0..=100).chain([255]).map(Some).chain([None]) {
            for charging in [false, true] {
                menu.set_power(Power { battery, charging });
                assert_eq!(menu.update(20).dirty_bands, 0b11);
                menu.set_power(Power { battery, charging });
                assert_eq!(menu.update(20).dirty_bands, 0);
                for band in 0..BANDS {
                    menu.render_band(band, &mut a);
                    empty.render_band(band, &mut b);
                    assert!(band < 2 || a == b);
                }
            }
        }
    }

    #[test]
    fn dims_when_left_alone_and_wakes_on_touch() {
        let mut menu = Menu::default();
        assert!(!menu.update(DIM_AFTER_MS - 1).dim);
        assert!(menu.update(1).dim);
        menu.touch(100, 10);
        assert!(!menu.update(20).dim);
    }
}
