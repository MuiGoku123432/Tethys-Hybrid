# Findings: relief below the 400 m cell (Phase 02.4 / Phase 3 handoff)

**Question:** which methods can add walking-scale relief inside a 400 m cell, without real data, following simulated drainage, and evaluable per chunk? And what sets its amplitude?
**Date:** 2026-11-28. **Status:** first pass, ready for discuss-phase.

**Evidence tags:**
- **(M)** *measured this session* on the cached worlds (seeds 2444543505858278042 and 1, world tectonics 8, broad 11, region 10).
- **(S)** *read in source*: the paper, page or code was fetched and read.
- **(D)** *from abstracts or summaries* only.
- **(E)** *my estimate or judgement*.

Nothing was built. No third-party code is adopted.

## Short answer

- **No single published method fits.** The right design is two layers: Phase 3's recorded river network as vectors, then a procedural tributary network attached to it, with a hillslope profile on top. Slope-aligned structured noise is the cheap fallback.
- **Amplitude should not be a tuned number.** Hillslope relief follows from erosion rate, hillslope length and a critical slope (Roering 2007). Valley spacing follows from rock and soil properties (Perron 2009). Both inputs come out of Phase 3.
- **The same physics says land with zero erosion rate gets zero sub-cell relief.** So the sub-cell layer cannot fix land that has no uplift rate. The uplift-budget work has to come first.
- **Two cascade levels are enough.** Real first-order valleys are 30-320 m apart, which is 1-13 blocks at 25 m per block. Below about 4 blocks a valley is not representable (E).
- **Example-based and learned amplification are out** under DEC-A18, because they need real elevation data as input.
- **Order:** this layer needs Phase 3's drainage. Built before Phase 3 it would be noise by landform type and would be replaced.

## 0. Baseline that motivates this (M)

"Flat" = at most 5 m rise per 400 m cell (1 block in 16). Review seed / seed 1.

| Ground | Share of land | Share of flat land | Median relief across 80 blocks | Across 384 blocks |
|---|---|---|---|---|
| No orogeny code | 53% / 34% | 67% / 43% | 7 / 7 blocks | 23 / 25 |
| Rift | 18% / 26% | 18% / 31% | 8 / 8 | 34 / 30 |
| Collision | 9% / 15% | 8% / 15% | 10 / 11 | 52 / 53 |
| Arc | 7% / 12% | 3% / 7% | 20 / 17 | 122 / 97 |
| Retro-arc | 11% / 12% | 3% / 4% | 34 / 30 | 125 / 115 |

- Platform plateaus (strength 0.5 or more) are 3.2% / 1.2% of land at about 1.5 km and exactly as flat as other no-orogeny land.
- `uplift.rs` returns rate 0, plain rock and no fabric for cells with no orogeny code (S). On the world path `uplift_rate` is computed and discarded (S).
- Every 16 x 16 block patch is one interpolated cell. A 12-chunk view radius is about 12 cells (E).

## 1. What the method must satisfy in Tethys

| # | Constraint | Source |
|---|---|---|
| 1 | No real datasets as inputs or shipped assets | DEC-A18 |
| 2 | Sub-cell valleys drain into the resolved channels; no new pits | WAT-04, Phase 3 |
| 3 | One function for game, viewer and distant-terrain reads | DEC-06, FWG |
| 4 | Evaluable per chunk from stored layers plus a bounded halo | region builder, chunk fill |
| 5 | Byte-identical on six targets (`libm`, fixed order) | ENG-08 |
| 6 | Coarse reads stay consistent: the detail must average to about zero over a cell | LOD reads (E) |
| 7 | Knows processes, never landform names | emergence rule |

## 2. Candidates

