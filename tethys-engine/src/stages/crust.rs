//! Crust stage (D-10, D-12, D-15, D-23, ENG-03): surface elevation from the
//! tectonic history's crust, in metres relative to the sea-level datum.
//!
//! One continuous isostatic field: continental crust floats by Airy isostasy on
//! its history thickness; oceanic crust sits at the continuous Parsons-Sclater
//! depth for its age, mapped to an equivalent thickness so both crust types share
//! one field with no continent-ocean seam (RESEARCH Pattern 5, Pitfall 13).
//! Below sea level water replaces air above the column. Within `edge_fade_m` of
//! the domain border the field fades to the one abyssal depth `ABYSS_DEPTH_M`
//! (D-15). Before water loading, a flexural correction computed on a coarse grid
//! (`flexure`, D-14) flanks thickened continental crust with moats (foreland
//! basins) and forebulges; only the continental thickening flexes, since ocean
//! depth is thermally compensated. Band-limited coast roughness perturbs
//! elevation near sea level only
//! (D-23); it never moves a distance or decides where land is (ENG-07), using the
//! shared `crate::noise` (D-12). Active subduction trenches deepen the oceanic
//! share of the column (D-05). Every enclosed below-sea patch is then either
//! tagged with a cause in `low_cause` (rift, foreland basin, thin crust) or
//! raised just above sea level (D-09), and the open sea below each coast is
//! filled by sediment to a shelf and a continuous slope (D-10).

mod flexure;

use serde::{Deserialize, Serialize};

use crate::continent::ContinentSpec;
use crate::grid::{downsample_mean, upsample_bspline};
use crate::mapfile::{DType, Layer, LayerData};
use crate::noise::{fbm, smoothstep};
use crate::params::{ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx};
use crate::stages::tectonics::EDGE_BAND_SIDE_FRAC;
use crate::stages::tectonics::rules::distance_transform;

const SALT_COAST: u64 = 0x434f_4153; // "COAS"

/// Per-octave amplitude and frequency factors of the coast roughness.
const COAST_GAIN: f64 = 0.6;
const COAST_LACUNARITY: f64 = 2.0;

/// Crust, mantle and sea-water densities in kg/m3 (findings section 3).
pub const RHO_C: f64 = 2800.0;
pub const RHO_M: f64 = 3300.0;
pub const RHO_W: f64 = 1030.0;
/// Airy factor: metres of elevation per metre of extra crust above water.
const AIRY: f64 = (RHO_M - RHO_C) / RHO_M;
/// Water-loading factor applied to the negative (below-sea) part of elevation.
const WATER: f64 = RHO_M / (RHO_M - RHO_W);
/// Reference thickness of oceanic crust, old and new (findings section 3).
pub const OCEANIC_REF_M: f64 = 7000.0;
/// The single abyssal depth every domain border fades to (D-15).
pub const ABYSS_DEPTH_M: f64 = 5500.0;
/// The finest coast-roughness wavelength is at least this many cells (RESEARCH
/// Pattern 7(a)); the octave count is capped at run time to keep it.
pub const COAST_MIN_WAVELENGTH_CELLS: f64 = 4.0;
/// Upper bound on `coast_roughness_m`: the D-09 coastal-step budget. The
/// roughness term never exceeds `coast_roughness_m` in magnitude, so it adds at
/// most 2 x 75 = 150 m to any 4-adjacent step, which leaves a 250 m structural
/// share inside the provisional 400 m limit. Raising the cap means re-deriving
/// that limit (plan 06 step 6).
pub const COAST_ROUGHNESS_MAX_M: f32 = 75.0;

/// `tectonics/crust_type` code for continental crust.
const CONTINENTAL: u8 = 2;
/// Half-width of the box over which the crust type is averaged into a
/// continental share: one coarse tectonics cell (`tectonics.coarse_cell_m`
/// default), the size of the nearest-upsampling staircase in `crust_type`.
const TYPE_BLEND_M: f64 = 4000.0;

/// `tectonics/orogeny_type` code of a rift.
const OROGENY_RIFT: u8 = 3;
/// Deepest water of an enclosed basin: an active rift lake (Tanganyika and
/// Baikal are over a kilometre deep, most rift lakes far less), and a basin
/// whose sediment has had `BASIN_FILL_MYR` several times over (old failed
/// rifts are lowlands and shallow seas, not holes; findings section 2).
const LAKE_YOUNG_M: f64 = 400.0;
const LAKE_OLD_M: f64 = 40.0;
/// E-folding time of a rift basin's water depth as sediment fills it.
const BASIN_FILL_MYR: f64 = 60.0;
/// Structural depth over which a basin floor reaches its deepest water.
const BASIN_SHAPE_M: f64 = 800.0;
/// Height of the rim of a filled, unexplained basin above its lowest point.
const FILLED_PLAIN_M: f64 = 30.0;
/// `tectonics/boundary_type` code of a convergent boundary.
const BOUNDARY_CONVERGENT: u8 = 1;

const SALT_SWELL: u64 = 0x5357_454c; // "SWEL"
/// Upper bound on `swell_m`. The swell fades out over `SWELL_FADE_OVER_M` of
/// elevation, where a smoothstep falls at most 1.5 / `SWELL_FADE_OVER_M` per
/// metre; 600 x 1.5 / 1000 is 0.9, below 1, so higher ground stays higher.
pub const SWELL_MAX_M: f32 = 600.0;
/// A lowland is this fraction of `swell_m` below the level interior.
const SWELL_BASIN_FRAC: f64 = 0.2;
/// The swell is zero at the shore and full this far inland, so it never moves
/// a coast and adds at most 600 x 1.5 / 30000, 12 m per 400 m cell, to a
/// coastal slope (ramping it over elevation instead steepened coasts fourfold).
const SWELL_SHORE_M: f64 = 30_000.0;
/// The swell fades from `SWELL_FADE_FROM_M` to nothing `SWELL_FADE_OVER_M`
/// higher (1400 m): it shapes the interior and adds nothing to a belt, so the
/// high ground of criterion 5 (1500 m) still comes only from thickened crust.
const SWELL_FADE_FROM_M: f64 = 400.0;
const SWELL_FADE_OVER_M: f64 = 1000.0;
/// The swell wavelength is at most this fraction of the domain side, so a small
/// continent still has an upland and a lowland.
const SWELL_SIDE_FRAC: f64 = 0.3;
const SWELL_OCTAVES: u32 = 3;

