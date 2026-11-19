//! Erosion preview stage (D-08, D-24). PREVIEW ONLY: an analytical stream-power
//! erosion preview, the Steer (2021) n = 1 response-time solution that Tzathas
//! et al. (2024) build on. It shows how the continental base reads once rivers
//! cut it. It is not the Phase 3 erosion, and no stage reads it.
//!
//! The solve runs on a capped grid of at most `grid_cap` cells per side with a
//! fixed number of passes, so its cost per generate is bounded (Pitfall 9).
//! Each pass routes the current surface (priority-flood from the outlets, then
//! steepest-descent receivers, a receiver stack and drainage area) and rebuilds
//! heights from the outlets up with the response time
//! `tau = integral dl / (K A^m)`:
//! `z = z_R + U (min(tau, t) - min(tau_R, t))`, and above the knickpoint
//! (`tau > t`) the initial surface uplifted by `U t`. The change on the capped
//! grid is upsampled and added to `relief/height`, so full-resolution detail
//! survives. Every loop runs in a fixed order and every tie goes to the lower
//! cell index (ENG-04).

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::f64::consts::SQRT_2;

use serde::{Deserialize, Serialize};

use crate::grid::{downsample_mean, upsample_bspline};
use crate::mapfile::{DType, Layer, LayerData};
use crate::params::{ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx};

/// Valid range of `preview_height`; results are clamped into it.
const VALID: (f32, f32) = (-11_000.0, 12_000.0);

const OUTPUTS: &[LayerSpec] = &[LayerSpec {
    name: "preview_height",
    units: "m",
    meaning: "PREVIEW ONLY: analytical stream-power erosion preview (Steer 2021 n=1); \
              not the Phase 3 erosion; no stage reads it",
    valid: VALID,
    dtype: DType::F32,
    signed: true,
}];

/// Years per million years: `k_erod` is per year, times are in Myr.
const YEARS_PER_MYR: f64 = 1.0e6;

/// Receiver of an outlet: itself.
const NO_PARENT: u32 = u32::MAX;

pub struct ErosionPreview;

/// Preview parameters (A6: defaults to tune in the survey).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PreviewParams {
    /// Drainage-area exponent m of the stream-power law (n = 1).
    pub m: f32,
    /// Erodibility K, per year times m^(1 - 2m); `uplift/erodibility` scales it.
    pub k_erod: f32,
    /// Preview duration in Myr.
    pub time_myr: f32,
    /// Largest solve grid side in cells.
    pub grid_cap: u32,
    /// Routing-and-update passes per grid level.
    pub iterations: u32,
    /// `uplift_rate` is clamped to at least this (m/Myr) in the solve, so rifts
    /// do not make pits.
    pub u_min_m_per_myr: f32,
    /// No cell stands steeper than this above its receiver, in degrees.
    pub critical_slope_deg: f32,
}

impl Default for PreviewParams {
    fn default() -> Self {
        Self {
            m: 0.45,
            k_erod: 2.0e-5,
            time_myr: 10.0,
            grid_cap: 1024,
            iterations: 8,
            u_min_m_per_myr: 10.0,
            critical_slope_deg: 30.0,
        }
    }
}

impl PreviewParams {
    /// Range checks naming `erosion_preview.{field}`. NaN fails every range check.
    /// `grid_cap` and `iterations` bound the solver's work (T-01.2-21).
    fn validate(&self) -> Result<(), ParamError> {
        if !(0.3..=0.6).contains(&self.m) {
            return Err(preview_error("m", "must be in 0.3..=0.6"));
        }
        if !(1.0e-7..=1.0e-3).contains(&self.k_erod) {
            return Err(preview_error("k_erod", "must be in 1e-7..=1e-3"));
        }
        if !(0.1..=50.0).contains(&self.time_myr) {
            return Err(preview_error("time_myr", "must be in 0.1..=50"));
        }
        if !(128..=2048).contains(&self.grid_cap) {
            return Err(preview_error("grid_cap", "must be in 128..=2048"));
        }
        if !(1..=64).contains(&self.iterations) {
            return Err(preview_error("iterations", "must be in 1..=64"));
        }
        if !(0.0..=1000.0).contains(&self.u_min_m_per_myr) {
            return Err(preview_error("u_min_m_per_myr", "must be in 0..=1000"));
        }
        if !(10.0..=60.0).contains(&self.critical_slope_deg) {
            return Err(preview_error("critical_slope_deg", "must be in 10..=60"));
        }
        Ok(())
    }
}

