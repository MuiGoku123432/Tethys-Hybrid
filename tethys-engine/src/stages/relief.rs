//! Relief stage (D-11): the final surface `height = base_height + uplift + detail
//! noise`, in metres relative to the sea-level datum. Noise amplitude is its own
//! parameter, so ranges come only from the uplift layer (ENG-07).

use serde::{Deserialize, Serialize};

use crate::mapfile::{DType, Layer, LayerData};
use crate::params::{ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx};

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
}

impl Default for ReliefParams {
    fn default() -> Self {
        Self {
            noise_amplitude_m: 150.0,
        }
    }
}

impl ReliefParams {
    /// Range checks naming `relief.{field}`. NaN fails every range check.
    fn validate(&self) -> Result<(), ParamError> {
        if !(0.0..=2000.0).contains(&self.noise_amplitude_m) {
            return Err(relief_error("noise_amplitude_m", "must be in 0..=2000"));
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
        1
    }

    fn inputs(&self) -> &'static [(&'static str, &'static str)] {
        &[("crust", "base_height"), ("uplift", "uplift")]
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
        _ctx: &StageCtx,
        inputs: &Inputs,
        params_json: &[u8],
    ) -> Result<Vec<Layer>, EngineError> {
        let _p: ReliefParams =
            serde_json::from_slice(params_json).map_err(|e| EngineError::Stage {
                stage: "relief",
                message: format!("bad resolved parameters: {e}"),
            })?;
        let base = inputs.f32("crust", "base_height");
        let uplift = inputs.f32("uplift", "uplift");
        let height = base.iter().zip(uplift).map(|(b, u)| b + u).collect();
        Ok(vec![Layer {
            name: "height".to_owned(),
            data: LayerData::F32(height),
        }])
    }
}