const SALT_SHELF: u64 = 0x5348_454c; // "SHEL"
/// Shelf width at an active margin as a fraction of `shelf_width_m` (findings
/// section 2: active margins have narrow shelves, passive margins wide ones).
const ACTIVE_SHELF_FRAC: f64 = 0.2;
/// The shelf reaches its passive width this far from a convergent boundary.
const ACTIVE_MARGIN_REACH_M: f64 = 100_000.0;
/// Largest relative change of the shelf width along the coast, and the
/// wavelength of that change.
const SHELF_VARIATION: f64 = 0.35;
const SHELF_WAVELENGTH_M: f64 = 120_000.0;

/// `low_cause` codes of an enclosed below-sea patch, lowest priority first.
const LOW_CAUSE_THIN_CRUST: u8 = 1;
const LOW_CAUSE_FORELAND: u8 = 2;
const LOW_CAUSE_RIFT: u8 = 3;
/// A cell whose flexural correction is below minus this lies in a foreland
/// moat (`low_cause` foreland basin).
pub const FORELAND_MIN_M: f32 = 50.0;

/// Largest padded side of the flexure transform (D-20; bounds FFT work and
/// memory, threat T-01.2-13).
pub const MAX_FFT_SIZE: usize = 1024;
/// `edge_fade_m` may be at most this fraction of the domain side (D-20).
const MAX_EDGE_FADE_FRAC: f64 = 0.2;

const OUTPUTS: &[LayerSpec] = &[
    LayerSpec {
        name: "elevation",
        units: "m",
        meaning: "surface elevation from crust (isostasy, flexure, seafloor age, trenches, \
                  shelf and slope, edge fade, coast roughness) relative to the sea-level datum",
        valid: (-11_000.0, 9000.0),
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "low_cause",
        units: "code: 0 none, 1 thin crust, 2 foreland basin, 3 rift",
        meaning: "cause of an enclosed below-sea patch: the highest-priority cause (rift, \
                  foreland basin, thin crust) held by a majority of its cells",
        valid: (0.0, 3.0),
        dtype: DType::U8,
        signed: false,
    },
];

pub struct Crust;

/// Isostasy, edge-fade and coast-roughness parameters. Lengths are real metres
/// (D-17).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CrustParams {
    /// Crust thickness that floats exactly at sea level; normal 35 km continental
    /// crust then sits at about +250 m.
    pub reference_thickness_m: f32,
    /// Band along the domain border over which elevation fades to the abyss
    /// (D-15). A small domain uses a narrower band (`edge_fade_m_for`).
    pub edge_fade_m: f32,
    /// Largest coast-roughness excursion (at most `COAST_ROUGHNESS_MAX_M`).
    pub coast_roughness_m: f32,
    /// Wavelength of the coarsest coast-roughness octave.
    pub coast_wavelength_m: f32,
    /// Octaves of coast roughness, before the finest-wavelength cap.
    pub coast_octaves: u32,
    /// Roughness tapers to zero this far above or below sea level.
    pub coast_band_m: f32,
    /// Continental crust thinner than this explains an enclosed below-sea patch.
    pub thin_crust_m: f32,
    /// Effective elastic thickness of the lithosphere for flexure (RESEARCH A4).
    pub te_m: f32,
    /// Cell size of the coarse grid flexure runs on (D-14).
    pub flexure_cell_m: f32,
    /// Lower-crustal flow length: thickening narrower than about this is
    /// compensated locally (Airy) by flow in the lower crust; broader
    /// thickening flexes the plate (a Gaussian of this standard deviation).
    pub flow_length_m: f32,
    /// Depth of the sediment shelf below sea level (negative; findings
    /// section 3: shelf break about 140 m).
    pub shelf_depth_m: f32,
    /// Width of the shelf from the coast at a passive margin. Near a convergent
    /// boundary it narrows to `ACTIVE_SHELF_FRAC` of this, and it varies by
    /// `SHELF_VARIATION` along the coast (`shelf_width_at`).
    pub shelf_width_m: f32,
    /// Angle of the sediment slope from the coast down to the shelf and from
    /// the shelf edge down to the structural seafloor (findings: about 3 degrees).
    pub slope_deg: f32,
    /// Height of the largest interior swell: mantle-supported (dynamic)
    /// topography that lifts parts of the continental interior into uplands and
    /// leaves others as lowlands (`swell_at`). 0 gives a level interior.
    pub swell_m: f32,
    /// Wavelength of the interior swells (at most `SWELL_SIDE_FRAC` of the
    /// domain side).
    pub swell_wavelength_m: f32,
}

impl Default for CrustParams {
    fn default() -> Self {
        Self {
            reference_thickness_m: 33_350.0,
            edge_fade_m: 40_000.0,
            coast_roughness_m: 60.0,
            coast_wavelength_m: 24_000.0,
            coast_octaves: 4,
            coast_band_m: 300.0,
            thin_crust_m: 28_000.0,
            // Compressed with the tectonic widths (`TectonicsParams`): belts
            // are about a quarter of real width, so the plate is softer and
            // the lower crust flows over a shorter length.
            // The flow length sets how far the flexural filter stiffens
            // belt-scale thickening: shorter digs deeper moats and lifts peaks
            // above Airy. 1024 blocks hold 6.7 km at 7 m per block (D-18).
            te_m: 6000.0,
            flexure_cell_m: 4000.0,
            flow_length_m: 40_000.0,
            shelf_depth_m: -140.0,
            shelf_width_m: 30_000.0,
            slope_deg: 3.0,
            swell_m: 600.0,
            swell_wavelength_m: 150_000.0,
        }
    }
}

impl CrustParams {
    /// Range checks naming `crust.{field}` (bounded inputs, RESEARCH Pitfall 12).
    /// NaN fails every range check.
    fn validate(&self) -> Result<(), ParamError> {
        let ranges: [(&str, f32, f32, f32); 14] = [
            (
                "reference_thickness_m",
                self.reference_thickness_m,
                20_000.0,
                45_000.0,
            ),
            ("edge_fade_m", self.edge_fade_m, 1000.0, 200_000.0),
            (
                "coast_roughness_m",
                self.coast_roughness_m,
                0.0,
                COAST_ROUGHNESS_MAX_M,
            ),
            // The floor keeps lattice corners below 2^24 at every octave.
            (
                "coast_wavelength_m",
                self.coast_wavelength_m,
                2000.0,
                100_000.0,
            ),
            ("coast_band_m", self.coast_band_m, 50.0, 2000.0),
            ("thin_crust_m", self.thin_crust_m, 15_000.0, 35_000.0),
            ("te_m", self.te_m, 5000.0, 80_000.0),
            ("flexure_cell_m", self.flexure_cell_m, 2000.0, 8000.0),
            ("flow_length_m", self.flow_length_m, 20_000.0, 400_000.0),
            ("shelf_depth_m", self.shelf_depth_m, -300.0, -50.0),
            ("shelf_width_m", self.shelf_width_m, 0.0, 100_000.0),
            ("slope_deg", self.slope_deg, 0.5, 10.0),
            // Above `SWELL_MAX_M` the swelled elevation would no longer rise
            // with the elevation under it (`swell_at`).
            ("swell_m", self.swell_m, 0.0, SWELL_MAX_M),
            (
                "swell_wavelength_m",
                self.swell_wavelength_m,
                20_000.0,
                1_000_000.0,
            ),
        ];
        for (field, value, lo, hi) in ranges {
            if !(lo..=hi).contains(&value) {
                return Err(crust_error(field, &format!("must be in {lo}..={hi}")));
            }
        }
        // Bounds per-cell noise work at 8 evaluations.
        if !(1..=8).contains(&self.coast_octaves) {
            return Err(crust_error("coast_octaves", "must be in 1..=8"));
        }
        Ok(())
    }
}

