# Proposed architectural alternatives and trade-offs

Everything in this document is a **[PROPOSAL]** unless tagged otherwise. Each decision lists the
alternatives, what the Phase 0 evidence says, a recommendation and what would overturn it. Evidence lives
in the track reports; section references point there.

Scale used throughout, from code, not the README: 25 m per block horizontally, 16-block (400 m) cells,
5 m per block vertically, Y −512..2031, default world 196,608 blocks wide (about 4,900 km).

## A. World layout: how "effectively infinite" is built

| Option | What it is | For | Against |
|---|---|---|---|
| A1. Single finite world | Today's product | Exists, tested | No second continent to sail to beyond the edge; contradicts the vision |
| A2. Tiled macroregions with ocean between | The plane is tiled with macroregions, each a finite world like today's, joined through a coordinate-only L0 ocean floor with islands and hotspot chains in the gaps | Reuses nearly everything; exact determinism; sea level is a boundary both sides know independently | Continents never span a macroregion; gap width and seam latency are open |
| A3. Hierarchical regions with land-crossing boundaries | DESIGN §3's target | Unbounded land | With erosion, a land cell depends on its whole connected landmass. Unbounded land, exact catchments and bounded dependency cannot all hold. No tile-exact method for time-stepped erosion was found in the literature. Rejected twice in the project record (DEC-02, DEC-P22-01), though never prototyped |

**Recommendation: A2**, with irregular hashed macroregion outlines so the tiling is not visible.
Minecraft's border allows about 305 macroregions per axis at the default width (roughly 93,000 in total),
so nothing about the vision requires A3. Treat A3 as a later research item entered only through "a bigger
macroregion", which is the bounded parent solve the engine already performs under its broad pass.

Would overturn it: a prototype showing the ocean gaps read as a visible grid from a boat, or an owner
requirement for landmasses larger than one macroregion.

Evidence: `04-literature/infinite-hierarchical-regions.md` §3, §5, §6; `01-existing-architecture/history-and-decisions.md` §0.3.

## B. Coupling: where erosion lives

| Option | What it is | For | Against |
|---|---|---|---|
| B1. Erode after the history | Run `erosion.rs` on the present-day surface (existing Phase 3 plan) | Smallest step; no change to history bytes | Antecedent rivers, drainage capture, foreland basins and ancient worn ranges cannot emerge; the vision's "geological history before terrain" is not met |
| B2. Erosion inside the history (F1) | Surface, sediment and flexure step with the tectonic clock | What the literature does without 3D Stokes; judged "better in principle" in the record (DEC-P25-40) | Needs a physical clock, a home for the surface under moving plates, and it moves every world's bytes. In-loop pin-back to tectonic bodies failed three times |
| B3. Full thermomechanical reference (F2/F3) | LaMEM or ASPECT in the loop or as surrogate teacher | Highest fidelity | Published 3D costs are hundreds of core-hours per run; force-balanced plates already failed here (DEC-P25-04) |

**Recommendation: B1 first as M1, then B2 as M2**, in that order. B1 delivers rivers and lakes on today's
world and exercises the whole downstream chain (gameplay water, Studio, the mod). B2 then replaces the
relief stage with an evolved surface. Do not start B2 until the two hard questions are answered by a small
experiment: does the surface live on plate rasters or on a remapped fixed grid, and what replaces the
nominal clock.

Minimum F1 model, from the geodynamics track: prescribed kinematics; mass-conserving thickening with a
strength cap (existing sheet); an asymmetric wedge front (missing); flexure per load increment (existing
solver); stream power with deposition inside the loop (missing); linear-cost orographic rain (missing);
rule-based arcs and hotspots.

Evidence: `04-literature/geodynamics-and-tectonics.md`; `01-existing-architecture/engine-stages.md` §1.

## C. Surface-process reference operators

**Recommendation**, from `04-literature/surface-hydrology-coast-climate.md`:

- Routing: D8 with the basin-graph router (Cordonnier, Bovy and Braun 2019).
- Lakes: depression hierarchy with Fill–Spill–Merge; steady-state water balance per basin, not a
  time-stepped ODE, since lakes respond in centuries.
- Incision: the existing implicit Braun–Willett solver.
- Sediment: Hergarten 2020 direct erosion–deposition solver.
- Hillslopes: ADI diffusion plus the existing slope limiter.
- Later: glacial stream power, simple orographic precipitation, marine diffusion.

Trade-offs to accept knowingly:

- These linear-time solvers assume a slope exponent n = 1 and a single receiver per cell. Deltas with
  true distributaries need a separate local model, not the main solver.
- The implicit scheme smears transient knickpoints. Waterfalls would come from lithology steps and hanging
  valleys, not from migrating knickpoints.
- All reference implementations are GPL-3.0. Implement from the papers; run the GPL tools only offline, as
  separate programs, for validation.

## D. Scale: warp afterwards or simulate in playable units

