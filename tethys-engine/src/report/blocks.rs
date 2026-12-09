//! Block-scale roughness (plan 02.8-02): what the game builds, measured in
//! windows of blocks over built regions. Measurement only: nothing here
//! changes a world.
//!
//! - **Regions.** `tethys report --world` builds every region of the world, or
//!   only those named by `--only`. Block windows need land regions, so the
//!   report measures over a fixed set of sample regions (`sample_regions`):
//!   for each setting, the region whose core holds the most land of that
//!   setting, then regions picked by a hash of the seed, all with at least
//!   half their core on land. The set depends only on the world.
//! - **Windows.** Up to `WINDOWS` windows of `WINDOW_BLOCKS` blocks a side are
//!   placed by a fixed hash of the seed and the try's index inside the built
//!   sample regions, aligned to the 16-block detail cells, and kept when at
//!   least `WINDOW_LAND_MIN` of their columns are land.
//! - **Heights.** Each column's surface y comes from `world_column`, the same
//!   column rule the game, the viewer's profile and the LOD tiles use, with
//!   the default column settings (5 m per block, sea surface at y 63). A
//!   column is land when the column rule makes it dry (height at or above 0
//!   m).
//! - **Settings.** A column's setting is `uplift::setting_of` on the orogeny
//!   type and age of the detail cell holding it (the region's own layers).

use std::collections::BTreeMap;

use super::uplift::{SETTINGS, setting_of};
use crate::column::{ColumnSettings, column_from_height};
use crate::hash::hash;
use crate::mapfile::{self, LayerData};
use crate::params::{DETAIL_CELL_BLOCKS, REGION_CORE_CELLS};
use crate::pipeline::EngineError;
use crate::world::sample::{BroadGrid, DetailSource, WorldLayout, block_height};
use crate::world::{World, WorldRegions};

/// Side of a measured window, blocks (6.8 km).
pub const WINDOW_BLOCKS: usize = 272;
/// Windows kept per world, at most (a proposal).
pub const WINDOWS: usize = 300;
/// Placement tries per world, at most.
pub const WINDOW_TRIES: u64 = 6000;
/// A window is kept when at least this share of its columns is land.
pub const WINDOW_LAND_MIN: f64 = 0.9;
/// Slopes are read between points this many blocks apart (one detail cell).
pub const SLOPE_BLOCKS: usize = 16;
/// Side of the relief tiles inside a window, blocks.
pub const RELIEF_BLOCKS: usize = 64;
/// Side of the square around each window whose relief is the relief cap's
/// block-scale case (10 km, DEC-P25-25: 300 blocks up per 400 across).
pub const CAP_BLOCKS: usize = 400;
/// The relief cap's block-scale bar, blocks up within `CAP_BLOCKS`.
pub const CAP_RISE_BLOCKS: i32 = 300;
/// Land at least this many blocks above the sea surface counts as high (3 km
/// at 5 m a block).
pub const HIGH_BLOCKS: i32 = 600;
/// Sample regions per world: one per setting, then hashed ones (a proposal).
pub const SAMPLE_REGIONS: usize = 8;
/// A sample region has at least this share of its core on land.
pub const SAMPLE_REGION_LAND_MIN: f64 = 0.5;

const SALT_WINDOW: u64 = 0x5442_4c4b; // "TBLK"
const SALT_REGION: u64 = 0x5442_5247; // "TBRG"

/// Settings as `SETTINGS` indices, plus one for "all land".
pub const ALL: usize = SETTINGS.len();

/// One region chosen for the block windows, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct SampleRegion {
    pub index: (u32, u32),
    /// Share of the region core's broad cells on land.
    pub land_share: f64,
    /// The `SETTINGS` index it was picked for, or `None` when picked by hash.
    pub for_setting: Option<usize>,
}

