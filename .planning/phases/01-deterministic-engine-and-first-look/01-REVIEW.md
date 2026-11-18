---
phase: 01-deterministic-engine-and-first-look
reviewed: 2026-11-18T20:16:11Z
depth: quick
scope: incremental re-review of the WR-01/WR-02 fixes (bf25717, f50b811; diff_base 36f83e7)
files_reviewed: 2
files_reviewed_list:
  - tethys-engine/src/stages/crust.rs
  - tethys-engine/tests/continent.rs
findings:
  critical: 0
  warning: 1
  info: 6
  total: 7
status: issues_found
---

# Phase 01: Code Review Report (re-review: WR-01/WR-02 fixes)

**Reviewed:** 2026-11-18T20:16:11Z
**Depth:** quick
**Files Reviewed:** 2
**Status:** issues_found

## Summary

This re-review covers only `git diff 36f83e7 HEAD` for `tethys-engine/src/stages/crust.rs` (f50b811, the WR-02 fix) and `tethys-engine/tests/continent.rs` (bf25717, the WR-01 fix). The other files changed in that window (the vendored visual-explainer skill, docs, README, LICENSE) are not phase code and were not reviewed.

**WR-01 and WR-02 are both fixed.**

How this was checked:
- `cargo test -p tethys-engine --test continent` was run: 19 passed, including the new `margins_that_leave_no_room_for_land_are_rejected`.
- A scratch crate outside the source tree called `generate` through crust at 4096 blocks, seeds 1-4, for parameter sets on both sides of the cutoff:
  - `edge_margin_frac = 0.30` (radius 0.115) and `shelf + slope = 27 000 m` (radius 0.050) are rejected with the new named error.
  - `edge_margin_frac` of 0.22, 0.26 and 0.264 (radius about 0.154) is accepted and gives 4.2% to 7.6% land. So accepted inputs near the cutoff are not empty.
- The quick pattern scan of the diff found no secrets, no `unsafe`, `eval`, `exec` or shell calls, and no TODO, FIXME or HACK markers.

The fixes introduce one new warning. The new rejection lives in `Stage::run`, so it runs after `continent-*.json` has been written, and a cache hit skips it entirely (WR-03). Two new info items cover the test coverage of the cutoff and how much land the cutoff actually guarantees. The four info findings from the previous review still stand and are carried forward.

## Resolved Since Last Review

### WR-01: Coast acceptance tests pass on a continent with no land: FIXED (bf25717)

Verified in `tethys-engine/tests/continent.rs`:
- **Land-fraction guard (`:362-370`).** `coast_cases` now asserts a land fraction in `0.10..=0.75` for all 12 cases, including the three 4096-block cases (seeds 1-3) that had no guard before. This covers all three coast tests. It also closes the vacuous pass in `coast_never_runs_straight_along_a_domain_side`, which relies only on `coast_cases`.
- **Ratio guard (`:450-452`).** `coast_is_fractal_not_smooth_lobes` asserts `coarse_coast > 0` before dividing, so the `0/0 = NaN` path is gone.
- **Edge-margin guard (`:502`).** `land_stays_clear_of_the_edge_margin` asserts `nearest != usize::MAX`.

No new defects.

### WR-02: Validation accepts margin widths that silently produce a continent with no land: FIXED (f50b811)

Verified in `tethys-engine/src/stages/crust.rs:335-348`:
- `r_safe` uses the same expression as `footprint_s` (`:686`), without the `MIN_SAFE_RADIUS` floor.
- `r_safe < MIN_LAND_RADIUS` (0.15) returns a named `EngineError::Stage { stage: "crust", .. }` before any computation, so accepted inputs keep their output bytes. Not bumping `code_version` is correct for accepted inputs.
- The smallest default radius is 0.2946 (4096 blocks), comfortably above the cutoff.
- `side_m` is never zero, because sizes are validated upstream.

The placement of the check has a side effect, reported as WR-03.

## Narrative Findings (AI reviewer)

## Warnings

### WR-03: The margin rejection runs inside `Crust::run`, after `continent-*.json` is written, and a cache hit skips it

**File:** `tethys-engine/src/stages/crust.rs:335-348`; `tethys-engine/src/pipeline.rs:225-233`, `247-261`
**Issue:** WR-02 is a parameter-validation failure, but it is raised from inside the stage. That has two consequences:
1. **Stray file on rejection.** `generate` validates world and stage parameters, then runs `create_dir_all(&dir)` and `write_atomic(&continent_path, ..)` (`pipeline.rs:225-233`). Only after that does it enter the stage loop. A run rejected by the new check therefore leaves a `continent-{key16}.json` on disk for a configuration that is reported as invalid. Every other parameter error (`ParamError` from `validate`) is raised before anything is written.
2. **Result depends on cache state.** The stage loop serves an existing `crust-{key16}.tmap` without calling `stage.run` (`pipeline.rs:247-261`). `code_version` stayed at 4, so the cache key did not change. A crust file cached before f50b811 for a now-rejected combination is still returned as `Ok` with an all-ocean continent, while the same input in a fresh directory, or with `--no-cache`, returns `Err`. The fix report acknowledges this caveat but does not resolve it.

