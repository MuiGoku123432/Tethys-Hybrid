# Phase 2: Native Bridge and First Chunks - Research

**Researched:** 2026-11-21
**Domain:** Rust JNI cdylib (six-target cross build), NeoForge 1.21.1 custom chunk generator, TerraBlender biome hooking, GitHub Actions determinism CI
**Confidence:** HIGH on packaging, JNI and TerraBlender mechanics (each probed or read from bytecode this session); MEDIUM on Minecraft-internal method signatures (not decompiled locally, FTF fork used as precedent)

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

### Layout, packaging and CI
- **D-01:** The Java mod goes in a top-level `tethys-mod/` (Gradle, NeoForge only, Java 21, single module, no Architectury/multi-loader). The JNI cdylib is a new top-level workspace crate (working name `tethys-jni`). Its only dependencies are `tethys-engine` and `jni`. Cross-builds always use `-p tethys-jni` so that GUI and server dependencies (eframe/wgpu, axum/tokio) never enter the native (Phase 1 D-01, DEC-P11-02).
- **D-02:** The natives follow Sable 2.0.6's layout. The six libraries go into one zip, LZ4-frame compressed as a build step, and ship as a resource in the mod jar. At runtime Java extracts the library matching `os.name`/`os.arch` to a versioned directory under the game dir (e.g. `<gamedir>/.tethys/natives/<ver>/`), using lz4-java over `ZipInputStream`, then calls `System.load`. Loading is **lazy**, on the first logical-server use of the Tethys generator, never in the mod constructor and never on a physical client. A client joining a dedicated server never loads the native. No new Rust dependency is added for compression.
- **D-03:** The natives are built by one pinned Docker image: Rust 1.98.1 to match `rust-toolchain.toml`, with `--locked`. It uses `cargo-zigbuild` for Linux and macOS and `cargo-xwin` for windows-msvc, building `--release` for all six triples. Gradle assembles the jar from the Docker output. Release builds must keep `panic = "unwind"`, because PKG-02 depends on it.
- **D-04 (user):** If the macOS natives cannot be linked or ad-hoc signed inside Docker, the two macOS targets fall back to GitHub macOS runners. Docker is tried first. The deviation from PKG-01's "one pinned Docker toolchain" wording is recorded in PROJECT.md.
- **D-05:** ENG-08 is met by a **native-runner CI matrix**, not emulation. On each of the six target platforms, CI builds `tethys-cli` (never the viewer) and runs `generate` on a small fixed set of seeds and k at 4096-8192 blocks. Each run emits a path-to-blake3 manifest, and a final job diffs the manifests. This needs one small new output, a hash manifest from the CLI, built on `hash_tree`/`compare_trees`. The full 3x3 release determinism grid (~133 s) is too slow for every target, so CI uses a cut-down set.

### Column function and vertical mapping
- **D-06:** The column function is a new module in `tethys-engine`, so the ENG-04 clippy bans apply to it. It is a pure function of (loaded continent data, block x, z, `ColumnSettings`). It returns the surface block y, the water block y and a material code. It finds the covering continent with `continent_cell_for_block` + `continent_spec`. A block outside that continent's square domain is open ocean at `crust::ABYSS_DEPTH_M` and needs no simulation. The viewer's block zoom (Phase 6) calls the same function.
- **D-07:** Heights come from `relief/height` by **bilinear interpolation** at 8 blocks per cell, using the cell-centre convention. Bicubic is not used because it overshoots, and `grid::upsample_bspline` is not used because it is approximating: it shaves peaks and shifts shorelines. The private `bilinear` in `tethys-render/src/profile.rs` moves into the engine and render reuses it.
- **D-08:** Vertical mapping lives in an engine `ColumnSettings` with these fields: `vertical_m_per_block` (default 7.0), `sea_level_y` (64), `min_y` and `max_y`. It is **not** part of `WorldParams` or the cache key (DEC-A08, DEC-P12-03). `VERTICAL_M_PER_BLOCK_DEFAULT` moves into the engine and `tethys-render` re-exports it. The settings, plus any world-param overrides such as `world.metres_per_block` (passed via `Overrides::from_json_bytes`), travel in the generator's codec/preset JSON, so they are **pinned per world** rather than set in a global mod config.
- **D-09 (user):** The dimension type is `min_y -64`, `height 1088` (build top 1024), with the other flags copied from the overworld. The linear 7 m/block mapping is **clamped at the world floor**. The shelf (~-150 m, ~21 blocks) is real, while the continental slope and abyss clamp flat at ~128 blocks below sea. A future change to min_y must happen before saves matter, because it invalidates existing worlds.
- **D-10:** Phase 2 materials are a minimal u8 code per column:
  - a stone body
  - a soil/grass cap on land
  - sand/gravel on the sea floor

  Java maps each code to blocks. There are no strata (Phase 5). The sea is filled to sea level. Lake and river water is Phase 5. Carvers are switched off for now (empty override), and features and structures keep their base-class defaults.

### Data residency and the JNI boundary
- **D-11:** **Data residency (record in PROJECT.md):** each continent is simulated in-process on first need through the existing `pipeline::generate` with `Request{ out_dir: <world save>/tethys/, through: Some("relief") }`. Because the cache is content-addressed, "simulate or load saved map files" is the same call. After loading, the native handle keeps only the layers the column function reads (`relief/height`) and drops the rest. Continents the player never reaches are never simulated. Measured on this machine (release):

  | Continent | Cold | Warm | Peak RSS (cold) |
  |---|---|---|---|
  | 8k | 1.6 s | 0.09 s | 246 MB |
  | 16k | 4.1 s | 0.34 s | 919 MB |

  The resolved world params and the engine version are saved with the world, so a mod update cannot silently re-simulate under new keys and leave seams. Simulation stays a separable blocking step because Phase 3 adds hydrology cost.
- **D-12:** The JNI shape is **one `long` handle per engine instance** (per server/world). Inside it is a per-continent cache, `RwLock<BTreeMap<(i32,i32), Arc<..>>>` with once-init, so two worldgen threads never simulate the same continent twice. Entry points:
  - `create(seed, dir, overridesJson, settings) -> long`
  - `fillChunk(handle, cx, cz, int[] surfaceY, int[] waterY, byte[] material)`, writing into preallocated 256-entry arrays (one batched call per chunk)
  - `columnAt`, which answers `getBaseHeight`/`getBaseColumn` from the same function
  - `findSpawn`
  - `destroy`

  `destroy` must not race in-flight calls. The planner picks the lifetime mechanism. The seed is a Java `long` cast to `u64`.
- **D-13:** Every `extern "C"` entry wraps `catch_unwind(AssertUnwindSafe(..))`. A panic, or an `EngineError` variant, throws a typed Java exception and the function returns a sentinel. A dedicated self-test entry point, off the chunk path and exercised by a Java test, injects a panic and an engine error to prove success criterion 3.
- **D-14:** Spawn is handled explicitly, on land in continent (0,0). Block (0,0) is never inside continent (0,0): its origin is >= ~410 blocks away. A native "nearest land to continent centre" query (`findSpawn`) drives it. The mechanism, either the NeoForge spawn-position event or a generator override, is the planner's choice after research. A mixin is the last resort.

### NeoForge integration and BIO-01
- **D-15:** The generator is a custom `ChunkGenerator` registered in `Registries.CHUNK_GENERATOR`. A datapack ships `worldgen/world_preset/tethys.json`, added to the `minecraft:normal` world_preset tag, plus a custom `dimension_type`. "New world" picks the Tethys preset, and a dedicated server uses `level-type`. It does **not** replace `minecraft:overworld`; the FTF fork used the same pattern.
- **D-16:** The BIO-01 spike runs before any climate stage exists. It uses a **throwaway, non-pipeline stub**:
  - continentalness, depth and erosion come from the real column height and slope
  - temperature, humidity and weirdness come from hash noise

  These six values feed a `Climate.Sampler` behind the standard `minecraft:multi_noise` biome source with the `minecraft:overworld` preset, which TerraBlender hooks. The test passes if a biome-grid sample contains Regions Unexplored biomes with no Tethys per-biome table. Otherwise the failure is recorded in PROJECT.md and the explicit climate-to-biome mapping is adopted for Phase 4 (BIO-02). The stub must never become a pipeline stage. The spike should prefer building the sampler without a mixin. If that is impossible, record it.

### Claude's Discretion
- The exact crate/module names, the Gradle plugin choice (ModDevGradle vs alternatives) and wrapper bootstrap, the extraction directory name, the exception class names and the exact native-handle lifetime mechanism.
- The fixed seed/k set and sizes for the ENG-08 CI manifest.
- How the Java side schedules a first-need simulation, either inside `fillChunk` or through a separate `prepare(k)` call, as long as D-11 and D-12 hold.

### Re-evaluate during the phase (record outcomes in PROJECT.md)
- DEC-P12-04 (50 m/block) is re-judged by walking chunks in game.
- The 01.2 deferred item: re-judge old worn ranges against young high ranges in game.

