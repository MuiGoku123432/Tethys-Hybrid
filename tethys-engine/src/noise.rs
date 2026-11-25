//! Shared detail noise (D-12): hand-written gradient noise over the splitmix
//! hash, using floor, multiply and add only, so output is bit-identical on every
//! platform. Used by crust (coast roughness), relief (detail noise) and
//! tectonics (outline warps).

use crate::hash::hash;

/// Eight unit gradients: the axes and the diagonals (no trig).
const GRADIENTS: [(f64, f64); 8] = [
    (1.0, 0.0),
    (-1.0, 0.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (0.707_106_77, 0.707_106_77),
    (-0.707_106_77, 0.707_106_77),
    (0.707_106_77, -0.707_106_77),
    (-0.707_106_77, -0.707_106_77),
];

/// 2D gradient noise in about [-1, 1]: hashed unit gradients at the lattice
/// corners, quintic fade, bilinear blend of the corner dot products. The hash
/// key is (`seed`, `salt`, `cell`, corner and `octave`).
pub(crate) fn gradient_noise(
    seed: u64,
    salt: u64,
    cell: (i32, i32),
    octave: u32,
    x: f64,
    z: f64,
) -> f64 {
    let (x0, z0) = (x.floor(), z.floor());
    let (fx, fz) = (x - x0, z - z0);
    let (ix, iz) = (x0 as i64, z0 as i64);
    let corner = |dx: i64, dz: i64| {
        // Corner indices fit 24 bits (16.7M) for every validated parameter set.
        // Worst case is relief: a 32768-block side at 100 m per block over its
        // 500 m minimum wavelength is 6554 lattice units, times 3^7 = 2187 at
        // its eighth octave, 14.3M. Crust coast roughness at the default 400 m
        // cells (25 m per block): 819.2 km over the 2000 m minimum wavelength is
        // 410 units, times 2^7 = 52480.
        let packed = ((ix + dx) as u64 & 0xff_ffff)
            | (((iz + dz) as u64 & 0xff_ffff) << 24)
            | (u64::from(octave) << 48);
        let (gx, gz) = GRADIENTS[(hash(seed, salt, cell.0, cell.1, packed) % 8) as usize];
        gx * (fx - dx as f64) + gz * (fz - dz as f64)
    };
    let (u, v) = (fade(fx), fade(fz));
    let top = corner(0, 0) + u * (corner(1, 0) - corner(0, 0));
    let bottom = corner(0, 1) + u * (corner(1, 1) - corner(0, 1));
    top + v * (bottom - top)
}

/// Fractal sum of `octaves` gradient-noise octaves, coarsest first (a fixed-order
/// reduction), normalised by the amplitude sum so the result stays in [-1, 1].
/// Each octave multiplies frequency by `lacunarity` and amplitude by `gain`.
#[expect(
    clippy::too_many_arguments,
    reason = "hash key (seed, salt, cell), octave shape and sample point are all independent"
)]
pub(crate) fn fbm(
    seed: u64,
    salt: u64,
    cell: (i32, i32),
    octaves: u32,
    lacunarity: f64,
    gain: f64,
    x: f64,
    z: f64,
) -> f64 {
    let (mut frequency, mut amplitude) = (1.0, 1.0);
    let (mut sum, mut norm) = (0.0, 0.0);
    for octave in 0..octaves {
        sum += amplitude * gradient_noise(seed, salt, cell, octave, x * frequency, z * frequency);
        norm += amplitude;
        frequency *= lacunarity;
        amplitude *= gain;
    }
    sum / norm
}

