//! The world report: the numbers a finite world is judged on, each measured
//! through a stated filter, from a created world and the regions built so far.
//!
//! - Land share, landmasses and hypsometry come from the broad pass's height
//!   over the playable square at the broad cell, border band included.
//! - Continents are landmasses of at least `CONTINENT_KM2`, about 8,000
//!   blocks square, the smallest continent the world is tuned to hold; every
//!   smaller landmass is an island, classified by what made it.
//! - The seam statistic compares the steps across each shared edge of two
//!   built regions with the steps just inside it on either side.
//! - The swap statistic compares each built region with the broad pass over
//!   the same area, in 8 km windows: mean height, and mean hillshade as the
//!   viewer draws both.

use crate::mapfile::{self, LayerData};
use crate::params::{
    COARSE_CELL_BLOCKS, DETAIL_CELL_BLOCKS, REGION_CORE_CELLS, WORLD_METRES_PER_BLOCK,
};
use crate::pipeline::EngineError;
use crate::stages::broad::domain_structural_elevation_m;
use crate::stages::tectonics::MantleDiag;
use crate::stages::tectonics::features::{Feature, FeatureKind};
use crate::stages::tectonics::history::{
    CONTINENTAL, Cause, EventKind, MarginRecord, PlateMotion, PlumeRecord, PresentFields,
    REGIME_EXTENDING, RETRO_ARC_CODE, StallOnset, StallSample, WorldHistory,
};
use crate::torus::{self, wrap_period};
use crate::world::{RegionJobs, World, WorldRegions};

use super::breathe::{AfterCut, BreatheReport, Frame, after_cut, breathe_report};
use super::components;
use super::islands::{ArcChain, ArcCone, Landmasses, arc_chains, landmasses};
use crate::stages::crust::ABYSS_DEPTH_M;
use crate::world::cut_choice_ranked;
use crate::world::cut_rule::{CoastRank, CutChoice, CutRule};

/// A landmass at least this large (km²) is a continent in the world report:
/// about 8,000 blocks (200 km) square, the smallest continent the world is
/// tuned for. The outline gate judges only the larger ones
/// (`GATE_CONTINENT_KM2`).
pub const CONTINENT_KM2: f64 = 40_000.0;

/// Land is broad height above this, in metres.
pub const SEA_LEVEL_M: f32 = 0.0;
/// Upper edges of the hypsometry bands in metres: band 0 lies below the first
/// edge, band i between edges i - 1 and i, and the last band above the last.
pub const HYPSOMETRY_EDGES_M: [f32; 10] = [
    -6000.0, -4000.0, -2000.0, -200.0, 0.0, 200.0, 500.0, 1000.0, 2000.0, 3000.0,
];
/// Side of a swap window, in metres.
pub const SWAP_WINDOW_M: f64 = 8000.0;
/// The swap tolerance: over 8 km windows a region's mean height differs from
/// the broad pass's by at most this on average and at most `SWAP_MAX_M` in
/// any window.
pub const SWAP_MEAN_M: f64 = 50.0;
pub const SWAP_MAX_M: f64 = 150.0;
/// An edge is a seam when the 99th percentile of its steps across exceeds
/// this many times the larger 99th percentile of the steps beside it, plus
/// `SEAM_SLACK_M`.
pub const SEAM_FACTOR: f64 = 1.1;
pub const SEAM_SLACK_M: f64 = 1.0;
/// The level-upland line counts land at or above each of these broad heights,
/// in metres.
pub const LEVEL_UPLAND_HEIGHTS_M: [f32; 3] = [1200.0, 2000.0, 3000.0];
/// Half side of the level-upland window in metres: the window is the square
/// of about 10 km around the cell, clipped at the playable square's edge.
pub const LEVEL_UPLAND_HALF_WINDOW_M: f64 = 5000.0;
/// A cell is level when the broad height range (highest minus lowest) in its
/// window is at most this many metres.
pub const LEVEL_UPLAND_RELIEF_M: f32 = 300.0;
/// The plateau line counts land cells whose broad `plateau` strength is at
/// least this.
pub const PLATEAU_STRENGTH_MIN: f32 = 0.5;
/// The plateau top height is the median broad height of land cells whose
/// `plateau` strength is at least this.
pub const PLATEAU_TOP_STRENGTH: f32 = 0.9;
/// Lower edges in metres of the headroom bands of the high-land share: land
/// at or above 3000 m is split at each of these (plan 02.2-07's evidence for
/// how far peaks stand above an Altiplano-height plateau).
pub const HEADROOM_EDGES_M: [f32; 4] = [3000.0, 4000.0, 5000.0, 6000.0];
/// The headroom line gives the height of belt ground at or above this, in
/// metres, by history setting.
pub const HEADROOM_BELT_MIN_M: f32 = 1000.0;

/// A swell or a basin of the dynamic topography is a wrapped region at least
/// this high (or low) in metres.
pub const SWELL_MIN_M: f64 = 100.0;
/// A swell with no plume inside it takes the plate of the nearest plume within
/// this many km of its peak.
const NEAR_PLUME_KM: f64 = 1000.0;
/// A plume over a plate slower than this, mm/yr, has a round head (the
/// plume head's speed floor); the report counts and flags them.
pub const SLOW_PLATE_MM_YR: f64 = 20.0;

/// Hillshades a `w` x `h` row-major height grid at the given metres per cell,
/// returning one shade per cell.
pub type Shade<'a> = &'a (dyn Fn(&[f32], usize, usize, f64) -> Vec<f32> + Sync);

/// One continent: its land area and its extent along the longer axis of its
/// bounding box.
#[derive(Debug, Clone, PartialEq)]
pub struct Landmass {
    pub area_km2: f64,
    pub across_blocks: i64,
}

/// Islands by what made them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IslandCounts {
    /// A volcano of an arc stands on it.
    pub arc: usize,
    /// A hotspot volcano stands on it, and no arc volcano.
    pub hotspot: usize,
    /// Mostly continental crust carried by a plate a microcontinent rift tore
    /// off.
    pub sliver: usize,
    /// Mostly continental crust of any other plate: a high spot of a flooded
    /// margin.
    pub shelf: usize,
    /// Mostly oceanic crust with no volcano on it.
    pub other: usize,
}

impl IslandCounts {
    pub fn total(&self) -> usize {
        self.arc + self.hotspot + self.sliver + self.shelf + self.other
    }
}

/// Continents, largest first, and islands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Census {
    pub continents: Vec<Landmass>,
    pub islands: IslandCounts,
}

/// The per-cell inputs of the landmass census over a `w` x `h` row-major grid.
pub struct CensusGrid<'a> {
    pub w: usize,
    pub h: usize,
    /// Side of a cell in blocks.
    pub cell_blocks: i64,
    pub land: &'a [bool],
    /// Continental crust under the cell.
    pub continental: &'a [bool],
    /// The cell's plate was torn off by a microcontinent rift.
    pub rifted: &'a [bool],
    /// The cell holding each volcano's centre, and its kind.
    pub volcanoes: &'a [(usize, FeatureKind)],
}

/// The landmasses of `g`: 4-connected land cells, not wrapping. A landmass of
/// at least `CONTINENT_KM2` is a continent; each smaller one is an
/// island, classified in this order: an arc volcano's centre on it, a hotspot
/// volcano's centre on it, then by the crust under most of its cells
/// (continental on a rifted plate a sliver, other continental a shelf island,
/// oceanic other).
pub fn census(g: &CensusGrid) -> Census {
    census_labelled(g).0
}

/// [`census`] and, per cell, the index of its continent in
/// `Census::continents` (`u32::MAX` for an island or sea cell).
pub fn census_labelled(g: &CensusGrid) -> (Census, Vec<u32>) {
    let cell_km = g.cell_blocks as f64 * WORLD_METRES_PER_BLOCK / 1000.0;
    let found = components(g.land, g.w, g.h);
    let mut label = vec![u32::MAX; g.w * g.h];
    for (l, c) in found.iter().enumerate() {
        for &i in &c.cells {
            label[i] = l as u32;
        }
    }
    let mut arc = vec![false; found.len()];
    let mut hotspot = vec![false; found.len()];
    for &(i, kind) in g.volcanoes {
        if let Some(&l) = label.get(i).filter(|&&l| l != u32::MAX) {
            match kind {
                FeatureKind::Arc => arc[l as usize] = true,
                FeatureKind::Hotspot => hotspot[l as usize] = true,
            }
        }
    }
    let mut out = Census::default();
    // Each continent with the index of its component in `found`.
    let mut continents: Vec<(usize, Landmass)> = Vec::new();
    for (l, c) in found.iter().enumerate() {
        let area_km2 = c.cells.len() as f64 * cell_km * cell_km;
        if area_km2 >= CONTINENT_KM2 {
            let (mut x0, mut x1, mut z0, mut z1) = (usize::MAX, 0, usize::MAX, 0);
            for &i in &c.cells {
                let (x, z) = (i % g.w, i / g.w);
                (x0, x1, z0, z1) = (x0.min(x), x1.max(x), z0.min(z), z1.max(z));
            }
            let across = (x1 - x0).max(z1 - z0) + 1;
            continents.push((
                l,
                Landmass {
                    area_km2,
                    across_blocks: across as i64 * g.cell_blocks,
                },
            ));
            continue;
        }
        let continental = c.cells.iter().filter(|&&i| g.continental[i]).count();
        let rifted = c
            .cells
            .iter()
            .filter(|&&i| g.continental[i] && g.rifted[i])
            .count();
        let counts = &mut out.islands;
        if arc[l] {
            counts.arc += 1;
        } else if hotspot[l] {
            counts.hotspot += 1;
        } else if 2 * continental > c.cells.len() {
            if 2 * rifted > continental {
                counts.sliver += 1;
            } else {
                counts.shelf += 1;
            }
        } else {
            counts.other += 1;
        }
    }
    continents.sort_by(|a, b| b.1.area_km2.total_cmp(&a.1.area_km2));
    let mut rank_of = vec![u32::MAX; found.len()];
    for (rank, &(l, _)) in continents.iter().enumerate() {
        rank_of[l] = rank as u32;
    }
    out.continents = continents.into_iter().map(|(_, m)| m).collect();
    let cells = label
        .iter()
        .map(|&l| {
            if l == u32::MAX {
                u32::MAX
            } else {
                rank_of[l as usize]
            }
        })
        .collect();
    (out, cells)
}

/// Share of `heights` in each hypsometry band (`HYPSOMETRY_EDGES_M`).
pub fn hypsometry(heights: impl IntoIterator<Item = f32>) -> Vec<f64> {
    let mut counts = vec![0usize; HYPSOMETRY_EDGES_M.len() + 1];
    let mut total = 0usize;
    for v in heights {
        counts[HYPSOMETRY_EDGES_M.partition_point(|&e| e <= v)] += 1;
        total += 1;
    }
    counts
        .iter()
        .map(|&c| c as f64 / total.max(1) as f64)
        .collect()
}

/// The heights (m) the range metric is reported at.
pub const RANGE_THRESHOLDS_M: [f32; 4] = [500.0, 1000.0, 1500.0, 2000.0];
/// The threshold the per-continent range lines and the upland-by-setting
/// line use.
pub const RANGE_HEADLINE_M: f32 = 1000.0;
/// An upland component smaller than this (km²) is dropped.
pub const RANGE_MIN_KM2: f64 = 2000.0;
/// A range has a principal-axis length of at least this many km, and a length
/// over mean width of at least `RANGE_MIN_ELONGATION`; any other kept
/// component is a massif.
pub const RANGE_MIN_LENGTH_KM: f64 = 100.0;
pub const RANGE_MIN_ELONGATION: f64 = 3.0;

/// One connected upland: a range or a massif.
#[derive(Debug, Clone, PartialEq)]
pub struct Upland {
    pub area_km2: f64,
    /// Principal-axis length: the length of the rectangle with the same area
    /// and second moments.
    pub length_km: f64,
    /// Index into `Census::continents`; `None` on an island.
    pub continent: Option<usize>,
}

