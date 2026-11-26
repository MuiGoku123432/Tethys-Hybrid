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
/// Mixed with a foothill train's index into the salts of its own train, so
/// every foothill train lays out its own phases, segments and crests.
const SALT_FOOTHILL: u64 = 0x4654_4f45; // "FTOE"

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
    /// and amplitude, handed over to the neighbouring band's toward each
    /// trough (KTD15), in [-0.5, 0.5]: zero-mean across strike, so it shapes
    /// ridges and valleys without adding height on average.
    pub centred: f64,
}

impl Fold {
    /// `self` blended toward `other` by `w` in 0..=1, field by field. A convex
    /// blend of two trains stays inside each field's range.
    fn mix(self, other: Fold, w: f64) -> Fold {
        Fold {
            ridge: self.ridge + w * (other.ridge - self.ridge),
            relief: self.relief + w * (other.relief - self.relief),
            centred: self.centred + w * (other.centred - self.centred),
        }
    }
}

/// One fold train: its crest spacing across strike, its segment length along
/// strike and the salt that keys its phases, segments and crests (0 for the
/// interior train, whose layout predates the foothill trains and keeps the
/// original salts).
#[derive(Debug, Clone, Copy)]
struct Train {
    wavelength_m: f64,
    segment_m: f64,
    salt: u64,
}

/// Interior crest spacing the foothill trains' segment lengths are scaled
/// from: the default `fold_wavelength_m`, fixed so that changing the interior
/// wavelength never moves a foothill fold.
const SEGMENT_REFERENCE_WAVELENGTH_M: f64 = 5000.0;

/// Fold-thrust train at (`x_m`, `z_m`) metres for a fold strike of `fold_deg`
/// (axial degrees from +x toward +z), D-04: anticline crests
/// `fold_wavelength_m` apart across strike, broken along strike into
/// `fold_segment_m` segments with hashed offsets, crest positions and
/// amplitudes. Each band between two synclines has its own segment offset, so
/// neighbouring ridges plunge out at different places (en echelon) and coalesce
/// instead of all ending on one line. `fold_dir` is axial, so a strike and its
/// opposite give the same bins and the same segments. This is the interior
/// train of every orogen; `wedge_fold` adds the foothill trains.
pub(super) fn fold_train(
    p: &UpliftParams,
    seed: u64,
    k: (i32, i32),
    x_m: f64,
    z_m: f64,
    fold_deg: f64,
) -> Fold {
    let interior = Train {
        wavelength_m: f64::from(p.fold_wavelength_m),
        segment_m: f64::from(p.fold_segment_m),
        salt: 0,
    };
    train_at(interior, seed, k, x_m, z_m, fold_deg)
}

/// Number of fixed-wavelength foothill trains (KTD13), spaced geometrically
/// from `foothill_wavelength_min_m` to `foothill_wavelength_max_m`.
pub(super) const FOOTHILL_TRAINS: usize = 4;

/// Wedge position at which the foothill trains start to replace the interior
/// train, and the position where they have replaced it fully (KTD13: the outer
/// part of each wedge carries the foothill folds). The outer half is foothill
/// belt: across the U13 probe's wedges (median 57-61 km wide along fold
/// normals at 32768 blocks) that leaves about 30 km of foothills, room for
/// three or four 8 km folds, where the outer 30 percent left about 16 km.
const FOOTHILL_ZONE: (f64, f64) = (0.2, 0.5);

/// Share of the foothill trains in a cell's folds at `wedge_position` (0 at
/// the arc-side edge, toward 1 at the front, 0 outside a wedge): a smoothstep
/// rising across `FOOTHILL_ZONE`, so the interior train hands over to the
/// foothill trains without a step.
pub(super) fn foothill_weight(wedge_position: f64) -> f64 {
    smoothstep((wedge_position - FOOTHILL_ZONE.0) / (FOOTHILL_ZONE.1 - FOOTHILL_ZONE.0))
}

