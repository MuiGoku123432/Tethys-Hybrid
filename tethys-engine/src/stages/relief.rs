//! Relief stage: the final surface in metres relative to the sea-level datum.
//! Ranges are the isostatic highlands of thickened crust before erosion; the
//! relief stage gives them their form:
//!
//! - **Range age.** On orogenic cells (collisions, arcs, accreted terranes,
//!   retro-arc fold-thrust belts) the elevation excess above the regional base
//!   (the smoothed level of the surrounding land without an orogeny) is spread
//!   laterally by a kernel whose width grows with orogeny age, and spreads onto
//!   adjacent land without an orogeny, so an old belt sinks, widens and tapers
//!   past its code edge; active cells are untouched and lend no height. Each
//!   cell's smoothing width and share (of its belt, one `event_id`) taper
//!   toward a younger neighbour of any belt instead of switching at the event
//!   boundary, so belts meet without a step. Across the boundary to land
//!   without an orogeny the belt and plain rules blend over `type_blend_m`,
//!   so an old belt meets an old rift without a step. Smoothing widths and
//!   shares are averaged over `lift_taper_m`, and the lift land without an
//!   orogeny gains fades out over that distance from the belts and toward a
//!   young belt, so the apron spread onto lowland tapers instead of stopping.
//!   Old collision, arc or terrane crust that an active wedge reactivates
//!   counts by the younger of its orogeny and deformation ages (KTD9) here;
//!   in the fold and noise terms only old arc crust does.
//! - **Fold ridges.** `uplift/fold_relief`, the zero-mean fold-train layout,
//!   enters height scaled by a fold amplitude that decays with age to a faint
//!   residual, so young belts carry parallel ridges and valleys without a
//!   second range height on top of the isostatic elevation. The uplift rate
//!   stays out of height. Collision folds enter with a gain of 1, since uplift
//!   shapes them by belt position and fill rather than strain (KTD17).
//! - **Detail noise.** The shared `crate::noise` gradient noise, its amplitude
//!   reduced on old orogenic cells.
//!
//! The fold and noise terms taper to zero at sea level, and no term moves a cell
//! across sea level (RESEARCH Pitfall 7), so relief never places land or ranges
//! (ENG-07). With zero noise, zero fold amplitude and zero smoothing width the
//! height is the crust elevation bit for bit.

use serde::{Deserialize, Serialize};

use crate::grid::{WindowSums, exact_box_sum};
use crate::mapfile::{DType, Layer, LayerData};
use crate::noise::{fbm, smoothstep};
use crate::params::{ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx};
use crate::stages::uplift::{CellFrame, FULL_STRAIN};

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
    /// Width in metres over which age smoothing blends from the belt rule to
    /// the rule for land without an orogeny across the boundary between them,
    /// centred on the boundary.
    pub type_blend_m: f32,
    /// Distance in metres over which the lift that age smoothing gives land
    /// without an orogeny fades to zero away from the orogenic land; the
    /// smoothing widths and shares of the belts are averaged over the same
    /// reach.
    pub lift_taper_m: f32,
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
            type_blend_m: 4800.0,
            lift_taper_m: 24_000.0,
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
        if !(2400.0..=6400.0).contains(&self.type_blend_m) {
            return Err(relief_error("type_blend_m", "must be in 2400..=6400"));
        }
        if !(8000.0..=32_000.0).contains(&self.lift_taper_m) {
            return Err(relief_error("lift_taper_m", "must be in 8000..=32000"));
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
        9
    }

    fn inputs(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("crust", "elevation"),
            ("tectonics", "orogeny_type"),
            ("tectonics", "orogeny_age"),
            ("tectonics", "event_id"),
            ("tectonics", "strain"),
            ("tectonics", "deform_age"),
            ("tectonics", "wedge_position"),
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
        // Event ids are u8 per tile; the belt tables take the wider world form.
        let event: Vec<u16> = inputs
            .u8("tectonics", "event_id")
            .iter()
            .map(|&e| u16::from(e))
            .collect();
        let t = ReliefInputs {
            elevation: inputs.f32("crust", "elevation"),
            orogeny: inputs.u8("tectonics", "orogeny_type"),
            orogeny_age: inputs.f32("tectonics", "orogeny_age"),
            deform_age: inputs.f32("tectonics", "deform_age"),
            wedge_position: inputs.f32("tectonics", "wedge_position"),
            strain: inputs.f32("tectonics", "strain"),
            fold_relief: inputs.f32("uplift", "fold_relief"),
            event: &event,
        };
        let spec = ctx.spec;
        let frame = CellFrame {
            w: spec.width_cells as usize,
            h: spec.height_cells as usize,
            mpc: spec.metres_per_cell,
            sea: spec.sea_level_m,
            seed: spec.seed,
            k: spec.k,
            origin: (0, 0),
            sums: WindowSums::Prefix,
        };
        let height = relief_height(&t, &frame, None, &p);
        Ok(vec![Layer {
            name: "height".to_owned(),
            data: LayerData::F32(height),
        }])
    }
}

/// The crust, tectonics and uplift layers the relief rules read, one value
/// per cell of their `CellFrame`.
#[derive(Clone, Copy)]
pub(crate) struct ReliefInputs<'a> {
    pub elevation: &'a [f32],
    pub orogeny: &'a [u8],
    pub orogeny_age: &'a [f32],
    pub deform_age: &'a [f32],
    pub wedge_position: &'a [f32],
    pub strain: &'a [f32],
    pub fold_relief: &'a [f32],
    pub event: &'a [u16],
}

