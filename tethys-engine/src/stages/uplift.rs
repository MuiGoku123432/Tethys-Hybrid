//! Uplift stage (D-04, D-11): the present-day rock uplift rate in m/Myr, drawn
//! by per-setting structure rules oriented by the tectonic history's fold
//! direction and zone geometry (`structure`). Each cell takes the one setting
//! of its `tectonics/orogeny_type`: collision orogens and accreted terranes
//! carry segmented, plunging fold-thrust trains whose rate decays with
//! orogeny age down to an old-orogen floor; arcs a volcanic front and coastal
//! range; rifts alternating half-grabens; strike-slip zones push-ups and
//! pull-aparts at bends. Noise only roughens the rate inside the structure.
//! Phase 3 erosion consumes `uplift_rate`; it is never added to relief (D-12).

mod structure;

use serde::{Deserialize, Serialize};

use crate::mapfile::{DType, Layer, LayerData};
use crate::noise::{fbm, smoothstep};
use crate::params::{ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx};
use crate::stages::tectonics::rules::distance_transform;

const SALT_ROUGH: u64 = 0x5552_4f55; // "UROU"

/// Strain at which an orogen's envelope reaches its full rate (findings
/// section 2: 50 percent shortening builds a mature belt).
const FULL_STRAIN: f64 = 0.5;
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

const OUTPUTS: &[LayerSpec] = &[LayerSpec {
    name: "uplift_rate",
    units: "m/Myr",
    meaning: "present-day rock uplift rate (negative subsides)",
    valid: RATE_RANGE,
    dtype: DType::F32,
    signed: true,
}];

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
    /// Share of the orogen envelope modulated by the fold ridges (0 flat, 1 full).
    pub fold_relief: f32,
    /// Relative amplitude of roughness noise inside the structure.
    pub roughness: f32,
    /// Peak uplift rate of an active volcanic arc's front.
    pub arc_rate_m_per_myr: f32,
    /// Length of one half-graben segment along a rift (about 100 km).
    pub rift_segment_m: f32,
    /// Subsidence rate of an active graben floor at its border fault.
    pub rift_rate_m_per_myr: f32,
    /// Uplift (restraining) or subsidence (releasing) rate of a full bend on
    /// an active strike-slip fault.
    pub bend_rate_m_per_myr: f32,
    /// Floor under the decayed rate of collision orogens and terranes, so old
    /// belts keep a low residual rate and their fold pattern.
    pub old_orogen_rate_m_per_myr: f32,
}

impl Default for UpliftParams {
    fn default() -> Self {
        Self {
            orogen_rate_m_per_myr: 3000.0,
            orogen_decay_myr: 40.0,
            fold_wavelength_m: 5000.0,
            fold_segment_m: 35_000.0,
            fold_relief: 0.6,
            roughness: 0.15,
            arc_rate_m_per_myr: 800.0,
            rift_segment_m: 100_000.0,
            rift_rate_m_per_myr: 600.0,
            bend_rate_m_per_myr: 500.0,
            old_orogen_rate_m_per_myr: 50.0,
        }
    }
}

