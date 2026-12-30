//! Pictures and the code that draws them stretched, leaning and smooth.
//!
//! Build scripts turn the PNG files into packed sprites, and the WAV files into
//! packed clips (feature `write`).

#![cfg_attr(not(feature = "write"), no_std)]

#[cfg(feature = "write")]
mod write;
#[cfg(feature = "write")]
pub use write::{pack_pictures, pack_sounds};

/// Width of the screen, and height of the bands it is drawn in.
pub const WIDTH: usize = 368;
pub const BAND: usize = 32;

pub struct Sprite {
    pub width: usize,
    pub height: usize,
    /// Where its top left corner was in the picture file, which had more empty space around it.
    pub crop: (i16, i16),
    /// First and one-past-last visible column of each row.
    pub spans: &'static [(u16, u16)],
    /// Where its pixels start in [`Pixels`].
    pub start: usize,
}

/// The pixels of all sprites of a game: premultiplied RGBA. The outermost ones of each are transparent.
#[derive(Clone, Copy)]
pub struct Pixels(&'static [u32]);

impl Pixels {
    /// Bytes of memory needed for this many pixels, wherever it starts.
    pub const fn memory(pixels: usize) -> usize {
        pixels * 4 + 3
    }

    /// Unpack the pictures. Returns `None` if the memory is smaller than [`Pixels::memory`].
    pub fn unpacked(packed: &[u8], pixels: usize, memory: &'static mut [u8]) -> Option<Self> {
        // SAFETY: any bit pattern is a valid u32.
        let (_, words, _) = unsafe { memory.align_to_mut::<u32>() };
        let words = words.get_mut(..pixels)?;
        // SAFETY: these are the same bytes, and any bit pattern is a valid u8.
        let bytes =
            unsafe { core::slice::from_raw_parts_mut(words.as_mut_ptr().cast(), pixels * 4) };
        pack::unpack(packed, bytes).then_some(Self(words))
    }
}

/// How a sprite is drawn. Its bottom centre stands at `(x, y)`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    /// Screen pixels per sprite pixel.
    pub sx: f32,
    pub sy: f32,
    /// Sideways shift per pixel of height.
    pub lean: f32,
}

const ONE: f32 = 65536.0;

impl Sprite {
    /// Screen rows covered in this pose, as `top..bottom`; may lie off screen.
    pub fn rows(&self, p: &Pose) -> (i32, i32) {
        (
            libm::floorf(p.y - self.height as f32 * p.sy) as i32,
            libm::ceilf(p.y) as i32 + 1,
        )
    }

    /// Draw the part within pixel rows `top..top + BAND` into `out` (big-endian RGB565).
    pub fn draw(&self, pixels: Pixels, p: &Pose, top: usize, out: &mut [u8]) {
        if p.sx < 0.02 || p.sy < 0.02 {
            return;
        }
        let pixels = &pixels.0[self.start..][..self.width * self.height];
        let (from, to) = self.rows(p);
        let step = (ONE / p.sx) as i32;
        for y in from.max(top as i32)..to.min((top + BAND) as i32) {
            let up = p.y - y as f32;
            let v = self.height as f32 - up / p.sy;
            if v < 0.0 || v >= (self.height - 1) as f32 {
                continue;
            }
            let (row, fy) = (v as usize, ((v - v as usize as f32) * 256.0) as u32);
            let (a, b) = (self.spans[row], self.spans[row + 1]);
            // One column earlier, because a pixel also blends with its right neighbour.
            let (first, last) = (a.0.min(b.0).saturating_sub(1), a.1.max(b.1));
            if first >= last {
                continue;
            }
            let origin = p.x + up * p.lean - self.width as f32 / 2.0 * p.sx;
            let x0 = (libm::ceilf(origin + f32::from(first) * p.sx) as i32).max(0);
            let x1 = (libm::ceilf(origin + f32::from(last) * p.sx) as i32).min(WIDTH as i32);
            if x0 >= x1 {
                continue;
            }
            let mut u = ((x0 as f32 - origin) / p.sx * ONE) as i32;
            let upper = &pixels[row * self.width..][..self.width];
            let lower = &pixels[(row + 1) * self.width..][..self.width];
            let line = (y as usize - top) * WIDTH;
            for px in out[(line + x0 as usize) * 2..(line + x1 as usize) * 2]
                .as_chunks_mut::<2>()
                .0
            {
                let (i, fx) = ((u >> 16) as usize, (u as u32 >> 8) & 0xFF);
                u += step;
                if i + 1 >= self.width {
                    break;
                }
                // Often nothing has to be mixed, because the sprite stands still in its own size.
                let c = if fx | fy == 0 {
                    upper[i]
                } else {
                    mix4(upper[i], upper[i + 1], lower[i], lower[i + 1], fx, fy)
                };
                match c >> 24 {
                    0 => {}
                    255 => px.copy_from_slice(
                        &rgb565(c & 0xFF, (c >> 8) & 0xFF, (c >> 16) & 0xFF).to_be_bytes(),
                    ),
                    alpha => {
                        let under = u32::from(u16::from_be_bytes([px[0], px[1]]));
                        let keep = 255 - alpha;
                        let r = (c & 0xFF) + (((under >> 11) * 527 + 23) >> 6) * keep / 255;
                        let g = ((c >> 8) & 0xFF)
                            + (((under >> 5 & 0x3F) * 259 + 33) >> 6) * keep / 255;
                        let b =
                            ((c >> 16) & 0xFF) + (((under & 0x1F) * 527 + 23) >> 6) * keep / 255;
                        px.copy_from_slice(
                            &rgb565(r.min(255), g.min(255), b.min(255)).to_be_bytes(),
                        );
                    }
                }
            }
        }
    }
}

/// Blend four neighbouring pixels, two colour channels at a time; `fx` and `fy` are 0..256.
#[inline(always)]
fn mix4(a: u32, b: u32, c: u32, d: u32, fx: u32, fy: u32) -> u32 {
    if a == b && c == d && a == c {
        return a;
    }
    const M: u32 = 0x00FF_00FF;
    let wd = (fx * fy) >> 8;
    let (wb, wc) = (fx - wd, fy - wd);
    let wa = 256 - wb - wc - wd;
    let low = ((a & M) * wa + (b & M) * wb + (c & M) * wc + (d & M) * wd) >> 8;
    let high =
        ((a >> 8) & M) * wa + ((b >> 8) & M) * wb + ((c >> 8) & M) * wc + ((d >> 8) & M) * wd;
    (low & M) | (high & !M)
}

#[inline(always)]
pub fn rgb565(r: u32, g: u32, b: u32) -> u16 {
    ((r >> 3) << 11 | (g >> 2) << 5 | b >> 3) as u16
}
