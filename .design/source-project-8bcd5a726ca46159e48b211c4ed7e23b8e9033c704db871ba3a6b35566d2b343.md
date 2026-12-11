//! Implicit stream-power river incision (Braun and Willett 2013), with a
//! threshold relief limit: the first piece of Phase 3's erosion solver
//! (KINEMATIC-REPLAN 7.2 plan 2, 7.4 Q2 and Q7; DEC-P25-08, DEC-P25-09).
//!
//! Erosion rate `E = K A^m S^n` on a grid of square cells, with drainage area
//! `A` in square metres (uniform runoff, so discharge goes as area), slope `S`
//! as drop over horizontal distance, `K` in units of `m^(1 - 2m) / Myr` times
//! a per-cell erodibility multiplier, and time in Myr. Each step:
//!
//! 1. **Routing.** A priority flood from the base-level cells (`fixed`) visits
//!    every cell once, lowest flood level first; a cell's receiver is the
//!    steepest-descent neighbour among the cells closed before it. On ordinary
//!    slopes that is the steepest-descent neighbour; in a closed depression
//!    (a pit) it is the neighbour toward the depression's spill, so flow routes
//!    over pits to the base level and no cell is left without an outlet. Pits
//!    are not filled and hold no lakes (Phase 3). The flood order is the stack
//!    order: every receiver closes before its donors.
//! 2. **Drainage area**, accumulated from donors to receivers in reverse flood
//!    order.
//! 3. **Implicit update** from the outlets up (flood order), so each cell sees
//!    its receiver's new height: for n = 1 the closed form
//!    `z = (z0 + U dt + F z_r) / (1 + F)`, `F = K A^m dt / L`; for n other than
//!    1, Newton's method per cell on the same balance. A cell whose uplifted
//!    height is not above its receiver's (inside a routed-over pit) is only
//!    uplifted.
//! 4. **Relief limit.** No cell may stand above any of its eight neighbours by
//!    more than the limit slope times their distance; a cell above that is
//!    lowered to it (the surplus is erosion, not height), by an exact two-pass
//!    chamfer sweep. Base-level cells are never lowered.
//! 5. **Correction** ([`run_corrected`] only, plan 02.7-04): a caller's hook
//!    gives a height adjustment for every cell from the step's result, and
//!    it is added on the cells that are not base level, so the next step
//!    routes and incises the corrected surface (DEC-P25-09 point 3: the
//!    preview's pin-back as an uplift adjustment inside the loop).
//!
//! Every loop runs in a fixed order on one thread and every tie goes to the
//! lower cell index, so the result never depends on the thread count;
//! transcendental functions come from `libm` (ENG-04).

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::f64::consts::SQRT_2;

/// Neighbour offsets `(dx, dz)` in ascending cell-index order.
const NEIGHBOURS: [(isize, isize); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// Newton iterations per cell for n other than 1, at most.
const NEWTON_MAX: usize = 60;

/// A grid of square cells, row-major (`z * width + x`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub width: usize,
    pub height: usize,
    /// Cell side, metres.
    pub spacing_m: f64,
}

impl Grid {
    /// Cells in the grid.
    pub fn cells(&self) -> usize {
        self.width * self.height
    }

    /// The in-grid neighbours of cell `i` and their distances in metres, in
    /// ascending index order.
    pub fn neighbours(&self, i: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        let (x, z) = ((i % self.width) as isize, (i / self.width) as isize);
        let (w, h) = (self.width as isize, self.height as isize);
        let d = self.spacing_m;
        NEIGHBOURS.iter().filter_map(move |&(dx, dz)| {
            let (nx, nz) = (x + dx, z + dz);
            (nx >= 0 && nz >= 0 && nx < w && nz < h).then(|| {
                let dist = if dx != 0 && dz != 0 { d * SQRT_2 } else { d };
                ((nz * w + nx) as usize, dist)
            })
        })
    }
}

/// The incision law `E = K A^m S^n`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StreamPower {
    /// Base erodibility `K`, `m^(1 - 2m) / Myr`; each cell multiplies it by
    /// its erodibility.
    pub k_per_myr: f64,
    pub m: f64,
    pub n: f64,
}

/// The per-cell forcing of a run.
#[derive(Debug, Clone, Copy)]
pub struct Forcing<'a> {
    /// Rock uplift rate, m/Myr.
    pub uplift_m_myr: &'a [f32],
    /// Erodibility multiplier of the base `K`.
    pub erodibility: &'a [f32],
    /// Base-level cells: outlets of the routing, never uplifted, eroded or
    /// lowered by the relief limit.
    pub fixed: &'a [bool],
}

