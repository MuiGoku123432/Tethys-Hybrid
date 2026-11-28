//! A finite world open for play: the broad pass in memory and region heights
//! loaded on demand, behind the one column rule of [`super::sample`].
//!
//! A saved world reopens from its files, without running the world history
//! again: the broad tiles and tables, the crop and the history sidecar
//! ([`RegionInputs`]) are read back (D-01). A world that is not stored, or
//! whose stored files cannot be trusted, is created again and the history
//! sidecar written beside the broad files. The full history is never kept: the
//! session holds only what regions read.
//!
//! A chunk never takes coarse heights for a region that will be built: every
//! detail cell a block reads comes from its region once that region exists, so
//! a chunk's columns are the same whenever it is generated (D-02). Regions are
//! built in the background, on the session's own builder threads,
//! nearest any focus first and a region a chunk is waiting for before the rest
//! ([`BuildControl`]); a chunk's thread only waits for it, so a chunk thread can
//! never be the builder's deadlock partner. The builder pauses while the save's
//! disk is low on space.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::column::{Column, ColumnSettings, Material, Spawn, ocean_column};
use crate::params::{DETAIL_CELL_BLOCKS, Overrides, REGION_CORE_BLOCKS, REGION_CORE_CELLS};
use crate::pipeline::{EngineError, WorldDirs, read_sidecar, write_sidecar};
use crate::report::world::{CensusGrid, SEA_LEVEL_M, census_labelled};
use crate::stages::broad::Broad;
use crate::stages::region::{RegionWorld, write_region};
use crate::world::cut::{CROP_SIDECAR, Crop};
use crate::world::files::WorldFiles;
use crate::world::inputs::{HISTORY_SIDECAR, RegionInputs};
use crate::world::sample::{BroadGrid, DetailSource, WorldLayout, tap_cells, world_column};
use crate::world::{
    BuildControl, BuildOptions, BuildSummary, MIN_FREE_BYTES, Progress, RegionJobs, RegionState,
    Stage, World, WorldConfig, create_world_reporting,
};

/// File groups a reopen reads, each reported when done: the files and their
/// sidecars, the crop sidecar, the broad tiles, the history sidecar.
const READ_STEPS: u64 = 4;

/// Blocks along one chunk edge.
const CHUNK_EDGE: i64 = 16;

// The spawn thresholds below only decide where a NEW world spawns; a saved world keeps the
// spawn it was given, so changing them never moves an existing player.

/// Lowest broad height, in metres above sea level, of a spawn cell: above the beach.
const SPAWN_MIN_M: f32 = 20.0;

/// Highest broad height, in metres, of a spawn cell: land that is not yet mountain.
const SPAWN_MAX_M: f32 = 1500.0;

/// Most the broad heights of a spawn cell and its eight neighbours may differ, in metres.
const SPAWN_CELL_RANGE_M: f32 = 100.0;

/// Most the surface of the blocks within `SPAWN_BLOCK_WINDOW` of a spawn block may differ, in blocks.
const SPAWN_BLOCK_RANGE: i32 = 6;

/// Blocks each way from a spawn block that its surface range is measured over.
const SPAWN_BLOCK_WINDOW: i64 = 8;

/// Cells tried for a spawn, continent cells and then island cells, before giving up.
const SPAWN_CANDIDATES: usize = 64;

/// Samples along one edge of a LOD tile.
pub const LOD_TILE_EDGE: usize = 32;

/// Samples in one plane of a LOD tile.
pub const LOD_TILE_AREA: usize = LOD_TILE_EDGE * LOD_TILE_EDGE;

/// Coarsest LOD of a tile: its voxels are `2^MAX_LOD` blocks wide.
pub const MAX_LOD: u32 = 4;

/// Core heights by region index.
type RegionHeights = BTreeMap<(u32, u32), Arc<[f32]>>;

/// Regions whose heights stay loaded.
const LRU_REGIONS: usize = 32;

/// Foci one call may set: far more than any server has players.
const MAX_FOCI: usize = 1_024;

/// Stack of the thread that runs the region builder.
const BUILDER_STACK_BYTES: usize = 64 << 20;

/// Regions built at once.
const BUILDER_WORKERS: usize = 2;

/// How often a builder paused on low disk space looks again.
const BUILDER_RECHECK: Duration = Duration::from_secs(10);

/// What the builder and the session share: everything regions are built from.
struct Data {
    config: WorldConfig,
    files: WorldFiles,
    crop: Crop,
    broad: Broad,
    inputs: RegionInputs,
    /// Whether each region is never built (the broad pass serves it), row-major.
    skipped: Vec<bool>,
}

/// Loaded region heights, least recently used first out.
#[derive(Default)]
struct Lru {
    heights: RegionHeights,
    /// Loaded regions, least recently used first.
    recent: Vec<(u32, u32)>,
}

impl Lru {
    fn get(&mut self, index: (u32, u32)) -> Option<Arc<[f32]>> {
        let heights = Arc::clone(self.heights.get(&index)?);
        self.recent.retain(|i| *i != index);
        self.recent.push(index);
        Some(heights)
    }

    /// Keeps `heights` for `index` and returns the heights now kept: another
    /// thread's, if it got there first.
    fn insert(&mut self, index: (u32, u32), heights: Arc<[f32]>) -> Arc<[f32]> {
        if let Some(kept) = self.get(index) {
            return kept;
        }
        self.heights.insert(index, Arc::clone(&heights));
        self.recent.push(index);
        while self.recent.len() > LRU_REGIONS {
            let oldest = self.recent.remove(0);
            self.heights.remove(&oldest);
        }
        heights
    }
}

/// How far the background builder has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuilderState {
    /// Regions built or found on disk.
    pub done: u64,
    /// Regions the builder is to build: every region the broad pass does not
    /// serve.
    pub total: u64,
    /// Regions whose build failed.
    pub failed: u64,
    /// Regions not built yet, the ones being built included.
    pub queued: u64,
    /// Whether the builder waits for free disk space.
    pub paused: bool,
}

impl BuilderState {
    fn count(states: &[RegionState], paused: bool) -> BuilderState {
        let mut state = BuilderState {
            done: 0,
            total: 0,
            failed: 0,
            queued: 0,
            paused,
        };
        for region in states {
            match region {
                RegionState::Skipped => continue,
                RegionState::Done => state.done += 1,
                RegionState::Failed(_) => state.failed += 1,
                RegionState::Queued | RegionState::Building => state.queued += 1,
            }
            state.total += 1;
        }
        state
    }
}

