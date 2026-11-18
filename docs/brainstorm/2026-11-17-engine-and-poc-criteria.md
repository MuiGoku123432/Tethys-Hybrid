# Engine language and POC success criteria — 2026-11-17

Follows `2026-11-17-origin.md`. Nothing here is decided unless marked **decided**.
The user is drafting a mission plan with Codex; this note feeds into it.

## Engine: Rust core, Java mod (direction the user favours)

User's reasons: wants to learn Rust (has used it some), expects speed and memory gains.

Proposal (not yet agreed):
- **Rust engine**: library plus CLI. Input `(seed, k)`; output the per-continent map files.
- **Viewer**: standalone (likely Rust + egui), reads the same files, no Minecraft needed.
  Plays the role of FTF's picture probes.
- **Java mod**: thin. Calls the engine once per continent and reads the files at chunk time.
- The **file format is the boundary**. It keeps the viewer and the mod in step, and the
  engine language can be swapped without touching either.

Prior art: Sable (github.com/ryanhcode/sable), Rapier physics in Rust.
- JNI via the `jni` crate. A `long` scene handle plus primitive arrays.
- Cross-builds 6 targets ({mac, linux, windows} x {x86_64, aarch64}) with Docker plus
  `cargo zigbuild` / `cargo xwin`, on a pinned toolchain.
- Ships one LZ4 zip in the jar. Extracts the matching binary to `.minecraft/.sable/natives/`
  and loads it with `System.load`.
- Known weakness: a Rust panic crashes the JVM. Use `catch_unwind` at the boundary.

**Decided:** package the Rust natives the way Sable does: same 6 targets, Docker cross-builds
on a pinned toolchain, one compressed archive inside the jar, extracted and loaded at startup.

Tethys calls into Rust once per continent, not every tick, so the binding cost doesn't
matter. Target is the F&F Terra pack (1.21.1 / NeoForge / Java 21), where FFM is not final.
So use **JNI, as Sable does**. FFM only becomes an option on 26.1+ (Java 25).

Speed note: 8k = ~1M cells, 16k = ~4M cells at 8 blocks/cell. Algorithm choice
(priority-flood, FastScape-style implicit erosion) and parallelism matter more than language.

## Why FTF failed (user's words, paraphrased)

"A fundamental fight" between the terrain the user wanted and what the mod produced:
inconsistencies and weirdness the architecture couldn't fix.
- Specific failures: coastlines, bays, archipelagos, rivers, fjords, deltas, estuaries, lakes.
- Also: biome placement, the range of geography types, scale, and the overall feel.

## What "the POC works" means (draft)

1. **It looks like what was meant.** Coasts, rivers, lakes, ranges and biomes read as real.
2. **Weirdness can be traced.** Each stage's output is saved. The viewer can:
   - step through the stages
   - click a cell to see its values at every stage
   - follow water downhill from any cell
3. **Weirdness can be fixed.** Change one stage's parameters, rerun from that stage, and
   compare before/after. If fixes have to be special-case patches, the POC has failed.
4. **Counted checks**:
   - 0 leaking rivers
   - every river ends at the sea or a lake (terminal salt lakes/playas in closed basins count)
   - same `(seed, k)` gives byte-identical files in any visit order
   - time and peak memory at 4k / 8k / 16k
5. **Pregen speed** (once chunk gen exists): time a fixed area with Chunky.
   - Compare Tethys against vanilla and FTF at the same settings.
   - Report land chunks and ocean chunks separately.
   - Report the one-off continent simulation time separately.
6. **Feel** can't be judged on a map. Some in-world walking is needed eventually.

## Land–water features: how each could arise (proposal)

| Feature | Process | Engine needs |
|---|---|---|
| Rias, estuaries, drowned archipelagos | valleys/hills drowned by sea-level rise | erode at low sea level, then raise it |
| Fjords | glacial U-valleys, then drowned | cold-climate carving pass |
| Bays/headlands | differential erosion | rock hardness into coastal erosion |
| Deltas | sediment deposited at the mouth | erosion that carries and deposits sediment |
| Lakes | basin filled to its lowest outlet | fill pass that records the outlet height |
| Volcanic archipelagos | built up, then worn down | open-ocean island path |

