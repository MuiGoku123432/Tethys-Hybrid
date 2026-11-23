//! Uplift stage (D-04, D-11): the present-day rock uplift rate in m/Myr, drawn
//! by per-setting structure rules oriented by the tectonic history's fold
//! direction and zone geometry (`structure`). Each cell takes the one setting
//! of its `tectonics/orogeny_type`: collision orogens, accreted terranes and
//! retro-arc fold-thrust belts carry segmented, plunging fold-thrust trains
//! whose rate decays with orogeny age down to an old-orogen floor; arcs a volcanic front and coastal
//! range; rifts alternating half-grabens; strike-slip zones push-ups and
//! pull-aparts at bends. Noise only roughens the rate inside the structure.
//! Beside the rate it writes `erodibility` (D-10: hard cratons and arc plutons,
//! soft rift fill, foreland basins and passive-margin sediment, hard and soft
//! bands along an orogen's grain), `fabric`, the strength of the grain, and
//! `fold_relief`, the fold-train layout of every orogen as a zero-mean ridge
//! field. Inside an active fold-thrust wedge the outer folds are foothill
//! trains spaced by the sediment cover (`tectonics/cover_thickness`), blended
//! in toward the wedge front (`tectonics/wedge_position`), and old arc crust
//! the wedge reactivates folds as an orogen (KTD13). Phase 3 erosion consumes
//! `uplift_rate` with `erodibility`; the rate is never added to relief, but the
//! fold structure is: the relief stage adds `fold_relief` to height, so Phase 3
//! must apply only the rate.

mod structure;

use serde::{Deserialize, Serialize};

use crate::mapfile::{DType, Layer, LayerData};
use crate::noise::{fbm, smoothstep};
use crate::params::{ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx};
use crate::stages::tectonics::history::RETRO_ARC_CODE;
use crate::stages::tectonics::rules::distance_transform;

const SALT_ROUGH: u64 = 0x5552_4f55; // "UROU"

/// Strain at which an orogen's envelope reaches its full rate (findings
/// section 2: 50 percent shortening builds a mature belt).
pub(crate) const FULL_STRAIN: f64 = 0.5;
/// An orogen's rate envelope ramps up over this distance inside its zone edge,
/// so belts taper instead of ending on the code layer's staircase.
const EDGE_TAPER_M: f64 = 20_000.0;
/// Roughness noise: octaves of `noise::fbm` whose coarsest wavelength is
/// `fold_segment_m` (finer noise would add false ridges).
const ROUGH_OCTAVES: u32 = 3;
const ROUGH_LACUNARITY: f64 = 2.0;
const ROUGH_GAIN: f64 = 0.5;
/// Strike-slip boundary kinematics are averaged over this radius (the
/// default `tectonics.transform_zone_m` half-width), so bends span the zone.
const BEND_SMOOTH_M: f64 = 20_000.0;

/// Valid range of `uplift_rate`; results are clamped into it.
const RATE_RANGE: (f32, f32) = (-20_000.0, 20_000.0);
/// Valid range of `fold_relief`: the centred fold ridge field
/// (`structure::Fold::centred`) times an envelope shape in 0..=1.
const FOLD_RELIEF_RANGE: (f32, f32) = (-0.5, 0.5);
/// Valid range of `erodibility`; results are clamped into it.
const K_RANGE: (f32, f32) = (0.1, 10.0);

/// `tectonics/orogeny_type` code of a volcanic arc.
const ARC_CODE: u8 = 2;
/// `tectonics/crust_type` code for continental crust.
const CONTINENTAL: u8 = 2;
/// `crust/low_cause` code of a foreland basin.
const LOW_CAUSE_FORELAND: u8 = 2;
/// Arc cells whose profile is above this lie on the volcanic front (the
/// coastal range never exceeds `structure::ARC_RANGE_SHARE`, 0.5): plutons.
const ARC_PLUTON: f64 = 0.6;
/// Continental crust from 200 m below to 50 m above sea level on an open-sea
/// margin carries passive-margin sediment.
const MARGIN_BAND_M: (f64, f64) = (-200.0, 50.0);