/// The sample regions of `world`: for each setting in `SETTINGS` order, the
/// region not yet chosen whose core holds the most broad land cells of that
/// setting (ties to the lower index, row-major), then regions ordered by a
/// hash of the seed and index, up to `count`; every one with at least
/// `SAMPLE_REGION_LAND_MIN` of its core on land. `setting` holds the
/// `SETTINGS` index of each playable broad cell and `land` its land flag,
/// both `n` x `n`.
pub fn sample_regions(
    world: &World,
    land: &[bool],
    setting: &[u8],
    n: usize,
    count: usize,
) -> Vec<SampleRegion> {
    let side = world.config.spec.geometry.regions_per_side() as usize;
    let per_region = n / side.max(1);
    let mut land_cells = vec![0usize; side * side];
    let mut by_setting = vec![[0usize; ALL]; side * side];
    for z in 0..n {
        let rz = (z / per_region).min(side - 1);
        for x in 0..n {
            let i = z * n + x;
            if !land[i] {
                continue;
            }
            let r = rz * side + (x / per_region).min(side - 1);
            land_cells[r] += 1;
            by_setting[r][usize::from(setting[i])] += 1;
        }
    }
    let core = (per_region * per_region) as f64;
    let eligible: Vec<usize> = (0..side * side)
        .filter(|&r| land_cells[r] as f64 >= SAMPLE_REGION_LAND_MIN * core)
        .collect();
    let mut chosen: Vec<SampleRegion> = Vec::new();
    let pick = |r: usize, for_setting: Option<usize>| SampleRegion {
        index: ((r % side) as u32, (r / side) as u32),
        land_share: land_cells[r] as f64 / core,
        for_setting,
    };
    for (s, _) in SETTINGS.iter().enumerate() {
        if chosen.len() >= count {
            break;
        }
        let best = eligible
            .iter()
            .copied()
            .filter(|&r| by_setting[r][s] > 0)
            .filter(|&r| !chosen.iter().any(|c| c.index == pick(r, None).index))
            .max_by(|&a, &b| by_setting[a][s].cmp(&by_setting[b][s]).then(b.cmp(&a)));
        if let Some(r) = best {
            chosen.push(pick(r, Some(s)));
        }
    }
    let seed = world.config.spec.seed;
    let mut rest: Vec<usize> = eligible
        .iter()
        .copied()
        .filter(|&r| !chosen.iter().any(|c| c.index == pick(r, None).index))
        .collect();
    rest.sort_by_key(|&r| (hash(seed, SALT_REGION, 0, 0, r as u64), r));
    for r in rest {
        if chosen.len() >= count {
            break;
        }
        chosen.push(pick(r, None));
    }
    chosen
}

/// The surface, land flag and setting of every column of a square of blocks.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockSquare {
    pub side: usize,
    /// Surface y, row-major.
    pub surface_y: Vec<i32>,
    pub land: Vec<bool>,
    /// `SETTINGS` index of the detail cell under each column.
    pub setting: Vec<u8>,
}

/// One kept window's numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowLine {
    pub region: (u32, u32),
    /// North-west block of the measured window.
    pub at: (i64, i64),
    /// The setting of most of its land columns.
    pub setting: usize,
    pub land_share: f64,
    /// Share of the slope samples rising at most 1 and at most 2 blocks per
    /// `SLOPE_BLOCKS`.
    pub gentle: [f64; 2],
    /// Median relief of its `RELIEF_BLOCKS` tiles, blocks.
    pub relief_tile_p50: f64,
    /// Relief over the window, blocks.
    pub relief: i32,
    /// Shares of adjacent-block steps of 0, 1, 2 and 3 or more blocks.
    pub steps: [f64; 4],
    pub steepest: i32,
    /// Relief over the `CAP_BLOCKS` square around it, blocks.
    pub cap_relief: i32,
    /// Share of land columns at least `HIGH_BLOCKS` above the sea surface.
    pub high_share: f64,
}

