# Tethys Studio — Minimal Vertical Slice

**Phase 0 · research and proposal only · 2026-12-10**

Companions: `rendering-architecture-evaluation.md` (*eval*) and `studio-architecture-proposal.md`
(*arch*). This document specifies the first thing to build and how to decide whether the rendering
stack was the right choice. It contains no production code and changes no repository file.

Claim labels: **[VERIFIED: source]**, **[ASSUMPTION]**, **[PROPOSAL]**. Numbers marked *arithmetic*
are derived from cited constants, not measured. Every acceptance threshold is a proposal for the
owner to adjust; none is a claim about current performance.

---

## 1. The slice, as the owner stated it

> Select a seed → continental view → zoom seamlessly into a valley → enter first-person → explore
> block-scale terrain generated directly by Tethys, without launching Minecraft.

One sentence of scope: **one world, one camera, one continuous zoom from the whole world to a
standing player, on real engine data, scriptable by an agent and runnable without a window.**

### In scope

| # | Capability |
|---|---|
| 1 | Open a world by seed: reuse a cached world instantly; for a new seed show creation progress and display the overview as soon as the broad pass exists |
| 2 | 3D continental view of the whole finite world with sea, lighting, distance haze and a scale bar |
| 3 | Continuous zoom and fly, mouse and keyboard, from whole-world framing to ground level, with streamed LOD and no holes |
| 4 | Two surfaces from the same tiles: smooth (metres) and blocky (what the game builds), with an *auto* mode that goes blocky near the camera |
| 5 | A minimal "find me a valley" query and fly-to |
| 6 | First-person walking, sprinting, jumping and flying on the block terrain with Minecraft movement constants |
| 7 | Probe: the block under the crosshair, with its column and every layer value |
| 8 | One overlay at a time from the layer registry, draped on the terrain, with its legend |
| 9 | Agent control over loopback JSON-RPC: open, camera, wait-idle, screenshot, probe, metrics, scripted path |
| 10 | Headless mode on Linux and macOS producing the same captures as the windowed app |
| 11 | Sampler conformance test against the engine and the JNI bridge |

### Out of scope for the slice (deferred, see §10)

Swimming and boating; timeline playback; live parameter editing beyond display settings;
side-by-side comparison; fence and clip-plane sections; the full feature catalogue; shadows,
vegetation, clouds; MCP adapter; disk tile cache; multi-world or infinite-world addressing;
Windows beyond a smoke run.

---

## 2. What the engine can supply today, and therefore what is shown

| Needed | Available now | Source |
|---|---|---|
| Whole-world heights at 800 m | broad pass, in memory after open | **[VERIFIED: tethys-engine/src/world/files.rs:123; tethys-engine/src/params.rs:712 (32-block broad cell)]** |
| Regional heights at 400 m | region cores, built in the background nearest the focus first | **[VERIFIED: tethys-engine/src/world/session.rs:11-18; files.rs:233]** |
| Block columns at 1, 2, 4, 8, 16 blocks | `fill_lod_tile(origin, lod ≤ 4)`: 32×32 columns of surface y, water y, material, never waits | **[VERIFIED: session.rs:70-76, 509-560]** |
| Exact block columns | `fill_chunk`, `column` (wait for the region) | **[VERIFIED: session.rs:431-468]** |
| Per-block layer values | `read_world_cell` | **[VERIFIED: tethys-render/src/cell.rs:169]** |
| Overlay layers per world stage | `WorldStage::layers`, region and broad layer loaders | **[VERIFIED: tethys-render/src/world.rs:36-60; files.rs:132, 239]** |
| Creation progress | five named stages with events | **[VERIFIED: tethys-viewer/src/world.rs:40-64]** |

So the slice shows: **terrain height, sea at sea level, three cap materials (soil, sand, gravel),
elevation colouring, lighting, and any existing world layer as an overlay.**

It does **not** show rivers, lakes above sea level, biomes, strata, vegetation or sub-cell relief,
because the engine does not produce them yet **[VERIFIED: tethys-engine/src/column.rs:92-99
(three materials); tethys-engine/src/world/sample.rs:308-344 (bilinear over 400 m cells);
README.md:35-36]**. Two things follow and should be expected by the owner:

