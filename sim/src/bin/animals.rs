//! Desktop version of the animal game (`firmware/src/bin/animals.rs`).
//!
//! Click taps the screen, S or Space brings the next animal, the left and right
//! arrows tilt, Esc quits. Set `SCALE=2` to double the window size.
//! Sounds are played with `afplay` (macOS) or `aplay` (Linux).
//!
//! `cargo run --bin animals -- screenshots <dir>` renders PNG files without a window.

use std::process::{Child, Command};
use std::time::{Duration, Instant};

use animals::{
    ANIMALS, Accel, Art, BAND, BAND_BYTES, BANDS, Game, HEIGHT, Language, SOUND_SAMPLE_RATE, Sound,
    Update, WIDTH,
};
use embedded_graphics::{
    image::{Image, ImageRaw},
    pixelcolor::{Rgb565, raw::BigEndian},
    prelude::*,
};
use embedded_graphics_simulator::{
    OutputSettingsBuilder, SimulatorDisplay, SimulatorEvent, Window,
    sdl2::{Keycode, MouseButton},
};

const FRAME_MS: u32 = 33;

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
    let mut window = Window::new(
        "Animals",
        &OutputSettingsBuilder::new().scale(scale).build(),
    );
    let mut game = Game::new(std::process::id(), art(), language());
    let mut tilt = 0.0;
    let mut playing = None;

    window.update(&display);
    'run: loop {
        let start = Instant::now();
        for ev in window.events() {
            match ev {
                SimulatorEvent::Quit => break 'run,
                SimulatorEvent::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    ..
                } => game.tap(),
                SimulatorEvent::KeyDown {
                    keycode,
                    repeat: false,
                    ..
                } => match keycode {
                    Keycode::Escape => break 'run,
                    Keycode::Left => tilt = -0.8,
                    Keycode::Right => tilt = 0.8,
                    Keycode::S | Keycode::Space => game.next(),
                    _ => {}
                },
                SimulatorEvent::KeyUp {
                    keycode: Keycode::Left | Keycode::Right,
                    ..
                } => tilt = 0.0,
                _ => {}
            }
        }
        let update = game.update(
            FRAME_MS,
            Some(Accel {
                x: tilt,
                y: 0.6,
                z: 0.0,
            }),
        );
        if let Some(clip) = update.play {
            play(&mut playing, clip);
        }
        draw(&game, update, &mut display);
        window.update(&display);
        std::thread::sleep(Duration::from_millis(FRAME_MS as u64).saturating_sub(start.elapsed()));
    }
}

/// Play a clip, cutting off the one before it.
fn play(playing: &mut Option<Child>, sound: Sound) {
    if let Some(mut child) = playing.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let path = std::env::temp_dir().join("animals-clip.wav");
    std::fs::write(&path, wav(sound)).unwrap();
    let player = if cfg!(target_os = "macos") {
        "afplay"
    } else {
        "aplay"
    };
    match Command::new(player).arg(path).spawn() {
        Ok(child) => *playing = Some(child),
        Err(e) => eprintln!("cannot run {player}: {e}"),
    }
}

/// Turn a sound into a WAV file.
fn wav(sound: Sound) -> Vec<u8> {
    let bytes = sound.len() * 2;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(SOUND_SAMPLE_RATE.to_le_bytes());
    wav.extend((SOUND_SAMPLE_RATE * 2).to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(bytes.to_le_bytes());
    wav.extend(sound.samples().flat_map(i16::to_le_bytes));
    wav
}

fn art() -> Art {
    Art::unpacked(vec![0; Art::MEMORY].leak()).unwrap()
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

/// Save a PNG of each animal at rest, and of one being squashed by a tap.
fn screenshots(dir: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let settings = OutputSettingsBuilder::new().build();
    let mut display = new_display();
    let mut game = Game::new(42, art(), Language::English);
    let mut run = |game: &mut Game, frames: u32| {
        for _ in 0..frames {
            let u = game.update(FRAME_MS, None);
            draw(game, u, &mut display);
        }
        display.to_rgb_output_image(&settings)
    };
    for _ in 0..ANIMALS.len() {
        let name = game.animal().name;
        run(&mut game, 50)
            .save_png(format!("{dir}/animals-{name}.png"))
            .unwrap();
        game.tap();
        run(&mut game, 2)
            .save_png(format!("{dir}/animals-{name}-tap.png"))
            .unwrap();
        game.next();
        run(&mut game, 7);
    }
}

/// `cargo run --bin animals -- italian` speaks Italian.
fn language() -> Language {
    match std::env::args().nth(1).as_deref() {
        Some("italian") => Language::Italian,
        _ => Language::English,
    }
}