/// The block-scale numbers of one setting (or of all land).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettingBlocks {
    /// Land columns measured inside the kept windows.
    pub columns: usize,
    /// Slope samples, and how many rise at most 1 and at most 2 blocks per
    /// `SLOPE_BLOCKS`.
    pub slope_samples: usize,
    pub gentle: [usize; 2],
    /// Relief of each `RELIEF_BLOCKS` tile whose land is mostly this setting.
    pub relief_tiles: Vec<i32>,
    /// Relief of each window whose land is mostly this setting.
    pub window_relief: Vec<i32>,
    /// Adjacent-block steps of 0, 1, 2 and 3 or more blocks.
    pub steps: [usize; 4],
    /// Relief within each aligned 16 x 16 cell whose columns are all land and
    /// mostly this setting.
    pub cell_relief: Vec<i32>,
    pub steepest: i32,
    /// Relief of the `CAP_BLOCKS` square of each window mostly this setting.
    pub cap_relief: Vec<i32>,
    /// Land columns at least `HIGH_BLOCKS` above the sea surface.
    pub high: usize,
}

/// The block-scale report of a world.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockScale {
    pub regions: Vec<SampleRegion>,
    /// Sample regions found built in the cache.
    pub built: Vec<(u32, u32)>,
    pub tries: u64,
    pub windows: Vec<WindowLine>,
    /// By `SETTINGS` index, then all land last.
    pub settings: Vec<SettingBlocks>,
}

/// Index of the most common value of `counts`, the lower on a tie.
fn majority(counts: &[usize]) -> usize {
    (0..counts.len())
        .max_by(|&a, &b| counts[a].cmp(&counts[b]).then(b.cmp(&a)))
        .unwrap_or(0)
}

/// Max minus min of `surface_y` over land columns of the `side` x `side` tile
/// at `(x0, z0)` of a square; `None` when the tile holds no land.
fn tile_relief(sq: &BlockSquare, (x0, z0): (usize, usize), side: usize) -> Option<(i32, usize)> {
    let (mut lo, mut hi, mut land) = (i32::MAX, i32::MIN, 0usize);
    for z in z0..z0 + side {
        for x in x0..x0 + side {
            let i = z * sq.side + x;
            if sq.land[i] {
                lo = lo.min(sq.surface_y[i]);
                hi = hi.max(sq.surface_y[i]);
                land += 1;
            }
        }
    }
    (land > 0).then_some((hi - lo, land))
}