/// Wavelength of foothill train `j` of `FOOTHILL_TRAINS`, in metres.
pub(super) fn foothill_wavelength(p: &UpliftParams, j: usize) -> f64 {
    let (lo, hi) = (
        f64::from(p.foothill_wavelength_min_m),
        f64::from(p.foothill_wavelength_max_m),
    );
    lo * libm::pow(hi / lo, j as f64 / (FOOTHILL_TRAINS - 1) as f64)
}

/// Foothill folds over `cover_m` metres of sediment cover (KTD13, R17): the
/// spacing a cover sets is `foothill_cover_ratio` times its thickness, held to
/// the trains' range, and the cell blends the two trains whose wavelengths
/// bracket it (in log wavelength) with a smoothstep weight. Each train keeps
/// one wavelength everywhere, so a gradual change in cover shifts weight
/// between whole trains instead of stretching one train and tearing its bands.
pub(super) fn foothill_train(
    p: &UpliftParams,
    seed: u64,
    k: (i32, i32),
    x_m: f64,
    z_m: f64,
    fold_deg: f64,
    cover_m: f64,
) -> Fold {
    let ratio = f64::from(p.foothill_cover_ratio);
    trains_for_cover(p, seed, k, (x_m, z_m), fold_deg, ratio * cover_m.max(0.0))
}

/// Folds of a collision cell (KTD17): the foothill trains only, spaced at
/// `collision_cover_ratio` times `cover_m` (the interior train no longer
/// applies to collisions). Unshaped: `uplift.rs` scales the deviation by the
/// collision envelope and belt fill.
pub(super) fn collision_fold(
    p: &UpliftParams,
    seed: u64,
    k: (i32, i32),
    x_m: f64,
    z_m: f64,
    fold_deg: f64,
    cover_m: f64,
) -> Fold {
    let ratio = f64::from(p.collision_cover_ratio);
    trains_for_cover(p, seed, k, (x_m, z_m), fold_deg, ratio * cover_m.max(0.0))
}

/// Collision fold envelope over the low-passed belt position `pos` (KTD17):
/// `smoothstep((pos - core) / rise) * smoothstep((1 - pos) / front)`, zero in
/// the core (`pos` up to `collision_fold_core`), full from core + rise until
/// the front taper, and zero again at the stamped edge (`pos` 1).
pub(super) fn collision_envelope(p: &UpliftParams, pos: f64) -> f64 {
    let (core, rise, front) = (
        f64::from(p.collision_fold_core),
        f64::from(p.collision_fold_rise),
        f64::from(p.collision_fold_front),
    );
    smoothstep((pos - core) / rise) * smoothstep((1.0 - pos) / front)
}

/// The foothill trains bracketing a fold spacing of `spacing_m` (held to the
/// trains' range), blended in log wavelength (`foothill_train`).
fn trains_for_cover(
    p: &UpliftParams,
    seed: u64,
    k: (i32, i32),
    (x_m, z_m): (f64, f64),
    fold_deg: f64,
    spacing_m: f64,
) -> Fold {
    let (lo, hi) = (
        f64::from(p.foothill_wavelength_min_m),
        f64::from(p.foothill_wavelength_max_m),
    );
    let target = spacing_m.clamp(lo, hi);
    let last = FOOTHILL_TRAINS - 1;
    let u = libm::log(target / lo) / libm::log(hi / lo) * last as f64;
    let j = (u.floor().max(0.0) as usize).min(last - 1);
    let w = smoothstep(u - j as f64);
    let at = |j: usize| {
        let wavelength_m = foothill_wavelength(p, j);
        // Segments keep the default interior length-to-spacing ratio, so a
        // wider foothill fold is also a longer one (sub-Andean anticlines run
        // 50-150 km).
        let train = Train {
            wavelength_m,
            segment_m: f64::from(p.fold_segment_m) * wavelength_m / SEGMENT_REFERENCE_WAVELENGTH_M,
            salt: splitmix64(SALT_FOOTHILL.wrapping_add(j as u64)),
        };
        train_at(train, seed, k, x_m, z_m, fold_deg)
    };
    if w <= 0.0 {
        at(j)
    } else if w >= 1.0 {
        at(j + 1)
    } else {
        at(j).mix(at(j + 1), w)
    }
}

