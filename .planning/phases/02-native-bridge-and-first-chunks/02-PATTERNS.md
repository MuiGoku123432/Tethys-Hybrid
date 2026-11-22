# Phase 2: Native Bridge and First Chunks - Pattern Map

**Mapped:** 2026-11-21
**Files analyzed:** 22 new/modified
**Analogs found:** 7 in-repo / 22 (the rest are Java/Gradle/Docker/CI with no in-repo analog; external references from RESEARCH.md named)

All in-repo analog paths below are git-tracked (checked with `git ls-files`). External references (outside the repo, read-only) are marked EXT and are never to be copied as paths into the repo.

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match Quality |
|---|---|---|---|---|
| `tethys-engine/src/column.rs` (new) | utility (pure fn + loader) | transform | `tethys-render/src/profile.rs` (bilinear, sampling) + `tethys-render/src/lib.rs` `load_layer` | role-match |
| `tethys-engine/src/lib.rs` (mod) | config | - | itself (add `pub mod column;`, re-export) | exact |
| `tethys-render/src/profile.rs` (mod) | utility | transform | itself (remove `bilinear`/const, `use tethys_engine::column::...`, re-export const) | exact |
| `tethys-jni/Cargo.toml` (new) | config | - | `tethys-cli/Cargo.toml`, `tethys-engine/Cargo.toml` | role-match |
| `tethys-jni/src/engine.rs` (new) | service (continent cache, JVM-free) | request-response | `tethys-engine/src/pipeline.rs` `generate`/`Request` | partial |
| `tethys-jni/src/lib.rs`, `error.rs` (new) | JNI boundary | request-response | none; EXT jni 0.22.4 pattern in RESEARCH Pattern 2 | no analog |
| `Cargo.toml` (mod) | config | - | itself (members list) | exact |
| `tethys-cli/src/main.rs` (mod: `manifest` subcommand) | controller (CLI) | batch | `run_layers` / `run_check_determinism` in same file + `determinism::hash_tree` | exact |
| `tethys-cli/tests/manifest.rs` (new) | test | batch | `tethys-cli/tests/determinism.rs` | exact |
| `tethys-engine/tests/column.rs` (new) | test | transform | `tethys-engine/tests/continent.rs` | role-match |
| `tethys-mod/**` Gradle files | config | - | none (EXT FTF fork, MDK) | no analog |
| `tethys-mod/src/main/java/dev/tethys/**` (generator, nativebridge) | provider/service | request-response | none (EXT FTF `TerraForgedChunkGenerator.java`, Sable `Rapier3D`) | no analog |
| `tethys-mod/src/main/resources/data/**` datapack JSON | config | - | none (EXT FTF `freeterraforged.json`, `normal.json`) | no analog |
| `tethys-mod/docker/Dockerfile.natives`, `build-natives.sh` | config | batch | none (RESEARCH Pattern 7) | no analog |
| `.github/workflows/ci.yml` | config | batch | none (RESEARCH Pattern 8) | no analog |
| `tethys-mod/src/test/java/**` JUnit | test | request-response | none | no analog |

## Pattern Assignments

### `tethys-engine/src/column.rs` (utility, transform)

**Analog:** `tethys-render/src/profile.rs` (move `bilinear` and `VERTICAL_M_PER_BLOCK_DEFAULT` out of it), `tethys-render/src/lib.rs` `load_layer` for the layer-reading shape.

