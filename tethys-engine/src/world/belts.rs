//! Belt bodies from thickening (plan 02.7-05; KINEMATIC-REPLAN 7.1, 7.2 item
//! 4; DEC-P25-08, DEC-P25-21). Its settings are the world-only `belts`
//! section ([`BeltParams`], never in `TectonicsParams`); its canonical bytes
//! enter the world key and the broad tiles' parameter hash only when
//! `belts.body` is not `legacy`, so every legacy key and file stays.
//!
//! `belts.body` picks how the broad pass turns the history's crust into belt
//! bodies:
//! - `legacy` (the section's default, in force on legacy and kinematic
//!   worlds): the history's present thickness, as before, bit for bit.
//! - Under `history.contact = proportional` a section that does not name
//!   `body` takes `body = sheet` ([`section_in_force`], DEC-P25-23), so those
//!   worlds' keys carry the `broad_belts` stage; `belts.body=legacy` gives
//!   back today's body and key.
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
//!   wrapped domain at the history's own 4.8 km cells (`grid`), from its continental
//!   crust averaged over each sheet cell, for `spread_myr` in `solve_myr`
//!   steps, with GPE on, its strength `strength` times the spike's reference
//!   over all continental crust and [`OCEAN_STRENGTH`] times that over the
//!   ocean, which stands at the GPE reference, with the faces between the two
//!   held still so no crust crosses a coast. Its change is put back on the
//!   history's 4.8 km cells ([`spread`]): the volume each continental sheet
//!   cell gains or loses is shared among
//!   its continental cells, a gain filling the thinnest first and a loss
//!   cutting the thickest first, so the crust is conserved exactly, no cell is
//!   lifted above its sheet cell's thickest and normal crust is not thinned by
//!   a neighbouring core's loss.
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
    /// `legacy` (default) or `sheet` (in force by default under the
    /// proportional history: [`section_in_force`]).
    pub body: Body,
    /// Sheet cells a side over the wrapped domain; must divide the domain's
    /// coarse cells. 0 (default) is the domain's own coarse grid, halved
    /// while it is over 1,536 cells ([`BeltParams::cells`]): at the default
    /// width, 1,536 cells of 4.8 km. A coarser sheet keeps the history's
    /// detail inside each sheet cell, and a capped cell inside a sheet cell
    /// that gains keeps its height (768 cells left 75 km cells standing).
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
            grid: 0,
            spread_myr: 20.0,
            solve_myr: 2.0,
            strength: 0.25,
        }
    }
}

