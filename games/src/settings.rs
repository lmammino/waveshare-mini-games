//! What a parent can set for all games.

/// Codec volume for each level, see `audio::init_codec`. Steps of 6 dB; the
/// loudest is as loud as the speaker plays without distortion.
const VOLUMES: [u8; 6] = [0, 55, 60, 65, 70, 75];
/// Brightness of the panel for each level.
const LIGHTS: [u8; 6] = [0, 30, 80, 130, 190, 255];
/// Highest level of volume and brightness.
pub const LEVELS: u8 = 5;

const MAGIC: [u8; 4] = *b"KID2";

/// The language of the voices, in the order the games keep them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    Italian,
}

impl Language {
    pub(crate) const ALL: [Self; 2] = [Self::English, Self::Italian];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// 0 (silent) to [`LEVELS`].
    pub(crate) volume: u8,
    /// 1 to [`LEVELS`].
    pub(crate) brightness: u8,
    pub(crate) language: Language,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volume: 4,
            brightness: 4,
            language: Language::English,
        }
    }
}

impl Settings {
    /// Size when stored.
    pub const SIZE: usize = 8;

    pub fn to_bytes(self) -> [u8; Self::SIZE] {
        let [a, b, c, d] = MAGIC;
        let language = self.language as u8;
        let check = checksum(self.volume, self.brightness, language);
        [a, b, c, d, self.volume, self.brightness, language, check]
    }

    /// `None` if these are not stored settings.
    pub fn from_bytes(bytes: &[u8; Self::SIZE]) -> Option<Self> {
        let [magic @ .., volume, brightness, spoken, check] = *bytes;
        let language = *Language::ALL.get(usize::from(spoken))?;
        let valid = magic == MAGIC
            && check == checksum(volume, brightness, spoken)
            && volume <= LEVELS
            && (1..=LEVELS).contains(&brightness);
        valid.then_some(Self {
            volume,
            brightness,
            language,
        })
    }

    pub fn language(self) -> Language {
        self.language
    }

    /// For the audio codec, 0..=100. At 0 the speaker can stay off.
    pub fn codec_volume(self) -> u8 {
        VOLUMES[usize::from(self.volume)]
    }

    /// For the panel, while somebody plays.
    pub fn light(self) -> u8 {
        LIGHTS[usize::from(self.brightness)]
    }

    /// For the panel, once nobody has played for a while.
    pub fn dim_light(self) -> u8 {
        (self.light() / 5).max(10)
    }
}

fn checksum(volume: u8, brightness: u8, language: u8) -> u8 {
    0x5A ^ volume ^ brightness.rotate_left(4) ^ language.rotate_left(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_come_back_and_rubbish_does_not() {
        for (volume, language) in (0..=LEVELS).flat_map(|v| Language::ALL.map(|l| (v, l))) {
            for brightness in 1..=LEVELS {
                let settings = Settings {
                    volume,
                    brightness,
                    language,
                };
                let bytes = settings.to_bytes();
                assert_eq!(Settings::from_bytes(&bytes), Some(settings));
                for i in 0..bytes.len() {
                    let mut damaged = bytes;
                    damaged[i] ^= 1;
                    assert_eq!(Settings::from_bytes(&damaged), None);
                }
                assert!(settings.dim_light() < settings.light());
            }
        }
        assert_eq!(Settings::from_bytes(&[0xFF; 8]), None, "erased flash");
        assert_eq!(Settings::from_bytes(&[0; 8]), None);
    }
}
