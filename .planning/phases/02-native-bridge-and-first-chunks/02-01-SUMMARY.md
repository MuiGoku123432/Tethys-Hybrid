---
phase: 02-native-bridge-and-first-chunks
plan: 01
subsystem: engine
tags: [rust, column-function, relief, bilinear, spawn]
requires:
  - phase: 01-simulation-engine
    provides: pipeline::generate through relief, mapfile, continent placement
provides:
  - tethys_engine::column (column_at, ocean_column, covering_continent, find_spawn, ColumnSettings, Column, Material, ContinentColumns)
  - bilinear and VERTICAL_M_PER_BLOCK_DEFAULT shared by engine and render
affects: [02-05 tethys-jni, 02-06 chunk fill, Phase 6 block zoom]
actuals:
  tokens: 5500
  tasks: 2
  commits: 2
plan_head_before: aafdb39ba390a015cb9579592836a1ef84bdf36a
plan_head_after: bdfa5030e6057d4125c13a5abcc09430c6efba36
tech-stack:
  added: []
  patterns:
    - "One column rule in the engine; render and later JNI call it"
    - "Chunk-time ColumnSettings kept out of WorldParams and cache keys"
key-files:
  created:
    - tethys-engine/src/column.rs
    - tethys-engine/tests/column.rs
  modified:
    - tethys-engine/src/lib.rs
    - tethys-render/src/profile.rs
key-decisions:
  - "Cell-centre block sampling is not exact at a cell value: block 8i+4 maps to u = i + 0.0625 under the D-06 formula, so tests compare against an independent bilinear restatement rather than the raw cell value"
requirements-completed: [COL-01]
status: complete
---

# Phase 2 Plan 01: Column function Summary

The engine now owns the single column rule: `column_at` turns `relief/height` into surface y, water y and a Soil/Sand/Gravel code, with an open-ocean rule outside every domain, validated settings and a deterministic nearest-land spawn.

## Accomplishments

- `tethys-engine/src/column.rs`: `ContinentColumns::load` (generate through relief, keep only `height`), `column_at`, `ocean_column`, `covering_continent` (half-open domain), `ColumnSettings::validate` (errors name `column.FIELD`), `find_spawn`.
- `bilinear` (now public) and `VERTICAL_M_PER_BLOCK_DEFAULT` moved from `tethys-render` into the engine; `profile.rs` re-exports the constant and calls the engine sampler, so the viewer import path is unchanged.
- Seven integration tests plus two unit tests cover the cell values, outside-domain ocean, domain edges, floor clamp, settings validation, seam-free rows and spawn.

## Task Commits

1. Task 1 (tracer): `5e1234f` - column rule, loader, moved bilinear, render re-export
2. Task 2: `bdfa503` - ocean rule, validation, spawn, edge tests

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Plan claim that a cell-centre block equals the cell value is wrong**
- **Found during:** Task 1 (first test run: expected surface 41, got 42)
- **Issue:** With `u = (x - origin + 0.5) / 8 - 0.5`, no integer block maps exactly to a cell centre (block 8i+4 gives u = i + 0.0625), so `column_at` is a slight bilinear mix, not the raw cell value.
- **Fix:** The test restates the sampling rule independently (`height_at_block`) and picks cells whose 2x2 neighbourhood lies inside one height band, so the expected material is stable.
- **Files modified:** tethys-engine/tests/column.rs
- **Commit:** 5e1234f

**2. [Minor] Test fixture is shared and not removed**
- One generated continent is shared by all tests through `OnceLock` (generated once, wiped on first use) under `CARGO_TARGET_TMPDIR`, instead of one work dir removed per test.

**3. [Minor] Module order:** `pub mod column;` sits before `pub mod continent;` (alphabetical, as rustfmt orders it) rather than after.

## Auth Gates

None.

## Known Stubs

None.

## Threat Flags

None. `Cargo.toml` and `Cargo.lock` are unchanged (T-02-SC).

## Verification

- `cargo test -p tethys-engine` (all suites), `-p tethys-render`, `-p tethys-viewer`: pass.
- `cargo clippy -p tethys-engine -p tethys-render -p tethys-viewer --all-targets -- -D warnings`: clean; `cargo fmt --check`: clean.

## Self-Check: PASSED

- FOUND: tethys-engine/src/column.rs, tethys-engine/tests/column.rs
- FOUND commits: 5e1234f, bdfa503
