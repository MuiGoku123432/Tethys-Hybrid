//! The linear solve of the thin sheet: conjugate gradients on the free faces,
//! preconditioned by the exact inverse of the constant-coefficient operator
//! (02.5 RESEARCH "Solver" step 3), with every reduction in a fixed order.
//!
//! A face with a prescribed velocity (a wall, an indenter, a kinematic plate)
//! is not an unknown: its value stays in the field, its coupling moves to the
//! right-hand side, and the search directions and the preconditioned residual
//! are zero there.

use super::grid::SheetGrid;
use super::multigrid::Multigrid;
use super::{SheetParams, SheetSolver};
use crate::par::{fill_runs, map_ranges};
use crate::stages::crust::MixedRadixFft;
use crate::stages::tectonics::mantle::Lu;

/// `a . b` over two face vectors: one partial per row run, then the partials
/// summed in row order, so the value does not depend on the thread count.
pub(super) fn dot(m: usize, a: &[f64], b: &[f64]) -> f64 {
    let rows = map_ranges(m, |range| {
        range
            .map(|j| {
                let run = j * 2 * m..(j + 1) * 2 * m;
                a[run.clone()]
                    .iter()
                    .zip(&b[run])
                    .fold(0.0, |acc, (x, y)| acc + x * y)
            })
            .collect()
    });
    rows.iter().fold(0.0, |acc, row| acc + row)
}

/// In-place 2-D transform of an `m x m` field: the same one-dimensional
/// transforms in the same order as [`MixedRadixFft::transform2`], with the rows
/// and then the columns spread over threads, so the bits are those of
/// `transform2` at any thread count.
fn transform2_rows(fft: &MixedRadixFft, m: usize, re: &mut [f64], im: &mut [f64], inverse: bool) {
    // Rows of [re | im] runs, one transform per run.
    let mut rows = vec![0.0; 2 * m * m];
    for j in 0..m {
        rows[2 * j * m..(2 * j + 1) * m].copy_from_slice(&re[j * m..(j + 1) * m]);
        rows[(2 * j + 1) * m..(2 * j + 2) * m].copy_from_slice(&im[j * m..(j + 1) * m]);
    }
    fill_runs(
        &mut rows,
        2 * m,
        || (),
        |(), _, run| {
            let (r, i) = run.split_at_mut(m);
            fft.transform(r, i, inverse);
        },
    );
    // Columns gathered into runs of [re | im], transformed, then written back.
    let mut cols = vec![0.0; 2 * m * m];
    fill_runs(
        &mut cols,
        2 * m,
        || (),
        |(), x, run| {
            for z in 0..m {
                run[z] = rows[2 * z * m + x];
                run[m + z] = rows[(2 * z + 1) * m + x];
            }
            let (r, i) = run.split_at_mut(m);
            fft.transform(r, i, inverse);
        },
    );
    for x in 0..m {
        for z in 0..m {
            re[z * m + x] = cols[2 * x * m + z];
            im[z * m + x] = cols[(2 * x + 1) * m + z];
        }
    }
}

/// A preconditioner of the free-face system: `z = M r`, zero on the
/// prescribed faces.
pub(super) trait Precondition {
    fn apply(&self, r: &[f64], fixed: &[bool], z: &mut [f64]);
}

/// The inverse of the sheet operator with uniform viscosity `h0` and drag
/// `c0`, applied as a 2x2 solve per wavenumber.
///
/// A mode `exp(i k.x)` sampled on the staggered faces has the symbol
/// `h0 [[4 sx^2 + sy^2, 3 sx sy], [3 sx sy, sx^2 + 4 sy^2]] + c0 I` with
/// `sx = (2/d) sin(kx d/2)`. The grid transform of u carries the half-cell
/// offset `exp(i ky d/2)` and that of v `exp(i kx d/2)`, taken out before the
/// solve and put back after it. Both real fields travel in one complex
/// transform (u + i v).
pub(super) struct Preconditioner {
    fft: MixedRadixFft,
    m: usize,
    h0: f64,
    c0: f64,
    /// Per bin `k`: `s = (2/d) sin(pi k/m)`, `cos(pi k/m)` and `sin(pi k/m)`.
    /// The bin is its own wavenumber: a shift by m flips every sign
    /// consistently, so the symbol does not care which period is used.
    modes: Vec<(f64, f64, f64)>,
}

impl Preconditioner {
    /// The inverse for `grid` with viscosity `h0` and drag `c0`. The grid size
    /// must be accepted by [`MixedRadixFft::new`] (checked with the
    /// parameters).
    pub fn new(grid: &SheetGrid, h0: f64, c0: f64) -> Preconditioner {
        let m = grid.m;
        let modes = (0..m)
            .map(|k| {
                let angle = std::f64::consts::PI * k as f64 / m as f64;
                (
                    2.0 / grid.cell_m * libm::sin(angle),
                    libm::cos(angle),
                    libm::sin(angle),
                )
            })
            .collect();
        Preconditioner {
            fft: MixedRadixFft::new(m).expect("the grid size is 2-3-5 smooth"),
            m,
            h0,
            c0,
            modes,
        }
    }
}