**Bilinear to MOVE verbatim** (`profile.rs` lines 47-61); make it `pub` in the engine, keep the clamping and `#[allow]` comments:
```rust
fn bilinear(values: &[f32], w: usize, h: usize, x: f64, z: f64) -> f64 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (x0, z0) = (x.floor() as usize, z.floor() as usize);
    let (x0, z0) = (x0.min(w - 1), z0.min(h - 1));
    let (x1, z1) = ((x0 + 1).min(w - 1), (z0 + 1).min(h - 1));
    #[allow(clippy::cast_precision_loss)]
    let (fx, fz) = (x - x0 as f64, z - z0 as f64);
    let at = |cx: usize, cz: usize| f64::from(values[cz * w + cx]);
    let top = at(x0, z0) + (at(x1, z0) - at(x0, z0)) * fx;
    let bottom = at(x0, z1) + (at(x1, z1) - at(x0, z1)) * fx;
    top + (bottom - top) * fz
}
```
Uses only `floor`, which is allowed by `tethys-engine/clippy.toml`; ENG-04 bans `powi/powf/exp/ln/sin/cos/mul_add/hypot/cbrt` etc. and `HashMap/HashSet/Instant::now/SystemTime::now` (deny via `[lints.clippy]` in `tethys-engine/Cargo.toml`). Use `libm` or BTreeMap.

**Constant to MOVE** (`profile.rs` line 15), then in render: `pub use tethys_engine::column::VERTICAL_M_PER_BLOCK_DEFAULT;`
```rust
/// Default D-18 vertical scale: metres of real height per Minecraft block.
pub const VERTICAL_M_PER_BLOCK_DEFAULT: f64 = 7.0;
```

**Doc/lint style to copy** (`profile.rs` 20-26): `#[must_use]`, `#[allow(clippy::cast_precision_loss)]` with a one-line reason comment above each allow.

**Layer-read pattern** (`tethys-render/src/lib.rs` 174-194): look up the stage record in `run.stages`, `mapfile::read(&record.path).map_err(EngineError::from)?`, find layer by name, else `EngineError::Stage { stage, message }`. The column loader should repeat this in the engine (no `tethys-render` types) and keep only `relief/height` (`LayerData::F32`):
```rust
let file = mapfile::read(&record.path).map_err(EngineError::from)?;
let Some(found) = file.layers.into_iter().find(|l| l.name == spec.name) else {
    return Err(EngineError::Stage { stage: s.name(), message: format!("map file lacks layer {}", spec.name) }.into());
};
```
Block-to-continent lookup (`tethys-engine/src/continent.rs` 43, 77-80): `continent_spec(seed, k, &world)` and `continent_cell_for_block(x, z, &world)` (`div_euclid(spacing_blocks)`). `BLOCKS_PER_CELL: i64 = 8` is at continent.rs:14. `ABYSS_DEPTH_M` is `stages/crust.rs:52`.

---

### `tethys-jni/src/engine.rs` (service, request-response; JVM-free so it is unit-testable)

**Analog:** `tethys-engine/src/pipeline.rs` for the request and error types (partial; the cache is new).

**Call shape** (`pipeline.rs` 15-44, 47-62): build a `Request { seed, k, overrides: &Overrides, out_dir: &Path, through: Some("relief"), no_cache: false }`, call `pipeline::generate(&req) -> Result<Run, EngineError>`; `Run.stages[i].path` is the map file. `EngineError` variants (`Param`, `Io`, `MapFile`, `UnknownStage`, `Stage`) map 1:1 to the Java `TethysEngineException`. `Overrides::from_json_bytes(&[u8])` parses the per-world overrides (`params.rs`).

Concurrency/cache (new; from RESEARCH Pattern 2 and D-12): `RwLock<BTreeMap<(i32,i32), Arc<Mutex<Option<Arc<ContinentColumns>>>>>>`; simulate inside the slot Mutex; never cache `Err`; map lock poisoning to an engine error (no `unwrap`). BTreeMap, not HashMap, is consistent with ENG-04 even though the ban applies only to the engine crate.

### `tethys-jni/src/lib.rs` + `error.rs` (JNI boundary)

**No in-repo analog.** Use RESEARCH.md "Pattern 2" (jni 0.22.4: `#[jni_mangle]`, `EnvUnowned::with_env(...).resolve::<ThrowTyped>()`, custom `ErrorPolicy` throwing `dev/tethys/nativebridge/TethysEngineException` / `TethysPanicException`, static native methods on a final `TethysNative`). Verified there against a real JDK 21. Do not use `with_env_no_catch`; no `unwrap`/`expect` outside `with_env`.

### `tethys-jni/Cargo.toml` (config)

