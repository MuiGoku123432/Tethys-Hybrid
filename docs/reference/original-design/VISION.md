# Tethys — Product Vision

**Earth should be our teacher, not our constraint.**  
*Geography first. Geological history before terrain. Minecraft above all.*

| Document | Status | Date |
|---|---|---|
| Product vision · 0.3 | Proposed direction for owner review | 2026-12-10 |

Companion: [Technical Design](DESIGN.md). This document sets the destination; the design document describes an incremental route from the existing Tethys engine. Neither is a declaration that the proposed features are already implemented.

Revision 0.2 expands the vision to an effectively infinite multi-continent world, Americas-inspired geographic diversity, ocean/coastal evolution, physically connected flowing water and compatibility-first Minecraft integration. Revision 0.3 makes inland saline waters, terminal basins and evaporite landscapes explicit.

## 1. The vision

Tethys creates worlds that feel as if they have lived. Continents collide, mountains rise, rivers carve valleys, glaciers reshape highlands, sediment accumulates in basins, and oceans reclaim coastlines. The player discovers the consequences of those processes, not an assortment of terrain presets.

These worlds should be geologically plausible, geographically compressed, visually exaggerated and unmistakably Minecraft. A peak should make the player want to climb it. A river should invite exploration. A pass should feel like the natural route to a land beyond. A marsh should belong to the coast or watershed that created it. From a summit, the player should see meaningful destinations rather than endless repetitions of the same terrain.

We are not recreating Earth. We are building a world that has Earth's interconnectedness and Minecraft's sense of possibility. Scientific principles provide causality; artistic direction provides wonder.

## 2. The player promise

Imagine spawning along a sheltered coastal marsh. A river winds inland, broadens into a floodplain, and divides into tributaries at the foot of a dramatic mountain range. Following one tributary reveals a lake, an ancient gorge, and a natural saddle through the mountains. Beyond the pass is a dry elevated plateau, carved by a river that ultimately reaches a different coast. The entire journey could fit within a single extended play session, yet every transition feels geographically meaningful.

The same world should reward a player who settles down: a fertile river valley, a buildable coastal terrace, a sheltered harbor, a mountain basin, or a gently sloping meadow. The spectacular must coexist with the ordinary. Flat land, open water, rolling hills and quiet forests make the extraordinary stand out.

### Experience pillars

| Pillar | Player-facing result |
|---|---|
| Geological causality | Terrain reflects the history of its crust, water, climate and sediment. |
| Connected geography | Rivers, passes, ridges, lakes and coastlines form systems that can be explored. |
| Compressed adventure | Interesting geographical transitions occur over playable distances. |
| Exaggerated beauty | Mountains, canyons and coastal scenery have memorable silhouettes and depth. |
| Minecraft identity | Blocks, survival, building, traversal, biomes and modded gameplay remain central. |
| Endless discovery | Seeds offer distinct landmass histories, not variations on a fixed catalogue of landmarks. |
| Trustworthy generation | Worlds are reproducible, inspectable and stable across save/reload and supported platforms. |

### A world worth sailing across

A player should be able to leave one continent, navigate island chains and open oceans, and discover another continent with a completely different geological history. Oceans are geographical systems, not empty padding. Islands have histories, not just shapes. Coastlines are dynamic environments, not elevation thresholds. Volcanism is not restricted to plate boundaries.

Tethys should offer effectively infinite exploration within Minecraft's coordinate limits, while computing finite, cached regions. Continents need not coincide with computational region boundaries. A finite-world preset may be offered eventually, but is not the default product direction. No arbitrary region edge should be visible in the landscape.

## 3. What makes Tethys different

Most procedural terrain systems directly synthesize elevation or local density. Learned terrain generators can produce remarkably realistic geographical patterns. Tethys instead treats the landscape as an evolving physical system, then translates the resulting geography into a playable world.

