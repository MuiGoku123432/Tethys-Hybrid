---
phase: 01-deterministic-engine-and-first-look
plan: 04
subsystem: engine
status: complete
tags: [rust, plate-lite, voronoi, uplift, gradient-noise, fbm, stage-pipeline, cache, determinism]

requires:
  - phase: 01-02
    provides: "Stage trait, LayerSpec, Inputs, PIPELINE runner with per-stage cache keys, mapfile read/write, crust stage (base_height), resolve_section"
  - phase: 01-01
    provides: "hash/unit_f32 splitmix counter hash, ContinentSpec, WorldParams"
provides:
  - "crust stage v2: plate_id, boundary_dist (m), closing_rate, boundary_class layers beside base_height"
  - "uplift stage: uplift (m) and boundary_type layers (the Phase 3 erosion contract)"
  - "relief stage: height (m) = base_height + uplift + noise_amplitude_m x fbm"
  - "PIPELINE = crust, uplift, relief"
  - "criterion-5, restart-from-stage and final-height ocean-ring integration tests at 4096+ blocks"
affects: [01-05 render core and sidecar, 01-06/01-07 viewer, Phase 2 chunk reader, Phase 3 erosion]

actuals:
  tokens: 8374      # chars/4 over added lines of the plan diff (33496 chars)
  tasks: 2
  commits: 3
plan_head_before: e821255b0ca2e154fc05713728b1a28dd76b31b5
plan_head_after: 55f87fca3e91ca1e6690b631acf00b73f523df91

tech-stack:
  added: []
  patterns:
    - "Plate-lite: n x n hashed jittered seeds (8 hash indices per seed: jitter x/z, dir x/z, speed), all-seed scan with strict less-than, exact a|b bisector distance, closing = -dot(v_b - v_a, n), shear = |cross|"
    - "Belt kernel (1 - t^2)^2, exactly 0 from t = 1; uplift multiplied by polynomial-smoothstep land mask over base_height from sea-1000 to sea"
    - "Relief noise: 2D gradient noise, 8 literal unit gradients, quintic fade, bilinear blend, f64 floor/mul/add only; fbm coarsest-first normalised by amplitude sum"
    - "Zero noise amplitude skips the noise term entirely so height bits equal (base + uplift) bits"

key-files:
  created:
    - tethys-engine/src/stages/uplift.rs
    - tethys-engine/src/stages/relief.rs
    - tethys-engine/tests/uplift_relief.rs
  modified:
    - tethys-engine/src/stages/crust.rs
    - tethys-engine/src/stages.rs

key-decisions:
  - "All planned defaults kept; no tuning was needed: crust blocks_per_side 4, seed_jitter 0.8, speed 0.2..1.0, transform_ratio 0.5; uplift peak 3000 m, belt half-width 6000 m, rift 400 m, closing_ref 1.0; relief amplitude 150 m, wavelength 6000 m, 5 octaves, lacunarity 2, gain 0.5. Seeds 1, 2, 3 passed every criterion-5 test first time."
  - "Noise lattice coordinates and the noise sum use f64 (plan sketched f32): at 16384 blocks and 8 octaves of lacunarity 3 the lattice coordinate reaches about 1.4M, where f32 spacing is about 0.1 lattice units; still floor/mul/add only (D-12)"
  - "closing_rate is clamped to [-4, 4] before writing so f32 rounding at speed_max 2 can never trip the layer's valid range"
  - "Noise corner index packs 24-bit x, 24-bit z and the octave above bit 48 into the hash index; validated parameters keep corners below 2^24"

patterns-established:
  - "A new stage is a new file plus one pub mod line and one PIPELINE entry (ENG-02 evidence: lib.rs, pipeline.rs, params.rs, mapfile.rs, continent.rs untouched)"
  - "Stage helpers used by two stage files are duplicated with a // note: comment (smoothstep in crust.rs and uplift.rs)"

requirements-completed: [ENG-07, ENG-02, ENG-03, ENG-04]

