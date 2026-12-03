//! Per-world state behind a JNI handle.
//!
//! An [`OpenWorld`] is one finite world: created in the game process on `create`, its
//! region heights built or read by the first chunk that needs them. Handles are ids in a
//! registry, never pointers: an unknown, stale or zero id is an error and an in-flight
//! call holds its own `Arc`, so `destroy` cannot free a world under it.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

use tethys_engine::column::{Column, Material};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::EngineError;
use tethys_engine::world::session::OpenWorld;
use tethys_engine::world::{Progress, WorldConfig};
use tethys_engine::{ENGINE_VERSION, SCHEMA_VERSION, hex};

use crate::error::BridgeError;

/// Columns in one chunk.
pub(crate) const CHUNK_COLUMNS: usize = 256;

/// File in the cache directory that pins the world the save was created with.
const WORLD_PIN: &str = "world.pin";

/// First line of the pin file; bump when the pin layout changes.
const WORLD_PIN_HEADER: &str = "tethys world pin v2";

/// First line of the pin of a save made by the per-continent Tethys, which this version refuses.
const OLD_WORLD_PIN_HEADER: &str = "tethys world pin v1";

/// Override sections the finite world reads; anything else is a typo.
const OVERRIDE_SECTIONS: [&str; 7] = [
    "world_map",
    "tectonics",
    "physical",
    "history",
    "crust",
    "uplift",
    "relief",
];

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

