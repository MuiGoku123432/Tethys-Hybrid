# Open design questions requiring human review

Collected from all tracks and deduplicated. Each has a recommended answer where the evidence supports one.
The first five block the migration's first step; the rest block later steps and are grouped by topic.

## Owner answers, 2026-12-10

- **Q1:** Try the new hierarchical architecture and see whether it can be made to work.
- **Q2:** This is a deviation and will probably live in a new repository. Most or all of the old decisions may be replaced.
- **Q3:** Unsure, and unsure a legacy baseline is needed at all under the new architecture.
- **Q4:** Scale is to be worked out later.
- **Q5:** No. This is a complete architectural swap. The old repository preserves the old work; only pieces that are legitimately useful carry over.

Effect on the other documents: `11-migration-strategy.md` was written as an in-place migration with a
frozen legacy profile and is superseded on those points. The target is drawn in
`tethys-new-architecture.html`.

## Blocking: needed before S0 can close

**Q1. Is "effectively infinite" a deliberate reversal of DEC-02 and DEC-P22-01, and is a tiling of
ocean-separated macroregions an acceptable way to meet it?**
Recommended: yes to both. Land-crossing boundaries stay a later research item.
Source: `04-literature/infinite-hierarchical-regions.md`, `01-existing-architecture/history-and-decisions.md`.

**Q2. Finish phases 02.8 and 3 to 6, or replace them with the new milestones?**
Recommended: replace, mapping the existing Phase 3 onto the first step (rivers and lakes), and keep the
existing decision register, extended, not restarted.

**Q3. Which single configuration is the frozen "legacy" baseline: all-default, or `--preset breathe`?
May the per-tile path and its byte pins be retired?**
No recommendation on the preset; it is a judgement about which terrain you consider the reference.
Recommended: retire the per-tile pins.

**Q4. Confirm the scale facts.** Code says 25 m per block, 16-block cells, 5 m per block vertical,
Y −512..2031; the README and DESIGN.md say 50 m, 8-block cells and Y 1024. Which is intended going forward?

**Q5. Must saves made before an engine change still open afterwards?**
Today they cannot. Recommended: yes, through per-stage keys and a frozen legacy profile.

## World and scale

**Q6. Relief.** The vision asks for 400 to 1,500 blocks of relief and valleys 200 to 800 blocks wide; the
record caps relief at 300 blocks. These conflict in one cross-section. Which relief is meant, and is the
slope it implies acceptable to walk?

**Q7. Scale method.** Simulate directly in playable units (extending DEC-P25-39's lateral scale factor),
or simulate in physical units and warp afterwards as DESIGN §7 says?
Recommended: playable units, after a one-day numerical check of the symmetry argument.

**Q8. Macroregion budget.** What creation time, memory and disk are acceptable per macroregion? The
record has a 60-minute ceiling and a 12 to 20 minute target, measured on an M2 Max. Which machine is the
reference?

## Data and AI

**Q9. Does DEC-A18 stand?** It says real datasets are calibration targets, never inputs or shipped assets.
DESIGN §6 and §7 contradict it. Recommended: keep it for the product path; relax it only inside the
research lane.

**Q10. Licence allow-list.** Extend `THIRD_PARTY.md` to CC BY and the Copernicus DEM licence? Must the
corpus stay usable commercially? What may ship: statistics only, weights, or nothing derived from real data?
Recommended: extend the list, stay commercial-capable, ship statistics only for now.

**Q11. Determinism policy for anything learned.** Options: offline precomputed artefacts only; a bit-exact
pure-Rust kernel; preview only, never saved; or give up bitwise identity for ML profiles.
Recommended: nothing learned in the canonical path until a bit-exact kernel is shown on both CPU families.

**Q12. Drop the erosion surrogate and PhysicsNeMo as the first AI pilot?**
Recommended: yes, on the measurements in `07-ai/`.

**Q13. May GPL solvers be run offline to produce validation or training data?** Whether their output and
any weights are derivative works is a legal question (see Q25).

## Physics

**Q14. Is a slope exponent of n = 1 acceptable?** The direct sediment, glacial and analytical solvers
assume it. Recommended: yes.

**Q15. Waterfalls.** Are falls from rock steps and hanging valleys enough, or are migrating knickpoints
wanted? The second needs a different numerical scheme.

**Q16. May the history clock change to physical rates?** It moves every world's bytes. Needed for coupled
evolution, not before.

**Q17. Where does the surface live during the history:** on the plates' own rasters, or on a fixed grid
remapped each step? Recommended: decide by a small experiment.

**Q18. Scope confirmation.** Deltas, salt flats, islands and coasts were deferred post-POC on the same day
the new vision made them core. Confirm they move to core, and in which order.

## Minecraft

**Q19. Far reads.** Should `getBaseHeight` and the noise router block until a region is built, or answer
provisionally? Structures and `/locate` depend on the answer.

**Q20. Streams Reflowing.** Contact the author about a signed integration? Recommended: not yet; own the
current field first.

**Q21. LOD.** Confirm Distant Horizons as the primary target, and whether the external TethysVoxy add-on is
in scope at all.

**Q22. Small policies.** Highland ice (vanilla freezes above a fixed height); sea level 64 against
vanilla's 63; the beardifier (terrain shaping around structures).

## Studio

**Q23. Frontend.** Accept the custom wgpu renderer inside the existing app as the default candidate with a
bake-off against Bevy? Give Godot a one-day check or rule it out? Recommended: default to wgpu, bake off
against Bevy, rule Godot out.

**Q24. Studio details.** Is an opt-in loopback agent port inside Studio acceptable? Default view in true
proportions or block proportions (they differ five times vertically)? Which seeds are the fixture worlds?
May a chunk-dump hook go into the mod's test harness for the conformance test? Retire the roadmap's
browser blocky view in favour of Studio?

## For a lawyer, not the owner

**Q25.** Are trained weights a derivative of their training data? Are summary statistics of a licensed
dataset free facts? Is the output of a GPL solver, and a model trained on it, free of the GPL? Does the
Copernicus DEM liability sentence have to reach players? Every track that touched these marked its
reading as an assumption.
