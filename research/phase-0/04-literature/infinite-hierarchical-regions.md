# Infinite hierarchical geological regions

**Phase 0 literature note. Date: 2026-12-10. Research only; nothing was built or run.**
Scope: how to build a deterministic, visitation-order-independent, effectively infinite world from finite simulated regions when drainage, plates and sediment are non-local. Evaluates DESIGN.md §3 ("Infinite regional architecture and boundary protocol").

## Status labels used in this note

| Label | Meaning |
|---|---|
| **[VERIFIED: read at URL]** | The page was fetched this session and the stated facts were read from it. Fetches go through a summarising tool, so numbers are as that tool extracted them, not hand-checked against a PDF. |
| **[METADATA VERIFIED]** | DOI, title, authors and venue confirmed through Crossref or DOI content negotiation this session. What the paper *says* is from memory. |
| **[REPO]** | Read in source by this project's earlier research (tagged "S" there), or measured in the repo's own surveys. Not re-read this session. |
| **[UNVERIFIED: from memory]** | Not checked this session. |
| **[PROPOSAL]** / **[ASSUMPTION]** | My recommendation / something I assumed. |
| **[ARGUMENT]** | My own reasoning, not a published result. |

## Executive summary

1. **The natural closed unit of drainage is a landmass, not a tile.** With erosion in the loop, a point's elevation depends on its whole upstream catchment (discharge) *and* its whole downstream path (base level), and neighbouring catchments compete at divides. The dependency set of one land cell is therefore the connected land it sits on. Sea level is the only boundary condition that both sides of a seam can know without either having generated. **[ARGUMENT]**
2. **Three properties cannot all hold:** unbounded connected land, exact catchments (every river carries its true upstream area and reaches a true sink), and a bounded dependency radius. Every published infinite generator gives up one of them. **[ARGUMENT]**, supported by the survey below.
3. **Standard escapes**, in order of how much they cost: ocean moats (give up unbounded land); a bounded parent solved first with children constrained to it (give up unboundedness at the top level); river-graph-first planning (give up emergent drainage); truncated context with fixed padding (give up exact catchments); a single global pass (give up laziness).
4. **Minecraft's world is finite.** The border is at ±29,999,984 blocks **[VERIFIED]**. At 50 m per block that is about 3.0 million km wide: room for roughly 93,000 macroregions the size of today's 196,608-block finite world (arithmetic, §5). A player in a boat needs about 7 hours to cross *one* **[ASSUMPTION: boat speed 8 blocks/s, from memory]**. "Effectively infinite" is met by a lattice of finite worlds; nothing in the VISION needs land that crosses a macroregion seam.
5. **Recommendation [PROPOSAL]:** adopt DESIGN's second option, and build it out of what exists. Tile the plane with macroregions, each one being today's finite world (wrapped tectonic domain, cropped, border tapered to abyssal ocean, broad pass, lazily refined regions). Hide the seam with three devices: irregular macroregion outlines from a hashed, warped lattice; an L0 ocean-floor field that is a pure function of world coordinates and is what both sides taper to; and L0 islands and hotspot chains that live in the gaps as independent small landmasses (the legacy continent path). Land-crossing boundaries already exist one level down, between regions inside a macroregion, where a bounded parent (the broad pass) is available.
6. **DESIGN's third option (land crossing macroregion seams) is achievable only through a bounded parent solve**, which is the same thing as a bigger macroregion. It should stay a research item until someone shows a continent that will not fit in one macroregion.
7. **L0 as described in DESIGN is coherent for static, hashed attributes and for prescribed kinematics, and not coherent for an interacting plate history.** See §4.

## 1. What makes the problem hard

### 1.1 Dependency horizon of each process

