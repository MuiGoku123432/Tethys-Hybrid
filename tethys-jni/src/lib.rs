//! Thin JNI exports for the Tethys engine.
//!
//! Every export runs inside `EnvUnowned::with_env(..).resolve::<ThrowTyped>()`, so
//! argument decoding and engine calls sit inside the panic catch and arrive in Java as
//! `TethysPanicException` or `TethysEngineException`. The default panic hook still prints
//! to stderr, which lands in the game log. The workspace keeps the unwinding panic
//! strategy; an abort strategy would turn a panic into a JVM crash.

mod engine;
mod error;

use std::path::PathBuf;

use jni::objects::{
    JByteArray, JClass, JIntArray, JLongArray, JPrimitiveArray, JString, TypeArray,
};
use jni::sys::{jboolean, jdouble, jint, jlong};
use jni::{Env, EnvUnowned, jni_mangle};
use tethys_engine::column::ColumnSettings;
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::EngineError;
use tethys_engine::world::peak_memory_bytes;
use tethys_engine::world::session::{LOD_TILE_AREA, MAX_LOD, OpenWorld};

use crate::engine::{CHUNK_COLUMNS, ChunkColumns};
use crate::error::{BridgeError, ThrowTyped};

/// Entries `columnAt` and `findSpawn` write: three ints.
const TRIPLE: usize = 3;

/// Entries `builderState` writes: regions done, total, failed, queued, and paused (0 or 1).
const BUILDER_STATE_LEN: usize = 5;

/// Entries `progress` writes: stage id, percent, and active (0 or 1).
const PROGRESS_LEN: usize = 3;

/// Most foci `setFoci` takes: 1,024 (x, z) pairs.
const MAX_FOCI_ENTRIES: usize = 2 * 1_024;

/// Rejects a null array or one whose length is not `expected`.
fn check_array<T: TypeArray>(
    env: &Env<'_>,
    name: &str,
    array: &JPrimitiveArray<'_, T>,
    expected: usize,
) -> Result<(), BridgeError> {
    if array.is_null() {
        return Err(BridgeError::Argument(format!("{name} is null")));
    }
    let len = array.len(env)?;
    if len == expected {
        Ok(())
    } else {
        Err(BridgeError::Argument(format!(
            "{name} has length {len}, expected {expected}"
        )))
    }
}

/// Decodes a non-null Java string.
fn string_argument(env: &Env<'_>, name: &str, value: &JString<'_>) -> Result<String, BridgeError> {
    if value.is_null() {
        return Err(BridgeError::Argument(format!("{name} is null")));
    }
    Ok(value.try_to_string(env)?)
}

/// Boundary self-test: mode 0 returns 42, mode 1 panics, mode 2 returns an engine error,
/// any other mode is an argument error.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn self_test<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>, mode: jint) -> jlong {
    env.with_env(|_env| -> Result<jlong, BridgeError> {
        match mode {
            0 => Ok(42),
            1 => panic!("tethys self-test panic"),
            2 => Err(BridgeError::Engine(EngineError::Stage {
                stage: "self_test",
                message: "injected engine error".into(),
            })),
            other => Err(BridgeError::Argument(format!(
                "unknown self-test mode {other}"
            ))),
        }
    })
    .resolve::<ThrowTyped>()
}

/// Stack of the thread that creates a world: the world history and broad pass recurse deeper
/// than a JVM thread's stack allows.
const CREATE_STACK_BYTES: usize = 64 << 20;

