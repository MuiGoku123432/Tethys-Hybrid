---
title: Finite World - Plan
type: feat
date: 2026-11-24
topic: finite-world
artifact_contract: ce-unified-plan/v1
product_contract_source: ce-brainstorm
execution: code
deepened: 2026-11-24
---

# Finite World - Plan

## Goal Capsule

- **Objective:** Flying over a Tethys seed in the viewer feels like looking at a real world at a believable scale. Continents of very different sizes, island chains and ocean floor all make tectonic sense, and none of them is a round blob in a box.
- **Means:** One finite world per seed, simulated whole. Plate tectonics runs once over the entire world, a whole-world pass sets the broad landscape, and regions are then refined to today's detail in the background.
- **Product authority:**
  - The user, who judges the result by flying over whole worlds in the viewer. Playing these worlds in Minecraft is the next phase, not this one.
  - On product behavior, the Product Contract wins.
  - On mechanism, a Planning Contract KTD wins, within its cited requirements.
- **Execution profile:**
  - One pull request, built on a branch cut from `feat/terrain-quality-02.1` (Phase 02.1, unmerged, at `0cdf81a`).
  - Units run in the order given under Sequencing. U4 is a gate: it must pass before U8 and later units start.
- **Stop conditions:** Stop and return to the user, without forcing a workaround, when any of these holds:
  - The U4 gate fails, so continent outlines blur or read as blobs, or plates cannot travel and collide across the world. AE4's switch to shape-based plates is made through a re-plan of U3 and U4, not improvised during execution, so execution stops here.
  - World creation at the 200k default takes more than 10 minutes or more than 16 GB of peak memory after U12's measurement and one round of tuning.
  - A Phase 02.1 report check cannot be kept green on the per-tile harness.
  - A settled decision proves unworkable.
- **Finishing:** `ce-work` implements, verifies and commits per unit. The calling pipeline (`lfg`) owns review, simplification and the pull request. Merging stays with the user.
- **Open blockers:** None.

---

## Product Contract

### Summary

Replace the per-continent tiles with one finite world per seed, 200k blocks wide by default. Plates drift across the whole world as if it wraps, building continents, island arcs, hotspot chains, rifted microcontinents and real ocean floor. A coarse whole-world pass sets the big shapes, and 400 m regional detail fills in behind it, nearest regions first. Success is a viewer flyover that reads as a real, to-scale world.

### Problem Frame

Tethys builds each continent alone in its own square tile, 8192 to 32768 blocks wide, with an ocean band kept clear around the tile edge (`tethys-engine/src/params.rs`, `tethys-engine/src/stages/tectonics.rs` `edge_band_m_for`). Every continent therefore ends up as one blob in the middle of its own box. Across 20 seeds measured on 2026-11-24, continents held 20,000 to 130,000 km² of land, roughly Ireland to England. They look round from the air.

That layout comes from DEC-01 (`.planning/PROJECT.md`): "an endless ocean scattered with finite continents on a jittered grid … each continent is closed … the result depends only on (seed, k)". It made each continent simulable on its own, but plates cannot rift away, drift across an ocean or collide with another continent's plates. Peninsulas, archipelagos trailing off a coast, microcontinents torn from a larger landmass and island arcs between continents cannot form. After the third Phase 02.1 walk, the user judged the world too small and too round to explore. They also noted that the box is not how tectonics operates.

The terrain work of Phase 02.1 is worth keeping and sits on top of this. It covers wedges, collision folds, flexural forelands, age smoothing and old-versus-young ranges, on the unmerged branch `feat/terrain-quality-02.1`.

### Key Decisions

