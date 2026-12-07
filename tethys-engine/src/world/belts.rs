//! Belt bodies from thickening (plan 02.7-05; KINEMATIC-REPLAN 7.1, 7.2 item
//! 4; DEC-P25-08, DEC-P25-21). Its settings are the world-only `belts`
//! section ([`BeltParams`], never in `TectonicsParams`); its canonical bytes
//! enter the world key and the broad tiles' parameter hash only when
//! `belts.body` is not `legacy`, so every legacy key and file stays.
//!
//! `belts.body` picks how the broad pass turns the history's crust into belt
//! bodies:
//! - `legacy` (default): the history's present thickness, as before, bit for
//!   bit.
//! - `sheet`: the plate-free thin sheet carried over from the 02.5 spike
//!   (`stages::sheet`) spreads the history's present crust under its own
//!   gravitational potential energy before isostasy and flexure. The
//!   proportional contact rule piles each collision's consumed crust within
//!   100 km of the contact, up to the 75 km cap (the frozen `history.overlap
//!   = stiff`), so its belts are walls of capped crust 50-110 km wide; a
//!   column that thick beside normal crust pushes on its surroundings and
//!   spreads (Houseman and England's thickened sheet), lowering its core and
//!   widening its body until the push no longer outruns the sheet's strength
//!   within the spreading time. How far it spreads follows from its own
//!   excess volume: a collision that absorbed more convergence spreads into a
//!   wider body, a small one keeps a narrow, low body. The sheet runs on the
//!   wrapped domain at `grid` cells a side, from the history's continental
//!   crust averaged over each sheet cell, for `spread_myr` in `solve_myr`
//!   steps, with GPE on, its strength `strength` times the spike's reference
//!   over all continental crust and [`OCEAN_STRENGTH`] times that over the
//!   ocean, which stands at the GPE reference so a plain coast feels no push.
//!   Its change is put back on the history's 4.8 km cells ([`spread`]): what a
//!   belt pushed into the ocean returns to the nearest continental sheet cell,
//!   and the volume each continental sheet cell gains or loses is shared among
//!   its continental cells, losses taken from their excess over 35 km first,
//!   so the crust is conserved exactly and normal crust is not thinned by a
//!   neighbouring core's loss.
//!
//! The 02.6 gates (median crust, crust consumed) read the history and do not
//! move; nor does the cut, which reads the history's own crust. Output is the
//! same for any thread count (the sheet's own guarantee; the rest is serial).

use serde::{Deserialize, Serialize};

use crate::params::{ParamError, resolve_section};
use crate::report::body::width_cells;
use crate::stages::sheet::{
    Frame, SHEET_THICKNESS_M, SheetGrid, SheetParams, SheetSolver, run_frame_from,
};
use crate::stages::tectonics::history::{CONTINENTAL, EventKind, WorldHistory};

/// The world-only override section of the belt bodies.
pub const BELTS_SECTION: &str = "belts";
/// Code version of the belt bodies, their stage entry in the world key.
pub const BELTS_CODE_VERSION: u32 = 1;
/// The width of a body grows from its seeds at most this far, km
/// ([`body_widths_km`]).
pub const BODY_REACH_KM: f64 = 400.0;

/// How the broad pass makes belt bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Body {
    /// The history's present thickness, bit for bit.
    #[default]
    Legacy,
    /// The history's present crust spread by the thin sheet under its own
    /// GPE.
    Sheet,
}

/// The `belts` section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct BeltParams {
    /// `legacy` (default) or `sheet`.
    pub body: Body,
    /// Sheet cells a side over the wrapped domain; must divide the domain's
    /// coarse cells (1,536 at the default width: 768 is 9.6 km cells).
    pub grid: usize,
    /// How long the sheet spreads, Myr.
    pub spread_myr: f64,
    /// Myr between two solves.
    pub solve_myr: f64,
    /// The sheet's strength over the spike's reference (`sheet.b_ref`,
    /// 5.5e17 Pa s^(1/3) m): one value over all continental crust.
    pub strength: f64,
}

impl Default for BeltParams {
    fn default() -> Self {
        Self {
            body: Body::Legacy,
            grid: 768,
            spread_myr: 20.0,
            solve_myr: 2.0,
            strength: 0.3,
        }
    }
}

impl BeltParams {
    /// Whether the section is today's body.
    pub fn is_legacy(&self) -> bool {
        self.body == Body::Legacy
    }

