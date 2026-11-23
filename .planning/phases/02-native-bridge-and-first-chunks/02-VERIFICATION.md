---
phase: 02-native-bridge-and-first-chunks
verified: 2026-11-22T22:30:00Z
status: gaps_found
score: 2/5 must-haves verified
covered_files:
  - ".github/workflows/ci.yml"
  - ".planning/PROJECT.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-01-PLAN.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-01-SUMMARY.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-02-PLAN.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-02-SUMMARY.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-03-PLAN.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-03-SUMMARY.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-04-PLAN.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-04-SUMMARY.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-05-PLAN.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-05-SUMMARY.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-06-PLAN.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-06-SUMMARY.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-07-PLAN.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-07-SUMMARY.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-08-PLAN.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-08-SUMMARY.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-09-PLAN.md"
  - ".planning/phases/02-native-bridge-and-first-chunks/02-09-SUMMARY.md"
  - "tethys-engine/src/column.rs"
  - "tethys-jni/src/engine.rs"
  - "tethys-jni/src/error.rs"
  - "tethys-jni/src/lib.rs"
  - "tethys-mod/docker/Dockerfile.natives"
  - "tethys-mod/docker/build-natives.sh"
  - "tethys-mod/src/main/java/dev/tethys/Tethys.java"
  - "tethys-mod/src/main/java/dev/tethys/TethysChunkGenerator.java"
  - "tethys-mod/src/main/java/dev/tethys/nativebridge/NativeLibrary.java"
  - "tethys-mod/src/main/java/dev/tethys/nativebridge/TethysWorld.java"
  - "tethys-mod/src/main/java/dev/tethys/spike/SpikeClimate.java"
covered_digest: "v4:sha256:fdff981b57def2bd6c920ce67bf1d90a1c4d6282dcbdbe8c29c360b8d884311f"
behavior_unverified: 1
overrides_applied: 0
gaps:
  - truth: "SC2: In a new world the player spawns on land and walks over terrain built from the Rust column function ... (terrain acceptable when walked in game)"
    status: failed
    reason: "Mechanically achieved (chunks come from the Rust column function via one batched fillChunk, build top y 1023, ocean at sea level and outside every continent), but the human in-game review on seed 2444543505858278042 judged the result 'a resounding failure': terrain shape wrong, scale (50 m/block) wrong, old and young ranges indistinguishable (old blends into young). Recorded as DEC-P2-04."
    artifacts:
      - path: "tethys-engine/src/column.rs"
        issue: "Column rule (bilinear relief/height at block resolution, D-06..D-10) produces terrain the user rejects; shape and range distinction are relief/column-function quality, not a bridge defect"
      - path: ".planning/PROJECT.md"
        issue: "DEC-P12-04 (50 m/block) stays Assumed; judged wrong, no direction chosen"
    missing:
      - "Terrain-quality phase(s) (decimal, e.g. 2.1) inserted between Phase 2 and Phase 3: fix terrain shape, decide scale (keep 50 / switch 80 / other), make old vs young ranges distinguishable"
      - "ROADMAP.md does not yet list the inserted phase (orchestrator action; 02-09 deliberately did not edit ROADMAP phase lists)"
  - truth: "SC1 (client half) / PKG-01: a client joining a dedicated server needs no native library"
    status: partial
    reason: "Human check 3 (dedicated server + client join, expected native-load counts server 1 / client 0) was NOT RUN; user: 'lets skip 3 for now and come back to it after stuff is looking good'. Structure supports the claim (native loaded only from TethysWorld.ensureLoaded, created in ServerAboutToStartEvent; unbound generator throws) but it is unobserved in game. T-02-26 unchecked."
    artifacts:
      - path: "tethys-mod/src/main/java/dev/tethys/Tethys.java"
        issue: "Server-only load is by construction, not observed on a real client"
    missing:
      - "Run human check 3 after the terrain-quality phase(s): dedicated server plus joining client, count 'Tethys native loaded from' lines (server 1, client 0)"
