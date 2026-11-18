---
phase: 01-deterministic-engine-and-first-look
verified: 2026-11-18T20:21:17Z
status: passed
score: 19/19 must-haves verified
covered_files: [".planning/phases/01-deterministic-engine-and-first-look/01-01-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-01-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-02-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-02-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-03-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-03-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-04-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-04-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-05-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-05-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-06-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-06-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-07-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-07-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-08-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-08-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-09-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-09-SUMMARY.md", "Cargo.toml", "THIRD_PARTY.md", "rust-toolchain.toml", "tethys-cli/Cargo.toml", "tethys-cli/assets/app.css", "tethys-cli/assets/app.js", "tethys-cli/assets/htmx.min.js", "tethys-cli/assets/leaflet.css", "tethys-cli/assets/leaflet.js", "tethys-cli/src/main.rs", "tethys-cli/src/render.rs", "tethys-cli/src/render/tables.rs", "tethys-cli/src/serve.rs", "tethys-cli/tests/determinism.rs", "tethys-cli/tests/render.rs", "tethys-cli/tests/serve.rs", "tethys-engine/Cargo.toml", "tethys-engine/clippy.toml", "tethys-engine/src/continent.rs", "tethys-engine/src/determinism.rs", "tethys-engine/src/hash.rs", "tethys-engine/src/lib.rs", "tethys-engine/src/mapfile.rs", "tethys-engine/src/params.rs", "tethys-engine/src/pipeline.rs", "tethys-engine/src/stages.rs", "tethys-engine/src/stages/crust.rs", "tethys-engine/src/stages/relief.rs", "tethys-engine/src/stages/uplift.rs", "tethys-engine/tests/continent.rs", "tethys-engine/tests/uplift_relief.rs"]
covered_digest: "v4:sha256:9f1b34a611353ff3fae1dbc176ba9b131d5d52ffd1557382493e95e18902e4c3"
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: human_needed
  previous_score: 18/19
  gaps_closed:
    - "Truth 19 (01-09 end-of-phase human check: the developer judges the continental base). Resolved by 01-UAT.md test 2 retest: G-01-2 status resolved, resolved_by 01-09-PLAN.md. The developer's remaining tectonics concern is a deferred follow-up, routed to the inserted Phase 01.2. Phase 3 now depends on 01.2 in ROADMAP.md."
  gaps_remaining: []
  regressions: []
  notes:
    - "The previous report went stale only because commit 17187a1 added `gap_ids: [G-01-2]` to the 01-08 and 01-09 PLAN frontmatter. `git diff ef531d4 HEAD` over tethys-engine, tethys-cli, Cargo.toml and Cargo.lock still lists only the WR-01/WR-02 fix files. No source commit follows f50b811, and the working tree is clean apart from the untracked 01.2 phase directory."
    - "Previous human item 1 (the base look) is resolved by UAT test 2. Item 3 (judgment-tier prohibitions) is resolved by UAT test 3. Items 2 (margin cliffs) and 4 (the 0.15 cutoff) bound no must-have. They are reclassified as advisory and each has a tracked home: item 2 goes to Phase 01.2, and item 4 is review finding IN-06 (open in 01-REVIEW-DISPOSITION.md). See the advisory section."
advisory:
  - finding: "Coastal margin cliffs. Where a belt meets the coast, final height drops by 4.7 km to 5.9 km between adjacent cells (seed 42 near (899,372); seed 1 at 4096 blocks near (140,326))"
    category: other
    reason: "This was previous human item 2. The cause is the finest coast-noise octave, which is shorter than a cell, so the shelf and slope are skipped between neighbouring cells. No must-have or requirement bounds margin continuity. After seeing the reshaped continent in UAT test 2, the developer routed the crust and uplift rebuild to Phase 01.2, which runs before Phase 3 erosion. The 01.2 goal text does not name margin continuity, so add it as a measurable 01.2 success criterion during discuss or plan: no 4-adjacent final-height step above X m within the margin band."
    evidence_status: "measured by an earlier verifier run; inputs unchanged (this run's seed 42 relief/height render is byte-identical to target/gap-look); no failing test"
  - finding: "WR-02 cutoff MIN_LAND_RADIUS = 0.15 (review IN-05, IN-06)"
    category: other
    reason: "This was previous human item 4. The cutoff guarantees some land, not plausible land: accepted inputs near it give 4-8% land. Validate also advertises edge_margin_frac up to 0.30, which run rejects at 4096 blocks. It affects only non-default --set values, and defaults pass (smallest radius 0.295). No requirement fixes the number. It is now triaged as review findings IN-05 and IN-06, both open in 01-REVIEW-DISPOSITION.md."
    evidence_status: "measured in the previous run and in 01-REVIEW.md; no failing test"
  - finding: "WR-03: the margin rejection runs inside Crust::run, after continent-*.json is written, and a cache hit skips it"
    category: other
    reason: "Reproduced in this run. `generate --seed 1 --k 0,0 --through crust` at 4096 blocks with crust.edge_margin_frac=0.30 prints the named crust error and leaves continent-87bd1196a44aa959.json on disk. A crust file cached before f50b811 for a now-rejected combination would still be served. Accepted inputs are unaffected, and no Phase 1 truth or requirement is violated. crust.rs has not changed since the previous verified timestamp, so this is new scope with no failing test. Open in 01-REVIEW-DISPOSITION.md."
    evidence_status: "reproduced (stray file); no failing test"
