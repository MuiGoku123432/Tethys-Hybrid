//! Crust stage (D-11): the continental footprint from a few hashed ellipses, with
//! their outline domain-warped and roughened by fractal coast noise and a smooth
//! rounded-square falloff toward the domain edge, plus a margin profile giving
//! shelf, slope and abyss, in metres relative to the sea-level datum (D-10,
//! ENG-03). The noise is hand-written gradient noise over the splitmix hash
//! using floor, multiply and add only (D-12). Also plate-lite crustal blocks, Voronoi cells of
//! a hashed jittered seed grid with hashed motion vectors. The Voronoi boundary
//! segments are built exactly and each is classed convergent, divergent or
//! transform. Every cell records its distance to the nearest segment, plus
//! distance and distance-blended rate fields for the convergent and the divergent
//! segments; these are continuous, so belts built from them have no seams.

use serde::{Deserialize, Serialize};

use crate::hash::{hash, unit_f32};
use crate::mapfile::{DType, Layer, LayerData};
use crate::params::{ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx};

const SALT_ELLIPSE: u64 = 0x454c_4c49; // "ELLI"
const SALT_PLATE: u64 = 0x504c_4154; // "PLAT"
const SALT_COAST: u64 = 0x434f_4153; // "COAS"
const SALT_WARP_U: u64 = 0x5741_5255; // "WARU"
const SALT_WARP_V: u64 = 0x5741_5256; // "WARV"

/// Weight of the hashed-ellipse mass in the footprint field.
const SHAPE_WEIGHT: f64 = 0.6;
/// Footprint field to pseudo-distance: s = field x FIELD_SCALE x side_m.
const FIELD_SCALE: f64 = 0.25;
/// Per-octave amplitude and frequency factors of the coast and warp noise.
const COAST_GAIN: f64 = 0.6;
const COAST_LACUNARITY: f64 = 2.0;
/// Base wavelength of the domain warp as a fraction of the side, and its octaves.
const WARP_WAVELENGTH_FRAC: f64 = 0.35;
const WARP_OCTAVES: u32 = 3;
/// Rounded-square radius at which the edge falloff starts (1 = full strength).
const FALLOFF_START: f64 = 0.7;
/// Floor on the falloff radius so experimental small sizes stay finite (T-01-33).
const MIN_SAFE_RADIUS: f64 = 0.05;
/// Smallest falloff radius `run` accepts; below it the continent has no room for land.
const MIN_LAND_RADIUS: f64 = 0.15;

// note: GRADIENTS, gradient_noise, fbm and fade duplicate relief.rs (two uses);
// relief.rs stays untouched so its output bytes cannot change.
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

/// `boundary_class` codes.
const CONVERGENT: u8 = 1;
const DIVERGENT: u8 = 2;
const TRANSFORM: u8 = 3;

/// Distance written when a boundary class has no segment, in metres.
const NO_BOUNDARY_M: f64 = 1.0e7;

const OUTPUTS: &[LayerSpec] = &[
    LayerSpec {
        name: "base_height",
        units: "m",
        meaning: "continental footprint and margin profile relative to sea level",
        valid: (-6000.0, 1000.0),
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "plate_id",
        units: "index",
        meaning: "crustal block (nearest plate seed, row-major in the seed grid)",
        valid: (0.0, 143.0),
        dtype: DType::U8,
        signed: false,
    },
    LayerSpec {
        name: "boundary_dist",
        units: "m",
        meaning: "distance to the nearest plate-boundary segment",
        valid: (0.0, 1.0e7),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "closing_rate",
        units: "relative speed",
        meaning: "closing speed across the nearest plate-boundary segment (positive converges)",
        valid: (-4.0, 4.0),
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "boundary_class",
        units: "code: 1 convergent, 2 divergent, 3 transform",
        meaning: "class of the nearest plate-boundary segment from closing rate versus shear",
        valid: (1.0, 3.0),
        dtype: DType::U8,
        signed: false,
    },
    LayerSpec {
        name: "convergent_dist",
        units: "m",
        meaning: "distance to the nearest convergent plate-boundary segment (1.0e7 when there is none)",
        valid: (0.0, 1.0e7),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "convergent_rate",
        units: "relative speed",
        meaning: "closing rate of nearby convergent segments, blended by distance",
        valid: (0.0, 4.0),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "divergent_dist",
        units: "m",
        meaning: "distance to the nearest divergent plate-boundary segment (1.0e7 when there is none)",
        valid: (0.0, 1.0e7),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "divergent_rate",
        units: "relative speed",
        meaning: "opening rate of nearby divergent segments, blended by distance",
        valid: (0.0, 4.0),
        dtype: DType::F32,
        signed: false,
    },
];

