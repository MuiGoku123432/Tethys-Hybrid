# Resources: Rust crates and reference datasets

**Date:** 2026-11-17. **Companion to:** `2026-11-17-rust-world-engine-findings.md`.

Tags, as in the findings doc:
- **(S)** read in source
- **(D)** from docs; for crates this means crates.io metadata pulled 2026-11-17
- **(E)** my estimate or judgement

Nothing here was built or run.

---

## Part A: Rust crates

Picked for Tethys's engine (library + CLI), viewer, JNI boundary and dev tools. Versions and licences are from crates.io (D).

Licence rule for anything that ships in the natives:
- MIT, Apache-2.0, BSD, ISC, Zlib and CC0 are fine.
- MPL-2.0 is fine if files are kept unmodified, or modified ones are published.
- Avoid LGPL/GPL.

### A1. Core engine: use from day one

| Crate | Version | Licence | Why Tethys wants it |
|---|---|---|---|
| `rayon` | 1.12.0 | MIT/Apache | Parallel per-level and per-row work. Only use it where the result doesn't depend on order; no parallel float `sum` (see determinism rules in the findings doc, G9). |
| `libm` | 0.2.16 | MIT | Pure-Rust `pow`/`exp`/`ln`, so all 6 targets get the same bits. Platform libm can differ by an ulp (E). |
| `rand_xoshiro` | 0.8.1 | MIT/Apache | Includes SplitMix64 (D), so `hash(seed, cellX, cellZ)` matches the vnovak404 convention. Pin the algorithm; never use `StdRng`. |
| `rand_chacha` | 0.10.0 | MIT/Apache | Alternative stream RNG with a documented, stable algorithm. |
| `ordered-float` | 5.5.1 | MIT | Total ordering for heights in priority queues (priority-flood, spill points). |
| `bytemuck` | 1.25.2 | Zlib/Apache/MIT | Zero-copy `&[f32]` ↔ bytes for map files and JNI arrays. |
| `serde` + `postcard` | 1.0.229 / 1.1.3 | MIT/Apache | Small, stable binary encoding for file headers and stage metadata. |
| `lz4_flex` | 0.14.2 | MIT | Pure-Rust LZ4, the same codec Sable ships with. No C toolchain in the cross-builds (E). |
| `blake3` | 1.8.7 | CC0/Apache | Hash every stage file for the "byte-identical in any visit order" check. |
| `memmap2` | 0.9.12 | MIT/Apache | Let the mod or viewer read big map files lazily. |
| `jni` | 0.22.4 | MIT/Apache | The Java boundary, as Sable does it. |
| `tracing` / `puffin` | 0.1.44 / 0.20.0 | MIT(/Apache) | Per-stage timings, and a flame view inside the egui viewer. |

### A2. Algorithms: erosion, hydrology, graphs

| Crate | Version | Licence | Use |
|---|---|---|---|
| `oxscape_core`, `oxscape_contour`, `oxscape_erode`, `oxscape_tile`, `oxscape_flowmets` | 0.x (published 2025-12-31 (D); repo active 2026-11-13 (S)) | MIT/Apache | Implicit stream power, flow ordering, priority-flood, flat resolution, D8/D∞ (see findings). Pin exact versions; be ready to vendor. |
| `fastlem` | 0.1.4 | MPL-2.0 | Steady-state analytical erosion, arbitrary outlets, per-site erodibility. Last release 2024-01 (D). |
| `petgraph` | 0.8.3 | MIT/Apache | Basin graph plus minimum spanning tree for lake spill routing (Cordonnier 2019), and union-find. |
| `union-find` | 0.4.4 | MIT/Apache | Lightweight union-find if petgraph is too heavy for basin merging. |
| `radix-heap` | 0.4.2 | MIT | Monotone priority queue, a natural fit for priority-flood, where popped heights never decrease (E). Last release 2022 (D); check its float support before relying on it. `std::collections::BinaryHeap` is the default. |
| `priority-queue` | 2.7.0 | **LGPL-3.0+ OR MPL-2.0** | Only if a decrease-key heap is needed; take it under MPL-2.0. |
| `oxigeo-algorithms` | 0.2.4 | Apache-2.0 | Second opinion for hydrology routines: D8/D∞/MFD, Wang & Liu fill, breaching, Strahler order, watersheds (D). Brand new (2026-07). |
| `hydro-analysis` | 0.2.3 | MIT | Small Whitebox-derived fill/flow functions on `ndarray` (D). |

