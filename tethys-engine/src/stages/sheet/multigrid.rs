//! A geometric multigrid V-cycle for the sheet operator: the preconditioner of
//! the `multigrid` solver path (02.5 Extension Gate B).
//!
//! The fine level is the operator of [`SheetGrid::apply`] assembled as a sparse
//! matrix from its energy form (per cell `2 H (2 exx^2 + 2 exx eyy + 2 eyy^2)`,
//! per node `4 H_node exy^2`, plus the drag), so it is the same symmetric
//! matrix. Coarse levels halve the grid and are Galerkin products `P^T A P`
//! with a prolongation that is linear across a face's normal and 3/4, 1/4 along
//! it, so translations and rotations pass to the coarse grids exactly. Each
//! level smooths with one weighted Jacobi step (symmetric, no ordering), the
//! coarsest level is solved densely, and the cycle is symmetric positive
//! definite, as conjugate gradients need.
//!
//! Prescribed faces are decoupled: each keeps only its diagonal entry, and
//! the coarse grids see it as a wall.
//!
//! Every reduction is in a fixed order and each row is computed on its own,
//! so the result does not depend on the thread count.

use super::grid::SheetGrid;
use super::solver::Precondition;
use crate::par::map_ranges;
use crate::stages::tectonics::mantle::Lu;

/// Rows per unit of parallel work.
const CHUNK: usize = 2048;
/// Matrices with fewer rows multiply on one thread.
const PARALLEL_ROWS: usize = 32_768;
/// The smoother damps the part of the spectrum above `lambda_max /
/// SMOOTH_RANGE`: the curl modes of the operator are four times softer than its
/// divergence modes (`H (lap u + 3 grad div u)`), so the high frequencies span
/// about 16. One weighted Jacobi step was the fastest smoother at 384 / cap 100
/// (02.5-SPIKE.md "Extension Gate B"): Chebyshev polynomials of degree 2 and 4
/// cut the iterations less than they add to each.
const SMOOTH_RANGE: f64 = 16.0;
/// The coarsest grid has at most this many cells a side (solved densely).
const COARSEST_CELLS: usize = 16;

/// Whether a grid of `m` cells halves down to a coarsest grid the dense solve
/// can take.
pub(super) fn grid_supported(m: usize) -> bool {
    let mut m = m;
    while m > COARSEST_CELLS && m.is_multiple_of(2) {
        m /= 2;
    }
    (3..=COARSEST_CELLS).contains(&m)
}

/// A square sparse matrix in compressed rows, columns ascending in each row.
struct Csr {
    rows: usize,
    ptr: Vec<usize>,
    col: Vec<u32>,
    val: Vec<f64>,
}

/// A dense accumulator for one row at a time.
struct Row {
    val: Vec<f64>,
    seen: Vec<bool>,
    touched: Vec<u32>,
}

impl Row {
    fn new(cols: usize) -> Row {
        Row {
            val: vec![0.0; cols],
            seen: vec![false; cols],
            touched: Vec::new(),
        }
    }

    fn add(&mut self, c: usize, v: f64) {
        if !self.seen[c] {
            self.seen[c] = true;
            self.touched.push(c as u32);
        }
        self.val[c] += v;
    }

    /// Appends the row in ascending column order and clears the accumulator.
    fn drain(&mut self, col: &mut Vec<u32>, val: &mut Vec<f64>) -> usize {
        self.touched.sort_unstable();
        let len = self.touched.len();
        for &c in &self.touched {
            col.push(c);
            val.push(self.val[c as usize]);
            self.val[c as usize] = 0.0;
            self.seen[c as usize] = false;
        }
        self.touched.clear();
        len
    }
}

impl Csr {
    /// The matrix whose row `r` is what `fill(r, row)` adds to the accumulator,
    /// `cols` columns wide. Rows are built in chunks over threads and joined in
    /// row order.
    fn from_rows(rows: usize, cols: usize, fill: impl Fn(usize, &mut Row) + Sync) -> Csr {
        let chunks = rows.div_ceil(CHUNK);
        let parts = map_ranges(chunks, |range| {
            let mut row = Row::new(cols);
            range
                .map(|k| {
                    let (mut lens, mut col, mut val) = (Vec::new(), Vec::new(), Vec::new());
                    for r in k * CHUNK..((k + 1) * CHUNK).min(rows) {
                        fill(r, &mut row);
                        lens.push(row.drain(&mut col, &mut val));
                    }
                    (lens, col, val)
                })
                .collect()
        });
        let mut ptr = Vec::with_capacity(rows + 1);
        ptr.push(0);
        let (mut col, mut val) = (Vec::new(), Vec::new());
        for (lens, c, v) in parts {
            for len in lens {
                ptr.push(ptr.last().copied().unwrap_or(0) + len);
            }
            col.extend(c);
            val.extend(v);
        }
        Csr {
            rows,
            ptr,
            col,
            val,
        }
    }

