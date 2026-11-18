---
phase: 01-deterministic-engine-and-first-look
plan: 01
subsystem: engine
tags: [rust, cargo-workspace, clippy, blake3, serde_json, clap, splitmix64, determinism]

requires: []
provides:
  - Cargo workspace (edition 2024, resolver 3) pinned to Rust 1.98.1, run through ~/.cargo/bin/cargo
  - tethys-engine crate with determinism bans (clippy.toml) proven to fire
  - splitmix64 counter hash (splitmix64, hash, unit_f32)
  - WorldParams + Overrides + resolve_section with canonical bytes and field-named errors
  - jittered-grid continent placement (continent_spec, continent_cell_for_block, BLOCKS_PER_CELL)
  - write_atomic temp-then-rename helper (crate-private) for plan 01-02's map-file writer
  - continent-only generate runner writing {out}/{seed}/k{X}_{Z}/continent-{key16}.json
  - tethys CLI binary with generate --seed --k --out --params --set
affects: [01-02 map files and stage pipeline, 01-03, 01-05 render sidecar, Phase 2 block-to-continent lookup]

actuals:
  tokens: 10239      # chars/4 over the 13 hand-written files changed (Cargo.lock excluded, generated)
  tasks: 2
  commits: 3
plan_head_before: 0b1b28c78c7ab7659a494fa96dcdec5bcbf2aa1c
plan_head_after: 9bfba5e9cf1776116ae021e604218d61290dfc0a

tech-stack:
  added: [blake3 1.8.7 (pure), serde 1.0.229, serde_json 1.0.154, clap 4.6.8]
  patterns:
    - "Parameter sections: serde struct with deny_unknown_fields + default; overrides laid over to_value(T::default()) one field at a time so every error names section.field; canonical bytes = serde_json::to_vec(&T)"
    - "Cache-style keys: blake3 over domain tag, SCHEMA_VERSION, u64-length-prefixed canonical bytes, seed, k; first 16 hex chars in file names"
    - "All output written via write_atomic ({name}.tmp-{pid}-{n} then rename)"
    - "Engine crate lint: clippy.toml + [lints.clippy] disallowed_methods/types = deny; no clippy.toml at repo root"

key-files:
  created:
    - rust-toolchain.toml
    - Cargo.toml
    - Cargo.lock
    - .gitignore
    - tethys-engine/Cargo.toml
    - tethys-engine/clippy.toml
    - tethys-engine/src/lib.rs
    - tethys-engine/src/hash.rs
    - tethys-engine/src/params.rs
    - tethys-engine/src/continent.rs
    - tethys-engine/src/pipeline.rs
    - tethys-engine/tests/continent.rs
    - tethys-cli/Cargo.toml
    - tethys-cli/src/main.rs
  modified: []

key-decisions:
  - "Default world parameters: metres_per_block 20.0, sea_level_m 0.0, size 4096..=16384 blocks, spacing_blocks 20480, jitter_frac 0.8, experimental_small_sizes false"
  - "spacing_blocks is capped at 2^20 blocks in WorldParams::validate so cell*spacing cannot approach i64 overflow (Rule 2 addition to the plan's ranges)"
  - "size_min_blocks > size_max_blocks is rejected naming world.size_min_blocks (Rule 2 addition)"
  - "tethys generate --out defaults to tethys-cache (matches the /tethys-cache .gitignore entry)"
  - "Jitter draws use a private SALT_JITTER (index 0 = x, 1 = z) alongside SALT_SIZE/SHAPE/CLIMATE"

patterns-established:
  - "Run every cargo command as ~/.cargo/bin/cargo from the repo root so rust-toolchain.toml (1.98.1) applies"
  - "Seeds are decimal strings in JSON; hashes are hex strings"

requirements-completed: [ENG-01, ENG-03, ENG-04, ENG-06]

