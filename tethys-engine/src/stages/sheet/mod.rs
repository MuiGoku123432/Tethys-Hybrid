//! The plate-free thin sheet: a vertically integrated power-law thin viscous
//! sheet of continental crust on the wrapped grid, run outside the world
//! pipeline.
//!
//! It is the plate-free part of the Phase 02.5 lithosphere spike (tag
//! `spike-02.5-final`), carried to the kinematic line without the plates: no
//! labels, no rigid plates, no plate drivers. What moves the sheet is a
//! [`Frame`]: the faces whose velocities it prescribes (walls, an indenter,
//! later the kinematic plates), the strength map it sets, and the continental
//! GPE body force. The crust thickness is carried by the sheet's velocity and
//! thickens by mass balance. It is not a stage: it has no `PIPELINE` entry, no
//! world key and no cache. It is written under the engine's determinism rules
//! (`libm`, fixed-order reductions, results independent of the thread count).
//!
//! Source status (02.5 D-19). The force balance is derived from England and
//! McKenzie's assumptions with the 1983 correction's `T_kk` term
//! (`d_j T_ij + d_i T_kk = d_i Gamma - t_i`, Newtonian form
//! `H (lap u + 3 grad div u)`) and cross-checked against the 1-D form of
//! Wdowinski, O'Connell and England (1989, `4 H u''`). The 1983 correction
//! and Houseman and England (1986) were read at abstract level only: their
//! scanned texts have no text layer, so the printed equations were not seen.

mod gpe;
mod grid;
mod params;
mod solver;
mod transport;

use std::fmt;

pub use grid::SheetGrid;
pub use params::SheetParams;

use solver::{Constraints, Sheet};

/// Seconds in a Myr (Julian years).
const SECONDS_PER_MYR: f64 = 31_557_600.0 * 1e6;
/// Strain rate at which the first solve's viscosity is anchored (s^-1,
/// 02.5 RESEARCH A2: 2.75e22 Pa s over 100 km for `b_ref` = 5.5e17 and
/// n = 3).
const REFERENCE_STRAIN_RATE: f64 = 1e-15;
/// Thickness of the continental sheet at the start and of the GPE reference
/// column (m): the tectonics `continental_thickness_m` default, 35 km.
pub const SHEET_THICKNESS_M: f64 = 35_000.0;

/// What one solve took.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolveStats {
    /// Index of the solve.
    pub solve: u32,
    /// Model time of the solve in Myr.
    pub t_myr: f64,
    /// Picard passes (the viscosity updates) of this solve.
    pub picard: u32,
    /// Conjugate-gradient iterations of this solve, over all passes.
    pub pcg: u32,
    /// Relative residual the last pass ended at.
    pub residual: f64,
    /// Share of cells whose viscosity the last pass clamped to the contrast cap.
    pub clamped: f64,
}

/// What a run reports to its caller while it goes. The engine does no timing
/// (ENG-04): the caller reads the clock when an event arrives.
#[derive(Debug, Clone, Copy)]
pub enum SheetEvent<'a> {
    /// A solve finished.
    Solved(&'a SolveStats),
    /// The thickness transport after a solve finished, in this many sub-steps.
    Transported { substeps: u32 },
}

/// The end state of a run.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetOutput {
    /// Cells per side of the grid.
    pub m: usize,
    /// Side of a cell in metres.
    pub cell_m: f64,
    /// Crust thickness at the end, row-major from the south-west cell.
    pub thickness_m: Vec<f64>,
    /// Thickness at t = 0 of the material that fills each column now.
    pub initial_thickness_m: Vec<f64>,
    /// Final velocity at cell centres (x, y) in m/s.
    pub velocity_m_s: (Vec<f64>, Vec<f64>),
    /// One entry per solve.
    pub stats: Vec<SolveStats>,
}

/// Why a run stopped.
#[derive(Debug, Clone, PartialEq)]
pub enum SheetError {
    /// A parameter or the setup does not fit the domain.
    Params(String),
    /// The conjugate gradient did not reach its tolerance.
    NotConverged {
        solve: u32,
        iterations: u32,
        residual: f64,
    },
}

impl fmt::Display for SheetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SheetError::Params(message) => write!(f, "{message}"),
            SheetError::NotConverged {
                solve,
                iterations,
                residual,
            } => write!(
                f,
                "solve {solve} stopped after {iterations} conjugate-gradient iterations at a \
                 relative residual of {residual:.2e}"
            ),
        }
    }
}

impl std::error::Error for SheetError {}

/// What drives and shapes one run: the prescribed faces, the strength map and
/// what happens to the crust outside the deforming region.
pub trait Frame {
    /// The faces whose velocity is prescribed at model time `t_myr` (in the
    /// layout of a velocity vector: [`SheetGrid::u_at`], [`SheetGrid::v_at`]),
    /// with their values (m/s) set in `w`; the free faces of `w` keep theirs.
    fn fix_faces(&self, grid: &SheetGrid, t_myr: f64, w: &mut [f64]) -> Vec<bool>;

    /// The strength factor on `B~` of every cell (1 is the reference
    /// strength); `None` is a uniform sheet.
    fn strength(&self) -> Option<&[f64]> {
        None
    }

    /// Called after each transport step with the thickness and the initial
    /// thickness (m), so a rigid frame can put its crust back.
    fn restore(&self, _grid: &SheetGrid, _crust: (&mut [f64], &mut [f64])) {}
}

