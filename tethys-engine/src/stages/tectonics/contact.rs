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
pub(super) const CONTACT_RESISTANCE: f64 = 1.0 / CONTACT_RESIDUAL - 1.0;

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
#[cfg(test)]
pub(super) fn contact_factor(contact: f64, room: f64) -> f64 {
    contact_factor_with(contact, room, CONTACT_RESISTANCE)
}

/// `contact_factor` with the resistance `resistance` in place of
/// `CONTACT_RESISTANCE`: `history.overlap = stiff` sets it from its own
/// residual (`resistance_of`).
pub(super) fn contact_factor_with(contact: f64, room: f64, resistance: f64) -> f64 {
    1.0 / (1.0 + resistance * contact.clamp(0.0, 1.0) / room.clamp(ROOM_MIN, 1.0))
}

/// The resistance that leaves `residual` of a plate's step in a full
/// head-on collision with fresh crust.
pub(super) fn resistance_of(residual: f64) -> f64 {
    1.0 / residual - 1.0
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
    pub(super) fn new(
        comp: &Composite,
        n: usize,
        cell_m: f64,
        base_m: f64,
        fill: Option<&[f64]>,
    ) -> RoomField {
        let r = ((ROOM_RADIUS_KM * 1000.0 / cell_m).round() as usize).min((n - 1) / 2);
        let w = n + 1;
        let (mut room, mut count) = (vec![0.0; w * w], vec![0u32; w * w]);
        let span = MAX_THICKNESS_M - base_m;
        for j in 0..n {
            let (mut row_room, mut row_count) = (0.0, 0u32);
            for i in 0..n {
                let c = j * n + i;
                if comp.crust_type[c] == CONTINENTAL {
                    let filled = comp.thickness[c] + fill.map_or(0.0, |f| f[c]);
                    row_room += ((MAX_THICKNESS_M - filled) / span).clamp(0.0, 1.0);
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

/// Least displacement over a step, cells, a probed cell counts with when its
/// hit is turned into contact length (`Plate::contact_probe`): a cell of a
/// plate moving `d` cells a step crosses a contact `1 / d` cells long, and
/// below a quarter cell (about an eighth of the top speed) the estimate is
/// held, so a slow plate's single hit never reads as a long contact.
pub const LENGTH_MIN_STEP_CELLS: f64 = 0.25;

/// The share of its drive a weld group of `area_km2` puts against a given
/// contact under `history.contact_measure = length`: 1 up to `drive_km2`
/// (and with the drive off, `drive_km2` 0), then `drive_km2 / area_km2`.
///
/// The force balance of `contact_factor` with the plate's size written out:
/// the drive (mantle traction on the base, the pull of its subducting
/// margins, ridge push) and the basal drag that sets the nominal speed both
/// grow with the plate's area, while the collision's resistance grows with
/// the contact's length. So `v = v0 / (1 + k (L / L0) (A0 / A))`: a plate
/// twice the reference area needs twice the contact to slow as much. India
/// kept converging at 40-50 mm/yr for 50 Myr after its collision, about
/// 2,000-2,500 km, because the Indo-Australian plate is one of the largest and
/// its long Sunda trench kept pulling. Plates at or below the reference keep
/// the fixed scale, so most collisions stop soon and only the largest plates
/// of a world can push on.
pub(super) fn drive_share(area_km2: f64, drive_km2: f64) -> f64 {
    if drive_km2 <= 0.0 || area_km2 <= drive_km2 {
        1.0
    } else {
        drive_km2 / area_km2
    }
}

/// The contact of a weld group under `history.contact_measure = length`, in
/// the place of `contact_share`: its contact length `length_km` over the
/// fixed scale `scale_km`, at most 1 (a contact of the scale or longer is a
/// full head-on collision, as a share of 1 was), times its `drive_share`.
/// A short contact counts the same on a long front as on a short one.
pub(super) fn length_contact(length_km: f64, scale_km: f64, area_km2: f64, drive_km2: f64) -> f64 {
    (length_km / scale_km).clamp(0.0, 1.0) * drive_share(area_km2, drive_km2)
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
/// The thickness crust consumed from a small partner thickens its suture to
/// under the stranded-terrane weld (`history.terrane_weld_km2`, plan
/// 02.6-06): modest, about the crust of a young accreted margin (the
/// Canadian Cordillera's accreted terranes stand on 33-40 km of crust, the
/// sutures a little thicker), not the 75 km cap of a great collision.
pub const TERRANE_SUTURE_M: f64 = 45_000.0;

/// Continental crust a gather consumed under another continent: world cell
/// `cell`, the thickness (metres) of the consumed raster cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Overlap {
    pub(super) cell: usize,
    pub(super) thickness_m: f64,
    /// The plate whose crust was consumed and the plate whose continent it
    /// went under (indices into the plates): a measurement only.
    pub(super) loser: usize,
    pub(super) winner: usize,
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
    /// Of `returned_m_cells`, under `history.overlap = stiff`, the volume
    /// spread as the belt's virtual fill (it counts in the room term and adds
    /// no thickness); 0 otherwise.
    pub fill_m_cells: f64,
    /// Of `lost_cells` and `lost_m_cells`, the crust consumed while either
    /// plate of the pair had already travelled more than `LATE_TRAVEL_KM`
    /// since its first continental contact (plan 02.6-04, a measurement).
    pub late_lost_cells: u64,
    pub late_lost_m_cells: f64,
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
#[cfg(test)]
pub(super) fn thicken(
    plates: &mut [Plate],
    comp: &Composite,
    overlaps: &[Overlap],
    n: usize,
    cell_m: f64,
    rules: (OverlapRule, usize),
    placement: &mut Vec<f64>,
) -> Thickened {
    thicken_with(plates, comp, overlaps, (n, cell_m), rules, None, placement)
}

/// `thicken` with crust consumed from the plates `small` flags thickening
/// only to `cap_m` (the stranded-terrane weld's suture, plan 02.6-06); the
/// rest of their volume is left (returned under cap and stiff). `None` is
/// `thicken` bit for bit.
pub(super) fn thicken_with(
    plates: &mut [Plate],
    comp: &Composite,
    overlaps: &[Overlap],
    (n, cell_m): (usize, f64),
    (rule, stiff_radii): (OverlapRule, usize),
    small: Option<(&[bool], f64)>,
    placement: &mut Vec<f64>,
) -> Thickened {
    if overlaps.is_empty() {
        return Thickened::default();
    }
    let capped = |loser: usize| small.is_some_and(|(s, _)| s.get(loser).copied().unwrap_or(false));
    let mut sources: Vec<(usize, bool, f64, usize)> = overlaps
        .iter()
        .map(|o| (o.cell, capped(o.loser), o.thickness_m, o.loser))
        .collect();
    sources.sort_by_key(|s| (s.0, s.1));
    // Per world cell (and cap): the volume, and (a measurement) the plate
    // whose crust gave the thickest single share of it.
    let mut merged: Vec<(usize, f64, usize, f64, bool)> = Vec::with_capacity(sources.len());
    for (cell, small, v, loser) in sources {
        match merged.last_mut() {
            Some(last) if last.0 == cell && last.4 == small => {
                last.1 += v;
                if v > last.3 {
                    (last.2, last.3) = (loser, v);
                }
            }
            _ => merged.push((cell, v, loser, v, small)),
        }
    }
    let radius = THICKEN_RADIUS_KM * 1000.0 / cell_m;
    let near_cells = NEAR_CONTACT_KM * 1000.0 / cell_m;
    // Each radius's kernel, built the first time a contact needs it.
    let mut kernels: Vec<Option<Vec<Offset>>> = (0..=THICKEN_WIDENINGS).map(|_| None).collect();
    let (mut placed, mut unplaced, mut filled) = (0.0, 0.0, 0.0);
    let mut targets: Vec<Target> = Vec::new();
    // Radii that thicken, then (stiff) the radii the rest fills virtually.
    let (radii, fill_radii) = match rule {
        OverlapRule::Keep => (THICKEN_WIDENINGS as usize + 1, 0),
        OverlapRule::Cap => (1, 0),
        OverlapRule::Stiff => (stiff_radii, THICKEN_WIDENINGS as usize + 1),
    };
    for (cell, volume, loser, _, small_source) in merged {
        let mut left = volume;
        let source = u16::try_from(loser).unwrap_or(NO_SOURCE);
        // The thickness this volume fills to.
        let cap = match small {
            Some((_, cap_m)) if small_source => cap_m,
            _ => MAX_THICKNESS_M,
        };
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
                // The room thickness and the stiff fill leave (the fill is 0
                // under keep and cap): stiff's thickness plus fill is keep's
                // thickness.
                let room = |p: usize, l: usize| {
                    let local = &plates[p].local;
                    cap - local.thickness[l] - local.fill[l]
                };
                let total: f64 = targets
                    .iter()
                    .filter(|t| room(t.plate, t.cell) > 0.0)
                    .map(|t| t.weight)
                    .sum();
                if total <= 0.0 {
                    break;
                }
                let share = left;
                for t in &targets {
                    let local = &mut plates[t.plate].local;
                    let fill = local.fill[t.cell];
                    let thickness = &mut local.thickness[t.cell];
                    let space = cap - *thickness - fill;
                    if space <= 0.0 {
                        continue;
                    }
                    let add = (share * t.weight / total).min(space);
                    *thickness += add;
                    left -= add;
                    placed += add;
                    // Where it landed: a measurement only.
                    let bin = t.distance as usize;
                    if placement.len() <= bin {
                        placement.resize(bin + 1, 0.0);
                    }
                    placement[bin] += add;
                    if t.distance <= near_cells {
                        local.placed_near[t.cell] += add;
                    } else {
                        local.placed_far[t.cell] += add;
                    }
                    vote(
                        &mut local.placed_src[t.cell],
                        &mut local.placed_src_w[t.cell],
                        source,
                        add,
                    );
                }
            }
        }
        // Stiff: what goes back to the mantle still fills the belt in the
        // room term, spread over the rest of keep's radii exactly as keep
        // would spread it, against the room thickness and fill leave.
        let mut virtual_left = left;
        'fill: for (k, slot) in kernels.iter_mut().enumerate().take(fill_radii).skip(radii) {
            if virtual_left <= 1e-6 {
                break;
            }
            let k = slot.get_or_insert_with(|| kernel(radius * f64::from(1u32 << k), n));
            targets_of(comp, n, cell, k, &mut targets);
            for _ in 0..THICKEN_PASSES {
                if virtual_left <= 1e-6 {
                    break 'fill;
                }
                let room = |p: usize, l: usize| {
                    let local = &plates[p].local;
                    MAX_THICKNESS_M - local.thickness[l] - local.fill[l]
                };
                let total: f64 = targets
                    .iter()
                    .filter(|t| room(t.plate, t.cell) > 0.0)
                    .map(|t| t.weight)
                    .sum();
                if total <= 0.0 {
                    break;
                }
                let share = virtual_left;
                for t in &targets {
                    let local = &mut plates[t.plate].local;
                    let space = MAX_THICKNESS_M - local.thickness[t.cell] - local.fill[t.cell];
                    if space <= 0.0 {
                        continue;
                    }
                    let add = (share * t.weight / total).min(space);
                    local.fill[t.cell] += add;
                    virtual_left -= add;
                    filled += add;
                }
            }
        }
        // Below a micrometre of crust the remainder is rounding.
        if left > 1e-6 {
            unplaced += left;
        }
    }
    Thickened {
        placed,
        left: unplaced,
        filled,
    }
}

/// What `thicken` did with the consumed volume, metres x cells.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Thickened {
    /// Thickness added near the contacts.
    pub(super) placed: f64,
    /// Volume that found no room: unplaced under `Keep`, returned to the
    /// mantle under `Cap` and `Stiff`.
    pub(super) left: f64,
    /// Of `left`, under `Stiff`, the volume that still fills the belt in the
    /// room term (`Local::fill`); 0 otherwise.
    pub(super) filled: f64,
}

/// No consumed plate recorded (`Local::placed_src`).
pub const NO_SOURCE: u16 = u16::MAX;

/// One step of a weighted majority vote (Boyer-Moore): the cell's
/// candidate source `src` with weight `w` meets `add` metres from `source`.
/// Whatever source placed more than half of a cell's thickening ends as its
/// candidate. A measurement only (plan 02.6-05's coast belts).
fn vote(src: &mut u16, w: &mut f32, source: u16, add: f64) {
    let add = add as f32;
    if *src == source {
        *w += add;
    } else if *w >= add {
        *w -= add;
    } else {
        *src = source;
        *w = add - *w;
    }
}

/// Plan 02.6-04's radius, km, within which `history.overlap = stiff`
/// thickened by default (`history.stiff_radius_km`; the frozen rule's default
/// is 100 km, `history_params::STIFF_RADIUS_DEFAULT_KM`): the first two of
/// keep's radii
/// (`THICKEN_RADIUS_KM` and its first doubling). Plan 02.6-04 Task 1: under
/// keep with dispersal (c), 62-71 % of the placed volume lands within it
/// (median distance 146-166 km).
pub const STIFF_RADIUS_KM: f64 = 200.0;

/// How many of keep's radii (`THICKEN_RADIUS_KM`, doubled) `stiff` thickens
/// over for a radius of `radius_km`, which must be one of them (100, 200 or
/// 400 km): `None` otherwise.
pub fn stiff_radii(radius_km: f64) -> Option<usize> {
    (0..=2)
        .find(|&k| THICKEN_RADIUS_KM * f64::from(1u32 << k) == radius_km)
        .map(|k| k + 1)
}

/// The virtual fill of `history.overlap = stiff` (`Local::fill`) relaxes
/// as the thickness it stands for would: on every owned continental cell
/// the step's rules neither stamped nor deformed, by `rules::relax`'s factor
/// and slowing, on the excess of thickness plus fill over `base_m`. Only the
/// fill changes.
pub(super) fn relax_fill(plates: &mut [Plate], factor: f64, base_m: f64, t: f64) {
    for plate in plates.iter_mut() {
        let local = &mut plate.local;
        for l in 0..local.owned.len() {
            let worn = local.fill[l] > 0.0
                && local.owned[l]
                && local.crust_type[l] == CONTINENTAL
                && local.orogeny_t[l] < t
                && local.deform_t[l] < t;
            if worn {
                let excess = (local.thickness[l] + local.fill[l] - base_m).max(0.0);
                let share = excess / (excess + super::rules::RESIDUAL_EXCESS_M);
                local.fill[l] *= 1.0 - (1.0 - factor) * share;
            }
        }
    }
}

/// The virtual fill of `history.overlap = stiff` on the world cells of
/// `comp` (0 off continental crust), read from the plates through the
/// composite's raster indices.
pub(super) fn fill_field(plates: &[Plate], comp: &Composite) -> Vec<f64> {
    comp.local
        .iter()
        .zip(&comp.plate_id)
        .map(|(&l, &id)| {
            if l == NO_CELL {
                return 0.0;
            }
            plates
                .get(usize::from(id))
                .and_then(|p| p.local.fill.get(l))
                .copied()
                .unwrap_or(0.0)
        })
        .collect()
}

/// An offset (di, dj) of a kernel, its weight and its distance in cells.
#[derive(Debug, Clone, Copy)]
struct Offset {
    di: i64,
    dj: i64,
    weight: f64,
    distance: f64,
}

/// A continental cell a contact thickens: plate, raster cell, weight and
/// distance from the consumed cell in cells.
#[derive(Debug, Clone, Copy)]
struct Target {
    plate: usize,
    cell: usize,
    weight: f64,
    distance: f64,
}

/// The offsets within `r` cells of a cell on the `n`-cell torus (at most half
/// the side each way), row-major, each with its weight `smoothstep(1 - d /
/// r)`; zero weights left out.
fn kernel(r: f64, n: usize) -> Vec<Offset> {
    let reach = (r.ceil() as i64).min((n / 2) as i64);
    let mut out = Vec::new();
    for dj in -reach..=reach {
        for di in -reach..=reach {
            let d = ((di * di + dj * dj) as f64).sqrt();
            if d < r {
                let w = smoothstep(1.0 - d / r);
                if w > 0.0 {
                    out.push(Offset {
                        di,
                        dj,
                        weight: w,
                        distance: d,
                    });
                }
            }
        }
    }
    out
}

/// The continental cells of `comp` at the offsets of `kernel` from world cell
/// `cell` on the `n`-cell torus.
fn targets_of(comp: &Composite, n: usize, cell: usize, kernel: &[Offset], out: &mut Vec<Target>) {
    out.clear();
    let (ci, cj) = ((cell % n) as i64, (cell / n) as i64);
    let wrap = |k: i64| k.rem_euclid(n as i64) as usize;
    for o in kernel {
        let c = wrap(cj + o.dj) * n + wrap(ci + o.di);
        if comp.crust_type[c] == CONTINENTAL && comp.local[c] != NO_CELL {
            out.push(Target {
                plate: usize::from(comp.plate_id[c]),
                cell: comp.local[c],
                weight: o.weight,
                distance: o.distance,
            });
        }
    }
}

/// Travel past its first continental contact beyond which a plate's
/// consumption counts as late (`OverlapBudget::late_lost_m_cells`), km: the
/// user's reading (2026-12-03) that the slowing is too weak.
pub const LATE_TRAVEL_KM: f64 = 200.0;
/// Distance from the consumed cell within which the overlap thickening counts
/// as near the contact (`Local::placed_near`), km.
pub const NEAR_CONTACT_KM: f64 = 200.0;
/// Contact share from which `ContactDiag::after_firm_contact` counts a
/// plate's contact as begun: a tenth of its advancing front, a factor of 0.71
/// on fresh crust.
pub const FIRM_CONTACT_SHARE: f64 = 0.1;
/// Contact length, km, from which a contact counts as firm when the share
/// does not (`ContactDiag::after_firm_length`, the stall split): a tenth of
/// plan 02.6-05's first contact scale (300 km), as a share of 0.1 is a tenth
/// of the front. It stays 30 km under the frozen 100 km scale, so the stall
/// split and the bars keep one meaning.
pub const FIRM_CONTACT_KM: f64 = 30.0;
/// Whether a step's contact is firm: share at least `FIRM_CONTACT_SHARE` or
/// length at least `FIRM_CONTACT_KM`.
pub fn is_firm(share: f64, length_km: f64) -> bool {
    share >= FIRM_CONTACT_SHARE || length_km >= FIRM_CONTACT_KM
}
/// Width of the windows over which `AfterContact::factor_windows` averages
/// the contact factor, Myr.
pub const AFTER_CONTACT_WINDOW_MYR: f64 = 10.0;

/// One plate's steps under the proportional contact rule, from the step it
/// first exists: its travel after each step (cells), and the step's contact
/// factor, contact share and room (its weld group's) and continental area.
#[derive(Debug, Default, Clone)]
struct PlateLog {
    from_step: usize,
    travel: Vec<f64>,
    factor: Vec<f32>,
    share: Vec<f32>,
    room: Vec<f32>,
    km2: Vec<f32>,
    /// The weld group's contact length, km, and area, km2 (plan 02.6-05).
    length: Vec<f32>,
    area: Vec<f32>,
    /// The plate's drawn speed, mm/yr, and whether it moved with welded
    /// halves.
    nominal: Vec<f32>,
    welded: Vec<bool>,
}

/// One step of every plate for `ContactLog::push`, in plate order: the weld
/// group's contact share, room, contact length (km) and area (km2), the
/// plate's continental area (km2), drawn speed (mm/yr) and whether it is
/// welded to another plate.
pub(super) struct StepLog<'a> {
    pub(super) share: &'a [f64],
    pub(super) room: &'a [f64],
    pub(super) length_km: &'a [f64],
    pub(super) area_km2: &'a [f64],
    pub(super) km2: &'a [f64],
    pub(super) nominal_mm_yr: &'a [f64],
    pub(super) welded: &'a [bool],
}

/// The crust one plate lost to overlaps (plan 02.6-05): cells and metres x
/// cells, and the step of its first loss.
#[derive(Debug, Default, Clone, Copy)]
struct Loss {
    cells: u64,
    m_cells: f64,
    first_step: Option<usize>,
}

/// What the proportional contact rule did to every plate, step by step, and
/// where its thickening landed: a measurement for plan 02.6-04's diagnoses
/// (it changes no history bit, and the legacy rule never fills it).
#[derive(Debug, Default)]
pub(super) struct ContactLog {
    plates: Vec<PlateLog>,
    /// Per plate, its travel (cells) at the start of the step of its first
    /// continental contact; `None` before it.
    first_travel: Vec<Option<f64>>,
    /// Overlap thickening placed at each whole-cell distance from the
    /// consumed cell that produced it, metres x cells.
    pub(super) placement: Vec<f64>,
    /// Per plate, the continental crust the gathers consumed from it, and
    /// the crust consumed under its continent (as the winner).
    losses: Vec<Loss>,
    gains: Vec<Loss>,
    /// Per plate, the step a weld moved its continent onto another plate
    /// (plan 02.6-06); its travel after contact ends there.
    docked: Vec<Option<usize>>,
    /// Per plate pair (lower index first), the last step an overlap
    /// consumed crust between them (plan 02.6-07's active belts).
    pair_last: std::collections::BTreeMap<(usize, usize), usize>,
}

impl ContactLog {
    /// A weld moved plate `i`'s continent onto another plate in step `step`.
    pub(super) fn dock(&mut self, i: usize, step: usize) {
        if self.docked.len() <= i {
            self.docked.resize(i + 1, None);
        }
        self.docked[i].get_or_insert(step);
    }

    /// Before the moves of step `step`: plates with a contact share above 0
    /// that never touched before start their contact now, at `travel`.
    pub(super) fn touch(&mut self, share: &[f64], travel: &[f64]) {
        self.first_travel.resize(share.len(), None);
        for (i, &c) in share.iter().enumerate() {
            if c > 0.0 && self.first_travel[i].is_none() {
                self.first_travel[i] = Some(travel[i]);
            }
        }
    }

    /// Whether plate `i` has travelled more than `LATE_TRAVEL_KM` since its
    /// first contact, with `travel` its travel now (cells).
    pub(super) fn late(&self, i: usize, travel: f64, km_per_cell: f64) -> bool {
        self.first_travel
            .get(i)
            .copied()
            .flatten()
            .is_some_and(|t0| (travel - t0) * km_per_cell > LATE_TRAVEL_KM)
    }

    /// After the moves of step `step`: every plate's travel, factor and the
    /// rest of `s`.
    pub(super) fn push(&mut self, step: usize, travel: &[f64], factor: &[f64], s: &StepLog<'_>) {
        while self.plates.len() < travel.len() {
            self.plates.push(PlateLog {
                from_step: step,
                ..PlateLog::default()
            });
        }
        for (i, log) in self.plates.iter_mut().enumerate() {
            log.travel.push(travel[i]);
            log.factor.push(factor[i] as f32);
            log.share.push(s.share[i] as f32);
            log.room.push(s.room[i] as f32);
            log.km2.push(s.km2[i] as f32);
            log.length.push(s.length_km[i] as f32);
            log.area.push(s.area_km2[i] as f32);
            log.nominal.push(s.nominal_mm_yr[i] as f32);
            log.welded.push(s.welded[i]);
        }
    }

    /// The gathers of step `step` consumed `overlaps`: each loser's loss.
    pub(super) fn lose(&mut self, step: usize, overlaps: &[Overlap]) {
        for o in overlaps {
            if self.losses.len() <= o.loser {
                self.losses.resize(o.loser + 1, Loss::default());
            }
            let loss = &mut self.losses[o.loser];
            loss.cells += 1;
            loss.m_cells += o.thickness_m;
            loss.first_step.get_or_insert(step);
            if self.gains.len() <= o.winner {
                self.gains.resize(o.winner + 1, Loss::default());
            }
            let gain = &mut self.gains[o.winner];
            gain.cells += 1;
            gain.m_cells += o.thickness_m;
            gain.first_step.get_or_insert(step);
            self.pair_last
                .insert((o.loser.min(o.winner), o.loser.max(o.winner)), step);
        }
    }

    /// The plate pairs (lower index first) an overlap consumed crust
    /// between at step `from` or later.
    pub(super) fn pairs_since(&self, from: usize) -> Vec<(u16, u16)> {
        self.pair_last
            .iter()
            .filter(|&(_, &last)| last >= from)
            .map(|(&(a, b), _)| (a as u16, b as u16))
            .collect()
    }

    /// Every plate under whose continent the gathers consumed crust, with
    /// steps of `dt` Myr and cells of `cell_km2`: its weld group's area and
    /// its continental area at its first such step, km2, the crust consumed
    /// under it, km2, its travel from then to the present, km (on cells of
    /// `km_per_cell`), and its mean contact length while in contact, km.
    pub(super) fn consumers(&self, (dt, cell_km2, km_per_cell): (f64, f64, f64)) -> Vec<Consumer> {
        self.gains
            .iter()
            .enumerate()
            .filter_map(|(p, gain)| {
                let first = gain.first_step?;
                let log = self.plates.get(p)?;
                let k = first.checked_sub(log.from_step)?;
                let at = |v: &[f32]| v.get(k).copied().map_or(0.0, f64::from);
                let before = if k == 0 { 0.0 } else { log.travel[k - 1] };
                let contact: Vec<f64> = log
                    .length
                    .iter()
                    .filter(|&&l| l > 0.0)
                    .map(|&l| f64::from(l))
                    .collect();
                Some(Consumer {
                    rank: p as u8,
                    first_myr: first as f64 * dt,
                    area_km2: at(&log.area),
                    continental_km2: at(&log.km2),
                    consumed_km2: gain.cells as f64 * cell_km2,
                    travel_km: (log.travel.last().copied().unwrap_or(before) - before)
                        * km_per_cell,
                    mean_length_km: if contact.is_empty() {
                        0.0
                    } else {
                        contact.iter().sum::<f64>() / contact.len() as f64
                    },
                })
            })
            .collect()
    }
}

/// A continental plate after its first contact (plan 02.6-04).
#[derive(Debug, Clone, PartialEq)]
pub struct AfterContact {
    pub rank: u8,
    /// History time of the first contact, Myr.
    pub first_t_myr: f64,
    /// Continental area then, km2.
    pub continental_km2: f64,
    /// Distance travelled from the first contact until it stalled (its
    /// realised speed over `RECENT_MOTION_MYR` under
    /// `STALLED_MIN_NOMINAL_MM_YR`), or until the present, km, and the time
    /// that took, Myr.
    pub travel_km: f64,
    pub time_myr: f64,
    pub stalled: bool,
    /// Mean contact share and room over the steps it was in contact.
    pub mean_share: f64,
    pub mean_room: f64,
    /// Its weld group's area at the first contact, km2, and mean contact
    /// length while in contact, km (plan 02.6-05).
    pub area_km2: f64,
    pub mean_length_km: f64,
    /// Mean contact factor in each `AFTER_CONTACT_WINDOW_MYR` window from
    /// the first contact to the present (full windows only).
    pub factor_windows: Vec<f64>,
}

/// Plan 02.6-04's diagnoses of a proportional history.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ContactDiag {
    /// Every continental plate that touched (contact share above 0), from
    /// its first contact.
    pub after_contact: Vec<AfterContact>,
    /// The same from the first step its contact share reached
    /// `FIRM_CONTACT_SHARE`.
    pub after_firm_contact: Vec<AfterContact>,
    /// The same from the first step its contact was firm by share or length
    /// (`is_firm`; plan 02.6-05).
    pub after_firm_length: Vec<AfterContact>,
    /// The speed-rule stalls of every motion window split by cause.
    pub stall_split: Vec<StallSplit>,
    /// Per plate (index = plate), in a firm collision over the last motion
    /// window, stalled or not (`ContactLog::firm_at_end`; plan 02.6-08).
    pub firm_at_end: Vec<bool>,
    /// Every plate that lost continental crust to an overlap.
    pub partners: Vec<Partner>,
    /// Every plate under whose continent an overlap consumed crust.
    pub consumers: Vec<Consumer>,
    /// The welds of plan 02.6-06, in order (empty with both welds off).
    pub welds: Vec<super::weld::Weld>,
    /// The plate pairs (lower index first) whose overlaps still consumed
    /// crust in the last `RECENT_MOTION_MYR` window: converging contact at
    /// the present (plan 02.6-07's active belts).
    pub active_pairs: Vec<(u16, u16)>,
    /// Per present cell, the plate whose consumed crust placed most of its
    /// overlap thickening (`NO_SOURCE` for none), n x n.
    pub placed_src: Vec<u16>,
    /// Overlap thickening placed at each whole-cell distance from the
    /// consumed cell that produced it, metres x cells.
    pub placement: Vec<f64>,
    /// The present cells' overlap thickening from within
    /// `NEAR_CONTACT_KM` and from farther, metres (n x n; before relaxation).
    pub placed_near_m: Vec<f64>,
    pub placed_far_m: Vec<f64>,
}

