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
- **Means:** re-proportion the world at constant simulation cost (KTD1), add upper-plate shortening at convergent margins whose fold-thrust ridges enter height (KTD3, KTD4), and age range form in the relief stage (KTD5). After the first in-game walk: let shortening reach arc crust (KTD8), drive each margin's upper-plate regime from plate motion (KTD11, KTD12), grow the fold-thrust belt as an advancing wedge (KTD9), give arcs a finite-budget massif (KTD10), space foothill folds by sediment cover (KTD13), vary flexural stiffness by place (KTD14), and remove seams (KTD15). After the second walk: zone collision folds by position across the belt (KTD16-KTD18), blend age smoothing across ground-type boundaries (KTD19), and conserve the crust a shortening wedge absorbs (KTD20).
- **Product authority:** the user, through the in-game re-walk and seed survey in Success Criteria. Product Contract R-IDs win on behavior; KTDs win on mechanism.
- **Execution profile:** one pull request. U1-U16 are implemented on `feat/terrain-quality-02.1`; U17-U20 follow in the order given under Sequencing. Rust engine, render, viewer and CLI changes plus small JNI and Java test updates.
- **Stop conditions:** stop and report if any of these happens:
  - six-target determinism (ENG-08) cannot hold;
  - keeping 400 m cells proves impossible without breaking the map-file format;
  - shortening cannot produce ridge sets on any of the survey seeds at the default parameters;
  - the plate-motion regime classifies every margin of the survey seeds into one regime at every tuned offset;
  - no wedge ceiling and gain keep every survey peak at or below y 960 while lifting sustained-shortening interiors above 55 km of crust;
  - conserved wedge thickening leaves criterion 5 strays on seeds 1-4 that tuning cannot remove.
- **Who finishes:** `ce-work` implements and verifies the automated contract; the user walks a rebuilt mod jar before the pull request is opened, and that walk is the final acceptance and is not automatable.
- **Open blockers:** none.

---

## Product Contract

Product Contract preservation: changed: R6, AE1 — after planning research found that both ranges walked on the review seed are subduction arcs (71,702 arc cells above 2 km against 12 collision cells), the user directed that parallel ridges come from upper-plate shortening at any convergent margin rather than from collisions only. R12 added for that process. Changed again after the first in-game walk of U1-U8 (2026-11-23): R6's weak-segment clause now points at R13; R13-R19 and AE6-AE8 added for arc massifs, the attached wedge, the plate-motion regime with back-arc extension, foothill fold spacing, foreland width and seams, all user-directed in session. Changed again after the second walk of U9-U16 (2026-11-24): R20-R22 and AE9-AE11 added for collision fold zoning, ground-type boundaries and crust conserved in shortening; R2's heights decision is unchanged. All other R-IDs unchanged.

### Summary

Re-proportion the world to roughly 25 m per block horizontally, with continents about twice as wide in blocks and young peaks still near y 700. Convergent margins compute upper-plate shortening separately from volcanism, so strongly compressed segments, collisions and subduction margins alike, build several parallel fold-thrust ridges in game. Old belts read lower, broader and gentler, with only faint folding, and the fold layout stays available for Phase 3 erosion.

The second pass follows the first walk. Each subduction margin's upper plate shortens, barely deforms or stretches according to plate motion. Shortening builds a wedge that stays attached to its arc and advances inland into foothills and a broad foreland. Arcs stand on a broad massif, and stretching margins open a basin behind the arc.

The third pass follows the second walk. Young collision belts fold only in their outer foothills, with a few long ridges about 12 km apart and a core without corrugation. Age smoothing blends across ground-type boundaries, so no terrace step traces the cell grid. A shortening wedge keeps all the crust it absorbs, so long-lived shortening margins regain broad high interiors.

### Problem Frame

The Phase 2 in-game review on seed 2444543505858278042 called the terrain "a resounding failure" despite a sound Rust-to-Java path (DEC-P2-04). The user's diagnosis after walking it: the land is too compact, so everything is too vertical and nothing has room. Crests are narrow, and old ranges blend directly into young ones.

The code explains the feel. One block is 50 m across but 7 m up, so slopes read about 7x steeper than the simulated relief. In-game height comes only from thickened crust, which gives one smooth highland per belt; the fold-thrust trains the uplift stage builds never reach height (D-12), and they exist only on collision cells while the ranges the user walked are subduction arcs. Age changes only crust thickness, so an old range is a shorter copy of a young one with the same width and roughness.

Phase 3 tunes erosion on this tectonic base. Tuning it on a base whose proportions and range forms are already wrong would bake the failure in, which is why this phase sits between Phase 2 and Phase 3.

The first walk of U1-U8 (2026-11-23) found the proportions improved but young ranges still narrow and often single. Measured causes:
- Arcs are a 20 km band growing toward a 65 km root, so a lone arc reads as one tall ridge (median physical slope 12-15°, 37-44° in blocks at 3.57x).
- `retro_arc` skips arc-tagged cells, leaving a lowland saddle between arc and belt (4204 m crest, 798 m saddle, 3734 m belt on the review seed).
- The belt is a fixed band with no foothills.
- Shortening switches off wherever plate-fixed noise dips below zero.
- Per-cell eligibility cuts and per-band fold parameters leave straight seams.
- Flexural stiffness is 6 km everywhere, so forelands come out about 4x too narrow.

The second walk of U9-U16 (2026-11-24) found three problems, measured in `02.1-SURVEY.md` ("Second walk findings"):
- **Collision folds are uniform.** Strain sits at its 4.0 cap on 201,318 of 201,322 collision cells, so every young collision cell gets full-amplitude folds every 5 km from edge to core (about 650 m crest to trough). The crests read as rows of cones.
- **Ground-type boundaries step.** Where an old belt meets an old rift (block x 22177, z 12573), the surface jumps about 75 m along a cell-grid staircase while crust elevation is smooth. Age smoothing removes excess on orogen cells but not on their non-orogen neighbours.
- **Mountains are lower.** Land above y 500 fell from 6,562 to 369 km². The wedge adds a fixed 14 m of crust per km of shortening to each cell whatever the wedge width, and drops what its ceiling clips, so retro-arc crust reaches only about a fifth of the Bolivian mass balance.

### Key Decisions

- **Phase 02.1 owns proportions and range age only.** Plateaus, swells, coast variety and islands are noted for a possible Phase 02.2. (session-settled: user-directed — chosen over also taking plateaus and swells and coasts and islands into 02.1: keep the phase to what decides the re-walk.) Governs R1-R19.
- **Wider, same height.** Features and continents get about 2x wider in blocks while young peaks stay near y 700; vertical exaggeration drops from about 7x to about 3.5x. (session-settled: user-directed — chosen over wider-and-lower, same-width-lower, and much-wider at 12-15 m/block: fixes "too compact" and keeps the drama.) This resolves DEC-P12-04 toward smaller metres per block, not the 80 m option it was weighing. Governs R1, R2, R3.
- **Deformation and volcanism are separate processes.** Convergence drives upper-plate shortening and crustal thickening whose strength varies along each margin; subduction drives magmatism and the volcanic arc; both feed one height field. (session-settled: user-directed — chosen over adding a second parallel range to every arc and over collision-only ridges: generate the geological processes and let ranges, thrust belts and plateaus emerge from their interaction.) Governs R6, R12.
- **Young ridge sets are tectonic; the old ridge-and-valley look is erosional.** Young belts show fold-thrust ridges directly, as in the Zagros or the Subandean ranges; old belts are lowered and softened with faint folding, and Phase 3 differential erosion of hard and soft layers carves the Appalachian-style pattern. (session-settled: user-approved — chosen over faking old ridge-and-valley in 02.1: the user asked to follow the real tectonic process and accepted this split.) Governs R6, R7, R8, R9.
- **Fold trains enter height, reversing D-12.** Fold-thrust structure becomes part of the terrain the game builds instead of living only in the uplift-rate layer and erosion preview. (session-settled: user-approved — chosen over keeping uplift out of height: the structure already exists in the uplift stage.) Governs R6, R10.
- **Continents keep their extent in kilometres.** Because continent size is fixed in blocks today, halving metres per block alone would shrink each continent in kilometres; doubling it in blocks keeps the landmass and its number of ranges. (session-settled: user-approved — chosen over leaving continent size in blocks unchanged: the user asked for a larger landmass.) Governs R3.
- **Sign-off is a re-walk plus a small survey.** (session-settled: user-directed — chosen over re-walking one seed and over adding `tethys report` gates: a direct before-and-after without tuning to one world.) Governs Success Criteria.
- **Widen in kilometres first; keep current peak heights.** The tall, narrow look is fixed by broader tectonic structure, not by lowering vertical exaggeration. (session-settled: user-directed — chosen over widening and lowering peaks to about y 500, and over lowering peaks only: widen first, then re-judge in game.) Peak heights after U10 (about y 660-885) are accepted as they are; y 700 is not a target (session-settled 2026-11-23: user-directed). Governs R13, R14, R15.
- **Find the tectonic cause of single, narrow ranges.** Foothills and the attached wedge come from the process, not from a larger fold amplitude. (session-settled: user-directed — chosen over raising coupling for more Andes-style pairs and over only broadening: find out why they form this way first.) Governs R13, R14, R17.
- **The upper-plate regime comes from plate motion, with all three regimes in 02.1.** Shortening, little net deformation and back-arc extension are all built now. (session-settled: user-directed — chosen over keeping the noise switch and over deferring extension to Phase 2.2: the user wants the full process in this phase.) Governs R16.
- **Flexural stiffness varies by place in 02.1.** (session-settled: user-directed — chosen over keeping 6 km everywhere until Phase 2.2: wide mountain systems should get a wide foreland now.) Governs R18.
- **Collision folds are fewer and deeper, and only in the foothills.** (session-settled: user-directed — chosen over keeping full-strength folds across the whole collision belt: "more aggressive folding on collisions makes sense but it should maybe be a little less and deeper".) The zoning by position across the belt follows the external research the user commissioned (`02.1-FOLD-RESEARCH.md`). Governs R20.
- **High ranges come back by conserving the crust shortening absorbs, not by restoring a uniform arc root.** (session-settled: user-approved — chosen over restoring the uniform 65 km arc root and over leaving heights as they are: the user asked for U19 to be planned after seeing both options.) U12's regime split stays as it is while thickening is fixed (session-settled: user-approved — chosen over moving toward the observed 22/52/26 split: a changed split would confound the test). Peaks still only have to stay below the build top (R2). Governs R22.
- **Beach and coast types belong to Phases 4 and 5.** Phase 4 classifies coasts; Phase 5 builds beaches. (session-settled: user-approved — chosen over leaving them undecided in the vision register: so they are not lost between phases.) Governs no R here; recorded in `.planning/VISION-REGISTER.md`.

