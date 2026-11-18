//! Counter-based hashing: the only source of randomness in the engine (D-12).
//!
//! `splitmix64` is re-implemented from Sebastiano Vigna's public-domain
//! reference `splitmix64.c` (https://prng.di.unimi.it/splitmix64.c).

/// One splitmix64 step applied to `x` as a stateless mixing function.
#[inline]
pub fn splitmix64(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Hash of (seed, salt, cell, index). Cell coordinates are packed through `u32`
/// so negative cells never sign-extend into the other coordinate.
#[inline]
pub fn hash(seed: u64, salt: u64, cx: i32, cz: i32, i: u64) -> u64 {
    let cell = u64::from(cx as u32) | (u64::from(cz as u32) << 32);
    splitmix64(splitmix64(splitmix64(seed ^ splitmix64(salt)) ^ cell) ^ i)
}

/// Top 24 bits of `h` as an exact f32 in [0, 1).
#[inline]
pub fn unit_f32(h: u64) -> f32 {
    (h >> 40) as f32 * (1.0 / 16_777_216.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix64_matches_reference_values() {
        assert_eq!(splitmix64(0), 0xe220_a839_7b1d_cdaf);
        assert_eq!(splitmix64(1), 0x910a_2dec_8902_5cc1);
    }

    #[test]
    fn unit_f32_stays_below_one() {
        assert!(unit_f32(u64::MAX) < 1.0);
        assert_eq!(unit_f32(0), 0.0);
    }

    #[test]
    fn hash_distinguishes_negative_cells() {
        assert_ne!(hash(42, 7, -1, 0, 0), hash(42, 7, 1, 0, 0));
        assert_ne!(hash(42, 7, 0, -1, 0), hash(42, 7, -1, 0, 0));
    }
}
