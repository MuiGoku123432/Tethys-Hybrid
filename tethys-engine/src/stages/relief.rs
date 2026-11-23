//! Relief stage: the final surface in metres relative to the sea-level datum.
//! Ranges are the isostatic highlands of thickened crust before erosion; the
//! relief stage gives them their form:
//!
//! - **Range age.** On orogenic cells (collisions, arcs, accreted terranes,
//!   retro-arc fold-thrust belts) the elevation excess above the regional base
//!   (the smoothed level of the surrounding land without an orogeny) is spread
//!   laterally by a kernel whose width grows with orogeny age. The smoothing
//!   draws only from the belt's own cells (same `event_id`) and writes to the
//!   belt and to adjacent land without an orogeny, so an old belt sinks, widens
//!   and tapers past its code edge without borrowing a neighbouring belt's
//!   height; active cells are untouched.
//! - **Fold ridges.** `uplift/fold_relief`, the zero-mean fold-train layout,
//!   enters height scaled by a fold amplitude that decays with age to a faint
//!   residual, so young belts carry parallel ridges and valleys without a
//!   second range height on top of the isostatic elevation. The uplift rate
//!   stays out of height.
//! - **Detail noise.** The shared `crate::noise` gradient noise, its amplitude
//!   reduced on old orogenic cells.
//!
//! The fold and noise terms taper to zero at sea level, and no term moves a cell
//! across sea level (RESEARCH Pitfall 7), so relief never places land or ranges
//! (ENG-07). With zero noise, zero fold amplitude and zero smoothing width the
//! height is the crust elevation bit for bit.

use serde::{Deserialize, Serialize};

use crate::mapfile::{DType, Layer, LayerData};
use crate::noise::{fbm, smoothstep};
use crate::params::{ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx};
use crate::stages::uplift::FULL_STRAIN;

const SALT_RELIEF: u64 = 0x5245_4c49; // "RELI"

const OUTPUTS: &[LayerSpec] = &[LayerSpec {
    name: "height",
    units: "m",
    meaning: "surface elevation relative to sea level datum",
    valid: (-10_000.0, 12_000.0),
    dtype: DType::F32,
    signed: true,
}];

pub struct Relief;

/// Detail-noise parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ReliefParams {
    /// Largest detail-noise excursion in metres; 0 adds exactly nothing.
    pub noise_amplitude_m: f32,
    /// Wavelength of the first (coarsest) octave, in metres.
    pub noise_wavelength_m: f32,
    pub octaves: u32,
    /// Frequency multiplier per octave.
    pub lacunarity: f32,
    /// Amplitude multiplier per octave.
    pub gain: f32,
    /// Noise amplitude tapers to zero this far above or below sea level (0: no
    /// taper).
    pub noise_taper_m: f32,
    /// Crest-to-trough height of the fold ridges on a fully folded young belt,
    /// in metres; 0 keeps folds out of height.
    pub fold_amplitude_m: f32,
    /// E-folding age of the fold amplitude, in Myr.
    pub fold_age_decay_myr: f32,
    /// Share of the fold amplitude old belts keep: faint traces, never zero.
    pub fold_residual_frac: f32,
    /// Strain at which a belt's folds reach the full fold amplitude in height.
    /// The fold layout reaches full strength only at 0.5 strain, so belts
    /// between this and 0.5 (strongly coupled retro-arc belts) have their folds
    /// scaled up to full height.
    pub fold_full_strain: f32,
    /// Lateral smoothing width of an old belt's elevation excess, in metres
    /// (twice the kernel's standard deviation); 0 disables age smoothing.
    pub smooth_width_old_m: f32,
    /// Age at which the smoothing width reaches `smooth_width_old_m` and the
    /// noise falls to `noise_old_frac`, in Myr.
    pub smooth_age_scale_myr: f32,
    /// Share of the noise amplitude old orogenic belts keep.
    pub noise_old_frac: f32,
}

