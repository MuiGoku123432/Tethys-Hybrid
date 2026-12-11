# Findings: options for a physics-based tectonic engine

**Question:** if the kinematic plate history is swapped for a physical simulation (the DEC-P12-01 fallback), what are the candidate models, and how do they rank for Tethys?
**Date:** 2026-11-28. **Status:** first pass, for discussion. Front-runner per the user on 2026-11-28: option 1. Decisions and judging rules: `research/2026-11-28-physical-engine-decisions.md`.

**Evidence tags:**
- **(R)** *read in the Tethys repo* this session.
- **(D)** *from abstracts, search excerpts or page summaries*. No paper was read in full in this pass.
- **(E)** *my estimate or judgement*.

Nothing was built or run. No third-party code is adopted.

## Short answer

- **Option 1 stays first:** force-balanced plates and a thin viscous sheet for the lithosphere, over a 3D mantle solved layer by layer. Nothing found beats it on realism per second of compute.
- **Three other engine-level routes exist.** A lithosphere with memory in which plates form themselves (option 2), a particle lithosphere in which faults and blocks emerge (option 3), and keeping today's engine while replacing its weakest rules with physics modules (option 4).
- **Option 2 is best treated as stage two of option 1,** not a rival. Option 3 is a higher-risk experiment. Option 4 is the low-risk fallback.
- **Three cheap physics modules improve any of them:** a semi-analytic subduction model, an orogen size law from wedge mechanics and erosion, and lower-crust flow for plateau edges.
- **Most modules do not care which engine they sit on.** Building them first is useful under every outcome and lowers the risk of the swap.
- **True 3D stays parked.** A GPU buys about one order of magnitude; the gap is three or more.
- **No game or teaching simulator found runs continuum lithosphere physics or a mantle.** Option 1 would go beyond the peers, so there is no finished design to copy.

## 0. What any option has to fit (R)

| Constraint | Value |
|---|---|
| Swap point | One call, `world_history_reporting(...)`, returning `WorldHistory`; cut, broad pass, regions, column function, JNI and viewer read only that struct |
| Code replaced | `history.rs`, `rules.rs`, `plates.rs`: about 10,400 lines |
| Code that reads rule labels | Crust, uplift, relief, broad and region total about 9,500 lines. A rough keyword count finds about 120 lines that mention rule labels (orogeny codes, `wedge_position`, `belt_pos`, `belt_fill`, `upper_plate_regime`) against about 480 that read physical fields. One labelled branch can gate a lot of logic, so the readers still need tracing. *Corrected 2026-11-28: the first version of this row said all 9,500 lines branch on the labels, which overstated it.* |
| History grid | 1,536 x 1,536 coarse cells at 4.8 km on a wrapped domain, 1,152 steps at the default width |
| Time today | World tectonics 260-360 s of a 320-390 s creation; bar 600 s and 16 GB |
| Determinism | Byte-identical on six targets: `libm`, fixed-order loops, no FMA (ENG-08) |
| Licences | MIT, Apache-2.0, BSD, ISC, Zlib, CC0 in shipped natives; GPL and LGPL are references only |
| Inputs | No real datasets as inputs (DEC-A18) |

## 1. Engine-level options

