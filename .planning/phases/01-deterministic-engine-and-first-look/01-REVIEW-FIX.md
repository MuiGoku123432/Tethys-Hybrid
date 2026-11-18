---
phase: 01-deterministic-engine-and-first-look
fixed_at: 2026-11-18T20:00:00Z
review_path: .planning/phases/01-deterministic-engine-and-first-look/01-REVIEW.md
iteration: 1
findings_in_scope: 2
fixed: 2
skipped: 0
status: all_fixed
---

# Phase 01: Code Review Fix Report

**Fixed at:** 2026-11-18T20:00:00Z
**Source review:** .planning/phases/01-deterministic-engine-and-first-look/01-REVIEW.md (incremental review of 01-08 and 01-09)
**Iteration:** 1

**Summary:**
- Findings in scope: 2 (WR-01, WR-02; scope critical_warning)
- Fixed: 2
- Skipped: 0
- Out of scope: IN-01 to IN-04 (Info, not attempted)

## Fixed Issues

### WR-01: Coast acceptance tests pass on a continent with no land

**Files modified:** `tethys-engine/tests/continent.rs`
**Commit:** bf25717
**Applied fix:**
- `coast_cases` now checks that every one of the 12 fixed coast continents has a land fraction in `0.10..=0.75`. This covers all three coast tests, including the three 4096-block cases that had no land guard before.
- `coast_is_fractal_not_smooth_lobes` asserts that the coarse coast is non-empty before it computes the ratio. This rules out both the NaN and the infinite ratio.
- `land_stays_clear_of_the_edge_margin` fails when `nearest == usize::MAX`.

### WR-02: Validation accepts margin widths that silently produce a continent with no land

**Files modified:** `tethys-engine/src/stages/crust.rs`, `tethys-engine/tests/continent.rs`
**Commit:** f50b811
**Status:** fixed: requires human verification (the cutoff is a judgement call, see below)
**Applied fix:**
- `Crust::run` computes `r_safe = 0.5 - edge_margin_frac - (shelf_width_m + slope_width_m) / side_m` once `side_m` is known. This is the falloff radius before the `MIN_SAFE_RADIUS` floor.
- If `r_safe` is below the new `MIN_LAND_RADIUS = 0.15`, `run` returns `EngineError::Stage { stage: "crust", .. }`. The message names the three parameters and gives the side, the computed radius and the minimum.
- New regression test `margins_that_leave_no_room_for_land_are_rejected`: a 4096-block world with both widths at 50 000 m returns the crust stage error.
- **Valid defaults are unchanged.** The smallest default radius is 0.295 (4096 blocks at 20 m per block). The rejection branch exits before any computation, so every accepted input produces the same output bytes as before. `code_version` stays at 4, and the determinism suite passes unchanged.
- **For the human reviewer, behaviour changes for some combinations that were accepted before:**
  - `edge_margin_frac = 0.30` with default widths at small sizes, e.g. a radius of 0.115 at 4096 blocks. It is still accepted at 16384 blocks (radius 0.179).
  - `world.experimental_small_sizes` worlds (256 blocks, side 5120 m) with default widths. Before, these returned an all-ocean continent. Now they need smaller `crust.shelf_width_m` / `crust.slope_width_m`.
  - Please confirm that the 0.15 cutoff, taken from the review's suggestion, is the threshold you want.
- **Caveat:** the check runs inside `run`. A crust file cached before this change for a now-rejected combination would still be served on a cache hit. Bumping `code_version` would change the output bytes, so it was not bumped, as the task instructed.

## Verification

All gates ran twice: first in the isolated review-fix worktree (sharing the main `target/` dir), then again in the main checkout at f50b811 after the fast-forward. The results below can be reproduced from the main checkout.
- `cargo fmt --check`: clean.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test --workspace`: all suites pass. The continent suite went from 18 to 19 tests.

---

_Fixed: 2026-11-18T20:00:00Z_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_
