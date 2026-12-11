# Tethys Studio — Rendering Architecture Evaluation

**Phase 0 · research and proposal only · 2026-12-10**

Companions: `studio-architecture-proposal.md` (*arch*) and `vertical-slice-prototype.md` (*slice*).
No repository file was changed, nothing was built or run in the repository, and nothing was
committed.

## 0. Method and labels

- **[VERIFIED: path:line]** — read in the repository in this session. Paths are relative to the
  repository root unless absolute.
- **[VERIFIED: URL]** — read on the web on 2026-12-10 **by a research sub-agent of this session**,
  which reported the URL it opened; the author of this document did not re-open each page. Where
  the sub-agent read a shallow clone rather than a web page, the repository URL and file are given.
  Clones were inspected only, never built or executed.
- **[UNVERIFIED]** — looked for and not confirmed. Treat as an open question.
- **[ASSUMPTION]** — a belief not checked. **[PROPOSAL]** — a judgement or design choice.
- *arithmetic* — derived from cited constants; not a measurement.

No performance figure appears here unless it is quoted from a cited source or marked as arithmetic.
Scores in the decision matrix are judgements, not measurements; §3.6 says what would change them.

---

## 1. Audit: what exists

### 1.1 Summary

The current viewer is a **2D map application with a small 3D relief snapshot**, built on
eframe/egui. It has no GPU terrain renderer, no depth buffer of its own, no streaming 3D, no
first-person mode and no socket. What it does have, and what matters most for Studio, is everything
*around* rendering: a single sampling path shared with the game, a non-waiting LOD read path already
used by two Minecraft LOD mods, a CPU colour and legend core, a parameter form generated from the
engine, a tile-and-generation job pattern, and an agent HTTP twin with tests.

### 1.2 Viewer application (`tethys-viewer`)

| Aspect | Finding | Source |
|---|---|---|
| UI stack | `eframe` 0.37.0 with the `wgpu` feature; lock file has egui 0.37.0, egui-wgpu 0.37.0, wgpu 30.0.2, winit 0.30.13 | **[VERIFIED: tethys-viewer/Cargo.toml:16; Cargo.lock:919-977, 3820-3821, 4213-4214]** |
| Why that stack | Locked decision D-01 (egui/eframe, owner-approved dependency tree) and D-02: "The GPU only displays pixels. Colour mapping and hillshade stay on the CPU… no custom shaders" to avoid a second render path | **[VERIFIED: .planning/phases/01.1-native-viewer-application/01.1-RESEARCH.md:13-14]** |
| Earlier rejection | Tauri-first rejected (packaging and IPC before any benefit) | **[VERIFIED: .planning/PROJECT.md:249]** |
| Fonts | egui's bundled fonts are off because their licences are outside the allow-list; OS fonts are used | **[VERIFIED: tethys-viewer/Cargo.toml:14-15; 01.1-RESEARCH.md:76]** |
| Three modes | finite-world map (default), per-tile developer view (`--tile`/`--k`), saved `.tmap` 3D inspect with optional `--compare` | **[VERIFIED: tethys-viewer/src/main.rs:1-6, 27-57, 77-100]** |
| Custom GPU code | none: no `wgpu`, paint callback or depth use anywhere in the viewer source | **[VERIFIED: grep of tethys-viewer/src for `wgpu`, `PaintCallback`, `depth` returned nothing]** |
| 2D map | three draw levels chosen by pixels per cell: whole-world overview, broad chunks, region tiles; textures made on a render thread and faded in | **[VERIFIED: tethys-render/src/world.rs:1-15; tethys-engine/src/world/sample.rs:106-118; tethys-viewer/src/world_app.rs:34-39]** |
| "3D relief" | a **snapshot**: up to 1,025² samples for a shaded texture and up to 385² vertices, projected **on the CPU** into an `egui::Mesh` and painted by egui; orbit and vertical exaggeration only; re-projected when the camera changes | **[VERIFIED: tethys-viewer/src/terrain.rs:9-10, 46-51, 71-121, 152-170, 244-285; README.md:341-345]** |
| Data loading | in-process engine calls and cache files; no HTTP. A session thread creates or reopens the world and runs the region builder; a render thread reads broad and region files | **[VERIFIED: tethys-viewer/src/world.rs:1-6, 401-425, 652-663, 826-888]** |
| Job pattern | jobs carry a generation number; newest job of each kind wins; at most 3 tile renders in flight; LRU of 32 region cores on the render thread | **[VERIFIED: tethys-viewer/src/world.rs:401-425, 463; tethys-viewer/src/worker.rs:196-206; tethys-viewer/src/world_app.rs:36]** |
| Panels | parameter form built from the engine's declared fields; legend; cell inspector; cross-section chart drawn with the egui painter | **[VERIFIED: tethys-viewer/src/params.rs:1-4; legend.rs:1-2; inspector.rs:1-3; section.rs:1-2]** |
| Socket | none in the viewer; it only copies URLs that point at `tethys serve` | **[VERIFIED: tethys-viewer/src/main.rs:54-57]** |

### 1.3 Render core (`tethys-render`)

CPU only: layer → colour-mapped RGBA at one pixel per cell → PNG plus JSON sidecar. It holds the
colour tables (viridis, vik, a cyclic map, 16 categorical colours), `colour_index`, hillshade, the
bitmap legend, the layer catalogue, the per-cell reader and the line profile.
**[VERIFIED: tethys-render/src/lib.rs:1-3, 27, 85-128, 340, 375, 469, 593, 717, 732;
tethys-render/src/tables.rs:9, 272, 538; catalogue.rs:10; cell.rs:62, 169; profile.rs:20, 134, 192]**

### 1.4 Agent twin (`tethys serve`)

An axum 0.8 server bound to loopback with Host and same-origin guards. Routes: `/` (JSON twin of a
view), `/cell`, `/map.png`, `/legend.png` (PNG, or JSON sidecar on `Accept: application/json`),
`/world`, `/world/cell`, `/world/map.png`. Covered by integration tests for JSON shape, canonical
URLs, 400s naming the field, 421/403 on foreign hosts, and identical bytes under concurrency.
**[VERIFIED: tethys-cli/src/serve.rs:1-7, 139-145, 157-216; tethys-cli/src/serve/world.rs:1-6;
tethys-cli/tests/serve.rs:151-599; Cargo.lock:445-446]**

It serves **2D maps and values only**. There is no 3D capture, no camera, and no way for an agent to
see terrain as a player would.

### 1.5 Sampling API a renderer can call

