---
title: Terrain Quality - Proportions and Range Age - Plan
type: feat
date: 2026-11-22
topic: terrain-quality-proportions-and-range-age
artifact_contract: ce-unified-plan/v1
product_contract_source: ce-brainstorm
execution: code
---

# Terrain Quality - Proportions and Range Age - Plan

## Goal Capsule

- **Objective:** A player walking a Tethys world finds land with room to breathe (broad crests, wide features, continents that take real walking) and can tell a young mountain belt from an old one on sight, so the Phase 2 in-game review (DEC-P2-04) passes on re-walk. This is the Phase 02.1 area "proportions and range age"; plateaus, swells, coasts and islands are not active scope.
- **Means:** re-proportion the world at constant simulation cost (KTD1), add upper-plate shortening at convergent margins whose fold-thrust ridges enter height (KTD3, KTD4), and age range form in the relief stage (KTD5).
- **Product authority:** the user, through the in-game re-walk and seed survey in Success Criteria. Product Contract R-IDs win on behavior; KTDs win on mechanism.
- **Execution profile:** one pull request, units in dependency order U1 to U8. Rust engine, render, viewer and CLI changes plus small JNI and Java test updates.
- **Stop conditions:** stop and report if six-target determinism (ENG-08) cannot hold, if keeping 400 m cells proves impossible without breaking the map-file format, or if shortening cannot produce ridge sets on any of the survey seeds at the default parameters.
- **Who finishes:** `ce-work` implements and verifies the automated contract; the user's in-game re-walk after the PR is the final acceptance and is not automatable.
- **Open blockers:** none.

---

## Product Contract

Product Contract preservation: changed: R6, AE1 — after planning research found that both ranges walked on the review seed are subduction arcs (71,702 arc cells above 2 km against 12 collision cells), the user directed that parallel ridges come from upper-plate shortening at any convergent margin rather than from collisions only. R12 added for that process. All other R-IDs unchanged.

### Summary

Re-proportion the world to roughly 25 m per block horizontally, with continents about twice as wide in blocks and young peaks still near y 700. Convergent margins compute upper-plate shortening separately from volcanism, so strongly compressed segments, collisions and subduction margins alike, build several parallel fold-thrust ridges in game. Old belts read lower, broader and gentler, with only faint folding, and the fold layout stays available for Phase 3 erosion.

### Problem Frame

The Phase 2 in-game review on seed 2444543505858278042 called the terrain "a resounding failure" despite a sound Rust-to-Java path (DEC-P2-04). The user's diagnosis after walking it: the land is too compact, so everything is too vertical and nothing has room. Crests are narrow, and old ranges blend directly into young ones.

The code explains the feel. One block is 50 m across but 7 m up, so slopes read about 7x steeper than the simulated relief. In-game height comes only from thickened crust, which gives one smooth highland per belt; the fold-thrust trains the uplift stage builds never reach height (D-12), and they exist only on collision cells while the ranges the user walked are subduction arcs. Age changes only crust thickness, so an old range is a shorter copy of a young one with the same width and roughness.

Phase 3 tunes erosion on this tectonic base. Tuning it on a base whose proportions and range forms are already wrong would bake the failure in, which is why this phase sits between Phase 2 and Phase 3.

### Key Decisions

- **Phase 02.1 owns proportions and range age only.** Plateaus, swells, coast variety and islands are noted for a possible Phase 02.2. (session-settled: user-directed — chosen over also taking plateaus and swells and coasts and islands into 02.1: keep the phase to what decides the re-walk.) Governs R1-R12.
- **Wider, same height.** Features and continents get about 2x wider in blocks while young peaks stay near y 700; vertical exaggeration drops from about 7x to about 3.5x. (session-settled: user-directed — chosen over wider-and-lower, same-width-lower, and much-wider at 12-15 m/block: fixes "too compact" and keeps the drama.) This resolves DEC-P12-04 toward smaller metres per block, not the 80 m option it was weighing. Governs R1, R2, R3.
- **Deformation and volcanism are separate processes.** Convergence drives upper-plate shortening and crustal thickening whose strength varies along each margin; subduction drives magmatism and the volcanic arc; both feed one height field. (session-settled: user-directed — chosen over adding a second parallel range to every arc and over collision-only ridges: generate the geological processes and let ranges, thrust belts and plateaus emerge from their interaction.) Governs R6, R12.
- **Young ridge sets are tectonic; the old ridge-and-valley look is erosional.** Young belts show fold-thrust ridges directly, as in the Zagros or the Subandean ranges; old belts are lowered and softened with faint folding, and Phase 3 differential erosion of hard and soft layers carves the Appalachian-style pattern. (session-settled: user-approved — chosen over faking old ridge-and-valley in 02.1: the user asked to follow the real tectonic process and accepted this split.) Governs R6, R7, R8, R9.
- **Fold trains enter height, reversing D-12.** Fold-thrust structure becomes part of the terrain the game builds instead of living only in the uplift-rate layer and erosion preview. (session-settled: user-approved — chosen over keeping uplift out of height: the structure already exists in the uplift stage.) Governs R6, R10.
- **Continents keep their extent in kilometres.** Because continent size is fixed in blocks today, halving metres per block alone would shrink each continent in kilometres; doubling it in blocks keeps the landmass and its number of ranges. (session-settled: user-approved — chosen over leaving continent size in blocks unchanged: the user asked for a larger landmass.) Governs R3.
- **Sign-off is a re-walk plus a small survey.** (session-settled: user-directed — chosen over re-walking one seed and over adding `tethys report` gates: a direct before-and-after without tuning to one world.) Governs Success Criteria.