coverage:
  - id: D1
    description: "tethys generate --seed 42 --k 0,0 writes crust, uplift and relief map files (also with --set relief.noise_amplitude_m=0)"
    requirement: ENG-02
    verification:
      - kind: e2e
        ref: "cargo run -q -p tethys-cli -- generate --seed 42 --k 0,0 --out target/p03-t1; ls crust-*.tmap uplift-*.tmap relief-*.tmap"
        status: pass
    human_judgment: false
  - id: D2
    description: "Convergent boundaries raise belts above 1000 m for seeds 1, 2, 3 at 4096 blocks; every cell with uplift above 500 m is convergent"
    requirement: ENG-07
    verification:
      - kind: integration
        ref: "tethys-engine/tests/uplift_relief.rs#belts_rise_on_convergent_boundaries"
        status: pass
    human_judgment: false
  - id: D3
    description: "Criterion 5: zero noise gives height bits == (base_height + uplift) bits and max height above 1000 m for seeds 1, 2, 3; belt_half_width_m, blocks_per_side and peak_uplift_m each move or lower the ranges"
    requirement: ENG-07
    verification:
      - kind: integration
        ref: "tethys-engine/tests/uplift_relief.rs#zero_noise_height_is_base_plus_uplift_bit_for_bit"
        status: pass
      - kind: integration
        ref: "tethys-engine/tests/uplift_relief.rs#ranges_move_with_plate_and_uplift_parameters"
        status: pass
    human_judgment: false
  - id: D4
    description: "Noise only perturbs detail: default noise touches most cells within +-150 m, and every cell above 800 m has uplift above 300 m"
    requirement: ENG-07
    verification:
      - kind: integration
        ref: "tethys-engine/tests/uplift_relief.rs#noise_perturbs_detail_but_never_places_ranges"
        status: pass
      - kind: unit
        ref: "tethys-engine/src/stages/relief.rs#fbm_is_bounded_varied_and_repeatable"
        status: pass
    human_judgment: false
  - id: D5
    description: "Restart from stage: a relief-only change reuses crust and uplift files (same path and blake3) and writes a second relief file"
    requirement: ENG-02
    verification:
      - kind: integration
        ref: "tethys-engine/tests/uplift_relief.rs#relief_only_change_restarts_from_relief"
        status: pass
    human_judgment: false
  - id: D6
    description: "Ocean ring holds on the final height for seed 42 over the 3x3 grid at default sizes; base_height, boundary_dist, uplift and height all declare units m"
    requirement: ENG-03
    verification:
      - kind: integration
        ref: "tethys-engine/tests/uplift_relief.rs#ocean_ring_holds_on_final_height"
        status: pass
      - kind: integration
        ref: "tethys-engine/tests/uplift_relief.rs#metre_layers_declare_units_m"
        status: pass
    human_judgment: false
  - id: D7
    description: "New stages stay deterministic across visit orders and fresh processes (ENG-04/ENG-05 grid)"
    requirement: ENG-04
    verification:
      - kind: integration
        ref: "cargo test --release -p tethys-cli --test determinism"
        status: pass
    human_judgment: false

duration: 6min
completed: 2026-11-18
---

# Phase 1 Plan 04: Plate-lite Uplift and Relief Summary

**Voronoi plate blocks with closing-rate boundary classes drive (1 - t^2)^2 mountain belts in a new uplift stage, and a new relief stage adds bounded hand-written gradient-noise fbm, so ranges have a tectonic cause and survive zero noise.**

## Performance

- **Duration:** about 6 min
- **Started:** 2026-11-18T17:06:47Z
- **Completed:** 2026-11-18T17:12Z
- **Tasks:** 2
- **Files modified:** 5
- **Debug-profile test time:** `cargo test -p tethys-engine --test uplift_relief` runs 7 tests in about 2.3 s; the whole engine crate test run takes about 7 s wall including the build. The release determinism grid (3x3 at default sizes, all three stages) passes in about 13.4 s.

## Accomplishments

- Crust stage (code_version 2) adds plate-lite blocks: `plate_id`, `boundary_dist` (m), `closing_rate`, `boundary_class`; `base_height` unchanged.
- Uplift stage writes `uplift` (m) and `boundary_type`, with uplift faded to zero offshore so the abyss edge band holds.
- Relief stage writes `height` (m) = base + uplift + 150 m x fbm by default; with zero amplitude it is bit-exact base + uplift.
- ENG-02 shown both ways: adding two stages needed only new files plus `stages.rs` lines, and a relief-only change restarts from relief.

## Task Commits

1. **Task 1: Convergent plate boundaries raise belts through crust, uplift and relief** - `ee2a563` (feat). Files: tethys-engine/src/stages.rs, tethys-engine/src/stages/crust.rs, tethys-engine/src/stages/relief.rs, tethys-engine/src/stages/uplift.rs, tethys-engine/tests/uplift_relief.rs
2. **Task 2 RED: failing detail-noise test plus criterion-5, restart and ring tests** - `344d479` (test). Files: tethys-engine/src/stages/uplift.rs, tethys-engine/tests/uplift_relief.rs
3. **Task 2 GREEN: relief gradient-noise detail** - `55f87fc` (feat). Files: tethys-engine/src/stages/relief.rs

