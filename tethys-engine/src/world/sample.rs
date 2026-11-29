//! The finite world's heights and the one column rule that chunk fill, block
//! queries and the viewer's profile all share.
//!
//! [`WorldLayout`] gives the grids of one world, [`BroadHeights`] and
//! [`BroadGrid`] hold the broad pass, and [`DetailSource`] is the height drawn
//! at every detail cell: the region core where that region is loaded, the broad
//! pass elsewhere. [`world_column`] turns one playable block into its column
//! through the bilinear height of [`DetailSource::height_at`] and
//! [`column_from_height`], so the game and the viewer cannot disagree.

use std::collections::BTreeMap;

use crate::column::{Column, ColumnSettings, column_from_height, ocean_column};
use crate::params::{DETAIL_CELL_BLOCKS, REGION_CORE_CELLS, WORLD_METRES_PER_BLOCK, WorldGeometry};
use crate::pipeline::BROAD_APRON_CELLS;

/// Largest side of the overview texture, below any GPU's limit.
pub const OVERVIEW_MAX_SIDE: u32 = 2048;
/// Broad cells along a broad chunk's side (fewer where the GPU limit is lower).
pub const CHUNK_CELLS: u32 = 1024;

/// The three draw levels, coarsest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Overview,
    Broad,
    Region,
}

/// The grids of one world, in cells along the playable square's side.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldLayout {
    /// Detail cells (400 m) along the playable side.
    pub detail_cells: u32,
    /// Broad cells along the playable side.
    pub broad_cells: u32,
    /// Broad cells of apron beyond the playable edge on every side.
    pub broad_apron: u32,
    /// Detail cells per broad cell.
    pub per: u32,
    pub regions_per_side: u32,
    pub detail_metres: f64,
    pub broad_metres: f64,
}

impl WorldLayout {
    pub fn new(geometry: &WorldGeometry) -> WorldLayout {
        let blocks = |cells: i64| cells as f64 * WORLD_METRES_PER_BLOCK;
        WorldLayout {
            detail_cells: (geometry.playable_blocks / DETAIL_CELL_BLOCKS) as u32,
            broad_cells: geometry.broad_cells() as u32,
            broad_apron: BROAD_APRON_CELLS as u32,
            per: (geometry.broad_cell_blocks / DETAIL_CELL_BLOCKS) as u32,
            regions_per_side: geometry.regions_per_side(),
            detail_metres: blocks(DETAIL_CELL_BLOCKS),
            broad_metres: blocks(geometry.broad_cell_blocks),
        }
    }

    /// Broad cells along the stored broad grid's side, apron included.
    pub fn broad_grid_cells(&self) -> u32 {
        self.broad_cells + 2 * self.broad_apron
    }

    /// Broad cells averaged into one overview pixel along each axis.
    pub fn overview_factor(&self, max_side: u32) -> u32 {
        self.broad_cells.div_ceil(OVERVIEW_MAX_SIDE.min(max_side))
    }

    /// Side of the overview texture.
    pub fn overview_side(&self, max_side: u32) -> u32 {
        self.broad_cells.div_ceil(self.overview_factor(max_side))
    }

    /// Broad cells along a chunk's side, leaving room for its apron.
    pub fn chunk_cells(&self, max_side: u32) -> u32 {
        CHUNK_CELLS.min(max_side.saturating_sub(2)).max(1)
    }

    pub fn chunks_per_side(&self, max_side: u32) -> u32 {
        self.broad_cells.div_ceil(self.chunk_cells(max_side))
    }

    /// Chunk `c`'s playable broad cells as (x0, z0, w, h).
    pub fn chunk_rect(&self, (cx, cz): (u32, u32), max_side: u32) -> (u32, u32, u32, u32) {
        let n = self.chunk_cells(max_side);
        let (x0, z0) = (cx * n, cz * n);
        (
            x0,
            z0,
            n.min(self.broad_cells - x0),
            n.min(self.broad_cells - z0),
        )
    }

    /// The largest side of each kind of texture: overview, chunk and region,
    /// aprons included.
    pub fn texture_sides(&self, max_side: u32) -> [u32; 3] {
        [
            self.overview_side(max_side),
            self.chunk_cells(max_side) + 2,
            REGION_CORE_CELLS + 2,
        ]
    }

