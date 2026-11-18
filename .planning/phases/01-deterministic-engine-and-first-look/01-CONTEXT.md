# Phase 1: Deterministic Engine and First Look - Context

**Gathered:** 2026-11-18 (assumptions mode)
**Status:** Ready for planning

<domain>
## Phase Boundary

A developer can generate a bounded, deterministic continent for any `(seed, k)` and look at it stage by stage, from the CLI and in a local browser viewer. Covers ENG-01..ENG-07 and VWR-01..VWR-04 (see `.planning/ROADMAP.md` Phase 1 success criteria 1-5).

Not in this phase: JNI / cdylib / Java mod / six-target CI (Phase 2), erosion, lakes, rivers, rock strata, downhill trace, parameter-swipe compare, difference maps, `tethys report` / `tethys diff` (Phase 3), climate and biomes (Phase 4), 3D view (Phase 6).
</domain>

<decisions>
## Implementation Decisions

### Repo and crate layout
- **D-01:** The Rust code is a Cargo workspace whose `Cargo.toml` is at the repo root. Its crates are top-level folders: `tethys-engine/` (library: stages, grid, hashing, map-file I/O) and `tethys-cli/` (binary `tethys`: CLI, render core, viewer). The engine crate has no server, async, image or text dependencies. When Phase 2 arrives, the Java mod goes in a top-level `tethys-mod/` folder and the JNI cdylib becomes another top-level crate that depends only on `tethys-engine`. Phase 1 creates neither.
- **D-02:** The viewer is a `tethys serve` subcommand of the same binary as `tethys render`. It is not a separate crate or binary. Both commands call the same render functions (DEC-A15: one render core, two front doors).
- **D-03:** Rust edition 2024 with a pinned root `rust-toolchain.toml` (1.98.1). ENG-04 is enforced mechanically on the engine crate with clippy `disallowed-methods` / `disallowed-types`, which ban std float transcendentals (exp, ln, powf, powi, sin, cos, tan, hypot and so on), `mul_add`, `HashMap`/`HashSet`, and wall-clock time inside stages. Note: the local `cargo` is the Homebrew formula, which ignores `rust-toolchain.toml`. The plan must say how the pinned toolchain is actually used (via rustup) or record that the pin is enforced only in CI.