impl Precondition for Preconditioner {
    /// `z = P A0^-1 P r`: `P` zeroes the prescribed faces.
    fn apply(&self, r: &[f64], fixed: &[bool], z: &mut [f64]) {
        let m = self.m;
        let (mut re, mut im) = (vec![0.0; m * m], vec![0.0; m * m]);
        for j in 0..m {
            for i in 0..m {
                let (u, v) = (j * 2 * m + i, j * 2 * m + m + i);
                re[j * m + i] = if fixed[u] { 0.0 } else { r[u] };
                im[j * m + i] = if fixed[v] { 0.0 } else { r[v] };
            }
        }
        transform2_rows(&self.fft, m, &mut re, &mut im, false);
        let (mut out_re, mut out_im) = (vec![0.0; m * m], vec![0.0; m * m]);
        for ky in 0..m {
            let (sy, cy, sny) = self.modes[ky];
            for kx in 0..m {
                let (sx, cx, snx) = self.modes[kx];
                let at = ky * m + kx;
                let neg = ((m - ky) % m) * m + (m - kx) % m;
                let (zr, zi, wr, wi) = (re[at], im[at], re[neg], im[neg]);
                // Transforms of u and v from the packed one (u, v are real).
                let ut = (0.5 * (zr + wr), 0.5 * (zi - wi));
                let vt = (0.5 * (zi + wi), -0.5 * (zr - wr));
                // Take the half-cell offsets out: multiply by exp(-i angle).
                let uu = (ut.0 * cy + ut.1 * sny, ut.1 * cy - ut.0 * sny);
                let vv = (vt.0 * cx + vt.1 * snx, vt.1 * cx - vt.0 * snx);
                let a = self.h0 * (4.0 * sx * sx + sy * sy) + self.c0;
                let b = 3.0 * self.h0 * sx * sy;
                let c = self.h0 * (sx * sx + 4.0 * sy * sy) + self.c0;
                let det = a * c - b * b;
                let ra = ((c * uu.0 - b * vv.0) / det, (c * uu.1 - b * vv.1) / det);
                let rb = ((a * vv.0 - b * uu.0) / det, (a * vv.1 - b * uu.1) / det);
                // Put the offsets back, then repack as u + i v.
                let ax = (ra.0 * cy - ra.1 * sny, ra.0 * sny + ra.1 * cy);
                let ay = (rb.0 * cx - rb.1 * snx, rb.0 * snx + rb.1 * cx);
                out_re[at] = ax.0 - ay.1;
                out_im[at] = ax.1 + ay.0;
            }
        }
        transform2_rows(&self.fft, m, &mut out_re, &mut out_im, true);
        for j in 0..m {
            for i in 0..m {
                let (u, v) = (j * 2 * m + i, j * 2 * m + m + i);
                z[u] = if fixed[u] { 0.0 } else { out_re[j * m + i] };
                z[v] = if fixed[v] { 0.0 } else { out_im[j * m + i] };
            }
        }
    }
}

/// How a conjugate-gradient solve ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct CgStats {
    pub iterations: u32,
    /// Residual norm over the right-hand side's norm, on the free faces.
    pub residual: f64,
}

/// The sheet operator with its viscosity, drag and prescribed faces.
pub(super) struct System<'a> {
    pub grid: &'a SheetGrid,
    pub h_c: &'a [f64],
    /// Basal drag per face (Pa s/m), in the layout of a velocity vector.
    pub drag: &'a [f64],
    /// Faces whose velocity is prescribed (same layout as a velocity vector).
    pub fixed: &'a [bool],
}

