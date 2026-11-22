---
phase: 02-native-bridge-and-first-chunks
plan: 06
subsystem: neoforge-chunk-generator
tags: [java, neoforge, chunk-generator, datapack, worldgen, probe]
requires:
  - phase: 02-native-bridge-and-first-chunks
    provides: TethysWorld (plan 05), NativeLibrary and test wiring (plans 02, 04)
provides:
  - "@Mod(\"tethys\") entry: chunk generator registration, per-server TethysWorld bind and close, spawn from the engine"
  - TethysChunkGenerator (NoiseBasedChunkGenerator subclass, codec tethys:tethys) filling chunks from one TethysWorld.fillChunk call
  - Datapack set: tethys:tethys_overworld dimension type (y -64..1023), tethys:tethys noise settings, tethys:tethys world preset, minecraft:normal tag entry
  - TethysProbe and runProbeServer / prepareProbeRun Gradle tasks (headless world check with verdict=PASS)
affects: [02-07 packaging, 02-08 BIO-01 spike builds on this generator, 02-09 end-of-phase in-game check]
actuals:
  tokens: 9000
  tasks: 2
  commits: 2
plan_head_before: ce93b5537af880ed4e81bec72f11cf0b60a6dafe
plan_head_after: bebd5b927b09a6a61a186820b1909307f416843b
tech-stack:
  added: ["com.google.code.gson:gson:2.10.1 (test scope only; the version Minecraft 1.21.1 ships)"]
  patterns:
    - "One private blockAt(y, minY, surfaceY, waterY, material) helper is the only code-to-block mapping; fillFromNoise and getBaseColumn both use it"
    - "Block states live in a nested States holder so loading the generator class never touches the block registry"
    - "Engine binding follows TerraBlender: ServerAboutToStartEvent over the LevelStem registry; the generator throws if used unbound, so a client cannot load the native"
key-files:
  created:
    - tethys-mod/src/main/java/dev/tethys/Tethys.java
    - tethys-mod/src/main/java/dev/tethys/TethysChunkGenerator.java
    - tethys-mod/src/main/java/dev/tethys/probe/TethysProbe.java
    - tethys-mod/src/main/resources/META-INF/neoforge.mods.toml
    - tethys-mod/src/main/resources/data/tethys/dimension_type/tethys_overworld.json
    - tethys-mod/src/main/resources/data/tethys/worldgen/noise_settings/tethys.json
    - tethys-mod/src/main/resources/data/tethys/worldgen/world_preset/tethys.json
    - tethys-mod/src/main/resources/data/minecraft/tags/worldgen/world_preset/normal.json
    - tethys-mod/src/test/java/dev/tethys/DatapackConsistencyTest.java
  modified:
    - tethys-mod/build.gradle
key-decisions:
  - "level-type=tethys:tethys works on a dedicated server unchanged: DedicatedServerProperties parses the value as a ResourceLocation and looks it up in the world-preset registry (RESEARCH Open Question 3 and assumption A7 answered); no fallback needed"
  - "The probe accepts a non-colliding block above the spawn (air or a snow layer) in the finished world, because vanilla's freeze_top_layer feature lays snow on high peaks; the strict air check stays on getBaseColumn"
status: complete
requirements-completed: [COL-02, COL-03, COL-01]
---

# Phase 2 Plan 06: NeoForge Tethys chunk generator, datapack and headless probe Summary

A NeoForge 1.21.1 dedicated server with `level-type=tethys:tethys` creates the overworld with `TethysChunkGenerator`: every chunk's blocks come from one `TethysWorld.fillChunk` call, chunk (0, 0) is open ocean, the shared spawn stands on a grass block on continent (0, 0), and the highest `getBaseHeight(WORLD_SURFACE_WG)` over the 129 x 129 grid is 790 on a dimension whose top block is y 1023. `runProbeServer` ends with `verdict=PASS`.

## Accomplishments

