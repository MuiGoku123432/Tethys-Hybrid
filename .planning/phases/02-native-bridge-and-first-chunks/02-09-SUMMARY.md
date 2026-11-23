---
phase: 02-native-bridge-and-first-chunks
plan: 09
subsystem: production-path-and-in-game-review
tags: [docs, packaging, in-game-review, neoforge, natives]
requires:
  - phase: 02-native-bridge-and-first-chunks
    provides: six-target natives archive (plan 07), TethysChunkGenerator and probe (plans 05, 06), BIO-01 spike (plan 08)
provides:
  - "Proof that the packaged LZ4 archive, not a dev path, loads on a generating side (archive-mode probe verdict=PASS, one native load)"
  - "README: mod build and run, natives build, tethys manifest, CI jobs, updated Compatibility and Repository layout"
  - "PROJECT.md: DEC-P12-04 outcome (deferred) and DEC-P2-04 (Phase 2 in-game review: terrain quality FAILED, check 3 OPEN)"
affects: [phase 02 verification, inserted terrain-quality phase(s) before Phase 3, Phase 4 climate (biomes)]
requirements-completed: []
actuals:
  tokens: 9000
  tasks: 3
  commits: 2
plan_head_before: 7175281ec2722b06674d077ee2b96e9498346a6d
plan_head_after: b6893e59d90903ae47ab9ca381e1596a920ccd6a
key-files:
  created: []
  modified:
    - README.md
    - .planning/PROJECT.md
key-decisions:
  - "DEC-P2-04: the Rust-to-Java path works end to end, but the in-game terrain review FAILED (shape, scale, old-vs-young ranges); biomes deferred to the climate phase; client-join check not run; routing = insert terrain-quality phase(s) between Phase 2 and Phase 3"
  - "DEC-P12-04 stays Assumed at 50 m/block: judged wrong in game, no direction chosen, deferred to the terrain-quality phase(s); no default changed"
status: complete
---

# Phase 2 Plan 09: Production path, README and in-game review Summary

The packaged archive loads on a dedicated server and the README documents the mod, but the user's in-game review of the generated terrain was a failure; this plan records that faithfully and routes it to new terrain-quality phase(s) instead of claiming the in-game criteria.

## Result at a glance

- Automated production-path evidence: PASS.
- README: done.
- In-game terrain judgment (ROADMAP Phase 2 criterion 2, "walks over terrain built from the Rust column function" as a quality bar): **FAILED, blocking finding for phase verification.**
- Client-join check (human check 3): **NOT RUN, open item.**

## Accomplishments

- Task 1: `runProbeServer -Ptethys.nativeFromArchive=true` ended `verdict=PASS` with exactly one "Tethys native loaded from" line, naming `.tethys/natives/bd9d8776872ec5de/`, extracted from the jar's LZ4 archive (no `tethys.native.path` override).
- Task 1: README gained the mod build and run section, the natives build (Docker), `tethys manifest`, CI jobs, and updated Compatibility and Repository layout; the "no Minecraft mod jar yet" sentence is gone.
- Task 3: PROJECT.md DEC-P12-04 outcome updated and DEC-P2-04 added, plus a Risks entry; failures are written as open items, not passes.

## Task Commits

1. Task 1 (tracer): `01151c9` - README documents mod build and run, natives build, manifest and CI
2. Task 2 (checkpoint:decision): no commit; answered by the user, recorded below
3. Task 3: `b6893e5` - PROJECT.md DEC-P12-04 outcome, DEC-P2-04, Risks entry

The range `plan_head_before..plan_head_after` also contains two `docs(spike-001)` commits (`e0b6b53`, `2a04126`) made by other work in between; they are not part of this plan, so `commits: 2` counts only the two plan task commits.

## User checkpoint answers (verbatim)

Human check 1 (singleplayer world, seed 2444543505858278042, user walked it):