### Deferred Ideas (OUT OF SCOPE)
- Two vertical scales (a coarser one below sea) or a deep world (min_y about -768) for readable ocean slopes and trenches. Rejected for now in favour of clamping (D-09). Revisit if flat ocean floors bother in-game review.
- Pruning old cache keys in the world save (about 250 MB per 16k continent per key version).
- Pre-generating continents in the background or in a separate process (the DEC-01 background trigger is not part of the POC).
- Replacing the pack's `minecraft:overworld` (DEC-D01).
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| ENG-08 | CI builds the engine for all six native targets and compares blake3 hashes of every stage output across them | All six GitHub-hosted labels exist for a private repo (Environment Availability); `generate` full pipeline at 4096/8192 costs 1.7 s / 3.1 s on the dev Mac; `hash_tree`/`compare_trees` already exist; CI shape in Pattern 8 |
| PKG-01 | Six natives cross-built in Docker on a pinned toolchain, one compressed archive in the jar, extracted and loaded at startup, generating side only | Six-target build reproduced with the real `tethys-engine` linked (Pattern 7); zig 0.16.0 + cargo-zigbuild 0.24.1 + cargo-xwin 0.23.1; Sable recipe reverse-engineered from its binaries; lz4 CLI frame stream verified against lz4-java 1.8.0 (Pattern 3) |
| PKG-02 | JNI boundary never lets a Rust panic crash the JVM; typed Java exceptions | jni 0.22.4 `EnvUnowned::with_env` + custom `ErrorPolicy`, run against a real JVM this session (Pattern 2) |
| COL-01 | One Rust column function: surface height, water level, materials; columns outside every continent are ocean | Pattern 1 (module placement, bilinear move, outside-domain rule) |
| COL-02 | Mod obtains covering continent by `(seed, k)`, fills the chunk from one batched JNI call, base-height queries from the same data | Patterns 2, 4, 5 (handle shape, generator overrides, seed binding) |
| COL-03 | Custom dimension type, build top about y 1024, metres-to-height is a chunk-time setting | Pattern 4 datapack set (dimension type, noise settings, preset, tags); `min_y -64`/`height 1088` limits |
| BIO-01 | Spike: Tethys-fed `MultiNoiseBiomeSource` with TerraBlender + Regions Unexplored, or fallback | TerraBlender 4.1.0.8 bytecode analysis: it only touches `NoiseBasedChunkGenerator` subclasses whose dimension type is in `terrablender:overworld_regions`; Pattern 6 spike harness with a control run |
</phase_requirements>

## Summary

The phase is feasible as locked, and the highest-risk unknowns are now answered by evidence rather than assumption. A six-target cdylib that links the real `tethys-engine` plus `jni` was built this session for all six triples with zig 0.16.0 + cargo-zigbuild 0.24.1 (Linux, macOS, with no Apple SDK) and cargo-xwin 0.23.1 (windows-msvc x86_64 and aarch64). The aarch64 macOS dylib comes out linker-signed ad-hoc, passes `codesign --verify`, and loaded and ran inside a real JDK 21. Sable's own shipped binaries show the same recipe (cargo-zigbuild in a `/io` Docker mount, glibc 2.17 floor, `minos 13.0`, MSVC DLLs). So D-04's macOS-runner fallback is probably not needed, but must still be confirmed inside the pinned Linux Docker image.

The panic boundary works as designed: `jni` 0.22.4 catches panics in `EnvUnowned::with_env` and a custom `ErrorPolicy` turns both panics and engine errors into typed Java exceptions. This was run against a real JVM in a release build. The stock `ThrowRuntimeExAndDefault` only throws `java.lang.RuntimeException`, so D-13's "typed" requirement needs a small custom policy (about 40 lines, shown below).