### Requirements

**Proportions and scale**

- R1. The default horizontal scale is about 25 m per block, tuned within roughly 20-30 m by the seed survey; it stays a world setting.
- R2. The vertical mapping keeps the tallest young peaks near y 700 and below the build top (y 1023) on every surveyed seed.
- R3. Continent extent in kilometres stays roughly what it is at 50 m per block, so continents are about twice as wide in blocks.
- R4. Slopes show no visible facets, stair-steps or straight interpolation lines when walked at the new proportions.
- R5. Young range crests are broad enough to read as mountain tops with room on them, not knife-edge ridgelines one or two blocks wide.

**Young ranges**

- R6. Where upper-plate shortening is strong, a young convergent belt shows several distinct parallel ridges separated by valleys in the terrain the game builds; this holds for collisions and strongly compressed subduction margins alike, while weakly compressed arc segments may stay a single narrower volcanic belt.
- R7. Ridges within a young belt stay distinguishable at the chosen horizontal scale; the cell resolution and ridge spacing are not allowed to blur them back into one hump.
- R12. Shortening strength varies along each convergent margin with its convergence history and coupling, so a continent's margins mix strongly deformed, Andean-style segments with narrow volcanic segments and transitions between them.

**Old ranges**

- R8. Range form changes with age, not only height: older belts, arcs and collisions alike, are lower, broader and gentler-sloped, with fold ridges reduced to faint traces.
- R9. A young belt and an old belt on the same continent are distinguishable on sight in game, without reading coordinates or layers.
- R10. The fold layout (ridge trend and spacing) remains an engine output Phase 3 can read, for old and young belts alike.

**Consistency**

- R11. The viewer shows the same heights and proportions the game builds, so the viewer half of the survey judges what the player will walk.

### Acceptance Examples

- AE1. **Covers R5, R6, R7, R12.** **Given** a new world on seed 2444543505858278042, **when** the user walks across a strongly compressed young margin segment that the survey locates (the young arc formerly near block 10888, 11328 if it is strongly compressed, otherwise the nearest such segment), **then** they cross several ridges with valleys between them and the crests have room to stand on.
- AE2. **Covers R8, R9.** **Given** the same world, **when** the user walks from the young range to the old range (formerly near block 13376, 10608, about 433 Myr), **then** the old range is visibly lower, broader and smoother, and the transition does not read as one range fading into another.
- AE3. **Covers R8, R10.** **Given** an old belt, **when** it is walked or viewed, **then** folding shows only as faint low undulations, and the fold layout layer for that belt is still present for Phase 3.
- AE4. **Covers R1, R3.** **Given** any surveyed seed, **when** a continent is generated, **then** it spans about twice the blocks it did at 50 m per block and carries a comparable number of ranges.
- AE5. **Covers R12.** **Given** a continent with a long subduction margin, **when** it is viewed, **then** some segments carry a broad multi-ridge belt with a thrust front inland of the volcanic arc and others carry only the narrow volcanic belt.

Block coordinates in AE1 and AE2 move with the new scale; the survey locates the same ranges, not the same block numbers.

### Success Criteria

- The user re-walks seed 2444543505858278042 at the same young and old ranges and also reviews 3-5 other seeds in the viewer, then in game.
- Pass means all four hold on those seeds: the scale is accepted, crests are no longer narrow, a young strongly compressed belt crossed on foot shows several ridges, and old and young ranges are clearly different.
- Coasts and crests read less steep than in Phase 2 as a side effect of R1-R3; full coast variety is not judged here.

### Scope Boundaries

- Deferred to a possible Phase 02.2: plateaus, swells, coast types (beaches, low cliffs, high cliffs, Baja to the Pacific Northwest), islands and archipelagos. Plateaus may emerge where shortening thickens a broad region, but they are not tuned or judged here.
- Phase 3: all erosion, including the old ridge-and-valley look carved from hard and soft layers, and replacing the erosion preview.
- Phase 4: surface and biomes, judged poor in Phase 2 and deferred there by the user.
- Phase 5: sub-cell rock detail and river and coast refinement; this phase adds only what R4 needs.
- Phase 6: the blocky 3D view and a block-zoom map view (DEC-06 block zoom); this phase meets R11 through shared heights and a block-sampled cross-section.
- Lowlands: judged fine by the user; not reworked here.
- Build height above y 1023 stays post-POC.
- Human check 3 (dedicated server plus client join) runs after this phase passes, not inside it.

**Considered and not built**

- Chunk-time evaluation of fold ridges at block resolution: sharper ridges, but the viewer would no longer show what the game builds (R11) and Phase 3 could not erode them; revisit if the re-walk finds ridges too rounded.
- Smaller simulation cells (200 m) at constant km: about 4x memory and per-cell time (16k continent toward 3.7 GB) for detail that 400 m cells already resolve at 5 km ridge spacing; revisit if ridges blur at the survey.
- A column-hash leg in CI: chunk-time output stays a pure function of the hashed `relief/height`, so ENG-08 still covers it; revisit if chunk-time detail is added later.

<!-- ce-section: work-relationships -->
### How This Work Fits Together

This plan covers proportions and range age. The breakdown below is the current understanding, not a committed roadmap.

