//! Who is hungry, and what there is to eat.

use pack::{Clip, Language, Sound};
use sprites::Sprite;

use crate::art;

/// Sample rate of the clips.
pub const SOUND_SAMPLE_RATE: u32 = 16_000;

pub struct Animal {
    pub name: &'static str,
    pub(crate) face: &'static Sprite,
    /// Middle of the mouth and half its width, in pixels of the picture file.
    pub(crate) mouth: (f32, f32, f32),
    /// Colour of the wall behind it.
    pub(crate) wall: [u8; 3],
    /// "The cow is hungry!"
    hungry: [[Clip; 2]; Language::COUNT],
}

pub struct Food {
    pub name: &'static str,
    pub(crate) picture: &'static Sprite,
    pub(crate) crumbs: [u8; 3],
    /// The sound of eating it, and "Yum! Banana!"
    pub(crate) bites: Clip,
    yum: [[Clip; 2]; Language::COUNT],
}

impl Animal {
    pub(crate) fn hungry(&self, language: Language) -> &[Clip; 2] {
        &self.hungry[language as usize]
    }
}

impl Food {
    pub(crate) fn yum(&self, language: Language) -> &[Clip; 2] {
        &self.yum[language as usize]
    }
}

macro_rules! clip {
    ($file:expr) => {
        Clip::new(include_bytes!(concat!(
            env!("OUT_DIR"),
            "/",
            $file,
            ".clip"
        )))
    };
}

/// Both variants of a sentence, in each language.
macro_rules! voices {
    ($name:literal) => {
        [
            [
                clip!(concat!("voices/", $name, ".1")),
                clip!(concat!("voices/", $name, ".2")),
            ],
            [
                clip!(concat!("voices/it/", $name, ".1")),
                clip!(concat!("voices/it/", $name, ".2")),
            ],
        ]
    };
}

macro_rules! animal {
    ($name:literal, $face:ident, $mouth:expr, $wall:expr) => {
        Animal {
            name: $name,
            face: &art::$face,
            mouth: $mouth,
            wall: $wall,
            hungry: voices!($name),
        }
    };
}

macro_rules! food {
    ($name:literal, $picture:ident, $bites:literal, $crumbs:expr) => {
        Food {
            name: $name,
            picture: &art::$picture,
            crumbs: $crumbs,
            bites: clip!(concat!("sounds/", $bites)),
            yum: voices!($name),
        }
    };
}

/// To add one, add a line here, its picture, and its sentences in `tools/gen-voices.py`.
pub static ANIMALS: [Animal; 9] = [
    animal!("cow", COW, (128.0, 201.0, 34.0), [170, 220, 170]),
    animal!("pig", PIG, (128.0, 213.0, 28.0), [165, 215, 240]),
    animal!("dog", DOG, (128.0, 212.0, 30.0), [250, 215, 130]),
    animal!("cat", CAT, (128.0, 202.0, 38.0), [175, 205, 245]),
    animal!("monkey", MONKEY, (128.0, 184.0, 34.0), [190, 230, 150]),
    animal!("rabbit", RABBIT, (128.0, 206.0, 29.0), [250, 195, 205]),
    animal!("bear", BEAR, (128.0, 190.0, 29.0), [200, 225, 235]),
    animal!("lion", LION, (128.0, 198.0, 28.0), [155, 220, 210]),
    animal!("panda", PANDA, (128.0, 191.0, 30.0), [185, 225, 165]),
];

pub static FOODS: [Food; 12] = [
    food!("apple", APPLE, "crunch", [255, 240, 200]),
    food!("banana", BANANA, "munch", [255, 235, 150]),
    food!("carrot", CARROT, "crunch", [255, 140, 50]),
    food!("strawberry", STRAWBERRY, "munch", [240, 40, 80]),
    food!("watermelon", WATERMELON, "munch", [240, 50, 80]),
    food!("bread", BREAD, "munch", [235, 185, 120]),
    food!("cheese", CHEESE, "munch", [255, 220, 60]),
    food!("cookie", COOKIE, "crunch", [215, 160, 120]),
    food!("corn", CORN, "crunch", [255, 205, 50]),
    food!("broccoli", BROCCOLI, "crunch", [40, 170, 110]),
    food!("pear", PEAR, "crunch", [210, 220, 60]),
    food!("orange", ORANGE, "munch", [255, 160, 40]),
];

/// Said when everything is eaten, and when the animal is touched.
pub(crate) static THANKS: [[Clip; 3]; Language::COUNT] = [
    [
        clip!("voices/thanks.1"),
        clip!("voices/thanks.2"),
        clip!("voices/thanks.3"),
    ],
    [
        clip!("voices/it/thanks.1"),
        clip!("voices/it/thanks.2"),
        clip!("voices/it/thanks.3"),
    ],
];
pub(crate) static MORE: [[Clip; 3]; Language::COUNT] = [
    [
        clip!("voices/more.1"),
        clip!("voices/more.2"),
        clip!("voices/more.3"),
    ],
    [
        clip!("voices/it/more.1"),
        clip!("voices/it/more.2"),
        clip!("voices/it/more.3"),
    ],
];

/// Length of a sound in milliseconds.
pub(crate) fn sound_ms(sound: Sound) -> u32 {
    sound.len() * 1000 / SOUND_SAMPLE_RATE
}
