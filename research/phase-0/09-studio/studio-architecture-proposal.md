# Tethys Studio — Architecture Proposal

**Phase 0 · research and proposal only · 2026-12-10**

Companion documents: `rendering-architecture-evaluation.md` (audit, techniques, engine comparison and
the decision matrix) and `vertical-slice-prototype.md` (the first build). Nothing here is implemented.
No repository file was changed; only the three files in this folder were written.

Claim labels: **[VERIFIED: source]** is something read in this session, **[ASSUMPTION]** is an
unverified belief, **[PROPOSAL]** is a design choice put to the owner. Paths are relative to the
repository root unless they start with `/`. External facts (engine versions, licences) are cited in
the evaluation document and referred to here as *(eval §n)*.

---

## 1. What Studio is, in one paragraph

**[PROPOSAL]** Studio is a desktop and headless application made of an engine-agnostic core
(`tethys-studio-core`) and one thin rendering frontend. The core turns any Tethys world, checkpoint
or external height file into a **quadtree tile pyramid** that covers continental overview to single
blocks, and serves it through an asynchronous, budgeted job system. Every number Studio shows comes
from the **same sampler object the Minecraft mod calls through JNI**. The frontend only uploads
tiles, draws them, takes input and reads pixels back. Humans drive it through a window; agents drive
the same commands through a local JSON-RPC port and get files (PNG + JSON sidecars) back.

The evaluation's matrix puts a focused wgpu terrain renderer inside the existing eframe/egui stack
narrowly first and Bevy second, with a bake-off spike to settle it *(eval §3.6)*. This document is
written so that choice stays reversible: §11 lists exactly which parts would be rewritten on a
switch.

---

## 2. Facts the design rests on

| Fact | Source |
|---|---|
| One finite world is `OpenWorld`; it answers `column`, `fill_chunk`, `column_now`, `fill_chunk_lod`, `fill_lod_tile`. | **[VERIFIED: tethys-engine/src/world/session.rs:179-188, 431, 447, 472, 489, 518]** |
| The JNI exports are thin wrappers over those same methods. | **[VERIFIED: tethys-jni/src/lib.rs:169-288]** |
| A column is `surface_y`, `water_y`, and one of three cap materials (soil, sand, gravel). | **[VERIFIED: tethys-engine/src/column.rs:92-120]** |
| A block's height is a bilinear read of 400 m detail cells (16 blocks), then `column_from_height`. | **[VERIFIED: tethys-engine/src/world/sample.rs:308-344; tethys-engine/src/params.rs:200-201]** |
| "Exact" reads wait for a region build; "now" reads never wait and fall back to the broad pass, returning an `exact` flag. | **[VERIFIED: tethys-engine/src/world/session.rs:405-424, 482-510; docs/distant-terrain.md:5-7]** |
| World path scale: 25 m per block horizontally, 5 m per block vertically by default, dimension y −512..=2031, sea surface y 64. | **[VERIFIED: tethys-engine/src/params.rs:203; tethys-engine/src/column.rs:17, 37-47]** |
| Default world is 196,608 blocks wide (16 × 16 region cores of 768 detail cells); accepted 100,000–400,000. | **[VERIFIED: tethys-engine/src/params.rs:192, 205-207, 215-216, 703-712]** |
| Stage cache keys are blake3 over stage name, code version, parameter bytes, seed and each input file's hash; world and region keys chain the same way. | **[VERIFIED: tethys-engine/src/pipeline.rs:186-199, 590-600, 624-634]** |
| Layers are declared once (`LayerSpec`: name, units, meaning, valid range, dtype, signed) and published as `layers.json`. | **[VERIFIED: tethys-engine/src/pipeline.rs:109-117; tethys-render/src/catalogue.rs:10-49]** |
| Colour tables, `colour_index`, hillshade, legends, per-cell reads and line profiles live in `tethys-render` on the CPU. | **[VERIFIED: tethys-render/src/lib.rs:27, 85-128, 340, 469, 593; tethys-render/src/cell.rs:169; tethys-render/src/profile.rs:192]** |
| World creation is a pregen step with a 60-minute hard ceiling and a 12–20 minute target at default width. | **[VERIFIED: .planning/PROJECT.md:175 (DEC-P25-03)]** |
| Third-party licences allowed in this repository: MIT, Apache-2.0, BSD, ISC, Zlib, CC0, 0BSD, public domain. | **[VERIFIED: THIRD_PARTY.md:8]** |

Two consequences shape everything below.

1. **Block-scale terrain today is a smooth bilinear ramp between 400 m cells.** There is no
   sub-cell relief, no rivers, no biomes, no strata in the column. Studio must be built so that when
   DESIGN's L3 "local synthesis tile" and gameplay-water contract arrive (DESIGN.md §3 table,
   §8.4), they appear in Studio by changing the sampler, not the renderer.
2. **The engine already has the "never wait, mark as provisional, refresh later" rule** that a
   streaming renderer needs. Studio adopts it rather than inventing another.

---

## 3. Layering