const OUTPUTS: &[LayerSpec] = &[
    LayerSpec {
        name: "uplift_rate",
        units: "m/Myr",
        meaning: "present-day rock uplift rate (negative subsides)",
        valid: RATE_RANGE,
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "erodibility",
        units: "ratio",
        meaning: "relative stream-power erodibility K multiplier (hard cores below 1, soft fills above 1)",
        valid: K_RANGE,
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "fabric",
        units: "ratio",
        meaning: "strength of the structural grain along tectonics/fold_dir (0 none, 1 strong)",
        valid: (0.0, 1.0),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "fold_relief",
        units: "ratio",
        meaning: "fold-thrust ridge layout of collision, terrane and retro-arc belts and of old arc crust inside an active wedge: the fold-train ridge field centred on zero (crests positive, synclines negative; interior folds at fold_wavelength_m, wider foothill folds spaced by sediment cover toward a wedge front) times the belt envelope shape (strain and edge taper, 0..1), without age decay; 0 off those belts. Height carries this fold structure (scaled by an age-dependent amplitude in relief) while uplift_rate stays out of height",
        valid: FOLD_RELIEF_RANGE,
        dtype: DType::F32,
        signed: true,
    },
];

pub struct Uplift;

/// Structure parameters. Lengths are real metres (D-17), rates m/Myr.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct UpliftParams {
    /// Peak uplift rate of an active collision orogen.
    pub orogen_rate_m_per_myr: f32,
    /// E-folding time of every setting's rate once its episode ends, in Myr.
    pub orogen_decay_myr: f32,
    /// Spacing of fold-thrust ridges across strike (Zagros 3.5-7.5 km).
    pub fold_wavelength_m: f32,
    /// Length of one fold segment along strike (20-50 km).
    pub fold_segment_m: f32,
    /// Shortest foothill fold wavelength (KTD13): the first of
    /// `structure::FOOTHILL_TRAINS` fixed-wavelength trains that space the
    /// outer folds of a wedge by its sediment cover. Wider than
    /// `fold_wavelength_m` (R17).
    pub foothill_wavelength_min_m: f32,
    /// Longest foothill fold wavelength (sub-Andean anticlines are 10-14 km
    /// apart; the trains span about 8-20 km).
    pub foothill_wavelength_max_m: f32,
    /// Foothill fold spacing over sediment cover thickness: a cell takes the
    /// trains nearest this ratio times its `tectonics/cover_thickness`.
    pub foothill_cover_ratio: f32,
    /// Share of the orogen envelope modulated by the fold ridges (0 flat, 1 full).
    pub fold_relief: f32,
    /// Relative amplitude of roughness noise inside the structure.
    pub roughness: f32,
    /// Peak uplift rate of an active volcanic arc's front.
    pub arc_rate_m_per_myr: f32,
    /// Length of one half-graben segment along a rift (really about 100 km;
    /// compressed with the tectonic widths, see `TectonicsParams`).
    pub rift_segment_m: f32,
    /// Subsidence rate of an active graben floor at its border fault.
    pub rift_rate_m_per_myr: f32,
    /// Uplift (restraining) or subsidence (releasing) rate of a full bend on
    /// an active strike-slip fault.
    pub bend_rate_m_per_myr: f32,
    /// Floor under the decayed rate of collision orogens and terranes, so old
    /// belts keep a low residual rate and their fold pattern.
    pub old_orogen_rate_m_per_myr: f32,
    /// Erodibility of hard rock: cratons and arc plutons.
    pub hard_k: f32,
    /// Erodibility of soft fills: rift grabens, foreland basins and
    /// passive-margin sediment.
    pub soft_k: f32,
    /// Contrast of the hard (crest) and soft (syncline) bands along an
    /// orogen's grain.
    pub band_contrast: f32,
    /// |strain| at which the structural fabric reaches full strength.
    pub fabric_strain: f32,
}

