//! Relief stage (D-12): the final surface `height = crust elevation + detail
//! noise`, in metres relative to the sea-level datum. Ranges are the isostatic
//! highlands of thickened crust before erosion; fold ridges live in
//! `uplift/uplift_rate` and the preview. Noise amplitude is its own parameter and
//! tapers to zero at sea level, and noise never moves a cell across sea level
//! (RESEARCH Pitfall 7), so noise never places land or ranges (ENG-07). The noise
//! is hand-written gradient noise over the splitmix hash using floor, multiply
//! and add only (D-12).

use serde::{Deserialize, Serialize};

use crate::hash::hash;
use crate::mapfile::{DType, Layer, LayerData};
use crate::params::{ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx};

const SALT_RELIEF: u64 = 0x5245_4c49; // "RELI"

/// Eight unit gradients: the axes and the diagonals (no trig).
const GRADIENTS: [(f64, f64); 8] = [
    (1.0, 0.0),
    (-1.0, 0.0),
    (0.0, 1.0),
    (0.0, -1.0),
    (0.707_106_77, 0.707_106_77),
    (-0.707_106_77, 0.707_106_77),
    (0.707_106_77, -0.707_106_77),
    (-0.707_106_77, -0.707_106_77),
];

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
        3
    }

    fn inputs(&self) -> &'static [(&'static str, &'static str)] {
        &[("crust", "elevation")]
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
        let spec = ctx.spec;
        let (w, h) = (spec.width_cells as usize, spec.height_cells as usize);
        let amplitude = f64::from(p.noise_amplitude_m);
        let taper_m = f64::from(p.noise_taper_m);
        let scale = spec.metres_per_cell / f64::from(p.noise_wavelength_m);
        let sea = spec.sea_level_m;

        let mut height = Vec::with_capacity(w * h);
        for z in 0..h {
            for x in 0..w {
                let surface = elevation[z * w + x];
                // Zero amplitude skips the noise term, so height is bit-exact.
                if p.noise_amplitude_m == 0.0 {
                    height.push(surface);
                    continue;
                }
                // A zero taper distance means no taper (and no 0 / 0).
                let taper = if taper_m > 0.0 {
                    smoothstep(f64::from((surface - sea).abs()) / taper_m)
                } else {
                    1.0
                };
                let n = fbm(
                    spec.seed,
                    spec.k,
                    &p,
                    (x as f64 + 0.5) * scale,
                    (z as f64 + 0.5) * scale,
                );
                let v = surface + (amplitude * taper * n) as f32;
                // Noise never moves a cell across sea level: land stops at sea
                // level, and water that would surface keeps its crust elevation.
                height.push(match (surface >= sea, v >= sea) {
                    (true, false) => sea,
                    (false, true) => surface,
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

/// Fractal sum of `p.octaves` gradient-noise octaves, coarsest first (a fixed-order
/// reduction), normalised by the amplitude sum so the result stays in [-1, 1].
fn fbm(seed: u64, k: (i32, i32), p: &ReliefParams, x: f64, z: f64) -> f64 {
    let (lacunarity, gain) = (f64::from(p.lacunarity), f64::from(p.gain));
    let (mut frequency, mut amplitude) = (1.0, 1.0);
    let (mut sum, mut norm) = (0.0, 0.0);
    for octave in 0..p.octaves {
        sum += amplitude * gradient_noise(seed, k, octave, x * frequency, z * frequency);
        norm += amplitude;
        frequency *= lacunarity;
        amplitude *= gain;
    }
    sum / norm
}

/// 2D gradient noise: hashed unit gradients at the lattice corners, quintic fade,
/// bilinear blend of the corner dot products. Floor, multiply and add only.
fn gradient_noise(seed: u64, k: (i32, i32), octave: u32, x: f64, z: f64) -> f64 {
    let (x0, z0) = (x.floor(), z.floor());
    let (fx, fz) = (x - x0, z - z0);
    let (ix, iz) = (x0 as i64, z0 as i64);
    let corner = |dx: i64, dz: i64| {
        // Corner indices fit 24 bits for every validated parameter set.
        let packed = ((ix + dx) as u64 & 0xff_ffff)
            | (((iz + dz) as u64 & 0xff_ffff) << 24)
            | (u64::from(octave) << 48);
        let (gx, gz) = GRADIENTS[(hash(seed, SALT_RELIEF, k.0, k.1, packed) % 8) as usize];
        gx * (fx - dx as f64) + gz * (fz - dz as f64)
    };
    let (u, v) = (fade(fx), fade(fz));
    let top = corner(0, 0) + u * (corner(1, 0) - corner(0, 0));
    let bottom = corner(0, 1) + u * (corner(1, 1) - corner(0, 1));
    top + v * (bottom - top)
}

/// Quintic fade 6t^5 - 15t^4 + 10t^3.
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

// note: duplicates `crust::smoothstep` (two uses); the shared noise module
// replaces both.
/// Polynomial smoothstep 3t^2 - 2t^3 with t clamped to [0, 1].
fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid() -> Vec<f64> {
        let p = ReliefParams::default();
        (0..64 * 64)
            .map(|i| {
                let (x, z) = (f64::from(i % 64), f64::from(i / 64));
                fbm(7, (1, -2), &p, x * 0.37, z * 0.37)
            })
            .collect()
    }

    #[test]
    fn fbm_is_bounded_varied_and_repeatable() {
        let a = grid();
        assert!(a.iter().all(|v| (-1.0..=1.0).contains(v)));
        let (lo, hi) = a
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| {
                (lo.min(v), hi.max(v))
            });
        assert!(hi - lo > 0.1, "fbm is not constant: {lo}..{hi}");
        let b = grid();
        assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()));
    }

    #[test]
    fn defaults_pass_and_too_many_octaves_are_rejected() {
        assert_eq!(ReliefParams::default().validate(), Ok(()));
        let p = ReliefParams {
            octaves: 9,
            ..ReliefParams::default()
        };
        assert_eq!(p.validate().unwrap_err().field, "relief.octaves");
    }
}
