---
phase: 02-native-bridge-and-first-chunks
plan: 05
subsystem: jni-world-engine
tags: [rust, jni, java, junit, column-function, world-pin, handle-registry]
requires:
  - phase: 02-native-bridge-and-first-chunks
    provides: tethys_engine::column (plan 01), NativeLibrary (plan 02), tethys-jni ThrowTyped error policy (plan 04)
provides:
  - tethys-jni Engine (per-world state, once-init continent slots, world.pin) and an id registry handle (no unsafe)
  - JNI exports create, fillChunk, columnAt, findSpawn, destroy
  - Java TethysWorld (lazy native load, fillChunk, columnAt, findSpawn, idempotent close) and the TethysNative natives
  - DEC-P2-01 data residency record in PROJECT.md
affects: [02-06 chunk generator calls TethysWorld, 02-07 packaging]
actuals:
  tokens: 28000
  tasks: 3
  commits: 3
plan_head_before: 303f587f5ae2f33e782ac93cd723cac30d552edf
plan_head_after: a093f14d5fe8a2aa5032fc16a46a0147a90edf98
tech-stack:
  added: []
  patterns:
    - "Handle = registry id (RwLock<BTreeMap<i64, Arc<Engine>>> + AtomicI64 from 1); every call clones the Arc and drops the lock, so destroy cannot race an in-flight call"
    - "Per-continent Arc<Mutex<Option<Arc<ContinentColumns>>>> slot: first caller simulates under the slot mutex, errors are not cached"
    - "world.pin: text of engine/schema version, seed, resolved world params and every stage's name, code version and params; byte-compared at create"
key-files:
  created:
    - tethys-jni/src/engine.rs
    - tethys-mod/src/main/java/dev/tethys/nativebridge/TethysWorld.java
    - tethys-mod/src/test/java/dev/tethys/nativebridge/TethysWorldTest.java
  modified:
    - tethys-jni/src/lib.rs
    - tethys-jni/src/error.rs
    - tethys-mod/src/main/java/dev/tethys/nativebridge/TethysNative.java
    - .planning/PROJECT.md
key-decisions:
  - "DEC-P2-01 recorded in PROJECT.md: continents are simulated in-process on first need through pipeline::generate (through relief), the native keeps only relief/height, and world.pin makes a parameter mismatch an error instead of a silent re-simulation"
  - "world.pin lives at <cacheDir>/world.pin and includes the seed, so one cache directory serves exactly one seed and one parameter set (the plan's layout); the generator in plan 06 must pass a per-world directory"
  - "Engine::new also runs Overrides::check_sections, so an unknown override section fails at create instead of at the first chunk"
requirements-completed: [COL-02, PKG-02, COL-01]
status: complete
---

# Phase 2 Plan 05: World engine handle and chunk-path exports Summary

A JVM can open a native world engine, fill any chunk's 256 columns with one `fillChunk` call, query `columnAt` and `findSpawn` from the same continent data, and close it; every boundary edge (bad handle, null or wrong-length array, changed world parameters, signed seed) surfaces as a typed `TethysEngineException`.

## Accomplishments

- `tethys-jni/src/engine.rs`: `Engine` resolves and validates world and column settings at `create`, then checks or writes `<cacheDir>/world.pin`. Continents load on first need through `ContinentColumns::load` under their slot mutex (one simulation under concurrent first touch; a failed load stays retryable). Blocks outside every domain return `ocean_column` without simulating. Block arithmetic is i64 from the `int` chunk coordinates; the seed is cast `as u64` once in the `create` export.
- Registry handles: `register`, `lookup`, `unregister`; zero, negative, unissued and destroyed ids are `unknown engine handle {id}`. `grep` for `unsafe` over `engine.rs` and `lib.rs` prints 0.
- JNI exports in `lib.rs` share the `with_env` + `ThrowTyped` shape: `create`, `fill_chunk` (3 arrays, exactly 256 each, 3 `set_region` calls), `column_at` and `find_spawn` (3-int `out`, one `set_region`), `destroy`. Null and length checks run before any write.
- `BridgeError` gained `UnknownHandle`, `Poisoned`, `WorldPin` (and `From<ParamError>`).
- Java: `TethysWorld` (records `Settings`, `Column`, `Spawn`; `SOIL`/`SAND`/`GRAVEL`; `CHUNK_COLUMNS`) stores values in its constructor and loads the native on the first call; `close()` is synchronized and idempotent; calls after close throw `IllegalStateException("Tethys world is closed")`.
- Tests: 4 Rust unit tests in `engine.rs` (single simulation under two threads, domain-edge chunk, pin refusal with `hash_tree` equality, unknown handles and in-flight survival) and 9 `TethysWorldTest` cases. Full Gradle run: `NativeLibraryTest` 4, `TethysNativeTest` 5, `TethysWorldTest` 9, all `failures="0"`.
- `PROJECT.md`: `DEC-P2-01` row added; the "Assumed at roadmap time" bullet and the Open-questions clause updated (3 occurrences of `DEC-P2-01`).

