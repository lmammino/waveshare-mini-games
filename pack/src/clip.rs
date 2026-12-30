//! Sound clips packed like FLAC does it: predict each sample from the ones
//! before, and store the error in Rice code (the high part as that many zeros
//! and a one, then the low `k` bits).
//!
//! A clip is the number of samples (u32, little-endian) and then a stream of
//! bits. Every [`BLOCK`] samples start with 2 bits for the order of the
//! predictor, 4 bits for `k` and 4 bits for `rough`: the errors are stored in
//! steps of `1 << rough`. With 0 the samples come back exactly.

const BLOCK: u32 = 256;

/// A packed clip of 16-bit mono sound.
#[derive(Clone, Copy, Debug)]
pub struct Clip(&'static [u8]);

impl Clip {
    /// Takes the output of `pack_clip`.
    pub const fn new(packed: &'static [u8]) -> Self {
        assert!(packed.len() >= 4);
        Self(packed)
    }

    /// Number of samples.
    pub const fn len(&self) -> u32 {
        u32::from_le_bytes([self.0[0], self.0[1], self.0[2], self.0[3]])
    }

    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub const fn samples(&self) -> Samples {
        Samples {
            bits: Bits {
                bytes: self.0.split_at(4).1,
                at: 0,
            },
            left: self.len(),
            in_block: 0,
            order: 0,
            k: 0,
            rough: 0,
            past: [0; 3],
        }
    }
}

/// Clips are the same if they are stored in the same place.
impl PartialEq for Clip {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(self.0, other.0)
    }
}
impl Eq for Clip {}

/// What the sample after `past` (latest first) should be, if things go on as they are.
fn predict(order: u32, [a, b, c]: [i32; 3]) -> i32 {
    match order {
        0 => 0,
        1 => a,
        // Wrapping, because the samples of a damaged clip can be anything.
        2 => a.wrapping_mul(2).wrapping_sub(b),
        _ => a.wrapping_sub(b).wrapping_mul(3).wrapping_add(c),
    }
}

/// Unpacks a [`Clip`] while it plays. A clone goes on from the same place.
#[derive(Clone)]
pub struct Samples {
    bits: Bits,
    left: u32,
    /// Samples until the next block header.
    in_block: u32,
    order: u32,
    k: u32,
    rough: u32,
    past: [i32; 3],
}

impl Iterator for Samples {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        self.left = self.left.checked_sub(1)?;
        if self.in_block == 0 {
            self.in_block = BLOCK;
            self.order = self.bits.take(2);
            self.k = self.bits.take(4);
            self.rough = self.bits.take(4);
        }
        self.in_block -= 1;
        let high = self.bits.zeros();
        let folded = high << self.k | self.bits.take(self.k);
        let error = (folded >> 1) as i32 ^ -((folded & 1) as i32);
        let sample = predict(self.order, self.past).wrapping_add(error << self.rough);
        self.past = [sample, self.past[0], self.past[1]];
        Some(sample.clamp(i16::MIN.into(), i16::MAX.into()) as i16)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left as usize, Some(self.left as usize))
    }
}

#[derive(Clone)]
struct Bits {
    bytes: &'static [u8],
    /// Position in bits.
    at: usize,
}

impl ExactSizeIterator for Samples {}

impl Bits {
    /// At least the next 24 bits, at the top of the word. Past the end there are only ones.
    fn peek(&self) -> u32 {
        let from = self.at / 8;
        let word = match self.bytes.get(from..from + 4) {
            Some(b) => u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
            None => (from..from + 4).fold(0, |w, i| {
                w << 8 | u32::from(*self.bytes.get(i).unwrap_or(&0xFF))
            }),
        };
        word << (self.at % 8)
    }

    /// `n` is at most 15.
    fn take(&mut self, n: u32) -> u32 {
        let word = self.peek();
        self.at += n as usize;
        // In two steps, because shifting by 32 is not allowed.
        word >> 1 >> (31 - n)
    }

    /// Count zeros up to the next one, and skip that too.
    fn zeros(&mut self) -> u32 {
        let mut count = 0;
        loop {
            let n = self.peek().leading_zeros();
            if n < 24 {
                self.at += n as usize + 1;
                return count + n;
            }
            self.at += 24;
            count += 24;
        }
    }
}

