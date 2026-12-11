# Geodynamics and tectonics: literature and reference-implementation catalogue

**Phase 0, research only.** Written 2026-12-10. Scope: coupled tectonic and landscape evolution, reduced-order crustal deformation, plumes and volcanism, reference software, and a critical read of `DESIGN.md` §5.1, §5.3, §5.5-5.6, §6 and §12. Nothing was built, no repository file was changed, and no third-party code was executed.

## How to read this document

| Label | Meaning |
|---|---|
| **[VERIFIED: ...]** | I opened the named source this session and the statement comes from it. The kind of source is stated (abstract, full-text HTML, docs page, licence file, source code, repository metadata). |
| **[UNVERIFIED: from memory]** | The statement comes from my training knowledge and was not checked this session. Treat every number under this label as a lead to confirm. |
| **DOI ✓** | The DOI was resolved through the Crossref API this session and returned the stated title and authors. This confirms that the paper exists; it does not confirm what the paper says. |
| **[PROPOSAL]** | My recommendation. |
| **[ASSUMPTION]** | Something I am assuming, including legal readings and my own arithmetic on quoted numbers. |
| **(repo)** | Already established in this repository's earlier research; cited, not repeated. |

Three limits on the verification:

- **Web pages were read through a summarising fetch tool.** Its answers are paraphrases by a small model, so a "VERIFIED" number is as reliable as that paraphrase. I quote the tool's wording where it gave a direct quotation.
- **PDFs could not be opened.** No PDF text extractor is installed, and HAL and the GFZ repository refused automated fetches. Papers available only as PDF (Wolf et al. 2022 full text, Salles et al. 2023 full text, Cordonnier 2016, Schott 2023, King and Adam 2014, Hoggard 2020) are verified at abstract or search-summary level only.
- **Abstracts came from OpenAlex** for 32 of 43 key DOIs; 11 had no abstract there.

## 1. Executive summary

1. **The three `DESIGN.md` citations I was asked to check are real and correctly described.**
   - [7] exists: Luo, Yang, Kaus, Popov, Liu, Yuan and Zhao, *Coupling LaMEM 3.0.1 and FastScape 2.8.4 for self-consistent 3D thermo-mechanical and landscape evolution modeling*, GMD 19, 11189-11207, published 24 November 2026, doi:10.5194/gmd-19-11189-2026.
   - [8] exists: Yuan, Li, Brune, Li, Pons and Wolf (2024), Nature Communications 15, 10362, doi:10.1038/s41467-024-54690-4. It couples ASPECT to FastScape in 2D, so pairing it with the ASPECT link is right.
   - [6], the LaMEM/FastScape documentation page, exists and matches the paper.
2. **F1 is the right fidelity, and it is what the research community itself uses when it cannot afford 3D Stokes.** The global landscape models (Salles et al. 2023) prescribe tectonic displacement and run surface processes on top, with no crustal mechanics. The classic orogen results (Willett 1999; Whipple and Meade 2004; Wolf et al. 2022; Yuan et al. 2024) all come from 2D sections or analytical wedges.
3. **`DESIGN.md` understates the baseline.** It describes F0 as "heuristic crust/relief fields". The repository already holds most F1 components: a plate-free thin viscous sheet with multigrid, a spectral flexure solve with variable elastic thickness, McKenzie stretching for rift floors, a layered mantle and subduction module, and an implicit stream-power erosion preview (`02.7-CLOSEOUT.md`; `tethys-engine/src/stages/sheet/`, `crust.rs`, `preview.rs`). What is missing is the **time coupling**: erosion and deposition acting inside the tectonic history, which the project deferred on 2026-12-10 (DEC-P25-40).
4. **The minimum model that makes belts look right** is: mass-conserving crustal thickening, a strength cap on elevation, an asymmetric wedge front that advances with accreted flux, elastic flexure for the foreland, and stream-power erosion with deposition and orographic rain. Section 7 gives the reasoning and the recommended form.
5. **F2 as a training-data generator is not a one-workstation job in 3D.** Published costs: a 384 × 96 × 96 LaMEM subduction model with FastScape took 10,561 s on 256 cores; one high-resolution 2D ASPECT rift model took two days on 128 cores. F2 is feasible as a small set of 2D or coarse 3D **validation** runs.
6. **I found no published neural surrogate for long-term lithospheric deformation.** The closest is a Fourier neural operator for mantle convection (Kong, Gurnis and Ross 2026). A deformation surrogate would be new research, not an adaptation.
7. **Licence picture has one surprise.** LaMEM is now MIT (relicensed May 2023). Everything else that matters is copyleft: ASPECT GPL-2.0-or-later, both FastScape libraries GPL-3.0, goSPL, Badlands, gFlex, pTatin3D and HyTeG GPL-3.0, GPlates and pyGPlates GPL-2.0-only, Underworld LGPL-3.0. Landlab is MIT.
8. **The project already ran the F2/F3-style experiment once and it failed on behaviour as much as on cost.** The 02.5 spike (force-balanced plates plus thin sheet) gave no breakup by 150 Myr, 97 % of plates stalled, and about 1 h 55 min creation against a 60 min ceiling (DEC-P25-04). A learned surrogate of a better solver would not fix the tuning problem that spike exposed.

## 2. What the repository already knows (build on, do not repeat)

| Topic | Where | State |
|---|---|---|
| Engine options: force-balanced plates, thin sheet, damage rheology, particles, true 3D | `docs/research/2026-11-28-tectonic-engine-options-findings.md` | Abstract-level survey; option 1 chosen, later no-go |
| Why the physical swap was dropped | `.planning/PROJECT.md` DEC-P25-04; `02.5-SPIKE.md` | Measured |
| Kinematic replan and the uplift budget | `.planning/KINEMATIC-REPLAN.md` | Approved |
| Thin sheet on kinematic plates: belts, plateaus, rifts, shoulders | `.planning/phases/02.7-thin-sheet-belts/02.7-CLOSEOUT.md` | Signed off 2026-12-08 |
| Intraplate uplift (broken forelands, reactivation, rift inversion, folding, swells) | `docs/research/2026-11-28-intraplate-uplift-findings.md` | First pass |
| Swell and continental hotspot targets (Yellowstone track, calderas) | `docs/research/2026-11-28-mantle-swell-and-hotspot-targets.md` | First pass |
| Boundary rule sheet; Cortial et al. 2019 read in full | `docs/research/2026-11-18-tectonic-base-findings.md` | Done |
| Stream power, lakes, drainage sources | `.planning/research/phase-3-erosion-sources.md`, `phase-3-simulated-rivers.md` | Done |
| Erosion inside the history | `.planning/STATE.md` Deferred Items; DEC-P25-40 | Deferred to Phase 3 research |
| Real-scale belts are too wide in game (4,000-6,000 blocks at 25 m/block) | DEC-P25-39 | Lateral scale trial pending |

**Why the physical engine was replanned to kinematic**, in the project's own measurements:

- **Behaviour.** No breakup by 150 Myr, the supercontinent spread and drowned, 97 % of plates stalled at the end.
- **Cost.** About 1 h 55 min creation at 384 cells against the 60 min ceiling.
- **What survived.** The thin sheet passed its landform checks (indenter, Houseman-England, weak zone, rift) and was kept, driven by kinematic plate velocities. That is a reduced-order deformation operator under prescribed kinematics, which is F1 by the `DESIGN.md` definition.

## 3. Topic A: coupled tectonic and landscape evolution

### 3.1 How the research codes couple

Every coupling I could verify uses the same simple scheme: a sequential split with landscape substeps, no iteration between the two solvers.

| Code pair | Scheme | Steps | Evidence |
|---|---|---|---|
| LaMEM 3.0.1 + FastScape 2.8.4 | LaMEM solves and advances; surface velocities are gathered onto rank 0 and interpolated to a persistent FastScape grid; FastScape runs N substeps of advection, fluvial erosion and deposition, and hillslope diffusion; topography is returned and markers are converted between rock, air and sediment | Thermo-mechanical step "typically 10³ to 10⁴ years"; Δt_FS = min(Δt_TM, Δt_user) | **[VERIFIED: full-text HTML, gmd.copernicus.org/articles/19/11189/2026/]** |
| ASPECT + FastScape | Mesh-deformation plugin; FastScape runs on MPI process 0 only | Defaults in source: 5 FastScape steps per ASPECT step, maximum FastScape step 10 kyr, 2D models extruded to a 100 km strip and averaged back | **[VERIFIED: source code, `source/mesh_deformation/fastscape.cc` on `main`]** |
| FANTOM + FastScape | 2D plane-strain upper-mantle model with a planform surface model ("T-coupling") | Not obtained | **[VERIFIED: abstract of Wolf et al. 2021, doi:10.1029/2020JB021168; EGU abstracts]** |

Details of the LaMEM coupling that matter to Tethys:

- **FastScape is serial.** The paper states that "FastScape executes serially on a single rank" and that "the serial landscape solver and its memory footprint will eventually limit scalability."
- **Topography is handed over once.** After the first step only velocities are passed, and LaMEM's own free-surface advection is switched off to avoid moving the surface twice. `DESIGN.md` §5.3 has the same hazard ("account for rebound once").
- **The transfer is not conservative.** The paper says the data transfer "is not strictly conservative", and open boundaries let sediment leave.
- **The surface grid is fixed for the run.** Regridding is discouraged because it disrupts the drainage network, and models with a background strain rate are not supported.
- **Horizontal advection uses BFECC** (back and forth error compensation and correction) to limit numerical diffusion.
- **Drainage is sensitive to the velocity field.** The documentation warns that nearly uniform velocities give unrealistically regular drainage networks.
- **Stream power parameters** in the paper's 3D cases: m = 0.4, n = 1.