- **One finite world per seed replaces the endless ocean of per-continent tiles (DEC-01).** Real tectonic shapes need plates that can rift, drift and collide across the whole domain. (session-settled: user-approved — chosen over an infinite world built from overlapping regional simulations, which keeps the box problem at a larger size, and over noise-placed plates without history, which loses the old-versus-young range history: a finite world can be simulated whole.) Governs R1, R2.
- **World width defaults to 200k blocks and is configurable in the engine from 100k to 400k.** At 25 m per block, 200k blocks is about 5,000 km. That gives 3 to 6 continents with the biggest 40k to 60k blocks across, a multi-session trip on foot. A minute or more of world creation at 400k is acceptable. (session-settled: user-approved — chosen over the vanilla world border, which is too large to simulate, and over 100k as the default, which keeps continents near today's size: big enough to explore and still playable.) Governs R1, R16.
- **Plates are simulated as if the world wraps. The playable world has an ocean border for now, and a full in-game wrap is deferred until after the proof of concept.** (session-settled: user-directed — chosen over an ocean border in the simulation too, which would make plates near the edge behave as if boxed again: realistic drift now, simple edges in the game.) Governs R3, R4.
- **The phase is judged in the viewer. Game integration, spawn and Voxy come in the next phase.** (session-settled: user-directed — chosen over requiring play in Minecraft in this phase, and over a viewer review plus a game smoke test: shapes will change while being tuned, and keeping the mod in sync would slow that.) Governs R17, R18.
- **All four island types are in scope:** volcanic arcs, hotspot chains, rifted continent pieces and flooded shelf islands. (session-settled: user-directed — chosen as a full set of four over a subset.) Governs R8.
- **Worlds are Earth-like and varied from seed to seed.** (session-settled: user-approved — chosen over "always several continents" and over a configurable land amount: variety comes from where the plate history happens to be at the present day.) Governs R7.
- **Continents are smaller and more numerous than "3 to 7": small continents 8,000-20,000 blocks across, typical 20,000-50,000, major 40,000-70,000 (a major about 40,000 x 60,000 on average; occasional land bridges between pieces are fine; "it doesnt need to be perfect yet just close"), and only an occasional seed with a supercontinent 80,000-150,000 across. The count is however many fit at about 25-35 % land, roughly 8-20 landmasses plus islands at the default width.** The world width stays as decided, and the world report counts a landmass of at least 40,000 km² (about 8,000 blocks square) as a continent. Outside the playable square the world is endless ocean: the ocean border stays in the engine, and the game shows open ocean past the edge in the next phase. (session-settled: user-directed 2026-11-25 — replaces the "3 to 7 continents" part of the Earth-like decision above and R7's count; chosen after the first tuned survey showed one continent of 5.8 M km², 157,000 blocks across, on the review seed.) Governs R7, R16.
- **The ocean floor gets real tectonic features, and they are part of what the phase is judged on.** (session-settled: user-approved — chosen over simple depth only, and over real features that are not judged: they come largely from the plate simulation and explain where the islands are.) Governs R9.
- **Regional detail is built after world creation, in the background, nearest regions first.** (session-settled: user-directed — chosen over detail on demand only and over all detail up front before the world opens: fast first view, no waiting while exploring later.) Governs R13, R14.
- **The world is built by a hybrid: coarse whole-world tectonics, a whole-world 800 m pass for broad shapes, then 400 m regional detail.** (session-settled: user-directed — chosen over everything in one 400 m pass, which needs about 25 to 80 GB of memory at 200k and 100 to 300 GB at 400k; over one whole-world pass at 800 m, which loses small islands, crisp coasts, foothill folds and steep features; and over tectonics re-run per region, which risks seams in crust and history of the kind DEC-02 rejected. Seamless at the scale seen from the air, with full detail where it matters.) Governs R11, R12.
- **Continent outlines get an early check from the air.** If the grid-based plate simulation leaves coastlines blurry, the plate simulation switches to moving plates as shapes (polygons that rift and collide) before more work is built on it. A crisp outline is the user's first test of "real". Governs R6.
- **Extra world height and occasional inland seas are deferred until after this phase.** The user wants both: height up to about y 2031, and inland seas on some continents rather than every large one. (session-settled: user-directed — chosen over doing them before or with the finite world: the finite world comes first.)
- **The per-continent mode is replaced, not kept as an option.** Existing worlds and caches built on tiles do not carry over. The proof of concept has no players to migrate.
- **Latitude comes from position in the world.** North and south become real places instead of a per-continent climate band. Biomes and climate are not judged in this phase.

### Requirements

**World shape and identity**

- R1. Each seed produces one finite square world whose width is an engine setting, default 200k blocks, accepted from 100k to 400k.
- R2. The same seed and settings always produce the identical world, whatever order regions are built in and whichever regions already exist.
- R3. Plates move on a wrapped domain: a plate leaving one edge re-enters at the opposite edge during the history.
- R4. The playable world is ringed by open ocean, and no landmass is cut off by the world's edge.

**Tectonic outcome**

- R5. Continents form, split, drift and collide over the simulated history. Their size and position at the present day come from that history, not from a fixed grid.
- R6. Continent outlines show tectonic shapes from the air: peninsulas, embayments, rifted margins and collision sutures, not round or square blobs.
- R7. Across a set of seeds, most worlds have roughly 25 to 35 % land in about 3 to 7 continents of clearly different sizes. Occasionally a seed shows a near-supercontinent with islands around it.
- R8. Islands of all four types appear where their tectonics put them:
  - volcanic arcs along trenches, often trailing off continents;
  - hotspot chains that age and sink in one direction;
  - rifted continental pieces of microcontinent size between continents;
  - shelf islands on low continental margins.
- R9. The ocean floor shows:
  - mid-ocean ridges where plates spread;
  - trenches beside arcs;
  - continental shelves and slopes;
  - abyssal depth that increases with seafloor age.
- R10. Land keeps the Phase 02.1 terrain character where its tectonic setting applies:
  - retro-arc wedges, and collision folds confined to foothills;
  - flexural forelands;
  - age-shaped ranges, young sharp and old gentle;
  - step-free boundaries between ground types.

**Detail and seams**

- R11. Broad landscape shapes come from one whole-world pass at about 800 m: flexure, regional relief and ocean depth. Final 400 m detail is added region by region.
- R12. No seam is visible where refined regions meet, and no seam is visible between the broad pass and regional detail, at any zoom in the viewer.
- R13. Once world creation finishes, regional detail is built in the background, starting with regions nearest the viewer's current position. Finished regions are cached.
- R14. Until a region's detail is ready, the viewer shows that region from the broad pass, then swaps in the detail without a jump in shape.

**Creation time and scale**

- R15. World creation (whole-world tectonics plus the broad pass) finishes in a few minutes at the 200k default. At 400k, longer is acceptable. Time and peak memory are measured and recorded at 100k, 200k and 400k.
- R16. At the 200k default, the biggest continents are typically 40k to 60k blocks across.

**Viewing**

- R17. The viewer shows the whole world at once and zooms continuously from the whole world down to regional detail.
- R18. The viewer shows which regions have detail, which are still building, and overall progress.

### Key Flows

- F1. Create and fly over a world
  - **Trigger:** The user opens the viewer on a seed and world width.
  - **Steps:**
    1. The viewer runs, or loads from cache, the whole-world tectonics and the broad pass, then shows the whole world.
    2. Background building of regional detail starts nearest the view.
    3. The user pans and zooms. Regions sharpen as their detail lands, and the build order follows the view.
  - **Outcome:** The world is judged from the air; on reopening, the same seed shows the identical world from cache.
  - **Covers:** R2, R13, R14, R15, R17, R18.

```mermaid
flowchart TB
  S[Seed + world width] --> T[Whole-world tectonics, wrapped, coarse]
  T --> B[Whole-world broad pass, about 800 m]
  B --> V[Viewer: whole world visible]
  B --> Q[Background queue, nearest regions first]
  T --> Q
  Q --> R1[Region detail, 400 m]
  Q --> R2[Region detail, 400 m]
  R1 --> V
  R2 --> V
```

Each region reads only the finished whole-world results and its own margin, never another region's output (R2, R12).

### Acceptance Examples

- AE1. **Covers R2, R13.**
  - **Given** a seed built once while panning east and once while panning west,
  - **when** both runs finish every region,
  - **then** every region's output is identical between the two runs.
- AE2. **Covers R12, R14.**
  - **Given** two neighbouring regions where one finished long before the other,
  - **when** the user zooms to their shared edge in the viewer,
  - **then** no line, step or change in texture marks the edge.
  - The same holds where a region's detail has just replaced the broad-pass view.
- AE3. **Covers R4, R3.**
  - **Given** a continent that drifted across the wrap seam during the history,
  - **when** the present-day world is shown with its ocean border,
  - **then** that continent appears whole inside the world, not split between two edges.
- AE4. **Covers R6, Key Decision on the early outline check.**
  - **Given** the first working whole-world simulation,
  - **when** continent outlines are viewed from the air,
  - **and if** coastlines read as blurred or rounded,
  - **then** the plate simulation moves to shape-based plates before regional detail work proceeds.

### Success Criteria

- The user flies over several seeds in the viewer, including the review seed 2444543505858278042 and random seeds, and judges them real and to scale. This is the gate for the phase.
- A report over a fixed seed set records:
  - land share and continent count and sizes per seed (R7, R16);
  - count of each island type (R8);
  - a seam statistic along region edges (R12);
  - creation time and peak memory per world width (R15).
- A determinism check builds a world in two different region orders and compares every output (R2), alongside the existing ENG-08 hash check.

### Scope Boundaries

**Deferred for later**

- Playing the new worlds in Minecraft:
  - the mod's world preset and spawn;
  - chunk generation from the new world;
  - TethysVoxy previews.
- A true in-game wrap, where walking off one edge brings you back on the other.
- ~~More world height, up to about y 2031~~ Pulled into this phase on 2026-11-25 by the user: y -512..2031 at vanilla sea level, 5 m per block (commit bc634da).
- Inland seas as occasional, not on every large continent (15 of 20 seeds have a flooded sea of 1,000 km² or more today).
- Biomes and climate driven by real latitude.
- The Phase 02.1 targets left short:
  - collision fold spacing below 10 km on two survey seeds;
  - fold relief below 300 m;
  - few broad high interiors outside the review seed.

  These are revisited only if the new world breaks them.

**Outside this work**

- Infinite worlds. The world has a fixed width by design.
- Earth at 1:1 scale. The world is sized for exploring in Minecraft, not for realism of distance.

### Dependencies / Assumptions

- Builds on the Phase 02.1 terrain work on `feat/terrain-quality-02.1`, which is unmerged. This phase starts from that branch.
- The mod may not load new-style worlds during this phase. That is acceptable because game integration is the next phase.
- World creation runs on the user's Mac. Peak memory is measured at each width (R15) rather than held to a fixed budget, following DEC-08's measure-first approach.
- Rough scale estimates from today's continent cost (1,702² cells in about 8 s at 1.5 GB) guided the hybrid decision. They are not measurements of the new design.

### Outstanding Questions

**Deferred to Implementation**

- Exact constants found by tuning in U13:
  - plate speeds per cycle;
  - island feature spacing and sizes;
  - the border band width;
  - the R14 swap tolerance.
- Whether 400k needs the coarser broad grid fallback in KTD3. U12 measures it.
- Which hot loops need optimizing to meet the R15 creation time. U12's measurement decides.

### Sources / Research

- `.planning/PROJECT.md` DEC-01 (per-continent endless ocean, replaced here), DEC-02 (coarse-to-fine for endless land rejected for seam and basin-termination problems; the seam warning applies to R12), DEC-04 (build top about y 1024), DEC-08 (measure-first performance).
- `.planning/ROADMAP.md` Phase 02.1 goal: "Plateaus, swells, coasts and islands are out of scope (possible Phase 2.2)".
- `.planning/phases/02.1-terrain-quality-relief-shape-horizontal-scale-and-old-versus/02.1-SURVEY.md` third survey and `02.1-MEASUREMENTS.md` for current terrain statistics and continent cost.
- `tethys-engine/src/params.rs` (tile size 8192 to 32768 blocks), `tethys-engine/src/stages/tectonics.rs` (`edge_band_m_for`, `EDGE_BAND_SIDE_FRAC`), `tethys-engine/src/continent.rs` (continent grid and placement).
- Inland-sea measurement over 20 seeds on 2026-11-24, recorded in this plan's Scope Boundaries.
- External research for this plan, condensed in Key Technical Decisions:
  - PlaTec, which keeps rigid per-plate grids on a wrapped world;
  - Cortial et al. 2019, *Procedural Tectonic Planets*, which accepts 35-50 km coastline blur;
  - Parsons and Sclater 1977, and Stein and Stein 1992, for seafloor depth against age;
  - arc volcano spacing of about 50-80 km;
  - Hawaii-Emperor hotspot subsidence;
  - halo-and-crop tiling.

Product Contract preservation: Product Contract unchanged. R14's "without a jump" is given a measurable tolerance in KTD11, without changing its meaning.

---

## Planning Contract

### Key Technical Decisions

- KTD1. **A new world pipeline runs alongside the per-tile pipeline. The per-tile pipeline stays as an internal test harness, byte for byte unchanged.**
  - The world pipeline has three steps: world tectonics, then the broad pass, then regions. The viewer and CLI default to the world.
  - The world stages live in their own world stage list, not in `PIPELINE` (`tethys-engine/src/stages.rs`). Per-tile `generate`, `world.pin` and `layers_json` therefore never see them.
  - The world path calls each stage's computation through a grid abstraction that both `ContinentSpec` and the new region and broad specs provide. It does not call it through the per-tile `Stage::run`, so per-event tables and feature lists can be passed in directly.
  - World settings live in a new `world_map` parameter section, not in `WorldParams`. Per-tile `world_bytes`, cache keys and the mod's `world.pin` therefore stay unchanged, and the gradle tests keep passing.
  - Every shared code site takes an explicit tile-or-world mode. Tile mode keeps `(seed, k)` keys, u8 IDs and prefix-sum windows.
  - The per-tile path keeps the Phase 02.1 regression and survey tests meaningful until the next phase moves the mod over and removes it.
  - The Product Contract's "existing worlds and caches built on tiles do not carry over" applies to the world path this phase builds. The mod stays on the per-tile path until the next phase, so its existing saves keep loading. It is not offered as a user option (Product Contract Key Decision: per-continent mode replaced). The viewer keeps it only behind a developer flag.
- KTD2. **World geometry is snapped so every grid lines up.**
  - Three grids line up:
    - the coarse tectonic cell is fixed at 192 blocks (4.8 km);
    - the broad cell is 32 blocks (800 m);
    - the detail cell stays at 16 blocks (400 m).
  - The playable width snaps to the nearest multiple of 12,288 blocks (one region core) between 98,304 and 393,216 whose coarse cell count is 2-3-5-smooth, so the periodic FFT has small factors.
  - The default 200k becomes 196,608 blocks (4,915 km, 1,024 coarse cells). The simulated wrapped domain is the playable width times 1.5 (1.25 before the 2026-11-25 revision in KTD9), snapped the same way: 294,912 blocks and 1,536 coarse cells at the default.
  - Unsnapped widths are corrected and reported, never refused.
  - Instantiates the width decision: Governs R1 and R16 via the Product Contract Key Decision. (session-settled: user-approved — chosen over the vanilla border and over a 100k default: big enough to explore and still playable.)
  - Conflict call-out: the user accepted "about a minute" at 400k. The performance review estimates world tectonics at 393,216 blocks at tens of minutes single-threaded, because steps grow with travel in cells. KTD16's ladder brings it down, but probably not to a minute. The 196,608 default stays inside its budget. U12 records the measured 400k time for the user.
- KTD3. **Memory is bounded by keeping each pass at its own resolution.**
  - Tectonics stores only coarse fields and per-plate rasters sized to each plate's extent, replacing today's `(2n+4)²` padding (`tethys-engine/src/stages/tectonics/plates.rs` `Plate::new`).
  - Upsampling to 400 m moves out of `Tectonics::run` into the region pass.
  - Above 294,912 blocks the broad grid is 64 blocks (1.6 km) by default. At 800 m a 393,216-block world needs 30-50 GB. The broad cell is a parameter that U8, U9 and U11 all read, never a constant.
  - The tectonic state and plate rasters are released before the broad pass starts. Working fields are f32. Broad inputs sampled from tectonics are not persisted.
- KTD4. **Plates keep their crust in their own frame.**
  - Each plate holds a reference raster, a continental signed-distance field and an accumulated transform: wrapped translation plus spin about the plate's own centroid. There is no Euler pole, because a flat torus has none.
  - The world field is composed each step by sampling every plate's reference through its transform with wrapped indexing.
  - Shapes are never resampled from step to step, so coastlines keep their 4.8 km sharpness over 500 Myr. Research: PlaTec does this, and Cortial's per-step resampling blurs 35-50 km.
  - New crust from accretion, arcs and healing is written into the reference in plate coordinates.
  - Governs R5 and R6.
- KTD5. **A world-scale supercontinent cycle replaces single-reference homing.**
  - The history starts from one seeded supercontinent and runs a dispersal phase. It then converges toward one to three seeded attractor points, which are points rather than a pinned plate. Speeds are measured in the no-net-rotation frame (DEC-P21-08).
  - Speeds are set so the fastest plates travel about 1 to 2 domain widths over the history.
  - With `MAX_STEP_CELLS` at 1, that means 1,280-2,560 steps at the default domain. KTD16 can raise it to 2.
  - `MAX_STEPS` and the plate limits are raised to fit: 10 to 20 plates, IDs up to 255.
  - Where the present day falls in the cycle varies by seed. That gives the Earth-like spread, including occasional near-supercontinent seeds (Product Contract Key Decision on variety, Governs R7).
  - Current code caps travel at about 1,000 km and steers every continent at one reference continent (`tethys-engine/src/stages/tectonics/history.rs` `MAX_STEP_CELLS`, `draw_motions`). The repo research flagged that this blocks R5 as it stands.
- KTD6. **Shared wrapped primitives replace the box-edge rules.** One module provides:
  - wrapped neighbours;
  - a periodic distance transform, running the lower-envelope pass over a tripled line;
  - a periodic cubic B-spline sampler in world coordinates;
  - wrapped connected components;
  - a scalar mixed-radix (2, 3, 5) periodic FFT with no padding. It is scalar so ENG-08 hashes match across CI targets.

  The box rules change:

  - Walls, the edge band, edge inflow and the band age floor are removed from the world path.
  - Open sea is water connected to the playable border band after the cut (KTD9).
  - The suture-healing cap becomes an absolute area of 20,000 km² instead of 2 % of the domain.
  - Window sums on the world path use origin-independent summation. Prefix sums starting at the window origin, as in `gaussian_box` in `relief.rs` and `box_sum` in `uplift.rs`, would make a cell's float rounding depend on where its region starts.
- KTD7. **Islands are discrete features carried on plates, drawn at 800 m and 400 m.** A 5-50 km island is only 1-12 coarse cells, so on the grid it would alias.
  - Arc volcanoes are seeded along active trench fronts with gamma-distributed spacing of about 50-80 km.
  - Hotspots are 3 to 8 plumes fixed in the world frame. They drop a volcano onto the passing plate at a set interval, and those volcanoes subside with age until they drown after about 30 Myr.
  - Microcontinents come from the rifting rules, allowed to tear off small slivers.
  - Shelf islands need no new mechanism. They emerge where the broad shelf sits near sea level and 400 m relief breaks the surface.
  - Each feature is drawn as an edifice profile from its type, size and age.
  - Governs R8.
- KTD8. **Ocean depth follows seafloor age.**
  - Depth follows Parsons and Sclater for young floor and flattens after about 70-80 Myr. Ridge crests sit about 2.6 km deep.
  - Trenches are narrow troughs along trench fronts on the downgoing side.
  - Shelves and slopes come from the existing margin fill (`tethys-engine/src/stages/crust.rs` `fill_margins`), re-scoped to the broad pass.
  - Governs R9.
- KTD9. **The playable world is a crop window chosen after tectonics, ringed by a border band.**
  - The window is the playable square inside the wrapped domain with the least continental crust inside its 150 km border band. Ties go to the window whose edges lie farthest from land on a wrap-aware distance-to-land field, then to the lowest offset. The offset is snapped to coarse cells.
  - On most seeds no window edge will be fully free of land: a 6,144 km edge across 3-7 continents rarely misses them all. Minimizing land in the band is therefore the real objective.
  - The playable-to-domain offset is persisted as a world artifact, and U8 and U9 read it.
  - The outer 150 km of the playable world is the border band. Inside it, depth tapers smoothly to abyssal.
  - Any land the band still meets is submerged along the taper, so it becomes a coast rather than a cut. That guarantees R4 even on a seed where no land-free window exists.
  - Instantiates the ocean-border decision, Governs R3 and R4. (session-settled: user-directed — chosen over an ocean border in the simulation too: realistic drift now, simple edges in the game.)
  - Revised 2026-11-25 after U7 measured 3.0-3.7 % submerged land on the gate seeds with a 1.25× domain (stop condition). The domain becomes the playable width times 1.5 (294,912 blocks, 1,536 coarse cells at the default), the supercontinent keeps its share of the domain, and the history places convergence attractors away from a planned window's border band so land tends to stay off the border. The 2 % submerged-land figure becomes a target: close to 2 % is acceptable, up to about 2.5 % on a seed. (session-settled: user-directed — "a is fine as long as we are not sacrificing too much quality and it doesn't have to be perfect it can just be pretty close"; chosen over raising the limit to 4 %, a narrower band, and the same land amount in a bigger domain, which dropped playable land to 11-23 %.) Quality bars of the tectonics gate are unchanged; the 4-minute budget may be exceeded slightly rather than trade quality.
- KTD10. **The broad pass covers the playable world at 800 m. It owns everything non-local.**
  - It runs:
    - crust elevation;
    - flexure, sampled from a periodic solve on the coarse 4.8 km domain grid;
    - swell;
    - open-sea labelling;
    - shelves and slopes;
    - seafloor depth;
    - island edifices at broad scale;
    - uplift and relief at 800 m.
  - It also writes whole-world per-event tables that regions read instead of computing from their own window: today's `band_half_width` in `tethys-engine/src/stages/uplift.rs`, stored in metres, and `oldest[event]` in `tethys-engine/src/stages/relief.rs`.
  - It also computes each cell's depth into its uplift zone (today's `zone_depth`, an uncapped exact distance) over the whole broad grid, in metres, as a broad layer. At world scale belts wider than twice the region margin are expected, so a region could not compute this from its own window.
  - The broad grid extends 128 broad cells (102 km) beyond the playable edge on every side, sampled from the larger domain. Edge regions' margins are therefore defined.
  - Crust, open-sea labelling, shelves, distances and flexure compute over the whole broad grid in memory. They are cheap per cell.
  - Uplift and relief at 800 m run through the region window machinery on 1,024² tiles with a 128-cell margin, so their memory stays bounded.
  - Broad layers are stored as tiles of 1,024² cells, because a single map file is capped at 4,096 cells (`tethys-engine/src/mapfile.rs` `MAX_DIM`).
  - Instantiates the hybrid decision, Governs R11. (session-settled: user-directed — chosen over everything in one 400 m pass, a whole-world 800 m pass only, and tectonics re-run per region: seamless at air scale with full detail where it matters.)
  - Conflict call-out: the decision named flexure among the 800 m work. Flexure runs on the 4.8 km grid instead. Its flexural parameter is 40-150 km, so the result is identical in practice, and it already runs at 4 km today (`flexure_cell_m`). The broad pass keeps 800 m for everything else.
- KTD11. **Regions are a 768² core at 400 m with a 256-cell (102 km) margin, computed whole and cropped to the core.**
  - The margin covers the widest local reach: relief's regional base plus age smoothing, about 90 km. Uplift's zone depth and band widths are sampled from KTD10's broad layer and tables in world coordinates and converted to the local cell size, so they do not depend on the margin.
  - A region reads the coarse tectonics, sampled in world coordinates with a 3-coarse-cell halo, plus the broad tiles under its window and the KTD10 tables. It runs uplift and relief at 400 m.
  - It persists only the core layers the viewer and the next phase need: height, orogeny code, orogeny age and fold relief.
  - Regions with no land, no island feature and no seafloor shallower than 200 m are skipped. The broad pass serves them.
  - R14's tolerance: averaged over 8 km windows, a region's height differs from the broad pass by at most 50 m mean and 150 m maximum. This holds because the broad pass runs the same uplift and relief rules at 800 m.
  - On the world path, `event_id` widens to u16 through a new mapfile `U16` type, read only by world files. `plate_id` stays u8, with its range raised to 255.
  - Skipping is expected to cover 30-50 % of regions, not most of them. Arc volcanoes every 50-80 km and shelves keep many regions in.
  - Governs R11, R12, R14.
- KTD12. **A region's bytes depend only on the world key and the region index.**
  - On the world path, all noise and warp sites keyed by `(seed, k)` use world coordinates under a world salt. That covers `relief.rs`, `uplift.rs`, `structure.rs` and the `code_index` and history sites listed in the repo research. Tile mode keeps `(seed, k)`.
  - The broad pass uses the same world-coordinate noise as regions, so the two agree within KTD11's tolerance.
  - **The world key** hashes the seed, the snapped geometry, the `world_map` section bytes, and every world stage's code version and parameters.
  - **The region key** chains in the hashes of the world sidecars (features, event log, per-event tables, cut offset) and of the broad tiles under its window. It follows the existing cache-key pattern (`tethys-engine/src/pipeline.rs` `cache_key`).
  - **Non-grid outputs** are keyed sidecar files, hashed with blake3 and chained into keys. Mapfiles hold only layers.
  - The visit-order check in `tethys-engine/src/determinism.rs` is the pattern for the build-order test.
  - Governs R2.
- KTD13. **A background builder owns the region queue, the cache and failure handling.**
  - **Cache layout.** One directory per world key, holding `world/`, `broad/` and `regions/`.
  - **Queue order.** Regions build in order of distance to a focus point that the viewer updates, across N workers, and can be cancelled.
  - **Restarts.** A restart resumes from whatever is cached, and stale `.tmp-*` files are swept on start through a shared helper in `pipeline.rs`.
  - **Disk space.** Before each region, the builder checks free space. Below 10 GB it pauses and says so.
  - **Failures.** A failed region is marked failed in memory and does not stop other regions. Builds are deterministic, so an immediate retry would fail again. On the next start, the region is uncached and gets built again.
  - **Pruning.** `tethys cache prune` removes worlds other than the newest per seed. This exists because the machine has repeatedly run out of disk on caches this session, and a world at 400k is tens of GB.
  - Instantiates the background-detail decision, Governs R13. (session-settled: user-directed — chosen over detail on demand only and over all detail up front: a fast first view and no waiting later.)
- KTD14. **The viewer draws a level-of-detail world.**
  - **While the world is being created**, the viewer shows the current stage (tectonics, cut, broad pass) with elapsed time and a stage-level progress bar, and lets the user cancel. If creation fails, an error panel names the failing stage and its message. A cache hit goes straight to the world.
  - **Three draw levels**, picked by on-screen cell size: the whole-world overview texture downsampled from the broad pass, then streamed 1,024² broad chunks at the broad cell, then region images at 400 m. The broad chunks are also the permanent source for skipped regions and the apron fallback. No single texture exceeds the GPU limit at any supported width.
  - Region tiles swap in as they finish. Each tile carries a one-cell apron from its neighbours, so hillshade and texture filtering show no line at region edges.
  - An overlay shows each region as queued, building, done, skipped or failed, plus overall progress. Progress counts done plus skipped over all regions, and failed regions are listed separately with their error.
  - When the builder pauses for low disk, a banner shows free space, the threshold, and how to resume.
  - Governs R17, R18, and the viewing half of R12.
- KTD15. **ENG-08 gains a world fixed set, and the per-tile set stays.**
  - The world set is 2 seeds at 98,304 blocks. For each seed it covers the world files, the broad tiles and 3 regions at fixed indices recorded in the script. Fixed indices keep the set from depending on tuning. The set is sized for CI disk and memory.
  - It has its own expected-count variable beside `EXPECTED_FILES`, and CI's manifest comparison reads both.
  - The existing 54-file per-tile set stays until the per-tile harness is removed.
- KTD16. **World tectonics speed comes from a fallback ladder that never trades away determinism.** Each rung is taken only if the previous one leaves the U4 time budget unmet. The budget is world tectonics within 4 minutes and 4 GB at 196,608 blocks.
  1. Row-parallel per-step work. Per-cell gathers in composite, each 1D distance-transform line and each box-blur row or column run on threads. Their results do not depend on thread count. Float reductions stay serial, or use fixed per-row partials combined in row order.
  2. `MAX_STEP_CELLS` raised to 2. Per-plate frames never resample, so bigger steps do not blur outlines. A test confirms collisions still fire.
  3. Collision detection and the per-step rules run on a 9.6 km grid, while plate references and the present-day composite stay at 4.8 km.

### High-Level Technical Design

Data flow from seed to viewer. The 4.8 km world tectonics runs on the wrapped domain. Everything after the cut runs in the playable frame.

```mermaid
flowchart TB
  P[World params: width snapped per KTD2] --> T[World tectonics, wrapped 4.8 km: plates, events, island features, seafloor age]
  T --> C[Cut: crop window + border band, KTD9]
  C --> B[Broad pass 800 m, tiled: crust, flexure from periodic 4.8 km solve, ocean depth, edifices, uplift and relief, per-event tables]
  B --> V[Viewer overview]
  B --> Q[Builder queue, nearest to focus first]
  T --> Q
  Q --> R[Region 400 m: 768 core + 256 margin, cropped]
  R --> V
```

Region lifecycle, shown in the viewer per R18:

```mermaid
stateDiagram-v2
  [*] --> Queued
  Queued --> Skipped: ocean-only (KTD11)
  Queued --> Building: worker free, nearest to focus
  Building --> Done: cropped core written
  Building --> Failed: error
  Failed --> Queued: next start (uncached)
  Building --> Queued: cancelled or paused (disk low)
  Done --> [*]
  Skipped --> [*]
```

Grid geometry at the three supported anchor widths (KTD2, KTD3):

| Playable width (blocks) | km | Coarse cells (playable / domain) | Broad cells (800 m) | Region cores |
|---|---|---|---|---|
| 98,304 | 2,458 | 512 / 640 | 3,072² | 8 × 8 |
| 196,608 (default) | 4,915 | 1,024 / 1,280 | 6,144² | 16 × 16 |
| 393,216 | 9,830 | 2,048 / 2,560 | 12,288², or 6,144² at 1.6 km | 32 × 32 |

### Assumptions

- Plate speeds giving 1 to 2 domain widths of travel produce collisions between separate continents within the history. U4 checks this before later units build on it.
- 4.8 km coarse cells with per-plate frames keep outlines crisp enough. U4's outline gate checks this.
- A 50 m mean swap tolerance (KTD11) reads as no jump from the air. U13's flyover confirms or tightens it.
- Island and continent counts at 393,216 blocks may exceed R7's 3-7. R7 is judged at the default width.
- Ocean-only skipping covers 30-50 % of regions. With 6 workers a 196,608 world's regions build in about 2-3 minutes. U12 measures both.

### System-Wide Impact

- **Per-tile path, the mod and `world.pin`:**
  - These stay byte-stable (KTD1), so existing mod saves, the gradle tests and the per-tile ENG-08 set keep passing.
  - `tethys-jni/src/engine.rs` is untouched in this phase; the next phase moves it to the world. `tethys-engine/src/column.rs` changed on 2026-11-25 for the user's world height decision: the ColumnSettings default became y -512..2031 at 5 m per block, with the mod's dimension, noise settings and world preset to match. The column rule runs at chunk time, so no cached output or ENG-08 bytes change. An existing mod save would generate new chunks at the new vertical scale beside its old ones; saves from before this phase are not carried forward.
- **CLI:**
  - `generate`, `report`, `render` and `check-determinism` gain world forms (U10, U12).
  - `layers` stays per-tile in this phase. `serve` gained read-only world routes (`/world`, `/world/cell`, `/world/map.png`) on 2026-11-25; the user approved committing them. Handler tests for them are a follow-up.
  - `manifest` is layout-agnostic.
- **Rendering and viewer:**
  - `tethys-render`'s `View`, `read_cell` and `read_profile` gain world positions (U11).
  - The viewer's inspector and section switch to world lookups.
  - The per-tile viewer mode remains behind a developer flag.
- **CI:**
  - ENG-08 compares manifests across six targets. The world set needs its own expected count (KTD15), and both sets must stay deterministic on every target (KTD6's scalar FFT).
- **Disk and memory on the user's machine:**
  - A world is about 2.5-3.5 GB at 196,608 blocks and 7-14 GB at 393,216.
  - Every tuning change makes a new world key, so pruning and the free-space pause (KTD13) protect the disk.
- **Planning records:** DEC-01 is superseded and DEC-02 is answered. Both are recorded in U13.

### Risks

| Risk | Mitigation |
|---|---|
| Plates still cannot travel or collide enough at acceptable cost | U4 gate measures travel and collisions on three seeds before broad and region work starts; stop condition |
| World tectonics is too slow: steps grow with travel in cells, so the 196,608 estimate is 3.5-21 minutes single-threaded | Time and memory budget in the U4 gate, before U8; KTD16 ladder; per-plate rasters bounded to extent (KTD3) |
| Broad pass peak memory: 8-13 GB at 196,608 if computed whole | Uplift and relief on tiles with margins; tectonic state released first; f32 working fields (KTD3, KTD10); 12 GB assertion in U8 |
| Per-tile bytes drift, so the mod's saved worlds and gradle test pins are refused | World settings in their own section; tile mode at every shared site (KTD1); per-tile ENG-08 set and gradle tests stay in the Verification Contract |
| Disk fills during tuning | Core-only region layers, ocean-only skip, free-space pause and `cache prune` (KTD13) |
| Seams from noise or reductions that still read tile-local values | World-coordinate keys (KTD12); per-event tables (KTD10); one-big-region versus tiles equality test (U9) |
| Physical widths do not scale with the world, so continents read as "mostly margin" | Side-fraction helpers fall to their absolute caps on a world. U13 tunes those caps toward the survey targets, recorded per change |
| ENG-08 drift across CI targets from the new FFT | Scalar mixed-radix FFT under `libm` (KTD6); world fixed set (KTD15) |

### Sequencing

Order: U1, U2, U3, U4 (gate), then U5 and U6, then U7, U8, U9, U10, U11, U12, U13. U12's determinism checks are written alongside U9 and U10 and finished in U12.

```mermaid
flowchart TB
  U1 --> U2 --> U3 --> U4
  U4 --> U5
  U4 --> U6
  U5 --> U7
  U6 --> U7
  U7 --> U8 --> U9 --> U10 --> U11
  U9 --> U12
  U10 --> U12
  U11 --> U13
  U12 --> U13
```

---

## Implementation Units

| U-ID | Title | Key files | Depends on |
|---|---|---|---|
| U1 | World params, specs, keys and sidecars | `params.rs`, `pipeline.rs`, `mapfile.rs` | none |
| U2 | Wrapped grid primitives | new `torus.rs`, `grid.rs`, `crust/flexure.rs` | U1 |
| U3 | Plates in their own frame on the torus | `tectonics/plates.rs`, `tectonics/history.rs` | U2 |
| U4 | World layout, supercontinent cycle and the gate | new `tectonics/world_layout.rs`, `history.rs`, `report.rs` | U3 |
| U5 | Tectonic rules at world scale | `tectonics/rules.rs`, `history.rs`, `uplift.rs`, `relief.rs` | U4 |
| U6 | Island features and seafloor | new `tectonics/features.rs`, `history.rs` | U4 |
| U7 | Crop window and border band | new `world/cut.rs` | U5, U6 |
| U8 | Broad pass | new `stages/broad.rs`, `crust.rs`, `uplift.rs`, `relief.rs` | U7 |
| U9 | Region detail pass | `tectonics.rs`, `uplift.rs`, `relief.rs`, `structure.rs` | U8 |
| U10 | Background builder and cache tools | `world/mod.rs`, `tethys-cli/src/main.rs` | U9 |
| U11 | Viewer level-of-detail world | `tethys-viewer/src/worker.rs`, `app.rs`, `tethys-render` | U10 |
| U12 | World report, determinism, ENG-08 and measurements | `report.rs`, `determinism.rs`, ENG-08 script | U9, U10 |
| U13 | Survey, tuning and records | `.planning/` files | U11, U12 |

All engine paths are under `tethys-engine/src/` unless shown otherwise.

### U1. World params, specs, keys and sidecars

**Goal:** A validated world width and the world, broad and region specs every later unit builds on.

**Requirements:** R1, R16. KTD1, KTD2, KTD3, KTD13 (cache layout only).

**Dependencies:** None.

**Files:**
- `tethys-engine/src/params.rs` (a new `world_map` section, separate from `WorldParams` per KTD1. Its `world_width_blocks` field defaults to 200,000, is accepted from 100,000 to 400,000 and is snapped per KTD2)
- `tethys-engine/src/pipeline.rs` (`WorldSpec`, `BroadSpec` and `RegionSpec`; the grid abstraction that these and `ContinentSpec` provide; world key and region key per KTD12; world cache directory; keyed sidecar read and write)
- `tethys-engine/src/mapfile.rs` (tiled layer read and write for broad tiles; header carries the region index; a `U16` dtype under a world-file header version, so per-tile files keep their format)
- `tethys-engine/src/lib.rs`
- Tests: `tethys-engine/src/params.rs` unit tests, `tethys-engine/tests/world.rs` (new)

**Approach:**
1. Add the `world_map` section and the snapping function, returning playable width, domain width, coarse count, broad cell size and region grid.
2. Add `WorldSpec` (seed, snapped geometry, world salt) and `RegionSpec` (index, core and margin window in world cells), plus the grid abstraction. Keep `ContinentSpec` and the per-tile byte output untouched.
3. Add the world key, the keyed sidecar format, and the world cache directory and tile naming per KTD12 and KTD13.

**Patterns to follow:** the `WorldParams` validation table and range errors in `params.rs`. The `continent_dir` and `cache_key` shape in `pipeline.rs`.

**Test scenarios:**
- A width of 200,000 snaps to 196,608, with 1,024 coarse cells, a domain of 294,912 blocks (245,760 before the KTD9 revision) and a 16 × 16 region grid.
- Widths of 100,000 and 400,000 snap to 98,304 and 393,216.
- 99,999 and 400,001 are rejected with a range error naming `world.world_width_blocks`.
- A width whose nearest multiple has a coarse count that is not 2-3-5-smooth snaps to the nearest smooth one, and the correction is reported.
- A broad tile written and read back is bit-identical, and its header carries the region index and world origin.
- Region windows tile the playable world with no gap or overlap in core cells.
- Per-tile `world_bytes` and every per-tile cache key are byte-identical before and after U1, checked against a recorded key for seed 1 at k 0,0.
- A sidecar written and read back is byte-identical, and changing one byte changes the region key that chains it.
- A `U16` layer round-trips, and a per-tile file written after U1 is byte-identical to one written before it.

**Verification:** World geometry is computed from params alone, the per-tile tests still pass unchanged, and tiled map files round-trip.

### U2. Wrapped grid primitives

**Goal:** One tested module of torus operations that every world stage uses instead of box-edge rules.

**Requirements:** R3, R12. KTD6.

**Dependencies:** U1.

**Files:**
- `tethys-engine/src/torus.rs` (new: wrapped neighbours, periodic distance transform, periodic B-spline sampler in world coordinates, wrapped connected components)
- `tethys-engine/src/stages/crust/flexure.rs` (scalar mixed-radix 2/3/5 periodic FFT, with no padding on the world path; the existing radix-2 padded path stays for per-tile)
- `tethys-engine/src/stages/tectonics/rules.rs` (a periodic variant of `feature_transform`)
- `tethys-engine/src/grid.rs`
- Tests: `tethys-engine/src/torus.rs` unit tests, `tethys-engine/src/stages/crust/flexure.rs` unit tests

**Approach:**
1. Implement each primitive against a brute-force reference on small grids.
2. The FFT uses only `libm` and fixed loop order. Factor sizes into 2, 3 and 5. Reject other sizes.

**Execution note:** Write each primitive test-first against the brute-force reference.

**Patterns to follow:** `rules::feature_transform` (the Felzenszwalb-Huttenlocher envelope); `grid::upsample_bspline`; the row-major write-after-read discipline.

**Test scenarios:**
- A single seed point at (0, 0) on a 64² torus gives the same distance at (63, 0) as at (1, 0).
- The periodic distance transform equals brute-force wrapped Euclidean distance on random masks of 48² and 60² cells.
- A blob crossing the wrap seam is one connected component.
- The B-spline sampler is continuous across the seam: values just either side of x = 0 differ by no more than inside the grid.
- The FFT forward-then-inverse round-trips random data at sizes 640, 1,280 and 768 within 1e-9 relative error.
- A 1,280-point FFT matches a naive DFT at 30 random frequencies.
- A size with factor 7 is rejected.

**Verification:** The module passes against brute force, and outputs are bit-identical across two runs.

### U3. Plates in their own frame on the torus

**Goal:** Plates move by wrapped translation and spin while keeping crust and outlines in a plate-local reference that is never resampled.

**Requirements:** R3, R5, R6. KTD3, KTD4.

**Dependencies:** U2.

**Files:**
- `tethys-engine/src/stages/tectonics/plates.rs` (reference raster sized to the plate's extent; accumulated transform; continental signed-distance field; wrapped `composite`, `cell_at`, `transfer`; walls and edge inflow off on the world path)
- `tethys-engine/src/stages/tectonics/history.rs` (world-path step loop using the new composite; world-mode `classify` on wrapped neighbours)
- `tethys-engine/src/stages/tectonics/rules.rs` (world-mode `neighbours`, with the trench-front and accretion neighbour use routed through U2)
- Tests: `tethys-engine/src/stages/tectonics/plates.rs` unit tests, `tethys-engine/tests/world.rs`

**Approach:**
1. Add a world-path plate type, or mode, holding its reference raster, signed-distance field and transform. The per-tile plate code stays.
2. Compose by inverse-transforming each world cell into each plate, in rank order, with wrapped indexing. Ties go to plate rank, then cell index, as today.
3. Write accreted crust into the reference at plate coordinates. The reference grows its extent when needed.
4. Switch `heal_sutures` to wrapped components and the KTD6 absolute cap on the world path. Do it here, so the U4 gate measures a representative history.

**Patterns to follow:** `Plate::to_local` and `to_global`, `composite`, `recentre` in `plates.rs`; tie-breaking by rank.

**Test scenarios:**
- A square plate translated by exactly one domain width returns bit-identical to its start.
- A plate moved across the seam keeps its full area, with no cell lost or doubled.
- A circle-shaped continent spun through 360° in 2° steps keeps its outline: the transition width between 10 % and 90 % continental stays within one coarse cell.
- Two plates overlapping at the seam resolve ownership by rank, the same as when they overlap in the interior.
- Accretion at the plate's extent edge grows the reference without shifting existing cells.
- The memory of a plate covering 10 % of a 1,280² domain is proportional to its extent, not the domain.
- An inland sea of 100,000 km² survives healing on the world path, while a 5,000 km² suture hole heals.
- One history step at 1,280² with 20 plates is timed and recorded as the baseline for KTD16.

**Verification:** Plates travel and spin on the torus with exact area conservation and no outline blur.

### U4. World layout, supercontinent cycle and the gate

**Goal:** A seeded world history in which continents disperse and reconverge across the whole domain, and a measured gate showing it meets R5 and R6 before broad and region work starts.

**Requirements:** R5, R6, R7, AE4. KTD5, KTD4.

**Dependencies:** U3.

**Files:**
- `tethys-engine/src/stages/tectonics/world_layout.rs` (new: seeded supercontinent shape, plate seeds across the domain, attractor points)
- `tethys-engine/src/stages/tectonics/history.rs` (world-path motion drawing in the no-net-rotation frame with no reference plate; cycle phases; `MAX_STEPS` sized to the world)
- `tethys-engine/src/stages/tectonics.rs` (world tectonics entry point; coarse-only outputs; world-mode limits for `MAX_COARSE_CELLS`, `MAX_PLATES`, the plate count range and the plate ID range)
- `tethys-engine/src/report.rs` (outline and travel statistics used by the gate)
- `tethys-cli/src/main.rs` (a coarse world PNG render, so the gate can be judged by eye)
- Tests: `tethys-engine/tests/world.rs`

**Approach:**
1. Generate the starting supercontinent and seed 10 to 20 plates across the domain from the seed.
2. Drive dispersal, then convergence toward the attractors. The present-day time within the cycle is drawn from the seed.
3. Add gate statistics:
   - travel per plate in domain widths;
   - the number of collisions between continents that started apart;
   - coastline transition width;
   - the compactness of each continent's outline, measured on a smoothed contour.

**Execution note:** Run the gate on seeds 1, 2 and 2444543505858278042 at 98,304 and 196,608 blocks.
- Record its numbers, a coarse world PNG per seed, and world tectonics time and peak memory in the survey file.
- AE4 is about how coastlines read, which the statistics only stand in for. The gate PNGs are part of the gate record, for the user to look at before U8.
- Apply KTD16's ladder only as far as the 4-minute, 4 GB budget requires.
- Stop per the Goal Capsule if the gate fails.

**Patterns to follow:** `draw_motions`, `seeds`, `fragments` and `try_split` in `history.rs` (replaced on the world path, kept for per-tile); the no-net-rotation frame from DEC-P21-08.

**Test scenarios:**
- Covers AE4. At 196,608 blocks the gate passes on each gate seed when all four hold:
  - the median coastline transition width is no more than 2 coarse cells (9.6 km);
  - measured on a smoothed contour of the continental signed-distance field (marching squares), not on cell edges, no continent over 200,000 km² has an isoperimetric compactness above 0.5, and the median across those continents is at most 0.35. A square scores about 0.785 and a disc 1.0, so both fail;
  - the fastest plates travel at least 1 domain width;
  - at least one collision occurs between continents that were apart after dispersal.
- The same seed and width produce bit-identical coarse outputs on two runs.
- Present-day land share at 196,608 lands within 20-40 % on at least 8 of 10 seeds: the three gate seeds plus seven random seeds recorded in the survey file. R7's 25-35 % is the target that U13 tunes toward.
- No continent touches itself across the seam in a way that would make it its own neighbour, at the default width.
- World tectonics at 196,608 blocks finishes within 4 minutes and 4 GB peak on the gate seeds, after the KTD16 rungs needed to get there.
- If KTD16's rung 2 is taken: a synthetic head-on collision fires at `MAX_STEP_CELLS` 2 on the same step count as at 1.
- If rung 1 is taken: results are bit-identical with 1 and 8 threads.

**Verification:** The gate numbers are recorded for the gate seeds, and pass, before U8 starts.

### U5. Tectonic rules at world scale

**Goal:** The Phase 02.1 rules (collision, subduction, arcs, retro-arc wedges, rifting, accretion, healing) work with many plates, many episodes and no box edges.

**Requirements:** R5, R8 (rifted pieces), R10. KTD6, KTD11 (ID widths).

**Dependencies:** U4.

**Files:**
- `tethys-engine/src/stages/tectonics/rules.rs` (wrapped neighbours and fronts; side-fraction helpers capped at absolute values on the world path; rifting allowed to tear off microcontinent slivers)
- `tethys-engine/src/stages/tectonics/history.rs` (`event_id` widened to u16 on the world path)
- `tethys-engine/src/stages/tectonics.rs` (world output layer specs using the `U16` dtype; world code version only)
- `tethys-engine/src/stages/uplift.rs` (`ZONE_SLOTS` sized from the event count on the world path)
- `tethys-engine/src/stages/relief.rs` (`oldest` sized from the event count on the world path)
- `tethys-engine/src/report.rs` (`logged` and the event-ID reads widened for world reports)
- Tests: `tethys-engine/src/stages/tectonics/rules.rs` unit tests, `tethys-engine/tests/world.rs`, existing `tethys-engine/tests/tectonics.rs`

**Approach:**
1. Route the remaining distance and belt calls on the world path through U2's primitives. Neighbours and healing moved in U3.
2. Widen episode IDs and the tables indexed by them on the world path.
3. Re-run the per-tile tests to confirm the tile path is unchanged.

**Patterns to follow:** the existing rule tests in `rules.rs` (synthetic margins); `trench_fronts`, `accretion`, `retro_wedge`.

**Test scenarios:**
- A synthetic convergent margin straddling the seam builds the same wedge as when centred.
- A history with more than 255 episodes keeps distinct event IDs, and every high-ground cell traces to a logged event.
- A rift on a large continent produces at least one microcontinent sliver of 10,000-200,000 km² on a seeded test case.
- Every existing `tethys-engine/tests/tectonics.rs` test passes unchanged on the per-tile path.

**Verification:** World histories contain collisions, arcs, wedges and rifted pieces, and the per-tile suite is green.

### U6. Island features and seafloor

**Goal:** Arc volcanoes, hotspot chains and seafloor age come out of the history as plate-carried features and fields.

**Requirements:** R8, R9. KTD7, KTD8.

**Dependencies:** U4.

**Files:**
- `tethys-engine/src/stages/tectonics/features.rs` (new: the feature record with type, plate, position in plate frame, birth time and size; arc seeding along fronts; hotspot plumes)
- `tethys-engine/src/stages/tectonics/history.rs` (carry features with plates; drop features that subduct; seafloor age per oceanic cell)
- `tethys-engine/src/stages/tectonics.rs` (feature list output; seafloor age output)
- Tests: `tethys-engine/src/stages/tectonics/features.rs` unit tests, `tethys-engine/tests/world.rs`

**Approach:**
1. Seed arc volcanoes on active trench fronts with gamma-distributed spacing.
2. Seed 3 to 8 world-fixed plumes, each dropping a volcano onto the plate above at a set interval.
3. Features move with their plate's transform. A feature on subducting crust is removed.
4. Track oceanic age from birth at ridges for KTD8.

**Patterns to follow:** salted hashing through `hash::hash`; plate-local coordinates from U3.

**Test scenarios:**
- A plate moving at constant velocity over one plume leaves a straight chain whose ages increase in the direction of motion.
- The spacing between arc volcanoes along a 2,000 km front has a mean of 50-80 km.
- A volcano carried onto a trench is removed on the step its cell subducts.
- Seafloor age is 0 at a spreading ridge and increases with distance on both sides.
- The feature list is bit-identical across two runs and sorted by a stable key.

**Verification:** World histories carry arc and hotspot features and a seafloor age field.

### U7. Crop window and border band

**Goal:** A playable square cut from the wrapped domain with open ocean all round, guaranteed even when no land-free window exists.

**Requirements:** R3, R4, AE3. KTD9.

**Dependencies:** U5, U6.

**Files:**
- `tethys-engine/src/world/cut.rs` (new: wrap-aware distance to land, window choice snapped to coarse cells, border band mask and taper)
- `tethys-engine/src/world/mod.rs` (new)
- Tests: `tethys-engine/src/world/cut.rs` unit tests, `tethys-engine/tests/world.rs`

**Approach:**
1. Compute the periodic distance to land on the coarse domain.
2. Choose the window offset per KTD9: least continental area inside the border band, then farthest edge distance from land, then lowest offset.
3. Record the submerged continental area per seed, for the world report.
4. Persist the playable-to-domain offset as a world sidecar, and emit the border band mask and taper that the broad pass applies.

**Patterns to follow:** U2's periodic distance transform; the existing shelf and edge fade in `crust.rs` (`fade_at`, `fill_margins`).

**Test scenarios:**
- Covers AE3. A continent placed across the domain seam ends up whole inside the chosen window.
- With land everywhere except one ocean strip, the window edges fall in the strip.
- With a ring-shaped supercontinent that no window can avoid, the band submerges the land it meets. The playable border shows only ocean and no straight coastline at the window edge.
- The window choice is identical on two runs, and its offset is a multiple of the coarse cell.
- On the gate seeds, the continental area submerged by the band is close to 2 % of present-day land, at most about 2.5 % on any seed (revised 2026-11-25, see KTD9). If it is far over, stop per the Goal Capsule. Measured at U7: 1.42 / 0.47 / 1.47 % on the gate seeds; seeds 5, 8, 13, 21, 34, 55 reach 2.5-10.4 % and are carried to U13.

**Verification:** Every gate seed has ocean on all four borders.

### U8. Broad pass

**Goal:** The whole playable world at 800 m, with crust, flexure, ocean depth, island edifices, uplift, relief and the per-event tables. This is what the viewer shows first and what regions read.

**Requirements:** R9, R11, R14, R15. KTD3, KTD8, KTD10.

**Dependencies:** U7.

**Files:**
- `tethys-engine/src/stages/broad.rs` (new: orchestrates the broad pass over tiles and writes broad tiles and per-event tables)
- `tethys-engine/src/stages/crust.rs` (world-path crust: open sea per KTD6, periodic flexure on the coarse grid, seafloor depth per KTD8, shelves, border band taper)
- `tethys-engine/src/stages/uplift.rs` (accept per-event band widths from a table; run at 800 m)
- `tethys-engine/src/stages/relief.rs` (accept `oldest[event]` from a table; run at 800 m)
- `tethys-engine/src/stages.rs`
- Tests: `tethys-engine/tests/world.rs`, `tethys-engine/tests/uplift_relief.rs` (per-tile unchanged)

**Approach:**
1. Release the tectonic state. Sample coarse tectonics to the broad grid, which is the playable world plus a 102 km ring (KTD10), with U2's B-spline in world coordinates through the persisted offset.
2. Run crust over the whole broad grid, taking flexure from a periodic solve on the coarse domain grid.
3. Move every noise and warp site used by uplift and relief to world coordinates per KTD12. Do this before regions exist, so broad and regions agree.
4. Compute the per-event tables (in metres) and the zone-depth layer over the whole broad grid, and write them as sidecars and broad layers.
5. Run uplift and relief at the broad cell on tiles with margins, reading the tables.
6. Draw island edifices from the feature list at broad scale.
7. Write broad layers as tiles per KTD10.

**Patterns to follow:** `Crust::run`, `flexural_correction_m`, `fill_margins`; `Region` and `gaussian_box` in `relief.rs`.

**Test scenarios:**
- Open sea is the water connected to the border band. An enclosed 50,000 km² inland sea is labelled enclosed, not filled.
- Seafloor depth at age 0 is 2.6 km ± 0.2 km, at 25 Myr 4.4 ± 0.3 km, and it flattens by 80 Myr.
- A volcano feature produces an edifice whose summit rises above sea level when young and sits below sea level after 30 Myr of subsidence.
- Per-event band widths computed on the whole world equal those the per-tile code computes for the same synthetic belt.
- Zone depth for a belt 400 km wide, sampled into a region whose margin cannot reach the belt's far edge, equals the whole-grid value at that cell.
- The broad pass at 98,304 blocks is bit-identical on two runs.
- Zero noise and zero fold amplitude give broad height equal to broad crust elevation bit for bit (the world form of criterion 5's first clause).
- Peak memory of the broad pass at 196,608 blocks stays below 12 GB.
- Broad uplift and relief computed tile by tile equal the same computed over a whole 98,304 broad grid, bit for bit.
- Per-tile outputs for seed 1 at k 0,0 are byte-identical before and after U8.

**Verification:** A broad world exists for the gate seeds, and its peak memory and time are recorded.

### U9. Region detail pass

**Goal:** 400 m detail per region that matches its neighbours and the broad pass, and is identical regardless of build order.

**Requirements:** R2, R10, R11, R12, R14, AE1, AE2. KTD11, KTD12.

**Dependencies:** U8.

**Files:**
- `tethys-engine/src/stages/tectonics.rs` (upsampling moved here from `Tectonics::run`; `code_index` in world coordinates under the world salt)
- `tethys-engine/src/stages/uplift.rs`, `tethys-engine/src/stages/uplift/structure.rs` (fold trains in world metres, re-keyed in U8; origin-independent window sums on the world path)
- `tethys-engine/src/stages/relief.rs` (reads tables and broad tiles; origin-independent window sums on the world path per KTD6)
- `tethys-engine/src/stages/region.rs` (new: builds the region window with its margin, runs the stages, crops, persists the core layers, decides ocean-only skip)
- Tests: `tethys-engine/tests/world.rs`

**Approach:**
1. Build the 1,280² window: the core plus the margin.
2. Sample tectonics and broad inputs for the window. Run uplift and relief at 400 m. Crop to the core.
3. Persist height, orogeny code, orogeny age and fold relief only.
4. Skip regions meeting the KTD11 ocean-only test.

**Execution note:** Write the equality test first: on a small world, one big region covering a 3 × 3 block of cores must equal the nine cores built separately, bit for bit.

**Patterns to follow:** `Region` and `gaussian_box` (already window-shaped) in `relief.rs`; the stage cache-key chain in `pipeline.rs`.

**Test scenarios:**
- One big window covering 3 × 3 cores equals the nine cores computed separately, bit for bit, at 98,304 blocks.
- Covers AE1. Building all regions of a 98,304 world east-to-west, west-to-east and in a shuffled order gives identical files. The worker-count variant is in U10.
- Covers AE2. Along every shared core edge, the 99th-percentile height step across the edge is no larger than the steps on the lines just inside the two cores beside it, with 10 % and 1 m of slack. (Revised 2026-11-25, user-approved: the whole-core comparison failed at 117 vs 72 m because edges cross more coastal slope than the average core cell, while the 3 × 3 window equals the nine cores bit for bit and each edge's step matched the steps beside it.)
- Region height averaged over 8 km windows differs from the broad pass by at most 50 m mean and 150 m maximum (KTD11).
- A deep-ocean region with no feature is skipped, and a region holding one hotspot volcano is not.
- Fold ridges appear only in collision foothills, as Phase 02.1 required: the per-tile fold-zoning check rerun on a region gives the same verdict.

**Verification:** Regions are seamless, order-independent and match the broad pass within tolerance.

### U10. Background builder and cache tools

**Goal:** A builder that fills in regions nearest the focus first, survives interruption, and never fills the disk.

**Requirements:** R13, R15. KTD13.

**Dependencies:** U9.

**Files:**
- `tethys-engine/src/world/mod.rs` (the module root U7 creates, extended with the world orchestrator: world and broad generation; region queue with focus, workers, cancellation, resume, free-space check, failure marking)
- `tethys-engine/src/pipeline.rs` (the shared `.tmp-*` sweep and atomic rename helper)
- `tethys-cli/src/main.rs` (`tethys world generate`, `tethys world regions`, `tethys cache prune`, `tethys cache size`)
- Tests: `tethys-engine/tests/world.rs`, `tethys-cli/tests/world.rs` (new)

**Approach:**
1. Generate the world and broad pass, then enqueue every region in focus order.
2. Workers take the nearest queued region, and focus changes re-sort the queue.
3. Before each region, check free space and pause below 10 GB, reporting the pause.
4. On start, sweep stale `.tmp-*` files and mark cached regions done.

**Patterns to follow:** the cache-hit-by-path rule and atomic `.tmp` rename in `pipeline.rs`; the viewer worker's job coalescing in `tethys-viewer/src/worker.rs`.

**Test scenarios:**
- With the focus at the world centre, the first four regions built are the four nearest the centre.
- Moving the focus mid-build makes the next region taken the one nearest the new focus.
- Killing a build after 5 regions, then restarting, builds only the remaining regions, and the final files equal an uninterrupted build.
- A stale `.tmp-` file in the region directory is removed on start.
- With a free-space threshold set above the available space, the builder pauses before the first region and reports why.
- A region whose build is forced to fail is marked failed and does not stop other regions.
- `tethys cache prune` keeps only the newest world key for each seed and reports the bytes freed.
- Covers AE1. Building every region with 1 worker and with 4 workers gives identical files.

**Verification:** A full 98,304 world builds in the background from a cold cache and resumes correctly after interruption.

### U11. Viewer level-of-detail world

**Goal:** Fly over the whole world, watch detail fill in, and see no lines between regions.

**Requirements:** R12, R14, R17, R18, F1. KTD14.

**Dependencies:** U10.

**Files:**
- `tethys-viewer/src/worker.rs` (world mode: owns the builder, sends the focus, receives per-region completion and state)
- `tethys-viewer/src/app.rs`, `tethys-viewer/src/view.rs` (overview texture plus region tiles; swap on completion; progress overlay)
- `tethys-viewer/src/main.rs`, `tethys-viewer/src/params.rs` (world width and seed arguments)
- `tethys-render/src/lib.rs`, `tethys-render/src/view.rs` (render a region tile with its apron; hillshade continuous across tiles; the view carries a world position in world mode)
- `tethys-render/src/cell.rs`, `tethys-render/src/profile.rs`, `tethys-viewer/src/inspector.rs`, `tethys-viewer/src/section.rs` (world-coordinate lookup that reads the region when built and the broad pass otherwise)
- Tests: `tethys-render/tests/world_tiles.rs` (new)

**Approach:**
1. World mode is the default. Its key is seed, snapped width and overrides, replacing `GenKey`'s `k`. The per-tile `k` mode stays behind a developer flag.
2. On a cold open, show the creation state per KTD14 until the broad pass exists, then render the overview.
3. Request region images as the builder reports completions, and crossfade each one in over about 300 ms rather than popping it in.
4. Draw each tile with a one-cell apron taken from neighbours, or from the broad pass where a neighbour is missing.
5. Show region states and overall progress.

**Patterns to follow:** `tethys_render::load_layer`, `resolve`, `hillshade_for`, `render_layer`; the `Scene` zoom in `app.rs`.

**Test scenarios:**
- Rendering two adjacent region tiles with aprons and stitching them gives the same pixels as rendering one window covering both.
- A tile whose neighbour is not built yet takes its apron from the broad pass, with no transparent or black edge.
- The overview of a 98,304 world renders without exceeding the GPU texture limit reported by the renderer.
- The inspector at a world position returns the region's height where the region is built and the broad height where it is not.
- At 196,608 and 393,216 blocks the viewer draws through the three levels in KTD14, and no texture it creates exceeds the reported GPU limit.
- A forced failure during world creation shows the error panel naming the stage. A forced low-disk pause shows the banner.

**Verification:** The world opens in the viewer, regions fill in nearest-first, and zooming to region edges shows no line. Checked by a screenshot at a region corner.

### U12. World report, determinism, ENG-08 and measurements

**Goal:** Numbers for every Success Criterion, a build-order determinism check, a world fixed set in CI, and recorded cost per width.

**Requirements:** R2, R7, R8, R12, R15, R16. KTD12, KTD15.

**Dependencies:** U9, U10.

**Files:**
- `tethys-engine/src/report.rs` (`tethys report --world`: land share, continent count and sizes, island count by type, seam statistic, hypsometry, swap tolerance, each printed with its filter)
- `tethys-engine/src/determinism.rs` (build-order and worker-count check for regions)
- `.github/scripts/eng08-fixed-set.sh`, `.github/workflows/ci.yml` (world fixed set beside the per-tile set; new expected file count)
- `tethys-cli/src/main.rs` (report flags; `tethys render --world` for broad tiles and regions. `layers` stays per-tile in this phase; `serve`'s world routes are described in System-Wide Impact)
- Tests: `tethys-engine/src/report.rs` unit tests, `tethys-cli/tests/report.rs`

**Approach:**
1. Add each statistic with a unit test on a hand-built grid.
2. Generalize the visit-order check to region build orders and worker counts.
3. Add the world fixed set per KTD15 and pin its file count from the first real run.
4. Measure time and peak memory for world creation and for a full background build at 98,304, 196,608 and 393,216 blocks. Record:
   - the share of regions skipped as ocean-only;
   - broad and region bytes on disk per world;
   - which KTD16 rungs were needed.

**Patterns to follow:** existing report checks and stat lines; `determinism.rs`; `eng08-fixed-set.sh`.

**Test scenarios:**
- Continent count on a hand-built world with three separate landmasses is 3, and their areas are exact.
- The swap statistic reports the mean absolute hillshade difference between the broad render and the region render of the same area, over 8 km windows, alongside the height tolerance from KTD11.
- Island classification counts one of each type on a hand-built world with one arc volcano, one hotspot volcano, one sliver and one shelf island.
- The seam statistic is 0 on a world built as one window, and positive when a deliberate offset is injected along one region edge.
- The determinism check passes on the world fixed set and fails when one region file is altered.
- The world fixed set file count is constant across two runs.

**Verification:** `tethys report --world` prints every Success Criterion number, ENG-08 passes locally with both sets, and measurements are written to the survey file.

### U13. Survey, tuning and records

**Goal:** Defaults tuned so the gate seeds meet R7 and R16, the records updated, and the viewer ready for the user's flyover.

**Requirements:** R7, R8, R9, R16, Success Criteria. KTD2, KTD5, KTD7.

**Dependencies:** U11, U12.

**Files:**
- Parameter defaults in `tethys-engine/src/stages/tectonics.rs`, `tethys-engine/src/stages/tectonics/features.rs`, `tethys-engine/src/stages/crust.rs`, as tuning requires
- `.planning/phases/02.2-finite-world/02.2-SURVEY.md` (new: renders, statistics, gate numbers, measurements)
- `.planning/PROJECT.md` (new DEC entries: DEC-01 superseded by the finite world; DEC-02's seam warning answered by KTD10-KTD12; DEC-P21 rules carried to the world path)
- `.planning/ROADMAP.md` (Phase 02.2 entry with success criteria; game integration as the following phase)
- DEC-04's build top restated against the new seafloor depths in `.planning/PROJECT.md`

**Approach:**
1. Run the world report on the review seed and 9 random seeds at the default width.
2. Tune plate speeds, continent area, feature spacing and the border band toward R7 and R16. Record each change.
   - Carried from U7: submerged land 2.6-10.4 % on survey seeds 5, 8, 13, 21, 34, 55 (worst 21); playable land 12-44 % across ten seeds (21 and 55 near 12 %, review seed 44 %); seed 13 travel 0.77 domain widths; world time 245-286 s at the default width, over the 240 s budget (KTD9 revision accepts a slight overrun).
   - Carried from U8: flooded flexural moats beside collision ranges read as pale crescents (stiff plates, te_old_m 40 km; a weak plate removes them) — tune te_old_m / flow_length_m, or decide whether world-path foreland moats fill with sediment; few mountain belts because the history leaves far more subduction than collision (seed 1: 2.14M km² vs 209k km²); a uniform ~100 km shelf-and-slope halo on every coast; arc volcanoes drown by age like hotspots.
   - Carried from U9: the fold-zoning check on regions fails (|fold relief| 99th percentile 0.028 against 0.02, all in one region) because the coarse belt position reaches only 0.67-0.82 at a belt front; the test stays in place as the tuning target (user-approved 2026-11-25). Ocean-only regions are 22 % at 196,608 against the 30-50 % expected, because of the shelf halo and arc volcanoes. The 400 m detail looks barely sharper than the broad pass, and range outlines show the stair-steps of the coarse grid.
3. Render hillshade and ocean depth for the survey.
4. Write the records.

**Test expectation:** none — tuning and records. Behaviour is covered by U4-U12, and the full suite must stay green at the tuned defaults.

**Verification:** Most survey seeds meet R7 and R16, the records are committed, and the viewer opens on the review seed for the user's flyover.

---

## Verification Contract

| Gate | Command | Proves |
|---|---|---|
| Rust tests | `cargo test --release --workspace --locked` | U1-U12 scenarios, per-tile regression suite unchanged |
| Lints and determinism bans | `cargo clippy --workspace --all-targets --locked -- -D warnings` | no banned float or hash APIs |
| Format | `cargo fmt --all -- --check` | formatting |
| ENG-08 locally | `cargo build --release --locked -p tethys-cli`, then `bash .github/scripts/eng08-fixed-set.sh target/release/tethys <out> <manifest>` | per-tile set (54 files) and world set at their pinned counts |
| Java and JNI (per-tile unchanged) | `./tethys-mod/gradlew -p tethys-mod test` | the mod's per-tile tests and `world.pin` still pass, so per-tile bytes did not drift (KTD1) |
| Build-order determinism | `tethys check-determinism` in world mode (U12) | R2, AE1 |
| World report | `tethys report --world` on the survey seeds | R7, R8, R12, R15, R16 numbers recorded in the survey file |
| Visual proxy | viewer on the review seed and random seeds at the default width | R6, R9, R12, R14, R17, R18 before the user's flyover |

Human gate before merge: the user flies over the review seed and several random seeds in the viewer (Success Criteria).

---

## Definition of Done

- Every Implementation Unit's verification holds.
- The U4 gate passed and its numbers are in the survey file.
- The full Verification Contract passes at the tuned defaults. That includes the per-tile Phase 02.1 suite, unchanged.
- No unit loosened an existing test bar. Any restated test names its reason.
- Code versions are bumped for every stage whose output bytes changed.
- No abandoned-attempt code, debug output or temporary instrumentation remains in the diff.
- No cache or generated world files are committed, and scratch worlds are cleaned up.
- The other session's uncommitted files (`tethys-mod/build.gradle`, `.planning/spikes/MANIFEST.md`, `tethys-mod/src/dh/`, `renders/`, `.planning/research/`) are untouched.

---

## Deferred / Open Questions

These entries are review items left for the author. They do not block implementation.

### From the code review (2026-11-25)

Verdict: ready with fixes. The three confirmed findings were fixed: the viewer restyle generation, the failed-tile retry loop, and the `--only` grid check. Remaining items, none blocking:

- **Tests:**
  - handler tests for `serve`'s `/world` routes;
  - a test for a region build that fails under several workers;
  - a test for `parse_regions`.
- **Concurrent builds on one cache:** `sweep_tmp` removes every `.tmp-` file, so a CLI build alongside the viewer on the same seed can fail a region until restart. An advisory lock on the world root would fix it.
- **Viewer session:** a panic outside `catch_unwind` (`WorldRegions::new`, `WorldFiles::from_world`) ends the session with no event; the UI should handle the closed channel.
- **Write durability:** `write_atomic` does not fsync before rename, and a region file present at its key counts as cached.
- **Low-disk check:** a `free_bytes()` error silently turns the check off.
- **Name trap:** `rules::{distance,feature}_transform` (box) and `torus::{distance,feature}_transform` (wrapped) share names. Rename the torus pair `wrapped_*`.
- **World key:** the broad pass relies on `BROAD_CODE_VERSION` being bumped whenever shared crust, uplift or relief code changes its output. Nothing enforces that.

### From the simplify pass (2026-11-25)

Each of these keeps output bytes identical, but needs its own change and benchmark, so none were applied in the clean-up. Creation runs 260-320 s against a 240 s budget.

- **Reuse history composites.** `plates.rs` `gather` and `history.rs` `world_step` allocate about 15 n² buffers every step, and the composite is reallocated about 2,300 times. Reusing them or ping-ponging two composites would cut time and the ~6 GB peak.
- **Faster candidate sweep.** `plates.rs` `world_candidates` tests `cols.contains` against every row image for each cell. An active-list sweep along the row, kept in the original order, would avoid that.
- **Shared sampling in region building.** `region.rs` `core` samples about 14 fields with B-spline taps and weights recomputed for each. The taps are separable, so they can be computed once per row and column.
- **Smaller per-step buffers.** `history.rs` `crust_root` and the `Ahead` buffers could use u16 indices. `par::map_ranges` concatenates per-thread vectors, which doubles the peak for `world_candidates`.
- **Structure work:**
  - split the world-tectonics diagnostic and its PNG helpers out of `tethys-cli/src/main.rs`;
  - move `feature_transform_periodic` from `rules.rs` into `torus.rs` to end the two-way import;
  - optionally replace the bare `wrapped: bool` with a topology enum;
  - share an `X,Z` pair parser between `parse_index`, `parse_focus` and `parse_k`;
  - flatten the repeated `--workers` / `--only` / `--min-free-gb` clap flags.

### From the user's U13 flyover (2026-11-25)

The user reviewed U13 in the viewer (review seed and seed 1): "seed 1 actually looks really good", the shapes look decent, and "for now this looks solid". Remaining items, all user-directed:

- **Too few mountain ranges.** This is the next Phase 02.2 unit (U14, investigation first). Find a real process that builds more ranges than plate collision alone, for example:
  - uplifted blocks that erosion then cuts down;
  - old orogens that survive as eroded relict ranges, like the Appalachians;
  - terrane accretion along subduction margins;
  - rift shoulders and escarpments;
  - transpression along strike-slip boundaries;
  - intraplate uplift far from plate edges.
  
  Measure it by range count and length per continent against the survey. Keep the tectonics gate bars.

  **U14 is planned as GSD plans** (research and the user's process pick in `.planning/phases/02.2-finite-world/02.2-RESEARCH.md` and `02.2-CONTEXT.md`), one plan per iteration, each ending in the user's flyover before the next starts:
  - `.planning/phases/02.2-finite-world/02.2-01-PLAN.md`: iteration 0, range metric, land hypsometry and upland by last setting in the world report; baselines (no behaviour change).
  - `.planning/phases/02.2-finite-world/02.2-02-PLAN.md`: iteration 1, relict orogens seeded at t0 (world tectonics 6, broad 5, region 4).
  - `.planning/phases/02.2-finite-world/02.2-03-PLAN.md`: iteration 2, passive-margin rift shoulders in the broad crust (broad 6, region 5).
  - `.planning/phases/02.2-finite-world/02.2-04-PLAN.md`: iteration 3, world-only upper-plate regime tuning.

  Uplifted blocks are held (design note in 02.2-RESEARCH.md); the high-tail height retune is decided after the flyovers.
- **Land bridges** between mid-sized continents are fine occasionally, but need a look later. The 4-connected census also merges bridged pieces, so continent sizes should be measured split at narrow necks.
- **Blocky range and coast outlines** (stair steps on the 4.8 km grid) are deferred: "good enough for now in the viewer".
- **Outline gate:** the roundness limit (compactness 0.5) now applies only to continents of 500,000 km² and up (`GATE_COMPACTNESS_MAX_KM2`). Smaller continents may be rounder, and they still count toward the 0.35 median. The user approved this after seed 1's two continents of about 210,000 km² scored 0.565 and 0.52.

### From 2026-11-24 review

- **Continent count in the width decision says 3 to 6, R7 says 3 to 7** — Product Contract - Key Decisions (world width) versus Requirements R7 (P3, coherence, confidence 75)

  A reader comparing the width rationale with R7 gets two counts for the same expected number of continents. R7 is what U13 tunes toward.

  Change: make the width Key Decision's rationale say about 3 to 7 continents, matching R7. Leave its session-settled annotation untouched.

- **Should the sharpness step at the edge of a built region be accepted?** — KTD11 (swap tolerance) / AE2 / U11 (P2, design-lens, confidence 75)

  The viewer shows hillshade. A 400 m region beside an unbuilt 800 m neighbour will show a visible change in sharpness that height tolerances cannot remove, so AE2's "no seam between broad pass and regional detail at any zoom" can only hold once both neighbours are built.

  The implementation side is settled:
  - finished regions crossfade in over about 300 ms;
  - U9 and U12 add a hillshade check on 8 km windows.

  Whether the resolution boundary at a built region's edge is acceptable while its neighbour is still building is a product call.