| Option | For | Against |
|---|---|---|
| D1. Simulate in physical units, then apply a topology-aware warp (DESIGN §7.1) | Keeps a "true" scientific source | Warp breaks hydrology and needs reconciliation; conformal warps cannot shrink an interior more than its surroundings; large new subsystem |
| D2. Simulate directly in playable units | Stream power has no intrinsic length, so uniform compression is an exact symmetry; no reconciliation step; matches the existing lateral scale factor decision (DEC-P25-39) | Slope thresholds, diffusion and valley spacing do not rescale and must be set in blocks; the symmetry argument is one track's derivation and is unchecked |

**Recommendation: D2**, with art direction expressed as units, scaffold priors, a monotone vertical curve
and feature-width envelopes. Keep D1 as a gated experiment only.

Would overturn it: a small numerical check showing the claimed symmetry fails in the presence of
deposition or flexure.

Evidence: `04-literature/artistic-compression-and-scale.md`.

## E. Refinement from 400 m cells to blocks

The gap is 16 blocks per cell, not the hundreds an Earth-scale reading suggests.

| Option | For | Against |
|---|---|---|
| E1. Deterministic amplification bound to coarse river anchors (Dendry-style branching, multi-scale erosion) | Deterministic on CPU; honours hard constraints by construction | Must be built; Schott 2024's timings could not be verified |
| E2. Deterministic learned refinement (conv network with halos) | Could add realistic texture | Bit-exact inference across x86-64 and ARM64 is unproven; needs training data, which DEC-A18 forbids as input |
| E3. Conditional diffusion | Best published realism | Published model conditions at 7.7 or 23 km per pixel with no river or lake input; needs a new model; recipe needs 18–24 GB; training data includes non-commercial sources; cross-device determinism not addressed |

**Recommendation: E1 as the product path.** E2 and E3 stay as gated offline experiments
(`07-ai/experimental-training-plan.md`).

## F. Neural surrogates

Measured on this machine (`07-ai/ai-feasibility-assessment.md`): flow routing is 56–86% of the numerical
step, the design keeps routing numerical, and the erosion solve a surrogate would replace is already as
fast as the GPU FNO. A zero-cost surrogate would give at most about 1.6×. On one CPU thread the FNO is
about ten times slower than the whole numerical step. No tested model produced bitwise-identical output
across thread counts.

**Recommendation: no neural operator on the critical path.** Drop the surface FNO as the first AI pilot.
The only candidates with a real cost to remove are ice flow and 3D deformation, and neither has a
numerical reference in Tethys yet. PhysicsNeMo adds nothing a plain PyTorch setup lacks at this scale.

## G. Minecraft generator architecture

| Option | For | Against |
|---|---|---|
| G1. Fully custom `ChunkGenerator` | Total control | Lithostitched, TerraBlender and Blueprint test for `NoiseBasedChunkGenerator`; every biome library is lost |
| G2. Vanilla noise fill with a Rust density function | Whole vanilla pipeline works | One global fluid level; cannot place water at elevation |
| G3. `NoiseBasedChunkGenerator` subclass with direct Rust fill and a truthful noise router | Biome libraries, surface rules, structures and `/locate` work; water at any height | Far reads of the router must either block or answer provisionally |

**Recommendation: G3**, which is today's structure with the zero router and empty surface pass filled in.
Water baseline: vanilla water at engine heights, pre-placed flowing lips and falling columns, and a
Tethys-owned per-chunk current field. Streams Reflowing stays an optional presentation adapter. LOD goes
through Distant Horizons, not Voxy.

Evidence: `08-minecraft/minecraft-ecosystem-compatibility.md`. Nothing there was tested in game.

## H. Tethys Studio frontend

| Option | Score (of 5) | Note |
|---|---|---|
| H1. wgpu terrain renderer inside the existing eframe app | 4.15 | In-process with the engine; keeps egui panels and `serve` |
| H2. Bevy | 3.92 | Terrain crates stale; egui version pin conflict; quarterly breaking releases |
| H3. Godot with Voxel Tools | 2.77 | Blocky LOD unfinished; `--headless` disables rendering; MPL-2.0 bindings |

**Recommendation: H1 by default, confirmed by a short bake-off against H2** on a fixed dataset and task.
The lead is inside scoring noise. No candidate streams continental-to-block terrain out of the box, so the
terrain core is custom work in every option; keep it in an engine-agnostic crate so the choice stays
reversible.

Evidence: `09-studio/rendering-architecture-evaluation.md`, `09-studio/vertical-slice-prototype.md` §8.

## I. Cache and save identity

**Recommendation:** replace the single world key with per-stage content-addressed keys (parameter-subset
hash plus upstream hashes), extending the pattern region keys already use. This one change serves three
needs at once: Studio's live parameter editing, DESIGN §8.1's boundary and parent hashes, and letting an
old save keep its backend. Add a checksum to `.tmap` at the same time.

## J. What the alternatives add up to

The recommended set (A2, B1 then B2, C, D2, E1, no surrogate on the critical path, G3, H1, I) is
noticeably more conservative than DESIGN.md. It keeps the vision's outcomes and drops or defers four of
the design's mechanisms: land-crossing region boundaries, the post-simulation warp, the erosion surrogate
and PhysicsNeMo.
