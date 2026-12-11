# Artistic geographical compression and scale

**Phase 0 literature note. Date: 2026-12-10. Research only; nothing was built or run.**
Scope: VISION §5 ("Scale is a creative instrument") and DESIGN §7.1 ("Topology-aware transformation"). Central question: warp a finished simulation, or simulate directly in playable units?

## Status labels used in this note

| Label | Meaning |
|---|---|
| **[VERIFIED: read at URL]** | Fetched this session; facts read from the page through a summarising tool. |
| **[METADATA VERIFIED]** | DOI, title, authors, venue confirmed via Crossref this session; content from memory. |
| **[REPO]** | From this project's own docs or measurements. |
| **[UNVERIFIED: from memory]** | Not checked this session. |
| **[DERIVATION]** | Worked out here from the stated equation; check before relying on it. |
| **[PROPOSAL]** / **[ASSUMPTION]** | My recommendation / something I assumed. |

## Executive summary

1. **Verdict: simulate in playable units. Do not put a coordinate warp on the critical path.** **[PROPOSAL]**
2. **Why, part one (physics).** The stream-power model has no intrinsic length. Uniform horizontal compression and uniform vertical exaggeration are exact symmetries of it once the constants are rescaled; for the common exponent ratio m/n = 0.5, horizontal compression needs *no* change to K at all (§3) **[DERIVATION]**. So "simulate in real metres, then rescale uniformly" and "simulate in blocks" are the same computation. What does not rescale is everything with its own absolute scale: critical hillslope angle, hillslope diffusion, flexural wavelength, grid cell size.
3. **Why, part two (geometry).** A non-uniform warp cannot have both a freely chosen compression field and preserved angles; that is a property of plane maps, not of any algorithm (§4). The warps that keep drainage valid (smooth, near-conformal, with a monotone vertical remap) are the ones that can do the least compressing. Seam-carving-style removal is not a homeomorphism and cuts rivers.
4. **Why, part three (the problem is different).** Every retargeting source found (cartograms, panorama maps, *The Crew 2*, *Fallout: New Vegas*) starts from a real place that must stay recognisable. Tethys has no source map to honour. It can change what gets simulated instead: province size priors, uplift, erodibility.
5. **Where art direction belongs instead [PROPOSAL]:** (a) the unit declaration (metres per block, horizontal and vertical); (b) priors on the L0/L1 scaffold (how wide plains and oceans are); (c) process constants expressed in block units (critical slope, valley spacing); (d) a monotone vertical transfer curve; (e) width envelopes for channels, passes and shores at the interpretation layer.
6. **VISION's calibration targets are not mutually consistent if read literally.** A valley 200–800 blocks wide cannot hold 400–1,500 blocks of relief without wall-like sides (§6). They are consistent if "valley width" means the floor and "relief" means range-scale relief built up over 1,000–4,000 blocks of horizontal distance.
7. **Height limits verified.** Java dimension types allow `min_y` from −2032, `height` up to 4064, top block at y = 2031 **[VERIFIED]**. 1,500 blocks of relief fits the format; it does not fit today's y 1024.

## 1. What "scale" is made of

VISION §5 separates four decisions. They map onto different mechanisms, and only one of them is a geometric transform.

| VISION decision | What it really is | Mechanism |
|---|---|---|
| Horizontal extent | A unit: metres per block | Parameter. Today 50 m/block **[REPO: README]** |
| Vertical relief | A unit (metres per block up) plus a transfer curve | Parameter plus monotone remap. The viewer's section default is 7 m/block **[REPO: README]** |
| Feature width | Minimum and maximum widths in blocks for things the player uses | Envelope applied when geometry is written, not a warp |
| Perceptual scale | Sightlines, silhouettes, travel time | Design metrics measured on output (§5.3) |

At 50 m and 7 m per block the vertical exaggeration is about 7×. That number drives most of what follows. **[ASSUMPTION: 7 m/block is the in-game vertical scale as well as the viewer default; I did not confirm it in code.]**

## 2. Literature and practice

### 2.1 Cartography

