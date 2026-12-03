//! The proportional contact rule of the world history (phase 02.6,
//! `history.contact = proportional`; DEC-P25-05, DEC-P25-06): plates slow in
//! proportion to their contact instead of stopping at the first overlapping
//! cell, and continental crust consumed by an overlap thickens the receiving
//! continent near the contact instead of vanishing. The contact resistance
//! grows as the crust around the contact fills toward `MAX_THICKNESS_M`, so
//! the thickening can absorb what the residual pushes in. World path only:
//! `Plate::wall_scale`, shared with the per-tile path, is untouched, and the
//! legacy setting never calls anything here.

use super::history::CONTINENTAL;
use super::history_params::OverlapRule;
use super::plates::{Composite, MAX_THICKNESS_M, NO_CELL, Plate};
use crate::noise::smoothstep;

/// Share of its step a plate keeps when its whole advancing front runs into
/// another continent (contact 1): the residual a full head-on collision
/// leaves, which the overlap thickening absorbs.
///
/// Earth's plates keep moving after a continental collision at about a fifth
/// to two fifths of their speed before it (India: about 150 then 40-50 mm/yr;
/// Arabia: about 30-40 then 20-25 mm/yr). The world's continents are rigid and
/// cannot escape sideways as Indochina does, so the residual takes the low end.
/// It is also under `STALLED_WALL_SCALE` (a quarter), so a plate in full
/// collision still counts as stalled on the step rule and the stall lines
/// keep their meaning.
pub(super) const CONTACT_RESIDUAL: f64 = 0.2;

/// The contact resistance of the force balance below, from the residual: a
/// plate in full contact keeps `1 / (1 + CONTACT_RESISTANCE)` of its step,
/// which is `CONTACT_RESIDUAL`.
const CONTACT_RESISTANCE: f64 = 1.0 / CONTACT_RESIDUAL - 1.0;

/// Least room the contact resistance divides by (`contact_factor`): a belt
/// at its thickness limit resists at most this many times more than fresh
/// crust, so one cell of contact on it still leaves most of the step.
const ROOM_MIN: f64 = 0.05;

/// The share of its nominal step a plate takes for `contact`, the share of
/// its advancing continental front that would run into another continent
/// (0..=1; `contact_share`), against crust with `room` left to thicken (the
/// mean of `RoomField::room` at the contact, 1 for crust at the collision
/// base, 0 at `MAX_THICKNESS_M`).
///
/// The curve is a force balance with linear (viscous) resistances: the drive
/// that sets a plate's nominal speed is resisted by basal drag, which is what
/// gives the nominal speed, plus a collisional resistance that grows with the
/// length of the front in contact and with how thick the belt it pushes into
/// already is (a thickened belt near its gravitational limit resists further
/// shortening). With both proportional to speed, `v = v0 / (1 + k c / A)`,
/// so the factor is `1 / (1 + k c / A)` with one constant,
/// `k = CONTACT_RESISTANCE`, fixed by the residual of a full head-on
/// collision with fresh crust, and `A = max(room, ROOM_MIN)`. It is 1 with no
/// contact and falls smoothly and monotonically as the contact grows (slope
/// -k at 0 on fresh crust, so a single cell of a front of a few hundred cells
/// costs about 1 to 2 %); it never reaches 0, so one overlapping cell never
/// stops a plate; a full head-on collision leaves `CONTACT_RESIDUAL` while
/// the belt has room and slows toward a stop (1/81 of the step) as the belt
/// fills, so the thickening can absorb what the residual pushes in.
pub(super) fn contact_factor(contact: f64, room: f64) -> f64 {
    1.0 / (1.0 + CONTACT_RESISTANCE * contact.clamp(0.0, 1.0) / room.clamp(ROOM_MIN, 1.0))
}

