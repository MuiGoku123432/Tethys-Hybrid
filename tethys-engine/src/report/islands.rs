//! Landmasses by size, mid-size islands and arc continuity (plan 02.8-02).
//! Measurement only: nothing here changes a world.
//!
//! - Landmasses are the census's (`world::census`): 4-connected land cells of
//!   the playable square at the broad cell, not wrapping. They are counted in
//!   size bands beside the census, whose 40,000 km2 continent rule
//!   (`world::CONTINENT_KM2`) the 02.6 gates use and which stays as it is.
//! - Every landmass of at least `LISTED_MIN_KM2` is listed with its extent,
//!   its continental share, its rifted-plate flag and its smallest sea gap to
//!   any larger landmass. The gap is found with one exact distance transform
//!   per listed landmass over its bounding box grown by `GAP_SEARCH_KM`, so
//!   each costs time linear in that window and the search is bounded.
//! - Mid-size islands (vision register V28.009, "roughly 100 to 1,000 km
//!   across") are listed landmasses in that extent range, not the largest,
//!   standing offshore: at least `OFFSHORE_GAP_KM` of sea to every larger
//!   landmass.
//! - Arc continuity links the arc volcanoes of one plate that stand within the
//!   arc spacing cap of each other and are of about the same age, and measures
//!   how much of each chain stands above sea between its cones.

use super::components;
use super::world::{CHAIN_MIN_VOLCANOES, CensusGrid};
use crate::params::WORLD_METRES_PER_BLOCK;
use crate::stages::tectonics::rules::distance_transform;

/// Lower edges (km2) of the landmass size bands above the first: band 0 is
/// under 1,000 km2, band i from edge i - 1 up to edge i, the last from 1,000,000
/// km2 up.
pub const SIZE_BANDS_KM2: [f64; 5] = [1_000.0, 10_000.0, 40_000.0, 200_000.0, 1_000_000.0];
/// Landmasses at least this large (km2) are listed one by one.
pub const LISTED_MIN_KM2: f64 = 1_000.0;
/// The extent range of a mid-size island, km (V28.009).
pub const MID_SIZE_ACROSS_KM: (f64, f64) = (100.0, 1_000.0);
/// A landmass stands offshore when every larger landmass is at least this far
/// across the sea, km. A proposal for the user to restate, not a bar.
pub const OFFSHORE_GAP_KM: f64 = 50.0;
/// The sea gap is searched this far, km; a larger landmass further away is
/// reported as beyond it.
pub const GAP_SEARCH_KM: f64 = 400.0;

/// How far a landmass stands from the nearest larger one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gap {
    /// The largest landmass: none is larger.
    Largest,
    /// The sea gap in km: the shortest distance between the centres of its
    /// cells and those of a larger landmass, less one cell.
    Km(f64),
    /// No larger landmass within `GAP_SEARCH_KM`.
    Beyond,
}

impl Gap {
    /// Whether the gap is at least `km`; the largest landmass has no gap.
    pub fn at_least(self, km: f64) -> bool {
        match self {
            Gap::Largest => false,
            Gap::Km(g) => g >= km,
            Gap::Beyond => true,
        }
    }
}

/// One listed landmass.
#[derive(Debug, Clone, PartialEq)]
pub struct LandmassLine {
    pub area_km2: f64,
    /// The longer side of its bounding box, km (the census's `across`).
    pub across_km: f64,
    /// Share of its cells on continental crust.
    pub continental_share: f64,
    /// Most of its continental cells lie on a plate a microcontinent rift tore
    /// off (the census's sliver rule).
    pub rifted: bool,
    pub gap: Gap,
}