fn preview_error(field: &str, message: &str) -> ParamError {
    ParamError {
        field: format!("erosion_preview.{field}"),
        message: message.to_owned(),
    }
}

impl Stage for ErosionPreview {
    fn name(&self) -> &'static str {
        "erosion_preview"
    }

    fn code_version(&self) -> u32 {
        1
    }

    fn inputs(&self) -> &'static [(&'static str, &'static str)] {
        &[
            ("relief", "height"),
            ("uplift", "uplift_rate"),
            ("uplift", "erodibility"),
        ]
    }

    fn outputs(&self) -> &'static [LayerSpec] {
        OUTPUTS
    }

    fn resolve_params(&self, section: Option<&serde_json::Value>) -> Result<Vec<u8>, ParamError> {
        let (params, bytes): (PreviewParams, Vec<u8>) =
            resolve_section(section, "erosion_preview")?;
        params.validate()?;
        Ok(bytes)
    }

    fn run(
        &self,
        ctx: &StageCtx,
        inputs: &Inputs,
        params_json: &[u8],
    ) -> Result<Vec<Layer>, EngineError> {
        let p: PreviewParams =
            serde_json::from_slice(params_json).map_err(|e| EngineError::Stage {
                stage: "erosion_preview",
                message: format!("bad resolved parameters: {e}"),
            })?;
        let height = inputs.f32("relief", "height");
        let rate = inputs.f32("uplift", "uplift_rate");
        let erodibility = inputs.f32("uplift", "erodibility");
        let spec = ctx.spec;
        let w = spec.width_cells as usize;
        let sea = spec.sea_level_m;
        let fields = Fields {
            height,
            rate,
            erodibility,
            w,
            metres_per_cell: spec.metres_per_cell,
            sea,
        };
        let Capped {
            z: solved,
            z_init,
            n,
            ..
        } = solve_capped(&fields, &p);
        let change: Vec<f64> = solved.iter().zip(&z_init).map(|(z, z0)| z - z0).collect();
        let change = upsample_bspline(&change, n, w);

        // Sea cells are outlets and keep their height exactly. Land never drops
        // below base level (sea) and never rises above its initial height plus
        // the real uplift over the preview time (the u_min floor only
        // regularises the solve); the layer range caps the rest.
        let t = p.time_myr;
        let preview: Vec<f32> = (0..w * w)
            .map(|i| {
                let h = height[i];
                if h <= sea {
                    return h;
                }
                let top = h + rate[i].max(0.0) * t;
                (h + change[i]).clamp(sea, top).min(VALID.1)
            })
            .collect();
        Ok(vec![Layer {
            name: "preview_height".to_owned(),
            data: LayerData::F32(preview),
        }])
    }
}

/// The full-resolution inputs of one preview.
struct Fields<'a> {
    height: &'a [f32],
    rate: &'a [f32],
    erodibility: &'a [f32],
    /// Side in cells (continents are square).
    w: usize,
    metres_per_cell: f64,
    sea: f32,
}

/// The preview solved on the capped grid.
struct Capped {
    /// Solved surface (m).
    z: Vec<f64>,
    /// Initial surface: `relief/height` averaged onto the capped grid.
    z_init: Vec<f64>,
    /// Side in cells.
    n: usize,
    /// Routing-and-update passes run over all levels.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the pass count is checked by the unit tests")
    )]
    passes: u32,
}