```mermaid
flowchart TB
  subgraph ENG["tethys-engine (exists)"]
    P[Stage pipeline + blake3 cache keys]
    OW[OpenWorld session: broad pass, region builder, LRU]
    COL[Column rule: column_from_height / world_column]
  end

  subgraph SAM["tethys-sampler (PROPOSAL: the one sampling contract)"]
    WS["trait WorldSampler: height_m, column, column tile at LOD, layer value, water_at, habitat_at"]
    SRC["Sources: EngineWorld | Checkpoint(t) | TmapFile | Diff(A,B)"]
  end

  subgraph CORE["tethys-studio-core (PROPOSAL: engine-agnostic, no GPU, no window)"]
    TP["Tile pyramid: TileKey(level,x,z,kind,source)"]
    JOB["Job system: priority, cancel, back-pressure, budgets"]
    TC["Tile cache: RAM LRU + disk, content-addressed"]
    MESH["CPU meshers: smooth heightfield, blocky columns"]
    LOD["LOD selection: f64 camera -> tile set + morph factors"]
    PAR["Parameter graph: key diff, invalidation preview"]
    TL["Timeline: checkpoint list, scrub"]
    OV["Overlays: layer registry, colour maps, legends, probe"]
    XS["Cross sections: profile, fence, clip plane"]
    FEAT["Feature catalogue: peaks, passes, basins, coasts..."]
    AB["Comparison: two sources, synced camera, diff"]
    CTRL["Controllers: orbit, fly, walk, swim, boat (kinematic)"]
    CMD["Command bus: every action is a serialisable command"]
  end

  subgraph FE["Frontend (replaceable): studio-frontend-wgpu | studio-frontend-bevy"]
    GPU[GPU upload, shaders, culling, fog/atmosphere, water]
    WIN[Window, input mapping, egui panels]
    CAP[Offscreen target + pixel readback]
  end

  subgraph AG["Agent surface"]
    RPC["JSON-RPC 2.0 over 127.0.0.1 HTTP"]
    MCP["MCP adapter (thin, optional)"]
    FIX["Fixture runner: camera paths -> PNG + JSON"]
  end

  JNI["tethys-jni -> NeoForge mod"] --> WS
  CLI["tethys-cli (render, report, serve)"] --> WS
  P --> OW --> COL --> WS
  WS --> SRC --> TP
  TP --> JOB --> TC --> MESH --> LOD
  PAR --> P
  PAR --> TC
  TL --> SRC
  OV --> TP
  XS --> WS
  FEAT --> TP
  AB --> SRC
  CTRL --> WS
  CMD --> PAR & TL & OV & XS & FEAT & AB & CTRL & LOD
  LOD --> GPU
  WIN --> CMD
  RPC --> CMD
  MCP --> RPC
  FIX --> CMD
  CAP --> RPC
  CONF["Conformance: golden chunks, Studio vs mod"] -.checks.-> WS
  CONF -.checks.-> JNI
```

Crate sketch **[PROPOSAL]**:

| Crate | Depends on | Contains | GUI deps |
|---|---|---|---|
| `tethys-engine` (exists) | — | simulation, cache, `OpenWorld`, column rule | none |
| `tethys-sampler` (new, small) | engine | `WorldSampler` trait, sources, golden-chunk hashing | none |
| `tethys-render` (exists) | engine | colour tables, legends, cell and profile readers | none |
| `tethys-studio-core` (new) | sampler, render | tiles, jobs, cache, meshers, LOD, features, sections, controllers, command bus, RPC schema | none |
| `tethys-studio` (new binary) | studio-core + one frontend | window, GPU, panels, capture | yes |
| `tethys-jni`, `tethys-cli` (exist) | sampler | switch their reads to the trait | none |

This keeps the existing rule that GUI dependencies never reach the CLI, the determinism check or
the JNI crate **[VERIFIED: .planning/phases/01.1-native-viewer-application/01.1-RESEARCH.md:17-20]**.

---

## 4. One shared sampler

### 4.1 Why a crate and not a copy

VISION §6 requires "the viewer, CLI, native engine and Minecraft on the same world data and
coordinate contract" **[VERIFIED: /home/cfanch06/repos/mine/VISION.md:130]**, and DESIGN names a
"shared column and chunk sampler" node feeding both NeoForge and the viewer
**[VERIFIED: /home/cfanch06/repos/mine/DESIGN.md:59-65]**. Today that is true by construction for
height and column because the viewer and JNI both end in `world_column`
**[VERIFIED: tethys-engine/src/world/sample.rs:1-9]**. It will stop being true by construction the
moment water surfaces, flow vectors and habitat are added in more than one place.

**[PROPOSAL]** Define the contract once, as a trait, and make every consumer take `&dyn WorldSampler`:

```rust
// Illustrative only. Not production code.
pub trait WorldSampler: Send + Sync {
    fn identity(&self) -> SourceId;                 // world key + sampler schema version
    fn bounds_blocks(&self) -> Option<Aabb2<i64>>;  // None = unbounded (future infinite world)
    fn settings(&self) -> ColumnSettings;

    /// Continuous surface, metres relative to sea level (the "scientific" surface).
    fn height_m(&self, x: f64, z: f64, wait: Wait) -> Sampled<f32>;

    /// What Minecraft builds. Wait::Exact == OpenWorld::column, Wait::Now == column_now.
    fn column(&self, x: i64, z: i64, wait: Wait) -> Sampled<Column>;

    /// n x n columns at block spacing 2^lod from `origin`; generalises fill_chunk and fill_lod_tile.
    fn column_tile(&self, origin: (i64, i64), lod: u8, n: u16, wait: Wait) -> Sampled<ColumnTile>;

    /// Any registered layer, by (stage, layer) name, resampled to the same grid.
    fn layer_tile(&self, layer: LayerRef, origin: (i64, i64), lod: u8, n: u16) -> Sampled<LayerTile>;

    // Arrive with DESIGN §8.3/§8.4. Default impls return "not available in this source".
    fn water_at(&self, x: i64, z: i64) -> Option<WaterSample>;     // kind, bed_y, surface_y, flow vec…
    fn habitat_at(&self, x: i64, z: i64) -> Option<HabitatSample>; // temperature, moisture, salinity…
}
pub struct Sampled<T> { pub value: T, pub exact: bool }  // exact=false: broad-pass fallback
```

`Sampled::exact` is the flag `fill_chunk_lod` already returns
**[VERIFIED: tethys-engine/src/world/session.rs:482-489]**. `water_at`'s shape follows DESIGN's
proposed `HydrologyQuery` **[VERIFIED: /home/cfanch06/repos/mine/DESIGN.md:365-369]**.

The trait has no rendering types, so it can sit beside or inside `tethys-engine`. **[PROPOSAL]** Start
as a module in `tethys-engine` (DESIGN §3 prefers modules before crates
**[VERIFIED: /home/cfanch06/repos/mine/DESIGN.md:81]**) and extract a crate only if the JNI build
needs the dependency boundary.

### 4.2 Sources

| Source | Backed by | Use |
|---|---|---|
| `EngineWorld` | `OpenWorld` | the normal case |
| `Checkpoint(t)` | a world snapshot at simulation time *t* | timeline (§8) |
| `TmapFile` | one `.tmap` with a `height` layer | external and neural generators; the README already documents this export path **[VERIFIED: README.md:331-339]** |
| `Diff(A, B)` | two sources | comparison overlays (§10) |

### 4.3 Conformance: Studio and Minecraft cannot diverge silently

The roadmap already gates on "game columns equal viewer columns (0 differences)"
**[VERIFIED: .planning/ROADMAP.md:384]**. **[PROPOSAL]** Make that a standing, automated three-way
check instead of a per-phase gate:

1. **Golden chunk set.** A fixed list of N chunk coordinates per fixture seed, chosen to cover coast,
   peak, deep ocean, region seams, the playable edge and negative/out-of-world coordinates.
2. **Rust side.** `tethys-sampler` hashes `column_tile(origin, lod=0, n=16, Exact)` for each golden
   chunk and writes `golden/<world_key>.json` (per-chunk blake3 plus the three planes for the first
   few, so a failure can be read).
3. **JNI side.** A Java test calls `TethysNative.fillChunk` for the same chunks and compares hashes.
   This proves the bridge adds nothing.
4. **Game side.** A headless dedicated-server run generates the same chunks and dumps, per column,
   the top solid block y, the top water y and the cap block. Compared with (2). This proves the Java
   block placement adds nothing unexpected. **[ASSUMPTION]** the existing mod test harness can dump
   chunks; `tethys-mod/src/test` exists but was not inspected.
5. **Studio side.** The blocky mesher's input tile for those chunks is hashed after it leaves the
   tile cache. This proves Studio's cache, resampling and LOD-0 path add nothing.

When full-volume features arrive (strata, overhangs, caves), the per-column triple becomes a
per-column run list and the same test compares run lists.

---

## 5. The tile pyramid

### 5.1 Addressing

**[PROPOSAL]** A global quadtree grid in block coordinates, keyed like a slippy map but with the
level counting *up* from blocks so that it stays valid for any world size, including an unbounded one:

```
TileKey { source: SourceId, kind: TileKind, level: u8, x: i32, z: i32 }
sample spacing  = 2^level blocks
tile side       = 96 samples  -> covers 96 * 2^level blocks
tile origin     = (x, z) * 96 * 2^level           (i64 block coordinates)
```

Why 96 samples: 96 = 6 chunks of 16, and one region core is 768 detail cells = 8 × 96, so tiles
align with chunk, region and world boundaries with no special cases. The default world,
196,608 blocks, is exactly 96 × 2^11, so a single level-11 tile is the whole default world
**(arithmetic from params.rs:201, 205, 707)**. Other widths snap to whole region cores
**[VERIFIED: tethys-engine/src/params.rs:262]** and are covered by several coarse tiles; nothing
requires a single root.

### 5.2 How the levels map onto DESIGN's L0–L4

