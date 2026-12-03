# Findings: the uplift budget (what the tectonics must hand to erosion before Phase 3)

**Question:** how much uplift, of what kinds and with what rock strength, does the tectonic stage need to supply so that Phase 3 erosion can carve good-looking terrain? And how can it be judged before Phase 3 exists?
**Date:** 2026-12-02. **Status:** first pass, ready for discuss-phase. Follows the 02.5 no-go and the kinematic replan (`.planning/KINEMATIC-REPLAN.md`).

> **Copy.** This is a repo copy, taken 2026-12-02, of the project doc `research/2026-12-02-uplift-budget-findings.md` (dated 2026-12-02), which lives outside this repo. The project doc is the original: if they differ, it wins. Folded into `.planning/KINEMATIC-REPLAN.md` section 7.

**Evidence tags:**
- **(M)** *measured on Tethys worlds*, taken from earlier project docs and reports.
- **(S)** *fetched and read through a page reader* this session. Re-check each figure in the PDF before it becomes a constant.
- **(D)** *from abstracts or search summaries* only.
- **(E)** *my estimate or judgement*.

Nothing was built. This doc covers the gaps left by `2026-11-28-intraplate-uplift-findings.md` (uplift away from boundaries), `2026-11-28-mantle-swell-and-hotspot-targets.md` (swells) and the repo's `.planning/research/phase-3-erosion-sources.md` (erosion methods and field references). It does not repeat them.

## Short answer

- **Uplift rate and rock strength are one quantity, not two.** In the stream power model, river relief scales as (uplift rate / erodibility)^(1/n). Tuning uplift without rock strength is tuning half a ratio.
- **Tethys' uplift is about two orders of magnitude too low in belts and zero in interiors.** Measured rates are 10-16 m/Myr; 34-53 % of land has rate 0 (M). The fastest real belts exhume at 1,000-10,000 m/Myr; quiet continental surfaces lose 5-50 m/Myr.
- **More uplift does not make taller peaks past a point.** Local relief in active ranges saturates near 1,000-1,500 m over a 10 km window. Past that, extra uplift only makes erosion faster. Height above that comes from a high, wide body (thick crust), which is the "walls, not spikes" rule in physical form.
- **Old ranges need help to survive.** Plain stream-power erosion flattens a dead belt in 1-10 Myr. Rebound, sediment cover and erosion thresholds stretch that to the hundreds of Myr seen in Appalachian-type ranges.
- **Rift shoulders are an unused source of walls.** Young rift flanks stand 2-3 km high with a steep face toward the rift and a gentle back slope. Rift land is 18-26 % of Tethys land and flat today (M).
- **A coarse erosion preview is practical and should come before the belt work.** Published fast solvers process a 2048 x 2048 grid in tens of seconds. The implicit solver the Phase 3 sources already recommend is the better fit, because it allows uplift that changes over time.

## 1. How uplift and rock strength set relief

**Stream power law:** erosion rate E = K A^m S^n, with drainage area A and channel slope S.

| Result | Value | Tag |
|---|---|---|
| Steady-state river relief | proportional to (U/K)^(1/n), weakly dependent on basin length | S (Whipple and Tucker 1999) |
| Share of total relief carried by river channels | 79-89 % in the two field cases (King Range, Taiwan Central Range); hillslopes carry the rest | S |
| Effect of n | n = 1: relief linear in U, response time independent of U. n > 1: relief only weakly dependent on U. n < 1: relief strongly dependent on U | S |
| Global estimate of n | median 2.43 +/- 0.15 over 33 well-constrained regions; concavity m/n about 0.51 | S (Harel et al. 2016) |
| Response time | scales as K^(-1/n) U^(1/n - 1), weakly on system size | S (Whipple and Tucker 1999) |