- Plateaus and swells (possible Phase 02.2): depends on the proportions from R1-R3 and the shortening field from R12; still to decide whether it stays pre-POC, since PROJECT.md lists plateaus as post-POC.
- Coasts and islands (possible Phase 02.2, partly Phase 4 today): shares the proportions from R1-R3; still to decide how it splits with Phase 4 coasts and DEC-A16 open-ocean islands.
- Phase 3 erosion: depends on the fold layout from R10 and on knowing which uplift is already in height (KTD4); enables the old ridge-and-valley look.
- Human check 3: can proceed independently of terrain work, but the user chose to run it after this phase passes.

### Dependencies / Assumptions

- Changing metres per block, any stage code version, or the engine version makes existing saved Tethys worlds refuse to load (the world pin refuses a mismatch). Acceptable pre-release; the re-walk uses a fresh world.
- At a new metres-per-block value the result is a different continent, not the same one rescaled, so the re-walk compares the same seed's ranges, not identical terrain.
- Vertical stays at about 7 m per block, leaving about 3.5x exaggeration; accepted to keep peaks near y 700.
- The determinism rule still holds: six-target stage hashes match (ENG-08).

### Sources

- `.planning/PROJECT.md` DEC-P2-04 (in-game review, user verbatim), DEC-P12-04 (50 m/block, Assumed), DEC-P2-01 (memory figures, world pin).
- `.planning/phases/02-native-bridge-and-first-chunks/02-VERIFICATION.md` gap 1.
- `.planning/phases/01.2-tectonic-continent-base/01.2-CONTEXT.md:44` (D-12 rationale: avoid counting mountains twice in Phase 3).
- `.planning/phases/01.2-tectonic-continent-base/01.2-SURVEY.md:70-82` (survey loop), `:320-324` (continent size fixed in blocks).
- `docs/vision/2026-11-17-tethys-vision-v0.1.md:25`, `:1018`, `:1030` (ancient Appalachians versus towering Andes; Northern Andes as multiple cordilleras with intermontane valleys).
- `docs/research/2026-11-18-tectonic-base-findings.md` (arc crust thickness, findings section 2, cited by `tethys-engine/src/stages/tectonics/rules.rs:60-73`).

---

## Planning Contract

### Key Technical Decisions

- KTD1. **Keep 400 m simulation cells; blocks per cell becomes a world parameter.** `world.blocks_per_cell` (default 16) replaces the `BLOCKS_PER_CELL` constant, and `metres_per_cell = metres_per_block * blocks_per_cell`. At 25 m/block that is 400 m, so generation time and memory match today's figures; tuning within 20-30 m moves cells between 320 and 480 m instead of changing cost. Continent size bounds in blocks double (default 8192-32768, hard cap 32768, `spacing_blocks` 40960) so km extent holds; at 16 blocks per cell 32768 blocks is 2048 cells, inside the map-file limit of 4096. Instantiates the "Continents keep their extent in kilometres" and "Wider, same height" decisions; governs R1, R3. (session-settled: user-approved — chosen over smaller 200 m cells at about 4x memory: same cost, and 5 km ridge spacing is already 12 cells.)
- KTD2. **Smooth, non-overshooting interpolation in the column function.** `column_at` replaces bilinear sampling with a separable monotone cubic Hermite interpolant (slopes limited so values stay within neighbouring cell heights). It removes the 16-block straight facets without the overshoot that rejected bicubic or the peak-shaving that rejected B-spline upsampling (02-CONTEXT D-07). The render cross-section uses the same function. Governs R4, R11.
- KTD3. **Upper-plate shortening is computed in the tectonic history, separately from the volcanic arc.** Each active subduction margin carries a coupling value in 0..1 that varies smoothly along strike: low-frequency 2D noise keyed by seed, k and the overriding plate, sampled at each trench-front site's position in the overriding plate's body frame, so a margin segment keeps its coupling across history steps even though trench masks are rebuilt every step. Shortening accumulates on upper-plate continental cells in a retro-arc band inland of the arc, at a rate set by closing rate times coupling; it raises `strain` and thickens crust there, and those cells take a new orogeny type 6, retro-arc fold-thrust belt, with `fold_dir` set to the trench strike. Cells already holding an older orogeny of another type keep their type, age and thickness, so shortening never makes an old belt young. The volcanic arc (type 2) keeps its own magmatic thickening and stays narrow. Collisions and terranes keep their existing shortening. Governs R6, R12; instantiates the "Deformation and volcanism are separate processes" decision (session-settled: user-directed — chosen over a second parallel range on every arc and over collision-only ridges: process first, geography emerges).
- KTD4. **Fold relief enters height as a zero-mean term; D-12 and criterion 5 are restated.** The uplift stage writes a new layer `uplift/fold_relief`, the fold-train ridge field centred on zero and scaled by the belt envelope, for every orogen setting including type 6. This is the stored fold layout for Phase 3 (R10). The relief stage adds `fold_amp(age) * fold_relief` on land, so ridges and valleys form without adding a second range height on top of the isostatic elevation. D-12 becomes: the uplift rate stays out of height, but the fold structure is in height, and Phase 3 must apply only the rate. Criterion 5 becomes: with zero noise, zero fold amplitude and zero age smoothing, height equals crust elevation bit for bit. The erosion preview keeps reading height plus rate and counts folds twice until Phase 3 replaces it; the preview is not in game. Governs R6, R7, R10; instantiates the "Fold trains enter height" decision (session-settled: user-approved — chosen over keeping uplift out of height: the structure already exists).
- KTD5. **Range age shapes form in the relief stage.** The relief stage reads `orogeny_type` and `orogeny_age` and applies three age curves on orogenic cells (types 1, 2, 5, 6): lateral smoothing of the elevation excess above the regional base, with a kernel width that grows with age, computed as a normalised convolution that draws only from cells of the same belt (same event) and writes to that belt and to adjacent non-orogenic land, so an old belt spreads and tapers past its code edge without borrowing a neighbouring belt's height; fold amplitude that decays with age to a faint residual; and noise amplitude that decays with age. Young belts are untouched by smoothing. Placing this in relief keeps the tectonics, crust and uplift caches valid while tuning. Governs R8, R9.
- KTD6. **Viewer parity through shared heights and a block-sampled cross-section.** The map raster already shows `relief/height` per cell, which is now the full in-game height apart from interpolation. The cross-section samples the column function per block, so the profile shows exactly what chunks build, and vertical exaggeration reads blocks per cell from the continent spec. Governs R11.
- KTD7. **Peak height is held by tuning, not by clamping.** The zero-mean fold term adds about half the fold amplitude to crests; defaults are tuned so the survey seeds' tallest young peaks sit near y 700 at 7 m per block, and a report statistic records the tallest peak per seed. No hard clamp, since clamps would flatten crests into plateaus. Governs R2.

