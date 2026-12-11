# Multiscale refinement and conditional terrain diffusion

**Phase 0 literature note. Date: 2026-12-10. Research only; nothing was built or run. No model was downloaded or executed.**
Scope: getting from 400 m simulation cells to block detail (DESIGN §7.2, Baseline A and Experimental B), with a close look at Goslin's Terrain Diffusion / InfiniteDiffusion.

## Status labels used in this note

| Label | Meaning |
|---|---|
| **[VERIFIED: read at URL]** | Fetched this session; facts read from the page through a summarising tool, or read directly in a local clone / registry API response. |
| **[METADATA VERIFIED]** | DOI, title, authors, venue confirmed via Crossref this session; content from memory. |
| **[REPO]** | From this project's own docs. |
| **[UNVERIFIED: from memory]** | Not checked this session. |
| **[PROPOSAL]** / **[ASSUMPTION]** / **[ARGUMENT]** | My recommendation / assumption / reasoning. |

## Executive summary

1. **The gap is 8×, not 400×, at the repo's default scale.** A 400 m cell is 8 blocks at 50 m per block **[REPO: README]**. That is three doublings. A 400× gap exists only if one block is one metre, which is not the current or proposed scale.
2. **DESIGN's two key citations check out.** Schott et al. 2024 is at DOI 10.1145/3658200 (ACM TOG 43(4)); Goslin 2026 is at DOI 10.1145/3799902.3811080 (SIGGRAPH Conference Papers '26), with arXiv 2512.08309 and the project page live **[VERIFIED via Crossref / DOI resolution and page reads]**. I could not read the Schott paper body (publisher and preprint server both refused automated access), so its resolutions and timings remain **unverified**.
3. **Terrain Diffusion, as published, cannot serve as a conditional refiner for Tethys.** Its conditioning is five coarse channels (elevation plus four climate variables) at 7.7 km or 23 km per pixel, applied softly through noise. There is no river, lake or flow input, no hard-constraint mechanism, and the paper's only word on hydrology is that fewer blending steps make it "fail more often" **[VERIFIED]**. Its conditioning grid is 19–57× *coarser* than Tethys's own simulation cells; it would replace the simulation's output between 7.7 km and 30 m, not refine it.
4. **Licences:** code MIT, Minecraft mod MIT, weights tagged MIT on Hugging Face **[VERIFIED]**. The weights were trained on MERIT DEM (CC BY-NC 4.0 or ODbL), ETOPO and WorldClim (academic and non-commercial use; redistribution needs permission) for the 90 m model, and the 30 m model card names Copernicus GLO-30 (free with attribution) **[VERIFIED]**. An MIT tag on weights does not settle the upstream data terms. That is a question for a lawyer, not for this note.
5. **It conflicts with two standing project rules.** DEC-A18 ("real datasets are calibration targets, never inputs or shipped assets") **[REPO]**, under which the earlier sub-cell study already excluded learned amplification; and byte-identical output on six targets, which no source found claims for neural inference across GPU vendors.
6. **Verdict [PROPOSAL]: deterministic procedural amplification (Baseline A) is very likely sufficient and should be the only refinement on the product path.** Keep diffusion as an offline, look-development comparison with explicit gates (§7). The ideas worth taking from InfiniteDiffusion are architectural and licence-free: coordinate-hashed noise, fixed window lattice, bounded blending depth, Laplacian (low-frequency + residual) split.

## 1. Restating the problem

| Quantity | Value | Source |
|---|---|---|
| Simulation cell | 400 m = 8 blocks | **[REPO: README]** |
| Block | 50 m horizontally | **[REPO: README]** |
| Vertical | about 7 m per block (viewer default) | **[REPO: README]**; **[ASSUMPTION]** that the game matches |
| Linear refinement factor | 8 (three ×2 levels) | arithmetic |
| Real first-order valley spacing | 30–320 m, i.e. below or near one block | **[REPO: sub-cell findings, Perron 2009]** |

Two consequences. First, **nothing below 50 m exists in the world**, so "1 m lidar" (3DEP) is irrelevant as training data at this scale; a learned model would train on 30–90 m global DEMs, exactly as Goslin did. Second, because the vertical is exaggerated about 7× and feature widths are gameplay envelopes (see the companion note on scale), **block-scale terrain is not a sample of any real DEM at any resolution.** A real 30 m DEM stretched 7× vertically has wall-like hillslopes. A model trained on real DEMs learns the wrong slope distribution for this game; one trained on Tethys's own high-resolution simulations is a surrogate for Baseline A, not a source of extra realism. This is the strongest technical argument against the learned route here. **[ARGUMENT]**

