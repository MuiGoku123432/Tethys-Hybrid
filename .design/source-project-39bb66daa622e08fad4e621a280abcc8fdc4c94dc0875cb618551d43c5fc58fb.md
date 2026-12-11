# Requirements: Tethys

**Defined:** 2026-11-18
**Core Value:** Geography first, terrain second: a seed becomes a whole continent whose coasts, rivers, lakes and climate are consequences of simulated processes, and what the viewer inspects is exactly what Minecraft builds.

## v1 Requirements

Scope of milestone v1.0 (the POC, DEC-05). Each maps to exactly one roadmap phase. Status of the underlying decision is in `.planning/PROJECT.md` (Decided versus Assumed); where a requirement rests on an Assumed mechanism, the mechanism is allowed to change inside its stage.

### Engine core

- [x] **ENG-01**: Developer can run the engine (Rust library plus `tethys` CLI) with `(seed, k)` and get per-continent map files in a versioned format; every map file, sidecar and report carries a schema version.
- [x] **ENG-02**: Every simulation stage declares named inputs and outputs and saves each output; stage parameters and inputs are hashed (blake3) so a run can restart from any stage and reuse cached upstream outputs; a new stage can be added without editing existing stages.
- [x] **ENG-03**: The engine simulates in metres; no block heights or build-height constants appear in simulation stages (build height is a chunk-time setting).
- [x] **ENG-04**: Engine code follows the determinism discipline: no fast-math, pure-Rust `libm` for pow/exp/ln, fixed-order reductions, ordered maps for anything written to output, a pinned RNG algorithm, ties in height sorting broken by cell index.
- [x] **ENG-05**: The same `(seed, k)` produces byte-identical map files regardless of the order continents are generated, checked on a 3x3 grid of continents with shuffled visit orders.
- [x] **ENG-06**: Continents sit on a jittered grid keyed by `hash(seed, cellX, cellZ)`, each with its own size (roughly 4k-16k blocks), shape and climate band, closed so its drainage ends at its own coast, with ocean between neighbours.
- [x] **ENG-07**: A continent's relief (sea level, shelf and ocean floor, and its ranges) comes from an uplift model over a bounded domain; noise only perturbs detail and never decides where ranges are.
- [x] **ENG-08**: CI builds the engine for all six native targets and compares blake3 hashes of every stage output across them; the hashes match.

### Viewer and AI tooling

- [x] **VWR-01**: `tethys render --seed S --k K --stage X --layer Y --out dir/` writes a PNG with legend and scale burned in plus a JSON sidecar (layer, units, range, colour map, stage, seed, k, parameter hash, engine version); a generated `layers.json` gives every layer's name, units, meaning and valid range.
- [x] **VWR-02**: A native desktop viewer (`tethys-viewer`, egui/eframe, linking the engine and the shared `tethys-render` core the CLI uses) lets the user step through stages and layers and pan and zoom the continent map; every view is addressable: the viewer copies its agent URL (naming seed, k, stage, layer, render options and parameters) and the equivalent `tethys render` command, and `tethys serve` (axum, 127.0.0.1 only) answers those URLs with JSON for agents, plus PNG map and legend images.
- [x] **VWR-03**: Any scalar layer can be shown as a heat map with a legend (perceptual colour map for magnitudes, diverging for signed values), adjustable range, log scale for flow, and a hillshade base (sun from the NW at 45 degrees).
- [x] **VWR-04**: Clicking a cell shows that cell's values at every stage, as a table in the native viewer and as JSON from `tethys serve` `/cell` for agents; both come from one shared per-cell reader.
- [ ] **VWR-05**: The user can follow water downhill from any cell, drawn as an overlay on the map. On a river, the trace shows bed and water-surface elevations against downstream distance, with discharge available at each sample.
- [ ] **VWR-06**: The user can change a stage's parameters in the viewer, rerun from that stage, and compare before and after with a swipe.
- [ ] **VWR-07**: The viewer shows difference maps (run A minus run B) and check overlays (leaks, unreached rivers, determinism diffs as markers).
- [ ] **VWR-08**: `tethys report` writes `report.md` plus images of about 1024 px: per-layer stats (min, max, percentiles, histogram), feature inventories (rivers: count, length, discharge, mouths; lakes: area, level, outlet; coast: length and an indentation measure), and the counted checks with pass or fail and locations.
- [ ] **VWR-09**: `tethys diff runA runB` writes stat deltas, difference heat maps and changed-feature lists.
- [ ] **VWR-10**: A blocky Minecraft-style 3D view (vendored three.js, greedy-meshed voxel columns) offers continent zoom (16-32 blocks per voxel), region zoom (8 blocks) and block zoom (true 1:1 for about 512x512 blocks, driven by the same Rust column function the game uses), with water blocky at sea level and at each lake's own level, layer or material colouring, vertical exaggeration, sun angle and orbit or fly controls.
- [ ] **VWR-11**: Named 3D camera presets (for example "scene-A oblique from sea") are captured headlessly and included in reports.