deferred:
  - truth: "Surface and biomes judged poor in game"
    addressed_in: "Phase 4"
    evidence: "Phase 4 success criterion 5 / BIO-02: 'In game, biomes come from those parameters ... Regions Unexplored biomes appear in a TerraBlender pack'; user explicitly deferred biomes to the climate phase (02-09)"
behavior_unverified_items:
  - truth: "SC3: an injected Rust panic or engine error during chunk fill surfaces as a Java exception and does not crash the JVM"
    test: "Trigger a panic inside fillChunk (not only TethysNative.selfTest) in a running server and observe a TethysPanicException with the JVM alive"
    expected: "TethysPanicException is thrown from the fillChunk call path; server keeps running; no hs_err_pid file"
    why_human: "Automated tests inject the panic through the selfTest export, which shares the ThrowTyped/with_env boundary with fillChunk (verified by reading lib.rs), but no test injects a fault into fillChunk itself. Presence of the shared boundary does not prove the invariant on that export."
human_verification:
  - test: "Human check 3: dedicated server plus client join"
    expected: "'Tethys native loaded from' appears once in server log and zero times in client log"
    why_human: "Real client join; not run"
  - test: "Re-walk a Tethys world after terrain-quality phase(s)"
    expected: "Terrain shape plausible; scale accepted; old and young ranges visibly distinct"
    why_human: "Visual and subjective acceptance; this is what failed"
---

# Phase 2: Native Bridge and First Chunks Verification Report

**Phase Goal:** A NeoForge 1.21.1 world generates Tethys terrain: chunks are built from the Rust column function through a Sable-style packaged native, up to y 1024, and the TerraBlender biome-source route is proven or its fallback chosen.
**Verified:** 2026-11-22
**Status:** gaps_found
**Re-verification:** No, initial verification

## Summary

The mechanical goal is achieved: the packaged-native path, the single column function, JNI panic safety, the y 1024 dimension, the six-target CI with matching hashes and the BIO-01 decision all exist in the code and are wired. The human acceptance part of the goal (the player "walks over terrain" that is acceptable) FAILED in the 02-09 in-game review, and the client-join half of PKG-01 was never run. Neither is marked passed here. Both route to the terrain-quality phase(s) to be inserted before Phase 3.

## Goal Achievement

### Observable Truths (ROADMAP success criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | One jar built from pinned Docker toolchain carries six natives; matching native extracted and loaded at startup; client joining dedicated server needs no native | PARTIAL: build/extract VERIFIED; client half NOT RUN | `Dockerfile.natives` (digest-pinned base) and `build-natives.sh` build all six targets (lines 34-50) into one LZ4 zip; `NativeLibrary.extract/ensureLoaded` implemented (147 lines), unit-tested incl. zip-slip; CI run 45081250772 `natives` + six `jni` legs green (14/14, re-checked with gh); archive-mode probe `verdict=PASS`, one load (02-09). Client: only `TethysWorld` calls `ensureLoaded` (grep: single call site), created on server start; but check 3 not run, see gap 2 |
| 2 | New world: spawn on land, walk terrain built from Rust column function through one batched JNI call per chunk; high ranges well above 320 toward y 1024; ocean at sea level; chunks outside continents ocean | MECHANICALLY VERIFIED; HUMAN ACCEPTANCE FAILED | `TethysChunkGenerator` line 147/183: one `world().fillChunk(...)` per chunk; `engine.rs:140` `fill_chunk` calls `column_at` (same rule render uses via `profile.rs` `bilinear`); dimension type min_y -64, height 1088 (top y 1023); probe (reported in 02-06, not re-run by me) `max_surface_y=790`, ocean y63 water, spawn on grass, outside-domain ocean tested (`tests/column.rs`, 7 pass re-run). In-game review: "resounding failure", see gap 1 |
| 3 | Injected Rust panic or engine error during chunk fill surfaces as a Java exception, no JVM crash | PRESENT_BEHAVIOR_UNVERIFIED (for fillChunk path) | `TethysNativeTest.panicBecomesTethysPanicException` re-run and passes (TethysPanicException, JVM continues; panic backtrace on stderr). Panic is injected via `selfTest`, not `fillChunk`; all exports share `with_env().resolve::<ThrowTyped>()`; no `panic=abort` in Cargo.toml. Engine errors on fillChunk path covered by `TethysWorldTest` edge cases (bad handle, wrong-length arrays) |
| 4 | CI builds all six targets; blake3 hashes of every stage output match across them | VERIFIED | `ci.yml` `hashes` x6 native runners + `compare` (exact line count 54, exact diff); run 45081250772 success 14/14 (gh re-check, headSha bae3b68); local macOS vs Linux manifests identical |
| 5 | TerraBlender + Regions Unexplored: Tethys-fed MultiNoiseBiomeSource shown to bring RU biomes with no mapping or fail; outcome in PROJECT.md | VERIFIED | DEC-P2-03 present in PROJECT.md (pass; 18533 `regions_unexplored:` columns vs 0 control; mechanism Lithostitched injector; run C observation and untested BoP-style hook recorded honestly). Probe runs from 02-08 not re-run by me |