coverage:
  - id: D1
    description: "Pinned toolchain: ~/.cargo/bin/cargo reports 1.98.1 from the repo root"
    requirement: ENG-04
    verification:
      - kind: other
        ref: "~/.cargo/bin/cargo --version | grep -q '^cargo 1\\.98\\.1'"
        status: pass
    human_judgment: false
  - id: D2
    description: "Determinism bans enforced on the engine crate and proven to fire (probe crate fails on x.exp() and HashMap); workspace clippy clean"
    requirement: ENG-04
    verification:
      - kind: other
        ref: "~/.cargo/bin/cargo clippy --workspace --all-targets -- -D warnings"
        status: pass
      - kind: other
        ref: "target/clippy-probe probe (plan 01-01 Task 1 verify)"
        status: pass
    human_judgment: false
  - id: D3
    description: "tethys generate --seed 42 --k 0,0 writes exactly one versioned continent-{key16}.json (schema_version, engine_version, string seed, k, size, origin, metres_per_cell, climate_band); rerun gives identical bytes; missing --seed/--k exits 2"
    requirement: ENG-01
    verification:
      - kind: e2e
        ref: "cargo run -p tethys-cli -- generate --seed 42 --k 0,0 --out target/p01-t1 (+ grep seed/schema_version)"
        status: pass
      - kind: e2e
        ref: "cargo run -p tethys-cli -- generate --seed 7 --k 1,1 twice, sha256 unchanged"
        status: pass
      - kind: e2e
        ref: "cargo run -p tethys-cli -- generate --out target/p01-t1 exits 2"
        status: pass
    human_judgment: false
  - id: D4
    description: "splitmix64 reference values and negative-cell hashing"
    verification:
      - kind: unit
        ref: "tethys-engine/src/hash.rs#splitmix64_matches_reference_values, hash_distinguishes_negative_cells, unit_f32_stays_below_one"
        status: pass
    human_judgment: false
  - id: D5
    description: "Non-overlapping placement: 10,000-cell sweep (cx, cz in [-50, 50]) stays inside its cell with >= 1 block gap, corners map back via div_euclid, block -1 maps to cell -1, specs independent of visit order"
    requirement: ENG-06
    verification:
      - kind: unit
        ref: "tethys-engine/src/continent.rs#placement_sweep_stays_inside_cell_with_gap"
        status: pass
      - kind: unit
        ref: "tethys-engine/src/continent.rs#negative_blocks_map_to_negative_cells"
        status: pass
      - kind: unit
        ref: "tethys-engine/src/continent.rs#specs_are_independent_of_visit_order"
        status: pass
    human_judgment: false
  - id: D6
    description: "World validation boundaries (4096/16384 accepted, 4088/16392/non-multiples rejected, D-17 256 floor only with experimental flag, spacing margin, jitter/scale/sea-level ranges) and metres_per_block / sea_level_m as parameters"
    requirement: ENG-03
    verification:
      - kind: unit
        ref: "tethys-engine/src/params.rs#validate_* and experimental_small_sizes_lowers_floor_to_256"
        status: pass
      - kind: e2e
        ref: "tethys generate --set world.size_min_blocks=1024 exits 1 naming world.size_min_blocks"
        status: pass
    human_judgment: false
  - id: D7
    description: "Overrides by file or flag: unknown section/field named, {} == no overrides, key order irrelevant, different value changes path; --k=-1,0 writes k-1_0"
    requirement: ENG-01
    verification:
      - kind: integration
        ref: "tethys-engine/tests/continent.rs (5 tests)"
        status: pass
      - kind: unit
        ref: "tethys-engine/src/params.rs#set_parses_json_or_falls_back_to_string, set_requires_section_dot_field, check_sections_names_unknown_section"
        status: pass
      - kind: e2e
        ref: "tethys generate --seed 42 --k=-1,0 --set world.jitter_frac=0.5 --out target/p01-t2"
        status: pass
    human_judgment: false

duration: 7min
completed: 2026-11-18
status: complete
---

# Phase 1 Plan 01: Workspace, Determinism Guardrails and Continent Placement Summary

