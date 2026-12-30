use pack::{Clip, Language, Sound};

use sprites::Sprite;

use crate::art;

/// Sample rate of the clips.
pub const SOUND_SAMPLE_RATE: u32 = 16_000;

/// Introductions per animal; their words are in `tools/gen-voices.py`.
pub const HELLOS: usize = 6;

/// Where an animal lives, which decides how the ground is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Home {
    Land,
    /// Swims: moving waves lap over its feet.
    Water,
    /// Hovers over the land.
    Air,
    /// Leaps over the waves.
    Leaping,
}

pub struct Animal {
    pub name: &'static str,
    pub(crate) sprite: &'static Sprite,
    pub(crate) home: Home,
    /// Pixels of the picture below the feet, such as a tail lying on the ground.
    pub(crate) below_feet: f32,
    /// Colours of the sky and the ground.
    pub(crate) sky: [u8; 3],
    pub(crate) ground: [u8; 3],
    /// Different introductions for each language, such as "This is a cow."
    pub(crate) hellos: [[Clip; HELLOS]; Language::COUNT],
    /// "Cow!" in each language.
    names: [Clip; Language::COUNT],
    call: Clip,
}

impl Animal {
    /// The animal's sound followed by its name.
    pub fn sound(&self, language: Language) -> Sound {
        Sound(self.call, Some(self.names[language as usize]))
    }
}

macro_rules! clip {
    ($folder:literal, $name:literal, $number:literal) => {
        Clip::new(include_bytes!(concat!(
            env!("OUT_DIR"),
            "/",
            $folder,
            "/",
            $name,
            $number,
            ".clip"
        )))
    };
}

macro_rules! hellos {
    ($folder:literal, $name:literal) => {
        [
            clip!($folder, $name, ".1"),
            clip!($folder, $name, ".2"),
            clip!($folder, $name, ".3"),
            clip!($folder, $name, ".4"),
            clip!($folder, $name, ".5"),
            clip!($folder, $name, ".6"),
        ]
    };
}

macro_rules! animal {
    ($name:literal, $sprite:ident, $home:ident, $sky:expr, $ground:expr) => {
        animal!($name, $sprite, $home, $sky, $ground, 0.0)
    };
    ($name:literal, $sprite:ident, $home:ident, $sky:expr, $ground:expr, $below_feet:expr) => {
        Animal {
            name: $name,
            sprite: &art::$sprite,
            home: Home::$home,
            below_feet: $below_feet,
            sky: $sky,
            ground: $ground,
            hellos: [hellos!("voices", $name), hellos!("voices/it", $name)],
            names: [
                clip!("voices", $name, ".name"),
                clip!("voices/it", $name, ".name"),
            ],
            call: clip!("sounds", $name, ""),
        }
    };
}

const GRASS: [u8; 3] = [126, 200, 90];
const SAND: [u8; 3] = [240, 205, 130];
const WATER: [u8; 3] = [60, 150, 225];
const SAVANNA: [u8; 3] = [225, 190, 95];
const NIGHT_GRASS: [u8; 3] = [50, 100, 85];

