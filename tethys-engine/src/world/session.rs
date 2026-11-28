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
use crate::params::{DETAIL_CELL_BLOCKS, Overrides, REGION_CORE_CELLS};
use crate::pipeline::{EngineError, WorldDirs, read_sidecar, write_sidecar};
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

/// Broad heights, in metres above sea level, a spawn cell may have: land that is
/// not yet mountain.
const SPAWN_HEIGHT_M: std::ops::RangeInclusive<f32> = 20.0..=1500.0;

/// Cells tried for a spawn before giving up.
const SPAWN_CELLS_TRIED: usize = 16;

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
        let Some(values) = self.data.files.load_region_height(index)? else {
            return Err(region_error(index, "its file is missing after the build"));
        };
        let heights: Arc<[f32]> = values.into();
        Ok(self.lru().insert(index, heights))
    }

    fn lru(&self) -> MutexGuard<'_, Lru> {
        self.lru.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The loaded core heights of every region that holds a detail cell in the
    /// given inclusive ranges, in playable detail cells, waiting for the
    /// builder to build each that is not built yet. Regions the broad pass
    /// serves are left out, as in the viewer.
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
                if !self.data.skipped[(rz * side + rx) as usize] {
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
        let geometry = &self.data.config.spec.geometry;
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
                self.data.config.spec.seed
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

fn region_error(index: (u32, u32), what: &str) -> EngineError {
    EngineError::Stage {
        stage: "world",
        message: format!("region {},{}: {what}", index.0, index.1),
    }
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
}
