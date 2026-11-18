---
phase: 01-deterministic-engine-and-first-look
plan: 02
subsystem: engine
tags: [rust, blake3, binary-format, stage-pipeline, cache, crust, determinism]

requires:
  - phase: 01-01
    provides: "write_atomic, hex, hash/unit_f32, resolve_section, Overrides::check_sections, continent_spec, continent_dir, continent-only generate"
provides:
  - "TETHYSMF binary map container (mapfile::{encode, write, decode, read}) with validated writer and hostile-input-safe reader"
  - "Stage trait + LayerSpec + StageCtx + Inputs; static stages::PIPELINE and stages::find"
  - "Stage cache key (blake3, D-06) and staged generate runner with restart-from-cache, --through and --no-cache"
  - "crust stage writing crust/base_height (m, relative to sea_level_m): hashed-ellipse footprint, shelf/slope/abyss margin, abyss edge band"
  - "CrustParams with field-named validation (crust.{field})"
affects: [01-03 determinism check, 01-04 plate-lite stages, 01-05 render core and sidecar, 01-06/01-07 viewer, Phase 2 chunk reader]

actuals:
  tokens: 13196      # chars/4 over added lines in tethys-engine and tethys-cli (52782 chars)
  tasks: 3
  commits: 5
plan_head_before: fc5033c6c938e0d4dd204196c73a8b9bc076e2bf
plan_head_after: 1bf7ab8d8ee63db630f400ae0fab98ed0e7d15e5

tech-stack:
  added: []
  patterns:
    - "Map files: {out}/{seed}/k{X}_{Z}/{stage}-{key16}.tmap beside continent-{key16}.json; key16 = first 16 hex of the stage cache key"
    - "Stage cache key = blake3('tethys-cache-v1', SCHEMA_VERSION, len-prefixed stage name, code_version, len-prefixed world bytes, len-prefixed stage bytes, seed, k_x, k_z, per input len-prefixed stage/layer + file hash)"
    - "Header param_hash = blake3(len-prefixed world bytes, len-prefixed stage bytes); Run.param_hash = blake3(len-prefixed world bytes, then each PIPELINE stage name + bytes)"
    - "Every stage's params are resolved and validated up front (before any write), even stages beyond --through"
    - "Stage timings only on stderr as '{stage} {key16} {ms} ms computed|cached'; wall-clock read via one #[allow]ed helper in pipeline.rs"
    - "Bump Stage::code_version whenever output bytes change (cache relies on it)"

key-files:
  created:
    - tethys-engine/src/mapfile.rs
    - tethys-engine/src/stages.rs
    - tethys-engine/src/stages/crust.rs
  modified:
    - tethys-engine/src/lib.rs
    - tethys-engine/src/pipeline.rs
    - tethys-engine/tests/continent.rs
    - tethys-cli/src/main.rs

key-decisions:
  - "Map-file layout fixed as in the plan (TETHYSMF, schema u32, u16-prefixed strings, layer table with absolute offsets); reader limits: strings <= 256 bytes, <= 64 inputs/layers, dims 1..=4096"
  - "CrustParams defaults kept exactly as planned (shape_count 4, edge_margin_frac 0.12, land_height_m 250, land_rise_m 8000, shelf_depth_m -150, shelf_width_m 4000, slope_width_m 3000, abyss_depth_m -3500); the 3x3 closure test passed without tuning"
  - "Crust shelf falls linearly from the coast to shelf_depth_m; land rise and continental slope use the polynomial smoothstep"
  - "A cache hit trusts the keyed file after full structural decode; a corrupt cached file is an error (rerun with --no-cache), not a silent recompute"

patterns-established:
  - "New stage = new file under stages/, one pub mod line and one PIPELINE entry; no edits to existing stages"
  - "Parameter section errors name section.field; stage validate() runs inside resolve_params"

requirements-completed: [ENG-01, ENG-02, ENG-03, ENG-04, ENG-06]

