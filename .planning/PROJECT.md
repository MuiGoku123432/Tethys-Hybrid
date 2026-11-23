# Tethys

## What This Is

Tethys is a personal world-generation project for Minecraft Java Edition (NeoForge 1.21.1, Java 21). A Rust engine (library plus CLI) simulates whole fictional continents from a seed: uplift, rock strata, erosion with lakes, climate, glaciation, sea-level change and sediment. A thin Java mod then builds Minecraft chunks from that simulation through JNI. A local viewer shows every simulation stage so the result can be inspected, traced and tuned.

It is built by one developer (the user) with Claude as implementer, targeting the user's F&F Terra pack, where it would replace FreeTerraForged in the overworld.

The central question: *what if Minecraft generated not just terrain, but the geographical systems responsible for that terrain?*

## Core Value

Geography first, terrain second: a seed becomes a whole continent whose coasts, rivers, lakes and climate are consequences of simulated processes, and what the viewer inspects is exactly what Minecraft builds.

## Vision (overarching goal)

Source: `docs/vision/2026-11-17-tethys-vision-v0.1.md`. It is weighted for intent, principles, goals, non-goals and long-term scope, and it never overrides the Decided items below. It describes itself as exploratory, so its open questions are resolved here only where a brainstorm decision already settled them.

**Mission.** Diverse, coherent, scientifically plausible fictional continents, produced by the interaction of geology, tectonics, climate, hydrology, erosion and ecology. Landscapes should feel part of one connected world, show recognisable geological character, have rivers, mountains, valleys and coasts that relate logically, reflect both present conditions and past events, and stay compelling to explore and build in. Generation is deterministic and seed-based.

**Identity.** Tethys does not compete on taller mountains, bigger rivers or more biomes. Its identity is the relationships between features: a desert that makes sense beside its mountains and climate, a river that belongs to its basin, a fjord that belongs to its glaciated terrain. Earth, especially the Americas, is a library of analogues, never a template to copy.

**Standard.** Believable geographical relationships, not every process simulated at full scientific fidelity. Noise is a tool for variation, roughness and minor shoreline complexity. It is never the reason a major range or coast exists.

**Explicit non-goals.** Not a one-to-one Earth recreation. Not a perfect Earth simulator. Not reproduction of real landmasses.

**Player experience goal.** Exploration should feel geographical: follow a river from an alpine lake to an estuary or delta, sail a fjord coast, cross a rain-shadow steppe. Beauty and playability matter as much as plausibility.

### Principles to preserve

1. The world is geographically coherent: major landforms belong to recognisable regional and continental systems.
2. Terrain has an explanation: geology, climate, hydrology, erosion or history.
3. Geography is interconnected: mountains shape climate, climate shapes water, water shapes erosion and ecosystems.
4. Geological history matters ("geological memory").
5. Science guides, and does not needlessly constrain, creativity.
6. Small details inherit meaning from larger geography.
7. Visual beauty and exploration remain essential.
8. The system stays extensible: new landforms, regions and processes arrive as new stages or layers without changing existing ones.

### Working rules for the POC (DEC-A13, DEC-A14; the user does not want throwaway work)

- The POC is the first real slice, not a prototype to discard. These are built for real from day one: the versioned map-file format, the stage contract, determinism discipline, the jittered continent grid (run 3x3), JNI plus Sable-style packaging, metres as the engine unit, the climate-to-Minecraft-parameter adapter, and the rock-column structure.
- Allowed to be simple and replaced later: the algorithm inside a stage, parameter values, viewer polish, chunk-time surface detail.
- No scene-specific code. Nothing may know about "fjord" or "delta". Scenes emerge from processes, seed and climate band, and are found by seed, not authored.
- No cherry-picked seed. Judge across many seeds.
- Landforms are attribute layers, not a closed enum. The landform library should mostly emerge from a few processes (uplift, stream-power erosion plus sediment, hillslope, glacial carving, sea-level change, lake filling).

## Current Milestone: v1.0 POC

**Success metric (developer-facing, DEC-05, DEC-08).** One continent of about 8k blocks, simulated whole, produces Scene A (glaciated fjord coast) and Scene C (river basin to delta or estuary). Both are found by seed with no scene-specific code. They are shown in the viewer stage by stage (per-cell inspection, downhill trace, heat maps, blocky 3D). The counted checks pass:

- 0 leaking rivers.
- Every river ends at the sea or a lake, including terminal lakes in closed basins.
- Byte-identical files in any visit order on a 3x3 grid of continents.
- Wall-clock time and peak memory recorded at 4k, 8k and 16k, with no pass threshold.

A small in-game slice on NeoForge 1.21.1 builds chunks from the Rust column function: terrain to y 1024, water, rock layers, and vanilla biomes chosen from climate parameters.

**Target runtime.** Rust engine (library plus CLI, JNI via the `jni` crate, Sable-style native packaging, needed only where the world is generated) plus a NeoForge 1.21.1 / Java 21 mod for the user's F&F Terra pack.

## Requirements

Full list with IDs, categories and phase traceability: `.planning/REQUIREMENTS.md` (46 v1 requirements, 6 phases).

### Validated