### 3.2 Published grids and runtimes

| Source | Model | Grid | Cost as published |
|---|---|---|---|
| Luo et al. 2026 (GMD) | 3D plume dome, 100 × 100 × 100 km | LaMEM 96³; FastScape 192 × 192 (0.52 km) | 989 s on 64 cores: LaMEM 610 s, FastScape 244 s, coupling 135 s |
| Luo et al. 2026 (GMD) | 3D subduction with oceanic plateau, 800 × 200 × 415 km | LaMEM 384 × 96 × 96; FastScape 2304 × 576 | 10,561 s on 256 cores: LaMEM 8,411 s, FastScape 1,928 s, coupling 222 s |
| Silva and Choi 2025 (Sci. Rep.), via the TACC news release | 2D ASPECT rift, 20 Myr | Not stated in the release | "each 2D model needed 128 cores or about three nodes to run over a period of two days"; 23 models in the paper |
| Phillips et al. 2023 (Solid Earth) | 3D ASPECT rift, 500 × 500 × 100 km, 10 Myr at 5 mm/yr | 5 km, refined to 1.25 km in the upper 20 km; maximum step 20 kyr | Not reported |
| Salles et al. 2023 (Nature) | Global goSPL, Phanerozoic | About 5 km; "more than 10 million nodes and 21 million cells" | 168 CPUs per time slice; total runtime not reported |
| Salles et al. 2023 (Science) | Global goSPL, 100 Myr | "down to 10 kilometres", frames of 1 Myr (university news release) | Not found |
| Coltice et al. 2019 (repo, abstract level) | Global plate-forming convection | n/a | Nine months on a supercomputer |
| Tethys 02.5 spike (repo, measured) | Force-balanced plates + thin sheet, 384 cells | 384² | About 1 h 55 min creation on 12 cores |

All rows except the last two: **[VERIFIED: full-text HTML or news release this session]**. The LaMEM paper does not say how many time steps or how much model time its two timings cover, nor the hardware, so they cannot be turned into a cost per Myr.

**[ASSUMPTION] Arithmetic on the quoted numbers:** 989 s × 64 cores is about 18 core-hours; 10,561 s × 256 cores is about 750 core-hours; 2 days × 128 cores is about 6,100 core-hours.

### 3.3 What the coupled studies found

- **Willett (1999), doi:10.1029/1999JB900248. [VERIFIED: abstract]**
  - A 2D finite-element wedge with stream-power erosion.
  - A dimensionless erosion number (convergence velocity, erodibility, precipitation) sets the time to steady state and the final shape and size of the belt.
  - Belts are asymmetric by default: shallower slopes face the subducting plate, and the deepest exhumation is on the side opposite subduction.
  - Orographic rain on one side changes this. Wind against the subducting plate's motion focuses exhumation at the orogen margin and, at high erosion number, reverses the topographic asymmetry (Southern Alps). Wind with it gives a broad exhumation dome (Olympics).
- **Whipple and Meade (2004), doi:10.1029/2003JF000019. [VERIFIED: abstract]**
  - An analytical two-sided frictional wedge in flux steady state.
  - Steady width, crest elevation and crustal thickness follow the ratio of accretionary flux to erosional efficiency, raised to a power set by the erosion law.
  - Rock uplift rate is more sensitive to erosional efficiency than to accretionary flux.
- **Wolf, Huismans, Braun and Yuan (2022), doi:10.1038/s41586-022-04700-6.** Full text not opened; the following is from EGU abstracts and search summaries. **[VERIFIED: abstracts EGU22-8815, EGU23-5283]**
  - The Beaumont number Bm separates three orogen types: type 1, not in steady state and strength-controlled (Bm > 0.5; Himalaya-Tibet, Central Andes); type 2, flux steady state and strength-controlled (Bm about 0.4-0.5; Taiwan); type 3, flux steady state and erosion-controlled (Bm < 0.4; Southern Alps).
  - Bm can be estimated from convergence rate, height, width, shortening distribution and widening rate. **I could not obtain the formula.**
  - Decay is in two phases: short-wavelength relief goes within a few million years; long-wavelength topography goes later, with rebound that is effectively local isostasy.
  - This two-phase decay supports the repository's choice to hold the eroded surface to the tectonic body at long wavelengths (`preview.pin = post`) and to carry a decaying residual on old belts.
- **Yuan et al. (2024), doi:10.1038/s41467-024-54690-4. [VERIFIED: full-text HTML at PMC11604927]**
  - ASPECT (2D) + FastScape + the LFPM orographic precipitation model.
  - 50 Myr of shortening at 10 mm/yr; rates sampled at about 10 kyr, the tectonic step.
  - Erodibility Kf (m^0.2/yr): low 1e-6, medium 1e-5, high 5e-5; m = 0.4, n = 1, hillslope diffusivity 1e-2 m²/yr.
  - High-erodibility orogens stay about 100 km wide. Medium-erodibility orogens grow to about 5 km elevation, then widen by thrusting.
  - Uplift and erosion rates correlate at about 0.9 and precipitation and erosion at about 0.8 for intermediate erodibility, with cycles as new faults form outward.
  - The fetch summary reports "Bm ≈ 2" for the intermediate case, which does not sit on Wolf's 0.4-0.5 scale. I have not resolved this; the definition may differ between the papers.
- **Wolf et al. (2021), doi:10.1029/2020JB021168. [VERIFIED: abstract]** Growth runs from a mono-vergent wedge to an orogenic plateau. Low surface-process efficiency gives little foreland fill and minor exhumation of the core; high efficiency gives thick fill and deep exhumation.
- **Simpson (2006), doi:10.1111/j.1365-2117.2006.00287.x. [VERIFIED: abstract]** A 2D elasto-visco-plastic fold-thrust model with an elastic beam and diffusive surface transport. Raising the ratio of surface-process rate to deformation rate moves deposition from wedge-top basins into the foredeep, slows frontal thrust propagation and can give a steady orogen width.
- **Garcia-Castellanos (2002), doi:10.1046/j.1365-2117.2002.00174.x. [VERIFIED: abstract]**
  - A planform model of kinematic thrust stacking, elastic flexure and river transport. This is the closest published analogue of F1.
  - It reproduces axial drainage, a main river on the distal side of the basin, and long-lived foreland lakes; the forebulge can act as a drainage divide.
  - Foreland sediment accumulation peaks for elastic thickness between 15 and 40 km.
- **Neuharth et al. (2022), doi:10.1029/2021TC007166. [VERIFIED: abstract]** Twelve 2D ASPECT + FastScape rift models. Surface processes enhance strain localisation, lengthen fault life, shorten total fault length, prolong rift phases and delay breakup.
- **Olive et al. (2022), doi:10.1073/pnas.2115077119. [VERIFIED: abstract]** More efficient erosion favours half-grabens over horsts.
- **Bahadori et al. (2022), doi:10.1038/s41467-022-31903-2. [VERIFIED: abstract]** A "fully coupled four-dimensional" reconstruction of southwestern North America since the late Eocene, combining mantle convection, lithosphere dynamics, climate and surface processes. Method details not read.
- **Braun and Yamato (2010), doi:10.1016/j.tecto.2009.08.032; Ueda et al. (2015), doi:10.1016/j.tecto.2015.08.001; Koons (1989), doi:10.2475/ajs.289.9.1041; Beaumont, Fullsack and Hamilton (1992), doi:10.1007/978-94-011-3066-0_1.** DOI ✓ for all four. **[UNVERIFIED: from memory]** Braun and Yamato model a finite-width 3D crustal wedge; Ueda et al. couple a 3D thermo-mechanical code to a surface process model for wedge dynamics; Koons and Beaumont et al. are the origin of the pro-wedge and retro-wedge picture and of erosional control of compressional orogens.

### 3.4 The global, prescribed-tectonics route

- **Salles et al. (2023, Science), doi:10.1126/science.add2541. [VERIFIED: abstract]** A global landscape model that assimilates paleo-elevation and paleo-climate reconstructions over 100 Myr. The tectonics is an input, not a solve.
- **Salles et al. (2023, Nature), doi:10.1038/s41586-023-06777-z. [VERIFIED: full-text HTML at PMC10700141]** Uplift and subsidence rates are derived from differences between successive paleo-elevation maps (108 PALEOMAP maps at about 5 Myr spacing). The text read does not describe horizontal advection.
- **goSPL technical guide. [VERIFIED: docs, gospl.readthedocs.io]** Supports vertical and horizontal surface displacements, optional flexural isostasy, orographic rain, priority-flood depressions, marine deposition by non-linear diffusion, two-class stratigraphy with compaction, and shallow-ice glaciation. Solved with PETSc over MPI.

This is F1 without the crustal mechanics: prescribed displacement, flexure, and surface processes. It is accepted as publishable science at 5-10 km global resolution.

### 3.5 Graphics literature

