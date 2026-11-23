---
spike: 001
idea: dh-rust-lod
name: dh-rust-lod
type: standard
validates: "Given Distant Horizons 3.3.3 and Tethys in a NeoForge 1.21.1 dev client, when a DH world-generator override fills DH data sources from TethysWorld.fillChunk/columnAt, then DH accepts and stores them without running vanilla chunk generation, faster than its default path"
verdict: PARTIAL
related: []
tags: [distant-horizons, lod, jni, neoforge, DEC-D01]
---

# Spike 001: Distant Horizons LODs straight from the Rust engine

Pulls DEC-D01 (LOD mods) forward as a spike only. Nothing here is part of the mod: the code is a
second throwaway mod (`tethys_dh_spike`) in `src/`, compiled only under `-Ptethys.dhJar`.

## What This Validates

Given DH 3.3.3 and Tethys in a NeoForge 1.21.1 dev client, when a DH world-generator override fills
DH data sources from `TethysWorld.fillChunk`/`columnAt`, then DH accepts and stores them without
running vanilla chunk generation, and does so faster than its default vanilla-chunk path.

## Research

- Local jar `DistantHorizons-3.3.3-1.21.1-fabric-neoforge.jar` (from the user's Prism "Terra"
  instance; sha256 `864e70de…cbfab`) reports **DH 3.3.3, API 7.2.0**. `generateLod` /
  `API_DATA_SOURCES` have existed since API 4.0.0, so no fallback to `API_CHUNKS` is needed. The
  F&F pack pins 3.3.2, also new enough.
- Registration: bind a `DhApiLevelLoadEvent` in the mod constructor (`DhApi.events.bind`), and in it
  call `DhApi.worldGenOverrides.registerWorldGeneratorOverride(levelWrapper, generator)`. The
  wrapper's `getWrappedMcObject()` is the `ServerLevel`. Returned `success=true`.
- Wrappers: `DhApi.Delayed.wrapperFactory.getBlockStateWrapper(new Object[]{BlockState}, wrapper)`
  and `getBiomeWrapper(new Object[]{Holder<Biome>}, wrapper)`.

| Approach | DH call | Pros | Cons | Status |
|----------|---------|------|------|--------|
| Default | `generateChunks` (VANILLA_CHUNKS) | trees, features, zero code | full chunk pipeline per far chunk | baseline (run 3) |
| Chunk data | `generateApiChunks` (API_CHUNKS) | older API (2.0+) | 16x16 only, detail 0 only | not needed |
| Data sources | `generateLod` (API_DATA_SOURCES) | 64x64 columns per call, any detail level | bare terrain, API 4.0+ | **chosen** |

## How to Run

```bash
cd tethys-mod
./gradlew "-Ptethys.dhJar=<path to DistantHorizons-3.3.3-1.21.1-fabric-neoforge.jar>" runDhClient
```

- Needs `run/probe/world` (run `runProbeServer` once); it is copied to `run/dh/saves/tethys-dh`.
- `-Ptethys.dhMode=vanilla` is the baseline (override not registered).
- `-Ptethys.dhMaxDetail=N` offers DH coarser detail levels (untested).
- `-Ptethys.dhYRelative=false` reproduces the run 1 failure.
- DH's stored LODs are deleted before every run.

## What to Expect

The client loads straight into the world. Beyond the 6-chunk render distance the terrain is DH
LODs. `[dhspike]` lines in the console show the registration, the first eight `generateLod` calls
and running totals every 5 s; totals stop growing after about 95 s when DH's queue is empty.

## Observability

`[dhspike]` log lines (calls, columns, failures, fill ms, ms per call, biome count). DH's own store
is `run/dh/saves/tethys-dh/data/DistantHorizons.sqlite`, table `FullData`. Key lines from all three
runs are in `evidence/runs.txt`.

## Investigation Trail