| Call | Returns | Waits for region build? | Source |
|---|---|---|---|
| `OpenWorld::column(x, z)` | one `Column` | yes | **[VERIFIED: tethys-engine/src/world/session.rs:431]** |
| `OpenWorld::fill_chunk(cx, cz)` | 256 columns | yes | **[VERIFIED: session.rs:447]** |
| `OpenWorld::column_now(x, z)` | one column | no; broad-pass fallback | **[VERIFIED: session.rs:472]** |
| `OpenWorld::fill_chunk_lod(cx, cz)` | 256 columns + `exact` flag | no | **[VERIFIED: session.rs:489]** |
| `OpenWorld::fill_lod_tile(ox, oz, lod)` | 32×32 columns at 2^lod blocks, lod ≤ 4 | no | **[VERIFIED: session.rs:70-76, 518]** |
| `OpenWorld::set_foci`, `builder_state`, `warm`, `spawn` | steer and observe the region builder | — | **[VERIFIED: session.rs:286, 312, 567, 621]** |
| `DetailSource::height_at(x, z)` | continuous height in metres (bilinear over 400 m cells) | caller supplies loaded regions | **[VERIFIED: tethys-engine/src/world/sample.rs:308-318]** |
| `WorldFiles::load_broad_heights`, `load_region_height`, `load_region_layer`, `load_broad_layer` | whole grids | file reads | **[VERIFIED: tethys-engine/src/world/files.rs:123, 132, 233, 239]** |

The JNI exports are one-to-one wrappers of the first five rows
**[VERIFIED: tethys-jni/src/lib.rs:169-288]**.

**Cost model.** A column is a bilinear read of four `f32` cells followed by `column_from_height`
(a floor, a clamp and a comparison) **[VERIFIED: sample.rs:308-344; tethys-engine/src/column.rs:331-352]**;
the expensive part is the region build behind it. The session keeps the broad pass in memory, an LRU
of 32 region cores (768² `f32` each, about 2.25 MiB, *arithmetic*) and two builder threads
**[VERIFIED: session.rs:79-91; tethys-engine/src/params.rs:205]**. The only throughput figure in the
repository is from the Distant Horizons spike: 79.1 million columns delivered through JNI and DH's
own queue in about 93 s **[VERIFIED: .planning/spikes/001-dh-rust-lod/README.md:73-75]**; that
includes DH and Java overhead, so it is a floor, not a sampler benchmark.

**Content of a column today:** surface y, water y (sea level only), one of three cap materials
**[VERIFIED: column.rs:92-120, 331-352]**. No rivers, biomes or strata yet
**[VERIFIED: README.md:35-36]**.

### 1.6 LOD work already done

- **Distant Horizons add-on** in `tethys-mod/src/dh`: fills DH's 64×64-column tiles from
  `fillChunkLod`, with no chunk generation, building each column as a short list of DH data points
  **[VERIFIED: tethys-mod/src/dh/java/dev/tethys/dh/RustLodGenerator.java:32, 165-177, 246, 274-310]**.
  The spike behind it recorded that DH stores data-point Y in 12 unsigned bits relative to the
  level's minimum **[VERIFIED: .planning/spikes/001-dh-rust-lod/README.md:67-75]**.
- **Voxy add-on** (separate project) batches through `fillLodTile`; Voxy itself has no generator API
  **[VERIFIED: docs/distant-terrain.md:36-45]**.
- The governing rule: "a distant-terrain read never waits for a region build"
  **[VERIFIED: docs/distant-terrain.md:5]**.

These are direct precedents for a column-based blocky far field in Studio.

### 1.7 Planned work this proposal overlaps

- **Roadmap Phase 6, "Blocky 3D View"**: a *browser* blocky view at 16–32, 8 and 1 blocks per voxel,
  the last for about 512×512 blocks, with headless named camera presets
  **[VERIFIED: .planning/ROADMAP.md:755-763]**. Studio supersedes this in scope; the three-fixed-zoom
  design and the browser target should be retired or rewritten if Studio is approved.
- **Backlog 999.1**: save a coarse tectonics snapshot and add a "Tectonics" world stage
  **[VERIFIED: .planning/ROADMAP.md:794-797]**; the phase directory is empty
  **[VERIFIED: directory listing]**. Studio's overlay system wants exactly this file.
- **Spike 003** concerns showing the same river channels in the viewer that Streams Reflowing builds
  in game **[VERIFIED: .planning/spikes/MANIFEST.md, spike table row 003]**; relevant to future water
  rendering.

### 1.8 Inconsistencies found

| Item | Detail |
|---|---|
| Horizontal scale | README: "default horizontal scale is 50 m per block… 400 m cells of 8 blocks" **[VERIFIED: README.md:121-122]**. World-path code: 25 m per block, 16-block detail cells **[VERIFIED: params.rs:200-203]**. |
| Build height | README badge and feature table: y 1024 **[VERIFIED: README.md:14, 79]**. Code default: y −512..=2031 **[VERIFIED: column.rs:37-47]**. |
| Vertical scale | Code default 5 m per block **[VERIFIED: column.rs:17]**; README section text mentions a default of 7 for the cross-section display **[VERIFIED: README.md:375]**. |

Studio should read these from the engine at run time and show them, and the README should be
corrected separately.

### 1.9 Precisely what is reusable

| Reuse as is | Reuse with adaptation | Replace |
|---|---|---|
| `OpenWorld` and all five sampling calls | The job pattern (generation ids, newest-wins, in-flight cap) → generalised job system | The CPU-projected `egui::Mesh` 3D snapshot (`terrain.rs`) |
| Region builder steering (`set_foci`) and events | Three-level 2D LOD → full tile pyramid | The "no custom shaders" half of D-02, for geometry only |
| Stage, world and region cache keys | `ParamForm` panel → plus key-diff preview | The "viewer opens no socket" choice (opt-in for Studio) |
| `tethys-render` colour tables, `colour_index`, hillshade, legends | `section.rs` profile chart → plus 3D fence | Roadmap Phase 6's browser design |
| `read_world_cell`, `read_world_profile` | `tethys serve` JSON shapes → Studio RPC results | |
| Layer catalogue / `layers.json` | `--terrain a --compare b` → general two-source comparison | |
| Legend and inspector panels (egui) | DH add-on column builder → Studio blocky mesher design | |
| `tethys serve` and its tests (unchanged, alongside) | | |

---

## 2. Rendering techniques

### 2.1 The scale problem, computed

| Quantity | Value | Basis |
|---|---|---|
| Default world | 196,608 blocks wide; 4,915 km of simulated ground at 25 m per block | **[VERIFIED: params.rs:203, 703-712]** |
| Allowed range | 100,000–400,000 blocks (2,500–10,000 km simulated) | **[VERIFIED: params.rs:215-216]** |
| Vision target | "effectively infinite exploration within Minecraft's coordinate limits" | **[VERIFIED: /home/cfanch06/repos/mine/VISION.md:44]** |
| Surface columns, default world | 3.9 × 10¹⁰ | *arithmetic* |
| Full voxel volume at 2,544 blocks tall | 9.8 × 10¹³ voxels | *arithmetic from column.rs:37-47* |
| Linear zoom, world to one block | 2 × 10⁵ (5.3 decades); to 1 cm, 7.3 decades; at Minecraft's ±3 × 10⁷ limit, 7.8 and 9.8 decades | *arithmetic* |

In *rendered* units (1 block = 1 unit) the world is about 197 km across and up to 2.5 km tall; the
"thousands of kilometres" are simulated distance compressed 25:1.