**What this means (E):**
- Doubling uplift doubles relief at n = 1, but raises it only about 1.4 times at n = 2. If Tethys uses n near the global estimate, uplift contrasts between settings must be large to be visible.
- n = 1 is the simple choice: linear, fast solvers exist, and the fastest analytical method requires it. n is a design knob for Phase 3, not a fact to copy.
- Because only the ratio U/K matters at steady state, Tethys can keep convenient units. What must be preserved is the **contrast** between settings and the **time** erosion is given to act.

## 2. The ceiling on local relief

Montgomery and Brandon (2002), global analysis on a 1 km grid, local relief measured over a 10 km circle (S):

- Low-relief, inactive land: erosion rate rises linearly with relief, about 0.2 mm/yr per km of local relief, over a background of about 0.01 mm/yr (10 m/Myr).
- Active ranges: mean local relief clusters at 1,000-1,500 m (1,000-2,000 m for active belts generally) however fast they erode. Their fit puts the limiting relief at 1,500 m.
- Only about 2 % of land has local relief of 1,500 m or more, and about 5 % has 1,000 m or more.
- Mechanism: slopes reach a threshold angle, and faster uplift is met by more frequent landslides, not steeper slopes.

**What this means (E):**
- A belt's uplift rate should saturate into "threshold" terrain: once local relief reaches the cap, the surplus goes into erosion rate, not height.
- Summit height = body height + capped local relief. A 5 km summit needs a 3-4 km body under it. Today's belts have median bodies at y 130-800 under tops at y 1,160-1,625 (M), which is the reverse: low body, tall spike.
- The cap needs translating to the game's vertical scale. That is a Phase 2 vertical-mapping decision, not a tectonics one.

## 3. Uplift and erosion rates by setting

1 mm/yr = 1,000 m/Myr.

| Setting | Rate | Tag |
|---|---|---|
| Fastest active collision belts (Himalaya, Southern Alps) | exhumation about 5-10 mm/yr; surface uplift about 7 mm/yr measured in Nepal and the Southern Alps | D |
| Taiwan | 2-8 mm/yr in the Central Range, about 5 mm/yr for the belt; 3-6 mm/yr on all timescales | D |
| Upper and mid-crustal exhumation generally | commonly 1-10 mm/yr | D |
| Restraining bends on strike-slip faults (San Andreas, Denali) | 1-5 mm/yr | D |
| River basins worldwide (10Be, n = 1,599 samples) | median 54 m/Myr | D (Portenga and Bierman 2011) |
| Bare rock outcrops worldwide | median 5.4 m/Myr, mean 12 m/Myr | D |
| Low-relief inactive land | about 10 m/Myr background, plus 200 m/Myr per km of local relief | S |
| Swells and domes | 50-150 m/Myr | existing project doc |
| **Tethys today** | **10-16 m/Myr where present; 0 on 34-53 % of land** | M |

Three orogen types worth keeping as target looks (D, Wolf et al.): narrow active belts with high uplift and erosion (Taiwan, Southern Alps); wide belts with plateaus and low erosion (Himalaya-Tibet, Andes); inactive belts decaying slowly over tens to hundreds of Myr (Urals, Appalachians).

**Suggested rate classes for discussion (E).** Three decades, softened by the 1/n exponent:

| Class | Earth-like rate | Where |
|---|---|---|
| Background | 5-30 m/Myr | cratons, platforms, old rifted margins. Never zero on land above sea level |
| Moderate | 50-300 m/Myr | relict belts with rebound, swells, reactivated belts, rift shoulders late in life |
| Active | 1,000-5,000 m/Myr | belts with present convergence, restraining bends, young rift shoulders |

## 4. Rock strength

Stock and Montgomery (1999), stream power K with m = 0.4 (D, abstract):

| Rock | K (m^0.2 per yr) |
|---|---|
| Granite and metamorphic | 10^-7 to 10^-6 |
| Volcaniclastic | 10^-5 to 10^-4 |
| Mudstone | 10^-4 to 10^-2 |

