---
spike: 003
idea: sr-interface
name: sr-interface
type: standard
validates: "Given Streams Reflowing 2.17.5 (NeoForge 1.21.1) and a synthetic Y-junction terrain sampler, when SR's RiverEngine plans on that sampler through its public interfaces, then there is a concrete path for the Tethys viewer to show the same channels the game builds (an exported SR result or Tethys-supplied routes), DEC-P25-24"
verdict: PAUSED
related: []
tags: [streams-reflowing, rivers, third-party, licensing, DEC-P25-24, DEC-P25-28]
---

# Spike 003: Streams Reflowing interface (paused for a user decision)

**In one sentence:** the spike stopped six minutes in, before any SR code ran, because the jar carries
its author's explicit notice that he never grants permission to decompile, deobfuscate or read it, which
goes further than the "All Rights Reserved" label the sign-off was based on; whether to go on is the
user's call.

## What was done (2026-12-09, 02:11-02:17 UTC)

- Jar: `StreamsReflowing-1.21.1-neoforge-2.17.5.jar` from Modrinth version `9Phpmmh2`, downloaded into a
  new, empty, git-ignored `tethys-mod/run/sr-download/`. SHA-256
  `bac3ca024434359d70ce920cddb6b374616a49ff1134da0717110ad0152422c4`, equal to the pin; the SHA-1 equals
  Modrinth's. Its `neoforge.mods.toml`: mod id `streamsreflowing`, NeoForge `[21.1.173,)`, Minecraft
  `[1.21.1,1.21.2)`, All Rights Reserved.
- `tethys-mod/build.gradle`: a block guarded by `-Ptethys.srJar=<jar>`, copied from the `-Ptethys.dhJar`
  pattern: source set `srSpike` (this folder's `src/`), spike mod `tethys_sr_spike`, `srStandalone`
  (attempt A, a plain `main` outside Minecraft, heap 4 GB), `runSrProbeServer` with `prepareSrRun`
  (attempt B, a headless dev server in `run/sr` loading only the spike mod and SR; `prepareSrRun` fails
  unless the jar's SHA-256 equals the pin). Without the property the build is unchanged
  (`./gradlew compileJava` succeeds); with it the three tasks configure. None of them was run.
- The spike mod's `neoforge.mods.toml` is written; no Java harness was written.

## Why it stopped

The jar contains a notice from its author, as public string constants and a named `META-INF` notice
file. In plain terms it says: the code is proprietary; the author never grants permission to decompile,
deobfuscate or read the jars; authorised collaborators receive the source directly; developers who want
to collaborate should contact him (a Discord handle is given in the jar). The 2026-12-07 research and the
sign-off (DEC-P25-28) recorded "All Rights Reserved" and "public interfaces only", not this notice.

The plan's terms already rule out decompiling. But test 5 asks for a `javap -public` scan of SR's
packages (a listing of public class and method names, no code), and the harness would be written against
classes the author does not document as an API. The notice does not allow either. That is a
licensing and courtesy question about a third party's stated wishes, not a technical one, so it is the
user's decision, not the executor's.

What was looked at before the stop: the archive's file list, the `neoforge.mods.toml`, the manifest, and
the notice text. A public-signature listing had been written to scratch a minute before the notice was
seen; it was deleted without being used, and nothing from it is in git or in this report. No SR class
was loaded or run.

## Tests

| # | Test | Result | Evidence | Threshold |
|---|------|--------|----------|-----------|
| 1 | Construct and query `plan(x, z)` | not run (paused) | `evidence/run-log.txt` | proposed, untested |
| 2 | SR-owned network on the Y fixture | not run (paused) | none | proposed (8 blocks, 90 %, 1 block), untested |
| 3 | Determinism (three dumps) | not run (paused) | none | identical hashes, untested |
| 4 | Batch reads, re-entry, timing, heap | not run (paused) | none | no re-entry, no window over 1 s, untested |
| 5 | Route-input scan of public signatures | not run (paused; the scan is what the notice forbids) | `evidence/blockers.txt` | n/a |
| 6 | 6a plan against placed blocks (vanilla world) | not run (paused); 6b never in scope | none | 99 % within 1 block, untested |
| 7 | Export grids, JSON header, PNG | not run (paused) | none | holds every `ColumnPlan` field, untested |

## Ownership options (as far as the spike reached)

| Option | Classification | Evidence |
|--------|----------------|----------|
| Tethys routes to SR channels | needs upstream cooperation | No route input was seen in the 2026-12-07 public-signature research; testing for one now means scanning a jar whose author forbids reading it |
| Tethys terrain to SR network and channels | needs upstream cooperation | A public constructor taking a terrain sampler exists (2026-12-07 research), but it is undocumented and the author's notice forbids analysis, so any adapter would be against his stated wishes and tied to 2.17.5 |
| Tethys trunks to SR tributaries | needs upstream cooperation | Same as the first row; the resolver hooks named in the research were not tried |

These are classifications under the author's stated terms, not proof that the interfaces cannot work.

## The viewer path, if it went ahead

Bake SR's per-column plan in a headless JVM at world creation (creation is already a pregeneration step,
DEC-P25-03) and write a sidecar of raw little-endian grids (channel mask, corridor, bed, water surface,
flow x and z) with a JSON header; the Rust viewer would draw it as a world layer in
`tethys-render/src/world.rs`. Not built.

## Decisions for the user

1. **Go on, or stop here?** (a) Accept the stop: verdict FAIL for the POC on terms grounds (no path the
   author permits without his cooperation), POC on Tethys-owned rivers (it must be completable that way
   anyway). (b) Go on with the signed-off plan as written, accepting that it runs against the author's
   stated wishes; the harness is ready to write and the day is almost unused. (c) Go on with a narrower
   run: only the constructor and `plan()` already recorded in the research, no further signature scan
   (test 5 recorded as "not run, forbidden by the author's notice").
2. **Upstream.** Contacting SR's author (the jar gives a collaboration contact) would turn all three
   options from "needs upstream cooperation" into something testable. Your call; nothing was sent.
3. **The jar.** It stays in `tethys-mod/run/sr-download/` (git-ignored) until you decide; it will be
   deleted on (a), or after the run on (b) or (c) if the smoke test is not wanted.
4. **The harness block.** Keep the guarded `-Ptethys.srJar` block in `tethys-mod/build.gradle`, or remove
   it (it is inert without the property).
5. **Thresholds and PASS.** Unchanged and untested; still as the plan proposed (PASS needs test 6b on
   Tethys terrain).