- **Cordonnier et al. (2016), doi:10.1111/cgf.12820. [VERIFIED: abstract]** Painted uplift map, stream-power erosion on a stream graph, landform kernels for the final surface. (repo: read in full; recognisable mountains after about 50 iterations, settling after 100-300.)
- **Cortial et al. (2019), doi:10.1111/cgf.13614. [VERIFIED: abstract]** Kinematic plates on a sphere with procedural subduction, collision, rifting and amplification. (repo: read in full; 2 Myr steps.) Tethys's kinematic history is already past this.
- **Schott et al. (2023), doi:10.1145/3592787. [VERIFIED: abstract; licence file]** Authoring in the uplift domain with a fast approximation of drainage area and flow routing; inverse reconstruction of uplift from a DEM. Research code `H-Schott/StreamPowerErosion` is MIT.
- **Schott et al. (2024), doi:10.1145/3658200.** DOI ✓ (the `DESIGN.md` [10] citation is correct). Body not read.
- **Tzathas et al. (2024), doi:10.1111/cgf.15033. [VERIFIED: abstract]** Analytical stream-power solutions on a 2D heightmap with a multigrid-accelerated iteration; time becomes a parameter of a function, not a loop count.
- **Steer (2021), doi:10.5194/esurf-9-1239-2021. [VERIFIED: abstract]** 1D analytical solutions propagated along the flow graph; steady state in one iterated step; no time-step bound; time continuity between steps is not guaranteed.

### 3.6 Which feedbacks matter, and which reduced models carry them

| Feedback | Evidence | Cheapest carrier |
|---|---|---|
| Erosion limits belt width and sets time to steady state | Willett 1999; Whipple and Meade 2004; Yuan 2024 | Flux balance on a wedge: accreted flux minus eroded flux grows the width |
| Crustal strength caps belt height; extra flux widens the belt or builds a plateau | Wolf 2022; England and McKenzie 1982; Houseman and England 1986 | Thin sheet with gravitational spreading, or a height cap with outward growth |
| Subduction polarity plus wind direction set asymmetry | Willett 1999 | Pro and retro side rule plus upwind rain |
| Loading bends the plate: foredeep, forebulge, axial rivers, foreland lakes | Garcia-Castellanos 2002; Simpson 2006 | Thin elastic plate, spectral solve |
| Erosional unloading sustains old ranges | Wolf 2022 (two-phase decay); (repo) uplift budget | Isostatic rebound inside the erosion loop |
| Sedimentation changes fault style and timing | Neuharth 2022; Olive 2022; Simpson 2006 | Not capturable without a mechanical model; accept the loss |

## 4. Topic B: reduced-order crustal deformation

### 4.1 Candidate operators

| Operator | Gives | Cost class | Known failure modes | Tethys status |
|---|---|---|---|---|
| **Thin viscous sheet** (England and McKenzie 1982; Houseman and England 1986) | Broad belts, plateaus, strain far from the boundary, thickness-limited height | 2D nonlinear elliptic solve per step | No faults, wedges or foreland basins; no lower-crust flow or buckling near the collision zone (repo); spreads onto interiors and raises mean land height (repo, `02.8-LAND-HEIGHT`); results depend on the Argand number and stress exponent | **Built** (`stages/sheet/`), default under `--preset breathe` |
| **Critical-taper wedge** (Davis, Suppe and Dahlen 1983; Dahlen 1990) and its erosional forms (Whipple and Meade 2004; Hilley and Strecker 2004; Roe et al. 2008) | Foothill belt geometry, self-similar growth, width from flux against erosion | Algebraic per boundary segment | Upper-crustal and frictional only; assumes the wedge is everywhere at failure; needs a basal detachment; steady-state forms say nothing about transients | Partial: "critical-taper widening" of the collision half-width exists (STATE, 01.2-17); no foreland fold-thrust step (replan P8) |
| **Kinematic fold-thrust** (thrust stacking, fault-bend folds) | Ridge-and-valley structure, strata for erosion to etch | Geometric | Needs fault positions as input; no mechanics | Fold grain field exists; DEC-P25-39 found the miniature fold texture "weird" and wants ridges from erosion and rock hardness |
| **Elastic plate flexure** (spectral; gFlex, Wickert 2016) | Foreland basins, forebulges, moats, rift-flank and erosional rebound | One FFT pair per load update for constant rigidity | Elastic thickness is poorly constrained and varies; spectral form needs constant rigidity or blending; periodic wrap needs padding | **Built**: mixed-radix FFT, variable elastic thickness by blending constant-stiffness solutions (`crust.rs`) |
| **Thermal subsidence** (McKenzie 1978; Parsons and Sclater 1977; Stein and Stein 1992) | Rift basins, passive margins, seafloor depth with age | Closed form | Uniform stretching misses depth-dependent thinning; needs a recorded stretching factor | **Built** for rift floors (`rifts.floor = stretch`); the history records almost no stretching (beta 1.00 at the median, DEC-P25-26) |
| **Dynamic topography** (Flament et al. 2013; Braun 2010) | Long-wavelength swells and basins | Layered-mantle propagator, or a prescribed field | Amplitude is debated; models over-predict the longest wavelengths (repo, Hoggard 2016) | **Built** (`tectonics/mantle.rs`); uplift rate 3-16 m/Myr against a 50-150 target |
| **Extended thin sheet** (Medvedev and Podladchikov 1999) | Layered strength, depth profiles of stress and velocity | Above plain thin sheet | More parameters to tune | Not used |

England and McKenzie's own abstract, **[VERIFIED: abstract, doi:10.1111/j.1365-246x.1982.tb04969.x]**:

- Newtonian sheets (n = 1) deform over a region much wider than the indenter. Power-law sheets (n = 3, 5) confine deformation to a region comparable to the indenter width.
- For Argand number above about 10 the lithosphere cannot sustain appreciable elevation contrasts.

Houseman and England, **[VERIFIED: abstract, doi:10.1029/JB091iB03p03651]**:

- For n > 3 and Argand number between 1 and 10 a plateau of thickened crust forms in front of the indenter.
- The length scale of deformation increases with Argand number and time and decreases with n.
- Near Ar ≈ 3 the style changes from crustal thickening to transcurrent deformation.

### 4.2 Flexure numbers worth holding

- **Oceanic loads.** Elastic thickness along the Hawaiian-Emperor chain is 20-30 km and tracks roughly the 450 ± 150 °C isotherm at the time of loading (Watts 1978, **[VERIFIED: abstract]**). Wessel (1993) finds 25-35 km for a 2D variable plate and a mechanical thickness of 44 km thinning to 33 km under Hawaii (**[VERIFIED: abstract]**).
- **Forelands.** Best-fit elastic thickness for the Pyrenees is 23 km (European plate) and 16 km (Iberian plate) with a continuous plate (Curry et al. 2019, **[VERIFIED: abstract]**). Maximum foreland accumulation occurs for 15-40 km (Garcia-Castellanos 2002, **[VERIFIED: abstract]**).
- **Equation. [UNVERIFIED: from memory]** D∇⁴w + Δρ g w = q, with D = E·Te³ / (12(1 − ν²)); in the wavenumber domain W(k) = Q(k) / (D k⁴ + Δρ g). The flexural parameter is α = (4D / Δρ g)^(1/4), so basin width scales as Te^(3/4).

### 4.3 Which operators give broad belts, foothills and foreland basins cheaply and deterministically

| Wanted | Operator | Notes |
|---|---|---|
| Broad belt body, plateau | Thin sheet (existing) | Deterministic already; pinned byte for byte |
| Foothills in front of the range | Wedge front with flux-balanced width, on the pro side | Algebraic; deterministic |
| Foreland basin and forebulge | Flexure of the incremental load (existing solver) | Linear and spectral; deterministic |
| Basin fill, alluvial plain | Stream power with deposition (Davy and Lague 2009; Yuan et al. 2019) | Implicit and O(N) per the Yuan abstract (**[VERIFIED: abstract, doi:10.1029/2018JF004867]**) |
| Asymmetry | Subduction polarity (which plate is the lower one) plus upwind rain | Both are known to the history |

## 5. Topic C: plumes, hotspots and volcanism

### 5.1 Swells and plume strength

- **Sleep (1990), doi:10.1029/JB095iB05p06715. [VERIFIED: abstract]** Buoyancy fluxes of 37 hotspots span a factor of 20. Hawaii is the largest at 8.7 Mg/s; Iceland 1.4 Mg/s; the global total is about 50 Mg/s. Excess temperature is around 200 °C. Swell uplift is caused mainly by excess temperature that moves with the plate.
- **Ribe and Christensen (1999), doi:10.1016/S0012-821X(99)00179-X. [VERIFIED: abstract]**
  - From 45 steady 3D experiments they derive scaling laws for total melting rate, swell height and swell width as functions of lithospheric thickness, plume temperature, buoyancy flux and minimum viscosity.
  - Hawaii is matched only for lithosphere of at most 89 km, buoyancy flux of 2,200-3,500 kg/s and plume viscosity of at least 5e17 Pa s.
  - There is a primary melting zone above the stem and a weaker secondary zone 300-500 km downstream. The authors tie the shield stages to the first and rejuvenated volcanism to the second.
- **King and Adam (2014), doi:10.1016/j.pepi.2014.07.006. [VERIFIED: repository abstract summary via search]** Recomputes swell geometry and buoyancy flux for 54 hotspots. The estimates remain uncertain because of how width and height are measured. Pacific hotspots have larger fluxes.
- **Hoggard, Parnell-Turner and White (2020), doi:10.1016/j.epsl.2020.116317. [VERIFIED: institutional abstract summary via search]** Lower bound of about 2 TW of plume heat flux from magmatic hotspots, rising to about 6 TW when amagmatic swells are included.
- **Crough (1983), doi:10.1146/annurev.ea.11.050183.001121.** DOI ✓. (repo: 500-1,200 m high, 1,000-1,500 km wide, via King and Adam.)

### 5.2 Subsidence, atolls and guyots