Risk: at 8 blocks/cell, narrow fjords, estuary channels and islets are only a few cells
wide. The maps can be right while the blocks are wrong.

## Rock layers (user wants proper strata; proposal for how)

- The engine stores a **stratigraphic column** per region: an ordered stack of rock types
  and thicknesses. Each cell also stores how that column is deformed (tilt/fold near
  ranges, offsets at faults). This keeps it 2D maps plus a small table, not a full 3D voxel store.
- Erosion uses the hardness of whichever layer is exposed at the surface. Hard bands then
  make the cliffs, headlands and waterfalls, and soft bands make the bays and valleys.
  The layers you see match the shape of the land.
- Chunk time: block = the layer at depth (surface height - y), mapped to stone types
  (granite, diorite, andesite, tuff, calcite, sandstone, terracotta, deepslate...).
- Caves are a low priority (user). The column should still carry rock type so that karst
  can be added later.

## Mod compatibility (user requirement: play nice with structure mods etc.)

Proposal:
- Use **vanilla biomes** and biome tags, and the vanilla feature/structure pipeline. That
  way biome modifiers (Fabric/NeoForge) and structure mods that select by biome tag keep working.
- Report **accurate base heights** from the maps. Jigsaw structures ask the generator for
  height before placing.
- Rivers, lakes and estuaries get river/ocean-type biomes. Structures that exclude water
  biomes then keep off them.
- **Structure terrain adaptation** (the beardifier) can dig through or dam a river. This
  needs a policy and a test.
- Ocean world specifics:
  - spawn point on land
  - strongholds placed on continents (Portolan Tweaks does this)
  - ocean structures are fine as-is
- LOD mods (Distant Horizons, Voxy) call the generator for far chunks. Cheap, map-driven
  generation helps here.
- Loader: NeoForge 1.21.1, matching the F&F Terra pack (my call). Fabric is not needed for now.

### Compatibility test set: F&F Terra pack (409 jars)
Mod list snapshot: `../FnFFoodAndSurvival/evidence/m10-installed-mods.json`. Worldgen-relevant mods:
- **Biomes**: TerraBlender plus Regions Unexplored, Geophilic, biomereplacer.
  - A custom Tethys biome source bypasses TerraBlender. RU biomes then need explicit
    climate-to-biome mappings.
- **Structures**:
  - YUNG's suite (strongholds, monuments, dungeons...), CTOV villages, Create Structures Arise
  - Sparse Structures, Lithostitched
  - MineColonies / Structurize, which builds on player-chosen terrain
- **Maps/LOD**: Distant Horizons, Xaero's World Map, BlueMap (create_bluemap), Chunky.
- **Air and sea**: Create Aeronautics on Sable, Create Submarine, cc_deepseas.
  - Big mountains, wide oceans and real ocean depth all play to these.
- **Seasons/trees**: Ecliptic Seasons, FallingTree, Still Life West.
- FTF custom is in the pack today. Tethys would replace it in the overworld.

## Height (user wants much larger heights, huge ranges)

- **Decided (POC target):** build top around y 1024. Can rise later if performance allows.
- Vanilla runs y -64..320. Portolan uses -64..2031. The dimension type allows up to 4064 total.
- Proposal: the engine works in real units (metres). Mapping to build height happens at
  chunk time, so the build height is a setting, not baked into the simulation.
- Costs of taller worlds:
  - more chunk sections (memory, lighting, saving)
  - Distant Horizons load
  - mods that assume 320
- Structures on steep ground: jigsaw villages on 40-degree slopes look bad. The slope map
  could keep structures to suitable ground. How that fits structure mods is open.

## Biomes: simulated climate into Minecraft's climate parameters (user's direction)

User: simulate climate, map it onto Minecraft's climate system, and let biomes be chosen
from that. River biomes and corridors need explicit thought.

Proposal for how:
- The engine outputs maps of the six vanilla multi-noise parameters, derived from the
  simulation rather than noise:
  - **temperature**: latitude, height, ocean currents
  - **humidity/vegetation**: rain, rain shadow, river and lake moisture
  - **continentalness**: distance to coast, sea depth
  - **erosion**: relief and slope
  - **weirdness/peaks-valleys**: local height against the valley floor
  - **depth**
