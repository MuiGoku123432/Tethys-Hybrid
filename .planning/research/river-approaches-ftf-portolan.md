# How FreeTerraForged (upstream and the user's fork) and Portolan build rivers, and what Tethys Phase 3 should take

8 December 2026 · Tethys · Feeds Phase 3 (Tethys-owned drainage, DEC-P25-30). Ideas only: no code from any mod goes into Tethys. Companion to [phase-3-erosion-sources.md](phase-3-erosion-sources.md) and [portolan-approach-notes.md](portolan-approach-notes.md).

**Short version.** Three very different designs.
- **FreeTerraForged (FTF) upstream** does not route water over terrain. It draws straight lines, wobbles them, carves a valley around each line, and sets the water height from a continent-wide staircase field.
- **The user's fork (Rolling Highlands, RH)** replaces that with real drainage: flow routing on the land, stream-power incision, per-node water levels, meanders, lakes, and plan-owned mouth profiles. It is the closest existing analogue to Tethys Phase 3, and its own issue notes record what looked wrong in play.
- **Portolan** routes water over its own eroded terrain, stores a smoothed line with a water height at every vertex, and validates the result.

Tethys should copy the *data model* (a routed network of lines with stored levels, validated), borrow the block-level water-column tricks from FTF, and learn from the fork's recorded failures (too few rivers, one width for all big rivers, steep mouths, flat valley floors).

## How claims are tagged

