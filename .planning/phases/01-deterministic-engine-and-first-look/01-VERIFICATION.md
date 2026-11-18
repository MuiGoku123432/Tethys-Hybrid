---
phase: 01-deterministic-engine-and-first-look
verified: 2026-11-18T19:46:26Z
status: human_needed
score: 18/19 must-haves verified
covered_files: [".planning/phases/01-deterministic-engine-and-first-look/01-01-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-01-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-02-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-02-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-03-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-03-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-04-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-04-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-05-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-05-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-06-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-06-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-07-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-07-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-08-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-08-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-09-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-09-SUMMARY.md", "Cargo.toml", "THIRD_PARTY.md", "rust-toolchain.toml", "tethys-cli/Cargo.toml", "tethys-cli/assets/app.css", "tethys-cli/assets/app.js", "tethys-cli/assets/htmx.min.js", "tethys-cli/assets/leaflet.css", "tethys-cli/assets/leaflet.js", "tethys-cli/src/main.rs", "tethys-cli/src/render.rs", "tethys-cli/src/render/tables.rs", "tethys-cli/src/serve.rs", "tethys-cli/tests/determinism.rs", "tethys-cli/tests/render.rs", "tethys-cli/tests/serve.rs", "tethys-engine/Cargo.toml", "tethys-engine/clippy.toml", "tethys-engine/src/continent.rs", "tethys-engine/src/determinism.rs", "tethys-engine/src/hash.rs", "tethys-engine/src/lib.rs", "tethys-engine/src/mapfile.rs", "tethys-engine/src/params.rs", "tethys-engine/src/pipeline.rs", "tethys-engine/src/stages.rs", "tethys-engine/src/stages/crust.rs", "tethys-engine/src/stages/relief.rs", "tethys-engine/src/stages/uplift.rs", "tethys-engine/tests/continent.rs", "tethys-engine/tests/uplift_relief.rs"]
covered_digest: "v4:sha256:178172a41dfda4b46770ea285089c4b6ab7a892de1e7bba9d53db31a6cc210ec"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: human_needed
  previous_score: 18/19
  gaps_closed: []
  gaps_remaining:
    - "UAT test 2 gap truth: 'The continental base reads as a plausible continent and can be carried forward into Phase 3 erosion'. This is a developer judgment. It is the 01-09 end-of-phase human check (see human_verification)"
  regressions: []
  notes:
    - "This run re-checks the code-review fixes bf25717 (WR-01, tests/continent.rs) and f50b811 (WR-02, stages/crust.rs and tests/continent.rs). They made the previous report stale. Both review findings are now fixed, and they leave the advisory list."
    - "e36b4d0 (README, docs/assets) and bd3a487 (LICENSE, README) touch no covered file."
advisory:
  - finding: "The fractal coast collapses the continental margin to a single cell in places. Where a belt meets the coast, the final height drops by up to 5.9 km between two adjacent cells"
    category: other
    reason: "The finest coast-noise octave is 0.6 cells long at 512 cells and 1.9 cells at 1630, so the footprint pseudo-distance s jumps between neighbouring cells. Seed 1 at 4096 blocks: 2547 adjacent pairs differ by more than 1 km in crust/base_height. The largest step is 3355 m (shelf or slope straight to abyss). Uplift's land mask follows base_height, so uplift steps by 2810 m at (140,323). Final relief/height steps by 5935 m at (140,326), and 480 final-height coast cells sit next to water deeper than 1000 m. Seed 42 k 0,0: final height steps by 4710 m at (899,372), and 18875 base_height pairs step by more than 1 km. No must-have bounds this, because the 250 m seam gate counts only land-to-land pairs. It is a plausibility and Phase 3 erosion-input question, so it goes to the human check. The WR-02 fix does not change this: this run's renders of both continents are byte-identical to the ones measured before the fix."
    evidence_status: "measured by the previous verifier run (node map-file parse of release generate output); the inputs are unchanged, as the byte-identical renders show; no failing test"
  - finding: "The WR-02 rejection depends on the cache. A crust file cached before f50b811 for a combination that is now rejected is still served on a cache hit. CrustParams::validate also still accepts edge_margin_frac 0.30, and run then rejects it at small sizes"
    category: other
    reason: "The check must run inside Crust::run because it needs side_m, so validate cannot reject it. code_version stayed at 4 on purpose, because default output bytes did not change. Both points are disclosed in 01-REVIEW-FIX.md. They matter only for stale caches and for non-default --set values."
    evidence_status: "code read and disclosed in the fix report; no failing test"