- Biomes are then picked by the normal `MultiNoiseBiomeSource`. TerraBlender (and so
  Regions Unexplored) hooks into that lookup, so modded biomes should come along with no
  per-biome mapping. This needs verifying early with a spike.
- **Rivers**: the engine knows every river cell. It writes "valley" values along river
  corridors so vanilla picks river or frozen river.
  - Corridor width scales with discharge.
  - Vanilla biomes have 4-block resolution, so streams narrower than that stay in their
    surrounding biome.
- **Riparian corridors** (confirmed by user: "like the fertile shores of the Nile"): humidity
  is raised in a band along rivers, so dry regions get green river valleys.
- **Override layer**: a small explicit pass only where the vanilla table can't express the
  right answer (e.g. lakes, delta/estuary transitions, fjord walls). Keep it minimal.
- POC checks:
  - river biomes cover the simulated river corridors
  - RU biomes appear in a TerraBlender pack
  - no ocean biomes inland except by deliberate choice

## Reference: vnovak404/worldgen (cloned to `~/repos/mine/rustApps/worldgen-reference/`, not adopted)

Small Rust planet generator: ~3k lines, 13 commits, last commit 2026-02. README says MIT,
but there is no LICENSE file.
Pipeline: plates (Poisson seeds, Dijkstra growth, boundary classes) -> elevation from
boundary profiles plus noise -> temperature/precipitation (Hadley cells, orographic lift)
-> hydrology (priority flood, D8, flow accumulation, valley carving).
Axum server plus a TypeScript UI with layer tabs and live parameter sliders.

Assessment (from reading the source and its sample images; not run locally):
- **Worth borrowing**:
  - the viewer pattern: a Rust server plus a browser UI with layer tabs and sliders
  - flat `Grid<T>`, splitmix hashing, per-stage timings, rayon
- **Not a foundation for terrain quality**:
  - no erosion at all; height is boundary profiles plus noise plus blur. The sample
    maps show blobby coasts and streaky ranges.
  - priority flood fills every depression, so there are no lakes
  - D8 gives straight 45-degree rivers
  - valleys are carved and blurred *after* drainage is computed, without a recheck.
    That can reopen pits and leaks, which is the FTF failure mode.
  - it is a wrapping planet, not a bounded continent in an ocean
- Algorithms Tethys needs instead:
  - stream-power erosion solved implicitly (Braun & Willett 2013, FastScape)
  - lakes kept and recorded (Cordonnier et al. 2019, or priority flood with lake labels;
    Barnes 2014)
  - sediment deposition for deltas
  - a drainage recheck after every height change

## Codex vision doc v0.1 (pasted by user): review notes

- **Aligned**:
  - geography first, noise only for detail
  - an atlas that Minecraft consumes
  - a standalone viewer
  - determinism
  - "geological memory"
  - landforms as overlapping attributes, not biome IDs
  - a mix of representations (rivers as graphs, fields as rasters)
- **Drift from decided items**:
  - It treats planet/tiling/seams and finite-vs-unbounded as open. Already decided:
    endless ocean, finite continents on a jittered grid, each simulated whole.
  - Latitude becomes a per-continent climate band, not a global planet.
- **Already answered here but open there**:
  - biome mapping (climate -> the 6 MC parameters -> TerraBlender)
  - loader/version
  - height (y 1024)
  - Rust engine and JNI packaging
- **Scope risk**: the landform library runs to hundreds of entries.
  - Proposal: most should *emerge* from a few processes (uplift, stream-power erosion plus
    sediment, hillslope, glacial carving, sea-level change, lake filling).
  - Only a short list gets specialised generators later (dunes, karst, reefs, volcanoes).
- **POC ordering**: its phase 1 ("continental atlas", no water) would prove the easy part.
  FTF failed on water and coasts, so the POC should include erosion, lakes and sea level.
- Proposal: use its Examples A (glaciated fjord coast) and C (tropical basin to delta) as
  the POC's target scenes.

## POC goal (**decided**, 2026-11-18)