### Geology

- [ ] **GEO-01**: Each region has a stratigraphic column (an ordered stack of rock types and thicknesses) with per-cell deformation (tilt or fold near ranges, offsets at faults); the hardness of the layer exposed at the surface is a map layer.
- [ ] **GEO-02**: At chunk time a block's material is the rock layer at depth (surface height minus y) mapped to Minecraft stone types, so cliffs, headlands and waterfalls show layering that matches the shape of the land.

### Water and landscape processes

- [ ] **WAT-01**: Drainage routing fills depressions to their lowest outlet and records each lake (id, level, outlet height); a closed basin keeps a terminal lake instead of being erased.
- [ ] **WAT-02**: Erosion is implicit stream-power on the bounded domain with the sea as base level; it uses the exposed layer's hardness and never erodes below a lake's water level.
- [ ] **WAT-03**: Extract a directed river network from drainage and record its mouths. Each river cell retains its downstream connection or endpoint, contributing area, discharge and channel width in physical units, plus bed and water-surface elevations in a common vertical datum. Channel width and depth (surface minus bed) can vary with discharge and local valley confinement. A channel narrower than a simulation cell retains its modeled width for block placement. Rivers cut into the existing land. The water surface stays level or falls downstream, shares one elevation at each confluence, meets a lake at its recorded level on entry and outflow, and meets the sea at sea level.
- [ ] **WAT-04**: After each height-changing stage, check every river for leaks and trace it to the sea or a lake. A lake with an active outlet routes onward, and a terminal lake in a closed basin is a valid endpoint. Report counts and locations for leaks, broken or cyclic routes, any downstream rise in water surface, a wet riverbed at or above its water surface, and mismatched water levels at confluences, lake connections or sea mouths. All counts must be zero. At junctions, account for incoming discharge and local runoff within a tolerance derived from the numerical precision. For a lake, include any modeled losses and change in storage over the same interval. Report the largest residual and its location.
- [ ] **WAT-05**: Sea-level change: the continent is eroded at a low stand, then sea level is raised so drowned valleys form rias, estuaries and archipelagos; drainage and coast labels are recomputed and rechecked.
- [ ] **WAT-06**: Sediment is carried and deposited so river mouths build deltas or fill estuaries.
- [ ] **WAT-07**: A glacial-carving pass reshapes cold, wet, high regions into U-shaped valleys with hanging valleys; sea-level rise then floods glaciated valleys into fjords with skerries.

### Climate and biomes