/// The uplands of one height threshold.
#[derive(Debug, Clone, PartialEq)]
pub struct RangeStats {
    pub threshold_m: f32,
    /// Longest first.
    pub ranges: Vec<Upland>,
    /// Longest first.
    pub massifs: Vec<Upland>,
    /// Share of all cells at or above the threshold (before the area floor)
    /// by the orogeny type code of the history cell under them; shares sum
    /// to 1, all 0 when no cell reaches the threshold.
    pub by_setting: [f64; 7],
}

/// The per-cell inputs of the range metric over a `w` x `h` row-major grid.
pub struct RangeGrid<'a> {
    pub w: usize,
    pub h: usize,
    /// Side of a cell in blocks.
    pub cell_blocks: i64,
    pub height: &'a [f32],
    /// The cell's continent index, `u32::MAX` off the continents.
    pub continent: &'a [u32],
    /// The orogeny type code of the history cell under the cell.
    pub setting: &'a [u8],
}

/// Principal-axis length (km) of 4-connected `cells` of a `width`-wide grid
/// of `cell_km` cells: the length of the uniform rectangle with the same
/// second moments (a cell counts as a square, not a point).
pub(super) fn length_km(cells: &[usize], width: usize, cell_km: f64) -> f64 {
    let m = cells.len() as f64;
    let (mut sx, mut sz, mut sxx, mut szz, mut sxz) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for &c in cells {
        let (x, z) = ((c % width) as f64, (c / width) as f64);
        sx += x;
        sz += z;
        sxx += x * x;
        szz += z * z;
        sxz += x * z;
    }
    let (mx, mz) = (sx / m, sz / m);
    let a = sxx / m - mx * mx + 1.0 / 12.0;
    let c = szz / m - mz * mz + 1.0 / 12.0;
    let b = sxz / m - mx * mz;
    let lambda_1 = (a + c) / 2.0 + (((a - c) / 2.0) * ((a - c) / 2.0) + b * b).sqrt();
    (12.0 * lambda_1).sqrt() * cell_km
}

/// The uplands of `g` at `threshold_m`: 4-connected cells of height at or
/// above it, not wrapping, of at least `RANGE_MIN_KM2`, each a range or a
/// massif by its length and elongation.
pub fn ranges(g: &RangeGrid, threshold_m: f32) -> RangeStats {
    let cell_km = g.cell_blocks as f64 * WORLD_METRES_PER_BLOCK / 1000.0;
    let upland: Vec<bool> = g.height.iter().map(|&v| v >= threshold_m).collect();
    let mut counts = [0usize; 7];
    for (_, &s) in upland.iter().zip(g.setting).filter(|&(&up, _)| up) {
        let code = usize::from(s);
        counts[if code < counts.len() { code } else { 0 }] += 1;
    }
    let total = counts.iter().sum::<usize>().max(1) as f64;
    let mut out = RangeStats {
        threshold_m,
        ranges: Vec::new(),
        massifs: Vec::new(),
        by_setting: counts.map(|n| n as f64 / total),
    };
    for c in components(&upland, g.w, g.h) {
        let area_km2 = c.cells.len() as f64 * cell_km * cell_km;
        if area_km2 < RANGE_MIN_KM2 {
            continue;
        }
        let length_km = length_km(&c.cells, g.w, cell_km);
        // Every upland cell is land, so the component lies inside one landmass.
        let continent = Some(g.continent[c.cells[0]] as usize).filter(|&k| k != u32::MAX as usize);
        let found = Upland {
            area_km2,
            length_km,
            continent,
        };
        // Length over mean width, where the mean width is area over length.
        let elongation = length_km * length_km / area_km2;
        if length_km >= RANGE_MIN_LENGTH_KM && elongation >= RANGE_MIN_ELONGATION {
            out.ranges.push(found);
        } else {
            out.massifs.push(found);
        }
    }
    out.ranges
        .sort_by(|a, b| b.length_km.total_cmp(&a.length_km));
    out.massifs
        .sort_by(|a, b| b.length_km.total_cmp(&a.length_km));
    out
}

/// The two outermost lines along each side of a region core: `[0]` is the
/// edge line and `[1]` the line just inside it, each in order along the edge.
#[derive(Debug, Clone, PartialEq)]
pub struct RegionEdges {
    pub west: [Vec<f32>; 2],
    pub east: [Vec<f32>; 2],
    pub north: [Vec<f32>; 2],
    pub south: [Vec<f32>; 2],
}

impl RegionEdges {
    /// The edges of the `core` x `core` row-major heights `height`.
    pub fn of(height: &[f32], core: usize) -> RegionEdges {
        let col = |x: usize| {
            (0..core)
                .map(|z| height[z * core + x])
                .collect::<Vec<f32>>()
        };
        let row = |z: usize| height[z * core..(z + 1) * core].to_vec();
        RegionEdges {
            west: [col(0), col(1)],
            east: [col(core - 1), col(core - 2)],
            north: [row(0), row(1)],
            south: [row(core - 1), row(core - 2)],
        }
    }
}

/// Steps across shared region edges against the steps beside them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeamStats {
    /// Shared edges between two built regions.
    pub edges: usize,
    /// Edges over the seam bar (`SEAM_FACTOR`, `SEAM_SLACK_M`).
    pub seams: usize,
    /// Per edge, how far the 99th percentile of the steps across exceeds the
    /// larger 99th percentile of the steps on the lines beside it (0 when it
    /// does not): the largest and the mean over edges.
    pub max_excess_m: f64,
    pub mean_excess_m: f64,
}

/// The seam statistic over the `side` x `side` region grid `regions`
/// (row-major, `None` where a region is not built).
pub fn seams(side: usize, regions: &[Option<RegionEdges>]) -> SeamStats {
    let mut excess = Vec::new();
    let mut out = SeamStats::default();
    let mut edge = |a_line: &[Vec<f32>; 2], b_line: &[Vec<f32>; 2]| {
        let steps = |p: &[f32], q: &[f32]| -> Vec<f64> {
            p.iter()
                .zip(q)
                .map(|(&u, &v)| f64::from((u - v).abs()))
                .collect()
        };
        let across = quantile(&mut steps(&a_line[0], &b_line[0]), 0.99);
        let beside = quantile(&mut steps(&a_line[0], &a_line[1]), 0.99)
            .max(quantile(&mut steps(&b_line[0], &b_line[1]), 0.99));
        if across > SEAM_FACTOR * beside + SEAM_SLACK_M {
            out.seams += 1;
        }
        excess.push((across - beside).max(0.0));
    };
    for z in 0..side {
        for x in 0..side {
            let Some(a) = &regions[z * side + x] else {
                continue;
            };
            if let Some(Some(east)) = (x + 1 < side).then(|| &regions[z * side + x + 1]) {
                edge(&a.east, &east.west);
            }
            if let Some(Some(south)) = (z + 1 < side).then(|| &regions[(z + 1) * side + x]) {
                edge(&a.south, &south.north);
            }
        }
    }
    out.edges = excess.len();
    out.max_excess_m = excess.iter().copied().fold(0.0, f64::max);
    out.mean_excess_m = excess.iter().sum::<f64>() / excess.len().max(1) as f64;
    out
}

/// The nearest-rank `q` quantile of `values` (0 when empty).
fn quantile(values: &mut [f64], q: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    let rank = (q * values.len() as f64).ceil() as usize;
    values[rank.clamp(1, values.len()) - 1]
}

/// The hotspot tracks and their sink (`WorldReport::tracks`).
fn track_summary(history: &WorldHistory) -> Option<[f64; 4]> {
    let sink = history.present.hotspot_sink_m.as_ref()?;
    let points = || history.hotspot_tracks.iter().flat_map(|t| &t.points);
    Some([
        history.hotspot_tracks.len() as f64,
        points().count() as f64,
        points().map(|p| p.age_myr).fold(0.0, f64::max),
        sink.iter().copied().fold(0.0, f64::min),
    ])
}

/// Percentiles of the present uplift rate and age (`WorldReport::uplift`).
fn uplift_summary(present: &PresentFields) -> Option<[f64; 5]> {
    let (rate, age) = (
        present.uplift_rate_m_myr.as_ref()?,
        present.uplift_age_myr.as_ref()?,
    );
    let mut all = rate.clone();
    let mut positive: Vec<f64> = rate.iter().copied().filter(|&r| r > 0.0).collect();
    let mut ages = age.clone();
    Some([
        quantile(&mut all, 0.01),
        quantile(&mut all, 0.99),
        quantile(&mut positive, 0.99),
        quantile(&mut ages, 0.5),
        quantile(&mut ages, 0.9),
    ])
}

/// The broad pass's height over its whole grid, apron included.
pub struct BroadGrid<'a> {
    pub height: &'a [f32],
    /// Cells along the grid's side.
    pub cells: usize,
    pub metres_per_cell: f64,
}

/// One region against the broad pass over the same area.
pub struct SwapArea<'a> {
    /// The region core's heights, `core` x `core` row-major.
    pub region: &'a [f32],
    pub core: usize,
    pub detail_metres: f64,
    /// The broad grid cell at the core's north-west corner.
    pub at: (usize, usize),
    /// Detail cells per broad cell.
    pub per: usize,
}

/// Per 8 km window of `area`: the absolute difference between the region's
/// and the broad pass's mean height, and between their mean hillshade.
///
/// The region is hillshaded on its own core (edges clamped) and the broad
/// pass on the broad cells under the core with one cell more on every side,
/// each at its own cell size, as the viewer draws them. A window is
/// `SWAP_WINDOW_M` of detail cells over the broad cells it covers; a strip
/// narrower than a window at the core's south and east edge is left out.
pub fn swap_windows(area: &SwapArea, broad: &BroadGrid, shade: Shade) -> Vec<(f64, f64)> {
    let core = area.core;
    let per = area.per;
    let window = (SWAP_WINDOW_M / area.detail_metres).round() as usize;
    let bw = window / per;
    let n = core / per;
    // The broad cells under the core with a one-cell apron.
    let side = n + 2;
    let mut patch = Vec::with_capacity(side * side);
    for z in 0..side {
        let row = (area.at.1 + z - 1) * broad.cells + area.at.0 - 1;
        patch.extend_from_slice(&broad.height[row..row + side]);
    }
    let broad_shade = shade(&patch, side, side, broad.metres_per_cell);
    let region_shade = shade(area.region, core, core, area.detail_metres);
    let mean = |field: &[f32], w: usize, (x0, z0): (usize, usize), k: usize| {
        let mut sum = 0.0f64;
        for z in z0..z0 + k {
            for x in x0..x0 + k {
                sum += f64::from(field[z * w + x]);
            }
        }
        sum / (k * k) as f64
    };
    let mut out = Vec::new();
    for wz in 0..core / window {
        for wx in 0..core / window {
            let d = (wx * window, wz * window);
            let b = (1 + wx * bw, 1 + wz * bw);
            let height = mean(area.region, core, d, window) - mean(&patch, side, b, bw);
            let light = mean(&region_shade, core, d, window) - mean(&broad_shade, side, b, bw);
            out.push((height.abs(), light.abs()));
        }
    }
    out
}

/// Height and hillshade differences over swap windows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SwapStats {
    pub windows: usize,
    pub height_mean_m: f64,
    pub height_max_m: f64,
    /// Hillshade is a factor in 0..1.
    pub shade_mean: f64,
    pub shade_max: f64,
}

impl SwapStats {
    /// Whether the height differences are within the swap tolerance.
    pub fn within_tolerance(&self) -> bool {
        self.height_mean_m <= SWAP_MEAN_M && self.height_max_m <= SWAP_MAX_M
    }
}

/// The mean and largest of each kind of difference in `diffs`.
pub fn swap_stats(diffs: &[(f64, f64)]) -> SwapStats {
    let n = diffs.len().max(1) as f64;
    SwapStats {
        windows: diffs.len(),
        height_mean_m: diffs.iter().map(|d| d.0).sum::<f64>() / n,
        height_max_m: diffs.iter().map(|d| d.0).fold(0.0, f64::max),
        shade_mean: diffs.iter().map(|d| d.1).sum::<f64>() / n,
        shade_max: diffs.iter().map(|d| d.1).fold(0.0, f64::max),
    }
}

/// Cells whose height is within this many metres of sea level are the coast
/// band of the grid-axis statistic.
pub const GRID_COAST_BAND_M: f32 = 200.0;

