---
spike: 002
idea: dh-rust-lod
name: dh-hybrid-features
type: standard
validates: "Given the spike 001 override, when Rust-filled tiles are flagged for regeneration and repeat requests are handed to DH's own generator, then far terrain appears from Rust first and DH's normal features pass replaces it afterwards, nearest first"
verdict: PARTIAL
related: [001]
tags: [distant-horizons, lod, hybrid, features, internal-api, DEC-D01]
---

# Spike 002: Rust terrain first, DH's own features pass second

The user's ask: Rust supplies the terrain, the regular DH path adds features more slowly and
"percolates" onto it. DH's normal features mode (no structures) is acceptable.

The code is the `hybrid` mode of the spike 001 mod (`../001-dh-rust-lod/src`), not a separate mod.

## What This Validates

Given the spike 001 override, when Rust-filled tiles are flagged for regeneration and repeat
requests are handed to DH's own generator, then far terrain appears from Rust first and DH's normal
features pass replaces it afterwards, nearest first.

## Research

Read from the decompiled DH 3.3.3 jar (classes under `core/`, none of them API):

- DH's own generator is `core.generation.DhWorldGenerator`, a public class implementing the same
  `IDhApiWorldGenerator` interface with `API_DATA_SOURCES`. It can be constructed from an
  `IDhServerLevel` (`SharedApi.tryGetDhServerWorld().getLevel(wrapper)`) and called directly.
- DH already has this hybrid for its own rough surface generator (`generatorPlan =
  SURFACE_THEN_CHUNKS`): each column carries a generation step, and a detail-0 tile can carry a
  `regenerateLeaf` flag (`FullData.Regenerate` in the database).
- `FullDataUpdatePropagatorV2.queueRegeneration` asks for flagged tiles again, nearest the player
  first, whenever the queue has no high-detail requests waiting. Distance is unlimited by default
  (`surfaceRegenMaxDistancePercent = -1.0`).
- `LodQuadTree` checks a render section's generation steps once, when the section is created. A
  tile below the required step is not asked for again until that section is recreated.
- With an override registered, the repeat request comes to the override, not to DH's generator.

| Approach | Pros | Cons | Status |
|----------|------|------|--------|
| Server generates real chunks, pushed in with `overwriteChunkDataAsync` | public API, includes structures | loads the server, writes region files | not tried; user chose DH's features path |
| Mark tiles SURFACE, delegate repeat requests to `DhWorldGenerator` | small | repeat requests only on section reload | run 7: 4 tiles only |
| As above plus `regenerateLeaf = true` | DH schedules the second pass itself | internal field and classes | **chosen**, runs 8 and 9 |

## How to Run

```bash
cd tethys-mod
./gradlew "-Ptethys.dhJar=<path to DistantHorizons-3.3.3-1.21.1-fabric-neoforge.jar>" -Ptethys.dhMode=hybrid runDhClient
```

## What to Expect

Bare terrain fills the LOD radius over about five minutes. Once it has, trees and other features
appear on the LODs nearest the player first and spread outward at roughly 5 to 6 tiles (64x64
blocks each) a second. `[dhspike] stats` lines show `calls` (Rust), `featureCalls` (DH generator),
`deferred` and `repeatFeatureCalls`.

## Observability

`[dhspike]` log lines as in spike 001, plus `select sum(Regenerate=1) from FullData where
DetailLevel=0` on `run/dh/saves/tethys-dh/data/DistantHorizons.sqlite` for tiles still waiting for
their features pass. Key lines from runs 7 to 9 are in `evidence/runs.txt`.

## Investigation Trail

1. **Run 7, SURFACE mark only.** Rust pass finished in 106 s (19,121 tiles). DH then asked again
   for 4 tiles and stopped; the client sat at 45 % CPU. Cause: the once-per-section check above.
2. **Run 8, plus `regenerateLeaf`.** DH's regeneration started within 31 s and ran nearest first:
   2,156 feature tiles in 427 s, about 860 ms each, no errors, no tile asked for a third time, and
   the database flag cleared as tiles were redone. But both passes ran together and the slow
   feature jobs took the worker slots: the Rust pass had only 13,754 tiles at 427 s, against all
   of them in 93 s in spike 001.
3. **Run 9, feature pass held back.** A repeat request is answered from Rust again until no new
   tile has been asked for in 3 s. Feature calls stayed at 0 until 188 s; the Rust pass reached
   about 20,650 tiles at roughly 310 s (4,404 repeat requests were answered from Rust on the way);
   then the feature pass ran at about 5.7 tiles/s (366 to 452 feature calls between 368 s and
   383 s). No errors.
4. One launch crashed in the macOS graphics driver (`IOGPU`, SIGSEGV at 11 s) when started right
   after the previous client was killed. Unrelated to the spike code; relaunching worked.

## Results

**Verdict: PARTIAL.** The sequence works; its speed and its footing do not yet justify a build.

Validated:
- Rust terrain first, DH's own FEATURES generator second, scheduled by DH itself, nearest first,
  with zero errors across runs 8 and 9 and no tile regenerated twice.
- The second pass costs what the default path costs: about 5.7 tiles/s here against about 8 for
  the default path alone in spike 001.

Not validated:
- **Appearance, by screenshot.** Not seen from this session. The user watched the run 9 client and
  reported "it does look correct"; nothing more specific about the swap from bare to featured tile.
- **Why the Rust pass is 3x slower in hybrid mode** (about 310 s against 93 s) even with the
  feature pass held back. Likely DH's regeneration queueing competing with new-tile queueing; not
  investigated.
- **Restart behaviour.** Which tiles have had their Rust pass is held in memory. After a restart a
  flagged tile would be refilled from Rust once before its features pass. Not run.
- **Coarser detail levels, the F&F pack, dedicated servers**: as spike 001.

Gotchas for a real build:
- This depends on four internal DH classes and one internal field (`FullDataSourceV2.regenerateLeaf`).
  Any DH update can break it; the public-API route is the alternative.
- DH's FEATURES mode excludes structures.
- The 3 s quiet rule is a guess that worked once.
