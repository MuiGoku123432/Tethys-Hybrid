//! Pass crossings of long belts and the belt-front profile (plan 02.8-02).
//! Measurement only: nothing here changes a world.
//!
//! - **The grid** is the playable square at the broad cell (800 m on a
//!   196,608-block world): the broad height, and the present orogeny type and
//!   age of the coarse history cell under each cell's centre (the fields the
//!   broad and region passes sample).
//! - **Long belts** are 4-connected land components of belt codes (1
//!   collision, 2 arc, 5 terrane, 6 retro-arc), young and relict apart
//!   (`uplift::setting_of`), whose principal-axis length is at least
//!   `RANGE_MIN_LENGTH_KM` and length over mean width at least
//!   `RANGE_MIN_ELONGATION` (the range rule). Belts, not the height-threshold
//!   ranges, because a range at a threshold is split wherever a saddle dips
//!   below it, which would hide the very passes being measured.
//! - **Passes.** Transects cross each belt's principal axis every
//!   `TRANSECT_SPACING_KM`. Each has a corridor `CORRIDOR_WIDTH_KM` wide along
//!   strike, reaching `CORRIDOR_REACH_KM` past the belt on both sides. The pass
//!   height is the lowest height at which land beyond the belt on one side
//!   joins land beyond it on the other through the corridor's land: its cells
//!   sorted by height (ties by cell index) and merged with a union-find. The
//!   corridor stops a route walking round the belt's end. The crest is the
//!   highest belt cell on the transect line. The gentlest route's steepest
//!   grade is the smallest possible largest grade between neighbouring cells
//!   on a route that stays at or under the pass height (the same merge, over
//!   neighbour pairs sorted by grade).
//! - **Fronts.** Front cells are belt cells beside land of no belt code. A
//!   belt's foreland level is the median height of such land 20-50 km outside
//!   the belt; the profile is the median height of the belt's cells in 4 km
//!   bins of distance inward from the nearest land of no belt code, on cells
//!   nearer that land than the sea. Each rise is where the profile first
//!   passes foreland + 500, + 1,000 and + 2,000 m, read between bin centres.

use super::components;
use super::uplift::setting_of;
use super::world::{RANGE_MIN_ELONGATION, RANGE_MIN_LENGTH_KM, length_km};
use crate::params::{COARSE_CELL_BLOCKS, WORLD_METRES_PER_BLOCK};
use crate::stages::tectonics::history::RETRO_ARC_CODE;
use crate::stages::tectonics::rules::distance_transform;
use crate::world::World;

/// Orogeny codes of belts: collision, arc, terrane, retro-arc.
pub const BELT_CODES: [u8; 4] = [1, 2, 5, RETRO_ARC_CODE];
/// Transects every this many km along a belt's axis (proposal S).
pub const TRANSECT_SPACING_KM: f64 = 100.0;
/// A transect's corridor is this wide along strike, km (proposal W).
pub const CORRIDOR_WIDTH_KM: f64 = 150.0;
/// ... and reaches this far past the belt on both sides, km (proposal M).
pub const CORRIDOR_REACH_KM: f64 = 50.0;
/// The pass-to-crest share the report counts against (proposal f).
pub const PASS_FRACTION: f64 = 0.5;
/// A transect whose belt spans more than this across the axis inside its
/// corridor (a belt bending back across its own axis) is skipped, km.
pub const CORRIDOR_MAX_ACROSS_KM: f64 = 800.0;
/// The front profile's bin width, km.
pub const FRONT_BIN_KM: f64 = 4.0;
/// The profile is read to this distance inward, km.
pub const FRONT_REACH_KM: f64 = 200.0;
/// The foreland is land of no belt code this far outside the belt, km.
pub const FORELAND_KM: (f64, f64) = (20.0, 50.0);
/// The rises the profile is read at, m above the foreland.
pub const FRONT_RISES_M: [f64; 3] = [500.0, 1000.0, 2000.0];
/// The body is the belt's cells at least this far inside, km.
pub const BODY_INSIDE_KM: f64 = 40.0;
/// Distances are taken over the belt's bounding box grown by this, km, so
/// every distance under it is exact (one further away is at least this).
pub const FRONT_PAD_KM: f64 = 100.0;

