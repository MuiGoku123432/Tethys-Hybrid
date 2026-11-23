//! Per-world engine state behind a JNI handle.
//!
//! An [`Engine`] owns one world's resolved parameters and the loaded continents. A
//! continent is simulated, or read from the content-addressed map-file cache, by the
//! first call that needs it (D-11); the engine keeps only its `relief/height`. Handles
//! are ids in a registry, never pointers: an unknown, stale or zero id is an error and
//! an in-flight call holds its own `Arc`, so `destroy` cannot free an engine under it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use tethys_engine::column::{
    self, Column, ColumnSettings, ContinentColumns, Material, Spawn, column_at, covering_continent,
    ocean_column,
};
use tethys_engine::params::{Overrides, WorldParams, resolve_section};
use tethys_engine::pipeline::EngineError;
use tethys_engine::stages::PIPELINE;
use tethys_engine::{ENGINE_VERSION, SCHEMA_VERSION};

use crate::error::BridgeError;

/// Blocks along one chunk edge.
const CHUNK_EDGE: i64 = 16;

/// Columns in one chunk.
pub(crate) const CHUNK_COLUMNS: usize = 256;

/// File in the cache directory that pins the settings the world was generated with.
const WORLD_PIN: &str = "world.pin";

/// First line of the pin file; bump when the pin layout changes.
const WORLD_PIN_HEADER: &str = "tethys world pin v1";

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
        let (world, world_bytes): (WorldParams, Vec<u8>) =
            resolve_section(overrides.section("world"), "world")?;
        world.validate()?;
        settings.validate()?;

        std::fs::create_dir_all(&out_dir).map_err(EngineError::Io)?;
        let pin = pin_text(seed, &world_bytes, &overrides)?;
        check_or_write_pin(&out_dir.join(WORLD_PIN), &pin)?;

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

    /// How many continents this engine has simulated or loaded from disk.
    #[cfg(test)]
    pub(crate) fn simulations(&self) -> u64 {
        self.simulations.load(Ordering::Relaxed)
    }
}

/// Material codes are 1..=3, so they fit a Java `byte`.
fn material_code(material: Material) -> i8 {
    i8::try_from(material.code()).expect("material codes are 1..=3")
}

/// The pin file text: engine and schema versions, seed, resolved world parameters and
/// every stage's name, code version and resolved parameters.
fn pin_text(seed: u64, world_bytes: &[u8], overrides: &Overrides) -> Result<String, BridgeError> {
    let mut lines = vec![
        WORLD_PIN_HEADER.to_owned(),
        format!("engine {ENGINE_VERSION}"),
        format!("schema {SCHEMA_VERSION}"),
        format!("seed {seed}"),
        format!("world {}", String::from_utf8_lossy(world_bytes)),
    ];
    for stage in PIPELINE {
        let params = stage.resolve_params(overrides.section(stage.name()))?;
        lines.push(format!(
            "stage {} {} {}",
            stage.name(),
            stage.code_version(),
            String::from_utf8_lossy(&params)
        ));
    }
    lines.push(String::new());
    Ok(lines.join("\n"))
}

