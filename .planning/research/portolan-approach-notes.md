# Portolan worldgen: concept notes (ideas only, no code)

Studied 2026-11-25 from Portolan 0.2.1-alpha (NeoForge 1.21.1). The user checked the license and agreements first. These notes are paraphrased concepts. No code was copied, and the decompiled sources were deleted afterwards. Most techniques here come from public literature (Azgaar FMG, Braun–Willett stream power, priority-flood), so build from those sources.

## Pipeline
- The whole finite world (15 km default, 5–50 km) is baked before any chunk is generated: macro jittered grid (~100k cells) → coarse raster (8 blocks) → uplift + erosion → climate → refine (6 blocks) + erosion → seafloor/cliffs → slope/roughness layers → hydrology → biomes → trees/structures → river validity check.
- Saved as a tiled, compressed file with layers: height, water level, biome, temp, moisture, roughness, slope, coast distance, river vector network.
- World edge: land is capped within ~900 blocks of the edge. Beyond it the seafloor is an endless analytic function (ridges, fracture zones, abyssal hills, trenches, seamounts and guyots). A stored correction band about 3 km wide blends the baked shelf into it.

## Mountains and erosion
- Continents use FMG-style heightmap scripts. There are **no plate tectonics**.
- The mountain field is an **uplift rate**, not a height. Implicit stream-power erosion turns it into terrain. Styles: an eroded noise field, a ridge "skeleton" along each highland blob's main axis, or mesa/volcanic/karst/dome cells.
- Each erosion pass: priority-flood fill, steepest-descent receivers, multi-direction flow accumulation, stream power (m ≈ 0.45–0.5), a thermal pass, then diffusion.
- Rock hardness varies with elevation in a sine pattern, which produces natural benches.
- Ridges are simulated on a compressed grid (÷3) so drainage patterns come out large.

## Climate and biomes
- Temperature comes from latitude bands, altitude and noise.
- Precipitation uses wind sweeps per latitude band. Air picks up moisture over sea and loses it climbing terrain, which gives real rain shadows.
- Biome class comes from a moisture × temperature matrix. User biome-share targets are met by solving a per-class bias in climate space.
- Slope aspect cools pole-facing slopes.

## Block-level detail
- Bicubic sampling of the 6-block grid, plus detail masked by slope, roughness and altitude.
- **Slope-aligned noise** (sampled along the local downhill direction) makes gullies and ribs. Oriented wave bands on steep flanks fake erosion furrows.
- Surface material depends on slope, aspect, convexity, a snow score and a bare-rock line.

## Rivers and lakes
- Rivers are routed on a surface clamped to the real block sampler, so they follow actual ground. Priority flood gives an acyclic drainage tree with lakes folded in. River cells pass a flow threshold that is lower in cold climates.
- Rivers become smoothed polylines that store **water level per vertex**. The level never rises downstream and stays below both banks.
- The steepest allowed gradient scales with 1/width², so wide rivers run flat. Levels are quantised into one-block pool-and-step surfaces.
- Width ∝ √flow plus a term for distance downstream. Depth ≈ 1.1 + 0.33 × half-width, capped at 7.
- Confluences: first try to lower the higher river, and undo if a lake would breach. Mouths flare as fans cut into the seabed.
- Lakes: a filled depression is kept if it is deep and big enough. The bed is re-carved as a bowl based on distance to shore.

## Oceans and coasts
- The shelf is driven by sediment from river outlets. Submarine canyons start at river mouths and along the shelf break, with fans at their ends.
- Sea cliffs depend on climate, form headlands and coves, and get sea stacks. Rivers notch through them.

## Caves
- A 3D graph of jittered sites stacked in levels about 62 blocks apart, with passages subdivided into wandering paths.
- Geology regimes (bedded, maze, fractured, collapse) pick the passage cross-section: tube, keyhole, rift, bedding plane, vault…
- Underground lakes are kept only if they are watertight. Cave streams cascade between lakes.

