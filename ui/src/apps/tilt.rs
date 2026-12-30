use core::fmt::Write;

use embedded_graphics::{
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, Line, PrimitiveStyle},
    text::Alignment,
};
use heapless::String;
use profont::PROFONT_14_POINT;

use super::{App, AppAction};
use crate::{
    WIDTH,
    input::Gesture,
    shell::{Accel, Env},
    theme, widgets,
};

const CENTER: Point = Point::new(WIDTH as i32 / 2, 228);
const RING: i32 = 260;
const BALL: u32 = 36;
/// Pixels of ball travel per g.
const SCALE: f32 = 140.0;

#[derive(Default)]
pub struct TiltApp {
    accel: Option<Accel>,
}

impl App for TiltApp {
    fn on_gesture(&mut self, _g: Gesture, _env: &Env) -> AppAction {
        AppAction::Ignored
    }

    fn on_env(&mut self, env: &Env) -> bool {
        if env.accel.is_some() && env.accel != self.accel {
            self.accel = env.accel;
            return true;
        }
        false
    }

    fn draw<D: DrawTarget<Color = Rgb565>>(&self, d: &mut D, _env: &Env) -> Result<(), D::Error> {
        let ring = PrimitiveStyle::with_stroke(theme::MUTED, 2);
        Circle::with_center(CENTER, RING as u32)
            .into_styled(ring)
            .draw(d)?;
        Circle::with_center(CENTER, 40)
            .into_styled(PrimitiveStyle::with_stroke(theme::DIM, 2))
            .draw(d)?;
        Line::new(
            CENTER - Point::new(RING / 2, 0),
            CENTER + Point::new(RING / 2, 0),
        )
        .into_styled(PrimitiveStyle::with_stroke(theme::DIM, 1))
        .draw(d)?;
        Line::new(
            CENTER - Point::new(0, RING / 2),
            CENTER + Point::new(0, RING / 2),
        )
        .into_styled(PrimitiveStyle::with_stroke(theme::DIM, 1))
        .draw(d)?;

        let Some(a) = self.accel else {
            widgets::text(
                d,
                "no IMU data",
                Point::new(CENTER.x, CENTER.y),
                &PROFONT_14_POINT,
                theme::RED,
                Alignment::Center,
            )?;
            return Ok(());
        };

        let limit = (RING / 2 - BALL as i32 / 2 - 2) as f32;
        let (mut dx, mut dy) = (a.x * SCALE, a.y * SCALE);
        let dist = libm::sqrtf(dx * dx + dy * dy);
        if dist > limit {
            dx *= limit / dist;
            dy *= limit / dist;
        }
        let ball = CENTER + Point::new(dx as i32, dy as i32);
        let level = dist < 12.0;
        Circle::with_center(ball, BALL)
            .into_styled(PrimitiveStyle::with_fill(if level {
                theme::GREEN
            } else {
                theme::ACCENT
            }))
            .draw(d)?;

        let mut s: String<40> = String::new();
        let _ = write!(s, "X {:+.2}g  Y {:+.2}g  Z {:+.2}g", a.x, a.y, a.z);
        widgets::text(
            d,
            &s,
            Point::new(CENTER.x, 400),
            &PROFONT_14_POINT,
            theme::TEXT,
            Alignment::Center,
        )?;
        Ok(())
    }
}