- [ ] **CLM-01**: Climate maps exist: temperature from the continent's climate band, elevation and ocean proximity; rainfall with orographic lift and rain shadow; humidity that includes river and lake moisture.
- [ ] **CLM-02**: Riparian corridors: humidity is raised in a band along rivers so dry regions get green river valleys.
- [ ] **CLM-03**: The engine writes maps of the six vanilla multi-noise parameters (temperature, humidity, continentalness, erosion, weirdness, depth) from the simulation; river corridors write "valley" values with width scaling with discharge (streams narrower than a vanilla biome cell stay in the surrounding biome); a minimal explicit override layer exists only where the vanilla table cannot express the answer (lakes, delta or estuary transitions, fjord walls).
- [x] **BIO-01**: Spike: a Tethys-fed `MultiNoiseBiomeSource` is tried in a pack with TerraBlender and Regions Unexplored; Regions Unexplored biomes appear with no per-biome mapping, or the failure is recorded and the explicit climate-to-biome mapping fallback is adopted. The outcome is recorded in PROJECT.md decisions.
- [ ] **BIO-02**: In game, biomes come from the continent's climate parameters: river biomes cover the simulated river corridors, no ocean biomes appear inland unless deliberately chosen, and Regions Unexplored biomes appear in a TerraBlender pack (through the route BIO-01 settled).

### Native bridge and Minecraft integration

- [x] **PKG-01**: Natives are packaged as Sable does: six targets ({mac, linux, windows} x {x86_64, aarch64}) cross-built in Docker on a pinned toolchain, shipped as one compressed archive inside the mod jar, extracted to a natives directory and loaded at startup; only the generating side (dedicated server or singleplayer) needs it, joining clients do not.
- [x] **PKG-02**: The JNI boundary (`jni` crate, a `long` handle plus primitive arrays) never lets a Rust panic crash the JVM: panics are caught at the boundary and surface as typed Java exceptions.
- [x] **COL-01**: One Rust column function returns, for any block column, the surface height, water level and materials; chunk fill and the viewer's block zoom call the same function; columns outside every continent are ocean.
- [x] **COL-02**: For each chunk the mod obtains the covering continent from the engine by `(seed, k)` (simulated on first need or loaded from saved map files; the data-residency choice is recorded) and fills the chunk from one batched JNI call returning per-column data; Java writes the blocks and base-height queries are answered from the same data.
- [x] **COL-03**: A custom dimension type gives a build top of about y 1024 and terrain rises to y 1024; metres map to build height as a chunk-time setting.
- [ ] **COL-04**: All water is placed explicitly (the sea, lakes at their own levels, rivers); no vanilla aquifers are used; carvers, features and lighting remain vanilla.
- [ ] **COL-05**: Chunk-time refinement along recorded river and coast vectors makes rivers, fjords, estuary channels and islets that are only a few cells wide render correctly at 1:1 blocks.
- [ ] **COL-06**: A water-safety mask keeps vanilla-style caves from forming within N blocks under sea, lake or river beds (N is a parameter).
- [ ] **COL-07**: Rivers flow in game. Each river column stores a flow direction and speed from the river network (along the channel toward its sea mouth, lake or terminal basin; faster on steeper reaches, slower toward the banks, damped in lakes, never zero on flat reaches). The mod applies it so boats, swimming players, mobs and items are carried downstream; waterfalls and cascades are placed where the river profile steepens (falling water for drops of more than one block). Flow particles are optional; a sloped water-surface renderer is a later option. (User, 2026-12-09, DEC-P25-33.)
- [ ] **CHK-01**: A block-level check over a generated area counts leaking river blocks and reports 0.
- [x] **FWG-01**: Creating a Tethys world in game opens the seed's finite world in the game process (created on first open, reopened from stored data after); the mod no longer opens per-continent tiles; a per-tile save is refused with the `tethys.error.old_save` message.
- [x] **FWG-02**: The world history fields regions read are persisted beside the broad files, so reopening skips the history, and a region built from the stored data is byte-identical to one built from the fresh history.
- [ ] **FWG-03**: A block column in game is the viewer's column: one engine function (`DetailSource::height_at` bilinear plus `column_from_height`) is shared by the viewer profile and chunk fill, game x/z equal viewer playable x/z, and an automated check compares them.
- [x] **FWG-04**: Past the playable square the game shows flat open ocean (`ocean_column`) with no simulation.
- [x] **FWG-05**: A new world spawns on a dry, gentle soil column of a continent (landmass of at least 40,000 km2) nearest the world centre.
- [x] **FWG-06**: Regions are built in the background while the server runs, nearest any online player first; a chunk waits for its regions; regions around spawn are built before the player joins; the low-disk pause is visible in the log.
- [x] **FWG-07**: The world-loading screen shows the Tethys stage and a percent during creation and the spawn-region build, per 02.3-UI-SPEC.md; creation failure and old-save refusal show the spec's messages.
- [x] **FWG-08**: Distant Horizons far terrain is fed from finite-world data through the existing TethysDh hook; LOD reads never wait for a region and coarse tiles are re-requested once the region is built.
- [x] **FWG-09**: The TethysVoxy add-on keeps working on the finite world (`TethysWorld.columnAt` unchanged, `fillLodTile` in this repo and never waiting), and the Voxy route and what Voxy can show are documented.
- [ ] **FWG-10**: The in-game walk deferred from Phase 02.1 (criterion 13) is done by the user on seeds 2444543505858278042 and 1 after the automated column-equality checks pass.