/// `gradient_noise` on a lattice that repeats every `period` units in x and z,
/// so the field tiles the torus: corner indices wrap before they are hashed.
fn periodic_gradient_noise(
    (seed, salt): (u64, u64),
    period: i64,
    octave: u32,
    x: f64,
    z: f64,
) -> f64 {
    let (x0, z0) = (x.floor(), z.floor());
    let (fx, fz) = (x - x0, z - z0);
    let (ix, iz) = (x0 as i64, z0 as i64);
    let corner = |dx: i64, dz: i64| {
        let packed = ((ix + dx).rem_euclid(period) as u64 & 0xff_ffff)
            | (((iz + dz).rem_euclid(period) as u64 & 0xff_ffff) << 24)
            | (u64::from(octave) << 48);
        let (gx, gz) = GRADIENTS[(hash(seed, salt, 0, 0, packed) % 8) as usize];
        gx * (fx - dx as f64) + gz * (fz - dz as f64)
    };
    let (u, v) = (fade(fx), fade(fz));
    let top = corner(0, 0) + u * (corner(1, 0) - corner(0, 0));
    let bottom = corner(0, 1) + u * (corner(1, 1) - corner(0, 1));
    top + v * (bottom - top)
}

/// Fractal noise that tiles a square of side 1: (`u`, `v`) in that square, the
/// coarsest octave `base_period` lattice units across it, each octave twice
/// the frequency of the last at `gain` times its amplitude, coarsest first and
/// normalised by the amplitude sum, so the result stays in [-1, 1].
pub(crate) fn periodic_fbm(
    key: (u64, u64),
    base_period: i64,
    octaves: u32,
    gain: f64,
    (u, v): (f64, f64),
) -> f64 {
    let (mut period, mut amplitude) = (base_period, 1.0);
    let (mut sum, mut norm) = (0.0, 0.0);
    for octave in 0..octaves {
        let scale = period as f64;
        sum += amplitude * periodic_gradient_noise(key, period, octave, u * scale, v * scale);
        norm += amplitude;
        period *= 2;
        amplitude *= gain;
    }
    sum / norm
}

/// Quintic fade 6t^5 - 15t^4 + 10t^3.
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Polynomial smoothstep 3t^2 - 2t^3 with t clamped to [0, 1].
pub(crate) fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(cell: (i32, i32)) -> Vec<f64> {
        (0..64 * 64)
            .map(|i| {
                let (x, z) = (f64::from(i % 64), f64::from(i / 64));
                fbm(7, 0x5445_5354, cell, 5, 2.0, 0.5, x * 0.37, z * 0.37)
            })
            .collect()
    }

    #[test]
    fn fbm_is_bounded_varied_and_repeatable() {
        let a = grid((1, -2));
        assert!(a.iter().all(|v| (-1.0..=1.0).contains(v)));
        let (lo, hi) = a
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| {
                (lo.min(v), hi.max(v))
            });
        assert!(hi - lo > 0.1, "fbm is not constant: {lo}..{hi}");
        let b = grid((1, -2));
        assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()));
        let other = grid((0, 0));
        assert!(
            a.iter().zip(&other).any(|(x, y)| x != y),
            "the cell salts the hash"
        );
    }

    #[test]
    fn periodic_fbm_tiles_the_unit_square() {
        let key = (7, 0x5445_5354);
        for i in 0..32 {
            let t = f64::from(i) / 32.0;
            let (a, b) = (
                periodic_fbm(key, 3, 6, 0.55, (t, 0.0)),
                periodic_fbm(key, 3, 6, 0.55, (t, 1.0)),
            );
            assert_eq!(a.to_bits(), b.to_bits(), "z seam at {t}");
            let (a, b) = (
                periodic_fbm(key, 3, 6, 0.55, (0.0, t)),
                periodic_fbm(key, 3, 6, 0.55, (1.0, t)),
            );
            assert_eq!(a.to_bits(), b.to_bits(), "x seam at {t}");
            assert!((-1.0..=1.0).contains(&a));
        }
        assert_ne!(
            periodic_fbm(key, 3, 6, 0.55, (0.3, 0.6)),
            periodic_fbm(key, 3, 6, 0.55, (0.6, 0.3))
        );
    }

    #[test]
    fn smoothstep_clamps_and_eases() {
        assert_eq!(smoothstep(-1.0), 0.0);
        assert_eq!(smoothstep(0.5), 0.5);
        assert_eq!(smoothstep(2.0), 1.0);
    }
}