/// One finite world, read from `out` or created there, and ready to answer
/// columns.
pub struct OpenWorld {
    data: Arc<Data>,
    layout: WorldLayout,
    settings: ColumnSettings,
    control: Arc<BuildControl>,
    lru: Mutex<Lru>,
    /// The region builder; joined on drop.
    builder: Option<JoinHandle<()>>,
}

/// What a session keeps of a world, read from disk or left by its creation.
struct Stored {
    files: WorldFiles,
    crop: Crop,
    broad: Broad,
    inputs: RegionInputs,
}

impl OpenWorld {
    /// Resolves the world of `seed` under `overrides` and opens it in `out`:
    /// read back when it is stored there intact, otherwise created (its
    /// history and broad pass, on every core). Regions are built in the
    /// background from then on; a column waits for the regions it needs.
    /// `progress` hears how far reading or creating the world is; `log` is told
    /// why a stored world was not used.
    ///
    /// # Errors
    ///
    /// Bad settings or overrides, or a failure while creating the world.
    pub fn open(
        out: &Path,
        seed: u64,
        overrides: &Overrides,
        settings: ColumnSettings,
        progress: &dyn Fn(Progress),
        log: &dyn Fn(&str),
    ) -> Result<OpenWorld, EngineError> {
        settings.validate()?;
        let config = WorldConfig::resolve(seed, overrides)?;
        crate::par::set_threads(
            std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get),
        );
        let stored = match reopen(out, &config, progress) {
            Ok(Some(stored)) => stored,
            Ok(None) => create(out, &config, progress)?,
            Err(reason) => {
                log(&format!(
                    "seed {seed}: stored world not used ({reason}); creating it again"
                ));
                create(out, &config, progress)?
            }
        };
        let layout = WorldLayout::new(&config.spec.geometry);
        let centre = playable_blocks(&layout) / 2;
        let Stored {
            files,
            crop,
            broad,
            inputs,
        } = stored;
        let skipped = {
            let regions =
                RegionWorld::from_inputs(&config.spec, &inputs, &crop, &broad, &config.broad);
            let side = config.spec.geometry.regions_per_side();
            (0..side * side)
                .map(|i| regions.ocean_only((i % side, i / side)))
                .collect()
        };
        let data = Arc::new(Data {
            config,
            files,
            crop,
            broad,
            inputs,
            skipped,
        });
        // Creation ran on every core; builds run beside the game on a quarter
        // of them, across two regions at once.
        crate::par::set_threads(
            (std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get) / 4)
                .max(1),
        );
        let control = Arc::new(BuildControl::new((centre, centre)));
        let builder = start_builder(Arc::clone(&data), Arc::clone(&control))?;
        Ok(OpenWorld {
            data,
            layout,
            settings,
            control,
            lru: Mutex::new(Lru::default()),
            builder: Some(builder),
        })
    }

    /// Blocks along the playable square's side.
    fn playable_blocks(&self) -> i64 {
        playable_blocks(&self.layout)
    }

    /// Steers the builder to the players: the queued region nearest any of
    /// `foci` (playable blocks, x and z) is built next, after the regions a
    /// chunk is waiting for. Each focus is clamped into the playable square;
    /// an empty list keeps the last foci.
    ///
    /// # Errors
    ///
    /// More than 1,024 foci.
    pub fn set_foci(&self, foci: &[(i64, i64)]) -> Result<(), EngineError> {
        if foci.len() > MAX_FOCI {
            return Err(EngineError::Param(crate::params::ParamError {
                field: "foci".to_owned(),
                message: format!("{} foci given, at most {MAX_FOCI} are allowed", foci.len()),
            }));
        }
        let last = self.playable_blocks() - 1;
        let clamped: Vec<(i64, i64)> = foci
            .iter()
            .map(|&(x, z)| (x.clamp(0, last), z.clamp(0, last)))
            .collect();
        self.control.set_foci(&clamped);
        Ok(())
    }

    /// Stops the builder: regions being built finish, no other starts, and every
    /// column waiting for a region gets an error. The builder thread is joined
    /// when the world is dropped, which a caller still holding the world delays;
    /// so a caller that closes a world while others may be waiting on it cancels
    /// first.
    pub fn cancel_builder(&self) {
        self.control.cancel();
    }

    /// How far the builder has got.
    pub fn builder_state(&self) -> BuilderState {
        BuilderState::count(&self.control.states(), self.control.paused())
    }

    fn broad_grid(&self) -> BroadGrid<'_> {
        BroadGrid::new(&self.layout, &self.data.broad.height, false)
    }

    /// Region `index`'s core heights, read from its file once the builder has
    /// built it. The region is demanded first, so the builder takes it before
    /// regions nobody waits for. Nothing is held while the file is read.
    fn ensure(&self, index: (u32, u32)) -> Result<Arc<[f32]>, EngineError> {
        if let Some(heights) = self.lru().get(index) {
            return Ok(heights);
        }
        self.control.demand(index);
        match self.control.wait(index)? {
            RegionState::Done => {}
            RegionState::Failed(reason) => {
                return Err(region_error(
                    index,
                    &format!("could not be built: {reason}"),
                ));
            }
            other => {
                return Err(region_error(
                    index,
                    &format!("is {other:?} where a built region was expected"),
                ));
            }
        }
        self.load(index)
    }

    /// Region `index`'s core heights from the LRU or, for a region that is built, its file.
    /// Never waits for a build.
    fn load(&self, index: (u32, u32)) -> Result<Arc<[f32]>, EngineError> {
        if let Some(heights) = self.lru().get(index) {
            return Ok(heights);
        }
        let Some(values) = self.data.files.load_region_height(index)? else {
            return Err(region_error(index, "its file is missing after the build"));
        };
        let heights: Arc<[f32]> = values.into();
        Ok(self.lru().insert(index, heights))
    }

    fn lru(&self) -> MutexGuard<'_, Lru> {
        self.lru.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The regions that hold a detail cell in the given inclusive ranges, in
    /// playable detail cells, row-major. Regions the broad pass serves are left
    /// out, as in the viewer.
    fn region_indices(
        &self,
        (x_lo, x_hi): (i64, i64),
        (z_lo, z_hi): (i64, i64),
    ) -> Vec<(u32, u32)> {
        let side = i64::from(self.layout.regions_per_side);
        let core = i64::from(REGION_CORE_CELLS);
        let regions = |lo: i64, hi: i64| (lo.max(0) / core)..=(hi / core).min(side - 1);
        let mut found = Vec::new();
        if x_hi < 0 || z_hi < 0 {
            return found;
        }
        for rz in regions(z_lo, z_hi) {
            for rx in regions(x_lo, x_hi) {
                if !self.data.skipped[(rz * side + rx) as usize] {
                    found.push((rx as u32, rz as u32));
                }
            }
        }
        found
    }

    /// The loaded core heights of every region that holds a detail cell in the
    /// given inclusive ranges, in playable detail cells, waiting for the
    /// builder to build each that is not built yet. Regions the broad pass
    /// serves are left out, as in the viewer.
    fn sources(
        &self,
        x_cells: (i64, i64),
        z_cells: (i64, i64),
    ) -> Result<RegionHeights, EngineError> {
        let mut map = BTreeMap::new();
        for index in self.region_indices(x_cells, z_cells) {
            map.insert(index, self.ensure(index)?);
        }
        Ok(map)
    }

    /// As [`OpenWorld::sources`], for a read that must not wait (D-08): a region that is not built
    /// is left out, so the broad pass serves its cells, and the flag says whether every region
    /// the ranges touch was built. It never demands a region, so it cannot reorder the builder.
    fn sources_now(
        &self,
        x_cells: (i64, i64),
        z_cells: (i64, i64),
    ) -> Result<(RegionHeights, bool), EngineError> {
        let indices = self.region_indices(x_cells, z_cells);
        let (built, exact) = built_only(
            indices,
            &self.control.states(),
            self.layout.regions_per_side,
        );
        let mut map = BTreeMap::new();
        for index in built {
            map.insert(index, self.load(index)?);
        }
        Ok((map, exact))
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

    /// The column of playable block (`x`, `z`) without waiting for a region build: where its
    /// regions are built it equals [`OpenWorld::column`], otherwise the broad pass serves the
    /// cells of the missing ones. For distant terrain and biome sampling, never for chunks.
    ///
    /// # Errors
    ///
    /// A failure to read a built region.
    pub fn column_now(&self, x: i64, z: i64) -> Result<Column, EngineError> {
        let playable = self.playable_blocks();
        if !(0..playable).contains(&x) || !(0..playable).contains(&z) {
            return Ok(ocean_column(&self.settings));
        }
        let (map, _) = self.sources_now(tap_cells(x, x), tap_cells(z, z))?;
        let src = DetailSource::with_grid(&self.layout, self.broad_grid(), &map);
        Ok(world_column(&src, (x, z), &self.settings))
    }

    /// As [`OpenWorld::fill_chunk`], without waiting for a region build: the columns over a
    /// region that is not built come from the broad pass. The flag is true when every region the
    /// chunk reads was built, so the columns are then exactly those of `fill_chunk`.
    ///
    /// # Errors
    ///
    /// A failure to read a built region.
    pub fn fill_chunk_lod(&self, cx: i32, cz: i32) -> Result<(Vec<Column>, bool), EngineError> {
        let (x0, z0) = (i64::from(cx) * CHUNK_EDGE, i64::from(cz) * CHUNK_EDGE);
        let (map, exact) = self.sources_now(
            tap_cells(x0, x0 + CHUNK_EDGE - 1),
            tap_cells(z0, z0 + CHUNK_EDGE - 1),
        )?;
        let src = DetailSource::with_grid(&self.layout, self.broad_grid(), &map);
        let columns = (0..CHUNK_EDGE * CHUNK_EDGE)
            .map(|i| {
                world_column(
                    &src,
                    (x0 + i % CHUNK_EDGE, z0 + i / CHUNK_EDGE),
                    &self.settings,
                )
            })
            .collect();
        Ok((columns, exact))
    }

    /// A 32 x 32 tile of columns for distant terrain, never waiting for a region build: sample
    /// (`i`, `j`) is the column of the block at the centre of voxel (`i`, `j`), the voxels being
    /// `2^lod` blocks wide and starting at (`origin_x`, `origin_z`). Returned as three planes of
    /// `LOD_TILE_AREA` entries, row-major by `j`: surface y, water y, material code. A sample over
    /// a built region equals [`OpenWorld::column`]; over a region that is not built it comes from
    /// the broad pass.
    ///
    /// # Errors
    ///
    /// A `lod` above `MAX_LOD`, or a failure to read a built region.
    pub fn fill_lod_tile(
        &self,
        origin_x: i64,
        origin_z: i64,
        lod: u32,
    ) -> Result<Vec<i32>, EngineError> {
        if lod > MAX_LOD {
            return Err(EngineError::Param(crate::params::ParamError {
                field: "lod".to_owned(),
                message: format!("{lod} is above the coarsest LOD {MAX_LOD}"),
            }));
        }
        let last = LOD_TILE_EDGE - 1;
        let (x_map, z_map) = (
            tap_cells(
                lod_sample(origin_x, 0, lod),
                lod_sample(origin_x, last, lod),
            ),
            tap_cells(
                lod_sample(origin_z, 0, lod),
                lod_sample(origin_z, last, lod),
            ),
        );
        let (map, _) = self.sources_now(x_map, z_map)?;
        let src = DetailSource::with_grid(&self.layout, self.broad_grid(), &map);
        let mut planes = vec![0; 3 * LOD_TILE_AREA];
        for j in 0..LOD_TILE_EDGE {
            for i in 0..LOD_TILE_EDGE {
                let at = (lod_sample(origin_x, i, lod), lod_sample(origin_z, j, lod));
                let column = world_column(&src, at, &self.settings);
                let k = j * LOD_TILE_EDGE + i;
                planes[k] = column.surface_y;
                planes[LOD_TILE_AREA + k] = column.water_y;
                planes[2 * LOD_TILE_AREA + k] = i32::from(column.material.code());
            }
        }
        Ok(planes)
    }

    /// Builds every region the blocks within `radius` of playable block `at` (x, z) read, and
    /// returns once each is done: the regions around a spawn are built before a player joins, on a new
    /// and on a reopened world alike. The builder is pointed at `at` first and the regions are
    /// demanded together, so they build two at a time; `progress` hears `Stage::Spawn` from 0 to `n`
    /// of `n` regions as they finish.
    ///
    /// # Errors
    ///
    /// A `radius` below 0 or above the playable width, a region that cannot be built, or a builder
    /// that was cancelled.
    pub fn warm(
        &self,
        at: (i64, i64),
        radius: i64,
        progress: &dyn Fn(Progress),
    ) -> Result<(), EngineError> {
        let regions = warm_regions(&self.layout, &self.data.skipped, at, radius)?;
        self.set_foci(&[at])?;
        for &index in &regions {
            self.control.demand(index);
        }
        let total = regions.len() as u64;
        let report = |done| {
            progress(Progress {
                stage: Stage::Spawn,
                done,
                total,
            });
        };
        report(0);
        for (built, &index) in regions.iter().enumerate() {
            match self.control.wait(index)? {
                RegionState::Done => {}
                RegionState::Failed(reason) => {
                    return Err(region_error(
                        index,
                        &format!("could not be built: {reason}"),
                    ));
                }
                other => {
                    return Err(region_error(
                        index,
                        &format!("is {other:?} where a built region was expected"),
                    ));
                }
            }
            report(built as u64 + 1);
        }
        Ok(())
    }

    /// The world spawn (D-14): a dry, gentle soil block on the continent nearest the world centre,
    /// nearest the centre of the first broad cell that has one; `y` is the first air block above it.
    ///
    /// Continents are the landmasses of at least `CONTINENT_KM2` in the playable broad heights. A
    /// candidate cell is gentle land of a continent (`SPAWN_MIN_M` to `SPAWN_MAX_M`, its neighbourhood
    /// within `SPAWN_CELL_RANGE_M`); the nearest `SPAWN_CANDIDATES` to the world centre are searched in
    /// turn for a dry soil block whose surroundings differ by at most `SPAWN_BLOCK_RANGE` blocks. When
    /// no continent cell has one, islands are searched the same way. The same world gives the same
    /// spawn on every call and after a reopen.
    ///
    /// # Errors
    ///
    /// No dry land to spawn on, or a region the search needs cannot be read.
    pub fn spawn(&self) -> Result<Spawn, EngineError> {
        let cell = self.data.config.spec.geometry.broad_cell_blocks;
        let n = self.layout.broad_cells as usize;
        let apron = i64::from(self.layout.broad_apron);
        let grid = self.broad_grid();
        let heights: Vec<f32> = (0..n as i64)
            .flat_map(|j| (0..n as i64).map(move |i| (i, j)))
            .map(|(i, j)| grid.grid(apron + i, apron + j))
            .collect();
        let cells = spawn_cells(&heights, n, cell);
        drop(heights);
        for &(i, j) in cells.continents.iter().chain(&cells.islands) {
            if let Some(spawn) = self.dry_block_in((i * cell, j * cell), cell)? {
                return Ok(spawn);
            }
        }
        Err(EngineError::Stage {
            stage: "world",
            message: format!(
                "seed {}: no dry land to spawn on",
                self.data.config.spec.seed
            ),
        })
    }

    /// The calm dry soil block of the `size`-block square at `origin` nearest its centre, as a spawn
    /// (see [`calm_dry_block`]); the columns around the square are read to judge its slopes.
    fn dry_block_in(&self, (x0, z0): (i64, i64), size: i64) -> Result<Option<Spawn>, EngineError> {
        let pad = SPAWN_BLOCK_WINDOW;
        let (lo_x, lo_z, side) = (x0 - pad, z0 - pad, size + 2 * pad);
        let map = self.sources(
            tap_cells(lo_x, lo_x + side - 1),
            tap_cells(lo_z, lo_z + side - 1),
        )?;
        let src = DetailSource::with_grid(&self.layout, self.broad_grid(), &map);
        let columns: Vec<Column> = (0..side * side)
            .map(|i| world_column(&src, (lo_x + i % side, lo_z + i / side), &self.settings))
            .collect();
        Ok(calm_dry_block(&columns, side, pad).map(|(dx, dz)| {
            let column = columns[((dz + pad) * side + dx + pad) as usize];
            Spawn {
                x: x0 + dx,
                y: column.surface_y + 1,
                z: z0 + dz,
            }
        }))
    }
}

