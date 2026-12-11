# Assessment: Undiscovered Worlds Classic as a reference

**Date:** 2026-11-18. **Verdict:** reference only, for ideas. It is useful for
**phase 4 (climate)** and **phase 5 (block-scale refinement)**, and not useful
for phase 3 (hydrology).

- **Repo:** <https://github.com/JonathanCRH/Undiscovered_Worlds_Classic>, by
  Jonathan Hill with contributions from Frank Gennari.
- **Local clone:** `~/repos/mine/cppApps/undiscovered-worlds-reference`
  (commit `b31f2ed`, 2024-09-08).
- **Language and size:** C++ with SFML and Dear ImGui, about 77k lines. Most of
  it is in `globalterrain.cpp` (14k), `globalclimate.cpp` (13k) and
  `regionalmap.cpp` (23k).
- **Licence:** GPL-3.0. Tethys is All Rights Reserved, so **no code may be
  copied or translated line by line**. Ideas and techniques are fine. Write
  Tethys code from our own description of the idea, not with the C++ file open
  beside it. Credit is in the README.

All claims below are *read in source* unless marked otherwise. Nothing was built
or run.

## What it is

A planet generator with two scales:

- **Global map:** 2048×1024 cells on a planet that wraps east to west.
- **Regional map:** each global cell expands to a 16×16 tile on demand.

It is a **rule-based geography painter, not a process simulation.** Every step
is a hand-written rule that draws or fixes a feature, tuned by many integer
constants and random chances.

| Area | How it works |
|---|---|
| Continents | Diamond-square fractals merged with drawn continent shapes, in four alternative world types (`generateglobalterraintype1..4`). |
| Mountains | Ranges are drawn as chains (`createchains`, `createdirectedchain`), then cleaned (`removefloatingmountains`, `cleanmountainridges`, `raisemountainbases`). No tectonics. |
| Erosion | None. `smoothland` and `erodeplateaux` are smoothing filters. |
| Depressions | `depressionfill` fills pits so water always flows. |
| Rivers | D8 flow directions, then each cell's rain is traced downstream to build flow (`createrivermap`, `tracedrop`). Many cosmetic passes follow: fewer diagonals, parallel rivers merged, crossings removed, rivers steered away from volcanoes. |
| Lakes | **Placed by chance** on rivers with flow between 1,000 and 12,000, clustered by random circles (`createlakemap`). They do not come from depressions. Unresolvable flow problems are hidden under a lake seed (`tracedrop`). |
| Deltas, wetlands, salt pans, ergs | Placed by chance and conditions, then the land is flattened around them (`createriverdeltas` and others). |
| Regional detail | Diamond-square inside each tile, seeded from the global corners. Rivers are routed through each tile and carved, then many features are pasted in: peaks, buttresses, terraces, barrier islands, beaches, mud flats, glaciers. |

## How it fits Tethys

### Where it conflicts with Tethys's rules

- **It names landforms in code.** Deltas, fjord mountains, archipelagos and
  barrier islands each have their own function. Tethys forbids scene-specific
  code: landforms must emerge from processes.
- **Lakes are random, not physical.** Tethys plans lake-aware priority flood,
  where a lake is a filled depression with a recorded level and outlet.
  Copying the Undiscovered Worlds approach would break the "every river ends at
  the sea or a lake" check.
- **There is no erosion and no tectonics.** Tethys's planned approach (implicit
  stream-power erosion over rock strata, with uplift from plates) goes further
  in exactly the areas that matter most to it.
- **It is one wrapping planet,** not finite continents in an ocean.

### Idea 1 (high value, phase 4): a seasonal, wind-driven climate

`createwindmap`, `createprevailinglandrain`, `createmountainprecipitation`,
`createmonsoons` and `calculateclimate` together are a complete, cheap
climate model:

1. **Wind zones by latitude.** About ten wind bands with jittered borders, each
   with a prevailing direction (westerly or easterly).