**Analog:** `tethys-cli/Cargo.toml` (workspace-inherited package fields, path dep) and `tethys-engine/Cargo.toml`.
```toml
[package]
name = "tethys-jni"
version.workspace = true
edition.workspace = true
publish.workspace = true

[lib]
crate-type = ["cdylib"]

[dependencies]
tethys-engine = { path = "../tethys-engine" }
jni = "0.22"
```
(Exactly pinned like the other deps, e.g. `"0.22.4"`; the existing files pin full versions.) Do not add a `[profile.release] panic = "abort"` anywhere; root `Cargo.toml` currently has only `[profile.dev.*]` overrides. `rust-toolchain.toml` pins `1.98.1`; Docker base image must match. `Cargo.lock` is tracked: commit its update (jni adds about 25 transitive crates; mention in plan).

### Root `Cargo.toml` (config)

**Analog:** itself, line 3:
```toml
members = ["tethys-engine", "tethys-render", "tethys-cli", "tethys-viewer"]
```
Append `"tethys-jni"`. Builds must use `-p tethys-jni` so eframe/wgpu/axum/tokio never reach the native.

---

### `tethys-cli/src/main.rs` `manifest` subcommand (controller, batch)

**Analog:** same file; `Cmd` enum (lines 25-43), `main` dispatch (176-203), `run_layers`/`Result<(), String>` + `eprintln!("error: ...")` pattern, and `determinism::hash_tree` (`determinism.rs` 49-84, returns `BTreeMap<String,[u8;32]>` with `/`-separated relative paths sorted by name).

**Subcommand declaration pattern** (doc comment becomes help text):
```rust
/// Write OUT/layers.json describing every stage and layer (from the stage specs).
Layers(LayersArgs),
```
```rust
#[derive(Args)]
struct LayersArgs {
    /// Directory for layers.json.
    #[arg(long)]
    out: PathBuf,
}
```
**Dispatch pattern** (main.rs 183-189):
```rust
Cmd::Layers(args) => match run_layers(&args) {
    Ok(()) => ExitCode::SUCCESS,
    Err(message) => { eprintln!("error: {message}"); ExitCode::FAILURE }
},
```
Manifest body: `hash_tree(&dir)`, print `"{hex} {path}"` per line, sorted (BTreeMap already sorted), `/` separators; use `tethys_engine::hex` (`use crate::hex` is imported in lib via `ENGINE_VERSION, SCHEMA_VERSION, hex, write_atomic`). No new dependencies needed.

### `tethys-cli/tests/manifest.rs` (test) and `tethys-engine/tests/column.rs` (test)

**Analog:** `tethys-cli/tests/determinism.rs`: `env!("CARGO_TARGET_TMPDIR")` work dir cleared per test, `Command` for fresh processes, `#[cfg_attr(debug_assertions, ignore = "... runs in release ...")]` for slow tests, imports `tethys_engine::determinism::{compare_trees, hash_tree, ...}`. For the column test copy the style of `tethys-engine/tests/continent.rs` (read before writing; not excerpted here).

---

## Shared Patterns

### ENG-04 determinism bans (apply to `column.rs` and anything else in `tethys-engine`)
**Source:** `tethys-engine/clippy.toml` + `[lints.clippy]` in `tethys-engine/Cargo.toml`. No `powi/powf/exp/ln/sin/cos/atan2/hypot/cbrt/mul_add`, no `HashMap/HashSet`, no `Instant::now`/`SystemTime::now`. Use `libm` (already a dependency) for transcendentals. `tethys-jni` is outside this lint but should still avoid wall-clock in anything that influences output.

### Error type
**Source:** `tethys-engine/src/pipeline.rs` `EngineError` (47-62). Bridge via `From<EngineError>`; render's `RenderError` already wraps it with `.into()` (`tethys-render/src/lib.rs`).

### Atomic writes / concurrent writers
**Source:** `tethys-engine/src/lib.rs` `write_atomic`; concurrent writers are safe, so two processes sharing `<world>/tethys/` is fine.