impl Drop for OpenWorld {
    /// Cancels the builder and waits for it: regions being built finish, and
    /// every column still waiting for a region gets an error.
    fn drop(&mut self) {
        self.control.cancel();
        if let Some(builder) = self.builder.take() {
            // The thread catches its own panics, so there is nothing to read.
            let _ = builder.join();
        }
    }
}

/// Blocks along the playable square's side.
fn playable_blocks(layout: &WorldLayout) -> i64 {
    i64::from(layout.detail_cells) * DETAIL_CELL_BLOCKS
}

/// The regions of a world on disk, for the builder: a region's job is to
/// build it from the history fields and write its file at its keyed path.
struct SessionJobs<'a> {
    data: &'a Data,
    regions: RegionWorld<'a>,
}

impl RegionJobs for SessionJobs<'_> {
    fn side(&self) -> u32 {
        self.data.config.spec.geometry.regions_per_side()
    }
    fn dir(&self) -> &Path {
        &self.data.files.dirs.regions
    }
    fn cached(&self, index: (u32, u32)) -> bool {
        self.data.files.region_built(index)
    }
    fn skipped(&self, index: (u32, u32)) -> bool {
        self.data.skipped[(index.1 * self.side() + index.0) as usize]
    }
    fn build(&self, index: (u32, u32)) -> Result<std::path::PathBuf, EngineError> {
        let data = self.data;
        let core = self.regions.region(index);
        let (path, _) = write_region(
            &data.files.dirs,
            data.files.region_key(index),
            &data.config.spec,
            index,
            &core,
            &data.config.broad,
        )?;
        Ok(path)
    }
}

