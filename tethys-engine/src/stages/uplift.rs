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
//! the wedge reactivates folds as an orogen (KTD13). Collision belts fold only
//! in the outer part of each flank (KTD17): their folds are the foothill
//! trains spaced by `collision_cover_ratio` times cover, under an envelope
//! over `tectonics/belt_pos` (zero in the core and at the stamped edge) times
//! `tectonics/belt_fill`; only the fold deviation of their rate is zoned, so
//! core uplift keeps its mean, and they blend into terrane and retro-arc
//! folds over about 2 km. Phase 3 erosion consumes
//! `uplift_rate` with `erodibility`; the rate is never added to relief, but the
//! fold structure is: the relief stage adds `fold_relief` to height, so Phase 3
//! must apply only the rate.

mod structure;

use serde::{Deserialize, Serialize};

use crate::grid::{WindowSums, exact_box_sum};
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

/// `tectonics/orogeny_type` code of a collision orogen.
const COLLISION_CODE: u8 = 1;
/// `tectonics/orogeny_type` code of a volcanic arc.
const ARC_CODE: u8 = 2;
/// Width over which collision folds low-pass the belt position and blend
/// with the terrane and retro-arc rules at a code boundary (KTD16, KTD17).
const COLLISION_BLEND_M: f64 = 2000.0;
/// On the world path, width of zone depth over which collision folds fade
/// out toward a belt's edge: one coarse tectonic cell, the resolution the
/// sampled belt position has there.
const WORLD_COLLISION_FRONT_M: f64 = 4800.0;
/// Width over which the cover that spaces collision folds is averaged: about
/// one collision fold wavelength (KTD17's 10-14 km target).
const COLLISION_COVER_SMOOTH_M: f64 = 12_000.0;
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
        meaning: "fold-thrust ridge layout of collision, terrane and retro-arc belts and of old arc crust inside an active wedge: the fold-train ridge field centred on zero (crests positive, synclines negative; interior folds at fold_wavelength_m, wider foothill folds spaced by sediment cover toward a wedge front) times the belt envelope shape (strain and edge taper, 0..1; on collision belts foothill folds spaced by collision_cover_ratio times cover under the belt-position envelope times belt fill, zero in the core and at the stamped edge), without age decay; 0 off those belts. Height carries this fold structure (scaled by an age-dependent amplitude in relief) while uplift_rate stays out of height",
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
    /// Collision fold spacing over sediment cover thickness (KTD17): a
    /// collision cell takes the foothill trains nearest this ratio times its
    /// `tectonics/cover_thickness` (about 2 km in a collision's fold band, so
    /// the default spaces folds near 12 km).
    pub collision_cover_ratio: f32,
    /// Belt position (0 suture, 1 stamped edge) up to which a collision
    /// flank has no periodic folds: its core (KTD17).
    pub collision_fold_core: f32,
    /// Share of the flank over which collision folds rise from zero beyond
    /// the core.
    pub collision_fold_rise: f32,
    /// Share of the flank inside the stamped edge over which collision folds
    /// taper back to zero at the front.
    pub collision_fold_front: f32,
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
            collision_cover_ratio: 8.0,
            collision_fold_core: 0.4,
            collision_fold_rise: 0.2,
            collision_fold_front: 0.13,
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
        let ranges: [(&str, f32, f32, f32); 22] = [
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
            (
                "collision_cover_ratio",
                self.collision_cover_ratio,
                0.5,
                16.0,
            ),
            ("collision_fold_core", self.collision_fold_core, 0.0, 0.8),
            ("collision_fold_rise", self.collision_fold_rise, 0.05, 0.5),
            ("collision_fold_front", self.collision_fold_front, 0.02, 0.4),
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
        // The collision envelope's core, rise and front taper fit in one
        // flank, so the fold band between them is never negative.
        if self.collision_fold_core + self.collision_fold_rise + self.collision_fold_front > 1.0 {
            return Err(uplift_error(
                "collision_fold_front",
                "collision_fold_core + collision_fold_rise + collision_fold_front must be at most 1",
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
fn zone_depth(settings: &[Setting], event: &[u16], age: &[f32], w: usize) -> Vec<f64> {
    let events = event_slots(event);
    let key = |i: usize| match settings[i] {
        Setting::Orogen => (Setting::Orogen, 0),
        s => (s, zone_slot(s, event[i], age[i], events)),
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

/// Event slots of a grid: one per event id from 0 to the largest present, so
/// the band tables are sized by the event count (at most 256 per tile, more on
/// the world).
fn event_slots(event: &[u16]) -> usize {
    event.iter().map(|&e| usize::from(e) + 1).max().unwrap_or(1)
}

/// Slot of a cell's band among 2 x `events` slots (`event_slots`): its event
/// id, plus `events` for the active cells of an arc (orogeny age 0).
fn zone_slot(setting: Setting, event: u16, age_myr: f32, events: usize) -> usize {
    usize::from(event)
        + if setting == Setting::Arc && age_myr == 0.0 {
            events
        } else {
            0
        }
}

/// Largest zone depth over each band's cells, in cells (at least 1): the
/// half-width of the band, so depth over it is 1 on the centre line. Indexed
/// by `zone_slot` with `event_slots(event)` events.
fn band_half_width(depth: &[f64], settings: &[Setting], event: &[u16], age: &[f32]) -> Vec<f64> {
    let events = event_slots(event);
    let mut half = vec![1.0f64; 2 * events];
    for (i, &d) in depth.iter().enumerate() {
        let h = &mut half[zone_slot(settings[i], event[i], age[i], events)];
        *h = h.max(d);
    }
    half
}

/// The zone geometry the uplift rules read: each cell's depth inside its
/// zone and each band's half-width, both in cells, with the band slots of
/// `events` event ids (`zone_slot`).
pub(crate) struct Zones {
    pub depth: Vec<f64>,
    pub half: Vec<f64>,
    pub events: usize,
}

/// The settings the uplift rules give each cell (`Setting::of`), with old arc
/// crust inside an active wedge folding as an orogen.
fn settings_of(orogeny: &[u8], age: &[f32], wedge_position: &[f32]) -> Vec<Setting> {
    (0..orogeny.len())
        .map(|i| {
            if orogeny[i] == ARC_CODE && age[i] > 0.0 && wedge_position[i] > 0.0 {
                Setting::Orogen
            } else {
                Setting::of(orogeny[i])
            }
        })
        .collect()
}

/// The zone geometry of a whole w x w world grid of `mpc`-metre cells, in
/// metres: each cell's depth inside its zone (`zone_depth`, an exact
/// distance with no cap) and the half-width of every band (`band_half_width`,
/// one entry per `zone_slot`). A region or broad tile reads both instead of
/// measuring its own window, which a belt wider than twice its margin would
/// cut short.
pub(crate) fn world_zones(
    orogeny: &[u8],
    age: &[f32],
    wedge_position: &[f32],
    event: &[u16],
    w: usize,
    mpc: f64,
) -> (Vec<f32>, Vec<f64>) {
    let settings = settings_of(orogeny, age, wedge_position);
    let depth = zone_depth(&settings, event, age, w);
    let half = band_half_width(&depth, &settings, event, age);
    (
        depth.iter().map(|&d| (d * mpc) as f32).collect(),
        half.iter().map(|&h| h * mpc).collect(),
    )
}

/// The cells and noise keys a computation of uplift or relief covers: a
/// `w` x `h` grid of `mpc`-metre cells whose cell (0, 0) is cell `origin` of
/// the grid its positions are measured on, with noise keyed by `seed` and
/// `k`. Per tile that is the continent itself (origin (0, 0), keyed by the
/// seed and k, prefix sums); on the world path it is a window of the world's
/// grid at the broad or detail cell, keyed by the world salt at world
/// positions, with exact window sums, so every window of the world computes
/// the same values on the cells it shares.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CellFrame {
    pub w: usize,
    pub h: usize,
    pub mpc: f64,
    pub sea: f32,
    pub seed: u64,
    pub k: (i32, i32),
    pub origin: (i64, i64),
    pub sums: WindowSums,
}

impl CellFrame {
    /// Metres of the centre of cell column `x` (or row `z`) along its axis,
    /// on the grid positions are measured on.
    pub fn centre_x_m(&self, x: usize) -> f64 {
        ((self.origin.0 + x as i64) as f64 + 0.5) * self.mpc
    }

    pub fn centre_z_m(&self, z: usize) -> f64 {
        ((self.origin.1 + z as i64) as f64 + 0.5) * self.mpc
    }

    /// Sum of `values` over the box of `radius` around each cell, by this
    /// frame's rule.
    fn box_sum(&self, values: &[f64], radius: usize) -> Vec<f64> {
        match self.sums {
            WindowSums::Prefix => {
                debug_assert_eq!(self.w, self.h, "per-tile grids are square");
                box_sum(values, self.w, radius)
            }
            WindowSums::Exact => exact_box_sum(values, self.w, self.h, radius),
        }
    }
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

/// Mean of `values` over the (2 `radius` + 1)^2 box around each cell of a
/// w x w grid, clipped at the border.
fn box_mean(values: &[f32], f: &CellFrame, radius: usize) -> Vec<f64> {
    let v: Vec<f64> = values.iter().map(|&x| f64::from(x)).collect();
    let sum = f.box_sum(&v, radius);
    let count = f.box_sum(&vec![1.0; f.w * f.h], radius);
    sum.iter().zip(&count).map(|(s, c)| s / c).collect()
}

/// Axial strike in degrees averaged over the orogen cells in the box of
/// `radius` around each cell: the doubled-angle mean (RESEARCH Pattern 6), so
/// 0 and 180 degrees are one strike and the mean never passes through 90 by
/// wrapping. atan2(0, 0) is 0.
fn orogen_strike(settings: &[Setting], fold: &[f32], frame: &CellFrame, radius: usize) -> Vec<f64> {
    let doubled = |f: fn(f64) -> f64| -> Vec<f64> {
        (0..frame.w * frame.h)
            .map(|i| {
                if settings[i] == Setting::Orogen {
                    f((2.0 * f64::from(fold[i])).to_radians())
                } else {
                    0.0
                }
            })
            .collect()
    };
    let c = frame.box_sum(&doubled(libm::cos), radius);
    let s = frame.box_sum(&doubled(libm::sin), radius);
    c.iter()
        .zip(&s)
        .map(|(&c, &s)| (0.5 * libm::atan2(s, c).to_degrees()).rem_euclid(180.0))
        .collect()
}

/// Share of collision cells (code 1) among the orogen cells in the box of
/// `radius` around each orogen cell (0 off orogens): 1 inside a collision
/// belt and 0 inside a terrane or retro-arc belt, ramping across their
/// boundary, so the collision rule hands over to the other orogen rule
/// without a seam (KTD17). Plain land, arcs and the sea beside a collision
/// leave it at 1.
fn collision_share(settings: &[Setting], orogeny: &[u8], f: &CellFrame, radius: usize) -> Vec<f64> {
    let cells = f.w * f.h;
    let orogen: Vec<f64> = settings
        .iter()
        .map(|&s| f64::from(u8::from(s == Setting::Orogen)))
        .collect();
    let collision: Vec<f64> = (0..cells)
        .map(|i| {
            f64::from(u8::from(
                settings[i] == Setting::Orogen && orogeny[i] == COLLISION_CODE,
            ))
        })
        .collect();
    let (orogens, collisions) = (f.box_sum(&orogen, radius), f.box_sum(&collision, radius));
    (0..cells)
        .map(|i| {
            if settings[i] == Setting::Orogen && orogens[i] > 0.0 {
                collisions[i] / orogens[i]
            } else {
                0.0
            }
        })
        .collect()
}

/// Closing and |shear| rates summed over strike-slip cells within
/// `BEND_SMOOTH_M` of each cell: the boundary kinematics (which live on the
/// boundary cells) spread across the strike-slip zone. Empty when the
/// continent has no strike-slip zone.
fn fault_kinematics(
    settings: &[Setting],
    closing: &[f32],
    shear: &[f32],
    f: &CellFrame,
) -> (Vec<f64>, Vec<f64>) {
    let (cells, mpc) = (f.w * f.h, f.mpc);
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
    let c: Vec<f64> = (0..cells).map(|i| on_fault(i, closing[i])).collect();
    let s: Vec<f64> = (0..cells).map(|i| on_fault(i, shear[i].abs())).collect();
    let radius = (BEND_SMOOTH_M / mpc).round() as usize;
    (f.box_sum(&c, radius), f.box_sum(&s, radius))
}

/// Central-difference gradient of `f` at cell `i` of a w x h grid, per cell
/// (one-sided at the border).
fn gradient(f: impl Fn(usize) -> f64, i: usize, (w, h): (usize, usize)) -> (f64, f64) {
    let (x, z) = (i % w, i / w);
    let (x0, x1) = (x.saturating_sub(1), (x + 1).min(w - 1));
    let (z0, z1) = (z.saturating_sub(1), (z + 1).min(h - 1));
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
        12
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
            ("tectonics", "belt_pos"),
            ("tectonics", "belt_fill"),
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
        // Event ids are u8 per tile; the band tables take the wider world form.
        let event: Vec<u16> = inputs
            .u8("tectonics", "event_id")
            .iter()
            .map(|&e| u16::from(e))
            .collect();
        let t = UpliftInputs {
            crust_type: inputs.u8("tectonics", "crust_type"),
            elevation: inputs.f32("crust", "elevation"),
            low_cause: inputs.u8("crust", "low_cause"),
            closing: inputs.f32("tectonics", "closing_rate"),
            shear: inputs.f32("tectonics", "shear_rate"),
            edge_dist: inputs.f32("tectonics", "plate_edge_dist"),
            event: &event,
            age: inputs.f32("tectonics", "orogeny_age"),
            fold: inputs.f32("tectonics", "fold_dir"),
            strain: inputs.f32("tectonics", "strain"),
            wedge_position: inputs.f32("tectonics", "wedge_position"),
            cover: inputs.f32("tectonics", "cover_thickness"),
            deform_age: inputs.f32("tectonics", "deform_age"),
            belt_pos: inputs.f32("tectonics", "belt_pos"),
            belt_fill: inputs.f32("tectonics", "belt_fill"),
            orogeny: inputs.u8("tectonics", "orogeny_type"),
        };
        let spec = ctx.spec;
        debug_assert_eq!(spec.width_cells, spec.height_cells, "continents are square");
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
        let layers = uplift_layers(&t, &frame, None, &p);
        // In declared output order: uplift_rate, erodibility, fabric, fold_relief.
        Ok(OUTPUTS
            .iter()
            .zip(layers)
            .map(|(spec, data)| Layer {
                name: spec.name.to_owned(),
                data: LayerData::F32(data),
            })
            .collect())
    }
}

/// The tectonics and crust layers the uplift rules read, one value per cell
/// of their `CellFrame`.
#[derive(Clone, Copy)]
pub(crate) struct UpliftInputs<'a> {
    pub crust_type: &'a [u8],
    pub elevation: &'a [f32],
    pub low_cause: &'a [u8],
    pub closing: &'a [f32],
    pub shear: &'a [f32],
    pub edge_dist: &'a [f32],
    pub event: &'a [u16],
    pub age: &'a [f32],
    pub fold: &'a [f32],
    pub strain: &'a [f32],
    pub wedge_position: &'a [f32],
    pub cover: &'a [f32],
    pub deform_age: &'a [f32],
    pub belt_pos: &'a [f32],
    pub belt_fill: &'a [f32],
    pub orogeny: &'a [u8],
}

/// The uplift stage's rules over frame `f`: `uplift_rate`, `erodibility`,
/// `fabric` and `fold_relief`, in that order. `zones` is the zone geometry
/// the world measured over the whole grid; `None` measures it on this grid
/// alone, as the per-tile stage does (a square grid).
pub(crate) fn uplift_layers(
    t: &UpliftInputs,
    f: &CellFrame,
    zones: Option<Zones>,
    p: &UpliftParams,
) -> [Vec<f32>; 4] {
    let UpliftInputs {
        crust_type,
        elevation,
        low_cause,
        closing,
        shear,
        edge_dist,
        event,
        age,
        fold,
        strain,
        wedge_position,
        cover,
        deform_age,
        belt_pos,
        belt_fill,
        orogeny,
    } = *t;
    // KTD13: old arc crust inside an active wedge (an inactive arc cell
    // with a wedge position) folds as an orogen, and its rate decays from
    // the younger of its orogeny age and its deformation age.
    let reactivated = |i: usize| orogeny[i] == ARC_CODE && age[i] > 0.0 && wedge_position[i] > 0.0;
    let settings = settings_of(orogeny, age, wedge_position);
    let (w, h, mpc) = (f.w, f.h, f.mpc);
    // On the world the belt position is sampled from the 4.8 km coarse grid
    // and falls short of 1 at a belt's front, so the collision folds there
    // fade over a coarse cell of zone depth instead of `COLLISION_BLEND_M`.
    let front_m = if zones.is_some() {
        WORLD_COLLISION_FRONT_M
    } else {
        COLLISION_BLEND_M
    };
    let Zones {
        depth,
        half,
        events,
    } = zones.unwrap_or_else(|| {
        let depth = zone_depth(&settings, event, age, w);
        let half = band_half_width(&depth, &settings, event, age);
        Zones {
            depth,
            half,
            events: event_slots(event),
        }
    });
    let (fault_closing, fault_shear) = fault_kinematics(&settings, closing, shear, f);
    // KTD16/KTD17: collision folds follow the belt position low-passed
    // over about 2 km, and blend with the other orogen rules over about
    // 2 km where a collision meets a terrane or retro-arc belt.
    // A (2 radius + 1)-cell box spans about `COLLISION_BLEND_M`.
    let radius = ((COLLISION_BLEND_M / mpc - 1.0) / 2.0).round().max(1.0) as usize;
    let belt_pos = box_mean(belt_pos, f, radius);
    let collision_share = collision_share(&settings, orogeny, f, radius);
    // Collision fold spacing follows the cover averaged over about one
    // fold wavelength: cover thins steeply across a collision flank, and
    // spacing set by each cell's own cover hands one train over to the
    // next within a cell or two, a seam of up to a crest to a trough.
    let cover_radius = ((COLLISION_COVER_SMOOTH_M / mpc - 1.0) / 2.0)
        .round()
        .max(1.0) as usize;
    let collision_cover = box_mean(cover, f, cover_radius);
    // Their strike is averaged over the same width: a 12 km fold cannot
    // follow a strike that turns within one wavelength, and the strike
    // bins' straight trains cross-fade into kinks and twin crests where
    // it does (collision sutures curve sharply on the coarse grid).
    let collision_strike = orogen_strike(&settings, fold, f, cover_radius);
    let rough_wavelength = f64::from(p.fold_segment_m);
    let sea = f64::from(f.sea);
    // Roughness factor on the rate at (x, z) metres: noise only roughens it.
    let roughen = |x_m: f64, z_m: f64| {
        let rough = fbm(
            f.seed,
            SALT_ROUGH,
            f.k,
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
        let x_m = f.centre_x_m(i % w);
        let z_m = f.centre_z_m(i / w);
        let fold_deg = f64::from(fold[i]);
        let medial = (depth[i] / half[zone_slot(settings[i], event[i], age[i], events)]).min(1.0);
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
                // (rate modulation in 0..=1, ridge, fold relief) of the
                // terrane and retro-arc rule and of the collision rule.
                let share = collision_share[i];
                let orogen = (share < 1.0).then(|| {
                    let folds = structure::wedge_fold(
                        p,
                        f.seed,
                        f.k,
                        x_m,
                        z_m,
                        fold_deg,
                        f64::from(cover[i]),
                        f64::from(wedge_position[i]),
                    );
                    (folds.relief, folds.ridge, folds.centred * shape)
                });
                let collision = (share > 0.0).then(|| {
                    let folds = structure::collision_fold(
                        p,
                        f.seed,
                        f.k,
                        x_m,
                        z_m,
                        collision_strike[i],
                        collision_cover[i],
                    );
                    // KTD17: only the fold deviation is zoned, by the
                    // envelope over belt position times the belt fill;
                    // the rate keeps its mean fold modulation (the ridge
                    // less its deviation) everywhere.
                    // The envelope reaches zero at a belt's stamped front;
                    // where the belt ends against ground without orogen
                    // folds anywhere else (its ends along strike, a
                    // coast), the folds fade out over `front_m`
                    // instead of stopping on the code edge.
                    let zoned = structure::collision_envelope(p, belt_pos[i])
                        * f64::from(belt_fill[i]).clamp(0.0, 1.0)
                        * smoothstep(depth[i] * mpc / front_m);
                    let mean = folds.relief - folds.centred;
                    (
                        mean + zoned * folds.centred,
                        folds.ridge,
                        folds.centred * zoned,
                    )
                });
                let (modulation, ridge, fold_relief) = match (orogen, collision) {
                    (Some(o), None) => o,
                    (None, Some(c)) => c,
                    (Some(o), Some(c)) => (
                        o.0 + share * (c.0 - o.0),
                        o.1 + share * (c.1 - o.1),
                        o.2 + share * (c.2 - o.2),
                    ),
                    (None, None) => unreachable!("a share is in 0..=1"),
                };
                let relief = f64::from(p.fold_relief);
                let rate = envelope * ((1.0 - relief) + relief * modulation);
                let rough = roughen(x_m, z_m);
                return (rate * rough, Rock::Banded(ridge), fold_relief);
            }
            Setting::Arc => {
                let inward = gradient(|j| depth[j], i, (w, h));
                let away = gradient(|j| f64::from(edge_dist[j]), i, (w, h));
                let profile = structure::arc(medial, cosine(inward, away));
                let rock = if profile > ARC_PLUTON {
                    Rock::Hard
                } else {
                    Rock::Plain
                };
                (p.decayed(p.arc_rate_m_per_myr, age[i]) * profile, rock)
            }
            Setting::Rift => {
                let inward = gradient(|j| depth[j], i, (w, h));
                let r = fold_deg.to_radians();
                let normal = (-libm::sin(r), libm::cos(r));
                // Depth falls away from the axis on the +normal side.
                let across = -cosine(inward, normal) * (1.0 - medial);
                let profile = structure::half_graben(p, f.seed, f.k, x_m, z_m, fold_deg, across);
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
    let mut uplift_rate = Vec::with_capacity(w * h);
    let mut erodibility = Vec::with_capacity(w * h);
    let mut fold_relief = Vec::with_capacity(w * h);
    for i in 0..w * h {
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
        erodibility.push(rock.erodibility(p, foreland));
        uplift_rate.push((rate as f32).clamp(RATE_RANGE.0, RATE_RANGE.1));
    }
    let fabric: Vec<f32> = settings
        .iter()
        .zip(strain)
        .map(|(&s, &e)| fabric(s, e, p.fabric_strain))
        .collect();
    [uplift_rate, erodibility, fabric, fold_relief]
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
            // KTD17: the collision spacing ratio and envelope.
            (
                UpliftParams {
                    collision_cover_ratio: 0.4,
                    ..d()
                },
                "uplift.collision_cover_ratio",
            ),
            (
                UpliftParams {
                    collision_cover_ratio: 16.1,
                    ..d()
                },
                "uplift.collision_cover_ratio",
            ),
            (
                UpliftParams {
                    collision_fold_core: 0.81,
                    ..d()
                },
                "uplift.collision_fold_core",
            ),
            (
                UpliftParams {
                    collision_fold_rise: 0.04,
                    ..d()
                },
                "uplift.collision_fold_rise",
            ),
            (
                UpliftParams {
                    collision_fold_front: f32::NAN,
                    ..d()
                },
                "uplift.collision_fold_front",
            ),
            // Core, rise and front taper fit in one flank.
            (
                UpliftParams {
                    collision_fold_core: 0.6,
                    collision_fold_rise: 0.3,
                    collision_fold_front: 0.2,
                    ..d()
                },
                "uplift.collision_fold_front",
            ),
        ];
        for (p, field) in cases {
            assert_eq!(p.validate().expect_err("out of range").field, field);
        }
    }

    /// KTD17: the collision envelope is zero in the core and at the stamped
    /// edge, full between core + rise and the front taper, and never outside
    /// 0..=1.
    #[test]
    fn collision_envelope_is_zero_in_the_core_and_at_the_edge() {
        let p = UpliftParams::default();
        let e = |pos: f64| structure::collision_envelope(&p, pos);
        for pos in [0.0, 0.2, 0.4, 1.0] {
            assert_eq!(e(pos), 0.0, "position {pos}");
        }
        // Full within f32 rounding of the defaults (0.4 + 0.2, 1 - 0.13).
        assert!((e(0.6) - 1.0).abs() < 1e-9 && (e(0.87) - 1.0).abs() < 1e-9);
        assert!(e(0.5) > 0.0 && e(0.5) < 1.0);
        assert!(e(0.95) > 0.0 && e(0.95) < 1.0);
        assert!((0..=100).all(|k| (0.0..=1.0).contains(&e(f64::from(k) / 100.0))));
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

    fn noise(salt: u64, i: usize) -> f32 {
        crate::hash::unit_f32(crate::hash::hash(5, salt, 0, 0, i as u64))
    }

    /// A synthetic world grid `w` cells a side holding one collision belt,
    /// event 1, across columns `belt` (1.5-2.5 km of cover, 0.3-0.7 across
    /// its flank, strain 0.5, folds striking 80-100 degrees), on continental
    /// land.
    struct Belt {
        w: usize,
        orogeny: Vec<u8>,
        event: Vec<u16>,
        age: Vec<f32>,
        zeros: Vec<f32>,
        elevation: Vec<f32>,
        edge_dist: Vec<f32>,
        strain: Vec<f32>,
        fold: Vec<f32>,
        cover: Vec<f32>,
        half: Vec<f32>,
    }

    impl Belt {
        fn new(w: usize, belt: std::ops::Range<usize>) -> Belt {
            let inside = |i: usize| belt.contains(&(i % w));
            let n = w * w;
            Belt {
                w,
                orogeny: (0..n).map(|i| u8::from(inside(i))).collect(),
                event: (0..n).map(|i| u16::from(inside(i))).collect(),
                age: vec![20.0; n],
                zeros: vec![0.0; n],
                elevation: (0..n)
                    .map(|i| if inside(i) { 2000.0 } else { 300.0 })
                    .collect(),
                edge_dist: vec![100_000.0; n],
                strain: vec![0.5; n],
                fold: (0..n).map(|i| 80.0 + 20.0 * noise(3, i)).collect(),
                // Varied cover, belt position and strike, so window sums
                // carry real rounding.
                cover: (0..n).map(|i| 1500.0 + 1000.0 * noise(1, i)).collect(),
                half: (0..n).map(|i| 0.3 + 0.4 * noise(2, i)).collect(),
            }
        }

        /// The inputs over the window `x0..x0 + w` by `z0..z0 + w`.
        fn window(&self, (x0, z0): (usize, usize), w: usize) -> Vec<Vec<f32>> {
            let cut = |v: &[f32]| -> Vec<f32> {
                (0..w * w)
                    .map(|i| v[(z0 + i / w) * self.w + x0 + i % w])
                    .collect()
            };
            [
                &self.age,
                &self.zeros,
                &self.elevation,
                &self.edge_dist,
                &self.strain,
                &self.fold,
                &self.cover,
                &self.half,
            ]
            .iter()
            .map(|v| cut(v))
            .collect()
        }
    }

    /// Per-event band widths measured over the whole world, in metres, are
    /// the per-tile band half-widths of the same belt times the cell size,
    /// and a belt 400 km wide keeps its full half-width.
    #[test]
    fn world_band_widths_equal_the_per_tile_widths() {
        let (w, mpc) = (200, 3200.0);
        let b = Belt::new(w, 40..165);
        let (_, half_m) = world_zones(&b.orogeny, &b.age, &b.zeros, &b.event, w, mpc);
        let settings = settings_of(&b.orogeny, &b.age, &b.zeros);
        let depth = zone_depth(&settings, &b.event, &b.age, w);
        let half = band_half_width(&depth, &settings, &b.event, &b.age);
        assert_eq!(half_m.len(), half.len());
        for (m, cells) in half_m.iter().zip(&half) {
            assert_eq!(m.to_bits(), (cells * mpc).to_bits());
        }
        let slot = zone_slot(Setting::Orogen, 1, 20.0, event_slots(&b.event));
        assert!(half_m[slot] >= 190_000.0, "{} m", half_m[slot]);
    }

    /// A broad window whose margin cannot reach the far edge of a 400 km belt
    /// reads the belt's zone depth from the whole grid and computes the same
    /// uplift on its core as the whole grid does, bit for bit; measured on
    /// the window alone, which sees no edge of the belt, the depth would be
    /// wrong.
    #[test]
    fn a_window_reads_the_whole_grid_zone_depth_of_a_wide_belt() {
        let (w, mpc) = (200, 3200.0);
        let b = Belt::new(w, 40..165);
        let (depth_m, half_m) = world_zones(&b.orogeny, &b.age, &b.zeros, &b.event, w, mpc);
        let zones = |depth: &[f32]| Zones {
            depth: depth.iter().map(|&d| f64::from(d) / mpc).collect(),
            half: half_m.iter().map(|&h| h / mpc).collect(),
            events: half_m.len() / 2,
        };
        let p = UpliftParams::default();
        let frame = |w: usize, origin: (i64, i64)| CellFrame {
            w,
            h: w,
            mpc,
            sea: 0.0,
            seed: 7,
            k: (0, 0),
            origin,
            sums: WindowSums::Exact,
        };
        let run = |v: &[Vec<f32>], codes: (&[u8], &[u16]), depth: &[f32], f: &CellFrame| {
            let n = f.w * f.h;
            let inputs = UpliftInputs {
                crust_type: &vec![CONTINENTAL; n],
                elevation: &v[2],
                low_cause: &vec![0; n],
                closing: &v[1],
                shear: &v[1],
                edge_dist: &v[3],
                event: codes.1,
                age: &v[0],
                fold: &v[5],
                strain: &v[4],
                wedge_position: &v[1],
                cover: &v[6],
                deform_age: &v[0],
                belt_pos: &v[7],
                belt_fill: &v[7],
                orogeny: codes.0,
            };
            uplift_layers(&inputs, f, Some(zones(depth)), &p)
        };
        let whole = run(
            &b.window((0, 0), w),
            (&b.orogeny, &b.event),
            &depth_m,
            &frame(w, (0, 0)),
        );
        // An 80-cell window, a 16-cell core and a 32-cell margin: the belt
        // reaches 62 cells either side of its centre line at column 102.
        let (x0, z0, ww) = (62, 60, 80);
        let cut_u8 = |v: &[u8]| -> Vec<u8> {
            (0..ww * ww)
                .map(|i| v[(z0 + i / ww) * w + x0 + i % ww])
                .collect()
        };
        let cut_u16 = |v: &[u16]| -> Vec<u16> {
            (0..ww * ww)
                .map(|i| v[(z0 + i / ww) * w + x0 + i % ww])
                .collect()
        };
        let cut_f32 = |v: &[f32]| -> Vec<f32> {
            (0..ww * ww)
                .map(|i| v[(z0 + i / ww) * w + x0 + i % ww])
                .collect()
        };
        let (orogeny, event) = (cut_u8(&b.orogeny), cut_u16(&b.event));
        let part = run(
            &b.window((x0, z0), ww),
            (&orogeny, &event),
            &cut_f32(&depth_m),
            &frame(ww, (x0 as i64, z0 as i64)),
        );
        for (layer, (a, b)) in part.iter().zip(&whole).enumerate() {
            for z in 32..48 {
                for x in 32..48 {
                    let (u, v) = (a[z * ww + x], b[(z0 + z) * w + x0 + x]);
                    assert_eq!(u.to_bits(), v.to_bits(), "layer {layer} at ({x}, {z})");
                }
            }
        }
        let settings = settings_of(&orogeny, &cut_f32(&b.age), &vec![0.0; ww * ww]);
        let local = zone_depth(&settings, &event, &cut_f32(&b.age), ww);
        let centre = 40 * ww + 40;
        let from_whole = f64::from(depth_m[(z0 + 40) * w + x0 + 40]) / mpc;
        assert!((from_whole - 62.0).abs() <= 1.0, "{from_whole}");
        assert_ne!(local[centre], from_whole, "the window sees the belt's edge");
    }
}