| # | Option | In plain words | What emerges without a rule | Main risk | Verdict |
|---|---|---|---|---|---|
| 1 | Plates by force balance + thin viscous sheet + layered 3D mantle | Plates are pushed and pulled by real forces; continents squash like thick honey; the mantle below is solved with a shortcut that assumes each depth layer is uniform | Plate speeds and turns, wide belts and plateaus, deformation in weak zones far from the boundary, mantle swells, plume tracks | Cost of the sheet solve at world size; tuning without steering | **First** |
| 2 | One sheet with memory (damage rheology) | No plate outlines at all: rock weakens where it is strained and heals slowly, so plate boundaries draw themselves and old scars reopen | Everything in 1, plus plate boundaries, rifts along old sutures, reactivation | Plate-like behaviour only in part of the parameter range; flow in the reference models is driven from outside | **Stage two of 1** |
| 3 | Particle lithosphere (discrete elements) | The crust is millions of bonded grains; bonds break where stress is high | Discrete faults, strike-slip block escape, thickening | Many small time steps; parameters tuned by trial and error | **Experiment only** |
| 4 | Today's engine + physics modules | Keep the kinematic history; replace the regime rule, belt widths and swell noise with the section 2 modules | Less: only what each module covers | Stays a rule engine; the flatness problem (the earlier Phase 02.4) may need more rules anyway | **Fallback** |
| 5 | True 3D on a GPU, or an offline bake | Simulate every part of the mantle and lithosphere | Everything, in principle | Cost, plate-regime tuning, GPU determinism | **Parked** |

### Option 1: basis

- **Layered mantle.** With viscosity that varies only with depth, mantle flow is obtained by harmonic analysis and propagator matrices; Hager and O'Connell (1978) predicted observed slab dips this way (D). Propagator-matrix methods are one of the two standard families for mantle flow, next to full numerical codes (D). Tethys has a wrapped domain and a hand-written FFT for flexure (R), so the cost should be in the flexure class (E, not measured).
- **Thin sheet.** Crust thickness changes with the divergence of the flow, and buoyancy of thick crust limits further thickening (England and McKenzie 1982) (D). Lithospheric heterogeneity is needed to match Asian elevations (Vilotte et al. 1986) (D). Compared with a full 3D model, a thin sheet lacks buckling and lower-crust flow within a few hundred km of the collision zone (D), so folds stay with the structure stage.
- **Plate forces.** Slab pull, ridge push (a gravitational potential energy force) and mantle drag can be computed per plate and balanced as torques (Clennett et al. 2023; Lithgow-Bertelloni and Richards 1995) (D). Slab pull dominates (D).
- **Same family as the research standard.** Shells (Kong and Bird 1995) reduces the lithosphere to 2D with isostasy and vertically integrated strength, adds fault elements, and is described as the leading program for physics-based tectonics on 2D grids, where most competitors use 3D grids (D). It is Fortran on Intel MKL and models the present day, not a history (D): a reference for the method and for fault elements, not code to adopt.

### Option 2: lithosphere with memory

- Bercovici and Ricard (2013) ran two-dimensional flow calculations with a grain-damage rheology. Damage gave focused, plate-like strike-slip motion and long-lived relic weak zones; a plain power-law rheology did not (D).
- After the driving flow was rotated, old boundaries persisted, giving oblique margins and boundary inheritance (D).
- Their flow is driven by a prescribed source-sink field, used as a proxy for convection (D). In Tethys the driver would be option 1's forces (E).
- A cheaper stand-in exists: strain-dependent weakening, a parameterised damage rule that forms and preserves weak zones in convection models and can mimic the more complex grain-size physics (Fuchs and Becker 2019; Fuchs 2022) (D).
- **For Tethys (E):** start option 1 with fixed plate outlines and a strength map that already carries old sutures and rifts. Then let strength evolve with strain and healing. If boundaries hold up, drop the fixed outlines.

### Option 3: particle lithosphere

- Discrete element models of the India-Asia collision reproduce crustal thickening alternating with the escape of large blocks, and slip reversal on strike-slip zones, with no change in boundary conditions (Jiao et al. 2024) (D).
- An earlier group reports having to tune input parameters by trial and error (Yamada et al.) (D).
- **For Tethys (E):** this is the one route where faults and blocks emerge, which a thin sheet cannot do. At world size it needs millions of particles and far more, smaller time steps than a sheet. Worth a small side experiment only if strike-slip structure from option 1 looks wrong.

### Option 5: why a GPU does not change the answer

