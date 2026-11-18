---
phase: 01-deterministic-engine-and-first-look
plan: 09
subsystem: engine
status: complete
tags: [rust, crust, footprint, coast, gradient-noise, domain-warp, ocean-ring, gap-closure, determinism]

requires:
  - phase: 01-08
    provides: "crust v3 with convergent/divergent distance and rate fields; uplift v2 seamless belts; seam regression test"
  - phase: 01-02
    provides: "D-11 hashed ellipses and margin profile, generate runner, cache keys from code_version"
provides:
  - "crust v4: base_height from hashed ellipses evaluated on domain-warped coordinates plus fractal coast noise, minus a smooth rounded-square edge falloff (footprint_s); the straight edge cap is gone"
  - "CrustParams.coast_noise (2.5, 0..=3), coast_warp_frac (0.25, 0..=0.3), coast_wavelength_frac (0.15, 0.05..=1), coast_octaves (8, 1..=8), usable as --set crust.* and viewer p.crust.*"
  - "Coast regression tests on 12 fixed continents: coast_is_fractal_not_smooth_lobes, coast_never_runs_straight_along_a_domain_side, land_stays_clear_of_the_edge_margin"
  - "Construction proof of the ocean ring: edge_band_is_abyss_by_construction; coast_parameters_outside_bounds_are_rejected"
affects: [01 end-of-phase UAT (developer judgment of the continental base), Phase 3 erosion (consumes base_height via uplift and relief)]

actuals:
  tokens: 5009       # chars/4 over the full plan code diff (git diff c7155a3..HEAD, 20037 chars)
  tasks: 2
  commits: 2
plan_head_before: c7155a3459e53514a66d53af0ce1b15451c1d29f
plan_head_after: 5bc925b

tech-stack:
  added: []
  patterns:
    - "Footprint field = SHAPE_WEIGHT x mass(warped u, v) + coast_noise x fbm - (SHAPE_WEIGHT + coast_noise + guard) x smoothstep falloff; the falloff amplitude is the worst-case bound, so the ring holds by construction"
    - "Coast-shape proxies: 4x4-majority coast ratio, longest equal first-land run per side, edge slack against the margin line"

key-files:
  created: []
  modified:
    - tethys-engine/src/stages/crust.rs
    - tethys-engine/tests/continent.rs

key-decisions:
  - "Tuned coast defaults (DEC-A14) to coast_noise 2.5, coast_warp_frac 0.25, coast_wavelength_frac 0.15. The planned 1.2/0.15/0.3 passed every test, but the renders showed the coast following the smooth rounded-square falloff contour on most sides (seed 1 read as a squircle). fbm's real spread (about 0.1 standard deviation) is much smaller than its bound of 1, so a weak coast_noise barely moves the falloff crossing"
  - "FALLOFF_START stays 0.7: a trial at 0.55 dropped seed 42 k=(1,-1) to land fraction 0.087, below the closure test's 0.10 floor"
  - "Measurement println! lines stay in the three coast tests (captured unless --nocapture) so later tuning can read per-continent values without temporary edits"
  - "Commits made on main per the orchestrator's sequential dispatch and branching_strategy none, as in 01-08"

patterns-established:
  - "Coast regression gate: coast_cases(dir) generates the 12 fixed continents through crust; tests collect every failure with its label and value before asserting"

requirements-completed: [ENG-06, ENG-07, ENG-04, ENG-05, VWR-01, VWR-02, VWR-03, VWR-04]