- Verdict: "So I am not gonna lie its not a terrible start but its a resounding failure"
- Failed items selected: "Terrain looks wrong", "Scale feels wrong", "Surface/biomes bad", "Old vs young same"
- Note: "Biome stuff may be addressed later when we do climate stuff and as far as  Icould tell the old ranges blended driectly into the new ones"
- Locations the user was pointed at, from the seed's tectonics/relief maps: young arc range (peak ~4,497 m, ~0 Myr, near block 10888, 11328) and old range (peak ~916 m, ~433 Myr, near block 13376, 10608), about 2.6k blocks apart.

Task 2 decision:

- DEC-P12-04 (50 m/block): scale "feels wrong" but no direction chosen (neither keep-50 nor switch-80). Recorded as DEFERRED to the inserted terrain-quality phase(s); status stays Assumed. `world.metres_per_block` and all engine defaults unchanged (plan prohibition honored).
- Ranges judgment: FAILED. Old and young ranges are not distinguishable; old ranges blend directly into young ones.
- Surface/biomes: poor; the user defers this to the later climate phase, so it is not a terrain-quality-phase item.

Human check 3 (dedicated server plus client join, native-load counts server 1 / client 0): NOT RUN. User: "lets skip 3 for now and come back to it after stuff is looking good".

## Blocking findings and open items (for phase verification)

1. **BLOCKING: in-game terrain quality failed** ("Terrain looks wrong"). Phase 2 criterion 2 is not satisfied as a quality judgment; the user called it "a resounding failure" while noting "not a terrible start".
2. **BLOCKING: old vs young ranges indistinguishable.** Old ranges blend directly into young ones in game (01.2 deferred item, still unresolved).
3. **OPEN: scale (DEC-P12-04) judged wrong, undecided.** Stays Assumed at 50 m/block; re-evaluate in the terrain-quality phase(s). Switching to 80 would re-key caches and saved worlds, so it was not done here.
4. **DEFERRED to climate phase: surface/biomes poor.** Not a terrain-quality item.
5. **OPEN: human check 3 (client join, PKG-01 client half) not run.** Run after the terrain-quality phases. PKG-01's "joining clients do not" need a native is therefore unproven in game; T-02-26 (client-side native load) remains unchecked.
6. **ROUTING (orchestrator action):** insert terrain-quality phase(s) (decimal, e.g. 2.1) between Phase 2 and Phase 3. This plan did not edit ROADMAP phase lists.
7. **Requirements note for the orchestrator:** REQUIREMENTS.md already shows PKG-01, COL-01, COL-02 and COL-03 as complete (marked by earlier plans). This plan marked nothing. PKG-01's client half and the in-game look behind COL-01..03 were not confirmed by the in-game review; the orchestrator may want to reopen or annotate them at phase verification.

## Deviations from Plan

None in the code or docs executed. The plan's Task 3 text assumed a keep-50/switch-80 answer and a client-join observation; the user's actual answers (deferred, and check 3 skipped) were recorded as open items per Task 3 step 3 rather than as passes. This is the plan's own failure path, not a deviation.

## Authentication gates

None.

## Known Stubs

None added by this plan (documentation and planning edits only).

## Threat Flags

None. No new network, auth or file-access surface was introduced; T-02-25 was covered by the fresh-extraction run; T-02-26 (client-side native load) is unchecked because check 3 was not run.

## Verification

- Archive-mode probe run: `verdict=PASS`, one load line from `.tethys/natives/bd9d8776872ec5de/` (Task 1 evidence).
- `grep -c DEC-P2-04 .planning/PROJECT.md` returns 3 (row plus two references) and `git diff --quiet` over engine, jni, render, cli, viewer and mod source is clean: no code changed.
- No in-game acceptance is claimed. The user's in-game verdict is a failure.

## Self-Check

Scope: this covers only that the files and commits named here exist. It makes no claim about in-game criteria, which failed or were not run (see the open items above).

- README.md and .planning/PROJECT.md modified: present in commits `01151c9` and `b6893e5`.
- Commits `01151c9` and `b6893e5` are on `main`.
- `.planning/phases/02-native-bridge-and-first-chunks/02-09-SUMMARY.md`: this file.

Result: files and commits exist. In-game criteria: FAILED / NOT RUN (not self-checked as passing).
