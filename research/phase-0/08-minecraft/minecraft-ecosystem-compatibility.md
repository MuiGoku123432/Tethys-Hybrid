# Minecraft ecosystem compatibility for the Tethys vision

Phase 0 research · 2026-12-10 · branch `feat/kinematic-engine` at `49c22d4` · research only: no repository file was changed, nothing was built or run in the repository.

## How to read this

Every claim carries one of four labels.

- **[VERIFIED: source]**: I read that file or API response in this session. Paths under `mc/` are shallow clones in the session scratchpad (`/tmp/claude-1000/s/455378919419/scratchpad/mc/`); `mcsrc/` is the NeoForge-patched, decompiled Minecraft 1.21.1 source already present on this machine (`neoFormJoined1.21.1-20240808.144430`, NeoForge 21.1.227 userdev).
- **[INFERRED]**: follows from a mod description or from reading code, but was not run.
- **[ASSUMPTION]**: not checked this session.
- **[PROPOSAL]**: a recommendation.

Nothing below was tested in game. "Verified" means "the source says so", never "it works with Tethys". There are no timing measurements in this report except those quoted from the repository's own spikes.

Words used: **router** = the `noise_router` of a world's noise settings (the density functions vanilla uses for terrain and for the six biome climate parameters). **Sampler** = `Climate.Sampler`, the object a biome source asks for those six parameters. **NBCG** = `NoiseBasedChunkGenerator`. **SR** = Streams Reflowing. **RU** = Regions Unexplored. **DH** = Distant Horizons.

---

## 1. Executive summary