/// Disambiguates temp files of concurrent pin writes inside one process.
static PIN_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Accepts an identical pin, refuses a different one, and writes an absent one. No other
/// file in the cache is ever touched here.
fn check_or_write_pin(path: &Path, text: &str) -> Result<(), BridgeError> {
    match std::fs::read(path) {
        Ok(existing) if existing == text.as_bytes() => Ok(()),
        Ok(_) => Err(BridgeError::WorldPin {
            path: path.to_owned(),
            detail: "this world was generated with different engine settings; restore the \
                     engine version and parameters it pins (refusing to re-simulate under \
                     new keys)"
                .into(),
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // note: `tethys_engine::write_atomic` is crate-private; same temp file plus rename.
            let tmp = path.with_extension(format!(
                "tmp-{}-{}",
                std::process::id(),
                PIN_TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let written = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path));
            if let Err(e) = written {
                let _ = std::fs::remove_file(&tmp);
                return Err(EngineError::Io(e).into());
            }
            Ok(())
        }
        Err(e) => Err(EngineError::Io(e).into()),
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use tethys_engine::continent::continent_spec;
    use tethys_engine::determinism::hash_tree;

    const SMALL_WORLD: &str = r#"{"world":{"size_min_blocks":8192,"size_max_blocks":8192}}"#;

    /// A fresh directory under the system temp dir, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("tethys-jni-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn engine(seed: u64, dir: &TempDir, overrides: &str) -> Result<Engine, BridgeError> {
        Engine::new(seed, dir.0.clone(), overrides, ColumnSettings::default())
    }

    fn world(overrides: &str) -> WorldParams {
        let overrides = Overrides::from_json_bytes(overrides.as_bytes()).expect("valid overrides");
        resolve_section(overrides.section("world"), "world")
            .expect("valid world")
            .0
    }

    #[test]
    fn one_simulation_when_two_threads_touch_a_continent() {
        let dir = TempDir::new("two-threads");
        let engine = engine(1, &dir, SMALL_WORLD).expect("engine");
        let spec = continent_spec(1, (0, 0), &world(SMALL_WORLD));
        let (x, z) = (spec.origin_x + 2048, spec.origin_z + 2048);
        let (a, b) = std::thread::scope(|scope| {
            let first = scope.spawn(|| engine.column(x, z));
            let second = scope.spawn(|| engine.column(x, z));
            (
                first.join().expect("first thread").expect("column"),
                second.join().expect("second thread").expect("column"),
            )
        });
        assert_eq!(a, b);
        assert_eq!(engine.simulations(), 1);
    }

    #[test]
    fn domain_edge_chunk_mixes_ocean_and_relief() {
        let dir = TempDir::new("domain-edge");
        let params = world(SMALL_WORLD);
        // A seed whose continent origin is not chunk-aligned, so the origin chunk straddles
        // the domain edge on both axes.
        let (seed, spec) = (1..64)
            .map(|seed| (seed, continent_spec(seed, (0, 0), &params)))
            .find(|(_, s)| s.origin_x % CHUNK_EDGE != 0 && s.origin_z % CHUNK_EDGE != 0)
            .expect("a seed with an unaligned origin");
        let engine = engine(seed, &dir, SMALL_WORLD).expect("engine");
        let cx = i32::try_from(spec.origin_x.div_euclid(CHUNK_EDGE)).expect("chunk x");
        let cz = i32::try_from(spec.origin_z.div_euclid(CHUNK_EDGE)).expect("chunk z");
        let chunk = engine.fill_chunk(cx, cz).expect("chunk");

        let overrides = Overrides::from_json_bytes(SMALL_WORLD.as_bytes()).expect("overrides");
        let continent = ContinentColumns::load(seed, (0, 0), &overrides, &dir.0).expect("load");
        let settings = ColumnSettings::default();
        let (mut outside, mut inside) = (0, 0);
        for lz in 0..CHUNK_EDGE {
            for lx in 0..CHUNK_EDGE {
                let x = i64::from(cx) * CHUNK_EDGE + lx;
                let z = i64::from(cz) * CHUNK_EDGE + lz;
                let expected = if x < spec.origin_x || z < spec.origin_z {
                    outside += 1;
                    ocean_column(&settings)
                } else {
                    inside += 1;
                    column_at(&continent, x, z, &settings)
                };
                let index = usize::try_from(lz * CHUNK_EDGE + lx).expect("index");
                assert_eq!(
                    chunk.surface_y[index], expected.surface_y,
                    "block ({x}, {z})"
                );
                assert_eq!(chunk.water_y[index], expected.water_y, "block ({x}, {z})");
                assert_eq!(
                    chunk.material[index],
                    material_code(expected.material),
                    "block ({x}, {z})"
                );
            }
        }
        assert!(
            outside > 0 && inside > 0,
            "outside {outside}, inside {inside}"
        );
    }

    #[test]
    fn world_pin_refuses_changed_parameters() {
        let dir = TempDir::new("world-pin");
        engine(1, &dir, "{}").expect("first create writes the pin");
        assert!(dir.0.join(WORLD_PIN).is_file());
        engine(1, &dir, "{}").expect("same settings are accepted");

        let before = hash_tree(&dir.0).expect("hash before");
        let refused = engine(1, &dir, r#"{"world":{"metres_per_block":60}}"#)
            .expect_err("changed parameters are refused");
        assert!(matches!(refused, BridgeError::WorldPin { .. }), "{refused}");
        assert!(refused.to_string().contains("world.pin"), "{refused}");
        assert_eq!(hash_tree(&dir.0).expect("hash after"), before);
    }

    #[test]
    fn unknown_handles_are_errors_and_destroy_keeps_in_flight_engines() {
        for handle in [0, -5, i64::MAX] {
            let error = lookup(handle).expect_err("never issued");
            assert!(matches!(error, BridgeError::UnknownHandle(h) if h == handle));
            assert!(error.to_string().contains("unknown engine handle"));
        }

        let dir = TempDir::new("handles");
        let handle = register(engine(1, &dir, "{}").expect("engine")).expect("register");
        let held = lookup(handle).expect("issued");
        unregister(handle).expect("destroy");
        assert!(matches!(lookup(handle), Err(BridgeError::UnknownHandle(_))));
        assert!(matches!(
            unregister(handle),
            Err(BridgeError::UnknownHandle(_))
        ));
        // Block (0, 0) lies outside every domain, so this needs no simulation.
        let column = held.column(0, 0).expect("in-flight call survives destroy");
        assert_eq!(column, ocean_column(&ColumnSettings::default()));
    }
}
