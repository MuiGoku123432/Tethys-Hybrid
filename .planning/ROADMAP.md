# Roadmap: Tethys

## Overview

The first milestone is the POC, and it is the first real slice of Tethys, not a throwaway. One ~8k continent is simulated whole by a deterministic Rust engine, inspected stage by stage in a local viewer, verified by counted checks, and built into a small NeoForge 1.21.1 slice from the same Rust column function. The journey runs in six phases. Phase 1 builds the deterministic staged engine and the first way to look at a continent. Phase 2 retires the integration risks early: Sable-style packaging, JNI, the first chunks in game up to y 1024, and the TerraBlender biome-source spike. Phase 3 delivers the hard hydrology core with the tools to trace, tune and review it, and the first measured speeds. Phase 4 adds climate, glaciation, sea-level change and sediment so Scene A and Scene C emerge on seeds found by survey, then feeds biomes into the game. Phase 5 makes the in-game world hold at block resolution (water, rock strata, caves). Phase 6 adds the blocky 3D view and proves the whole POC end to end.

Post-POC direction lives in `.planning/PROJECT.md` (Long-term Direction). No later milestone is planned yet and none of it is roadmapped.

[Vision-to-roadmap register](VISION-REGISTER.md) preserves committed, deferred, intentionally excluded and undecided vision items without expanding this POC. It also records the existing Phase 2.1 → 3 → 4 fold/erosion/climate handoff.

## Milestones

- **v1.0 POC** - Phases 1-6 (in progress)

## Phases

**Phase Numbering:**
- Integer phases (1, 2, 3): Planned milestone work
- Decimal phases (2.1, 2.2): Urgent insertions (marked with INSERTED)

Decimal phases appear between their surrounding integers in numeric order.

- [x] **Phase 1: Deterministic Engine and First Look** - A bounded, byte-reproducible continent for any `(seed, k)`, viewable stage by stage from the CLI and a local viewer (completed 2026-11-18)
- [x] **Phase 01.1: Native Viewer Application** (INSERTED) - A native Rust desktop viewer replaces the browser page as the human-facing UI; the HTTP JSON twin stays for agents (completed 2026-11-18)
- [x] **Phase 01.2: Tectonic Continent Base** (INSERTED) - Research-grounded crust and uplift: plausible continent, plates and curving, tapering mountain belts before Phase 3 erosion is tuned on them (completed 2026-11-21)
- [ ] **Phase 2: Native Bridge and First Chunks** - Sable-style packaged Rust natives, JNI, Tethys terrain in a NeoForge world up to y 1024, and the TerraBlender spike
- [ ] **Phase 02.1: Terrain quality: relief shape, horizontal scale, and old versus young range distinction in game** (INSERTED) - U1–U20 implemented; in-game walk (criterion 13) skipped by the user 2026-11-24, branch unmerged
- [x] **Phase 02.2: Finite World** (INSERTED) - One finite wrapped world per seed (200k blocks default): whole-world tectonics, an 800 m broad pass and 400 m regions refined in the background, judged by viewer flyover (completed 2026-11-27)
- [ ] **Phase 02.2.1: In-game world creation UI** (INSERTED, deferred) - Waits until the mod builds finite worlds in game (Phase 02.3)
- [ ] **Phase 02.3: Finite World in Game** (INSERTED) - The mod catches up: Minecraft builds the finite world (JNI, chunk generator, endless ocean past the edge, spawn, background regions, distant terrain)
- [ ] **Phase 3: Rivers Drain the Continent** - Lake-aware drainage and implicit erosion over rock strata, with leak and sink checks, tracing, tuning, reports and first measured speeds
- [ ] **Phase 4: Climate and Coasts, Scenes Emerge** - Climate, glaciation, sea-level change and sediment produce Scene A and Scene C found by seed survey, with biomes in game
- [ ] **Phase 5: Block-Scale World** - Explicit water, rock-strata blocks, sub-cell refinement and a cave water-safety mask hold at block resolution with 0 leaking river blocks
- [ ] **Phase 6: Blocky 3D View and POC Sign-off** - A 3D block view whose block zoom equals what the game builds, agent snapshots, pregen timing, and the end-to-end POC proof

## Phase Details

### Phase 1: Deterministic Engine and First Look
**Goal**: A developer can generate a bounded, deterministic continent for any `(seed, k)` and look at it stage by stage, from the CLI and in a local browser viewer.
**Depends on**: Nothing (first phase)
**Requirements**: ENG-01, ENG-02, ENG-03, ENG-04, ENG-05, ENG-06, ENG-07, VWR-01, VWR-02, VWR-03, VWR-04
**Success Criteria** (what must be TRUE):
  1. Running `tethys` with a seed and k writes versioned per-continent map files for a closed continent of roughly 4k-16k blocks surrounded by ocean, with every stage's output saved as its own file carrying a schema version.
  2. On a 3x3 grid of jittered continents, generating them in several shuffled orders (and again on a rerun) gives byte-identical files for every `(seed, k)`; a hash comparison reports no differences.
  3. `tethys render --seed S --k K --stage X --layer Y --out dir/` writes a PNG with legend and scale plus a JSON sidecar (layer, units, range, colour map, stage, seed, k, parameter hash, engine version), and `layers.json` lists every layer's name, units, meaning and valid range.
  4. In the local viewer the user can step through stages, pan and zoom the map, switch any scalar layer to a heat map with legend, range, log scale and hillshade, and click a cell to see its values at every stage; the same address with `Accept: application/json` returns the machine-readable twin.
  5. Heights appear in metres in layers and legends, and the first continent's ranges follow its uplift belts: with noise amplitude set to zero the ranges are still there, and changing uplift parameters and rerunning moves them.
