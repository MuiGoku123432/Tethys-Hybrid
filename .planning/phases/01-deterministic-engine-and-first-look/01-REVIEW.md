---
phase: 01-deterministic-engine-and-first-look
reviewed: 2026-11-18T19:27:32Z
depth: quick
scope: incremental (gap-closure plans 01-08, 01-09; diff_base daaaa0f)
files_reviewed: 5
files_reviewed_list:
  - tethys-cli/tests/render.rs
  - tethys-engine/src/stages/crust.rs
  - tethys-engine/src/stages/uplift.rs
  - tethys-engine/tests/continent.rs
  - tethys-engine/tests/uplift_relief.rs
findings:
  critical: 0
  warning: 2
  info: 4
  total: 6
status: issues_found
---

# Phase 01: Code Review Report (incremental: 01-08, 01-09)

**Reviewed:** 2026-11-18T19:27:32Z
**Depth:** quick
**Files Reviewed:** 5
**Status:** issues_found

## Summary

This is an incremental review of the gap-closure changes since `daaaa0f`. Plan 01-08 added continuous convergent/divergent distance and rate fields to crust and made uplift belts seamless. Plan 01-09 added the continent-shaped footprint: domain warp, fractal coast and a rounded-square edge falloff.

The quick-depth pattern scan found nothing serious:
- No hardcoded secrets.
- No `unsafe`, `eval`, `exec` or shell calls.
- No TODO, FIXME or HACK markers.
- The only discarded results are the expected `let _ = remove_dir_all` calls in the test fixtures.
- The `println!` calls in `continent.rs` are intentional diagnostics in tests.

The files were also read in full. Checks that passed:
- **Ocean-ring guarantee in `footprint_s`.** mass <= 1. |fbm| <= ~0.71, because the gradients are unit vectors. When rho >= 1 the falloff term reaches `SHAPE_WEIGHT + noise + guard`, so s <= -(shelf + slope) and `profile` returns exactly `abyss_depth_m`. `max(|u-0.5|,|v-0.5|) > 0.5 - margin >= r_safe` holds even when the `MIN_SAFE_RADIUS` floor applies.
- **Voronoi half-plane clipping in `edges`.** The sign of `rhs` and the `coef == 0` case are correct.
- **Division by zero.** Segments of length 1e-6 or less are dropped, which protects `segment_dist`. `seed_jitter <= 0.95` keeps `sep` above zero.
- **Gradient-noise lattice packing.** Indices stay non-negative and far below 2^24.
- **Cache invalidation.** `code_version` went from 2 to 4 for crust and from 1 to 2 for uplift.
- **Square-domain assumption in `plates`.** `width_cells == height_cells` by construction in `continent.rs:67-68`.

No blockers. The two warnings: three new coast acceptance tests can pass on a continent with no land, and validation accepts parameter combinations that silently produce a continent with no land.

## Narrative Findings (AI reviewer)

## Warnings

### WR-01: Coast acceptance tests pass on a continent with no land

**File:** `tethys-engine/tests/continent.rs:415-431`, `434-449`, `453-480`
**Issue:** The three UAT gap tests added in 01-09 all pass on an all-ocean continent:
- `coast_is_fractal_not_smooth_lobes` computes `coast_cells(&land) as f64 / (4 * coast_cells(&coarse)) as f64`. With no land this is `0.0 / 0.0 = NaN`, and `NaN < 1.05` is `false`, so no failure is recorded (line 426).
- `coast_never_runs_straight_along_a_domain_side` gets `longest_side_run == 0` from `longest_equal_run`, because every line is `None`.
- `land_stays_clear_of_the_edge_margin` keeps `nearest = usize::MAX`, so `slack` is huge.

The land fraction is printed (line 421) but never asserted. `every_continent_of_the_3x3_grid_is_closed_by_ocean` bounds the land fraction only for the nine seed-42 default-size cases. The three 4096-block cases (seeds 1, 2, 3) have no land-fraction guard anywhere in these tests. A regression that drowns the footprint, for example through the falloff or guard terms, would pass all three coast tests.
**Fix:** Assert that land exists before the coast metrics, either in `coast_cases` or in each test:
```rust
let frac = land.iter().filter(|&&l| l).count() as f64 / land.len() as f64;
if !(0.10..=0.75).contains(&frac) {
    failures.push(format!("{}: land fraction {frac:.3}", c.label));
    continue;
}
let coarse_coast = coast_cells(&coarse, bw, bh);
assert!(coarse_coast > 0, "{}: no coarse coast", c.label);
```
In `land_stays_clear_of_the_edge_margin`, also fail when `nearest == usize::MAX`.

