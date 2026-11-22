# Findings: a tectonic continent base (Phase 01.2)

**Brief:** `2026-11-18-tectonic-base-search.md`. **Date:** 2026-11-18. **Status:** first pass, ready for discuss-phase.

**Evidence tags:**
- **(S)** *read in source*: I read the code or its documentation source.
- **(D)** *from docs or papers*: abstracts, papers, reference works.
- **(E)** *my estimate or judgement*.

Nothing was built or run. No third-party code is adopted. Cortial et al. 2019 was read in full
(local copy: `papers/cortial-2019-procedural-tectonic-planets.pdf`, git-ignored); section 1b
summarises it.

## Short answer

- **No generator does what Tethys needs out of the box.** The best fit is Cortial et al. 2019,
  *Procedural Tectonic Planets*: plates move kinematically, and rules (not physics) turn
  subduction, collision, seafloor spreading and rifting into crust. It works at planet scale
  (crust resolution 50-500 km; 500k points is about 35 km on an Earth-sized planet), then
  "amplifies" the crust to ~100 m relief by blending **real SRTM elevation patches** chosen by
  orogeny type and rotated to the fold direction (S).
- **Tethys should adapt that idea to one continent, not a planet,** and replace the piece Cortial
  leaves to real-data amplification (Tethys may not use real datasets as inputs, DEC-A18): **per-setting structure** (fold-thrust ridges, half-grabens,
  strike-slip bends, arcs), produced as an *uplift-rate and rock* field for Phase 3 erosion,
  not as final heights.
- **Elevation should come from crust, not from added fields:** isostasy from crust thickness,
  seafloor depth from crust age, flexural basins beside loads. That removes the coastal cliffs
  and the unexplained interior seas by construction.
- **The history is the rock map.** Tracking crust type, age, orogeny and fold direction through
  the history gives DEC-A09 (strata) and erodibility almost for free.
- **Scale must change.** At 20 m per block a continent fits one tectonic setting. A band of
  about 50-80 m per block (E) lets one landmass hold an active margin, an old range, a basin
  and a passive margin, while fold ridges land a fun 50-150 blocks apart.
- **Full simulation stays the fallback** (platec-style or convection). It is less controllable,
  planet-oriented, and the main open code for it is LGPL.

## 1. Prior art