- **Block-scale terrain will look like smooth ramps.** A block's height is a bilinear blend of four
  400 m cells, so within a cell the ground is a tilted plane cut into steps. The roadmap already
  records this finding ("57–63 % of land rises at most 1 block per 16"
  **[VERIFIED: .planning/ROADMAP.md:644]**). Studio making that visible at walking scale, in seconds
  and without Minecraft, is the purpose of the slice, not a defect of it.
- **"Valley" means a geometric valley**: low ground with high relief around it, found from heights.

### No engine changes are required

Tile side is 96 samples (*arch* §5.1) and 96 = 3 × 32, so one Studio tile at levels 0–4 is exactly
nine `fill_lod_tile` calls with `lod = level`. Levels 4 and above for the smooth surface come from
region and broad heights through the same readers the current viewer uses
**[VERIFIED: tethys-viewer/src/world.rs:865-888]**. The GPU's bilinear filtering of a level-4 height
texture reproduces the engine's own interpolant (`height_at` is bilinear
**[VERIFIED: sample.rs:308-318]**), so the smooth surface needs no data below level 4 today.
The `WorldSampler` trait (*arch* §4) is introduced in the slice as a thin wrapper over these calls.

---

## 3. Scale and precision the slice must handle

All figures are arithmetic from the cited constants.

| Quantity | Value | From |
|---|---|---|
| Default world width | 196,608 blocks = 4,915 km simulated at 25 m per block | params.rs:203, 707 |
| Block columns in the world | 196,608² ≈ 3.9 × 10¹⁰ | — |
| Bytes to hold every column (5 B each) | ≈ 193 GB, so columns must be streamed, never held | *arch* §5.3 |
| Whole-world heights at 400 m | 12,288² × 4 B ≈ 604 MB | params.rs:201 |
| Whole-world heights at 800 m | 6,144² × 4 B ≈ 151 MB | params.rs:712 |
| Zoom range, whole world to one block | 2 × 10⁵ : 1 (5.3 orders of magnitude); to 1 cm, 7.3 orders | — |
| `f32` spacing at coordinate 196,608 | 2⁻⁶ = 1.6 cm (24-bit significand, value in [2¹⁷, 2¹⁸)) | — |

A 1.6 cm position grid at the far corner of the world is visible as jitter from a first-person
camera 1.62 blocks above ground, and it becomes metres at Minecraft's coordinate limits. The slice
therefore keeps positions in `f64`/`i64` on the CPU and sends the GPU only offsets from a per-frame
origin near the camera (*arch* §11). It also uses a reversed-Z depth buffer with a near plane of
0.1 block, because the visible depth range runs from under a metre to hundreds of kilometres
(*eval* §2.1).

---

## 4. LOD scheme for the slice

**[PROPOSAL]** A CDLOD-style quadtree over the tile pyramid (*eval* §2.2 gives the alternatives and
why this one fits tiled, partially-available data best).

- **Selection.** Starting from the coarsest tiles, a tile is split while its sample spacing projects
  to more than a target of about 3 pixels at the tile's nearest point; otherwise it is drawn.
  At 1080 px height and 60° vertical field of view one block subtends one pixel at about 935 blocks
  (*arithmetic: 1080 / (2 tan 30°)*), so level *L* is used out to roughly 312 × 2^L blocks.
- **Budget.** That is about 42 tiles per level around the camera before culling
  (*arithmetic: (2 × 312 / 96)²*), about 500 across 12 levels, and roughly a third of those inside
  the view frustum.
- **Continuity.** Vertices morph toward the parent level over the outer 30 % of each level's range,
  so there is no instant change of shape. Tiles overlap by their one-sample apron and carry skirts,
  so neighbouring levels never show a gap.
- **Missing data.** A tile is drawn only when it is on the GPU; until then its parent covers it.
  The coarsest level is loaded before the first frame, so there is always something to draw.
- **Provisional data.** Tiles built before their region is finished are flagged, drawn, and replaced
  with a short cross-fade when the region completes (*arch* §5.4).

**Surfaces.**

| Mode | Levels 0–3 | Levels 4+ |
|---|---|---|
| Smooth | shared grid mesh displaced by the level-4 height texture | shared grid mesh displaced by the tile's height texture |
| Blocky | column tiles: a top face per column and side faces down to each lower neighbour, block size 2^level | the same, from region or broad heights passed through the column rule |
| Auto (default) | blocky | smooth, with a dithered blend band where the two meet |

