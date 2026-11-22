---
phase: 02-native-bridge-and-first-chunks
plan: 03
subsystem: determinism-ci
tags: [rust, clap, blake3, github-actions, determinism, eng-08]
requires:
  - phase: 01-simulation-engine
    provides: determinism::hash_tree, hex, the generate pipeline through erosion_preview
provides:
  - "tethys manifest --dir DIR: sorted `<blake3>  <path>` lines, fails on empty or missing dirs"
  - ".github/scripts/eng08-fixed-set.sh: fixed ENG-08 set (9 generates, EXPECTED_FILES=54) shared by CI and local runs"
  - ".github/workflows/ci.yml: `hashes` matrix on six native runners plus `compare` job"
  - "Local macOS arm64 vs Linux arm64 manifest comparison: byte-identical"
affects: [02-07 first CI run and push, 02-07 Dockerfile image digest]
actuals:
  tokens: 3200
  tasks: 2
  commits: 2
plan_head_before: 21e70b9
plan_head_after: 742882f8a791331412200e559ad0edb652745b55
tech-stack:
  added: []
  patterns:
    - "Manifest reuses determinism::hash_tree (no second walker); line format mirrors sha256sum"
    - "Compare job checks existence and exact line count of every manifest before the exact diff"
key-files:
  created:
    - tethys-cli/tests/manifest.rs
    - .github/scripts/eng08-fixed-set.sh
    - .github/workflows/ci.yml
  modified:
    - tethys-cli/src/main.rs
key-decisions:
  - "EXPECTED_FILES=54: nine generates, each one continent JSON plus five stage .tmap files (tectonics, crust, uplift, relief, erosion_preview), confirmed by listing the tree"
  - "Pinned image digest sha256:93ce27a8...983971e is the multi-arch index digest of rust:1.98.1-bookworm (the name pull resolves to it and its manifest has a linux/arm64 entry); plan 07's Dockerfile can use it"
  - "Actions pinned to latest releases: checkout v7.0.1 (3d3c42e5), upload-artifact v7.0.2 (cf430e03), download-artifact v8.0.2 (9000827c)"
requirements-completed: [ENG-08]
status: complete
---

# Phase 2 Plan 03: ENG-08 hash manifest and CI comparison Summary

`tethys manifest` reduces any generated tree to a sorted blake3 manifest, and the fixed set already hashes byte-identically on macOS arm64 and Linux arm64; the six-runner CI workflow that extends the check is written and parses but has not run.

## What was built

- `tethys manifest --dir DIR` (`Cmd::Manifest`, `ManifestArgs`, `run_manifest` in `tethys-cli/src/main.rs`): one `<64 hex>  <path>` line per file via `determinism::hash_tree` and `tethys_engine::hex`; `no files under DIR` on an empty tree, `cannot hash DIR` on a missing one.
- Three integration tests in `tethys-cli/tests/manifest.rs` (format, ascending order, equality with `hash_tree`; empty dir; missing dir). All pass.
- `.github/scripts/eng08-fixed-set.sh`: seeds 1-4 at 4096 and 8192 blocks on k 0,0 plus seed 1 at k -1,2 at 4096, full pipeline, then the manifest and a line-count check against `EXPECTED_FILES=54`. Stage timings are shown only if a generate fails.
- `.github/workflows/ci.yml`: `hashes` on `ubuntu-24.04`, `ubuntu-24.04-arm`, `windows-2025`, `windows-11-arm`, `macos-15-intel`, `macos-15` (native, `--locked`, `-p tethys-cli` only, rustup bootstrap from static.rust-lang.org when absent) and `compare` (each of the six manifests must exist with 54 lines, then exact `diff` against the ubuntu-24.04 one). `permissions: contents: read`; triggers `workflow_dispatch` and push to `main` and `gsd/**`.

## Local cross-target evidence

- Host: macOS arm64, release build, fixed set 19 s wall time, 54 lines.
- Linux: arm64 inside `rust:1.98.1-bookworm@sha256:93ce27a88655056a51dbdd8f5f2d7ddc071c7b0070fb288a37b5a285fc83971e` (colima, `--locked` release build 28 s, whole run 50 s), 54 lines.
- `diff target/eng08/manifest-host.txt target/eng08/manifest-linux.txt` exit 0; both files have SHA-256 `f3979672422b9bce89797a1ba5bb1c19d3cec5b2643f9ddd13f54829d09425ff`. RESEARCH A11 (cross-target float equality) holds for these two platforms. The manifests are left under `target/eng08/` (git-ignored); the generated trees and the Linux build directory were removed.

## Verification

- `cargo test -p tethys-cli` passes (manifest 3, render 9, serve 20; determinism and report grid tests are release-only and stay ignored in debug).
- `cargo clippy -p tethys-cli --all-targets -- -D warnings` and `cargo fmt --check` clean.
- Workflow YAML parses; the matrix has exactly the six labels, `compare` needs `hashes`, four SHA-pinned official action uses, no `tethys-viewer` build.
- Not run: the workflow itself (first run is plan 07 after the user authorises the push), so the Windows legs, `ubuntu-24.04-arm`, `macos-15-intel` and the rustup bootstrap on `windows-11-arm` are untested.

## Deviations from Plan

None - plan executed exactly as written. Minor procedural notes:
- `docker buildx` is not installed in this environment, so the index digest was confirmed with `docker manifest inspect` and a pull by digest instead of `imagetools inspect`; the digest in the plan was correct.
- The docker daemon was down; `colima start` (named in the precondition) fixed it.
- The per-plan commit ledger file was not created at the first commit; `plan_head_before` is the HEAD at plan start (21e70b9) and `commits: 2` is measured from it.

## Known Stubs

None.

## Threat Flags

None. The workflow adds the surface already covered by T-02-07 to T-02-09 (SHA-pinned official actions, `contents: read`, exact manifest count before diff).

## Self-Check: PASSED

- FOUND: tethys-cli/tests/manifest.rs, .github/scripts/eng08-fixed-set.sh, .github/workflows/ci.yml
- FOUND commits: 20a2d84, 742882f