coverage:
  - id: D1
    description: "tethys generate writes a TETHYSMF crust map file beside the continent JSON through the PIPELINE runner; per-stage timing on stderr only; no timing or .tmp- files in the continent dir"
    requirement: ENG-01
    verification:
      - kind: e2e
        ref: "cargo run -p tethys-cli -- generate --seed 42 --k 0,0 --out target/p02-t1 (head -c 8 crust-*.tmap = TETHYSMF; stderr matches ^crust [0-9a-f]{16} [0-9]+ ms (computed|cached)$)"
        status: pass
      - kind: integration
        ref: "tethys-engine/tests/continent.rs#continent_dir_holds_only_continent_json_and_map_files"
        status: pass
    human_judgment: false
  - id: D2
    description: "Map-file writer rejects NaN, infinity and out-of-range values naming stage/layer/index and leaves no file; reader round-trips and rejects empty, bad magic, schema 2, truncated, n_layers 65, wrong layer length and offset past end without panicking"
    requirement: ENG-01
    verification:
      - kind: unit
        ref: "cargo test -p tethys-engine --lib mapfile (9 tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Restart from cache: identical rerun reports crust cached with unchanged blake3; --no-cache recomputes a byte-identical file; a changed crust parameter writes a second crust file beside the first"
    requirement: ENG-02
    verification:
      - kind: integration
        ref: "tethys-engine/tests/continent.rs#second_identical_run_reuses_the_cached_crust_file, no_cache_recomputes_a_byte_identical_file, changed_crust_parameter_adds_a_second_file_beside_the_first"
        status: pass
      - kind: e2e
        ref: "generate --seed 7 --k 1,1 twice prints 'crust 482ad7b3d202e480 4 ms cached'"
        status: pass
    human_judgment: false
  - id: D4
    description: "Override handling for stages: {} equals no overrides and reordered keys give identical stage keys and param_hash; unknown section and crust.bogus named; CrustParams validation names crust.{field}"
    requirement: ENG-02
    verification:
      - kind: integration
        ref: "tethys-engine/tests/continent.rs#empty_and_absent_overrides_give_the_same_stage_keys, override_key_order_does_not_change_stage_keys, unknown_crust_field_is_rejected_by_name, invalid_crust_value_is_rejected_by_name"
        status: pass
      - kind: unit
        ref: "tethys-engine/src/stages/crust.rs#tests (6 validation tests)"
        status: pass
      - kind: e2e
        ref: "generate --set bogus.x=1 exits 1 naming bogus; --set crust.land_height_m=2000 exits 1 naming crust.land_height_m"
        status: pass
    human_judgment: false
  - id: D5
    description: "Closed continents: seed 42, k in {-1,0,1}^2 at default sizes, every edge-band cell is more than 1000 m below sea level and land fraction is in [0.10, 0.75]; metres_per_cell = 160; height layers in metres; no vertical block constant in stage code"
    requirement: ENG-06
    verification:
      - kind: integration
        ref: "tethys-engine/tests/continent.rs#every_continent_of_the_3x3_grid_is_closed_by_ocean, every_height_layer_is_in_metres"
        status: pass
      - kind: other
        ref: "! grep -rnE 'build_height|block_height|\\b(320|384|1024|4064)\\b' tethys-engine/src/stages"
        status: pass
    human_judgment: false
  - id: D6
    description: "Determinism bans hold for the new engine code (no trig, no banned float methods, no HashMap; randomness only from hash::hash); no new crates"
    requirement: ENG-04
    verification:
      - kind: other
        ref: "cargo clippy --workspace --all-targets -- -D warnings"
        status: pass
      - kind: other
        ref: "cargo tree -p tethys-engine -e normal has no axum|tokio|png|clap|image|bytemuck; Cargo.toml/Cargo.lock unchanged since fc5033c"
        status: pass
    human_judgment: false
  - id: D7
    description: "Crust footprint looks like a plausible continent (shape quality, not just closure)"
    verification: []
    human_judgment: true
    rationale: "Visual plausibility needs a rendered image; the render core arrives in plan 01-05"

duration: 9min
completed: 2026-11-18
status: complete
---

# Phase 1 Plan 02: Map Files, Stage Pipeline and Crust Footprint Summary

**`tethys generate` now runs a static stage PIPELINE that writes blake3-keyed TETHYSMF binary map files with restart-from-cache, starting with a crust stage that gives each continent a hashed-ellipse footprint, shelf/slope/abyss margin and a guaranteed ocean ring, in metres relative to sea level.**

## Performance

- **Duration:** about 9 min
- **Started:** 2026-11-18T16:50:19Z
- **Completed:** 2026-11-18T16:59Z
- **Tasks:** 3
- **Files modified:** 7 (3 created, 4 modified)

## Accomplishments