impl System<'_> {
    fn apply(&self, w: &[f64], out: &mut [f64]) {
        self.grid.apply(self.h_c, self.drag, w, out);
    }

    /// Solves the system on the free faces, warm-started from `w` (whose
    /// prescribed faces hold their values). `Err` carries the stats of a run
    /// that did not reach `tol` in `max_iter` iterations.
    pub fn solve(
        &self,
        pre: &impl Precondition,
        rhs: &[f64],
        w: &mut [f64],
        (tol, max_iter): (f64, u32),
    ) -> Result<CgStats, CgStats> {
        self.solve_to(pre, rhs, w, (tol, 0.0, max_iter))
    }

    /// [`System::solve`] that also stops once the residual has fallen to
    /// `reduce` times the warm start's: a loose solve that still answers a
    /// change of the viscosity (a tolerance on the right-hand side alone can be
    /// met by the warm start before the solve has moved).
    pub fn solve_to(
        &self,
        pre: &impl Precondition,
        rhs: &[f64],
        w: &mut [f64],
        (tol, reduce, max_iter): (f64, f64, u32),
    ) -> Result<CgStats, CgStats> {
        let m = self.grid.m;
        let n = w.len();
        let mut aw = vec![0.0; n];
        // The right-hand side of the free faces: rhs minus the coupling to the
        // prescribed faces.
        let only_fixed: Vec<f64> = (0..n)
            .map(|i| if self.fixed[i] { w[i] } else { 0.0 })
            .collect();
        self.apply(&only_fixed, &mut aw);
        let b: Vec<f64> = (0..n)
            .map(|i| if self.fixed[i] { 0.0 } else { rhs[i] - aw[i] })
            .collect();
        let b_norm = dot(m, &b, &b).sqrt();
        if b_norm == 0.0 {
            for (wi, &fixed) in w.iter_mut().zip(self.fixed.iter()).take(n) {
                if !fixed {
                    *wi = 0.0;
                }
            }
            return Ok(CgStats {
                iterations: 0,
                residual: 0.0,
            });
        }
        self.apply(w, &mut aw);
        let mut r: Vec<f64> = (0..n)
            .map(|i| if self.fixed[i] { 0.0 } else { rhs[i] - aw[i] })
            .collect();
        let mut z = vec![0.0; n];
        pre.apply(&r, self.fixed, &mut z);
        let mut p = z.clone();
        let mut rz = dot(m, &r, &z);
        let mut q = vec![0.0; n];
        let mut stats = CgStats {
            iterations: 0,
            residual: dot(m, &r, &r).sqrt() / b_norm,
        };
        let tol = tol.max(reduce * stats.residual);
        while stats.residual > tol {
            if stats.iterations == max_iter {
                return Err(stats);
            }
            self.apply(&p, &mut q);
            for (qi, &fixed) in q.iter_mut().zip(self.fixed.iter()).take(n) {
                if fixed {
                    *qi = 0.0;
                }
            }
            let curvature = dot(m, &p, &q);
            let alpha = rz / curvature;
            for i in 0..n {
                w[i] += alpha * p[i];
                r[i] -= alpha * q[i];
            }
            pre.apply(&r, self.fixed, &mut z);
            let rz_next = dot(m, &r, &z);
            let beta = rz_next / rz;
            rz = rz_next;
            for i in 0..n {
                p[i] = z[i] + beta * p[i];
            }
            stats.iterations += 1;
            stats.residual = dot(m, &r, &r).sqrt() / b_norm;
        }
        Ok(stats)
    }
}

/// The geometric mean of `h`: the logs summed by rows in row order (a
/// fixed-order reduction), then one `exp`.
fn geometric_mean(m: usize, h: &[f64]) -> f64 {
    let rows = map_ranges(m, |range| {
        range
            .map(|j| (j * m..(j + 1) * m).fold(0.0, |acc, c| acc + libm::log(h[c])))
            .collect()
    });
    libm::exp(rows.iter().fold(0.0, |acc, row| acc + row) / (m * m).max(1) as f64)
}

/// Clamps `h` to `[geo / cap, geo x cap]` round the geometric mean `geo` of
/// `h` itself (the total contrast is then at most `cap^2`; 02.5 Pitfall 3) and
/// returns the share of cells it changed.
///
/// The window follows the sheet of the moment: the indenter rule of the 02.5
/// spike, not the fixed reference its plated runs used.
fn clamp_contrast(m: usize, h: &mut [f64], cap: f64) -> f64 {
    let geo = geometric_mean(m, h);
    let (lo, hi) = (geo / cap, geo * cap);
    let mut clamped = 0usize;
    for x in h.iter_mut() {
        if *x < lo {
            *x = lo;
            clamped += 1;
        } else if *x > hi {
            *x = hi;
            clamped += 1;
        }
    }
    clamped as f64 / h.len().max(1) as f64
}

/// The power-law creep of the sheet: `H = 1/2 B~ E^((1-n)/n)`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Creep {
    pub b_ref: f64,
    pub n_exp: f64,
    pub e_floor: f64,
}

impl Creep {
    /// The viscosity at second strain-rate invariant `E`, floored.
    fn viscosity_at(&self, e2: f64) -> f64 {
        let e2 = e2.max(self.e_floor * self.e_floor);
        if self.n_exp == 3.0 {
            // E^(-2/3) = (E^2)^(-1/3)
            0.5 * self.b_ref / libm::cbrt(e2)
        } else {
            0.5 * self.b_ref * libm::pow(e2.sqrt(), (1.0 - self.n_exp) / self.n_exp)
        }
    }

    /// The viscosity at the anchor strain rate of `rate` (1/s).
    pub fn at_rate(&self, rate: f64) -> f64 {
        self.viscosity_at(rate * rate)
    }