| Name | Link | Licence | Approach | What it produces | Verdict |
|---|---|---|---|---|---|
| **Cortial et al. 2019**, *Procedural Tectonic Planets* (CGF 38(2)) | doi:10.1111/cgf.13614 | paper (no code found) | Kinematic plates on a sphere; procedural rules for subduction, collision, seafloor generation, rifting; user-triggered events (S) | Continents, ridges, trenches, cordilleras, island arcs; per-point crust type, thickness, elevation, oceanic age and ridge direction, orogeny type and age, fold direction (S) | **Primary model reference.** Adapt to one continent. See 1b. |
| **Driftworld Tectonics** (hecubah) | github.com/hecubah/driftworld-tectonics | CC BY 4.0 (D) | Unity reimplementation of part of Cortial, with a LaTeX write-up of every formula and Cortial's original parameter values (S) | Same as above, partial | **Read for formulas.** Do not depend on it (Unity, C#). |
| **Cordonnier et al. 2016**, uplift + fluvial erosion (CGF 35(2)) | hal-01262376 | paper | User-painted uplift map, stream-power erosion on a stream graph (D) | Dendritic rivers, watersheds and ridges from uplift (D) | Confirms the split: **01.2 makes uplift, Phase 3 makes the mountains.** |
| **Cordonnier et al. 2018**, *Sculpting Mountains* (TVCG 24(2)) | hal-01517343 | paper | Layered crust that folds, volume-preserving, under collision; subduction gives asymmetry; volumetric uplift map; joint erosion (D) | Folded strata visible on eroded cliffs (D) | **Reference for fold structure and strata.** |
| **Tzathas et al. 2024**, analytical stream-power erosion (CGF 43(2)) | doi:10.1111/cgf.15033 | paper | Analytical solution of stream power: initial terrain + uplift map + time (D) | Fast eroded terrain (D) | Candidate for a **quick erosion preview** to judge uplift in 01.2 (optional). |
| **platec / plate-tectonics** (Viitanen; Mindwerks fork) | github.com/Mindwerks/plate-tectonics | LGPL-2 (D) | Particle-ish raster simulation: plates move, continents fold on collision, oceanic crust subducts (D) | Heightmaps; used by WorldEngine (D) | **Reference only** (LGPL, planet-wrap, low control). The "full sim" fallback archetype. |
| **Tectonics.js** (Davidson) | davidson16807.github.io/tectonics.js | CC BY 4.0 (D) | "Principled" browser simulator with rock columns per cell (D) | Crust age, composition, elevation, climate (D) | Reference for rock-column bookkeeping. |
| **Frozen Fractal**, *Around the World* pt 2 | frozenfractal.com (2023) | blog | Plates grown from continents; boundary type by crust pair and converge/diverge; a curve per type; transforms omitted (D) | Mountains, rifts, ridges, arcs, trenches | Lesson: plain curves looked too smooth until **noise on width and height** was added (D). |
| **Red Blob Games**, 1843 planet generation | redblobgames.com/x/1843-planet-generation | Apache-2.0 (D) | Boundary table (land/ocean × closing/opening) then distance-field interpolation (D) | Elevation | Author says it **"didn't work so well"** (D): boundary-only rules with interpolation are not enough. |
| **Experilous** (Andy Gainey) | archived blog | blog | Pressure and shear from relative plate motion at boundaries | Elevation | Classic reference; archive not fetchable this session. |
| **GPlates** | gplates.org | GPL (E, not checked) | Real plate reconstructions | Earth history | Not usable as code; useful to *look at* how real boundaries evolve. |

## 1b. Cortial et al. 2019, read in full

**Parameters (paper, Appendix A) (S):** time step 2 Myr; ridge crest -1 km; abyssal plain -6 km;
trench -10 km; highest continent 10 km; subduction distance 1800 km; collision distance 4200 km;
collision coefficient 1.3e-5 /km; max plate speed 100 mm/yr; oceanic damping 0.04 mm/yr;
continental erosion 0.03 mm/yr; sediment accretion 0.3 mm/yr; subduction uplift 0.6 mm/yr.
Examples use 40 plates and 30 % land. These are planet-scale and must be re-derived for one
continent (E).

**Crust per point (S):** type (oceanic or continental), thickness, elevation; for oceanic crust
its age and the local ridge direction; for continental crust the orogeny type (Andean from
subduction, Himalayan from collision), orogeny age and local fold direction.

**Rules (S):**
- *Who subducts:* of two oceanic plates the older goes under; oceanic always goes under
  continental; continent against continent starts a "forced" subduction that becomes a
  collision once the plates interpenetrate more than 300 km.
- *Subduction uplift* on the overriding plate = base rate × f(distance to front) ×
  g(relative speed) × h(elevation of the subducting plate). f is a piecewise cubic peaking at a
  control distance and fading to zero at the subduction distance; g = v/v0; h is the squared
  normalised elevation, so high features on the down-going plate (islands, plateaus) deform the
  overriding plate more. Fold direction drifts with the relative plate velocity.
- *Collision* is a discrete event: the terrane (any connected patch of continental crust) stops,
  sutures to the other plate, and raises a bump of radius r = rc·√(v/v0 · A/A0) around itself
  with a (1-(d/r)²)² falloff. **The new fold direction wraps around the terrane** (perpendicular
  to the direction from its centroid), so collision belts curve around what collided.
- *Seafloor*: new points between diverging plates blend a template ridge profile with the
  neighbouring plate elevations by distance to the ridge; the ridge direction is stored for
  amplification (transform-fault noise oriented by it, stronger on young crust).
