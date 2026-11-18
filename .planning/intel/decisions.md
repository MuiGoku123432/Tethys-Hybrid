# Decisions (synthesized intel)

Provenance note: all six source docs classified DOC (no ADRs exist, no document carries a status field, `locked: false` on every classification). Per the ingest PRECEDENCE override, items the brainstorm docs explicitly mark **decided** are treated as user-confirmed locked decisions. Everything marked "proposal" or unmarked is Assumed. Status vocabulary: `locked (Decided)`, `proposed (Assumed)`, `proposed (Deferred)`, `proposed (Rejected for now)`.

Short paths: ORIGIN = docs/brainstorm/2026-11-17-origin.md; ENGINE = docs/brainstorm/2026-11-17-engine-and-poc-criteria.md; FINDINGS = docs/research/2026-11-17-rust-world-engine-findings.md; SEARCH = docs/research/2026-11-17-rust-world-engine-search.md; RESOURCES = docs/research/2026-11-17-resources-crates-and-datasets.md; VISION = docs/vision/2026-11-17-tethys-vision-v0.1.md.

---

# A. DECIDED (user-confirmed, treated as locked)

## DEC-01: Endless ocean scattered with finite continents
- source: docs/brainstorm/2026-11-17-origin.md (section "Direction (decided: option 1)")
- status: locked (Decided)
- decision: The world is an endless ocean scattered with finite continents. Continents sit on a jittered grid keyed by `hash(seed, cellX, cellZ)`, each with its own size (roughly 4k-16k blocks), shape and climate band. Each continent is closed: drainage ends at its own coast, so neighbours never need to agree and the ocean between them removes the seam problem. A continent is simulated in the background when a player gets close (about 2-3k blocks from its coast); the result depends only on `(seed, k)`, so the world is deterministic and exploration order does not matter. Saved artefacts are coarse maps at about 8 blocks per cell (height, flow, lakes, rock, climate, trees) stored per continent alongside the region files; chunk generation only reads them. Latitude is a per-continent climate band, not a global planet (ENGINE review notes, "Drift from decided items").
- scope: world layout, seams, determinism, continent simulation trigger, per-continent artefacts

## DEC-02: Rejected alternatives to the continent model
- source: docs/brainstorm/2026-11-17-origin.md (section "Direction", "Rejected for now")
- status: locked (Decided; rejected alternatives)
- decision: Rejected for now: endless land via a coarse-to-fine hierarchy (research-grade, seam and basin-termination problems); FTF hybrid regional pass (keeps the noise model's limits).
- scope: world layout alternatives

## DEC-03: Package Rust natives the way Sable does
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Engine: Rust core, Java mod", paragraph tagged Decided)
- status: locked (Decided)
- decision: Package the Rust natives as Sable does: same 6 targets ({mac, linux, windows} x {x86_64, aarch64}), Docker cross-builds (`cargo zigbuild` / `cargo xwin` in the prior art) on a pinned toolchain, one compressed archive (LZ4 zip in Sable) inside the jar, extracted to a natives directory and loaded at startup (`System.load` in Sable).
- scope: native packaging, cross-build, distribution

## DEC-04: POC target build height is y 1024
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Height", tagged Decided (POC target))
- status: locked (Decided)
- decision: Build top around y 1024 for the POC. It can rise later if performance allows.
- scope: build height, dimension type

## DEC-05: POC goal and scope
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "POC goal (decided, 2026-11-18)")
- status: locked (Decided)
- decision: One continent (about 8k blocks across), simulated whole, producing two target scenes from the vision doc: Scene A (glaciated fjord coast: fjords, skerries, hanging valleys, wet coastal forest, snowy peaks; VISION Example A) and Scene C (river basin to the sea: branching river system, lakes with outlets, floodplain, delta or estuary; VISION Example C). Demonstrated three ways: (1) the viewer shows both scenes stage by stage with per-cell inspection and downhill tracing; (2) the counted checks pass; (3) a small in-game slice where Minecraft builds chunks from the maps (terrain up to y 1024, water, rock layers, vanilla biomes chosen from climate parameters, no structures, no compatibility work yet). Out of scope for the POC: karst, dunes, volcanoes, reefs, periglacial landforms, custom caves, plateaus (Example B), desert basins (Example D), oxbow-level river detail.
- scope: POC definition, scenes, demonstration, exclusions