- `TethysChunkGenerator extends NoiseBasedChunkGenerator`: codec fields `biome_source`, `settings`, `vertical_m_per_block` (1..100, default 7.0) and `overrides` (default `"{}"`); `columnSettings()` reads sea level, min y and max y from the referenced noise settings (one source, Pitfall 7); `fillFromNoise` makes one `fillChunk` call, writes bedrock at min y, stone, the soil/sand/gravel cap (4 blocks, grass on top for soil) and water to `waterY` through the chunk sections with acquire/release, and primes `OCEAN_FLOOR_WG` and `WORLD_SURFACE_WG`; `getBaseHeight`, `getBaseColumn` read `columnAt`; `buildSurface` and `applyCarvers` are no-ops.
- `Tethys` (`@Mod("tethys")`): registers `tethys:tethys` in `Registries.CHUNK_GENERATOR`; `ServerAboutToStartEvent` binds a `TethysWorld(seed, <world>/tethys, overrides, settings)` to every Tethys `LevelStem`; `ServerStoppedEvent` unbinds (closes the native); `LevelEvent.CreateSpawnPosition` sets the spawn from `findSpawn()` and cancels vanilla's search, no mixin.
- Datapack: dimension type `tethys:tethys_overworld` (min_y -64, height 1088, logical_height 1088), noise settings `tethys:tethys` (aquifers and ore veins off, constant-0 router, empty surface rule, sea level 64), world preset `tethys:tethys` (Tethys overworld, vanilla nether and end), `minecraft:normal` tag appending `tethys:tethys`. Nothing under `data/minecraft/dimension_type` or `worldgen/noise_settings`.
- `TethysProbe` (`-Dtethys.probe.out`, dev only) and Gradle `runProbeServer` / `prepareProbeRun`; `client` and `server` runs; every run gets `tethys.native.path` and depends on `cargoBuildJni` unless `tethys.nativeFromArchive`.
- `DatapackConsistencyTest` (5 tests): dimension type, noise settings, preset and tag agree; vanilla dimension type and noise settings are not overridden.

## Task Commits

1. Task 1 (tracer): `4a1959e` - generator, `@Mod` entry, datapack, probe, run configurations; probe `verdict=PASS`
2. Task 2: `bebd5b9` - spawn event, probe `spawn`, `base_column`, `heightmap` checks, `DatapackConsistencyTest`

Tracer gate: the end-to-end slice (preset -> generator -> `fillChunk` -> blocks in a headless dedicated server) was green before Task 2; the tracer verify was re-run (second probe run after the snow fix) before expansion.

## Probe evidence (seed 1)

```
generator=dev.tethys.TethysChunkGenerator
ocean_y63=minecraft:water  ocean_y64=minecraft:air  ocean_y-63=minecraft:gravel  ocean_y-64=minecraft:bedrock
spawn=7683,525,4920 on minecraft:grass_block
base_column=grass_block then air, floor 525
heightmap=surface 525, floor 525
max_surface_y=790
verdict=PASS
```

`grep -c 'Tethys native loaded from' run/probe/logs/latest.log` = 1 (lazy, once, on a `worldgen` thread). `./tethys-mod/gradlew -p tethys-mod test`: 5 + 4 + 5 + 9 tests, 0 failures, no `hs_err_pid` files.

## Signature confirmation (RESEARCH Open Question 4, A1-A8)

Read from the MDG sources jar (`neoforge-21.1.267-sources.jar`) and the game resources jar. Differences from RESEARCH Pattern 4:

- A1 confirmed: the noise settings shape loads as written; router keys are `barrier`, `continents`, `depth`, `erosion`, `final_density`, `fluid_level_floodedness`, `fluid_level_spread`, `initial_density_without_jaggedness`, `lava`, `ridges`, `temperature`, `vegetation`, `vein_gap`, `vein_ridged`, `vein_toggle`; constants (`0.0`) are accepted and the inherited `createBiomes` works on them.
- A3 confirmed: `LevelChunkSection.setBlockState(x, y, z, state, false)` plus `Heightmap.update`; `getOrCreateHeightmapUnprimed` for the two WG maps.
- A6 confirmed: `event.getSettings().setSpawn(BlockPos, float)` (declared on `WritableLevelData`).
- A7 confirmed: `level-type` is parsed as a `ResourceLocation` (`DedicatedServerProperties`); `tethys\:tethys` selects the mod preset.
- Difference: `ChunkAccess.getHeight(type, x, z)` returns the top block y (first available minus 1), not surface + 1; the probe adds 1 to compare with `columnSettings`-style `surfaceY + 1`.
- `ChunkAccess.getHeight` on a `LevelChunk` primes a missing WG heightmap from blocks, so the probe checks priming on a fresh `ProtoChunk` run through `fillFromNoise`, where the fill itself must have primed the maps.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] "Air above the spawn" is wrong for the finished world**
- **Found during:** Task 1 (first probe run, `land_above=minecraft:snow`)
- **Issue:** the spawn column is a y 525 peak; vanilla's `freeze_top_layer` feature lays a snow layer there once the chunk is decorated, so the finished block above the spawn is `minecraft:snow`, not air. Vanilla behaviour, not a column-data bug.
- **Fix:** the probe's `land_above` and `spawn` checks require a block with an empty collision shape (air or a one-layer snow layer); the strict air assertion stays on `getBaseColumn` (`base_column`) and the pre-feature `ProtoChunk` heightmap check.
- **Files modified:** `tethys-mod/src/main/java/dev/tethys/probe/TethysProbe.java`
- **Commit:** 4a1959e

