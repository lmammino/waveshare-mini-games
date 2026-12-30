//! Feed the hungry animals, for toddlers: touching food makes it fly into the
//! animal's mouth, which says what it was. A shake brings the next animal.
//! Stand-alone alternative to the `launcher` binary.
//!
//! The game itself lives in the `feed` crate; this binary owns the hardware.
//!
//! ```bash
//! cargo run --release --bin feed
//! ```

#![no_std]
#![no_main]

use defmt::{debug, info, warn};
use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel};
use embassy_time::{Duration, Instant, Timer};
use esp_backtrace as _;
use esp_hal::{
    Blocking,
    clock::CpuClock,
    delay::Delay,
    dma::DmaRxBuf,
    dma_buffers, dma_circular_buffers_chunk_size,
    gpio::{Level, Output, OutputConfig},
    i2c::master::{Config as I2cConfig, I2c},
    i2s::master::{I2s, I2sTx},
    interrupt::software::SoftwareInterruptControl,
    psram::{Psram, PsramConfig, PsramMode, SpiRamFreq},
    rng::Rng,
    spi::{
        Mode,
        master::{Config as SpiConfig, Spi},
    },
    system::Stack,
    time::Rate,
    timer::timg::TimerGroup,
};
use esp_println as _;
use esp_rtos::embassy::Executor;
use static_cell::{ConstStaticCell, StaticCell};

use display_driver::{
    Area, ColorFormat, DisplayDriver, FrameControl,
    panel::reset::{LCDResetOption, NoResetPin},
};
use display_driver_co5300::{Co5300, spec::AM178Q368448LK_178};
use display_driver_qspi::{QspiConfig, QspiDisplayBus};

use amoled18_firmware::{
    audio, board,
    home::{self, Wish},
    imu::ShakeSensor,
    qspi::EspHalQspiDevice,
    sensors,
};
use feed::{Accel, Art, BAND, BAND_BYTES, BANDS, Game, SOUND_SAMPLE_RATE, View, WIDTH};
use ui::TouchEvent;

/// Time the display needs to be told which band comes next.
const SEND_SETUP: Duration = Duration::from_micros(100);
const FRAME: Duration = Duration::from_millis(33);

const _: () = assert!(SOUND_SAMPLE_RATE == audio::SAMPLE_RATE);
const _: () =
    assert!(WIDTH == board::LCD_WIDTH as usize && feed::HEIGHT == board::LCD_HEIGHT as usize);

static PLAYER: audio::Player<feed::SoundSamples> = audio::Player::new();

esp_bootloader_esp_idf::esp_app_desc!();

#[embassy_executor::task]
async fn audio_task(tx: I2sTx<'static, Blocking>, ring: &'static mut [u8; audio::DMA_BYTES]) {
    audio::run(tx, ring, &PLAYER).await
}

type Pixels = [u8; BAND_BYTES];

/// A band for the second core to draw. The buffer comes back through [`DRAWN`].
struct Job {
    view: View,
    band: usize,
    pixels: &'static mut Pixels,
}
static JOBS: Channel<CriticalSectionRawMutex, Job, 1> = Channel::new();
static DRAWN: Channel<CriticalSectionRawMutex, &'static mut Pixels, 1> = Channel::new();

#[embassy_executor::task]
async fn draw_task() {
    loop {
        let Job { view, band, pixels } = JOBS.receive().await;
        view.render_band(band, pixels);
        DRAWN.send(pixels).await;
    }
}