- Matrix-free pseudo-transient solvers handle 3D variable-viscosity Stokes flow with viscosity contrasts up to nine orders of magnitude, and scale to 4,995 cubed cells on 2,197 GPUs (Räss et al. 2022) (D).
- One GPU gives 5-11 times the throughput of a 32-core CPU on Stokes benchmarks; a matrix-based solver ran out of a single 48 GB GPU below 25 million degrees of freedom (Lee et al. 2026) (D).
- The reference plate-forming run took nine months on a supercomputer after five years of model development (Coltice et al. 2019, via CNRS) (D).
- **For Tethys (E):** the upper mantle at 10 km is about 36 million cells and four unknowns each. One consumer GPU closes one order of magnitude of a gap of three or more, results differ between GPU vendors at the bit level, and servers may have no GPU. An offline bake of a library of histories is possible in principle but gives a finite set of worlds and was not explored further.

## 2. Modules that fit any engine

| Module | What it computes | Replaces in Tethys today | Source |
|---|---|---|---|
| Semi-analytic subduction | Trench motion and slab shape from a thin elastic slab in a viscous upper mantle | The regime rule `R = Vup + 0.5 Vsub - c`, the fixed arc offset | Royden and Husson 2006 |
| Orogen size law | Steady-state belt width, crest height and crust thickness from the ratio of incoming crust to erosional efficiency | Fixed zone widths (`collision_zone_m`, `wedge_max_width_m`) and thickness ceilings | Whipple and Meade 2004; Roe et al. 2006 |
| Orogen type | Whether strength, flux balance or erosion controls a belt (Beaumont number) | Nothing today; a check on belt behaviour | Wolf et al. 2022 |
| Lower-crust flow | Plateau edges: weak deep crust flows outward and piles up against strong blocks | Hand-set plateau shapes | Clark and Royden 2000; Clark et al. 2005 |
| Layered mantle | Dynamic topography and mantle drag | The 1,000 km swell noise, world-fixed plumes | Hager and O'Connell |

Details (D):

- **Subduction.** In steady state, trench migration rates vary about linearly with slab buoyancy, and model rates agree with observed ones (Royden and Husson 2006). More buoyant slab entering the trench gives slower subduction, steeper dip and a shorter arc-trench distance, within about 2 Myr in the model (Royden and Husson 2011).
- **A caution on regimes.** A global compilation finds back-arc deformation is mostly controlled by the upper plate's absolute motion against a partly anchored slab, with trench motion limited to about 50 mm/yr (Heuret and Lallemand 2005). Today's rule already has that form, so the module refines it more than it overturns it (E).
- **Orogen size.** Width, crest elevation and crust thickness follow the ratio of accretionary flux to erosional efficiency, raised to a power set by the erosion process (Whipple and Meade 2004). Self-similar wedge growth strongly damps changes in size (Roe et al. 2008).
- **Orogen type.** Beaumont number above 0.5: still growing, strength-controlled (Himalaya-Tibet, Central Andes). Between 0.4 and 0.5: flux steady state (Taiwan). Lower: erosion-controlled (Southern Alps). Belt size depends on plate speed, crust strength and surface-process efficiency. The models pair a 2D thermo-mechanical code with FastScape (Wolf et al. 2022).
- **Lower-crust flow.** Flow in a 15 km channel at a viscosity of 2e18 Pa s around a rigid block can raise up to 1,500 m of topography over tens to a hundred km (Clark et al. 2005).

Two consequences (E):

1. The orogen laws need an erosion rate, so belt size and climate are tied together. A coarse erosion and sediment step inside the history would feed them and would move mass from ranges to basins and shelves. That pulls part of Phase 3 forward and needs a decision.
2. Each module can be built and judged on today's engine first. That makes the swap a sequence of useful steps and leaves option 4 as a real fallback.

## 3. What games and teaching simulators do