## DEC-06: Block-column architecture (option 1): Rust builds block columns
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Architecture: who turns maps into blocks (decided: option 1, 2026-11-18)")
- status: locked (Decided)
- decision: Rust builds the block columns; Tethys has its own chunk fill; everything else stays vanilla. Per chunk: biomes come from `MultiNoiseBiomeSource` fed by Tethys climate values (TerraBlender works); fill is one batched JNI call returning per-column data with Java writing the blocks; surface comes from column materials; carvers, features, structures and lighting are vanilla; base height for structures is answered from the same column data. No vanilla aquifers: all water is placed explicitly (sea, lakes at their own levels, rivers). The viewer's block zoom calls the same Rust column function, so inspected equals generated. Rust is needed only where the world is generated (dedicated server or singleplayer); joining clients do not need it.
- scope: chunk generation, biome source, water placement, JNI call shape, viewer parity

## DEC-07: Rejected architecture options 2 and 3
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Architecture", "Considered")
- status: locked (Decided; rejected alternatives)
- decision: Option 2 (Rust values into vanilla's noise pipeline, FTF's route) rejected: aquifers own water (the strand/leak class), 3D sampling cost at y 1024, mixins into vanilla internals. Option 3 (Java realises from map files) rejected: the column rule exists twice, so the viewer drifts.
- scope: chunk generation alternatives

---

# B. ASSUMED (proposals; not locked)

## DEC-A01: Rust engine as library plus CLI
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Engine: Rust core, Java mod")
- status: locked (Decided) — user-confirmed in the 2026-11-17/18 brainstorm conversation; promoted at ingest approval, 2026-11-18 (user wants to learn Rust; DEC-03/DEC-06 presuppose it)
- decision: Rust engine as library plus CLI; input `(seed, k)`, output per-continent map files. User reasons: wants to learn Rust, expects speed and memory gains. Algorithm choice (priority-flood, FastScape-style implicit erosion) and parallelism matter more than language. The file format is the boundary between engine, viewer and mod, so the engine language could be swapped.
- scope: engine language and interface

## DEC-A02: JNI via the `jni` crate (not FFM)
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Engine"); docs/research/2026-11-17-resources-crates-and-datasets.md (A1)
- status: locked (Decided) — user-confirmed in the 2026-11-17/18 brainstorm conversation; promoted at ingest approval, 2026-11-18
- decision: Use JNI (a `long` handle plus primitive arrays) because the target pack is 1.21.1 / NeoForge / Java 21 where FFM is not final; FFM only becomes an option on 26.1+ (Java 25). A Rust panic crashes the JVM, so use `catch_unwind` at the boundary.
- scope: Java/Rust boundary

## DEC-A03: Thin Java mod; map files read by the mod at chunk time (partly superseded)
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Engine" proposal); docs/brainstorm/2026-11-17-origin.md
- status: proposed (Assumed); the "mod reads files at chunk time" part is superseded by DEC-06
- decision: Java mod stays thin. Original proposal had it call the engine once per continent and read files at chunk time; DEC-06 replaces chunk-time file reading with batched per-chunk JNI column calls. The versioned map-file format remains the engine/viewer/cache boundary.
- scope: Java mod responsibilities

## DEC-A04: Loader and version NeoForge 1.21.1; Fabric not needed
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Mod compatibility", "my call"); docs/vision/2026-11-17-tethys-vision-v0.1.md (header "Initial Target: NeoForge 1.21.1")
- status: locked (Decided) — user-confirmed in the 2026-11-17/18 brainstorm conversation; promoted at ingest approval, 2026-11-18; target is the user's F&F Terra pack
- decision: Target NeoForge 1.21.1 (Java 21), matching the F&F Terra pack. Fabric is not needed for now.
- scope: loader, Minecraft version