The most consequential finding is for BIO-01. Decompiling TerraBlender 4.1.0.8 shows `LevelUtils.initializeBiomes` returns immediately unless the generator is a `NoiseBasedChunkGenerator`, and it only assigns regions to a dimension whose type is in the tag `terrablender:overworld_regions`. So the Tethys generator must **extend `NoiseBasedChunkGenerator`** (as FTF's does) and its custom dimension type must be added to that tag, otherwise TerraBlender silently does nothing and the spike "fails" for a fixable reason. The `Climate.Sampler` can be built without a mixin by overriding `createBiomes`.

**Primary recommendation:** Build in this order: (1) Docker six-target toolchain plus the typed-exception JNI skeleton, because they gate everything; (2) the engine column function and `tethys-jni` engine handle; (3) the NeoForge generator extending `NoiseBasedChunkGenerator` with the datapack set; (4) the BIO-01 spike with a no-TerraBlender control run; (5) CI and PROJECT.md decisions.

### Decisions this research refines (planner must honor, discuss-phase may want to confirm)

| # | CONTEXT item | Refinement | Evidence |
|---|---|---|---|
| R1 | D-15, D-16 | The custom generator must be a `NoiseBasedChunkGenerator` subclass and the custom dimension type must be listed in `terrablender:overworld_regions`; both are prerequisites for TerraBlender to act at all | TerraBlender bytecode (below) |
| R2 | D-03 | Pin zig **0.16.0 release**. A local `0.16.0-dev.1240` snapshot fails to link macOS cdylibs; 0.15.2 and 0.16.0 both link | probe runs |
| R3 | D-03, D-04 | No Apple SDK is needed in the image; macOS arm64 output is linker-signed ad-hoc automatically | probe runs |
| R4 | D-05 | All six runner labels exist for a **private** repo (arm64 Linux/Windows since 2026-01-29); macOS is the cost driver | GitHub docs |
| R5 | D-14 | The spawn event exists: `LevelEvent.CreateSpawnPosition` (cancellable) | NeoForge source |
| R6 | D-02 | `lz4-java` 1.8.0 is already on the Minecraft 1.21.1 classpath; no jarJar, no new dependency | Mojang version manifest |

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Column function (height, water, material) | Rust engine (`tethys-engine`) | — | D-06: one definition shared with the viewer's block zoom |
| Continent simulation / cache on first need | Rust native (`tethys-jni`, calls `pipeline::generate`) | Java triggers it | D-11; Java never sees map files |
| JNI marshalling, panic and error to exception | `tethys-jni` crate | Java exception classes | PKG-02 boundary |
| Native extraction and `System.load` | Java mod (logical server only) | Build (Gradle packs the archive) | D-02 lazy, never on a physical client |
| Block writing, heightmaps, bedrock, spawn | Java mod (`ChunkGenerator` subclass) | Rust supplies per-column ints | DEC-06: Java writes blocks |
| Biome selection | Vanilla `MultiNoiseBiomeSource` + TerraBlender mixins | Java builds the `Climate.Sampler` | BIO-01 route |
| World preset, dimension type, noise settings, tags | Datapack JSON in the mod jar | — | D-15 |
| Six-target build | Docker image (zig + xwin) | GitHub macOS runner only as D-04 fallback | PKG-01 |
| Cross-platform hash equality | GitHub native-runner matrix | `tethys` CLI manifest subcommand | ENG-08 |

## Standard Stack

### Core

| Library / tool | Version | Purpose | Why Standard |
|----------------|---------|---------|--------------|
| `jni` crate | 0.22.4 (published 2026-03-16) | JNI bindings, panic catching, `jni_mangle` | DEC-A02 pre-approved; 7.0M weekly downloads [VERIFIED: crates.io API + `gsd-tools package-legitimacy`: OK] |
| Rust | 1.98.1 (`rust:1.98.1-bookworm`, digest `sha256:93ce27a88655056a51dbdd8f5f2d7ddc071c7b0070fb288a37b5a285fc83971e`) | Matches `rust-toolchain.toml` | [VERIFIED: Docker Hub API] |
| Zig | 0.16.0 (released 2026-04-13) | Linker for Linux and macOS targets | [VERIFIED: ziglang.org index.json, sha256 checked on the macOS tarball] |
| `cargo-zigbuild` | 0.24.1 | Linux (glibc pinned) and macOS cross builds | [VERIFIED: crates.io, built and ran this session; `package-legitimacy`: OK] |
| `cargo-xwin` | 0.23.1 | windows-msvc x86_64 and aarch64 | [VERIFIED: crates.io, built and ran this session; `package-legitimacy`: OK] |
| NeoForge | 21.1.267 | Loader and Minecraft 1.21.1 | [CITED: NeoForgeMDKs/MDK-1.21.1-ModDevGradle gradle.properties]; newest 21.1.x in the NeoForge Maven metadata [VERIFIED: maven-metadata.xml] |
| ModDevGradle (`net.neoforged.moddev`) | 2.0.148 | Single-module NeoForge build | [CITED: MDK build.gradle]; latest per Gradle plugin portal metadata [VERIFIED] |
| Gradle | 9.2.1 (MDK wrapper) | Build | [CITED: MDK gradle-wrapper.properties]; 9.9.2 is current [VERIFIED: services.gradle.org] but 9.2.1 is the MDK-tested pairing |
| JDK | Temurin/OpenJDK 21 | Java toolchain | [VERIFIED: `java -version` 21.0.12.1 on this machine] |
| `org.lz4:lz4-java` | 1.8.0, **provided by Minecraft 1.21.1** | `LZ4FrameInputStream` | [VERIFIED: Mojang `1.21.1.json` libraries list contains `org.lz4:lz4-java:1.8.0`] |
| `lz4` CLI | any 1.9+ | Build-time frame compression | [VERIFIED: `lz4 -9 -c` output decoded by lz4-java 1.8.0 `LZ4FrameInputStream` over `ZipInputStream`] |
| TerraBlender | 4.1.0.8 | BIO-01 test pack | Latest for 1.21.1 NeoForge (2025-01-05) [VERIFIED: Modrinth API]; pack uses the same jar |
| Regions Unexplored | 0.6.2-neoforge-21.1 (requires `lithostitched` >= 1.7.9; pack has 1.8.0) | BIO-01 test pack | [VERIFIED: jar `neoforge.mods.toml`] |

### Supporting

| Library | Version | Purpose | When to Use |
|---------|---------|---------|-------------|
| JUnit Jupiter | current stable at plan time | Plain-Java tests of `TethysNative` (no Minecraft types) | PKG-02 panic/engine-error test; loader test |
| `actions/checkout`, `actions/upload-artifact`, `actions/download-artifact`, `actions/setup-java` | pin by commit SHA | CI | Official GitHub actions only; no third-party Rust action needed |

### Alternatives Considered

| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| `lz4` CLI at build time | lz4-java in a Gradle `buildSrc` task | Avoids an apt package but adds Java build code; the CLI is simpler and verified |
| Parchment mappings | Default Mojang names | Parchment adds a dependency and a version to pin; not needed for this phase |
| windows-gnu via zigbuild | windows-msvc via xwin | Sable ships msvc (imports `VCRUNTIME140.dll`); xwin works for both archs, so keep msvc |
| `lz4_flex` Rust crate | none | Rejected by D-02 (no new Rust dependency) |

**Installation (inside the Docker image, not on the dev machine):**
```bash
cargo install --locked cargo-zigbuild@0.24.1 cargo-xwin@0.23.1
rustup target add x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu \
  x86_64-apple-darwin aarch64-apple-darwin x86_64-pc-windows-msvc aarch64-pc-windows-msvc
# zig 0.16.0 tarball, sha256 pinned:
#   x86_64-linux  70e49664a74374b48b51e6f3fdfbf437f6395d42509050588bd49abe52ba3d00
#   aarch64-linux ea4b09bfb22ec6f6c6ceac57ab63efb6b46e17ab08d21f69f3a48b38e1534f17
```

**Version verification:** versions above were read from crates.io, the NeoForge and Gradle plugin Maven metadata, the Docker Hub API and `ziglang.org/download/index.json` on 2026-11-21.

## Package Legitimacy Audit

| Package | Registry | Age | Downloads | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| jni | crates.io | 10 yrs | 7.07M/wk | github.com/jni-rs/jni-rs | OK | Approved (DEC-A02) |
| cargo-zigbuild | crates.io | 4 yrs | 155K/wk | github.com/rust-cross/cargo-zigbuild | OK | Approved; build tool in Docker only, not a project dependency |
| cargo-xwin | crates.io | 4 yrs | 83K/wk | github.com/rust-cross/cargo-xwin | OK | Approved; build tool in Docker only |
| lz4_flex | crates.io | 6 yrs | 4.1M/wk | github.com/pseitz/lz4_flex | OK | **Not used** (D-02 forbids a new Rust dependency) |
| org.lz4:lz4-java | Maven Central | n/a | n/a | github.com/lz4/lz4-java (archived 2025-12-02) | not covered by the seam | Not added: provided by Minecraft 1.21.1. Note CVE-2025-12183 for the archived project; it affects decompressing untrusted input, and Tethys only decompresses its own jar resource |
| net.neoforged.moddev, NeoForge, TerraBlender, Regions Unexplored | Gradle portal / NeoForge Maven / Modrinth | n/a | n/a | official | the seam supports crates, npm and pypi only | [CITED: MDK] / [VERIFIED: Modrinth API]; no `[SLOP]` or `[SUS]` flags possible to compute |

**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none

`jni` pulls 25 transitive packages (jni-macros, combine, simd_cesu8, thiserror 2, log, syn and friends) [VERIFIED: `cargo tree` on a scratch crate]. All are build-time or tiny; the engine itself still has no new dependency. Adding `jni` also adds these to `Cargo.lock`; the user pre-approved `jni` (DEC-A02) but the planner should mention the transitive set in the plan.

## Architecture Patterns

### System Architecture Diagram

```
                      BUILD TIME (Docker, pinned digest)
 tethys-jni (cdylib) --cargo zigbuild--> linux x64/arm64 (.2.17), macOS x64/arm64
        |             \--cargo xwin----> windows-msvc x64/arm64
        v
 six libs --zip--> lz4 -9 --> tethys_natives.zip.l4z --Gradle processResources--> mod jar
                                                                       |
 RUNTIME (logical server only: dedicated server or integrated server)  |
 world creation: preset tethys:tethys -> LevelStem(dimension_type tethys:overworld,
                 generator tethys:tethys [extends NoiseBasedChunkGenerator])
        |
 ServerAboutToStartEvent --> bind(seed, <world>/tethys/, ColumnSettings, overrides)  (Java object only)
        |
 first fillFromNoise / spawn --> NativeLibrary.ensureLoaded()  (lazy, extract + System.load)
        |                           |
        |                           v
        |              TethysNative.create(seed, dir, json, settings) -> long handle
        v
 chunk (cx,cz) --> TethysNative.fillChunk(handle, cx, cz, int[256] surfaceY, int[256] waterY, byte[256] material)
        |                  Rust: per-continent cache (Mutex per key) -> pipeline::generate(through "relief")
        |                         -> keep relief/height -> column_at() x 256 -> arrays   [catch_unwind]
        v                                                             |
 Java writes sections: bedrock at min_y, stone, soil/sand cap, water to sea level;        | panic/EngineError
 primes OCEAN_FLOOR_WG / WORLD_SURFACE_WG heightmaps                                       v
        |                                                          typed Java exception (JVM stays up)
        v
 createBiomes override: Climate.Sampler(6 DensityFunctions) --> chunk.fillBiomesFromNoise(resolver, sampler)
        |
 MultiNoiseBiomeSource.getNoiseBiome(...)  <-- TerraBlender MixinMultiNoiseBiomeSource (regions) <-- RU regions

 CreateSpawnPosition (cancel) --> findSpawn(handle) --> getSettings().setSpawn(pos, 0)
```

### Recommended Project Structure

```
Cargo.toml                    # members += "tethys-jni"
tethys-engine/src/column.rs   # ColumnSettings, ContinentColumns, column_at, bilinear (moved from render)
tethys-jni/
├── Cargo.toml                # crate-type = ["cdylib"]; deps: tethys-engine, jni = "0.22"
└── src/{lib.rs, error.rs, engine.rs}   # lib.rs = thin JNI exports; engine.rs = JVM-free logic (unit-testable)
tethys-cli/src/               # new `manifest` subcommand over determinism::hash_tree
tethys-mod/
├── build.gradle, settings.gradle, gradle.properties, gradle/wrapper/
├── docker/Dockerfile.natives, docker/build-natives.sh
└── src/main/
    ├── java/dev/tethys/...   # Tethys.java (@Mod), TethysChunkGenerator, nativebridge/{TethysNative, NativeLibrary, exceptions}
    └── resources/
        ├── META-INF/neoforge.mods.toml
        └── data/{tethys/dimension_type, tethys/worldgen/{noise_settings,world_preset}, minecraft/tags/worldgen/world_preset/normal.json,
                  terrablender/tags/dimension_type/overworld_regions.json}
.github/workflows/ci.yml
```

### Pattern 1: Column function in the engine

**What:** new `tethys-engine/src/column.rs`, pure function of `(&ContinentColumns, x, z, &ColumnSettings)`. The covering continent comes from `continent_cell_for_block` + `continent_spec`; a block outside `[origin, origin + size_blocks)` returns the abyss without a simulation.
**Reuse check (manual; Gortex localization was inconclusive):** `bilinear` exists only as a private fn in `tethys-render/src/profile.rs:48`; move it to the engine and have render `use` it (three uses: profile, column, later viewer block zoom). `read_cell`/`load_layer` read a layer from a `Run` (`tethys-render/src/lib.rs:175`) and need `tethys-render` types, so the column loader needs its own small `mapfile::read` + layer lookup; extract the shared bit per CONTEXT.
**Verified values this skeleton relies on:**
- `pub const BLOCKS_PER_CELL: i64 = 8;` [VERIFIED: tethys-engine/src/continent.rs:14]
- `pub const ABYSS_DEPTH_M: f64 = 5500.0;` [VERIFIED: tethys-engine/src/stages/crust.rs:52]
- `pub const VERTICAL_M_PER_BLOCK_DEFAULT: f64 = 7.0;` [VERIFIED: tethys-render/src/profile.rs:15]
- relief output layer `name: "height"`, `units: "m"`, `dtype: DType::F32` [VERIFIED: tethys-engine/src/stages/relief.rs:18-25]
- `Request { seed, k, overrides, out_dir, through, no_cache }` and `Run { continent, continent_path, stages, param_hash }`, `StageRecord.path` [VERIFIED: tethys-engine/src/pipeline.rs:15-44, read this session]
- `WorldParams` defaults `metres_per_block: 50.0`, `sea_level_m: 0.0`, `spacing_blocks: 20480` [VERIFIED: tethys-engine/src/params.rs:61-72]

```rust
// Skeleton only; names are the planner's call. ENG-04: no powf/exp/ln; floor/sqrt/abs are fine.
pub struct ColumnSettings { pub vertical_m_per_block: f64, pub sea_level_y: i32, pub min_y: i32, pub max_y: i32 }
pub struct Column { pub surface_y: i32, pub water_y: i32, pub material: u8 }

pub fn column_at(c: &ContinentColumns, x: i64, z: i64, s: &ColumnSettings) -> Column {
    // cell-centre convention: block centre -> fractional cell coordinate
    let u = ((x - c.origin_x) as f64 + 0.5) / BLOCKS_PER_CELL as f64 - 0.5;
    let v = ((z - c.origin_z) as f64 + 0.5) / BLOCKS_PER_CELL as f64 - 0.5;
    let h_m = bilinear(&c.height, c.w, c.h, u.clamp(0.0, (c.w - 1) as f64), v.clamp(0.0, (c.h - 1) as f64));
    to_column(h_m, s)               // floor(sea_level_y + h_m / s.vertical_m_per_block), clamp to min_y + 1
}
```

`ContinentColumns` retains only `relief/height` (`Vec<f32>`, `width_cells` x `height_cells`) plus `origin_x/origin_z`, as D-11 says (16k continent = 2048 x 2048 x 4 B = 16 MB).

### Pattern 2: `tethys-jni` crate (verified end to end)

A probe crate (`jni = 0.22.4`, `crate-type = ["cdylib"]`, release profile, default `panic = "unwind"`) was loaded with `System.load` in JDK 21 and run. Output: `ok=42`; the injected panic became `probe.NativePanicException: rust panic: injected panic 1`; the injected engine error became `probe.EngineException: injected engine error`; an out-of-bounds Rust index became a typed exception; `set_region` into a too-short `int[]` returned `IndexOutOfBounds` as an exception; and the JVM stayed alive ("JVM alive") [VERIFIED: probe run, scratch dir]. The pattern:

```rust
// Source: jni 0.22.4 src/errors/policy.rs + src/env.rs (read from the .crate), shape verified by probe run.
use jni::errors::{Error, ErrorPolicy};
use jni::objects::{JClass, JIntArray, JByteArray};
use jni::strings::JNIString;
use jni::sys::jlong;
use jni::{Env, EnvUnowned, jni_mangle, jni_str};

enum BridgeError { Jni(Error), Engine(tethys_engine::pipeline::EngineError) /* + Handle, Argument */ }
impl From<Error> for BridgeError { /* required: with_env needs E: From<jni::errors::Error> */ }
// impl Display + std::error::Error for BridgeError

struct ThrowTyped;
impl<T: Default> ErrorPolicy<T, BridgeError> for ThrowTyped {
    type Captures<'a: 'b, 'b> = ();
    fn on_error<'a: 'b, 'b>(env: &mut Env<'a>, _c: &mut (), err: BridgeError) -> jni::errors::Result<T> {
        if env.exception_check() { return Ok(T::default()); }          // already pending (JavaException)
        let _ = env.throw_new(jni_str!("dev/tethys/nativebridge/TethysEngineException"), JNIString::new(err.to_string()));
        Ok(T::default())                                                 // throw_new returns Err(JavaException) after throwing: ignore it
    }
    fn on_panic<'a: 'b, 'b>(env: &mut Env<'a>, _c: &mut (), payload: Box<dyn std::any::Any + Send>) -> jni::errors::Result<T> {
        // downcast &'static str, then String, else "non-string panic payload"
        let _ = env.throw_new(jni_str!("dev/tethys/nativebridge/TethysPanicException"), JNIString::new(text));
        Ok(T::default())
    }
}

#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn fill_chunk<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>, handle: jlong, cx: i32, cz: i32,
                          surface_y: JIntArray<'local>, water_y: JIntArray<'local>, material: JByteArray<'local>) {
    env.with_env(|env| -> Result<(), BridgeError> { /* get handle, fill 256, surface_y.set_region(env, 0, &buf)? */ Ok(()) })
       .resolve::<ThrowTyped>()
}
```

Facts to rely on:
- `#[jni_mangle("pkg.Class")]` generates `Java_pkg_Class_<lowerCamelCase of the Rust name>` and forces `extern "system"`; `fill_chunk` becomes `fillChunk` [CITED: jni 0.22.4 docs/macros/jni_mangle.md].
- Static native methods receive `JClass`; instance ones `JObject`. Pick static methods and a final `TethysNative` class.
- `JIntArray::set_region(&self, env, start, &[i32])` and `get_region` exist; they return `IndexOutOfBounds` rather than writing past the end [VERIFIED: jni-0.22.4/src/objects/jprimitive_array.rs:325-340]. Copy rows into a Rust `[i32; 256]` first and `set_region` once per array: three JNI calls per chunk.
- `env.throw_new(class, msg)` needs `msg: AsRef<JNIStr>`; use `JNIString::new(String)` for runtime text [VERIFIED: probe].
- Do not use `with_env_no_catch`.
- `panic = "unwind"` is the Cargo default; do not add `panic = "abort"` anywhere in the workspace profile. Add a CI assertion (see Pitfall 3).
- Rust's default panic hook still prints the message to stderr; that is acceptable (it lands in the game log).

Handle lifetime (planner's call per D-12). Recommended: Rust side `Arc<Engine>` leaked with `Arc::into_raw` as the `jlong`; each call does `Arc::increment_strong_count` + `Arc::from_raw`; `destroy` drops one count. Java side guards use-after-destroy with a `ReentrantReadWriteLock` (fills take the read lock, `destroy` takes the write lock and flips a closed flag). C2ME and similar mods call `fillFromNoise` from many threads, so concurrent reads must be supported.

Continent cache (D-12): `RwLock<BTreeMap<(i32,i32), Arc<Mutex<Option<Arc<ContinentColumns>>>>>>`. Take the read lock to find the slot, insert under the write lock if absent, then lock the slot's `Mutex` and simulate **inside it** if `None`. Two threads on the same continent serialise on the slot; other continents proceed. Do not cache an `Err` (disk errors can be transient). A panic inside the simulation poisons that slot; map poison to an engine error rather than `unwrap` (the self-test panic must not hold these locks).

### Pattern 3: Native extraction and load (Sable layout, reverse-engineered)

Sable 2.0.6's shipped files [VERIFIED: unzip + javap of the jars in the pack]:
- resource `natives/sable_rapier/sable_rapier_binaries.zip.l4z`, magic `04 22 4D 18` (LZ4 frame), containing exactly six entries: `sable_rapier_x86_64_macos.dylib`, `sable_rapier_aarch64_macos.dylib`, `sable_rapier_x86_64_linux.so`, `sable_rapier_aarch64_linux.so`, `sable_rapier_x86_64_windows.dll`, `sable_rapier_aarch64_windows.dll`.
- loader `Rapier3D.loadLibrary`: `getResourceAsStream` -> `LZ4FrameInputStream` -> `ZipInputStream`, pick the entry whose name equals the computed `<arch>_<os>` name, `Files.copy` it into `<gamedir>/.sable/natives` (falls back to `user.dir`), `System.load(absolutePath)`; unknown OS falls back to linux with a warning.

Tethys should copy that shape with these changes:
1. Directory `<gamedir>/.tethys/natives/<version-or-hash>/`; if the target file already exists with the expected size or hash, **reuse it** instead of delete-and-rewrite (Sable deletes first, which fails on Windows when another instance has the DLL mapped). Write to a temp file in the same directory and `Files.move(..., ATOMIC_MOVE)`.
2. Select the entry **by exact name equality only**; never build a path from an entry name that was not computed locally (zip-slip).
3. Dev/test override: if system property `tethys.native.path` is set, `System.load` that file and skip extraction. This lets plain JUnit tests run against `target/release/libtethys_jni.*` without a jar.
4. `arch`: `os.arch` containing `aarch64` or `arm` maps to `aarch64`, else `x86_64` (what Sable's bytecode does); `os.name` contains `mac`/`darwin`, `win`, else linux.
5. Call `NativeLibrary.ensureLoaded()` (holder-class idiom, once, thread safe) only from `TethysNative`-using code paths that run on a logical server: generator construction must not load it, because the create-world screen decodes the generator on a physical client.

Build side: `zip -X -9`, then `lz4 -9 -q -c in.zip > out.zip.l4z`; this exact output decoded correctly with lz4-java 1.8.0 over `ZipInputStream` [VERIFIED: ran `T.java` against it].

### Pattern 4: The generator and datapack set

**Class:** `final class TethysChunkGenerator extends NoiseBasedChunkGenerator` with a `MapCodec`, registered through `DeferredRegister<MapCodec<? extends ChunkGenerator>>` on `Registries.CHUNK_GENERATOR` (FTF registers into `BuiltInRegistries.CHUNK_GENERATOR` the same way [VERIFIED: FTF `FTFChunkGenerators.java:19`]). FTF's codec is `RecordCodecBuilder.mapCodec` with `biome_source` and `settings` fields [VERIFIED: TerraForgedChunkGenerator.java:49-53]; Tethys adds its pinned settings object (`column` settings + `overrides` JSON string).

**Why `NoiseBasedChunkGenerator`:** TerraBlender (R1), and `ChunkMap` builds `RandomState` from `generatorSettings()` for that class [ASSUMED: vanilla behaviour from memory; FTF relies on it]. Subclass it but bypass its noise fill, as DEC-07 wants.

**Overrides that FTF's subclass confirms as the real 1.21.1 signatures** [VERIFIED: TerraForgedChunkGenerator.java lines 234, 366-373, 400, 474-496, 500-511, 564-578]:
- `protected MapCodec<? extends ChunkGenerator> codec()`
- `CompletableFuture<ChunkAccess> createBiomes(RandomState, Blender, StructureManager, ChunkAccess)`
- `int getBaseHeight(int x, int z, Heightmap.Types, LevelHeightAccessor, RandomState)`
- `CompletableFuture<ChunkAccess> fillFromNoise(Blender, RandomState, StructureManager, ChunkAccess)`
- `void buildSurface(WorldGenRegion, StructureManager, RandomState, ChunkAccess)`
- `void applyCarvers(WorldGenRegion, long seed, RandomState, BiomeManager, StructureManager, ChunkAccess, GenerationStep.Carving)` (override to a no-op for D-10)
- plus `getBaseColumn(int x, int z, LevelHeightAccessor, RandomState) -> NoiseColumn` for structures and `getSeaLevel()`, `getMinY()`, `getGenDepth()` which come from the `NoiseGeneratorSettings` holder [ASSUMED].

**What Java writes per chunk** (use `LevelChunkSection.setBlockState(x&15, y&15, z&15, state, false)` as vanilla's fill does, then prime `OCEAN_FLOOR_WG` and `WORLD_SURFACE_WG` heightmaps) [ASSUMED: from memory of vanilla `doFill`; confirm by decompiling in Wave 0]:
- bedrock at `min_y`: vanilla bedrock comes from the overworld **surface rules**, which `buildSurface` no-op skips, so without this the world floor is void (Pitfall 6);
- stone from `min_y + 1` to `surface_y`, with the soil/grass cap on land and sand/gravel on the sea floor from the material code;
- water from `surface_y + 1` up to `sea_level_y - 1` where `surface_y < sea_level_y - 1` (state the convention once: water fills `y < sea_level_y`, and `NoiseGeneratorSettings.sea_level` must equal `sea_level_y`) [ASSUMED vanilla semantic; verify with a flat-ocean chunk];
- start simple (per-block loop), measure, and only then add a "section fully below every surface" fast path. PERF is record-only this phase.

**Datapack files** (all paths in the mod jar's `data/`):

| File | Content | Provenance |
|------|---------|------------|
| `tethys/dimension_type/tethys_overworld.json` | copy the overworld fields; set `min_y -64`, `height 1088`, and raise `logical_height` | field set copied verbatim from a 1.21.1-era overworld override at `modreverser/terra-thunder/data/minecraft/dimension_type/overworld.json` (`"ambient_light": 0.0, "bed_works": true, "coordinate_scale": 1.0, "effects": "minecraft:overworld", "has_ceiling": false, "has_raids": true, "has_skylight": true, "height": 2096, "infiniburn": "#minecraft:infiniburn_overworld", "logical_height": 384, "min_y": -64, "monster_spawn_block_light_limit": 0, "monster_spawn_light_level": {"type": "minecraft:uniform", "value": {"max_inclusive": 7, "min_inclusive": 0}}, "natural": true, "piglin_safe": false, "respawn_anchor_works": false, "ultrawarm": false`) [VERIFIED: file read]. That pack already runs `height: 2096`, which is evidence a 1.21-line datapack tall overworld loads |
| `tethys/worldgen/noise_settings/tethys.json` | `noise.min_y -64`, `noise.height 1088`, `sea_level` = `sea_level_y`, `aquifers_enabled false`, `ore_veins_enabled false`, `default_block` stone, `default_fluid` water, a minimal all-constant `noise_router` | structure [ASSUMED from memory of the 1.21.1 schema; validate by loading]. `1088 % 16 == 0`; min_y + height = 1024 |
| `tethys/worldgen/world_preset/tethys.json` | `minecraft:overworld` stem: `type tethys:tethys_overworld`, `generator {type tethys:tethys, biome_source {type minecraft:multi_noise, preset minecraft:overworld}, settings tethys:tethys, column {...}}`; copy the nether and end stems from FTF's preset | stem layout [VERIFIED: FTF `freeterraforged.json`, which also keeps vanilla end and nether] |
| `minecraft/tags/worldgen/world_preset/normal.json` | `{"values": ["tethys:tethys"]}` | [VERIFIED: FTF `normal.json`] |
| `terrablender/tags/dimension_type/overworld_regions.json` | `{"replace": false, "values": ["tethys:tethys_overworld"]}` | tag path and shape [VERIFIED: TerraBlender-neoforge-1.21.1-4.1.0.8.jar contains `data/terrablender/tags/dimension_type/overworld_regions.json` with `"replace": false, "values": ["minecraft:overworld"]`] |

Dimension limits: `min_y` -2032..2031 and a multiple of 16; `height` 16..4064 and a multiple of 16; `min_y + height - 1` at most 2031; `logical_height` at most `height` [CITED: minecraft.wiki/w/Dimension_type, which documents the current format; 1.21.1 values are the same in the pack file above; limits for 1.21.1 itself are [ASSUMED] unchanged].

`level-type=tethys:tethys` for a dedicated server [ASSUMED]; see Open Question 3.

### Pattern 5: Seed binding, native lifetime and spawn

- **Seed and save path:** TerraBlender itself initialises per level stem from `ServerAboutToStartEvent` using `server.registryAccess()` (LevelStem registry) and `server.getWorldData().worldGenOptions().seed()` [VERIFIED: TerraBlender bytecode `InitializationHandler.onServerAboutToStart` -> `LevelUtils.initializeOnServerStart`]. Do the same: a game-bus `ServerAboutToStartEvent` listener finds `TethysChunkGenerator` instances and calls `bind(seed, server.getWorldPath(LevelResource.ROOT).resolve("tethys"))`. `bind` only records values; the native is created lazily on first use.
- **Teardown:** `ServerStoppedEvent` (or Stopping) calls the write-locked `destroy`.
- **Spawn:** `LevelEvent.CreateSpawnPosition extends LevelEvent implements ICancellableEvent`, fired on the main NeoForge bus, logical server only, when a `ServerLevel` is first initialised; cancelling it skips vanilla's choice; `getSettings()` returns the `ServerLevelData` [VERIFIED: NeoForge 1.21.1 source, `LevelEvent.java`]. Handler: if the level's generator is Tethys, `event.setCanceled(true)`, call `findSpawn(handle)` (blocking 1.6 to 4.1 s for the cold continent (0,0)), then `event.getSettings().setSpawn(pos, 0.0F)` [`setSpawn` signature is [ASSUMED] from memory of `ServerLevelData`]. No mixin is needed, so the D-14 "last resort" is unused.
- The result `findSpawn` returns must be a block (x, z) plus `surface_y + 1`; the engine decides land vs sea from the same `column_at`.

### Pattern 6: BIO-01 spike (with a control run)

What TerraBlender does, from the 4.1.0.8 jar [VERIFIED: javap of `LevelUtils`, `MixinNoiseBasedChunkGenerator`, `MixinMultiNoiseBiomeSource`, `DimensionTypeTags`, `InitializationHandler`]:
1. `ServerAboutToStartEvent` -> `LevelUtils.initializeOnServerStart(server)` iterates every `LevelStem`.
2. `initializeBiomes(...)` begins `instanceof NoiseBasedChunkGenerator ? ... : return;`, then needs `shouldApplyToBiomeSource` (`instanceof MultiNoiseBiomeSource`) and `getRegionTypeForDimension(dimensionTypeHolder)`, which returns non-null only if the holder is in `terrablender:overworld_regions` (or `nether_regions`).
3. It then calls `IExtendedParameterList.initializeForTerraBlender(registryAccess, regionType, seed)` and appends region biomes to the source's possible-biomes list.
4. At runtime `MixinMultiNoiseBiomeSource` injects into `getNoiseBiome(int,int,int,Climate$Sampler, CIR)`: it calls the sampler for the target point and picks the biome from the region's search tree, where the region comes from a seed-driven "uniqueness" noise over quart coordinates.

Consequences: a custom `BiomeSource` class would bypass TerraBlender (the brainstorm's first statement), but the standard `MultiNoiseBiomeSource` with a custom `Climate.Sampler` does not (the brainstorm's second statement). The conflict in `INGEST-CONFLICTS.md` resolves to: both are right, depending on whether the source class is the vanilla one and the generator class is `NoiseBasedChunkGenerator`. RU biomes come from regions chosen by seed noise, then by the six climate values inside the region; RU needs no per-biome mapping if its region's parameter points are reachable.

**Mixin-free sampler (D-16 preference):** override `createBiomes` to call `chunk.fillBiomesFromNoise(resolver, sampler)` with a `new Climate.Sampler(temperature, humidity, continentalness, erosion, depth, weirdness, List.of())` whose six `DensityFunction`s are small custom classes (continentalness from `column_at` height, erosion from local slope, the other three from hash noise). A `DensityFunction` needs `compute`, `fillArray`, `mapAll`, `minValue`, `maxValue` and a `codec()`; it is never serialised, so a dummy codec is acceptable [ASSUMED: from memory of 1.21.1 `DensityFunction` and `Climate.Sampler`]. This covers chunk biomes only. Structure biome checks and `/locate biome` use `RandomState.sampler()` built from the noise-settings router, so Phase 4 (BIO-02) should move the climate into the `noise_router` of `tethys:tethys` noise settings with registered `DensityFunction` types. Record that as the Phase 4 route, not Phase 2 work.

**Test design (the success criterion needs a control):**
- Harness: a dev-only server hook enabled by a system property (FTF's `-Dfreeterraforged.test.preset=true` precedent) that on `ServerStartedEvent` samples a 128 x 128 quart grid through `generator.getBiomeSource().getNoiseBiome(qx, 0, qz, sampler)`, writes the distinct biome ids by namespace to a file under `build/`, and exits.
- Run A (control): NeoForge only, no TerraBlender, no RU: expect `minecraft:*` only.
- Run B: add `TerraBlender-neoforge-1.21.1-4.1.0.8.jar`, `lithostitched-1.8.0-neoforge-21.1.jar`, `regions-unexplored-0.6.2-neoforge-21.1.jar` (all present in `fnf-wildlife-and-hunting/runs/fullPackTurkey/mods/`) via MDG `localRuntime files(...)`; do not commit the jars.
- Pass: Run B shows `regions_unexplored:*` biomes and the log has "Initialized TerraBlender biomes for level stem" (the exact `LevelUtils` log text, bytecode `ldc` at 264). Fail: record it in PROJECT.md and adopt the explicit mapping (BIO-02).
- Also run once with the dimension type *removed* from the tag, to confirm the tag is really the switch (cheap, and makes the PROJECT.md record trustworthy).

### Pattern 7: Docker toolchain (verified commands)

Verified this session on the macOS host with `SDKROOT` pointing at a **nonexistent** directory (so no Apple SDK was used) and the real engine linked:

```bash
# Linux, glibc 2.17 floor (x86_64 result needs GLIBC_2.14 max; aarch64 GLIBC_2.17)
cargo zigbuild --release --locked -p tethys-jni --target x86_64-unknown-linux-gnu.2.17
cargo zigbuild --release --locked -p tethys-jni --target aarch64-unknown-linux-gnu.2.17
# macOS, minos 13.0 like Sable
MACOSX_DEPLOYMENT_TARGET=13.0 cargo zigbuild --release --locked -p tethys-jni --target x86_64-apple-darwin
MACOSX_DEPLOYMENT_TARGET=13.0 cargo zigbuild --release --locked -p tethys-jni --target aarch64-apple-darwin
# Windows (no licence flag was needed; the first run downloads the CRT and SDK, 1.1 GB cache)
cargo xwin build --release --locked -p tethys-jni --target x86_64-pc-windows-msvc
cargo xwin build --release --locked -p tethys-jni --target aarch64-pc-windows-msvc
```

Observed results [VERIFIED: probe runs]:
- zigbuild + zig 0.16.0 and 0.15.2 link macOS cdylibs for both archs; zig `0.16.0-dev.1240+b2895f356` fails with `error: unsupported linker arg: -exported_symbols_list` [VERIFIED: ran it]. Source of the difference: cargo-zigbuild 0.24.1 strips the flag for zig < 0.16 and passes it through for >= 0.16, so the exact zig version matters (`cargo-zigbuild-0.24.1/src/zig/linker_args.rs:253-276`). Upstream zig fix: ziglang PR 30628 [CITED: codeberg.org/ziglang/zig/pulls/30628, merged 2026-01-14].
- aarch64 macOS output: `flags=0x20002(adhoc,linker-signed)`, `codesign --verify` -> "valid on disk", `LC_BUILD_VERSION minos 13.0`, links only `libSystem.B.dylib`; x86_64 macOS is unsigned (Sable's x86_64 dylib is unsigned too; `codesign` reports "not signed at all") and needs no signature.
- Do **not** run `strip` or `install_name_tool` on the arm64 dylib after linking: it invalidates the signature. Sable's install name is a build path (`/io/target/aarch64-apple-darwin/release/deps/libsable_rapier.dylib`), harmless for `System.load`.
- Windows DLLs import `VCRUNTIME140.dll` and `api-ms-win-crt-*.dll`, the same set Sable's DLLs import [VERIFIED: `strings` on both]; resolved toolchain was Windows SDK 10.0.26100 and MSVC CRT 14.44.17.14 (pin `XWIN_VERSION=17`, `XWIN_CRT_VERSION`, `XWIN_SDK_VERSION` and bake the cache with `cargo xwin cache xwin` into an image layer).
- Output sizes (unstripped, engine + jni): 0.85 to 2.8 MB per library, about 10 MB for six before LZ4 [VERIFIED].
- All of the engine's dependencies are pure Rust (blake3 is built with the `pure` feature), so no C compiler is exercised. Keep it that way for the native.

Dockerfile sketch (planner to finish): base `rust:1.98.1-bookworm@sha256:93ce27a8...`; install zig from the pinned tarball with `sha256sum -c`; `cargo install --locked cargo-zigbuild@0.24.1 cargo-xwin@0.23.1`; `rustup target add` the six; `apt-get install lz4 zip`; bake the xwin cache; entrypoint script builds the six, zips with `zip -X -9`, compresses with `lz4 -9`. **Do not** copy the `ghcr.io/rust-cross/cargo-zigbuild` image: it carries a macOS 11.3 SDK from a third-party repo (`phracker/MacOSX-SDKs`) with Apple licensing implications and is not needed [CITED: cargo-zigbuild Dockerfile]. Build the Linux image for the platform the CI runner uses (`--platform linux/amd64`).

### Pattern 8: CI workflow shape

- Job `hashes`, matrix over six labels: `ubuntu-24.04`, `ubuntu-24.04-arm`, `windows-2025`, `windows-11-arm`, `macos-15-intel`, `macos-15` [VERIFIED: docs.github.com runner reference, 2026-11-21]. Each job installs the pinned toolchain explicitly (`rustup toolchain install` reading `rust-toolchain.toml`; do not rely on auto-install), builds `cargo build --release --locked -p tethys-cli`, runs `tethys generate` for the fixed set, runs the new `tethys manifest <dir>` (path, blake3 hex per line, sorted, `/` separators), and uploads the manifest.
- Job `compare`: needs `hashes`, downloads all six manifests, `diff`s five against the first, fails on any difference.
- Fixed set (planner may tune): seeds 1, 2, 3, 4 x k `0,0` x sizes pinned with `--set world.size_min_blocks=N --set world.size_max_blocks=N` for N in 4096, 8192; **do not** pass `--through`, so `erosion_preview` (the last stage) is hashed too. Measured on the dev Mac: full pipeline 1.66 s at 4096 and 3.06 s at 8192 [VERIFIED: ran it], so eight runs are about 20 s locally; Windows arm runners have 2 vCPU and will be slower but the engine is single-threaded.
- Strongly recommended addition for PKG-01/PKG-02: a second job per matrix leg that runs the plain-JUnit `TethysNative` test against that platform's native taken from the Docker artifact (loads the library, runs the panic and engine-error self-test). Without it, the windows-arm, linux-arm and macOS-Intel natives are never executed anywhere. It costs a few minutes per leg; the planner can drop it.
- Cost: GitHub Free includes USD 12/month of compute on private repos; macOS is billed at USD 0.062/min, Windows 2-core at USD 0.010/min, Linux 2-core at USD 0.006/min [CITED: docs.github.com about-billing-for-github-actions]. Private-repo arm64 runners are 2 vCPU / 8 GB and macOS runners are 3 to 4 cores [CITED: runner reference]. Six legs of about 5 minutes is well under budget; keep the matrix off every push (e.g. `workflow_dispatch` plus pushes to main) if it grows.
- Pin third-party and official actions by full commit SHA; use no third-party action that downloads toolchains.

### Anti-Patterns to Avoid

- **Extending `ChunkGenerator` directly:** TerraBlender then silently skips the dimension (bytecode above).
- **Loading the native in the mod constructor or in generator construction:** the create-world screen decodes the generator on the physical client.
- **`unwrap`/`expect` in JNI entry points outside `with_env`:** a panic there would unwind into the JVM and abort the process. Everything, including argument decoding, goes inside the `with_env` closure.
- **`#[no_mangle] extern "C"` with hand-written JNI names:** use `jni_mangle`, which forces `extern "system"` and builds the name.
- **Per-column JNI calls:** exactly the batched shape D-12 asks for.
- **Shipping the ghcr cargo-zigbuild image or an Apple SDK.**

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| JNI name mangling and ABI | manual `Java_..` exports | `jni::jni_mangle` | Escaping rules for `_`, `$` and overloads are easy to get wrong |
| Panic to Java exception | a second `catch_unwind` per entry | `EnvUnowned::with_env` + one `ErrorPolicy` | `with_env` already wraps `catch_unwind` and restores the JNI frame; the policy is the only custom code |
| LZ4 frame decode in Java | custom decoder | `net.jpountz.lz4.LZ4FrameInputStream` from Minecraft's classpath | already present, verified against `lz4` CLI output |
| Zip handling | custom archive format | `java.util.zip.ZipInputStream` / `zip -X` | Sable layout; D-02 |
| Cross-linking for macOS/Windows | a hand-built SDK or sysroot | zig 0.16.0 (macOS, Linux), `cargo-xwin` (Windows) | verified working for all six; no SDK |
| Hash manifests | a new walker | `determinism::hash_tree` / `compare_trees` | already deterministic and rejects non-regular files |
| Mixing the vanilla biome list | custom `BiomeSource` | vanilla `MultiNoiseBiomeSource` + `Climate.Sampler` | a custom source bypasses TerraBlender |
| Surface/bedrock layering rules | porting vanilla surface rules | Java writes bedrock + a few material codes this phase | strata are Phase 5 (GEO-02) |

**Key insight:** every hard part of this phase (cross-compilation, panic safety, TerraBlender hooking) already has a standard mechanism. The risk is in the *versions and preconditions* (zig 0.16.0, `NoiseBasedChunkGenerator`, the dimension-type tag), not in custom code.

## Common Pitfalls

### Pitfall 1: TerraBlender silently does nothing
**What goes wrong:** the spike "fails" with only vanilla biomes. **Why:** the generator is not a `NoiseBasedChunkGenerator`, or the custom dimension type is not in `terrablender:overworld_regions`, or the biome source is not a `MultiNoiseBiomeSource`. **Avoid:** Pattern 4 and 6; run the tag-removed control. **Warning sign:** no "Initialized TerraBlender biomes for level stem" log line.

### Pitfall 2: wrong zig version breaks macOS cdylib
**What goes wrong:** `unsupported linker arg: -exported_symbols_list`. **Why:** zig 0.16 pre-release snapshots lack the flag and cargo-zigbuild stops filtering it at 0.16. **Avoid:** pin 0.16.0 (or 0.15.2) by sha256; assert in the build script that `zig version` equals the pin. **Warning sign:** only the macOS legs fail.

### Pitfall 3: `panic = "abort"` or an unwinding panic across FFI
**What goes wrong:** the JVM dies. **Why:** release profile overrides, `extern "C"` unwinding aborts the process, or code runs outside `with_env`. **Avoid:** no `[profile.*] panic` key anywhere; a CI check that fails if `panic = "abort"` appears in any `Cargo.toml`; the Java self-test calls the panic path on every platform's native.

### Pitfall 4: Windows DLL locked by a second game instance
**What goes wrong:** extraction fails with an access error. **Why:** Sable-style delete-and-recreate of an already-loaded DLL. **Avoid:** versioned or hash-named directory; reuse if present and the size/hash matches; atomic move for new files.

### Pitfall 5: macOS arm64 dylib rejected after post-processing
**What goes wrong:** `System.load` fails with a code-signature error. **Why:** `strip`, `install_name_tool`, or recompression that rewrites bytes after the linker signed it. **Avoid:** ship linker output as-is (zip stores bytes unchanged); a macOS arm64 leg in CI that runs `codesign --verify` on the extracted file. **Note:** Rust `strip` in `[profile.release]` is an unverified risk here; test before adding it.

### Pitfall 6: void world floor and missing heightmaps
**What goes wrong:** players fall through the world, features float or sink. **Why:** vanilla bedrock and surface come from surface rules that this generator bypasses; `OCEAN_FLOOR_WG`/`WORLD_SURFACE_WG` are never primed. **Avoid:** write bedrock at `min_y`; prime both heightmaps; clamp the floor so `surface_y >= min_y + 1` (D-09). [Heightmap details are ASSUMED; test with a spawn walk.]

### Pitfall 7: sea level off by one
**What goes wrong:** beaches or sea-level checks are shifted one block, mobs and features misbehave. **Why:** two definitions of "sea level" (engine `sea_level_y`, `NoiseGeneratorSettings.sea_level`). **Avoid:** one constant feeds both the datapack JSON and `ColumnSettings`; a Java test asserts equality.

### Pitfall 8: seed or settings not pinned per world
**What goes wrong:** a mod update changes terrain mid-world. **Avoid:** the generator JSON carries the column settings and overrides (they land in `level.dat`); additionally write `<world>/tethys/world.json` with engine version and resolved params (D-11) and refuse to load on mismatch.

### Pitfall 9: client touches the native
**What goes wrong:** a joining client logs a native load or crashes on an unsupported platform. **Avoid:** lazy holder; a counter/log in the loader plus a manual `runClient` + `runServer` check at end of phase (human-verify, per `human_verify_mode`). Joining an integrated or dedicated server needs the mod jar on the client (registry sync) but never the library.

### Pitfall 10: concurrent worldgen threads and long first-need simulation
**What goes wrong:** many threads (C2ME is in the pack) wait on a 4 s cold simulation; `findSpawn` runs on the server thread. **Avoid:** per-continent slot mutex (Pattern 2); simulate on first call; consider a `prepare(k)` call before chunk generation starts (Claude's discretion in CONTEXT). Peak RSS 919 MB at 16k cold is native memory, outside `-Xmx`.

### Pitfall 11: `generate` writes into the world save
**What goes wrong:** `<world>/tethys/<seed>/k0_0/*.tmap` is 250 MB per 16k key set; the cache is never pruned (deferred). **Avoid:** document it; do not delete cache files at runtime.

### Pitfall 12: signed seed and i32 casts
**What goes wrong:** a negative Java `long` seed breaks lookups. **Avoid:** cast with `seed as u64` exactly once at the boundary; `continent_cell_for_block` casts to `i32` (safe for |block| below about 10^9 / 20480 cells).

### Pitfall 13: rustup auto-install and Windows arm runner
**What goes wrong:** CI builds with a different toolchain or fails to find Rust. **Avoid:** run an explicit `rustup toolchain install` step on every leg; the Windows arm64 image's preinstalled Rust is unverified [ASSUMED], so bootstrap with `rustup-init` if `rustup` is absent.

### Pitfall 14: Gradle and the cdylib in the workspace
**What goes wrong:** `cargo build --workspace` or a viewer build links the cdylib or pulls GUI deps into it. **Avoid:** always `-p tethys-jni` (D-01); `tethys-jni` depends only on `tethys-engine` and `jni`.

## Code Examples

### Native loader skeleton (Java)

```java
// Shape verified against Sable 2.0.6 Rapier3D bytecode; hardening points from Pattern 3.
final class NativeLibrary {
    private static final String RESOURCE = "/natives/tethys/tethys_natives.zip.l4z";
    static synchronized void ensureLoaded(Path gameDir) {
        if (loaded) return;
        String override = System.getProperty("tethys.native.path");
        if (override != null) { System.load(Path.of(override).toAbsolutePath().toString()); loaded = true; return; }
        String entry = "tethys_" + arch() + "_" + os() + "." + ext();         // e.g. tethys_aarch64_macos.dylib
        Path dir = gameDir.resolve(".tethys/natives").resolve(VERSION);
        Path target = dir.resolve(entry);
        if (!Files.exists(target)) {
            try (InputStream raw = NativeLibrary.class.getResourceAsStream(RESOURCE);
                 ZipInputStream zip = new ZipInputStream(new LZ4FrameInputStream(raw))) {
                for (ZipEntry e; (e = zip.getNextEntry()) != null; )
                    if (e.getName().equals(entry)) { /* copy to temp in dir, ATOMIC_MOVE to target */ }
            }
        }
        System.load(target.toAbsolutePath().toString());
        loaded = true;
    }
}
```

### Plain-JUnit boundary test (PKG-02)

```java
@Test void panicAndEngineErrorAreTypedAndJvmSurvives() {
    assertThrows(TethysPanicException.class,  () -> TethysNative.selfTest(1));
    assertThrows(TethysEngineException.class, () -> TethysNative.selfTest(2));
    assertEquals(42L, TethysNative.selfTest(0));      // library still usable afterwards
}
```
Run with `-Dtethys.native.path=<repo>/target/release/libtethys_jni.<ext>`; keep `TethysNative` free of Minecraft types so no NeoForge test harness is needed. The self-test entry point lives off the chunk path (D-13).

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| `jni` 0.21 `JNIEnv`, manual `catch_unwind` | 0.22 `EnvUnowned::with_env(..).resolve::<Policy>()` with built-in catch | jni 0.22 | `JNIEnv` is a deprecated alias; throwing now returns `Err(JavaException)` which must be swallowed in the policy [CITED: jni 0.22 migration doc] |
| Zig bundled LLD for Mach-O | Zig self-hosted Mach-O linker; needs `-exported_symbols_list` support | zig 0.15/0.16 | pin zig 0.16.0 release or 0.15.2 |
| arm64 Linux/Windows runners public-repo only | also private repos | 2026-01-29 | ENG-08 matrix is fully available for this private repo [CITED: GitHub changelog] |
| `macos-13` as the Intel runner | `macos-15-intel`, `macos-26-intel` | docs 2026-11 | use `macos-15-intel`; `macos-13` is not listed in the current runner reference |
| `lz4-java` actively maintained | archived 2025-12-02, community fork | 2025-12 | irrelevant for the dependency (Minecraft supplies 1.8.0) but keep the CVE note |

**Deprecated/outdated:** `JNIEnv` (use `EnvUnowned`/`Env`); `GlobalRef` is now `Global`; none of these are needed by a thin native that only copies primitive arrays.

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | 1.21.1 `NoiseGeneratorSettings` JSON schema (`noise.min_y/height`, `sea_level`, `aquifers_enabled`, `ore_veins_enabled`, minimal constant `noise_router`) | Pattern 4 | World fails to load; found on first run, cheap to fix |
| A2 | `ChunkMap` builds `RandomState` from `generatorSettings()` for `NoiseBasedChunkGenerator` subclasses | Pattern 4 | Subclassing choice still needed for TerraBlender, but extra setup may be required |
| A3 | Vanilla fill uses `LevelChunkSection.setBlockState` + heightmap update (and `Heightmap.primeHeightmaps` exists) | Pattern 4, Pitfall 6 | Slower or buggy fill; decompile in Wave 0 |
| A4 | `Climate.Sampler` is a public 7-argument record; `DensityFunction` needs `compute/fillArray/mapAll/minValue/maxValue/codec` | Pattern 6 | Sampler construction needs adapting; mixin fallback would then be recorded per D-16 |
| A5 | `ChunkAccess.fillBiomesFromNoise(BiomeResolver, Climate.Sampler)` is the 1.21.1 signature | Pattern 6 | Same as A4 |
| A6 | `ServerLevelData.setSpawn(BlockPos, float)` | Pattern 5 | Compile error, trivial |
| A7 | `level-type=tethys:tethys` works on a dedicated server | Pattern 4 | Server needs another way to select the preset (e.g. a `generator-settings`-style property or a datapack that replaces `normal`'s default) |
| A8 | Water fills `y < sea_level` and `getBaseHeight` returns first free y (surface+1) | Pattern 4 | Off-by-one at coasts; a flat-ocean test catches it |
| A9 | `logical_height` should be raised to the build height | Pattern 4 | Chorus and portals behave oddly above 384; harmless to start high |
| A10 | The Windows arm64 runner image may lack a preinstalled Rust | Pitfall 13 | CI leg fails until rustup is bootstrapped |
| A11 | Rust float semantics give equal results on all six targets (no fast-math, no FMA contraction, `libm` for transcendentals) | ENG-08 | This is exactly what ENG-08 tests; a mismatch is a real finding, not a research error |
| A12 | Singleplayer and dedicated server both fire `ServerAboutToStartEvent` before `fillFromNoise` | Pattern 5 | Seed unavailable at first chunk; TerraBlender relies on the same event, so risk is low |
| A13 | Docker image reproduces on colima/arm64 the same way the host probe did | Pattern 7 | D-04 macOS-runner fallback activates; the decision is already recorded |
| A14 | `-Wl` / `lto`/`strip` profile options do not change float results | ENG-08 | Avoid adding them unless measured |

## Open Questions

1. **Does the pinned Linux Docker image reproduce the macOS and Windows builds?**
   - Known: the host (macOS arm64) run with no SDK worked for all six; Sable's binaries came from `/io` Docker builds.
   - Unclear: Docker/colima is installed but its daemon is not running here, so the in-image run is unproven.
   - Recommendation: make "Dockerfile builds six natives, `file`/`otool`/`codesign` checks pass" the first plan; D-04 fallback only if it fails.
2. **Do Regions Unexplored biomes actually appear?**
   - Known: every precondition TerraBlender checks is now explicit (Pattern 6).
   - Unclear: only a run answers it (RU region weights vs the seed noise); this is the BIO-01 spike's job.
   - Recommendation: Run A / Run B / tag-removed control; record the result in PROJECT.md.
3. **How does a dedicated server select the Tethys preset?** `level-type=tethys:tethys` is unverified. Recommendation: test in Wave 0 on `runServer`; fall back to a datapack that makes Tethys the default for `normal` if it is not accepted.
4. **Exact 1.21.1 method signatures** (A1 to A6). Recommendation: first Wave 0 task, after Gradle works, is to decompile the handful of classes (`NoiseBasedChunkGenerator`, `Climate`, `DensityFunction`, `Heightmap`, `NoiseSettings`) with MDG's sources and correct the code examples here.
5. **Should the six-leg JNI test (Pattern 8) be in scope?** It is the only execution proof for four of the six natives. Recommendation: include it; the user can cut it.
6. **Gradle bootstrap:** Gradle is not installed. Recommendation: one-time `brew install gradle` (or download the 9.2.1 distribution) to run `gradle wrapper --gradle-version 9.2.1`, then commit the wrapper.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| JDK 21 | mod build and tests | yes | OpenJDK 21.0.12.1 (jenv) | none needed |
| Rust 1.98.1 | all Rust builds | yes | cargo 1.98.1 | none needed |
| Docker | six-target natives | installed, **daemon not running** | CLI 29.8.1 (colima socket missing) | `colima start`; GitHub runner build for macOS only (D-04) |
| Gradle | mod build | **no** | none on PATH | bootstrap the wrapper once (Open Question 6) |
| zig | native builds | yes locally, **unsuitable** | `0.16.0-dev.1240+b2895f356` fails macOS cdylib | use pinned 0.16.0 inside Docker |
| cargo-zigbuild / cargo-xwin | native builds | no (installed only in a scratch dir during research) | 0.24.1 / 0.23.1 built fine | installed by the Dockerfile |
| `lz4`, `zip` CLIs | archive step | yes (`/opt/homebrew/bin/lz4`) | any | install in the Docker image |
| `gh` + private GitHub repo `MuiGoku123432/Tethys` | CI | yes, repo is private | n/a | n/a |
| Network access to maven.neoforged.net, Gradle plugin portal, Microsoft CRT/SDK (xwin), Modrinth | builds and spike | yes (all reached during research) | n/a | pre-bake caches into the image |
| TerraBlender / RU / lithostitched jars | BIO-01 | yes, under `fnf-wildlife-and-hunting/runs/fullPackTurkey/mods/` | 4.1.0.8 / 0.6.2 / 1.8.0 | download from Modrinth |

**Missing dependencies with no fallback:** none.
**Missing dependencies with fallback:** Docker daemon (start colima), Gradle wrapper (bootstrap), pinned zig (in the image).

## Security Domain

Applicable to this phase (config: `security_enforcement` on, ASVS level 1).

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V2 Authentication / V3 Session | no | none (no accounts or sessions) |
| V4 Access Control | no | none |
| V5 Input Validation | yes | validate everything crossing JNI: array lengths (exactly 256), handle validity, `cx/cz` range, overrides JSON through `Overrides::from_json_bytes` and `WorldParams::validate`; `jni`'s `set_region` bounds-checks |
| V6 Cryptography | no new use | blake3 is for integrity checks only; do not use it for secrets |
| V10 Malicious Code / V14 Config (supply chain) | yes | pin the Docker base image by digest, zig by sha256, `--locked` Cargo builds, actions by SHA; tools built from crates.io with `--locked` |

### Known Threat Patterns

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| Zip-slip when extracting the archive | Tampering | select the entry by exact computed name; never derive a path from an entry name |
| Writable native directory swapped before `System.load` | Tampering/EoP | extract to a fresh versioned dir, verify size/hash of an existing file, atomic move, no world-writable permissions |
| Use-after-free / forged `long` handle | Tampering/DoS | Java owns the handle and guards with the closed flag and a read-write lock; Rust side `Arc` refcount; never accept a handle from anything but `create` |
| Unbounded allocation from seed- or settings-controlled sizes | DoS | engine already caps sizes (`MAX_DIM` 4096 cells, `spacing_blocks` cap); keep `WorldParams::validate` on the `create` path |
| Panic or engine error crossing the FFI boundary | DoS | Pattern 2 |
| Decompressing untrusted LZ4 (CVE-2025-12183 in lz4-java) | DoS | only the mod's own jar resource is decompressed; never an external file |
| Native code supply chain (unsigned binaries in the jar) | Tampering | reproducible-ish Docker build, six hashes recorded in the build log; macOS arm64 binary is only ad-hoc signed, which is expected |

## Sources

### Primary (HIGH confidence)
- Local evidence read or run this session: `Sable 2.0.6` jar and its jarjar `sable_rapier` jar (layout, `javap` of `Rapier3D`, `otool`/`codesign`/`strings` of all six binaries); `TerraBlender-neoforge-1.21.1-4.1.0.8.jar` and `regions-unexplored-0.6.2-neoforge-21.1.jar` (`javap`, `neoforge.mods.toml`, tag JSON); `freeTerraForged-Custom` sources (generator class, preset and tag JSON, mixins); `modreverser/terra-thunder` dimension type JSON; `tethys-engine` and `tethys-render` sources.
- jni 0.22.4 crate source (`static.crates.io/crates/jni/jni-0.22.4.crate`): `src/env.rs`, `src/errors/policy.rs`, `src/objects/jprimitive_array.rs`, `docs/macros/jni_mangle.md`, `docs/0.22-MIGRATION.md`.
- Probes run in the scratch directory: jni panic/typed-exception probe against JDK 21; zigbuild 0.24.1 with zig 0.16.0-dev, 0.16.0, 0.15.2; cargo-xwin 0.23.1 both MSVC targets; the real `tethys-engine` linked into a cdylib for all six targets; lz4 CLI vs lz4-java 1.8.0.
- Registries and APIs: crates.io API, Docker Hub API, `ziglang.org/download/index.json`, NeoForge Maven metadata, Gradle plugin portal metadata, `services.gradle.org`, Mojang `1.21.1.json`, Modrinth API.
- `gsd-tools query package-legitimacy check --ecosystem crates jni cargo-zigbuild cargo-xwin lz4_flex` -> all OK.

### Secondary (MEDIUM confidence)
- [GitHub-hosted runners reference](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) and [arm64 standard runners now available in private repositories](https://github.blog/changelog/2026-01-29-arm64-standard-runners-are-now-available-in-private-repositories)
- [About billing for GitHub Actions](https://docs.github.com/en/billing/managing-billing-for-your-products/about-billing-for-github-actions)
- [NeoForge `LevelEvent.java` (1.21.1 branch)](https://raw.githubusercontent.com/neoforged/NeoForge/1.21.1/src/main/java/net/neoforged/neoforge/event/level/LevelEvent.java)
- [NeoForgeMDKs/MDK-1.21.1-ModDevGradle](https://github.com/NeoForgeMDKs/MDK-1.21.1-ModDevGradle) (build.gradle, gradle.properties, wrapper) and [ModDevGradle README](https://github.com/neoforged/ModDevGradle)
- [cargo-zigbuild README and Dockerfile](https://github.com/rust-cross/cargo-zigbuild), [cargo-xwin README](https://github.com/rust-cross/cargo-xwin)
- [zig PR 30628: `-exported_symbols_list`](https://codeberg.org/ziglang/zig/pulls/30628)
- [Minecraft Wiki: Dimension type](https://minecraft.wiki/w/Dimension_type) (documents a newer format than 1.21.1; used only for the numeric limits)
- [lz4-java repository](https://github.com/lz4/lz4-java) (archived notice, CVE redirect)

### Tertiary (LOW confidence)
- Minecraft 1.21.1 internal method signatures not read from decompiled source (A1 to A6, A8); the FTF fork supplies the verified subset.

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH, every tool was built or queried this session; Gradle/MDG pairing is MEDIUM (cited from the MDK, not yet run).
- Architecture: HIGH for the native, JNI, packaging and TerraBlender mechanics; MEDIUM for the Minecraft fill and sampler code (signatures to confirm in Wave 0).
- Pitfalls: HIGH for build, JNI and TerraBlender items (observed); MEDIUM for heightmap/sea-level details (assumed vanilla semantics).

**Research date:** 2026-11-21
**Valid until:** about 2026-12-21 for registry versions and runner labels (fast-moving: zig, cargo-zigbuild, GitHub runners); the TerraBlender 4.1.0.8 findings are stable for as long as that jar is the pack's version.