/// The `belts` overrides in force for a world whose history section is
/// `history` (DEC-P25-23): under `history.contact = proportional` a section
/// that does not name `body` takes `body = sheet`; a named value stays
/// (`belts.body=legacy` gives back today's body). Legacy and kinematic worlds
/// keep the section as given, so their body and key stay today's. As for the
/// cut and the inland seas, the default is written into the section before it
/// is resolved, so the world key moves with it (to the key of
/// `belts.body=sheet` spelled out).
pub fn section_in_force(
    section: Option<&serde_json::Value>,
    history: &crate::stages::tectonics::HistoryParams,
) -> Option<serde_json::Value> {
    use crate::stages::tectonics::Contact;
    let mut section = section.cloned();
    if history.contact == Contact::Proportional {
        match &mut section {
            None => section = Some(serde_json::json!({ "body": "sheet" })),
            Some(serde_json::Value::Object(map)) if !map.contains_key("body") => {
                map.insert("body".to_owned(), serde_json::json!("sheet"));
            }
            // A section naming its body, or not an object (refused when it
            // is resolved), stays as given.
            Some(_) => {}
        }
    }
    section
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
            self.grid == 0 || ((48..=1536).contains(&self.grid) && self.grid.is_multiple_of(48)),
            "0 (the domain's grid) or a multiple of 48 in 48..=1536",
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

    /// The sheet's cells a side on a domain of `n` coarse cells: `grid`, or
    /// for 0 the domain's own, halved while over 1,536 (the sheet's largest).
    pub fn cells(&self, n: usize) -> usize {
        if self.grid != 0 {
            return self.grid;
        }
        let mut m = n;
        while m > 1536 && m.is_multiple_of(2) {
            m /= 2;
        }
        m
    }

    /// The sheet settings of the spreading on `m` cells a side.
    fn sheet(&self, m: usize) -> SheetParams {
        SheetParams {
            grid: m,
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
pub const OCEAN_STRENGTH: f64 = 10.0;

/// The sheet's frame: the faces between a continental and an ocean cell are
/// held still, so no crust crosses a coast; the continental crust is at the
/// section's strength and the ocean [`OCEAN_STRENGTH`] times it. Holding every
/// face that touches the ocean instead left the multigrid's conjugate
/// gradient stalled (seed 7104 at a relative residual of 0.48 after 2,000
/// iterations); with no face held, crust pushed into the ocean had to be
/// handed back and piled onto capes (up to 50 km of crust on one cell).
struct Spreading {
    fixed: Vec<bool>,
    strength: Vec<f64>,
}

impl Frame for Spreading {
    fn fix_faces(&self, _grid: &SheetGrid, _t_myr: f64, w: &mut [f64]) -> Vec<bool> {
        for (v, &held) in w.iter_mut().zip(&self.fixed) {
            if held {
                *v = 0.0;
            }
        }
        self.fixed.clone()
    }

    fn strength(&self) -> Option<&[f64]> {
        Some(&self.strength)
    }
}

/// The history's present crust thickness (m, n x n) with its belts spread by
/// the thin sheet under `p` ([`Body::Sheet`]): each sheet cell of `f = n /
/// grid` history cells a side whose continental cells are at least half of
/// it is continental crust of their mean thickness; the rest is ocean, at the
/// GPE reference thickness (35 km) and [`OCEAN_STRENGTH`] times as strong, and
/// the faces between the two are held still, so no crust crosses a coast.
/// After the run, each continental sheet cell's volume change (its thickness
/// change over all of its `f^2` cells) is shared among its continental history
/// cells by [`level`]: a gain fills the thinnest first, a loss cuts the
/// thickest first. Oceanic cells and continental cells of mostly oceanic sheet
/// cells keep their thickness.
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
    let m = p.cells(n);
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
    let mut fixed = vec![false; 2 * m * m];
    for j in 0..m {
        for i in 0..m {
            let here = land[j * m + i];
            fixed[grid.u_at(i, j)] = here != land[j * m + grid.wrap(i, -1)];
            fixed[grid.v_at(i, j)] = here != land[grid.wrap(j, -1) * m + i];
        }
    }
    let frame = Spreading {
        fixed,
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
    let out = run_frame_from(grid, &p.sheet(m), (&frame, true), start.clone(), &|_| {})
        .map_err(|e| format!("belts.body = sheet: {e}"))?;
    // No crust crosses a coast, so the continental cells' changes sum to 0;
    // the ocean's own (it stands at the reference) are not crust.
    let gain: Vec<f64> = out
        .thickness_m
        .iter()
        .zip(&start)
        .map(|(a, b)| a - b)
        .collect();
    let mut spread = thickness.to_vec();
    let mut cells = Vec::with_capacity(f * f);
    let mut values = Vec::with_capacity(f * f);
    for j in 0..m {
        for i in 0..m {
            let s = j * m + i;
            if !land[s] {
                continue;
            }
            cells.clear();
            cells.extend(block(i, j).filter(|&c| continental(c)));
            values.clear();
            values.extend(cells.iter().map(|&c| thickness[c]));
            // Metres of crust over one history cell, summed over the block.
            level(&mut values, gain[s] * (f * f) as f64);
            for (&c, &v) in cells.iter().zip(&values) {
                spread[c] = v;
            }
        }
    }
    Ok(spread)
}

/// Adds `change` (metres summed over the cells) to the thicknesses `t` the
/// way spreading moves crust inside a sheet cell: a gain fills the thinnest
/// cells up to a common level first and a loss cuts the thickest down to a
/// common level first; only once every cell stands at that level is the rest
/// shared evenly. So no cell gains above the thickest or loses below the
/// thinnest until the whole cell is level, and the sum changes by exactly
/// `change`. Adding the change evenly instead lifted capped cells at belt
/// edges from 75 to 83 km (seed 7104 at 384 cells).
fn level(t: &mut [f64], change: f64) {
    if t.is_empty() || change == 0.0 {
        return;
    }
    let k = t.len() as f64;
    // Gains fill from the bottom; losses are gains of the negated values.
    let sign = if change > 0.0 { 1.0 } else { -1.0 };
    let mut sorted: Vec<f64> = t.iter().map(|&v| sign * v).collect();
    sorted.sort_by(f64::total_cmp);
    let mut left = sign * change;
    // The level `l` with sum(max(0, l - v)) = left, over the sorted values.
    let mut l = sorted[0];
    let mut below = 0.0;
    for (idx, &v) in sorted.iter().enumerate() {
        let width = idx as f64;
        let need = width * (v - l);
        if need >= left && idx > 0 {
            break;
        }
        left -= need;
        l = v;
        below = width + 1.0;
    }
    let level = if below >= k {
        l + left / k
    } else {
        l + left / below
    };
    for v in t.iter_mut() {
        let s = sign * *v;
        if s < level {
            *v = sign * level;
        }
    }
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
    fn level_fills_the_thinnest_first_and_cuts_the_thickest_first() {
        let sum = |t: &[f64]| t.iter().sum::<f64>();
        // A gain fills the two thin cells to a common level below the thick.
        let mut t = [35.0, 37.0, 75.0, 40.0];
        level(&mut t, 8.0);
        assert_eq!(t, [40.0, 40.0, 75.0, 40.0]);
        // A loss cuts the thickest down first.
        let mut t = [35.0, 60.0, 75.0, 40.0];
        level(&mut t, -20.0);
        assert_eq!(t, [35.0, 57.5, 57.5, 40.0]);
        // Past a level cell the rest is shared evenly, and the sum is exact.
        let mut t = [35.0, 36.0];
        let before = sum(&t);
        level(&mut t, 11.0);
        assert_eq!(t, [41.0, 41.0]);
        assert!((sum(&t) - before - 11.0).abs() < 1e-12);
        let mut t = [50.0, 51.0, 52.0];
        level(&mut t, -30.0);
        assert!((sum(&t) - 123.0).abs() < 1e-12 && t.iter().all(|&v| (v - 41.0).abs() < 1e-12));
    }

    #[test]
    fn a_grid_that_does_not_divide_the_domain_is_refused() {
        let (n, cell_m, thickness, continental) = continent();
        assert!(spread_field((n, cell_m), &thickness, &continental, &sheet(144)).is_err());
    }
}