## DEC-A05: Build the engine in Rust from permissive parts
- source: docs/research/2026-11-17-rust-world-engine-findings.md (section 2, Recommendation)
- status: proposed (Assumed); research recommendation, awaiting user review ("first pass, ready for review")
- decision: Nothing can be adopted whole. Build on: oxscape (MIT/Apache; grid, flow ordering, parallel contour scheduling, priority-flood, implicit stream-power Newton solver; depend on pinned crates behind a thin adapter, vendor if upstream stalls); own code from Cordonnier et al. 2019 and Barnes et al. 2014 (lake-aware routing with recorded lake id/level/outlet and "no erosion below a lake's water level"); Landlab ports (MIT; SPACE sediment, Lithology/LithoLayers strata); fastlem approach (MPL-2.0; steady-state solver for fast first pass and previews); vnovak404/worldgen for viewer pattern and grid/RNG conventions. GPL-3 projects (Veloren worldgen, fastscapelib, Badlands/goSPL, RichDEM) are design references only; read papers, not code. Open option noted by research (not assumed): if Tethys were GPL-3, Veloren erosion.rs and fastscapelib could be forked; that is a licensing decision for the user.
- scope: engine implementation sourcing, licensing

## DEC-A06: Viewer stack: local axum web server, htmx + plain CSS, Leaflet/canvas map, three.js 3D
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Viewer stack (proposal)")
- status: locked (Decided) — user-confirmed in the 2026-11-17/18 brainstorm conversation; promoted at ingest approval, 2026-11-18 (user approved the local-server + htmx + canvas pick, and asked for heat maps and a blocky Minecraft-style 3D view); supersedes the earlier "likely Rust + egui" line
- decision: Start as a local Rust web server (axum) linking the engine as a library; Tauri wrapping later is optional. Frontend: vendored htmx plus plain CSS (stage list, parameter sliders, rerun-from-stage button, per-cell inspector returning HTML fragments; no build step). Map canvas: Leaflet with `CRS.Simple` (or about 150 lines of canvas JS) over PNG layer tiles rendered by Rust, downhill-trace overlay, before/after swipe. Heat maps for any scalar layer (perceptual/diverging colour maps, adjustable range, log scale for flow, difference maps A minus B, check overlays, hillshade base with NW sun at 45 degrees). 3D view: blocky Minecraft-style voxels with vendored three.js and greedy-meshed columns; continent zoom 16-32 blocks per voxel, region zoom 8 blocks, block zoom true 1:1 for about 512x512 blocks. The same Rust rendering code gives the CLI headless PNG dumps.
- scope: viewer technology, views, heat maps, 3D

## DEC-A07: Rejected for now: egui viewer; Tauri-first
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Viewer stack", "Rejected for now")
- status: proposed (Rejected for now)
- decision: egui rejected for now (all-Rust but weaker layout and comparison UI); Tauri first rejected for now (adds packaging and IPC before they buy anything). Note RESOURCES A5 still lists `egui`/`eframe` as "Native viewer" and A1 mentions a flame view "inside the egui viewer"; those rows are stale relative to this proposal.
- scope: viewer technology alternatives

## DEC-A08: Engine works in real units (metres); build height is a chunk-time setting
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Height"); docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Not building just for the POC")
- status: proposed (Assumed)
- decision: Engine simulates in metres; mapping to build height occurs at chunk time, so build height is a setting not baked into the simulation.
- scope: units, vertical scale

## DEC-A09: Stratigraphic column per region for rock layers
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Rock layers")
- status: requirement locked (Decided: proper rock strata, user-confirmed in the 2026-11-17/18 brainstorm conversation; promoted at ingest approval, 2026-11-18); the storage mechanism below stays proposed (Assumed)
- decision: Store an ordered stack of rock types and thicknesses per region, plus per-cell deformation (tilt/fold near ranges, offsets at faults): 2D maps plus a small table, not a full 3D voxel store. Erosion uses the hardness of the layer exposed at the surface. At chunk time, block = layer at depth (surface height minus y), mapped to stone types. Column carries rock type so karst can be added later.
- scope: geology data model, erosion hardness, chunk-time materials