    /// The `belts` section of `section` over the defaults, checked, with its
    /// canonical bytes.
    pub fn resolve(
        section: Option<&serde_json::Value>,
    ) -> Result<(BeltParams, Vec<u8>), ParamError> {
        let (p, bytes): (BeltParams, Vec<u8>) = resolve_section(section, BELTS_SECTION)?;
        p.validate()?;
        Ok((p, bytes))
    }

    /// Checks every field's range.
    pub fn validate(&self) -> Result<(), ParamError> {
        let check = |field: &str, ok: bool, range: &str| {
            if ok {
                Ok(())
            } else {
                Err(ParamError {
                    field: format!("{BELTS_SECTION}.{field}"),
                    message: format!("must be {range}"),
                })
            }
        };
        check(
            "grid",
            (48..=1536).contains(&self.grid) && self.grid.is_multiple_of(48),
            "a multiple of 48 in 48..=1536",
        )?;
        check(
            "spread_myr",
            self.spread_myr > 0.0 && self.spread_myr <= 200.0,
            "in (0, 200]",
        )?;
        check(
            "solve_myr",
            self.solve_myr > 0.0 && self.solve_myr <= self.spread_myr,
            "in (0, spread_myr]",
        )?;
        check(
            "strength",
            (0.01..=10.0).contains(&self.strength),
            "in 0.01..=10",
        )
    }

    /// The sheet settings of the spreading.
    fn sheet(&self) -> SheetParams {
        SheetParams {
            grid: self.grid,
            myr: self.spread_myr,
            solve_myr: self.solve_myr,
            // The spike's world settings (02.5 Extension Gate B): a viscosity
            // window of 100 either way and the multigrid solver.
            contrast_cap: 100.0,
            solver: SheetSolver::Multigrid,
            ..SheetParams::default()
        }
    }
}

/// How much stronger the oceanic lithosphere is than the continental sheet
/// in the spreading: cold oceanic plate against hot thickened orogenic crust,
/// kept well inside the solver's viscosity window (`contrast_cap` 100 either
/// way round the geometric mean, which the ocean, most of the domain, sets).
/// Holding the oceans still with prescribed faces instead left the
/// multigrid's conjugate gradient stalled on some worlds (seed 7104 at a
/// relative residual of 0.48 after 2,000 iterations).
pub const OCEAN_STRENGTH: f64 = 10.0;

/// The sheet's frame: nothing prescribed, the continental crust at the
/// section's strength and the ocean [`OCEAN_STRENGTH`] times it.
struct Spreading {
    strength: Vec<f64>,
}

impl Frame for Spreading {
    fn fix_faces(&self, _grid: &SheetGrid, _t_myr: f64, w: &mut [f64]) -> Vec<bool> {
        vec![false; w.len()]
    }

    fn strength(&self) -> Option<&[f64]> {
        Some(&self.strength)
    }
}

/// The history's present crust thickness (m, n x n) with its belts spread by
/// the thin sheet under `p` ([`Body::Sheet`]): each sheet cell of `f = n /
/// grid` history cells a side whose continental cells are at least half of
/// it is continental crust of their mean thickness; the rest is ocean, at the
/// GPE reference thickness (35 km) so a coast of normal crust feels no push,
/// and [`OCEAN_STRENGTH`] times as strong. After the run, the crust a belt
/// pushed into an ocean sheet cell goes back to the nearest continental
/// sheet cell, and each continental sheet cell's volume change (its
/// thickness change over all of its `f^2` cells) is shared among its
/// continental history cells: a gain evenly, a loss from their excess over
/// 35 km in proportion to it (and evenly beyond the excess). Oceanic cells
/// and continental cells of mostly oceanic sheet cells keep their thickness.
///
/// # Errors
///
/// When `grid` does not divide the domain's cells, or the sheet fails.
pub fn spread(h: &WorldHistory, p: &BeltParams) -> Result<Vec<f64>, String> {
    let continental: Vec<bool> = h.crust_type.iter().map(|&c| c == CONTINENTAL).collect();
    spread_field((h.n, h.cell_m), &h.present.thickness, &continental, p)
}

