# Surface processes: hydrology, erosion, closed basins, coasts, climate and glaciation

Phase 0 literature and reference-software review · 2026-12-10 · research only, no repository file other than this one was written.

Scope: primary-source review for DESIGN.md §5.2–5.7, §6.1, §8.4 and §9, building on the repository's earlier notes (`.planning/research/phase-3-erosion-sources.md`, `phase-3-simulated-rivers.md`, `phase-3-river-direction.md`, `river-approaches-ftf-portolan.md`, `portolan-approach-notes.md`) and on what `tethys-engine/src/erosion.rs` does today. Topics those notes already cover in depth (channel heads, hydraulic-geometry field data, interval profile solver, block-scale water placement, Portolan/FreeTerraForged comparison) are referenced, not repeated.

## How to read the labels

| Label | Meaning |
|---|---|
| **[VERIFIED: full text]** | I read the relevant sections of the paper or documentation at the stated URL today. |
| **[VERIFIED: abstract]** | DOI resolved through the Crossref API today and I read the abstract returned (or the arXiv abstract). Claims are limited to what the abstract says. |
| **[VERIFIED: abstract exists]** | DOI resolved through Crossref today and an abstract was returned, but I only skimmed it; nothing specific is quoted from it and the description of the content leans on memory. |
| **[VERIFIED: metadata]** | DOI resolved through Crossref today and the author/title/journal match. Crossref returned no abstract. Anything said about the content is **from memory**. |
| **[VERIFIED: code]** | I inspected a shallow clone or the package-index metadata today (not executed). |
| **[UNVERIFIED: from memory]** | Not checked today. No DOI is given unless it was resolved. |
| **[PROPOSAL]** | My recommendation for Tethys. |
| **[ASSUMPTION]** | Something I assume and did not establish. |
| **[DERIVED]** | Arithmetic I did on quoted figures. It is not a published number and not a performance prediction. |

All timings below are quoted from their source with the hardware the source states. Nothing here predicts Tethys performance.

---

## 1. Executive summary

1. **The operators DESIGN.md wants for M1 are well established and linear-time.** Flow routing with depressions has an O(n) solution (Cordonnier, Bovy & Braun 2019), stream-power incision has an O(n) implicit solver (Braun & Willett 2013), and sediment transport/deposition has two O(n) implicit formulations (Yuan et al. 2019, iterative; Hergarten 2020, direct). Lakes with partial filling are solved by depression hierarchy plus Fill–Spill–Merge (Barnes et al. 2020, 2021). `erosion.rs` already implements the first two in a simple form (priority-flood routing that carves through pits, implicit incision with Newton for n ≠ 1, a slope limiter). What is missing for M1 is lakes, sediment, and hillslope transport, not a faster incision solve.

2. **There is no evidence of a bottleneck in fluvial incision for a neural surrogate to remove.** The one published attempt to learn stream-power landscape evolution with a Fourier neural operator (Roberts 2025, 128×128 cells) reports that the operator "acts as a low-pass filter; hence fine details, such as valley networks, are lost", gives no speed-up figure, and notes that the implicit FastScape scheme produced the same 50 Myr reference in 2.4 s on a laptop CPU. DESIGN §6.1's "first AI experiment" is close to that experiment. The published cases where a learned emulator pays are ones with an expensive elliptic or high-order solve: ice flow (IGM: "up to 1000× faster than Stokes ones on CPU"; Cordonnier et al. 2023: learned ice flow 50× faster than the reference optimisation). **[PROPOSAL]** Re-target M5 at ice flow or at visual refinement, and make "beat the parallel deterministic solver" the baseline, not "beat persistence".

3. **A cheaper known technique exists for exactly the thing the surrogate would approximate.** Analytical/time-jump stream-power solutions (Steer 2021; Tzathas et al. 2024) compute the eroded terrain at time *t* without stepping: Tzathas et al. report 1.79 s versus 55.52 s for stepping at 512², and 33.65 s versus 4,799 s at 2048² (Python/numba, Xeon E5-2650 v4). They are deterministic. Their limits (n = 1 only, no sediment, no time continuity of the river network) matter, but they are a better "fast operator" candidate than an FNO.

4. **Infinite tiled hydrology is not solved by tiling alone, and the literature agrees with DESIGN §3 on that.** Barnes (2016, 2017) gives exact tile-parallel depression filling and single-receiver flow accumulation with a fixed number of passes, but both need every tile of a *finite* raster and a global perimeter-graph solve. No published method that I found makes the *time-stepped implicit erosion* exact across independently evolved tiles. **[PROPOSAL]** Evolve erosion only on finite macroregions bounded by ocean (or by a coarse parent solve); use the Barnes tile scheme only for the final static hydrology at refinement resolution.

5. **DESIGN §5.4.1's lake ODE is standard hydrology but is the wrong tool at geological time steps, and it has one real scientific gap.** Closed lakes respond in 10²–10³ years (Condom et al. 2004: 200–2000 yr for a 100 m fall of Titicaca), far below a 10⁴–10⁵ yr macrostep, so the bake needs the *steady state* (wetted area where inflow equals net evaporation, found on the basin hypsometry), not a time integration. The gap: the solute balance has no permanent loss term other than outflow. Over geological time dissolved mass then grows without bound and every closed lake ends halite-saturated. Langbein (1961) is the classic treatment of why real closed lakes differ in salinity (losses of salt to burial and to desiccation/deflation) **[content from memory; the USGS page returned HTTP 403 today]**. For a game, a two-number steady-state classification is sufficient; the full ODE is over-engineered for anything except explicit wet/dry episode scenarios.

6. **Coastal landforms do not belong on the shared geological clock.** Barriers, spits, marshes, mangroves and beach planforms equilibrate in 10²–10⁴ years and are reset by every sea-level cycle. The models that describe them (CEM, Lorenzo-Trueba & Ashton, BRIE, Kirwan & Murray, DeltaRCM) are exploratory models for those time scales. The geological-time operators that are grid-friendly and cheap are marine diffusion/deposition (Yuan et al. 2019b) and sea-level change itself (rias and fjords are drowned fluvial and glacial valleys). **[PROPOSAL]** Run marine deposition in the evolution loop; produce barriers, deltas' distributary pattern, cliffs/platforms and marsh/mangrove as a final-stage equilibrium or suitability pass on the last sea-level state, and label them accordingly.

7. **Glacial erosion has a cheap deterministic option DESIGN.md does not mention.** Hergarten (2021) and Deal & Prasicek (2021) give a stream-power-like glacial law that runs through the same O(n) machinery; Hergarten reports a CPU-time factor of "about 1.7" over the fluvial model with no ice and "about 2.7" fully glaciated, on a 5000×5000 grid. It reproduces overdeepenings, hanging valleys and confluence steps "at least qualitatively" and is stated to fail for piedmont and plateau ice. Fjords in the Egholm/Kessler sense need ice-sheet-scale flow, which is where an IGM-style emulator would be justified.

8. **Orographic precipitation does not need a neural model.** Smith & Barstad (2004) is one FFT and a transfer function (MIT-licensed Python reference exists). Hergarten & Robl (2022) LFPM is "of linear time complexity" and was built for coupling to large LEMs. Either can be re-implemented from the paper.

9. **Licence position.** Most of the best reference code is GPL-3.0 (fastscapelib, RichDEM and its new Rust port, goSPL, PISM, IGM, TopoToolbox 3 / libtopotoolbox, LSDTopoTools2, pysheds, DAGGER, Barrier3D, COVE). MIT/BSD codes exist for Landlab, pyDeltaRCM, CEM, WhiteboxTools, OGGM, CASCADE/BRIE, Schott's erosion codes, and the Fill–Spill–Merge repository (which, however, includes RichDEM's GPL headers). Tethys is closed-source, so: implement from the papers, use GPL tools only as separate offline programs for reference outputs, and never port or link their source. Details and traps in §9.

---

## 2. What exists today (`tethys-engine/src/erosion.rs`)

**[VERIFIED: code, read today]**

- Routing: a priority flood from base-level cells with a binary heap; each cell's receiver is its steepest-descent neighbour among already-closed cells, so flow is carried over pits toward their spill. Pits are not filled and hold no lakes. D8, single receiver. This is the "Priority-Flood with flow directions" idea of Barnes et al. (2014) and is O(n log n) per step.
- Accumulation: drainage area in reverse flood order (uniform runoff).
- Incision: implicit Braun–Willett update in flood order; closed form for n = 1, Newton (max 60 iterations) otherwise.
- A relief limit (exact two-pass chamfer) stands in for hillslope processes; the surplus is counted as erosion.
- Fixed loop order, single thread, `libm` transcendentals, ties to lower index: byte-deterministic by construction.
- Not present: lakes/water balance, sediment transport or deposition, hillslope diffusion, multiple flow directions, marine processes, any tiling.

The repository's creation ledger (quoted in `phase-3-simulated-rivers.md` §1) records "a measured 13.3 s median single-thread preview, 1,536² cells and 50 steps". **[DERIVED]** That is about 113 ns per cell per step for routing + accumulation + incision + limiter on that machine. It is the only measured Tethys number in this document and is the baseline any accelerator (parallel, GPU or neural) has to beat.

---

## 3. Per-topic synthesis

### A. Hydrology and flow routing

**Depression handling.** Three families exist.

