//! Desktop version of the musical instruments, held sideways as on the board.
//!
//! Click and drag to play; Space or S brings the next instrument (shaking);
//! F turns the board around, so the picture appears upside down; Esc quits.
//!
//! `cargo run --release --bin music -- demo <dir>` saves a picture and a WAV
//! file of each instrument without opening a window.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use embedded_graphics::{pixelcolor::Rgb565, prelude::*, primitives::Rectangle};
use embedded_graphics_simulator::{
    OutputSettingsBuilder, SimulatorDisplay, SimulatorEvent, Window,
    sdl2::{Keycode, MouseButton},
};
use music::{
    Accel, Art, BAND, BAND_BYTES, BANDS, Command, HEIGHT, Instrument, Language, SAMPLE_RATE, Synth,
    Touch, Toy, WIDTH,
};
use sdl2::audio::{AudioCallback, AudioSpecDesired};

const FRAME_MS: u32 = 16;

struct Speaker(Arc<Mutex<Synth>>);

impl AudioCallback for Speaker {
    type Channel = i16;

    fn callback(&mut self, out: &mut [i16]) {
        self.0.lock().unwrap().render(out);
    }
}

/// Which way is down when the board is held sideways.
fn held(flipped: bool) -> Option<Accel> {
    Some(Accel {
        x: if flipped { 1.0 } else { -1.0 },
        y: 0.0,
        z: 0.0,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("demo") {
        return demo(args.get(2).map(String::as_str).unwrap_or("demo"));
    }
    let scale = std::env::var("SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(2);
    let mut display = SimulatorDisplay::<Rgb565>::new(Size::new(HEIGHT as u32, WIDTH as u32));
    let mut window = Window::new("Music", &OutputSettingsBuilder::new().scale(scale).build());
    window.update(&display);

    let synth = Arc::new(Mutex::new(Synth::new(language())));
    let play = |c: Command| synth.lock().unwrap().command(c);
    let sdl = sdl2::init().unwrap();
    let audio = sdl.audio().unwrap();
    let spec = AudioSpecDesired {
        freq: Some(SAMPLE_RATE as i32),
        channels: Some(1),
        samples: Some(256),
    };
    let speaker = audio
        .open_playback(None, &spec, |_| Speaker(synth.clone()))
        .unwrap();
    speaker.resume();

    let mut toy = Toy::default();
    let mut flipped = false;
    let mut down = false;
    'run: loop {
        let start = Instant::now();
        for ev in window.events() {
            // The window shows the board as if held sideways; the board itself thinks upright.
            let upright = |p: Point| (WIDTH as i32 - 1 - p.y, p.x);
            match ev {
                SimulatorEvent::Quit => break 'run,
                SimulatorEvent::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    point,
                } => {
                    down = true;
                    let (x, y) = upright(point);
                    toy.touch(Touch::Down(x, y), play);
                }
                SimulatorEvent::MouseMove { point } if down => {
                    let (x, y) = upright(point);
                    toy.touch(Touch::Move(x, y), play);
                }
                SimulatorEvent::MouseButtonUp {
                    mouse_btn: MouseButton::Left,
                    ..
                } => {
                    down = false;
                    toy.touch(Touch::Up, play);
                }
                SimulatorEvent::KeyDown {
                    keycode,
                    repeat: false,
                    ..
                } => match keycode {
                    Keycode::Escape => break 'run,
                    Keycode::S | Keycode::Space => toy.next(play),
                    Keycode::F => flipped = !flipped,
                    _ => {}
                },
                _ => {}
            }
        }
        let update = toy.update(FRAME_MS, held(flipped), play);
        draw(&toy, update.dirty_bands, &mut display);
        window.update(&display);
        std::thread::sleep(Duration::from_millis(FRAME_MS as u64).saturating_sub(start.elapsed()));
    }
}

fn art() -> &'static Art {
    static ART: OnceLock<Art> = OnceLock::new();
    ART.get_or_init(|| Art::unpacked(vec![0; Art::MEMORY].leak()).unwrap())
}

fn draw(toy: &Toy, dirty_bands: u32, display: &mut SimulatorDisplay<Rgb565>) {
    let view = toy.view();
    let mut buf = [0u8; BAND_BYTES];
    for band in (0..BANDS).filter(|b| dirty_bands & (1 << b) != 0) {
        view.render_band(art(), band, &mut buf);
        let pixel = |x: usize, y: usize| {
            let at = (y * WIDTH + x) * 2;
            let c = u16::from_be_bytes([buf[at], buf[at + 1]]);
            Rgb565::new((c >> 11) as u8, (c >> 5 & 0x3F) as u8, (c & 0x1F) as u8)
        };
        // A row of the display is a column of the window.
        let area = Rectangle::new(
            Point::new((band * BAND) as i32, 0),
            Size::new(BAND as u32, WIDTH as u32),
        );
        let pixels = (0..WIDTH).flat_map(|y| (0..BAND).map(move |x| (x, y)));
        display
            .fill_contiguous(&area, pixels.map(|(x, y)| pixel(WIDTH - 1 - y, x)))
            .unwrap();
    }
}