The blocky far field is the column idea Distant Horizons uses (*eval* §2.3), which the repository
already feeds from the same engine calls **[VERIFIED: tethys-mod/src/dh/java/dev/tethys/dh/RustLodGenerator.java:32, 246, 310]**.

**Size of a blocky tile** *(arithmetic, worst case)*: 9,216 top faces plus at most 2 × 9,216 side
faces = 27,648 quads. At 8 bytes per quad as a packed instance that is 221 KB; typical terrain is
far below the worst case because most neighbouring columns differ by 0 or 1 block
**[VERIFIED: .planning/ROADMAP.md:644]**.

**What is deliberately not used in the slice:** GPU tessellation, mesh shaders, multi-draw-indirect
with count (not available on Metal, *eval* §3.1), virtual texturing, ray-marched voxels.

---

## 5. Data path and threading

```mermaid
flowchart LR
  UI[UI / agent command] --> CAM[Camera f64]
  CAM --> SEL[LOD selection]
  SEL -->|wanted tiles + priority| Q[Job queue]
  Q --> W1[Tile workers x N]
  W1 -->|levels 0-4: 9 x fill_lod_tile| OW[OpenWorld]
  W1 -->|levels 4+: region / broad heights| WF[WorldFiles]
  OW --> RB[Region builder x 2, engine-owned]
  CAM -->|set_foci| OW
  W1 --> TC[CPU tile cache, LRU]
  TC --> MESH[Mesher: grid heights or column quads]
  MESH --> UP[GPU upload, per-frame byte cap]
  UP --> DRAW[Draw to offscreen colour + depth]
  DRAW --> WINDOW[Window via egui] 
  DRAW --> READ[Readback -> PNG + JSON sidecar]
  RB -->|region Done| Q
```

| Thread | Work | Count |
|---|---|---|
| Main | input, command bus, LOD selection, draw submission, panels | 1 |
| Tile workers | sampling and meshing; check a cancel flag between rows | cores − 3 **[PROPOSAL]** |
| Engine region builders | unchanged | 2 **[VERIFIED: session.rs:91]** |
| RPC | accept loop; forwards commands to the main thread and awaits results | 1 |

The same offscreen colour-and-depth target is used whether or not a window exists; the window only
displays that texture. Windowed and headless captures therefore come from identical code
(*eval* §3.1 for feasibility in the recommended stack).

**Tile formats** are those of *arch* §5.3: `Height` (f32 metres, 98², with min/max and `exact`),
`Columns` (i16, i16, u8, 98²) and `Colour` (RGBA8, 96², made by `tethys-render`). In the slice they
live in memory only; the disk cache is deferred.

---

## 6. Milestones

Each ends in something the owner can run and an agent can check. Durations are relative effort
estimates **[ASSUMPTION]**, in ideal working days for the recommended stack, to be replaced by the
bake-off's measurements.

| # | Milestone | Demonstrates | Effort |
|---|---|---|---|
| **S0** | **Bake-off spike** (§8) | which frontend to build on, with numbers | 2–3 days per candidate |
| **S1** | **Core skeleton + conformance.** `WorldSampler` over `OpenWorld`; tile keys; in-memory cache; job queue; golden-chunk hashing | `cargo test` shows 0 differences between Studio tiles, `fill_chunk` and the JNI call on the golden set | 3 |
| **S2** | **Seed to continent.** Open or create a world; overview from the broad pass as a lit 3D surface with sea and haze; orbit camera; RPC `world.open`, `camera.set`, `capture.screenshot`; headless flag | a script opens seed 42 and saves a continental PNG, with and without a window | 4 |
| **S3** | **Seamless zoom.** Quadtree selection, morphing, skirts, streaming of levels 4–11, provisional-to-exact refresh, floating origin, reversed-Z; valley query and fly-to; metrics | a scripted 20-second zoom from whole world to 50 blocks above a valley with zero hole pixels | 6 |
| **S4** | **Block scale.** Levels 0–3 from `fill_lod_tile`; column mesher; smooth/blocky/auto; crosshair probe; one overlay with legend | at ground level the blocky surface matches probe values block for block | 5 |
| **S5** | **First person.** Fixed-tick walk, sprint, jump, fly; AABB collision against column tiles; `player.spawn`, `player.input` | a scripted 1,000-block walk takes the predicted number of ticks | 3 |
| **S6** | **Agent flight and baselines.** One fixture script runs the whole owner scenario; data and image baselines; runs on Linux and macOS headless | the acceptance table in §7 is produced by one command | 3 |