/// The playable square at the broad cell.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayableGrid {
    pub n: usize,
    pub cell_km: f64,
    /// Broad height, m.
    pub height: Vec<f32>,
    /// Present orogeny code of the history cell under each cell.
    pub code: Vec<u8>,
    /// `uplift::SETTINGS` index of each cell (`setting_of` on the present
    /// orogeny code and age).
    pub setting: Vec<u8>,
}

impl PlayableGrid {
    pub fn land(&self, i: usize) -> bool {
        self.height[i] > 0.0
    }

    fn belt(&self, i: usize) -> bool {
        BELT_CODES.contains(&self.code[i])
    }
}

/// The playable grid of `world`.
pub fn playable_grid(world: &World) -> PlayableGrid {
    let geometry = &world.config.spec.geometry;
    let broad = &world.broad;
    let cells = broad.spec.cells as usize;
    let cb = broad.spec.cell_blocks;
    let apron = (-broad.spec.origin / cb) as usize;
    let n = geometry.broad_cells() as usize;
    let domain = geometry.domain_blocks;
    let (ox, oz) = world.crop.offset_blocks;
    let h = &world.history;
    // note: the world report's own mapping (`world::world_report`), repeated:
    // the coarse history cell under a playable broad cell's centre.
    let coarse = |c: usize, offset: i64| {
        let block = c as i64 * cb + cb / 2 + offset;
        (block.rem_euclid(domain) / COARSE_CELL_BLOCKS) as usize
    };
    let mut height = Vec::with_capacity(n * n);
    let mut code = Vec::with_capacity(n * n);
    let mut setting = Vec::with_capacity(n * n);
    for z in 0..n {
        let row = coarse(z, oz) * h.n;
        for x in 0..n {
            let c = row + coarse(x, ox);
            height.push(broad.height[(apron + z) * cells + apron + x]);
            code.push(h.present.orogeny_type[c]);
            setting.push(setting_of(h.present.orogeny_type[c], h.present.orogeny_age[c]) as u8);
        }
    }
    PlayableGrid {
        n,
        cell_km: cb as f64 * WORLD_METRES_PER_BLOCK / 1000.0,
        height,
        code,
        setting,
    }
}

/// A belt's principal axis: its centroid and unit direction, in cells.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Axis {
    centre: (f64, f64),
    along: (f64, f64),
}

impl Axis {
    /// Along-axis and across-axis coordinates of cell `i`'s centre, in cells.
    fn coords(&self, i: usize, n: usize) -> (f64, f64) {
        let (x, z) = ((i % n) as f64 + 0.5, (i / n) as f64 + 0.5);
        let (dx, dz) = (x - self.centre.0, z - self.centre.1);
        (
            dx * self.along.0 + dz * self.along.1,
            -dx * self.along.1 + dz * self.along.0,
        )
    }
}

fn axis(cells: &[usize], n: usize) -> Axis {
    let m = cells.len() as f64;
    let (mut sx, mut sz) = (0.0, 0.0);
    for &c in cells {
        sx += (c % n) as f64 + 0.5;
        sz += (c / n) as f64 + 0.5;
    }
    let (mx, mz) = (sx / m, sz / m);
    let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
    for &i in cells {
        let (dx, dz) = ((i % n) as f64 + 0.5 - mx, (i / n) as f64 + 0.5 - mz);
        a += dx * dx;
        b += dx * dz;
        c += dz * dz;
    }
    let lambda = (a + c) / 2.0 + (((a - c) / 2.0) * ((a - c) / 2.0) + b * b).sqrt();
    // Two forms of the eigenvector; the longer is the better conditioned.
    let (v1, v2) = ((b, lambda - a), (lambda - c, b));
    let v = if v1.0 * v1.0 + v1.1 * v1.1 >= v2.0 * v2.0 + v2.1 * v2.1 {
        v1
    } else {
        v2
    };
    let norm = (v.0 * v.0 + v.1 * v.1).sqrt();
    let along = if norm > 1e-12 {
        (v.0 / norm, v.1 / norm)
    } else if a >= c {
        (1.0, 0.0)
    } else {
        (0.0, 1.0)
    };
    Axis {
        centre: (mx, mz),
        along,
    }
}