    /// The level to draw when a detail cell covers `ppc` screen pixels: region
    /// detail once a broad cell covers a pixel, broad chunks once an overview
    /// pixel does, the overview below that.
    pub fn level(&self, ppc: f32, max_side: u32) -> Level {
        let broad_px = ppc * self.per as f32;
        if broad_px >= 1.0 {
            Level::Region
        } else if broad_px * self.overview_factor(max_side) as f32 >= 1.0 {
            Level::Broad
        } else {
            Level::Overview
        }
    }
}

/// The broad pass's height over the whole broad grid, apron included.
#[derive(Debug, Clone, PartialEq)]
pub struct BroadHeights {
    /// Cells along the grid's side.
    pub cells: u32,
    pub apron: u32,
    pub per: u32,
    pub metres: f64,
    /// Row-major heights in metres.
    pub height: Vec<f32>,
}

impl BroadHeights {
    /// # Panics
    ///
    /// If `height` does not cover `layout`'s broad grid.
    pub fn new(layout: &WorldLayout, height: Vec<f32>) -> BroadHeights {
        let cells = layout.broad_grid_cells();
        assert_eq!(height.len(), (cells as usize).pow(2), "broad heights");
        BroadHeights {
            cells,
            apron: layout.broad_apron,
            per: layout.per,
            metres: layout.broad_metres,
            height,
        }
    }

    /// The heights as a broad grid, sampled bilinearly.
    pub fn as_grid(&self) -> BroadGrid<'_> {
        BroadGrid {
            cells: self.cells,
            apron: self.apron,
            per: self.per,
            values: &self.height,
            nearest: false,
        }
    }

    /// Height of grid cell (`gx`, `gz`), clamped to the grid.
    pub fn grid(&self, gx: i64, gz: i64) -> f32 {
        self.as_grid().grid(gx, gz)
    }

    /// The broad height at the centre of world detail cell (`dx`, `dz`),
    /// bilinear between the broad cell centres around it.
    pub fn detail(&self, dx: i64, dz: i64) -> f32 {
        self.as_grid().detail(dx, dz)
    }
}

/// One broad layer over the whole broad grid, apron included, borrowed.
#[derive(Debug, Clone, Copy)]
pub struct BroadGrid<'a> {
    /// Cells along the grid's side.
    pub cells: u32,
    pub apron: u32,
    pub per: u32,
    /// Row-major values.
    pub values: &'a [f32],
    /// Detail cells take the broad cell they lie in (code layers) rather
    /// than a blend of the cells around them.
    pub nearest: bool,
}

impl<'a> BroadGrid<'a> {
    /// # Panics
    ///
    /// If `values` does not cover `layout`'s broad grid.
    pub fn new(layout: &WorldLayout, values: &'a [f32], nearest: bool) -> BroadGrid<'a> {
        let cells = layout.broad_grid_cells();
        assert_eq!(values.len(), (cells as usize).pow(2), "broad grid");
        BroadGrid {
            cells,
            apron: layout.broad_apron,
            per: layout.per,
            values,
            nearest,
        }
    }

    /// Value of grid cell (`gx`, `gz`), clamped to the grid.
    pub fn grid(&self, gx: i64, gz: i64) -> f32 {
        let last = i64::from(self.cells) - 1;
        let (x, z) = (gx.clamp(0, last) as usize, gz.clamp(0, last) as usize);
        self.values[z * self.cells as usize + x]
    }

    /// The value at the centre of world detail cell (`dx`, `dz`): the broad
    /// cell holding it when nearest, else bilinear between the broad cell
    /// centres around it.
    pub fn detail(&self, dx: i64, dz: i64) -> f32 {
        let per = i64::from(self.per);
        let apron = i64::from(self.apron);
        if self.nearest {
            return self.grid(apron + dx.div_euclid(per), apron + dz.div_euclid(per));
        }
        let (per, apron) = (per as f64, apron as f64);
        let at = |d: i64| apron + (d as f64 + 0.5) / per - 0.5;
        let (u, v) = (at(dx), at(dz));
        let (x0, z0) = (u.floor(), v.floor());
        let (fx, fz) = (u - x0, v - z0);
        let (x0, z0) = (x0 as i64, z0 as i64);
        let h = |x: i64, z: i64| f64::from(self.grid(x, z));
        let north = h(x0, z0) * (1.0 - fx) + h(x0 + 1, z0) * fx;
        let south = h(x0, z0 + 1) * (1.0 - fx) + h(x0 + 1, z0 + 1) * fx;
        (north * (1.0 - fz) + south * fz) as f32
    }

    /// The playable square's values, row-major.
    pub fn playable(&self, layout: &WorldLayout) -> Vec<f32> {
        let (a, n) = (layout.broad_apron as usize, layout.broad_cells as usize);
        let cells = self.cells as usize;
        (a..a + n)
            .flat_map(|z| {
                self.values[z * cells + a..z * cells + a + n]
                    .iter()
                    .copied()
            })
            .collect()
    }
}

/// The height the viewer draws at every detail cell: the region core where
/// that region is loaded, the broad pass elsewhere. `R` is how a region holds
/// its core heights, row-major (a `Vec`, or shared slices in the game).
pub struct DetailSource<'a, R = Vec<f32>> {
    layout: &'a WorldLayout,
    broad: BroadGrid<'a>,
    regions: &'a BTreeMap<(u32, u32), R>,
}