### WR-02: Validation accepts margin widths that silently produce a continent with no land

**File:** `tethys-engine/src/stages/crust.rs:216-224`, `669-676`
**Issue:** `validate` lets `shelf_width_m` and `slope_width_m` each go up to 50 000 m. `edge_margin_frac` can go up to 0.30. These limits are checked against nothing domain-relative.

At the 4096-block size (side 81 920 m), `shelf_width_m = slope_width_m = 50 000` gives:
- `margins_m / side_m = 1.22`, so `r_safe` is clamped to `MIN_SAFE_RADIUS = 0.05`. The falloff then starts at rho 0.035, a few cells from the centre.
- `guard = 100 000 / (0.25 * 81 920) ≈ 4.9`.

Every cell is driven to abyss, and the stage returns `Ok` with a valid but empty continent. Defaults are safe, but `edge_margin_frac = 0.30` with the default widths already shrinks `r_safe` to about 0.115, which leaves almost no room for land. `MIN_SAFE_RADIUS` (T-01-33) only keeps the math finite. It does not tell the user that the output is degenerate. These parameters are user-facing through `--set crust.*`.
**Fix:** In `run`, where `side_m` is known, reject combinations whose computed safe radius falls below a working minimum. Return a named error:
```rust
let margins_m = f64::from(p.shelf_width_m) + f64::from(p.slope_width_m);
if 0.5 - f64::from(p.edge_margin_frac) - margins_m / side_m < 0.15 {
    return Err(EngineError::Stage {
        stage: "crust",
        message: format!(
            "crust.shelf_width_m + crust.slope_width_m + edge margin leave no room for land at side {side_m} m"
        ),
    });
}
```
Alternatively, document the behaviour explicitly and lower `MAX_WIDTH_M` for the two margin widths.

## Info

### IN-01: `boundary_type` spec advertises code 3 (transform), which uplift no longer emits

**File:** `tethys-engine/src/stages/uplift.rs:24-31`, `150-156`
**Issue:** 01-08 replaced `class[i]` (which could be 3) with a belt/rift comparison that only writes 0, 1 or 2. The `LayerSpec` still declares `"code: 0 none, 1 convergent, 2 divergent, 3 transform"` and `valid: (0.0, 3.0)`. `layers.json` and the categorical legend therefore advertise a class that never appears.
**Fix:** Change units to `"code: 0 none, 1 convergent, 2 divergent"` and `valid` to `(0.0, 2.0)`, then bump `code_version`. Or note in `meaning` that transform segments contribute nothing and are never labelled.

### IN-02: Tests hardcode `CrustParams` and `ReliefParams` defaults that are publicly reachable

**File:** `tethys-engine/tests/continent.rs:240`, `455-457`; `tethys-engine/tests/uplift_relief.rs:247`, `309`
**Issue:** `margin = 0.12`, `shelf = 4000.0`, `slope = 3000.0` and `amplitude = 150.0` duplicate the defaults with a comment. `tethys_engine::stages::crust` is `pub mod` (`stages.rs:6`) and `CrustParams` is `pub` with `pub` fields. Tuning a default, as 01-09 just did for the coast parameters, silently desynchronises these tests.
**Fix:** Use `tethys_engine::stages::crust::CrustParams::default().edge_margin_frac` and the equivalent fields. Do the same for `ReliefParams` if it is exported.

### IN-03: Edge-margin clearance is verified only on crust `base_height`, not on the final height

**File:** `tethys-engine/tests/continent.rs:453-480`; `tethys-engine/src/stages/uplift.rs:148`
**Issue:** Uplift is weighted by `smoothstep((base - (sea - 1000)) / 1000)`. That weight is about 0.94 on the -150 m shelf and stays above 0 down to -1000 m on the slope, so a convergent belt can raise shelf and slope cells above sea level, seaward of the crust coastline. `land_stays_clear_of_the_edge_margin` checks only crust output. `ocean_ring_holds_on_final_height` checks only the inner `edge_margin_frac` band. Neither test bounds how close land in the final relief height may get to the edge.
**Fix:** If the "land clear of margin plus shelf plus slope" property is meant for the final map, run the same slack check on `relief/height`. Otherwise, document that it is a crust-only property.

### IN-04: Misleading field name when `speed_max` is NaN

**File:** `tethys-engine/src/stages/crust.rs:254-262`
**Issue:** When `speed_max` is NaN, `speed_min <= speed_max` is false, so the error names `crust.speed_min`, which is valid, rather than `crust.speed_max`.
**Fix:** Validate `speed_max` before the `speed_min <= speed_max` comparison.

---

_Reviewed: 2026-11-18T19:27:32Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: quick_