human_verification:
  - test: "01-09 Task 2 deferred human check (harvested). Open target/gap-look/s42_k0_0_relief_height.png, s42_k0_0_crust_base_height.png, s42_k0_0_uplift_uplift.png and s1_k0_0_relief_height.png (seed 1, 4096 blocks, zero noise). This run re-rendered all four from HEAD after the WR-02 fix, and they and their sidecars are byte-identical to the files in target/gap-look. Then run `~/.cargo/bin/cargo run --release -p tethys-cli -- serve --port 8787` and open http://127.0.0.1:8787/?seed=42&k=0,0&stage=crust&layer=base_height. Step to uplift and relief with hillshade on, and click a cell on a mountain belt."
    expected: "(1) The coast is irregular and fractal, with no recognisable elliptical lobes. (2) No coast runs straight along a domain edge, and the land sits inside a deep-ocean ring. (3) Belts follow plate boundaries and taper smoothly at their ends, with no square or chevron cuts and no straight seams. (4) Under crust, the inspector lists convergent_dist, convergent_rate, divergent_dist and divergent_rate, with the distances in m. (5) The developer judges the continental base plausible enough to carry into Phase 3 erosion. If the only objection left is the flat interior, record it as a new gap. Non-authoritative verifier look: (1) holds on seed 42, which also has inland seas and pixel speckle along the coast. (2) holds on seed 42, but seed 1 at 4096 blocks still has a rounded-square envelope, with near-straight west and north coasts, as the 01-09 executor warned. (3) Belt ends are now rounded, with no chevrons, but belts read as straight, constant-width capsules, and seed 1 shows straight shading bands along its rift segments."
    why_human: "Landform plausibility is aesthetic: 01-02 D7, 01-05 D7 and 01-09 D6 are marked human_judgment. The coast-ratio, straight-run and seam gates bound the defects but cannot accept the look."
  - test: "Decide whether the coastal margin cliffs are acceptable as Phase 3 erosion input. Look at the north end of the vertical belt in s42_k0_0_relief_height.png, near cell (899,372), and at the west coast of s1_k0_0_relief_height.png, near (140,326)."
    expected: "The developer either accepts single-cell drops of several km where belts meet the coast, or files them as a new gap. If it becomes a gap, a measurable predicate is 'no 4-adjacent final-height step above X m within the margin band', fixed by limiting coast-noise octaves to the cell size or by building the uplift land mask from a smoothed footprint."
    why_human: "No must-have covers margin continuity. Whether a 3-6 km one-cell cliff is a defect or an accepted look that erosion will fix is a design decision. Measurements are in the advisory section."
  - test: "Sign off the judgment-tier prohibitions. UAT test 3 is still pending, and 01-08 and 01-09 add two more. (a) No code was copied from ~/repos/mine/rustApps/worldgen-reference (01-01, 01-02, 01-04, 01-08, 01-09). (b) Seeds 1, 2, 3 and 42 were not swapped, and the 250 m, metres_per_cell + 0.5 m, 1.05, max(48, w/16) and +4-cell bounds were not loosened (01-04, 01-08, 01-09). (c) Every vendored file has an allowed licence and a THIRD_PARTY.md record. (d) The viewer has no second render path."
    expected: "The developer confirms each one. Non-authoritative verifier verdict: no violation. (a) A grep of the reference for the new symbol names finds only the generic names `gradient_noise` and `fbm` (f32 and u32-seed signatures, unlike Tethys's f64 versions) and a constant also named `SALT_COAST`, with a different value. Tethys's crust noise is a marked duplicate of relief.rs, which dates from 01-04. (b) No seed loop or bound line changed in uplift_relief.rs after e85d612, and no seed was removed from either test file since a6f1935. The WR-01 fix (bf25717) only adds assertions: a land fraction in 0.10..=0.75 on all 12 coast cases, a non-empty coarse coast, and a land-found check. The 1.05, max(48, w/16) and +4-cell bounds and the seed lists are byte-unchanged in `git diff ef531d4 HEAD -- tethys-engine/tests/continent.rs`. (c) and (d): no vendored file, file in tethys-cli/src or asset changed in the gap-closure plans or the review fixes."
    why_human: "Judgment-tier prohibitions need explicit human resolution (ADR-550 D4). The verifier's verdict above is advisory."
  - test: "Confirm the WR-02 cutoff MIN_LAND_RADIUS = 0.15 (tethys-engine/src/stages/crust.rs). Crust::run rejects r_safe = 0.5 - edge_margin_frac - (shelf_width_m + slope_width_m) / side_m below 0.15 with EngineError::Stage."
    expected: "The developer accepts 0.15 or picks another value. This run measured the cutoff through the release CLI. Defaults pass (the smallest default radius is 0.295, at 4096 blocks). `--set crust.edge_margin_frac=0.30` at 4096 blocks now fails with exit 1 and 'falloff radius 0.115, need at least 0.15', although validate allows 0.05..=0.30. The same value at 16384 blocks still generates. `world.experimental_small_sizes` at 256 blocks with default widths now fails with 'falloff radius -0.987'. Before the fix it returned an all-ocean continent. So the advertised 0.30 upper bound for edge_margin_frac is not usable at 4096 blocks. If that is unwanted, lower the cutoff, or tighten the validate range so the two agree."
    why_human: "The fixer flagged the threshold as a judgment call taken from the review's suggestion (01-REVIEW-FIX.md, WR-02). It sets which parameter combinations users can reach. No requirement fixes the number."