| Method | Idea | Real data? | Follows drainage? | Per-point? | Verdict |
|---|---|---|---|---|---|
| **Multi-scale erosion** (Schott et al. 2024) | Alternate stream-power erosion, thermal erosion and deposition with x2 upsampling (S, README); GPU compute shaders, MIT code (S) | No | Yes, by simulation (D) | No: whole grid | **Option for regions**, not for chunks. Paper body not read; only abstract and README. |
| **Hydrology-first construction** (Génevaux et al. 2013) | Grow a river graph, build Voronoi watersheds, then blend terrain and river primitives in a construction tree; the result is a continuous function h(p) (S) | No | Yes: the network is the skeleton (S) | Yes, analytic (S) | **Borrow the representation.** It builds its own network from a sketch; Tethys already has one from Phase 3. |
| **Dendry** (Gaillard et al. 2019) | Locally computable distance to an implicit branching tree; level 0 connects key-points toward the lowest value of a control function, finer levels attach to the nearest coarser segment (S) | No | Partly: follows the control function, has no drainage area (S) | Yes: 5 x 5 cells per level (S) | **Best fit for the tributary layer**, with level 0 replaced by the recorded network (E). |
| **Slope-aligned structured noise** (Grenier et al. 2024) | Phasor-type noise oriented by the gradient of the smoothed input, cascaded (second level about 3 times the frequency, amplitude 0.2 of the first); amplitude map from distance to rivers found by a drainage-area threshold (S) | No | Weakly: between fBm and simulation on their breaching metric; no connected network (S) | Yes, GPU real time (S) | **Fallback and texture layer** for steep slopes. |
| **Erosion filter** (Johansen 2026; after Clay John and Fewes) | Gully stripes along the gradient, in cells with their own pivots, octaves branching off earlier ones; needs height and gradient (S) | No | No: the author says it cannot make real river networks and streaks can stop mid-slope (S) | Yes (S) | Same class as Grenier. Code is MPL 2.0, so reference only (E). |
| **Sparse or learned amplification** (Guérin 2016, Argudo 2019, GAN and diffusion methods) | Detail from dictionaries or models built on real elevation data (D) | **Yes** | Weak flow consistency (S, noted in the Dendry paper) | Varies | **Excluded by DEC-A18.** |
| **Implicit 3D features** (Paris et al. 2019) | Construction trees of implicit primitives add cliffs, overhangs, arches, slot canyons and hoodoos to a heightfield (D) | No | n/a | Yes | **Phase 5**, with strata. Not a fix for flatness. |

Notes on the three useful ones:

- **Dendry** (S): control function sampled at level 0 only; each level halves the cell size; 1-6 levels; segments become splines; height comes from distance to the tree with a slope that depends on the control value. On their drainage test, depressions covered 0.8% of the surface, against 35.9% for multifractal noise, 24.5% for ridged noise and 3.3% for a real 30 km Alpine tile. Reported cost is about ten seconds for 512 x 512 on four cores. Stated limits: fixed branch density from the regular grid, and local minima in the control function still make pits.
- **Grenier** (S): the detail is added on top of the input, so the coarse shape is kept. Stated limits: linear patterns on near-flat ground, no global river network, heightfield only.
- **Génevaux** (S): flow from an area power law, Rosgen river types pick the channel cross-section, about 50 terrain primitives per watershed cell, a few seconds for several hundred km2. Stated limits: only fluvially eroded terrain, the network only grows upstream, large mountains with articulated valleys are hard.

## 3. What sets the amplitude

**Hillslope relief (Roering, Perron and Kirchner 2007, equations as restated in Grieve et al. 2016) (S):**

- Flux law: `qs = K S / (1 - (S/Sc)^2)`. As slope nears the critical gradient `Sc`, flux runs away (landsliding).
- `E* = 2 E LH (rho_r/rho_s) / (K Sc)` and `R* = R / (Sc LH)`, with `E` erosion rate, `LH` hillslope length, `R` hilltop-to-channel relief.
- Steady state: `R* = (1/E*) [ sqrt(1 + E*^2) - ln( (1 + sqrt(1 + E*^2)) / 2 ) - 1 ]`.
- Low erosion rate: relief grows in proportion to erosion rate (`R` about `E LH^2 (rho_r/rho_s) / (2K)`, my expansion (E)). High erosion rate: slopes go planar at `Sc` and relief stops growing at about `Sc LH`.
- `Sc` in the cited landscapes: 0.57 to 1.2.

**Valley spacing (Perron, Kirchner and Dietrich 2009) (S):**

- `Lc = (D/K)^(1/(2m+1))`, the length where soil creep and stream incision are equally fast. First-order valley spacing is 6.4 to 12.7 times `Lc`.
- Measured spacing at five sites: 30, 54, 128, 163 and 321 m.
- Small Péclet number (creep wins): smooth slopes with no valleys. Large: branching valleys.

**What this means for Tethys (E):**

| Quantity | Comes from | Effect |
|---|---|---|
| Erosion rate `E` | Phase 3 (equals uplift rate at steady state) | Zero rate gives zero sub-cell relief. This is why flat, non-uplifting land stays flat at every scale. |
| Hillslope length `LH`, valley spacing | `erodibility` layer (and climate in Phase 4) | Soft rock: close valleys, short slopes. Hard rock: wide spacing, taller slopes. |
| Critical slope `Sc` | rock type | Caps relief at about `Sc LH`. |
| Orientation | `fabric` and fold direction | Valleys follow the grain in fold belts. |