- `mapfile.rs`: little-endian TETHYSMF container. `encode`/`write` check layers against their `LayerSpec`s (name order, dtype, cell count, finite, in range) and write through `write_atomic`. `decode`/`read` validate magic, schema, string lengths, entry counts, dims and checked length/offset arithmetic before allocating payloads, and return errors rather than panicking.
- `pipeline.rs`: `Stage` trait, `LayerSpec`, `StageCtx`, `Inputs`, `cache_key`, `StageRecord`. `generate` resolves all stage params up front, rejects unknown `--through` names before any write, reuses keyed files unless `no_cache`, and returns per-stage records and the document `param_hash`.
- `stages.rs` + `stages/crust.rs`: `PIPELINE = [&Crust]`. Crust unions `shape_count` hashed ellipses (orientation from a sqrt-normalised hashed vector, no trig), caps the pseudo-distance so the edge band is forced to abyss, and maps it through the land/shelf/slope/abyss profile. `CrustParams` are validated with `crust.{field}` errors.
- CLI: `--through STAGE`, `--no-cache`, and one stderr line per stage (`crust {key16} {ms} ms computed|cached`).

## Task Commits

1. **Task 1: end-to-end crust map file through the PIPELINE runner (tracer)**: `164f7f2` (feat)
2. **Task 2: validated reader and restart from cache**: `18cf99c` (test, RED), `9f7dc64` (feat, GREEN)
3. **Task 3: crust parameter validation, closure and metre units**: `141bf39` (test, RED), `1bf7ab8` (feat, GREEN)

## TDD Evidence

- **Task 2 RED (`18cf99c`):** `cargo test -p tethys-engine --lib mapfile` gave 6 failed / 3 passed. The 6 failures were the decode/read targets, failing on their assertions (`expect("decodes")`, `matches!(.., Truncated|BadLayerTable)`) against a stub `decode` that always errs. The 3 writer-rejection tests passed because Task 1 had already implemented `encode`. `cargo test --test continent`: `second_identical_run_reuses_the_cached_crust_file` failed on `assert!(b.cached)` (line 135). Semantic assessment: valid RED. The targets ran and failed on the planned behaviour, not on build or fixture errors.
- **Task 2 GREEN (`9f7dc64`):** 9/9 mapfile tests and 9/9 continent tests pass.
- **Task 3 RED (`141bf39`):** all 5 crust validation tests that expect rejections failed at `expect_err` (crust.rs:208) against a no-op `validate`. `invalid_crust_value_is_rejected_by_name` also failed. The 3x3 closure, key-order, `{}` and metre-units tests already passed, since the behaviour came from Tasks 1 and 2. Semantic assessment: valid RED.
- **Task 3 GREEN (`1bf7ab8`):** 35 lib tests and 15 continent tests pass.
- The `gsd_run check tdd-red-evidence` classifier was not run. It has no adapter for cargo test's output format, and `workflow.tdd_mode` is false in this project. The RED evidence above comes from reading the real failure output by hand.

## Gortex Reuse Check (GSD Lean)

Ran Gortex `search(operation:"symbols")` twice, covering atomic writes, binary encode/decode, layer headers, blake3 length-prefixed hashing, stage abstraction, smoothstep and ellipse shapes.
- `write_atomic`, `hex`, `hash`, `unit_f32`, `resolve_section`, `Overrides::check_sections`, `continent_dir`, `continent_spec`: **reused directly**.
- `MapFile`/`Header`/`Layer`/`LayerData`/`DType`/`InputRef`/`MapFileError`/`encode`/`write`/`decode`/`read`/`Reader`: **new**. No binary container existed.
- `Stage`/`LayerSpec`/`StageCtx`/`Inputs`/`StageRecord`/`PIPELINE`/`find`: **new**. No stage abstraction existed.
- `cache_key`, plus the private `put`, `stage_param_hash` and `document_hash`: **new**. `continent_key` is a separate continent-only key (different domain tag and fields), so it was left unchanged to keep continent file names stable. Its inline length prefix is a small known duplication of `put`.
- `Crust`/`CrustParams`/`Ellipse`/`profile`/`smoothstep`/`crust_error`: **new**. These are single-use and kept local to crust.rs. `crust_error` mirrors the private `params::world_error`. It was not shared, because `ParamError::new` is private and there are only two uses.

## Files Created/Modified

- `tethys-engine/src/mapfile.rs` (created): binary map container, encode/write/decode/read and unit tests. About 460 code lines plus 260 test lines. This is above the 300-line advisory target, but it is kept as one file because it holds one cohesive format.
- `tethys-engine/src/stages.rs` (created): `PIPELINE`, `find`.
- `tethys-engine/src/stages/crust.rs` (created): crust stage, `CrustParams` and their validation, unit tests.
- `tethys-engine/src/pipeline.rs` (modified): Stage contract, cache key, staged runner with cache reuse.
- `tethys-engine/src/lib.rs` (modified): `pub mod mapfile; pub mod stages;`.
- `tethys-engine/tests/continent.rs` (modified): cache-reuse, no-cache, variant, dir-contents, stage-key, closure and units tests. Existing tests were updated for the new `Request` fields.
- `tethys-cli/src/main.rs` (modified): `--through`, `--no-cache`, stderr stage lines.

