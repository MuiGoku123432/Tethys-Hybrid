---
phase: 02-native-bridge-and-first-chunks
plan: 04
subsystem: jni-bridge
tags: [rust, jni, cdylib, java, gradle, junit, panic-safety]
requires:
  - phase: 02-native-bridge-and-first-chunks
    provides: NativeLibrary.ensureLoaded and the tethys.native.path override (plan 02)
provides:
  - tethys-jni cdylib (deps: tethys-engine, jni 0.22.4 only) with the ThrowTyped error policy
  - self_test export bound to dev.tethys.nativebridge.TethysNative.selfTest(int)
  - TethysPanicException and TethysEngineException
  - Gradle cargoBuildJni task and test wiring (dev override by default, extraction with -Ptethys.nativeFromArchive)
affects: [02-05 chunk-path exports reuse ThrowTyped, 02-07 CI archive]
actuals:
  tokens: 9000
  tasks: 2
  commits: 2
plan_head_before: 645306dabb5c42322a921f0ce9e129a8d423dbff
plan_head_after: 58569d9caa92823a83f0004ba78084314a7e4c0e
tech-stack:
  added: [jni 0.22.4 (Rust, ~25 transitive crates), slf4j-api 2.0.9 (Java, test only)]
  patterns:
    - "Every JNI export body runs in EnvUnowned::with_env(..).resolve::<ThrowTyped>() so decoding and engine calls sit inside the panic catch"
    - "Typed exception mapping: panic -> TethysPanicException (\"rust panic: <text>\"), any other error -> TethysEngineException (BridgeError Display)"
key-files:
  created:
    - tethys-jni/Cargo.toml
    - tethys-jni/src/lib.rs
    - tethys-jni/src/error.rs
    - tethys-mod/src/main/java/dev/tethys/nativebridge/TethysNative.java
    - tethys-mod/src/main/java/dev/tethys/nativebridge/TethysEngineException.java
    - tethys-mod/src/main/java/dev/tethys/nativebridge/TethysPanicException.java
    - tethys-mod/src/test/java/dev/tethys/nativebridge/TethysNativeTest.java
  modified:
    - Cargo.toml
    - Cargo.lock
    - tethys-mod/build.gradle
key-decisions:
  - "slf4j-api 2.0.9 is declared testImplementation only, at the version Minecraft 1.21.1 ships (confirmed strictly 2.0.9 on the main classpath), because NativeLibrary logs through it and plain test classpaths lack game libraries"
  - "The ErrorPolicy panic path has no log dependency: a payload whose destructor panics is leaked with mem::forget (jni's own approach) so tethys-jni keeps exactly two direct dependencies (D-01)"
requirements-completed: [PKG-02, PKG-01]
status: complete
---

# Phase 2 Plan 04: tethys-jni boundary and typed exceptions Summary

A release `tethys-jni` cdylib loads into a JDK 21 JVM through `NativeLibrary.ensureLoaded`, and an injected Rust panic or `EngineError` arrives as `TethysPanicException` or `TethysEngineException` while the JVM keeps running, both through the dev override and through extraction from a host-only LZ4 zip archive.

## Accomplishments

- `tethys-jni` workspace member, `crate-type = ["cdylib"]`, direct dependencies exactly `tethys-engine` and `jni = "0.22.4"` (`cargo tree -p tethys-jni -e normal --depth 1` confirms; no eframe/wgpu/axum/tokio anywhere in its tree).
- `error.rs`: `BridgeError { Jni, Engine, Argument }` with lowercase `Display`, `Error::source`, `From` impls; `ThrowTyped` implements `ErrorPolicy<T: Default, BridgeError>`. It returns the default without throwing when an exception is already pending, throws `TethysEngineException` for errors and `TethysPanicException` (`rust panic: <text>`) for panics, with `&'static str` / `String` / opaque payload handling.
- `lib.rs`: `self_test` exported as `Java_dev_tethys_nativebridge_TethysNative_selfTest` via `jni_mangle`; mode 0 returns 42, 1 panics, 2 returns `EngineError::Stage`, anything else is `BridgeError::Argument`. No `unwrap`/`expect`; no abort panic strategy anywhere (grep prints 0).
- Gradle: `cargoBuildJni` Exec task; `test` depends on it and sets `tethys.native.path` to the host library under `../target/release/` (chosen from `os.name`); `-Ptethys.nativeFromArchive` removes both so the loader extracts from the `processResources` archive.
- `TethysNativeTest` (5 tests: selfTestReturns42, panicBecomesTethysPanicException, engineErrorBecomesTethysEngineException, libraryStaysUsableAfterBothErrors, unknownModeIsAnEngineException) passes with `tests="5" failures="0"` in both modes. Archive mode produced exactly one `build/test-gamedir/.tethys/natives/<16 hex>/tethys_aarch64_macos.dylib`.
- Host archive staged with `zip -X -9` then `lz4 -9` under `target/natives-host/` (gitignored build output).

