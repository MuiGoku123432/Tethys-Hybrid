---
spike: 003
idea: sr-interface
name: sr-interface
type: standard
validates: "Given Streams Reflowing 2.17.5 (NeoForge 1.21.1) and a synthetic Y-junction terrain sampler, when SR's RiverEngine plans on that sampler through its public interfaces, then there is a concrete path for the Tethys viewer to show the same channels the game builds (an exported SR result or Tethys-supplied routes), DEC-P25-24"
verdict: LATER
related: []
tags: [streams-reflowing, rivers, third-party, compatibility, DEC-P25-24, DEC-P25-28, DEC-P25-29, DEC-P25-30]
---

# Spike 003: Streams Reflowing interface and compatibility

**Verdict: LATER.** SR's per-column plan can be exported deterministically (tests 3 and 7) and matches
the water SR places on vanilla terrain (test 6a), but nothing shows it would place the same channels
on Tethys terrain (test 6b not run). The code predicts it would not today. The POC stays on Tethys-owned
rivers, as the user has since decided anyway (DEC-P25-30: Tethys makes its own rivers, and SR gets
first-class compatibility).

Words used below:
- **Streams Reflowing (SR):** a third-party NeoForge mod that plans and carves streams.
- **Plate / watershed:** SR splits the world into cells (768 blocks across in game) and plans each cell's
  streams separately.
- **Outlet:** a place a stream may end. In game that means a river, ocean or swamp biome.
- **`ColumnPlan`:** SR's answer for one block column: in channel or not, bed height, water height,
  flow direction.
- **Sampler:** the object SR asks for terrain heights.
- **Noise router:** the set of noise functions in a world's noise settings. Vanilla generators build
  terrain and climate from it. In Tethys's noise settings every entry is 0.

## What was run