impl ContactLog {
    /// Each plate's motion after the first step whose contact share and
    /// length (km) pass `start`, with steps of `dt` Myr on cells of
    /// `km_per_cell`, stalls judged over `window` steps; plates with less than
    /// `min_km2` of continent then left out.
    pub(super) fn after_contact(
        &self,
        start: &dyn Fn(f64, f64) -> bool,
        (dt, km_per_cell, window): (f64, f64, usize),
        min_km2: f64,
    ) -> Vec<AfterContact> {
        let per_window = ((AFTER_CONTACT_WINDOW_MYR / dt).round() as usize).max(1);
        let mut out = Vec::new();
        for (rank, log) in self.plates.iter().enumerate() {
            let Some(k0) = (0..log.share.len())
                .find(|&k| start(f64::from(log.share[k]), f64::from(log.length[k])))
            else {
                continue;
            };
            if f64::from(log.km2[k0]) < min_km2 {
                continue;
            }
            // Travel before the first contact step's move, then after each step.
            let before = if k0 == 0 { 0.0 } else { log.travel[k0 - 1] };
            let at = |j: usize| {
                if j == 0 {
                    before
                } else {
                    log.travel[k0 + j - 1]
                }
            };
            // A plate whose continent a weld moved onto another plate ends
            // its travel with that step (plan 02.6-06).
            let len = match self.docked.get(rank).copied().flatten() {
                Some(s) => (s + 1).saturating_sub(log.from_step + k0),
                None => log.travel.len() - k0,
            }
            .min(log.travel.len() - k0);
            let speed = |j: usize| (at(j) - at(j - window)) * km_per_cell / (window as f64 * dt);
            let stall =
                (window..=len).find(|&j| speed(j) < super::history::STALLED_MIN_NOMINAL_MM_YR);
            let end = stall.unwrap_or(len);
            let contact: Vec<usize> = (k0..log.share.len())
                .filter(|&k| log.share[k] > 0.0)
                .collect();
            let mean = |v: &[f32]| {
                if contact.is_empty() {
                    0.0
                } else {
                    contact.iter().map(|&k| f64::from(v[k])).sum::<f64>() / contact.len() as f64
                }
            };
            out.push(AfterContact {
                rank: rank as u8,
                first_t_myr: (log.from_step + k0) as f64 * dt,
                continental_km2: f64::from(log.km2[k0]),
                travel_km: (at(end) - before) * km_per_cell,
                time_myr: end as f64 * dt,
                stalled: stall.is_some(),
                mean_share: mean(&log.share),
                mean_room: mean(&log.room),
                area_km2: f64::from(log.area[k0]),
                mean_length_km: mean(&log.length),
                factor_windows: log.factor[k0..]
                    .chunks_exact(per_window)
                    .map(|w| w.iter().map(|&f| f64::from(f)).sum::<f64>() / w.len() as f64)
                    .collect(),
            });
        }
        out
    }