---

# Phase 1: Deterministic Engine and First Look Verification Report

**Phase Goal:** A developer can generate a bounded, deterministic continent for any `(seed, k)` and look at it stage by stage, from the CLI and in a local browser viewer.
**Verified:** 2026-11-18T19:46:26Z
**Status:** human_needed
**Re-verification:** Yes. This run follows the code-review fixes bf25717 (WR-01) and f50b811 (WR-02), which made the previous report (human_needed, 18/19) stale. It uses that report as the baseline. It re-checks everything the fixes could affect and re-runs the full phase gate.

## What changed since the last report

| Commit | Files | Effect |
|--------|-------|--------|
| bf25717 (WR-01) | tethys-engine/tests/continent.rs | `coast_cases` asserts a land fraction in `0.10..=0.75` on each of the 12 coast continents. `coast_is_fractal_not_smooth_lobes` asserts a non-empty coarse coast before it divides. `land_stays_clear_of_the_edge_margin` asserts that land was found. These are test-only assertions, and no bound or seed changed. |
| f50b811 (WR-02) | tethys-engine/src/stages/crust.rs, tethys-engine/tests/continent.rs | New `MIN_LAND_RADIUS = 0.15`. `Crust::run` computes `r_safe` and returns `EngineError::Stage { stage: "crust" }` below the cutoff. The check comes before any per-cell work: only the pure `ellipses()` call runs before it. New test `margins_that_leave_no_room_for_land_are_rejected`. code_version stays 4. |
| e36b4d0, bd3a487 | README.md, LICENSE, docs/assets | Not phase code, and not covered files. |

`git diff ef531d4 HEAD --stat -- tethys-engine tethys-cli Cargo.toml Cargo.lock` lists only those two files (52 insertions, 3 deletions). The working tree's engine and CLI equal HEAD.