coverage:
  - id: D1
    description: "Fractal coast: coast ratio at least 1.05 on all 12 fixed continents (gap item 1)"
    requirement: ENG-06
    verification:
      - kind: integration
        ref: "tethys-engine/tests/continent.rs#coast_is_fractal_not_smooth_lobes"
        status: pass
    human_judgment: false
  - id: D2
    description: "No straight coast along a domain side and land clear of the edge margin plus 4 cells (gap item 2)"
    requirement: ENG-06
    verification:
      - kind: integration
        ref: "tethys-engine/tests/continent.rs#coast_never_runs_straight_along_a_domain_side"
        status: pass
      - kind: integration
        ref: "tethys-engine/tests/continent.rs#land_stays_clear_of_the_edge_margin"
        status: pass
    human_judgment: false
  - id: D3
    description: "Ocean ring by construction at extreme validated parameters; closure and final-height ring tests still pass"
    requirement: ENG-06
    verification:
      - kind: unit
        ref: "tethys-engine/src/stages/crust.rs#edge_band_is_abyss_by_construction"
        status: pass
      - kind: integration
        ref: "tethys-engine/tests/continent.rs#every_continent_of_the_3x3_grid_is_closed_by_ocean"
        status: pass
      - kind: integration
        ref: "tethys-engine/tests/uplift_relief.rs#ocean_ring_holds_on_final_height"
        status: pass
    human_judgment: false
  - id: D4
    description: "Ranges still come only from convergent segments; seam test and criterion-5 tests unchanged and passing"
    requirement: ENG-07
    verification:
      - kind: integration
        ref: "cargo test -p tethys-engine --test uplift_relief (9 passed)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Determinism: release 3x3 determinism test and check-determinism report no differences"
    requirement: ENG-04
    verification:
      - kind: integration
        ref: "cargo test --release -p tethys-cli --test determinism (1 passed)"
        status: pass
      - kind: other
        ref: "tethys check-determinism --seed 20261118 --out target/gap-gate -> differences: 0"
        status: pass
    human_judgment: false
  - id: D6
    description: "The developer judges the continental base (coast, edge ring, belts, inspector fields) plausible enough to carry into Phase 3 erosion"
    verification: []
    human_judgment: true
    rationale: "Plausibility of a landform is aesthetic; the gap came from the developer's own look at these renders, and the proxies bound the defects but cannot accept the look. See the risk note under Next Phase Readiness."

duration: 13min
completed: 2026-11-18
---

# Phase 1 Plan 09: Continent-Shaped Footprint Summary

**crust v4 builds base_height from the D-11 hashed ellipses on domain-warped coordinates, plus 8-octave fractal coast noise, minus a smooth rounded-square falloff that keeps the ocean ring by construction. The 4x4 coast ratio rises from 1.001-1.010 to 1.37-1.58 on 12 fixed continents, and the longest straight run along a side falls from 140-622 cells to 10-15.**

## Performance

- **Duration:** about 13 min
- **Started:** 2026-11-18T19:10:34Z
- **Completed:** 2026-11-18T19:23Z
- **Tasks:** 2
- **Files modified:** 2

## Accomplishments

- `footprint_s` (private) gives the signed pseudo-distance. It warps (u, v) by two 3-octave fbm fields (`SALT_WARP_U` and `SALT_WARP_V`), takes the max ellipse field there, adds `coast_noise` x fbm (`SALT_COAST`, `coast_octaves`), and subtracts `(SHAPE_WEIGHT + coast_noise + guard) x smoothstep((rho - 0.7) / 0.3)`. Here rho is the rounded-square radius `sqrt(sqrt(x^4 + z^4))`, built from multiplication and sqrt only.
- The straight edge cap in `Crust::run` is deleted. `profile`, `Ellipse`, `ellipses` and their hash indices are unchanged. The ring guarantee is written above `footprint_s`.
- Crust-local `gradient_noise`, `fbm`, `fade` and `GRADIENTS` duplicate relief.rs under a `// note:` comment. relief.rs and uplift.rs are byte-unchanged (`git diff --quiet a6f1935 -- tethys-engine/src/stages/relief.rs` exits 0).
- `code_version` 3 -> 4, so every downstream cache key changes. No Cargo.toml or Cargo.lock change.

## Measurements

RED at HEAD c7155a3, which has the same crust footprint as a6f1935:

```
test coast_is_fractal_not_smooth_lobes ... FAILED
  coast ratio 1.002 1.005 1.004 1.001 1.003 1.002 1.010 1.001 1.005 (seed 42 grid), 1.010 1.007 1.006 (seeds 1-3)
test land_stays_clear_of_the_edge_margin ... FAILED
  edge slack 0.25 cells on 10 of 12, 1.25 on seed 42 k=(0,1) and k=(1,0)
test coast_never_runs_straight_along_a_domain_side ... FAILED
  longest equal run 249/55 540/89 622/98 485/117 510/101 608/106 150/48 152/48 144/59 (seed 42 grid), 140/48 163/48 235/48 (seeds 1-3)
test result: FAILED. 0 passed; 3 failed
```

Final values with the tuned defaults (seeds 1-3 at 4096 blocks = 512 cells; edge slack = nearest land index minus floor(0.12 w) + 7000 / metres_per_cell):