pub struct Crust;

/// Footprint and margin-profile parameters. Depths and heights are metres
/// relative to `world.sea_level_m`; widths are metres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CrustParams {
    /// Number of hashed ellipses unioned into the footprint.
    pub shape_count: u32,
    /// Fraction of the domain side, at each edge, that is always abyss; the smooth
    /// edge falloff reaches full strength before it.
    pub edge_margin_frac: f32,
    /// Interior land height reached `land_rise_m` inland from the coast.
    pub land_height_m: f32,
    pub land_rise_m: f32,
    pub shelf_depth_m: f32,
    pub shelf_width_m: f32,
    pub slope_width_m: f32,
    pub abyss_depth_m: f32,
    /// Plate seeds per side of the jittered seed grid (n x n crustal blocks).
    pub blocks_per_side: u32,
    /// Fraction of a seed-grid cell a plate seed may move from its centre.
    pub seed_jitter: f32,
    /// Plate speed range, relative units.
    pub speed_min: f32,
    pub speed_max: f32,
    /// A boundary is transform when |closing| < transform_ratio x shear.
    pub transform_ratio: f32,
    /// Along-strike length over which nearby segment rates blend, in metres.
    pub rate_blend_m: f32,
    /// Amplitude of the fractal coast noise in footprint-field units.
    pub coast_noise: f32,
    /// Domain-warp displacement of the ellipse outline, fraction of the side.
    pub coast_warp_frac: f32,
    /// Base wavelength of the coast noise, fraction of the side.
    pub coast_wavelength_frac: f32,
    /// Octaves of coast noise.
    pub coast_octaves: u32,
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
            blocks_per_side: 4,
            seed_jitter: 0.8,
            speed_min: 0.2,
            speed_max: 1.0,
            transform_ratio: 0.5,
            rate_blend_m: 4000.0,
            coast_noise: 2.5,
            coast_warp_frac: 0.25,
            coast_wavelength_frac: 0.15,
            coast_octaves: 8,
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
        // At most 144 seeds bounds the per-cell seed scan (T-01-10).
        if !(2..=12).contains(&self.blocks_per_side) {
            return Err(crust_error("blocks_per_side", "must be in 2..=12"));
        }
        // Jitter below 1 keeps every seed inside its own grid cell, so no two seeds
        // coincide and the bisector distance never divides by zero (T-01-11).
        if !(0.0..=0.95).contains(&self.seed_jitter) {
            return Err(crust_error("seed_jitter", "must be in 0..=0.95"));
        }
        if !(self.speed_min > 0.0 && self.speed_min <= self.speed_max) {
            return Err(crust_error(
                "speed_min",
                "must be finite, above 0 and at most crust.speed_max",
            ));
        }
        if !(0.0..=2.0).contains(&self.speed_max) {
            return Err(crust_error("speed_max", "must be finite and at most 2"));
        }
        if !(0.0..=4.0).contains(&self.transform_ratio) {
            return Err(crust_error("transform_ratio", "must be in 0..=4"));
        }
        // A floor keeps the rate-blend weights finite and nonzero (T-01-29).
        if !(500.0..=50_000.0).contains(&self.rate_blend_m) {
            return Err(crust_error("rate_blend_m", "must be in 500..=50000"));
        }
        if !(0.0..=3.0).contains(&self.coast_noise) {
            return Err(crust_error("coast_noise", "must be in 0..=3"));
        }
        if !(0.0..=0.3).contains(&self.coast_warp_frac) {
            return Err(crust_error("coast_warp_frac", "must be in 0..=0.3"));
        }
        // A floor keeps lattice corners below 2^24 at every octave.
        if !(0.05..=1.0).contains(&self.coast_wavelength_frac) {
            return Err(crust_error("coast_wavelength_frac", "must be in 0.05..=1"));
        }
        // Bounds per-cell noise work at 8 + 2 x WARP_OCTAVES evaluations (T-01-31).
        if !(1..=8).contains(&self.coast_octaves) {
            return Err(crust_error("coast_octaves", "must be in 1..=8"));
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
        4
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
        // Below this falloff radius the edge falloff drowns (almost) every cell, so
        // the continent would come back empty; MIN_SAFE_RADIUS only keeps it finite.
        let margins_m = f64::from(p.shelf_width_m) + f64::from(p.slope_width_m);
        let r_safe = 0.5 - f64::from(p.edge_margin_frac) - margins_m / side_m;
        if r_safe < MIN_LAND_RADIUS {
            return Err(EngineError::Stage {
                stage: "crust",
                message: format!(
                    "crust.edge_margin_frac + crust.shelf_width_m + crust.slope_width_m \
                     leave no room for land at side {side_m} m \
                     (falloff radius {r_safe:.3}, need at least {MIN_LAND_RADIUS})"
                ),
            });
        }
        let sea = f64::from(spec.sea_level_m);

        let (wc, hc) = (f64::from(spec.width_cells), f64::from(spec.height_cells));
        let plates = plates(spec.seed, spec.k, &p, wc);
        let edges = edges(&plates, wc, hc, &p);
        let blend2 = f64::from(p.rate_blend_m) * f64::from(p.rate_blend_m);
        let weight = |d: f64| {
            let q = blend2 / (d * d + blend2);
            q * q
        };
        let mut out = Vec::with_capacity(w * h);
        let mut plate_id = Vec::with_capacity(w * h);
        let mut boundary_dist = Vec::with_capacity(w * h);
        let mut closing_rate = Vec::with_capacity(w * h);
        let mut boundary_class = Vec::with_capacity(w * h);
        let mut convergent_dist = Vec::with_capacity(w * h);
        let mut convergent_rate = Vec::with_capacity(w * h);
        let mut divergent_dist = Vec::with_capacity(w * h);
        let mut divergent_rate = Vec::with_capacity(w * h);
        for z in 0..h {
            let v = (z as f64 + 0.5) / h as f64;
            for x in 0..w {
                let u = (x as f64 + 0.5) / w as f64;
                let s = footprint_s(&shapes, &p, spec.shape_seed, side_m, u, v);
                out.push((sea + profile(s, &p)) as f32);

                // Nearest seed and nearest segment: ascending index, strict
                // less-than, so exact ties go to the lower index (ENG-04).
                let (px, pz) = (x as f64 + 0.5, z as f64 + 0.5);
                let (mut nearest, mut nearest_d2) = (0usize, f64::INFINITY);
                for (i, s) in plates.iter().enumerate() {
                    let d2 = (px - s.x) * (px - s.x) + (pz - s.z) * (pz - s.z);
                    if d2 < nearest_d2 {
                        (nearest, nearest_d2) = (i, d2);
                    }
                }
                plate_id.push(nearest as u8);

                let (mut dist, mut closing, mut class) = (NO_BOUNDARY_M, 0.0, TRANSFORM);
                let (mut conv_d, mut conv_w, mut conv_wr) = (NO_BOUNDARY_M, 0.0, 0.0);
                let (mut div_d, mut div_w, mut div_wr) = (NO_BOUNDARY_M, 0.0, 0.0);
                for e in &edges {
                    let d = segment_dist(e, px, pz) * spec.metres_per_cell;
                    if d < dist {
                        (dist, closing, class) = (d, e.closing, e.class);
                    }
                    match e.class {
                        CONVERGENT => {
                            let wd = weight(d);
                            conv_d = conv_d.min(d);
                            conv_w += wd;
                            conv_wr += wd * e.closing;
                        }
                        DIVERGENT => {
                            let wd = weight(d);
                            div_d = div_d.min(d);
                            div_w += wd;
                            div_wr += wd * -e.closing;
                        }
                        _ => {}
                    }
                }
                // A class with no segment has zero weight: sentinel distance, rate 0.
                let blend = |wr: f64, w: f64| {
                    if w > 0.0 {
                        (wr / w).clamp(0.0, 4.0)
                    } else {
                        0.0
                    }
                };
                boundary_dist.push(dist as f32);
                closing_rate.push(closing as f32);
                boundary_class.push(class);
                convergent_dist.push(conv_d as f32);
                convergent_rate.push(blend(conv_wr, conv_w) as f32);
                divergent_dist.push(div_d as f32);
                divergent_rate.push(blend(div_wr, div_w) as f32);
            }
        }
        Ok(vec![
            Layer {
                name: "base_height".to_owned(),
                data: LayerData::F32(out),
            },
            Layer {
                name: "plate_id".to_owned(),
                data: LayerData::U8(plate_id),
            },
            Layer {
                name: "boundary_dist".to_owned(),
                data: LayerData::F32(boundary_dist),
            },
            Layer {
                name: "closing_rate".to_owned(),
                data: LayerData::F32(closing_rate),
            },
            Layer {
                name: "boundary_class".to_owned(),
                data: LayerData::U8(boundary_class),
            },
            Layer {
                name: "convergent_dist".to_owned(),
                data: LayerData::F32(convergent_dist),
            },
            Layer {
                name: "convergent_rate".to_owned(),
                data: LayerData::F32(convergent_rate),
            },
            Layer {
                name: "divergent_dist".to_owned(),
                data: LayerData::F32(divergent_dist),
            },
            Layer {
                name: "divergent_rate".to_owned(),
                data: LayerData::F32(divergent_rate),
            },
        ])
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

/// One crustal block: seed position in cell units and motion vector.
struct Plate {
    x: f64,
    z: f64,
    vx: f64,
    vz: f64,
}

/// The n x n jittered plate seeds over a square domain of `side_cells`, row-major.
fn plates(seed: u64, k: (i32, i32), p: &CrustParams, side_cells: f64) -> Vec<Plate> {
    let n = p.blocks_per_side;
    let cell = side_cells / f64::from(n);
    let jitter = f64::from(p.seed_jitter);
    let (speed_min, speed_max) = (f64::from(p.speed_min), f64::from(p.speed_max));
    (0..n * n)
        .map(|index| {
            let r = |c: u64| {
                f64::from(unit_f32(hash(
                    seed,
                    SALT_PLATE,
                    k.0,
                    k.1,
                    u64::from(index) * 8 + c,
                )))
            };
            let (i, j) = (f64::from(index % n), f64::from(index / n));
            // note: same hashed-direction normalisation as `ellipses` above; two
            // uses, so no shared helper yet.
            let (dx, dz) = (2.0 * r(2) - 1.0, 2.0 * r(3) - 1.0);
            let len = (dx * dx + dz * dz).sqrt();
            let (ux, uz) = if len < 1e-3 {
                (1.0, 0.0)
            } else {
                (dx / len, dz / len)
            };
            let speed = speed_min + r(4) * (speed_max - speed_min);
            Plate {
                x: (i + 0.5 + (r(0) - 0.5) * jitter) * cell,
                z: (j + 0.5 + (r(1) - 0.5) * jitter) * cell,
                vx: ux * speed,
                vz: uz * speed,
            }
        })
        .collect()
}

/// One Voronoi boundary segment, endpoints in cell units, with the closing rate
/// across it and its class.
struct Edge {
    ax: f64,
    az: f64,
    bx: f64,
    bz: f64,
    closing: f64,
    class: u8,
}

/// The Voronoi boundary segments of `plates` inside the box [0, width] x
/// [0, height]: for each seed pair i < j in ascending order, their bisector
/// clipped by the box and by every other seed, classed from closing rate versus
/// shear. Segments of length 1e-6 cells or less are dropped (T-01-29).
fn edges(plates: &[Plate], width: f64, height: f64, p: &CrustParams) -> Vec<Edge> {
    let mut out = Vec::new();
    for (i, a) in plates.iter().enumerate() {
        for (j, b) in plates.iter().enumerate().skip(i + 1) {
            let (ex, ez) = (b.x - a.x, b.z - a.z);
            let sep = (ex * ex + ez * ez).sqrt();
            let (nx, nz) = (ex / sep, ez / sep);
            // Bisector m + t s, with t the unit direction along it.
            let (mx, mz) = (0.5 * (a.x + b.x), 0.5 * (a.z + b.z));
            let (tx, tz) = (-nz, nx);
            let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
            for (m, t, max) in [(mx, tx, width), (mz, tz, height)] {
                if t == 0.0 {
                    if !(0.0..=max).contains(&m) {
                        hi = f64::NEG_INFINITY;
                    }
                } else {
                    let (s0, s1) = (-m / t, (max - m) / t);
                    lo = lo.max(s0.min(s1));
                    hi = hi.min(s0.max(s1));
                }
            }
            // Stay nearer to a than to every other seed c: with q the a|c
            // midpoint, (m + t s - q).(c - a) <= 0 is linear in s.
            for (k, c) in plates.iter().enumerate() {
                if k == i || k == j {
                    continue;
                }
                let (cx, cz) = (c.x - a.x, c.z - a.z);
                let coef = tx * cx + tz * cz;
                let rhs = (0.5 * (a.x + c.x) - mx) * cx + (0.5 * (a.z + c.z) - mz) * cz;
                if coef > 0.0 {
                    hi = hi.min(rhs / coef);
                } else if coef < 0.0 {
                    lo = lo.max(rhs / coef);
                } else if rhs < 0.0 {
                    hi = f64::NEG_INFINITY;
                }
            }
            // The box clip always leaves lo finite (t is a unit vector), so this
            // difference is never NaN.
            if hi - lo <= 1e-6 {
                continue;
            }
            let (dvx, dvz) = (b.vx - a.vx, b.vz - a.vz);
            let closing = (-(dvx * nx + dvz * nz)).clamp(-4.0, 4.0);
            let shear = (dvx * nz - dvz * nx).abs();
            let class = if closing.abs() < f64::from(p.transform_ratio) * shear {
                TRANSFORM
            } else if closing > 0.0 {
                CONVERGENT
            } else {
                DIVERGENT
            };
            out.push(Edge {
                ax: mx + tx * lo,
                az: mz + tz * lo,
                bx: mx + tx * hi,
                bz: mz + tz * hi,
                closing,
                class,
            });
        }
    }
    out
}

/// Distance in cells from (px, pz) to segment `e`; beyond an end it is the
/// distance to that endpoint.
fn segment_dist(e: &Edge, px: f64, pz: f64) -> f64 {
    let (ex, ez) = (e.bx - e.ax, e.bz - e.az);
    let (qx, qz) = (px - e.ax, pz - e.az);
    let t = ((qx * ex + qz * ez) / (ex * ex + ez * ez)).clamp(0.0, 1.0);
    let (dx, dz) = (qx - t * ex, qz - t * ez);
    (dx * dx + dz * dz).sqrt()
}

/// Signed pseudo-distance in metres from the coast (positive inland) at normalised
/// (u, v): the hashed ellipses evaluated on domain-warped coordinates, plus fractal
/// coast noise, minus a smooth rounded-square falloff toward the domain edge.
///
/// Ocean-ring guarantee (ENG-06, D-09): mass <= 1 and |coast| <= 1, so wherever
/// rho >= 1 the field is at most -guard and s <= -(shelf_width_m + slope_width_m),
/// where `profile` returns abyss_depth_m. Every edge-band cell has
/// max(|u - 0.5|, |v - 0.5|) > 0.5 - edge_margin_frac >= r_safe, so rho > 1 there.
/// MIN_SAFE_RADIUS keeps experimental small sizes finite (T-01-33).
fn footprint_s(
    shapes: &[Ellipse],
    p: &CrustParams,
    shape_seed: u64,
    side_m: f64,
    u: f64,
    v: f64,
) -> f64 {
    let warp = f64::from(p.coast_warp_frac);
    let (qu, qv) = (u / WARP_WAVELENGTH_FRAC, v / WARP_WAVELENGTH_FRAC);
    let wu = u + warp * fbm(shape_seed, SALT_WARP_U, WARP_OCTAVES, qu, qv);
    let wv = v + warp * fbm(shape_seed, SALT_WARP_V, WARP_OCTAVES, qu, qv);
    let mass = shapes
        .iter()
        .map(|e| e.field(wu, wv))
        .fold(f64::NEG_INFINITY, f64::max);
    let wavelength = f64::from(p.coast_wavelength_frac);
    let coast = fbm(
        shape_seed,
        SALT_COAST,
        p.coast_octaves,
        u / wavelength,
        v / wavelength,
    );

    let margins_m = f64::from(p.shelf_width_m) + f64::from(p.slope_width_m);
    let r_safe = (0.5 - f64::from(p.edge_margin_frac) - margins_m / side_m).max(MIN_SAFE_RADIUS);
    let (x, z) = ((u - 0.5) / r_safe, (v - 0.5) / r_safe);
    let rho = (x * x * x * x + z * z * z * z).sqrt().sqrt();
    let guard = margins_m / (FIELD_SCALE * side_m);
    let noise = f64::from(p.coast_noise);
    let falloff =
        (SHAPE_WEIGHT + noise + guard) * smoothstep((rho - FALLOFF_START) / (1.0 - FALLOFF_START));
    (SHAPE_WEIGHT * mass + noise * coast - falloff) * FIELD_SCALE * side_m
}

/// Fractal sum of `octaves` gradient-noise octaves, coarsest first (a fixed-order
/// reduction), normalised by the amplitude sum so the result stays in [-1, 1].
fn fbm(seed: u64, salt: u64, octaves: u32, x: f64, z: f64) -> f64 {
    let (mut frequency, mut amplitude) = (1.0, 1.0);
    let (mut sum, mut norm) = (0.0, 0.0);
    for octave in 0..octaves {
        sum += amplitude * gradient_noise(seed, salt, octave, x * frequency, z * frequency);
        norm += amplitude;
        frequency *= COAST_LACUNARITY;
        amplitude *= COAST_GAIN;
    }
    sum / norm
}

/// 2D gradient noise: hashed unit gradients at the lattice corners, quintic fade,
/// bilinear blend of the corner dot products. Floor, multiply and add only.
fn gradient_noise(seed: u64, salt: u64, octave: u32, x: f64, z: f64) -> f64 {
    let (x0, z0) = (x.floor(), z.floor());
    let (fx, fz) = (x - x0, z - z0);
    let (ix, iz) = (x0 as i64, z0 as i64);
    let corner = |dx: i64, dz: i64| {
        // Corner indices fit 24 bits: wavelength fraction >= 0.05, octaves <= 8.
        let packed = ((ix + dx) as u64 & 0xff_ffff)
            | (((iz + dz) as u64 & 0xff_ffff) << 24)
            | (u64::from(octave) << 48);
        let (gx, gz) = GRADIENTS[(hash(seed, salt, 0, 0, packed) % 8) as usize];
        gx * (fx - dx as f64) + gz * (fz - dz as f64)
    };
    let (a, b) = (fade(fx), fade(fz));
    let top = corner(0, 0) + a * (corner(1, 0) - corner(0, 0));
    let bottom = corner(0, 1) + a * (corner(1, 1) - corner(0, 1));
    top + b * (bottom - top)
}

/// Quintic fade 6t^5 - 15t^4 + 10t^3.
fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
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

    #[test]
    fn rate_blend_m_outside_bounds_is_rejected() {
        for bad in [499.0, 50_001.0, f32::NAN] {
            assert_eq!(
                invalid_field(&with(|p| p.rate_blend_m = bad)),
                "crust.rate_blend_m"
            );
        }
        assert_eq!(CrustParams::default().validate(), Ok(()));
    }

    #[test]
    fn coast_parameters_outside_bounds_are_rejected() {
        for bad in [-0.1, 3.1, f32::NAN] {
            assert_eq!(
                invalid_field(&with(|p| p.coast_noise = bad)),
                "crust.coast_noise"
            );
        }
        assert_eq!(
            invalid_field(&with(|p| p.coast_warp_frac = 0.31)),
            "crust.coast_warp_frac"
        );
        assert_eq!(
            invalid_field(&with(|p| p.coast_wavelength_frac = 0.04)),
            "crust.coast_wavelength_frac"
        );
        for bad in [0, 9] {
            assert_eq!(
                invalid_field(&with(|p| p.coast_octaves = bad)),
                "crust.coast_octaves"
            );
        }
        assert_eq!(CrustParams::default().validate(), Ok(()));
    }

    /// ENG-06/D-09 construction proof (T-01-32): every edge-band sample is abyss
    /// at the defaults and at the extreme validated coast parameters.
    #[test]
    fn edge_band_is_abyss_by_construction() {
        let extreme = with(|p| {
            p.coast_noise = 3.0;
            p.coast_warp_frac = 0.3;
            p.coast_wavelength_frac = 0.05;
            p.edge_margin_frac = 0.05;
        });
        for p in [CrustParams::default(), extreme] {
            assert_eq!(p.validate(), Ok(()));
            let margin = f64::from(p.edge_margin_frac);
            for side_m in [81_920.0, 327_680.0] {
                for shape_seed in 1..=8 {
                    let shapes = ellipses(shape_seed, p.shape_count);
                    for i in 0..64 * 64 {
                        let u = (f64::from(i % 64) + 0.5) / 64.0;
                        let v = (f64::from(i / 64) + 0.5) / 64.0;
                        if u.min(1.0 - u).min(v).min(1.0 - v) >= margin {
                            continue;
                        }
                        let h = profile(footprint_s(&shapes, &p, shape_seed, side_m, u, v), &p);
                        assert!(
                            h <= f64::from(p.abyss_depth_m) + 0.01,
                            "side {side_m} m, shape seed {shape_seed}, ({u}, {v}): {h} m"
                        );
                    }
                }
            }
        }
    }

    fn plate(x: f64, z: f64) -> Plate {
        Plate {
            x,
            z,
            vx: 0.0,
            vz: 0.0,
        }
    }

    fn near(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn segment_dist_beyond_an_end_is_the_endpoint_distance() {
        let e = Edge {
            ax: 0.0,
            az: 0.0,
            bx: 10.0,
            bz: 0.0,
            closing: 0.0,
            class: TRANSFORM,
        };
        assert_eq!(segment_dist(&e, 13.0, 4.0), 5.0);
        assert_eq!(segment_dist(&e, 5.0, -3.0), 3.0);
        assert_eq!(segment_dist(&e, -6.0, 8.0), 10.0);
    }

    #[test]
    fn two_seeds_share_one_edge_across_the_domain() {
        let plates = [plate(25.0, 50.0), plate(75.0, 50.0)];
        let e = edges(&plates, 100.0, 100.0, &CrustParams::default());
        assert_eq!(e.len(), 1);
        let (a, b) = ((e[0].ax, e[0].az), (e[0].bx, e[0].bz));
        let (top, bottom) = ((50.0, 0.0), (50.0, 100.0));
        assert!(
            (near(a, top) && near(b, bottom)) || (near(a, bottom) && near(b, top)),
            "{a:?} - {b:?}"
        );
    }

    #[test]
    fn three_seeds_meet_at_their_circumcentre() {
        let plates = [plate(20.0, 20.0), plate(80.0, 20.0), plate(50.0, 80.0)];
        let e = edges(&plates, 100.0, 100.0, &CrustParams::default());
        assert_eq!(e.len(), 3);
        let centre = (50.0, 42.5);
        for s in &e {
            assert!(
                near((s.ax, s.az), centre) || near((s.bx, s.bz), centre),
                "({}, {}) - ({}, {})",
                s.ax,
                s.az,
                s.bx,
                s.bz
            );
        }
    }
}