### Physical engine (Phase 02.4)

- [x] **MAN-01**: A layered-viscosity Stokes solve on the wrapped coarse grid turns slab and plume density into dynamic topography, added to broad elevation on land and sea, replacing the continental swell noise by default.
- [x] **MAN-02**: Plumes emerge from the solved flow (upwelling maxima away from slabs, an Earth-like count); plates drift over them and hotspot chains age along plate motion.
- [ ] **MAN-03**: Dynamic topography carries a rate in m/Myr from snapshot differences and an age in Myr uplifted, stored on the history; swell sizes land in the user's target table.
- [x] **MAN-04**: Hotspots on continental crust: swell and bulge at the active end, thermal sinking along the track, and a track record with position and age per point.
- [x] **MAN-05**: A basal shear traction field under the lid comes from the same solve and is stored for 02.5, consumed by nothing.
- [x] **SUB-01**: Per trench front cell, slab buoyancy and plate motion give a trench velocity that replaces the constant regime offset.
- [x] **SUB-02**: Slab dip comes from slab age, convergence rate and upper-plate velocity; arc distance = arc_scale 0.5 x slab depth under the arc / tan(dip), varying along strike.
- [x] **SUB-03**: The upper-plate regime comes from the upper-plate velocity relative to the trench; all three regimes occur on seeds 2444543505858278042 and 1.
- [x] **PHY-01**: A world-only `physical` section holds the enum `rules` (default Physical) and the physical knobs; it is hashed into the world key; Kinematic reproduces the pre-phase history bit for bit.
- [x] **PHY-02**: `tethys report --world` names each swell's source (slab or plume, with depth band and amplitude) and each regime's cause (rollback or upper-plate velocity).
- [ ] **PHY-03**: Game columns equal viewer columns with 0 differences; ENG-08 manifests and determinism hold; creation stays inside 10 min and 16 GB at the default width.
- [x] **PHY-04**: The user flies seeds 2444543505858278042 and 1 and judges swells, volcanic chains and arcs no worse than before against the four rules.

### Physical engine: lithosphere spike (Phase 02.5)

The spike runs outside the world pipeline (no world key, no saved world changes). Every go/no-go and cost number is taken at the default width; smaller grids are smoke tests.

