---
phase: 02-native-bridge-and-first-chunks
reviewed: 2026-11-22T00:00:00Z
depth: quick
files_reviewed: 41
files_reviewed_list:
  - .github/scripts/eng08-fixed-set.sh
  - .github/workflows/ci.yml
  - .gitignore
  - Cargo.toml
  - README.md
  - tethys-cli/src/main.rs
  - tethys-cli/tests/manifest.rs
  - tethys-engine/src/column.rs
  - tethys-engine/src/lib.rs
  - tethys-engine/tests/column.rs
  - tethys-jni/Cargo.toml
  - tethys-jni/src/engine.rs
  - tethys-jni/src/error.rs
  - tethys-jni/src/lib.rs
  - tethys-mod/build.gradle
  - tethys-mod/docker/build-natives.sh
  - tethys-mod/docker/Dockerfile.natives
  - tethys-mod/gradle.properties
  - tethys-mod/gradle/wrapper/gradle-wrapper.properties
  - tethys-mod/gradlew.bat
  - tethys-mod/settings.gradle
  - tethys-mod/src/main/java/dev/tethys/nativebridge/NativeLibrary.java
  - tethys-mod/src/main/java/dev/tethys/nativebridge/TethysEngineException.java
  - tethys-mod/src/main/java/dev/tethys/nativebridge/TethysNative.java
  - tethys-mod/src/main/java/dev/tethys/nativebridge/TethysPanicException.java
  - tethys-mod/src/main/java/dev/tethys/nativebridge/TethysWorld.java
  - tethys-mod/src/main/java/dev/tethys/probe/TethysProbe.java
  - tethys-mod/src/main/java/dev/tethys/spike/SpikeClimate.java
  - tethys-mod/src/main/java/dev/tethys/Tethys.java
  - tethys-mod/src/main/java/dev/tethys/TethysChunkGenerator.java
  - tethys-mod/src/main/resources/data/minecraft/tags/worldgen/world_preset/normal.json
  - tethys-mod/src/main/resources/data/terrablender/tags/dimension_type/overworld_regions.json
  - tethys-mod/src/main/resources/data/tethys/dimension_type/tethys_overworld.json
  - tethys-mod/src/main/resources/data/tethys/worldgen/noise_settings/tethys.json
  - tethys-mod/src/main/resources/data/tethys/worldgen/world_preset/tethys.json
  - tethys-mod/src/main/resources/META-INF/neoforge.mods.toml
  - tethys-mod/src/test/java/dev/tethys/DatapackConsistencyTest.java
  - tethys-mod/src/test/java/dev/tethys/nativebridge/NativeLibraryTest.java
  - tethys-mod/src/test/java/dev/tethys/nativebridge/TethysNativeTest.java
  - tethys-mod/src/test/java/dev/tethys/nativebridge/TethysWorldTest.java
  - tethys-render/src/profile.rs
findings:
  critical: 0
  warning: 6
  info: 6
  total: 12
status: issues_found
---

# Phase 02: Code Review Report

**Reviewed:** 2026-11-22
**Depth:** quick (pattern scan plus a targeted read of the JNI bridge, generator, loader, CI and Docker files)
**Files Reviewed:** 41
**Status:** issues_found

## Summary

The scope was the JNI bridge (Rust and Java), the chunk generator, the native loader, CI and Docker packaging, datapack JSON, and tests. I found no hardcoded secrets, no `eval`/`exec` of untrusted input, no path built from an archive entry name, and no empty catch blocks in the files I read. `NativeLibrary.extract` only ever writes a fixed, regex-validated entry name. The handle registry uses ids and `Arc`, so `destroy` cannot free an engine under an in-flight call. The committed `build.gradle` was reviewed via `git show HEAD:`; the uncommitted DH spike block was ignored, as instructed.

The real concerns are robustness issues on paths that run in production: a lock poisoned by one panic turns into a permanent failure, the chunk fill trusts a height range it never checks against the actual chunk, extracted natives are trusted by file size alone, and the spike climate stub sits on the shipping biome path. There are no Critical findings.

## Warnings

### WR-01: One panic during continent load poisons the slot permanently

**File:** `tethys-jni/src/engine.rs:76-100`
**Issue:** `continent()` holds the slot `Mutex` while calling `ContinentColumns::load`, which runs the whole pipeline. If `generate` panics (caught by `catch_unwind` at the JNI boundary), the guard is dropped during unwind and the `Mutex` is poisoned. Every later request touching that continent then fails with `BridgeError::Poisoned("continent slot")` for the rest of the process, so the chunks of that continent never generate again until the server restarts. The guarded state is just `Option<Arc<..>>`, which is still `None` and fully consistent after the panic, so poisoning protects nothing here. The comment on the function says a failed load "is returned and not cached" because errors may be transient, and a panic gets the opposite treatment.
**Fix:** Recover from poison for the slot, since a half-written `Option` is impossible:
```rust
let mut loaded = slot.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
```
Do the same for the `continents` map locks. Keep `Poisoned` only where the guarded data can really be torn, such as the engine registry.