**Does WR-02 change output for valid inputs?** No. The rejection branch returns early and leaves the accept path untouched. This run proved it on output bytes. All four look-set renders from HEAD are byte-identical, PNG and sidecar, to the pre-fix renders in `target/gap-look` (written at 5bc925b): seed 42 relief/height, crust/base_height and uplift/uplift, and seed 1 relief/height at 4096 blocks with zero noise. The coast metrics this run printed (ratios, land fractions, edge slack, straight runs) match the previous report exactly.

## Goal Achievement

### Observable Truths

ROADMAP success criteria (the contract):

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | `tethys` with seed and k writes versioned per-continent map files for a closed 4k-16k continent surrounded by ocean, one file per stage, each with a schema version | ✓ VERIFIED | Unchanged code path for valid input (byte-identical renders). `every_continent_of_the_3x3_grid_is_closed_by_ocean`, `ocean_ring_holds_on_final_height` and `edge_band_is_abyss_by_construction` pass in this run. Release `generate --through crust` at 4096 blocks (defaults) and at 16384 blocks both compute. |
| 2 | 3x3 grid in shuffled orders plus rerun is byte-identical; the hash comparison reports no differences | ✓ VERIFIED | This run: `cargo test --release -p tethys-cli --test determinism -- --include-ignored` gives `grid_is_byte_identical_across_orders_and_processes ... ok` (35.10 s). Release `check-determinism --seed 7`: 3 orders, 36 files per tree, `differences: 0`, exit 0. |
| 3 | `tethys render` writes a PNG with legend and scale plus a JSON sidecar, and `layers.json` lists name, units, meaning and valid range per layer | ✓ VERIFIED | This run rendered 4 PNGs and sidecars (schema_version 1, units "m"), byte-identical to the baseline. The 5 render tests pass. |
| 4 | Viewer: step stages, pan and zoom, heat map with legend, range, log and hillshade, click a cell for values at every stage; `Accept: application/json` twin | ✓ VERIFIED | The developer passed UAT test 1 in a browser. tethys-cli/src and assets are unchanged by the fixes. The 23 serve tests pass. |
| 5 | Heights in metres in layers and legends; ranges follow uplift belts, stay at zero noise, move with uplift parameters | ✓ VERIFIED | `zero_noise_height_is_base_plus_uplift_bit_for_bit`, `belts_rise_on_convergent_boundaries`, `ranges_move_with_plate_and_uplift_parameters` and `noise_perturbs_detail_but_never_places_ranges` all pass in this run. |

Gap-closure must-haves (01-08):

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 6 | No 4-adjacent land pair steps by more than 250 m in uplift (seeds 1-3 at 4096 blocks, seed 42 at k 0,0) | ✓ VERIFIED | `uplift_has_no_seams_on_land` ok. Uplift input bytes are unchanged (byte-identical uplift render), so the baseline's 123.1 m and 129.0 m measurements still hold. |
| 7 | Exact Voronoi segments, unchanged classing rule, boundary_dist 1-Lipschitz | ✓ VERIFIED | `plate_distance_layers_are_continuous` ok. `edges`/`segment_dist` are untouched by the diff. |
| 8 | D-11 belt kernel with blended continuous rate and rounded taper | ✓ VERIFIED | uplift.rs unchanged. `segment_dist_beyond_an_end_is_the_endpoint_distance` is in the passing lib suite (49). |
| 9 | Criterion 5 still holds unchanged; seeds not swapped | ✓ VERIFIED | See truth 5. The fix diff contains no seed or bound line. |
| 10 | crust code_version 4, uplift 2; relief unchanged; SCHEMA_VERSION 1; relief-only change restarts from relief | ✓ VERIFIED | The diff does not touch `code_version`. `relief_only_change_restarts_from_relief` ok. |
| 11 | Only allowed float ops; ascending order; strict ties; release determinism holds | ✓ VERIFIED | The new check uses only subtraction, division and `<`. Clippy `-D warnings` passes with the determinism bans. Release determinism passes. |
| 12 | convergent_dist and divergent_dist declare "m"; layers.json lists the four new layers | ✓ VERIFIED | Unchanged. `height_like_layers_are_in_metres` ok. |