- **Detrick and Crough (1978), doi:10.1029/JB083iB03p01236. [VERIFIED: abstract]** Atolls subside far more than normal lithospheric cooling predicts. The excess is the swell returning to normal depth as lithosphere that was thinned over the hotspot cools and thickens. Volcano and reef loading cannot explain it.
- **Grigg (1982), doi:10.1007/BF00286537.** DOI ✓. **[UNVERIFIED: from memory]** The "Darwin Point" is the latitude where reef growth can no longer keep pace with subsidence, so atolls drown into guyots.
- **Seafloor depth with age. [UNVERIFIED: from memory]** Parsons and Sclater (1977, doi:10.1029/JB082i005p00803, DOI ✓): depth ≈ 2,500 + 350√t metres for t under about 70 Myr, flattening after. Stein and Stein (1992, doi:10.1038/359123a0, DOI ✓): the GDH1 plate model. Hillier and Watts (2005, doi:10.1029/2004JB003406, DOI ✓) revisit the North Pacific curve.

### 5.3 Arc volcanism

- **Syracuse and Abers (2006), doi:10.1029/2005GC001045. [VERIFIED: abstract]** 839 volcanic centres along 33,000 km of arc. Slab depth beneath the arc, averaged over 500 km segments, ranges from 72 to 173 km with a global mean of 105 km. It correlates with slab dip (0.54 over 45 segments). Abrupt along-strike changes in arc position without changes in slab geometry show upper-plate control.
- **England, Engdahl and Thatcher (2004), doi:10.1111/j.1365-246X.2003.02132.x. [VERIFIED: abstract]** Depth is constant to within a few kilometres inside one arc segment but ranges from 65 to 130 km between segments. It correlates inversely with the descent speed of the slab, not with plate age.
- **de Bremond d'Ars, Jaupart and Sparks (1995), doi:10.1029/95JB02153. [VERIFIED: abstract]** Across 16 margins and 479 volcanic systems, arcs are ribbons with a length to width ratio of about 10. "There is no characteristic spacing between volcanoes": spacing follows a Gamma distribution consistent with randomly generated points.

### 5.4 Flood basalts, calderas and edifices

- **Coffin and Eldholm (1994), doi:10.1029/93RG02508; Courtillot and Renne (2003), doi:10.1016/S1631-0713(03)00006-3; Ernst (2014), doi:10.1017/CBO9781139025300.** DOI ✓ for all three. Contents not read.
- **Lipman (1997), doi:10.1007/s004450050186; Roche, Druitt and Merle (2000), doi:10.1029/1999JB900298.** DOI ✓. Contents not read. (repo: caldera size classes and Yellowstone dimensions.)
- **Edifice loading.** The Hawaiian flexure papers in §4.2 give the elastic thickness for moats and arches. The same spectral flexure solve that makes forelands makes island moats.

### 5.5 Cheap kinematic prescriptions suited to a game

All **[PROPOSAL]**; each is a rule on top of the existing history, not a mantle solve.

| Feature | Prescription | Source of the numbers |
|---|---|---|
| Hotspot swell | An elongated bump whose height and width come from buoyancy flux and lithospheric age, stretched downstream by plate speed | Sleep 1990; Ribe and Christensen 1999 scaling laws; (repo) swell targets |
| Age-progressive chain | Spawn edifices where the plate passes over the anomaly, at intervals drawn from a distribution; record birth time | Plate velocity from the history |
| Rejuvenated volcanism | A second, weaker eruption band 300-500 km downstream | Ribe and Christensen 1999 |
| Island life cycle | Edifice growth, then subsidence as swell decay plus lithospheric cooling plus flexural loading; erosion acts throughout | Detrick and Crough 1978; Watts 1978 |
| Atoll or guyot | Reef accretion keeps pace with subsidence only inside a warm-water band; outside it the island drowns | Grigg 1982 (to confirm) |
| Arc front position | Place the front where the slab top reaches a depth drawn from 72-173 km (mean 105 km), shallower for faster descent; distance from trench = depth / tan(dip) | Syracuse and Abers 2006; England et al. 2004 |
| Volcano spacing along the arc | Random (Gamma) spacing inside a ribbon about one tenth as wide as it is long; no regular spacing | de Bremond d'Ars et al. 1995 |
| Continental hotspot | Track of calderas buried by basalt, a low corridor, a parabola of high ground | (repo) Yellowstone targets |

## 6. Topic D: reference software

### 6.1 Versions, licences and stacks

Version and date come from repository tags or releases read on 2026-12-10. Licence comes from the licence file in the repository, not from GitHub's label (GitHub reports `NOASSERTION` for ASPECT and Underworld). **[VERIFIED: repository metadata and licence files]** unless marked (m) for memory.

| Software | Latest version, date | Licence (SPDX) | Language and main dependencies | GPU |
|---|---|---|---|---|
| **LaMEM** | v3.4.0, 2026-10-16 | **MIT** (relicensed 2023-05; a GPL licence file was added 2022-04 and deleted 2023-05-16) | C++, PETSc, MPI | No (m) |
| LaMEM.jl | v0.5.7, 2026-11-16 | MIT | Julia wrapper with prebuilt binaries | No (m) |
| **ASPECT** | v3.1.0, 2026-09-19 | GPL-2.0-or-later | C++, deal.II, Trilinos, p4est, MPI (m) | No (m) |
| **Underworld2** | v2.17.3, 2026-05-14 | LGPL-3.0 (docs and notebooks CC-BY-4.0) | C core with Python API, PETSc (m) | No (m) |
| **Underworld3** | v3.2.0, 2026-10-13 | LGPL-3.0 | Python, PETSc, SymPy (m) | No (m) |
| **pTatin3D** | No tagged release found; Bitbucket repository last updated 2021-07-09 | GPL-3.0 (`COPYING`) | C, PETSc | Not determined |
| **fastscapelib-fortran** ("FastScape") | v2.8.4, 2023-09-29; last push 2024-11 | GPL-3.0 | Fortran, CMake; Python via f2py (m) | No (m) |
| **fastscapelib** (C++/Python) | v0.3.0, 2025-06-25; active (pushed 2026-12-07) | GPL-3.0 | C++ with Python bindings | No (m) |
| fastscape (Python package) | 0.1.0, 2023-09-25 | BSD-3-Clause wrapper over the GPL Fortran library | Python, xarray-simlab (m) | No |
| **Landlab** | v2.12.0, 2026-12-03 | **MIT** | Python, NumPy, Cython (m) | No (m) |
| **goSPL** | v2026.7.14, 2026-07-10 | GPL-3.0 | Python and Fortran, PETSc, MPI | No (m) |
| **Badlands** | v2.3.1, tag dated 2026-05-01 (previous v2.2.0, 2019-08) | GPL-3.0 | Python and Fortran (m) | No (m) |
| **GPlates / pyGPlates** | PyGPlates 1.1.0, 2026-12-07 | **GPL-2.0-only** (`COPYING` states version 2 and "not any later") | C++, Qt, Boost, GDAL, CGAL (m) | Display only (m) |
| **GPlately** | v2.0.0, 2025-07-14; v2.1.0rc0, 2026-09-14 | GPL-2.0 | Python on pyGPlates | No |
| **PlateTectonicTools** | v0.4.1, 2022-11-11 | GPL-2.0 | Python on pyGPlates | No |
| **gFlex** | v1.4.0, 2026-05-30; v2.0.0b2, 2026-07-01 | GPL-3.0 | Python ≥ 3.11, NumPy, SciPy | No |
| **CitcomS** | v3.3.1, 2014-11-19 | GPL-2.0 | C, MPI | No (m) |
| **HyTeG / TerraNeo** | No release tag checked; GMD 19, 1455-1472 (2026) | GPL-3.0 | C++, MPI | Not determined |
| TISC / tAo (Garcia-Castellanos) | Not determined | **Not determined** (no licence file at the path tried) | C (m) | No (m) |
| JustRelax.jl | Not checked | MIT | Julia; GPU-capable stencil solvers (m) | Yes (m) |
| H-Schott/StreamPowerErosion | n/a | MIT | C++ and GPU shaders (m) | Yes (m) |
| Tectonic Explorer | n/a | MIT | TypeScript | n/a |

Notes on the table:

- **LaMEM with FastScape is a combined work.** The coupling links `fastscapelib-fortran` (GPL-3.0) into LaMEM. That does not matter for running it offline. It would matter for distributing such a binary.
- **FastScape in LaMEM and ASPECT means the Fortran library**, version 2.8.4, whose last release is three years old. The actively developed library is the C++ `fastscapelib`. `DESIGN.md` references [4] and [5] point at the C++ library's documentation, while [6] and [7] use the Fortran one. They are different code bases with different features.
- **PlateTectonicTools** may now be folded into GPlately 2.x. **[UNVERIFIED: from memory]**

### 6.2 Install paths