    /// The viscosity of every cell for the velocities `w`:
    /// `E^2 = exx^2 + eyy^2 + ezz^2 + 2 exy^2` with `ezz = -(exx + eyy)` and
    /// `exy^2` averaged from the cell's four nodes.
    pub fn viscosity(&self, grid: &SheetGrid, w: &[f64]) -> Vec<f64> {
        let (m, d) = (grid.m, grid.cell_m);
        let mut h = vec![0.0; m * m];
        fill_runs(
            &mut h,
            m,
            || (),
            |(), j, run| {
                let (jm, jp) = (grid.wrap(j, -1), grid.wrap(j, 1));
                // note: the same shear strain rate as `SheetGrid::apply` computes at
                // a node; two uses, kept apart because the loops differ.
                let node = |i: usize, j: usize, im: usize, jm: usize| {
                    let exy = 0.5
                        * ((w[grid.u_at(i, j)] - w[grid.u_at(i, jm)])
                            + (w[grid.v_at(i, j)] - w[grid.v_at(im, j)]))
                        / d;
                    exy * exy
                };
                for (i, cell) in run.iter_mut().enumerate() {
                    let (im, ip) = (grid.wrap(i, -1), grid.wrap(i, 1));
                    let exx = (w[grid.u_at(ip, j)] - w[grid.u_at(i, j)]) / d;
                    let eyy = (w[grid.v_at(i, jp)] - w[grid.v_at(i, j)]) / d;
                    let ezz = -(exx + eyy);
                    let exy2 = 0.25
                        * (node(i, j, im, jm)
                            + node(ip, j, i, jm)
                            + node(i, jp, im, j)
                            + node(ip, jp, i, j));
                    *cell = self.viscosity_at(exx * exx + eyy * eyy + ezz * ezz + 2.0 * exy2);
                }
            },
        );
        h
    }
}

/// How one power-law solve went.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PicardStats {
    /// Picard passes (linear solves).
    pub passes: u32,
    /// Conjugate-gradient iterations over all passes.
    pub pcg: u32,
    /// Relative residual of the last pass's linear solve.
    pub residual: f64,
    /// Share of cells whose viscosity the last pass clamped.
    pub clamped: f64,
}

/// What constrains or modulates one solve besides the sheet's own settings.
pub(super) struct Constraints<'a> {
    /// Faces whose velocity is prescribed.
    pub fixed: &'a [bool],
    /// Per cell factor on the strength `B~` (1 is the reference strength;
    /// `None` is uniform).
    pub strength: Option<&'a [f64]>,
}

/// The sheet with its rheology and solver settings.
pub(super) struct Sheet {
    pub grid: SheetGrid,
    pub creep: Creep,
    /// Basal drag per face (Pa s/m) and the one value the preconditioner uses.
    drag: Vec<f64>,
    drag_ref: f64,
    pub contrast_cap: f64,
    /// Picard tolerance (a natural-log ratio) and pass cap.
    pub picard: (f64, u32),
    /// Conjugate-gradient tolerance and iteration cap.
    pub pcg: (f64, u32),
    /// Which solver path [`Sheet::solve`] takes.
    pub solver: SheetSolver,
}

impl Sheet {
    pub fn new(grid: SheetGrid, p: &SheetParams) -> Sheet {
        Sheet {
            grid,
            creep: Creep {
                b_ref: p.b_ref,
                n_exp: p.n_exp,
                e_floor: p.e_floor_s,
            },
            drag: vec![p.drag_pa_s_m; 2 * grid.cells()],
            drag_ref: p.drag_pa_s_m,
            contrast_cap: p.contrast_cap,
            picard: (p.picard_tol, p.picard_max),
            pcg: (p.pcg_tol, p.pcg_max),
            solver: p.solver,
        }
    }

    /// The viscosity the Picard passes move toward: the creep viscosity of
    /// the strain rates of `w`, times the strength factor, clamped round its
    /// geometric mean. Returns it and the share of cells the clamp changed.
    fn target_viscosity(&self, cons: &Constraints<'_>, w: &[f64]) -> (Vec<f64>, f64) {
        let mut h_new = self.creep.viscosity(&self.grid, w);
        if let Some(strength) = cons.strength {
            for (x, f) in h_new.iter_mut().zip(strength) {
                *x *= f;
            }
        }
        let clamped = clamp_contrast(self.grid.m, &mut h_new, self.contrast_cap);
        (h_new, clamped)
    }

