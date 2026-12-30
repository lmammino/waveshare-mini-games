//! Going from the menu to a game and back.
//!
//! Each game is a program of its own, in its own flash partition (see
//! `partitions-games.csv`). The menu notes in the `otadata` partition which one
//! the boot loader should start, and restarts the chip. The game wipes that note
//! first thing, so that whatever ends it, be it the buttons, a crash or an empty
//! battery, leads back to the menu.
//!
//! A game that was flashed on its own has no menu; then nothing is written, and
//! the buttons just restart it.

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
use games::{Game, Power};

use crate::board::AXP2101_ADDR;

const POLL: Duration = Duration::from_millis(40);

/// Size of one of the two notes in `otadata`, and the distance between them.
const NOTE: usize = 32;
const NOTES: [u32; 2] = [0, 0x1000];

/// Run `f` on the partition with the note to the boot loader, if there is one.
fn with_notes<T>(
    flash: FLASH<'_>,
    f: impl FnOnce(&mut FlashRegion<'_, FlashStorage<'_>>) -> T,
) -> Option<T> {
    let mut flash = FlashStorage::new(flash);
    let mut buffer = [0; PARTITION_TABLE_MAX_LEN];
    let table = read_partition_table(&mut flash, &mut buffer).ok()?;
    let entry = table
        .find_partition(PartitionType::Data(DataPartitionSubType::Ota))
        .ok()??;
    Some(f(&mut entry.as_embedded_storage(&mut flash)))
}

/// Make the next start lead to the menu. Call this before anything else runs,
/// because the chip cannot do much while it writes to flash.
pub fn menu_comes_next(flash: FLASH<'_>) {
    let done = with_notes(flash, |notes| {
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

/// Restart into a game. Returns only if that is impossible.
pub fn start(flash: FLASH<'_>, game: Game) {
    // The boot loader starts partition (n - 1) % 4. The rest is a name and a
    // state, which stay empty, and a checksum of n.
    let n = (game as u32 + 1).to_le_bytes();
    let mut note = [0xFF; NOTE];
    note[..4].copy_from_slice(&n);
    note[28..].copy_from_slice(&crc32_le(u32::MAX, &n).to_le_bytes());
    let written = with_notes(flash, |notes| {
        notes.write(NOTES[1], &[0xFF; NOTE]).is_ok() && notes.write(NOTES[0], &note).is_ok()
    });
    if written == Some(true) {
        software_reset();
    }
    warn!("cannot start a game; was this flashed with tools/flash-games.sh?");
}

/// The two buttons on the side. BOOT is a pin; PWR belongs to the power chip,
/// which reports when it goes down and up.
pub struct Buttons {
    boot: Input<'static>,
    power: bool,
    next_poll: Instant,
}

impl Buttons {
    pub fn new<I: I2c>(boot: impl InputPin + 'static, i2c: &mut I) -> Self {
        let mut enabled = [0];
        // Report the button, and forget what it did before.
        let ok = i2c.write_read(AXP2101_ADDR, &[0x41], &mut enabled).is_ok()
            && i2c.write(AXP2101_ADDR, &[0x41, enabled[0] | 0b11]).is_ok()
            && i2c.write(AXP2101_ADDR, &[0x49, 0b11]).is_ok();
        if !ok {
            warn!("AXP2101 did not answer; the buttons will not lead to the menu");
        }
        Self {
            boot: Input::new(boot, InputConfig::default().with_pull(Pull::Up)),
            power: false,
            next_poll: Instant::MIN,
        }
    }

    /// Whether both are down. Call this every frame.
    pub fn both_pressed<I: I2c>(&mut self, i2c: &mut I) -> bool {
        let now = Instant::now();
        if now < self.next_poll {
            return false;
        }
        self.next_poll = now + POLL;
        let mut pressed = self.power;
        let mut events = [0];
        if i2c.write_read(AXP2101_ADDR, &[0x49], &mut events).is_ok() && events[0] & 0b11 != 0 {
            let _ = i2c.write(AXP2101_ADDR, &[0x49, events[0] & 0b11]);
            // Bit 0: up, bit 1: down. Both: a click between two polls.
            self.power = events[0] & 0b11 == 0b10;
            pressed = events[0] & 0b10 != 0;
            info!("PWR is {}", if self.power { "down" } else { "up" });
        }
        pressed && self.boot.is_low()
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
