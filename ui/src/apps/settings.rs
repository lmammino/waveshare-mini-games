use core::fmt::Write;

use embedded_graphics::{
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::Alignment,
};
use heapless::String;
use profont::{PROFONT_14_POINT, PROFONT_24_POINT};

use super::{App, AppAction};
use crate::{WIDTH, input::Gesture, shell::Env, theme, widgets};

const SLIDER: Rectangle = Rectangle::new(Point::new(24, 110), Size::new(320, 36));
const SLIDER_TOUCH: Rectangle = Rectangle::new(Point::new(0, 86), Size::new(WIDTH, 84));
const MINUS: Rectangle = Rectangle::new(Point::new(24, 186), Size::new(150, 56));
const PLUS: Rectangle = Rectangle::new(Point::new(194, 186), Size::new(150, 56));
const STEP: u8 = 16;

pub struct SettingsApp {
    pub brightness: u8,
    last_second: u8,
}

impl SettingsApp {
    pub fn new(brightness: u8) -> Self {
        Self {
            brightness,
            last_second: 0,
        }
    }

    fn from_x(x: i32) -> u8 {
        let rel = (x - SLIDER.top_left.x).clamp(0, SLIDER.size.width as i32 - 1);
        (rel * 255 / (SLIDER.size.width as i32 - 1)) as u8
    }
}

impl App for SettingsApp {
    fn on_gesture(&mut self, g: Gesture, _env: &Env) -> AppAction {
        match g {
            Gesture::Press(p) if SLIDER_TOUCH.contains(p) => {
                self.brightness = Self::from_x(p.x);
                AppAction::SetBrightness(self.brightness)
            }
            Gesture::Drag { start, at } if SLIDER_TOUCH.contains(start) => {
                self.brightness = Self::from_x(at.x);
                AppAction::SetBrightness(self.brightness)
            }
            Gesture::Release(_) => AppAction::Handled,
            Gesture::Tap(p) if MINUS.contains(p) => {
                self.brightness = self.brightness.saturating_sub(STEP).max(8);
                AppAction::SetBrightness(self.brightness)
            }
            Gesture::Tap(p) if PLUS.contains(p) => {
                self.brightness = self.brightness.saturating_add(STEP);
                AppAction::SetBrightness(self.brightness)
            }
            _ => AppAction::Ignored,
        }
    }

    fn on_env(&mut self, env: &Env) -> bool {
        let s = (env.uptime_ms / 1000 % 60) as u8;
        let changed = s != self.last_second;
        self.last_second = s;
        changed
    }

    fn draw<D: DrawTarget<Color = Rgb565>>(&self, d: &mut D, env: &Env) -> Result<(), D::Error> {
        let mut s: String<40> = String::new();
        let _ = write!(s, "Brightness {}%", self.brightness as u32 * 100 / 255);
        widgets::text(
            d,
            &s,
            Point::new(24, 72),
            &PROFONT_14_POINT,
            theme::TEXT,
            Alignment::Left,
        )?;

        widgets::rounded(d, SLIDER, 8, Some(theme::DIM), None)?;
        let fill_w = (SLIDER.size.width * self.brightness as u32 / 255).max(12);
        widgets::rounded(
            d,
            Rectangle::new(SLIDER.top_left, Size::new(fill_w, SLIDER.size.height)),
            8,
            Some(theme::ACCENT),
            None,
        )?;

        widgets::rounded(d, MINUS, 12, Some(theme::GREY), None)?;
        widgets::rounded(d, PLUS, 12, Some(theme::GREY), None)?;
        widgets::text(
            d,
            "-",
            MINUS.center(),
            &PROFONT_24_POINT,
            theme::TEXT,
            Alignment::Center,
        )?;
        widgets::text(
            d,
            "+",
            PLUS.center(),
            &PROFONT_24_POINT,
            theme::TEXT,
            Alignment::Center,
        )?;

        Rectangle::new(Point::new(24, 270), Size::new(WIDTH - 48, 1))
            .into_styled(PrimitiveStyle::with_fill(theme::DIM))
            .draw(d)?;

        let up = env.uptime_ms / 1000;
        let mut info: String<40> = String::new();
        let _ = write!(
            info,
            "Uptime {:02}:{:02}:{:02}",
            up / 3600,
            up / 60 % 60,
            up % 60
        );
        let lines = [
            ("ESP32-S3-Touch-AMOLED-1.8 (V2)", theme::TEXT),
            ("CO5300 368x448 / CST820 touch", theme::MUTED),
            (info.as_str(), theme::MUTED),
        ];
        for (i, (line, color)) in lines.iter().enumerate() {
            widgets::text(
                d,
                line,
                Point::new(24, 300 + 26 * i as i32),
                &PROFONT_14_POINT,
                *color,
                Alignment::Left,
            )?;
        }
        let mut bat: String<40> = String::new();
        match env.battery {
            Some(b) => {
                let _ = write!(
                    bat,
                    "Battery {}%{}",
                    b.percent,
                    if b.charging { ", charging" } else { "" }
                );
            }
            None => {
                let _ = write!(bat, "Battery: no PMU data");
            }
        }
        widgets::text(
            d,
            &bat,
            Point::new(24, 378),
            &PROFONT_14_POINT,
            theme::MUTED,
            Alignment::Left,
        )?;
        widgets::text(
            d,
            "swipe right or tap < to go back",
            Point::new(WIDTH as i32 / 2, 425),
            &PROFONT_14_POINT,
            theme::DIM,
            Alignment::Center,
        )?;
        Ok(())
    }
}