/// How much of the terrain's shape is locked to the history's coarse grid:
/// the 4.8 km cells the broad pass reconstructs its crust from. All four are
/// 0 on terrain with no memory of the grid.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GridSteps {
    /// Mean absolute height difference of land-land neighbour pairs (4-adjacent
    /// broad cells, both above `SEA_LEVEL_M`) that cross a history cell
    /// boundary, over the mean of those that do not, minus 1. 0 when either set
    /// is empty.
    pub land_excess: f64,
    /// Share of land-water neighbour pairs (exactly one cell above
    /// `SEA_LEVEL_M`) that cross a history cell boundary, over the share of all
    /// neighbour pairs that do, minus 1. 0 with no coast pair.
    pub coast_excess: f64,
    /// Slope-weighted cos 4 theta of the central-difference height gradient
    /// over land cells: 1 when every slope runs along a grid axis, 0 with no
    /// preferred direction, -1 when all slopes are diagonal.
    pub land_axis: f64,
    /// The same over cells within `GRID_COAST_BAND_M` of sea level.
    pub coast_axis: f64,
}

/// The grid-lock statistics of an `n` x `n` row-major broad height grid.
/// `boundary_x[x]` (for x below `n - 1`) is true when broad cells `x` and
/// `x + 1` of a row lie under different history cells; `boundary_z[z]` is the
/// same for rows `z` and `z + 1`.
fn grid_steps(height: &[f32], n: usize, boundary_x: &[bool], boundary_z: &[bool]) -> GridSteps {
    // Land-land steps and coast pairs, over every 4-adjacent pair.
    let (mut cross_sum, mut cross_n) = (0.0f64, 0usize);
    let (mut inside_sum, mut inside_n) = (0.0f64, 0usize);
    let (mut coast_cross, mut coast_all) = (0usize, 0usize);
    let (mut pairs_cross, mut pairs_all) = (0usize, 0usize);
    let mut visit = |a: f32, b: f32, crosses: bool| {
        pairs_all += 1;
        pairs_cross += usize::from(crosses);
        let (a_land, b_land) = (a > SEA_LEVEL_M, b > SEA_LEVEL_M);
        if a_land && b_land {
            let step = f64::from((a - b).abs());
            if crosses {
                cross_sum += step;
                cross_n += 1;
            } else {
                inside_sum += step;
                inside_n += 1;
            }
        } else if a_land != b_land {
            coast_all += 1;
            coast_cross += usize::from(crosses);
        }
    };
    for z in 0..n {
        for x in 0..n {
            let a = height[z * n + x];
            if x + 1 < n {
                visit(a, height[z * n + x + 1], boundary_x[x]);
            }
            if z + 1 < n {
                visit(a, height[(z + 1) * n + x], boundary_z[z]);
            }
        }
    }
    // The inside mean has a floor of 1 m so perfectly flat ground inside a
    // cell keeps the ratio finite; real terrain's mean is tens of metres.
    let land_excess = if cross_n == 0 || inside_n == 0 {
        0.0
    } else {
        (cross_sum / cross_n as f64) / (inside_sum / inside_n as f64).max(1.0) - 1.0
    };
    let coast_excess = if coast_all == 0 || pairs_cross == 0 {
        0.0
    } else {
        (coast_cross as f64 / coast_all as f64) / (pairs_cross as f64 / pairs_all as f64) - 1.0
    };

    // Axis alignment: sum of (gx^4 - 6 gx^2 gz^2 + gz^4) / (gx^2 + gz^2) over
    // the weights gx^2 + gz^2, on interior cells.
    let (mut land_num, mut land_den) = (0.0f64, 0.0f64);
    let (mut coast_num, mut coast_den) = (0.0f64, 0.0f64);
    for z in 1..n.saturating_sub(1) {
        for x in 1..n.saturating_sub(1) {
            let at = |x: usize, z: usize| f64::from(height[z * n + x]);
            let gx = at(x + 1, z) - at(x - 1, z);
            let gz = at(x, z + 1) - at(x, z - 1);
            let w = gx * gx + gz * gz;
            if w == 0.0 {
                continue;
            }
            let num = (gx * gx * gx * gx - 6.0 * gx * gx * gz * gz + gz * gz * gz * gz) / w;
            let h = height[z * n + x];
            if h > SEA_LEVEL_M {
                land_num += num;
                land_den += w;
            }
            if (h - SEA_LEVEL_M).abs() <= GRID_COAST_BAND_M {
                coast_num += num;
                coast_den += w;
            }
        }
    }
    let ratio = |num: f64, den: f64| if den > 0.0 { num / den } else { 0.0 };
    GridSteps {
        land_excess,
        coast_excess,
        land_axis: ratio(land_num, land_den),
        coast_axis: ratio(coast_num, coast_den),
    }
}

/// Whether the `n` x `n` row-major `height` grid is level at each cell: the
/// height range (highest minus lowest) over the square window of `half`
/// cells either side, clipped at the grid's edge, is at most `relief_m`.
/// Separable running extremes: along rows, then along columns.
// note: the sibling `world::cut::sliding_min` is private, start-indexed, f64
// and wraps; the playable square does not wrap and needs a centred, clipped
// window, so this stays a separate helper (two uses).
fn level_cells(height: &[f32], n: usize, half: usize, relief_m: f32) -> Vec<bool> {
    let mut row_max = vec![0f32; n * n];
    let mut row_min = vec![0f32; n * n];
    for z in 0..n {
        let row = &height[z * n..(z + 1) * n];
        for x in 0..n {
            let window = &row[x.saturating_sub(half)..=(x + half).min(n - 1)];
            let (mut hi, mut lo) = (f32::MIN, f32::MAX);
            for &v in window {
                hi = hi.max(v);
                lo = lo.min(v);
            }
            row_max[z * n + x] = hi;
            row_min[z * n + x] = lo;
        }
    }
    let mut level = vec![false; n * n];
    let mut hi = vec![0f32; n];
    let mut lo = vec![0f32; n];
    for z in 0..n {
        let (first, last) = (z.saturating_sub(half), (z + half).min(n - 1));
        hi.copy_from_slice(&row_max[first * n..(first + 1) * n]);
        lo.copy_from_slice(&row_min[first * n..(first + 1) * n]);
        for k in first + 1..=last {
            for x in 0..n {
                hi[x] = hi[x].max(row_max[k * n + x]);
                lo[x] = lo[x].min(row_min[k * n + x]);
            }
        }
        for x in 0..n {
            level[z * n + x] = hi[x] - lo[x] <= relief_m;
        }
    }
    level
}

/// The broad heights of the belt ground (at or above `HEADROOM_BELT_MIN_M`)
/// of one history setting.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BeltHeights {
    pub area_km2: f64,
    pub median_m: f64,
    pub p99_m: f64,
    pub max_m: f64,
}

/// The summary of `heights` (sorted in place) over cells of `cell_km2`.
fn belt_heights(heights: &mut [f32], cell_km2: f64) -> BeltHeights {
    heights.sort_by(f32::total_cmp);
    let at = |q: f64| {
        heights
            .get(((heights.len() as f64 - 1.0) * q).round() as usize)
            .map_or(0.0, |&v| f64::from(v))
    };
    BeltHeights {
        area_km2: heights.len() as f64 * cell_km2,
        median_m: at(0.5),
        p99_m: at(0.99),
        max_m: at(1.0),
    }
}

/// The plumes of a world history.
#[derive(Debug, Clone, PartialEq)]
pub struct PlumeSummary {
    pub count: usize,
    /// Earliest and latest birth, Myr (0 and 0 when there are none).
    pub born_myr: (f64, f64),
    /// Smallest and largest buoyancy flux, kg/s (0 and 0 when there are none).
    pub flux_kg_s: (f64, f64),
    /// Present hotspot volcanoes, on any crust.
    pub hotspot_volcanoes: usize,
    /// Plumes over a plate slower than `SLOW_PLATE_MM_YR` at the end of the
    /// history.
    pub slow_plate: usize,
}

/// One wrapped region of the present dynamic topography, at least
/// `SWELL_MIN_M` above or below zero.
#[derive(Debug, Clone, PartialEq)]
pub struct SwellLine {
    /// Largest height in the region (or the lowest, for a basin), metres.
    pub peak_m: f64,
    pub area_km2: f64,
    /// Equivalent diameter, km, of the cells connected to the peak (inside the
    /// region) whose magnitude is at least half the peak's: the width at half
    /// height, which the whole-region `area_km2` overstates.
    pub half_width_km: f64,
    /// Share of the region's summed magnitude that comes from plumes, the rest
    /// from slabs.
    pub plume_share: f64,
    /// Depth band, km, of the layer that contributes most at most of its cells.
    pub top_km: f64,
    pub bottom_km: f64,
    /// Speed in mm/yr of the slowest plate under a plume inside the region, or
    /// failing that of the nearest plume within `NEAR_PLUME_KM` of its peak;
    /// `None` when there is none.
    pub plate_mm_yr: Option<f64>,
}

/// The swells and basins of the present solve, largest first.
#[derive(Debug, Clone, PartialEq)]
pub struct SwellReport {
    /// Kilometres per solve cell.
    pub cell_km: f64,
    pub lines: Vec<SwellLine>,
}

/// (Stalled plates, plates owning cells) of `motion`.
pub fn stalled_plates(motion: &[PlateMotion]) -> (usize, usize) {
    let present = motion.iter().filter(|m| m.cells > 0);
    (
        present.clone().filter(|m| m.stalled).count(),
        present.count(),
    )
}

/// The plume summary of `plumes` and the `hotspots` volcanoes they dropped.
pub fn plume_summary(plumes: &[PlumeRecord], hotspots: usize) -> PlumeSummary {
    let span = |pick: fn(&PlumeRecord) -> f64| {
        plumes
            .iter()
            .map(pick)
            .fold(None, |acc: Option<(f64, f64)>, v| {
                Some(acc.map_or((v, v), |(lo, hi)| (lo.min(v), hi.max(v))))
            })
    };
    PlumeSummary {
        count: plumes.len(),
        born_myr: span(|p| p.born_myr).unwrap_or((0.0, 0.0)),
        flux_kg_s: span(|p| p.flux_kg_s).unwrap_or((0.0, 0.0)),
        hotspot_volcanoes: hotspots,
        slow_plate: plumes
            .iter()
            .filter(|p| p.plate_mm_yr < SLOW_PLATE_MM_YR)
            .count(),
    }
}

/// Cells of region `region` of `label` connected (wrapped, 4-neighbour, inside
/// the region) to `peak_at` whose value has the peak's sign and at least half
/// its magnitude. `seen` is scratch of `m * m` flags, left set for the cells
/// visited, so regions (which are disjoint) can share it.
fn half_height_cells(
    total: &[f64],
    label: &[u32],
    region: u32,
    peak_at: usize,
    m: usize,
    seen: &mut [bool],
) -> usize {
    let half = 0.5 * total[peak_at];
    let reaches = |c: usize| label[c] == region && total[c] * half >= half * half;
    let mut count = 0;
    let mut stack = vec![peak_at];
    seen[peak_at] = true;
    while let Some(c) = stack.pop() {
        count += 1;
        for nc in torus::neighbours4(c, m) {
            if !seen[nc] && reaches(nc) {
                seen[nc] = true;
                stack.push(nc);
            }
        }
    }
    count
}