Gap-closure must-haves (01-09):

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 13 | Coast ratio >= 1.05 on 12 fixed continents | ✓ VERIFIED | `coast_is_fractal_not_smooth_lobes` ok, at 1.371-1.584. This is no longer vacuous: WR-01 now asserts a land fraction of 0.10-0.75 (observed 0.118-0.194) and a non-empty coarse coast. |
| 14 | Land at least the margin line + 4 cells from the edge; no equal first-land run above max(48, w/16) | ✓ VERIFIED | `land_stays_clear_of_the_edge_margin` (slack 30.25-138.25 cells, and now asserts that land exists) and `coast_never_runs_straight_along_a_domain_side` (runs 10-15) ok. |
| 15 | Ocean ring by construction; closure and final-height ring tests pass; unit proof at extreme parameters | ✓ VERIFIED | `edge_band_is_abyss_by_construction` ok. The proof calls `footprint_s` directly, so the new `run` guard does not short-circuit it. WR-02 only removes inputs (it rejects combinations with r_safe < 0.15), so the by-construction argument for accepted inputs is unchanged. |
| 16 | Coast noise shapes only the footprint; criterion-5 and 01-08 seam tests pass | ✓ VERIFIED | All 9 uplift_relief tests pass. |
| 17 | Hand-written gradient noise; determinism checks clean | ✓ VERIFIED | The noise code is untouched by the diff. Clippy is clean, release determinism passes, and check-determinism reports 0 differences. |
| 18 | crust code_version 3 -> 4; relief.rs unchanged | ✓ VERIFIED | As truth 10. |
| 19 | Human check: the developer judges the coast, edge, belts and inspector, and whether the base carries into Phase 3 | ? HUMAN | Harvested `<human-check>` from 01-09 Task 2. See Human Verification 1 and 2. |

**Score:** 18/19 truths verified (0 present-but-behavior-unverified; 1 awaiting developer judgment)

Plans 01-01 to 01-09: in this run, `verify.artifacts` passes 40/40 and `verify.key-links` passes 27/27, with exit 0 on all nine plans.

### Review-fix checks (WR-01, WR-02)