- [x] **LIT-01**: Before any new compute, the 02.4 physical history is profiled at the default width: where the time over the 240 s bar goes, the headroom under 10 min with 1 and 4 region workers, peak memory with 4 workers against 16 GB, and byte-identical output with 1 and 4 workers; the user then picks 4 region workers by default or a revised history bar, and the spike's time bar is restated against creation under 10 min.
- [x] **LIT-02**: A vertically integrated power-law (n = 3) thin viscous sheet on the wrapped grid, built from England and McKenzie's corrected force balance (with the 1983 correction's T_kk term), with a GPE body force, a strength map as a spatially varying coefficient and crust thickening by mass balance; its analytic unit tests pass; it runs through `tethys spike`.
- [x] **LIT-03**: Rigid oceanic plates are constraints in the same solve (translation only for a plate that wraps the torus), driven by slab pull from the 02.4 slab ledger, ridge push from GPE, mantle traction from the 02.4 solve and basal drag; collision resistance is the sheet's own stress; each plate's force decomposition is reported.
- [ ] **LIT-04**: Indenter, weak-zone and rift setups at the default width on the sheet grid that meets the time budget show a belt at least 300 km wide with ground at least 2 km high over at least 200 km behind it, a range at least 500 km from the nearest plate boundary standing at least 1,000 m above the ground on both sides and at least 200 km long, and a rift with crust thinned by at least 30 % over at least 50 km by 300 km, each printed by a report line beside a render; the indenter is sanity-checked against Houseman and England (1986); a missed bar is rerun at half and quarter the cell size on the small grid and recorded as a resolution or physics miss.
- [ ] **LIT-05**: Contact test, speeds before and after reported: a small contact (about 0.2 % of the continental area) leaves both plates at 80 % or more of their earlier speed; a large head-on contact (at least a quarter of the facing margin) slows both more than the small case and neither stops (10 Myr mean under 5 mm/yr) within 20 Myr; slowing scales with contact size.
- [ ] **LIT-06**: One seed run from the kinematic t=0 supercontinent with the seaways closed (internal plate boundaries as old sutures), no attractors and no scripted rifts, with a starting slab ring reported as a starting condition, reports whether the supercontinent breaks up on its own, the median sea gap, land in the middle against the rim, the share of plates stalled (10 Myr mean under 5 mm/yr) and, separately, slowed (under 25 % of their own best 10 Myr speed), and plate speeds against about 20-100 mm/yr, beside the same numbers for the kinematic history of that seed.
- [ ] **LIT-07**: Cost and peak memory of plates + sheet + mantle at the default width, measured on 384 and 512 sheet grids before any setup and for the full seed run, against the restated bar; the grid that fits is stated, or the coarser grid that does.
- [ ] **LIT-08**: Spike output is byte-identical at 1 and N threads and between macOS and a local arm64 Docker Linux run in the CI natives image, with the CPU architecture recorded (the six-target CI run stays a 02.6 requirement).
- [x] **LIT-09**: The user's recorded go or no-go: go leads to Phase 02.6, no-go takes the ROADMAP fallback.

### Measurement

- [ ] **PERF-01**: Wall-clock time and peak memory for one continent at 4k, 8k and 16k (cores used noted) are recorded by a repeatable command with no pass threshold; the speed target is then set from these measurements (DEC-08).
- [ ] **PERF-02**: Pregen speed for a fixed area is timed with Chunky and compared against vanilla and FTF at the same settings; land chunks and ocean chunks are reported separately and the one-off continent simulation time is reported separately (record only, no threshold).

### Emergence and POC proof

- [ ] **EMG-01**: Scenes are found by seed, not authored: a seed survey renders many seeds (overview plus inventories), the Scene A and Scene C seeds are chosen from it, and no stage or code path branches on a landform name or a specific seed.
- [ ] **POC-01**: The POC is shown end to end on the chosen seeds: the viewer shows Scene A and Scene C stage by stage; all counted checks pass on the final pipeline (0 leaking rivers, every river ends at the sea or a lake, byte-identical files in any order on the 3x3 grid, time and peak memory recorded at 4k, 8k and 16k); the in-game slice builds those scenes; the user judges the result.

