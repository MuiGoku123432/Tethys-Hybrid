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
- [x] **Phase 02.4: Physical engine: layered mantle and subduction** (INSERTED) - Mantle flow solved per depth layer and a semi-analytic subduction model replace swell noise, fixed plumes and the regime rule, on today's history (completed 2026-11-29; three target rows open)
- [x] **Phase 02.5: Physical engine: lithosphere spike** (INSERTED) - A small measured test of force-balanced plates and a thin viscous sheet; go or no-go on the swap (**no-go 2026-12-02**, DEC-P25-04; parked on `spike/02.5-plate-physics`)
- [x] **Phase 02.6: Room to breathe** (INSERTED, replanned 2026-12-02, DEC-P25-06) - Kinematic history: plates slow on contact instead of freezing, continents disperse without jamming, the attractors and the cut stop piling land in the middle; measured first, flown after the contact rule and at the end (closed 2026-12-05, DEC-P25-16; 36 of 42 fresh worlds approved; close-out `02.6-CLOSE.md`)
- [x] **Phase 02.7: Thin-sheet belts, plateaus and rifts** (INSERTED, replanned 2026-12-02; completed 2026-12-08, DEC-P25-27) - The plate-free thin sheet, driven by kinematic plate motion, makes belts, plateaus and rifts instead of fixed zone widths
- [ ] **Phase 02.8: Interiors, foothills, belt edges, islands** (INSERTED, replanned 2026-12-02) - Relief inside the 400 m cell, foothills and foreland steps, belt edges as walls, mid-size continental islands and island arcs, passes; carries the old 02.7 goal and baseline
- [ ] **Phase 02.9: Strength with memory** (INSERTED, optional, replanned 2026-12-02) - Strength that weakens with strain and heals, applied to the sheet
- *Superseded 2026-12-02 (DEC-P25-06):* the old 02.6 "Physical engine: history swap", 02.7 "Physical engine: belts, foothills and old ranges" and 02.8 "Physical engine: lithosphere with memory" scopes, kept below under "Superseded scopes" for the record.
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
**Plans:** 6/7 plans executed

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
- [x] 02.3-06-PLAN.md — Distant terrain: non-waiting LOD reads, fillLodTile for the TethysVoxy add-on, DH re-requests, docs/distant-terrain.md

**Wave 7** *(blocked on Wave 6 completion)*
- [ ] 02.3-07-PLAN.md — Gate: default-width game-equals-viewer checks on both seeds, six-target jar, user-gated install into Tethys-Test, the user's walk and flight

### Phase 02.4: Physical engine: layered mantle and subduction (INSERTED)

**Goal:** Two physics modules that do not depend on the plate model run on today's kinematic history: a depth-layered mantle flow solve and a semi-analytic subduction model. They replace the swell noise, the world-fixed plumes, the upper-plate regime rule and the fixed arc offset, and they stay useful whether or not the lithosphere swap (02.5, 02.6) goes ahead.
**Requirements**: MAN-01, MAN-02, MAN-03, MAN-04, MAN-05, SUB-01, SUB-02, SUB-03, PHY-01, PHY-02, PHY-03, PHY-04
**Depends on:** Phase 02.3 (the game builds the same world as the viewer, so both change together through the shared column function)
**Decided:** 2026-11-28 (user): Phases 02.4 onward are the new engine section. They replace the earlier Phase 02.4 "Mountain belts and Minecraft-scale relief", whose goal, baseline and criteria are carried in Phase 02.7.
**Plans:** 5/5 plans complete
**Verdict:** 2026-11-29 (user): approved, no worse than kinematic, architecture sound, three target rows open (broad slab-driven basins and highs, uplift rate, hotspot swell width). The holes inside continents on the review seed appear in both modes, so they are not caused by this phase. Creation met the 10 min bar only with 4 region workers (525.7 s; 661.9 s on the default 1 worker). Open items are listed under "Carried from 02.4" below.

**Engine section (Phases 02.4 to 02.9), shared context:**
- **Decision.** The user wants to try the physical simulation route, in the same repo, by swapping the plate history. This invokes the fallback DEC-P12-01 reserved. The kinematic history stays as the baseline until the physical one wins a flyover.
- **Model (front-runner, user 2026-11-28).** Plates moved by force balance (slab pull, ridge push, mantle drag, collision resistance); continental lithosphere as a thin viscous sheet with a strength map, so crust thickens by mass balance; a 3D mantle solved per depth layer (viscosity varies with depth only). True 3D convection is parked on cost.
- **Swap point.** `world_history_reporting(...)` returning `WorldHistory`; the cut, broad pass, regions, column function, JNI and viewer read only that struct. Most crust, uplift, relief, broad and region code reads physical quantities (thickness, age, strain); the rule labels (orogeny codes, `wedge_position`, `belt_pos`, `belt_fill`, `upper_plate_regime`) are read in few places. So there is no full adapter (user 2026-11-28): physical fields pass through, belt type comes from a classifier, and the rule leftovers are uprooted (Phase 02.6).
- **What the user is building for.** Realistic geography with the grandness of Earth and a fantastical feel; long travel by Create trains (including physics trains, Loconautics) and Create Aeronautics airships; long views with Voxy. The landform list is the [vision register](VISION-REGISTER.md).
- **Five rules every phase in this section is judged by (rules 1 to 4 user-approved 2026-11-28, rule 5 on 2026-11-29; Phase 02.4 was planned and gated on the first four):**
  1. *Horizon rule:* the next big landform is visible before it is reached.
  2. *Walls, not spikes:* ranges rise as high fronts out of flat ground, with high bodies, not narrow spines.
  3. *Routes exist:* every range can be crossed somewhere (passes, valleys) and every basin can be reached; grades and curve room matter for trains.
  4. *Reads from the air:* from altitude the geography makes sense as one system.
  5. *Room to breathe:* continents are separated by real seas, not channels, and land is spread across the map, not piled in the middle.