/// Starts the builder thread: it builds every region the broad pass
/// does not serve, and tells `control`'s waiters if it cannot.
fn start_builder(
    data: Arc<Data>,
    control: Arc<BuildControl>,
) -> Result<JoinHandle<()>, EngineError> {
    let thread = std::thread::Builder::new()
        .name("tethys-regions".into())
        .stack_size(BUILDER_STACK_BYTES)
        .spawn(move || {
            let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_builder(&data, &control)
            }));
            match run {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => control.fail(&e.to_string()),
                Err(_) => control.fail("the region builder panicked"),
            }
        })?;
    Ok(thread)
}

/// Builds the regions of `data` until all are built or `control` cancels.
fn run_builder(data: &Data, control: &BuildControl) -> Result<BuildSummary, EngineError> {
    let jobs = SessionJobs {
        data,
        regions: RegionWorld::from_inputs(
            &data.config.spec,
            &data.inputs,
            &data.crop,
            &data.broad,
            &data.config.broad,
        ),
    };
    let opts = BuildOptions {
        workers: BUILDER_WORKERS,
        min_free_bytes: MIN_FREE_BYTES,
        recheck: BUILDER_RECHECK,
    };
    crate::world::build_regions(&jobs, control, &opts, &|_| {})
}

/// The stored world of `config` under `out`, if there is one and every file
/// of it reads back: `Ok(None)` when none is stored, and the reason when what
/// is stored cannot be used.
fn reopen(
    out: &Path,
    config: &WorldConfig,
    progress: &dyn Fn(Progress),
) -> Result<Option<Stored>, String> {
    let key = config.key();
    let spec = &config.spec;
    if !WorldDirs::new(out, spec.seed, &key).root.is_dir() {
        return Ok(None);
    }
    // One report per group of files read back.
    let read = |done| {
        progress(Progress {
            stage: Stage::Reading,
            done,
            total: READ_STEPS,
        });
    };
    read(0);
    let files = WorldFiles::open(out, spec, key)
        .map_err(|e| format!("its files cannot be read: {e}"))?
        .ok_or("its broad tiles or sidecars are incomplete")?;
    read(1);
    let sidecar = |name: &str| {
        read_sidecar(&files.dirs.sidecar_path(name, &key))
            .map_err(|e| format!("its {name} sidecar cannot be read: {e}"))
    };
    let crop = Crop::from_sidecar(&sidecar(CROP_SIDECAR)?)
        .map_err(|e| format!("its crop sidecar is unusable: {e}"))?;
    read(2);
    let broad = files
        .load_broad()
        .map_err(|e| format!("its broad pass cannot be read: {e}"))?;
    read(3);
    let inputs = RegionInputs::from_sidecar(&sidecar(HISTORY_SIDECAR)?, &key)?;
    read(READ_STEPS);
    let coarse = spec.geometry.domain_coarse_cells() as usize;
    if inputs.n != coarse {
        return Err(format!(
            "its history is {0} x {0} cells, the world needs {coarse} x {coarse}",
            inputs.n
        ));
    }
    Ok(Some(Stored {
        files,
        crop,
        broad,
        inputs,
    }))
}

