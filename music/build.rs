//! Convert the pictures into packed pixels.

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

fn main() {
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