### Requirements

**Proportions and scale**

- R1. The default horizontal scale is about 25 m per block, tuned within roughly 20-30 m by the seed survey; it stays a world setting.
- R2. The vertical mapping keeps the tallest young peaks below the build top (y 1023), with headroom, on every surveyed seed. (Revised 2026-11-23, session-settled: user-directed — "leaving the heights at where they are is fine I dont need them at y700 specifically"; peaks of about y 660-885 seen after U10 are accepted, so y 700 is no longer a target.)
- R3. Continent extent in kilometres stays roughly what it is at 50 m per block, so continents are about twice as wide in blocks.
- R4. Slopes show no visible facets, stair-steps or straight interpolation lines when walked at the new proportions.
- R5. Young range crests are broad enough to read as mountain tops with room on them, not knife-edge ridgelines one or two blocks wide.

**Young ranges**

- R6. Where upper-plate shortening is strong, a young convergent belt shows several distinct parallel ridges separated by valleys in the terrain the game builds; this holds for collisions and strongly compressed subduction margins alike, while weakly compressed arc segments may stay a single volcanic range (R13).
- R7. Ridges within a young belt stay distinguishable at the chosen horizontal scale; the cell resolution and ridge spacing are not allowed to blur them back into one hump.
- R12. Shortening strength varies along each convergent margin with its convergence history and coupling, so a continent's margins mix strongly deformed, Andean-style segments with narrow volcanic segments and transitions between them.
- R13. A young volcanic arc, single or paired with a belt, stands on a broad arc massif with distinct summits, not a lone narrow ridge; arc crust thickness depends on the margin's regime, so only shortening margins carry Andean-thick roots.
- R14. Where the upper plate shortens, its fold-thrust belt meets the arc without a lowland saddle and steps down from a high interior through progressively lower foothill ridges into the lowland in front.
- R15. A belt's width grows with its margin's accumulated shortening, so long-lived strongly shortening margins carry broad mountain systems and brief ones narrow belts.
- R16. Each subduction margin's upper plate is in one of three regimes set by plate motion: shortening, little net deformation, or extension that opens a rift or basin behind the arc; regimes vary along and between margins.
- R17. Foothill fold ridges are spaced more widely than interior folds, with spacing set by the sediment cover above the detachment.
- R18. The lowland in front of a wide mountain system is broad where the continental interior is old and stiff and narrower where the plate is young, thin or hot.
- R20. A young collision belt folds only in the outer part of each flank: a few long ridges, broken by saddles, fading toward a core with no regular corrugation.
- R22. A shortening margin gains crust in proportion to the shortening it absorbs, so long-lived strongly shortening margins carry broad high interiors while neutral and extending margins stay lower.

**Seams**

- R19. Belts show no straight or rectangular steps where sections of different age, shortening or fold band meet.
- R21. Land shows no step where an orogen meets a non-orogen setting, such as an old belt beside an old rift.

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

- AE6. **Covers R13.** **Given** the review seed, **when** the user looks north from about block 16104, 16655 across the solitary young arc (nearest belt about 64 km away), **then** the arc reads as a broad range with shoulders and several summits, not one tall ridge.
- AE7. **Covers R14, R15, R17.** **Given** the review seed, **when** the user walks the southern crossing along block x 21297 inland from the arc, **then** they go from the arc onto a high interior and down through several progressively lower, more widely spaced ridges into a lowland, with no saddle near sea level between arc and belt.
- AE8. **Covers R16.** **Given** a survey seed with a margin the regime classifies as extending, **when** it is viewed, **then** a rift or basin lies behind its arc and no fold-thrust belt forms there.

- AE9. **Covers R20.** **Given** the review seed, **when** the user crosses the young collision belt (formerly at block x 26961, z 14480-15730), **then** fold ridges appear only toward each flank's outer edge, a few long crests apart with saddles between them, and the core shows no regular corrugation or rows of cones.
- AE10. **Covers R21.** **Given** the review seed, **when** the user stands where the old belt meets the old rift (formerly block x 22177, z 12573), **then** no squared terrace step follows the boundary.
- AE11. **Covers R22.** **Given** a survey seed with a long-lived strongly shortening margin, **when** it is viewed, **then** a broad high interior (about 3-4.5 km, y 490-705) stands behind the arc, while neutral margins of the same seed stay at about 0.5-2 km.

Block coordinates in AE1 and AE2 move with the new scale; the survey locates the same ranges, not the same block numbers. AE6 and AE7 use coordinates measured at 25 m per block on the U1-U8 build; the survey re-locates them after U9-U16 change the continent. AE9 and AE10 use coordinates from the U16 build; U20 re-locates them after U19 changes the tectonic history.

### Success Criteria

- The user re-walks seed 2444543505858278042 at the same young and old ranges and also reviews 3-5 other seeds in the viewer, then in game.
- Pass means all four hold on those seeds: the scale is accepted, crests are no longer narrow, a young strongly compressed belt crossed on foot shows several ridges, and old and young ranges are clearly different.
- Coasts and crests read less steep than in Phase 2 as a side effect of R1-R3; full coast variety is not judged here.
- After U9-U16, the user walks AE6 and AE7 on a rebuilt jar before the pull request opens. Measured signals inform that walk but are not gates: young range flanks and foothills move toward the physical slopes measured on real ranges at 400 m (foothills about 5-12°, young flanks about 15-25°, crests and cones reported separately), and young belt width at fixed elevations grows. The 2-5x widening is a prediction to test.
- After U17-U20, the user walks AE9 and AE10 and views AE11 on a rebuilt jar before the pull request opens. Measured signals inform that walk but are not gates:
  - median fold spacing in collision fold bands is 10-14 km;
  - median crest-to-trough fold relief there is 300-600 m, with no segment above about 900 m;
  - sustained-shortening interiors carry 55-70 km of crust and a 3-4.5 km surface.

### Scope Boundaries

- Deferred to a possible Phase 02.2: plateaus and swells (including an Altiplano-style flattening rule for very thick crust far behind the front), slab-dip control of trench-to-arc distance and arc migration, islands and archipelagos. Plateaus may emerge where shortening thickens a broad region, but they are not tuned or judged here.
- Phases 4 and 5: coast and beach types, per the 2026-11-23 beach decision in `.planning/VISION-REGISTER.md`.
- Phase 3: all erosion, rock strata (GEO-01) including the old ridge-and-valley look carved from hard and soft layers, and replacing the erosion preview. This phase adds only a sediment-cover thickness layer that Phase 3 strata can start from (KTD13).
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
- A positive floor on coupling: it would give every margin some shortening and erase real neutral and extending arcs (Cascades, Mariana); revisit only if the regime leaves no shortening margins on most seeds.
- A target that most young arcs have raised ground 40 km behind them: proximity does not identify the cause, and many real arcs stand alone; the regime decides.
- A global fold amplitude increase: it failed terrain checks on four of five survey seeds during U8 tuning; foothill spacing and the wedge carry relief instead.
- Lowering vertical exaggeration: deferred until the user re-judges widened ranges in game.
- Pulsed deformation-front jumps: real fronts advance in steps, but a continuous advance is enough to produce foothills; revisit if foothill belts read too regular.
- Slab age as the regime signal: frame-free and plausible, but the published criterion uses plate velocities and the no-net-rotation frame makes them usable; revisit if the frame proves unstable across epochs.
- Restoring a uniform 65 km arc root: it would undo the massif width gains and give every margin Andean crust; the user chose conserved wedge thickening (R22).
- A height rule keyed to old rift cells (code 3): it would create a new class seam, and a buried 300-400 Myr rift reads as ordinary lowland (`02.1-BUGS-RESEARCH.md`); revisit only for rifts with recent extension or inversion.
- Thrust-sheet steps in collision thrust zones and cores (asymmetric ridges with a steep front): the research recommends them, but cores get their relief from Phase 3 incision; revisit if the walk finds collision cores too smooth.
- Zoning accreted-terrane (code 5) and retro-arc interior folds the same way as collisions: the walk flagged only collisions; revisit if the walk finds terrane or wedge interiors corrugated.
- Folds on a microcontinent caught between two sutures: it is core on both sides, so it gets none; accepted.

<!-- ce-section: work-relationships -->
### How This Work Fits Together

This plan covers proportions and range age. The breakdown below is the current understanding, not a committed roadmap.

- Plateaus and swells (possible Phase 02.2): depends on the proportions from R1-R3, the shortening field from R12 and the wedge from R14-R15; still to decide whether it stays pre-POC, since PROJECT.md lists plateaus as post-POC.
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
- `.planning/phases/02.1-terrain-quality-relief-shape-horizontal-scale-and-old-versus/02.1-SURVEY.md` (U8 survey, re-walk transects, peaks per seed).
- In-game walk of the U1-U8 build, 2026-11-23: screenshots in the Tethys-Test instance, measured against the saved world cache.
- In-game walk of the U9-U16 build, 2026-11-24: findings, measurements and code verification in `02.1-SURVEY.md` ("Second walk findings").
- External research commissioned by the user: `.planning/phases/02.1-terrain-quality-relief-shape-horizontal-scale-and-old-versus/02.1-FOLD-RESEARCH.md` (collision fold zones, spacing and relief) and `02.1-BUGS-RESEARCH.md` (old rifts beside old belts, arc crust by regime, Andean mass balance).

---

## Planning Contract

### Key Technical Decisions

