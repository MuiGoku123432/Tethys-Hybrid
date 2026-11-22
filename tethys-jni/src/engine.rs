//! Per-world engine state behind a JNI handle.
//!
//! An [`Engine`] owns one world's resolved parameters and the loaded continents. A
//! continent is simulated, or read from the content-addressed map-file cache, by the
//! first call that needs it (D-11); the engine keeps only its `relief/height`. Handles
//! are ids in a registry, never pointers: an unknown, stale or zero id is an error and
//! an in-flight call holds its own `Arc`, so `destroy` cannot free an engine under it.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use tethys_engine::column::{
    self, Column, ColumnSettings, ContinentColumns, Material, Spawn, column_at, covering_continent,
    ocean_column,
};
use tethys_engine::params::{Overrides, WorldParams, resolve_section};
use tethys_engine::pipeline::EngineError;
use tethys_engine::stages::PIPELINE;

use crate::error::BridgeError;

/// Blocks along one chunk edge.
const CHUNK_EDGE: i64 = 16;

/// Columns in one chunk.
pub(crate) const CHUNK_COLUMNS: usize = 256;

/// One continent's load slot: the mutex serialises the first simulation of that continent.
type Slot = Arc<Mutex<Option<Arc<ContinentColumns>>>>;

/// The columns of one chunk, indexed `(z & 15) * 16 + (x & 15)`.
pub(crate) struct ChunkColumns {
    pub(crate) surface_y: [i32; CHUNK_COLUMNS],
    pub(crate) water_y: [i32; CHUNK_COLUMNS],
    pub(crate) material: [i8; CHUNK_COLUMNS],
}

/// One world: resolved parameters plus the continents loaded so far.
#[derive(Debug)]
pub(crate) struct Engine {
    seed: u64,
    out_dir: PathBuf,
    overrides: Overrides,
    world: WorldParams,
    settings: ColumnSettings,
    continents: RwLock<BTreeMap<(i32, i32), Slot>>,
    simulations: AtomicU64,
}

impl Engine {
    /// Resolves and validates the world, then checks or writes `out_dir/world.pin`.
    pub(crate) fn new(
        seed: u64,
        out_dir: PathBuf,
        overrides_json: &str,
        settings: ColumnSettings,
    ) -> Result<Self, BridgeError> {
        let overrides = Overrides::from_json_bytes(overrides_json.as_bytes())?;
        // note: the same resolution as `pipeline::generate`; a second copy, kept inline so a
        // bad world fails at `create` and not at the first chunk.
        let allowed: Vec<&str> = std::iter::once("world")
            .chain(PIPELINE.iter().map(|s| s.name()))
            .collect();
        overrides.check_sections(&allowed)?;
        let (world, _): (WorldParams, Vec<u8>) =
            resolve_section(overrides.section("world"), "world")?;
        world.validate()?;
        settings.validate()?;

        std::fs::create_dir_all(&out_dir).map_err(EngineError::Io)?;

        Ok(Self {
            seed,
            out_dir,
            overrides,
            world,
            settings,
            continents: RwLock::new(BTreeMap::new()),
            simulations: AtomicU64::new(0),
        })
    }

    /// Loaded continent `k`, simulating it (or reading its cache) on first need. A failed
    /// load is returned and not cached, since a disk error can be transient.
    fn continent(&self, k: (i32, i32)) -> Result<Arc<ContinentColumns>, BridgeError> {
        let known = self
            .continents
            .read()
            .map_err(|_| BridgeError::Poisoned("continent map"))?
            .get(&k)
            .map(Arc::clone);
        let slot = match known {
            Some(slot) => slot,
            None => Arc::clone(
                self.continents
                    .write()
                    .map_err(|_| BridgeError::Poisoned("continent map"))?
                    .entry(k)
                    .or_default(),
            ),
        };
        let mut loaded = slot
            .lock()
            .map_err(|_| BridgeError::Poisoned("continent slot"))?;
        if let Some(continent) = loaded.as_ref() {
            return Ok(Arc::clone(continent));
        }
        let continent = Arc::new(ContinentColumns::load(
            self.seed,
            k,
            &self.overrides,
            &self.out_dir,
        )?);
        self.simulations.fetch_add(1, Ordering::Relaxed);
        *loaded = Some(Arc::clone(&continent));
        Ok(continent)
    }

