//! Finite-volume transport of the crust thickness and of the initial
//! thickness of the material that now fills each column, on the staggered
//! face velocities (02.5 RESEARCH section 4; Pitfall 7: no smoothing sampler).
//!
//! The thickness obeys `dS/dt + div(S u) = 0` in flux form, so the sum of `S`
//! changes only through the faces; the initial thickness `q` is a passive
//! property of the material (`Dq/Dt = 0`), carried by the same fluxes as
//! `S q`. Faces are reconstructed upwind with a minmod-limited slope, and a
//! step is cut into an integer number of sub-steps that keeps the sum of the
//! Courant numbers of both axes under `cfl`. The mass balance is the
//! thickening: shortening piles crust up, stretching thins it.

use super::grid::SheetGrid;
use crate::par::fill_runs;

/// Thickness below which the initial thickness is not divided out (m).
const THIN_M: f64 = 1e-3;

fn minmod(a: f64, b: f64) -> f64 {
    if a * b <= 0.0 {
        0.0
    } else if a.abs() < b.abs() {
        a
    } else {
        b
    }
}

/// Value of a field on the face between the middle two of four cells along a
/// line, carried by a face velocity `vel`.
fn upwind(vel: f64, [far_l, l, r, far_r]: [f64; 4]) -> f64 {
    if vel >= 0.0 {
        l + 0.5 * minmod(l - far_l, r - l)
    } else {
        r - 0.5 * minmod(r - l, far_r - r)
    }
}

/// Advances `s` (thickness) and `q` (initial thickness) by `dt_s` seconds
/// through the face velocities `w`, in the returned number of sub-steps.
pub(super) fn advect(
    grid: &SheetGrid,
    w: &[f64],
    dt_s: f64,
    cfl: f64,
    (s, q): (&mut [f64], &mut [f64]),
) -> u32 {
    let m = grid.m;
    let (mut u_max, mut v_max) = (0.0f64, 0.0f64);
    for j in 0..m {
        for i in 0..m {
            u_max = u_max.max(w[grid.u_at(i, j)].abs());
            v_max = v_max.max(w[grid.v_at(i, j)].abs());
        }
    }
    let steps = (dt_s * (u_max + v_max) / (cfl * grid.cell_m))
        .ceil()
        .max(1.0);
    // Bounded by the validated cfl and velocities, far below u32::MAX.
    let sub_dt = dt_s / steps;
    for _ in 0..steps as u32 {
        step(grid, w, sub_dt, (s, q));
    }
    steps as u32
}