/// Measures the `inner`-block window centred in `sq` (the whole of `sq` is
/// the relief-cap square), adding to `acc` (by setting, all land last) and
/// returning the window's own line (region and position left at zero).
/// `sea_y` is the y of the sea surface block.
pub fn measure_window(
    sq: &BlockSquare,
    inner: usize,
    sea_y: i32,
    acc: &mut [SettingBlocks],
) -> WindowLine {
    let off = (sq.side - inner) / 2;
    let at = |x: usize, z: usize| (off + z) * sq.side + off + x;
    let mut counts = [0usize; ALL];
    let mut land = 0usize;
    let mut high = 0usize;
    for z in 0..inner {
        for x in 0..inner {
            let i = at(x, z);
            if sq.land[i] {
                land += 1;
                let s = usize::from(sq.setting[i]);
                counts[s] += 1;
                let is_high = sq.surface_y[i] - sea_y >= HIGH_BLOCKS;
                high += usize::from(is_high);
                for k in [s, ALL] {
                    acc[k].columns += 1;
                    acc[k].high += usize::from(is_high);
                }
            }
        }
    }
    let setting = majority(&counts);
    // Slopes between lattice points `SLOPE_BLOCKS` apart, along x and z.
    let (mut samples, mut gentle) = (0usize, [0usize; 2]);
    for z in (0..inner).step_by(SLOPE_BLOCKS) {
        for x in (0..inner).step_by(SLOPE_BLOCKS) {
            let i = at(x, z);
            if !sq.land[i] {
                continue;
            }
            let s = usize::from(sq.setting[i]);
            for (nx, nz) in [(x + SLOPE_BLOCKS, z), (x, z + SLOPE_BLOCKS)] {
                if nx >= inner || nz >= inner || !sq.land[at(nx, nz)] {
                    continue;
                }
                let rise = (sq.surface_y[at(nx, nz)] - sq.surface_y[i]).abs();
                samples += 1;
                gentle[0] += usize::from(rise <= 1);
                gentle[1] += usize::from(rise <= 2);
                for k in [s, ALL] {
                    acc[k].slope_samples += 1;
                    acc[k].gentle[0] += usize::from(rise <= 1);
                    acc[k].gentle[1] += usize::from(rise <= 2);
                }
            }
        }
    }
    // Adjacent steps.
    let (mut steps, mut steepest) = ([0usize; 4], 0i32);
    for z in 0..inner {
        for x in 0..inner {
            let i = at(x, z);
            if !sq.land[i] {
                continue;
            }
            let s = usize::from(sq.setting[i]);
            for (nx, nz) in [(x + 1, z), (x, z + 1)] {
                if nx >= inner || nz >= inner || !sq.land[at(nx, nz)] {
                    continue;
                }
                let step = (sq.surface_y[at(nx, nz)] - sq.surface_y[i]).abs();
                let bin = (step as usize).min(3);
                steps[bin] += 1;
                steepest = steepest.max(step);
                for k in [s, ALL] {
                    acc[k].steps[bin] += 1;
                    acc[k].steepest = acc[k].steepest.max(step);
                }
            }
        }
    }
    // Relief tiles, and 16 x 16 cells (the window is aligned to them).
    let tile_setting = |x0: usize, z0: usize, side: usize| {
        let mut c = [0usize; ALL];
        for z in z0..z0 + side {
            for x in x0..x0 + side {
                let i = at(x, z);
                if sq.land[i] {
                    c[usize::from(sq.setting[i])] += 1;
                }
            }
        }
        majority(&c)
    };
    let mut tiles = Vec::new();
    for z0 in (0..=inner - RELIEF_BLOCKS).step_by(RELIEF_BLOCKS) {
        for x0 in (0..=inner - RELIEF_BLOCKS).step_by(RELIEF_BLOCKS) {
            let Some((relief, land_cols)) = tile_relief(sq, (off + x0, off + z0), RELIEF_BLOCKS)
            else {
                continue;
            };
            if 2 * land_cols < RELIEF_BLOCKS * RELIEF_BLOCKS {
                continue;
            }
            tiles.push(relief);
            let s = tile_setting(x0, z0, RELIEF_BLOCKS);
            for k in [s, ALL] {
                acc[k].relief_tiles.push(relief);
            }
        }
    }
    let cell = DETAIL_CELL_BLOCKS as usize;
    for z0 in (0..=inner - cell).step_by(cell) {
        for x0 in (0..=inner - cell).step_by(cell) {
            let Some((relief, land_cols)) = tile_relief(sq, (off + x0, off + z0), cell) else {
                continue;
            };
            if land_cols < cell * cell {
                continue;
            }
            let s = tile_setting(x0, z0, cell);
            for k in [s, ALL] {
                acc[k].cell_relief.push(relief);
            }
        }
    }
    let relief = tile_relief(sq, (off, off), inner).map_or(0, |r| r.0);
    let cap_relief = tile_relief(sq, (0, 0), sq.side).map_or(0, |r| r.0);
    for k in [setting, ALL] {
        acc[k].window_relief.push(relief);
        acc[k].cap_relief.push(cap_relief);
    }
    tiles.sort_unstable();
    let share = |a: usize, b: usize| if b > 0 { a as f64 / b as f64 } else { 0.0 };
    let pairs: usize = steps.iter().sum();
    WindowLine {
        region: (0, 0),
        at: (0, 0),
        setting,
        land_share: share(land, inner * inner),
        gentle: [share(gentle[0], samples), share(gentle[1], samples)],
        relief_tile_p50: if tiles.is_empty() {
            0.0
        } else {
            f64::from(tiles[(tiles.len() - 1) / 2])
        },
        relief,
        steps: steps.map(|c| share(c, pairs)),
        steepest,
        cap_relief,
        high_share: share(high, land),
    }
}

