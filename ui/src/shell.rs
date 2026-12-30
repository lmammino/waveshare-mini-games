use core::fmt::Write;

use embedded_graphics::{
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{PrimitiveStyle, Rectangle},
    text::Alignment,
};
use heapless::String;
use profont::PROFONT_14_POINT;

use crate::{
    STATUS_BAR_H, WIDTH,
    apps::{
        App, AppAction, clock::ClockApp, launcher::Launcher, settings::SettingsApp, tilt::TiltApp,
    },
    input::{Gesture, GestureDetector, TouchEvent},
    theme, widgets,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub day: u8,
    pub month: u8,
    pub year: u16,
    /// 0 = Sunday, as reported by the PCF85063.
    pub weekday: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

/// Acceleration in g.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Accel {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Everything the platform knows that the UI might want to show.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Env {
    pub uptime_ms: u64,
    /// `None` when the RTC is not set (or absent).
    pub clock: Option<Clock>,
    pub battery: Option<Battery>,
    /// Only needs to be filled in while [`Shell::wants_accel`] is true.
    pub accel: Option<Accel>,
}

impl Env {
    /// The RTC time if set, otherwise a clock that counts up from boot.
    pub fn wall_clock(&self) -> Clock {
        self.clock.unwrap_or_else(|| {
            let s = self.uptime_ms / 1000;
            Clock {
                hour: ((s / 3600) % 24) as u8,
                minute: ((s / 60) % 60) as u8,
                second: (s % 60) as u8,
                ..Clock::default()
            }
        })
    }
}

/// Something the platform must do on the UI's behalf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    SetBrightness(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Launcher,
    Clock,
    Tilt,
    Settings,
}

impl Screen {
    pub fn title(self) -> &'static str {
        match self {
            Screen::Launcher => "Apps",
            Screen::Clock => "Clock",
            Screen::Tilt => "Tilt",
            Screen::Settings => "Settings",
        }
    }
}

/// Owns the launcher and every app, routes input, and draws the status bar.
pub struct Shell {
    screen: Screen,
    launcher: Launcher,
    clock: ClockApp,
    tilt: TiltApp,
    settings: SettingsApp,
    gestures: GestureDetector,
    captured: bool,
    last_point: Point,
    env: Env,
    status_key: (u8, u8, Option<Battery>),
    dirty: bool,
}