---

# Phase 1: Deterministic Engine and First Look Verification Report

**Phase Goal:** A developer can generate a bounded, deterministic continent for any `(seed, k)` and look at it stage by stage, from the CLI and in a local browser viewer.
**Verified:** 2026-11-18T20:21:17Z
**Status:** passed
**Re-verification:** Yes. The previous report (human_needed, 18/19, 2026-11-18T19:46:26Z) went stale only because of the PLAN frontmatter edit in 17187a1. The human checks it listed are now recorded in 01-UAT.md (status: complete).

## What changed since the last report

| Commit | Files | Effect on verification |
|--------|-------|------------------------|
| c402acb | 01-UAT.md | UAT complete. Test 1 (browser) pass. Test 2 (landform) issue G-01-2, resolved by 01-09; the remaining concern is deferred. Test 3 (prohibitions) pass |
| a040380 | 01-SECURITY.md | status verified, threats_open 0 |
| 17187a1 | ROADMAP.md, 01-08/01-09 PLAN (`gap_ids: [G-01-2]`) | Phase 01.2 inserted; Phase 3 now depends on 01.2. Frontmatter-only plan edit (this is what made the report stale) |
| 364f215, 8b03634 | 01-REVIEW.md, 01-REVIEW-DISPOSITION.md | Re-review: WR-01 and WR-02 fixed; WR-03, IN-05 and IN-06 new and open |
| 8782243, 1663d4f | docs, README | Not phase code |

No source, test, asset or manifest file changed. This run re-executed the full gate on HEAD rather than relying on that.

## Goal Achievement

### Observable Truths

ROADMAP success criteria (the contract):

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | `tethys` with seed and k writes versioned per-continent map files for a closed 4k-16k continent surrounded by ocean, one file per stage, each with a schema version | ✓ VERIFIED | This run: `render --seed 42 --k 0,0` populated a cache with `continent-*.json`, `crust-*.tmap`, `uplift-*.tmap` and `relief-*.tmap`. Closure tests `every_continent_of_the_3x3_grid_is_closed_by_ocean`, `ocean_ring_holds_on_final_height` and `edge_band_is_abyss_by_construction` pass in the suite run |
| 2 | 3x3 grid in shuffled orders plus rerun is byte-identical; the hash comparison reports no differences | ✓ VERIFIED | This run: release `grid_is_byte_identical_across_orders_and_processes ... ok` (35.30 s). `tethys check-determinism --seed 7`: 3 orders, 36 files per tree, `differences: 0` |
| 3 | `tethys render` writes a PNG with legend and scale plus a JSON sidecar; `layers.json` lists name, units, meaning and valid range per layer | ✓ VERIFIED | This run: the sidecar has layer, units "m", range, colour_map, stage, seed, k, param_hash, engine_version and schema_version 1. The PNG and sidecar are byte-identical to `target/gap-look`. `tethys layers`: 3 stages, 12 layers, none missing name, units, meaning or valid_range. 5 render tests pass |
| 4 | Viewer: step stages, pan and zoom, heat map with legend, range, log and hillshade, click a cell for values at every stage; `Accept: application/json` twin | ✓ VERIFIED | UAT test 1 pass in a real browser (01-07 human check, steps 1-6). 23 serve tests pass in this run |
| 5 | Heights in metres; ranges follow uplift belts, stay at zero noise, move with uplift parameters | ✓ VERIFIED | `zero_noise_height_is_base_plus_uplift_bit_for_bit`, `belts_rise_on_convergent_boundaries`, `ranges_move_with_plate_and_uplift_parameters` and `noise_perturbs_detail_but_never_places_ranges` pass (9/9 uplift_relief). `height_like_layers_are_in_metres` passes |