impl Default for ReliefParams {
    fn default() -> Self {
        Self {
            noise_amplitude_m: 150.0,
            noise_wavelength_m: 6000.0,
            octaves: 5,
            lacunarity: 2.0,
            gain: 0.5,
            noise_taper_m: 200.0,
            fold_amplitude_m: 800.0,
            fold_age_decay_myr: 140.0,
            fold_residual_frac: 0.1,
            fold_full_strain: 0.1,
            smooth_width_old_m: 20_000.0,
            smooth_age_scale_myr: 400.0,
            noise_old_frac: 0.3,
        }
    }
}

impl ReliefParams {
    /// Range checks naming `relief.{field}`. NaN fails every range check.
    fn validate(&self) -> Result<(), ParamError> {
        if !(0.0..=2000.0).contains(&self.noise_amplitude_m) {
            return Err(relief_error("noise_amplitude_m", "must be in 0..=2000"));
        }
        if !(500.0..=100_000.0).contains(&self.noise_wavelength_m) {
            return Err(relief_error(
                "noise_wavelength_m",
                "must be in 500..=100000",
            ));
        }
        // At most 8 octaves bounds per-cell work (T-01-10).
        if !(1..=8).contains(&self.octaves) {
            return Err(relief_error("octaves", "must be in 1..=8"));
        }
        if !(1.5..=3.0).contains(&self.lacunarity) {
            return Err(relief_error("lacunarity", "must be in 1.5..=3.0"));
        }
        if !(0.2..=0.8).contains(&self.gain) {
            return Err(relief_error("gain", "must be in 0.2..=0.8"));
        }
        if !(0.0..=2000.0).contains(&self.noise_taper_m) {
            return Err(relief_error("noise_taper_m", "must be in 0..=2000"));
        }
        if !(0.0..=3000.0).contains(&self.fold_amplitude_m) {
            return Err(relief_error("fold_amplitude_m", "must be in 0..=3000"));
        }
        if !(1.0..=5000.0).contains(&self.fold_age_decay_myr) {
            return Err(relief_error("fold_age_decay_myr", "must be in 1..=5000"));
        }
        if !(0.0..=1.0).contains(&self.fold_residual_frac) {
            return Err(relief_error("fold_residual_frac", "must be in 0..=1"));
        }
        // Up to the strain at which the fold layout itself is full.
        if !(0.01..=FULL_STRAIN as f32).contains(&self.fold_full_strain) {
            return Err(relief_error("fold_full_strain", "must be in 0.01..=0.5"));
        }
        if !(0.0..=50_000.0).contains(&self.smooth_width_old_m) {
            return Err(relief_error("smooth_width_old_m", "must be in 0..=50000"));
        }
        if !(1.0..=5000.0).contains(&self.smooth_age_scale_myr) {
            return Err(relief_error("smooth_age_scale_myr", "must be in 1..=5000"));
        }
        if !(0.0..=1.0).contains(&self.noise_old_frac) {
            return Err(relief_error("noise_old_frac", "must be in 0..=1"));
        }
        Ok(())
    }
}

fn relief_error(field: &str, message: &str) -> ParamError {
    ParamError {
        field: format!("relief.{field}"),
        message: message.to_owned(),
    }
}

