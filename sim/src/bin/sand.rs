//! Desktop version of the sand toy (`firmware/src/bin/sand.rs`).
//!
//! Arrow keys pull the sand that way, Space lays the device flat, S shakes it,
//! clicking taps the screen, Esc quits. Set `SCALE=2` to double the window size.
//! Colour names are played with `afplay` (macOS) or `aplay` (Linux).
//!
//! `cargo run --bin sand -- screenshots <dir>` renders PNG files without a window.

use std::process::Command;
use std::time::{Duration, Instant};

use embedded_graphics::{
    image::{Image, ImageRaw},
    pixelcolor::{Rgb565, raw::BigEndian},
    prelude::*,
};
use embedded_graphics_simulator::{
    OutputSettingsBuilder, SimulatorDisplay, SimulatorEvent, Window,
    sdl2::{Keycode, MouseButton},
};
use sand::{Accel, BAND, BAND_BYTES, BANDS, COLORS, Game, HEIGHT, Update, WIDTH};

const FRAME_MS: u32 = 25;
const SHAKE_FRAMES: u32 = 24;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("screenshots") {
        return screenshots(args.get(2).map(String::as_str).unwrap_or("screenshots"));
    }
    let scale = std::env::var("SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    let mut display = new_display();
    let settings = OutputSettingsBuilder::new().scale(scale).build();
    let mut window = Window::new("Sand", &settings);
    let mut game = Box::new(Game::new());
    game.start(std::process::id());
    let mut tilt = (0.0, 1.0);
    let mut shaking = 0;

    window.update(&display);
    'run: loop {
        let start = Instant::now();
        for ev in window.events() {
            match ev {
                SimulatorEvent::Quit => break 'run,
                SimulatorEvent::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    point,
                } => game.tap(point.x, point.y),
                SimulatorEvent::KeyDown {
                    keycode,
                    repeat: false,
                    ..
                } => match keycode {
                    Keycode::Escape => break 'run,
                    Keycode::Left => tilt = (-1.0, 0.0),
                    Keycode::Right => tilt = (1.0, 0.0),
                    Keycode::Up => tilt = (0.0, -1.0),
                    Keycode::Down => tilt = (0.0, 1.0),
                    Keycode::Space => tilt = (0.0, 0.0),
                    Keycode::S => shaking = SHAKE_FRAMES,
                    _ => {}
                },
                _ => {}
            }
        }
        let update = game.update(FRAME_MS, Some(reading(tilt, shaking)));
        shaking = shaking.saturating_sub(1);
        if let Some(i) = update.announce {
            println!("{}", COLORS[i].name);
            speak(COLORS[i].name);
        }
        draw(&game, update, &mut display);
        window.update(&display);
        std::thread::sleep(Duration::from_millis(FRAME_MS as u64).saturating_sub(start.elapsed()));
    }
}

/// The IMU reading for a tilt, plus a violent 7 Hz sideways wobble while shaking.
fn reading((x, y): (f32, f32), shaking: u32) -> Accel {
    let jolt = match shaking {
        0 => 0.0,
        n if (n / 3) % 2 == 0 => 2.0,
        _ => -2.0,
    };
    Accel {
        x: x + jolt,
        y,
        z: (1.0 - x * x - y * y).max(0.0).sqrt(),
    }
}

fn speak(name: &str) {
    // `cargo run --bin sand -- italian` speaks Italian.
    let folder = match std::env::args().nth(1).as_deref() {
        Some("italian") => "voices/it",
        _ => "voices",
    };
    let wav = format!(
        "{}/../sand/assets/{folder}/{name}.wav",
        env!("CARGO_MANIFEST_DIR")
    );
    let player = if cfg!(target_os = "macos") {
        "afplay"
    } else {
        "aplay"
    };
    match Command::new(player).arg(wav).spawn() {
        // Wait on a thread, so finished players do not pile up as zombies.
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(e) => eprintln!("cannot run {player}: {e}"),
    }
}

fn new_display() -> SimulatorDisplay<Rgb565> {
    SimulatorDisplay::new(Size::new(WIDTH as u32, HEIGHT as u32))
}

fn draw(game: &Game, update: Update, display: &mut SimulatorDisplay<Rgb565>) {
    let mut buf = [0u8; BAND_BYTES];
    for band in (0..BANDS).filter(|b| update.dirty_bands & (1 << b) != 0) {
        game.render_band(band, &mut buf);
        let raw = ImageRaw::<Rgb565, BigEndian>::new(&buf, WIDTH as u32);
        Image::new(&raw, Point::new(0, (band * BAND) as i32))
            .draw(display)
            .unwrap();
    }
}

/// Save a PNG of each colour, alternating between flipped and exploding sand.
fn screenshots(dir: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let settings = OutputSettingsBuilder::new().build();
    let mut display = new_display();
    let mut game = Box::new(Game::new());
    game.start(42);
    for i in 0..COLORS.len() {
        let name = game.color().name;
        // Even colours settle; odd ones are caught in mid-air after the tap.
        let frames = if i % 2 == 0 { 100 } else { 14 };
        let tilt = if i % 4 < 2 { (0.0, 1.0) } else { (0.4, -0.9) };
        for _ in 0..frames {
            let u = game.update(FRAME_MS, Some(reading(tilt, 0)));
            draw(&game, u, &mut display);
        }
        let path = format!("{dir}/sand-{name}.png");
        display
            .to_rgb_output_image(&settings)
            .save_png(&path)
            .unwrap();
        println!("wrote {path}");
        game.tap(180, if tilt.1 > 0.0 { 350 } else { 90 });
    }
}