    #[inline]
    fn row(&self, r: usize) -> (&[u32], &[f64]) {
        let span = self.ptr[r]..self.ptr[r + 1];
        (&self.col[span.clone()], &self.val[span])
    }

    /// `A x`, each row summed in column order (on one thread for a small
    /// matrix, where spawning threads costs more than the rows).
    fn mul(&self, x: &[f64]) -> Vec<f64> {
        let rows = |range: std::ops::Range<usize>| -> Vec<f64> {
            let span = self.ptr[range.start]..self.ptr[range.end];
            let (col, val) = (&self.col[span.clone()], &self.val[span.clone()]);
            let mut out = Vec::with_capacity(range.len());
            for w in self.ptr[range.start..=range.end].windows(2) {
                let (a, b) = (w[0] - span.start, w[1] - span.start);
                out.push(
                    col[a..b]
                        .iter()
                        .zip(&val[a..b])
                        .fold(0.0, |acc, (&c, v)| acc + v * x[c as usize]),
                );
            }
            out
        };
        if self.rows < PARALLEL_ROWS {
            rows(0..self.rows)
        } else {
            map_ranges(self.rows, rows)
        }
    }

    /// The transpose, built in one serial pass (fixed order).
    fn transpose(&self, cols: usize) -> Csr {
        let mut count = vec![0usize; cols + 1];
        for &c in &self.col {
            count[c as usize + 1] += 1;
        }
        for k in 0..cols {
            count[k + 1] += count[k];
        }
        let ptr = count.clone();
        let mut next = count;
        let (mut col, mut val) = (vec![0u32; self.col.len()], vec![0.0; self.val.len()]);
        for r in 0..self.rows {
            let (c, v) = self.row(r);
            for (&c, &v) in c.iter().zip(v) {
                let at = next[c as usize];
                col[at] = r as u32;
                val[at] = v;
                next[c as usize] += 1;
            }
        }
        Csr {
            rows: cols,
            ptr,
            col,
            val,
        }
    }

    /// `self * other`, where `other` has `cols` columns.
    fn times(&self, other: &Csr, cols: usize) -> Csr {
        Csr::from_rows(self.rows, cols, |r, row| {
            let (c, v) = self.row(r);
            for (&k, &a) in c.iter().zip(v) {
                let (oc, ov) = other.row(k as usize);
                for (&j, &b) in oc.iter().zip(ov) {
                    row.add(j as usize, a * b);
                }
            }
        })
    }

    /// The diagonal entry of every row (zero when absent).
    fn diagonal(&self) -> Vec<f64> {
        (0..self.rows)
            .map(|r| {
                let (c, v) = self.row(r);
                c.iter()
                    .zip(v)
                    .find(|(c, _)| **c as usize == r)
                    .map_or(0.0, |(_, v)| *v)
            })
            .collect()
    }
}