/// Pack 16-bit samples for [`Clip`].
///
/// Without `fainter` they come back exactly. With it they are rounded to save
/// space: the noise this makes has at least that many times less power than
/// the sound around it (1000 is 30 dB).
#[cfg(feature = "write")]
pub fn pack_clip(samples: &[i16], fainter: Option<u32>) -> alloc::vec::Vec<u8> {
    use alloc::vec::Vec;

    let mut bits: Vec<bool> = Vec::new();
    let mut put = |value: u32, n: u32| bits.extend((0..n).rev().map(|i| value >> i & 1 != 0));
    let mut past = [0i32; 3];
    for block in samples.chunks(BLOCK as usize) {
        // Rounding to steps of `s` makes noise with a power of `s * s / 12`.
        let power = block
            .iter()
            .map(|&s| i64::from(s).pow(2) as u64)
            .sum::<u64>()
            / block.len() as u64;
        let fits =
            |rough: &u32| fainter.is_some_and(|f| (u64::from(f) << (2 * rough)) <= 12 * power);
        let rough = (1..12).take_while(fits).last().unwrap_or(0);
        // Predict from what will be unpacked, so that the rounding doesn't add up.
        let folded = |order: u32| -> (Vec<u32>, [i32; 3]) {
            let mut past = past;
            let errors = block.iter().map(|&s| {
                let expected = predict(order, past);
                let error = (i32::from(s) - expected + (1 << rough >> 1)) >> rough;
                past = [expected + (error << rough), past[0], past[1]];
                (error << 1 ^ error >> 31) as u32
            });
            (errors.collect(), past)
        };
        let cost = |errors: &[u32], k: u32| errors.iter().map(|e| (e >> k) + 1 + k).sum::<u32>();
        let tried: Vec<_> = (0..4).map(folded).collect();
        let (_, order, k) = (0..4)
            .flat_map(|o| (0..16).map(move |k| (o, k)))
            .map(|(o, k)| (cost(&tried[o].0, k), o, k))
            .min()
            .unwrap();
        put(order as u32, 2);
        put(k, 4);
        put(rough, 4);
        for &e in &tried[order].0 {
            for _ in 0..e >> k {
                put(0, 1);
            }
            put(1, 1);
            put(e & ((1 << k) - 1), k);
        }
        past = tried[order].1;
    }
    let mut out = (samples.len() as u32).to_le_bytes().to_vec();
    out.extend(bits.chunks(8).map(|b| {
        b.iter()
            .enumerate()
            .fold(0u8, |byte, (i, &bit)| byte | u8::from(bit) << (7 - i))
    }));
    out
}

#[cfg(all(test, feature = "write"))]
mod tests {
    use super::*;
    use alloc::{vec, vec::Vec};

    fn there_and_back(samples: &[i16]) -> usize {
        let packed = pack_clip(samples, None);
        let size = packed.len();
        let clip = Clip::new(packed.leak());
        assert_eq!(clip.len() as usize, samples.len());
        assert_eq!(clip.samples().collect::<Vec<_>>(), samples);
        size
    }

    #[test]
    fn clips_come_back_exactly() {
        there_and_back(&[]);
        there_and_back(&[-1]);
        there_and_back(&vec![0; 1000]);
        // The largest jumps there are, alone and all the time.
        there_and_back(&[i16::MIN, i16::MAX, i16::MIN, i16::MIN, i16::MAX]);
        there_and_back(
            &(0..5000)
                .map(|i| if i % 700 == 0 { i16::MIN } else { 1 })
                .collect::<Vec<_>>(),
        );
        let mut x = 1u32;
        let noise: Vec<i16> = (0..5000)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 16) as i16
            })
            .collect();
        there_and_back(&noise);
        let smooth: Vec<i16> = (0..5000)
            .map(|i| ((i % 400 - 200i32).pow(2) / 2) as i16)
            .collect();
        assert!(there_and_back(&smooth) < 5000);
    }

    #[test]
    fn rounding_saves_space_and_stays_faint() {
        // Loud and quiet by turns, up to the largest samples there are.
        let mut x = 1u32;
        let sound: Vec<i16> = (0..20_000i32)
            .map(|i| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let wave = ((i % 100 - 50).abs() - 25) * 1310 + (x >> 22) as i32 - 512;
                (wave / if i / 2000 % 2 == 0 { 1 } else { 50 }).clamp(-32768, 32767) as i16
            })
            .collect();
        let packed = pack_clip(&sound, Some(1000));
        assert!(packed.len() * 4 < pack_clip(&sound, None).len() * 3);
        let back: Vec<i16> = Clip::new(packed.leak()).samples().collect();
        assert_eq!(back.len(), sound.len());
        let power = |s: &mut dyn Iterator<Item = i64>| s.map(|s| s * s).sum::<i64>();
        for (a, b) in sound.chunks(256).zip(back.chunks(256)) {
            let noise = power(&mut a.iter().zip(b).map(|(&a, &b)| i64::from(a) - i64::from(b)));
            // A little more is allowed: how the noise falls is chance.
            assert!(noise * 700 <= power(&mut a.iter().map(|&s| i64::from(s))));
        }
    }

    #[test]
    fn a_damaged_clip_still_ends() {
        let mut packed = pack_clip(&[1000; 600], None);
        packed.truncate(20);
        assert_eq!(Clip::new(packed.leak()).samples().count(), 600);
    }

    #[test]
    fn pictures_come_back_exactly() {
        let picture: Vec<u8> = (0..100_000u32).map(|i| (i / 300 * 7) as u8).collect();
        let packed = crate::pack(&picture);
        assert!(packed.len() < picture.len() / 10);
        let mut out = vec![0; picture.len()];
        assert!(crate::unpack(&packed, &mut out) && out == picture);
        assert!(
            !crate::unpack(&packed[..packed.len() / 2], &mut out),
            "half a file"
        );
        assert!(!crate::unpack(&packed, &mut out[1..]), "too small");
    }
}
