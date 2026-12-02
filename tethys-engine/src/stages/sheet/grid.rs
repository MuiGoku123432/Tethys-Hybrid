//! The staggered, energy-consistent thin-sheet operator on the wrapped grid
//! (RESEARCH "Discretisation").
//!
//! An `m x m` periodic grid of square cells of side `cell_m`. The x velocity
//! `u` sits on the west face of each cell, the y velocity `v` on its south
//! face, the effective viscosity `H` at cell centres and the shear stress at
//! the south-west node of each cell. A velocity field is one vector of
//! `2 m^2` values in row runs `[u row j | v row j]`, so a run is the unit of
//! parallel work and of the fixed-order dot products.
//!
//! The operator is the exact transpose of the strain map applied to the
//! stresses `Sxx = 2 H (2 exx + eyy)`, `Syy = 2 H (exx + 2 eyy)`,
//! `Sxy = 2 H exy`: the force balance with England and McKenzie's 1983
//! correction, `d_j T_ij + d_i T_kk`, whose Newtonian form is
//! `H (lap u + 3 grad div u)`. It is symmetric, and with a drag term `C w` it
//! is positive definite on the torus.

use crate::par::fill_runs;

/// An `m x m` wrapped sheet grid.
#[derive(Debug, Clone, Copy)]
pub struct SheetGrid {
    pub m: usize,
    pub cell_m: f64,
}

impl SheetGrid {
    pub fn new(m: usize, side_m: f64) -> SheetGrid {
        SheetGrid {
            m,
            cell_m: side_m / m as f64,
        }
    }

    /// Cells in the grid.
    pub fn cells(&self) -> usize {
        self.m * self.m
    }

    /// Index of the x velocity on the west face of cell `(i, j)`.
    #[inline]
    pub fn u_at(&self, i: usize, j: usize) -> usize {
        j * 2 * self.m + i
    }

    /// Index of the y velocity on the south face of cell `(i, j)`.
    #[inline]
    pub fn v_at(&self, i: usize, j: usize) -> usize {
        j * 2 * self.m + self.m + i
    }

    /// Cell `i + delta` along one axis, wrapped.
    #[inline]
    pub fn wrap(&self, i: usize, delta: isize) -> usize {
        (i + self.m).wrapping_add_signed(delta) % self.m
    }

    /// `out = A w`: the sheet operator with viscosity `h_c` (per cell) and basal
    /// drag `drag` (Pa s/m, per face, in the layout of a velocity vector).
    pub(super) fn apply(&self, h_c: &[f64], drag: &[f64], w: &[f64], out: &mut [f64]) {
        let (m, d) = (self.m, self.cell_m);
        let next = |i: usize| if i + 1 == m { 0 } else { i + 1 };
        let prev = |i: usize| if i == 0 { m - 1 } else { i - 1 };
        // Stresses in rows of [Sxx | Syy | Sxy]: Sxx and Syy at the centre of
        // cell (i, j), Sxy at its south-west node.
        let mut stress = vec![0.0; 3 * m * m];
        fill_runs(
            &mut stress,
            3 * m,
            || (),
            |(), j, run| {
                let jm = prev(j);
                for i in 0..m {
                    let im = prev(i);
                    let hc = h_c[j * m + i];
                    let exx = (w[self.u_at(next(i), j)] - w[self.u_at(i, j)]) / d;
                    let eyy = (w[self.v_at(i, next(j))] - w[self.v_at(i, j)]) / d;
                    run[i] = 2.0 * hc * (2.0 * exx + eyy);
                    run[m + i] = 2.0 * hc * (exx + 2.0 * eyy);
                    let hn = 0.25
                        * (h_c[jm * m + im] + h_c[jm * m + i] + h_c[j * m + im] + h_c[j * m + i]);
                    let exy = 0.5
                        * ((w[self.u_at(i, j)] - w[self.u_at(i, jm)])
                            + (w[self.v_at(i, j)] - w[self.v_at(im, j)]))
                        / d;
                    run[2 * m + i] = 2.0 * hn * exy;
                }
            },
        );
        let sxx = |i: usize, j: usize| stress[j * 3 * m + i];
        let syy = |i: usize, j: usize| stress[j * 3 * m + m + i];
        let sxy = |i: usize, j: usize| stress[j * 3 * m + 2 * m + i];
        fill_runs(
            out,
            2 * m,
            || (),
            |(), j, run| {
                let (jm, jp) = (prev(j), next(j));
                for i in 0..m {
                    let (im, ip) = (prev(i), next(i));
                    let (fu, fv) = (self.u_at(i, j), self.v_at(i, j));
                    run[i] = -((sxx(i, j) - sxx(im, j)) + (sxy(i, jp) - sxy(i, j))) / d
                        + drag[fu] * w[fu];
                    run[m + i] = -((syy(i, j) - syy(i, jm)) + (sxy(ip, j) - sxy(i, j))) / d
                        + drag[fv] * w[fv];
                }
            },
        );
    }

