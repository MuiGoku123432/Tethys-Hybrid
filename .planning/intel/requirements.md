# Requirements (synthesized intel)

Provenance note: there are no PRDs in this ingest set (all six docs classified DOC), so there are no formal requirements with acceptance criteria. The entries below are the requirement-like statements the sources explicitly attribute to the user ("user requirement", "user wants", "user request") or define as POC success criteria, extracted without embellishment. `gsd-roadmapper` should treat them as candidate requirements. Decision status follows decisions.md (Decided / Assumed). Where a source gives no acceptance wording, `acceptance:` is marked absent.

Short paths: ORIGIN = docs/brainstorm/2026-11-17-origin.md; ENGINE = docs/brainstorm/2026-11-17-engine-and-poc-criteria.md; VISION = docs/vision/2026-11-17-tethys-vision-v0.1.md; RESOURCES = docs/research/2026-11-17-resources-crates-and-datasets.md; SEARCH = docs/research/2026-11-17-rust-world-engine-search.md.

---

## REQ-poc-looks-right
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("What the POC works means (draft)", criterion 1; "POC goal (decided)")
- description: The POC output looks like what was meant: coasts, rivers, lakes, ranges and biomes read as real. Failure areas FTF could not fix: coastlines, bays, archipelagos, rivers, fjords, deltas, estuaries, lakes, biome placement, range of geography types, scale, overall feel.
- acceptance: Scene A (glaciated fjord coast) and Scene C (river basin to sea with lakes and delta/estuary) are produced by one simulated continent (about 8k blocks) and are judged across many seeds, not one cherry-picked seed. RESOURCES Part B metrics (hypsometry, Hack's law, Strahler ratio, lake size-frequency, coastline fractal dimension etc.) give "looks real" a number (Assumed, DEC-A18). Feel itself cannot be judged on a map; some in-world walking is needed eventually.
- scope: POC realism; status Decided (DEC-05) for the goal, Assumed for metrics

## REQ-poc-traceable
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("What the POC works means (draft)", criterion 2)
- description: Weirdness can be traced. Each stage's output is saved.
- acceptance: The viewer can step through the stages, click a cell to see its values at every stage, and follow water downhill from any cell.
- scope: POC debuggability; viewer; status Decided as part of DEC-05 demonstration (1)

## REQ-poc-fixable
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("What the POC works means (draft)", criterion 3)
- description: Weirdness can be fixed by changing a stage rather than special-case patching.
- acceptance: Change one stage's parameters, rerun from that stage, and compare before/after. If fixes have to be special-case patches, the POC has failed.
- scope: POC iteration loop; stage contract; status Assumed (draft criterion)

## REQ-poc-counted-checks
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("What the POC works means (draft)", criterion 4); docs/brainstorm/2026-11-17-origin.md ("Proposed proof of concept")
- description: Counted checks must pass for the POC.
- acceptance: 0 leaking rivers; every river ends at the sea or a lake (terminal salt lakes/playas in closed basins count); same `(seed, k)` gives byte-identical files in any visit order; time and peak memory reported at 4k / 8k / 16k. Origin proposed target: under about 30 s for 8k on one core (see conflict report: target ambiguity). Origin also proposes a 3x3 grid determinism and order-independence check (shuffled order gives same hashes).
- scope: POC verification; status Decided that checks must pass (DEC-05), Assumed for thresholds

## REQ-poc-pregen-speed
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("What the POC works means (draft)", criterion 5)
- description: Pregen speed measured once chunk generation exists.
- acceptance: Time a fixed area with Chunky; compare Tethys against vanilla and FTF at the same settings; report land chunks and ocean chunks separately; report the one-off continent simulation time separately.
- scope: performance; status Assumed

## REQ-poc-in-game-slice
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("POC goal (decided)")
- description: A small in-game slice where Minecraft builds chunks from the maps.
- acceptance: Terrain up to y 1024, water, rock layers, vanilla biomes chosen from the climate parameters; no structures and no compatibility work yet. POC biome checks (draft): river biomes cover the simulated river corridors; RU biomes appear in a TerraBlender pack; no ocean biomes inland except by deliberate choice.
- scope: POC Minecraft integration; status Decided (DEC-05)

## REQ-geography-first
- source: docs/vision/2026-11-17-tethys-vision-v0.1.md (sections 2, 3, 17 "Principles to Preserve")
- description: Generate diverse, coherent, scientifically plausible fictional continents through interacting geology, tectonics, climate, hydrology, erosion and ecology. Noise is a tool for detail, not the explanation for major landforms. Fictional geography only (not Earth reproduction), deterministic and seed-based.
- acceptance: absent (vision gives principles, not measurable criteria). Standard stated: "believable geographical relationships, not ... every individual process simulated at full scientific fidelity".
- scope: project intent; status Assumed (vision is exploratory), weighted heavily for intent

## REQ-rivers-lakes-coasts
- source: docs/brainstorm/2026-11-17-origin.md (Portolan "river rules worth stealing"); docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Land-water features")
- description: Rivers are only cut into the land, never raised to the water; a lake sets the water level of any river passing through it; rivers that start on flat land emerge from a spring cave; a checker walks every river and counts leaks. Engine must support rias/estuaries/drowned archipelagos (erode at low sea level then raise it), fjords (cold-climate carving pass), bays/headlands (rock hardness in coastal erosion), deltas (sediment carry and deposit), lakes (fill to lowest outlet, record outlet height), volcanic archipelagos (open-ocean island path).
- acceptance: leak count 0 over all river blocks (Portolan reports 0 of more than 100k blocks) via the checker; other items absent.
- scope: hydrology, coasts; status Assumed

## REQ-rock-strata
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Rock layers (user wants proper strata...)")
- description: Proper rock strata that match the shape of the land; hard bands form cliffs, headlands and waterfalls, soft bands form bays and valleys.
- acceptance: absent. Rock layers are in the POC in-game slice (DEC-05).
- scope: geology; status Decided that POC includes rock layers, mechanism Assumed (DEC-A09)

## REQ-build-height
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Height (user wants much larger heights, huge ranges)")
- description: Much larger heights and huge ranges than vanilla (-64..320).
- acceptance: POC build top about y 1024 (Decided, DEC-04). Reference: Portolan -64..2031; dimension type allows up to 4064 total.
- scope: height

## REQ-biomes-from-climate
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Biomes: simulated climate into Minecraft's climate parameters (user's direction)")
- description: Simulate climate, map it onto Minecraft's climate system, let biomes be chosen from that. River biomes and corridors need explicit thought; riparian green corridors confirmed by user.
- acceptance: POC checks listed under REQ-poc-in-game-slice.
- scope: biomes; status Decided for MultiNoiseBiomeSource route (DEC-06), mapping details Assumed (DEC-A11)

