---
phase: 02-native-bridge-and-first-chunks
plan: 07
subsystem: native-packaging-and-ci
tags: [docker, cargo-zigbuild, cargo-xwin, lz4, github-actions, jni, packaging]
requires:
  - phase: 02-native-bridge-and-first-chunks
    provides: tethys-jni cdylib, NativeLibrary archive extraction, TethysNativeTest/TethysWorldTest, hashes/compare CI jobs (plans 02-06)
provides:
  - Pinned Docker toolchain (Dockerfile.natives, build-natives.sh) that cross-builds six tethys-jni natives and packs one LZ4-frame zip
  - natives/tethys/tethys_natives.zip.l4z inside the mod jar
  - CI jobs natives and jni (six legs) alongside hashes and compare; first green CI run on all 14 jobs
  - DEC-P2-02 in PROJECT.md
affects: [02-08, 02-09]
actuals:
  tokens: 14000
  tasks: 3
  commits: 3
plan_head_before: aeed15b4b404c8e0bba56e8308d57128f3f1a5ab
plan_head_after: bae3b6826db6f0a596abfcca3a391a949523531f
tech-stack:
  added: ["rust:1.98.1-bookworm (digest-pinned) build image", "zig 0.16.0", "cargo-zigbuild 0.24.1", "cargo-xwin 0.23.1", "actions/setup-java v6.3.0 (microsoft JDK 21)"]
  patterns:
    - "One Docker image builds all six natives; no Apple SDK, no per-platform runner for building"
    - "CI executes the archive-extracted native on its own platform (jni x6) instead of trusting the build"
key-files:
  created:
    - tethys-mod/docker/Dockerfile.natives
    - tethys-mod/docker/build-natives.sh
  modified:
    - .github/workflows/ci.yml
    - .planning/PROJECT.md
key-decisions:
  - "DEC-P2-02: natives toolchain pins recorded; D-04 fallback (macOS runner build) unused, zig 0.16.0 linked both macOS targets inside the Docker image"
  - "User authorised pushing main to origin (checkpoint:decision answer 'main'); CI ran on main"
status: complete
requirements-completed: [PKG-01, ENG-08, PKG-02]
---

# Phase 2 Plan 07: Six-target natives, LZ4 archive and CI Summary

One pinned Docker image now cross-builds the `tethys-jni` native for all six targets (linux, macOS, windows x x86_64/aarch64) and packs them into a single LZ4-frame zip that ships inside the mod jar; the first CI run on main is fully green (14 of 14 jobs), including the ENG-08 stage-hash comparison and the six-platform native self-tests.

CI run: https://github.com/MuiGoku123432/Tethys/actions/runs/45081250772 (conclusion: success, commit bae3b68).

## Accomplishments

- Task 1 (f7a852a, tracer, previous executor): `Dockerfile.natives` (base `rust:1.98.1-bookworm@sha256:93ce27a88655056a51dbdd8f5f2d7ddc071c7b0070fb288a37b5a285fc83971e`, zig 0.16.0 sha256-checked, cargo-zigbuild 0.24.1, cargo-xwin 0.23.1 `--locked`, xwin CRT 14.44.17.14 / SDK 10.0.26100 cached in a layer) and `build-natives.sh` (six `--release --locked` builds, `file`/format checks, zip + LZ4 frame, SHA256SUMS). Verified on the macOS arm64 host: `file` confirms ELF/Mach-O/PE32+ per target, linux libs need at most GLIBC_2.17, macOS minos 13.0, arm64 dylib links only libSystem.B.dylib and is `codesign --verify` valid; `gradlew test -Ptethys.nativeFromArchive=true` passes 23 tests; jar lists the archive once (4,178,119 bytes).
- Task 2 (checkpoint:decision): user chose `main`; the push of main (and follow-up CI fixes to origin main) was authorised.
- Task 3 (c989099, bae3b68): added jobs `natives` (ubuntu-24.04, `docker build --platform linux/amd64`, uploads archive + SHA256SUMS + stage/) and `jni` (`needs: natives`, six runner labels, Microsoft JDK 21, `gradlew -p tethys-mod test -Ptethys.nativeFromArchive=true`, `codesign --verify` of the extracted dylib on macos-15, test reports uploaded on failure); recorded DEC-P2-02.