    /// The speed-rule stalls of each of `windows` (each `steps` steps long,
    /// of `dt` Myr) split by cause: plates owning cells at the window's end
    /// whose realised speed is under `STALLED_MIN_NOMINAL_MM_YR`, and of them
    /// those whose weld group's contact was firm (`is_firm`) in at least half
    /// of the window's steps, those in contact (share above 0) as often but
    /// never as firmly, those drawn slower than that speed without contact,
    /// and the rest; and the welded ones among the stalled.
    /// Per plate, whether it was in a firm collision over the last of
    /// `windows` (each `steps` steps long, of `dt` Myr): its weld group's
    /// contact firm (`is_firm`) in at least half of the window's steps, as
    /// `stall_split` counts firm, whatever its speed (plan 02.6-08, the
    /// motion bar of DEC-P25-13). Plates owning no cells at the window's end
    /// are false. Empty without a window.
    pub(super) fn firm_at_end(
        &self,
        windows: &[super::history::MotionWindow],
        dt: f64,
        steps: usize,
    ) -> Vec<bool> {
        let Some(w) = windows.last() else {
            return Vec::new();
        };
        let end = (w.t_myr / dt).round() as usize;
        let begin = end.saturating_sub(steps);
        (0..w.realised_mm_yr.len())
            .map(|p| {
                w.owns_cells[p]
                    && self.plates.get(p).is_some_and(|log| {
                        let ks: Vec<usize> = (begin.max(log.from_step)..end)
                            .map(|s| s - log.from_step)
                            .filter(|&k| k < log.share.len())
                            .collect();
                        let half = ks.len().div_ceil(2).max(1);
                        ks.iter()
                            .filter(|&&k| {
                                is_firm(f64::from(log.share[k]), f64::from(log.length[k]))
                            })
                            .count()
                            >= half
                    })
            })
            .collect()
    }

