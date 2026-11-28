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
//! a chunk's columns are the same whenever it is generated (D-02). The thread
//! that needs a region builds it, under that region's slot, so two threads
//! never build one region twice and no thread waits on another's build.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use crate::column::{Column, ColumnSettings, Material, Spawn, ocean_column};
use crate::params::{DETAIL_CELL_BLOCKS, Overrides, REGION_CORE_CELLS};
use crate::pipeline::{EngineError, WorldDirs, read_sidecar, write_sidecar};
use crate::stages::broad::Broad;
use crate::stages::region::{RegionWorld, write_region};
use crate::world::cut::{CROP_SIDECAR, Crop};
use crate::world::files::WorldFiles;
use crate::world::inputs::{HISTORY_SIDECAR, RegionInputs};
use crate::world::sample::{BroadGrid, DetailSource, WorldLayout, tap_cells, world_column};
use crate::world::{World, WorldConfig, create_world};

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

/// One finite world, read from `out` or created there, and ready to answer
/// columns.
pub struct OpenWorld {
    config: WorldConfig,
    files: WorldFiles,
    crop: Crop,
    broad: Broad,
    inputs: RegionInputs,
    layout: WorldLayout,
    settings: ColumnSettings,
    /// Whether each region is never built (the broad pass serves it), row-major.
    skipped: Vec<bool>,
    slots: Mutex<BTreeMap<(u32, u32), Slot>>,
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
    /// history and broad pass, on every core). Regions are built when a column
    /// needs them. `log` is told why a stored world was
    /// not used.
    ///
    /// # Errors
    ///
    /// Bad settings or overrides, or a failure while creating the world.
    pub fn open(
        out: &Path,
        seed: u64,
        overrides: &Overrides,
        settings: ColumnSettings,
        log: &dyn Fn(&str),
    ) -> Result<OpenWorld, EngineError> {
        settings.validate()?;
        let config = WorldConfig::resolve(seed, overrides)?;
        crate::par::set_threads(
            std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get),
        );
        let stored = match reopen(out, &config) {
            Ok(Some(stored)) => stored,
            Ok(None) => create(out, &config)?,
            Err(reason) => {
                log(&format!(
                    "seed {seed}: stored world not used ({reason}); creating it again"
                ));
                create(out, &config)?
            }
        };
        let layout = WorldLayout::new(&config.spec.geometry);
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
        Ok(OpenWorld {
            config,
            files,
            crop,
            broad,
            inputs,
            layout,
            settings,
            skipped,
            slots: Mutex::new(BTreeMap::new()),
        })
    }

    /// Blocks along the playable square's side.
    fn playable_blocks(&self) -> i64 {
        i64::from(self.layout.detail_cells) * DETAIL_CELL_BLOCKS
    }

    fn broad_grid(&self) -> BroadGrid<'_> {
        BroadGrid::new(&self.layout, &self.broad.height, false)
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
        if !self.files.region_built(index) {
            self.build_region(index)?;
        }
        let Some(values) = self.files.load_region_height(index)? else {
            return Err(region_error(index, "its file is missing after the build"));
        };
        let heights: Arc<[f32]> = values.into();
        *loaded = Some(Arc::clone(&heights));
        Ok(heights)
    }

    /// Builds region `index` and writes its file at its keyed path.
    fn build_region(&self, index: (u32, u32)) -> Result<(), EngineError> {
        let spec = &self.config.spec;
        let core = RegionWorld::from_inputs(
            spec,
            &self.inputs,
            &self.crop,
            &self.broad,
            &self.config.broad,
        )
        .region(index);
        write_region(
            &self.files.dirs,
            self.files.region_key(index),
            spec,
            index,
            &core,
            &self.config.broad,
        )?;
        Ok(())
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
        let geometry = &self.config.spec.geometry;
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
                self.config.spec.seed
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

/// The stored world of `config` under `out`, if there is one and every file
/// of it reads back: `Ok(None)` when none is stored, and the reason when what
/// is stored cannot be used.
fn reopen(out: &Path, config: &WorldConfig) -> Result<Option<Stored>, String> {
    let key = config.key();
    let spec = &config.spec;
    if !WorldDirs::new(out, spec.seed, &key).root.is_dir() {
        return Ok(None);
    }
    let files = WorldFiles::open(out, spec, key)
        .map_err(|e| format!("its files cannot be read: {e}"))?
        .ok_or("its broad tiles or sidecars are incomplete")?;
    let sidecar = |name: &str| {
        read_sidecar(&files.dirs.sidecar_path(name, &key))
            .map_err(|e| format!("its {name} sidecar cannot be read: {e}"))
    };
    let crop = Crop::from_sidecar(&sidecar(CROP_SIDECAR)?)
        .map_err(|e| format!("its crop sidecar is unusable: {e}"))?;
    let broad = files
        .load_broad()
        .map_err(|e| format!("its broad pass cannot be read: {e}"))?;
    let inputs = RegionInputs::from_sidecar(&sidecar(HISTORY_SIDECAR)?, &key)?;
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
fn create(out: &Path, config: &WorldConfig) -> Result<Stored, EngineError> {
    let World {
        key,
        dirs,
        history,
        crop,
        broad,
        files,
        ..
    } = create_world(out, config.clone())?;
    let inputs = RegionInputs::from_history(&config.spec, &history, &crop, &broad.spec);
    drop(history);
    write_sidecar(
        &dirs.sidecar_path(HISTORY_SIDECAR, &key),
        &inputs.sidecar(key),
    )?;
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