**A Rust 1.98.1 Cargo workspace with clippy-enforced float/HashMap/clock bans, and a working `tethys generate` that places a continent on a jittered grid (splitmix64 + i64 block arithmetic) and writes blake3-keyed, versioned continent JSON, with world parameters that can be overridden by file or flag and are validated with field-named errors.**

## Performance

- **Duration:** 7 min
- **Started:** 2026-11-18T16:39:50Z
- **Completed:** 2026-11-18T16:46:51Z
- **Tasks:** 2 (tracer + TDD)
- **Files modified:** 14 created

## Accomplishments
- The toolchain pin (D-16) now works locally. Rust 1.98.1 (minimal, with clippy and rustfmt) is installed through rustup. The broken `~/.cargo/bin/rustup` link (it pointed at a removed `/opt/homebrew/bin/rustup-init`) now points at `/opt/homebrew/opt/rustup/libexec/bin/rustup`, and `~/.cargo/bin/cargo --version` prints `cargo 1.98.1` from the repo root.
- Engine determinism bans (ENG-04): `tethys-engine/clippy.toml` bans 27 methods for each of f32 and f64 (transcendentals and mul_add), plus `Instant::now`, `SystemTime::now`, `HashMap` and `HashSet`. A probe crate showed the bans fire.
- `tethys generate --seed S --k X,Z [--out DIR] [--params FILE] [--set S.F=V ...]` writes `{out}/{seed}/k{X}_{Z}/continent-{key16}.json`. The bytes are identical on rerun and the file holds no timestamps, paths or hostnames.
- Placement (ENG-06) cannot overlap. Each domain lies strictly inside its own grid cell, which was checked over 10,000 hashed cells including negative ones.

## Task Commits

1. **Task 1: End-to-end `tethys generate` (tracer)**: `0a36d04` (feat)
2. **Task 2: Parameter overrides and non-overlapping placement (TDD)**
   - RED: `2994773` (test). Tests plus compile-only stubs that return `Ok(())`.
   - GREEN: `9bfba5e` (feat)
   - REFACTOR: none needed

## TDD Gate Compliance (Task 2)

- RED evidence: `RUSTC_BOOTSTRAP=1 target/debug/deps/tethys_engine-* -Z unstable-options --format junit validate_rejects_sizes_outside_bounds` exited 101. The classifier (`gsd-tools check tdd-red-evidence`, junit adapter) returned `RED_EVIDENCE_OK` / `target_test_failed`. The record is at `target/tdd-red/record.json` (gitignored).
- Semantic assessment: the target test compiled, ran and failed on its planned assertion (`expected a validation error: ()`) because the stubbed `validate()` returned Ok. There was no build or setup failure. Nine lib tests and 2 integration tests failed in RED. The other new tests (placement sweep, visit-order purity, override key order) passed already, because Task 1 had implemented placement and canonical bytes.
- `cargo test` output on stable is not a format the classifier supports. libtest's JUnit formatter was enabled at runtime with `RUSTC_BOOTSTRAP=1` on the test binary only; the compilation was unchanged.
- GREEN: all 20 lib tests and 5 integration tests passed.

## Gortex Reuse Check (GSD Lean)

- Before Task 1 I ran `search(symbols)` for "splitmix64 hash, continent placement grid, world parameter overrides, atomic file write temp rename". It returned 0 symbols because the repo was greenfield, with docs only. Every new symbol (`splitmix64`, `hash`, `unit_f32`, `hex`, `write_atomic`, `WorldParams`, `Overrides`, `ParamError`, `resolve_section`, `ContinentSpec`, `continent_spec`, `continent_cell_for_block`, `Request`, `Run`, `EngineError`, `continent_dir`, `generate`, `parse_k`, `build_overrides`) was written fresh, with nothing to reuse.
- After implementation, the search for "hex encode, parse coordinate pair, validate ranges, engine error, generate runner" returned only the symbols created in this plan. No competing implementations exist.
- I did not read or copy any code from `~/repos/mine/rustApps/worldgen-reference`. splitmix64 follows Vigna's public-domain constants.

## Interfaces for Plan 01-02 (as built)