### Map-file format, stage contract and caching
- **D-04:** The map-file format is our own minimal binary container, with one file per stage holding that stage's named output layers. The payload is raw little-endian arrays (mostly f32), uncompressed. A fixed header carries magic, schema version, engine version, seed, k, stage name, stage code version, metres per cell, domain origin, dims, parameter hash, input hashes and a layer table. Nothing nondeterministic goes in (no timestamps, paths or hostnames). The writer rejects NaN and infinity.
- **D-05:** The stage contract is a plain Rust trait (or a struct of function pointers). Each stage declares its name, code version, input layer names, output layer specs (name, units, meaning, valid range) and a serde parameter struct with defaults. Stages run from one ordered static pipeline list, so adding a stage means adding one entry there and editing no existing stage. There is no dynamic registry or plugin system. `layers.json` is generated from the output specs. Per-stage timings are recorded.
- **D-06:** The cache key is a blake3 hash over schema version, stage name, stage code version, canonical parameter bytes, seed, k and the upstream output hashes. Outputs live in per-continent directories addressed by that key, so parameter variants sit side by side. Parameters are JSON overrides of the Rust defaults (serde_json, fixed field order), and the same bytes are hashed. They are passed by file or flag on the CLI and as URL query parameters in the viewer. No TOML or RON.
- **D-07:** The ENG-05 determinism check is one library function exposed both as a `tethys` subcommand (name at the builder's discretion) and as an integration test. It generates the 3x3 grid of continents in several hash-derived shuffled visit orders, plus a fresh-process rerun, into separate directories, then compares blake3 hashes of every file and reports any differences. The engine is single-threaded in Phase 1 (no rayon).

### Continent placement, scale and uplift
- **D-08:** `k` is the jittered-grid cell coordinate `(cellX, cellZ)`, written `--k X,Z` on the CLI and in URLs, and used in cache directory names. Every grid cell holds exactly one continent. Cell spacing is at least the largest domain plus jitter slack, so neighbours never overlap and ocean always lies between them. Each continent gets a hashed size, centre jitter, shape parameters and a climate-band scalar. The climate band is stored in metadata but unused until Phase 4. Mapping a block to its continent is `floor(block / spacing)`, which keeps the Phase 2 lookup direct.
- **D-09:** A continent's size is the side of its square simulated domain. Each continent draws a loose seeded value of roughly 4k-16k blocks (the user does not want strict sizing). Land fills the interior, and the shelf, slope and abyss sit inside the domain edge, so the documented cell budgets hold (8k is about 1M cells, 16k about 4M at 8 blocks per cell).
- **D-10:** Horizontal scale is a parameter, `metres_per_block`, stored in every file header (metres per cell = metres_per_block x blocks per cell). The default is compressed, at about 20 m per block (an 8k continent reads as about 160 km), so landforms have room to vary. The planner may fine-tune the default within 10-30 m. Heights are in metres relative to a per-continent sea-level datum that is a parameter (0 m default), not a baked constant. Uplift defaults use real-world magnitudes (peaks about 2-4 km, shelf about -150 m, abyss about -3000 to -4000 m). Mapping metres to block height is a chunk-time concern (Phase 2), never done in simulation stages (ENG-03).
- **D-11:** Uplift is plate-lite (user choice), using three stages:
  - **Crust stage:** splits the continent domain into Voronoi crustal blocks from hashed seed points. Each block gets a hashed motion vector. The stage builds the continental footprint (the land/ocean base from a few hashed smooth shapes plus a margin profile giving shelf, slope and abyss) and labels each boundary convergent, divergent or transform from the relative motion.
  - **Uplift stage:** writes an `uplift` layer in metres. Convergent boundaries become mountain belts with smooth cross-profiles whose height and width scale with convergence rate. It also writes a `boundary_type` layer so belts are explainable.
  - **Relief stage:** computes `height = base + uplift + detail noise`, with noise amplitude as a separate parameter.

  Phase 1 success criterion 5 must hold: with noise amplitude 0 the ranges remain, and changing uplift or plate parameters moves them. The uplift layer is the contract that Phase 3 erosion consumes, so a fuller plate simulation can replace these stages later without changing anything downstream. There is no time-stepped plate motion.
- **D-12:** All randomness comes from a hand-written splitmix64 counter-based hash `hash(seed, salt, cellX, cellZ, i)`, with no rand crates. Gradient noise is hand-written over that hash (floor, multiply and add only). `libm` is used wherever exp, ln, pow, sin or cos are needed. Layers are stored as f32. Re-implement the conventions from the reference; never copy its code (it has no licence).

### Render core and viewer
- **D-13:** The render core lives in `tethys-cli`, not the engine. It provides:
  - colour maps from embedded 256-entry tables: a perceptual viridis-family map for magnitudes, and a diverging map centred on 0 for signed layers such as height relative to sea level;
  - linear or log scale and a user-set range;
  - NW 45-degree Lambert hillshade from the relief height, multiplied in;
  - RGBA at native cell resolution, encoded with the `png` crate.

  `tethys render --seed S --k X,Z --stage X --layer Y --out dir/` burns in a legend and scale bar using a small embedded bitmap font (no TTF stack) and writes the JSON sidecar specified in VWR-01. The viewer uses the same functions.
- **D-14:** `tethys serve`:
  - runs axum bound to 127.0.0.1, with tokio on minimal features;
  - embeds vendored htmx and Leaflet 1.9 (UMD, no build step) in the binary with `include_bytes!`, so no tower-http;
  - shows each view as one full-domain PNG per (stage, layer, render options), drawn as a Leaflet `CRS.Simple` `imageOverlay` with pixelated scaling. No tile pyramid until block zoom needs one.

  All views are GET URLs whose query string names seed, k, stage, layer, parameters, colour map, range, log and hillshade. The same URL returns HTML for people and JSON for `Accept: application/json` (sidecar, all-stage cell values for the cell inspector, page state). Clicking a cell loads an htmx fragment with that cell's values at every stage (VWR-04). Missing stages are computed on demand through the cache (`spawn_blocking`).

### Dependencies (approved by user 2026-11-18)
- **D-15:** Approved for Phase 1: `tokio` (minimal features), `serde` + `serde_json`, `blake3`, `libm`, `png`, `clap` (derive). Already authorised: `axum`, htmx and Leaflet (vendored). Avoided by design: `tower-http`, `colorous`, `image`, `tempfile`, text-rasterising crates. Deferred, not to be added in Phase 1: `rayon`, `rand_*`, `noise` / `fastnoise-lite`, `bytemuck`, `postcard`, `lz4_flex`, `memmap2`, `toml` / `ron`, `indexmap`, `thiserror`, oxscape. Any other new crate needs user confirmation.

### Post-research decisions (user, 2026-11-18)
- **D-16:** Resolves the D-03 toolchain note. Install the pinned toolchain via rustup (`rustup toolchain install 1.98.1 --profile minimal -c clippy -c rustfmt`), and run all plan build, test and clippy commands through `~/.cargo/bin/cargo` so `rust-toolchain.toml` is honoured locally. Homebrew cargo is not used for verification.
- **D-17:** Continent size keeps the 4k-block minimum for defaults and for every acceptance check, including the ENG-05 determinism grid. The user is not convinced small continents give accurate results. A clearly labelled experimental/test-only size override below 4k (for example down to 256) may exist so we can find out whether small sizes are useful. No success criterion or acceptance test may depend on it. Tests that must run at full size may run in release mode.
- **D-18:** The render JSON sidecar carries both `param_hash` and `cache_key`.
- **D-19:** The legend and scale text use the font8x8 bitmap font (128 glyphs, stated public domain). Record its source and sha256 in `THIRD_PARTY.md`, alongside the vendored JS and colour-map tables.

### Claude's Discretion
- Exact subcommand names other than `render` and `serve` (for example `generate`, `layers`, `check-determinism`).
- Exact header byte layout, magic value and cache directory naming scheme, within D-04 and D-06.
- The exact `metres_per_block` default within 10-30 m, the Voronoi block count, belt profile shapes and parameter defaults (DEC-A14: values may change later).
- Bitmap font choice, as long as its licence is permissive or public domain.
- Whether the blake3 `pure` feature is enabled now (researcher to advise; see canonical refs).
</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

- `.planning/PROJECT.md` — Key Decisions (DEC-01, DEC-05, DEC-06, DEC-08, DEC-A01, DEC-A06, DEC-A08, DEC-A13/A14, DEC-A15, DEC-A19), Constraints (determinism, licensing, engineering policy)
- `.planning/REQUIREMENTS.md` — ENG-01..ENG-07, VWR-01..VWR-04
- `.planning/ROADMAP.md` — Phase 1 goal and success criteria
- `.planning/intel/decisions.md`, `.planning/intel/constraints.md` — synthesised decisions and constraints with source citations
- `docs/brainstorm/2026-11-17-engine-and-poc-criteria.md` — engine and POC criteria, viewer spec (hillshade, heat maps, CRS.Simple, one render core)
- `docs/research/2026-11-17-rust-world-engine-findings.md` — gap list (G7 uplift, G9 determinism), algorithm references
- `docs/research/2026-11-17-resources-crates-and-datasets.md` — crate candidates and licence notes (noise crates need libm-safety check)
- `docs/vision/2026-11-17-tethys-vision-v0.1.md` — principles; geographic compression discussion
- `~/repos/mine/rustApps/worldgen-reference/` — viewer pattern, `Grid<T>`, splitmix hashing, per-stage timings. **No licence: conventions only, never copy code.**

**Research hand-off (from assumptions analysis, for gsd-phase-researcher):**
- blake3: current version and licence; C/asm SIMD via `cc` versus the `pure` feature under `cargo zigbuild` / `cargo xwin` (Phase 2 cross-builds)
- libm: current version; confirm results are bit-identical on x86_64 and aarch64 with no architecture-specific fast paths
- Leaflet 1.9.x UMD versus 2.x ESM for no-build vendoring; `CRS.Simple` with non-square `imageOverlay` bounds; `image-rendering: pixelated`
- htmx 2.x: exact licence; how `HX-Request` interacts with `Accept`-based HTML/JSON negotiation
- Licences of embedded colour-map data (viridis CC0; Crameri MIT) and of the bitmap font
- Plausible uplift and shelf defaults at the compressed scale (D-10); simple plate-boundary classification for Voronoi blocks (D-11)
</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- None in this repo. It is greenfield: docs and `.planning/` only. The Gortex index holds only docs.
- The reference repo (`~/repos/mine/rustApps/worldgen-reference/`) offers conventions only:
  - splitmix64 hashing (`src/rng.rs`)
  - exact-ops gradient noise (`src/noise.rs`)
  - hard-coded stage calls with timings (`src/lib.rs`)
  - colour ramps (`src/render.rs`)
  - axum server shape (`src/bin/server.rs`)

### Established Patterns
- The reference is a single package with tokio "full", axum and image in the lib, a POST-JSON API returning base64 images, and a TypeScript/esbuild frontend. Do not follow these patterns: they break native-crate cleanliness, addressability and the no-build-step rule.
- The reference uses std f32 transcendentals freely (`src/elevation.rs`). Tethys must not (D-03, D-12).

### Integration Points
- The map files (D-04) are the boundary to the Phase 2 column function and the Phase 3 stages.
- The `uplift` layer (D-11) is consumed by Phase 3 erosion.
- `k = (cellX, cellZ)` and the grid spacing (D-08) drive the Phase 2 block-to-continent lookup.
</code_context>

<specifics>
## Specific Ideas

- The user wants the Rust crates `tethys-engine/` and `tethys-cli/` at the repo root (not nested in a `tethys-rust/` folder), and the Java mod later in `tethys-mod/`.
- Horizontal scale must be a parameter. The compressed default is chosen "so we get some good variation".
- Continent sizing should be loose, not strict.
- The user asked why there is no plate simulation and chose plate-lite (Voronoi crustal blocks with motion vectors and boundary classification) over simple geometric belts. Ranges should have a tectonic reason.
</specifics>

<deferred>
## Deferred Ideas

- A full time-stepped plate simulation (moving and colliding plates, crust thickening). It could replace the plate-lite stages later through the same `uplift` layer contract.
- A tile pyramid (XYZ) for the map view, deferred until block zoom needs it.

### Reviewed Todos (not folded)
None, because no pending todos matched this phase.
</deferred>