    pub(super) fn stall_split(
        &self,
        windows: &[super::history::MotionWindow],
        dt: f64,
        steps: usize,
    ) -> Vec<StallSplit> {
        let slow = super::history::STALLED_MIN_NOMINAL_MM_YR;
        windows
            .iter()
            .map(|w| {
                let end = (w.t_myr / dt).round() as usize;
                let begin = end.saturating_sub(steps);
                let mut row = StallSplit {
                    t_myr: w.t_myr,
                    ..StallSplit::default()
                };
                for (p, &v) in w.realised_mm_yr.iter().enumerate() {
                    if !w.owns_cells[p] {
                        continue;
                    }
                    row.plates += 1;
                    if v >= slow {
                        continue;
                    }
                    row.stalled += 1;
                    let Some(log) = self.plates.get(p) else {
                        row.other += 1;
                        continue;
                    };
                    let ks: Vec<usize> = (begin.max(log.from_step)..end)
                        .map(|s| s - log.from_step)
                        .filter(|&k| k < log.share.len())
                        .collect();
                    let count = |f: &dyn Fn(usize) -> bool| ks.iter().filter(|&&k| f(k)).count();
                    let half = ks.len().div_ceil(2).max(1);
                    let firm =
                        count(&|k| is_firm(f64::from(log.share[k]), f64::from(log.length[k])));
                    let touching = count(&|k| log.share[k] > 0.0 || log.length[k] > 0.0);
                    let drawn_slow = count(&|k| f64::from(log.nominal[k]) < slow);
                    if firm >= half {
                        row.firm += 1;
                    } else if touching >= half {
                        row.contact += 1;
                    } else if drawn_slow >= half {
                        row.drawn_slow += 1;
                    } else {
                        row.other += 1;
                    }
                    if count(&|k| log.welded[k]) >= half {
                        row.welded += 1;
                    }
                }
                row
            })
            .collect()
    }