| Software | Linux | macOS on Apple Silicon | Verified? |
|---|---|---|---|
| LaMEM | Julia package `LaMEM.jl` with prebuilt binaries; or build from source against PETSc (`make mode=opt`; add `surf=scape` and set `FASTSCAPE_LIB` for the coupling) | Same Julia route | Source build flags and the `Fastscapelib_jll` prebuilt library: **[VERIFIED: docs]**. Apple Silicon support of the prebuilt binaries: (m) |
| ASPECT | Docker image, the `candi` script, or Spack | `candi` or Spack native build | (m) |
| Underworld2 / 3 | Docker for UW2; conda-style environment plus PETSc for UW3 | UW3 native; UW2 through Docker | (m) |
| pTatin3D | Manual build against a matching PETSc | Same | (m) |
| fastscapelib-fortran | CMake and gfortran | Same | **[VERIFIED: docs summary via search]** |
| fastscapelib | conda-forge or pip | Same | (m) |
| Landlab | `pip install landlab` or conda-forge | Same | (m) |
| goSPL | Conda environment or Docker; needs PETSc and MPI | Conda | (m) |
| Badlands | pip or Docker | Docker | (m) |
| pyGPlates / GPlately | pip or conda-forge | Same | (m) |
| gFlex | `pip install gflex` | Same | **[VERIFIED: README]** |
| CitcomS | Autotools and MPI; old toolchain | Uncertain | (m) |
| HyTeG | CMake, MPI; TerraNeo is the CMake option `HYTEG_TERRANEO_MODULE` | Uncertain | Option name: **[VERIFIED: docs summary via search]** |

### 6.3 Problem sizes and published runtimes

- **LaMEM.** See §3.2. The repository README is reported to say it has been tested from laptops to a cluster with 458,752 cores; a 2016 poster puts the practical production limit at about 8,191 cores because of the coarse-grid solver. **[VERIFIED: search summaries only]**
- **ASPECT.** A 2015 conference slide credited to R. Gassmoeller reports a mantle run of about 100 million degrees of freedom and 4,500 time steps taking about five days on 2,000 cores. **[VERIFIED: search summary only]** For the 2D lithosphere case see Silva and Choi in §3.2.
- **HyTeG / TerraNeo.** A 2026 preprint reports a scaling run at about 3 km global resolution with about 1e11 degrees of freedom. **[VERIFIED: search summary only]** This is mantle convection at exascale and is not relevant to a workstation.
- **goSPL.** See §3.2: more than 10 million nodes, 168 CPUs per time slice.
- **pTatin3D, Underworld, CitcomS, Badlands, Landlab, fastscapelib.** I found no runtime figure this session and state none.

### 6.4 Suitability for Tethys

| Software | (i) Reference to validate against | (ii) Training-data generator | (iii) Dependency |
|---|---|---|---|
| LaMEM (+ FastScape) | **Best candidate** for a coupled deformation reference: MIT, maintained, documented coupling, collision test case shipped (`t37_Collision_FastScape`) | Feasible in 2D and small 3D; not at published 3D resolutions on one machine (§7.3) | No: PETSc and MPI stack; byte-identical output across six targets is not a property of iterative parallel Stokes solvers |
| ASPECT (+ FastScape) | Good second reference; the Yuan 2024 and Neuharth 2022 setups are published | Same limits; heavier to build | No: GPL |
| Underworld2/3 | Possible; no advantage over LaMEM here | Possible | No: LGPL permits linking in principle, but the Python and PETSc stack does not fit a game runtime |
| pTatin3D | No: stale since 2021 | No | No: GPL |
| fastscapelib-fortran | **Yes** for stream power with deposition and marine transport; it is what both geodynamic codes call | Yes, cheap | No: GPL-3.0 |
| fastscapelib (C++) | **Yes** for flow routing with depressions and eroder building blocks | Yes | No: GPL-3.0 |
| Landlab | **Yes**, and the only MIT option with many components (routing, lakes, eroders, flexure) | Yes | Not as a runtime dependency (Python). MIT means its algorithms can be studied and ported with attribution. Check each component: some wrap GPL libraries such as gFlex |
| goSPL | Yes, for prescribed-tectonics runs with flexure, sediment and stratigraphy on large domains | Yes, with MPI | No: GPL-3.0 |
| Badlands | Marginal; superseded by goSPL from the same group | Marginal | No: GPL-3.0 |
| GPlates / pyGPlates / GPlately | Useful to **look at** how real boundaries evolve and to extract statistics. The project rule is no real datasets as inputs (DEC-A18) | Only for priors on plate speeds and boundary lifetimes | No: GPL-2.0-only |
| gFlex | **Yes** to check the in-house spectral flexure, including variable elastic thickness (finite difference) against constant thickness (FFT) | n/a | No: GPL-3.0. The mathematics is textbook and can be implemented independently; the repository already has |
| CitcomS, HyTeG / TerraNeo | No: mantle convection, outside F1 and F2 | No | No |

### 6.5 Licence traps

1. **Porting from GPL source into all-rights-reserved code.** Translating or closely following GPL code creates a derivative work. This covers ASPECT, both FastScape libraries, goSPL, Badlands, gFlex, GPlates and pTatin3D. Implement from the papers and from independent derivation, and record the source used. The repository already follows this rule ("GPL and LGPL are references only").
2. **[ASSUMPTION] Output of a GPL program is generally not covered by the GPL**, so fields produced by running these solvers offline, and model weights trained on them, are generally not derivative works of the solver. This is a legal assumption and needs confirmation by someone qualified before any weights are shipped.
3. **Input files are works too.** Parameter files and cookbooks copied from a GPL repository carry its licence. Write Tethys's own scenario files.
4. **A permissive wrapper does not relax the library under it.** The `fastscape` Python package is BSD-3-Clause, but it runs the GPL-3.0 Fortran library.
5. **MIT umbrella, GPL component.** Landlab is MIT, but a component that wraps gFlex pulls in GPL-3.0 when used.
6. **LaMEM is MIT only without FastScape.** A LaMEM binary built with `surf=scape` is a combined work with GPL-3.0 code.
7. **GitHub's licence label is unreliable.** It shows `NOASSERTION` for ASPECT and Underworld. Read the licence file.
8. **GPlates is GPL-2.0-only**, which is stricter than "or later" and incompatible with GPL-3.0 code in one binary. This is irrelevant to offline use.
9. **Research code attached to papers** may carry a different licence from the paper. Schott's `StreamPowerErosion` is MIT; others were not checked.
10. **Data are separate from code.** Plate models and rasters from EarthByte and others have their own terms; none were checked here.

## 7. Topic E: critical assessment of `DESIGN.md`

### 7.1 Is F1 the right fidelity?

**Yes, with a sharper definition.** "Reduced-order crustal deformation" in §5.1 is too loose to build or to test. The literature supports a specific minimum.

**[PROPOSAL] Minimum-fidelity model ("F1-min").** Each piece is deterministic and runs on a 2D grid.

| # | Piece | Why it is needed | Evidence | Tethys state |
|---|---|---|---|---|
| 1 | Prescribed plate kinematics through time | Supplies convergence flux, polarity and timing | Salles 2023 does this globally | Built (proportional-contact history) |
| 2 | Mass-conserving crustal thickening with a strength cap | Height is limited by crustal strength; extra flux widens the belt or makes a plateau | Wolf 2022; Houseman and England 1986 | Built (plate-free thin sheet) |
| 3 | Asymmetric wedge front whose width grows with accreted flux minus eroded flux | Foothills, mountain front, pro and retro asymmetry | Willett 1999; Whipple and Meade 2004; Yuan 2024 | Missing (replan item P8) |
| 4 | Airy isostasy plus elastic flexure of each load increment | Foreland basin, forebulge, moats, rift flanks, erosional rebound | Garcia-Castellanos 2002; Watts 1978 | Built (spectral, variable Te); not yet stepped in time |
| 5 | Stream power with deposition, hillslope diffusion, lakes | Valleys, foreland fill, the erosion side of the flux balance | Yuan et al. 2019; Braun and Willett 2013 | Preview only, after the history |
| 6 | Orographic rain from a linear-cost model | Sets which side erodes; asymmetry | Willett 1999; Hergarten and Robl 2022 (LFPM, **[VERIFIED: abstract]**) | Missing |
| 7 | Thermal terms: seafloor age-depth, stretching, hotspot swell and its decay | Margins, rifts, island life cycles | McKenzie 1978; Detrick and Crough 1978 | Mostly built |
| 8 | Arc and hotspot volcanism by rule | Arcs and chains at the right place and spacing | §5.3, §5.5 | Partly built |

Pieces 3, 5 inside the loop, and 6 are the real work. Pieces 2, 4 and 7 exist.

**What F1-min will not give:** discrete faults and fault spacing, strike-slip escape, lower-crust channel flow, basin inversion from first principles, and the effect of sedimentation on fault style (Neuharth 2022; Olive 2022). These need either rules or a mechanical model. The repository's intraplate findings already list rule-based forms for several.

### 7.2 Timestep, resolution and cost in the literature

| Quantity | Literature value | Source |
|---|---|---|
| Tectonic step in coupled codes | 10³ to 10⁴ years | Luo et al. 2026 |
| Landscape substep cap | 10 kyr default in ASPECT; user-set in LaMEM | ASPECT source; LaMEM docs |
| Tectonic step in a 2D orogen study | About 10 kyr | Yuan et al. 2024 |
| Maximum step in a 3D rift study | 20 kyr | Phillips et al. 2023 |
| Frame length in global landscape models | 1 Myr | Salles et al. 2023 (news release) |
| Kinematic procedural planets | 2 Myr | Cortial et al. 2019 (repo) |
| Surface grid in coupled 3D runs | 0.26-0.52 km over 100 km boxes; 2304 × 576 over 800 × 200 km | Luo et al. 2026 |
| Global landscape grid | 5-10 km | Salles et al. 2023 |

Reading these against `DESIGN.md` §5.3:

