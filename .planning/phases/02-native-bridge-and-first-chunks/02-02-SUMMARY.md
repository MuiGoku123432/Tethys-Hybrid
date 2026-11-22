---
phase: 02-native-bridge-and-first-chunks
plan: 02
subsystem: mod-packaging
tags: [java, gradle, moddevgradle, neoforge, jni, lz4, junit]
requires:
  - phase: 01-simulation-engine
    provides: none (this plan builds no Rust)
provides:
  - tethys-mod/ single-module ModDevGradle project (NeoForge 21.1.267, Java 21) on a checksum-pinned Gradle 9.2.1 wrapper
  - dev.tethys.nativebridge.NativeLibrary (extract, entryName, ensureLoaded)
  - processResources wiring for natives/tethys/tethys_natives.zip.l4z (property tethys.nativeArchiveDir)
affects: [02-04 tethys-jni native load, 02-05, 02-06 mod entrypoint, 02-07 CI archive]
actuals:
  tokens: 6000
  tasks: 3
  commits: 2
plan_head_before: 7c8f987a1dc1246508cbe8c3b984cc5285a495a7
plan_head_after: 362dbe976e1e182114173a939a17d080639d6c64
tech-stack:
  added: [JUnit Jupiter 5.11.4 (test only), lz4-java 1.8.0 (test only; Minecraft supplies it at runtime)]
  patterns:
    - "Content-addressed native extraction: <gameDir>/.tethys/natives/<sha256 first 16 hex>/, temp file plus atomic move, reuse by length"
    - "Entry chosen by exact name equality with a regex-checked, locally computed name; no path from an archive entry"
key-files:
  created:
    - tethys-mod/settings.gradle
    - tethys-mod/build.gradle
    - tethys-mod/gradle.properties
    - tethys-mod/gradlew
    - tethys-mod/gradlew.bat
    - tethys-mod/gradle/wrapper/gradle-wrapper.properties
    - tethys-mod/gradle/wrapper/gradle-wrapper.jar
    - tethys-mod/src/main/java/dev/tethys/nativebridge/NativeLibrary.java
    - tethys-mod/src/test/java/dev/tethys/nativebridge/NativeLibraryTest.java
  modified:
    - .gitignore
key-decisions:
  - "Java test framework: JUnit Jupiter 5.11.4 via org.junit:junit-bom (testImplementation junit-jupiter, testRuntimeOnly junit-platform-launcher), test-only; user answered \"junit\" at the Task 1 checkpoint"
  - "lz4-java 1.8.0 is declared testImplementation only, at the exact version Minecraft ships, because plain test classpaths do not receive the game libraries"
  - "Logger is obtained inside the methods that log, not in a static field, so entryName and extract stay usable from plain unit tests without slf4j on the test classpath"
requirements-completed: [PKG-01]
status: complete
---

# Phase 2 Plan 02: Java mod project and native loader Summary

`tethys-mod/` now builds and tests through its pinned Gradle 9.2.1 wrapper, and `NativeLibrary` extracts exactly the requested native from an LZ4 zip into a content-addressed directory, ignoring path-traversal entries.

## Decisions

- **Decided (Task 1, checkpoint:decision):** JUnit Jupiter 5.11.4 through `org.junit:junit-bom`, `testImplementation junit-jupiter`, `testRuntimeOnly junit-platform-launcher`. Test-only; nothing ships in the mod jar. The "plain-main" alternative was rejected.
- **Decided:** `lz4-java:1.8.0` is added as `testImplementation` only (see deviation 1).

## Accomplishments

- Gradle wrapper generated from the local 9.2.1 distribution with `distributionSha256Sum=72f44c9f...5bc3f` (sha from services.gradle.org).
- `NativeLibrary.extract`: regex-checked entry name, hash directory from SHA-256 of the archive, skip every non-matching entry, temp file in the same directory then `ATOMIC_MOVE`, race-lost move accepted when the existing file has the expected length, `IOException` naming a missing entry.
- `NativeLibrary.entryName`: Sable mapping (mac/darwin, win, else linux; aarch64/arm vs x86_64).
- `NativeLibrary.ensureLoaded(Path gameDir)`: synchronized, no-op after success, `tethys.native.path` override or jar-resource extraction, then `System.load` and one INFO log. Not called from any class initialiser.
- `processResources` copies `tethys_natives.zip.l4z` from `tethys.nativeArchiveDir` (default `../target/natives`) into `natives/tethys/`; verified with a dummy archive that was removed afterwards.
- Four JUnit tests pass (`failures="0"`): `extractWritesOnlyTheRequestedEntry` (with a `../evil.so` entry), `entryNameFollowsSable`, `secondExtractReusesTheFile` (mtime unchanged), `missingEntryIsAnIOException`.

## Task Commits

1. Task 1: decision only, no commit
2. Task 2 (tracer): `b9c779a` - project, wrapper, `extract`, first test
3. Task 3: `362dbe9` - `entryName`, `ensureLoaded`, resource wiring, three more tests

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Test classpath lacked lz4-java**
- **Found during:** Task 2
- **Issue:** `compileTestJava` failed with `package net.jpountz.lz4 does not exist`. ModDevGradle puts the game libraries on the main classpath only. Enabling `neoForge.unitTest` adds them but starts the full FML mod loader, which failed with a `ModLoadingException` (no mod metadata yet) and contradicts the plan's "plain tests need no game harness".
- **Fix:** removed the `unitTest` attempt and declared `testImplementation 'org.lz4:lz4-java:1.8.0'` (the version Minecraft 1.21.1 ships, confirmed `strictly 1.8.0` on the main classpath). Test-only; not shipped.
- **Files modified:** `tethys-mod/build.gradle`
- **Commit:** b9c779a

**2. [Rule 1 - Simplification] Dropped a redundant `AtomicMoveNotSupportedException` catch-and-rethrow** in `moveInto` before commit; the generic `IOException` branch already handles both cases.

## Auth gates

None.

## Known Stubs

None. `ensureLoaded` reading a resource that does not exist yet until plan 07 produces the archive is by design: it throws `IllegalStateException("mod jar carries no Tethys native archive")`, and plan 04 exercises both load branches.

## Threat Flags

None beyond the plan's register (T-02-04, T-02-05, T-02-06, T-02-SC). T-02-04 is covered by the `../evil.so` test.

## Verification

- `./tethys-mod/gradlew -p tethys-mod test` exits 0 (4 tests, 0 failures).
- `processResources -Ptethys.nativeArchiveDir=../target/natives-dummy` put the file at `build/resources/main/natives/tethys/`.
- `git status` lists nothing under `tethys-mod/build`, `.gradle` or `run`.
- Not run: loading a real native (plan 04); the six-target archive (plan 07).

## Self-Check: PASSED

All nine created files and both commits (`b9c779a`, `362dbe9`) exist.