| Tile level | Spacing | Tile covers | Today's data | DESIGN scale |
|---|---|---|---|---|
| 0 | 1 block | 96 blocks (6×6 chunks) | `world_column` per block | **L4 chunks** |
| 1–3 | 2–8 blocks | 192–768 blocks | columns at block centres (as `fill_lod_tile` does **[VERIFIED: session.rs:509-518, 879]**) | **L3 local synthesis** (no sub-cell detail exists yet) |
| 4 | 16 blocks = 400 m | 1,536 blocks | region core heights, one sample per detail cell | **L2 watershed/coastal region** |
| 5 | 32 blocks = 800 m | 3,072 blocks | broad pass, one sample per broad cell (default) | **L1 macroregion** |
| 6–11 | 64–2,048 blocks | 6,144–196,608 blocks | min/max/mean pyramid built from level 5 | **L1 → L0 world scaffold** |
| 12+ | — | several worlds | reserved for the multi-continent hierarchy | **L0** |

The tectonic coarse cell is 192 blocks **[VERIFIED: params.rs:198-199]**, which is not a power-of-two
multiple of 16; tectonic layers are resampled into the pyramid as overlays rather than driving its
shape.

### 5.3 Tile kinds

| Kind | Payload (per 96×96 tile, +1-sample apron each side unless noted) | Bytes (arithmetic) |
|---|---|---|
| `Height` | `f32` metres ×98², min, max, `exact` flag | 38.4 KB |
| `Columns` | `i16` surface y, `i16` water y, `u8` material ×98² | 48.0 KB |
| `Layer(name)` | `f32` or `u8`/`u16` per `LayerSpec.dtype` ×98² | 9.6–38.4 KB |
| `Colour(view)` | RGBA8 ×96², produced by `tethys-render` | 36.9 KB |
| `Vector(name)` | 2×`f32` ×98² (flow, fold direction) | 76.8 KB |
| `Features` | list of catalogue ids inside the tile | small |

The one-sample apron follows the existing practice of giving tiles a one-cell apron from their
neighbours so shading and filtering meet without a line
**[VERIFIED: tethys-render/src/world.rs:11-15]**. `i16` is enough for the y range −512..=2031
**[VERIFIED: column.rs:37-47]**; the hard dimension limit of 4,064 **[VERIFIED: column.rs:87]** also
fits.

Coarse `Height` tiles keep **min and max** as well as the mean so that the LOD selector can bound
screen-space error and so that peaks do not vanish at continental zoom.

### 5.4 Provisional and exact tiles

A tile built from `Wait::Now` data is stored with `exact = false`. The core subscribes to the
region builder's events (`BuildEvent`, `RegionState`
**[VERIFIED: tethys-engine/src/world/mod.rs:616-634]**) and re-queues every non-exact tile under a
region when that region reports `Done`. The frontend cross-fades the replacement, as the current
map fades regions in over 300 ms **[VERIFIED: tethys-viewer/src/world_app.rs:34]**. Studio steers
the builder with `set_foci` **[VERIFIED: session.rs:286]** from the camera's ground target, as the
current viewer does **[VERIFIED: tethys-viewer/src/world_app.rs:1-6]**.

Agents need to know when a picture is final: the command bus offers `wait_idle(exact_only)` and
every capture sidecar records how many visible tiles were provisional.

---

## 6. Job system and budgets

**[PROPOSAL]**

- **One queue, typed jobs.** `BuildTile(key)`, `MeshTile(key, mode)`, `Probe`, `Profile`,
  `IndexFeatures(region)`. Each carries a **generation** number; a result whose generation is stale
  is dropped. This is the pattern already used by the render thread
  **[VERIFIED: tethys-viewer/src/world.rs:401-425]**.
- **Priority** = estimated screen-space error if the tile stays missing × visibility (in frustum >
  just outside > behind), recomputed whenever the camera moves more than a threshold. Probes and
  captures outrank streaming.
- **Cancellation.** Queued jobs for tiles no longer wanted are removed; running jobs check a flag
  between rows. Same-kind requests collapse to the newest, as `coalesce` does today
  **[VERIFIED: tethys-viewer/src/worker.rs:196-206]**.
- **Back-pressure.** A bounded number in flight per job class (the current map uses 3
  **[VERIFIED: tethys-viewer/src/world_app.rs:36]**); the LOD selector is told which tiles are
  pending so it draws the parent instead of asking again.
- **Workers.** A fixed pool sized `cores − 3`, leaving the UI thread and the engine's two region
  builders **[VERIFIED: session.rs:91]** uncontended. Engine determinism is unaffected because
  Studio only reads.
- **Budgets**, all configurable and all reported through metrics:

| Budget | Default **[PROPOSAL]** | Enforced by |
|---|---|---|
| CPU tile cache | 2 GiB | LRU by last-drawn frame |
| GPU tile memory | 2 GiB | frontend LRU; evicts finest first |
| Disk tile cache | 8 GiB under the existing cache root | LRU by access time; content-addressed files, atomic rename as the engine does **[VERIFIED: tethys-jni/src/engine.rs:127-138]** |
| Engine regions in RAM | existing 32-region LRU (32 × 768² × 4 B ≈ 72 MiB) **[VERIFIED: session.rs:79-82; arithmetic]** | engine |

Memory arithmetic for a typical view **[arithmetic estimate, not a measurement]**: a quadtree LOD
keeps roughly 16–36 tiles per level in view; across 12 levels that is about 200–430 tiles. At
~125 KB per tile on the CPU (`Height` + `Columns` + one `Colour`) that is 25–54 MiB for the visible
set, so the 2 GiB cache holds on the order of 16,000 tiles, roughly 40 views' worth of history.