/// Creates the world of `config` in `out`, writes the history sidecar beside
/// its broad files, and keeps only what a session reads.
fn create(
    out: &Path,
    config: &WorldConfig,
    progress: &dyn Fn(Progress),
) -> Result<Stored, EngineError> {
    let World {
        key,
        dirs,
        history,
        crop,
        broad,
        files,
        ..
    } = create_world_reporting(out, config.clone(), progress)?;
    let inputs = RegionInputs::from_history(&config.spec, &history, &crop, &broad.spec);
    drop(history);
    let written = |done| {
        progress(Progress {
            stage: Stage::HistoryFiles,
            done,
            total: 1,
        });
    };
    written(0);
    write_sidecar(
        &dirs.sidecar_path(HISTORY_SIDECAR, &key),
        &inputs.sidecar(key),
    )?;
    written(1);
    Ok(Stored {
        files: WorldFiles::new(config.spec.clone(), key, dirs, files),
        crop,
        broad,
        inputs,
    })
}

/// The regions of `indices` whose build is done in `states` (row-major, `side` regions a row), in
/// the order given, and whether every one of them is done. A region with no state yet, queued,
/// building or failed is left out.
fn built_only(
    indices: Vec<(u32, u32)>,
    states: &[RegionState],
    side: u32,
) -> (Vec<(u32, u32)>, bool) {
    let mut exact = true;
    let built = indices
        .into_iter()
        .filter(|&(x, z)| {
            let done = states.get((z * side + x) as usize) == Some(&RegionState::Done);
            exact &= done;
            done
        })
        .collect();
    (built, exact)
}

/// Block coordinate of sample `i` of a tile along one axis: the centre of the `2^lod`-block voxel
/// `i` voxels from `origin`.
fn lod_sample(origin: i64, i: usize, lod: u32) -> i64 {
    let step = 1_i64 << lod;
    origin + i as i64 * step + step / 2
}

fn region_error(index: (u32, u32), what: &str) -> EngineError {
    EngineError::Stage {
        stage: "world",
        message: format!("region {},{}: {what}", index.0, index.1),
    }
}

/// Broad cells a spawn may be searched in, each as (column, row) of the playable broad grid,
/// best first.
#[derive(Debug, Default, PartialEq, Eq)]
struct SpawnCells {
    /// Gentle cells of continents, nearest the world centre first.
    continents: Vec<(i64, i64)>,
    /// Land cells that are not on a continent, nearest the world centre first.
    islands: Vec<(i64, i64)>,
}

/// The spawn candidates of the `n` x `n` playable broad `heights` (row-major, metres above sea level)
/// of cells `cell_blocks` wide: at most `SPAWN_CANDIDATES` of each kind, nearest the world centre
/// first, the lower row-major cell first on a tie.
///
/// The landmass census labels the land (RESEARCH Q4: only the land mask decides what a continent
/// is). A continent candidate is a labelled cell with a height of `SPAWN_MIN_M` to `SPAWN_MAX_M`
/// whose 3 x 3 neighbourhood (clamped at the edge) differs by at most `SPAWN_CELL_RANGE_M`. An
/// island candidate is any other land cell up to `SPAWN_MAX_M`.
fn spawn_cells(heights: &[f32], n: usize, cell_blocks: i64) -> SpawnCells {
    let land: Vec<bool> = heights.iter().map(|&h| h > SEA_LEVEL_M).collect();
    let never = vec![false; n * n];
    let (_, label) = census_labelled(&CensusGrid {
        w: n,
        h: n,
        cell_blocks,
        land: &land,
        continental: &never,
        rifted: &never,
        volcanoes: &[],
    });
    drop(land);
    let last = n as i64 - 1;
    let height =
        |x: i64, z: i64| heights[z.clamp(0, last) as usize * n + x.clamp(0, last) as usize];
    let mut continents = Nearest::default();
    let mut islands = Nearest::default();
    for z in 0..n as i64 {
        for x in 0..n as i64 {
            let i = z as usize * n + x as usize;
            let h = heights[i];
            if h <= SEA_LEVEL_M || h > SPAWN_MAX_M {
                continue;
            }
            // Twice the offset from the world centre to the cell's centre, in cells.
            let (dx, dz) = (2 * x + 1 - n as i64, 2 * z + 1 - n as i64);
            let key = (dx * dx + dz * dz, i);
            if label[i] == u32::MAX {
                islands.offer(key, (x, z));
                continue;
            }
            if h < SPAWN_MIN_M || !continents.wants(key) {
                continue;
            }
            let (mut low, mut high) = (h, h);
            for (nx, nz) in (-1..=1).flat_map(|oz| (-1..=1).map(move |ox| (x + ox, z + oz))) {
                let around = height(nx, nz);
                low = low.min(around);
                high = high.max(around);
            }
            if high - low <= SPAWN_CELL_RANGE_M {
                continents.offer(key, (x, z));
            }
        }
    }
    SpawnCells {
        continents: continents.cells(),
        islands: islands.cells(),
    }
}