impl Default for UpliftParams {
    fn default() -> Self {
        Self {
            orogen_rate_m_per_myr: 3000.0,
            orogen_decay_myr: 40.0,
            fold_wavelength_m: 5000.0,
            fold_segment_m: 35_000.0,
            foothill_wavelength_min_m: 8000.0,
            foothill_wavelength_max_m: 20_000.0,
            foothill_cover_ratio: 2.0,
            fold_relief: 0.6,
            roughness: 0.15,
            arc_rate_m_per_myr: 800.0,
            rift_segment_m: 30_000.0,
            rift_rate_m_per_myr: 600.0,
            bend_rate_m_per_myr: 500.0,
            old_orogen_rate_m_per_myr: 50.0,
            hard_k: 0.5,
            soft_k: 2.0,
            band_contrast: 0.3,
            fabric_strain: 0.5,
        }
    }
}

impl UpliftParams {
    /// Range checks naming `uplift.{field}`. NaN fails every range check, and
    /// the lower bounds keep every divisor non-zero (T-01.2-17).
    fn validate(&self) -> Result<(), ParamError> {
        let ranges: [(&str, f32, f32, f32); 18] = [
            (
                "orogen_rate_m_per_myr",
                self.orogen_rate_m_per_myr,
                0.0,
                15_000.0,
            ),
            ("orogen_decay_myr", self.orogen_decay_myr, 5.0, 500.0),
            ("fold_wavelength_m", self.fold_wavelength_m, 3500.0, 7500.0),
            ("fold_segment_m", self.fold_segment_m, 20_000.0, 50_000.0),
            (
                "foothill_wavelength_min_m",
                self.foothill_wavelength_min_m,
                5000.0,
                15_000.0,
            ),
            (
                "foothill_wavelength_max_m",
                self.foothill_wavelength_max_m,
                8000.0,
                30_000.0,
            ),
            ("foothill_cover_ratio", self.foothill_cover_ratio, 0.5, 8.0),
            ("fold_relief", self.fold_relief, 0.0, 1.0),
            ("roughness", self.roughness, 0.0, 0.5),
            ("arc_rate_m_per_myr", self.arc_rate_m_per_myr, 0.0, 5000.0),
            ("rift_segment_m", self.rift_segment_m, 15_000.0, 200_000.0),
            ("rift_rate_m_per_myr", self.rift_rate_m_per_myr, 0.0, 5000.0),
            ("bend_rate_m_per_myr", self.bend_rate_m_per_myr, 0.0, 5000.0),
            (
                "old_orogen_rate_m_per_myr",
                self.old_orogen_rate_m_per_myr,
                0.0,
                500.0,
            ),
            ("hard_k", self.hard_k, K_RANGE.0, K_RANGE.1),
            ("soft_k", self.soft_k, K_RANGE.0, K_RANGE.1),
            ("band_contrast", self.band_contrast, 0.0, 0.9),
            ("fabric_strain", self.fabric_strain, 0.05, 4.0),
        ];
        for (field, value, lo, hi) in ranges {
            if !(lo..=hi).contains(&value) {
                return Err(uplift_error(field, &format!("must be in {lo}..={hi}")));
            }
        }
        // Foothill folds are wider than interior folds (R17), and the trains
        // span a range (the log-wavelength blend divides by its width).
        if self.foothill_wavelength_min_m <= self.fold_wavelength_m {
            return Err(uplift_error(
                "foothill_wavelength_min_m",
                "must exceed fold_wavelength_m",
            ));
        }
        if self.foothill_wavelength_max_m <= self.foothill_wavelength_min_m {
            return Err(uplift_error(
                "foothill_wavelength_max_m",
                "must exceed foothill_wavelength_min_m",
            ));
        }
        Ok(())
    }

    /// `rate` decayed over `age_myr` since its episode ended.
    fn decayed(&self, rate: f32, age_myr: f32) -> f64 {
        f64::from(rate) * libm::exp(-f64::from(age_myr) / f64::from(self.orogen_decay_myr))
    }
}

fn uplift_error(field: &str, message: &str) -> ParamError {
    ParamError {
        field: format!("uplift.{field}"),
        message: message.to_owned(),
    }
}

/// The structure setting of a `tectonics/orogeny_type` code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Setting {
    None,
    /// Collision orogen (code 1), accreted terrane (code 5) or retro-arc
    /// fold-thrust belt (code 6).
    Orogen,
    Arc,
    Rift,
    StrikeSlip,
}