### High-Level Technical Design

The data flow after this phase. Shaded boxes are new or changed.

```mermaid
flowchart TB
  H[tectonics history: plates, events, ages] --> SUB[subduction margins: coupling along strike]
  SUB -->|magmatic thickening| ARC[arc cells type 2]
  SUB -->|closing rate x coupling| SH[retro-arc shortening: strain + thickening, type 6]
  H --> COL[collision and terrane shortening types 1 and 5]
  ARC --> TH[thickness]
  SH --> TH
  COL --> TH
  TH --> CR[crust: isostatic elevation]
  SH --> UP[uplift: fold trains for types 1, 5, 6]
  COL --> UP
  UP --> FR[uplift/fold_relief: zero-mean, stored layout for Phase 3]
  UP --> RATE[uplift/uplift_rate: stays out of height]
  CR --> RE[relief: age smoothing + fold_amp age x fold_relief + age-scaled noise]
  FR --> RE
  RE --> HT[relief/height]
  HT --> CO[column_at: monotone cubic, blocks_per_cell from spec]
  CO --> GAME[chunks in game]
  CO --> XS[viewer cross-section]
  HT --> MAP[viewer map raster]
  style SUB fill:#ffe9b3
  style SH fill:#ffe9b3
  style FR fill:#ffe9b3
  style RE fill:#ffe9b3
  style CO fill:#ffe9b3
```

Directional shape of the relief composition (not implementation):

```text
excess      = elevation - base_elevation               # base: regional non-orogenic level
excess_aged = smooth_within_belt(excess, width = w(age))  # w(0) = 0, grows with age; sources: same belt only (KTD5)
height      = base_elevation + excess_aged
            + fold_amp(age) * fold_relief               # zero-mean ridges (KTD4)
            + noise_amp(age) * taper * fbm              # existing noise, age-scaled
            then the existing sea-level guard
```

Age curves for orogenic cells, as defaults to tune in the survey:

| Age | Smoothing width | Fold amplitude | Noise amplitude |
|---|---|---|---|
| 0 Myr (active) | 0 | full | full |
| ~100 Myr | a few km | about half | reduced |
| 400+ Myr | 15-25 km | faint residual | low |

### Implementation Constraints

- Determinism: `libm` for transcendentals, no `HashMap`/`HashSet`, no wall-clock in `tethys-engine` (clippy bans). Every new random value derives from seed, k and position hashes, never visit order.
- Bump `code_version` for each stage whose output bytes change (tectonics, crust, uplift, relief, preview). The world pin then refuses old worlds, which is intended.
- New parameters follow the stage-params pattern: field with default, range check in `validate()`, cross-checks in `check_spec`. The viewer's parameter form picks them up automatically.
- Tests that build continents pin their own scale, following `tethys-engine/tests/tectonics.rs`, which pins `metres_per_block` and sizes explicitly. A test that pins `metres_per_block: 50` also pins `blocks_per_cell: 8`, so it keeps testing 400 m cells rather than silently moving to 800 m cells.

### Sequencing

U1 (scale plumbing) lands first, because every later test builds continents at the new sizes. U2 (interpolation) depends only on U1. U3 (shortening) precedes U4 (fold relief layer), which precedes U5 (relief composition). U6 (viewer parity) needs U1 and U2. U7 (report, criterion 5, measurement) needs U5. U8 (survey and project records) comes last.

### Sources & Research

- Scale and grid: `tethys-engine/src/continent.rs:14,43-74,96`, `tethys-engine/src/params.rs:40-133`, `tethys-engine/src/mapfile.rs:25`, edge checks `tethys-engine/src/stages/tectonics.rs:497-512` and `tethys-engine/src/stages/crust.rs:333-348`, zone widths tuned in km `tethys-engine/src/stages/tectonics.rs:214-219`.
- Column and render: `tethys-engine/src/column.rs:10-17,120-138,159-200,236-298`, `tethys-render/src/profile.rs:6-79`, `tethys-render/src/cell.rs:5,120-121`, `tethys-viewer/src/app.rs:244,442`.
- Fold trains: `tethys-engine/src/stages/uplift/structure.rs:21-136` (pure function of metres, `pub(super)`), `tethys-engine/src/stages/uplift.rs:58-263,409-536`.
- Arcs and relaxation: `tethys-engine/src/stages/tectonics/rules.rs:35,60-73,908-990,1177-1195`, `tethys-engine/src/stages/tectonics/history.rs:444,586`, `fold_dir` from `Local.fold` `tethys-engine/src/stages/tectonics/plates.rs:54-56`.
- Relief: `tethys-engine/src/stages/relief.rs:30-172`.
- Report and criterion 5: `tethys-engine/src/report.rs:39-49,557-604`.
- Determinism: `.github/scripts/eng08-fixed-set.sh:7-47`, `.github/workflows/ci.yml:21-109`; no golden hashes are committed, CI compares targets with each other.