S1 can start before S0 finishes because it is frontend-independent.

---

## 7. Acceptance criteria

All thresholds **[PROPOSAL]**. "RTX" is the Linux/Windows RTX 4080 SUPER machine; "M2" is the
Apple M2 Max. Frame-time criteria apply to real GPUs only, never to a software rasteriser in CI.

### 7.1 Experience

| Criterion | Threshold | How measured |
|---|---|---|
| Time to first terrain, cached world | ≤ 3 s from `world.open` to a complete continental frame | metrics timestamp |
| Time to first terrain, new seed | overview within 5 s of the broad pass finishing; progress shown throughout | metrics timestamp; creation itself is the engine's 12–20 min target **[VERIFIED: .planning/PROJECT.md:175]** |
| Frame time, steady flight | p95 ≤ 16.7 ms at 1920×1080 on RTX and at native panel resolution on M2 | `metrics.get` over the fixture path |
| Frame time while streaming | p99 ≤ 33 ms | same |
| Detail arrival | after the camera stops over built regions, all visible tiles exact within 2 s | `studio.wait_idle` duration |
| Zoom continuity | 0 hole pixels (clear colour is a sentinel never used by terrain) on every frame of the scripted zoom; selector's reported screen-space error ≤ 3 px; no un-morphed level change | per-frame capture scan + metrics |
| Precision | at block (196,000, 196,000) a stationary first-person camera shows 0 px frame-to-frame difference; the same test passes at a synthetic origin offset of 30,000,000 blocks | two consecutive captures compared |
| Memory | process RSS ≤ 4 GiB; GPU allocation ≤ 2 GiB; both reported, both enforced by eviction | metrics peak over the fixture |

### 7.2 Correctness

| Criterion | Threshold | How measured |
|---|---|---|
| Sampler conformance, Rust | 0 differences over 1,000 golden chunks (256,000 columns) between Studio's level-0 tiles and `OpenWorld::fill_chunk` | S1 test |
| Sampler conformance, JNI | 0 differences on the same set through `TethysNative.fillChunk` | Java test in `tethys-mod` |
| Sampler conformance, game | 0 differences on 64 chunks dumped from a headless server run | **[ASSUMPTION]** needs a chunk-dump hook in the mod test harness; if absent, deferred with the reason recorded |
| Probe equals agent twin | `probe.block` equals `/world/cell` for 1,000 random blocks | test against `tethys serve` **[VERIFIED: tethys-cli/src/serve/world.rs:1-6]** |
| Walking speed | 1,000 blocks on level ground takes 1000 / 4.317 s = 231.6 s, i.e. 4,633 ticks ± 1 at 20 Hz | `player.input` fixture |
| Provisional data is never silent | every capture sidecar records the provisional-tile count; fixture captures require 0 | sidecar check |

### 7.3 Agent and platform

| Criterion | Threshold |
|---|---|
| One script runs the owner's scenario end to end and writes ≥ 12 captures with sidecars | passes headless on Linux with the NVIDIA GPU, on Linux with a software Vulkan adapter, and on macOS with Metal |
| Data baselines (tile hashes, probe values, valley list, metrics schema) | identical on all three |
| Image repeatability, same machine and driver | byte-identical across two runs **[ASSUMPTION: achievable once time-dependent effects are disabled; the spike measures it]** |
| Image agreement across platforms | perceptual difference under a tolerance set from the spike's measurements (wgpu's own test suite compares images with a perceptual metric and tolerances rather than bytes, *eval* §3.1) |
| No window, no display server | the Linux software-adapter run has `DISPLAY` and `WAYLAND_DISPLAY` unset |

---

## 8. Bake-off spike: validate or kill the engine choice

The evaluation's matrix separates the two leading candidates by a margin smaller than its own
uncertainty (*eval* §3.6). A short measured comparison is cheaper than arguing.

### 8.1 Fixed dataset

One cached world (seed 42 at default width, plus the roadmap's review seed
**[VERIFIED: .planning/ROADMAP.md:239]** if time allows), exported once by a throwaway tool into a
neutral dump: little-endian `Height` and `Columns` tiles for levels 0–11 along one fixed camera
path, with a JSON manifest. Every candidate reads the same files, so the spike measures rendering
and tooling, not sampling. A separate 30-line check per candidate proves it can call
`OpenWorld::fill_lod_tile` in-process from a worker thread.