    /// Every plate that lost continental crust to an overlap, with steps of
    /// `dt` Myr and cells of `cell_km2`; `end_km2` gives a plate's present
    /// continental area and `rift_child` whether a microcontinent rift tore
    /// it off.
    pub(super) fn partners(
        &self,
        (dt, cell_km2): (f64, f64),
        end_km2: &dyn Fn(usize) -> f64,
        rift_child: &dyn Fn(usize) -> bool,
    ) -> Vec<Partner> {
        self.losses
            .iter()
            .enumerate()
            .filter_map(|(p, loss)| {
                let first = loss.first_step?;
                let before = self
                    .plates
                    .get(p)
                    .and_then(|log| {
                        let k = first.checked_sub(log.from_step)?;
                        log.km2.get(k).copied()
                    })
                    .map_or(0.0, f64::from);
                Some(Partner {
                    rank: p as u8,
                    first_loss_myr: first as f64 * dt,
                    first_km2: before,
                    end_km2: end_km2(p),
                    lost_km2: loss.cells as f64 * cell_km2,
                    lost_km3: loss.m_cells / 1000.0 * cell_km2,
                    rift_child: rift_child(p),
                })
            })
            .collect()
    }
}

/// The speed-rule stalls of one motion window by cause (plan 02.6-05).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StallSplit {
    /// History time at the end of the window, Myr.
    pub t_myr: f64,
    /// Plates owning cells at its end, and of them stalled by the speed rule.
    pub plates: usize,
    pub stalled: usize,
    /// Of the stalled: firm contact in at least half the window's steps; in
    /// contact as often but not firm; drawn slower than the speed rule's
    /// threshold without contact; the rest.
    pub firm: usize,
    pub contact: usize,
    pub drawn_slow: usize,
    pub other: usize,
    /// Of the stalled, welded to another plate in at least half the steps.
    pub welded: usize,
}

