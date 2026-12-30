use core::fmt::Write;

use embedded_graphics::{pixelcolor::Rgb565, prelude::*, text::Alignment};
use heapless::String;
use profont::{PROFONT_14_POINT, PROFONT_24_POINT};

use super::{App, AppAction};
use crate::{WIDTH, input::Gesture, shell::Env, theme, widgets};

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const DIGIT_W: u32 = 64;
const DIGIT_H: u32 = 110;
const THICK: u32 = 12;
const GAP: i32 = 10;
const COLON_W: i32 = 20;

#[derive(Default)]
pub struct ClockApp {
    last_second: u8,
}

impl App for ClockApp {
    fn on_gesture(&mut self, _g: Gesture, _env: &Env) -> AppAction {
        AppAction::Ignored
    }

    fn on_env(&mut self, env: &Env) -> bool {
        let s = env.wall_clock().second;
        let changed = s != self.last_second;
        self.last_second = s;
        changed
    }

    fn draw<D: DrawTarget<Color = Rgb565>>(&self, d: &mut D, env: &Env) -> Result<(), D::Error> {
        let c = env.wall_clock();
        let total = 4 * DIGIT_W as i32 + 3 * GAP + COLON_W + GAP;
        let mut x = (WIDTH as i32 - total) / 2;
        let y = 120;

        for (i, digit) in [c.hour / 10, c.hour % 10, c.minute / 10, c.minute % 10]
            .into_iter()
            .enumerate()
        {
            widgets::seven_seg_digit(
                d,
                Point::new(x, y),
                Size::new(DIGIT_W, DIGIT_H),
                THICK,
                digit,
                theme::ACCENT,
                theme::DIM,
            )?;
            x += DIGIT_W as i32 + GAP;
            if i == 1 {
                let blink = c.second.is_multiple_of(2);
                widgets::colon(
                    d,
                    Point::new(x + 4, y),
                    DIGIT_H,
                    THICK,
                    if blink { theme::ACCENT } else { theme::DIM },
                )?;
                x += COLON_W + GAP;
            }
        }

        let mut sec: String<4> = String::new();
        let _ = write!(sec, "{:02}", c.second);
        widgets::text(
            d,
            &sec,
            Point::new(WIDTH as i32 / 2, 270),
            &PROFONT_24_POINT,
            theme::TEXT,
            Alignment::Center,
        )?;

        let mut line: String<32> = String::new();
        if env.clock.is_some() && c.year >= 2020 {
            let _ = write!(
                line,
                "{} {} {} {}",
                DAYS[(c.weekday % 7) as usize],
                c.day,
                MONTHS[(c.month.clamp(1, 12) - 1) as usize],
                c.year
            );
            widgets::text(
                d,
                &line,
                Point::new(WIDTH as i32 / 2, 330),
                &PROFONT_14_POINT,
                theme::MUTED,
                Alignment::Center,
            )?;
        } else {
            widgets::text(
                d,
                "RTC not set",
                Point::new(WIDTH as i32 / 2, 330),
                &PROFONT_14_POINT,
                theme::RED,
                Alignment::Center,
            )?;
            widgets::text(
                d,
                "showing time since boot",
                Point::new(WIDTH as i32 / 2, 352),
                &PROFONT_14_POINT,
                theme::MUTED,
                Alignment::Center,
            )?;
        }
        Ok(())
    }
}
