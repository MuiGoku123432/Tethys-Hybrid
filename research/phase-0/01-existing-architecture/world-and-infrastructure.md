# Phase 0 audit: world architecture and infrastructure

Branch audited: `feat/kinematic-engine` at `49c22d4`. Scope: everything except the per-stage simulation
algorithms (`tethys-engine/src/stages`, `erosion.rs`), which another audit covers. Read-only audit: nothing
was built, run or measured.

Evidence labels: **[VERIFIED]** = read at the cited `file:line`; **[VERIFIED-ARITH]** = arithmetic on
constants read at the cited lines (not a measurement); **[DOC]** = number quoted from a repo document, not
checked; **[ASSUMPTION]**; **[PROPOSAL]**. Paths are relative to the repo root unless absolute.

---

## 1. One-page summary

1. **The playable product is already one finite, multi-continent world, not "endless ocean of independent
   continents".** The mod, JNI, default viewer and world CLI all run the *world path*: whole-world plate
   history on a torus at 4.8 km, a "cut" that picks a playable square, a whole-world *broad pass* at 800 m,
   then 400 m *regions* built in the background. The per-continent ("per-tile") pipeline that DESIGN.md §2
   describes survives only as a test harness and developer view. **[VERIFIED]** `tethys-jni/src/engine.rs:3,29-32`,
   `tethys-engine/src/world/mod.rs:1-17`, `.planning/PROJECT.md:117,161` (DEC-01 superseded by DEC-P22-01).
   Saves made by the per-continent version are refused (`engine.rs:108-121`).
2. **This is true on `main` too.** `main` already has `world/session.rs`, 25 m/block and pin v2; the README
   (identical on both branches, blob `87103692`, the one DESIGN.md cites) is stale against its own code.
   **[VERIFIED]** `git ls-tree main tethys-engine/src/world/`, `git diff main HEAD -- README.md` (empty).
3. **The world is hard-bounded.** Width 100,000-400,000 blocks requested, snapped to 98,304-393,216
   (`params.rs:215-218`); game block (0,0) is the square's north-west corner and everything outside is a
   constant abyssal-ocean column (`world/session.rs:431-435`, `world/sample.rs:337-340`). There are no
   further continents out there.
4. **A two-level hierarchy with seam-free, order-independent regions already exists and is tested.** A
   region is a 768-cell core computed with a 256-cell halo and cropped; all non-local information lives in
   the parent (broad) pass; region keys chain the world key plus the blake3 of the parent files they read
   (`pipeline.rs:628-651`, `stages/region.rs:1-25,449-467`). This is the closest existing thing to DESIGN §3's
   boundary protocol and §8.1's "parent and boundary hashes", and it is the most reusable architectural asset.
   It works only because nothing crosses a region edge that the parent did not already decide: there is no
   hydrology.
5. **Block-scale terrain does not exist.** The finest data is a 400 m (16-block) height cell. A block's
   height is the *bilinear* blend of four cells (`world/sample.rs:306-328`), then a floor to 5 m steps
   (`column.rs:331-353`). Water is "below sea level ⇒ water up to sea level" (`column.rs:343-345`); three
   materials; no rivers, lakes, climate, strata or caves anywhere in the engine output.
6. **Determinism infrastructure is strong and worth keeping as-is:** counter-based hashing, clippy bans on
   non-deterministic float and hash APIs, order-independent threading helpers, tree-hash comparison across
   visit orders and worker counts, and a six-runner cross-platform manifest CI. Caveat: CI's push trigger does
   not match this branch name (`.github/workflows/ci.yml:8-12`).
7. **The viewer is an egui 2D atlas plus a CPU-projected orthographic relief snapshot.** No custom GPU
   code, no depth buffer, no perspective camera, no voxels, no headless mode, no timeline
   (`tethys-viewer/src/terrain.rs:9-10,244-286`). Its data plumbing and 2D map are reusable for a Studio;
   its 3D is not.
8. **Biggest architectural blockers for the new vision:** (a) global, whole-world arrays and row-major
   `Vec`s indexed by region everywhere; (b) torus + FFT-smooth domain sizes baked into tectonics and the cut;
   (c) one world key covering the whole world, so any parameter or code-version bump invalidates everything;
   (d) the only cross-language contract is `(surface_y, water_y, material)` per column; (e) `.tmap` is a
   dense single-time 2D raster container with no graph, time or checksum support.

### Component table

| Component | What it is today | Verdict | Confidence |
|---|---|---|---|
| `hash.rs`, `noise.rs`, `par.rs`, `clippy.toml`, `determinism.rs` | Determinism substrate | **RETAIN** | High |
| `params.rs` (override/canonical-bytes machinery) | JSON overrides → canonical bytes → keys | **RETAIN** machinery; **REFACTOR** "legacy-only-hashed" conventions | High |
| `pipeline.rs` per-tile `generate`/`Stage` | Single-continent stage pipeline + cache | **RETAIN as legacy fixture**; do not extend | High |
| `pipeline.rs` world specs/keys/sidecars | `WorldSpec`, `RegionSpec`, `world_key`, `region_key` | **REFACTOR** into hierarchical keys | High |
| `mapfile.rs` (`.tmap`) | Dense raster container, two header versions | **REFACTOR** (new versioned header; keep v1/v101 readers) | High |
| `column.rs` + `world/sample.rs` (column rule) | Height → `(surface_y, water_y, material)` | **REPLACE** the contract; **RETAIN** as legacy sampler | High |
| `world/mod.rs` builder (`BuildControl`, `build_regions`) | Focus-ordered background job queue | **REFACTOR** (generalise from fixed grid to sparse keyed jobs) | Medium-high |
| `world/session.rs` (`OpenWorld`) | In-game session: broad in RAM + region LRU | **REFACTOR** heavily | High |
| `world/cut*.rs` | Picks the playable square on the torus | **REMOVE** from the target path (keep for legacy profile) | Medium |
| `world/{belts,rifts,seas,relief_cap,erodibility,residual,uplift_epochs,preview}.rs` | World-only physics/diagnostics add-ons | Out of scope (stages audit); infrastructure note: "hashed only when non-legacy" pattern is a liability | Medium |
| `report*` | Large body of quantitative metrics | **RETAIN** (baseline + reusable measures) | High |
| `tethys-cli` | generate/report/render/serve/world/cache/… | **RETAIN**, extend | High |
| `tethys-render` | CPU colour-map/hillshade/PNG + LOD tile logic | **RETAIN** | High |
| `tethys-viewer` 2D atlas, workers, forms | egui app | **REFACTOR** into Studio shell | Medium |
| `tethys-viewer` 3D relief (`terrain.rs`) | CPU painter's-algorithm mesh | **REPLACE** | High |
| `tethys-jni` | 14 exports, registry handles, pin | **RETAIN** pattern; **REFACTOR** surface (versioned, richer queries) | High |
| `tethys-mod` generator | Column fill, spike climate, DH add-on | **REFACTOR** | High |
| CI + `scripts/gate.sh` + Docker natives | Cross-platform determinism and packaging | **RETAIN**; fix branch trigger | High |

---

## 2. Two code paths: which is which

**[VERIFIED]** The engine contains two parallel paths that share stage maths but not orchestration:

| | Per-tile path ("continent", legacy) | World path (finite world, shipped) |
|---|---|---|
| Entry | `pipeline::generate` (`pipeline.rs:217-321`) | `world::create_world` + `build_regions` (`world/mod.rs:399-455, 961-1025`); in game `world::session::OpenWorld::open` (`session.rs:208-271`) |
| Addressing | `(seed, k=(cx,cz))`, continent on a jittered grid (`continent.rs:42-75`) | `seed` + `WorldGeometry`; region index `(u32,u32)` (`pipeline.rs:449-489`) |
| Stages | `tectonics → crust → uplift → relief → erosion_preview` (`stages.rs:19-20`) | world history → cut → broad pass → regions; preview is a separate diagnostic (`world/preview.rs:1-7`) |
| Grid mode | `GridMode::Tile { seed, k }` | `GridMode::World { salt }` (`pipeline.rs:401-405`) — noise keyed by world position |
| Cache dir | `{out}/{seed}/k{X}_{Z}/` (`pipeline.rs:182-184`) | `{out}/worlds/{seed}/{key16}/{world,broad,regions}/` (`pipeline.rs:726-778`) |
| File version | `SCHEMA_VERSION = 1` (`lib.rs:25`) | `WORLD_FILE_VERSION = 101` (`mapfile.rs:29`) |
| Block sampling | monotone cubic Hermite (`column.rs:136-150, 320-325`) | bilinear (`world/sample.rs:308-316`) |
| Used by | `tethys generate/report/render/check-determinism/serve /`, viewer `--tile`, tests | mod, JNI, default viewer, `tethys world …`, `report --world`, `serve /world*` |