impl Setting {
    fn of(code: u8) -> Setting {
        match code {
            1 | 5 | RETRO_ARC_CODE => Setting::Orogen,
            2 => Setting::Arc,
            3 => Setting::Rift,
            4 => Setting::StrikeSlip,
            _ => Setting::None,
        }
    }
}

/// The rock a cell's structure exposes, for its erodibility (D-10).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Rock {
    /// Erodibility 1.
    Plain,
    /// `hard_k`: cratons and arc plutons.
    Hard,
    /// `soft_k`: rift grabens, foreland basins, passive-margin sediment.
    Soft,
    /// An orogen's bands along its grain, from the fold ridge (0 syncline, 1
    /// crest): crests harder, synclines softer.
    Banded(f64),
}

impl Rock {
    /// Relative erodibility, clamped to `K_RANGE`. A banded orogen over a
    /// foreland basin bands the soft fill.
    fn erodibility(self, p: &UpliftParams, foreland: bool) -> f32 {
        let k = match self {
            Rock::Plain => 1.0,
            Rock::Hard => f64::from(p.hard_k),
            Rock::Soft => f64::from(p.soft_k),
            Rock::Banded(ridge) => {
                let base = if foreland { f64::from(p.soft_k) } else { 1.0 };
                base * (1.0 - f64::from(p.band_contrast) * (2.0 * ridge - 1.0))
            }
        };
        (k as f32).clamp(K_RANGE.0, K_RANGE.1)
    }
}

/// Structural fabric (D-10): min(1, |strain| / `fabric_strain`) on cells with
/// an orogeny, 0 elsewhere.
fn fabric(setting: Setting, strain: f32, fabric_strain: f32) -> f32 {
    if setting == Setting::None {
        return 0.0;
    }
    (strain.abs() / fabric_strain).min(1.0)
}

/// Depth of every cell inside its zone, in cells: about the distance from its
/// centre to the zone's edge. A zone is a connected run of one setting and,
/// except for orogens (whose events merge into one belt), one event, so an
/// active arc or rift band is measured on its own and not across older bands
/// of the same kind beside it. An arc's active cells (`zone_slot`) are a zone
/// apart from the older crust the same episode left as its trench moved, so
/// the volcanic front follows the arc of today and not the middle of
/// everything the episode ever built. Edge cells (a 4-neighbour in another
/// zone) are half a cell deep; one distance transform to them serves every zone.
fn zone_depth(settings: &[Setting], event: &[u8], age: &[f32], w: usize) -> Vec<f64> {
    let key = |i: usize| match settings[i] {
        Setting::Orogen => (Setting::Orogen, 0),
        s => (s, zone_slot(s, event[i], age[i])),
    };
    let edge: Vec<bool> = (0..w * w)
        .map(|i| {
            let (x, z) = (i % w, i / w);
            let k = key(i);
            (x > 0 && key(i - 1) != k)
                || (x + 1 < w && key(i + 1) != k)
                || (z > 0 && key(i - w) != k)
                || (z + 1 < w && key(i + w) != k)
        })
        .collect();
    distance_transform(&edge, w)
        .into_iter()
        .map(|d| d + 0.5)
        .collect()
}

/// Slot of a cell's band among `ZONE_SLOTS`: its event id, plus 256 for the
/// active cells of an arc (orogeny age 0).
fn zone_slot(setting: Setting, event: u8, age_myr: f32) -> usize {
    usize::from(event)
        + if setting == Setting::Arc && age_myr == 0.0 {
            256
        } else {
            0
        }
}

/// Band slots: one per event id, and one more per event for an arc's active
/// cells.
const ZONE_SLOTS: usize = 512;

/// Largest zone depth over each band's cells, in cells (at least 1): the
/// half-width of the band, so depth over it is 1 on the centre line.
fn band_half_width(
    depth: &[f64],
    settings: &[Setting],
    event: &[u8],
    age: &[f32],
) -> [f64; ZONE_SLOTS] {
    let mut half = [1.0f64; ZONE_SLOTS];
    for (i, &d) in depth.iter().enumerate() {
        let h = &mut half[zone_slot(settings[i], event[i], age[i])];
        *h = h.max(d);
    }
    half
}

