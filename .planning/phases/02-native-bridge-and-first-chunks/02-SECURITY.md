---
phase: "02"
slug: "native-bridge-and-first-chunks"
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
created: "2026-11-22"
---

# Phase 02 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.

---

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| Java ↔ Rust (JNI) | Six `tethys-jni` exports called from `TethysNative` | engine handles, int/double arrays, override JSON strings; a panic must not abort the JVM |
| Jar resource → filesystem | `NativeLibrary` extracts the LZ4 zip native archive to a content-addressed dir and `System.load`s it | native code bytes (executes in-process) |
| level.dat / overrides → engine | Chunk generator codec and override JSON reach native validation | world settings (scale, params) |
| Map-file cache on disk | `ContinentColumns::load` reads `.tmap` files from the world save | continent arrays |
| CI and build supply chain | GitHub Actions, rustup, Gradle wrapper, Docker natives image (zig, cargo-zigbuild, cargo-xwin, MS CRT/SDK) | build tools and shipped native binaries |
| Physical client | A joining client must never load the native (server-only) | none (must not cross) |

---

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation | Status |
|-----------|----------|-----------|----------|-------------|------------|--------|
| T-02-01 | DoS | `column_at`, `covering_continent` | low | mitigate | scale range check `column.rs:60`; u/v and y clamps `column.rs:267-280`; test `tests/column.rs:206` | closed |
| T-02-02 | Tampering | `ContinentColumns::load` cache reads | low | mitigate | `mapfile::read` validation (magic, schema, MAX_DIM, checked_mul) `mapfile.rs:241-313`; errors propagate (residual R1 below) | closed |
| T-02-03 | DoS | every `tethys-jni` export | high | mitigate | all exports via `with_env(...).resolve::<ThrowTyped>()` `lib.rs`; panic → `TethysPanicException`; no `panic = "abort"`; guard `build-natives.sh:22-25` | closed |
| T-02-04 | Tampering | `NativeLibrary.extract` | medium | mitigate | name regex + exact entry match `NativeLibrary.java:95-104`; zip-slip test `NativeLibraryTest.java:47-66` | closed |
| T-02-05 | EoP | extracted native swapped before load | medium | mitigate | hash-keyed dir, temp file + `ATOMIC_MOVE` `NativeLibrary.java:98-129` (same-size swap residual accepted) | closed |
| T-02-06 | DoS | LZ4 decoding (CVE-2025-12183) | low | mitigate | only input is the bundled resource `NativeLibrary.java:58,102`; lz4-java test scope only | closed |
| T-02-07 | Tampering | actions in `ci.yml` | high | mitigate | all 10 `uses:` are `actions/*` pinned by SHA (verified against tags); rustup over pinned TLS | closed |
| T-02-08 | Repudiation | ENG-08 compare job | medium | mitigate | manifest existence + `EXPECTED_FILES` count before diff `ci.yml:85-108`, `eng08-fixed-set.sh:51-55` | closed |
| T-02-09 | Info disclosure | workflow token | low | mitigate | top-level `permissions: contents: read`; no secrets used | closed |
| T-02-10 | Tampering | engine handle at every export | high | mitigate | `BTreeMap<i64, Arc<Engine>>` registry, `UnknownHandle` errors `engine.rs:240-272`; no unsafe/raw pointers; test `engine.rs:396-412` | closed |
| T-02-11 | DoS | overrides JSON at `create` | medium | mitigate | parse, section check, `world.validate()`, `settings.validate()`, `pin_text` `engine.rs:67-80`; `check_spec` before writes `pipeline.rs:231-236` | closed |
| T-02-12 | Tampering | arrays/strings at boundary | medium | mitigate | `check_array` / `string_argument` `lib.rs:27-52`, bounds-checked writes; tests `TethysWorldTest.java:148,168` | closed |
| T-02-13 | Tampering | world re-simulated under new keys | medium | mitigate | byte-equal world pin check → `BridgeError::WorldPin` `engine.rs:211-236`; test `engine.rs:379-392` | closed |
| T-02-14 | DoS | concurrent first-touch of a continent | medium | mitigate | per-continent slot mutex, poison → error, errors not cached `engine.rs:38,113-125`; test `engine.rs:314-330` | closed |
| T-02-15 | DoS | native load on a physical client | medium | mitigate | sole `ensureLoaded` caller is lazy `TethysWorld.handle()`, constructed only in `onServerAboutToStart`; probe log shows exactly 1 server-thread load | closed |
| T-02-16 | Tampering | overrides JSON from level.dat | medium | mitigate | `Codec.doubleRange(1.0, 100.0)` `TethysChunkGenerator.java:47` + native validation | closed |
| T-02-17 | DoS | cold simulation on server thread at spawn | low | accept | see AR-01 | closed |
| T-02-18 | Tampering | cache path | low | accept | see AR-02 | closed |
| T-02-19 | Tampering | `Dockerfile.natives` inputs | high | mitigate | base image digest, zig sha256 check, `--locked` exact tool versions, pinned `XWIN_*` versions, six `--locked` builds | closed |
| T-02-20 | Tampering | macOS arm64 dylib signature | medium | mitigate | copied unmodified `build-natives.sh:43-50`; CI `codesign --verify` on macos-15 `ci.yml:171-173` | closed |
| T-02-21 | Repudiation | unsigned natives in jar | low | accept | see AR-03 | closed |
| T-02-22 | Info disclosure | push to remote | low | mitigate | `contents: read`; push gated by user decision (`main`, 02-07) | closed |
| T-02-23 | Tampering | spike jars in dev runs | medium | mitigate | opt-in `tethys.bioPack`, fixed jar names, copied only to `run/probe/mods` (gitignored); hashes recorded; no terrablender dependency | closed |
| T-02-24 | Repudiation | BIO-01 record | low | mitigate | DEC-P2-03 cites runs A/B/C, exact log line and jar hashes; probe outputs exist | closed |
| T-02-25 | Tampering | archive extraction on production path | medium | mitigate | as T-02-04/05/06; production-path probe loaded from `.tethys/natives/bd9d8776872ec5de/` with `verdict=PASS`; CI jni legs extract on fresh runners | closed |
| T-02-26 | DoS | native load on a joining client | medium | mitigate | structurally prevented (same chain as T-02-15; only `NativeLibrary.java:52` reaches `System.load`). **In-game confirmation pending:** human check 3 (server 1 / client 0 load counts) not run — deferred by the user until terrain quality is fixed | closed (code level; in-game check pending) |
| T-02-SC (×9) | Tampering | per-plan dependency/supply chain | high | mitigate | Cargo.lock committed + `--locked`; jni 0.22.4 from crates.io; Gradle wrapper sha256 matches services.gradle.org; test-scope-only lz4-java 1.8.0, slf4j-api 2.0.9, gson 2.10.1 at Minecraft's versions; no spike jars in dependencies | closed |