## Task Commits

1. Task 1 (tracer): `30ecfd0` - tethys-jni crate, error policy, self-test export, Java classes, Gradle wiring, JUnit test
2. Task 2: `58569d9` - archive-mode switch in `build.gradle`; host archive run and clippy

Tracer gate: the end-to-end slice (Rust export, release cdylib, loader override, typed exceptions in JUnit) was verified in Task 1 before the archive-mode task; archive mode then re-ran the same 5 tests green.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Test classpath lacked slf4j-api**
- **Found during:** Task 1 (first `TethysNativeTest` run)
- **Issue:** `NativeLibrary.ensureLoaded` logs via `org.slf4j.LoggerFactory`; the test failed in `@BeforeAll` with `ClassNotFoundException: org.slf4j.LoggerFactory` because ModDevGradle gives plain test classpaths no game libraries (same cause as the lz4-java deviation in 02-02).
- **Fix:** `testImplementation 'org.slf4j:slf4j-api:2.0.9'`, the exact version Minecraft 1.21.1 supplies (read from `dependencies --configuration compileClasspath`). Test-only; nothing ships. With no binding present slf4j runs as NOP, so the "loaded from" log line is silent in tests.
- **Files modified:** `tethys-mod/build.gradle`
- **Commit:** 30ecfd0

**2. [Rule 3 - Blocking] `log` crate unavailable for the payload-drop failure path**
- **Found during:** Task 1 (first `cargo build`)
- **Issue:** The planned fallback for a panicking payload destructor used `log::error!`, but `log` is not a direct dependency and D-01 limits `tethys-jni` to two.
- **Fix:** leak the secondary payload with `mem::forget`, as jni's own policy does, with no logging.
- **Files modified:** `tethys-jni/src/error.rs`
- **Commit:** 30ecfd0

**Total deviations:** 2 auto-fixed, both Rule 3. No scope change.

## Auth gates

None.

## Known Stubs

None. `self_test` is an intentional permanent diagnostic export off the chunk path (D-13); the engine-handle exports come in plan 05.

## Threat Flags

None beyond the plan's register. T-02-03 is covered by `TethysNativeTest` in both load modes; T-02-SC: `jni` 0.22.4 resolved into the committed `Cargo.lock`, and the only new Java dependency is test-only slf4j-api at Minecraft's own version.

## Verification

- `cargo build --release -p tethys-jni` and `./tethys-mod/gradlew -p tethys-mod test` (NativeLibraryTest 4 tests, TethysNativeTest 5 tests, 0 failures): pass.
- Archive mode: `test --tests dev.tethys.nativebridge.TethysNativeTest -Ptethys.nativeFromArchive=true -Ptethys.nativeArchiveDir=../target/natives-host`: pass, one extracted dylib.
- `cargo clippy -p tethys-jni --all-targets -- -D warnings`: clean. `cargo test --workspace --no-run`: builds.
- `grep -rn 'panic = "abort"' --include=Cargo.toml .` count 0; `grep -c '"tethys-jni"' Cargo.toml` is 1; `grep -c nativeFromArchive tethys-mod/build.gradle` is 3.
- The expected panic backtrace lines on stderr during tests are the default hook printing, as designed.
- Not run: six-target archive and non-macOS-arm64 loading (plan 07).

## Self-Check: PASSED

All ten created or modified files exist and commits `30ecfd0` and `58569d9` are on `main`.
