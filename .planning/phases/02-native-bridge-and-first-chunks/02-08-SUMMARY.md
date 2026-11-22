---
phase: 02-native-bridge-and-first-chunks
plan: 08
subsystem: biome-spike
tags: [java, neoforge, biomes, multi-noise, terrablender, lithostitched, regions-unexplored, spike]
requires:
  - phase: 02-native-bridge-and-first-chunks
    provides: TethysChunkGenerator, TethysWorld and the headless probe (plans 05, 06)
provides:
  - "dev.tethys.spike.SpikeClimate: throwaway Climate.Sampler from six density functions over a column-height source"
  - "TethysChunkGenerator.createBiomes override (standard multi-noise source, spike sampler) and spikeSampler()"
  - "Probe biome grid (256 x 256, 16-block stride) with namespace counts, ocean/land checks, biome_source and dimension_type_tags lines"
  - "Gradle properties tethys.bioPack and tethys.spike.noRegionsTag; terrablender:overworld_regions tag entry"
  - "DEC-P2-03: BIO-01 passes; BIO-02 uses the MultiNoise route"
affects: [02-09 end-of-phase check, Phase 4 climate stages (BIO-02)]
requirements-completed: [BIO-01]
actuals:
  tokens: 5800
  tasks: 2
  commits: 2
plan_head_before: 09b4bdd28d50d17b7f449fc6fcd4ac472db604e8
plan_head_after: 7b467a9b7ff1909799dfd8c61c496c6bca607cb9
tech-stack:
  added: []
  patterns:
    - "Spike stub isolated in dev.tethys.spike; nothing in tethys-engine or tethys-jni references it"
    - "createBiomes mirrors NoiseBasedChunkGenerator.doCreateBiomes (BelowZeroRetrogen over Blender resolver over the biome source) so mod hooks on getNoiseBiome(x, y, z, sampler) still fire"
key-files:
  created:
    - tethys-mod/src/main/java/dev/tethys/spike/SpikeClimate.java
    - tethys-mod/src/main/resources/data/terrablender/tags/dimension_type/overworld_regions.json
  modified:
    - tethys-mod/src/main/java/dev/tethys/TethysChunkGenerator.java
    - tethys-mod/src/main/java/dev/tethys/Tethys.java
    - tethys-mod/src/main/java/dev/tethys/probe/TethysProbe.java
    - tethys-mod/build.gradle
    - .planning/PROJECT.md
key-decisions:
  - "DEC-P2-03: BIO-01 pass. The standard minecraft:multi_noise source fed a Tethys Climate.Sampler brings Regions Unexplored biomes along with no per-biome table, custom BiomeSource or mixin; BIO-02 uses this route and moves the climate into the tethys:tethys noise router in Phase 4; the explicit mapping is rejected"
status: complete
---

# Phase 2 Plan 08: BIO-01 biome spike Summary

BIO-01 passes: with `createBiomes` feeding the vanilla multi-noise biome source a Tethys `Climate.Sampler`, a pack with TerraBlender 4.1.0.8, Lithostitched 1.8.0 and Regions Unexplored 0.6.2 produces 18533 `regions_unexplored:` columns out of 65536 on the probe grid (98 distinct biomes), against 0 and 48 in the NeoForge-only control; the mechanism that brings Regions Unexplored along is Lithostitched's biome injector, not TerraBlender.

## Accomplishments

- `SpikeClimate`: continentalness (water depth below `seaLevel - 1`, height above it), erosion (largest height step to the four neighbours 8 blocks away) and depth from the real column; temperature, humidity and weirdness are bilinear value noise on a private splitmix64 lattice (512, 512, 256 blocks). A per-thread direct-mapped cache fetches each column once per burst.
- `TethysChunkGenerator.createBiomes`: one `fillChunk` for the chunk's heights, `columnAt` outside it, then `fillBiomesFromNoise` over `BelowZeroRetrogen.getBiomeResolver(blender.getBiomeResolver(biomeSource), chunk)`. `bind` now takes the world seed. `spikeSampler()` serves the probe.
- Probe: 256 x 256 grid at a 16-block stride centred on spawn (stride widenable with `-Dtethys.probe.biomeStrideQuarts`), `biome_count`, `biome_namespaces`, `regions_unexplored_count`, `biomes`, `biome_ocean_outside` and `biome_spawn_land` (read from the generated chunks), plus `biome_source` and `dimension_type_tags`.
- Gradle: `-Ptethys.bioPack=<dir>` copies exactly the three named jars into `run/probe/mods` (the mods folder is emptied otherwise); `-Ptethys.spike.noRegionsTag` excludes `data/terrablender/**` from `processResources`.

## Task Commits

1. Task 1 (tracer): `e621370` - sampler, `createBiomes`, probe grid; control run A green before Task 2
2. Task 2: `7b467a9` - region tag, Gradle properties, runs B and C, DEC-P2-03

## Spike evidence (seed 1, 256 x 256 grid, 16-block stride)

| Run | Mods | Tag | Biomes | `minecraft:` | `regions_unexplored:` | TerraBlender stem log line | Verdict |
|-----|------|-----|--------|--------------|-----------------------|----------------------------|---------|
| A | none | present (unused) | 48 | 65536 | 0 | none | PASS |
| B | TerraBlender, Lithostitched, Regions Unexplored | present | 98 | 47003 | 18533 | overworld and nether | PASS |
| C | as B | excluded (`dimension_type_tags=[]`) | 98 | 47003 | 18533 | nether only | PASS |