/// The detail source and per-cell settings of the built sample regions.
pub struct BuiltRegions {
    heights: BTreeMap<(u32, u32), Vec<f32>>,
    settings: BTreeMap<(u32, u32), Vec<u8>>,
}

impl BuiltRegions {
    /// Reads the height, orogeny type and orogeny age layers of every region
    /// of `indices` present in `world`'s cache.
    pub fn read(world: &World, indices: &[(u32, u32)]) -> Result<BuiltRegions, EngineError> {
        let jobs = WorldRegions::new(world);
        let mut heights = BTreeMap::new();
        let mut settings = BTreeMap::new();
        for &index in indices {
            let path = jobs.path(index);
            if !path.exists() {
                continue;
            }
            let file = mapfile::read(&path)?;
            let layer = |name: &str| file.layers.iter().find(|l| l.name == name).map(|l| &l.data);
            let missing = |what: &str| EngineError::Stage {
                stage: "report",
                message: format!("{} has no {what} layer", path.display()),
            };
            let Some(LayerData::F32(height)) = layer("height") else {
                return Err(missing("f32 height"));
            };
            let Some(LayerData::U8(code)) = layer("orogeny_type") else {
                return Err(missing("u8 orogeny_type"));
            };
            let Some(LayerData::F32(age)) = layer("orogeny_age") else {
                return Err(missing("f32 orogeny_age"));
            };
            let setting = code
                .iter()
                .zip(age)
                .map(|(&c, &a)| setting_of(c, f64::from(a)) as u8)
                .collect();
            heights.insert(index, height.clone());
            settings.insert(index, setting);
        }
        Ok(BuiltRegions { heights, settings })
    }

    pub fn built(&self) -> Vec<(u32, u32)> {
        self.heights.keys().copied().collect()
    }

    /// Share of land among the columns every `step` blocks of the `side`-block
    /// square from block `(x0, z0)`.
    pub fn lattice_land(
        &self,
        world: &World,
        (x0, z0): (i64, i64),
        side: usize,
        step: usize,
    ) -> f64 {
        let layout = WorldLayout::new(&world.config.spec.geometry);
        let broad = BroadGrid::new(&layout, &world.broad.height, false);
        let src = DetailSource::with_grid(&layout, broad, &self.heights);
        let (mut land, mut all) = (0usize, 0usize);
        for z in (0..side).step_by(step) {
            for x in (0..side).step_by(step) {
                all += 1;
                land += usize::from(block_height(&src, (x0 + x as i64, z0 + z as i64)) >= 0.0);
            }
        }
        land as f64 / all.max(1) as f64
    }

    /// The block square of `side` blocks from block `(x0, z0)`, which must lie
    /// in region `index`'s core with its taps (one detail cell of margin).
    pub fn square(
        &self,
        world: &World,
        index: (u32, u32),
        (x0, z0): (i64, i64),
        side: usize,
    ) -> BlockSquare {
        let layout = WorldLayout::new(&world.config.spec.geometry);
        let broad = BroadGrid::new(&layout, &world.broad.height, false);
        let src = DetailSource::with_grid(&layout, broad, &self.heights);
        let settings = &self.settings[&index];
        let core = REGION_CORE_CELLS as i64;
        let column = ColumnSettings::default();
        let mut sq = BlockSquare {
            side,
            surface_y: Vec::with_capacity(side * side),
            land: Vec::with_capacity(side * side),
            setting: Vec::with_capacity(side * side),
        };
        for z in z0..z0 + side as i64 {
            for x in x0..x0 + side as i64 {
                let h = f64::from(block_height(&src, (x, z)));
                sq.surface_y.push(column_from_height(h, &column).surface_y);
                sq.land.push(h >= 0.0);
                let (cx, cz) = (
                    x.div_euclid(DETAIL_CELL_BLOCKS) - i64::from(index.0) * core,
                    z.div_euclid(DETAIL_CELL_BLOCKS) - i64::from(index.1) * core,
                );
                sq.setting.push(settings[(cz * core + cx) as usize]);
            }
        }
        sq
    }
}

