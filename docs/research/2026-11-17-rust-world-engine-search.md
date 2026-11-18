# Research brief: an existing Rust world engine (or something close)

**Status:** open. **Timebox:** about one focused session. **Owner:** user + agent (Claude/Codex).
Background: `docs/brainstorm/2026-11-17-origin.md`, `docs/brainstorm/2026-11-17-engine-and-poc-criteria.md`.

## Question

Is there an existing engine, preferably Rust, that Tethys can adopt, fork or borrow from?
It would simulate one **bounded landmass in an ocean** from a seed and produce coarse maps
that a Minecraft chunk generator reads. If nothing fits, which pieces (crates, papers,
reference implementations) should Tethys build on?

## What we're looking for

**Must have (or be cheap to add):**
1. Deterministic output from a seed, identical across runs and machines.
2. A bounded domain whose drainage ends at its own coast. Not an endless or tiling world.
3. **Real erosion**: stream-power/fluvial erosion, ideally implicit (FastScape-style).
   Height must not be noise plus blur.
4. **Hydrology that keeps lakes**: depressions are filled to an outlet and recorded, not
   flattened away. Every river reaches the sea or a lake, with no leaks.
5. Runs headless as a library or CLI. ~1M cells (8k continent at 8 blocks/cell) in under ~30 s
   on a desktop. ~4M cells feasible.
6. A licence that allows use in a distributed Minecraft mod (MIT/Apache/BSD/zlib, or similar).

**Strong plus:**
- Sediment transport and deposition (deltas, alluvial plains)
- Sea-level change (drowned valleys: rias, estuaries, archipelagos)
- Glacial carving (fjords)
- Rock hardness or strata that feed erosion
- Climate: temperature, precipitation, orographic rain shadow
- Plate or uplift model
- Per-stage outputs that can be inspected
- A viewer or debug UI
- Active maintenance, tests, benchmarks

**Disqualifiers:**
- Only per-point noise. This is the FTF limitation Tethys exists to escape.
- GPU-only with no CPU path. A server must be able to run it.
- No licence, or a non-commercial / copyleft licence that blocks mod distribution.
  Note these, don't discard them: they can still serve as algorithm references.

## Where to look

- Rust crates and GitHub: terrain, erosion, hydrology, fastscape, priority-flood, worldgen,
  tectonics.
- Non-Rust references worth porting:
  - fastscapelib (C++), Landlab and Badlands (Python)
  - Cordonnier et al. lake/erosion code
  - Barnes priority-flood (C++)
  - Portolan's published pipeline description
- Papers:
  - Braun & Willett 2013 (implicit stream power)
  - Cordonnier et al. 2016/2019 (large-scale terrain, lakes)
  - Barnes et al. 2014 (priority flood)
  - Génevaux et al. 2013 (river networks)
  - Schott et al. 2023 (large-scale terrain authoring)

## Already reviewed

- **vnovak404/worldgen** (cloned at `~/repos/mine/rustApps/worldgen-reference/`).
  - Good: viewer pattern, grid/RNG conventions.
  - Not a fit: no erosion, no lakes, D8 straight rivers, wrapping planet, no LICENSE file.
  - Details are in the brainstorm note.
- **JonathanCRH/Undiscovered_Worlds_Classic** (C++, GPL-3.0; cloned at
  `~/repos/mine/cppApps/undiscovered-worlds-reference/`).
  - Reference for ideas only (GPL). Rule-based painter: no erosion, random lakes.
  - Useful for phase 4 climate and phase 5 refinement. Details are in
    `2026-11-18-undiscovered-worlds-assessment.md`.

## Deliverable

`docs/research/2026-11-17-rust-world-engine-findings.md` containing:
1. **Comparison table**, one row per candidate:
   - name, link, language, licence, last activity
   - must-haves met (1–6)
   - strong pluses
   - rough speed at about 1M cells (if stated or measured)
   - verdict: adopt / fork / borrow pieces / reference only
2. **Recommendation**: adopt X, or build on pieces A+B+C. One paragraph on why.
3. **Gaps** no candidate covers, mapped to the paper or algorithm to implement.

Mark claims as *read in source*, *from docs* or *measured*. Run third-party code only
after the user approves it.