- `biome_source` is `net.minecraft.world.level.biome.MultiNoiseBiomeSource` in A and `dev.worldgen.lithostitched.impl.worldgen.biomeinjector.internal.InjectorBiomeSource` in B and C.
- Biome at chunk (0, 0) / at spawn: A `minecraft:deep_frozen_ocean` / `minecraft:desert`; B and C `regions_unexplored:hyacinth_deeps` / `regions_unexplored:joshua_desert`. These are read from generated chunks, so `createBiomes` itself delivers the injected biomes.
- Jar sha256: TerraBlender `0c49b5ef447a7f09100e9a210888a7347fbda0aa75322063991f6063b25fe3f9`, Lithostitched `204699b4e3aa3176e2da5b145c6c66887363821f2bd671ba77bd94750036e169`, Regions Unexplored `ccf32ed714f2724f54406b9e02a8d6f94d87dc5c72397bc39b3d6ed8f32412ea`. Read from the local pack directory, never committed (`git ls-files` for the three names prints nothing).

## What the run C result means

The plan expected the tag to be the switch (Pitfall 1) and allowed that run C might still show Regions Unexplored biomes, to be recorded as an observation. It did. Bytecode and jar inspection explain it:

- Regions Unexplored 0.6.2 has no TerraBlender class or reference and requires only Lithostitched. Its biomes come from Lithostitched's biome injector, which wraps the generator's biome source for `NoiseBasedChunkGenerator` generators with a `MultiNoiseBiomeSource` (`add_points`), independent of the TerraBlender tag.
- The tag does switch TerraBlender: with it, TerraBlender logs "Initialized TerraBlender biomes for level stem minecraft:overworld" for the Tethys stem (run B); without it, `getRegionTypeForDimension` returns null and the stem is skipped (run C). TerraBlender's own contribution is not visible in this pack because Regions Unexplored registers no TerraBlender region (only `minecraft:overworld` and `minecraft:nether` are registered).
- Untested: mods that do register TerraBlender regions (for example Biomes O' Plenty). Their hook is the `getNoiseBiome(x, y, z, sampler)` mixin read from the 4.1.0.8 bytecode, which the standard source with a custom sampler still triggers, but no such mod ran here. Recorded in DEC-P2-03 and the PROJECT.md risk bullet.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `Tethys.java` changed to carry the world seed**
- **Found during:** Task 1
- **Issue:** the plan asks the generator to keep the world seed "with the bound world", but `bind` took only the engine; the seed lives in `Tethys.onServerAboutToStart`.
- **Fix:** `bind(TethysWorld, long seed)`; the one caller in `Tethys.java` passes the seed it already had. The file is not in the plan's `files_modified`.
- **Files modified:** `tethys-mod/src/main/java/dev/tethys/Tethys.java`, `TethysChunkGenerator.java`
- **Commit:** e621370

**2. [Rule 1 - Bug] Helper named `clamp` collides with `DensityFunction.clamp`**
- **Found during:** Task 1 (first compile)
- **Fix:** renamed the helper `bounded`. **Commit:** e621370

**3. [Scope note] Two extra probe lines**
- `biome_source` and `dimension_type_tags` were added so the C result is explained by evidence in the probe file rather than by inference; found while debugging why run C still showed Regions Unexplored (a temporary reflection probe hit a `ClassCastException` naming `InjectorBiomeSource`). The temporary debug code was removed.
- **Commit:** 7b467a9

**Total deviations:** 2 auto-fixed, 1 scope note. No architectural change.

## Verification

- Control run A: `verdict=PASS`, `regions_unexplored_count=0`, 48 biomes (at least 4), ocean at chunk (0, 0), land at spawn.
- Run B: `Initialized TerraBlender biomes for level stem` count 2 (overworld and nether), `regions_unexplored_count=18533`.
- Run C: probe file present with count; overworld log line absent.
- Final default `runProbeServer` (no properties): `verdict=PASS`; `./tethys-mod/gradlew -p tethys-mod test` passes.
- `grep -rl SpikeClimate tethys-engine tethys-jni | wc -l` prints 0.
- The widening fallback from the edge note (8192 blocks, 32-block stride) was not needed because run B counted above 0.

## Auth gates

None.

## Known Stubs

`SpikeClimate` is an intentional throwaway (D-16): temperature, humidity and weirdness are hash noise and continentalness is a height mapping. It is replaced by engine climate stages in Phase 4 (BIO-02). Not recorded in the WINDOWS ledger: it is the spike's subject, not an unfinished feature.

## Threat Flags

None. T-02-23 (spike jars): jars loaded only under `tethys.bioPack` into the git-ignored probe run directory, sha256 recorded above, none committed. T-02-24 (record): three runs, their probe files and the TerraBlender log lines are cited in DEC-P2-03.

## Self-Check: PASSED

- FOUND: tethys-mod/src/main/java/dev/tethys/spike/SpikeClimate.java
- FOUND: tethys-mod/src/main/resources/data/terrablender/tags/dimension_type/overworld_regions.json
- FOUND: commits e621370, 7b467a9 (ancestors of HEAD)
- FOUND: DEC-P2-03 in .planning/PROJECT.md