- KTD1. **Keep 400 m simulation cells; blocks per cell becomes a world parameter.** `world.blocks_per_cell` (default 16) replaces the `BLOCKS_PER_CELL` constant, and `metres_per_cell = metres_per_block * blocks_per_cell`. At 25 m/block that is 400 m, so generation time and memory match today's figures; tuning within 20-30 m moves cells between 320 and 480 m instead of changing cost. Continent size bounds in blocks double (default 8192-32768, hard cap 32768, `spacing_blocks` 40960) so km extent holds; at 16 blocks per cell 32768 blocks is 2048 cells, inside the map-file limit of 4096. Instantiates the "Continents keep their extent in kilometres" and "Wider, same height" decisions; governs R1, R3. (session-settled: user-approved — chosen over smaller 200 m cells at about 4x memory: same cost, and 5 km ridge spacing is already 12 cells.)
- KTD2. **Smooth, non-overshooting interpolation in the column function.** `column_at` replaces bilinear sampling with a separable monotone cubic Hermite interpolant (slopes limited so values stay within neighbouring cell heights). It removes the 16-block straight facets without the overshoot that rejected bicubic or the peak-shaving that rejected B-spline upsampling (02-CONTEXT D-07). The render cross-section uses the same function. Governs R4, R11.
- KTD3. **Upper-plate shortening is computed in the tectonic history, separately from the volcanic arc.** Each active subduction margin carries a coupling value in 0..1 that varies smoothly along strike: low-frequency 2D noise keyed by seed, k and the overriding plate, sampled at each trench-front site's position in the overriding plate's body frame, so a margin segment keeps its coupling across history steps even though trench masks are rebuilt every step. Shortening accumulates on upper-plate continental cells inland of the arc; it raises `strain` and thickens crust there, and those cells take a new orogeny type 6, retro-arc fold-thrust belt, with `fold_dir` following the belt's own strike smoothed over 32 km (U8 found trench strike ran folds oblique to their belt). Cells already holding an older orogeny of another type keep their type, age and thickness, so shortening never makes an old belt young; active arc crust is the exception KTD8 defines. KTD11 makes plate motion the shortening driver, with this noise kept as along-strike texture; KTD9 replaces the fixed band with a wedge; KTD10 replaces the arc's 65 km asymptote. Collisions and terranes keep their existing shortening. Governs R6, R12; instantiates the "Deformation and volcanism are separate processes" decision (session-settled: user-directed — chosen over a second parallel range on every arc and over collision-only ridges: process first, geography emerges).
- KTD4. **Fold relief enters height as a zero-mean term; D-12 and criterion 5 are restated.** The uplift stage writes a new layer `uplift/fold_relief`, the fold-train ridge field centred on zero and scaled by the belt envelope, for every orogen setting including type 6. This is the stored fold layout for Phase 3 (R10). The relief stage adds `fold_amp(age) * fold_relief` on land, so ridges and valleys form without adding a second range height on top of the isostatic elevation. D-12 becomes: the uplift rate stays out of height, but the fold structure is in height, and Phase 3 must apply only the rate. Criterion 5 becomes: with zero noise, zero fold amplitude and zero age smoothing, height equals crust elevation bit for bit. The erosion preview keeps reading height plus rate and counts folds twice until Phase 3 replaces it; the preview is not in game. Governs R6, R7, R10; instantiates the "Fold trains enter height" decision (session-settled: user-approved — chosen over keeping uplift out of height: the structure already exists).
- KTD5. **Range age shapes form in the relief stage.** The relief stage reads `orogeny_type` and `orogeny_age` and applies three age curves on orogenic cells (types 1, 2, 5, 6): lateral smoothing of the elevation excess above the regional base, with a kernel width that grows with age, computed as a normalised convolution that draws only from cells of the same belt (same event) and writes to that belt and to adjacent non-orogenic land, so an old belt spreads and tapers past its code edge without borrowing a neighbouring belt's height; fold amplitude that decays with age to a faint residual; and noise amplitude that decays with age. Young belts are untouched by smoothing. Placing this in relief keeps the tectonics, crust and uplift caches valid while tuning. Governs R8, R9.
- KTD6. **Viewer parity through shared heights and a block-sampled cross-section.** The map raster already shows `relief/height` per cell, which is now the full in-game height apart from interpolation. The cross-section samples the column function per block, so the profile shows exactly what chunks build, and vertical exaggeration reads blocks per cell from the continent spec. Governs R11.
- KTD7. **Peak height is held by tuning, not by clamping.** The zero-mean fold term adds about half the fold amplitude to crests; the tallest young peaks must stay below the build top with headroom at 7 m per block (no y 700 target since 2026-11-23), and a report statistic records the tallest peak per seed. No hard clamp, since clamps would flatten crests into plateaus. Governs R2.
- KTD8. **Shortening thickens active arc crust without relabelling it, and a deformation time keeps it from relaxing.** `retro_arc` (and the wedge that replaces it, KTD9) also adds thickness to code-2 cells, as a touch with no stamp, so their arc code, event and age stay; that closes the saddle at its cause. A new per-cell `Local` layer `deform_t` records the last step any rule added thickness greater than zero to a cell, and `relax` wears a cell only when both `orogeny_t` and `deform_t` are older than the current step. The arc stamp stops relabelling cells that hold an active (stamped this step) code 1, 5 or 6: it thickens them and sets `deform_t`, so active collision crust keeps its own label and ceiling. Inactive code 1, 5 or 6 crust and codes 0, 2, 3 and 4 are stamped as today, so arcs on old docked terranes keep their volcanic front and arcs still reclaim strike-slip cells. Refreshing `orogeny_t` instead was rejected because it would make old arcs read young in relief and in the young/old statistics. Governs R14, R2; instantiates the "Find the tectonic cause" decision.
- KTD9. **The retro-arc belt becomes a one-sided wedge whose width follows accumulated shortening.** A new per-cell `Local` layer `shortening_km` stores accumulated upper-plate shortening in the overriding plate's body frame. Every continental cell of the overriding plate within the cap distance of a shortening front adds its nearest front's rate times the regime factor (KTD11) each step, so cells ahead of the current front accumulate too and the front can advance. Each cell evaluates `W = sqrt(2 * S * h / tan(taper))` from its own `shortening_km` (`S`) and its own `cover_thickness` (`h`, KTD13), and lies in the wedge when its distance behind the arc-side edge is less than `W`. Taper is a parameter defaulting to a frictional belt (about 4-9°). The law sets geometry only: thickness comes from the engine's compressed thickening rate, so the law is a calibrated growth rule, not a mass balance. `W` is capped by a side fraction looser than the arc band's, so small continents still get foothills. The thickness ceiling ramps down from the arc side to the front, giving a high interior, then foothills, then the flexural foreland. Cells holding older codes 1, 2 or 5 inside the wedge take thickness as a touch with no stamp (KTD8), so the wedge has no holes where it crosses old terranes and sutures; KTD3's "keep their thickness" clause applies outside the wedge only. A new `deform_age` output (time since `deform_t`) lets relief and uplift treat reactivated old crust inside an active wedge by the younger of its orogeny age and deformation age. Flux follows the collision accounting in `rules.rs`: clipped and raw sums per front, applied after the cell loop so front order cannot change the result. A per-episode width like `Open.widen_m` was rejected because it spreads one width along a margin whose shortening varies along strike. Governs R14, R15.
- KTD10. **Arc crust comes from a finite magmatic budget over a broad massif, under a narrow volcanic crest.** The asymptotic approach to `ARC_THICKNESS_M` (65 km) is replaced by net addition at a rate of about 0.3-0.6 km/Myr, capped at about 5-12 km above the cell's pre-arc thickness (default about 10 km), so a neutral margin on normal continental crust lands near the Cascades' 40-45 km. It is spread over a massif band of about 50-100 km at full domain size, with the existing narrow band kept as the volcanic front that uplift already profiles. Island arcs must still exceed `accrete_thickness_m` so they can dock as terranes. Thick roots then appear only where shortening adds to the arc (KTD8, KTD9), matching the observed 25 km (Nicaragua), 40-45 km (Cascades) and 65-75 km (Andes) range. Arc-front migration is deferred with slab dip. Governs R13.
- KTD11. **The upper-plate regime comes from the published kinematic criterion in a no-net-rotation frame.** Per front cell, `R = Vup + 0.5 * Vsub - c`, with `Vup` the overriding plate's trench-normal velocity (seaward positive) and `Vsub` the downgoing plate's (trenchward positive), both measured in a frame with the mean translation and rotation of all plates, weighted by owned cell count and summed in plate-index order, removed. The frame is recomputed every history step after `apply_rift_motions`, so rift overrides and newly split plates count. It is needed because `draw_motions` pins the reference continent at zero velocity and continental crust pins the trench to the upper plate. Continental velocities follow the Wilson-cycle script, and in the final homing half-cycle continents move straight toward the reference with no rotation, so young-margin regimes depend largely on which side of a continent faces the reference. Along one margin, regime varies only with trench curvature and the downgoing plate's motion. Within ±δ (default 10 mm/yr) the margin is neutral; above it shortens at a rate proportional to `R - δ`; below it extends at a rate proportional to `-(R + δ)`. The offset `c` is a tunable default chosen in the survey so roughly a third to a half of margin length is neutral. The KTD3 coupling noise scales the shortening and extension rates as along-strike texture, never as an on/off switch. Governs R16, R12; instantiates the "upper-plate regime from plate motion" decision.
- KTD12. **Back-arc extension reuses rift thinning through a shared helper.** Extending margins thin continental cells in a band starting at the arc massif's inland edge (KTD10); massif addition skips cells the helper thinned in the same step. The thinning uses the per-cell exponential thinning, negative strain and code-3 stamp extracted from `rules::rift` into a helper; `rift` itself keeps its two-plate line model. Each extending margin logs one Rift episode per (down, over) pair, so the event log stays bounded. Half-graben strike for these cells blends neighbouring strike bins, as `fold_train` does, instead of rounding to whole degrees, so a curved back-arc shows no segment seams. Governs R16.
- KTD13. **A sediment-cover thickness layer sets foothill fold spacing.** Tectonics writes a new output layer `cover_thickness` (metres above a nominal detachment). It grows on stable continental platform and in rift and foreland basins, and is thinned in orogen hinterlands and on new crust. Uplift adds foothill fold trains for the outer part of each wedge at a few fixed wavelengths spanning about 8-20 km, each with its own salt; each cell blends the two trains nearest to about 2x its cover with a smoothstep weight, and the foothill result blends with the interior train by a smooth zone weight from the wedge-position layer, the way strike bins blend already. A wavelength that varies inside one train was rejected because it tears fold bands. Old code-2 cells inside an active wedge take the orogen fold envelope by their deformation age, so the wedge interior beside the arc shows folds. This is the only rock-layer work in 02.1; Phase 3 strata (GEO-01) start from this layer. Governs R17, R10.
- KTD14. **Flexural stiffness varies by place through blended constant-stiffness solutions.** Crust derives an elastic-thickness field `te_m`. It is about 6-15 km under arcs, back-arcs, rifts, young orogens and thin crust, and about 30-60 km under old continental interior (crust age and time since last orogeny), smoothed over `flow_length_m`. Each cell's stiffness is capped so the forebulge distance (about pi times the flexural parameter) stays within a stated fraction of the continent side, checked in `check_spec`, so a small continent's foreland does not span the whole landmass. The spectral flexure keeps its constant-stiffness solver. It runs once at each of a few stiffness values, and each cell interpolates between the results by its own `te_m`. A spatially varying solver was rejected for cost and for the determinism risk of an iterative method. Governs R18.
- KTD15. **Seams are removed at their sources, and peaks are held by labels and ceilings.** Sources:
  1. Hard per-cell eligibility cuts in shortening (the trace found an age 0 to 80 Myr step on a straight line across the event-35 belt) become continuous weights, from the regime (KTD11) and the per-cell wedge state (KTD9).
  2. Per-band fold plunge and amplitude interpolate across each trough instead of jumping (`uplift/structure.rs` fold bands).
  3. Within-belt age smoothing blends across `event_id` boundaries with a soft membership weight instead of treating a neighbouring belt as zero excess.

  For peaks, KTD8 stops arcs relabelling and refreshing collision crust (the seed 1 "arc" peak), and the collision ceiling is tuned in the survey with flexural support from KTD14, so collision crust keeps its own label; crest height only has to stay below the build top under KTD7. Governs R19, R2.
