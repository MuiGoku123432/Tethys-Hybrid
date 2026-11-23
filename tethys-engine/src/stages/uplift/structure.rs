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
    /// `ridge` centred on its band mean (one half) times the segment's plunge
    /// and amplitude, in [-0.5, 0.5]: zero-mean across strike, so it shapes
    /// ridges and valleys without adding height on average.
    pub centred: f64,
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
        centred: f0.centred + w * (f1.centred - f0.centred),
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
        // The half-cosine profile averages exactly one half over its band.
        centred: (ridge - 0.5) * plunge * amplitude,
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

/// Share of the arc band's medial depth (1 at the band centre) the volcanic
/// front occupies.
const ARC_FRONT_FRAC: f64 = 0.4;
/// Height of the trench-side coastal range relative to the volcanic front.
const ARC_RANGE_SHARE: f64 = 0.5;

/// Volcanic-arc profile in [0, 1] (D-04; findings section 2): a narrow
/// volcanic front along the band centre (`medial` = depth inside the band over
/// the band's half-width, 1 on the centre line) and a lower, broader coastal
/// range on the trench-side half. `toward_trench` is the cosine between the
/// direction into the band and the direction away from the trench (+1 on the
/// trench-side half, -1 on the back-arc half). Both lines follow the band, so
/// they run parallel to the arc's strike.
pub(super) fn arc(medial: f64, toward_trench: f64) -> f64 {
    let front = smoothstep((medial - (1.0 - ARC_FRONT_FRAC)) / ARC_FRONT_FRAC);
    let trench_side = smoothstep(2.0 * toward_trench + 0.5);
    let range = ARC_RANGE_SHARE * smoothstep(2.0 * medial) * trench_side;
    front.max(range)
}

const SALT_RIFT_OFFSET: u64 = 0x524f_4646; // "ROFF"
const SALT_RIFT_POLARITY: u64 = 0x5250_4f4c; // "RPOL"

/// Position of the border fault across a half-graben, from -1 at the hinged
/// zone edge to +1 at the edge behind the fault.
const RIFT_FAULT: f64 = 0.5;
/// Width of the fault ramp from graben floor to shoulder crest.
const RIFT_FAULT_RAMP: f64 = 0.15;
/// Footwall shoulder uplift relative to graben subsidence (findings section 2).
const RIFT_SHOULDER: f64 = 0.3;

/// Half-graben profile in [-1, `RIFT_SHOULDER`] (D-04; findings section 2):
/// along strike the rift breaks into `rift_segment_m` segments, each with a
/// hashed polarity that puts its border fault on one side or the other, so the
/// graben side alternates between segments. `across` is the signed position
/// from the rift axis, -1..1, positive on the fold-normal side (`fold_deg` + 90).
/// The floor deepens toward the border fault, the footwall shoulder rises
/// beyond it, and both taper to zero at segment ends (accommodation zones).
/// Segments are laid out on whole-degree strike bins, and the profile blends
/// the two bins around `fold_deg` (as `fold_train` blends its bins), so a rift
/// whose strike curves, such as a back-arc rift behind a curved trench
/// (KTD12), shows no seam where the strike crosses a whole degree.
pub(super) fn half_graben(
    p: &UpliftParams,
    seed: u64,
    k: (i32, i32),
    x_m: f64,
    z_m: f64,
    fold_deg: f64,
    across: f64,
) -> f64 {
    let pos = fold_deg.rem_euclid(180.0);
    let lower = pos.floor();
    let w = smoothstep(pos - lower);
    let b0 = (lower as u64) % 180;
    let b1 = (b0 + 1) % 180;
    let g0 = half_graben_bin(p, seed, k, b0, x_m, z_m, across);
    let g1 = half_graben_bin(p, seed, k, b1, x_m, z_m, across);
    g0 + w * (g1 - g0)
}

/// The half-graben profile on the segments of whole-degree strike bin `bin`.
fn half_graben_bin(
    p: &UpliftParams,
    seed: u64,
    k: (i32, i32),
    bin: u64,
    x_m: f64,
    z_m: f64,
    across: f64,
) -> f64 {
    let angle = (bin as f64).to_radians();
    let along = x_m * libm::cos(angle) + z_m * libm::sin(angle);
    let offset = unit(hash(seed, SALT_RIFT_OFFSET, k.0, k.1, bin));
    let t = along / f64::from(p.rift_segment_m) + offset;
    let segment = t.floor();
    let g = t - segment;
    let key = (bin << 32) | (segment as i64 as u64 & 0xffff_ffff);
    let polarity = if hash(seed, SALT_RIFT_POLARITY, k.0, k.1, key) & 1 == 0 {
        1.0
    } else {
        -1.0
    };
    let v = polarity * across.clamp(-1.0, 1.0);
    let profile = if v <= RIFT_FAULT {
        -smoothstep((v + 1.0) / (1.0 + RIFT_FAULT))
    } else if v <= RIFT_FAULT + RIFT_FAULT_RAMP {
        let s = smoothstep((v - RIFT_FAULT) / RIFT_FAULT_RAMP);
        -1.0 + s * (1.0 + RIFT_SHOULDER)
    } else {
        let rest = 1.0 - RIFT_FAULT - RIFT_FAULT_RAMP;
        RIFT_SHOULDER * smoothstep((1.0 - v) / rest)
    };
    profile * smoothstep(g.min(1.0 - g) / PLUNGE_FRAC)
}