- *Rifting*: a Poisson-triggered event splits a plate into 2-4 warped Voronoi fragments that
  diverge; it stops collisions from building one supercontinent.
- *Every step*: continental erosion proportional to elevation, oceanic damping with age,
  sediment filling of trenches, then low-frequency noise.
- *Slab pull*: subduction-front points tilt the subducting plate's rotation axis toward the front.

**Results (S):** realistic planets after a few hundred steps (~250 Myr). A crust step takes
0.2-1.9 s from 60k to 500k points; seafloor generation and rifting are the expensive parts and
run every 20-120 Myr. A user study preferred it over noise planets 97 to 47, and a tectonics
geologist (Nicolas Coltice) reviewed it.

**Limitations the authors list (S), each one something Tethys needs (E):**
- **No passive margins and no shallow continental shelf.**
- **No hotspots.**
- **No drainage or erosion beyond the simple decay term.**
- Rifting tears the plates apart instead of breaking them; too many forced subductions.
- Elevation is updated directly, not derived from thickness (isostasy is a Tethys addition (E)).
- Mountains at ~100 m come from real DEM patches, which Tethys cannot use (DEC-A18).

## 2. Rule sheet: what each setting looks like

Numbers are starting points in **real kilometres**; section 6 covers compression.

### Ocean-continent subduction (Andes, Cascades)
- **Trench** offshore. **Narrow shelf, steep slope, little or no continental rise**: the trench
  traps sediment (D).
- **Volcanic arc 100-300 km inland** from the trench (Dickson 1973; mean ~286 km in one global
  analysis) (D). The arc sits where the slab is ~100-130 km deep; **steeper slab, arc closer to
  the trench** (D).
- **Back-arc**: a retro-arc fold-thrust belt and foreland basin, or a high plateau when shortening
  is large (Altiplano). Andes: 200-700 km wide, ~4 km average height, with oroclines (bends) (D);
  trench-to-topographic-front width 300-900 km (D). Neogene shortening up to ~250 km (D).
- **Asymmetric** in cross-section by construction (E).

### Ocean-ocean subduction (Japan, Aleutians, Izu-Bonin)
- Trench + **curved island arc**, same arc-trench geometry (D). Can open a **back-arc basin**
  (D). For Tethys: the source of offshore islands and of terranes that later accrete (E).

### Continent-continent collision (Himalaya, Alps, Zagros)
- Crust doubles in thickness: Tibet 60-75 km vs a normal 35-40 km (D).
- Wide orogen: **fold-thrust belt** on the front, **suture** with ophiolite slivers in the core,
  **plateau** behind when the crust is thick enough (D).
- Behaves like a **critical-taper wedge**, like sand in front of a bulldozer: it thickens until
  its surface slope reaches a critical angle, then grows outward at that taper as it takes in
  new material at the toe (Davis, Suppe and Dahlen 1983; Dahlen 1990) (D).
- **Foreland basin** in front from flexure of the plate under the load (section 3).

### Continental rift and failed rift (East African Rift, Rio Grande, Rhine)
- Valleys typically **30-60 km wide**, about the thickness of the crust being stretched (D);
  Malawi rift ~50 km wide over 900 km (D).
- Built of **half-grabens**: one border fault with 2-5 km throw, segments ~100 km long whose
  **polarity flips** from segment to segment (Ebinger) (D). Segment length scales with lithosphere
  strength: >80 km in cold thick lithosphere (Baikal), <30 km in warm thin (D).
- Raised flanks (rift shoulders); deep lakes on the floor; volcanoes (D).
- A rift that succeeds becomes a gulf, then an ocean with **passive margins on both sides**; one
  that fails leaves a buried trough (aulacogen) (E, standard geology).