/// The wrapped regions of `diag`'s slab plus plume topography at or above
/// `SWELL_MIN_M` and, separately, at or below minus it, largest first (equal
/// areas keep highs before lows and scan order). Each region's plume share is
/// its summed plume magnitude over its summed plume and slab magnitudes, and
/// its depth band that of the layer most often dominant among its cells; the
/// plate speed under it is that of the slowest plate under a plume inside it.
pub fn swells(diag: &MantleDiag, plumes: &[PlumeRecord]) -> SwellReport {
    let m = diag.m;
    let cell_km2 = diag.cell_km * diag.cell_km;
    let total: Vec<f64> = diag
        .slab_m
        .iter()
        .zip(&diag.plume_m)
        .map(|(&a, &b)| f64::from(a) + f64::from(b))
        .collect();
    let mut lines = Vec::new();
    for high in [true, false] {
        let mask: Vec<bool> = total
            .iter()
            .map(|&v| {
                if high {
                    v >= SWELL_MIN_M
                } else {
                    v <= -SWELL_MIN_M
                }
            })
            .collect();
        let (label, count) = torus::components(&mask, m);
        let count = count as usize;
        let layers = usize::from(u8::MAX) + 1;
        let per_solve =
            diag.cell_km / (COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0);
        let mut plate = vec![None::<f64>; count];
        let at = |v: f64| (libm::floor(v / per_solve) as usize).min(m - 1);
        for p in plumes {
            let l = label[at(p.at.1) * m + at(p.at.0)];
            if l != u32::MAX {
                let slot = &mut plate[l as usize];
                *slot = Some(slot.map_or(p.plate_mm_yr, |v| v.min(p.plate_mm_yr)));
            }
        }
        let mut cells = vec![0usize; count];
        let mut peak = vec![0.0_f64; count];
        let mut peak_at = vec![0usize; count];
        let mut plume = vec![0.0_f64; count];
        let mut slab = vec![0.0_f64; count];
        let mut votes = vec![vec![0u32; layers]; count];
        for (c, &l) in label.iter().enumerate() {
            if l == u32::MAX {
                continue;
            }
            let l = l as usize;
            cells[l] += 1;
            if total[c].abs() > peak[l].abs() {
                peak[l] = total[c];
                peak_at[l] = c;
            }
            plume[l] += f64::from(diag.plume_m[c]).abs();
            slab[l] += f64::from(diag.slab_m[c]).abs();
            votes[l][usize::from(diag.dominant_layer[c])] += 1;
        }
        // A swell whose head lies downstream of its plume may not contain the
        // plume's own cell: it takes the nearest plume within `NEAR_PLUME_KM`
        // of its peak.
        for (l, slot) in plate.iter_mut().enumerate() {
            if slot.is_some() {
                continue;
            }
            let (px, pz) = ((peak_at[l] % m) as f64 + 0.5, (peak_at[l] / m) as f64 + 0.5);
            let side = m as f64;
            let nearest = plumes
                .iter()
                .map(|p| {
                    let (dx, dz) = (
                        torus::wrap_offset(px, (at(p.at.0) as f64) + 0.5, side),
                        torus::wrap_offset(pz, (at(p.at.1) as f64) + 0.5, side),
                    );
                    ((dx * dx + dz * dz).sqrt() * diag.cell_km, p.plate_mm_yr)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            *slot = nearest.filter(|&(d, _)| d <= NEAR_PLUME_KM).map(|(_, v)| v);
        }
        let mut seen = vec![false; m * m];
        for l in 0..count {
            let half_cells = half_height_cells(&total, &label, l as u32, peak_at[l], m, &mut seen);
            let layer = (0..layers)
                .max_by_key(|&k| (votes[l][k], std::cmp::Reverse(k)))
                .map_or(0, |k| k as u8);
            let (top_km, bottom_km) = MantleDiag::band_km(layer).unwrap_or((0.0, 0.0));
            let weight = plume[l] + slab[l];
            lines.push(SwellLine {
                peak_m: peak[l],
                area_km2: cells[l] as f64 * cell_km2,
                half_width_km: 2.0 * (half_cells as f64 * cell_km2 / std::f64::consts::PI).sqrt(),
                plume_share: if weight > 0.0 { plume[l] / weight } else { 0.0 },
                top_km,
                bottom_km,
                plate_mm_yr: plate[l],
            });
        }
    }
    lines.sort_by(|a, b| b.area_km2.total_cmp(&a.area_km2));
    SwellReport {
        cell_km: diag.cell_km,
        lines,
    }
}

/// A chain of hotspot volcanoes needs at least this many survivors spread over
/// at least `CHAIN_MIN_KM` to count as one.
pub const CHAIN_MIN_VOLCANOES: usize = 3;
/// See `CHAIN_MIN_VOLCANOES`.
pub const CHAIN_MIN_KM: f64 = 50.0;

/// One plume's surviving hotspot chain over the whole history.
#[derive(Debug, Clone, PartialEq)]
pub struct ChainLine {
    /// Index into `WorldHistory::plumes`.
    pub plume: usize,
    pub born_myr: f64,
    /// Surviving volcanoes the plume dropped (the others were consumed at
    /// trenches or never fell on a plate).
    pub volcanoes: usize,
    /// Largest wrapped distance from the plume to one of them, km.
    pub length_km: f64,
    /// Youngest and oldest survivor, Myr.
    pub age_myr: (f64, f64),
    /// Of the pairs of survivors at least 1 km apart in distance from the
    /// plume, the share in which the nearer one is the younger; `None` with no
    /// such pair.
    pub ordered_share: Option<f64>,
}

impl ChainLine {
    /// Whether the survivors form a chain: `CHAIN_MIN_VOLCANOES` or more spread
    /// over `CHAIN_MIN_KM` or more.
    pub fn is_chain(&self) -> bool {
        self.volcanoes >= CHAIN_MIN_VOLCANOES && self.length_km >= CHAIN_MIN_KM
    }
}

/// Each plume's surviving chain: its hotspot volcanoes (`Feature::plume`),
/// their distance from the plume (wrapped, km at `cell_km` per coarse cell on
/// an `n`-cell side) and their age at `t_end_myr`.
pub fn plume_chains(
    features: &[Feature],
    plumes: &[PlumeRecord],
    (n, cell_km): (usize, f64),
    t_end_myr: f64,
) -> Vec<ChainLine> {
    let side = n as f64;
    plumes
        .iter()
        .enumerate()
        .map(|(k, p)| {
            // (distance km, age Myr) of each survivor.
            let mut found: Vec<(f64, f64)> = features
                .iter()
                .filter(|f| f.kind == FeatureKind::Hotspot && usize::from(f.plume) == k)
                .map(|f| {
                    let (dx, dz) = (
                        torus::wrap_offset(p.at.0, f.at.0, side),
                        torus::wrap_offset(p.at.1, f.at.1, side),
                    );
                    (
                        (dx * dx + dz * dz).sqrt() * cell_km,
                        t_end_myr - f.birth_myr,
                    )
                })
                .collect();
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut ordered, mut pairs) = (0usize, 0usize);
            for (a, va) in found.iter().enumerate() {
                for vb in &found[a + 1..] {
                    if vb.0 - va.0 >= 1.0 {
                        pairs += 1;
                        ordered += usize::from(va.1 <= vb.1);
                    }
                }
            }
            ChainLine {
                plume: k,
                born_myr: p.born_myr,
                volcanoes: found.len(),
                length_km: found.last().map_or(0.0, |v| v.0),
                age_myr: found
                    .iter()
                    .fold((f64::MAX, 0.0), |(lo, hi), v| (lo.min(v.1), hi.max(v.1))),
                ordered_share: (pairs > 0).then(|| ordered as f64 / pairs as f64),
            }
        })
        .map(|mut line| {
            if line.volcanoes == 0 {
                line.age_myr = (0.0, 0.0);
            }
            line
        })
        .collect()
}

/// Share of the plates owning cells that were stalled in each full window,
/// with the window's end time.
pub fn stall_timeline(samples: &[StallSample]) -> Vec<(f64, f64)> {
    samples
        .iter()
        .map(|s| (s.t_myr, s.stalled as f64 / s.plates.max(1) as f64))
        .collect()
}

/// The shares of present trench front cells whose upper plate only, lower
/// plate only, both or neither is stalled; `None` with no margin recorded.
pub fn stalled_trench(margins: &[MarginRecord], motion: &[PlateMotion]) -> Option<[f64; 4]> {
    if margins.is_empty() {
        return None;
    }
    let stalled = |plate: u8| motion.get(usize::from(plate)).is_some_and(|m| m.stalled);
    let mut counts = [0usize; 4];
    for m in margins {
        let slot = match (stalled(m.over), stalled(m.down)) {
            (true, false) => 0,
            (false, true) => 1,
            (true, true) => 2,
            (false, false) => 3,
        };
        counts[slot] += 1;
    }
    Some(counts.map(|c| c as f64 / margins.len() as f64))
}

/// What the stall onsets say about the blocking contacts.
#[derive(Debug, Clone, PartialEq)]
pub struct OnsetSummary {
    pub count: usize,
    /// Onsets with no cell of their own blocking: stalled with a welded partner.
    pub welded: usize,
    /// Median blocking cells as a share of the plate's continental cells, and of
    /// the cells on the edge of its continent (over the onsets with a blocking
    /// cell of their own).
    pub median_of_continent: f64,
    pub median_of_edge: f64,
    /// Median blocking cells over the same onsets.
    pub median_cells: f64,
    /// Share of those onsets blocked by under 5 % of the continental cells.
    pub small_share: f64,
}

/// Summary of `onsets`.
pub fn onset_summary(onsets: &[StallOnset]) -> OnsetSummary {
    let own: Vec<&StallOnset> = onsets.iter().filter(|o| o.blocking_cells > 0).collect();
    let ratio = |f: fn(&StallOnset) -> f64| {
        let mut v: Vec<f64> = own.iter().map(|o| f(o)).collect();
        quantile(&mut v, 0.5)
    };
    OnsetSummary {
        count: onsets.len(),
        welded: onsets.len() - own.len(),
        median_of_continent: ratio(|o| o.blocking_cells as f64 / o.continental_cells.max(1) as f64),
        median_of_edge: ratio(|o| o.blocking_cells as f64 / o.edge_cells.max(1) as f64),
        median_cells: ratio(|o| o.blocking_cells as f64),
        small_share: own
            .iter()
            .filter(|o| (o.blocking_cells as f64) < 0.05 * o.continental_cells as f64)
            .count() as f64
            / own.len().max(1) as f64,
    }
}

/// The world report of one created world.
#[derive(Debug, Clone)]
pub struct WorldReport {
    pub seed: u64,
    pub playable_blocks: i64,
    pub broad_cell_blocks: i64,
    pub regions_per_side: u32,
    /// Regions the builder skips as ocean-only.
    pub ocean_only: usize,
    /// Region files present in the cache.
    pub regions_built: usize,
    /// Share of the playable square above sea level.
    pub land_share: f64,
    pub census: Census,
    /// The census's landmasses by size, with the mid-size islands (plan
    /// 02.8-02).
    pub landmasses: Landmasses,
    /// The arc chains of the playable square (plan 02.8-02).
    pub arc_chains: Vec<ArcChain>,
    /// Share of the playable square in each `HYPSOMETRY_EDGES_M` band.
    pub hypsometry: Vec<f64>,
    /// Share of land cells (broad height above `SEA_LEVEL_M`) in each
    /// `HYPSOMETRY_EDGES_M` band.
    pub land_hypsometry: Vec<f64>,
    /// The uplands at each `RANGE_THRESHOLDS_M` height, in that order.
    pub ranges: Vec<RangeStats>,
    /// Area in km2 of the continental broad cells of the playable square by
    /// the present upper-plate regime of the history cell under each cell's
    /// centre, indexed by `REGIME_*` code (0 none, 1 shortening, 2 neutral,
    /// 3 extending; codes above 3 count under 0).
    pub regime_km2: [f64; 4],
    /// Km of present trench front by upper-plate regime (shortening, neutral,
    /// extending) and by the larger term of the regime driver (upper-plate
    /// velocity, slab rollback); `None` under the kinematic rules.
    pub regime_cause_km: Option<[[f64; 2]; 3]>,
    /// Slab dip 10th, 50th and 90th percentiles in degrees, then arc distance
    /// 10th, 50th and 90th percentiles in km, over the present trench front
    /// cells; `None` under the kinematic rules.
    pub dip_arc: Option<[f64; 6]>,
    /// Minimum, 1st percentile, 99th percentile and maximum, in metres, of the
    /// air-loaded mantle dynamic topography over the history's n x n cells of
    /// the whole wrapped domain; `None` under the kinematic rules.
    pub dynamic_topography_m: Option<[f64; 4]>,
    /// Uplift rate 1st percentile, 99th percentile and 99th percentile of the
    /// positive rates (m/Myr), then uplift age 50th and 90th percentiles
    /// (Myr), over the history's n x n cells; `None` under the kinematic
    /// rules.
    pub uplift: Option<[f64; 5]>,
    /// Hotspot tracks on continental crust: how many, their points in all, the
    /// oldest point's age (Myr) and the deepest sink of the ribbons (m, at
    /// most 0); `None` under the kinematic rules.
    pub tracks: Option<[f64; 4]>,
    /// The plumes and the hotspot volcanoes they dropped.
    pub plumes: PlumeSummary,
    /// The swells and basins of the dynamic topography; `None` under the
    /// kinematic rules.
    pub swells: Option<SwellReport>,
    /// Plates stalled at the end of the history and plates that own any cells
    /// (`PlateMotion::stalled`).
    pub stalled_plates: (usize, usize),
    /// Share of plates stalled in each full 10 Myr window, with its end time.
    pub stall_timeline: Vec<(f64, f64)>,
    /// Present trench front cells by which plate is stalled: upper only, lower
    /// only, both, neither; `None` under the kinematic rules.
    pub stalled_trench: Option<[f64; 4]>,
    /// Share of the slab mass above 660 km, and of all placed slab mass, that
    /// was deposited while its downgoing plate was stalled; `None` under the
    /// kinematic rules.
    pub slab_stalled: Option<(f64, f64)>,
    /// What the blocking contacts looked like when plates stalled.
    pub onsets: OnsetSummary,
    /// Each plume's surviving hotspot chain.
    pub chains: Vec<ChainLine>,
    /// Room to breathe: continents, sea gaps, land spread, open coast, speed
    /// rules and where plates stalled (phase 02.6).
    pub breathe: BreatheReport,
    /// The cut (plan 02.6-08): the world's cut rule, what every rule would
    /// choose on this history, and the square's land after the world's cut.
    pub cut: CutReport,
    /// Area in km2 of land broad cells of the playable square that are level
    /// (`level_cells`: height range in the window of about 10 km at most
    /// `LEVEL_UPLAND_RELIEF_M`) and at or above each `LEVEL_UPLAND_HEIGHTS_M`
    /// height, in that order.
    pub level_upland_km2: [f64; 3],
    /// Of the level land at or above the first `LEVEL_UPLAND_HEIGHTS_M`
    /// height, the area in km2 whose history setting is a retro-arc belt.
    pub level_upland_retro_arc_km2: f64,
    /// Area in km2 of land broad cells of the playable square whose `plateau`
    /// strength is at least `PLATEAU_STRENGTH_MIN`.
    pub plateau_km2: f64,
    /// Median broad height in metres of land cells whose `plateau` strength is
    /// at least `PLATEAU_TOP_STRENGTH`; `None` when there are none.
    pub plateau_top_median_m: Option<f64>,
    /// Area in km2 of land in each `HEADROOM_EDGES_M` band: band i from edge
    /// i up to edge i + 1, the last from its edge up.
    pub headroom_km2: [f64; 4],
    /// Heights of collision belt ground and of retro-arc belt ground (history
    /// setting under the cell; broad height at or above `HEADROOM_BELT_MIN_M`),
    /// in that order.
    pub belt_heights: [BeltHeights; 2],
    /// How much terrain is locked to the history's 4.8 km grid.
    pub grid: GridSteps,
    pub seams: SeamStats,
    pub swap: SwapStats,
    /// Bytes on disk of the world sidecars and broad tiles, and of the
    /// region files.
    pub broad_bytes: u64,
    pub region_bytes: u64,
}

/// The report of `world` over its broad pass and the region files built so
/// far, hillshading with `shade`.
/// The cut lines of a world (plan 02.6-08).
#[derive(Debug, Clone, PartialEq)]
pub struct CutReport {
    /// The world's rule and its coast ranking.
    pub rule: CutRule,
    pub coast_rank: CoastRank,
    /// Every rule's choice on this history, in `CutRule::ALL` order, the
    /// world's own among them, then the coast rule under each other ranking
    /// (plans 02.6-09 and 02.6-10); the border shapes dropped.
    pub choices: Vec<CutChoice>,
    /// The square's land after the world's own cut.
    pub after: AfterCut,
    /// Plan 02.6-10: the square's land after the coast rule under each
    /// ranking that is not the world's own cut, on the same history (the
    /// cut-only options read without a build).
    pub coast_after: Vec<(CoastRank, AfterCut)>,
    /// Plan 02.6-10's option (e) on the same history: the world's own coast
    /// cut with its low necks drowned at each of `NECK_PROBES_M` (the
    /// height, the necks and land cells drowned, the square after); empty
    /// unless the world's cut is the coast rule with no necks drowned.
    pub necks_after: Vec<(f64, (usize, usize), AfterCut)>,
}

/// The neck heights, m, option (e) is read at on a coast world that drowns
/// none (plan 02.6-10): low necks only, and every neck.
pub const NECK_PROBES_M: [f64; 2] = [500.0, 5000.0];

/// [`CutReport`] of `world` with `elevation_m` its coarse structural
/// elevation.
pub fn cut_report(world: &World, elevation_m: &[f64]) -> CutReport {
    let h = &world.history;
    let land: Vec<bool> = elevation_m.iter().map(|&e| e > 0.0).collect();
    let own_rank = world.config.cut.coast_rank;
    let others: Vec<CoastRank> = CoastRank::ALL
        .iter()
        .copied()
        .filter(|&r| r != own_rank)
        .collect();
    let own_is_coast = world.config.cut.rule == CutRule::Coast;
    let geometry = &world.config.spec.geometry;
    let side = geometry.coarse_cells() as usize;
    let cell = COARSE_CELL_BLOCKS as f64;
    let playable = geometry.playable_blocks;
    let after_of = |crop: &crate::world::cut::Crop| {
        let offset = (
            (crop.offset_blocks.0 / COARSE_CELL_BLOCKS) as usize,
            (crop.offset_blocks.1 / COARSE_CELL_BLOCKS) as usize,
        );
        let taper = |lx: usize, lz: usize| {
            crop.taper(playable, (lx as f64 + 0.5) * cell, (lz as f64 + 0.5) * cell)
        };
        after_cut(
            elevation_m,
            h.n,
            (offset, side),
            &taper,
            -ABYSS_DEPTH_M,
            h.cell_m / 1000.0,
        )
    };
    let mut coast_after = Vec::new();
    let mut choices: Vec<CutChoice> = CutRule::ALL
        .iter()
        .map(|&rule| cut_choice_ranked(h, &world.config, &land, rule, own_rank))
        .collect();
    for &rank in &others {
        let c = cut_choice_ranked(h, &world.config, &land, CutRule::Coast, rank);
        let crop = crate::world::crop_of_choice(h, &world.config, c.clone());
        coast_after.push((rank, after_of(&crop)));
        choices.push(c);
    }
    // Under another rule the coast rule's own ranking is read the same way.
    if !own_is_coast {
        let c = &choices[CutRule::ALL
            .iter()
            .position(|&r| r == CutRule::Coast)
            .expect("coast is a rule")];
        let crop = crate::world::crop_of_choice(h, &world.config, c.clone());
        coast_after.insert(0, (own_rank, after_of(&crop)));
    }
    let mut necks_after = Vec::new();
    if own_is_coast && world.config.cut.drown_necks_m == 0.0 {
        let own = cut_choice_ranked(h, &world.config, &land, CutRule::Coast, own_rank);
        for below in NECK_PROBES_M {
            let (c, drowned) =
                crate::world::with_necks_drowned(h, &world.config, elevation_m, own.clone(), below);
            let crop = crate::world::crop_of_choice(h, &world.config, c);
            necks_after.push((below, drowned, after_of(&crop)));
        }
    }
    for c in &mut choices {
        c.border = None;
    }
    CutReport {
        rule: world.config.cut.rule,
        coast_rank: own_rank,
        choices,
        after: after_of(&world.crop),
        coast_after,
        necks_after,
    }
}

pub fn world_report(world: &World, shade: Shade) -> Result<WorldReport, EngineError> {
    let spec = &world.config.spec;
    let geometry = &spec.geometry;
    let broad = &world.broad;
    let cells = broad.spec.cells as usize;
    let cb = broad.spec.cell_blocks;
    let apron = (-broad.spec.origin / cb) as usize;
    let n = geometry.broad_cells() as usize;

    let playable_heights: Vec<f32> = (apron..apron + n)
        .flat_map(|z| {
            broad.height[z * cells + apron..z * cells + apron + n]
                .iter()
                .copied()
        })
        .collect();
    let land: Vec<bool> = playable_heights.iter().map(|&v| v > SEA_LEVEL_M).collect();
    let land_share = land.iter().filter(|&&l| l).count() as f64 / land.len().max(1) as f64;

    // The coarse history cell under each broad cell's centre.
    let h = &world.history;
    let domain = geometry.domain_blocks;
    let (ox, oz) = world.crop.offset_blocks;
    let elevation_m = domain_structural_elevation_m(&world.history, &world.config.broad.crust)
        .ok_or_else(|| EngineError::Stage {
            stage: "report",
            message: format!(
                "world domain of {} coarse cells is not 2-3-5 smooth",
                world.history.n
            ),
        })?;
    let coarse = |c: usize, offset: i64| {
        let block = c as i64 * cb + cb / 2 + offset;
        (block.rem_euclid(domain) / COARSE_CELL_BLOCKS) as usize
    };
    let boundary_x: Vec<bool> = (0..n.saturating_sub(1))
        .map(|x| coarse(x, ox) != coarse(x + 1, ox))
        .collect();
    let boundary_z: Vec<bool> = (0..n.saturating_sub(1))
        .map(|z| coarse(z, oz) != coarse(z + 1, oz))
        .collect();
    let steps = grid_steps(&playable_heights, n, &boundary_x, &boundary_z);
    let cell_km = cb as f64 * WORLD_METRES_PER_BLOCK / 1000.0;
    let cell_km2 = cell_km * cell_km;
    let mut continental = vec![false; n * n];
    let mut rifted = vec![false; n * n];
    let mut setting = vec![0u8; n * n];
    let mut regime_cells = [0usize; 4];
    for z in 0..n {
        let row = coarse(z, oz) * h.n;
        for x in 0..n {
            let c = row + coarse(x, ox);
            continental[z * n + x] = h.crust_type[c] == CONTINENTAL;
            if continental[z * n + x] {
                let code = h.present.upper_plate_regime[c];
                regime_cells[usize::from(if code > REGIME_EXTENDING { 0 } else { code })] += 1;
            }
            rifted[z * n + x] = h.rifted.contains(&h.plate_id[c]);
            setting[z * n + x] = h.orogeny_type[c];
        }
    }
    // Every volcano that builds an edifice, at its present playable position:
    // a hotspot over continental crust builds none.
    let cell = COARSE_CELL_BLOCKS as f64;
    let volcanoes: Vec<(usize, FeatureKind)> = h
        .features
        .iter()
        .filter(|f| {
            let at = |v: f64| (v.floor() as usize).min(h.n - 1);
            !(f.kind == FeatureKind::Hotspot
                && h.continental_fraction[at(f.at.1) * h.n + at(f.at.0)] >= 0.5)
        })
        .filter_map(|f| {
            let place = |at: f64, offset: i64| {
                let p = wrap_period(at * cell - offset as f64, domain as f64);
                let k = (p / cb as f64).floor() as usize;
                (k < n).then_some(k)
            };
            Some((place(f.at.1, oz)? * n + place(f.at.0, ox)?, f.kind))
        })
        .collect();
    let census_grid = CensusGrid {
        w: n,
        h: n,
        cell_blocks: cb,
        land: &land,
        continental: &continental,
        rifted: &rifted,
        volcanoes: &volcanoes,
    };
    let (census, continent) = census_labelled(&census_grid);
    // Plan 02.8-02: landmasses by size and the arc chains, beside the census.
    let landmasses = landmasses(&census_grid);
    let arc_cones: Vec<ArcCone> = h
        .features
        .iter()
        .filter(|f| f.kind == FeatureKind::Arc)
        .filter_map(|f| {
            let place = |at: f64, offset: i64| {
                let p = wrap_period(at * cell - offset as f64, domain as f64) / cb as f64;
                (p < n as f64).then_some(p)
            };
            Some(ArcCone {
                at: (place(f.at.0, ox)?, place(f.at.1, oz)?),
                plate: f.plate,
                age_myr: h.t_end_myr - f.birth_myr,
            })
        })
        .collect();
    let arc_chains = arc_chains(&arc_cones, &land, n, cell_km);
    drop(arc_cones);
    let land_hypsometry = hypsometry(
        playable_heights
            .iter()
            .copied()
            .filter(|&v| v > SEA_LEVEL_M),
    );
    let hypsometry = hypsometry(playable_heights.iter().copied());
    let half = (LEVEL_UPLAND_HALF_WINDOW_M / (cb as f64 * WORLD_METRES_PER_BLOCK)).round() as usize;
    let level = level_cells(&playable_heights, n, half, LEVEL_UPLAND_RELIEF_M);
    let mut level_upland_cells = [0usize; 3];
    let mut level_retro_arc_cells = 0usize;
    for ((&v, &is_level), &code) in playable_heights.iter().zip(&level).zip(&setting) {
        if !is_level || v <= SEA_LEVEL_M {
            continue;
        }
        for (count, &at) in level_upland_cells.iter_mut().zip(&LEVEL_UPLAND_HEIGHTS_M) {
            *count += usize::from(v >= at);
        }
        level_retro_arc_cells +=
            usize::from(v >= LEVEL_UPLAND_HEIGHTS_M[0] && code == RETRO_ARC_CODE);
    }
    drop(level);
    let mut plateau_cells = 0usize;
    let mut plateau_tops: Vec<f32> = Vec::new();
    for (z, row) in playable_heights.chunks_exact(n).enumerate() {
        let strength = &broad.plateau[(apron + z) * cells + apron..][..n];
        for (&v, &s) in row.iter().zip(strength) {
            if v <= SEA_LEVEL_M {
                continue;
            }
            plateau_cells += usize::from(s >= PLATEAU_STRENGTH_MIN);
            if s >= PLATEAU_TOP_STRENGTH {
                plateau_tops.push(v);
            }
        }
    }
    let mut headroom_cells = [0usize; 4];
    let mut collision_heights: Vec<f32> = Vec::new();
    let mut retro_arc_heights: Vec<f32> = Vec::new();
    for (&v, &code) in playable_heights.iter().zip(&setting) {
        for (count, edges) in headroom_cells.iter_mut().zip(HEADROOM_EDGES_M.windows(2)) {
            *count += usize::from(v >= edges[0] && v < edges[1]);
        }
        headroom_cells[3] += usize::from(v >= HEADROOM_EDGES_M[3]);
        if v >= HEADROOM_BELT_MIN_M {
            match code {
                c if c == EventKind::Collision.code() => collision_heights.push(v),
                RETRO_ARC_CODE => retro_arc_heights.push(v),
                _ => {}
            }
        }
    }
    let belts = [
        belt_heights(&mut collision_heights, cell_km2),
        belt_heights(&mut retro_arc_heights, cell_km2),
    ];
    drop((collision_heights, retro_arc_heights));
    plateau_tops.sort_by(f32::total_cmp);
    let plateau_top_median_m = match plateau_tops.len() {
        0 => None,
        k if k % 2 == 1 => Some(f64::from(plateau_tops[k / 2])),
        k => Some(0.5 * (f64::from(plateau_tops[k / 2 - 1]) + f64::from(plateau_tops[k / 2]))),
    };
    drop(plateau_tops);
    let range_grid = RangeGrid {
        w: n,
        h: n,
        cell_blocks: cb,
        height: &playable_heights,
        continent: &continent,
        setting: &setting,
    };
    let ranges = RANGE_THRESHOLDS_M
        .iter()
        .map(|&t| ranges(&range_grid, t))
        .collect();
    drop((
        playable_heights,
        land,
        continental,
        rifted,
        continent,
        setting,
    ));

    // Regions: the ocean-only count, then every built region's edges and swap
    // windows, one file at a time.
    let jobs = WorldRegions::new(world);
    let side = geometry.regions_per_side();
    let core = REGION_CORE_CELLS as usize;
    let per = (cb / DETAIL_CELL_BLOCKS) as usize;
    let grid = BroadGrid {
        height: &broad.height,
        cells,
        metres_per_cell: cb as f64 * WORLD_METRES_PER_BLOCK,
    };
    let mut ocean_only = 0;
    let mut edges = Vec::with_capacity((side * side) as usize);
    let mut diffs = Vec::new();
    let mut region_bytes = 0;
    for i in 0..side * side {
        let index = (i % side, i / side);
        if jobs.skipped(index) {
            ocean_only += 1;
        }
        let path = jobs.path(index);
        if !path.exists() {
            edges.push(None);
            continue;
        }
        region_bytes += std::fs::metadata(&path)?.len();
        let file = mapfile::read(&path)?;
        let Some(LayerData::F32(height)) = file
            .layers
            .iter()
            .find(|l| l.name == "height")
            .map(|l| &l.data)
        else {
            return Err(EngineError::Stage {
                stage: "report",
                message: format!("{} has no f32 height layer", path.display()),
            });
        };
        edges.push(Some(RegionEdges::of(height, core)));
        let area = SwapArea {
            region: height,
            core,
            detail_metres: DETAIL_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK,
            at: (
                apron + index.0 as usize * core / per,
                apron + index.1 as usize * core / per,
            ),
            per,
        };
        diffs.extend(swap_windows(&area, &grid, shade));
    }
    let regions_built = edges.iter().filter(|e| e.is_some()).count();
    Ok(WorldReport {
        seed: spec.seed,
        playable_blocks: geometry.playable_blocks,
        broad_cell_blocks: cb,
        regions_per_side: side,
        ocean_only,
        regions_built,
        land_share,
        census,
        landmasses,
        arc_chains,
        hypsometry,
        land_hypsometry,
        ranges,
        regime_km2: regime_cells.map(|c| c as f64 * cell_km2),
        regime_cause_km: regime_cause_km(
            &world.history.margins,
            COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0,
        ),
        dip_arc: dip_arc(&world.history.margins),
        dynamic_topography_m: world
            .history
            .present
            .dynamic_topography_m
            .as_ref()
            .map(|field| {
                let mut v = field.clone();
                [
                    quantile(&mut v, 0.0),
                    quantile(&mut v, 0.01),
                    quantile(&mut v, 0.99),
                    quantile(&mut v, 1.0),
                ]
            }),
        uplift: uplift_summary(&world.history.present),
        tracks: track_summary(&world.history),
        plumes: plume_summary(
            &world.history.plumes,
            world
                .history
                .features
                .iter()
                .filter(|f| f.kind == FeatureKind::Hotspot)
                .count(),
        ),
        stalled_plates: stalled_plates(&world.history.plate_motion),
        stall_timeline: stall_timeline(&world.history.stall_samples),
        stalled_trench: stalled_trench(&world.history.margins, &world.history.plate_motion),
        slab_stalled: world.history.slab_stall.map(|st| {
            let share =
                |(stalled, total): (f64, f64)| if total > 0.0 { stalled / total } else { 0.0 };
            (share(st.above_660_kg), share(st.all_kg))
        }),
        onsets: onset_summary(&world.history.stall_onsets),
        cut: cut_report(world, &elevation_m),
        breathe: breathe_report(
            &world.history,
            &Frame::new(
                spec.salt,
                world.history.n,
                (
                    (ox / COARSE_CELL_BLOCKS) as usize,
                    (oz / COARSE_CELL_BLOCKS) as usize,
                ),
                geometry.coarse_cells() as usize,
            ),
            &elevation_m,
        ),
        chains: plume_chains(
            &world.history.features,
            &world.history.plumes,
            (
                h.n,
                COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0,
            ),
            world.history.t_end_myr,
        ),
        swells: world
            .history
            .mantle
            .as_ref()
            .map(|diag| swells(diag, &world.history.plumes)),
        level_upland_km2: level_upland_cells.map(|c| c as f64 * cell_km2),
        level_upland_retro_arc_km2: level_retro_arc_cells as f64 * cell_km2,
        plateau_km2: plateau_cells as f64 * cell_km2,
        plateau_top_median_m,
        headroom_km2: headroom_cells.map(|c| c as f64 * cell_km2),
        belt_heights: belts,
        grid: steps,
        seams: seams(side as usize, &edges),
        swap: swap_stats(&diffs),
        broad_bytes: dir_bytes(&world.dirs.world)? + dir_bytes(&world.dirs.broad)?,
        region_bytes,
    })
}

/// Km of trench front (`cell_km` per front cell) by regime and cause: rows are
/// shortening, neutral and extending, columns upper-plate velocity and
/// rollback. `None` when no margin was recorded (the kinematic rules).
fn regime_cause_km(margins: &[MarginRecord], cell_km: f64) -> Option<[[f64; 2]; 3]> {
    if margins.is_empty() {
        return None;
    }
    let mut km = [[0.0; 2]; 3];
    for m in margins {
        let row = usize::from(m.regime).saturating_sub(1).min(2);
        let col = match m.cause {
            Cause::UpperPlate => 0,
            Cause::Rollback => 1,
        };
        km[row][col] += cell_km;
    }
    Some(km)
}

/// Slab dip (degrees) and arc distance (km) 10th, 50th and 90th percentiles
/// over `margins`; `None` when none was recorded.
fn dip_arc(margins: &[MarginRecord]) -> Option<[f64; 6]> {
    if margins.is_empty() {
        return None;
    }
    let mut dip: Vec<f64> = margins.iter().map(|m| m.dip_deg).collect();
    let mut arc: Vec<f64> = margins.iter().map(|m| m.arc_km).collect();
    Some([
        quantile(&mut dip, 0.1),
        quantile(&mut dip, 0.5),
        quantile(&mut dip, 0.9),
        quantile(&mut arc, 0.1),
        quantile(&mut arc, 0.5),
        quantile(&mut arc, 0.9),
    ])
}

/// Total size of the files directly in `dir`.
fn dir_bytes(dir: &std::path::Path) -> std::io::Result<u64> {
    let mut bytes = 0;
    for entry in std::fs::read_dir(dir)? {
        let meta = entry?.metadata()?;
        if meta.is_file() {
            bytes += meta.len();
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::tectonics::history::OnsetPlate;

    /// Lambert hillshade from a north-west sun at 45 degrees, central
    /// differences with clamped edges.
    fn lambert(height: &[f32], w: usize, h: usize, mpc: f64) -> Vec<f32> {
        let at = |x: usize, z: usize| f64::from(height[z * w + x]);
        let mut out = Vec::with_capacity(w * h);
        for z in 0..h {
            let (zn, zs) = (z.saturating_sub(1), (z + 1).min(h - 1));
            for x in 0..w {
                let (xw, xe) = (x.saturating_sub(1), (x + 1).min(w - 1));
                let dx = (at(xe, z) - at(xw, z)) / ((xe - xw) as f64 * mpc);
                let dz = (at(x, zs) - at(x, zn)) / ((zs - zn) as f64 * mpc);
                let s = (0.5 * dx + 0.5 * dz + std::f64::consts::FRAC_1_SQRT_2)
                    / (dx * dx + dz * dz + 1.0).sqrt();
                out.push(s.max(0.0) as f32);
            }
        }
        out
    }

    /// Marks the rectangle `x0..x1` x `z0..z1` of a `w`-wide grid.
    fn rect(mask: &mut [bool], w: usize, (x0, x1): (usize, usize), (z0, z1): (usize, usize)) {
        for z in z0..z1 {
            for x in x0..x1 {
                mask[z * w + x] = true;
            }
        }
    }

    #[test]
    fn regime_cause_km_counts_front_cells_by_regime_and_cause() {
        let record = |regime, cause| MarginRecord {
            cell: 0,
            v_up: 0.0,
            v_sub: 0.0,
            v_roll: 0.0,
            v_trench: 0.0,
            dip_deg: 45.0,
            arc_km: 50.0,
            regime,
            cause,
            over: 0,
            down: 1,
        };
        assert_eq!(regime_cause_km(&[], 4.8), None);
        let margins = [
            record(1, Cause::UpperPlate),
            record(1, Cause::UpperPlate),
            record(2, Cause::Rollback),
            record(3, Cause::Rollback),
            record(3, Cause::UpperPlate),
        ];
        let km = regime_cause_km(&margins, 5.0).expect("margins recorded");
        assert_eq!(km, [[10.0, 0.0], [0.0, 5.0], [5.0, 5.0]]);
    }

    /// Regions are wrapped, sorted by area, and carry their source share, peak
    /// and depth band.
    #[test]
    fn swells_trace_each_region_to_its_source_and_layer() {
        let m = 8;
        let mut diag = MantleDiag {
            m,
            cell_km: 10.0,
            slab_m: vec![0.0; m * m],
            plume_m: vec![0.0; m * m],
            dominant_layer: vec![0; m * m],
        };
        // A plume swell across the seam: columns 7 and 0, rows 2-3 (4 cells).
        for (i, j) in [(7, 2), (0, 2), (7, 3), (0, 3)] {
            diag.plume_m[j * m + i] = 300.0;
            diag.slab_m[j * m + i] = 50.0;
            diag.dominant_layer[j * m + i] = 1;
        }
        diag.plume_m[2 * m] = 500.0;
        // A slab basin of 2 cells, dominated by the 410-660 km layer.
        for i in 3..5 {
            diag.slab_m[6 * m + i] = -400.0;
            diag.dominant_layer[6 * m + i] = 3;
        }
        // Under the threshold: not a region.
        diag.slab_m[5 * m + 5] = 99.0;
        let plume = |at: (f64, f64), plate_mm_yr: f64| PlumeRecord {
            at,
            born_myr: 10.0,
            flux_kg_s: 1000.0,
            plate_mm_yr,
            nominal_mm_yr: plate_mm_yr,
        };
        // 10 km cells are 2.08 coarse cells: coarse (0.5, 5.0) is solve cell (0, 2),
        // inside the plume swell; the second plume lies on no swell.
        let plumes = [plume((0.5, 5.0), 8.0), plume((20.0, 20.0), 50.0)];
        let report = swells(&diag, &plumes);
        assert_eq!(report.cell_km, 10.0);
        assert_eq!(report.lines.len(), 2);
        let (high, low) = (&report.lines[0], &report.lines[1]);
        assert_eq!(high.area_km2, 400.0);
        assert_eq!(high.peak_m, 550.0);
        assert!((high.plume_share - 1400.0 / 1600.0).abs() < 1e-9);
        assert_eq!((high.top_km, high.bottom_km), (100.0, 250.0));
        assert_eq!(high.plate_mm_yr, Some(8.0));
        // The basin holds no plume: it takes the nearest plume's plate.
        assert_eq!(report.lines[1].plate_mm_yr, Some(50.0));
        assert_eq!(low.area_km2, 200.0);
        assert_eq!(low.peak_m, -400.0);
        assert_eq!(low.plume_share, 0.0);
        assert_eq!((low.top_km, low.bottom_km), (410.0, 660.0));
    }

    /// A Gaussian bump of known sigma: the width at half height is its
    /// analytic full width at half maximum, within one cell, also when the bump
    /// straddles the wrap seam; a basin of the same shape measures the same.
    #[test]
    fn half_height_width_matches_the_analytic_gaussian_fwhm() {
        let (m, cell_km, sigma_cells) = (64, 10.0, 5.0_f64);
        let fwhm_km = 2.0 * sigma_cells * (2.0 * std::f64::consts::LN_2).sqrt() * cell_km;
        let bump = |cx: usize, cz: usize, sign: f32| {
            let mut diag = MantleDiag {
                m,
                cell_km,
                slab_m: vec![0.0; m * m],
                plume_m: vec![0.0; m * m],
                dominant_layer: vec![0; m * m],
            };
            for j in 0..m {
                for i in 0..m {
                    let dx = torus::wrap_offset(cx as f64, i as f64, m as f64);
                    let dz = torus::wrap_offset(cz as f64, j as f64, m as f64);
                    let r2 = dx * dx + dz * dz;
                    let v = 1000.0 * libm::exp(-r2 / (2.0 * sigma_cells * sigma_cells));
                    diag.slab_m[j * m + i] = sign * v as f32;
                }
            }
            swells(&diag, &[])
        };
        for (cx, cz, sign) in [
            (32, 32, 1.0),
            (0, 0, 1.0),
            (m - 1, 3, 1.0),
            (1, m - 1, -1.0),
        ] {
            let report = bump(cx, cz, sign);
            assert_eq!(report.lines.len(), 1);
            let line = &report.lines[0];
            assert!(
                (line.half_width_km - fwhm_km).abs() <= cell_km,
                "bump at ({cx}, {cz}): half-height width {:.1} km, analytic {fwhm_km:.1} km",
                line.half_width_km
            );
            // The whole region (down to 100 m, 4.29 sigma across) is wider than half height (2.36 sigma).
            let area_diameter = 2.0 * (line.area_km2 / std::f64::consts::PI).sqrt();
            assert!(area_diameter > 1.5 * line.half_width_km);
        }
    }

    #[test]
    fn stalled_plates_count_only_plates_that_own_cells() {
        let motion = |cells: usize, stalled: bool| PlateMotion {
            nominal_mm_yr: 30.0,
            realised_mm_yr: 0.0,
            wall_scale: 0.0,
            cells,
            stalled,
        };
        let all = [
            motion(10, true),
            motion(0, true),
            motion(5, false),
            motion(7, true),
        ];
        assert_eq!(stalled_plates(&all), (2, 3));
        assert_eq!(stalled_plates(&[]), (0, 0));
    }

    #[test]
    fn stalled_trench_shares_split_by_which_plate_is_stalled() {
        let motion = |stalled: bool| PlateMotion {
            nominal_mm_yr: 30.0,
            realised_mm_yr: 0.0,
            wall_scale: 0.0,
            cells: 10,
            stalled,
        };
        let plates = [motion(true), motion(false), motion(true)];
        let record = |over: u8, down: u8| MarginRecord {
            cell: 0,
            v_up: 0.0,
            v_sub: 0.0,
            v_roll: 0.0,
            v_trench: 0.0,
            dip_deg: 45.0,
            arc_km: 50.0,
            regime: 1,
            cause: Cause::Rollback,
            over,
            down,
        };
        // upper only, lower only, both, neither.
        let margins = [record(0, 1), record(1, 0), record(0, 2), record(1, 1)];
        assert_eq!(
            stalled_trench(&margins, &plates),
            Some([0.25, 0.25, 0.25, 0.25])
        );
        assert_eq!(stalled_trench(&[], &plates), None);
    }

    #[test]
    fn onsets_and_chains_are_summarised() {
        let onset = |blocking: usize, continental: usize| StallOnset {
            t_myr: 1.0,
            blocking_cells: blocking,
            continental_cells: continental,
            edge_cells: continental / 10,
            owned_cells: continental * 2,
            plate: OnsetPlate {
                rank: 0,
                centroid: None,
                velocity: (0.0, 0.0),
            },
            blocker: None,
            contact: None,
        };
        let summary = onset_summary(&[onset(0, 100), onset(2, 100), onset(30, 100), onset(4, 200)]);
        assert_eq!((summary.count, summary.welded), (4, 1));
        assert_eq!(summary.median_cells, 4.0);
        assert!((summary.small_share - 2.0 / 3.0).abs() < 1e-12);

        let plume = PlumeRecord {
            at: (10.0, 10.0),
            born_myr: 20.0,
            flux_kg_s: 1000.0,
            plate_mm_yr: 0.0,
            nominal_mm_yr: 0.0,
        };
        let volcano = |dx: f64, birth_myr: f64, plume: u16| Feature {
            id: 0,
            kind: FeatureKind::Hotspot,
            plate: 0,
            body: (0.0, 0.0),
            at: (10.0 + dx, 10.0),
            birth_myr,
            size_km: 20.0,
            plume,
        };
        // Older volcanoes lie farther along (ages at t_end 100: 10, 30, 50; the
        // fourth breaks the order), and one belongs to no listed plume.
        let features = [
            volcano(0.0, 90.0, 0),
            volcano(10.0, 70.0, 0),
            volcano(20.0, 50.0, 0),
            volcano(30.0, 85.0, 0),
            volcano(5.0, 60.0, 1),
        ];
        let chains = plume_chains(&features, &[plume], (200, 5.0), 100.0);
        assert_eq!(chains.len(), 1);
        let c = &chains[0];
        assert_eq!(c.volcanoes, 4);
        assert!((c.length_km - 150.0).abs() < 1e-9);
        assert_eq!(c.age_myr, (10.0, 50.0));
        // Pairs by distance 0, 50, 100, 150 km with ages 10, 30, 50, 15: the
        // fourth is younger than the second and third, so 2 of 6 pairs break.
        assert_eq!(c.ordered_share, Some(4.0 / 6.0));
        assert!(c.is_chain());
        assert!(!plume_chains(&features[..1], &[plume], (200, 5.0), 100.0)[0].is_chain());
    }

    #[test]
    fn the_plume_summary_spans_births_and_fluxes() {
        let plume = |born_myr: f64, flux_kg_s: f64| PlumeRecord {
            at: (0.0, 0.0),
            born_myr,
            flux_kg_s,
            plate_mm_yr: if born_myr > 20.0 { 5.0 } else { 40.0 },
            nominal_mm_yr: 40.0,
        };
        let none = plume_summary(&[], 0);
        assert_eq!(
            (none.count, none.born_myr, none.flux_kg_s),
            (0, (0.0, 0.0), (0.0, 0.0))
        );
        let some = plume_summary(
            &[plume(30.0, 600.0), plume(10.0, 900.0), plume(70.0, 400.0)],
            12,
        );
        assert_eq!(some.count, 3);
        assert_eq!(some.born_myr, (10.0, 70.0));
        assert_eq!(some.flux_kg_s, (400.0, 900.0));
        assert_eq!(some.hotspot_volcanoes, 12);
        assert_eq!(
            some.slow_plate, 2,
            "the 30 and 70 Myr plumes sit on slow plates"
        );
    }

    #[test]
    fn dip_arc_takes_percentiles_of_the_recorded_margins() {
        let record = |dip_deg: f64, arc_km: f64| MarginRecord {
            cell: 0,
            v_up: 0.0,
            v_sub: 0.0,
            v_roll: 0.0,
            v_trench: 0.0,
            dip_deg,
            arc_km,
            regime: 2,
            cause: Cause::Rollback,
            over: 0,
            down: 1,
        };
        assert_eq!(dip_arc(&[]), None);
        let margins: Vec<MarginRecord> = (1..=10)
            .map(|k| record(10.0 * f64::from(k), 5.0 * f64::from(k)))
            .collect();
        assert_eq!(dip_arc(&margins), Some([10.0, 50.0, 90.0, 5.0, 25.0, 45.0]));
    }

    #[test]
    fn level_cells_mark_flat_high_ground_and_clip_the_window_at_the_edge() {
        // 12 x 12 at 1000 m, with a 400 m step along x = 8 (cells 8 and up
        // stand at 1400 m) and a 100 m ripple on the left half.
        let n = 12;
        let mut height = vec![1000.0f32; n * n];
        for z in 0..n {
            for x in 0..n {
                if x >= 8 {
                    height[z * n + x] = 1400.0;
                } else if (x + z) % 2 == 0 {
                    height[z * n + x] += 100.0;
                }
            }
        }
        let level = level_cells(&height, n, 2, 300.0);
        // A window of 2 cells either side reaches the step from x = 6 to 9.
        for z in 0..n {
            for x in 0..n {
                let near_step = (6..10).contains(&x);
                assert_eq!(level[z * n + x], !near_step, "cell ({x}, {z})");
            }
        }
        // The window is clipped at the edge: a corner cell sees 3 x 3 cells.
        let flat = vec![500.0f32; n * n];
        assert!(level_cells(&flat, n, 6, 0.0).iter().all(|&l| l));
        let mut spike = flat.clone();
        spike[n * n - 1] = 900.0;
        let level = level_cells(&spike, n, 2, 300.0);
        assert!(!level[(n - 3) * n + (n - 3)], "inside the spike's window");
        assert!(level[0], "outside it, in the opposite corner");
    }

    #[test]
    fn four_separate_landmasses_are_four_continents_with_exact_areas() {
        // 50 km cells (2,000 blocks): 2,500 km2 each.
        let (w, h) = (40, 40);
        let mut land = vec![false; w * h];
        rect(&mut land, w, (1, 11), (1, 11)); // 10 x 10
        rect(&mut land, w, (15, 27), (2, 12)); // 12 x 10
        rect(&mut land, w, (5, 14), (20, 31)); // 9 x 11
        // A small continent: 4 x 5 cells, 50,000 km2, 10,000 blocks across.
        rect(&mut land, w, (30, 34), (20, 25));
        rect(&mut land, w, (30, 32), (30, 32)); // a 2 x 2 island, 10,000 km2
        let none = vec![false; w * h];
        let c = census(&CensusGrid {
            w,
            h,
            cell_blocks: 2000,
            land: &land,
            continental: &none,
            rifted: &none,
            volcanoes: &[],
        });
        assert_eq!(
            c.continents,
            vec![
                Landmass {
                    area_km2: 300_000.0,
                    across_blocks: 24_000
                },
                Landmass {
                    area_km2: 250_000.0,
                    across_blocks: 20_000
                },
                Landmass {
                    area_km2: 247_500.0,
                    across_blocks: 22_000
                },
                Landmass {
                    area_km2: 50_000.0,
                    across_blocks: 10_000
                },
            ]
        );
        assert_eq!(c.islands.total(), 1);
        assert_eq!(c.islands.other, 1);
    }

    #[test]
    fn census_labelled_names_each_continent_cell_by_its_sorted_index() {
        // The grid of the first test, 50 km cells: continents of 300,000
        // and 50,000 km2 and a 2 x 2 island.
        let (w, h) = (40, 40);
        let mut land = vec![false; w * h];
        rect(&mut land, w, (1, 11), (1, 11));
        rect(&mut land, w, (15, 27), (2, 12));
        rect(&mut land, w, (5, 14), (20, 31));
        rect(&mut land, w, (30, 34), (20, 25));
        rect(&mut land, w, (30, 32), (30, 32));
        let none = vec![false; w * h];
        let (c, label) = census_labelled(&CensusGrid {
            w,
            h,
            cell_blocks: 2000,
            land: &land,
            continental: &none,
            rifted: &none,
            volcanoes: &[],
        });
        assert_eq!(c.continents.len(), 4);
        assert_eq!(label[2 * w + 16], 0, "the 12 x 10 landmass is the largest");
        assert_eq!(label[22 * w + 31], 3, "the 4 x 5 landmass is the smallest");
        assert_eq!(label[30 * w + 30], u32::MAX, "the island");
        assert_eq!(label[0], u32::MAX, "sea");
    }

    #[test]
    fn one_island_of_each_type_is_classified_by_what_made_it() {
        // 1 km cells (40 blocks).
        let (w, h) = (20, 20);
        let mut land = vec![false; w * h];
        let mut continental = vec![false; w * h];
        let mut rifted = vec![false; w * h];
        rect(&mut land, w, (1, 3), (1, 3)); // arc volcano at (2, 2)
        rect(&mut land, w, (7, 9), (1, 3)); // hotspot volcano at (8, 2)
        rect(&mut land, w, (1, 3), (7, 9)); // sliver
        rect(&mut continental, w, (1, 3), (7, 9));
        rect(&mut rifted, w, (0, 4), (6, 10));
        rect(&mut land, w, (7, 10), (7, 9)); // shelf island
        rect(&mut continental, w, (6, 12), (6, 12));
        let volcanoes = [
            (2 * w + 2, FeatureKind::Arc),
            (2 * w + 8, FeatureKind::Hotspot),
            // A drowned volcano marks no island.
            (15 * w + 15, FeatureKind::Arc),
        ];
        let c = census(&CensusGrid {
            w,
            h,
            cell_blocks: 40,
            land: &land,
            continental: &continental,
            rifted: &rifted,
            volcanoes: &volcanoes,
        });
        assert!(c.continents.is_empty());
        assert_eq!(
            c.islands,
            IslandCounts {
                arc: 1,
                hotspot: 1,
                sliver: 1,
                shelf: 1,
                other: 0
            }
        );
    }

    #[test]
    fn hypsometry_shares_each_band() {
        let shares = hypsometry([-7000.0, -5000.0, -100.0, 0.0, 50.0, 4000.0, 250.0, 250.0]);
        let mut want = vec![0.0; 11];
        want[0] = 0.125;
        want[1] = 0.125;
        want[4] = 0.125;
        want[5] = 0.25;
        want[6] = 0.25;
        want[10] = 0.125;
        assert_eq!(shares, want);
    }

    #[test]
    fn a_long_ridge_is_a_range_and_a_round_massif_is_a_massif() {
        // 5 km cells (200 blocks).
        let (w, h) = (100, 40);
        let mut height = vec![0.0f32; w * h];
        let mut continent = vec![u32::MAX; w * h];
        let mut setting = vec![0u8; w * h];
        let mut raise = |x: (usize, usize), z: (usize, usize), k: u32, code: u8| {
            for z in z.0..z.1 {
                for x in x.0..x.1 {
                    height[z * w + x] = 1500.0;
                    continent[z * w + x] = k;
                    setting[z * w + x] = code;
                }
            }
        };
        raise((10, 70), (5, 11), 0, 1); // ridge: 60 x 6 cells, 300 km x 30 km
        raise((10, 24), (20, 34), 1, 2); // square: 14 x 14 cells, 70 km a side
        raise((80, 83), (5, 8), u32::MAX, 0); // bump: 3 x 3 cells, 225 km2
        let stats = ranges(
            &RangeGrid {
                w,
                h,
                cell_blocks: 200,
                height: &height,
                continent: &continent,
                setting: &setting,
            },
            1000.0,
        );
        assert_eq!(stats.ranges.len(), 1, "{stats:?}");
        assert!(
            (stats.ranges[0].length_km - 300.0).abs() < 1e-6,
            "{stats:?}"
        );
        assert_eq!(stats.ranges[0].continent, Some(0));
        assert_eq!(stats.massifs.len(), 1, "{stats:?}");
        assert_eq!(stats.massifs[0].continent, Some(1));
        let want = [9.0, 360.0, 196.0, 0.0, 0.0, 0.0, 0.0].map(|n| n / 565.0);
        for (got, want) in stats.by_setting.iter().zip(want) {
            assert!((got - want).abs() < 1e-12, "{stats:?}");
        }
    }

    /// Cores of `core` cells cut from one window of `2 core` cells a side,
    /// with `lift` metres added to region (1, 0).
    fn two_by_two(core: usize, lift: f32) -> Vec<Option<RegionEdges>> {
        let n = 2 * core;
        // Convex along x, a plane along z, all integers.
        let field = |x: usize, z: usize| (3 * x + 2 * z + x * x) as f32;
        (0..4)
            .map(|i| {
                let (rx, rz) = (i % 2, i / 2);
                let lifted = if (rx, rz) == (1, 0) { lift } else { 0.0 };
                let height: Vec<f32> = (0..core * core)
                    .map(|c| field(rx * core + c % core, rz * core + c / core) + lifted)
                    .collect();
                assert!(rx * core + core <= n);
                Some(RegionEdges::of(&height, core))
            })
            .collect()
    }

    #[test]
    fn the_seam_statistic_is_zero_on_one_window_and_positive_at_an_offset_edge() {
        let whole = seams(2, &two_by_two(16, 0.0));
        assert_eq!(
            whole,
            SeamStats {
                edges: 4,
                seams: 0,
                max_excess_m: 0.0,
                mean_excess_m: 0.0
            }
        );
        let offset = seams(2, &two_by_two(16, 40.0));
        assert_eq!(offset.edges, 4);
        // Region (1, 0) meets (0, 0) on its west and (1, 1) on its south.
        assert_eq!(offset.seams, 2, "{offset:?}");
        assert!(offset.max_excess_m > 30.0, "{offset:?}");
        assert!(offset.mean_excess_m > 0.0, "{offset:?}");
        let mut partial = two_by_two(16, 40.0);
        partial[1] = None;
        assert_eq!(seams(2, &partial).edges, 2);
    }

    /// A broad grid of 30 x 30 cells at 800 m, 10 m higher per cell east and
    /// 4 m per cell south, and a 40 x 40 region core at 400 m from broad cell
    /// (5, 5) on the same plane plus `extra` at each detail cell.
    fn plane_swap(extra: impl Fn(usize, usize) -> f32) -> SwapStats {
        let cells = 30;
        let plane = |gx: f64, gz: f64| 10.0 * gx + 4.0 * gz;
        let broad: Vec<f32> = (0..cells * cells)
            .map(|i| plane((i % cells) as f64, (i / cells) as f64) as f32)
            .collect();
        let (core, per, at) = (40, 2, (5, 5));
        let region: Vec<f32> = (0..core * core)
            .map(|i| {
                let (dx, dz) = (i % core, i / core);
                let centre = |a: usize, d: usize| a as f64 + (d as f64 + 0.5) / per as f64 - 0.5;
                plane(centre(at.0, dx), centre(at.1, dz)) as f32 + extra(dx, dz)
            })
            .collect();
        let area = SwapArea {
            region: &region,
            core,
            detail_metres: 400.0,
            at,
            per,
        };
        let grid = BroadGrid {
            height: &broad,
            cells,
            metres_per_cell: 800.0,
        };
        let diffs = swap_windows(&area, &grid, &lambert);
        assert_eq!(diffs.len(), 4, "two 8 km windows a side");
        swap_stats(&diffs)
    }

    /// Grid-step statistics of a 96 x 96 grid with a history boundary every 6
    /// cells on both axes, heights from `f(x, z)`.
    fn steps_of(f: impl Fn(usize, usize) -> f32) -> GridSteps {
        let n = 96;
        let height: Vec<f32> = (0..n * n).map(|i| f(i % n, i / n)).collect();
        let boundary: Vec<bool> = (0..n - 1).map(|k| k / 6 != (k + 1) / 6).collect();
        grid_steps(&height, n, &boundary, &boundary)
    }

    #[test]
    fn grid_steps_flag_steps_on_the_history_grid_and_pass_smooth_ground() {
        // (a) Terraces whose risers sit on the boundaries.
        let terraces = steps_of(|x, _| 100.0 + 50.0 * (x / 6) as f32);
        assert!(terraces.land_excess > 1.0, "{terraces:?}");
        assert!(terraces.land_axis > 0.9, "{terraces:?}");

        // (b) A smooth cone has no preferred direction and no steps. It runs
        // out to a flat plain at radius 45 rather than a cliff or the square
        // grid's corners: both put more cells at the diagonals.
        let cone = steps_of(|x, z| {
            let (dx, dz) = (x as f32 - 48.0, z as f32 - 48.0);
            1000.0 - 10.0 * (dx * dx + dz * dz).sqrt().min(45.0)
        });
        assert!(cone.land_excess.abs() < 0.1, "{cone:?}");
        assert!(cone.land_axis.abs() < 0.05, "{cone:?}");

        // (c) A coast running along the boundaries, against a round island.
        let staircase = steps_of(|x, z| if x / 6 + z / 6 < 8 { 50.0 } else { -50.0 });
        assert!(staircase.coast_excess > 1.0, "{staircase:?}");
        assert!(staircase.coast_axis > 0.5, "{staircase:?}");
        let island = steps_of(|x, z| {
            let (dx, dz) = (x as f32 - 48.0, z as f32 - 48.0);
            if (dx * dx + dz * dz).sqrt() <= 30.0 {
                50.0
            } else {
                -50.0
            }
        });
        assert!(island.coast_excess.abs() < 0.3, "{island:?}");
    }

    #[test]
    fn the_swap_statistic_reports_height_and_hillshade_differences_over_8_km_windows() {
        let same = plane_swap(|_, _| 0.0);
        assert_eq!(same.windows, 4);
        assert!(same.height_max_m < 1e-3, "{same:?}");
        assert!(same.shade_max < 1e-6, "{same:?}");
        assert!(same.within_tolerance());

        // Steep ripples of 1.6 km (0, 200, 0, -200 m) that average out over a
        // window change the mean shade (light falls off unevenly on the two
        // faces), not the mean height.
        let rippled = plane_swap(|dx, _| [0.0, 200.0, 0.0, -200.0][dx % 4]);
        assert!(rippled.height_max_m < 0.01, "{rippled:?}");
        assert!(rippled.shade_mean > 0.01, "{rippled:?}");

        // A lift of 60 m moves the mean height, not the shade.
        let lifted = plane_swap(|_, _| 60.0);
        assert!((lifted.height_mean_m - 60.0).abs() < 1e-3, "{lifted:?}");
        assert!(lifted.shade_max < 1e-6, "{lifted:?}");
        assert!(!lifted.within_tolerance());
    }
}