- **Research** (in `docs/research/`, copies of the claude.ai Tethys project docs): `2026-11-28-tectonic-engine-options-findings.md` (options and ranking), `2026-11-28-physical-engine-decisions.md` (the user's decisions), `2026-11-28-mantle-swell-and-hotspot-targets.md` (targets for 02.4), `2026-11-28-intraplate-uplift-findings.md` and `2026-11-28-sub-cell-relief-findings.md`. Papers were read at abstract level only and no PDFs were saved; each phase starts with a full read of its sources.
- **Fallback.** If the 02.5 spike fails, the section continues as physics modules on the kinematic history: 02.6 is dropped and 02.7 is re-scoped. The 02.4 items marked "no-go" below then move into the re-scoped 02.7. Rule 5 (room to breathe) becomes the re-scoped 02.7's first task, before belts (user 2026-11-29). It makes two changes, in Physical mode only (Kinematic stays frozen as the baseline): plates slow on contact in proportion to the contact instead of stopping, and the attractor pull toward the window middle is spread out or removed. It uses the same spacing checks and bars as 02.6.
- **Outcome (2026-12-02).** The 02.5 spike was a no-go (DEC-P25-04). The fallback above is superseded by the replan (DEC-P25-05, DEC-P25-06, `.planning/KINEMATIC-REPLAN.md`): the history rules may be re-tuned on the default path, `physical.rules = kinematic` stays frozen and pinned, and today's Physical is pinned as the selectable legacy setting. Where the items below say "No-go: ... re-scoped 02.7", read the new homes: the freeze, spacing checks and room to breathe go to 02.6; the 02.4 target rows that depend on moving plates (slab basins, uplift rate, slow-plate swell width, seed 3 land share) are re-measured at the end of 02.6 and again in 02.7; belts and the WR-02 remainder go to 02.7; islands, foothills, passes, block-scale relief and the microcontinent test go to 02.8; strength with memory is 02.9.
- **Baselines and widths (user 2026-11-29).** The baseline for the spacing bars (02.6) and the islands numbers (02.8; 02.7 before the 2026-12-02 replan) is `physical.rules = kinematic` at the default width on the same seed set, beside the pinned legacy Physical (DEC-P25-05). Comparisons are over the set (median and worst seed), not seed for seed. Every go/no-go and cost number is taken at the default width; smaller worlds are smoke tests only, because results shift with width (the step compression factor is 0.58 at 98,304 blocks and about 1.15 at the default width; the uplift rate goes from 1-2 to 10-16 m/Myr).
- **Carried from 02.4 (open items, 2026-11-29; numbers in `02.4-SURVEY.md`).** Each item names its home phase, and what happens to it if 02.5 is a no-go.
  - *History time.* The physical history takes 373-400 s against the 240 s tectonics bar (about 160 s more than the bar at worst). Creation is 525.7 s with 4 region workers (74 s of headroom under 10 min) and 661.9 s with the default 1 worker (62 s over). Home: first task of 02.5. No-go: still needed before 02.7 adds compute. Budget (user 2026-11-29): no change now; both bars stand until the 02.5 profile. Then choose between 4 region workers by default (only if peak memory stays under 16 GB and output is byte-identical at any worker count) and a revised 240 s history bar. The 10 min creation bar stays. **Resolved in 02.5-01 (2026-11-30):** profiled at the default width: Physical 336.1 s, Kinematic 324.5 s today (the ~160 s does not reproduce; 96 % of the history is the plate machinery the swap replaces); creation 535.3 s with 1 worker, 415.6 s with 4, peak 5.64 GB, output byte-identical. User chose 4 region workers by default; the history bar is 520 s and the spike bar S = 507.8 s (DEC-P25-01).
  - *The freeze.* A contact of about 0.2 % of a plate's continental cells stops the whole plate; 85-98 % of plates are stalled by the end, and 72-92 % of present trench cells have both plates stalled. Regime, dip and trench speed still read nominal motion. Home: 02.5 (main motivation) and 02.6 (realised motion everywhere). No-go: the wall rule needs a softer contact on the kinematic history (plates slow on contact rather than stop), because the open target rows below depend on moving plates.
  - *Broad slab-driven basins and highs.* Target 300-1,000 m over 400-1,000 km. Slab lows measured 150-400 m, and there is no slab-driven high. Home: re-measured in 02.6 after the swap. No-go: re-measured in 02.7 after the softer contact.
  - *Uplift rate.* Target 50-150 m/Myr. Positive-rate p99 measured 10-16 m/Myr at the default width, because the last 60 Myr of dynamic topography is nearly stationary. Home: re-measured in 02.6 (moving plates and slabs). No-go: re-measured in 02.7; if still far off, the user decides whether to restate the target for this model.
  - *Hotspot swell width.* **Met on fast plates (2026-11-30, user).** Swell width is measured across the swell at half its height from now on. The two plume swells on plates faster than 30 mm/yr are 565 km (48 mm/yr) and 487 km (68 mm/yr), inside 300-600 km; by area they read 760-860 km. The plume filter and head size stay as they are. Still open: the "wider under slow plates" rule (DEC-P24-03); plume swells over slow, mostly stalled plates are 773-952 km at half height. It is revisited in 02.6 once plates stop freezing. No-go: 02.7.
  - *Seed 3 land share* (watch item): 8.9 % in Physical against the 25-35 % band (Kinematic 18.2 %). Re-checked in the 02.6 world gate. No-go: re-checked in 02.7.
  - *Retro-arc wedge does not follow the arc* (code review WR-02). Under Physical rules the arc and back-arc move to each trench cell's arc distance (20-300 km), but the fold-thrust wedge still starts at the fixed 50 km, so it can overlap the arc or sit trenchward of it. Home: 02.6, where fold placement reads strain. No-go: 02.7. Update 2026-11-30: a one-line change now shifts the wedge's arc-side edge with each front cell's arc, so it follows the arc; what stays for 02.6 is the scalar `tectonics.arc_distance_m` meaning and the massif/back-arc base.
  - *Small test debts.* The Physical-only region seam (0.11 m over its bar), the chain-age check on plates at rest, the fringe piece counted as a slow-plate swell, and two ignored failures that predate 02.4 (no rifted microcontinent on seed 1 at 98,304 blocks; border-band drowning). Home: 02.6. No-go: 02.7. Also: the Windows peak-memory game-bridge test (`thePeakResidentMemoryOfTheProcessIsKnown`) got a fix on 2026-11-30 (`K32GetProcessMemoryInfo`, commit 99dace6). It failed on `main` too, and it has not yet run on Windows: CI run 46373829091 could not start the game-bridge jobs because of an account billing limit. Confirm it on the next CI run with game-bridge jobs.
- **Carried from 02.5 (2026-12-01/02; `02.5-SPIKE.md`).** The plate-physics items (trench tie, band width in km, solver speed research) are parked with the spike on `spike/02.5-plate-physics` (tag `spike-02.5-final`) and apply only if plate physics is revisited. Where weak bands come from and the progress readout go to 02.7.
  - *The equal-age trench and the capped synthetic drive.* At a converging seam of equal-age ocean the lower label always wins the claims (`Claim::beats`), so the other plate loses ocean, and the contact setups' synthetic drive, capped per face, falls with it (plate 1 to 0.72-0.90 of its drive). Left for now (user 2026-12-01). Parked with the spike (was an open decision for the old 02.6): unequal ocean ages so the downgoing side is physical, or a drive that does not fall when a plate subducts. The ridge split (new ridge ocean shared evenly, `c63b3c1`) is done; this is the trench half.
  - *Weak-band width in km, not cells* (logged 2026-12-01, Extension Gate A; parked with the spike, and worth applying to the 02.7 sheet's weak zones). The bands are `plates::BAND_CELLS` = 2 cells a side on every grid, so their width in km, and with it the drive the calibration needs, changes with the grid; that is the cause of the 512-vs-256 contact-bar flip (02.5-SPIKE.md "Extension Gate A" section 1). Set the band width in km.
  - *Where weak bands come from in a real world run* (logged 2026-12-01; home 02.7). The range and rift tests of plan 07 placed their weak bands by hand; a world run needs a source for them (old sutures, rifts, inherited strength).
  - *Progress readout during world creation* (user 2026-12-01, with DEC-P25-03; home: whichever phase first makes creation run long, at latest 02.7). Whenever creation runs past a few minutes, a progress readout during world creation is a requirement, because people wait on a pregen.
  - *Solver speed research, on hold* (user 2026-12-02). The 1 Myr seed run needed about 6,500 solver passes per solve (40.6 s) against about 1,100 (8.8 s) in the two-plate contact test, so creation was about 97 min. Research leads (rigid-plate deflation, removing plate interiors from the solve, Newton-Krylov, Krylov recycling, matrix-free stencil, threads; GPU ruled out) are in the doc "02.6 research: making the lithosphere solver faster" (https://claude.ai/artifact/SsLPM4JBpykX3aTC7kib7f). Parked with the spike after the no-go.
  - *Plate-free thin sheet on the kinematic line* (2026-12-02, after DEC-P25-04). New module `tethys-engine/src/stages/sheet/`, written fresh from tag `spike-02.5-final` without the plate path (no merge, no cherry-pick): `6e7f8b9` sheet core (grid, `sheet.*` params, power-law solve, GPE, crust transport), `ade914c` multigrid + Anderson path (`sheet.solver`), `5495f99` landform setups, detectors and `tethys sheet`. Byte-identical to `tethys spike` for the indenter, Houseman-England, weak zone and rift at 384 / cap 100 on both solvers.

**Scope:**
- Mantle: flow driven by slab and plume density on the wrapped domain, solved per horizontal wave with the engine's own FFT (Hager and O'Connell type). Outputs dynamic topography with a rate and an age, plume positions that plates drift over, and a basal drag field for 02.5.
- Subduction: trench motion, slab dip and arc distance per margin from slab buoyancy and plate motion (Royden and Husson type), giving the shortening, neutral or extending regime behind the arc.
- Swell and hotspot targets to tune toward are in `docs/research/2026-11-28-mantle-swell-and-hotspot-targets.md`: broad swells 300-1,000 m high and 400-1,000 km across, hotspot swells 400-800 m and 300-600 km, growth 50-150 m/Myr, each with a rate and an age.
- Hotspot tracks are recorded on continental crust too (position and age), drawn by nothing yet, so the deferred volcanic landforms can be added later.
- Start with a full read of Hager and O'Connell (1978, 1981) and Royden and Husson (2006), and a derivation for a flat periodic domain.

**Out of scope:** plate motion (still kinematic here); sub-cell relief; river valleys; calderas, hotspot lava plains, flood basalt plateaus, geysers and hot springs (register family V20, deferred until after the POC, user 2026-11-28).

**Success Criteria** (draft, to confirm in discuss-phase):
  1. On the world path, swells come from the mantle solve and regimes from the subduction module; `tethys report` traces each regime and the largest swells (up to eight, the rest counted) to their causes (reworded 2026-11-29, user). The swell noise and the regime offset rule are removed or switched off by default.
  2. On seeds 2444543505858278042 and 1: hotspot chains age along plate motion, arc distance varies with slab dip, and all three upper-plate regimes still occur.
  3. Game columns equal viewer columns (0 differences); ENG-08 manifests and determinism hold; creation stays within 10 min and 16 GB at the default width.
  4. The user flies both seeds in the viewer and judges swells, volcanic chains and arcs no worse than before, against the four rules (human gate).

Plans:
**Wave 1**
- [x] 02.4-01-PLAN.md — Tracer: world-only `physical.rules` toggle (hashed into the world key) to slab ledger to layered mantle solve to dynamic topography in broad elevation and the report; Kinematic pinned bit for bit; A/B from viewer, game and CLI; MAN/SUB/PHY IDs recorded

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 02.4-02-PLAN.md — Subduction module: trench velocity from slab buoyancy and plate motion drives the regime (cause traced), dip from age, convergence rate and upper-plate velocity, per-cell arc distance

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 02.4-03-PLAN.md — Plumes emerge at solved upwellings; plume buoyancy raises hotspot swells; swell source (slab or plume, depth, amplitude) in the report

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 02.4-04-PLAN.md — Snapshot solves give uplift rate and age; basal traction stored for 02.5; continental hotspot tracks and their thermal sinking

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 02.4-05-PLAN.md — Gate: default-width confirmation and survey (swell_at verdict), game equals viewer, determinism, ENG-08, time and memory, DEC-P24 records, the user's flyover of both seeds

### Phase 02.5: Physical engine: lithosphere spike (INSERTED)

**Goal:** A small, measured test answers whether force-balanced plates and a thin viscous sheet can replace the kinematic history: does the physics produce the landforms without rules naming them, and what does it cost at world size.
**Requirements**: LIT-01, LIT-02, LIT-03, LIT-04, LIT-05, LIT-06, LIT-07, LIT-08, LIT-09
**Depends on:** Phase 02.4 (the mantle drag field and the subduction module feed the plate forces)
**Plans:** 6/9 plans executed

**Why (from 02.4):** on the kinematic history a contact of about 0.2 % of a plate's continental cells stops the whole plate, and 85-98 % of plates are stalled by the end. In the physical model, plates slow and deform on contact and do not stop dead. The spike must show that.

**Scope:**
- First task, before any new compute: profile the 02.4 physical history (373-400 s against the 240 s tectonics bar) and state the headroom left under the 10 min creation bar (525.7 s with 4 region workers, 661.9 s with 1). The user then picks 4 workers by default or a revised bar.
- Force-balanced plates and a thin viscous sheet with a strength map (old sutures, rifts, cratons) on a small wrapped grid, outside the world pipeline, rendered through `tethys-render`.
- Written under the engine's determinism rules and on its grid types so it can be promoted, not discarded (PROJECT working rules).
- Cost measured and extrapolated to the default world; the grid the sheet can afford is stated. Go/no-go and cost numbers are taken at the default width; smaller grids are smoke tests only.
- Read first: England and McKenzie (1982, with the 1983 correction), the plate force papers, and the Tectonic Explorer source (MIT) as a working reference for force-balanced plates.

**Success Criteria** (confirmed in discuss-phase 2026-11-30; details in `02.5-CONTEXT.md`):
  1. Synthetic setups and one seed run (from the kinematic t=0 layout, no attractors, no scripted rifts) show, with no rule naming them and each beside a render: a belt at least 300 km wide with ground at least 2 km high over at least 200 km behind it; a range at least 500 km from the nearest plate boundary, at least 1,000 m above the ground on both sides and at least 200 km long; a rift with crust thinned by at least 30 % over at least 50 km width and 300 km length. All three pass on the sheet grid that meets the time budget. The indenter is sanity-checked against Houseman and England (1986).
  2. First task: the 02.4 history is profiled before new compute. The physical history (plates, sheet, mantle) fits 400 s at the default width with 4 workers, restated after the profile against the real bar (creation under 10 min at the default width; **bar changed 2026-12-01, DEC-P25-03: creation at most 60 min, ideally 12-20 min, the extension's Gate B kill line T_seed < 3,507.8 s**); peak memory with 4 workers is reported against 16 GB; if the sheet does not fit, the coarser grid that does is stated.
  3. Byte-identical output on macOS and Linux (local Docker run, CPU architecture recorded; 02.6 still needs the six-target CI run).
  4. Contact test in two cases, speeds before and after reported: a small contact (about 0.2 % of the continental area) leaves both plates at 80 % or more of their earlier speed; a large head-on contact (at least a quarter of the facing margin) slows both more than the small case, and neither stops within 20 Myr.
  5. The seed run reports whether the opening supercontinent breaks up on its own, and the room-to-breathe numbers at the end (median sea gap, land spread middle against rim, share of plates stalled).
  6. A recorded go or no-go by the user. Go leads to 02.6; no-go takes the fallback in the shared context above.

Plans (waves run one after another: they share one working tree with no worktrees, and the default-width timing runs need a quiet machine):
**Wave 1**
- [x] 02.5-01-PLAN.md — First task, no new compute: profile the 02.4 history at the default width (/usr/bin/sample), creation time and peak memory with 1 and 4 region workers, byte identity, the budget restatement rule; the user picks 4 workers by default or a revised history bar; pre-spike ENG-08 manifest

**Wave 2** *(blocked on Wave 1 completion)*
- [x] 02.5-02-PLAN.md — Tracer: thin viscous sheet on the torus to a `tethys spike` report line, render and field dumps; then the FFT-preconditioned power-law solver with analytic tests

**Wave 3** *(blocked on Wave 2 completion)*
- [x] 02.5-03-PLAN.md — Reach the 02.4 assets (pub(crate), the pre-seaway opening, pins unchanged); continental GPE and the thread-count test; cost gate at 256, 384 and 512 at the default width fixes the budget grid

**Wave 4** *(blocked on Wave 3 completion)*
- [x] 02.5-04-PLAN.md — Plates in the same solve: rigid oceanic plates as constraints with force and torque rows, the drag field, label transport, boundaries and breakup

**Wave 5** *(blocked on Wave 4 completion)*
- [x] 02.5-05-PLAN.md — Plate drivers: one GPE column model (ridge push), slab pull and trench suction from the spike's slab ledger, mantle traction with plumes, the plate-forces line

**Wave 6** *(blocked on Wave 5 completion)*
- [x] 02.5-06-PLAN.md — Contact test: small (about 0.2 %), large head-on and a five-size sweep at the default width, speeds before and after

**Wave 7** *(blocked on Wave 6 completion)*
- [x] 02.5-07-PLAN.md — Landforms: detectors for the three bars, indenter with the Houseman-England check, weak-zone range, rift, renders, and the grid-miss procedure

**Wave 8** *(blocked on Wave 7 completion)*
- [~] 02.5-08-PLAN.md — (seed runs done; the rest stopped by the no-go) Seed run from the closed-seaway opening with a slab ring: breakup verdict, room-to-breathe, stalled and slowed, speed band against the kinematic baseline; one drag calibration; full-run cost and memory

**Wave 9** *(blocked on Wave 8 completion)*
- [~] 02.5-09-PLAN.md — (only the go/no-go recorded; determinism not run) Determinism (threads, macOS against arm64 Docker Linux), no-world-change proof, the go/no-go evidence table and the user's recorded go or no-go

### Phase 02.6: Room to breathe (INSERTED, replanned 2026-12-02)

**Goal:** On the kinematic history, continents are separated by real seas and land is spread across the map: plates slow on contact in proportion to it instead of freezing, dispersing pieces do not jam, and the attractors and the cut stop piling land in the middle. The history rules are re-tuned behind world-only `history` settings; `physical.rules = kinematic` stays frozen and today's Physical stays selectable as the pinned legacy setting (DEC-P25-05).
**Requirements**: TBD
**Depends on:** Phase 02.5 (no-go recorded)
**Plans:** 1 plan (more after the measure step)
**Context:** `.planning/phases/02.6-room-to-breathe/02.6-CONTEXT.md`; audit and order in `.planning/KINEMATIC-REPLAN.md`.

**Order (DEC-P25-06):**
1. Measure only: room-to-breathe lines in `tethys report --world`, today's Physical pinned, the "before" numbers and renders on seeds 1, 2 and 2444543505858278042, the audit's two guesses tested, cut options with renders. Stop for the user; the bars are revisited.
2. Contact rule: slowing in proportion to contact, overlap turned into thickening, welded partners slow; world path only. Then a three-seed flyover, and the remaining steps are re-ranked from it.
3. Dispersal geometry and the start layout.
4. Attractors and the cut (change the cut, keep no continent sliced by the border).
5. Land fraction only if the flyover asks for more sea, within 25-35 % (DEC-P22-06).

**Success Criteria** (starting bars, revisited after step 1; median and worst over the three seeds at the default width):
  1. Speed-rule stalled (10 Myr mean under 5 mm/yr) under 25 % at 60 Myr and under 40 % at the end.
  2. Median sea gap at least 500 km, and the worst sea gap above a floor set from the "before" numbers; the share of coast facing open sea is reported.
  3. Land spread middle/rim at most 1.2, and breakup: at least 3 continents of 40,000 km2 or more with the largest under 50 % of the land.
  4. Land share stays in 25-35 %; no continent is sliced by the border; the kinematic and legacy pins, the per-tile pins and ENG-08 hold; game columns equal viewer columns; creation within DEC-P25-03.
  5. The user flies before and after on the three seeds and judges room to breathe better and the other four rules no worse (human gate). Numbers support the flyover and do not replace it.

Plans:
- [x] 02.6-01-PLAN.md - Measure only: room-to-breathe report lines, legacy pin, the "before" on three seeds with renders, guesses, bars and cut options
- [x] 02.6-02-PLAN.md - Contact rule behind `history.contact = proportional` (legacy default), far-seam line, land-above-sea cut options, three-seed flyover (02.6-FLYOVER-1.md) and re-ranking proposal; waiting for the user
- [x] 02.6-03-PLAN.md - Collision thickened once under proportional, `history.overlap = keep | cap` measured, dispersal options behind `history.dispersal.*` compared on three seeds (02.6-DISPERSAL-OPTIONS.md, recommended budget 0.5); waiting for the user to pick an option and confirm the overlap rule
- [x] 02.6-04-PLAN.md - Travel-after-contact, placement and straight-step diagnoses; `history.overlap = stiff` (cap near the contact, returned volume still fills the belt) with `history.stiff_residual` / `stiff_radius_km`, judged on (c) on three seeds against the user's targets (02.6-STIFF.md); waiting for the user
- [x] 02.6-05-PLAN.md - Contact by length (`history.contact_measure = length`, `contact_scale_km`, `contact_drive_km2` for the tail), stall split, coast belts and a stranded-terrane proposal, three seeds on (c)+stiff; freeze test missed (02.6-LENGTH.md); waiting for the user
- [x] 02.6-06-PLAN.md - Contact rule frozen (DEC-P25-10 defaults), stall bars without firm collisions and the 10-100 mm/yr motion bar, stranded-terrane weld (`history.terrane_weld_km2`) and collision weld (`history.collision_weld_myr`), three seeds (02.6-WELD.md: terrane weld passes the freeze test at the median; collision weld re-welds the starting pieces, not recommended); waiting for the user
- [x] 02.6-07-PLAN.md - Terrane weld default 250,000 km2, `history.late` (attractors legacy; none, poles, mix, slab_pull, centres and combinations, `history.late_myr`), pair-mix and active-belt lines, boundary map, 24 worlds on three seeds (02.6-LATE-OPTIONS.md: no option meets the motion bar; (D) late centres at 20 Myr closest, 43 / 24 %, recommended as the candidate); waiting for the user

### Phase 02.7: Thin-sheet belts, plateaus and rifts (INSERTED, replanned 2026-12-02)

**Goal:** Belts, plateaus and rifts come from the plate-free thin sheet (`tethys-engine/src/stages/sheet/`, carried from the spike) driven by kinematic plate motion at converging and diverging boundaries, instead of fixed zone widths.
**Requirements**: TBD
**Depends on:** Phase 02.6 (a sheet driven by frozen plates sees no convergence)
**Plans:** 8 plans, complete 2026-12-08 (signed off on the plan 8 flyover sheets, DEC-P25-27; close-out `phases/02.7-thin-sheet-belts/02.7-CLOSEOUT.md`)

**Scope to settle in discuss-phase:** the coupling (kinematic velocities as boundary conditions through the sheet's `Frame`), where weak zones come from (old sutures, rifts), band widths in km, the cost at the default width against DEC-P25-03 with a progress readout if creation runs long, the 02.4 target rows re-measured on moving plates, the WR-02 remainder, and belt width, length and body-height report lines (the old 02.7 belt baseline is the "before").

**Targets set (DEC-P25-34; numbers in `phases/02.8-interiors-foothills-islands/02.8-BASELINE.md`):** block-scale targets per setting as starting points, judged in game; passes: at least one pass at most half the crest per 300 km of belt, belts reaching the sea still need a land pass, grade report-only; mid-size islands as defined in the baseline; arcs at least 30 % above sea with one 300 km run per world; domes R = 150 m at the 37 km stripe scale. **Lines with no checked figure, to be looked up separately:** railway ruling grades (pass grade line); island-arc continuity on Earth (Aleutians, Lesser Antilles, Japan); counts of mid-size continental islands on Earth; foothill widths of real belt fronts; the old worn belt across/along-grain ratio.

**Success Criteria** (draft): belt bodies wider and higher than the old 02.7 baseline on the three seeds; plateaus and rifts appear without rules naming them; pins, ENG-08 and the creation bar hold; three-seed before/after flyover judged on the five rules (human gate).

Plans:
- [x] 02.7-01-PLAN.md - The uplift report
- [x] 02.7-02-PLAN.md - The coarse erosion preview
- [x] 02.7-03-PLAN.md - Erodibility audit, classes by setting, and preview what-ifs
- [x] 02.7-04-PLAN.md - The pin-back in the loop, and the erodibility classes adopted
- [x] 02.7-05-PLAN.md - Belt bodies from the thin sheet
- [x] 02.7-06-PLAN.md - The relief cap
- [x] 02.7-07-PLAN.md - Rift sinking and fill
- [x] 02.7-08-PLAN.md - Rift shoulders, re-measures and the 02.7 flyover sheet

### Phase 02.8: Interiors, foothills, belt edges, islands (INSERTED, replanned 2026-12-02)

**Opening spike — Streams Reflowing interface feasibility (scheduled 2026-12-07).** Run before drainage-dependent terrain/subcell decisions are fixed. This is an investigation inside this phase; it does not replace the remaining Phase 02.7 work or adopt SR as a dependency. Use a synthetic terrain fixture first, then the earliest stable Phase 02.7→02.8 terrain snapshot for a real-terrain smoke test. Carry the outcome into the Phase 3 planning gate below. Research and verified interface signatures: [SR integration investigation](research/phase-3-erosion-sources.md#streams-reflowing-integration-investigation--2026-12-07).

- Pin SR 2.17.5 for Minecraft 1.21.1/NeoForge, its artifact checksum, configuration and the Tethys revision/seed. Use an isolated spike harness or development world; establish whether the necessary interfaces work outside Minecraft rather than assuming a standalone harness is supported.
- Exercise Tethys height sampling, including batch reads, through SR's terrain adapter; capture available channel/corridor, bed, water-surface and flow-direction outputs. Check repeated queries for recursion, stalls and inconsistent answers; record timing and memory observations.
- Attempt a controlled Y-junction with Tethys-specified routes if a supported route-input interface can be found. Otherwise record the interface limitation explicitly and test the available SR-owned network path. Distinguish an absent documented API from proof that importing routes is impossible; do not expand the spike into indefinite reverse engineering.
- Produce a reproducible command/configuration, fixture and evidence report that classifies each candidate as feasible, unsupported by the inspected interfaces, or requiring upstream cooperation. Compare Tethys routes→SR channels, Tethys terrain→SR network/channels, and Tethys trunks→SR tributaries only where the interfaces permit. An unsupported result closes the relevant experiment and informs the next phase; it is not a reason to stall unrelated Phase 02.8 work.

**Exit evidence:** observed interface behavior, captured outputs and an explicit list of viable ownership options and unresolved constraints. No visual-quality acceptance or production dependency decision is claimed by this first spike. If the real terrain snapshot is not yet stable, retain the synthetic result and carry the real-terrain smoke test to the Phase 3 gate.

**Spike terms (user, 2026-12-07, DEC-P25-24):**
- **Pass or fail:** there must be a concrete path for the viewer to show the same channels the game builds, either an exported SR result or Tethys-supplied routes. If there is none, SR cannot own channel geometry for the POC.
- **Timebox:** one day for the synthetic interface test, then report and stop.
- **Fallback:** the POC must be completable with Tethys-owned rivers if the outcome is no or later.
- **Constraints on record:** SR's author has not been contacted. The mod is All Rights Reserved with frequent releases, so any hook found by inspecting the jar is tied to that version. Use public interfaces only.

**Goal:** Land stops reading flat at Minecraft scale and belts rise as walls with foothills in front; mid-size continental islands and continuous island arcs exist; every range can be crossed. Carries the goal, baseline and scope of the superseded 02.7 (block-scale relief, foothills, old worn ranges, gentle uplands, passes, island arcs, mid-size islands, the microcontinent test), now on the kinematic history with the 02.7 sheet.
**Requirements**: TBD
**Depends on:** Phase 02.7
**Plans:** 3 plans (more to follow); plans 1 and 2 complete

**Carried from 02.6 (DEC-P25-11):** the 02.6 stranded-terrane weld turns small pieces into coast, not islands, so mid-size continental islands (V28.009) need their own source here (for example rifted slivers that stay offshore).

**Carried from 02.7 (DEC-P25-27; details in `phases/02.7-thin-sheet-belts/02.7-CLOSEOUT.md`):**
- *How high the land stands.* The close-out's land-height table (median land height, land below 500 m and 1,000 m, land above 3 km, uneroded and after the erosion preview, flyover seeds 7401-7412) is the baseline 02.8's block-scale and foothill work is measured against.
- *Over-tall plateaus* on about a quarter of worlds (7401, 7403 and 7410 on the sign-off sheet): watched here against that baseline; the tuning levers (sheet strength, the shoulders' young crest) wait for post-POC tuning with the known high worlds.
- *Old-margin rift shoulders* (a few hundred metres persisting on old rifted margins whose rift code is gone). Route: a passive coast is continent beside ocean with no trench, and the ocean's age at the coast dates the breakup.
- *Record rift stretching in the history*, beside rift inversion (DEC-P25-26). **After the POC (DEC-P25-34).**
- *The 02.4 rows still open:* the mantle uplift rate is 3-16 m/Myr against the 50-150 target, and there is still no slab-driven high. **Closed 2026-12-09 (DEC-P25-34):** the 50-150 m/Myr target is restated as applying to plume domes and the row closes on that basis; the slab-driven high stays open for after the POC.
- Already logged for this phase: mid-size islands, localized interior uplift (DEC-P25-22), rift inversion. The inland-sea floor colour (02.6 close) is judged at this phase's flyover.

**Targets set (DEC-P25-34; numbers in `phases/02.8-interiors-foothills-islands/02.8-BASELINE.md`):** block-scale targets per setting as starting points, judged in game; passes: at least one pass at most half the crest per 300 km of belt, belts reaching the sea still need a land pass, grade report-only; mid-size islands as defined in the baseline; arcs at least 30 % above sea with one 300 km run per world; domes R = 150 m at the 37 km stripe scale. **Lines with no checked figure, to be looked up separately:** railway ruling grades (pass grade line); island-arc continuity on Earth (Aleutians, Lesser Antilles, Japan); counts of mid-size continental islands on Earth; foothill widths of real belt fronts; the old worn belt across/along-grain ratio.

**Success Criteria** (draft): the superseded 02.7 criteria 1, 4, 5 and 6 (block-scale roughness, passes, old worn belt and domed upland, islands against the kinematic baseline), pins and ENG-08, and a three-seed before/after flyover judged on the five rules (human gate).

Plans:
- [x] 02.8-01-PLAN.md - Streams Reflowing interface spike: one day on a synthetic Y-junction, the three ownership options classified, verdict by DEC-P25-24's pass or fail; stops for the user (the real-terrain smoke test only on the user's word) — complete 2026-12-09, verdict LATER (DEC-P25-31)
- [x] 02.8-02-PLAN.md - Measure only: report lines for block-scale roughness, pass crossings, the belt-front profile, landmasses by size with mid-size islands and their offshore gap, arc continuity, domes and old belts; the baseline on seeds 7401-7412 at today's defaults; candidate targets from real-terrain statistics; stops for the user to set targets (alongside plan 1 only in its own worktree) — complete 2026-12-09, accepted (DEC-P25-34); `02.8-BASELINE.md`
- [ ] 02.8-03-PLAN.md - Block-scale relief inside the 400 m cell at `block_height`, behind a world-only `detail` section, with legacy worlds, pins and ENG-08 unchanged; measured on the twelve seeds against plan 2's targets; stops for the user. Re-presented for sign-off; keeper layer, opt-in until seen in game; the in-game walk happens at its stop (DEC-P25-34)

Later plans (written after plan 2's baseline and your targets):
- 02.8-04 - Belt fronts and passes: a foreland step where the front profile asks for it; along-strike saddles only if the pass baseline shows belts that cannot be crossed
- 02.8-05 - Interiors: domes over plumes with life cycles (R = 150 m, judged at the 37 km stripe scale), rift inversion, reactivated and old worn belts, old-margin shoulders, the low never-zero uplift floor kept. **Also: the land stands too high** (median about 1,265 m; 19 % below 500 m, 41 % below 1,000 m; Earth roughly 56 % and 75 %). Land height by setting done (`02.8-LAND-HEIGHT.md`). **Main job (DEC-P25-35): crust thickness** — cold interiors stiffer than hot belts, paired with a crust sink during the 20 Myr spread; passive-margin shoulder retired on breathe worlds (world-only key); optional lower relict-root residual world-only at the broad stage. Target: median of 12 worlds at least 45 % below 500 m, 65 % below 1,000 m, median at most 600 m; every world 35 %, 55 %, 850 m; craton/platform median about 450 m or less outside plateaus, relict belts 600-1,000 m; above 3 km stays 5-15 % (guard the low end, rerun walls-not-spikes). Written after a one-seed trial on 7401 measures stiffness plus sink **7401 trial done (1da491f, DEC-P25-36):** contrast 8, sink tau 5 Myr, shoulder retired and the scaled relict residual meet every per-world bar on 7401 (median 782 m, 39.1 % below 500 m, 56.3 % below 1,000 m) but drop belt bodies to 1.7 km; next a sink that spares young belts and arcs, rerun on 7401 and 7408 at 500 m and 1,000 m start, the 5 % floor of land above 3 km judged after erosion. **Sparing trial done (e5ead98, DEC-P25-37):** sink start 500 m, tau 4 Myr, belt cells active within 10 Myr skipped meets the bars on 7401 and 7408 and restores arcs and young belts, but spared belts are narrow and steep and 7401's belt in contact stays at a 1.7 km body; next a combined walls trial (wider spared zone plus young-cell threshold, belts marked by membership or uplift history), then 12 worlds and a 7401 in-game comparison. Bars are provisional guides. **Walls trial done (1fbc274, DEC-P25-38):** starting form `m0x20t25` (belts in contact spared, 20 km widening, spared cells sink only above 2.5 km); 12-world median 670 m, 41.0 % / 61.3 %, above 3 km after erosion 5.7-11.1 %, belt bodies 2-4 km on 11 of 12. Plan 5 also carries: belt width (-13 %) as an open walls item (sideways spread), and the JNI bridge accepting the `belts` section so the sink ships in game. Next: user flies 7401 today vs sink (scratch jar).
- 02.8-06 - Islands: arc ridges joining the cones (bar: at least 30 % of each chain above sea and one run of 300 km or more per world, judged on the flyover). The microcontinent test is dropped and rifted slivers are after the POC (DEC-P25-34)
- ~~02.8-07 - Record rift stretching in the history~~: not requested; after the POC (DEC-P25-34)
- 02.8-08 - Re-measure, twelve-seed before and after flyover, full gate and close-out

**Trimmed plan list (proposed 2026-12-10, awaiting the user's approval).** This is the stop rule against scope creep: 02.8 finishes with what Phase 3 needs, and every new idea goes to STATE Deferred Items. No height tuning happens before rivers. Widths, relief and the lowland guides are judged again only after Phase 3 erosion.

In order:
1. **02.8-05 (re-scoped): scale and crust defaults.**
   - Pick a rough lateral scale factor from the scale trial (`02.8-TRIAL-SCALE.md`) and one flyover. Don't split hairs.
   - Make it the default on breathe worlds, together with:
     - the sink form `m0x20t25`;
     - stiffness contrast 8;
     - the margin shoulder retired;
     - the scaled relict residual;
     - the fold texture off.
   - All world-only keys; legacy worlds, byte pins and ENG-08 unchanged.
   - Ship the JNI bridge change so the game accepts the `belts` section, plus breathe world types in the mod.
   - Re-measure the twelve seeds.
2. **02.8-03 (kept small): block-scale relief.**
   - Re-presented at the new scale.
   - Opt-in, judged in game at its stop.
   - Leaves room for Phase 3 channels: detail masked inside channels.
3. **02.8-04 (trimmed): passes check.**
   - Re-measure passes at the new scale against DEC-P25-34's bar.
   - Along-strike saddles only if belts cannot be crossed.
   - The foreland step is dropped; erosion shapes belt fronts.
4. **02.8-08: close-out.**
   - Twelve-seed re-measure.
   - Before/after flyover.
   - Full gate, then close-out.

**Moved out of 02.8 to the post-POC list:**
- From plan 5: domes over plumes, rift inversion, reactivated and old worn belts, old-margin shoulders, belt width (sideways spread), and the per-setting overshoots (7407 wall, craton and relict on the high worlds, 7412's high interiors).
- **Plan 6, islands**, together with the rest of the island work: arc ridges, mid-size continental islands (rifted slivers) and volcanic archipelagos.
- Fjords, skerries and coastal archipelagos stay in Phase 4 (Scene A), as already planned.
- Plan 7 is already dropped.

### Phase 02.9: Strength with memory (INSERTED, optional, replanned 2026-12-02)

**Goal:** Strength weakens with strain and heals, applied to the 02.7 sheet, so rifts reuse old sutures and old belts reactivate without a rule. Started only by a user decision after 02.8.
**Requirements**: TBD
**Depends on:** Phase 02.8
**Plans:** 0 plans

Plans:
- [ ] TBD

## Superseded scopes (2026-12-02, DEC-P25-06)

The three sections below are the scopes planned for the physical history before the 02.5 no-go. They are kept for the record and are not active; their content moved as described in the shared context's "Outcome" bullet.

### Superseded: old Phase 02.6, Physical engine: history swap (INSERTED)

**Goal:** The physical history builds whole worlds through the existing pipeline. A world setting selects it, the kinematic history stays selectable as the baseline, and both can be flown side by side on the same seed.
**Requirements**: TBD
**Depends on:** Phase 02.5 (go decision)
**Plans:** 0 plans

**Scope:**
- The physical history behind a world setting that enters the world key, so worlds of both kinds share the cache.
- No full adapter (user 2026-11-28). Fields that are already physical pass straight through: crust type, thickness, age, strain, fold direction, closing and shear rates, boundary distance, deformation age, sediment cover.
- A permanent belt classifier derives belt type (the orogeny codes) and the event log from the physical fields, for the viewer, the report and the belts-traced check.
- Rule leftovers are uprooted, not faked: `wedge_position`, `belt_pos`, `belt_fill` and the regime codes. Their readers (mostly fold and foothill placement in the uplift stage) read strain when the physical history is selected. The kinematic path keeps its own placement for as long as it stays selectable.
- Flexure, seafloor depth, shelves, coasts and region seams carry over unchanged.
- Size of the job, rough keyword count 2026-11-28: about 120 lines in crust, uplift, relief, broad and region mention rule labels, against about 480 that read physical fields. One labelled branch can gate a lot of logic, so plan-phase should trace the readers properly.
- Accepted cost: the A/B flyover compares two changes at once, the history and the fold placement.
- Tuning of starting conditions and material settings until the world gate passes without steering.
- Room to breathe (rule 5, user 2026-11-29). The kinematic history starts from one supercontinent over 55 % of the domain and then herds every continent toward one to three attractor points near the middle of the window, so the present day is a pile-up with ocean-only regions round the rim; and a contact of about 0.2 % of a plate's continental cells stops the whole plate, so 85-98 % of plates are stalled by the end at the default width (`02.4-SURVEY.md`, stalled plates). The physical history has no attractors and plates slow and deform on contact instead of stopping; spacing then follows from the starting layout and from where the history stops in its cycle, and is tuned here. The kinematic attractor rule is not re-tuned.
- Progress reporting, the history sidecar and reopen keep working.

**Success Criteria** (draft, to confirm in discuss-phase):
  1. Seeds 1, 2 and 2444543505858278042 build with either history; the viewer can show both for one seed.
  2. The world gate (land share, continent sizes per DEC-P22-06, plate travel, collisions) passes on the three seeds with the physical history, or the user records revised bars. The gate gains spacing checks for rule 5, printed by `tethys report --world` in both modes: the median sea gap between neighbouring continents, the share of coastline facing open sea wider than a set distance, how evenly land is spread over the window (land share of the middle against the rim), and the share of plates stalled at the present day. Bars are set in discuss-phase from the kinematic baseline (`physical.rules = kinematic`, default width, median and worst seed over the set), which the physical history must beat.
  3. Game columns equal viewer columns (0 differences); ENG-08 manifests and determinism hold; creation stays within 10 min and 16 GB at the default width, or within a bar the user has changed (**changed 2026-12-01, DEC-P25-03: creation at most 60 min, ideally 12-20 min, since worlds are pregenerated**).
  4. The three open 02.4 target rows are re-measured with the physical history and the survey method of 02.4 (swell width at half height): broad slab-driven basins and highs, uplift rate, and hotspot swell width. Regime, dip and trench speed read realised plate motion. Seed 3's land share is reported.
  5. The user flies both histories on seeds 1 and 2444543505858278042 and judges the physical one no worse overall and better on belt bodies and on room to breathe (human gate).

Plans:
- (superseded, not planned)

### Superseded: old Phase 02.7, Physical engine: belts, foothills and old ranges (INSERTED; content now in Phase 02.8)

**Goal:** Land stops reading as a tilted plain at Minecraft scale, and the history leaves mountain belts with enough width, length and crustal mass that Phase 3 erosion can carve them into good ranges: high walls with foothills in front, old worn ranges, gentle uplands, and passes through all of them. This carries the goal of the earlier Phase 02.4. Tectonics delivers the uplift and mass budget; erosion (Phase 3) delivers the final shapes.
**Requirements**: TBD
**Depends on:** Phase 02.6 (or Phase 02.4 on the fallback path)
**Plans:** 0 plans

**Why (user, 2026-11-28, after the 02.3 game-equals-viewer gate; carried from the earlier Phase 02.4):** "there is far too much flatness … think about this on the minecraft scale", and: thicken and lengthen the uplift zones, the future mountain ranges that will eventually look good after erosion.

**Baseline measured 2026-11-28** (default width 196,608, built regions in `tethys-cache`, sampling scripts kept outside the repo; repeat on the same seeds as the before/after check):
- Note (2026-11-29): this baseline predates 02.4. Physical rules are now the default and they move continents and the shoreline (seed 1 land 31.5 % against 17.9 %), so the baseline is re-measured at the start of this phase on whichever history the phase starts from.
- Block scale (300 random 272 x 272-block land windows; slope between 16-block cells): 57-63% of land rises at most 1 block per 16 (0.7 degrees real), 76-82% at most 1 per 8. Median relief is 8-9 blocks within 64 blocks and 21-30 blocks within 272 blocks. Every 16 x 16 patch is a bilinear plane, so nothing smaller than 400 m exists in game or viewer.
- Belts (review seed, 9.6 km grid; collision, arc and retro-arc land): 104 belts. The largest is about 1,690 x 340 km; most are 300-650 km long and 100-150 km wide. Young belts have tall peaks (top y 1,160-1,625) but low bodies (median y 130-800, about 0.3-3.7 km). Orogenic types cover 27% of land (collision 9%, arc 7%, retro-arc 11%); rifts another 18%.
- Width sources: `collision_zone_m` 20 km (up to 75 km one side with widening), `arc_width_m` 10 km, `arc_massif_width_m` 100 km, `backarc_width_m` 40 km, `wedge_max_width_m` 150 km.

**Scope to settle in discuss-phase:**
- Belt bodies: an orogen size law (belt width, crest height and crust thickness from incoming crust against erosional efficiency) and lower-crust flow at plateau edges, as closures below the sheet's grid.
- Belt continuity (carried from the earlier Phase 02.4): belts more continuous along strike, with enough crustal thickening that belt bodies stand high (an erosion budget), not just narrow spines of high peaks. Read together with passes: one continuous high body with saddles in it, not a broken chain.
- Foothills: a foreland fold-thrust belt at each active belt front, stepping down to the basin (register V15.006).
- Old worn ranges (Appalachian type): old collision belts keep a decayed root, their fold grain and hard and soft rock bands, so Phase 3 can cut ridge-and-valley country (register V09.002, V09.003).
- Gentle uplands (Ozark type): broad domes and arches that are not fold belts, as the base Phase 3 dissects into hill country (register V09.010, V16.002).
- Passes: saddles and low gaps along every belt, from segmentation and transfer zones (register V15.004, committed 2026-11-28).
- Island arcs (register V28.001, committed 2026-11-29): subduction under oceanic crust builds a long curved body of arc crust that stands above the sea as an island chain, not a row of separate cones.
- Mid-size islands (register V28.009, added 2026-11-29): rifted slivers and stranded terranes of continental crust, between a volcano and a small continent in size (roughly 100 to 1,000 km across). Produced by rifting and terrane transfer, not placed.
- Still deferred: hotspot island polish, atolls and reefs (register V28.002, V28.006) and the volcanic landforms of family V20. Coastal archipelagos and skerries stay with Phase 4.
- The label readers left after 02.6 in crust, uplift and relief move to physical fields; rules with no reader left are deleted.
- Erosion inside the history: a coarse erosion and sediment step to feed the size law, or a fixed erosional efficiency until Phase 3 (open).
- Relief inside a 400 m cell: deterministic detail that follows rock and landform type (orogenic, old shield, basin, plateau, coast), the same function in game and viewer, with DH and Voxy LOD reads still consistent. The findings (`docs/research/2026-11-28-sub-cell-relief-findings.md`) recommend that it follows Phase 3 drainage (open).
- What waits for Phase 3: valleys, drainage and ridge shapes made by erosion (the Phase 3 fold-to-erosion note). This phase supplies structure, rock and uplift and must not author river valleys.
- Out of scope: in-game wrap and the creation screen (02.2.1).

**Success Criteria** (draft, to confirm in discuss-phase):
  1. On seeds 2444543505858278042 and 1, the block-scale sample shows clearly rougher land than the baseline above. Targets are set in discuss-phase against real-terrain statistics at 25 m (horizontal) and 5 m (vertical) per block.
  2. Belt length, width and median body height on both seeds move toward the Earth references (Andes, Himalaya-Tibet, Alps, Appalachians, scaled to the world), measured by a repeatable `tethys report` or `world` check.
  3. Game columns still equal viewer columns (0 differences); ENG-08 manifests and determinism hold; peaks keep headroom under the build top; creation stays within 10 min and 16 GB at the default width.
  4. Passes: a repeatable `tethys report` check shows every long belt can be crossed (a saddle well below crest height at a set spacing; numbers set in discuss-phase).
  5. On the survey seeds there is at least one old worn belt with preserved fold grain and at least one broad domed upland, visible with the erosion preview on.
  6. Islands: on the survey seeds the report counts island arcs with a continuous body above sea level and mid-size islands; numbers are set in discuss-phase against the kinematic baseline (`physical.rules = kinematic`, default width, median and worst seed over the set), which has cones only.
  7. The user flies the viewer and walks in game on both seeds and judges the five rules, and that the land no longer reads flat and the belts read as future ranges (human gate).

Plans:
- (superseded, not planned)

### Superseded: old Phase 02.8, Physical engine: lithosphere with memory (INSERTED, optional; now Phase 02.9)

**Goal:** Lithosphere strength evolves: rock weakens where it is strained and heals slowly, so rifts reuse old sutures and old belts reactivate without a rule. If boundaries stay stable, fixed plate outlines can be dropped.
**Requirements**: TBD
**Depends on:** Phase 02.7. Optional: started only by a user decision after 02.7.
**Plans:** 0 plans

**Success Criteria** (draft, to confirm in discuss-phase):
  1. With evolving strength, plate boundaries persist over the history and new rifts follow old sutures on the survey seeds.
  2. The world gate, determinism and the creation bars still hold.
  3. The user judges the result at least as good as 02.7 on the five rules (human gate).

Plans:
- (superseded, not planned)

### Phase 3: Rivers Drain the Continent

**Changed 2026-12-09 (DEC-P25-30, DEC-P25-31):** Tethys owns its rivers; the 02.8 spike verdict was LATER and SR is revisited after the biome and climate work (BIO-02, Phase 4), not at this gate. Phase 3 plans Tethys-owned drainage without waiting on SR. The text below is kept for the record.

**Planning gate — Streams Reflowing basin/confluence spike (scheduled 2026-12-07).** Before writing the detailed implementation plan or fixing river data ownership, consume the Phase 02.8 interface-spike report and a stable terrain snapshot after the relevant Phase 02.8 work. Compare the viable SR integration options against Tethys-owned drainage on the same basin, terrain, seed and outlet constraints. A comparison harness and a minimal reference route are sufficient; completed Phase 3 drainage is not a prerequisite for this experiment.

- Include a tributary joining a trunk at unequal elevations, a confluence crossing an SR planning-domain boundary and a Tethys sampling/region boundary, a river entering a lake or sea, and a closed basin. Check that the chosen network agrees with the terrain's valleys and intended outlets, with no second competing river network.
- Capture routes, bed and water-surface profiles, receiving-channel continuity and available flow directions. Inspect joins for gaps, unintended steps, uphill connections and boundary seams. Verify that the data available to Tethys can reproduce the observed channels in its viewer and drive the later block-placement handoff; do not assume column plans expose every SR carving/material effect.
- Repeat queries/chunk generation in opposite orders and after reload, recording deterministic agreement and timing/memory against this phase's existing performance requirements. If an option requires Minecraft, run those checks in the pinned development world and state which offline/viewer capabilities remain unavailable.
- Deliver a side-by-side basin report with artifacts, measurements, failures and a justified ownership recommendation: Tethys routes with SR channel construction, SR drainage over Tethys terrain, a viable hybrid, or Tethys-owned drainage if SR cannot meet the fit requirements. Identify the supported interface, version coupling and distribution constraints before recommending a dependency; static API discovery alone does not pass this gate.

**Gate outcome:** record which system owns routing, confluences, bed/water levels and final carving, plus the viewer/block handoff contract, before Phase 3 implementation planning proceeds. A documented no-go or deferred SR integration is a valid outcome. Full SR reuse remains eligible; this gate does not preselect a currents-only integration. Phase 3 implementation verifies the chosen contract; Phase 5 repeats the block-level water/leak and in-game confluence checks.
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

**Handoff to Minecraft.** Phase 5 samples the recorded river route, bed and water surface when placing blocks (COL-04 and COL-05). The downstream link gives the flow direction through flat reaches and bends; Phase 3 stores per-column flow direction and speed, and Phase 5 applies it as currents (COL-07, DEC-P25-33). Flow particles stay optional.

**Plans**: TBD
**UI hint**: yes

### Phase 4: Climate and Coasts, Scenes Emerge
**Goal**: Climate, glaciation, sea-level change and sediment turn drainage into complete landscapes, so a glaciated fjord coast (Scene A) and a river basin to a delta or estuary (Scene C) appear on seeds that have the right conditions, found by survey and not authored, and show up in game as vanilla biomes.
**Depends on**: Phase 3 (and Phase 2 for the in-game biome source)
**Requirements**: WAT-05, WAT-06, WAT-07, CLM-01, CLM-02, CLM-03, BIO-02, EMG-01
**Streams Reflowing revisit (DEC-P25-31):** once BIO-02 makes the noise-router climate agree with Tethys's chunk biomes, rerun the SR spike's test 6b on a Tethys world (harness kept in `.planning/spikes/003-sr-interface/`, jar git-ignored in `tethys-mod/run/sr-download/`) and work the compatibility outlook items 1-3 there (climate agrees with biomes; Tethys rivers and lakes as SR outlets, `no_streams` where Tethys owns small streams; safe, exact height reads). Item 5 (hand small streams to SR when installed) is a later option. SR is known to integrate with other mods; how it does that (and whether a Tethys integration could follow the same route) is investigated at this revisit, not before. Also study how other river mods build 3D rivers for insight (FreeTerraForged, MIT, and Portolan; see `research/river-approaches-ftf-portolan.md`).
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
**Requirements**: GEO-02, COL-04, COL-05, COL-06, COL-07, CHK-01
**Success Criteria** (what must be TRUE):
  1. Walking a river in game, it is cut into the land, lakes sit at their own levels with the river leaving at the outlet level, and the sea is at sea level, with no vanilla aquifer-placed water; a block-level check over a generated area counts 0 leaking river blocks.
  2. Narrow fjords, estuary channels and islets that are only a few cells wide on the map read correctly at 1:1, both in game and in a 1:1 `tethys render` of the column function's output.
  3. Cliffs, headlands and waterfalls show layered rock: block materials follow the rock layer at depth, hard bands stand as cliffs, and stone types vary with the layer.
  4. Rivers flow (COL-07): a boat or a swimming player left in a river is carried downstream toward the sea or the lake it drains to, faster on steep reaches and slower in lakes, including on flat reaches; occasional waterfalls and cascades stand where the river profile steepens.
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
Phases execute in numeric order: 1 → 1.1 → 1.2 → 2 → 2.1 → 2.2 → 2.2.1 → 2.3 → 2.4 → 2.5 → 2.6 → 2.7 → 2.8 → 3 → 4 → 5 → 6

| Phase | Plans Complete | Status | Completed |
|-------|----------------|--------|-----------|
| 1. Deterministic Engine and First Look | 9/9 | Complete    | 2026-11-18 |
| 01.1. Native Viewer Application (INSERTED) | 5/5 | Complete    | 2026-11-18 |
| 01.2. Tectonic Continent Base (INSERTED) | 18/18 | Complete    | 2026-11-21 |
| 2. Native Bridge and First Chunks | 9/9 | In Progress | - |
| 02.1. Terrain Quality (INSERTED) | 1/1 (U1–U20) | Walk deferred | - |
| 02.2. Finite World (INSERTED) | 7/7 | Complete    | 2026-11-27 |
| 02.2.1. In-game World Creation UI (INSERTED) | 0/TBD | Deferred (waits for finite worlds in the mod) | - |
| 02.4. Physical Engine: Layered Mantle and Subduction (INSERTED) | 5/5 | Complete    | 2026-11-29 |
| 02.5. Physical Engine: Lithosphere Spike (INSERTED) | 7/9 (08 partial, 09 go/no-go only) | Closed: no-go | 2026-12-02 |
| 02.6. Room to Breathe (INSERTED) | 0/1+ | Planned (measure step running) | - |
| 02.7. Thin-sheet Belts, Plateaus and Rifts (INSERTED) | 8/8 | Complete    | 2026-12-08 |
| 02.8. Interiors, Foothills, Belt Edges, Islands (INSERTED) | 2/TBD | In progress | - |
| 02.9. Strength with Memory (INSERTED, optional) | 0/TBD | Not started | - |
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
