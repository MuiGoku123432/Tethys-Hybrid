# Phase 2: Native Bridge and First Chunks - Context

**Gathered:** 2026-11-21 (assumptions mode)
**Status:** Ready for planning

<domain>
## Phase Boundary

A NeoForge 1.21.1 world generates Tethys terrain. Chunks are built from the Rust column function through a Sable-style packaged native, up to y 1024. The TerraBlender biome-source route is either proven or its fallback is chosen.

Requirements: ENG-08, PKG-01, PKG-02, COL-01, COL-02, COL-03, BIO-01 (see `.planning/REQUIREMENTS.md` and the five success criteria in `.planning/ROADMAP.md` under "### Phase 2").

Out of this phase:
- explicit water for lakes and rivers, rock strata, the water-safety mask and chunk-time river refinement (Phase 5: COL-04..06, GEO-02)
- climate stages and biomes driven by real climate (Phase 4: CLM-*, BIO-02)
- replacing the pack's overworld and compatibility work (DEC-D01)
</domain>

<decisions>
## Implementation Decisions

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
- **D-14:** Spawn is handled explicitly, on land in continent (0,0). Block (0,0) is never inside continent (0,0): its origin is ≥ ~410 blocks away. A native "nearest land to continent centre" query (`findSpawn`) drives it. The mechanism, either the NeoForge spawn-position event or a generator override, is the planner's choice after research. A mixin is the last resort.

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
</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Requirements and scope
- `.planning/ROADMAP.md`: Phase 2 goal and five success criteria
- `.planning/REQUIREMENTS.md`: ENG-08, PKG-01, PKG-02, COL-01, COL-02, COL-03, BIO-01 (and COL-04..06, BIO-02 for the boundaries)
- `.planning/PROJECT.md`: Key Decisions DEC-01, DEC-03, DEC-04, DEC-06, DEC-07, DEC-A02, DEC-A04, DEC-A08, DEC-P11-02, DEC-P12-03, DEC-P12-04, plus the "Assumed at roadmap time" data-residency note and the Risks section (TerraBlender spike, six-target determinism)
- `.planning/INGEST-CONFLICTS.md`: warning about the contradictory TerraBlender source

### Prior phase context
- `.planning/phases/01-deterministic-engine-and-first-look/01-CONTEXT.md`: D-01 (tethys-mod/ and JNI crate layout), D-04/D-06 (map-file format, cache key), D-12 (hashing), D-03 (ENG-04 clippy bans)
- `.planning/phases/01.1-native-viewer-application/01.1-CONTEXT.md`: D-03 crate layout (GUI deps never reach the JNI crate)
- `.planning/phases/01.2-tectonic-continent-base/01.2-CONTEXT.md`: D-16 (block-to-continent lookup), D-18 (7 m/block vertical scale), D-15 (abyssal depth constant)

### Research and brainstorm
- `docs/brainstorm/2026-11-17-engine-and-poc-criteria.md`: Sable packaging and JNI constraints
- `docs/research/2026-11-17-rust-world-engine-findings.md`, `docs/research/2026-11-17-resources-crates-and-datasets.md`

