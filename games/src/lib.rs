//! The menu of the kids' games: a card for each game, the battery, and the
//! settings for parents, which open when the gear is held for two seconds.
//!
//! No hardware code lives here. The platform passes on touches and the state of
//! the battery, sends the bands reported dirty to the display, applies and
//! stores the [`Settings`], and does what [`Menu::touch`] returns.

#![no_std]

mod settings;

pub use settings::{LEVELS, Language, Settings};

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

/// Icons of 40 x 40 pixels side by side, and below them labels of 200 x 32, as
/// opacity with 4 bits per pixel. See `tools/menu.html`.
static SHEET: &[u8; SHEET_WIDTH * 232 / 2] =
    include_bytes!(concat!(env!("OUT_DIR"), "/settings.alpha"));
const SHEET_WIDTH: usize = 280;
const ICON: i32 = 40;
const LABEL: (i32, i32) = (200, 32);

#[derive(Clone, Copy)]
enum Icon {
    Gear,
    Back,
    Speaker,
    Sun,
    Power,
    Minus,
    Plus,
}

#[derive(Clone, Copy)]
enum Label {
    Settings,
    Volume,
    Brightness,
    TurnOff,
    English,
    Italiano,
}

/// The gear in the menu, and how long to hold it.
const GEAR_AT: (i32, i32) = (166, 9);
const HOLD_MS: u32 = 2_000;
/// Touches above this row are for the status line.
const HEADER: i32 = CARD_AT.1 - 5;

/// Rows of the settings: left and right edge, tops and heights.
const ROW: (i32, i32) = (12, 356);
const VOLUME_TOP: i32 = 64;
const BRIGHTNESS_TOP: i32 = 176;
const LEVEL_HEIGHT: i32 = 102;
const LANGUAGE_TOP: i32 = 288;
const LANGUAGE_HEIGHT: i32 = 68;
/// Two buttons side by side: their left edges and width, and where the words start in them.
const LANGUAGE_LEFT: [i32; 2] = [12, 189];
const LANGUAGE_WIDTH: i32 = 167;
const LANGUAGE_WORD: [i32; 2] = [35, 36];
const OFF_TOP: i32 = 368;
const OFF_HEIGHT: i32 = 68;
/// The first bar of a level, their width, and the distance to the next.
const BAR_LEFT: i32 = 84;
const BAR_WIDTH: i32 = 34;
const BAR_STEP: i32 = 41;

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

/// What a touch asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Draw the menu one last time, which highlights the choice, and start this.
    Start(Game),
    /// Store the settings if [`Update::save`] says so, and switch the board off.
    TurnOff,
}

/// What the platform has to do after an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Update {
    /// Bit `n` is set when band `n` changed and must be redrawn.
    pub dirty_bands: u32,
    /// Nobody is choosing: dim the screen.
    pub dim: bool,
    /// The volume changed: play a sound to judge it by.
    pub chime: bool,
    /// The settings changed and are left: store them.
    pub save: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Cards,
    Settings,
}

pub struct Menu {
    /// Unknown at first.
    power: Option<Power>,
    chosen: Option<Game>,
    page: Page,
    /// How long the gear has been held.
    held_ms: Option<u32>,
    settings: Settings,
    stored: Settings,
    chime: bool,
    idle_ms: u32,
    dirty_bands: u32,
}