1. **Run 1, absolute Y.** Override registered, `generateLod` called with `detail=0 width=64
   mode=FEATURES`, 14,445 calls and no fill failures in 41 s. But DH's render loader logged
   `Negative y size for the renderDataPoint! Data: [Y+:465 Y-:4033 …]` 6,244 times. 4033 is −63 as
   an unsigned 12-bit value: DH stores the Y of data-source points as given. `runApiValidation()`
   returning true did not catch it.
2. **Run 2, Y relative to the level's min Y.** Zero render errors. 19,311 calls, 79.1 M columns,
   0 failures; DH's queue drained in about 93 s. `FullData` held 20,736 detail-0 rows (144 x 144
   tiles of 64 blocks, about 9,200 blocks across) plus the down-sampled levels 1 to 8.
3. **Run 3, baseline.** `FullData` also reaches 20,736 detail-0 rows by t+90 s, but they are
   placeholders: row count is not a progress measure. Counting rows with more than 200 bytes of
   data, 5,456 were filled 12 min 41 s into the process, growing about 515 a minute at about 570 %
   CPU. The run was stopped there.
4. The first polling attempt in run 3 used a broken SQL expression and produced no numbers for nine
   minutes; only the last three samples are real.
5. **Run 5, baseline with DH `chunkGeneratorMode = "SURFACE"`** (features off). This run showed the
   "over 200 bytes" measure counts land tiles only: a placeholder row is 43 bytes and a finished
   ocean tile is 47. Counting rows over 43 bytes, 8,858 tiles were finished at 8 min 12 s, about
   18 tiles/s. DH's config comment lists only PRE_EXISTING_ONLY, FEATURES and INTERNAL_SERVER, but
   it kept the SURFACE value and stored about a sixth of the data, so the mode took effect.
6. **Run 6, baseline with FEATURES again**, corrected measure: 3,857 tiles finished at 8 min 15 s,
   about 8 tiles/s. This agrees with run 3's rate; run 3's "5,456 filled" was land tiles, and the
   ocean tiles still to come are cheaper, so a full-radius time cannot be extrapolated from it.

## Results

**Verdict: PARTIAL.** The mechanism is validated; three things are not.

Validated:
- DH accepts an override on NeoForge 1.21.1 and takes whole 64x64-column data sources from the
  Rust column function with no vanilla chunk generation.
- Cost is about 1.6 to 2.5 ms per data source including biome lookup, on DH's own worker threads.
- Rough speed, whole run: about 208 tiles/s with the override, about 18 with the default path set
  to SURFACE, about 8 with FEATURES. Same machine and world; one run for the override, two for
  FEATURES, one for SURFACE.
- Land tiles only (the first minutes of each run, before ocean dominates): about 137 tiles/s
  override, about 15 SURFACE, about 7.6 FEATURES. So features roughly double the cost of the
  default path, and the default path without them is still about 9x slower than the override:
  most of the gap is the chunk pipeline itself, not trees.
- FEATURES in DH 3.3.3 already excludes structures; only INTERNAL_SERVER generates them.
- Biomes: sampling `getBiomeSource().getNoiseBiome` with `TethysChunkGenerator.spikeSampler()` once
  per 4x4 blocks works from DH's threads; 49 distinct biomes were wrapped.

Not validated:
- **Appearance, by screenshot.** None could be taken from this session (no screen-recording
  permission). The user looked at the override client (run 4) and reported: "the terrain itself is
  correct", "very close", but trees, structures and snow are missing. So height alignment is
  confirmed by eye; the missing detail is the expected bare-terrain limit, not a defect.
- **Coarser detail levels.** Only detail 0 was requested, because `getLargestDataDetailLevel()`
  stayed at 0. The `columnAt` path for larger steps has never run.
- **The F&F pack and dedicated servers.** Dev client, single player, DH alone.

Gotchas for a real build:
- Pass Y relative to the level's min build height (run 1).
- `FullData` row count is not progress (run 3).
- LODs are bare terrain: no trees, features or structures until real chunks replace them.
- The layering in `RustLodGenerator.column` is a copy of the private
  `TethysChunkGenerator.blockAt`; a real build needs one source for both.
