---
phase: 01-deterministic-engine-and-first-look
plan: 03
subsystem: engine
tags: [rust, determinism, blake3, cli, integration-test]

requires:
  - phase: 01-02
    provides: "pipeline::generate (staged, no_cache), continent_dir, stages::PIPELINE, hash::hash, Overrides"
provides:
  - "tethys_engine::determinism: GRID, visit_orders, hash_tree, compare_trees, check_determinism, DeterminismReport, Difference, DiffKind"
  - "`tethys check-determinism --seed N [--out DIR] [--orders 2..=8] [--params F] [--set S.F=V]` with fresh-process rerun"
  - "release-mode full-size integration test tethys-cli/tests/determinism.rs"
affects: [01-04 plate-lite stages (checked automatically via PIPELINE), 01-05 phase-gate re-run]

actuals:
  tokens: 4756       # chars/4 over added lines in tethys-engine and tethys-cli (19025 chars)
  tasks: 2
  commits: 2
plan_head_before: 6e01f1fb7d01c0d9f47d110cfef3486c1f2a2250
plan_head_after: 1d33492a595071269ed81cc0040ba6d044d33aec

tech-stack:
  added: []
  patterns:
    - "Visit orders: Fisher-Yates over GRID, step s of order o draws hash(seed, SALT_ORDER=\"ORDE\", 0, 0, o*16+s) % (s+1)"
    - "Tree comparison: BTreeMap<'/'-relative path, blake3> per tree; differences are OnlyInReference / OnlyInCandidate / ContentDiffers against order-0"
    - "check-determinism work dir {out}/determinism-{seed}/{order-i,fresh}; removed on success, kept on failure"
    - "CLI override flags live in a #[command(flatten)] OverrideArgs shared by generate and check-determinism"

key-files:
  created:
    - tethys-engine/src/determinism.rs
    - tethys-cli/tests/determinism.rs
  modified:
    - tethys-engine/src/lib.rs
    - tethys-cli/src/main.rs

key-decisions:
  - "check_determinism rejects orders == 0 (EngineError::Io InvalidInput); hash_tree errors on non-UTF-8 names and on anything that is not a directory or regular file (symlinks included), so odd entries cannot pass silently"
  - "check-determinism prints each difference as 'difference: TREE PATH (KIND)' before the final 'differences: N' line, so the last stdout line is always the count"
  - "Fresh-process children run with captured stdout/stderr; child stderr is shown only when a child fails"

patterns-established:
  - "Any new PIPELINE stage is covered by the determinism check with no edits to determinism.rs"

requirements-completed: [ENG-05]

coverage:
  - id: D1
    description: "Release `tethys check-determinism --seed 7` at default sizes generates the 3x3 grid in 3 shuffled orders plus a fresh-process rerun, prints 'files per tree: 18' and final line 'differences: 0', exits 0"
    requirement: ENG-05
    verification:
      - kind: e2e
        ref: "cargo run --release -q -p tethys-cli -- check-determinism --seed 7 --out target/p02 (tail -n 1 = 'differences: 0')"
        status: pass
    human_judgment: false
  - id: D2
    description: "One library function backs the subcommand and the integration test; the full-size release test passes and is ignored under debug with the D-17 reason; no small-size override"
    requirement: ENG-05
    verification:
      - kind: integration
        ref: "tethys-cli/tests/determinism.rs#grid_is_byte_identical_across_orders_and_processes (release: 1 passed; debug: 1 ignored)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Comparison is non-vacuous: a one-byte flip in one fresh-tree map file is reported as exactly one ContentDiffers for that path; unit tests cover changed/removed/added paths and per-file hashing"
    requirement: ENG-05
    verification:
      - kind: integration
        ref: "tethys-cli/tests/determinism.rs (tamper step)"
        status: pass
      - kind: unit
        ref: "cargo test -p tethys-engine --lib determinism (3 tests; each fails under a targeted mutation)"
        status: pass
    human_judgment: false
  - id: D4
    description: "Engine stays single-threaded with no thread-pool crate; no new crates; clippy determinism bans hold"
    requirement: ENG-04
    verification:
      - kind: other
        ref: "cargo tree -p tethys-engine -e normal has no rayon|crossbeam; cargo clippy --workspace --all-targets -- -D warnings (0 warnings); Cargo.toml/Cargo.lock unchanged"
        status: pass
    human_judgment: false

duration: 5min
completed: 2026-11-18
status: complete
---

# Phase 1 Plan 03: Visit-Order Determinism Check Summary

**`tethys check-determinism` and a release-mode integration test now generate the 3x3 continent grid (negative k included) in three hash-shuffled visit orders plus fresh `tethys generate` processes at default world sizes, compare the blake3 of every file across the trees, and report zero differences. The check is shown to catch a one-byte tamper.**

## Performance

- **Duration:** about 5 min
- **Started:** 2026-11-18T16:59Z
- **Completed:** 2026-11-18T17:04Z
- **Tasks:** 2
- **Files modified:** 4 (2 created, 2 modified)

## Measured Run Times (release, default sizes, 9 continents x 4 trees)

- `cargo run --release -q -p tethys-cli -- check-determinism --seed 7 --out target/p02`: **1 s** wall clock (binary already built). The second run, for the tracer gate, was also about 1 s.
- `cargo test --release -p tethys-cli --test determinism`: test body **2.10 s**. The whole command took **4 s**, including a 1.66 s incremental release compile.
- Currently 18 files per tree (9 continent JSON plus 9 crust map files). Both times will grow as plan 01-04's stages join PIPELINE.