## DEC-A10: Mod compatibility via vanilla biomes, tags and pipelines
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Mod compatibility")
- status: proposed (Assumed); partly reinforced by DEC-06 (vanilla features/structures/carvers)
- decision: Use vanilla biomes and biome tags and the vanilla feature/structure pipeline; report accurate base heights; give rivers, lakes and estuaries river/ocean-type biomes so water-excluding structures keep off them. Structure terrain adaptation (beardifier) can dig through or dam a river and needs a policy and a test. Ocean world: spawn on land, strongholds on continents (Portolan Tweaks does this), ocean structures fine as-is. LOD mods (Distant Horizons, Voxy) benefit from cheap map-driven generation.
- scope: mod compatibility, structures, biomes

## DEC-A11: Simulated climate mapped to the six vanilla multi-noise parameters
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Biomes"); consistent with DEC-06
- status: proposed (Assumed) for the mapping details; `MultiNoiseBiomeSource` is part of DEC-06 (Decided); riparian green corridors along rivers are locked (Decided) — user-confirmed in the 2026-11-17/18 brainstorm conversation; promoted at ingest approval, 2026-11-18
- decision: Engine outputs maps of temperature (latitude, height, ocean currents), humidity/vegetation (rain, rain shadow, river and lake moisture), continentalness (distance to coast, sea depth), erosion (relief and slope), weirdness/peaks-valleys (local height against valley floor) and depth. River corridors write "valley" values so vanilla picks river/frozen river; corridor width scales with discharge; streams narrower than vanilla's 4-block biome resolution stay in the surrounding biome. Riparian corridors (confirmed by user, "like the fertile shores of the Nile") raise humidity in a band along rivers. A minimal override layer only where the vanilla table cannot express the answer (lakes, delta/estuary transitions, fjord walls). TerraBlender (and so Regions Unexplored) is expected to hook the lookup without per-biome mappings; this needs an early spike (see conflict report).
- scope: biome selection, river biomes, riparian bands

## DEC-A12: Caves: vanilla-style for POC with water-safety mask; geology-aware later
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Caves (proposal)")
- status: proposed (Assumed); the "aquifers" item is overridden by DEC-06 (no vanilla aquifers)
- decision: POC keeps vanilla-style caves (noise caves, carvers) at chunk time and adds a water-safety mask from the maps (no caves within N blocks under sea, lake or river beds). Later: karst networks in limestone, lava tubes on volcanic islands, sea caves, spring caves where rivers start on flat land. Caves are low priority (user). Custom caves are out of POC scope (DEC-05).
- scope: caves

## DEC-A13: Emergence rules: no scene-specific code, no cherry-picked seed, new features as new stages
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (sections "Not building just for the POC" and "Codex vision doc v0.1: review notes")
- status: proposed (Assumed); responds to a user concern, rules are proposed
- decision: Nothing may know about "fjord" or "delta"; scenes emerge from processes, seed and climate band and are found by seed, not authored. Judge across many seeds (scene A wherever a cold, wet, mountainous coast occurs; scene C wherever a large humid lowland drains to the sea). Later features (karst, dunes, volcanoes) slot in as new stages or layers without changing existing ones; landforms are attribute layers, not a closed enum. The hundreds-entry landform library should mostly emerge from a few processes (uplift, stream-power erosion plus sediment, hillslope, glacial carving, sea-level change, lake filling); only a short list gets specialised generators later (dunes, karst, reefs, volcanoes).
- scope: scope control, landform strategy

## DEC-A14: Built for real from day one vs allowed to be simple
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Not building just for the POC")
- status: proposed (Assumed)
- decision: Built for real from day one: versioned map-file format; stage contract (named inputs and outputs, each saved); determinism discipline; jittered continent grid (POC runs it 3x3 even if only one continent is inspected); JNI plus Sable-style packaging; metres as engine unit; climate-to-MC-parameter adapter; rock-column structure. Allowed simple and replaced later: algorithm inside a stage, parameter values, viewer polish, chunk-time surface detail.
- scope: POC vs production boundary

