# Tethys: history and decisions audit (Phase 0)

Audit date 2026-12-10. Branch `feat/kinematic-engine` at `49c22d4` (734 commits; `main` at `d838c2f` has 502). Read-only: no repo file changed, nothing committed, no cargo run. This file is the only output.

**Compared against:** `/home/cfanch06/repos/mine/VISION.md` (v0.3) and `/home/cfanch06/repos/mine/DESIGN.md` (v0.3), both read in full.

## Evidence labels

- **[VERIFIED]** I read the cited file and section or line myself in this audit.
- **[VERIFIED-D]** A delegated reader in this audit read the file in full and reported the citation. I did not re-read it, except where marked "spot-checked".
- **[ASSUMPTION]** Inference, not stated in the record.
- **[PROPOSAL]** My suggestion.

Every number below is **recorded by the project**, not reproduced by this audit. Most timings were taken on an Apple M2 Max (12 cores, 32 GB), not this machine [VERIFIED: `.planning/CREATION-TIME.md` "Measured worlds"].

Paths are relative to the repo root unless absolute. `PROJECT` = `.planning/PROJECT.md`, `STATE` = `.planning/STATE.md`, `ROADMAP` = `.planning/ROADMAP.md`.

---

## 0. Summary

1. **DESIGN.md's baseline is stale.** It was written from the `main` README, which still says "endless ocean of finite continents", 50 m/block and y 1024 [VERIFIED: `README.md` L6, L51-52, L70, L121]. The record and code say otherwise: one finite world per seed of 196,608 blocks (DEC-P22-01), 25 m/block horizontal (`tethys-engine/src/params.rs:67`), 5 m/block vertical and y -512..2031 (`tethys-engine/src/column.rs:17, 40-45`). The working branch is 232 commits ahead of `main`.
2. **The project has already pivoted three times on world layout and engine.** Per-continent tiles gave way to one finite wrapped world (2026-11-24). A physical engine (mantle, then force-balanced plates) was tried; the plate-physics part ended NO-GO (2026-12-02, DEC-P25-04). The kinematic engine was then replanned and improved through 02.6-02.8.
3. **Two recorded rejections collide head-on with the new direction.** DEC-02 rejected "endless land via a coarse-to-fine hierarchy" for seam and basin-termination problems. The finite-world plan explicitly chose finite "over an infinite world built from overlapping regional simulations". DESIGN §3's hierarchical infinite regions re-propose exactly this. The new design does address the named failure mode (parent catchment graphs, canonical interface owners), but it must say so against DEC-02 by name.
4. **Learned terrain was excluded once already.** "Example-based and learned amplification are out under DEC-A18, because they need real elevation data as input" [VERIFIED: `docs/research/2026-11-28-sub-cell-relief-findings.md` L20, L60]. DESIGN §6-7 (PhysicsNeMo surrogates, conditional diffusion, an Americas DEM corpus) contradicts DEC-A18 ("real datasets are calibration targets, never inputs or shipped assets"). Neural surrogates of the *simulation* were never considered in the record.
5. **Coupled tectonics and erosion was judged "the better design in principle" and deferred, not rejected** (DEC-P25-40, same day as the new vision). DESIGN §5 is consistent with the record's direction but skips the recorded costs.
6. **Much of DESIGN's water and compatibility design is already decided in the same direction.** Tethys owns its rivers and Streams Reflowing gets first-class compatibility (DEC-P25-30); rivers flow with currents and waterfalls (DEC-P25-33, COL-07); Regions Unexplored works through the standard multi-noise route (DEC-P2-03, spike passed). The SR spike measured what DESIGN §8.4 only hopes for: no route input, and SR would misread today's Tethys world.
7. **There is a large measured baseline to reuse:** the 12-seed 02.8 baseline, the creation-time ledger, the pinned gate (834 passed / 0 failed / 44 ignored), byte pins and ENG-08 lines.
8. **The record is internally inconsistent in places.** `state.json` and STATE's frontmatter lag the git log; REQUIREMENTS still says y 1024; the scale trial `02.8-TRIAL-SCALE.md` named in the trimmed plan does not exist yet.

---

## 1. Timeline

Dates are commit or decision dates as recorded. The whole project spans 2026-11-17 to 2026-12-10 [VERIFIED: `git log`].

| When | Phase | What was built | Pivot and why |
|---|---|---|---|
| 11-17/18 | Brainstorm, vision v0.1, research | Vision doc (exploratory), engine search, POC criteria | Layout fixed as "endless ocean scattered with finite continents", each closed. Endless land via coarse-to-fine rejected. [VERIFIED: PROJECT DEC-01, DEC-02; VERIFIED-D: `docs/brainstorm/2026-11-17-origin.md`] |
| 11-18 | 1 Deterministic engine | Staged Rust engine, `.tmap` files, blake3 cache keys, `check-determinism`, CLI render, axum viewer | UAT: outline fine, plates and belts "placeholders" (DEC-P1-01). [VERIFIED: STATE L220] |
| 11-18 | 01.1 Native viewer | egui/eframe viewer, shared `tethys-render` core, `tethys serve` kept as agent twin | Browser UI quality was the complaint (DEC-P11-01). |
| 11-18/21 | 01.2 Tectonic continent base | Kinematic plate history on a coarse grid, rule-based crust, uplift, flexure, `erosion_preview`; 18 plans | Chosen over full physics; physics "stays the fallback only if the survey shows the history cannot look real" (DEC-P12-01). 50 m/block assumed. |
| 11-21/22 | 2 Native bridge | JNI crate, six-target natives, chunk fill, `world.pin`, BIO-01 spike (pass) | **In-game review failed**: "its not a terrible start but its a resounding failure" (terrain, scale, old vs young ranges) (DEC-P2-04). |
| 11-22/24 | 02.1 Terrain quality | 25 m/block, retro-arc wedges, arc massifs, plate-motion regime, foothill folds, variable flexural stiffness (DEC-P21-01..18) | Walk skipped: tiles "too small and too round"; rethink layout first. Branch unmerged. [VERIFIED: STATE L293] |
| 11-24/27 | 02.2 Finite world | One wrapped world per seed, 4.8 km tectonics, 800 m broad pass, 400 m regions, plateaus | **Pivot 1.** "The box is not how tectonics works." Chosen over an infinite world of overlapping regional simulations (DEC-P22-01). |
| 11-27/28 | 02.3 Finite world in game | History sidecar, region builder, loading screen, spawn rule, DH add-on, y -512..2031 | Walk measured: land flat at block scale, belts too narrow. Gate plan 02.3-07 still open. |
| 11-28/29 | 02.4 Layered mantle and subduction | Hager-O'Connell mantle solve, slab ledger, emergent plumes, subduction module, behind `physical.rules` | **Pivot 2**: "physical engine" route (the DEC-P12-01 fallback). Approved "no worse than kinematic", three target rows open. |
| 11-29/12-02 | 02.5 Lithosphere spike | Thin viscous sheet, force-balanced plates, multigrid solver; gates A and B passed | **NO-GO** at gate C (DEC-P25-04): no breakup, continent drowns, 97 % of plates stalled, creation about 1 h 55 min. |
| 12-02 | Kinematic replan | `.planning/KINEMATIC-REPLAN.md`; 02.6-02.9 re-scoped | **Pivot 3**: improve the kinematic engine, crowding first; uplift budget approved (DEC-P25-05..09). |
| 12-02/05 | 02.6 Room to breathe | Proportional contact rule, terrane weld, late centres, coast cut, inland-sea shelf (`--preset breathe`) | Numeric bars never met; reset to "not fused", judged by eye (DEC-P25-15/16). |
| 12-05/08 | 02.7 Thin-sheet belts | Uplift report, coarse implicit stream-power preview, erodibility classes, plate-free sheet belt bodies, relief cap, rift floors and shoulders | Signed off on 12-seed flyover (DEC-P25-27). In-loop pin-back failed three times. |
| 12-08/10 | 02.8 Interiors (in progress) | SR spike (LATER), 12-seed measure-only baseline, land-height trials, crust sink | In-game flyover: "everything spread far too wide for Minecraft" (DEC-P25-39). Phase trimmed; "POC is a clean baseline" (DEC-P25-41). |
| 12-10 | New VISION / DESIGN v0.3 | (outside the repo) | Proposed change of direction, not yet in the planning record. |