    /// Solves the power-law sheet for `w` (warm-started, prescribed faces
    /// holding their values) by damped Picard passes on the viscosity `h`
    /// (warm-started, updated in place). Each pass solves the linear sheet
    /// with the clamped `h` and the preconditioner's geometric-mean viscosity,
    /// then moves `ln h` halfway to the viscosity of the new strain rates
    /// (times the strength factor). It stops when no cell's `ln h` would move
    /// by `picard.0`, or after `picard.1` passes. `Err` is the linear solve
    /// that did not converge.
    pub fn solve(
        &self,
        cons: &Constraints<'_>,
        rhs: &[f64],
        w: &mut [f64],
        h: &mut [f64],
    ) -> Result<PicardStats, CgStats> {
        if self.solver == SheetSolver::Multigrid {
            return self.solve_multigrid(cons, rhs, w, h);
        }
        let m = self.grid.m;
        let mut stats = PicardStats {
            passes: 0,
            pcg: 0,
            residual: 0.0,
            clamped: 0.0,
        };
        loop {
            stats.passes += 1;
            let pre = Preconditioner::new(&self.grid, geometric_mean(m, h), self.drag_ref);
            let system = System {
                grid: &self.grid,
                h_c: h,
                drag: &self.drag,
                fixed: cons.fixed,
            };
            let cg = system.solve(&pre, rhs, w, self.pcg)?;
            stats.pcg += cg.iterations;
            stats.residual = cg.residual;
            let (h_new, clamped) = self.target_viscosity(cons, w);
            stats.clamped = clamped;
            let mut change = 0.0f64;
            for (old, new) in h.iter_mut().zip(&h_new) {
                change = change.max(libm::log(new / *old).abs());
                *old = libm::exp(0.5 * (libm::log(*old) + libm::log(*new)));
            }
            if change < self.picard.0 || stats.passes == self.picard.1 {
                return Ok(stats);
            }
        }
    }

    /// The `multigrid` path of [`Sheet::solve`]: the same power-law sheet, the
    /// same viscosity map (creep, strength, clamp) and the same stop (no
    /// cell's `ln h` would move by `picard.0`), but each linear solve is
    /// preconditioned by a multigrid V-cycle of the operator itself, passes far
    /// from the stop are solved loosely (the stopping pass to `pcg.0`), and
    /// the passes are Anderson-accelerated instead of damped by a half.
    fn solve_multigrid(
        &self,
        cons: &Constraints<'_>,
        rhs: &[f64],
        w: &mut [f64],
        h: &mut [f64],
    ) -> Result<PicardStats, CgStats> {
        let m = self.grid.m;
        let mut stats = PicardStats {
            passes: 0,
            pcg: 0,
            residual: 0.0,
            clamped: 0.0,
        };
        let mut anderson = Anderson::default();
        // The last pass's change: a pass far from the stop needs only a loose
        // linear solve; the pass that stops is always solved to `pcg.0`.
        let mut last_change = f64::INFINITY;
        loop {
            stats.passes += 1;
            let far = last_change / (LOOSE_FROM * self.picard.0);
            let reduce = if far > 1.0 {
                (self.pcg.0 * far * far).min(LOOSE_TOL)
            } else {
                0.0
            };
            let pre = Multigrid::new(&self.grid, h, &self.drag, cons.fixed);
            let system = System {
                grid: &self.grid,
                h_c: h,
                drag: &self.drag,
                fixed: cons.fixed,
            };
            let cg = system.solve_to(&pre, rhs, w, (self.pcg.0, reduce, self.pcg.1))?;
            stats.pcg += cg.iterations;
            stats.residual = cg.residual;
            let mut h_new = self.creep.viscosity(&self.grid, w);
            if let Some(strength) = cons.strength {
                for (x, f) in h_new.iter_mut().zip(strength) {
                    *x *= f;
                }
            }
            let geo = geometric_mean(m, &h_new);
            stats.clamped = clamp_contrast(m, &mut h_new, self.contrast_cap);
            // The Picard residual in ln h.
            let x: Vec<f64> = h.iter().map(|v| libm::log(*v)).collect();
            let mut f = vec![0.0; h.len()];
            let mut change = 0.0f64;
            for c in 0..h.len() {
                f[c] = libm::log(h_new[c]) - x[c];
                change = change.max(f[c].abs());
            }
            last_change = change;
            if (change < self.picard.0 && reduce == 0.0) || stats.passes == self.picard.1 {
                // Leave `h` where the damped pass of the default path would.
                for (old, new) in h.iter_mut().zip(&h_new) {
                    *old = libm::exp(0.5 * (libm::log(*old) + libm::log(*new)));
                }
                return Ok(stats);
            }
            let next = anderson.next(m, &x, &f);
            let (lo, hi) = (
                libm::log(geo / self.contrast_cap),
                libm::log(geo * self.contrast_cap),
            );
            for (old, next) in h.iter_mut().zip(&next) {
                *old = libm::exp(next.clamp(lo, hi));
            }
        }
    }
}