- KTD16. **Collision cells record their position across the belt and how full they are, at stamp time.** Two new per-cell `Local` layers are written when the collision rule stamps a cell, the way `fold` strike is written through the `Touch` stamp:
  - `belt_pos` is the cell's distance from the suture over its front's stamped extent that step. It is 0 at the suture and 1 at the outermost cell that front stamped, so a widened belt's code edge is 1, not 0.6. Each cell measures from its nearest front, so position is per flank by construction.
  - `belt_fill` is `(thickness - base) / (local collision ceiling - base)`, clamped to 0..1. It records the shortening absorbed relative to capacity, where raw excess would be largest in the core and near zero in the fold band.

  Both layers are carried like `shortening_km` (transfer, composite, reset on new crust) and become tectonics outputs. Uplift low-passes `belt_pos` over about 2 km before use, so position does not jump where fronts of different widths meet. Reading uplift's `zone_depth` instead was rejected: its edge is the 4 km code staircase, and adjacent belts merge into one depth. A bake-off was not needed, because the two options differ in data already in hand, not in a mechanism needing development. Governs R20.
- KTD17. **Collision folds come from the foothill trains under an envelope over belt position, driven by fill rather than strain.** For code-1 cells:
  1. **Layout.** Use U13's foothill trains (KTD13) only. The interior 5 km train no longer applies to collisions. Spacing comes from a separate `collision_cover_ratio` times local cover, tuned in U20 toward a 10-14 km median in the fold band.
  2. **Envelope.** `E(p) = smoothstep((p - core) / rise) * smoothstep((1 - p) / front)`, with defaults core 0.4, rise 0.2 and front 0.13 as fractions of the flank. Folds are therefore zero in the core, strong from about 0.6 to 0.87, and taper to zero at the front. `E` replaces `EDGE_TAPER_M` for collision cells.
  3. **Amplitude.** Amplitude is `E * belt_fill * segment amplitude`, and relief's strain gain is 1 for collision cells, since strain saturates and no longer measures shortening. `fold_amplitude_m` is unchanged. U20 checks the relief targets in Success Criteria.
  4. **Uplift rate.** Only the fold deviation is zoned. The rate keeps its mean fold modulation in the core, so core uplift and the tallest collision peaks do not drop.
  5. **Code boundaries.** Where code 1 meets code 5 or 6, the fold layout blends between the two rules over about 2 km, so terranes and wedges keep their own folds without a seam.

  Two alternatives were rejected:
  - keeping the interior train at reduced amplitude in the core, because the research finds no periodic folds in collision cores, only incised ridges and divides;
  - raising one global fold amplitude, which already failed terrain checks in U8.

  Governs R20, R6, R7, R17. Instantiates the "Collision folds are fewer and deeper" decision.
- KTD18. **The cone crests are measured before they are fixed.** The leading hypothesis is that `train_at` mixes two straight trains 15° apart, so crests beat into domes about `λ / (2 sin 7.5°)` apart: about 19 km at 5 km spacing and 46 km at 12 km. The test renders `uplift/fold_relief` at a bin-centre strike and at a mid-bin strike. If domes shorter than 20 km along a crest remain after KTD17's wider spacing, narrow `FOLD_BIN_DEG` to 7.5°. Otherwise the beat becomes the saddle spacing the research asks for, and the bins stay. Governs R20.
- KTD19. **Age smoothing blends belt and plain rules across ground-type boundaries.**
  1. **Membership.** Each land cell takes a soft belt membership `m` from a two-sided chamfer distance to the orogen edge, ramped over a new relief parameter `type_blend_m` (default 4000 m, range 2400-6400 m, converted to cells by metres per cell).
  2. **Correction.** The final correction becomes `m * share * (spread - excess) + (1 - m) * mean * spread`.
  3. **Shares and weights.** Plain cells inside the ramp take `share` from the nearest belt cell (`nearest_value`), and the donor sums (`moving`, `held`, `members`) are weighted by `m`, so removal and redistribution stay consistent.
  4. **Order.** Membership applies after U14's cone-capped share taper. Water stays untouched.

  Rift and strike-slip cells keep the plain rule away from the ramp; no age rule keys on code 3. With zero smoothing the correction is zero, so criterion 5 still holds bit for bit. Governs R21, R19.
- KTD20. **The wedge deposits the crustal area each strip absorbs, and keeps clipped area within its front.** Per strip `s` (the reached cells sharing one nearest trench site):
  1. **Area absorbed.** The strip absorbs `short_km(s) * T0` per unit strike, with `T0` the continental base thickness and `short_km` from KTD11's rate times `shortening_gain`.
  2. **Deposit.** Each cell of the strip gets that area times `ramp_c / sum over the strip of (ramp x cell width)`. Crust therefore follows each strip's own shortening and wedge width, so a wide strip is not fed by a narrow one.
  3. **Ceiling.** The ceiling becomes `base + (max - base) * min(1, 2 * ramp)`: flat at the maximum over the wedge's inner half, then linear to the base at the front. `retro_arc_max_thickness_m` moves toward about 70 km in U20, within its 40-75 km range.
  4. **Clipped area.** Area above a cell's ceiling is water-filled, in proportion to ramp, first into its own strip's cells still below their ceilings, then into the rest of its front's cells. Cells are visited in sorted (plate, cell) order for up to three passes. This is also what stops a single-cell strip at a concave corner from spiking. Any residual becomes the widening share in `shortening_km`, as today.
  5. **Order.** All sums run row-major, and changes apply after the cell loop (KTD9).

  `COLLISION_M_PER_KM` stays for collisions only. Held code 1, 2 and 5 cells take thickness as touches (KTD8), so shortening-margin arcs reach Andean roots. Governs R22, R13, R15. Instantiates the "High ranges come back by conserving crust" decision.

### High-Level Technical Design

The data flow after this phase. Shaded boxes are new or changed.

```mermaid
flowchart TB
  H[tectonics history: plates, events, ages] --> SUB[subduction margins: regime KTD11 and coupling texture]
  SUB -->|magmatic thickening| ARC[arc cells type 2]
  SUB -->|regime rate x coupling texture| SH[retro-arc wedge: strain + thickening, type 6]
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

The subduction-margin step after U9-U16, per history step and front cell:

```mermaid
flowchart TB
  K[plate motions, redrawn per epoch] --> F[no-net-rotation frame]
  F --> R["R = Vup + 0.5 Vsub - c, per front cell"]
  R -->|"R > +delta"| S[shortening rate x coupling texture]
  R -->|"abs R <= delta"| N[neutral: arc only]
  R -->|"R < -delta"| E[extension rate x coupling texture]
  S --> SK["shortening_km accumulates, body frame"]
  SK --> W["wedge width W = sqrt 2 S h / tan taper, capped"]
  CV[cover_thickness h] --> W
  W --> TH["thicken: ramp from arc side to front; arc cells get touch without stamp"]
  TH --> DT[deform_t set; relax skips the cell]
  E --> BA[back-arc rift helper: thin, code 3, Rift episode]
  N --> AM[arc massif: finite budget, broad band, narrow volcanic front]
  S --> AM
  E --> AM
  TH --> CR[crust: per-place te_m, blended flexure]
  BA --> CR
  AM --> CR
  CR --> UP[uplift: interior folds plus foothill train at 2x cover]
  UP --> RE[relief: soft belt membership in age smoothing]
```

Wedge cross-section, inland from the trench (directional):

```text
trench | forearc | arc massif + volcanic front | wedge interior | foothills (wide folds) | foreland moat | forebulge
                   <- KTD10 ->                  <------- W(S, h) from KTD9 ------->      <- KTD14 te_m ->
```

The third pass (U17-U20) across one collision flank, from the suture outward (KTD16, KTD17). Values are U17 defaults that U20 tunes.

| Belt position `p` | 0-0.4 | 0.4-0.6 | 0.6-0.87 | 0.87-1.0 | beyond 1 |
|---|---|---|---|---|---|
| Zone | core | thrust zone | foothill fold band | front | foreland |
| Fold envelope `E` | 0 | rising 0 to 1 | about 1 | falling to 0 | none |
| Fold spacing | none | foothill trains | about 12 km (cover ratio) | foothill trains | none |
| Mean uplift | kept | kept | kept | kept | none |

Wedge deposition per strip and history step (KTD20):

```mermaid
flowchart TB
  S["per strip: area = short_km x T0"] --> W["weights = ramp x cell width, over the strip's cells"]
  W --> D["deposit area x weight / sum of weights"]
  D --> C{"above ceiling base + (max - base) x min(1, 2 ramp)?"}
  C -->|no| K[keep]
  C -->|yes| F["water-fill the excess: own strip first, then the front; sorted, up to 3 passes"]
  F --> R["residual: widening share in shortening_km"]
  K --> A["apply after the cell loop"]
  R --> A