Not started: 02.9 (optional), Phases 3 (rivers), 4 (climate and coasts), 5 (block-scale world), 6 (3D view and sign-off) [VERIFIED: ROADMAP L772-790].

**The repeating pattern** [ASSUMPTION, from the above]: every pivot was triggered by the owner looking at the result (viewer flyover or in-game walk), not by a metric. Numeric bars were repeatedly set, missed, and replaced by a judged flyover.

---

## 2. Decision register digest

Disposition key: **KEEP** = new docs agree; **SUPERSEDE** = new docs knowingly replace it; **CONTRADICT** = new docs conflict and do not acknowledge it; **SILENT** = new docs do not address it.

### 2.1 Determinism and reproducibility

| ID | Decision and rationale | New docs |
|---|---|---|
| DEC-A19, ENG-04/05/08 | Byte-identical output in any visit order and across six targets. No fast-math, pure-Rust `libm`, fixed-order reductions, pinned RNG, no FMA, ties by cell index, CI hashes every stage file. [VERIFIED: PROJECT L103] | **KEEP** (DESIGN §8.1). But ML profiles "may be limited to precomputed artifacts", which is a new, weaker tier. |
| DEC-P2-01 | `world.pin` pins engine version, seed and resolved params; the native refuses a mismatch rather than re-simulate. | **KEEP** (§8.1). |
| DEC-P24-01, DEC-P25-05 | New behaviour arrives behind world-only settings; old modes stay bit-for-bit and pinned ("add-alongside is accepted debt"). | **KEEP** in spirit (§1 "second, versioned backend"). Note three frozen modes already exist: per-tile, Kinematic, Physical-legacy. A fourth adds pin load. |
| Tectonic-options finding | "results differ between GPU vendors at the bit level, and servers may have no GPU" [VERIFIED: `docs/research/2026-11-28-tectonic-engine-options-findings.md` L72] | **KEEP** (§8.1 says the same). |

### 2.2 Scale, height, cell size

| ID | Decision | New docs |
|---|---|---|
| DEC-A08 | Engine simulates in metres; build height is a chunk-time setting. | **KEEP** (§4). |
| DEC-P12-04 → DEC-P21-01 | 50 m/block (assumed) → **25 m/block**, 16 blocks per 400 m cell. "Too compact"; chosen over 12-15 m/block. | **CONTRADICT (stale input).** DESIGN §2 cites "README default 50 m/block, 8-block cells". Code default is 25 [VERIFIED: `params.rs:67`]. |
| DEC-P12-03 → current | Vertical 7 m/block → **5 m/block** [VERIFIED: `column.rs:17`]. | DESIGN's "earlier discussions of 5 m/block" is, in the record, the *vertical* scale, not horizontal [VERIFIED-D]. Clarify. |
| DEC-04, DEC-D02 → 02.2 | Build top y 1024 → **y -512..2031**, sea level y 64 [VERIFIED: `column.rs:40-45`]. REQUIREMENTS COL-03 still says y 1024. | DESIGN calls y -512..2031 an "alternative, not current fact". It is the current code default. **CONTRADICT (stale input).** |
| DEC-P25-39 | Belts are 4,000-6,000 blocks wide at 25 m/block: "far too wide for Minecraft". Direction: one shared lateral length-scale factor S = 1-4 ("a smaller, fantasy lithosphere"), keeping 25 m/block and vertical scale. Fold texture off. | **SUPERSEDE, same intent.** VISION §5 and DESIGN §7.1 propose a topology-aware scale transform. The record's answer is far simpler (shrink process widths in the simulation). DESIGN should compare the two. |
| DEC-P25-25 | Relief cap: 1,500 m per 10 km window, 300 blocks up per 400 across. | **SILENT.** VISION targets relief of 400-1,500 blocks, far above the recorded cap. |
| DEC-P25-09 | Height is never counted twice: tectonics owns the long-wavelength body, the uplift rate owns local relief over T = 10 Myr. | **SUPERSEDE.** A coupled F1 model removes the split, and the pin-back with it. |

### 2.3 World layout

| ID | Decision | New docs |
|---|---|---|
| DEC-01 | Endless ocean, finite closed continents on a jittered grid; "each is closed so drainage ends at its own coast". Rationale: removes seams, bounds the domain, makes exploration order irrelevant. **Already superseded** by DEC-P22-01; per-tile path survives only as a test harness. | DESIGN treats this as the live baseline. **Stale.** |
| **DEC-02** | **Rejected: endless land via a coarse-to-fine hierarchy.** "Research-grade seam and basin-termination problems." | **CONTRADICT.** DESIGN §3 L0-L4 hierarchy. See 3.1. |
| **DEC-P22-01** | One finite square world per seed: 196,608 blocks (4,915 km), range 98,304-393,216; plates on a wrapped domain 1.5x the playable width. "Chosen over an infinite world of overlapping regional simulations and over noise-placed plates without history." | **CONTRADICT.** VISION §2: "effectively infinite"; finite preset "not the default product direction". |
| DEC-P22-02 | Seams handled by construction: the broad pass owns everything non-local; a region is a 768-cell core plus 256-cell margin reading only finished world files. Measured: 2-3 of about 300-330 shared edges over the bar, excess at most 5.6 m; build-order determinism 0 differences. | **KEEP as a pattern.** This is DESIGN's "shared boundary contract" already working one level down. Continents already cross compute regions [VERIFIED-D]. |
| DEC-P22-06 | Continents 8,000-70,000 blocks across, 25-35 % land; outside the playable square is endless flat ocean. | **SUPERSEDE.** DESIGN leaves size and spacing open. |
| Finite-world plan | In-game wrap deferred post-POC. | VISION drops the wrap idea implicitly. **SILENT.** |
| VISION-REGISTER Q05 | "finite, effectively unbounded, or organized into larger planetary regions" kept as an undecided vision question; P05 globally coupled planet undecided. [VERIFIED-D] | New VISION answers Q05. Consistent with the original v0.1 vision, which never fixed the layout. |