/// The room a body's contact has left: the mean room over its `hit` cells
/// (`room_sum` summed over them), 1 without a hit.
pub(super) fn contact_room(hit: usize, room_sum: f64) -> f64 {
    if hit == 0 { 1.0 } else { room_sum / hit as f64 }
}

/// Radius, km, over which `RoomField` measures the room a contact has left:
/// the plateau a long collision builds. A residual of a fifth of 35 mm/yr
/// shortens about 700 km of 35 km crust in 100 Myr, which thickening to the
/// 75 km cap absorbs over about 600 km across the belt, 300 km a side; Tibet
/// is about 1,000 km across. So a full head-on collision keeps its residual
/// for most of a history unless several collisions crowd into one place.
pub const ROOM_RADIUS_KM: f64 = 400.0;

/// How much room the continental crust around each cell of a composite has
/// left to thicken: over the square of side `2 r + 1` cells around the cell
/// on the torus (r from `ROOM_RADIUS_KM`), the mean over continental cells
/// of `(MAX_THICKNESS_M - thickness) / (MAX_THICKNESS_M - base)`, clamped to
/// 0..=1; 1 with no continental cell. Exact window sums from a summed-area
/// table.
pub(super) struct RoomField {
    n: usize,
    r: usize,
    /// Summed-area tables, (n + 1) x (n + 1): room and continental cells.
    room: Vec<f64>,
    count: Vec<u32>,
}

impl RoomField {
    pub(super) fn new(comp: &Composite, n: usize, cell_m: f64, base_m: f64) -> RoomField {
        let r = ((ROOM_RADIUS_KM * 1000.0 / cell_m).round() as usize).min((n - 1) / 2);
        let w = n + 1;
        let (mut room, mut count) = (vec![0.0; w * w], vec![0u32; w * w]);
        let span = MAX_THICKNESS_M - base_m;
        for j in 0..n {
            let (mut row_room, mut row_count) = (0.0, 0u32);
            for i in 0..n {
                let c = j * n + i;
                if comp.crust_type[c] == CONTINENTAL {
                    row_room += ((MAX_THICKNESS_M - comp.thickness[c]) / span).clamp(0.0, 1.0);
                    row_count += 1;
                }
                room[(j + 1) * w + i + 1] = room[j * w + i + 1] + row_room;
                count[(j + 1) * w + i + 1] = count[j * w + i + 1] + row_count;
            }
        }
        RoomField { n, r, room, count }
    }

    /// Sums over the half-open rectangle [x0, x1) x [z0, z1) of the grid,
    /// 0 <= x0 <= x1 <= n.
    fn rect(&self, x0: usize, x1: usize, z0: usize, z1: usize) -> (f64, u32) {
        let w = self.n + 1;
        let at = |i: usize, j: usize| (self.room[j * w + i], self.count[j * w + i]);
        let (a, b, c, d) = (at(x1, z1), at(x0, z0), at(x1, z0), at(x0, z1));
        (a.0 + b.0 - c.0 - d.0, a.1 + b.1 - c.1 - d.1)
    }

    /// The room around the cell holding unwrapped point (x, z).
    pub(super) fn room(&self, x: f64, z: f64) -> f64 {
        let n = self.n;
        let k = |v: f64| (crate::torus::wrap_period(v, n as f64) as usize).min(n - 1);
        let (ci, cj) = (k(x), k(z));
        // The wrapped interval [c - r, c + r] as at most two plain ones.
        let spans = |c: usize| -> [(usize, usize); 2] {
            let lo = (c + n - self.r) % n;
            let hi = lo + 2 * self.r + 1;
            if hi <= n {
                [(lo, hi), (0, 0)]
            } else {
                [(lo, n), (0, hi - n)]
            }
        };
        let (mut sum, mut cells) = (0.0, 0u32);
        for &(x0, x1) in &spans(ci) {
            for &(z0, z1) in &spans(cj) {
                if x0 < x1 && z0 < z1 {
                    let (s, c) = self.rect(x0, x1, z0, z1);
                    sum += s;
                    cells += c;
                }
            }
        }
        if cells == 0 {
            1.0
        } else {
            (sum / f64::from(cells)).clamp(0.0, 1.0)
        }
    }
}