/// The `SPAWN_CANDIDATES` best cells offered so far, smallest key first.
#[derive(Default)]
struct Nearest(Vec<((i64, usize), (i64, i64))>);

impl Nearest {
    /// Whether a cell with `key` would be kept.
    fn wants(&self, key: (i64, usize)) -> bool {
        self.0.len() < SPAWN_CANDIDATES || self.0.last().is_some_and(|&(last, _)| key < last)
    }

    fn offer(&mut self, key: (i64, usize), cell: (i64, i64)) {
        if !self.wants(key) {
            return;
        }
        let at = self.0.partition_point(|&(k, _)| k < key);
        self.0.insert(at, (key, cell));
        self.0.truncate(SPAWN_CANDIDATES);
    }

    fn cells(self) -> Vec<(i64, i64)> {
        self.0.into_iter().map(|(_, cell)| cell).collect()
    }
}

/// The block of an inner square the spawn takes: `columns` is a `side` x `side` row-major square whose
/// outer `pad` blocks are only there to measure slopes against. The block is a dry `Material::Soil`
/// column whose surface, over the blocks within `pad` of it, differs by at most `SPAWN_BLOCK_RANGE`;
/// the one nearest the inner square's centre wins, the lower row-major block on a tie. Returned as
/// (x, z) offsets inside the inner square.
fn calm_dry_block(columns: &[Column], side: i64, pad: i64) -> Option<(i64, i64)> {
    let size = side - 2 * pad;
    let at = |x: i64, z: i64| columns[((z + pad) * side + x + pad) as usize];
    let centre = size / 2;
    let mut best: Option<(i64, (i64, i64))> = None;
    for z in 0..size {
        for x in 0..size {
            let column = at(x, z);
            if column.material != Material::Soil || column.water_y != column.surface_y {
                continue;
            }
            let distance = (x - centre).pow(2) + (z - centre).pow(2);
            if best.is_some_and(|(d, _)| distance >= d) {
                continue;
            }
            let (mut low, mut high) = (column.surface_y, column.surface_y);
            for wz in z - pad..=z + pad {
                for wx in x - pad..=x + pad {
                    let surface = at(wx, wz).surface_y;
                    low = low.min(surface);
                    high = high.max(surface);
                }
            }
            if high - low <= SPAWN_BLOCK_RANGE {
                best = Some((distance, (x, z)));
            }
        }
    }
    best.map(|(_, block)| block)
}