Gap-closure must-haves (01-08):

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 6 | No 4-adjacent land pair steps by more than 250 m in uplift (seeds 1-3 at 4096 blocks, seed 42 at k 0,0) | ✓ VERIFIED | `uplift_has_no_seams_on_land` ok. The 250.0 bound appears only in its introducing commit e85d612 |
| 7 | Exact Voronoi segments, unchanged classing rule, boundary_dist 1-Lipschitz | ✓ VERIFIED | `plate_distance_layers_are_continuous` ok (bound `metres_per_cell + 0.5`) |
| 8 | D-11 belt kernel with blended continuous rate and rounded taper | ✓ VERIFIED | `segment_dist_beyond_an_end_is_the_endpoint_distance` in the passing lib suite (49) |
| 9 | Criterion 5 still holds; seeds not swapped | ✓ VERIFIED | See truth 5. Seed loops are `[1, 2, 3]` and `1..=3`, plus 42 |
| 10 | crust code_version 4, uplift 2; relief unchanged; SCHEMA_VERSION 1; relief-only change restarts from relief | ✓ VERIFIED | layers.json reports crust code_version 4. The sidecar reports relief stage_code_version 2 and schema_version 1. `relief_only_change_restarts_from_relief` ok |
| 11 | Only allowed float ops; ascending order; strict ties; release determinism holds | ✓ VERIFIED | Clippy `-D warnings` with the determinism bans in tethys-engine/clippy.toml exits 0. Release determinism passes |
| 12 | convergent_dist and divergent_dist declare "m"; layers.json lists the four new layers | ✓ VERIFIED | `height_like_layers_are_in_metres` ok; layers.json has 12 layers |

Gap-closure must-haves (01-09):

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 13 | Coast ratio >= 1.05 on 12 fixed continents | ✓ VERIFIED | `coast_is_fractal_not_smooth_lobes` ok. It is not vacuous: the WR-01 guards assert a land fraction of 0.10-0.75 and a non-empty coarse coast |
| 14 | Land at least the margin line + 4 cells from the edge; no equal first-land run above max(48, w/16) | ✓ VERIFIED | `land_stays_clear_of_the_edge_margin` and `coast_never_runs_straight_along_a_domain_side` ok |
| 15 | Ocean ring by construction; closure and final-height ring tests pass; unit proof at extreme parameters | ✓ VERIFIED | `edge_band_is_abyss_by_construction` ok, plus the closure tests in truth 1 |
| 16 | Coast noise shapes only the footprint; criterion-5 and 01-08 seam tests pass | ✓ VERIFIED | 9/9 uplift_relief tests pass |
| 17 | Hand-written gradient noise; determinism checks clean | ✓ VERIFIED | Clippy clean; release test and `check-determinism` show 0 differences |
| 18 | crust code_version 3 -> 4; relief.rs unchanged | ✓ VERIFIED | As truth 10 |
| 19 | Human check: the developer judges the coast, edge, belts and inspector, and whether the base carries into Phase 3 | ✓ VERIFIED (human) | 01-UAT.md test 2 retest after 01-08/01-09: "this looks definately much better". G-01-2 is marked `status: resolved`, `resolved_by: 01-09-PLAN.md`. The remaining "mountains look super weird" concern is recorded under Deferred Follow-Ups and routed to Phase 01.2. Per ROADMAP.md, Phase 3 erosion now runs on the 01.2 base. The inspector part of the check is covered by UAT test 1 (the inspector lists every stage) |

**Score:** 19/19 truths verified (0 present-but-behavior-unverified)

Plans 01-01 to 01-09: in this run, `verify.artifacts` passes 40/40 and `verify.key-links` passes 27/27, with exit 0 on all nine plans.

### Deferred Items

No must-have is deferred. For context: the developer's remaining tectonics concern from UAT test 2 (straight belts, plates unrelated to the outline, interior ocean pockets) is not a Phase 1 must-have. ROADMAP.md routes it to Phase 01.2, "Tectonic Continent Base".

### Advisory (New Scope, Unevidenced)