### Transform and strike-slip (San Andreas, Alpine Fault, Dead Sea)
- Long straight valleys; offset ridges and rivers (E).
- **Restraining bends** push up ridges (transpression); **releasing bends** open **pull-apart
  basins** (transtension) (D). Bends are often lazy-S or Z shaped, and pull-aparts grow toward
  rhomboids with offset (D). Example: a 60 km, 15° restraining bend makes a broad asymmetric ridge
  with en echelon anticlines (D).
- NZ Southern Alps: the fault-normal component of Alpine Fault motion raises the range;
  deformation spreads up to 200 km from the boundary (D). A key lesson: **the type changes along
  one boundary with its angle to the motion** (E).

### Passive margin (US East Coast)
- Not a plate boundary; the quiet trailing edge of a rifted continent (D).
- **Wide shelf** (world average ~80 km, but anything from none to 1500 km), shelf break at a
  remarkably uniform ~140 m, slope ~3° (1-10°), then a sediment **rise** and abyssal plain (D).
- Old, worn mountains inland if it began as a rift through an old orogen (E). Coastal plain.
  Where deltas live (E).

### Hotspot
- Volcanic chains that age along the plate-motion direction (Hawaii) (D); flood basalts make
  plateaus (E). Optional for 01.2.

### Oceanic spreading ridge
- Ridge crest ~2.5 km deep, deepening with age (section 3) (D). Offset by transform faults (E).

## 3. Elevation from crust

- **Airy isostasy:** elevation follows crust thickness; about **1 km of uplift per 5-7 km of
  extra crust** (D). Normal crust 35-40 km; Tibet's doubled crust carries ~5 km elevation (D).
  This one rule turns "thick crust where plates collided" into high ground, and "thinned crust
  at a rift or margin" into low ground or shelf.
- **Seafloor depth from age (Parsons and Sclater 1977):** `d = 2500 + 350·√t` m for t < 70 Myr;
  older floor flattens toward `d = 6400 − 3200·exp(−t/62.8)` m (D). A history that tracks crust
  age gives ridges, abyssal plains and their slopes directly.
- **Flexure:** a load (an orogen, a volcano) bends the plate down beside it, making a **foreland
  basin** and a small **forebulge** beyond (D). The flexural parameter runs from <40 km (young,
  hot) to >100 km (old, cold) (D); flexure spans ~200-300 km (D). Continental elastic thickness
  is bimodal: narrow, deep foreland basins (Apennines) vs wide, shallow ones (Ganges) (D).
- **Margins:** the shelf is thinned continental crust under ~140 m of water, then the slope
  down to oceanic depth (D). With elevation from thickness, the coast becomes a continuous
  transition, not a cliff (E).

## 4. Why real ranges are many, curved and uneven

- **Multiple parallel ridges.** Fold-thrust belts stack thrust sheets and folds. In the Zagros,
  anticlines sit **3.5-7.5 km apart** (wavelength) and run **20-50 km** along strike; fold
  trains of ~10 km wavelength are typical; soft layers between them erode faster, giving
  valley-and-ridge (D). Long "whaleback" anticlines (>100 km) form by **segments growing and
  coalescing** (D). The Appalachian Valley and Ridge is the eroded version (E).
- **Curved.** Belts follow the margin; subduction arcs curve; oroclines bend whole orogens (Andes)
  (D). A belt is a function of the boundary's shape, not a straight segment (E).
- **Tapered and varied along strike.** Width and height follow convergence rate and angle; the
  Andes widen from 200 to 700 km (D). Orogens split into three types (Wolf et al.): narrow and
  fast-eroding (Taiwan, Southern Alps), wide with plateaus (Himalaya-Tibet, Central Andes), and
  inactive ones decaying over tens to hundreds of Myr (Urals) (D).
- **Ending.** Folds plunge and die out; belts step down into foothills or hand over to an
  offset segment, never a cap (E).