One continent (~8k blocks across), simulated whole, that produces two target scenes from
the vision doc:
- **Scene A**, a glaciated fjord coast: fjords, skerries, hanging valleys, wet coastal
  forest, snowy peaks.
- **Scene C**, a river basin to the sea: a branching river system, lakes with outlets,
  floodplain, a delta or estuary.

Demonstrated in three ways:
- The viewer shows both scenes stage by stage, with per-cell inspection and downhill tracing.
- The counted checks pass.
- A small in-game slice: Minecraft builds chunks from the maps.
  - terrain up to y 1024, water, rock layers
  - vanilla biomes chosen from the climate parameters
  - no structures and no compatibility work yet

Out of scope for the POC: karst, dunes, volcanoes, reefs, periglacial landforms, custom
caves, plateaus (Example B), desert basins (Example D), oxbow-level river detail.

## Not building just for the POC (user concern; proposed rules)

- **Built for real from day one**:
  - the versioned map-file format
  - the stage contract (named inputs and outputs, each saved)
  - determinism discipline
  - the jittered continent grid (the POC runs it 3x3, even if only one continent is inspected)
  - JNI plus Sable-style packaging
  - metres as the engine unit
  - the climate-to-MC-parameter adapter
  - the rock-column structure
- **Allowed to be simple and replaced later**:
  - the algorithm inside a stage
  - parameter values
  - viewer polish
  - chunk-time surface detail
- **No scene-specific code.** Nothing may know about "fjord" or "delta". Scenes must emerge
  from processes, seed and climate band. They are *found* by seed, not authored.
- **No cherry-picked seed.** Judge across many seeds: scene A should appear wherever a
  cold, wet, mountainous coast occurs, and scene C wherever a large humid lowland drains
  to the sea.
- **Later features slot in as new stages or layers** (karst, dunes, volcanoes) without
  changing existing ones. Landforms are attribute layers, not a closed enum.

## Viewer stack (proposal, answering user's "Tauri + htmx + CSS?")

- **Start as a local Rust web server** (axum) with the engine linked in as a library.
  Open it in the browser. Wrapping it in **Tauri later** is optional; the same frontend works.
- **Frontend**: htmx plus plain CSS for panels and forms. That covers the stage list,
  parameter sliders, the rerun-from-stage button, and the per-cell inspector, which
  returns an HTML fragment.
  - No build step: vendored htmx.
- **The map itself needs a canvas.** htmx can't do smooth pan/zoom over a 2048x2048
  raster. Use Leaflet with `CRS.Simple` (or ~150 lines of canvas JS):
  - layer tiles as PNGs rendered by Rust with colour maps
  - an overlay for the downhill trace
  - a before/after swipe
- **Heat maps** (user request): any scalar layer can be shown colour-mapped with a legend.
  - Includes height, slope, flow, erosion depth, sediment, temperature, rain, rock
    hardness and each MC climate parameter.
  - Colour maps: perceptual for magnitudes, diverging for signed values.
  - Adjustable range; a log scale for flow.
  - **Difference maps**: run A minus run B, to show exactly what a parameter change moved.
  - Check overlays: leaks, unreached rivers and determinism diffs as markers.
  - **Hillshade base** (FTF probe technique): Lambert shading, sun from the NW at 45 degrees,
    multiplied with the colour map. One flat PNG then reads as 3D relief. This is the best
    format for AI review: cheap and a single image.
- **3D view** (user request): **blocky, Minecraft-style voxels**, not a smooth mesh. Rendered
  in the browser with three.js (vendored), using greedy-meshed columns with flat-colour faces.
  - **Continent** zoom: one voxel = 16-32 blocks.
  - **Region** zoom: one voxel = 8 blocks, the simulation resolution.
  - **Block** zoom: true 1:1 blocks for an area of about 512x512 blocks.
  - Heights are quantised to the voxel size.
  - Top faces are coloured by any layer or heat map, or by a Minecraft-like material palette
    (grass, stone, sand, snow, water).
  - Water is blocky too: the sea at sea level, each lake at its own level.
  - Controls: vertical exaggeration, sun angle, orbit/fly. Rust serves heights as binary
    buffers.
  - The 1:1 block zoom needs the same "block column" function that chunk generation uses
    (surface height, water level, rock layers per block column). Proposal: write it once in
    Rust and call it from Java per chunk, batched over JNI. The viewer then shows exactly
    what Minecraft will build (minus features and caves), with no Java/Rust drift. This is
    an architecture decision for the approaches step.