/// Creates the world on a thread of its own with a large stack and waits for it. A panic
/// there is raised again here so it arrives in Java as `TethysPanicException`.
fn create_world(
    dir: PathBuf,
    seed: u64,
    overrides: Overrides,
    settings: ColumnSettings,
) -> Result<OpenWorld, BridgeError> {
    let creator = std::thread::Builder::new()
        .name("tethys-create".into())
        .stack_size(CREATE_STACK_BYTES)
        .spawn(move || {
            // The launcher console and the dev-run log show stderr; the Java log gets the
            // world's build state by polling.
            let log = |message: &str| eprintln!("[tethys] {message}");
            OpenWorld::open(&dir, seed, &overrides, settings, &engine::report, &log)
        })
        .map_err(EngineError::Io)?;
    match creator.join() {
        Ok(world) => Ok(world?),
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

/// Creates the seed's finite world and returns its handle; the first creation takes minutes.
/// The Java `long` seed is reinterpreted as `u64` here and nowhere else; cache directories
/// name it in unsigned decimal.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn create<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    seed: jlong,
    dir: JString<'local>,
    overrides_json: JString<'local>,
    vertical_m_per_block: jdouble,
    sea_level_y: jint,
    min_y: jint,
    max_y: jint,
) -> jlong {
    env.with_env(|env| -> Result<jlong, BridgeError> {
        // Lives to the end of the call, so the loading screen stops showing progress on
        // success, error and panic alike.
        let _active = engine::ActiveGuard::new();
        let dir = string_argument(env, "dir", &dir)?;
        let overrides_json = string_argument(env, "overridesJson", &overrides_json)?;
        let settings = ColumnSettings {
            vertical_m_per_block,
            sea_level_y,
            min_y,
            max_y,
        };
        let seed = seed as u64;
        let dir = PathBuf::from(dir);
        let overrides = engine::prepare(seed, &dir, &overrides_json)?;
        engine::register(create_world(dir, seed, overrides, settings)?)
    })
    .resolve::<ThrowTyped>()
}

/// Writes `[stage, percent, active]` of the world open that is running into `out`. No handle: the
/// handle does not exist until `create` returns, and this only reads process-wide atomics.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn progress<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    out: JLongArray<'local>,
) {
    env.with_env(|env| -> Result<(), BridgeError> {
        check_array(env, "out", &out, PROGRESS_LEN)?;
        out.set_region(env, 0, &engine::progress())?;
        Ok(())
    })
    .resolve::<ThrowTyped>()
}

/// Fills the three 256-entry arrays with the columns of chunk `(cx, cz)`.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn fill_chunk<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    cx: jint,
    cz: jint,
    surface_y: JIntArray<'local>,
    water_y: JIntArray<'local>,
    material: JByteArray<'local>,
) {
    env.with_env(|env| -> Result<(), BridgeError> {
        check_array(env, "surfaceY", &surface_y, CHUNK_COLUMNS)?;
        check_array(env, "waterY", &water_y, CHUNK_COLUMNS)?;
        check_array(env, "material", &material, CHUNK_COLUMNS)?;
        let columns = engine::lookup(handle)?.fill_chunk(cx, cz)?;
        let chunk = ChunkColumns::new(&columns);
        surface_y.set_region(env, 0, &chunk.surface_y)?;
        water_y.set_region(env, 0, &chunk.water_y)?;
        material.set_region(env, 0, &chunk.material)?;
        Ok(())
    })
    .resolve::<ThrowTyped>()
}

/// Fills the three 256-entry arrays with the columns of chunk `(cx, cz)` without waiting for a region
/// build, and returns whether every column came from built regions.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn fill_chunk_lod<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    cx: jint,
    cz: jint,
    surface_y: JIntArray<'local>,
    water_y: JIntArray<'local>,
    material: JByteArray<'local>,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, BridgeError> {
        check_array(env, "surfaceY", &surface_y, CHUNK_COLUMNS)?;
        check_array(env, "waterY", &water_y, CHUNK_COLUMNS)?;
        check_array(env, "material", &material, CHUNK_COLUMNS)?;
        let (columns, exact) = engine::lookup(handle)?.fill_chunk_lod(cx, cz)?;
        let chunk = ChunkColumns::new(&columns);
        surface_y.set_region(env, 0, &chunk.surface_y)?;
        water_y.set_region(env, 0, &chunk.water_y)?;
        material.set_region(env, 0, &chunk.material)?;
        Ok(jboolean::from(exact))
    })
    .resolve::<ThrowTyped>()
}

/// Samples the centers of a 32-square distant-terrain tile in one call, without waiting for a region
/// build. `out` holds three contiguous planes: solid height, water height and surface material. This
/// is the entry point the TethysVoxy add-on finds by name, so its name and signature are fixed.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn fill_lod_tile<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    origin_x: jint,
    origin_z: jint,
    lod: jint,
    out: JIntArray<'local>,
) {
    env.with_env(|env| -> Result<(), BridgeError> {
        check_array(env, "out", &out, LOD_TILE_AREA * 3)?;
        let lod = u32::try_from(lod)
            .ok()
            .filter(|&lod| lod <= MAX_LOD)
            .ok_or_else(|| BridgeError::Argument(format!("invalid LOD {lod}")))?;
        let planes =
            engine::lookup(handle)?.fill_lod_tile(i64::from(origin_x), i64::from(origin_z), lod)?;
        out.set_region(env, 0, &planes)?;
        Ok(())
    })
    .resolve::<ThrowTyped>()
}

/// Writes `[surface_y, water_y, material]` of block `(x, z)` into `out`.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn column_at<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    x: jint,
    z: jint,
    out: JIntArray<'local>,
) {
    env.with_env(|env| -> Result<(), BridgeError> {
        check_array(env, "out", &out, TRIPLE)?;
        let column = engine::lookup(handle)?.column(i64::from(x), i64::from(z))?;
        let material = i32::from(column.material.code());
        out.set_region(env, 0, &[column.surface_y, column.water_y, material])?;
        Ok(())
    })
    .resolve::<ThrowTyped>()
}