### 8.2 Fixed task

Draw the dump as (a) a smooth heightfield with level morphing and (b) blocky column tiles near the
camera; fly the fixed path from whole-world framing to eye height; capture 10 frames offscreen with
no window; report metrics.

### 8.3 Candidates

| Candidate | Time box | Notes |
|---|---|---|
| **A. wgpu renderer inside the existing eframe/egui app** | 3 days | builds on what is in `Cargo.lock` today **[VERIFIED: Cargo.lock:919-977, 3820-3821]** |
| **B. Bevy** | 3 days | current release per *eval* §3.2 |
| **C. Godot + Voxel Tools** | 1 day *kill check*, extended to 3 only if it passes | the check is limited to the three findings that currently rule it out (*eval* §3.3): can it capture frames with no display on Linux and on macOS; is blocky LOD across ≥ 4 levels acceptable without custom work; can a generator call a Rust library from worker threads without the binding the licence policy excludes |

### 8.4 Fixed metrics

| Metric | Why it matters |
|---|---|
| Frame time p50/p95/p99 on RTX and M2 over the path | requirement: responsive |
| Time to first frame; time to all-exact after the camera stops | requirement: streaming |
| Peak RSS and GPU memory | budgets |
| Hole pixels and visible pops along the zoom | requirement: seamless |
| Jitter test at 196,000 and 30,000,000 blocks | precision |
| Headless capture on Linux software adapter, Linux NVIDIA, macOS Metal: works or not | requirement: agents and CI |
| Same-machine image repeatability; cross-platform image difference | sets the baseline policy |
| Hours spent and lines written, split into *terrain-specific* and *plumbing* (camera, input, sky, capture, multi-view) | the real cost of "custom" against "engine" |
| Lines that touch engine-internal or unstable APIs | churn exposure |
| Crates added to `Cargo.lock`; licences outside the allow-list **[VERIFIED: THIRD_PARTY.md:8]** | policy fit |
| Clean and incremental build times | daily cost |
| Whether existing egui panels (parameter form, legend, inspector) compile unchanged | reuse |

### 8.5 Decision rule **[PROPOSAL]**

- Any candidate that cannot capture headless on both Linux and macOS is out.
- Any candidate that needs a dependency outside the licence allow-list is out unless the owner
  grants an exception.
- Between the survivors: if B's *plumbing* saving over A is more than about a week of work projected
  over the slice **and** B's unstable-API line count is small, choose B; otherwise choose A.
- Record the result as a decision record with the numbers, superseding this proposal.

---

## 9. Risks

| Risk | Likelihood / impact | Response |
|---|---|---|
| World creation takes many minutes, so "select a seed" is slow for a new seed | certain / medium | ship two or three pre-built fixture worlds with the slice; show creation progress; overview from the broad pass as early as it exists; a fast coarse preview is a later engine question |
| Block-scale terrain is visually bland with current engine output | certain / expectation | state it up front (§2); the slice still proves the pipeline, and makes the engine's next gains visible immediately |
| README and code disagree on scale (README: 50 m per block, y 1024; code world path: 25 m per block, y −512..=2031) **[VERIFIED: README.md:121, 79; params.rs:203; column.rs:37-47]** | certain / low | Studio reads scale from the engine at run time and prints it on the HUD and in sidecars; flag the README for correction |
| Vertical and horizontal scales differ by 5×, so "true proportions" and "block proportions" look very different | certain / medium | explicit units mode on the HUD (*arch* §11); owner picks the default |
| Custom renderer grows into an engine | medium / high | hard scope list in §1 and §4; anything that is not terrain, sky, water plane or capture needs an explicit decision; bake-off measures plumbing cost honestly |
| Frontend dependency churn (wgpu and Bevy both ship breaking releases about quarterly, *eval* §3.1–3.2) | certain / medium | frontend kept thin (*arch* §11); pin versions; upgrade on a schedule, not on release |
| Software-rasteriser CI is too slow or differs visually | medium / low | CI checks data baselines and "renders without error"; image baselines are per platform class |
| `fill_lod_tile` nine-call path is too slow at level 0 for fast flight | low–medium / medium | measured in S4; if needed, add one engine entry point returning a 96×96 tile, behind the sampler trait, with the conformance test guarding it |
| The egui host cannot present an offscreen texture efficiently in the pinned version | low / medium | checked on day 1 of spike A; fallback is a plain winit window with egui drawn as an overlay pass |
| Agent port widens the attack surface | low / medium | off by default, loopback only, same Host and origin guards as `tethys serve` **[VERIFIED: tethys-cli/src/serve.rs:157-216]** |

