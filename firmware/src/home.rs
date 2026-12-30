//! Going from the menu to a game and back, the settings, and saving power.
//!
//! Each game is a program of its own, in its own flash partition (see
//! `partitions-games.csv`). The menu notes in the `otadata` partition which one
//! the boot loader should start, and restarts the chip. The game wipes that note
//! first thing, so that whatever ends it, be it the buttons, a crash or an empty
//! battery, leads back to the menu.
//!
//! A game that was flashed on its own has no menu; then nothing is written, and
//! the buttons just restart it.
//!
//! PWR alone puts the board on standby and wakes it: the screen and the speaker
//! are off, and the program waits. After a longer standby the power chip switches
//! everything off; PWR then starts the menu.

use defmt::{info, warn};
use embassy_time::{Duration, Instant, Timer};
use embedded_hal::i2c::I2c;
use embedded_storage::{ReadStorage, Storage};
use esp_bootloader_esp_idf::partitions::{
    DataPartitionSubType, FlashRegion, PARTITION_TABLE_MAX_LEN, PartitionType, read_partition_table,
};
use esp_hal::{
    gpio::{Input, InputConfig, InputPin, Pull},
    peripherals::FLASH,
    rom::crc::crc32_le,
    system::software_reset,
};
use esp_storage::FlashStorage;
use games::{Game, Power, Settings};

use crate::board::AXP2101_ADDR;

const POLL: Duration = Duration::from_millis(40);
/// Standby starts by itself after this long without a touch or a movement.
const REST_AFTER: Duration = Duration::from_secs(5 * 60);
/// Standby ends in switching off after this long.
const OFF_AFTER: Duration = Duration::from_secs(10 * 60);
/// A change of the acceleration above this many g on any axis is a movement.
const MOVEMENT_G: f32 = 0.12;

/// Size of one of the two notes in `otadata`, and the distance between them.
const NOTE: usize = 32;
const NOTES: [u32; 2] = [0, 0x1000];

/// Holds the note to the boot loader.
const NOTES_PARTITION: DataPartitionSubType = DataPartitionSubType::Ota;
/// Holds the settings.
const SETTINGS_PARTITION: DataPartitionSubType = DataPartitionSubType::Undefined;

/// Run `f` on the first data partition of this type, if there is one.
fn with_partition<T>(
    flash: FLASH<'_>,
    kind: DataPartitionSubType,
    f: impl FnOnce(&mut FlashRegion<'_, FlashStorage<'_>>) -> T,
) -> Option<T> {
    let mut flash = FlashStorage::new(flash);
    let mut buffer = [0; PARTITION_TABLE_MAX_LEN];
    let table = read_partition_table(&mut flash, &mut buffer).ok()?;
    let entry = table.find_partition(PartitionType::Data(kind)).ok()??;
    Some(f(&mut entry.as_embedded_storage(&mut flash)))
}

/// Make the next start lead to the menu. Call this before anything else runs,
/// because the chip cannot do much while it writes to flash.
pub fn menu_comes_next(flash: FLASH<'_>) {
    let done = with_partition(flash, NOTES_PARTITION, |notes| {
        NOTES.iter().all(|&at| {
            let mut old = [0; NOTE];
            notes.read(at, &mut old).is_ok()
                && (old == [0xFF; NOTE] || notes.write(at, &[0xFF; NOTE]).is_ok())
        })
    });
    match done {
        Some(true) => {}
        Some(false) => warn!("cannot write to flash; this game will start again"),
        None => info!("flashed without the menu"),
    }
}

/// What the parents have set. Call this before anything else runs, too.
pub fn read_settings(flash: FLASH<'_>) -> Settings {
    let stored = with_partition(flash, SETTINGS_PARTITION, |partition| {
        let mut bytes = [0; Settings::SIZE];
        partition.read(0, &mut bytes).ok()?;
        Settings::from_bytes(&bytes)
    });
    stored.flatten().unwrap_or_default()
}

/// The language for the games with packed clips.
pub fn language(settings: Settings) -> pack::Language {
    match settings.language() {
        games::Language::English => pack::Language::English,
        games::Language::Italian => pack::Language::Italian,
    }
}

pub fn save_settings(flash: FLASH<'_>, settings: Settings) {
    let written = with_partition(flash, SETTINGS_PARTITION, |partition| {
        partition.write(0, &settings.to_bytes()).is_ok()
    });
    if written != Some(true) {
        warn!("cannot store the settings");
    }
}

/// Restart into a game. Returns only if that is impossible.
pub fn start(flash: FLASH<'_>, game: Game) {
    // The boot loader starts partition (n - 1) % 4. The rest is a name and a
    // state, which stay empty, and a checksum of n.
    let n = (game as u32 + 1).to_le_bytes();
    let mut note = [0xFF; NOTE];
    note[..4].copy_from_slice(&n);
    note[28..].copy_from_slice(&crc32_le(u32::MAX, &n).to_le_bytes());
    let written = with_partition(flash, NOTES_PARTITION, |notes| {
        notes.write(NOTES[1], &[0xFF; NOTE]).is_ok() && notes.write(NOTES[0], &note).is_ok()
    });
    if written == Some(true) {
        software_reset();
    }
    warn!("cannot start a game; was this flashed with tools/flash-games.sh?");
}