| Continent | Coast ratio | Longest run / bound | Edge slack (cells) | Land fraction |
|-----------|-------------|---------------------|--------------------|---------------|
| seed 42 k=(-1,-1) | 1.542 | 12 / 55 | 62.25 | 0.167 |
| seed 42 k=(-1,0) | 1.442 | 12 / 89 | 100.25 | 0.194 |
| seed 42 k=(-1,1) | 1.541 | 12 / 98 | 113.25 | 0.179 |
| seed 42 k=(0,-1) | 1.457 | 13 / 117 | 138.25 | 0.184 |
| seed 42 k=(0,0) | 1.426 | 11 / 101 | 123.25 | 0.188 |
| seed 42 k=(0,1) | 1.478 | 13 / 106 | 133.25 | 0.175 |
| seed 42 k=(1,-1) | 1.522 | 11 / 48 | 36.25 | 0.118 |
| seed 42 k=(1,0) | 1.429 | 10 / 48 | 43.25 | 0.166 |
| seed 42 k=(1,1) | 1.502 | 11 / 59 | 70.25 | 0.172 |
| seed 1 | 1.433 | 10 / 48 | 31.25 | 0.137 |
| seed 2 | 1.584 | 13 / 48 | 32.25 | 0.135 |
| seed 3 | 1.371 | 15 / 48 | 30.25 | 0.146 |

With the planned defaults (1.2 / 0.15 / 0.3) Task 1 already passed: ratio 1.073-1.225, runs 13-30, slack 31-148 cells, land fraction 0.134-0.216. The tuning below was driven by the renders, not by a failing test.

### Tuned defaults (DEC-A14, within validated ranges, no seed or bound changed)

| Knob | Planned | Final | Why |
|------|---------|-------|-----|
| coast_noise | 1.2 | 2.5 | The seed 1 and seed 42 renders showed the coast tracing the rounded-square falloff contour on most sides. fbm's spread is about 0.1 standard deviation, against the bound of 1 that sets the falloff amplitude, so weak noise barely moves the crossing. |
| coast_warp_frac | 0.15 | 0.25 | A stronger warp breaks up the ellipse outlines where they set the coast. |
| coast_wavelength_frac | 0.3 | 0.15 | Finer base wavelength: bays and headlands at continent scale rather than one broad bulge. |
| FALLOFF_START | 0.7 | 0.7 (unchanged) | A trial at 0.55 gave seed 42 k=(1,-1) land fraction 0.087 and failed the closure test, so it was reverted. |

Override sweeps used for the choice (renders under the session scratchpad, not committed): (3.0, 0.3, 0.15) gave the most irregular coast but puts two defaults at their range maxima. (3.0, 0.3, 0.3) was still squircle-like. (2.5, 0.25, 0.15) was chosen.

## Phase Gate (D-07, D-17)

- `cargo clippy --workspace --all-targets -- -D warnings`: clean. `cargo fmt --all -- --check`: clean.
- `cargo test --workspace`: every target ok, 0 failed. That covers engine lib 49 (including the 2 new crust tests), continent 18, uplift_relief 9, cli 12, render 5 and serve 23.
- `cargo test --release -p tethys-cli --test determinism`: `test result: ok. 1 passed`.
- `tethys check-determinism --seed 20261118 --out target/gap-gate`: last line `differences: 0`.
- Tracer verify: `generate --seed 42 --k 0,0 --out target/gap-09` writes crust, uplift and relief `.tmap` files. Release crust takes about 890 ms, up from 581 ms at v3, because of the 14 gradient evaluations per cell.

## Renders (developer look-set, not committed)

- `target/gap-look/s42_k0_0_relief_height.png`
- `target/gap-look/s42_k0_0_crust_base_height.png`
- `target/gap-look/s42_k0_0_uplift_uplift.png`
- `target/gap-look/s1_k0_0_relief_height.png` (seed 1, 4096 blocks, relief.noise_amplitude_m=0)

Each has its `.json` sidecar beside it.

## Task Commits

1. **Task 1 (tracer): continent-shaped footprint end to end.** `66662ed` (feat) touched crust.rs and tests/continent.rs. The tracer gate ran the automated verify again (generate, continent 18 passed, uplift_relief 9 passed, clippy): passed, then expanded.
2. **Task 2: ring proof, coast validation tests, default tuning.** `5bc925b` (test) touched crust.rs.

## Gortex Reuse Conclusions (GSD Lean)