The world path was added so that "none of it touches the per-tile bytes or keys" (`pipeline.rs:5-8`); tests pin
that (`tethys-engine/tests/world.rs:80,170`). **Consequence:** many world-only features follow a "hashed into
the key only when not legacy" rule (`world/mod.rs:186-196`, `stages/broad.rs:1366-1444`) to avoid moving old
keys. That rule keeps byte pins stable but makes key composition conditional and hard to reason about.

---

## 3. Component detail

### 3.1 World layout, coordinates and geometry

**What exists [VERIFIED]**

- *Per-tile:* square grid cells of `spacing_blocks` (default 40,960), one square continent domain per cell,
  size drawn in `8192..=32768` blocks, jittered inside the cell with a ≥512-block ocean margin
  (`params.rs:64-77, 79-88, 141-150`; `continent.rs:42-75`). Block → continent is `div_euclid` plus a bounds
  test (`column.rs:254-259`). Outside every domain: `ocean_column` at abyssal depth (`column.rs:264-266`).
  Continents never interact; the domain edge fades to abyss.
- *World:* `WorldMapParams.world_width_blocks` default 200,000, accepted 100,000-400,000
  (`params.rs:189-196, 215-216`), snapped to a whole number of 12,288-block region cores whose coarse-cell
  count is 2-3-5-smooth "so the periodic FFT stays cheap" (`params.rs:222-224, 305-318`). The simulated
  domain is a torus 1.5× the playable width (`params.rs:210-214, 283-285`; `torus.rs:1-6`).
- Fixed world constants: 25 m/block, coarse cell 192 blocks (4.8 km), detail cell 16 blocks (400 m), broad
  cell 32 or 64 blocks, region core 768 detail cells, margin 256 cells, broad apron 128 cells
  (`params.rs:198-209`, `pipeline.rs:447`). These are `const`, not parameters.
- Frames: playable block (0,0) = north-west corner, x east, z south; domain block = `(p + offset) mod
  domain_blocks` (`world/cut.rs:15-18`). "Game block (x, z) is playable block (x, z): no offset"
  (`session.rs:441-442`). So a Minecraft world occupies `[0, playable)²` in positive coordinates only.
- A 6,000-block (150 km) border band tapers depth to abyssal and drowns any land it meets
  (`world/cut.rs:1-13, 31`); several alternative cut rules exist (`world/cut_rule.rs:1-33`).

**[VERIFIED-ARITH]** Default world: 200,000 → 16 cores = 196,608 blocks playable (4,915 km at 25 m);
domain 24 cores = 294,912 blocks = 1,536 coarse cells; 16×16 = 256 regions; broad grid (6,144 + 2×128)² =
6,400² = 40.96 M cells.

**Blocks to the new vision**

- No L0 scaffold: plate layout, motion and events come from one global time-stepped history over the whole
  torus, not from a coordinate-addressable function. A second "world" cannot abut the first.
- "Infinite" is impossible without replacing the torus assumption (wrap-around neighbours, periodic flexure
  FFT, wrapped distance transforms: `torus.rs:13-134`).
- All constants above are baked into the world key (`pipeline.rs:603-613`) and into types (`u32` region
  indices, dense `Vec` per world).
- Horizontal scale is one global constant (`WORLD_METRES_PER_BLOCK`), and vertical scale is one linear
  factor applied at column time (`column.rs:333`). There is no place for a topology-aware scale transform
  (DESIGN §7.1); "simulation metres" and "blocks" differ only by constant factors.

### 3.2 `params.rs`: overrides and canonical bytes

**[VERIFIED]** Overrides are `{section: {field: value}}` JSON laid over Rust `Default`s; canonical bytes are
`serde_json::to_vec` of the resolved struct in declaration order, so key order in the override document never
matters (`params.rs:1-6, 471-509`). Unknown sections and fields are errors naming `section.field`
(`params.rs:457-466, 492-496`). `--preset breathe` expands to four `history.*` settings and yields the same key
as spelling them out (`params.rs:343-351, 410-431`; test `tests/world.rs:461`).