The distinction is not that one approach produces pretty terrain and the other does not. It is that Tethys explicitly owns the relationships, historical state and constraints that make its terrain meaningful. The hybrid architecture can also borrow learned refinement techniques where they improve detail without sacrificing those relationships.

- **Physical history:** plate movement, deformation and landscape evolution are coupled over time. Exact mantle-scale dynamics are an aspiration, not a prerequisite.
- **AI-assisted simulation:** trained scientific ML models may approximate selected expensive numerical operators. They must earn their place through accuracy, stability, determinism and performance benchmarks.
- **Art-directed geography:** the engine deliberately compresses or exaggerates spatial scales, preserves landmarks that matter to gameplay, and reconciles the transformed landscape.
- **Multiscale synthesis:** continental geography controls regional topography, local drainage and finally the block-scale representation. Details may be procedural, physically approximated or learned.

AI is a means, not the product. A world generated without an optional neural model should still express the Tethys vision. No cloud inference or player training requirement is part of the product promise.

## 4. The geography we want

| Environment | Physical story and desired experience |
|---|---|
| Active mountain belts | Broad crustal uplift, foothills, structural ridges, deep valleys, saddles and prominent peaks; not thin walls of elevation. |
| Ancient mountains | Mature, lower-relief ranges with rounded divides, wide valleys and exposed resistant ridges. |
| Plateaus and canyons | Elevated surfaces, layered escarpments, branching ravines, entrenched rivers and mesas. |
| River systems | Coherent headwaters, tributaries, floodplains, lakes, outlets, river capture and occasional inland basins. |
| Inland saline and desert basins | Terminal lakes, freshwater-to-saline transitions, seasonal playas, salt flats, mineral-rich highland lakes, shoreline terraces and oasis-like spring-fed wetlands; connected to their own watersheds and climate histories. |
| Glacial terrain | Cirques, arêtes, U-shaped valleys, hanging valleys and fjords in appropriate geological and climate settings. |
| Coastal landscapes | Marshes, estuaries, deltas, beaches, barrier islands, sheltered bays, cliffs and drowned valleys. |
| Volcanic terrain | Arc systems, multiple drifting hotspots, calderas, shield volcanoes, flood basalts, geothermal basins and age-progressive volcanic islands. |
| Islands and archipelagos | Volcanic chains, rifted fragments, drowned and glaciated coasts, barrier islands and reef/atoll systems; intentionally more frequent and reachable than strict Earth scaling would imply. |
| Living coastlines | Mangrove tidal channels, lagoons, coastal plains, salt marshes, forested rocky headlands, sea stacks and cliffs, beaches and sheltered harbors. |
| Climate transitions | Wet windward slopes, rain shadows, elevation-driven climate and river-fed vegetation in dry landscapes. |
| Everyday terrain | Broad plains, gently rolling foothills, accessible shores and livable valleys that create contrast and support building. |

These are outcomes, not mandatory structures on every seed. The engine should not force every continent to contain every landform. Processes, history and artistic presets should produce meaningful variation.

### The Americas are our principal geographical inspiration

North and South America offer an extraordinary collection of interacting environments. Use them as a library of physical analogues, not a map template, not a required north-to-south sequence, and not a limit on creative geography.

| Analogue | Qualities to learn from |
|---|---|
| Alaska, British Columbia and coastal Pacific Northwest | Fjords, mountainous islands, glacier-fed rivers, forested coastal cliffs, estuaries, sea stacks and temperate rainforest. |
| Cascades, Rockies and Sierra Nevada | Volcanic peaks, broad mountain belts, passes, alpine lakes, foothills and contrasting rain shadows. |
| Yellowstone / Snake River Plain / Columbia Plateau | Intraplate hotspots, volcanic plateaus, calderas, basalt strata and incised rivers. |
| Colorado Plateau and Basin and Range | Mesas, canyons, escarpments, interior basins, arid rifts and integrated drainage. |
| Great Salt Lake, Bonneville Salt Flats, Death Valley and Mono Lake | Terminal basins, lake contraction, evaporites, alkaline waters, ancient shorelines and mineral formations. |
| Bolivian Altiplano and Salar de Uyuni | High-elevation closed drainage, saline lakes, immense salt flats and seasonal shallow inundation. |
| Great Plains, Mississippi basin and Gulf Coast | Broad buildable plains, long river systems, floodplains, distributaries, coastal marshes and barrier islands. |
| Florida, Caribbean and Central America | Mangroves, lagoons, reefs, carbonate islands, tropical volcanic arcs and sheltered channels. |
| Amazon and Guiana Highlands | Enormous connected watersheds, meanders, floodplains, tropical plateaus and dramatic escarpments. |
| Andes, Atacama and Patagonia | Subduction-driven mountain belts, altiplanos, deep passes, rain shadows, deserts, glacial lakes and fjord archipelagos. |

