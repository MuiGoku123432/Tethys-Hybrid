# Phase 3 rivers: direction (Portolan-style simulation)

9 December 2026 · Tethys · Decision DEC-P25-32. Feeds Phase 3 planning. Builds on [river-approaches-ftf-portolan.md](river-approaches-ftf-portolan.md), [phase-3-erosion-sources.md](phase-3-erosion-sources.md) and [portolan-approach-notes.md](portolan-approach-notes.md). We take ideas only; no code from any mod goes into Tethys.

## The direction
Tethys moves toward Portolan's approach. Rivers are **simulated over the whole baked world, never drawn or noise-carved**. Erosion carves the valleys first. Flow routing then decides where the water goes. Rivers become lines that store their own water height. A validation pass checks the network before any block is placed. FreeTerraForged's Uplift carver supplies the ideas for how the water looks and behaves in game.

## The pipeline as it would sit in Tethys
1. **Inputs.** These already exist: the tectonic height and uplift rate after 02.7/02.8, the erodibility classes, and the 800 m broad pass and 400 m regions.
2. **Fluvial erosion on the grid.**
   - Stream-power incision (rivers cutting down), solved by the Braun & Willett implicit method over a receiver graph. Each cell has one *receiver*, the neighbour it drains into.
   - Hillslope diffusion, plus a thermal collapse pass that keeps slopes from getting too steep.
   - The erosion multiplier comes from the existing erodibility classes.
   - This replaces the 10 Myr erosion *preview* as the real erosion.
3. **Depressions and lakes.**
   - Priority-flood gives every cell a drainage path.
   - Fill–Spill–Merge decides which basins hold lakes. Each lake has one water level, a spill saddle and an outlet, or is a closed basin.
   - Keep three separate numbers: the bed, the water surface and the spill level.
4. **Discharge.**
   - Accumulate runoff downstream to get the flow at each point. Until Phase 4 climate exists, runoff is uniform or a simple proxy. Climate rainfall replaces it later, so wet regions get bigger rivers.
5. **Network extraction.**
   - Channels are cells whose drainage area or discharge passes a physical threshold. Main rivers are forced through to the sea so they don't die out.
   - Trace the channels into polylines and smooth them.
   - Each vertex stores position, half-width, bed height, water height, discharge, curvature and the kind of source it starts from.
6. **Shaping.**
   - Width and depth come from discharge, checked against field hydraulic geometry (HyG; Clubb et al. for valley floors). Take care that big rivers don't collapse to one width.
   - Meanders form only on flat floodplains.
   - Knickpoints (sudden steepenings) become waterfalls and cascades.
   - Confluences are levelled.
   - Mouths are pinned to sea or lake level, flattened, and widened into estuaries.
   - Headwaters start narrow, with springs and lowland seeps.
7. **Water-level rules.**
   - Water never rises downstream and stays below both banks.
   - The steepest allowed gradient falls as rivers get wider, so wide rivers run flat.
   - A lake has one flat level.
8. **Validation.** Check for:
   - water running uphill;
   - discharge lost downstream;
   - detached tributaries;
   - dry gaps;
   - mouths ending on land;
   - infeasible profiles;
   - rivers that break or change outlet across a 400 m region edge.

   Report a pass or the faults kept.
9. **Block step at `block_height`.**
   - Find the nearest river line and carve the bed, banks and floodplain from its values.
   - Quantise the water to whole-block pools and steps, or to a smooth ramp. Pick the default after viewing both.
   - Water placement follows FreeTerraForged's Uplift recipe:
     - a flowing top block for a one-block step;
     - a falling column for bigger drops;
     - a sealed bank so water never has an open side;
     - ice by biome.
   - Each column carries a current, which stays non-zero on flat stretches.
10. **Outputs for later phases.**
    - A river-corridor mask and lake IDs for Phase 4 biomes, including the Streams Reflowing outlet tags (spike outlook items 1–2).
    - Per-column flow for currents.
    - A viewer layer that draws the same lines the game carves.

## What changes from today's plans
- **The erosion preview becomes the real erosion.** Its numbers, such as land above 3 km after erosion, will move. The 02.7/02.8 baselines remain the "before".
- **Plan 3 (block-scale detail).** The block-detail layer has to leave room for river carving. Rivers carve on top of detail, and detail is masked inside channels. This answers part of the user's plan 3 question: detail is a keeper layer, and rivers plug into it.
- **Cost.** A world takes about 10 minutes today. Routing and erosion over the whole world add to that. The Phase 3 estimate in `.planning/CREATION-TIME.md` was 4–34 min at 800 m, and needs re-checking against this pipeline.

## Open questions (for research and the user)
1. **Resolution.** Erode on the 800 m broad grid and refine at 400 m, or erode at 400 m? The trade-off is how well area is kept across scales (Pelletier 2010; Schott 2024) against time.
2. **How long to erode, and the size of K.** K is the erosion coefficient. Both must keep 02.7's land-height bands and not over-flatten belts.
3. **River density targets.** The user's FreeTerraForged fork found too few rivers: 36–67 % of land was more than 2 km from water.
4. **Pools or smooth surface,** and how a one-block step reads at about 5 m per block. Needs the viewer and an in-game look.
5. **Lakes before climate.** What water budget to use for closed basins before Phase 4.
6. **Deltas.** Neither mod builds them, so they are out of scope for now.
   Salt flats (playas), the dry beds of closed basins where water evaporates, are also post-POC. The user is open to them. They would come from this lake model once climate gives a water budget (STATE deferred items).
7. **Rerouting after erosion.** Does erosion change the drainage enough to need iterating routing and erosion more than once?
8. **Erosion inside the tectonic history, replacing the 02.8 crust sink** (user, 2026-12-10, DEC-P25-40). Plan 5's crust sink is a simple elevation-dependent denudation rule run during the 20 Myr sheet spread: crust above a threshold height wears away at a rate set by a timescale, with active belts spared. A coupled design would run stream-power erosion on the history grid (about 4.8 km cells), with isostatic rebound as crust is removed. Regional heights and landforms would then come from one process, and the sink's hand-set thresholds would go. Possible gains:
   - antecedent rivers cutting water gaps through rising ranges (passes for railways);
   - ranges that are wet on one side and dry on the other, once Phase 4 climate exists;
   - ridges and valleys that follow rock hardness instead of a fold texture;
   - erosion feeding back on belt width and height (the DEC-P25-39 "too wide" problem).

   Costs and open points:
   - The history grid only resolves the trunk network, so the 800/400 m fluvial pass above is still needed.
   - The extra per-step cost on the history grid has to be measured.
   - Coupling moves coast cuts, belt widths and heights, so the 02.7/02.8 baselines would need re-measuring.
   - It probably needs a phase of its own.

   Research question: what does it cost at the history grid, and does it improve passes and belt widths enough to replace the sink? Deferred past the POC; the sink stays for the POC.

Further research is being run separately (see the Codex brief recorded with DEC-P25-32).