impl Stage for Relief {
    fn name(&self) -> &'static str {
        "relief"
    }

    fn code_version(&self) -> u32 {
        4
    }

    fn inputs(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("crust", "elevation"),
            ("tectonics", "orogeny_type"),
            ("tectonics", "orogeny_age"),
            ("tectonics", "event_id"),
            ("tectonics", "strain"),
            ("uplift", "fold_relief"),
        ]
    }

    fn outputs(&self) -> &'static [LayerSpec] {
        OUTPUTS
    }

    fn resolve_params(&self, section: Option<&serde_json::Value>) -> Result<Vec<u8>, ParamError> {
        let (params, bytes): (ReliefParams, Vec<u8>) = resolve_section(section, "relief")?;
        params.validate()?;
        Ok(bytes)
    }

    fn run(
        &self,
        ctx: &StageCtx,
        inputs: &Inputs,
        params_json: &[u8],
    ) -> Result<Vec<Layer>, EngineError> {
        let p: ReliefParams =
            serde_json::from_slice(params_json).map_err(|e| EngineError::Stage {
                stage: "relief",
                message: format!("bad resolved parameters: {e}"),
            })?;
        let elevation = inputs.f32("crust", "elevation");
        let orogeny = inputs.u8("tectonics", "orogeny_type");
        let age = inputs.f32("tectonics", "orogeny_age");
        let strain = inputs.f32("tectonics", "strain");
        let fold_relief = inputs.f32("uplift", "fold_relief");
        let spec = ctx.spec;
        let (w, h) = (spec.width_cells as usize, spec.height_cells as usize);
        let amplitude = f64::from(p.noise_amplitude_m);
        let taper_m = f64::from(p.noise_taper_m);
        let (lacunarity, gain) = (f64::from(p.lacunarity), f64::from(p.gain));
        let scale = spec.metres_per_cell / f64::from(p.noise_wavelength_m);
        let sea = spec.sea_level_m;

        let belts = Belts {
            elevation,
            orogeny,
            age,
            event: inputs.u8("tectonics", "event_id"),
            w,
            h,
            sea,
        };
        let surface = age_smoothed(&belts, &p, spec.metres_per_cell);

        let mut height = Vec::with_capacity(w * h);
        for z in 0..h {
            for x in 0..w {
                let i = z * w + x;
                let (e, s) = (elevation[i], surface[i]);
                let old = orogenic(orogeny[i]).then(|| f64::from(age[i]));
                let fold = if p.fold_amplitude_m > 0.0 && fold_relief[i] != 0.0 {
                    fold_metres(&p, old.unwrap_or(0.0), fold_relief[i], strain[i])
                } else {
                    0.0
                };
                // Zero amplitude skips the noise term.
                let noise = if p.noise_amplitude_m > 0.0 {
                    let n = fbm(
                        spec.seed,
                        SALT_RELIEF,
                        spec.k,
                        p.octaves,
                        lacunarity,
                        gain,
                        (x as f64 + 0.5) * scale,
                        (z as f64 + 0.5) * scale,
                    );
                    amplitude * old.map_or(1.0, |a| noise_factor(&p, a)) * n
                } else {
                    0.0
                };
                // Nothing to add or move: the height is the crust elevation,
                // bit for bit.
                if fold == 0.0 && noise == 0.0 && s.to_bits() == e.to_bits() {
                    height.push(e);
                    continue;
                }
                // A zero taper distance means no taper (and no 0 / 0).
                let taper = if taper_m > 0.0 {
                    smoothstep(f64::from((s - sea).abs()) / taper_m)
                } else {
                    1.0
                };
                let v = s + (taper * (fold + noise)) as f32;
                // No term moves a cell across sea level: land stops at sea level,
                // and water that would surface keeps its crust elevation.
                height.push(match (e >= sea, v >= sea) {
                    (true, false) => sea,
                    (false, true) => e,
                    _ => v,
                });
            }
        }
        Ok(vec![Layer {
            name: "height".to_owned(),
            data: LayerData::F32(height),
        }])
    }
}

/// Weight of the next coarser scale in the regional base (see `regional_base`):
/// small, so a scale that still sees land without an orogeny wins, large enough
/// that the hand-over between scales is gradual.
const BASE_HANDOVER: f64 = 0.02;
/// Weight of sea level under the coarsest base scale: only where that scale
/// sees almost no land without an orogeny does the base ease to sea level.
const BASE_SEA_WEIGHT: f64 = 1e-3;

/// Settings whose form the relief stage shapes by age: collision (1), arc (2),
/// accreted terrane (5) and retro-arc fold-thrust belt (6).
pub(crate) fn orogenic(code: u8) -> bool {
    matches!(code, 1 | 2 | 5 | 6)
}

/// Fold amplitude share at `age` Myr: exponential decay that stops at the
/// residual, so old belts keep faint traces.
fn fold_factor(p: &ReliefParams, age: f64) -> f64 {
    libm::exp(-age / f64::from(p.fold_age_decay_myr)).max(f64::from(p.fold_residual_frac))
}