impl UpliftParams {
    /// Range checks naming `uplift.{field}`. NaN fails every range check, and
    /// the lower bounds keep every divisor non-zero (T-01.2-17).
    fn validate(&self) -> Result<(), ParamError> {
        let ranges: [(&str, f32, f32, f32); 11] = [
            (
                "orogen_rate_m_per_myr",
                self.orogen_rate_m_per_myr,
                0.0,
                15_000.0,
            ),
            ("orogen_decay_myr", self.orogen_decay_myr, 5.0, 500.0),
            ("fold_wavelength_m", self.fold_wavelength_m, 3500.0, 7500.0),
            ("fold_segment_m", self.fold_segment_m, 20_000.0, 50_000.0),
            ("fold_relief", self.fold_relief, 0.0, 1.0),
            ("roughness", self.roughness, 0.0, 0.5),
            ("arc_rate_m_per_myr", self.arc_rate_m_per_myr, 0.0, 5000.0),
            ("rift_segment_m", self.rift_segment_m, 50_000.0, 200_000.0),
            ("rift_rate_m_per_myr", self.rift_rate_m_per_myr, 0.0, 5000.0),
            ("bend_rate_m_per_myr", self.bend_rate_m_per_myr, 0.0, 5000.0),
            (
                "old_orogen_rate_m_per_myr",
                self.old_orogen_rate_m_per_myr,
                0.0,
                500.0,
            ),
        ];
        for (field, value, lo, hi) in ranges {
            if !(lo..=hi).contains(&value) {
                return Err(uplift_error(field, &format!("must be in {lo}..={hi}")));
            }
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
    /// Collision orogen (code 1) or accreted terrane (code 5).
    Orogen,
    Arc,
    Rift,
    StrikeSlip,
}

impl Setting {
    fn of(code: u8) -> Setting {
        match code {
            1 | 5 => Setting::Orogen,
            2 => Setting::Arc,
            3 => Setting::Rift,
            4 => Setting::StrikeSlip,
            _ => Setting::None,
        }
    }
}

/// Depth of every cell inside its zone, in cells: about the distance from its
/// centre to the zone's edge. A zone is a connected run of one setting and,
/// except for orogens (whose events merge into one belt), one event, so an
/// active arc or rift band is measured on its own and not across older bands
/// of the same kind beside it. Edge cells (a 4-neighbour in another zone) are
/// half a cell deep; one distance transform to them serves every zone.
fn zone_depth(settings: &[Setting], event: &[u8], w: usize) -> Vec<f64> {
    let key = |i: usize| match settings[i] {
        Setting::Orogen => (Setting::Orogen, 0),
        s => (s, event[i]),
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

/// Largest zone depth over each event's cells, in cells (at least 1): the
/// half-width of the event's band, so depth over it is 1 on the centre line.
fn event_half_width(depth: &[f64], event: &[u8]) -> [f64; 256] {
    let mut half = [1.0f64; 256];
    for (&d, &e) in depth.iter().zip(event) {
        let h = &mut half[usize::from(e)];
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
        5
    }

    fn inputs(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("tectonics", "closing_rate"),
            ("tectonics", "shear_rate"),
            ("tectonics", "plate_edge_dist"),
            ("tectonics", "event_id"),
            ("tectonics", "orogeny_type"),
            ("tectonics", "orogeny_age"),
            ("tectonics", "fold_dir"),
            ("tectonics", "strain"),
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
        let closing = inputs.f32("tectonics", "closing_rate");
        let shear = inputs.f32("tectonics", "shear_rate");
        let edge_dist = inputs.f32("tectonics", "plate_edge_dist");
        let event = inputs.u8("tectonics", "event_id");
        let age = inputs.f32("tectonics", "orogeny_age");
        let fold = inputs.f32("tectonics", "fold_dir");
        let strain = inputs.f32("tectonics", "strain");
        let settings: Vec<Setting> = inputs
            .u8("tectonics", "orogeny_type")
            .iter()
            .map(|&c| Setting::of(c))
            .collect();
        let spec = ctx.spec;
        let w = spec.width_cells as usize;
        debug_assert_eq!(spec.width_cells, spec.height_cells, "continents are square");
        let mpc = spec.metres_per_cell;
        let depth = zone_depth(&settings, event, w);
        let half = event_half_width(&depth, event);
        let (fault_closing, fault_shear) = fault_kinematics(&settings, closing, shear, w, mpc);
        let rough_wavelength = f64::from(p.fold_segment_m);
        let uplift_rate: Vec<f32> = (0..w * w)
            .map(|i| {
                let setting = settings[i];
                if setting == Setting::None {
                    return 0.0;
                }
                let x_m = ((i % w) as f64 + 0.5) * mpc;
                let z_m = ((i / w) as f64 + 0.5) * mpc;
                let fold_deg = f64::from(fold[i]);
                let medial = (depth[i] / half[usize::from(event[i])]).min(1.0);
                let rate = match setting {
                    Setting::None => 0.0,
                    Setting::Orogen => {
                        let envelope = p
                            .decayed(p.orogen_rate_m_per_myr, age[i])
                            .max(f64::from(p.old_orogen_rate_m_per_myr))
                            * (f64::from(strain[i]) / FULL_STRAIN).clamp(0.0, 1.0)
                            * smoothstep(depth[i] * mpc / EDGE_TAPER_M);
                        let folds =
                            structure::fold_train(&p, spec.seed, spec.k, x_m, z_m, fold_deg);
                        let relief = f64::from(p.fold_relief);
                        envelope * ((1.0 - relief) + relief * folds.relief)
                    }
                    Setting::Arc => {
                        let inward = gradient(|j| depth[j], i, w);
                        let away = gradient(|j| f64::from(edge_dist[j]), i, w);
                        p.decayed(p.arc_rate_m_per_myr, age[i])
                            * structure::arc(medial, cosine(inward, away))
                    }
                    Setting::Rift => {
                        let inward = gradient(|j| depth[j], i, w);
                        let r = fold_deg.to_radians();
                        let normal = (-libm::sin(r), libm::cos(r));
                        // Depth falls away from the axis on the +normal side.
                        let across = -cosine(inward, normal) * (1.0 - medial);
                        p.decayed(p.rift_rate_m_per_myr, age[i])
                            * structure::half_graben(
                                &p, spec.seed, spec.k, x_m, z_m, fold_deg, across,
                            )
                    }
                    Setting::StrikeSlip => {
                        p.decayed(p.bend_rate_m_per_myr, age[i])
                            * structure::bend(fault_closing[i], fault_shear[i])
                            * smoothstep(medial)
                    }
                };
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
                let rate = rate * (1.0 + f64::from(p.roughness) * rough);
                (rate as f32).clamp(RATE_RANGE.0, RATE_RANGE.1)
            })
            .collect();
        Ok(vec![Layer {
            name: "uplift_rate".to_owned(),
            data: LayerData::F32(uplift_rate),
        }])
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
                    rift_segment_m: 49_999.0,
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
        ];
        for (p, field) in cases {
            assert_eq!(p.validate().expect_err("out of range").field, field);
        }
    }
}