### A3. Geometry: plates, Voronoi, sampling, spatial queries

| Crate | Version | Licence | Use |
|---|---|---|---|
| `delaunator` | 1.1.0 | ISC | Fast Delaunay → Voronoi plate cells (Portolan starts from ~100k Voronoi cells). |
| `spade` | 2.15.1 | MIT/Apache | Constrained Delaunay, if coastlines or plate boundaries must be honoured as edges. |
| `voronoice` | 0.2.0 | MIT | Ready-made bounded Voronoi (fastlem uses it (S)). Last release 2022 (D). |
| `fast_poisson` | 1.0.2 | MIT/Apache | Poisson-disk seeds for plates and the jittered continent grid. |
| `kiddo` | 6.3.0 | MIT/Apache | k-d tree for nearest-plate and nearest-coast queries (distance-to-coast feeds continentalness). |
| `rstar` | 0.14.0 | MIT/Apache | R-tree, if querying polygons or segments (river vectors at chunk time). |

### A4. Numerics: climate and diffusion

| Crate | Version | Licence | Use |
|---|---|---|---|
| `rustfft` / `realfft` | 6.4.1 / 3.5.1 | MIT/Apache, MIT | Smith & Barstad 2004 orographic precipitation is a 2D FFT transfer function (G6). |
| `faer` | 0.24.4 | MIT | Sparse and dense solvers, if implicit hillslope diffusion needs more than an ADI tridiagonal sweep (the Thomas algorithm is ~20 lines (E)). |
| `fastnoise-lite` / `noise` | 1.1.1 / 0.9.0 | MIT / MIT-Apache | Initial perturbation and uplift texture only, never final height. Both last released 2024 (D). Check they use `libm`-safe math before trusting cross-machine bits (E). |

### A5. Viewer and tooling

| Crate | Version | Licence | Use |
|---|---|---|---|
| `egui` + `eframe` + `egui_plot` | 0.37 / 0.37 / 0.38 | MIT/Apache | Native viewer: stage stepping, click-a-cell inspector, profile plots. |
| `wgpu` | 30.0.2 | MIT/Apache | GPU hillshade and colour ramps in the viewer (viewer only; the engine stays CPU). |
| `axum` | 0.8.9 | MIT | Alternative: the vnovak404 pattern of a Rust server plus browser UI. |
| `image` | 0.25.10 | MIT/Apache | PNG dumps of every stage (picture probes for CI and the docs). |
| `ndarray` + `ndarray-npy` | 0.17.2 / 0.11.0 | MIT/Apache | Optional array type, and `.npy` dumps that load straight into numpy or matplotlib for ad-hoc analysis. |
| `zarrs` | 0.23.14 | MIT/Apache | Optional: a chunked, multi-layer, compressed store, if per-continent maps outgrow flat files (E). |
| `proptest`, `insta`, `rstest`, `approx` | — | MIT/Apache | Properties (no leaks, every river ends at sea or a lake), snapshot tests of stage hashes, fixtures. |
| `criterion` or `divan` | 0.8.2 / 0.1.21 | MIT/Apache | Benchmarks at 1k² / 2k² / 4k² for the time budget. |

### A6. Dataset ingest: dev tools only, never shipped

| Crate | Version | Licence | Use |
|---|---|---|---|
| `tiff` | 0.11.3 | MIT | Pure-Rust GeoTIFF raster read (DEMs, HydroSHEDS grids). Georeferencing tags are parsed by hand (E). |
| `gdal` | 0.19.0 | MIT (bindings) | Reads everything, but needs system GDAL. Fine for a dev-only tool, wrong for the natives (E). |
| `geotiff` | 0.1.0 | MIT | Young GeoTIFF wrapper; try it before hand-parsing tags. |
| `shapefile` | 0.9.0 | MIT | Natural Earth and HydroRIVERS/HydroLAKES/HydroBASINS shapefiles. |
| `geo` / `geozero` | 0.33.1 / 0.15.1 | MIT/Apache | Lengths, areas, simplification, fractal dimension; GeoJSON/WKB I/O. |

### A7. More simulation-side crates (added 2026-11-18)