/// The contact share of a body whose advancing continental front has `front`
/// cells, `hit` of which would newly stand on another continent after a full
/// step (`Plate::contact_probe`): 0 with no front.
pub(super) fn contact_share(front: usize, hit: usize) -> f64 {
    if front == 0 {
        0.0
    } else {
        (hit as f64 / front as f64).min(1.0)
    }
}

/// Radius, km, over which consumed continental crust thickens the continent
/// it ran into: the half-width of a young collisional orogen (the Alps are
/// 150-250 km wide, the Himalaya and southern Tibet about 300 km).
pub const THICKEN_RADIUS_KM: f64 = 100.0;
/// Times the radius doubles for the share of a contact's volume that found no
/// room under `MAX_THICKNESS_M` within it: an orogen at its thickness limit
/// grows outward as a plateau. What is left after the last doubling is
/// reported as unplaced.
pub const THICKEN_WIDENINGS: u32 = 4;
/// The thickness the overlap thickening fills to: the cap of every rule.
pub const THICKEN_CAP_M: f64 = MAX_THICKNESS_M;

/// Continental crust a gather consumed under another continent: world cell
/// `cell`, the thickness (metres) of the consumed raster cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Overlap {
    pub(super) cell: usize,
    pub(super) thickness_m: f64,
}

/// The overlap budget of a world history: continental crust consumed by
/// overlaps and what became of its volume. Volumes are in metres of crust
/// over one coarse cell (`m_cells`); a cell's area turns them into km3.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OverlapBudget {
    /// Continental raster cells consumed under another continent.
    pub lost_cells: u64,
    /// Their thickness summed, metres x cells.
    pub lost_m_cells: f64,
    /// Thickness added near the contacts, metres x cells (0 under the
    /// legacy rule, which deletes the overlap).
    pub thickened_m_cells: f64,
    /// Volume of consumed crust that found no room under `MAX_THICKNESS_M`
    /// within the widest radius, metres x cells.
    pub unplaced_m_cells: f64,
    /// Thickness the collision rule itself added (its nominal closing rate
    /// and the restore of rifted crust), metres x cells, after the cap: the
    /// belt's other source of volume. Under the legacy rule it is the only
    /// one; under the proportional rule it is 0, as the overlap thickening
    /// replaces it (`CollisionParams::nominal_thickening`). A measurement.
    pub collision_m_cells: f64,
    /// Volume of consumed crust `history.overlap = cap` returned to the
    /// mantle (no room within `THICKEN_RADIUS_KM` of the contact), metres x
    /// cells; 0 under `keep`, whose remainder is `unplaced_m_cells`.
    pub returned_m_cells: f64,
}

/// The overlap budget balances when the thickening placed is within this
/// share of the volume lost. What is not placed is reported as unplaced: it
/// is consumed where the crust within `THICKEN_RADIUS_KM` times
/// 2^`THICKEN_WIDENINGS` (1,600 km) is already at `MAX_THICKNESS_M`, which
/// only the most crowded pile-ups reach, and where the contact factor holds a
/// plate to its floor (1/81 of its step) rather than to 0.
pub const OVERLAP_BALANCE_TOLERANCE: f64 = 0.01;

impl OverlapBudget {
    /// Adds the consumed crust of `overlaps`.
    pub(super) fn lose(&mut self, overlaps: &[Overlap]) {
        self.lost_cells += overlaps.len() as u64;
        self.lost_m_cells += overlaps.iter().map(|o| o.thickness_m).sum::<f64>();
    }

    /// Thickening placed plus volume returned to the mantle, over volume
    /// lost (1 when nothing was lost).
    pub fn balance(&self) -> f64 {
        if self.lost_m_cells > 0.0 {
            (self.thickened_m_cells + self.returned_m_cells) / self.lost_m_cells
        } else {
            1.0
        }
    }