| Process | What a point's value depends on | Bounded? |
|---|---|---|
| Noise, hashed seeds | The point's coordinates | Yes, radius 0 |
| Blur, relaxation, fixed-iteration erosion | A neighbourhood that grows with iteration count | Yes, radius = kernel × iterations (LayerProcGen calls this the *effect distance*) |
| Flow accumulation (drainage area, discharge) | Every cell upstream | No: bounded only by the catchment |
| Depression filling, lake level, spill point | The lowest saddle on the whole rim of the depression | No: bounded only by the basin |
| Stream-power incision | Upstream area (through discharge) and the downstream profile to base level (knickpoints travel upstream) | No: bounded by the catchment in both directions |
| Divide position | Erosion rates on both sides | No: couples adjacent catchments, so transitively the whole landmass |
| Sediment budget | All upstream sources, the sink at the mouth | No |
| Rigid plate kinematics | Relative motion of the two plates at a boundary | Pairwise at one instant; the *history* moves plates farther than their own width |
| Flexure, isostasy | Loads within a few flexural wavelengths | Yes, hundreds of km **[UNVERIFIED: from memory]** |
| Orographic rain | Terrain upwind along the moisture path | Bounded by the fetch one chooses to model |

River catchment areas on connected land are heavy-tailed: the classical result is a power-law exceedance, with an exponent near 0.43 (Rodríguez-Iturbe and Rinaldo) **[UNVERIFIED: from memory]**. So for any fixed radius there are points whose discharge depends on land beyond it. This is the core of the impossibility in summary point 2.

### 1.2 What is decomposable exactly

Two results from geoscience show that the non-locality is *thin*, even though it is unbounded:

- **Barnes (2017), tiled flow accumulation.** Flow accumulation over a raster too big for memory can be computed exactly by processing tiles independently, reducing each to information about its perimeter, solving a small global problem over perimeters, then finishing each tile. The paper reports a fixed number of memory-access and communication events per cell and a 2-trillion-cell run **[VERIFIED abstract: arXiv 1608.04431]**; the perimeter mechanism is **[UNVERIFIED: from memory]**. The lesson: what crosses a tile edge is a one-dimensional set of fluxes, but you need *every* tile's perimeter before any tile is final. Exact, not lazy.
- **Cordonnier, Bovy and Braun (2019), basin graph.** Local minima are resolved by building a graph whose nodes are basins and whose edges are the passes between them, then routing across it in linear time **[METADATA VERIFIED; mechanism from memory]**. The lesson: the global part of drainage is a small graph over basins, which a coarse parent can own.

Both say the same thing for Tethys: **a coarse level can own the global topology (which basin spills where, how much water crosses which edge), and fine levels can then work locally under those constraints.** Neither removes the need for the coarse level to be bounded.

## 2. Survey of approaches

### 2.1 Graphics and procedural generation