impl<'a, R: AsRef<[f32]>> DetailSource<'a, R> {
    /// `regions` maps a region index to its core heights, row-major.
    pub fn new(
        layout: &'a WorldLayout,
        broad: &'a BroadHeights,
        regions: &'a BTreeMap<(u32, u32), R>,
    ) -> DetailSource<'a, R> {
        DetailSource::with_grid(layout, broad.as_grid(), regions)
    }

    /// As [`DetailSource::new`], over a broad grid borrowed from elsewhere.
    pub fn with_grid(
        layout: &'a WorldLayout,
        broad: BroadGrid<'a>,
        regions: &'a BTreeMap<(u32, u32), R>,
    ) -> DetailSource<'a, R> {
        DetailSource {
            layout,
            broad,
            regions,
        }
    }

    pub fn layout(&self) -> &WorldLayout {
        self.layout
    }

    /// The height of world detail cell (`dx`, `dz`) and the region it came
    /// from, or `None` where the broad pass served it.
    pub fn cell(&self, dx: i64, dz: i64) -> (f32, Option<(u32, u32)>) {
        let n = i64::from(self.layout.detail_cells);
        if (0..n).contains(&dx) && (0..n).contains(&dz) {
            let core = i64::from(REGION_CORE_CELLS);
            let index = ((dx / core) as u32, (dz / core) as u32);
            if let Some(heights) = self.regions.get(&index) {
                let (x, z) = ((dx % core) as usize, (dz % core) as usize);
                return (heights.as_ref()[z * core as usize + x], Some(index));
            }
        }
        (self.broad.detail(dx, dz), None)
    }

    /// The `w` x `h` detail cells from (`x0`, `z0`), row-major.
    pub fn window(&self, (x0, z0): (i64, i64), (w, h): (usize, usize)) -> Vec<f32> {
        let mut out = Vec::with_capacity(w * h);
        for z in 0..h as i64 {
            for x in 0..w as i64 {
                out.push(self.cell(x0 + x, z0 + z).0);
            }
        }
        out
    }

    /// The height at detail-cell-centre coordinate (`x`, `z`), bilinear
    /// between the four cells around it.
    pub fn height_at(&self, x: f64, z: f64) -> f32 {
        let (x0, z0) = (x.floor(), z.floor());
        let (fx, fz) = (x - x0, z - z0);
        let (x0, z0) = (x0 as i64, z0 as i64);
        let h = |x: i64, z: i64| f64::from(self.cell(x, z).0);
        let north = h(x0, z0) * (1.0 - fx) + h(x0 + 1, z0) * fx;
        let south = h(x0, z0 + 1) * (1.0 - fx) + h(x0 + 1, z0 + 1) * fx;
        (north * (1.0 - fz) + south * fz) as f32
    }
}

/// Detail-cell-centre coordinate of a block's centre along one axis.
fn centre(v: i64) -> f64 {
    (v as f64 + 0.5) / DETAIL_CELL_BLOCKS as f64 - 0.5
}

/// The height of playable block (`x`, `z`): [`DetailSource::height_at`] at the
/// block's centre.
pub fn block_height<R: AsRef<[f32]>>(src: &DetailSource<'_, R>, (x, z): (i64, i64)) -> f32 {
    src.height_at(centre(x), centre(z))
}

