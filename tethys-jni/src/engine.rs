//! Per-world state behind a JNI handle.
//!
//! An [`OpenWorld`] is one finite world: created in the game process on `create`, its
//! region heights built or read by the first chunk that needs them. Handles are ids in a
//! registry, never pointers: an unknown, stale or zero id is an error and an in-flight
//! call holds its own `Arc`, so `destroy` cannot free a world under it.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use tethys_engine::column::{Column, Material};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::EngineError;
use tethys_engine::world::WorldConfig;
use tethys_engine::world::session::OpenWorld;
use tethys_engine::{ENGINE_VERSION, SCHEMA_VERSION, hex};

use crate::error::BridgeError;

/// Columns in one chunk.
pub(crate) const CHUNK_COLUMNS: usize = 256;

/// File in the cache directory that pins the world the save was created with.
const WORLD_PIN: &str = "world.pin";

/// First line of the pin file; bump when the pin layout changes.
const WORLD_PIN_HEADER: &str = "tethys world pin v2";

/// Override sections the finite world reads; anything else is a typo.
const OVERRIDE_SECTIONS: [&str; 5] = ["world_map", "tectonics", "crust", "uplift", "relief"];

/// The columns of one chunk, indexed `(z & 15) * 16 + (x & 15)`.
pub(crate) struct ChunkColumns {
    pub(crate) surface_y: [i32; CHUNK_COLUMNS],
    pub(crate) water_y: [i32; CHUNK_COLUMNS],
    pub(crate) material: [i8; CHUNK_COLUMNS],
}

impl ChunkColumns {
    /// The three planes of a chunk's 256 `columns`.
    ///
    /// # Panics
    ///
    /// If `columns` does not hold [`CHUNK_COLUMNS`] columns.
    pub(crate) fn new(columns: &[Column]) -> Self {
        assert_eq!(columns.len(), CHUNK_COLUMNS, "a chunk has 256 columns");
        let mut chunk = ChunkColumns {
            surface_y: [0; CHUNK_COLUMNS],
            water_y: [0; CHUNK_COLUMNS],
            material: [0; CHUNK_COLUMNS],
        };
        for (i, column) in columns.iter().enumerate() {
            chunk.surface_y[i] = column.surface_y;
            chunk.water_y[i] = column.water_y;
            chunk.material[i] = material_code(column.material);
        }
        chunk
    }
}

/// Material codes are 1..=3, so they fit a Java `byte`.
fn material_code(material: Material) -> i8 {
    i8::try_from(material.code()).expect("material codes are 1..=3")
}

/// Parses and checks `overrides_json`, then checks or writes `out_dir/world.pin` for the
/// world it names. Cheap: nothing is simulated, so a bad world fails here and not at the
/// first chunk.
pub(crate) fn prepare(
    seed: u64,
    out_dir: &Path,
    overrides_json: &str,
) -> Result<Overrides, BridgeError> {
    let overrides = Overrides::from_json_bytes(overrides_json.as_bytes())?;
    overrides.check_sections(&OVERRIDE_SECTIONS)?;
    let key = WorldConfig::resolve(seed, &overrides)?.key();
    std::fs::create_dir_all(out_dir).map_err(EngineError::Io)?;
    check_or_write_pin(&out_dir.join(WORLD_PIN), &pin_text(seed, &key))?;
    Ok(overrides)
}

/// The pin file text: engine and schema versions, the seed and the world key.
fn pin_text(seed: u64, key: &[u8; 32]) -> String {
    format!(
        "{WORLD_PIN_HEADER}\nengine {ENGINE_VERSION}\nschema {SCHEMA_VERSION}\nseed {seed}\nworld_key {}\n",
        hex(key)
    )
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
            detail: "this save was created with a different seed, world or engine version; \
                     restore what it pins (refusing to build it again under new keys)"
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

/// Worlds by handle. A handle is only ever an id issued by [`register`].
static WORLDS: RwLock<BTreeMap<i64, Arc<OpenWorld>>> = RwLock::new(BTreeMap::new());

/// The next handle to issue; 0 is never issued.
static NEXT_HANDLE: AtomicI64 = AtomicI64::new(1);

/// Stores `world` and returns its new handle.
pub(crate) fn register(world: OpenWorld) -> Result<i64, BridgeError> {
    let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    WORLDS
        .write()
        .map_err(|_| BridgeError::Poisoned("engine registry"))?
        .insert(handle, Arc::new(world));
    Ok(handle)
}

/// The world for `handle`; the registry lock is released before the caller works.
pub(crate) fn lookup(handle: i64) -> Result<Arc<OpenWorld>, BridgeError> {
    WORLDS
        .read()
        .map_err(|_| BridgeError::Poisoned("engine registry"))?
        .get(&handle)
        .map(Arc::clone)
        .ok_or(BridgeError::UnknownHandle(handle))
}

/// Removes `handle` and stops its region builder: a call waiting on a region gets an error and
/// calls already holding the world finish normally. The world is dropped, and its builder joined,
/// after the registry lock is released, so other worlds' lookups never wait for the join.
pub(crate) fn unregister(handle: i64) -> Result<(), BridgeError> {
    let world = WORLDS
        .write()
        .map_err(|_| BridgeError::Poisoned("engine registry"))?
        .remove(&handle)
        .ok_or(BridgeError::UnknownHandle(handle))?;
    world.cancel_builder();
    drop(world);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tethys_engine::determinism::hash_tree;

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

    #[test]
    fn world_pin_is_written_accepted_and_refuses_another_world() {
        let dir = TempDir::new("world-pin");
        prepare(1, &dir.0, "{}").expect("first create writes the pin");
        let pin = std::fs::read_to_string(dir.0.join(WORLD_PIN)).expect("pin file");
        assert!(pin.starts_with(&format!("{WORLD_PIN_HEADER}\n")), "{pin}");
        assert!(pin.contains("\nseed 1\nworld_key "), "{pin}");
        prepare(1, &dir.0, "{}").expect("the same world is accepted");

        let before = hash_tree(&dir.0).expect("hash before");
        let other_width = r#"{"world_map":{"world_width_blocks":100000}}"#;
        let refused = prepare(1, &dir.0, other_width).expect_err("another world key is refused");
        assert!(matches!(refused, BridgeError::WorldPin { .. }), "{refused}");
        assert!(refused.to_string().contains("world.pin"), "{refused}");
        let refused = prepare(2, &dir.0, "{}").expect_err("another seed is refused");
        assert!(matches!(refused, BridgeError::WorldPin { .. }), "{refused}");
        assert_eq!(hash_tree(&dir.0).expect("hash after"), before);
    }

    #[test]
    fn an_unknown_override_section_fails_before_the_pin_is_written() {
        let dir = TempDir::new("bad-section");
        let refused = prepare(1, &dir.0, r#"{"wrold_map":{}}"#).expect_err("a typo");
        assert!(matches!(refused, BridgeError::Engine(_)), "{refused}");
        assert!(!dir.0.join(WORLD_PIN).exists());
    }

    #[test]
    fn unknown_handles_are_errors() {
        for handle in [0, -5, i64::MAX] {
            let Err(error) = lookup(handle) else {
                panic!("handle {handle} was never issued");
            };
            assert!(matches!(error, BridgeError::UnknownHandle(h) if h == handle));
            assert!(error.to_string().contains("unknown engine handle"));
            assert!(matches!(
                unregister(handle),
                Err(BridgeError::UnknownHandle(h)) if h == handle
            ));
        }
    }
}