Every commit touches only the five `files_modified` paths. lib.rs, pipeline.rs, params.rs, mapfile.rs, continent.rs and all tethys-cli files are untouched (ENG-02 evidence).

## TDD Gate Compliance (Task 2)

- **RED** (`344d479`): `cargo test -p tethys-engine --test uplift_relief` exited non-zero with 6 passed, 1 failed. The target test `noise_perturbs_detail_but_never_places_ranges` failed on its planned assertion: `seed 1: noise touched only 0 cells`. Semantic assessment: a valid RED. The target ran and failed on the noise-presence assertion for the intended reason (relief had no noise term); there was no build, discovery or fixture fault. The machine classifier (`gsd_run check tdd-red-evidence`) was not run because it has no adapter for cargo/libtest console output, so this assessment is manual.
- **GREEN** (`55f87fc`): all 7 integration tests and the new relief unit tests pass.
- **REFACTOR:** none needed.

## Gortex Reuse Check (GSD Lean)

Query `search(symbols, "smoothstep polynomial gradient noise fbm bump kernel unit vector normalise")`:
- **smoothstep** (polynomial 3t^2 - 2t^3): already exists as a private function in crust.rs. Uplift needs it too, so it is duplicated in uplift.rs with a `// note:` comment. That is the rule of two, and the plan bans touching shared files.
- **hashed unit vector / direction normalisation:** exists inline in `crust::ellipses`. The plate motion vector repeats it in the same file with a `// note:` comment rather than changing the existing ellipse code.
- **gradient noise, fbm, fade, bump kernel:** nothing similar exists. Each is a new private helper in the only stage file that uses it (relief.rs, uplift.rs).
- **hash / unit_f32:** reused directly from hash.rs.

## Decisions Made

See `key-decisions` in the frontmatter. In short: every default stayed as planned with no tuning; the noise uses f64 lattice coordinates; closing_rate is clamped to [-4, 4].

## Deviations from Plan

**1. [Plan expectation] Only the detail-noise test was RED, not the criterion-5 and restart tests**
- **Found during:** Task 2 RED
- **Issue:** The plan said to watch the criterion-5 and restart tests fail before the noise lands. Task 1 already delivered what they check: height = base + uplift is bit-exact, and any relief parameter change gives a new relief key. So they passed right away.
- **Fix:** Added a real RED target, `noise_perturbs_detail_but_never_places_ranges`, which asserts that default noise touches most cells within the amplitude. It failed before the noise landed and passes after. The criterion-5 and restart tests stay as regression guards.
- **Files modified:** tethys-engine/tests/uplift_relief.rs
- **Commit:** 344d479

**2. [Rule 2 - Robustness] f64 noise coordinates and closing_rate clamp**
- **Issue:** f32 noise lattice coordinates lose precision at the largest validated sizes and octave counts. closing_rate could round just past the declared range of +-4 at speed_max 2.
- **Fix:** Noise is computed in f64 and cast once into the f32 layer. closing_rate is clamped to [-4, 4].
- **Files modified:** tethys-engine/src/stages/relief.rs, tethys-engine/src/stages/crust.rs
- **Commits:** 55f87fc, ee2a563

Small additions: unit tests for UpliftParams/ReliefParams validation (`closing_ref` 0 and `octaves` 9 rejected by field name).

## Issues Encountered

- clippy `neg_cmp_op_on_partial_ord` on `!(speed_max <= 2.0)`. Rewritten as a range `contains` check, which still rejects NaN.

## Known Stubs

None.

## Next Phase Readiness

- Plan 01-05 (render core) can render `crust/plate_id`, `crust/boundary_class` and `uplift/boundary_type` as categorical u8 layers, and `relief/height` as the hillshade source.
- Criterion 5 holds on the engine side. The visual check happens at the plan 01-07 human checkpoint.

## Self-Check: PASSED

- FOUND: tethys-engine/src/stages/uplift.rs, tethys-engine/src/stages/relief.rs, tethys-engine/tests/uplift_relief.rs
- FOUND commits: ee2a563, 344d479, 55f87fc (ancestors of HEAD)