| Finding | Claim in 01-REVIEW-FIX.md | Verified | Evidence |
|---------|---------------------------|----------|----------|
| WR-01 | Coast tests can no longer pass on zero land | ✓ | The three assertions are present in the diff, and all three coast tests pass with them. The land-fraction guard runs in `coast_cases`, so all three tests get it. |
| WR-02 | Margins that leave no room for land are rejected by name | ✓ | `margins_that_leave_no_room_for_land_are_rejected` ok. The CLI prints `error: stage crust: crust.edge_margin_frac + crust.shelf_width_m + crust.slope_width_m leave no room for land at side 81920 m (falloff radius 0.115, need at least 0.15)` and exits 1. |
| WR-02 | Valid defaults unchanged, code_version 4, determinism unchanged | ✓ | The 4 look-set renders are byte-identical to the pre-fix renders. Release determinism and check-determinism pass. code_version is untouched. |
| WR-02 | edge_margin_frac 0.30 rejected at 4096 blocks, accepted at 16384 | ✓ | 4096: exit 1, radius 0.115. 16384: crust computed in 1362 ms. |
| WR-02 | Experimental 256-block worlds with default widths are now rejected | ✓ | `--set world.experimental_small_sizes=true` at 256 blocks gives "falloff radius -0.987", exit 1. |
| WR-02 | The 0.15 cutoff needs human confirmation | → Human Verification 4 | |

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `tethys-engine/src/stages/crust.rs` | crust v4: segments, continuous fields, `footprint_s`, plus the WR-02 land-room guard | ✓ VERIFIED | `MIN_LAND_RADIUS` and the guard are in `Crust::run`, which PIPELINE runs. No debt markers. |
| `tethys-engine/src/stages/uplift.rs` | uplift v2 from continuous fields | ✓ VERIFIED | Unchanged |
| `tethys-engine/tests/uplift_relief.rs` | seam and continuity tests | ✓ VERIFIED | Unchanged, 9 pass |
| `tethys-engine/tests/continent.rs` | coast regression tests, land guards, WR-02 regression test | ✓ VERIFIED | 19 tests (was 18), all pass. No debt markers. |
| `tethys-cli/tests/render.rs` | metre units for new layers | ✓ VERIFIED | Unchanged, 5 pass |
| Plans 01-01 to 01-07 artifacts | engine, render, serve, assets | ✓ VERIFIED | Unchanged; gsd-tools passes |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| uplift.rs | crust.rs | inputs crust/base_height, convergent_dist/rate, divergent_dist/rate | ✓ WIRED |
| `Crust::run` | `edges()` / `segment_dist()` / `footprint_s()` | unchanged; the guard precedes them | ✓ WIRED |
| `Crust::run` guard | `EngineError::Stage` → CLI `error: stage crust: …`, exit 1 | `?` propagation through the pipeline | ✓ WIRED (exercised via the release CLI) |
| crust.rs noise | hash.rs | `hash(seed, SALT_COAST/WARP_U/WARP_V, …)` | ✓ WIRED |
| serve.rs layer list / inspector | stage outputs | `for stage in PIPELINE … stage.outputs()` | ✓ WIRED |
| All plans' key_links | | gsd-tools | ✓ 27/27 WIRED |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| crust/base_height render | footprint and margin profile | `footprint_s` per cell | Yes, byte-identical to the baseline | ✓ FLOWING |
| uplift/uplift | belts and rifts | crust continuous fields → kernel | Yes, byte-identical to the baseline | ✓ FLOWING |
| relief/height | base + uplift + noise | crust → uplift → relief | Yes, byte-identical (seed 42, and seed 1 at zero noise) | ✓ FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Format | `cargo fmt --all -- --check` | exit 0 | ✓ PASS |
| Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | exit 0, 0 warning/error lines | ✓ PASS |
| Debug suite (single run) | `cargo test --workspace -- --nocapture` | exit 0: cli 12, render 5, serve 23, engine lib 49, continent 19, uplift_relief 9; 0 failed, 1 ignored (release-only determinism) | ✓ PASS |
| Named gap, criterion and fix tests | grep of the saved run | all `ok`, including `margins_that_leave_no_room_for_land_are_rejected` | ✓ PASS |
| Release determinism | `cargo test --release -p tethys-cli --test determinism -- --include-ignored` | 1 passed (35.10 s) | ✓ PASS |
| CLI determinism | `tethys check-determinism --seed 7` | `differences: 0`, exit 0 | ✓ PASS |
| Output unchanged for valid input | 4 look-set renders from HEAD, `cmp` against target/gap-look | all 4 PNGs and 4 sidecars identical | ✓ PASS |
| WR-02 rejection boundary | `generate --through crust` with margin 0.30 at 4096 and 16384 blocks, and 256 experimental blocks | rejected at 4096, accepted at 16384, rejected at 256 | ✓ PASS |
| Browser look | n/a (the verifier starts no servers) | n/a | ? SKIP → human |

All outputs went to the session scratchpad. The repository gained no new files.

### Probe Execution

No `scripts/*/tests/probe-*.sh` exist and no plan declares one. Step 7c does not apply.

### Requirements Coverage

