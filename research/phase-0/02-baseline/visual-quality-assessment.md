# Tethys Phase 0 — visual terrain quality assessment (baseline)

Subject: `tethys-original` at HEAD `49c22d4` (branch `feat/kinematic-engine`), release build of 2026-12-10.
Judged against `VISION.md` §4 ("The geography we want") and §8 (aesthetic evidence), with the fixture
discipline of `DESIGN.md` §9.

Claim labels: **[VERIFIED]** = I rendered it, looked at the image, or measured it in this session;
**[ASSUMPTION]** = inferred, not checked directly; **[PROPOSAL]** = a suggestion for later phases.

All images are top-down height maps (hypsometric tint plus hillshade) drawn by the engine's own
renderer (`tethys render`) or by the block-scale viewer written for this audit
(`artifacts/chunkbench/src/bin/blockview.rs`, which reads the same `fill_chunk` call the mod uses).
Nothing here was seen in Minecraft. Section 6 lists what that leaves unjudged.

## 1. Summary

- **[VERIFIED]** At map scale (whole world, 200 px per 1,000 km) the finite world reads as a plausible
  arrangement of continents, seas, island dots and belts. That is the engine's strongest view.
- **[VERIFIED]** At every closer scale the terrain is a *tectonic height field with no surface processes
  in it*. There are no rivers, valleys, lakes, deltas, glacial forms, canyons, beaches or cliffs in the
  terrain the game receives. The only fluvial model is a diagnostic "erosion preview" (per-continent:
  a separate layer; world: a 3.2 km report picture) that is not what `fill_chunk` serves.
- **[VERIFIED]** Of the twelve VISION §4 environments: **0 present, 5 partial, 7 absent** (section 4).
- **[VERIFIED]** The dominant artefacts are (a) regular parallel "corduroy" fold ripples covering belts
  and plateaus, (b) thin constant-width wall belts with staircase crests in per-continent mode,
  (c) uniform shelf halos and smooth, featureless coasts, (d) high flat slab plateaus with straight
  edges, (e) 16-block cell facets and bilinear terraces at block scale, (f) straight coast segments
  and a square bathymetry frame in per-continent mode (section 5).

## 2. Fixture list (fixed views for later side-by-side comparison)

The list is machine-readable in [`artifacts/fixtures.tsv`](artifacts/fixtures.tsv); the script
[`artifacts/render_fixtures.sh`](artifacts/render_fixtures.sh) re-renders every row into
`artifacts/images/fixtures/<id>.{png,jpg}`. A later phase should render its own output for the same
seed and window and place it beside these.

Modes: `cont` = per-continent ("endless ocean") pipeline, 400 m cells, continent `k = 0,0`;
`wover` = finite world, whole playable square from the 800 m broad pass; `wreg` = one finite-world
region (12,288 blocks = 307 km a side) at 400 m; `wblk` = finite world at 1 pixel per block column
(25 m), hillshaded in block units.