- That is five orders of magnitude between hardest and softest.
- Harel et al. (2016): igneous regions show low K and high n; sedimentary regions show high K and high erosion rates (S).
- K lumps climate, sediment and channel shape in with rock, and field estimates disagree by orders of magnitude (D). Treat published K as a ranking, not as constants.
- Rock near faults is weaker and erodes faster (D, Kuhasubpasin et al.), which is why valleys follow fault zones and sutures.

**Tethys already has the hook (S, project docs):** `uplift.rs` outputs an uplift rate in m/Myr, a dimensionless erodibility multiplier and a fabric direction. Cells with no orogeny code get rate 0, plain rock and no fabric, and on the world path the uplift rate is computed and discarded.

**What this means (E):**
- The work is an audit and a widening of the existing erodibility layer, not a new system.
- A 100,000-fold range is not needed. Relief goes as K^(-1/n), so multipliers spanning roughly 1 to 30 give strong, visible contrast at n = 1.
- A first mapping by setting: craton and collision cores hard; arcs mixed; folded sedimentary belts alternating hard and soft along the fold grain; basin fill, rift fill and young sediment soft; fault zones and sutures weakened.
- Layered strata (hard caps over soft beds, for mesas and cliff bands) stay with Phase 3 and Phase 5, as the Phase 3 sources already plan.

## 5. Rebound

- When erosion removes a thickness T of crust, isostasy returns about five sixths of it: the surface drops by only about T/6 (S, Molnar and England 1990, density ratio).
- Cutting deep valleys into a gentle highland can lower the mean surface to 0.83 of its height while lifting the remaining peaks toward 1.8-2 times it (S).
- Caution: in active ranges with slopes already at threshold, the extra peak height from rebound is small (D, Whipple, Kirby and Brocklehurst 1999).

**What this means (E):** rebound belongs inside the erosion loop, as rock uplift equal to about 0.8 of the eroded load, spread sideways by flexure. Its main visible effects are longer-lived old ranges and higher residual peaks in dissected plateaus.

## 6. How long dead belts last

Baldwin, Whipple and Tucker (2003) (D, abstract):

| Model | Decay time |
|---|---|
| Plain detachment-limited stream power | 1-10 Myr |
| + Airy rebound of a thick root | up to 6 times longer |
| + sediment cover as the range declines | 2-3 times longer |
| + an erosion threshold with variable floods | about 20 times longer |

**What this means (E):** a 150 Myr history will hold belts that stopped converging 50-100 Myr ago. Under plain stream power they would be gone. To keep Appalachian-type and Ozark-type ranges, relict belts need a continuing low uplift rate (the rebound of their root) and resistant rock bands. This is the "residual uplift floor" the Phase 3 sources already mention, and it should be recorded per belt with its age.

## 7. Rift shoulders

- Cause: when extension unloads the lithosphere, the flanks rebound flexurally (D, Weissel and Karner 1989).
- Shape: asymmetric, with a steep slope facing the rift and a gentle slope away from it; flank summits 2-3 km high at young rifts (Gulf of Suez, northern Red Sea, Transantarctic Mountains, East African Rift) (D).
- Old margins: erosion of the coastal side keeps a flexural upwarp alive, about 600 m at the western margin of southern Africa, more than 100 Myr after breakup (D, Gilchrist and Summerfield 1990).
- Stiff plates make broad flanks: elastic thickness about 100 +/- 20 km under southern Africa (D).

**What this means (E):** every rift and rifted margin should carry a shoulder uplift with that asymmetric profile, strong while the rift is young and persisting at a few hundred metres on old margins. Combined with rift inversion from the intraplate findings, this gives the flat rift-coded land two distinct fates.

## 8. Judging uplift before Phase 3: a coarse erosion preview