The error type is also inconsistent: it is a `Stage` error, not a `ParamError` naming a field, so callers that map parameter errors to fields (as `param_field` does in the tests) cannot attribute it.
**Fix:** Move the cross-parameter check ahead of any I/O and the cache lookup. `side_m` depends only on the continent spec, which `generate` already knows at `pipeline.rs:223`. Either add a hook to `Stage`, for example `fn check_spec(&self, spec: &ContinentSpec, params: &[u8]) -> Result<(), EngineError>` (default `Ok(())`), and call it for every stage up to `last`, right after `continent_spec(...)` and before `create_dir_all`. Or return a `ParamError` naming `crust.shelf_width_m` from there. The cache-hit path is then covered too, because the check runs before the loop.

## Info

### IN-01: `boundary_type` spec advertises code 3 (transform), which uplift no longer emits (carried forward)

**File:** `tethys-engine/src/stages/uplift.rs:24-31`, `150-156`
**Issue:** This is unchanged since the last review. `LayerSpec` still declares `"code: 0 none, 1 convergent, 2 divergent, 3 transform"` and `valid: (0.0, 3.0)`, but uplift only writes 0, 1 or 2.
**Fix:** Drop code 3 from the units string and set `valid` to `(0.0, 2.0)`, then bump `code_version`. Alternatively, document that transform segments are never labelled.

### IN-02: Tests hardcode `CrustParams` and `ReliefParams` defaults that are publicly reachable (carried forward)

**File:** `tethys-engine/tests/continent.rs:260`, `487-489`; `tethys-engine/tests/uplift_relief.rs:247`, `309`
**Issue:** This is unchanged. `margin = 0.12`, `shelf = 4000.0` and `slope = 3000.0` duplicate the `CrustParams::default()` values with a comment, and `amplitude = 150.0` duplicates the `ReliefParams` default.
**Fix:** Read `tethys_engine::stages::crust::CrustParams::default()` fields instead, and do the same for `ReliefParams`.

### IN-03: Edge-margin clearance is verified only on crust `base_height`, not on the final height (carried forward)

**File:** `tethys-engine/tests/continent.rs:486-512`; `tethys-engine/src/stages/uplift.rs:148`
**Issue:** This is unchanged. Uplift can raise shelf and slope cells above sea level, seaward of the crust coastline, and no test bounds how close land in the final height may get to the domain edge.
**Fix:** Run the same slack check on `relief/height`, or document that this is a crust-only property.

### IN-04: Misleading field name when `speed_max` is NaN (carried forward)

**File:** `tethys-engine/src/stages/crust.rs:256-264`
**Issue:** This is unchanged; the lines moved by +2. When `speed_max` is NaN, `speed_min <= speed_max` is false, so the error names `crust.speed_min` instead of `crust.speed_max`.
**Fix:** Validate `speed_max` before the `speed_min <= speed_max` comparison.

### IN-05: The regression test only covers an extreme far below the cutoff

**File:** `tethys-engine/tests/continent.rs:207-225`
**Issue:** `margins_that_leave_no_room_for_land_are_rejected` uses widths of 50 000 m, which gives a radius of about -0.84. That is nowhere near `MIN_LAND_RADIUS`. Several regressions would still pass it:
- an off-by-one in the comparison;
- a wrong term in `r_safe`, such as dropping `edge_margin_frac`;
- a cutoff that also rejects the defaults.

No test pins a value just below the cutoff, such as `edge_margin_frac = 0.30` at 4096 blocks (radius 0.115), as rejected. No test pins a value just above it, such as 0.264 (radius about 0.154), as accepted.
**Fix:** Add both boundary cases: `edge_margin_frac = 0.30` at 4096 blocks expects the crust error, and `edge_margin_frac = 0.26` at 4096 blocks expects `Ok`.

### IN-06: The 0.15 cutoff guarantees some land, not plausible land

**File:** `tethys-engine/src/stages/crust.rs:40-41`
**Issue:** Measured with seeds 1-4 at 4096 blocks: accepted inputs near the cutoff give 4.2% to 5.2% land at `edge_margin_frac` 0.26 to 0.264, and 6.6% to 7.6% at 0.22. This is below the `0.10` floor that `coast_cases` (`continent.rs:364`) treats as a plausible continent. The doc comment ("below it the continent has no room for land") is accurate, but users can still get a near-empty continent without a warning. The fix report already flags the cutoff as a judgement call for the human.
**Fix:** Decide whether the cutoff should mean "non-empty" or "plausible". If plausible, raise `MIN_LAND_RADIUS` to roughly 0.19-0.20 (check that every default size stays accepted) and document the resulting land-fraction floor next to the constant.

---

_Reviewed: 2026-11-18T20:16:11Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: quick_