/// One long belt.
#[derive(Debug, Clone, PartialEq)]
pub struct Belt {
    /// Young (collision or arc setting) or relict.
    pub young: bool,
    pub cells: Vec<usize>,
    pub length_km: f64,
    pub area_km2: f64,
    axis: Axis,
}

/// The long belts of `g`, young first, each set in row-major order of its
/// first cell.
pub fn long_belts(g: &PlayableGrid) -> Vec<Belt> {
    let n = g.n;
    let mut out = Vec::new();
    for young in [true, false] {
        let mask: Vec<bool> = (0..n * n)
            .map(|i| g.land(i) && g.belt(i) && (g.setting[i] != 5) == young)
            .collect();
        for c in components(&mask, n, n) {
            let length = length_km(&c.cells, n, g.cell_km);
            let area = c.cells.len() as f64 * g.cell_km * g.cell_km;
            if length >= RANGE_MIN_LENGTH_KM && length * length / area >= RANGE_MIN_ELONGATION {
                let axis = axis(&c.cells, n);
                out.push(Belt {
                    young,
                    cells: c.cells,
                    length_km: length,
                    area_km2: area,
                    axis,
                });
            }
        }
    }
    out
}

/// One transect across a belt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transect {
    /// The pass height, m; `None` when no land route joins the two sides in
    /// the corridor.
    pub pass_m: Option<f32>,
    /// The highest belt cell on the transect line, m.
    pub crest_m: f32,
    /// The gentlest route's steepest grade, % (rise over run between
    /// neighbouring cells), at or under the pass height.
    pub grade_pct: Option<f64>,
}

/// One belt's front profile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Front {
    pub foreland_m: f64,
    /// Inward distance (km) at which the profile first passes each of
    /// `FRONT_RISES_M` above the foreland; `None` when it does not.
    pub rise_km: [Option<f64>; 3],
    /// Median height of the belt's cells at least `BODY_INSIDE_KM` inside;
    /// `None` when it has none.
    pub body_m: Option<f64>,
}

/// One long belt's pass and front numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct BeltLine {
    pub young: bool,
    pub length_km: f64,
    pub area_km2: f64,
    pub transects: Vec<Transect>,
    /// Transects skipped because the belt bends back across them.
    pub skipped: usize,
    /// `None` when the belt has no land of no belt code beside it.
    pub front: Option<Front>,
}

/// Union-find with a flag pair per root.
struct Merge {
    parent: Vec<u32>,
    sides: Vec<u8>,
}

impl Merge {
    fn new(sides: Vec<u8>) -> Merge {
        Merge {
            parent: (0..sides.len() as u32).collect(),
            sides,
        }
    }

    fn find(&mut self, mut i: u32) -> u32 {
        while self.parent[i as usize] != i {
            let p = self.parent[i as usize];
            self.parent[i as usize] = self.parent[p as usize];
            i = p;
        }
        i
    }

    /// Joins `a` and `b`; true when the joined set holds both sides.
    fn union(&mut self, a: u32, b: u32) -> bool {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            let (lo, hi) = (ra.min(rb), ra.max(rb));
            self.parent[hi as usize] = lo;
            self.sides[lo as usize] |= self.sides[hi as usize];
        }
        self.sides[ra.min(rb) as usize] == 3
    }
}