/// The landmasses of a census grid by size.
#[derive(Debug, Clone, PartialEq)]
pub struct Landmasses {
    /// Landmasses per size band (`SIZE_BANDS_KM2`).
    pub bands: [usize; 6],
    /// Every landmass of at least `LISTED_MIN_KM2`, largest first (ties in
    /// row-major order of their first cell).
    pub listed: Vec<LandmassLine>,
    /// Listed landmasses other than the largest whose extent is in
    /// `MID_SIZE_ACROSS_KM`.
    pub mid_size_in_range: usize,
    /// Of those, the ones standing offshore (`OFFSHORE_GAP_KM`).
    pub mid_size_offshore: usize,
}

/// The size band of a landmass of `area_km2`.
pub fn size_band(area_km2: f64) -> usize {
    SIZE_BANDS_KM2.partition_point(|&e| e <= area_km2)
}

/// The landmasses of `g` by size, listed with extent, crust and sea gap.
pub fn landmasses(g: &CensusGrid) -> Landmasses {
    let cell_km = g.cell_blocks as f64 * WORLD_METRES_PER_BLOCK / 1000.0;
    let found = components(g.land, g.w, g.h);
    let mut bands = [0usize; 6];
    // (component, area) of each listed landmass, largest first; the sort is
    // stable, so equal areas keep the components' row-major order.
    let mut listed: Vec<(usize, f64)> = Vec::new();
    for (l, c) in found.iter().enumerate() {
        let area = c.cells.len() as f64 * cell_km * cell_km;
        bands[size_band(area)] += 1;
        if area >= LISTED_MIN_KM2 {
            listed.push((l, area));
        }
    }
    listed.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut rank = vec![u32::MAX; g.w * g.h];
    for (r, &(l, _)) in listed.iter().enumerate() {
        for &i in &found[l].cells {
            rank[i] = r as u32;
        }
    }
    let reach = (GAP_SEARCH_KM / cell_km).ceil() as usize + 1;
    let lines: Vec<LandmassLine> = listed
        .iter()
        .enumerate()
        .map(|(r, &(l, area_km2))| {
            let cells = &found[l].cells;
            let (mut x0, mut x1, mut z0, mut z1) = (usize::MAX, 0, usize::MAX, 0);
            for &i in cells {
                let (x, z) = (i % g.w, i / g.w);
                (x0, x1, z0, z1) = (x0.min(x), x1.max(x), z0.min(z), z1.max(z));
            }
            let across_km = ((x1 - x0).max(z1 - z0) + 1) as f64 * cell_km;
            let continental = cells.iter().filter(|&&i| g.continental[i]).count();
            let rifted = cells
                .iter()
                .filter(|&&i| g.continental[i] && g.rifted[i])
                .count();
            let gap = if r == 0 {
                Gap::Largest
            } else {
                sea_gap(
                    g,
                    &rank,
                    r as u32,
                    cells,
                    (x0.saturating_sub(reach), z0.saturating_sub(reach)),
                    ((x1 + reach).min(g.w - 1), (z1 + reach).min(g.h - 1)),
                    cell_km,
                )
            };
            LandmassLine {
                area_km2,
                across_km,
                continental_share: continental as f64 / cells.len() as f64,
                rifted: continental > 0 && 2 * rifted > continental,
                gap,
            }
        })
        .collect();
    let in_range = |m: &&LandmassLine| {
        (MID_SIZE_ACROSS_KM.0..=MID_SIZE_ACROSS_KM.1).contains(&m.across_km)
            && m.gap != Gap::Largest
    };
    let mid_size_in_range = lines.iter().filter(in_range).count();
    let mid_size_offshore = lines
        .iter()
        .filter(in_range)
        .filter(|m| m.gap.at_least(OFFSHORE_GAP_KM))
        .count();
    Landmasses {
        bands,
        listed: lines,
        mid_size_in_range,
        mid_size_offshore,
    }
}