Fragility **[VERIFIED]**: canonical bytes depend on `serde_json` float formatting and on the absence of the
`preserve_order` feature anywhere in the workspace (`tethys-viewer/Cargo.toml` comment: "preserve_order would
change engine JSON bytes in workspace builds"). Adding a field to any params struct changes its bytes and
therefore every key that hashes it; this is why world-only sections are hashed conditionally.

**[PROPOSAL]** Keep the override/validation machinery. Replace "serde bytes of a struct" as key material with
an explicit versioned profile identity (DESIGN §8.1 "configuration hash … artistic profile"), so adding a
defaulted field is not a key change.

### 3.3 `pipeline.rs`: per-tile pipeline, world specs and cache keys

**Per-tile contract [VERIFIED]**: `trait Stage` = `name`, `code_version`, declared `inputs`, `outputs:
&[LayerSpec]`, `resolve_params`, `check_spec`, `run` (`pipeline.rs:157-179`). `LayerSpec` carries name, units,
meaning, valid range, dtype, signed (`pipeline.rs:108-117`); the writer rejects non-finite or out-of-range
values (`mapfile.rs:491-540`). `generate` validates *all* stages before any I/O (`pipeline.rs:240-244`), keeps
every stage's layers in memory for the run (`pipeline.rs:259-313`), and writes one `{stage}-{key16}.tmap`.

**Cache keys [VERIFIED]**

| Key | Hashed material | Cite |
|---|---|---|
| stage (per-tile) | tag `tethys-cache-v1`, `SCHEMA_VERSION`, stage name, `code_version`, world param bytes, stage param bytes, seed, k, each input's (stage, layer, **file blake3**) | `pipeline.rs:189-213` |
| continent json | tag, schema, world bytes, seed, k | `pipeline.rs:387-397` |
| world | tag `tethys-world-v1`, schema, seed, playable/domain/broad-cell sizes, the five fixed grid constants, `world_map` bytes, then an ordered list of (stage name, code version, param bytes) | `pipeline.rs:593-622`; list built at `stages/broad.rs:1366-1444` |
| region | tag `tethys-region-v1`, world key, region index, each world sidecar's name + file hash, each broad tile under the region's halo + file hash | `pipeline.rs:628-651`, `stages/region.rs:449-467` |

Invalidation is by construction: a different key is a different file name; "files from earlier versions are
never read again" (README). File names carry only the first 16 hex digits (64 bits) of the key.

**Gaps against DESIGN §8.1**

- **[VERIFIED]** The whole world has *one* key. `REGION_CODE_VERSION` is a stage of the world key
  (`stages/broad.rs:1407-1411`), so a change to region code orphans the broad pass and history too. There is
  no partial invalidation and no notion of "this macroregion is final, that one is not".
- **[VERIFIED]** Some output-affecting settings are deliberately *not* hashed: the erodibility rule ("the rule
  is not in the world key, so two worlds differing only in it share a cache directory, and the sidecar is the
  last creation's", `world/erodibility.rs:23-24`), the uplift residual (`world/residual.rs:3-4`),
  `keep_uplift` (`world/mod.rs:177-183`). They only affect the diagnostic `uplift_epochs` sidecar today, but
  Phase 3 erosion was planned to read that sidecar. This directly conflicts with immutable,
  content-addressed caches.
- **[VERIFIED]** No model-artifact hash, artistic-profile hash or operator identity beyond integer code
  versions. Code versions are hand-bumped ("the cache key holds this number, not a hash of the code",
  `pipeline.rs:159-160`).
- No request de-duplication across processes: writes are temp-then-rename (`lib.rs:43-61`) so readers never see
  partial files, but two processes can compute the same file concurrently. Stale temp files are swept on start
  (`pipeline.rs:780-799`).
- Retention: `tethys cache size|prune` keeps the newest world per seed by file mtime
  (`world/mod.rs:1219-1248`); nothing bounds a single world's size except the 10 GiB free-space pause
  (`world/mod.rs:589-590, 1029-1072`).

**Reusable for the design:** the region key is already "parent hash + hashes of exactly the parent tiles my
halo reads" — the §8.1 pattern in miniature. `Sidecar` (`pipeline.rs:653-724`) is a keyed opaque blob whose
hash is chained into later keys; it is the natural carrier for shared-boundary contracts. **[PROPOSAL]**

### 3.4 `mapfile.rs`: the `.tmap` format

**Byte layout [VERIFIED]** (`mapfile.rs:1-18, 247-296`), little-endian, fixed order:

```
"TETHYSMF"                     8 bytes magic
schema_version                 u32   (1 = per-tile, 101 = world file)
engine_version                 str   (u16 length + UTF-8, <= 256 bytes)
stage                          str
stage_code_version             u32
seed                           u64
k_x, k_z                       i32, i32        (world files write 0,0)
metres_per_cell                f64
origin_x, origin_z             i64, i64        (blocks, north-west corner)
width, height                  u32, u32        (each 1..=4096)
param_hash                     [u8; 32]
cache_key                      [u8; 32]
[world files only] index_x, index_z   u32, u32 (region or broad-tile index)
n_inputs  u16, then n x { stage str, layer str, file blake3 [u8; 32] }     (<= 64)
n_layers  u16, then n x { name str, dtype u8 (0 f32, 1 u8, 2 u16*), offset u64, len u64 }   (<= 64)
payloads, row-major (north to south, west to east), raw little-endian
```
`*` u16 only in world files. "No field holds a timestamp, path or hostname."

Sidecar (`pipeline.rs:665-680`): `"TETHYSSC"`, schema u32, name str, world key `[u8;32]`, payload length u64,
payload. Each sidecar has its own bespoke payload layout with its own layout version (e.g. history sidecar:
`world/inputs.rs:20-30, 104-135`).

**Properties [VERIFIED]**

- **No compression.** Payloads are raw (`mapfile.rs:285-295`).
- **No embedded checksum.** Integrity is the blake3 of the whole file, held by *consumers* (`InputRef.hash`,
  region keys). Decode validates structure, lengths and offsets and never panics on hostile input
  (`mapfile.rs:307-441`), but a file with flipped payload bits decodes fine.
- Versioning is exact-match: any schema other than 1 or 101 is `BadSchema` (`mapfile.rs:316-320`). There is no
  forward/backward compatibility mechanism; "new version" means "new files".
- Grids wider than 4,096 are stored as 1,024-cell tiles (`mapfile.rs:32, 39, 542-598`).
- Units and meaning are *not* in the file; they live in the Rust `LayerSpec` constants.
- Whole-file read: `read` slurps the file and copies every layer (`mapfile.rs:397-420, 444-446`); there is no
  mmap or single-layer read. `OpenWorld::load` reads a 4-layer region file to use only `height`
  (`world/files.rs` `load_region_height`, `session.rs:348-357`).

**Corruption-detection gap [VERIFIED]:** on reopen, `WorldFiles::open` *re-hashes the broad tiles from disk*
and derives region keys from those hashes (`world/files.rs:61-100`); `world.pin` stores only the world key
(`tethys-jni/src/engine.rs:96-103`). Nothing stores the expected broad-tile hashes. A broad tile that is
damaged but still decodes therefore yields *new* region keys, so already-built regions are silently orphaned
and rebuilt from damaged parents, next to chunks generated earlier. This is the opposite of §8.1 "corruption
detection".

**Fit for DESIGN §8.5 ("extend … `.tmap`")**: adequate for additional dense rasters (bedrock, sediment,
discharge). Missing for: time/checkpoint index, per-layer units/nodata in-file, sparse graphs (reaches,
faults), i16/i32/f64 dtypes, compression, partial reads, content checksum, parent/boundary identity fields.
**[PROPOSAL]** Introduce a new header version (e.g. 201) with a self-describing layer table and trailer
checksum; keep readers for 1 and 101 untouched so byte pins survive.

### 3.5 `column.rs` and `world/sample.rs`: the shared column function

**Contract [VERIFIED]**: `Column { surface_y, water_y, material }` with `water_y == surface_y` meaning dry
(`column.rs:109-119`); `Material` ∈ {Soil=1, Sand=2, Gravel=3} (`column.rs:89-107`); `ColumnSettings
{ vertical_m_per_block=5.0, sea_level_y=64, min_y=-512, max_y=2031 }` (`column.rs:16-48`), explicitly
"never part of `WorldParams`, a stage parameter section or any cache key" (`column.rs:23-24`).

`column_from_height` (`column.rs:331-353`): `y = sea_level_y-1 + floor(h/vertical)`, clamped to
`[min_y+1, max_y]`; `h ≥ 0` → dry soil; `h < 0` → water to `sea_level_y-1`, sand above −150 m else gravel.

World sampling (`world/sample.rs:247-342`): `DetailSource.cell(dx,dz)` returns the region core value when that
region is loaded, else the bilinear broad value; `height_at` is bilinear over four detail cells;
`world_column` applies the rule. `tap_cells` gives the exact detail-cell range a block range reads
(`sample.rs:347-351`). The viewer profile, `serve /world/cell`, the block-scale report and LOD tiles all go
through `world_column` (`report/blocks.rs:15-17`; test `tethys-render/tests/game_columns.rs`).

**Consequences for the vision [VERIFIED unless marked]**

- Sub-cell terrain is a bilinear patch 16 blocks wide: no block-scale relief, cliffs, channels or shores can
  exist under this function. (The repo has a research note on this: `docs/research/2026-11-28-sub-cell-relief-findings.md`.)
- Water is a single global datum. Any ground below 0 m is flooded to sea level whether or not it connects to
  the sea; no lake can stand above sea level; no river has a surface. This is the central gap against
  VISION "water that actually belongs to the landscape" and DESIGN §8.4.
- 2.5D only: one surface per column.
- With 5 m/block: 576 blocks below sea level = 2,880 m, 1,967 above = 9,835 m **[VERIFIED-ARITH]**
  (`column.rs:38-47`); deeper seafloor clamps flat at `min_y+1`.
- Because `ColumnSettings` are outside every key and outside `world.pin`, changing `vertical_m_per_block` in
  `level.dat` changes all future chunks of an existing world with no refusal **[VERIFIED]**
  (`engine.rs:96-103` pin text has no column settings; `TethysChunkGenerator.java:47-50` persists the value in
  the generator codec, which is what actually protects it).

**Verdict:** the *discipline* ("one function, every consumer") is the thing to keep. The function itself must
be replaced by a richer sampler (surface, bed, water surface, flow, material stack, habitat). Keep the current
one as the legacy profile's sampler.

### 3.6 `world/mod.rs`: world creation and the region builder

**[VERIFIED]** `WorldConfig::resolve` reads sections `world_map`, `tectonics`, `physical`, `history`, `cut`,
`relief` cap fields, `seas`, `erodibility`, `uplift_residual`, `belts`, `rifts` plus the broad stage sections,
with several defaults that *depend on another section* ("under the proportional history …",
`world/mod.rs:102-161`). `create_world_reporting` runs history → cut → broad → write, reporting progress in
fixed percentage bands (`world/mod.rs:361-374, 408-455`). The viewer carries a second copy of these steps
(`world/mod.rs:406-407` note).

Builder (`world/mod.rs:459-1132`):

- `trait RegionJobs { side, dir, cached, skipped, build }`; `BuildControl` holds foci (player positions), a
  `demanded` set, per-region `RegionState` in a row-major `Vec`, a `Mutex` + `Condvar`.
- Workers repeatedly take "a demanded region first, then the queued one nearest any focus"
  (`world/mod.rs:823-835`) — an O(regions × foci) scan per pick.
- Free-space check before each region; pause below `min_free_bytes` (default 10 GiB), re-check every 10 s.
- A region whose build errors *or panics* is marked `Failed` and the rest continue (`world/mod.rs:1101-1122`).
- `wait(index)` blocks **with no time-out** until done/skipped/failed (`world/mod.rs:742-781`).
- Ocean-only regions are skipped and served by the broad pass (`stages/region.rs:23-25, 184`).
- Restart resumes from files already at their keyed paths (`world/mod.rs:972-988`).

**Scalability [VERIFIED]:** state is a dense `Vec` of `side²`; keys for all regions are computed eagerly
(`world/mod.rs:483-485`, `world/files.rs:32-35`). Fine at ≤32×32; structurally finite.

**Reuse [PROPOSAL]:** the queue semantics (demand > nearest-focus, disk backpressure, cancel, failure
isolation, resume) are exactly DESIGN §8.2's "bounded worker queue with backpressure and progress reporting".
Generalise `RegionJobs` from a square grid to sparse hierarchical job IDs with explicit dependencies
(L1 before L2 before L3), and add time-outs/cancellation to `wait`.

### 3.7 `world/session.rs`: the in-game session (`OpenWorld`)

**[VERIFIED]** `open` (`session.rs:208-271`): resolve config; set engine threads to all cores; `reopen` from
disk if the world directory exists and every broad tile/sidecar reads back, else `create`; then set threads to
`cores/4` and start a builder thread (64 MiB stack) running 2 region workers (`session.rs:82-94, 255-262,
724-762`). The full history is dropped after creation; only 14 coarse fields + edifices are kept and written
as the `history` sidecar so a reopen never re-runs tectonics (`session.rs:4-9, 820-855`; `world/inputs.rs`).

Memory model **[VERIFIED structure; VERIFIED-ARITH sizes]**:

| Held for the whole session | Size at the default 196,608 world |
|---|---|
| `Data.broad: Broad` — five `f32` layers + one `u8` over the whole broad grid (`session.rs:97-105`, `stages/broad.rs:244-282`) | 40.96 M cells × 21 B ≈ **0.86 GB** |
| `Data.inputs: RegionInputs` — 3 code arrays + 11 `f64` arrays over the 1,536² coarse domain (`world/inputs.rs:24-30`) | 2.36 M cells × 92 B ≈ **0.22 GB** |
| LRU of region core heights, 32 regions (`session.rs:79-82, 107-137`) | 32 × 768² × 4 B ≈ **75 MB** |
| per region build (transient): window (768+2·256)² = 1,280² cells, several layers | not sized from code |

At 294,912 blocks with the 32-block broad cell the broad grid is 9,472² and the same struct is ≈1.9 GB
**[VERIFIED-ARITH]**; the code switches to a 64-block cell above that width precisely "to bound the broad
pass's memory" (`params.rs:183-186`). **[DOC]** Peak process memory during creation of a default world:
6.3-6.75 GiB on an M2 Max (`.planning/CREATION-TIME.md`, 2026-12-07 rows). **[DOC]** Creation ≈ 580-620 s; a
land region ≈ 1.5 s (same file). The loading screen text says "about 5 minutes"
(`tethys-mod/src/main/resources/assets/tethys/lang/en_us.json`).

On disk **[VERIFIED-ARITH]**: a region file is 768² × (4+1+4+4) B ≈ 7.7 MB (`stages/region.rs:59-97`); 256
regions ⇒ ≤ ~2 GB if all were land. The history sidecar is ≈ 217 MB (`world/inputs.rs:24-30`).

What runs **inside the chunk callback** (`session.rs:447-463`): compute the detail-cell range → for each
region touched, LRU lookup under a `Mutex` (the LRU does `Vec::retain` and `Vec::remove(0)`,
`session.rs:116-136`) → if missing, `demand` + **block on the builder** (potentially a full region build),
then read and decode the whole region file → 256 × bilinear over 4 cells, each cell a `BTreeMap` lookup
(`sample.rs:282-293`). No simulation runs on the chunk thread; "a chunk thread can never be the builder's
deadlock partner" (`session.rs:14-18`). Non-waiting variants (`column_now`, `fill_chunk_lod`,
`fill_lod_tile`) fall back to the broad pass and report whether the result was exact
(`session.rs:465-555`).

Determinism rule **[VERIFIED]**: "a chunk never takes coarse heights for a region that will be built"
(`session.rs:11-13`), i.e. no provisional terrain in real chunks — already DESIGN §8.2's rule. LOD reads do
return provisional terrain by design (`docs/distant-terrain.md`).

Process-global state **[VERIFIED]**: `par::THREADS` is a global atomic that `open` overwrites
(`par.rs:10-21`, `session.rs:218-220, 257-260`); JNI progress is three process-wide atomics, "one world opens
at a time" (`tethys-jni/src/engine.rs:146-164`). Output never depends on either, but two sessions in one
process (Studio + compare, multiple dimensions) would fight over them.

Spawn (`session.rs:608-667, 891-1019`) runs the landmass census over the whole playable broad grid — fine
once per world, but an example of an O(world) query that has no meaning in an unbounded world.

### 3.8 Seams and boundary handling (what exists)

**[VERIFIED]** The seam strategy is "parent owns everything non-local":

- Broad pass computes, for the whole world at once: crust/isostasy, periodic flexure, open-sea connectivity,
  shelves, an exact uncapped zone-depth distance field, and two per-event tables (band half-widths, oldest
  smoothing widths) because "belts wider than twice a region's margin are common … so no window could measure
  these itself" (`stages/broad.rs:1-24`).
- A region reads history fields by world position under the world salt, the broad crust by cubic B-spline
  with a 2-cell halo, and the tables; "every input of a cell depends only on the cell's world position, and
  uplift and relief take exact window sums and world-keyed noise, so a region's bytes depend only on the world
  and its index" (`stages/region.rs:7-21, 56`). `grid::exact_box_sum` uses a 2²⁴ fixed-point scale so window
  sums are origin-independent (`grid.rs:124-133`).
- Tests: one window over 3×3 cores equals the nine cores bit for bit (`tests/world.rs:2461`); regions built in
  any order "meet without seams and match the broad pass" (`tests/world.rs:2521`); 1 vs 4 workers and restart
  (`tests/world.rs:3195`); `check_world_determinism` builds NW→SE on 1 worker and SE→NW on N and compares
  trees (`determinism.rs:240-295`).
- Metrics: `report::world::seams` compares height steps across each shared region edge with steps just inside
  (bar: 1.1× + 1 m, `report/world.rs:60-61, 421-434`); the "swap" statistic compares each region with the broad
  pass in 8 km windows (≤50 m mean, ≤150 m max, `report/world.rs:51-56, 577`). **[DOC]** 2-3 of ~300-330 edges
  over the bar, excess ≤5.6 m (`.planning/PROJECT.md:162`).

**Why this does not yet answer DESIGN §3:** every quantity above is either local or precomputed globally by
the parent over the entire finite world. Drainage is neither: a river's discharge at a region edge depends on
an unbounded upstream area. The existing design has never had to exchange a flux across a boundary. The
halo-and-crop mechanics, world-position-keyed noise and exact window sums are reusable; the "parent solves it
for the whole world" step is what must become "parent solves it for a bounded macroregion with explicit
interface contracts". **[PROPOSAL]**

**Notable prior decision [VERIFIED]:** `.planning/PROJECT.md:118` DEC-02: "*Rejected:* endless land via a
coarse-to-fine hierarchy … research-grade seam and basin-termination problems." DEC-P22-01 chose the finite
world "over an infinite world of overlapping regional simulations". The new vision reverses both; that should
be an explicit, recorded owner decision.

### 3.9 Determinism contract and enforcement

| Mechanism | Cite | Status |
|---|---|---|
| "Output bytes depend only on (seed, k, parameters)" | `lib.rs:1-2` | **[VERIFIED]** stated |
| Only RNG: counter-based splitmix64 `hash(seed, salt, cx, cz, i)`; exact 24-bit unit floats | `hash.rs:6-27` | **[VERIFIED]** |
| Gradient noise from floor/mul/add only | `noise.rs:1-4` | **[VERIFIED]** doc header |
| Clippy `disallowed_methods` on every `f32/f64` transcendental, `powi`, `mul_add`, `Instant::now`, `SystemTime::now`; `disallowed_types` `HashMap/HashSet`; `deny` in the engine crate | `tethys-engine/clippy.toml`, `tethys-engine/Cargo.toml` `[lints.clippy]` | **[VERIFIED]** engine crate only |
| `libm` for transcendentals; `blake3` with the `pure` feature (no SIMD/asm variance) | `tethys-engine/Cargo.toml` | **[VERIFIED]** |
| Threading helpers split contiguous ranges and join in order; float reductions stay with the caller | `par.rs:1-83` | **[VERIFIED]** |
| Dev profile `opt-level = 3`, release `lto = thin, codegen-units = 1`; comment asserts float results do not depend on opt level | `Cargo.toml` | **[VERIFIED]** config; claim itself **[ASSUMPTION]** |
| Exact toolchain pin 1.98.1; `gate.sh` refuses any other rustc/cargo/clippy/rustfmt | `rust-toolchain.toml`, `scripts/gate.sh:1-21` | **[VERIFIED]** |
| Visit-order check: 3×3 continents in shuffled orders + fresh process, blake3 of every file | `determinism.rs:27-205`, `tethys-cli/tests/determinism.rs` | **[VERIFIED]** |
| World check: two build orders, two worker counts | `determinism.rs:240-295` | **[VERIFIED]** |
| Cross-platform: 6 native runners (Linux/Windows/macOS × x86_64/aarch64), fixed set = 54 per-tile + 44 world files, manifests diffed | `.github/workflows/ci.yml:21-115`, `.github/scripts/eng08-fixed-set.sh` | **[VERIFIED]** config; results not checked |
| Byte pins of legacy/kinematic/physical histories and broad heights | `scripts/gate.sh:15-16, 105-111`, `tests/world.rs:1459-1618` | **[VERIFIED]** exist (`#[ignore]`d, run by `gate.sh pins`) |

Weak points **[VERIFIED]**:

- CI `push` trigger is `main` and `gsd/**` only (`ci.yml:8-12`); pushes to `feat/kinematic-engine` do not run
  it (only manual `workflow_dispatch`).
- Most world tests are `#[ignore]` (minutes each); plain `cargo test` does not exercise the world path's
  determinism (`tests/world.rs:599-3195`).
- The bans cover `tethys-engine` only. `tethys-render` (hillshade, used by the "swap" statistic via
  `Shade`) and the viewer use std float maths freely (`tethys-viewer/src/terrain.rs:245-246`). Display-only
  today; anything moved from render into a cache would need the same bans.
- Determinism covers *files*. Column sampling is deterministic given files, tested Rust-side and Java-side
  (`TethysWorldTest.fillOrderDoesNotChangeResults`), but nothing hashes generated chunks.
- LOD paths are intentionally order-dependent (broad vs region depending on build progress).

**Verdict: RETAIN all of it.** It is the project's strongest asset and matches DESIGN §8.1's "standard CPU
numerical profile remains the canonical release path".

### 3.10 `report*`: existing quantitative baselines

**[VERIFIED]** (module headers and public items; algorithms not re-derived)

| Module | Measures | Path |
|---|---|---|
| `report.rs` | Per-continent counted checks: `coast_step` (≤400 m within 3 cells of coast), `enclosed_water` cause, `belts_traced`, `criterion5`, determinism; slope classes, band widths, fold bands, wedge shortening, regime shares; `world_gate` (outline compactness, travel, collisions) | per-tile + world history (`report.rs:54-133, 372, 1787-1856`) |
| `report/world.rs` | Land share, landmass census (continent ≥ 40,000 km²), islands by origin, hypsometry, ranges, **seams**, **swap**, level uplands/plateaus, headroom, plumes, swells, hotspot chains, stalls | world |
| `report/breathe.rs` | Continent count/size shares, sea gaps, land spread, open coast, plate-speed windows, stall bars, onset places | world history |
| `report/passes.rs` | Long belts, **pass height per transect via union-find**, gentlest-route grade, belt-front profiles and rises | world broad grid |
| `report/islands.rs` | Landmasses by size band, sea gap to larger landmass, mid-size islands (100-1,000 km), arc-chain continuity | world |
| `report/blocks.rs` | **Block-scale roughness as the game builds it**: 272-block windows through `world_column`, slope/relief/cap statistics per tectonic setting | world regions |
| `report/interiors.rs` | Dome candidates on cratons | world |
| `report/body.rs`, `rifts.rs`, `uplift.rs`, `cut_options.rs` | Belt body height/width, rift floors vs McKenzie, uplift budget by rate class, alternative cuts | world |

CLI printing/CSV/PNG side: `tethys-cli/src/world_report.rs` (2,645 lines), `*_out.rs`. All are "measurement
only; moves no world bit".

**Relevance:** these already implement several VISION §8 "gameplay"/"aesthetic" proxies — passes and their
grades, sea-crossing gaps, island counts, buildable-slope classes, block-window relief. They are a ready
*legacy baseline* for DESIGN M0 and for "compare baseline vs candidate". Missing entirely: anything
hydrological (the README's "zero leaking rivers" check is planned, not built), mass budgets, climate.
Limitation: most take a `&World` (the in-memory finite world) or a square `PlayableGrid`
(`report/passes.rs:70-93`), so they assume a single bounded grid; they will need a "measure this macroregion"
adapter. **RETAIN.**

### 3.11 `tethys-cli`

**[VERIFIED]** Commands (`tethys-cli/src/main.rs:49-104`): `generate`, `check-determinism` (per-tile, or
`--world`), `report` (per-tile, or `--world` with ~12 diagnostic outputs: `--cuts-out`, `--uplift-out`,
`--preview-out` (+ what-ifs, intervals, pins, residual, drainage dumps, `--height-variant`), `--body-out`,
`--rifts-out`, `--blocks-out`, `--keep-uplift`), `render` (per-tile layer, or `--world` overview / `--tile` /
`--region`), `layers`, `manifest`, `serve`, `world-tectonics`, `sheet`, `world generate|regions`,
`cache prune|size`. Dependencies: clap, axum (http1/query/json, no TLS), tokio (rt/macros/net), serde_json.

`serve` (`tethys-cli/src/serve.rs:1-7, 119-145`): binds 127.0.0.1 only, Host allow-list and same-origin guard,
CSP header; routes `/` (JSON twin of a view), `/cell`, `/map.png`, `/legend.png` (PNG or JSON sidecar by
`Accept`), `/world`, `/world/cell`, `/world/map.png`. Single-threaded tokio runtime with `spawn_blocking`;
a `gen_lock` mutex serialises generation (`serve.rs:36-41, 121, 380`). World routes only *read* a world already
in the cache (`serve/world.rs:1-6`); every height is returned with its Minecraft surface y.

**Gaps:** no `compare`, no dataset export, no evolution/timeline commands (all DESIGN §8.5 proposals).
`world-tectonics` and `sheet` are developer one-offs that bypass the cache. `report --world` has become a
grab-bag of phase-specific flags. **Verdict: RETAIN and extend;** the agent-twin pattern (every view a URL
with a JSON twin and a JSON sidecar per image) is directly what DESIGN §8.5 asks to preserve.

### 3.12 `tethys-render`

**[VERIFIED]** Pure-CPU render core: layer → colour index → RGBA at one pixel per cell → PNG + JSON sidecar
(`tethys-render/src/lib.rs:1-3`); colour maps viridis/vik (third-party tables), cyclic, categorical,
elevation; NW hillshade; legend drawn with an embedded 8×8 bitmap font; `encode_png` via the `png` crate.
`world.rs` implements the three-level LOD atlas (overview ≤2,048 px, broad chunks of 1,024 cells, region
tiles) with one-cell aprons so tiles meet without a line and a single colour range per world
(`tethys-render/src/world.rs:1-15`; LOD selection in `tethys-engine/src/world/sample.rs:22-118`).
`cell.rs` reads one cell across all stages; `profile.rs` samples a cross-section through the column rule;
`view.rs` gives canonical query strings.

Layer registry reality **[VERIFIED]**: there are two. `catalogue::layers_json` walks the per-tile `PIPELINE`
only (`tethys-render/src/catalogue.rs:10-50`); the world path's layers are a hard-coded two-variant enum
`WorldStage { Broad, Region }` over `BROAD_LAYERS` (6) and `REGION_LAYERS` (4)
(`tethys-render/src/world.rs:36-58`). World tectonic-history fields are not viewable in the world view
(backlog phase `999.1-world-tectonics-layers-in-world-view`). DESIGN §8.5's "current layer registry" is
therefore weaker than it sounds. **Verdict: RETAIN;** unify the two registries **[PROPOSAL]**.

### 3.13 `tethys-viewer`: actual architecture and limits

**Technology [VERIFIED]**: `eframe 0.37` with the `wgpu` backend feature (lock: wgpu 30.0.2, winit 0.30.13),
`default_fonts` off for licence reasons (`tethys-viewer/Cargo.toml`). There is **no direct wgpu, shader or
custom render-pass code** in the crate (`grep` for `wgpu|wgsl|shader` in `tethys-viewer/src`: no hits). All
drawing goes through `egui::Painter`.

Three apps selected at start-up (`tethys-viewer/src/main.rs:58-102`):

1. **`WorldApp`** (default): the finite world on an `egui::Scene` pan/zoom canvas; textures uploaded with
   `ctx.load_texture` — one overview, ≤16 broad chunks, ≤48 region tiles (`world_app.rs:36-39, 322-378,
   710-727`). A *session thread* creates the world and runs the region builder; a *render thread* draws tiles
   from files and answers cell/profile requests (`world.rs:1-6, 652-663`). Shows creation stages with cancel,
   region-state overlay, low-disk banner, parameter form generated from the engine's resolved defaults
   (`params.rs:1-4`), cell inspector, cross-section tool, "Minecraft units" toggle, layer/colour-map/range/
   hillshade controls.
2. **`App`** (`--tile`/`--k`): per-continent stage/layer browser with agent-URL and `tethys render` command
   copy (`app.rs`, `view.rs:188-197`); one worker thread that coalesces jobs to the newest of each kind
   (`worker.rs:1-4`).
3. **`SavedApp`** (`--terrain a.tmap [--compare b.tmap]`): A/B relief of two aligned height tiles with a shared
   camera and datum (`terrain.rs:338-404`).

**The "3D relief" [VERIFIED]** (`terrain.rs`): a *snapshot* of the current 2D footprint is sampled once into a
texture of ≤1,025² pre-shaded colours and a mesh of ≤385² vertices (`terrain.rs:9-10, 71-119`). Each time the
camera changes the mesh is **re-projected on the CPU** with an orthographic yaw/pitch transform and emitted as
an `egui::Mesh` of screen-space triangles, drawn far-to-near (`terrain.rs:244-286`). There is no depth buffer,
no perspective, no camera position (orbit + zoom only), no lighting beyond the baked shade, no water surface,
no streaming. Footprints over nine regions fall back to broad heights (`world.rs:865-888`). Source data is the
400 m cell grid, never blocks.

**Limits against the Studio wish-list**

| Wanted | Today | Reusable? |
|---|---|---|
| Continental → block seamless zoom | 2D: three LOD levels down to 400 m cells; nothing finer exists in the data | LOD selection and apron logic yes; needs levels below the detail cell |
| First-person / free camera | None | No |
| Voxel rendering | None (README lists "Blocky 3D view" as planned phase 6; no code) | No |
| Overlays | One raster layer at a time + region-state rectangles; no vector overlays (rivers, faults, boundaries) | Painter-based vector overlay is easy to add |
| Timeline | None; no time-indexed data exists | No |
| Headless screenshots | Viewer cannot run headless. 2D PNGs only via `tethys render` / `tethys serve` (CPU render core) | 2D yes; 3D needs an offscreen wgpu path |
| Baseline vs candidate | `--terrain/--compare` A/B for single tiles | Yes, concept and alignment check |
| Shares sampler with Minecraft | Profile and inspector go through `world_column`; tested (`tethys-render/tests/game_columns.rs`) | Yes — keep this test as the contract |

**Verdict [PROPOSAL]:** keep eframe/egui as the Studio shell (panels, forms, inspector, session/render worker
split, agent URLs). Replace `terrain.rs` with a real wgpu renderer (egui-wgpu paint callback or an owned
surface) with depth, perspective, chunked LOD meshes/voxels and an offscreen target for headless captures.
Remove the duplicated world-creation sequence (`world/mod.rs:406-407` note) by driving the engine's session
API directly. Confidence: medium (depends on Studio ambitions agent's findings).

### 3.14 `tethys-jni`

**[VERIFIED]** `cdylib`, `jni 0.22.4`. Fourteen exports on `dev.tethys.nativebridge.TethysNative`
(`tethys-jni/src/lib.rs:71-418`): `selfTest`, `create`, `progress`, `fillChunk`, `fillChunkLod`,
`fillLodTile`, `columnAt`, `columnNow`, `findSpawn`, `warm`, `peakResidentBytes`, `setFoci`, `builderState`,
`destroy`.

- **Panics/errors:** every export runs inside `with_env(..).resolve::<ThrowTyped>()`; Rust panics become
  `TethysPanicException`, engine errors `TethysEngineException`, old saves `TethysOldSaveException`
  (`lib.rs:1-7`, `error.rs:15-27`). Unwinding panic strategy is required.
- **Handles:** `i64` ids in a `RwLock<BTreeMap<i64, Arc<OpenWorld>>>`, never pointers; in-flight calls hold
  their own `Arc`, so `destroy` cannot free under them (`engine.rs:1-6, 190-206`).
- **Memory ownership:** Java allocates the arrays (`int[256]`, `int[256]`, `byte[256]` for a chunk;
  `int[3072]` for a LOD tile); Rust validates lengths and copies in (`lib.rs:41-58, 169-240`). No direct
  buffers, no shared memory.
- **Threading:** exports are re-entrant; chunk calls may block on the builder. World creation runs on a
  dedicated 64 MiB-stack thread (`lib.rs:89-113`).
- **`world.pin`** (`engine.rs:26-143`): `<save>/tethys/world.pin`, text, five lines:
  `tethys world pin v2` / `engine <CARGO_PKG_VERSION>` / `schema <SCHEMA_VERSION>` / `seed <u64>` /
  `world_key <64 hex>`. Identical → accept; first line `tethys world pin v1` → `OldSave` (refused, nothing
  touched); anything else → `WorldPin` error ("refusing to build it again under new keys"); absent → written
  atomically. Overrides are restricted to seven sections (`engine.rs:35-43`) — narrower than what
  `WorldConfig::resolve` reads (`cut`, `seas`, `belts`, `rifts`, `erodibility`, `uplift_residual` are not
  reachable from the game, so in-game worlds cannot use e.g. `--preset breathe`-adjacent sections beyond
  `history`).

**Pin semantics worth knowing [VERIFIED]:** because the world key includes every stage code version, *any*
engine release that bumps a code version makes every existing save unopenable (hard refusal, by design). There
is no multi-version engine, no "open with the profile this save pins". DESIGN §8.1's "existing worlds continue
with the original backend" is not something the current mechanism can do; it can only refuse.

**Verdict:** RETAIN the boundary discipline (typed exceptions, registry handles, length-checked arrays, API
pinned by `TethysWorldTest`). REFACTOR the surface into a versioned query API; consider direct `ByteBuffer`s
once payloads grow beyond three planes. **[PROPOSAL]**

### 3.15 `tethys-mod` (NeoForge 1.21.1, Java 21)

**[VERIFIED]**

- **Generator:** `TethysChunkGenerator extends NoiseBasedChunkGenerator` "so TerraBlender and `ChunkMap`
  treat it like a vanilla noise generator, and bypasses the noise fill, surface rules and carvers"
  (`TethysChunkGenerator.java:33-38`). Codec fields: `biome_source`, `settings`, `vertical_m_per_block`
  (default 5.0), `overrides` (JSON string) (`:43-51`).
- **Blocks produced:** bedrock at `minY`, stone, a 4-block cap of grass+dirt / sand / gravel, water up to
  `waterY`, air (`:54-66, 225-242`). Nothing else. Heightmaps `OCEAN_FLOOR_WG` and `WORLD_SURFACE_WG` are
  filled directly (`:196-211`). `buildSurface` and `applyCarvers` are empty (`:265-281`).
- **JNI calls per chunk:** `createBiomes` calls `fillChunk` (and `columnAt` for any out-of-chunk neighbour the
  climate sampler touches), then `fillFromNoise` calls `fillChunk` again (`:141-162, 176-188`);
  `getBaseHeight`/`getBaseColumn` call `columnAt` (`:245-263`). So it is **not** "one JNI call per chunk".
- **Biomes:** vanilla `minecraft:multi_noise` with the `minecraft:overworld` preset
  (`data/tethys/worldgen/world_preset/tethys.json`), fed by `SpikeClimate`: continentalness, erosion and depth
  derived from column heights; **temperature, humidity and weirdness are seeded hash noise**
  (`spike/SpikeClimate.java` header). Explicitly a stand-in ("replaced by engine climate in Phase 4").
  Structure placement and `/locate biome` still read the all-zero noise router (`:136-139`).
- **Dimension:** `min_y −512`, `height 2544` (top y 2031), sea level 64, aquifers off, ore veins off, empty
  surface rule, noise router all zeros (`data/tethys/dimension_type/tethys_overworld.json`,
  `data/tethys/worldgen/noise_settings/tethys.json`). Nether and End are vanilla.
- **World creation UI:** a world *preset* only ("World Type: Tethys"); no custom create-world screen. Client
  code draws creation progress under the vanilla loading screen by polling `progress` (`TethysClient.java`
  header; language keys in `en_us.json`). Phase directory `02.2.1-in-game-world-creation-ui` exists in
  `.planning/phases` — status not checked **[ASSUMPTION: not built into the mod sources read]**.
- **Lifecycle:** bind on `ServerAboutToStart`; open on overworld `LevelEvent.Load`; engine picks spawn and
  pre-builds regions within 512 blocks; each second sends all overworld player positions as builder foci
  (`Tethys.java:56, 124, 145, 199-219`). Cache lives in `<save>/tethys/`.
- **Natives:** one pinned Docker image cross-builds six targets (zig 0.16.0 + cargo-zigbuild 0.24.1 for
  Linux glibc 2.17 and macOS 13.0; cargo-xwin 0.23.1 for Windows), packed as an LZ4-framed zip with SHA256SUMS
  (`tethys-mod/docker/Dockerfile.natives`, `build-natives.sh:34-41, 78-81`); extracted to
  `<game dir>/.tethys/natives/<hash>/` on the generating side only.
- **Tests:** JUnit boundary tests (`TethysWorldTest`, `TethysNativeTest`, `NativeLibraryTest`,
  `TethysProgressTest`, `BuilderMonitorTest`, `DatapackConsistencyTest`); real-world tests gated by
  `-Ptethys.testWorld` (`build.gradle:93-101`). `runProbeServer` is a headless dedicated-server check that
  samples a 129×129 column grid and a biome grid and writes `verdict=` (`probe/TethysProbe.java`).
  There is **no Docker-based game test**; Docker is used only for building natives.
- **Biome-mod spike:** `-Ptethys.bioPack` copies exactly `TerraBlender-neoforge-1.21.1-4.1.0.8`,
  `lithostitched-1.8.0-neoforge-21.1`, `regions-unexplored-0.6.2-neoforge-21.1` into the probe run
  (`build.gradle:116-120`); the mod ships a `terrablender` dimension-type tag
  (`data/terrablender/tags/dimension_type/overworld_regions.json`). **[DOC]** README: 98 biomes with the pack vs
  48 without.
- **LOD hooks:** a `dh` source set builds a separate `tethys_dh` mod against a local Distant Horizons ≥3.3 jar
  (`src/dh/…/RustLodGenerator.java`, `src/dh/resources/META-INF/neoforge.mods.toml`); modes
  hybrid/terrain/off; uses DH internals (`DhInternals`) to request re-generation of tiles filled from the
  broad pass (`docs/distant-terrain.md`). Voxy is served by an **external** add-on repo
  (`~/repos/mine/JavaApps/TethysVoxy`) through `fillLodTile` and `spikeSampler()`, whose signatures are pinned
  by a test (`TethysWorldTest.theTethysVoxyAddOnsEntryPointsAreWhereItLooksForThem`).
- **Streams Reflowing:** no reference anywhere in the repository **[VERIFIED by absence in files read;
  not exhaustively grepped — ASSUMPTION]**.

**Blocks to the vision:** no biome authority (physical climate → biome keys), no water beyond sea level, no
features tied to geology, structures placed against a zero noise router, vertical scale mutable per save,
generator class hierarchy tied to `NoiseBasedChunkGenerator`. **Verdict: REFACTOR;** keep packaging, binding
lifecycle, probe, and the LOD entry-point pattern.

### 3.16 CI, gate and tests

Covered in §3.9. Additional **[VERIFIED]** facts: three CI jobs after `hashes`/`compare` — `natives` (Docker
build, uploads the archive) and `jni` (six runners run the Gradle tests *from the archive* and verify the
macOS arm64 dylib signature) (`ci.yml:117-187`). Actions are pinned by commit SHA. `gate.sh eng08 [BASE_REF]`
compares the working tree's manifest with a base ref's built from `git archive` (`gate.sh:17-19`).

Test inventory (counts of `#[test]` from `grep -c`): engine `column.rs` 12, `continent.rs` 25, `preview.rs` 7,
plus `tectonics.rs`, `uplift_relief.rs`, `world.rs` (≈70 functions, majority `#[ignore]`); CLI
`determinism` 1, `manifest` 3, `render` 9, `report` 4, `serve` 20, `sheet` 2, `world` 1; render `cell`,
`profile`, `world_tiles`, `game_columns` (ignored, creates a real world).

### 3.17 Dependencies and licences

**[VERIFIED]** Direct dependencies (manifests) and locked versions (`Cargo.lock`):

| Crate | Used by | Locked |
|---|---|---|
| blake3 (`pure`) | engine | 1.8.7 |
| libm | engine | 0.2.16 |
| serde (`derive`), serde_json | engine, render, cli, viewer | 1.0.229 / 1.0.154 |
| libc (unix only: `statvfs`, `getrusage`) | engine | 0.2.191 |
| png | render, cli dev-dep | 0.18.1 |
| clap (`derive`) | cli, viewer | 4.6.8 |
| axum (tokio, http1, query, json) | cli | 0.8.9 |
| tokio (rt, macros, net) | cli | 1.54.1 |
| eframe (wgpu, accesskit, clipboard, system_fonts, x11, wayland) → egui, wgpu, winit | viewer | 0.37.0 → 0.37.0, 30.0.2, 0.30.13 |
| jni | jni | 0.22.4 |

The engine has four runtime dependencies and no parallelism crate (std threads only).

Licences as *recorded in the repo* **[VERIFIED]**: `LICENSE` is All Rights Reserved (proprietary).
`THIRD_PARTY.md` records only embedded assets with source, licence and sha256: viridis (CC0), vik / Scientific
colour maps (MIT, notice reproduced), font8x8_basic (public domain "taken at face value"); allowed list:
MIT, Apache-2.0, BSD, ISC, Zlib, CC0, 0BSD, public domain. **Crate licences are not recorded or checked
anywhere** — no `deny.toml`/`about.toml`; `THIRD_PARTY.md` says crates "are covered by their own licences and
`Cargo.lock`". The Undiscovered Worlds reference is flagged GPL-3.0, ideas only (README). **[ASSUMPTION]** the
direct crates above are MIT/Apache-2.0/CC0-family; not verified here. **[PROPOSAL]** add `cargo-deny` before
introducing ML/inference or geodata crates.

---

## 4. Hard-wired assumptions that block the new vision (consolidated)

| # | Assumption | Evidence | Blocks |
|---|---|---|---|
| A1 | One bounded square world per seed; region index `(u32,u32)` in a dense grid; all per-region state in row-major `Vec`s | `params.rs:215-218`; `world/mod.rs:668-679, 972-983`; `world/files.rs:27-35`; `session.rs:103-104` | Infinite world, L0-L4 hierarchy |
| A2 | Tectonics on a torus sized for a cheap periodic FFT; playable square "cut" out afterwards | `params.rs:210-224`; `torus.rs:1-6`; `world/cut.rs:1-18` | Coordinate-addressable L0 scaffold; adjacent macroregions |
| A3 | Parent (broad) pass is a single in-memory array over the whole world, kept resident in the game | `stages/broad.rs:244-282`; `session.rs:97-105` | "No mandatory global allocation" (DESIGN §3 L0); memory budget |
| A4 | Nothing is exchanged across region edges; non-local = solved globally | `stages/region.rs:7-21`; `stages/broad.rs:1-15` | Shared boundary contracts with fluxes; cross-region rivers |
| A5 | One world key = all stage code versions + all params | `pipeline.rs:593-622`; `stages/broad.rs:1366-1444` | Per-region immutability, partial invalidation, multi-backend saves |
| A6 | Some output-affecting settings intentionally unhashed | `world/erodibility.rs:23-24`; `world/residual.rs:3-4`; `world/mod.rs:177-183` | Content-addressed caches (§8.1) |
| A7 | Only cross-language data: `(surface_y, water_y, material)`; water = sea level | `column.rs:109-119, 343-345`; `tethys-jni/src/engine.rs:45-50` | §8.3 climate/habitat API, §8.4 `HydrologyQuery`, gameplay water |
| A8 | Finest data is a 400 m cell; blocks are bilinear | `params.rs:201`; `world/sample.rs:306-328` | L3 local synthesis, playable feature widths (VISION §5) |
| A9 | Scale is two global constants (25 m/block horizontal, linear 5 m/block vertical at column time) | `params.rs:203`; `column.rs:17, 333` | Art-directed, topology-aware scale transform (§7.1) |
| A10 | `.tmap` = dense 2D raster at one time; ≤64 layers; f32/u8/u16; no checksum/compression/graphs | `mapfile.rs:1-18, 35-39, 285-295` | Checkpoints/timeline, reach graphs, sediment packages (§4, §8.5) |
| A11 | Single present-day snapshot: history is run, reduced to present fields, dropped | `session.rs:4-9, 834-835`; `world/inputs.rs:1-9` | Coupled evolution with checkpoints; timeline scrubbing |
| A12 | Pin can only accept-identical or refuse | `tethys-jni/src/engine.rs:108-143` | "Existing worlds continue with the original backend" |
| A13 | Process-global thread count and progress atomics | `par.rs:10-21`; `tethys-jni/src/engine.rs:146-164` | Studio hosting several sessions/compare views |
| A14 | Two separate layer registries (per-tile `PIPELINE`, world enum) | `tethys-render/src/catalogue.rs:10-50`; `tethys-render/src/world.rs:36-58` | "consume the same layer registry" (§3, §8.5) |
| A15 | Viewer 3D is CPU-projected egui mesh; no headless | `tethys-viewer/src/terrain.rs:244-286` | Studio 3D/first-person/voxel/headless |
| A16 | Chunk threads block indefinitely on region builds | `world/mod.rs:742-781`; `session.rs:323-344` | Clear wait/prepare state and cancellation (§8.2) |

---

## 5. Where DESIGN.md §2 (and related sections) is wrong or outdated

| DESIGN.md statement | Reality | Evidence |
|---|---|---|
| Baseline is "endless ocean containing independently simulated finite continents" | Superseded 2026-11-25 (DEC-P22-01). The shipped path is one finite world with many continents from one shared plate history. The per-continent pipeline is a test harness; the mod cannot open per-continent saves | `.planning/PROJECT.md:117,161`; `tethys-jni/src/engine.rs:3,29-32,108-121`; `Tethys.java` `old_save` handling |
| Pipeline is `tectonics → crust → uplift → relief → erosion_preview` | True only for the per-tile path. World path: history → cut → broad (800 m) → regions (400 m); the world erosion preview is a separate, unhashed diagnostic | `stages.rs:19-20`; `world/mod.rs:408-455`; `world/preview.rs:1-7` |
| "README default 50 m/block, 8-block cells (400 m)" | 25 m/block, 16-block cells, on this branch **and on `main`** | `params.rs:67-69, 203`; `continent.rs` test `default_continents_are_400_m_cells…` |
| "current documented height to Y=1024"; "5 m/block and Y=−512..2031 are alternatives, not current facts" | Both are current facts in code: vertical 5 m/block; dimension −512..2031 (height 2544). Y=1024 survives only in README/ROADMAP text | `column.rs:16-48`; `tethys_overworld.json`; `noise_settings/tethys.json`; `TethysChunkGenerator.java:40` |
| "one JNI call per chunk" | Two `fillChunk` calls per chunk (biomes, fill) plus `columnAt` for neighbours/base height; 14 exports including non-waiting LOD reads | `TethysChunkGenerator.java:141-188, 245-263`; `tethys-jni/src/lib.rs:71-418` |
| "Preserve the legacy independent-continent path for … existing saves" | No such saves can be opened today (pin v1 is refused). There is nothing in-game to preserve on that path; "legacy" for players is the finite world | `tethys-jni/src/engine.rs:108-121` |
| "`world.pin` … extend pinning" | Pin is 5 text lines keyed on the whole-world key; it is accept-or-refuse and excludes column settings | `tethys-jni/src/engine.rs:96-143` |
| "Use atomic writes and checksums" (implied partly present) | Atomic writes exist; no checksum inside `.tmap`/sidecars; a decodable damaged parent silently re-keys children | `lib.rs:43-61`; `mapfile.rs:307-441`; `world/files.rs:61-100` |
| "Extend the current layer registry" | Two disjoint registries; world tectonic fields not exposed | §3.12 |
| §3 "compare three designs in M0: independent continents, finite multi-landmass super-regions (first migration), hierarchical" | Design 2 is **already built and is the product**: a finite multi-landmass macroregion with ocean border, parent/child passes, seam and order tests. M0 should treat it as the baseline, not as the first migration | §3.8 |
| §3 hierarchical regions as an open option | Previously *rejected* by the owner (DEC-02) and again when choosing the finite world (DEC-P22-01). Needs an explicit reversal on record | `.planning/PROJECT.md:118,161` |
| §8.3 Regions Unexplored 0.6.3 "candidate"; TerraBlender "older ≤0.5.9" path | A spike already ran RU **0.6.2** with TerraBlender 4.1.0.8 **and** Lithostitched 1.8.0 through the vanilla multi-noise source; the mod extends `NoiseBasedChunkGenerator` specifically for that hook | `build.gradle:116-120`; `TethysChunkGenerator.java:33-38`; README "Compatibility" **[DOC]** |
| §8.3 LOD "e.g. Voxy, later others" | A Distant Horizons add-on source set exists in-repo; Voxy is served by an external add-on with a pinned API | `tethys-mod/src/dh/`; `docs/distant-terrain.md`; `TethysWorldTest` |
| §2 "cross-platform determinism CI, according to README" | Exists and is thorough, but its push trigger excludes this branch | `.github/workflows/ci.yml:8-12` |
| §2 viewer implied as a general inspection tool for new fields | 2D atlas + orthographic CPU relief snapshot; no timeline, no vector overlays, no headless | §3.13 |
| "Before code changes, inspect `.planning` …" | `.planning` holds the superseding decisions and a creation-time ledger; README is not authoritative for either branch | `.planning/PROJECT.md`, `.planning/CREATION-TIME.md` |

Statements that are **correct**: crate list and roles; Java 21 / NeoForge 1.21.1 (`gradle.properties`:
`neo_version=21.1.267`); `erosion_preview` is analytical and read by no stage; ARR licence; byte-identical
determinism is a real, enforced property.

---

## 6. What the design can reuse, and what it will collide with

**Reuse directly [PROPOSAL, grounded in the cited code]**

1. Determinism substrate and CI (§3.9) — unchanged.
2. Halo-and-crop regions with world-position-keyed noise and exact window sums (§3.8) → L2/L3 tile mechanics
   ("deterministic origin, halo, … defined crop/stitch rule", DESIGN §7.2).
3. Region key = parent key + hashes of parent artefacts read (§3.3) → §8.1 "boundary/parent hashes".
4. `Sidecar` as keyed non-raster artefact → boundary contracts, reach graphs.
5. `BuildControl`/`build_regions` queue (§3.6) → §8.2 worker queue; `column_now`/`exact` flag → LOD policy.
6. `check_world_determinism` (two orders × worker counts × tree hash) → the §3 "two-region seam test" harness,
   nearly verbatim.
7. `report::world::seams`, `swap`, `passes`, `islands`, `blocks` → baseline and regression metrics (§3.10).
8. CLI/serve agent-twin pattern; CPU render core; `--terrain/--compare` A/B.
9. JNI boundary discipline; Docker natives; probe server; DH/Voxy entry-point pattern.

**Collisions to plan for**

- *Byte-pin culture vs additive backends.* The repo protects old bytes by conditionally hashing new sections.
  A second backend should get its own key domain tag and directory, not more conditionals. **[PROPOSAL]**
- *"World key covers everything"* vs hierarchical finality (A5).
- *Resident whole-world parent* vs unbounded world (A3).
- *Snapshot-only history* vs coupled evolution with checkpoints (A11): the world history already costs
  ≈390-400 s of the ≈590 s creation **[DOC]**; a persistent coupled state will change both the time and the
  storage model.
- *`NoiseBasedChunkGenerator` subclass with zeroed router* vs a real climate/biome authority: keep the
  TerraBlender-compatible shape but route real climate through it.
- *Unversioned JNI surface with an external add-on compiled against it* vs API growth: version the query API
  before adding hydrology/habitat queries.

---

## 7. Open questions for the owner

1. **Finite vs infinite:** DEC-02 and DEC-P22-01 explicitly rejected hierarchical/overlapping regional
   simulation in favour of the finite world. Is the VISION's "effectively infinite" a deliberate reversal, and
   if so is "a ring/grid of finite macroregions that each look like today's world" an acceptable first target?
2. **Which legacy matters?** Should the per-tile (single-continent) pipeline be kept at all beyond byte-pin
   tests, given no save can use it? It roughly doubles the surface of `pipeline.rs`, CLI, render and viewer.
3. **Save compatibility policy:** today any code-version bump hard-refuses old saves. Is that acceptable going
   forward (pre-alpha), or must the new cache/pin design support opening older profiles?
4. **Scale decisions:** horizontal 25 m/block with 400 m finest cells, vertical 5 m/block, dimension
   −512..2031 — are these the baselines to measure against, and is README's y 1024 simply stale?
5. **Unhashed settings (A6):** accept as diagnostic-only, or fix before anything (Phase 3 or the new backend)
   reads `uplift_epochs`?
6. **CI:** should the determinism workflow run on `feat/**` branches? When did it last pass on this branch?
7. **Viewer direction:** is egui-as-shell with a new wgpu 3D core acceptable, or is a different stack wanted
   for Studio?
8. **External add-on:** is `TethysVoxy` (outside this repo, API-pinned by a test) in scope to keep working
   through the migration? Is Distant Horizons or Voxy the primary LOD target?
9. **Memory/disk budget:** the session holds ≈1.1 GB of world arrays (arithmetic, §3.7) and creation peaks at
   6-7 GiB **[DOC]**; what is the target for a server?

---

## 8. Method and limits of this audit

Read in full: `VISION.md`, `DESIGN.md`, `README.md`, `lib.rs`, `continent.rs`, `hash.rs`, `par.rs`,
`stages.rs`, `timing.rs`, `clippy.toml`, `pipeline.rs`, `mapfile.rs` (non-test), `params.rs` (non-test),
`column.rs` (non-test), `determinism.rs` (non-test), `world/mod.rs` (non-test), `world/session.rs`
(non-test), `world/sample.rs` (non-test), `tethys-viewer/src/{main,terrain}.rs`, `TethysChunkGenerator.java`,
`Tethys.java`, `ci.yml`, `eng08-fixed-set.sh`, `docs/distant-terrain.md`, `THIRD_PARTY.md`, `LICENSE`, all
`Cargo.toml`, datapack JSON. Read in part (headers, public items, targeted ranges): the remaining `world/*.rs`,
`stages/{broad,region}.rs` (keys/layers only), all `report*`, CLI sources, `tethys-render`, the rest of the
viewer, `tethys-jni/src/{lib,engine,error}.rs`, remaining Java, `build.gradle`, Docker files, `gate.sh`, test
files (names and headers), `.planning/PROJECT.md` (decision rows via grep), `.planning/CREATION-TIME.md`.

Not done: no build, test, run or measurement; no exhaustive grep for third-party mod names; `.planning/phases`
contents and `tethys-cli/src/world_report.rs` internals not read; algorithmic correctness of any stage or
report not assessed; crate licences not looked up.