impl Menu {
    pub fn new(settings: Settings) -> Self {
        Self {
            power: None,
            chosen: None,
            page: Page::Cards,
            held_ms: None,
            settings,
            stored: settings,
            chime: false,
            idle_ms: 0,
            dirty_bands: ALL_BANDS,
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }

    /// A finger came down. Returns what to do, once.
    pub fn touch(&mut self, x: i32, y: i32) -> Option<Action> {
        self.idle_ms = 0;
        if self.chosen.is_some() {
            return None;
        }
        match self.page {
            Page::Cards => self.touch_cards(x, y),
            Page::Settings => self.touch_settings(x, y),
        }
    }

    fn touch_cards(&mut self, x: i32, y: i32) -> Option<Action> {
        if y < HEADER {
            if (GEAR_AT.0 - 12..GEAR_AT.0 + ICON + 12).contains(&x) {
                self.held_ms = Some(0);
            }
            return None;
        }
        // The gaps between the cards belong to the nearest one: small fingers are not precise.
        let after =
            |v: i32, at: i32, size: i32, step: i32| usize::from(v >= at + (size + step) / 2);
        let column = after(x, CARD_AT.0, CARD.0, CARD_STEP.0);
        let row = after(y, CARD_AT.1, CARD.1, CARD_STEP.1);
        let game = Game::ALL[row * 2 + column];
        self.chosen = Some(game);
        self.dirty_bands = ALL_BANDS;
        Some(Action::Start(game))
    }

    fn touch_settings(&mut self, x: i32, y: i32) -> Option<Action> {
        let in_row = |top: i32, height: i32| (top..top + height).contains(&y);
        if y < HEADER && x < WIDTH as i32 / 2 {
            self.show(Page::Cards);
        } else if in_row(VOLUME_TOP, LEVEL_HEIGHT) {
            self.settings.volume = new_level(self.settings.volume, x);
            self.chime = true;
            self.dirty_bands |= bands(VOLUME_TOP, LEVEL_HEIGHT);
        } else if in_row(BRIGHTNESS_TOP, LEVEL_HEIGHT) {
            // The screen never goes dark, or nobody would find the way back.
            self.settings.brightness = new_level(self.settings.brightness, x).max(1);
            self.dirty_bands |= bands(BRIGHTNESS_TOP, LEVEL_HEIGHT);
        } else if in_row(LANGUAGE_TOP, LANGUAGE_HEIGHT) {
            self.settings.language = Language::ALL[usize::from(x >= WIDTH as i32 / 2)];
            self.dirty_bands |= bands(LANGUAGE_TOP, LANGUAGE_HEIGHT);
        } else if in_row(OFF_TOP, OFF_HEIGHT) {
            self.show(Page::Cards);
            return Some(Action::TurnOff);
        }
        None
    }

    /// The finger went up.
    pub fn release(&mut self) {
        if self.held_ms.take().is_some() {
            self.dirty_bands |= 0b11;
        }
    }

    fn show(&mut self, page: Page) {
        self.page = page;
        self.held_ms = None;
        self.dirty_bands = ALL_BANDS;
    }

    pub fn set_power(&mut self, power: Power) {
        if self.power != Some(power) {
            self.power = Some(power);
            self.dirty_bands |= 0b11;
        }
    }

    pub fn update(&mut self, dt_ms: u32) -> Update {
        self.idle_ms = self.idle_ms.saturating_add(dt_ms);
        let dim = self.idle_ms >= DIM_AFTER_MS;
        if let Some(ms) = &mut self.held_ms {
            *ms += dt_ms;
            self.dirty_bands |= 0b11;
            if *ms >= HOLD_MS {
                self.show(Page::Settings);
            }
        }
        if dim && self.page == Page::Settings {
            self.show(Page::Cards);
        }
        let save = self.page == Page::Cards && self.settings != self.stored;
        if save {
            self.stored = self.settings;
        }
        Update {
            dirty_bands: core::mem::take(&mut self.dirty_bands),
            dim,
            chime: core::mem::take(&mut self.chime),
            save,
        }
    }

    /// Render one band as big-endian RGB565, the byte order the panel expects.
    pub fn render_band(&self, band: usize, out: &mut [u8; BAND_BYTES]) {
        let top = (band * BAND) as i32;
        match self.page {
            Page::Cards => {
                out.copy_from_slice(&MENU[band * BAND_BYTES..][..BAND_BYTES]);
                draw_icon(Icon::Gear, GEAR_AT, GRAY, top, out);
                let width = ICON * self.held_ms.unwrap_or(0).min(HOLD_MS) as i32 / HOLD_MS as i32;
                let (left, upper) = (GEAR_AT.0, GEAR_AT.1 + ICON);
                draw_box((left, upper, left + width, upper + 5), 2.0, WHITE, top, out);
            }
            Page::Settings => self.draw_settings(top, out),
        }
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

impl Menu {
    fn draw_settings(&self, top: i32, out: &mut [u8; BAND_BYTES]) {
        out.fill(0);
        draw_icon(Icon::Back, (16, 10), WHITE, top, out);
        draw_label(Label::Settings, (62, 14), top, out);
        let Settings {
            volume,
            brightness,
            language,
        } = self.settings;
        for (upper, icon, label, level, color) in [
            (VOLUME_TOP, Icon::Speaker, Label::Volume, volume, BLUE),
            (
                BRIGHTNESS_TOP,
                Icon::Sun,
                Label::Brightness,
                brightness,
                YELLOW,
            ),
        ] {
            draw_box(
                (ROW.0, upper, ROW.1, upper + LEVEL_HEIGHT),
                24.0,
                PANEL,
                top,
                out,
            );
            draw_icon(icon, (24, upper + 4), color, top, out);
            draw_label(label, (72, upper + 9), top, out);
            for (left, sign) in [(24, Icon::Minus), (296, Icon::Plus)] {
                draw_box(
                    (left, upper + 46, left + 48, upper + 92),
                    14.0,
                    BUTTON,
                    top,
                    out,
                );
                draw_icon(sign, (left + 4, upper + 49), WHITE, top, out);
            }
            for i in 0..LEVELS {
                let left = BAR_LEFT + BAR_STEP * i32::from(i);
                let color = if i < level { color } else { BUTTON };
                draw_box(
                    (left, upper + 52, left + BAR_WIDTH, upper + 86),
                    9.0,
                    color,
                    top,
                    out,
                );
            }
        }
        for (i, (spoken, label)) in [
            (Language::English, Label::English),
            (Language::Italian, Label::Italiano),
        ]
        .into_iter()
        .enumerate()
        {
            let left = LANGUAGE_LEFT[i];
            let color = if spoken == language { DARK_BLUE } else { PANEL };
            draw_box(
                (
                    left,
                    LANGUAGE_TOP,
                    left + LANGUAGE_WIDTH,
                    LANGUAGE_TOP + LANGUAGE_HEIGHT,
                ),
                24.0,
                color,
                top,
                out,
            );
            draw_label(
                label,
                (left + LANGUAGE_WORD[i], LANGUAGE_TOP + 18),
                top,
                out,
            );
        }
        draw_box(
            (ROW.0, OFF_TOP, ROW.1, OFF_TOP + OFF_HEIGHT),
            24.0,
            DARK_RED,
            top,
            out,
        );
        draw_icon(Icon::Power, (98, OFF_TOP + 14), WHITE, top, out);
        draw_label(Label::TurnOff, (150, OFF_TOP + 18), top, out);
    }
}

/// The level after a touch in its row: one less, one more, or the bar that was hit.
fn new_level(level: u8, x: i32) -> u8 {
    let bar = (x - (BAR_LEFT - (BAR_STEP - BAR_WIDTH) / 2)).div_euclid(BAR_STEP);
    match bar {
        ..0 => level.saturating_sub(1),
        bar if bar < i32::from(LEVELS) => bar as u8 + 1,
        _ => (level + 1).min(LEVELS),
    }
}

/// The bands that these rows of pixels are in.
fn bands(top: i32, height: i32) -> u32 {
    let (first, last) = (top as usize / BAND, (top + height - 1) as usize / BAND);
    (first..=last).fold(0, |bands, b| bands | 1 << b)
}

type Color = [u8; 3];
const GRAY: Color = [150, 150, 160];
const PANEL: Color = [30, 30, 38];
const BUTTON: Color = [68, 68, 80];
const BLUE: Color = [80, 175, 255];
const DARK_BLUE: Color = [30, 105, 190];
const YELLOW: Color = [255, 205, 70];
const DARK_RED: Color = [165, 40, 45];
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

fn draw_icon(icon: Icon, at: (i32, i32), color: Color, top: i32, out: &mut [u8; BAND_BYTES]) {
    draw_mask((icon as i32 * ICON, 0), (ICON, ICON), at, color, top, out);
}

fn draw_label(label: Label, at: (i32, i32), top: i32, out: &mut [u8; BAND_BYTES]) {
    let from = (0, ICON + label as i32 * LABEL.1);
    draw_mask(from, LABEL, at, WHITE, top, out);
}

/// Paint `size` pixels of the [`SHEET`] starting at `from`.
fn draw_mask(
    from: (i32, i32),
    size: (i32, i32),
    (left, upper): (i32, i32),
    color: Color,
    top: i32,
    out: &mut [u8; BAND_BYTES],
) {
    for y in upper.max(top)..(upper + size.1).min(top + BAND as i32) {
        for x in 0..size.0 {
            let at = (y - upper + from.1) as usize * SHEET_WIDTH + (from.0 + x) as usize;
            let alpha = SHEET[at / 2] >> (4 * (at % 2)) & 0xF;
            blend(out, left + x, y - top, color, alpha * 17);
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
            let mut menu = Menu::new(Settings::default());
            assert_eq!(menu.touch(180, 20), None, "the status is not a game");
            menu.update(20);
            assert_eq!(menu.touch(x, y), Some(Action::Start(game)));
            assert_eq!(menu.update(20).dirty_bands, ALL_BANDS);
            assert_eq!(menu.touch(x, y), None);
        }
    }

    #[test]
    fn only_changes_are_redrawn_and_they_stay_in_their_bands() {
        let mut menu = Menu::new(Settings::default());
        assert_eq!(menu.update(20).dirty_bands, ALL_BANDS);
        assert_eq!(menu.update(20).dirty_bands, 0);
        let empty = Menu::new(Settings::default());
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

    /// Hold the gear until the settings open.
    fn open_settings(menu: &mut Menu) {
        assert_eq!(menu.touch(GEAR_AT.0 + 20, 30), None);
        menu.update(HOLD_MS - 1);
        assert_eq!(menu.page, Page::Cards);
        menu.update(1);
        assert_eq!(menu.page, Page::Settings);
        menu.release();
    }

    #[test]
    fn the_gear_has_to_be_held() {
        let mut menu = Menu::new(Settings::default());
        menu.touch(GEAR_AT.0 + 20, 30);
        menu.update(HOLD_MS - 1);
        menu.release();
        menu.update(HOLD_MS);
        assert_eq!(menu.page, Page::Cards);
        open_settings(&mut menu);
    }

    #[test]
    fn levels_change_and_are_saved_once() {
        let mut menu = Menu::new(Settings::default());
        open_settings(&mut menu);
        for expected in [3, 2, 1, 0, 0] {
            assert_eq!(menu.touch(40, VOLUME_TOP + 70), None);
            assert_eq!(menu.settings().volume, expected);
            let update = menu.update(20);
            assert!(update.chime && !update.save);
            assert!(!menu.update(20).chime);
        }
        for _ in 0..7 {
            menu.touch(40, BRIGHTNESS_TOP + 70);
        }
        assert_eq!(menu.settings().brightness, 1, "never dark");
        for bar in 0..LEVELS {
            menu.touch(
                BAR_LEFT + 5 + BAR_STEP * i32::from(bar),
                BRIGHTNESS_TOP + 70,
            );
            assert_eq!(menu.settings().brightness, bar + 1);
        }
        menu.touch(320, BRIGHTNESS_TOP + 70);
        assert_eq!(menu.settings().brightness, LEVELS);
        menu.touch(30, 30);
        assert!(menu.update(20).save);
        assert!(!menu.update(20).save);
    }

    #[test]
    fn the_language_changes_and_is_saved() {
        let mut menu = Menu::new(Settings::default());
        open_settings(&mut menu);
        for (x, language) in [
            (300, Language::Italian),
            (60, Language::English),
            (190, Language::Italian),
        ] {
            assert_eq!(menu.touch(x, LANGUAGE_TOP + 5), None);
            assert_eq!(menu.settings().language(), language);
        }
        menu.touch(30, 30);
        assert!(menu.update(20).save);
    }

    #[test]
    fn turning_off_saves_first() {
        let mut menu = Menu::new(Settings::default());
        open_settings(&mut menu);
        menu.touch(320, VOLUME_TOP + 70);
        assert_eq!(menu.touch(180, OFF_TOP + 30), Some(Action::TurnOff));
        assert!(menu.update(20).save);
    }

    #[test]
    fn forgotten_settings_close_and_nothing_starts_there() {
        let mut menu = Menu::new(Settings::default());
        open_settings(&mut menu);
        for y in (0..HEIGHT as i32).filter(|y| !(OFF_TOP..OFF_TOP + OFF_HEIGHT).contains(y)) {
            assert_eq!(menu.touch(300, y), None);
        }
        assert_eq!(menu.page, Page::Settings);
        assert!(menu.update(DIM_AFTER_MS).dim);
        assert_eq!(menu.page, Page::Cards);
    }

    #[test]
    fn only_dirty_bands_of_the_settings_change() {
        let mut menu = Menu::new(Settings::default());
        open_settings(&mut menu);
        let mut shown = [[0; BAND_BYTES]; BANDS];
        let mut now = [0; BAND_BYTES];
        menu.dirty_bands = ALL_BANDS;
        for (x, y) in [
            (0, 0),
            (40, 130),
            (320, 130),
            (40, 240),
            (100, 240),
            (300, 320),
            (30, 30),
        ] {
            if (x, y) != (0, 0) {
                menu.touch(x, y);
            }
            let dirty = menu.update(20).dirty_bands;
            for (band, old) in shown.iter_mut().enumerate() {
                menu.render_band(band, &mut now);
                assert!(dirty & 1 << band != 0 || *old == now, "band {band}");
                *old = now;
            }
        }
    }

    #[test]
    fn dims_when_left_alone_and_wakes_on_touch() {
        let mut menu = Menu::new(Settings::default());
        assert!(!menu.update(DIM_AFTER_MS - 1).dim);
        assert!(menu.update(1).dim);
        menu.touch(100, 10);
        assert!(!menu.update(20).dim);
    }
}
