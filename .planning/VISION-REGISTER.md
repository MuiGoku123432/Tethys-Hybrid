# Tethys vision to roadmap register

Updated: 2026-11-26

**Beach and coast decision (2026-11-23, user):** beach and coast types are classified in Phase 4 and built at block scale in Phase 5, so they are not lost between phases. Rows marked with this decision are committed; other coast and beach rows keep their status.

**Plateau decision (2026-11-26, user; 02.2-CONTEXT.md "Plateaus"):** plateau bases are built in Phase 02.2: Colorado-type platform plateaus (plan 02.2-06) and Altiplano-type back-arc plateaus (plan 02.2-07). Canyons cut into them are an explicit Phase 3 goal (ROADMAP Phase 3 note). Rows marked with this decision are committed within that boundary. Volcanic plateaus, tepuis, Tibet-type collisional plateaus and flood-basalt plateaus stay deferred. Mesas, buttes and slot canyons may emerge from Phase 3 erosion but carry no acceptance.

This register preserves the v0.1 vision without expanding the current POC. It records **scope disposition, not implementation or verification status**. The [working roadmap](ROADMAP.md), [requirements](REQUIREMENTS.md), and [project decisions](PROJECT.md) remain the scope authorities. The [vision](../docs/vision/2026-11-17-tethys-vision-v0.1.md) remains the full source of intent and examples.

## Status meanings and authority

| Status | Meaning |
|---|---|
| committed | Already accepted within the POC, an existing phase plan, or a governing principle. Read the boundary: a broad principle is not a commitment to every named subtype. Does not mean implemented or passed. |
| deferred | Explicitly retained in existing post-POC direction or as a possible later work area. No milestone, schedule or completion promise. Subtypes inherit only their family's deferred disposition. |
| intentionally excluded | Explicit non-goal, rejected approach, or explicit POC exclusion with no positive later commitment. The row states whether exclusion is POC-only or project-wide. |
| undecided | The exact item/mechanism/acceptance is unassigned, or a source item bundles differently scoped capabilities. It is preserved for a decision, not admitted into the POC. |

When a family is both excluded from the POC and positively retained for later, use **deferred** and keep the POC exclusion in its rationale. Do not turn broad phrases such as “glaciation”, “sediment”, “ecology” or “coasts” into a commitment to their entire scientific catalogues. Composite source rows retain every original name; their boundary explains narrower commitments and exclusions.

The substantive [Phase 2.1 plan](../docs/plans/2026-11-22-2231-feat-terrain-quality-proportions-and-range-age-plan.md) exists under `docs/plans` even though the working roadmap's phase detail still has TBD fields. Its existing R1–R12/KTD1–KTD7 contract is referenced here; this register neither creates new requirements nor marks that plan complete. Possible Phase 2.2 work is **not** an approved milestone insertion. *Update 2026-11-24:* Phase 02.2 (Finite World) was inserted by user decision; see ROADMAP.md and the [finite world plan](../docs/plans/2026-11-24-1428-feat-finite-world-plan.md). It answers P03 and Q05 for the POC with one finite world per seed instead of isolated continent domains.

## Phase 2.1 folds and the downstream handoff

| Owner | Existing responsibility | Boundary |
|---|---|---|
| Phase 01.2 and Phase 2.1 | Tectonic structure, proportions, upper-plate shortening separate from magmatism, visible young fold-thrust ridges, older lower/broader/gentler belts; stored fold layout and shared viewer/game heights. | Phase 2.1 plan R6–R12 and KTD3–5. Age-shaped relief is initial terrain conditioning, not completion of the production erosion system. |
| Phase 3 | Rock strata and differential stream-power erosion; old ridge-and-valley expression; drainage, lakes and rivers. | GEO-01/WAT-01–04. Consume the initial terrain and fold layout without adding the same fold-height contribution again; uplift rate remains a rate. This is the existing KTD4 handoff, not a new architecture decision. |
| Phase 4 | Climate, glacial carving, sea-level flooding, sediment-built delta/estuary outcomes and climate-driven biomes. | WAT-05–07/CLM/BIO. These processes reshape the inherited ranges; they do not own a second tectonic fold generator. |
| Phase 5 | Block materials, explicit water, narrow river/coast refinement and cave water safety. | GEO-02/COL-04–06/CHK-01; detailed geological caves stay deferred. |

**Overlap assessment:** folds in 2.1 and glacial/coastal shaping in 4 are complementary. The direct integration risk is **2.1 → 3**: double-counted fold relief/uplift or erosion calibrated against the old initial surface. Phase 2.1 KTD4 explicitly reverses the earlier D-12 rule that folds stay out of height. Phase 3 planning must use that revised contract. After Phase 3 and Phase 4 modify height, the final POC sign-off still judges the resulting terrain; a 2.1 re-walk is not proof of the final landscape.

**Known preview limitation:** KTD4 explicitly says the existing erosion preview will count folds twice until Phase 3 replaces it. It remains a labelled preview outside the game path and must not be treated as production erosion or as evidence that the final landforms are correct. This register records the limitation; it does not approve an additional fix or broaden 2.1.

**Unresolved boundary:** the 2.1 plan mentions plateaus/swells/coast types/islands as possible 2.2 work and explicitly leaves their split with Phase 4 and post-POC scope undecided. *Plateau part resolved 2026-11-26* by user decision 2026-11-26 (phases/02.2-finite-world/02.2-CONTEXT.md "Plateaus"): Colorado-type and Altiplano-type plateau bases are in Phase 02.2 (plans 02.2-06 and 02.2-07) and canyons into them are an explicit Phase 3 goal; volcanic plateaus, tepuis, Tibet-type and flood-basalt plateaus stay deferred. The swell, coast-type and island split stays undecided.

## Cross-cutting and narrative items

These entries cover principles, narrative examples, and proposals that are not individual bullets or table rows in the source. The catalogue below preserves every original bullet/table entry separately, including repeated examples, so a detail cannot vanish inside a family label.

| ID | Vision source | Item | Status | Existing destination or boundary |
|---|---|---|---|---|
| P01 | §§1–4; part XVII principles | Geography-first; noise as detail; scientifically plausible approximations; interconnected scales; extensibility; Earth/Americas as analogues. | committed | PROJECT Vision and working principles; ENG/EMG/POC. These guide current scope without admitting every example. |
| P02 | §§1–6, 32 | Literal Earth recreation, one-to-one geography, fixed real-continent templates and a perfect physical Earth simulator. | intentionally excluded | Vision non-goals and REQUIREMENTS Out of Scope; exclusion is project-wide. |
| P03 | §§6, 33–37 | Endless ocean with finite closed, seeded continent domains; separate Rust geography engine and Minecraft consumer. | committed | ENG-01–07, COL-01–02; DEC-01/06. No global coupled planet model required. |
| P04 | §§6, 40, 44 | Horizontal/vertical geographic compression; visible young versus old ranges; fold-thrust relief and viewer/game parity. | committed | Phase 2.1 plan R1–12/KTD1–7. Plan exists outside .planning; implementation and human acceptance are separate. |
| P05 | §§6, 29, 41 | Globally coupled planetary plates, latitude/circulation and ocean-current climate. | undecided | The POC uses isolated continents and a climate band. A configurable-planet direction is deferred, but this coupled model is not selected. |
| P06 | §§7, 38 | A general time/history model distinguishing paleoclimate, former glaciers, abandoned drainage, former lakes and present conditions. | deferred | PROJECT Long-term Direction: fuller geological memory. POC commits only its narrower tectonic and glacial/sea-level sequence. |
| P07 | §§8–10 | Tectonic provenance, structural grain and coherent young fold-thrust belts, with deformation separate from volcanic arcs. | committed | Phase 01.2 and Phase 2.1 R6/R10/R12/KTD3–4. |
| P08 | §§10, 13 | Sandstone/limestone/granite/shale/basalt-specific weathering, fracture networks, solubility, soil and vegetation effects. | undecided | GEO-01/02 commit strata and hardness, not this complete material-response model; karst/volcanic families are deferred. |
| P09 | §11 | Dendritic, trellis, rectangular, radial, parallel and centripetal drainage patterns as explicit outcomes. | undecided | WAT-01–04 cover routing/network correctness; no pattern-diversity acceptance. |
| P10 | §§11–13, 27 | Distributary topology; mouth bars, floodplains, levees, terraces, fans, interdistributary bays and abandoned channels. | undecided | WAT-06 promises sediment-built deltas/filled estuaries, not all associated subfeatures. |
| P11 | §§11–12 | Oxbow-level river detail, including oxbow lakes. | intentionally excluded | DEC-05: excluded from current POC only; not a permanent prohibition or a scheduled future delivery. |
| P12 | §12 | Groundwater networks and bogs, fens, swamps, marshes, wet meadows, flooded forests, tidal wetlands and seasonal inundation. | deferred | PROJECT Long-term Direction: groundwater/wetlands; subtypes retained without a milestone. |
| P13 | §13 | Sediment carried from eroding terrain to depositional river mouths. | committed | WAT-06, Phase 4. Conservation tolerance, transport law and feedback iteration remain planning choices. |
| P14 | §§13, 15 | Hillslope/colluvial processes, talus, gullies, rockfall, landslide and debris-flow systems. | undecided | Hillslope appears as a PROJECT principle, but no process deliverable or acceptance criterion is assigned. |
| P15 | §14 | Overlapping process/landform attributes rather than one mutually exclusive biome or feature enum. | committed | PROJECT working rules DEC-A13/14; attribute approach is a principle, not a promised exhaustive ontology. |
| P16 | §14 | One explicit generator for every entry in a hundreds-entry landform library. | intentionally excluded | REQUIREMENTS Out of Scope / DEC-A13. Named landforms remain preserved as outcomes, not deleted from the vision. |
| P17 | §§17, 29, 41 | Ice mass balance, snow accumulation/melt, glacier flow and explicit retreat cycles. | undecided | WAT-07 requires a carving pass; these mechanisms are neither required nor rejected. |
| P18 | §§22–27 | Wave exposure, tides and longshore transport shaping coasts. | undecided | WAT-05–07 cover drowning, river sediment and glacial carving. Since 2026-11-23 a wave-exposure index is committed as an input to Phase 4 coast classification (see V25); tide and longshore-transport models still have no deliverable. |
| P19 | §25 | Foredunes, embryo dunes, parabolic dunes, blowouts, dune slacks and transgressive dune fields. | deferred | Deferred dune family, retained from the prose catalogue; exact coastal coupling unspecified. |
| P20 | §27 | Salt wedges, partially mixed/well-mixed estuaries and inverse salinity. | undecided | Estuary formation is committed; estuarine salinity/circulation is not specified. |
| P21 | §28 | Islets/skerries tied to parent continents; cays, motus, atolls and tied islands. | undecided | WAT-05/07 cover coastal islets/skerries; ocean/reef islands are deferred and tied-island construction is unassigned. No blanket island taxonomy commitment. |
| P22 | §28 | Fringing/barrier/patch/platform reefs, atolls, reef crests/flats/passes. | deferred | Reef family and open-ocean islands deferred under DEC-D04/DEC-A16. |
| P23 | §§29–31 | Seasonal temperature/rainfall, groundwater and coastal ecosystems. | deferred | PROJECT Long-term Direction; no post-POC milestone. |
| P24 | §§29–31 | Evaporation and water balance, soil formation/depth, substrate-sensitive vegetation and ecological regions independent of biome IDs. | undecided | CLM/BIO cover climate and biome mapping; these distinct ecological/hydrological models are not defined. |
| P25 | §31 | Vanilla and modded biome integration through simulation-derived climate. | committed | CLM-03/BIO-01/02; DEC-P2-03 moves climate into the router in Phase 4. Broader mod compatibility remains deferred. |
| P26 | §§33–35, 41 | Iterative coupling of evolving terrain, drainage, climate, vegetation and erosion; multiresolution regional refinement. | undecided | Dependency-aware stages and selected couplings are committed, but a general feedback solver/refinement architecture is not selected. |
| P27 | §§34, 39, 53 | Named geographic regions, geographic identity and player navigation tools. | undecided | Per-cell inspection is committed; geographic naming/navigation are not assigned. |
| P28 | §36 | Versioned parameters, seed-stable cache/persistence, deterministic parallel/generation-order behavior. | committed | ENG-01–05/08 and COL-02. World-pin refusal of mismatches is not an upgrade migration promise. |
| P29 | §§36, 48 | Seamless migration of existing worlds across engine updates. | undecided | Version pinning is committed; migration/regeneration policy is not specified. |
| P30 | §38 Example A | Glaciated maritime mountain coast: U-valleys/hanging valleys flooded into fjords/skerries, with climate-driven biomes. | committed | WAT-05/07, CLM/BIO, EMG-01/POC-01. Extra glacial details/forest subtypes retain their separate dispositions. |
| P31 | §38 Example B | Uplifted sedimentary plateau with mesas, buttes, layered canyons and slot canyons. | committed | Plateau decision, user decision 2026-11-26 (phases/02.2-finite-world/02.2-CONTEXT.md "Plateaus"), amending DEC-05: the uplifted plateau base over flat-lying sediment cover is Phase 02.2 plan 02.2-06 (Altiplano-type back-arc plateaus are plan 02.2-07); canyons cut into it are an explicit Phase 3 goal. Boundary: mesas, buttes and slot canyons are not committed (they may emerge from Phase 3 erosion over strata; no acceptance). |
| P32 | §38 Example C | Humid river basin reaching a sediment-built delta or estuary. | committed | WAT/CLM, EMG-01/POC-01. Seasonal floods, oxbows and flooded-forest ecology are not included by the Scene C shorthand. |
| P33 | §38 Example D | Arid mountain-and-basin system with fans/bajadas, closed basins, playas/salt flats and dunes. | deferred | DEC-05 excludes Example D from POC; family retained in PROJECT Long-term Direction. |
| P34 | §38 Example E | Tropical limestone landscape linking sinkholes, cenotes, caves, sinking streams and springs. | deferred | DEC-05 excludes Example E from POC; karst/groundwater retained for later. |
| P35 | §§39–40, 47 | Beautiful, navigable and buildable terrain judged through a multi-seed survey and in-game walking. | committed | POC-01 plus Phase 2.1 human re-walk; exact settlement/travel/flatness metrics are not additional requirements. |
| P36 | §§42, 47 | 2D layers, inspectors, traces, differences, inventories, 3D views and machine-readable reports. | committed | VWR-01–11, Phases 1/1.1/3/6. A display layer does not independently commit its underlying process. |
| P37 | §§43, 45 | Practical simulation cost, caching and measured runtime/memory. | committed | ENG-02, COL-02, PERF-01/02. Targets are measure-first; no invented performance threshold. |
| P38 | §§45, 48, 53 | Background preparation near approaching players, LOD integrations, full pack/structure compatibility and modding API. | deferred | DEC-D01/04 and REQUIREMENTS Deferred; DH experiments do not promote these into POC requirements. |
| P39 | §47 | Calibration against real-world terrain statistics and geographic datasets. | deferred | DEC-A18 / PROJECT Long-term Direction; reference-only data and no shipped Earth recreation. |
| P40 | §§49–53 | Suggested vision development order. | undecided | The vision explicitly calls it exploratory. ROADMAP owns the adopted POC order; no later milestone is scheduled. |
| P41 | §§44, 53 | Build height above y 1024 and configurable planetary properties. | deferred | DEC-D02/04; y 1024 POC dimension remains unchanged. |

