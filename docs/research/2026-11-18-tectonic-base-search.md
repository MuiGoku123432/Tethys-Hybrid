# Research brief: a tectonic continent base (Phase 01.2)

**Status:** answered (findings and decisions 1-15); vertical scale still open. **Timebox:** about one focused session. **Owner:** user + agent (Claude).
Background: `.planning/ROADMAP.md` (Phase 01.2), `.planning/phases/01-deterministic-engine-and-first-look/01-UAT.md` (test 2),
`docs/vision/2026-11-17-tethys-vision-v0.1.md`.

## Why

The Phase 1 "plate-lite" base is a placeholder (DEC-P1-01). Plates are a Voronoi tiling of the
whole square, unrelated to the continent. Belts are distance-to-segment tubes: constant width,
one crest, round end caps. Only convergent boundaries do anything. Off-belt land is a flat 250 m.
Interior seas are footprint noise. This is the foundation everything else erodes, drains and
grows on, so it has to be right.

## Decisions made before research (user, 2026-11-18)

1. **Approach: kinematic history first.** Plates with motion over a few epochs; boundary type
   from relative motion; rules turn each setting into crust, rock and uplift. If that fails to
   look and act real, fall back to a fuller physical simulation.
2. **Horizontal scale may be compressed further** than 20 m per block, so a landmass holds
   several tectonic settings and stays fun to explore (no tens of thousands of blocks to reach
   a mountain).
3. **A real history,** not a snapshot: old worn ranges, accreted terranes, failed rifts,
   geological memory that later feeds rock strata.
4. **Shape the seafloor too:** trenches, ridges, shelves, island arcs.
5. **Fidelity bar:** looks, feels and acts realistic. Not the most scientifically accurate model
   possible.

Added after the first findings review (user, 2026-11-18):

6. **Scale is configurable.** Settle horizontal scale first; vertical scale follows from it,
   also as a setting.
7. **Not everything has to fit on one continent.** Variety can come across continents: one
   landmass may show one or two tectonic settings, another something else.
8. **Ridge structure starts rule-based** (per-setting fold, rift and strike-slip patterns drawn
   into the uplift field). Move to emergent folding if it shows issues or doesn't feel right.
9. **History depth: two Wilson cycles to start** (open, close, collide, twice), configurable.
10. **Plates: 4-8 per continent,** random from the seed (one or two continental fragments,
    oceanic plates, sometimes a microcontinent or arc).
11. **Seafloor fade:** simulate the whole cell; near the cell edge, fade smoothly to plain
    abyssal depth so ocean between continents is seamless.
12. **Hotspots later,** after 01.2.
13. **Erosion preview in 01.2:** a fast analytical stream-power preview (Tzathas 2024 approach),
    clearly labelled in the viewer as a preview, toggleable, read by nothing downstream.
14. **Success test** accepted as proposed (findings section 9, item 8): counted checks plus a
    20-30 seed visual survey with user sign-off, and a viewer **cross-section tool**.
15. **Horizontal scale default: 50 m per block,** with 80 as the survey comparison. Continent
    spacing may change with it; vertical scale follows.

## Questions

1. **Prior art.** How do procedural generators and papers model plates and orogens? Which use a
   kinematic or history-based approach, which simulate, and what does each produce (layers,
   quality, speed, controllability, licence)?
2. **Geology rules.** For each setting (ocean-continent and ocean-ocean subduction,
   continent-continent collision, continental rift and failed rift, transform with
   transpression and pull-apart, passive margin, hotspot, terrane accretion), what is the
   characteristic geometry: widths, distances, heights, cross-section asymmetry, along-strike
   variation, and how the belt ends?
3. **Why ridges are many, curved and uneven.** Fold-and-thrust belts, critical taper, arc
   curvature, segmentation, oroclines, along-strike height variation.
4. **Elevation from crust.** Isostasy (crust thickness and density to elevation), flexure and
   foreland basins, seafloor depth from age, continental hypsometry.
5. **History.** Wilson cycle, terrane accretion, how old orogens look after erosion, how to
   carry history into a rock or lithology layer.
6. **Scale.** What horizontal compression keeps a multi-setting landmass playable, and what it
   does to real widths (orogens 200-700 km, arc-trench gaps 100-300 km).
7. **Fit with Tethys.** Determinism, finite closed continent in an endless ocean, stage
   contract, Phase 3 erosion input (uplift rate), DEC-A09 strata, speed at 1M-4M cells.

## Deliverable

`docs/research/2026-11-18-tectonic-base-findings.md`:
1. Prior-art table: name, link, licence, approach, outputs, verdict.
2. Per-setting rule sheet with numbers to start from.
3. A recommended model for the 01.2 crust/tectonics stages: inputs, steps, output layers.
4. Scale recommendation.
5. Open questions for discuss-phase.

Mark claims as *read in source* (S), *from docs or papers* (D) or *my estimate* (E). Run
third-party code only after the user approves it. GPL code is reference only.
