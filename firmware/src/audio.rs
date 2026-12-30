//! Voice-clip playback through the on-board ES8311 codec and speaker amplifier.
//!
//! The codec is an I2S slave clocked from MCLK (256 × the sample rate). Its
//! register values come from Espressif's `es8311` component. [`run`] keeps a
//! circular DMA buffer topped up with the current clip, or with silence.
//!
//! Data to the codec leaves the ESP32 on GPIO8 and the microphone comes back
//! on GPIO10, as in Waveshare's BSP (`BSP_I2S_DOUT` / `BSP_I2S_DSIN`).

use defmt::warn;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Duration, Timer};
use embedded_hal::{delay::DelayNs, i2c::I2c};
use esp_hal::{
    Blocking,
    i2s::master::{Channels, Config, DataFormat, I2sTx},
    time::Rate,
};

use crate::board::ES8311_ADDR;

/// Sample rate the codec is configured for.
pub const SAMPLE_RATE: u32 = 16_000;
/// DMA ring size: 128 ms of 16-bit stereo. esp-hal cuts a ring of up to 8184 bytes into three
/// equal parts (whatever chunk size the descriptors were made for), and a part can be refilled
/// while the next but one plays. A larger ring gets parts of 4092 bytes and a tiny rest: then
/// refilling comes too late, and bits of old sound are heard again, like an echo.
pub const DMA_BYTES: usize = 8184;
/// Size of one DMA descriptor, i.e. how finely the ring is refilled (43 ms). [`run`] has to get
/// its turn at least this often. A new clip starts after at most two of them.
pub const DMA_CHUNK: usize = DMA_BYTES / 3;
const _: () = assert!(DMA_BYTES.is_multiple_of(3) && DMA_CHUNK.is_multiple_of(4));

const REFILL: Duration = Duration::from_millis(8);

/// Sends a clip, which is an iterator over mono samples, to [`run`], replacing the one playing.
pub type Player<C> = Signal<CriticalSectionRawMutex, C>;