- ✓ A deterministic, staged Rust engine turns `(seed, k)` into a closed continent on a jittered grid, with versioned map files and byte-identical output in any visit order. — Phase 1 (ENG-01..07; 117 tests, check-determinism 0 differences)
- ✓ A native Rust desktop viewer (`tethys-viewer`, egui/eframe 0.37) is the human-facing UI: stage/layer stepping, pan/zoom, heat-map controls, cell inspector, parameter overrides and copyable agent URL / render command, all through the shared `tethys-render` core; `tethys serve` remains the JSON + PNG agent twin. — Phase 01.1 (UAT 10/10, security 17/17 closed)
- ✓ The continental base (outline, plates, crust types, mountain belts) is research-grounded and plausible enough to carry into erosion: belts curve, taper and branch; no unexplained interior ocean; a continuous margin. — emerged at Phase 1 UAT, Phase 01.2 — Phase 01.2 (refines ENG-03..07; UAT passed 2026-11-21, to be re-judged in game in Phase 2 and after erosion in Phase 3)

### Active

- [ ] Rivers, lakes, coasts, deltas and fjords emerge from erosion with recorded lakes, sea-level change, sediment and glacial carving, and pass the counted checks.
- [ ] Simulated climate maps onto Minecraft's six climate parameters, with riparian corridors, and vanilla biomes are chosen from it.
- [ ] A local viewer and a CLI show every stage with machine-readable twins, so a human or an agent can inspect, trace, tune and compare. (Phase 1 delivered stage view, heat maps, inspector and JSON twins (VWR-01..04); Phase 01.1 moved the human-facing UI to the native `tethys-viewer`; trace/tune/compare come in Phase 3.)
- [ ] A NeoForge 1.21.1 slice builds chunks from the Rust column function through a Sable-style packaged native (terrain to y 1024, explicit water, rock layers).
- [ ] Time and peak memory at 4k/8k/16k, and pregen speed, are measured and recorded (measure first, thresholds later).

### Out of Scope (for v1.0 POC)