2. **Moisture travels with the wind.** Air picks up water over the sea, in
   proportion to how much sea is upwind. Over land it drops a share at each
   step and picks up a little. Constants: `seamult` 60, `dumprate` 80,
   `landpickuprate` 40.
3. **Orographic rain.** Slopes above a height threshold (`slopemin` 300) drop
   extra rain, so the windward side is wet and the lee is dry.
4. **Two seasons.** Rain and temperature are kept for summer and winter
   separately. Distance from the sea widens the gap between them
   (continentality), and monsoons add summer rain in suitable areas.
5. **Climate classes.** `calculateclimate` derives Köppen-style codes (group,
   precipitation type, heat type) from the seasonal values.
6. **Snowmelt.** In cold cells, part of the winter rain is moved into summer
   river flow, because it falls as snow (`tracedrop`).

**For Tethys:** this is a good pattern for CLM-01 to CLM-03, run per continent.
Moisture carried along the wind over a deterministic grid gives rain shadows as
a consequence, not a rule. Summer and winter values give more information than
the six vanilla multi-noise parameters need. A Köppen layer would also make a
good **validation and viewer layer**: a wrong climate class is easy to spot.
The wind bands need adapting, since a Tethys continent has a latitude band
rather than a whole planet.

### Idea 2 (high value, phase 5): refining a coarse cell without seams

`makeregionalwater`, `makerivertile`, `carveriver` and `makeelevationtile`
solve the problem Tethys faces in COL-05: turning a coarse cell (about 8 blocks)
into fine detail, where neighbouring pieces must agree at their borders.

- **Rivers cross tile edges at points both neighbours compute the same way.**
  Each river tile finds its largest inflow and its outflow direction, and the
  crossing points sit at a bounded offset from the edge midpoint, with an
  offset midpoint inside the tile (`minpoint` 3, `minmidvar` 2, `maxmidvar` 3).
- **River beds are carved with an even drop** from entry height to exit height
  along the routed path (`carveriver`: `dropstep = totaldrop / (length + 1)`),
  so water never runs uphill inside the tile.
- **Terrain fill is seeded by the coarse corners,** then diamond-square fills in
  the detail, with flags such as "only raise" and "never below sea level next to
  a lake".
- **Lakes first, then rivers, then terrain.** Water is laid down before the land
  around it.

**For Tethys:** the key idea is that **a crossing point is a function of the
shared edge,** hashed from the seed and the edge's coordinates. Two chunks then
agree without either knowing the other, which keeps generation deterministic and
order-independent (ENG-05). Tethys should build its own version on top of its
simulated drainage. Undiscovered Worlds fixes problems afterwards; Tethys's
river geometry is right by construction, so it needs fewer fix-up passes.

### Idea 3 (medium value, phase 5 checks): a list of artifacts to test for

Undiscovered Worlds has a fix-up pass for each artifact its author kept hitting:

- diagonal-only water connections (`removediagonalwater`, `findcoastdiagonals`)
- unnaturally straight coasts and rivers (`removestraights`,
  `removeregionalstraightrivers`)
- rivers flowing out of the sea, and rivers that loop through lakes
- sinks and pools left behind after refinement (`removesinks`, `removepools`)
- floating mountains and lakes beside the sea

Tethys should not copy the fixes. These are the failure modes to write
**counted checks** for, the way it already counts leaking rivers.

### Idea 4 (low value): two-scale viewing

A global map with regional maps generated on demand is the same experience
Tethys plans with continent, region and block zoom. It confirms the design but
adds nothing new.

## Recommendation

1. Keep it as an **idea reference** for phases 4 and 5, and record it in those
   phases' research when they are planned.
2. For phase 4, design the climate stage from Idea 1: wind bands, moisture
   advection, orographic rain, two seasons, and a Köppen output layer.
3. For phase 5, design sub-cell refinement around edge-hashed crossing points
   (Idea 2), and add the Idea 3 artifacts as counted checks.
4. Do not adopt anything from its terrain, lake or landform code. It conflicts
   with Tethys's process-first rules.
