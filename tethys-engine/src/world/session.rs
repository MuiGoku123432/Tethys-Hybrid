//! A finite world open for play: the broad pass in memory and region heights
//! loaded on demand, behind the one column rule of [`super::sample`].
//!
//! A chunk never takes coarse heights for a region that will be built: every
//! detail cell a block reads comes from its region once that region exists, so
//! a chunk's columns are the same whenever it is generated (D-02). The thread
//! that needs a region builds it, under that region's slot, so two threads
//! never build one region twice and no thread waits on another's build.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use crate::column::{Column, ColumnSettings, Material, Spawn, ocean_column};
use crate::mapfile::{self, LayerData};
use crate::params::{DETAIL_CELL_BLOCKS, Overrides, REGION_CORE_CELLS};
use crate::pipeline::EngineError;
use crate::world::sample::{BroadGrid, DetailSource, WorldLayout, tap_cells, world_column};
use crate::world::{RegionJobs, World, WorldConfig, WorldRegions, create_world};

/// Blocks along one chunk edge.
const CHUNK_EDGE: i64 = 16;

/// Broad heights, in metres above sea level, a spawn cell may have: land that is
/// not yet mountain.
const SPAWN_HEIGHT_M: std::ops::RangeInclusive<f32> = 20.0..=1500.0;

/// Cells tried for a spawn before giving up.
const SPAWN_CELLS_TRIED: usize = 16;

/// One region's load slot: the mutex serialises the first load or build of it.
type Slot = Arc<Mutex<Option<Arc<[f32]>>>>;

/// Core heights by region index.
type RegionHeights = BTreeMap<(u32, u32), Arc<[f32]>>;

/// One finite world, created or read from `out` and ready to answer columns.
pub struct OpenWorld {
    world: World,
    layout: WorldLayout,
    settings: ColumnSettings,
    /// Keyed path of each region's file, row-major.
    paths: Vec<PathBuf>,
    /// Whether each region is never built (the broad pass serves it), row-major.
    skipped: Vec<bool>,
    slots: Mutex<BTreeMap<(u32, u32), Slot>>,
}