## DEC-A15: AI co-working and review tooling
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Built for AI co-working and review (user requirement)")
- status: locked (Decided) — user-confirmed in the 2026-11-17/18 brainstorm conversation; promoted at ingest approval, 2026-11-18 (every view must be cleanly ingestable by AI); exact command names remain builder's choice
- decision: One render core, two front doors (CLI and viewer call the same Rust functions). Example CLI `tethys render --seed S --k K --stage erosion --layer flow --out dir/` produces PNG with legend burned in plus JSON sidecar. Addressable views (URL or CLI naming seed, k, stage, layer, parameters). Content negotiation (HTML for people, JSON for agents). `layers.json` catalogue. `tethys report` (report.md plus images about 1024 px, per-layer stats, feature inventories, counted checks). `tethys diff runA runB`. Headless 3D snapshots with named camera presets (Playwright). Schema-versioned formats. MCP server later and optional; CLI first.
- scope: tooling, reporting, agent interface

## DEC-A16: Islands model
- source: docs/brainstorm/2026-11-17-origin.md (section "Islands (added by the user)")
- status: proposed (Assumed); user-originated but not tagged decided
- decision: Open-ocean islands (volcanic chains, atolls) are small closed landmasses; a 1k-squared island is cheap enough to simulate on demand, possibly synchronously. Shelf islands share a continent's seabed and drainage and are simulated with their parent continent.
- scope: islands

## DEC-A17: Reuse from FreeTerraForged
- source: docs/brainstorm/2026-11-17-origin.md (section "Reusable from FTF"); docs/research/2026-11-17-rust-world-engine-findings.md (G10)
- status: proposed (Assumed); written for a Java POC and partly overtaken by DEC-06 and the Rust direction
- decision: Candidate reuse: FTF noise and terrain types as starting height or uplift; biome/surface pipeline; strand and leak gates from rolling-highlands phase 12-3x as the validation checker. Under the Rust direction and DEC-06 (vanilla MultiNoiseBiomeSource, Rust column fill), only the leak/strand gate logic survives as a clearly useful reuse (as the reference for the leak checker, FINDINGS G10); reuse of FTF Java noise or the biome/surface pipeline would require porting and is not assumed.
- scope: reuse of FTF assets

