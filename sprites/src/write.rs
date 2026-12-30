//! The half that runs in build scripts, from the folder of the game.

use std::{env, fmt::Write, fs, path::Path};

/// Pack `assets/pictures/*.png` into `sprites.packed`: cropped, with a transparent
/// border, as premultiplied RGBA. `sprites.rs` says what is where.
pub fn pack_pictures() {
    let out = env::var("OUT_DIR").unwrap();
    println!("cargo::rerun-if-changed=assets/pictures");
    let mut code = String::new();
    let mut all = Vec::new();
    let mut files: Vec<_> = fs::read_dir("assets/pictures")
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    for file in files
        .iter()
        .filter(|f| f.extension().is_some_and(|e| e == "png"))
    {
        let name = file.file_stem().unwrap().to_str().unwrap();
        let (w, h, crop, pixels) = sprite(file);
        // Per row, the columns between the first and last visible pixel.
        let spans: Vec<(usize, usize)> = pixels
            .chunks_exact(w)
            .map(|row| {
                let first = row.iter().position(|p| p[3] > 0).unwrap_or(w);
                (
                    first,
                    row.iter()
                        .rposition(|p| p[3] > 0)
                        .map_or(first, |last| last + 1),
                )
            })
            .collect();
        writeln!(
            code,
            "pub static {}: Sprite = Sprite {{ width: {w}, height: {h}, crop: {crop:?}, spans: &{spans:?}, start: {} }};",
            name.to_uppercase(),
            all.len() / 4
        )
        .unwrap();
        all.extend_from_slice(pixels.as_flattened());
    }
    writeln!(
        code,
        "/// Pixels in all sprites together.\nconst PIXELS: usize = {};",
        all.len() / 4
    )
    .unwrap();
    fs::write(format!("{out}/sprites.packed"), pack::pack(&all)).unwrap();
    fs::write(format!("{out}/sprites.rs"), code).unwrap();
}

/// `assets/voices/cow.1.wav` becomes `voices/cow.1.clip`. The Italian ones are in `voices/it`.
///
/// `voice_noise` is `fainter` of [`pack::pack_clip`] for the voices; the other sounds stay exact.
pub fn pack_sounds(voice_noise: Option<u32>) {
    let out = env::var("OUT_DIR").unwrap();
    for folder in ["voices", "voices/it", "sounds"] {
        println!("cargo::rerun-if-changed=assets/{folder}");
        fs::create_dir_all(format!("{out}/{folder}")).unwrap();
        for file in fs::read_dir(format!("assets/{folder}"))
            .unwrap()
            .map(|e| e.unwrap().path())
        {
            if file.extension().is_some_and(|e| e == "wav") {
                let wav = fs::read(&file).unwrap();
                let samples: Vec<i16> = pack::wav_pcm(&wav)
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|s| i16::from_le_bytes(*s))
                    .collect();
                let name = file.file_stem().unwrap().to_str().unwrap();
                fs::write(
                    format!("{out}/{folder}/{name}.clip"),
                    pack::pack_clip(&samples, voice_noise.filter(|_| folder != "sounds")),
                )
                .unwrap();
            }
        }
    }
}

fn sprite(file: &Path) -> (usize, usize, (i32, i32), Vec<[u8; 4]>) {
    let mut reader = png::Decoder::new(std::io::BufReader::new(fs::File::open(file).unwrap()))
        .read_info()
        .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgba, png::BitDepth::Eight),
        "{file:?}"
    );
    let (w, h) = (info.width as usize, info.height as usize);
    let at = |x: usize, y: usize| -> [u8; 4] { buf[(y * w + x) * 4..][..4].try_into().unwrap() };

    // Ignore nearly invisible pixels when cropping, so that the feet touch the ground.
    let seen = |x, y| at(x, y)[3] > 24;
    let left = (0..w).find(|&x| (0..h).any(|y| seen(x, y))).unwrap();
    let right = (0..w).rfind(|&x| (0..h).any(|y| seen(x, y))).unwrap();
    let top = (0..h).find(|&y| (0..w).any(|x| seen(x, y))).unwrap();
    let bottom = (0..h).rfind(|&y| (0..w).any(|x| seen(x, y))).unwrap();

    let (cw, ch) = (right - left + 3, bottom - top + 3);
    let mut pixels = vec![[0u8; 4]; cw * ch];
    for y in top..=bottom {
        for x in left..=right {
            let [r, g, b, a] = at(x, y);
            let mul = |c: u8| ((c as u32 * a as u32 + 127) / 255) as u8;
            pixels[(y - top + 1) * cw + x - left + 1] = [mul(r), mul(g), mul(b), a];
        }
    }
    (cw, ch, (left as i32 - 1, top as i32 - 1), pixels)
}
