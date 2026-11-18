//! Uplift stage (D-11): convergent plate-boundary segments become mountain belts
//! whose peak height and half-width scale with the blended closing rate;
//! divergent segments give a shallow rift; transform segments give nothing. Both
//! terms come from the continuous crust distance and rate fields, so belts taper
//! with no seams, and round off beyond a segment end. Uplift fades to zero
//! offshore, so the abyss edge band (the ocean ring) is untouched. This `uplift`
//! layer, in metres, is the contract Phase 3 erosion consumes.

use serde::{Deserialize, Serialize};

use crate::mapfile::{DType, Layer, LayerData};
use crate::params::{ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx};

const OUTPUTS: &[LayerSpec] = &[
    LayerSpec {
        name: "uplift",
        units: "m",
        meaning: "tectonic uplift from plate boundaries (negative in rifts)",
        valid: (-2000.0, 8000.0),
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "boundary_type",
        units: "code: 0 none, 1 convergent, 2 divergent, 3 transform",
        meaning: "dominant boundary contribution wherever it exceeds 1 m",
        valid: (0.0, 3.0),
        dtype: DType::U8,
        signed: false,
    },
];

pub struct Uplift;

/// Belt and rift parameters. Heights and widths are metres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct UpliftParams {
    /// Belt crest height at full closing rate.
    pub peak_uplift_m: f32,
    /// Belt half-width at full closing rate (half of it at zero closing rate).
    pub belt_half_width_m: f32,
    /// Rift depth at full opening rate.
    pub rift_depth_m: f32,
    /// Closing rate that counts as full rate.
    pub closing_ref: f32,
}

impl Default for UpliftParams {
    fn default() -> Self {
        Self {
            peak_uplift_m: 3000.0,
            belt_half_width_m: 6000.0,
            rift_depth_m: 400.0,
            closing_ref: 1.0,
        }
    }
}

impl UpliftParams {
    /// Range checks naming `uplift.{field}`. NaN fails every range check.
    fn validate(&self) -> Result<(), ParamError> {
        if !(0.0..=8000.0).contains(&self.peak_uplift_m) {
            return Err(uplift_error("peak_uplift_m", "must be in 0..=8000"));
        }
        if !(500.0..=50_000.0).contains(&self.belt_half_width_m) {
            return Err(uplift_error("belt_half_width_m", "must be in 500..=50000"));
        }
        if !(0.0..=2000.0).contains(&self.rift_depth_m) {
            return Err(uplift_error("rift_depth_m", "must be in 0..=2000"));
        }
        // Above 0 so the rate ratio never divides by zero (T-01-11).
        if !(self.closing_ref > 0.0 && self.closing_ref <= 4.0) {
            return Err(uplift_error(
                "closing_ref",
                "must be finite, above 0 and at most 4",
            ));
        }
        Ok(())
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
        2
    }

    fn inputs(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("crust", "base_height"),
            ("crust", "convergent_dist"),
            ("crust", "convergent_rate"),
            ("crust", "divergent_dist"),
            ("crust", "divergent_rate"),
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
        let base = inputs.f32("crust", "base_height");
        let conv_dist = inputs.f32("crust", "convergent_dist");
        let conv_rate = inputs.f32("crust", "convergent_rate");
        let div_dist = inputs.f32("crust", "divergent_dist");
        let div_rate = inputs.f32("crust", "divergent_rate");
        let sea = f64::from(ctx.spec.sea_level_m);
        let (peak, half_width) = (f64::from(p.peak_uplift_m), f64::from(p.belt_half_width_m));
        let (rift_depth, rate_ref) = (f64::from(p.rift_depth_m), f64::from(p.closing_ref));

        let mut uplift = Vec::with_capacity(base.len());
        let mut boundary_type = Vec::with_capacity(base.len());
        for i in 0..base.len() {
            let c = (f64::from(conv_rate[i]) / rate_ref).clamp(0.0, 1.0);
            let w = half_width * (0.5 + 0.5 * c);
            let belt = peak * c * bump(f64::from(conv_dist[i]) / w);
            let cd = (f64::from(div_rate[i]) / rate_ref).clamp(0.0, 1.0);
            let rift = -rift_depth * cd * bump(f64::from(div_dist[i]) / (0.5 * half_width));
            let land = smoothstep((f64::from(base[i]) - (sea - 1000.0)) / 1000.0);
            uplift.push(((belt + rift) * land) as f32);
            boundary_type.push(if belt * land > 1.0 && belt >= -rift {
                1
            } else if -rift * land > 1.0 && -rift > belt {
                2
            } else {
                0
            });
        }
        Ok(vec![
            Layer {
                name: "uplift".to_owned(),
                data: LayerData::F32(uplift),
            },
            Layer {
                name: "boundary_type".to_owned(),
                data: LayerData::U8(boundary_type),
            },
        ])
    }
}

/// Belt cross-profile `(1 - t^2)^2` for `t < 1`, exactly 0 from `t = 1` on: 1 on
/// the boundary, smooth to zero at the belt edge, no `exp`.
fn bump(t: f64) -> f64 {
    if t >= 1.0 {
        return 0.0;
    }
    let s = 1.0 - t * t;
    s * s
}

// note: duplicates `crust::smoothstep`; two uses, so no shared helper yet.
/// Polynomial smoothstep 3t^2 - 2t^3 with t clamped to [0, 1].
fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bump_is_one_on_the_boundary_and_zero_from_the_belt_edge() {
        assert_eq!(bump(0.0), 1.0);
        assert_eq!(bump(1.0), 0.0);
        assert_eq!(bump(1.5), 0.0);
    }

    #[test]
    fn bump_never_rises_across_the_belt() {
        let samples: Vec<f64> = (0..=10).map(|i| bump(f64::from(i) * 0.1)).collect();
        assert!(samples.windows(2).all(|w| w[1] <= w[0]), "{samples:?}");
    }

    #[test]
    fn defaults_pass_and_zero_closing_ref_is_rejected() {
        assert_eq!(UpliftParams::default().validate(), Ok(()));
        let p = UpliftParams {
            closing_ref: 0.0,
            ..UpliftParams::default()
        };
        assert_eq!(p.validate().unwrap_err().field, "uplift.closing_ref");
    }
}