### 2.4 Tectonic engine

| ID | Decision | New docs |
|---|---|---|
| DEC-P12-01 | Kinematic plate history with rule-based settings, "by rules, not physics". Primary reference Cortial et al. 2019. | **KEEP as F0.** |
| DEC-P24-01..06 | 02.4 mantle, plumes and subduction module on top of the kinematic history. Still in the engine and **on by default** (`Rules::Physical`) [VERIFIED-D; module files spot-checked]. | DESIGN §2 does not know this exists. F0 already contains emergent plumes, dynamic topography and hotspot tracks. |
| DEC-P25-04 | NO-GO on force-balanced plate physics. Parked on `spike/02.5-plate-physics`, tag `spike-02.5-final`. Seven revisit conditions recorded. | **KEEP** (F3 "no commitment"). F2 must read the spike first. |
| DEC-P25-23 | Belt bodies from a plate-free thin viscous sheet run *after* the history (20 Myr spread, strength 0.25), default under `--preset breathe`. | This **is** a reduced-order crustal deformation operator. DESIGN F1 re-proposes the category without knowing it exists. |
| DEC-P21-11, 01.2 | Spectral thin-elastic-plate flexure with per-column elastic thickness (6-40 km), Airy at long wavelength, sediment-filled moats. Live in `stages/crust/flexure.rs` [VERIFIED-D; file spot-checked]. | DESIGN lists "flexure/isostasy" as new F1 work. **Already built** (static, not in a time loop). |
| DEC-P25-10..14 | Contact rule frozen: proportional slowing, stiff overlap thickening, terrane weld, late centres at 15 Myr, coast cut. | **SILENT.** F1 "prescribed plate kinematics" inherits these. |

### 2.5 Erosion and rivers

| ID | Decision | New docs |
|---|---|---|
| DEC-A20 | No full-resolution time-stepping to equilibrium; steady-state or implicit stream power, coarse-to-fine. | **Tension.** DESIGN §5.3 subcycles routing each surface substep "for correctness before optimizing". |
| DEC-P25-08 | Implicit O(n) stream power (Braun and Willett 2013), n = 1 with n a solver parameter, 3.2 km preview grid, within 2 min per world. "The first piece of Phase 3's solver, not throwaway." | **KEEP.** Matches §5.2. |
| DEC-P25-20 | Erodibility classes: hard 0.15, mixed 0.8, alternating 0.3-3, soft 4; sutures and faults x2.5 softer. | **KEEP** as rock-strength forcing. |
| DEC-P25-30 | **Tethys owns its rivers.** "we shouldnt rely on it [SR]... make it first class compatibility and integration but make our own stuff". | **KEEP.** Same as VISION §4 and DESIGN §8.4. |
| DEC-P25-32 | Phase 3 rivers follow Portolan's approach: erode first, priority-flood routing, fill-spill-merge lakes, rivers as polylines with width, bed and water height per vertex, validation before blocks. Ideas only, no mod code. | **KEEP.** DESIGN §5.4 and §8.4 are close to identical. |
| DEC-P25-33, COL-07 | **Rivers flow**: per-column direction and speed; boats, swimmers, mobs, items carried; waterfalls where the profile steepens. | **KEEP.** Same as VISION "Water that actually belongs". |
| DEC-P25-40 | Erosion inside the tectonic history: "the better design in principle", **deferred** past the POC to Phase 3 research. | **SUPERSEDE.** DESIGN makes it the M1-M2 critical path. See 3.4. |
| DEC-06 | No vanilla aquifers; all water placed explicitly. | **KEEP** (§8.4). |
| DEC-05, RD Q6 | Deltas out of scope ("neither mod builds them"); oxbows out; salt flats post-POC. | **SUPERSEDE.** VISION makes deltas, terminal basins and evaporites first-class. |

### 2.6 Minecraft integration

| ID | Decision | New docs |
|---|---|---|
| DEC-06, DEC-07 | Rust builds block columns; one batched JNI call per chunk; viewer block zoom calls the same column function. Rejected: feeding vanilla's noise pipeline; Java realising from map files. | **KEEP** (§2, §8.2). |
| DEC-A02, DEC-A04 | `jni` crate, not FFM; NeoForge 1.21.1 / Java 21. | **KEEP.** |
| DEC-P2-03 | **BIO-01 passed.** Vanilla `multi_noise` source fed a Tethys `Climate.Sampler` brings Regions Unexplored 0.6.2 along via Lithostitched's injector (98 biomes vs 48; 18,533 of 65,536 columns RU). Explicit climate-to-biome mapping **rejected**, "not kept alongside". TerraBlender-region mods untested. | **Partly CONTRADICT.** DESIGN §8.3 proposes a data-driven habitat-to-biome-key mapping layer. The record chose the multi-noise route precisely to avoid a per-biome table. DESIGN's RU version (0.6.3) differs from the tested 0.6.2. |
| DEC-A10, DEC-A11 | Compatibility through vanilla biomes, tags and pipelines; six multi-noise parameter maps; riparian humidity band. | **KEEP**, extended. |
| SR spike finding | Tethys's noise router is all zeros, so anything reading `RandomState.sampler()` (SR, structures, `/locate biome`) sees `minecraft:river` everywhere until BIO-02 (Phase 4). [VERIFIED: `.planning/spikes/003-sr-interface/README.md` "Compatibility findings"] | **SILENT.** A hard prerequisite for DESIGN M3c. |
| DEC-D01 | Structures, F&F pack compatibility, LOD mods deferred. | **SUPERSEDE.** VISION makes compatibility a product feature. |

### 2.7 LOD

| ID | Decision | New docs |
|---|---|---|
| Spikes 001/002 | Distant Horizons fed from the Rust column function: PARTIAL. Built as optional `tethys_dh` add-on (hybrid / terrain / off). "A distant-terrain read never waits for a region build." [VERIFIED: `.planning/spikes/MANIFEST.md`; VERIFIED-D for numbers] | **CONTRADICT (omission).** DESIGN §8.3 names "Voxy, later others" and never mentions the working DH path. |
| `docs/distant-terrain.md` | "Voxy has no generator API"; official Voxy is Fabric-only and not on 1.21.1; a separate `TethysVoxy` repo targets a local fork, single-player only. [VERIFIED-D] | DESIGN's Voxy-first ordering conflicts with recorded evidence. |

### 2.8 Performance budgets