/// The column of playable block (`x`, `z`): open ocean outside the playable
/// square, else the column rule over [`block_height`].
pub fn world_column<R: AsRef<[f32]>>(
    src: &DetailSource<'_, R>,
    (x, z): (i64, i64),
    s: &ColumnSettings,
) -> Column {
    let playable = i64::from(src.layout.detail_cells) * DETAIL_CELL_BLOCKS;
    if !(0..playable).contains(&x) || !(0..playable).contains(&z) {
        return ocean_column(s);
    }
    column_from_height(f64::from(block_height(src, (x, z))), s)
}

/// The inclusive detail-cell range [`block_height`] reads for blocks `lo..=hi`
/// along one axis: from the cell below the first block's centre to the cell
/// above the last one's.
pub fn tap_cells(lo: i64, hi: i64) -> (i64, i64) {
    // floor(centre(v)) in integers: (2v + 1 - B) / 2B, rounded down.
    let below = |v: i64| (2 * v + 1 - DETAIL_CELL_BLOCKS).div_euclid(2 * DETAIL_CELL_BLOCKS);
    (below(lo), below(hi) + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldMapParams;

    fn layout() -> WorldLayout {
        let geometry = WorldMapParams {
            world_width_blocks: 100_000,
            ..WorldMapParams::default()
        }
        .geometry()
        .expect("a supported width");
        WorldLayout::new(&geometry)
    }

    fn sea(layout: &WorldLayout) -> BroadHeights {
        let cells = layout.broad_grid_cells() as usize;
        BroadHeights::new(layout, vec![-3000.0; cells * cells])
    }

    #[test]
    fn outside_the_playable_square_is_open_ocean() {
        let (layout, s) = (layout(), ColumnSettings::default());
        // Dry land everywhere: only the edge rule can make these ocean.
        let cells = layout.broad_grid_cells() as usize;
        let land = BroadHeights::new(&layout, vec![900.0; cells * cells]);
        let regions: BTreeMap<(u32, u32), Vec<f32>> = BTreeMap::new();
        let src = DetailSource::new(&layout, &land, &regions);
        let playable = i64::from(layout.detail_cells) * DETAIL_CELL_BLOCKS;
        for (x, z) in [(-1, 5), (playable, 5), (5, -1), (5, playable)] {
            assert_eq!(world_column(&src, (x, z), &s), ocean_column(&s), "{x},{z}");
        }
        assert_ne!(world_column(&src, (0, 0), &s), ocean_column(&s));
        assert_ne!(
            world_column(&src, (playable - 1, playable - 1), &s),
            ocean_column(&s)
        );
    }

    #[test]
    fn one_chunk_reads_three_detail_cells_an_axis() {
        for chunk in [-3_i64, -1, 0, 1, 6143] {
            let (lo, hi) = tap_cells(chunk * 16, chunk * 16 + 15);
            assert_eq!(hi - lo + 1, 3, "chunk {chunk}");
        }
        assert_eq!(tap_cells(0, 15), (-1, 1));
        // A block at a cell centre reads that cell and the next.
        assert_eq!(tap_cells(8, 8), (0, 1));
    }

    #[test]
    fn tap_cells_are_the_cells_block_height_reads() {
        for v in (-40..80_i64).chain([6000, 98_303]) {
            let below = centre(v).floor() as i64;
            assert_eq!(tap_cells(v, v), (below, below + 1), "block {v}");
        }
    }

    #[test]
    fn with_grid_and_new_give_the_same_heights() {
        let (layout, broad) = (layout(), sea(&layout()));
        let mut regions = BTreeMap::new();
        regions.insert((1, 1), vec![250.0_f32; (REGION_CORE_CELLS as usize).pow(2)]);
        let a = DetailSource::new(&layout, &broad, &regions);
        let b = DetailSource::with_grid(&layout, broad.as_grid(), &regions);
        for (x, z) in [(1.0, 1.0), (767.5, 800.25), (768.0, 768.0), (-1.5, 4.0)] {
            assert_eq!(a.height_at(x, z), b.height_at(x, z), "{x},{z}");
        }
        assert_eq!(a.height_at(900.0, 900.0), 250.0);
    }
}