/// Play each instrument for a few seconds: touches as (ms, x, y) on the sideways screen.
fn demo(dir: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let settings = OutputSettingsBuilder::new().build();
    let scale_up_and_down = |xs: &[i32], y: i32| {
        let there_and_back = xs.iter().chain(xs.iter().rev().skip(1));
        there_and_back
            .enumerate()
            .map(|(i, x)| (1300 + 330 * i as u32, *x, y))
            .collect::<Vec<_>>()
    };
    for on in Instrument::ALL {
        let taps = match on {
            Instrument::Piano => scale_up_and_down(&[45, 134, 224, 314, 403], 300),
            Instrument::Xylophone => scale_up_and_down(&[37, 112, 187, 261, 336, 410], 190),
            Instrument::Guitar => (0..6)
                .map(|i| (1300 + 450 * i as u32, 200, 49 + 54 * i))
                .collect(),
            Instrument::Bass => (0..4)
                .map(|i| (1300 + 600 * i as u32, 200, 58 + 84 * i))
                .collect(),
            Instrument::Drums => [0, 1, 0, 1, 2, 0, 0, 1, 2]
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    let (x, y, _) = music::layout::DRUMS[*d];
                    (1300 + 300 * i as u32, x as i32 + 20, y as i32 - 20)
                })
                .collect(),
            Instrument::Bells => scale_up_and_down(&[37, 112, 187, 261, 336, 410], 190),
            Instrument::Trumpet => scale_up_and_down(&[37, 112, 187, 261, 336, 410], 310),
            Instrument::Harp => (0..12)
                .map(|i| (1300 + 160 * i as u32, 66 + 31 * i, 150))
                .collect(),
            Instrument::Handpan => [0, 1, 3, 5, 4, 2, 0, 6, 8, 7, 5, 3, 0]
                .iter()
                .enumerate()
                .map(|(i, n)| {
                    let (x, y, _) = music::layout::PAN_NOTES[*n];
                    (1300 + 300 * i as u32, x as i32 + 8, y as i32)
                })
                .collect(),
            Instrument::Bongos => (0..12)
                .map(|i| (1300 + 200 * i as u32, [130, 346, 420][i % 3], 184))
                .collect(),
            Instrument::Maracas => (0..8)
                .map(|i| (1300 + 320 * i as u32, 100 + 250 * (i % 2), 100))
                .collect(),
        };
        let mut toy = Toy::new(on);
        let mut synth = Synth::new(Language::English);
        let mut display = SimulatorDisplay::<Rgb565>::new(Size::new(HEIGHT as u32, WIDTH as u32));
        let mut sound = Vec::new();
        let picture = |name: &str, display: &SimulatorDisplay<Rgb565>| {
            display
                .to_rgb_output_image(&settings)
                .save_png(format!("{dir}/music-{name}.png"))
                .unwrap()
        };
        const STEP: u32 = 10;
        let last = taps.last().unwrap().0;
        for t in (0..last + 2500).step_by(STEP as usize) {
            for (at, x, y) in &taps {
                if *at == t {
                    toy.touch(Touch::Down(WIDTH as i32 - 1 - y, *x), |c| synth.command(c));
                }
                if at + if on == Instrument::Trumpet { 300 } else { 100 } == t {
                    toy.touch(Touch::Up, |c| synth.command(c));
                }
            }
            let update = toy.update(STEP, held(false), |c| synth.command(c));
            draw(&toy, update.dirty_bands, &mut display);
            if t == 1000 {
                picture(on.name(), &display);
            }
            if t == last + 50 {
                picture(&format!("{}-played", on.name()), &display);
            }
            let mut out = [0i16; (SAMPLE_RATE * STEP / 1000) as usize];
            synth.render(&mut out);
            sound.extend(out);
        }
        std::fs::write(format!("{dir}/music-{}.wav", on.name()), wav(&sound)).unwrap();
    }
}

fn wav(samples: &[i16]) -> Vec<u8> {
    let bytes = samples.len() as u32 * 2;
    let mut out = Vec::new();
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend(SAMPLE_RATE.to_le_bytes());
    out.extend((SAMPLE_RATE * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// `cargo run --bin music -- italian` speaks Italian.
fn language() -> Language {
    match std::env::args().nth(1).as_deref() {
        Some("italian") => Language::Italian,
        _ => Language::English,
    }
}
