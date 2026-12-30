//! What the games play: one or two clips, and the language they are spoken in.

use crate::{Clip, Samples};

/// The language of the voices. Clips in both languages are kept in this order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Italian,
}

impl Language {
    pub const COUNT: usize = 2;
}

/// One clip, or two in a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sound(pub Clip, pub Option<Clip>);

impl Sound {
    pub fn samples(self) -> SoundSamples {
        SoundSamples {
            now: self.0.samples(),
            then: self.1,
        }
    }

    /// Number of samples.
    pub fn len(self) -> u32 {
        self.0.len() + self.1.map_or(0, |clip| clip.len())
    }

    pub fn is_empty(self) -> bool {
        self.len() == 0
    }
}

/// Unpacks a [`Sound`] while it plays.
pub struct SoundSamples {
    now: Samples,
    then: Option<Clip>,
}

impl Iterator for SoundSamples {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        self.now.next().or_else(|| {
            self.now = self.then.take()?.samples();
            self.now.next()
        })
    }
}