/// The sheet operator of `grid` with cell viscosity `h` and face drag `drag`,
/// as a matrix; a `fixed` face keeps only its diagonal entry and drops out of
/// every other row.
fn assemble(grid: &SheetGrid, h: &[f64], drag: &[f64], fixed: &[bool]) -> Csr {
    let (m, d) = (grid.m, grid.cell_m);
    let n = 2 * m * m;
    let inv_d2 = 1.0 / (d * d);
    // note: the node viscosity of `SheetGrid::apply` (mean of the four cells
    // round the south-west node of cell (i, j)); two uses, kept apart because
    // one is a stencil and the other a matrix.
    let node = |i: usize, j: usize| {
        let (im, jm) = (grid.wrap(i, -1), grid.wrap(j, -1));
        0.25 * (h[jm * m + im] + h[jm * m + i] + h[j * m + im] + h[j * m + i]) * inv_d2
    };
    let cell = |i: usize, j: usize| 2.0 * h[j * m + i] * inv_d2;
    Csr::from_rows(n, n, |r, row| {
        let (j, k) = (r / (2 * m), r % (2 * m));
        let mut put = |c: usize, v: f64| {
            if c == r || !(fixed[r] || fixed[c]) {
                row.add(c, v);
            }
        };
        if k < m {
            // The x velocity on the west face of cell (i, j).
            let i = k;
            let (im, ip, jp, jm) = (
                grid.wrap(i, -1),
                grid.wrap(i, 1),
                grid.wrap(j, 1),
                grid.wrap(j, -1),
            );
            let (ka, kb) = (cell(i, j), cell(im, j));
            let (na, nb) = (node(i, j), node(i, jp));
            put(r, 2.0 * ka + 2.0 * kb + na + nb + drag[r]);
            put(grid.u_at(ip, j), -2.0 * ka);
            put(grid.u_at(im, j), -2.0 * kb);
            put(grid.u_at(i, jm), -na);
            put(grid.u_at(i, jp), -nb);
            put(grid.v_at(i, j), ka + na);
            put(grid.v_at(i, jp), -ka - nb);
            put(grid.v_at(im, j), -kb - na);
            put(grid.v_at(im, jp), kb + nb);
        } else {
            // The y velocity on the south face of cell (i, j).
            let i = k - m;
            let (im, ip, jp, jm) = (
                grid.wrap(i, -1),
                grid.wrap(i, 1),
                grid.wrap(j, 1),
                grid.wrap(j, -1),
            );
            let (ka, kb) = (cell(i, j), cell(i, jm));
            let (na, nb) = (node(i, j), node(ip, j));
            put(r, 2.0 * ka + 2.0 * kb + na + nb + drag[r]);
            put(grid.v_at(i, jp), -2.0 * ka);
            put(grid.v_at(i, jm), -2.0 * kb);
            put(grid.v_at(im, j), -na);
            put(grid.v_at(ip, j), -nb);
            put(grid.u_at(i, j), ka + na);
            put(grid.u_at(ip, j), -ka - nb);
            put(grid.u_at(i, jm), -kb - na);
            put(grid.u_at(ip, jm), kb + nb);
        }
    })
}

/// The prolongation from the grid of `m / 2` cells to the grid of `m` cells
/// (`2 m^2` rows, `m^2 / 2` columns): across a face linear (the coarse face
/// itself, or the mean of the two either side), along it 3/4 of the nearer
/// coarse face and 1/4 of the next. A `dead` fine face (prescribed, or cut off
/// on a finer level) takes nothing, so the coarse grids see it as a wall.
fn prolongation(m: usize, dead: &[bool]) -> Csr {
    let mc = m / 2;
    let coarse = SheetGrid::new(mc, 1.0);
    let wrap = |i: usize, delta: isize| coarse.wrap(i, delta);
    let across = |i: usize| -> [(usize, f64); 2] {
        if i.is_multiple_of(2) {
            [(i / 2, 1.0), (i / 2, 0.0)]
        } else {
            [(i / 2, 0.5), (wrap(i / 2, 1), 0.5)]
        }
    };
    let along = |j: usize| -> [(usize, f64); 2] {
        if j.is_multiple_of(2) {
            [(j / 2, 0.75), (wrap(j / 2, -1), 0.25)]
        } else {
            [(j / 2, 0.75), (wrap(j / 2, 1), 0.25)]
        }
    };
    Csr::from_rows(2 * m * m, 2 * mc * mc, |r, row| {
        if dead[r] {
            return;
        }
        let (j, k) = (r / (2 * m), r % (2 * m));
        for (ci, wi) in if k < m { across(k) } else { along(k - m) } {
            for (cj, wj) in if k < m { along(j) } else { across(j) } {
                if wi * wj != 0.0 {
                    let c = if k < m {
                        coarse.u_at(ci, cj)
                    } else {
                        coarse.v_at(ci, cj)
                    };
                    row.add(c, wi * wj);
                }
            }
        }
    })
}

/// One level of the hierarchy.
struct Level {
    a: Csr,
    inv_diag: Vec<f64>,
    /// An upper bound on the largest eigenvalue of `D^-1 A` (Gershgorin).
    lambda_max: f64,
    /// The prolongation from the next coarser level and its transpose.
    p: Option<(Csr, Csr)>,
}

impl Level {
    fn new(a: Csr) -> Level {
        let diag = a.diagonal();
        let lambda_max = (0..a.rows)
            .map(|r| {
                let (_, v) = a.row(r);
                v.iter().fold(0.0, |acc, x| acc + x.abs()) / diag[r]
            })
            .fold(0.0f64, f64::max);
        Level {
            inv_diag: diag.iter().map(|x| 1.0 / x).collect(),
            lambda_max,
            a,
            p: None,
        }
    }