| id | mode | seed | preset | layer | view | what | command |
|---|---|---|---|---|---|---|---|
| C01 | cont | 42 | - | relief/height | full | whole continent, unseen seed | `tethys render --seed 42 --k 0,0 --stage relief --layer height --cache target/phase0/cont --out DIR` |
| C02 | cont | 42 | - | relief/height | crop 500x500+900+400 px | mountain belt beside a coast | as C01, then `magick … -crop 500x500+900+400 -filter point -resize 200%` |
| C03 | cont | 42 | - | erosion_preview/preview_height | crop 500x500+900+400 | same window after the erosion preview | `--stage erosion_preview --layer preview_height` |
| C04 | cont | 7404 | - | relief/height | crop 500x500+450+250 | wall belt, fold plateau, coast | as C02 with `--seed 7404` |
| C05 | cont | 7404 | - | erosion_preview/preview_height | crop 500x500+450+250 | same window after the preview | |
| C06 | cont | 7410 | - | relief/height | crop 500x500+250+700 | coast and continental interior | |
| C07 | cont | 7401 | - | relief/height | crop 400x400+60+140 | offshore islands | |
| C08 | cont | 1337 | - | relief/height | full | whole (small) continent, unseen seed | |
| C09 | cont | 20261210 | - | relief/height | crop 500x500+850+450 | belt and interior, unseen seed | |
| C10 | cont | 20261210 | - | erosion_preview/preview_height | crop 500x500+850+450 | same window after the preview | |
| C11 | cont | 7411 | - | relief/height | crop 500x500+300+700 | interior lowland and south coast | |
| C12 | cont | 42 | - | tectonics/plate_id | full | plates | |
| C13 | cont | 42 | - | uplift/uplift_rate | full | uplift rate | |
| C14 | cont | 42 | - | uplift/erodibility | full | erodibility (fold stripes) | |
| W01 | wover | 7401 | breathe | broad height | full | whole finite world | `tethys render --world --seed 7401 --preset breathe --cache target/phase0/cache-breathe --out DIR` |
| W02 | wreg | 7401 | breathe | region height | region 6,7 | mountain belt interior | `… --region 6,7` |
| W03 | wreg | 7401 | breathe | region height | region 7,8 | plateau edge and coast | `… --region 7,8` |
| W04 | wreg | 7401 | breathe | region height | region 5,10 | continental interior lowland | `… --region 5,10` |
| W05 | wreg | 7401 | breathe | region height | region 14,12 | offshore island | `… --region 14,12` |
| W06 | wreg | 7408 | breathe | region height | region 2,12 | narrow straits, smooth coasts | |
| W07 | wreg | 7408 | breathe | region height | region 3,13 | fold-ripple plateau, dome pits | |
| W08 | wreg | 7404 | breathe | region height | region 8,5 | sliver land and ocean floor | |
| W09 | wreg | 1 | breathe | region height | region 9,6 | interior basin and plateau | |
| B01 | wblk | 7401 | breathe | blocks | x 76000 z 88000, 2048 blocks | mountain belt at block scale | `blockview target/phase0/cache-breathe 7401 76000 88000 2048 out.ppm preset=breathe` |
| B02 | wblk | 7401 | breathe | blocks | x 64000 z 126000, 2048 | interior lowland at block scale | |
| B03 | wblk | 7401 | breathe | blocks | x 93152 z 100800, 2048 | coast at block scale | |
| B04 | wblk | 7401 | breathe | blocks | x 177600 z 151900, 2048 | island at block scale | |

Crop coordinates are pixels of the engine's render (1 px = one 400 m cell). Block coordinates are world
blocks from the playable square's north-west corner as `blockview` passes them to `fill_chunk`.
**[VERIFIED]** every row rendered without error on 2026-12-10 (W06–W09 need the worlds of
seeds 7408, 7404 and 1 in the cache; `run_baseline.sh worlds_batches` builds them).

Seed set. Per-continent: the project's own baseline seeds 7401–7412 plus four seeds the project has
not tuned on (1, 42, 1337, 20261210). Finite world: 7401, 7404, 7408, 7411, 1, 42, 1337, 20261210.

## 3. What the images show

### 3.1 Per-continent mode — all 16 seeds

Contact sheets of the final terrain (`relief/height`), four seeds a sheet:

![relief 7401-7404](artifacts/images/sheets/cont_relief_height_s7401_7402_7403_7404.jpg)
![relief 7405-7408](artifacts/images/sheets/cont_relief_height_s7405_7406_7407_7408.jpg)
![relief 7409-7412](artifacts/images/sheets/cont_relief_height_s7409_7410_7411_7412.jpg)
![relief unseen seeds](artifacts/images/sheets/cont_relief_height_s1_42_1337_20261210.jpg)

The same sixteen after the erosion preview (`erosion_preview/preview_height`):

![preview 7401-7404](artifacts/images/sheets/cont_erosion_preview_preview_height_s7401_7402_7403_7404.jpg)
![preview 7405-7408](artifacts/images/sheets/cont_erosion_preview_preview_height_s7405_7406_7407_7408.jpg)
![preview 7409-7412](artifacts/images/sheets/cont_erosion_preview_preview_height_s7409_7410_7411_7412.jpg)
![preview unseen seeds](artifacts/images/sheets/cont_erosion_preview_preview_height_s1_42_1337_20261210.jpg)

All 30 layers of seed 42 (three sheets): [a](artifacts/images/sheets/s42_layers_a.jpg),
[b](artifacts/images/sheets/s42_layers_b.jpg), [c](artifacts/images/sheets/s42_layers_c.jpg).

Observations **[VERIFIED]** (from the sheets and the fixtures):

1. **Repetition of plan form.** About 10 of the 16 continents are a ring or horseshoe of land around a
   central inland sea; the rest are compact blobs. A blinded viewer would learn the template quickly.
