//! Desktop version of the menu (`firmware/src/bin/games.rs`).
//!
//! Click starts a game as its own window, B and C change the battery, Esc quits.
//! Holding the gear opens the settings; they are printed when they change.
//!
//! `cargo run --bin games -- screenshots <dir>` renders PNG files without a window.

use std::process::Command;
use std::time::Duration;

use embedded_graphics::{
    image::{Image, ImageRaw},
    pixelcolor::{Rgb565, raw::BigEndian},
    prelude::*,
};
use embedded_graphics_simulator::{
    OutputSettingsBuilder, SimulatorDisplay, SimulatorEvent, Window,
    sdl2::{Keycode, MouseButton},
};
use games::{Action, BAND, BAND_BYTES, BANDS, Game, HEIGHT, Menu, Power, Settings, Update, WIDTH};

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
    let mut window = Window::new("Games", &OutputSettingsBuilder::new().scale(scale).build());
    let mut power = Power {
        battery: Some(80),
        charging: false,
    };
    let mut menu = Menu::new(Settings::default());
    window.update(&display);
    'run: loop {
        let mut start = None;
        for event in window.events() {
            match event {
                SimulatorEvent::Quit
                | SimulatorEvent::KeyDown {
                    keycode: Keycode::Escape,
                    ..
                } => break 'run,
                SimulatorEvent::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    point,
                } => {
                    start = start.or(menu.touch(point.x, point.y));
                }
                SimulatorEvent::MouseButtonUp { .. } => menu.release(),
                SimulatorEvent::KeyDown {
                    keycode: Keycode::C,
                    ..
                } => power.charging = !power.charging,
                SimulatorEvent::KeyDown {
                    keycode: Keycode::B,
                    ..
                } => {
                    power.battery = match power.battery {
                        Some(p) => p.checked_sub(5),
                        None => Some(100),
                    }
                }
                _ => {}
            }
        }
        menu.set_power(power);
        let update = draw(&mut menu, &mut display);
        if update.chime || update.save {
            println!("{:?}", menu.settings());
        }
        window.update(&display);
        if start == Some(Action::TurnOff) {
            break;
        }
        if let Some(Action::Start(game)) = start {
            play(game);
            menu = Menu::new(menu.settings());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Run a game until its window is closed.
fn play(game: Game) {
    let name = match game {
        Game::Sand => "sand",
        Game::Animals => "animals",
        Game::Music => "music",
        Game::Feed => "feed",
    };
    let cargo = std::env::var("CARGO").unwrap_or("cargo".into());
    let mut run = Command::new(cargo);
    run.current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["run", "--release", "--bin", name]);
    if let Err(e) = run.status() {
        eprintln!("cannot start {name}: {e}");
    }
}

fn new_display() -> SimulatorDisplay<Rgb565> {
    SimulatorDisplay::new(Size::new(WIDTH as u32, HEIGHT as u32))
}

fn draw(menu: &mut Menu, display: &mut SimulatorDisplay<Rgb565>) -> Update {
    let update = menu.update(20);
    let dirty = update.dirty_bands;
    let mut buf = [0u8; BAND_BYTES];
    for band in (0..BANDS).filter(|b| dirty & (1 << b) != 0) {
        menu.render_band(band, &mut buf);
        let raw = ImageRaw::<Rgb565, BigEndian>::new(&buf, WIDTH as u32);
        Image::new(&raw, Point::new(0, (band * BAND) as i32))
            .draw(display)
            .unwrap();
    }
    update
}

fn screenshots(dir: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let mut display = new_display();
    let mut save = |menu: &mut Menu, name: &str| {
        draw(menu, &mut display);
        let image = display.to_rgb_output_image(&OutputSettingsBuilder::new().build());
        image.save_png(format!("{dir}/games-{name}.png")).unwrap();
    };
    let mut menu = Menu::new(Settings::default());
    for (name, battery, charging) in [
        ("menu", Some(80), false),
        ("charging", Some(55), true),
        ("full", Some(100), true),
        ("low", Some(25), false),
        ("empty", Some(7), false),
        ("no-battery", None, false),
    ] {
        menu.set_power(Power { battery, charging });
        save(&mut menu, name);
    }
    menu.set_power(Power {
        battery: Some(100),
        charging: false,
    });
    menu.touch(186, 30);
    menu.update(1_200);
    save(&mut menu, "hold");
    // Drawing takes the last 20 ms.
    menu.update(780 - 20);
    save(&mut menu, "settings");
    menu.release();
    menu.touch(30, 30);
    menu.touch(300, 350);
    save(&mut menu, "chosen");
}
