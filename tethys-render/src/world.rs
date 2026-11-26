//! The finite world as the viewer draws it: a level-of-detail map over the
//! broad pass and the region files of one world.
//!
//! Three draw levels, picked by how many screen pixels a detail cell covers:
//! - the overview, one texture of the whole playable world downsampled from
//!   the broad pass;
//! - broad chunks of up to [`CHUNK_CELLS`] broad cells a side, at the broad
//!   cell, which also serve every region that has no detail (yet, or ever);
//! - region tiles, one per built region core, at the detail cell.
//!
//! Chunk and region tiles carry a one-cell apron taken from their neighbours
//! (a neighbour region where it is built, the broad pass where it is not), so
//! hillshade and texture filtering see across tile edges and tiles meet
//! without a line. Every tile of one world shares one colour range, taken
//! from the broad pass, so colours agree across tiles and levels.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tethys_engine::determinism::hash_tree;
use tethys_engine::mapfile::{self, LayerData, MapFile};
use tethys_engine::params::{
    DETAIL_CELL_BLOCKS, REGION_CORE_CELLS, WORLD_METRES_PER_BLOCK, WorldGeometry,
};
use tethys_engine::pipeline::{BROAD_APRON_CELLS, EngineError, WorldDirs, WorldSpec};
use tethys_engine::stages::broad::{
    BAND_WIDTHS_SIDECAR, BROAD_STAGE, BroadFiles, OLDEST_WIDTHS_SIDECAR,
};
use tethys_engine::stages::region::{REGION_LAYERS, region_key_of};
use tethys_engine::world::World;
use tethys_engine::world::cut::CROP_SIDECAR;

use crate::{RenderError, RenderOpts, Resolved, Rgba, hillshade, render_layer, resolve};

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

    /// Height of grid cell (`gx`, `gz`), clamped to the grid.
    pub fn grid(&self, gx: i64, gz: i64) -> f32 {
        let last = i64::from(self.cells) - 1;
        let (x, z) = (gx.clamp(0, last) as usize, gz.clamp(0, last) as usize);
        self.height[z * self.cells as usize + x]
    }

    /// The broad height at the centre of world detail cell (`dx`, `dz`),
    /// bilinear between the broad cell centres around it.
    pub fn detail(&self, dx: i64, dz: i64) -> f32 {
        let per = f64::from(self.per);
        let apron = f64::from(self.apron);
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
}

/// The height the viewer draws at every detail cell: the region core where
/// that region is loaded, the broad pass elsewhere.
pub struct DetailSource<'a> {
    layout: &'a WorldLayout,
    broad: &'a BroadHeights,
    regions: &'a BTreeMap<(u32, u32), Vec<f32>>,
}

