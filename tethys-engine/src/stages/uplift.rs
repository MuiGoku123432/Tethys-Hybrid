//! Uplift stage (D-11): the present-day rock uplift rate in m/Myr. In this slice
//! it is positive only on active convergent plate boundaries and scales with the
//! closing rate; plan 07 replaces it with rule-based structure. Phase 3 erosion
//! consumes this `uplift_rate` layer.

use serde::{Deserialize, Serialize};

use crate::mapfile::{DType, Layer, LayerData};
use crate::params::{ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx};

/// `tectonics/boundary_type` code for a convergent boundary.
const CONVERGENT: u8 = 1;

const OUTPUTS: &[LayerSpec] = &[LayerSpec {
    name: "uplift_rate",
    units: "m/Myr",
    meaning: "present-day rock uplift rate (negative subsides)",
    valid: (-20_000.0, 20_000.0),
    dtype: DType::F32,
    signed: true,
}];

pub struct Uplift;

/// Uplift-rate parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct UpliftParams {
    /// Uplift rate in m/Myr per mm/yr of closing on a convergent boundary.
    pub uplift_per_closing: f32,
}

impl Default for UpliftParams {
    fn default() -> Self {
        Self {
            uplift_per_closing: 100.0,
        }
    }
}

/// Largest `uplift_per_closing`: times the largest closing rate tectonics writes
/// (200 mm/yr) it stays inside the layer's valid range.
const MAX_UPLIFT_PER_CLOSING: f32 = 100.0;

impl UpliftParams {
    /// Range checks naming `uplift.{field}`. NaN fails every range check.
    fn validate(&self) -> Result<(), ParamError> {
        if !(0.0..=MAX_UPLIFT_PER_CLOSING).contains(&self.uplift_per_closing) {
            return Err(ParamError {
                field: "uplift.uplift_per_closing".to_owned(),
                message: format!("must be in 0..={MAX_UPLIFT_PER_CLOSING}"),
            });
        }
        Ok(())
    }
}

impl Stage for Uplift {
    fn name(&self) -> &'static str {
        "uplift"
    }

    fn code_version(&self) -> u32 {
        3
    }

    fn inputs(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("tectonics", "boundary_type"),
            ("tectonics", "closing_rate"),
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
        _ctx: &StageCtx,
        inputs: &Inputs,
        params_json: &[u8],
    ) -> Result<Vec<Layer>, EngineError> {
        let p: UpliftParams =
            serde_json::from_slice(params_json).map_err(|e| EngineError::Stage {
                stage: "uplift",
                message: format!("bad resolved parameters: {e}"),
            })?;
        let boundary_type = inputs.u8("tectonics", "boundary_type");
        let closing_rate = inputs.f32("tectonics", "closing_rate");
        let uplift_rate: Vec<f32> = boundary_type
            .iter()
            .zip(closing_rate)
            .map(|(&kind, &closing)| {
                if kind == CONVERGENT {
                    p.uplift_per_closing * closing.max(0.0)
                } else {
                    0.0
                }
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
    fn uplift_per_closing_is_range_checked() {
        assert_eq!(UpliftParams::default().validate(), Ok(()));
        for bad in [-0.01, 100.01, f32::NAN] {
            let p = UpliftParams {
                uplift_per_closing: bad,
            };
            assert_eq!(
                p.validate().expect_err("out of range").field,
                "uplift.uplift_per_closing",
                "{bad}"
            );
        }
    }
}