/// Draw up to two bands at the same time, the second one on the other core.
async fn draw(view: &View, bands: [Option<usize>; 2], out: &mut [Option<&'static mut Pixels>; 2]) {
    let [here, there] = out;
    let shared = match (bands[1], there.take()) {
        (Some(band), Some(pixels)) => {
            let view = *view;
            JOBS.send(Job { view, band, pixels }).await;
            true
        }
        (_, unused) => {
            *there = unused;
            false
        }
    };
    if let (Some(band), Some(pixels)) = (bands[0], here) {
        view.render_band(band, pixels);
    }
    if shared {
        *there = Some(DRAWN.receive().await);
    }
}

#[esp_rtos::main]
async fn main(spawner: Spawner) {
    info!("=== Feed (Waveshare ESP32-S3-Touch-AMOLED-1.8) ===");

    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    // Before the second core, the external RAM and the interrupts are in use.
    let mut flash = peripherals.FLASH;
    home::menu_comes_next(flash.reborrow());
    let settings = home::read_settings(flash);

    let sw_int = SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, sw_int.software_interrupt0);

    // ── I2C: touch, IMU, codec control ────────────────────────────────────
    let mut i2c = I2c::new(
        peripherals.I2C0,
        I2cConfig::default().with_frequency(Rate::from_khz(400)),
    )
    .unwrap()
    .with_sda(peripherals.GPIO15)
    .with_scl(peripherals.GPIO14);

    let mut touch = sensors::Cst820::new();
    if !touch.init(&mut i2c) {
        warn!("CST820 touch did not answer; tapping will not work");
    }
    let mut imu = ShakeSensor::default();
    if !imu.init(&mut i2c) {
        warn!("QMI8658 IMU did not answer; tilting and shaking will not work");
    }

    let mut buttons = home::Buttons::new(peripherals.GPIO0, &mut i2c);

    // ── Audio: I2S first, because the codec needs MCLK to start ───────────
    let (_, _, ring, tx_descriptors) =
        dma_circular_buffers_chunk_size!(0, audio::DMA_BYTES, audio::DMA_CHUNK);
    let i2s_tx = I2s::new(peripherals.I2S0, peripherals.DMA_CH1, audio::i2s_config())
        .unwrap()
        .with_mclk(peripherals.GPIO16)
        .i2s_tx
        .with_bclk(peripherals.GPIO9)
        .with_ws(peripherals.GPIO45)
        .with_dout(peripherals.GPIO8)
        .build(tx_descriptors);
    spawner.spawn(audio_task(i2s_tx, ring).unwrap());
    // Let the audio task run once so the clocks are on.
    Timer::after_millis(20).await;

    // The amplifier stays off until the codec is quiet, to avoid a pop.
    let mut speaker = Level::Low;
    let mut amplifier = Output::new(peripherals.GPIO46, Level::Low, OutputConfig::default());
    match audio::init_codec(&mut i2c, &mut Delay::new(), settings.codec_volume()) {
        Ok(()) if settings.codec_volume() == 0 => {}
        Ok(()) => speaker = Level::High,
        Err(e) => warn!("ES8311 codec did not answer; no sound: {}", e),
    }
    amplifier.set_level(speaker);

    // ── QSPI display ──────────────────────────────────────────────────────
    let (rx_buffer, rx_descriptors, _, _) = dma_buffers!(256, 0);
    let dma_rx_buf = DmaRxBuf::new(rx_descriptors, rx_buffer).unwrap();

    // 8 descriptors cover 8 * 4092 = 32,736 bytes; one band is 32 * 368 * 2 = 23,552.
    static TX_DESCRIPTORS: StaticCell<[esp_hal::dma::DmaDescriptor; 8]> = StaticCell::new();
    static BOUNCE_BUF: ConstStaticCell<[u8; 256]> = ConstStaticCell::new([0; 256]);
    static BAND_BUFS: ConstStaticCell<[Pixels; 4]> = ConstStaticCell::new([[0; BAND_BYTES]; 4]);

    let spi = Spi::new(
        peripherals.SPI2,
        SpiConfig::default()
            .with_frequency(Rate::from_mhz(40))
            .with_mode(Mode::_0),
    )
    .unwrap()
    .with_sck(peripherals.GPIO11)
    .with_sio0(peripherals.GPIO4)
    .with_sio1(peripherals.GPIO5)
    .with_sio2(peripherals.GPIO6)
    .with_sio3(peripherals.GPIO7)
    .with_cs(peripherals.GPIO12)
    .with_dma(peripherals.DMA_CH0)
    .into_async();

    let device = EspHalQspiDevice {
        spi: Some(spi),
        rx_buf: Some(dma_rx_buf),
        tx_descriptors: Some(TX_DESCRIPTORS.init([esp_hal::dma::DmaDescriptor::EMPTY; 8])),
        bounce_buf: Some(BOUNCE_BUF.take()),
    };
    let bus = QspiDisplayBus::new(device, QspiConfig::default());
    let panel = Co5300::<AM178Q368448LK_178, NoResetPin, _>::new(LCDResetOption::new_software());
    let mut display = DisplayDriver::builder(bus, panel)
        .with_color_format(ColorFormat::RGB565)
        .init(&mut embassy_time::Delay)
        .await
        .unwrap();
    let [a, b, c, d] = BAND_BUFS.take().each_mut();
    let (mut sending, mut drawing) = ([Some(a), Some(b)], [Some(c), Some(d)]);

    // ── Pictures: unpack them into external RAM ──────────────────────────
    let psram = Psram::new(
        peripherals.PSRAM,
        PsramConfig {
            mode: PsramMode::OctalSpi,
            ram_frequency: SpiRamFreq::Freq80m,
            ..Default::default()
        },
    );
    let (memory, size) = psram.raw_parts();
    let unpacking = Instant::now();
    // SAFETY: this is all of the external RAM, and nothing else uses it.
    let art = Art::unpacked(unsafe { core::slice::from_raw_parts_mut(memory, size) });
    let art = art.expect("the pictures need external RAM");
    info!(
        "unpacked the pictures in {} ms",
        unpacking.elapsed().as_millis()
    );

    // ── Second core: draws half of the bands ──────────────────────────────
    static CORE1_STACK: StaticCell<Stack<8192>> = StaticCell::new();
    static CORE1: StaticCell<Executor> = StaticCell::new();
    esp_rtos::start_second_core(
        peripherals.CPU_CTRL,
        sw_int.software_interrupt1,
        CORE1_STACK.init_with(Stack::new),
        || {
            CORE1
                .init_with(Executor::new)
                .run(|s| s.spawn(draw_task().unwrap()))
        },
    );

    // ── Main loop ─────────────────────────────────────────────────────────
    let mut game = Game::new(Rng::new().random(), art, home::language(settings));
    let mut frames = 0u32;
    let mut stats_at = Instant::now();
    let mut brightness = 0;
    let mut last = Instant::now();

    loop {
        let start = Instant::now();
        let dt_ms = (start - last).as_millis().min(100) as u32;
        last = start;

        if let Some(wish) = buttons.check(&mut i2c) {
            amplifier.set_low();
            let _ = display.set_brightness(0).await;
            if wish == Wish::Menu {
                buttons.go_to_menu().await;
            }
            buttons.rest(&mut i2c).await;
            amplifier.set_level(speaker);
            // The next frame lights up the screen.
            brightness = 0;
            last = Instant::now();
            continue;
        }

        let accel = imu.read(&mut i2c).await;
        if let Some(accel) = accel {
            buttons.moved(accel);
        }
        let accel = accel.map(|[x, y, z]| Accel { x, y, z });
        if let Some(TouchEvent::Down(p)) = touch.poll(&mut i2c) {
            debug!("tap at {}", (p.x, p.y));
            buttons.touched();
            game.touch(p.x, p.y);
        }
        let update = game.update(dt_ms, accel);

        if let Some(sound) = update.play {
            info!("playing a sound for: {}", game.animal().name);
            PLAYER.signal(sound.samples());
        }

        // Draw two bands, one on each core, while the previous two are on their
        // way to the display.
        let view = game.view();
        let mut dirty = (0..BANDS).filter(|b| update.dirty_bands & (1 << b) != 0);
        let mut bands = [dirty.next(), dirty.next()];
        draw(&view, bands, &mut drawing).await;
        while bands[0].is_some() {
            core::mem::swap(&mut sending, &mut drawing);
            let ready = bands;
            bands = [dirty.next(), dirty.next()];
            let send = async {
                for (band, pixels) in ready.iter().zip(&sending) {
                    if let (Some(band), Some(pixels)) = (band, pixels) {
                        let area = Area::new(0, (band * BAND) as u16, WIDTH as u16, BAND as u16);
                        let frame = FrameControl::new_standalone();
                        display
                            .write_pixels(area, frame, &pixels[..])
                            .await
                            .unwrap();
                    }
                }
            };
            let draw = async {
                if bands[0].is_some() {
                    // Let `send` get past its short commands and into the long transfer.
                    Timer::after(SEND_SETUP).await;
                    draw(&view, bands, &mut drawing).await;
                }
            };
            join(send, draw).await;
        }
        // Lights up only now, so the panel never shows power-on noise.
        let wanted = if update.dim {
            settings.dim_light()
        } else {
            settings.light()
        };
        if brightness != wanted {
            display.set_brightness(wanted).await.unwrap();
            brightness = wanted;
        }

        // `DEFMT_LOG=info,feed=debug cargo run ...` shows these once a second.
        frames += 1;
        if stats_at.elapsed() >= Duration::from_secs(1) {
            debug!(
                "{} fps, frame {} us, IMU resets {}, accel {}",
                frames,
                start.elapsed().as_micros(),
                imu.resets,
                accel.map(|a| (a.x, a.y, a.z))
            );
            frames = 0;
            stats_at = Instant::now();
        }

        // Drawing awaits DMA, so the audio task gets its turns even if a frame runs long.
        Timer::at(start + FRAME).await;
    }
}