| Approach | How it gets infinity / order independence | What it gives up | Status |
|---|---|---|---|
| **Perlin-style lazy functions** | Value is a function of coordinates and seed | All non-local structure; no drainage | Perlin 1985 **[METADATA VERIFIED]** |
| **Vanilla Minecraft structure sets** | The world is cut into `spacing`×`spacing`-chunk regions; each region's attempt position is drawn from an RNG seeded by world seed, region coordinates and a per-set `salt`; `separation` bounds how close neighbours can be | Nothing is negotiated between regions; spacing constraints are met by construction | Fields and semantics **[VERIFIED: minecraft.wiki/w/Structure_set]**; the exact seed-mixing formula is **[UNVERIFIED: from memory]** |
| **LayerProcGen (Johansen)** | A DAG of layers; each layer's chunks read lower layers over their own bounds plus a declared *padding*; padding ≥ effect distance; "owned within bounds" decides which chunk owns an object that straddles chunks; higher layers can use chunks "orders of magnitude larger" for top-down planning | Anything whose effect distance is unbounded. The docs list "initial terrain heights → eroded terrain heights" as a padded operation, i.e. fixed-iteration erosion only | **[VERIFIED: repo cloned and Documentation/*.md read]**. Licence MPL-2.0 **[VERIFIED]**: reference only for an all-rights-reserved codebase |
| **Infinite "modifying in blocks" WFC (Boris the Brave)** | Four fixed layers of blocks offset by half a block; layer 1 blocks do not touch, each later block overlaps exactly two earlier ones; a layer-4 block needs 12 earlier blocks; lazy and order-independent | About 4× the work; nothing larger than a block can be expressed | **[VERIFIED: boristhebrave.com/2021/11/08/infinite-modifying-in-blocks/]**. Model synthesis (Merrell and Manocha 2011) is the origin of modifying in blocks **[METADATA VERIFIED; link from memory]** |
| **Génevaux et al. 2013** | River graph grown first from the coast inward, then watersheds, then terrain built around it | Finite domain; rivers are planned, not emergent; only fluvial terrain | **[METADATA VERIFIED]** + **[REPO]** |
| **Dendry (Gaillard et al. 2019)** | Locally computable branching: 5×5 cells per level, each level attaches to the nearest coarser segment | No drainage area; follows a control function; pits where the control function has minima | **[METADATA VERIFIED]** + **[REPO]** |
| **Argudo et al. 2019, orometry** | Synthesises peaks and saddles to match prominence/isolation statistics, then terrain | Finite domain | **[METADATA VERIFIED; content from memory]** |
| **Cortial et al. 2019, tectonic planets** | Plates simulated on a whole sphere, then amplified | It is a finite planet: the global solve *is* the method | **[METADATA VERIFIED; content from memory]** |
| **Dwarf Fortress; Undiscovered Worlds** | Finite world generated whole, then each coarse cell expanded on demand; UW computes river crossing points as a function of the shared edge so neighbours agree | Finite world | DF **[UNVERIFIED: from memory]**; UW **[REPO: source read in the 2026-11-18 assessment]** |
| **No Man's Sky** | Functional voxel noise per planet; no neighbour context | Non-local structure | The two GDC 2017 talks exist **[VERIFIED: search listing of gdcvault.com/play/1024265 and /1024514]**; their content is **[UNVERIFIED: from memory]** |
| **Outerra; Elite Dangerous; Star Citizen** | Real or authored coarse data refined by fractal detail (Outerra); per-body noise stacks | — | **[UNVERIFIED: from memory]**. I found no primary technical source this session and make no specific claim |
| **InfiniteDiffusion / Terrain Diffusion (Goslin 2026)** | Overlapping diffusion windows on a fixed lattice; noise is a function of seed and tile coordinates; blending truncated to T = 1 or 2 steps so each window depends on a bounded set of neighbours; hierarchy from a 23 km/pixel coarse map down; LRU cache is only an optimisation | No hydrology guarantee: the paper's only remark is that T = 1 makes hydrology "fail more often" | **[VERIFIED: arxiv.org/html/2512.08309v4, first 100k characters]** |
| **Plate-local rivers (Davis 2026)** | One hashed plate seed per lattice cell, jitter ≤ 1/3 so a 3×3 search is exact; rivers traced per plate on a coarse grid and cached per plate; a border margin keeps every river inside its plate | **Rivers never cross plate boundaries**; no drainage area or erosion; lakes are fixed-radius disks | **[VERIFIED: arxiv.org/html/2610.00301v1]**. A preprint, not peer reviewed as far as the page shows |

The last row matters most. It is the newest work aimed squarely at "downhill rivers in an infinite world", and it gets there by making the river domain a closed cell. That is the moat escape with plates instead of oceans.

### 2.2 Scientific practice

- **Landscape evolution models** run on a bounded grid with one of three edge types: fixed elevation (base level), closed (no flux), or periodic. FastScape's implicit O(n) solver (Braun and Willett 2013) orders nodes from base level upstream **[METADATA VERIFIED; content from memory]**. I found no standard practice of nesting a fine LEM inside a coarse one with flux exchange; my search returned divide-migration studies but nothing on nested LEM grids, so treat "nested LEMs" as **not found**, not as non-existent.
- **Regional geodynamic models** prescribe side velocities or free-slip walls and keep the region of interest away from the walls **[UNVERIFIED: from memory]**.
- **One-way nesting in climate models**: a regional model takes its lateral boundary values from a global parent and blends them in over a relaxation ("sponge") zone; the child never feeds back **[UNVERIFIED: from memory]**. This is the closest scientific analogue of a macroregion tapering to an L0 field across a band, and it is the pattern today's border taper already follows.

## 3. DESIGN §3's three options

### 3.1 Independent continents (legacy control)