- **Cartograms.** Gastner and Newman (2004) make density-equalising maps by letting a density field diffuse; the result prescribes local area and pays in shape distortion **[METADATA VERIFIED: DOI 10.1073/pnas.0400280101; method from memory]**. A faster flow-based variant followed in 2018 **[METADATA VERIFIED: DOI 10.1073/pnas.1712674115]**. Relevance: this is the tool for "make the interesting places bigger", and its known cost is shear, which for terrain means slopes and valley directions change.
- **Generalisation.** Leonowicz, Jenny and Hurni's *Terrain Sculptor* generalises a DEM for small-scale relief shading by treating lowlands and mountains differently: smoothing one, accentuating ridges and valleys in the other **[METADATA VERIFIED: DOI 10.14714/cp67.114; method from memory]**. Relevance: precedent for *different treatment by landform class*, done in the vertical only.
- **Panorama maps.** Jenny, Jenny, Cartwright and Hurni (2011) describe interactive local terrain deformation modelled on hand-painted panoramas, where painters such as Berann rotate, enlarge and move mountains so that important features stay visible **[METADATA VERIFIED: DOI 10.1179/1743277411y.0000000002; content from memory]**. Jenny and Patterson's plan oblique relief is a related view-dependent device **[METADATA VERIFIED: DOI 10.14714/cp57.279]**. Relevance: these are *view-dependent* deformations for one picture. They never have to carry water afterwards.
- **Vertical exaggeration** is routine in relief depiction, larger at smaller map scales **[UNVERIFIED: from memory]**.

### 2.2 Content-aware resizing

Seam carving (Avidan and Shamir 2007) removes connected low-energy paths of pixels **[METADATA VERIFIED: DOI 10.1145/1275808.1276390]**. One search this session for seam carving or "retargeting" applied to heightfields found no paper; the nearest hits were example-based synthesis (Zhou et al. 2007), which places patches along ridge and valley curves with graph cuts **[METADATA VERIFIED: DOI 10.1109/tvcg.2007.1027]**. I report "terrain retargeting" as **not found**, which is weaker than "does not exist". From first principles, removing a seam deletes a strip of every catchment it crosses and joins two cells that were never neighbours, so rivers crossing the seam at a shallow angle are broken **[DERIVATION]**.

### 2.3 Games