## Ideas worth noting for Tethys
1. Erode an uplift field, not a heightmap. This fits Tethys's tectonic uplift stage directly.
2. Wind-sweep rain shadows.
3. Water level per river vertex, gradient limit ∝ 1/width², quantised pool-and-step surfaces.
4. Detail noise aligned to slope direction.
5. A finite baked world inside an endless analytic ocean.
6. A data-driven climate → biome table (they hardcode vanilla; Tethys can allow custom biomes).

---

## Coasts (second pass, 2026-11-25)
- **Shape:** coastlines are a side effect of the coarse map. Hills grow outward, ranges wander, inverted "troughs" cut long sea arms (bays and channels), and straits split the map. A two-stage domain warp (strong and broad, then weaker and finer) makes the edge ragged when the coarse map becomes terrain.
- **Crisp shoreline:** a smooth signed distance to the water's edge. Concave corners are softened and the edge is wobbled by noise, with the wobble limited by local width so necks and channels never pinch shut. Terrain within a few blocks of the water level is snapped to one side, so there is no puddly fringe.
- **Calm low coasts:** relief and detail noise fade to zero within about 5–7 blocks of sea level. Cliffs appear only where they are asked for.
- **One coast-distance field** (8-block cells, jittered when looked up) is reused for beach width, deep versus shallow ocean, shore smoothing, ice, trees and crossings.
- **Beaches:** 8–24 blocks wide by noise, gentle slopes only, sand only replaces grass. Snowy beach or stony shore depends on temperature. Warm wetlands reach the coast as mangrove.
- **Estuaries:** the last stretch of a river widens before the sea, and a fan-shaped scour trench continues into the water. Nothing is deposited.
- **Polar:** sea-ice bands by latitude, an ice shelf with a calved front, rifts and crevasses that thins to a grounding line at the shore, and floes that shrink near the coast and drift downwind.
- **Islands:** spaced random placement, lobed and warped circles. No clustering into archipelagos.
- **Missing, so a chance for Tethys to do better:** fjords, rias and drowned valleys; skerries; deltas and distributaries; dunes, spits, barrier islands, lagoons and tidal flats; coast type that follows geology or wave exposure; volcanic arcs and atolls; ice fed by glaciers.
  - Tethys has tectonics plus (planned) glaciation and sea-level history, so a drowned glacial trough is a natural fit for fjords.

## UI / UX inspiration (second pass)
- **World editor:** tabs (World / Terrain / Biomes / Structures / Caves) with a marker on any tab that has changes. Named groups of settings. Picture cards for layouts and styles. Plain wording with word steps ("Far fewer … Far more"). Reset per row. Named presets that turn into "Custom · from X" once edited.
- **Live preview** that changes with the tab: relief, biomes or temperature, caves. Hover readout. Click to choose spawn. Stats (area, land %, peak height). A load meter that names its main cause.
- **Effect hints:** say what changes, what stays the same and what goes with it ("the end becomes unreachable"). Explain settings that have no effect. Settings that depend on another say so.
- **Safety:** a RAM check that suggests the largest size that fits. One-line share codes with Undo.
- **Loading as a story:** stages named as geology (raising mountains, eroding, filling rivers). The map fills from the centre with a glow, then layers appear (relief, then rivers, then colour). A "You" pin at spawn. Arrival is held until frame rate is steady, then the blur dissolves with no step down.
- **World map:** parchment, ink coasts with an offshore echo line, a graticule that adapts to zoom, a compass rose, a scale bar. Fog of war that clears softly. Cave view underground. Labels along curves with an adaptive halo. Fantasy-atlas marker icons. Right-click menu. Momentum panning, and a key to fly back to the player.
- **Minimap:** Small, Medium or Large, three zoom levels, north-up or rotating with an "N" on the edge. Shares the big map's layers.
- **Tone:** cartographic voice for flavour text ("drawing the chart", "making landfall"), plain and literal for settings.
- **Avoid:** a huge custom-widget editor (hard to maintain), copy that reads like a manual, quietly replacing the default world type or the loading screen, accounts and analytics in a worldgen mod, menu items that are refused only after the click.