---

## 10. Explicitly deferred, with the trigger that brings each back

| Deferred | Returns when |
|---|---|
| Swimming, boating, currents | the engine exposes water surfaces and flow vectors (DESIGN §8.4) |
| Timeline playback | the engine writes checkpoints (DESIGN §5.3); until then, stage stepping only |
| Live parameter editing with key-diff preview | after the slice; needs the dry-run key function (*arch* §7.2) |
| Side-by-side comparison, diff overlay | after the slice; second viewport and `Diff` source |
| Fence and clip-plane sections | when columns carry strata runs; the 2D profile panel can be carried over earlier |
| Feature catalogue beyond valleys and peaks | after the slice; hydrological features wait for the engine |
| Seed sheet | when a fast coarse preview stage is identified and timed |
| Disk tile cache, memory-mapped tiles | when measurements show re-sampling is a cost |
| Shadows, clouds, vegetation, water shading beyond a flat translucent plane | on owner request; they are presentation, not evidence |
| MCP adapter | once the JSON-RPC schema has survived the slice |
| Multi-world and unbounded addressing | with DESIGN's M3b world hierarchy |
| Windows validation beyond a smoke run | before Studio is used daily on Windows |
| Folding the 2D viewer into Studio | after the slice passes §7 |

---

## 11. Illustrative interface sketches

Not production code; shapes only.

```rust
// Core, no GPU types.
pub struct TileKey { pub source: SourceId, pub kind: TileKind, pub level: u8, pub x: i32, pub z: i32 }

pub struct Selection { pub origin_blocks: [f64; 3], pub draw: Vec<TileDraw>, pub want: Vec<(TileKey, f32)> }
pub fn select(camera: &CameraF64, viewport: (u32, u32), loaded: &dyn Fn(TileKey) -> bool,
              target_px: f32) -> Selection;

pub fn build_columns_tile(s: &dyn WorldSampler, key: TileKey) -> Sampled<ColumnsTile>; // 9 x fill_lod_tile
pub fn mesh_columns(tile: &ColumnsTile, neighbours: Apron) -> Vec<PackedQuad>;         // top + side faces

pub fn step_player(p: PlayerState, input: Input, solid: &dyn Fn(i64, i32, i64) -> bool) -> PlayerState; // 20 Hz
```

```jsonc
// Agent script for the owner's scenario (JSON-RPC bodies, abbreviated).
{"method":"world.open","params":{"seed":"42"}}
{"method":"studio.wait_idle","params":{"exact_only":false}}
{"method":"capture.screenshot","params":{"path":"out/01-continent.png","size":[1920,1080]}}
{"method":"features.list","params":{"kind":"valley","limit":1}}
{"method":"camera.fly_to","params":{"feature":"valley:0","seconds":20,"capture_every":2}}
{"method":"studio.wait_idle","params":{"exact_only":true}}
{"method":"player.spawn","params":{"feature":"valley:0"}}
{"method":"player.input","params":{"forward":1,"ticks":400}}
{"method":"capture.screenshot","params":{"path":"out/12-first-person.png"}}
{"method":"probe.ray","params":{"screen":[0.5,0.5]}}
{"method":"metrics.get"}
```

---

## 12. Questions the owner should answer before S2

1. Is the narrow first place of the in-repo wgpu frontend acceptable as the *default* candidate, with
   Bevy as the measured alternative, or should the bake-off start from Bevy?
2. Should Godot get the one-day kill check, or is it ruled out on the evidence already gathered?
3. Which seeds are the fixture worlds, and may pre-built caches for them be kept outside the
   repository for agents and CI?
4. Default units on screen: true proportions or block proportions?
5. Are the thresholds in §7.1 the right bar (60 Hz at 1080p, 4 GiB RAM, 2 GiB GPU)?
6. May a chunk-dump hook be added to the mod's test harness for the game-side conformance check?