| Approach | What it gives | Cost as stated by the source | Fit for Tethys |
|---|---|---|---|
| Priority-Flood (Barnes, Lehman & Mulla 2014) | Filled surface, spill elevations, watershed labels, optional flow directions. Depressions are removed, not represented. | "O(n) and O(n lg n) time" for integer and floating-point data; an improved variant "O(m lg m)" with m ≤ n, "up to 37% faster than the original". **[VERIFIED: abstract, arXiv 1511.04463]** | What `erosion.rs` does now. Adequate for routing during erosion; cannot represent a lake. |
| Basin graph + minimum spanning tree (Cordonnier, Bovy & Braun 2019) | Explicit graph of adjacent basins and their lowest passes; flow receivers updated inside depressions by a "simple", "carving" or "filling" strategy. | "a linear time complexity can be reached for the whole computation"; the Kruskal variant is O(n log n), the Mareš planar-graph (Borůvka-based) variant O(n). Benchmarked on a 16,384×16,384 grid on a Xeon Silver 4110; no numeric times in the text, only curves; authors state it "yields the best performance when used in landscape evolution models" and caution that the benchmarks are "an illustration of the theoretical complexities". **[VERIFIED: full text]** | The right routing operator inside the erosion loop: work is proportional to the pits, and the basin graph persists as a data structure (useful for DESIGN §5.4.1's "preserve the depression hierarchy"). The carving/filling choice changes where erosion propagates into a depression, which is a modelling decision. |
| Depression hierarchy + Fill–Spill–Merge (Barnes, Callaghan & Wickert 2020, 2021) | Binary tree of nested depressions with spill points; distributes a given water volume so depressions fill, spill into neighbours and merge. | "runs 90–2600 times faster (with a reduction in compute time of 2000–63 000 times) than the commonly used Jacobi iteration". **[VERIFIED: abstract]** | The right operator for *which basins hold lakes and at what level*. Note it distributes a fixed volume; it has no evaporation-versus-area feedback (see C). |

GPU alternative: FastFlow (Jain et al. 2024) computes discharge in "O(log n) iterations" and depression routing in "O(log² n) iterations", "under 55 ms on terrains up to 4096²" on an RTX A6000, with "a 5× speedup for flow routing and 34× to 52× speedup for depression routing compared to previous work on a 1024² terrain". Single flow direction only ("we cannot handle multiple recipients"), implicit erosion only for n = 1, and its semi-implicit deposition "comes at the cost of some material loss". **[VERIFIED: full text]**

**Flow-direction model.**

- D8/steepest descent (O'Callaghan & Mark 1984) is required by every O(n) implicit solver above and by Barnes's tile scheme. Hergarten & Pietrek (2023) argue D8 "harmonizes well" with a channel/hillslope split and "works well even when applied to the hillslopes". **[VERIFIED: abstract]**
- D∞ (Tarboton 1997): Prescott et al. (2025) find it "sufficiently biased along the cardinal and ordinal directions that it is unsuitable for some standard applications" and that Freeman's (1991) MFD "is superior to D∞ when tested against analytic solutions". **[VERIFIED: abstract]**
- MFD removes grid-aligned channels on hillslopes and reduces resolution dependence (Armitage 2019: distributing flow node-to-node "significantly reduced" resolution dependence; Pelletier 2010 on specific contributing area **[metadata only; content from memory and the repository's earlier note]**). Cost: an implicit solve on a DAG needs either an ordering (Anand, Hooshyar & Porporato 2020; Barnes 2019 supports multidirectional routing) or a sparse matrix solve (eSCAPE/goSPL: "implicit iterative algorithms defined in matrix form ... relies on the PETSc parallel library").

**[PROPOSAL]** Single-receiver D8 for the evolution loop and for the authoritative river graph (deterministic, tree-structured, matches the interval profile solver in the earlier research). Use MFD only as a diagnostic field (wetness, floodplain extent, vegetation) and at river mouths where DESIGN §5.4 wants distributaries. Add a rotated-terrain fixture (Prescott et al.) to §9, because D8 bias will show as cardinal/diagonal valleys at 400 m.

**Parallel and tiled accumulation.** Barnes (2017): tiles compute accumulation locally and, for each perimeter cell, where its flow path leaves the tile; a producer assembles one global perimeter graph, solves it, and returns offsets that each tile adds along downstream paths. "the new algorithm guarantees a fixed number of memory access and communication events per raster cell"; "~30% strong and weak scaling efficiencies up to 48 cores"; "With 48 cores, processing required 24 minutes wall-time (14.5 compute-hours)". It handles "only non-divergent flow metrics in which flow is directed to a single downstream neighbour". Correctness was tested against a serial implementation ("did not show any deviation from the authoritative answer"); "A formal proof of correctness is beyond the scope of this paper." **[VERIFIED: abstract (arXiv 1608.04431) and full text via ar5iv, read through a summarising fetch]** Note: the fetch summary reported the paper's Table 2 as 24.0 min for SRTM Global at 7.8 s per 10⁹ cells with Table 1 listing 1.9·10¹¹ cells, while the abstract says "two trillion (2·10¹²) cells". I did not resolve this; quote the 24-minute figure with that caveat.

Barnes (2016) does the same for Priority-Flood filling: "~60% strong and weak scaling efficiencies up to 48 cores"; 2·10¹² cells in "4.8 hours wall-time (9.3 compute-days)". **[VERIFIED: abstract, arXiv 1606.06204]**

Consequences for an infinite world: both algorithms are exact only for a finite raster whose every tile has been visited once, because accumulation at a point depends on its whole upstream basin. They support DESIGN §3's statement "Do not claim that overlap alone solves global hydrology", and they give a concrete data contract for the L2/L3 static products: per-tile perimeter records (flow direction, accumulation, exit link) plus one small global graph.

**Parallelising the implicit solver.** Barnes (2019) replaces Braun–Willett's stack order with level sets (all cells at the same graph distance from an outlet are independent). Quoted results, 120 time steps, SummitDev (2×10-core POWER8, Tesla P100): "43x faster (70s vs. 3,000s on a 10,000x10,000 input) than the previous state of the art"; best parallel CPU version 13× faster than serial Braun–Willett on the larger dataset; erosion is "an average of 75%" of serial wall time; "The outputs of all of the implementations have been compared and are identical" (the builds used fast-math; no bitwise claim is made). In that paper's tests depressions were not routed. **[VERIFIED: abstract; details via ar5iv full text read through a summarising fetch]** **[DERIVED]** 3,000 s / (10⁸ cells × 120 steps) = 250 ns per cell-step serial; 70 s gives 5.8 ns per cell-step on that GPU.

**Endorheic basins and lake water balance** are treated under C.

### B. Fluvial erosion and sediment

**Detachment-limited stream power, E = K A^m S^n.** Braun & Willett (2013) order nodes so each is solved after its receiver; implicit in time, O(n), unconditionally stable for a fixed receiver graph. **[VERIFIED: metadata; content from memory and from Barnes 2019/Hergarten 2020, who describe it]** Accuracy is another matter:

- First-order implicit upwinding smears knickpoints. Campforts & Govers (2015): finite-difference methods "inevitably suffer from numerical smearing"; a TVD finite-volume method "is much better capable of preserving propagating knickpoints". **[VERIFIED: abstract]** This matters directly for DESIGN §8.4 ("Preserve significant knickpoints ... as cascades or waterfalls").
- Routing changes limit the usable step. Hergarten (2020): the direct scheme is "unconditionally stable", but a change in flow direction introduces error and tracking flow-direction changes is the practical step criterion. Tzathas et al. (2024) found "we need to decrease the timestep proportionally to the cell size to prevent artifacts in the simulation" (230, 460, 980 iterations at 50, 25, 12 m cells for a 4.6 Myr steady state). **[VERIFIED: full text]**
- With m/n = 0.5 and no hillslope term the steady state is scale-free (Kwang & Parker 2017: "invariant to horizontal stretching"). **[VERIFIED: abstract]** Coupling to hillslope diffusion introduces grid dependence unless the fluvial term is rescaled (Hergarten 2020b gives "a power-law scaling relation for the fluvial incision term involving the threshold catchment size where fluvial erosion starts and the mesh width"). **[VERIFIED: abstract]** Theodoratos et al. (2018) give the characteristic length √(D/K), height U/K and time 1/K for m = 0.5, n = 1 (already in the repository's notes).

**Typical parameters as quoted by sources.**

| Source | Setting | Values |
|---|---|---|
| Stock & Montgomery (1999) **[VERIFIED: abstract]** | Field calibration, m = 0.4, n = 1 | K "10⁻⁷–10⁻⁶ m^0.2/yr for granite and metamorphic rocks", "10⁻⁵–10⁻⁴ m^0.2/yr for volcaniclastic rocks", "10⁻⁴–10⁻² m^0.2/yr for mudstones" |
| Cordonnier et al. (2016) **[VERIFIED: full text]** | 50×50 km graphics terrain | U = 5.0·10⁻⁴ m/yr, k = 5.61·10⁻⁷ yr⁻¹, δt = 2.5·10⁵ yr; "mountains were fully shaped after 50 iterations and the geometry stops evolving after 100–300 iterations" |
| Tzathas et al. (2024) **[VERIFIED: full text]** | 512², δx = 50 m | u = 10⁻³ m/yr, k = 2·10⁻⁵ m^(1−2m)/yr, m = 0.4, hillslope k_h = 0.1 m²/yr, critical slope 0.57; simulation dt = 10⁴ yr |
| Jain et al. (2024) **[VERIFIED: full text]** | 512², Δx = 32 m | Explicit Δt = 1,000 yr "at its upper stability limit" versus implicit Δt = 20,000 yr; 2048², Δx = 16 m, 100 iterations at Δt = 2,000 yr |
| Luo et al. (2026), LaMEM + FastScape 2.8.4 **[VERIFIED: full text]** | 100 km at 192²–384² cells | K_f = 1·10⁻⁶ m^0.2/yr reference (tests 10⁻⁷ and 10⁻⁵), m = 0.4, n = 1, K_d = 10⁻² m²/yr; thermo-mechanical steps "typically 10³ to 10⁴ years" subdivided into equal FastScape substeps |
| Roberts (2025) **[VERIFIED: full text]** | 128², 1 km cells | Δt = 1 Myr implicit (FastScape scheme) or 0.02 Myr explicit (Landlab) for 50 Myr |

Reading: K spans five orders of magnitude with lithology, so the erodibility multiplier matters more than m or n. n > 1 is commonly inferred from field data (Lague 2014; Harel et al. 2016) **[metadata verified; content from memory]**; `erosion.rs` already supports it by Newton iteration, as does fastscapelib's `spl_eroder` (Newton–Raphson, default tolerance 1e-3 **[VERIFIED: code]**).

**Sediment: erosion–deposition (ξ–q) and transport-limited.**

- Davy & Lague (2009): erosion and deposition fluxes with "a sediment transport length function ξ(q)"; reduces to detachment- or transport-limited end members depending on ξ. **[VERIFIED: abstract]**
- Yuan et al. (2019a): "an efficient (i.e., O(N) and implicit) method to solve their equation ... unconditionally stable even when large time steps are used". It needs iteration because local deposition depends on upstream net erosion. **[VERIFIED: abstract]** This is the scheme in FastScape 2.x (dimensionless deposition coefficient G).
- Hergarten (2020): a direct fully implicit solver for transport-limited and linear hybrid models, "linear (O(N)) under all conditions", "almost as efficient as the established implicit solver for detachment-limited erosion"; in his comparison at G = 1.6 the effort was "112 % vs. 534 %" (his direct scheme versus the Yuan iterative scheme, relative to one detachment-limited step) on a 5000×5000 grid. **[VERIFIED: full text]** n = 1 only for the direct version.
- SPACE (Shobe et al. 2017): simultaneous alluvium layer and bedrock, "explicitly calculating sediment erosion and deposition rather than relying on a flux-divergence (Exner) approach". **[VERIFIED: abstract]** Landlab ships `Space` and `SpaceLargeScaleEroder`. **[VERIFIED: documentation list]**
- Braun (2022) shows the transport-limited and ξ–q models "share the same steady-state solution" (a steep fan joining a shallower alluvial plain) with different response times. **[VERIFIED: abstract]**

**[PROPOSAL]** Bedrock + one sediment layer with the linear (n = 1 in the transport term) erosion–deposition model, solved with Hergarten's direct three-sweep scheme, implemented from the paper. It is conservative by construction, which turns DESIGN §9's sediment-budget fixture into a rounding-error test.

**Mass conservation in practice.** Pure stream power exports everything it erodes, so a "sediment budget" is only meaningful once deposition exists. Conservative operators (flux-form diffusion, Hergarten's solver) close to rounding error. The places mass is actually lost in published codes are the non-conservative shortcuts: FastFlow's semi-implicit deposition (quoted above), slope limiters that discard excess (as `erosion.rs` does, by design), and non-conservative remapping under horizontal advection. Campforts et al. (2017) show first-order advection of topography "suffer[s] from substantial numerical diffusion" and use a 2-D TVD finite-volume scheme for "lateral tectonic displacement". **[VERIFIED: abstract]** That is the step in DESIGN §5.3 ("conservatively remap surface/material state under horizontal motion") most likely to break the 0.1 % budget.

**Hillslopes.** Linear diffusion is solved implicitly with ADI (fastscapelib `diffusion_adi_eroder` **[VERIFIED: code]**); Roering et al. (1999) give the nonlinear law in which flux grows rapidly near a critical gradient **[VERIFIED: abstract]**; Landlab has `LinearDiffuser`, `TaylorNonLinearDiffuser`, `PerronNLDiffuse`, `DepthDependentDiffuser`. At 400–800 m cells real hillslopes are sub-grid, so diffusion acts as a regulariser and the critical-slope limiter already in `erosion.rs` carries most of the visual effect. **[ASSUMPTION: hillslope lengths of order 10²  m; not checked today.]**

**Drainage capture and divide migration.** Willett et al. (2014) introduce cross-divide χ contrasts as a measure of divide mobility **[VERIFIED: abstract]**; Whipple et al. (2017) caution that channel profiles respond quickly and "simple measures of cross-divide contrasts in topography are more robust metrics of divide mobility" **[VERIFIED: abstract]**. Goren et al. (2014, DAC) treat sub-grid divide migration analytically; Armitage (2019) compares against it. For Tethys: recomputing receivers every step on the current topography (as DESIGN §5.3 proposes initially) is what lets capture happen at all; divide positions are only as good as the cell size.

**Channel width, meanders, floodplains.** Leopold & Maddock (1953) downstream hydraulic geometry: width ∝ Q^b with b ≈ 0.5, depth ∝ Q^0.4, velocity ∝ Q^0.1 **[metadata verified; exponents from memory]**. The repository's earlier notes cover HyG, bedrock-versus-alluvial width and valley-floor width. Meandering: Howard & Knutson (1984) curvature-driven bank migration **[VERIFIED: abstract]**; McDonald & Cordonnier (2026) obtain "braided rivers, meanders, and deltas" from a stochastic momentum-conserving transport model at "51 ms for a 1024² px terrain" per iteration (Ryzen 5 9600X + RTX GPU), "overall simulation run times on the order of 1 to 10 minutes" — CUDA, stochastic. **[VERIFIED: full text]** Lateral bedrock erosion that widens valleys: Langston & Tucker (2018), Landlab `LateralEroder`.

**Knickpoints and waterfalls.** Two honest sources of a waterfall in a 400 m model: (a) a lithological contrast in K that holds a steep reach (stationary), and (b) a hanging tributary left by glacial or rapid trunk incision. A migrating transient knickpoint will have been smeared by a first-order implicit scheme. Analytical slope-patch solutions (Royden & Perron 2013; Steer 2021: "exact preservation of knickpoint shape throughout their migration") avoid the smearing for n = 1. **[VERIFIED: abstracts]**

**GPU and parallel LEM implementations.** Barnes 2019 (OpenACC, level sets), FastFlow 2024 (pointer jumping), Schott et al. 2023 (explicit, approximate routing; Jain et al. show it under-estimates drainage when noise is added to uplift), McDonald & Cordonnier 2026 (stochastic particles), GraphFlood (Gailleton et al. 2024, iterative 2-D hydraulics on the flow DAG), CHONK (Gailleton et al. 2024, cellular automaton + graph, lakes and provenance). I found no "FastScape GPU" release. **[ASSUMPTION: none exists as a maintained public code; a single search today found none.]**

### C. Closed basins, saline lakes and evaporites

**What the literature does.**

- Steady-state water balance on hypsometry. A closed lake's area adjusts until evaporation from the surface balances inflow plus direct precipitation. Mohammed & Tarboton (2012) for Great Salt Lake: "The only outflow is evaporation, which depends directly on lake area and salinity, both of which depend on lake volume. The lake's level, volume, and area adjust to balance, on average, precipitation and streamflow inflows by evaporation." They use "a Penman model adjusted for the salinity-dependent saturation vapor pressure". **[VERIFIED: abstract]**
- Spatially explicit steady state over many basins. Matsubara & Howard (2009): "iteratively routes runoff through depression to find a steady state solution"; reproduces Bonneville and Lahontan extents with "0.2°–5.8°C decreases in temperature and corresponding increases in precipitation from 2.0 to 1.0 times modern values". **[VERIFIED: abstract]**
- Transient response. Condom et al. (2004): for the Titicaca sub-catchment "the time required for the 100 m fall in lake-level ranges between 200 and 2000" (the Crossref abstract is cut off at that point; I read the unit as years) depending on the climate scenario. **[VERIFIED: abstract, truncated]** Mason et al. (1994) give the analytic equilibrium response time of a closed lake. **[VERIFIED: metadata; content from memory]**
- Geological-scale coupling. Garcia-Castellanos et al. (2003) model the Ebro Basin's long closed phase, lake level, and its capture "between 13 and 8.5 Ma as a result of lake capture by escarpment erosion and lake level rise associated with sediment accumulation and wetter climatic conditions". **[VERIFIED: abstract]** Garcia-Castellanos (2006) generalises this to climatic controls on internally drained basins. **[VERIFIED: metadata]** CHONK (Gailleton et al. 2024) handles the case "when a lake breaks the upstream–downstream continuum in the amount of sediment and water it receives and transmits". **[VERIFIED: abstract]**
- Spillover events. Lake Bonneville overflowed at Red Rock Pass; a web search today returned peak-discharge estimates of 0.85–1.0 million m³/s attributed to O'Connor (1993) and a lake-level drop of roughly 105–125 m depending on the source. **[VERIFIED: search summary of secondary sources only; the GSA Special Paper DOI 10.1130/SPE274 resolves, its content was not read.]** Lake Tauca on the Altiplano: search results attribute a highstand of "at least 3770 m from 16.5 to 15 ka" and an area of about 51,000 km² to Blard et al. (2011) and Quesada et al. (2015), and a 55,000 km² loss of water surface to Condom et al. (2004) **[the last verified in the abstract; the rest secondary]**.
- Salt. A Utah Geological Survey note (via search) puts the Great Salt Lake system's salt at "around 4.5 billion tons" and north-arm halite saturation at a density of about 1.22 g/cm³. **[VERIFIED: search summary only; the UGS page timed out.]** Brine evolution by successive mineral precipitation (carbonate, then gypsum, then halite) follows Hardie & Eugster's chemical-divide model **[UNVERIFIED: from memory; Eugster & Jones 1979, DOI 10.2475/ajs.279.6.609, resolves and is the closest verified citation]**. Langbein (1961) is the classic source on why closed-lake salinity varies. **[VERIFIED: metadata; content from memory]**

**Assessment of DESIGN §5.4.1.**

| Question | Finding |
|---|---|
| Is the water ODE standard? | Yes. dV/dt = Q_in + (P − E)·A(h) ± groundwater − spill on a monotone hypsometric curve is the model used by Mohammed & Tarboton, Condom et al. and (in steady form) Matsubara & Howard. |
| Is the solute ODE standard? | In form, yes (well-mixed box). Its closure terms (weathering flux, precipitation/redissolution thresholds) are not calibrated anywhere in DESIGN.md and each needs a source. |
| What is missing? | (1) **A permanent solute sink.** With only outflow export, M grows monotonically over geological time and every closed basin saturates. Real basins lose salt to burial under sediment and to wind deflation from dry playas **[from memory, Langbein 1961]**. Without that term the "groundwater-export case can remain fresh" fixture in §9 is the only route to a fresh closed lake. (2) **Salinity–evaporation feedback** (brine evaporates more slowly; in Mohammed & Tarboton's model). Second-order for a game. (3) **The steady-state solve.** DESIGN specifies time integration but the bake needs the fixed point. (4) **Multi-basin interaction.** Fill–Spill–Merge distributes a volume; it does not solve "inflow versus evaporation at the sill area". The steady state over a depression hierarchy needs its own bottom-up pass (below). (5) **Sediment infill** raising the basin floor and sill relationships over time (the Ebro mechanism). That one is supplied by the erosion–deposition operator if lakes are deposition sinks. |
| Is it over-engineered for a game? | The ODE integration, bidirectional groundwater terms and redissolution kinetics are, for a baked world. Lake response times of 10²–10³ yr against 10⁴–10⁵ yr macrosteps make the system quasi-static (and numerically stiff if integrated at the macrostep). What the player sees — lake or playa, fresh or salt, where the shoreline terraces are — follows from two or three steady states. |

**[PROPOSAL] Reduced-order closed-basin model for M4b.**

1. For every depression in the hierarchy keep the hypsometric curves A(h), V(h) up to its sill (already required for Fill–Spill–Merge).
2. Compute a *fill ratio* F = Q_in / (E_net · A_sill), with Q_in the routed runoff reaching the depression and E_net = E − P on open water. Process the hierarchy leaves-first: F ≥ 1 means the depression spills the surplus Q_in − E_net·A_sill to its neighbour (open lake, fresh); F < 1 means a terminal lake at the level where A(h) = Q_in / E_net (zero outflow). When two siblings both fill, treat the parent the same way with summed inflow.
3. Classify: open → fresh; closed with F close to 1 → fluctuating brackish/saline lake; closed with small F → playa or salt flat. Use a steady-state salinity proxy (solute supply divided by a loss rate that includes burial/deflation) instead of an accumulated inventory.
4. Shoreline terraces and spillover channels: repeat step 2 for a small number of prescribed wet and dry climate states (Matsubara & Howard's approach) and record the highest stillstand and whether the sill was overtopped. Incise the spillway only if the erosion model is run with the wet-state routing.
5. Evaporite thickness: accumulate (solute supply × time closed) / deposit density as a per-basin scalar and paint it over the driest-state lake floor. Label it "budgeted", not "simulated chemistry".

This keeps DESIGN's conservation fixtures (water in = evaporation + spill; solute in = stored + exported + buried) without time integration. Keep the ODE as an optional scenario tool. **[ASSUMPTION: a leaves-first steady-state pass over the depression hierarchy is correct for nested basins; I did not find it published in this exact form and it needs a fixture against a brute-force time integration.]**

### D. Coastal and marine morphodynamics

Time scale is the organising fact. Quaternary sea level moved by more than 100 m on 10⁵-yr cycles **[from memory]**, so most present coasts are a few thousand years old. A model stepping at 10⁴–10⁵ yr cannot "evolve" a barrier island; it can only supply the antecedent topography, the sediment and the forcing that a short-time-scale model or rule then acts on.

| Feature | Reference model(s) | Nature of the model | Grid-friendly and cheap? | Honest label in Tethys |
|---|---|---|---|---|
| Shelf, continental slope, marine basin fill | Yuan et al. 2019b (marine diffusion with river sediment input, "implicit and O(N)") **[metadata; content from memory]**; Landlab `SimpleSubmarineDiffuser`; goSPL; Badlands | Diffusion with depth-dependent coefficient, on the geological clock | Yes (ADI diffusion on the same grid) | **Simulated** (reduced-order) |
| Rias, estuary outlines, drowned archipelagos | None needed: flood the eroded fluvial topography at the final sea level | Geometry | Yes (a threshold plus connectivity) | **Simulated consequence** of erosion + sea-level history |
| Fjords | Kessler et al. 2008 (topographic steering of ice) **[metadata]**; Egholm et al. 2017 **[metadata]**; Cordonnier et al. 2023 produce fjords under "very large ice caps, about 1,000 m thick" on a 130×130 km terrain at 256 m **[VERIFIED: full text]** | Ice-sheet-scale flow + erosion, then drowning | Costly (see E) | Simulated only if the glacial operator ran; otherwise do not call them fjords (DESIGN §5.7 already says this) |
| Delta type (river-, wave-, tide-dominated) | Galloway (1975) ternary **[UNVERIFIED: from memory; no DOI]**; Nienhuis et al. 2015, 2020 quantify it by sediment-flux ratios **[metadata; content from memory]** | Classification from river sediment flux versus wave and tide reworking capacity | Yes (three scalars per river mouth) | **Classified** from simulated fluxes |
| Delta planform, distributaries, avulsion | DeltaRCM (Liang et al. 2015): "rule-based cellular morphodynamic model", "stochastic parcel-based cellular routing"; resolves "elongation, bifurcation, avulsion and migration" **[VERIFIED: abstract]**. pyDeltaRCM defaults: 5 km × 10 km domain, dx = 50 m, 2,000 water and 2,000 sediment parcels per step **[VERIFIED: code, `default.yml`]**. Seybold et al. 2007; Jerolmack & Mohrig 2007 and Edmonds & Slingerland 2007 for avulsion/bifurcation conditions | Stochastic cellular; needs a fine local grid and a seeded RNG | Moderately (local window, not continental) | **Simulated locally** if a DeltaRCM-like pass is run on a refinement window; otherwise "procedural, conditioned on classified delta type" |
| Sandy shoreline planform: capes, spits, sand waves | CEM (Ashton, Murray & Arnoult 2001; Ashton & Murray 2006): "one-contour-line numerical model"; high-angle waves give "an antidiffusional instability"; "cuspate coasts", "flying spits" **[VERIFIED: abstract]**; COVE (Hurst et al. 2015), vector one-line **[metadata]** | Exploratory one-line model, 10²–10⁴ yr | Yes on a raster shoreline; needs a wave climate (direction distribution) | **Simulated (short-time-scale pass)** if run; it legitimately creates spits and capes from a prescribed wave climate |
| Barrier islands | Lorenzo-Trueba & Ashton 2014: cross-shore barrier with overwash flux and shoreface response; "height drowning, width drowning, constant landward retreat, and a periodic retreat" **[VERIFIED: abstract]**; BRIE adds alongshore transport and inlets **[VERIFIED: abstract]**; Barrier3D adds dunes and storms **[VERIFIED: abstract]** | Profile/exploratory models answering "does a barrier survive sea-level rise" | Cheap, but they do not produce a map of where barriers are | **Rule-placed** where shelf slope, sand supply and wave exposure permit; use LTA14 only as an existence/width criterion. Not "simulated". |
| Salt marsh and mangrove platforms | Kirwan & Murray 2007: platform accretes so that "accretion rates everywhere equal to the rate of sea-level rise"; Morris et al. 2002; Fagherazzi et al. 2012 review; Kirwan et al. 2010 **[VERIFIED: abstracts except Morris (metadata)]** | Elevation relative to tidal frame + sediment + biomass feedback | The equilibrium result is cheap: platform sits near high tide where sediment supply suffices | **Habitat suitability rule** with an equilibrium platform elevation. DESIGN §5.7 already frames it this way; keep it. |
| Tidal channel networks | D'Alpaos et al. 2005 **[VERIFIED: abstract]** | Headward growth from a Poisson-type water-surface solve | Moderate, local | **Procedural** (dendritic generator constrained by tidal prism); do not label simulated |
| Rocky coasts, cliffs, platforms, headlands/bays | Sunamura (1992) **[UNVERIFIED: from memory, book]**; Trenhaile 2000 **[metadata]**; Anderson, Densmore & Ellis 1999 (terraces from wave dissipation + cliff retreat) **[VERIFIED: abstract]**; Limber & Murray 2011, Limber et al. 2014: headland amplitude from lithology differences, wave-energy focusing and beach buffering **[VERIFIED: abstract (2014)]**; Ashton et al. 2011 **[metadata]** | Cliff retreat rate ∝ wave power / rock strength; platform width from sea-level history | Yes: retreat distance per cell from exposure × erodibility × time at sea level | **Simulated (reduced-order)**: a retreat-distance field from rock strength and a fetch/exposure proxy is a fair use of these papers. Stacks, arches and caves stay volumetric decoration, as DESIGN says. |
| Reefs and atolls | Bosscher & Schlager 1992: light-limited growth versus depth **[VERIFIED: abstract]**; Toomey et al. 2013: profiles from sea-level history and accumulation rate **[metadata]**; Landlab `CarbonateProducer` | 1-D vertical accretion with subsidence and sea-level curve | Yes (per-column ODE) | **Simulated (reduced-order)** around subsiding volcanic islands where temperature permits; planform detail procedural |

Wave and tide forcing: none of these need ocean CFD, but all need a wave climate. **[PROPOSAL]** Derive exposure from fetch along a small set of wind directions (the same prevailing-wind field used for orographic rain) and a tidal-range field prescribed per ocean basin at L0. **[ASSUMPTION: fetch-limited exposure is an adequate proxy for game purposes; no source checked today.]**

### E. Climate, glaciation and ecology

**Orographic precipitation.**

- Smith & Barstad (2004), "A Linear Theory of Orographic Precipitation": precipitation is the terrain's Fourier transform multiplied by a transfer function containing airflow, conversion and fallout time delays and a moisture scale height. **[VERIFIED: metadata; description confirmed by the README of the MIT-licensed `orographic-precipitation` package as returned by search]** One FFT pair per wind state; assumes uniform wind and a periodic or padded domain; negative values are truncated.
- Roe (2005) reviews the mechanisms. **[VERIFIED: abstract]**
- Hergarten & Robl (2022), LFPM 1.0: "two vertically integrated moisture components (vapor and cloud water)" with linear, altitude-dependent exchange; predicts "both orographic precipitation at small scales and a large-scale decrease in precipitation over continental areas"; "of linear time complexity and increases the computing effort of efficient large-scale landform evolution models only moderately". **[VERIFIED: abstract]**

**[PROPOSAL]** LFPM-style upwind advection as the reference (it gives continentality as well as rain shadows and has no periodicity assumption); Smith–Barstad as a cross-check on single ranges. DESIGN §6.1's "Orographic model" neural candidate has no cost to remove.

**Cheap climate.** Zonal energy-balance models (North et al. 1981 **[VERIFIED: abstract]**) plus lapse rate give temperature; Köppen classes follow from monthly T and P by rule (Peel et al. 2007; Beck et al. 2018 **[VERIFIED: abstracts]**); runoff from P and potential evaporation by a Budyko-type curve (Zhang et al. 2001: "a simple two-parameter model", mean absolute error "42 mm or 6.0%" over 250+ catchments **[VERIFIED: abstract]**). That is enough to supply Q_in and E_net for section C.

**Glacial erosion.**

| Approach | Source statement | Cost statement | Comment |
|---|---|---|---|
| Shallow-ice approximation, erosion ∝ sliding | Braun et al. 1999 (ICE-CASCADE) **[VERIFIED: abstract exists; not re-read]**; Herman & Braun 2008 **[VERIFIED: abstract exists]**; MacGregor et al. 2000, Anderson et al. 2006 for overdeepenings and hanging valleys in 1-D **[metadata / abstract]** | Cordonnier et al. 2023: SIA "needs only 4.7 ms for one step, but the unfavorable stability conditions require smaller time steps (divided by 100 for a cell size of 32 m)" | Explicit diffusion-like stability limit; poor in steep terrain |
| Higher-order ice flow | iSOSIA (Egholm et al. 2011) **[VERIFIED: abstract exists]**; PISM hybrid SIA+SSA (Bueler & Brown 2009) | High; the reason for emulators | Research-grade |
| Learned ice-flow emulator | IGM (Jouvet et al. 2021): CNN "trained from data generated with hybrid SIA + SSA or Stokes ice flow models"; "up to 1000× faster than Stokes ones on Central Processing Units (CPU) with fidelity levels above 90%". Jouvet & Cordonnier 2023: physics-informed training "without requiring any data", demonstrated on a "2400x4000" grid. **[VERIFIED: abstracts]** | Cordonnier et al. 2023: 1024² step = 300 ms, "ice flow takes 87%"; learned flow "50× faster" than the reference optimisation; "≈ 2,000 steps"; "3.7 min at 512×512 resolution, 9.8 min at 1,024×1,024 and 37.5 min at 2,048×2,048" on Xeon E5-2650 + RTX GPU; "CPU drainage computation and GPU-CPU transfers represent almost 50%" **[VERIFIED: full text]** | The strongest precedent for a neural surrogate in this whole domain. GPU, float, not byte-deterministic. |
| Stream-power-like glacial law | Deal & Prasicek 2021: glacial erosion "in terms of catchment area, ice accumulation rate, and ice surface slope in a form that is similar to the classic stream power incision model"; "should enable glacial landscape evolution models that rival modern fluvial models in efficiency" **[VERIFIED: abstract]**. Hergarten 2021: E = K_g A_i^m S^n with ice flux as catchment-size equivalent, width ∝ flux^0.3, ELA-based ice fraction; "reproduces the occurrence of overdeepenings, hanging valleys, and steps at confluences at least qualitatively" **[VERIFIED: full text]** | Hergarten: CPU time factor "about 1.7" over fluvial with no ice, "about 2.7 if the topography is completely glaciated", 5000×5000 grid; "Simulations over several million years on lattices of several million nodes can be performed on standard PCs" | Deterministic, same O(n) machinery. Stated limits: "designed for valley glaciers", "will even fail completely, e.g., for piedmont glaciers", "cannot predict under which conditions U-shaped valleys occur" |

**[PROPOSAL]** Hergarten-style glacial stream power as the deterministic reference for alpine glaciation (hanging valleys, overdeepened lake basins, valley steps), with cross-section widening applied at refinement. Reserve an ice-flow emulator experiment for ice-cap/fjord provinces, where the cheap law is stated not to apply.

**Vegetation–erosion feedback.** Collins, Bras & Tucker (2004) and Istanbulluoglu & Bras (2005) couple vegetation cover to erosion thresholds and drainage density **[VERIFIED: abstracts exist; not re-read in detail]**; Cordonnier et al. (2017) do it for graphics over "a few centuries". For Tethys at geological steps the practical form is an erodibility/threshold modifier from the climate field. **[PROPOSAL]** Treat as a multiplier on K and on the channel-initiation threshold; do not build a dynamic vegetation model.

### F. Graphics-community implementations

| Paper | Algorithm | Resolution and runtime as stated | Verification |
|---|---|---|---|
| Génevaux et al. 2013 | River graph grown from the coast, watersheds, procedural terrain patches blended in a construction tree | Not extracted today | [VERIFIED: abstract] |
| Cordonnier et al. 2016 | Uplift map → stream graph on a triangulation → implicit stream power with lake overflow → feature-kernel blending | Per time step: 0.031 s (10,000 samples), 0.177 s (40,000), 0.401 s (90,000), 1.273 s (160,000); convergence 6.4 s, 35.4 s, 78.0 s, 252.0 s; "around 200 time steps"; Core i7 3 GHz, not "fully optimize[d]" | [VERIFIED: full text] |
| Cordonnier et al. 2017 | Layered material stack with erosion–vegetation feedback, event-based | Not extracted today | [VERIFIED: abstract] |
| Cordonnier et al. 2018 | Subsurface layers folded by uplift, then eroded | Not extracted today | [VERIFIED: metadata] |
| Galin et al. 2019 | Review of terrain modelling | — | [VERIFIED: abstract exists] |
| Paris et al. 2019 | Aeolian sand transport and abrasion for dunes | Interactive; numbers not extracted | [VERIFIED: abstract] |
| Schott et al. 2023 | GPU explicit stream power in the uplift domain with approximate drainage propagation | Numbers not extracted (HAL blocked the download). Jain et al. 2024 characterise it as needing "as many iterations as the node length of the longest river" and show its drainage is under-estimated with noisy uplift | [VERIFIED: abstract; MIT code repo exists] |
| Cordonnier et al. 2023 | Learned high-order ice flow + multi-scale advection + glacial and debris erosion | See table in E | [VERIFIED: full text] |
| Schott et al. 2024 | Multi-scale amplification: thermal, stream power and deposition at successive scales | Numbers not extracted today | [VERIFIED: abstract; MIT code repo exists] |
| Tzathas et al. 2024 | Analytical stream-power solutions on 2-D heightfields with multigrid; landslide and hillslope terms | Multigrid: 1.79 s (512²), 8.18 s (1024²), 33.65 s (2048²). Fixed-point (Steer 2021): 7.85 s, 70.89 s, 538.71 s. Stepping simulation (Cordonnier 2016 scheme): 55.52 s, 556.42 s, 4,799.44 s. Python + numba, Xeon E5-2650 v4. Limits: "does not enforce the time-continuity of the results"; sediment or n ≠ 1 "might prove challenging" | [VERIFIED: full text] |
| Jain et al. 2024 (FastFlow) | GPU pointer-jumping flow routing, Borůvka-style depression routing, implicit SPL | 512², 10 iterations, 0.1 s for 700,000 yr (versus 2.6 s for the CPU method of Cordonnier 2016); 2048², 200 iterations, "under 10 seconds"; "10 million year-old landscape requires 7.2s and .5s, for the explicit and our implicit scheme"; RTX A6000 | [VERIFIED: full text] |
| McDonald & Cordonnier 2026 | Stochastic particle transport with momentum; meanders, braids, deltas | 51 ms per iteration at 1024²; runs of 1–10 minutes; CUDA | [VERIFIED: full text] |

What graphics adds that geomorphology does not: converting a coarse stream graph into playable terrain (feature kernels, amplification), which is the bridge discussed in H.5.

---

## 4. Critical assessment of DESIGN.md

### H.1 Reference operators for M1 **[PROPOSAL]**

| Operator | Reference method | Why | Fixture from the literature |
|---|---|---|---|
| Flow routing with depressions | Single-receiver D8 + basin graph / MST (Cordonnier et al. 2019), carving or simple strategy selectable | O(n), keeps basins as data, already the model for the existing priority-flood code | Their escarpment test; random-noise pits; rotated cone and plane (Prescott et al. 2025) |
| Lake identification | Depression hierarchy + Fill–Spill–Merge (Barnes et al. 2020/2021) for volumes; steady-state pass of §3.C for climate-controlled levels | Distinguishes bed, water surface and spill | Two-bowl fixture (already specified in the earlier research note) + brute-force time integration |
| Discharge | Accumulation in stack order; fixed summation order | Deterministic | Tilted plane; tiled-versus-monolithic equality (Barnes 2017) |
| Incision | Implicit Braun–Willett, n = 1 closed form, Newton otherwise (as today) | Unconditionally stable; exists | Steady-state slope–area; knickpoint celerity K A^m for n = 1; time-step halving |
| Sediment | Linear erosion–deposition with Hergarten's (2020) direct implicit scheme | O(n), no inner iteration, conservative | Fan + alluvial plain steady state (Braun 2022 gives a 1-D analytic expression); closed-box mass balance |
| Hillslope | Implicit ADI linear diffusion + the existing critical-slope limiter | Regulariser at 400 m | Analytic diffusion of a step or Gaussian; characteristic scales of Theodoratos et al. 2018 |
| Marine (M4, but design the hook now) | Depth-dependent diffusion of river-delivered sediment (Yuan et al. 2019b) | Same grid, implicit | Closed-box mass balance; prograding clinoform shape |

Every row should be implemented from the paper, not from GPL source.

### H.2 Grid sizes, time steps, step counts

- Published working points cluster at: 128²–512² cells for method papers; 1024²–2048² for graphics results; 5000²–10,000² for scaling tests (Hergarten 2020/2021; Barnes 2019); 16,384² for routing benchmarks (Cordonnier et al. 2019).
- Time steps: 10³–10⁴ yr at 16–50 m cells (Jain; Tzathas); 2.5·10⁵ yr on a 50 km graphics terrain (Cordonnier 2016); 1 Myr at 1 km (Roberts). DESIGN §5.3's "tens to hundreds of thousands of years" matches the coarse-grid end.
- Step counts: 50–300 to shape and settle a range from uplift (Cordonnier 2016); 230–980 for a 4.6 Myr steady state at 50–12 m (Tzathas); 120 in Barnes's benchmark; 50 in the Tethys preview.
- **[DERIVED]** Using the repository's own measurement (13.3 s, 1,536², 50 steps), a 6,144² grid (the 800 m playable square) for 200 steps scales linearly to roughly 14 minutes single-threaded. This is the same range the creation ledger already gives (4.2–34 min). It says the erosion loop deserves parallelisation and an O(n) router; it does not say the solve is intractable.

### H.3 Where DESIGN.md is wrong, unsupported or over-ambitious

1. **§6.1 "Surface-evolution FNO ... First AI experiment".** Unsupported by the one direct precedent (Roberts 2025): valley networks lost, sinks introduced, no reported speed-up, and the implicit solver it would replace took 2.4 s for the whole 50 Myr reference. §6.2 then says to "preserve deterministic flow accumulation and topology; use the model to approximate a costly erosion or transport operation only" — but once routing and accumulation are deterministic, the remaining incision update is a closed-form expression per cell. There is no costly operation left. The §9 gate ("at least 2× end-to-end speedup of the targeted operator workflow") is sound; I see no published basis to expect the incision surrogate to pass it.
2. **§5.3 "choose dt from stability ... error controls" and "reject/retry with smaller dt".** The implicit fluvial and diffusion operators are unconditionally stable; conservative operators cannot fail a mass budget except by a bug. Adaptive stepping driven by error estimates adds state and complicates determinism. The literature's practical criterion is accuracy against routing change (Hergarten 2020; Tzathas 2024: dt ∝ cell size). **[PROPOSAL]** Fixed, profile-pinned dt schedule chosen by a convergence study; keep reject/retry only for the neural path.
3. **§5.4.1** — see §3.C: needs a steady-state formulation and a permanent solute sink; the ODE as written makes all old closed lakes hypersaline.
4. **§5.7 "Add a conservative coastal/marine operator to the shared geological clock" for barriers, beaches, marsh.** Time-scale mismatch (§3.D). Only marine deposition and sea-level change belong on that clock.
5. **§5.7 / §9 "Delta/estuary: discharge and sediment partitions conserve input".** Conserving partitions is easy; producing a believable distributary network from a 400 m LEM is not what LEMs do. DeltaRCM's default cell is 50 m with stochastic parcels. Expect a separate local model or a procedural generator conditioned on delta class.
6. **§8.4 "Preserve significant knickpoints".** A first-order implicit scheme will have diffused transient knickpoints (Campforts & Govers 2015). Either adopt a less diffusive scheme for the profile, or derive waterfalls from stationary causes (lithology steps, hanging valleys) which survive the numerics.
7. **§5.4 "allow coastal distributaries via a dedicated multi-receiver mass-conserving representation".** Compatible with the literature only outside the implicit solve: every O(n) implicit scheme cited requires single receivers (stated explicitly as a limitation by Jain et al. 2024). Keep multi-receiver flow as a post-routing representation at mouths.
8. **§9 "Sediment budget ... relative residual ≤0.1% of gross mobilized mass".** Loose for conservative operators (expect rounding error) and possibly unreachable for the horizontal-advection remap unless that step is flux-form. Split the tolerance by operator.
9. **§3 land-crossing boundary contracts for evolving erosion.** The precomputed "coarse directed drainage graph over a bounded parent catchment" fixes *today's* routing. During time evolution base level at an interface changes with both sides. I found no published exact decomposition. Macroregions bounded by ocean, or a full coarse parent evolution that children refine without changing its outlets, are the options the literature supports.
10. **§2 scale statement.** DESIGN quotes the README default "50 m/block, 8-block cells (400 m)"; the repository's current planning note works at 25 m per block horizontally and about 5 m per block vertically (`phase-3-simulated-rivers.md` §1). At 25 m/block a 400 m cell is 16 blocks. The river-width discussion below depends on which is true.

### H.4 What is missing that is cheaper

- Analytical/time-jump stream-power solutions (Steer 2021; Tzathas et al. 2024) — as a fast preview, as an initial condition close to steady state, and as an independent check on the stepping solver.
- Hergarten's direct transport-limited solver (no inner iterations).
- Stream-power-like glacial erosion (Hergarten 2021; Deal & Prasicek 2021).
- LFPM (Hergarten & Robl 2022) for precipitation with continentality.
- Level-set parallelism (Barnes 2019) and tiled accumulation/filling (Barnes 2016/2017) before any GPU or ML.
- Flux-ratio delta classification (Nienhuis et al.) instead of simulating every delta.
- Steady-state closed-basin solve instead of ODE integration.

### H.5 From geological hydrology to block-scale rivers

The gap: the simulation resolves channels only as one-cell-wide lines of 400 m (8 or 16 blocks), while VISION §5 asks for streams 2–5 blocks wide, tributaries 5–20 and main rivers 25–150. Physical hydraulic geometry gives widths of metres to hundreds of metres, i.e. below one block to a few blocks at 25–50 m/block. So width in blocks cannot come from physics at the simulation scale; it is an artistic mapping of discharge rank, exactly as DESIGN §5.4 says ("apply minimum playable sizes only at the interpretation layer").

How the literature bridges it:

1. **Treat rivers as sub-grid lines in the model.** Hergarten (2020b) "Rivers as linear elements"; Pelletier (2010) specific contributing area; Armitage (2019). The cell carries discharge and slope; width is a derived attribute. This is why coarse cells are acceptable for the *network*.
2. **Extract a vector network and rebuild terrain around it.** Génevaux et al. (2013) and Cordonnier et al. (2016) both go graph → primitives/kernels → heightfield; Peytavie et al. (2019, in the repository's notes) carve beds and build a flow-effect tree. This matches the repository's Portolan-style plan (polylines with width, bed and water height).
3. **Amplify between scales with erosion-consistent detail.** Schott et al. (2024): thermal, stream-power and deposition approximations at successive scales (MIT code). This is DESIGN §7.2 Baseline A.
4. **Keep contributing area consistent across scales.** Tiled accumulation with perimeter exchange (Barnes 2017) and the outlet-pinning rule already written in `phase-3-simulated-rivers.md` §1.
5. **Scale width by rank, validate with hydraulic geometry exponents.** Use w ∝ Q^0.5 for *relative* widths so tributaries and trunks keep believable proportions, then map to block ranges and report clamping.
6. **Water surface.** The interval feasibility solver from the Rolling Highlands notes; optionally GraphFlood-style 2-D depths (Gailleton et al. 2024) on a local window if braided or flooded reaches are wanted.

Headwater streams below the channel-initiation area of the coarse grid (2–5 block creeks) are not in the simulated network at all. They must come from refinement-scale routing on amplified terrain or from a Dendry-like generator bound to coarse anchors, and should be labelled procedural.

### H.6 Is there a bottleneck for a neural surrogate?

Published timings for the deterministic operators:

| Operation | Timing as published | Source |
|---|---|---|
| Implicit SPL, serial, incl. routing without depressions | 3,000 s for 10,000² × 120 steps (POWER8) | Barnes 2019 |
| Same, GPU level-set | 70 s | Barnes 2019 |
| Implicit SPL reference, 128², 50 Myr | 2.4 s (2.6 GHz Core i7); explicit Landlab 24.3 s | Roberts 2025 |
| Flow + depression routing, GPU | under 55 ms up to 4096² | Jain et al. 2024 |
| Full erosion + deposition, GPU | 2048², 200 iterations, under 10 s | Jain et al. 2024 |
| Coupled glacial–fluvial, CPU | 1.7–2.7× the fluvial cost on 5000² | Hergarten 2021 |
| Analytical time jump, CPU | 1.79 s at 512²; 33.65 s at 2048² | Tzathas et al. 2024 |
| Tiled D8 accumulation | 24 min wall on 48 cores for the largest dataset (see caveat in §3.A) | Barnes 2017 |
| FastScape inside a 3-D thermo-mechanical run | 244 s of 989 s (plume, 64 cores); 1,928 s of 10,561 s (subduction, 256 cores) | Luo et al. 2026 |
| Learned ice flow versus Stokes | "up to 1000× faster" on CPU | Jouvet et al. 2021 |
| Learned ice flow in a terrain pipeline | 87 % of a 300 ms step at 1024² even after emulation | Cordonnier et al. 2023 |

Reading: for routing + incision + deposition the deterministic methods are already linear and fast, and the difficult part (non-local, discontinuous drainage topology) is the part a spectral operator handles worst. In the coupled tectonic runs of Luo et al., surface processes are a minority of the cost; the thermo-mechanical solve dominates. Ice flow is the one surface process where an emulator has a published, large win. **[PROPOSAL]** Order of ML experiments: (1) visual refinement/amplification (quality, not speed); (2) ice-flow emulator for ice-cap provinces; (3) deformation surrogate (outside this document's scope); and drop the erosion FNO unless the M1 profile shows something unexpected.

---

## 5. Reference software

Versions are the latest on PyPI or crates.io today, or the repository's last push date where no package exists. Licences are the SPDX identifiers reported by the GitHub API or the package index today. "Reference" = run offline as a separate program to produce comparison outputs. "Dependency" = link or vendor into the closed-source engine.

| Software | Version / activity | Licence (SPDX) | Language | Maturity | Reference implementation | Training-data generator | Dependency |
|---|---|---|---|---|---|---|---|
| fastscapelib (C++/Python) | 0.3.0; pushed 2026-12-07 | GPL-3.0 | C++17 header-only, Python | Small active project. Raster, profile, triangular-mesh and HEALPix grids; `single_flow_router`, `multi_flow_router`, `pflood_sink_resolver`, `mst_sink_resolver` (basic/carve); `spl_eroder`, `diffusion_adi_eroder`. No sediment eroder in this library. **[VERIFIED: code]** | Yes: best match for routing + SPL fixtures | Yes (detachment-limited only) | **No** (GPL) |
| fastscapelib-fortran (FastScape 2.x) | 2.8.4 cited by Luo et al. 2026; pushed 2024-11 | GPL-3.0 | Fortran | The code used in published coupled models; has Yuan et al. deposition and marine | Yes: sediment and marine reference | Yes | **No** |
| fastscape (xarray-simlab framework) | 0.1.0 | BSD-3-Clause | Python | Wrapper; depends on the GPL Fortran library | Yes | Yes | No (BSD wrapper over GPL core) |
| Landlab | 2.12.0; pushed today | MIT | Python/Cython | Mature, broad. Relevant components listed in the docs: `FlowAccumulator`, `FlowDirectorD8/DINF/MFD/Steepest`, `DepressionFinderAndRouter`, `LakeMapperBarnes`, `PriorityFloodFlowRouter`, `SinkFillerBarnes`, `LossyFlowAccumulator`, `FastscapeEroder`, `StreamPowerEroder`, `StreamPowerSmoothThresholdEroder`, `ErosionDeposition`, `Space`, `SpaceLargeScaleEroder`, `SharedStreamPower`, `SedDepEroder`, `GravelBedrockEroder`, `LateralEroder`, `LinearDiffuser`, `TaylorNonLinearDiffuser`, `PerronNLDiffuse`, `DepthDependentDiffuser`, `TransportLengthHillslopeDiffuser`, `BedrockLandslider`, `AdvectionSolverTVD`, `SimpleSubmarineDiffuser`, `CarbonateProducer`, `TidalFlowCalculator`, `Flexure`, `gFlex`, `Vegetation`, `ListricKinematicExtender`, `ChiFinder`, `SteepnessFinder`, `ChannelProfiler`. No glacial component is listed. **[VERIFIED: documentation list]** | Yes: widest set of independent operators | Yes; licence is the friendliest for derived data | Not a Rust dependency; MIT permits reading and porting with attribution |
| goSPL | 2026.7.14 | GPL-3.0 (docs: "GPL-licensed") | Python, PETSc/MPI | Active; global unstructured mesh; used for Salles et al. 2023 | Global source-to-sink behaviour | Possible, heavy install | **No** |
| Badlands | 2.3.1; pushed 2026-05 | **Conflicting**: GitHub reports LGPL-3.0; PyPI licence field begins "GNU GENERAL PUBLIC LICENSE" | Python/Fortran | Mature, TIN-based, marine + stratigraphy | Yes | Possible | **No** until the licence text is read |
| pyDeltaRCM | 2.3.0; pushed 2026-10 | MIT | Python (numba) | Maintained; stochastic | Yes, for delta planform | Yes | Port permissible under MIT; algorithm is also published |
| CEM (`csdms-contrib/cem`) / pymt | CEM pushed 2026-07; pymt (CSDMS) repo pushed 2024-10 | MIT / MIT | C / Python | CEM is long-lived exploratory code. Note the PyPI package named `pymt` is an unrelated multitouch library (LGPL) | Yes | Possible | Port permissible |
| COVE | v1.0.0 (2016) | GPL-3.0 | C++ | Dormant | Marginal | No | **No** |
| Barrier3D | 2.0.1; pushed 2025-07 | **Conflicting**: GitHub GPL-3.0; PyPI classifier MIT with GPL text in the licence field | Python | Research code | Only as behaviour reference | No | **No** until resolved |
| CASCADE, BRIE (UNC-CECL) | pushed 2026-12 | MIT, MIT | Python | Research code | Barrier behaviour | No | Not needed |
| RichDEM (C++) | py 0.3.4; pushed 2026-12 | GPL-3.0 | C++/Python | Mature; Priority-Flood family, FSM | Yes: gold fixtures for filling/accumulation | Yes | **No** |
| richdem-rs (crate `richdem`) | 0.2.1, created 2026-11-20 | GPL-3.0-only | Rust | Three weeks old; claims bit-for-bit match with C++ for all but D∞; includes depression hierarchy and FSM **[VERIFIED: README]** | Yes: convenient offline oracle from Rust tests **run as a separate binary** | — | **No. Do not add to Cargo.toml.** |
| Barnes2020-FillSpillMerge | pushed 2024-05 | MIT (repo); its headers `#include <richdem/...>` (GPL-3.0) and the depression-hierarchy submodule, whose licence I could not check (API rate limit) | C++ | Paper code, "97 % test coverage" | Yes | — | Trap: MIT file, GPL includes |
| Barnes2019-Landscape; Barnes2016-ParallelFlowAccum | 2019; archived | **No licence file** (GitHub: none) | C++ | Paper code | Read the papers; code may be run but not copied | — | **No** |
| pysheds | 0.5 | GPL-3.0 | Python/numba | Popular | Cross-check on real DEMs | — | **No** |
| WhiteboxTools | py 2.3.6; pushed 2026-05 | MIT | Rust | Mature; breaching (Lindsay 2016), D8/D∞/FD8, many hydrology tools | Yes, especially breach-versus-fill | — | Technically possible (Rust, MIT) but it is a CLI application, not a library; port individual algorithms with attribution if wanted |
| TopoToolbox 3 / libtopotoolbox / pytopotoolbox | MATLAB pushed 2026-12; py 0.0.12 | GPL-3.0 | MATLAB / C / Python | Mature analysis (χ, ksn, knickpoints, TTLEM) | Yes: analysis metrics for validation | — | **No** |
| LSDTopoTools2 | pushed 2023-06 | GPL-3.0 | C++ | Mature analysis; less active | Channel-head, χ, valley-width metrics | — | **No** |
| DAGGER / scabbard (Gailleton) | daggerpy 0.0.17; pushed 2025-07 | GPL-3.0 / MIT (scabbard depends on DAGGER) | C++ / Python | Research | GraphFlood reference | — | **No** |
| CHONK | pushed 2025-05 | No licence | — | Prototype | Read the paper | — | **No** |
| OpenLEM (Hergarten) | — | Not stated on the article pages **[UNVERIFIED]** | C++ | Author's research code | Yes if licence allows | — | Unknown |
| PISM | pushed 2026-11; version not checked | GPL-3.0 | C++/PETSc | Mature ice-sheet model | Ice-sheet reference only | Heavy | **No** |
| IGM | 3.3.0; pushed today | GPL-3.0 | Python (GPU) | Active; modules listed in docs include `iceflow`, `smb`, `enthalpy`, `glerosion`, `gflex`, `avalanche`, `particles` **[VERIFIED: docs navigation]** | Yes: glacier + erosion reference | Yes: the natural generator for an ice-flow emulator | **No**; weights and outputs need their own review |
| OGGM | 1.6.3 | BSD-3-Clause | Python | Mature flowline model | Mass balance / ELA climatology | — | Not needed |
| CAESAR-Lisflood / HAIL-CAESAR | HAIL-CAESAR pushed 2025-08 | GPL-3.0 (HAIL-CAESAR; CAESAR-Lisflood itself not checked) | C# / C++ | Mature reach-scale hydrodynamic LEM | Reach-scale floodplain behaviour only | No (event time scales) | **No** |
| `orographic-precipitation` | 1.0 line on PyPI | MIT (as reported by search; not API-checked) | Python | Small | Yes: Smith–Barstad | Yes | Port permissible |
| H-Schott/StreamPowerErosion, MultiScaleErosion | pushed 2026-09 / 2026-11 | MIT, MIT | C++/GLSL | Paper code | Visual reference; amplification | — | Port permissible |
| erosiv/geotransport | pushed 2026-07 | MIT | Python/CUDA | Paper code | Meander/braid reference | — | CUDA-bound |
| Tzathas et al. code | gitlab.inria.fr/landscapes/analytical-terrains | Not checked **[UNVERIFIED]** | Python/numba | Paper code | Yes | — | Unknown |

**Rust crates found on crates.io today [VERIFIED: code/metadata].**

| Crate | Version | Licence | Notes |
|---|---|---|---|
| `richdem` | 0.2.1 | GPL-3.0-only | See above. Unusable as a dependency. |
| `oxscape`, `oxscape_tile`, `oxscape_erode` | 0.1.1 / 0.0.2 / 0.1.0 | MIT OR Apache-2.0 | Codeberg project implementing Barnes 2016/2017 tiling and Barnes 2019 level-set erosion in Rust with rayon. Early stage (tile README is working notes; `oxscape_erode` is 583 lines). Its erosion module describes itself as "an almost-direct port of Barnes", whose source repository carries no licence — a provenance question to settle before relying on it. Worth reading as a design reference; not a production dependency. |
| `fastlem` | 0.1.4 (2024-01) | MPL-2.0 | Simplified LEM for procedural terrain; no repository link in crate metadata; file-level copyleft. |
| `lidar` | 0.7.0 | MIT | Nested depression delineation (level-set method port). |
| `hydro-analysis` | 0.2.3 | MIT | DEM hydrology utilities. |
| `taudem-fast` | 0.1.2 | GPL-3.0-only | TauDEM port. |
| `terrain-generator` | 0.3.1 | Apache-2.0 | Noise + hydraulic erosion + river extraction; not an LEM. |
| `oxigeo-terrain`, `terrand-rs`, `sedlink-core` | various | not all checked | GIS terrain analysis. |

No crate offers a deterministic, permissively licensed, maintained LEM core. Tethys's own `erosion.rs` is ahead of them for its purpose.

---

## 6. Licence guidance

Not legal advice. **[ASSUMPTION: standard readings of the licences; the owner should confirm with counsel before distribution.]**

1. **Algorithms are not the code.** Implementing Priority-Flood, the basin-graph router, Fill–Spill–Merge, Braun–Willett, Hergarten's solver, LFPM, etc. from the published papers is the safe route for a closed-source engine. Do not translate GPL source files into Rust; that is a derivative work.
2. **Offline reference use is separable.** Running GPL programs (fastscapelib, RichDEM, IGM, goSPL) as separate tools to produce comparison rasters or training trajectories does not place Tethys under the GPL, provided no GPL code is linked, vendored or shipped. Keep these under `research/` with their own environments, never in the Cargo workspace or the mod JAR.
3. **Traps found today.**
   - `richdem` on crates.io is GPL-3.0-only. One `cargo add` would contaminate the engine.
   - The Fill–Spill–Merge repository is MIT but includes RichDEM (GPL-3.0) headers; compiling it yields a GPL-encumbered binary.
   - Barnes's 2016 and 2019 paper repositories have no licence file: default copyright applies, so they may be read but not copied. `oxscape_erode` (MIT/Apache) says it is a near-direct port of that code.
   - `fastscape` (BSD-3) is a thin layer over GPL `fastscapelib-fortran`.
   - Badlands and Barrier3D carry conflicting licence metadata between GitHub and PyPI.
   - The PyPI name `pymt` is not CSDMS pymt.
   - MPL-2.0 (`fastlem`) is file-level copyleft: usable as an unmodified dependency, but modified files must be published.
   - LGPL with Rust's static linking is impractical for a closed binary.
4. **Model weights.** Weights trained on outputs of a GPL simulator are generally not treated as a derivative of the simulator's code, but DESIGN §6.3.1 is right to keep provenance; pretrained IGM emulator weights would need their own licence check.

---

## 7. Annotated bibliography

"Contribution" is what the item gives Tethys. Status uses the labels defined at the top.

### Flow routing, depressions, parallel hydrology

| Citation | DOI / URL | Contribution to Tethys | Status |
|---|---|---|---|
| Barnes, Lehman & Mulla (2014). Priority-Flood. *Computers & Geosciences* | 10.1016/j.cageo.2013.04.024 · arXiv 1511.04463 | Baseline depression filling/labelling; what `erosion.rs` routing derives from | [VERIFIED: abstract (arXiv)] |
| Barnes (2016). Parallel Priority-Flood depression filling for trillion cell DEMs. *Computers & Geosciences* | 10.1016/j.cageo.2016.07.001 · arXiv 1606.06204 | Tile + perimeter-graph filling for L2/L3 | [VERIFIED: abstract (arXiv)] |
| Barnes (2017). Parallel non-divergent flow accumulation for trillion cell DEMs. *Environmental Modelling & Software* | 10.1016/j.envsoft.2017.02.022 · arXiv 1608.04431 | Tile + perimeter-graph accumulation; data contract for region seams | [VERIFIED: abstract; full text via summarising fetch] |
| Barnes (2019). Accelerating a fluvial incision and landscape evolution model with parallelism. *Geomorphology* | 10.1016/j.geomorph.2019.01.002 · arXiv 1803.02977 | Level-set parallel implicit SPL; published timings | [VERIFIED: abstract; full text via summarising fetch] |
| Barnes, Callaghan & Wickert (2020). Computing water flow through complex landscapes – Part 2: depression hierarchies. *ESurf* 8 | 10.5194/esurf-8-431-2020 | Persistent nested-depression data structure | [VERIFIED: abstract] |
| Barnes, Callaghan & Wickert (2021). Part 3: Fill–Spill–Merge. *ESurf* 9 | 10.5194/esurf-9-105-2021 | Lake volumes, spill and merge | [VERIFIED: abstract] |
| Cordonnier, Bovy & Braun (2019). A versatile, linear complexity algorithm for flow routing in topographies with depressions. *ESurf* 7 | 10.5194/esurf-7-549-2019 | O(n) router for the erosion loop; carving vs filling | [VERIFIED: full text] |
| Zhou, Sun & Fu (2016). An efficient variant of the Priority-Flood algorithm. *Computers & Geosciences* | 10.1016/j.cageo.2016.02.021 | Faster Priority-Flood variant (used by oxscape) | [VERIFIED: metadata] |
| Wei, Zhou & Dong (2018). Efficient Priority-Flood depression filling in raster DEMs. *Int. J. Digital Earth* | 10.1080/17538947.2018.1429503 | Benchmark baseline in Cordonnier et al. | [VERIFIED: metadata] |
| Lindsay (2015/2016). Efficient hybrid breaching-filling sink removal methods. *Hydrological Processes* | 10.1002/hyp.10648 | Breaching alternative to filling | [VERIFIED: metadata] |
| O'Callaghan & Mark (1984). The extraction of drainage networks from digital elevation data. *CVGIP* | 10.1016/S0734-189X(84)80011-0 | D8 | [VERIFIED: metadata] |
| Quinn et al. (1991). *Hydrological Processes* | 10.1002/hyp.3360050106 | MFD | [VERIFIED: abstract exists] |
| Freeman (1991). Calculating catchment area with divergent flow. *Computers & Geosciences* | 10.1016/0098-3004(91)90048-I | MFD | [VERIFIED: metadata] |
| Tarboton (1997). A new method for the determination of flow directions and upslope areas. *WRR* | 10.1029/96WR03137 | D∞ | [VERIFIED: abstract exists] |
| Prescott et al. (2025). An evaluation of flow-routing algorithms for calculating contributing area on regular grids. *ESurf* 13 | 10.5194/esurf-13-239-2025 | D∞ bias; rotated-terrain fixtures | [VERIFIED: abstract] |
| Pelletier (2010). Minimizing the grid-resolution dependence of flow-routing algorithms. *Geomorphology* | 10.1016/j.geomorph.2010.06.001 | Specific contributing area | [VERIFIED: metadata] |
| Armitage (2019). Flow as distributed lines within the landscape. *ESurf* 7 | 10.5194/esurf-7-67-2019 | Resolution dependence of SFD vs MFD | [VERIFIED: abstract] |
| Anand, Hooshyar & Porporato (2020). Linear layout of multiple flow-direction networks. *Env. Modelling & Software* | 10.1016/j.envsoft.2020.104804 | Implicit solve on MFD DAGs | [VERIFIED: metadata] |
| Jain, Kerbl, Gain, Finley & Cordonnier (2024). FastFlow. *Computer Graphics Forum* 43(7) | 10.1111/cgf.15243 | GPU routing timings; SFD/n = 1 limits | [VERIFIED: full text] |
| Gailleton et al. (2024). GraphFlood 1.0. *ESurf* 12 | 10.5194/esurf-12-1295-2024 | 2-D steady hydraulics on the flow graph | [VERIFIED: abstract] |
| Davy, Croissant & Lague (2017). A precipiton method to calculate river hydrodynamics. *JGR-ES* | 10.1002/2016JF004156 | Alternative hydraulic solver | [VERIFIED: abstract exists] |

### Fluvial erosion, sediment, hillslopes

| Citation | DOI / URL | Contribution | Status |
|---|---|---|---|
| Braun & Willett (2013). A very efficient O(n), implicit and parallel method to solve the stream power equation. *Geomorphology* | 10.1016/j.geomorph.2012.10.008 | The incision solver in `erosion.rs` | [VERIFIED: metadata; content from memory and secondary descriptions] |
| Howard (1994). A detachment-limited model of drainage basin evolution. *WRR* | 10.1029/94WR00757 | Origin of the detachment-limited LEM | [VERIFIED: abstract exists] |
| Whipple & Tucker (1999). Dynamics of the stream-power river incision model. *JGR-SE* | 10.1029/1999JB900120 | Steady-state and response-time scaling for fixtures | [VERIFIED: abstract exists] |
| Stock & Montgomery (1999). Geologic constraints on bedrock river incision using the stream power law. *JGR-SE* | 10.1029/98JB02139 | K by lithology | [VERIFIED: abstract] |
| Lague (2014). The stream power river incision model: evidence, theory and beyond. *ESPL* | 10.1002/esp.3462 | Limits of the SPL; thresholds; n | [VERIFIED: abstract exists; content partly from memory] |
| Harel, Mudd & Attal (2016). Global analysis of the stream power law parameters. *Geomorphology* | 10.1016/j.geomorph.2016.05.035 | Global n, K | [VERIFIED: metadata; content from memory] |
| Davy & Lague (2009). Fluvial erosion/transport equation of landscape evolution models revisited. *JGR-ES* | 10.1029/2008JF001146 | ξ–q erosion–deposition | [VERIFIED: abstract] |
| Yuan, Braun, Guerit, Rouby & Cordonnier (2019a). A new efficient method to solve the stream power law model taking into account sediment deposition. *JGR-ES* | 10.1029/2018JF004867 | Implicit O(N) erosion–deposition | [VERIFIED: abstract] |
| Hergarten (2020a). Transport-limited fluvial erosion – simple formulation and efficient numerical treatment. *ESurf* 8 | 10.5194/esurf-8-841-2020 | Direct implicit TL/hybrid solver; cost comparison | [VERIFIED: full text] |
| Braun (2022). Comparing the transport-limited and ξ–q models. *ESurf* 10 | 10.5194/esurf-10-301-2022 | Analytic fan/plain steady state for a fixture | [VERIFIED: abstract] |
| Shobe, Tucker & Barnhart (2017). The SPACE 1.0 model. *GMD* 10 | 10.5194/gmd-10-4577-2017 | Bedrock + alluvium formulation | [VERIFIED: abstract] |
| Campforts & Govers (2015). Keeping the edge. *JGR-ES* | 10.1002/2014JF003376 | Knickpoint smearing | [VERIFIED: abstract] |
| Campforts, Schwanghart & Govers (2017). TTLEM 1.0. *ESurf* 5 | 10.5194/esurf-5-47-2017 | Numerical diffusion in advection of topography | [VERIFIED: abstract] |
| Kwang & Parker (2017). LEMs using the SPIM show unrealistic behavior when m/n = 0.5. *ESurf* 5 | 10.5194/esurf-5-807-2017 | Scale invariance pitfall | [VERIFIED: abstract] |
| Hergarten (2020b). Rivers as linear elements in landform evolution models. *ESurf* 8 | 10.5194/esurf-8-367-2020 | Resolution-consistent coupling of rivers and hillslopes | [VERIFIED: abstract] |
| Hergarten & Pietrek (2023). Self-organization of channels and hillslopes. *ESurf* 11 | 10.5194/esurf-11-741-2023 | D8 channel/hillslope delineation without scaling issues | [VERIFIED: abstract] |
| Theodoratos, Seybold & Kirchner (2018). Scaling and similarity of a stream-power incision and linear diffusion LEM. *ESurf* 6 | 10.5194/esurf-6-779-2018 | Characteristic scales | [VERIFIED: abstract exists] |
| Roering, Kirchner & Dietrich (1999). Evidence for nonlinear, diffusive sediment transport on hillslopes. *WRR* | 10.1029/1998WR900090 | Nonlinear hillslope law | [VERIFIED: abstract] |
| Willett et al. (2014). Dynamic reorganization of river basins. *Science* | 10.1126/science.1248765 | χ and divide migration | [VERIFIED: abstract] |
| Whipple et al. (2017). Timescales of landscape response to divide migration and drainage capture. *JGR-ES* | 10.1002/2016JF003973 | Caution on χ; divide metrics | [VERIFIED: abstract] |
| Perron & Royden (2013). An integral approach to bedrock river profile analysis. *ESPL* | 10.1002/esp.3302 | χ transform for validation | [VERIFIED: abstract exists] |
| Royden & Perron (2013). Solutions of the stream power equation. *JGR-ES* | 10.1002/jgrf.20031 | Analytic profile solutions | [VERIFIED: abstract exists] |
| Goren, Willett, Herman & Braun (2014). Coupled numerical–analytical approach to landscape evolution modeling. *ESPL* | 10.1002/esp.3514 | Sub-grid divides (DAC) | [VERIFIED: abstract exists] |
| Steer (2021). Analytical models for 2D landscape evolution. *ESurf* 9 | 10.5194/esurf-9-1239-2021 | Time-jump solutions; no knickpoint diffusion | [VERIFIED: abstract] |
| Langston & Tucker (2018). Lateral erosion of bedrock channels in LEMs. *ESurf* 6 | 10.5194/esurf-6-1-2018 | Valley widening | [VERIFIED: abstract exists] |
| Leopold & Maddock (1953). The hydraulic geometry of stream channels. USGS PP 252 | 10.3133/pp252 | Width/depth/velocity vs discharge | [VERIFIED: metadata; exponents from memory] |
| Finnegan et al. (2005). Controls on the channel width of rivers. *Geology* | 10.1130/G21171.1 | Bedrock channel width scaling | [VERIFIED: metadata] |
| Howard & Knutson (1984). Sufficient conditions for river meandering. *WRR* | 10.1029/WR020i011p01659 | Meander migration model | [VERIFIED: abstract exists] |
| Murray & Paola (1994). A cellular model of braided rivers. *Nature* | 10.1038/371054a0 | Braiding from simple rules | [VERIFIED: metadata] |
| Montgomery & Dietrich (1989). Source areas, drainage density, and channel initiation. *WRR* | 10.1029/WR025i008p01907 | Channel heads | [VERIFIED: abstract exists] |
| Tucker & Hancock (2010). Modelling landscape evolution. *ESPL* | 10.1002/esp.1952 | Review of LEM components | [VERIFIED: abstract exists] |
| Gailleton et al. (2024). CHONK 1.0. *GMD* 17 | 10.5194/gmd-17-71-2024 | Lakes and provenance inside an LEM | [VERIFIED: abstract] |
| Salles (2019). eSCAPE v2.0. *GMD* 12 | 10.5194/gmd-12-4165-2019 | Implicit MFD by sparse matrix solve | [VERIFIED: abstract] |
| Salles et al. (2020). gospl. *JOSS* | 10.21105/joss.02804 | Global LEM | [VERIFIED: metadata] |
| Salles et al. (2018). pyBadlands. *PLOS ONE* | 10.1371/journal.pone.0195557 | Source-to-sink with stratigraphy | [VERIFIED: metadata] |
| Salles et al. (2023). Hundred million years of landscape dynamics from catchment to global scale. *Science* | 10.1126/science.add2541 | Global application | [VERIFIED: abstract exists] |
| Hobley et al. (2017); Barnhart et al. (2020). Landlab. *ESurf* 5; 8 | 10.5194/esurf-5-21-2017; 10.5194/esurf-8-379-2020 | Toolkit description | [VERIFIED: abstracts exist] |
| Luo et al. (2026). Coupling LaMEM 3.0.1 and FastScape 2.8.4. *GMD* 19 | 10.5194/gmd-19-11189-2026 | Substepping pattern; cost share of surface processes | [VERIFIED: full text] |
| Yuan et al. (2024). Coordination between deformation, precipitation, and erosion during orogenic growth. *Nature Communications* | 10.1038/s41467-024-54690-4 | Coupled precedent | [VERIFIED: metadata] |
| Roberts (2025). Learning how landscapes evolve with neural operators. *ESurf* 13 | 10.5194/esurf-13-563-2025 | Direct precedent for DESIGN §6.1's FNO | [VERIFIED: full text] |

### Closed basins and evaporites

| Citation | DOI / URL | Contribution | Status |
|---|---|---|---|
| Langbein (1961). Salinity and hydrology of closed lakes. USGS PP 412 | 10.3133/pp412 | Classic closed-lake hydrology and salinity | [VERIFIED: metadata; content from memory, page returned 403] |
| Mason et al. (1994; co-author list not checked). The response of lake levels and areas to climatic change. *Climatic Change* | 10.1007/BF01093590 | Equilibrium area and response time | [VERIFIED: metadata; content from memory] |
| Mohammed & Tarboton (2012). Sensitivity of the Great Salt Lake to changes in inputs. *WRR* | 10.1029/2012WR011908 | Mass-balance model with salinity-dependent evaporation | [VERIFIED: abstract] |
| Matsubara & Howard (2009). A spatially explicit model of runoff, evaporation, and lake extent. *WRR* | 10.1029/2007WR005953 | Steady-state multi-basin lake solve | [VERIFIED: abstract] |
| Condom et al. (2004). Transient modelling of lacustrine regressions. *Hydrological Processes* | 10.1002/hyp.1470 | Lake response time on the Altiplano | [VERIFIED: abstract] |
| Blodgett, Lenters & Isacks (1997). Constraints on the origin of paleolake expansions in the central Andes. *Earth Interactions* | 10.1175/1087-3562(1997)001<0001:COTOOP>2.0.CO;2 | Water-balance constraints for Tauca | [VERIFIED: metadata via Crossref search] |
| Placzek, Quade & Patchett (2006). Late Pleistocene lake cycles on the southern Bolivian Altiplano. *GSA Bulletin* | 10.1130/B25770.1 | Lake-cycle chronology | [VERIFIED: metadata] |
| Garcia-Castellanos et al. (2003). Ebro Basin. *JGR-SE* | 10.1029/2002JB002073 | Endorheic-to-exorheic transition in an LEM | [VERIFIED: abstract] |
| Garcia-Castellanos (2006). Long-term evolution of tectonic lakes. GSA Special Paper 398 | 10.1130/2006.2398(17) | Climate control on internal drainage | [VERIFIED: metadata] |
| O'Connor (1993). Hydrology, hydraulics, and geomorphology of the Bonneville Flood. GSA Special Paper 274 | 10.1130/SPE274 | Spillover flood magnitude | [VERIFIED: metadata; numbers via secondary sources] |
| Oviatt (2015). Chronology of Lake Bonneville. *Quaternary Science Reviews* | 10.1016/j.quascirev.2014.12.016 | Highstand chronology | [VERIFIED: metadata] |
| Eugster & Jones (1979). Behavior of major solutes during closed-basin brine evolution. *Am. J. Sci.* | 10.2475/ajs.279.6.609 | Brine evolution paths | [VERIFIED: metadata via Crossref search] |
| Jones, Naftz, Spencer & Oviatt (2008). Geochemical evolution of Great Salt Lake. *Aquatic Geochemistry* | 10.1007/s10498-008-9047-y | GSL solute history | [VERIFIED: metadata via Crossref search] |
| Hardie & Eugster (1970). The evolution of closed-basin brines. Mineral. Soc. Am. Spec. Pap. 3 | no DOI known | Chemical-divide concept | [UNVERIFIED: from memory] |

### Coast and marine

| Citation | DOI / URL | Contribution | Status |
|---|---|---|---|
| Yuan et al. (2019b; first author verified, co-author list not checked). Linking continental erosion to marine sediment transport and deposition. *EPSL* | 10.1016/j.epsl.2019.115728 | Marine diffusion operator | [VERIFIED: metadata; content from memory] |
| Liang, Voller & Paola (2015). A reduced-complexity model for river delta formation – Part 1. *ESurf* 3 | 10.5194/esurf-3-67-2015 | DeltaRCM | [VERIFIED: abstract; defaults from code] |
| Seybold, Andrade & Herrmann (2007). Modeling river delta formation. *PNAS* | 10.1073/pnas.0705265104 | Earlier reduced delta model | [VERIFIED: abstract exists] |
| Jerolmack & Mohrig (2007). Conditions for branching in depositional rivers. *Geology* | 10.1130/G23308A.1 | Avulsion criterion | [VERIFIED: metadata] |
| Edmonds & Slingerland (2007). Mechanics of river mouth bar formation. *JGR-ES* | 10.1029/2006JF000574 | Bifurcation spacing | [VERIFIED: abstract exists] |
| Nienhuis, Ashton & Giosan (2015). What makes a delta wave-dominated? *Geology* | 10.1130/G36518.1 | Flux-ratio classification | [VERIFIED: metadata; content from memory] |
| Nienhuis et al. (2020). Global-scale human impact on delta morphology. *Nature* | 10.1038/s41586-019-1905-9 | Global application of the ternary by fluxes | [VERIFIED: metadata; content from memory] |
| Galloway (1975). Process framework for describing deltaic depositional systems | no DOI known | River/wave/tide ternary | [UNVERIFIED: from memory] |
| Ashton, Murray & Arnoult (2001). Formation of coastline features by large-scale instabilities induced by high-angle waves. *Nature* | 10.1038/35104541 | CEM origin | [VERIFIED: metadata] |
| Ashton & Murray (2006). High-angle wave instability and emergent shoreline shapes: 1. *JGR-ES* | 10.1029/2005JF000422 | CEM | [VERIFIED: abstract] |
| Hurst et al. (2015). COVE. *JGR-ES* | 10.1002/2015JF003704 | Vector one-line model | [VERIFIED: metadata] |
| Lorenzo-Trueba & Ashton (2014). Rollover, drowning, and discontinuous retreat. *JGR-ES* | 10.1002/2013JF002941 | Barrier existence/behaviour | [VERIFIED: abstract] |
| Nienhuis & Lorenzo-Trueba (2019). BRIE. *GMD* 12 | 10.5194/gmd-12-4013-2019 | Barriers with inlets | [VERIFIED: abstract] |
| Reeves et al. (2021). Dune dynamics drive discontinuous barrier retreat. *GRL* | 10.1029/2021GL092958 | Barrier3D | [VERIFIED: abstract] |
| Kirwan & Murray (2007). A coupled geomorphic and ecological model of tidal marsh evolution. *PNAS* | 10.1073/pnas.0700958104 | Marsh platform equilibrium | [VERIFIED: abstract] |
| Kirwan et al. (2010). Limits on the adaptability of coastal marshes to rising sea level. *GRL* | 10.1029/2010GL045489 | Marsh survival thresholds | [VERIFIED: abstract exists] |
| Morris et al. (2002). Responses of coastal wetlands to rising sea level. *Ecology* | 10.1890/0012-9658(2002)083[2869:ROCWTR]2.0.CO;2 | Biomass–elevation relation | [VERIFIED: metadata] |
| Fagherazzi et al. (2012). Numerical models of salt marsh evolution. *Reviews of Geophysics* | 10.1029/2011RG000359 | Review | [VERIFIED: abstract exists] |
| D'Alpaos et al. (2005). Tidal network ontogeny. *JGR-ES* | 10.1029/2004JF000182 | Tidal channel growth | [VERIFIED: abstract exists] |
| Anderson, Densmore & Ellis (1999). The generation and degradation of marine terraces. *Basin Research* | 10.1046/j.1365-2117.1999.00085.x | Cliff retreat + terraces under sea-level cycles | [VERIFIED: abstract exists] |
| Trenhaile (2000). Modeling the development of wave-cut shore platforms. *Marine Geology* | 10.1016/S0025-3227(00)00013-X | Platform model | [VERIFIED: metadata] |
| Limber & Murray (2011). Beach and sea-cliff dynamics as a driver of long-term rocky coastline evolution. *Geology* | 10.1130/G32315.1 | Headland/bay feedback | [VERIFIED: metadata] |
| Limber, Murray, Adams & Goldstein (2014). Headland relief on rocky coastlines: 1. *JGR-ES* | 10.1002/2013JF002950 | Reduced headland-amplitude model | [VERIFIED: abstract] |
| Ashton, Walkden & Dickson (2011). Equilibrium responses of cliffed coasts to changes in the rate of sea level rise. *Marine Geology* | 10.1016/j.margeo.2011.01.007 | Cliff retreat scaling | [VERIFIED: metadata] |
| Sunamura (1992). *Geomorphology of Rocky Coasts* (Wiley) | no DOI known | Cliff erosion law | [UNVERIFIED: from memory] |
| Bosscher & Schlager (1992). Computer simulation of reef growth. *Sedimentology* | 10.1111/j.1365-3091.1992.tb02130.x | Depth-dependent reef growth | [VERIFIED: abstract exists] |
| Toomey, Ashton & Perron (2013). Profiles of ocean island coral reefs. *Geology* | 10.1130/G34109.1 | Reef profile from sea-level history | [VERIFIED: metadata] |

### Climate, glaciation, ecology

| Citation | DOI / URL | Contribution | Status |
|---|---|---|---|
| Smith & Barstad (2004). A linear theory of orographic precipitation. *J. Atmos. Sci.* | 10.1175/1520-0469(2004)061<1377:ALTOOP>2.0.CO;2 | FFT orographic model | [VERIFIED: metadata; method via package README] |
| Roe (2005). Orographic precipitation. *Annu. Rev. Earth Planet. Sci.* | 10.1146/annurev.earth.33.092203.122541 | Review | [VERIFIED: abstract exists] |
| Hergarten & Robl (2022). The linear feedback precipitation model (LFPM 1.0). *GMD* 15 | 10.5194/gmd-15-2063-2022 | Linear-time precipitation for LEMs | [VERIFIED: abstract] |
| Anders et al. (2008). Influence of precipitation phase on the form of mountain ranges. *Geology* | 10.1130/G24821A.1 | Coupled precipitation–erosion precedent | [VERIFIED: metadata via Crossref search] |
| North, Cahalan & Coakley (1981). Energy balance climate models. *Reviews of Geophysics* | 10.1029/RG019i001p00091 | Cheap temperature model | [VERIFIED: abstract exists] |
| Peel, Finlayson & McMahon (2007). Updated world map of the Köppen-Geiger climate classification. *HESS* | 10.5194/hess-11-1633-2007 | Classification rules | [VERIFIED: abstract exists] |
| Beck et al. (2018). Present and future Köppen-Geiger maps at 1 km. *Scientific Data* | 10.1038/sdata.2018.214 | Rules and validation maps | [VERIFIED: abstract exists] |
| Zhang, Dawes & Walker (2001). Response of mean annual evapotranspiration to vegetation changes. *WRR* | 10.1029/2000WR900325 | Budyko-type runoff | [VERIFIED: abstract] |
| Braun, Zwartz & Tomkin (1999). A new surface-processes model combining glacial and fluvial erosion. *Annals of Glaciology* | 10.3189/172756499781821797 | ICE-CASCADE | [VERIFIED: metadata + abstract exists] |
| Herman & Braun (2008). Evolution of the glacial landscape of the Southern Alps of New Zealand. *JGR-ES* | 10.1029/2007JF000807 | SIA-based glacial LEM | [VERIFIED: abstract exists] |
| Egholm et al. (2011). iSOSIA. *JGR-ES* | 10.1029/2010JF001900 | Higher-order ice flow in steep terrain | [VERIFIED: abstract exists] |
| Egholm et al. (2009). Glacial effects limiting mountain height. *Nature* | 10.1038/nature08263 | Hypsometry near the snowline | [VERIFIED: metadata] |
| Egholm et al. (2017). Formation of plateau landscapes on glaciated continental margins. *Nature Geoscience* | 10.1038/ngeo2980 | Fjord/plateau formation | [VERIFIED: metadata] |
| Kessler, Anderson & Briner (2008). Fjord insertion into continental margins. *Nature Geoscience* | 10.1038/ngeo201 | Fjords by topographic steering of ice | [VERIFIED: metadata] |
| MacGregor et al. (2000). Numerical simulations of glacial-valley longitudinal profile evolution. *Geology* | 10.1130/0091-7613(2000)28<1031:NSOGLP>2.0.CO;2 | Hanging valleys, steps | [VERIFIED: metadata] |
| Anderson, Molnar & Kessler (2006). Features of glacial valley profiles simply explained. *JGR-ES* | 10.1029/2005JF000344 | Overdeepening scaling | [VERIFIED: abstract exists] |
| Deal & Prasicek (2021). The sliding ice incision model. *GRL* | 10.1029/2020GL089263 | Glacial stream-power law | [VERIFIED: abstract] |
| Hergarten (2021). Modeling glacial and fluvial landform evolution at large scales using a stream-power approach. *ESurf* 9 | 10.5194/esurf-9-937-2021 | O(n) coupled glacial–fluvial model; cost factors | [VERIFIED: full text] |
| Lai & Anders (2021). Climatic controls on mountain glacier basal thermal regimes. *ESurf* 9 | 10.5194/esurf-9-845-2021 | Where glacial erosion concentrates | [VERIFIED: abstract exists] |
| Jouvet et al. (2021/2022). Deep learning speeds up ice flow modelling by several orders of magnitude. *J. Glaciology* | 10.1017/jog.2021.120 | IGM; surrogate precedent | [VERIFIED: abstract] |
| Jouvet & Cordonnier (2023). Ice-flow model emulator based on physics-informed deep learning. *J. Glaciology* | 10.1017/jog.2023.73 | Data-free emulator training | [VERIFIED: abstract] |
| Bueler & Brown (2009). Shallow shelf approximation as a "sliding law". *JGR-ES* | 10.1029/2008JF001179 | PISM hybrid | [VERIFIED: abstract exists] |
| Maussion et al. (2019). OGGM v1.1. *GMD* 12 | 10.5194/gmd-12-909-2019 | Flowline glacier model | [VERIFIED: abstract exists] |
| Collins, Bras & Tucker (2004). Modeling the effects of vegetation-erosion coupling on landscape evolution. *JGR-ES* | 10.1029/2003JF000028 | Vegetation feedback | [VERIFIED: abstract exists] |
| Istanbulluoglu & Bras (2005). Vegetation-modulated landscape evolution. *JGR-ES* | 10.1029/2004JF000249 | Vegetation and drainage density | [VERIFIED: abstract exists] |

### Graphics

| Citation | DOI / URL | Contribution | Status |
|---|---|---|---|
| Génevaux et al. (2013). Terrain generation using procedural models based on hydrology. *ACM TOG* | 10.1145/2461912.2461996 | River graph → terrain | [VERIFIED: abstract] |
| Cordonnier et al. (2016). Large scale terrain generation from tectonic uplift and fluvial erosion. *CGF* | 10.1111/cgf.12820 | Timings, iteration counts, lake overflow | [VERIFIED: full text (author PDF)] |
| Cordonnier et al. (2017). Authoring landscapes by combining ecosystem and terrain erosion simulation. *ACM TOG* | 10.1145/3072959.3073667 | Vegetation–erosion in graphics | [VERIFIED: abstract] |
| Cordonnier et al. (2018). Sculpting mountains. *IEEE TVCG* | 10.1109/TVCG.2017.2689022 | Subsurface-layer terrains | [VERIFIED: metadata] |
| Galin et al. (2019). A review of digital terrain modeling. *CGF* | 10.1111/cgf.13657 | Survey | [VERIFIED: abstract exists] |
| Paris et al. (2019). Desertscape simulation. *CGF* | 10.1111/cgf.13815 | Dunes and abrasion | [VERIFIED: abstract] |
| Schott et al. (2023). Large-scale terrain authoring through interactive erosion simulation. *ACM TOG* | 10.1145/3592787 | GPU explicit SPL | [VERIFIED: abstract] |
| Cordonnier et al. (2023). Forming terrains by glacial erosion. *ACM TOG* | 10.1145/3592422 | Learned ice flow; timings | [VERIFIED: full text (author PDF)] |
| Schott et al. (2024). Terrain amplification using multi scale erosion. *ACM TOG* | 10.1145/3658200 | Amplification | [VERIFIED: abstract] |
| Tzathas, Gailleton, Steer & Cordonnier (2024). Physically-based analytical erosion for fast terrain generation. *CGF* | 10.1111/cgf.15033 | Time-jump solver; timings | [VERIFIED: full text (author PDF)] |
| McDonald & Cordonnier (2026). Stochastic geomorphological transport for terrain erosion simulation. *ACM TOG* | 10.1145/3811336 | Meanders/braids/deltas; timings | [VERIFIED: full text (author PDF)] |

---

## 8. Recommendations **[PROPOSAL]**

1. M1 reference operators as in §4 H.1. Implement each from its paper; add fixtures listed there to DESIGN §9, plus a rotated-grid routing test, a time-step-halving test, a resolution-doubling test and a tiled-versus-monolithic accumulation test.
2. Replace per-step heap priority flood with the linear basin-graph router once lakes are needed; keep the current router as the cross-check.
3. Use a fixed, pinned time-step schedule; drop adaptive reject/retry for deterministic operators.
4. Sediment by Hergarten's direct linear scheme; split the mass-budget tolerance by operator.
5. Lakes: depression hierarchy + Fill–Spill–Merge for geometry, a steady-state climate pass for levels, and the reduced closed-basin classification of §3.C. Add a burial/deflation solute sink before any salinity is shown to a player.
6. Evolve erosion on ocean-bounded finite macroregions; use Barnes-style perimeter graphs only for static refinement products.
7. Coast: marine diffusion in the loop; everything else as a final-state pass with the labels in the §3.D table.
8. Climate: LFPM-style precipitation, lapse-rate temperature, Budyko runoff, Köppen classes by rule.
9. Glaciation: stream-power-like glacial law first; ice-flow emulator only for ice-cap/fjord provinces.
10. ML: drop the erosion FNO as the first pilot. Baseline any surrogate against the parallel deterministic operator and the analytical time-jump solver.
11. Before parallelising, measure the per-stage split of the existing 113 ns per cell-step (routing heap versus incision versus limiter).
12. Keep all GPL tools out of the Cargo workspace; record licence and version of every reference run.

## 9. Assumptions and open questions

- **[ASSUMPTION]** No maintained public "FastScape GPU" exists; one search only.
- **[ASSUMPTION]** No published exact tile decomposition of the time-stepped implicit SPL exists; absence of evidence from a limited search.
- **[ASSUMPTION]** The leaves-first steady-state lake pass is correct for nested depressions; needs a brute-force check.
- **[ASSUMPTION]** Fetch-based wave exposure and prescribed tidal range are adequate forcing for the coastal rules.
- **[ASSUMPTION]** Licence readings in §6.
- Open: which horizontal scale is current (25 or 50 m per block)? It changes every block-width statement.
- Open: does Tethys want transient knickpoints (needs a less diffusive profile scheme) or only stationary lithological/hanging-valley falls?
- Open: is n = 1 acceptable for the sediment and glacial operators? The direct O(n) solvers and the analytical methods all assume it; `erosion.rs` currently supports n ≠ 1 for incision.
- Open: the licence of the depression-hierarchy repository, OpenLEM and the Tzathas et al. code (not checked today).
- Open: Barnes (2017) dataset size discrepancy between abstract and table (§3.A).
- Not read today and worth a follow-up: Braun & Willett (2013) full text for its own timings; Yuan et al. (2019a, 2019b) full texts for iteration counts and the marine operator; Schott et al. (2023, 2024) timing tables; Langbein (1961); Liang et al. (2015) methods section.

## 10. Sources consulted today (not already listed with a DOI)

- fastscapelib repository and documentation: https://github.com/fastscape-lem/fastscapelib · https://fastscapelib.readthedocs.io/en/latest/
- Flow-routing snapshot for Cordonnier et al. 2019: https://github.com/fastscape-lem/flow-routing-depressions
- Landlab component list: https://landlab.csdms.io/user_guide/component_list.html
- goSPL documentation: https://gospl.readthedocs.io/en/latest/
- IGM documentation: https://igm-model.org/latest/
- pyDeltaRCM: https://github.com/DeltaRCM/pyDeltaRCM (`pyDeltaRCM/default.yml`)
- Fill–Spill–Merge code: https://github.com/r-barnes/Barnes2020-FillSpillMerge
- Barnes 2019 code: https://github.com/r-barnes/Barnes2019-Landscape · ar5iv full text https://ar5iv.labs.arxiv.org/html/1803.02977
- Barnes 2017 ar5iv full text: https://ar5iv.labs.arxiv.org/html/1608.04431
- RichDEM Rust port: https://github.com/opengeos/richdem-rs
- oxscape: https://codeberg.org/feefladder/oxscape/
- FastFlow PDF: https://people.cs.uct.ac.za/~Jgain/wp-content/papercite-data/pdf/jain2024.pdf
- Cordonnier et al. 2023 PDF: https://www.cs.purdue.edu/homes/bbenes/papers/Cordonnier23ToG.pdf
- Cordonnier et al. 2016 PDF: https://cs.purdue.edu/homes/bbenes/papers/Cordonier16CGF.pdf
- Tzathas et al. 2024 page and PDF: https://www-sop.inria.fr/reves/Basilic/2024/TGSC24/
- McDonald & Cordonnier 2026 PDF: https://erosiv.studio/assets/geotransport/2026_siggraph_geomorphological_transport.pdf
- Schott code: https://github.com/H-Schott/StreamPowerErosion · https://github.com/H-Schott/MultiScaleErosion
- `orographic-precipitation`: https://github.com/fastscape-lem/orographic-precipitation
- Utah Geological Survey salinity notes (via search): https://geology.utah.gov/map-pub/survey-notes/the-significance-of-great-salt-lakes-north-arm-on-lake-salinity/
- Bonneville flood secondary sources (via search): https://www.usgs.gov/publications/computational-fluid-dynamics-simulations-late-pleistocene-lake-bonneville-flood · https://en.wikipedia.org/wiki/Bonneville_flood
- Lake Tauca secondary sources (via search): https://en.wikipedia.org/wiki/Lake_Tauca · https://ui.adsabs.harvard.edu/abs/2011QSRv...30.3973B
- Package indexes and repository metadata: pypi.org JSON API, crates.io API, api.github.com, api.crossref.org, export.arxiv.org.