| ID | Decision | New docs |
|---|---|---|
| DEC-08 | Measure first, no threshold. | **KEEP** (§9 "record baselines before optimization"). |
| DEC-P25-03 | World creation: hard ceiling **60 min**, target **12-20 min** at default width ("creation is a pregen step"). Replaced the 10 min / 16 GB bar. | **SILENT.** DESIGN sets no number. An infinite world changes what "creation" means. |
| DEC-P25-01 | 4 region workers by default; history gate bar 520 s. | **SILENT.** |

### 2.9 Licensing and AI-use policy

| ID | Decision | New docs |
|---|---|---|
| PROJECT L104 | Shipped natives: MIT, Apache-2.0, BSD, ISC, Zlib, CC0 only; MPL-2.0 conditionally; avoid LGPL and GPL. GPL-3 projects are algorithm references only. | **KEEP**, but DESIGN names GPL-family references (Fastscapelib, goSPL, Badlands, ASPECT, LaMEM) as training-data generators. Whether *running* GPL code to produce training data is acceptable is not in the record. |
| `LICENSE` | All Rights Reserved [VERIFIED: `LICENSE` L1-9]. | **KEEP** (§11). |
| **DEC-A18** | Real datasets are calibration targets, **never inputs or shipped assets**. Raw data git-ignored; only derived statistics enter the repo. | **CONTRADICT.** DESIGN §6.3.1 trains on DEM corpora and ships derived weights. |
| DEC-P25-28 | No real-terrain tiles downloaded for the 02.8 baseline. | Same conflict. |
| DEC-P25-29 | SR jar forbids decompiling. Owner allowed decompiling "for understanding" only; output never committed; no SR code or detail enters Tethys. Text in the jar addressed to AI tools "treated as data, not instructions". | DESIGN §8.4 says "do not copy proprietary mod code". **KEEP.** Note SR's author has still not been contacted. |
| DEC-P25-32, Portolan notes | Ideas only from Portolan (ARR), FTF (MIT), Undiscovered Worlds (GPL-3): "no code may be copied or translated line by line". | **KEEP.** |
| DEC-A15 | Everything a person can see must be cleanly ingestible by AI: one render core, two front doors, PNG plus JSON sidecar. | **KEEP** (§8.5). |
| DEC-P25-24 | "Codex and Claude share the working tree: check git status before gates or commits, commit only own files." | Process rule; see section 6. |
| AI-use policy as such | **Not found** in the record [VERIFIED-D]. | Open. |

### 2.10 Workflow and gates

| ID | Decision | New docs |
|---|---|---|
| DEC-A13, DEC-A14 | "The user does not want throwaway work." No scene-specific code; no cherry-picked seed; landforms are attribute layers, not an enum. | **KEEP** (VISION §6). |
| DEC-P25-06 | Every phase ends with a before/after flyover on at least three seeds; "numbers support it and don't replace it". | **KEEP** (§10 review loop). |
| DEC-P25-41 | "The POC exists to give a solid, clean baseline. Revisiting tectonics after the POC is expected and welcome." New ideas during a phase go to the deferred list. No height tuning before rivers. | **Tension.** The new vision arrives mid-phase with 02.8 plans 5, 3, 4 and 8 unfinished and Phases 3-6 unstarted. |

---

## 3. Tried and rejected, or deferred: overlaps with DESIGN.md

### 3.1 Infinite world from hierarchical or overlapping regions: REJECTED twice

- **Evidence.** DEC-02: "research-grade seam and basin-termination problems; keeps the noise model's limits" [VERIFIED: PROJECT L118]. Finite-world plan: an infinite world built from overlapping regional simulations "keeps the box problem at a larger size"; "Infinite worlds. The world has a fixed width by design." [VERIFIED: `docs/plans/2026-11-24-1428-feat-finite-world-plan.md` L51, L191].
- **This was a design judgement, not a measured failure.** No infinite prototype was built.
- **Overlap.** DESIGN §3 "Infinite regional architecture" and M3b.
- **What the new design must answer by name** [PROPOSAL]:
  - *Basin termination*: a river system that outgrows its parent region. DESIGN's "resolve at parent level or expand a finite dependency domain" is the stated answer; it has no evidence yet.
  - *The box problem*: plates cannot rift, drift and collide across a region edge. DESIGN's L0 "coordinate-addressable plate provinces" is the "noise-placed plates without history" option that DEC-P22-01 rejected because it "loses the old-versus-young range history".
- **What already works and can be reused.** The finite world is itself a two-level hierarchy with measured seams (DEC-P22-02). DESIGN's "finite multi-landmass super-region" first migration step is essentially today's world.

### 3.2 Force-balanced plate physics: NO-GO (DEC-P25-04)

- **Evidence** [VERIFIED: PROJECT L176; VERIFIED-D: `.planning/phases/02.5-physical-engine-lithosphere-spike/02.5-SPIKE.md` "Go/no-go"]: no breakup by 150 Myr (largest continent 98 % of land); the continent spreads under its own weight and drowns; 97 % of plates stalled; 43.6 s per solve; creation about 1 h 55 min against a 60 min ceiling; solver pass count grows with plate count.
- **What passed**: synthetic landforms (belt, intraplate range, rift), the indenter check, two-plate contact bars; multigrid solver cut a plated solve from 150 s to 8.8 s.
- **Overlap.** DESIGN F3 (correctly uncommitted). DESIGN F2 (LaMEM/ASPECT reference runs) should start from the seven recorded revisit conditions [VERIFIED: `02.5-SPIKE.md` L1108-1115].
- **Salvage already in the engine**: `tethys-engine/src/stages/sheet/` (plate-free sheet, multigrid, GPE).

### 3.3 True 3D mantle or GPU geodynamics: PARKED

- **Evidence**: "A GPU buys about one order of magnitude; the gap is three or more"; an offline bake "gives a finite set of worlds and was not explored further" [VERIFIED: `docs/research/2026-11-28-tectonic-engine-options-findings.md` L20, L67-72].
- **Overlap.** DESIGN §6.1 "mantle surrogate" and F3. The neural-surrogate route was not considered in the record, so this is new ground, not a re-proposal.

### 3.4 Erosion coupled into the tectonic history: DEFERRED (DEC-P25-40)

- **Evidence** [VERIFIED: PROJECT L212; `.planning/research/phase-3-river-direction.md` open question 8]. Gains listed: water gaps and passes, wet and dry range sides, ridges from rock hardness, feedback on belt width. Costs listed: the history grid (4.8 km) only resolves trunk rivers so the 800/400 m pass is still needed; per-step cost unmeasured; 02.7/02.8 baselines must be re-measured; "probably needs a phase of its own".
- **Overlap.** This is DESIGN §5 and M1-M2. The record agrees with the direction. DESIGN should carry the four costs forward as explicit risks.

### 3.5 Holding eroded terrain to a tectonic body inside the erosion loop: FAILED three times