**Precision.** `f32` has a 24-bit significand; spacing in [2^e, 2^(e+1)) is 2^(e−23). Millimetre
resolution is lost beyond 16,384 units, centimetre beyond 131,072, and metre beyond 16,777,216
*(arithmetic, relayed and checked)*. At 196,608 blocks the grid is 1.6 cm; at 3 × 10⁷ it is 2 m.
So world positions must be `f64` or integer-plus-offset on the CPU with **camera-relative `f32` on
the GPU**. GPU `f64` is not an option: wgpu's `SHADER_F64` is Vulkan-only
**[VERIFIED: https://docs.rs/wgpu/latest/wgpu/struct.Features.html]**.

**Depth.** The visible range runs from under a metre to hundreds of kilometres. Reversed-Z with a
floating-point depth buffer removes the precision loss of a standard buffer (in Reed's simulation at
near 0.1, far 10,000: 45 % of samples indistinguishable with standard depth, 0 % with reversed-Z)
and makes an infinite far plane almost free
**[VERIFIED: https://developer.nvidia.com/content/depth-precision-visualized]**. Logarithmic depth is
the alternative but needs per-fragment depth writes that lose early-Z
**[VERIFIED: https://outerra.blogspot.com/2012/11/maximizing-depth-buffer-range-and.html]**; Cesium
uses a hybrid of multiple frustums and log depth
**[VERIFIED: https://cesium.com/blog/2018/05/24/logarithmic-depth/]**. **[PROPOSAL]** reversed-Z.

### 2.2 Heightfield LOD

| Technique | Mechanism | Fit for Studio |
|---|---|---|
| **Geometry clipmaps** (Losasso & Hoppe 2004) | nested regular grids centred on the viewer, refilled incrementally **[VERIFIED: https://hhoppe.com/proj/geomclipmap/]** | Good for a uniform, always-available heightfield. |
| **GPU geometry clipmaps** (Asirvatham & Hoppe 2005) | each level an n×n elevation texture read in the vertex shader; shared (x, y) vertex data; 12 blocks per ring plus fix-ups; transition band n/10 wide; toroidal L-shaped updates; 6L+5 draw calls; uniform density ignores local roughness **[VERIFIED: https://developer.nvidia.com/gpugems/gpugems2/part-i-geometric-complexity/chapter-2-terrain-rendering-using-gpu-based-geometry]** | Proven and simple on the GPU. Awkward when data arrives in discrete tiles with holes and provisional regions. |
| **CDLOD** (Strugar 2009) | quadtree of regular grids, one distance-based LOD function, transitions without stitching meshes **[VERIFIED: https://github.com/fstrugar/CDLOD]**; per-vertex morph toward the parent grid **[UNVERIFIED: paper PDF not readable; from memory]** | **Recommended.** A quadtree maps one-to-one onto tile keys, per-tile min/max gives culling and error bounds, and a missing tile simply leaves its parent drawn. |
| **Chunked LOD** (Ulrich 2002) | quadtree of preprocessed static chunks with geomorphs; long preprocessing, disk overhead **[VERIFIED: https://tulrich.com/geekstuff/chunklod.html]**; cracks hidden with skirts **[UNVERIFIED at the primary source]** | The skirt idea is reused; the offline preprocessing is not wanted for live parameter editing. |
| **Virtual texturing / clipmap textures** (Tanner 1998; Barrett 2008) | cache only the needed parts of a huge texture **[VERIFIED: https://history.siggraph.org/?p=116547; https://silverspaceship.com/src/svt/]** | Not needed: one small colour texture per tile is the same idea at tile granularity. |
| **Concurrent binary trees** (Dupuy 2020; Benyoub & Dupuy 2024) | GPU-parallel longest-edge bisection; the 2020 paper reports a crack-free 54×54 km terrain in under 5 ms at full HD on an RTX 2080 **[VERIFIED: https://onrendering.com/data/papers/cbt/ConcurrentBinaryTrees.pdf; https://arxiv.org/html/2407.02215v1]** | Excellent adaptive triangulation, compute-shader heavy; adds risk on Metal for little gain when terrain is this smooth. Defer. |
| **GPU tessellation** (Khoury, Dupuy & Riccio; Far Cry 5) | subdivision keys updated in compute; full GPU LOD/culling pipeline **[VERIFIED: https://onrendering.com/data/papers/isubd/isubd.pdf; https://www.gdcvault.com/play/1025480/Terrain-Rendering-in-Far-Cry-5 (abstract only)]** | Same verdict as CBT. |
| **Nanite-style meshlets** | cluster hierarchy built at import **[UNVERIFIED internals]**. Bevy's meshlet feature is still experimental, Vulkan and Metal only, opaque only, and its source says the conversion "is very slow… not suitable for dynamically generated geometry" **[VERIFIED: https://github.com/bevyengine/bevy v0.20.1, crates/bevy_pbr/src/meshlet/]** | Ruled out for procedurally streamed terrain. |
| **RTIN / Delaunay tile meshes** (Martini, Delatin) | error-bounded irregular meshes per tile **[VERIFIED: https://github.com/mapbox/martini; https://github.com/mapbox/delatin]** | Fewer triangles on flat ground but CPU meshing per tile and no morphing. Not for the slice. |

### 2.3 Voxel and blocky LOD

| Technique | Mechanism | Fit |
|---|---|---|
| **Culled and greedy meshing** (Lysenko 2012) | merge coplanar same-type faces; an 8³ solid goes from 3,072 quads naive to 384 culled to 6 greedy **[VERIFIED: https://0fps.net/2012/06/30/meshing-in-a-minecraft-game/]** | Baseline for near-field blocks. |
| **Binary greedy meshing** | bitmask-based; the C++ original quotes "50us to 200us" per chunk and 8 bytes per quad **[VERIFIED: https://github.com/cgerikj/binary-greedy-meshing]**; the Rust crate `binary-greedy-meshing` 0.6.4 (MIT) quotes "~100 µs" opaque-only and "~700 µs" general on a Ryzen 5 5500, fixed 62³ chunks, one packed `u64` per quad, experimental LOD **[VERIFIED: https://github.com/Inspirateur/binary-greedy-meshing README]** | Usable when Studio has true 3D voxel data. Today's data is columns, for which a direct column mesher is simpler. |
| **Vertex pulling / instanced quads** | per-face data in a buffer; the vertex shader derives corners from the vertex index **[VERIFIED: https://github.com/superdump/bevy-vertex-pulling]** | Recommended packing for blocky tiles. |
| **Transvoxel** (Lengyel) | transition cells between marching-cubes resolutions; patent-free, MIT tables; targets smooth terrain, not cubes **[VERIFIED: https://transvoxel.org/; https://github.com/EricLengyel/Transvoxel]** | Relevant only when overhangs and caves need a smooth scientific surface. |
| **Mip-style downsampled voxel chunks with skirts** | level L chunk samples every 2^L voxels; seams hidden with skirts. `bevy_voxel_world` 0.20 does this and states "The consuming code is responsible for hiding seams between levels" **[VERIFIED: https://github.com/splashdust/bevy_voxel_world README and src/chunk.rs]** | The general 3D form of what Studio needs. |
| **Distant Horizons column format** | one 64-bit data point: 32-bit id, 12-bit height, 12-bit min-Y, 4+4 bits light; per column a list sorted top to bottom; a section is 64×64 columns; detail level 0 = block, each level doubles, 4 = chunk, 9 = region; an external generator can fill LODs directly at coarse levels (`generateLod`, API ≥ 4.0) **[VERIFIED: https://gitlab.com/distant-horizons-team/distant-horizons-core, FullDataPointUtil.java, FullDataSourceV2, DhSectionPos; DhApiTerrainDataPoint.java]**. LGPL-3 **[VERIFIED: same repository]**, so the *idea* is reused, not the code. | **Recommended model for the blocky far field**: columns of vertical runs per (x, z) per level. It matches the engine's 2.5D data exactly and extends to strata as run lists. |
| **Voxy** | 32³ sections, 2×2×2 voxel mips, hierarchical occlusion traversal, key-value storage back ends; licence "All rights reserved. Do not redistribute." **[VERIFIED: https://github.com/MCRcortex/voxy LICENSE.md and source layout]** | Reference only; no code reuse possible. |
| **Sparse voxel octrees / DAGs** | compact ray-cast octrees; DAGs merge identical subtrees for binary voxels **[VERIFIED: https://research.nvidia.com/publication/2010-02_efficient-sparse-voxel-octrees; https://research.chalmers.se/en/publication/?id=182658]** | Over-general for a heightfield-dominated world; revisit only for dense 3D geology. |
| **Ray-marched voxel volumes** (Teardown) | a 100×100×25 m volume at 5 cm with two mips is about 292 MB **[VERIFIED: https://blog.voxagon.se/2018/10/17/from-screen-space-to-voxel-space.html]** | Memory-bound to small worlds. The one wgpu SVO ray-marcher found was archived in April 2025 **[VERIFIED: https://github.com/davids91/shocovox]**. Not suitable. |
| **Veloren's far terrain** (GPL-3, study only) | whole-world altitude, colour and horizon textures at one texel per 32-block chunk; one static flat grid stretched non-linearly from the camera in the vertex shader and displaced by a bicubic altitude sample; a short fragment ray-march fakes a blocky look; LoD terrain is sunk beneath loaded voxel chunks **[VERIFIED: https://gitlab.com/veloren/veloren commit 4ec2a10: voxygen/src/scene/lod.rs, assets/voxygen/shaders/lod-terrain-vert.glsl, include/lod.glsl]** | Confirms the hybrid pattern (heightfield far, voxels near, far field pulled under near field). Its single-resolution world texture does not reach block scale, so it is not sufficient alone. |

### 2.4 The hybrid Studio should use

**[PROPOSAL]** One quadtree tile pyramid; two meshers. Smooth: shared grid displaced by a height
texture, CDLOD morphing. Blocky: column tiles with top and side faces at block size 2^level. Near
the camera *auto* mode draws blocky; beyond that, smooth; a dithered band joins them. This is what
Distant Horizons plus Minecraft do in game, and it means Studio's blocky far field can be compared
with the DH add-on's output for the same world.

### 2.5 Water

No published primary source was found for sloped river surfaces in a voxel renderer
**[UNVERIFIED]**. Flow maps (Vlachos 2010) shade a surface with a painted direction-and-speed
texture; they are shading, not geometry
**[VERIFIED: https://advances.realtimerendering.com/s2010/index.html]**. **[PROPOSAL]** Sea: one
translucent plane at sea level. Rivers and lakes, when DESIGN §8.4's per-reach bed and surface
profiles exist: a separate water-surface mesh per tile whose heights come from the hydrology
solution, shaded with the flow vector; in blocky mode the same surface quantised to block steps, as
the game would place it.

### 2.6 Atmosphere and scale perception

Analytic exponential and height fog have closed-form integrals along a ray
**[VERIFIED: https://iquilezles.org/articles/fog/]** and are enough to make distance readable.
Precomputed (Bruneton & Neyret) or LUT-based (Hillaire 2020) scattering gives a physically based sky
**[VERIFIED: https://ebruneton.github.io/precomputed_atmospheric_scattering/atmosphere/functions.glsl.html;
https://github.com/sebh/UnrealEngineSkyAtmosphere]**. **[PROPOSAL]** analytic haze first, with a
"no atmosphere" switch for scientific captures; a scale bar and altitude read-out do more for scale
perception than sky fidelity.

### 2.7 Cross-sections

Geological tools define vertical sections along lines or polylines and evaluate the model onto them
(GemPy section grids; Leapfrog cross, long and serial sections; ParaView Slice and Clip)
**[VERIFIED: https://docs.gempy.org/tutorials/b_fundamentals/d04_2d_visualization.html;
https://help.seequent.com/Geo/2025.3/en-GB/Content/presentation/sections.htm;
https://docs.paraview.org/en/latest/UsersGuide/filteringData.html]**. Studio's profile panel, fence
and clip plane (*arch* §9.3) are the same three ideas over column run lists.

### 2.8 The 2D ↔ 3D continuum

Slippy-map tiles (`zoom/x/y`), Cesium quantized-mesh and 3D Tiles implicit tiling all address a
quadtree by (level, x, y) with availability metadata
**[VERIFIED: https://wiki.openstreetmap.org/wiki/Slippy_map_tilenames;
https://github.com/CesiumGS/quantized-mesh;
https://github.com/CesiumGS/3d-tiles/tree/main/specification/ImplicitTiling]**. Studio's `TileKey`
(*arch* §5.1) is that scheme in block coordinates, so a top-down orthographic camera over the same
tiles *is* the 2D map, and exporting tiles to a standard format later is a mechanical mapping.

### 2.9 Movement constants for representative traversal

| Constant | Value | Source |
|---|---|---|
| Walk / sprint | 4.317 / 5.612 m/s | **[VERIFIED: https://minecraft.wiki/w/Walking; https://minecraft.wiki/w/Sprinting]** |
| Creative flight / sprint-flight | 10.92 / 21.6 m/s | **[VERIFIED: https://minecraft.wiki/w/Flying]** |
| Boat on water | 8.0 m/s | **[VERIFIED: https://minecraft.wiki/w/Boat]** |
| Sprint-swim | 3.918 m/s | **[VERIFIED: https://minecraft.wiki/w/Swimming]** |
| Hitbox, eye height | 0.6 × 1.8, 1.62 | **[VERIFIED: https://minecraft.wiki/w/Player]** |
| Jump height; jump strength | 1.2522 blocks; 0.42 | **[VERIFIED: https://minecraft.wiki/w/Jumping; https://minecraft.wiki/w/Attribute]** |
| Gravity; drag | 0.08 blocks/tick²; 0.98 vertical, 0.91 horizontal | **[VERIFIED: https://minecraft.wiki/w/Entity]** |
| Step height | 0.6 (attribute default) | **[VERIFIED: https://minecraft.wiki/w/Attribute]**; player value **[UNVERIFIED]** |

---

## 3. Candidate architectures

A project constraint applies to every candidate: third-party code must be under MIT, Apache-2.0,
BSD, ISC, Zlib, CC0, 0BSD or public domain **[VERIFIED: THIRD_PARTY.md:8]**, and the project itself
is all-rights-reserved **[VERIFIED: README.md:529-531]**.

### 3.1 A — a focused wgpu terrain renderer inside the existing eframe/egui app

**What it is.** Keep the stack already in the lock file. Add a renderer crate that draws tiles into
its own offscreen colour-and-depth target with wgpu; the egui window shows that texture; headless
mode creates a wgpu device without a window and reads the same target back.

| Topic | Finding |
|---|---|
| Versions | wgpu 31.0.1 (2026-12-05), MIT/Apache-2.0; "a major breaking release every 12 weeks" **[VERIFIED: https://github.com/gfx-rs/wgpu/releases; https://raw.githubusercontent.com/gfx-rs/wgpu/trunk/docs/release-checklist.md]**. The repository is on wgpu 30.0.2 through eframe 0.37 **[VERIFIED: Cargo.lock:3820-3821]**; egui is now 0.38.0 (2026-12-01) **[VERIFIED: crates.io API]**. |
| Backends | first-class: Vulkan and DX12 on Windows, Vulkan on Linux, Metal on macOS **[VERIFIED: https://raw.githubusercontent.com/gfx-rs/wgpu/trunk/README.md]**. The current viewer already targets Metal through this path **[VERIFIED: tethys-viewer/Cargo.toml:14]**. |
| Headless | render to texture and read back with no surface is the pattern Bevy's own headless example derives from **[VERIFIED: bevy v0.20.1 examples/app/headless_renderer.rs]**; no wgpu document was read directly on it **[UNVERIFIED beyond that]**. |
| CI adapters | wgpu's own CI runs GPU tests on hosted macOS (Apple Silicon) and Ubuntu runners, installing Mesa lavapipe on Linux and WARP plus lavapipe on Windows **[VERIFIED: https://raw.githubusercontent.com/gfx-rs/wgpu/trunk/.github/workflows/ci.yml]**. |
| Image determinism | no official cross-backend guarantee found; wgpu's tests compare images with a perceptual metric and tolerances, with references keyed by backend, adapter and driver **[VERIFIED: https://raw.githubusercontent.com/gfx-rs/wgpu/trunk/tests/src/image.rs]**. Expect per-platform image baselines. |
| Feature limits that shape the design | `MULTI_DRAW_INDIRECT_COUNT` is not available on Metal; mesh shaders and ray queries are experimental; `SHADER_F64` is Vulkan-only **[VERIFIED: https://docs.rs/wgpu/latest/wgpu/struct.Features.html]**. The slice uses none of them. |
| What must be built | camera and input mapping; tile GPU cache; two terrain pipelines (displaced grid, instanced column quads); frustum culling from tile min/max; haze and sky gradient; sea plane; offscreen target and readback; multi-viewport (draw twice); JSON-RPC server (axum is already a workspace dependency **[VERIFIED: Cargo.lock:445-446]**). First-person collision is in the core for every candidate. |
| What is not built | ECS, scene graph, asset system, PBR materials, animation, audio, general physics. This is a terrain renderer, not a game engine. |
| Existing libraries used | wgpu, winit, egui/eframe, axum, optionally `binary-greedy-meshing`, `egui_tiles` or `egui_dock` for docking (both MIT-family and actively released **[VERIFIED: crates.io API]**). |
| Rust interop | in-process crate call. Same compiler, same float behaviour, same types. |
| UI | every existing panel compiles as is; same egui version. |
| Side-by-side | two draws into two targets with a shared camera. |
| Memory model | exactly the tile budgets of *arch* §6; nothing hidden by an engine. |
| Licensing | no new licence families; few new crates. |
| Maturity / bus factor | wgpu is the WebGPU implementation used by Firefox and by Bevy; egui is widely used; both pre-1.0 with regular breaking releases. The terrain renderer itself has a bus factor of the project. |
| Open technical question | whether egui-wgpu 0.37 lets the app register its own texture view for display without a copy **[ASSUMPTION: yes; to be confirmed on day 1 of the spike]**. Fallback: a plain winit window with egui as an overlay pass. |
| Decision it reverses | D-02's "no custom shaders" **[VERIFIED: 01.1-RESEARCH.md:14]**. The intent of D-02, a single colour path, is kept: overlays are still coloured on the CPU by `tethys-render` (*arch* §9.1). |
| Effort (relative) | terrain-specific work: 1.0× (the baseline every Rust candidate shares). Plumbing: highest of the three. |
| Top risks | scope creep into engine-building; sky, shadows and water quality cost more than expected; one more thing for the project to maintain. |

### 3.2 B — Bevy

| Topic | Finding |
|---|---|
| Version, licence | 0.20.1 (2026-10-28), MIT OR Apache-2.0, MSRV 1.97.1 **[VERIFIED: crates.io API]**. The repository pins Rust 1.98.1 **[VERIFIED: 01.1-RESEARCH.md:72]**, which satisfies it. |
| Cadence and churn | 0.17 (2025-09), 0.18 (2026-01), 0.19 (2026-06), 0.20 (2026-10); the README says breaking releases come "approximately once every 3 months". Migration guides: 64, 103 and 75 sections for the last three releases; 0.19 moved the render graph to systems, 0.20 introduced a new shader format **[VERIFIED: crates.io API; https://raw.githubusercontent.com/bevyengine/bevy/v0.20.1/README.md; https://bevy.org/learn/migration-guides/0-19-to-0-20/ and siblings]**. Custom terrain rendering lives precisely in the render internals that changed. |
| Headless and capture | `examples/app/headless_renderer.rs` renders with no window and saves images; `Screenshot` captures a window, image or texture view asynchronously **[VERIFIED: bevy v0.20.1 source; https://docs.rs/bevy/latest/bevy/render/view/window/screenshot/struct.Screenshot.html]**. |
| Agent protocol | Bevy Remote Protocol: JSON-RPC over HTTP, default 127.0.0.1:15702; built-in methods query and mutate entities, components and resources and expose a schema; **no screenshot method**; custom methods can be registered with exclusive world access **[VERIFIED: bevy v0.20.1 crates/bevy_remote; https://docs.rs/bevy_remote/latest/bevy_remote/]**. Useful for generic inspection; Studio's own verbs would still be written. |
| Multi-view | split-screen, sub-view, multiple-window and render-to-texture examples exist **[VERIFIED: bevy v0.20.1 examples]**. |
| Atmosphere, fog | procedural atmosphere affecting lighting, volumetric fog, distance fog examples **[VERIFIED: https://bevy.org/news/bevy-0-18/; bevy v0.20.1 examples/3d]**. A real saving over candidate A. |
| Terrain | **nothing built in**, no large-world example, no water example **[VERIFIED: bevy v0.20.1 examples, grep]**. `bevy_terrain` (the UDLOD/CDLOD-morph clipmap crate) is unpublished, its `main` is on Bevy 0.14 (2024-07) and its development branch on 0.16-rc (2025-04) **[VERIFIED: https://github.com/kurtkuehnert/bevy_terrain]**. `bevy_mesh_terrain` stops at Bevy 0.15/0.16-rc; `bevy-clipmap` at 0.18 **[VERIFIED: crates.io API; https://github.com/ethereumdegen/bevy_mesh_terrain]**. No maintained Bevy 0.20 terrain renderer was found **[UNVERIFIED that none exists]**. |
| Large worlds | `big_space` (floating origin, integer grids): stable 0.13.0 targets Bevy 0.19; only a release candidate targets 0.20 **[VERIFIED: crates.io API; https://github.com/aevyrie/big_space]**. |
| Voxels | `bevy_voxel_world` 0.20.0 (2026-12-04) on Bevy 0.20: 32³ chunks, LOD levels with caller-hidden seams, multithreaded meshing, custom mesher hook **[VERIFIED: crates.io API; https://github.com/splashdust/bevy_voxel_world]**. `block-mesh` last released in 2022; `building-blocks` archived; `bevy_meshem` published only for Bevy 0.13 **[VERIFIED: crates.io API; repository pages]**. |
| Virtual geometry | experimental and unsuitable for generated geometry (§2.2). |
| Physics | `avian3d` 0.8.0 and `bevy_rapier3d` 0.37.0 both target Bevy 0.20; avian has voxel and heightfield colliders; parry's voxel shape advises against very large sparse worlds **[VERIFIED: crates.io API; https://docs.rs/avian3d/latest/avian3d/collision/collider/struct.Collider.html; https://docs.rs/parry3d/latest/parry3d/shape/struct.Voxels.html]**. Studio's kinematic controller does not need them. |
| UI | `bevy_egui` 0.43.1 and `bevy-inspector-egui` 0.38.0 pin **egui ^0.36**, while the repository's panels are written for egui 0.37 and current docking crates need 0.38 **[VERIFIED: crates.io API; Cargo.lock:956-957]**. The research for the current viewer records that egui's API shape changed across 0.34–0.37 **[VERIFIED: 01.1-RESEARCH.md:74]**, so panels may need back-porting. Bevy's own widget set is described as experimental/editor-centric and has no docking **[VERIFIED: https://bevy.org/news/bevy-0-18/; https://bevy.org/news/bevy-0-20/]**. |
| Editor | none shipped; the prototype repository was archived in April 2026 **[VERIFIED: https://github.com/bevyengine/bevy_editor_prototypes]**. |
| Rust interop | in-process crate call, as in A. |
| Cross-platform | wgpu underneath, so the same Metal/Vulkan/DX12 story. Which wgpu major Bevy 0.20 uses was not checked **[UNVERIFIED]**. |
| Licensing | permissive, but a large new dependency tree to audit against the allow-list, including any bundled fonts or assets **[ASSUMPTION: several hundred crates; count to be measured in the spike]**. |
| Maturity / bus factor | large contributor base and foundation backing; pre-1.0; satellite crates lag each release by weeks to months, as the `big_space` and `bevy_egui` rows show. |
| Effort (relative) | terrain-specific: 1.0–1.2× (same algorithms, written against Bevy's material and render APIs). Plumbing: lowest of the Rust options. Recurring: a migration every quarter. |
| Top risks | quarterly breaking changes in exactly the APIs a custom terrain pipeline uses; satellite-crate lag pinning Studio to old egui; ECS overhead in thinking for what is a tile cache; compile times **[UNVERIFIED: not measured]**. |

### 3.3 C — Godot 4 with Voxel Tools (and Terrain3D)

| Topic | Finding |
|---|---|
| Godot | 4.8-stable (2026-12-10), MIT; native Metal on Apple Silicon, Vulkan on Linux, Vulkan or D3D12 on Windows **[VERIFIED: https://godotengine.org/download/archive/; https://raw.githubusercontent.com/godotengine/godot/4.8-stable/doc/classes/ProjectSettings.xml]**. |
| Large worlds | double precision "requires `precision=double`" at compile time for editor and export templates; extensions must be rebuilt; shaders stay single precision **[VERIFIED: https://docs.godotengine.org/en/stable/tutorials/physics/large_world_coordinates.html]**. So: a custom engine build on three platforms. |
| **Headless** | "Starting the engine with the `--headless` command line argument disables all rendering and window management functions." **[VERIFIED: https://docs.godotengine.org/en/stable/classes/class_renderingserver.html]** No official offscreen path was found; a virtual display is the community workaround; whether that works with Vulkan on 4.8, and any windowless capture on macOS, are **[UNVERIFIED]**. |
| Agent control | no built-in remote-control protocol was confirmed **[UNVERIFIED]**; community MCP servers exist, one of which can screenshot a running project **[VERIFIED: https://raw.githubusercontent.com/Erodenn/godot-mcp-runtime/main/README.md]**. |
| Voxel Tools | MIT; v1.7 (2026-08-20) for a custom build of Godot 4.7.2, plus a GDExtension build for 4.5+; "primarily worked on as a module"; the GDExtension "has gone through less testing"; **no 4.8 build yet** **[VERIFIED: https://github.com/Zylann/godot_voxel releases, doc/source/development.md, doc/source/getting_the_module.md]**. Copyright line names one author **[VERIFIED: LICENSE.md]**: bus factor of one. |
| **Blocky LOD** | Not a finished feature. API docs: "Blocky meshers can be used, but currently don't have as much support for LOD." README lists "Level of detail with blocky voxels" as an area of interest. The cubes mesher source says "This is very crude LOD, there will be cracks at the borders." The blocky mesher on `VoxelLodTerrain` "currently doesn't support multiple materials". `VoxelTerrain` (no LOD) clamps view distance to 512 **[VERIFIED: godot_voxel doc/source/api/VoxelLodTerrain.md; README; meshers/cubes/voxel_mesher_cubes.cpp:994; https://github.com/Zylann/godot_voxel/issues/702; doc/source/api/VoxelTerrain.md]**. |
| Smooth LOD | `VoxelLodTerrain` with Transvoxel: octree of blocks, default 4 LODs, view distance 512, LOD applied to meshes and data **[VERIFIED: godot_voxel doc/source/smooth_terrain.md, api/VoxelLodTerrain.md]**. Good near field; not continental. |
| Generators and threads | `generate_block(buffer, origin, lod)`; "Generators are invoked from multiple threads" **[VERIFIED: godot_voxel doc/source/generators.md, scripting.md]**. |
| Rust interop | godot-rust `godot` crate 0.5.6 (2026-11-22) is **MPL-2.0** **[VERIFIED: https://crates.io/api/v1/crates/godot; https://github.com/godot-rust/gdext]**, which is **not on the project's allow-list** **[VERIFIED: THIRD_PARTY.md:8]**. Its thread support is feature-gated with the warning "there is a high risk of unsoundness at the moment" **[VERIFIED: https://docs.rs/godot/latest/godot/]**, and generators run on worker threads. The lower-risk route is a C++ module generator calling the Rust crate through a C ABI inside the custom build, which Voxel Tools' own docs call "the easiest way… more stable than a GDExtension" **[VERIFIED: godot_voxel doc/source/development.md]**. Either way the sampler crosses an FFI boundary and a second language. |
| Terrain3D | MIT; v1.1.0 (2026-10-30) for Godot 4.5–4.8; heightfield with up to 10 LODs; maximum 65.5 km per side; "Region Streaming is in progress" (not shipped); double precision needs source builds of both **[VERIFIED: https://github.com/TokisanGames/Terrain3D; https://terrain3d.readthedocs.io/en/latest/docs/introduction.html; …/tips.html; …/double_precision.html]**. The default Tethys world is 197 km across in block units, three times the limit. |
| UI | the Godot editor and Control nodes are real, free tooling; every existing egui panel would be rewritten. |
| Side-by-side | SubViewports with their own worlds **[VERIFIED: https://docs.godotengine.org/en/stable/tutorials/rendering/viewports.html]**. |
| Effort (relative) | fastest to a pretty near-field voxel demo; slowest to a continental, headless, sampler-exact tool. |
| Top risks | no headless rendering; blocky LOD incomplete; custom double-precision builds of engine plus two C++ add-ons on three platforms; FFI in the sampling path; licence exception needed for the Rust binding. |

**Verdict.** Godot's strengths (editor, character controller, lighting) are not Studio's hard
problems, and its weaknesses fall on three hard requirements: agent/headless, blocky LOD at range,
and shared in-process sampling.

### 3.4 D — others, with verdicts

| Option | Facts | Verdict |
|---|---|---|
| **Unreal Engine 5** | 5.8 (June 2026) adds a mesh-terrain feature integrated with World Partition **[VERIFIED: search summary of https://www.unrealengine.com/en-US/news/unreal-engine-5-8-is-now-available]**. Licence terms, Nanite landscape details and Rust interop were not confirmed **[UNVERIFIED]**. | Reject: C++ host, heavyweight, FFI sampling, source-available licence outside the allow-list **[ASSUMPTION on licence family]**. |
| **Unity** | free tier under a revenue cap, paid tiers above **[VERIFIED: https://unity.com/products/pricing-updates]**. | Reject: proprietary runtime, C# host, FFI sampling. |
| **O3DE** | Apache-2.0 or MIT **[VERIFIED: https://github.com/o3de/o3de]**; terrain gem status **[UNVERIFIED]**. | Reject: C++ host and weight with no specific advantage. |
| **Fyrox** | 1.0.1 (2026-03), MIT; built-in chunked heightfield terrain with a CDLOD variant "without patch morphing", `f32` coordinates **[VERIFIED: crates.io API; https://docs.rs/fyrox/latest/fyrox/scene/terrain/struct.Terrain.html]**. | Not now: a Rust engine with an editor, but its terrain is not built for this scale or precision and its ecosystem is smaller than Bevy's. |
| **rend3** | archived June 2025 **[VERIFIED: https://github.com/BVE-Reborn/rend3]**. | Reject. |
| **three-d** | 0.19.0, OpenGL/WebGL2 via glow, pins older winit and egui **[VERIFIED: crates.io API; https://github.com/asny/three-d]**. | Reject: not Metal-native, version pins. |
| **Raw wgpu + winit + egui (no eframe)** | same as A without eframe's window ownership. | Fallback inside candidate A if the egui texture hand-off is awkward. |
| **Browser WebGPU** (engine as wasm + three.js/Babylon/deck.gl) | WebGPU on Linux Chrome is limited to certain GPU/driver combinations and otherwise behind a flag; Firefox Linux is Nightly only; wasm Memory64 has no Safari release; headless Chrome disables the GPU by default and needs explicit flags **[VERIFIED: https://github.com/gpuweb/gpuweb/wiki/Implementation-Status; https://caniuse.com/wf-wasm-memory64; https://developer.chrome.com/blog/supercharge-web-ai-testing]**. | Reject for the core: the engine's threads, file cache and memory needs fit a browser badly, and Linux is the weakest platform. Note that the roadmap's Phase 6 assumed a browser. |
| **Cesium / 3D Tiles** | CesiumJS Apache-2.0; implicit tiling and quantized-mesh are open tile standards (§2.8) **[VERIFIED: GitHub API; specification links above]**. | Adopt the *addressing idea*; optionally export tiles later. Not a host. |
| **Luanti** | 5.18.1, LGPL-2.1+; map generation on separate threads with Lua environments; world limit ±31,007 nodes; viewing range 20–4,000; no far-terrain LOD found in recent changelogs **[VERIFIED: https://docs.luanti.org/about/changelog/; https://raw.githubusercontent.com/luanti-org/luanti/master/doc/lua_api.md; …/builtin/settingtypes.txt]**. | Reject: the world (196,608 blocks) does not fit, no LOD, LGPL. |
| **Rust Minecraft-protocol servers** | Pumpkin is GPL-3 and "under heavy development"; Valence is MIT and "early in development"; FerrumC reports no active development **[VERIFIED: https://github.com/Pumpkin-MC/Pumpkin; https://github.com/valence-rs/valence; https://github.com/ferrumc-rs/ferrumc]**. | Reject as Studio: still needs a Minecraft client, which is what Studio exists to avoid. |
| **Driving the real NeoForge mod headless** | already possible through the mod's Gradle run tasks **[VERIFIED: README.md:193]**. | Keep as the **ground truth for conformance** (*arch* §4.3), not as Studio. |
| **ParaView / PyVista / Blender** | PyVista is MIT and renders off-screen with stock wheels since VTK 9.5 **[VERIFIED: https://raw.githubusercontent.com/pyvista/pyvista/main/doc/source/getting-started/installation.rst]**; ParaView and Blender headless and licence details **[UNVERIFIED]**. | Complementary: an export of tiles and sections to a VTK-readable format gives publication-grade figures at low cost. Not the Studio core. |
| **Rerun** | 0.46.0 (2026-12-10), MIT/Apache; time-aware store with timeline scrubbing and `.rrd` recordings; README: "Expect breaking changes!"; viewer extension interfaces "not yet stable"; slows with very many entities; large-heightfield and streaming-LOD support not confirmed **[VERIFIED: crates.io API; https://github.com/rerun-io/rerun; https://rerun.com/docs/howto/visualization/extend-ui]** | Complementary and attractive for **logging simulation runs and metrics over time** for agents. Not a terrain host: no continental-to-block streaming. Worth a small later spike as a side channel. |
| **`egui_dock` / `egui_tiles`** | 0.23.0 and 0.19.0, both released 2026-12-02 for egui 0.38 **[VERIFIED: crates.io API]**. | Use one for panel docking when the host's egui version allows. |
| **`salsa`** | 0.28.7 (2026-11-28), described as experimental, pre-1.0, used by rust-analyzer **[VERIFIED: https://docs.rs/salsa/latest/salsa/; https://github.com/rust-lang/rust-analyzer/blob/master/Cargo.toml]**. | Not needed: the engine's stage keys already give dependency-aware invalidation (*arch* §7.3). |

### 3.5 Memory, derived

All *arithmetic* from the tile formats in *arch* §5.3; none is a benchmark.

| Item | Estimate |
|---|---|
| One tile on the CPU (height + columns + one colour layer) | ≈ 125 KB |
| One smooth tile on the GPU (R32F 98² + RGBA8 96²) | ≈ 75 KB |
| One blocky tile on the GPU, worst case (27,648 quads × 8 B) | ≈ 221 KB |
| Visible set (about 200–500 tiles) | CPU 25–63 MB; GPU 15–110 MB |
| Engine session (32 region cores) | ≈ 72 MiB plus the broad pass |
| For comparison: Voxel Tools `VoxelLodTerrain` | "keeping memory usage relatively constant" by applying LOD to data as well as meshes; no figures given **[VERIFIED: godot_voxel doc/source/smooth_terrain.md]** |
| For comparison: a flat 1-bit voxel volume | 292 MB for 100×100×25 m at 5 cm (Teardown, cited in §2.3) |

Both target machines (16 GB GPU; 32 GB unified memory **[VERIFIED: /home/cfanch06/repos/mine/DESIGN.md:306-307]**)
have two orders of magnitude of headroom over the visible set; the budgets in *arch* §6 are about
cache history, not feasibility.

### 3.6 Decision matrix

Scores 1–5 (5 best) are **[PROPOSAL]** judgements from §3.1–3.3. Weights sum to 100.

| # | Criterion | Weight | A: wgpu in eframe | B: Bevy | C: Godot + Voxel Tools |
|---|---|---:|:-:|:-:|:-:|
| 1 | Continental → block navigation (precision, freedom to build the right LOD) | 10 | 4 | 4 | 2 |
| 2 | Streaming and LOD from existing libraries | 9 | 3 | 3 | 3 |
| 3 | Walk, fly, swim, boat | 4 | 3 | 4 | 5 |
| 4 | Smooth and voxel rendering from the same data | 7 | 4 | 4 | 3 |
| 5 | Shared sampling with the Minecraft implementation | 11 | 5 | 5 | 2 |
| 6 | Timeline playback | 4 | 4 | 4 | 3 |
| 7 | Overlays and cross-sections (reuse of existing panels and colour core) | 7 | 5 | 4 | 3 |
| 8 | Live parameter editing | 5 | 5 | 4 | 2 |
| 9 | Seed exploration and feature discovery | 3 | 4 | 4 | 3 |
| 10 | Side-by-side comparison | 4 | 4 | 4 | 4 |
| 11 | Agent access, screenshots, metrics, headless | 11 | 4 | 4 | 2 |
| 12 | Apple Silicon, Linux, Windows | 7 | 5 | 5 | 4 |
| 13 | Licence and dependency-policy fit | 5 | 5 | 3 | 2 |
| 14 | Maintenance and churn exposure | 6 | 4 | 2 | 3 |
| 15 | Effort to the vertical slice | 7 | 3 | 4 | 3 |
| | **Weighted score (out of 5)** | 100 | **4.15** | **3.92** | **2.77** |

Notes on the scores that decide it:

- **Row 2 is 3 for everyone.** No candidate has an existing library that streams terrain from
  continental scale to blocks. Bevy's terrain crates are stale, Terrain3D stops at 65.5 km without
  streaming, Voxel Tools' blocky LOD is incomplete. The terrain core is custom work in all three.
  This is the most important finding of the evaluation: **"use an engine" does not remove the hard
  part.**
- **Rows 13–14 separate A from B.** They reflect this project's unusually strict dependency policy
  and its existing investment in egui 0.37.
- **Row 15 favours B.** Camera, input, sky, fog, capture and split-screen exist in Bevy today.

### 3.7 Recommendation

**Winner (narrow): A — a focused wgpu terrain renderer inside the existing eframe/egui application,
behind the engine-agnostic core of *arch*.**
**Runner-up: B — Bevy.**
**Not recommended: C — Godot with Voxel Tools.**

The 0.23-point gap between A and B is smaller than the uncertainty in the scores. The recommendation
is therefore: **build the core first (it is identical for A and B), run the bake-off in *slice* §8,
and let its numbers confirm or overturn A.**

On the owner's instruction to prefer existing libraries over a custom engine: candidate A adds no
engine. It adds two draw pipelines, a camera and a capture path on libraries already in the lock
file. The parts of a game engine that Studio would actually use from Bevy are few (sky and fog,
input, screenshot, split-screen); the parts that are hard (terrain LOD, streaming, precision,
blocky far field) are not provided by any engine examined.

**Evidence that would flip the decision to Bevy:**

1. The spike shows A's plumbing costs more than about a week beyond B's, projected over the slice.
2. The owner wants presentation quality as a goal: physically based sky, volumetric fog, shadows,
   vegetation, water reflections. Bevy has these; A would have to grow them.
3. `bevy_egui` catches up with the egui version the panels use, and `big_space` ships a stable
   release for the current Bevy, removing two frictions.
4. A maintained Bevy terrain crate at the current version appears.
5. The dependency audit of Bevy's tree against the allow-list comes back clean and the owner accepts
   quarterly migrations as a cost of doing business.

**Evidence that would flip it to Godot:** a supported offscreen capture path on Linux and macOS,
finished blocky LOD in Voxel Tools, and an owner decision to accept either MPL-2.0 or a C++ shim in
the sampling path. All three would be needed.

**Evidence that would flip it away from desktop entirely:** a requirement that collaborators use
Studio with zero install. That would reopen the browser option for a *read-only* viewer of exported
tiles, not for the engine-linked tool.

### 3.8 Challenging the requirement set

| Requirement | Challenge | Proposed reading |
|---|---|---|
| Swimming and boating | Uninformative until rivers have sloped surfaces and flow vectors; today all water is a flat sea **[VERIFIED: column.rs:331-352]**. Physical fidelity is not the goal; representative traversal is. | Kinematic approximations specified in *arch* §13; built when `water_at` exists. Out of the slice. |
| "Minecraft-style voxel rendering" | Reproducing Minecraft's *look* (textures, biome tints, ambient occlusion, lighting model, foliage) is a large, endless task and adds no evidence. | Reproduce Minecraft's **block geometry and traversal** exactly; colour by material or overlay. The real game remains the reference for look. |
| "Seamless" continental to block | Truly seamless needs sub-cell detail the engine does not produce; below 400 m the surface is an interpolant. | Seamless in the *renderer* (no holes, no pops, no precision artefacts); honest about what the *data* contains at each level. |
| Timeline playback | The world path does not write time-resolved checkpoints today **[ASSUMPTION; session.rs:4-9 says the full history is never kept]**. | Design the source abstraction now; deliver stage stepping first; true playback when the engine writes checkpoints. |
| Live parameter editing | World-level edits cost minutes (60-minute ceiling **[VERIFIED: .planning/PROJECT.md:175]**). "Live" is only true for display and region-level parameters. | Three cost classes shown in the UI (*arch* §7.2); world-level edits run as a second session. |
| Neural model comparison | No model exists yet. | Any generator that writes a `.tmap` height tile is comparable today **[VERIFIED: README.md:331-339]**; nothing model-specific is needed in Studio. |
| Seed exploration | World creation takes minutes, so browsing seeds needs a cheaper preview than a full world. | A seed sheet from the cheapest recognisable stage; needs a timing measurement before it is promised. |
| Windows | No Windows evidence was gathered; the stack supports it on paper. | Smoke-tested in the slice, validated before daily use. |
| A "first-class product" | Risks pulling effort from the engine, which is what makes worlds better. | Protect the engine with the thin-frontend rule and the hard scope list in *slice* §1. |