```

### Implementation Constraints

- Determinism: `libm` for transcendentals, no `HashMap`/`HashSet`, no wall-clock in `tethys-engine` (clippy bans). Every new random value derives from seed, k and position hashes, never visit order.
- Bump `code_version` for each stage whose output bytes change (tectonics, crust, uplift, relief, preview). The world pin then refuses old worlds, which is intended.
- New parameters follow the stage-params pattern: field with default, range check in `validate()`, cross-checks in `check_spec`. The viewer's parameter form picks them up automatically.
- Tests that build continents pin their own scale, following `tethys-engine/tests/tectonics.rs`, which pins `metres_per_block` and sizes explicitly. A test that pins `metres_per_block: 50` also pins `blocks_per_cell: 8`, so it keeps testing 400 m cells rather than silently moving to 800 m cells.
- New `Local` layers (`deform_t`, `shortening_km`) touch every `Local` and `Composite` site in `tethys-engine/src/stages/tectonics/plates.rs`: `Local::empty`, `copy_cell`, `Composite` and `refresh`, the composite build, `heal_sutures`, the new-crust reset and `transfer`. New tectonics output layers: `cover_thickness`, `shortening_km`, wedge position and `deform_age` (U10) and regime (U12), read by uplift, relief, tests and the report.
- New hashed features take new 4-byte salts. Per-front sums accumulate in row-major order and apply after the cell loop.
- ENG-08's expected file count (54) holds when layers are added to existing stages; only a new stage would change it.

### Risks & Dependencies

| Risk | Decision |
|---|---|
| The no-net-rotation frame swings at each motion redraw, so margins change regime abruptly every 50 Myr. | Accepted: real regimes change with plate reorganisations. U12's survey check fails if every margin lands in one regime; slab age is recorded as the fallback signal. |
| `taper_margins` pulls arc and wedge excess down within `margin_taper_m` beside a back-arc basin. | U12 tests that the arc crest beside an extending margin keeps its volcanic front height; if it fails, back-arc cells are excluded from the margin taper. |
| Blended flexure multiplies crust-stage cost by the number of solutions. | Accepted up to that factor; U15 records it in the measurements file, and the solution count is a parameter. |
| Wider forelands enlarge enclosed lowlands, which the counted checks must still explain. | U15 keeps the foreland cause and runs the report's counted checks on all survey seeds. |
| Wider wedges raise peaks through more thickened area. | Flexural support from stiffer interiors (KTD14) partly offsets it; U16 tunes the wedge maximum and collision ceiling under KTD7. |
| Many pinned tests change at once (about 20 named in U9-U16). | Each unit restates its tests in the same commit as the behaviour change, so no unit lands with a failing suite. |
| Old saved worlds stop loading again (code versions bump). | Accepted pre-release, as in Dependencies / Assumptions. |
| Scripted homing motion (straight, no rotation) decides most young-margin regimes, so R12's along-margin mix may not appear. | U12 tests for mixed regimes along at least one margin per seed; on failure, the open question below goes to the user. |
| Conserved wedge thickening and a 70 km ceiling raise peaks toward the build top. | A report check fails on any cell clamped at the build top; U20 tunes the ceiling and gain until the tallest survey peak is at or below y 960. The stop conditions cover the case where no setting does both. |
| Heavier wedges lift never-thickened neighbours through flexure, so criterion 5 finds stray high cells. | Any stray on seeds 1-4 blocks U19 until the ceiling or gain is tuned; criterion 5 is not loosened. |
| Removing interior folds from collisions leaves criterion 5's `fold_wavelength_m` clause with too few cells to move. | U17 restates that clause against the wavelengths that still apply (retro-arc interiors and the collision foothill trains) and keeps it non-empty. |
| U19 changes the tectonic history, so every seed's continent moves again. | U20 re-locates AE9-AE11 and the earlier walk targets; tests use seeds and statistics, not fixed coordinates. |

### Deferred / Open Questions

- Deferred, gates U16 only if U12's mixed-regime test fails: should the final homing half-cycle keep some plate rotation, so margins of one continent can take different regimes? It changes every seed's continent layout, so it is the user's call.

### Sequencing

U1 (scale plumbing) lands first, because every later test builds continents at the new sizes. U2 (interpolation) depends only on U1. U3 (shortening) precedes U4 (fold relief layer), which precedes U5 (relief composition). U6 (viewer parity) needs U1 and U2. U7 (report, criterion 5, measurement) needs U5. U8 (survey and project records) comes last.

The second pass runs U9, U12, U10, U11, U13, U15, U14, then U16. U9 (arc overlap, deformation time, arc relabelling) comes first, because every later rule thickens arc crust through it. U12 (regime and back-arc) gives the wedge its driver. U10 (wedge and cover layer) needs both. U11 (arc massif) is tuned against the regime. U13 (foothill folds) needs the wedge zone and cover. U15 (stiffness) changes crust under the new loads. U14 (seams and peaks) comes after the loads settle, and U16 (survey and records) comes last.

The third pass runs U18, U19, U17, then U20. U18 (type-boundary blend) touches only relief and is proven on a synthetic strip, so it lands first. U19 (conserved wedge thickening) changes the tectonic history that U17's fill and spacing depend on. U17 (collision fold zoning) comes after the loads settle, and U20 (survey, records and jar) comes last.

### Sources & Research

- Scale and grid: `tethys-engine/src/continent.rs:14,43-74,96`, `tethys-engine/src/params.rs:40-133`, `tethys-engine/src/mapfile.rs:25`, edge checks `tethys-engine/src/stages/tectonics.rs:497-512` and `tethys-engine/src/stages/crust.rs:333-348`, zone widths tuned in km `tethys-engine/src/stages/tectonics.rs:214-219`.
- Column and render: `tethys-engine/src/column.rs:10-17,120-138,159-200,236-298`, `tethys-render/src/profile.rs:6-79`, `tethys-render/src/cell.rs:5,120-121`, `tethys-viewer/src/app.rs:244,442`.
- Fold trains: `tethys-engine/src/stages/uplift/structure.rs:21-136` (pure function of metres, `pub(super)`), `tethys-engine/src/stages/uplift.rs:58-263,409-536`.
- Arcs and relaxation: `tethys-engine/src/stages/tectonics/rules.rs:35,60-73,908-990,1177-1195`, `tethys-engine/src/stages/tectonics/history.rs:444,586`, `fold_dir` from `Local.fold` `tethys-engine/src/stages/tectonics/plates.rs:54-56`.
- Relief: `tethys-engine/src/stages/relief.rs:30-172`.
- Report and criterion 5: `tethys-engine/src/report.rs:39-49,557-604`.
- Determinism: `.github/scripts/eng08-fixed-set.sh:7-47`, `.github/workflows/ci.yml:21-109`; no golden hashes are committed, CI compares targets with each other.
- Second pass, code: `retro_arc` skip at `tethys-engine/src/stages/tectonics/rules.rs` (`local.orogeny[l] != 0 && !retro`), `relax`, arc rule and `ARC_THICKNESS_M`, collision widening and flux accounting (`Open.widen_m`, clipped/raw), `rift` and `RiftZone`, `stamp`; band scaling `arc_band_m_for` and `retro_arc_band_m_for` in `tethys-engine/src/stages/tectonics.rs`; kinematics `draw_motions` and `velocity_at` in `history.rs` and `plates.rs`; overlap `resolve` in `plates.rs`; fold bands and `half_graben` in `tethys-engine/src/stages/uplift/structure.rs`; flexure in `tethys-engine/src/stages/crust.rs` and `crust/flexure.rs`; age smoothing in `tethys-engine/src/stages/relief.rs`.
- Second pass, geoscience:
  - Upper-plate criterion: Lallemand, Heuret, Faccenna and Funiciello 2008 (Tectonics 27, TC3014); Heuret and Lallemand 2005 (PEPI 149:31).
  - Wedge mechanics: Davis, Suppe and Dahlen 1983 and Dahlen 1990 (critical taper); McQuarrie et al. 2005 (Bolivia: front advance about equal to shortening, flexural rigidity of a Te of about 35-40 km).
  - Arc crust: MacKenzie et al. 2008 (Nicaragua arc crust about 25 km); Paterson and Ducea 2015 (arc addition rates).
  - Fold spacing: Mouthereau et al. 2007 (Zagros fold wavelength 15.8 ± 5.3 km).
  - Slope at 400 m: DiBiase et al. 2012 (slope versus grid scale). The 400 m slope targets are the least certain values and should be checked against a downsampled real DEM if the survey disputes them.
- Third pass, code (verified at HEAD a2a01bb):
  - Collision strain: increment `shortening_km * 1000 / zone_m * w` saturates `STRAIN_MAX` 4.0 within one or two steps (`rules.rs` collision and `accumulate`).
  - Collision ceiling `base + (MAX - base) * w^2`, and widened cells stamped only at 5 km excess.
  - `retro_wedge`: fixed `short_km * COLLISION_M_PER_KM * ramp`, ceiling `base + (max_m - base) * ramp`, clipped share only widening `shortening_km`.
  - Collision flux normalised by `zone_m / W`: the area-conserving pattern KTD20 follows.
  - `age_smoothed` final lines: belt `elev + share * (spread - excess)`, plain `elev + mean * spread`.
  - Fold path: `train_at` strike-bin mix, `crest_profile` half-cosine, `EDGE_TAPER_M` and `FULL_STRAIN` in `uplift.rs`, `fold_metres` strain gain in `relief.rs`.
  - In-game height is `relief/height` only (`tethys-jni/src/engine.rs`); the erosion preview never reaches the game.
- Third pass, geoscience (from the commissioned research files):
  - Collision fold zones, spacing (Zagros 14 ± 3 km, Jura 1.5-10 km, Sub-Andes 10-20 km) and relief (Shonbe anticline 800 m): `02.1-FOLD-RESEARCH.md`.
  - Upper-plate regimes (Lallemand et al. 2008, 166 transects: 22 % shortening, 52 % neutral, 26 % extending), Bolivian shortening (McQuarrie 2002: 300 km over 448 km final width), arc crust by margin and magmatic addition (Bertin et al. 2023: under 2 km regionally): `02.1-BUGS-RESEARCH.md`.

---

## Implementation Units

| U-ID | Title | Key files | Depends on |
|---|---|---|---|
| U1 | Blocks per cell, doubled sizes | `params.rs`, `continent.rs`, `column.rs` | none |
| U2 | Smooth column interpolation | `column.rs` | U1 |
| U3 | Upper-plate shortening | `tectonics/rules.rs`, `history.rs` | U1 |
| U4 | Fold relief layer | `uplift.rs`, `uplift/structure.rs` | U3 |
| U5 | Relief composition | `relief.rs` | U4 |
| U6 | Viewer and render parity | `tethys-render/src/profile.rs`, viewer | U1, U2 |
| U7 | Report, criterion 5, measurement | `report.rs`, CLI | U5 |
| U8 | Survey, tuning, records | survey file, PROJECT.md | U5-U7 |
| U9 | Arc overlap, deformation time, no relabelling | `tectonics/rules.rs`, `plates.rs` | U3 |
| U10 | Advancing wedge and sediment cover | `tectonics/rules.rs`, `plates.rs`, `history.rs` | U9, U12 |
| U11 | Arc massif, finite budget | `tectonics/rules.rs` | U9, U12 |
| U12 | Regime from plate motion, back-arc | `history.rs`, `tectonics/rules.rs`, `uplift/structure.rs` | U9 |
| U13 | Foothill fold train | `uplift/structure.rs`, `uplift.rs` | U10 |
| U14 | Seams and peaks | `uplift/structure.rs`, `relief.rs` | U10, U13, U15 |
| U15 | Flexural stiffness by place | `crust.rs`, `crust/flexure.rs` | U10, U12 |
| U16 | Second survey, measurements, records | `report.rs`, survey file | U9-U15 |
| U17 | Collision fold zoning | `tectonics/rules.rs`, `plates.rs`, `uplift.rs`, `uplift/structure.rs`, `relief.rs` | U19 |
| U18 | Ground-type boundary blend | `relief.rs` | U14 |
| U19 | Conserved wedge thickening | `tectonics/rules.rs`, `tectonics.rs` | U10 |
| U20 | Third survey, records, jar | `report.rs`, survey file | U17-U19 |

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

### U9. Shortening reaches arc crust; deformation time; no arc relabelling

**Goal:** Arc and belt meet without a saddle, and arcs stop overwriting collision crust.

**Requirements:** R14, R2, R19; KTD8.

**Dependencies:** U3.

**Files:**
- `tethys-engine/src/stages/tectonics/rules.rs` (`retro_arc` skip, arc stamp, `relax`)
- `tethys-engine/src/stages/tectonics/plates.rs` (new `deform_t` layer in `Local` and every copy site)
- `tethys-engine/src/stages/tectonics.rs` (code_version 22)
- `tethys-engine/tests/tectonics.rs`

**Approach:**
1. Add `deform_t` to `Local` and carry it through every site named in Implementation Constraints.
2. In `retro_arc`, let code-2 cells take thickness as a touch with no stamp, and set `deform_t` only on touches whose add is greater than zero.
3. Make `relax` skip cells whose `deform_t` equals the current step.
4. The arc stamp skips cells holding an active code 1, 5 or 6: they take arc thickening, with `deform_t` set only when the add is greater than zero, and keep their label. All other cells are stamped as today (KTD8).

**Patterns to follow:** `Touch` with `stamp: None` in `retro_arc`; the stable sort and dedup in `stamp`.

**Test scenarios:**
- On the review seed at 16k, the minimum height between the arc crest and the belt crest along the survey transect rises well above sea level, compared with today's 798 m saddle.
- A synthetic overlap: a code-2 cell in the shortening band gains thickness and keeps its code, event id and `orogeny_age`.
- An arc cell left behind by the band keeps added crust for at least one step after its last thickening and relaxes afterwards.
- On seed 1 the former "arc" peak cell keeps collision code 1 and its collision event id.
- An active arc band crossing an old (inactive) terrane stamps it code 2 at age 0, and uplift profiles its volcanic front.
- Old collision crust under an active arc band, where the arc adds nothing, still relaxes.
- Restate `no_coupling_gives_no_retro_arc_belt_and_the_same_arcs`: with no shortening, arcs are unchanged; with shortening, arc thickness may rise.
- `shortening_never_restamps_an_older_belt_at_16k` and `review_seed_old_range_keeps_its_type_and_age` still pass.

**Verification:** tectonics tests pass; the review-seed transect shows no saddle near sea level between arc and belt.

### U10. Advancing wedge and sediment cover

**Goal:** A shortening margin's belt is a one-sided wedge, attached to the arc, whose width grows with accumulated shortening and cover thickness.

**Requirements:** R14, R15; KTD9, KTD13.

**Dependencies:** U9, U12.

**Files:**
- `tethys-engine/src/stages/tectonics/rules.rs` (wedge replaces the fixed retro band; cover update)
- `tethys-engine/src/stages/tectonics/plates.rs` (`shortening_km` layer)
- `tethys-engine/src/stages/tectonics/history.rs` (`cover_thickness` in `History`)
- `tethys-engine/src/stages/tectonics.rs` (new parameters such as wedge taper, wedge cap fraction, cover rates; `cover_thickness` output layer; the range-array length)
- `tethys-engine/tests/tectonics.rs`

**Approach:**
1. Accumulate `shortening_km` on overriding-plate continental cells within the cap distance of a shortening front, per KTD9, from the nearest front's rate (U12).
2. Evaluate wedge membership per cell from its own `shortening_km` and `cover_thickness`, capped by a side fraction so an 8192-block continent still forms foothills.
3. Thicken along a ramp from the arc-side edge to the front, with flux balanced as in collision (clipped/raw per front, applied after the loop). Old code 1, 2 and 5 cells take touches without stamps.
4. Update `cover_thickness` each step: grow it on stable continental platform and in basins, thin it in orogen hinterlands, reset it on new crust.
5. Add `shortening_km`, a wedge-position layer (0 at the arc-side edge, 1 at the front, 0 outside), `deform_age` and `cover_thickness` to `History` and the tectonics outputs, for uplift (U13), relief (U14) and the report (U16).

**Technical design:** directional only. The ceiling at distance `d` behind the arc edge falls linearly from the wedge maximum at `d = 0` to the base at `d = W`; surface slope follows from isostasy and flexure and is measured, not assumed.

**Patterns to follow:** collision flux accounting and `zone_m / W` flux conservation in `rules.rs`; per-cell body-frame noise in `coupling`.

**Test scenarios:**
- A synthetic margin stepped at constant shortening: the realised width of thickened crust (excess above base over a threshold) grows over time.
- Across margin segments of one seed, realised wedge width rises with accumulated shortening.
- Thickness decreases monotonically from the arc side to the wedge front along a transect normal to the trench, including where the transect crosses an embedded old terrane.
- On an 8192-block continent, a strongly shortening margin forms a wedge wider than today's 20 km band.
- A neutral margin accumulates no `shortening_km` and forms no wedge.
- Restate `retro_arc_belts_lie_inland_of_the_arc_at_16k` (now the belt may touch the arc band but none lies seaward of the arc front), `retro_arc_strain_and_thickness_grow_with_the_gain_at_16k` and `retro_arc_folds_follow_their_belt_at_16k`.
- Restate `high_crust_beside_retro_arc_belts_carries_an_event_at_16k` if wedge halos change.
- `cover_thickness` is zero on new oceanic crust and positive on stable platform older than the cover time scale.

**Verification:** tectonics tests pass; renders of thickness and relief show belts attached to arcs, widening with shortening.

### U11. Arc massif with a finite magmatic budget

**Goal:** Arcs stand on a broad massif whose thickness depends on regime, under a narrow volcanic front.

**Requirements:** R13; KTD10.

**Dependencies:** U9, U12.

**Files:**
- `tethys-engine/src/stages/tectonics/rules.rs` (arc rule; `ARC_THICKNESS_M` role)
- `tethys-engine/src/stages/tectonics.rs` (massif width and addition-rate parameters, scaled with domain size like the arc band)
- `tethys-engine/tests/tectonics.rs`
- `tethys-engine/tests/uplift_relief.rs`

**Approach:**
1. Replace the asymptotic growth toward 65 km with net addition per KTD10, capped above the base.
2. Spread addition over the massif band, peaking at the volcanic front.
3. Keep the narrow band as the active volcanic front stamped code 2, so uplift's volcanic profile still applies there.
4. Keep island arcs above `accrete_thickness_m`.

**Test scenarios:**
- On a neutral margin on normal continental crust, arc crust stays under about 47 km after a long run.
- On an extending margin, code-3 cells and a basin below the regional base remain behind the massif after the massif rule runs.
- On a shortening margin, arc crust exceeds about 55 km where the wedge overlaps.
- Massif width at a fixed thickness excess is at least several times the volcanic front width at full domain size.
- Island arcs still reach the accretion threshold and dock as terranes on the seeds that docked before.
- Restate `active_arcs_sit_at_the_arc_distance_from_the_trench_at_16k` to measure the volcanic front, not the massif.
- `arcs_peak_along_their_volcanic_front` still passes.

**Verification:** tectonics and uplift tests pass; the solitary arc on the review seed renders as a broad range.

### U12. Upper-plate regime from plate motion, with back-arc extension

**Goal:** Each margin shortens, stays neutral or extends from plate kinematics, and extending margins open a back-arc rift or basin.

**Requirements:** R16, R12; KTD11, KTD12.

**Dependencies:** U9.

**Files:**
- `tethys-engine/src/stages/tectonics/history.rs` (no-net-rotation frame per motion draw)
- `tethys-engine/src/stages/tectonics/rules.rs` (regime per front cell in place of `coupling_at`; back-arc extension; rift helper extracted from `rift`)
- `tethys-engine/src/stages/uplift/structure.rs` (`half_graben` strike blended across bins)
- `tethys-engine/src/stages/tectonics.rs` (offset `c`, neutral band, extension rate and back-arc band parameters)
- `tethys-engine/tests/tectonics.rs`
- `tethys-engine/tests/uplift_relief.rs`

**Approach:**
1. Compute the frame every step after `apply_rift_motions`, per KTD11.
2. Per front cell, project both plates' velocities, relative to that frame, on the trench normal, and compute `R` per KTD11.
3. Shortening margins feed U10 at a rate from `R - δ` times the coupling texture; neutral margins add nothing; extending margins thin a back-arc band through the rift helper (KTD12), logging one Rift episode per (down, over) pair.
4. Blend `half_graben` strike between neighbouring bins.
5. Add a per-cell regime field (the nearest front's regime on overriding-plate cells) to `History` and the tectonics outputs for tests and the report.

**Execution note:** start with a unit test on the frame and on `R` for hand-built plate motions before wiring margins.

**Test scenarios:**
- Hand-built motions: an overriding plate moving trenchward gives `R > δ`; one moving away gives `R < -δ`; a stationary pair at the offset gives neutral.
- The reference continent's margins can take any regime, because the frame no longer pins it at zero velocity.
- Across the survey seeds at 16k, all three regimes occur on margins active at history end, and no seed has every active margin in one regime at the default offset.
- Each survey seed has at least one active margin whose segments fall in different regimes; if this fails, see Open Questions on homing rotation.
- Rift-child plates and a plate split mid-epoch contribute to the frame from the step they move.
- On an extending margin, the arc crest beside the back-arc basin keeps its volcanic-front height within a stated tolerance of the same arc on a neutral margin; if it fails, back-arc cells are excluded from `taper_margins`.
- An extending margin produces code-3 cells behind its arc and no code-6 cells there.
- `event_log_stays_bounded_at_the_largest_history` still holds with back-arc Rift episodes.
- Restate `subduction_margins_mix_strong_and_weak_shortening_at_16k` and `coupling_follows_the_overriding_plate` for the regime with coupling texture.
- Restate `rifts_failed_rifts_and_strike_slip_appear_across_seeds_at_16k` and `strain_is_shortening_in_collisions_and_extension_in_rifts_at_16k` where back-arc rifts change counts.
- A back-arc rift following a curved trench shows no half-graben segment step larger than the fold-relief tolerance.

**Verification:** tectonics and uplift tests pass; a survey render shows a back-arc basin behind at least one extending margin.

### U13. Foothill fold train

**Goal:** Outer wedge folds are spaced by cover thickness and blend smoothly into interior folds.

**Requirements:** R17, R7, R10; KTD13.

**Dependencies:** U10.

**Files:**
- `tethys-engine/src/stages/uplift/structure.rs` (second fold train, zone blend)
- `tethys-engine/src/stages/uplift.rs` (foothill wavelength parameter and range; inputs `cover_thickness` and the wedge zone; code_version 9)
- `tethys-engine/tests/uplift_relief.rs`

**Approach:**
1. Evaluate the fixed-wavelength foothill trains and blend the two nearest to 2x local cover, per KTD13.
2. Blend the foothill result with the interior train by a smooth weight from the wedge-position layer that rises toward the wedge front.
3. Give old code-2 cells inside an active wedge the orogen fold envelope by deformation age.
4. Keep `fold_relief` zero-mean and within its range.

**Patterns to follow:** strike-bin blending in `fold_train`.

**Test scenarios:**
- Median ridge spacing in the foothill zone exceeds interior spacing on a shortening margin; restate `fold_relief_crosses_retro_arc_belts_at_fold_spacing` and `assert_fold_ridges` per zone, keeping the interior at 3.5-7.5 km.
- The zone blend and a gradual change in cover show no fold-relief step larger than the fold-band tolerance.
- An old arc cell inside an active wedge carries nonzero fold relief.
- `fold_relief` stays zero-mean within tolerance on a belt.
- Restate `fold_wavelength_moves_the_*` for the interior train and add the foothill parameter's range check.

**Verification:** uplift tests pass; a render of `uplift/fold_relief` shows wider foothill folds at wedge fronts.

### U14. Seams and peak heights

**Goal:** No straight steps where belt sections meet. (Peak lowering dropped 2026-11-23: user accepts current heights.)

**Requirements:** R19, R2; KTD15, KTD7.

**Dependencies:** U10, U13, U15.

**Files:**
- `tethys-engine/src/stages/uplift/structure.rs` (per-band parameters interpolated across troughs)
- `tethys-engine/src/stages/relief.rs` (soft belt membership in age smoothing; code_version 5)
- `tethys-engine/src/stages/tectonics/rules.rs` (remaining hard eligibility cuts)
- `tethys-engine/tests/uplift_relief.rs`
- `tethys-engine/tests/tectonics.rs`

**Approach:**
1. Interpolate fold plunge and amplitude between adjacent bands across each trough.
2. Give age smoothing a soft membership weight across `event_id` boundaries.
3. Replace remaining per-cell on/off eligibility in shortening with continuous weights.
4. Leave the collision ceiling to U16 tuning.

**Test scenarios:**
- On the review seed at 16k, no axis-aligned or straight run of height steps above a set threshold appears inside orogens. The detector is a run of large gradient along a straight line, tested on the former event-35 seam at block x about 22353.
- A synthetic pair of adjacent belts with different ages shows no boundary step above tolerance after smoothing; restate `age_smoothing_spares_young_belts_and_has_no_edge_step`.
- Fold relief across a trough between two bands is continuous within tolerance.
- `criterion5_holds_across_seeds_and_sizes` still passes.

**Verification:** relief and uplift tests pass; the former seam location renders without a step.

### U15. Flexural stiffness by place

**Goal:** Wide mountain systems sit beside forelands whose width follows the plate's stiffness.

**Requirements:** R18; KTD14.

**Dependencies:** U10, U12.

**Files:**
- `tethys-engine/src/stages/crust.rs` (stiffness field; blended solutions; parameters for the stiffness range and age scale; code_version 13)
- `tethys-engine/src/stages/crust/flexure.rs`
- `tethys-engine/tests/` crust and report tests that pin foreland and enclosed-water causes

**Approach:**
1. Derive the stiffness field from crust age, time since last orogeny, crust type and setting, then smooth it.
2. Solve flexure at a few constant stiffness values and interpolate per cell.
3. Keep the foreland classification (`FORELAND_MIN_M`) and the enclosed-water causes working on the wider moats.

**Test scenarios:**
- A synthetic load beside old interior produces a foreland several times wider than the same load beside young crust.
- On an 8192-block continent, a margin wedge's foreland moat ends and its forebulge lies inside the continent.
- With a uniform stiffness field, the blended solution equals the single constant-stiffness solution bit for bit.
- The counted checks in `tethys report` (coastal step, enclosed-water causes) still pass on the survey seeds.
- Flexure cost grows by no more than the number of blended solutions; recorded in the measurements file.

**Verification:** crust tests and report checks pass; renders show broad forelands beside the review seed's widest belt.

### U16. Second survey, measurements and records

**Goal:** Defaults are tuned on the five survey seeds after U9-U15, the walk targets are re-located, and project records reflect the new decisions.

**Requirements:** R2, R13-R19; Success Criteria.

**Dependencies:** U9-U15.

**Files:**
- `tethys-engine/src/report.rs` (statistics: physical and block slopes split by flank, crest and foothill class; young belt width at 1 km and 2 km; regime share of margin length; back-arc and foreland areas; wedge width against accumulated shortening)
- `tethys-cli/src/main.rs` (stat lines)
- `.planning/phases/02.1-terrain-quality-relief-shape-horizontal-scale-and-old-versus/02.1-SURVEY.md`
- `.planning/phases/02.1-terrain-quality-relief-shape-horizontal-scale-and-old-versus/02.1-MEASUREMENTS.md`
- `.planning/PROJECT.md`, `.planning/ROADMAP.md`
- Parameter defaults in the tectonics, crust, uplift and relief stages as tuning requires

**Approach:**
1. Add the statistics, stating each filter (age, height, distance metric) in the report output.
2. Run the survey loop on seed 2444543505858278042, 1, 7, 14476156262232318007 and 17515874367751090138.
3. Tune the regime offset, wedge taper and cap, massif budget, cover rates, stiffness range and collision ceiling until all of these hold:
   - all three regimes appear across the seeds;
   - wedges attach to arcs;
   - peaks stay below the build top (y 1023) with headroom; no y 700 target;
   - slopes move toward the targets in Success Criteria.
4. Re-locate the AE6 and AE7 targets.
5. Re-measure time and peak memory.
6. Record DEC entries for KTD8-KTD15 in PROJECT.md and update the ROADMAP Phase 02.1 criteria.
7. Build the mod jar for the user's walk.

**Test scenarios:**
- Report unit tests cover each new statistic on a hand-built grid, including the stated filters.
- Euclidean distance is used for any width or proximity statistic.

**Verification:** the survey file records renders, statistics, regime shares and the re-located walk targets; the full suite passes at the tuned defaults; the measurements file records the new costs.

### U18. Ground-type boundary blend

**Goal:** Age smoothing no longer steps where an orogen meets a non-orogen setting.

**Requirements:** R21, R19; KTD19.

**Dependencies:** U14.

**Files:**
- `tethys-engine/src/stages/relief.rs` (soft membership in `age_smoothed`; `type_blend_m` parameter and range check; code_version bump)
- `tethys-engine/tests/uplift_relief.rs`

**Approach:**
1. Compute the two-sided chamfer distance to the orogen edge on land, and from it the membership `m` over `type_blend_m`, per KTD19.
2. Carry `share` outward to plain cells inside the ramp with `nearest_value`.
3. Weight the donor sums by `m`, and use the blended final correction.
4. Apply membership after U14's share taper, and leave water untouched.

**Patterns to follow:** `cone_min` and `nearest_value` in `relief.rs`; the `smoothed_strip` unit-test harness.

**Test scenarios:**
- A synthetic strip with an old code-6 belt (300 Myr) beside an old code-3 rift (400 Myr) on smooth crust: the surface jump across the boundary exceeds the crust-elevation jump by no more than 7 m.
- A three-way strip (old belt, young belt, rift): no boundary step above 7 m, and the young belt stays unsmoothed.
- A rift cell more than `type_blend_m` from any orogen keeps the plain correction exactly.
- `adjacent_belts_of_different_ages_meet_without_a_step` and `a_low_old_belt_at_a_coast_is_not_lifted` still pass.
- At 16k on seeds 1-4, at land cell pairs where an orogen meets a non-orogen, the 99th percentile of correction jump in excess of the crust-elevation jump is at most 7 m.
- `zero_detail_height_is_crust_elevation_bit_for_bit` and `age_smoothing_spares_young_belts_and_has_no_edge_step` still pass.
- `type_blend_m` outside 2400-6400 m is rejected; add it to the range-check cases.

**Verification:** relief tests pass; a render of `relief/height` at the former step (block x 22177, z 12573 on the U16 build) shows no staircase.

### U19. Conserved wedge thickening

**Goal:** A shortening wedge keeps the crust it absorbs, so long-lived shortening margins build broad high interiors.

**Requirements:** R22, R13, R15; KTD20.

**Dependencies:** U10.

**Files:**
- `tethys-engine/src/stages/tectonics/rules.rs` (`retro_wedge` deposition, ceiling shape, water-fill, residual widening)
- `tethys-engine/src/stages/tectonics.rs` (default for `retro_arc_max_thickness_m`; code_version bump)
- `tethys-engine/tests/tectonics.rs`

**Approach:**
1. Per strip, sum the absorbed area and the ramp weights over its reached cells in row-major order, per KTD20.
2. Deposit by weight under the flattened ceiling.
3. Water-fill clipped area into the strip, then the front, in sorted (plate, cell) order, for up to three passes.
4. Send any residual to the widening share of `shortening_km`.
5. Apply everything after the cell loop.
6. Keep held codes 1, 2 and 5 as touches without stamps (KTD8).

**Execution note:** start with a rules unit test that integrates added thickness across strike on a synthetic margin, and check it against `T0 x delivered shortening` before tuning anything.

**Patterns to follow:** collision flux normalised by `zone_m / W`, with clipped share converted to widening, in `rules.rs`; per-front sums applied after the loop.

**Test scenarios:**
- On a synthetic margin at constant shortening, added crustal area summed over the front matches `T0 x delivered shortening x strike length` within 1 %, minus any residual sent to widening.
- On a margin whose shortening and wedge width vary along strike, with no cell clipping, the area deposited in each strip matches `T0 x` that strip's delivered shortening within 1 %.
- A front whose cells are all at their ceiling deposits nothing, and its whole area becomes widening share.
- A concave corner with a single-cell strip gets no thickness spike above its neighbours' ceiling.
- Thickness still falls monotonically from the arc side to the front, including across an embedded old terrane; restate `wedge_thickness_falls_from_the_arc_to_the_front_across_an_old_terrane` for the flattened inner half.
- A long-lived strong synthetic margin reaches 55-70 km over the wedge's inner half. A neutral margin gains no wedge thickness.
- Restate `a_shortening_margin_builds_a_thick_arc_root`, `shortening_grows_with_r`, `a_constant_shortening_margin_widens_its_belt` and `retro_arc_strain_and_thickness_grow_with_the_gain_at_16k` for area-based deposition.
- `criterion5_holds_across_seeds_and_sizes` passes with no stray cells on seeds 1-4.
- Re-measure `wedge_width_rises_with_accumulated_shortening_at_16k`, `review_seed_arc_and_belt_meet_without_a_saddle` and `young_retro_arc_belts_show_fold_ridges_in_height`. Un-ignore any that now pass, rewrite the reason strings of those that do not, and never loosen a bar.

**Verification:** tectonics tests pass; a render of `tectonics/thickness` shows broad interiors above 55 km behind long-lived shortening margins, while neutral arcs stay near 40-45 km.

### U17. Collision fold zoning

**Goal:** Young collision belts fold only in their outer foothills, with wide, continuous crests and a core without corrugation.

**Requirements:** R20, R6, R7, R17; KTD16, KTD17, KTD18.

**Dependencies:** U19.

**Files:**
- `tethys-engine/src/stages/tectonics/rules.rs` (write `belt_pos` and `belt_fill` at collision stamps)
- `tethys-engine/src/stages/tectonics/plates.rs` (new `Local` layers through transfer, composite and reset)
- `tethys-engine/src/stages/tectonics/history.rs` and `tethys-engine/src/stages/tectonics.rs` (outputs and `LayerSpec`s; code_version bump)
- `tethys-engine/src/stages/uplift.rs` (collision envelope in place of `EDGE_TAPER_M` and strain shaping; `collision_cover_ratio` and envelope parameters with range checks; zoned fold deviation in the rate; code_version bump)
- `tethys-engine/src/stages/uplift/structure.rs` (foothill-only layout for code 1; blend at 1/5 and 1/6 boundaries; bin width if KTD18 calls for it)
- `tethys-engine/src/stages/relief.rs` (strain gain 1 for collision cells; code_version bump)
- `tethys-engine/src/report.rs` (criterion 5 wavelength clause, if restated)
- `tethys-engine/tests/uplift_relief.rs`, `tethys-engine/tests/tectonics.rs`

**Approach:**
1. Write `belt_pos` and `belt_fill` at collision stamps and carry them with the plate, per KTD16.
2. In uplift, low-pass `belt_pos` and build `E(p)`.
3. Lay out collision folds from the foothill trains at `collision_cover_ratio` times cover, and scale by `E * belt_fill`, per KTD17.
4. Zone only the fold deviation in the uplift rate.
5. Blend fold rules over about 2 km at code-1 boundaries with codes 5 and 6.
6. Set relief's strain gain to 1 on collision cells.
7. Render `fold_relief` at a bin-centre and a mid-bin strike, and narrow the strike bins only if KTD18's condition holds.

**Execution note:** render the KTD18 bin-centre and mid-bin comparison before changing bin width, and record the result in the survey file.

**Patterns to follow:** `fold` strike written through the `Touch` stamp; `shortening_km` plumbing in `plates.rs`; `foothill_train` and `wedge_fold` in `structure.rs`; the ≤0.01 blend-step tests in `structure.rs`.

**Test scenarios:**
- Across a young collision belt at 32768 blocks on seed 1, fold relief is zero where `belt_pos` is below 0.4, and fold maxima sit in the outer band at a median spacing of 8-16 km. Restate `fold_trains_cross_collision_belts_at_fold_spacing`, replacing its 3.5-7.5 km bar.
- Restate `young_compressed_belts_show_fold_ridges_in_height` for ridges in the outer band only.
- A widened collision belt (1.5x zone) has `belt_pos` reaching 1 at its stamped code edge, and its fold envelope falls to zero there, not inside the strong band.
- Core uplift: mean `uplift_rate` over cells with `belt_pos` below 0.4 is within 5 % of its pre-U17 value at the same seed.
- At code 1/5 and 1/6 boundaries, `fold_relief` shows no step above the blend tolerance.
- Where two collision fronts of different width meet, the low-passed position shows no jump above tolerance.
- `fold_relief` stays zero-mean and within ±0.5 on a collision belt.
- Covers AE9: along a crest in the fold band, the domes separated by saddles are at least 20 km long.
- Restate `fold_wavelength_moves_the_uplift_belts`, `fold_wavelength_moves_the_fold_relief_maxima` and `foothill_wavelength_moves_only_the_foothill_folds` for the new rules.
- Range checks reject out-of-range `collision_cover_ratio` and envelope parameters.
- Criterion 5's wavelength clause still moves a non-empty set of fast-uplift cells.
- Re-measure `foothill_folds_are_spaced_wider_than_interior_folds`. Un-ignore it if it passes, otherwise rewrite its reason, and never loosen the bar.

**Verification:** uplift, relief and tectonics tests pass; renders of `uplift/fold_relief` and `relief/height` show folds only in collision foothills, with continuous crests.

### U20. Third survey, records and jar

**Goal:** Defaults are tuned after U17-U19, walk targets are re-located, records are updated and a jar is ready for the walk.

**Requirements:** R2, R20-R22; Success Criteria.

**Dependencies:** U17, U18, U19.

**Files:**
- `tethys-engine/src/report.rs` (statistics: collision fold-band spacing and relief; type-boundary correction jump; crust and surface on sustained-shortening interiors; a check that fails on any cell clamped at the build top)
- `tethys-cli/src/main.rs` (stat lines)
- `.planning/phases/02.1-terrain-quality-relief-shape-horizontal-scale-and-old-versus/02.1-SURVEY.md`
- `.planning/phases/02.1-terrain-quality-relief-shape-horizontal-scale-and-old-versus/02.1-MEASUREMENTS.md`
- `.planning/PROJECT.md`, `.planning/ROADMAP.md`
- Parameter defaults in the tectonics, uplift and relief stages as tuning requires

**Approach:**
1. Add the statistics, stating each filter in the report output.
2. Run the survey loop on the five survey seeds.
3. Tune these values:
   - `retro_arc_max_thickness_m` and `shortening_gain`, toward the R22 targets;
   - `collision_cover_ratio`, toward a 10-14 km fold-band median;
   - the envelope fractions, if renders call for it.
4. Stop tuning when every report check passes and the tallest survey peak is at or below y 960.
5. Re-locate AE9-AE11 and the earlier walk targets.
6. Re-measure time and peak memory.
7. Re-measure all 8 ignored tests, then un-ignore or rewrite each reason.
8. Record DEC entries for KTD16-KTD20 in PROJECT.md and add the ROADMAP Phase 02.1 criteria.
9. Build the mod jar.

**Test scenarios:**
- Report unit tests cover each new statistic on a hand-built grid, including its stated filter.
- The build-top check fails on a hand-built grid with one clamped cell and passes without it.

**Verification:**
- The survey file records renders, statistics and the re-located targets.
- The full suite passes at the tuned defaults.
- The jar's natives checksum matches `target/natives`.

---

## Verification Contract

| Gate | Command | Proves |
|---|---|---|
| Rust tests | `cargo test --release --workspace --locked` | U1-U7, U9-U19 scenarios and U20 report tests, including release-only 16k tests |
| Lints and determinism bans | `cargo clippy --workspace --all-targets --locked -- -D warnings` | no banned float or hash APIs in `tethys-engine` |
| Format | `cargo fmt --all -- --check` | formatting |
| ENG-08 locally | `cargo build --release --locked -p tethys-cli` then `bash .github/scripts/eng08-fixed-set.sh target/release/tethys <out> <manifest>` | the fixed set runs at the new defaults with the expected file count; CI compares six targets |
| Java and JNI | `./tethys-mod/gradlew -p tethys-mod test` | generator and native bridge tests at the new block-per-cell values |
| Visual proxy | `tethys render` of relief height, tectonics thickness, `cover_thickness`, `belt_pos` and `uplift/fold_relief` for the survey seeds | ridges, attached wedges, back-arc basins, age contrast, foothill-only collision folds and step-free type boundaries visible before the human walk |
| Report statistics | `tethys report` on the survey seeds | regime shares, wedge width against shortening, slope classes, peak heights, collision fold-band spacing and relief, type-boundary jumps and shortening-interior crust recorded in the survey file; no cell clamped at the build top |
| Mod jar | Docker natives build, then `./tethys-mod/gradlew -p tethys-mod build` | the jar carries natives built from the final engine (checksum matches `target/natives`) |

Human gate before the PR: the user walks AE9 and AE10 and views AE11 on seed 2444543505858278042 with the rebuilt jar and reviews the survey seeds in the viewer and in game (Success Criteria). The AE6 and AE7 walk on the U16 jar is done (2026-11-24).

---

## Definition of Done

- Every unit's test scenarios exist and pass; all Verification Contract gates pass locally, and CI's six-target hash comparison is green.
- Defaults are the tuned values from U20, and the survey file records renders, statistics, regime shares and re-walk coordinates.
- PROJECT.md and ROADMAP.md record DEC-P12-04's resolution, the restated D-12 and criterion 5, the shortening and age-form decisions, and decisions for KTD8-KTD20.
- All 8 tests ignored at U16 are re-measured after U17-U19: each one that passes is un-ignored, each one that still fails carries a current measured reason, and no bar is loosened.
- The two tests weakened during U8 tuning are restated against the new mechanisms rather than left tolerating exceptions: `retro_arc_folds_follow_their_belt_at_16k` (now checks folds against the belt's own trend) and `shortening_never_restamps_an_older_belt_at_16k` (now tolerates 3 cells on seed 2).
- A mod jar built from the final engine is ready for the user's walk.
- The measurements file records time and peak memory with the exact commands.
- No abandoned experiments remain in the diff: unused interpolants, dead parameters and scratch scripts are removed.
- The in-game re-walk is listed as the remaining human acceptance, not claimed as done.