### WR-02: Chunk fill derives column bounds from the noise settings, not the chunk it writes into

**File:** `tethys-mod/src/main/java/dev/tethys/TethysChunkGenerator.java:98-105, 146-155`
**Issue:** `columnSettings()` takes `min_y`/`max_y` from `NoiseGeneratorSettings`, but `fill()` indexes `sections[chunk.getSectionIndex(y)]` using the chunk's own build height, which comes from the dimension type. The two are separate datapack files kept in sync only by `DatapackConsistencyTest`, which checks the files shipped in this jar. A datapack that overrides either file, or a world preset that pairs the Tethys generator with another dimension type, gives `top > chunk.getMaxBuildHeight() - 1`. That throws `ArrayIndexOutOfBoundsException` on the worldgen thread and the chunk never completes. `ChunkAccess.getSectionIndex` is not bounds-checked against `y`.
**Fix:** Validate at bind time against the level's real height, and clamp defensively in `fill`:
```java
int maxY = chunk.getMaxBuildHeight() - 1;
int top = Math.min(Math.max(surface, water), maxY);
```
In `Tethys.onServerAboutToStart`, compare `stem.type().value().minY()/height()` with `columnSettings()` and fail the server start with a clear message when they differ.

### WR-03: Extracted native is reused on file size alone, then passed to `System.load`

**File:** `tethys-mod/src/main/java/dev/tethys/nativebridge/NativeLibrary.java:92-103, 120-122`
**Issue:** The cache directory is keyed by a hash of the archive, but reuse is decided by `hasLength(target, bytes.length)`. A truncated-and-padded, corrupted or replaced file of the same length is loaded as native code with no integrity check. The same weak check is used in `moveInto` when the atomic move fails, so a file left by a failed move is accepted on size too. The directory is user-writable game state, so this is hardening rather than a remote hole, but loading unverified native code from a writable cache is exactly the situation a content hash is for.
**Fix:** Compare content, not size. The bytes are already in memory:
```java
private static boolean matches(Path file, byte[] expected) throws IOException {
    return Files.isRegularFile(file) && Arrays.equals(Files.readAllBytes(file), expected);
}
```
Use it in both places. Replace a mismatching file instead of returning it.

### WR-04: Spike climate stub is on the shipped biome path, and doubles native work

**File:** `tethys-mod/src/main/java/dev/tethys/TethysChunkGenerator.java:178-200`
**Issue:** `createBiomes` is production code, and it builds its sampler from `dev.tethys.spike.SpikeClimate`, whose Javadoc calls it a "BIO-01 spike stub ... replaced by engine climate in Phase 4". Temperature, humidity and weirdness are hash noise unrelated to terrain, so biomes in a shipped world are arbitrary. It also calls `world().fillChunk(...)` for the whole chunk just to read `surfaceY`, and `fillFromNoise` calls it again, so every chunk crosses the JNI boundary twice. The out-of-chunk `columnAt` fallback (erosion samples at `x +/- 8`) can land in a neighbouring continent and make the biome thread run that continent's full simulation under the slot mutex.
**Fix:** Keep the spike behind a system-property gate (as `TethysProbe` is) or mark the shipped biome behaviour as interim in the phase notes. Cache the chunk's columns between `createBiomes` and `fillFromNoise` (for example a small per-generator `ConcurrentHashMap<ChunkPos, ...>` with eviction), or sample the border columns from `fillChunk` of the neighbouring chunks only when they are inside the same continent.

### WR-05: CI jobs have no timeout, and rustup-init is downloaded without a checksum

**File:** `.github/workflows/ci.yml:25-60, 62-100, 102-125, 127-181`
**Issue:** None of the four jobs sets `timeout-minutes`, so a hung generate, Gradle daemon or Docker build holds a runner for the 6-hour default; the matrix runs on six runners, including paid arm and Intel macOS. Separately, the `windows-11-arm` bootstrap fetches `rustup-init.exe` with `curl` and runs it with no SHA-256 verification. TLS only, no pin, which is out of line with the rest of this pipeline: actions are pinned by SHA, and the Dockerfile verifies the zig tarball checksum.
**Fix:** Add `timeout-minutes: 30` (60 for `natives`) to every job. Verify the installer before running it:
```bash
echo "<sha256>  rustup-init.exe" | sha256sum -c -
```

### WR-06: Java world tests depend on a warm cache that pins engine version