| Game | What the source says | Status |
|---|---|---|
| *The Crew 2* | The USA is "not a 1:1 copy"; scale of states and landmarks was changed; the Grand Canyon is "scaled down ten times" and only its most iconic section is built; the world is roughly 120 km by 75 km; landmarks were chosen by cultural association, geographic importance, visual appeal and gameplay potential | **[VERIFIED: gamedeveloper.com Q&A with Ivory Tower, 2018-10-16]** |
| *Fallout: New Vegas* | Satellite data for the Las Vegas area was imported and scaled down; scaling made some features too small, and the Colorado River and Lake Mead were enlarged by hand so they were not "just this puddle"; the scaled river became jumpable | **[VERIFIED: gamedeveloper.com summary of a PCGamesN interview, 2017-10-05]** |
| *Breath of the Wild* | The "triangle rule": triangular landforms give a go-over-or-around choice and hide what is behind them; three sizes (landmarks, view blockers, tempo setters); structures of varying visibility pull the player ("gravity"); distant structures are revealed gradually | **[VERIFIED: gist of Matt Walker's translation of the CEDEC 2017 talk]**. The gist gives no distances or scale ratios |
| *Ghost of Tsushima* | Fan measurements put the playable island at roughly 29–49 km² and a fan wiki says 1:25; Sucker Punch said a mountain-packed island would cause traversal problems | **[VERIFIED: search summary only; fan figures, not official]** |
| *Horizon*, *RDR2*, *Skyrim*, *Just Cause* | No primary source on scale compression found this session | **Not found.** No claim made |

Three lessons carry over. **Width does not survive scaling**: the *New Vegas* river is the exact failure VISION §5 item 3 anticipates. **Compression is selective**: landmarks keep size, the space between them goes. **Relief shapes are a design language** (triangles that hide and reveal), which is a statement about silhouettes and sightlines, not about metres.

### 2.4 Minecraft terrain practice

- **Tectonic**: an `increased_height` option raises the build and generation height to 640; changelogs mention mountains "over 500 blocks tall" with it; settings include a vertical terrain scale and a horizontal mountain scale where "lower values mean less steep slopes"; version 3 forms continents "thousands to tens of thousands of blocks wide" **[VERIFIED: search summary of the Modrinth pages and changelogs; not read directly]**.
- **Terra 1-to-1 / Terra++ / Build the Earth**: Earth at about one block per metre, needing Cubic Chunks to exceed the height limit **[VERIFIED: search summary]**. This is the "no compression" end of the range and is known for being untraversable by ordinary play.
- **Terrain Diffusion mod**: a world-scale setting of 1–6, where scale 1 is 30 m per block and scale 2 is 15 m per block; world height is sized by assuming the tallest point is 10,000 real metres; the author recommends scale 2 **[VERIFIED: mod README read in a local clone]**. Note what this implies: *no vertical exaggeration*, so at 30 m/block a 10 km peak is about 333 blocks. This is the closest existing product to Tethys's intent and it chose a single isotropic scale.
- **Terralith, JJThunder To The Max, scaled Earth maps (1:500 and similar)**: nothing found this session. **Not found.** No claim made.

### 2.5 Orometry

Argudo et al. (2019) analyse and synthesise terrain by peak statistics: prominence, isolation and the divide tree **[METADATA VERIFIED: DOI 10.1145/3355089.3356535; content from memory]**. Prominence (height above the highest saddle to higher ground) and isolation (distance to higher ground) are scale-free descriptions of "is this a landmark". They are the right acceptance metrics for VISION's "prominent relief" and they can be computed on output with no reference to real data.

## 3. The stream-power law has no metre in it [DERIVATION]

Take the model DESIGN §5.2 names, in area form with linear hillslope diffusion:

```
∂h/∂t = U − K A^m |∇h|^n + D ∇²h
```

Scale horizontal lengths by L, heights by H, areas by L², time by H/U:

```
∂h*/∂t* = 1 − N_E A*^m |∇*h*|^n + N_D ∇*²h*

N_E = K L^(2m−n) H^n / U        N_D = D H / (U L²)
```

Two landscapes with the same N_E, N_D, exponents, boundary conditions and grid are the same landscape in different units. (Whipple and Tucker 1999 non-dimensionalise the stream-power model this way and name an uplift–erosion number **[METADATA VERIFIED: DOI 10.1029/1999jb900120; the attribution is from memory]**.)

**Steady-state relief.** Setting N_E of order one: H ~ (U/K)^(1/n) L^(1 − 2m/n). With m/n = 0.5 the exponent of L is zero: fluvial relief is set by the steepness (U/K)^(1/n) and is almost independent of how wide the domain is. Integrating the steady channel slope S = (U/K)^(1/n) A^(−m/n) along a channel with Hack's law A = k x^p gives relief growing as L^(1 − pm/n), which is logarithmic in L for p = 2, m/n = 0.5 and a weak power (about L^0.25) for p ≈ 1.67, m/n ≈ 0.45 **[DERIVATION; Hack 1957 METADATA VERIFIED: DOI 10.3133/pp294b]**.

**What a uniform rescale does.**

| Change | To keep the same landscape, rescale | For n = 1, m = 0.5 |
|---|---|---|
| Compress horizontally by c (L → L/c), heights fixed | K → K c^(2m−n), D → D / c² | **K unchanged**; D divided by c² |
| Exaggerate vertically by v (H → vH), U → vU | K → K v^(1−n), D unchanged | **K unchanged** |

So for the default exponents, taking a steady stream-power landscape and squeezing it horizontally by any constant factor gives another exact steady solution with the *same* K and U: slopes steepen by c, areas shrink by c², and A^m S^n is unchanged. Simulate-then-uniformly-rescale and simulate-in-blocks are identical for the fluvial core.

**What does not come along:**

| Quantity with its own scale | Effect of 7× vertical exaggeration or horizontal compression |
|---|---|
| Critical hillslope gradient S_c (0.57–1.2 in the cited landscapes **[REPO: sub-cell findings, from Roering 2007 via Grieve 2016]**) | A real 0.8 gradient becomes about 4 blocks up per block along at the scales that note assumed. Real threshold hillslopes become walls. S_c has to be *set in block space* |
| Hillslope diffusion D and the valley-spacing length (D/K)^(1/(2m+1)) **[REPO: Perron 2009]** | Does not scale with the fluvial part. Valley spacing in blocks is a free design parameter that must be chosen |
| Grid cell (400 m = 8 blocks) | Channel heads sit at one cell of area; the smallest resolved valley is a few cells, i.e. a few tens of blocks, at any choice of constants |
| Flexural wavelength, orographic fetch, glacier equilibrium line, sea-level amplitude | Each needs its own statement in block units if the process is modelled |

This is the precise content of "simulate in playable units": **the fluvial physics is indifferent, and each threshold or length scale must be declared in blocks rather than inherited from Earth.** The repo already reached the hillslope half of this ("the in-game slope needs its own cap") **[REPO: sub-cell findings §3]**.

## 4. What a warp can and cannot do [DERIVATION]

Consider a horizontal map φ of the plane and a vertical remap f, with new height h′(φ(x)) = f(h(x)).

**What survives any smooth one-to-one φ and any increasing f:**

- Every path that descended still descends. Mapped river polylines stay monotone.
- Level sets map to level sets: lakes stay flat, shorelines stay shorelines if f fixes sea level.
- Confluences, outlets and basin adjacency are unchanged.

So a stored geography graph does not get "disconnected rivers" from a homeomorphic warp. That fear applies to discontinuous edits and to *re-routing on a resampled raster*, where interpolation creates pits.

**What breaks:**

- **Slope.** Local slope is multiplied by (vertical gain) / (local horizontal scale factor). Compressing where the land is already steep makes walls.
- **Width.** Every feature's width is multiplied by the local scale factor. Rivers narrow exactly where the map is squeezed. This is the *New Vegas* puddle.
- **Steepest-descent consistency.** Gradient flow lines are preserved only if φ is conformal (angle-preserving). Under shear, the stored channel is still the valley floor, but hillslope flow directions recomputed on the warped surface differ from the mapped ones.
- **Hydraulic meaning.** Drainage area changes by the local area factor, so discharge no longer matches the land that appears to feed it. This matters only if something downstream recomputes it.

**The hard limit.** For a conformal map the logarithm of the local scale factor is a harmonic function, and a harmonic function has no interior maximum or minimum. So a conformal warp cannot shrink a plain more than everything around it, which is the one thing the art direction wants. Cartograms can prescribe area anywhere, and pay with shear. There is no map with a free density field and no angular distortion; quasi-conformal maps trade one against the other within a bound. DESIGN §7.1's "orientation-preserving coordinate warp … with bounded distortion" is the right class, and this is the reason its usable compression range is modest.

**The safe sub-class,** if a warp is ever wanted: smooth, one-to-one, low shear, applied to the graph and the fields together, combined with an increasing f that fixes sea level, followed by width envelopes and a slope check. Carving and reconciliation then only repair resampling pits.

## 5. Comparison

### 5.1 Three strategies

| | Simulate then warp | Simulate in playable units | Hybrid |
|---|---|---|---|
| Source of non-uniform scale | Post-hoc coordinate map | Priors and process constants chosen in blocks | Units and priors first; optional mild near-conformal warp; envelopes last |
| Drainage validity | Preserved for homeomorphic maps on a stored graph; resampling needs repair | By construction | By construction, plus repair if the warp is on |
| Slopes | Change with the map; need a second pass to cap | Controlled directly by S_c and steepness in block units | Same as middle column |
| Feature widths | Destroyed in proportion to compression; re-imposed afterwards | Never tied to simulation metres; assigned from discharge class | Assigned |
| Mass budgets | Valid only before the warp (DESIGN §7.1 says so) | Valid in the declared units throughout | Valid before the warp |
| Extra machinery | Graph extraction, map solver, inverse lookup for geology queries, reconciliation, rejection path | None beyond parameters | The warp machinery, switchable |
| Evidence it works for hydrologically live terrain | None found | The symmetry in §3; the repo's own practice (50 m/block is already a playable unit) | — |
| Main risk | Large build for a modest achievable compression; walls and puddles | Geology constants lose their Earth calibration and must be tuned by eye and metric | Scope creep |

### 5.2 Verdict [PROPOSAL]

Use the middle column as the product path. Concretely:

1. Declare horizontal and vertical metres per block as a versioned profile.
2. Express S_c, valley spacing and channel steepness targets in block units in that profile, and derive K, D from them through §3.
3. Put "less boring distance" into the scaffold priors: narrower cratons and shelves, shorter ocean gaps, more frequent islands (VISION §4 already asks for islands "more frequent and reachable than strict Earth scaling").
4. Apply one increasing vertical transfer curve with sea level fixed, to protect coastal gradients and stretch high relief (VISION §5 item 2). It preserves descent and lake flatness by §4.
5. Apply width envelopes for channels, passes, floodplains and shores when geometry is written (VISION §5 item 3).
6. Keep DESIGN §7.1's warp as an **experiment with a gate**, not a milestone dependency: build it only if, after 1–5, a specific measured complaint remains that only moving terrain sideways can fix.

This changes DESIGN's pipeline. "Artistic scale transform → Regional refinement and hydrologic reconciliation" becomes "interpretation (transfer curve, envelopes) → refinement", and M3's exit criterion no longer depends on a "topology-aware scale transform".

### 5.3 Acceptance metrics that need no real data

- Slope histogram in blocks, by landform class; share of surface steeper than 1:1.
- Prominence and isolation of the top peaks per region (orometry).
- Viewshed from sampled summits: count of distinct landmarks visible within render distance.
- Travel distance between contrasting terrains along the easiest path.
- Channel and pass widths in blocks, measured, against the envelopes.

## 6. Are VISION's calibration targets consistent?

Targets (VISION §5): streams 2–5 blocks; tributaries 5–20; main rivers 25–150; valleys 200–800; passes 30–200; marsh complexes 100–800; deltas 500–3,000; dramatic relief 400–1,500 blocks.

**Movement facts.** A player jumps about 1.2522 blocks **[VERIFIED: minecraft.wiki/w/Player]**, so one-block steps are climbable by jumping and two-block steps are not. Walking up without jumping needs half-block steps (step height 0.6) **[UNVERIFIED: from memory]**. On a block grid, any average slope above 1:1 must contain steps of two or more. So:

| Average slope | Reads as |
|---|---|
| ≤ 1:2 (27°) | Walkable with occasional jumps |
| 1:2 to 1:1 (27°–45°) | A staircase climbed by continuous jumping |
| > 1:1 | Contains walls; needs building or detours |

**Relief against width.** Horizontal run needed to gain a given relief:

| Relief (blocks) | at 1:2 | at 0.7 (35°) | at 1:1 |
|---|---|---|---|
| 400 | 800 | 571 | 400 |
| 1,000 | 2,000 | 1,429 | 1,000 |
| 1,500 | 3,000 | 2,143 | 1,500 |

A V-shaped valley 200–800 blocks wide has sides 100–400 blocks long. At 0.7 that is 70–280 blocks of relief; at 1:1, 100–400. So "valleys 200–800" and "relief 400–1,500" overlap only at the single corner (widest valley, lowest relief, 45° sides). **Read literally as one cross-section, the two targets conflict.** They are consistent under this reading **[PROPOSAL]**: valley width means floor plus lower slopes; dramatic relief is peak-to-lowland relief of a range whose flank is 1,000–4,000 blocks long, crossed by several such valleys. A range with 1,500 blocks of relief is then at least 4,000–6,000 blocks wide, about 200–300 km at 50 m/block, which is a real orogen's width. VISION should state which relief it means.

**Widths against units.** At 50 m/block a 2–5 block stream is 100–250 simulated metres wide and a 150-block river is 7.5 km. These are gameplay envelopes with no physical reading, as VISION says. Deltas of 500–3,000 blocks are 25–150 km, which *is* physically sized. A 150-block river in a 200-block valley leaves 25 blocks of floor per bank; the upper river bound and lower valley bound should not be combined.

**Vertical exaggeration against hillslopes.** At about 7×, a real 30° hillslope becomes about 76°. Regional gradients survive (a real 5 % mountain front becomes about 1:3); hillslope-scale gradients do not. This is the same conclusion as §3: range-scale geometry can stay Earth-like at 50 m/block, and everything from valley sides down must be generated to block-space rules.

**Height.** Java dimension types: `min_y` between −2032 and 2031, `height` between 16 and 4064, both multiples of 16, and `min_y + height − 1` at most 2031 **[VERIFIED: minecraft.wiki/w/Dimension_type raw wikitext]**; a Mojang report shows the server rejecting `min_y` −64 with `height` 4064 because the sum exceeds 2032 **[VERIFIED: search summary of MC-278998]**. These fields date from 1.17 and the page lists no change to them before 1.21.6, so they apply to 1.21.1. DESIGN's "Y = −512..2031" alternative is legal (height 2,544). Today's y 1024 **[REPO: README]** cannot hold 1,500 blocks of relief above sea level. The cost of a taller dimension (more sections per chunk to store, light and send; LOD mods' own limits) is unmeasured; the Terrain Diffusion mod README notes that larger world height shifts load to the CPU **[VERIFIED]**.

## 7. Open questions

1. Which relief does "400–1,500 blocks" mean: single valley, or range?
2. What is the in-game vertical metres per block? (Viewer default 7; the sub-cell note assumed 5.) This sets every slope number above.
3. Critical slope in block space: one value, or by rock class? Where are cliffs *intended*?
4. Valley spacing in blocks at the 8-block cell: the sub-cell layer's job, but the target number is an art decision.
5. Does a taller dimension stay playable with the intended LOD mod? Needs a measurement.
6. Is there any landscape complaint that survives units, priors, transfer curve and envelopes, and so justifies building the warp?
7. Changing K, D and S_c away from Earth values conflicts with nothing in DEC-A18 (real data as calibration targets), but hypsometry and Hack's-law checks against real data will then need to be made on dimensionless forms.

## Annotated bibliography

**Read this session**

- Minecraft Wiki, *Dimension type*. https://minecraft.wiki/w/Dimension_type — **[VERIFIED: raw wikitext]**. `min_y`, `height` ranges and history.
- Minecraft Wiki, *Player*. https://minecraft.wiki/w/Player — **[VERIFIED: raw wikitext]**. Jump height 1.2522 blocks (Java).
- Game Developer staff (2018). *Q&A: Inside the tools and techniques used to build The Crew 2's open world.* https://gamedeveloper.com/design/q-a-inside-the-tools-and-techniques-used-to-build-i-the-crew-2-i-s-open-world — **[VERIFIED: read]**.
- McAloon, A. (2017). *Mountains to molerathills: squeezing the Mojave Desert into Fallout: New Vegas.* https://gamedeveloper.com/design/mountains-to-molerathills-squeezing-the-mojave-desert-into-i-fallout-new-vegas-i- — **[VERIFIED: read]**. Second-hand summary of a PCGamesN interview.
- idbrii, gist of Matt Walker's translation of Nintendo's CEDEC 2017 talks. https://gist.github.com/idbrii/e39fe96279aa1670319bfa521d907399 — **[VERIFIED: read]**. A translation of a talk, not slides.
- Terrain Diffusion Fabric mod README. https://github.com/xandergos/terrain-diffusion-mc — **[VERIFIED: local clone read]**. World-scale setting, height assumption.

**Metadata verified, content from memory**

- Gastner, M. T., Newman, M. E. J. (2004). *Diffusion-based method for producing density-equalizing maps.* PNAS. DOI 10.1073/pnas.0400280101.
- Gastner, Seguy, More (2018). *Fast flow-based algorithm for creating density-equalizing map projections.* PNAS. DOI 10.1073/pnas.1712674115.
- Leonowicz, Jenny, Hurni (2010). *Terrain Sculptor: Generalizing Terrain Models for Relief Shading.* Cartographic Perspectives 67. DOI 10.14714/cp67.114.
- Jenny, Jenny, Cartwright, Hurni (2011). *Interactive Local Terrain Deformation Inspired by Hand-painted Panoramas.* The Cartographic Journal. DOI 10.1179/1743277411y.0000000002.
- Jenny, Patterson (2007). *Introducing Plan Oblique Relief.* Cartographic Perspectives 57. DOI 10.14714/cp57.279.
- Avidan, Shamir (2007). *Seam carving for content-aware image resizing.* DOI 10.1145/1275808.1276390.
- Zhou, Sun, Turk, Rehg (2007). *Terrain Synthesis from Digital Elevation Models.* IEEE TVCG. DOI 10.1109/tvcg.2007.1027.
- Argudo et al. (2019). *Orometry-based terrain analysis and synthesis.* DOI 10.1145/3355089.3356535.
- Whipple, Tucker (1999). *Dynamics of the stream-power river incision model…* JGR. DOI 10.1029/1999jb900120.
- Hack (1957). *Studies of longitudinal stream profiles in Virginia and Maryland.* USGS PP 294-B. DOI 10.3133/pp294b.
- Roering, Perron, Kirchner (2007). DOI 10.1016/j.epsl.2007.09.035. Perron, Kirchner, Dietrich (2009). DOI 10.1038/nature08174. Both **[REPO]** for content.

**Search summaries only (not read directly)**

- Tectonic (Modrinth pages and changelogs): heights, config names, continent sizes.
- Build the Earth / Terra++ / Terra 1-to-1 (Wikipedia and project pages): 1 block ≈ 1 m.
- *Ghost of Tsushima* map-size articles: fan measurements.
- Mojang bug MC-278998: `min_y + height` limit.

**Not found this session; no claim made**

- Primary sources on world-scale compression for *Horizon*, *RDR2*, *Skyrim*, *Just Cause*; design notes for Terralith and JJThunder To The Max; scaled-Earth Minecraft maps; any paper applying seam carving or retargeting to heightfields with live hydrology.

**Unverified, from memory**

- Player step height 0.6; vertical-exaggeration conventions in cartography; the harmonic-log-scale property of conformal maps is standard complex analysis and is stated without a citation.