    /// The column at block `(x, z)`: the covering continent's, else open ocean (no simulation).
    pub(crate) fn column(&self, x: i64, z: i64) -> Result<Column, BridgeError> {
        let Some(k) = covering_continent(self.seed, x, z, &self.world) else {
            return Ok(ocean_column(&self.settings));
        };
        let continent = self.continent(k)?;
        Ok(column_at(&continent, x, z, &self.settings))
    }

    /// All 256 columns of chunk `(cx, cz)`.
    pub(crate) fn fill_chunk(&self, cx: i32, cz: i32) -> Result<ChunkColumns, BridgeError> {
        let mut chunk = ChunkColumns {
            surface_y: [0; CHUNK_COLUMNS],
            water_y: [0; CHUNK_COLUMNS],
            material: [0; CHUNK_COLUMNS],
        };
        for lz in 0..CHUNK_EDGE {
            for lx in 0..CHUNK_EDGE {
                let x = i64::from(cx) * CHUNK_EDGE + lx;
                let z = i64::from(cz) * CHUNK_EDGE + lz;
                let column = self.column(x, z)?;
                let index = usize::try_from(lz * CHUNK_EDGE + lx).expect("index is 0..=255");
                chunk.surface_y[index] = column.surface_y;
                chunk.water_y[index] = column.water_y;
                chunk.material[index] = material_code(column.material);
            }
        }
        Ok(chunk)
    }

    /// The world spawn on continent (0, 0); that continent is loaded if it is not yet.
    pub(crate) fn find_spawn(&self) -> Result<Spawn, BridgeError> {
        let continent = self.continent((0, 0))?;
        column::find_spawn(&continent, &self.settings).ok_or_else(|| {
            BridgeError::Engine(EngineError::Stage {
                stage: "column",
                message: "continent (0, 0) has no dry land".into(),
            })
        })
    }
}

/// Material codes are 1..=3, so they fit a Java `byte`.
fn material_code(material: Material) -> i8 {
    i8::try_from(material.code()).expect("material codes are 1..=3")
}

/// Engines by handle. A handle is only ever an id issued by [`register`].
static ENGINES: RwLock<BTreeMap<i64, Arc<Engine>>> = RwLock::new(BTreeMap::new());

/// The next handle to issue; 0 is never issued.
static NEXT_HANDLE: AtomicI64 = AtomicI64::new(1);

/// Stores `engine` and returns its new handle.
pub(crate) fn register(engine: Engine) -> Result<i64, BridgeError> {
    let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    ENGINES
        .write()
        .map_err(|_| BridgeError::Poisoned("engine registry"))?
        .insert(handle, Arc::new(engine));
    Ok(handle)
}

/// The engine for `handle`; the registry lock is released before the caller works.
pub(crate) fn lookup(handle: i64) -> Result<Arc<Engine>, BridgeError> {
    ENGINES
        .read()
        .map_err(|_| BridgeError::Poisoned("engine registry"))?
        .get(&handle)
        .map(Arc::clone)
        .ok_or(BridgeError::UnknownHandle(handle))
}

/// Removes `handle`; calls already holding the engine finish normally.
pub(crate) fn unregister(handle: i64) -> Result<(), BridgeError> {
    ENGINES
        .write()
        .map_err(|_| BridgeError::Poisoned("engine registry"))?
        .remove(&handle)
        .map(drop)
        .ok_or(BridgeError::UnknownHandle(handle))
}