---

## 7. Live parameter editing with dependency-aware invalidation

### 7.1 What exists

Each stage's cache key already covers its own parameters and the *file hashes* of its declared
inputs **[VERIFIED: tethys-engine/src/pipeline.rs:157-199]**, so changing a relief parameter reruns
relief only ("only the changed stage reruns" **[VERIFIED: README.md:310-311]**). World and region
keys are chained the same way **[VERIFIED: pipeline.rs:590-634]**. The viewer already builds its
parameter form from whatever fields the engine declares **[VERIFIED: tethys-viewer/src/params.rs:1-4]**.
DESIGN §8.1 extends the key with artistic profile, boundary/parent hashes and model artifact hash
**[VERIFIED: /home/cfanch06/repos/mine/DESIGN.md:336]**.

So the engine is already a content-addressed stage DAG. Studio does **not** need its own
invalidation logic for engine artefacts. It needs three things on top.

### 7.2 What Studio adds **[PROPOSAL]**

1. **Dry-run key diff.** A function that, given edited overrides, computes every stage/world/region
   key *without running anything* and reports which differ from the open world. The panel shows
   "this edit recomputes: uplift, relief, 256 regions; reuses: tectonics, crust" and a cost estimate
   from recorded stage timings before the user presses Apply. **[ASSUMPTION]** keys can be computed
   without running upstream stages only when upstream outputs are already cached, because input
   *file hashes* enter the key; otherwise the diff reports "unknown below stage X".
2. **Derived artefacts keyed by their inputs.** Every Studio tile, mesh and feature index is keyed
   by `blake3(upstream artefact key ‖ tile key ‖ derived-code version)`. A parameter change produces
   new upstream keys, therefore new derived keys; old tiles are never "invalidated", they simply stop
   being referenced and age out of the LRU. Flipping a parameter back is an instant cache hit.
3. **Edit into a second session.** Apply opens world B beside world A. A stays on screen and
   explorable; B streams in; the user (or agent) swaps or compares (§10). This avoids ever showing a
   half-recomputed world and gives side-by-side comparison for free.

Parameters split by cost class, shown in the panel:

| Class | Example | Effect |
|---|---|---|
| Display | colour map, range, vertical exaggeration, `ColumnSettings` | re-colour or re-mesh visible tiles only; `ColumnSettings` is deliberately outside every cache key **[VERIFIED: column.rs:23-25]** |
| Region | region-stage parameters | rebuild regions near the camera first |
| World | tectonics, crust, broad pass | minutes; runs as session B with progress |

### 7.3 Is a query engine such as salsa needed?

Not for the slice. The engine's unit of work is a stage that takes seconds to minutes and writes a
file; file-level content addressing is the right grain and already exists. A fine-grained
incremental framework pays off when thousands of small in-memory queries depend on each other.
Studio's derived data (tile → mesh) is a two-step chain where key hashing is simpler and persists to
disk. Revisit if DESIGN's coupled coordinator makes per-region dependency chains deep. The status of
the `salsa` crate is recorded in *(eval §3.5)*.

---

## 8. Timeline playback

DESIGN asks for "simulation-time scrubbing via checkpoints"
**[VERIFIED: /home/cfanch06/repos/mine/DESIGN.md:377]** and states that a checkpoint permits replay
but does not imply storing every timestep **[VERIFIED: DESIGN.md:166]**.

**[PROPOSAL]**

- A **timeline** is an ordered list of `(t_years, SourceId)` entries published by the engine as a
  manifest. Each entry is a `Checkpoint(t)` sampler source, so every Studio feature (tiles, overlays,
  probe, sections, features, comparison) works at any time with no extra code.
- **Scrubbing** changes the `source` half of the visible `TileKey`s. Tiles for adjacent checkpoints
  are prefetched at coarse levels first, so dragging the slider shows the continent evolving
  immediately and sharpens when it stops.
- **Playback** steps checkpoints at a chosen rate. Between checkpoints the frontend may blend
  heights for visual continuity; the HUD marks blended frames as *interpolated, not simulated*, and
  captures taken for evidence snap to real checkpoints.
- **Event markers** on the slider come from the engine's event log (collisions, rifts).
- **Storage arithmetic** **[estimate]**: a whole-world broad-pass height snapshot at 32-block cells
  is 6,144² × 4 B ≈ 144 MiB raw per checkpoint at default width; 50 checkpoints ≈ 7.0 GiB before
  compression. Whole-world checkpoints should therefore be coarse (64- or 128-block cells:
  36 or 9 MiB each) with full detail only for a selected study region.

**[ASSUMPTION]** The current world path does not write time-resolved checkpoints; the session
deliberately does not keep the full history **[VERIFIED: session.rs:4-9]**. Until the engine does,
the timeline can show the existing *stage* sequence (crust → uplift → relief → preview) as discrete
steps, which the current viewer already steps through **[VERIFIED: README.md:364-365]**.

---

## 9. Overlays, probe, cross-sections, feature discovery