/// How long a run lasts and in how many equal steps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Schedule {
    pub interval_myr: f64,
    pub steps: u32,
}

/// The drainage of one surface.
#[derive(Debug, Clone, PartialEq)]
pub struct Routing {
    /// Cells in flood order: every receiver comes before its donors.
    pub order: Vec<u32>,
    /// Receiver of each cell; a base-level cell (or a cell no base level
    /// reaches) is its own receiver.
    pub receiver: Vec<u32>,
    /// Distance to the receiver, metres (0 for its own receiver).
    pub length_m: Vec<f64>,
}

/// What a run leaves.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// Heights at the end, m.
    pub height: Vec<f64>,
    /// The drainage of the final surface.
    pub routing: Routing,
    /// Drainage area of the final surface, m2.
    pub area_m2: Vec<f64>,
    /// Height the relief limit removed over the run, m.
    pub limit_removed_m: Vec<f64>,
    /// Erosion rate of the last step (river incision and the relief limit),
    /// m/Myr; 0 on base-level cells.
    pub last_erosion_m_myr: Vec<f64>,
    /// Height the correction added over the run (signed) and the sum of its
    /// positive parts, m; zeros without a correction.
    pub correction_m: Vec<f64>,
    pub correction_up_m: Vec<f64>,
    /// Heights at the end before the last step's correction, m: the solver's
    /// own surface, whose steps meet the relief limit. Equal to `height`
    /// without a correction.
    pub uncorrected: Vec<f64>,
}

/// The per-step correction of [`run_corrected`]: called after each step's
/// relief limit with the heights, it writes every cell's height adjustment
/// (m) into its second argument, zeroed before each call. The run adds it on
/// the cells that are not base level. The adjustment is uplift, not erosion:
/// it is counted in `Outcome::correction_m`.
pub type Correction<'c> = dyn FnMut(&[f64], &mut [f64]) + 'c;

/// Total-order key of a finite height: ascending keys are ascending heights.
fn key(v: f64) -> u64 {
    let b = v.to_bits();
    if b >> 63 == 1 { !b } else { b | (1 << 63) }
}

/// Routes the surface `z`: the priority flood from the `fixed` cells, each
/// cell's receiver the steepest-descent neighbour among those closed before
/// it (ties to the lower index).
pub fn route(grid: &Grid, z: &[f64], fixed: &[bool]) -> Routing {
    let n = grid.cells();
    // 0 unseen, 1 queued, 2 closed.
    let mut state = vec![0u8; n];
    let mut level = vec![0.0f64; n];
    let mut heap: BinaryHeap<Reverse<(u64, u32)>> = BinaryHeap::with_capacity(n / 4);
    for i in (0..n).filter(|&i| fixed[i]) {
        state[i] = 1;
        level[i] = z[i];
        heap.push(Reverse((key(z[i]), i as u32)));
    }
    let mut order = Vec::with_capacity(n);
    let mut receiver: Vec<u32> = (0..n as u32).collect();
    let mut length_m = vec![0.0f64; n];
    while let Some(Reverse((_, c))) = heap.pop() {
        let c = c as usize;
        state[c] = 2;
        order.push(c as u32);
        if !fixed[c] {
            let mut best: Option<(usize, f64)> = None;
            let mut best_slope = f64::NEG_INFINITY;
            for (nb, d) in grid.neighbours(c) {
                if state[nb] == 2 {
                    let s = (z[c] - z[nb]) / d;
                    if s > best_slope {
                        best_slope = s;
                        best = Some((nb, d));
                    }
                }
            }
            if let Some((r, d)) = best {
                receiver[c] = r as u32;
                length_m[c] = d;
            }
        }
        for (nb, _) in grid.neighbours(c) {
            if state[nb] == 0 {
                state[nb] = 1;
                let p = z[nb].max(level[c]);
                level[nb] = p;
                heap.push(Reverse((key(p), nb as u32)));
            }
        }
    }
    // Cells no base level reaches drain to themselves, after the rest.
    order.extend((0..n).filter(|&i| state[i] == 0).map(|i| i as u32));
    Routing {
        order,
        receiver,
        length_m,
    }
}