| Requirement | Source Plans | Status | Evidence |
|-------------|--------------|--------|----------|
| ENG-01 | 01-01, 01-02, 01-08 | ✓ SATISFIED | Versioned continent JSON and `.tmap` files; schema_version 1 |
| ENG-02 | 01-02, 01-04, 01-08 | ✓ SATISFIED | code_version keys; cached rerun; relief-only restart test |
| ENG-03 | 01-01, 01-02, 01-04, 01-08 | ✓ SATISFIED | Stage constants clean; WR-02 bound expressed in m and fractions of side_m |
| ENG-04 | 01-01, 01-02, 01-04, 01-08, 01-09 | ✓ SATISFIED | Clippy bans clean; the new guard uses only allowed ops |
| ENG-05 | 01-03, 01-08, 01-09 | ✓ SATISFIED | Release test and CLI both report 0 differences, re-run after the fixes |
| ENG-06 | 01-01, 01-02, 01-09 | ✓ SATISFIED | Ring by construction and by test; land fraction is now asserted (0.10-0.75); empty-continent margins rejected |
| ENG-07 | 01-04, 01-08, 01-09 | ✓ SATISFIED | Criterion-5 tests pass |
| VWR-01 | 01-05, 01-08, 01-09 | ✓ SATISFIED | Renders byte-identical; 5 render tests |
| VWR-02 | 01-06, 01-07, 01-09 | ✓ SATISFIED | UAT test 1 pass; 23 serve tests |
| VWR-03 | 01-05, 01-07, 01-09 | ✓ SATISFIED | UAT test 1 pass; render-option keys tested |
| VWR-04 | 01-07, 01-09 | ✓ SATISFIED | UAT test 1 pass; /cell fragment and JSON tested |

Orphaned requirements: none. REQUIREMENTS.md maps exactly these 11 IDs to Phase 1, and all 11 appear in plan frontmatter.

### Prohibitions

| Prohibition | Tier | Disposition |
|-------------|------|-------------|
| Noise or hand-placed geometry must not decide where ranges are (01-08, 01-09) | test | ✓ Enforced by `noise_perturbs_detail_but_never_places_ranges` and `belts_rise_on_convergent_boundaries`, both passing in this run |
| No copying from worldgen-reference (01-08, 01-09) | judgment | Flagged for human sign-off (Human Verification 3). Advisory verdict: no violation. |
| No seed swapping or bound loosening (01-08, 01-09) | judgment | Flagged for human sign-off. Advisory verdict: no violation. The WR-01 fix only tightens the tests. |
| Earlier-plan prohibitions (licences, single render path) | judgment | Still pending in UAT test 3. Advisory verdict unchanged: no violation. |

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| crust.rs, continent.rs (changed files) | - | TBD/FIXME/XXX/TODO/HACK/todo!/unimplemented! | - | none found |
| `tethys-engine/src/stages/crust.rs` | `footprint_s` / constants | finest coast octave is below one cell | ⚠️ Warning | Sub-cell aliasing and multi-km margin cliffs (advisory; Human Verification 2). Unchanged by the fixes. |
| `tethys-engine/src/stages/crust.rs` | validate vs run | validate accepts edge_margin_frac up to 0.30, and run rejects it at 4096 blocks (accepted at 16384) | ℹ️ Info | A usability inconsistency; see Human Verification 4 |
| `tethys-engine/src/stages/crust.rs` | run | the guard is skipped on a cache hit of a pre-fix crust file | ℹ️ Info | Stale caches only; disclosed in the fix report |
| `tethys-engine/src/stages/uplift.rs` | 24-31 | boundary_type spec advertises code 3, never emitted (IN-01, open) | ℹ️ Info | Unused legend class |
| `tethys-engine/tests/continent.rs`, `uplift_relief.rs` | literals | hard-coded CrustParams defaults (IN-02, open) | ℹ️ Info | Drift risk |
| `tethys-engine/tests/continent.rs` | - | edge clearance checked only on base_height (IN-03, open) | ℹ️ Info | The final-height ring test covers the ring |
| `tethys-engine/src/stages/crust.rs` | validate | speed_max NaN reported as speed_min (IN-04, open) | ℹ️ Info | Error message only |

WR-01 and WR-02 are no longer anti-patterns: both are fixed and gated by tests (see Review-fix checks).

