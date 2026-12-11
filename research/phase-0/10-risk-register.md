# Risk register

Likelihood (L) and impact (I) are judgements on a High / Medium / Low scale, not measurements.
"Basis" says whether the risk rests on something verified in Phase 0 or on an assumption. Mitigations are
proposals.

## Direction and scope

| # | Risk | L | I | Basis | Mitigation |
|---|---|---|---|---|---|
| R1 | The project becomes a research simulator and stops shipping playable terrain. The record shows four engine pivots in 24 days, each triggered by looking at the result. | H | H | Verified: `history-and-decisions.md` §1 | Every milestone ends in a Studio or in-game look. No milestone without a player-visible outcome. |
| R2 | DESIGN.md is implemented as written although its baseline section is wrong (layout, scale, height, JNI surface, existing solvers). | M | H | Verified: all three audits | Revise DESIGN §2 from the audits before any implementation plan is drawn from it. |
| R3 | Approaches already falsified are re-proposed unknowingly: force-balanced plates, in-loop pin-back, mantle-driven uplift, Streams Reflowing as channel owner. | M | M | Verified: `history-and-decisions.md` §3 | New design text cites the DEC id it reverses or respects. |
| R4 | Two planning systems run side by side (existing phases 02.8 to 6, and the new M0 to M7). | H | M | Verified | Owner picks one; map Phase 3 onto M1 explicitly. |
| R5 | Mode debt: a coupled backend becomes the fifth byte-pinned generation path. | H | M | Verified: `engine-stages.md` §3 | Name one legacy configuration; retire per-tile pins first. |

## Physics and algorithms

| # | Risk | L | I | Basis | Mitigation |
|---|---|---|---|---|---|
| R6 | Land-crossing region boundaries cannot be made exact with erosion. No tile-exact method for time-stepped erosion was found. | H | H | Verified from literature | Ocean-separated macroregions (alternative A2). |
| R7 | Coupling erosion into the history fails for the same reasons earlier in-loop attempts did, or needs a clock change that invalidates every existing world. | M | H | Verified: DEC-P25-40 costs | Erode after history first (B1); prototype the coupled loop on one small domain before committing. |
| R8 | Linear-time solvers constrain the physics: slope exponent n = 1, single receiver, smeared knickpoints. Deltas and migrating waterfalls will not emerge from the main solver. | H | M | Verified from literature, several full texts unread | Accept n = 1; separate local delta model; waterfalls from lithology and hanging valleys. |
| R9 | Closed-lake chemistry as designed makes every old closed lake hypersaline (no burial or deflation sink). | H | L | Track finding, model unverified by run | Add a solute sink; solve steady state per basin. |
| R10 | "Simulate in playable units" rests on an unchecked symmetry derivation. | M | M | Assumption | One-day numerical check with deposition and flexure on. |
| R11 | Block-scale terrain stays bland: blocks are bilinear ramps over 400 m cells, and the 16× refinement stage does not exist. | H | H | Verified: `world-and-infrastructure.md` §1.5 | Deterministic amplification is on the critical path (M3), not a late polish item. |
| R12 | Relief targets conflict: vision asks 400 to 1,500 blocks of relief with 200 to 800 block valleys; the record caps relief at 300 blocks. | H | M | Verified | Owner states the intended relief; check implied slopes are walkable. |

## AI and data

| # | Risk | L | I | Basis | Mitigation |
|---|---|---|---|---|---|
| R13 | Time is spent on an erosion surrogate that cannot pay off: at most about 1.6× with routing kept numerical, about ten times slower on one CPU thread. | M | M | Measured once on this machine | Drop it as first pilot; see `07-ai/`. |
| R14 | Neural inference breaks the byte-identical contract. No tested model was bitwise identical across thread counts; CPU and GPU differ. | H | H | Measured | No inference in the canonical path until a bit-exact kernel is demonstrated on x86-64 and ARM64. |
| R15 | FFT-based operators cannot leave Python: every FFT FNO tried failed ONNX export. | H | M | Measured | Real-valued or convolutional architectures only, if any. |
| R16 | Licence contamination from training data or pretrained weights (WorldClim, FABDEM, MERIT NC, share-alike sources; Terrain Diffusion weights trained with WorldClim). | M | H | Partly verified; about 25 provider pages unreachable | Traffic-light list in `05-datasets/`; nothing ships until the open licence checks and legal questions close. |
| R17 | The repo's own allow-list excludes CC BY, and DEC-A18 forbids real data as input. The data plan contradicts both. | H | M | Verified | Owner decision before any download. |
| R18 | GPL reference solvers leak into the closed-source engine through ports of GPL code or mislabelled repos (MIT repos shipping GPL headers; ports of unlicensed code). | M | H | Verified per repo, legal reading is an assumption | Implement from papers; GPL tools run offline as separate programs. |
| R19 | 3D reference simulations are unaffordable on one workstation. | H | L | Verified from published costs | Not planned; 2D validation sections only. |

## Minecraft integration

| # | Risk | L | I | Basis | Mitigation |
|---|---|---|---|---|---|
| R20 | Water above sea level is unstable in game: source creation at step corners, freezing at altitude. | M | H | Read from source, untested in game | First in-game test of M3; NeoForge source-creation veto; ice policy. |
| R21 | Biome mods misbehave because the noise router is all zeros and the surface pass is empty. | H | M | Verified in mod source | Truthful router and vanilla surface pass (G3). |
| R22 | Streams Reflowing integration depends on an author-signed jar and a closed-source, all-rights-reserved mod. | H | L | Verified from the author's API docs | Treat as optional; own the current field. |
| R23 | Light and render cost at 159 sections per chunk is unmeasured. | M | M | Not measured | Measure before committing to the height range. |
| R24 | Distant Horizons add-on is built against 3.3.3 and uses an internal field; current is 3.4.1. | M | L | Verified | Version check and rebuild. |
| R25 | World creation takes minutes per seed; multi-macroregion worlds multiply it and seam prefetch may stall play. | H | H | Recorded by the project; this machine's figures pending in `02-baseline/` | Budget per macroregion; background preparation with a clear wait state. |

## Engineering

| # | Risk | L | I | Basis | Mitigation |
|---|---|---|---|---|---|
| R26 | CI gives false comfort: it runs no Rust tests or lints and does not trigger on the working branch. | H | M | Verified | Fix the trigger and add the gate before any migration work. |
| R27 | One world key covers everything; any change refuses old saves, and `.tmap` has no checksum. | H | M | Verified | Per-stage content-addressed keys; checksum in a new header version. |
| R28 | Session memory (about 1.1 GB of whole-world arrays by arithmetic) does not scale to several macroregions. | H | M | Arithmetic from code | Sparse, budgeted region store. |
| R29 | Studio grows into a custom game engine. | M | M | Assumption | Fixed vertical slice; engine-agnostic core; bake-off decision rule. |
| R30 | Phase 0 itself: findings relayed by sub-readers and sources that could not be opened are treated as verified. | M | M | Each report lists its unread sources | Spot-check the load-bearing claims before they drive a decision; see README "Limits". |