    /// The cell-centre velocities (mean of each cell's two faces) of `w`.
    pub(super) fn centre_velocity(&self, w: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let m = self.m;
        let mut cu = Vec::with_capacity(m * m);
        let mut cv = Vec::with_capacity(m * m);
        for j in 0..m {
            for i in 0..m {
                cu.push(0.5 * (w[self.u_at(i, j)] + w[self.u_at(self.wrap(i, 1), j)]));
                cv.push(0.5 * (w[self.v_at(i, j)] + w[self.v_at(i, self.wrap(j, 1))]));
            }
        }
        (cu, cv)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::sheet::test_support::{random, random_lognormal};

    fn dot(a: &[f64], b: &[f64]) -> f64 {
        a.iter().zip(b).map(|(x, y)| x * y).sum()
    }

    #[test]
    fn operator_is_symmetric() {
        let g = SheetGrid::new(32, 32.0 * 20_000.0);
        let h = random_lognormal(g.cells(), 1, 1.5, 1e26);
        let (u, w) = (random(2 * g.cells(), 2), random(2 * g.cells(), 3));
        let (mut au, mut aw) = (vec![0.0; 2 * g.cells()], vec![0.0; 2 * g.cells()]);
        let drag = vec![6.7e14; 2 * g.cells()];
        g.apply(&h, &drag, &u, &mut au);
        g.apply(&h, &drag, &w, &mut aw);
        let (left, right) = (dot(&au, &w), dot(&u, &aw));
        let scale = dot(&au, &w).abs().max(dot(&u, &aw).abs());
        assert!(
            (left - right).abs() < 1e-10 * scale,
            "<Au, w> = {left}, <u, Aw> = {right}"
        );
    }

    /// A mode of physical wavevector `(kx, ky)` with amplitudes `(a, b)`: u is
    /// sampled at its faces' own positions, so the half-cell offsets are in.
    fn mode(g: &SheetGrid, (kx, ky): (f64, f64), (a, b): (f64, f64)) -> Vec<f64> {
        let (m, d) = (g.m, g.cell_m);
        let mut w = vec![0.0; 2 * g.cells()];
        for j in 0..m {
            for i in 0..m {
                let (x, y) = (i as f64 * d, j as f64 * d);
                w[g.u_at(i, j)] = a * libm::cos(kx * x + ky * (y + 0.5 * d));
                w[g.v_at(i, j)] = b * libm::cos(kx * (x + 0.5 * d) + ky * y);
            }
        }
        w
    }

    fn s(k: f64, d: f64) -> f64 {
        2.0 / d * libm::sin(0.5 * k * d)
    }

    #[test]
    fn thin_sheet_has_the_three_grad_div_term() {
        let m = 64;
        let g = SheetGrid::new(m, m as f64 * 20_000.0);
        let (h, c) = (3e26, 6.7e14);
        let hc = vec![h; g.cells()];
        let side = m as f64 * g.cell_m;
        let tau = std::f64::consts::TAU;
        let mut au = vec![0.0; 2 * g.cells()];
        let drag = vec![c; 2 * g.cells()];

        // A 1-D sine in u along x: A u = (4 H sx^2 + C) u, the T_kk term in
        // the 4 (the 1982 form would give 3).
        let kx = tau * 3.0 / side;
        let u = mode(&g, (kx, 0.0), (1.0, 0.0));
        g.apply(&hc, &drag, &u, &mut au);
        let sx = s(kx, g.cell_m);
        let factor = 4.0 * h * sx * sx + c;
        for (a, b) in au.iter().zip(&u) {
            assert!(
                (a - factor * b).abs() <= 1e-12 * factor,
                "{a} vs {}",
                factor * b
            );
        }

        // A plane wave at about 30 degrees, displaced along k (the discrete
        // direction (sx, sy)): the factor is 4 H s^2 with s^2 = sx^2 + sy^2.
        let (kx, ky) = (tau * 7.0 / side, tau * 4.0 / side);
        let (sx, sy) = (s(kx, g.cell_m), s(ky, g.cell_m));
        let w = mode(&g, (kx, ky), (sx, sy));
        g.apply(&hc, &drag, &w, &mut au);
        let factor = 4.0 * h * (sx * sx + sy * sy) + c;
        let scale = sx.abs().max(sy.abs());
        for (a, b) in au.iter().zip(&w) {
            assert!(
                (a - factor * b).abs() <= 1e-12 * factor * scale,
                "{a} vs {}",
                factor * b
            );
        }
    }
}