impl Shell {
    pub fn new(brightness: u8) -> Self {
        Self {
            screen: Screen::Launcher,
            launcher: Launcher::new(),
            clock: ClockApp::default(),
            tilt: TiltApp::default(),
            settings: SettingsApp::new(brightness),
            gestures: GestureDetector::new(),
            captured: false,
            last_point: Point::zero(),
            env: Env::default(),
            status_key: (0xFF, 0xFF, None),
            dirty: true,
        }
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// True while the current app displays accelerometer data, so the platform
    /// can skip polling the IMU the rest of the time.
    pub fn wants_accel(&self) -> bool {
        self.screen == Screen::Tilt
    }

    pub fn needs_redraw(&self) -> bool {
        self.dirty
    }

    pub fn touch(&mut self, ev: TouchEvent) -> Action {
        match self.gestures.feed(ev) {
            Some(g) => self.gesture(g),
            None => Action::None,
        }
    }

    pub fn gesture(&mut self, g: Gesture) -> Action {
        if let Some(p) = g.point() {
            self.last_point = p;
        }
        // An app that handled `Press` owns the touch until the finger lifts;
        // it sees the lift as `Release` instead of a tap or swipe.
        let g = if self.captured {
            match g {
                Gesture::Press(_) | Gesture::Drag { .. } => g,
                _ => {
                    self.captured = false;
                    Gesture::Release(self.last_point)
                }
            }
        } else {
            g
        };

        if self.screen != Screen::Launcher
            && let Gesture::Tap(p) = g
            && p.y < STATUS_BAR_H as i32
            && p.x < 64
        {
            self.go(Screen::Launcher);
            return Action::None;
        }

        let env = self.env;
        let action = match self.screen {
            Screen::Launcher => self.launcher.on_gesture(g, &env),
            Screen::Clock => self.clock.on_gesture(g, &env),
            Screen::Tilt => self.tilt.on_gesture(g, &env),
            Screen::Settings => self.settings.on_gesture(g, &env),
        };
        if matches!(g, Gesture::Press(_)) && action == AppAction::Handled {
            self.captured = true;
        }

        match action {
            AppAction::Open(s) => {
                self.go(s);
                Action::None
            }
            AppAction::Exit => {
                self.go(Screen::Launcher);
                Action::None
            }
            AppAction::SetBrightness(b) => {
                self.dirty = true;
                Action::SetBrightness(b)
            }
            AppAction::Handled => {
                self.dirty = true;
                Action::None
            }
            AppAction::Ignored => {
                if g == Gesture::SwipeRight && self.screen != Screen::Launcher {
                    self.go(Screen::Launcher);
                }
                Action::None
            }
        }
    }

    fn go(&mut self, s: Screen) {
        self.screen = s;
        self.captured = false;
        self.dirty = true;
        let env = self.env;
        match s {
            Screen::Launcher => self.launcher.on_enter(&env),
            Screen::Clock => self.clock.on_enter(&env),
            Screen::Tilt => self.tilt.on_enter(&env),
            Screen::Settings => self.settings.on_enter(&env),
        }
    }

    /// Feed fresh sensor data. Call it regularly; apps decide whether it warrants a redraw.
    pub fn update(&mut self, env: Env) {
        self.env = env;
        let c = env.wall_clock();
        let key = (c.hour, c.minute, env.battery);
        if key != self.status_key {
            self.status_key = key;
            self.dirty = true;
        }
        let app_dirty = match self.screen {
            Screen::Launcher => self.launcher.on_env(&env),
            Screen::Clock => self.clock.on_env(&env),
            Screen::Tilt => self.tilt.on_env(&env),
            Screen::Settings => self.settings.on_env(&env),
        };
        self.dirty |= app_dirty;
    }

    /// Draw the whole screen. Clears the redraw flag.
    pub fn draw<D: DrawTarget<Color = Rgb565>>(&mut self, d: &mut D) -> Result<(), D::Error> {
        self.dirty = false;
        d.clear(theme::BG)?;
        self.draw_status_bar(d)?;
        let env = self.env;
        match self.screen {
            Screen::Launcher => self.launcher.draw(d, &env),
            Screen::Clock => self.clock.draw(d, &env),
            Screen::Tilt => self.tilt.draw(d, &env),
            Screen::Settings => self.settings.draw(d, &env),
        }
    }

    fn draw_status_bar<D: DrawTarget<Color = Rgb565>>(&self, d: &mut D) -> Result<(), D::Error> {
        Rectangle::new(Point::zero(), Size::new(WIDTH, STATUS_BAR_H))
            .into_styled(PrimitiveStyle::with_fill(theme::BAR))
            .draw(d)?;
        let mid = (STATUS_BAR_H / 2) as i32;

        let c = self.env.wall_clock();
        let mut time: String<8> = String::new();
        let _ = write!(time, "{:02}:{:02}", c.hour, c.minute);

        if self.screen == Screen::Launcher {
            widgets::text(
                d,
                &time,
                Point::new(12, mid),
                &PROFONT_14_POINT,
                theme::TEXT,
                Alignment::Left,
            )?;
        } else {
            widgets::text(
                d,
                "<",
                Point::new(12, mid),
                &PROFONT_14_POINT,
                theme::ACCENT,
                Alignment::Left,
            )?;
            widgets::text(
                d,
                self.screen.title(),
                Point::new(34, mid),
                &PROFONT_14_POINT,
                theme::TEXT,
                Alignment::Left,
            )?;
            widgets::text(
                d,
                &time,
                Point::new(WIDTH as i32 / 2 + 40, mid),
                &PROFONT_14_POINT,
                theme::MUTED,
                Alignment::Center,
            )?;
        }

        if let Some(b) = self.env.battery {
            let mut pct: String<8> = String::new();
            let _ = write!(pct, "{}%", b.percent);
            widgets::battery_icon(
                d,
                Point::new(WIDTH as i32 - 40, mid - 7),
                30,
                14,
                b.percent,
                b.charging,
            )?;
            widgets::text(
                d,
                &pct,
                Point::new(WIDTH as i32 - 48, mid),
                &PROFONT_14_POINT,
                theme::TEXT,
                Alignment::Right,
            )?;
        }
        Ok(())
    }
}
