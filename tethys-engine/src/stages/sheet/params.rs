//! The `sheet` parameter section (a section of its own: the world config never
//! sees it, so no world key changes).

use serde::{Deserialize, Serialize};

use crate::params::ParamError;
use crate::stages::crust::MixedRadixFft;

/// Most solves one run may ask for (the time loop's length cap).
const MAX_SOLVES: f64 = 5000.0;

/// Settings of one sheet run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SheetParams {
    /// Cells per side of the wrapped sheet grid; a 2-3-5 smooth count, as the
    /// FFT needs. The default, 512 cells of 14.4 km over the default 7,372.8 km
    /// domain, is the budget grid of the 02.5 spike (02.5-SPIKE.md "Cost
    /// gate", plan 03).
    pub grid: usize,
    /// Length of the run in Myr.
    pub myr: f64,
    /// Myr between two solves of the sheet (the time step of the run).
    pub solve_myr: f64,
    /// Creep exponent n of the power law (3 is dry continental crust; 1 is a
    /// Newtonian sheet).
    pub n_exp: f64,
    /// Strength B~ of the sheet in Pa s^(1/n) m (02.5 RESEARCH A2: 5.5e17
    /// gives an effective viscosity of 2.75e22 Pa s over 100 km at a strain
    /// rate of 1e-15 per second).
    pub b_ref: f64,
    /// Basal drag coefficient in Pa s/m.
    pub drag_pa_s_m: f64,
    /// Relative residual at which the conjugate gradient stops.
    pub pcg_tol: f64,
    /// Most conjugate-gradient iterations per solve before the run fails.
    pub pcg_max: u32,
    /// Courant limit of the thickness transport (the sum of both axes).
    pub cfl: f64,
    /// Largest ratio between the effective viscosity and its geometric mean,
    /// either way: the contrast the solver sees is at most the square of it
    /// (02.5 RESEARCH A3 and Pitfall 3). The default, 10, is the spike's
    /// budget value (02.5-SPIKE.md "Cost gate", plan 03).
    pub contrast_cap: f64,
    /// Strain rate in 1/s below which the sheet's strain rate is not allowed
    /// to fall, so a near-rigid region does not reach infinite viscosity.
    pub e_floor_s: f64,
    /// Picard stops when no cell's viscosity changes by more than this
    /// (a natural-log ratio).
    pub picard_tol: f64,
    /// Most Picard passes per solve.
    pub picard_max: u32,
    /// The sheet solver: `fft` (the default: damped Picard passes, each a
    /// conjugate gradient preconditioned by the FFT inverse of the
    /// constant-coefficient operator) or `multigrid` (02.5 Extension Gate B:
    /// Anderson-accelerated passes, each preconditioned by a multigrid V-cycle
    /// of the operator itself; the grid must halve down to 16 cells or fewer).
    pub solver: SheetSolver,
}

/// Which solver the sheet uses (`sheet.solver`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SheetSolver {
    /// Damped Picard with the FFT-preconditioned conjugate gradient.
    #[default]
    Fft,
    /// Anderson-accelerated Picard with the multigrid-preconditioned
    /// conjugate gradient.
    Multigrid,
}

impl Default for SheetParams {
    fn default() -> Self {
        SheetParams {
            grid: 512,
            myr: 20.0,
            solve_myr: 0.5,
            n_exp: 3.0,
            b_ref: 5.5e17,
            // note: the same 1e20 Pa s over 150 km as the 02.4 asthenosphere
            // layer (`tectonics::mantle::LAYERS[1]`).
            drag_pa_s_m: 1e20 / 150e3,
            pcg_tol: 1e-4,
            pcg_max: 2000,
            cfl: 0.5,
            contrast_cap: 10.0,
            e_floor_s: 1e-18,
            picard_tol: 3e-2,
            picard_max: 30,
            solver: SheetSolver::Fft,
        }
    }
}

impl SheetParams {
    /// How many solves the run takes: `myr / solve_myr`, rounded.
    pub fn solves(&self) -> u32 {
        // Validated to lie in 1..=MAX_SOLVES, so the cast cannot wrap.
        (self.myr / self.solve_myr).round() as u32
    }