**Plans**: 9/9 plans complete (7 executed; 2 gap-closure plans from 01-UAT.md test 2)
**UI hint**: yes

Plans:
**Wave 1**
- [x] 01-01-PLAN.md — Workspace on pinned toolchain with clippy determinism bans; `tethys generate` places a continent on the jittered grid and writes its versioned continent JSON, with validated world overrides (wave 1)

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 01-02-PLAN.md — Map-file format, cached stage pipeline and crust footprint stage: per-stage versioned map files, restart from cache, closed continent with ocean ring (wave 2)

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 01-03-PLAN.md — `tethys check-determinism` + release integration test: 3x3 grid, shuffled orders, fresh-process rerun (wave 3)
- [x] 01-04-PLAN.md — Plate-lite crust, uplift and relief stages; criterion-5 and restart-from-stage tests (wave 3)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 01-05-PLAN.md — Render core: `tethys render` PNG + legend + sidecar, `tethys layers` layers.json (wave 4)

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 01-06-PLAN.md — `tethys serve` viewer: Leaflet map, stage stepping, addressable URLs, JSON twin, Host check (wave 5)

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 01-07-PLAN.md — Cell inspector (htmx), heat-map controls, URL overrides, phase gate + end-of-phase human check (wave 6)

**Gap closure Wave 1** *(01-UAT.md test 2: continental base)*
- [x] 01-08-PLAN.md — Seamless mountain belts: Voronoi boundary segments in crust, continuous convergent/divergent fields, uplift with no seams (gap item 3)

**Gap closure Wave 2** *(blocked on 01-08; shares crust.rs)*
- [x] 01-09-PLAN.md — Continent-shaped footprint: warped shapes + fractal coast, smooth edge falloff replacing the straight cap, phase gate + end-of-phase look check (gap items 1, 2)

### Phase 01.1: Native Viewer Application (INSERTED)