/// To add one, add a line here, `assets/pictures/<name>.png`, and its sounds
/// (see `tools/gen-voices.py` and `tools/gen-sounds.sh`).
pub static ANIMALS: [Animal; 25] = [
    animal!("cow", COW, Land, [135, 206, 250], GRASS),
    animal!("horse", HORSE, Land, [255, 224, 130], GRASS),
    animal!("pig", PIG, Land, [150, 225, 205], [170, 125, 90]),
    animal!("sheep", SHEEP, Land, [90, 170, 240], GRASS),
    animal!("dog", DOG, Land, [120, 200, 235], GRASS),
    animal!("cat", CAT, Land, [190, 165, 240], [235, 140, 150]),
    animal!("duck", DUCK, Water, [255, 205, 150], WATER),
    animal!("rooster", ROOSTER, Land, [255, 236, 160], SAND),
    animal!("frog", FROG, Water, [255, 190, 205], WATER),
    animal!("goat", GOAT, Land, [160, 220, 240], [150, 185, 100]),
    animal!("donkey", DONKEY, Land, [250, 200, 140], [215, 165, 95]),
    animal!("owl", OWL, Land, [60, 75, 140], NIGHT_GRASS),
    animal!("mouse", MOUSE, Land, [255, 215, 140], [225, 150, 110], 54.0),
    animal!("monkey", MONKEY, Land, [190, 230, 150], [90, 165, 85]),
    animal!("chick", CHICK, Land, [150, 215, 245], GRASS),
    animal!("bat", BAT, Air, [105, 100, 185], NIGHT_GRASS),
    animal!("fly", FLY, Air, [255, 225, 150], GRASS),
    animal!("crab", CRAB, Water, [255, 225, 165], WATER),
    animal!("elephant", ELEPHANT, Land, [255, 205, 130], [190, 175, 85]),
    animal!("giraffe", GIRAFFE, Land, [150, 215, 250], SAVANNA),
    animal!("kangaroo", KANGAROO, Land, [165, 225, 235], [215, 120, 80]),
    animal!("dolphin", DOLPHIN, Leaping, [255, 215, 190], WATER),
    animal!("badger", BADGER, Land, [200, 215, 160], [120, 160, 95]),
    animal!("bird", BIRD, Land, [255, 235, 175], GRASS),
    animal!("deer", DEER, Land, [185, 225, 215], [110, 170, 95]),
];

/// Length of a sound in milliseconds.
pub(crate) fn sound_ms(sound: Sound) -> u32 {
    sound.len() * 1000 / SOUND_SAMPLE_RATE
}

#[cfg(test)]
mod tests {
    use super::*;

    extern crate std;

    #[test]
    fn clips_are_short_audible_16k_mono() {
        for a in &ANIMALS {
            let mut clips = std::vec![(a.call, std::format!("sounds/{}", a.name), 150..4700)];
            for (folder, (hellos, name)) in ["voices", "voices/it"]
                .iter()
                .zip(a.hellos.iter().zip(a.names))
            {
                clips.push((name, std::format!("{folder}/{}.name", a.name), 250..1500));
                clips.extend(hellos.iter().zip(1..).map(|(hello, n)| {
                    (*hello, std::format!("{folder}/{}.{n}", a.name), 500..3500)
                }));
            }
            for (clip, file, length) in clips {
                let w = std::fs::read(std::format!("assets/{file}.wav")).unwrap();
                assert_eq!(
                    (&w[..4], &w[8..16]),
                    (&b"RIFF"[..], &b"WAVEfmt "[..]),
                    "{file}"
                );
                assert_eq!(u16::from_le_bytes([w[22], w[23]]), 1, "{file}: channels");
                assert_eq!(
                    u32::from_le_bytes([w[24], w[25], w[26], w[27]]),
                    SOUND_SAMPLE_RATE,
                    "{file}"
                );
                assert_eq!(u16::from_le_bytes([w[34], w[35]]), 16, "{file}: bits");
                assert!(
                    length.contains(&sound_ms(Sound(clip, None))),
                    "{file} lasts {} ms",
                    sound_ms(Sound(clip, None))
                );
                let samples: std::vec::Vec<i16> = pack::wav_pcm(&w)
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|s| i16::from_le_bytes([s[0], s[1]]))
                    .collect();
                // The voices are rounded a little to save space, the animals not at all.
                let power = |s: &mut dyn Iterator<Item = i64>| s.map(|s| s * s).sum::<i64>();
                let noise = power(
                    &mut clip
                        .samples()
                        .zip(&samples)
                        .map(|(a, &b)| i64::from(a) - i64::from(b)),
                );
                let loudest = if file.starts_with("voices") {
                    power(&mut samples.iter().map(|&s| s.into())) / 5000
                } else {
                    0
                };
                assert!(
                    clip.len() as usize == samples.len() && noise <= loudest,
                    "{file} changed when it was packed"
                );
                let peak = samples.iter().map(|s| s.unsigned_abs()).max();
                // The calls are as loud as the voices, but some have lower peaks.
                let least = if file.starts_with("voices") {
                    12_000
                } else {
                    8_000
                };
                assert!(peak > Some(least), "{file} is too quiet: {peak:?}");
            }
        }
    }
}