/// Averages the inputs onto a grid of at most `grid_cap` cells per side and
/// solves there.
fn solve_capped(f: &Fields, p: &PreviewParams) -> Capped {
    let n = (p.grid_cap as usize).min(f.w);
    let z_init = downsample_mean(f.height, f.w, n);
    let u_min = f64::from(p.u_min_m_per_myr);
    let uplift: Vec<f64> = downsample_mean(f.rate, f.w, n)
        .into_iter()
        .map(|u| u.max(u_min))
        .collect();
    let k_erod = f64::from(p.k_erod);
    let k: Vec<f64> = downsample_mean(f.erodibility, f.w, n)
        .into_iter()
        .map(|e| k_erod * e)
        .collect();
    let grid = Grid {
        n,
        cell_m: f.metres_per_cell * f.w as f64 / n as f64,
        sea: f64::from(f.sea),
        z_init: &z_init,
        uplift: &uplift,
        k: &k,
    };
    let law = Law {
        m: f64::from(p.m),
        time_myr: f64::from(p.time_myr),
        tan_critical: libm::tan(f64::from(p.critical_slope_deg).to_radians()),
    };
    let z = solve(&grid, &law, p.iterations);
    Capped {
        z,
        z_init,
        n,
        passes: p.iterations,
    }
}

/// One solve grid: n x n cells, row-major.
struct Grid<'a> {
    n: usize,
    cell_m: f64,
    sea: f64,
    /// Initial surface (m); also the fixed height of every outlet.
    z_init: &'a [f64],
    /// Uplift rate (m/Myr), already clamped to the floor.
    uplift: &'a [f64],
    /// Erodibility K per year.
    k: &'a [f64],
}

/// Outlets of an n x n grid: cells at or below sea level and the domain border.
fn outlets(z_init: &[f64], n: usize, sea: f64) -> Vec<bool> {
    (0..n * n)
        .map(|i| {
            let (x, z) = (i % n, i / n);
            x == 0 || z == 0 || x == n - 1 || z == n - 1 || z_init[i] <= sea
        })
        .collect()
}

/// Stream-power constants of one solve.
struct Law {
    m: f64,
    time_myr: f64,
    tan_critical: f64,
}

/// Runs `passes` routing-and-update passes from the initial surface.
fn solve(grid: &Grid, law: &Law, passes: u32) -> Vec<f64> {
    let outlet = outlets(grid.z_init, grid.n, grid.sea);
    let mut z = grid.z_init.to_vec();
    for _ in 0..passes {
        let receiver = receivers(&z, &outlet, grid.n);
        z = update(grid, law, &receiver);
    }
    z
}

/// Rebuilds heights from the outlets up along the network of `receiver`.
fn update(grid: &Grid, law: &Law, receiver: &[u32]) -> Vec<f64> {
    let n = grid.n;
    let stack = stack(receiver);
    let cell_area = grid.cell_m * grid.cell_m;
    let mut area = vec![cell_area; n * n];
    for &c in stack.iter().rev() {
        let r = receiver[c as usize];
        if r != c {
            area[r as usize] += area[c as usize];
        }
    }
    let t = law.time_myr;
    let mut tau = vec![0.0f64; n * n];
    let mut z = vec![0.0f64; n * n];
    for &c in &stack {
        let (c, r) = (c as usize, receiver[c as usize] as usize);
        if r == c {
            z[c] = grid.z_init[c];
            continue;
        }
        let dl = if c % n != r % n && c / n != r / n {
            SQRT_2 * grid.cell_m
        } else {
            grid.cell_m
        };
        let erosion_per_myr = grid.k[c] * libm::pow(area[c], law.m) * YEARS_PER_MYR;
        tau[c] = tau[r] + dl / erosion_per_myr;
        // Rivers reach base level at the sea surface, not on the seafloor of
        // a sub-sea outlet.
        let z_r = if receiver[r] as usize == r {
            z[r].max(grid.sea)
        } else {
            z[r]
        };
        let u = grid.uplift[c];
        let eroded = z_r + u * (tau[c].min(t) - tau[r].min(t));
        // Above the knickpoint the initial surface is uplifted; never below the
        // eroded profile, so every cell stays at or above its receiver.
        let raw = if tau[c] <= t {
            eroded
        } else {
            (grid.z_init[c] + u * t).max(eroded)
        };
        z[c] = raw.min(z_r + law.tan_critical * dl);
    }
    z
}

/// Min-heap key for the priority-flood: (height, cell index) in total order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Key {
    z_bits: u64,
    idx: u32,
}

impl Key {
    /// `z_bits` is the monotone total-order transform of a finite f64.
    fn new(z: f64, idx: usize) -> Self {
        let b = z.to_bits();
        let z_bits = if b >> 63 == 1 { !b } else { b | (1 << 63) };
        Self {
            z_bits,
            idx: idx as u32,
        }
    }
}