At 25 m per block across and 5 m per block up, a real 0.8 gradient is 4 blocks up per block along. Steep bedrock slopes become walls, so the in-game slope needs its own cap (E, to decide).

Worked example from the steady-state curve (E; the soil transport coefficient of 0.005 m2/yr and a density ratio of 2 are my assumptions): `LH` 100 m, `Sc` 0.8. At 5 m/Myr the relief is about 10 m (2 blocks); at 20 m/Myr about 30 m (6 blocks); at 200 m/Myr it saturates near 67 m (13 blocks).

## 4. Recommended design (E)

1. **Skeleton:** Phase 3 stores its river network as vectors with bed height, water level and drainage area. COL-05 already needs this.
2. **Tributaries:** a Dendry-style tree whose level 0 is the recorded network, with two finer levels at about 200 m and 100 m spacing. Spacing varies with `erodibility`.
3. **Surface:** height = channel height at the nearest tree point + hillslope profile over the distance to it, using the Roering curve with Phase 3's erosion rate. A zero-mean correction per cell keeps coarse reads consistent.
4. **Flats stay flat on purpose:** floodplains, lake beds and coastal plains get no tributaries (zero erosion rate or deposition).
5. **Texture:** slope-aligned noise (Grenier type) only on steep bedrock slopes, amplitude tied to slope.
6. **Optional:** a x2 simulated refinement of regions to 200 m (Schott type, on the CPU) if the erosion-preview experiment shows it is worth 4 times the cells.

Rejected as the main route: generic noise by landform type (conflicts with the vision's "noise is a tool, not the explanation"), and anything trained or sampled from real terrain.

## 5. Open questions for discuss-phase

1. Does "relief inside a 400 m cell" move out of Phase 02.4 to follow Phase 3?
2. Is an interim, throwaway detail layer wanted before Phase 3 (slope-aligned noise on today's heights)?
3. In-game slope cap at 5 times vertical exaggeration: where, and does it differ by rock?
4. Region refinement to 200 m: decide after the erosion-preview experiment.
5. Cost budget per chunk for the sub-cell function. Dendry's published timing implies tens of milliseconds per chunk single-threaded before any caching (E, from 10 s per 512 x 512 on four cores).
6. Schott 2024 paper body still to read (resolutions, timings, how scales stay consistent).

## Sources

- Galin et al. (2019). *A Review of Digital Terrain Modeling.* CGF 38(2). doi:10.1111/cgf.13657
- Génevaux et al. (2013). *Terrain Generation Using Procedural Models Based on Hydrology.* ACM TOG 32(4). https://www.cs.purdue.edu/homes/bbenes/papers/Genevaux13ToG.pdf
- Gaillard et al. (2019). *Dendry: A Procedural Model for Dendritic Patterns.* I3D '19. https://www.cs.purdue.edu/cgvlab/www/resources/papers/Gaillard-2019-Dendry_A_Procedural_Model_for_Dendritic_Patterns.pdf
- Grenier, Guérin, Galin, Sauvage (2024). *Real-time Terrain Enhancement with Controlled Procedural Patterns.* CGF 43(1). https://diglib.eg.org/bitstream/handle/10.1111/cgf14992/v43i1_05_cgf14992.pdf
- Schott, Galin, Guérin, Peytavie, Paris (2024). *Terrain Amplification using Multi-scale Erosion.* ACM TOG 43(4). https://hal.science/hal-04565030 ; code https://github.com/H-Schott/MultiScaleErosion
- Johansen (2026). *Fast and Gorgeous Erosion Filter.* https://blog.runevision.com/2026/03/
- Paris et al. (2019). *Terrain Amplification with Implicit 3D Features.* ACM TOG 38(5). https://hal.archives-ouvertes.fr/hal-02273097
- Perron, Kirchner, Dietrich (2009). *Formation of evenly spaced ridges and valleys.* Nature 460. https://planetarygeoscience.uchicago.edu/doc/Perron_et_al_2009.pdf
- Roering, Perron, Kirchner (2007). *Functional relationships between denudation and hillslope form and relief.* EPSL. Equations read in Grieve et al. (2016), Earth Surf. Dynam. 4, 309. https://nora.nerc.ac.uk/id/eprint/514218/1/esurf-4-309-2016.pdf
- Tethys repo: `tethys-engine/src/stages/uplift.rs`, `relief.rs`, `broad.rs`, `column.rs`; `.planning/ROADMAP.md` (Phase 02.4, Phase 3); `.planning/research/phase-3-erosion-sources.md`.