### External precedents (outside the repo, read-only)
- `/Users/cfanch06/repos/mine/JavaApps/freeTerraForged-Custom`: NeoForge 21.1.219 / Gradle 8.11 setup, world_preset and `normal` tag JSON, `MixinClimateSampler`, `MixinSpawnFinder`, TerraBlender capability code
- `/Users/cfanch06/repos/mine/JavaApps/fnf-wildlife-and-hunting/runs/fullPackTurkey/mods/sable-neoforge-1.21.1-2.0.6.jar`: Sable native layout (`natives/sable_rapier/sable_rapier_binaries.zip.l4z` in a jarjar module; loader class `Rapier3D`)
- `/Users/cfanch06/repos/mine/JavaApps/FnFFoodAndSurvival/evidence/m10-installed-mods.json`: pack versions (TerraBlender 4.1.0.8, Regions Unexplored 0.6.2-neoforge-21.1)
</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- `tethys-engine/src/continent.rs`: `continent_spec`, `continent_cell_for_block`, `BLOCKS_PER_CELL = 8` (pure block-to-continent lookup)
- `tethys-engine/src/pipeline.rs`: `generate`, `Request{through, no_cache, out_dir}`, `EngineError` (typed, maps to exceptions), `StageRecord.file_hash`. Note: `generate` decodes every stage up to `through` even on a cache hit.
- `tethys-engine/src/mapfile.rs`: `read`/`decode`. `tethys-render/src/cell.rs` (`read_cell`) and `tethys-render/src/lib.rs` (`load_layer`) are existing "read one layer" uses. Extract a shared engine helper for the column loader.
- `tethys-engine/src/params.rs`: `Overrides::from_json_bytes`, `Overrides::set`, `WorldParams` defaults (metres_per_block 50, sea_level_m 0, spacing_blocks 20480)
- `tethys-render/src/profile.rs`: `bilinear` (private, move to engine) and `VERTICAL_M_PER_BLOCK_DEFAULT` (move to engine, re-export)
- `tethys-engine/src/stages/crust.rs`: `ABYSS_DEPTH_M` (5500)
- `tethys-engine/src/determinism.rs`: `hash_tree`, `compare_trees`, `check_determinism(.., extra_trees)` (base for the ENG-08 manifest)
- `tethys-engine/src/lib.rs`: `write_atomic` (concurrent writers are safe)
- `tethys-cli/src/main.rs`: `generate_fresh_processes` / `run_check_determinism` (pattern for a manifest subcommand)

### Established Patterns
- The engine stays in metres. Vertical scale is a render/chunk-time setting, outside the cache key.
- ENG-04: clippy `disallowed-methods`/`disallowed-types` in `tethys-engine/clippy.toml` ban non-portable float transcendentals (use `libm`).
- Hand-written splitmix64 hashing, with no rand crates.
- Pinned toolchain 1.98.1 via `rust-toolchain.toml`. `Cargo.lock` is tracked. No `[profile.release]` override today (unwind is the default).
- New dependencies need user approval. `jni` is pre-approved by DEC-A02. `lz4_flex` and `memmap2` are not approved.

### Integration Points
- Root `Cargo.toml` workspace members gain `tethys-jni`.
- The repo has no Java, Gradle, Dockerfile or `.github/` yet. The `origin` remote is GitHub (check repo visibility for free arm64 runners).
- Local tooling present: Temurin JDK 21, docker (colima), zig. Gradle is not on PATH (use a wrapper).
</code_context>

<specifics>
## Specific Ideas

- Match the real Sable 2.0.6 jar layout and loader behaviour (inspected in the pack). Do not invent a new scheme.
- The user prefers one pinned Docker toolchain, with macOS CI only as a recorded fallback.
- Mapped peaks at 7 m/block land at about y 600-920. Ranges must visibly exceed vanilla's 320.

### Research handed to plan-phase (gsd-phase-researcher)
- `jni` crate 0.22.x API shape (env handling, throwing custom exception classes, whether panic-to-exception is built in)
- cargo-zigbuild for macOS: whether a cdylib links without an Apple SDK, ad-hoc signing for aarch64-darwin, how to pin a glibc floor for Linux
- cargo-xwin licence acceptance and windows-aarch64 support, compared with windows-gnu via zigbuild
- NeoForge 21.1: the single-module plugin (ModDevGradle), registering a `ChunkGenerator` codec, `neoforge.mods.toml` client/server sides with no native on the client, whether the spawn-position event exists, `dimension_type` limits
- TerraBlender 4.1.0.8 / RU 0.6.2: how TerraBlender hooks the overworld-preset `MultiNoiseBiomeSource`, and whether a `Climate.Sampler` with custom `DensityFunction`s can be built without a mixin
- GitHub runner availability (ubuntu arm, windows arm, macOS Intel label) for the repo's visibility
- Sable's Docker/CI recipe (not in the jar)
</specifics>

<deferred>
## Deferred Ideas

- Two vertical scales (a coarser one below sea) or a deep world (min_y about -768) for readable ocean slopes and trenches. Rejected for now in favour of clamping (D-09). Revisit if flat ocean floors bother in-game review.
- Pruning old cache keys in the world save (about 250 MB per 16k continent per key version).
- Pre-generating continents in the background or in a separate process (the DEC-01 background trigger is not part of the POC).
- Replacing the pack's `minecraft:overworld` (DEC-D01).

### Reviewed Todos (not folded)
None. No pending todos matched Phase 2.
</deferred>