impl Ord for Key {
    fn cmp(&self, other: &Self) -> Ordering {
        // Reversed so `BinaryHeap` pops the lowest (z, idx) first.
        (other.z_bits, other.idx).cmp(&(self.z_bits, self.idx))
    }
}

impl PartialOrd for Key {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The 8 neighbours of cell `i` on an n x n grid, in increasing index order.
fn neighbours(i: usize, n: usize) -> impl Iterator<Item = usize> {
    let (x, z) = ((i % n) as i64, (i / n) as i64);
    let last = n as i64 - 1;
    (-1i64..=1)
        .flat_map(move |dz| (-1i64..=1).map(move |dx| (dx, dz)))
        .filter(move |&(dx, dz)| {
            let (nx, nz) = (x + dx, z + dz);
            (dx, dz) != (0, 0) && (0..=last).contains(&nx) && (0..=last).contains(&nz)
        })
        .map(move |(dx, dz)| ((z + dz) * n as i64 + x + dx) as usize)
}

/// Receiver of every cell (an outlet is its own receiver). Barnes priority-flood
/// from the outlets fills pits to their spill level without epsilon; each cell
/// then drains to its steepest strictly lower neighbour on the filled surface
/// (diagonals over sqrt 2 cells, ties to the lower index), or, on a filled
/// flat, to the cell that flooded it. Both moves strictly lower (filled height,
/// flood order), so the network has no cycles and every cell reaches an outlet.
fn receivers(z: &[f64], outlet: &[bool], n: usize) -> Vec<u32> {
    let mut filled = z.to_vec();
    let mut parent = vec![NO_PARENT; n * n];
    let mut closed = outlet.to_vec();
    let mut heap: BinaryHeap<Key> = (0..n * n)
        .filter(|&i| outlet[i])
        .map(|i| Key::new(z[i], i))
        .collect();
    while let Some(key) = heap.pop() {
        let c = key.idx as usize;
        for nb in neighbours(c, n) {
            if closed[nb] {
                continue;
            }
            closed[nb] = true;
            parent[nb] = c as u32;
            filled[nb] = filled[nb].max(filled[c]);
            heap.push(Key::new(filled[nb], nb));
        }
    }
    (0..n * n)
        .map(|c| {
            if outlet[c] {
                return c as u32;
            }
            let mut best = (0.0f64, parent[c]);
            for nb in neighbours(c, n) {
                let diagonal = nb % n != c % n && nb / n != c / n;
                let dl = if diagonal { SQRT_2 } else { 1.0 };
                let slope = (filled[c] - filled[nb]) / dl;
                if slope > best.0 {
                    best = (slope, nb as u32);
                }
            }
            best.1
        })
        .collect()
}

/// Cells ordered from the outlets up: outlets in index order, then donors
/// breadth-first, each cell's donors in index order.
fn stack(receiver: &[u32]) -> Vec<u32> {
    let len = receiver.len();
    let mut start = vec![0usize; len + 1];
    for (c, &r) in receiver.iter().enumerate() {
        if r as usize != c {
            start[r as usize + 1] += 1;
        }
    }
    for i in 0..len {
        start[i + 1] += start[i];
    }
    let mut fill = start.clone();
    let mut donors = vec![0u32; start[len]];
    for (c, &r) in receiver.iter().enumerate() {
        if r as usize != c {
            donors[fill[r as usize]] = c as u32;
            fill[r as usize] += 1;
        }
    }
    let mut order: Vec<u32> = (0..len as u32)
        .filter(|&c| receiver[c as usize] == c)
        .collect();
    let mut head = 0;
    while head < order.len() {
        let c = order[head] as usize;
        order.extend_from_slice(&donors[start[c]..start[c + 1]]);
        head += 1;
    }
    debug_assert_eq!(order.len(), len, "every cell drains to an outlet");
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Follows receivers from every cell; true when each reaches an outlet in
    /// at most n^2 steps (so the network has no cycle).
    fn all_drain(receiver: &[u32], outlet: &[bool]) -> bool {
        (0..receiver.len()).all(|start| {
            let mut c = start;
            for _ in 0..=receiver.len() {
                if outlet[c] {
                    return true;
                }
                c = receiver[c] as usize;
            }
            false
        })
    }

    /// An n x n bowl: the border at 0 m (sea), a rim at 1000 m and a pit at the
    /// centre at 200 m that only a spill over the rim can drain.
    fn bowl(n: usize) -> Vec<f64> {
        let c = (n as f64 - 1.0) / 2.0;
        (0..n * n)
            .map(|i| {
                let (x, z) = ((i % n) as f64, (i / n) as f64);
                let (dx, dz) = (x - c, z - c);
                let r = (dx * dx + dz * dz).sqrt() / c;
                if i % n == 0 || i / n == 0 || i % n == n - 1 || i / n == n - 1 {
                    0.0
                } else {
                    200.0 + 800.0 * (1.0 - (2.0 * r - 1.0).abs()).max(0.0)
                }
            })
            .collect()
    }

    #[test]
    fn every_cell_of_a_bowl_drains_over_the_rim_to_an_outlet() {
        let n = 33;
        let z = bowl(n);
        let outlet: Vec<bool> = z.iter().map(|&v| v <= 0.0).collect();
        let receiver = receivers(&z, &outlet, n);
        assert!(all_drain(&receiver, &outlet));
        assert_eq!(stack(&receiver).len(), n * n);
    }

    /// The capped-grid solve of a real generate at `size` blocks, as `run` does it.
    fn solved_grid(seed: u64, size: u32) -> (Capped, Vec<bool>) {
        use crate::mapfile;
        use crate::params::Overrides;
        use crate::pipeline::{Request, generate};

        let json = format!(r#"{{"world":{{"size_min_blocks":{size},"size_max_blocks":{size}}}}}"#);
        let overrides = Overrides::from_json_bytes(json.as_bytes()).expect("valid overrides");
        let out = std::env::temp_dir().join(format!(
            "tethys-preview-{}-{seed}-{size}",
            std::process::id()
        ));
        let run = generate(&Request {
            seed,
            k: (0, 0),
            overrides: &overrides,
            out_dir: &out,
            through: Some("relief"),
            no_cache: false,
        })
        .expect("generate succeeds");
        let layer = |stage: &str, name: &str| -> Vec<f32> {
            let path = &run
                .stages
                .iter()
                .find(|s| s.name == stage)
                .expect("ran")
                .path;
            let file = mapfile::read(path).expect("map file reads");
            match file
                .layers
                .into_iter()
                .find(|l| l.name == name)
                .map(|l| l.data)
            {
                Some(LayerData::F32(v)) => v,
                _ => panic!("{stage}/{name} is f32"),
            }
        };
        let (height, rate, erodibility) = (
            layer("relief", "height"),
            layer("uplift", "uplift_rate"),
            layer("uplift", "erodibility"),
        );
        let fields = Fields {
            height: &height,
            rate: &rate,
            erodibility: &erodibility,
            w: run.continent.width_cells as usize,
            metres_per_cell: run.continent.metres_per_cell,
            sea: run.continent.sea_level_m,
        };
        let capped = solve_capped(&fields, &PreviewParams::default());
        let outlet = outlets(&capped.z_init, capped.n, f64::from(fields.sea));
        (capped, outlet)
    }

    #[test]
    fn every_land_cell_of_a_4096_block_preview_drains_to_an_outlet() {
        let (capped, outlet) = solved_grid(3, 4096);
        let receiver = receivers(&capped.z, &outlet, capped.n);
        assert!(all_drain(&receiver, &outlet));
    }

    /// Square full-resolution fields of side `w`: height from `height(x, z)`,
    /// a uniform uplift rate and erodibility 1.
    struct Synthetic {
        height: Vec<f32>,
        rate: Vec<f32>,
        erodibility: Vec<f32>,
        w: usize,
    }

    impl Synthetic {
        fn new(w: usize, rate: f32, height: impl Fn(usize, usize) -> f32) -> Self {
            Self {
                height: (0..w * w).map(|i| height(i % w, i / w)).collect(),
                rate: vec![rate; w * w],
                erodibility: vec![1.0; w * w],
                w,
            }
        }

        fn fields(&self, metres_per_cell: f64) -> Fields<'_> {
            Fields {
                height: &self.height,
                rate: &self.rate,
                erodibility: &self.erodibility,
                w: self.w,
                metres_per_cell,
                sea: 0.0,
            }
        }
    }

    /// A plane rising 10 m per cell in x from a sea column at x = 0.
    fn tilted(w: usize, rate: f32) -> Synthetic {
        Synthetic::new(w, rate, |x, _| if x == 0 { -10.0 } else { 10.0 * x as f32 })
    }

    #[test]
    fn passes_are_iterations_times_levels_whatever_the_terrain() {
        let p = PreviewParams::default();
        // Levels: 128, 256, 512 | 128, 256 | 128, 200 | 100 alone.
        for (w, grid_cap, levels) in [
            (512, 1024, 3),
            (512, 256, 2),
            (200, 1024, 2),
            (100, 1024, 1),
        ] {
            let p = PreviewParams {
                grid_cap,
                ..p.clone()
            };
            let plane = tilted(w, 50.0);
            let bowl_f32: Vec<f32> = bowl(w).into_iter().map(|v| v as f32).collect();
            let bowl = Synthetic {
                height: bowl_f32,
                ..tilted(w, 300.0)
            };
            for terrain in [&plane, &bowl] {
                let capped = solve_capped(&terrain.fields(400.0), &p);
                assert_eq!(
                    capped.passes,
                    levels * p.iterations,
                    "w {w}, cap {grid_cap}"
                );
            }
        }
    }

    #[test]
    fn a_tilted_plane_converges_to_the_steady_state_profile() {
        // Uniform U and K: every row drains straight to the sea column, cell x
        // gathers the n - 1 - x cells upslope of it (the far border is an
        // outlet), and the steady state is z = U tau.
        let (w, cell_m) = (256, 400.0);
        let u = 100.0;
        let p = PreviewParams {
            k_erod: 1.0e-4,
            grid_cap: 256,
            ..PreviewParams::default()
        };
        let capped = solve_capped(&tilted(w, u as f32).fields(cell_m), &p);
        let n = capped.n;
        let (k, m) = (f64::from(p.k_erod) * YEARS_PER_MYR, f64::from(p.m));
        let steps = (1..n - 1).scan(0.0f64, |tau, x| {
            let area = cell_m * cell_m * (n - 1 - x) as f64;
            *tau += cell_m / (k * libm::pow(area, m));
            Some(*tau)
        });
        let tau: Vec<f64> = std::iter::once(0.0).chain(steps).collect();
        assert!(tau[n - 2] < f64::from(p.time_myr), "steady everywhere");
        for z in 2..n - 2 {
            for (x, &tau_x) in tau.iter().enumerate().skip(1) {
                let want = u * tau_x;
                let got = capped.z[z * n + x];
                assert!(
                    (got - want).abs() <= 0.05 * want,
                    "({x},{z}): {got} m, steady state {want} m"
                );
            }
        }
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
    fn every_land_cell_of_a_16k_preview_drains_to_an_outlet() {
        for seed in 1..=3 {
            let (capped, outlet) = solved_grid(seed, 16384);
            let receiver = receivers(&capped.z, &outlet, capped.n);
            assert!(all_drain(&receiver, &outlet), "seed {seed}");
        }
    }

    #[test]
    fn heap_keys_pop_lowest_height_then_lowest_index() {
        let mut heap: BinaryHeap<Key> = [(5.0, 1), (-3.0, 7), (5.0, 0), (-3.0, 2), (0.0, 9)]
            .into_iter()
            .map(|(z, i)| Key::new(z, i))
            .collect();
        let order: Vec<u32> = std::iter::from_fn(|| heap.pop().map(|k| k.idx)).collect();
        assert_eq!(order, [2, 7, 9, 0, 1]);
    }

    #[test]
    fn defaults_pass_and_unbounded_work_is_rejected() {
        assert_eq!(PreviewParams::default().validate(), Ok(()));
        let p = PreviewParams {
            grid_cap: 4096,
            ..PreviewParams::default()
        };
        assert_eq!(p.validate().unwrap_err().field, "erosion_preview.grid_cap");
        let p = PreviewParams {
            iterations: 65,
            ..PreviewParams::default()
        };
        assert_eq!(
            p.validate().unwrap_err().field,
            "erosion_preview.iterations"
        );
    }
}