/// Folds of an orogen cell (KTD13): the interior train blended into the
/// foothill trains over `cover_m` by `foothill_weight(wedge_position)`. Off a
/// wedge (`wedge_position` 0) this is exactly `fold_train`.
#[allow(clippy::too_many_arguments)]
pub(super) fn wedge_fold(
    p: &UpliftParams,
    seed: u64,
    k: (i32, i32),
    x_m: f64,
    z_m: f64,
    fold_deg: f64,
    cover_m: f64,
    wedge_position: f64,
) -> Fold {
    let w = foothill_weight(wedge_position);
    if w <= 0.0 {
        return fold_train(p, seed, k, x_m, z_m, fold_deg);
    }
    let foothill = foothill_train(p, seed, k, x_m, z_m, fold_deg, cover_m);
    if w >= 1.0 {
        return foothill;
    }
    fold_train(p, seed, k, x_m, z_m, fold_deg).mix(foothill, w)
}

/// `train` at (`x_m`, `z_m`), blending the two strike bins around `fold_deg`.
fn train_at(train: Train, seed: u64, k: (i32, i32), x_m: f64, z_m: f64, fold_deg: f64) -> Fold {
    let pos = fold_deg.rem_euclid(180.0) / FOLD_BIN_DEG;
    let lower = pos.floor();
    let w = smoothstep(pos - lower);
    let b0 = (lower as i64).rem_euclid(FOLD_BINS);
    let b1 = (b0 + 1) % FOLD_BINS;
    let f0 = fold_bin(train, seed, k, b0, x_m, z_m);
    let f1 = fold_bin(train, seed, k, b1, x_m, z_m);
    f0.mix(f1, w)
}

/// The straight fold train `train` of strike bin `bin`. Each band between two
/// synclines carries its own segments, so its plunge and amplitude differ from
/// its neighbours'. The zero-mean field hands the band's factor (plunge times
/// amplitude) over to the neighbouring band's from the band middle to the
/// trough, where the two meet at their mean, so it is continuous across
/// troughs instead of stepping there by half the difference of the two factors
/// (KTD15); and a segment's crest offset fades with its plunge, so the crest
/// position is continuous where segments meet along strike. The ridge (0 in
/// the troughs) and `relief` keep the band's own factor.
fn fold_bin(train: Train, seed: u64, k: (i32, i32), bin: i64, x_m: f64, z_m: f64) -> Fold {
    let angle = (bin as f64 * FOLD_BIN_DEG).to_radians();
    let (c, s) = (libm::cos(angle), libm::sin(angle));
    let along = x_m * c + z_m * s;
    let across = z_m * c - x_m * s;
    let phase = unit(hash(
        seed,
        SALT_FOLD_PHASE ^ train.salt,
        k.0,
        k.1,
        bin as u64,
    ));
    let u = across / train.wavelength_m + phase;
    let band = u.floor();
    let f = u - band;
    let band = band as i64;
    let own = band_segment(train, seed, k, bin, band, along);
    let ridge = crest_profile(f, own.crest);
    // The neighbour across the nearer trough, and its share of the factor:
    // none at the band middle, half in the trough.
    let neighbour = if f < 0.5 { band - 1 } else { band + 1 };
    let edge = f.min(1.0 - f);
    let other = band_segment(train, seed, k, bin, neighbour, along);
    let factor = own.factor + 0.5 * (1.0 - smoothstep(2.0 * edge)) * (other.factor - own.factor);
    Fold {
        ridge,
        relief: ridge * own.factor,
        // The half-cosine profile averages exactly one half over its band, and
        // over whole bands the handed-over factors average out.
        centred: (ridge - 0.5) * factor,
    }
}