1. **Keep the generator a `NoiseBasedChunkGenerator` subclass, keep the direct Rust fill, and make the router truthful.** The repository already extends NBCG and bypasses the noise fill (`TethysChunkGenerator.java:38`, `:176-219`). That is the right shape, and FreeTerraForged does the same [VERIFIED: `mc/ftf/.../TerraForgedChunkGenerator.java:47`]. What is missing is everything other mods read *through* NBCG: the router's climate, `initial_density_without_jaggedness`, and the surface-rule pass. Today the router is all zeros and `buildSurface` is empty, so three things silently fail: injected surface rules (RU, TerraBlender, Biolith, Blueprint), structure biome checks and `/locate biome`, and SR's reading of land, river and ocean.
2. **A pure "vanilla noise fill with a Rust density function" is not enough on its own.** It is a real pattern (Terrain Diffusion's mod does exactly that), but the vanilla fill can only put water below one global sea level, so it cannot place rivers and lakes at elevation. A fully custom `ChunkGenerator` (TerraFirmaCraft, Tellus) loses every biome library, because Lithostitched, TerraBlender and Blueprint all test `instanceof NoiseBasedChunkGenerator`.
3. **Regions Unexplored: the route the repository already proved (BIO-01, DEC-P2-03) is correct, and the source explains why.** RU 0.6.x does not add its biomes to the multi-noise parameter list. It asks Lithostitched to *replace vanilla biomes* inside noise-defined regions. So RU biomes land wherever Tethys's climate yields the vanilla biome they stand in for. The gap is RU's surface rules, which never run on Tethys today.
4. **Streams Reflowing is real, closed-source and All Rights Reserved; the current 1.21.1 NeoForge release is 2.17.5, not 2.17.4.** Since the repository's spike, its author has published API documentation (revision 11) for a "Reflowing Core". Reading the plan is open to every mod. The one call Tethys would want, supplying its own per-chunk current field (`FlowLayers.register`), is limited to jars the author has signed. Stream carving can be switched off with documented keys. So SR offers Tethys a *presentation* layer, on the author's terms, and nothing Tethys can depend on.
5. **Water baseline: vanilla water blocks at Tethys heights plus a Tethys-owned per-chunk current field.** Vanilla source blocks at different heights with one-block flowing lips and falling columns are consistent with the vanilla fluid rules as read from source. Currents come from a server-side field applied to entities, as FreeTerraForged and SR do. A custom directional fluid (TerraFirmaCraft's design) is the alternative and costs compatibility with everything that tests for `minecraft:water`.
6. **LOD: Distant Horizons is the supported path and the repository already has it.** Voxy has no NeoForge build and no 1.21.1 build on Modrinth, has no generator API, and its licence forbids redistribution. DESIGN.md names Voxy as the example; that should be DH.
7. **Licences: no blocker for shipping optional adapters, with two cautions.** SR's jar carries a notice forbidding decompilation, and its useful hooks need a signed jar. Voxy forbids redistribution, so a fork cannot be shipped.

---

## 2. What the repository has today

### 2.1 Mod structure

| Area | Fact | Where |
|---|---|---|
| Toolchain | Minecraft 1.21.1, NeoForge 21.1.267, ModDevGradle 2.0.148, Java 21 | `tethys-mod/gradle.properties:2-3`, `build.gradle:3,9` |
| Licence, deps | "All Rights Reserved"; requires only `neoforge` and `minecraft` | `src/main/resources/META-INF/neoforge.mods.toml:3,12-24` |
| Generator class | `TethysChunkGenerator extends NoiseBasedChunkGenerator`, registered as `tethys:tethys` | `TethysChunkGenerator.java:38`, `Tethys.java:63-68` |
| Why NBCG | The class comment says: so TerraBlender and `ChunkMap` treat it as a vanilla noise generator. NeoForge makes the class extensible: its access transformer has `public-f ...NoiseBasedChunkGenerator` | `TethysChunkGenerator.java:33-37`; [VERIFIED: `neoforge-21.1.227.jar!/META-INF/accesstransformer.cfg:441`]. In `mcsrc` the class is `public final` before that transformer applies, so this route is NeoForge-only without a mixin |
| Codec | `biome_source`, `settings`, `vertical_m_per_block` (default 5.0), `overrides` | `TethysChunkGenerator.java:43-51`, `:40` |
| World preset | `tethys:tethys`: overworld uses dimension type `tethys:tethys_overworld`, generator `tethys:tethys`, biome source `minecraft:multi_noise` preset `minecraft:overworld`; Nether and End are vanilla | `data/tethys/worldgen/world_preset/tethys.json` |
| World-type list | The preset is added to the `minecraft:normal` world-preset tag, so it appears beside "Default" | `data/minecraft/tags/worldgen/world_preset/normal.json` |
| Dimension type | `min_y -512`, `height 2544`, `logical_height 2544`: the top block is y 2031, the hard maximum | `data/tethys/dimension_type/tethys_overworld.json` |
| Noise settings | Every router entry is the constant 0; `aquifers_enabled false`; `ore_veins_enabled false`; `sea_level 64`; `surface_rule` is an empty sequence; `spawn_target []`; cells 4 x 8 x 4 (`size_horizontal 1`, `size_vertical 2`) | `data/tethys/worldgen/noise_settings/tethys.json` |
| TerraBlender tag | The dimension type is listed in `terrablender:overworld_regions` | `data/terrablender/tags/dimension_type/overworld_regions.json` |
| Server binding | Engine constructed at `ServerAboutToStartEvent`, opened in `LevelEvent.Load` of the overworld, spawn regions warmed (512 blocks), foci updated each second | `Tethys.java:92-129`, `:138-157`, `:56`, `:199-222` |
| Spawn | `LevelEvent.CreateSpawnPosition` is cancelled and the spawn comes from the engine | `Tethys.java:230-239` |
| Creation UI | No custom creation screen. A progress overlay is drawn under the vanilla `LevelLoadingScreen` | `TethysClient.java:48-66` |
| Dedicated server | `level-type=tethys\:tethys` in `server.properties` (probe run) | `build.gradle:142-143` |

### 2.2 What the generator does at each step

| Step | Behaviour | Where |
|---|---|---|
| Structure starts, references | Inherited from `ChunkGenerator`. No terrain adaptation: the fill ignores the `StructureManager`, so there is no beardifier | `TethysChunkGenerator.java:176-180` |
| Biomes | Overridden. Makes one `fillChunk` JNI call for heights, then `chunk.fillBiomesFromNoise(resolver, SpikeClimate.sampler(...))` | `:141-162` |
| Climate | Spike stub. Continentalness, erosion and depth follow the real column height; temperature, humidity and weirdness are seeded value noise with no relation to the engine | `spike/SpikeClimate.java:36-46`, `:108-166` |
| Noise fill | Overridden. A second `fillChunk` JNI call, then a direct section write per column | `:176-219` |
| Blocks emitted | bedrock at `min_y`, stone, a 4-block cap of grass over dirt, or sand, or gravel, `minecraft:water` source up to the column's `waterY`, air | `:225-242`, `:54-63` |
| Fluids | Only still water sources. No flowing or falling water, no lava, no fluid post-processing marks (`setBlockState(..., false)`) | `:207` |
| Heightmaps | `OCEAN_FLOOR_WG` and `WORLD_SURFACE_WG` primed during fill | `:196-197`, `:209-210` |
| `getBaseHeight` / `getBaseColumn` | Answer from the engine (`columnAt`), so they agree with the placed terrain. `columnAt` waits for a region build with no time-out | `:245-263`; `TethysWorld.java:122-130` |
| Surface | `buildSurface` is empty | `:266-269` |
| Carvers | `applyCarvers` is empty | `:272-281` |
| Features, spawn | Inherited: biome decoration and `spawnOriginalMobs` run as vanilla | not overridden |

Two smaller observations. The engine already returns a per-column `waterY` (`TethysWorld.java:33-34`), so water above sea level needs no new JNI shape. And there are two `fillChunk` calls per chunk (biomes, then fill), not the one that DESIGN.md §2 states.

### 2.3 What the project already found (not repeated here)

**BIO-01 / DEC-P2-03 (pass).** A vanilla `minecraft:multi_noise` source fed a Tethys sampler produced 98 biomes with TerraBlender 4.1.0.8 + Lithostitched 1.8.0 + RU 0.6.2, against 48 without. 18,533 of 65,536 sampled columns were `regions_unexplored:`. The biome source at run time was Lithostitched's `InjectorBiomeSource`. Removing the TerraBlender tag changed nothing for RU. TerraBlender-region mods (Biomes O' Plenty) were not tried. The decision rejects an explicit climate-to-biome table and plans to move the climate into the router in Phase 4 (BIO-02). [VERIFIED: `.planning/PROJECT.md:141`, `:255`]

**Spike 001, DH from Rust (PARTIAL).** On DH 3.3.3 (API 7.2.0) a world-generator override using `API_DATA_SOURCES` / `generateLod` filled 64 x 64-column tiles straight from the column function. Quoted from the spike: about 1.6-2.5 ms per tile; about 208 tiles/s against about 18 (DH's SURFACE mode) and 8 (FEATURES) on the same machine. Y must be passed relative to the level's `min_y`. Only detail level 0 was exercised. LODs are bare terrain. Not tested: coarser detail levels, the full pack, dedicated servers. [VERIFIED: `.planning/spikes/001-dh-rust-lod/README.md`]

**Spike 002, hybrid features (PARTIAL).** Rust terrain first, then DH's own features pass, works, but it depends on four internal DH classes and one internal field (`FullDataSourceV2.regenerateLeaf`), and the Rust pass ran about 3x slower in hybrid mode for reasons not investigated. It was then built as the optional `tethys_dh` mod (`tethys-mod/src/dh`). [VERIFIED: `.planning/spikes/002-dh-hybrid-features/README.md`, `.planning/spikes/MANIFEST.md`]

**Spike 003, SR interface (LATER, on 2.17.5).** SR's planner runs outside the game and exports deterministically. On a synthetic Y-junction it ignored the carved valleys. It has no route input. It reads heights through `getBaseHeight(OCEAN_FLOOR_WG)` from up to about 10 threads, and reads land, river and ocean from the biome source with the *router's* sampler, so on today's Tethys world it would see `minecraft:river` everywhere. Decisions since: Tethys owns its rivers and SR gets first-class compatibility (DEC-P25-30); SR is revisited after BIO-02 (DEC-P25-31). [VERIFIED: `.planning/spikes/003-sr-interface/README.md`, `.planning/PROJECT.md:202-203`]

**Voxy.** `docs/distant-terrain.md` records that Voxy has no generator API and that a separate private add-on feeds an unofficial NeoForge fork ("F&F Voxy `local.6`") through `TethysWorld.fillLodTile`.

**River direction.** `.planning/research/phase-3-river-direction.md` already chooses simulated rivers stored as lines with their own water height, and FreeTerraForged's block recipe: a flowing top block for a one-block step, a falling column for bigger drops, sealed banks, a per-column current.

---

## 3. Vanilla and NeoForge 1.21.1 contracts

### 3.1 Generation steps

[VERIFIED: `mcsrc/.../chunk/status/ChunkPyramid.java:10-45`, `ChunkStatusTasks.java`]

| Status | Generator call | What a terrain-owning generator must get right |
|---|---|---|
| `STRUCTURE_STARTS` | `createStructures` | Structures decide placement *before terrain exists*, from `getBaseHeight`, `getBaseColumn`, `getFirstOccupiedHeight` and `getFirstFreeHeight` (`Structure.java:114,149-152`, `JigsawPlacement.java:114`). They check biome validity with `biomeSource.getNoiseBiome(..., randomState.sampler())` (`Structure.java:124`), which is the **router's** climate, not the biomes written into chunks |
| `STRUCTURE_REFERENCES` | `createReferences` | Nothing custom (needs starts within 8 chunks) |
| `BIOMES` | `createBiomes` | Writes the chunk's 4 x 4 x 4 biome cells |
| `NOISE` | `fillFromNoise` | Blocks, plus `OCEAN_FLOOR_WG` and `WORLD_SURFACE_WG` heightmaps |
| `SURFACE` | `buildSurface` | Vanilla runs `SurfaceSystem.buildSurface` with `generatorSettings().surfaceRule()` (`NoiseBasedChunkGenerator.java:232-270`) |
| `CARVERS` | `applyCarvers` | Optional |
| `FEATURES` | `applyBiomeDecoration` | Every mod's placed features. They read the `*_WG` heightmaps and the chunk biomes |
| `INITIALIZE_LIGHT`, `LIGHT` | none | See 3.6 |
| `SPAWN` | `spawnOriginalMobs` | Uses the chunk biome's spawn list |

Heightmap types [VERIFIED: `mcsrc/.../levelgen/Heightmap.java`]: `WORLD_SURFACE_WG` and `OCEAN_FLOOR_WG` during generation; `WORLD_SURFACE`, `OCEAN_FLOOR`, `MOTION_BLOCKING`, `MOTION_BLOCKING_NO_LEAVES` afterwards. `MOTION_BLOCKING` counts any fluid as a surface, so a river surface is where "top of world" features and snow land.

### 3.2 What only an NBCG gets

[VERIFIED: `mcsrc/.../server/level/ChunkMap.java:171-175`] `ChunkMap` builds the level's `RandomState` from the generator's own noise settings only when the generator is an NBCG. Any other generator gets `NoiseGeneratorSettings.dummy()`. That `RandomState` holds the router and the sampler that structures, `/locate biome` and the default spawn search read (`MinecraftServer.java:438`).

So for Tethys today, with a zero router, every reader of `randomState.sampler()` sees climate (0, 0, 0, 0, 0, 0). The repository's SR spike observed the consequence: all-zero climate resolves to `minecraft:river`.

### 3.3 Dimension limits

[VERIFIED: `mcsrc/.../dimension/DimensionType.java:45-49,63-65,96-104`, `BlockPos.java:51-53`] Y is packed in 12 bits. `Y_SIZE = 4064`, `MAX_Y = 2031`, `MIN_Y = -2032`. `height` is 16..4064 and a multiple of 16; `min_y` is a multiple of 16; `min_y + height <= 2032`; `logical_height <= height`. The repository's -512 / 2544 sits exactly at the top limit.

### 3.4 Biome source and climate

`MultiNoiseBiomeSource.getNoiseBiome(x, y, z, sampler)` samples six values (temperature, humidity, continentalness, erosion, depth, weirdness) and finds the nearest parameter point. The sampler is an argument, which is what lets Tethys keep the vanilla source and substitute the climate. Each biome library hooks this differently (section 5).

### 3.5 Why water above sea level is hard in the vanilla fill

[VERIFIED: `mcsrc/.../levelgen/NoiseBasedChunkGenerator.java:60,68-72,353-420`, `Aquifer.java:29-47,49-57`]

- The vanilla fill asks an `Aquifer` what to put where density is not solid. With aquifers disabled, that is one `FluidPicker` with one global level: water below `sea_level`, air above.
- The picker is `private final` in NBCG and `createNoiseChunk` is private. NeoForge's access transformer does not open them. Per-column water levels through the vanilla path therefore need the mod's own access transformer or a mixin, or the mod's own fill (which Tethys has).
- With aquifers enabled, water tables come from three router noises and are tied to a noise-derived "preliminary surface", with barriers between cells. They are designed for caves, not for a routed surface river.
- `Aquifer.FluidStatus` is just (level, fluid block). There is no notion of direction.

Fluid representation and rules [VERIFIED: `mcsrc/.../material/FlowingFluid.java:54-99,118-135,158-194`]:

- A water block is a source, or flowing with amount 1-7, or `falling` (shown as amount 8).
- When a fluid block ticks, its new state is computed from its neighbours: two or more adjacent sources over a solid block or a source make a new source; fluid directly above makes a falling block; otherwise amount = highest neighbour minus one, or empty.
- A non-source block that sits on top of water does not spread sideways ("water hole" rule, `:131`). A source does.
- `getFlow` derives a horizontal direction from height differences between neighbours. Between equal-height source blocks it is zero. That is why a channel of source blocks has no current.
- Entities are pushed by `fluidState.getFlow(...)` (`Entity.java:3193-3194`), and the client's water renderer reads the same call for the texture direction (`LiquidBlockRenderer.java:149`).
- NeoForge posts `CreateFluidSourceEvent` before a flowing block becomes a source (`FlowingFluid.java:166`, `EventHooks.java:723-725`).

Ticks at generation [VERIFIED: `NoiseBasedChunkGenerator.java:410-413`]: the vanilla fill marks a fluid position for post-processing only when the aquifer says the fluid should update. Blocks written with a direct section write (as Tethys does) get no tick until a neighbour changes. So a configuration that is *stable under the rules above* stays as generated, and an unstable one starts to move the first time anything next to it updates.

Freezing [VERIFIED: `mcsrc/.../biome/Biome.java` `getHeightAdjustedTemperature`, `:135-181`; `ServerLevel.java:510,547-556`]: biome temperature falls by 0.00125 per block above y 80, a hard-coded 80. Water freezes when the adjusted temperature is below 0.15 and block light is under 10, both at generation (the `freeze_top_layer` feature) and continuously, without rain. In a plains biome (0.8) that line is near y 600; in a taiga (0.25) near y 160. On a world that reaches y 1000 and more, highland lakes and rivers of `minecraft:water` will ice over according to the biome key and y alone, whatever Tethys's climate says. [INFERRED from the formula; not run]

### 3.6 Light at y 1024 and above

Structural facts only. A 2544-block dimension has 159 sections per chunk against 24 in vanilla. No measurement of light or render cost on Tethys worlds exists in the repository or in this report. [ASSUMPTION] Empty sections are cheap for both the light engine and section-culling renderers; this needs a measurement before any claim.

### 3.7 What a custom generator must provide for other mods

1. `getBaseHeight` and `getBaseColumn` that equal the placed terrain, and that do not block for minutes when asked far from players (structure searches and `/locate` ask far away).
2. Correct `OCEAN_FLOOR_WG` and `WORLD_SURFACE_WG` heightmaps after fill.
3. Chunk biomes from registry keys other mods recognise, with the tags they expect.
4. A router whose climate matches those chunk biomes.
5. A surface-rule pass, or modded biomes keep whatever top blocks the generator chose.
6. `default_block` stone under the surface: vanilla surface rules replace only blocks equal to the default block [VERIFIED: `mcsrc/.../levelgen/SurfaceSystem.java:149-154`].
7. A router `initial_density_without_jaggedness` that agrees with the terrain, because surface rules read a "preliminary surface level" from it [VERIFIED: `SurfaceRules.java:352-355`, `NoiseChunk.java:194-209`].
8. An NBCG type, or the biome libraries skip the dimension (section 5).

---

## 4. Architecture options for terrain ownership

### 4.1 The three shapes

| | A. Fully custom `ChunkGenerator` | B. Vanilla NBCG + Rust-backed density function | C. NBCG subclass, own fill, truthful router (recommended) |
|---|---|---|---|
| Who does it | TerraFirmaCraft [VERIFIED: `mc/tfc/.../TFCChunkGenerator.java:109`], Tellus [VERIFIED: `mc/Tellus/shared/mc1211/.../TellusChunkGeneratorBridge.java:32`] | Terrain Diffusion's mod: generator `minecraft:noise`, a custom density function as `final_density`, climate entries 0, aquifers off, custom biome source [VERIFIED: `mc/terrain-diffusion-mc/.../noise_settings/terrain_diffusion.json`, `TerrainDiffusionDensityFunction.java`] | FreeTerraForged [VERIFIED: `mc/ftf/.../TerraForgedChunkGenerator.java:47`, overrides at `:371-636`]; Tethys today, minus the router |
| Lithostitched, TerraBlender, Blueprint | Skipped: all test `instanceof NoiseBasedChunkGenerator` | Work | Work |
| `RandomState` from own settings | No (dummy) | Yes | Yes |
| Injected surface rules | Never run | Run | Run once `buildSurface` calls the vanilla system |
| Water at elevation | Free | Not possible without replacing the private fluid picker | Free (own fill) |
| Exact per-column heights | Free | Possible only if the function is not wrapped in `interpolated`, which means one evaluation per block | Free |
| Fill work for a 2544-high world | Up to the surface only | Every block of every column: 16 x 16 x 2544 = 651,264 positions per chunk against 98,304 in vanilla (arithmetic, not a timing) | Up to the surface only |
| Carvers, ore veins, aquifer caves | Own work | Vanilla, if wanted | Vanilla carvers can be re-enabled; aquifers need the router |
| Portable to Fabric | Yes | Yes | Needs a mixin or access widener: NBCG is `final` outside NeoForge |

### 4.2 Why not B alone

B is attractive because "everything vanilla just works", and it does for dry terrain. It fails the vision at the first highland lake. The vanilla fill has one fluid level per world. TerraFirmaCraft, which wanted its own water logic, wrote its own aquifer inside its own generator [VERIFIED: `mc/tfc/.../world/TFCAquifer.java:29`]. Terrain Diffusion's mod leaves aquifers off and has sea-level water only.

B also interpolates. `final_density` wrapped as `interpolated` is sampled at cell corners (4 blocks apart horizontally here) and trilinearly blended [VERIFIED: `NoiseChunk.java:350-360`]. A one-block channel step or bank would be smeared. Unwrapped, the function is exact but is evaluated per block.

The per-cell JNI concern in the brief is real for B: the function would have to answer from a per-chunk Java-side cache filled by one JNI call, as Terrain Diffusion does with its tile cache (`TerrainDiffusionDensityFunction.FillContext`).

### 4.3 Recommended: C, completed

[PROPOSAL] Keep `TethysChunkGenerator extends NoiseBasedChunkGenerator` and the direct fill. Add, in this order:

1. **Truthful router.** Register Tethys density-function types and reference them from `tethys:tethys` noise settings:
   - `temperature`, `vegetation` (humidity), `continents`, `erosion`, `depth`, `ridges` from engine climate. This is BIO-02 as already planned.
   - `initial_density_without_jaggedness` and `final_density` as "surface height minus y" from the same column data. Nothing in Tethys's own fill reads them. Their consumers are surface rules, SR's fast height estimate (spike 003), Lithostitched injectors that reference density functions, and debug screens.
   - These functions are constructed from codecs with no world attached. They need a per-dimension handle bound at server start, as the generator is bound now.
   - The functions must answer far from players without blocking (structure searches, SR's ten threads, DH's biome sampling). Use the non-waiting read (`columnNow`) there, and decide what "provisional" means for a structure start. This is an open design point, not a detail.
2. **Run the vanilla surface system.** Call `super.buildSurface` after the fill. Leave the top cap as stone wherever the biome should decide the surface, and place Tethys's own blocks where geology decides (bare rock, gravel bars, salt, river beds). Surface rules only touch stone, so the two layers do not fight. Give the noise settings the vanilla overworld surface rule as the base, so injected rules have something to prepend to.
3. **Structures.** Decide the beardifier policy (DEC-D01 is still open). Without it, villages sit on unadapted ground.
4. **Fluid marks.** Where Tethys places non-source water on purpose, either guarantee stability by construction or mark those positions for post-processing so they settle at generation, not when a player arrives.

Cost: moderate; mostly Java, plus a climate read in the JNI. Risk: the blocking/non-blocking read policy in point 1.

---

## 5. Biome mods and libraries

### 5.1 Regions Unexplored (priority target)

| Item | Finding |
|---|---|
| Current 1.21.1 NeoForge | 0.6.3-neoforge-21.1, released 2026-10-19, requires Lithostitched. 0.6.2 (2026-07-12) is what BIO-01 ran. [VERIFIED: Modrinth API `project/regions-unexplored/version`, dependency `XaDC71GB` = lithostitched] |
| DESIGN's claim | Correct. The project page says 0.6 or above needs Lithostitched 1.7.9+, and 0.5.9 or below needs TerraBlender. [VERIFIED: Modrinth project body] |
| Licence, source | MIT; `github.com/Apollounknowndev/RegionsUnexplored`. [VERIFIED: Modrinth API; `mc/RegionsUnexplored/LICENSE`] Source read: branch `21.1` at `ea78a0f` (2026-08-16), build version string "0.6". The 0.6.3 release was not diffed against it |

**How it injects biomes** [VERIFIED: `mc/RegionsUnexplored/src/common/main/java/net/regions_unexplored/lithostitched/RULithostitched.java`, `config/state/common/BiomeTarget.java`]:

- Most RU biomes are registered as Lithostitched **`replace_partially`** injectors: "where the base source returned one of these vanilla biomes (`can_replace`), and this position is inside my *region*, and optional climate ranges hold, return my biome instead". Regions come from RU's config groups through Lithostitched's region event.
- A few are special. Two cave biomes use `add_points` with a depth range of 0.2 to 0.9. Inferno uses `force_placement` gated on depth and on an RU density function, and wraps the router's `fluid_level_floodedness` to suppress aquifers there.
- Surface rules are a Lithostitched `add_surface_rule` modifier for level `minecraft:overworld`, prepended.

**What Lithostitched requires** [VERIFIED: `mc/litho/src/common/main/java/dev/worldgen/lithostitched/impl/worldgen/biomeinjector/internal/BiomeInjectorManager.java`, `InjectorBiomeSource.java`, `worldgen/surface/SurfaceRuleManager.java`, `mixin/common/ChunkMapMixin.java`; branch `cloche` at `cd5482e`, version string 1.8.0+beta1; the 1.8.1 release was not diffed]:

- Biome injection: the level stem's generator must be an NBCG, and the biome source's codec must not be in `#lithostitched:cannot_inject_into` (fixed, checkerboard). It then wraps *whatever* source is there in `InjectorBiomeSource`. The wrapper calls the base source with the sampler it was given and passes that same sampler's values to the injectors.
- `add_points` runs only when the root source is a `MultiNoiseBiomeSource`. The replace and force kinds work over any source.
- Surface rules: NBCG only. It rebuilds the generator's noise settings with the merged rule. Nothing else happens; the rule takes effect only when something runs the surface system with those settings.
- Router wrapping: a mixin on `ChunkMap`'s `RandomState.create` call.

**Consequences for Tethys:**

1. *RU biomes appear in climatically sensible places if and only if the vanilla biome under them is sensible.* RU does not read Tethys's climate. It substitutes relatives of the vanilla biome that the base source chose. Fix the Tethys climate-to-vanilla-biome result and RU follows. This matches BIO-01, where the spike climate's random temperature and humidity produced RU biomes at random latitudes.
2. *RU's surface rules never run today* (`buildSurface` is empty). RU biomes on Tethys get Tethys's grass and dirt cap, never RU's own surface blocks. Recommendation 2 in 4.3 fixes this. [INFERRED from the two sources; BIO-01 counted biomes, not surface blocks]
3. *RU's cave biomes key on the `depth` parameter*, which the spike sampler supplies (`SpikeClimate.java:153-166`). A real router `depth` must keep the same meaning (0 at the surface, rising with depth below it) or these biomes move.
4. *Inferno's aquifer wrap* assumes vanilla aquifers. With aquifers off it is inert. Harmless.
5. *RU features* are ordinary placed features. Those using `MOTION_BLOCKING` or `WORLD_SURFACE_WG` placement will work on Tethys heights. Which RU features assume vanilla terrain shape (for example cliffs for Chalk Cliffs or Prismachasm's chasm) was not audited. [ASSUMPTION]

**The three options in the brief:**

| Option | Verdict |
|---|---|
| (a) Keep `MultiNoiseBiomeSource`, feed Tethys climate through a sampler | **Survives every injection path read** (Lithostitched wrapper, TerraBlender mixin, Biolith mixin all take the sampler argument). Proved for RU by BIO-01. Keep it, and put the same climate in the router |
| (b) Own `BiomeSource` choosing keys from tags or a habitat table | Lithostitched would still wrap it and RU's replace-type biomes would still appear over the vanilla keys it returns. But `add_points` stops, TerraBlender stops entirely (it requires `MultiNoiseBiomeSource`), and the project has already rejected this (DEC-P2-03). Use it only as a narrow override layer |
| (c) NBCG with a Rust-backed density tree | See section 4: needed for the router, not sufficient as the fill |

[PROPOSAL] The DESIGN's "habitat class to biome key" mapping and the repository's "no per-biome table" decision conflict. Reconcile them as two layers: multi-noise from engine climate for the general case (all biome libraries work), plus a small, data-driven **override** resolver for places the six parameters cannot express (lakes, deltas, salt flats, mangrove coast, fjord walls), applied after the injectors. CLM-03 in `.planning/REQUIREMENTS.md:54` already asks for "a minimal explicit override layer". The override must return keys that exist; a missing modded key falls back to the multi-noise answer.

### 5.2 Other libraries and packs

Level uses DESIGN §8.3's four words. "Native" below means "expected to work through option (a) with no Tethys code specific to that mod"; none is tested except where stated.

| Target | 1.21.1 NeoForge version | Licence | Mechanism | Level | Evidence |
|---|---|---|---|---|---|
| Lithostitched | 1.8.1 (2026-10-14) | MIT | Wraps the biome source; modifiers for surface rules, router, features; needs NBCG | Native once router and surface pass exist | [VERIFIED: source as above; Modrinth API]; biome path run in BIO-01 with 1.8.0 |
| TerraBlender | 4.1.0.8 (2025-01-05, beta) | LGPL-3.0 | Mixin on `MultiNoiseBiomeSource.getNoiseBiome` picks a per-region parameter tree by layered noise, then looks up the sampler's point; needs NBCG + `MultiNoiseBiomeSource` + dimension-type tag; surface rules by mixin on `NoiseGeneratorSettings.surfaceRule()` | Native for biomes (tag already shipped); surface rules need the surface pass | [VERIFIED: `mc/tb` branch `1.21.1` at `c903443`, `Common/.../mixin/MixinMultiNoiseBiomeSource.java`, `MixinParameterList.java`, `MixinNoiseGeneratorSettings.java`]; initialisation observed in BIO-01; no region mod tried |
| Biomes O' Plenty | 21.1.0.14 (2026-06-20, beta) | All Rights Reserved | TerraBlender regions (requires TerraBlender and GlitchCore) | Native through TerraBlender, untested | [VERIFIED: Modrinth dependencies]; mechanism [INFERRED from the dependency] |
| Oh The Biomes We've Gone | 2.6.4 (2026-11-27) | All Rights Reserved | Requires TerraBlender, CorgiLib, Oh The Trees You'll Grow, GeckoLib | Native through TerraBlender, untested | [VERIFIED: Modrinth dependencies]; mechanism [INFERRED] |
| Nature's Spirit | 2.3.2 (2026-10-25) | Custom ("Nature's Spirit License") | Requires Lithostitched | Native through Lithostitched, untested | [VERIFIED: Modrinth dependencies]; source not read |
| Biolith | 3.0.14 (2026-07-15) | LGPL-3.0 | NeoForge module exists. Mixins on `MultiNoiseBiomeSource` (parameter list and resolver lambdas, using the sampler) and on `NoiseGeneratorSettings` | Native for biomes [INFERRED]; untested | [VERIFIED: `mc/biolith/neoforge/`, `common/.../MixinMultiNoiseBiomeSource.java:39-103`] |
| Blueprint | 8.2.2 (2026-12-08) | Abnormals License | Wraps the biome source in `ModdedBiomeSource` (biome slices); surface rules only for NBCG | Native [INFERRED]; untested | [VERIFIED: `mc/blueprint/.../ModdedBiomeSlicesManager.java:104`, `SurfaceRuleModifier.java:42`] |
| Terralith | 2.6.2 (2026-06-09) | Stardust Labs licence | Datapack-in-a-mod that replaces overworld worldgen data; now requires Lithostitched | **Conflicting** as a terrain owner. Its biomes could only be used through a deliberate mapping | [VERIFIED: Modrinth API]; contents not read |
| Tectonic | 3.0.28 (2026-09-11) | MIT | Ships `data/minecraft/worldgen/noise_settings` plus its own density-function types; requires Lithostitched | **Conflicting** (terrain owner). It replaces `minecraft:overworld` noise settings, which the Tethys preset does not use, so it should be inert in a Tethys world | [VERIFIED: `mc/tectonic/src/common/main/resources/resourcepacks/tectonic/data/minecraft/worldgen/noise_settings`]; "inert" is [INFERRED] |
| William Wythers' Overhauled Overworld | 2.6.7 (2026-05-28) | CC-BY-NC-ND-4.0 | Requires Cristel Lib; no source listed | Conflicting as terrain owner [INFERRED from description] | [VERIFIED: Modrinth API] |
| Continents (Stardust Labs) | none for 1.21.1 on Modrinth's latest listing | Stardust Labs licence | Datapack | Conflicting | [VERIFIED: Modrinth API, game versions list] |
| Terra (PolyhedralDev) | no NeoForge build | MIT | Own platform generator | Not applicable | [VERIFIED: Modrinth API loaders] |
| TerraFirmaCraft | 4.2.16 (2026-11-12) | EUPL-1.2 | Total conversion: own generator, own `RegionBiomeSource`, own aquifer | Conflicting; a precedent, not a target | [VERIFIED: `mc/tfc` branch `1.21.x` at `8dbb10c7`] |
| FreeTerraForged | on Modrinth for 1.21.1 | MIT | NBCG subclass, own fill and surface, flow field | Conflicting; closest prior art | [VERIFIED: `mc/ftf` at `287474f`] |

Precedent notes. TerraFirmaCraft's `world/region/` package is a staged region generator (continents, hotspots, islands, mountains, rivers and lakes, climate, biome and rock choice) [VERIFIED: directory listing]. It solves compatibility by not attempting it. FreeTerraForged, the closest prior art, keeps NBCG and carries about fifty mixins [VERIFIED: `mc/ftf/common/.../mixin/` listing], and has explicit Lithostitched and TerraBlender compatibility classes; the repository's own notes already cover its river model.

---

## 6. Water and flow

### 6.1 Streams Reflowing: what is verified

| Item | Finding | Evidence |
|---|---|---|
| Exists; author | Yes; Modrinth owner `nice.john`; 917,849 downloads; published 2026-07-12 | [VERIFIED: Modrinth API project and members] |
| Current 1.21.1 NeoForge | **2.17.5**, version id `9Phpmmh2`, 2026-11-15. DESIGN cites 2.17.4 (`7KEOHG7c`, 2026-11-14), which is one release behind. No newer release exists on Modrinth | [VERIFIED: Modrinth API] |
| Licence, source | All Rights Reserved. No source link. Public issue tracker and docs at `github.com/nice-john/SR-Public` | [VERIFIED: Modrinth API; `mc/srpub`] |
| Extra restriction | The jar carries the author's notice refusing permission to decompile or read it | [VERIFIED: `.planning/spikes/003-sr-interface/evidence/blockers.txt`; not re-read] |
| Stated incompatibilities | "has so far only been found incompatible with Terrain Diffusion and Tellus". No reason is given | [VERIFIED: Modrinth project body] |
| Why those two | Unknown. Both own terrain heights from data outside the noise router (Tellus is a non-NBCG generator; Terrain Diffusion has a zero climate router and a GPU-backed height function). Tethys shares both traits | [INFERRED]; do not treat as explained |

**What it does technically.** Sources: the repository's spike (jar 2.17.5, decompiled under DEC-P25-29) and the author's public docs (commit `a725da7`, 2026-12-09).

- It plans streams per "plate" (768 blocks by default) from terrain heights read through `getBaseHeight(OCEAN_FLOOR_WG)`, with outlets defined by biome tags (`#minecraft:is_river`, `#minecraft:is_ocean`, `#c:is_swamp`). [VERIFIED: spike 003; docs `config-packs.md`, `api/heights.md`]
- Its work is added to biomes by biome modifiers: a carver at the `lakes` step, currents and clean-up at `top_layer_modification`, plants at `vegetal_decoration`. [VERIFIED: spike 003]
- Streams are filled with plain water by default. A custom "stream water" exists with eight directions (`Platform.streamWater(dir8)`), used when `forceBakedFluid` is set or when Flowing Fluids is installed. [VERIFIED: docs `api/reading-the-world.md`, `config-packs.md`]
- Currents are a per-chunk layer: for each of 256 columns an angle byte, a speed byte and a y-band (low, high). [VERIFIED: docs `api/spi.md`, `FlowLayerProducer` example]
- Currents push players, boats, mobs and items, with per-kind strengths, and entity-type tags to opt in or out. [VERIFIED: docs `config-packs.md`, `datapacks/biome-groups-and-tags.md`]
- "Water spreads across pool surfaces" (`spillOverWater`) is described as changing vanilla's rule that flowing water stops at a source. How (a mixin into the fluid class, presumably) is [INFERRED].

**Switches** [VERIFIED: docs `config-packs.md`; keys also seen in the 2.17.5 config by the spike]:

- `generateStreams=false`: "no streams anywhere (lakes and currents still work)". `generateLakes=false`. So carving can be disabled while keeping flow.
- `flowVanillaRivers=true`: "Give vanilla rivers and terrain-mod rivers one coherent current toward the sea". SR estimates that direction itself (spike 003).
- `vanillaWaterFlow`, `spillOverWater`, `boatsFloatOnFlowingWater`, push strengths.
- `streamDimensions`, `streamBiomeBlacklist`, `outletBiomes`; tag `#streamsreflowing:no_streams`.
- `rebiomeStreams` / `rebiomeLakes`: the docs give default 1 (on), the Modrinth page says "disabled by default". The two sources disagree.

**API** [VERIFIED: docs `api/*.md`, "revision 11"]:

- Packages `dev.reflowing.api.v1` and `.spi`; entry point `Reflowing.api()`; core mod id `reflowing`, dependency range shown as `[3.0.0,)`.
- Open to every mod: reading stream plans (channel, bed, water height, downstream unit vector), lakes, sinks, plunge pools, plates, heights.
- Signed-only during the beta: `FlowLayers.register` (supply your own currents), `Hooks.deadEnds/resurgence/footprintVeto/continents`, `Planners.create`, declaring `Need.NETWORKS`, the fast heights path, distant-view helpers. An unsigned call is ignored with one log line. Becoming a partner: open an issue; the author signs the jar.
- "Config packs": a mod can ship `reflowing/config_pack.properties` in its own jar to set SR's world settings. Data only, no signature. The player's own settings always win, and settings are global, not per dimension.
- No API artifact coordinates are published yet (the docs contain a developer TODO).

**A version gap that must be resolved before planning on the API.** The docs speak of Reflowing Core 3.0, `config/reflowing.properties` and config packs. The newest public release is 2.17.5, whose config file the spike recorded as `config/streamsreflowing.properties`. I found no 3.x release on Modrinth. Whether revision 11 is in 2.17.5, in an unreleased 3.0, or published elsewhere is **not verified**. The spike's findings in 2.17.5 (`setDeadEndResolver`, `setFootprintVeto`, "allow-listed signed callers") are the same hooks under older names, so the design is not new, but the public, documented surface is.

**Compared with spike 003.** Still true: no route input; SR plans its own network; it reads climate from the router; heights from `getBaseHeight`. New since the spike: a documented read API, a documented (signed) way to add currents, a documented partner process, config packs, and "continents" registration for terrain mods (signed, "to open once Rivers Reflowing is released"). The spike's statement that "SR documents no developer API" (DEC-P25-29) is out of date as of 2026-12-09.

**What SR really offers Tethys.** A possible *presentation* of Tethys's currents and a rich bank and particle layer, if (1) the author signs a Tethys adapter jar, or the beta ends, and (2) carving is disabled by a config pack or the `no_streams` tag. Without the signature, the best available is SR's own guess at flow on Tethys's water (`flowVanillaRivers`), which is not Tethys's direction field and is untested on stepped water above sea level. SR cannot take Tethys's drainage geometry. It is All Rights Reserved and has released almost daily. It is a good optional adapter and a poor foundation.

### 6.2 Alternatives for flowing water at any elevation

| Approach | How direction is held | Entities move? | Evidence | Fit |
|---|---|---|---|---|
| Vanilla blocks only | Implied by height differences between neighbouring fluid blocks | Only on lips and falling columns; nothing on level reaches | [VERIFIED: `FlowingFluid.getFlow`] | Geometry yes, currents no |
| TerraFirmaCraft river water | A custom fluid extending `WaterFluid` with a 16-direction `FLOW` property on fluid and block state; `isSource` always true; `isSame` as water; shares NeoForge's water `FluidType`; overrides `getFlow` to return the stored vector | Yes, through vanilla's own push and the vanilla renderer's texture direction, with no extra system | [VERIFIED: `mc/tfc/.../fluids/RiverWaterFluid.java`, `blocks/RiverWaterBlock.java`, `world/river/Flow.java`] | Elegant; but the block is not `minecraft:water`. TFC places it only near sea level (`ChunkNoiseFiller.java:392,447`) |
| FreeTerraForged flow field | One byte per column per chunk (5 bits direction, 3 bits strength), stored with the chunk, sent to clients, applied by mixins | Yes | [VERIFIED: `mc/ftf/.../ChunkFlowField.java`, `FlowFieldSyncPayload.java`, mixin list] | Keeps vanilla water |
| SR flow layers | Angle + speed + y-band per column | Yes | [VERIFIED: docs] | Same idea; closed |
| Flowing Fluids 2.0.3 (LGPL-3.0) | Finite, simulated fluids; oceans, rivers and swamps act as infinite sources by biome | It is a physics mod, not a current field | [VERIFIED: Modrinth API and project body] | **Hazard, not a baseline**: finite water would drain placed rivers outside river-tagged biomes. SR ships a setting specifically to survive it |
| River Redux | n/a | n/a | [VERIFIED: Modrinth API: latest versions are for 1.21.6-1.21.8] | Not checked for 1.21.1 |
| "Water Physics Overhaul", "Wilder Waters", "Rivers flow", Create-style | Not found on Modrinth under those slugs; not investigated further | | [VERIFIED: Modrinth API returned no project for the slugs tried] | Out of scope until named precisely |

### 6.3 Is worldgen-placed vanilla water stable?

From the fluid rules in 3.5, by reading, not by test [INFERRED]:

- **Level reach or lake of source blocks, sealed banks:** stable. No neighbour is lower, so nothing spreads.
- **One-block step** (upper pool of sources, lower pool of sources one block down): when the upper edge source updates, it spreads into the air block above the lower pool's first column, as a flowing block of amount 7. That block sits on water, so by the water-hole rule it does not spread further. Result: a one-block lip, which is the FreeTerraForged recipe. Tethys can place that lip block itself so the chunk is already settled.
- **Step corners and bends:** a lip position with two source neighbours over a source becomes a *source* (infinite-water rule), and a source does spread sideways. On a curved or diagonal step line the lower pool's edge could grow a creeping extra layer. NeoForge's `CreateFluidSourceEvent` lets Tethys refuse source creation in step zones, server-side, without a mixin. This is the main thing to test.
- **Drops of two or more:** a falling column under a source is what vanilla itself would create; stable if the column is laterally sealed or lands on water.
- **Player edits:** removing a bank block releases vanilla spreading. Policy [PROPOSAL]: accept vanilla behaviour locally; do not re-simulate.
- **Ice:** see 3.5. Highland `minecraft:water` freezes by biome key and y.
- **Waterlogged blocks** hold a source and are unaffected by the above.

### 6.4 Recommendation

[PROPOSAL] **Standalone baseline**

1. *Geometry:* `minecraft:water` sources at the engine's per-column water height; one-block lips pre-placed as flowing blocks; falling columns at drops; sealed banks. All decided at planning time in the engine, where leak checks belong (the repository's Phase 3 direction already says this).
2. *Currents:* a Tethys-owned per-chunk field (direction, speed, y-band per column) written at generation from the reach graph, stored with the chunk, synced to clients. Applied to entities in water on the server. Boats, items, players and mobs move; lake interiors carry zero.
3. *Appearance:* optional and client-side. Particles first. Texture direction can follow the same field because the vanilla renderer reads `getFlow`; changing what `getFlow` returns for water is a mixin into a vanilla class and needs a compatibility check against SR and Flowing Fluids.
4. *Guards:* refuse source creation in step zones; a documented stance on Flowing Fluids (unsupported, or tag Tethys water biomes as river so they count as infinite).

Why a field over a custom fluid: the water stays `minecraft:water`, so fishing, waterlogging, farmland, mob spawning, bottle filling, other mods' fluid checks and SR's own handling of "terrain-mod rivers" keep working. A TerraFirmaCraft-style fluid remains a credible second option if the field's entity handling proves fragile; TFC shows it can share water's fluid type and equality.

[PROPOSAL] **Adapter strategy for SR**

- Tier 0, no code: ship biome tags (rivers as `#minecraft:is_river`, lakes in an outlet tag, Tethys-owned areas in `#streamsreflowing:no_streams`) and, if config packs exist in the release in use, a pack that sets `generateStreams=false` and `generateLakes=false`. Requires the router climate first (spike outlook item 1).
- Tier 1, open API: when SR is present, read nothing from it and let it decorate. Test whether `flowVanillaRivers` fights the Tethys field (two pushes on one entity). If it does, the Tethys field should stand down where SR reports a current, or the pack turns SR's river flow off.
- Tier 2, signed: a separate optional adapter jar that registers a `FlowLayerProducer` backed by the Tethys field. Needs the author's signature per release until the beta ends. Ask before building.
- Never: depend on SR for geometry, or mix into SR's classes (renamed every release by the author's own statement).

---

## 7. Seasons

| Item | Serene Seasons | Ecliptic Seasons |
|---|---|---|
| 1.21.1 NeoForge | 10.1.0.9 (2026-09-05, beta); requires GlitchCore | 0.15.6.0.1 (2026-11-26, beta). It exists for NeoForge 1.21.x |
| Licence | All Rights Reserved | Repository: code BSD-3, resources CC BY-NC-SA 4.0. Modrinth lists "All Rights Reserved". The two disagree |
| How it decides | Per biome. Seasonal temperature = the biome's own height-adjusted temperature plus a per-sub-season offset, unless the biome is in `#sereneseasons:tropical_biomes` or `blacklisted_biomes`, or its base temperature is above 0.8. Snow and ice hooks compare that value with 0.15. Dimension whitelist in config | Biome tags under `eclipticseasons:` and a data-driven API; has its own compat modules for Distant Horizons, Sodium and Embeddium. Internals not read in depth |
| Evidence | [VERIFIED: `mc/ss` branch `1.21.1` at `cb33de7`, `season/SeasonHooks.java`, `mixin/MixinBiome.java`, tag files; Modrinth API] | [VERIFIED: `mc/Ecliptic-Seasons` branch `neoforge-1.21.x` at `2e1f093`, `LICENSE`, `compat/` listing; Modrinth API] |

What Tethys must expose: nothing new, as long as biomes are ordinary registry biomes. Both mods key on the biome holder and its tags. Any biome Tethys itself registers later needs the season tags.

The conflict with tall worlds is vanilla's, and seasons amplify it. Temperature is "biome base minus 0.00125 per block above y 80". Serene Seasons adds its offset to that same number, so its winter snow line drops everywhere by a fixed temperature step, which on Tethys is hundreds of blocks of altitude. Tethys's own lapse rate and latitude never enter. [INFERRED from both sources] Options [PROPOSAL]: (1) choose biome keys so the vanilla lapse lands near the intended snow line (cold keys high up, which the `depth`/altitude climate can drive); (2) accept the mismatch and document it; (3) a mixin on `Biome.getHeightAdjustedTemperature` for Tethys levels, which changes behaviour under every mod and should be a last resort. Snow and ice placed at generation come from the vanilla `freeze_top_layer` feature and follow the same number.

---

## 8. LOD rendering

### 8.1 Distant Horizons

| Item | Finding | Evidence |
|---|---|---|
| Current | 3.4.1 for 1.21.1 (2026-12-09), one jar for Fabric and NeoForge. The repository's add-on was built and tested against 3.3.3 | [VERIFIED: Modrinth API] |
| Licence | LGPL-3.0 | [VERIFIED: Modrinth API; `mc/dhcore/LICENSE.LESSER.txt`] |
| API version in source | 7.3.0 on `main` (mod version string 3.4.2-dev); the spike recorded 7.2.0 for 3.3.3 | [VERIFIED: `mc/dhcore/api/.../coreapi/ModInfo.java:46-55`] |
| World-generator override | `IDhApiWorldGenerator`: `generateChunks` (1.0), `generateApiChunks` (2.0), `generateLod` with `IDhApiFullDataSource` (4.0); `getReturnType`; smallest/largest detail level | [VERIFIED: `mc/dhcore/api/.../override/worldGenerator/IDhApiWorldGenerator.java`] |
| Y range of the data format | Height and bottom-Y are 12 bits each, relative to the level's minimum; maximum world Y size 2031 + 4064. A 2544-block level fits | [VERIFIED: `mc/dhcore/core/.../util/FullDataPointUtil.java:50-52,127-137`, `RenderDataPointUtil.java:77`] |
| Water above sea level | A data point is (block state, biome, bottom, top, light). Water is just another span, at any height. The add-on already writes a water span from `waterY` | [VERIFIED: `tethys-mod/src/dh/.../RustLodGenerator.java:294-298`] |
| Internals the add-on uses | Still present on `main`: `SharedApi.tryGetDhServerWorld`, `DhWorldGenerator(IDhServerLevel)`, `FullDataSourceV2.regenerateLeaf` | [VERIFIED: `mc/dhcore/core/...`] |
| Risk | On `main` `regenerateLeaf` is declared `Boolean`. `DhInternals.unavailableReason()` checks only that the field exists (`DhInternals.java:36`). If the type differed in 3.3.3, a jar compiled against 3.3.3 would fail at the assignment on 3.4.x with a linkage error that the guard does not catch | [VERIFIED: `FullDataSourceV2.java:125`]; 3.3.3's type not checked, so the risk is [INFERRED] |
| DH's own fallback | DH's generator plans include `SURFACE_THEN_CHUNKS` and `CHUNKS_ONLY`; the API comment recommends `CHUNKS_ONLY` "for custom worlds where the surface generator would generate incorrect terrain" | [VERIFIED: `mc/dhcore/api/.../EDhApiGeneratorPlan.java`] |

[PROPOSAL] The integration the brief describes, a Tethys provider that samples the cached representation from Rust with no chunk generation, **is what `tethys_dh` already is**, and spike 001 showed it feasible. Remaining work, in order:

1. Re-test on 3.4.1 and fix or drop the internal-field dependency. Check whether API 7.3 offers a public way to request a second pass.
2. Offer coarser detail levels (`getLargestDataDetailLevel` above 0) through `fillLodTile`, which already samples at 2^lod spacing. Spike 001 never exercised this, and it is what makes very long view distances cheap.
3. One source of truth for the column-to-blocks layering (the add-on's is a copy, `RustLodGenerator.java:44`).
4. Flowing-water lips and falling columns are one block wide; LODs can ignore them and draw the water span.
5. Biomes for LODs come from the same sampler as chunks (today the spike sampler, `:262-271`), so far-terrain tint matches near terrain once BIO-02 lands.
6. Threading: `generateLod` runs on DH's pool and calls JNI from several threads; the never-wait reads are the right contract. Dedicated-server and multiplayer behaviour is untested.
7. Without the add-on, tell users to set DH to chunks-only, or far terrain may be wrong.

### 8.2 Voxy

- Fabric only. Modrinth has builds for 1.20.4 and 1.21.6 onwards; **none for 1.21.1 and none for NeoForge**. [VERIFIED: Modrinth API, all versions]
- Licence: "All rights reserved. Do not redistribute." [VERIFIED: `mc/voxy/LICENSE.md`]
- Ingest: from loaded chunks (`VoxelIngestService`) and importers for world files and for DH databases (`WorldImporter`, `DHImporter`). No generator API. [VERIFIED: file names in `mc/voxy/src/main/java/me/cortex/voxy/`; matches `docs/distant-terrain.md`]
- Section ids hold Y in 8 bits of 32-block sections, so the format spans Minecraft's full height. [VERIFIED: `mc/voxy/.../common/world/WorldEngine.java:92-93`]
- Consequence: on NeoForge 1.21.1 Voxy exists only as an unofficial fork, which its licence does not allow anyone to distribute. The private add-on can stay a private convenience. It cannot be a supported product path. Level: **adapter required, unsupported**.

### 8.3 Others

Bobby and Nvidium are Fabric-only [VERIFIED: Modrinth API]. Sodium has a NeoForge 1.21.1 build (0.8.15, Polyform Shield licence); Embeddium's last 1.21.1 build is 1.0.15 (2025-01-24) and declares itself incompatible with two other projects; ModernFix 5.28.0 [VERIFIED: Modrinth API]. How any of them behave with 159 sections per chunk was not measured.

---

## 9. Chunk generation with heavy preparation

| Topic | Finding | Evidence / label |
|---|---|---|
| Threads | Fill and biomes run on `Util.backgroundExecutor()`; the JNI is called from many worker threads at once | [VERIFIED: `TethysChunkGenerator.java:143,178-179`] |
| Blocking | `fillChunk` and `columnAt` wait for a region build with no time-out. Callers include worldgen workers, structure placement, SR's threads | [VERIFIED: `TethysWorld.java:9-12,93-98,122-130`] |
| C2ME | 0.4.0-alpha.0.124 for NeoForge 1.21.1 (LGPL-3.0, alpha). Its README says mod-implemented generators "usually" work but may break on its threading assumptions. Not tested with Tethys. The repository's Phase 2 research already designed the JNI handle for concurrent callers | [VERIFIED: Modrinth API; `mc/C2ME-neoforge/README.md`; `.planning/phases/02-.../02-RESEARCH.md:322,491`] |
| "Preparing" UI | Engine open happens inside level creation with the loading screen up; a progress overlay shows stage and percent | [VERIFIED: `Tethys.java:131-157`, `TethysClient.java:48-66`] |
| Dedicated server | Same events; no screen; progress goes to the log. Whether the server watchdog tolerates a multi-minute open is not recorded | [INFERRED]; open question |
| Spawn | Engine-chosen, vanilla search cancelled. Correct while the router is zero, because vanilla's search reads the router | [VERIFIED: `Tethys.java:230-239`; `mcsrc/.../MinecraftServer.java:438`] |
| `/locate structure` | Vanilla scans outward and, for many structures, evaluates the generation point, which calls `getBaseHeight` far from players. On Tethys each such call can wait for a region build, on the server thread | [INFERRED from `Structure.java:114-152` and `TethysWorld.columnAt`]; not run |
| `/locate biome` | Reads the router's sampler, so today it searches a constant climate | [VERIFIED: 3.2]; repository notes the same (`TethysChunkGenerator.java:136-139`) |
| Chunky | 1.4.23 for NeoForge 1.21.1 (GPL-3.0). It requests chunks far from players; the background builder is steered only by player positions (`setFoci`), and the builder can pause for disk space. Expect pre-generation to be paced by region builds; a paused builder would stall it | [VERIFIED: Modrinth API; `Tethys.java:199-222`, `TethysWorld.java:43`]; behaviour [INFERRED] |
| SR's own advice | SR recommends Chunky pre-generation for its own cost | [VERIFIED: Modrinth project body] |

---

## 10. Legal

- **Minecraft EULA and usage guidelines.** `minecraft.net` did not answer in this session (two attempts timed out), so nothing here is verified against the current text. [ASSUMPTION] A NeoForge mod that requires the game and ships no Mojang code is within the usual terms. Re-read the EULA and guidelines before any public release or monetisation decision.
- **Reading decompiled Minecraft** for this report used the Mojang-mapped sources that the NeoForge toolchain produces locally. No vanilla code is reproduced here beyond identifiers.
- **Compile-only dependencies on other mods.** The repository's pattern (a local jar passed by Gradle property, never committed, never bundled, a separate optional mod jar) keeps third-party code out of the Tethys jar. [VERIFIED: `build.gradle:154-160,239-244`]. Whether compiling against an All Rights Reserved jar's public classes is permitted depends on that author's terms; for SR the author now *invites* it for the documented API packages and forbids naming any other class. [VERIFIED: docs `getting-started.md`]
- **Distant Horizons (LGPL-3.0) from an All Rights Reserved mod.** [ASSUMPTION, not legal advice] Using the API of a separately installed LGPL library without bundling or modifying it is the case the LGPL is written for. The `tethys_dh` jar should stay separate and should not include DH classes. Its use of DH *internal* classes is a technical risk, not obviously a licence one.
- **Mixins into other mods' classes.** Avoid. Technically fragile everywhere; for SR the author renames non-API classes each release and forbids reading them.
- **SR.** All Rights Reserved; redistribution in modpacks is explicitly allowed by the project page; decompilation is refused by the jar's notice. The repository's spike decompiled it under an owner decision (DEC-P25-29) and kept nothing. For future work, the published docs remove the need.
- **Voxy.** "Do not redistribute." A Tethys-supported fork is not possible.
- **TerraBlender, Biolith, C2ME, Flowing Fluids:** LGPL-3.0. **Lithostitched, RU, Tectonic, FreeTerraForged:** MIT. **TerraFirmaCraft:** EUPL-1.2 (copyleft; read for ideas, do not copy). **Serene Seasons, Biomes O' Plenty, Oh The Biomes We've Gone:** All Rights Reserved; data-driven compatibility (tags, standard registries) needs none of their code.
- **Blocker summary:** none for the recommended architecture. Two dependencies on other people's goodwill: SR's signature for the flow adapter, and nothing at all for Voxy.

---

## 11. Compatibility matrix

Effort: S = days, M = one to three weeks, L = more. Risk is to the vision if the item goes wrong. Evidence: **src** = source read; **api** = Modrinth API; **run** = executed by the repository's spikes; **none** = description only.

| Target | Version (1.21.1 NeoForge) | Licence | Mechanism Tethys relies on | DESIGN level | Effort | Risk | Evidence |
|---|---|---|---|---|---|---|---|
| Vanilla structures, features, spawns | NeoForge 21.1.267 | n/a | Standard steps; router climate; heightmaps | native | M (router, surface pass, beardifier policy) | High | src |
| Lithostitched | 1.8.1 | MIT | Source wrapper, modifiers; NBCG | native | S after router | Medium | src + run (1.8.0, biomes only) |
| Regions Unexplored | 0.6.3 | MIT | Lithostitched replace injectors + surface rule | native | S for biomes; M for surface rules | Medium | src (0.6 branch) + run (0.6.2, biomes only) |
| TerraBlender | 4.1.0.8 | LGPL-3.0 | Mixin on multi-noise; dimension tag | native | S | Medium (no region mod tried) | src + run (init only) |
| Biomes O' Plenty | 21.1.0.14 | ARR | TerraBlender regions | native | S test | Medium | api |
| Oh The Biomes We've Gone | 2.6.4 | ARR | TerraBlender (+3 libs) | native | S test | Medium | api |
| Nature's Spirit | 2.3.2 | custom | Lithostitched | native | S test | Medium | api |
| Biolith-based mods | Biolith 3.0.14 | LGPL-3.0 | Mixin on multi-noise | native | S test | Medium | src |
| Blueprint-based mods | Blueprint 8.2.2 | Abnormals | Source wrapper | native | S test | Medium | src |
| Habitat overrides (own) | n/a | n/a | Tethys override resolver, data-driven | data-driven | M | Medium | proposal |
| Terralith, Tectonic, WWOO, Continents | 2.6.2 / 3.0.28 / 2.6.7 / n/a | various | Own terrain | conflicting | S (detect, warn) | Low | src (Tectonic), api (others) |
| TerraFirmaCraft, FreeTerraForged, Tellus | 4.2.16 / current / 0.8.4 | EUPL / MIT / LGPL | Own generator | conflicting | none | Low | src |
| Streams Reflowing, tags + config | 2.17.5 | ARR | Biome tags; config pack if available | data-driven | S after router | Medium | docs + run (vanilla only) |
| Streams Reflowing, flow adapter | API rev 11, release unverified | ARR, signed jar | `FlowLayers.register` | adapter required | M + author | High (third-party gate) | docs |
| Flowing Fluids | 2.0.3 | LGPL-3.0 | none | conflicting unless mitigated | S (tags, warning) | Medium | api |
| Serene Seasons | 10.1.0.9 | ARR | Biome keys and tags | native | S test | Medium (snow line) | src |
| Ecliptic Seasons | 0.15.6.0.1 | BSD-3 code | Biome keys and tags | native | S test | Medium | src (shallow) |
| Distant Horizons | 3.4.1 | LGPL-3.0 | World-generator override | adapter required (exists) | S-M | Medium (internals) | src + run (3.3.3) |
| Voxy | none | ARR, no redistribution | none official | adapter required, unsupported | n/a | Low | src + api |
| C2ME | 0.4.0-alpha.0.124 | LGPL-3.0 | Thread-safe JNI | native | S test | Medium | api, README |
| Chunky | 1.4.23 | GPL-3.0 | Ordinary chunk requests | native | S test | Medium (pacing) | api |
| Sodium / Embeddium / ModernFix | 0.8.15 / 1.0.15 / 5.28.0 | Polyform Shield / LGPL / LGPL | none | native | S test | Unknown (159 sections) | api |

---

## 12. Proposed version-pinned test matrix

[PROPOSAL] All on Minecraft 1.21.1, NeoForge 21.1.267, dedicated server plus one client, fixed seed, the repository's probe harness extended. Pin by Modrinth version id and SHA-256, as `build.gradle` already does for SR.

| # | Pack | Asserts |
|---|---|---|
| T0 | Tethys alone | Heightmaps equal `getBaseHeight`; structures generate and sit on ground; `/locate structure` and `/locate biome` return within a bound; router sampler at 1,000 points equals chunk biomes; save, reload, regenerate-neighbour determinism |
| T1 | + Lithostitched 1.8.1 (`cZu4cHY3`) + RU 0.6.3 (`M9SMxdTX`) | RU biome share; each RU biome's underlying vanilla key is one of its targets; RU surface blocks present on RU biomes; cave biomes only below ground; features placed |
| T2 | + TerraBlender 4.1.0.8 (`6e8GCrLb`) + Biomes O' Plenty 21.1.0.14 (`BtZKRp69`) + GlitchCore | Region biomes appear; surface rules applied; no vanilla-only stripes at region seams |
| T3 | Biolith 3.0.14 (`EAjbdreT`) with one Biolith biome mod; Blueprint 8.2.2 (`4uSapKaS`) with one Abnormals mod | Biomes appear; no crash at stem initialisation with all three wrappers stacked |
| T4 | Water standalone | Headwater-to-sea walk by script: water surface never rises downstream; no fluid block changes state in a 10-minute idle soak after forced neighbour updates along every step; item and boat displacement along a reach matches the field; lake interior displacement is zero; highland lake ice matches the stated policy |
| T5 | + Streams Reflowing 2.17.5 (`9Phpmmh2`, SHA-256 `bac3ca02...22c4` as pinned in `build.gradle:247`), carving off | No SR channel inside Tethys-owned areas; no second river beside a Tethys river; one current, not two, on Tethys water; spike test 6b |
| T6 | T1 + T5 together | DESIGN's "all three" fixture |
| T7 | + Flowing Fluids 2.0.3 (`GX5DAzda`) | Record what happens to a highland lake over 10 minutes; decide the stance |
| T8 | + Serene Seasons 10.1.0.9 (`pHEgQQUE`) + GlitchCore; then Ecliptic Seasons 0.15.6.0.1 (`JRqz1ooR`) | Snow and ice lines by altitude in summer and winter; no biome identity change; rivers below the intended snow line stay liquid |
| T9 | + Distant Horizons 3.4.1 (`BoqqUsRP`) + `tethys_dh` | Override registers; no linkage error; LOD heights equal chunk heights at 1,000 sampled columns once regions are built; water spans at the right Y; coarser detail levels; dedicated server with a remote client |
| T10 | + C2ME 0.4.0-alpha.0.124 (`VACgDPOc`), + Chunky 1.4.23 (`LuFhm4eU`) | Same chunk hashes as T0 for a fixed area; pre-generation of a fixed radius completes; behaviour when the builder pauses |
| T11 | Conflict detection: Terralith 2.6.2 (`IY93YaEe`), Tectonic 3.0.28 (`n4iyW7aB`) present | A Tethys world is unaffected or the mod warns clearly |

---

## 13. Corrections to DESIGN.md

| § | DESIGN says | Finding |
|---|---|---|
| 2 | "Earlier discussions of 5 m/block and Y=-512..2031 are alternatives, not current facts" | On this branch they are the current facts: `vertical_m_per_block` defaults to 5.0 (`TethysChunkGenerator.java:40`, world preset) and the dimension type is `min_y -512`, `height 2544`, top y 2031. "Height to Y=1024" is the README's sentence, not the datapack's |
| 2 | "Endless ocean containing independently simulated finite continents" | The branch has moved to one finite world baked at creation with background detail regions; saves of the per-continent version are refused (`Tethys.java:178-180`; `docs/distant-terrain.md`) |
| 2 | "one JNI call per chunk" | Two `fillChunk` calls per chunk today (biomes and fill), plus per-column calls from `getBaseHeight` and LOD paths |
| 8.3 | RU: "Verify actual version and registered biome injection path" | Verified: 0.6.3 exists and needs Lithostitched; the project already ran 0.6.2 successfully (BIO-01). Add: RU replaces vanilla biomes in regions; its surface rules need the vanilla surface pass |
| 8.3 | "The adapter selects registry biome keys using configurable rules"; "map habitat classes to biome keys/tags" | Conflicts with DEC-P2-03, which rejected an explicit table in favour of multi-noise. Recommend both, layered (5.1) |
| 8.3 | Missing | The requirement that makes or breaks every biome library: the generator must be an NBCG, the router climate must match chunk biomes, and the surface-rule pass must run |
| 8.3 | "LOD (e.g. Voxy, later others)" | Voxy has no NeoForge build, no 1.21.1 build, no generator API and a no-redistribution licence. DH has all four and the repository already integrates it. Name DH first |
| 8.3 | Seasons "expose seasonal context through supported adapter" | No adapter is needed for either mod; both read biome keys and tags. The real issue is vanilla's fixed altitude lapse (y 80, 0.00125 per block) on a tall world |
| 8.4 | "1.21.1 NeoForge 2.17.4 release" (ref 13) | Current is 2.17.5 (`9Phpmmh2`), which the repository already pins |
| 8.4 | "Inspect supported extension/config interfaces and licensing, contact the maintainer if a data-provider hook is needed" | Now documented publicly: read API open; `FlowLayers.register` and the hooks are signed-only in beta; a partner process exists. The repository's spike 003 already covers 2.17.5 and should be cited |
| 8.4 | "Disable its independent stream/lake carving" | Possible: `generateStreams=false`, `generateLakes=false`. Settings are global and player-overridable, not per dimension |
| 8.4 | "explicit falling-water blocks/cascades with safe block updates" | Add the two concrete vanilla hazards: source creation at step corners, and altitude freezing |
| 12, ref 14 | TerraBlender "optional older biome-provider" | TerraBlender is current for Biomes O' Plenty and Oh The Biomes We've Gone on 1.21.1. It is "older" only for RU |
| 11 | "Repository README identifies all-rights-reserved licensing" | Confirmed in `neoforge.mods.toml`. Note for adapters: SR's and Voxy's terms are stricter than plain ARR |

---

## 14. Open questions

1. **Blocking reads.** What should `getBaseHeight`, the router functions and structure checks return for a column whose region is not built: wait, or answer from the broad pass? Waiting can freeze `/locate` and SR's threads; not waiting can place a structure on terrain that later refines. This decides whether the "never return provisional terrain" rule (DESIGN §8.2) extends to structure starts.
2. **Is Reflowing API revision 11 in SR 2.17.5, or only in an unreleased 3.0?** Check the jar's package list (permitted: the API packages are public by the author's statement) or ask in the issue tracker.
3. **Does the owner want to ask SR's author for partner status?** The spike recorded "nothing was sent". The answer gates Tier 2.
4. **Step-corner source creation and idle stability** (T4). The whole standalone water baseline rests on this one in-game test.
5. **Highland ice policy.** Accept vanilla freezing by biome key and altitude, steer it with biome choice, or override the temperature function on Tethys levels?
6. **Sea level 64.** The noise settings say `sea_level 64`; vanilla's overworld is 63. Which y is the top water block in Tethys, and does any target mod assume 63? (SR reads the generator's value; the spike's fixture used 63.)
7. **Beardifier.** DEC-D01 is still open; it affects every structure mod.
8. **Does DH 3.4's own surface generator read the router?** If so, a truthful router would improve DH without the add-on. Not inspected (that code is in DH's Minecraft-side repository, not the core that was read).
9. **Light and render cost of a 2544-block dimension** under Sodium and DH. No measurement exists.
10. **RU 0.6.3 against the 0.6 branch read here**, and Lithostitched 1.8.1 against the branch read here: confirm no change to the injector kinds RU uses.
11. **Which RU features assume vanilla terrain shape.** Needs a feature-by-feature pass in T1.
12. **EULA and usage guidelines** were unreachable; re-read before release.