- **"Tens to hundreds of thousands of years" for the macrostep is at or above the top of what coupled research codes use.** The research codes are limited by the Stokes solve and free-surface stability, which F1 does not have, so a longer step is defensible. It must be shown by a convergence test, as §5.3 already says.
- **[ASSUMPTION] Horizontal advection sets a bound that the design does not mention.** Topography carried at plate speed v crosses one cell in dx / v. At 50 mm/yr this is 64 kyr for a 3.2 km cell and 8 kyr for a 400 m cell. A semi-Lagrangian scheme removes the stability limit but not the accuracy limit.
- **Sequential splitting is the norm.** Neither LaMEM nor ASPECT iterates between tectonics and surface within a step. §5.3's predictor-corrector option is a refinement to try only if a split-order test shows a problem.
- **The 0.1 % sediment budget residual (§9) is stricter than the research coupling**, whose transfer is "not strictly conservative". It is achievable inside one solver on one grid. It will be hard across a horizontal remap: BFECC, the scheme LaMEM uses, is not a conservative scheme. **[PROPOSAL]** Advect sediment thickness in flux form, or state the tolerance separately for the remap step.

### 7.3 Is F2 feasible on one workstation?

| Use of F2 | Verdict | Basis |
|---|---|---|
| A handful of 2D section runs (LaMEM or ASPECT with FastScape) to calibrate and check the wedge and plateau closures | **Feasible** | The LaMEM collision test ships with the code. The one published 2D cost found is about 6,100 core-hours for a high-resolution 20 Myr rift model (my arithmetic on the TACC figure); coarser runs cost less, by an amount I cannot quote |
| Small 3D boxes (about 100 km, 96³) | **Feasible** | 989 s on 64 cores, about 18 core-hours (my arithmetic) |
| 3D regional runs at published resolution (800 × 200 × 415 km, 384 × 96 × 96) | **Marginal**, one run at a time | 10,561 s on 256 cores, about 750 core-hours (my arithmetic); model time covered is not stated |
| "Tens of diverse trajectories" of 3D runs as surrogate training data (§6.3) | **Not on one workstation** at published resolutions | Tens of runs at hundreds to thousands of core-hours each. §6.3 already says "Large high-fidelity 3D runs may require external compute" |
| Domain match | **Poor** | Published coupled 3D domains are 100-800 km. A Tethys world is about 4,900 km wide (repo) |

Beyond cost, three scientific objections to the F2 neural deformation surrogate:

1. **No precedent found.** The only neural-operator geodynamics work I found is for mantle convection (Kong, Gurnis and Ross 2026, GJI, doi:10.1093/gji/ggag255, **[VERIFIED: arXiv abstract]**) and a CNN Stokes surrogate (arXiv:2505.16041, search summary only). Neither handles plasticity, faults, free surfaces or 50 Myr rollouts.
2. **The outputs are not what Tethys lacks.** A lithospheric reference gives fault-resolved strain. Tethys needs belt width, height, asymmetry and foreland geometry, which are low-dimensional and have analytical closures (§3.6).
3. **The earlier spike failed on tuning.** A surrogate inherits the parameter sensitivity of its teacher.

**[PROPOSAL]** Redefine F2 as "2D section reference runs to calibrate and falsify the F1 closures", and drop the regional deformation surrogate from the plan until F1-min has been shown to be the bottleneck.

### 7.4 Where the design is wrong, over-ambitious or missing something cheaper

**Likely wrong or out of date**

- **§2 and §5.1 describe the baseline from the README only.** The engine already has a thin viscous sheet, spectral flexure, a mantle module, a subduction module, stretching-based rift floors and an implicit stream-power preview. F1 is an integration and coupling task more than a new-physics task.
- **§2 quotes 50 m/block.** Recent project decisions work at 25 m/block (DEC-P25-39). I did not audit this; it is flagged for the architecture review.
- **§12 mixes two FastScape code bases** (see the note under §6.1).

**Over-ambitious**

- **A regional deformation surrogate (§6.1 row 3) and a mantle surrogate (row 5).** See §7.3.
- **A plume and melt operator (§6.1 row 8).** Ribe and Christensen's scaling laws already map buoyancy flux, lithospheric thickness and temperature to melt rate and swell size in closed form. A learned operator would be fitted to a model that already has an analytical summary.
- **Six model families.** The physics that controls belt shape is small enough to state in the table in §7.1.

**Missing or under-weighted**

- **Process widths in real metres do not fit the game.** DEC-P25-39 found real-scale belts 4,000-6,000 blocks wide and chose a lateral scale factor applied inside the physics. `DESIGN.md` §7 treats scale as a transform applied after simulation. These are different designs and the conflict needs an owner decision. **[ASSUMPTION]** Because flexural width scales as Te^(3/4), a shared lateral factor has to reach the elastic thickness, the sheet's length scales and the erosion law together, or foreland basins, belts and valleys will shrink by different amounts.
- **Analytical and steady-state stream-power solutions** (Steer 2021; Tzathas et al. 2024). For epochs of steady forcing, these replace many time steps with one evaluation. The repository already lists Tzathas as a quick-erosion candidate.
- **A wedge closure as the foothill generator.** `DESIGN.md` asks that "evolving fold-thrust wedges" be tested but names no model. Whipple and Meade's closed form is the obvious first one.
- **A linear-cost orographic model.** LFPM is linear in cell count and was built for coupling to landform models.
- **No characteristic arc-volcano spacing.** A regular spacing rule would be wrong; draw spacing at random.
- **Determinism as a constraint on fidelity.** Spectral flexure and implicit stream power are fixed-order algorithms and fit the byte-identical rule. Iterative nonlinear solvers are harder; the repository managed it for the sheet. This is a reason to keep F2 and F3 offline.
- **A prior planform model of exactly this kind exists.** TISC (Garcia-Castellanos 2002) couples kinematic thrusting, flexure and river transport in planform. Its licence was not determined; treat it as a paper reference until it is.

### 7.5 Recommendations

1. **[PROPOSAL]** Adopt F1-min (§7.1) as the definition of F1 in `DESIGN.md` §5.1, and mark which pieces exist.
2. **[PROPOSAL]** Make "erosion and flexural rebound inside the history" the first coupled experiment. It is the item deferred by DEC-P25-40 and it is the one feedback every cited orogen study depends on.
3. **[PROPOSAL]** Add the asymmetric wedge front as a closure on the collision and subduction boundaries, with polarity from the history, and judge it on foothill width and foreland depth.
4. **[PROPOSAL]** Use LaMEM (MIT) with FastScape as the single deformation reference, in 2D sections first. Use Landlab (MIT) and fastscapelib (GPL, offline only) as surface-process references.
5. **[PROPOSAL]** Remove the deformation, mantle and plume surrogates from the roadmap's planned work and leave them as named research questions.
6. **[PROPOSAL]** Write the scale decision (physics-internal factor against post-hoc transform) into `DESIGN.md` §7 before any coupled prototype is sized.
7. **[PROPOSAL]** Keep the arc and hotspot rules in §5.5 as the F1 form of §5.6.

## 8. Assumptions

- **[ASSUMPTION]** Fetch-tool paraphrases are accurate renderings of the pages.
- **[ASSUMPTION]** Tag dates on GitHub are release dates.
- **[ASSUMPTION]** Output and trained weights from GPL solvers are not derivative works (§6.5 item 2). Needs legal confirmation.
- **[ASSUMPTION]** Core-hour figures are wall time multiplied by core count from the quoted sources; they are my arithmetic, not published numbers.
- **[ASSUMPTION]** The advection bound and the Te^(3/4) scaling in §7 are my derivations from textbook relations, not quoted results.
- **[ASSUMPTION]** Items marked (m) in §6 are from memory and may be stale.

## 9. Open questions

1. What is the exact Beaumont number formula, and why does Yuan et al. 2024 report Bm ≈ 2 where Wolf et al. 2022 classify at 0.4-0.5? Needs the two full texts.
2. How much model time and how many steps do the LaMEM timings (989 s, 10,561 s) cover? The paper does not say; the archived input files would.
3. What does a coarse 2D LaMEM collision section cost on the project's 12-core machine? Unmeasured; no published figure found.
4. Does the lateral scale factor (DEC-P25-39) apply inside the coupled physics, and to which parameters?
5. What licence does TISC carry?
6. Does PlateTectonicTools still exist as a separate package, or is it part of GPlately 2.x?
7. Are the prebuilt LaMEM binaries available for Apple Silicon?
8. Is a wedge closure compatible with the thin sheet already producing the belt body, or do the two double-count thickening at the front?
9. Reef and atoll rules: the Darwin Point threshold and reef accretion rates were not verified.

## 10. Annotated bibliography

"Content" states how the description in this document was obtained. Every DOI below was resolved through Crossref this session unless the DOI cell says otherwise.

### Coupled tectonics and surface processes