### 9.1 Overlays

- **Registry-driven.** The overlay list is the layer catalogue
  **[VERIFIED: tethys-render/src/catalogue.rs:10-49]**; nothing in Studio names a layer.
- **Scalar and categorical layers** become `Colour` tiles produced by the *existing* CPU colour path
  (`resolve` → `colour_index` → table lookup), then draped on the terrain. This honours the standing
  decision that there is one render path and that the GPU does not own colour ramps
  **[VERIFIED: 01.1-RESEARCH.md:14 (D-02)]**. Re-colouring 300 visible tiles of 96² on range change
  is 2.8 M pixels of table lookups **[arithmetic]**. A GPU lookup-table path is deferred and, if
  added, must be tested against `render_layer` output.
- **One colour range per world**, taken from coarse data, so colours agree across tiles and levels
  **[VERIFIED: tethys-render/src/world.rs:14-15]**.
- **Vector layers** (fold direction now; flow later) draw as screen-density-limited glyphs or
  animated streaks seeded per tile.
- **Legends** reuse `tethys_render` ticks and swatches **[VERIFIED: tethys-viewer/src/legend.rs:15-58]**.
- **Blend modes:** replace terrain colour, multiply with lighting, or contour lines only.

### 9.2 Probe

Click or crosshair → ray against the tile heightfield (f64) → block (x, z) → `read_world_cell`
**[VERIFIED: tethys-render/src/cell.rs:169-173]** plus `sampler.column`. The result is the same
structure `/world/cell` serves **[VERIFIED: tethys-cli/src/serve/world.rs:1-6]**, so human and agent
inspectors cannot disagree. In first-person mode the probe is the block under the crosshair.

### 9.3 Cross-sections

| Mode | What it is | Reuses |
|---|---|---|
| **Profile panel** | 2D chart of height (and later water surface, strata) along a drawn polyline | `read_world_profile` **[VERIFIED: tethys-render/src/profile.rs:192]**, `section.rs` drawing |
| **Fence** | the same profile extruded as a vertical curtain in the 3D scene along the line, coloured by column material or by a chosen layer | profile samples + a quad strip |
| **Clip plane** | terrain on one side of a vertical plane is hidden; the cut face is capped with the column's material stack | per-fragment discard + the fence mesh as cap |

Today the cut face can show only what a column contains: cap material, a stone body and water.
DESIGN's sparse "stratigraphic packages" **[VERIFIED: DESIGN.md:116]** are a list of
`(top_y, bottom_y, unit)` runs per column; the fence and cap already take a run list, so strata
appear without renderer changes.

### 9.4 Feature discovery

**[PROPOSAL]** A per-world **feature catalogue**, built in the background and stored beside the tile
cache under the world key:

| Feature | Derived from | Available |
|---|---|---|
| Peaks with prominence and isolation; saddles/passes | height (union-find sweep from high to low over the 400 m grid) | now |
| Coastline segments, islands (area, distance to nearest land), bays | sea mask from height | now |
| Closed depressions (candidate lake basins) with spill height | priority-flood on height | now, labelled *geometric, not hydrological* |
| Steepest faces, highest relief windows, flattest buildable areas | slope and relief statistics | now |
| Tectonic features: belts, rifts, plateaus | existing layers and report | now **[ASSUMPTION: reuses `tethys report`; `tethys-engine/src/report.rs` was not read in detail]** |
| Rivers, confluences, mouths, waterfalls, lakes with outlets, deltas | DESIGN hydrology graph | when the engine provides it |

Each entry: `{id, kind, position, extent, score fields, source key}`. Queries: by kind, bounding
box, sort key, text. Every entry has **fly-to** (a framed camera pose computed from extent) and
**walk-here** (first-person spawn at the nearest dry block). Whole-world indexing at 400 m is
1.5 × 10⁸ cells at default width **[arithmetic: (196,608/16)²]**; it runs per region as regions
finish, with a coarse pass on the broad grid first.

**Seed exploration** is the same catalogue applied to many seeds at coarse resolution only: a
"seed sheet" of thumbnails with summary statistics (land share, peak count, longest range, island
count), filterable, each opening the full world. The CLI already has a `sheet` command
**[VERIFIED: tethys-cli/src/main.rs:76]**. Because world creation takes minutes (§2), the sheet must
work from the cheapest stage that produces a recognisable map. **[ASSUMPTION]** a coarse tectonics-only
preview is fast enough; this must be measured.

---

## 10. Side-by-side comparison

- **Two sources, one camera rig.** Any two `WorldSampler`s: two parameter sets, two engine versions,
  two timeline positions, engine vs a neural model's `.tmap`. The existing `--terrain a --compare b`
  mode is the precedent **[VERIFIED: tethys-viewer/src/main.rs:27-32; tethys-viewer/src/terrain.rs:330]**.
- **Layouts:** split viewports with synced cameras, swipe divider in one viewport, or flicker.
- **Diff source.** `Diff(A, B)` yields a signed height difference tile drawn with the diverging
  table already in the render core (`VIK`) **[VERIFIED: tethys-render/src/tables.rs:272]**, plus
  summary statistics per view (RMS, max, area changed).