- **Erosion finishes the job.** Uplift sets where rock rises; stream-power erosion cuts the
  ridgelines and valleys (Cordonnier 2016) (D). Climate can shift an orogen's crest and
  asymmetry but generally not reverse a tectonic uplift gradient (D).

## 5. History

- **Wilson cycle:** an ocean opens by rifting, closes by subduction, ends in collision and a
  mountain range; rifting later starts again (D). Rifts commonly reuse old sutures (E).
- **Terrane accretion:** continents grow at the edges by collecting island arcs,
  microcontinents and oceanic plateaus. Accretionary orogens are a **collage of terranes**
  separated by **ophiolite-bearing sutures** (example: five terranes, four ophiolite sutures in
  the Arabian Shield) (D).
- **Orogen life:** active (thick crust, high uplift) → inactive (root decays, relief worn down
  over 10s-100s Myr) (D). Old orogens keep their **fold grain and hard-rock bands**, which is
  what makes old worn ranges and their valleys look structured (E).
- **What to carry per cell for later stages (E):** crust type (oceanic, continental craton,
  arc, accreted terrane, suture/ophiolite, rift fill, passive-margin sediment), thickness,
  formation age, last orogeny age and type, **fold direction**, cumulative strain, volcanic
  flag. This is a rock map; DEC-A09 strata and Phase 3 erodibility read straight from it.

## 6. Scale

Today: 20 m per block, 8 blocks per cell (160 m cells), continents 4096-16384 blocks
(82-328 km). Real widths: arc-trench gap 100-300 km, orogens 200-900 km, rifts 30-60 km,
shelves ~80 km, fold spacing 3.5-10 km.

| m per block | 16k-block continent | Orogen 300 km | Rift 50 km | Fold spacing 5 km | Cell (8 blocks) |
|---|---|---|---|---|---|
| 20 (today) | 328 km | 15 000 blocks (wider than the continent) | 2500 | 250 | 160 m |
| 50 | 820 km | 6000 | 1000 | 100 | 400 m |
| 80 | 1310 km | 3750 | 625 | 63 | 640 m |
| 120 | 1970 km | 2500 | 420 | 42 | 960 m |

(E) At 50-80 m per block a 16k continent holds two or three tectonic settings, a range takes a
few thousand blocks to cross, and fold ridges are 60-100 blocks apart: walkable and
recognisable. Above ~100 m per block, river valleys and fjords would be a few blocks wide and
chunk-time refinement (Phase 5) would carry too much.

Two knock-on effects to decide (E):
- **Slope.** Horizontal compression with real heights steepens every slope by the compression
  factor. The engine has no vertical scale yet (heights are metres; the y 1024 mapping is
  Phase 2). Horizontal and vertical scale should be chosen together.
- **One scale or two.** Simplest is one `metres_per_block` everywhere, so erosion and tectonics
  agree. A separate "tectonic compression" (narrower orogens than real at the same metres per
  block) is possible but makes uplift widths and erosion length scales disagree.

## 7. Recommended model for 01.2

Kinematic history on a coarse grid, then structure at full resolution. Everything keyed by
`(seed, k)` and confined to the continent's own grid cell.

**Stage `tectonics` (history, coarse; new):**
- Grid of roughly 2-5 km cells over the continent's domain, flat (no sphere needed at ~1000 km)
  (E). Domain = the jittered cell, so neighbours never interact (DEC-01).
- Initial state: one or two old cratons, a few oceanic plates, optional microcontinents and
  arcs. About 3-8 plates (E).
