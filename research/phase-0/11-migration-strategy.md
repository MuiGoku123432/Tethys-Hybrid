# Recommended incremental migration strategy

A **[PROPOSAL]** for owner review. Nothing here has been started, and no production algorithm changes
until the review is done. It follows the recommendations in `06-architecture-alternatives.md` and departs
from DESIGN.md §10 where the Phase 0 evidence says to.

## Principles

1. **Couple what exists before inventing.** The erosion solver, flexure, thin sheet, mantle and plumes are
   built and tested. The missing thing is time coupling and contracts.
2. **Every step ends in something the owner can look at**, in Studio or in game. The record shows every
   past pivot came from looking, never from a metric.
3. **One legacy profile, frozen.** New work goes behind a new profile; old worlds keep their bytes.
4. **Deterministic CPU reference first.** Nothing learned enters the canonical path.
5. **Each step is reversible** and leaves the gate green.

## How this differs from DESIGN.md §10

| DESIGN.md | This strategy | Reason |
|---|---|---|
| M1 builds a toy solver on a synthetic basin | S1 wires the existing solver into the real world | The solver and its analytic tests already exist |
| M3b builds a hierarchy with land-crossing interfaces | S5 tiles ocean-separated macroregions | Exact catchments, unbounded land and bounded dependency cannot all hold |
| M3 applies a topology-aware warp | Scale is set in simulation units | Avoids reconciliation; warp kept as an experiment |
| M5 trains an erosion FNO in PhysicsNeMo | Not on the path | Measured: no bottleneck to remove; determinism and export fail |
| Viewer extended late | Studio slice early (S2) | Later steps need it to be judged at all |
| LOD via Voxy | Distant Horizons | Voxy has no generator API |

## Steps

### S0. Preserve and correct (small)

- Record the baseline: `02-baseline/` fixtures, commands and images.
- Fix CI: trigger on the working branch; run the gate's tests and lints.
- Correct DESIGN.md §2 and the README against the audits (scale, height, layout, JNI surface, existing solvers).
- Owner decisions that block everything else: `12-open-questions.md` Q1 to Q5.
- Name the legacy configuration and freeze its pins.

Exit: green gate on CI for this branch; an agreed baseline; a corrected design.

### S1. Rivers and lakes on today's world (the existing Phase 3, DESIGN M1)

- Run `erosion.rs` in the broad pass, where non-local decisions already live.
- Add the basin-graph router, depression hierarchy with lakes, erosion–deposition and hillslope diffusion.
- Emit a drainage graph and lake table as new cached artefacts; regions receive channel anchors from the parent.
- Add the missing metrics to `report`: water reaches a valid sink, lake spill correctness, sediment budget.

Exit: DESIGN §9 fixtures for tilted plane, depression with spill and sediment budget pass; a
mountain-to-coast watershed is visible in the 2D viewer on the fixture seeds.

Why first: it is the smallest change that produces the vision's central feature, and it leaves the
tectonic history bytes alone.

### S2. Studio vertical slice (parallel with S1)

- Engine bake-off, then the slice in `09-studio/vertical-slice-prototype.md`: seed, continental view,
  seamless zoom, first person on block terrain, scripted agent flight.
- Needs no engine changes; one tile is nine existing LOD calls.
- Add the sampler conformance test: golden chunks compared between Studio and the mod.

Exit: the slice's acceptance criteria. From here on, every step is reviewed in Studio.

### S3. Keys, formats and the sampler contract

- Per-stage content-addressed keys; checksum and time axis in a new `.tmap` header version.
- Replace the `(surface_y, water_y, material)` column contract with a versioned sampler: height, material
  column, water surface, flow vector, climate and habitat.
- One shared sampler crate used by JNI, CLI and Studio.

Exit: a parameter edit in Studio rebuilds only what depends on it; an old save still opens under the
legacy profile.

### S4. Playable geography (DESIGN M3 and M3c)

- Deterministic refinement from 400 m cells to blocks, bound to the parent's channel anchors.
- Gameplay water: continuous profiles, level lakes, falls from lithology steps and hanging valleys,
  quantised to blocks last.
- Mod: truthful noise router, vanilla surface pass, water at engine heights with a Tethys-owned current
  field; Distant Horizons provider updated.
- First in-game tests of the two water hazards (source creation at corners, altitude freezing).
- Compatibility slice: vanilla, then Regions Unexplored, on a dedicated server with pinned jars.

Exit: a headwater-to-sea walk in game on a fixture seed, with a highland lake, an outlet and a fall.

### S5. More than one macroregion (DESIGN M3b, reduced)

- L0 scaffold: coordinate-only ocean floor, macroregion outlines, islands and hotspot chains in the gaps.
- Tile macroregions; sparse, budgeted region store replaces whole-world arrays.
- Seam tests: both visit orders, restart, parallel jobs, cold and warm cache.

Exit: sail from one macroregion's continent to another's with no visible edge; seam tests pass.

### S6. Coupled evolution (DESIGN M2)

Entered only after a small-domain experiment answers where the surface lives under moving plates and what
replaces the nominal clock.

- Physical clock in the history driver; surface and sediment carried through it.
- Flexure per load increment; thin sheet as the default belt body with a wedge front; stream power with
  deposition inside the loop; simple orographic rain.
- Replaces `relief.rs` and the `relax` and `cover` proxies.

Exit: DESIGN §9 arc, collision and uplift-versus-incision fixtures; blind comparison against S4 terrain
on unseen seeds.

### S7. Depth, in slices

Each is independent and can be dropped: steady-state closed-basin water and salinity; marine deposition
and sea-level change; glacial stream power; habitat rules for marsh and mangrove; volcano edifices and
subsidence. Barriers, beaches and marsh geometry are habitat and local-model work, not part of the
geological clock.

### Research lane (never on the critical path)

`07-ai/experimental-training-plan.md`: a bit-exact inference kernel check, then deterministic learned
refinement, then diffusion, each behind a kill criterion. Starts only after S4 gives a deterministic
refinement to beat, and only if the data questions (Q9, Q10) are settled.

## Order and dependencies

```mermaid
flowchart LR
  S0[S0 preserve and correct] --> S1[S1 rivers and lakes]
  S0 --> S2[S2 Studio slice]
  S1 --> S3[S3 keys, formats, sampler]
  S2 --> S3
  S3 --> S4[S4 playable geography]
  S4 --> S5[S5 macroregions]
  S4 --> S6[S6 coupled evolution]
  S5 --> S7[S7 depth slices]
  S6 --> S7
  S4 -.-> R[Research lane]
```

S5 and S6 are independent of each other; the owner can order them by which matters more, sailing between
continents or geological depth.

## What would change this strategy

- The owner requires landmasses larger than a macroregion: S5 needs a bounded parent solve first.
- The symmetry check for playable units fails: the warp returns to the critical path in S4.
- The Studio bake-off favours Bevy: S2 changes frontend, nothing else moves.
- In-game water proves unstable: S4 needs a custom directional fluid.