/// A pass whose predecessor moved `ln h` by `LOOSE_FROM` times the Picard
/// tolerance or less is solved to the full PCG tolerance; further out it stops
/// once its residual is `pcg_tol` times the square of that move over the warm
/// start's, or [`LOOSE_TOL`] when that is larger than it.
const LOOSE_FROM: f64 = 4.0;
/// The loosest a pass may stop: its residual at 1/100 of the warm start's.
const LOOSE_TOL: f64 = 1e-2;
/// Passes the Anderson acceleration remembers.
const ANDERSON_DEPTH: usize = 3;
/// The share of the Picard residual each Anderson step mixes in: undamped. The
/// Picard map of an n = 3 sheet contracts by at most (n - 1)/n = 2/3, so the
/// half step of the default path only slows it (measured at 384 / cap 100: 7-8
/// passes a warm solve against 11 at 0.5 and depth 5).
const ANDERSON_MIXING: f64 = 1.0;

/// Anderson acceleration of the fixed point `x = g(x)` in `ln h` (type II,
/// least squares on the last [`ANDERSON_DEPTH`] residual differences, by the
/// normal equations in a fixed order).
#[derive(Default)]
struct Anderson {
    last: Option<(Vec<f64>, Vec<f64>)>,
    dx: Vec<Vec<f64>>,
    df: Vec<Vec<f64>>,
}

impl Anderson {
    /// The next iterate from `x` and its residual `f = g(x) - x` (per cell).
    fn next(&mut self, m: usize, x: &[f64], f: &[f64]) -> Vec<f64> {
        if let Some((xl, fl)) = self.last.take() {
            if self.dx.len() == ANDERSON_DEPTH {
                self.dx.remove(0);
                self.df.remove(0);
            }
            self.dx
                .push(x.iter().zip(&xl).map(|(a, b)| a - b).collect());
            self.df
                .push(f.iter().zip(&fl).map(|(a, b)| a - b).collect());
        }
        self.last = Some((x.to_vec(), f.to_vec()));
        let mut next: Vec<f64> = x
            .iter()
            .zip(f)
            .map(|(x, f)| x + ANDERSON_MIXING * f)
            .collect();
        let k = self.df.len();
        if k == 0 {
            return next;
        }
        let mut gram = vec![0.0; k * k];
        for a in 0..k {
            for b in 0..k {
                gram[a * k + b] = cell_dot(m, &self.df[a], &self.df[b]);
            }
        }
        let trace = (0..k).fold(0.0, |acc, a| acc + gram[a * k + a]);
        for a in 0..k {
            gram[a * k + a] += 1e-10 * trace;
        }
        let rhs: Vec<f64> = self.df.iter().map(|d| cell_dot(m, d, f)).collect();
        let Some(gamma) = Lu::factor(gram, k).map(|lu| lu.solve(&rhs)) else {
            self.dx.clear();
            self.df.clear();
            return next;
        };
        for (g, (dx, df)) in gamma.iter().zip(self.dx.iter().zip(&self.df)) {
            for (n, (a, b)) in next.iter_mut().zip(dx.iter().zip(df)) {
                *n -= g * (a + ANDERSON_MIXING * b);
            }
        }
        next
    }
}