---

## Implementation Units

### U1. Scale: blocks per cell as a world parameter and doubled size bounds

**Goal:** Default worlds run at 25 m per block with 400 m cells and continents of 8192-32768 blocks.

**Requirements:** R1, R3; KTD1.

**Dependencies:** none.

**Files:**
- `tethys-engine/src/params.rs`
- `tethys-engine/src/continent.rs`
- `tethys-engine/src/column.rs`
- `tethys-engine/src/stages/tectonics.rs` (check_spec only, if bounds need restating)
- `tethys-render/src/profile.rs`, `tethys-render/src/cell.rs`
- `tethys-jni/src/engine.rs` (tests)
- `tethys-mod/src/test/java/dev/tethys/TethysWorldTest.java` and any other Java test with a 4096-block `SMALL_WORLD` fixture or an 8-blocks-per-cell assumption
- `.github/scripts/eng08-fixed-set.sh`
- Tests: `tethys-engine/tests/column.rs`, `tethys-engine/tests/uplift_relief.rs`, `tethys-engine/tests/preview.rs`, `tethys-cli/tests/render.rs`, `tethys-cli/tests/serve.rs`, `tethys-render/tests/cell.rs`, `tethys-engine/tests/continent.rs`

**Approach:**
1. Add `blocks_per_cell` to `WorldParams` (default 16, valid powers of two 4..32) and change `metres_per_block` default to 25; raise `size_min_blocks`/`size_max_blocks` defaults to 8192/32768, the hard cap to 32768 and `spacing_blocks` to 40960. `validate()` replaces its literal multiple-of-8 size check with a multiple-of-`blocks_per_cell` check, so a size can never be a fractional number of cells.
2. Replace every use of the `BLOCKS_PER_CELL` constant with the spec's value; `continent_spec` steps sizes by `blocks_per_cell` and derives `width_cells` and `metres_per_cell` from it. The continent JSON already emits `blocks_per_cell`.
3. `ContinentColumns` keeps `blocks_per_cell` from the spec for `column_at` and `find_spawn`.
4. Update the ENG-08 fixed set to sizes valid at the new defaults (for example 8192 and 16384) while keeping its file count.
5. Tests that build small continents pin their scale per the Implementation Constraints (50 m/block pins also pin 8 blocks per cell). The 4096-block `SMALL_WORLD` fixtures in `tethys-jni/src/engine.rs` and the Java tests either move to 8192 blocks at the new defaults or pin 50 m and 8 blocks per cell; at 25 m/block a 4096-block continent is 102 km and fails the tectonics edge-band check.

**Patterns to follow:** stage-params validation in `tethys-engine/src/params.rs`; pinned overrides in `tethys-engine/tests/tectonics.rs`.

**Test scenarios:**
- Covers AE4. Default params give `metres_per_cell` 400 and a continent width in blocks of at least 8192 for seeds 1-3.
- Overriding `world.metres_per_block=50, world.blocks_per_cell=8` with the old size bounds reproduces the previous continent spec (same width in cells, origin and metres per cell).
- `blocks_per_cell` outside the allowed set is rejected with an error naming `world.blocks_per_cell`.
- At 16 blocks per cell, a size bound that is a multiple of 8 but not of 16 (for example 8200) is rejected with an error naming `blocks_per_cell`.
- A 32768-block continent at 16 blocks per cell gives 2048 cells per side and passes map-file limits.
- At 16 blocks per cell, `column_at` for a block equals the shared interpolant evaluated at that block's fractional cell coordinate `(dx + 0.5) / 16 - 0.5` (with an even blocks-per-cell no block sits exactly on a cell centre).
- Spawn search finds land on seed 1 at default params.

**Verification:** the workspace test suite passes at the new defaults; the ENG-08 script runs locally and writes its expected file count.

### U2. Smooth column interpolation

**Goal:** Chunk columns follow a smooth, non-overshooting surface between cell centres.

**Requirements:** R4; KTD2.

**Dependencies:** U1.

**Files:**
- `tethys-engine/src/column.rs`
- `tethys-render/src/profile.rs` (switch to the shared interpolant)
- Tests: `tethys-engine/tests/column.rs`

**Approach:**
1. Add a separable monotone cubic Hermite sampler beside `bilinear`, with slopes limited (Fritsch-Carlson style) so each 1D pass stays within its two neighbouring values; clamp at domain edges as today.
2. `column_at` uses it; `bilinear` stays only if another caller needs it.
3. Restate `columns_are_continuous_across_chunk_borders`: its bound derives from bilinear and becomes a bound from the cubic's maximum slope, plus a check that per-block slope changes smoothly.

**Execution note:** write the no-overshoot and cell-centre tests first; they pin the interpolant's contract before tuning.

**Patterns to follow:** existing `bilinear` (f64, clamped neighbours) in `tethys-engine/src/column.rs`.