/// Accepts an identical pin, refuses a different one (a per-continent save as `OldSave`), and
/// writes an absent one. No other file in the cache is ever touched here.
fn check_or_write_pin(path: &Path, text: &str) -> Result<(), BridgeError> {
    match std::fs::read(path) {
        Ok(existing) if existing == text.as_bytes() => Ok(()),
        // Before any write or creation: an old save is left exactly as it is.
        Ok(existing)
            if existing.split(|&b| b == b'\n').next() == Some(OLD_WORLD_PIN_HEADER.as_bytes()) =>
        {
            Err(BridgeError::OldSave {
                path: path.to_owned(),
            })
        }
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

/// Stage id of the world open now (0 before its first report).
static PROGRESS_STAGE: AtomicU32 = AtomicU32::new(0);

/// Overall percent of the world open now.
static PROGRESS_PERCENT: AtomicU32 = AtomicU32::new(0);

/// Whether a world open is running.
static PROGRESS_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Records how far the world open is. Process-wide: one world opens at a time, and the loading
/// screen polls these atomics through the `progress` export.
pub(crate) fn report(p: Progress) {
    PROGRESS_STAGE.store(p.stage.code(), Ordering::Relaxed);
    PROGRESS_PERCENT.store(p.percent(), Ordering::Relaxed);
}

/// The progress the `progress` export hands to Java: stage, percent, and 1 while an open runs.
pub(crate) fn progress() -> [i64; 3] {
    [
        i64::from(PROGRESS_STAGE.load(Ordering::Relaxed)),
        i64::from(PROGRESS_PERCENT.load(Ordering::Relaxed)),
        i64::from(PROGRESS_ACTIVE.load(Ordering::Relaxed)),
    ]
}

/// Marks a world open as running for as long as it lives. Dropping it, on success, on an error
/// and on an unwinding panic alike, clears the flag, so a failed creation never leaves a stale
/// percent on the loading screen.
pub(crate) struct ActiveGuard;

impl ActiveGuard {
    /// Starts at stage 0, 0 percent, active.
    pub(crate) fn new() -> Self {
        PROGRESS_STAGE.store(0, Ordering::Relaxed);
        PROGRESS_PERCENT.store(0, Ordering::Relaxed);
        PROGRESS_ACTIVE.store(true, Ordering::Relaxed);
        ActiveGuard
    }
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        PROGRESS_ACTIVE.store(false, Ordering::Relaxed);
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
    use tethys_engine::world::Stage;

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
    fn physical_overrides_pass_the_section_check() {
        use tethys_engine::stages::tectonics::Rules;
        let overrides =
            Overrides::from_json_bytes(br#"{"physical":{"rules":"kinematic"}}"#).expect("parses");
        overrides
            .check_sections(&OVERRIDE_SECTIONS)
            .expect("the physical section is allowed");
        let config = WorldConfig::resolve(1, &overrides).expect("resolves");
        assert_eq!(config.physical.rules, Rules::Kinematic);
        let typo =
            Overrides::from_json_bytes(br#"{"physcal":{"rules":"kinematic"}}"#).expect("parses");
        assert!(typo.check_sections(&OVERRIDE_SECTIONS).is_err());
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
    fn a_per_tile_pin_is_refused_as_an_old_save_and_the_save_is_untouched() {
        let dir = TempDir::new("old-save");
        std::fs::create_dir_all(&dir.0).expect("save dir");
        let pin = dir.0.join(WORLD_PIN);
        std::fs::write(&pin, "tethys world pin v1\nengine 0.1.0\nseed 1\n").expect("v1 pin");
        std::fs::create_dir_all(dir.0.join("regions")).expect("a save directory");
        std::fs::write(dir.0.join("regions").join("r.tmap"), b"tile").expect("a save file");
        let before = hash_tree(&dir.0).expect("hash before");
        let refused = prepare(1, &dir.0, "{}").expect_err("a v1 pin is an old save");
        assert!(
            matches!(&refused, BridgeError::OldSave { path } if path.ends_with(WORLD_PIN)),
            "{refused}"
        );
        assert!(refused.to_string().contains("world.pin"), "{refused}");
        assert_eq!(hash_tree(&dir.0).expect("hash after"), before);
    }

    #[test]
    fn a_v2_pin_of_another_world_is_a_pin_mismatch_not_an_old_save() {
        let dir = TempDir::new("other-key");
        std::fs::create_dir_all(&dir.0).expect("save dir");
        let other = format!(
            "{WORLD_PIN_HEADER}\nengine 0.1.0\nschema 1\nseed 1\nworld_key {}\n",
            "0".repeat(64)
        );
        std::fs::write(dir.0.join(WORLD_PIN), other).expect("v2 pin of another world");
        let before = hash_tree(&dir.0).expect("hash before");
        let refused = prepare(1, &dir.0, "{}").expect_err("another world key");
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

    /// The progress statics are process-wide, so the tests that write them take turns.
    static PROGRESS_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn creation(fail: bool) -> Result<(), ()> {
        let _active = ActiveGuard::new();
        report(Progress {
            stage: Stage::Tectonics,
            done: 5,
            total: 10,
        });
        if fail { Err(()) } else { Ok(()) }
    }

    #[test]
    fn progress_reads_the_stage_percent_and_active_while_a_guard_lives() {
        let _turn = PROGRESS_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let _active = ActiveGuard::new();
        assert_eq!(progress(), [0, 0, 1], "a new open starts at stage 0");
        report(Progress {
            stage: Stage::Tectonics,
            done: 5,
            total: 10,
        });
        assert_eq!(progress(), [2, 45, 1]);
    }

    #[test]
    fn the_active_flag_clears_when_creation_succeeds_or_fails() {
        let _turn = PROGRESS_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        assert!(creation(false).is_ok());
        assert_eq!(progress()[2], 0, "still active after success");
        assert!(creation(true).is_err());
        assert_eq!(progress()[2], 0, "still active after an error");
    }

    #[test]
    fn the_active_flag_clears_when_creation_panics() {
        let _turn = PROGRESS_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let caught = std::panic::catch_unwind(|| {
            let _active = ActiveGuard::new();
            panic!("creation panicked");
        });
        assert!(caught.is_err());
        assert_eq!(progress()[2], 0, "still active after a panic");
    }

    #[test]
    fn a_new_guard_forgets_the_last_open() {
        let _turn = PROGRESS_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        creation(false).expect("creation");
        let _active = ActiveGuard::new();
        assert_eq!(progress(), [0, 0, 1]);
    }
}
