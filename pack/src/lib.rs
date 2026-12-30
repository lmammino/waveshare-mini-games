//! Lossless packing of pictures and sounds, so that all games fit in flash together.
//!
//! Build scripts pack (feature `write`), the games unpack: pictures all at once
//! into external RAM with [`unpack`], sounds sample by sample with [`Clip`].

#![no_std]

#[cfg(feature = "write")]
extern crate alloc;

mod clip;
mod sound;
#[cfg(feature = "write")]
pub use clip::pack_clip;
pub use clip::{Clip, Samples};
pub use sound::{Language, Sound, SoundSamples};

use miniz_oxide::inflate::{
    TINFLStatus,
    core::{
        DecompressorOxide, decompress, inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF,
    },
};

/// Pack bytes for [`unpack`].
#[cfg(feature = "write")]
pub fn pack(bytes: &[u8]) -> alloc::vec::Vec<u8> {
    miniz_oxide::deflate::compress_to_vec(bytes, 9)
}

/// Unpack into `out`, which must have exactly the original size. Returns whether that worked.
/// Uses about 11 KB of stack.
pub fn unpack(packed: &[u8], out: &mut [u8]) -> bool {
    let mut state = DecompressorOxide::new();
    let flags = TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    let (status, _, written) = decompress(&mut state, packed, out, 0, flags);
    status == TINFLStatus::Done && written == out.len()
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