/// Fold term in metres. The uplift layout reaches full strength at
/// `FULL_STRAIN`; here folds reach full height already at `fold_full_strain`,
/// so strongly coupled retro-arc belts, whose strain stays well below
/// `FULL_STRAIN`, still carry distinct ridges. `layout * gain` stays within
/// -0.5..=0.5, so crest to trough never exceeds the fold amplitude.
fn fold_metres(p: &ReliefParams, age: f64, layout: f32, strain: f32) -> f64 {
    let full = f64::from(p.fold_full_strain);
    let gain = FULL_STRAIN / f64::from(strain).clamp(full, FULL_STRAIN);
    f64::from(p.fold_amplitude_m) * fold_factor(p, age) * f64::from(layout) * gain
}

/// Share of the noise amplitude an orogenic cell keeps at `age` Myr.
fn noise_factor(p: &ReliefParams, age: f64) -> f64 {
    let old = smoothstep(age / f64::from(p.smooth_age_scale_myr));
    1.0 - (1.0 - f64::from(p.noise_old_frac)) * old
}

/// Smoothing width in metres at `age` Myr: 0 while active, growing to
/// `smooth_width_old_m` at `smooth_age_scale_myr`.
fn smooth_width_m(p: &ReliefParams, age: f64) -> f64 {
    f64::from(p.smooth_width_old_m) * smoothstep(age / f64::from(p.smooth_age_scale_myr))
}

/// Radius in cells of the box that, applied three times, gives a kernel of
/// standard deviation `sigma_cells` (variance r (r + 1) for three passes).
fn box_radius(sigma_cells: f64) -> usize {
    ((libm::sqrt(1.0 + 4.0 * sigma_cells * sigma_cells) - 1.0) / 2.0).round() as usize
}

/// The rasters age smoothing reads.
struct Belts<'a> {
    elevation: &'a [f32],
    orogeny: &'a [u8],
    age: &'a [f32],
    event: &'a [u8],
    w: usize,
    h: usize,
    sea: f32,
}

/// A rectangle of the grid, `x0..x1` by `z0..z1`.
#[derive(Clone, Copy)]
struct Region {
    x0: usize,
    x1: usize,
    z0: usize,
    z1: usize,
}

impl Region {
    fn width(&self) -> usize {
        self.x1 - self.x0
    }

    fn cells(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        (self.z0..self.z1).flat_map(move |z| (self.x0..self.x1).map(move |x| (x, z)))
    }
}