The [vision-to-roadmap register](VISION-REGISTER.md) preserves the wider vision and its scope dispositions. Its entries are not additional v1 requirements and do not alter the traceability table below.

## Deferred (tracked, not requirements)

These are not v1 requirements and have no IDs. Promoting any of them needs an explicit decision and a new milestone (see Long-term Direction in PROJECT.md).

- Compatibility work against the 409-jar F&F Terra pack, structure terrain adaptation (beardifier) policy, slope-limited structure placement, Distant Horizons and Voxy behaviour (DEC-D01, REQ-mod-compat).
- Build height above y 1024 (DEC-D02).
- FFM, Fabric, Tauri wrapper, MCP server (DEC-D03).
- Landform families beyond the POC, geology-aware caves, far-terrain rendering, modding API, configurable planetary properties (DEC-D04).
- Running oxscape and fastlem for measured speeds (DEC-D05; needs approval to run third-party code).
- Background, on-demand continent simulation when a player nears a coast (DEC-01 design; assumed outside the POC acceptance).
- Open-ocean islands (DEC-A16).
- Realism metrics against real datasets (DEC-A18).

## Out of Scope

| Feature | Reason |
|---------|--------|
| Karst, dunes, volcanoes, reefs, periglacial landforms | Decided out of POC scope (DEC-05); slot in later as new stages |
| Custom caves | Decided out of POC scope (DEC-05); POC keeps vanilla-style caves plus the water-safety mask |
| Desert basins (Example D), tropical karst (Example E) | Decided out of POC scope; Scenes A and C only. Plateaus (Example B) left this row on 2026-11-26 by user decision (02.2-CONTEXT.md "Plateaus"): plateau bases are built in Phase 02.2 (plan 02.2-06 Colorado-type, plan 02.2-07 Altiplano-type) and canyons cut into them are an explicit Phase 3 goal; mesas, buttes, slot canyons, volcanic plateaus and tepuis stay out |
| Oxbow-level river detail | Decided out of POC scope (DEC-05) |
| Structures and structure compatibility | "No structures and no compatibility work yet" (DEC-05) |
| A hundreds-entry landform library as explicit generators | Scope risk; most landforms should emerge from a few processes (DEC-A13) |
| Real Earth reproduction, a perfect Earth simulator | Vision non-goals |
| Tauri-first | Rejected for now (DEC-A07; its egui part is superseded by DEC-P11-01, Phase 01.1) |
| Vanilla aquifers, Rust values into vanilla's noise pipeline, Java realising from map files | Rejected (DEC-06, DEC-07) |
| GPL-3 code copied into natives | Licence rule; GPL projects are algorithm references only |

## Traceability

Which phases cover which requirements. Each requirement maps to exactly one phase.