/// [`spread`] on a crust `thickness` (m) flagged `continental`, n x n cells
/// of `cell_m` on the wrapped domain.
///
/// # Errors
///
/// As [`spread`].
pub fn spread_field(
    (n, cell_m): (usize, f64),
    thickness: &[f64],
    continental: &[bool],
    p: &BeltParams,
) -> Result<Vec<f64>, String> {
    let m = p.grid;
    if m == 0 || !n.is_multiple_of(m) {
        return Err(format!(
            "belts.grid {m} does not divide the domain's {n} coarse cells"
        ));
    }
    let f = n / m;
    let continental = |c: usize| continental[c];
    let block = |i: usize, j: usize| {
        (0..f).flat_map(move |dz| (0..f).map(move |dx| (j * f + dz) * n + i * f + dx))
    };
    let mut start = vec![SHEET_THICKNESS_M; m * m];
    let mut land = vec![false; m * m];
    for j in 0..m {
        for i in 0..m {
            let (mut sum, mut k) = (0.0, 0usize);
            for c in block(i, j).filter(|&c| continental(c)) {
                sum += thickness[c];
                k += 1;
            }
            if 2 * k >= f * f {
                land[j * m + i] = true;
                start[j * m + i] = sum / k as f64;
            }
        }
    }
    if !land.iter().any(|&l| l) {
        return Ok(thickness.to_vec());
    }
    let grid = SheetGrid::new(m, n as f64 * cell_m);
    let frame = Spreading {
        strength: land
            .iter()
            .map(|&l| {
                if l {
                    p.strength
                } else {
                    p.strength * OCEAN_STRENGTH
                }
            })
            .collect(),
    };
    let out = run_frame_from(grid, &p.sheet(), (&frame, true), start.clone(), &|_| {})
        .map_err(|e| format!("belts.body = sheet: {e}"))?;
    // Each sheet cell's thickness change, the ocean's moved to the nearest
    // continental sheet cell (in row-major order, so the sums are fixed).
    let mut gain: Vec<f64> = (0..m * m).map(|s| out.thickness_m[s] - start[s]).collect();
    let (_, nearest) = crate::torus::feature_transform(&land, m);
    for s in 0..m * m {
        if !land[s] {
            let moved = gain[s];
            gain[s] = 0.0;
            gain[nearest[s]] += moved;
        }
    }
    let mut spread = thickness.to_vec();
    let mut cells = Vec::with_capacity(f * f);
    for j in 0..m {
        for i in 0..m {
            let s = j * m + i;
            if !land[s] {
                continue;
            }
            cells.clear();
            cells.extend(block(i, j).filter(|&c| continental(c)));
            let k = cells.len() as f64;
            // Metres of crust over one history cell, summed over the block.
            let change = gain[s] * (f * f) as f64;
            if change >= 0.0 {
                for &c in &cells {
                    spread[c] += change / k;
                }
                continue;
            }
            let excess: f64 = cells
                .iter()
                .map(|&c| (thickness[c] - SHEET_THICKNESS_M).max(0.0))
                .sum();
            let from_excess = (-change).min(excess);
            let rest = -change - from_excess;
            for &c in &cells {
                let e = (thickness[c] - SHEET_THICKNESS_M).max(0.0);
                if excess > 0.0 {
                    spread[c] -= from_excess * e / excess;
                }
                spread[c] -= rest / k;
            }
        }
    }
    Ok(spread)
}