/// Width in metres of the band along the border of a `side_m` domain over which
/// elevation fades to the abyss: `edge_fade_m`, or `EDGE_BAND_SIDE_FRAC` of the
/// side if that is less, the same rule as the tectonic edge band it lies in.
pub fn edge_fade_m_for(side_m: f64, p: &CrustParams) -> f64 {
    f64::from(p.edge_fade_m).min(EDGE_BAND_SIDE_FRAC * side_m)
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
        12
    }

    fn inputs(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("tectonics", "crust_type"),
            ("tectonics", "thickness"),
            ("tectonics", "crust_age"),
            ("tectonics", "orogeny_type"),
            ("tectonics", "trench_depth"),
            ("tectonics", "boundary_type"),
            ("tectonics", "orogeny_age"),
        ]
    }

    fn outputs(&self) -> &'static [LayerSpec] {
        OUTPUTS
    }

    fn resolve_params(&self, section: Option<&serde_json::Value>) -> Result<Vec<u8>, ParamError> {
        let (params, bytes): (CrustParams, Vec<u8>) = resolve_section(section, "crust")?;
        params.validate()?;
        Ok(bytes)
    }

    fn check_spec(&self, spec: &ContinentSpec, params_json: &[u8]) -> Result<(), ParamError> {
        let p: CrustParams = serde_json::from_slice(params_json).map_err(|e| ParamError {
            field: "crust".to_owned(),
            message: format!("bad resolved parameters: {e}"),
        })?;
        let side_m = f64::from(spec.width_cells) * spec.metres_per_cell;
        let fade_limit = MAX_EDGE_FADE_FRAC * side_m;
        if f64::from(p.edge_fade_m) > fade_limit {
            return Err(crust_error(
                "edge_fade_m",
                &format!(
                    "must be at most {fade_limit} m (0.2 x the {side_m} m domain side) \
                     for this continent"
                ),
            ));
        }
        let size = flexure_fft_size(side_m, &p);
        if size > MAX_FFT_SIZE {
            return Err(crust_error(
                "flexure_cell_m",
                &format!(
                    "gives a padded flexure transform of {size} cells across the {side_m} m \
                     domain side at te_m {}; must be at most {MAX_FFT_SIZE}",
                    p.te_m
                ),
            ));
        }
        Ok(())
    }

    fn run(
        &self,
        ctx: &StageCtx,
        inputs: &Inputs,
        params_json: &[u8],
    ) -> Result<Vec<Layer>, EngineError> {
        let p: CrustParams =
            serde_json::from_slice(params_json).map_err(|e| EngineError::Stage {
                stage: "crust",
                message: format!("bad resolved parameters: {e}"),
            })?;
        let crust_type = inputs.u8("tectonics", "crust_type");
        let thickness = inputs.f32("tectonics", "thickness");
        let age = inputs.f32("tectonics", "crust_age");
        let orogeny = inputs.u8("tectonics", "orogeny_type");
        let trench = inputs.f32("tectonics", "trench_depth");
        let spec = ctx.spec;
        let (w, h) = (spec.width_cells as usize, spec.height_cells as usize);
        let mpc = spec.metres_per_cell;
        let sea = f64::from(spec.sea_level_m);
        let octaves = coast_octaves(&p, mpc);
        let fade_m = edge_fade_m_for(f64::from(spec.width_cells) * mpc, &p);
        let mask: Vec<bool> = crust_type.iter().map(|&t| t == CONTINENTAL).collect();
        let radius = (TYPE_BLEND_M / mpc).round() as usize;
        let continental = box_mean(&mask, w, h, radius);
        debug_assert_eq!(w, h, "continents are square");
        let delta_h: Vec<f64> = (0..w * h)
            .map(|i| {
                thickness_anomaly_m(
                    continental[i],
                    f64::from(thickness[i]),
                    f64::from(age[i]),
                    &p,
                )
            })
            .collect();
        let reference = f64::from(p.reference_thickness_m);
        let load: Vec<f32> = (0..w * h)
            .map(|i| (continental[i] * (f64::from(thickness[i]) - reference).max(0.0)) as f32)
            .collect();
        let correction = flexural_correction_m(&load, w, w as f64 * mpc, &p);

        // Weight of the edge fade at cell i (D-15).
        let fade_at = |i: usize| {
            let (xc, zc) = ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
            let d_edge = xc.min(w as f64 - xc).min(zc).min(h as f64 - zc) * mpc;
            smoothstep(1.0 - d_edge / fade_m)
        };

        let swell_wavelength =
            f64::from(p.swell_wavelength_m).min(SWELL_SIDE_FRAC * w as f64 * mpc);
        // Structural elevation: isostasy, flexure and trenches.
        let structural: Vec<f64> = (0..w * h)
            .map(|i| {
                let e = water_loaded(AIRY * delta_h[i] + f64::from(correction[i]));
                // D-05: the trench deepens the oceanic share of the column; the
                // tectonics trench tapers to zero, so there is no step.
                e - f64::from(trench[i]) * (1.0 - continental[i])
            })
            .collect();
        // Distance of every land cell from the nearest water, open or enclosed.
        let water: Vec<bool> = structural.iter().map(|&e| e <= 0.0).collect();
        let shore = distance_transform(&water, w);
        let mut elevation = Vec::with_capacity(w * h);
        for i in 0..w * h {
            let (xc, zc) = ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
            let mut e = structural[i];
            e += swell_at(
                spec.shape_seed,
                &p,
                swell_wavelength,
                (xc * mpc, zc * mpc),
                shore[i] * mpc,
                e,
            );
            e += coast_roughness_m(spec.shape_seed, &p, octaves, xc * mpc, zc * mpc, e);
            e += (-ABYSS_DEPTH_M - e) * fade_at(i);
            elevation.push((sea + e) as f32);
        }
        let rift: Vec<bool> = orogeny.iter().map(|&o| o == OROGENY_RIFT).collect();
        let foreland: Vec<bool> = correction.iter().map(|&c| c < -FORELAND_MIN_M).collect();
        let thin: Vec<bool> = mask
            .iter()
            .zip(thickness)
            .map(|(&continental, &t)| continental && t < p.thin_crust_m)
            .collect();
        let causes: [(&[bool], u8); 3] = [
            (&rift, LOW_CAUSE_RIFT),
            (&foreland, LOW_CAUSE_FORELAND),
            (&thin, LOW_CAUSE_THIN_CRUST),
        ];
        let (low_cause, open_sea) = explain_enclosed_water(
            &mut elevation,
            &causes,
            inputs.f32("tectonics", "orogeny_age"),
            w,
            h,
            spec.sea_level_m,
        );
        let convergent: Vec<bool> = inputs
            .u8("tectonics", "boundary_type")
            .iter()
            .map(|&b| b == BOUNDARY_CONVERGENT)
            .collect();
        let active_dist = distance_transform(&convergent, w);
        let shelf_width = |i: usize| {
            let (x_m, z_m) = (((i % w) as f64 + 0.5) * mpc, ((i / w) as f64 + 0.5) * mpc);
            shelf_width_at(spec.shape_seed, &p, active_dist[i] * mpc, x_m, z_m)
        };
        fill_margins(
            &mut elevation,
            &open_sea,
            w,
            mpc,
            &p,
            spec.sea_level_m,
            fade_at,
            shelf_width,
        );
        Ok(vec![
            Layer {
                name: "elevation".to_owned(),
                data: LayerData::F32(elevation),
            },
            Layer {
                name: "low_cause".to_owned(),
                data: LayerData::U8(low_cause),
            },
        ])
    }
}