Hard constraints the refinement must keep (from DESIGN §7.2, §8.4, §9 and the sub-cell note):

| # | Constraint |
|---|---|
| C1 | Channels descend monotonically along every recorded reach |
| C2 | Lake surfaces are level; shorelines sit at the recorded level |
| C3 | Sub-cell drainage joins the recorded network; no new pits |
| C4 | Identical values on shared tile edges regardless of visit order |
| C5 | Byte-identical across the six CI targets |
| C6 | Evaluable per region or chunk with a bounded halo |
| C7 | Coarse averages preserved (LOD reads stay consistent) |

## 2. Deterministic and classical methods

| Method | Idea | C1–C3 (hydrology) | C4, C6 (tiling) | C5 (determinism) | Status |
|---|---|---|---|---|---|
| **Schott et al. 2024, multi-scale erosion** | Alternate stream-power erosion, thermal erosion and deposition with ×2 upsampling, each scale adding its own detail | By simulation: output is "hydrologically consistent" per the abstract | Whole-grid; no tiling scheme stated in what I could read. Fixed iteration counts give a bounded effect distance in principle (LayerProcGen's padding argument) **[ARGUMENT]** | Reference code is OpenGL 4.3 compute shaders **[VERIFIED: repo README]**; a CPU reimplementation with fixed order would be needed | DOI and venue **[VERIFIED]**; project page abstract **[VERIFIED: h-schott.github.io/p/mserosion]**; code MIT **[VERIFIED: LICENSE]**. **Paper body not read: resolutions, timings, hardware UNVERIFIED** |
| **Dendry (Gaillard 2019)** | Locally computable distance to an implicit branching tree, level by level | Follows a control function, no drainage area; pits where the control has minima | Yes: 5×5 cells per level | Pure function; portable | **[METADATA VERIFIED]** + **[REPO]** |
| **Génevaux 2013** | River graph first, terrain as a construction tree around it | By construction | Analytic h(p) | Portable | **[METADATA VERIFIED]** + **[REPO]** |
| **Grenier et al. 2023/24, slope-aligned patterns** | Phasor-type noise oriented by the smoothed gradient, added on top | Weak: no connected network | Yes, pointwise | Portable in principle | **[METADATA VERIFIED: DOI 10.1111/cgf.14992]** + **[REPO]** |
| **Tzathas et al. 2024, analytical erosion** | Uses analytical solutions of the stream-power law, extended from 1D to a 2D heightmap by a multigrid-accelerated iteration; adds landslide and hillslope terms | By the stream-power steady state | Not stated | Not stated | **[VERIFIED: search summary of the Eurographics digital library abstract; PDF refused]** DOI 10.1111/cgf.15033 **[METADATA VERIFIED]** |
| **Guérin et al. 2016, sparse amplification** | Dictionary of real-terrain patches | None | Patch-based | — | **[METADATA VERIFIED: DOI 10.1111/cgf.12821]**; needs real data |
| **Zhou et al. 2007, example-based** | Patch placement along ridge/valley sketches, graph-cut seams, Poisson blending | None; later work notes visible seam artefacts under lighting | Patch-based | — | **[METADATA VERIFIED: DOI 10.1109/tvcg.2007.1027]**; needs real data |
| **Paris et al. 2019, implicit 3D features** | Overhangs, arches, cliffs as implicit primitives on a heightfield | n/a | Local | Portable | **[METADATA VERIFIED: DOI 10.1145/3342765]** |
| **Hydraulic erosion (Beneš et al. 2006) and fractal noise** | Particle or grid erosion on noise | Erosion creates and fills pits without a network contract | Whole-grid | Order-sensitive | **[METADATA VERIFIED: DOI 10.1002/cav.77]** |

The repo's 2026-11-28 sub-cell study already compared most of these and recommended: recorded network as vectors → Dendry-style tributaries with level 0 replaced by the recorded network → hillslope profile from distance-to-channel (Roering curve) → zero-mean correction per cell → slope-aligned noise only on steep rock → optional ×2 simulated regional refinement **[REPO]**. Nothing found this session overturns that. Two additions:

- **Tzathas 2024** is a candidate for the "optional ×2 regional refinement" step, because a steady-state analytical solve has no long iteration history to keep deterministic. Worth reading in full before Phase 3 planning.
- **Constraint handling is by construction in that design**: C1 and C2 because heights are defined *from* the channel and lake elevations outward; C3 because every sub-cell branch attaches to a recorded segment; C4 and C6 because the function is local; C5 because it is integer hashing plus fixed-order arithmetic; C7 by the zero-mean correction.

## 3. Learned methods

### 3.1 Terrain Diffusion / InfiniteDiffusion (Goslin 2026) in detail

**Citation.** DOI 10.1145/3799902.3811080 resolves through Crossref to: Goslin, A. (2026), *InfiniteDiffusion: Bridging Learned Fidelity and Procedural Utility for Open-World Terrain Generation*, Proceedings of the SIGGRAPH Conference Papers, pp. 1–10. arXiv 2512.08309, v1 9 Dec 2025, v4 3 May 2026, CC BY 4.0. Single author, listed as an independent researcher. **[VERIFIED]** DESIGN reference [11] is accurate.

**Architecture** **[VERIFIED: arXiv HTML v4]**

| Stage | Resolution | Conditioned on | Steps |
|---|---|---|---|
| Coarse planetary model | 23 km/pixel (90 m model) | A procedural or user-drawn layout, corrupted with per-channel Gaussian noise | 1 |
| Core latent model | 512×512 at 90 m (46 km tiles); predicts a 64×64 low-frequency channel plus a latent | 4×4 coarse patches: mean elevation, 5th-percentile elevation, mask; mean temperature, temperature variability, annual precipitation, precipitation seasonality | 2 (consistency) |
| Consistency decoder | Full-resolution residual; 512 windows at stride 384 | The latent | 1 |

Backbone is EDM2 with consistency-model modifications and no down/up-sampling, to bound the receptive field. Elevation is encoded as a blurred low-frequency channel plus a residual ("Laplacian encoding") in signed-square-root space. Parameter counts are not reported; base channel widths are 192 (core), 64 (decoder), 128 (coarse).

**How infinity and random access work** **[VERIFIED: paper; `world_pipeline.py` and `portable_rng.py` read in a local clone]**

- Windows sit on a fixed lattice. Initial noise for each tile comes from a 64-bit hash of (seed, tile y, tile x) feeding a hand-written PCG generator whose docstring says the stream "must reproduce in C++/Java".
- Overlapping windows are blended (MultiDiffusion) for only T = 1 or 2 steps instead of about 50, so a window depends on a bounded ring of neighbours. Only windows overlapping a query are evaluated. The cache is an optimisation; evicted windows are recomputed.
- Reported cost of truncation (FID, lower is better): no tiling 12.72 (distilled); T = 2, 14.78; T = 1, 19.78; naive tiling 74.44; Perlin blending 186.70.
- Stated weakness: small scattered queries are inefficient uncached; long-range searches (`/locate biome`) are unsupported.

**Cost, as stated by the author** **[VERIFIED]**

| Item | Figure | Where |
|---|---|---|
| 512×512 tile, T = 1 | first tile 1.39 s ± 0.20, subsequent 0.63 s ± 0.16 | Paper; RTX 3090 Ti, fp32, `torch.compile` |
| 1024×1024, T = 2 | 1.79 s ± 0.27 subsequent | Paper |
| First-query overhead | about 8 s | Paper appendix |
| Peak VRAM | 2,214 MB fp32; 1,846 MB half precision | Paper |
| Mod requirements | 1.5 GB VRAM, 2.5 GB RAM, about 2.5 GB model download | Mod README |
| Weight files | base model 1,015 MB + decoder 112 MB safetensors per variant | Hugging Face API listing |
| CPU | "works but is very slow"; no figure | Mod README |
| Training | about one week on a "top-tier consumer-grade GPU (e.g., RTX 5090)"; repo guide says all steps fit in 24 GB, autoencoder step needs 18 GB | Paper appendix; `TRAINING.md` |

No CPU timing is published, and I give none.

**Training data and licences** **[VERIFIED unless marked]**

| Asset | Licence / terms | Source |
|---|---|---|
| `xandergos/terrain-diffusion` code | MIT, © 2025 Alexander Goslin | `LICENSE` in clone |
| `xandergos/terrain-diffusion-mc` mod | MIT | `LICENSE.txt` in clone; Modrinth API |
| Weights `terrain-diffusion-30m`, `-90m` | Tagged `license: mit` | Hugging Face API |
| MERIT DEM (90 m model, per paper) | Dual: CC BY-NC 4.0, or ODbL 1.0 where commercial use is allowed if derived *datasets* are released under ODbL; redistribution of the original needs written permission | global-hydrodynamics.github.io/MERIT_DEM/ |
| ETOPO (bathymetry; coarse model) | Not checked. NOAA product, usually public domain | **[UNVERIFIED: from memory]** |
| WorldClim 2.1 (climate channels) | "Freely available for academic use and other non-commercial use"; redistribution or commercial use requires permission | Search summary of worldclim.org/about.html; not read directly |
| Copernicus GLO-30 (30 m model, per model card) | Free and open with a required attribution notice, including for adapted data | Search summary of the licence PDF listing; not read directly |

The paper names MERIT for the 90 m data; the 30 m model card says "trained on the 30m Copernicus GLO-30 dataset". Both can be true for the two variants; I did not find a statement reconciling them. Whether model weights are a "derived dataset" under ODbL or a non-commercial-restricted derivative under CC BY-NC / WorldClim terms is unsettled law, and the weights' MIT tag is the author's assertion, not a clearance. For an all-rights-reserved project this is a **redistribution risk to be reviewed, not assumed away**. DESIGN §11 already says to audit model weights before redistribution; this is the concrete item.

**Minecraft mod** **[VERIFIED: mod README, `gradle.properties`, Modrinth API]**

- Fabric only. Modrinth lists Minecraft 1.21.1 and 1.21.11; the repository currently builds 1.21.11, mod version 2.2.0. No NeoForge build.
- Replaces the world generator. Inference through ONNX Runtime: DirectML (Windows), CUDA, CoreML (Apple Silicon), or CPU.
- World scale 1–6: scale 1 is 30 m per block, scale 2 is 15 m per block; world height assumes a 10,000 m highest point. No vertical exaggeration.
- Biomes come from hand-written rules on elevation plus four climate outputs.
- Models are pinned to a Hugging Face commit and checked by SHA-256.
- Streams Reflowing's Modrinth page says it "has so far only been found incompatible with Terrain Diffusion and Tellus" **[VERIFIED]**; DESIGN §8.4's statement is accurate.

**Conditioning on external inputs** **[VERIFIED: README; `world_pipeline.py`]**

- Supported: five rasters at the coarse grid (`heightmap.tif`, `temperature.tif`, `temperature_std.tif`, `precipitation.tif`, `precipitation_cv.tif`), each with a signal-to-noise weight; missing ones fall back to Perlin noise. There is an Azgaar map importer. The README says the coarse map "does not need to be exact".
- Not supported: river or lake masks, flow direction, drainage area, lithology, faults, fixed elevations at given points. A text search of the inference code found no river, hydrology or flow handling.
- Conditioning is *soft*: it is noised before the model sees it. There is no projection step that would restore a constraint afterwards.

**Determinism.** The paper claims seed consistency and order invariance, which hold for a fixed machine: noise is hashed, steps are deterministic. Neither the paper nor the appendix addresses agreement *across devices* **[VERIFIED: both parts of the HTML read]**. The mod ships four execution backends and offers fp16/bf16 in the Python pipeline. Independent sources say bitwise agreement across GPU models, drivers and library versions is not guaranteed: the Hugging Face Diffusers reproducibility guide says so for diffusion pipelines specifically **[VERIFIED: search summary; not read directly]**. So two machines would agree to within floating-point noise, and after quantising to blocks would disagree on some blocks. For Tethys that fails C5 as written. DESIGN §8.1 already anticipates this ("do not assume floating-point GPU or ML inference can satisfy this").

### 3.2 Other learned work

| Work | What it is | Constraint handling | Status |
|---|---|---|---|
| Guérin et al. 2017 | Conditional GAN from sketches (rivers, ridges, altitude cues) to terrain | Soft, learned from pairs | **[METADATA VERIFIED: DOI 10.1145/3130800.3130804]** |
| Zhao et al. 2019 | Multi-theme GAN terrain amplification | Soft | **[METADATA VERIFIED: DOI 10.1145/3355089.3356553]** |
| Lochner et al. 2023 | Interactive terrain authoring with diffusion models | Soft | **[METADATA VERIFIED: DOI 10.1111/cgf.14941]** |
| Jain, Sharma, Rajan 2022 | Infinite terrain with diffusion plus Perlin noise | — | **[METADATA VERIFIED: DOI 10.1145/3571600.3571657]** |
| MESA (Borne-Pons et al. 2025) | Text-driven latent diffusion on global Copernicus data | None stated | **[METADATA VERIFIED: DOI 10.1109/cvprw67362.2025.00289]** |
| TerraFusion (Higo et al. 2025) | Joint height and texture latent diffusion | None stated | **[METADATA VERIFIED: DOI 10.1016/j.vrih.2025.11.001]** |
| Terrain Diffusion Network (AAAI-24, arXiv 2308.16725) | Sketch-guided (ridge, river, basin), climate-aware | Soft | **[UNVERIFIED: search-result snippet only]** |
| Earthbender (MIG 2025) | ControlNet on Stable Diffusion from sketches, with rivers and lakes | Stylistic, not physical | **[UNVERIFIED: search-result snippet only]** |
| Davis 2026 (arXiv 2610.00301) | *Not learned.* Per-plate river graphs with monotone height adjustment; names "combining plate-local river graphs with learned generators such as InfiniteDiffusion" as future work | Hard, by construction, for its own rivers | **[VERIFIED: read]** |

I found **no** learned terrain model, in any status, that guarantees descending channels, level lakes or pit-free drainage. Every one conditions softly. The only way such a model can meet C1–C3 is a deterministic projection after sampling: carve the recorded reaches back in, flatten lakes, breach pits toward the recorded network. That projection is most of Baseline A.

## 4. Can the constraints be met? Method by method

| | C1 descent | C2 lakes | C3 no pits | C4 seams | C5 bytes | C6 local | C7 means |
|---|---|---|---|---|---|---|---|
| Recorded network + Dendry-style tree + hillslope profile | Built in | Built in | Built in | Local function | Yes | Yes | By correction |
| Multi-scale erosion, CPU, fixed iterations, padded | By simulation; needs boundary nodes pinned to the parent | Needs lake handling | Needs a final breach | With padding ≥ effect distance | Achievable with fixed order; unproven | Region, not chunk | Needs a check |
| Slope-aligned noise | No network | n/a | Can add pits | Yes | Yes | Yes | Zero-mean by design |
| Diffusion residual + projection | Only after projection | Only after projection | Only after projection | InfiniteDiffusion scheme, at a measured quality cost | **No**, across devices | Window, GPU-bound | Laplacian split helps |

## 5. What to take from InfiniteDiffusion without taking the model [PROPOSAL]

- **Coordinate-hashed noise tiles** with a portable generator: same pattern as Tethys's own hashing; confirms the approach.
- **Fixed window lattice with bounded blending depth**: a clean statement of "padding ≥ effect distance" for an iterative process. The same truncation idea applies to a fixed-iteration erosion pass at region edges.
- **Low-frequency + residual split**: refine a residual and re-extract the low band afterwards so the coarse field is returned unchanged. That is constraint C7, and DESIGN §7.2 already says "treat output as a bounded high-frequency residual".
- **A reported number for what seamless tiling costs in quality** (12.72 → 14.78 → 19.78 FID): useful as a caution that truncated-context refinement is visibly worse than whole-domain refinement, for any method.

## 6. Assessment against the questions asked

- **Training data needs.** At 50 m per block the matching real data is global 30–90 m DEMs, not 1 m lidar. But §1 argues real DEMs are the wrong target once vertical exaggeration and width envelopes are applied. Training on Tethys's own outputs avoids every licence issue and DEC-A18, and then cannot exceed Baseline A's quality.
- **Determinism.** Per-machine: yes. Cross-platform bytes: no source claims it; one source denies it for diffusion pipelines. Storing generated artefacts (DESIGN §8.1's fallback) makes worlds non-regenerable from seed and pin.
- **Inference cost.** Published only for an RTX 3090 Ti; CPU described as very slow. DESIGN §6.4 lists a CPU-only server as the reference runtime.
- **Training cost.** The author's recipe assumes 24 GB and suggests an RTX 5090 for about a week. DESIGN §6.4's training machine has 16 GB. The published recipe does not fit it unmodified.
- **Licence.** Code and mod are clean MIT. Weights carry upstream data terms that need review. DEC-A18 excludes shipping them in any case unless the owner changes that decision.
- **Is Baseline A sufficient?** Probably. The factor is 8; the sub-cell study concluded "two cascade levels are enough"; the dominant visual defect recorded there (flat land) comes from zero erosion rate upstream, which no refiner fixes **[REPO]**.

## 7. Staged experimental plan with gates [PROPOSAL]

No performance numbers are promised below; each stage *measures* them.

| Stage | Work | Evidence | Go | No-go → |
|---|---|---|---|---|
| **R0. Read what is unread** | Obtain and read the Schott 2024 and Tzathas 2024 PDFs by hand (automated access was refused). Record resolutions, timings, edge handling | Notes with page references | Always | — |
| **R1. Constraint harness** | Counted checks for C1–C7 on a region: ascending reach steps, non-level lake cells, pits, edge mismatches across both visit orders, cell-mean drift. Reuse the UW-derived artefact list **[REPO]** | Checks run on today's output and report baselines | Checks exist and are stable across the CI targets | Fix the harness first |
| **R2. Baseline A1: network + tributaries + hillslope** | Needs a recorded drainage network (Phase 3, or a synthetic fixture basin). Dendry-style levels at 4-block and 2-block spacing; Roering profile with block-space critical slope | R1 all zero; slope histogram; fixed-camera captures at walking and flying height; per-chunk time measured | R1 clean, byte-identical on all targets, chunk time inside the budget the owner sets | Reduce levels; cache per region |
| **R3. Baseline A2: ×2 simulated regional refinement** | CPU multi-scale erosion or analytical stream-power solve on a region with a halo and pinned parent crossings | R1; A/B blind ranking against R2 on unseen seeds; region time and memory measured | Blind preference over R2 *and* R1 clean *and* cost accepted | Ship R2 alone |
| **R4. Decision point** | Owner reviews R2/R3 captures against VISION's aesthetic bar | Written decision | If the bar is met: **stop; no diffusion work** | Only if a specific, named visual deficiency remains → R5 |
| **R5. Diffusion look-dev, offline only** | Before any code: owner decision on DEC-A18 and a licence review of the data terms in §3.1. Then run the published 30 m model on its own, export tiles, compare *as pictures* with R3 at matched scale. No integration | Side-by-side captures; note what, concretely, looks better | A named quality that A cannot reach, and legal clearance | Close the track; record why |
| **R6. Conditional residual prototype** | Train a small residual model on Tethys's own R3 outputs or on cleared data; input: coarse height, distance-to-channel, lake mask; output: bounded residual; then deterministic projection (R1 must pass) | R1 after projection; blind ranking against R3; cross-device block-difference count on two GPUs and one CPU; CPU time measured | R1 clean; blind preference; *and either* zero block differences across devices *or* owner accepts a precomputed-artefact profile outside the byte-identical contract | Close the track |
| **R7. Productisation** | Only after R6 passes: portable runtime, model card, pinned hashes, fallback policy per DESIGN §8.1 | DESIGN §9 neural and determinism fixtures | All pass | Remain an optional offline profile |

Gates R4 and R5 are the important ones. The plan is arranged so that the diffusion track can be closed with no loss to the product.

## 8. Open questions

1. Schott 2024: grid sizes, timings, and whether edges or tiling are addressed. Unread.
2. Does the owner want DEC-A18 to stand? DESIGN §6.3.1 plans real-DEM training corpora and §7.2 B assumes a learned refiner; both contradict it as written.
3. Is a "precomputed artefact" world profile acceptable at all, given seed-and-pin reproducibility is a headline feature?
4. Per-chunk time budget for the sub-cell function (asked in the 2026-11-28 note, still open).
5. Is the in-game vertical scale 7 m per block? It fixes the block-space critical slope.
6. Would weights trained on ODbL or non-commercial data be distributable with an all-rights-reserved mod? Needs legal advice.
7. Which variant does each Hugging Face model correspond to in the paper's data description (MERIT versus GLO-30)?

## Annotated bibliography

**Read this session**

- Goslin, A. (2026). *InfiniteDiffusion…* DOI 10.1145/3799902.3811080; arXiv 2512.08309; https://xandergos.github.io/terrain-diffusion/ — **[VERIFIED: Crossref record; project page; arXiv abstract; arXiv HTML v4 in two parts]**.
- `xandergos/terrain-diffusion` (code). https://github.com/xandergos/terrain-diffusion — **[VERIFIED: shallow clone inspected, not executed: LICENSE, README, TRAINING.md, `inference/world_pipeline.py`, `inference/portable_rng.py`, `util_scripts/download_dem.sh`]**.
- `xandergos/terrain-diffusion-mc` (Fabric mod). https://github.com/xandergos/terrain-diffusion-mc ; https://modrinth.com/mod/terrain-diffusion — **[VERIFIED: clone inspected (LICENSE.txt, README, gradle.properties, build.gradle); Modrinth API]**.
- Hugging Face model cards and file listings, `xandergos/terrain-diffusion-30m` and `-90m`. https://huggingface.co/xandergos/terrain-diffusion-30m — **[VERIFIED: page and API]**.
- MERIT DEM licence. https://global-hydrodynamics.github.io/MERIT_DEM/ — **[VERIFIED: read]**.
- Streams Reflowing. https://modrinth.com/project/streams-reflowing — **[VERIFIED: read; Modrinth API]**. All rights reserved; Fabric, Forge, NeoForge.
- Schott, H., Galin, E., Guérin, E., Paris, A., Peytavie, A. (2024). *Terrain Amplification using Multi-scale Erosion.* ACM TOG 43(4), Article 145. DOI 10.1145/3658200. — **[VERIFIED: Crossref record; project page https://h-schott.github.io/p/mserosion/ ; code repo README and LICENSE (MIT) in a local clone]**. **Paper body NOT read**: dl.acm.org returned 403 and hal.science returned a bot wall. Crossref spells the title "Multi Scale Erosion".
- Davis, M. K. III (2026). *Plate-Local River Generation…* arXiv 2610.00301. — **[VERIFIED: read]**. Preprint.

**Metadata verified, content from memory or from the repo's earlier reading**

- Gaillard et al. (2019), *Dendry*, DOI 10.1145/3306131.3317020. Génevaux et al. (2013), DOI 10.1145/2461912.2461996. Grenier et al. (2023), DOI 10.1111/cgf.14992. Paris et al. (2019), DOI 10.1145/3342765. Galin et al. (2019), *A Review of Digital Terrain Modeling*, DOI 10.1111/cgf.13657. — **[METADATA VERIFIED]** + **[REPO]**.
- Tzathas, Gailleton, Steer, Cordonnier (2024). *Physically-based analytical erosion for fast terrain generation.* CGF 43(2). DOI 10.1111/cgf.15033. — **[METADATA VERIFIED]**; abstract via search summary; PDF refused.
- Guérin et al. (2016), DOI 10.1111/cgf.12821. Guérin et al. (2017), DOI 10.1145/3130800.3130804. Zhao et al. (2019), DOI 10.1145/3355089.3356553. Lochner et al. (2023), DOI 10.1111/cgf.14941. Zhou et al. (2007), DOI 10.1109/tvcg.2007.1027. Beneš et al. (2006), DOI 10.1002/cav.77. Schott et al. (2023), *Large-scale Terrain Authoring through Interactive Erosion Simulation*, DOI 10.1145/3592787. Jain, Sharma, Rajan (2022), DOI 10.1145/3571600.3571657. Borne-Pons et al. (2025), *MESA*, DOI 10.1109/cvprw67362.2025.00289. Higo et al. (2025), *TerraFusion*, DOI 10.1016/j.vrih.2025.11.001. Karras et al. (2024), EDM2, DOI 10.1109/cvpr52733.2024.02282. — **[METADATA VERIFIED]**.

**Search summaries only**

- Hugging Face Diffusers reproducibility guide (results not guaranteed across platforms and releases). WorldClim terms (worldclim.org/about.html). Copernicus DEM GLO-30 licence. Terrain Diffusion Network (arXiv 2308.16725). Earthbender (MIG 2025).

**Could not be confirmed**

- A Crossref record for MultiDiffusion (Bar-Tal et al. 2023) was not found by title search; the method is described in Goslin's paper, which I did read. No DOI is given here.
- "EarthGen", "TerrainMesh", "GeoDiffusion" as terrain generators: not searched individually; no claim made.

**Repo sources**

- `docs/research/2026-11-28-sub-cell-relief-findings.md` (method comparison, DEC-A18 exclusion, recommended design).
- `.planning/PROJECT.md` and `.planning/intel/decisions.md` (DEC-A18).
- `docs/research/2026-11-18-undiscovered-worlds-assessment.md` (artefact checklist).