| # | Finding | Category | Why Advisory |
|---|---------|----------|--------------|
| 1 | Coastal margin cliffs (4.7-5.9 km one-cell drops) | other | No must-have bounds them. Routed to the Phase 01.2 crust and uplift rebuild. Recommend an explicit 01.2 success criterion |
| 2 | MIN_LAND_RADIUS = 0.15 means "non-empty", not "plausible"; validate's 0.30 margin cannot be used at 4096 blocks | other | Non-default inputs only. Tracked as IN-05 and IN-06 (open) |
| 3 | WR-03: stray continent JSON on rejection; cache hit skips the guard | other | Reproduced. Affects rejected inputs only and violates no requirement. Tracked as WR-03 (open) |

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| All `must_haves.artifacts` in 01-01 to 01-09 | engine, stages, pipeline, mapfile, render, serve, assets, tests | ✓ VERIFIED | gsd-tools 40/40. Each is exercised by the suite or by the CLI runs above |
| `tethys-engine/src/stages/crust.rs` | crust v4 plus the WR-02 guard | ✓ VERIFIED | Run by PIPELINE. The guard fires through the release CLI (reproduced) |
| `tethys-engine/tests/continent.rs` | coast, closure and WR-01/WR-02 tests | ✓ VERIFIED | 19 pass |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| All plans' key_links | | gsd-tools | ✓ 27/27 WIRED |
| CLI `render` | engine pipeline → cache → PNG and sidecar | `render --cache` produced continent, crust, uplift and relief files | ✓ WIRED (exercised) |
| `Crust::run` guard | `EngineError::Stage` → CLI `error: stage crust: …` | `?` propagation | ✓ WIRED (exercised) |
| serve.rs | render.rs (single render path) | shared render code; UAT test 3 (d) | ✓ WIRED |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| relief/height render | base + uplift + noise | crust → uplift → relief map files generated in this run | Yes; byte-identical to the baseline | ✓ FLOWING |
| layers.json | stage and layer specs | `stage.outputs()` over PIPELINE | Yes; 12 layers with full metadata | ✓ FLOWING |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Format | `cargo fmt --all -- --check` | exit 0 | ✓ PASS |
| Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | exit 0 | ✓ PASS |
| Debug suite (single run) | `cargo test --workspace` | exit 0: cli 12, render 5, serve 23, engine lib 49, continent 19, uplift_relief 9; 0 failed; 1 ignored (release-only) | ✓ PASS |
| Release determinism | `cargo test --release -p tethys-cli --test determinism -- --include-ignored` | 1 passed (35.30 s) | ✓ PASS |
| CLI determinism | `tethys check-determinism --seed 7` | 36 files per tree, `differences: 0` | ✓ PASS |
| Render unchanged | `tethys render --seed 42 --k 0,0 --stage relief --layer height`, then `cmp` against `target/gap-look` | PNG and sidecar identical | ✓ PASS |
| layers.json complete | `tethys layers` + node check | 3 stages, 12 layers, 0 missing fields | ✓ PASS |
| WR-02 rejection | `generate --through crust` at 4096 blocks with margin 0.30 | named crust error (WR-03 stray file observed) | ✓ PASS |

All outputs went to the session scratchpad. The repository gained no files.

### Probe Execution

No `scripts/*/tests/probe-*.sh` exist and no plan declares one. Step 7c does not apply.

### Requirements Coverage

| Requirement | Source Plans | Description | Status | Evidence |
|-------------|--------------|-------------|--------|----------|
| ENG-01 | 01-01, 01-02, 01-08 | Versioned per-continent map files | ✓ SATISFIED | Truth 1; schema_version 1 in files, sidecar and layers.json |
| ENG-02 | 01-02, 01-04, 01-08 | Declared I/O, blake3-keyed cache, restart from any stage | ✓ SATISFIED | Hex-keyed stage files; `relief_only_change_restarts_from_relief` |
| ENG-03 | 01-01, 01-02, 01-04, 01-08 | Simulation in metres | ✓ SATISFIED | Units "m"; metres_per_cell in sidecar |
| ENG-04 | 01-01, 01-02, 01-04, 01-08, 01-09 | Determinism discipline | ✓ SATISFIED | Clippy bans clean |
| ENG-05 | 01-03, 01-08, 01-09 | Byte-identical across orders on a 3x3 grid | ✓ SATISFIED | Truth 2 |
| ENG-06 | 01-01, 01-02, 01-09 | Jittered grid, closed continents, ocean between | ✓ SATISFIED | Truths 1, 13-15 |
| ENG-07 | 01-04, 01-08, 01-09 | Relief from uplift; noise never places ranges | ✓ SATISFIED | Truth 5; test-tier prohibition test passes |
| VWR-01 | 01-05, 01-08, 01-09 | render PNG, sidecar, layers.json | ✓ SATISFIED | Truth 3 |
| VWR-02 | 01-06, 01-07, 01-09 | Local viewer, URL-addressable, JSON twin | ✓ SATISFIED | UAT test 1; 23 serve tests |
| VWR-03 | 01-05, 01-07, 01-09 | Heat map, legend, range, log, hillshade | ✓ SATISFIED | UAT test 1; render tests |
| VWR-04 | 01-07, 01-09 | Click a cell for values at every stage, HTML and JSON | ✓ SATISFIED | UAT test 1; serve tests |