/// `a . b` over two cell fields: one partial per row, summed in row order.
fn cell_dot(m: usize, a: &[f64], b: &[f64]) -> f64 {
    let rows = map_ranges(m, |range| {
        range
            .map(|j| {
                a[j * m..(j + 1) * m]
                    .iter()
                    .zip(&b[j * m..(j + 1) * m])
                    .fold(0.0, |acc, (x, y)| acc + x * y)
            })
            .collect()
    });
    rows.iter().fold(0.0, |acc, row| acc + row)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::sheet::test_support::{random, random_lognormal};

    #[test]
    fn preconditioner_inverts_the_constant_operator() {
        let (h0, c0) = (3e26, 6.7e14);
        for m in [64, 96] {
            let g = SheetGrid::new(m, m as f64 * 20_000.0);
            let w = random(2 * g.cells(), m as u64);
            let mut aw = vec![0.0; w.len()];
            g.apply(&vec![h0; g.cells()], &vec![c0; w.len()], &w, &mut aw);
            let mut back = vec![0.0; w.len()];
            Preconditioner::new(&g, h0, c0).apply(&aw, &vec![false; w.len()], &mut back);
            let err = back
                .iter()
                .zip(&w)
                .fold(0.0f64, |e, (a, b)| e.max((a - b).abs()));
            assert!(err < 1e-12, "m = {m}: max error {err}");
        }
    }

    #[test]
    fn cg_recovers_a_known_field() {
        let m = 32;
        let g = SheetGrid::new(m, m as f64 * 20_000.0);
        let n = 2 * g.cells();
        let h = random_lognormal(g.cells(), 7, 0.5, 3e26);
        let truth = random(n, 8);
        // Every seventh face is prescribed, plus a block of them.
        let fixed: Vec<bool> = (0..n)
            .map(|i| i % 7 == 0 || (i % (2 * m) < 6 && i < 8 * 2 * m))
            .collect();
        let mut rhs = vec![0.0; n];
        let drag = vec![6.7e14; n];
        g.apply(&h, &drag, &truth, &mut rhs);
        let mut w: Vec<f64> = (0..n)
            .map(|i| if fixed[i] { truth[i] } else { 0.0 })
            .collect();
        let system = System {
            grid: &g,
            h_c: &h,
            drag: &drag,
            fixed: &fixed,
        };
        let pre = Preconditioner::new(&g, 3e26, 6.7e14);
        let stats = system
            .solve(&pre, &rhs, &mut w, (1e-10, 500))
            .expect("converges");
        assert!(stats.residual <= 1e-10, "{stats:?}");
        let err = w
            .iter()
            .zip(&truth)
            .fold(0.0f64, |e, (a, b)| e.max((a - b).abs()));
        assert!(err < 1e-6, "max error {err}");
    }

    #[test]
    fn multigrid_cg_recovers_a_known_field_with_prescribed_faces() {
        let m = 32;
        let g = SheetGrid::new(m, m as f64 * 20_000.0);
        let n = 2 * g.cells();
        let h = random_lognormal(g.cells(), 7, 0.5, 3e26);
        let truth = random(n, 8);
        let fixed: Vec<bool> = (0..n)
            .map(|i| i % 7 == 0 || (i % (2 * m) < 6 && i < 8 * 2 * m))
            .collect();
        let mut rhs = vec![0.0; n];
        let drag = vec![6.7e14; n];
        g.apply(&h, &drag, &truth, &mut rhs);
        let mut w: Vec<f64> = (0..n)
            .map(|i| if fixed[i] { truth[i] } else { 0.0 })
            .collect();
        let system = System {
            grid: &g,
            h_c: &h,
            drag: &drag,
            fixed: &fixed,
        };
        let pre = Multigrid::new(&g, &h, &drag, &fixed);
        let stats = system
            .solve(&pre, &rhs, &mut w, (1e-10, 200))
            .expect("converges");
        let err = w
            .iter()
            .zip(&truth)
            .fold(0.0f64, |e, (a, b)| e.max((a - b).abs()));
        assert!(err < 1e-6, "max error {err} after {stats:?}");
    }

    #[test]
    fn row_parallel_fft_matches_transform2_bit_for_bit() {
        let m = 384;
        let fft = MixedRadixFft::new(m).expect("smooth");
        let (re0, im0) = (random(m * m, 11), random(m * m, 12));
        for inverse in [false, true] {
            let (mut re, mut im) = (re0.clone(), im0.clone());
            fft.transform2(&mut re, &mut im, inverse);
            for threads in [1, 3] {
                crate::par::set_threads(threads);
                let (mut pre, mut pim) = (re0.clone(), im0.clone());
                transform2_rows(&fft, m, &mut pre, &mut pim, inverse);
                assert!(
                    pre == re && pim == im,
                    "inverse {inverse}, {threads} threads: bits differ"
                );
            }
        }
        crate::par::set_threads(1);
    }

    #[test]
    fn manufactured_solution_converges() {
        // u = U sin(kx) cos(ky), v = U cos(kx) sin(ky) under H = H0 (1 + e cos(k (x + y))):
        // the continuum right-hand side is -div S + C w worked out by hand.
        let (side, h0, c, eps, amp) = (4.0e6, 3e26, 6.7e14, 0.5, 1e-9);
        let k = std::f64::consts::TAU / side;
        let h_at = |x: f64, y: f64| h0 * (1.0 + eps * libm::cos(k * (x + y)));
        let dh = |x: f64, y: f64| -h0 * eps * k * libm::sin(k * (x + y));
        let errors: Vec<f64> = [32usize, 64, 128]
            .into_iter()
            .map(|m| {
                let g = SheetGrid::new(m, side);
                let d = g.cell_m;
                let n = 2 * g.cells();
                let mut h = vec![0.0; g.cells()];
                let (mut rhs, mut exact) = (vec![0.0; n], vec![0.0; n]);
                for j in 0..m {
                    for i in 0..m {
                        h[j * m + i] = h_at((i as f64 + 0.5) * d, (j as f64 + 0.5) * d);
                        let (x, y) = (i as f64 * d, (j as f64 + 0.5) * d);
                        let (sx, cx, sy, cy) = (
                            libm::sin(k * x),
                            libm::cos(k * x),
                            libm::sin(k * y),
                            libm::cos(k * y),
                        );
                        exact[g.u_at(i, j)] = amp * sx * cy;
                        rhs[g.u_at(i, j)] = amp
                            * (-6.0 * k * dh(x, y) * cx * cy
                                + 8.0 * k * k * h_at(x, y) * sx * cy
                                + 2.0 * k * dh(x, y) * sx * sy
                                + c * sx * cy);
                        let (x, y) = ((i as f64 + 0.5) * d, j as f64 * d);
                        let (sx, cx, sy, cy) = (
                            libm::sin(k * x),
                            libm::cos(k * x),
                            libm::sin(k * y),
                            libm::cos(k * y),
                        );
                        exact[g.v_at(i, j)] = amp * cx * sy;
                        rhs[g.v_at(i, j)] = amp
                            * (-6.0 * k * dh(x, y) * cx * cy
                                + 8.0 * k * k * h_at(x, y) * cx * sy
                                + 2.0 * k * dh(x, y) * sx * sy
                                + c * cx * sy);
                    }
                }
                let fixed = vec![false; n];
                let drag = vec![c; n];
                let system = System {
                    grid: &g,
                    h_c: &h,
                    drag: &drag,
                    fixed: &fixed,
                };
                let mut w = vec![0.0; n];
                let pre = Preconditioner::new(&g, geometric_mean(m, &h), c);
                system
                    .solve(&pre, &rhs, &mut w, (1e-13, 500))
                    .expect("converges");
                let err: f64 = w.iter().zip(&exact).map(|(a, b)| (a - b) * (a - b)).sum();
                let norm: f64 = exact.iter().map(|b| b * b).sum();
                (err / norm).sqrt()
            })
            .collect();
        for pair in errors.windows(2) {
            let ratio = pair[0] / pair[1];
            assert!(
                (3.5..=4.5).contains(&ratio),
                "error ratio {ratio} (errors {errors:?})"
            );
        }
    }

    fn creep() -> Creep {
        Creep {
            b_ref: 5.5e17,
            n_exp: 3.0,
            e_floor: 1e-18,
        }
    }

    #[test]
    fn power_law_viscosity_matches_the_analytic_value() {
        let m = 16;
        let g = SheetGrid::new(m, m as f64 * 20_000.0);
        let e = 3e-15;
        // Pure shear exx = e, eyy = -e, away from the wrap seam.
        let mut w = vec![0.0; 2 * g.cells()];
        for j in 0..m {
            for i in 0..m {
                w[g.u_at(i, j)] = e * i as f64 * g.cell_m;
                w[g.v_at(i, j)] = -e * j as f64 * g.cell_m;
            }
        }
        let h = creep().viscosity(&g, &w);
        let want = 0.5 * 5.5e17 * libm::pow(std::f64::consts::SQRT_2 * e, -2.0 / 3.0);
        for j in 2..m - 2 {
            for i in 2..m - 2 {
                assert!(
                    (h[j * m + i] - want).abs() <= 1e-12 * want,
                    "cell ({i}, {j}): {} vs {want}",
                    h[j * m + i]
                );
            }
        }
        // At rest the floor applies.
        let rest = creep().viscosity(&g, &vec![0.0; 2 * g.cells()]);
        let floor = 0.5 * 5.5e17 * libm::pow(1e-18, -2.0 / 3.0);
        assert!(rest.iter().all(|x| (x - floor).abs() <= 1e-12 * floor));
    }

    #[test]
    fn the_clamp_bounds_the_contrast() {
        let m = 32;
        let cap = 10.0;
        let mut h = random_lognormal(m * m, 5, 4.0, 1e27);
        let share = clamp_contrast(m, &mut h, cap);
        let (lo, hi) = h
            .iter()
            .fold((f64::MAX, 0.0f64), |(lo, hi), x| (lo.min(*x), hi.max(*x)));
        assert!(share > 0.0, "a lognormal of sigma 4 needs clamping");
        assert!(hi / lo <= cap * cap * (1.0 + 1e-12), "contrast {}", hi / lo);
    }

    #[test]
    fn the_strength_factor_scales_the_viscosity_the_passes_move_to() {
        // A uniform pure shear and a strength map of 1 and 0.2: away from the
        // wrap seam the target viscosity of a weak cell is 0.2 times a strong
        // one's (both inside the window of cap 10).
        let m = 16;
        let g = SheetGrid::new(m, m as f64 * 20_000.0);
        let sheet = Sheet::new(g, &SheetParams::default());
        let e = 3e-15;
        let mut w = vec![0.0; 2 * g.cells()];
        for j in 0..m {
            for i in 0..m {
                w[g.u_at(i, j)] = e * i as f64 * g.cell_m;
                w[g.v_at(i, j)] = -e * j as f64 * g.cell_m;
            }
        }
        let strength: Vec<f64> = (0..g.cells())
            .map(|c| if c % m < m / 2 { 1.0 } else { 0.2 })
            .collect();
        let fixed = vec![false; 2 * g.cells()];
        let cons = Constraints {
            fixed: &fixed,
            strength: Some(&strength),
        };
        let (h, _) = sheet.target_viscosity(&cons, &w);
        let (strong, weak) = (h[5 * m + 4], h[5 * m + 12]);
        assert!(
            (weak / strong - 0.2).abs() <= 1e-12,
            "{weak} / {strong} = {}",
            weak / strong
        );
    }
}