/// A clip of 16-bit little-endian samples.
pub struct Pcm(pub &'static [u8]);

impl Iterator for Pcm {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        let (sample, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(i16::from_le_bytes(*sample))
    }
}

/// DMA ring for [`run_live`]: at 32 kHz it holds 24 ms, which is the longest a sound has to wait.
pub const LIVE_DMA_BYTES: usize = 3072;
/// What is computed at once: 3 ms. (esp-hal cuts this ring into three parts, too.)
pub const LIVE_DMA_CHUNK: usize = 384;

/// I2S settings matching [`init_codec`].
pub fn i2s_config() -> Config {
    i2s_config_at(SAMPLE_RATE)
}

/// The same for another sample rate. The codec follows, because MCLK changes along.
pub fn i2s_config_at(sample_rate: u32) -> Config {
    Config::new_tdm_philips()
        .with_sample_rate(Rate::from_hz(sample_rate))
        .with_data_format(DataFormat::Data16Channel16)
        .with_channels(Channels::STEREO)
}

/// Set up the ES8311 for playback. MCLK must already be running.
/// `volume` is 0..=100; 75 is 0 dB, above that the codec amplifies.
pub fn init_codec<I: I2c>(
    i2c: &mut I,
    delay: &mut impl DelayNs,
    volume: u8,
) -> Result<(), I::Error> {
    let mut set = |reg: u8, keep: u8, value: u8| {
        let mut old = [0u8];
        if keep != 0 {
            i2c.write_read(ES8311_ADDR, &[reg], &mut old)?;
        }
        i2c.write(ES8311_ADDR, &[reg, (old[0] & keep) | value])
    };

    // Reset, then power on as I2S slave.
    set(0x00, 0, 0x1F)?;
    delay.delay_ms(20);
    set(0x00, 0, 0x00)?;
    set(0x00, 0, 0x80)?;
    // Clocks: MCLK pin as source, dividers for MCLK = 256 × fs.
    set(0x01, 0, 0x3F)?;
    set(0x02, 0x07, 0x00)?;
    set(0x03, 0, 0x10)?;
    set(0x04, 0, 0x10)?;
    set(0x05, 0, 0x00)?;
    set(0x06, 0xC0, 0x03)?;
    set(0x07, 0xC0, 0x00)?;
    set(0x08, 0, 0xFF)?;
    // 16-bit Philips I2S in both directions.
    set(0x09, 0, 0x0C)?;
    set(0x0A, 0, 0x0C)?;
    // Power up the analog part and the DAC, bypass the equaliser.
    set(0x0D, 0, 0x01)?;
    set(0x0E, 0, 0x02)?;
    set(0x12, 0, 0x00)?;
    set(0x13, 0, 0x10)?;
    set(0x1C, 0, 0x6A)?;
    set(0x37, 0, 0x08)?;
    // Volume, then clear the mute bits.
    set(0x32, 0, volume_level(volume))?;
    set(0x31, 0x9F, 0x00)
}

/// Change the volume after [`init_codec`].
pub fn set_volume<I: I2c>(i2c: &mut I, volume: u8) -> Result<(), I::Error> {
    i2c.write(ES8311_ADDR, &[0x32, volume_level(volume)])
}

/// In steps of half a decibel.
fn volume_level(volume: u8) -> u8 {
    (volume.min(100) as u32 * 256 / 100).saturating_sub(1) as u8
}

/// Play clips from `player` forever. Run this in its own task.
pub async fn run<C: Iterator<Item = i16>>(
    mut tx: I2sTx<'static, Blocking>,
    ring: &'static mut [u8; DMA_BYTES],
    player: &'static Player<C>,
) -> ! {
    let mut clip: Option<C> = None;
    loop {
        ring.fill(0);
        let mut transfer = match tx.write_dma_circular(&ring) {
            Ok(t) => t,
            Err(e) => {
                warn!("audio: cannot start I2S: {}", e);
                Timer::after_secs(1).await;
                continue;
            }
        };
        loop {
            if let Some(next) = player.try_take() {
                clip = Some(next);
            }
            let filled = match transfer.available() {
                Ok(0) => Ok(0),
                Ok(_) => transfer.push_with(|out| fill(&mut clip, out)),
                Err(e) => Err(e),
            };
            match filled {
                Ok(0) => Timer::after(REFILL).await,
                Ok(_) => {}
                Err(e) => {
                    // The ring ran dry because something hogged the CPU; start over.
                    warn!("audio: DMA error {}, restarting", e);
                    break;
                }
            }
        }
        drop(transfer);
        Timer::after(REFILL).await;
    }
}

/// Play what `render` computes, forever, a few milliseconds ahead of the
/// speaker. It is asked for mono samples. Give this task a higher priority than
/// anything that takes longer than that, such as drawing.
pub async fn run_live(
    mut tx: I2sTx<'static, Blocking>,
    ring: &'static mut [u8; LIVE_DMA_BYTES],
    mut render: impl FnMut(&mut [i16]),
) -> ! {
    loop {
        ring.fill(0);
        let mut transfer = match tx.write_dma_circular(&ring) {
            Ok(t) => t,
            Err(e) => {
                warn!("audio: cannot start I2S: {}", e);
                Timer::after_secs(1).await;
                continue;
            }
        };
        loop {
            let filled = match transfer.available() {
                Ok(0) => Ok(0),
                Ok(_) => transfer.push_with(|out| {
                    let mut mono = [0i16; LIVE_DMA_CHUNK / 4];
                    let n = (out.len() / 4).min(mono.len());
                    render(&mut mono[..n]);
                    for (frame, s) in out.as_chunks_mut::<4>().0.iter_mut().zip(&mono[..n]) {
                        let [low, high] = s.to_le_bytes();
                        frame.copy_from_slice(&[low, high, low, high]);
                    }
                    n * 4
                }),
                Err(e) => Err(e),
            };
            match filled {
                Ok(0) => Timer::after_millis(1).await,
                Ok(_) => {}
                Err(e) => {
                    warn!("audio: DMA error {}, restarting", e);
                    break;
                }
            }
        }
        drop(transfer);
        Timer::after_millis(1).await;
    }
}

/// Fill `out` with stereo frames from the mono `clip`, padding with silence.
fn fill(clip: &mut Option<impl Iterator<Item = i16>>, out: &mut [u8]) -> usize {
    for frame in out.as_chunks_mut::<4>().0 {
        let sample = clip.as_mut().and_then(Iterator::next);
        if sample.is_none() {
            *clip = None;
        }
        let [low, high] = sample.unwrap_or(0).to_le_bytes();
        frame.copy_from_slice(&[low, high, low, high]);
    }
    out.len()
}