/// The block-scale report of `world` over its built sample regions.
pub fn block_scale(world: &World, regions: Vec<SampleRegion>) -> Result<BlockScale, EngineError> {
    let indices: Vec<(u32, u32)> = regions.iter().map(|r| r.index).collect();
    let built = BuiltRegions::read(world, &indices)?;
    let order = built.built();
    let mut settings = vec![SettingBlocks::default(); ALL + 1];
    let mut windows = Vec::new();
    let mut tries = 0;
    let seed = world.config.spec.seed;
    let core_blocks = i64::from(REGION_CORE_CELLS) * DETAIL_CELL_BLOCKS;
    let cell = DETAIL_CELL_BLOCKS;
    let margin = (CAP_BLOCKS - WINDOW_BLOCKS) as i64 / 2;
    // Inner window origins, in cells of 16 blocks from the region's corner:
    // the cap square and its taps stay inside the core.
    let lo = (margin + 2 * cell - 1) / cell;
    let hi = (core_blocks - cell - margin - WINDOW_BLOCKS as i64) / cell;
    let sea_y = ColumnSettings::default().sea_level_y - 1;
    while !order.is_empty() && windows.len() < WINDOWS && tries < WINDOW_TRIES {
        let h = hash(seed, SALT_WINDOW, 0, 0, tries);
        tries += 1;
        let index = order[(h % order.len() as u64) as usize];
        let span = (hi - lo + 1) as u64;
        let (cx, cz) = (
            lo + ((h >> 16) % span) as i64,
            lo + ((h >> 40) % span) as i64,
        );
        let corner = (
            i64::from(index.0) * core_blocks,
            i64::from(index.1) * core_blocks,
        );
        let inner = (corner.0 + cx * cell, corner.1 + cz * cell);
        // A cheap first look on the slope lattice, then the whole square.
        if built.lattice_land(world, inner, WINDOW_BLOCKS, SLOPE_BLOCKS) < WINDOW_LAND_MIN - 0.05 {
            continue;
        }
        let sq = built.square(
            world,
            index,
            (inner.0 - margin, inner.1 - margin),
            CAP_BLOCKS,
        );
        let off = margin as usize;
        let land = (off..off + WINDOW_BLOCKS)
            .map(|z| {
                sq.land[z * CAP_BLOCKS + off..][..WINDOW_BLOCKS]
                    .iter()
                    .filter(|&&l| l)
                    .count()
            })
            .sum::<usize>() as f64
            / (WINDOW_BLOCKS * WINDOW_BLOCKS) as f64;
        if land < WINDOW_LAND_MIN {
            continue;
        }
        let mut line = measure_window(&sq, WINDOW_BLOCKS, sea_y, &mut settings);
        line.region = index;
        line.at = inner;
        windows.push(line);
    }
    Ok(BlockScale {
        regions,
        built: order,
        tries,
        windows,
        settings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of `side` land columns of one setting with surface `f(x, z)`.
    fn square(side: usize, f: impl Fn(usize, usize) -> i32) -> BlockSquare {
        let mut sq = BlockSquare {
            side,
            surface_y: Vec::new(),
            land: vec![true; side * side],
            setting: vec![4; side * side],
        };
        for z in 0..side {
            for x in 0..side {
                sq.surface_y.push(f(x, z));
            }
        }
        sq
    }

    #[test]
    fn a_plane_rising_one_block_per_16_is_all_gentle_with_known_steps() {
        let sq = square(CAP_BLOCKS, |x, _| 100 + (x / 16) as i32);
        let mut acc = vec![SettingBlocks::default(); ALL + 1];
        let line = measure_window(&sq, WINDOW_BLOCKS, 63, &mut acc);
        assert_eq!(line.gentle, [1.0, 1.0]);
        let all = &acc[ALL];
        assert_eq!(all.gentle[0], all.slope_samples);
        // Along x, one step of 1 in every 16 adjacent pairs; along z none.
        // The window starts at block 64 of the square, a multiple of 16.
        let (along_x, along_z) = (
            WINDOW_BLOCKS * (WINDOW_BLOCKS - 1),
            WINDOW_BLOCKS * (WINDOW_BLOCKS - 1),
        );
        let ones = WINDOW_BLOCKS * ((WINDOW_BLOCKS - 1) / 16);
        assert_eq!(all.steps, [along_x - ones + along_z, ones, 0, 0]);
        assert_eq!(all.steepest, 1);
        assert_eq!(line.steepest, 1);
        // 272 blocks span 17 steps of 16, so the window rises 16 blocks; the
        // 400-block square 24.
        assert_eq!(line.relief, 16);
        assert_eq!(line.cap_relief, 24);
        assert_eq!(acc[4].columns, WINDOW_BLOCKS * WINDOW_BLOCKS);
        assert!(
            acc[4].cell_relief.iter().all(|&r| r == 0),
            "aligned cells are flat"
        );
        assert_eq!(line.high_share, 0.0);
    }

    #[test]
    fn a_three_block_step_is_the_steepest() {
        let sq = square(
            CAP_BLOCKS,
            |x, z| {
                if x >= 200 && z >= 180 { 103 } else { 100 }
            },
        );
        let mut acc = vec![SettingBlocks::default(); ALL + 1];
        let line = measure_window(&sq, WINDOW_BLOCKS, 63, &mut acc);
        assert_eq!(line.steepest, 3);
        assert_eq!(acc[ALL].steepest, 3);
        assert!(acc[ALL].steps[3] > 0 && acc[ALL].steps[1] == 0 && acc[ALL].steps[2] == 0);
        assert!(line.gentle[0] < 1.0);
    }

    #[test]
    fn high_land_and_settings_are_counted_per_column() {
        let mut sq = square(CAP_BLOCKS, |_, _| 63 + 700);
        for z in 0..CAP_BLOCKS {
            for x in 0..CAP_BLOCKS / 2 {
                sq.setting[z * CAP_BLOCKS + x] = 0;
                sq.surface_y[z * CAP_BLOCKS + x] = 63 + 10;
            }
        }
        let mut acc = vec![SettingBlocks::default(); ALL + 1];
        let line = measure_window(&sq, WINDOW_BLOCKS, 63, &mut acc);
        assert_eq!(acc[0].high, 0);
        assert_eq!(acc[4].high, acc[4].columns);
        assert!((line.high_share - 0.5).abs() < 1e-12);
        assert_eq!(acc[ALL].columns, acc[0].columns + acc[4].columns);
    }

    #[test]
    fn sea_columns_are_left_out() {
        let mut sq = square(CAP_BLOCKS, |x, _| 100 + x as i32);
        for v in &mut sq.land[..CAP_BLOCKS * CAP_BLOCKS / 2] {
            *v = false;
        }
        let mut acc = vec![SettingBlocks::default(); ALL + 1];
        let line = measure_window(&sq, WINDOW_BLOCKS, 63, &mut acc);
        assert!((line.land_share - 0.5).abs() < 0.01, "{}", line.land_share);
        // Rows 64-199 of the square are sea, 200-335 land.
        assert_eq!(acc[ALL].columns, WINDOW_BLOCKS * WINDOW_BLOCKS / 2);
    }
}