### Human Verification Required

#### 1. Continental base look (01-09 end-of-phase human check)

**Test:** Open the four renders in `target/gap-look/`: s42 relief/height, crust/base_height and uplift/uplift, and s1 relief/height at 4096 blocks with zero noise. They are still current: HEAD re-renders are byte-identical. Then serve and open `/?seed=42&k=0,0&stage=crust&layer=base_height`. Step to uplift and relief with hillshade on, and click a belt cell.
**Expected:** An irregular coast with no elliptical lobes. No straight coast along a domain edge, inside a deep-ocean ring. Belts taper with no chevrons or seams. The inspector lists the four new crust fields, with the distances in m. The developer judges the base plausible for Phase 3.
**Verifier's look (advisory):** Seed 42 meets (1) and (2), with inland seas and coastal speckle. Seed 1 at 4096 blocks is still a rounded square, with near-straight west and north coasts. Belt ends are rounded, but the belts are straight constant-width capsules, and seed 1 shows straight shading bands along its rift segments.
**Why human:** Landform plausibility is aesthetic (01-09 D6 human_judgment).

#### 2. Coastal margin cliffs

**Test:** Inspect the north end of seed 42's vertical belt near cell (899,372), and seed 1's west coast near (140,326).
**Expected:** Accept, or file as a new gap. Final height drops by 4.7 km and 5.9 km between adjacent cells there, and seed 1 has 480 coast cells next to water deeper than 1000 m. Likely cause: the coast fbm's finest octaves are shorter than a cell, so the shelf and slope (7 km nominal) are skipped between neighbouring cells, and uplift's land mask follows that jump.
**Why human:** No must-have bounds margin continuity. Whether this is acceptable Phase 3 input is a design call.

#### 3. Judgment-tier prohibitions

**Test:** Confirm (a) no worldgen-reference copying, (b) no seed swapping or bound loosening, (c) licences and THIRD_PARTY records, (d) no second render path.
**Expected:** All confirmed. The verifier's advisory verdict is no violation (evidence in frontmatter; the WR-01 fix only adds assertions).
**Why human:** Judgment-tier prohibitions need explicit human resolution.

#### 4. WR-02 cutoff MIN_LAND_RADIUS = 0.15

**Test:** Decide whether 0.15 is the falloff radius below which crust generation should fail.
**Expected:** Accept, or change it. Effects measured in this run: defaults pass (smallest radius 0.295). `crust.edge_margin_frac=0.30` fails at 4096 blocks (radius 0.115) but works at 16384 (0.179), although validate advertises 0.05..=0.30. 256-block experimental worlds with default shelf and slope widths now fail instead of returning an all-ocean continent. If the 0.30 margin should work at 4096 blocks, lower the cutoff, or narrow the validate range so the two agree.
**Why human:** The fixer flagged the number as a judgment call borrowed from the review. It decides which `--set` combinations users can reach, and no requirement fixes it.

### Gaps Summary

No must-have failed and nothing regressed. The two code-review fixes do what 01-REVIEW-FIX.md claims:
- WR-01: the coast acceptance tests now fail on an empty continent instead of passing vacuously.
- WR-02: margin combinations that leave no room for land fail with a named crust error instead of silently returning an all-ocean continent.

For every accepted input the output bytes are unchanged. This run proved that with byte-identical renders of the look set, an unchanged code_version, and a green release determinism test plus `check-determinism`. The full phase gate is green: fmt, clippy `-D warnings`, 117 debug tests (continent 18 -> 19), and release determinism.

The phase stays `human_needed` for the same reason as before: the developer must judge the base fit for Phase 3. This run adds one decision, the 0.15 cutoff, which the fixer explicitly asked a human to confirm. It also notes, for information only, that the guard is skipped on a stale cache hit, and that validate's 0.30 margin bound cannot be used at 4096 blocks.

---

_Verified: 2026-11-18T19:46:26Z_
_Verifier: Claude (gsd-verifier)_
