//! The landform setups of the 02.5 spike, plate-free: where the rigid frame,
//! the prescribed faces and the weak band of one test sit on the grid, and the
//! run of each.
//!
//! Every length is a constant in km with its provenance, so a setup places
//! unchanged on any domain that holds it.

use super::grid::SheetGrid;
use super::{
    Frame, SECONDS_PER_MYR, SHEET_THICKNESS_M, SheetError, SheetEvent, SheetOutput, SheetParams,
    run_frame,
};
use crate::stages::crust::{RHO_C, RHO_M};

/// A landform setup the sheet can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setup {
    /// A rigid indenter pushing into a continental sheet inside a rigid frame.
    Indenter,
    /// One run of the Houseman and England (1986) sanity check: the indenter
    /// at exponent `HE_N[k]` and Ar = 3 (`N(k)`), or at n = 3 and Argand
    /// number `HE_AR[k]` (`Ar(k)`; Ar = 0 is no buoyancy).
    HousemanEngland(HeCase),
    /// A weak band inside a sheet shortened from one wall (the intraplate
    /// range).
    WeakZone,
    /// A weak band inside a sheet pulled apart at both walls (the rift).
    Rift,
}

/// Which run of the Houseman and England sweeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeCase {
    /// `HE_N[k]` at Ar = 3.
    N(u8),
    /// `HE_AR[k]` at n = 3.
    Ar(u8),
}

impl HeCase {
    /// `(n, Ar)` of the run.
    pub fn values(self) -> (f64, f64) {
        match self {
            HeCase::N(k) => (HE_N[usize::from(k)], 3.0),
            HeCase::Ar(k) => (3.0, HE_AR[usize::from(k)]),
        }
    }
}

impl Setup {
    /// Whether the crust's GPE pushes the sheet: every setup but the
    /// Houseman and England run at Ar = 0 (no buoyancy).
    fn gpe(self) -> bool {
        !matches!(self, Setup::HousemanEngland(case) if case.values().1 == 0.0)
    }
}

/// The wrapped square the sheet covers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Domain {
    /// Side of the domain in metres.
    pub side_m: f64,
}