- **Alignment check** before comparing: same origin, spacing and extent, as `aligned` does for
  `.tmap` headers **[VERIFIED: tethys-viewer/src/terrain.rs:330-336]**; otherwise Studio refuses with
  the mismatching field named.
- **Cost:** a second `OpenWorld` adds its broad pass plus up to ~72 MiB of region heights
  **[arithmetic from session.rs:82]**; GPU cost doubles for the visible set only.

---

## 11. Rendering contract between core and frontend

The core hands the frontend plain data; the frontend never calls the engine.

```rust
// Illustrative only.
pub struct FrameTiles<'a> {
    pub origin_blocks: DVec3,                 // camera-relative origin for this frame (f64)
    pub draw: &'a [TileDraw],
}
pub struct TileDraw {
    pub key: TileKey,
    pub offset: Vec3,                         // tile origin minus frame origin, f32
    pub morph: [f32; 2],                      // CDLOD morph range for this level
    pub mode: SurfaceMode,                    // Smooth | Blocky
    pub fade: f32,                            // cross-fade smooth<->blocky, provisional->exact
}
pub trait Frontend {
    fn upload(&mut self, key: TileKey, data: &TileGpuData);   // heights, colour, optional mesh
    fn evict(&mut self, key: TileKey);
    fn draw(&mut self, view: &ViewDesc, tiles: &FrameTiles);  // one call per viewport
    fn capture(&mut self, view: &ViewDesc, size: (u32, u32)) -> Rgba8Image;
}
```

**Precision.** World positions are `f64`/`i64` in the core. Every frame the core picks an origin
near the camera and gives the frontend `f32` offsets from it, so GPU maths never sees a large
coordinate. The need for this is computed in *(eval §2.1)*.

**Two surfaces from one tile.** *Smooth* draws a shared grid mesh displaced by the `Height` tile in
the vertex shader (continuous metres, optional vertical exaggeration). *Blocky* draws the `Columns`
tile as top faces plus side faces down to each lower neighbour, at block size 2^level. Both use the
same pyramid, LOD selection and overlays, so "what the science says" and "what Minecraft builds" can
be toggled or cross-faded at any zoom.

**Units.** Smooth mode can show true proportions (25 m horizontal per block against real metres of
height) or block proportions (1 block = 1 unit both ways, height ÷ 5 m). The mode is on the HUD and
in every capture sidecar, because the two differ by a factor of five in vertical exaggeration
**[arithmetic: 25 / 5]**.

### What is engine-agnostic and what is not

| Stays if the frontend changes | Rewritten if the frontend changes |
|---|---|
| Sampler, sources, conformance tests | GPU resource upload and eviction |
| Tile pyramid, keys, cache, job system, budgets | Shaders (WGSL is shared by Bevy and raw wgpu, so mostly ported, not rewritten; a Godot frontend would need a rewrite) |
| CPU meshers (emit plain vertex/index/instance buffers) | Window, input mapping, panel hosting |
| LOD selection, morph factors, culling lists | Offscreen target and readback |
| Parameter key diff, timeline, overlays (as RGBA tiles), probe, sections, features, comparison logic | Sky, fog, water shading, shadows |
| Controllers and collision (pure functions of sampler + input + dt) | Multi-viewport plumbing |
| Command bus, JSON-RPC schema, fixture runner, metrics | |
| egui panel code (parameter form, legend, inspector, section chart): egui runs under both eframe and Bevy, though at different egui versions today *(eval §3.2)* | the few lines that host egui, plus any egui API differences between the two versions |

**[PROPOSAL]** Enforce this with a compile-time rule: `tethys-studio-core` has no dependency on
wgpu, winit, bevy or egui (panels live in a small `studio-panels` crate depending on egui only).

---

## 12. Agent API

### 12.1 Shape

**[PROPOSAL]** JSON-RPC 2.0 over HTTP on `127.0.0.1`, with the same Host and same-origin guards the
existing agent server enforces **[VERIFIED: tethys-cli/src/serve.rs:157-216]**. Every UI action goes
through the same command bus, so an agent can do anything a human can and a human session can be
recorded as a script. A thin MCP server that maps tools to these methods is an optional adapter, not
the primary interface.

The current design choice that "the viewer itself opens no socket"
**[VERIFIED: tethys-viewer/src/main.rs:54-57]** is reversed for Studio, deliberately: Studio is the
thing agents drive. The port is off unless `--agent-port` is given, loopback only.

`tethys serve` and its tests stay as they are **[VERIFIED: tethys-cli/tests/serve.rs:151-599]**;
Studio's API is additive and reuses its JSON shapes for cells and layers.

### 12.2 Methods (first cut)

