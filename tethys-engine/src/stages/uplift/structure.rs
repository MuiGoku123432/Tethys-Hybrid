//! Per-setting structure patterns of the uplift rate (D-04, RESEARCH Pattern 8).
//! Each function returns a dimensionless pattern; `uplift.rs` scales it by the
//! setting's rate envelope. Lengths are real metres (D-17); randomness comes only
//! from `crate::hash` (D-12).

use std::f64::consts::PI;

use crate::hash::{hash, splitmix64, unit_f32};
use crate::noise::smoothstep;

use super::UpliftParams;

const SALT_FOLD_PHASE: u64 = 0x4650_4853; // "FPHS"
const SALT_FOLD_BAND: u64 = 0x4642_4e44; // "FBND"
const SALT_FOLD_SEGMENT: u64 = 0x4653_4547; // "FSEG"

/// Width of one fold-strike bin in degrees. Each bin draws a straight fold train
/// whose axes are exact in domain coordinates; the pattern blends the two bins
/// around the local strike, so a curving `fold_dir` bends the train without the
/// shear that projecting on a spatially varying axis would add far from the
/// origin.
const FOLD_BIN_DEG: f64 = 15.0;
/// Number of strike bins over the axial range [0, 180).
const FOLD_BINS: i64 = 12;
/// Ridge amplitude ramps up from zero over this fraction of a segment at each
/// end, so ridges plunge out instead of ending in round caps.
const PLUNGE_FRAC: f64 = 0.25;
/// Largest offset of a segment's crest from the middle of its band, as a
/// fraction of the fold wavelength.
const CREST_JITTER: f64 = 0.2;
/// Smallest per-segment ridge amplitude (the largest is 1).
const MIN_SEGMENT_AMPLITUDE: f64 = 0.5;

/// One sample of a fold-thrust train.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Fold {
    /// Profile across strike: 0 in the synclines, 1 on the crests (no plunge).
    pub ridge: f64,
    /// `ridge` times the segment's plunge and amplitude, in [0, 1]: what modulates
    /// the uplift rate.
    pub relief: f64,
}

/// Fold-thrust train at (`x_m`, `z_m`) metres for a fold strike of `fold_deg`
/// (axial degrees from +x toward +z), D-04: anticline crests
/// `fold_wavelength_m` apart across strike, broken along strike into
/// `fold_segment_m` segments with hashed offsets, crest positions and
/// amplitudes. Each band between two synclines has its own segment offset, so
/// neighbouring ridges plunge out at different places (en echelon) and coalesce
/// instead of all ending on one line. `fold_dir` is axial, so a strike and its
/// opposite give the same bins and the same segments.
pub(super) fn fold_train(
    p: &UpliftParams,
    seed: u64,
    k: (i32, i32),
    x_m: f64,
    z_m: f64,
    fold_deg: f64,
) -> Fold {
    let pos = fold_deg.rem_euclid(180.0) / FOLD_BIN_DEG;
    let lower = pos.floor();
    let w = smoothstep(pos - lower);
    let b0 = (lower as i64).rem_euclid(FOLD_BINS);
    let b1 = (b0 + 1) % FOLD_BINS;
    let f0 = fold_bin(p, seed, k, b0, x_m, z_m);
    let f1 = fold_bin(p, seed, k, b1, x_m, z_m);
    Fold {
        ridge: f0.ridge + w * (f1.ridge - f0.ridge),
        relief: f0.relief + w * (f1.relief - f0.relief),
    }
}

/// The straight fold train of strike bin `bin`.
fn fold_bin(p: &UpliftParams, seed: u64, k: (i32, i32), bin: i64, x_m: f64, z_m: f64) -> Fold {
    let angle = (bin as f64 * FOLD_BIN_DEG).to_radians();
    let (c, s) = (libm::cos(angle), libm::sin(angle));
    let along = x_m * c + z_m * s;
    let across = z_m * c - x_m * s;
    // Bands and segments stay far inside 28 bits for every validated size.
    let key = |band: i64, segment: i64| {
        ((bin as u64) << 56) | ((band as u64 & 0xfff_ffff) << 28) | (segment as u64 & 0xfff_ffff)
    };
    let phase = unit(hash(seed, SALT_FOLD_PHASE, k.0, k.1, bin as u64));
    let u = across / f64::from(p.fold_wavelength_m) + phase;
    let band = u.floor();
    let f = u - band;
    let band = band as i64;
    let offset = unit(hash(seed, SALT_FOLD_BAND, k.0, k.1, key(band, 0)));
    let t = along / f64::from(p.fold_segment_m) + offset;
    let segment = t.floor();
    let g = t - segment;
    let h = hash(seed, SALT_FOLD_SEGMENT, k.0, k.1, key(band, segment as i64));
    let crest = 0.5 + CREST_JITTER * (2.0 * unit(h) - 1.0);
    let amplitude = MIN_SEGMENT_AMPLITUDE + (1.0 - MIN_SEGMENT_AMPLITUDE) * unit(splitmix64(h));
    let ridge = crest_profile(f, crest);
    let plunge = smoothstep(g.min(1.0 - g) / PLUNGE_FRAC);
    Fold {
        ridge,
        relief: ridge * plunge * amplitude,
    }
}