| Tag | Meaning |
|---|---|
| **[UP]** | Read this session in the local upstream repo `~/repos/mine/JavaApps/FreeTerraForged/` (branch `biomeReplacerCompat`, commit `583a375d`, with uncommitted edits only in the climate files; read only). MIT licence. File names given, not code. |
| **[FK]** | Read this session in source in the user's fork `~/repos/mine/JavaApps/freeTerraForged-Custom/` (branch `feature/rolling-highlands`, working tree as found, which has uncommitted edits in `HighlandDrainage`, `HighlandFlood` and `RollingHighlandsContinent`; read only). |
| **[FKD]** | Read in the fork's own planning notes under `.planning/` (research, implementation log, `issues/rh-rivers-lakes/`). These are the user's observations from probe renders and the server world's BlueMap, not play I saw. |
| **[N]** | Read in the existing Portolan notes (2026-11-25, studied with the user's licence check; not decompiled again). |
| **[U]** | User's notes from class signatures and log strings in the Portolan jars. Pipeline solid, exact maths inferred. Not checked against the jars. |
| **[SR]** | Read in the Spike 003 README or phase-3-erosion-sources.md (SR 2.17.5, studied under DEC-P25-29). Not re-checked here. |
| **[M]** | Read in jar metadata or config files this session. |
| **[J]** | My judgement. |

Words used: **polyline** (a river as a chain of points joined by straight pieces); **vertex** (one point of that chain); **receiver** (the one neighbour a cell drains into); **discharge** (volume of water per second, here the sum of upstream rainfall); **drainage area** (land area draining past a point; the fork uses this instead of discharge); **priority-flood** (a standard way to fill pits in a height grid so every cell can drain); **confluence** (two rivers joining); **knickpoint** (a sudden steepening in a river's profile, which becomes a waterfall); **thalweg** (the lowest line along a valley floor); **water surface level** (the Y the top of the water sits at, different from the bed Y); **grid-level** (decided on the 4.8 km, 3.2 km and 400 m grids with floating-point values); **block-level** (needs whole-block Y values, per-column decisions or fluid blocks).

## 1. FreeTerraForged upstream (`FreeTerraForged/`, [UP])

Note: this local checkout predates the "bridged continents" changes in the public repo's newest commits. The river design below is the same family either way. [UP] [J]

### Where rivers are decided
- **Per continent cell, on demand, cached.** A river map for one continent cell is built the first time a column in that cell asks for it, and kept in an expiring cache. [UP: `rivermap/RiverCache.java`, `Rivermap.java`]
- **Deterministic from the seed and the cell id**; one random generator seeded by cell id plus seed offset makes every choice. [UP: `river/BaseRiverGenerator.generateRivers`]
- **Not pre-baked, and no cross-cell rivers.** Each cell's map is independent. [UP]

### How the network is built: lines, not flow
- **Roots.** For each of `riverCount` rivers (7 in the user's preset), pick a random angle from the continent centre and shoot a ray to the coast. The river runs from a start point 5%–50% of the way out (never closer than 400 blocks) to the coast point. [UP: `continent/simple/SimpleRiverGenerator.generateRoots`; count from [M] preset]
- **The network ignores terrain height.** The only terrain test is "is this point land?". A river is a straight chord of the continent, not a path downhill. [UP] [J]
- **Forks.** Up to two levels, placed 25%–90% along the parent, each 0.44 × the parent's length, leaving at about 27°–41°, alternating sides; dropped if shorter than 300 blocks, if the far end is in the sea, or if within 250 blocks of another river. [UP: `generateForks`, `River.FORK_ANGLE`]
- **Wobble.** A lateral offset from simplex noise (125–175 blocks, wavelength about 1,000–2,000 blocks) that fades to zero near both ends, plus a small sine wiggle, then a second small domain warp. [UP: `RiverWarp`, `GenWarp`]
- **No stream order, basin or discharge.** A fork's size is its parent's size at the fork point, scaled by 0.75. [UP: `createForkConfig`]

### How a line becomes terrain (four zones across the channel)

| Zone | What it does [UP: `UpliftRiverCarver.carve`] |
|---|---|
| Bed (zone 1) | Carves below the water surface. Width grows from the source to full width over the `fade` fraction (0.70 for main rivers in the user's preset), then noise varies it (±35%, left/right asymmetry ±40%, slow "pinch" noise). |
| Banks (zone 2) | Smoothstep ramp from water level up to the valley-floor height. |
| Valley floor (zone 3) | Flat at water level + (`maxBankHeight` − `minBankHeight`), with small terrace and gully bumpiness. |
| Fadeout (zone 4) | Blends the original terrain down to the valley floor, widening where terrain is much higher than water; gully noise on the walls. |

- **Bed depth.** A shallow noisy floor (about 2.0–2.6 blocks) plus a term growing with distance along the river and local "flatness", deep pockets when flat, hard minimum 2 blocks. [UP: `carveZone1Riverbed`]
- **Lakes are not separate objects.** On some "plateau steps" a hash decides, with `lakes.chance`, to widen the river by a multiplier (size 150–500 → scale 1.5–5.0 × flatness × a distance window) with a noisy shoreline and deeper bed. No basin fill, spill point or outlet. [UP: `getLakeMultiplier`, `lake/LakeConfig`]
- **Wetlands:** capsules along part of a river, 50–500 blocks wide (chance 0.20 in the user's preset); noisy mound-and-pool pattern, bed 3.5 blocks under water. [UP: `wetland/Wetland.java`]

### Water surface, steps and slope (the key point for "3D rivers")
- **The water surface is not stored on the river.** The continent has a smooth "water table" field (a Voronoi-based gradient from inland to coast); a fixed 15-step curve with short ramps turns it into flat terraces. Water Y = sea level + curve(field) × continent scale × 0.5. [UP: `rivermap/ContinentalHydrology.java`, `UpliftRiverCarver`]
- **Consequences** [UP] [J]:
  - Water is flat across wide areas, then drops where the field crosses a ramp, not where terrain is steep.
  - A bend can cross the same step twice, so water can climb back up (already noted in phase-3-erosion-sources.md).
  - Confluences meet at the same level for free, because two rivers at one place share one field value.
  - Water level has no relation to the channel's own bed or the terrain it was cut from.
- **Placing blocks.** [UP: `mixin/MixinSurfaceSystem.freeterraforged$placeRiverWater`]
  - Each water column fills with still water from the bed up to its water Y.
  - If a neighbour's water is lower, the top block becomes level-1 flowing water (a one-block step).
  - For a drop of two or more blocks, the column floor is averaged with the lower neighbour and a flowing-water column fills the gap above stone.
  - In cold biomes a one-block step becomes ice.
  - Land columns beside water that are lower than the water get a stone pillar up to it (a "gasket", so water never has an open side).
- **Currents.** Per column: direction = line direction plus an inward pull of up to 0.35 near banks, damped in lakes; magnitude falls toward the banks. Packed into 8 bits (5 direction, 3 strength; 0 = still). The user's preset has `flowParticles`, `boatFlowDynamics`, `navigableWaterfalls` on. [UP: `UpliftRiverCarver.storeFlowDirection`, `ChunkFlowField`; flags from [M] preset]

### Mouths, biomes, settings, performance
- **Mouths.** A root ends at the coast ray's end point and runs into the sea. I found no estuary, delta or mouth-widening code in the river classes. [UP: absence in `rivermap/*`; not proof of absence elsewhere]
- **Biome link.** The carver marks cells with a terrain type (river, lake, wetland) and a zone (bed, banks, floor, fadeout). How biomes are then picked from terrain type was not traced. [UP]
- **Settings** under `rivers` [UP: `data/worldgen/preset/settings/RiverSettings.java`; values [M] from the only preset file, `Test-America.json`]: `seedOffset`, `riverCount` (7); for `mainRivers` / `branchRivers`: `bedDepth` (7 / 4), `bedWidth` (11 / 5), `bankWidth` (40 / 22), `minBankHeight`–`maxBankHeight` (2–7 / 1–4), `fade` (0.70 / 0.90); `lakes`: `chance` (0.33), start window 0–1, `depth` 10, size 150–500; `wetlands`: chance 0.20, size 50–500; `flow` flags.
- **Performance.** Every column tests the river bounding boxes of its continent cell, then does the four-zone maths only inside a pre-computed radius. The cost per column scales with carve radius, not river count. No timings were found. [UP] [J]

## 2. The user's fork: Rolling Highlands (`freeTerraForged-Custom/`, [FK] and [FKD])

RH is an experimental continent type in the fork. It keeps FTF's land, biomes, erosion filter, surface-water mixin and flow field, and replaces the river network and water levels. Its `rivermap/*` files match upstream except the cache classes, `BaseRiverGenerator`, `Rivermap` and `Wetland`, plus a new `RiverWater.java` (see below). [FK: file diff against the upstream checkout]

### Where rivers are decided
- **Per continent "owner", on demand, cached.** A drainage plan is built once per owner (a lattice identity with a conservative bounding box) as a pure function of seed, preset, coast and land. It never calls final terrain or chunk caches, so there is no re-entry. [FK: `highlands/HighlandDrainage.java` header; `HighlandPlanIndex`] [FKD: `research/rolling-highlands/ALGORITHMS.md` §4]
- **Grid.** A 128-block lattice for continents up to scale 5000 (a 131,072-node budget; larger continents coarsen the step), plus 262,144 refined channel samples. [FK: `MAX_GRID_NODES`, `MAX_REFINED_NODES`]
- **Cost.** About 8.7 s plan build time on the user's continent; cold owner readiness 6.35 s median and 17.7 s at the 95th percentile (includes the extra drowned-coast plan); peak heap about 552 MiB for a cold owner. [FKD: `features/rolling-highlands/IMPLEMENTATION.md`, model 9 table] Upstream FTF's own cost is much lower, since it does no routing. [J]

### How the network is built: flow-routed
- **Priority-flood to the coast**, with every lattice node routed at a **jittered position** (±0.24 of a step) so flow is not locked to eight directions. [FK: `NODE_JITTER`]
- **Flat friction.** On flats every receiver has zero drop, and shortest paths radiate as parallel channels meeting only at the outlet. A smooth noise (wavelength 1,400 blocks) raises path cost so flat drainage coalesces into branching trunks about one wavelength apart. [FK: `FLAT_FRICTION`, doc comment]
- **Stream capture** of near-parallel channels, then **stream-power incision**: land lowered to `receiver height + run × K × A^-0.45` (Flint's law, slope bounds 0.0005 to 0.6). [FK: `KS`, `THETA`, `SLOPE_MIN/MAX`; FKD: IMPLEMENTATION.md "How it works" 2]
- **Thalweg refinement.** Valley-axis samples search ±48 blocks across their link for the lowest unincised ground and move toward it, so channels between coarse nodes run in the valley instead of across its sides. [FK: `THALWEG_*`]
- **Hierarchy by drainage area** as fractions of upland-spacing²: creek heads 0.065, established river 0.36, structural (capture and lake placement) 0.043. The "River Count" setting only selects which links are drawn; the physical valley network and lakes never move with it. [FK: `CREEK_AREA`, `RIVER_AREA`, `STRUCTURAL_AREA`, `VALLEY_AREA`; FKD: IMPLEMENTATION.md item 10]

### Width, depth, meanders, confluences
- **Width law:** half-width 16 × (A / spacing²)^0.35 clamped to 4–12 blocks; creeks widen by a power law from 1.4 blocks at the head; heads taper over 160 blocks to 0.85 of width. [FK: `riverHalfWidth`, `halfWidth`, `HEAD_TAPER`]
- **Meanders.** The drainage line is a "valley axis"; the channel winds around it as a Kinoshita sine-generated meander (wavelength 10–14 channel widths), amplitude falling on steep or confined reaches, tapering to zero at mouths, lakes and large junctions, capped so loops never reach another channel. Some loops are cut off at the neck as oxbow lakes. [FK: `highlands/HighlandMeanders.java` header; FKD: IMPLEMENTATION.md item 4]
- **Confluences.** Tributary mouths are rebuilt to meet the parent at junction angles of 35°–90° without crossing; a rounded apex, scour pool and submerged bar; the plan index shares junction nodes between reaches so values stay continuous across a junction. [FKD: IMPLEMENTATION.md item 4; FK: `HighlandPlanIndex` header]

### Water surface: stored per node, never rising
- Water levels are **monotone downstream** and capped at a steepest gradient of 0.2 between refined samples ("rapids", keeps adjacent wet cells within one block); planned water at a coast crossing is at most 0.3 blocks above sea. [FK: `MAX_WATER_SLOPE`, `MOUTH_WATER`] Each cell stores its own water level, and the surface mixin reads it through a single contract, `RiverWater.level(cell)`, instead of the staircase field. [FK: `cell/rivermap/RiverWater.java`; `mixin/MixinSurfaceSystem`]
- Block placement is the same recipe as upstream (flowing top for a step, falling column for a bigger drop, gasket, ice), now fed per-cell levels. [FK: `MixinSurfaceSystem` uses `RiverWater.isWater/level`]
- **Currents.** Speed = 0.45 + 6 × local slope, clamped to 0.3–1, reduced toward the banks by (1 − 0.5 × across²); direction along the channel, blended at junctions; same 8-bit packing. [FK: `RollingHighlandsContinent` `FLOW_BASE`, `FLOW_SLOPE`, `FLOW_MIN`]

### Cross-section
Valleys come from the same land: "valleys are where the drainage on this same land says" (rendered surface = land minus smoothed incision). The channel then uses FTF's four-zone profile, driven by the plan's water level and drainage area; bed and banks follow the channel, floor and fadeout follow the valley axis, with the floor widened to hold the meander belt. [FKD: IMPLEMENTATION.md items 3 and 5]

### Lakes
- **Depression lakes** (left after incision) kept if at least 4 blocks deep and at most 600 nodes (and 3+ nodes, since single pits read as square ponds); kept or breached by the FTF lake chance. [FK: `LAKE_MIN_DEPTH`, `MAX_LAKE_NODES`, `MIN_DEPRESSION_LAKE_NODES`]
- **Dam lakes** at deterministic sites on low-gradient (≤ 0.015) large channels, at least 1,000 blocks apart, only when the flooded region stays inside the dam's own basin, within a reach of 2,800 blocks, mean depth at least max(5, 0.45 × dam height). **Tarns** (off-network): at least 8 deep, 2,000 apart. [FK: `LAKE_*`, `TARN_*`]
- **Final bodies resolved at block resolution** against detailed terrain and river constraints: each body has one water level and connected block membership; bank sealing is bounded. [FK: `highlands/HighlandBasins.java` header]

### Mouths
Every plan root that is land at block resolution is extended to the first sea point; each sea-reaching channel gets one **plan-owned mouth profile** (stations carrying bed, water and half-width from the coast crossing out about 128 blocks into the sea), and both the land branch and the sea branch read it through one evaluator so they share one bed. Sill census on 146 channels: 86 failing before the fix, 3 after; 145 of 146 profiles feasible. Estuaries and deltas are **not built**. [FK: `highlands/HighlandMouths.java` header; FKD: IMPLEMENTATION.md item 10, `issues/rh-rivers-lakes/11-estuaries.md`, `12-deltas.md`]

### What the user recorded about how it looks (probe renders and server BlueMap, not my play)
[FKD: `issues/rh-rivers-lakes/README.md` and issues 01–12, 2026-11-09]
- **Good:** no perched or dry lakes after the raised-lake fix; mouth profiles feasible on 145 of 146 channels; meanders and oxbows removed earlier right-angle shapes.
- **Too few rivers (issue 04):** only 0.6%–1.7% of land is river or lake; median distance to a river 1.6–2.9 km; 36%–67% of land more than 2 km from a river. SR streams fill the gap but "run as straight, parallel, comb-like lines into the trunk river" and do not follow RH's valleys. [FKD]
- **One width for all big rivers (issue 05):** 80%–87% of river length sits at the 24-block cap; uncapped widths would be about 34–63. [FKD] (From the clamp in [FK].)
- **Steep mouths (issue 06):** drop of 8–30 blocks per km in the last kilometre (1%–3% slope) before the sea; no coastal lowland or widening. [FKD]
- **Flat featureless valley floors (issue 07):** about 1 km wide, almost flat, a constant-width ribbon down the middle. [FKD]
- **Square shelves beside banks and sharp channel kinks (issue 08):** seen in a probe only, not confirmed in game. [FKD]
- **Stranded mouths (issue 01)** from the drowned-coast layer; fixed in phase 11 by extending roots to the sea. [FKD]
- **Few lakes (issue 10):** five lakes, 0.15% of land; two with no recorded outlet. [FKD]
- **Deltas are hard (issue 12):** they build land into the sea (breaking the rule that land stays above sea level), need channels that split (RH drainage is a tree), and need ownership rules for cells that are part river, sea and wetland. [FKD]

### Differences between the fork and upstream, in one line each
Upstream: straight lines, staircase water, no routing, no lake basins, no outlet logic. Fork: routed drainage, incision, stored per-node water level that never rises, meanders and oxbows, junction angles, resolved lakes with levels and outlets, plan-owned mouth profiles. [UP] [FK] [J]

## 3. Portolan

### Where rivers are decided
- **Pre-baked for the whole finite world at creation.** Drainage runs over the entire world during pregeneration and produces one connected network; chunks only read it. [N] [U]
- **Stages.** continents → uplift → erosion (fluvial: flow accumulation, rock hardness, a thermal slope-collapse pass) → climate → "carving valleys" → hydrology → biomes → trees → structures. **Valleys exist before any river is drawn.** [U] (The older notes list the same order with refine passes and a final river-validity check. [N])

### How the network is built: flow-routed
- **Routing.** Fill depressions (priority-flood), give every cell a single receiver, accumulate climate rainfall downstream into a discharge. The result is a drainage tree; the code throws on a cycle. Wet regions make bigger rivers. [U] [N]
- **Routed on the real block sampler's surface**, so rivers follow actual ground, with lakes folded in. The flow threshold is lower in cold climates. [N]
- **Rivers and streams** are the cells above a discharge threshold, traced into polylines and smoothed. "Great rivers" are forced from the snow line to the sea. Streams are the low-discharge headwaters of the same network, and each line records its source kind. [U]
- **Lakes** form in filled basins, get an outlet, and have their beds deepened afterwards; a lake a river has cut underneath is drained. A filled depression is kept only if deep and big enough, and re-carved as a bowl by distance to shore. [U] [N]

### How a channel becomes blocks
- **Per-vertex record:** position, half-width, water height, curvature, discharge. Chunk generation finds the nearest line and carves bed, banks and floodplain to match. [U]
- **Width and depth** come from discharge, with a floodplain. [U] Width ∝ √flow plus a term for distance downstream; depth ≈ 1.1 + 0.33 × half-width, capped at 7. [N]
- **Water level:** stored per vertex; never rises downstream; always below both banks. Steepest allowed gradient scales with 1/width², so wide rivers run flat. Levels are quantised into one-block pool-and-step surfaces. [N]
- **Meanders** swing the line through the floodplain on flat ground. **Knickpoints** become waterfalls and cascades. [U]
- **Confluences** are levelled: a tributary meets the main river at the same water height. First try lowering the higher river, undo if a lake would breach. [U] [N]
- **Mouths:** pinned to the lake or sea surface, with estuaries widened; the last stretch widens and a fan-shaped scour trench continues into the water; nothing is deposited. No deltas. [U] [N]
- **Headwaters:** every true source gets a spring; confluences and lake outlets do not. Source channels start narrow (half-width about 0.8) and reach full width over 72 blocks; gravel strips for cold or elevated heads; a short slot under an overhang when the head has dry ground above; lowland heads become seeps (27–36-block wet arms ending in pools). Lowland springs and seeps with small wetlands are added separately. [N] [U]
- **Validation pass:** checks for water running uphill, discharge lost downstream, detached tributaries, dry gaps and mouths on dry land; logs pass or the faults kept. [U]

### Water surface in game (the Tweaks mod)
- Mode `pools`: level pools with a short run-out before each step (the user's setting). Mode `smooth`: one continuous ramp. Currents push downstream even on flat reaches. A continuous sloped surface is drawn over the vanilla water blocks. Freezing of river tops is off in the user's config. [U]
- The far-view mod (Horizons) also draws "sloped rivers with currents" from the baked map. [N]
- Fluids are placed already settled: still sources in pools, falling columns at cascades; leaks are prevented at planning time. [N]

### Coasts, biomes, performance, play
- A river-corridor layer is saved in the world map with the river vector network (height, water level, biome, temperature, moisture, roughness, slope, coast distance, rivers). Warm wetlands reach the coast as mangrove. [N]
- The whole world is baked once into a tiled compressed file; chunk generation is then a lookup. Terrain is simulated on coarse grids (8 then 6 blocks). No timings in the notes. [N] [J]
- No play notes about Portolan rivers exist in the repo. Its own gaps, from the notes: no deltas, fjords or drowned valleys, sinkholes or losing streams, or real water table. [N]
- Licence: All Rights Reserved. The jar metadata describe `portolan_continents` as "Generates a continent-scale Overworld with erosion, climate, rivers, biomes, and settlements", and `portolan_tweaks` as "Configurable water behavior, river currents, player portal routes, and bounded underground strongholds". [M]

## 4. Streams Reflowing (compatibility target only)

SR 2.17.5, from the spike [SR]:
- Splits the world into 768-block cells and plans each cell's streams on demand (0.4–0.9 s per cold cell).
- Streams ran as parallel meandering lines ending at the coast, only within about one watershed of an outlet, and did **not** follow carved valleys.
- Beds never rose downstream; placed water matched the plan within one block on vanilla terrain.
- A per-column plan gives channel flag, bed Y, water Y and flow direction.
- The credited paper joins a tributary to a lower reachable node and fits its profile to the receiving node's height.
- SR reads block-Y heights and biome tags, so Tethys's job is to tag its rivers and lakes as outlets and let SR keep out (spike outlook items 1–6).
- The fork's issue 04 independently saw SR's comb-like streams beside RH rivers in the real server world. [FKD]

## 5. Side by side

| Question | FTF upstream | FTF fork (RH) | Portolan | Streams Reflowing |
|---|---|---|---|---|
| Decided where | Per continent cell, on demand [UP] | Per continent owner, on demand, pure function of land [FK] | Whole finite world, baked [N][U] | Per 768-block cell, on demand [SR] |
| Network | Random chords to the coast, wobbled, fixed-angle forks [UP] | Priority-flood on jittered nodes, flat friction, stream capture, incision [FK] | Priority-flood, one receiver, rainfall-weighted discharge, tree [U][N] | Own planner; ignored carved valleys [SR] |
| Valley vs river order | Valley carved around an arbitrary line [UP] | Valleys from the same drainage on the same land [FKD] | Valleys carved first [U] | Not tied to valleys [SR] |
| Width and depth | Fixed ranges per class, grown along river, noise [UP] | Half-width 16(A/s²)^0.35, clamp 4–12; creeks power law [FK] | From discharge; depth 1.1 + 0.33 × half-width, cap 7 [N] | Config widths [SR] |
| Banks and floodplain | Four zones, flat floor [UP] | Same four zones, floor widened for meander belt [FKD] | Floodplain, meanders [U] | Not exposed [SR] |
| Water surface Y | Function of position (staircase field) [UP] | Stored per node, monotone, slope ≤ 0.2 [FK] | Per vertex, non-rising, below banks [N] | Per column [SR] |
| Steps and slope | Terraces; flowing top or falling column [UP] | Same placement fed per-cell levels; rapids [FK] | Gradient ∝ 1/width²; quantised pool-and-step; pools or smooth [N][U] | Not studied |
| Waterfalls | Where field has a ramp [UP] | Where the profile steepens [J] | Knickpoints [U] | Not studied |
| Confluences | Free from shared field [UP][J] | Angles 35°–90°, shared junction nodes, rounded apex [FKD] | Levelled; lower the higher river [N][U] | Fitted to receiver height (paper) [SR] |
| Lakes | Wide river reaches, no outlet [UP] | Depression, dam and tarn lakes, resolved single-level bodies [FK] | Filled basins with outlets, bowl bed [U][N] | Mostly still [SR] |
| Mouths | Run into sea; no estuary [UP] | One plan-owned mouth profile, shared land/sea evaluator; no estuary or delta [FK] | Pinned to sea; estuary flare; no delta [N][U] | Ends in outlet biome [SR] |
| Headwaters | Line start at 5–50% of ray [UP] | Creek heads by drainage area, 160-block taper [FK] | Springs, seeps, narrow start [N] | — |
| Validation | None found [UP] | Sill census, feasibility counts, gates [FKD] | Uphill, lost discharge, detached, dry gap, mouth on land [U] | Bed never rose (our test) [SR] |
| Currents | 8 bits from line direction [UP] | Speed from slope and across-channel [FK] | Downstream even on flats [U] | SR's own [SR] |
| Settings players see | Counts, widths, depths, lakes, flow flags [UP][M] | Same plus River Count, Meanders [FKD] | Not studied | Many keys [SR] |
| Cost | Cheap [J] | Cold owner 6–18 s, ~550 MiB [FKD] | One bake [N] | 0.4–0.9 s per cold plate [SR] |
| Seen in play | No notes; code reading only [J] | Recorded issues above [FKD] | No notes [N] | Comb-like streams [FKD][SR] |

## 6. What Tethys should take for Phase 3

Tethys facts (as given): finite world baked at creation; 4.8 km history cells; 3.2 km preview; 400 m region cells; `block_height` is the single block seam. Each item is flagged **G** (grid-level routing and data) or **B** (needs block-level water surfaces or per-column decisions).

1. **Route the network; never draw it. [G]** Priority-flood, one receiver per cell, rainfall-weighted discharge. Reject upstream FTF's terrain-blind chords. [UP] [U] [J]
2. **Take the fork's routing fixes. [G]** Jitter node positions so flow is not locked to the grid axes; add a flat-friction cost so flat basins coalesce into trunks instead of a radial starburst; capture near-parallel channels; refine toward the thalweg so channels sit in the valley between coarse nodes. These solve problems Tethys will meet at 4.8 km and 400 m. [FK] [J]
3. **Store the river as a polyline with a record per vertex. [G → B]** Position, half-width, bed Y, water Y, discharge, source kind. The block seam asks "nearest line and its values here", which is block-level, but the data is grid-level. Water Y is a property of the line, not a field over space (fork and Portolan agree). [FK] [N] [U] [J]
4. **Water-level rules at build time. [G]** Never rise downstream; stay below both banks; bounded steepest gradient (the fork uses 0.2 between refined samples, Portolan scales it by 1/width²); pin mouths to sea or lake level; level confluences. Keep bed, water surface and a lake's spill level as three separate numbers. [FK] [N] [U] [J]
5. **Build the validation pass early. [G]** Portolan's list: water uphill, discharge lost downstream, detached tributary, dry gap, mouth on land; add the fork's sill census (fraction of channels whose profile is feasible) and an outlet-and-discharge check from either side of a 400 m region edge. [U] [FKD] [J]
6. **Quantise to whole-block steps with run-outs. [B]** Pool-and-step surfaces only make sense in integer Y; do the quantisation where `block_height` is applied, not on the 400 m grid. Offer pools and smooth modes and choose the default after viewing both. [U] [J]
7. **Take the block recipes for the water body. [B]** Flowing top block for a one-block step, falling column for bigger drops, a bank gasket so no water has an open lower neighbour, ice by biome. Put these in the block seam and Phase 5 leak checks. [UP] [FK]
8. **Cross-section. [B]** Use the four-zone shape (bed, banks, floor, fadeout) but let erosion supply the valley, so the carve only needs bed, banks and a flat floor strip; keep a 2-block minimum depth and noisy shallow floor. Widen the floor to hold the meander belt. [UP] [FK] [J]
9. **Fix the fork's width mistake from the start. [G]** The fork's clamp puts 80%–87% of river length at one width. Use a width law from discharge with a range wide enough for trunks to read as trunks, and compare against the hydraulic-geometry references in phase-3-erosion-sources.md. [FKD] [N] [J]
10. **Lakes as real basins. [G for level, B for shoreline]** One flat water Y, a spill saddle and an outlet; keep or breach by depth and size; drain a lake a river has cut under. Do not widen a river and call it a lake. Provide enough lakes: the fork found five lakes (0.15% of land). [U] [N] [FK] [FKD]
11. **Mouths from one shared evaluator. [G for width, B for the scour]** One plan-owned mouth profile that the land and sea sides both read, so the bed matches at the shoreline; extend any root that ends on land to the sea; flatten the lowest reach so mouths are not steep (the fork recorded 1%–3% slopes at mouths); estuary widening on top. Neither mod makes deltas. [FK] [FKD] [N] [J]
12. **Headwaters and springs. [B]** Narrow start (half-width about 0.8–1.4 blocks) tapering to full width over about 72–160 blocks, a source marker, seeps in lowland wetlands. [N] [FK] [J]
13. **Per-column currents. [B]** Direction from the line, speed from slope and across-channel position, non-zero on flat reaches, damped in lakes; 8 bits per column is enough. [UP] [FK] [U]
14. **Textured valley floors. [B]** The fork's issue 07 asks for paleochannels, levees and terrace steps on wide flat floors. Plan the extra detail on top of the floodplain rather than a flat ribbon. [FKD] [J]
15. **Tag rivers and lakes for biomes and for SR. [G]** Write a river-corridor mask and lake IDs into the map so Phase 4 can choose biomes and tag outlets (spike outlook items 1–2). [SR] [J]
16. **Because the world is baked whole, avoid boundary tricks. [G]** Upstream FTF rejects forks that cross cell borders; SR plans per plate; the fork needs a bounding box and a plan0 for the drowned coast. Tethys should build the network once over the whole world and hand 400 m regions a halo of neighbouring line pieces. [UP] [SR] [FKD] [J]

### What not to take
- Upstream FTF's water-table staircase as the water Y rule: terraces unrelated to the real channel, and a bend can climb a step. [UP] [J]
- Straight chords and fixed-angle forks. [UP] [J]
- SR-style per-cell planning for Tethys's own network. [SR] [J]
- Any code or exact constants from Portolan or SR. The numbers quoted here show scale only; Tethys should fit its own to field data. The fork's constants are the user's own tuning for FTF's block scale, not a physical calibration for Tethys's roughly 5 m per block. [J]

## 7. Gaps and checks still open

1. **No play notes** for upstream FTF or Portolan rivers. The fork's issue notes are the only recorded observations; a short in-game look would turn the good/bad lists from reading into observation. [J]
2. **How FTF turns terrain type into a biome** was not traced; it matters for the river biome tags Phase 4 needs. [UP: not read]
3. **The fork's interval-based profile solver** (two passes over the drainage tree, exact feasibility, checked on 1,000 small fixtures) is in its design document; I did not verify the shipped code matches it. It is worth reading in full before Phase 3 planning. [FKD: `research/rolling-highlands/ALGORITHMS.md` §6]
4. **Portolan's exact gradient law, pool lengths and run-out distance** are in the notes or inferred ([U]); Phase 3 should derive its own and test it against the validation pass. [U] [J]
5. **Whether a quantised step reads well at about 5 m per block** needs the viewer and the Phase 5 walk; the grid-level work can proceed without it. [J]