**File:** `tethys-mod/src/test/java/dev/tethys/nativebridge/TethysWorldTest.java:25-34`
**Issue:** `sharedWorld()` reuses `build/test-cache/shared` across test runs, by design ("Warm across runs"). The cache contains `world.pin`, which records `ENGINE_VERSION`, `SCHEMA_VERSION` and every stage's `code_version`. After any stage code-version bump, the next `gradle test` on a dev machine or a restored Gradle cache fails with `BridgeError::WorldPin`, which surfaces as `TethysEngineException` in five or six tests with no hint that stale test state is the cause. Several tests also share this one directory and the same pin file, so test-method ordering can matter if a test ever creates it with different overrides.
**Fix:** Clear `build/test-cache/shared` in a `@BeforeAll` when `world.pin` exists but differs, or key the directory on `ENGINE_VERSION` (pass via system property), or have the Gradle `test` task delete `build/test-cache` when native inputs change.

## Info

### IN-01: `ContinentColumns` does not validate its own shape (agrees with prior audit item a)

**File:** `tethys-engine/src/column.rs:132-166, 112-120, 244-251`
**Issue:** `load` does not check `heights.len() == width * height`. `bilinear` then indexes `values[cz * w + cx]` out of bounds and panics, which `catch_unwind` converts to `TethysPanicException`. A zero `width` or `height` is worse: `c.width - 1` in `column_at` underflows (panic in debug, wrap in release, then an out-of-bounds index). The panic is contained, but it can only come from a corrupt cache file, and the right outcome is a typed error at load, not a panic on a chunk thread.
**Fix:** After reading the layer: `if heights.is_empty() || heights.len() != width * height { return Err(stage_error("relief/height length does not match the continent size")); }`.

### IN-02: `tethys.native.path` loads any path (agrees with prior audit item b)

**File:** `tethys-mod/src/main/java/dev/tethys/nativebridge/NativeLibrary.java:36-50`
**Issue:** The override wins over the jar archive unconditionally and calls `System.load` on whatever it names. It needs control of JVM arguments, which already implies code execution, so this is not an escalation. Gradle sets it for every run configuration when not using the archive, so a dev-only property is also live in the shipped class.
**Fix:** Log a warning when the override is used; optionally require `tethys.dev=true` as well.

### IN-03: Dev tooling reachable from the shipped mod and build script

**File:** `tethys-mod/src/main/java/dev/tethys/Tethys.java:36-38`, `tethys-mod/build.gradle` (`prepareProbeRun`)
**Issue:** The mod constructor registers `TethysProbe` whenever `-Dtethys.probe.out` is set. The probe then writes to that path and, with `tethys.probe.exit=true`, calls `server.halt(false)`. That is only reachable through JVM arguments, so it is low risk, but it is dev code in a release jar. `prepareProbeRun` also writes `eula=true` unprompted into the probe run directory, which accepts the Minecraft EULA on the developer's behalf.
**Fix:** Move the probe to a separate source set that is not packaged, or document both behaviours. Drop the automatic `eula=true` or require an explicit `-Ptethys.acceptEula`.

### IN-04: World pin comment says it pins "the settings"; column settings are not pinned

**File:** `tethys-jni/src/engine.rs:30-34, 139-160`
**Issue:** `pin_text` covers engine/schema version, seed, `world` params and stage params, but not `ColumnSettings` (`vertical_m_per_block`, sea level, min/max y). This follows DEC-A08 (chunk-time settings never enter cache keys), but it means that changing `vertical_m_per_block` or the noise-settings sea level on an existing world is accepted silently and produces a visible seam at the edge of already-generated chunks. The doc string on `WORLD_PIN` ("pins the settings the world was generated with") overstates what it protects.
**Fix:** Either record the column settings in `world.pin` and refuse a mismatch, or reword the comment to say they are intentionally excluded and rely on the level.dat codec to freeze them.

### IN-05: Spawn can sit above the dimension when the peak is clamped

**File:** `tethys-engine/src/column.rs:236-243`
**Issue:** `find_spawn` returns `y = surface_y + 1` with no check against `max_y`. A real-height peak above `max_y` (about 1256 blocks at 7 m/block for an 8.8 km mountain) is clamped to `max_y` by `column_from_height`, so spawn would be `max_y + 1`, outside the build range. Unlikely because spawn picks the dry cell nearest the continent centre, but nothing prevents it.
**Fix:** Skip candidates with `column.surface_y >= s.max_y` in the scan.

### IN-06: Architecture mapping is loose and extracted natives accumulate

**File:** `tethys-mod/src/main/java/dev/tethys/nativebridge/NativeLibrary.java:79-80, 62-77`
**Issue:** `arch.contains("arm")` maps 32-bit ARM to `aarch64`, and every unrecognised architecture (x86 32-bit, ppc64le, riscv64) silently maps to `x86_64`, so the failure shows up later as an `UnsatisfiedLinkError` instead of a clear "unsupported architecture" message. Each archive hash gets a new `.tethys/natives/<hash>` directory and old ones are never removed.
**Fix:** Match `aarch64|arm64` and `amd64|x86_64|x64` explicitly and throw `UnsupportedOperationException` otherwise. Delete sibling hash directories after a successful extract.

---

_Reviewed: 2026-11-22_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: quick_