**Test scenarios:**
- At every cell centre the sampled height equals the cell value exactly.
- Between any two adjacent cells on a monotone run, sampled heights stay within the two cell values (no overshoot) on a synthetic grid with a sharp step.
- On a synthetic single-cell peak, the sampled maximum equals the peak value (no shaving) and is at the cell centre.
- Along a straight synthetic slope, the per-block slope is continuous across cell boundaries (no kink at the boundary larger than a small tolerance), where bilinear on the same grid would show kinks.
- Chunk-border continuity on the seed-1 fixture holds with the restated bound.

**Verification:** column tests pass; a cross-section render of a young belt shows no straight facets.

### U3. Upper-plate shortening at subduction margins

**Goal:** Subduction margins build retro-arc fold-thrust belts whose strength varies along strike.

**Requirements:** R6, R12; KTD3.

**Dependencies:** U1.

**Files:**
- `tethys-engine/src/stages/tectonics/rules.rs` (subduction-with-arcs rule and a new shortening step)
- `tethys-engine/src/stages/tectonics/history.rs` (wire the step into the time loop)
- `tethys-engine/src/stages/tectonics.rs` (params, `orogeny_type` valid range to 6, layer meaning text, `code_version`)
- `tethys-engine/src/stages/crust.rs` (only if it switches on `orogeny_type`)
- Tests: `tethys-engine/tests/tectonics.rs`

**Approach:**
1. Compute coupling as KTD3 states: low-frequency 2D noise (wavelength `coupling_wavelength_m`, keyed by seed, k and the overriding plate id) sampled at each trench-front site's position in the overriding plate's body frame (the frame `axial_to_body` and `comp.local` already use), mapped to 0..1 by `coupling_mean` and `coupling_contrast`. Retro-arc cells take the coupling of their nearest front site.
2. Each history step, on upper-plate continental cells within a retro-arc band behind the arc front (band width and its inner offset as params, in metres), add shortening at closing rate times coupling: raise `strain`, thicken crust consistently with the collision rule, stamp `orogeny_type` 6 with the event's id and age bookkeeping, and set `fold_dir` to the trench strike. Skip cells that already hold an orogeny of another type with nonzero age (types 1, 5, or an inactive type 2): they are neither thickened nor restamped, because the existing stamp overwrites type, age, event and fold with no check.
3. The volcanic arc keeps its existing magmatic growth toward the arc thickness goal; shortening does not reclassify arc-front cells.
4. Relaxation applies to type 6 cells once inactive, like other orogens.
5. `extend_belt_memory` in `tethys-engine/src/stages/tectonics/history.rs` also extends event memory from type 6 cells, so upsampled thickness spilling past the band edge still carries an event (criterion 5 needs every high cell on a logged belt).
6. New params: `coupling_mean`, `coupling_contrast`, `coupling_wavelength_m`, `retro_arc_offset_m`, `retro_arc_width_m`, `shortening_gain`.

**Patterns to follow:** collision stamping and thickening in `tethys-engine/src/stages/tectonics/rules.rs` around `:371-387`; arc growth around `:908-990`.

**Test scenarios:**
- Covers AE5. On seeds 1-4, at least one subduction margin carries type 6 cells and at least one other margin segment of 100 km or more carries none.
- With `coupling_contrast` 0 and `coupling_mean` 0, no type 6 cells appear and arc output matches the previous rule's thickness pattern within tolerance.
- Type 6 cells lie inland of type 2 cells along transects normal to the trench, never seaward of the arc front.
- Strain and thickness on type 6 cells increase with `shortening_gain`.
- `fold_dir` on type 6 cells is within a few degrees of the nearest trench strike.
- Coupling sampled for the same overriding-plate body-frame position is identical across history steps, while trench masks change.
- Covers AE2. On seed 2444543505858278042, cells of the old range near the old-range target keep their orogeny type and age after the shortening step, and no cell with a nonzero-age type 1, 5 or inactive type 2 orogeny becomes type 6 on seeds 1-4.
- No continental cell within one coarse cell of a type 6 belt is high ground without an event id.
- Visit-order determinism: the 3x3 shuffled-order check still gives byte-identical files.

**Verification:** tectonics tests pass; `tethys serve /cell` on the review seed shows type 6 cells behind at least part of its arc.

### U4. Fold relief layer for all orogen settings

**Goal:** Uplift writes the zero-mean fold structure as a stored layer for collisions, terranes and retro-arc belts.

**Requirements:** R6, R7, R10; KTD4.

**Dependencies:** U3.

**Files:**
- `tethys-engine/src/stages/uplift.rs` (setting mapping, new output layer, `code_version`)
- `tethys-engine/src/stages/uplift/structure.rs` (visibility and a zero-mean helper)
- Tests: `tethys-engine/tests/uplift_relief.rs`

**Approach:**
1. Map orogeny type 6 to the orogen setting so it gets fold trains, erodibility banding and fabric like collisions.
2. Add output `fold_relief` (unitless, -0.5..0.5): the fold-train ridge field minus its mean, times the belt envelope shape normalised to 0..1, with age decay left to relief (KTD5) so the layer carries layout, not age.
3. Keep `uplift_rate` as today; document in the layer meaning that height now carries the fold structure.

**Patterns to follow:** `fold_trains_cross_collision_belts_at_fold_spacing` transect helpers (`transect`, `ridge_maxima`) in `tethys-engine/tests/uplift_relief.rs:111-218`.