/// The body width of every collision episode, km, by event id (0 for
/// episodes with no collision-coded cell): on `thickness` (m, n x n) over the
/// reference that floats at sea level (`reference_m`), the patch at or above
/// half the p90 excess of the episode's collision-coded cells, grown from
/// them at most [`BODY_REACH_KM`] (`report::body::width_cells`, on the domain
/// without its wrap).
pub fn body_widths_km(h: &WorldHistory, thickness: &[f64], reference_m: f64) -> Vec<f64> {
    let n = h.n;
    let present = &h.present;
    let collision = EventKind::Collision.code();
    let mut seeds: Vec<Vec<usize>> = vec![Vec::new(); h.events.len() + 1];
    for c in 0..n * n {
        let id = usize::from(present.event_id[c]);
        if present.orogeny_type[c] == collision && id > 0 && id < seeds.len() {
            seeds[id].push(c);
        }
    }
    let excess: Vec<f64> = thickness.iter().map(|&t| t - reference_m).collect();
    let reach = (BODY_REACH_KM * 1000.0 / h.cell_m).round() as usize;
    seeds
        .iter()
        .map(|s| {
            if s.is_empty() {
                return 0.0;
            }
            let mut v: Vec<f64> = s.iter().map(|&c| excess[c]).collect();
            let k = ((v.len() - 1) as f64 * 0.9).round() as usize;
            let peak = *v.select_nth_unstable_by(k, f64::total_cmp).1;
            if peak <= 0.0 {
                0.0
            } else {
                width_cells(&excess, n, s, 0.5 * peak, reach) * h.cell_m / 1000.0
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_section_defaults_to_legacy_and_checks_its_ranges() {
        let (p, _) = BeltParams::resolve(None).expect("defaults");
        assert!(p.is_legacy());
        let on = serde_json::json!({"body": "sheet"});
        let (q, bytes) = BeltParams::resolve(Some(&on)).expect("sheet");
        assert_eq!(q.body, Body::Sheet);
        assert!(!bytes.is_empty());
        for bad in [
            serde_json::json!({"grid": 100}),
            serde_json::json!({"spread_myr": 0.0}),
            serde_json::json!({"solve_myr": 30.0}),
            serde_json::json!({"strength": 0.0}),
        ] {
            assert!(BeltParams::resolve(Some(&bad)).is_err(), "{bad}");
        }
    }

    /// A 96-cell domain of 20 km cells: a continent 60 cells square with a
    /// belt of 72 km crust 4 cells wide across it, ocean around.
    fn continent() -> (usize, f64, Vec<f64>, Vec<bool>) {
        let n = 96;
        let inside = |k: usize| (18..78).contains(&k);
        let mut thickness = vec![7_000.0; n * n];
        let mut continental = vec![false; n * n];
        for z in 0..n {
            for x in 0..n {
                if inside(x) && inside(z) {
                    let c = z * n + x;
                    continental[c] = true;
                    thickness[c] = if (46..50).contains(&x) {
                        72_000.0
                    } else {
                        35_000.0
                    };
                }
            }
        }
        (n, 20_000.0, thickness, continental)
    }

    fn sheet(grid: usize) -> BeltParams {
        BeltParams {
            body: Body::Sheet,
            grid,
            ..BeltParams::default()
        }
    }

    #[test]
    fn the_sheet_spreads_a_belt_wider_and_lower_and_keeps_the_crust() {
        let (n, cell_m, thickness, continental) = continent();
        let out = spread_field((n, cell_m), &thickness, &continental, &sheet(48)).expect("runs");
        let volume = |t: &[f64]| {
            (0..n * n)
                .filter(|&c| continental[c])
                .map(|c| t[c])
                .sum::<f64>()
        };
        let (before, after) = (volume(&thickness), volume(&out));
        assert!(
            (after - before).abs() <= 1e-9 * before,
            "{before} -> {after}"
        );
        // Oceans keep their crust.
        assert!(
            (0..n * n)
                .filter(|&c| !continental[c])
                .all(|c| out[c] == thickness[c])
        );
        // The core lowers and the crust beside it thickens.
        let row = 48 * n;
        let core = (46..50).map(|x| out[row + x]).fold(f64::MIN, f64::max);
        assert!(core < 70_000.0, "core {core}");
        let thickened = |t: &[f64]| (18..78).filter(|&x| t[row + x] > 36_000.0).count();
        assert!(
            thickened(&out) > thickened(&thickness),
            "{} -> {}",
            thickened(&thickness),
            thickened(&out)
        );
        // No normal crust is thinned by its neighbour's loss: a sheet cell
        // that loses takes it from the belt's excess first.
        let (thinnest, at) = (0..n * n)
            .filter(|&c| continental[c] && !(46..50).contains(&(c % n)))
            .map(|c| (out[c], c))
            .fold((f64::MAX, 0), |a, b| if b.0 < a.0 { b } else { a });
        assert!(
            thinnest >= 35_000.0 - 1e-6,
            "{thinnest} at x {} z {}",
            at % n,
            at / n
        );
    }

    #[test]
    fn the_spreading_is_the_same_on_one_and_four_threads() {
        let (n, cell_m, thickness, continental) = continent();
        crate::par::set_threads(1);
        let one = spread_field((n, cell_m), &thickness, &continental, &sheet(48)).expect("runs");
        crate::par::set_threads(4);
        let four = spread_field((n, cell_m), &thickness, &continental, &sheet(48)).expect("runs");
        crate::par::set_threads(1);
        let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert!(bits(&one) == bits(&four));
    }

    #[test]
    fn a_grid_that_does_not_divide_the_domain_is_refused() {
        let (n, cell_m, thickness, continental) = continent();
        assert!(spread_field((n, cell_m), &thickness, &continental, &sheet(144)).is_err());
    }
}