impl<'a> DetailSource<'a> {
    /// `regions` maps a region index to its core heights, row-major.
    pub fn new(
        layout: &'a WorldLayout,
        broad: &'a BroadHeights,
        regions: &'a BTreeMap<(u32, u32), Vec<f32>>,
    ) -> DetailSource<'a> {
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
                return (heights[z * core as usize + x], Some(index));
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

/// The colour range every tile of the world uses: the default for a height
/// layer over the playable broad pass, or the caller's options.
pub fn resolve_world(
    layout: &WorldLayout,
    broad: &BroadHeights,
    opts: &RenderOpts,
) -> Result<Resolved, RenderError> {
    let (a, n) = (layout.broad_apron as usize, layout.broad_cells as usize);
    let cells = broad.cells as usize;
    let playable: Vec<f32> = (a..a + n)
        .flat_map(|z| {
            broad.height[z * cells + a..z * cells + a + n]
                .iter()
                .copied()
        })
        .collect();
    resolve(&REGION_LAYERS[0], &LayerData::F32(playable), opts)
}

/// Colours `heights` (`w` x `h`) with `r`, hillshaded at `metres` per cell
/// when `r` asks for it.
fn shade_colour(heights: Vec<f32>, w: u32, h: u32, metres: f64, r: &Resolved) -> Rgba {
    let shade = r.hillshade.then(|| hillshade(&heights, w, h, metres));
    render_layer(&LayerData::F32(heights), w, h, r, shade.as_deref())
}

/// The `w` x `h` detail cells from `x0` with a one-cell apron on every side:
/// a (w + 2) x (h + 2) image.
pub fn detail_tile(
    src: &DetailSource,
    (x0, z0): (i64, i64),
    (w, h): (usize, usize),
    r: &Resolved,
) -> Rgba {
    let heights = src.window((x0 - 1, z0 - 1), (w + 2, h + 2));
    shade_colour(
        heights,
        w as u32 + 2,
        h as u32 + 2,
        src.layout.detail_metres,
        r,
    )
}

/// Region `index`'s core with its apron.
pub fn region_tile(src: &DetailSource, index: (u32, u32), r: &Resolved) -> Rgba {
    let core = i64::from(REGION_CORE_CELLS);
    let n = REGION_CORE_CELLS as usize;
    detail_tile(
        src,
        (i64::from(index.0) * core, i64::from(index.1) * core),
        (n, n),
        r,
    )
}

/// Region `index` without its apron, its edge cells hillshaded from its built
/// neighbours; `None` when it is not built (or is ocean-only). Used by
/// `tethys render --world --region` and the agent twin's `/world/map.png`.
pub fn region_image(
    files: &WorldFiles,
    layout: &WorldLayout,
    broad: &BroadHeights,
    index: (u32, u32),
    r: &Resolved,
) -> Result<Option<Rgba>, EngineError> {
    let side = i64::from(layout.regions_per_side);
    let mut regions = BTreeMap::new();
    for dz in -1i64..=1 {
        for dx in -1i64..=1 {
            let (x, z) = (i64::from(index.0) + dx, i64::from(index.1) + dz);
            if !(0..side).contains(&x) || !(0..side).contains(&z) {
                continue;
            }
            let at = (x as u32, z as u32);
            if let Some(h) = files.load_region_height(at)? {
                regions.insert(at, h);
            }
        }
    }
    if !regions.contains_key(&index) {
        return Ok(None);
    }
    let src = DetailSource::new(layout, broad, &regions);
    Ok(Some(crop_apron(&region_tile(&src, index, r))))
}

/// Broad chunk `c` with its apron, one pixel per broad cell.
pub fn chunk_tile(
    layout: &WorldLayout,
    broad: &BroadHeights,
    c: (u32, u32),
    max_side: u32,
    r: &Resolved,
) -> Rgba {
    let (x0, z0, w, h) = layout.chunk_rect(c, max_side);
    let a = i64::from(layout.broad_apron);
    let (gx, gz) = (a + i64::from(x0) - 1, a + i64::from(z0) - 1);
    let mut heights = Vec::with_capacity((w as usize + 2) * (h as usize + 2));
    for z in 0..i64::from(h) + 2 {
        for x in 0..i64::from(w) + 2 {
            heights.push(broad.grid(gx + x, gz + z));
        }
    }
    shade_colour(heights, w + 2, h + 2, layout.broad_metres, r)
}

/// The whole playable world in one texture of at most `max_side` (and
/// [`OVERVIEW_MAX_SIDE`]) pixels a side, each pixel the mean of the broad
/// cells it covers.
pub fn overview(layout: &WorldLayout, broad: &BroadHeights, max_side: u32, r: &Resolved) -> Rgba {
    let k = layout.overview_factor(max_side) as usize;
    let side = layout.overview_side(max_side) as usize;
    let (a, n) = (layout.broad_apron as usize, layout.broad_cells as usize);
    let cells = broad.cells as usize;
    let mut heights = Vec::with_capacity(side * side);
    for oz in 0..side {
        for ox in 0..side {
            let (mut sum, mut count) = (0.0f64, 0u32);
            for z in oz * k..((oz + 1) * k).min(n) {
                for x in ox * k..((ox + 1) * k).min(n) {
                    sum += f64::from(broad.height[(a + z) * cells + a + x]);
                    count += 1;
                }
            }
            heights.push((sum / f64::from(count.max(1))) as f32);
        }
    }
    shade_colour(
        heights,
        side as u32,
        side as u32,
        layout.broad_metres * k as f64,
        r,
    )
}

/// `img` without its one-pixel apron.
pub fn crop_apron(img: &Rgba) -> Rgba {
    let (w, h) = (img.width.saturating_sub(2), img.height.saturating_sub(2));
    let row = img.width as usize * 4;
    let mut pixels = Vec::with_capacity(w as usize * h as usize * 4);
    for z in 1..=h as usize {
        let start = z * row + 4;
        pixels.extend_from_slice(&img.pixels[start..start + w as usize * 4]);
    }
    Rgba {
        width: w,
        height: h,
        pixels,
    }
}

/// The files of one world in the cache: its broad tiles and sidecars and the
/// keyed path of every region.
pub struct WorldFiles {
    pub spec: WorldSpec,
    pub key: [u8; 32],
    pub dirs: WorldDirs,
    pub broad: BroadFiles,
    region_keys: Vec<[u8; 32]>,
}

impl WorldFiles {
    pub fn new(spec: WorldSpec, key: [u8; 32], dirs: WorldDirs, broad: BroadFiles) -> WorldFiles {
        let side = spec.geometry.regions_per_side();
        let region_keys = (0..side * side)
            .map(|i| region_key_of(&key, &spec, &broad, (i % side, i / side)))
            .collect();
        WorldFiles {
            spec,
            key,
            dirs,
            broad,
            region_keys,
        }
    }

    /// The files of a world just created.
    pub fn from_world(world: &World) -> WorldFiles {
        let broad = BroadFiles {
            tiles: world.files.tiles.clone(),
            sidecars: world.files.sidecars.clone(),
        };
        WorldFiles::new(
            world.config.spec.clone(),
            world.key,
            world.dirs.clone(),
            broad,
        )
    }

