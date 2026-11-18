# Findings: an existing Rust world engine (or something close)

**Brief:** `2026-11-17-rust-world-engine-search.md`. **Date:** 2026-11-17. **Status:** first pass, ready for review.

**Evidence tags** (used on every claim below):
- **(S)** *read in source*: I cloned the repo and read the code or licence file. Clones were shallow, read-only, and nothing was built or run.
- **(D)** *from docs*: README, docs site, crates.io/PyPI metadata, or the paper.
- **(M)** *measured*: none yet. Running third-party code needs your approval; see "Next step".
- **(E)** *my estimate*: reasoning, not evidence.

"Last activity" means the date of the newest commit on the default branch at clone time (S), unless marked otherwise.

## Short answer

Nothing can be adopted whole. No candidate is both permissively licensed and meets must-haves 2 + 3 + 4 together: bounded coast-draining domain, implicit stream power, and lakes that are kept and recorded.

- The two projects closest to what Tethys needs are both **GPL-3**: **fastscapelib** (C++) and **Veloren's worldgen** (Rust). They are design references only.
- The permissive pieces each cover a slice:
  - **oxscape** (Rust, MIT/Apache): implicit erosion core, flow ordering, parallel priority-flood
  - **Landlab** (Python, MIT): lake mapping, sediment, strata
  - **fastlem** (Rust, MPL-2.0): fast steady-state solver with arbitrary outlets and per-cell erodibility

Recommendation: build on **oxscape + Landlab ports + paper implementations** (details below).

## 1. Comparison table

Must-haves: **1** deterministic, **2** bounded domain draining to its own coast, **3** real implicit erosion, **4** lakes kept and recorded, **5** headless and fast enough (~1M cells < 30 s), **6** mod-compatible licence.
✓ = met, ~ = partial or cheap to add, ✗ = not met, ? = unknown.