- **Evidence**: in-loop pin-back (`loop`, `loop_rebound`) missed its four bars in plans 4, 5 and 7; `post` stays [VERIFIED: `02.7-CLOSEOUT.md` "Did not pass"; STATE L384]. Cause recorded: the tectonic body stands above what uplift and erosion can hold on more than 90 % of land.
- **Overlap.** DESIGN §5.2 "account for rebound once" and "avoid double counting". The lesson is the same one: a separately computed body and an erosion model disagree. A truly coupled model avoids the pin-back; a hybrid that keeps F0 heights will hit it again.

### 3.6 Blanket background uplift for rough interiors: REJECTED (DEC-P25-22)

- **Evidence**: cratons settle near 180 m of relief per 10 km on hard rock even at 100 Myr; background rate added only +19 m [VERIFIED: `.planning/KINEMATIC-REPLAN.md` §7.3; STATE L58].
- **Overlap.** DESIGN §5.1 F1. Interior relief must come from localized processes (domes, rift inversion, reactivated belts), all of which are now on the deferred list.

### 3.7 Mantle-driven uplift as a relief source: TARGET MISSED

- **Evidence**: dynamic-topography uplift rate 3-16 m/Myr against a 50-150 target; no slab-driven high; target restated to apply only to plume domes (DEC-P25-34) [VERIFIED: `02.7-CLOSEOUT.md`; ROADMAP L538].
- **Overlap.** DESIGN §5.6 plumes. Multiple drifting plumes, age-progressive tracks and track subsidence (up to 400 m) **already exist** (DEC-P24-03, P24-05). Swell width under slow plates is 1.57x wider, as intended.

### 3.8 Streams Reflowing as channel owner: FAIL; as compatibility target: LATER (DEC-P25-31)

- **Evidence** [VERIFIED: `.planning/spikes/003-sr-interface/README.md`], SR 2.17.5:
  - No route input in the public API; networks can be built but not installed.
  - On a synthetic Y-junction, SR ignored the carved valleys (0.19 % of channel inside a valley, far fixture) and only made streams within about one 768-block watershed of an outlet.
  - Deterministic export passes; cold plate builds up to 3.0 s.
  - On a Tethys world SR is predicted to misread everything (all-zero noise router).
  - SR's terrain-mod height hooks are allow-listed to signed callers. It releases about daily; every finding is version-tied.
- **Overlap.** DESIGN §8.4 "configured flow-only" adapter and M3c. DESIGN cites 2.17.4; the spike pinned 2.17.5. A ranked six-item compatibility outlook already exists in the spike read-out. DESIGN's "contact the maintainer" matches outlook item 6, which the owner has not actioned.

### 3.9 Explicit climate-to-biome mapping table: REJECTED (DEC-P2-03)

- **Evidence**: the standard multi-noise source with a custom sampler brings modded biomes "with no per-biome table, no custom BiomeSource and no mixin"; a custom `BiomeSource` bypasses Lithostitched and TerraBlender hooks [VERIFIED: PROJECT L141].
- **Overlap.** DESIGN §8.3 data-driven habitat-to-biome mapping. It can coexist only as an override layer; replacing the multi-noise route would break the passing spike.

### 3.10 Learned or example-based terrain amplification: EXCLUDED (DEC-A18)

- **Evidence**: [VERIFIED: `docs/research/2026-11-28-sub-cell-relief-findings.md` L20, L60]. Reason recorded is the data policy, plus "weak flow consistency".
- **Overlap.** DESIGN §7.2 Experimental B (conditional diffusion) and §6.3.1. Needs an explicit owner reversal of DEC-A18.

### 3.11 Smaller items

| Tried | Outcome and evidence | DESIGN overlap |
|---|---|---|
| Fold texture as a height term | Owner: "miniature fold texture on ranges weird"; ridges should come from erosion and rock hardness (DEC-P25-39). Turned off in the trimmed plan. | §7.2 Baseline A must not re-add stamped ridges. |
| Analytical steady-state stream power (Steer 2021, Tzathas 2024) | Rejected for the preview: needs n = 1 and constant uplift [VERIFIED-D: uplift-budget findings L143-145]. | §5.2 solver choice. |
| Droplet erosion | "Wrong model" [VERIFIED-D: `docs/research/2026-11-17-resources-crates-and-datasets.md` L127]. | Refinement options. |
| FTF chord rivers and staircase water table; per-cell stream planning | Rejected [VERIFIED-D: `.planning/research/river-approaches-ftf-portolan.md` L216-220]. | §8.4. |
| Collision weld; several dispersal, late-motion and cut options | Built, off or behind switches; each with a measured reason [VERIFIED-D: 02.6 read-outs]. | F1 inherits the kinematic rules. |
| Numeric layout bars (sea gap, spread, breakup) | Never met; dropped for a by-eye gate, 36 of 42 fresh worlds approved [VERIFIED-D: `02.6-CLOSE.md`]. | §9: do not assume numeric gates alone will hold. |
| Foreland fold-thrust step, island-arc ridges, mid-size islands, domes, rift inversion, old-margin shoulders | Moved to the post-POC deferred list on 12-10 (DEC-P25-41). Arc chains today are 5 % above sea. | §5.1, §5.6: all still unbuilt. |

---

## 4. Prior research to build on

### 4.1 In-repo research files

| File | Content |
|---|---|
| `docs/research/2026-11-17-rust-world-engine-findings.md`, `-search.md` | Candidate engines; none adoptable whole; licence table |
| `docs/research/2026-11-17-resources-crates-and-datasets.md` | Crate adopt-list; dataset list and licences |
| `docs/research/2026-11-18-tectonic-base-findings.md`, `-search.md` | Cortial 2019 as the tectonic model; isostasy and flexure numbers |
| `docs/research/2026-11-18-undiscovered-worlds-assessment.md` | Climate and refinement ideas; GPL-3, ideas only |
| `docs/research/2026-11-28-tectonic-engine-options-findings.md` | Five engine options; why 3D and GPU are parked |
| `docs/research/2026-11-28-physical-engine-decisions.md` | Decisions and four "still open" questions (erosion in the history is the first) |
| `docs/research/2026-11-28-intraplate-uplift-findings.md`, `-mantle-swell-and-hotspot-targets.md` | Swell and hotspot targets |
| `docs/research/2026-11-28-sub-cell-relief-findings.md` | Hillslope laws, Dendry, Schott 2024, learned amplification excluded |
| `.planning/research/2026-12-02-uplift-budget-findings.md` | Uplift rate classes, relief cap, K by rock, rebound, rift flanks |
| `.planning/research/phase-3-erosion-sources.md` | Phase 3 sources, SR interface investigation, river comparison protocol |
| `.planning/research/phase-3-simulated-rivers.md` | Solver form, grid and time estimates, lake water balance |
| `.planning/research/phase-3-river-direction.md` | DEC-P25-32 pipeline and eight open questions |
| `.planning/research/river-approaches-ftf-portolan.md`, `portolan-approach-notes.md` | How FTF, the owner's FTF fork, Portolan and SR build rivers |
| `.planning/research/finite-world-generation-memory.md`, `-speed.md` | Memory and speed work |
| `.planning/phases/02.8-interiors-foothills-islands/02.8-RESEARCH.md` (70 KB), `02.2-*RESEARCH*.md`, `02.4-RESEARCH.md`, `02.5-RESEARCH.md` | Phase research; **not read in this audit** |
| `docs/research/papers/README.md` | One git-ignored PDF (Cortial 2019) |