- The same Rust rendering code gives the CLI headless PNG dumps, for regression
  comparisons and the counted checks.
- Rejected for now:
  - egui, which is all-Rust but has weaker layout and comparison UI
  - Tauri first, which adds packaging and IPC before they buy anything

## Built for AI co-working and review (user requirement)

Every human view has a machine-readable twin. An agent can produce, read and compare
anything the user can see, with no browser needed.
- **One render core, two front doors.** The CLI and the viewer call the same Rust functions.
  - Example: `tethys render --seed S --k K --stage erosion --layer flow --out dir/`
  - Produces a PNG with legend and scale burned in, plus a JSON sidecar:
    layer, units, range, colour map, stage, seed, k, parameter hash, engine version.
- **Addressable views.** Every view is a URL or CLI call that names seed, k, stage, layer and
  parameters. A human and an agent can point at exactly the same thing and reproduce it.
- **Content negotiation.** Each viewer endpoint returns HTML for people and JSON for agents
  (`Accept: application/json`). Example: the cell inspector returns every stage's values as JSON.
- **Layer catalogue**: `layers.json`, giving each layer's name, units, meaning and valid range.
  Agents never guess what a layer is.
- **Run reports**: `tethys report` writes a `report.md` plus small images (~1024 px, model-friendly).
  - Per-layer stats: min, max, percentiles, histogram.
  - Feature inventories:
    - rivers: count, length, discharge, mouths
    - lakes: area, level, outlet
    - coast: length and an indentation measure
  - The counted checks, with pass/fail and locations.
- **Diff reports**: `tethys diff runA runB` gives stat deltas, difference heat maps and
  changed-feature lists. This is what an AI reviewer reads after a tuning change.
- **3D snapshots**: named camera presets (e.g. "scene-A oblique from sea") captured
  headlessly (Playwright on the viewer), so 3D views can go into reports.
- **Stable, versioned formats.** Map files, sidecars and reports carry a schema version.
- Later, optionally: expose the same commands as an MCP server. The CLI comes first,
  since agents already use it.

## Architecture: who turns maps into blocks (**decided**: option 1, 2026-11-18)

Rust builds the block columns; Tethys has its own chunk fill; everything else stays vanilla.
- Considered:
  - 2: Rust values into vanilla's noise pipeline, FTF's route. Rejected: aquifers own water
    (the strand/leak class), 3D sampling cost at y 1024, mixins into vanilla internals.
  - 3: Java realises from map files. Rejected: the column rule exists twice, so the
    viewer drifts.
- Per chunk:
  - **biomes**: `MultiNoiseBiomeSource` fed by Tethys climate values (TerraBlender works)
  - **fill**: one batched JNI call returns per-column data. Java writes the blocks.
  - **surface**: from column materials
  - **carvers, features, structures, lighting**: vanilla
  - **base height** for structures: answered from the same column data
- No vanilla aquifers. All water is placed explicitly (sea, lakes at their own levels, rivers).
- The viewer's block zoom calls the same Rust column function, so inspected = generated.
- Rust is needed only where the world is generated (dedicated server or singleplayer).
  Joining clients do not need it.

## Caves (proposal)

- **POC**: keep vanilla-style caves (noise caves, carvers, aquifers) at chunk time.
  - Add a water-safety mask from the maps: no caves within N blocks under sea, lake or
    river beds, so caves never drain or puncture surface water.
  - Caves add per-chunk cost, which limits pregen gains on land.
- **Later**: geology-aware caves driven by the rock and hydrology maps:
  - karst networks in limestone (sinkholes, disappearing rivers)
  - lava tubes on volcanic islands
  - sea caves in cliffs
  - spring caves where rivers start on flat land (Portolan's rule)

## Open

- Where did FTF's failures show: overall shape (map scale) or up close in game?
- How biomes and the range of geography types get chosen per continent.
- What "scale" should feel like (continent size range, mountain heights, river widths).