    /// Volume returned to the mantle over volume lost (0 when nothing was
    /// lost).
    pub fn returned_share(&self) -> f64 {
        if self.lost_m_cells > 0.0 {
            self.returned_m_cells / self.lost_m_cells
        } else {
            0.0
        }
    }
}

/// Passes over one radius before it widens: a cell that reaches
/// `MAX_THICKNESS_M` drops out of the next pass, so the rest of the radius
/// fills before the volume moves outward.
const THICKEN_PASSES: u32 = 3;

/// Spreads the volume of every overlap onto the continental crust of the
/// composite `comp` around the overlap's cell, on the `n`-cell torus of
/// `cell_m`-metre cells, and returns (volume placed, volume left) in metres
/// x cells: under `OverlapRule::Keep` the volume left is unplaced, under
/// `OverlapRule::Cap` it goes back to the mantle.
///
/// The overlaps are summed per world cell, then each cell's volume goes to
/// the continental cells (of any plate: a collision belt straddles its
/// suture, as `rules::collision` thickens both sides) within
/// `THICKEN_RADIUS_KM`, weighted by `smoothstep(1 - d / R)` like a collision
/// belt and capped at `MAX_THICKNESS_M`, in up to `THICKEN_PASSES` passes over
/// the cells that still have room; what finds none is spread again over twice
/// the radius, up to `THICKEN_WIDENINGS` times (`Keep`; `Cap` never widens,
/// so it only thickens near the contact). The volume is conserved
/// exactly up to the unplaced remainder: every metre added to a raster cell
/// is counted, and a raster cell two world cells map to takes both shares.
/// Cells are visited in row-major order, so the result is deterministic.
pub(super) fn thicken(
    plates: &mut [Plate],
    comp: &Composite,
    overlaps: &[Overlap],
    n: usize,
    cell_m: f64,
    rule: OverlapRule,
) -> (f64, f64) {
    if overlaps.is_empty() {
        return (0.0, 0.0);
    }
    let mut sources: Vec<(usize, f64)> = overlaps.iter().map(|o| (o.cell, o.thickness_m)).collect();
    sources.sort_by_key(|s| s.0);
    let mut merged: Vec<(usize, f64)> = Vec::with_capacity(sources.len());
    for (cell, v) in sources {
        match merged.last_mut() {
            Some(last) if last.0 == cell => last.1 += v,
            _ => merged.push((cell, v)),
        }
    }
    let radius = THICKEN_RADIUS_KM * 1000.0 / cell_m;
    // Each radius's kernel, built the first time a contact needs it.
    let mut kernels: Vec<Option<Vec<(i64, i64, f64)>>> =
        (0..=THICKEN_WIDENINGS).map(|_| None).collect();
    let (mut placed, mut unplaced) = (0.0, 0.0);
    let mut targets: Vec<(usize, usize, f64)> = Vec::new();
    let radii = match rule {
        OverlapRule::Keep => THICKEN_WIDENINGS as usize + 1,
        OverlapRule::Cap => 1,
    };
    for (cell, volume) in merged {
        let mut left = volume;
        'radii: for (k, slot) in kernels.iter_mut().enumerate().take(radii) {
            if left <= 1e-6 {
                break;
            }
            let k = slot.get_or_insert_with(|| kernel(radius * f64::from(1u32 << k), n));
            targets_of(comp, n, cell, k, &mut targets);
            for _ in 0..THICKEN_PASSES {
                // Below a micrometre of crust per cell the rest is rounding.
                if left <= 1e-6 {
                    break 'radii;
                }
                let room = |p: usize, l: usize| MAX_THICKNESS_M - plates[p].local.thickness[l];
                let total: f64 = targets
                    .iter()
                    .filter(|t| room(t.0, t.1) > 0.0)
                    .map(|t| t.2)
                    .sum();
                if total <= 0.0 {
                    break;
                }
                let share = left;
                for &(p, l, w) in &targets {
                    let thickness = &mut plates[p].local.thickness[l];
                    let space = MAX_THICKNESS_M - *thickness;
                    if space <= 0.0 {
                        continue;
                    }
                    let add = (share * w / total).min(space);
                    *thickness += add;
                    left -= add;
                    placed += add;
                }
            }
        }
        // Below a micrometre of crust the remainder is rounding.
        if left > 1e-6 {
            unplaced += left;
        }
    }
    (placed, unplaced)
}