### Vertical scale is outside the cache key
`ColumnSettings` must not enter `WorldParams` or `cache_key` (DEC-A08, DEC-P12-03); see doc comment on `vertical_exaggeration` (`profile.rs` 17-26).

## No Analog Found (use external references from RESEARCH.md)

| File | Role | Data Flow | Reference |
|---|---|---|---|
| `tethys-jni/src/lib.rs`, `error.rs` | JNI boundary | request-response | RESEARCH Pattern 2 (jni 0.22.4 docs/probe), D-13 |
| `tethys-mod/build.gradle`, `settings.gradle`, `gradle.properties`, wrapper | config | - | RESEARCH Standard Stack: NeoForge 21.1.267, ModDevGradle 2.0.148, Gradle 9.2.1; EXT MDK-1.21.1-ModDevGradle and `/Users/cfanch06/repos/mine/JavaApps/freeTerraForged-Custom` (NeoForge 21.1.219 / Gradle 8.11) |
| `TethysChunkGenerator.java` (extends `NoiseBasedChunkGenerator`) | provider | request-response | EXT FTF `TerraForgedChunkGenerator.java` (codec lines 49-53; overrides ~234, 366-373, 400, 474-511, 564-578), RESEARCH Pattern 4 |
| Generator registration, `ServerAboutToStartEvent`/`ServerStoppedEvent` binding, `LevelEvent.CreateSpawnPosition` handler | event-driven | event-driven | EXT FTF `FTFChunkGenerators.java:19`; RESEARCH Pattern 5 |
| `nativebridge/NativeLibrary.java`, `TethysNative.java`, exceptions | service | file-I/O | EXT Sable 2.0.6 `Rapier3D.loadLibrary` (jar at `/Users/cfanch06/repos/mine/JavaApps/fnf-wildlife-and-hunting/runs/fullPackTurkey/mods/sable-neoforge-1.21.1-2.0.6.jar`), RESEARCH Pattern 3 (atomic move, exact-name entry match, `tethys.native.path` override) |
| `neoforge.mods.toml` | config | - | EXT FTF mods.toml; logical-server-only native load (RESEARCH Pattern 3 item 5) |
| `data/tethys/dimension_type/tethys_overworld.json`, `worldgen/noise_settings/tethys.json`, `worldgen/world_preset/tethys.json`, `minecraft/tags/worldgen/world_preset/normal.json`, `terrablender/tags/dimension_type/overworld_regions.json` | config | - | EXT FTF `freeterraforged.json` + `normal.json`; field set in RESEARCH Pattern 4 table; TerraBlender jar tag shape |
| BIO-01 spike (Climate.Sampler stub, test harness, control run) | service/test | transform | RESEARCH Pattern 6; EXT FTF `MixinClimateSampler` only as a last-resort reference |
| `tethys-mod/docker/Dockerfile.natives`, `build-natives.sh` | config | batch | RESEARCH Pattern 7 (verified zig 0.16.0, cargo-zigbuild 0.24.1, cargo-xwin 0.23.1 commands) |
| `.github/workflows/ci.yml` | config | batch | RESEARCH Pattern 8 (six runner labels; hashes + compare jobs; pin actions by SHA). Repo has no `.github/` yet |
| `tethys-mod/src/test/java/**` | test | request-response | JUnit Jupiter plain-Java test of `TethysNative` (panic and engine-error self-test) |

## Metadata

**Analog search scope:** all tracked Rust crates (`tethys-engine`, `tethys-render`, `tethys-cli`, `tethys-viewer`), root Cargo/rust-toolchain; repo has no Java, Gradle, Docker or CI files.
**Files scanned:** about 12 read or grepped (clippy.toml, engine Cargo.toml, profile.rs, render lib.rs, pipeline.rs, determinism.rs, continent.rs, cli main.rs, cli Cargo.toml, tests/determinism.rs, root Cargo.toml, rust-toolchain.toml).
**Caveat:** RESEARCH.md was read lines 1-448 of 665 (cut off at the Don't Hand-Roll section); remaining sections were not mapped.
**Pattern extraction date:** 2026-11-21
