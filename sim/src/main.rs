//! Desktop simulator: runs the `ui` crate in an SDL2 window.
//!
//! Mouse = finger. Arrow keys tilt the virtual IMU, Space levels it,
//! C toggles charging, B cycles the battery level, Esc quits.
//! Set `SCALE=2` to double the window size.
//!
//! `cargo run -- screenshots <dir>` instead renders every screen to PNG files
//! without opening a window.

use std::time::{Duration, Instant};

use chrono::{Datelike, Local, Timelike};
use embedded_graphics::{pixelcolor::Rgb565, prelude::*};
use embedded_graphics_simulator::{
    OutputSettingsBuilder, SimulatorDisplay, SimulatorEvent, Window,
    sdl2::{Keycode, MouseButton},
};
use ui::{Accel, Action, Battery, Clock, Env, Gesture, HEIGHT, Screen, Shell, TouchEvent, WIDTH};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("screenshots") {
        return screenshots(args.get(2).map(String::as_str).unwrap_or("screenshots"));
    }
    let scale = std::env::var("SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    let mut display = SimulatorDisplay::<Rgb565>::new(Size::new(WIDTH, HEIGHT));
    let settings = OutputSettingsBuilder::new().scale(scale).build();
    let mut window = Window::new("ESP32-S3-Touch-AMOLED-1.8 simulator", &settings);

    let mut shell = Shell::new(200);
    let start = Instant::now();
    let mut tilt = (0.0f32, 0.0f32);
    let mut pressed = false;
    let mut battery = Battery {
        percent: 87,
        charging: false,
    };

    window.update(&display);
    'run: loop {
        for ev in window.events() {
            match ev {
                SimulatorEvent::Quit => break 'run,
                SimulatorEvent::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    point,
                } => {
                    pressed = true;
                    act(shell.touch(TouchEvent::Down(point)));
                }
                SimulatorEvent::MouseMove { point } if pressed => {
                    act(shell.touch(TouchEvent::Move(point)))
                }
                SimulatorEvent::MouseButtonUp {
                    mouse_btn: MouseButton::Left,
                    point,
                } => {
                    pressed = false;
                    act(shell.touch(TouchEvent::Up(point)));
                }
                SimulatorEvent::KeyDown { keycode, .. } => match keycode {
                    Keycode::Escape => break 'run,
                    Keycode::Left => tilt.0 -= 0.1,
                    Keycode::Right => tilt.0 += 0.1,
                    Keycode::Up => tilt.1 -= 0.1,
                    Keycode::Down => tilt.1 += 0.1,
                    Keycode::Space => tilt = (0.0, 0.0),
                    Keycode::C => battery.charging = !battery.charging,
                    Keycode::B => battery.percent = (battery.percent + 100 - 15) % 100,
                    _ => {}
                },
                _ => {}
            }
        }

        let now = Local::now();
        let clock = Clock {
            hour: now.hour() as u8,
            minute: now.minute() as u8,
            second: now.second() as u8,
            day: now.day() as u8,
            month: now.month() as u8,
            year: now.year() as u16,
            weekday: now.weekday().num_days_from_sunday() as u8,
        };
        let z = (1.0 - tilt.0 * tilt.0 - tilt.1 * tilt.1).max(0.0).sqrt();
        shell.update(Env {
            uptime_ms: start.elapsed().as_millis() as u64,
            clock: Some(clock),
            battery: Some(battery),
            accel: shell.wants_accel().then_some(Accel {
                x: tilt.0,
                y: tilt.1,
                z,
            }),
        });

        if shell.needs_redraw() {
            shell.draw(&mut display).unwrap();
        }
        window.update(&display);
        std::thread::sleep(Duration::from_millis(16));
    }
}

fn act(a: Action) {
    if let Action::SetBrightness(b) = a {
        println!("brightness -> {b}");
    }
}

/// Render each screen once with representative data and save it as PNG.
fn screenshots(dir: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let settings = OutputSettingsBuilder::new().scale(1).build();
    let mut display = SimulatorDisplay::<Rgb565>::new(Size::new(WIDTH, HEIGHT));
    let mut shell = Shell::new(200);
    let env = Env {
        uptime_ms: 754_000,
        clock: Some(Clock {
            hour: 14,
            minute: 7,
            second: 42,
            day: 22,
            month: 8,
            year: 2026,
            weekday: 6,
        }),
        battery: Some(Battery {
            percent: 87,
            charging: true,
        }),
        accel: Some(Accel {
            x: 0.31,
            y: -0.18,
            z: 0.93,
        }),
    };
    // Launcher tile centres, from ui::apps::launcher's grid.
    let open = [
        (Screen::Launcher, None),
        (Screen::Clock, Some(Point::new(97, 135))),
        (Screen::Tilt, Some(Point::new(271, 135))),
        (Screen::Settings, Some(Point::new(97, 305))),
    ];
    for (screen, tap) in open {
        if let Some(p) = tap {
            shell.gesture(Gesture::Tap(p));
            assert_eq!(shell.screen(), screen);
        }
        shell.update(env);
        shell.draw(&mut display).unwrap();
        let path = format!("{dir}/{}.png", screen.title().to_lowercase());
        display
            .to_rgb_output_image(&settings)
            .save_png(&path)
            .unwrap();
        println!("wrote {path}");
        if tap.is_some() {
            shell.gesture(Gesture::Tap(Point::new(10, 10)));
            assert_eq!(shell.screen(), Screen::Launcher);
        }
    }
}