## REQ-mod-compat
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Mod compatibility (user requirement: play nice with structure mods etc.)")
- description: Play nicely with structure mods and other worldgen mods; the F&F Terra pack (409 jars, mod list `../FnFFoodAndSurvival/evidence/m10-installed-mods.json`) is the compatibility test set. Tethys replaces FTF custom in the overworld.
- acceptance: absent. Deferred beyond POC (DEC-D01).
- scope: compatibility

## REQ-ai-co-working
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Built for AI co-working and review (user requirement)")
- description: Every human view has a machine-readable twin; an agent can produce, read and compare anything the user can see with no browser needed.
- acceptance: absent as measurable criteria; design in DEC-A15 (CLI render with PNG + JSON sidecar, addressable views, content negotiation, layers.json, tethys report, tethys diff, schema-versioned formats).
- scope: tooling

## REQ-viewer-heatmaps-3d
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Viewer stack": "Heat maps (user request)", "3D view (user request)")
- description: Any scalar layer can be shown colour-mapped with a legend (height, slope, flow, erosion depth, sediment, temperature, rain, rock hardness, each MC climate parameter), including difference maps and check overlays; a blocky Minecraft-style voxel 3D view with continent, region and block zoom levels.
- acceptance: absent beyond the described capabilities (see DEC-A06).
- scope: viewer

## REQ-engine-must-haves
- source: docs/research/2026-11-17-rust-world-engine-search.md ("What we're looking for")
- description: Evaluation criteria for candidate engines, restated as engine needs: (1) deterministic output from a seed, identical across runs and machines; (2) bounded domain draining to its own coast; (3) real implicit stream-power erosion, not noise plus blur; (4) hydrology that keeps lakes (depressions filled to an outlet and recorded; every river reaches sea or lake, no leaks); (5) headless library/CLI, about 1M cells (8k continent at 8 blocks per cell) in under about 30 s on a desktop, about 4M cells feasible; (6) licence allowing use in a distributed Minecraft mod. Strong pluses: sediment, sea-level change, glacial carving, rock hardness/strata, climate with rain shadow, plate/uplift model, per-stage outputs, viewer, tests/benchmarks. Disqualifiers: per-point noise only; GPU-only; non-permissive licence (note, do not discard; usable as algorithm reference).
- acceptance: speed criterion "under about 30 s for about 1M cells on a desktop" (SEARCH) vs "8k on one core" (ORIGIN); see conflict report.
- scope: engine selection and requirements; status Assumed