/// One fold segment of a band at a point along strike.
struct Segment {
    /// Crest position as a fraction of the band, drawn up to `CREST_JITTER`
    /// from the middle and fading to the middle as the segment plunges out.
    crest: f64,
    /// Plunge times amplitude, in 0..=1.
    factor: f64,
}

/// The segment of band `band` of `train` in strike bin `bin`, `along` metres
/// along strike: the band's own segment offset breaks it into segments, each
/// with a hashed crest offset and amplitude, plunging out over `PLUNGE_FRAC`
/// at both ends.
fn band_segment(
    train: Train,
    seed: u64,
    k: (i32, i32),
    bin: i64,
    band: i64,
    along: f64,
) -> Segment {
    // Bands and segments stay far inside 28 bits for every validated size.
    let key = |band: i64, segment: i64| {
        ((bin as u64) << 56) | ((band as u64 & 0xfff_ffff) << 28) | (segment as u64 & 0xfff_ffff)
    };
    let offset = unit(hash(
        seed,
        SALT_FOLD_BAND ^ train.salt,
        k.0,
        k.1,
        key(band, 0),
    ));
    let t = along / train.segment_m + offset;
    let segment = t.floor();
    let g = t - segment;
    let h = hash(
        seed,
        SALT_FOLD_SEGMENT ^ train.salt,
        k.0,
        k.1,
        key(band, segment as i64),
    );
    let amplitude = MIN_SEGMENT_AMPLITUDE + (1.0 - MIN_SEGMENT_AMPLITUDE) * unit(splitmix64(h));
    let plunge = smoothstep(g.min(1.0 - g) / PLUNGE_FRAC);
    Segment {
        crest: 0.5 + CREST_JITTER * (2.0 * unit(h) - 1.0) * plunge,
        factor: plunge * amplitude,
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

    /// Every foothill train lays its crests at its own wavelength: with the
    /// cover that targets train `j` exactly, the ridge across a bin-centre
    /// strike has one maximum per band, `foothill_wavelength(j)` apart (within
    /// 5 percent), and the trains run from the shortest to the longest
    /// foothill wavelength.
    #[test]
    fn foothill_trains_space_crests_at_their_wavelengths() {
        let p = UpliftParams::default();
        assert_eq!(
            foothill_wavelength(&p, 0),
            f64::from(p.foothill_wavelength_min_m)
        );
        let last = foothill_wavelength(&p, FOOTHILL_TRAINS - 1);
        assert!((last - f64::from(p.foothill_wavelength_max_m)).abs() < 1e-6);
        for j in 0..FOOTHILL_TRAINS {
            let wl = foothill_wavelength(&p, j);
            let cover = wl / f64::from(p.foothill_cover_ratio);
            let step = 50.0;
            let n = (40.0 * wl / step) as usize;
            let ridge: Vec<f64> = (0..n)
                .map(|i| foothill_train(&p, 3, (1, -2), 0.0, i as f64 * step, 0.0, cover).ridge)
                .collect();
            let peaks: Vec<usize> = (1..n - 1)
                .filter(|&i| ridge[i] > ridge[i - 1] && ridge[i] >= ridge[i + 1])
                .collect();
            let span = (peaks[peaks.len() - 1] - peaks[0]) as f64 * step;
            let spacing = span / (peaks.len() - 1) as f64;
            assert!(
                (0.95 * wl..=1.05 * wl).contains(&spacing),
                "train {j}: spacing {spacing} m for {wl} m"
            );
        }
    }

    /// Off a wedge and in the inner wedge the folds are exactly the interior
    /// train; in the outer wedge exactly the foothill trains.
    #[test]
    fn wedge_fold_hands_over_from_interior_to_foothill_trains() {
        let p = UpliftParams::default();
        for (x, z, deg) in [(1000.0, 2000.0, 20.0), (-35_000.0, 7000.0, 133.0)] {
            let interior = fold_train(&p, 9, (0, 1), x, z, deg);
            let foothill = foothill_train(&p, 9, (0, 1), x, z, deg, 4500.0);
            for pos in [0.0, 0.1, FOOTHILL_ZONE.0] {
                assert_eq!(wedge_fold(&p, 9, (0, 1), x, z, deg, 4500.0, pos), interior);
            }
            for pos in [FOOTHILL_ZONE.1, 0.8, 1.0] {
                assert_eq!(wedge_fold(&p, 9, (0, 1), x, z, deg, 4500.0, pos), foothill);
            }
            let middle = foothill_weight(0.5 * (FOOTHILL_ZONE.0 + FOOTHILL_ZONE.1));
            assert!((middle - 0.5).abs() < 1e-12, "{middle}");
        }
    }

    /// KTD13: the zone blend and a gradual change in cover add no step. Walking
    /// one block (25 m) at a time across and along strike through a synthetic
    /// 80 km wedge, with the wedge position rising from 0 to 1 and the cover
    /// from 500 m to 12 km (so the cell crosses the interior train and all four
    /// foothill trains), the blended fold never changes between neighbouring
    /// blocks by more than the largest change of any single train there plus
    /// 0.01 (a fiftieth of a crest). A single train's own changes are
    /// `fold_relief_is_continuous_across_troughs`'s, not the blend's.
    #[test]
    fn zone_blend_and_cover_change_add_no_step() {
        let p = UpliftParams::default();
        let length = 80_000.0;
        let step = 25.0;
        let samples = (length / step) as usize;
        let mut worst = 0.0f64;
        for (deg, across) in [(37.0, true), (37.0, false), (98.0, true), (160.0, false)] {
            let (c, s) = (
                libm::cos(f64::to_radians(deg)),
                libm::sin(f64::to_radians(deg)),
            );
            let mut last: Option<(f64, Vec<f64>)> = None;
            for i in 0..samples {
                let a = i as f64 * step;
                let t = a / length;
                // Across strike runs along the strike normal; along strike
                // along the strike itself, 1 km off the origin.
                let (x, z) = if across {
                    (-a * s + 3000.0, a * c - 1000.0)
                } else {
                    (a * c - 1000.0 * s, a * s + 1000.0 * c)
                };
                let cover = 500.0 + 11_500.0 * t;
                let blended = wedge_fold(&p, 4, (2, -1), x, z, deg, cover, t).centred;
                let mut own = vec![fold_train(&p, 4, (2, -1), x, z, deg).centred];
                // Each foothill train alone: the cover that targets it exactly.
                own.extend((0..FOOTHILL_TRAINS).map(|j| {
                    let alone = foothill_wavelength(&p, j) / f64::from(p.foothill_cover_ratio);
                    foothill_train(&p, 4, (2, -1), x, z, deg, alone).centred
                }));
                let trains = own.iter().copied().fold(0.0f64, |m, v| m.max(v.abs()));
                assert!(trains <= 0.5 && blended.abs() <= 0.5, "{deg}: {blended}");
                if let Some((prev, prev_own)) = last {
                    let train_step = own
                        .iter()
                        .zip(&prev_own)
                        .map(|(v, w)| (v - w).abs())
                        .fold(0.0f64, f64::max);
                    let extra = (blended - prev).abs() - train_step;
                    worst = worst.max(extra);
                }
                last = Some((blended, own));
            }
        }
        println!("largest step the blend adds: {worst}");
        assert!(worst <= 0.01, "blend adds a step of {worst}");
    }

    /// KTD15: fold relief is continuous across the troughs between bands.
    /// Walking one block (25 m) at a time across and along strike over 40
    /// bands of the interior train and of every foothill train alone, at
    /// bin-centre and blended strikes, the centred field never changes between
    /// neighbouring blocks by more than 0.04 (a smooth flank changes by at most
    /// about 0.03 per block at the interior wavelength). Each band has its own
    /// plunge and amplitude, and taking the band mean off with each band's own
    /// factor stepped the field by up to half a crest in every trough.
    #[test]
    fn fold_relief_is_continuous_across_troughs() {
        let p = UpliftParams::default();
        let step = 25.0;
        let mut worst = 0.0f64;
        let mut trains: Vec<(f64, Option<f64>)> = vec![(f64::from(p.fold_wavelength_m), None)];
        trains.extend((0..FOOTHILL_TRAINS).map(|j| {
            let wl = foothill_wavelength(&p, j);
            (wl, Some(wl / f64::from(p.foothill_cover_ratio)))
        }));
        for (wl, cover) in trains {
            let sample = |x: f64, z: f64, deg: f64| match cover {
                None => fold_train(&p, 6, (1, 0), x, z, deg).centred,
                Some(c) => foothill_train(&p, 6, (1, 0), x, z, deg, c).centred,
            };
            for (deg, along, across_line) in [
                (0.0, 3000.0, true),
                (37.0, -12_000.0, true),
                (105.0, 8000.0, true),
                (0.0, 0.3, false),
                (52.0, 0.85, false),
            ] {
                let (c, s) = (
                    libm::cos(f64::to_radians(deg)),
                    libm::sin(f64::to_radians(deg)),
                );
                let samples = (40.0 * wl / step) as usize;
                let mut last: Option<f64> = None;
                for i in 0..samples {
                    let a = i as f64 * step;
                    // Across strike at `along` m along it, or along strike at
                    // `along` bands across it (near a trough or a crest).
                    let (x, z) = if across_line {
                        (along * c - a * s, along * s + a * c)
                    } else {
                        let across = along * wl;
                        (a * c - across * s, a * s + across * c)
                    };
                    let v = sample(x, z, deg);
                    if let Some(prev) = last {
                        worst = worst.max((v - prev).abs());
                    }
                    last = Some(v);
                }
            }
        }
        println!("largest fold relief change per block: {worst}");
        assert!(worst <= 0.04, "fold relief steps by {worst} between blocks");
    }

    /// The blended folds stay zero-mean across strike and inside -0.5..=0.5:
    /// over 40 bands of the longest foothill wavelength on lines across
    /// bin-centre strikes, at a mixed zone weight and at covers that pick one
    /// foothill train or blend two, the centred field averages within 0.01 of
    /// zero and reaches both signs.
    #[test]
    fn wedge_folds_average_zero_across_strike() {
        let p = UpliftParams::default();
        let wl = f64::from(p.foothill_wavelength_max_m);
        for (along, deg, cover, pos) in [
            (1000.0, 0.0, 3000.0, 0.35),
            (12_345.0, 30.0, 5000.0, 0.8),
            (-7000.0, 75.0, 7000.0, 0.3),
        ] {
            let (c, s) = (
                libm::cos(f64::to_radians(deg)),
                libm::sin(f64::to_radians(deg)),
            );
            let values: Vec<f64> = (0..4000)
                .map(|i| {
                    let across = i as f64 * wl / 100.0;
                    let (x, z) = (along * c - across * s, along * s + across * c);
                    wedge_fold(&p, 5, (0, 1), x, z, deg, cover, pos).centred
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

    /// AE9 / KTD18: collision fold crests are long domes broken by saddles,
    /// not rows of cones. At the default collision spacing (cover that targets
    /// 12 km), following each crest along strike for 150 km at bin-centre
    /// strikes (0 and 45 degrees) and mid-bin strikes (7.5 and 52.5 degrees),
    /// where `train_at` mixes two trains 15 degrees apart equally, every dome
    /// between two saddles is at least 20 km long. A saddle is a local minimum
    /// of the crest profile below half of the higher crest within 15 km on
    /// each side, and a dome rises to at least twice both its saddles and 0.1
    /// (80 m at the full fold amplitude) above them (a wiggle on a low shelf
    /// inside one saddle zone is not a dome). KTD18 predicts beats about 12 km / (2 sin 7.5 deg) = 46 km
    /// apart at mid-bin strikes.
    #[test]
    fn collision_fold_domes_are_at_least_20_km_long() {
        let p = UpliftParams::default();
        let cover = 12_000.0 / f64::from(p.collision_cover_ratio);
        let (across_step, along_step) = (100.0, 200.0);
        // A fifth of a median crest: 80 m at the full fold amplitude.
        const DOME_RISE: f64 = 0.1;
        let mut all = Vec::new();
        for deg in [0.0f64, 7.5, 45.0, 52.5] {
            let (c, s) = (libm::cos(deg.to_radians()), libm::sin(deg.to_radians()));
            let at = |along: f64, across: f64| {
                let (x, z) = (along * c - across * s, along * s + across * c);
                collision_fold(&p, 5, (1, 2), x, z, deg, cover).centred
            };
            let start: Vec<f64> = (0..1200).map(|j| at(0.0, j as f64 * across_step)).collect();
            let crests: Vec<usize> = (1..start.len() - 1)
                .filter(|&j| start[j] > start[j - 1] && start[j] >= start[j + 1] && start[j] > 0.05)
                .collect();
            let mut domes = Vec::new();
            for &j in &crests {
                let mut across = j as f64 * across_step;
                let profile: Vec<f64> = (0..750)
                    .map(|i| {
                        let along = i as f64 * along_step;
                        let (v, t) = (-15..=15)
                            .map(|k| {
                                let t = across + f64::from(k) * across_step;
                                (at(along, t), t)
                            })
                            .fold((f64::MIN, across), |b, v| if v.0 > b.0 { v } else { b });
                        across = t;
                        v
                    })
                    .collect();
                let reach = (15_000.0 / along_step) as usize;
                let saddles: Vec<usize> = (1..profile.len() - 1)
                    .filter(|&i| {
                        let v = profile[i];
                        let before = profile[i.saturating_sub(reach)..i]
                            .iter()
                            .copied()
                            .fold(f64::MIN, f64::max);
                        let after = profile[i + 1..(i + 1 + reach).min(profile.len())]
                            .iter()
                            .copied()
                            .fold(f64::MIN, f64::max);
                        v < profile[i - 1] && v <= profile[i + 1] && v < 0.5 * before.min(after)
                    })
                    .collect();
                // A dome stands at least twice as high as both its saddles
                // and `DOME_RISE` above them; a wiggle on a low shelf between
                // two saddles is one saddle zone, so the higher saddle of
                // such a pair is dropped.
                let mut saddles = saddles;
                while let Some(k) = (0..saddles.len().saturating_sub(1)).find(|&k| {
                    let (a, b) = (saddles[k], saddles[k + 1]);
                    let top = profile[a..=b].iter().copied().fold(f64::MIN, f64::max);
                    let saddle = profile[a].max(profile[b]);
                    top < (2.0 * saddle).max(saddle + DOME_RISE)
                }) {
                    let drop = if profile[saddles[k]] >= profile[saddles[k + 1]] {
                        k
                    } else {
                        k + 1
                    };
                    saddles.remove(drop);
                }
                domes.extend(
                    saddles
                        .windows(2)
                        .map(|w| (w[1] - w[0]) as f64 * along_step),
                );
            }
            domes.sort_by(f64::total_cmp);
            println!(
                "strike {deg}: {} crests, {} domes, shortest {} m, median {} m",
                crests.len(),
                domes.len(),
                domes.first().copied().unwrap_or(0.0),
                domes.get(domes.len() / 2).copied().unwrap_or(0.0)
            );
            all.extend(domes);
        }
        assert!(all.len() >= 10, "only {} domes", all.len());
        let short = all.iter().filter(|&&d| d < 20_000.0).count();
        assert_eq!(
            short,
            0,
            "{short} of {} domes shorter than 20 km",
            all.len()
        );
    }
}
