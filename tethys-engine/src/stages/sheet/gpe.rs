//! The gravitational potential energy of the continental crust: the body
//! force of the sheet (02.5 RESEARCH "GPE of a crustal column", D-22).
//!
//! Under Airy isostasy a column of crust of thickness `S` (density `rho_c`)
//! over mantle (`rho_m`) holds, relative to the reference column `S0`,
//! `Delta Gamma(S) = (g rho_c / 2)(1 - rho_c / rho_m)(S^2 - S0^2)` per metre of
//! width (N/m). The sheet is pushed from thick crust toward thin crust by
//! `-grad Gamma`, so thickened crust spreads: a plateau can form, and its GPE
//! resists further thickening.

use super::grid::SheetGrid;
use crate::stages::crust::{RHO_C, RHO_M};
use crate::stages::tectonics::mantle::G;

/// `Delta Gamma` of a column of crust `s_m` thick against the reference column
/// `s0_m` thick, in N/m.
fn gpe_n_per_m(s_m: f64, s0_m: f64) -> f64 {
    0.5 * G * RHO_C * (1.0 - RHO_C / RHO_M) * (s_m * s_m - s0_m * s0_m)
}

/// The body force `-grad Gamma` (N/m2) of the crust thickness `thickness_m`
/// (per cell, reference column `s0_m`) on every face of `out`, which has the
/// layout of a velocity vector: the centred difference of `Gamma` across the
/// face, so the force is the same discrete gradient the thickness feels.
pub(super) fn body_force(grid: &SheetGrid, thickness_m: &[f64], s0_m: f64, out: &mut [f64]) {
    let gamma: Vec<f64> = thickness_m.iter().map(|&s| gpe_n_per_m(s, s0_m)).collect();
    let (m, d) = (grid.m, grid.cell_m);
    for j in 0..m {
        for i in 0..m {
            let here = gamma[j * m + i];
            out[grid.u_at(i, j)] = -(here - gamma[j * m + grid.wrap(i, -1)]) / d;
            out[grid.v_at(i, j)] = -(here - gamma[grid.wrap(j, -1) * m + i]) / d;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::sheet::solver::{Preconditioner, System};

    /// `Gamma` of a column of crust `s` thick, relative to the reference
    /// column `s0` (whose surface is at sea level), by integrating the
    /// lithostatic pressure down to a compensation depth of 150 km: each layer
    /// in 20,000 steps of the trapezoid rule (exact for the linear pressure of
    /// a layer of constant density).
    fn column_integral(s: f64, s0: f64) -> f64 {
        let depth = 150e3;
        let gamma_of = |s: f64| {
            // Airy: the surface stands (1 - rho_c / rho_m)(s - s0) above the
            // reference surface.
            let top = (1.0 - RHO_C / RHO_M) * (s - s0);
            let (mut pressure, mut gamma) = (0.0, 0.0);
            for (thickness, rho) in [(s, RHO_C), (depth + top - s, RHO_M)] {
                let dz = thickness / 20_000.0;
                for _ in 0..20_000 {
                    let next = pressure + rho * G * dz;
                    gamma += 0.5 * (pressure + next) * dz;
                    pressure = next;
                }
            }
            gamma
        };
        gamma_of(s) - gamma_of(s0)
    }

    #[test]
    fn gpe_matches_closed_forms() {
        let s0 = 35e3;
        // 02.5 RESEARCH: 7.804e11 / 2.6532e12 / 7.6474e12 N/m for S0 = 35 km.
        for (s, expected) in [(40e3, 7.804e11), (50e3, 2.6532e12), (70e3, 7.6474e12)] {
            let closed = gpe_n_per_m(s, s0);
            let numeric = column_integral(s, s0);
            assert!(
                (closed - numeric).abs() <= 1e-3 * numeric,
                "S = {s}: closed form {closed}, column integral {numeric}"
            );
            assert!(
                (closed - expected).abs() <= 1e-3 * expected,
                "S = {s}: {closed} against the RESEARCH value {expected}"
            );
        }
    }

    #[test]
    fn gpe_relaxation_rate_is_wavelength_free() {
        // One-dimensional spreading (v stays 0) of a small thickness sine
        // under uniform viscosity H and a drag far below 4 H k^2: the force is
        // -4162 S0 dS/dx, u = f / (4 H k^2), dS/dt = -S0 du/dx, so the sine
        // decays at gamma = 4162 S0^2 / (4 H) whatever its wavelength.
        let (m, side) = (64usize, 64.0 * 20_000.0);
        let g = SheetGrid::new(m, side);
        let (s0, amp, h, drag) = (35e3, 35.0, 3e26, 1.0);
        let per_pa_m = G * RHO_C * (1.0 - RHO_C / RHO_M);
        let expected = per_pa_m * s0 * s0 / (4.0 * h);
        for waves in [2.0, 5.0] {
            let k = std::f64::consts::TAU * waves / side;
            let thickness: Vec<f64> = (0..m * m)
                .map(|c| {
                    let x = ((c % m) as f64 + 0.5) * g.cell_m;
                    s0 + amp * libm::cos(k * x)
                })
                .collect();
            let n = 2 * g.cells();
            let mut rhs = vec![0.0; n];
            body_force(&g, &thickness, s0, &mut rhs);
            let h_c = vec![h; g.cells()];
            let fixed = vec![false; n];
            let drag = vec![drag; n];
            let system = System {
                grid: &g,
                h_c: &h_c,
                drag: &drag,
                fixed: &fixed,
            };
            let pre = Preconditioner::new(&g, h, drag[0]);
            let mut w = vec![0.0; n];
            system
                .solve(&pre, &rhs, &mut w, (1e-12, 50))
                .expect("converges");
            // The decay rate of the row, a least-squares fit of dS/dt to the
            // deviation of S from S0.
            let rate = (0..m)
                .map(|i| {
                    let div = (w[g.u_at(g.wrap(i, 1), 0)] - w[g.u_at(i, 0)]) / g.cell_m;
                    let dev = thickness[i] - s0;
                    (-s0 * div, dev)
                })
                .fold((0.0, 0.0), |(num, den), (dsdt, dev)| {
                    (num + dsdt * dev, den + dev * dev)
                });
            let gamma = -rate.0 / rate.1;
            assert!(
                (gamma - expected).abs() <= 0.02 * expected,
                "{waves} waves: decay rate {gamma} against {expected}"
            );
        }
    }
}