| Group | Methods |
|---|---|
| Session | `world.open {seed, overrides, cache}`, `world.status`, `world.close`, `studio.wait_idle {exact_only, timeout_ms}` |
| Camera | `camera.get`, `camera.set {position, look_at \| yaw/pitch, fov, mode}`, `camera.fly_to {feature \| bbox}`, `camera.path.run {keyframes, fps, capture}` |
| Capture | `capture.screenshot {path, size, viewport, annotations}` → PNG + JSON sidecar |
| Inspect | `probe.block {x, z}`, `probe.ray {screen_xy}`, `section.profile {a, b}`, `layers.list` |
| Display | `overlay.set`, `surface.set {smooth \| blocky \| auto}`, `timeline.set {t}`, `compare.set {a, b, layout}` |
| Discover | `features.list {kind, bbox, sort, limit}`, `features.get {id}` |
| Parameters | `params.get`, `params.diff {overrides}`, `params.apply {overrides}` |
| Control | `player.spawn {x, z}`, `player.input {moves, ticks}` (deterministic fixed-tick stepping) |
| Metrics | `metrics.get` → frame time percentiles, tiles by state, queue depth, cache bytes, RSS, GPU bytes, engine builder state |
| Fixtures | `fixtures.run {name}` → a directory of captures plus a manifest |

Capture sidecars follow the existing render sidecar (layer, units, range, colour map, seed,
parameter hash, engine version **[VERIFIED: README.md:237-239; tethys-render/src/lib.rs:732]**) and
add camera pose, surface mode, units mode, timeline time, tile counts by level, provisional-tile
count, adapter name and backend.

### 12.3 Headless and determinism

- `tethys-studio --headless` creates no window and renders to an offscreen target; feasibility per
  backend is in *(eval §3.1, §3.2)*.
- A capture is made **reproducible** by removing every time-dependent input: fixed size, fixed
  simulated clock, no temporal anti-aliasing or eye adaptation, `wait_idle(exact_only)` first, LOD
  selection from the pose alone.
- **[ASSUMPTION]** With those controls, two runs on the same machine, driver and backend give
  identical bytes; different GPUs or backends do not. So visual baselines are stored **per platform
  class** and compared with a perceptual tolerance, while **data** baselines (tile hashes, probe
  values, feature lists, golden chunks) are compared exactly, on every platform. This matches
  DESIGN's stance that GPU floating point cannot be assumed byte-identical
  **[VERIFIED: /home/cfanch06/repos/mine/DESIGN.md:334]**.
- The engine's own determinism guarantees are untouched: Studio never writes engine cache files and
  never feeds GPU results back into generation.

---

## 13. First-person, swimming and boating

**[PROPOSAL]** Kinematic controllers in the core, written as pure functions
`step(state, input, sampler, dt) -> state` at a fixed 20 Hz tick with render interpolation, so that
**traversal time in Studio is representative of traversal time in Minecraft**. That is the point of
the mode; physical fidelity is not.

| Mode | Model | Constants |
|---|---|---|
| Walk / sprint | AABB 0.6 × 1.8 against the block grid; step-up, jump, gravity | Minecraft values, cited in *(eval §2.9)* |
| Fly | free camera with selectable speeds, from creative-flight speed up to "survey" speeds of km/s | — |
| Swim | when the AABB is in a water column (`surface_y < y ≤ water_y`): reduced speed, buoyancy to the surface, plus the flow vector when `water_at` provides one | — |
| Boat | rides `water_y`; forward speed about 8 blocks/s plus flow velocity; grounds on dry columns | — |

Collision needs only "is block (x, y, z) solid", answered from `Columns` tiles today
(`y ≤ surface_y`) and from run lists later; the controller does not change when overhangs arrive.
A physics library is not needed *(eval §3.2 notes the options if that changes)*.

**Scope challenge (also in eval §3.7):** swimming and boating are only *informative* once rivers
have sloped surfaces and flow vectors. Until `water_at` exists they reduce to moving across a flat
sea. They are specified here so the contract is ready, and deferred from the first slice.

---

## 14. Requirement coverage

| Owner requirement | Where it lands |
|---|---|
| Continental to block navigation | tile pyramid §5, precision §11 |
| Multiresolution streaming and LOD | §5, §6 |
| Walk, fly, swim, boat | §13 |
| Smooth and voxel rendering | §11 (two surfaces from one tile) |
| Shared sampling with Minecraft | §4 |
| Timeline playback | §8 |
| Overlays and cross-sections | §9.1–9.3 |
| Live parameter editing | §7 |
| Seed exploration and feature discovery | §9.4 |
| Algorithm and model comparison | §10 |
| Agent inspection, screenshots, metrics, headless | §12 |
| Apple Silicon, Linux, Windows | frontend; *(eval §3)* |

---

## 15. Open design questions for the owner

1. **Units on screen.** Should the default smooth view be true proportions (mountains look five
   times flatter than in game) or block proportions (what the player sees)? §11 supports both.
2. **Socket in the app.** Is an opt-in loopback JSON-RPC port inside Studio acceptable, given the
   earlier decision that the viewer opens no socket?
3. **Sampler placement.** Trait inside `tethys-engine`, or a new `tethys-sampler` crate?
4. **Budgets.** Are 2 GiB RAM, 2 GiB GPU and 8 GiB disk acceptable defaults on the 16 GB GPU and
   32 GB unified-memory machines?
5. **Old viewer.** Keep `tethys-viewer` as the small 2D tool while Studio grows, or fold its 2D map
   into Studio as the "top-down" camera of the same scene? The proposal assumes: keep it until Studio
   passes the vertical slice, then fold it in.