### 4.2 Sources already catalogued [VERIFIED-D; full table in the delegated digest]

- **Incision and LEM**: Braun and Willett 2013 (adopted solver); Lague 2014; Campforts and Govers 2015; Whipple and Tucker 1999; Harel 2016; Yuan 2019; Shobe 2017 (SPACE); Hergarten 2021; Steer 2021; Tzathas 2024.
- **Lakes and routing**: Barnes 2014 (priority flood); Barnes 2021 (fill-spill-merge); Cordonnier, Bovy and Braun 2019; Pelletier 2010; Eilander 2021.
- **Graphics terrain**: Cordonnier 2016, 2018, 2023 (glacial); Cortial 2019; Génevaux 2013; **Dendry 2019**; **Schott 2023 and 2024**; Grenier 2024; Paris 2019.
- **Hillslopes and channels**: Roering 1999, 2007; Perron 2009; Montgomery and Brandon 2002; Clubb 2014, 2022; Leopold and Maddock; others.
- **Tectonics**: Hager and O'Connell 1978; England and McKenzie 1982/83; McKenzie 1978; Stein and Stein 1992; Davis, Suppe and Dahlen 1983; Whipple and Meade 2004; Royden and Husson 2006; Coltice 2019; Räss 2022.
- **Climate**: Smith and Barstad 2004 (orographic rain by FFT).
- **Software**: oxscape, fastlem, Landlab, Veloren, fastscapelib, Badlands, goSPL, WhiteboxTools, RichDEM, WorldEngine, Undiscovered Worlds, Driftworld, Tectonics.js, Tectonic Explorer, GPlates, Portolan, FreeTerraForged, Streams Reflowing, MultiScaleErosion, geotransport, Meanderpy.
- **Datasets**: HydroSHEDS, Copernicus DEM, USGS 3DEP, GEBCO, Natural Earth, GLiM, Köppen-Geiger, HyG, MERIT Hydro, NHDPlus HR, SWOT.

**DESIGN §12 references already in the record**: Dendry, Schott 2024, Fastscapelib, goSPL, Badlands, HydroSHEDS, 3DEP, GEBCO, Copernicus DEM, GPlates.
**DESIGN references new to the record** [VERIFIED-D: "not found"]: PhysicsNeMo, FNO/PINO, MeshGraphNet, LaMEM, ASPECT, the LaMEM-FastScape coupling paper, Yuan et al. 2024, InfiniteDiffusion (Goslin 2026), pyDeltaRCM, ERA5, EarthByte, Global Mangrove Watch, GLIMS. Also absent: any coastal process model, glacier model design, evaporite or solute model, neural surrogates.

### 4.3 Existing Phase 3+ plans against DESIGN §5

| Topic | Recorded plan | DESIGN §5 |
|---|---|---|
| Incision | `E = K A^m S^n`, m 0.5, n 1, implicit; K_ref about 1/Myr x rock multiplier; 50 steps over 10 Myr in the preview | `K Q^m S^n`; same family; uses discharge, not area |
| Grid | Erode at 800 m (37.7 M cells), refine at 400 m per region; estimated +4 to +34 min single-thread, extrapolated, not timed | 128² or 256² synthetic basin first; no world-scale plan |
| Hillslope | Diffusion plus thermal collapse | Signed hillslope flux |
| Lakes | Priority flood, fill-spill-merge; bed, surface and spill kept as three numbers; closed basins allowed | Same, plus depression hierarchy kept through time |
| Closed-basin water | `R·area + inflow − e·L(h) − spill`; needs Phase 4 climate; playas post-POC | Full water and solute budgets (§5.4.1): far beyond the record |
| Routing updates | Open question 7: is re-routing after erosion needed? | Re-route every substep |
| Sediment | First solver only tracks sediment leaving; deposition, fans, deltas later (WAT-06, Phase 4) | Conservative source-to-sink from M2 |
| Rebound | "Belongs inside the erosion loop... about 0.8 of the eroded load, spread sideways by flexure" | §5.3 flexural response once per macrostep |
| Climate | Smith and Barstad orographic rain; uniform runoff until Phase 4; riparian humidity band | Latitude, lapse rate, orographic transport; iterated with topography |
| Glaciers | WAT-07 glacial carving, Phase 4; sources named, no design | Separate flux operator; no design either |
| Coasts | Coast *typing* per stretch (tectonic setting, sediment, wave exposure), beaches by type (Phase 4/5) | Process-based coastal operator (§5.7): new |
| Deltas | Out of scope for now | In scope, multi-receiver distributaries |
| Validation | Leak checker; 0 leaking rivers; water never rises downstream; region-edge agreement | Same checks plus mass budgets |
| Time model | One 10 Myr interval ending at present, epochs stored (3-5) | Full history with macrosteps of 10⁴-10⁵ yr |

**Net**: DESIGN §5.2 and §5.4 restate the recorded Phase 3 plan. The new elements are (a) running it through the whole history, (b) sediment conservation, (c) solute chemistry, (d) coastal and marine operators.

---

## 5. Recorded quantitative baselines and acceptance criteria

All recorded by the project; not reproduced.

### 5.1 World geometry (current defaults)

- 196,608 blocks playable (4,915 km); wrapped domain 294,912 blocks; tectonic cell 4.8 km (1,536² cells); broad cell 800 m (6,144² in the square); region cell 400 m; region = 768-cell core + 256-cell margin [VERIFIED: PROJECT DEC-P22-01/02; `CREATION-TIME.md`].
- 25 m/block horizontal, 5 m/block vertical, y -512..2031, sea level y 64 [VERIFIED: code lines above].

### 5.2 The 12-seed baseline (seeds 7401-7412, `--preset breathe`)

Files: `.planning/phases/02.7-thin-sheet-belts/02.7-CLOSEOUT.md`; `.planning/phases/02.8-interiors-foothills-islands/02.8-BASELINE.md`, `baseline/*.csv`; `02.8-LAND-HEIGHT.md`; `02.8-TRIAL-7401.md`, `-SPARE.md`, `-WALLS.md`.