/// Runs `setup` on `domain` with the settings `p`, calling `on_event` after
/// each solve and after each transport step.
///
/// # Errors
///
/// A parameter outside its range, a setup that does not fit the domain, or a
/// solve that does not converge.
pub fn run(
    setup: Setup,
    domain: Domain,
    p: &SheetParams,
    on_event: &dyn Fn(SheetEvent<'_>),
) -> Result<SheetOutput, SheetError> {
    p.validate()
        .map_err(|e| SheetError::Params(e.to_string()))?;
    let grid = SheetGrid::new(p.grid, domain.side_m);
    let frame: Box<dyn Frame> = match setup {
        Setup::Indenter | Setup::HousemanEngland(_) => Box::new(Indenter::new(&grid)?),
        Setup::WeakZone => Box::new(Walls::weak_zone(&grid)?),
        Setup::Rift => Box::new(Walls::rift(&grid)?),
    };
    let p = match setup {
        Setup::HousemanEngland(case) => {
            let (n_exp, ar) = case.values();
            SheetParams {
                n_exp,
                b_ref: houseman_england_b_ref(ar, n_exp),
                ..p.clone()
            }
        }
        _ => p.clone(),
    };
    run_frame(grid, &p, (frame.as_ref(), setup.gpe()), on_event)
}

/// Where the indenter of `domain` sits on the grid of `p` (`None` when it
/// does not fit), for the measurements of the indenter runs.
pub fn indenter_place(domain: Domain, p: &SheetParams) -> Option<IndenterPlace> {
    Indenter::new(&SheetGrid::new(p.grid, domain.side_m))
        .ok()
        .map(|indenter| indenter.place())
}

/// The weak-zone setup's plate boundary (the cells along its pushing wall) on
/// the grid of `p` and `domain`, as a mask; `None` when it does not fit.
pub fn weak_zone_boundary(domain: Domain, p: &SheetParams) -> Option<Vec<bool>> {
    let grid = SheetGrid::new(p.grid, domain.side_m);
    let walls = Walls::weak_zone(&grid).ok()?;
    let mut mask = vec![false; grid.cells()];
    for c in walls.west_wall_cells(&grid) {
        mask[c] = true;
    }
    Some(mask)
}

/// Side of the square box the indenter pushes into (km). RESEARCH section 5
/// asks for a frame 4,500 km wide and 3,000 km deep; this is narrowed to a
/// 3,000 km square so the same geometry fits the 3,686.4 km domain of width
/// 100000 for the D-15 reruns (ASSUMED geometry).
const BOX_KM: f64 = 3_000.0;
/// Width of the rigid indenter (km), RESEARCH section 5 (ASSUMED).
const INDENTER_WIDTH_KM: f64 = 1_500.0;
/// Speed of the indenter (mm/yr, which is km/Myr), the Houseman-England
/// comparison speed of RESEARCH section 5.
const INDENTER_MM_YR: f64 = 50.0;

/// The indenter and its frame.
///
/// Everything outside a square box is a rigid frame: its faces are prescribed
/// to zero velocity and the sheet there stays as it is. A rigid block spanning
/// the indenter's rows enters the box from its west wall; its faces move at
/// the indenter speed, and its leading edge is cut to whole cells. The sheet
/// beside and ahead of the block deforms. The block is a conveyor of sheet:
/// material enters through the wall at the block's speed, so the sheet ahead
/// of the leading edge keeps its mass while its area shrinks.
///
/// The sheet carries its own buoyancy (`gpe`: the continental GPE body
/// force), so the indenter has a finite Argand number, about 3 from the
/// `b_ref` anchor (RESEARCH A2): thickened crust spreads and its GPE resists
/// further thickening.
pub(super) struct Indenter {
    /// First cell column and row of the box, and its side in cells.
    box_start: usize,
    box_cells: usize,
    /// Rows `rows.0..rows.1` of the indenter.
    rows: (usize, usize),
}

impl Indenter {
    /// Places the indenter on `grid`.
    pub fn new(grid: &SheetGrid) -> Result<Indenter, SheetError> {
        let cells_of = |km: f64| (km * 1000.0 / grid.cell_m).floor() as usize;
        let box_cells = cells_of(BOX_KM);
        if box_cells < 4 || box_cells + 2 > grid.m {
            return Err(SheetError::Params(format!(
                "the indenter box of {BOX_KM} km needs 4 to {} cells of {:.1} km, not {box_cells}",
                grid.m - 2,
                grid.cell_m / 1000.0
            )));
        }
        let width = cells_of(INDENTER_WIDTH_KM).clamp(1, box_cells - 2);
        let box_start = (grid.m - box_cells) / 2;
        let first = box_start + (box_cells - width) / 2;
        Ok(Indenter {
            box_start,
            box_cells,
            rows: (first, first + width),
        })
    }
}

impl Frame for Indenter {
    /// The prescribed faces at model time `t_myr`, with their values set in
    /// `w`; the free faces of `w` keep theirs.
    fn fix_faces(&self, grid: &SheetGrid, t_myr: f64, w: &mut [f64]) -> Vec<bool> {
        let box_end = self.box_start + self.box_cells;
        let mut fixed = vec![true; w.len()];
        for j in self.box_start..box_end {
            for i in self.box_start..box_end {
                // Faces between two cells of the box: the box walls stay fixed.
                fixed[grid.u_at(i, j)] = i == self.box_start;
                fixed[grid.v_at(i, j)] = j == self.box_start;
            }
        }
        for (face, &is_fixed) in fixed.iter().enumerate() {
            if is_fixed {
                w[face] = 0.0;
            }
        }
        // The leading edge: whole cells of advance, at most to the far wall.
        let advance = ((INDENTER_MM_YR * t_myr * 1000.0 / grid.cell_m).floor() as usize)
            .min(self.box_cells - 2);
        let lead = self.box_start + advance;
        let speed_m_s = INDENTER_MM_YR * 1e-3 / (SECONDS_PER_MYR / 1e6);
        for j in self.rows.0..self.rows.1 {
            for i in self.box_start..=lead {
                fixed[grid.u_at(i, j)] = true;
                w[grid.u_at(i, j)] = speed_m_s;
            }
        }
        for j in self.rows.0..=self.rows.1 {
            for i in self.box_start..lead {
                fixed[grid.v_at(i, j)] = true;
                w[grid.v_at(i, j)] = 0.0;
            }
        }
        fixed
    }
}

/// Strength factor of the weak band of the weak-zone and rift setups
/// (RESEARCH A3 and section 5: x0.2).
const WEAK_FACTOR: f64 = 0.2;
/// Width (across the motion) and length of the weak band (km), RESEARCH
/// section 5.
const WEAK_BAND_KM: (f64, f64) = (150.0, 900.0);
/// Convergence of the weak-zone setup (mm/yr): the whole west wall of the
/// box feeds sheet in at this speed against the fixed east wall (ASSUMED,
/// declared before the run: about the convergence across the Tien Shan).
const WEAK_ZONE_MM_YR: f64 = 20.0;
/// Speed of each side of the rift setup (mm/yr): the west wall moves west and
/// the east wall east at this speed (plan 07: 10 mm/yr each).
const RIFT_MM_YR: f64 = 10.0;

/// A box whose walls are prescribed: the west wall's faces move at `west`
/// and the east wall's at `east` (m/s, along x; positive east) over the whole
/// box, the north and south walls and everything outside the box stay at
/// zero, and the sheet inside has the strength factors of `strength` (1
/// outside the weak band). The walls are conveyors: sheet enters or leaves
/// through them at their speed, so the boundary does not move.
pub(super) struct Walls {
    box_start: usize,
    box_cells: usize,
    west: f64,
    east: f64,
    strength: Vec<f64>,
}

impl Walls {
    /// The box of [`BOX_KM`] centred on `grid`, with the weak band centred in
    /// it, long along y.
    fn new(grid: &SheetGrid, (west_mm_yr, east_mm_yr): (f64, f64)) -> Result<Walls, SheetError> {
        let cells_of = |km: f64| (km * 1000.0 / grid.cell_m).floor() as usize;
        let box_cells = cells_of(BOX_KM);
        let (band_w, band_l) = (cells_of(WEAK_BAND_KM.0).max(1), cells_of(WEAK_BAND_KM.1));
        if box_cells < 8 || box_cells + 2 > grid.m || band_l + 4 > box_cells {
            return Err(SheetError::Params(format!(
                "the box of {BOX_KM} km and its weak band do not fit {} cells of {:.1} km",
                grid.m,
                grid.cell_m / 1000.0
            )));
        }
        let box_start = (grid.m - box_cells) / 2;
        let mut strength = vec![1.0; grid.cells()];
        let (x0, y0) = (
            box_start + (box_cells - band_w) / 2,
            box_start + (box_cells - band_l) / 2,
        );
        for j in y0..y0 + band_l {
            for i in x0..x0 + band_w {
                strength[j * grid.m + i] = WEAK_FACTOR;
            }
        }
        let m_s = |mm_yr: f64| mm_yr * 1e-3 / (SECONDS_PER_MYR / 1e6);
        Ok(Walls {
            box_start,
            box_cells,
            west: m_s(west_mm_yr),
            east: m_s(east_mm_yr),
            strength,
        })
    }

    /// The weak-zone setup (D-10, D-22): a sheet of reference strength with
    /// a weak band (x0.2) 150 km across and 900 km long at the centre of the
    /// 3,000 km box, 1,425 km from its west wall; the whole west wall feeds
    /// sheet in at 20 mm/yr against the fixed east wall. The west wall is the
    /// plate boundary. Declared run length: 20 Myr.
    pub fn weak_zone(grid: &SheetGrid) -> Result<Walls, SheetError> {
        Walls::new(grid, (WEAK_ZONE_MM_YR, 0.0))
    }

    /// The rift setup (D-10, D-22): the same box and weak band; the west wall
    /// moves west and the east wall east at 10 mm/yr each. Declared run
    /// length: 20 Myr.
    pub fn rift(grid: &SheetGrid) -> Result<Walls, SheetError> {
        Walls::new(grid, (-RIFT_MM_YR, RIFT_MM_YR))
    }

    /// The cells along the west wall inside the box (the plate boundary of
    /// the weak-zone setup).
    pub fn west_wall_cells(&self, grid: &SheetGrid) -> Vec<usize> {
        (self.box_start..self.box_start + self.box_cells)
            .map(|j| j * grid.m + self.box_start)
            .collect()
    }
}

impl Frame for Walls {
    /// The prescribed faces, with their values set in `w`: the same at every
    /// time.
    fn fix_faces(&self, grid: &SheetGrid, _t_myr: f64, w: &mut [f64]) -> Vec<bool> {
        let box_end = self.box_start + self.box_cells;
        let mut fixed = vec![true; w.len()];
        for j in self.box_start..box_end {
            for i in self.box_start..box_end {
                fixed[grid.u_at(i, j)] = i == self.box_start;
                fixed[grid.v_at(i, j)] = j == self.box_start;
            }
        }
        for (face, &is_fixed) in fixed.iter().enumerate() {
            if is_fixed {
                w[face] = 0.0;
            }
        }
        for j in self.box_start..box_end {
            w[grid.u_at(self.box_start, j)] = self.west;
            w[grid.u_at(box_end, j)] = self.east;
        }
        fixed
    }

    /// The strength factor of every cell.
    fn strength(&self) -> Option<&[f64]> {
        Some(&self.strength)
    }

    /// Puts every cell outside the box back to the sheet of the start: the
    /// frame is rigid and stays as it is, so the sheet fed in through a wall
    /// is full sheet, and sheet fed out of the box leaves the frame unchanged.
    fn restore(&self, grid: &SheetGrid, (s, q): (&mut [f64], &mut [f64])) {
        let inside = self.box_start..self.box_start + self.box_cells;
        for j in 0..grid.m {
            for i in 0..grid.m {
                if !(inside.contains(&i) && inside.contains(&j)) {
                    s[j * grid.m + i] = SHEET_THICKNESS_M;
                    q[j * grid.m + i] = SHEET_THICKNESS_M;
                }
            }
        }
    }
}

/// Exponents of the Houseman-England n sweep (RESEARCH section 5).
pub const HE_N: [f64; 3] = [1.0, 3.0, 10.0];
/// Argand numbers of the Houseman-England Ar sweep (RESEARCH section 5).
pub const HE_AR: [f64; 5] = [0.0, 1.0, 3.0, 10.0, 30.0];
/// Length scale of the Argand number (m), the lithosphere thickness of A2.
const ARGAND_LENGTH_M: f64 = 100_000.0;

/// The sheet strength `b_ref` (Pa s^(1/n) m) that gives the indenter the
/// Argand number `ar` at exponent `n`: `Ar = g rho_c (1 - rho_c / rho_m) L /
/// (B (u0 / L)^(1/n))` with `B = b_ref / L`, `L` = 100 km and `u0` the
/// indenter speed (England and McKenzie; Houseman and England 1986). `ar` = 0
/// means no buoyancy: the GPE is switched off and the sheet keeps the
/// strength of Ar = 3.
pub fn houseman_england_b_ref(ar: f64, n: f64) -> f64 {
    let ar = if ar == 0.0 { 3.0 } else { ar };
    let u0 = INDENTER_MM_YR * 1e-3 / (SECONDS_PER_MYR / 1e6);
    let buoyancy = 9.81 * RHO_C * (1.0 - RHO_C / RHO_M) * ARGAND_LENGTH_M;
    ARGAND_LENGTH_M * buoyancy / (ar * libm::pow(u0 / ARGAND_LENGTH_M, 1.0 / n))
}

/// Where the indenter sits on a grid, for the measurements: the first box
/// column and row, the box side, the indenter rows, and the column of the
/// first sheet cell ahead of its front at model time `t_myr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndenterPlace {
    pub box_start: usize,
    pub box_cells: usize,
    pub rows: (usize, usize),
}