/// A plate under whose continent overlaps consumed crust (plan 02.6-05).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Consumer {
    pub rank: u8,
    /// History time of the first consumption under it, Myr; its weld
    /// group's area and its continental area then, km2.
    pub first_myr: f64,
    pub area_km2: f64,
    pub continental_km2: f64,
    /// Crust consumed under it over the history, km2.
    pub consumed_km2: f64,
    /// Its travel from that first consumption to the present, km, and its
    /// mean contact length while in contact, km.
    pub travel_km: f64,
    pub mean_length_km: f64,
}

/// A plate that lost continental crust to overlaps (plan 02.6-05).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Partner {
    pub rank: u8,
    /// History time of its first loss, Myr, and its continental area then
    /// (before that step's loss) and at the present, km2.
    pub first_loss_myr: f64,
    pub first_km2: f64,
    pub end_km2: f64,
    /// Continental crust consumed from it over the history, km2 and km3.
    pub lost_km2: f64,
    pub lost_km3: f64,
    /// Whether a microcontinent rift tore it off another plate (a rift
    /// sliver).
    pub rift_child: bool,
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
    fn travel_after_contact_runs_from_the_first_contact_to_the_stall() {
        // One plate, 1 Myr steps on 10 km cells, 10-step stall windows: it
        // moves a cell a step, touches at step 5, keeps 0.8 of its step (8
        // mm/yr) for 20 steps, then stops.
        let mut log = ContactLog::default();
        let mut travel = 0.0;
        for step in 0..60 {
            let (share, factor) = match step {
                0..5 => (0.0, 1.0),
                5..25 => (0.05, 0.8),
                _ => (1.0, 0.0),
            };
            log.touch(&[share], &[travel]);
            travel += factor;
            log.push(
                step,
                &[travel],
                &[factor],
                &StepLog {
                    share: &[share],
                    room: &[0.5],
                    length_km: &[0.0],
                    area_km2: &[1e6],
                    km2: &[50_000.0],
                    nominal_mm_yr: &[10.0],
                    welded: &[false],
                },
            );
        }
        let at = log.after_contact(&|c, _| c > 0.0, (1.0, 10.0, 10), 10_000.0);
        assert_eq!(at.len(), 1);
        let a = &at[0];
        assert_eq!(a.first_t_myr, 5.0);
        // 20 steps of 8 km; the window ending 24 steps after the contact holds
        // 6 moving steps, 4.8 mm/yr, the first under 5 mm/yr.
        assert!(a.stalled);
        assert!((a.travel_km - 160.0).abs() < 1e-9, "{}", a.travel_km);
        assert_eq!(a.time_myr, 24.0);
        assert!((a.factor_windows[0] - 0.8).abs() < 1e-6);
        assert_eq!(a.factor_windows[2], 0.0);
        // The firm start (share 0.1) is the stop at step 25.
        let firm = log.after_contact(&|c, _| c > FIRM_CONTACT_SHARE, (1.0, 10.0, 10), 10_000.0);
        assert_eq!(firm[0].first_t_myr, 25.0);
        assert_eq!(firm[0].travel_km, 0.0);
        // Late: past 200 km of travel since the first contact.
        assert!(!log.late(0, 5.0 + 20.0, 10.0));
        assert!(log.late(0, 5.0 + 21.0, 10.0));
        // A plate too small is left out.
        assert!(
            log.after_contact(&|c, _| c > 0.0, (1.0, 10.0, 10), 100_000.0)
                .is_empty()
        );
    }

    #[test]
    fn length_counts_a_short_contact_the_same_on_any_front() {
        // 10 cells of 4.8 km (48 km) on a 1,000-cell front: by share 1 %,
        // by length 16 % of the 300 km scale.
        let k = resistance_of(0.05);
        let by_share = contact_factor_with(contact_share(1000, 10), 1.0, k);
        let by_length = contact_factor_with(length_contact(48.0, 300.0, 5e5, 1e6), 1.0, k);
        assert!(by_share > 0.8, "{by_share}");
        assert!(by_length < 0.3, "{by_length}");
        // The same contact on a short front reads the same length.
        assert_eq!(
            length_contact(48.0, 300.0, 5e5, 1e6),
            length_contact(48.0, 300.0, 1e5, 1e6)
        );
        // A contact of the scale or longer is a full head-on collision.
        assert_eq!(length_contact(900.0, 300.0, 5e5, 1e6), 1.0);
        let full = contact_factor_with(1.0, 1.0, k);
        assert!((full - 0.05).abs() < 1e-12);
        // A group of four times the drive area takes a quarter of it.
        assert!((length_contact(900.0, 300.0, 4e6, 1e6) - 0.25).abs() < 1e-12);
        assert_eq!(drive_share(4e6, 0.0), 1.0, "drive off");
        assert_eq!(drive_share(1e6, 1e6), 1.0);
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
