/// Sample rate of the voice clips: 16-bit mono PCM in a WAV container.
pub const VOICE_SAMPLE_RATE: u32 = 16_000;

pub struct SandColor {
    pub name: &'static str,
    /// RGB565 shades, so neighbouring grains can be told apart.
    pub shades: [u16; 4],
    /// WAV files with the spoken name: English and Italian.
    pub voices: [&'static [u8]; 2],
}

macro_rules! color {
    ($name:literal, $r:literal, $g:literal, $b:literal) => {
        SandColor {
            name: $name,
            shades: shades($r, $g, $b),
            voices: [
                include_bytes!(concat!("../assets/voices/", $name, ".wav")),
                include_bytes!(concat!("../assets/voices/it/", $name, ".wav")),
            ],
        }
    };
}

/// Colours in the order shaking steps through them. To add one, add a line
/// here and its name to `tools/gen-voices.py`.
pub static COLORS: [SandColor; 8] = [
    color!("red", 240, 24, 24),
    color!("orange", 255, 125, 0),
    color!("yellow", 255, 225, 0),
    color!("green", 20, 190, 45),
    color!("blue", 25, 85, 255),
    color!("purple", 145, 40, 225),
    color!("pink", 255, 105, 180),
    color!("white", 250, 250, 250),
];

const fn shades(r: u32, g: u32, b: u32) -> [u16; 4] {
    [
        rgb565(r, g, b, 100),
        rgb565(r, g, b, 90),
        rgb565(r, g, b, 80),
        rgb565(r, g, b, 68),
    ]
}

const fn rgb565(r: u32, g: u32, b: u32, percent: u32) -> u16 {
    let (r, g, b) = (r * percent / 100, g * percent / 100, b * percent / 100);
    ((r >> 3) << 11 | (g >> 2) << 5 | b >> 3) as u16
}

/// The samples of a 16-bit mono WAV file as little-endian bytes; empty if malformed.
pub fn wav_pcm(wav: &[u8]) -> &[u8] {
    let mut rest = wav.get(12..).unwrap_or(&[]);
    while let Some((head, body)) = rest.split_at_checked(8) {
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if &head[..4] == b"data" {
            return &body[..len.min(body.len()) & !1];
        }
        rest = body.get(len.saturating_add(len & 1)..).unwrap_or(&[]);
    }
    &[]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voices_are_short_audible_16k_mono() {
        for (c, w) in COLORS.iter().flat_map(|c| c.voices.map(|w| (c, w))) {
            assert_eq!(
                (&w[..4], &w[8..16]),
                (&b"RIFF"[..], &b"WAVEfmt "[..]),
                "{}",
                c.name
            );
            assert_eq!(
                u16::from_le_bytes([w[22], w[23]]),
                1,
                "{}: channels",
                c.name
            );
            assert_eq!(
                u32::from_le_bytes([w[24], w[25], w[26], w[27]]),
                VOICE_SAMPLE_RATE,
                "{}",
                c.name
            );
            assert_eq!(u16::from_le_bytes([w[34], w[35]]), 16, "{}: bits", c.name);

            let pcm = wav_pcm(w);
            let ms = pcm.len() as u32 / 2 * 1000 / VOICE_SAMPLE_RATE;
            assert!((200..1500).contains(&ms), "{} lasts {ms} ms", c.name);
            let peak = pcm
                .as_chunks::<2>()
                .0
                .iter()
                .map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs())
                .max();
            assert!(peak > Some(20_000), "{} is too quiet: {peak:?}", c.name);
        }
    }
}
