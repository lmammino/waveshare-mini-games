//! Desktop version of the feeding game (`firmware/src/bin/feed.rs`).
//!
//! Click touches, S or Space brings the next animal, the left and right
//! arrows tilt, Esc quits. Set `SCALE=2` to double the window size.
//! Sounds are played with `afplay` (macOS) or `aplay` (Linux).
//!
//! `cargo run --bin feed -- screenshots <dir>` renders PNG files without a window.

use std::process::{Child, Command};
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
use feed::{
    ANIMALS, Accel, Art, BAND, BAND_BYTES, BANDS, Game, HEIGHT, Language, SOUND_SAMPLE_RATE, Sound,
    Update, WIDTH,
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
    let mut window = Window::new("Feed", &OutputSettingsBuilder::new().scale(scale).build());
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
                    point,
                } => game.touch(point.x, point.y),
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
        if let Some(sound) = update.play {
            play(&mut playing, sound);
        }
        draw(&game, update, &mut display);
        window.update(&display);
        std::thread::sleep(Duration::from_millis(FRAME_MS as u64).saturating_sub(start.elapsed()));
    }
}

/// Play a sound, cutting off the one before it.
fn play(playing: &mut Option<Child>, sound: Sound) {
    if let Some(mut child) = playing.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let path = std::env::temp_dir().join("feed-sound.wav");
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
    let samples: Vec<i16> = sound.samples().collect();
    let bytes = samples.len() as u32 * 2;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(SOUND_SAMPLE_RATE.to_le_bytes());
    wav.extend((SOUND_SAMPLE_RATE * 2).to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(bytes.to_le_bytes());
    wav.extend(samples.into_iter().flat_map(i16::to_le_bytes));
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
        game.view().render_band(band, &mut buf);
        let raw = ImageRaw::<Rgb565, BigEndian>::new(&buf, WIDTH as u32);
        Image::new(&raw, Point::new(0, (band * BAND) as i32))
            .draw(display)
            .unwrap();
    }
}

/// Save PNG files of each animal's meal.
fn screenshots(dir: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let settings = OutputSettingsBuilder::new().build();
    let mut display = new_display();
    let mut game = Game::new(42, art(), Language::English);
    let mut run = |game: &mut Game, ms: u32, name: &str| {
        for _ in 0..ms / 30 {
            let u = game.update(30, None);
            draw(game, u, &mut display);
        }
        if name.is_empty() {
            return;
        }
        let image = display.to_rgb_output_image(&settings);
        image
            .save_png(format!("{dir}/feed-{}-{name}.png", game.animal().name))
            .unwrap();
    };
    for _ in 0..ANIMALS.len() {
        run(&mut game, 900, "waiting");
        run(&mut game, 690, "aah");
        game.touch(64, 390);
        run(&mut game, 270, "flying");
        run(&mut game, 270, "chewing");
        run(&mut game, 3600, "one-left");
        game.touch(184, 390);
        run(&mut game, 4000, "two-left");
        game.touch(304, 390);
        run(&mut game, 5100, "happy");
        game.next();
        run(&mut game, 240, "");
    }
}

/// `cargo run --bin feed -- italian` speaks Italian.
fn language() -> Language {
    match std::env::args().nth(1).as_deref() {
        Some("italian") => Language::Italian,
        _ => Language::English,
    }
}