/// Sum of `values` over the (2 `radius` + 1)^2 box around each cell of a
/// w x w grid, clipped at the border (prefix sums along rows, then columns).
// note: crust::box_mean is the same separable box over a bool mask (mean, not sum).
fn box_sum(values: &[f64], w: usize, radius: usize) -> Vec<f64> {
    let window = |i: usize| (i.saturating_sub(radius), (i + radius + 1).min(w));
    let mut rows = vec![0.0; w * w];
    let mut prefix = vec![0.0; w + 1];
    for z in 0..w {
        for x in 0..w {
            prefix[x + 1] = prefix[x] + values[z * w + x];
        }
        for x in 0..w {
            let (lo, hi) = window(x);
            rows[z * w + x] = prefix[hi] - prefix[lo];
        }
    }
    let mut out = vec![0.0; w * w];
    for x in 0..w {
        for z in 0..w {
            prefix[z + 1] = prefix[z] + rows[z * w + x];
        }
        for z in 0..w {
            let (lo, hi) = window(z);
            out[z * w + x] = prefix[hi] - prefix[lo];
        }
    }
    out
}

/// Closing and |shear| rates summed over strike-slip cells within
/// `BEND_SMOOTH_M` of each cell: the boundary kinematics (which live on the
/// boundary cells) spread across the strike-slip zone. Empty when the
/// continent has no strike-slip zone.
fn fault_kinematics(
    settings: &[Setting],
    closing: &[f32],
    shear: &[f32],
    w: usize,
    mpc: f64,
) -> (Vec<f64>, Vec<f64>) {
    if !settings.contains(&Setting::StrikeSlip) {
        return (Vec::new(), Vec::new());
    }
    let on_fault = |i: usize, v: f32| {
        if settings[i] == Setting::StrikeSlip {
            f64::from(v)
        } else {
            0.0
        }
    };
    let c: Vec<f64> = (0..w * w).map(|i| on_fault(i, closing[i])).collect();
    let s: Vec<f64> = (0..w * w).map(|i| on_fault(i, shear[i].abs())).collect();
    let radius = (BEND_SMOOTH_M / mpc).round() as usize;
    (box_sum(&c, w, radius), box_sum(&s, w, radius))
}

/// Central-difference gradient of `f` at cell `i` of a w x w grid, per cell
/// (one-sided at the border).
fn gradient(f: impl Fn(usize) -> f64, i: usize, w: usize) -> (f64, f64) {
    let (x, z) = (i % w, i / w);
    let (x0, x1) = (x.saturating_sub(1), (x + 1).min(w - 1));
    let (z0, z1) = (z.saturating_sub(1), (z + 1).min(w - 1));
    (
        (f(z * w + x1) - f(z * w + x0)) / (x1 - x0).max(1) as f64,
        (f(z1 * w + x) - f(z0 * w + x)) / (z1 - z0).max(1) as f64,
    )
}

/// Cosine of the angle between two vectors (0 when either is zero).
fn cosine(a: (f64, f64), b: (f64, f64)) -> f64 {
    let norm = (a.0 * a.0 + a.1 * a.1).sqrt() * (b.0 * b.0 + b.1 * b.1).sqrt();
    if norm > 0.0 {
        (a.0 * b.0 + a.1 * b.1) / norm
    } else {
        0.0
    }
}

