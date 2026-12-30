//! Converts `assets/menu.png` to big-endian RGB565, and `assets/glyphs.png` to
//! one byte of opacity per pixel.

use std::{env, fs};

fn main() {
    println!("cargo::rerun-if-changed=assets");
    let out = env::var("OUT_DIR").unwrap();
    let menu = read("menu", (368, 448));
    let pixels = menu.iter().enumerate().flat_map(|(i, p)| {
        // Ordered dithering hides the steps that RGB565 makes in smooth shading.
        const BAYER: [[u16; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
        let d = BAYER[i / 368 % 4][i % 368 % 4];
        let [r, g, b] = p.map(u16::from);
        // Black stays black, so that those pixels are really off.
        let d = if [r, g, b] == [0; 3] { 0 } else { d };
        let c = ((r + d / 2).min(255) >> 3) << 11
            | ((g + d / 4).min(255) >> 2) << 5
            | (b + d / 2).min(255) >> 3;
        c.to_be_bytes()
    });
    fs::write(format!("{out}/menu.rgb565"), pixels.collect::<Vec<_>>()).unwrap();
    let glyphs = read("glyphs", (312, 32));
    fs::write(
        format!("{out}/glyphs.alpha"),
        glyphs.iter().map(|p| p[0]).collect::<Vec<_>>(),
    )
    .unwrap();
}

fn read(name: &str, size: (u32, u32)) -> Vec<[u8; 3]> {
    let file = std::io::BufReader::new(fs::File::open(format!("assets/{name}.png")).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgb, png::BitDepth::Eight),
        "{name}"
    );
    assert_eq!((info.width, info.height), size, "{name}");
    buf.as_chunks::<3>().0.to_vec()
}