/// Writes `[surface_y, water_y, material]` of block `(x, z)` into `out`, without waiting for a region
/// build.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn column_now<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    x: jint,
    z: jint,
    out: JIntArray<'local>,
) {
    env.with_env(|env| -> Result<(), BridgeError> {
        check_array(env, "out", &out, TRIPLE)?;
        let column = engine::lookup(handle)?.column_now(i64::from(x), i64::from(z))?;
        let material = i32::from(column.material.code());
        out.set_region(env, 0, &[column.surface_y, column.water_y, material])?;
        Ok(())
    })
    .resolve::<ThrowTyped>()
}

/// Writes the world spawn `[x, y, z]` into `out`, building the regions it needs.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn find_spawn<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    out: JIntArray<'local>,
) {
    env.with_env(|env| -> Result<(), BridgeError> {
        check_array(env, "out", &out, TRIPLE)?;
        let spawn = engine::lookup(handle)?.spawn()?;
        let coordinate = |name: &str, value: i64| {
            i32::try_from(value)
                .map_err(|_| BridgeError::Argument(format!("spawn {name} {value} exceeds int")))
        };
        out.set_region(
            env,
            0,
            &[
                coordinate("x", spawn.x)?,
                spawn.y,
                coordinate("z", spawn.z)?,
            ],
        )?;
        Ok(())
    })
    .resolve::<ThrowTyped>()
}

/// Builds every region the blocks within `radius` of game block (`x`, `z`) read and returns when all
/// are built; the spawn stage's progress goes through the same atomics as the creation's.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn warm<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    x: jint,
    z: jint,
    radius: jint,
) {
    env.with_env(|_env| -> Result<(), BridgeError> {
        let world = engine::lookup(handle)?;
        // Lives to the end of the call, so the loading screen stops showing the spawn wait on
        // success, error and panic alike.
        let _active = engine::ActiveGuard::new();
        world.warm(
            (i64::from(x), i64::from(z)),
            i64::from(radius),
            &engine::report,
        )?;
        Ok(())
    })
    .resolve::<ThrowTyped>()
}

/// The peak resident memory of this process so far in bytes, or -1 where the platform cannot say.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn peak_resident_bytes<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>) -> jlong {
    env.with_env(|_env| -> Result<jlong, BridgeError> {
        Ok(peak_memory_bytes()
            .and_then(|bytes| jlong::try_from(bytes).ok())
            .unwrap_or(-1))
    })
    .resolve::<ThrowTyped>()
}

/// Steers the background region builder to the players: `xz` holds game blocks as (x, z)
/// pairs. An empty array keeps the last foci.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn set_foci<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    xz: JIntArray<'local>,
) {
    env.with_env(|env| -> Result<(), BridgeError> {
        if xz.is_null() {
            return Err(BridgeError::Argument("xz is null".to_owned()));
        }
        let len = xz.len(env)?;
        if len % 2 != 0 || len > MAX_FOCI_ENTRIES {
            return Err(BridgeError::Argument(format!(
                "xz has length {len}, expected an even length of at most {MAX_FOCI_ENTRIES}"
            )));
        }
        let mut values = vec![0; len];
        xz.get_region(env, 0, &mut values)?;
        let foci: Vec<(i64, i64)> = values
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[x, z]| (i64::from(x), i64::from(z)))
            .collect();
        engine::lookup(handle)?.set_foci(&foci)?;
        Ok(())
    })
    .resolve::<ThrowTyped>()
}

/// Writes the builder's `[done, total, failed, queued, paused]` into `out`.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn builder_state<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    out: JLongArray<'local>,
) {
    env.with_env(|env| -> Result<(), BridgeError> {
        check_array(env, "out", &out, BUILDER_STATE_LEN)?;
        let state = engine::lookup(handle)?.builder_state();
        let count = |value: u64| i64::try_from(value).unwrap_or(i64::MAX);
        out.set_region(
            env,
            0,
            &[
                count(state.done),
                count(state.total),
                count(state.failed),
                count(state.queued),
                i64::from(state.paused),
            ],
        )?;
        Ok(())
    })
    .resolve::<ThrowTyped>()
}

/// Forgets `handle`, stopping its region builder. Calls already running on it finish; later
/// calls throw.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn destroy<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>, handle: jlong) {
    env.with_env(|_env| -> Result<(), BridgeError> { engine::unregister(handle) })
        .resolve::<ThrowTyped>()
}