impl Stage for Uplift {
    fn name(&self) -> &'static str {
        "uplift"
    }

    fn code_version(&self) -> u32 {
        10
    }

    fn inputs(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("tectonics", "crust_type"),
            ("tectonics", "closing_rate"),
            ("tectonics", "shear_rate"),
            ("tectonics", "plate_edge_dist"),
            ("tectonics", "event_id"),
            ("tectonics", "orogeny_type"),
            ("tectonics", "orogeny_age"),
            ("tectonics", "fold_dir"),
            ("tectonics", "strain"),
            ("tectonics", "wedge_position"),
            ("tectonics", "cover_thickness"),
            ("tectonics", "deform_age"),
            ("crust", "elevation"),
            ("crust", "low_cause"),
        ]
    }

    fn outputs(&self) -> &'static [LayerSpec] {
        OUTPUTS
    }

    fn resolve_params(&self, section: Option<&serde_json::Value>) -> Result<Vec<u8>, ParamError> {
        let (params, bytes): (UpliftParams, Vec<u8>) = resolve_section(section, "uplift")?;
        params.validate()?;
        Ok(bytes)
    }

    fn run(
        &self,
        ctx: &StageCtx,
        inputs: &Inputs,
        params_json: &[u8],
    ) -> Result<Vec<Layer>, EngineError> {
        let p: UpliftParams =
            serde_json::from_slice(params_json).map_err(|e| EngineError::Stage {
                stage: "uplift",
                message: format!("bad resolved parameters: {e}"),
            })?;
        let crust_type = inputs.u8("tectonics", "crust_type");
        let elevation = inputs.f32("crust", "elevation");
        let low_cause = inputs.u8("crust", "low_cause");
        let closing = inputs.f32("tectonics", "closing_rate");
        let shear = inputs.f32("tectonics", "shear_rate");
        let edge_dist = inputs.f32("tectonics", "plate_edge_dist");
        let event = inputs.u8("tectonics", "event_id");
        let age = inputs.f32("tectonics", "orogeny_age");
        let fold = inputs.f32("tectonics", "fold_dir");
        let strain = inputs.f32("tectonics", "strain");
        let wedge_position = inputs.f32("tectonics", "wedge_position");
        let cover = inputs.f32("tectonics", "cover_thickness");
        let deform_age = inputs.f32("tectonics", "deform_age");
        let orogeny = inputs.u8("tectonics", "orogeny_type");
        // KTD13: old arc crust inside an active wedge (an inactive arc cell
        // with a wedge position) folds as an orogen, and its rate decays from
        // the younger of its orogeny age and its deformation age.
        let reactivated =
            |i: usize| orogeny[i] == ARC_CODE && age[i] > 0.0 && wedge_position[i] > 0.0;
        let settings: Vec<Setting> = (0..orogeny.len())
            .map(|i| {
                if reactivated(i) {
                    Setting::Orogen
                } else {
                    Setting::of(orogeny[i])
                }
            })
            .collect();
        let spec = ctx.spec;
        let w = spec.width_cells as usize;
        debug_assert_eq!(spec.width_cells, spec.height_cells, "continents are square");
        let mpc = spec.metres_per_cell;
        let depth = zone_depth(&settings, event, age, w);
        let half = band_half_width(&depth, &settings, event, age);
        let (fault_closing, fault_shear) = fault_kinematics(&settings, closing, shear, w, mpc);
        let rough_wavelength = f64::from(p.fold_segment_m);
        let sea = f64::from(spec.sea_level_m);
        // Roughness factor on the rate at (x, z) metres: noise only roughens it.
        let roughen = |x_m: f64, z_m: f64| {
            let rough = fbm(
                spec.seed,
                SALT_ROUGH,
                spec.k,
                ROUGH_OCTAVES,
                ROUGH_LACUNARITY,
                ROUGH_GAIN,
                x_m / rough_wavelength,
                z_m / rough_wavelength,
            );
            1.0 + f64::from(p.roughness) * rough
        };
        // Structure rate, the rock it exposes and the fold relief, per cell.
        let structure_at = |i: usize| -> (f64, Rock, f64) {
            let x_m = ((i % w) as f64 + 0.5) * mpc;
            let z_m = ((i / w) as f64 + 0.5) * mpc;
            let fold_deg = f64::from(fold[i]);
            let medial = (depth[i] / half[zone_slot(settings[i], event[i], age[i])]).min(1.0);
            let (rate, rock) = match settings[i] {
                Setting::None => return (0.0, Rock::Plain, 0.0),
                Setting::Orogen => {
                    // The envelope's shape (0..1) is shared by the rate and the
                    // fold relief. Only the rate decays with age: the fold
                    // relief carries layout, and the relief stage shapes
                    // height by age.
                    let shape = (f64::from(strain[i]) / FULL_STRAIN).clamp(0.0, 1.0)
                        * smoothstep(depth[i] * mpc / EDGE_TAPER_M);
                    let rate_age = if reactivated(i) {
                        age[i].min(deform_age[i])
                    } else {
                        age[i]
                    };
                    let envelope = p
                        .decayed(p.orogen_rate_m_per_myr, rate_age)
                        .max(f64::from(p.old_orogen_rate_m_per_myr))
                        * shape;
                    let folds = structure::wedge_fold(
                        &p,
                        spec.seed,
                        spec.k,
                        x_m,
                        z_m,
                        fold_deg,
                        f64::from(cover[i]),
                        f64::from(wedge_position[i]),
                    );
                    let relief = f64::from(p.fold_relief);
                    let rate = envelope * ((1.0 - relief) + relief * folds.relief);
                    let rough = roughen(x_m, z_m);
                    return (
                        rate * rough,
                        Rock::Banded(folds.ridge),
                        folds.centred * shape,
                    );
                }
                Setting::Arc => {
                    let inward = gradient(|j| depth[j], i, w);
                    let away = gradient(|j| f64::from(edge_dist[j]), i, w);
                    let profile = structure::arc(medial, cosine(inward, away));
                    let rock = if profile > ARC_PLUTON {
                        Rock::Hard
                    } else {
                        Rock::Plain
                    };
                    (p.decayed(p.arc_rate_m_per_myr, age[i]) * profile, rock)
                }
                Setting::Rift => {
                    let inward = gradient(|j| depth[j], i, w);
                    let r = fold_deg.to_radians();
                    let normal = (-libm::sin(r), libm::cos(r));
                    // Depth falls away from the axis on the +normal side.
                    let across = -cosine(inward, normal) * (1.0 - medial);
                    let profile =
                        structure::half_graben(&p, spec.seed, spec.k, x_m, z_m, fold_deg, across);
                    let rock = if profile < 0.0 {
                        Rock::Soft
                    } else {
                        Rock::Plain
                    };
                    (p.decayed(p.rift_rate_m_per_myr, age[i]) * profile, rock)
                }
                Setting::StrikeSlip => {
                    let rate = p.decayed(p.bend_rate_m_per_myr, age[i])
                        * structure::bend(fault_closing[i], fault_shear[i])
                        * smoothstep(medial);
                    (rate, Rock::Plain)
                }
            };
            (rate * roughen(x_m, z_m), rock, 0.0)
        };
        let mut uplift_rate = Vec::with_capacity(w * w);
        let mut erodibility = Vec::with_capacity(w * w);
        let mut fold_relief = Vec::with_capacity(w * w);
        for i in 0..w * w {
            let (rate, rock, folds) = structure_at(i);
            fold_relief.push((folds as f32).clamp(FOLD_RELIEF_RANGE.0, FOLD_RELIEF_RANGE.1));
            let continental = crust_type[i] == CONTINENTAL;
            // Open-sea margin: low continental crust that is not an enclosed basin.
            let margin = continental
                && low_cause[i] == 0
                && (MARGIN_BAND_M.0..=MARGIN_BAND_M.1).contains(&(f64::from(elevation[i]) - sea));
            let craton = continental && settings[i] == Setting::None;
            let rock = match rock {
                Rock::Plain if low_cause[i] == LOW_CAUSE_FORELAND || margin => Rock::Soft,
                Rock::Plain if craton => Rock::Hard,
                other => other,
            };
            let foreland = low_cause[i] == LOW_CAUSE_FORELAND;
            erodibility.push(rock.erodibility(&p, foreland));
            uplift_rate.push((rate as f32).clamp(RATE_RANGE.0, RATE_RANGE.1));
        }
        let fabric: Vec<f32> = settings
            .iter()
            .zip(strain)
            .map(|(&s, &e)| fabric(s, e, p.fabric_strain))
            .collect();
        // In declared output order: uplift_rate, erodibility, fabric, fold_relief.
        Ok(OUTPUTS
            .iter()
            .zip([uplift_rate, erodibility, fabric, fold_relief])
            .map(|(spec, data)| Layer {
                name: spec.name.to_owned(),
                data: LayerData::F32(data),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_are_range_checked() {
        assert_eq!(UpliftParams::default().validate(), Ok(()));
        let d = UpliftParams::default;
        let cases = [
            (
                UpliftParams {
                    orogen_rate_m_per_myr: -0.01,
                    ..d()
                },
                "uplift.orogen_rate_m_per_myr",
            ),
            (
                UpliftParams {
                    fold_wavelength_m: 7501.0,
                    ..d()
                },
                "uplift.fold_wavelength_m",
            ),
            (
                UpliftParams {
                    orogen_decay_myr: f32::NAN,
                    ..d()
                },
                "uplift.orogen_decay_myr",
            ),
            (
                UpliftParams {
                    rift_segment_m: 14_999.0,
                    ..d()
                },
                "uplift.rift_segment_m",
            ),
            (
                UpliftParams {
                    old_orogen_rate_m_per_myr: 501.0,
                    ..d()
                },
                "uplift.old_orogen_rate_m_per_myr",
            ),
            (
                UpliftParams {
                    foothill_wavelength_min_m: 15_001.0,
                    foothill_wavelength_max_m: 30_000.0,
                    ..d()
                },
                "uplift.foothill_wavelength_min_m",
            ),
            (
                UpliftParams {
                    foothill_wavelength_max_m: 30_001.0,
                    ..d()
                },
                "uplift.foothill_wavelength_max_m",
            ),
            (
                UpliftParams {
                    foothill_cover_ratio: 0.4,
                    ..d()
                },
                "uplift.foothill_cover_ratio",
            ),
            // Foothill folds are wider than interior folds (R17).
            (
                UpliftParams {
                    fold_wavelength_m: 7000.0,
                    foothill_wavelength_min_m: 7000.0,
                    ..d()
                },
                "uplift.foothill_wavelength_min_m",
            ),
            // The trains span a range.
            (
                UpliftParams {
                    foothill_wavelength_min_m: 12_000.0,
                    foothill_wavelength_max_m: 12_000.0,
                    ..d()
                },
                "uplift.foothill_wavelength_max_m",
            ),
        ];
        for (p, field) in cases {
            assert_eq!(p.validate().expect_err("out of range").field, field);
        }
    }

    /// D-10: fabric is 0 off orogens, in 0..=1, and grows with |strain|.
    #[test]
    fn fabric_grows_with_strain_magnitude() {
        let fs = UpliftParams::default().fabric_strain;
        assert_eq!(fabric(Setting::None, 2.0, fs), 0.0);
        let mut last = -1.0;
        for i in 0..=40 {
            let strain = i as f32 * 0.05;
            for setting in [Setting::Orogen, Setting::Rift] {
                let f = fabric(setting, strain, fs);
                assert!((0.0..=1.0).contains(&f), "{f}");
                assert_eq!(
                    f,
                    fabric(setting, -strain, fs),
                    "extension counts as |strain|"
                );
            }
            let f = fabric(Setting::Orogen, strain, fs);
            assert!(f >= last, "{strain}: {f} < {last}");
            last = f;
        }
        assert_eq!(last, 1.0);
    }

    /// D-10: hard rock below 1, soft fills above 1, orogen crests harder than
    /// synclines, and every value inside the valid range.
    #[test]
    fn erodibility_orders_hard_plain_and_soft_rock() {
        let p = UpliftParams::default();
        let k = |rock: Rock| rock.erodibility(&p, false);
        assert!(k(Rock::Hard) < 1.0 && k(Rock::Plain) == 1.0 && k(Rock::Soft) > 1.0);
        assert!(k(Rock::Banded(1.0)) < k(Rock::Banded(0.0)));
        let extreme = UpliftParams {
            soft_k: 10.0,
            band_contrast: 0.9,
            ..UpliftParams::default()
        };
        let v = Rock::Banded(0.0).erodibility(&extreme, true);
        assert_eq!(v, K_RANGE.1, "clamped");
    }
}
