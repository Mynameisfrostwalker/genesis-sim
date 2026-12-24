//! Deterministic, zero-dependency, lossless-serializable PRNG (`SplitMix64` + `Xoshiro256StarStar`).
//!
//! Guarantees identical simulation traces across native Windows, Linux, WASM, and Save -> Reload.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimRng {
    pub seed: u64,
    pub state: [u64; 4],
}

impl SimRng {
    pub fn from_seed(seed: u64) -> Self {
        let mut sm = if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed };
        let mut s = [0u64; 4];
        for slot in &mut s {
            sm = sm.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = sm;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            *slot = z ^ (z >> 31);
        }
        Self { seed, state: s }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let result = self.state[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.state[1] << 17;
        self.state[2] ^= self.state[0];
        self.state[3] ^= self.state[1];
        self.state[1] ^= self.state[2];
        self.state[0] ^= self.state[3];
        self.state[2] ^= t;
        self.state[3] = self.state[3].rotate_left(45);
        result
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// Uniform integer in `[min, max_exclusive)`. Returns `min` if `max_exclusive <= min`.
    #[inline]
    pub fn gen_range_u32(&mut self, min: u32, max_exclusive: u32) -> u32 {
        if max_exclusive <= min {
            return min;
        }
        let span = (max_exclusive - min) as u64;
        min + (self.next_u64() % span) as u32
    }

    /// Uniform integer in `[min, max_inclusive]`.
    #[inline]
    pub fn gen_inclusive_i32(&mut self, min: i32, max_inclusive: i32) -> i32 {
        if max_inclusive <= min {
            return min;
        }
        let span = (max_inclusive as i64 - min as i64 + 1) as u64;
        (min as i64 + (self.next_u64() % span) as i64) as i32
    }

    /// Uniform index in `[0, len)`. Returns `0` if `len == 0`.
    #[inline]
    pub fn gen_range_usize(&mut self, len: usize) -> usize {
        if len <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % len
    }

    /// Uniform float in `[0.0, 1.0)`.
    #[inline]
    pub fn gen_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u64 << 24) as f32)
    }

    /// Returns `true` with probability `bp / 10_000` (basis points, `0..=10_000`).
    #[inline]
    pub fn chance_bp(&mut self, bp: u32) -> bool {
        if bp == 0 {
            return false;
        }
        if bp >= 10_000 {
            return true;
        }
        (self.next_u64() % 10_000) < (bp as u64)
    }

    /// Returns `true` with probability `pct / 100`.
    #[inline]
    pub fn chance_pct(&mut self, pct: u32) -> bool {
        self.chance_bp(pct.saturating_mul(100))
    }

    /// Deterministic Fisher-Yates shuffle.
    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        let mut i = slice.len();
        while i > 1 {
            i -= 1;
            let j = self.gen_range_usize(i + 1);
            slice.swap(i, j);
        }
    }

    /// Deterministic element choice from a non-empty slice.
    pub fn choose<'a, T>(&mut self, slice: &'a [T]) -> Option<&'a T> {
        if slice.is_empty() {
            None
        } else {
            Some(&slice[self.gen_range_usize(slice.len())])
        }
    }
}