    /// Checks every range; NaN and infinity fail them all.
    ///
    /// # Errors
    ///
    /// The first field outside its range, named `sheet.<field>`.
    pub fn validate(&self) -> Result<(), ParamError> {
        let ranges: [(&str, f64, f64, f64); 11] = [
            ("myr", self.myr, 0.01, 500.0),
            ("solve_myr", self.solve_myr, 0.01, 500.0),
            ("n_exp", self.n_exp, 1.0, 10.0),
            ("b_ref", self.b_ref, 1e10, 1e30),
            ("drag_pa_s_m", self.drag_pa_s_m, 1e10, 1e20),
            ("pcg_tol", self.pcg_tol, 1e-12, 1e-1),
            ("cfl", self.cfl, 0.01, 1.0),
            ("contrast_cap", self.contrast_cap, 1.0, 1000.0),
            ("e_floor_s", self.e_floor_s, 1e-30, 1e-10),
            ("picard_tol", self.picard_tol, 1e-6, 1.0),
            ("grid", self.grid as f64, 16.0, 1536.0),
        ];
        for (field, value, lo, hi) in ranges {
            if !(lo..=hi).contains(&value) {
                return Err(error(field, format!("must be finite and in {lo}..={hi}")));
            }
        }
        if MixedRadixFft::new(self.grid).is_none() {
            return Err(error(
                "grid",
                "must have no prime factor above 5 (the FFT is mixed radix 2, 3, 5)".to_owned(),
            ));
        }
        if !(1.0..=MAX_SOLVES).contains(&(self.myr / self.solve_myr).round()) {
            return Err(error(
                "solve_myr",
                format!("myr / solve_myr must round to 1..={MAX_SOLVES}"),
            ));
        }
        if self.solver == SheetSolver::Multigrid && !super::multigrid::grid_supported(self.grid) {
            return Err(error(
                "grid",
                "must halve down to 16 cells or fewer for the multigrid solver".to_owned(),
            ));
        }
        if !(1..=5000).contains(&self.pcg_max) {
            return Err(error("pcg_max", "must be in 1..=5000".to_owned()));
        }
        if !(1..=50).contains(&self.picard_max) {
            return Err(error("picard_max", "must be in 1..=50".to_owned()));
        }
        Ok(())
    }
}

fn error(field: &str, message: String) -> ParamError {
    ParamError {
        field: format!("sheet.{field}"),
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{Overrides, resolve_section};

    #[test]
    fn defaults_pass_validation() {
        SheetParams::default().validate().expect("defaults pass");
    }

    #[test]
    fn nan_fails_range_checks_and_names_the_field() {
        type Spoil = fn(&mut SheetParams);
        let cases: [(&str, Spoil); 13] = [
            ("myr", |p| p.myr = f64::NAN),
            ("solve_myr", |p| p.solve_myr = f64::NAN),
            ("n_exp", |p| p.n_exp = f64::NAN),
            ("b_ref", |p| p.b_ref = f64::NAN),
            ("drag_pa_s_m", |p| p.drag_pa_s_m = f64::INFINITY),
            ("pcg_tol", |p| p.pcg_tol = f64::NAN),
            ("cfl", |p| p.cfl = f64::NAN),
            ("contrast_cap", |p| p.contrast_cap = f64::NAN),
            ("e_floor_s", |p| p.e_floor_s = f64::NAN),
            ("picard_tol", |p| p.picard_tol = f64::NAN),
            ("grid", |p| p.grid = 8),
            ("pcg_max", |p| p.pcg_max = 0),
            ("picard_max", |p| p.picard_max = 0),
        ];
        for (field, spoil) in cases {
            let mut p = SheetParams::default();
            spoil(&mut p);
            let err = p.validate().expect_err("not finite or out of range");
            assert_eq!(err.field, format!("sheet.{field}"), "{err}");
        }
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let overrides = Overrides::from_json_bytes(br#"{"sheet":{"k_drag":1}}"#)
            .expect("a well-formed document");
        let err = resolve_section::<SheetParams>(overrides.section("sheet"), "sheet")
            .expect_err("unknown field");
        assert_eq!(err.field, "sheet.k_drag");
    }

    #[test]
    fn a_grid_that_is_not_2_3_5_smooth_is_rejected() {
        for grid in [17, 98, 386] {
            let p = SheetParams {
                grid,
                ..SheetParams::default()
            };
            assert_eq!(p.validate().expect_err("not smooth").field, "sheet.grid");
        }
    }

    #[test]
    fn the_solver_is_read_from_its_section_and_checks_the_grid() {
        let overrides = Overrides::from_json_bytes(br#"{"sheet":{"solver":"multigrid"}}"#)
            .expect("a well-formed document");
        let (p, _): (SheetParams, _) =
            resolve_section(overrides.section("sheet"), "sheet").expect("a known value");
        assert_eq!(p.solver, SheetSolver::Multigrid);
        p.validate().expect("512 halves to 16");
        // 360 halves to 45: too large a coarsest grid for the dense solve.
        let p = SheetParams { grid: 360, ..p };
        assert_eq!(p.validate().expect_err("no coarsest").field, "sheet.grid");
        SheetParams {
            solver: SheetSolver::Fft,
            ..p
        }
        .validate()
        .expect("the FFT path takes 360");
    }
}
