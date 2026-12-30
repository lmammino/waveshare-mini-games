use embedded_graphics::{
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, Line, PrimitiveStyle, Rectangle},
    text::Alignment,
};
use profont::PROFONT_14_POINT;

use super::{App, AppAction};
use crate::{
    input::Gesture,
    shell::{Env, Screen},
    theme, widgets,
};

const TILE: u32 = 150;
const COLS: [i32; 2] = [22, 196];
const ROWS: [i32; 2] = [60, 230];

pub struct Tile {
    pub screen: Screen,
    pub color: Rgb565,
    pub rect: Rectangle,
}

pub struct Launcher {
    tiles: [Tile; 3],
}

impl Launcher {
    pub fn new() -> Self {
        let tile = |i: usize, screen, color| Tile {
            screen,
            color,
            rect: Rectangle::new(Point::new(COLS[i % 2], ROWS[i / 2]), Size::new(TILE, TILE)),
        };
        Self {
            tiles: [
                tile(0, Screen::Clock, theme::BLUE),
                tile(1, Screen::Tilt, theme::GREEN),
                tile(2, Screen::Settings, theme::GREY),
            ],
        }
    }

    pub fn hit(&self, p: Point) -> Option<Screen> {
        self.tiles
            .iter()
            .find(|t| t.rect.contains(p))
            .map(|t| t.screen)
    }

    fn icon<D: DrawTarget<Color = Rgb565>>(
        d: &mut D,
        screen: Screen,
        c: Point,
    ) -> Result<(), D::Error> {
        let ring = |w| PrimitiveStyle::with_stroke(theme::TEXT, w);
        let fill = PrimitiveStyle::with_fill(theme::TEXT);
        match screen {
            Screen::Clock => {
                Circle::with_center(c, 56).into_styled(ring(4)).draw(d)?;
                Line::new(c, c + Point::new(0, -18))
                    .into_styled(ring(3))
                    .draw(d)?;
                Line::new(c, c + Point::new(13, 0))
                    .into_styled(ring(3))
                    .draw(d)?;
            }
            Screen::Tilt => {
                Circle::with_center(c, 56).into_styled(ring(3)).draw(d)?;
                Circle::with_center(c, 8).into_styled(ring(1)).draw(d)?;
                Circle::with_center(c + Point::new(9, -7), 18)
                    .into_styled(fill)
                    .draw(d)?;
            }
            Screen::Settings => {
                Circle::with_center(c, 44).into_styled(ring(8)).draw(d)?;
                for (dx, dy, w, h) in [
                    (-6, -34, 12, 12),
                    (-6, 22, 12, 12),
                    (-34, -6, 12, 12),
                    (22, -6, 12, 12),
                ] {
                    Rectangle::new(c + Point::new(dx, dy), Size::new(w, h))
                        .into_styled(fill)
                        .draw(d)?;
                }
            }
            Screen::Launcher => {}
        }
        Ok(())
    }
}

impl Default for Launcher {
    fn default() -> Self {
        Self::new()
    }
}

impl App for Launcher {
    fn on_gesture(&mut self, g: Gesture, _env: &Env) -> AppAction {
        match g {
            Gesture::Tap(p) => self.hit(p).map_or(AppAction::Ignored, AppAction::Open),
            _ => AppAction::Ignored,
        }
    }

    fn on_env(&mut self, _env: &Env) -> bool {
        false
    }

    fn draw<D: DrawTarget<Color = Rgb565>>(&self, d: &mut D, _env: &Env) -> Result<(), D::Error> {
        for t in &self.tiles {
            widgets::rounded(d, t.rect, 18, Some(t.color), None)?;
            let c = t.rect.center();
            Self::icon(d, t.screen, c + Point::new(0, -14))?;
            widgets::text(
                d,
                t.screen.title(),
                c + Point::new(0, 52),
                &PROFONT_14_POINT,
                theme::TEXT,
                Alignment::Center,
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_hit_test() {
        let l = Launcher::new();
        assert_eq!(l.hit(Point::new(30, 70)), Some(Screen::Clock));
        assert_eq!(l.hit(Point::new(300, 100)), Some(Screen::Tilt));
        assert_eq!(l.hit(Point::new(100, 300)), Some(Screen::Settings));
        assert_eq!(l.hit(Point::new(300, 300)), None);
    }
}