/// Strike deviation, in degrees, at which a bend reaches its full rate.
const BEND_FULL_DEG: f64 = 15.0;
/// Shear below this (mm/yr, or summed mm/yr) counts as a fault that no
/// longer slips.
const MIN_SHEAR_MM_YR: f64 = 1.0;

/// Strike-slip bend classifier in [-1, 1] (D-04; findings section 2): +1 for a
/// full restraining bend (push-up), -1 for a full releasing bend
/// (pull-apart), 0 on a stretch parallel to the slip. A stretch turned by
/// delta from the local slip vector carries the slip at an angle: the
/// history's boundary kinematics give `closing` = slip x sin(delta) and
/// `shear` = slip x cos(delta) (`tectonics/closing_rate` and `shear_rate`,
/// mm/yr), so closing over |shear| is tan(delta) with the sign of the bend.
/// Positive closing is restraining. 0 when the fault no longer slips (|shear|
/// below `MIN_SHEAR_MM_YR`, which also absorbs rounding in summed rates).
pub(super) fn bend(closing: f64, shear: f64) -> f64 {
    if shear.abs() < MIN_SHEAR_MM_YR {
        return 0.0;
    }
    let tan_full = libm::tan(BEND_FULL_DEG.to_radians());
    (closing / (shear.abs() * tan_full)).clamp(-1.0, 1.0)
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

    /// The centred ridge field is zero-mean across strike and stays inside
    /// -0.5..=0.5: averaged over whole bands on lines across a bin-centre strike
    /// it is within 0.01 of zero, and it reaches both signs.
    #[test]
    fn centred_ridges_average_zero_across_strike() {
        let p = UpliftParams::default();
        let wl = f64::from(p.fold_wavelength_m);
        let samples = 400;
        for (along, deg) in [(1000.0, 0.0), (12_345.0, 30.0), (-7000.0, 75.0)] {
            let (c, s) = (
                libm::cos(f64::to_radians(deg)),
                libm::sin(f64::to_radians(deg)),
            );
            // 40 whole bands, sampled 100 times per band.
            let values: Vec<f64> = (0..samples * 10)
                .map(|i| {
                    let across = i as f64 * wl / 100.0;
                    let (x, z) = (along * c - across * s, along * s + across * c);
                    fold_train(&p, 5, (0, 1), x, z, deg).centred
                })
                .collect();
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            assert!(mean.abs() < 0.01, "{deg} deg: mean {mean}");
            assert!(values.iter().all(|v| (-0.5..=0.5).contains(v)));
            let (lo, hi) = values
                .iter()
                .fold((0.0f64, 0.0f64), |(l, h), &v| (l.min(v), h.max(v)));
            assert!(lo < -0.1 && hi > 0.1, "{deg} deg: {lo}..{hi}");
        }
    }

    /// D-04 bend classifier on synthetic geometry. Plates slip at `slip` along
    /// strike phi; a fault stretch is turned by delta from phi, with normal
    /// n' = (-sin(phi + delta), cos(phi + delta)) toward the other plate. With
    /// the history's formulas (dv = other minus own velocity, closing =
    /// -(dv . n'), shear = dv x n'), a stretch turned against the slip sense
    /// (slip x delta > 0: the other plate drives into it) is classified
    /// restraining, one turned with it releasing, and a larger turn bends more.
    #[test]
    fn classified_bends_match_the_turned_stretch() {
        let stretch = |slip: f64, phi: f64, delta: f64| {
            let (pr, lr) = (f64::to_radians(phi), f64::to_radians(phi + delta));
            let dv = (slip * libm::cos(pr), slip * libm::sin(pr));
            let n = (-libm::sin(lr), libm::cos(lr));
            let closing = -(dv.0 * n.0 + dv.1 * n.1);
            let shear = dv.0 * n.1 - dv.1 * n.0;
            bend(closing, shear)
        };
        let mut checked = 0;
        for slip in [-30.0, -5.0, 5.0, 30.0] {
            for phi in [0.0, 40.0, 95.0, 170.0] {
                for delta in [-25.0, -8.0, -2.0, 2.0, 8.0, 25.0] {
                    let b = stretch(slip, phi, delta);
                    assert_eq!(
                        b > 0.0,
                        slip * delta > 0.0,
                        "slip {slip} phi {phi} delta {delta}: bend {b}"
                    );
                    if delta.abs() < 10.0 {
                        let wider = stretch(slip, phi, 1.5 * delta);
                        assert!(wider.abs() > b.abs(), "{slip} {phi} {delta}");
                    }
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 96);
        assert!(
            stretch(10.0, 30.0, 0.0).abs() < 1e-12,
            "a straight fault does not bend"
        );
        assert_eq!(bend(3.0, 0.0), 0.0, "no slip, no bend");
    }

    /// D-04: along a rift the graben side alternates. On lines either side of
    /// the axis, the deeper side flips between segments at least once, and the
    /// shoulder (positive) and graben (negative) both appear.
    #[test]
    fn graben_polarity_alternates_along_the_rift() {
        let p = UpliftParams::default();
        let seg = f64::from(p.rift_segment_m);
        for deg in [0.0, 63.0] {
            let (c, s) = (
                libm::cos(f64::to_radians(deg)),
                libm::sin(f64::to_radians(deg)),
            );
            let mut sides = Vec::new();
            let (mut lowest, mut highest) = (0.0f64, 0.0f64);
            for i in 0..2000 {
                let a = i as f64 * seg / 100.0;
                let (x, z) = (a * c, a * s);
                let left = half_graben(&p, 11, (2, 3), x, z, deg, 0.3);
                let right = half_graben(&p, 11, (2, 3), x, z, deg, -0.3);
                for v in [half_graben(&p, 11, (2, 3), x, z, deg, 0.8), left, right] {
                    lowest = lowest.min(v);
                    highest = highest.max(v);
                }
                if (left - right).abs() > 0.05 {
                    sides.push(left < right);
                }
            }
            let flips = sides.windows(2).filter(|w| w[0] != w[1]).count();
            assert!(flips >= 1, "{deg} deg: graben side never flips");
            assert!(
                lowest < -0.5 && highest > 0.1,
                "{deg} deg: {lowest}..{highest}"
            );
        }
    }

    /// The volcanic front is the arc's peak, on the band centre; the coastal
    /// range stands lower on the trench side only.
    #[test]
    fn volcanic_front_peaks_on_the_band_centre() {
        assert_eq!(arc(1.0, 1.0), 1.0);
        assert_eq!(arc(1.0, -1.0), 1.0);
        assert!(arc(0.4, 1.0) > 0.4 && arc(0.4, 1.0) <= ARC_RANGE_SHARE);
        assert_eq!(arc(0.4, -1.0), 0.0);
        assert!((0..100).all(|i| arc(f64::from(i) / 100.0, 1.0) <= 1.0));
    }

    /// KTD12: a back-arc rift following a curved trench shows no half-graben
    /// segment step. Walking one block (25 m) at a time along a circular rift of
    /// 300 km radius, 50 km from the centre line of its zone, with the strike
    /// following the circle, the profile never changes by more than 0.05 (a
    /// twentieth of the graben depth) between neighbouring blocks. Rounding the
    /// strike to whole degrees jumped by up to the full graben depth wherever
    /// the strike crossed a degree, since each degree lays out its own
    /// segments and polarities.
    #[test]
    fn a_curved_rift_shows_no_half_graben_seam() {
        let p = UpliftParams::default();
        let radius = 300_000.0;
        let step = 25.0;
        let mut checked = 0;
        for across in [-0.6, -0.2, 0.3, 0.7] {
            let mut last: Option<f64> = None;
            let mut worst = 0.0f64;
            // A quarter circle: the strike turns through 90 degrees.
            let samples = (0.5 * std::f64::consts::PI * radius / step) as usize;
            for i in 0..samples {
                let a = i as f64 * step / radius;
                let (x, z) = (radius * libm::cos(a), radius * libm::sin(a));
                let strike = (a.to_degrees() + 90.0).rem_euclid(180.0);
                let v = half_graben(&p, 11, (2, 3), x, z, strike, across);
                if let Some(prev) = last {
                    worst = worst.max((v - prev).abs());
                }
                last = Some(v);
                checked += 1;
            }
            assert!(worst <= 0.05, "across {across}: step {worst}");
        }
        assert!(checked > 70_000);
    }
}