| Citation | DOI or URL | Contribution to Tethys | Content |
|---|---|---|---|
| Luo et al. 2026, GMD 19, 11189-11207 | 10.5194/gmd-19-11189-2026 | Coupling recipe, grids, runtimes, limitations | **[VERIFIED: read paper (HTML) at gmd.copernicus.org/articles/19/11189/2026/]** |
| LaMEM FastScape manual page | unimainzgeo.github.io/LaMEM/dev/man/FastScape/ | Build flags, substepping, parameters | **[VERIFIED: read docs]** |
| ASPECT FastScape plugin | github.com/geodynamics/aspect, `source/mesh_deformation/fastscape.cc` | Default substeps, serial execution | **[VERIFIED: read code]** |
| Yuan et al. 2024, Nat. Commun. 15, 10362 | 10.1038/s41467-024-54690-4 | Orogen width against erodibility; rain feedback | **[VERIFIED: read paper (HTML) at pmc.ncbi.nlm.nih.gov/articles/PMC11604927]** |
| Wolf, Huismans, Braun, Yuan 2022, Nature 606, 516-521 | 10.1038/s41586-022-04700-6 | Orogen types; height from strength; two-phase decay | **[VERIFIED: read EGU abstracts EGU22-8815, EGU23-5283]**; paper itself not opened |
| Wolf et al. 2021, JGR Solid Earth 126 | 10.1029/2020JB021168 | Wedge-to-plateau growth sequence | **[VERIFIED: read abstract (OpenAlex)]** |
| Willett 1999, JGR 104, 28957-28981 | 10.1029/1999JB900248 | Asymmetry, erosion number, wind direction | **[VERIFIED: read abstract (OpenAlex)]** |
| Whipple and Meade 2004, JGR 109 | 10.1029/2003JF000019 | Analytical width and height law | **[VERIFIED: read abstract (OpenAlex)]** |
| Roe, Whipple, Fletcher 2008, Am. J. Sci. 308, 815-842 | 10.2475/07.2008.01 | Wedge with orographic rain | **[UNVERIFIED: from memory]** |
| Stolar, Willett, Roe 2006, GSA Spec. Pap. 398 | 10.1130/2006.2398(14) | Numerical critical orogen | **[UNVERIFIED: from memory]** |
| Hilley and Strecker 2004, JGR 109 | 10.1029/2002JB002284 | Erosion of critical wedges, Taiwan and Himalaya | **[UNVERIFIED: from memory]** |
| Simpson 2006, Basin Research 18, 125-143 | 10.1111/j.1365-2117.2006.00287.x | Fold-thrust, flexure, transport ratio | **[VERIFIED: read abstract (OpenAlex)]** |
| Garcia-Castellanos 2002, Basin Research 14, 89-104 | 10.1046/j.1365-2117.2002.00174.x | Planform thrusting + flexure + rivers | **[VERIFIED: read abstract (OpenAlex)]** |
| Neuharth et al. 2022, Tectonics 41 | 10.1029/2021TC007166 | ASPECT-FastScape rifts | **[VERIFIED: read abstract (OpenAlex)]** |
| Olive et al. 2022, PNAS 119 | 10.1073/pnas.2115077119 | Erosion efficiency and rift style | **[VERIFIED: read abstract (OpenAlex)]** |
| Bahadori et al. 2022, Nat. Commun. 13 | 10.1038/s41467-022-31903-2 | Coupled mantle, lithosphere, climate, surface | **[VERIFIED: read abstract (OpenAlex)]** |
| Braun and Yamato 2010, Tectonophysics 484, 181-192 | 10.1016/j.tecto.2009.08.032 | 3D finite-width wedge | **[UNVERIFIED: from memory]** |
| Ueda et al. 2015, Tectonophysics 659, 12-30 | 10.1016/j.tecto.2015.08.001 | 3D thermo-mechanical + geomorphic coupling | **[UNVERIFIED: from memory]** |
| Koons 1989, Am. J. Sci. 289, 1041-1069 | 10.2475/ajs.289.9.1041 | Two-sided wedge topography | **[UNVERIFIED: from memory]** |
| Beaumont, Fullsack, Hamilton 1992, in Thrust Tectonics | 10.1007/978-94-011-3066-0_1 | Erosional control of orogens | **[UNVERIFIED: from memory]** |
| Erdős et al. 2014, JGR 119, 9042-9061 | 10.1002/2014JB011408 | Inheritance and surface processes in belts | **[UNVERIFIED: from memory]** |
| Silva and Choi 2025, Sci. Rep. 15 | 10.1038/s41598-025-19691-3 | Source of the 2D ASPECT cost figure | **[VERIFIED: read news release at eurekalert.org/news-releases/1115358]**; paper not opened |
| Phillips et al. 2023, Solid Earth 14, 369-388 | se.copernicus.org/articles/14/369/2023/ | Typical 3D ASPECT rift set-up | **[VERIFIED: read paper (HTML)]**; DOI not checked |
| Salles et al. 2023, Science 379, 918-923 | 10.1126/science.add2541 | Global landscape model on prescribed tectonics | **[VERIFIED: read abstract (OpenAlex) and university news release]** |
| Salles et al. 2023, Nature 624, 115-121 | 10.1038/s41586-023-06777-z | Mesh size, CPU count, forcing | **[VERIFIED: read paper (HTML) at pmc.ncbi.nlm.nih.gov/articles/PMC10700141]** |
| Hergarten and Robl 2022, GMD 15, 2063-2084 | 10.5194/gmd-15-2063-2022 | Linear-cost orographic precipitation | **[VERIFIED: read abstract (OpenAlex)]** |
| Smith and Barstad 2004, J. Atmos. Sci. 61, 1377-1391 | 10.1175/1520-0469(2004)061<1377:ALTOOP>2.0.CO;2 | Linear orographic precipitation theory | **[UNVERIFIED: from memory]** |

### Surface-process numerics and graphics

| Citation | DOI or URL | Contribution to Tethys | Content |
|---|---|---|---|
| Braun and Willett 2013, Geomorphology 180-181, 170-179 | 10.1016/j.geomorph.2012.10.008 | Implicit O(n) stream power | (repo); **[UNVERIFIED: from memory]** this session |
| Yuan et al. 2019, JGR Earth Surface 124, 1346-1365 | 10.1029/2018JF004867 | Implicit O(N) erosion with deposition; foreland fill | **[VERIFIED: read abstract (OpenAlex)]** |
| Davy and Lague 2009, JGR 114 | 10.1029/2008JF001146 | Erosion and deposition law | **[UNVERIFIED: from memory]** |
| Cordonnier, Bovy, Braun 2019, ESurf 7, 549-562 | 10.5194/esurf-7-549-2019 | Linear-time routing through depressions | **[VERIFIED: read abstract (OpenAlex)]** |
| Steer 2021, ESurf 9, 1239-1250 | 10.5194/esurf-9-1239-2021 | Analytical 2D landscape evolution | **[VERIFIED: read abstract (OpenAlex)]** |
| Lague 2014, ESPL 39, 38-61 | 10.1002/esp.3462 | Stream power review | **[UNVERIFIED: from memory]** |
| Cordonnier et al. 2016, CGF 35, 165-175 | 10.1111/cgf.12820 | Uplift + stream power for terrain | **[VERIFIED: read abstract (OpenAlex)]**; (repo) read in full |
| Cortial et al. 2019, CGF 38, 1-11 | 10.1111/cgf.13614 | Procedural tectonic planets | **[VERIFIED: read abstract (OpenAlex)]**; (repo) read in full |
| Schott et al. 2023, ACM TOG 42 | 10.1145/3592787 | Uplift-domain authoring; fast drainage area | **[VERIFIED: read abstract (OpenAlex)]** |
| Schott et al. 2024, ACM TOG 43 | 10.1145/3658200 | Multi-scale erosion amplification | **[UNVERIFIED: from memory]** |
| Tzathas et al. 2024, CGF 43 | 10.1111/cgf.15033 | Analytical erosion for terrain | **[VERIFIED: read abstract (OpenAlex)]** |
| Cordonnier et al. 2018, IEEE TVCG 24, 1756-1769 | 10.1109/TVCG.2017.2689022 | Layered folding crust | (repo) abstract level |

### Reduced-order deformation, flexure and thermal subsidence

| Citation | DOI or URL | Contribution to Tethys | Content |
|---|---|---|---|
| England and McKenzie 1982, GJRAS 70, 295-321 | 10.1111/j.1365-246X.1982.tb04969.x | Thin viscous sheet, Argand number | **[VERIFIED: read abstract (OpenAlex)]** |
| Houseman and England 1986, JGR 91, 3651-3663 | 10.1029/JB091iB03p03651 | Plateau formation regime | **[VERIFIED: read abstract (OpenAlex)]** |
| Medvedev and Podladchikov 1999, GJI 136, 567-585 | 10.1046/j.1365-246X.1999.00734.x | Extended thin sheet | **[VERIFIED: read abstract (OpenAlex)]** |
| Royden 1996, JGR 101, 17679-17705 | 10.1029/96JB00951 | Crust-mantle coupling in orogens | **[UNVERIFIED: from memory]** |
| Clark and Royden 2000, Geology 28, 703-706 | 10.1130/0091-7613(2000)028<0703:TOBTEM>2.3.CO;2 | Lower-crust flow at plateau margins | (repo) abstract level |
| Davis, Suppe, Dahlen 1983, JGR 88, 1153-1172 | 10.1029/JB088iB02p01153 | Critical taper mechanics | **[UNVERIFIED: from memory]** |
| Dahlen 1990, Annu. Rev. Earth Planet. Sci. 18, 55-99 | 10.1146/annurev.ea.18.050190.000415 | Critical taper review | **[VERIFIED: read first page text (OpenAlex)]** |
| DeCelles and Giles 1996, Basin Research 8, 105-123 | 10.1046/j.1365-2117.1996.01491.x | Foreland basin system zones | **[UNVERIFIED: from memory]** |
| Jordan 1981, AAPG Bull. 65, 2506-2520 | 10.1306/03B599F4-16D1-11D7-8645000102C1865D | Thrust loads and foreland flexure | **[UNVERIFIED: from memory]** |
| Wickert 2016, GMD 9, 997-1017 | 10.5194/gmd-9-997-2016 | gFlex methods | **[VERIFIED: read README at github.com/awickert/gFlex]**; paper not opened |
| Watts 1978, JGR 83, 5989-6004 | 10.1029/JB083iB12p05989 | Oceanic elastic thickness | **[VERIFIED: read abstract (OpenAlex)]** |
| Wessel 1993, JGR 98, 12177-12190 | 10.1029/93JB00523 | Hawaiian flexure | **[VERIFIED: read abstract (OpenAlex)]** |
| Curry et al. 2019, EPSL 515, 26-37 | 10.1016/j.epsl.2019.03.009 | Foreland elastic thickness, Pyrenees | **[VERIFIED: read abstract (OpenAlex)]** |
| Weissel and Karner 1989, JGR 94, 13919-13950 | 10.1029/JB094iB10p13919 | Rift-flank flexural uplift | (repo) abstract level |
| McKenzie 1978, EPSL 40, 25-32 | 10.1016/0012-821X(78)90071-7 | Uniform stretching | **[UNVERIFIED: from memory]** |
| Parsons and Sclater 1977, JGR 82, 803-827 | 10.1029/JB082i005p00803 | Seafloor depth with age | **[UNVERIFIED: from memory]** |
| Stein and Stein 1992, Nature 359, 123-129 | 10.1038/359123a0 | GDH1 plate model | **[UNVERIFIED: from memory]** |
| Hillier and Watts 2005, JGR 110 | 10.1029/2004JB003406 | North Pacific depth-age | **[UNVERIFIED: from memory]** |
| Turcotte and Schubert 2014, Geodynamics, 3rd ed. | 10.1017/CBO9780511843877 | Flexure and cooling derivations | **[UNVERIFIED: from memory]** |
| Flament, Gurnis, Müller 2013, Lithosphere 5, 189-210 | 10.1130/L245.1 | Dynamic topography review | **[UNVERIFIED: from memory]** |
| Braun 2010, Nature Geoscience 3, 825-833 | 10.1038/ngeo1020 | Surface expressions of mantle dynamics | **[UNVERIFIED: from memory]** |

