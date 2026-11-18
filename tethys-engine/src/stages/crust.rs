//! Crust stage, footprint part (D-11): the continental footprint from a few
//! hashed ellipses plus a margin profile giving shelf, slope and abyss, in metres
//! relative to the sea-level datum (D-10, ENG-03).

use serde::{Deserialize, Serialize};

use crate::hash::{hash, unit_f32};
use crate::mapfile::{DType, Layer, LayerData};
use crate::params::{ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx};

const SALT_ELLIPSE: u64 = 0x454c_4c49; // "ELLI"

const OUTPUTS: &[LayerSpec] = &[LayerSpec {
    name: "base_height",
    units: "m",
    meaning: "continental footprint and margin profile relative to sea level",
    valid: (-6000.0, 1000.0),
    dtype: DType::F32,
    signed: true,
}];

pub struct Crust;

/// Footprint and margin-profile parameters. Depths and heights are metres
/// relative to `world.sea_level_m`; widths are metres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CrustParams {
    /// Number of hashed ellipses unioned into the footprint.
    pub shape_count: u32,
    /// Fraction of the domain side, at each edge, forced to abyss.
    pub edge_margin_frac: f32,
    /// Interior land height reached `land_rise_m` inland from the coast.
    pub land_height_m: f32,
    pub land_rise_m: f32,
    pub shelf_depth_m: f32,
    pub shelf_width_m: f32,
    pub slope_width_m: f32,
    pub abyss_depth_m: f32,
}

impl Default for CrustParams {
    fn default() -> Self {
        Self {
            shape_count: 4,
            edge_margin_frac: 0.12,
            land_height_m: 250.0,
            land_rise_m: 8000.0,
            shelf_depth_m: -150.0,
            shelf_width_m: 4000.0,
            slope_width_m: 3000.0,
            abyss_depth_m: -3500.0,
        }
    }
}

/// Upper bound on every width and on `land_rise_m`, in metres.
const MAX_WIDTH_M: f32 = 50_000.0;

impl CrustParams {
    /// Range checks naming `crust.{field}` (bounded inputs, RESEARCH Pitfall 12).
    /// NaN fails every range check.
    fn validate(&self) -> Result<(), ParamError> {
        if !(1..=8).contains(&self.shape_count) {
            return Err(crust_error("shape_count", "must be in 1..=8"));
        }
        if !(0.05..=0.30).contains(&self.edge_margin_frac) {
            return Err(crust_error("edge_margin_frac", "must be in 0.05..=0.30"));
        }
        for (field, value) in [
            ("land_rise_m", self.land_rise_m),
            ("shelf_width_m", self.shelf_width_m),
            ("slope_width_m", self.slope_width_m),
        ] {
            if !(value > 0.0 && value <= MAX_WIDTH_M) {
                return Err(crust_error(field, "must be finite and in (0, 50000]"));
            }
        }
        let (lo, hi) = OUTPUTS[0].valid;
        let (land, shelf, abyss) = (self.land_height_m, self.shelf_depth_m, self.abyss_depth_m);
        if !(land > 0.0 && land <= hi) {
            return Err(crust_error(
                "land_height_m",
                &format!("must be finite, above 0 and at most {hi}"),
            ));
        }
        if !(shelf < 0.0 && shelf >= lo) {
            return Err(crust_error(
                "shelf_depth_m",
                &format!("must be finite, below 0 and at least {lo}"),
            ));
        }
        if !(abyss < shelf && abyss >= lo) {
            return Err(crust_error(
                "abyss_depth_m",
                &format!("must be finite, below crust.shelf_depth_m and at least {lo}"),
            ));
        }
        Ok(())
    }
}

fn crust_error(field: &str, message: &str) -> ParamError {
    ParamError {
        field: format!("crust.{field}"),
        message: message.to_owned(),
    }
}

impl Stage for Crust {
    fn name(&self) -> &'static str {
        "crust"
    }

    fn code_version(&self) -> u32 {
        1
    }

    fn inputs(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    fn outputs(&self) -> &'static [LayerSpec] {
        OUTPUTS
    }

    fn resolve_params(&self, section: Option<&serde_json::Value>) -> Result<Vec<u8>, ParamError> {
        let (params, bytes): (CrustParams, Vec<u8>) = resolve_section(section, "crust")?;
        params.validate()?;
        Ok(bytes)
    }

    fn run(
        &self,
        ctx: &StageCtx,
        _inputs: &Inputs,
        params_json: &[u8],
    ) -> Result<Vec<Layer>, EngineError> {
        let p: CrustParams =
            serde_json::from_slice(params_json).map_err(|e| EngineError::Stage {
                stage: "crust",
                message: format!("bad resolved parameters: {e}"),
            })?;
        let spec = ctx.spec;
        let shapes = ellipses(spec.shape_seed, p.shape_count);
        let (w, h) = (spec.width_cells as usize, spec.height_cells as usize);
        let side_m = f64::from(spec.width_cells) * spec.metres_per_cell;
        let sea = f64::from(spec.sea_level_m);

        let mut out = Vec::with_capacity(w * h);
        for z in 0..h {
            let v = (z as f64 + 0.5) / h as f64;
            for x in 0..w {
                let u = (x as f64 + 0.5) / w as f64;
                let f = shapes
                    .iter()
                    .map(|e| e.field(u, v))
                    .fold(f64::NEG_INFINITY, f64::max);
                let border = u.min(1.0 - u).min(v).min(1.0 - v);
                let cap = (border - f64::from(p.edge_margin_frac)) * side_m
                    - f64::from(p.shelf_width_m)
                    - f64::from(p.slope_width_m);
                let s = (f * 0.25 * side_m).min(cap);
                out.push((sea + profile(s, &p)) as f32);
            }
        }
        Ok(vec![Layer {
            name: "base_height".to_owned(),
            data: LayerData::F32(out),
        }])
    }
}