| Project | Model | Licence | Use to Tethys |
|---|---|---|---|
| Tectonic Explorer (Concord Consortium) | Physics engine computing forces, torques, accelerations and interactions between plates (D) | MIT; TypeScript (D) | **Read its source** as a working reference for force-balanced rigid plates. Physics details not in the README |
| pytectonics / Tectonics.js (Davidson) | Plates get a random speed and Euler pole; overlap means the denser crust subducts; a preset slab travel distance sets mountain width; the author chose a parsimonious model over a mechanistic one (D, from the older project wiki) | Not stated on the pages read | Kinematic. Nothing beyond what Tethys has |
| Songs of the Eons, then Gleba (Calandiel) | Plate tectonics simulation for orogenies and ocean features; Gleba lists Rust and Godot (D) | The open release excludes the world generator (D) | Closest peer product; no published method. World generation reported at 1-3 minutes, 5-7 on a laptop (D) |
| PlaTec | Assessed 2026-11-18 | LGPL | Reference only |

## 4. Recommended order (E)

Now roadmapped as Phases 02.4 to 02.8 (repo `.planning/ROADMAP.md`).

1. Layered mantle and subduction module, on today's engine. Judge swells, plume tracks, arc position and regimes in the viewer.
2. Spike the force-balanced plates and thin sheet on a small torus, outside the pipeline. Measure cost.
3. Swap behind a world setting, with no full adapter (user 2026-11-28): fields that are already physical pass straight through, a permanent belt classifier supplies belt type and the event log, and the rule leftovers (`wedge_position`, `belt_pos`, `belt_fill`, regime codes) are uprooted, with fold and foothill placement reading strain. Then an A/B flyover against the kinematic history on seeds 1 and 2444543505858278042.
4. Orogen size law and lower-crust flow as sub-grid closures in the sheet.
5. Evolving strength (option 2), then decide whether fixed plate outlines can go.

## 5. Open questions