/// The sea gap of the landmass of rank `r` (its `cells`) to any landmass of
/// a lower rank, searched over the window from `lo` to `hi` (inclusive cells).
fn sea_gap(
    g: &CensusGrid,
    rank: &[u32],
    r: u32,
    cells: &[usize],
    lo: (usize, usize),
    hi: (usize, usize),
    cell_km: f64,
) -> Gap {
    let (ww, wh) = (hi.0 - lo.0 + 1, hi.1 - lo.1 + 1);
    let side = ww.max(wh);
    let mut mask = vec![false; side * side];
    let mut any = false;
    for z in 0..wh {
        for x in 0..ww {
            let larger = rank[(lo.1 + z) * g.w + lo.0 + x] < r;
            mask[z * side + x] = larger;
            any |= larger;
        }
    }
    if !any {
        return Gap::Beyond;
    }
    let distance = distance_transform(&mask, side);
    let nearest = cells
        .iter()
        .map(|&i| distance[(i / g.w - lo.1) * side + (i % g.w - lo.0)])
        .fold(f64::INFINITY, f64::min);
    let km = (nearest - 1.0).max(0.0) * cell_km;
    if nearest.is_finite() && km <= GAP_SEARCH_KM {
        Gap::Km(km)
    } else {
        Gap::Beyond
    }
}

/// Two arc volcanoes link when they stand at most this far apart, km: the cap
/// of the arc spacing draw (3 x the 65 km mean, `features::ARC_SPACING_MEAN_KM`).
pub const ARC_LINK_KM: f64 = 195.0;
/// ... and their ages differ by at most this, Myr. A proposal: cones of one
/// front at about one time, not cones a front left behind as it moved.
pub const ARC_AGE_WINDOW_MYR: f64 = 10.0;

/// One arc volcano at its present position in the playable square.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArcCone {
    /// Position in broad cells (x, z) from the playable square's north-west
    /// corner; cell (i, j) spans i..i + 1, j..j + 1.
    pub at: (f64, f64),
    /// Rank of the plate carrying it (`Feature::plate`).
    pub plate: u8,
    pub age_myr: f64,
}

/// One chain of linked arc volcanoes.
#[derive(Debug, Clone, PartialEq)]
pub struct ArcChain {
    /// Linked volcanoes, side branches included.
    pub cones: usize,
    /// Length along the chain, km: the straight segments between consecutive
    /// cones of its spine.
    pub length_km: f64,
    /// Longest stretch of the spine above sea level, km.
    pub longest_above_km: f64,
    /// Share of the spine's length above sea level.
    pub above_share: f64,
}