/// One footprint ellipse in normalised domain coordinates.
struct Ellipse {
    cu: f64,
    cv: f64,
    a: f64,
    b: f64,
    /// Unit direction of the `a` axis.
    ou: f64,
    ov: f64,
}

impl Ellipse {
    /// 1 at the centre, 0 on the boundary, negative outside.
    fn field(&self, u: f64, v: f64) -> f64 {
        let (du, dv) = (u - self.cu, v - self.cv);
        let along = (du * self.ou + dv * self.ov) / self.a;
        let across = (dv * self.ou - du * self.ov) / self.b;
        1.0 - (along * along + across * across).sqrt()
    }
}

fn ellipses(shape_seed: u64, count: u32) -> Vec<Ellipse> {
    (0..count)
        .map(|i| {
            let r = |j: u64| f64::from(unit_f32(hash(shape_seed, SALT_ELLIPSE, i as i32, 0, j)));
            let (vu, vv) = (2.0 * r(4) - 1.0, 2.0 * r(5) - 1.0);
            let len = (vu * vu + vv * vv).sqrt();
            let (ou, ov) = if len < 1e-3 {
                (1.0, 0.0)
            } else {
                (vu / len, vv / len)
            };
            Ellipse {
                cu: 0.5 + 0.35 * (r(0) - 0.5),
                cv: 0.5 + 0.35 * (r(1) - 0.5),
                a: 0.12 + 0.18 * r(2),
                b: 0.12 + 0.18 * r(3),
                ou,
                ov,
            }
        })
        .collect()
}

/// Height relative to sea level at signed pseudo-distance `s` metres from the
/// coast (positive inland): land rise, shelf, slope, abyss.
fn profile(s: f64, p: &CrustParams) -> f64 {
    let shelf_w = f64::from(p.shelf_width_m);
    let slope_w = f64::from(p.slope_width_m);
    let shelf = f64::from(p.shelf_depth_m);
    let abyss = f64::from(p.abyss_depth_m);
    if s >= 0.0 {
        f64::from(p.land_height_m) * smoothstep(s / f64::from(p.land_rise_m))
    } else if s >= -shelf_w {
        shelf * (-s / shelf_w)
    } else if s >= -shelf_w - slope_w {
        shelf + (abyss - shelf) * smoothstep((-s - shelf_w) / slope_w)
    } else {
        abyss
    }
}

/// Polynomial smoothstep 3t^2 - 2t^3 with t clamped to [0, 1].
fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(f: impl FnOnce(&mut CrustParams)) -> CrustParams {
        let mut p = CrustParams::default();
        f(&mut p);
        p
    }

    fn invalid_field(p: &CrustParams) -> String {
        p.validate().expect_err("expected a validation error").field
    }

    #[test]
    fn defaults_pass() {
        assert_eq!(CrustParams::default().validate(), Ok(()));
    }

    #[test]
    fn shape_count_outside_1_to_8_is_rejected() {
        for bad in [0, 9] {
            assert_eq!(
                invalid_field(&with(|p| p.shape_count = bad)),
                "crust.shape_count"
            );
        }
    }

    #[test]
    fn edge_margin_outside_bounds_is_rejected() {
        for bad in [0.04, 0.31] {
            assert_eq!(
                invalid_field(&with(|p| p.edge_margin_frac = bad)),
                "crust.edge_margin_frac"
            );
        }
    }

    #[test]
    fn abyss_at_or_above_shelf_is_rejected() {
        for bad in [-150.0, -100.0] {
            assert_eq!(
                invalid_field(&with(|p| p.abyss_depth_m = bad)),
                "crust.abyss_depth_m"
            );
        }
    }

    #[test]
    fn land_height_above_layer_range_is_rejected() {
        assert_eq!(
            invalid_field(&with(|p| p.land_height_m = 1000.5)),
            "crust.land_height_m"
        );
    }

    #[test]
    fn non_finite_width_is_rejected() {
        for bad in [f32::NAN, f32::INFINITY] {
            assert_eq!(
                invalid_field(&with(|p| p.shelf_width_m = bad)),
                "crust.shelf_width_m"
            );
        }
        assert_eq!(
            invalid_field(&with(|p| p.slope_width_m = 0.0)),
            "crust.slope_width_m"
        );
    }
}