**Score:** 2/5 truths verified (SC4, SC5); 1 present but behavior-unverified (SC3); 2 gaps (SC1 client half unrun, SC2 failed human acceptance). SC1 and SC2 are mechanically achieved but not counted as verified because the in-game/client checks they depend on failed or were not run.

### Deferred Items

| # | Item | Addressed In | Evidence |
|---|------|--------------|----------|
| 1 | Surface/biomes poor in game | Phase 4 | BIO-02 / Phase 4 SC5; user deferred explicitly |

Terrain shape, scale and old-vs-young are NOT deferred to any phase in ROADMAP.md (no inserted phase exists yet); they stay gaps.

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `tethys-engine/src/column.rs` | Single column rule | VERIFIED | 333 lines; used by render (`profile.rs` imports `bilinear`) and by jni `engine.rs` |
| `tethys-jni/src/{lib,engine,error}.rs` | cdylib, handle registry, typed exceptions | VERIFIED | exports wired to `TethysNative`; no `unsafe` per summary, panic unwinding preserved |
| `tethys-mod/.../TethysChunkGenerator.java` | NoiseBasedChunkGenerator subclass using fillChunk | VERIFIED | 277 lines; fillFromNoise, getBaseColumn, columnAt wired |
| `tethys-mod/.../NativeLibrary.java` | Sable-style extract and load | VERIFIED | content-addressed extraction, tests pass |
| `tethys-mod/docker/*`, `.github/workflows/ci.yml` | Six-target build and CI | VERIFIED | CI green 14/14 |
| `data/tethys/dimension_type/tethys_overworld.json` | y -64..1023 | VERIFIED | height 1088, min_y -64 |
| `SpikeClimate.java` | BIO-01 spike stub, throwaway | VERIFIED (intentional stub) | isolated in `dev.tethys.spike`; review WR-04 notes it is on the shipped biome path |

### Key Link Verification

| From | To | Via | Status | Details |
|------|----|-----|--------|---------|
| TethysChunkGenerator | Rust column fn | TethysWorld.fillChunk -> JNI -> engine.fill_chunk -> column_at | WIRED | grep-confirmed at each hop |
| Tethys.java | native load | ServerAboutToStartEvent bind; lazy `ensureLoaded` | WIRED (server only by construction) | client behavior unobserved |
| ci.yml natives | jni x6 | `needs: natives`, archive-extracted native self-test | WIRED | run green |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Panic -> Java exception, JVM alive | `gradlew -p tethys-mod test --tests TethysNativeTest` | BUILD SUCCESSFUL | PASS |
| Column function rules | `cargo test --release -p tethys-engine --test column` | 7 passed | PASS |
| CI conclusion | `gh run view 45081250772` | success, 14/14 jobs | PASS |
| Probe server / in-game | not re-run (starts a server) | relies on 02-06/02-08/02-09 recorded evidence | SKIPPED |