## Accomplishments

- `determinism.rs`:
  - `GRID` is row-major over {-1,0,1}^2.
  - `visit_orders` gives reproducible Fisher-Yates permutations from `hash` with a private salt.
  - `hash_tree` walks the tree in sorted order and keys a blake3 per file by its '/'-relative path.
  - `compare_trees` compares both the path sets and the hashes.
  - `check_determinism` removes and recreates `order-{i}`, generates sequentially (full pipeline, `no_cache: true`) in each order, then compares every other order tree and every extra tree against `order-0`.
- CLI `check-determinism`:
  - Resets `{out}/determinism-{seed}`, then spawns `current_exe() generate` for each k into `fresh/`, forwarding `--params` and `--set`.
  - Calls `check_determinism` with `fresh-process` as an extra tree.
  - Prints the orders, `files per tree: N`, and `differences: N` as the last line.
  - On zero differences it exits 0 and removes the work dir. Otherwise it exits 1 and keeps the work dir.
- Integration test: fresh-process tree plus 3 orders give zero differences, `trees_compared == 4`, and `files_per_tree >= 9 * (1 + PIPELINE.len())`. It then flips one byte of a map file and asserts exactly one `ContentDiffers` for that path.

## Task Commits

1. **Task 1 (tracer): end-to-end check-determinism.** `c652018` (feat). Tracer gate: `<verify>` was re-run end-to-end after the commit and passed. Expanded to Task 2.
2. **Task 2: non-vacuity unit tests + release integration test.** `1d33492` (test)

## TDD Evidence

- **RED was not obtainable as a failing run.** The Task 1 tracer had to build working `visit_orders`, `hash_tree` and `compare_trees` to pass its own end-to-end verify, so the three Task 2 unit tests passed on their first run (`3 passed`). Nothing was missing to fill in.
- **Substitute evidence (mutation check, not committed):** I broke each target function in turn and ran `cargo test -p tethys-engine --lib determinism`. Each mutation failed exactly its target test on its assertion, and the other two still passed:
  - M1, `compare_trees` ignores content: `compare_trees_reports_changed_removed_and_added_paths` panicked (assert_eq).
  - M2, `visit_orders` does not swap: `visit_orders_are_reproducible_distinct_permutations_of_the_grid` panicked.
  - M3, `hash_tree` hashes the path instead of the contents: `hash_tree_changes_only_the_flipped_file` panicked.
  - The file was restored byte-identical afterwards (`cmp` OK).
- The `gsd_run check tdd-red-evidence` classifier was not run. It has no adapter for cargo test output, and `workflow.tdd_mode` is false in this project.

## Gortex Reuse Check (GSD Lean)

Ran Gortex `search(operation:"symbols")` for "shuffle permutation directory walk tree hash compare files determinism". It found only `hash`, `splitmix64`, `stage_param_hash`, `document_hash` and test helpers.
- `hash::hash`, `pipeline::{generate, Request, EngineError}`, `params::Overrides`, `stages::PIPELINE`, CLI `build_overrides`: **reused directly**. `build_overrides` now takes the shared `OverrideArgs`.
- `GRID`, `SALT_ORDER`, `visit_orders`: **new**. No grid constant or shuffle existed. The continent tests build their 3x3 grid inline.
- `hash_tree`/`walk`, `compare_trees`, `Difference`, `DiffKind`, `DeterminismReport`, `check_determinism`: **new**. No directory walk or tree comparison existed. `document_hash` and `stage_param_hash` hash parameter bytes, not files.
- CLI `CheckArgs`, `OverrideArgs`, `generate_fresh_processes`, `run_check_determinism`: **new**. `OverrideArgs` was extracted from `GenerateArgs` so both subcommands share it.

## Decisions Made

See `key-decisions` in the frontmatter.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Shared override flags extracted into a flattened `OverrideArgs`**
- **Found during:** Task 1
- **Issue:** `build_overrides` took `&GenerateArgs`, so `check-determinism` could not reuse it.
- **Fix:** Moved `--params`/`--set` into `#[derive(Args)] OverrideArgs`, flattened into both `GenerateArgs` and `CheckArgs`. The flags and help text are unchanged.
- **Files modified:** tethys-cli/src/main.rs
- **Commit:** c652018

**2. [Minor] `--orders` parsed as `u8` with clap's ranged parser (2..=8)**
- The plan says `usize`. clap's `value_parser!` range works on fixed-width integers, so the value is parsed as `u8` and converted with `usize::from`. Accepted values and the default (3) match the plan.

**3. Task 2 RED/GREEN collapsed into one `test(...)` commit.** No implementation change was needed (see TDD Evidence).

## Known Stubs

None.

## Threat Mitigations

- T-01-07: the only directories removed are `{out}/determinism-{seed}` (CLI) and `{work}/order-{i}` (library). Both names are built from integers.
- T-01-08: path-set plus content comparison. The full-size tamper is caught in the integration test.
- T-01-SC: no new crates. Cargo.toml and Cargo.lock are unchanged.

## Next Phase Readiness

Plan 01-04's uplift and relief stages are picked up automatically through `PIPELINE`. Plan 01-05 re-runs `check-determinism --seed 7` once all stages exist.

## Self-Check: PASSED

- FOUND: tethys-engine/src/determinism.rs, tethys-cli/tests/determinism.rs
- FOUND: c652018, 1d33492 (ancestors of HEAD)