*Status: open · closed · open — below high threshold (non-blocking)*
*Severity: critical > high > medium > low — only open threats at or above workflow.security_block_on count toward threats_open*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party)*

### Non-blocking observations (not counted)

- **W1:** `tethys.native.path` (`NativeLibrary.java:40-44`) loads an arbitrary path and bypasses extraction; a documented dev/test override, trust equals JVM-argument control.
- **W2:** `prepareProbeRun` writes `online-mode=false` and `eula=true` for the throwaway probe server; `TethysProbe` writes to `-Dtethys.probe.out`. Dev-only.
- **R1 (residual of T-02-02):** `ContinentColumns::load` (`column.rs:190-199`) does not check `heights.len() == width*height`; a self-consistent map file with different dimensions at a content-addressed name would panic in `bilinear`, caught by `catch_unwind` as `TethysPanicException` (no JVM abort). Needs write access to the world save.
- **T-02-19 scope note:** apt packages (`lz4 zip file`) and `rustup target add` inside the digest-pinned base image are unpinned.

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-01 | T-02-17 | One-off 1.6–4.1 s cold continent simulation on the server thread at world creation; PERF is record-only this phase (D-11) | 02-06 plan threat model | 2026-11-22 |
| AR-02 | T-02-18 | Cache directory derives from the server's own world path plus seed and integer k, not player input | 02-06 plan threat model | 2026-11-22 |
| AR-03 | T-02-21 | Natives are unsigned beyond the linker ad-hoc signature; SHA256SUMS printed in the CI log and uploaded as an artifact | 02-07 plan threat model | 2026-11-22 |
| AR-04 | T-02-05 (residual) | Same-size swap of the extracted native by a local user who can already replace mod jars | 02-02 plan threat model | 2026-11-22 |

*Accepted risks do not resurface in future audit runs.*

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-11-22 | 35 (26 numbered + 9 T-02-SC) | 35 | 0 | gsd-security-auditor (ASVS L1, block_on high) |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-11-22 (T-02-26 in-game confirmation pending with human check 3)