    /// One Jacobi step on `A x = b` from `x` (zero when `cold`), weighted so
    /// it damps the spectrum `[lambda_max / SMOOTH_RANGE, lambda_max]` of
    /// `D^-1 A`: symmetric, and every row on its own.
    fn smooth(&self, b: &[f64], x: &mut [f64], cold: bool) {
        let weight = 2.0 / (self.lambda_max * (1.0 + 1.0 / SMOOTH_RANGE));
        if cold {
            for ((x, b), inv) in x.iter_mut().zip(b).zip(&self.inv_diag) {
                *x = weight * inv * b;
            }
            return;
        }
        let ax = self.a.mul(x);
        for (((x, b), a), inv) in x.iter_mut().zip(b).zip(&ax).zip(&self.inv_diag) {
            *x += weight * inv * (b - a);
        }
    }
}

/// The V-cycle preconditioner of one linear sheet operator.
pub(super) struct Multigrid {
    levels: Vec<Level>,
    coarsest: Lu,
}

impl Multigrid {
    /// The hierarchy for the operator of `grid` with viscosity `h`, drag `drag`
    /// and `fixed` faces. The grid must pass [`grid_supported`].
    pub fn new(grid: &SheetGrid, h: &[f64], drag: &[f64], fixed: &[bool]) -> Multigrid {
        let mut levels = vec![Level::new(assemble(grid, h, drag, fixed))];
        let mut dead = fixed.to_vec();
        let mut m = grid.m;
        while m > COARSEST_CELLS && m.is_multiple_of(2) {
            let p = prolongation(m, &dead);
            let mc = m / 2;
            let nc = 2 * mc * mc;
            let pt = p.transpose(nc);
            let fine = levels.last_mut().expect("at least the fine level");
            let ap = fine.a.times(&p, nc);
            let mut coarse = pt.times(&ap, nc);
            // A coarse face that interpolates only onto dead faces has an empty
            // row and column: it gets a unit diagonal and is dead below.
            dead = (0..nc)
                .map(|r| coarse.ptr[r] == coarse.ptr[r + 1])
                .collect();
            if dead.iter().any(|&d| d) {
                coarse = Csr::from_rows(nc, nc, |r, row| {
                    let (c, v) = coarse.row(r);
                    for (&c, &v) in c.iter().zip(v) {
                        row.add(c as usize, v);
                    }
                    if dead[r] {
                        row.add(r, 1.0);
                    }
                });
            }
            fine.p = Some((p, pt));
            levels.push(Level::new(coarse));
            m = mc;
        }
        let last = &levels.last().expect("at least the fine level").a;
        let n = last.rows;
        let mut dense = vec![0.0; n * n];
        for r in 0..n {
            let (c, v) = last.row(r);
            for (&c, &v) in c.iter().zip(v) {
                dense[r * n + c as usize] = v;
            }
        }
        let coarsest = Lu::factor(dense, n).expect("the coarsest operator is positive definite");
        Multigrid { levels, coarsest }
    }

    fn cycle(&self, k: usize, b: &[f64]) -> Vec<f64> {
        let level = &self.levels[k];
        let Some((p, pt)) = &level.p else {
            return self.coarsest.solve(b);
        };
        let mut x = vec![0.0; b.len()];
        level.smooth(b, &mut x, true);
        let ax = level.a.mul(&x);
        let r: Vec<f64> = b.iter().zip(&ax).map(|(b, a)| b - a).collect();
        let correction = p.mul(&self.cycle(k + 1, &pt.mul(&r)));
        for (x, c) in x.iter_mut().zip(&correction) {
            *x += c;
        }
        level.smooth(b, &mut x, false);
        x
    }
}