| Method | Fit | Tag |
|---|---|---|
| **Implicit O(n) stream power** (Braun and Willett 2013) | Stable at large time steps; uplift and K can vary in space and time; n other than 1 possible. Already the recommended Phase 3 starting point | project Phase 3 sources |
| **Analytical stream power** (Tzathas et al. 2024) | Jumps straight to time t. Needs n = 1 (they use m = 0.4) and one uplift map constant in time. Depressions are breached. 512 / 1024 / 2048 grids in 1.79 / 8.18 / 33.65 s (multigrid variant, Xeon E5-2650 v4, Python with numba), 31-142 times faster than their iterative baseline. Stated limits: results are not continuous in t, no sediment, no n other than 1 | S |
| **Interactive uplift authoring** (Schott et al. 2023) | Works in the "uplift domain" with a fast approximation of drainage area; MIT code. Paper body not read (the preprint host blocked the fetch) | D |

**Recommendation (E):** build the preview as a coarse run of the implicit solver, not the analytical one.
- It is a down payment on Phase 3, not throwaway code.
- It accepts uplift that switches on and off over time, which the analytical method cannot, and timing is one of the main look levers (section 9).
- Grid: the 800 m broad pass over a 4,915 km world is about 38 million cells, too heavy for a quick look. A 3.2 km preview grid is about 2.4 million cells, the size class the published timings cover.
- It must stay deterministic (fixed receiver tie-breaks, `libm`) like everything else in the engine.
- The preview only has to rank uplift maps correctly. Lakes, sediment and channel width stay with Phase 3.

## 9. Timing

- A range that is still rising shows steep fronts, gorges and knickpoints; one that stopped long ago shows rounded ridges picked out by rock contrast (E, from sections 1 and 6).
- A plateau lifted late and quickly gets canyons cut back from its edges before its surface is consumed. The Phase 3 sources already list the Glen Canyon work as the field reference.
- Response time scales as K^(-1/n) U^(1/n - 1) (S), so soft rock adjusts fast and hard rock holds transient forms longest.

**What this means (E):** uplift should reach erosion as a small history, not a single map: for each area a rate with a start and an end, or three to five epochs taken from the tectonic history. The engine already carries deformation age.

## 10. Where this goes in the replan

Phase names follow `.planning/KINEMATIC-REPLAN.md`. All of it lands before Phase 3.

| Item | Phase | Note |
|---|---|---|
| Plates that keep moving | 02.6 (in progress) | Convergence is the source of belt uplift |
| Uplift rate kept on the world path and reported (share of land at zero, distribution by setting) | 02.7, first plan | Small; needed to measure anything else |
| Coarse erosion preview | 02.7, second plan | Every later flyover shows eroded terrain |
| Erodibility audit and classes by setting | 02.7, third plan | Needed with the preview, since relief depends on U/K |
| Thickening to height (isostasy), belt bodies, relief cap | 02.7 | The thin-sheet belts work |
| Rift shoulders | 02.7 or 02.8 | Cheap profile rule on existing rift geometry |
| Background rate on all land, rift inversion, reactivated belts, domes with life cycles | 02.8 | From the intraplate findings |
| Relict-belt residual uplift and age | 02.8 | Keeps Appalachian-type ranges |
| Along-belt variation, fold grain, foothills, passes | 02.8 | Already planned there |
| Uplift as a short history (epochs) | 02.8 or 02.9 | Pairs with strength that has memory |
| Rebound inside the erosion loop, lakes, sediment, strata | Phase 3 | Full erosion |

## 11. Open questions for discuss-phase

1. Does the preview go in as the opening of 02.7, or as its own short phase between 02.6 and 02.7?
2. n = 1 for the preview and Phase 3, or a nonlinear exponent? It changes how strong uplift contrasts must be.
3. Rate classes: adopt the three decades in section 3 as starting values, and in what units does the engine store them?
4. How wide a multiplier range for erodibility, and does fault-zone weakening go in now?
5. Where does the relief cap live: in the tectonic uplift rule, or left to the erosion model's threshold slopes?
6. One uplift map or epochs? Epochs rule out the analytical solver.
7. Preview grid size and time budget per world.
8. Still unread: the Schott 2023 paper body; Braun and Willett's own timings; a source for arc and plateau-interior uplift rates.

## Sources