/// Half-cosine ridge across one band: 0 at both band edges (the synclines), 1 at
/// `crest` (a fraction of the band in (0, 1)).
fn crest_profile(f: f64, crest: f64) -> f64 {
    let t = if f < crest {
        f / crest
    } else {
        (1.0 - f) / (1.0 - crest)
    };
    0.5 - 0.5 * libm::cos(PI * t)
}

fn unit(h: u64) -> f64 {
    f64::from(unit_f32(h))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Relief sampled every `step_m` along strike at `across_m` from the origin
    /// for a strike of `deg` that is a bin centre.
    fn along_strike(p: &UpliftParams, deg: f64, across_m: f64, step_m: f64, n: usize) -> Vec<f64> {
        let (c, s) = (libm::cos(deg.to_radians()), libm::sin(deg.to_radians()));
        (0..n)
            .map(|i| {
                let a = i as f64 * step_m;
                let (x, z) = (a * c - across_m * s, a * s + across_m * c);
                fold_train(p, 7, (0, 0), x, z, deg).relief
            })
            .collect()
    }

    /// D-04: along strike every segment plunges out. Splitting a long line along
    /// strike at the strict local minima of its relief, each run is about one
    /// segment long and its first and last samples are below 20 percent of its
    /// peak (no round caps, which would put a run's ends near its peak).
    #[test]
    fn fold_segments_plunge_out_at_both_ends() {
        let p = UpliftParams::default();
        let seg = f64::from(p.fold_segment_m);
        let step = seg / 200.0;
        let mut checked = 0;
        for deg in [0.0, 30.0, 135.0] {
            for across in [1000.0, 2300.0, 3700.0] {
                let profile = along_strike(&p, deg, across, step, 4000);
                let minima: Vec<usize> = (1..profile.len() - 1)
                    .filter(|&i| {
                        // The tolerance ignores rounding wobble on a segment's flat top.
                        profile[i] < profile[i - 1] - 1e-9 && profile[i] <= profile[i + 1] + 1e-9
                    })
                    .collect();
                for pair in minima.windows(2) {
                    let run = pair[0]..pair[1] + 1;
                    let slice = &profile[run.clone()];
                    let peak = slice.iter().copied().fold(0.0, f64::max);
                    let len_m = run.len() as f64 * step;
                    assert!(
                        (0.9 * seg..=1.02 * seg).contains(&len_m),
                        "{deg} deg: run of {len_m} m"
                    );
                    let (first, last) = (slice[0], slice[slice.len() - 1]);
                    assert!(
                        first < 0.2 * peak && last < 0.2 * peak,
                        "{deg} deg: ends {first}, {last} of peak {peak}"
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > 100, "only {checked} segments checked");
    }

    /// Crests sit `fold_wavelength_m` apart across strike: the relief across a
    /// bin-centre strike has one maximum per band.
    #[test]
    fn crests_repeat_at_the_fold_wavelength() {
        let p = UpliftParams::default();
        let wl = f64::from(p.fold_wavelength_m);
        let ridge: Vec<f64> = (0..2000)
            .map(|i| {
                let across = i as f64 * 50.0;
                fold_train(&p, 3, (1, -2), 0.0, across, 0.0).ridge
            })
            .collect();
        let peaks: Vec<usize> = (1..ridge.len() - 1)
            .filter(|&i| ridge[i] > ridge[i - 1] && ridge[i] >= ridge[i + 1])
            .collect();
        let span = (peaks[peaks.len() - 1] - peaks[0]) as f64 * 50.0;
        let spacing = span / (peaks.len() - 1) as f64;
        assert!(
            (0.95 * wl..=1.05 * wl).contains(&spacing),
            "spacing {spacing} m"
        );
    }
}