Full workspace test results (286 cargo, gradle test) are as reported by the orchestrator; not re-run in full here.

### Probe Execution

SKIPPED: no `probe-*.sh` scripts; the Gradle `runProbeServer` is the phase's probe and starts a server (not run by the verifier).

### Requirements Coverage

| Requirement | Source Plan | Description | Status | Evidence |
|-------------|-------------|-------------|--------|----------|
| ENG-08 | 02-03, 02-07 | six-target blake3 hashes match | SATISFIED | CI compare job green |
| PKG-01 | 02-02, 02-04, 02-07 | packaged six natives, server-only load | PARTIAL | packaging and extraction satisfied; "joining clients do not [need it]" unproven (check 3 not run). REQUIREMENTS.md shows Complete; annotate or reopen client half |
| PKG-02 | 02-04, 02-05, 02-07 | panics become typed Java exceptions | SATISFIED (fillChunk path behavior-unverified, see SC3) | TethysNativeTest passes |
| COL-01 | 02-01, 02-05, 02-06 | one Rust column function | SATISFIED mechanically | single rule, shared by render and chunk fill; in-game quality failed (gap 1) |
| COL-02 | 02-05, 02-06 | batched JNI per chunk, residency recorded | SATISFIED | one fillChunk per chunk; DEC-P2-01 |
| COL-03 | 02-06 | build top ~y 1024, terrain rises | SATISFIED mechanically | dimension height 1088, max surface 790 on seed 1; metres-to-height mapping judged wrong by user (DEC-P12-04 open) |
| BIO-01 | 02-08 | spike outcome recorded | SATISFIED | DEC-P2-03 |

Orphaned requirements: none. REQUIREMENTS.md maps exactly ENG-08, PKG-01, PKG-02, COL-01, COL-02, COL-03, BIO-01 to Phase 2 and all appear in plan frontmatter.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (phase files) | - | TBD/FIXME/XXX grep over engine, jni, mod, docker, CI | none found | - |
| `SpikeClimate.java` / generator `createBiomes` | - | spike stub on shipped biome path (review WR-04) | Warning | advisory; replaced in Phase 4 |
| 02-REVIEW.md | - | 6 warnings, 6 info, all disposition `open` | Warning | advisory per orchestrator; 0 critical; 02-SECURITY threats_open 0 |

### Human Verification Required

1. **Dedicated server plus client join (check 3)**
   - Test: start dedicated server, join with a client, grep logs for "Tethys native loaded from".
   - Expected: server 1, client 0.
   - Why human: real client; not run.
2. **Re-walk after terrain-quality phase(s)**
   - Test: create a new Tethys world, walk to the young and old ranges.
   - Expected: plausible shape, accepted scale, distinguishable ranges.
   - Why human: subjective visual acceptance; this failed.
3. **fillChunk fault injection (optional hardening)**
   - Test: inject a fault into fillChunk and observe a typed exception, JVM alive.
   - Why human: no automated test injects into fillChunk itself.

### Gaps Summary

Two blockers and one behavior-unverified item.

1. **In-game terrain acceptance failed (BLOCKER).** The Rust-to-Java path is sound, but the user rejected the terrain (shape, 50 m/block scale, old vs young ranges blended). This is a relief/column-function quality problem. Route: insert terrain-quality phase(s) (e.g. 2.1) before Phase 3, decide DEC-P12-04 there. ROADMAP.md has not yet been edited to add it.
2. **Client-join half of PKG-01 unproven (BLOCKER for the strict criterion).** Check 3 not run; rerun after terrain looks good.
3. SC3 fillChunk-specific panic path is behavior-unverified (shared boundary only).

Biome quality is deferred to Phase 4 (BIO-02) by the user. REQUIREMENTS.md marks PKG-01, COL-01..03 Complete; these are mechanically true but should be annotated at phase close (client half and in-game quality open).

---

_Verified: 2026-11-22_
_Verifier: Claude (gsd-verifier)_