/// Runs the sheet on `grid` with the settings `p` under `frame` for
/// `p.myr`, from a uniform sheet of [`SHEET_THICKNESS_M`] at rest. Each step
/// fixes the frame's faces, adds the GPE body force when `gpe` is set, solves
/// the power-law sheet and carries the crust by the solve's velocities.
/// `on_event` is called after each solve and after each transport step.
///
/// # Errors
///
/// A parameter outside its range, a grid that is not the grid of `p`, or a
/// solve that does not converge.
pub fn run_frame(
    grid: SheetGrid,
    p: &SheetParams,
    (frame, gpe): (&dyn Frame, bool),
    on_event: &dyn Fn(SheetEvent<'_>),
) -> Result<SheetOutput, SheetError> {
    p.validate()
        .map_err(|e| SheetError::Params(e.to_string()))?;
    if grid.m != p.grid {
        return Err(SheetError::Params(format!(
            "the grid has {} cells a side, sheet.grid is {}",
            grid.m, p.grid
        )));
    }
    let (cells, n) = (grid.cells(), 2 * grid.cells());
    let sheet = Sheet::new(grid, p);
    let mut h_c = vec![sheet.creep.at_rate(REFERENCE_STRAIN_RATE); cells];
    let mut rhs = vec![0.0; n];
    let mut thickness = vec![SHEET_THICKNESS_M; cells];
    let mut initial = thickness.clone();
    let mut w = vec![0.0; n];
    let mut stats = Vec::new();
    for solve in 0..p.solves() {
        let t_myr = f64::from(solve) * p.solve_myr;
        let fixed = frame.fix_faces(&grid, t_myr, &mut w);
        // Thickened crust pushes on its surroundings (02.5 D-22).
        if gpe {
            gpe::body_force(&grid, &thickness, SHEET_THICKNESS_M, &mut rhs);
        }
        let cons = Constraints {
            fixed: &fixed,
            strength: frame.strength(),
        };
        let picard =
            sheet
                .solve(&cons, &rhs, &mut w, &mut h_c)
                .map_err(|cg| SheetError::NotConverged {
                    solve,
                    iterations: cg.iterations,
                    residual: cg.residual,
                })?;
        let solved = SolveStats {
            solve,
            t_myr,
            picard: picard.passes,
            pcg: picard.pcg,
            residual: picard.residual,
            clamped: picard.clamped,
        };
        on_event(SheetEvent::Solved(&solved));
        stats.push(solved);
        let dt_s = p.solve_myr * SECONDS_PER_MYR;
        let substeps = transport::advect(&grid, &w, dt_s, p.cfl, (&mut thickness, &mut initial));
        frame.restore(&grid, (&mut thickness, &mut initial));
        on_event(SheetEvent::Transported { substeps });
    }
    Ok(SheetOutput {
        m: grid.m,
        cell_m: grid.cell_m,
        thickness_m: thickness,
        initial_thickness_m: initial,
        velocity_m_s: grid.centre_velocity(&w),
        stats,
    })
}

#[cfg(test)]
mod test_support {
    use crate::hash::{hash, unit_f32};

    /// `n` deterministic values in [-1, 1).
    pub fn random(n: usize, salt: u64) -> Vec<f64> {
        (0..n)
            .map(|i| 2.0 * f64::from(unit_f32(hash(25, salt, 0, 0, i as u64))) - 1.0)
            .collect()
    }

    /// `n` positive values `scale * exp(sigma * x)` with x about normal.
    pub fn random_lognormal(n: usize, salt: u64, sigma: f64, scale: f64) -> Vec<f64> {
        (0..n)
            .map(|i| {
                let x: f64 = (0..4)
                    .map(|k| f64::from(unit_f32(hash(26, salt, k, 0, i as u64))) - 0.5)
                    .sum::<f64>()
                    * 1.7;
                scale * libm::exp(sigma * x)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two prescribed columns 30 cells apart closing at 20 mm/yr each way on a
    /// sheet that is otherwise free: the crust between them thickens.
    struct Vice;

    impl Frame for Vice {
        fn fix_faces(&self, grid: &SheetGrid, _t_myr: f64, w: &mut [f64]) -> Vec<bool> {
            let speed = 20.0 * 1e-3 / (SECONDS_PER_MYR / 1e6);
            let mut fixed = vec![false; w.len()];
            for j in 0..grid.m {
                for (i, u) in [(9, speed), (39, -speed)] {
                    fixed[grid.u_at(i, j)] = true;
                    w[grid.u_at(i, j)] = u;
                }
            }
            fixed
        }
    }

    fn small() -> SheetParams {
        SheetParams {
            grid: 48,
            myr: 4.0,
            solve_myr: 1.0,
            ..SheetParams::default()
        }
    }

    #[test]
    fn a_closing_vice_thickens_the_sheet_and_a_rerun_is_identical() {
        let grid = SheetGrid::new(48, 48.0 * 20_000.0);
        let first = run_frame(grid, &small(), (&Vice, true), &|_| {}).expect("runs");
        let second = run_frame(grid, &small(), (&Vice, true), &|_| {}).expect("runs");
        assert_eq!(first, second);
        assert_eq!(first.stats.len(), 4);
        let thickening = first
            .thickness_m
            .iter()
            .zip(&first.initial_thickness_m)
            .fold(0.0f64, |m, (s, s0)| m.max(s / s0));
        assert!(thickening > 1.01, "max thickening {thickening}");
        // The crust is conserved: what thickens between the jaws thins
        // outside them.
        let total: f64 = first.thickness_m.iter().sum();
        let start = SHEET_THICKNESS_M * grid.cells() as f64;
        assert!((total - start).abs() <= 1e-9 * start, "{total} vs {start}");
    }

    #[test]
    fn a_grid_that_is_not_the_parameters_grid_is_rejected() {
        let grid = SheetGrid::new(64, 64.0 * 20_000.0);
        let err = run_frame(grid, &small(), (&Vice, true), &|_| {}).expect_err("mismatch");
        assert!(matches!(err, SheetError::Params(_)), "{err}");
    }
}