## CI run result (run 45081250772)

| Job | Result |
| --- | --- |
| hashes x6 (ubuntu-24.04, ubuntu-24.04-arm, windows-2025, windows-11-arm, macos-15-intel, macos-15) | success |
| compare manifests | success (all six manifests identical, ENG-08) |
| natives (docker, linux/amd64) | success |
| jni x6 (same six labels) | success |

14 of 14 jobs succeeded on the first run that parsed. The macos-15 leg's `codesign --verify` printed "valid on disk" for the archive-extracted `tethys_aarch64_macos.dylib` (archive sha 088c5764b97b0ce5...).

## Task Commits

1. Task 1: f7a852a `feat(02-07): add pinned Docker six-target natives build and LZ4 zip archive`
2. Task 2: checkpoint decision, no commit
3. Task 3: c989099 `ci(02-07): add natives and six-leg jni jobs, record DEC-P2-02`
4. Task 3 fix: bae3b68 `fix(02-07): job-level env cannot read the runner context, use matrix.os`

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] hashes job env used the `runner` context, which is invalid at job level**
- **Found during:** Task 3 first push (run 45081200241, "workflow file issue", 0 jobs, 0 s)
- **Issue:** `TETHYS_BIN: ${{ runner.os == 'Windows' && ... }}` in `jobs.hashes.env` (written in plan 02-03, never run before) is not an allowed context there; GitHub rejected the whole workflow.
- **Fix:** `startsWith(matrix.os, 'windows')`; same value on every leg.
- **Files modified:** .github/workflows/ci.yml
- **Commit:** bae3b68 (pushed to origin main under the user's authorisation for fixes of this CI run)

**Task 1 deviations (previous executor):** [Rule 3] legacy Docker builder lacks TARGETARCH, falls back to `dpkg --print-architecture`; [Rule 1] loosened the Mach-O `file` regex in build-natives.sh and removed a `| tail || true` that masked an xwin cache failure; the verification codesign glob also matched an older extraction dir (both valid).

## Notes and observations

- D-04 fallback: unused. No `natives-macos` job; PKG-01 wording is met as written.
- Reproducibility (RESEARCH A13): the six libraries were byte-identical across two runs on the arm64 Docker host, but the CI amd64 build produced different library bytes than the local arm64 build (CI e.g. aarch64_macos.dylib 27313b9c... vs local d1a031d2...; archives 088c5764... vs bd9d8776...). The archive also embeds zip mtimes. Functionally this does not matter: the CI-built libraries are the ones the six `jni` legs load and self-test, and the stage hashes (ENG-08) are about generation output, not library bytes. If bit-for-bit library reproducibility across Docker host architectures becomes a requirement, it needs its own investigation.
- Not exercised here: a dedicated-server client join not loading the native (assumption deferred to plan 09 end-of-phase check).
- The macos-15 arm64 runner showed a capacity-queue annotation; it did not affect the result.

## Known Stubs

None.

## Threat Flags

None. The Dockerfile mitigations in the plan's threat model (digest-pinned base, sha256-checked zig, `--locked` installs and builds, pinned xwin versions) are in place; SHA256SUMS is printed in the CI log and uploaded in the `natives` artifact (T-02-21).

## Self-Check: PASSED

Files found: tethys-mod/docker/Dockerfile.natives, tethys-mod/docker/build-natives.sh, .github/workflows/ci.yml, DEC-P2-02 in .planning/PROJECT.md. Commits f7a852a, c989099, bae3b68 are ancestors of HEAD and on origin/main. CI run 45081250772: success.
