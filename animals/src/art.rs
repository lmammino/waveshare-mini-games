//! The pictures in `assets/pictures`, packed by `build.rs`.

use sprites::{Pixels, Sprite};

include!(concat!(env!("OUT_DIR"), "/sprites.rs"));
static PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sprites.packed"));

/// All pictures, unpacked.
#[derive(Clone, Copy)]
pub struct Art(pub(crate) Pixels);

impl Art {
    /// Bytes of memory that the pictures need, wherever it starts.
    pub const MEMORY: usize = Pixels::memory(PIXELS);

    /// Unpack the pictures. Returns `None` if the memory is smaller than [`Art::MEMORY`].
    pub fn unpacked(memory: &'static mut [u8]) -> Option<Self> {
        Pixels::unpacked(PACKED, PIXELS, memory).map(Self)
    }
}