**Goal:** The developer inspects continents in a good-looking native Rust desktop application (egui/eframe is the user's recommendation, to be confirmed in discuss-phase). It covers stage and layer stepping, smooth pan and zoom, heat-map controls with a legible legend, a cell inspector and parameter overrides. It uses the same tethys render core and engine as the CLI, and it replaces the browser page as the human-facing UI. The axum server stays for agents: the JSON twin of VWR-02.
**Requirements**: VWR-02, VWR-03, VWR-04 (refined for the human-facing native UI)
**Depends on:** Phase 1, including the continent-base gap closure from 01-UAT.md
**UI hint**: yes
**Plans:** 5/7 plans complete

Plans:
**Wave 1**
- [x] 01.1-01-PLAN.md — Extract the shared `tethys-render` crate: render core, hillshade helper, catalogue, canonical view query and typed per-cell reader; CLI and server switch to it with no behaviour change (wave 1)

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 01.1-02-PLAN.md — `tethys serve` becomes the JSON + PNG agent twin: `/` and `/cell` answer JSON by default; browser page, cell fragment, Leaflet/htmx/app assets and their THIRD_PARTY.md rows removed (wave 2)
- [x] 01.1-03-PLAN.md — `tethys-viewer` on eframe 0.37: worker-fed map with smooth pan/zoom, catalogue-driven stage/layer stepping, heat-map controls and a native legend (wave 2)

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 01.1-04-PLAN.md — Viewer cell inspector, override editor generated from engine defaults, and copy affordances (agent URL, `tethys render` command) (wave 3)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 01.1-05-PLAN.md — README, REQUIREMENTS (VWR-02/04) and PROJECT decision records, full phase gate and end-of-phase human check of the viewer (wave 4)

### Phase 01.2: Tectonic Continent Base (INSERTED)

**Goal:** A research-grounded rebuild of the crust and uplift stages, so the continental base that Phase 3 erodes reads as a plausible continent. The continent's outline, plates and crust types relate to one another. Mountain belts curve, taper and branch along margins and collision zones instead of being straight, constant-width tubes with round end caps. Interior water is either explained (rift basin, inland sea) or absent, never random ocean pockets from a below-zero footprint field. The continental margin is continuous: no multi-kilometre height cliffs between adjacent cells where a belt meets the coast (today up to 5.9 km; see 01-VERIFICATION.md advisory). Review findings WR-03, IN-05 and IN-06 on the crust margin cutoff are closed here. Research (plate and continent formation, and how procedural generators model it) and discuss-phase decide how much physical accuracy the POC needs. Determinism, per-stage map files and the criterion-5 behaviour (ranges follow uplift parameters) still hold.
**Requirements**: TBD (refines ENG-03 to ENG-07)
**Source:** 01-UAT.md test 2, deferred follow-up (2026-11-18)
**Depends on:** Phase 1; Phase 01.1 viewer recommended for judging the look
**Plans:** 18/18 plans complete (11 executed, 7 gap closure)

Plans:
**Wave 1**
- [x] 01.2-01-PLAN.md — `tectonics` stage: deterministic kinematic plate history (per-plate rasters, gather composite, displacement budget) at full resolution, plus the `Stage::check_spec` pre-flight closing WR-03/IN-05 (wave 1)
- [x] 01.2-02-PLAN.md — Viewer cross-section tool (Shift+drag, worker profile job, shared `read_profile`) and the D-18 vertical-scale setting; checkpoint: does hillshade follow D-18 (wave 1)

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 01.2-03-PLAN.md — History geology: Wilson-cycle schedule, collisions, subduction arcs, rifts and failed rifts, strike-slip, event log and per-cell memory (wave 2)
- [x] 01.2-04-PLAN.md — Elevation from crust: crust/relief/uplift_rate flip at 50 m/block, fractal coast as roughness, shared noise module, thin-crust low-water cause; criterion 5 restated (wave 2)

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 01.2-05-PLAN.md — Terrane accretion, orogen relaxation, strain and axial fold direction; warped outlines and code upsampling (wave 3)
- [x] 01.2-06-PLAN.md — Spectral flexure (hand-written FFT), shelf and slope, rift and foreland-basin causes, crust check_spec, coastal-step limit measured (wave 3)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 01.2-07-PLAN.md — Rule-based structure in `uplift_rate` (fold trains, arcs, half-grabens, bends, old orogens) plus erodibility and fabric (wave 4)

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 01.2-08-PLAN.md — `tethys report`: D-09 counted checks and the re-derived event history (wave 5)
- [x] 01.2-09-PLAN.md — Analytical erosion preview stage on a capped multigrid, read by nobody (wave 5)

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 01.2-10-PLAN.md — Render fixes: stages after relief render with hillshade, preview shaded from its own heights, cyclic colour map for fold direction (wave 6)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 01.2-11-PLAN.md — 24-seed survey (50 vs 80 m/block), coastal-step limit from measurement, decision records and docs, end-of-phase visual sign-off (wave 7)

**Gap closure (01.2-VERIFICATION gaps 1 and 2)**

**Gap wave 1**
- [x] 01.2-12-PLAN.md — Diagnose and fix the 4096-block range-move failure (speed change moves 0 cells on collision seeds 1, 2); decision checkpoint if the cause needs a model decision (gap wave 1)
- [x] 01.2-13-PLAN.md — criterion5 fold part on the uplift-rate pattern (SURVEY option 3); D-23 amendment and the 2026-11-19 gap decision in CONTEXT (gap wave 1)

**Gap wave 2** *(blocked on gap wave 1 completion)*
- [x] 01.2-17-PLAN.md — Critical-taper widening in `rules::collision` (clipped thickening widens the collision episode's zone by mass balance, bounded by max(collision_zone_m, min(2 x collision_zone_m, sqrt(2) x side))): seed 2 at 4096 blocks passes criterion 5's speed part; tectonics code_version 11 (gap wave 2)

**Gap wave 3** *(blocked on gap wave 2 completion)*
- [x] 01.2-14-PLAN.md — Steer the history so every continent meets a convergent margin (final-cycle rift and closure, SURVEY option 1), ARC_THICKNESS_M 65 km (option 4), criterion 5 re-checked on seeds 1 and 2 at 4096, release-suite seed re-picks (gap wave 3)

**Gap wave 4** *(blocked on gap wave 3 completion)*
- [x] 01.2-18-PLAN.md — Merge fronts measured and dropped (no grouping rule fixes seeds 6/7; Task 1 done); closes as stopped under the 2026-11-20 fold-direction override: release checks prove only the accepted seed-6 fold failure remains (seeds 1-5, 7, 8 at their counts, criterion 5 intact), WINDOWS entry 4 annotated and still open, no engine change (code_version 12) (gap wave 4)

**Gap wave 5** *(blocked on gap wave 4 completion)*
- [x] 01.2-15-PLAN.md — Multi-seed, multi-size criterion-5 regression test, WR-02 event-log saturation flag, 24-seed and 4096-block survey re-run recorded in SURVEY.md, and the fold-direction visual check of seeds 6 and 7 at 16k as a pending reviewer item (gap wave 5)

**Gap wave 6** *(blocked on gap wave 5 completion)*
- [x] 01.2-16-PLAN.md — Record close-out after the survey passes: WINDOWS entries 1 and 2 fixed, DEC-P12-01 outcome, STATE blockers removed, WR-02 fixed in the review disposition (gap wave 6)

### Phase 2: Native Bridge and First Chunks
**Goal**: A NeoForge 1.21.1 world generates Tethys terrain: chunks are built from the Rust column function through a Sable-style packaged native, up to y 1024, and the TerraBlender biome-source route is proven or its fallback chosen.
**Depends on**: Phase 1
**Requirements**: ENG-08, PKG-01, PKG-02, COL-01, COL-02, COL-03, BIO-01
**Success Criteria** (what must be TRUE):
  1. One mod jar built from a pinned Docker toolchain carries natives for all six targets ({mac, linux, windows} x {x86_64, aarch64}); on a generating side the matching native is extracted and loaded at startup, and a client joining a dedicated server needs no native library.
  2. In a new world the player spawns on land and walks over terrain built from the Rust column function through one batched JNI call per chunk; the highest ranges rise well above vanilla's 320 toward the y 1024 build top, ocean fills at sea level, and chunks outside every continent are ocean.
  3. A deliberately injected Rust panic or engine error during chunk fill surfaces as a Java exception and does not crash the JVM.
  4. CI builds all six targets and the blake3 hashes of every stage output match across them.
  5. In a pack with TerraBlender and Regions Unexplored, a Tethys-fed `MultiNoiseBiomeSource` is shown either to bring Regions Unexplored biomes along with no per-biome mapping, or to fail; the outcome is recorded in PROJECT.md decisions, with the explicit climate-to-biome mapping adopted if it fails.
**Plans:** 9/9 plans executed

Plans:
**Wave 1**
- [x] 02-01-PLAN.md — Engine column function `tethys_engine::column`: bilinear relief/height at block resolution, surface/water/material per D-06..D-10, outside-domain ocean, nearest-land spawn; render reuses the moved bilinear (wave 1)
- [x] 02-02-PLAN.md — `tethys-mod/` ModDevGradle project with pinned wrapper and the Sable-style `NativeLibrary` loader (platform entry name, content-addressed LZ4 zip extraction, lazy load); checkpoint: Java test framework (wave 1)
- [x] 02-03-PLAN.md — ENG-08 machinery: `tethys manifest`, fixed-set script, local macOS-vs-Linux comparison, CI `hashes` + `compare` on six native runners (wave 1)

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 02-04-PLAN.md — JNI boundary: `tethys-jni` cdylib with typed-exception policy and self-test, loaded through `NativeLibrary` by dev override and by extraction from a host-only archive (wave 2)

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 02-05-PLAN.md — Native world engine: handle registry, per-continent once-init cache, `create`/`fillChunk`/`columnAt`/`findSpawn`/`destroy`, `world.pin`, Java `TethysWorld`; DEC-P2-01 data residency (wave 3)

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 02-06-PLAN.md — NeoForge generator (extends `NoiseBasedChunkGenerator`), datapack (dimension type to y 1024, noise settings, world preset, `normal` tag), spawn via `CreateSpawnPosition`, headless probe server (wave 4)

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 02-07-PLAN.md — Pinned Docker six-target natives and jar archive, CI `natives` + six-leg `jni`, DEC-P2-02; checkpoint: push to run CI (wave 5)

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 02-08-PLAN.md — BIO-01 spike: spike `Climate.Sampler` behind vanilla multi-noise, control / TerraBlender + Regions Unexplored / tag-removed runs, DEC-P2-03 (wave 6)

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 02-09-PLAN.md — Production-path archive run, README, end-of-phase in-game checks; checkpoint: 50 m/block and ranges judgment; DEC-P2-04 (wave 7)

### Phase 02.1: Terrain quality: relief shape, horizontal scale, and old versus young range distinction in game (INSERTED)

**Existing detailed plan:** [Proportions and range age](../docs/plans/2026-11-22-2231-feat-terrain-quality-proportions-and-range-age-plan.md) (R1–R19, KTD1–KTD15, units U1–U16). The TBD fields below are the unreconciled GSD phase summary, not evidence that no plan exists. See the [vision register handoff](VISION-REGISTER.md#phase-21-folds-and-the-downstream-handoff) for boundaries with Phases 3 and 4; Phase 2.2 (Finite World) was inserted on 2026-11-24 and builds on this phase's branch.

**Goal:** A player walking the review seed finds room to breathe and can tell young ranges from old ones. The world is 25 m per block at 16 blocks per 400 m cell, so continents are twice as wide in blocks, and peaks stay below the build top with headroom (the y 700 target was dropped on 2026-11-23, DEC-P21-13). Upper-plate shortening is modelled separately from volcanism. After the first walk (2026-11-23): each subduction margin shortens, stays neutral or extends from plate motion; shortening builds a wedge attached to the arc that advances into foothills and a flexural foreland whose width follows plate stiffness; arcs stand on a finite-budget massif; extending margins open a back-arc basin. Fold structure enters height (D-12 restated), and age shapes form: young belts are sharp and folded, old belts lower, broader and gentler. Plateaus, swells, coasts and islands are out of scope (possible Phase 2.2).
**Requirements**: Plan R1–R19 (no new REQUIREMENTS.md IDs)
**Depends on:** Phase 2
**Plans:** 1 plan (U1–U16)

**Success Criteria** (what must be TRUE):
  1. `world.blocks_per_cell` sets horizontal scale; the default is 25 m per block, and world sizes validate as multiples of it.
  2. Chunk columns use a monotone cubic between cells, with no overshoot and no straight facets.
  3. The viewer cross-section samples the same per-block column as the game.
  4. Retro-arc fold-thrust belts (orogeny type 6) come from upper-plate shortening whose coupling varies along each margin; with coupling off, history is bit-identical to before.
  5. Fold relief is stored by uplift and added to height, scaled by age and strain; old belts are smoothed and lowered.
  6. Criterion 5 is restated: zero noise, zero fold amplitude and zero age smoothing give height equal to crust elevation bit for bit; `tethys report` prints peak, retro-arc area and young/old slope.
  7. The ENG-08 six-target manifests match, and the 5-seed survey is recorded in 02.1-SURVEY.md.
  8. Each subduction margin's upper-plate regime (shortening, neutral, extending) comes from plate motion in a no-net-rotation frame; all three regimes occur on every survey seed and every survey seed has a margin mixing two (DEC-P21-08).
  9. Shortening margins grow a one-sided wedge attached to the arc whose width follows accumulated shortening and cover, with foothill folds spaced wider than interior folds; shortening thickens arc crust without relabelling it (DEC-P21-05, -06, -10).
  10. Arcs stand on a finite-budget massif (a neutral arc near 45 km of crust), and extending margins open a back-arc basin with no fold-thrust belt (DEC-P21-07, -09).
  11. Flexural stiffness varies by place, so forelands beside old interior are wider than beside young crust (DEC-P21-11); belts show no straight seams where sections of different age or fold band meet (DEC-P21-12).
  12. Peaks stay below y 1023 with headroom on every survey seed (tallest y 900); `tethys report` also prints slopes by class (physical and in blocks), young belt width at 1 and 2 km, regime share, back-arc and foreland areas and wedge width against shortening, each with its filter.
  13. The user walks seed 2444543505858278042 on a rebuilt jar at the targets in 02.1-SURVEY.md (third survey AE9-AE11, second survey AE6 and AE7) and judges proportions, arc massifs, wedges, collision folds and young-versus-old ranges (human gate).
  14. Young collision belts fold only in their outer foothills; cores carry no periodic folds (DEC-P21-14, -15, -16).
  15. Where orogenic and non-orogenic ground meet, age smoothing adds no step: added boundary jump p99 at most 7 m on the survey seeds (DEC-P21-17).
  16. Shortening wedges keep the crust they absorb and taper sideways; `tethys report` fails on any cell clamped at the build top and prints collision fold-band, type-boundary and shortening-interior statistics (DEC-P21-18).

Plans:
- [x] [Proportions and range age](../docs/plans/2026-11-22-2231-feat-terrain-quality-proportions-and-range-age-plan.md) — U1–U20 implemented on feat/terrain-quality-02.1 (third survey recorded in 02.1-SURVEY.md); criterion 13 (in-game walk) open

**Status (2026-11-24):** Work was planned and executed with Compound Engineering (ce-plan / ce-work), not GSD plan files. After the third survey the user skipped the walk of the U17–U20 jar and chose to rethink world layout first (per-continent tiles read as round, small blobs). `feat/terrain-quality-02.1` stays unmerged with no PR; Phase 02.2 builds on it. Criterion 13 is deferred, not passed: the walk happens on finite-world terrain once Minecraft plays those worlds. Height up to about y 2031 and inland seas as occasional are deferred to after Phase 02.2.

### Phase 02.2: Finite World (INSERTED)

**Existing detailed plan:** [Finite World](../docs/plans/2026-11-24-1428-feat-finite-world-plan.md) (R1–R18, units U1–U13, executed with Compound Engineering). Branch `feat/finite-world`, cut from `feat/terrain-quality-02.1` at `0cdf81a`. Gate results are in [02.2-SURVEY.md](phases/02.2-finite-world/02.2-SURVEY.md).

**Goal:** Flying over a Tethys seed in the viewer feels like looking at a real world at a believable scale. One finite world per seed (default 200k blocks, accepted 100k–400k) is simulated whole: plates drift on a wrapped domain building continents of different sizes, island arcs, hotspot chains, rifted microcontinents and real ocean floor; a whole-world pass at about 800 m sets the broad landscape; 400 m regional detail is refined in the background, nearest first, and cached. The playable world has an ocean border; playing these worlds in Minecraft is Phase 02.3; an in-game wrap stays after the POC.
**Requirements**: Plan R1–R18 (no new REQUIREMENTS.md IDs)
**Depends on:** Phase 02.1
**Plans:** 7/7 plans complete (U1–U13 in the Compound Engineering plan doc; U14 in 7 GSD plans)

**Success Criteria** (what must be TRUE):
  1. The user flies over several seeds in the viewer, including review seed 2444543505858278042 and random seeds, and judges them real and to scale (human gate).
  2. A report over a fixed seed set records land share, continent count and sizes (R7, R16), count of each island type (R8), a seam statistic along region edges (R12), and creation time and peak memory per world width (R15).
  3. A determinism check builds a world in two different region orders and compares every output (R2), alongside the ENG-08 hash check.
  4. The U4 world-tectonics gate passes: continents keep sharp tectonic outlines, plates cross the world, and dispersed continents collide again.
  5. World creation at the 200k default takes at most 10 minutes and 16 GB peak memory.

Plans:
**Wave 1**
- [x] [Finite World](../docs/plans/2026-11-24-1428-feat-finite-world-plan.md) — U1–U13 committed and pushed on feat/finite-world (2026-11-25), plus world height y -512..2031 and code review fixes; U13 flyover passed; U14 done in GSD plans 02.2-01..07 (2026-11-27); PR waits on the user's review
- [x] 02.2-01-PLAN.md — U14 iteration 0: range metric, land hypsometry and upland by last setting in the world report; baselines on seeds 1, 2, 2444543505858278042 (no behaviour change)

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 02.2-02-PLAN.md — U14 iteration 1: relict orogens seeded at t0 as logged Collision events; gate, survey, flyover

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 02.2-05-PLAN.md — U14 grid smoothing: anti-aliased broad crust and smooth code boundaries; grid-step metric; survey, flyover

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 02.2-03-PLAN.md — U14 iteration 2: passive-margin rift shoulders and escarpments in the broad crust; survey, flyover (versions revised after 05: broad 7 to 8, region 6 to 7)

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 02.2-04-PLAN.md — U14 iteration 3: world-only upper-plate regime tuning; survey, flyover

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 02.2-06-PLAN.md — U14 plateaus (Colorado type): platform plateaus in broad_crust, viewer `plateau` layer, level-upland report line, world key from the run parameters; survey, flyover

**Wave 7** *(blocked on Wave 6 approval)*
- [x] 02.2-07-PLAN.md — U14 plateaus (Altiplano type): wider back-arc wedge with tapered interior folds (history change); gate, survey, flyover

**Cross-cutting constraints:** <!-- gsd:generated -->
- World creation at 196,608 blocks takes at most 600 s and at most 16,000,000,000 bytes resident on each gate seed (criterion 5)

### Phase 02.2.1: In-game world creation UI (INSERTED)

**Goal:** Creating a Tethys world in Minecraft feels designed: a clean, professional world settings screen with a live map preview, and world creation told as a story instead of a frozen loading bar. The player picks the Tethys preset, shapes the world with plain-language settings and presets while the preview updates, then watches the world being made (stages named as geology, the map filling in) and arrives only when the game is steady.
**Requirements**: TBD (defined in discuss/plan; no REQUIREMENTS.md IDs yet)
**Depends on:** Phase 02.2 (finite world, background region builder, world twin) and Phase 02.3 (the mod building finite worlds in game)
**Status:** Deferred 2026-11-25 (user) until the mod catches up: the mod's JNI still opens per-continent worlds only, so a creation screen would preview a world Create cannot build. First discuss pass saved as [02.2.1-ASSUMPTIONS-DRAFT.md](phases/02.2.1-in-game-world-creation-ui/02.2.1-ASSUMPTIONS-DRAFT.md).
**Plans:** 0 plans

**Inputs:**
- UI/UX notes from Portolan in [portolan-approach-notes.md](research/portolan-approach-notes.md) (ideas only, no code): tabs with change markers, named setting groups, picture cards, plain word-step sliders, per-row reset, presets that become "Custom · from X", a tab-aware live preview (hover readout, stats, a load meter naming its cause), effect hints, a RAM check, share codes with undo; loading named as geology with the map filling from the centre and arrival held until frame rate is steady; and its list of things to avoid.
- The user's FreeTerraForged fork at `~/repos/mine/JavaApps/freeTerraForged-Custom` (MIT, code reusable with attribution): preset editor pages, Preview2D/Preview3D, preset list, CreateWorldScreen mixins, preview request pool, cache and cancellation.

**Design bar (user):** designed well, looks professional and feels clean. The UI phase (UI-SPEC) sets the design contract before planning.

**Out of scope:** the in-game world map and minimap (later, only if wanted); playing finite worlds in Minecraft and an in-game wrap stay with the phase that owns them.

Plans:
- [ ] TBD (run /gsd-plan-phase 02.2.1 to break down)

### Phase 02.3: Finite World in Game (INSERTED)

**Goal:** The world the user flew over in the viewer is the world Minecraft builds. Creating a Tethys world opens the seed's finite world in game; walking and flying over it matches the viewer, with endless ocean past the playable edge.
**Requirements**: FWG-01, FWG-02, FWG-03, FWG-04, FWG-05, FWG-06, FWG-07, FWG-08, FWG-09, FWG-10
**Depends on:** Phase 02.2 (finite world engine, world-wide passes, background region builder and cache)
**Decided:** 2026-11-25 (user): updating the mod is its own phase after 02.2; 02.2 stays judged in the viewer only.
**Plans:** 5/7 plans executed

**Scope:**
- JNI and the chunk generator open the finite world per seed instead of per-continent tiles.
- Endless ocean beyond the playable edge (DEC-P22-06 edge decision).
- Spawn placed on a continent.
- Regions built in the background at game time, nearest the player first, using the shared cache.
- Distant terrain for Voxy / Distant Horizons from the world-wide data.
- The in-game walk deferred from Phase 02.1 (criterion 13) happens here, on finite-world terrain.
- Already done in 02.2: world height y -512..2031 at vanilla sea level, 5 m per block (mod JSONs and Java defaults).

**Out of scope:** in-game wrap (after the POC); the world creation screen (Phase 02.2.1).

Plans:
**Wave 1**
- [x] 02.3-01-PLAN.md — Tracer: the game opens the finite world through the JNI handle and chunk columns equal viewer-profile columns (shared column function, OpenWorld, pin v2, probe); Java tests re-pointed; FWG-01..10 recorded

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 02.3-02-PLAN.md — Reopen in seconds: RegionInputs history sidecar, WorldFiles in the engine, reopen path; regions byte-identical, ENG-08 unchanged

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 02.3-03-PLAN.md — Background builder nearest any player (demand, wait, foci, low-disk log); open in LevelEvent.Load; sticky failure

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 02.3-04-PLAN.md — Loading-screen progress (S1): engine stage ids and per-step history hook, JNI progress polling, client overlay, lang keys, UI-SPEC stage list corrected

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 02.3-05-PLAN.md — Spawn on a continent, spawn regions warmed before join (S2), old-save refusal and creation-failure messages (S3), in-process memory logged

**Wave 6** *(blocked on Wave 5 completion)*
- [ ] 02.3-06-PLAN.md — Distant terrain: non-waiting LOD reads, fillLodTile for the TethysVoxy add-on, DH re-requests, docs/distant-terrain.md

**Wave 7** *(blocked on Wave 6 completion)*
- [ ] 02.3-07-PLAN.md — Gate: default-width game-equals-viewer checks on both seeds, six-target jar, user-gated install into Tethys-Test, the user's walk and flight

### Phase 3: Rivers Drain the Continent
**Goal**: Rivers evolve with the finite world’s terrain and exposed rock. Headwaters join into trunks, rivers incise valleys and plateaus, and each system reaches the sea or a lake. The viewer and report show how the network formed and how its water levels connect.
**Depends on**: Phase 1 and Phase 01.2 (erosion is tuned on the tectonic base; sequenced after Phase 2 to retire native and biome risk first; no technical dependency on Phase 2)
**Requirements**: GEO-01, WAT-01, WAT-02, WAT-03, WAT-04, PERF-01, VWR-05, VWR-06, VWR-07, VWR-08, VWR-09
**Scope note (2026-11-26, user decision; 02.2-CONTEXT.md "Plateaus"):** canyons cut into the Phase 02.2 plateaus (Colorado-type platform plateaus from plan 02.2-06, Altiplano-type back-arc plateaus from plan 02.2-07) are an explicit Phase 3 goal. The broad `plateau` layer and the history's `cover_thickness` mark where lifted flat-lying strata sit (02.2-PLATEAU-RESEARCH.md "What Phase 3 needs"). Phase 3 planning must also read the finite world's fields, since this section still describes one continent.
**Fold-to-erosion note (2026-11-26, user, from a reviewer suggestion):** criterion 3 already has hard bands standing as ridges. Phase 3 should go further and test letting erosion, not the direct fold-height term, make fold ridges.
- **Inputs that already exist:** `uplift_layers` (uplift.rs, around :801) already varies the uplift rate and emits hard and soft rock bands. `relief_height` (relief.rs, around :287) turns `fold_relief` straight into metres.
- **Experiment 1:** take an old, inactive belt with its drainage basin, set the direct fold height to zero, and erode with the existing rock bands. Check whether rivers cut the soft bands, leave ridges along the geology, and cross them through water gaps.
- **Active belts:** keep active and reactivated belts (by last deformation age) rising through the localized uplift rate. Check whether the minimum uplift rate for old belts keeps ancient folds dictating the skyline; that includes the 02.2 relict orogens.
- **Comparison before changing defaults:** today's terrain, erosion without direct fold height, and the same with uniform erodibility, plus a young belt as a control. Compare ridge continuity, river crossings and the broad profile.
- **Constraints:** relief.rs and uplift.rs are shared with the per-tile pipeline, which is why this waits for Phase 3. Removing fold height without erosion would just flatten the ranges.
**Success Criteria** (what must be TRUE):
  1. In the viewer, trace a river from its headwaters and inspect bed elevation, water-surface elevation and discharge along the route. The channel is cut into the land. Its water surface stays level or falls downstream, tributaries meet at a shared water elevation, and each lake meets its inflows and any active outlet at its recorded level. The trace continues through an overflowing lake, ends in a terminal lake in a closed basin, or reaches the sea at sea level.
  2. After each height-changing stage, `tethys report` includes the river and lake inventory and shows zero leaking rivers, broken routes, or water-profile violations (WAT-04). Any failure has a location on the check overlay.
  3. The viewer shows exposed-rock hardness. Under equal discharge, channel slope and uplift, hard rock incises more slowly. On a natural basin, compare the relief and continuity of resistant ridges and the gaps where rivers cut through them.
  4. The user clicks any cell and sees its downhill trace, changes a stage parameter, reruns from that stage, and compares before and after with a swipe and a difference map, with no special-case patch involved; `tethys diff runA runB` gives the same comparison as stat deltas, difference heat maps and changed features for an agent.
  5. Wall-clock time and peak memory for one continent at 4k, 8k and 16k (cores noted) are recorded by a repeatable command with no pass threshold, and the speed target is then set from those numbers.

  6. Review river quality on seeds held out from tuning. Compare surveyed Tethys basins with FTF Uplift, Rolling Highlands and field examples at comparable scales. Record where each produces the more plausible river and where evidence is inconclusive. Compare channel and valley profiles, junctions, and lake outlets using the [Phase 3 comparison protocol](research/phase-3-erosion-sources.md#how-to-judge-tethys-rivers). Include a river crossing a regional boundary and check that its outlet, discharge and water elevation agree from either side.

**Handoff to Minecraft.** Phase 5 samples the recorded river route, bed and water surface when placing blocks (COL-04 and COL-05). The downstream link also gives a direction through flat reaches and bends if gameplay currents are added later. Boat forces and flow particles are optional gameplay work.

**Plans**: TBD
**UI hint**: yes

### Phase 4: Climate and Coasts, Scenes Emerge
**Goal**: Climate, glaciation, sea-level change and sediment turn drainage into complete landscapes, so a glaciated fjord coast (Scene A) and a river basin to a delta or estuary (Scene C) appear on seeds that have the right conditions, found by survey and not authored, and show up in game as vanilla biomes.
**Depends on**: Phase 3 (and Phase 2 for the in-game biome source)
**Requirements**: WAT-05, WAT-06, WAT-07, CLM-01, CLM-02, CLM-03, BIO-02, EMG-01
**Success Criteria** (what must be TRUE):
  1. The viewer shows temperature, rainfall and humidity layers with wet windward coasts and dry rain-shadow leeward sides of ranges, and a humidity band along rivers so dry regions have green river valleys.
  2. Stepping through the stages on a cold, wet, mountainous coast shows glacial U-valleys with hanging valleys, then fjords with skerries once sea level rises; on a large humid lowland that drains to the sea it shows a delta or estuary built from deposited sediment.
  3. A seed survey renders many seeds side by side with overviews and inventories; Scene A and Scene C seeds are picked from it, and no stage or code path branches on a landform name or a specific seed.
  4. The six vanilla multi-noise parameter maps exist as layers, with river corridors carrying valley values whose width scales with discharge and a minimal override layer for lakes, delta or estuary transitions and fjord walls.
  5. In game, biomes come from those parameters: river biomes cover the simulated river corridors, no ocean biomes appear inland except by deliberate choice, and Regions Unexplored biomes appear in a TerraBlender pack (or the recorded fallback mapping is in effect).
  6. Every stretch of coast carries a type from its tectonic setting, river sediment supply and wave exposure: steep rocky coasts on active margins, broad sandy shores where rivers deliver sediment, pocket beaches between headlands, and shingle or cobble where sand is scarce (beach decision 2026-11-23; VISION-REGISTER V23/V25).
**User note (2026-11-26, Phase 02.2 flyover):** some coastlines should be steep and cliffed, like the Pacific Northwest (wave-cut cliffs and uplifted marine terraces on active margins), not only gentle ramps. Coast work here must not smooth active margins flat. Block-scale cliff faces belong to Phase 5.
**Plans**: TBD

### Phase 5: Block-Scale World
**Goal**: What the engine simulated holds at block resolution in game: water sits where the maps say, rock strata show in cliffs and headlands, caves never drain water, and nothing leaks.
**Depends on**: Phase 2, Phase 4
**Requirements**: GEO-02, COL-04, COL-05, COL-06, CHK-01
**Success Criteria** (what must be TRUE):
  1. Walking a river in game, it is cut into the land, lakes sit at their own levels with the river leaving at the outlet level, and the sea is at sea level, with no vanilla aquifer-placed water; a block-level check over a generated area counts 0 leaking river blocks.
  2. Narrow fjords, estuary channels and islets that are only a few cells wide on the map read correctly at 1:1, both in game and in a 1:1 `tethys render` of the column function's output.
  3. Cliffs, headlands and waterfalls show layered rock: block materials follow the rock layer at depth, hard bands stand as cliffs, and stone types vary with the layer.
  4. Vanilla-style caves still generate, but a scan finds none within N blocks under sea, lake or river beds.
  5. Beaches follow the Phase 4 coast types in game: sand, gravel, cobble or rock by type, with smooth block-scale gradients from water to land and no steps or terraces on sandy shores.
**Plans**: TBD

### Phase 6: Blocky 3D View and POC Sign-off
**Goal**: The developer can fly over exactly what Minecraft will build, an agent can capture 3D snapshots, and the POC is demonstrated end to end on seeds chosen by survey.
**Depends on**: Phase 5
**Requirements**: VWR-10, VWR-11, PERF-02, POC-01
**Success Criteria** (what must be TRUE):
  1. In the browser the user can orbit or fly a blocky 3D view at continent zoom (16-32 blocks per voxel), region zoom (8) and block zoom (1:1 for about 512x512 blocks), with sea and each lake at its own level; block zoom matches what the game builds for the same area.
  2. Named 3D camera presets are captured headlessly and appear in `tethys report` output.
  3. Chunky pregen of a fixed area is timed, with land chunks and ocean chunks reported separately, the continent simulation time reported separately, and a comparison with vanilla and FTF at the same settings; no threshold applies.
  4. On the survey-chosen seeds the viewer shows Scene A and Scene C stage by stage, all counted checks pass on the final pipeline (0 leaking rivers, every river ends at the sea or a lake, byte-identical files in any order on the 3x3 grid, time and peak memory recorded at 4k, 8k and 16k), the in-game slice builds those scenes, and the user judges whether it looks like what was meant.
**Plans**: TBD
**UI hint**: yes

## Progress

**Execution Order:**
Phases execute in numeric order: 1 → 1.1 → 1.2 → 2 → 2.1 → 2.2 → 2.2.1 → 3 → 4 → 5 → 6

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. Deterministic Engine and First Look | 9/9 | Complete    | 2026-11-18 |
| 01.1. Native Viewer Application (INSERTED) | 5/5 | Complete    | 2026-11-18 |
| 01.2. Tectonic Continent Base (INSERTED) | 18/18 | Complete    | 2026-11-21 |
| 2. Native Bridge and First Chunks | 9/9 | In Progress | - |
| 02.1. Terrain Quality (INSERTED) | 1/1 (U1–U20) | Walk deferred | - |
| 02.2. Finite World (INSERTED) | 7/7 | Complete    | 2026-11-27 |
| 02.2.1. In-game World Creation UI (INSERTED) | 0/TBD | Deferred (waits for finite worlds in the mod) | - |
| 3. Rivers Drain the Continent | 0/TBD | Not started | - |
| 4. Climate and Coasts, Scenes Emerge | 0/TBD | Not started | - |
| 5. Block-Scale World | 0/TBD | Not started | - |
| 6. Blocky 3D View and POC Sign-off | 0/TBD | Not started | - |

## Backlog

### Phase 999.1: World tectonics layers in the world view (BACKLOG)

**Goal:** [Captured for future planning] Save a coarse snapshot of the world tectonics history (`WorldHistory`: plate_id, crust_type, boundary_type, closing and shear rates, orogeny_type, event_id and the other tectonics layers) as a new world file beside the broad and region files. Add a "Tectonics" `WorldStage` in `tethys-render/src/world.rs` so the world view's stage dropdown shows plates and boundaries across the whole world, and expose it through the `/world` twin. Today only the per-tile view (`tethys-viewer --tile`) has these layers, because the finite-world run keeps the history in memory and never writes it.
**Notes:** New file format and a world cache key bump (cached worlds regenerate). Also lets the mod reopen a world without replaying tectonics (see `02.2.1-ASSUMPTIONS-DRAFT.md` assumption 8).
**Requirements:** TBD
**Plans:** 0 plans

Plans:
- [ ] TBD (promote with /gsd-review-backlog when ready)