| Measure | Recorded value |
|---|---|
| Median land height, uneroded / after 10 Myr preview | 1,265 / 1,288 m (range 1,036-1,617) |
| Land below 500 m / below 1,000 m | 19.4 % / 41.3 % (record's Earth figures: about 56 % / 75 %) |
| Land above 3 km after erosion | 14.5 % median, 7.5-23.0 %; band 5-15 % met on 7 of 12 |
| Block scale: land rising at most 1 block per 16 | 56 % (50-63 %); cratons 69 % |
| Young belt fronts | +500 m about 2 km inside the belt ("walls") |
| Young long belts with a pass at most half the crest | 59 %; 6 % have no land crossing |
| Island-arc chains above sea | 5 % of chain length; longest run 5.5 km |
| Offshore mid-size islands per world | 4 (median) |
| Per world: creation / wall / peak memory | 637-857 s at 3 concurrent / 919-1,483 s / 6.5-7.4 GiB |
| Command | `tethys report --world --seed S --preset breathe --out <cache> --preview-out <dir> --blocks-out <dir>` |

**Targets set (DEC-P25-34, P25-35; "provisional Earth-like guides, not hard gates", DEC-P25-37)** [VERIFIED: PROJECT; ROADMAP L541, L552]:
- Lowland: median of 12 worlds at least 45 % below 500 m, 65 % below 1,000 m, median height at most 600 m.
- Land above 3 km: 5-15 %.
- Passes: at least one pass at most half the crest per 300 km of belt.
- Arcs: at least 30 % of each chain above sea, one 300 km run per world.
- Belt bodies 2-4 km.
- Sink trial result (`m0x20t25`): 12-world median 670 m, 41.0 % / 61.3 %, above 3 km 5.7-11.1 %.

### 5.3 Other seed sets

- Tuning seeds: 1, 2, 2444543505858278042. The record notes they are "optimistic on the guard and motion" [VERIFIED: STATE L69].
- Fresh surveys: 7001-7018, 7101-7112, 7201-7212 (hold-out), 7302, 7104.
- **[PROPOSAL]** Use 7401-7412 as the legacy control and a new unseen range as hold-out, per the record's own warning.

### 5.4 Performance

| Item | Recorded value | File |
|---|---|---|
| Creation budget | Ceiling 60 min, target 12-20 min | PROJECT DEC-P25-03 |
| Creation measured (12-07) | 580.8-601.6 s; peak 6.3-6.75 GiB; history 67 %, sheet body 21 %, cut 9 % | `.planning/CREATION-TIME.md` [VERIFIED-D] |
| Land region build | about 1.5 s each; about 210 per world; about 7.4 MB each | `02.8-BASELINE.md` [VERIFIED] |
| Disk per world | about 2.4 GB | `KINEMATIC-REPLAN.md` §4 [VERIFIED] |
| Erosion preview | 12.7-14.2 s per run at 3.2 km, 4 workers | STATE L58 [VERIFIED] |
| Phase 3 estimate | +4 to +34 min at 800 m; 18 min-4.8 h at 400 m whole-world (extrapolated) | `CREATION-TIME.md` [VERIFIED-D] |
| In-game | Reopen from sidecar 0.4 s / 1.6 s; first chunk in an unbuilt region 942 ms; built-chunk read about 5-6 µs | STATE L307; `finite-world-generation-speed.md` [VERIFIED-D] |
| Concurrency | 4 concurrent worlds fastest; 6 swapped heavily; 8 failed | STATE L37 [VERIFIED] |
| Memory work | 7.48 GB → 3.81 GB with 1 region worker, byte-identical | `finite-world-generation-memory.md` [VERIFIED-D] |
| DH LOD | about 208 tiles/s from Rust vs about 18 (DH surface) | spike 001 README [VERIFIED-D] |
| 393,216-block world | 2,763 s, 7.8 GB, 6.0 GB disk | `02.2-SURVEY.md` [VERIFIED-D] |

### 5.5 Gates and counted checks

- Full gate on the pinned toolchain (rustc 1.98.1): `scripts/gate.sh all <BASE_REF>` = versions, fmt, clippy `-D warnings`, workspace tests, byte pins, ENG-08 [VERIFIED: `scripts/gate.sh` header].
- Last recorded results: 834 passed / 0 failed / 44 ignored on `5349833`; 816 / 0 / 44 at the 02.7 close-out [VERIFIED: STATE L7; `02.7-CLOSEOUT.md`].
- ENG-08: 54 per-tile manifest lines equal the 02.4 base; 98 of 98 world lines.
- Seam statistic: 2-3 of about 300-330 region edges over the bar, excess at most 5.6 m.
- POC counted checks: 0 leaking rivers; every river ends at sea or a lake; byte-identical in any order; time and memory recorded [VERIFIED: PROJECT L50-55].
- Five judging rules for flyovers: horizon, walls not spikes, routes exist, reads from the air, room to breathe [VERIFIED: `KINEMATIC-REPLAN.md` §2].
- Open defects: 27 code-review findings from 01.2 (0 critical); `WINDOWS.md` ledger with 1 open entry [VERIFIED: STATE L383; VERIFIED-D].

---

## 6. Process conventions

| Convention | Evidence | Migration note [PROPOSAL] |
|---|---|---|
| GSD planning system: PROJECT / REQUIREMENTS / ROADMAP / STATE, per-phase CONTEXT, RESEARCH, PLAN, SUMMARY, VERIFICATION; `config.json` | [VERIFIED: `.planning/config.json`, `state.json`] | DESIGN says "track decisions as ADRs and avoid replacing the current planning system until inspected". The DEC-register already is the ADR log; extend it, do not fork it. |
| Phases 02.1 and 02.2 used Compound Engineering plans in `docs/plans/` | [VERIFIED: STATE L92] | Two plan locations already exist. |
| Decision ids `DEC-…` with status Decided / Assumed / Deferred / Rejected | PROJECT L111 | New decisions that reverse old ones should cite the old id. |
| VISION-REGISTER: every v0.1 vision item with a scope status; promotion only by explicit decision | [VERIFIED-D] | The new VISION needs the same treatment or the register is orphaned. |
| Owner-review stop after every plan ("waiting for the user"); read-out file per plan | STATE L31-79 | Matches DESIGN's review loop. |
| Measure-only plan before any change; before/after on the same seeds | DEC-P25-06 | Matches DESIGN M0. |
| Flyover (viewer sheets) and in-game walk as the human gates | DEC-P25-06; DEC-P25-39 | The in-game look has overturned viewer-approved work twice. Get to in-game early. |
| Pinned toolchain gate; fail loudly on any other | `scripts/gate.sh` | Keep. |
| Byte pins and world keys: any default change moves keys behind a named world-only setting; legacy stays bit-for-bit | `02.7-CLOSEOUT.md` | A new backend must not move existing pins. |
| Creation-time ledger: append rows, never rewrite | `CREATION-TIME.md` header | Extend with new backend rows. |
| Deferred Items table in STATE as the stop rule against scope creep | DEC-P25-41 | The new vision is, by this rule, a deferred-list item until the owner promotes it. |
| Standing rules: no PR before owner review, never merge, commits name only their own paths | [VERIFIED: `02.3-CONTEXT.md` L88] | Also says "no worktrees", but 02.8 plan 2 ran in its own worktree (DEC-P25-28): an inconsistency. |
| Two agents (Codex and Claude) share the working tree | DEC-P25-24 | Check `git status` before gates and commits. |
| Third-party code is run only after owner approval; jars git-ignored; new crates confirmed at plan time | PROJECT L106; DEC-P25-28 | PyTorch, PhysicsNeMo, ONNX Runtime, Zarr are all unapproved dependencies. |
| Honest read-outs: errors and unverified sources are stated in the record | `02.8-BASELINE.md` "My error"; source tags | Keep the evidence-tag habit. |

---

## 7. Open questions

### 7.1 Unresolved in the record

1. **Lateral scale factor.** The scale trial (`02.8-TRIAL-SCALE.md`, S = 1-4) is named but the file does not exist [VERIFIED: no such file]. 02.8 plans 5, 3, 4 and 8 are unfinished.
2. **Phase 3 open questions 1-8** (resolution, duration and K, river density, pools vs smooth, lakes before climate, deltas, re-routing, erosion in the history) [VERIFIED: `phase-3-river-direction.md`].
3. **Open human gates**: 02.3-07 in-game checks (relief cap at block scale, routes over steep belts); Phase 2 client-join check 3; 02.1 criterion 13 walk; FWG-03, FWG-10.
4. **02.4 leftovers**: no slab-driven highs; subduction reads nominal, not realised, plate motion; `swell_at` noise keep-or-remove.
5. **Land stands too high** and over-tall plateaus on about a quarter of worlds; sink settings "re-tuned once Phase 3 erosion exists".
6. **`--preset breathe` is still a preset**, not the code default. `history.contact` defaults to `legacy`. "The current engine" is therefore ambiguous: which configuration is the legacy baseline?
7. **BIO-02** (climate into the noise router) blocks SR, structures and `/locate biome`. TerraBlender-region mods untested.
8. **Homing-plate rotation** (DEC-P21-08), equal-age trench tie, firm-collision share 65-70 %.
9. **SR**: author not contacted; test 6b not run; harness and jar kept.
10. **Record hygiene**: `state.json` lists stale phase names and dates (11-29); STATE frontmatter stops at DEC-P25-34 while git reaches DEC-P25-41; REQUIREMENTS COL-03 and README say y 1024 and 50 m/block; ROADMAP Phases 3-6 still describe "one continent" and "4k/8k/16k".
11. **Performance target** was to be set "after Phase 3" (DEC-08). Never set beyond the creation ceiling.
12. **VISION-REGISTER** holds about 317 undecided items and Q01-Q24 [VERIFIED-D, delegated tally].

### 7.2 Questions for the owner raised by old record vs new vision

1. **Infinite vs finite.** On 2026-11-24 you chose one finite world over "an infinite world built from overlapping regional simulations". The new vision reverses that. Is DEC-P22-01 superseded, and is the DEC-02 seam and basin-termination objection considered answered by parent catchment graphs, or must a prototype prove it first?
2. **How do plates exist in an infinite world?** The finite world was adopted so plates could "rift, drift and collide across the whole domain". Are per-macroregion wrapped histories acceptable (each macroregion roughly today's world), with only ocean between them at first?
3. **Finish the POC or stop it?** DEC-P25-41 (same day as the new vision) says the POC gives "a solid, clean baseline" and revisiting tectonics *after* the POC is welcome. Do 02.8's remaining plans and Phases 3-6 finish first, or does the new M0-M3 replace them? Phase 3 and DESIGN M1 are largely the same work.
4. **Which configuration is "legacy"?** Kinematic (pre-02.4), Physical-legacy, or `--preset breathe` with the 02.8 sink? Should `breathe` become the code default before baselining?
5. **DEC-A18 and learned models.** Real datasets were "never inputs". Training surrogates or diffusion on DEMs reverses that and the earlier exclusion of learned amplification. Do you reverse DEC-A18, and for which uses (training only, never shipped data)?
6. **Licences for reference solvers.** Is running GPL or LGPL code (fastscapelib, goSPL, Badlands, ASPECT, LaMEM) offline to generate training trajectories acceptable, given "GPL-3 projects are algorithm references only"? Who owns the redistribution question for trained weights under an All Rights Reserved repo?
7. **Scale.** The record's answer to "too wide" is a single lateral factor inside the simulation (DEC-P25-39). The new design adds a topology-aware warp after it. One, the other, or both? Is 25 m/block horizontal and 5 m/block vertical still the starting point? VISION's 400-1,500 blocks of relief conflicts with the 300-blocks-per-400 relief cap.
8. **Creation budget for an infinite world.** Does the 60 min ceiling / 12-20 min target apply per macroregion? What wait is acceptable when a player sails into an unprepared one?
9. **Biome route.** Keep the multi-noise route that passed BIO-01 as primary, with the data-driven habitat mapping only as an override? (The record rejected an explicit mapping table.)
10. **LOD target.** Distant Horizons already works via the add-on; Voxy has no generator API on this stack. Is DH the priority, with Voxy as research?
11. **SR.** Contact the author now (outlook item 6)? Run test 6b before or after BIO-02?
12. **Scope reversals to confirm**: deltas, salt flats and evaporites, islands and arcs, coasts and beaches were deferred post-POC between 12-08 and 12-10. The new vision makes them core. Confirm the reversal and its order.
13. **Planning system.** Extend the DEC-register and VISION-REGISTER to cover the new vision, or start a new record? Does the new work stay on `feat/kinematic-engine` or branch?
14. **Hardware reference.** Recorded timings are from an M2 Max. Which machine is the reference for new baselines (this Linux box, the 4080 machine, the Mac)?

---

## 8. Coverage and limits of this audit

- **Read in full by me**: VISION.md, DESIGN.md, STATE.md, PROJECT.md (decision rows for 26 load-bearing ids in full; the rest at 420 characters), KINEMATIC-REPLAN.md, spike 003 README, spikes MANIFEST, 02.7-CLOSEOUT.md, phase-3-river-direction.md, ROADMAP 02.8 and Phases 3-6, 02.8-BASELINE (summary, run table, targets, decisions), `state.json`, `config.json` (head), `scripts/gate.sh` header, `git log` (latest 70 and date histogram).
- **Read by delegated readers** (three digests): all of `.planning/research/` and `docs/research/`; phases 02.4, 02.5, 02.6 read-outs; original vision, brainstorms, REQUIREMENTS, INGEST-CONFLICTS, WINDOWS, CREATION-TIME, intel, spikes 001/002, finite-world plan, VISION-REGISTER (skimmed), 02.2/02.3 key files.
- **Not read**: phase PLAN and SUMMARY files in bulk; `02.8-RESEARCH.md`, `02.2-RESEARCH.md`, `02.4-RESEARCH.md`, `02.5-RESEARCH.md`; phases 01, 01.1, 01.2 internals; `docs/reviews/2026-11-19-rust-review.md`; `docs/plans/2026-11-22-...terrain-quality...`; `.planning/intel/decisions.md` (PROJECT says ids match); the parked `spike/02.5-plate-physics` branch; most of the 734 commit messages.
- Code was checked only for four defaults (`params.rs:67`, `column.rs:17, 40-45`, module file listings). Code architecture is another report's job.