- Whipple and Tucker (1999). *Dynamics of the stream-power river incision model.* JGR 104(B8). https://planetarygeoscience.uchicago.edu/doc/Whipple_and_Tucker_1999.pdf
- Harel, Mudd, Attal (2016). *Global analysis of the stream power law parameters based on worldwide 10Be denudation rates.* Geomorphology 268. https://core.ac.uk/download/158138808.pdf
- Montgomery and Brandon (2002). *Topographic controls on erosion rates in tectonically active mountain ranges.* EPSL. https://repository.geologyscience.ru/bitstream/handle/123456789/28097/Mont_02.pdf
- Stock and Montgomery (1999). *Geologic constraints on bedrock river incision using the stream power law.* JGR 104. Abstract: https://earthref.org/ERR/42355
- Portenga and Bierman (2011). *Understanding Earth's eroding surface with 10Be.* GSA Today 21(8). https://www.geosociety.org/gsatoday/archive/21/8/article/i1052-5173-21-8-4.htm
- Exhumation rate summaries: Springer chapter on modern exhumation and surface uplift rates, https://rd.springer.com/chapter/10.1007/978-94-015-9050-1_6 ; Taiwan denudation, Derrieux et al. (2014), https://idv.sinica.edu.tw/jclee/Derrieux_JAES%202014_denudation%20cosmogenic%2010Be_reduced.pdf ; Dadson et al. (2003), doi:10.1038/nature02150
- Wolf et al., orogen types (preprint). https://gfzpublic.gfz-potsdam.de/pubman/item/item_5011946_3/component/file_5012394/5011946.pdf
- Kuhasubpasin, Moon, Lithgow-Bertelloni. *Role of tectonic rock damage in erosional processes: a global analysis.* https://escholarship.org/content/qt690226kz/qt690226kz.pdf
- Molnar and England (1990). *Late Cenozoic uplift of mountain ranges and global climate change: chicken or egg?* Nature 346. https://www.tectonics.caltech.edu/meetings/journal_club/session2/Molnar_and_England1990Nature.pdf
- Whipple, Kirby, Brocklehurst (1999). *Geomorphic limits to climate-induced increases in topographic relief.* Nature 401. https://www.nature.com/articles/43375
- Baldwin, Whipple, Tucker (2003). *Implications of the shear stress river incision model for the timescale of postorogenic decay of topography.* JGR 108(B3). Abstract: https://umimpact.umt.edu/en/publications/implications-of-the-shear-stress-river-incision-model-for-the-tim/
- Weissel and Karner (1989). *Flexural uplift of rift flanks due to mechanical unloading of the lithosphere during extension.* JGR 94(B10). https://topex.ucsd.edu/pub/class/geodynamics/HW7_papers/H_rift_wessel_karner.pdf
- Gilchrist and Summerfield (1990). Marginal upwarps from differential denudation. Nature 346. https://www.nature.com/articles/346739a0
- ten Brink and Stern (1992). *Rift flank uplifts and hinterland basins.* https://pubs.usgs.gov/publication/70195035 ; rift flank shape and heights, https://research.vu.nl/ws/files/74118206/6794
- Tzathas, Gailleton, Steer, Cordonnier (2024). *Physically-based analytical erosion for fast terrain generation.* CGF 43(2). https://diglib7.eg.org/bitstream/handle/10.1111/cgf15033/v43i2_31_15033.pdf
- Schott, Paris, Fournier, Guérin, Galin (2023). *Large-scale terrain authoring through interactive erosion simulation.* ACM TOG 42(5). doi:10.1145/3592787 ; code https://github.com/H-Schott/StreamPowerErosion
- Project docs: `research/2026-11-28-intraplate-uplift-findings.md`, `research/2026-11-28-sub-cell-relief-findings.md`, `research/2026-11-28-physical-engine-decisions.md`; repo `.planning/research/phase-3-erosion-sources.md`, `.planning/KINEMATIC-REPLAN.md`.