impl OpenWorld {
    /// Resolves the world of `seed` under `overrides` and creates it in `out`:
    /// its history and broad pass, on every core. Regions are built when a
    /// column needs them.
    ///
    /// # Errors
    ///
    /// Bad settings or overrides, or a failure while creating the world.
    pub fn open(
        out: &Path,
        seed: u64,
        overrides: &Overrides,
        settings: ColumnSettings,
    ) -> Result<OpenWorld, EngineError> {
        settings.validate()?;
        let config = WorldConfig::resolve(seed, overrides)?;
        crate::par::set_threads(
            std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get),
        );
        let world = create_world(out, config)?;
        let layout = WorldLayout::new(&world.config.spec.geometry);
        let (paths, skipped) = {
            let regions = WorldRegions::new(&world);
            let side = regions.side();
            let indices = || (0..side * side).map(|i| (i % side, i / side));
            (
                indices().map(|index| regions.path(index)).collect(),
                indices().map(|index| regions.skipped(index)).collect(),
            )
        };
        Ok(OpenWorld {
            world,
            layout,
            settings,
            paths,
            skipped,
            slots: Mutex::new(BTreeMap::new()),
        })
    }

    /// Blocks along the playable square's side.
    fn playable_blocks(&self) -> i64 {
        i64::from(self.layout.detail_cells) * DETAIL_CELL_BLOCKS
    }

    fn broad_grid(&self) -> BroadGrid<'_> {
        BroadGrid::new(&self.layout, &self.world.broad.height, false)
    }

    /// Region `index`'s core heights, read from its file or else built first.
    /// A failure is returned and not kept, since a disk error can be transient.
    fn ensure(&self, index: (u32, u32)) -> Result<Arc<[f32]>, EngineError> {
        let slot = Arc::clone(
            self.slots
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(index)
                .or_default(),
        );
        let mut loaded = slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(heights) = loaded.as_ref() {
            return Ok(Arc::clone(heights));
        }
        let side = self.layout.regions_per_side;
        let path = &self.paths[(index.1 * side + index.0) as usize];
        if !path.exists() {
            WorldRegions::new(&self.world).build(index)?;
        }
        let file = mapfile::read(path)?;
        let heights: Arc<[f32]> = match file.layers.into_iter().find(|l| l.name == "height") {
            Some(layer) => match layer.data {
                LayerData::F32(values) => values.into(),
                _ => return Err(region_error(index, "its height layer is not f32")),
            },
            None => return Err(region_error(index, "its file lacks a height layer")),
        };
        *loaded = Some(Arc::clone(&heights));
        Ok(heights)
    }

    /// The loaded core heights of every region that holds a detail cell in the
    /// given inclusive ranges, in playable detail cells, building each that
    /// has none yet. Regions the broad pass serves are left out, as in the
    /// viewer.
    fn sources(
        &self,
        (x_lo, x_hi): (i64, i64),
        (z_lo, z_hi): (i64, i64),
    ) -> Result<RegionHeights, EngineError> {
        let side = i64::from(self.layout.regions_per_side);
        let core = i64::from(REGION_CORE_CELLS);
        let regions = |lo: i64, hi: i64| (lo.max(0) / core)..=(hi / core).min(side - 1);
        let mut map = BTreeMap::new();
        if x_hi < 0 || z_hi < 0 {
            return Ok(map);
        }
        for rz in regions(z_lo, z_hi) {
            for rx in regions(x_lo, x_hi) {
                let index = (rx as u32, rz as u32);
                if !self.skipped[(rz * side + rx) as usize] {
                    map.insert(index, self.ensure(index)?);
                }
            }
        }
        Ok(map)
    }

    /// The column of playable block (`x`, `z`), waiting for its regions. A
    /// block outside the playable square is open ocean without any wait.
    ///
    /// # Errors
    ///
    /// A failure to build or read a region the block needs.
    pub fn column(&self, x: i64, z: i64) -> Result<Column, EngineError> {
        let playable = self.playable_blocks();
        if !(0..playable).contains(&x) || !(0..playable).contains(&z) {
            return Ok(ocean_column(&self.settings));
        }
        let map = self.sources(tap_cells(x, x), tap_cells(z, z))?;
        let src = DetailSource::with_grid(&self.layout, self.broad_grid(), &map);
        Ok(world_column(&src, (x, z), &self.settings))
    }

    /// The 256 columns of chunk (`cx`, `cz`), indexed `(z & 15) * 16 + (x & 15)`.
    /// Game block (x, z) is playable block (x, z): no offset (D-04).
    ///
    /// # Errors
    ///
    /// A failure to build or read a region the chunk needs.
    pub fn fill_chunk(&self, cx: i32, cz: i32) -> Result<Vec<Column>, EngineError> {
        let (x0, z0) = (i64::from(cx) * CHUNK_EDGE, i64::from(cz) * CHUNK_EDGE);
        let map = self.sources(
            tap_cells(x0, x0 + CHUNK_EDGE - 1),
            tap_cells(z0, z0 + CHUNK_EDGE - 1),
        )?;
        let src = DetailSource::with_grid(&self.layout, self.broad_grid(), &map);
        Ok((0..CHUNK_EDGE * CHUNK_EDGE)
            .map(|i| {
                world_column(
                    &src,
                    (x0 + i % CHUNK_EDGE, z0 + i / CHUNK_EDGE),
                    &self.settings,
                )
            })
            .collect())
    }

    /// The world spawn: a dry soil block of the playable broad cell nearest the
    /// world centre whose broad height is gentle land, nearest that cell's
    /// centre; `y` is the first air block above it. A deterministic stand-in
    /// for the continent rule.
    ///
    /// # Errors
    ///
    /// No cell of the world qualifies, or a region it needs cannot be read.
    pub fn spawn(&self) -> Result<Spawn, EngineError> {
        let geometry = &self.world.config.spec.geometry;
        let (cells, cell) = (
            i64::from(self.layout.broad_cells),
            geometry.broad_cell_blocks,
        );
        let centre = self.playable_blocks() / 2;
        let grid = self.broad_grid();
        let apron = i64::from(self.layout.broad_apron);
        let mut tried = Vec::new();
        while tried.len() < SPAWN_CELLS_TRIED {
            // Row-major scan, strictly nearer wins: the lower index takes a tie.
            let mut best: Option<(i64, (i64, i64))> = None;
            for j in 0..cells {
                for i in 0..cells {
                    if tried.contains(&(i, j))
                        || !SPAWN_HEIGHT_M.contains(&grid.grid(apron + i, apron + j))
                    {
                        continue;
                    }
                    let distance = (i * cell + cell / 2 - centre).pow(2)
                        + (j * cell + cell / 2 - centre).pow(2);
                    if best.is_none_or(|(d, _)| distance < d) {
                        best = Some((distance, (i, j)));
                    }
                }
            }
            let Some((_, (i, j))) = best else { break };
            if let Some(spawn) = self.dry_block_in((i * cell, j * cell), cell)? {
                return Ok(spawn);
            }
            tried.push((i, j));
        }
        Err(EngineError::Stage {
            stage: "world",
            message: format!(
                "seed {} has no gentle dry land to spawn on",
                self.world.config.spec.seed
            ),
        })
    }

    /// The dry soil block of the `size`-block square at `origin` nearest its
    /// centre (ties to the lower row-major block), as a spawn.
    fn dry_block_in(&self, (x0, z0): (i64, i64), size: i64) -> Result<Option<Spawn>, EngineError> {
        let map = self.sources(tap_cells(x0, x0 + size - 1), tap_cells(z0, z0 + size - 1))?;
        let src = DetailSource::with_grid(&self.layout, self.broad_grid(), &map);
        let (cx, cz) = (x0 + size / 2, z0 + size / 2);
        let mut best: Option<(i64, Spawn)> = None;
        for z in z0..z0 + size {
            for x in x0..x0 + size {
                let column = world_column(&src, (x, z), &self.settings);
                if column.material != Material::Soil || column.water_y != column.surface_y {
                    continue;
                }
                let distance = (x - cx).pow(2) + (z - cz).pow(2);
                if best.is_none_or(|(d, _)| distance < d) {
                    best = Some((
                        distance,
                        Spawn {
                            x,
                            y: column.surface_y + 1,
                            z,
                        },
                    ));
                }
            }
        }
        Ok(best.map(|(_, spawn)| spawn))
    }
}

fn region_error(index: (u32, u32), what: &str) -> EngineError {
    EngineError::Stage {
        stage: "world",
        message: format!("region {},{}: {what}", index.0, index.1),
    }
}