- 4-8 epochs of tens of Myr, each a few 2 Myr steps (Cortial's step) (S/E). Cortial needs
  ~250 Myr for a realistic planet (S); one continent may need less (E). Each plate moves as
  a rigid body (rotation about a pole point in the plane). Plate motions change between epochs.
- Every boundary segment is classified from relative velocity: normal component →
  convergent/divergent, tangential → transform; oblique keeps both (E).
- Events: subduction (denser/older under lighter), collision (suture, merge, orogeny), rifting
  (split along a weak zone, preferring old sutures), spreading (new oceanic crust with age),
  terrane accretion. Cortial-style transfer functions for uplift and thickening, re-derived
  for continent scale (D/E).
- Old orogens relax (root decay, simple erosion term) (D/E).
- Output layers: crust type, thickness, age, orogeny age/type, fold direction, strain, active
  boundary map with type and rates, plate id. The **present-day boundaries and rates** feed the
  next stage.

**Stage `crust` (elevation from crust; replaces today's crust):**
- Isostasy (thickness and type → elevation), seafloor age → depth, flexural basins beside
  loads, thinned margins → shelf and slope (D/E).
- Output: base elevation, a continuous coast, explained low ground (rift floors, foreland
  basins, inland seas only where crust is thin).

**Stage `uplift` (structure; replaces today's uplift):**
- Present-day uplift **rate** (m/Myr) for Phase 3, built from per-setting structure oriented
  by fold direction and boundary geometry (this replaces Cortial's real-DEM amplification): segmented fold-thrust ridges with set wavelengths
  and plunging ends; arc-parallel coastal range and volcanic front at the arc-trench distance;
  half-grabens with alternating polarity; restraining-bend push-ups and releasing-bend
  pull-aparts (D/E).
- Output: uplift rate, rock erodibility from the history (hard cores, soft fills), and a
  structural-fabric layer.
- Noise only adds roughness inside this structure (vision rule).

**Optional, for judging:** a fast analytical erosion preview (Tzathas 2024 approach) in the
viewer, so 01.2 can be judged on "what the mountains will look like" without waiting for
Phase 3 (E). Needs a decision; it may be speculative scope.

**Fallback (your rule):** if the kinematic history cannot produce believable results across a
seed survey, move to a fuller simulation (platec-style particle plates or a simple convection
driver), written from scratch in Rust; platec is LGPL and only a reference (D/E).

## 8. Fit with Tethys

- **Determinism:** rigid motions in f64 with `libm`; overlap and subduction decisions by a
  total order (plate rank, then cell index); fixed-order loops; no RNG beyond the seeded hash
  (E). Same rules as today (DEC-A19).
- **Finite continent:** the history must stay inside the cell. Deep ocean beyond the domain is
  generic abyssal plain, so neighbouring cells' seafloor never needs to match (E).
- **Stage contract:** three stages instead of two, each its own versioned map file; the viewer
  steps through them unchanged (E).
- **Criterion 5** (ranges follow uplift parameters, survive zero noise) still holds: ranges come
  from the history (E).
- **Speed:** a 2-5 km history grid is ~40k-250k cells for a 1000 km domain; the full-resolution
  structure stage is a per-cell evaluation (E). Unmeasured.
- **Emergence rule:** the stages know tectonic *processes* (subduction, collision, rifting,
  strike-slip). Nothing knows "fjord" or "delta" (E). Discuss whether per-setting structure
  templates are acceptable as processes.

## 9. Open questions for discuss-phase

1. **Scale:** pick the metres-per-block band (suggest testing 50 and 80); vertical scale after.
   *User, 2026-11-18:* both configurable, horizontal first, and a continent need not hold every
   setting, so the low end of the band (or below) is fine if each continent shows one or two.
   *User, 2026-11-18:* **default 50 m per block, compare 80** in the seed survey. Continent
   spacing may need to change with it. Vertical scale is decided next, from this default.
2. **History depth:** how many epochs, and how many Myr? Enough for one full Wilson cycle?
   *User, 2026-11-18:* start with **two Wilson cycles** (roughly 400-600 Myr, ~200-300 steps at
   2 Myr), as a setting.
3. **Plate count and starting layout** per continent, and how much is random vs survey-chosen.
   *User, 2026-11-18:* **4-8 plates**, random from the seed: one or two continental fragments plus
   oceanic plates, sometimes a microcontinent or island arc that can accrete.
4. **Structure templates:** are per-setting fold, rift and bend patterns "process" enough under
   the no-scene-specific-code rule?
   *User, 2026-11-18:* start rule-based; reconsider emergent folding (Cordonnier 2018 style) if
   it shows issues or doesn't feel right.
5. **Preview erosion:** add the analytical preview to 01.2, or judge uplift fields alone?
   *User, 2026-11-18:* **include it,** explicitly labelled in the viewer as a preview (not the
   real Phase 3 erosion) and toggleable. Nothing downstream reads it.
6. **Seafloor reach:** how far out from the continent does simulated seafloor go before it
   becomes generic abyssal plain?
   *User, 2026-11-18:* the plate simulation covers the whole cell; within a band near the cell
   edge the seafloor fades smoothly to a plain abyssal depth (~5-6 km), so open ocean between
   continents is seamless.
7. **Hotspots:** in 01.2 or later?
   *User, 2026-11-18:* later (not needed for Scene A or C; add as volcanic points plates drift over).
8. **Success test for 01.2:** what does "right" look like in the viewer? Suggest a seed survey
   with labelled settings per seed, cross-sections through each boundary type, and no
   cell-to-cell cliff above a threshold at the coast.
   *User, 2026-11-18:* accepted. Counted checks: coastal height step under a set limit (today
   5.9 km worst); every enclosed below-sea patch tagged with its cause (rift, foreland basin,
   thin crust) or it fails; every belt traces to a logged tectonic event, with the event history
   in the report; byte-identical 3x3 determinism and criterion 5 still hold. Visual survey of
   ~20-30 seeds with user sign-off: curving, tapering, multi-ridge belts with no caps; distinct
   boundary types; old and young ranges across the survey; correct shelves, trenches and abyssal
   fade; mountains read as real with the erosion preview on. Plus a **cross-section tool** in
   the viewer (drag a line, see the height profile).

## Sources

- Cortial, Peytavie, Galin, Guérin (2019). *Procedural Tectonic Planets.* Computer Graphics
  Forum 38(2). doi:10.1111/cgf.13614.
- hecubah, *Driftworld Tectonics*, `Doc/sections/SimpleTectonicModel.tex` (CC BY 4.0).
- Cordonnier et al. (2016). *Large Scale Terrain Generation from Tectonic Uplift and Fluvial
  Erosion.* CGF 35(2). hal-01262376.
- Cordonnier et al. (2018). *Sculpting Mountains: Interactive Terrain Modeling Based on
  Subsurface Geology.* IEEE TVCG 24(2). hal-01517343.
- Tzathas, Gailleton, Steer, Cordonnier (2024). *Physically-based analytical erosion for fast
  terrain generation.* CGF 43(2). doi:10.1111/cgf.15033.
- Mindwerks *plate-tectonics* (platec fork); PlaTec on SourceForge (LGPL-2).
- Tectonics.js (Davidson), Frozen Fractal *Around the World* part 2, Red Blob Games 1843
  planet generation.
- Parsons & Sclater (1977), JGR 82, ocean floor depth and age.
- Dickson (1973) via EarthByte, arc-trench distances; Wada & Wang (2009); Ha et al. (2023).
- Davis, Suppe & Dahlen (1983); Dahlen (1990), critical taper.
- Ebinger (1989); Malawi rift studies; Wikipedia *Rift*, rift segmentation.
- Garfunkel & Greiling (2002); Watts (1992); DeCelles (2012), flexure and foreland basins.
- Cunningham & Mann (eds), *Tectonics of Strike-Slip Restraining and Releasing Bends*; McClay.
- Zagros fold studies (wavelength, axial length, coalescing folds; Ramsey, Walker & Jackson).
- Wolf et al., orogen types; Walcott (1998), Southern Alps; Andes (Wikipedia, Horton et al.).
- Cawood et al., accretionary orogens; Wilson cycle (EarthScope abstract, EGU 2017).