    /// The files of world `spec` keyed `key` under cache root `out`, hashed
    /// from disk, or `None` when any broad tile or sidecar is missing.
    pub fn open(
        out: &Path,
        spec: &WorldSpec,
        key: [u8; 32],
    ) -> Result<Option<WorldFiles>, EngineError> {
        let dirs = WorldDirs::new(out, spec.seed, &key);
        if !dirs.world.is_dir() || !dirs.broad.is_dir() {
            return Ok(None);
        }
        let mut hashes = hash_tree(&dirs.world)?;
        hashes.append(&mut hash_tree(&dirs.broad)?);
        let hash = |path: &Path| -> Result<Option<[u8; 32]>, EngineError> {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            Ok(hashes.get(name).copied())
        };
        // The order write_broad writes them in, which region keys follow.
        let mut sidecars = Vec::new();
        for name in [CROP_SIDECAR, BAND_WIDTHS_SIDECAR, OLDEST_WIDTHS_SIDECAR] {
            let path = dirs.sidecar_path(name, &key);
            let Some(file_hash) = hash(&path)? else {
                return Ok(None);
            };
            sidecars.push((name.to_owned(), path, file_hash));
        }
        let side = spec.broad().tiles_per_side();
        let mut tiles = Vec::new();
        for tz in 0..side {
            for tx in 0..side {
                let path = dirs.broad_tile_path(BROAD_STAGE, (tx, tz), &key);
                let Some(file_hash) = hash(&path)? else {
                    return Ok(None);
                };
                tiles.push(((tx, tz), path, file_hash));
            }
        }
        let broad = BroadFiles { tiles, sidecars };
        Ok(Some(WorldFiles::new(spec.clone(), key, dirs, broad)))
    }

    pub fn layout(&self) -> WorldLayout {
        WorldLayout::new(&self.spec.geometry)
    }

    /// The keyed path of region `index`'s file.
    pub fn region_path(&self, index: (u32, u32)) -> PathBuf {
        let side = self.spec.geometry.regions_per_side();
        let key = &self.region_keys[(index.1 * side + index.0) as usize];
        self.dirs.region_path(index, key)
    }

    /// Whether region `index`'s file is in the cache.
    pub fn region_built(&self, index: (u32, u32)) -> bool {
        self.region_path(index).exists()
    }

    /// The broad pass's height, assembled from its tiles.
    pub fn load_broad_heights(&self) -> Result<BroadHeights, EngineError> {
        let layout = self.layout();
        let cells = layout.broad_grid_cells();
        let mut height = vec![0.0f32; (cells as usize).pow(2)];
        for (tile, path, _) in &self.broad.tiles {
            let file = mapfile::read(path)?;
            let values = f32_layer(&file, "height")?;
            let (x0, z0, w, h) = mapfile::tile_rect(cells, cells, *tile);
            for row in 0..h as usize {
                let dst = (z0 as usize + row) * cells as usize + x0 as usize;
                height[dst..dst + w as usize]
                    .copy_from_slice(&values[row * w as usize..(row + 1) * w as usize]);
            }
        }
        Ok(BroadHeights::new(&layout, height))
    }

    /// Region `index`'s file, or `None` when it is not built.
    pub fn read_region(&self, index: (u32, u32)) -> Result<Option<MapFile>, EngineError> {
        match mapfile::read(&self.region_path(index)) {
            Ok(file) => Ok(Some(file)),
            Err(mapfile::MapFileError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok(None)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Region `index`'s core heights, or `None` when it is not built.
    pub fn load_region_height(&self, index: (u32, u32)) -> Result<Option<Vec<f32>>, EngineError> {
        let Some(file) = self.read_region(index)? else {
            return Ok(None);
        };
        Ok(Some(f32_layer(&file, "height")?.to_vec()))
    }

    /// The broad tile holding broad grid cell (`gx`, `gz`).
    pub fn read_broad_tile(
        &self,
        (gx, gz): (u32, u32),
    ) -> Result<(MapFile, (u32, u32)), EngineError> {
        let side = self.spec.broad().tiles_per_side();
        let tile = (gx / mapfile::TILE_CELLS, gz / mapfile::TILE_CELLS);
        let (_, path, _) = &self.broad.tiles[(tile.1 * side + tile.0) as usize];
        let (x0, z0, _, _) =
            mapfile::tile_rect(self.spec.broad().cells, self.spec.broad().cells, tile);
        Ok((mapfile::read(path)?, (gx - x0, gz - z0)))
    }
}

/// Layer `name` of `file` as f32 values.
fn f32_layer<'f>(file: &'f MapFile, name: &str) -> Result<&'f [f32], EngineError> {
    match file.layers.iter().find(|l| l.name == name).map(|l| &l.data) {
        Some(LayerData::F32(v)) => Ok(v),
        _ => Err(EngineError::Stage {
            stage: "world",
            message: format!("{} file lacks an f32 {name} layer", file.header.stage),
        }),
    }
}