| Candidate | Lang | Licence | Last activity | 1 | 2 | 3 | 4 | 5 | 6 | Strong pluses | Speed @ ~1M cells | Verdict |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **oxscape** ([codeberg.org/feefladder/oxscape](https://codeberg.org/feefladder/oxscape/)) | Rust | MIT OR Apache-2.0 (S) | 2026-11-13 | ~ | ~ | ✓ | ✗ | ~ | ✓ | tests incl. proptests, TUI + WASM viewer, D8 + D∞ multi-flow, rayon (S) | not stated | **Borrow pieces** (depend on or vendor crates) |
| **fastlem** ([github.com/TadaTeruki/fastlem](https://github.com/TadaTeruki/fastlem)) | Rust | MPL-2.0 (S) | 2025-01-15 | ~ | ✓ | ~ | ✗ | ~ | ✓ | per-site erodibility, max-slope (talus) limit, Voronoi graph, web simulator (S/D) | not stated | **Borrow pieces / reference** |
| **Veloren `world/src/sim`** ([gitlab.com/veloren/veloren](https://gitlab.com/veloren/veloren), GitHub mirror) | Rust | GPL-3.0 (S) | 2026-11-10 | ~ | ✓ | ✓ | ✓ | ✗ | ✗ | sediment transport, ADI hillslope diffusion, per-cell kf/kd (rock), soil production, rayon (S) | **10–30 min** for a 1024² map (D) | **Reference only** |
| **fastscapelib** ([github.com/fastscape-lem/fastscapelib](https://github.com/fastscape-lem/fastscapelib)) | C++ (+Py) | GPL-3.0 (S) | 2025-06-25 | ? | ✓ | ✓ | ✓ | ✓? | ✗ | Cordonnier 2019 MST sink resolver, ADI diffusion, raster/trimesh/HEALPix grids, flow snapshots, benchmark suite, tests (S) | benchmarks exist, not run | **Reference only** (closest design) |
| **Landlab** ([github.com/landlab/landlab](https://github.com/landlab/landlab)) | Python/Cython | MIT (S) | 2026-11-17 | ? | ✓ | ✓ | ✓ | ✗ | ✓ | SPACE sediment eroder, Lithology/LithoLayers strata, many components, tests (S/D) | slow (Python) (E) | **Borrow pieces** (port algorithms) |
| **StreamPowerErosion**, Schott et al. 2023 ([github.com/H-Schott/StreamPowerErosion](https://github.com/H-Schott/StreamPowerErosion)) | C++/GLSL | MIT (S) | 2026-09-17 | ? | ~ | ~ | ✗ | ✗ | ✓ | uplift-map authoring, hillslope + debris modes (S) | interactive on GPU (D) | **Reference only** (GPU-only; portable algorithm) |
| **Badlands / goSPL** ([github.com/badlands-model/badlands](https://github.com/badlands-model/badlands)) | Python/Fortran | GPL-3 LICENSE file (S); PyPI says LGPL-3 (D); goSPL GPL-3 (D) | 2026-05-01 | ? | ✓ | ✓ | ? | ✗ | ✗ | sea-level change, marine sediment, orographic rain, erodibility layers, stratigraphy (D) | not stated | **Reference only** |
| **WhiteboxTools** ([github.com/jblindsay/whitebox-tools](https://github.com/jblindsay/whitebox-tools)) + oxigeo-algorithms, hydro-analysis | Rust | MIT (S); oxigeo Apache-2.0 (S); hydro-analysis MIT (S) | 2026-05-26 / 2026-08-18 / 2026-09-25 | ✓? | ~ | ✗ | ~ | ✓ | depression fill (Wang & Liu, Planchon & Darboux), least-cost breaching, D8/D∞, watersheds (S/D) | not stated | **Borrow pieces** (hydrology utilities only) |
| **RichDEM / Barnes reference code** ([github.com/r-barnes/richdem](https://github.com/r-barnes/richdem)) | C++ | GPL-3 (S); Barnes2013-Depressions has no licence file and vendors richdem (S) | 2024-06-23 | ✓ | ✓ | ✗ | ✓ | ✓ | priority-flood with watershed labels, parallel variants (D) | fast (D, paper benchmarks) | **Reference only** (the paper's pseudocode is ~20 lines (D)) |
| **WorldEngine** ([github.com/Mindwerks/worldengine](https://github.com/Mindwerks/worldengine)) | Python | MIT (S); plates via platec (LGPL C++) (S) | 2026-11-16 | ? | ✗ | ✗ | ~ | ✗ | ✓ | temperature/precipitation/humidity/biome stages (S) | not stated | **Reference only** |
| **vnovak404/worldgen** (already reviewed; `~/repos/mine/rustApps/worldgen-reference/`) | Rust | README says MIT, no LICENSE file | 2026-02 | ✓ | ✗ | ✗ | ✗ | ✓ | viewer pattern, `Grid<T>`, splitmix, stage timings, orographic lift (S, brainstorm note) | not stated | **Borrow pieces** (viewer and conventions) |
| **Portolan** | Java (mod) | closed alpha | n/a | ? | ✓ | ✓ | ✓ | ? | ✗ | the full nine-stage pipeline (from your origin note) | n/a | **Reference only** (pipeline shape) |

**Excluded on sight:** generic terrain crates such as `proof-engine`, `symbios-ground` and `terr`. Going by their crate pages and descriptions only, not read in source (D), they are noise, thermal or droplet-style erosion with no drainage network. That hits the "only per-point noise" disqualifier, or gives erosion without drainage guarantees.

### Notes behind the ticks

**oxscape** (the best permissive Rust find)
- Workspace of 9 crates, ~15k lines, edition 2024, `unsafe_code = "forbid"` (S).
- `oxscape_erode` implements an implicit stream-incision law. Each step: recompute flow order, accumulate, uplift, then a Newton solve per cell from the base level upward, so n ≠ 1 works (S).
- Cells are processed in "contour" levels in parallel. The crate docs call this "an almost-direct port of Barnes", i.e. Barnes' parallel fluvial-incision scheme, adding multiple flow directions (S).
- Hydrology:
  - Has a Wei 2018 priority-flood and a tiled parallel depression fill (S).
  - Both use epsilon filling, so depressions are removed rather than recorded as lakes (S).
  - The erosion loop never calls the fill. Interior pits just act as sinks, so there's no lake routing (S).
- Boundaries: base level is the grid edge (`add_uplift` skips edge cells) (S). There is no coast mask in the erosion path, though the tiled fill has a nodata option (S).
- Determinism: examples use seeded ChaCha20 (S). It calls platform `powf` (S), which is a cross-machine risk (see Gaps).
- Activity: crates published 2025-12-31 (D, crates.io), still ~0.x, very few downloads (D). Looks like a single maintainer: an adoption risk.

**fastlem**
- Implements Steer 2021's analytical "Salève" model (D, README) as a fixed-point iteration (S):
  - Elevation = outlet height + uplift × response time, with response time integrated along the stream tree.
  - Iterates until no elevation changes.
- Any site can be an outlet, so a coast mask is native (S). Erodibility is per site (S).
- Lakes: tree roots not connected to an outlet are found and their flow is flipped toward the outlet via a ridge-ordered queue. Lakes are removed, not recorded (S).
- Single-threaded (S).
- Seeds are hard-coded to 0 (`from_seed([0;32])`), and it uses `rand::StdRng`, which isn't guaranteed stable across `rand` versions (S). Cheap to fix.
- MPL-2.0 is file-level copyleft: fine in a closed or permissive mod if modified MPL files stay MPL and their source is published (D, licence text).

**Veloren**
- `erode()` is implicit stream power with lakes connected à la Cordonnier 2016 (S, doc comment).
- Sediment transport is ported from fastscapelib-fortran (S, comment), plus ADI diffusion (S).
- Rock strength enters as per-cell `kf`/`kd` closures (S). The map edge is the egress boundary (S).
- Default map is 2¹⁰ × 2¹⁰ chunks = 1,048,576 cells (S, `DEFAULT_WORLD_CHUNKS_LG`), run for 100 erosion iterations (D).
- Docs put a fresh world at "around 10–30 minutes" (D, wiki), or "10 minutes on a good CPU" (D, book).
- Most useful data point in this survey: **a full-featured naive pipeline at exactly Tethys's 8k size is ~20–60× over the 30 s budget.**

**fastscapelib**
- Grid nodes can be `fixed_value` (base level) anywhere, and flow graphs accept a mask (D, guide_flow.md). That is exactly "drain to an arbitrary coast".
- `mst_sink_resolver` (Cordonnier 2019) offers `basic`/`carve` routing (S).
- The SPL eroder doesn't erode below a lake's flooded level, so lakes persist (S, `spl.hpp`).
- GPL-3 (S), so read the papers, not the code, when implementing.

**Landlab**
- `LakeMapperBarnes` exposes `lake_map`, `lake_outlets`, `lake_depths`, `lake_areas` and `lake_volumes` (S): the "recorded lakes" semantics Tethys wants.
- `FastscapeEroder(erode_flooded_nodes=False)` skips erosion in lakes (S).
- `SpaceLargeScaleEroder` does bedrock + sediment and deposits through depressions (S/D).
- Catch: `PriorityFloodFlowRouter` loads `richdem` (GPL) at runtime (S). Port `LakeMapperBarnes` instead, which is pure Landlab (S).

**Schott 2023**
- Uses an OpenGL compute shader (`glDispatchCompute`) with no CPU path (S). Borders are fixed to 0 (S).
- Drainage area is a local approximation from neighbours' stream values, run iteratively (S). Simple enough to port to rayon (E), but convergence takes many iterations (E).

## 2. Recommendation

**Build Tethys's engine in Rust from parts. Don't adopt a single project.**

| Part | Source | Use |
|---|---|---|
| **A** | oxscape (MIT/Apache) | Grid, flow ordering and parallel contour scheduling, priority-flood and flat resolution, implicit SPL Newton solver. Depend on its crates, pinned, behind a thin adapter, so it can be vendored if upstream stalls. |
| **B** | Your own code, from Cordonnier et al. 2019 and Barnes et al. 2014 | Lake-aware routing: basin graph to spill points, lake id + water level + outlet recorded per cell. Landlab's `LakeMapperBarnes` (MIT) is the readable model for the output. Add the rule "no erosion below a lake's water level" (described in fastscapelib's SPL docs; implement from Braun & Willett 2013). |
| **C** | Landlab ports (MIT) | SPACE for sediment, Lithology/LithoLayers for strata. |
| **D** | fastlem's approach (MPL-2.0) | Steady-state solver for a fast first pass on large continents and for previews. |
| — | vnovak404/worldgen | Viewer pattern and grid/RNG conventions, as already planned. |

Why:
- Every candidate that meets 2+3+4 is GPL-3. Every permissive candidate misses lakes, or the coast mask, or speed.
- oxscape is the only permissive Rust implicit-erosion code with tests, parallel scheduling and recent activity. Its missing parts (coast mask, lake recording) are exactly the ones well described in papers and readable in MIT Landlab code.
- This also keeps Tethys's core algorithms in code you own and understand, which the POC's "weirdness can be traced and fixed" criterion depends on.

(Option for you, not assumed here: if Tethys were itself GPL-3, Veloren's `erosion.rs` and fastscapelib could be forked directly. That is a licensing decision, and I'm not a lawyer.)

## 3. Gaps no candidate covers, mapped to what to implement

| # | Gap | Implement from | Permissive code to read |
|---|---|---|---|
| G1 | **Lake-aware implicit erosion with recorded lakes** (id, water level, outlet, depth) | Cordonnier, Bovy & Braun 2019, *ESurf* 7:549, linear-time basin graph with fill/carve routing; Barnes, Lehman & Mulla 2014 priority-flood + watershed labels; Braun & Willett 2013 for the solver | Landlab `LakeMapperBarnes`, `FastscapeEroder` (MIT) |
| G2 | **Arbitrary coast as base level, plus sea-level change** for rias, estuaries and drowned archipelagos | Mark every cell below sea level as base level each step. Run erosion at a low stand, then raise the level and re-label. Badlands/goSPL do this (GPL, reference only). | fastlem's `is_outlet` (MPL) shows the mask idea |
| G3 | **Sediment transport and deposition** (deltas, alluvial plains) | Yuan et al. 2019 (implicit O(n) SPL with deposition); Shobe et al. 2017 SPACE. Marine deposition: diffusion below sea level as in Badlands (Salles et al. 2018, reference only). | Landlab `SpaceLargeScaleEroder` (MIT) |
| G4 | **Glacial carving** (fjords, U-valleys) | Hergarten 2021, *ESurf* 9:937, a glacial law shaped like stream power that couples to fluvial erosion and is CPU-cheap. Cordonnier et al. 2023 glacial erosion is higher quality but heavy (learned ice flow). | none found |
| G5 | **Strata and rock hardness feeding erosion** | Per-cell stratigraphic column and deformation (brainstorm proposal). Erodibility = layer exposed at the current surface. Cordonnier et al. 2018 (subsurface-geology terrain). | Landlab `Lithology`/`LithoLayers` (MIT); fastscape-litho (BSD, Python) |
| G6 | **Climate**: precipitation with rain shadow, temperature, rain-weighted discharge in erosion | Smith & Barstad 2004 linear orographic precipitation (FFT-based, so `rustfft`); lapse rate + latitude for temperature | `fastscape-lem/orographic-precipitation` (MIT, Python) |
| G7 | **Uplift / plates** | An uplift map from plate boundaries (as Cordonnier 2016 and Schott 2023 drive terrain from uplift). Start from vnovak404's boundary classification. No permissive plate simulator worth adopting (platec is LGPL). | vnovak404 plates stage |
| G8 | **Speed at 1M–4M cells** | Don't time-step to equilibrium at full resolution. Use: (a) steady-state/analytical SPL (Steer 2021; Tzathas et al. 2024 analytical solutions with multigrid, CGF 43(2)); (b) coarse-to-fine, solving at 2k² and refining at 8k for a few steps; (c) parallel level scheduling (oxscape). | oxscape, fastlem |
| G9 | **Byte-identical output across the 6 targets** | None of the candidates addresses this. Rules: no fast-math; pure-Rust `libm` for `pow`/`exp` instead of platform libm; fixed-order reductions (no rayon float `sum` in arbitrary order); ordered maps only; pin the RNG algorithm (ChaCha/splitmix, not `StdRng`). Test: hash every stage file on all targets in CI. | — |
| G10 | **Leak checker and per-stage outputs** | Walk every river cell to the sea or a recorded lake outlet and count failures (Portolan reports 0). Re-check after every height-changing stage. Write each stage's grids to the file format for the viewer. | FTF strand/leak gates (yours) |
| G11 | **Features narrower than a cell** (fjords, estuary channels at 8 blocks/cell) | Chunk-time refinement along recorded river and coast vectors; Génevaux et al. 2013 river primitives as the model. Not a library gap: a design item for the chunk generator. | — |

### Speed budget (E)

One Braun–Willett step is O(n): build the order, accumulate, solve. Lake resolution is linear (Cordonnier 2019) or O(n log n) (priority-flood).

- Rust at 1M cells: roughly 0.05–0.3 s per step on one core (E). So 100–200 steps fits ~30 s only with parallelism or fewer full-resolution steps.
- Veloren's 6–18 s per iteration (derived from the 10–30 min / 100 iterations (D)) shows what extra processes cost when nobody optimised for a budget.
- That is why G8 matters more than the language.

## Next step (needs your approval)

Build and run, without changing either project, to replace "not stated" in the speed column with **(M)** numbers:
1. oxscape's erosion `run` and the TUI examples at 1024² and 2048²
2. fastlem's `terrain_generation` example at ~1M sites

Both are small Rust workspaces. I'd run them in the cloud workspace, not on your Mac.

## Sources

Repos cloned and read (shallow, read-only):
- [oxscape](https://codeberg.org/feefladder/oxscape/)
- [fastlem](https://github.com/TadaTeruki/fastlem)
- [fastscapelib](https://github.com/fastscape-lem/fastscapelib)
- [Landlab](https://github.com/landlab/landlab)
- [StreamPowerErosion](https://github.com/H-Schott/StreamPowerErosion)
- [Badlands](https://github.com/badlands-model/badlands)
- [WorldEngine](https://github.com/Mindwerks/worldengine)
- [Veloren (GitHub mirror)](https://github.com/veloren/veloren), `world/src/sim` only
- Licence-only checks: [RichDEM](https://github.com/r-barnes/richdem), [Barnes2013-Depressions](https://github.com/r-barnes/Barnes2013-Depressions), [WhiteboxTools](https://github.com/jblindsay/whitebox-tools), [oxigeo](https://github.com/cool-japan/oxigeo), [hydro-analysis](https://github.com/mrmattwilkins/hydro-analysis), [fastscape-litho](https://github.com/fastscape-lem/fastscape-litho)

Docs and papers:
- [Veloren wiki: Generating a Custom World](https://wiki.veloren.net/wiki/Generating_a_Custom_World)
- [Veloren book: world generation](https://book.veloren.net/players/world-generation.html)
- [fastscapelib README](https://www.github.com/fastscape-lem/fastscapelib)
- [Badlands on PyPI](https://pypi.org/project/badlands/)
- [goSPL on PyPI](https://pypi.org/project/gospl)
- [orographic-precipitation](https://github.com/fastscape-lem/orographic-precipitation)
- [Cordonnier et al. 2019](https://esurf.copernicus.org/articles/7/549/2019/)
- [Barnes et al. 2014 (arXiv)](https://arxiv.org/abs/1511.04463)
- [Cordonnier et al. 2016](https://www.cs.purdue.edu/homes/bbenes/papers/Cordonier16CGF.pdf)
- [Schott et al. 2023](https://h-schott.github.io/publications/uplift/publi_uplift.html)
- [Tzathas et al. 2024](https://diglib.eg.org/handle/10.1111/cgf15033)
- [Génevaux et al. 2013](https://www.cs.purdue.edu/homes/bbenes/papers/Genevaux13ToG.pdf)
- [Landlab SPACE docs](https://landlab.readthedocs.io/en/latest/generated/api/landlab.components.space.space_large_scale_eroder.html)
- crates.io API for crate dates and licences
