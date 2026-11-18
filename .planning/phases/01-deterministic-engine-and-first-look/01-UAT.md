---
status: complete
phase: 01-deterministic-engine-and-first-look
source: [01-VERIFICATION.md]
started: 2026-11-18T20:35:00Z
updated: 2026-11-18T20:05:32.301Z
---

## Current Test

[testing complete]

## Tests

### 1. Browser check of ROADMAP criteria 4 and 5 (01-07 Task 2 human-check, steps 1-6)
expected: Steps 1-6 behave as described under Current Test: the map loads; pan, zoom and stepping work with no 403s; the legend updates and height legends read "m"; the WR-02 refusal reason appears in the status line; the inspector lists every stage; the ranges stay with zero noise and move with belt width or plate count; curl returns the JSON twin.
result: pass
notes: User: "I mean it works". The viewer UI quality is a separate concern and moves to a new viewer UI phase (user prefers a native Rust egui application).

### 2. Landform look: ranges and coast (advisory)
expected: Render relief/height for seed 42 at k 0,0 (default size), and for seed 1 at 4096 blocks with relief.noise_amplitude_m=0. Decide whether the belts look acceptable for a first look. The verifier saw belts with square or chevron-cut ends and a coast cut straight along one edge. A likely cause is that uplift jumps where the second-nearest plate seed changes. No criterion is broken, but Phase 3 erosion will read this uplift layer.
result: issue
severity: major
reported: "its pretty terrible looking lol like genuinely aweful looking terrain" / "something I think is wrong with our phase one continental base especially if this is meant to be carried forward it looks nothing like a legit contenant"
retest: "I mean this looks definately much better mountains look super weird still" (after 01-08 seamless belts, 01-09 continent footprint)
observed: (crust/base_height, seed 42, k 0,0) The footprint is a union of a few smooth ellipses (blobby, circular lobes). The right-hand coast is cut in a straight line by the edge-margin cap. Plate boundaries appear as straight grooves and ridges with square or chevron-cut ends (uplift jumps where the second-nearest plate seed changes). The interior is a flat plateau carrying only a noise texture.

### 3. Judgment-tier prohibitions sign-off
expected: Confirm each one. (a) No code copied from ~/repos/mine/rustApps/worldgen-reference; the only overlap is splitmix64, which is cited in hash.rs. (b) Acceptance seeds 1, 2 and 3 were not swapped to make tests pass. (c) Every vendored third-party file has an allowed licence and a THIRD_PARTY.md record. (d) The viewer has no second render path. The verifier's advisory verdict: no violation on any of the four.
result: pass
notes: User: "any copied code needs to be cited and I think you did good on that and them maintaining their license is also good". Evidence reviewed in session: splitmix64 cited to Vigna public-domain source in hash.rs; seed loops only ever added as [1, 2, 3] / 1..=3 in git history; THIRD_PARTY.md records viridis, vik, font8x8, Leaflet (sha256 matches), htmx; image code only in tethys-cli/src/render.rs.

## Summary

total: 3
passed: 2
issues: 1
pending: 0
skipped: 0
blocked: 0

## Gaps

- gap_id: G-01-2
  truth: "The continental base reads as a plausible continent and can be carried forward into Phase 3 erosion"
  status: resolved
  reason: "User reported the continent looks nothing like a real one. Footprint = union of smooth ellipses, coast cut straight by the edge-margin cap, plate boundaries are seamed grooves with square or chevron-cut ends, flat plateau interior."
  severity: major
  test: 2
  artifacts: [tethys-engine/src/stages/crust.rs, tethys-engine/src/stages/uplift.rs, tethys-engine/src/stages/relief.rs]
  missing: ["a continent-shaped footprint (irregular, fractal coast; no geometric lobes)", "a smooth falloff toward the domain edge instead of a straight cap", "uplift continuous across plate cells, so belts taper with no seams"]
  resolved_by: 01-09-PLAN.md
  resolved_at: 2026-11-18

## Deferred Follow-Ups

- test: 2
  idea: "What is phase 2 because I feel like the contents and the mountains and uplift and plate tectonics need more research and accuracy and consideration because like what are those things in the middle lakes? how are bays and fjord and stuff like that gonna be handled later" -- belts are straight, constant-width tubes with round end caps; plates are random Voronoi cells unrelated to the continent; interior ocean pockets come from the footprint field dipping below zero. Route: insert researched phase 01.2 Tectonic continent base before Phase 3.
  deferred_at: 2026-11-18