2. **Wall belts.** The young belts are narrow tubes of nearly constant width with crests that step in
   coarse blocks (the 4.8 km history cell). Fixtures C02, C04, C09. The report's own number: young
   belt width at the 1,000 m contour, median over seeds 20.5 km (7.6–30 km), with peaks of
   4.7–6.2 km — a 5 km wall 20 km wide. Flank slope 7–16° in metres, 31–56° once drawn in blocks
   at 25 m × 5 m per block.
3. **Comb ridges.** Plateaus next to belts carry straight, evenly spaced parallel stripes (fold
   spacing 5.6–10.8 km by the report). They read as a texture, not as ridges and valleys. C04, C09.
4. **Featureless interiors.** Cratons and platforms are smooth ramps with no drainage, no hills, no
   basins. C06, C11.
5. **Coasts.** Smooth curves, some straight axis-aligned or 45° runs (9.5–21.5 % of coast edges lie in
   straight runs of 8 km or more; the longest straight run is 14–64 km). No bays, estuaries, deltas,
   spits or cliffs. C06, C11. A uniform pale shelf halo follows every coast.
6. **Domain frame.** In six seeds (7402, 7408, 7409, 7412, 1, 1337 — the small continents) the
   bathymetry shows a square bevel at the domain edge. See the relief sheets.
7. **Islands.** Smooth ovals with the same halo. C07.
8. **The erosion preview contradicts the terrain.** In the preview the land collapses to near sea
   level (land median 7–75 m against 520–974 m in the relief layer; 54–96 % of land below 100 m;
   maximum 1.0–1.5 km against 4.7–6.2 km). Dendritic valleys appear only where the uplift rate is
   positive; the tallest wall belts vanish, leaving faint rectangular outlines and axis-aligned
   streaks. C03, C05 and especially C10:

| relief (C09) | erosion preview, same window (C10) |
|---|---|
| ![C09](artifacts/images/fixtures/C09.png) | ![C10](artifacts/images/fixtures/C10.png) |

| relief (C02) | erosion preview (C03) |
|---|---|
| ![C02](artifacts/images/fixtures/C02.png) | ![C03](artifacts/images/fixtures/C03.png) |

| wall belt and comb stripes (C04) | interior and coast (C11) |
|---|---|
| ![C04](artifacts/images/fixtures/C04.png) | ![C11](artifacts/images/fixtures/C11.png) |

| coast and interior (C06) | islands (C07) |
|---|---|
| ![C06](artifacts/images/fixtures/C06.png) | ![C07](artifacts/images/fixtures/C07.png) |

Data layers (C12–C14): the plate map and uplift map are upsampled from the coarse history and show
blocky, stair-stepped boundaries; the erodibility layer is where the comb stripes come from.

| plates (C12) | uplift rate (C13) | erodibility (C14) |
|---|---|---|
| ![C12](artifacts/images/fixtures/C12.jpg) | ![C13](artifacts/images/fixtures/C13.jpg) | ![C14](artifacts/images/fixtures/C14.jpg) |

Per-seed numbers behind these statements: [`artifacts/metrics/continent_metrics_table.md`](artifacts/metrics/continent_metrics_table.md).

### 3.2 Finite world — overview