/// Explains or removes every enclosed below-sea patch (D-09 "explained or
/// absent", RESEARCH Open Question 2): a 4-connected component of cells below
/// `sea` that does not touch the domain edge. `causes` lists (cells holding a
/// cause, its code) in priority order; every cell of the patch gets the code of
/// the first cause held by at least half of its cells and keeps shallow water
/// over a sediment floor, or is filled to a low plain above `sea` when none is
/// (`age_myr` is `tectonics/orogeny_age`). Edge components are open sea and keep code 0. Components
/// are found in row-major order by an iterative flood with an explicit stack
/// (no recursion). Returns the `low_cause` code per cell and the open-sea mask.
fn explain_enclosed_water(
    elevation: &mut [f32],
    causes: &[(&[bool], u8)],
    age_myr: &[f32],
    w: usize,
    h: usize,
    sea: f32,
) -> (Vec<u8>, Vec<bool>) {
    let mut low_cause = vec![0u8; elevation.len()];
    let mut open_sea = vec![false; elevation.len()];
    let mut seen = vec![false; elevation.len()];
    let (mut stack, mut cells) = (Vec::new(), Vec::new());
    for start in 0..elevation.len() {
        if seen[start] || elevation[start] >= sea {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        cells.clear();
        let mut touches_edge = false;
        while let Some(i) = stack.pop() {
            cells.push(i);
            let (x, z) = (i % w, i / w);
            touches_edge |= x == 0 || z == 0 || x + 1 == w || z + 1 == h;
            let neighbours = [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (z > 0).then(|| i - w),
                (z + 1 < h).then(|| i + w),
            ];
            for j in neighbours.into_iter().flatten() {
                if !seen[j] && elevation[j] < sea {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        if touches_edge {
            for &i in &cells {
                open_sea[i] = true;
            }
            continue;
        }
        let cause = causes
            .iter()
            .find(|(holds, _)| 2 * cells.iter().filter(|&&i| holds[i]).count() >= cells.len());
        // Sediment fills an enclosed basin: its water is at most `lake` metres
        // deep. A rift basin starts at `LAKE_YOUNG_M` and fills toward
        // `LAKE_OLD_M` with the mean age of its rift cells; other basins are
        // old. The structural depth only shapes the floor.
        let lake = match cause {
            Some(&(holds, LOW_CAUSE_RIFT)) => {
                let rift: Vec<f64> = cells
                    .iter()
                    .filter(|&&i| holds[i])
                    .map(|&i| f64::from(age_myr[i]))
                    .collect();
                let age = rift.iter().sum::<f64>() / rift.len() as f64;
                LAKE_OLD_M + (LAKE_YOUNG_M - LAKE_OLD_M) * libm::exp(-age / BASIN_FILL_MYR)
            }
            _ => LAKE_OLD_M,
        };
        for &i in &cells {
            let depth = f64::from(sea) - f64::from(elevation[i]);
            let floor = 1.0 - libm::exp(-depth / BASIN_SHAPE_M);
            match cause {
                Some(&(_, code)) => {
                    low_cause[i] = code;
                    elevation[i] = (f64::from(sea) - lake * floor) as f32;
                }
                // Filled to a plain just above sea level, lowest where the
                // basin was deepest.
                None => {
                    elevation[i] = (f64::from(sea) + 1.0 + FILLED_PLAIN_M * (1.0 - floor)) as f32
                }
            }
        }
    }
    (low_cause, open_sea)
}

/// Sediment shelf and slope (D-10): every open-sea cell is raised to the margin
/// profile at its exact distance from the nearest land cell (never lowered, and
/// never to sea level), with the profile faded toward the abyss like the field
/// (`fade_at`), so the domain border stays deep. `shelf_width` gives the shelf
/// width in metres at a cell. Fills only raise below-sea cells, so land,
/// coastlines and enclosed patches are unchanged.
#[expect(
    clippy::too_many_arguments,
    reason = "the field, its grid, the profile parameters and two per-cell closures are independent"
)]
fn fill_margins(
    elevation: &mut [f32],
    open_sea: &[bool],
    w: usize,
    metres_per_cell: f64,
    p: &CrustParams,
    sea: f32,
    fade_at: impl Fn(usize) -> f64,
    shelf_width: impl Fn(usize) -> f64,
) {
    let land: Vec<bool> = elevation.iter().map(|&v| v >= sea).collect();
    let dist = distance_transform(&land, w);
    for (i, v) in elevation.iter_mut().enumerate() {
        if !open_sea[i] {
            continue;
        }
        let s = margin_profile_m(dist[i] * metres_per_cell, shelf_width(i), p);
        let faded = s + (-ABYSS_DEPTH_M - s) * fade_at(i);
        let fill = (f64::from(sea) + faded) as f32;
        if fill > *v {
            *v = fill;
        }
    }
}

/// Shelf width in metres at (`x_m`, `z_m`), `active_m` metres from the nearest
/// convergent boundary: `ACTIVE_SHELF_FRAC` of `shelf_width_m` at the boundary,
/// all of it from `ACTIVE_MARGIN_REACH_M` on, times a smooth variation of up to
/// `SHELF_VARIATION` along the coast, so the shelf is not a constant-width
/// buffer around the land.
fn shelf_width_at(seed: u64, p: &CrustParams, active_m: f64, x_m: f64, z_m: f64) -> f64 {
    let passive = smoothstep(active_m / ACTIVE_MARGIN_REACH_M);
    let scale = 1.0 / SHELF_WAVELENGTH_M;
    let n = fbm(
        seed,
        SALT_SHELF,
        (0, 0),
        2,
        COAST_LACUNARITY,
        COAST_GAIN,
        x_m * scale,
        z_m * scale,
    );
    f64::from(p.shelf_width_m)
        * (ACTIVE_SHELF_FRAC + (1.0 - ACTIVE_SHELF_FRAC) * passive)
        * (1.0 + SHELF_VARIATION * n)
}

/// Sediment margin profile in metres relative to sea level at `d_m` metres from
/// the coast for a shelf `width_m` wide: down at `slope_deg` to `shelf_depth_m`,
/// flat out to `width_m`, then down at `slope_deg` again. Continuous in `d_m`,
/// never steeper than `slope_deg` across the margin, and negative for any
/// `d_m` > 0 (no land is made).
fn margin_profile_m(d_m: f64, width_m: f64, p: &CrustParams) -> f64 {
    let tan = libm::tan(f64::from(p.slope_deg).to_radians());
    let shelf = -f64::from(p.shelf_depth_m);
    let beyond = (d_m - width_m).max(0.0);
    -((tan * d_m).min(shelf) + tan * beyond)
}

/// Continuous Parsons-Sclater seafloor depth below sea level, metres positive
/// down: the minimum of the two branches, so there is no step where they meet
/// (RESEARCH Pitfall 5). Negative ages count as zero.
pub fn seafloor_depth_m(age_myr: f64) -> f64 {
    let t = age_myr.max(0.0);
    let young = 2500.0 + 350.0 * t.sqrt();
    let old = 6400.0 - 3200.0 * libm::exp(-t / 62.8);
    young.min(old)
}

/// Isostatic thickness anomaly in metres of one crust column: its isostatic
/// thickness minus `reference_thickness_m`, so `AIRY` times it is the Airy
/// elevation above air.
///
/// Continental columns float on their thickness. Oceanic columns use the
/// thickness whose water-loaded Airy elevation equals the seafloor depth for
/// their age, plus any thickening above `OCEANIC_REF_M` (island arcs still rise).
/// `continental` is the continental share of the column in [0, 1]: blending the
/// two thickness rules by a continuous share, rather than switching on the
/// nearest-upsampled crust type, keeps the field free of a step where the types
/// meet (RESEARCH Pitfall 13).
fn thickness_anomaly_m(continental: f64, thickness_m: f64, age_myr: f64, p: &CrustParams) -> f64 {
    let reference = f64::from(p.reference_thickness_m);
    let oceanic_offset = reference - seafloor_depth_m(age_myr) / (AIRY * WATER) - OCEANIC_REF_M;
    thickness_m + (1.0 - continental) * oceanic_offset - reference
}

/// Water instead of air above a column below sea level: the negative part of
/// an air-loaded elevation scales by `WATER`. Continuous at 0 (a slope kink, no
/// step).
fn water_loaded(e: f64) -> f64 {
    if e < 0.0 { e * WATER } else { e }
}

/// Flexural correction in metres per full cell (D-10, D-14) for a w x w
/// continental thickening `load` (metres of crust above the reference): the
/// load is averaged onto a coarse grid of about `flexure_cell_m` cells across
/// the `side_m` domain, filtered by `flexure::flexural_elevation`, and its
/// difference from the coarse Airy elevation is upsampled with the shared
/// B-spline. Adding it to the full-resolution Airy elevation keeps
/// full-resolution detail and replaces only the coarse response. Oceanic depth
/// is thermally compensated and normal crust floats by Airy, so neither is a
/// flexural load.
fn flexural_correction_m(load: &[f32], w: usize, side_m: f64, p: &CrustParams) -> Vec<f32> {
    let n = flexure_cells(side_m, p);
    let cell_m = side_m / n as f64;
    let coarse = downsample_mean(load, w, n);
    let flexed = flexure::flexural_elevation(
        &coarse,
        n,
        cell_m,
        f64::from(p.te_m),
        f64::from(p.flow_length_m),
    );
    let correction: Vec<f64> = flexed
        .iter()
        .zip(&coarse)
        .map(|(&e, &dh)| e - AIRY * dh)
        .collect();
    upsample_bspline(&correction, n, w)
}

/// Coarse flexure cells across a `side_m` domain: `ceil(side_m / flexure_cell_m)`.
fn flexure_cells(side_m: f64, p: &CrustParams) -> usize {
    (side_m / f64::from(p.flexure_cell_m)).ceil() as usize
}

/// Padded side of the flexure transform across a `side_m` domain.
fn flexure_fft_size(side_m: f64, p: &CrustParams) -> usize {
    let n = flexure_cells(side_m, p);
    flexure::padded_size(n, side_m / n as f64, f64::from(p.te_m))
}

/// Mean of `mask` over the (2 `radius` + 1)^2 box around each cell, clipped at
/// the domain border. Exact integer counts, then one division per cell.
fn box_mean(mask: &[bool], w: usize, h: usize, radius: usize) -> Vec<f64> {
    let window = |i: usize, n: usize| (i.saturating_sub(radius), (i + radius + 1).min(n));
    let mut rows = vec![0u32; w * h];
    for z in 0..h {
        let mut prefix = vec![0u32; w + 1];
        for x in 0..w {
            prefix[x + 1] = prefix[x] + u32::from(mask[z * w + x]);
        }
        for x in 0..w {
            let (lo, hi) = window(x, w);
            rows[z * w + x] = prefix[hi] - prefix[lo];
        }
    }
    let mut out = vec![0.0; w * h];
    for x in 0..w {
        let mut prefix = vec![0u32; h + 1];
        for z in 0..h {
            prefix[z + 1] = prefix[z] + rows[z * w + x];
        }
        let (xlo, xhi) = window(x, w);
        for z in 0..h {
            let (lo, hi) = window(z, h);
            let cells = ((xhi - xlo) * (hi - lo)) as f64;
            out[z * w + x] = f64::from(prefix[hi] - prefix[lo]) / cells;
        }
    }
    out
}

/// Coast-roughness octaves at `metres_per_cell`: at most `p.coast_octaves`, and
/// only as many as keep the finest wavelength at least
/// `COAST_MIN_WAVELENGTH_CELLS` cells (0 when even the coarsest is shorter).
fn coast_octaves(p: &CrustParams, metres_per_cell: f64) -> u32 {
    let min_wavelength = COAST_MIN_WAVELENGTH_CELLS * metres_per_cell;
    let mut wavelength = f64::from(p.coast_wavelength_m);
    let mut octaves = 0;
    while octaves < p.coast_octaves && wavelength >= min_wavelength {
        octaves += 1;
        wavelength /= COAST_LACUNARITY;
    }
    octaves
}

/// Interior swell in metres at (`x_m`, `z_m`) for land at elevation `e`:
/// long-wavelength dynamic topography (the mantle holds parts of a continental
/// interior up and lets others sag; southern Africa stands a kilometre high on
/// it). Up to `swell_m` on an upland and `SWELL_BASIN_FRAC` of it down in a
/// lowland, zero at the shore (`shore_m` metres from the nearest water) and
/// full `SWELL_SHORE_M` inland, fading out on high ground. A lowland takes at
/// most half the elevation under it, so no land goes under water. It is low and
/// smooth: it is never the reason a range or a coast exists (ENG-07).
fn swell_at(
    seed: u64,
    p: &CrustParams,
    wavelength_m: f64,
    (x_m, z_m): (f64, f64),
    shore_m: f64,
    e: f64,
) -> f64 {
    if e <= 0.0 || p.swell_m == 0.0 {
        return 0.0;
    }
    let weight = smoothstep(shore_m / SWELL_SHORE_M)
        * (1.0 - smoothstep((e - SWELL_FADE_FROM_M) / SWELL_FADE_OVER_M));
    if weight == 0.0 {
        return 0.0;
    }
    let scale = 1.0 / wavelength_m;
    let n = fbm(
        seed,
        SALT_SWELL,
        (0, 0),
        SWELL_OCTAVES,
        COAST_LACUNARITY,
        0.5,
        x_m * scale,
        z_m * scale,
    );
    // The noise rarely leaves half its range; doubled, uplands reach `swell_m`.
    let n = (2.0 * n).clamp(-1.0, 1.0);
    let shape = if n > 0.0 { n } else { SWELL_BASIN_FRAC * n };
    (f64::from(p.swell_m) * shape * weight).max(-0.5 * e)
}

/// Coast roughness at (`x_m`, `z_m`) metres for a cell at elevation `e`: at most
/// `p.coast_roughness_m` in magnitude, tapered to zero `p.coast_band_m` from sea
/// level.
fn coast_roughness_m(seed: u64, p: &CrustParams, octaves: u32, x_m: f64, z_m: f64, e: f64) -> f64 {
    if octaves == 0 || p.coast_roughness_m == 0.0 {
        return 0.0;
    }
    let taper = 1.0 - smoothstep(e.abs() / f64::from(p.coast_band_m));
    if taper == 0.0 {
        return 0.0;
    }
    let scale = 1.0 / f64::from(p.coast_wavelength_m);
    let n = fbm(
        seed,
        SALT_COAST,
        (0, 0),
        octaves,
        COAST_LACUNARITY,
        COAST_GAIN,
        x_m * scale,
        z_m * scale,
    );
    f64::from(p.coast_roughness_m) * n * taper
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

    type Tweak = fn(&mut CrustParams);

    /// Airy elevation of one column (no flexure), water-loaded below sea level.
    fn isostatic_elevation_m(
        continental: f64,
        thickness_m: f64,
        age_myr: f64,
        p: &CrustParams,
    ) -> f64 {
        water_loaded(AIRY * thickness_anomaly_m(continental, thickness_m, age_myr, p))
    }

    #[test]
    fn every_field_is_range_checked() {
        let cases: [(&str, Tweak); 28] = [
            ("reference_thickness_m", |p| {
                p.reference_thickness_m = 19_999.0
            }),
            ("reference_thickness_m", |p| {
                p.reference_thickness_m = 45_001.0
            }),
            ("edge_fade_m", |p| p.edge_fade_m = 999.0),
            ("edge_fade_m", |p| p.edge_fade_m = 200_001.0),
            ("coast_roughness_m", |p| p.coast_roughness_m = -0.01),
            ("coast_wavelength_m", |p| p.coast_wavelength_m = 1999.0),
            ("coast_wavelength_m", |p| p.coast_wavelength_m = 100_001.0),
            ("coast_octaves", |p| p.coast_octaves = 0),
            ("coast_octaves", |p| p.coast_octaves = 9),
            ("coast_band_m", |p| p.coast_band_m = 49.0),
            ("coast_band_m", |p| p.coast_band_m = 2001.0),
            ("thin_crust_m", |p| p.thin_crust_m = 14_999.0),
            ("thin_crust_m", |p| p.thin_crust_m = 35_001.0),
            ("edge_fade_m", |p| p.edge_fade_m = f32::NAN),
            ("te_m", |p| p.te_m = 4999.0),
            ("te_m", |p| p.te_m = 80_001.0),
            ("flexure_cell_m", |p| p.flexure_cell_m = 1999.0),
            ("flexure_cell_m", |p| p.flexure_cell_m = 8001.0),
            ("flow_length_m", |p| p.flow_length_m = 19_999.0),
            ("flow_length_m", |p| p.flow_length_m = 400_001.0),
            ("shelf_depth_m", |p| p.shelf_depth_m = -301.0),
            ("shelf_depth_m", |p| p.shelf_depth_m = -49.0),
            ("shelf_width_m", |p| p.shelf_width_m = 100_001.0),
            ("slope_deg", |p| p.slope_deg = 0.49),
            ("slope_deg", |p| p.slope_deg = 10.01),
            ("swell_m", |p| p.swell_m = -0.01),
            ("swell_m", |p| p.swell_m = 600.01),
            ("swell_wavelength_m", |p| p.swell_wavelength_m = 19_999.0),
        ];
        for (field, f) in cases {
            assert_eq!(invalid_field(&with(f)), format!("crust.{field}"));
        }
    }

    #[test]
    fn coast_roughness_is_capped_at_the_step_budget() {
        let at_cap = with(|p| p.coast_roughness_m = 75.0);
        assert_eq!(at_cap.validate(), Ok(()));
        let above = with(|p| p.coast_roughness_m = 75.01);
        assert_eq!(invalid_field(&above), "crust.coast_roughness_m");
    }

    #[test]
    fn seafloor_depth_has_no_jump() {
        let young = |t: f64| 2500.0 + 350.0 * t.sqrt();
        let old = |t: f64| 6400.0 - 3200.0 * libm::exp(-t / 62.8);
        let mut worst = 0.0f64;
        for i in 0..30_000 {
            let (t, next) = (f64::from(i) * 0.01, f64::from(i + 1) * 0.01);
            let change = (seafloor_depth_m(next) - seafloor_depth_m(t)).abs();
            // The min of the branches never changes faster than a branch does, so
            // there is no step where they cross (RESEARCH Pitfall 5)...
            let branch = (young(next) - young(t))
                .abs()
                .max((old(next) - old(t)).abs());
            assert!(change <= branch + 1e-9, "step of {change} m at {t} Myr");
            // ...and past the steep start of the square-root branch (350 m per
            // sqrt(Myr) changes by 35 m over the first 0.01 Myr) no 0.01 Myr
            // changes the depth by more than 1 m.
            if t >= 4.0 {
                worst = worst.max(change);
            }
        }
        assert!(worst <= 1.0, "largest depth change per 0.01 Myr: {worst} m");
        assert_eq!(seafloor_depth_m(0.0), 2500.0);
    }

    #[test]
    fn normal_continental_crust_sits_near_250_m() {
        let p = CrustParams::default();
        let e = isostatic_elevation_m(1.0, 35_000.0, 0.0, &p);
        assert!((e - 250.0).abs() <= 1.0, "35 km crust at {e} m");
    }

    #[test]
    fn elevation_is_continuous_across_sea_level() {
        let p = CrustParams::default();
        let reference = f64::from(p.reference_thickness_m);
        let above = isostatic_elevation_m(1.0, reference + 0.01, 0.0, &p);
        let below = isostatic_elevation_m(1.0, reference - 0.01, 0.0, &p);
        assert!(above > 0.0 && below < 0.0, "{below} .. {above}");
        assert!(
            above - below < 0.01,
            "step across sea level {}",
            above - below
        );
    }

    #[test]
    fn young_ocean_sits_at_ridge_depth() {
        let p = CrustParams::default();
        let e = isostatic_elevation_m(0.0, OCEANIC_REF_M, 0.0, &p);
        assert!((e + 2500.0).abs() < 1e-6, "ridge at {e} m");
    }

    #[test]
    fn box_mean_ramps_across_a_type_boundary() {
        let (w, h) = (12, 3);
        let mask: Vec<bool> = (0..w * h).map(|i| i % w >= 6).collect();
        let m = box_mean(&mask, w, h, 2);
        let row: Vec<f64> = (0..w).map(|x| m[w + x]).collect();
        assert_eq!(row[0], 0.0);
        assert_eq!(row[11], 1.0);
        assert!(
            row.windows(2)
                .all(|p| p[1] >= p[0] && p[1] - p[0] <= 0.2 + 1e-12),
            "{row:?}"
        );
    }

    #[test]
    fn crust_types_meet_without_a_step() {
        // Same thickness and age on both sides; only the type share changes, by
        // one box step per cell at 400 m cells.
        let p = CrustParams::default();
        let radius = (TYPE_BLEND_M / 400.0).round();
        let share_step = 1.0 / (2.0 * radius + 1.0);
        for (thickness, age) in [(30_000.0, 500.0), (20_000.0, 60.0), (40_000.0, 150.0)] {
            let mut worst = 0.0f64;
            let mut c = 0.0;
            while c < 1.0 {
                let next = (c + share_step).min(1.0);
                let a = isostatic_elevation_m(c, thickness, age, &p);
                let b = isostatic_elevation_m(next, thickness, age, &p);
                worst = worst.max((a - b).abs());
                c = next;
            }
            assert!(
                worst <= 200.0,
                "{thickness} m crust, {age} Myr: step {worst} m"
            );
        }
    }

    #[test]
    fn coast_roughness_stays_within_its_amplitude() {
        let p = with(|p| {
            p.coast_roughness_m = COAST_ROUGHNESS_MAX_M;
            p.coast_octaves = 8;
        });
        let cap = f64::from(COAST_ROUGHNESS_MAX_M);
        for mpc in [400.0, 640.0] {
            let octaves = coast_octaves(&p, mpc);
            assert!(octaves >= 1, "{mpc} m cells keep at least one octave");
            let finest = (1..octaves).fold(f64::from(p.coast_wavelength_m), |wl, _| {
                wl / COAST_LACUNARITY
            });
            assert!(
                finest >= COAST_MIN_WAVELENGTH_CELLS * mpc,
                "{mpc} m cells: finest wavelength {finest} m with {octaves} octaves"
            );
            for i in 0..256 * 256 {
                let (x, z) = (f64::from(i % 256) + 0.5, f64::from(i / 256) + 0.5);
                for e in [0.0, 50.0, -120.0] {
                    let r = coast_roughness_m(9, &p, octaves, x * mpc, z * mpc, e);
                    assert!(r.abs() <= cap, "{mpc} m cells: roughness {r} m at {i}");
                }
            }
        }
    }

    #[test]
    fn enclosed_patches_are_tagged_thin_crust_or_raised() {
        // 12 x 7 land at +100 m with three below-sea patches: a thin-crust
        // majority patch (cells 2..=4 of rows 2..=4, 6 of 9 thin), a patch with
        // no thin majority (cells 7..=9 of rows 2..=3, 2 of 6 thin), and a strip
        // along row 6 that touches the domain edge (open sea).
        let (w, h, sea) = (12, 7, 0.0f32);
        let mut elevation = vec![100.0f32; w * h];
        let mut thin = vec![false; w * h];
        for z in 2..=4 {
            for x in 2..=4 {
                elevation[z * w + x] = -50.0;
                thin[z * w + x] = x >= 3;
            }
        }
        for z in 2..=3 {
            for x in 7..=9 {
                elevation[z * w + x] = -80.0;
                thin[z * w + x] = x == 7;
            }
        }
        for x in 0..w {
            elevation[6 * w + x] = -3000.0;
            thin[6 * w + x] = true;
        }
        let causes: [(&[bool], u8); 1] = [(&thin, LOW_CAUSE_THIN_CRUST)];
        let ages = vec![0.0f32; w * h];
        let (low_cause, open_sea) =
            explain_enclosed_water(&mut elevation, &causes, &ages, w, h, sea);
        // A tagged basin keeps shallow water over sediment; an unexplained one
        // is filled to a low plain.
        let lake = -(LAKE_OLD_M * (1.0 - libm::exp(-50.0 / BASIN_SHAPE_M))) as f32;
        let plain =
            (1.0 + FILLED_PLAIN_M * (1.0 - (1.0 - libm::exp(-80.0 / BASIN_SHAPE_M)))) as f32;
        assert!((-LAKE_OLD_M as f32..0.0).contains(&lake), "{lake}");
        assert!(plain > sea + 1.0, "{plain}");
        for z in 0..h {
            for x in 0..w {
                let i = z * w + x;
                let tagged = (2..=4).contains(&x) && (2..=4).contains(&z);
                let raised = (7..=9).contains(&x) && (2..=3).contains(&z);
                assert_eq!(low_cause[i], u8::from(tagged), "cause at ({x},{z})");
                assert_eq!(open_sea[i], z == 6, "open sea at ({x},{z})");
                let want = match (tagged, raised, z == 6) {
                    (true, _, _) => lake,
                    (_, true, _) => plain,
                    (_, _, true) => -3000.0,
                    _ => 100.0,
                };
                assert_eq!(elevation[i], want, "elevation at ({x},{z})");
            }
        }
    }

    #[test]
    fn enclosed_patch_causes_follow_rift_foreland_thin_priority() {
        // Four enclosed one-row patches of 4 cells on 12 x 9 land. Patch rows 1,
        // 3, 5, 7; per patch the cells holding (rift, foreland, thin):
        // row 1: all three on 2 cells -> rift; row 3: foreland and thin on 2 ->
        // foreland; row 5: thin on 3, rift on 1 -> thin crust; row 7: each on 1
        // cell only -> raised.
        let (w, h, sea) = (12, 9, 0.0f32);
        let mut elevation = vec![100.0f32; w * h];
        let (mut rift, mut foreland, mut thin) =
            (vec![false; w * h], vec![false; w * h], vec![false; w * h]);
        for z in [1, 3, 5, 7] {
            for x in 2..=5 {
                elevation[z * w + x] = -30.0;
            }
        }
        for x in 2..=3 {
            rift[w + x] = true;
            foreland[w + x] = true;
            thin[w + x] = true;
            foreland[3 * w + x] = true;
            thin[3 * w + x] = true;
        }
        for x in 2..=4 {
            thin[5 * w + x] = true;
        }
        rift[5 * w + 5] = true;
        rift[7 * w + 2] = true;
        foreland[7 * w + 3] = true;
        thin[7 * w + 4] = true;
        let causes: [(&[bool], u8); 3] = [
            (&rift, LOW_CAUSE_RIFT),
            (&foreland, LOW_CAUSE_FORELAND),
            (&thin, LOW_CAUSE_THIN_CRUST),
        ];
        let ages = vec![0.0f32; w * h];
        let (low_cause, _) = explain_enclosed_water(&mut elevation, &causes, &ages, w, h, sea);
        for (z, want) in [(1, 3u8), (3, 2), (5, 1), (7, 0)] {
            for x in 2..=5 {
                assert_eq!(low_cause[z * w + x], want, "cause at ({x},{z})");
            }
        }
        assert!((2..=5).all(|x| elevation[7 * w + x] > sea));
        // A young rift (age 0) holds deeper water than a filled basin of the
        // same structural depth, and both stay below sea level.
        let (young_rift, foreland) = (elevation[w + 2], elevation[3 * w + 2]);
        assert!(
            young_rift < foreland && foreland < sea,
            "{young_rift} {foreland}"
        );
        // The same rift 300 Myr old has filled to the old depth.
        let mut old = vec![100.0f32; w * h];
        for z in [1, 3, 5, 7] {
            for x in 2..=5 {
                old[z * w + x] = -30.0;
            }
        }
        let old_ages = vec![300.0f32; w * h];
        explain_enclosed_water(&mut old, &causes, &old_ages, w, h, sea);
        assert!(
            old[w + 2] > young_rift && (old[w + 2] - foreland).abs() < 0.1,
            "{} {foreland}",
            old[w + 2]
        );
    }

    #[test]
    fn margin_profile_is_a_continuous_shelf_and_slope() {
        let p = CrustParams::default();
        let tan = libm::tan(f64::from(p.slope_deg).to_radians());
        let shelf = f64::from(p.shelf_depth_m);
        let width = f64::from(p.shelf_width_m);
        assert_eq!(margin_profile_m(0.0, width, &p), 0.0);
        // The shelf: flat at shelf_depth_m from where the inner slope reaches
        // it out to shelf_width_m.
        for d in [-shelf / tan + 1.0, 10_000.0, width] {
            assert!(
                (margin_profile_m(d, width, &p) - shelf).abs() < 1e-9,
                "{d} m"
            );
        }
        // Never steeper than the slope, always below sea level past the coast.
        let mut prev = margin_profile_m(0.0, width, &p);
        for i in 1..2000 {
            let e = margin_profile_m(f64::from(i) * 100.0, width, &p);
            assert!(e < 0.0 && e <= prev, "{e} m at {i}");
            assert!(prev - e <= tan * 100.0 + 1e-9, "step {} at {i}", prev - e);
            prev = e;
        }
    }

    #[test]
    fn padded_flexure_transform_is_pinned_at_1024() {
        // 16384 blocks at 50 m and the default te_m (flexural parameter about
        // 20.2 km): 932 + 2 x 46 cells at 879.0 m pad to 1024; 933 + 2 x 46 at
        // 878.9 m need 2048.
        let side_m = 16384.0 * 50.0;
        let at = |cell: f32| flexure_fft_size(side_m, &with(|p| p.flexure_cell_m = cell));
        assert_eq!(at(879.0), 1024);
        assert_eq!(at(878.9), 2048);
        assert_eq!(at(4000.0), 256, "default cells");
    }

    #[test]
    fn default_octaves_are_not_capped_at_default_cells() {
        let p = CrustParams::default();
        assert_eq!(coast_octaves(&p, 400.0), 4);
        assert_eq!(coast_octaves(&p, 640.0), 4);
        let fine = with(|p| p.coast_octaves = 8);
        assert_eq!(
            coast_octaves(&fine, 400.0),
            4,
            "24 km down to 3 km at 400 m cells"
        );
    }
}