A world should be free to juxtapose exceptional analogues where its geology and climate permit. Everyday terrain remains essential: a dramatic coast is more compelling beside gentle plains, and alpine peaks are more memorable above a habitable valley.

### Water that actually belongs to the landscape

Rivers should be continuous, descending waterways, not flat blue biome ribbons. Players should see currents following bends, rapids and cascades at steeper gradients, waterfalls where rock steps or hanging valleys create drops, and relatively calm lake surfaces. Lakes should occupy real depressions at different elevations, with meaningful inflows, spillways, outlets or closed-basin behavior. Streams should feed tributaries and tributaries should feed major rivers; deltas can branch downstream. The default experience should support following a river from headwaters to sea, and navigating water where its size and slope permit. This requires actual in-game flow behavior, not just a geological discharge map or visual animation. Dynamic full-world fluid simulation is not required.

### Inland waters with distinct histories

Not every watershed must reach an ocean. Tectonic basins, volcanic depressions and changing drainage divides can retain water. Where evaporation concentrates dissolved minerals faster than they are exported, fresh or brackish lakes can become saline and eventually leave exposed salt flats or seasonal playas. Other enclosed lakes can remain fresh if groundwater exports dissolved minerals. Rain shadows, wet climatic periods, drying and occasional spillovers should reshape these environments over geological time. Players should discover salt-crusted shores, contrasting freshwater inflows, mineral-rich highland lakes and ancient shoreline terraces without requiring a new terrain preset. Water chemistry and deposits should inform habitat and optional mod integration; dramatic color or unusual mineral formations require appropriate conditions rather than being universal features of salt lakes.

### Compatibility is a product feature

Tethys should own physical geography while allowing the Minecraft ecosystem to populate it. Its climate, hydrology, soils and exposure should inform vanilla and modded biome selection without forcing every mod to implement a custom terrain generator. Regions Unexplored is a priority compatibility target; other biome packs, vegetation, structures, seasons and distant-terrain rendering should have well-defined integration paths. Streams Reflowing is a priority candidate for representing currents and cascades, but Tethys must retain ownership of its drainage geometry and provide a usable standalone water path if an adapter is unavailable. Do not promise universal compatibility; distinguish tested combinations from research targets and fail clearly on conflicting terrain ownership.

## 5. Scale is a creative instrument

A literal miniature Earth loses too many features. A uniformly stretched heightmap produces absurd gradients and destroys navigable geography. Tethys must treat scale as several independent but coordinated decisions:

1. **Horizontal extent:** compress large geographical distances so biomes and landmarks can be reached through ordinary play.
2. **Vertical relief:** exaggerate exceptional mountains and canyons while protecting coastal gradients, plains and buildable ground.
3. **Feature width:** preserve playable channel widths, passes, floodplains, shorelines and marshes even when their real-world equivalents are much larger or smaller.
4. **Perceptual scale:** use visibility, silhouette, terrain contrast, LOD and traversal time as design inputs; do not confuse simulated metres with in-game blocks.