Query: `search(symbols, "gradient noise fbm fractal domain warp falloff rounded square coast")`. It returned only `relief::gradient_noise`, `relief::fbm` and its test, plus unrelated crust and pipeline symbols.

- `gradient_noise`, `fbm`, `fade`, `GRADIENTS`: relief.rs has private equivalents, and this is their second use. They are duplicated into crust.rs under a `// note:` comment (rule of two). The fbm here takes a salt and fixed gain and lacunarity instead of `ReliefParams`. relief.rs stays untouched so its bytes cannot change.
- `footprint_s`: no falloff, warp or coast code exists. New and private.
- Constants `SHAPE_WEIGHT`, `FIELD_SCALE`, `COAST_GAIN`, `COAST_LACUNARITY`, `WARP_WAVELENGTH_FRAC`, `WARP_OCTAVES`, `FALLOFF_START`, `MIN_SAFE_RADIUS`, `SALT_COAST`, `SALT_WARP_U`, `SALT_WARP_V`: single-file and new.
- Test helpers `CoastCase`, `coast_cases`, `coast_cells`, `majority4`, `longest_equal_run`, `longest_side_run`: no equivalents in the tests. Kept local to tests/continent.rs.
- Reused unchanged: `crust::smoothstep`, `crust::profile`, `crust::Ellipse`, `crust::ellipses`, `hash::hash`, `crust_error`, and the test helpers `fresh_dir`, `overrides` and `crust`.

## Decisions Made

See key-decisions in the frontmatter. The coast defaults were tuned from the renders, and FALLOFF_START was kept.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Coast defaults produced a squircle footprint**
- **Found during:** Task 2 (rendering the look-set)
- **Issue:** With coast_noise 1.2, warp 0.15 and wavelength 0.3, every automated proxy passed. The renders, though, showed seed 1 at 4096 blocks as a rounded square, and seed 42 had a smooth falloff contour on three sides. That fails the plan's intent: an irregular coast with no coast running along a domain edge.
- **Fix:** Tuned the defaults within their validated ranges to 2.5, 0.25 and 0.15 (table above). No formula, bound or seed changed.
- **Files modified:** tethys-engine/src/stages/crust.rs
- **Verification:** The full continent and uplift_relief suites pass, and the whole phase gate was run again after the tuning.
- **Committed in:** 5bc925b

### Process notes

- **TDD RED for Task 2 was not observable.** The validation and `footprint_s` were written in Task 1, the tracer slice, so the two unit tests passed on first run. The behaviour they prove did not exist at plan start, as in 01-08.
- **Protected-branch guard.** As in 01-08, I committed on `main` per the sequential dispatch and `branching_strategy: none`. Nothing was pushed.

---

**Total deviations:** 1 auto-fixed (1 bug: default tuning)
**Impact on plan:** Defaults only. The design, validated ranges and test bounds are as planned.

## Issues Encountered

None blocking.

## Known Stubs

None.

## User Setup Required

None.

## Next Phase Readiness

The developer's judgment is deferred to the end-of-phase UAT (`01-UAT.md`, human_verify_mode end-of-phase). This plan's human-check block lists the five expectations. 01-UAT.md was not edited.

**Risk for that judgment (honest read of the renders):**
- At 4096 blocks (seeds 1-3), the outline is still bounded by the rounded-square falloff along parts of the west and east coasts. Those stretches are rough, but the overall envelope is squarish.
- The root cause is structural. The hashed ellipses reach up to about 0.475 of the side from the centre, while the safe radius is only about 0.29 at 4096 blocks. On top of that, the falloff amplitude must cover the |fbm| <= 1 bound, so the falloff is steep wherever it cuts the ellipses.
- If the developer rejects this, the fixes need a plan revision. Candidates: scale the ellipse sizes to r_safe (same hash indices), or use a tighter proven bound on |gradient noise|. Default tuning alone cannot fix it.
- The tuned coast also shows inland seas and lakes on seed 42 at the default size.

Separately, the seed 42 renders show a faint square patch around the central belt end. It looks like it comes from uplift or relief rather than the footprint. This plan did not investigate it.

## Self-Check: PASSED

- FOUND: tethys-engine/src/stages/crust.rs, tethys-engine/tests/continent.rs
- FOUND: 66662ed, 5bc925b (both ancestors of HEAD)
- FOUND: the four PNGs and four `.json` sidecars under target/gap-look