/// Drainage area of every cell, m2: its own cell plus all its donors'.
pub fn accumulate(grid: &Grid, routing: &Routing) -> Vec<f64> {
    let mut area = vec![grid.spacing_m * grid.spacing_m; grid.cells()];
    for &c in routing.order.iter().rev() {
        let (c, r) = (c as usize, routing.receiver[c as usize] as usize);
        if r != c {
            area[r] += area[c];
        }
    }
    area
}

/// `a^m`, exact for m = 0.5 and m = 1.
fn power(a: f64, m: f64) -> f64 {
    if m == 0.5 {
        a.sqrt()
    } else if m == 1.0 {
        a
    } else {
        libm::pow(a, m)
    }
}

/// The new height of a cell from its uplifted height `zt`, its receiver's new
/// height `zr` (below `zt`) and `f = K A^m dt / L^n`: the root of
/// `x - zt + f (x - zr)^n = 0` in `(zr, zt]`.
fn implicit_height(zt: f64, zr: f64, f: f64, n: f64) -> f64 {
    if n == 1.0 {
        return (zt + f * zr) / (1.0 + f);
    }
    let (mut lo, mut hi) = (zr, zt);
    let mut x = zt;
    for _ in 0..NEWTON_MAX {
        let drop = x - zr;
        let g = x - zt + f * libm::pow(drop, n);
        if g > 0.0 {
            hi = x;
        } else {
            lo = x;
        }
        let slope = 1.0 + n * f * libm::pow(drop, n - 1.0);
        let mut next = x - g / slope;
        // Keep the iterate inside the bracket (n < 1 can overshoot).
        if !(next > lo && next < hi) {
            next = 0.5 * (lo + hi);
        }
        let done = (next - x).abs() <= 1e-12 * x.abs().max(1.0);
        x = next;
        if done {
            break;
        }
    }
    x
}

/// One implicit incision step of `dt_myr` on `z`, from the outlets up.
pub fn incise(
    law: &StreamPower,
    routing: &Routing,
    area_m2: &[f64],
    forcing: &Forcing,
    dt_myr: f64,
    z: &mut [f64],
) {
    for &c in &routing.order {
        let i = c as usize;
        if forcing.fixed[i] {
            continue;
        }
        let zt = z[i] + f64::from(forcing.uplift_m_myr[i]) * dt_myr;
        let r = routing.receiver[i] as usize;
        if r == i || zt <= z[r] {
            z[i] = zt;
            continue;
        }
        let length = routing.length_m[i];
        let along = if law.n == 1.0 {
            length
        } else {
            libm::pow(length, law.n)
        };
        let f =
            law.k_per_myr * f64::from(forcing.erodibility[i]) * power(area_m2[i], law.m) * dt_myr
                / along;
        z[i] = implicit_height(zt, z[r], f, law.n);
    }
}

/// Lowers every cell standing above a neighbour by more than `slope` times
/// their distance, adding what it removes to `removed`. An exact two-pass
/// chamfer sweep: the result is the highest surface under `z` whose every
/// step meets the limit (base-level cells are sources, never lowered). An
/// infinite slope turns the limit off.
pub fn limit_relief(grid: &Grid, slope: f64, fixed: &[bool], z: &mut [f64], removed: &mut [f64]) {
    if !slope.is_finite() {
        return;
    }
    let (w, h) = (grid.width, grid.height);
    let axial = slope * grid.spacing_m;
    let diagonal = axial * SQRT_2;
    let mut lower = |i: usize, v: f64, z: &mut [f64]| {
        if v < z[i] {
            removed[i] += z[i] - v;
            z[i] = v;
        }
    };
    for zz in 0..h {
        for x in 0..w {
            let i = zz * w + x;
            if fixed[i] {
                continue;
            }
            let mut v = z[i];
            if x > 0 {
                v = v.min(z[i - 1] + axial);
            }
            if zz > 0 {
                v = v.min(z[i - w] + axial);
                if x > 0 {
                    v = v.min(z[i - w - 1] + diagonal);
                }
                if x + 1 < w {
                    v = v.min(z[i - w + 1] + diagonal);
                }
            }
            lower(i, v, z);
        }
    }
    for zz in (0..h).rev() {
        for x in (0..w).rev() {
            let i = zz * w + x;
            if fixed[i] {
                continue;
            }
            let mut v = z[i];
            if x + 1 < w {
                v = v.min(z[i + 1] + axial);
            }
            if zz + 1 < h {
                v = v.min(z[i + w] + axial);
                if x + 1 < w {
                    v = v.min(z[i + w + 1] + diagonal);
                }
                if x > 0 {
                    v = v.min(z[i + w - 1] + diagonal);
                }
            }
            lower(i, v, z);
        }
    }
}