Seed 7401, `--preset breathe` (the project's working mode), whole playable square (4,915 km a side):

![W01](artifacts/images/fixtures/W01.jpg)

Four more seeds (7404, 7408, 7411, 1):

![worlds](artifacts/images/world/world_breathe_overview_s7404_7408_7411_1.jpg)

WORLD_BATCH2_PLACEHOLDER

Observations **[VERIFIED]**:

1. Several continents with seas between them, different in every seed; no ring template. This is a
   clear step up from per-continent mode.
2. The land is **high**. In seed 7401 the median land height is 1.6 km, 25 % of land is above
   3 km and only 13.7 % is below 500 m (Earth: roughly 70 % of land is below 1 km **[ASSUMPTION]**,
   from general knowledge, not measured here). Orange/red slab plateaus dominate; green lowland is
   the minority. "Level upland" (10 km relief under 300 m at or above 1,200 m) is 24.3 % of land.
3. Plateau and belt edges are straight or gently curved slab boundaries; several seeds show parallel
   rectangular slivers (7408 south-west, 7411 west).
4. Every landmass has the same pale shelf halo of the same width.
5. Arc islands are single dots on the ocean floor (265 "arc islands" in 7401; their chains stand
   6.9 % above sea at the median). The ocean floor carries long straight scars.

The report's 3.2 km erosion preview beside the tectonic height (left: tectonic; right: preview):

![preview](artifacts/images/world/s7401_breathe_preview_side_by_side.jpg)

The preview adds a dendritic texture, but it is a report picture only. Its own counts on the final
surface: pits on 3.6 % of channel cells and reversed reaches on 23 % of channel cells
(seed 7401) — it is not a routable drainage network **[VERIFIED]** (`artifacts/logs/world_breathe_report_s7401.out`).
Crops: [belt](artifacts/images/world/s7401_breathe_preview_crop_belt.jpg), [rift](artifacts/images/world/s7401_breathe_preview_crop_rift.jpg)
(the third panel marks the pits in red and reversed reaches in orange).

### 3.3 Finite world — regions at 400 m

Seed 7401: belt (6,7), interior lowland (5,10), island (14,12), plateau edge and coast (7,8):

![regions 7401](artifacts/images/world/world_breathe_regions_s7401.jpg)

Seeds 7408 (2,12 and 3,13), 7404 (8,5), 1 (9,6):

![regions other](artifacts/images/world/world_breathe_regions_s7408_r2_12_r3_13_s7404_r8_5_s1_r9_6.jpg)

Observations **[VERIFIED]**:

1. **Corduroy.** Belts and high plateaus are covered edge to edge by regular parallel ripples a few
   kilometres apart, changing direction in fans and chevrons. This is the single most recognisable
   signature of the generator; it appears in every seed and every belt looked at (W02, W03, W07, W09).
2. **No valleys.** No drainage lines cross any region. Ridges are never cut by a river; there are no
   water gaps, passes cut by streams, alluvial fans or floodplains.
3. **Lowlands are blank.** W04 is a smooth gradient with faint mottling.
4. **Coasts are scarps or smooth lines.** In W03 a plateau at about 2.8 km falls to the sea in a
   single smooth slope. No coastal plain, no embayments at kilometre scale.
5. **Islands are blobs** with a bevelled rim (W05, the dot in W07).
6. Closed oval pits appear on a plateau in W07; they hold no water.

### 3.4 Finite world — block scale (what a player would stand on)

1 pixel = 1 block column (25 m); shading from block heights (5 m per block vertically).

| belt (B01) | interior lowland (B02) |
|---|---|
| ![B01](artifacts/images/fixtures/B01.jpg) | ![B02](artifacts/images/fixtures/B02.jpg) |

| coast (B03) | island (B04) |
|---|---|
| ![B03](artifacts/images/fixtures/B03.jpg) | ![B04](artifacts/images/fixtures/B04.jpg) |

Observations **[VERIFIED]**:

1. The belt is a set of parallel ridges about 200 blocks apart. Each ridge flank is a flight of
   one-block terraces (contour lines), and the 16-block cell grid is visible as rectangular facets.
   Step statistics in B01: 63 % of neighbouring columns level, 32.5 % one block, 4.4 % two or more —
   a walkable ramp everywhere; no cliffs, no ledges, no talus, no gullies.
2. The lowland (B02) rises 163 blocks over 2,048: 92.6 % of neighbours are level. It is wide
   terraces with wandering edges and nothing else — no stream, pond, knoll or hollow.
3. The coast (B03) is one smooth scarp from y 631 (about 2.8 km) to the sea within 1,500 blocks,
   with a shoreline that is a smooth curve at block scale. No beach profile, cliff, stack or inlet.
4. The island (B04) is a smooth-edged lens rising to y 127 (315 m).
5. The report's own block sample (300 windows, seed 7401): relief within a 16-block cell p50/p90
   3/11 blocks on all land, 2/5 on craton and platform; "gentle" (at most 1 block per 16) on 55.9 %
   of land samples, 69.5 % on cratons, 20.7 % in collision belts.

Surface material **[VERIFIED]** from `tethys-mod/src/main/java/dev/tethys/TethysChunkGenerator.java`:
the mod places bedrock, stone, a grass/dirt/sand/gravel cap and water up to a water level; biomes
come from vanilla multi-noise fed by a "spike" climate sampler (`SpikeClimate`). There are no trees,
ores, caves or structures from Tethys itself.

## 4. Scorecard against VISION §4

Verdict words: **present** = recognisable landform of the kind the row describes, in the terrain the
game receives; **partial** = the tectonic precursor or a data layer exists but the landform itself
does not; **absent** = nothing.

| Environment (VISION §4) | Verdict | Evidence | Why |
|---|---|---|---|
| Active mountain belts | **partial** | C02, C04, C09; W02; B01; sheets | Belts exist with real height (4.7–6.2 km) and a traced structure (15–120 traced belts per continent). But VISION asks for "not thin walls of elevation": per-continent belts are 8–30 km wide walls; world belts rise from an already high foreland (p50 1,649 m, seed 7401) and are corduroy textures with no valleys, saddles cut by rivers or distinct peaks. Pass/crest p50 0.83: crests are nearly level. |
| Ancient mountains | **partial** | W04, W09; relief sheets | The history marks relict belts (46 in world 7401); they show as lower smooth swells (that the engine lowers them with age is an **[ASSUMPTION]** from the pictures). No rounded divides, wide valleys or resistant ridges: without erosion an old range is just a blurred young one. |
| Plateaus and canyons | **partial** | W01, W03, W07 | Plateaus are over-supplied (24 % of land is level upland; 25 % of land above 3 km in 7401). Escarpments are single smooth slopes. Canyons, ravines, mesas, entrenched rivers: none. |
| River systems | **absent** | every region and block image; C03/C10 for the preview | No river, tributary, floodplain or lake exists in the served terrain. The erosion preview is diagnostic, flattens the per-continent land to near sea level, and in the world report leaves pits on 3.6 % and reversed flow on 23 % of channel cells. |
| Inland saline and desert basins | **absent** | W07 (dry pits) | No lakes above sea level, no closed-basin hydrology, no climate. Per-continent "enclosed water" (0–5 patches per continent) is sea-level water inside the ring continents. |
| Glacial terrain | **absent** | — | No climate, ice or glacial process anywhere in engine or mod. |
| Coastal landscapes | **absent** | C06, C11, W03, W06, B03 | A coast is where the height field crosses sea level, plus a uniform shelf halo. No marsh, estuary, delta, beach, barrier, bay or cliff forms. |
| Volcanic terrain | **partial** | W01 (dots), W05, W07 | Arcs and hotspots are in the history (world 7401: 100 arc chains with 834 cones, 5 plumes with 195 hotspot volcanoes, the report lists track ages, oldest 138 Myr) and appear as cone dots and blob islands. No calderas, shields, flood basalts or geothermal basins; the report itself says hotspot tracks on continents are "recorded for the deferred volcanic landforms, drawn by nothing". |
| Islands and archipelagos | **partial** | C07, W05, B04, W01 | Count is there (310 islands in 7401, 265 of them arc islands; 5 mid-size offshore islands). Form is not: each is a smooth lens; chains are dotted lines of single cones, 6.9 % above sea at the median; no reefs, atolls, barrier or drowned coasts. |
| Living coastlines | **absent** | B03 | Needs coastal landforms, tides, vegetation and biome logic; none exist. |
| Climate transitions | **absent** | — | The engine has no climate, precipitation or rain-shadow model; the mod's biome climate is a spike sampler over vanilla multi-noise. |
| Everyday terrain | **partial** | W04, B02; block statistics | Gentle ground exists and is buildable (70 % of craton samples at most 1 block per 16). But low plains are scarce (13.7 % of land below 500 m in 7401; median land 1.6 km), and gentle ground is blank: no valleys, shores worth settling, or contrast. |

**Totals: present 0, partial 5, absent 7. [VERIFIED]** (my judgement from the images listed; a blinded
human comparison, as VISION §8 asks, has not been done).

WORLD_TABLE_PLACEHOLDER

## 5. Artefact catalogue

Severity is my judgement of how visible it would be to a player or map viewer.

| # | Artefact | Where | Evidence | Measured | Severity |
|---|---|---|---|---|---|
| A1 | Corduroy: regular parallel fold ripples as the only fine structure | world regions, per-continent plateaus | W02, W03, W07, W09, C04, C09, B01 | fold spacing 5.6–10.8 km (per-continent report); about 200 blocks crest to crest in B01 | high — repetitive ridges are named as a failure in VISION §8 |
| A2 | Thin wall belts of constant width | per-continent | C02, C04, C09, relief sheets (7403, 7404, 42, 20261210 worst) | width at 1,000 m: 7.6–30 km for 4.7–6.2 km peaks; flank 31–56° in blocks | high |
| A3 | Staircase crests and blocky belt outlines from the 4.8 km history cell | per-continent belts, plate and uplift layers | C09, C12, C13 | — | medium |
| A4 | Slab plateaus with straight edges; rectangular slivers | world | W01, overview sheet (7408 SW, 7411 W) | level upland 24.3 % of land (7401) | high at map scale |
| A5 | Uniform shelf halo around all land | both modes | W01, relief sheets | — | medium |
| A6 | Straight axis-aligned and 45° coast runs | per-continent (7410, 7412, 42 worst) | C06, C11, relief sheets | 9.5–21.5 % of coast edges in straight runs ≥ 8 km; longest 14–64 km | medium |
| A7 | Square bathymetry frame at the domain edge | per-continent small continents (7402, 7408, 7409, 7412, 1, 1337) | relief sheets | — | medium (visible when sailing out) **[ASSUMPTION]** |
| A8 | Ring continents with a central sea, repeated | per-continent | relief sheets | about 10 of 16 seeds | high for "unseen seed" variety |
| A9 | Featureless interiors: smooth ramps, no drainage | both | C06, C11, W04, B02 | flat share 0.5–5 % but 10 km relief comes only from the tectonic ramp | high |
| A10 | Erosion preview incoherent with relief (land flattened, belts erased, axis-aligned streaks) | per-continent preview | C03, C05, C10, preview sheets | preview land median 7–75 m vs 520–974 m; max 1.0–1.5 km vs 4.7–6.2 km | high if the preview were ever promoted to terrain |
| A11 | Preview drainage not routable (pits, reversed reaches) | world report preview | preview crops | 3.6 % of channel cells pits, 23 % reversed (7401) | blocks any use as rivers |
| A12 | 16-block cell facets and one-block bilinear terraces | block scale | B01, B02, B03 | steps 0/1/2/3+ on land 84.9/14.6/0.5/0.0 % (report, 7401) | medium — the terrain has no detail below 400 m, so every slope is a ramp |
| A13 | Region seams | world, 400 m regions | report line `seams` | 5 of 355 shared edges over the bar, worst excess 17.7 m = 3.5 blocks (7401) | low–medium; not seen in the images I viewed |
| A14 | Dot islands and linear ocean-floor scars | world | W01, W08 | arc chains 6.9 % above sea (p50) | low–medium |
| A15 | Dry closed pits on plateaus | world | W07 | — | low |

Checked and **not** found **[VERIFIED]**: noise-dominated relief (there is almost no noise — the
opposite problem: too smooth); grid-axis bias of slopes on land (per-continent gradient axis share
11.2–13.9 % against 11.1 % isotropic; world axis alignment 0.055 on a 0–1 scale); visible seams in
the nine regions rendered.

## 6. What cannot be judged yet

- **No in-game walk.** Minecraft was not launched (by instruction). Silhouettes, horizon views, sense
  of scale at 25 m × 5 m per block, water rendering, lighting, biome colour, and whether a 30–56°
  block flank is climbable are all unjudged. The block-scale images are a top-down proxy.
- **No blinded comparison** against another generator or across people (VISION §8 aesthetic evidence).
- **Gameplay evidence** (follow a river, find a pass, sail between landmasses, find buildable land in
  a normal session) is untested; the first is impossible today because there are no rivers.
- **Only nine world regions and four block windows** were looked at closely, mostly of seed 7401.
  The overview of every seed was viewed; region-scale conclusions for the other seeds rest on four
  regions.
- **Only the `breathe` preset was inspected at region scale.** Default and kinematic rule sets were
  generated for timing and metrics; see the table above for how their numbers differ.
- **Biomes, vegetation and material caps** were not rendered; the engine exposes a material code but
  the look depends on the mod and on vanilla biomes.
- **Distant-terrain (LOD) output** (`fill_lod_tile`) was timed but not rendered.
- The comparison "Earth has X % of land below 1 km" is from memory, not a measured reference
  **[ASSUMPTION]**. **[PROPOSAL]** Phase 1 should fix Earth reference numbers (hypsometry, drainage
  density, slope distributions) from a real DEM so that "believable" has a measured anchor.

## 7. Proposals for the fixture discipline

- **[PROPOSAL]** Keep `fixtures.tsv` as the single list; add rows rather than changing coordinates.
- **[PROPOSAL]** Add, once the features exist: a river long-profile fixture, a lake-with-outlet
  fixture, a delta, a glaciated valley cross-section, and an oblique (perspective) render — a top-down
  hillshade cannot show silhouettes.
- **[PROPOSAL]** Add the numeric twins of the visual artefacts to CI as reported numbers: ridge
  spacing regularity (spectral peak of the height field across strike), straight-coast share, land
  hypsometry, and drainage density. `artifacts/chunkbench/src/bin/tmapstats.rs` already computes
  three of them for per-continent maps.
