//! Uplift stage (D-04, D-11): the present-day rock uplift rate in m/Myr, drawn
//! by per-setting structure rules oriented by the tectonic history's fold
//! direction. Collision orogens and accreted terranes carry segmented,
//! plunging fold-thrust trains (`structure::fold_train`) under a rate envelope
//! that decays with orogeny age. Noise only roughens the rate inside the
//! structure. Phase 3 erosion consumes `uplift_rate`; it is never added to
//! relief (D-12).

mod structure;

use serde::{Deserialize, Serialize};

use crate::mapfile::{DType, Layer, LayerData};
use crate::noise::{fbm, smoothstep};
use crate::params::{ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx};
use crate::stages::tectonics::rules::distance_transform;

const SALT_ROUGH: u64 = 0x5552_4f55; // "UROU"

/// `tectonics/orogeny_type` codes.
const OROGENY_COLLISION: u8 = 1;
const OROGENY_TERRANE: u8 = 5;

/// Strain at which an orogen's envelope reaches its full rate (findings
/// section 2: 50 percent shortening builds a mature belt).
const FULL_STRAIN: f64 = 0.5;
/// The rate envelope ramps up over this distance inside an orogen's zone edge,
/// so belts taper instead of ending on the code layer's staircase.
const EDGE_TAPER_M: f64 = 20_000.0;
/// Roughness noise: octaves, and its coarsest wavelength as a multiple of
/// `fold_segment_m` (finer than a segment would add false ridges).
const ROUGH_OCTAVES: u32 = 3;
const ROUGH_LACUNARITY: f64 = 2.0;
const ROUGH_GAIN: f64 = 0.5;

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

/// Structure parameters. Lengths are real metres (D-17).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct UpliftParams {
    /// Peak uplift rate of an active collision orogen, in m/Myr.
    pub orogen_rate_m_per_myr: f32,
    /// E-folding time of an orogen's rate once its episode ends, in Myr.
    pub orogen_decay_myr: f32,
    /// Spacing of fold-thrust ridges across strike (Zagros 3.5-7.5 km).
    pub fold_wavelength_m: f32,
    /// Length of one fold segment along strike (20-50 km).
    pub fold_segment_m: f32,
    /// Share of the orogen envelope modulated by the fold ridges (0 flat, 1 full).
    pub fold_relief: f32,
    /// Relative amplitude of roughness noise inside the structure.
    pub roughness: f32,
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
        }
    }
}

impl UpliftParams {
    /// Range checks naming `uplift.{field}`. NaN fails every range check, and
    /// the lower bounds keep every divisor non-zero (T-01.2-17).
    fn validate(&self) -> Result<(), ParamError> {
        let ranges: [(&str, f32, f32, f32); 6] = [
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
        ];
        for (field, value, lo, hi) in ranges {
            if !(lo..=hi).contains(&value) {
                return Err(uplift_error(field, &format!("must be in {lo}..={hi}")));
            }
        }
        Ok(())
    }

    /// Rate envelope of an orogen of `age_myr` since its episode ended.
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

impl Stage for Uplift {
    fn name(&self) -> &'static str {
        "uplift"
    }

    fn code_version(&self) -> u32 {
        4
    }

    fn inputs(&self) -> &'static [(&'static str, &'static str)] {
        &[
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
        let orogeny = inputs.u8("tectonics", "orogeny_type");
        let age = inputs.f32("tectonics", "orogeny_age");
        let fold = inputs.f32("tectonics", "fold_dir");
        let strain = inputs.f32("tectonics", "strain");
        let spec = ctx.spec;
        let w = spec.width_cells as usize;
        debug_assert_eq!(spec.width_cells, spec.height_cells, "continents are square");
        let mpc = spec.metres_per_cell;
        let is_orogen = |o: u8| o == OROGENY_COLLISION || o == OROGENY_TERRANE;
        let outside: Vec<bool> = orogeny.iter().map(|&o| !is_orogen(o)).collect();
        let edge_cells = distance_transform(&outside, w);
        let rough_wavelength = f64::from(p.fold_segment_m);
        let uplift_rate: Vec<f32> = (0..w * w)
            .map(|i| {
                if !is_orogen(orogeny[i]) {
                    return 0.0;
                }
                let (x_m, z_m) = (
                    (i % w) as f64 * mpc + 0.5 * mpc,
                    (i / w) as f64 * mpc + 0.5 * mpc,
                );
                let envelope = p.decayed(p.orogen_rate_m_per_myr, age[i])
                    * (f64::from(strain[i]) / FULL_STRAIN).clamp(0.0, 1.0)
                    * smoothstep(edge_cells[i] * mpc / EDGE_TAPER_M);
                let folds =
                    structure::fold_train(&p, spec.seed, spec.k, x_m, z_m, f64::from(fold[i]));
                let relief = f64::from(p.fold_relief);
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
                let rate = envelope
                    * ((1.0 - relief) + relief * folds.relief)
                    * (1.0 + f64::from(p.roughness) * rough);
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
        ];
        for (p, field) in cases {
            assert_eq!(p.validate().expect_err("out of range").field, field);
        }
    }
}
