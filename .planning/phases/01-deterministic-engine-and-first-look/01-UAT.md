---
status: testing
phase: 01-deterministic-engine-and-first-look
source: [01-VERIFICATION.md]
started: 2026-11-18T20:35:00Z
updated: 2026-11-18T20:35:00Z
---

## Current Test

number: 1
name: Browser check of ROADMAP criteria 4 and 5 (01-07 Task 2 human-check, steps 1-6)
expected: |
  Start the server with `~/.cargo/bin/cargo run --release -p tethys-cli -- serve --port 8787` and type
  http://127.0.0.1:8787/?seed=42&k=0,0&stage=relief&layer=height into the address bar.
  (1) The page loads with the relief height map.
  (2) Pan and zoom work, and Previous/Next step through crust, uplift and relief. Switching layers works.
      The browser network panel shows no 403s.
  (3) The legend updates after changing the colour map, setting min/max, turning on log for crust/boundary_dist
      and toggling hillshade. Height legends read "m". Turning on log for relief/height shows the server's
      refusal reason in the status line, not just "Map image failed to load."
  (4) Clicking a cell on a mountain belt lists every stage in the inspector, with uplift above 0 and boundary_type 1.
  (5) With the override relief.noise_amplitude_m=0 the ranges stay. Adding uplift.belt_half_width_m=3000
      (or crust.blocks_per_side=5) moves them.
  (6) `curl -s -H 'Accept: application/json' "{address bar URL}"` returns the JSON twin.
awaiting: user response

## Tests

### 1. Browser check of ROADMAP criteria 4 and 5 (01-07 Task 2 human-check, steps 1-6)
expected: Steps 1-6 behave as described under Current Test: the map loads; pan, zoom and stepping work with no 403s; the legend updates and height legends read "m"; the WR-02 refusal reason appears in the status line; the inspector lists every stage; the ranges stay with zero noise and move with belt width or plate count; curl returns the JSON twin.
result: [pending]

### 2. Landform look: ranges and coast (advisory)
expected: Render relief/height for seed 42 at k 0,0 (default size), and for seed 1 at 4096 blocks with relief.noise_amplitude_m=0. Decide whether the belts look acceptable for a first look. The verifier saw belts with square or chevron-cut ends and a coast cut straight along one edge. A likely cause is that uplift jumps where the second-nearest plate seed changes. No criterion is broken, but Phase 3 erosion will read this uplift layer.
result: [pending]

### 3. Judgment-tier prohibitions sign-off
expected: Confirm each one. (a) No code copied from ~/repos/mine/rustApps/worldgen-reference; the only overlap is splitmix64, which is cited in hash.rs. (b) Acceptance seeds 1, 2 and 3 were not swapped to make tests pass. (c) Every vendored third-party file has an allowed licence and a THIRD_PARTY.md record. (d) The viewer has no second render path. The verifier's advisory verdict: no violation on any of the four.
result: [pending]

## Summary

total: 3
passed: 0
issues: 0
pending: 3
skipped: 0
blocked: 0

## Gaps