## Caves (third pass)
- **No vanilla caves at all:** the carver step is empty, so there are no cheese or spaghetti noise caves and no vanilla aquifers. The world never uses the lush caves, dripstone caves or deep dark biomes. Every cave is their own planned network.
- **Settings players see (Caves tab):** a master on/off ("the quickest world to create"); a style preset (Small / Classic / Giant / Vanilla-like / Custom); on/off for each cave kind (networks, chambers and giant caverns, hillside caves, spring grottos, collapse halls, lakes and lava, rivers, formations, minerals, ice caves); frequency and size sliders for each; detail toggles (dripstone, pillars, rubble, amethyst, emerald, redstone, lapis, abandoned dry channels); giant caverns Off / Rare / Common / Frequent; underground lava Off / Rare / More.
- **Hints worth copying:** "raising it only adds caves to the ones already there" (stable as you edit), "giant caverns form only under more than 115 blocks of rock", and a warning that giant caverns make chunks heavy. The live preview's cave tab shows a "cave richness" map.

## Horizons far view (fourth pass)
- **Data:** the far view comes mostly from the client re-running the worldgen's terrain sampler for each far tile, which only needs the map. It does not read real chunks. Each cell is a small fixed record: height, water, flow direction, materials, tints, light, plant cover.
  - Trees are grown from the real feature registry. Structures are captured by running the real generators into a sandbox. Real block textures are baked into an atlas.
  - The closest ring (32-block nodes) is generated *exactly* by running the full generator into in-memory chunks. Saved real chunks take priority where they exist.
- **Levels of detail:** a 7-level quadtree of 32×32-cell nodes (1-block cells up to 64-block cells), refined by on-screen error (about 2 px). Default reach about 16 km. The mesh is blocky voxel quads with sloped tops, plus walls that hide seams, and a dithered fade between levels. A mask over vanilla's built columns plus a depth merge hides the hand-off to real chunks.
- **Detail by distance:** trees go from voxel crowns, to camera-facing cards, to one merged forest canopy. CPU-baked biome and snow tints. Whole-world sky occlusion and corner AO. Sloped rivers with currents. Far "bodies" means ships, trains and players, which cast shadows.
- **GPU:** one big buffer, compute culling into indirect draws, a hierarchical-Z pyramid, CPU horizon occlusion. **Needs OpenGL 4.3 and has no fallback, so there is no macOS path.**
- **Network:** the server sends the map once. Block edits are logged in per-region journals and streamed as deltas, and only the touched nodes are re-meshed.
- **Performance:** layered caches (disk cells, a disk mesh cache of 8 GiB by default, RAM, GPU). Ray casts against the height model rank what's visible. Cheap drafts show first, then exact meshes.
- **Shader packs:** it presents itself to shader packs as if it were Voxy or Distant Horizons, so existing packs render it.
- **For Tethys (with DH):** let DH request terrain from Tethys's own model rather than generated chunks; stream the map once plus edit journals; swap vegetation representation by distance; show cheap drafts before exact terrain.

## Horizons: vegetation, structures, ships (fifth pass)
- **Tree positions are baked; tree shapes are grown at runtime.** At map creation, trees are scattered on an 8-block grid with spacing like Poisson-disc sampling. Suitability comes from warmth, moisture, slope and being near a river. Each of 17 vanilla species has a temperature band and a moisture band, and each tree is about 10 bytes (position, species, height).
  - The shape comes from running the real vanilla tree generator against a world that always answers "air", then recording the blocks. Modded trees aren't supported.