/// Elevation with each old belt's excess smoothed by age. The excess is the
/// elevation above the regional base (`regional_base`). Per belt (orogenic
/// land cells of one `event_id`) the kernel width is that of its oldest cell,
/// and each cell takes a share of the smoothing, its own width over the
/// belt's. The belt's moving excess (excess times share) is spread by a
/// convolution normalised over all land in reach, so only the belt's own
/// cells give height while every other land cell, the belt's active cells and
/// other belts included, counts as zero excess: the belt sinks and widens,
/// its height spreads onto adjacent land without an orogeny and tapers past
/// the code edge; where several belts reach the same land their spreads are
/// blended by presence, so land beside a belt follows it. Each belt cell
/// blends its own excess with the spread by its share, so active cells (share
/// 0) keep their elevation bit for bit; other belts and water are never
/// written; land without an orogeny gains the spread.
fn age_smoothed(b: &Belts, p: &ReliefParams, mpc: f64) -> Vec<f32> {
    let mut surface = b.elevation.to_vec();
    if p.smooth_width_old_m <= 0.0 {
        return surface;
    }
    let n = b.w * b.h;
    let land = |i: usize| b.elevation[i] >= b.sea;
    let plain = |i: usize| land(i) && !orogenic(b.orogeny[i]);
    let in_belt = |i: usize| land(i) && orogenic(b.orogeny[i]);
    // Kernel radius per belt, from its oldest land cell; 0 skips the belt.
    let mut oldest = [0.0f64; 256];
    for i in (0..n).filter(|&i| in_belt(i)) {
        let slot = &mut oldest[usize::from(b.event[i])];
        *slot = slot.max(f64::from(b.age[i]));
    }
    let radius: Vec<usize> = oldest
        .iter()
        .map(|&a| box_radius(smooth_width_m(p, a) / 2.0 / mpc))
        .collect();
    if (0..n).all(|i| !in_belt(i) || radius[usize::from(b.event[i])] == 0) {
        return surface;
    }
    let base = regional_base(b, &plain, p, mpc);

    // Spread onto land without an orogeny: each belt's spread weighted by its
    // presence there (its share-weighted cells in reach), summed, then divided
    // by the summed presence.
    let (mut spread, mut presence) = (vec![0.0f64; n], vec![0.0f64; n]);
    for (id, &r) in radius.iter().enumerate() {
        if r == 0 {
            continue;
        }
        let member = |i: usize| in_belt(i) && usize::from(b.event[i]) == id;
        let Some(region) = belt_region(b, &member, 6 * r) else {
            continue;
        };
        let full_width = smooth_width_m(p, oldest[id]);
        let share = |i: usize| (smooth_width_m(p, f64::from(b.age[i])) / full_width).min(1.0);
        let rw = region.width();
        let cells = rw * (region.z1 - region.z0);
        let (mut moving, mut held, mut members, mut weight) = (
            vec![0.0f64; cells],
            vec![0.0f64; cells],
            vec![0.0f64; cells],
            vec![0.0f64; cells],
        );
        for (x, z) in region.cells() {
            let (i, k) = (z * b.w + x, (z - region.z0) * rw + (x - region.x0));
            if member(i) {
                let t = share(i);
                moving[k] = t * (f64::from(b.elevation[i]) - base[i]);
                held[k] = t;
                members[k] = 1.0;
            }
            if land(i) {
                weight[k] = 1.0;
            }
        }
        let local = Region {
            x0: 0,
            x1: rw,
            z0: 0,
            z1: region.z1 - region.z0,
        };
        let (moving_s, held_s, members_s, weight_s) = (
            gaussian_box(&moving, local, r, 3),
            gaussian_box(&held, local, r, 3),
            gaussian_box(&members, local, r, 3),
            gaussian_box(&weight, local, r, 3),
        );
        for (x, z) in region.cells() {
            let (i, k) = (z * b.w + x, (z - region.z0) * rw + (x - region.x0));
            if member(i) {
                let t = share(i);
                if t > 0.0 {
                    let own = f64::from(b.elevation[i]) - base[i];
                    let smoothed = moving_s[k] / weight_s[k];
                    surface[i] = (base[i] + (1.0 - t) * own + t * smoothed) as f32;
                }
            } else if plain(i) && moving_s[k] != 0.0 {
                // Like a belt cell, land takes the spread times a share: the
                // mean share of the belt cells in reach, so it meets the belt's
                // edge cells level.
                let here = held_s[k] / weight_s[k];
                let t = held_s[k] / members_s[k];
                spread[i] += here * t * moving_s[k] / weight_s[k];
                presence[i] += here;
            }
        }
    }
    for i in 0..n {
        if spread[i] != 0.0 && presence[i] > 0.0 {
            surface[i] = (f64::from(b.elevation[i]) + spread[i] / presence[i]) as f32;
        }
    }
    surface
}

/// The regional base level: the elevation of land without an orogeny
/// (`plain`), carried into the belts. Box-smoothed plain elevation at three
/// scales (the 3 x 3 neighbours, an eighth of `smooth_width_old_m` and
/// `smooth_width_old_m`), each normalised by the plain share it saw and handed
/// to the next finer scale with weight `BASE_HANDOVER`: next to plain land
/// the base is that land's local level, so a belt's edge meets its neighbours
/// without a step, and deep inside a wide belt it is the regional level. Where
/// no plain land is in reach it eases to sea level.
fn regional_base(
    b: &Belts,
    plain: &impl Fn(usize) -> bool,
    p: &ReliefParams,
    mpc: f64,
) -> Vec<f64> {
    let n = b.w * b.h;
    let whole = Region {
        x0: 0,
        x1: b.w,
        z0: 0,
        z1: b.h,
    };
    let mask: Vec<f64> = (0..n).map(|i| f64::from(u8::from(plain(i)))).collect();
    let level: Vec<f64> = (0..n)
        .map(|i| mask[i] * f64::from(b.elevation[i]))
        .collect();
    let width_cells = f64::from(p.smooth_width_old_m) / mpc;
    // (radius, passes): the finest scale is one 3 x 3 mean, so beside plain
    // land the base is the level of the adjacent cells.
    let scales = [
        (box_radius(width_cells), 3),
        (box_radius(width_cells / 8.0).max(1), 3),
        (1, 1),
    ];
    let mut base = vec![f64::from(b.sea); n];
    for (step, (r, passes)) in scales.into_iter().enumerate() {
        let (l, m) = (
            gaussian_box(&level, whole, r, passes),
            gaussian_box(&mask, whole, r, passes),
        );
        let handover = if step == 0 {
            BASE_SEA_WEIGHT
        } else {
            BASE_HANDOVER
        };
        for i in 0..n {
            base[i] = (l[i] + handover * base[i]) / (m[i] + handover);
        }
    }
    base
}