/// Cells along the side of the odd square window nearest `window_m` at
/// `spacing_m`, at least 3: the window the grid measures local relief over.
pub fn window_cells(window_m: f64, spacing_m: f64) -> usize {
    let half = ((window_m / spacing_m - 1.0) / 2.0).round().max(1.0);
    2 * half as usize + 1
}

/// The relief limit as a cell-to-cell slope (tangent): the slope at which the
/// longest path across the grid's `window_m` window, its diagonal of
/// `window_cells - 1` diagonal steps, rises by `relief_m`. No two cells of the
/// window then differ by more than `relief_m`, and the slope scales with the
/// spacing (about 9.4 degrees, 530 m per step, at 3.2 km for 1,500 m per 10 km).
pub fn limit_slope(relief_m: f64, window_m: f64, spacing_m: f64) -> f64 {
    let steps = (window_cells(window_m, spacing_m) - 1) as f64;
    relief_m / (SQRT_2 * steps * spacing_m)
}

/// Runs uplift and incision together over `schedule` from heights `z0`, with
/// the relief limit at `limit` (tangent; infinite = off).
pub fn run(
    grid: &Grid,
    law: &StreamPower,
    forcing: &Forcing,
    schedule: &Schedule,
    limit: f64,
    z0: &[f64],
) -> Outcome {
    run_corrected(grid, law, forcing, schedule, limit, z0, None)
}