**2. [Rule 3 - Blocking] Gson on the test classpath**
- **Found during:** Task 2
- **Issue:** the plan reads the datapack JSON "with Gson from the game classpath", but plain unit tests do not get the game libraries (the existing `build.gradle` comment says so for lz4 and slf4j).
- **Fix:** `testImplementation 'com.google.code.gson:gson:2.10.1'`, the version Minecraft 1.21.1 ships; test scope only, same precedent as lz4-java and slf4j-api.
- **Files modified:** `tethys-mod/build.gradle`
- **Commit:** 4a1959e (dependency added with the build changes; used by `DatapackConsistencyTest` in `bebd5b9`)

**3. [Process] TDD red step not run for `DatapackConsistencyTest`**
- **Found during:** Task 2 (`tdd="true"`)
- **Issue:** the datapack JSON the test checks already existed from Task 1, so the test passed on first run and was never seen failing.
- **Fix:** none; each assertion pins a value (min_y, height, sea level, flags, ids) that a plausible edit to the JSON would break.

**Total deviations:** 2 auto-fixed (1 Rule 1, 1 Rule 3) plus 1 process note. No scope change.

## Auth gates

None.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register. T-02-15: the native loads only through `TethysWorld`, created in `ServerAboutToStartEvent`; an unbound generator throws `IllegalStateException("Tethys generator used before server bind")`; the probe log has exactly one load line. T-02-16: the codec bounds `vertical_m_per_block` to 1..100 and the native validates overrides at `create` (plan 05). T-02-SC: no new Maven coordinates beyond the test-scope gson already pinned by Minecraft.

## Notes for later plans

- The seed-1 spawn is (7683, 525, 4920): a high plateau. Plan 09's in-game check should judge whether a spawn that high is acceptable (COL-03 flagged assumption); the engine's `findSpawn` rule is the lever, not the generator.
- The preset's `biome_source` is `multi_noise` over a constant-0 climate router, so every chunk draws one vanilla biome (snow from the temperature lapse at altitude is the visible effect). BIO-01 (plan 08) replaces the sampler via `createBiomes`.
- `runProbeServer` assumes the developer accepts the Minecraft EULA locally (`prepareProbeRun` writes `eula=true` into `run/probe`, which is gitignored).
- Chunk fill is the simple per-block loop (about 1000 `setBlockState` calls per column on tall land); a whole-section fast path is a later optimisation. PERF is record-only this phase.
- Spawn search runs on the server thread at world creation; with the probe the whole server start (cold continent simulation included) took about 2 s on this machine.

## Verification

- `./tethys-mod/gradlew -p tethys-mod runProbeServer`: exit 0, `verdict=PASS`, `generator.ok`, `spawn.ok`, `base_column.ok`, `heightmap.ok` all true; `max_surface_y=790`.
- `./tethys-mod/gradlew -p tethys-mod test`: all four test classes pass (23 tests).
- Acceptance greps: `grep -c 'extends NoiseBasedChunkGenerator'` = 1; `grep -c CreateSpawnPosition Tethys.java` = 2; `find src/main/resources -name '*mixins*.json' | wc -l` = 0; no `data/minecraft/dimension_type` or `data/minecraft/worldgen/noise_settings`; spawn x 7683, z 4920 is on continent (0, 0), not chunk (0, 0).
- Not run: `runClient` (needs the end-of-phase human check, plan 09); archive-extraction mode for `runProbeServer` (plan 07 packages the archive); non-macOS-arm64 hosts.

## Self-Check: PASSED

All nine created files and `build.gradle` exist; commits `4a1959e` and `bebd5b9` are on `main` (2 commits from `plan_head_before`).