---

## Sources

Repository files are cited inline. External, all read 2026-12-10:

- Modrinth API (`api.modrinth.com/v2/project/<slug>` and `/version`) for: regions-unexplored, streams-reflowing, lithostitched, terrablender, distanthorizons, voxy, serene-seasons, ecliptic-seasons, biolith, natures-spirit, biomes-o-plenty, oh-the-biomes-weve-gone, terralith, tectonic, c2me-neoforge, chunky, wwoo, terrafirmacraft, tellus, terrain-diffusion, flowing-fluids, blueprint, sodium, embeddium, modernfix, terra, freeterraforged, continents, river-redux, nvidium, bobby, terrano.
- Source repositories (shallow clones, read only, nothing built or run): `github.com/Apollounknowndev/lithostitched` (`cd5482e`), `github.com/Apollounknowndev/RegionsUnexplored` (`ea78a0f`), `github.com/Glitchfiend/TerraBlender` (branch 1.21.1, `c903443`), `github.com/TerraFirmaCraft/TerraFirmaCraft` (`8dbb10c7`), `github.com/ETcodehome/FreeTerraForged` (`287474f`), `github.com/xandergos/terrain-diffusion-mc` (`23d3f50`), `github.com/Yucareux/Tellus` (`c38a4d2`), `gitlab.com/distant-horizons-team/distant-horizons-core` (`afd9c9e`), `github.com/MCRcortex/voxy` (`1db539c`), `github.com/Glitchfiend/SereneSeasons` (branch 1.21.1, `cb33de7`), `github.com/TeamTeaMC/Ecliptic-Seasons` (branch neoforge-1.21.x, `2e1f093`), `github.com/TerraformersMC/Biolith` (`5efeb29`), `github.com/team-abnormals/blueprint` (`363cf8b`), `github.com/Apollounknowndev/tectonic` (`34241bd`), `github.com/RelativityMC/C2ME-neoforge` (README only), `github.com/nice-john/SR-Public` (`a725da7`, documentation only).
- Minecraft 1.21.1 decompiled, NeoForge-patched sources from the local NeoForm cache; NeoForge 21.1.227 access transformer.
- Not reachable: `minecraft.net` EULA and usage guidelines.