/// The regions a warm-up of `radius` blocks around `at` waits for: those whose cores hold a detail
/// cell the blocks within `radius` read, inside the playable square and not served by the broad
/// pass, nearest `at` first (the lower row-major region first on a tie).
fn warm_regions(
    layout: &WorldLayout,
    skipped: &[bool],
    (x, z): (i64, i64),
    radius: i64,
) -> Result<Vec<(u32, u32)>, EngineError> {
    let playable = i64::from(layout.detail_cells) * DETAIL_CELL_BLOCKS;
    if !(0..=playable).contains(&radius) {
        return Err(EngineError::Param(crate::params::ParamError {
            field: "radius".to_owned(),
            message: format!("{radius} is outside 0 to the playable width {playable}"),
        }));
    }
    let side = i64::from(layout.regions_per_side);
    let core = i64::from(REGION_CORE_CELLS);
    let (x_lo, x_hi) = tap_cells(x - radius, x + radius);
    let (z_lo, z_hi) = tap_cells(z - radius, z + radius);
    if x_hi < 0 || z_hi < 0 {
        return Ok(Vec::new());
    }
    let regions = |lo: i64, hi: i64| (lo.max(0) / core)..=(hi / core).min(side - 1);
    let mut found = Vec::new();
    for rz in regions(z_lo, z_hi) {
        for rx in regions(x_lo, x_hi) {
            if skipped[(rz * side + rx) as usize] {
                continue;
            }
            // Doubled blocks from the core's centre to `at`, squared.
            let d = |r: i64, at: i64| i128::from((2 * r + 1) * REGION_CORE_BLOCKS - 2 * at);
            found.push((
                (d(rx, x).pow(2) + d(rz, z).pow(2), rz * side + rx),
                (rx as u32, rz as u32),
            ));
        }
    }
    found.sort_unstable();
    Ok(found.into_iter().map(|(_, index)| index).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heights(v: f32) -> Arc<[f32]> {
        vec![v].into()
    }

    #[test]
    fn the_lru_drops_the_least_recently_used_region() {
        let mut lru = Lru::default();
        for i in 0..LRU_REGIONS as u32 {
            lru.insert((i, 0), heights(i as f32));
        }
        // Touch region 0 so region 1 is now the oldest.
        assert!(lru.get((0, 0)).is_some());
        lru.insert((99, 0), heights(99.0));
        assert!(lru.get((1, 0)).is_none(), "the oldest region was kept");
        assert!(lru.get((0, 0)).is_some(), "a touched region was dropped");
        assert!(lru.get((99, 0)).is_some());
        assert_eq!(lru.heights.len(), LRU_REGIONS);
        assert_eq!(lru.recent.len(), LRU_REGIONS);
    }

    #[test]
    fn an_insert_that_lost_the_race_returns_the_kept_heights() {
        let mut lru = Lru::default();
        let first = lru.insert((2, 3), heights(1.0));
        let second = lru.insert((2, 3), heights(2.0));
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(lru.recent.len(), 1);
    }

    #[test]
    fn the_builder_state_counts_regions_not_served_by_the_broad_pass() {
        let states = [
            RegionState::Skipped,
            RegionState::Done,
            RegionState::Done,
            RegionState::Failed("disk".to_owned()),
            RegionState::Building,
            RegionState::Queued,
            RegionState::Skipped,
        ];
        assert_eq!(
            BuilderState::count(&states, true),
            BuilderState {
                done: 2,
                total: 5,
                failed: 1,
                queued: 2,
                paused: true,
            }
        );
        let none = BuilderState::count(&[], false);
        assert_eq!(
            (none.done, none.total, none.failed, none.queued),
            (0, 0, 0, 0)
        );
    }
    /// A square world of `n` cells at the given heights, centre cell at (n / 2, n / 2).
    fn grid(n: usize, f: impl Fn(usize, usize) -> f32) -> Vec<f32> {
        (0..n * n).map(|i| f(i % n, i / n)).collect()
    }

    /// The spawn cells by brute force: eligible (gentle, in range) cells by distance to the centre.
    fn nearest_eligible(
        heights: &[f32],
        n: usize,
        on: impl Fn(usize, usize) -> bool,
    ) -> Vec<(i64, i64)> {
        let at = |x: usize, z: usize| heights[z.min(n - 1) * n + x.min(n - 1)];
        let mut cells = Vec::new();
        for z in 0..n {
            for x in 0..n {
                let h = at(x, z);
                if !on(x, z) || !(SPAWN_MIN_M..=SPAWN_MAX_M).contains(&h) {
                    continue;
                }
                let mut seen = (h, h);
                for (dx, dz) in [
                    (-1, -1),
                    (0, -1),
                    (1, -1),
                    (-1, 0),
                    (1, 0),
                    (-1, 1),
                    (0, 1),
                    (1, 1),
                ] {
                    let nx = (x as i64 + dx).clamp(0, n as i64 - 1) as usize;
                    let nz = (z as i64 + dz).clamp(0, n as i64 - 1) as usize;
                    seen = (seen.0.min(at(nx, nz)), seen.1.max(at(nx, nz)));
                }
                if seen.1 - seen.0 > SPAWN_CELL_RANGE_M {
                    continue;
                }
                let (dx, dz) = (2 * x as i64 + 1 - n as i64, 2 * z as i64 + 1 - n as i64);
                cells.push((dx * dx + dz * dz, z * n + x, (x as i64, z as i64)));
            }
        }
        cells.sort();
        cells.into_iter().map(|(_, _, cell)| cell).collect()
    }

    /// 300 x 300 cells of 32 blocks (0.8 km): a 260 x 260 continent (43,264 km2) with a 21-cell lake at
    /// the centre, a 10 x 10 island in a corner, and sea elsewhere.
    fn continent_world() -> (Vec<f32>, usize) {
        let n = 300;
        let heights = grid(n, |x, z| {
            let (dx, dz) = (x as i64 - 150, z as i64 - 150);
            if dx * dx + dz * dz <= 100 {
                -50.0
            } else if ((40..300).contains(&x) && (20..280).contains(&z)) || (x < 10 && z < 10) {
                100.0
            } else {
                -3000.0
            }
        });
        (heights, n)
    }

    #[test]
    fn a_spawn_cell_is_gentle_land_of_a_continent_nearest_the_centre() {
        let (heights, n) = continent_world();
        let cells = spawn_cells(&heights, n, 32);
        let expected = nearest_eligible(&heights, n, |x, z| {
            (40..300).contains(&x) && (20..280).contains(&z)
        });
        assert!(!expected.is_empty());
        assert_eq!(cells.continents.len(), SPAWN_CANDIDATES);
        assert_eq!(cells.continents, expected[..SPAWN_CANDIDATES]);
        // The lake is not land, so the first cell lies beyond its 10-cell radius.
        let (x, z) = cells.continents[0];
        assert!((x - 150).pow(2) + (z - 150).pow(2) > 100, "{x},{z}");
    }

    #[test]
    fn island_land_is_a_fallback_after_the_continents() {
        let (heights, n) = continent_world();
        let cells = spawn_cells(&heights, n, 32);
        assert!(!cells.islands.is_empty());
        assert!(
            cells.islands.iter().all(|&(x, z)| x < 10 && z < 10),
            "{:?}",
            cells.islands
        );
        assert!(
            cells.continents.iter().all(|&(x, _)| x >= 40),
            "an island cell was ranked as a continent cell"
        );
    }

    #[test]
    fn a_landmass_under_the_continent_area_is_an_island() {
        // 240 x 240 cells of 0.64 km2 is 36,864 km2: under the 40,000 km2 of a continent.
        let n = 300;
        let heights = grid(n, |x, z| {
            if (30..270).contains(&x) && (30..270).contains(&z) {
                100.0
            } else {
                -3000.0
            }
        });
        let cells = spawn_cells(&heights, n, 32);
        assert!(cells.continents.is_empty());
        assert_eq!(cells.islands.len(), SPAWN_CANDIDATES);
    }

    #[test]
    fn beaches_mountains_and_steep_cells_are_not_spawn_cells() {
        let n = 300;
        let heights = grid(n, |x, z| match (x, z) {
            (150, 150) => 5.0,
            (151, 150) => 1_600.0,
            (150, 151) => 100.0,
            // A 250 m step next to (152, 152).
            (153, 152) => 350.0,
            _ if (20..290).contains(&x) && (20..290).contains(&z) => 100.0,
            _ => -3000.0,
        });
        let cells = spawn_cells(&heights, n, 32);
        for excluded in [(150, 150), (151, 150), (152, 152), (153, 152), (152, 151)] {
            assert!(
                !cells.continents.contains(&excluded),
                "{excluded:?} is not a gentle cell of normal height"
            );
        }
        let expected = nearest_eligible(&heights, n, |x, z| {
            (20..290).contains(&x) && (20..290).contains(&z)
        });
        assert_eq!(cells.continents, expected[..SPAWN_CANDIDATES]);
    }

    #[test]
    fn a_world_of_sea_has_no_spawn_cells() {
        let n = 64;
        let heights = grid(n, |_, _| -100.0);
        assert_eq!(spawn_cells(&heights, n, 32), SpawnCells::default());
    }

    /// An inner square of `size` blocks inside `pad` blocks of margin, every column `column(x, z)` in
    /// square coordinates (margin included, from `-pad`).
    fn square(size: i64, pad: i64, column: impl Fn(i64, i64) -> Column) -> Vec<Column> {
        let side = size + 2 * pad;
        (0..side * side)
            .map(|i| column(i % side - pad, i / side - pad))
            .collect()
    }

    fn soil(surface_y: i32) -> Column {
        Column {
            surface_y,
            water_y: surface_y,
            material: Material::Soil,
        }
    }

    #[test]
    fn a_flat_dry_square_spawns_at_its_centre() {
        let (size, pad) = (8, 2);
        let columns = square(size, pad, |_, _| soil(100));
        assert_eq!(calm_dry_block(&columns, size + 2 * pad, pad), Some((4, 4)));
    }

    #[test]
    fn a_slope_over_six_blocks_in_the_window_is_not_calm() {
        let (size, pad) = (8, 2);
        // 2 blocks of height per block: 8 over the 5-block window.
        let steep = square(size, pad, |x, _| soil(100 + 2 * x as i32));
        assert_eq!(calm_dry_block(&steep, size + 2 * pad, pad), None);
        // 1 block per block: 4 over the window.
        let gentle = square(size, pad, |x, _| soil(100 + x as i32));
        assert_eq!(calm_dry_block(&gentle, size + 2 * pad, pad), Some((4, 4)));
    }

    #[test]
    fn the_nearest_calm_dry_soil_block_wins_and_ties_go_to_the_lower_row() {
        let (size, pad) = (8, 2);
        let side = size + 2 * pad;
        // The centre is wet: the ring of four blocks around it ties and the lowest row wins.
        let wet = square(size, pad, |x, z| {
            if (x, z) == (4, 4) {
                Column {
                    surface_y: 100,
                    water_y: 110,
                    material: Material::Soil,
                }
            } else {
                soil(100)
            }
        });
        assert_eq!(calm_dry_block(&wet, side, pad), Some((4, 3)));
        // Sand is not soil.
        let sand = square(size, pad, |x, z| {
            if (x, z) == (4, 4) {
                Column {
                    material: Material::Sand,
                    ..soil(100)
                }
            } else {
                soil(100)
            }
        });
        assert_eq!(calm_dry_block(&sand, side, pad), Some((4, 3)));
        // A cliff at x = 6: only blocks whose window stays left of it are calm.
        let cliff = square(size, pad, |x, _| soil(if x >= 6 { 130 } else { 100 }));
        assert_eq!(calm_dry_block(&cliff, side, pad), Some((3, 4)));
    }

    fn layout() -> WorldLayout {
        let geometry = crate::params::WorldMapParams {
            world_width_blocks: 100_000,
            ..crate::params::WorldMapParams::default()
        }
        .geometry()
        .expect("a supported width");
        WorldLayout::new(&geometry)
    }

    #[test]
    fn warm_regions_are_those_the_area_reads_nearest_first() {
        let layout = layout();
        let side = layout.regions_per_side as usize;
        assert_eq!(side, 8);
        let none = vec![false; side * side];
        let core = REGION_CORE_BLOCKS;
        // Inside region (0, 0).
        let inside = warm_regions(&layout, &none, (core / 2, core / 2), 512).expect("regions");
        assert_eq!(inside, vec![(0, 0)]);
        // On the corner of four regions: all four are read, the lowest row-major first.
        let corner = warm_regions(&layout, &none, (4 * core, 4 * core), 512).expect("regions");
        assert_eq!(corner, vec![(3, 3), (4, 3), (3, 4), (4, 4)]);
        // Next to a seam in x only: two regions, the one the point is in first.
        let beside =
            warm_regions(&layout, &none, (4 * core + 100, core / 2), 512).expect("regions");
        assert_eq!(beside, vec![(4, 0), (3, 0)]);
        // The playable edge is clamped, not an error.
        let edge = warm_regions(&layout, &none, (-100, -100), 512).expect("regions");
        assert_eq!(edge, vec![(0, 0)]);
    }

    #[test]
    fn warm_regions_leave_out_what_the_broad_pass_serves() {
        let layout = layout();
        let side = layout.regions_per_side as usize;
        let mut skipped = vec![false; side * side];
        skipped[0] = true;
        let core = REGION_CORE_BLOCKS;
        assert!(
            warm_regions(&layout, &skipped, (core / 2, core / 2), 512)
                .expect("regions")
                .is_empty()
        );
        let all = warm_regions(
            &layout,
            &skipped,
            (0, 0),
            i64::from(layout.detail_cells) * 16,
        )
        .expect("the whole world");
        assert_eq!(all.len(), side * side - 1);
    }

    #[test]
    fn a_warm_radius_outside_the_playable_square_is_a_parameter_error() {
        let layout = layout();
        let none = vec![false; 64];
        let playable = i64::from(layout.detail_cells) * 16;
        for radius in [-1, playable + 1, i64::MIN, i64::MAX] {
            let refused = warm_regions(&layout, &none, (100, 100), radius);
            assert!(
                matches!(refused, Err(EngineError::Param(_))),
                "radius {radius}: {refused:?}"
            );
        }
        assert!(warm_regions(&layout, &none, (100, 100), 0).is_ok());
        assert!(warm_regions(&layout, &none, (100, 100), playable).is_ok());
    }

    #[test]
    fn a_lod_read_takes_only_the_regions_that_are_done() {
        use RegionState::{Building, Done, Failed, Queued, Skipped};
        let states = [
            Done,
            Queued,
            Building,
            Failed("disk".to_owned()),
            Skipped,
            Done,
        ];
        // A grid two regions wide: (0, 0) is Done, (1, 0) Queued, (0, 1) Building, (1, 1) Failed.
        let all = vec![(0, 0), (1, 0), (0, 1), (1, 1)];
        assert_eq!(built_only(all, &states, 2), (vec![(0, 0)], false));
        assert_eq!(built_only(vec![(0, 0)], &states, 2), (vec![(0, 0)], true));
        assert_eq!(
            built_only(vec![(1, 0), (0, 0)], &states, 2),
            (vec![(0, 0)], false)
        );
        // Nothing asked for is exact; a build that has not published its states is not done.
        assert_eq!(built_only(Vec::new(), &states, 2), (Vec::new(), true));
        assert_eq!(built_only(vec![(0, 0)], &[], 2), (Vec::new(), false));
    }

    #[test]
    fn lod_samples_sit_at_voxel_centres() {
        assert_eq!(lod_sample(100, 0, 0), 100);
        assert_eq!(lod_sample(100, 31, 0), 131);
        assert_eq!(lod_sample(100, 0, 4), 108);
        assert_eq!(lod_sample(100, 31, 4), 100 + 31 * 16 + 8);
        assert_eq!(lod_sample(-512, 1, 3), -512 + 8 + 4);
    }
}