### Plumes and volcanism

| Citation | DOI or URL | Contribution to Tethys | Content |
|---|---|---|---|
| Sleep 1990, JGR 95, 6715-6736 | 10.1029/JB095iB05p06715 | Buoyancy flux catalogue | **[VERIFIED: read abstract (OpenAlex)]** |
| Ribe and Christensen 1999, EPSL 171, 517-531 | 10.1016/S0012-821X(99)00179-X | Scaling laws for melt, swell height and width | **[VERIFIED: read abstract (OpenAlex)]** |
| King and Adam 2014, PEPI 235, 66-83 | 10.1016/j.pepi.2014.07.006 | Updated swell catalogue | **[VERIFIED: read abstract summary via search of vtechworks.lib.vt.edu/handle/10919/103026]** |
| Hoggard, Parnell-Turner, White 2020, EPSL 542, 116317 | 10.1016/j.epsl.2020.116317 | Plume heat flux bounds | **[VERIFIED: read abstract summary via search of the ANU research portal]** |
| Crough 1983, Annu. Rev. Earth Planet. Sci. 11, 165-193 | 10.1146/annurev.ea.11.050183.001121 | Swell dimensions | (repo) abstract level |
| Morgan 1971, Nature 230, 42-43 | 10.1038/230042a0 | Plume hypothesis | **[UNVERIFIED: from memory]** |
| Detrick and Crough 1978, JGR 83, 1236-1244 | 10.1029/JB083iB03p01236 | Island subsidence from swell decay | **[VERIFIED: read abstract (OpenAlex)]** |
| Grigg 1982, Coral Reefs 1, 29-34 | 10.1007/BF00286537 | Atoll drowning threshold | **[UNVERIFIED: from memory]** |
| Syracuse and Abers 2006, G-cubed 7 | 10.1029/2005GC001045 | Slab depth under arcs | **[VERIFIED: read abstract (OpenAlex)]** |
| England, Engdahl, Thatcher 2004, GJI 156, 377-408 | 10.1111/j.1365-246X.2003.02132.x | Slab depth against descent speed | **[VERIFIED: read abstract (OpenAlex)]** |
| de Bremond d'Ars, Jaupart, Sparks 1995, JGR 100, 20421-20432 | 10.1029/95JB02153 | No characteristic volcano spacing | **[VERIFIED: read abstract (OpenAlex)]** |
| Jarrard 1986, Rev. Geophys. 24, 217-284 | 10.1029/RG024i002p00217 | Subduction parameter relations | **[UNVERIFIED: from memory]** |
| Royden and Husson 2006, GJI 167, 881-905 | 10.1111/j.1365-246X.2006.03079.x | Semi-analytic subduction | (repo) abstract level |
| Coffin and Eldholm 1994, Rev. Geophys. 32, 1-36 | 10.1029/93RG02508 | Large igneous province dimensions | **[UNVERIFIED: from memory]** |
| Courtillot and Renne 2003, C. R. Geoscience 335, 113-140 | 10.1016/S1631-0713(03)00006-3 | Flood basalt ages | **[UNVERIFIED: from memory]** |
| Ernst 2014, Large Igneous Provinces | 10.1017/CBO9781139025300 | Reference book | **[UNVERIFIED: from memory]** |
| Lipman 1997, Bull. Volcanol. 59, 198-218 | 10.1007/s004450050186 | Caldera subsidence geometry | **[UNVERIFIED: from memory]** |
| Roche, Druitt, Merle 2000, JGR 105, 395-416 | 10.1029/1999JB900298 | Caldera collapse experiments | **[UNVERIFIED: from memory]** |

### Software papers and surrogates

| Citation | DOI or URL | Contribution to Tethys | Content |
|---|---|---|---|
| Kronbichler, Heister, Bangerth 2012, GJI 191, 12-29 | 10.1111/j.1365-246X.2012.05609.x | ASPECT methods | **[UNVERIFIED: from memory]** |
| May, Brown, Le Pourhiet 2015, CMAME 290, 496-523 | 10.1016/j.cma.2015.03.014 | pTatin3D solver | **[UNVERIFIED: from memory]** |
| Moresi, Dufour, Mühlhaus 2003, J. Comput. Phys. 184, 476-497 | 10.1016/S0021-9991(02)00031-1 | Underworld method | **[UNVERIFIED: from memory]** |
| Thieulot 2011, PEPI 188, 47-68 | 10.1016/j.pepi.2011.06.011 | FANTOM | **[UNVERIFIED: from memory]** |
| Zhong et al. 2000, JGR 105, 11063-11082 | 10.1029/2000JB900003 | CitcomS | **[UNVERIFIED: from memory]** |
| Bauer et al. 2020, in LNCSE | 10.1007/978-3-030-47956-5_19 | TerraNeo | **[UNVERIFIED: from memory]** |
| Ilangovan, Kohl, Mohr et al. 2026, GMD 19, 1455-1472 | 10.5194/gmd-19-1455-2026 | HyTeG geodynamics | **[UNVERIFIED: title only]** |
| Hobley et al. 2017, ESurf 5, 21-46 | 10.5194/esurf-5-21-2017 | Landlab | **[UNVERIFIED: from memory]** |
| Barnhart et al. 2020, ESurf 8, 379-397 | 10.5194/esurf-8-379-2020 | Landlab v2 | **[UNVERIFIED: from memory]** |
| Salles, Mallard, Zahirovic 2020, JOSS 5, 2804 | 10.21105/joss.02804 | goSPL | **[VERIFIED: read docs at gospl.readthedocs.io]** |
| Salles, Ding, Brocard 2018, PLOS ONE 13, e0195557 | 10.1371/journal.pone.0195557 | Badlands | **[UNVERIFIED: from memory]** |
| Mather et al. 2023, Geosci. Data J. 11, 3-10 | 10.1002/gdj3.185 | pyGPlates, PlateTectonicTools, GPlately | **[VERIFIED: read abstract (OpenAlex)]** |
| Müller et al. 2018, G-cubed 19, 2243-2261 | 10.1029/2018GC007584 | GPlates | **[UNVERIFIED: from memory]** |
| Kaus et al. 2016, NIC Symposium proceedings | No DOI found | LaMEM methods | **[UNVERIFIED: from memory]**; citation not confirmed |
| Kong, Gurnis, Ross 2026, GJI 246 | 10.1093/gji/ggag255; arXiv:2601.23178 | Neural operators for mantle convection | **[VERIFIED: read abstract at arxiv.org/abs/2601.23178]** |
| Räss et al. 2022, GMD 15, 5757-5786 | 10.5194/gmd-15-5757-2022 | GPU pseudo-transient Stokes | (repo) abstract level |
| Coltice et al. 2019, Science Advances 5 | 10.1126/sciadv.aax4295 | Cost of plate-forming convection | (repo) abstract level |

### Citations I could not confirm or that need a second look

- **Neuharth et al., "Flexural strike-slip basins", Geology 49(3).** The DOI I tried (10.1130/G48394.1) did not resolve. The paper exists per a catalogue entry; year reported as 2021.
- **Kaus et al. 2016 (LaMEM, NIC Symposium).** No DOI found; Crossref returned an unrelated 2026 abstract.
- **Clague and Dalrymple (1987), USGS Professional Paper 1350, and Moore (1987) on Hawaiian subsidence.** Crossref returned different items. Not used above.
- **Wolf et al. 2022 Beaumont number formula.** Not obtained.
- **`DESIGN.md` references [1]-[5] and [9], [11]-[15]** are outside this topic and were not checked here, except that the DOI of [10] resolves.