/// What the player wants from the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// Both buttons are down: back to the menu.
    Menu,
    /// PWR was clicked, or nobody plays: go on standby.
    Rest,
}

/// What PWR did since the last look.
enum Key {
    Down,
    Up,
    Click,
}

/// The two buttons on the side. BOOT is a pin; PWR belongs to the power chip,
/// which reports when it goes down and up.
pub struct Buttons {
    boot: Input<'static>,
    power: bool,
    next_poll: Instant,
    /// When somebody last played, and how the board was held then.
    active_at: Instant,
    held: [f32; 3],
}

impl Buttons {
    pub fn new<I: I2c>(boot: impl InputPin + 'static, i2c: &mut I) -> Self {
        let mut enabled = [0];
        // Report the button, and forget what it did before.
        let ok = i2c.write_read(AXP2101_ADDR, &[0x41], &mut enabled).is_ok()
            && i2c.write(AXP2101_ADDR, &[0x41, enabled[0] | 0b11]).is_ok()
            && i2c.write(AXP2101_ADDR, &[0x49, 0b11]).is_ok();
        if !ok {
            warn!("AXP2101 did not answer; the buttons will not work");
        }
        Self {
            boot: Input::new(boot, InputConfig::default().with_pull(Pull::Up)),
            power: false,
            next_poll: Instant::MIN,
            active_at: Instant::now(),
            held: [0.0; 3],
        }
    }

    /// Somebody touched the screen.
    pub fn touched(&mut self) {
        self.active_at = Instant::now();
    }

    /// Notice movements. Pass on every reading of the accelerometer, in g.
    pub fn moved(&mut self, accel: [f32; 3]) {
        let far = |(a, b): (&f32, &f32)| (a - b).abs() > MOVEMENT_G;
        if accel.iter().zip(&self.held).any(far) {
            self.held = accel;
            self.active_at = Instant::now();
        }
    }

    /// Look at the buttons. Call this every frame.
    pub fn check<I: I2c>(&mut self, i2c: &mut I) -> Option<Wish> {
        let now = Instant::now();
        if now < self.next_poll {
            return None;
        }
        self.next_poll = now + POLL;
        let mut pressed = self.power;
        let mut clicked = false;
        match read_key(i2c) {
            Some(Key::Down) => (self.power, pressed) = (true, true),
            // Without having gone down, this is the end of an older press.
            Some(Key::Up) => (clicked, self.power) = (self.power, false),
            Some(Key::Click) => (clicked, self.power, pressed) = (true, false, true),
            None => {}
        }
        if pressed && self.boot.is_low() {
            return Some(Wish::Menu);
        }
        let idle = now - self.active_at >= REST_AFTER;
        (clicked || idle).then_some(Wish::Rest)
    }

    /// Wait on standby until PWR is pressed. Switch off the screen and the
    /// speaker before. After a long time this switches the board off instead.
    pub async fn rest<I: I2c>(&mut self, i2c: &mut I) {
        info!("standby");
        let off_at = Instant::now() + OFF_AFTER;
        loop {
            Timer::after(POLL).await;
            if let Some(Key::Down | Key::Click) = read_key(i2c) {
                break;
            }
            if Instant::now() >= off_at {
                turn_off(i2c).await;
            }
        }
        info!("awake");
        // Letting go of the button that woke it is not another click.
        self.power = false;
        self.active_at = Instant::now();
    }

    /// Restart, which leads to the menu. Switch off the screen and the speaker before.
    pub async fn go_to_menu(self) -> ! {
        info!("back to the menu");
        // BOOT held during a restart could stop the chip from starting the program.
        while self.boot.is_low() {
            Timer::after_millis(10).await;
        }
        Timer::after_millis(30).await;
        software_reset()
    }
}

fn read_key<I: I2c>(i2c: &mut I) -> Option<Key> {
    let mut events = [0];
    i2c.write_read(AXP2101_ADDR, &[0x49], &mut events).ok()?;
    let events = events[0] & 0b11;
    if events != 0 {
        let _ = i2c.write(AXP2101_ADDR, &[0x49, events]);
    }
    match events {
        0b00 => None,
        0b01 => Some(Key::Up),
        0b10 => Some(Key::Down),
        // Both between two looks.
        _ => Some(Key::Click),
    }
}

/// Have the AXP2101 switch everything off. PWR starts the board again, which leads to the menu.
pub async fn turn_off<I: I2c>(i2c: &mut I) -> ! {
    info!("switching off");
    let mut config = [0];
    let ok = i2c.write_read(AXP2101_ADDR, &[0x10], &mut config).is_ok()
        && i2c.write(AXP2101_ADDR, &[0x10, config[0] | 1]).is_ok();
    Timer::after_secs(2).await;
    warn!("still on; the power chip answered: {}", ok);
    software_reset()
}

/// Ask the AXP2101 about the battery.
pub fn read_power<I: I2c>(i2c: &mut I) -> Option<Power> {
    let mut status = [0; 2];
    i2c.write_read(AXP2101_ADDR, &[0x00], &mut status).ok()?;
    let mut percent = [0];
    i2c.write_read(AXP2101_ADDR, &[0xA4], &mut percent).ok()?;
    let present = status[0] & 1 << 3 != 0;
    Some(Power {
        battery: (present && percent[0] <= 100).then_some(percent[0]),
        charging: present && status[1] >> 5 & 0b11 == 1,
    })
}