1. Does a coarse erosion and sediment step go inside the history, or do the orogen laws take a fixed erosional efficiency until Phase 3?
2. May the 600 s creation bar loosen, and by how much? It sets the sheet's resolution.
3. Is option 4 (modules on today's engine) acceptable as the outcome if the spike fails, or is a physical lithosphere the goal regardless?
4. Still to read in full before design: Royden and Husson 2006, England and McKenzie 1982 with the 1983 correction, Bercovici and Ricard 2013, Whipple and Meade 2004, and the Tectonic Explorer source.

## Sources

- Hager, O'Connell (1978). *Subduction zone dip angles and flow driven by plate motion.* Tectonophysics 50. https://courses.seas.harvard.edu/climate/eli/Courses/EPS281r/Sources/Layered-mantle/dynamics/Hager-O'Connell-1978.pdf
- O'Malley et al. (2024). *Reconciling surface deflections from simulations of global mantle convection.* GMD 17. https://gmd.copernicus.org/articles/17/9023/2024/
- England, McKenzie (1982). *A thin viscous sheet model for continental deformation.* GJI 70(2). https://academic.oup.com/gji/article/70/2/295/557795 ; correction (1983).
- Vilotte et al. (1986). *Numerical study of continental collision.* GJI. https://www.geologie.ens.fr/~madariag/Papers/Vilotte-etal-GJI-1986.pdf
- Thin-sheet against 3D multilayer comparison. https://core.ac.uk/download/85224894.pdf
- Clennett et al. (2023). *Assessing plate reconstruction models using plate driving force consistency tests.* Scientific Reports. https://pmc.ncbi.nlm.nih.gov/articles/PMC10290141
- Lithgow-Bertelloni, Richards (1995). *Cenozoic plate driving forces.* GRL. https://discovery-pp.ucl.ac.uk/id/eprint/94137/1/95GL01325.pdf
- Kong, Bird (1995). *SHELLS.* JGR 100. https://earthref.org/ERR/40695 ; May, Bird, Carafa (2024). *ShellSet v1.1.0.* GMD 17. https://gmd.copernicus.org/articles/17/6153/2024/
- Bercovici, Ricard (2013). *Generation of plate tectonics with two-phase grain-damage and pinning: source-sink model and toroidal flow.* EPSL 365. https://people.earth.yale.edu/sites/default/files/files/Bercovici/13_BercoviciRicard-EPSL2013.pdf
- Bercovici, Ricard (2014). *Plate tectonics, damage and inheritance.* Nature. https://www.nature.com/articles/nature13072
- Fuchs, Becker (2019). *Role of strain-dependent weakening memory on the style of mantle convection and plate boundary stability.* GJI 218. https://par.nsf.gov/servlets/purl/10207324 ; Fuchs (2022), EGU22-9584. https://meetingorganizer.copernicus.org/EGU22/EGU22-9584.html
- Jiao et al. (2024). *Discrete element modelling of Southeast Asia's 3D lithospheric deformation during the Indian collision.* EGU24-4476. https://meetingorganizer.copernicus.org/EGU24/EGU24-4476.html
- Yamada et al. *Discrete element simulations of continental collision in Asia.* Exploration Geophysics. https://publish.csiro.au/EG/EG05001
- Räss et al. (2022). *Assessing the robustness and scalability of the accelerated pseudo-transient method.* GMD 15. https://gmd.copernicus.org/articles/15/5757/2022/gmd-15-5757-2022.html
- Lee et al. (2026). *High-performance geodynamics on GPUs using the PETSc CUDA backend (GAUZZ v1.0.0).* EGUsphere preprint. https://egusphere.copernicus.org/preprints/2026/egusphere-2026-2528/egusphere-2026-2528.pdf
- Coltice et al. (2019). *What drives tectonic plates?* Science Advances. https://pmc.ncbi.nlm.nih.gov/articles/PMC6821462 ; CNRS News. https://news.cnrs.fr/articles/what-makes-our-continents-dance
- Royden, Husson (2006). *Trench motion, slab geometry and viscous stresses in subduction systems.* GJI. https://www.staff.uni-bayreuth.de/~bt303373/website_dgg/Workshop.2005/PDF/royden.pdf ; Royden, Husson (2011), *Subduction with variations in slab buoyancy.* https://hal-insu.archives-ouvertes.fr/insu-00563667
- Heuret, Lallemand (2005). *Plate motions, slab dynamics and back-arc deformation.* PEPI 149.
- Whipple, Meade (2004). *Controls on the strength of coupling among climate, erosion, and deformation in two-sided, frictional orogenic wedges at steady state.* JGR 109. https://earthref.org/ERR/80939/
- Roe, Stolar, Willett (2006), GSA Special Paper; Roe, Whipple, Fletcher (2008), American Journal of Science 308. https://earthweb.ess.washington.edu/roe/Publications/RoeEtal_ClimateWedge_08.pdf
- Wolf, Huismans, Braun, Yuan (2022). *Topography of mountain belts controlled by rheology and surface processes.* Nature 606. https://doi.org/10.1038/s41586-022-04700-6
- Clark, Royden (2000). *Topographic ooze.* Geology 28. Clark, Bush, Royden (2005). *Dynamic topography produced by lower crustal flow.* GJI 162. https://thales.mit.edu/bush/wp-content/uploads/2012/10/Dynamic_topography.pdf
- Tectonic Explorer. https://github.com/concord-consortium/tectonic-explorer ; description in Science Scope, March/April 2022. https://par.nsf.gov/servlets/purl/10422557
- pytectonics model overview. https://sourceforge.net/p/pytectonics/wiki/Model%20Overview
- Songs of the Eons and Gleba. https://demiansky.itch.io/songs-of-the-eons ; https://calandiel.itch.io/gleba ; https://itch.io/post/9879184
- Tethys repo: `tethys-engine/src/stages/tectonics/`, `world/mod.rs`, `world/inputs.rs`; `.planning/PROJECT.md`; `.planning/phases/02.2-finite-world/02.2-SURVEY.md`. Earlier findings: `research/2026-11-18-tectonic-base-findings.md`, `research/2026-11-28-intraplate-uplift-findings.md`.