/// Bounding box of the cells `member` selects, grown by `margin` cells and
/// clipped to the grid; `None` when it selects none.
fn belt_region(b: &Belts, member: &impl Fn(usize) -> bool, margin: usize) -> Option<Region> {
    let mut bounds: Option<Region> = None;
    for i in (0..b.w * b.h).filter(|&i| member(i)) {
        let (x, z) = (i % b.w, i / b.w);
        let r = bounds.get_or_insert(Region {
            x0: x,
            x1: x + 1,
            z0: z,
            z1: z + 1,
        });
        r.x0 = r.x0.min(x);
        r.x1 = r.x1.max(x + 1);
        r.z0 = r.z0.min(z);
        r.z1 = r.z1.max(z + 1);
    }
    bounds.map(|r| Region {
        x0: r.x0.saturating_sub(margin),
        x1: (r.x1 + margin).min(b.w),
        z0: r.z0.saturating_sub(margin),
        z1: (r.z1 + margin).min(b.h),
    })
}

/// `passes` passes of a separable box mean of radius `r` over a
/// `region`-shaped raster (row-major, `region.width()` wide), zero outside it;
/// three passes are close to a Gaussian of standard deviation sqrt(r (r + 1)).
/// Each pass sums a window by
/// prefix differences in a fixed order, so the result does not depend on how
/// the grid is visited, and a window over zeros is exactly zero.
fn gaussian_box(values: &[f64], region: Region, r: usize, passes: usize) -> Vec<f64> {
    let (w, h) = (region.width(), region.z1 - region.z0);
    let mut field = values.to_vec();
    let mut prefix = vec![0.0f64; w.max(h) + 1];
    let window = |i: usize, len: usize| (i.saturating_sub(r), (i + r + 1).min(len));
    let span = (2 * r + 1) as f64;
    for _ in 0..passes {
        let mut rows = vec![0.0f64; w * h];
        for z in 0..h {
            for x in 0..w {
                prefix[x + 1] = prefix[x] + field[z * w + x];
            }
            for x in 0..w {
                let (lo, hi) = window(x, w);
                rows[z * w + x] = (prefix[hi] - prefix[lo]) / span;
            }
        }
        for x in 0..w {
            for z in 0..h {
                prefix[z + 1] = prefix[z] + rows[z * w + x];
            }
            for z in 0..h {
                let (lo, hi) = window(z, h);
                field[z * w + x] = (prefix[hi] - prefix[lo]) / span;
            }
        }
    }
    field
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_pass_and_too_many_octaves_are_rejected() {
        assert_eq!(ReliefParams::default().validate(), Ok(()));
        let p = ReliefParams {
            octaves: 9,
            ..ReliefParams::default()
        };
        assert_eq!(p.validate().unwrap_err().field, "relief.octaves");
    }

    #[test]
    fn out_of_range_age_and_fold_settings_are_rejected() {
        type Break = fn(&mut ReliefParams);
        let cases: [(&str, Break); 7] = [
            ("fold_amplitude_m", |p| p.fold_amplitude_m = -1.0),
            ("fold_age_decay_myr", |p| p.fold_age_decay_myr = 0.0),
            ("fold_residual_frac", |p| p.fold_residual_frac = 1.5),
            ("fold_full_strain", |p| p.fold_full_strain = 0.6),
            ("smooth_width_old_m", |p| p.smooth_width_old_m = f32::NAN),
            ("smooth_age_scale_myr", |p| p.smooth_age_scale_myr = 0.0),
            ("noise_old_frac", |p| p.noise_old_frac = -0.1),
        ];
        for (field, break_it) in cases {
            let mut p = ReliefParams::default();
            break_it(&mut p);
            assert_eq!(p.validate().unwrap_err().field, format!("relief.{field}"));
        }
    }

    /// The default age curves: active belts are untouched and keep full fold
    /// and noise amplitude; at about 100 Myr folds are about half and smoothing
    /// a few km; from about 400 Myr folds are a faint residual, smoothing is
    /// 15-25 km wide and noise is low.
    #[test]
    fn default_age_curves_follow_the_range_age_table() {
        let p = ReliefParams::default();
        assert_eq!(smooth_width_m(&p, 0.0), 0.0);
        assert_eq!(fold_factor(&p, 0.0), 1.0);
        assert_eq!(noise_factor(&p, 0.0), 1.0);

        let half = fold_factor(&p, 100.0);
        assert!((0.4..=0.6).contains(&half), "fold share at 100 Myr {half}");
        let few_km = smooth_width_m(&p, 100.0);
        assert!((2000.0..=5000.0).contains(&few_km), "{few_km} m at 100 Myr");
        assert!(noise_factor(&p, 100.0) < 1.0);

        for age in [400.0, 600.0] {
            assert_eq!(fold_factor(&p, age), f64::from(p.fold_residual_frac));
            let width = smooth_width_m(&p, age);
            assert!(
                (15_000.0..=25_000.0).contains(&width),
                "{width} m at {age} Myr"
            );
            assert!(noise_factor(&p, age) <= 0.5, "noise share at {age} Myr");
        }
    }

    /// Folds reach full height at `fold_full_strain` and never exceed half the
    /// fold amplitude: below it they grow with strain, and between it and the
    /// layout's full strain the gain cancels the layout's strain scaling.
    #[test]
    fn fold_height_saturates_at_the_full_fold_strain() {
        let p = ReliefParams::default();
        let amp = f64::from(p.fold_amplitude_m);
        let layout = |strain: f32, centred: f32| centred * (strain / 0.5).min(1.0);
        for strain in [0.1, 0.25, 0.5, 2.0] {
            let crest = fold_metres(&p, 0.0, layout(strain, 0.5), strain);
            assert!(
                (crest - 0.5 * amp).abs() < 1e-3,
                "strain {strain}: {crest} m"
            );
        }
        let weak = fold_metres(&p, 0.0, layout(0.05, 0.5), 0.05);
        assert!((weak - 0.25 * amp).abs() < 1e-3, "strain 0.05: {weak} m");
    }

    /// The blur keeps constants (away from the border) and mass, leaves windows
    /// of zeros exactly zero and is symmetric up to rounding.
    #[test]
    fn gaussian_box_keeps_constants_and_exact_zeros() {
        let region = Region {
            x0: 0,
            x1: 40,
            z0: 0,
            z1: 30,
        };
        let ones = vec![1.0; 40 * 30];
        let blurred = gaussian_box(&ones, region, 2, 3);
        assert!((blurred[15 * 40 + 20] - 1.0).abs() < 1e-12);

        let mut spike = vec![0.0; 40 * 30];
        spike[15 * 40 + 10] = 1.0;
        let blurred = gaussian_box(&spike, region, 2, 3);
        assert_eq!(blurred[15 * 40 + 30], 0.0, "beyond the support");
        assert!((blurred[15 * 40 + 8] - blurred[15 * 40 + 12]).abs() < 1e-15);
        assert!((blurred[13 * 40 + 10] - blurred[17 * 40 + 10]).abs() < 1e-15);
        let total: f64 = blurred.iter().sum();
        assert!((total - 1.0).abs() < 1e-12, "mass {total}");
    }
}