| Crate | Version | Licence | Use in the simulation |
|---|---|---|---|
| `imageproc` | 0.27.0 | MIT | Distance transforms: distance-to-coast and distance-to-river for continentalness, riparian bands and the cave water-safety mask. Region labelling: island and lake ids, shelf islands vs open-ocean islands. Morphology: cleaning one-cell islets or holes in masks. Its integer `distance_transform` saturates at 255, so use `euclidean_squared_distance_transform` for real distances (D). Works on `image` buffers, so it needs a thin adapter from `Grid<f32>` (E). |
| `edt` | — | — | Alternative pure-Rust exact Euclidean distance transform (Saito's algorithm) with no `image` dependency (D). Licence and version not checked. |
| `contour` | 0.13.1 | MIT/Apache | Marching squares to coastline and lake-shore polygons from the height map at sea or lake level. These are the vectors that chunk-time refinement and the coastline fractal metric need. Last release 2024-04 (D). |
| `spade` (again) | 2.15.1 | MIT/Apache | Natural-neighbour and Sibson C¹ interpolation (D): resample the ~100k Voronoi plate cells onto the 8-block grid smoothly (Portolan's stage 2), and upsample coarse-to-fine passes (G8). |
| `glam` | 0.34.3 | MIT/Apache | Small fast vector maths for plate velocities, rotations and boundary classification. |
| `rand_distr` | 0.6.0 | MIT/Apache | Distributions (normal, log-normal, Poisson) for continent size, uplift strength and island counts. Pin the version; sampling algorithms can change between releases (E). |
| `fixedbitset` / `bitvec` | 0.5.9 / 1.1.1 | MIT(/Apache) | Compact per-cell masks: ocean, lake, river, base-level, visited flags in priority-flood. At 4M cells a `Vec<bool>` is 4 MB and a bitset 0.5 MB (E). |
| `smallvec` | 1.16.5 | MIT/Apache | Donor lists (≤8 per cell) and multi-receiver lists without heap churn. |
| `indexmap` | 2.14.2 | MIT/Apache | Hash maps with insertion order, so iterating basins and lakes is deterministic. Never iterate a `HashMap` into output (E). |
| `voracious_radix_sort` | 1.2.2 | MIT | Fast single- or multi-threaded sort of 1–4M cells by height, for building the Braun–Willett stack or initial priority-flood order. Break ties by cell index so the order is total (E). |
| `wide` / `pulp` | 1.7.1 / 0.22.3 | Zlib-MIT-Apache / MIT | Portable SIMD for hot per-cell loops (diffusion, uplift, climate). Avoid fused multiply-add (`mul_add`/FMA), because hardware support differs and results change bit-for-bit (E). |
| `sprs` | 0.11.6 | MIT/Apache | Sparse matrices, if a stage needs a real linear solve beyond ADI. |
| `toml` / `ron` | 1.2.1 / 0.12.3 | MIT/Apache | Per-stage parameter files, for POC criterion 3: change one stage's params and rerun from that stage. Hash params + inputs with `blake3` to name cached stage outputs (E). |
| `clap` + `indicatif` | 4.6.8 / 0.18.6 | MIT(/Apache) | The `tethys-engine` CLI with progress bars per stage. |
| `thiserror` | 2.0.21 | MIT/Apache | Typed errors that map cleanly to Java exceptions at the JNI boundary. Pair with `std::panic::catch_unwind`. |
| `dhat` | 0.3.3 | MIT/Apache | Heap profiling, for the POC's "peak memory at 4k / 8k / 16k" number. Last release 2024 (D). |
| `ndarray-stats` | 0.7.0 | MIT/Apache | Histograms and quantiles for the realism metrics (hypsometry, slope distributions), if using `ndarray`. |

**Considered and skipped:**
- `fixed` (fixed-point): IEEE `+ - * /` and `sqrt` are already deterministic, and the risk is only in transcendental functions and ordering (E).
- `rgeometry`: Unlicense, very low use (D).
- `stats_alloc`: last release 2022 (D).

**Testing idea, no crate needed:** differential tests against Landlab (MIT). Dump an input grid to `.npy`, run Landlab's `FastscapeEroder` and `LakeMapperBarnes` on it in Python, and compare with Tethys's output in a Rust test. That catches solver bugs early, before visual judgement is involved (E).

Not recommended:
- `nalgebra` (Apache-2.0): fine, but `faer` covers the solver need.
- `disjoint-sets`: last release 2018 (D).
- Droplet-erosion terrain crates: wrong model (see findings).

---

## Part B: Reference datasets

**How Tethys should use these:** as **calibration targets, not inputs**. Real terrain isn't copied. Instead, a small set of metrics is computed from real data and from Tethys output with the **same Rust code**, and compared in the viewer. That gives "it looks like what was meant" (POC criterion 1) a number.

Store derived statistics (small JSON) in the repo. Keep raw downloads in a git-ignored cache.

### B1. The datasets

| Dataset | What it is | Licence | Tethys use |
|---|---|---|---|
| **HydroSHEDS** (HydroRIVERS, HydroLAKES, HydroBASINS, flow-direction/accumulation grids) | Global hydrography derived at 15″. HydroRIVERS: 8.5M reaches, with length, distance to outlet, river order and discharge (D) | v2 is CC-BY 4.0 (D). The classic v1 products are free for non-commercial and commercial use with attribution (D). One library mirror lists v1 as CC BY-NC 3.0 (D), so **check each product page**. | **Top pick for river topology:** Hack's law, Strahler bifurcation ratios, drainage density, lake size–frequency, basin size and outlet spacing along coasts |
| **Copernicus DEM** GLO-30 / GLO-90 | Global 30 m / 90 m elevation (D) | Free licence with attribution (D). GLO-90 is fully global. GLO-30 "Public" withholds some countries' tiles (D). | **Top pick for landform geometry worldwide:** hypsometry, valley cross-sections, slope distributions, river long profiles. Note: it is a **surface** model that includes buildings and vegetation (D), so prefer wild terrain. Anonymous access on AWS Open Data (D). |
| **USGS 3DEP** | US elevation: 1 m lidar DEMs, seamless 1/3″ and 1″ layers (D) | Public domain (D) | Fine-scale ground truth: gullies, terraces, floodplains, river bluffs. Mostly finer than Tethys's 8-block cells, so it suits **chunk-time detail** and the "maps right, blocks wrong" risk. |
| **Natural Earth** | Coastlines, rivers + lake centrelines, lakes, reefs, glaciated areas, bathymetry polygons at 1:10m/50m/110m (D) | Public domain, no attribution needed (D) | Coastline fractal dimension, island size distribution, continent shape statistics; a quick sanity basemap |
| **GEBCO grid** *(added)* | Global ocean + land terrain at 15″, updated yearly (D) | Public domain, attribution asked, no implied endorsement (D) | **Shelves and ocean depth:** shelf width and break depth, drowned-valley and fjord bathymetry. Tethys has an ocean between continents, and Create Submarine and deep-sea mods care about it. |
| **GLiM** (global lithological map) *(added)* | Earth's surface rock types: 1,235,400 polygons, 16 first-level classes (D) | Not confirmed; check the PANGAEA page | Realistic **rock-class mixes and patch sizes** for strata (G5); calibrate erodibility contrasts by class |
| **Köppen-Geiger 1 km maps** (Beck et al. 2018; V2 2023) *(added)* | Global climate classes at ~1 km, present and future, GeoTIFF (D) | Open; V2 figures are reproduced under CC-BY (D). Confirm on gloh2o.org. | **Validate the climate stage:** class area vs latitude, rain-shadow deserts behind ranges, west-coast vs east-coast patterns |
| **One Earth Bioregions** | 185 bioregions in 52 subrealms and 14 realms (D) | **CC BY-NC 4.0** (D) | Biome adjacency and transition patterns, for internal reference only |
| **RESOLVE Ecoregions 2017** *(added)* | 846 terrestrial ecoregions (D) | CC-BY 4.0 (D) | The commercially safe alternative to One Earth for biome-placement statistics |
| **USDA NRCS Geomorphic Description System** v5.0 (Schoeneberger & Wysocki 2017) | Standard landform and geomorphic vocabulary (D) | US government publication | **Naming and taxonomy:** a shared vocabulary for viewer labels, the feature checklist and bug reports ("bolson", "strath terrace", "hanging valley") |
| **NPS Landforms pages** (coastal, fluvial, glacial, karst, aeolian...) | Process-grouped explanations with park examples (D) | US government (public domain by default (E)) | Process checklists per feature type: what a correct fjord, delta or rocky coast must have. Feeds the "how each feature arises" table. |

### B2. Metrics worth building once, in Rust

Run each on real data and on every Tethys continent; the viewer shows both. The textbook ranges below are approximate (E) and should be confirmed against the datasets above.

| Metric | Real-data source | What it catches in Tethys |
|---|---|---|
| Hypsometric curve and integral | Copernicus DEM per landmass | Too flat or too mountainous overall; wrong mountain-to-lowland balance |
| Slope–area relation / channel concavity (χ analysis) | DEM + HydroSHEDS flow accumulation | Wrong stream-power exponents (concavity ≈ m/n, typically ~0.4–0.6 (E)) |
| Hack's law exponent (main length vs basin area) | HydroRIVERS + HydroBASINS | Rivers too straight or too long for their basins (exponent ~0.5–0.6 (E)) |
| Strahler bifurcation ratio | HydroRIVERS `ORD_STRA` | Unnatural branching; D8 artefacts (ratio ~3–5 (E)) |
| Drainage density by climate | HydroRIVERS + Köppen | Too many or too few rivers in wet vs dry regions |
| Lake size–frequency (power law) | HydroLAKES | Lakes missing (the old FTF failure) or one giant lake per basin |
| Coastal outlet spacing and basin sizes along coasts | HydroBASINS | Too few big rivers; every coastal pixel its own tiny basin |
| Coastline fractal dimension, island size distribution | Natural Earth 1:10m / GEBCO | Blobby coasts (vnovak404's failure) or noise-shredded coasts |
| Shelf width / break depth | GEBCO | Continents that drop straight to abyss, or endless shallows |
| River long profiles (knickpoints, concavity) | DEM along HydroRIVERS lines | Uphill segments (leaks), unnatural steps |
| Climate class vs latitude and leeward side | Köppen-Geiger | Rain shadow missing; deserts in the wrong places |

Suggested reference regions, covering the feature types FTF struggled with:
- **Norway / Patagonia:** fjords
- **Scotland / Galicia:** rias, drowned coasts
- **Mississippi and Ganges deltas:** deltas
- **Canadian Shield:** lake-dense terrain
- **Appalachians / Ozarks:** old eroded uplands
- **New Zealand South Island:** young range with rain shadow
- **Hawaii:** volcanic islands
- **Aegean:** drowned archipelago

---

## Sources

Crates: crates.io API (pulled 2026-11-17); oxscape and fastlem source read in the previous survey.

Datasets:
- [HydroSHEDS v2](https://www.hydrosheds.org/products/hydrosheds-v2)
- [HydroRIVERS](https://hydrosheds.org/page/hydrorivers)
- [HydroSHEDS terms](https://hydrosheds.org/terms-of-use)
- [Copernicus DEM (CDSE)](https://dataspace.copernicus.eu/explore-data/data-collections/copernicus-contributing-missions/collections-description/COP-DEM)
- [Copernicus DEM on AWS](https://registry.opendata.aws/copernicus-dem/)
- [USGS 3DEP 1 m](https://catalog.data.gov/dataset/usgs-1-meter-digital-elevation-model)
- [3DEP products](https://www.usgs.gov/core-science-systems/ngp/3dep/about-3dep-products-services)
- [Natural Earth](https://www.naturalearthdata.com/)
- [GEBCO gridded bathymetry](https://www.gebco.net/data-products/gridded-bathymetry-data)
- [GLiM (PANGAEA)](https://doi.pangaea.de/10.1594/PANGAEA.788537)
- [Köppen-Geiger, Beck et al. 2018](https://collaborate.princeton.edu/en/publications/present-and-future-k%C3%B6ppen-geiger-climate-classification-maps-at-1/)
- [One Earth datasets](https://www.oneearth.org/datasets/)
- [NRCS Geomorphic Description System](https://www.nrcs.usda.gov/resources/guides-and-instructions/geomorphic-description-system)
- [NPS Park Landforms](https://www.nps.gov/subjects/geology/landforms.htm)
- [NPS Coastal Landforms](https://www.nps.gov/subjects/geology/coastal-landforms.htm)
- [NPS Fluvial Landforms](https://home.nps.gov/subjects/geology/fluvial-landforms.htm)