/// The offsets within `r` cells of a cell on the `n`-cell torus (at most half
/// the side each way), row-major, each with its weight `smoothstep(1 - d /
/// r)`; zero weights left out.
fn kernel(r: f64, n: usize) -> Vec<(i64, i64, f64)> {
    let reach = (r.ceil() as i64).min((n / 2) as i64);
    let mut out = Vec::new();
    for dj in -reach..=reach {
        for di in -reach..=reach {
            let d = ((di * di + dj * dj) as f64).sqrt();
            if d < r {
                let w = smoothstep(1.0 - d / r);
                if w > 0.0 {
                    out.push((di, dj, w));
                }
            }
        }
    }
    out
}

/// The continental cells of `comp` at the offsets of `kernel` from world cell
/// `cell` on the `n`-cell torus, as (plate, raster cell, weight).
fn targets_of(
    comp: &Composite,
    n: usize,
    cell: usize,
    kernel: &[(i64, i64, f64)],
    out: &mut Vec<(usize, usize, f64)>,
) {
    out.clear();
    let (ci, cj) = ((cell % n) as i64, (cell / n) as i64);
    let wrap = |k: i64| k.rem_euclid(n as i64) as usize;
    for &(di, dj, w) in kernel {
        let c = wrap(cj + dj) * n + wrap(ci + di);
        if comp.crust_type[c] == CONTINENTAL && comp.local[c] != NO_CELL {
            out.push((usize::from(comp.plate_id[c]), comp.local[c], w));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_cell_of_contact_leaves_the_factor_near_one() {
        // One cell of a 200-cell advancing front.
        let f = contact_factor(contact_share(200, 1), 1.0);
        assert!(f > 0.97 && f < 1.0, "{f}");
        assert_eq!(contact_factor(contact_share(200, 0), 1.0), 1.0);
        assert_eq!(contact_factor(contact_share(0, 0), 0.0), 1.0);
        // Even on a belt at its thickness limit one cell leaves most of the step.
        let full = contact_factor(contact_share(200, 1), 0.0);
        assert!(full > 0.7 && full < f, "{full}");
    }

    #[test]
    fn full_head_on_contact_leaves_a_small_residual() {
        let f = contact_factor(contact_share(120, 120), 1.0);
        assert!((f - CONTACT_RESIDUAL).abs() < 1e-12, "{f}");
        assert!(f > 0.0 && f < super::super::history::STALLED_WALL_SCALE);
        // More hits than front cells (a probe artefact) clamp to full contact.
        assert_eq!(contact_factor(contact_share(10, 20), 1.0), f);
        // As the belt fills, the residual falls toward a stop, never to 0.
        let filling = contact_factor(1.0, 0.5);
        let full = contact_factor(1.0, 0.0);
        assert!(
            filling < f && full < filling && full > 0.0,
            "{filling} {full}"
        );
        assert!((full - 1.0 / 81.0).abs() < 1e-12);
    }

    #[test]
    fn the_factor_falls_smoothly_with_contact() {
        let mut last = 1.0;
        for k in 1..=100 {
            let f = contact_factor(f64::from(k) / 100.0, 1.0);
            assert!(f < last && last - f < 0.05, "step at {k}: {last} to {f}");
            last = f;
        }
    }
}