| Requirement | Phase | Status |
|-------------|-------|--------|
| ENG-01 | Phase 1 | Complete |
| ENG-02 | Phase 1 | Complete |
| ENG-03 | Phase 1 (refined by Phase 01.2) | Complete |
| ENG-04 | Phase 1 (refined by Phase 01.2) | Complete |
| ENG-05 | Phase 1 (refined by Phase 01.2) | Complete |
| ENG-06 | Phase 1 (refined by Phase 01.2) | Complete |
| ENG-07 | Phase 1 (refined by Phase 01.2) | Complete |
| VWR-01 | Phase 1 | Complete |
| VWR-02 | Phase 1 | Complete |
| VWR-03 | Phase 1 | Complete |
| VWR-04 | Phase 1 | Complete |
| ENG-08 | Phase 2 | Complete |
| PKG-01 | Phase 2 | Complete |
| PKG-02 | Phase 2 | Complete |
| COL-01 | Phase 2 | Complete |
| COL-02 | Phase 2 | Complete |
| COL-03 | Phase 2 | Complete |
| BIO-01 | Phase 2 | Complete |
| GEO-01 | Phase 3 | Pending |
| WAT-01 | Phase 3 | Pending |
| WAT-02 | Phase 3 | Pending |
| WAT-03 | Phase 3 | Pending |
| WAT-04 | Phase 3 | Pending |
| PERF-01 | Phase 3 | Pending |
| VWR-05 | Phase 3 | Pending |
| VWR-06 | Phase 3 | Pending |
| VWR-07 | Phase 3 | Pending |
| VWR-08 | Phase 3 | Pending |
| VWR-09 | Phase 3 | Pending |
| WAT-05 | Phase 4 | Pending |
| WAT-06 | Phase 4 | Pending |
| WAT-07 | Phase 4 | Pending |
| CLM-01 | Phase 4 | Pending |
| CLM-02 | Phase 4 | Pending |
| CLM-03 | Phase 4 | Pending |
| BIO-02 | Phase 4 | Pending |
| EMG-01 | Phase 4 | Pending |
| GEO-02 | Phase 5 | Pending |
| COL-04 | Phase 5 | Pending |
| COL-05 | Phase 5 | Pending |
| COL-06 | Phase 5 | Pending |
| COL-07 | Phase 5 | Pending |
| CHK-01 | Phase 5 | Pending |
| VWR-10 | Phase 6 | Pending |
| VWR-11 | Phase 6 | Pending |
| PERF-02 | Phase 6 | Pending |
| POC-01 | Phase 6 | Pending |
| FWG-01 | Phase 02.3 | Complete |
| FWG-02 | Phase 02.3 | Complete |
| FWG-03 | Phase 02.3 | Pending |
| FWG-04 | Phase 02.3 | Complete |
| FWG-05 | Phase 02.3 | Complete |
| FWG-06 | Phase 02.3 | Complete |
| FWG-07 | Phase 02.3 | Complete |
| FWG-08 | Phase 02.3 | Complete |
| FWG-09 | Phase 02.3 | Complete |
| FWG-10 | Phase 02.3 | Pending |
| MAN-01 | Phase 02.4 | Complete |
| MAN-02 | Phase 02.4 | Complete |
| MAN-03 | Phase 02.4 | Pending |
| MAN-04 | Phase 02.4 | Complete |
| MAN-05 | Phase 02.4 | Complete |
| SUB-01 | Phase 02.4 | Complete |
| SUB-02 | Phase 02.4 | Complete |
| SUB-03 | Phase 02.4 | Complete |
| PHY-01 | Phase 02.4 | Complete |
| PHY-02 | Phase 02.4 | Complete |
| PHY-03 | Phase 02.4 | Pending |
| PHY-04 | Phase 02.4 | Complete |
| LIT-01 | Phase 02.5 | Complete |
| LIT-02 | Phase 02.5 | Complete |
| LIT-03 | Phase 02.5 | Complete |
| LIT-04 | Phase 02.5 | Met at 384 (no budget grid: the seed run missed cost) |
| LIT-05 | Phase 02.5 | Failed at the calibrated drag (small contact 70 %) |
| LIT-06 | Phase 02.5 | Failed (no breakup, 97 % stalled) |
| LIT-07 | Phase 02.5 | Failed (creation about 1 h 55 min) |
| LIT-08 | Phase 02.5 | Not run (no-go) |
| LIT-09 | Phase 02.5 | Complete (no-go, 2026-12-02) |

VWR-02, VWR-03 and VWR-04 were refined for the native viewer in Phase 01.1 (D-14).

COL-02's per-continent lookup is superseded for the mod by FWG-01 and FWG-03 (Phase 02.3); the engine per-tile path stays as a test harness.

**Coverage:**
- v1 requirements: 78 total
- Mapped to phases: 78
- Unmapped: 0

---
*Requirements defined: 2026-11-18*
*Last updated: 2026-11-30 in Phase 02.5 planning (LIT added)*