| Item | Value |
|---|---|
| SR jar | `StreamsReflowing-1.21.1-neoforge-2.17.5.jar`, Modrinth version `9Phpmmh2`, SHA-256 `bac3ca024434359d70ce920cddb6b374616a49ff1134da0717110ad0152422c4` (pin matched; SHA-1 matched Modrinth's), kept only in git-ignored `tethys-mod/run/sr-download/` |
| Minecraft / NeoForge / JDK | 1.21.1 / 21.1.267 (`gradle.properties`) / Temurin 21.0.13.1 |
| Tethys | `feat/kinematic-engine` at 9bb88ce, then 7b39b73 (docs-only commits between runs), with this folder's harness |
| Decompiler | Vineflower 1.10.1 from the local Gradle cache. Output only in the session scratchpad, deleted at the end, never in git |
| Heap | 4 GB cap per JVM (plan 2 was running 12 worlds alongside) |

Commands (from `tethys-mod/`, with `J=$PWD/run/sr-download/StreamsReflowing-1.21.1-neoforge-2.17.5.jar`):

```
# attempt B and test 6a: headless dev server, vanilla world, seed 1; writes run/sr/out/result-probe.txt
./gradlew -Ptethys.srJar=$J runSrProbeServer
# attempt A, tests 1-4 and 7 on the far fixture, with the in-game config recorded by attempt B
./gradlew -Ptethys.srJar=$J -Ptethys.srMode=OCEAN -Ptethys.srConfig=run/sr/out/result-probe.txt \
  -Ptethys.srArgs=construct,network,determinism:repeat,determinism:reverse,determinism:cold,timing,timing:nobatch srStandalone
# fresh-JVM determinism: run determinism:repeat again in a second JVM
# near fixture: add -Ptethys.srSeaEdge=3000 -Ptethys.srTaper=true with -Ptethys.srArgs=construct,network
```

Without `-Ptethys.srJar` none of the spike tasks exist. `./gradlew compileJava` still passes and the
main mod is unchanged.

**The decision on record.** The jar carries its author's notice that he never grants permission to
decompile or read it. The spike paused at that point (6 minutes in). The user then decided (DEC-P25-29,
2026-12-08, relayed by the coordinator): "I say decompile just do not use any of this code
realistically we shouldnt need to either because of how sr works". The decompiled view was used only
to understand interfaces and behaviour. No SR code is in Tethys or in git. Class and method names appear
here; method bodies do not. Text inside the jar addressed to AI tools was treated as data, not as
instructions.

## Attempts A and B

- **A, a plain Java program outside Minecraft: works.** `new RiverEngine(seed, StreamsConfig, sampler)`
  and `plan(x, z)` run with no registry, level or file access. The first `plan()` near a plate builds
  that plate's network on the calling thread: 0.4-0.9 s, with helper calls from SR's own thread pool.
  One trap: `whenPlatesReady(...)` returns futures that never complete outside a running game. The first
  run hung on them, and the harness now calls `plan()` directly.
- **B, a headless dev server: works.** `StreamsWorldgen.engine(level)` returns SR's in-game engine. Its
  config (768-block watershed, 16-block read grid, outlets
  `#minecraft:is_river,#minecraft:is_ocean,#c:is_swamp`) was recorded and fed back into A.
- **What SR asks of the sampler:**
  - Heights are world block y. Sea level is 63, and ocean is marked by a height of -1000.
  - Two classification methods return 0 for land, 1 for river and 2 for ocean.
  - An outlet test reports whether a column's biome is in the outlet list. The interface's default
    answer is "every column", and with that answer SR plans no streams at all.
  - It uses `heightsBatch` when the sampler says it can batch, but it still makes thousands of single
    `height()` calls.
  - Calls come from the calling thread and from up to 10 SR threads at once.

## Tests

The fixture is Tethys-written and analytic:
- ground falls 2 % to the south;
- a trunk valley runs along x = 0 from the junction at (0, 2,000);
- two tributary valleys come in at plus and minus 30 degrees from z = -2,000;
- the V cross-sections are 60 blocks wide; the trunk and west tributary are 20 deep, the east tributary
  8 deep (it stands 12 blocks above the trunk at the junction).

Two variants:
- **"Far":** sea edge at z = 6,000.
- **"Near":** sea edge at z = 3,000, and valley cuts stop 2 blocks above sea level so no valley floor
  lies below the sea. It was added because SR made no streams anywhere near the far junction.

| # | Test | Result | Evidence | Threshold: kept or replaced |
|---|------|--------|----------|-----------|
| 1 | Build the engine and query `plan(x, z)` outside the game | **Pass.** No registry, level or file needed. Heights in block y, sea 63, ocean -1000. Networks built lazily per plate. The `whenPlatesReady` futures never complete outside a game | `attemptA-construct-plain-defaults.txt`, `attemptA-far-fixture-tests-1-4-7.txt`, `blockers.txt` | Kept |
| 2 | SR's own network on the Y fixture | **Fail.** SR placed no channel in either tributary or at the junction, in both variants. Its streams are parallel, meandering lines down the plain that end at the coast or ocean. They form only within about one watershed of an outlet: 10 of 121 plates far, 10 of 85 near. They do not follow the carved valleys: channel inside a V valley 0.19 % (far coast) and 14.7 % (near coast); within two valley widths of an axis 26.7 % (far), 47.2 % (near junction), 64.7 % (near coast). Next to the trunk they run about 35 blocks off its axis, outside the V. Bed never rises downstream: 0 of 57,153 downstream steps rise more than 1 block | `attemptA-far-*`, `attemptA-near-fixture-test2.txt`, `export-far/`, `export-near/`, `test2-bed-profile-check.txt` | Kept all four. Arms within 8 blocks: not met (no arms). 90 % within two valley widths: not met. Bed: met. Junction water level: not measurable (no junction) |
| 3 | Determinism | **Pass.** One 256 x 256 coastal window with 3,282 channel columns gave SHA-256 `47525f04...` repeated, on a new engine, in reverse order, cold, and in a fresh JVM. The hash covers all 23 `ColumnPlan` values | `attemptA-far-fixture-tests-1-4-7.txt`, `attemptA-far-fixture-fresh-jvm-determinism.txt` | Kept |
| 4 | Batch reads, re-entry, time, memory | **Mixed.** Batch: used, plus about 9,400 single calls for one cold window. Re-entry: none (the fixture cannot call back). Concurrent calls: up to 10. Warm 16 x 16 window: mean 0.67 ms, max 6.8 ms. A cold window that triggers plate builds: 0.8 s, and up to 3.0 s in a fresh area. Peak heap 230-250 MB. Batch off: same times | `attemptA-far-fixture-tests-1-4-7.txt` | "No re-entry" kept: met. "No window over 1 s" kept: not met by cold windows. Proposed for 6b: separate cold and warm bars, measured in game, where SR prepares plates ahead |
| 5 | Route input | **None found** in the inspected public API (this does not prove it is impossible). A `RiverNetwork` can be built from a caller's segment list, but nothing public installs one. The resolvers return a yes/no or a distance, not a destination. The footprint veto concerns structures. SR's height hooks for terrain mods (`ExactHeights`) answer only allow-listed signed callers | `test5-route-input-scan.txt` | n/a |
| 6 | 6a: plan against placed blocks, vanilla world seed 1 | **Water level: pass. Channel agreement: just under the bar.** 128 x 128 window: 98.49 % of columns agree on in-channel. All 247 disagreements are vanilla sea-level water SR did not place (244) or water hidden under tree leaves (3). The other 16,137 columns agree 100 %. Water level within 1 block of the plan in 1,097 of 1,097 shared channel columns (1,077 exact, 20 one block lower). 6b (a Tethys world) was not run | `attemptB-probe-and-test6a.txt`, `test6a-columns.tsv.gz` | 99 % bar kept, raw result 98.49 %. Proposed: count only columns that were not water before SR ran (100 % here) |
| 7 | Export | **Pass.** `PlanDump` writes the channel mask, corridor, bed, water and flow x and z as little-endian grids, plus a JSON header (origin, size, step, units, SR version and SHA-256, Tethys commit, a hash of all 23 values) and a PNG. It holds the six named `ColumnPlan` fields; the other 17 values have no readable names and are covered by the hash only | `export-far/`, `export-near/` (JSON, PNG, one gzipped mask) | Kept |

## Ownership options (informational after DEC-P25-30)

| Option | Classification | Evidence |
|---|---|---|
| Tethys routes to SR channels | **Unsupported by the inspected public interfaces** (would need SR's author) | Test 5: no route input; networks can be built but not installed |
| Tethys terrain to SR network and channels | **Feasible at the interface; poor fit on the fixture** | Tests 1, 3, 4, 6a, 7 work. Test 2: SR plans its own streams by its own rules, ignores carved valleys and only reaches about one watershed from an outlet. On a Tethys world its land/river/ocean reading would come from the zero noise router (see below) |
| Tethys trunks to SR tributaries | **Feasible through biome tags (shown on vanilla), unverified on Tethys** | `vanilla-river-mouth-map.txt`: an SR stream runs to a vanilla river biome and stops a few blocks inside it. Through the planning interface alone, marking the trunk as river changed nothing (`attemptA-far-fixture-trunk-as-river.txt`, `attemptA-trunk-as-river-flags.txt`) |

## Compatibility findings

**Would SR act on a Tethys world at all? Yes, and the code predicts it would misread it.**
- **SR's features would run.** They are added by biome modifiers to every biome in
  `#streamsreflowing:stream_biomes`, which defaults to `#minecraft:is_overworld`. The carver runs at
  the `lakes` step; currents, the water skin and snow clean-up at `top_layer_modification`; vegetation
  at `vegetal_decoration`. `TethysChunkGenerator` does not turn off biome decoration, and
  `streamDimensions` defaults to `minecraft:overworld`.
- **Heights:** for any generator SR reads `ChunkGenerator.getBaseHeight(x, z, OCEAN_FLOOR_WG)`, and
  `WORLD_SURFACE_WG` in places. In Tethys that calls `TethysWorld.columnAt`, which waits for a region
  build with no time-out (Pitfall 5). SR calls it from up to about 10 of its own threads.
- **The fast estimate:** `TethysChunkGenerator` extends `NoiseBasedChunkGenerator`, so SR also tries a
  fast height estimate from the noise router's `initial_density_without_jaggedness`. In Tethys's noise
  settings that is the constant 0. SR checks the estimate against real heights before using it, so it
  should be rejected; this is not verified. `fastTerrainEstimate=false` in SR's config turns the
  estimate off.
- **Land, river and ocean:** SR classifies columns with the biome source and the level's climate
  sampler from the noise router (`RandomState.sampler()`), not the chunk biomes Tethys writes in
  `createBiomes`. All-zero climate gives `minecraft:river` (asked of the overworld multi-noise source in
  the vanilla run). So on today's Tethys world SR would see river (an outlet) everywhere and ocean
  nowhere. On the fixture, "every column is an outlet" produced no streams at all. Predicted, not run.

**The double-river risk.**
- SR plans from the bed height under water and from biome tags. It does not see water blocks while
  planning.
- A Tethys river whose biome is tagged `is_river` is an outlet: SR's streams end at its edge (vanilla
  evidence).
- An untagged Tethys river looks to SR like a dry valley. SR may then cut its own stream beside it or
  through it. On the fixture its streams ran beside the valleys, not in them.
- At carve time SR does look at blocks. It gives existing non-ocean surface water a current
  (`flowVanillaRivers=true`). Tethys lakes and rivers would get SR currents, with directions SR
  estimates itself.
- SR changes its own streams to its river biome (`rebiomeStreams=1`).

**Switches SR offers** (file `config/streamsreflowing.properties`; keys from the generated file):
- What gets streams: `generateStreams`, `generateLakes`, `streamDimensions`, `streamBiomeBlacklist`
  (ids, `#tags` or `modid:*`), `outletBiomes` (default `#minecraft:is_river,#minecraft:is_ocean,#c:is_swamp`),
  `connectNearbyWater` / `connectRadius`.
- How it reads terrain: `terrainAccuracyLevel`, `fastTerrainEstimate`, `terrainFit`, `watershedSize`,
  `helpPrepareRegions` / `offloadRegionBuilds`.
- Existing water: `flowVanillaRivers`, `vanillaWaterFlow`, `spillOverWater`, `rebiomeStreams`,
  `rebiomeLakes`, `riverSeamAgreement`.
- Density and shape: `growDensity`, `wetnessMultiplier`, `minStreamLength`, widths and depths.
- Datapack tags it honours:
  - biome tags `streamsreflowing:stream_biomes`, `streamsreflowing:no_streams`, `no_bank_grass`,
    `rocky_banks`, `no_underwater_flora`;
  - river tags `minecraft:is_river`, `c:is_river`, `forge:is_river`, `tfc:is_river`; ocean tag
    `minecraft:is_ocean`;
  - structure tag `streamsreflowing:always_generates`; placed-feature tag `biome_boost_excluded`;
  - entity tags `drifts_in_current` / `ignores_current`.
- It adds its biome `streamsreflowing:stream` to `minecraft:is_river`.
- Java hooks: `RiverEngine.setDeadEndResolver` and `setResurgenceResolver`,
  `StreamsWorldgen.setFootprintVeto` (structures), `engine(level)` / `engineIfPresent`.
  `ExactHeights` is for allow-listed signed callers only. No NeoForge events, no inter-mod messages.
- Diagnostic system properties include `streamsreflowing.exact` (forces exact height reads) and
  `streamsreflowing.noformgrades`.
- All of this is tied to 2.17.5.

## Compatibility outlook (ranked, for a later phase)

1. **Make the noise-router climate agree with Tethys's chunk biomes.** BIO-02 already plans to move
   the climate into the router.
   - Why: SR, structure placement and `/locate biome` all read the router. With a zero router, SR sees
     river everywhere.
   - What it takes: router density functions fed from engine climate (Phase 4).
   - Without it, the other steps cannot work.
2. **Tag Tethys rivers and lakes so SR leaves them alone and feeds into them.**
   - River corridors that pick vanilla river biomes (DEC-A11 / CLM-03 "valley" values) are SR outlets.
   - Lake biomes need a tag listed in SR's `outletBiomes`, for example `#c:is_swamp` or an added tag.
   - Areas where Tethys owns the small streams get `streamsreflowing:no_streams`.
   - What it takes: a Tethys datapack plus the Phase 3/4 biome writes.
3. **Make SR's height reads safe and exact on Tethys.**
   - `getBaseHeight` must not stall SR's threads: warm regions first, or answer distant reads from
     `columnNow`.
   - Ship or recommend `fastTerrainEstimate=false`, since the router estimate is meaningless on Tethys.
   - What it takes: a small mod change, plus a measured smoke test (6b).
4. **A Tethys integration API.** Expose river data (mask, water level, flow direction, stream order)
   from the Tethys mod, the way Terrano documents a flow-data bridge.
   - SR cannot consume it today: its terrain-mod hooks are allow-listed, so this needs SR's author.
   - Other mods could use it now.
5. **A "hand small streams to SR" mode.** When SR is installed (detected by mod list), Tethys carves
   trunks and lakes, tags them as outlets, and leaves tributaries to SR. Depends on 1-3.
6. **Ask SR's author for a supported contract:** outlet and height providers for custom generators,
   inclusion in the signed-caller list, or route import. Your call.

## What SR's public interfaces do not expose

- Bank geometry, bank materials and vegetation.
- Edits made later by the carver and by the feature passes.
- 17 of the 23 `ColumnPlan` values (no readable names).
- Lake outlines (only through networks).
- Network segment fields, which have obfuscated names.

Everything named here, including the config keys, tags, `-1000` ocean marker and outlet semantics, is
tied to 2.17.5. SR releases about daily.

## Decisions for the user

1. **The verdict and thresholds.** LATER by DEC-P25-24's rule (tests 3 and 7 hold; 6b not run). Under
   DEC-P25-30, SR does not own channel geometry in any case. Please accept or restate these
   replacements:
   - 6a: count only columns not already water;
   - test 4: separate cold and warm bars;
   - test 2: the bars stand and were not met.
2. **Real-terrain smoke test (6b): now or at the Phase 3 gate.** The code predicts SR will misread a
   Tethys world until outlook item 1 is done. A run now would confirm that cheaply (one disposable
   world, SR in a throwaway run folder). A run after BIO-02 would test the real compatibility.
3. **Upstream contact** about the signed-caller hooks or a supported API (outlook 6). Nothing was sent.
4. **The harness.** Keep the guarded `-Ptethys.srJar` block and this folder for 6b and later
   compatibility checks, or remove them.
5. **The jar.** It stays in `tethys-mod/run/sr-download/` until you decide on 6b.
6. **Compatibility work placement.** Where outlook items 2, 3 and 5 go (Phase 3 rivers, Phase 4 biomes,
   or Phase 5 integration).