Each landmass is closed; sea level is the shared boundary. Exact drainage, zero cross-dependency, trivially order-independent. What it cannot give: several landmasses that share one tectonic history (a rifted pair, an arc facing a continent), and inland seas between them. The repo's finite world already left this design for those reasons.

### 3.2 Finite multi-landmass macroregions separated by deep ocean

One bounded tectonic and broad-erosion solve per macroregion; all drainage closes inside it. The seam lies in abyssal ocean, where the only fields that must match are bathymetry and whatever marine layers exist. This is what the repo's finite world is today: a wrapped domain 1.5× the playable width, a playable square cut where the border band holds the least continental crust, and a taper that reaches "full abyssal weight at the edge" so "every border is still ocean" **[REPO: 02.2-SURVEY, crop and border sections]**.

Risks, all about *visibility* of the seam and none about correctness:

- **Straight coasts.** The survey records that land touched the playable edge on every gate seed at 1.25× and that the taper "drowns it into a coast there" **[REPO]**. A lattice of such squares would show straight drowned coasts on a grid. Fix: an irregular outline (§6).
- **A regular grid of moats** visible on a map. Same fix, plus variable gap width.
- **Empty moats.** Fix: L0 islands and hotspot chains.
- **Sediment and currents stop at the seam.** DESIGN already accepts a deep-ocean terminal sink as "an explicitly accounted approximation".

### 3.3 Shared hierarchical regions with land-crossing boundaries

**Can the same boundary identity be obtained from either side without the other having generated?** Yes, under exactly one condition: the identity must be a function of something *both sides can read that neither side produces*. There are only two candidates.