## Decisions Made

- Final CrustParams defaults are unchanged from the plan. None needed tuning for the 3x3 closure test (DEC-A14 not exercised).
- The shelf is linear from the coast to `shelf_depth_m`. Land rise and slope use smoothstep.
- On a cache hit the file is trusted after a full structural decode. A corrupt file is an error, and the fix is to rerun with `--no-cache`.

## Interface Notes for Later Plans (deviations from the `<interfaces>`/artifact list)

- `MapFileError` gains a `BadHeader(String)` variant, used for bad dims, over-long strings, non-UTF-8 strings and too many inputs. The plan listed only `BadLayerTable` for table problems.
- `LayerData::dtype()` is public. `DType::{code,size}` are private.
- `Inputs::f32`/`u8` panic if a stage asks for an input it did not declare. The runner checks declared inputs beforehand and returns `EngineError::Stage` if one is missing.
- `generate` resolves and validates every PIPELINE stage's params on every run, including stages after `--through`, so `Run.param_hash` always covers the full document.
- `Request` construction now needs `through` and `no_cache`. The existing integration test helper was updated.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Updated an existing test helper for the new Request fields**
- **Found during:** Task 1
- **Issue:** Adding `through` and `no_cache` to `Request` broke the `Request { .. }` literal in plan 01-01's `tests/continent.rs` helper. That file is not in Task 1's file list.
- **Fix:** Added `through: None, no_cache: false` to the helper.
- **Files modified:** tethys-engine/tests/continent.rs
- **Committed in:** 164f7f2

**2. [Rule 2 - Missing critical] Added `MapFileError::BadHeader`**
- **Found during:** Task 1 / Task 2
- **Issue:** The planned variants had no fit for invalid dims, over-long or non-UTF-8 strings, or too many inputs (header validation required by T-01-01).
- **Fix:** Added the `BadHeader(String)` variant. `encode` applies the same limits as `decode`, so the writer never produces a file the reader rejects.
- **Files modified:** tethys-engine/src/mapfile.rs
- **Committed in:** 164f7f2, 9f7dc64

**3. [Rule 3 - Blocking] clippy `chunks_exact_to_as_chunks` lint**
- **Found during:** Task 2 GREEN
- **Fix:** Decoded f32 payloads with `as_chunks::<4>()`.
- **Committed in:** 9f7dc64

---

**Total deviations:** 3 auto-fixed (2 blocking, 1 missing critical)
**Impact on plan:** Small, local and necessary. No scope creep, no new crates.

## Issues Encountered

None.

## Known Stubs

None. The RED stubs (`decode`, `CrustParams::validate`) were replaced in their GREEN commits.

## User Setup Required

None. No external service configuration is required.

## Next Phase Readiness

- Plan 01-03 can hash every `*.tmap` and `continent-*.json` under fresh directories. Timings never land in the continent dir.
- Plan 01-04 adds Voronoi blocks and boundary classes to `crust` (bump `Crust::code_version`), plus `uplift`/`relief` stages as new files and PIPELINE entries, reading `crust/base_height` through `Inputs::f32`.
- Plan 01-05 reads `.tmap` files with `mapfile::read`, using `LayerSpec.signed`/`units`/`valid` and `Run.param_hash` for sidecars.
- Not yet verified: how the footprint looks. That needs the renderer (D7, human judgment).

## Self-Check: PASSED

- FOUND: tethys-engine/src/mapfile.rs, tethys-engine/src/stages.rs, tethys-engine/src/stages/crust.rs, tethys-engine/src/pipeline.rs, tethys-engine/tests/continent.rs, tethys-cli/src/main.rs
- FOUND commits: 164f7f2, 18cf99c, 9f7dc64, 141bf39, 1bf7ab8
- Plan verification: `cargo clippy --workspace --all-targets -- -D warnings` exit 0; `cargo test --workspace` all pass (2 + 35 + 15 + 0); `generate --seed 7 --k 1,1` rerun prints `cached` for crust.
- All task acceptance criteria re-run and passing.

---
*Phase: 01-deterministic-engine-and-first-look*
*Completed: 2026-11-18*