impl IndenterPlace {
    /// The column of the first sheet cell ahead of the front at `t_myr`.
    pub fn front_column(&self, cell_m: f64, t_myr: f64) -> usize {
        let advance =
            ((INDENTER_MM_YR * t_myr * 1000.0 / cell_m).floor() as usize).min(self.box_cells - 2);
        self.box_start + advance
    }

    /// The indenter speed (m/s).
    pub fn speed_m_s(&self) -> f64 {
        INDENTER_MM_YR * 1e-3 / (SECONDS_PER_MYR / 1e6)
    }
}

impl Indenter {
    /// Where it sits.
    pub fn place(&self) -> IndenterPlace {
        IndenterPlace {
            box_start: self.box_start,
            box_cells: self.box_cells,
            rows: self.rows,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::sheet::SheetSolver;
    use crate::stages::sheet::solver::{Constraints, Sheet};

    #[test]
    fn the_landform_setups_fit_the_small_domain() {
        // Width 100000: 3,686.4 km, at the coarsest and finest grids the
        // grid-miss procedure uses for 384 (half and quarter cell).
        for m in [192, 384, 768] {
            let grid = SheetGrid::new(m, 3_686_400.0);
            for walls in [Walls::weak_zone(&grid), Walls::rift(&grid)] {
                let walls = walls.expect("fits");
                // The box and a cell of frame either side stay inside one period.
                assert!(walls.box_start >= 1 && walls.box_start + walls.box_cells < m);
                let weak = walls
                    .strength()
                    .expect("a weak band")
                    .iter()
                    .filter(|&&f| f < 1.0)
                    .count();
                let cell_km = grid.cell_m / 1000.0;
                let expect = (150.0 / cell_km).floor() * (900.0 / cell_km).floor();
                assert_eq!(weak as f64, expect.max(1.0), "{m} cells");
            }
            assert!(Indenter::new(&grid).is_ok());
        }
    }

    #[test]
    fn only_the_houseman_england_run_at_ar_0_switches_the_gpe_off() {
        assert!(Setup::Indenter.gpe() && Setup::WeakZone.gpe() && Setup::Rift.gpe());
        assert!(!Setup::HousemanEngland(HeCase::Ar(0)).gpe());
        assert!(Setup::HousemanEngland(HeCase::Ar(1)).gpe());
        assert!(Setup::HousemanEngland(HeCase::N(0)).gpe());
    }

    fn small(myr: f64) -> SheetParams {
        SheetParams {
            grid: 48,
            myr,
            solve_myr: 1.0,
            ..SheetParams::default()
        }
    }

    const SMALL_DOMAIN: Domain = Domain {
        side_m: 3_686_400.0,
    };

    #[test]
    fn an_indenter_thickens_the_sheet_and_a_rerun_is_identical() {
        let first = run(Setup::Indenter, SMALL_DOMAIN, &small(6.0), &|_| {}).expect("runs");
        let second = run(Setup::Indenter, SMALL_DOMAIN, &small(6.0), &|_| {}).expect("runs");
        assert_eq!(first, second);
        let thickening = first
            .thickness_m
            .iter()
            .zip(&first.initial_thickness_m)
            .fold(0.0f64, |m, (s, s0)| m.max(s / s0));
        assert!(thickening > 1.05, "max thickening {thickening}");
        assert_eq!(first.stats.len(), 6);
    }

    #[test]
    fn the_rift_thins_and_the_weak_zone_thickens_inside_the_box() {
        let ratio = |out: &SheetOutput| -> (f64, f64) {
            out.thickness_m
                .iter()
                .zip(&out.initial_thickness_m)
                .fold((f64::MAX, 0.0f64), |(lo, hi), (s, s0)| {
                    (lo.min(s / s0), hi.max(s / s0))
                })
        };
        let p = SheetParams {
            grid: 96,
            ..small(4.0)
        };
        let rift = run(Setup::Rift, SMALL_DOMAIN, &p, &|_| {}).expect("runs");
        let weak = run(Setup::WeakZone, SMALL_DOMAIN, &p, &|_| {}).expect("runs");
        assert!(ratio(&rift).0 < 0.99, "rift {:?}", ratio(&rift));
        assert!(ratio(&weak).1 > 1.01, "weak zone {:?}", ratio(&weak));
    }

    #[test]
    fn the_multigrid_path_meets_the_picard_stop_on_the_indenter() {
        // The loose-pass regression test of 02.5 de5e1e8 on the indenter
        // itself: prescribed faces make the right-hand side large against the
        // change a pass makes, and the indenter must stop on its own test.
        let p = SheetParams {
            solver: SheetSolver::Multigrid,
            contrast_cap: 100.0,
            grid: 96,
            ..small(4.0)
        };
        let mg = run(Setup::Indenter, SMALL_DOMAIN, &p, &|_| {}).expect("runs");
        let fft = run(
            Setup::Indenter,
            SMALL_DOMAIN,
            &SheetParams {
                solver: SheetSolver::Fft,
                ..p.clone()
            },
            &|_| {},
        )
        .expect("runs");
        for s in &mg.stats {
            assert!(s.picard < p.picard_max, "solve {} ran to the cap", s.solve);
        }
        let change = fft
            .thickness_m
            .iter()
            .zip(&fft.initial_thickness_m)
            .fold(0.0f64, |m, (s, s0)| m.max((s - s0).abs()));
        let diff = mg
            .thickness_m
            .iter()
            .zip(&fft.thickness_m)
            .fold(0.0f64, |m, (a, b)| m.max((a - b).abs()));
        assert!(
            diff <= 0.03 * change,
            "thickness differs by {diff} of {change} m"
        );
    }

    #[test]
    fn picard_converges_from_a_warm_start_in_few_passes() {
        let g = SheetGrid::new(64, 3_686_400.0);
        let sheet = Sheet::new(g, &SheetParams::default());
        let indenter = Indenter::new(&g).expect("fits");
        let n = 2 * g.cells();
        let (mut w, mut h) = (vec![0.0; n], vec![sheet.creep.at_rate(1e-15); g.cells()]);
        let fixed = indenter.fix_faces(&g, 4.0, &mut w);
        let rhs = vec![0.0; n];
        let cons = Constraints {
            fixed: &fixed,
            strength: None,
        };
        let cold = sheet
            .solve(&cons, &rhs, &mut w, &mut h)
            .expect("cold start");
        for i in 0..n {
            if fixed[i] {
                w[i] *= 1.05;
            }
        }
        let warm = sheet
            .solve(&cons, &rhs, &mut w, &mut h)
            .expect("warm start");
        assert!(warm.passes <= 4, "cold {cold:?}, warm {warm:?}");
        assert!(warm.pcg < cold.pcg, "cold {cold:?}, warm {warm:?}");
    }
}