**Test scenarios:**
- `fold_relief` on type 6 cells shows at least 3 maxima at a median spacing of 3.5-7.5 km on transects normal to `fold_dir`, mirroring the existing collision test.
- `fold_relief` averages near zero (within 0.05) over each belt.
- `fold_relief` is zero on non-orogenic cells and on arc-front type 2 cells.
- Changing `fold_wavelength_m` moves the `fold_relief` maxima as it moves `uplift_rate` today.
- The layer declares its units and valid range, and the metre-layers test still passes.

**Verification:** uplift tests pass; a render of `uplift/fold_relief` on the review seed shows trains behind the strongly coupled arc segments.

### U5. Relief composition: fold relief and age-shaped form

**Goal:** Height carries young fold ridges and old belts read lower, broader and smoother.

**Requirements:** R2, R5, R6, R7, R8, R9; KTD4, KTD5, KTD7.

**Dependencies:** U4.

**Files:**
- `tethys-engine/src/stages/relief.rs` (inputs, params, composition, `code_version`)
- `tethys-engine/src/stages/preview.rs` (`code_version` only)
- Tests: `tethys-engine/tests/uplift_relief.rs`, `tethys-engine/tests/preview.rs`, `tethys-cli/tests/serve.rs`

**Approach:**
1. Add inputs `tectonics/orogeny_type`, `tectonics/orogeny_age`, `uplift/fold_relief`.
2. Compute a regional base elevation for each orogenic region (a wide low-percentile or heavily smoothed elevation), the excess above it, and an age-dependent lateral smoothing of the excess per KTD5: a separable, deterministic normalised convolution whose source weights include only cells of the same belt (same `event_id`) and whose output goes to that belt's cells and adjacent non-orogenic land, with width from the belt's age curve.
3. Add `fold_amp(age) * fold_relief` and scale the existing noise by `noise_amp(age)`; the sea-level taper and guard apply to the whole composed height, including the smoothed excess, so no term moves a cell across sea level.
4. New params: `fold_amplitude_m`, `fold_age_decay_myr`, `fold_residual_frac`, `smooth_width_old_m`, `smooth_age_scale_myr`, `noise_old_frac`. Defaults per the age-curve table, tuned in U8.
5. Restate the tests that assert the old height composition:
   - `zero_noise_height_is_crust_elevation_bit_for_bit` (`tethys-engine/tests/uplift_relief.rs`): zero noise plus zero fold amplitude plus zero smoothing.
   - `noise_perturbs_detail_but_never_crosses_sea_level`: its `|h - e| <= noise_amplitude` bound becomes a bound including fold amplitude and smoothing.
   - `high_ground_stands_on_thickened_crust` and `criterion5_holds_across_seeds_and_sizes`: rerun at the new defaults and adjust only through U7's criterion-5 restatement.
   - `noise_override_changes_relief_key_but_not_crust_or_uplift` (`tethys-cli/tests/serve.rs`): still holds; confirm the new relief inputs do not change crust or uplift keys.
   - The preview tests in `tethys-engine/tests/preview.rs` that compare against relief.

**Patterns to follow:** existing relief composition and sea-level guard in `tethys-engine/src/stages/relief.rs:139-172`.

**Test scenarios:**
- Covers AE1. On a young type 6 or type 1 belt, height (not uplift) shows at least 3 maxima per transect at fold spacing on at least 100 transects for seeds with such belts.
- Covers AE2. Across seeds 1-4, belts older than 300 Myr have lower mean slope and lower detrended relief at the fold wavelength than active belts, by a clear margin (for example under half).
- Covers AE3. Old belts' height retains a faint fold signal: detrended relief at fold spacing is above zero but under the residual fraction of the young amplitude.
- With `fold_amplitude_m` 0, `smooth_width_old_m` 0 and noise amplitude 0, height equals crust elevation bit for bit.
- Young belts (age 0) are unchanged by the smoothing step.
- Along transects leaving an old belt, the cell-to-cell height change at the belt's code boundary is no larger than inside the belt (no step at the belt edge).
- An old belt's mean height within one kernel width of an adjacent young belt does not rise relative to the unsmoothed field.
- Noise and fold terms never move a cell across sea level.
- A relief-only parameter change restarts from relief and leaves tectonics, crust and uplift cache keys unchanged.

**Verification:** relief tests pass; renders of the review seed show multi-ridge young belts and smoothed old belts.

### U6. Viewer and render parity

**Goal:** The viewer cross-section shows exactly what chunks build, at the new proportions.

**Requirements:** R11; KTD6.

**Dependencies:** U1, U2.

**Files:**
- `tethys-render/src/profile.rs` (sample per block through the column function; exaggeration from spec)
- `tethys-viewer/src/app.rs`, `tethys-viewer/src/app/panel.rs` (exaggeration readout and slider default)
- `tethys-viewer/src/worker.rs` (requests block samples instead of one per cell)
- Tests: `tethys-render/tests/profile.rs` (new; no profile test file exists today), `tethys-render/tests/cell.rs`

**Approach:**
1. `sample_line` samples integer block positions along the line and evaluates the same function `column_at` uses on the relief height: every block when the line is at most `PROFILE_SAMPLES_MAX` (4096) blocks long, otherwise evenly spaced blocks within that cap, which stays as the threat-model bound. The profile reports block y as well as metres.
2. `vertical_exaggeration` reads `metres_per_cell` and `blocks_per_cell` from the continent spec and the vertical metres per block.

**Patterns to follow:** existing `profile::sample_line` and its use of `column::bilinear`.