/// The relief stage's `height` over frame `f`. `oldest` is the smoothing
/// width of each belt's oldest land cell, one entry per event id, measured
/// over the whole world (`oldest_widths`); `None` measures it on this grid
/// alone, as the per-tile stage does.
pub(crate) fn relief_height(
    t: &ReliefInputs,
    f: &CellFrame,
    oldest: Option<&[f64]>,
    p: &ReliefParams,
) -> Vec<f32> {
    let ReliefInputs {
        elevation,
        orogeny,
        orogeny_age,
        deform_age,
        wedge_position: wedge,
        strain,
        fold_relief,
        event,
    } = *t;
    let age = effective_age(orogeny, orogeny_age, deform_age, wedge, |c| c == ARC_CODE);
    let smooth_age = effective_age(orogeny, orogeny_age, deform_age, wedge, held);
    let (w, h) = (f.w, f.h);
    let amplitude = f64::from(p.noise_amplitude_m);
    let taper_m = f64::from(p.noise_taper_m);
    let (lacunarity, gain) = (f64::from(p.lacunarity), f64::from(p.gain));
    let scale = f.mpc / f64::from(p.noise_wavelength_m);
    let sea = f.sea;

    let belts = Belts {
        elevation,
        orogeny,
        age: &smooth_age,
        event,
        w,
        h,
        sea,
    };
    let surface = age_smoothed_with(&belts, p, f.mpc, f.sums, oldest);

    let mut height = Vec::with_capacity(w * h);
    for z in 0..h {
        for x in 0..w {
            let i = z * w + x;
            let (e, s) = (elevation[i], surface[i]);
            let old = orogenic(orogeny[i]).then(|| f64::from(age[i]));
            let fold = if p.fold_amplitude_m > 0.0 && fold_relief[i] != 0.0 {
                fold_metres(
                    p,
                    old.unwrap_or(0.0),
                    fold_relief[i],
                    strain[i],
                    orogeny[i] == COLLISION_CODE,
                )
            } else {
                0.0
            };
            // Zero amplitude skips the noise term.
            let noise = if p.noise_amplitude_m > 0.0 {
                let n = fbm(
                    f.seed,
                    SALT_RELIEF,
                    f.k,
                    p.octaves,
                    lacunarity,
                    gain,
                    ((f.origin.0 + x as i64) as f64 + 0.5) * scale,
                    ((f.origin.1 + z as i64) as f64 + 0.5) * scale,
                );
                amplitude * old.map_or(1.0, |a| noise_factor(p, a)) * n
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
    height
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

/// `tectonics/orogeny_type` code of a collision orogen.
const COLLISION_CODE: u8 = 1;
/// `tectonics/orogeny_type` code of a volcanic arc.
const ARC_CODE: u8 = 2;

/// Whether a cell holds an older code that an active wedge thickens without
/// restamping (KTD8, KTD20): a collision (1), an arc (2) or an accreted
/// terrane (5).
fn held(code: u8) -> bool {
    matches!(code, 1 | 2 | 5)
}

/// Age (Myr) relief shapes each cell by: its orogeny age, except that old
/// crust inside an active wedge (a cell whose code `reactivated` admits, with
/// orogeny age above 0 and a wedge position) takes the younger of its orogeny
/// and deformation ages (KTD9). The fold and noise terms admit arcs only (as
/// uplift's KTD13 rule), so the wedge interior beside the arc keeps young
/// folds and form. Age smoothing admits every held code (`held`): wedge crust
/// deposited into an old collision or terrane is young, so it lends no height
/// to the rest of its belt. Smoothing a reactivated old terrane by its
/// orogeny age alone spread the wedge's thickened crust over the terrane
/// around it and lifted it by hundreds of metres. The report likewise counts
/// reactivated old crust by its deformation age.
fn effective_age(
    orogeny: &[u8],
    age: &[f32],
    deform_age: &[f32],
    wedge: &[f32],
    reactivated: impl Fn(u8) -> bool,
) -> Vec<f32> {
    (0..age.len())
        .map(|i| {
            if reactivated(orogeny[i]) && age[i] > 0.0 && wedge[i] > 0.0 {
                age[i].min(deform_age[i])
            } else {
                age[i]
            }
        })
        .collect()
}

/// Distance over which a cell's smoothing share and width can rise from a
/// neighbour's to their full values, as a fraction of `smooth_width_old_m`
/// (KTD15): an old belt's smoothing tapers to a younger neighbour's over half
/// the widest smoothing width.
const SHARE_TAPER_FRAC: f64 = 0.5;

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
///
/// Collision cells take a gain of 1 (KTD17): their layout is shaped by belt
/// position and fill, not strain, since collision strain saturates and no
/// longer measures shortening.
pub(crate) fn fold_metres(
    p: &ReliefParams,
    age: f64,
    layout: f32,
    strain: f32,
    collision: bool,
) -> f64 {
    let full = f64::from(p.fold_full_strain);
    let gain = if collision {
        1.0
    } else {
        FULL_STRAIN / f64::from(strain).clamp(full, FULL_STRAIN)
    };
    f64::from(p.fold_amplitude_m) * fold_factor(p, age) * f64::from(layout) * gain
}

/// The tectonics layers age smoothing reads, for one continent.
pub(crate) struct SmoothingInputs<'a> {
    pub elevation: &'a [f32],
    pub orogeny: &'a [u8],
    pub orogeny_age: &'a [f32],
    pub deform_age: &'a [f32],
    pub wedge_position: &'a [f32],
    pub event: &'a [u16],
    pub w: usize,
    pub h: usize,
    pub sea: f32,
}

/// The age-smoothed surface the relief stage adds its fold and noise terms
/// to: `crust/elevation` plus the age-smoothing correction alone, by the
/// stage's own rule (the report measures the correction from it).
pub(crate) fn smoothed_surface(s: &SmoothingInputs, p: &ReliefParams, mpc: f64) -> Vec<f32> {
    let age = effective_age(
        s.orogeny,
        s.orogeny_age,
        s.deform_age,
        s.wedge_position,
        held,
    );
    let belts = Belts {
        elevation: s.elevation,
        orogeny: s.orogeny,
        age: &age,
        event: s.event,
        w: s.w,
        h: s.h,
        sea: s.sea,
    };
    age_smoothed(&belts, p, mpc)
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
    event: &'a [u16],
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
}

/// Number of smoothing widths, besides none, between which each cell
/// interpolates its own width (`age_smoothed`): evenly spaced up to
/// `smooth_width_old_m`.
const SMOOTH_LEVELS: usize = 6;

/// Elevation with each old belt's excess smoothed by age (KTD5, KTD15). The
/// excess is the elevation above the regional base (`regional_base`), never
/// below zero: a belt standing below the base has nothing to spread, and
/// filling such a deficit lifted relaxed coastal belts by hundreds of metres.
///
/// On orogenic land each cell has a share of the smoothing (its own smoothing
/// width over that of its belt's oldest cell, its belt being its `event_id`)
/// and a smoothing width of its own (`smooth_width_m` of its age). Both are
/// softened across belt boundaries (`cone_min`): neither may rise faster than
/// its full value over `SHARE_TAPER_FRAC` x `smooth_width_old_m` of distance,
/// so an old belt's smoothing fades toward a younger neighbour instead of
/// switching at the event boundary. The moving excess (excess times share) of
/// every orogenic cell, of any belt, is spread by a convolution normalised
/// over all land in reach, at `SMOOTH_LEVELS` fixed widths; each cell
/// interpolates between the two widths around its own. A young neighbour
/// (share 0) adds nothing, so no belt borrows a young belt's height. Each
/// orogenic cell moves from its own excess toward the spread by its share, so
/// active cells (share 0) keep their elevation bit for bit. Land without an
/// orogeny gains the spread times the mean share of the orogenic cells in
/// reach, at the width of the nearest orogenic cell, so it meets a belt's
/// edge level and an old belt tapers past its code edge.
///
/// The two rules blend across the boundary between orogenic land and land
/// without an orogeny (a rift, a strike-slip zone or ground without a
/// setting): each land cell has a belt membership (`membership`) ramping
/// from 0 to 1 over `type_blend_m` centred on the boundary, applied after
/// the share taper. Land without an orogeny inside the ramp takes the share
/// of its nearest orogenic cell, the moving excess, share and member count
/// each cell lends are weighted by its membership, and the correction mixes
/// the two rules by it (`blended_correction`), so the surface does not step
/// where the belt rule (which subtracts the cell's excess) meets the plain
/// rule (which does not). No rule depends on which setting the plain side
/// is. Water is never written.
///
/// The lift tapers away from the belts (`lift_taper_m`). Each land cell's
/// smoothing width and share are the mean of the belt cells' (above) within
/// the taper reach (a normalised box blur of a third of it, three passes),
/// so they vary smoothly across belts and onto the land beside them; a belt
/// cell's share never exceeds its own, an active cell keeps width 0 (so its
/// elevation, bit for bit), and land without an orogeny takes no share
/// above the cone rising from the belt shares (as within belts) and nothing
/// beyond the reach. The mean share in reach is capped by a cone rising at
/// the share-taper rate from every active cell, so land beside a young belt
/// is not lifted at its edge. On land without an orogeny a lift fades with
/// `1 - smoothstep(d / reach)`, `d` the chamfer distance to the nearest
/// orogenic land. Taking the width and share of the nearest orogenic cell
/// instead stepped the lift wherever that cell switched to another belt (to
/// zero where it switched to an active belt): the lift stopped dead.
fn age_smoothed(b: &Belts, p: &ReliefParams, mpc: f64) -> Vec<f32> {
    age_smoothed_with(b, p, mpc, WindowSums::Prefix, None)
}

/// Smoothing width of each belt's oldest land cell, one slot per event id
/// from 0 to the largest present.
fn belt_oldest(b: &Belts, p: &ReliefParams) -> Vec<f64> {
    let n = b.w * b.h;
    let in_belt = |i: usize| b.elevation[i] >= b.sea && orogenic(b.orogeny[i]);
    let slots = b
        .event
        .iter()
        .map(|&e| usize::from(e) + 1)
        .max()
        .unwrap_or(1);
    let mut oldest = vec![0.0f64; slots];
    for i in (0..n).filter(|&i| in_belt(i)) {
        let slot = &mut oldest[usize::from(b.event[i])];
        *slot = slot.max(smooth_width_m(p, f64::from(b.age[i])));
    }
    oldest
}

/// The world's table of each belt's oldest smoothing width (`belt_oldest`),
/// in metres per event id, over a whole w x h world grid whose sea level is
/// `sea`: a region or broad tile reads it instead of finding the oldest cell
/// of a belt in its own window.
#[expect(
    clippy::too_many_arguments,
    reason = "the grid's six layers and its size are independent"
)]
pub(crate) fn oldest_widths(
    elevation: &[f32],
    orogeny: &[u8],
    orogeny_age: &[f32],
    deform_age: &[f32],
    wedge_position: &[f32],
    event: &[u16],
    (w, h): (usize, usize),
    sea: f32,
    p: &ReliefParams,
) -> Vec<f64> {
    let age = effective_age(orogeny, orogeny_age, deform_age, wedge_position, held);
    let belts = Belts {
        elevation,
        orogeny,
        age: &age,
        event,
        w,
        h,
        sea,
    };
    belt_oldest(&belts, p)
}

/// `age_smoothed` with the window sums of `sums` and, when given, the
/// world's `oldest` table in place of the grid's own.
fn age_smoothed_with(
    b: &Belts,
    p: &ReliefParams,
    mpc: f64,
    sums: WindowSums,
    oldest: Option<&[f64]>,
) -> Vec<f32> {
    let mut surface = b.elevation.to_vec();
    if p.smooth_width_old_m <= 0.0 {
        return surface;
    }
    let n = b.w * b.h;
    let land = |i: usize| b.elevation[i] >= b.sea;
    let plain = |i: usize| land(i) && !orogenic(b.orogeny[i]);
    let in_belt = |i: usize| land(i) && orogenic(b.orogeny[i]);
    // Smoothing width of each belt's oldest land cell, one slot per event id.
    let own;
    let oldest = match oldest {
        Some(table) => table,
        None => {
            own = belt_oldest(b, p);
            &own
        }
    };
    let own_width = |i: usize| smooth_width_m(p, f64::from(b.age[i]));
    if (0..n).all(|i| !in_belt(i) || own_width(i) <= 0.0) {
        return surface;
    }
    let base = regional_base(b, &plain, p, mpc, sums);
    let excess = |i: usize| (f64::from(b.elevation[i]) - base[i]).max(0.0);
    let widest = f64::from(p.smooth_width_old_m);
    let taper_cells = SHARE_TAPER_FRAC * widest / mpc;
    let share = cone_min(
        b,
        &in_belt,
        |i| {
            let full = oldest[usize::from(b.event[i])];
            if full > 0.0 {
                (own_width(i) / full).min(1.0)
            } else {
                0.0
            }
        },
        1.0 / taper_cells,
    );
    let width = cone_min(b, &in_belt, own_width, widest / taper_cells);

    let whole = Region {
        x0: 0,
        x1: b.w,
        z0: 0,
        z1: b.h,
    };
    // Distances to the nearest orogenic land and to the nearest land without
    // an orogeny, in cells.
    let zeros = vec![0.0; n];
    let to_belt = nearest(b, &in_belt, &zeros);
    let to_plain = nearest(b, &plain, &zeros);
    // Belt widths and shares averaged over the lift-taper reach (box radius
    // a third of it, so three passes reach it exactly).
    let reach = (f64::from(p.lift_taper_m) / mpc / 3.0).round().max(1.0) as usize;
    let reach_cells = (3 * reach) as f64;
    let belt_mask: Vec<f64> = (0..n).map(|i| f64::from(u8::from(in_belt(i)))).collect();
    let belt_width: Vec<f64> = (0..n).map(|i| belt_mask[i] * width[i]).collect();
    let belt_share: Vec<f64> = (0..n).map(|i| belt_mask[i] * share[i]).collect();
    let (mask_s, width_s, share_s) = (
        blur(sums, &belt_mask, whole, reach, 3),
        blur(sums, &belt_width, whole, reach, 3),
        blur(sums, &belt_share, whole, reach, 3),
    );
    let share_cone = cone_min_field(b, &in_belt, |i| share[i], 1.0 / taper_cells);
    let mut cell_width = vec![0.0f64; n];
    let mut cell_share = vec![0.0f64; n];
    for i in 0..n {
        if in_belt(i) {
            // An active cell (width 0) keeps width 0 and is never written.
            if width[i] > 0.0 {
                cell_width[i] = width_s[i] / mask_s[i];
            }
            cell_share[i] = (share_s[i] / mask_s[i]).min(share[i]);
        } else if plain(i) && mask_s[i] > 0.0 {
            cell_width[i] = width_s[i] / mask_s[i];
            cell_share[i] = (share_s[i] / mask_s[i]).min(share_cone[i]);
        }
    }
    // Cap on the mean share in reach: rises from 0 at every active cell at
    // the share-taper rate (infinite where there is none).
    let young_cap = cone_min_field(
        b,
        &|i| in_belt(i) && width[i] <= 0.0,
        |_| 0.0,
        1.0 / taper_cells,
    );
    // Belt membership of each land cell across the boundary between belt and
    // land without an orogeny; water is neither.
    let ramp = f64::from(p.type_blend_m);
    let member: Vec<f64> = (0..n)
        .map(|i| {
            if land(i) {
                membership(to_plain[i].0 * mpc, to_belt[i].0 * mpc, ramp)
            } else {
                0.0
            }
        })
        .collect();
    let mut moving = vec![0.0f64; n];
    let (mut weight, mut held, mut members) = (vec![0.0f64; n], vec![0.0f64; n], vec![0.0f64; n]);
    for i in (0..n).filter(|&i| land(i)) {
        weight[i] = 1.0;
        moving[i] = member[i] * cell_share[i] * excess(i);
        held[i] = member[i] * cell_share[i];
        members[i] = member[i];
    }

    // Per level, the normalised spread and (for land without an orogeny) the
    // mean share in reach; level 0 is no smoothing at all.
    let mut spread_lo: Vec<f64> = (0..n)
        .map(|i| if land(i) { moving[i] } else { 0.0 })
        .collect();
    let mut mean_lo: Vec<f64> = held.clone();
    let mut done = vec![false; n];
    for level in 1..=SMOOTH_LEVELS {
        let (lo_w, hi_w) = (
            widest * (level - 1) as f64 / SMOOTH_LEVELS as f64,
            widest * level as f64 / SMOOTH_LEVELS as f64,
        );
        if (0..n).all(|i| done[i] || cell_width[i] <= lo_w) {
            break;
        }
        let r = box_radius(hi_w / 2.0 / mpc);
        let (moving_s, weight_s, held_s, members_s) = (
            blur(sums, &moving, whole, r, 3),
            blur(sums, &weight, whole, r, 3),
            blur(sums, &held, whole, r, 3),
            blur(sums, &members, whole, r, 3),
        );
        let spread_hi: Vec<f64> = (0..n)
            .map(|i| {
                if weight_s[i] > 0.0 {
                    moving_s[i] / weight_s[i]
                } else {
                    0.0
                }
            })
            .collect();
        let mean_hi: Vec<f64> = (0..n)
            .map(|i| {
                if members_s[i] > 0.0 {
                    held_s[i] / members_s[i]
                } else {
                    0.0
                }
            })
            .collect();
        for i in 0..n {
            let wi = cell_width[i];
            if done[i] || wi <= lo_w || !land(i) {
                continue;
            }
            // The last level also takes any width beyond it (none by range).
            if wi <= hi_w || level == SMOOTH_LEVELS {
                let f = ((wi - lo_w) / (hi_w - lo_w)).min(1.0);
                let spread = spread_lo[i] + f * (spread_hi[i] - spread_lo[i]);
                let mean = mean_lo[i] + f * (mean_hi[i] - mean_lo[i]);
                let mut correction = blended_correction(
                    member[i],
                    cell_share[i],
                    spread,
                    excess(i),
                    mean.min(young_cap[i]),
                );
                // Lift on land without an orogeny fades away from the belts.
                if plain(i) && correction > 0.0 {
                    correction *= 1.0 - smoothstep(to_belt[i].0 / reach_cells);
                }
                if correction != 0.0 {
                    surface[i] = (f64::from(b.elevation[i]) + correction) as f32;
                }
                done[i] = true;
            }
        }
        spread_lo = spread_hi;
        mean_lo = mean_hi;
    }
    surface
}

/// Belt membership of a land cell `to_plain` metres from the nearest land
/// without an orogeny and `to_belt` metres from the nearest orogenic land: a
/// linear ramp `ramp` metres wide centred on the boundary between them, 1 on
/// belt cells and 0 on plain cells farther than half the ramp from it.
fn membership(to_plain: f64, to_belt: f64, ramp: f64) -> f64 {
    (0.5 + (to_plain - to_belt) / ramp).clamp(0.0, 1.0)
}

/// Age-smoothing correction of a land cell with belt membership `m`: the belt
/// rule (move from the cell's own excess toward the spread by its share) and
/// the rule for land without an orogeny (gain the spread times the mean share
/// in reach), mixed by membership. A cell with membership 0 takes the plain
/// rule exactly, and one with membership 1 the belt rule exactly.
fn blended_correction(m: f64, share: f64, spread: f64, excess: f64, mean: f64) -> f64 {
    m * share * (spread - excess) + (1.0 - m) * mean * spread
}

/// On every cell, the chamfer distance in cells to the nearest cell `inside`
/// selects and that cell's `value` (by an 8-neighbour chamfer distance in two
/// fixed-order passes; ties keep the first found), or (infinity, 0) where
/// none is selected.
fn nearest(b: &Belts, inside: &impl Fn(usize) -> bool, value: &[f64]) -> Vec<(f64, f64)> {
    let (w, h) = (b.w, b.h);
    let mut best: Vec<(f64, f64)> = (0..w * h)
        .map(|i| {
            if inside(i) {
                (0.0, value[i])
            } else {
                (f64::INFINITY, 0.0)
            }
        })
        .collect();
    let diagonal = std::f64::consts::SQRT_2;
    let relax = |best: &mut Vec<(f64, f64)>, i: usize, j: usize, d: f64| {
        let (dj, vj) = best[j];
        if dj + d < best[i].0 {
            best[i] = (dj + d, vj);
        }
    };
    for z in 0..h {
        for x in 0..w {
            let i = z * w + x;
            if x > 0 {
                relax(&mut best, i, i - 1, 1.0);
            }
            if z > 0 {
                relax(&mut best, i, i - w, 1.0);
                if x > 0 {
                    relax(&mut best, i, i - w - 1, diagonal);
                }
                if x + 1 < w {
                    relax(&mut best, i, i - w + 1, diagonal);
                }
            }
        }
    }
    for z in (0..h).rev() {
        for x in (0..w).rev() {
            let i = z * w + x;
            if x + 1 < w {
                relax(&mut best, i, i + 1, 1.0);
            }
            if z + 1 < h {
                relax(&mut best, i, i + w, 1.0);
                if x + 1 < w {
                    relax(&mut best, i, i + w + 1, diagonal);
                }
                if x > 0 {
                    relax(&mut best, i, i + w - 1, diagonal);
                }
            }
        }
    }
    best
}

/// `value` on the cells `inside` selects, lowered wherever a lower value lies
/// nearby so that it never rises by more than `rise` per cell of distance
/// from any of them (a cone from every selected cell, by an 8-neighbour
/// chamfer distance in two fixed-order passes, crossing unselected cells too);
/// 0 off the selection.
fn cone_min(
    b: &Belts,
    inside: &impl Fn(usize) -> bool,
    value: impl Fn(usize) -> f64,
    rise: f64,
) -> Vec<f64> {
    let field = cone_min_field(b, inside, value, rise);
    (0..b.w * b.h)
        .map(|i| if inside(i) { field[i] } else { 0.0 })
        .collect()
}

/// The cone field behind `cone_min` on every cell, selected or not: the
/// lowest of `value` plus `rise` per cell of chamfer distance over the
/// selected cells (infinity where none is selected).
fn cone_min_field(
    b: &Belts,
    inside: &impl Fn(usize) -> bool,
    value: impl Fn(usize) -> f64,
    rise: f64,
) -> Vec<f64> {
    let (w, h) = (b.w, b.h);
    let mut field: Vec<f64> = (0..w * h)
        .map(|i| if inside(i) { value(i) } else { f64::INFINITY })
        .collect();
    let diagonal = rise * std::f64::consts::SQRT_2;
    // Forward pass: neighbours above and to the left; backward pass: below and
    // to the right.
    for z in 0..h {
        for x in 0..w {
            let mut v = field[z * w + x];
            if x > 0 {
                v = v.min(field[z * w + x - 1] + rise);
            }
            if z > 0 {
                v = v.min(field[(z - 1) * w + x] + rise);
                if x > 0 {
                    v = v.min(field[(z - 1) * w + x - 1] + diagonal);
                }
                if x + 1 < w {
                    v = v.min(field[(z - 1) * w + x + 1] + diagonal);
                }
            }
            field[z * w + x] = v;
        }
    }
    for z in (0..h).rev() {
        for x in (0..w).rev() {
            let mut v = field[z * w + x];
            if x + 1 < w {
                v = v.min(field[z * w + x + 1] + rise);
            }
            if z + 1 < h {
                v = v.min(field[(z + 1) * w + x] + rise);
                if x + 1 < w {
                    v = v.min(field[(z + 1) * w + x + 1] + diagonal);
                }
                if x > 0 {
                    v = v.min(field[(z + 1) * w + x - 1] + diagonal);
                }
            }
            field[z * w + x] = v;
        }
    }
    field
}

/// The regional base level: the elevation of land without an orogeny
/// (`plain`), carried into the belts. Box-smoothed plain elevation at two
/// scales (an eighth of `smooth_width_old_m` and `smooth_width_old_m`), each
/// normalised by the plain share it saw, the finer handed the coarser with
/// weight `BASE_HANDOVER`: near plain land the base is that land's nearby
/// level, and deep inside a wide belt it is the regional level. Where no
/// plain land is in reach it eases to sea level. The base stays smooth across
/// a belt's edge; the belt-membership blend in `age_smoothed`, not the base,
/// makes the edge meet its neighbours. A 3 x 3 scale that snapped the base to
/// the adjacent plain cells made the excess jump one cell inside every belt
/// edge, a step along the outline of the land beside it.
fn regional_base(
    b: &Belts,
    plain: &impl Fn(usize) -> bool,
    p: &ReliefParams,
    mpc: f64,
    sums: WindowSums,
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
    // (radius, passes), coarsest first.
    let scales = [
        (box_radius(width_cells), 3),
        (box_radius(width_cells / 8.0).max(1), 3),
    ];
    let mut base = vec![f64::from(b.sea); n];
    for (step, (r, passes)) in scales.into_iter().enumerate() {
        let (l, m) = (
            blur(sums, &level, whole, r, passes),
            blur(sums, &mask, whole, r, passes),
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

/// `passes` passes of a separable box mean of radius `r` over a
/// `region`-shaped raster (row-major, `region.width()` wide), zero outside it;
/// three passes are close to a Gaussian of standard deviation sqrt(r (r + 1)).
/// Each pass sums a window by
/// prefix differences in a fixed order, so the result does not depend on how
/// the grid is visited, and a window over zeros is exactly zero.
fn blur(sums: WindowSums, values: &[f64], region: Region, r: usize, passes: usize) -> Vec<f64> {
    match sums {
        WindowSums::Prefix => gaussian_box(values, region, r, passes),
        WindowSums::Exact => exact_gaussian_box(values, region, r, passes),
    }
}

/// `gaussian_box` with exact window sums (`grid::exact_box_sum`): each pass
/// is the exact sum over the (2 r + 1)^2 box, zero outside the raster, over
/// the box's cell count, so a cell's value depends only on the values within
/// `passes` x `r` cells of it, never on where the raster starts.
fn exact_gaussian_box(values: &[f64], region: Region, r: usize, passes: usize) -> Vec<f64> {
    let (w, h) = (region.width(), region.z1 - region.z0);
    let span = (2 * r + 1) as f64;
    let mut field = values.to_vec();
    for _ in 0..passes {
        field = exact_box_sum(&field, w, h, r)
            .into_iter()
            .map(|v| v / (span * span))
            .collect();
    }
    field
}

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
        let cases: [(&str, Break); 11] = [
            ("fold_amplitude_m", |p| p.fold_amplitude_m = -1.0),
            ("fold_age_decay_myr", |p| p.fold_age_decay_myr = 0.0),
            ("fold_residual_frac", |p| p.fold_residual_frac = 1.5),
            ("fold_full_strain", |p| p.fold_full_strain = 0.6),
            ("smooth_width_old_m", |p| p.smooth_width_old_m = f32::NAN),
            ("smooth_age_scale_myr", |p| p.smooth_age_scale_myr = 0.0),
            ("noise_old_frac", |p| p.noise_old_frac = -0.1),
            ("type_blend_m", |p| p.type_blend_m = 2399.0),
            ("type_blend_m", |p| p.type_blend_m = 6401.0),
            ("lift_taper_m", |p| p.lift_taper_m = 7999.0),
            ("lift_taper_m", |p| p.lift_taper_m = 32_001.0),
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
            let crest = fold_metres(&p, 0.0, layout(strain, 0.5), strain, false);
            assert!(
                (crest - 0.5 * amp).abs() < 1e-3,
                "strain {strain}: {crest} m"
            );
        }
        let weak = fold_metres(&p, 0.0, layout(0.05, 0.5), 0.05, false);
        assert!((weak - 0.25 * amp).abs() < 1e-3, "strain 0.05: {weak} m");
    }

    /// KTD17: a collision cell's fold layout enters height with a gain of 1
    /// whatever its strain, since uplift shapes it by belt position and fill:
    /// a crest of 0.25 is a quarter of the fold amplitude at strain 0.05, 0.1
    /// and 4, where a retro-arc cell at strain 0.1 would be scaled up fivefold.
    #[test]
    fn collision_folds_take_a_gain_of_one() {
        let p = ReliefParams::default();
        let amp = f64::from(p.fold_amplitude_m);
        for strain in [0.05, 0.1, 4.0] {
            let crest = fold_metres(&p, 0.0, 0.25, strain, true);
            assert!(
                (crest - 0.25 * amp).abs() < 1e-3,
                "strain {strain}: {crest} m"
            );
        }
        let retro = fold_metres(&p, 0.0, 0.25, 0.1, false);
        assert!((retro - 1.25 * amp).abs() < 1e-3, "{retro} m");
    }

    /// A synthetic strip of `w` x `h` cells: orogeny code, age and event per
    /// column from `column`, elevation from `elevation(x)`, smoothed with the
    /// default parameters at 400 m cells and sea level 0.
    fn smoothed_strip(
        (w, h): (usize, usize),
        elevation: impl Fn(usize) -> f32,
        column: impl Fn(usize) -> (u8, f32, u16),
    ) -> (Vec<f32>, Vec<f32>) {
        let n = w * h;
        let (mut elev, mut orogeny, mut age, mut event) =
            (vec![0.0; n], vec![0u8; n], vec![0.0f32; n], vec![0u16; n]);
        for i in 0..n {
            let x = i % w;
            elev[i] = elevation(x);
            (orogeny[i], age[i], event[i]) = column(x);
        }
        let belts = Belts {
            elevation: &elev,
            orogeny: &orogeny,
            age: &age,
            event: &event,
            w,
            h,
            sea: 0.0,
        };
        let surface = age_smoothed(&belts, &ReliefParams::default(), 400.0);
        (elev, surface)
    }

    /// KTD15: two adjacent belts of different ages meet without a step. A
    /// ridge runs along z over an old belt (event 1, 400 Myr) and, past the
    /// boundary at column 60, a belt of another event (young, 0 Myr, or
    /// middle-aged, 150 Myr), with land without an orogeny on both sides. After
    /// smoothing, the height change across the boundary exceeds the larger of
    /// the changes either side of it by no more than 10 m. Treating the other
    /// belt as zero excess sank the old belt's edge and stepped it against the
    /// other belt's unsmoothed edge.
    #[test]
    fn adjacent_belts_of_different_ages_meet_without_a_step() {
        let (w, h) = (160, 90);
        let ridge = |x: usize| {
            let u = (x as f32 - 60.0) / 30.0;
            300.0 + 1700.0 * libm::expf(-u * u)
        };
        for other_age in [0.0, 150.0] {
            let (elev, surface) = smoothed_strip((w, h), ridge, |x| match x {
                20..=59 => (2, 400.0, 1),
                60..=119 => (6, other_age, 2),
                _ => (0, 0.0, 0),
            });
            let mid = (h / 2) * w;
            let step = |x: usize| (surface[mid + x + 1] - surface[mid + x]).abs();
            let seam = step(59) - step(58).max(step(60));
            println!(
                "other belt {other_age} Myr: across the boundary {} m, either side {} / {} m",
                step(59),
                step(58),
                step(60)
            );
            assert!(
                seam <= 10.0,
                "{other_age} Myr: boundary step {} m over its neighbours {} / {} m",
                step(59),
                step(58),
                step(60)
            );
            // The old belt is smoothed at all: its crest sinks.
            assert!(surface[mid + 50] < elev[mid + 50] - 50.0);
        }
    }

    /// An old belt that stands below the regional base is not filled toward
    /// it: an old arc (345 Myr) descending from a high plain (800 m) to the
    /// coast keeps its coastal cells at their crust elevation within 20 m. Only
    /// excess above the base spreads; spreading a deficit, with neighbouring
    /// land counted as zero, lifted such coasts by hundreds of metres (the
    /// survey's coast-step failures).
    #[test]
    fn a_low_old_belt_at_a_coast_is_not_lifted() {
        let (w, h) = (110, 80);
        let elevation = |x: usize| match x {
            0..=39 => 800.0,
            40..=69 => 800.0 - 790.0 * (x - 40) as f32 / 29.0,
            _ => -50.0,
        };
        let (elev, surface) = smoothed_strip((w, h), elevation, |x| match x {
            40..=69 => (2, 345.0, 3),
            _ => (0, 0.0, 0),
        });
        let mut worst = 0.0f32;
        for z in 0..h {
            for x in 64..=69 {
                let i = z * w + x;
                worst = worst.max(surface[i] - elev[i]);
            }
        }
        println!("largest coastal lift {worst} m");
        assert!(worst <= 20.0, "coastal belt cells lifted by {worst} m");
    }

    /// The extra height change across the cell pair `(i, j)` that smoothing
    /// adds over the crust-elevation change there.
    fn added_jump(elev: &[f32], surface: &[f32], i: usize, j: usize) -> f32 {
        (surface[j] - surface[i]).abs() - (elev[j] - elev[i]).abs()
    }

    /// A broad crest (peak 1000 m at column 55) descending smoothly to a
    /// 400 m plain.
    fn broad_crest(x: usize) -> f32 {
        let u = (x as f32 - 55.0) / 25.0;
        400.0 + 600.0 * libm::expf(-u * u)
    }

    /// An old belt meets an old setting without an orogeny without a step: an
    /// old retro-arc belt (code 6, 300 Myr) beside an older failed rift (code 3,
    /// 400 Myr) on smooth crust, the crest standing inside the belt near the
    /// boundary at column 70. On every cell pair within three cells of the
    /// boundary the surface jump exceeds the crust-elevation jump by no more
    /// than 7 m. The belt rule subtracting its excess on one side and the plain
    /// rule adding the spread on the other stepped the surface along the
    /// rift's cell outline.
    #[test]
    fn an_old_belt_meets_an_old_rift_without_a_step() {
        let (w, h) = (160, 60);
        let (elev, surface) = smoothed_strip((w, h), broad_crest, |x| match x {
            10..=69 => (6, 300.0, 1),
            70..=129 => (3, 400.0, 2),
            _ => (0, 0.0, 0),
        });
        let (mut worst, mut at) = (f32::NEG_INFINITY, 0);
        for z in 0..h {
            for x in 67..=72 {
                let added = added_jump(&elev, &surface, z * w + x - 1, z * w + x);
                if added > worst {
                    (worst, at) = (added, x);
                }
            }
        }
        let mid = (h / 2) * w;
        println!(
            "largest added jump {worst} m into column {at}; surface {:?}, crust {:?}",
            &surface[mid + 66..=mid + 72],
            &elev[mid + 66..=mid + 72]
        );
        assert!(worst <= 7.0, "belt-rift boundary adds a {worst} m jump");
        // The old belt is smoothed at all: its crest sinks.
        assert!(surface[mid + 55] < elev[mid + 55] - 50.0);
    }

    /// Where an old belt, an active belt and an old rift meet, no boundary
    /// steps: columns 0-69 are an old retro-arc belt (300 Myr); past column 69
    /// the rows above row 40 are an active collision belt (0 Myr, another
    /// event) and the rows from row 40 an old rift (400 Myr). On every
    /// 4-adjacent pair across any of the three boundaries the surface jump
    /// exceeds the crust-elevation jump by no more than 7 m, and active cells
    /// farther than the ground-type blend from the rift keep their elevation
    /// bit for bit.
    #[test]
    fn an_old_belt_an_active_belt_and_a_rift_meet_without_a_step() {
        let (w, h) = (160, 80);
        let n = w * h;
        let mut elev = vec![0.0f32; n];
        let (mut orogeny, mut age, mut event) = (vec![0u8; n], vec![0.0f32; n], vec![0u16; n]);
        for i in 0..n {
            let (x, z) = (i % w, i / w);
            elev[i] = broad_crest(x);
            (orogeny[i], age[i], event[i]) = match (x, z) {
                (0..=69, _) => (6, 300.0, 1),
                (_, 0..=39) => (1, 0.0, 2),
                _ => (3, 400.0, 3),
            };
        }
        let belts = Belts {
            elevation: &elev,
            orogeny: &orogeny,
            age: &age,
            event: &event,
            w,
            h,
            sea: 0.0,
        };
        let p = ReliefParams::default();
        let surface = age_smoothed(&belts, &p, 400.0);
        let kind = |i: usize| orogeny[i];
        let mut worst = f32::NEG_INFINITY;
        for i in 0..n {
            let (x, z) = (i % w, i / w);
            let right = (x + 1 < w).then_some(i + 1);
            let below = (z + 1 < h).then_some(i + w);
            for j in [right, below].into_iter().flatten() {
                if kind(j) != kind(i) {
                    worst = worst.max(added_jump(&elev, &surface, i, j));
                }
            }
        }
        println!("largest added jump across a boundary {worst} m");
        assert!(worst <= 7.0, "a boundary adds a {worst} m jump");
        let blend_cells = (f64::from(p.type_blend_m) / 400.0).ceil() as usize;
        for i in (0..n).filter(|&i| kind(i) == 1) {
            if (i / w) + blend_cells < 40 {
                assert_eq!(surface[i].to_bits(), elev[i].to_bits(), "active cell {i}");
            }
        }
    }

    /// An old belt is not lifted toward the active wedge that reactivates part
    /// of it: an old accreted terrane (code 5, 424 Myr, one event) whose middle
    /// columns (60-99) lie inside an active wedge (wedge position 0.5,
    /// deformation age 0) and stand about 5 km high on wedge-thickened crust,
    /// while the rest of the terrane is a smooth plateau about 1000 m high,
    /// with plain ground at both ends. On the 30 plateau columns either side
    /// of the wedge no cell ends more than 7 m (one block) above its crust
    /// elevation: the plateau there is flat, so any larger lift is height
    /// borrowed from the wedge (the terrane's own edge against the plain, 20
    /// columns away, only lowers it). Inside the wedge the crust is young and
    /// keeps its elevation bit for bit. Smoothing the wedge by the terrane's
    /// orogeny age spread its excess over the plateau and lifted it by
    /// hundreds of metres onto crust under 40 km (the U19 criterion 5 strays).
    #[test]
    fn an_old_belt_is_not_lifted_toward_an_active_wedge_inside_it() {
        let (w, h) = (160, 60);
        let n = w * h;
        let in_wedge = |x: usize| (60..=99).contains(&x);
        // Plateau 1000 m rising smoothly to a 5000 m wedge interior.
        let elevation = |x: usize| {
            let d = if x < 60 {
                (60 - x) as f32
            } else if x > 99 {
                (x - 99) as f32
            } else {
                0.0
            };
            let core = 1.0 - (d / 6.0).min(1.0);
            let ramp = |x: usize| (x as f32 / 4.0).min(1.0);
            match x {
                0..=9 | 150..=159 => 300.0,
                _ => {
                    300.0
                        + 700.0 * ramp(x - 9).min(ramp(150 - x))
                        + 4000.0 * core * core * (3.0 - 2.0 * core)
                }
            }
        };
        let mut elev = vec![0.0f32; n];
        let (mut orogeny, mut orogeny_age, mut event) =
            (vec![0u8; n], vec![0.0f32; n], vec![0u16; n]);
        let (mut deform_age, mut wedge) = (vec![500.0f32; n], vec![0.0f32; n]);
        for i in 0..n {
            let x = i % w;
            elev[i] = elevation(x);
            if (10..=149).contains(&x) {
                (orogeny[i], orogeny_age[i], event[i]) = (5, 424.0, 1);
            }
            if in_wedge(x) {
                (deform_age[i], wedge[i]) = (0.0, 0.5);
            }
        }
        let age = effective_age(&orogeny, &orogeny_age, &deform_age, &wedge, held);
        let belts = Belts {
            elevation: &elev,
            orogeny: &orogeny,
            age: &age,
            event: &event,
            w,
            h,
            sea: 0.0,
        };
        let surface = age_smoothed(&belts, &ReliefParams::default(), 400.0);
        let (mut worst, mut at) = (f32::NEG_INFINITY, 0);
        let plateau = |x: usize| (30..=59).contains(&x) || (100..=129).contains(&x);
        for i in (0..n).filter(|&i| plateau(i % w)) {
            if surface[i] - elev[i] > worst {
                (worst, at) = (surface[i] - elev[i], i % w);
            }
        }
        println!("largest plateau lift beside the wedge {worst} m at column {at}");
        assert!(worst <= 7.0, "plateau lifted {worst} m at column {at}");
        for i in (0..n).filter(|&i| in_wedge(i % w)) {
            assert_eq!(surface[i].to_bits(), elev[i].to_bits(), "wedge cell {i}");
        }
    }

    /// Lowland between an old range and an active belt takes the range's
    /// lift and loses it gradually toward the active belt: an old arc (code
    /// 2, 300 Myr, event 1) rising smoothly from its foot at column 80 to
    /// 1000 m, beside 300 m lowland (no setting, code 0, or an old rift, code
    /// 3, 400 Myr) whose far side, from column 59 down, is an active
    /// retro-arc belt (code 6, 0 Myr, event 3). On every cell pair from the
    /// active belt's edge to 40 columns into the arc smoothing adds no more
    /// than 7 m (one block) to the crust-elevation jump, the lowland's lift
    /// never rises (by more than 0.5 m) away from the arc, the foot of the
    /// arc's apron is raised at all, and the active belt keeps its crust
    /// elevation bit for bit. Lowland cells took the smoothing width of
    /// their nearest orogenic cell: the half nearer the active belt took its
    /// width, zero, and kept its elevation, while the half nearer the arc
    /// took the arc's, so the lift stopped dead with an 18 m cliff where the
    /// nearest belt switched.
    #[test]
    fn lowland_lift_beside_an_old_range_tapers_without_a_step() {
        let (w, h) = (260, 30);
        let elevation = |x: usize| {
            let u = ((x as f32 - 80.0) / 80.0).clamp(0.0, 1.0);
            300.0 + 700.0 * u * u * (3.0 - 2.0 * u)
        };
        for (code, plain_age) in [(0u8, 0.0f32), (3, 400.0)] {
            let (elev, surface) = smoothed_strip((w, h), elevation, |x| match x {
                80.. => (2, 300.0, 1),
                60..=79 => (code, plain_age, 2),
                _ => (6, 0.0, 3),
            });
            let mid = (h / 2) * w;
            let (mut worst, mut at) = (f32::NEG_INFINITY, 0);
            for x in 60..=120 {
                let added = added_jump(&elev, &surface, mid + x - 1, mid + x);
                if added > worst {
                    (worst, at) = (added, x);
                }
            }
            let lift = |x: usize| surface[mid + x] - elev[mid + x];
            println!(
                "code {code}: largest added jump {worst} m into column {at}; lift on columns \
                 55-85 {:?}",
                (55..=85).map(|x| lift(x).round()).collect::<Vec<_>>()
            );
            assert!(
                worst <= 7.0,
                "code {code}: {worst} m added jump into column {at}"
            );
            for x in 59..79 {
                assert!(
                    lift(x) <= lift(x + 1) + 0.5,
                    "code {code}: lift rises away from the arc at column {x}: {} m beside {} m",
                    lift(x),
                    lift(x + 1)
                );
            }
            assert!(
                lift(79) > 20.0,
                "code {code}: apron foot lift {} m",
                lift(79)
            );
            for i in (0..w * h).filter(|&i| i % w < 60) {
                assert_eq!(surface[i].to_bits(), elev[i].to_bits(), "active cell {i}");
            }
        }
    }

    /// Far from every orogen a rift is plain ground: a rift cell more than
    /// the ground-type blend from any orogenic cell has membership exactly 0,
    /// so its correction is exactly the plain correction, and a rift (code 3)
    /// smooths bit for bit like land without any setting (code 0).
    #[test]
    fn a_rift_far_from_any_orogen_keeps_the_plain_correction() {
        let ramp = f64::from(ReliefParams::default().type_blend_m);
        // A plain cell (0 m to plain ground) more than the blend from any belt.
        assert_eq!(membership(0.0, ramp + 1.0, ramp), 0.0);
        assert_eq!(membership(ramp + 1.0, 0.0, ramp), 1.0);
        let (spread, mean, share, excess) = (123.456_f64, 0.37_f64, 0.81_f64, 98.7_f64);
        assert_eq!(
            blended_correction(0.0, share, spread, excess, mean).to_bits(),
            (mean * spread).to_bits()
        );
        let (w, h) = (160, 60);
        let with = |code: u8| {
            smoothed_strip((w, h), broad_crest, move |x| match x {
                10..=69 => (6, 300.0, 1),
                70..=129 => (code, if code == 0 { 0.0 } else { 400.0 }, 2),
                _ => (0, 0.0, 0),
            })
            .1
        };
        let (rift, plain) = (with(3), with(0));
        assert!(
            rift.iter()
                .zip(&plain)
                .all(|(a, b)| a.to_bits() == b.to_bits())
        );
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

    /// A window of a world grid, computed with a margin wider than relief's
    /// reach and the world's table of oldest belt widths, gives the same
    /// height on its core as the whole grid, bit for bit: an old belt and an
    /// active one on varied land, with noise and folds.
    #[test]
    fn a_world_window_matches_the_whole_grid_on_its_core() {
        let (w, mpc) = (160, 3200.0);
        let noise =
            |salt: u64, i: usize| crate::hash::unit_f32(crate::hash::hash(9, salt, 0, 0, i as u64));
        let n = w * w;
        let column = |i: usize| i % w;
        // Sea west of column 20; an old collision belt (event 1) over columns
        // 50..90 and an active arc (event 2) over 100..110.
        let orogeny: Vec<u8> = (0..n)
            .map(|i| match column(i) {
                50..90 => COLLISION_CODE,
                100..110 => ARC_CODE,
                _ => 0,
            })
            .collect();
        let event: Vec<u16> = orogeny.iter().map(|&o| u16::from(o)).collect();
        let elevation: Vec<f32> = (0..n)
            .map(|i| match column(i) {
                0..20 => -3000.0,
                50..90 => 1500.0 + 800.0 * noise(1, i),
                100..110 => 1200.0,
                _ => 200.0 + 300.0 * noise(2, i),
            })
            .collect();
        let age: Vec<f32> = orogeny
            .iter()
            .map(|&o| if o == COLLISION_CODE { 300.0 } else { 0.0 })
            .collect();
        let zeros = vec![0.0f32; n];
        let strain = vec![0.4f32; n];
        let folds: Vec<f32> = (0..n).map(|i| 0.4 * noise(3, i) - 0.2).collect();
        let p = ReliefParams::default();
        let oldest = oldest_widths(
            &elevation,
            &orogeny,
            &age,
            &age,
            &zeros,
            &event,
            (w, w),
            0.0,
            &p,
        );
        let frame = |w: usize, origin: (i64, i64)| CellFrame {
            w,
            h: w,
            mpc,
            sea: 0.0,
            seed: 3,
            k: (0, 0),
            origin,
            sums: WindowSums::Exact,
        };
        let cut_f = |v: &[f32], (x0, z0): (usize, usize), ww: usize| -> Vec<f32> {
            (0..ww * ww)
                .map(|i| v[(z0 + i / ww) * w + x0 + i % ww])
                .collect()
        };
        let run = |at: (usize, usize), ww: usize| {
            let o: Vec<u8> = (0..ww * ww)
                .map(|i| orogeny[(at.1 + i / ww) * w + at.0 + i % ww])
                .collect();
            let e: Vec<u16> = o.iter().map(|&c| u16::from(c)).collect();
            let (el, ag, ze, st, fo) = (
                cut_f(&elevation, at, ww),
                cut_f(&age, at, ww),
                cut_f(&zeros, at, ww),
                cut_f(&strain, at, ww),
                cut_f(&folds, at, ww),
            );
            let t = ReliefInputs {
                elevation: &el,
                orogeny: &o,
                orogeny_age: &ag,
                deform_age: &ag,
                wedge_position: &ze,
                strain: &st,
                fold_relief: &fo,
                event: &e,
            };
            relief_height(
                &t,
                &frame(ww, (at.0 as i64, at.1 as i64)),
                Some(&oldest),
                &p,
            )
        };
        let whole = run((0, 0), w);
        // A 72-cell window over the old belt's eastern half: a 24-cell core
        // with a 24-cell (77 km) margin.
        let (at, ww) = ((60, 40), 72);
        let part = run(at, ww);
        let mut moved = 0;
        for z in 24..48 {
            for x in 24..48 {
                let (a, b) = (part[z * ww + x], whole[(at.1 + z) * w + at.0 + x]);
                assert_eq!(a.to_bits(), b.to_bits(), "({x}, {z})");
                moved += usize::from(a != elevation[(at.1 + z) * w + at.0 + x]);
            }
        }
        assert!(moved > 0, "relief changed the core");
    }
}
