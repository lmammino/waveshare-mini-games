//! Convert the pictures into packed pixels, and the sounds into packed clips.

use std::{env, fs, path::Path};

/// Size of the screen held sideways, and of a maraca; checked against `src/layout.rs` there.
const SCREEN: (usize, usize) = (448, 368);
const MARACA: (usize, usize) = (172, 344);
const SCREENS: [&str; 18] = [
    "piano-up",
    "piano-down",
    "xylophone-frame",
    "xylophone",
    "guitar",
    "bass",
    "maracas",
    "drums-frame",
    "drums",
    "bells-frame",
    "bells",
    "trumpet-up",
    "trumpet-down",
    "harp",
    "bongos-frame",
    "bongos",
    "handpan-frame",
    "handpan",
];

/// The noise of the packed names is this many times fainter than the voice (40 dB).
const NAME_NOISE: u32 = 10_000;

fn main() {
    pack_sounds();
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/pictures");
    let out = env::var("OUT_DIR").unwrap();
    // One file with everything, in the order of `Screen` in `src/pictures.rs`.
    let mut bytes = Vec::new();
    for name in SCREENS {
        let picture = read(name, SCREEN);
        for x in 0..SCREEN.0 {
            for y in 0..SCREEN.1 {
                bytes.extend(rgb565(picture[y * SCREEN.0 + x], x, y).to_be_bytes());
            }
        }
    }
    for name in ["maraca-left", "maraca-right"] {
        let picture = read(name, MARACA);
        for x in 0..MARACA.0 {
            for y in 0..MARACA.1 {
                let [r, g, b, a] = picture[y * MARACA.0 + x];
                bytes.extend(
                    [r, g, b, 255].map(|c| ((u32::from(c) * u32::from(a) + 127) / 255) as u8),
                );
            }
        }
    }
    fs::write(format!("{out}/pictures.packed"), pack::pack(&bytes)).unwrap();
}

/// `assets/sounds/piano.C4.wav` becomes `sounds/piano.C4.clip`, exactly. The
/// spoken names, such as `piano.wav`, are rounded a little.
fn pack_sounds() {
    let out = env::var("OUT_DIR").unwrap();
    for folder in ["sounds", "sounds/it"] {
        println!("cargo:rerun-if-changed=assets/{folder}");
        fs::create_dir_all(format!("{out}/{folder}")).unwrap();
        for file in fs::read_dir(format!("assets/{folder}")).unwrap() {
            let file = file.unwrap().path();
            if file.extension().is_none_or(|e| e != "wav") {
                continue;
            }
            let wav = fs::read(&file).unwrap();
            let samples = pack::wav_pcm(&wav).as_chunks::<2>().0.iter();
            let samples: Vec<i16> = samples.map(|s| i16::from_le_bytes(*s)).collect();
            let name = file.file_stem().unwrap().to_str().unwrap();
            let is_note = name.contains('.') || name == "cymbal";
            let noise = (!is_note).then_some(NAME_NOISE);
            fs::write(
                format!("{out}/{folder}/{name}.clip"),
                pack::pack_clip(&samples, noise),
            )
            .unwrap();
        }
    }
}

/// Ordered dithering hides the steps that RGB565 makes in smooth shading.
fn rgb565(p: [u8; 4], x: usize, y: usize) -> u16 {
    const BAYER: [[u16; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let d = BAYER[y % 4][x % 4];
    let [r, g, b] = [p[0], p[1], p[2]].map(u16::from);
    ((r + d / 2).min(255) >> 3) << 11 | ((g + d / 4).min(255) >> 2) << 5 | (b + d / 2).min(255) >> 3
}

fn read(name: &str, size: (usize, usize)) -> Vec<[u8; 4]> {
    let file = format!("assets/pictures/{name}.png");
    if !Path::new(&file).exists() {
        println!(
            "cargo:warning={file} is missing; run `cargo run --release --example draw-pictures` in music/"
        );
        return vec![[90, 90, 90, 255]; size.0 * size.1];
    }
    let mut reader = png::Decoder::new(std::io::BufReader::new(fs::File::open(&file).unwrap()))
        .read_info()
        .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgba, png::BitDepth::Eight),
        "{file}"
    );
    assert_eq!((info.width as usize, info.height as usize), size, "{file}");
    buf.as_chunks::<4>().0.to_vec()
}