/// The transect of `belt` at axis position `t` (cells), with `coords` the
/// axis coordinates of its cells; `None` when skipped (no belt cell on the
/// line, or the belt bends back across it).
fn transect(g: &PlayableGrid, belt: &Belt, coords: &[(f64, f64)], t: f64) -> Option<Transect> {
    let n = g.n;
    let half_w = CORRIDOR_WIDTH_KM / g.cell_km / 2.0;
    let reach = CORRIDOR_REACH_KM / g.cell_km;
    let (mut s_lo, mut s_hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut crest = f32::NEG_INFINITY;
    for (&i, &(ti, si)) in belt.cells.iter().zip(coords) {
        if (ti - t).abs() <= half_w {
            s_lo = s_lo.min(si);
            s_hi = s_hi.max(si);
        }
        if (ti - t).abs() <= 1.0 {
            crest = crest.max(g.height[i]);
        }
    }
    if !crest.is_finite() || (s_hi - s_lo) * g.cell_km > CORRIDOR_MAX_ACROSS_KM {
        return None;
    }
    // The corridor's cells: a local dense grid over its bounding box.
    let corners = [
        (t - half_w, s_lo - reach),
        (t + half_w, s_lo - reach),
        (t - half_w, s_hi + reach),
        (t + half_w, s_hi + reach),
    ];
    let (u, c) = (belt.axis.along, belt.axis.centre);
    let world = |(a, s): (f64, f64)| (c.0 + a * u.0 - s * u.1, c.1 + a * u.1 + s * u.0);
    let (mut x0, mut x1, mut z0, mut z1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for p in corners.map(world) {
        (x0, x1, z0, z1) = (x0.min(p.0), x1.max(p.0), z0.min(p.1), z1.max(p.1));
    }
    let clip = |v: f64| (v.floor().max(0.0) as usize).min(n - 1);
    let (bx0, bx1, bz0, bz1) = (clip(x0), clip(x1), clip(z0), clip(z1));
    let (bw, bh) = (bx1 - bx0 + 1, bz1 - bz0 + 1);
    let in_belt = {
        let mut m = vec![false; bw * bh];
        for &i in &belt.cells {
            let (x, z) = (i % n, i / n);
            if (bx0..=bx1).contains(&x) && (bz0..=bz1).contains(&z) {
                m[(z - bz0) * bw + x - bx0] = true;
            }
        }
        m
    };
    // Local cells inside the corridor and on land, with their side flag.
    let mut local = vec![u32::MAX; bw * bh];
    let mut cells: Vec<usize> = Vec::new();
    let mut sides: Vec<u8> = Vec::new();
    for z in bz0..=bz1 {
        for x in bx0..=bx1 {
            let i = z * n + x;
            let (ti, si) = belt.axis.coords(i, n);
            let inside = (ti - t).abs() <= half_w && si >= s_lo - reach && si <= s_hi + reach;
            if !inside || !g.land(i) {
                continue;
            }
            let l = (z - bz0) * bw + x - bx0;
            let side = if in_belt[l] {
                0
            } else if si < s_lo {
                1
            } else if si > s_hi {
                2
            } else {
                0
            };
            local[l] = cells.len() as u32;
            cells.push(i);
            sides.push(side);
        }
    }
    if !sides.contains(&1) || !sides.contains(&2) {
        return Some(Transect {
            pass_m: None,
            crest_m: crest,
            grade_pct: None,
        });
    }
    let neighbours = |l: usize| {
        let (x, z) = (l % bw, l / bw);
        [
            (x > 0).then(|| l - 1),
            (x + 1 < bw).then(|| l + 1),
            (z > 0).then(|| l - bw),
            (z + 1 < bh).then(|| l + bw),
        ]
    };
    // The pass: cells in height order, merged with their active neighbours.
    let mut order: Vec<u32> = (0..cells.len() as u32).collect();
    order.sort_by(|&a, &b| {
        g.height[cells[a as usize]]
            .total_cmp(&g.height[cells[b as usize]])
            .then(cells[a as usize].cmp(&cells[b as usize]))
    });
    let mut merge = Merge::new(sides.clone());
    let mut active = vec![false; cells.len()];
    let mut pass = None;
    'cells: for &k in &order {
        active[k as usize] = true;
        let i = cells[k as usize];
        let l = (i / n - bz0) * bw + i % n - bx0;
        if merge.sides[k as usize] == 3 {
            pass = Some(g.height[i]);
            break;
        }
        for j in neighbours(l).into_iter().flatten() {
            let kj = local[j];
            if kj != u32::MAX && active[kj as usize] && merge.union(k, kj) {
                pass = Some(g.height[i]);
                break 'cells;
            }
        }
    }
    let Some(pass_m) = pass else {
        return Some(Transect {
            pass_m: None,
            crest_m: crest,
            grade_pct: None,
        });
    };
    // The gentlest route under the pass height: neighbour pairs by grade.
    let cell_m = g.cell_km * 1000.0;
    let mut edges: Vec<(f64, u32, u32)> = Vec::new();
    for (k, &i) in cells.iter().enumerate() {
        if g.height[i] > pass_m {
            continue;
        }
        let l = (i / n - bz0) * bw + i % n - bx0;
        for j in [
            (l % bw + 1 < bw).then(|| l + 1),
            (l / bw + 1 < bh).then(|| l + bw),
        ]
        .into_iter()
        .flatten()
        {
            let kj = local[j];
            if kj == u32::MAX || g.height[cells[kj as usize]] > pass_m {
                continue;
            }
            let rise = f64::from((g.height[cells[kj as usize]] - g.height[i]).abs());
            edges.push((100.0 * rise / cell_m, k as u32, kj));
        }
    }
    edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut merge = Merge::new(sides);
    let grade_pct = edges
        .iter()
        .find(|&&(_, a, b)| merge.union(a, b))
        .map(|e| e.0);
    Some(Transect {
        pass_m: Some(pass_m),
        crest_m: crest,
        grade_pct,
    })
}

/// The front profile of `belt`.
fn front(g: &PlayableGrid, belt: &Belt) -> Option<Front> {
    let n = g.n;
    let pad = (FRONT_PAD_KM.max(FORELAND_KM.1) / g.cell_km).ceil() as usize + 2;
    let (mut x0, mut x1, mut z0, mut z1) = (usize::MAX, 0, usize::MAX, 0);
    for &i in &belt.cells {
        let (x, z) = (i % n, i / n);
        (x0, x1, z0, z1) = (x0.min(x), x1.max(x), z0.min(z), z1.max(z));
    }
    let (bx0, bz0) = (x0.saturating_sub(pad), z0.saturating_sub(pad));
    let (bx1, bz1) = ((x1 + pad).min(n - 1), (z1 + pad).min(n - 1));
    let (bw, bh) = (bx1 - bx0 + 1, bz1 - bz0 + 1);
    let side = bw.max(bh);
    let global = |l: usize| -> Option<usize> {
        let (x, z) = (l % side, l / side);
        (x < bw && z < bh).then(|| (bz0 + z) * n + bx0 + x)
    };
    let mask = |f: &dyn Fn(usize) -> bool| -> Vec<bool> {
        (0..side * side).map(|l| global(l).is_some_and(f)).collect()
    };
    let plain = |i: usize| g.land(i) && !g.belt(i);
    let to_plain = distance_transform(&mask(&plain), side);
    if to_plain.iter().all(|d| d.is_infinite()) {
        return None;
    }
    let to_sea = distance_transform(&mask(&|i| !g.land(i)), side);
    let mut in_belt = vec![false; side * side];
    for &i in &belt.cells {
        in_belt[(i / n - bz0) * side + i % n - bx0] = true;
    }
    let to_belt = distance_transform(&in_belt, side);
    let km = |d: f64| (d - 0.5) * g.cell_km;
    let mut foreland: Vec<f32> = Vec::new();
    for (l, &d) in to_belt.iter().enumerate() {
        if let Some(i) = global(l)
            && plain(i)
            && (FORELAND_KM.0..=FORELAND_KM.1).contains(&km(d))
        {
            foreland.push(g.height[i]);
        }
    }
    if foreland.is_empty() {
        return None;
    }
    let bins = (FRONT_REACH_KM / FRONT_BIN_KM).ceil() as usize;
    let mut binned: Vec<Vec<f32>> = vec![Vec::new(); bins];
    let mut body: Vec<f32> = Vec::new();
    for &i in &belt.cells {
        let l = (i / n - bz0) * side + i % n - bx0;
        if to_plain[l] > to_sea[l] {
            continue;
        }
        let d = km(to_plain[l]);
        if d >= BODY_INSIDE_KM {
            body.push(g.height[i]);
        }
        let b = (d / FRONT_BIN_KM).floor() as usize;
        if b < bins {
            binned[b].push(g.height[i]);
        }
    }
    let foreland_m = median(&mut foreland);
    let profile: Vec<Option<f64>> = binned
        .iter_mut()
        .map(|v| (!v.is_empty()).then(|| median(v)))
        .collect();
    let rise_km = FRONT_RISES_M.map(|rise| {
        let level = foreland_m + rise;
        let mut last: Option<(f64, f64)> = None;
        for (b, m) in profile.iter().enumerate() {
            let Some(m) = *m else { continue };
            let centre = (b as f64 + 0.5) * FRONT_BIN_KM;
            if m >= level {
                return Some(match last {
                    Some((c0, m0)) if m > m0 => c0 + (centre - c0) * (level - m0) / (m - m0),
                    _ => centre,
                });
            }
            last = Some((centre, m));
        }
        None
    });
    Some(Front {
        foreland_m,
        rise_km,
        body_m: (!body.is_empty()).then(|| median(&mut body)),
    })
}

/// Median of `v` (mean of the two middle values when even), reordered.
fn median(v: &mut [f32]) -> f64 {
    v.sort_by(f32::total_cmp);
    let k = v.len();
    if k % 2 == 1 {
        f64::from(v[k / 2])
    } else {
        0.5 * (f64::from(v[k / 2 - 1]) + f64::from(v[k / 2]))
    }
}

/// The pass and front numbers of every long belt of `g`.
pub fn belt_lines(g: &PlayableGrid) -> Vec<BeltLine> {
    long_belts(g)
        .iter()
        .map(|belt| {
            let coords: Vec<(f64, f64)> = belt
                .cells
                .iter()
                .map(|&i| belt.axis.coords(i, g.n))
                .collect();
            let (t_lo, t_hi) = coords.iter().fold((f64::MAX, f64::MIN), |(lo, hi), c| {
                (lo.min(c.0), hi.max(c.0))
            });
            let spacing = TRANSECT_SPACING_KM / g.cell_km;
            let count = (((t_hi - t_lo) / spacing).round() as usize).max(1);
            let (mut transects, mut skipped) = (Vec::new(), 0);
            for k in 0..count {
                let t = t_lo + (k as f64 + 0.5) * (t_hi - t_lo) / count as f64;
                match transect(g, belt, &coords, t) {
                    Some(tr) => transects.push(tr),
                    None => skipped += 1,
                }
            }
            BeltLine {
                young: belt.young,
                length_km: belt.length_km,
                area_km2: belt.area_km2,
                transects,
                skipped,
                front: front(g, belt),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An `n` x `n` grid of 1 km cells of plain land at 200 m.
    fn plain(n: usize) -> PlayableGrid {
        PlayableGrid {
            n,
            cell_km: 1.0,
            height: vec![200.0; n * n],
            code: vec![0; n * n],
            setting: vec![4; n * n],
        }
    }

    /// Marks `x0..x1` x `z0..z1` as young collision belt at `height`.
    fn belt(g: &mut PlayableGrid, (x0, x1): (usize, usize), (z0, z1): (usize, usize), height: f32) {
        for z in z0..z1 {
            for x in x0..x1 {
                let i = z * g.n + x;
                g.height[i] = height;
                g.code[i] = 1;
                g.setting[i] = 0;
            }
        }
    }

    #[test]
    fn a_saddle_is_the_pass_and_without_one_the_crest() {
        let mut g = plain(200);
        belt(&mut g, (0, 200), (80, 120), 3000.0);
        let lines = belt_lines(&g);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].transects.iter().all(|t| t.pass_m == Some(3000.0)));
        assert!(lines[0].transects.iter().all(|t| t.crest_m == 3000.0));
        belt(&mut g, (95, 105), (80, 120), 1000.0);
        let lines = belt_lines(&g);
        assert_eq!(lines[0].transects.len(), 2);
        for t in &lines[0].transects {
            assert_eq!(t.pass_m, Some(1000.0));
            assert_eq!(t.crest_m, 3000.0);
            // Down from 1,000 m to the 200 m plain in one cell: 80 %.
            assert!((t.grade_pct.expect("a route") - 80.0).abs() < 1e-9);
        }
    }

    #[test]
    fn the_corridor_stops_a_route_round_the_belts_end() {
        let mut g = plain(400);
        belt(&mut g, (20, 380), (180, 220), 3000.0);
        let lines = belt_lines(&g);
        let t = &lines[0].transects;
        assert_eq!(t.len(), 4);
        // The middle corridors hold no end of the belt; the outer two do.
        assert_eq!(t[1].pass_m, Some(3000.0));
        assert_eq!(t[2].pass_m, Some(3000.0));
        assert_eq!(t[0].pass_m, Some(200.0));
        assert_eq!(t[3].pass_m, Some(200.0));
    }

    #[test]
    fn a_belt_reaching_the_sea_has_no_land_crossing() {
        let mut g = plain(200);
        belt(&mut g, (0, 200), (80, 120), 3000.0);
        for v in &mut g.height[120 * 200..] {
            *v = -100.0;
        }
        let lines = belt_lines(&g);
        assert!(lines[0].transects.iter().all(|t| t.pass_m.is_none()));
    }

    #[test]
    fn a_linear_ramp_gives_its_rise_distances() {
        // Plain land west of x = 100, a belt 100 km wide and 400 long rising
        // 100 m per km inward, sea east of x = 200.
        let n = 400;
        let mut g = plain(n);
        for z in 0..n {
            for x in 100..n {
                let i = z * n + x;
                if x < 200 {
                    g.height[i] = 200.0 + 100.0 * (x as f32 - 100.0 + 0.5);
                    g.code[i] = 1;
                    g.setting[i] = 0;
                } else {
                    g.height[i] = -500.0;
                }
            }
        }
        let lines = belt_lines(&g);
        assert_eq!(lines.len(), 1);
        let f = lines[0].front.expect("a front");
        assert_eq!(f.foreland_m, 200.0);
        for (got, want) in f.rise_km.iter().zip([5.0, 10.0, 20.0]) {
            assert!(
                (got.expect("reached") - want).abs() < 1e-9,
                "{got:?} vs {want}"
            );
        }
        // Cells 40-49.5 km inside, nearer the plain than the sea.
        let body = f.body_m.expect("a body");
        assert!((body - (200.0 + 100.0 * 45.0)).abs() < 1e-9, "{body}");
    }

    #[test]
    fn short_or_round_belts_are_not_long() {
        let mut g = plain(200);
        belt(&mut g, (50, 130), (50, 130), 3000.0);
        assert!(long_belts(&g).is_empty());
    }
}