fn step(grid: &SheetGrid, w: &[f64], dt_s: f64, (s, q): (&mut [f64], &mut [f64])) {
    let (m, d) = (grid.m, grid.cell_m);
    let mut next = vec![0.0; 2 * m * m];
    let (s_old, q_old) = (&*s, &*q);
    fill_runs(
        &mut next,
        2 * m,
        || (),
        |(), j, run| {
            for i in 0..m {
                let cell = |di: isize, dj: isize| grid.wrap(j, dj) * m + grid.wrap(i, di);
                // Fluxes of S and of S q through the west face of column
                // i + k and the south face of row j + k.
                let across_x = |k: isize| {
                    let vel = w[grid.u_at(grid.wrap(i, k), j)];
                    let at = |a: &[f64]| upwind(vel, [-2, -1, 0, 1].map(|o| a[cell(k + o, 0)]));
                    let flux_s = vel * at(s_old);
                    (flux_s, flux_s * at(q_old))
                };
                let across_y = |k: isize| {
                    let vel = w[grid.v_at(i, grid.wrap(j, k))];
                    let at = |a: &[f64]| upwind(vel, [-2, -1, 0, 1].map(|o| a[cell(0, k + o)]));
                    let flux_s = vel * at(s_old);
                    (flux_s, flux_s * at(q_old))
                };
                let (east, west) = (across_x(1), across_x(0));
                let (north, south) = (across_y(1), across_y(0));
                let k = dt_s / d;
                let c = cell(0, 0);
                let s_new = s_old[c] - k * ((east.0 - west.0) + (north.0 - south.0));
                let p_new = s_old[c] * q_old[c] - k * ((east.1 - west.1) + (north.1 - south.1));
                run[i] = s_new;
                run[m + i] = if s_new > THIN_M { p_new / s_new } else { s_new };
            }
        },
    );
    for j in 0..m {
        s[j * m..(j + 1) * m].copy_from_slice(&next[j * 2 * m..j * 2 * m + m]);
        q[j * m..(j + 1) * m].copy_from_slice(&next[j * 2 * m + m..(j + 1) * 2 * m]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::sheet::test_support::random;

    #[test]
    fn thickness_is_conserved() {
        // A random (so divergent) velocity field, 100 sub-steps of a small
        // Courant number: the sum of S changes only through the faces.
        let m = 32;
        let g = SheetGrid::new(m, m as f64 * 20_000.0);
        let w: Vec<f64> = random(2 * g.cells(), 21).iter().map(|x| 1e-9 * x).collect();
        let mut s: Vec<f64> = random(g.cells(), 22)
            .iter()
            .map(|x| 35_000.0 + 5_000.0 * x)
            .collect();
        let mut q = s.clone();
        let total: f64 = s.iter().sum();
        for _ in 0..100 {
            // One sub-step: the time step is cut by the Courant limit.
            let u_peak = w.iter().fold(0.0f64, |a, x| a.max(x.abs()));
            advect(
                &g,
                &w,
                0.4 * g.cell_m / (2.0 * u_peak),
                0.5,
                (&mut s, &mut q),
            );
        }
        let after: f64 = s.iter().sum();
        assert!((after - total).abs() <= 1e-12 * total, "{after} vs {total}");
    }

    #[test]
    fn a_shortening_patch_thickens_exponentially() {
        // u = -e (x - xc) across a band of 20 cells, returning linearly over
        // the other 44 so the field is periodic. Every point of the band has
        // du/dx = -e, so S = S0 exp(e t) there (the centre does not move).
        let (m, band) = (64usize, 20usize);
        let g = SheetGrid::new(m, m as f64 * 20_000.0);
        let (e, s0) = (5e-15, 35_000.0);
        // The band's faces are first..=last, symmetric about the centre of
        // cell m / 2.
        let xc = (m / 2) as f64 * g.cell_m + 0.5 * g.cell_m;
        let (first, last) = (m / 2 - band / 2 + 1, m / 2 + band / 2);
        let edge = e * 0.5 * (band - 1) as f64 * g.cell_m;
        let mut w = vec![0.0; 2 * g.cells()];
        for j in 0..m {
            for i in 0..m {
                let u = if (first..=last).contains(&i) {
                    -e * (i as f64 * g.cell_m - xc)
                } else {
                    // From the band's east edge (-edge), round the wrap, to
                    // its west edge (+edge).
                    let past = ((i + m - last) % m) as f64;
                    -edge + 2.0 * edge * past / (m - band + 1) as f64
                };
                w[g.u_at(i, j)] = u;
            }
        }
        let mut s = vec![s0; g.cells()];
        let mut q = s.clone();
        let t = libm::log(1.8) / e;
        // A small Courant number keeps the explicit time integration of
        // d(ln S)/dt = e within a fraction of a percent.
        advect(&g, &w, t, 0.1, (&mut s, &mut q));
        let centre = s[(m / 2) * m + m / 2];
        let want = s0 * libm::exp(e * t);
        assert!(
            (centre - want).abs() <= 0.01 * want,
            "centre {centre} against {want}"
        );
    }

    #[test]
    fn a_uniform_stream_carries_a_bump_without_losing_thickness() {
        let m = 32;
        let g = SheetGrid::new(m, m as f64 * 20_000.0);
        let mut w = vec![0.0; 2 * g.cells()];
        for j in 0..m {
            for i in 0..m {
                w[g.u_at(i, j)] = 1e-9;
            }
        }
        let mut s = vec![35_000.0; g.cells()];
        s[10 * m + 10] = 45_000.0;
        let mut q = s.clone();
        let total: f64 = s.iter().sum();
        let dt = 20_000.0 / 1e-9 * 3.0;
        advect(&g, &w, dt, 0.5, (&mut s, &mut q));
        let after: f64 = s.iter().sum();
        assert!((after - total).abs() <= 1e-9 * total, "{after} vs {total}");
        // The bump moved three cells east and stayed the highest (the limiter
        // clips its top), and the material it carries is still the bump's:
        // its initial thickness is well above the background's 35 km.
        let peak = (0..m * m)
            .max_by(|&a, &b| s[a].total_cmp(&s[b]))
            .expect("cells");
        assert_eq!((peak % m, peak / m), (13, 10));
        assert!(q[peak] > 38_000.0, "{}", q[peak]);
    }
}