## Source section coverage

All 53 numbered sections remain linked below. Section headings organize the vision; individual dispositions are in the narrative register and catalogue. Unnumbered open questions and principles are covered after the catalogue.

| Section | Source | Coverage |
|---|---|---|
| 1 | [What Is Tethys?](../docs/vision/2026-11-17-tethys-vision-v0.1.md#1-what-is-tethys) | P01–02 |
| 2 | [The Mission](../docs/vision/2026-11-17-tethys-vision-v0.1.md#2-the-mission) | Catalogue V02; narrative entries supply scope boundaries |
| 3 | [The Philosophy](../docs/vision/2026-11-17-tethys-vision-v0.1.md#3-the-philosophy) | Catalogue V03; narrative entries supply scope boundaries |
| 4 | [Existing Projects That Inform the Vision](../docs/vision/2026-11-17-tethys-vision-v0.1.md#4-existing-projects-that-inform-the-vision) | Catalogue V04; narrative entries supply scope boundaries |
| 5 | [Fictional, Earthlike Continents](../docs/vision/2026-11-17-tethys-vision-v0.1.md#5-fictional-earthlike-continents) | Catalogue V05; narrative entries supply scope boundaries |
| 6 | [Geographical Scales](../docs/vision/2026-11-17-tethys-vision-v0.1.md#6-geographical-scales) | Catalogue V06; narrative entries supply scope boundaries |
| 7 | [Geological History as a Persistent Property](../docs/vision/2026-11-17-tethys-vision-v0.1.md#7-geological-history-as-a-persistent-property) | Catalogue V07; narrative entries supply scope boundaries |
| 8 | [Tectonics and Continental Structure](../docs/vision/2026-11-17-tethys-vision-v0.1.md#8-tectonics-and-continental-structure) | Catalogue V08; narrative entries supply scope boundaries |
| 9 | [Major Physiographic Regions](../docs/vision/2026-11-17-tethys-vision-v0.1.md#9-major-physiographic-regions) | Catalogue V09; narrative entries supply scope boundaries |
| 10 | [Geology and Rock Composition](../docs/vision/2026-11-17-tethys-vision-v0.1.md#10-geology-and-rock-composition) | Catalogue V10; narrative entries supply scope boundaries |
| 11 | [Rivers as Connected Geographic Systems](../docs/vision/2026-11-17-tethys-vision-v0.1.md#11-rivers-as-connected-geographic-systems) | Catalogue V11; narrative entries supply scope boundaries |
| 12 | [Lakes, Groundwater, and Wetlands](../docs/vision/2026-11-17-tethys-vision-v0.1.md#12-lakes-groundwater-and-wetlands) | Catalogue V12; narrative entries supply scope boundaries |
| 13 | [Erosion, Sediment, and Landscape Evolution](../docs/vision/2026-11-17-tethys-vision-v0.1.md#13-erosion-sediment-and-landscape-evolution) | Catalogue V13; narrative entries supply scope boundaries |
| 14 | [Why Landform Classification Matters](../docs/vision/2026-11-17-tethys-vision-v0.1.md#14-why-landform-classification-matters) | P15–16 |
| 15 | [Mountain and Alpine Landforms](../docs/vision/2026-11-17-tethys-vision-v0.1.md#15-mountain-and-alpine-landforms) | Catalogue V15; narrative entries supply scope boundaries |
| 16 | [Plateau and Erosional Landforms](../docs/vision/2026-11-17-tethys-vision-v0.1.md#16-plateau-and-erosional-landforms) | Catalogue V16; narrative entries supply scope boundaries |
| 17 | [Glacial Landforms](../docs/vision/2026-11-17-tethys-vision-v0.1.md#17-glacial-landforms) | Catalogue V17; narrative entries supply scope boundaries |
| 18 | [Periglacial and Polar Landforms](../docs/vision/2026-11-17-tethys-vision-v0.1.md#18-periglacial-and-polar-landforms) | Catalogue V18; narrative entries supply scope boundaries |
| 19 | [Deserts and Aeolian Geography](../docs/vision/2026-11-17-tethys-vision-v0.1.md#19-deserts-and-aeolian-geography) | Catalogue V19; narrative entries supply scope boundaries |
| 20 | [Volcanic and Geothermal Landscapes](../docs/vision/2026-11-17-tethys-vision-v0.1.md#20-volcanic-and-geothermal-landscapes) | Catalogue V20; narrative entries supply scope boundaries |
| 21 | [Karst and Subterranean Landscapes](../docs/vision/2026-11-17-tethys-vision-v0.1.md#21-karst-and-subterranean-landscapes) | Catalogue V21; narrative entries supply scope boundaries |
| 22 | [Coastlines as Geological Systems](../docs/vision/2026-11-17-tethys-vision-v0.1.md#22-coastlines-as-geological-systems) | P18 |
| 23 | [Major Coastal Morphologies](../docs/vision/2026-11-17-tethys-vision-v0.1.md#23-major-coastal-morphologies) | Catalogue V23; narrative entries supply scope boundaries |
| 24 | [Bays, Inlets, and Natural Harbors](../docs/vision/2026-11-17-tethys-vision-v0.1.md#24-bays-inlets-and-natural-harbors) | Catalogue V24; narrative entries supply scope boundaries |
| 25 | [Beaches and Coastal Deposition](../docs/vision/2026-11-17-tethys-vision-v0.1.md#25-beaches-and-coastal-deposition) | Catalogue V25; narrative entries supply scope boundaries |
| 26 | [Rocky Coastal Erosion](../docs/vision/2026-11-17-tethys-vision-v0.1.md#26-rocky-coastal-erosion) | Catalogue V26; narrative entries supply scope boundaries |
| 27 | [Estuaries and Deltas](../docs/vision/2026-11-17-tethys-vision-v0.1.md#27-estuaries-and-deltas) | Catalogue V27; narrative entries supply scope boundaries |
| 28 | [Islands, Archipelagos, and Coral Reefs](../docs/vision/2026-11-17-tethys-vision-v0.1.md#28-islands-archipelagos-and-coral-reefs) | Catalogue V28; narrative entries supply scope boundaries |
| 29 | [Climate as a Geographic Consequence](../docs/vision/2026-11-17-tethys-vision-v0.1.md#29-climate-as-a-geographic-consequence) | Catalogue V29; narrative entries supply scope boundaries |
| 30 | [Ecological Landscapes](../docs/vision/2026-11-17-tethys-vision-v0.1.md#30-ecological-landscapes) | Catalogue V30; narrative entries supply scope boundaries |
| 31 | [Geographic and Ecological Compatibility](../docs/vision/2026-11-17-tethys-vision-v0.1.md#31-geographic-and-ecological-compatibility) | P24–25 |
| 32 | [Why the Americas?](../docs/vision/2026-11-17-tethys-vision-v0.1.md#32-why-the-americas) | Catalogue V32; narrative entries supply scope boundaries |
| 33 | [A Geographic Atlas as the Foundation](../docs/vision/2026-11-17-tethys-vision-v0.1.md#33-a-geographic-atlas-as-the-foundation) | P03/P26 |
| 34 | [Possible Geographic Data Layers](../docs/vision/2026-11-17-tethys-vision-v0.1.md#34-possible-geographic-data-layers) | Catalogue V34; narrative entries supply scope boundaries |
| 35 | [Continental, Regional, and Local Generation](../docs/vision/2026-11-17-tethys-vision-v0.1.md#35-continental-regional-and-local-generation) | Catalogue V35; narrative entries supply scope boundaries |
| 36 | [Geographic Persistence and Determinism](../docs/vision/2026-11-17-tethys-vision-v0.1.md#36-geographic-persistence-and-determinism) | Catalogue V36; narrative entries supply scope boundaries |
| 37 | [Minecraft as a Consumer of Geography](../docs/vision/2026-11-17-tethys-vision-v0.1.md#37-minecraft-as-a-consumer-of-geography) | Catalogue V37; narrative entries supply scope boundaries |
| 38 | [Landscapes Should Explain Their Surroundings](../docs/vision/2026-11-17-tethys-vision-v0.1.md#38-landscapes-should-explain-their-surroundings) | P30–34 |
| 39 | [Exploration Should Feel Geographical](../docs/vision/2026-11-17-tethys-vision-v0.1.md#39-exploration-should-feel-geographical) | Catalogue V39; narrative entries supply scope boundaries |
| 40 | [Beauty and Playability Matter](../docs/vision/2026-11-17-tethys-vision-v0.1.md#40-beauty-and-playability-matter) | Catalogue V40; narrative entries supply scope boundaries |
| 41 | [Possible Simulation Approaches](../docs/vision/2026-11-17-tethys-vision-v0.1.md#41-possible-simulation-approaches) | Catalogue V41; narrative entries supply scope boundaries |
| 42 | [Potential Development Tools](../docs/vision/2026-11-17-tethys-vision-v0.1.md#42-potential-development-tools) | Catalogue V42; narrative entries supply scope boundaries |
| 43 | [Scientific Complexity](../docs/vision/2026-11-17-tethys-vision-v0.1.md#43-scientific-complexity) | P01/P37 |
| 44 | [Minecraft's Vertical and Horizontal Scale](../docs/vision/2026-11-17-tethys-vision-v0.1.md#44-minecrafts-vertical-and-horizontal-scale) | P04/P41 |
| 45 | [Performance and Memory](../docs/vision/2026-11-17-tethys-vision-v0.1.md#45-performance-and-memory) | Catalogue V45; narrative entries supply scope boundaries |
| 46 | [Seamless World Generation](../docs/vision/2026-11-17-tethys-vision-v0.1.md#46-seamless-world-generation) | Catalogue V46; narrative entries supply scope boundaries |
| 47 | [Scientific Realism Versus Visual Quality](../docs/vision/2026-11-17-tethys-vision-v0.1.md#47-scientific-realism-versus-visual-quality) | P35/P39 |
| 48 | [Mod Compatibility](../docs/vision/2026-11-17-tethys-vision-v0.1.md#48-mod-compatibility) | Catalogue V48; narrative entries supply scope boundaries |
| 49 | [Early Exploration — The Continental Atlas](../docs/vision/2026-11-17-tethys-vision-v0.1.md#49-early-exploration--the-continental-atlas) | Catalogue V49; narrative entries supply scope boundaries |
| 50 | [The Living Landscape — Climate and Water](../docs/vision/2026-11-17-tethys-vision-v0.1.md#50-the-living-landscape--climate-and-water) | Catalogue V50; narrative entries supply scope boundaries |
| 51 | [The Geological World — Regional Landforms](../docs/vision/2026-11-17-tethys-vision-v0.1.md#51-the-geological-world--regional-landforms) | Catalogue V51; narrative entries supply scope boundaries |
| 52 | [Minecraft Integration](../docs/vision/2026-11-17-tethys-vision-v0.1.md#52-minecraft-integration) | Catalogue V52; narrative entries supply scope boundaries |
| 53 | [Refinement and Expansion](../docs/vision/2026-11-17-tethys-vision-v0.1.md#53-refinement-and-expansion) | Catalogue V53; narrative entries supply scope boundaries |

## Original item catalogue

Each `Vss.nnn` row preserves one original list or table entry in its source section. IDs follow source order; never renumber existing IDs when extending the register. For table entries the original columns are joined by an em dash. Exact ecological archetypes, alternative algorithms and real-world analogues are retained without turning them into independent generators or POC acceptance tests.

### V02 The Mission

[Vision §2](../docs/vision/2026-11-17-tethys-vision-v0.1.md#2-the-mission)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V02.001 | Feel like parts of a larger, connected geographical world. | committed | PROJECT vision/principles; guiding outcome, not a promise to implement every example in the vision. |
| V02.002 | Exhibit recognizable geological and geomorphological characteristics. | committed | PROJECT vision/principles; guiding outcome, not a promise to implement every example in the vision. |
| V02.003 | Contain rivers, mountains, valleys, and coastlines that relate logically to one another. | committed | PROJECT vision/principles; guiding outcome, not a promise to implement every example in the vision. |
| V02.004 | Reflect both present environmental conditions and past geological events. | committed | PROJECT vision/principles; guiding outcome, not a promise to implement every example in the vision. |
| V02.005 | Support a wide variety of realistic landforms, from continental mountain belts to small coastal inlets. | committed | PROJECT vision/principles; guiding outcome, not a promise to implement every example in the vision. |
| V02.006 | Remain compelling to explore, build within, and experience as a Minecraft world. | committed | PROJECT vision/principles; guiding outcome, not a promise to implement every example in the vision. |
| V02.007 | Work through a deterministic seed-based system that creates distinct fictional geography. | committed | PROJECT vision/principles; guiding outcome, not a promise to implement every example in the vision. |

### V03 The Philosophy

[Vision §3](../docs/vision/2026-11-17-tethys-vision-v0.1.md#3-the-philosophy)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V03.001 | Noise Is a Tool, Not the Explanation: Natural variation and irregularity. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.002 | Noise Is a Tool, Not the Explanation: Local terrain roughness. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.003 | Noise Is a Tool, Not the Explanation: Rock surface detail. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.004 | Noise Is a Tool, Not the Explanation: Geological variation. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.005 | Noise Is a Tool, Not the Explanation: Minor shoreline complexity. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.006 | Noise Is a Tool, Not the Explanation: Small-scale terrain features. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.007 | Noise Is a Tool, Not the Explanation: Texture and material distribution. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.008 | Scientific Plausibility Over Perfect Simulation: Simplified physical models. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.009 | Scientific Plausibility Over Perfect Simulation: Process-based procedural generation. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.010 | Scientific Plausibility Over Perfect Simulation: Geological heuristics. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.011 | Scientific Plausibility Over Perfect Simulation: Data-driven landform classifications. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.012 | Scientific Plausibility Over Perfect Simulation: Mathematical terrain functions. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.013 | Scientific Plausibility Over Perfect Simulation: Precomputed continental information. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.014 | Scientific Plausibility Over Perfect Simulation: Regional simulation. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |
| V03.015 | Scientific Plausibility Over Perfect Simulation: Deterministic local detail. | undecided | Illustrative implementation option or noise use; not a separately selected mechanism. Geography-first and plausible approximations remain committed principles. |

### V04 Existing Projects That Inform the Vision

[Vision §4](../docs/vision/2026-11-17-tethys-vision-v0.1.md#4-existing-projects-that-inform-the-vision)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V04.001 | Portolan — Continental Coherence: Seed-based continental layouts. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.002 | Portolan — Continental Coherence: Large-scale geographic planning. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.003 | Portolan — Continental Coherence: Precomputed geographical information. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.004 | Portolan — Continental Coherence: Persistent regional terrain definitions. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.005 | Portolan — Continental Coherence: Consistent relationships between nearby and distant landscapes. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.006 | Portolan — Continental Coherence: Shared data for world generation and geographic visualization. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.007 | ReTerraForged — The Spirit of Exploration: Expansive natural environments. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.008 | ReTerraForged — The Spirit of Exploration: Impressive mountains and valleys. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.009 | ReTerraForged — The Spirit of Exploration: More realistic rivers and lakes. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.010 | ReTerraForged — The Spirit of Exploration: Visually cohesive terrain. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.011 | ReTerraForged — The Spirit of Exploration: A strong emphasis on exploration. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.012 | ReTerraForged — The Spirit of Exploration: Terrain that feels more organic and less constrained by traditional Minecraft generation. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.013 | WorldEngine — Connected Environmental Simulation: More detailed landform classifications. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.014 | WorldEngine — Connected Environmental Simulation: Richer geological histories. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.015 | WorldEngine — Connected Environmental Simulation: Specialized regional geomorphology. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.016 | WorldEngine — Connected Environmental Simulation: More sophisticated drainage and coastal systems. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |
| V04.017 | WorldEngine — Connected Environmental Simulation: A multiscale representation suitable for Minecraft. | undecided | Reference-project inspiration, not a separate requirement or a dependency choice. |

### V05 Fictional, Earthlike Continents

[Vision §5](../docs/vision/2026-11-17-tethys-vision-v0.1.md#5-fictional-earthlike-continents)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V05.001 | Ancient continental shields. | committed | ENG-06–07; Phase 01.2 tectonic base. Exact Earth-like orientation is not prescribed. |
| V05.002 | Active western mountain belts. | committed | ENG-06–07; Phase 01.2 tectonic base. Exact Earth-like orientation is not prescribed. |
| V05.003 | Broad central lowlands. | committed | ENG-06–07; Phase 01.2 tectonic base. Exact Earth-like orientation is not prescribed. |
| V05.004 | Uplifted sedimentary plateaus. | committed | Plateau decision, user decision 2026-11-26 (phases/02.2-finite-world/02.2-CONTEXT.md "Plateaus"): Colorado-type platform plateaus lifting the history's flat-lying sediment cover, Phase 02.2 plan 02.2-06. |
| V05.005 | Extensive river basins. | committed | WAT-01–04, Phase 3. |
| V05.006 | Subtropical and tropical forests. | undecided | CLM/BIO cover climate-driven biome selection, but this particular regional ecosystem/layout is not required. |
| V05.007 | Interior deserts. | undecided | CLM/BIO cover climate-driven biome selection, but this particular regional ecosystem/layout is not required. |
| V05.008 | Volcanic mountain arcs. | committed | ENG-06–07; Phase 01.2 tectonic base. Exact Earth-like orientation is not prescribed. |
| V05.009 | Glaciated northern and southern highlands. | committed | WAT-07, Phase 4; condition-driven carving, without a mandatory planetary latitude layout. |
| V05.010 | Fjord-rich coastal regions. | committed | WAT-07, Phase 4; condition-driven carving, without a mandatory planetary latitude layout. |
| V05.011 | Coral-fringed tropical islands. | deferred | PROJECT Long-term Direction; broad family only, no later milestone or subtype acceptance criteria. |
| V05.012 | Vast grasslands and wetlands. | deferred | PROJECT Long-term Direction; broad family only, no later milestone or subtype acceptance criteria. |

### V06 Geographical Scales

[Vision §6](../docs/vision/2026-11-17-tethys-vision-v0.1.md#6-geographical-scales)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V06.001 | Planetary — Land distribution, major ocean basins, latitude, atmospheric circulation | undecided | Multiscale influence is a principle; this scale bundles both planned and unplanned features. Individual processes are classified below. |
| V06.002 | Continental — Tectonic provinces, continental shields, mountain belts, large basins | committed | ENG-06–07 and Phase 01.2; isolated continent domains are the selected POC scope. |
| V06.003 | Regional — Mountain ranges, plateaus, drainage basins, coastlines, climatic regions | undecided | Multiscale influence is a principle; this scale bundles both planned and unplanned features. Individual processes are classified below. |
| V06.004 | Landscape — Valleys, canyons, glaciers, lakes, deltas, dune fields, wetlands | undecided | Multiscale influence is a principle; this scale bundles both planned and unplanned features. Individual processes are classified below. |
| V06.005 | Local — Cliffs, riverbanks, rock formations, moraines, small channels, caves | undecided | Multiscale influence is a principle; this scale bundles both planned and unplanned features. Individual processes are classified below. |
| V06.006 | Surface — Soil, sediment, outcrops, vegetation, boulders, small erosion features | undecided | Multiscale influence is a principle; this scale bundles both planned and unplanned features. Individual processes are classified below. |

### V07 Geological History as a Persistent Property

[Vision §7](../docs/vision/2026-11-17-tethys-vision-v0.1.md#7-geological-history-as-a-persistent-property)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V07.001 | Former tectonic uplift. | committed | Phase 01.2 event/age memory and Phase 2.1 range-age plan. |
| V07.002 | Ancient volcanic activity. | deferred | PROJECT Long-term Direction: fuller geological memory; this history subtype has no scheduled milestone. |
| V07.003 | Historical glaciation. | committed | WAT-05/07: low-stand/carving then flooding; a general history archive or paleoclimate model is not specified. |
| V07.004 | Previous river systems. | deferred | PROJECT Long-term Direction: fuller geological memory; this history subtype has no scheduled milestone. |
| V07.005 | Relative sea-level changes. | committed | WAT-05/07: low-stand/carving then flooding; a general history archive or paleoclimate model is not specified. |
| V07.006 | Former lake basins. | deferred | PROJECT Long-term Direction: fuller geological memory; this history subtype has no scheduled milestone. |
| V07.007 | Long-term sediment deposition. | deferred | PROJECT Long-term Direction: fuller geological memory; this history subtype has no scheduled milestone. |
| V07.008 | Weathering and erosion intensity. | deferred | PROJECT Long-term Direction: fuller geological memory; this history subtype has no scheduled milestone. |

### V08 Tectonics and Continental Structure

[Vision §8](../docs/vision/2026-11-17-tethys-vision-v0.1.md#8-tectonics-and-continental-structure)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V08.001 | Oceanic–continental convergence — Coastal mountain belts, volcanic arcs, offshore trenches | committed | ENG-07 and Phase 01.2 tectonic settings; regional structural foundation, not every local landform named here. |
| V08.002 | Continental collision — Broad mountain systems and elevated plateaus | committed | Phase 01.2 collision base and 2.1 shortening; plateau occurrence is possible, but a tuned plateau landscape is deferred. |
| V08.003 | Oceanic convergence — Volcanic island arcs | deferred | Volcanic archipelagos/open-ocean islands are post-POC directions (DEC-A16/DEC-D04); mechanism unresolved. |
| V08.004 | Continental extension — Rift valleys, fault-block mountains, elongated basins | committed | ENG-07 and Phase 01.2 tectonic settings; regional structural foundation, not every local landform named here. |
| V08.005 | Transform fault systems — Linear valleys, displaced terrain, fault scarps | committed | ENG-07 and Phase 01.2 tectonic settings; regional structural foundation, not every local landform named here. |
| V08.006 | Stable continental interiors — Ancient shields, subdued highlands, sedimentary basins | committed | ENG-07 and Phase 01.2 tectonic settings; regional structural foundation, not every local landform named here. |
| V08.007 | Passive continental margins — Broad coastal plains, continental shelves, sediment accumulation | committed | ENG-07 and Phase 01.2 tectonic settings; regional structural foundation, not every local landform named here. |
| V08.008 | Mantle hotspots — Volcanic island chains and isolated volcanic regions | deferred | Volcanic archipelagos/open-ocean islands are post-POC directions (DEC-A16/DEC-D04); mechanism unresolved. |

### V09 Major Physiographic Regions

[Vision §9](../docs/vision/2026-11-17-tethys-vision-v0.1.md#9-major-physiographic-regions)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V09.001 | Mountains and highlands: Active mountain belts | committed | Phase 01.2 base; Phase 2.1 range form; GEO-01/WAT-02 Phase 3 where erosion/strata are needed. No separate province taxonomy promised. |
| V09.002 | Mountains and highlands: Ancient eroded mountains | committed | Phase 01.2 base; Phase 2.1 range form; GEO-01/WAT-02 Phase 3 where erosion/strata are needed. No separate province taxonomy promised. |
| V09.003 | Mountains and highlands: Fold-and-thrust belts | committed | Phase 01.2 base; Phase 2.1 range form; GEO-01/WAT-02 Phase 3 where erosion/strata are needed. No separate province taxonomy promised. |
| V09.004 | Mountains and highlands: Fault-block ranges | committed | Phase 01.2 base; Phase 2.1 range form; GEO-01/WAT-02 Phase 3 where erosion/strata are needed. No separate province taxonomy promised. |
| V09.005 | Mountains and highlands: Volcanic cordilleras | committed | Phase 01.2 base; Phase 2.1 range form; GEO-01/WAT-02 Phase 3 where erosion/strata are needed. No separate province taxonomy promised. |
| V09.006 | Mountains and highlands: Glaciated alpine highlands | committed | WAT-07, Phase 4 carving subset. |
| V09.007 | Mountains and highlands: Intermontane highlands | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V09.008 | Plateaus and elevated terrain: Sedimentary plateaus | committed | Plateau decision, user decision 2026-11-26 (phases/02.2-finite-world/02.2-CONTEXT.md "Plateaus"): Phase 02.2 plan 02.2-06 (Colorado-type platform plateaus over flat-lying cover). |
| V09.009 | Plateaus and elevated terrain: Volcanic plateaus | deferred | DEC-05 / PROJECT Long-term Direction; possible 2.2 is not approved scope. |
| V09.010 | Plateaus and elevated terrain: Dissected plateaus | committed | Plateau decision, user decision 2026-11-26 (phases/02.2-finite-world/02.2-CONTEXT.md "Plateaus"): plateau bases in Phase 02.2 plans 02.2-06 and 02.2-07; their dissection by canyons is an explicit Phase 3 goal. |
| V09.011 | Plateaus and elevated terrain: Tablelands | committed | Plateau decision, user decision 2026-11-26 (phases/02.2-finite-world/02.2-CONTEXT.md "Plateaus"): flat-topped plateaus with tops about 1.5-2 km, Phase 02.2 plan 02.2-06 (plan 02.2-07 adds back-arc plateaus). Boundary: broad tablelands only; mesa-scale tables are not committed. |
| V09.012 | Plateaus and elevated terrain: High-altitude basins | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V09.013 | Plateaus and elevated terrain: Escarpment systems | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V09.014 | Lowlands and basins: Interior plains | committed | Phase 01.2 base; Phase 2.1 range form; GEO-01/WAT-02 Phase 3 where erosion/strata are needed. No separate province taxonomy promised. |
| V09.015 | Lowlands and basins: Coastal plains | committed | Phase 01.2 base; Phase 2.1 range form; GEO-01/WAT-02 Phase 3 where erosion/strata are needed. No separate province taxonomy promised. |
| V09.016 | Lowlands and basins: Sedimentary basins | committed | Phase 01.2 base; Phase 2.1 range form; GEO-01/WAT-02 Phase 3 where erosion/strata are needed. No separate province taxonomy promised. |
| V09.017 | Lowlands and basins: Foreland basins | committed | Phase 01.2 base; Phase 2.1 range form; GEO-01/WAT-02 Phase 3 where erosion/strata are needed. No separate province taxonomy promised. |
| V09.018 | Lowlands and basins: Alluvial lowlands | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V09.019 | Lowlands and basins: Flood basins | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V09.020 | Lowlands and basins: Intermontane valleys | committed | Phase 01.2 base; Phase 2.1 range form; GEO-01/WAT-02 Phase 3 where erosion/strata are needed. No separate province taxonomy promised. |
| V09.021 | Lowlands and basins: Endorheic basins | committed | WAT-01, Phase 3 terminal lakes; salinity/seasonal balance not specified. |
| V09.022 | Ancient terrains: Continental shields | committed | Phase 01.2 base; Phase 2.1 range form; GEO-01/WAT-02 Phase 3 where erosion/strata are needed. No separate province taxonomy promised. |
| V09.023 | Ancient terrains: Cratonic uplands | committed | Phase 01.2 base; Phase 2.1 range form; GEO-01/WAT-02 Phase 3 where erosion/strata are needed. No separate province taxonomy promised. |
| V09.024 | Ancient terrains: Exposed crystalline bedrock | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V09.025 | Ancient terrains: Peneplains and other extensive erosion surfaces | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V09.026 | Ancient terrains: Residual hills and inselbergs | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |

### V10 Geology and Rock Composition

[Vision §10](../docs/vision/2026-11-17-tethys-vision-v0.1.md#10-geology-and-rock-composition)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V10.001 | Resistance to erosion. | committed | GEO-01/WAT-02 Phase 3, GEO-02 Phase 5. |
| V10.002 | Fracture and joint patterns. | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V10.003 | Layering and orientation. | committed | GEO-01/WAT-02 Phase 3, GEO-02 Phase 5. |
| V10.004 | Solubility. | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V10.005 | Weathering characteristics. | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V10.006 | Volcanic or sedimentary origin. | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |

### V11 Rivers as Connected Geographic Systems

[Vision §11](../docs/vision/2026-11-17-tethys-vision-v0.1.md#11-rivers-as-connected-geographic-systems)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V11.001 | Watersheds and drainage divides. | committed | WAT-01–04, Phase 3 network/routing/outlet contract. |
| V11.002 | Headwaters and tributaries. | committed | WAT-01–04, Phase 3 network/routing/outlet contract. |
| V11.003 | River confluences. | committed | WAT-01–04, Phase 3 network/routing/outlet contract. |
| V11.004 | Flow accumulation. | committed | WAT-01–04, Phase 3 network/routing/outlet contract. |
| V11.005 | Channel gradient. | committed | WAT-01–04, Phase 3 network/routing/outlet contract. |
| V11.006 | Sediment transport. | committed | WAT-06, Phase 4: sediment carried and deposited at mouths. |
| V11.007 | Floodplains. | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V11.008 | River terraces. | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V11.009 | Distributaries. | undecided | WAT-06 commits sediment-built deltas/estuary filling, but no explicit distributary topology requirement. |
| V11.010 | Natural lakes and outlets. | committed | WAT-01–04, Phase 3 network/routing/outlet contract. |
| V11.011 | Endorheic drainage. | committed | WAT-01–04, Phase 3 network/routing/outlet contract. |
| V11.012 | Meandering — Curving channels, point bars, cut banks, oxbow lakes | undecided | Channel-pattern suite unspecified; the oxbow-lake component is explicitly excluded from the POC (DEC-05), not silently included by this row. |
| V11.013 | Braided — Multiple shifting channels and sediment bars | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V11.014 | Anastomosing — Multiple relatively stable channels separated by floodplain islands | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V11.015 | Bedrock — Confined valleys, gorges, rapids, waterfalls | undecided | GEO/WAT cover hardness-driven incision and layered waterfalls; this entire channel subtype suite has no acceptance criterion. |
| V11.016 | Ephemeral — Intermittent drainage across arid terrain | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V11.017 | Glacial meltwater — High sediment supply, braided channels, outwash | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V11.018 | Deltaic distributary — Branching channels depositing sediment near standing water | undecided | WAT-06 commits sediment-built deltas/estuary filling, but no explicit distributary topology requirement. |

### V12 Lakes, Groundwater, and Wetlands

[Vision §12](../docs/vision/2026-11-17-tethys-vision-v0.1.md#12-lakes-groundwater-and-wetlands)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V12.001 | Tectonic lakes | committed | Phase 01.2 geological basins plus WAT-01 Phase 3 lake levels/outlets. |
| V12.002 | Rift lakes | committed | Phase 01.2 geological basins plus WAT-01 Phase 3 lake levels/outlets. |
| V12.003 | Glacial ribbon lakes | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V12.004 | Cirque lakes | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V12.005 | Kettle lakes | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V12.006 | Moraine-dammed lakes | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V12.007 | Proglacial lakes | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V12.008 | Oxbow lakes | intentionally excluded | POC only: DEC-05 explicitly excludes oxbow-level detail; no permanent ban or later commitment. |
| V12.009 | Floodplain lakes | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V12.010 | Crater and caldera lakes | deferred | Deferred karst/periglacial/volcanic/arid families; subtype design remains unplanned. |
| V12.011 | Landslide-dammed lakes | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V12.012 | Karst lakes and cenotes | deferred | Deferred karst/periglacial/volcanic/arid families; subtype design remains unplanned. |
| V12.013 | Thermokarst lakes | deferred | Deferred karst/periglacial/volcanic/arid families; subtype design remains unplanned. |
| V12.014 | Playa and saline lakes | deferred | Deferred karst/periglacial/volcanic/arid families; subtype design remains unplanned. |

### V13 Erosion, Sediment, and Landscape Evolution

[Vision §13](../docs/vision/2026-11-17-tethys-vision-v0.1.md#13-erosion-sediment-and-landscape-evolution)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V13.001 | River erosion — Canyons, gorges, V-shaped valleys, terraces | undecided | WAT-02 commits incision. Canyons cut into the Phase 02.2 plateaus are an explicit Phase 3 goal (plateau decision, user decision 2026-11-26 (phases/02.2-finite-world/02.2-CONTEXT.md "Plateaus")); terraces stay unassigned. Full named suite is not committed. |
| V13.002 | Hillslope erosion — Colluvial slopes, gullies, talus, exposed bedrock | undecided | Mentioned in PROJECT working principles; no requirement/phase acceptance for hillslope erosion, gullies or talus. |
| V13.003 | Glacial erosion — U-shaped valleys, cirques, arêtes, fjords | undecided | WAT-07 commits U-shaped valleys/fjords; cirques and arêtes are unassigned. |
| V13.004 | Wind erosion — Yardangs, deflation basins, sculpted rocky terrain | deferred | Deferred aeolian/karst landform families; not a POC requirement. |
| V13.005 | Wind deposition — Dunes and loess deposits | deferred | Deferred aeolian/karst landform families; not a POC requirement. |
| V13.006 | River deposition — Floodplains, alluvial fans, deltas, natural levees | undecided | WAT-06 commits delta deposition; floodplains/fans/levees have no explicit deliverable. |
| V13.007 | Coastal erosion — Sea cliffs, wave-cut platforms, caves, arches | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V13.008 | Coastal deposition — Beaches, spits, barriers, tombolos | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V13.009 | Karst dissolution — Sinkholes, caves, underground rivers | deferred | Deferred aeolian/karst landform families; not a POC requirement. |
| V13.010 | Mass movement — Landslide scars, rockfalls, debris fans | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |

### V15 Mountain and Alpine Landforms

[Vision §15](../docs/vision/2026-11-17-tethys-vision-v0.1.md#15-mountain-and-alpine-landforms)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V15.001 | Mountain ranges and massifs | committed | ENG-07, Phase 01.2 and 2.1 mountain-form scope; named subforms are not separate generators. |
| V15.002 | Peaks, summits, and pyramidal horns | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V15.003 | Ridges, ridgelines, and spurs | committed | ENG-07, Phase 01.2 and 2.1 mountain-form scope; named subforms are not separate generators. |
| V15.004 | Saddles, cols, passes, notches, and gaps | committed | User decision 2026-11-28 (ROADMAP Phase 02.7 scope and its passes criterion; the "routes exist" rule in Phase 02.4): every belt must be crossable, for trains and airships. Phase 02.7 supplies saddles and low gaps from belt segmentation; Phase 3 incision finishes them. Boundary: cols, notches and gaps as named subforms are not separate generators. |
| V15.005 | Arêtes and narrow alpine ridges | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V15.006 | Mountain shoulders and foothills | committed | ENG-07, Phase 01.2 and 2.1 mountain-form scope; named subforms are not separate generators. |
| V15.007 | V-shaped and U-shaped valleys | committed | WAT-02 Phase 3 incision and WAT-07 Phase 4 glacial carving. |
| V15.008 | Hanging valleys | committed | WAT-02 Phase 3 incision and WAT-07 Phase 4 glacial carving. |
| V15.009 | Interlocking and truncated spurs | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V15.010 | Cliffs, escarpments, and rock faces | committed | GEO-01/02 hardness and rock layering, Phases 3/5; no universal cliff-family catalogue. |
| V15.011 | Scree slopes and talus cones | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V15.012 | Alpine basins | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V15.013 | Mountain piedmonts | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V15.014 | Rock glaciers | deferred | Deferred periglacial family. |
| V15.015 | Avalanches and debris-flow corridors | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |

### V16 Plateau and Erosional Landforms

[Vision §16](../docs/vision/2026-11-17-tethys-vision-v0.1.md#16-plateau-and-erosional-landforms)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V16.001 | Plateaus and tablelands | committed | Plateau decision, user decision 2026-11-26 (phases/02.2-finite-world/02.2-CONTEXT.md "Plateaus"): Phase 02.2 plans 02.2-06 (Colorado-type) and 02.2-07 (Altiplano-type). Boundary: volcanic plateaus, tepuis, Tibet-type and flood-basalt plateaus stay deferred. |
| V16.002 | Dissected plateaus | committed | Plateau decision, user decision 2026-11-26 (phases/02.2-finite-world/02.2-CONTEXT.md "Plateaus"): plateau bases in Phase 02.2 plans 02.2-06 and 02.2-07; canyons cutting them are an explicit Phase 3 goal. |
| V16.003 | Mesas and buttes | deferred | DEC-D04 / PROJECT Long-term Direction. Since the plateau decision (user decision 2026-11-26 (phases/02.2-finite-world/02.2-CONTEXT.md "Plateaus")) the plateau bases they would erode from exist (Phase 02.2 plans 02.2-06 and 02.2-07) and canyons into them are a Phase 3 goal; mesas and buttes may emerge from that erosion but carry no acceptance, so the subtype stays deferred. |
| V16.004 | Tepuis | deferred | DEC-D04 / PROJECT Long-term Direction: plateau/canyon and other post-POC landform families; subtype mechanism and priority unset. |
| V16.005 | Cuestas and hogbacks | deferred | DEC-D04 / PROJECT Long-term Direction: plateau/canyon and other post-POC landform families; subtype mechanism and priority unset. |
| V16.006 | Structural benches | deferred | DEC-D04 / PROJECT Long-term Direction: plateau/canyon and other post-POC landform families; subtype mechanism and priority unset. |
| V16.007 | Escarpments | deferred | DEC-D04 / PROJECT Long-term Direction: plateau/canyon and other post-POC landform families; subtype mechanism and priority unset. |
| V16.008 | Peneplains and pediplains | deferred | DEC-D04 / PROJECT Long-term Direction: plateau/canyon and other post-POC landform families; subtype mechanism and priority unset. |
| V16.009 | Inselbergs | deferred | DEC-D04 / PROJECT Long-term Direction: plateau/canyon and other post-POC landform families; subtype mechanism and priority unset. |
| V16.010 | Bornhardts and tors | deferred | DEC-D04 / PROJECT Long-term Direction: plateau/canyon and other post-POC landform families; subtype mechanism and priority unset. |
| V16.011 | Badlands | deferred | DEC-D04 / PROJECT Long-term Direction: plateau/canyon and other post-POC landform families; subtype mechanism and priority unset. |
| V16.012 | Hoodoos and rock pinnacles | deferred | DEC-D04 / PROJECT Long-term Direction: plateau/canyon and other post-POC landform families; subtype mechanism and priority unset. |
| V16.013 | Natural arches | deferred | DEC-D04 / PROJECT Long-term Direction: plateau/canyon and other post-POC landform families; subtype mechanism and priority unset. |
| V16.014 | Rock shelters and overhangs | deferred | DEC-D04 / PROJECT Long-term Direction: plateau/canyon and other post-POC landform families; subtype mechanism and priority unset. |

### V17 Glacial Landforms

[Vision §17](../docs/vision/2026-11-17-tethys-vision-v0.1.md#17-glacial-landforms)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V17.001 | Valley glaciers | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.002 | Icefields and ice caps | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.003 | Piedmont glaciers | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.004 | Cirques and tarns | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.005 | Glacial horns and arêtes | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.006 | U-shaped troughs | committed | WAT-07, Phase 4 glacial-carving/flooding contract. |
| V17.007 | Hanging valleys | committed | WAT-07, Phase 4 glacial-carving/flooding contract. |
| V17.008 | Glacial overdeepenings | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.009 | Moraines: terminal, recessional, lateral, medial, and ground | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.010 | Drumlins | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.011 | Eskers | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.012 | Kames and kettles | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.013 | Glacial erratics | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.014 | Roches moutonnées | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.015 | Outwash plains | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.016 | Glacial lakes | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.017 | Fjords and skerries | committed | WAT-07, Phase 4 glacial-carving/flooding contract. |
| V17.018 | Nunataks | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V17.019 | Glaciomarine deltas | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |

### V18 Periglacial and Polar Landforms

[Vision §18](../docs/vision/2026-11-17-tethys-vision-v0.1.md#18-periglacial-and-polar-landforms)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V18.001 | Permafrost terrain | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: periglacial family; retained subtype, no later milestone assigned. |
| V18.002 | Thermokarst depressions | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: periglacial family; retained subtype, no later milestone assigned. |
| V18.003 | Thermokarst lakes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: periglacial family; retained subtype, no later milestone assigned. |
| V18.004 | Pingos | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: periglacial family; retained subtype, no later milestone assigned. |
| V18.005 | Ice-wedge polygons | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: periglacial family; retained subtype, no later milestone assigned. |
| V18.006 | Patterned ground | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: periglacial family; retained subtype, no later milestone assigned. |
| V18.007 | Stone circles and stripes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: periglacial family; retained subtype, no later milestone assigned. |
| V18.008 | Solifluction lobes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: periglacial family; retained subtype, no later milestone assigned. |
| V18.009 | Frost-heave features | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: periglacial family; retained subtype, no later milestone assigned. |
| V18.010 | Blockfields | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: periglacial family; retained subtype, no later milestone assigned. |
| V18.011 | Rock glaciers | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: periglacial family; retained subtype, no later milestone assigned. |
| V18.012 | Thaw slumps | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: periglacial family; retained subtype, no later milestone assigned. |

### V19 Deserts and Aeolian Geography

[Vision §19](../docs/vision/2026-11-17-tethys-vision-v0.1.md#19-deserts-and-aeolian-geography)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V19.001 | Regional desert landscapes: Ergs and dune seas | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.002 | Regional desert landscapes: Rocky deserts and hamadas | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.003 | Regional desert landscapes: Gravel plains and desert pavement | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.004 | Regional desert landscapes: Arid mountain basins | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.005 | Regional desert landscapes: Endorheic basins | committed | WAT-01 Phase 3 terminal lakes only; full arid water balance remains outside that commitment. |
| V19.006 | Regional desert landscapes: Playas and salars | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.007 | Regional desert landscapes: Badlands | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.008 | Regional desert landscapes: Pediments | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.009 | Regional desert landscapes: Alluvial fans and bajadas | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.010 | Wind-formed landforms: Barchan dunes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.011 | Wind-formed landforms: Transverse dunes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.012 | Wind-formed landforms: Longitudinal dunes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.013 | Wind-formed landforms: Parabolic dunes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.014 | Wind-formed landforms: Star dunes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.015 | Wind-formed landforms: Reversing dunes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.016 | Wind-formed landforms: Climbing dunes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.017 | Wind-formed landforms: Yardangs | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.018 | Wind-formed landforms: Deflation hollows | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.019 | Wind-formed landforms: Loess deposits | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.020 | Water-related desert features: Arroyos and washes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.021 | Water-related desert features: Ephemeral streams | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.022 | Water-related desert features: Slot canyons | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.023 | Water-related desert features: Flash-flood channels | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.024 | Water-related desert features: Alluvial fans | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.025 | Water-related desert features: Intermittent lakes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |
| V19.026 | Water-related desert features: Saline basins | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: arid/aeolian family; retained subtype, no later milestone assigned. |

### V20 Volcanic and Geothermal Landscapes

[Vision §20](../docs/vision/2026-11-17-tethys-vision-v0.1.md#20-volcanic-and-geothermal-landscapes)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V20.001 | Stratovolcanoes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.002 | Shield volcanoes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.003 | Cinder cones | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.004 | Lava domes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.005 | Calderas | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.006 | Craters and crater lakes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.007 | Maars and tuff rings | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.008 | Volcanic fields | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.009 | Volcanic mountain arcs | committed | Phase 01.2 arc setting, with Phase 2.1 deformation separated from volcanism; detailed volcanic construction is deferred. |
| V20.010 | Fissure vents | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.011 | Lava plateaus | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.012 | Lava flows and lava fields | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.013 | Lava tubes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.014 | Columnar basalt | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.015 | Volcanic necks | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.016 | Igneous dikes and sills | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.017 | Ignimbrite deposits | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.018 | Lahars and volcanic debris deposits | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.019 | Hot springs | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.020 | Fumaroles | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.021 | Geysers | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |
| V20.022 | Travertine terraces | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: volcanic family; retained subtype, no later milestone assigned. |

### V21 Karst and Subterranean Landscapes

[Vision §21](../docs/vision/2026-11-17-tethys-vision-v0.1.md#21-karst-and-subterranean-landscapes)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V21.001 | Sinkholes and dolines | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.002 | Cenotes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.003 | Uvalas and poljes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.004 | Tower karst | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.005 | Mogotes | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.006 | Cockpit karst | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.007 | Limestone pavements | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.008 | Karren | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.009 | Swallow holes and ponors | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.010 | Sinking streams | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.011 | Karst springs and resurgences | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.012 | Caverns and cave networks | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.013 | Underground rivers | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.014 | Collapse chambers | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.015 | Natural bridges | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |
| V21.016 | Speleothems | deferred | DEC-05/DEC-D04 and PROJECT Long-term Direction: karst and geology-aware cave family; retained subtype, no later milestone assigned. |

### V23 Major Coastal Morphologies

[Vision §23](../docs/vision/2026-11-17-tethys-vision-v0.1.md#23-major-coastal-morphologies)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V23.001 | Ria coast — Branching drowned river valleys | committed | WAT-05–07, Phase 4, at the level of drowning/carving/sediment-built coast outcomes; subtype physics is not prescribed. |
| V23.002 | Fjord coast — Deep, steep-sided glacial inlets | committed | WAT-05–07, Phase 4, at the level of drowning/carving/sediment-built coast outcomes; subtype physics is not prescribed. |
| V23.003 | Fjärd coast — Broader, shallower glacially influenced inlets | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V23.004 | Skerry coast — Dense networks of small rocky islands and channels | committed | WAT-05–07, Phase 4, at the level of drowning/carving/sediment-built coast outcomes; subtype physics is not prescribed. |
| V23.005 | Dalmatian coast — Parallel ridges, islands, and channels shaped by geological structure | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V23.006 | Tectonic coast — Coastline strongly influenced by faults, uplift, or subsidence | committed | Phase 01.2 tectonic base; detailed fault-coast morphology is not separately specified. |
| V23.007 | Volcanic coast — Lava cliffs, volcanic islands, and volcanic shorelines | deferred | Deferred volcanic/reef/karst/coastal-ecosystem family. |
| V23.008 | Deltaic coast — River-built coastal plains and branching channels | committed | WAT-05–07, Phase 4, at the level of drowning/carving/sediment-built coast outcomes; subtype physics is not prescribed. |
| V23.009 | Estuarine coast — Drowned or partially enclosed river-mouth environments | committed | WAT-05–07, Phase 4, at the level of drowning/carving/sediment-built coast outcomes; subtype physics is not prescribed. |
| V23.010 | Barrier-island coast — Offshore sediment barriers protecting lagoons | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V23.011 | Lagoonal coast — Shallow coastal basins partly separated from the sea | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V23.012 | Haff / Nehrung coast — Baltic-style lagoon and long-barrier systems | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V23.013 | Liman coast — Partly enclosed drowned river-mouth basins | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V23.014 | Wadden / tidal-flat coast — Extensive tidal flats and shallow tidal channels | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V23.015 | Rocky erosional coast — Headlands, cliffs, and wave-cut rock surfaces | committed | Beach/coast decision 2026-11-23: Phase 4 classifies each coast stretch (rocky or sandy, exposed or sheltered, pocket or open) from tectonic setting, river sediment and a wave-exposure index; Phase 5 builds the beach materials and block-scale smoothing. |
| V23.016 | Sandy depositional coast — Beaches, dune systems, spits, and sediment plains | committed | Beach/coast decision 2026-11-23: Phase 4 classifies each coast stretch (rocky or sandy, exposed or sheltered, pocket or open) from tectonic setting, river sediment and a wave-exposure index; Phase 5 builds the beach materials and block-scale smoothing. |
| V23.017 | Mangrove coast — Sheltered tropical and subtropical tidal forests | deferred | Deferred volcanic/reef/karst/coastal-ecosystem family. |
| V23.018 | Coral-reef coast — Shorelines influenced by coral reef structures | deferred | Deferred volcanic/reef/karst/coastal-ecosystem family. |
| V23.019 | Karst coast — Limestone cliffs, flooded caves, and dissolution-related inlets | deferred | Deferred volcanic/reef/karst/coastal-ecosystem family. |
| V23.020 | Ice-front coast — Coastal glaciers or ice-shelf margins | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |

### V24 Bays, Inlets, and Natural Harbors

[Vision §24](../docs/vision/2026-11-17-tethys-vision-v0.1.md#24-bays-inlets-and-natural-harbors)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V24.001 | Bays | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.002 | Gulfs | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.003 | Bights | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.004 | Coves | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.005 | Embayments | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.006 | Sounds | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.007 | Straits | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.008 | Narrows | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.009 | Channels | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.010 | Tidal inlets | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.011 | Firths | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.012 | Sea lochs | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.013 | Voes | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.014 | Calanques | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.015 | Limans | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.016 | Natural harbors | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.017 | Roadsteads | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V24.018 | Coastal lagoons | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |

### V25 Beaches and Coastal Deposition

[Vision §25](../docs/vision/2026-11-17-tethys-vision-v0.1.md#25-beaches-and-coastal-deposition)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V25.001 | Sandy beaches | committed | Beach/coast decision 2026-11-23: Phase 4 classifies each coast stretch (rocky or sandy, exposed or sheltered, pocket or open) from tectonic setting, river sediment and a wave-exposure index; Phase 5 builds the beach materials and block-scale smoothing. |
| V25.002 | Shingle beaches | committed | Beach/coast decision 2026-11-23: Phase 4 classifies each coast stretch (rocky or sandy, exposed or sheltered, pocket or open) from tectonic setting, river sediment and a wave-exposure index; Phase 5 builds the beach materials and block-scale smoothing. |
| V25.003 | Boulder and cobble beaches | committed | Beach/coast decision 2026-11-23: Phase 4 classifies each coast stretch (rocky or sandy, exposed or sheltered, pocket or open) from tectonic setting, river sediment and a wave-exposure index; Phase 5 builds the beach materials and block-scale smoothing. |
| V25.004 | Shell beaches | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V25.005 | Volcanic black-sand beaches | deferred | Deferred volcanic/coastal landform family. |
| V25.006 | Pocket beaches | committed | Beach/coast decision 2026-11-23: Phase 4 classifies each coast stretch (rocky or sandy, exposed or sheltered, pocket or open) from tectonic setting, river sediment and a wave-exposure index; Phase 5 builds the beach materials and block-scale smoothing. |
| V25.007 | Embayed beaches | committed | Beach/coast decision 2026-11-23: Phase 4 classifies each coast stretch (rocky or sandy, exposed or sheltered, pocket or open) from tectonic setting, river sediment and a wave-exposure index; Phase 5 builds the beach materials and block-scale smoothing. |
| V25.008 | Reflective beaches | committed | Beach/coast decision 2026-11-23: Phase 4 classifies each coast stretch (rocky or sandy, exposed or sheltered, pocket or open) from tectonic setting, river sediment and a wave-exposure index; Phase 5 builds the beach materials and block-scale smoothing. |
| V25.009 | Dissipative beaches | committed | Beach/coast decision 2026-11-23: Phase 4 classifies each coast stretch (rocky or sandy, exposed or sheltered, pocket or open) from tectonic setting, river sediment and a wave-exposure index; Phase 5 builds the beach materials and block-scale smoothing. |
| V25.010 | Barrier beaches | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V25.011 | Beach ridges | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V25.012 | Spits and hooked spits | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V25.013 | Baymouth bars | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V25.014 | Tombolos | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V25.015 | Cuspate forelands | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V25.016 | Barrier islands | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V25.017 | Tidal shoals | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V25.018 | Ebb- and flood-tidal deltas | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V25.019 | Washover fans | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |

### V26 Rocky Coastal Erosion

[Vision §26](../docs/vision/2026-11-17-tethys-vision-v0.1.md#26-rocky-coastal-erosion)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V26.001 | Sea cliffs and coastal bluffs | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V26.002 | Plunging cliffs | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V26.003 | Rocky headlands | committed | GEO-01/02 Phases 3/5: hard bands/headlands and layered materials; wave erosion not included. |
| V26.004 | Wave-cut notches | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V26.005 | Wave-cut platforms | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V26.006 | Marine terraces | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V26.007 | Raised beaches | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V26.008 | Sea caves | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V26.009 | Sea arches | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V26.010 | Sea stacks and stumps | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V26.011 | Blowholes | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V26.012 | Geos | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V26.013 | Surge channels | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V26.014 | Sea tunnels | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V26.015 | Intertidal rock pools | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |

### V27 Estuaries and Deltas

[Vision §27](../docs/vision/2026-11-17-tethys-vision-v0.1.md#27-estuaries-and-deltas)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V27.001 | Coastal-plain estuaries | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.002 | Bar-built estuaries | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.003 | Fjord estuaries | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.004 | Tectonic estuaries | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.005 | Delta-associated estuarine systems | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.006 | Dominant process types:: River-dominated | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.007 | Dominant process types:: Wave-dominated | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.008 | Dominant process types:: Tide-dominated | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.009 | Common morphological types:: Arcuate | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.010 | Common morphological types:: Bird's-foot / digitate | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.011 | Common morphological types:: Cuspate | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.012 | Common morphological types:: Lobate | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.013 | Common morphological types:: Bayhead | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.014 | Common morphological types:: Fan delta | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V27.015 | Common morphological types:: Gilbert-type | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |

### V28 Islands, Archipelagos, and Coral Reefs

[Vision §28](../docs/vision/2026-11-17-tethys-vision-v0.1.md#28-islands-archipelagos-and-coral-reefs)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V28.001 | Volcanic island arcs | committed | User decision 2026-11-29 (ROADMAP Phase 02.7 scope and its islands criterion): island arcs as continuous bodies of arc crust built by subduction in the physical engine. Boundary: single-volcano detail, atolls and reefs stay deferred (DEC-A16/DEC-D04); hotspot chains are V28.002 and stay deferred. |
| V28.002 | Hotspot island chains | deferred | DEC-A16/DEC-D04: open-ocean and volcanic/reef islands. |
| V28.003 | Continental archipelagos | committed | WAT-05/07 Phase 4 submerged coastal terrain and skerries; exact archipelago subtype selection is not prescribed. |
| V28.004 | Skerry archipelagos | committed | WAT-05/07 Phase 4 submerged coastal terrain and skerries; exact archipelago subtype selection is not prescribed. |
| V28.005 | Barrier-island chains | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V28.006 | Coral archipelagos | deferred | DEC-A16/DEC-D04: open-ocean and volcanic/reef islands. |
| V28.007 | Deltaic island networks | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V28.008 | Drowned-ridge archipelagos | committed | WAT-05/07 Phase 4 submerged coastal terrain and skerries; exact archipelago subtype selection is not prescribed. |
| V28.009 | Mid-size islands: rifted slivers and stranded terranes (added 2026-11-29 by user decision; not in the vision's list) | committed | User decision 2026-11-29 (ROADMAP Phase 02.7 scope and its islands criterion): islands of continental crust between a volcano and a small continent in size, roughly 100 to 1,000 km across. Boundary: produced by rifting and terrane transfer in the physical engine, never placed. |

### V29 Climate as a Geographic Consequence

[Vision §29](../docs/vision/2026-11-17-tethys-vision-v0.1.md#29-climate-as-a-geographic-consequence)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V29.001 | Latitude | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V29.002 | Elevation | committed | CLM-01, Phase 4. |
| V29.003 | Seasonal temperature | deferred | Seasonality in PROJECT Long-term Direction; no later milestone. |
| V29.004 | Prevailing winds | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V29.005 | Distance from oceans | committed | CLM-01, Phase 4. |
| V29.006 | Ocean-current influences | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V29.007 | Orographic precipitation | committed | CLM-01, Phase 4. |
| V29.008 | Rain shadows | committed | CLM-01, Phase 4. |
| V29.009 | Seasonal rainfall patterns | deferred | Seasonality in PROJECT Long-term Direction; no later milestone. |
| V29.010 | Snow accumulation and melting | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V29.011 | Evaporation | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V29.012 | Soil moisture | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V29.013 | Groundwater availability | deferred | Groundwater is deferred in PROJECT Long-term Direction; soil-water mechanisms still require a scope decision. |

### V30 Ecological Landscapes

[Vision §30](../docs/vision/2026-11-17-tethys-vision-v0.1.md#30-ecological-landscapes)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V30.001 | Polar and cold environments: Polar deserts | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.002 | Polar and cold environments: Arctic tundra | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.003 | Polar and cold environments: Alpine tundra | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.004 | Polar and cold environments: Subpolar wetlands | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.005 | Polar and cold environments: Boreal forests | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.006 | Polar and cold environments: Peatlands | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.007 | Temperate forests: Temperate rainforests | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.008 | Temperate forests: Mixed forests | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.009 | Temperate forests: Deciduous forests | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.010 | Temperate forests: Temperate conifer forests | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.011 | Temperate forests: Montane forests | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.012 | Temperate forests: Subalpine forests | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.013 | Grasslands and open landscapes: Tallgrass prairies | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.014 | Grasslands and open landscapes: Shortgrass prairies | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.015 | Grasslands and open landscapes: Pampas | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.016 | Grasslands and open landscapes: Patagonian steppe | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.017 | Grasslands and open landscapes: Alpine grasslands | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.018 | Grasslands and open landscapes: Flooded grasslands | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.019 | Tropical and subtropical environments: Tropical rainforests | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.020 | Tropical and subtropical environments: Tropical seasonal forests | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.021 | Tropical and subtropical environments: Cloud forests | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.022 | Tropical and subtropical environments: Tropical dry forests | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.023 | Tropical and subtropical environments: Savannas | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.024 | Tropical and subtropical environments: Mangrove forests | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.025 | Tropical and subtropical environments: Seasonally flooded forests | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.026 | Regional ecological analogues: Llanos | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.027 | Regional ecological analogues: Cerrado | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.028 | Regional ecological analogues: Caatinga | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.029 | Regional ecological analogues: Gran Chaco | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.030 | Regional ecological analogues: Yungas | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.031 | Regional ecological analogues: Páramo | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.032 | Regional ecological analogues: Puna | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.033 | Regional ecological analogues: Atlantic Forest | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.034 | Regional ecological analogues: Amazonian terra firme | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.035 | Regional ecological analogues: Amazonian várzea | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.036 | Regional ecological analogues: Amazonian igapó | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.037 | Arid environments: Hot desert | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.038 | Arid environments: Cold desert | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.039 | Arid environments: Semiarid steppe | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.040 | Arid environments: Chaparral and matorral | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.041 | Arid environments: Xeric shrubland | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |
| V30.042 | Arid environments: Salt-flat ecosystems | undecided | CLM/BIO commit simulation-driven biome selection; this exact ecological archetype is not promised. Wetland/coastal ecosystem systems are broad deferred directions. |

### V32 Why the Americas?

[Vision §32](../docs/vision/2026-11-17-tethys-vision-v0.1.md#32-why-the-americas)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V32.001 | Arctic Alaska — Permafrost, tundra, braided drainage, low-relief polar terrain | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.002 | Brooks Range — Folded mountain belts and glacially modified valleys | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.003 | Alaska Range — High-relief alpine mountains and major glaciers | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.004 | Aleutian Islands — Volcanic island arcs and maritime volcanic terrain | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.005 | Pacific Northwest — Coastal mountains, temperate rainforests, glaciation | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.006 | Canadian Shield — Ancient bedrock, dense lake networks, postglacial terrain | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.007 | Canadian Prairies — Extensive plains, glacial deposits, prairie wetlands | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.008 | Rocky Mountains — Major continental mountain systems and drainage divides | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.009 | Appalachians — Ancient folded and heavily eroded mountains | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.010 | Colorado Plateau — Sedimentary plateaus, deep canyons, mesas, buttes | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.011 | Basin and Range — Fault-block mountains and enclosed desert basins | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.012 | Great Plains — Continental low-relief landscapes and river networks | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.013 | Mississippi Valley — Major alluvial floodplains, oxbows, wetlands, levees | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.014 | Everglades — Very low-gradient hydrology, wetlands, coastal ecosystems | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.015 | Sierra Madre — Rugged mountain belts, large canyons, regional rain shadows | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.016 | Mexican Altiplano — Elevated inland basins and arid plateaus | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.017 | Yucatán Peninsula — Limestone karst, cenotes, underground drainage | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.018 | Central America — Volcanic arcs, tropical highlands, cloud forests | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.019 | Guiana Highlands — Ancient uplands, tepuis, waterfalls, tropical forests | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.020 | Amazon Basin — Vast low-gradient rivers, floodplains, rainforest | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.021 | Northern Andes — Multiple cordilleras and deep intermontane valleys | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.022 | Central Andes — Extremely high mountains, volcanic terrain, glacial features | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.023 | Altiplano — High-elevation basins, salars, saline lakes | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.024 | Atacama — Hyperarid desert processes, enclosed drainage, coastal deserts | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.025 | Brazilian Highlands — Ancient dissected plateaus and escarpments | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.026 | Pantanal — Vast seasonal wetland and flood basin | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.027 | Gran Chaco — Dry forests, low-relief plains, seasonal wetlands | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.028 | Pampas — Extensive temperate grasslands and low-gradient rivers | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.029 | Patagonia — Cold steppe, glacial valleys, high plateaus | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.030 | Southern Andes — Glaciated mountains, icefields, temperate rainforest | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.031 | Chilean Fjordlands — Deep marine glacial troughs and rocky archipelagos | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |
| V32.032 | Tierra del Fuego — Subpolar mountains, wetlands, forests, glacial coastlines | committed | PROJECT vision: geographic reference only, never a promise to reproduce this real region or deliver each listed landform in the POC. |

### V34 Possible Geographic Data Layers

[Vision §34](../docs/vision/2026-11-17-tethys-vision-v0.1.md#34-possible-geographic-data-layers)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V34.001 | Continental geometry — Landmasses, ocean basins, shelves | committed | ENG/GEO/CLM/WAT and VWR-01–04 cover the relevant POC fields; broader meanings do not add new processes. |
| V34.002 | Tectonic provinces — Plate structures and tectonic setting | committed | ENG/GEO/CLM/WAT and VWR-01–04 cover the relevant POC fields; broader meanings do not add new processes. |
| V34.003 | Geological history — Approximate uplift, subsidence, glaciation, volcanic history | deferred | Tectonic memory and the POC glacial/sea-level sequence are covered; this broader history layer is deferred. |
| V34.004 | Lithology — Rock types and material properties | committed | ENG/GEO/CLM/WAT and VWR-01–04 cover the relevant POC fields; broader meanings do not add new processes. |
| V34.005 | Elevation — Large-scale and regional topography | committed | ENG/GEO/CLM/WAT and VWR-01–04 cover the relevant POC fields; broader meanings do not add new processes. |
| V34.006 | Relief — Local ruggedness and valley depth | committed | ENG/GEO/CLM/WAT and VWR-01–04 cover the relevant POC fields; broader meanings do not add new processes. |
| V34.007 | Climate — Temperature, moisture, seasonal conditions | undecided | Mixed scope: CLM-01 commits temperature/moisture; seasonal conditions are explicitly deferred. The full combined layer is not committed. |
| V34.008 | Hydrology — Watersheds, flow direction, rivers, lakes | committed | ENG/GEO/CLM/WAT and VWR-01–04 cover the relevant POC fields; broader meanings do not add new processes. |
| V34.009 | Sediment — Depositional environments and sedimentary surfaces | committed | ENG/GEO/CLM/WAT and VWR-01–04 cover the relevant POC fields; broader meanings do not add new processes. |
| V34.010 | Geomorphology — Active or inherited landform classifications | undecided | Some POC climate/coast fields are planned; a general ecology/overlapping-landform classification layer is not specified. |
| V34.011 | Ecology — Vegetation potential, wetlands, soils | undecided | Some POC climate/coast fields are planned; a general ecology/overlapping-landform classification layer is not specified. |
| V34.012 | Geographic identity — Named or identifiable regions and geographic features | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |

### V35 Continental, Regional, and Local Generation

[Vision §35](../docs/vision/2026-11-17-tethys-vision-v0.1.md#35-continental-regional-and-local-generation)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V35.001 | Continental simulation: Continental distribution. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.002 | Continental simulation: Major tectonic structures. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.003 | Continental simulation: Mountain belts. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.004 | Continental simulation: Large sedimentary basins. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.005 | Continental simulation: Climate patterns. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.006 | Continental simulation: Principal watersheds. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.007 | Regional simulation: Mountain ridges. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.008 | Regional simulation: Glacial troughs. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.009 | Regional simulation: River valleys. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.010 | Regional simulation: Lakes. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.011 | Regional simulation: Escarpments. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.012 | Regional simulation: Delta networks. | undecided | WAT-06 commits sediment-built deltas; distributary-network topology has no explicit requirement. |
| V35.013 | Regional simulation: Dune fields. | deferred | Deferred landform family. |
| V35.014 | Regional simulation: Karst areas. | deferred | Deferred landform family. |
| V35.015 | Local terrain generation: Detailed cliff geometry. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.016 | Local terrain generation: Rock outcrops. | undecided | Minecraft surface/feature integration exists in scope; a dedicated process for this local feature is unspecified. |
| V35.017 | Local terrain generation: Riverbanks. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.018 | Local terrain generation: Small streams. | undecided | Minecraft surface/feature integration exists in scope; a dedicated process for this local feature is unspecified. |
| V35.019 | Local terrain generation: Cave entrances. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.020 | Local terrain generation: Surface sediment. | committed | Existing POC stage/column responsibilities; specialized variants follow their catalogue dispositions, not an extra generator requirement. |
| V35.021 | Local terrain generation: Soil layers. | undecided | Minecraft surface/feature integration exists in scope; a dedicated process for this local feature is unspecified. |
| V35.022 | Local terrain generation: Individual vegetation features. | undecided | Minecraft surface/feature integration exists in scope; a dedicated process for this local feature is unspecified. |

### V36 Geographic Persistence and Determinism

[Vision §36](../docs/vision/2026-11-17-tethys-vision-v0.1.md#36-geographic-persistence-and-determinism)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V36.001 | Deterministic generation. | committed | ENG-01–05/08 and COL-02 persistence/determinism; cross-update migration is not promised by versioning. |
| V36.002 | Seed-stable geographic identities. | committed | ENG-01–05/08 and COL-02 persistence/determinism; cross-update migration is not promised by versioning. |
| V36.003 | Reproducible simulation outputs. | committed | ENG-01–05/08 and COL-02 persistence/determinism; cross-update migration is not promised by versioning. |
| V36.004 | Consistent terrain across regions. | committed | ENG-01–05/08 and COL-02 persistence/determinism; cross-update migration is not promised by versioning. |
| V36.005 | Persistent world-generation metadata. | committed | ENG-01–05/08 and COL-02 persistence/determinism; cross-update migration is not promised by versioning. |
| V36.006 | Versioned simulation parameters. | committed | ENG-01–05/08 and COL-02 persistence/determinism; cross-update migration is not promised by versioning. |
| V36.007 | Efficient caching of expensive results. | committed | ENG-01–05/08 and COL-02 persistence/determinism; cross-update migration is not promised by versioning. |
| V36.008 | Safe parallel processing. | committed | ENG-01–05/08 and COL-02 persistence/determinism; cross-update migration is not promised by versioning. |

### V37 Minecraft as a Consumer of Geography

[Vision §37](../docs/vision/2026-11-17-tethys-vision-v0.1.md#37-minecraft-as-a-consumer-of-geography)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V37.001 | Block terrain. | committed | COL/GEO/BIO and Phase 5 vanilla-style caves/features. Geology-driven custom caves/ecology remain deferred or undecided. |
| V37.002 | Biome placement. | committed | COL/GEO/BIO and Phase 5 vanilla-style caves/features. Geology-driven custom caves/ecology remain deferred or undecided. |
| V37.003 | Rock and sediment layers. | committed | COL/GEO/BIO and Phase 5 vanilla-style caves/features. Geology-driven custom caves/ecology remain deferred or undecided. |
| V37.004 | Caves and underground features. | committed | COL/GEO/BIO and Phase 5 vanilla-style caves/features. Geology-driven custom caves/ecology remain deferred or undecided. |
| V37.005 | Water bodies. | committed | COL/GEO/BIO and Phase 5 vanilla-style caves/features. Geology-driven custom caves/ecology remain deferred or undecided. |
| V37.006 | Vegetation. | committed | COL/GEO/BIO and Phase 5 vanilla-style caves/features. Geology-driven custom caves/ecology remain deferred or undecided. |
| V37.007 | World decorations. | committed | COL/GEO/BIO and Phase 5 vanilla-style caves/features. Geology-driven custom caves/ecology remain deferred or undecided. |
| V37.008 | Structure-placement context. | deferred | DEC-D01: structure placement/terrain adaptation compatibility. |

### V39 Exploration Should Feel Geographical

[Vision §39](../docs/vision/2026-11-17-tethys-vision-v0.1.md#39-exploration-should-feel-geographical)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V39.001 | Possible Exploration Experiences: Follow a river from an alpine lake to a distant estuary. | undecided | Exploration aspiration, not an acceptance test for this exact journey; Scene A/C subset is committed separately. |
| V39.002 | Possible Exploration Experiences: Navigate a large branching delta. | undecided | Exploration aspiration, not an acceptance test for this exact journey; Scene A/C subset is committed separately. |
| V39.003 | Possible Exploration Experiences: Discover a sheltered natural harbor within a rugged fjord coastline. | undecided | Exploration aspiration, not an acceptance test for this exact journey; Scene A/C subset is committed separately. |
| V39.004 | Possible Exploration Experiences: Cross an extensive desert basin before reaching a mountain range. | deferred | Experience depends on the named deferred landform family. |
| V39.005 | Possible Exploration Experiences: Explore a massive karst landscape with interconnected caves. | deferred | Experience depends on the named deferred landform family. |
| V39.006 | Possible Exploration Experiences: Traverse a northern region filled with glacial lakes and exposed bedrock. | undecided | Exploration aspiration, not an acceptance test for this exact journey; Scene A/C subset is committed separately. |
| V39.007 | Possible Exploration Experiences: Encounter an isolated tepui rising above tropical forest. | deferred | Experience depends on the named deferred landform family. |
| V39.008 | Possible Exploration Experiences: Follow a mountain pass into a rain-shadow steppe. | undecided | Exploration aspiration, not an acceptance test for this exact journey; Scene A/C subset is committed separately. |
| V39.009 | Possible Exploration Experiences: Explore a chain of volcanic islands. | deferred | Experience depends on the named deferred landform family. |
| V39.010 | Possible Exploration Experiences: Travel from a broad prairie into the foothills of an ancient mountain belt. | undecided | Exploration aspiration, not an acceptance test for this exact journey; Scene A/C subset is committed separately. |

### V40 Beauty and Playability Matter

[Vision §40](../docs/vision/2026-11-17-tethys-vision-v0.1.md#40-beauty-and-playability-matter)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V40.001 | Scale and elevation. | committed | PROJECT beauty/playability principle and human POC sign-off; no additional quantitative gameplay requirement. |
| V40.002 | Accessibility. | committed | PROJECT beauty/playability principle and human POC sign-off; no additional quantitative gameplay requirement. |
| V40.003 | Flat land and rugged land. | committed | PROJECT beauty/playability principle and human POC sign-off; no additional quantitative gameplay requirement. |
| V40.004 | Navigable waterways. | committed | PROJECT beauty/playability principle and human POC sign-off; no additional quantitative gameplay requirement. |
| V40.005 | Sheltered and exposed environments. | committed | PROJECT beauty/playability principle and human POC sign-off; no additional quantitative gameplay requirement. |
| V40.006 | Natural viewpoints. | committed | PROJECT beauty/playability principle and human POC sign-off; no additional quantitative gameplay requirement. |
| V40.007 | Caves and underground exploration. | committed | PROJECT beauty/playability principle and human POC sign-off; no additional quantitative gameplay requirement. |
| V40.008 | Settlement locations. | committed | PROJECT beauty/playability principle and human POC sign-off; no additional quantitative gameplay requirement. |
| V40.009 | Transportation routes. | committed | PROJECT beauty/playability principle and human POC sign-off; no additional quantitative gameplay requirement. |

### V41 Possible Simulation Approaches

[Vision §41](../docs/vision/2026-11-17-tethys-vision-v0.1.md#41-possible-simulation-approaches)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V41.001 | Tectonic generation: Voronoi-derived plates. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.002 | Tectonic generation: Irregular graph-based plate systems. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.003 | Tectonic generation: Procedural crust deformation. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.004 | Tectonic generation: Simplified plate-motion simulations. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.005 | Tectonic generation: Precomputed geological provinces. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.006 | Terrain formation: Process-informed heightfields. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.007 | Terrain formation: Structural mountain synthesis. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.008 | Terrain formation: Erosion equations. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.009 | Terrain formation: Hydraulic and thermal erosion. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.010 | Terrain formation: Glacial carving models. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.011 | Terrain formation: Sediment transport approximations. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.012 | Terrain formation: Specialized landform generators. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.013 | Hydrology: Flow-direction and accumulation models. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.014 | Hydrology: Watershed graphs. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.015 | Hydrology: Depression handling. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.016 | Hydrology: Lake outlet analysis. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.017 | Hydrology: Closed-basin water balance. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.018 | Hydrology: River profile optimization. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.019 | Hydrology: Sediment-aware channel formation. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.020 | Climate: Latitude-based initial conditions. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.021 | Climate: Orographic precipitation. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.022 | Climate: Simplified atmospheric moisture transport. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.023 | Climate: Seasonal temperature and rainfall. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.024 | Climate: Rain-shadow modeling. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.025 | Climate: Ocean influence. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.026 | Climate: Paleoclimate approximations. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.027 | Terrain realization: Multiresolution heightfields. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.028 | Terrain realization: Three-dimensional density functions. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.029 | Terrain realization: Signed-distance functions. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.030 | Terrain realization: Regional terrain tiles. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.031 | Terrain realization: Procedural local details. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |
| V41.032 | Terrain realization: Geology-driven material placement. | undecided | Candidate technique, not a requirement to implement every alternative. Selected POC mechanisms are recorded in PROJECT and the phase plans. |

### V42 Potential Development Tools

[Vision §42](../docs/vision/2026-11-17-tethys-vision-v0.1.md#42-potential-development-tools)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V42.001 | Continental outlines. | committed | VWR stage/layer inspection covers POC fields as their owning stages arrive; no extra simulation promised by the overlay. |
| V42.002 | Tectonic boundaries. | committed | VWR stage/layer inspection covers POC fields as their owning stages arrive; no extra simulation promised by the overlay. |
| V42.003 | Mountain and basin regions. | committed | VWR stage/layer inspection covers POC fields as their owning stages arrive; no extra simulation promised by the overlay. |
| V42.004 | Elevation and slope. | committed | VWR stage/layer inspection covers POC fields as their owning stages arrive; no extra simulation promised by the overlay. |
| V42.005 | Geological age. | committed | VWR stage/layer inspection covers POC fields as their owning stages arrive; no extra simulation promised by the overlay. |
| V42.006 | Rock composition. | committed | VWR stage/layer inspection covers POC fields as their owning stages arrive; no extra simulation promised by the overlay. |
| V42.007 | Temperature. | committed | VWR stage/layer inspection covers POC fields as their owning stages arrive; no extra simulation promised by the overlay. |
| V42.008 | Precipitation. | committed | VWR stage/layer inspection covers POC fields as their owning stages arrive; no extra simulation promised by the overlay. |
| V42.009 | Drainage basins. | committed | VWR stage/layer inspection covers POC fields as their owning stages arrive; no extra simulation promised by the overlay. |
| V42.010 | River networks. | committed | VWR stage/layer inspection covers POC fields as their owning stages arrive; no extra simulation promised by the overlay. |
| V42.011 | Lakes. | committed | VWR stage/layer inspection covers POC fields as their owning stages arrive; no extra simulation promised by the overlay. |
| V42.012 | Glacial history. | undecided | WAT-07/VWR cover viewing the carving/flooding stages; a dedicated historical-glaciation layer is not specified. |
| V42.013 | Geomorphological regions. | undecided | General ecosystem/landform classification overlays await definition of those systems. |
| V42.014 | Ecosystems and biome classifications. | undecided | General ecosystem/landform classification overlays await definition of those systems. |

### V45 Performance and Memory

[Vision §45](../docs/vision/2026-11-17-tethys-vision-v0.1.md#45-performance-and-memory)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V45.001 | Coarse continental simulation. | committed | ENG-01–02, COL-02, PERF-01–02; on-demand first use is covered, background prefetch is deferred. |
| V45.002 | Regional refinement. | undecided | Performance strategy option; no universal regional-refinement/cache policy selected. |
| V45.003 | On-demand computation. | committed | ENG-01–02, COL-02, PERF-01–02; on-demand first use is covered, background prefetch is deferred. |
| V45.004 | Persisted intermediate results. | committed | ENG-01–02, COL-02, PERF-01–02; on-demand first use is covered, background prefetch is deferred. |
| V45.005 | Efficient data structures. | committed | ENG-01–02, COL-02, PERF-01–02; on-demand first use is covered, background prefetch is deferred. |
| V45.006 | Multiresolution data. | undecided | Performance strategy option; no universal regional-refinement/cache policy selected. |
| V45.007 | Cached regional landforms. | undecided | Performance strategy option; no universal regional-refinement/cache policy selected. |

### V46 Seamless World Generation

[Vision §46](../docs/vision/2026-11-17-tethys-vision-v0.1.md#46-seamless-world-generation)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V46.001 | Rivers. | committed | ENG-05, WAT-04 and COL/CHK integration continuity for the corresponding POC systems. |
| V46.002 | Lakes. | committed | ENG-05, WAT-04 and COL/CHK integration continuity for the corresponding POC systems. |
| V46.003 | Glacial valleys. | committed | ENG-05, WAT-04 and COL/CHK integration continuity for the corresponding POC systems. |
| V46.004 | Mountain ridges. | committed | ENG-05, WAT-04 and COL/CHK integration continuity for the corresponding POC systems. |
| V46.005 | Cave systems. | committed | Phase 5 vanilla-style caves; custom geological cave topology is deferred. |
| V46.006 | Geological strata. | committed | ENG-05, WAT-04 and COL/CHK integration continuity for the corresponding POC systems. |
| V46.007 | Regional erosion. | committed | ENG-05, WAT-04 and COL/CHK integration continuity for the corresponding POC systems. |
| V46.008 | Deltas and coastlines. | committed | ENG-05, WAT-04 and COL/CHK integration continuity for the corresponding POC systems. |

### V48 Mod Compatibility

[Vision §48](../docs/vision/2026-11-17-tethys-vision-v0.1.md#48-mod-compatibility)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V48.001 | How should Tethys interact with vanilla terrain settings? | undecided | Compatibility question; existing answers are in PROJECT. Full compatibility/API work is deferred, and this question is not a new requirement. |
| V48.002 | Which existing worldgen systems should remain usable? | undecided | Compatibility question; existing answers are in PROJECT. Full compatibility/API work is deferred, and this question is not a new requirement. |
| V48.003 | How should biome mods contribute vegetation? | undecided | Compatibility question; existing answers are in PROJECT. Full compatibility/API work is deferred, and this question is not a new requirement. |
| V48.004 | Can cave and structure mods operate without conflicts? | undecided | Compatibility question; existing answers are in PROJECT. Full compatibility/API work is deferred, and this question is not a new requirement. |
| V48.005 | Should Tethys provide a separate world preset? | undecided | Compatibility question; existing answers are in PROJECT. Full compatibility/API work is deferred, and this question is not a new requirement. |
| V48.006 | How should terrain generation behave across mod updates? | undecided | Compatibility question; existing answers are in PROJECT. Full compatibility/API work is deferred, and this question is not a new requirement. |
| V48.007 | Could geographic information be exposed through an API for other mods? | undecided | Compatibility question; existing answers are in PROJECT. Full compatibility/API work is deferred, and this question is not a new requirement. |

### V49 Early Exploration — The Continental Atlas

[Vision §49](../docs/vision/2026-11-17-tethys-vision-v0.1.md#49-early-exploration--the-continental-atlas)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V49.001 | Seed-based landmasses. | committed | ENG-01–07, Phase 01.2, VWR-01–04 continental foundation. |
| V49.002 | Major tectonic regions. | committed | ENG-01–07, Phase 01.2, VWR-01–04 continental foundation. |
| V49.003 | Coherent mountain belts. | committed | ENG-01–07, Phase 01.2, VWR-01–04 continental foundation. |
| V49.004 | Broad plains and basins. | committed | ENG-01–07, Phase 01.2, VWR-01–04 continental foundation. |
| V49.005 | Basic elevation. | committed | ENG-01–07, Phase 01.2, VWR-01–04 continental foundation. |
| V49.006 | Continental geography visualization. | committed | ENG-01–07, Phase 01.2, VWR-01–04 continental foundation. |

### V50 The Living Landscape — Climate and Water

[Vision §50](../docs/vision/2026-11-17-tethys-vision-v0.1.md#50-the-living-landscape--climate-and-water)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V50.001 | Climate fields. | committed | GEO/WAT Phase 3 and CLM Phase 4 POC scope. |
| V50.002 | Drainage basins. | committed | GEO/WAT Phase 3 and CLM Phase 4 POC scope. |
| V50.003 | Major river systems. | committed | GEO/WAT Phase 3 and CLM Phase 4 POC scope. |
| V50.004 | Lakes. | committed | GEO/WAT Phase 3 and CLM Phase 4 POC scope. |
| V50.005 | Rain shadows. | committed | GEO/WAT Phase 3 and CLM Phase 4 POC scope. |
| V50.006 | Closed basins. | committed | GEO/WAT Phase 3 and CLM Phase 4 POC scope. |
| V50.007 | Initial geomorphic evolution. | committed | GEO/WAT Phase 3 and CLM Phase 4 POC scope. |

### V51 The Geological World — Regional Landforms

[Vision §51](../docs/vision/2026-11-17-tethys-vision-v0.1.md#51-the-geological-world--regional-landforms)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V51.001 | Glacial terrain. | committed | WAT-07 carving subset; full glacial catalogue remains undecided. |
| V51.002 | Sedimentary plateaus. | deferred | Explicit post-POC landform families. |
| V51.003 | Volcanic regions. | deferred | Explicit post-POC landform families. |
| V51.004 | Arid erosion. | deferred | Explicit post-POC landform families. |
| V51.005 | Karst. | deferred | Explicit post-POC landform families. |
| V51.006 | Coastal morphology. | undecided | Broad mixed objective: POC geology/coastal/delta subsets are committed, while wetlands and other extensions are deferred. No blanket commitment. |
| V51.007 | Deltas and wetlands. | undecided | Broad mixed objective: POC geology/coastal/delta subsets are committed, while wetlands and other extensions are deferred. No blanket commitment. |
| V51.008 | More advanced geology. | undecided | Broad mixed objective: POC geology/coastal/delta subsets are committed, while wetlands and other extensions are deferred. No blanket commitment. |

### V52 Minecraft Integration

[Vision §52](../docs/vision/2026-11-17-tethys-vision-v0.1.md#52-minecraft-integration)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V52.001 | Height and density sampling. | undecided | COL-01 commits height/column sampling; a general three-dimensional density realization is not selected by this combined item. |
| V52.002 | Biome placement. | committed | COL/GEO/BIO and Phase 5 integration; custom caves and ecological simulation are not implied. |
| V52.003 | Cave formation. | committed | COL/GEO/BIO and Phase 5 integration; custom caves and ecological simulation are not implied. |
| V52.004 | Surface materials. | committed | COL/GEO/BIO and Phase 5 integration; custom caves and ecological simulation are not implied. |
| V52.005 | Water bodies. | committed | COL/GEO/BIO and Phase 5 integration; custom caves and ecological simulation are not implied. |
| V52.006 | Vegetation. | committed | COL/GEO/BIO and Phase 5 integration; custom caves and ecological simulation are not implied. |
| V52.007 | Structure compatibility. | deferred | DEC-D01 structure compatibility. |
| V52.008 | Seed and world persistence. | committed | COL/GEO/BIO and Phase 5 integration; custom caves and ecological simulation are not implied. |

### V53 Refinement and Expansion

[Vision §53](../docs/vision/2026-11-17-tethys-vision-v0.1.md#53-refinement-and-expansion)

| ID | Original item | Status | Existing destination or boundary |
|---|---|---|---|
| V53.001 | More sophisticated ecological regions. | deferred | PROJECT Long-term Direction / DEC-D04; future direction only, no later milestone. |
| V53.002 | Detailed coastal ecosystems. | deferred | PROJECT Long-term Direction / DEC-D04; future direction only, no later milestone. |
| V53.003 | Continental shelves and underwater geography. | deferred | PROJECT Long-term Direction / DEC-D04; future direction only, no later milestone. |
| V53.004 | Geological map visualization. | committed | VWR-01–04 with GEO-01 fields; a separate polished map product is unspecified. |
| V53.005 | Geographic navigation tools. | undecided | No explicit deliverable or disposition for this exact item; retain for a future scope decision. |
| V53.006 | Compatibility APIs. | deferred | PROJECT Long-term Direction / DEC-D04; future direction only, no later milestone. |
| V53.007 | Far-terrain rendering. | deferred | PROJECT Long-term Direction / DEC-D04; future direction only, no later milestone. |
| V53.008 | Configurable planetary properties. | deferred | PROJECT Long-term Direction / DEC-D04; future direction only, no later milestone. |
| V53.009 | Additional landform families. | deferred | PROJECT Long-term Direction / DEC-D04; future direction only, no later milestone. |
| V53.010 | More advanced environmental simulations. | deferred | PROJECT Long-term Direction / DEC-D04; future direction only, no later milestone. |

## Open questions retained from the vision

These are **undecided at their full visionary breadth**. Existing POC choices (finite isolated domains, climate band, layered rocks, biome route, first-use cache, version pinning and shared columns) bound implementation today; the presence of a question here does not reopen those decisions or require a new decision before continuing authorized work.

| ID | Original question | Status | Boundary |
|---|---|---|---|
| Q01 | Scientific Scope: How physically realistic should the geological model become? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q02 | Scientific Scope: Would a simplified geological-history system capture enough of Earth's characteristic geography, or would some features require more explicit simulation? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q03 | Scientific Scope: How should the engine distinguish geological history from present-day environmental conditions? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q04 | Continental Generation: Should worlds have one large primary continent, several major continents, extensive archipelagos, or variable configurations? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q05 | Continental Generation: Should the geographic atlas be finite, effectively unbounded, or organized into larger planetary regions? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q06 | Continental Generation: How much variation should exist between seeds? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q07 | Geographic Detail: How many landforms should be explicitly represented as classified features? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q08 | Geographic Detail: Which landforms should emerge naturally from shared physical models? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q09 | Geographic Detail: Which require specialized procedural construction? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q10 | Geographic Detail: How should overlapping landforms be represented? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q11 | Hydrology: Should rivers be computed entirely from the elevation model? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q12 | Hydrology: Should regional watershed systems influence terrain formation from the beginning? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q13 | Hydrology: How should lakes, wetlands, groundwater, and seasonal rivers interact? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q14 | Climate and Ecosystems: How sophisticated should the climate model be? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q15 | Climate and Ecosystems: Should Tethys simulate environmental seasonality for worldgen purposes? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q16 | Climate and Ecosystems: How should ecological regions map onto vanilla and modded Minecraft biomes? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q17 | Technical Architecture: How much of the world should be precomputed? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q18 | Technical Architecture: Would multiresolution geographic tiles provide a good balance of performance and accuracy? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q19 | Technical Architecture: How should geographic data be persisted and versioned? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q20 | Technical Architecture: What should be exposed through a potential modding API? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q21 | Player Experience: How much geographic compression is appropriate? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q22 | Player Experience: Should the world emphasize spectacular landscapes, representative natural proportions, or a balance? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q23 | Player Experience: What makes a landscape feel both realistic and enjoyable in Minecraft? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |
| Q24 | Player Experience: How can geological complexity create better exploration rather than simply more complicated terrain? | undecided | Preserve the full question; current POC answers remain governed by PROJECT and existing plans. |

## Principles and long-term ambition

The eight principles in vision XVII remain **committed guiding principles** (PROJECT mirrors them): geographical coherence; terrain with a process explanation; interconnected geography; geological history; plausible science with procedural creativity; local details inheriting larger context; beauty/exploration; extensibility. Vision XVIII and the closing thought restate those principles; they do not establish another deliverable or expand the POC. The seven-step fjord illustration in §3 is represented by P30/WAT-05/07 at the POC level; overdeepening, sills, exact ecosystems and the wider glacial catalogue retain their individual unassigned dispositions.

## Maintenance

1. Keep this register linked from ROADMAP and REQUIREMENTS. When scope changes, update the affected stable row and cite the actual user decision/requirement/phase. Add new IDs without renumbering old ones.
2. Promote deferred/undecided items only through an explicit scope decision and an updated milestone/requirement. Merely adding a row or a successful experiment is not promotion.
3. Keep implementation evidence in verification artifacts. Do not use committed status as a completion checkbox; do not overwrite unresolved human checks with a plan-complete claim.
4. When the vision changes, reconcile new/changed source bullets, table rows, prose proposals and open questions. Preserve removed items with their disposition and rationale rather than silently dropping them.
5. Before Phase 3 planning, reconcile its initial-height/fold/uplift contract against the existing Phase 2.1 KTD4. Before any 2.2 proposal, resolve the plateau/coast/island overlap with Phase 4 and the explicit POC exclusions. *Plateau part resolved 2026-11-26* by user decision 2026-11-26 (phases/02.2-finite-world/02.2-CONTEXT.md "Plateaus"): plateau bases in Phase 02.2 (plans 02.2-06 and 02.2-07), canyons into them a Phase 3 goal; Phase 3 planning must also take in the plateau layer and the history's `cover_thickness` as its flat-strata hand-off (02.2-PLATEAU-RESEARCH.md "What Phase 3 needs"). The coast and island overlap stays open.

No POC requirements, phase acceptance gates, completed statuses, or post-POC milestones were added by this register.