1. **A pure hash of the shared edge** (Undiscovered Worlds' crossing points; Minecraft's salted regions). This fixes *where* a river crosses and at what height. It cannot make the discharge on the downstream side equal the catchment on the upstream side, because that catchment has not been computed. Rivers are then continuous in geometry and wrong in size. Acceptable for brooks, not for a river that is supposed to reflect a mountain range.
2. **A parent solve covering both sides** (Génevaux's river-first idea turned into a hierarchy; multigrid). The parent fixes the coarse directed drainage graph, the crossing points, the bed elevation and the discharge at each crossing. Each child treats a crossing as a fixed-elevation node with a prescribed inflow. Both children read the parent, so neither needs the other.

Cost of route 2:

- **The parent must be bounded**, and its own edges need the same treatment. The recursion ends only at a finite top (the world) or at a level closed by ocean. So "land-crossing at level N" always means "closed at level N+1".
- **Topology is frozen at parent resolution across child borders.** A child cannot move a crossing point, capture a river across its border, or shift a divide that the border cuts. Inside the child, everything still evolves.
- **The shared edge must be refined before either interior.** Order: corners, then edges (from parent data plus a hash of the edge ID), then interiors. This is the same dimensional ordering as the layered WFC scheme and UW's edge-hashed crossings. DESIGN's "single canonical owner for shared interfaces" is this rule.
- **Parent and child disagree in the interior** (the child's refined relief is not the parent's). Mass budgets close only at the parent level.

DESIGN §3 already states most of this ("precompute the coarse directed drainage graph over a bounded parent catchment"; "do not claim that overlap alone solves global hydrology"). The analysis above agrees with it. What DESIGN leaves open is *where the hierarchy closes*. The answer proposed here: at the macroregion, by ocean.

**The repo already implements route 2 one level down.** World creation runs history and the broad pass for the whole finite world; regions are then built lazily, nearest-first, from the stored parent fields **[REPO: `tethys-engine/src/world/mod.rs` header; 02.2-SURVEY]**. Region borders cross land freely. When real erosion arrives (Phase 3), the question "which level owns the drainage graph" should be answered the same way: the broad pass owns it.

## 4. Is the L0 scaffold coherent?

DESIGN's L0: "coordinate-addressable seeded plate provinces, motion/event schedule, plume IDs, climate forcing and broad ocean/land propensity. Shared across regions; no mandatory global allocation."

| L0 content | Locally evaluable? | Notes |
|---|---|---|
| Province seeds on a hashed, jittered lattice | **Yes.** With jitter bounded below half a cell, nearest-seed lookup needs a fixed neighbourhood (3×3 at jitter ≤ 1/3, per Davis 2026 **[VERIFIED]**; this is Worley's cellular basis **[METADATA VERIFIED]**) | Poisson-disc spacing can be had by relaxing within a padded neighbourhood (LayerProcGen's point-relaxation example **[VERIFIED]**) |
| Static province attributes (crust type, age class, land propensity) | **Yes**, hash of province ID | |
| Instantaneous relative motion at a province boundary | **Yes.** Give each province a hashed velocity; the boundary type is a function of the pair, so either side computes it | Nothing forces the velocities to be physically compatible, but nothing in an infinite plane forces a global plate circuit either |
| A prescribed schedule (piecewise-constant velocities per epoch, hashed per province) | **Yes**, as a table | Boundary *histories* are then pair functions |
| The *geometry* through time | **No.** At plate speeds over geological time, a plate moves farther than its own width; who neighbours whom changes; boundaries are created and consumed. Evaluating the past configuration at a point has no bounded neighbourhood | This is why Cortial et al. and the repo's world history simulate a closed domain |
| Plume positions, drift and lifetimes | **Yes**, hashed points with analytic tracks | A hotspot chain is a curve: plume track minus plate motion. No simulation needed |
| Climate forcing (latitude bands, prevailing wind) | **Yes**, a function of coordinates | |
| Abyssal ocean-floor depth away from any macroregion | **Yes**, if defined as a function of coordinates | |

**Verdict [PROPOSAL]:** keep L0 to the rows marked yes. Do not put an interacting plate history in L0. Each macroregion keeps its own closed (wrapped) tectonic domain, as now. L0 then owns only what must agree across seams: the macroregion lattice and outlines, the ocean-floor base field, the plumes, sea level, and climate bands.

## 5. How big is "finite but huge"?

Arithmetic only; no performance claims.

| Quantity | Value | Basis |
|---|---|---|
| World border | ±29,999,984 blocks | **[VERIFIED: minecraft.wiki/w/World_boundary]** |
| Width | 59,999,968 blocks = 2,999,998 km at 50 m/block | arithmetic |
| Area | about 9.0 × 10¹² km², about 17,600 Earth surfaces | arithmetic; Earth's surface 5.1 × 10⁸ km² **[UNVERIFIED: from memory]** |
| Macroregions at 196,608 blocks (9,830 km) pitch | 305 per side, about 93,000 | arithmetic |
| Macroregions at 393,216 blocks pitch | 152 per side, about 23,100 | arithmetic |
| Time to cross one 196,608-block macroregion by boat | about 6.8 hours | **[ASSUMPTION: 8 blocks/s, from memory]** |
| Measured cost of one 196,608-block world today | creation 265–299 s, peak 5.9–6.5 GB RSS, 664 MiB broad files plus about 1.4 GiB region files (Apple M2 Max, regions on 4 workers) | **[REPO: 02.2-SURVEY "Time, memory and disk per width"]** |

Consequences:

- **A lazily evaluated L0 costs nothing to "generate globally"**, because it is never materialised: each query hashes a fixed neighbourhood. Even if someone did materialise one record per macroregion, 93,000 records is small.
- **A global coarse *simulation* is a different matter** and is not needed. I give no estimate for it.
- **A session reaches a handful of macroregions at most.** The design problem is latency at the seam (several minutes of creation, measured above), not the size of the world.

## 6. Recommended architecture [PROPOSAL]

The simplest design that satisfies "sail between continents with different histories, no visible region edge":

1. **L0, pure functions of (world seed, coordinates):** a jittered lattice of macroregion seeds; each macroregion's outline as its cell in a domain-warped nearest-seed partition; a per-macroregion sub-seed and prior parameters (so histories differ); an abyssal ocean-floor field; plumes with tracks; sea-level datum; climate bands.
2. **L1, macroregion = today's finite world.** Its own wrapped tectonic history, cut, broad pass. Change from today: the taper follows the L0 outline instead of a square, and tapers *to the L0 ocean-floor field* instead of to a constant. At the outline both sides equal the L0 field exactly, so the seam value never depends on either macroregion.
3. **Ownership rule:** a column belongs to the macroregion whose outline contains it. Fixed neighbourhood lookup; no neighbour is ever generated to answer it.
4. **Gap content:** L0 islands (hotspot chains, isolated seamounts that break the surface) generated as small closed landmasses through the legacy independent-continent path. They may straddle an outline because they depend only on L0.
5. **L2/L3 inside a macroregion:** as today, lazily refined under the broad parent, with corner → edge → interior ordering and fixed padding for anything contextual. When erosion lands, the broad level owns the drainage graph and crossing fluxes.
6. **Not in scope:** land or plates crossing a macroregion outline; a global plate history; exact sediment or current exchange across outlines.

Why this and not option 3: it needs one new piece of machinery (outline and taper target) on top of a pipeline that exists and is measured; every seam value is a hash, so order independence is by construction; and the player-visible promise is met. Option 3 would add a level whose only benefit is continents wider than about 9,800 km.

### Tests that would falsify the recommendation

- Two adjacent macroregions built in both orders, cold and warm cache, in parallel: bytes on the shared outline band identical. (DESIGN §9 already lists this fixture.)
- A map of a 3×3 block of macroregions shown to a reviewer who does not know the lattice pitch: can they find the seams? This is the "no visible region edge" test and it is the one most likely to fail.
- Share of continental crust drowned by an irregular taper, against the square taper's measured 3.0–3.7 % at 1.25× **[REPO]**.

## 7. Open questions

1. **Seam latency.** Creation takes minutes today. What prefetch distance, and what does the player see if they outrun it (elytra)?
2. **Gap width distribution.** Wide enough to hide the taper, narrow enough to sail. Needs a playtest number, not a literature answer.
3. **Does an irregular outline drown more land than a square crop?** Measurable now with the existing cut tooling.
4. **Climate across seams.** If latitude is a function of world z, do macroregions at the same z look alike? Should the band pattern repeat, drift, or be hashed per macroregion?
5. **World pin semantics** for a world that is never complete: one pin per macroregion, plus one for L0?
6. **`/locate` and maps** across macroregions that have not been created. (The Terrain Diffusion paper lists long-range biome search as unsupported for the same reason **[VERIFIED]**.)
7. **Disk budget.** About 2 GiB per fully built macroregion today **[REPO]**; what is the retention policy?
8. **Is any VISION feature impossible without land-crossing seams?** I found none, but the owner should confirm that a supercontinent wider than one macroregion is not wanted.

## Annotated bibliography

**Primary, read this session**

- Johansen, R. S. *LayerProcGen* (framework and documentation). https://github.com/runevision/LayerProcGen and https://runevision.github.io/LayerProcGen/ — **[VERIFIED: repo cloned; README, ContextualGeneration.md, EffectDistance.md, LayerDependencies.md, PlanningAtScale.md, InternalLayerLevels.md read]**. Defines determinism and integrity as the two traits of contextual generation; padding ≥ effect distance; recursive provider generation; "owned within bounds". MPL-2.0.
- Goslin, A. (2026). *InfiniteDiffusion: Bridging Learned Fidelity and Procedural Utility for Open-World Terrain Generation.* SIGGRAPH Conference Papers '26. DOI 10.1145/3799902.3811080; arXiv 2512.08309. — **[VERIFIED: DOI resolves to this record via Crossref; arXiv abstract page and HTML v4 (first 100k characters) read]**.
- Davis, M. K. III (2026). *Plate-Local River Generation: Deterministic, Terrain-Aware, Downhill-Flowing Rivers for Infinite Procedural Worlds.* arXiv 2610.00301. — **[VERIFIED: arxiv.org/abs/2610.00301 and /html/2610.00301v1 read]**. Preprint.
- Boris the Brave (2021). *Infinite Modifying in Blocks.* https://www.boristhebrave.com/2021/11/08/infinite-modifying-in-blocks/ — **[VERIFIED: read]**.
- Barnes, R. (2017). *Parallel non-divergent flow accumulation for trillion cell digital elevation models on desktops or clusters.* Environmental Modelling & Software 92. DOI 10.1016/j.envsoft.2017.02.022; arXiv 1608.04431. — **[VERIFIED: arXiv abstract read; DOI via Crossref]**. Tile/perimeter mechanism from memory.
- Minecraft Wiki, *Structure set*, *World boundary*. https://minecraft.wiki/w/Structure_set , https://minecraft.wiki/w/World_boundary — **[VERIFIED: raw wikitext read]**.

**Metadata verified, content from memory**

- Cordonnier, G., Bovy, B., Braun, J. (2019). *A versatile, linear complexity algorithm for flow routing in topographies with depressions.* Earth Surface Dynamics 7(2). DOI 10.5194/esurf-7-549-2019. **[METADATA VERIFIED]**
- Braun, J., Willett, S. D. (2013). *A very efficient O(n), implicit and parallel method to solve the stream power equation…* Geomorphology. DOI 10.1016/j.geomorph.2012.10.008. **[METADATA VERIFIED]**
- Génevaux, J.-D. et al. (2013). *Terrain generation using procedural models based on hydrology.* ACM TOG 32(4). DOI 10.1145/2461912.2461996. **[METADATA VERIFIED]** + **[REPO]**
- Gaillard, M. et al. (2019). *Dendry.* I3D '19. DOI 10.1145/3306131.3317020. **[METADATA VERIFIED]** + **[REPO]**. DESIGN's DOI is correct.
- Argudo, O. et al. (2019). *Orometry-based terrain analysis and synthesis.* ACM TOG 38(6). DOI 10.1145/3355089.3356535. **[METADATA VERIFIED]**
- Cortial, Y. et al. (2019). *Procedural Tectonic Planets.* CGF 38(2). DOI 10.1111/cgf.13614. **[METADATA VERIFIED]**
- Cordonnier, G. et al. (2016). *Large Scale Terrain Generation from Tectonic Uplift and Fluvial Erosion.* CGF. DOI 10.1111/cgf.12820. **[METADATA VERIFIED]**
- Merrell, P., Manocha, D. (2011). *Model Synthesis: A General Procedural Modeling Algorithm.* IEEE TVCG. DOI 10.1109/tvcg.2010.112. **[METADATA VERIFIED]**
- Barnes, R., Callaghan, K., Wickert, A. (2021). *Computing water flow through complex landscapes – Part 3: Fill–Spill–Merge.* Earth Surface Dynamics 9. DOI 10.5194/esurf-9-105-2021. **[METADATA VERIFIED]**
- Barnes, R. (2016). *Parallel Priority-Flood depression filling for trillion cell digital elevation models…* Computers & Geosciences. DOI 10.1016/j.cageo.2016.07.001. **[METADATA VERIFIED]**
- Worley, S. (1996). *A cellular texture basis function.* SIGGRAPH '96. DOI 10.1145/237170.237267. **[METADATA VERIFIED]**
- Perlin, K. (1985). *An image synthesizer.* DOI 10.1145/325165.325247. **[METADATA VERIFIED]**

**Unverified**

- Rodríguez-Iturbe and Rinaldo, *Fractal River Basins* (area exceedance exponent). **[UNVERIFIED: from memory]**
- GDC 2017 talks: McKendrick, *Continuous World Generation in No Man's Sky* (gdcvault.com/play/1024265); Murray, *Building Worlds Using Math(s)* (gdcvault.com/play/1024514). Existence **[VERIFIED via search listing]**; content **[UNVERIFIED]**.
- Dwarf Fortress world generation; Outerra; Elite Dangerous "Stellar Forge"; Star Citizen planet tech; one-way nesting and sponge zones in regional climate models; boundary practice in regional geodynamic models. **[UNVERIFIED: from memory]**. No claim in this note rests on them.

**Repo sources**

- `.planning/phases/02.2-finite-world/02.2-SURVEY.md` (crop window, border band, taper, time/memory/disk table).
- `tethys-engine/src/world/mod.rs` header (world creation, background region builder).
- `docs/research/2026-11-18-undiscovered-worlds-assessment.md` (edge-hashed crossing points).
- `docs/research/2026-11-28-sub-cell-relief-findings.md` (Génevaux, Dendry read in source).