Orphaned requirements: none. REQUIREMENTS.md maps exactly these 11 IDs to Phase 1, and all 11 appear in plan frontmatter.

### Prohibitions

| Prohibition | Tier | Disposition |
|-------------|------|-------------|
| Noise, hand-placed geometry or coast/warp noise must not decide where ranges are (01-08, 01-09) | test | ✓ Enforced: `noise_perturbs_detail_but_never_places_ranges` and `belts_rise_on_convergent_boundaries` pass in this run |
| No copying from worldgen-reference (01-01, 01-02, 01-04, 01-08, 01-09) | judgment | ✓ Human-resolved: UAT test 3 (a) pass |
| No seed swapping or bound loosening (01-04, 01-08, 01-09) | judgment | ✓ Human-resolved: UAT test 3 (b) pass. The UAT wording names seeds 1-3. This run checked the 01-08/01-09 extensions deterministically: the 250.0, 1.05 and max(48, …) bounds appear only in their introducing commits (e85d612, 66662ed), no test file sets experimental_small_sizes, and 42 is still in the seed lists |
| Licences recorded; single render path (01-05, 01-06, 01-07) | judgment | ✓ Human-resolved: UAT test 3 (c) and (d) pass |

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| tethys-engine/src, tethys-cli/src, tests | - | TBD/FIXME/XXX/TODO/HACK/todo!/unimplemented! | - | none found |
| `tethys-engine/src/stages/crust.rs` / `pipeline.rs` | run guard | WR-03: rejection after the continent JSON write; skipped on a cache hit | ⚠️ Warning (advisory) | Rejected, non-default inputs only |
| `tethys-engine/src/stages/crust.rs` | `MIN_LAND_RADIUS` | IN-06: cutoff guarantees non-empty, not plausible | ℹ️ Info | Non-default inputs |
| `tethys-engine/tests/continent.rs` | 207-225 | IN-05: regression test only far below the cutoff | ℹ️ Info | Test strength |
| `tethys-engine/src/stages/crust.rs` | `footprint_s` | coast octave below one cell → margin cliffs | ⚠️ Warning (advisory) | Routed to Phase 01.2 |
| uplift.rs, tests, crust.rs validate | - | IN-01 to IN-04 (open) | ℹ️ Info | Unchanged |

### Human Verification Required

None outstanding. The previous report's four items are closed or reclassified:
1. Continental base look: UAT test 2 retest; G-01-2 resolved by 01-09; the remaining concern is deferred to Phase 01.2.
2. Coastal margin cliffs: advisory, routed to Phase 01.2. No must-have covers it.
3. Judgment-tier prohibitions: UAT test 3 pass.
4. 0.15 cutoff: advisory, tracked as review IN-05 and IN-06 (open).

### Gaps Summary

No must-have failed, nothing regressed, and no human check bound to a must-have remains. This run re-executed the full gate on HEAD:
- fmt and clippy `-D warnings` are clean;
- 117 debug tests pass;
- release determinism passes, and `check-determinism` reports 0 differences;
- the seed 42 relief render is byte-identical to the gap-look baseline;
- layers.json is complete.

The phase goal is met. A developer can generate a bounded, deterministic continent for any `(seed, k)` and step through it from the CLI and in the browser viewer, which the developer confirmed in UAT.

Three advisory items stay open outside the Phase 1 contract: WR-03, IN-05/IN-06, and the margin cliffs. The first two are tracked in 01-REVIEW-DISPOSITION.md, and the cliffs belong to Phase 01.2.

---

_Verified: 2026-11-18T20:21:17Z_
_Verifier: Claude (gsd-verifier)_