## DEC-A18: Reference datasets as calibration targets, not inputs
- source: docs/research/2026-11-17-resources-crates-and-datasets.md (Part B intro)
- status: proposed (Assumed)
- decision: Real datasets are calibration targets. A small set of metrics (hypsometry, channel concavity, Hack's law, Strahler bifurcation, drainage density, lake size-frequency, outlet spacing, coastline fractal dimension, shelf width, river long profiles, climate class vs latitude) is computed from real data and from Tethys output with the same Rust code and compared in the viewer. Derived statistics (small JSON) are stored in the repo; raw downloads go in a git-ignored cache. Datasets are dev tools only, never shipped.
- scope: validation, realism metrics

## DEC-A19: Determinism rules for byte-identical output across the 6 targets
- source: docs/research/2026-11-17-rust-world-engine-findings.md (G9); docs/research/2026-11-17-resources-crates-and-datasets.md (A1, A7)
- status: proposed (Assumed); research-derived rules, partly (E) estimates
- decision: No fast-math; pure-Rust `libm` for `pow`/`exp`/`ln` instead of platform libm; fixed-order reductions (no rayon float `sum` in arbitrary order); ordered maps only (e.g. `indexmap`, never iterate `HashMap` into output); pinned RNG algorithm (SplitMix64/xoshiro or ChaCha, never `StdRng`); avoid FMA; break sort ties by cell index; test by hashing every stage file on all targets in CI (blake3). Detail on which crate to use is in constraints.md.
- scope: determinism

## DEC-A20: Speed strategy at 1M-4M cells
- source: docs/research/2026-11-17-rust-world-engine-findings.md (G8, "Speed budget")
- status: proposed (Assumed); estimates, no measurements
- decision: Do not time-step to equilibrium at full resolution. Use steady-state/analytical stream power (Steer 2021; Tzathas et al. 2024), coarse-to-fine (solve at 2k-squared, refine at 8k for few steps), and parallel level scheduling.
- scope: performance approach

---

## DEC-08: POC speed check is measure-first
- source: ingest approval, 2026-11-18 (user answer resolving INGEST-CONFLICTS warning 3)
- status: locked (Decided)
- decision: The POC records wall-clock time and peak memory for one continent at 4k, 8k and 16k (cores used noted) with no pass threshold. The target is set after the first engine phase, from measurements.
- scope: performance check

---

# C. DEFERRED

## DEC-D01: Structure compatibility work, LOD mods and structure terrain adaptation policy
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (sections "Mod compatibility", "POC goal")
- status: proposed (Deferred); POC explicitly has "no structures and no compatibility work yet"
- decision: Compatibility test against the F&F Terra pack (409 jars), the beardifier policy, slope-limited structure placement and Distant Horizons/Voxy behaviour are deferred beyond the POC.
- scope: compatibility

## DEC-D02: Build height above y 1024
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (section "Height")
- status: proposed (Deferred); "can rise later if performance allows"
- decision: Deferred. Costs noted: more chunk sections (memory, lighting, saving), Distant Horizons load, mods that assume 320.
- scope: height

## DEC-D03: FFM instead of JNI, Fabric support, Tauri wrapper, MCP server
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md
- status: proposed (Deferred)
- decision: FFM only on 26.1+ (Java 25); Fabric "not needed for now"; Tauri wrapping later and optional; MCP server later and optional.
- scope: platform and tooling extensions

## DEC-D04: Landform families beyond the POC; geology-aware caves; far-terrain; compatibility API
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (POC out-of-scope list); docs/vision/2026-11-17-tethys-vision-v0.1.md (sections 51-53)
- status: proposed (Deferred); vision phases are "a possible order of exploration, not commitments or a finalized roadmap"
- decision: Karst, dunes, volcanoes, reefs, periglacial landforms, plateaus (Example B), desert basins (Example D), tropical karst (Example E), custom caves, far-terrain rendering, modding API, configurable planetary properties are deferred.
- scope: long-term scope

## DEC-D05: Research next step: build and run oxscape and fastlem for measured speed
- source: docs/research/2026-11-17-rust-world-engine-findings.md ("Next step (needs your approval)")
- status: proposed (Deferred); requires user approval before running third-party code
- decision: Proposed runs of oxscape erosion at 1024-squared and 2048-squared and fastlem `terrain_generation` at about 1M sites, in a cloud workspace, to replace "not stated" speeds with measured values.
- scope: research verification

---

# D. VISION ITEMS RESOLVED BY DECISIONS (recorded as resolved, not as conflicts)

- VISION "finite, effectively unbounded, or planetary regions?" and "one primary continent vs several vs archipelagos?" resolved by DEC-01 (endless ocean, finite continents on a jittered grid, island path DEC-A16).
- VISION seamless generation (section 46) and "Planetary" scale tier resolved by DEC-01 (closed continents, ocean between, per-continent climate band).
- VISION "how much precomputed vs on exploration" resolved for continents by DEC-01 (simulate whole continent in background near the player, save coarse maps).
- VISION "how geographic compression / height" resolved for POC by DEC-04 (y 1024) and DEC-A08 (metres, mapping at chunk time); compression ratio remains open (see context.md open questions).
- VISION "ecological regions to biomes" resolved by DEC-06 plus DEC-A11.
- VISION loader/version resolved by DEC-A04 (Assumed; vision header already says NeoForge 1.21.1).
- VISION "terrain realization: three-dimensional density functions, SDFs" resolved against by DEC-06/DEC-07 (Rust column fill, no vanilla noise pipeline).
- VISION early-exploration phase 1 "continental atlas" with no water resolved by DEC-05 (POC includes erosion, lakes and sea level, per ENGINE review notes).
- VISION viewer ("standalone atlas viewer could be extremely valuable") resolved by DEC-05 (viewer is a POC demonstration) and DEC-A06.
- VISION minecraft-as-consumer separation (section 37) aligns with DEC-06 and DEC-A01.