- Karst, dunes, volcanoes, reefs, periglacial landforms, custom caves, plateaus (Example B), desert basins (Example D), oxbow-level river detail — Decided out of POC scope (DEC-05).
- Structures, structure terrain adaptation (beardifier policy), compatibility testing against the 409-jar F&F Terra pack, LOD mods (Distant Horizons, Voxy) — "no structures and no compatibility work yet" (DEC-05, DEC-D01).
- Build height above y 1024 — Deferred (DEC-D02); engine works in metres so height stays a chunk-time setting.
- Background, on-demand continent simulation when a player nears a coast — see Key Decisions (assumed outside POC acceptance; the slice simulates or loads a continent on first need).
- Open-ocean islands (volcanic chains, atolls) — Assumed design only (DEC-A16); shelf islands and skerries are simulated with their parent continent.
- Realism metrics against real datasets (hypsometry, Hack's law, Strahler ratio and so on) — Assumed calibration idea (DEC-A18); not in the DEC-05 demonstration.
- FFM, Fabric, Tauri wrapper, MCP server, modding API — Deferred (DEC-D03, DEC-D04).

## Context

- **Why not FreeTerraForged.** FTF builds height point by point from noise, so it never sees a whole drainage basin. The user describes "a fundamental fight" between the terrain they wanted and what the mod produced: coastlines, bays, archipelagos, rivers, fjords, deltas, estuaries, lakes, biome placement, range of geography types, scale and overall feel. Simulating an entire basin needs a bounded domain, hence finite continents in an endless ocean.
- **Inspiration.** Portolan (closed alpha): one finite continent, nine-stage generation, river rules worth copying (cut into land only, lakes set river level, leak checker). ReTerraForged for feel. WorldEngine for staged environmental modelling. Portolan is reference only.
- **Research (all in `docs/research/`).** No candidate engine is adoptable whole. oxscape (MIT/Apache) is the best base for grid, flow ordering, priority-flood and an implicit stream-power solver, but its erosion path does not record lakes and has no coast mask. Veloren worldgen and fastscapelib are GPL-3 and are design references only. Landlab (MIT) supplies SPACE sediment and Lithology ideas to port. Algorithms to implement: Cordonnier et al. 2019 and Barnes et al. 2014 for lakes, Braun and Willett 2013 for implicit stream power, Smith and Barstad 2004 for orographic rain. All speeds are estimates; no measurements exist yet.
- **Reference code.** `vnovak404/worldgen` is cloned at `~/repos/mine/rustApps/worldgen-reference/` (not adopted, no LICENSE file). Borrow only the viewer pattern, `Grid<T>`, splitmix hashing, per-stage timings and rayon use.
- **Test pack.** The F&F Terra pack (1.21.1 / NeoForge / Java 21, 409 jars; mod list at `../FnFFoodAndSurvival/evidence/m10-installed-mods.json`). Worldgen-relevant mods: TerraBlender, Regions Unexplored, YUNG's suite, CTOV, Create Structures Arise, Distant Horizons, Chunky, Create Aeronautics on Sable.
- **Scale.** Maps at about 8 blocks per cell. An 8k continent is about 1M cells; 16k is about 4M. Vanilla biome resolution is 4 blocks. At 8 blocks per cell, fjords, estuary channels and islets are only a few cells wide, so the maps can be right while the blocks are wrong.
- **Source documents.** `docs/brainstorm/` (origin, engine and POC criteria), `docs/research/` (engine search and findings, crates and datasets), `docs/vision/` (vision v0.1). Synthesised intel is in `.planning/intel/`; ingest conflicts are in `.planning/INGEST-CONFLICTS.md` (0 blockers, 3 warnings, all addressed below).

## Constraints

- **Platform**: NeoForge 1.21.1, Java 21; JNI via the `jni` crate because FFM is not final on this stack (FFM only on 26.1+ / Java 25). A Rust panic crashes the JVM, so `catch_unwind` at the boundary and typed errors mapped to Java exceptions.
- **Packaging**: Sable-style, six targets ({mac, linux, windows} x {x86_64, aarch64}), Docker cross-builds (`cargo zigbuild` / `cargo xwin` in the prior art) on a pinned toolchain, one compressed archive in the jar, extracted and loaded at startup. Rust is needed only where the world is generated.
- **Determinism**: same `(seed, k)` gives byte-identical files in any visit order and across the six targets. Rules: no fast-math, pure-Rust `libm` for pow/exp/ln, fixed-order reductions (no rayon float `sum` in arbitrary order), ordered maps only, pinned RNG (never `StdRng`), no FMA, ties broken by cell index, CI hashes every stage file on all targets (blake3).
- **Licensing**: anything shipped in natives must be MIT, Apache-2.0, BSD, ISC, Zlib or CC0; MPL-2.0 only if files stay unmodified or modified ones are published; avoid LGPL and GPL. GPL-3 projects are algorithm references only. Dataset-ingest crates are dev tools and never shipped.
- **Height**: POC build top about y 1024 (vanilla is -64..320; dimension type allows up to 4064 total). Taller costs chunk sections, lighting, Distant Horizons load, and breaks mods that assume 320.
- **Engineering policy (GSD Lean, iterative-delivery)**: vertical slices, smallest useful increments, no speculative scope, Gortex reuse check before new symbols, proportional tests. New dependencies, design patterns and architectural layers need developer confirmation. The stack named in the locked decisions (Rust, `jni`, axum, eframe/egui, three.js) is authorised; htmx and Leaflet were removed with the browser page in Phase 01.1; crates listed in the research docs (oxscape, rayon, `libm`, and so on) are candidates, not pre-approved, and are confirmed at plan time. Deferred items never become requirements without an explicit decision.
- **Dataset licences**: raw reference datasets (HydroSHEDS, Copernicus DEM and others) go in a git-ignored cache; only derived statistics enter the repo; licences differ per product and must be checked before use.

## Key Decisions

Status vocabulary: Decided (locked), Assumed, Deferred, Rejected. IDs match `.planning/intel/decisions.md`.

<decisions status="locked">

| ID | Decision | Rationale | Outcome |
|----|----------|-----------|---------|
| DEC-01 | The world is an endless ocean scattered with finite continents on a jittered grid keyed by `hash(seed, cellX, cellZ)`; each continent has its own size (about 4k-16k), shape and climate band; each is closed so drainage ends at its own coast; the result depends only on `(seed, k)`. Saved artefacts are coarse maps at about 8 blocks per cell, stored per continent. Latitude is a per-continent climate band, not a global planet. | Removes seams, bounds the domain so a whole basin can be simulated, makes exploration order irrelevant. | — Pending |
| DEC-02 | Rejected: endless land via a coarse-to-fine hierarchy; the FTF hybrid regional pass. | Research-grade seam and basin-termination problems; keeps the noise model's limits. | — Pending |
| DEC-03 | Package Rust natives as Sable does: six targets, Docker cross-builds on a pinned toolchain, one compressed archive in the jar, extracted and loaded at startup. | Proven prior art for shipping Rust natives in a Minecraft mod. | — Pending |
| DEC-04 | POC build top is about y 1024; it can rise later if performance allows. | Big ranges wanted; taller worlds cost more. | — Pending |
| DEC-05 | POC: one continent (about 8k blocks), simulated whole, producing Scene A (glaciated fjord coast) and Scene C (river basin to delta or estuary), shown in the viewer stage by stage, passing the counted checks, and built as a small in-game slice (terrain to y 1024, water, rock layers, vanilla biomes from climate parameters, no structures, no compatibility work). Out of scope: karst, dunes, volcanoes, reefs, periglacial landforms, custom caves, plateaus, desert basins, oxbow-level detail. | FTF failed on water and coasts, so the POC must include erosion, lakes and sea level. | — Pending |
| DEC-06 | Rust builds the block columns; Tethys has its own chunk fill; everything else stays vanilla. Biomes via `MultiNoiseBiomeSource` fed by Tethys climate values; fill is one batched JNI call per chunk returning per-column data with Java writing blocks; surface from column materials; carvers, features, structures and lighting vanilla; base height answered from the same column data. No vanilla aquifers: all water is placed explicitly. The viewer's block zoom calls the same Rust column function, so inspected equals generated. | One column rule, no drift between viewer and game; aquifers would own water (the strand/leak class). | — Pending |
| DEC-07 | Rejected: option 2 (Rust values into vanilla's noise pipeline, FTF's route) and option 3 (Java realises from map files). | Aquifers, 3D sampling cost at y 1024 and mixins; or the column rule existing twice. | — Pending |
| DEC-08 | The POC speed check is measure-first: record wall-clock time and peak memory for one continent at 4k, 8k and 16k (cores noted) with no pass threshold; set the target after the first engine phase from the measurements. | Resolves the one-core versus desktop ambiguity in the sources; no measurements exist yet. | — Pending |
| DEC-A01 | Rust engine as library plus CLI: input `(seed, k)`, output per-continent map files. The file format is the boundary between engine, viewer and mod. | User wants to learn Rust and expects speed and memory gains; algorithms and parallelism matter more than language. | — Pending |
| DEC-A02 | JNI via the `jni` crate (a `long` handle plus primitive arrays), not FFM; `catch_unwind` at the boundary. | FFM is not final on 1.21.1 / Java 21. | — Pending |
| DEC-A04 | Target NeoForge 1.21.1 (Java 21), matching the F&F Terra pack; Fabric not needed. | The user's pack is the target. | — Pending |
| DEC-A06 | Viewer stack: local Rust web server (axum) linking the engine as a library; vendored htmx plus plain CSS for panels; Leaflet `CRS.Simple` (or about 150 lines of canvas JS) over Rust-rendered PNG tiles; heat maps for any scalar layer (perceptual and diverging colour maps, adjustable range, log scale for flow, difference maps, check overlays, NW 45-degree hillshade base); blocky Minecraft-style three.js 3D with continent (16-32 blocks per voxel), region (8) and block (1:1, about 512x512) zoom. Tauri wrapping later and optional. | User approved the pick and asked for heat maps and a blocky 3D view; no build step. | — Pending. Note (Phase 01.1): the browser page no longer exists; the 2D viewer is the native `tethys-viewer` (DEC-P11-01). Where the three.js 3D view is hosted is decided in Phase 6. |
| DEC-A09 (requirement) | Proper rock strata are in the POC: hard bands make cliffs, headlands and waterfalls; soft bands make bays and valleys; blocks at chunk time follow the layer at depth. The storage mechanism (stratigraphic column per region plus per-cell deformation, 2D maps plus a small table) is still Assumed. | User requirement. | — Pending |
| DEC-A11 (riparian part) | Riparian corridors: humidity is raised in a band along rivers so dry regions get green river valleys ("like the fertile shores of the Nile"). The rest of the climate-to-parameter mapping detail is still Assumed. | User-confirmed. | — Pending |
| DEC-A15 | Everything the user can see must be cleanly ingestible by AI: one render core with two front doors (CLI and viewer call the same Rust functions), PNG plus JSON sidecar, addressable views, HTML for people and JSON for agents, `layers.json`, `tethys report`, `tethys diff`, headless 3D snapshots, schema-versioned formats. Exact command names are the builder's choice; an MCP server is later and optional. | User requirement; lets an agent review tuning changes without a browser. | — Pending. Note (Phase 01.1): people use the native viewer, agents get JSON from `tethys serve`. |
| DEC-P1-01 | The Phase 1 "plate-lite" crust and uplift (random Voronoi plates, straight constant-width belts) are a placeholder, not the base Phase 3 erodes. A research-grounded tectonic continent base is inserted as Phase 01.2, before Phase 3 erosion is tuned. | Phase 1 UAT 2026-11-18: the user judged the reshaped continent a working base but the mountains and plates not credible; erosion tuning would otherwise be calibrated on placeholder uplift. | ✓ Done — Phase 01.2 replaced the placeholder with the tectonic base (DEC-P12-01..04); the visual sign-off is at the 01.2 UAT |
| DEC-P11-01 | The human-facing viewer is a native Rust desktop app on egui/eframe 0.37 (wgpu renderer; the GPU only displays pixels the CPU render core made). The HTML browser page is removed; `tethys serve` stays as the JSON + PNG agent twin. | User recommendation; eframe dependency tree approved 2026-11-18; the Phase 1 browser UI quality was the complaint. The research catalogue's wgpu row (GPU hillshade and colour ramps) is stale: wgpu is only egui's backend (D-02). | ✓ Good — Phase 01.1 UAT passed 10/10 (layout, system fonts, controls accepted) |
| DEC-P11-02 | Crate layout: `tethys-engine` (library), `tethys-render` (render core, catalogue, per-cell reader, canonical view URLs), `tethys-cli` (binary `tethys`: CLI and agent server) and `tethys-viewer` (binary, eframe). GUI dependencies never reach `tethys-cli`, the determinism check or the Phase 2 JNI crate. Revises Phase 1 D-02. | Separation of concerns; one render core with two front doors (DEC-A15). | ✓ Good — Phase 01.1 (security audit confirmed no GUI deps reach tethys-cli; determinism unchanged) |
| DEC-P12-01 | The continental base is a kinematic plate history on a coarse grid (rigid plates over epochs, boundary type from relative motion) with rule-based settings (collision, arc, rift, strike-slip, accreted terrane) turned into crust, structure and uplift by rules, not physics. The pipeline is `tectonics -> crust -> uplift -> relief -> erosion_preview`; elevation comes from crust thickness by isostasy plus flexure, and `relief/height` = crust elevation + detail noise. A full physical simulation stays the fallback only if the survey shows the history cannot look real. | Phase 01.2 D-01..D-05, D-10, D-12 (research: Cortial et al. 2019 as the primary model reference, re-derived for one continent). Plan SUMMARYs 01.2-01..09; seed survey in `01.2-SURVEY.md`. | ✓ Done — visual sign-off given at the 01.2 UAT 2026-11-21 (session 3, 13/13 passed, engine d88f824, after the 2026-11-20 tectonic compression; see `01.2-SURVEY.md` Close-out re-run). Earlier record: after 01.2-12..15 and 01.2-17 (speed-scaled kinematics plus critical-taper collision widening, final-cycle closure, `ARC_THICKNESS_M` 65 km) the 24-seed survey and seeds 1, 2, 3, 5 and 8 at 4096 blocks pass every counted check (coast_step, enclosed_water, belts_traced, criterion5; determinism on seed 1), see `01.2-SURVEY.md` Gap-closure re-run) |
| DEC-P12-02 | The uplift output is `uplift/uplift_rate` in m/Myr plus `uplift/erodibility`; Phase 3 consumes both. This revises Phase 1 D-11 ("uplift in metres is the Phase 3 contract"); the rename makes old readers fail instead of misreading values. | Phase 01.2 D-11; built in plan 01.2-07. Fold ridges live in the rate and the erosion preview, not in `relief/height`, so Phase 3 does not count mountains twice (D-12). | ✓ Good — Phase 01.2 (plan 07). **D-12 restated in Phase 02.1 (DEC-P21-03):** the uplift rate stays out of height, but the fold structure is in height; Phase 3 must apply only the rate |
| DEC-P12-03 | The vertical scale is a render/viewer setting, `tethys_render::profile::VERTICAL_M_PER_BLOCK_DEFAULT` = 7 m/block, never a `WorldParams` field or cache-key input (DEC-A08: the engine stays in metres). In 01.2 it drives only the cross-section aspect; hillshade keeps its fixed 2.0 exaggeration (plan 02 option a, "for now"; the user may revisit). | Phase 01.2 D-18, D-25; plan 01.2-02 Task 2 user decision; plan 10 kept hillshade at 2.0. Phase 2 applies the scale to block mapping. | ✓ Good — Phase 01.2 (user approved the cross-section in plan 02) |
| DEC-P12-04 | `world.metres_per_block` defaults to 50 (400 m cells at 8 blocks per cell); it stays a setting. The seed survey compared 80 m/block on seeds 1-6. | Phase 01.2 D-07; survey section "50 vs 80 m/block" in `01.2-SURVEY.md`. A preference for 80 is a one-line default change in a follow-up. | Assumed at the 01.2 UAT 2026-11-21 ("Lets do 50 for now and re evalutate in phase 2"); re-evaluate in Phase 2 by walking chunks. **Phase 2 review 2026-11-22: deferred.** The user walked a Tethys world in game and judged "Scale feels wrong" but chose neither keep-50 nor switch-80; the value stays 50 and stays Assumed (not confirmed). Re-evaluate in the terrain-quality phase(s) to be inserted between Phase 2 and Phase 3. No default was changed (DEC-P2-04). **Resolved in Phase 02.1 (2026-11-23): 25 m/block** (DEC-P21-01), not the 80 m option; awaiting the in-game re-walk |
| DEC-P2-01 | Data residency: each continent is simulated in-process on first need through `pipeline::generate` (through relief) into `<world save>/tethys/`; the same call loads saved map files (content-addressed cache); the native keeps only `relief/height` per continent in memory and drops the rest; `<world save>/tethys/world.pin` pins engine version, seed and all resolved parameters and the native refuses a mismatch instead of re-simulating. | Phase 2 D-11; measured 8k cold 1.6 s / warm 0.09 s / 246 MB, 16k cold 4.1 s / warm 0.34 s / 919 MB. | ✓ Phase 2 plan 05 |
| DEC-P2-02 | Natives are cross-built by `tethys-mod/docker/Dockerfile.natives` (`rust:1.98.1-bookworm@sha256:93ce27a88655056a51dbdd8f5f2d7ddc071c7b0070fb288a37b5a285fc83971e`, zig 0.16.0 sha256-pinned, cargo-zigbuild 0.24.1, cargo-xwin 0.23.1 with MSVC CRT 14.44.17.14 / SDK 10.0.26100) with `--release --locked -p tethys-jni`: linux glibc 2.17 floor, macOS minos 13.0 (arm64 linker-signed ad-hoc, no Apple SDK), windows-msvc; the six libraries ship as one LZ4-frame zip at `natives/tethys/tethys_natives.zip.l4z`; CI builds the archive and runs the native tests on all six platforms | Phase 2 D-02, D-03, R2, R3 | D-04 fallback: unused (zig 0.16.0 linked both macOS targets inside the image; codesign --verify valid, otool minos 13.0, arm64 dylib links only libSystem.B.dylib) |
| DEC-P2-03 | BIO-01 outcome: **pass**. The vanilla `minecraft:multi_noise` source (preset `minecraft:overworld`) fed a Tethys `Climate.Sampler` brings Regions Unexplored biomes along with no per-biome table, no custom `BiomeSource` and no mixin, given a `NoiseBasedChunkGenerator` subclass (R1). BIO-02 uses this route: Phase 4 moves the climate out of the spike stub into the `tethys:tethys` noise router (registered density-function types) so structure and `/locate biome` checks, which read `RandomState.sampler()`, see it; the explicit climate-to-biome mapping is rejected, not kept alongside. Counts on the 256 x 256 grid (16-block stride, seed 1): control A (NeoForge only) 48 biomes, all `minecraft:`, 0 Regions Unexplored; run B (TerraBlender 4.1.0.8 + lithostitched 1.8.0 + Regions Unexplored 0.6.2, tag present) 98 biomes, 18533 of 65536 columns in `regions_unexplored:`, log line "Initialized TerraBlender biomes for level stem minecraft:overworld" present; run C (as B, tag file excluded) identical to B (98 biomes, 18533 Regions Unexplored), the TerraBlender log line absent for the overworld stem and `dimension_type_tags=[]`. Observation, not a failure: Regions Unexplored 0.6.2 contains no TerraBlender code and requires only lithostitched; its biomes arrive through Lithostitched's biome injector, which wraps the Tethys biome source (`biome_source=dev.worldgen.lithostitched.impl.worldgen.biomeinjector.internal.InjectorBiomeSource` in B and C) and, like TerraBlender, needs a `NoiseBasedChunkGenerator` and a `MultiNoiseBiomeSource`. So the tag switches TerraBlender's own initialisation of the Tethys stem (log line in B, none in C) but does not switch Regions Unexplored; TerraBlender-region mods (for example Biomes O' Plenty) were not in the pack and are untested, their hook is the `getNoiseBiome(x, y, z, sampler)` mixin read from the 4.1.0.8 bytecode. The INGEST-CONFLICTS.md contradiction resolves as RESEARCH Pattern 6 says: a custom `BiomeSource` bypasses these hooks, the standard source with a custom sampler does not. Spike stub `dev.tethys.spike.SpikeClimate` is throwaway and never enters the engine. | Phase 2 D-16, R1; probe files `tethys-mod/run/probe/bio01-{A,B,C}.txt` and `bio01-{B,C}.log` (not committed); jar sha256 TerraBlender `0c49b5ef447a7f09100e9a210888a7347fbda0aa75322063991f6063b25fe3f9`, lithostitched `204699b4e3aa3176e2da5b145c6c66887363821f2bd671ba77bd94750036e169`, Regions Unexplored `ccf32ed714f2724f54406b9e02a8d6f94d87dc5c72397bc39b3d6ed8f32412ea` (jars read from the local F&F pack directory, never committed) | ✓ Phase 2 plan 08 |
| DEC-P2-04 | Phase 2 in-game review (2026-11-22): **the Rust-to-Java path works end to end; terrain quality failed in game.** Works: archive-mode probe server (`-Ptethys.nativeFromArchive=true`) ended `verdict=PASS` with exactly one native load, from `.tethys/natives/bd9d8776872ec5de/` extracted from the jar's LZ4 archive (no `tethys.native.path` override). **Failed (open, not a pass):** the user created a Tethys world on seed 2444543505858278042 and walked it, verdict verbatim "So I am not gonna lie its not a terrible start but its a resounding failure"; items selected: "Terrain looks wrong", "Scale feels wrong", "Surface/biomes bad", "Old vs young same". User note verbatim: "Biome stuff may be addressed later when we do climate stuff and as far as  Icould tell the old ranges blended driectly into the new ones". The user was pointed at a young arc range (peak ~4,497 m, ~0 Myr, near block 10888, 11328) and an old range (peak ~916 m, ~433 Myr, near block 13376, 10608), ~2.6k blocks apart: ranges judgment = **failed**, old and young are not distinguishable and old ranges blend directly into young ones. Scale (DEC-P12-04) = deferred, judged wrong, no direction chosen. Surface/biomes = poor, deferred by the user to the later climate phase (not a terrain-quality item). **Human check 3 (dedicated server plus client join, native-load counts server 1 / client 0) was not run**; user verbatim "lets skip 3 for now and come back to it after stuff is looking good"; carried forward as an open item (PKG-01 client half unproven in game), to run after the terrain-quality phases. Routing: new terrain-quality phase(s) are inserted between Phase 2 and Phase 3 rather than gap-closure plans in Phase 2. No engine default or code was changed by this record | Phase 2 plan 09 human checks; user answers at the checkpoint | Phase 2 review 2026-11-22: terrain quality FAILED, check 3 OPEN |
| DEC-P21-01 | `world.metres_per_block` defaults to 25 and `world.blocks_per_cell` (new world setting, replacing the fixed 8) to 16, so simulation cells stay 400 m; continent bounds double in blocks (8192-32768, `spacing_blocks` 40960) so continents keep their extent in km. Vertical stays 7 m/block (exaggeration about 3.5x instead of 7x); young peaks are held near y 700 by tuning, not clamping. Chunk columns use a monotone cubic interpolant (no facets, no overshoot). | User: "too compact", features need room; chosen over wider-and-lower, same-width-lower and 12-15 m/block. Same cell count, so generation cost holds (`02.1-MEASUREMENTS.md`). | Decided 2026-11-22; survey in `02.1-SURVEY.md` (three seeds at y 710-760, seeds 1 and 7 at y 845 and 831 from arc and collision crust); in-game re-walk open |
| DEC-P21-02 | Deformation is separate from volcanism at convergent margins. Each subduction margin carries a coupling (0..1) that varies along strike as low-frequency noise in the overriding plate's frame; upper-plate shortening at closing rate x coupling x `shortening_gain` thickens continental crust in a retro-arc band behind the arc (new orogeny type 6, retro-arc fold-thrust belt) up to `retro_arc_max_thickness_m`, while the volcanic arc keeps its own magmatic thickening. Older belts of other types keep their type, age and thickness. Retro-arc fold ridges run along the band (its strike averaged over 32 km, so ridges bend round trench corners). Defaults: coupling mean 0.2, contrast 2.0, wavelength 400 km; band from the arc front (`retro_arc_offset_m` -10 km) 60 km wide; gain 0.7; ceiling 62 km. | User-directed: generate the processes and let ranges, thrust belts and plateaus emerge, rather than a second range on every arc or collision-only ridges. Planning found both walked ranges on the review seed were arcs. | Decided 2026-11-22, tuned 2026-11-23 (`02.1-SURVEY.md`): strongly coupled margins carry a folded belt 2.5-4.5 km high behind the arc, weakly coupled ones stay a narrow volcanic ridge; in-game re-walk open |
| DEC-P21-03 | Fold structure enters height. The uplift stage writes `uplift/fold_relief`, the zero-mean fold-train layout of collision, terrane and retro-arc belts (the stored fold layout Phase 3 reads); relief adds an age-scaled fold amplitude times it on land. **D-12 restated:** the uplift rate stays out of height, the fold structure is in height, and Phase 3 must apply only the rate. **Criterion 5 restated:** with zero noise, zero fold amplitude and zero age smoothing, height equals crust elevation bit for bit (`tethys report`); high ground stays on thickened crust with a logged event. The erosion preview still counts folds twice until Phase 3 replaces it (not in game). | User-approved: the structure already existed in the uplift stage and the ridge sets are what the re-walk needs. `relief.fold_amplitude_m` stays 800: at 1000-1200 criterion 5 failed on four of five survey seeds. | Decided 2026-11-22; built in Phase 02.1 |
| DEC-P21-04 | Range age shapes form, not only height, in the relief stage: on orogenic cells (collision, arc, terrane, retro-arc) the elevation excess is smoothed within its own belt by a kernel that widens with age (0 while active, `smooth_width_old_m` 20 km by `smooth_age_scale_myr` 400 Myr), fold amplitude decays with age to a faint residual (`fold_age_decay_myr` 140, residual 0.1) and noise amplitude falls with age (`noise_old_frac` 0.3). Young ridge sets are tectonic; the old ridge-and-valley look is left to Phase 3 differential erosion. | User: old ranges blended directly into young ones (DEC-P2-04). Placing it in relief keeps tectonics, crust and uplift caches valid while tuning. | Decided 2026-11-22; built in Phase 02.1. Survey: older-than-300-Myr slopes are about a tenth of active slopes on every seed; the review seed's old range (block 26753, 21216) stands about 360 m, so the re-walk should judge whether it reads as a worn range or too flat |

</decisions>

<decisions status="assumed">

- DEC-A03: Java mod stays thin. The "read map files at chunk time" part is superseded by DEC-06; the versioned map-file format remains the engine/viewer/cache boundary.
- DEC-A05: Build the engine from permissive parts: oxscape behind a thin adapter (vendor if upstream stalls), own code from Cordonnier 2019 and Barnes 2014, Landlab ports (MIT), fastlem approach (MPL-2.0) for fast previews, vnovak404 only for viewer pattern and conventions. GPL-3 code is never copied. Licensing of Tethys itself is a user decision (not made).
- DEC-A08: The engine simulates in metres; build height is a chunk-time setting.
- DEC-A10: Mod compatibility via vanilla biomes, biome tags, the vanilla feature and structure pipeline, and accurate base heights; rivers, lakes and estuaries get river or ocean-type biomes.
- DEC-A11 (mapping detail): temperature, humidity, continentalness, erosion, weirdness and depth maps derived from the simulation; river corridors write "valley" values; minimal override layer only where the vanilla table cannot express the answer.
- DEC-A12: POC keeps vanilla-style caves (noise caves, carvers) with a water-safety mask; the aquifer part is overridden by DEC-06.
- DEC-A13 and DEC-A14: adopted as the working rules above (emergence rules; built-for-real versus allowed-simple).
- DEC-A16: Open-ocean islands are small closed landmasses simulated on demand; shelf islands share a continent's seabed and drainage.
- DEC-A17: Only the strand and leak gate logic from FTF is reusable (as the leak checker reference); other FTF reuse would need porting and is not assumed.
- DEC-A18: Real datasets are calibration targets, never inputs or shipped assets.
- DEC-A19: The determinism rules listed under Constraints.
- DEC-A20: Speed strategy at 1M-4M cells: no full-resolution time-stepping to equilibrium; steady-state or analytical stream power, coarse-to-fine, parallel level scheduling.
- Assumed at roadmap time (correct if wrong): the DEC-01 background simulation trigger is not part of the POC acceptance (DEC-05 lists a "small in-game slice"); the slice simulates or loads the continent on first need (recorded as DEC-P2-01), and the data-residency choice is recorded in Phase 2.
- Assumed at roadmap time: `tethys report` is the vehicle for the counted checks, and "looks right" is judged by the user in the viewer and in game across a seed survey, using report statistics and feature inventories (no real-dataset metrics in the POC).

</decisions>

<decisions status="deferred">

- DEC-D01: Structure compatibility, LOD mods and the structure terrain adaptation policy (beardifier, slope-limited placement).
- DEC-D02: Build height above y 1024.
- DEC-D03: FFM, Fabric support, Tauri wrapper, MCP server.
- DEC-D04: Landform families beyond the POC; geology-aware caves; far-terrain rendering; compatibility API; configurable planetary properties.
- DEC-D05: Build and run oxscape and fastlem for measured speeds (needs user approval before running third-party code).

</decisions>

<decisions status="rejected">

- DEC-02 and DEC-07 alternatives (see the locked table).
- DEC-A07: Tauri-first is rejected for now (adds packaging and IPC before it buys anything). The egui-viewer part is superseded by DEC-P11-01 (Phase 01.1 D-01, 2026-11-18).

</decisions>

### Risks and early spikes (carried from INGEST-CONFLICTS.md)

- **TerraBlender and Regions Unexplored hooking the Tethys-fed `MultiNoiseBiomeSource`: settled by the Phase 2 spike (DEC-P2-03, pass).** Regions Unexplored biomes appear through the standard route; in the pack they arrive via Lithostitched's biome injector, and TerraBlender initialises the Tethys stem only when the dimension type is in `terrablender:overworld_regions`. Remaining risk: TerraBlender-region mods were not exercised, and the climate still has to move into the noise router in Phase 4 (BIO-02).
- **In-game terrain quality failed the Phase 2 review (DEC-P2-04).** Terrain shape, scale (DEC-P12-04, still Assumed at 50 m/block) and old-versus-young range distinction all judged wrong when walking the world; old ranges blend directly into young ones. The pipeline and native path are sound, so the work is tuning and relief/column-function quality, routed to terrain-quality phase(s) inserted before Phase 3. The client-join check (PKG-01 client half) is still unrun.
- **Open human check: Phase 02.1 in-game re-walk.** Phase 02.1 (DEC-P21-01..04) re-proportioned the world to 25 m/block and added retro-arc fold-thrust belts, fold relief in height and age-shaped ranges. Acceptance is the user's re-walk of seed 2444543505858278042 at the targets in `02.1-SURVEY.md` (a strongly compressed young segment along block x 21297 from z 22848 to 20448; the old range near block 26753, 21216) plus 3-5 survey seeds in the viewer and in game. Not yet done; human check 3 (client join) follows it.
- **Performance target has no agreed numbers.** DEC-08 resolves the POC check as measure-first; the target is set after Phase 3 produces the first real measurements.
- **Determinism across six targets** is a day-one discipline with CI hashing from Phase 2 onward.
- **Sub-cell features at 8 blocks per cell** need a chunk-time refinement along recorded river and coast vectors (Phase 5).
- **oxscape gaps** (no lake recording, no coast mask) must be closed in Phase 3 by own code.
- **Open questions**: where FTF's failures showed (map scale versus up close); how biomes and geography types are chosen per continent; what scale should feel like (continent size range, mountain heights, river widths); the column function reads in-memory relief/height loaded from the map-file cache (DEC-P2-01).

## Long-term Direction (post-POC; not committed, not requirements)

The vision's phases are "a possible order of exploration, not commitments". These are directions only. Each item becomes scope only through an explicit decision and a new milestone; none is roadmapped. The order below is not a commitment.

1. **Playable and compatible.** Compatibility with the F&F Terra pack and structure mods, beardifier and slope policy, Distant Horizons and Voxy behaviour, background simulation near the player, build height above 1024, and in-world feel (some walking is needed to judge feel).
2. **More landforms as new stages.** Plateaus and canyons (Example B), arid mountain-and-basin systems (Example D), tropical karst (Example E), dunes, volcanoes and volcanic archipelagos, reefs, periglacial landforms, open-ocean islands, geology-aware caves. These should slot in as stages or layers without changing existing ones.
3. **Richer geography.** Fuller tectonic provinces and geological memory, seasonality, groundwater and wetlands, coastal ecosystems and shelves, validation against real datasets (hypsometry, Hack's law, drainage density, lake size-frequency, coastline fractal dimension), and a decision on geographic compression.
4. **Reach.** Far-terrain rendering, a compatibility API for other mods, MCP server, Tauri wrapper, Fabric, FFM on newer stacks, configurable planetary properties.

## Evolution

This document evolves at phase transitions and milestone boundaries.

**After each phase transition:**
1. Requirements invalidated? Move to Out of Scope with reason.
2. Requirements validated? Move to Validated with phase reference.
3. New requirements emerged? Add to Active.
4. Decisions to log? Add to Key Decisions (record the TerraBlender spike outcome after Phase 2 and the speed target after Phase 3).
5. "What This Is" still accurate? Update if drifted.

**After each milestone:**
1. Full review of all sections.
2. Core Value check: still the right priority?
3. Audit Out of Scope: reasons still valid?
4. Update Context with current state.

---
*Last updated: 2026-11-21 after Phase 01.2 (UAT passed, phase complete)*