## Task Commits

1. Task 1 (tracer): `ebb99ad` - engine, registry, create/fillChunk/findSpawn/destroy exports, `TethysWorld`, ocean and spawn-land JVM tests
2. Task 2: `3c2a448` - `columnAt` export, `world.pin`, `WorldPin` error, four engine unit tests
3. Task 3: `a093f14` - Java `columnAt`, `handleForTest`, seven edge tests, `DEC-P2-01`

Tracer gate: the end-to-end slice (Java -> create -> fillChunk/findSpawn -> destroy on a real 4096-block continent, in a real JVM) was green before Tasks 2 and 3; the tracer verify was re-run, then expansion followed.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `register` returns `Result<i64, BridgeError>`**
- **Found during:** Task 1
- **Issue:** the plan signature `register(engine) -> i64` has no way to report a poisoned registry lock, which the plan also requires to map to `Poisoned("engine registry")`.
- **Fix:** return `Result`; `create` propagates it.
- **Files modified:** `tethys-jni/src/engine.rs`, `tethys-jni/src/lib.rs`
- **Commit:** ebb99ad

**2. [Rule 3 - Blocking] `From<ParamError> for BridgeError`**
- **Found during:** Task 1
- **Issue:** `?` on a `ParamError` needs a two-step conversion (`ParamError` -> `EngineError` -> `BridgeError`) that Rust does not chain.
- **Fix:** one `From<ParamError>` impl mapping to `BridgeError::Engine(EngineError::Param(..))`, the mapping the plan specified.
- **Files modified:** `tethys-jni/src/error.rs`
- **Commit:** ebb99ad

**3. [Rule 2 - Missing critical] `check_sections` at `create`**
- **Found during:** Task 1
- **Issue:** without it an unknown override section (a typo in a world file) would only fail at the first chunk, after `create` succeeded; T-02-11 wants overrides checked at `create`.
- **Fix:** `Overrides::check_sections` with the same allowed list `pipeline::generate` builds (`// note:` marks the second copy).
- **Files modified:** `tethys-jni/src/engine.rs`
- **Commit:** ebb99ad

**4. [Process] TDD red step not run separately**
- **Found during:** Task 2 and Task 3 (`tdd="true"`)
- **Issue:** the engine, its pin and the unit tests were written in one pass, so the tests were never seen failing before the implementation existed. They pass; the pin refusal test asserts both the error and byte-identical files, and the domain-edge test asserts both ocean and relief columns occur.
- **Fix:** none needed for behaviour; to keep the commits atomic the pin, `column_at` export and unit tests were held back from Task 1's commit and landed in Task 2's.
- **Commit:** 3c2a448

**Total deviations:** 3 auto-fixed (2 Rule 3, 1 Rule 2) plus 1 process note. No scope change.

## Auth gates

None.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register. T-02-10 (registry, no `unsafe`), T-02-11 (overrides and settings validated at `create`), T-02-12 (null and length checks before writes), T-02-13 (`world.pin` mismatch is an error, files unchanged), T-02-14 (slot mutex, one simulation) are each covered by a test named in the plan. T-02-SC: `Cargo.lock` and `tethys-jni/Cargo.toml` are unchanged since `303f587` (empty `git diff --stat`).

## Notes for plan 06

- `world.pin` is at `<cacheDir>/world.pin` and includes the seed: pass a per-world directory (`<world save>/tethys`). Two seeds over one directory is refused as a changed pin.
- Warm continent (0, 0) through `findSpawn` at world creation; a failed load is not cached, so a transient disk error can be retried.
- `Engine::simulations()` is `#[cfg(test)]` only; the Java side has no counter.

## Verification

- `cargo build --release -p tethys-jni`; `cargo test -p tethys-jni` (4 passed); `cargo clippy -p tethys-jni --all-targets -- -D warnings` clean; `cargo fmt --check -p tethys-jni` clean.
- `./tethys-mod/gradlew -p tethys-mod test`: 4 + 5 + 9 tests, 0 failures, no `hs_err_pid` files. The panic backtrace lines on stderr come from the plan-04 self-test panic.
- Acceptance greps: `grep -c 'fn fill_chunk' tethys-jni/src/lib.rs` = 1; `unsafe` guard grep = 0; `grep -c 'world.pin' tethys-jni/src/engine.rs` = 6; `grep -c DEC-P2-01 .planning/PROJECT.md` = 3.
- Not run: archive-extraction mode for `TethysWorldTest` (loads through the same `NativeLibrary` already proven in plan 04), non-macOS-arm64 targets (plan 07).

## Self-Check: PASSED

`tethys-jni/src/engine.rs`, `TethysWorld.java` and `TethysWorldTest.java` exist; commits `ebb99ad`, `3c2a448` and `a093f14` are on `main` (3 commits from `plan_head_before`).