/// The arc chains of `cones` with at least `CHAIN_MIN_VOLCANOES` volcanoes:
/// cones of one plate within `ARC_LINK_KM` and `ARC_AGE_WINDOW_MYR` of each
/// other are linked, and the links' connected groups are chains. A chain's
/// spine is the longest path of the minimum spanning tree over its cones;
/// above sea is read from `land` (`n` x `n`, row-major) at the broad cell
/// along the spine's segments, sampled once per cell of length.
pub fn arc_chains(cones: &[ArcCone], land: &[bool], n: usize, cell_km: f64) -> Vec<ArcChain> {
    let k = cones.len();
    let dist_km = |a: usize, b: usize| {
        let (dx, dz) = (cones[a].at.0 - cones[b].at.0, cones[a].at.1 - cones[b].at.1);
        (dx * dx + dz * dz).sqrt() * cell_km
    };
    let mut parent: Vec<usize> = (0..k).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for a in 0..k {
        for b in a + 1..k {
            let linked = cones[a].plate == cones[b].plate
                && (cones[a].age_myr - cones[b].age_myr).abs() <= ARC_AGE_WINDOW_MYR
                && dist_km(a, b) <= ARC_LINK_KM;
            if linked {
                let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
                if ra != rb {
                    parent[ra.max(rb)] = ra.min(rb);
                }
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut group_of = vec![usize::MAX; k];
    for i in 0..k {
        let root = find(&mut parent, i);
        if group_of[root] == usize::MAX {
            group_of[root] = groups.len();
            groups.push(Vec::new());
        }
        groups[group_of[root]].push(i);
    }
    groups
        .iter()
        .filter(|g| g.len() >= CHAIN_MIN_VOLCANOES)
        .map(|g| {
            let spine = spine(g, &dist_km);
            let (mut length, mut above, mut run, mut longest) = (0.0, 0.0, 0.0, 0.0f64);
            for pair in spine.windows(2) {
                let (p, q) = (cones[pair[0]].at, cones[pair[1]].at);
                let seg_km = dist_km(pair[0], pair[1]);
                let steps = ((seg_km / cell_km).ceil() as usize).max(1);
                let step_km = seg_km / steps as f64;
                for s in 0..steps {
                    let t = (s as f64 + 0.5) / steps as f64;
                    let (x, z) = (p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1));
                    let inside = x >= 0.0 && z >= 0.0 && (x as usize) < n && (z as usize) < n;
                    if inside && land[z as usize * n + x as usize] {
                        above += step_km;
                        run += step_km;
                        longest = longest.max(run);
                    } else {
                        run = 0.0;
                    }
                }
                length += seg_km;
            }
            ArcChain {
                cones: g.len(),
                length_km: length,
                longest_above_km: longest,
                above_share: if length > 0.0 { above / length } else { 0.0 },
            }
        })
        .collect()
}

/// The longest path, in order, of the minimum spanning tree over `members`
/// (Prim's, deterministic ties by member order) under `dist`.
fn spine(members: &[usize], dist: &dyn Fn(usize, usize) -> f64) -> Vec<usize> {
    let m = members.len();
    let mut in_tree = vec![false; m];
    let mut best = vec![f64::INFINITY; m];
    let mut from = vec![usize::MAX; m];
    let mut adjacent: Vec<Vec<(usize, f64)>> = vec![Vec::new(); m];
    best[0] = 0.0;
    for _ in 0..m {
        let u = (0..m)
            .filter(|&i| !in_tree[i])
            .min_by(|&a, &b| best[a].total_cmp(&best[b]))
            .expect("a member left");
        in_tree[u] = true;
        if from[u] != usize::MAX {
            let w = dist(members[u], members[from[u]]);
            adjacent[u].push((from[u], w));
            adjacent[from[u]].push((u, w));
        }
        for v in 0..m {
            if !in_tree[v] {
                let w = dist(members[u], members[v]);
                if w < best[v] {
                    best[v] = w;
                    from[v] = u;
                }
            }
        }
    }
    // The tree's longest path: the farthest member from any member, then the
    // farthest from that one.
    let farthest = |start: usize| -> (usize, Vec<usize>) {
        let mut reach = vec![f64::INFINITY; m];
        let mut back = vec![usize::MAX; m];
        reach[start] = 0.0;
        let mut stack = vec![start];
        while let Some(u) = stack.pop() {
            for &(v, w) in &adjacent[u] {
                if reach[v].is_infinite() {
                    reach[v] = reach[u] + w;
                    back[v] = u;
                    stack.push(v);
                }
            }
        }
        let end = (0..m)
            .max_by(|&a, &b| reach[a].total_cmp(&reach[b]).then(b.cmp(&a)))
            .expect("members");
        (end, back)
    };
    let (a, _) = farthest(0);
    let (b, back) = farthest(a);
    let mut path = vec![members[b]];
    let mut at = b;
    while at != a {
        at = back[at];
        path.push(members[at]);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A census grid of `w` x `h` cells of `cell_blocks` blocks with the given
    /// masks.
    fn grid<'a>(
        (w, h): (usize, usize),
        cell_blocks: i64,
        land: &'a [bool],
        continental: &'a [bool],
        rifted: &'a [bool],
    ) -> CensusGrid<'a> {
        CensusGrid {
            w,
            h,
            cell_blocks,
            land,
            continental,
            rifted,
            volcanoes: &[],
        }
    }

    /// Marks the rectangle `x0..x0 + dx` x `z0..z0 + dz` of a `w`-wide grid.
    fn rect(mask: &mut [bool], w: usize, (x0, z0): (usize, usize), (dx, dz): (usize, usize)) {
        for z in z0..z0 + dz {
            for x in x0..x0 + dx {
                mask[z * w + x] = true;
            }
        }
    }

    /// Cells of 400 blocks are 10 km, 100 km2 each.
    const TEN_KM: i64 = 400;

    #[test]
    fn one_landmass_lands_in_each_size_band() {
        let (w, h) = (420, 300);
        let mut land = vec![false; w * h];
        // 2,000,000, 600,000, 150,000, 30,000, 5,000 and 500 km2.
        rect(&mut land, w, (0, 0), (200, 100));
        rect(&mut land, w, (210, 0), (100, 60));
        rect(&mut land, w, (320, 0), (50, 30));
        rect(&mut land, w, (0, 150), (30, 10));
        rect(&mut land, w, (50, 150), (10, 5));
        rect(&mut land, w, (80, 150), (5, 1));
        let none = vec![false; w * h];
        let m = landmasses(&grid((w, h), TEN_KM, &land, &none, &none));
        assert_eq!(m.bands, [1, 1, 1, 1, 1, 1]);
        let areas: Vec<f64> = m.listed.iter().map(|l| l.area_km2).collect();
        assert_eq!(
            areas,
            [2_000_000.0, 600_000.0, 150_000.0, 30_000.0, 5_000.0],
            "listed from 1,000 km2, largest first"
        );
        assert_eq!(m.listed[0].gap, Gap::Largest);
        assert_eq!(m.listed[1].across_km, 1000.0);
        assert_eq!(m.listed[3].across_km, 300.0);
    }

    /// The largest landmass and a 600,000 km2 one `sea` cells east of it.
    fn pair(sea: usize) -> Landmasses {
        let (w, h) = (330, 120);
        let mut land = vec![false; w * h];
        let mut continental = vec![false; w * h];
        let mut rifted = vec![false; w * h];
        rect(&mut land, w, (0, 0), (200, 100));
        rect(&mut land, w, (200 + sea, 0), (100, 60));
        rect(&mut continental, w, (200 + sea, 0), (100, 60));
        rect(&mut rifted, w, (200 + sea, 0), (100, 30));
        rect(&mut rifted, w, (0, 0), (200, 100));
        let m = landmasses(&grid((w, h), TEN_KM, &land, &continental, &rifted));
        assert_eq!(m.listed.len(), 2);
        m
    }

    #[test]
    fn a_landmass_80_km_offshore_is_a_mid_size_island_and_20_km_is_not() {
        let far = pair(8);
        assert_eq!(far.listed[1].gap, Gap::Km(80.0));
        assert_eq!((far.mid_size_in_range, far.mid_size_offshore), (1, 1));
        let near = pair(2);
        assert_eq!(near.listed[1].gap, Gap::Km(20.0));
        assert_eq!((near.mid_size_in_range, near.mid_size_offshore), (1, 0));
    }

    #[test]
    fn continental_share_and_the_rifted_flag_come_from_the_masks() {
        let m = pair(8);
        // The large one: no continental cells, so not rifted although its
        // plate was torn off.
        assert_eq!(m.listed[0].continental_share, 0.0);
        assert!(!m.listed[0].rifted);
        // The island: all continental, half of it on a rifted plate (not
        // most), so not rifted.
        assert_eq!(m.listed[1].continental_share, 1.0);
        assert!(!m.listed[1].rifted);
        // Most of it rifted.
        let (w, h) = (330, 120);
        let mut land = vec![false; w * h];
        rect(&mut land, w, (0, 0), (100, 60));
        let continental = land.clone();
        let rifted = land.clone();
        let m = landmasses(&grid((w, h), TEN_KM, &land, &continental, &rifted));
        assert!(m.listed[0].rifted);
    }

    #[test]
    fn a_larger_landmass_beyond_the_search_is_reported_beyond() {
        let (w, h) = (300, 20);
        let mut land = vec![false; w * h];
        rect(&mut land, w, (0, 0), (20, 20));
        rect(&mut land, w, (290, 0), (10, 10));
        let none = vec![false; w * h];
        let m = landmasses(&grid((w, h), TEN_KM, &land, &none, &none));
        assert_eq!(m.listed[1].gap, Gap::Beyond);
        assert!(m.listed[1].gap.at_least(OFFSHORE_GAP_KM));
    }

    /// Four cones 40 km apart along row 100 of a 200-cell grid of 1 km cells.
    fn cones() -> Vec<ArcCone> {
        [20.5, 60.5, 100.5, 140.5]
            .iter()
            .map(|&x| ArcCone {
                at: (x, 100.5),
                plate: 3,
                age_myr: 2.0,
            })
            .collect()
    }

    fn discs(n: usize, at: &[ArcCone], radius: f64) -> Vec<bool> {
        let mut land = vec![false; n * n];
        for c in at {
            for z in 0..n {
                for x in 0..n {
                    let (dx, dz) = (x as f64 + 0.5 - c.at.0, z as f64 + 0.5 - c.at.1);
                    if dx * dx + dz * dz <= radius * radius {
                        land[z * n + x] = true;
                    }
                }
            }
        }
        land
    }

    #[test]
    fn separate_cones_give_a_short_run_and_a_ridge_the_whole_chain() {
        let n = 200;
        let cones = cones();
        let mut land = discs(n, &cones, 5.0);
        let chains = arc_chains(&cones, &land, n, 1.0);
        assert_eq!(chains.len(), 1);
        let c = &chains[0];
        assert_eq!(c.cones, 4);
        assert!((c.length_km - 120.0).abs() < 1e-9, "{}", c.length_km);
        assert!(c.longest_above_km <= 11.0, "{}", c.longest_above_km);
        assert!(c.above_share < 0.3, "{}", c.above_share);
        for x in 15..146 {
            land[100 * n + x] = true;
        }
        let c = &arc_chains(&cones, &land, n, 1.0)[0];
        assert!((c.longest_above_km - 120.0).abs() < 1e-9);
        assert!((c.above_share - 1.0).abs() < 1e-12);
    }

    #[test]
    fn other_plates_old_cones_and_far_cones_do_not_link() {
        let n = 400;
        let mut cones = cones();
        cones[1].plate = 4;
        let land = vec![false; n * n];
        // Cones 0, 2 and 3 still link (0 and 2 are 80 km apart); cone 1 is
        // alone.
        let chains = arc_chains(&cones, &land, n, 1.0);
        assert_eq!(chains.len(), 1);
        assert_eq!(chains[0].cones, 3);
        let mut cones = self::cones();
        cones[3].age_myr = 30.0;
        assert_eq!(arc_chains(&cones, &land, n, 1.0)[0].cones, 3);
        let mut cones = self::cones();
        cones[3].at.0 = 340.5;
        assert_eq!(arc_chains(&cones, &land, n, 1.0)[0].cones, 3);
    }

    #[test]
    fn a_bent_chain_follows_its_cones() {
        // An L of five cones: the spine runs through every cone in order.
        let at = [
            (10.5, 10.5),
            (50.5, 10.5),
            (90.5, 10.5),
            (90.5, 50.5),
            (90.5, 90.5),
        ];
        let cones: Vec<ArcCone> = at
            .iter()
            .map(|&at| ArcCone {
                at,
                plate: 0,
                age_myr: 0.0,
            })
            .collect();
        let c = &arc_chains(&cones, &vec![false; 100 * 100], 100, 1.0)[0];
        assert!((c.length_km - 160.0).abs() < 1e-9, "{}", c.length_km);
    }
}