Initial calibration targets (hypotheses, not commitments): small streams 2–5 blocks wide; tributaries 5–20; main rivers 25–150; valleys 200–800 blocks; passes 30–200 blocks; coastal marsh complexes 100–800 blocks; major deltas 500–3,000 blocks; dramatic mountain relief 400–1,500 blocks when supported by the dimension. Tune these through playable prototypes, not by numerical compliance alone. Current repository height and horizontal defaults differ from some earlier discussions; the final dimension and scale are intentionally open.

The default preset should favor *Epic Minecraft*: prominent relief, concentrated diversity and believable landforms. More naturalistic and fantastical presets can come later. Extreme terrain must remain traversable, with intentional relief contrast and without pervasive vertical walls.

## 6. Principles that should survive every rewrite

- Geography is a system. Never treat drainage, geology, climate and terrain as unrelated decorative layers.
- Preserve the causes of features and the continuity of their consequences; validate them after any artistic transformation.
- Simulate the processes that matter to the player, approximate the ones that do not, and expose those choices honestly.
- Build deterministic reference algorithms first. ML is optional and bounded, never an unverified authority over the world.
- No seed-specific fixes, hand-authored landmark placement or cherry-picked screenshots as the sole evidence of progress.
- Optimize continental preparation and regional caches so exploration is responsive; never run an unbounded scientific simulation inside a chunk callback.
- Keep the viewer, CLI, native engine and Minecraft on the same world data and coordinate contract.
- Maintain a reversible migration path from the existing project; avoid a big-bang rewrite.

- Design for effectively infinite exploration using finite regional jobs, deterministic shared boundary conditions, and explicit source-to-sink hydrology.
- Treat compatibility as a first-class architectural contract, with data-driven biome mapping and optional adapters rather than hard dependencies on one modpack.
- Preserve physically meaningful water surface elevations and directions through artistic transformation and into the game.

## 7. Scope and non-goals

**Initial scope:** preserve the existing ocean-based layout as a migration baseline; prototype hierarchical geological regions, evolving tectonic/surface state, connected drainage, meaningful lake levels and flowing reaches, artistic rescaling, a shared viewer, and playable NeoForge integration. The first proof is a small coherent mountain-to-coast watershed, followed by a multi-region seam test and a biome/water compatibility slice.

**Long-term scope:** interconnected multi-continent regions, varied islands, multiple hotspots, stronger deformation, neural surrogates trained against scientific simulations, coastal and marine sediment dynamics, climate/glacial/ecological feedback, learned refinement and a reusable geological engine beyond Minecraft.

**Non-goals:** reproducing Earth at real dimensions, research-grade global mantle convection as a release blocker, copying real-world maps, training a foundation model from scratch, replacing every deterministic operation with AI, or forcing scientific correctness at the expense of exploration. Real-time geological evolution during ordinary gameplay is not required; the world may be prepared offline and then remain stable.

## 8. How we know we succeeded

Success requires all four kinds of evidence:

| Dimension | Evidence |
|---|---|
| Physical | Water reaches valid sinks; uplift/incision respond coherently to changed forcing; sediment has a source and destination; major coastal features respect transport and inundation. |
| Aesthetic | Blinded comparisons across unseen seeds show more believable landforms and stronger silhouettes than the existing generator, without repetitive ridges or noise-dominated relief. |
| Gameplay | Testers can follow flowing rivers across chunks, discover cascades and highland lakes, sail to another landmass, find passes, locate buildable land and explore varied landscapes in ordinary Minecraft sessions. |
| Compatibility | Vanilla and explicitly supported biome/water mod combinations preserve the same geological topology, generate features, and survive dedicated-server save/reload without conflicting generators. |
| Engineering | Fixed generation profiles are reproducible, cache-compatible and usable on CPU-only systems; model-enabled alternatives show measured benefit and do not introduce platform-dependent save corruption. |

### The north star

A player should be able to look at a landscape and imagine its history, even without knowing anything about the simulation behind it. And then they should want to go see what lies beyond it.

*Earth should be our teacher, not our constraint.*

**Infinite exploration. Finite computation. Believable geography. Unrestricted imagination.**