/// [`run`] with a per-step correction: after each step's relief limit,
/// `correct` gives every cell's height adjustment and it is added on the
/// cells that are not base level, so the next step routes and incises the
/// corrected surface. The last step's correction is the run's closing one:
/// `Outcome::uncorrected` is the surface before it. Without `correct` the
/// run is [`run`]'s, bit for bit.
pub fn run_corrected(
    grid: &Grid,
    law: &StreamPower,
    forcing: &Forcing,
    schedule: &Schedule,
    limit: f64,
    z0: &[f64],
    mut correct: Option<&mut Correction<'_>>,
) -> Outcome {
    let n = grid.cells();
    let mut z = z0.to_vec();
    let mut removed = vec![0.0f64; n];
    let mut last = vec![0.0f64; n];
    let mut correction = vec![0.0f64; n];
    let mut correction_up = vec![0.0f64; n];
    let mut adjust = vec![0.0f64; if correct.is_some() { n } else { 0 }];
    let mut uncorrected: Option<Vec<f64>> = None;
    let steps = schedule.steps.max(1);
    let dt = schedule.interval_myr / f64::from(steps);
    for step in 0..steps {
        let routing = route(grid, &z, forcing.fixed);
        let area = accumulate(grid, &routing);
        let before = (step + 1 == steps).then(|| z.clone());
        incise(law, &routing, &area, forcing, dt, &mut z);
        limit_relief(grid, limit, forcing.fixed, &mut z, &mut removed);
        if let Some(before) = before {
            for i in (0..n).filter(|&i| !forcing.fixed[i]) {
                let uplifted = before[i] + f64::from(forcing.uplift_m_myr[i]) * dt;
                last[i] = (uplifted - z[i]) / dt;
            }
        }
        if let Some(correct) = correct.as_mut() {
            if step + 1 == steps {
                uncorrected = Some(z.clone());
            }
            adjust.fill(0.0);
            correct(&z, &mut adjust);
            for i in (0..n).filter(|&i| !forcing.fixed[i]) {
                let a = adjust[i];
                z[i] += a;
                correction[i] += a;
                correction_up[i] += a.max(0.0);
            }
        }
    }
    let routing = route(grid, &z, forcing.fixed);
    let area_m2 = accumulate(grid, &routing);
    let uncorrected = uncorrected.unwrap_or_else(|| z.clone());
    Outcome {
        height: z,
        routing,
        area_m2,
        limit_removed_m: removed,
        last_erosion_m_myr: last,
        correction_m: correction,
        correction_up_m: correction_up,
        uncorrected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-cell-wide strip of `cells` cells draining to a base-level cell
    /// at row 0, starting as a plane tilted toward it.
    fn strip(cells: usize) -> (Grid, Vec<f64>, Vec<bool>) {
        let grid = Grid {
            width: 1,
            height: cells,
            spacing_m: 1000.0,
        };
        let z0 = (0..cells).map(|i| i as f64 * 10.0).collect();
        let fixed = (0..cells).map(|i| i == 0).collect();
        (grid, z0, fixed)
    }

    /// The analytic steady state of the strip: each step's slope balances
    /// uplift, `S = (U / (K A^m))^(1/n)`, with A the cells upstream.
    fn steady(grid: &Grid, law: &StreamPower, u: f64) -> Vec<f64> {
        let d = grid.spacing_m;
        let mut z = vec![0.0; grid.height];
        for i in 1..grid.height {
            let area = (grid.height - i) as f64 * d * d;
            let s = libm::pow(u / (law.k_per_myr * libm::pow(area, law.m)), 1.0 / law.n);
            z[i] = z[i - 1] + s * d;
        }
        z
    }

    fn strip_run(law: StreamPower) {
        let (grid, z0, fixed) = strip(40);
        let u = 100.0f32;
        let uplift = vec![u; grid.cells()];
        let k = vec![1.0f32; grid.cells()];
        let forcing = Forcing {
            uplift_m_myr: &uplift,
            erodibility: &k,
            fixed: &fixed,
        };
        let out = run(
            &grid,
            &law,
            &forcing,
            &Schedule {
                interval_myr: 400.0,
                steps: 800,
            },
            f64::INFINITY,
            &z0,
        );
        let want = steady(&grid, &law, f64::from(u));
        for (got, want) in out.height.iter().zip(&want).skip(1) {
            assert!(
                (got - want).abs() <= 1e-6 * want.abs().max(1.0),
                "got {got}, analytic {want}"
            );
        }
        // At steady state erosion balances uplift everywhere.
        assert!(
            out.last_erosion_m_myr[1..]
                .iter()
                .all(|e| (e - f64::from(u)).abs() < 1e-3)
        );
    }

    #[test]
    fn a_tilted_plane_erodes_to_the_analytic_n1_steady_state() {
        strip_run(StreamPower {
            k_per_myr: 1.0,
            m: 0.5,
            n: 1.0,
        });
    }

    #[test]
    fn newton_per_cell_reaches_the_analytic_steady_state_for_n_2() {
        strip_run(StreamPower {
            k_per_myr: 0.5,
            m: 0.5,
            n: 2.0,
        });
    }

    #[test]
    fn a_fast_cone_meets_the_relief_limit_and_no_step_exceeds_it() {
        let side = 41;
        let grid = Grid {
            width: side,
            height: side,
            spacing_m: 3200.0,
        };
        let centre = (side / 2) as f64;
        let fixed: Vec<bool> = (0..side * side)
            .map(|i| {
                let (x, z) = (i % side, i / side);
                x == 0 || z == 0 || x == side - 1 || z == side - 1
            })
            .collect();
        let z0: Vec<f64> = (0..side * side)
            .map(|i| {
                let (x, z) = ((i % side) as f64, (i / side) as f64);
                let (dx, dz) = (x - centre, z - centre);
                let r = (dx * dx + dz * dz).sqrt();
                if fixed[i] {
                    0.0
                } else {
                    (3000.0 - 120.0 * r).max(50.0)
                }
            })
            .collect();
        let uplift = vec![5000.0f32; side * side];
        let k = vec![1.0f32; side * side];
        let slope = limit_slope(1500.0, 10_000.0, grid.spacing_m);
        assert_eq!(window_cells(10_000.0, 3200.0), 3);
        assert!((libm::atan(slope).to_degrees() - 9.4).abs() < 0.05);
        let out = run(
            &grid,
            &StreamPower {
                k_per_myr: 0.9,
                m: 0.5,
                n: 1.0,
            },
            &Forcing {
                uplift_m_myr: &uplift,
                erodibility: &k,
                fixed: &fixed,
            },
            &Schedule {
                interval_myr: 10.0,
                steps: 50,
            },
            slope,
            &z0,
        );
        let mut at_limit = 0;
        for i in (0..side * side).filter(|&i| !fixed[i]) {
            for (nb, d) in grid.neighbours(i) {
                let step = out.height[i] - out.height[nb];
                assert!(step <= slope * d + 1e-6, "step {step} over {d} m");
                at_limit += usize::from(step >= 0.999 * slope * d);
            }
        }
        assert!(at_limit > 0, "the limit never binds");
        assert!(out.limit_removed_m.iter().sum::<f64>() > 0.0);
    }

    #[test]
    fn a_correction_keeps_the_relief_limit_on_the_fast_cone() {
        // The fast cone with a correction pulling every cell half-way
        // toward a target 800 m above its start each step: the solver's own
        // surface still meets the limit, the correction is counted, and the
        // run without one is `run`'s.
        let side = 41;
        let grid = Grid {
            width: side,
            height: side,
            spacing_m: 3200.0,
        };
        let centre = (side / 2) as f64;
        let fixed: Vec<bool> = (0..side * side)
            .map(|i| {
                let (x, z) = (i % side, i / side);
                x == 0 || z == 0 || x == side - 1 || z == side - 1
            })
            .collect();
        let z0: Vec<f64> = (0..side * side)
            .map(|i| {
                let (x, z) = ((i % side) as f64, (i / side) as f64);
                let (dx, dz) = (x - centre, z - centre);
                let r = (dx * dx + dz * dz).sqrt();
                if fixed[i] {
                    0.0
                } else {
                    (3000.0 - 120.0 * r).max(50.0)
                }
            })
            .collect();
        let uplift = vec![5000.0f32; side * side];
        let k = vec![1.0f32; side * side];
        let slope = limit_slope(1500.0, 10_000.0, grid.spacing_m);
        let law = StreamPower {
            k_per_myr: 0.9,
            m: 0.5,
            n: 1.0,
        };
        let forcing = Forcing {
            uplift_m_myr: &uplift,
            erodibility: &k,
            fixed: &fixed,
        };
        let schedule = Schedule {
            interval_myr: 10.0,
            steps: 50,
        };
        let target: Vec<f64> = z0.iter().map(|v| v + 800.0).collect();
        let mut pull = |z: &[f64], adj: &mut [f64]| {
            for (a, (t, v)) in adj.iter_mut().zip(target.iter().zip(z)) {
                *a = 0.5 * (t - v);
            }
        };
        let out = run_corrected(
            &grid,
            &law,
            &forcing,
            &schedule,
            slope,
            &z0,
            Some(&mut pull),
        );
        for i in (0..side * side).filter(|&i| !fixed[i]) {
            for (nb, d) in grid.neighbours(i) {
                let step = out.uncorrected[i] - out.uncorrected[nb];
                assert!(step <= slope * d + 1e-6, "step {step} over {d} m");
            }
            assert_eq!(
                out.height[i],
                out.uncorrected[i] + 0.5 * (target[i] - out.uncorrected[i])
            );
        }
        assert!(out.correction_up_m.iter().sum::<f64>() > 0.0);
        assert!(out.limit_removed_m.iter().sum::<f64>() > 0.0);
        assert!(
            fixed
                .iter()
                .zip(&out.correction_m)
                .all(|(&f, &c)| !f || c == 0.0)
        );
        let plain = run(&grid, &law, &forcing, &schedule, slope, &z0);
        let none = run_corrected(&grid, &law, &forcing, &schedule, slope, &z0, None);
        assert_eq!(plain, none);
        assert_eq!(plain.uncorrected, plain.height);
    }

    #[test]
    fn every_cell_drains_to_base_level_and_pits_are_routed_over() {
        // A 5 x 5 bowl with a base-level cell at one corner and a pit at the
        // centre lower than everything around it.
        let grid = Grid {
            width: 5,
            height: 5,
            spacing_m: 100.0,
        };
        let mut z = vec![50.0; 25];
        z[12] = 1.0;
        z[0] = 0.0;
        let fixed: Vec<bool> = (0..25).map(|i| i == 0).collect();
        let r = route(&grid, &z, &fixed);
        assert_eq!(r.order.len(), 25);
        for start in 0..25 {
            let (mut c, mut hops) = (start, 0);
            while r.receiver[c] as usize != c {
                c = r.receiver[c] as usize;
                hops += 1;
                assert!(hops <= 25, "a receiver cycle");
            }
            assert_eq!(c, 0);
        }
        // The pit drains uphill toward the spill, and closes after it.
        let pos = |i: usize| r.order.iter().position(|&o| o as usize == i).unwrap();
        assert!(pos(r.receiver[12] as usize) < pos(12));
        let area = accumulate(&grid, &r);
        assert!((area[0] - 25.0 * 100.0 * 100.0).abs() < 1e-6);
    }
}