**Test scenarios:**
- A profile sampled across a young belt equals `column_at` heights at the same blocks for every sample, for a short line (every block) and a line longer than 4096 blocks (capped, evenly spaced blocks).
- Vertical exaggeration at defaults reports 25 m / 7 m (about 3.6).
- The column height at a cell's centre block equals the shared interpolant evaluated at that block's fractional cell coordinate, and is within the interpolant's bound of the per-cell map raster value.

**Verification:** render tests pass; the viewer cross-section of the review seed matches a block-by-block column dump.

### U7. Report, criterion 5 and measurement

**Goal:** `tethys report` judges the new terrain honestly and the cost claim is re-measured.

**Requirements:** R2, R8, R12; KTD4, KTD7.

**Dependencies:** U5.

**Files:**
- `tethys-engine/src/report.rs`
- `tethys-cli/tests/report.rs`, `tethys-engine/tests/uplift_relief.rs` (criterion 5 test)
- `.planning/phases/02.1-terrain-quality-relief-shape-horizontal-scale-and-old-versus/02.1-MEASUREMENTS.md` (new)

**Approach:**
1. The report's `flat` variant zeroes noise, fold amplitude and age smoothing; criterion 5's wording and check follow KTD4.
2. Add report statistics: tallest peak and its block y at 7 m per block, area of type 6 belts, and young versus old mean slope.
3. Re-measure DEC-P2-01 with the recorded command (`/usr/bin/time -l` around `tethys generate --through relief` at 16k and 32k blocks, cold and warm) and write the numbers and the exact commands.

**Patterns to follow:** existing report checks in `tethys-engine/src/report.rs:39-49,557-604`.

**Test scenarios:**
- `tethys report` on seeds 1-3 passes all checks at the new defaults.
- Criterion 5 fails when the flat variant leaves fold amplitude on (guards against a silent restatement).
- The tallest-peak statistic matches the maximum of `relief/height` converted to block y.

**Verification:** report tests pass; the measurements file records time and peak memory within roughly today's figures at equal cell counts.

### U8. Survey, tuning and project records

**Goal:** Defaults are tuned on a survey of seed 2444543505858278042 plus 3-5 other seeds, and project records reflect the decisions.

**Requirements:** R1, R2, R5-R9, R12; Success Criteria.

**Dependencies:** U5, U6, U7.

**Files:**
- `.planning/phases/02.1-terrain-quality-relief-shape-horizontal-scale-and-old-versus/02.1-SURVEY.md` (new)
- `.planning/PROJECT.md` (DEC-P12-04 resolved, D-12 restated, new decisions for shortening and age form)
- `.planning/ROADMAP.md` (Phase 02.1 goal and success criteria)
- Parameter defaults in `tethys-engine/src/stages/tectonics.rs`, `tethys-engine/src/stages/uplift.rs`, `tethys-engine/src/stages/relief.rs` as tuning requires

**Approach:**
1. Run the 01.2 survey loop (`tethys report` and `tethys render --stage relief --layer height`) on seed 2444543505858278042 and 3-5 others that cover collision-rich and arc-rich continents (for example 7, 14476156262232318007, 17515874367751090138).
2. Tune shortening, fold amplitude and age curves until each seed shows multi-ridge young belts where coupling is strong, smoothed old belts, and tallest peaks near y 700.
3. Locate the re-walk targets on the review seed (a strongly compressed young segment and the old arc) in blocks at the new scale and record them with `tethys serve /cell` readings.
4. Record decisions in PROJECT.md: DEC-P12-04 resolved to the tuned value; D-12 restated per KTD4; shortening (KTD3) and age form (KTD5) as new Phase 02.1 decisions; the in-game re-walk listed as the open human check.

**Test expectation:** none -- tuning and documentation; the behavioural checks live in U3-U7 and run against the tuned defaults.

**Verification:** the survey file lists per-seed renders, report statistics and re-walk coordinates; the full test suite still passes at the tuned defaults.

---

## Verification Contract

| Gate | Command | Proves |
|---|---|---|
| Rust tests | `cargo test --release --workspace --locked` | U1-U7 scenarios, including release-only 16k tests |
| Lints and determinism bans | `cargo clippy --workspace --all-targets --locked -- -D warnings` | no banned float or hash APIs in `tethys-engine` |
| Format | `cargo fmt --all -- --check` | formatting |
| ENG-08 locally | `cargo build --release --locked -p tethys-cli` then `bash .github/scripts/eng08-fixed-set.sh target/release/tethys <out> <manifest>` | the fixed set runs at the new defaults with the expected file count; CI compares six targets |
| Java and JNI | `./tethys-mod/gradlew -p tethys-mod test` | generator and native bridge tests at the new block-per-cell values |
| Visual proxy | `tethys render` of relief height and `uplift/fold_relief` for the survey seeds | ridges and age contrast visible before the human walk |

Human gate after the PR: the user re-walks seed 2444543505858278042 at the survey's recorded targets and reviews the survey seeds in the viewer and in game (Success Criteria).

---

## Definition of Done

- Every unit's test scenarios exist and pass; all Verification Contract gates pass locally, and CI's six-target hash comparison is green.
- Defaults are the tuned values from U8, and the survey file records renders, statistics and re-walk coordinates.
- PROJECT.md and ROADMAP.md record DEC-P12-04's resolution, the restated D-12 and criterion 5, and the new shortening and age-form decisions.
- The measurements file records time and peak memory with the exact commands.
- No abandoned experiments remain in the diff: unused interpolants, dead parameters and scratch scripts are removed.
- The in-game re-walk is listed as the remaining human acceptance, not claimed as done.