- These match the plan's listed interfaces: `SCHEMA_VERSION`, `ENGINE_VERSION`, `hex`, `pub(crate) write_atomic`, `hash::{splitmix64, hash, unit_f32}`, `params::{WorldParams, Overrides{section, from_json_bytes, set, check_sections}, ParamError{field, message}, resolve_section}`, `continent::{ContinentSpec, continent_spec, continent_cell_for_block, BLOCKS_PER_CELL}`, `ContinentSpec::to_json`, `pipeline::{Request, Run, EngineError{Param, Io}, continent_dir, generate}`.
- `generate` calls `overrides.check_sections(&["world"])`. Plan 01-02 extends that list with the PIPELINE stage names.
- `resolve_section` checks override fields one at a time against `T::default()`. Unknown fields fail with `{section}.{field}` / "unknown field", and ill-typed fields fail with `{section}.{field}` and the serde message.
- `ContinentSpec::to_json` key order is alphabetical (serde_json BTreeMap, no `preserve_order`). `shape_seed` is 16 lowercase hex characters.

## Decisions Made
- Default world parameters are metres_per_block 20.0, sea_level_m 0.0, size_min 4096, size_max 16384, spacing 20480, jitter_frac 0.8 and experimental_small_sizes false.
- `--out` defaults to `tethys-cache`, which `.gitignore` already lists.
- Jitter uses its own private `SALT_JITTER` rather than reusing `SALT_SIZE` indices, which keeps the salts readable.
- The JSON uses pretty formatting with a trailing newline. The `"seed": *"42"` grep still matches.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] Upper bound on spacing_blocks**
- **Found during:** Task 2
- **Issue:** The plan only set a lower bound on spacing. A huge `--set world.spacing_blocks` could overflow `i64::from(cx) * spacing`, which panics in debug and wraps in release (T-01-03 DoS).
- **Fix:** `validate` requires `spacing_blocks` to be in `size_max + 512 ..= 2^20`. A test checks that `i64::MAX / 2` is rejected naming `world.spacing_blocks`.
- **Files modified:** tethys-engine/src/params.rs
- **Committed in:** 2994773 (test), 9bfba5e (impl)

**2. [Rule 2 - Missing critical] Reject size_min_blocks > size_max_blocks**
- **Found during:** Task 2
- **Issue:** Inverted bounds make `steps` negative, so the placement size would fall outside the configured range.
- **Fix:** This case is now a validation error naming `world.size_min_blocks`, covered by a unit test.
- **Files modified:** tethys-engine/src/params.rs
- **Committed in:** 2994773, 9bfba5e

**3. [Minor] Private SALT_JITTER constant**
- The plan listed the salts SIZE, SHAPE and CLIMATE. The constant is private, so no plan-01-02 interface changes.

**Total deviations:** 2 auto-fixed (Rule 2) and 1 minor naming addition.
**Impact on plan:** Both fixes harden input validation (T-01-03). There is no scope creep and no interface change.

## Issues Encountered
- The rustup proxy was broken, as the plan predicted. I repaired it with the planned `ln -sfn` and changed nothing else in the home directory.

## Assumption Flag (carried from plan)
- ENG-03 is read as "no block heights in stages". Horizontal block units appear only in placement (origin, size, BLOCKS_PER_CELL), following RESEARCH Pitfall 9. The developer should say if that reading is wrong.

## User Setup Required
None. The toolchain install and link repair were done here.

## Next Phase Readiness
- Plan 01-02 is ready to build on this. It can add the map-file format, the Stage trait and PIPELINE, extend `check_sections`, and reuse `write_atomic`, `hex` and `continent_dir`.

## Self-Check: PASSED
- All 14 key files exist on disk. Commits 0a36d04, 2994773 and 9bfba5e are ancestors of HEAD.
- The acceptance criteria for Tasks 1 and 2 were re-run and passed. Plan-level verification passed: workspace clippy is clean, `cargo test --workspace` passes, and a seed 7 k 1,1 rerun gives one unchanged file.

---
*Phase: 01-deterministic-engine-and-first-look*
*Completed: 2026-11-18*