- **Tree detail by distance:** exact blocks, then up to 16 boxes, then cards (a trunk plus a crown silhouette), then a merged canopy grid. A canopy cell is closed at ≥45% coverage. Trees that poke well above the canopy stay drawn individually. Each species has an averaged "canopy stamp" built from 8 sample trees.
- **Ground plants:** one plant kind per column from a baked field (about 35 kinds). Far away, a cell keeps one plant kind plus coverage, drawn as a sprite. Leaves use the real biome tint.
- **Structures:** where they go is baked (villages scored on flat, low ground near water; other vanilla structures follow vanilla's spacing; modded structures found lazily by region). What they look like comes from running the real generator into a fake world that records every block written, with entities and live-chunk access blocked.
  - A full background pass also records how the structure reshapes the ground, so the far terrain matches it.
  - Voxels are classified as exposed, hidden or inside (inside = flood-fill the outside air after growing solids by one block, which closes doors and windows). Needs an integrated server; on multiplayer the server sends footprints.
- **Bodies (Sable ships, Create trains, contraptions):**
  - The server keeps a list of ships. Each one is a compressed snapshot of only its outward-facing blocks plus its position and rotation, saved to disk so distant ships still show after a restart.
  - Positions stream every 5 ticks, changes only, for the 512 most visible bodies. Shapes are sent only when they change, within a byte budget per viewer. The client smooths the movement and draws real block models with no simplified version.
  - Shadows are a blurred top-down footprint pushed along the sun direction.
  - Spinning Create parts are recorded once and spun on the client from their rpm. Train tracks are meshed by tile.
  - "Autonomy": using a clock on a ship keeps its chunks loaded so its physics keeps running, and loads the chunks ahead of it. Lag watchdog, stops near the map edge, parks after 15 min idle.

## Springs and cave water (sixth pass)
- **Every true river source gets a spring.** Confluences and lake outlets don't. Source channels start narrow (half-width about 0.8) and reach full width over 72 blocks.
  - Cold heads, and heads with dry ground at least 2 blocks above them, get a gravel bed strip.
  - A head with dry ground above and no cave gets a short slot cut under an overhang that the water comes out of.
- **Lowland wetland heads become seeps:** branching wet arms 27–36 blocks long ending in pools, with a mud margin. Kept only if large enough.
- **Spring caves, planned uphill from the head and validated before carving:**
  - *Grotto:* a curved tunnel 22–30 blocks into the hill ending in a lobed lake chamber, with checks for roof thickness, dry rock all around, and connectivity.
  - *Flooded upwelling* (when no grotto fits): a flooded tube whose ceiling is below the water line, rising to a pool at the river head, with a 3-block keep-out shell.
  - Each grotto's chamber also seeds a whole cave system, so the spring is that system's outlet. Cave seep streams are routed into grottos, which reads like a karst resurgence.
- **No water table, no aquifers, no sea-level flooding.** Vanilla carvers and aquifers are off, so deep caves stay dry unless water was planned there. No sinkholes or losing streams.
- **Underground lakes:** about 76% of halls try for one. Each water cell must have enough rock above it, no passage dipping to the water line, and four safe neighbours, and the lake needs ≥180 sealed cells.
  - Depth is 6–16 blocks, with branching arms and smooth banks, a clay bed, and a calcite "old high-water" band 5–12 blocks above the water.
  - Lava replaces water when the surface above is higher than about 230 and the lake is below sea level.
- **Underground streams,** fitted in priority order: lake to lower lake (2–75 blocks lower, within 440 blocks), then seeps into lakes and grottos, then tributaries, then *dry fossil channels* about 7 blocks above some trunks.
  - Drop is at most 0.4 × the horizontal run. Noise concentrates the drop into cascades between flat pools, and the water level never rises downstream.
  - Strict checks: rock above, a solid floor, no void beside the water, and water levels that match.
- **Fluids:** everything is placed already settled, with still sources in pools and falling columns at cascades. Leaks are prevented at planning time, not repaired afterwards. An optional single fluid update runs only at chosen spots.
- **For Tethys (where it can beat them):**
  - the spring type follows the rock (limestone resurgence, confined upwelling, clay seep, fracture spring);
  - watertightness checks that use real rock permeability;
  - cascades at real bedding planes and resistant layers;
  - fossil channels placed using uplift and base-level history;
  - a real water table and sea-level flooding;
  - sinkholes and losing streams.