impl Precondition for Multigrid {
    /// `z = F V F r`: one V-cycle with `F` zeroing the prescribed faces.
    fn apply(&self, r: &[f64], fixed: &[bool], z: &mut [f64]) {
        let b: Vec<f64> = r
            .iter()
            .zip(fixed)
            .map(|(r, f)| if *f { 0.0 } else { *r })
            .collect();
        let x = self.cycle(0, &b);
        for ((z, x), f) in z.iter_mut().zip(&x).zip(fixed) {
            *z = if *f { 0.0 } else { *x };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::sheet::test_support::{random, random_lognormal};

    #[test]
    fn the_assembled_matrix_is_the_operator() {
        let g = SheetGrid::new(24, 24.0 * 20_000.0);
        let n = 2 * g.cells();
        let h = random_lognormal(g.cells(), 1, 2.0, 1e26);
        let drag: Vec<f64> = random(n, 2).iter().map(|x| 7e14 * (1.5 + x)).collect();
        let w = random(n, 3);
        let mut want = vec![0.0; n];
        g.apply(&h, &drag, &w, &mut want);
        let got = assemble(&g, &h, &drag, &vec![false; n]).mul(&w);
        let scale = want.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        let err = got
            .iter()
            .zip(&want)
            .fold(0.0f64, |m, (a, b)| m.max((a - b).abs()));
        assert!(err <= 1e-12 * scale, "max error {err} of {scale}");
    }

    #[test]
    fn prolongation_carries_rigid_motions_exactly() {
        let (m, mc) = (32, 16);
        let p = prolongation(m, &vec![false; 2 * m * m]);
        let (fine, coarse) = (SheetGrid::new(m, 1.0), SheetGrid::new(mc, 1.0));
        // A rotation about (16, 16) in fine cell units, u = -(y - 16), v = x - 16,
        // sampled where each grid keeps its faces; checked away from the wrap
        // (the prolongation is periodic, a rotation is not).
        let mut wc = vec![0.0; 2 * coarse.cells()];
        for j in 0..mc {
            for i in 0..mc {
                wc[coarse.u_at(i, j)] = -(2.0 * j as f64 + 1.0 - 16.0);
                wc[coarse.v_at(i, j)] = 2.0 * i as f64 + 1.0 - 16.0;
            }
        }
        let wf = p.mul(&wc);
        for j in 2..m - 2 {
            for i in 2..m - 2 {
                let u = -(j as f64 + 0.5 - 16.0);
                let v = i as f64 + 0.5 - 16.0;
                for (f, want) in [(fine.u_at(i, j), u), (fine.v_at(i, j), v)] {
                    assert!(
                        (wf[f] - want).abs() < 1e-12,
                        "face {f}: {} vs {want}",
                        wf[f]
                    );
                }
            }
        }
    }

    #[test]
    fn the_v_cycle_is_symmetric_and_reduces_the_error() {
        let g = SheetGrid::new(64, 64.0 * 20_000.0);
        let n = 2 * g.cells();
        let h = random_lognormal(g.cells(), 4, 0.5, 3e26);
        let drag = vec![2.7e15; n];
        let fixed = vec![false; n];
        let mg = Multigrid::new(&g, &h, &drag, &fixed);
        let (x, y) = (random(n, 5), random(n, 6));
        let (mut mx, mut my) = (vec![0.0; n], vec![0.0; n]);
        mg.apply(&x, &fixed, &mut mx);
        mg.apply(&y, &fixed, &mut my);
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let (xy, yx) = (dot(&x, &my), dot(&y, &mx));
        assert!(
            (xy - yx).abs() <= 1e-9 * xy.abs().max(yx.abs()),
            "{xy} vs {yx}"
        );
        assert!(dot(&x, &mx) > 0.0);
        // As a stationary solver: ten cycles shrink the residual of a random system
        // by 20 (one Jacobi step a side is a weak smoother; inside CG it is fast).
        let a = assemble(&g, &h, &drag, &fixed);
        let b = random(n, 7);
        let mut u = vec![0.0; n];
        for _ in 0..10 {
            let au = a.mul(&u);
            let r: Vec<f64> = b.iter().zip(&au).map(|(b, a)| b - a).collect();
            let mut e = vec![0.0; n];
            mg.apply(&r, &fixed, &mut e);
            for (u, e) in u.iter_mut().zip(&e) {
                *u += e;
            }
        }
        let au = a.mul(&u);
        let res = b
            .iter()
            .zip(&au)
            .map(|(b, a)| (b - a) * (b - a))
            .sum::<f64>()
            .sqrt();
        let norm = dot(&b, &b).sqrt();
        assert!(res < 0.05 * norm, "residual {res} of {norm}");
    }

    #[test]
    fn grids_that_halve_to_a_small_coarsest_grid_are_supported() {
        assert!(grid_supported(384) && grid_supported(512) && grid_supported(48));
        assert!(!grid_supported(375) && !grid_supported(360));
    }
}
