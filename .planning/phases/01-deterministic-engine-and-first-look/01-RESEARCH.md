# Phase 1: Deterministic Engine and First Look - Research

**Researched:** 2026-11-18
**Domain:** Deterministic Rust simulation engine (Cargo workspace), custom binary map format, blake3 cache, plate-lite uplift, PNG render core, local axum + htmx + Leaflet viewer
**Confidence:** HIGH for stack, determinism rules and viewer mechanics (verified by compile/clippy probes and primary sources this session); MEDIUM for uplift/shelf default magnitudes (textbook figures plus judgement); LOW only where tagged `[ASSUMED]`

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions

#### Repo and crate layout
- **D-01:** The Rust code is a Cargo workspace whose `Cargo.toml` is at the repo root. Its crates are top-level folders: `tethys-engine/` (library: stages, grid, hashing, map-file I/O) and `tethys-cli/` (binary `tethys`: CLI, render core, viewer). The engine crate has no server, async, image or text dependencies. When Phase 2 arrives, the Java mod goes in a top-level `tethys-mod/` folder and the JNI cdylib becomes another top-level crate that depends only on `tethys-engine`. Phase 1 creates neither.
- **D-02:** The viewer is a `tethys serve` subcommand of the same binary as `tethys render`. It is not a separate crate or binary. Both commands call the same render functions (DEC-A15: one render core, two front doors).
- **D-03:** Rust edition 2024 with a pinned root `rust-toolchain.toml` (1.98.1). ENG-04 is enforced mechanically on the engine crate with clippy `disallowed-methods` / `disallowed-types`, which ban std float transcendentals (exp, ln, powf, powi, sin, cos, tan, hypot and so on), `mul_add`, `HashMap`/`HashSet`, and wall-clock time inside stages. Note: the local `cargo` is the Homebrew formula, which ignores `rust-toolchain.toml`. The plan must say how the pinned toolchain is actually used (via rustup) or record that the pin is enforced only in CI.

#### Map-file format, stage contract and caching
- **D-04:** The map-file format is our own minimal binary container, with one file per stage holding that stage's named output layers. The payload is raw little-endian arrays (mostly f32), uncompressed. A fixed header carries magic, schema version, engine version, seed, k, stage name, stage code version, metres per cell, domain origin, dims, parameter hash, input hashes and a layer table. Nothing nondeterministic goes in (no timestamps, paths or hostnames). The writer rejects NaN and infinity.
- **D-05:** The stage contract is a plain Rust trait (or a struct of function pointers). Each stage declares its name, code version, input layer names, output layer specs (name, units, meaning, valid range) and a serde parameter struct with defaults. Stages run from one ordered static pipeline list, so adding a stage means adding one entry there and editing no existing stage. There is no dynamic registry or plugin system. `layers.json` is generated from the output specs. Per-stage timings are recorded.
- **D-06:** The cache key is a blake3 hash over schema version, stage name, stage code version, canonical parameter bytes, seed, k and the upstream output hashes. Outputs live in per-continent directories addressed by that key, so parameter variants sit side by side. Parameters are JSON overrides of the Rust defaults (serde_json, fixed field order), and the same bytes are hashed. They are passed by file or flag on the CLI and as URL query parameters in the viewer. No TOML or RON.
- **D-07:** The ENG-05 determinism check is one library function exposed both as a `tethys` subcommand (name at the builder's discretion) and as an integration test. It generates the 3x3 grid of continents in several hash-derived shuffled visit orders, plus a fresh-process rerun, into separate directories, then compares blake3 hashes of every file and reports any differences. The engine is single-threaded in Phase 1 (no rayon).

#### Continent placement, scale and uplift
- **D-08:** `k` is the jittered-grid cell coordinate `(cellX, cellZ)`, written `--k X,Z` on the CLI and in URLs, and used in cache directory names. Every grid cell holds exactly one continent. Cell spacing is at least the largest domain plus jitter slack, so neighbours never overlap and ocean always lies between them. Each continent gets a hashed size, centre jitter, shape parameters and a climate-band scalar. The climate band is stored in metadata but unused until Phase 4. Mapping a block to its continent is `floor(block / spacing)`, which keeps the Phase 2 lookup direct.
- **D-09:** A continent's size is the side of its square simulated domain. Each continent draws a loose seeded value of roughly 4k-16k blocks (the user does not want strict sizing). Land fills the interior, and the shelf, slope and abyss sit inside the domain edge, so the documented cell budgets hold (8k is about 1M cells, 16k about 4M at 8 blocks per cell).
- **D-10:** Horizontal scale is a parameter, `metres_per_block`, stored in every file header (metres per cell = metres_per_block x blocks per cell). The default is compressed, at about 20 m per block (an 8k continent reads as about 160 km), so landforms have room to vary. The planner may fine-tune the default within 10-30 m. Heights are in metres relative to a per-continent sea-level datum that is a parameter (0 m default), not a baked constant. Uplift defaults use real-world magnitudes (peaks about 2-4 km, shelf about -150 m, abyss about -3000 to -4000 m). Mapping metres to block height is a chunk-time concern (Phase 2), never done in simulation stages (ENG-03).
- **D-11:** Uplift is plate-lite (user choice), using three stages:
  - **Crust stage:** splits the continent domain into Voronoi crustal blocks from hashed seed points. Each block gets a hashed motion vector. The stage builds the continental footprint (the land/ocean base from a few hashed smooth shapes plus a margin profile giving shelf, slope and abyss) and labels each boundary convergent, divergent or transform from the relative motion.
  - **Uplift stage:** writes an `uplift` layer in metres. Convergent boundaries become mountain belts with smooth cross-profiles whose height and width scale with convergence rate. It also writes a `boundary_type` layer so belts are explainable.
  - **Relief stage:** computes `height = base + uplift + detail noise`, with noise amplitude as a separate parameter.

  Phase 1 success criterion 5 must hold: with noise amplitude 0 the ranges remain, and changing uplift or plate parameters moves them. The uplift layer is the contract that Phase 3 erosion consumes, so a fuller plate simulation can replace these stages later without changing anything downstream. There is no time-stepped plate motion.
- **D-12:** All randomness comes from a hand-written splitmix64 counter-based hash `hash(seed, salt, cellX, cellZ, i)`, with no rand crates. Gradient noise is hand-written over that hash (floor, multiply and add only). `libm` is used wherever exp, ln, pow, sin or cos are needed. Layers are stored as f32. Re-implement the conventions from the reference; never copy its code (it has no licence).

#### Render core and viewer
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

#### Dependencies (approved by user 2026-11-18)
- **D-15:** Approved for Phase 1: `tokio` (minimal features), `serde` + `serde_json`, `blake3`, `libm`, `png`, `clap` (derive). Already authorised: `axum`, htmx and Leaflet (vendored). Avoided by design: `tower-http`, `colorous`, `image`, `tempfile`, text-rasterising crates. Deferred, not to be added in Phase 1: `rayon`, `rand_*`, `noise` / `fastnoise-lite`, `bytemuck`, `postcard`, `lz4_flex`, `memmap2`, `toml` / `ron`, `indexmap`, `thiserror`, oxscape. Any other new crate needs user confirmation.

#### Specific Ideas (from CONTEXT.md `<specifics>`)
- The user wants the Rust crates `tethys-engine/` and `tethys-cli/` at the repo root (not nested in a `tethys-rust/` folder), and the Java mod later in `tethys-mod/`.
- Horizontal scale must be a parameter. The compressed default is chosen "so we get some good variation".
- Continent sizing should be loose, not strict.
- The user asked why there is no plate simulation and chose plate-lite (Voronoi crustal blocks with motion vectors and boundary classification) over simple geometric belts. Ranges should have a tectonic reason.

### Claude's Discretion
- Exact subcommand names other than `render` and `serve` (for example `generate`, `layers`, `check-determinism`).
- Exact header byte layout, magic value and cache directory naming scheme, within D-04 and D-06.
- The exact `metres_per_block` default within 10-30 m, the Voronoi block count, belt profile shapes and parameter defaults (DEC-A14: values may change later).
- Bitmap font choice, as long as its licence is permissive or public domain.
- Whether the blake3 `pure` feature is enabled now (researcher to advise; see canonical refs).

### Deferred Ideas (OUT OF SCOPE)
- A full time-stepped plate simulation (moving and colliding plates, crust thickening). It could replace the plate-lite stages later through the same `uplift` layer contract.
- A tile pyramid (XYZ) for the map view, deferred until block zoom needs it.

Also out of this phase (CONTEXT `<domain>`): JNI / cdylib / Java mod / six-target CI (Phase 2), erosion, lakes, rivers, rock strata, downhill trace, parameter-swipe compare, difference maps, `tethys report` / `tethys diff` (Phase 3), climate and biomes (Phase 4), 3D view (Phase 6).
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| ENG-01 | Engine (library + `tethys` CLI) with `(seed, k)` writes per-continent map files in a versioned format; every map file, sidecar and report carries a schema version | Map-file layout (Pattern 3), `continent.json`, sidecar schema; `schema_version` in every JSON (Code Examples) |
| ENG-02 | Stages declare named inputs/outputs, each output saved; params + inputs hashed (blake3) so a run restarts from any stage reusing cached upstream; new stage added without editing existing ones | Stage trait + static `PIPELINE` slice (Pattern 2); length-prefixed blake3 cache key (Pattern 4); per-stage param sections so a relief change leaves crust/uplift keys unchanged (testable) |
| ENG-03 | Engine simulates in metres; no block heights or build-height constants in stages | All height layers in `m`; `metres_per_block` and sea-level datum are params; blocks only appear in domain origin/size (horizontal placement), never vertical (Pitfall 9) |
| ENG-04 | Determinism discipline (no fast-math, libm, fixed-order reductions, ordered maps, pinned RNG, index tie-breaks) | Verified clippy `disallowed-methods` / `disallowed-types` config scoped to the engine crate and denied via `[lints.clippy]` (probe output below); RFC 3514 float semantics; libm arch paths are correctly-rounded ops only |
| ENG-05 | Byte-identical files regardless of visit order on a 3x3 grid with shuffled orders | `check_determinism` library fn + `tethys check-determinism` + integration test using `env!("CARGO_BIN_EXE_tethys")` for the fresh-process rerun; timings kept out of the compared tree (Pitfall 3) |
| ENG-06 | Jittered grid keyed by `hash(seed, cellX, cellZ)`, per-continent size ~4k-16k, shape, climate band; closed; ocean between neighbours | Placement math with jitter bounded by `(spacing - size)/2` so domains never cross their grid cell (Pattern 5); edge-window guarantees ocean ring; `div_euclid` for negative coordinates (Pitfall 6) |
| ENG-07 | Relief from an uplift model over a bounded domain; noise only perturbs detail | Plate-lite: Voronoi blocks, exact bisector distance, closing-rate classification, polynomial belt profile (Pattern 6); criterion-5 tests with noise amplitude 0 |
| VWR-01 | `tethys render ... --out dir/` PNG with legend + scale + JSON sidecar; generated `layers.json` | Render core (Pattern 7), png 0.18 encoder API (verified), font8x8 public-domain glyphs, viridis (CC0) + Crameri vik (MIT) tables |
| VWR-02 | Local axum viewer, same render code, step stages, pan/zoom PNG map, addressable URLs, HTML or JSON per `Accept` | Verified minimal axum/tokio feature set compiles and serves on a current-thread runtime; negotiation rule (htmx 2 sends no `Accept` header, verified in source); Leaflet 1.9.4 `CRS.Simple` + `imageOverlay` `className` |
| VWR-03 | Heat map any scalar layer: legend, perceptual/diverging, adjustable range, log scale, NW 45-degree hillshade | Colour-map choice per layer spec (`signed` flag), log transform rules, Lambert hillshade with sqrt only (Code Examples) |
| VWR-04 | Click a cell -> values at every stage as HTML fragment and JSON | `/cell` endpoint; Leaflet click latlng -> `(x, z)` mapping with bounds `[[-H,0],[0,W]]`; `htmx.ajax` swap into inspector |
</phase_requirements>

## Summary

This is a greenfield phase: the repo holds only docs and `.planning/`, and Gortex confirms zero code symbols in the tracked `Tethys` repo (search for hash/noise/grid/render/colormap returned 0 results), so there is nothing to reuse in-repo. Every locked decision checks out against current sources. The approved crates all exist at current versions with licences that fit the natives rule, and the package-legitimacy seam rates all eight `OK`. A scratch compile probe confirmed the exact minimal feature set works on rustc 1.98.1: `axum` without default features plus `tokio` with only `rt`, `macros` and `net`, serving on a current-thread runtime with `spawn_blocking`, Accept-based JSON, `png` 0.18 RGBA encoding, `blake3` `pure`, `libm` and `clap` derive. The release binary is about 1.6 MB.

Determinism (ENG-04/05) can be enforced mechanically, as D-03 intends. A clippy probe showed that `disallowed-methods` accepts primitive paths such as `f32::exp`, `f32::powi`, `f64::sin` and `f32::mul_add`, plus `std::time::Instant::now`. A `clippy.toml` placed in one crate's directory scopes the bans to that crate: the CLI crate's `x.exp()` was not flagged. `[lints.clippy] disallowed_methods = "deny"` turns violations into errors, and a local `#[allow(clippy::disallowed_methods)]` exempts the one timing call. Rust's float semantics (RFC 3514) guarantee IEEE-exact `+ - * / sqrt` on x86_64 and aarch64 and rule out silent FMA contraction. The std docs state that `powf/exp/ln/sin/hypot/powi` have non-deterministic precision, which is exactly why they are banned. libm 0.2.16's architecture-specific paths cover only `sqrt`, `fma`, `rint`, `floor`, `ceil` and `trunc`, all correctly-rounded operations, so its transcendentals are the same software code on both 64-bit architectures. Recommend enabling blake3 `pure` now: on aarch64 blake3's build.rs compiles NEON C intrinsics unconditionally (no fallback when no C compiler is found), and the hash output is identical either way, so `pure` removes a C-toolchain dependency from the Phase 2 cross-builds at negligible cost.

The viewer stays small. Leaflet 1.9.4 is still the latest stable release (2.0 is in beta), htmx 2.0.11 is the latest 2.x (0BSD), and both vendor as single UMD files. htmx 2.0.11 sets `HX-Request` but no `Accept` header, so the server rule is: JSON only when `Accept` explicitly contains `application/json`; otherwise HTML, as a fragment if `HX-Request: true`, else the full page. The map must be a bare, domain-sized PNG so that click coordinates map exactly to cells. The legend is burned only into CLI renders and served separately to the viewer. The main traps are a u64 seed overflowing JavaScript numbers, timings files breaking the byte-compare, negative-k flooring, unbounded parameters letting a URL allocate gigabytes, and DNS rebinding against a 127.0.0.1 server.

**Primary recommendation:** Build it as 4-5 vertical slices: workspace skeleton and engine primitives; crust stage end to end to file and PNG; uplift and relief with the criterion-5 tests; determinism check; viewer. Hand-write the hash, noise, map format and plate-lite exactly as locked. Use `blake3` with `pure`, a crate-scoped `clippy.toml` with lints set to deny, polynomial kernels instead of `exp` in hot loops, and a Host-header check plus parameter range validation on the viewer.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Continent placement `(seed,k)` -> size/origin/jitter/climate band | Engine library (`tethys-engine`) | — | Pure function; Phase 2 JNI reuses it for block->continent lookup |
| Stages (crust, uplift, relief), hash, noise, grid | Engine library | — | Determinism-critical; clippy bans apply here only |
| Map-file read/write, cache keys, pipeline runner, `layers.json` data | Engine library | CLI (filesystem paths, CLI flags) | Format is the engine/viewer/mod boundary (DEC-A01); engine owns bytes, CLI owns where they go |
| Determinism check (compare hashes of trees) | Engine library fn | CLI (`check-determinism`, fresh-process spawn) | Process spawning is a CLI concern; comparison logic is reusable |
| Colour maps, scaling, hillshade, legend, font, PNG encoding | CLI crate (render core module) | — | D-01/D-13: engine has no image/text deps |
| HTTP viewer (axum), HTML/JSON negotiation, static assets | CLI crate (`serve` module) | Browser (Leaflet pan/zoom, htmx swap) | D-02/D-14 |
| Pan/zoom, click->cell, inspector swap | Browser | Server (cell values JSON/HTML) | Leaflet + htmx; no build step |
| Generation on demand in viewer | CLI (`spawn_blocking` + mutex) | Engine pipeline | Keeps the async runtime free; serialises CPU-bound work |

## Project Constraints (from CLAUDE.md)

No `./CLAUDE.md` or `.claude/CLAUDE.md` exists in this repo, and no project skills exist. The user's global instructions still bind every agent working here:

- **GSD Lean / iterative-delivery (mandatory):** smallest useful vertical slices; run a Gortex semantic reuse check before every new symbol (currently trivially empty, but executors must still run it and record it); keep single-use logic inline or local; two uses means duplicate with a `// note:` comment, three or more means evaluate extraction; no registries, factories, plugin systems or speculative generics; new dependencies, patterns or layers need developer confirmation (D-15 already approves the Phase 1 set); module size of 300 lines and component size of 150 lines are advisory; tests proportional to risk; one automated repair attempt per failed check; mandatory minimal-diff self-review before completion.
- **Gortex (mandatory for indexed source):** use `explore`, `read` and `search` rather than Read/Grep for indexed code; before mutation run `change(operation:"impact")`; mutate with `edit` or `refactor`; afterwards run `change(operation:"detect")`, then `tests`, `guards` and `contract`. The `Tethys` repo is tracked by the Gortex daemon (`workspace repos` lists it).
- **Licensing (PROJECT.md):** anything shipped in natives must be MIT, Apache-2.0, BSD, ISC, Zlib or CC0. Never copy code from `~/repos/mine/rustApps/worldgen-reference/`, which has no LICENSE file.
- **EBEN:** no project note under `~/repos/mine/eben-vault/10-Projects/` mentions Tethys (searched), so no status-log update applies.

## Standard Stack

### Core
| Library | Version | Purpose | Why Standard |
|---------|---------|---------|--------------|
| `blake3` | 1.8.7 (2026-08-20), CC0-1.0 OR Apache-2.0 | Cache keys, file hashes, determinism compare | Fast, licence fits natives `[VERIFIED: crates.io API]` |
| `libm` | 0.2.16 (2026-01-24), MIT | exp/ln/pow/sin/cos when unavoidable | Pure-Rust; arch paths only for correctly-rounded ops `[VERIFIED: docs.rs libm 0.2.16 src/math/arch/mod.rs]` |
| `serde` (+derive) | 1.0.229, MIT OR Apache-2.0 | Param structs, sidecars | Approved D-15 `[VERIFIED: crates.io API]` |
| `serde_json` | 1.0.154, MIT OR Apache-2.0 | Param overrides, canonical param bytes, sidecars, `layers.json` | `json!` maps are BTreeMap-ordered without `preserve_order` (probe printed `{"a":2,"b":1}`) `[VERIFIED: local probe]` |
| `png` | 0.18.1 (2026-02-14), MIT OR Apache-2.0 | RGBA PNG encoding (CLI crate only) | `Encoder::new(w, width, height)`, `set_color`, `set_depth`, `set_compression`, `write_header` `[VERIFIED: docs.rs png 0.18.1]` |
| `clap` (derive) | 4.6.8 (2026-11-16), MIT OR Apache-2.0 | CLI subcommands | Approved D-15 `[VERIFIED: crates.io API]` |
| `axum` | 0.8.9 (2026-04-14), MIT | Viewer HTTP | Authorised; route captures use `/{key}` and `/:key` panics `[VERIFIED: docs.rs axum 0.8.9 Router]` |
| `tokio` | 1.54.1 (2026-10-21), MIT | Runtime for axum | Minimal features `rt`, `macros`, `net` suffice `[VERIFIED: local compile probe]` |

Vendored front-end assets (no npm or build step):
| Asset | Version | Licence | Notes |
|-------|---------|---------|-------|
| Leaflet | 1.9.4 (2023-05-18, still `latest`; 2.0.0-beta.4 2026-11-12) | BSD-2-Clause | `dist/leaflet.js` + `dist/leaflet.css` (UMD) `[VERIFIED: npm registry]` |
| htmx | 2.0.11 (2026-09-22, `latest`; 4.0.2 is `next`) | 0BSD | `dist/htmx.min.js`, 52,182 bytes `[VERIFIED: npm registry + unpkg download]` |

Embedded data (not crates):
| Data | Source | Licence | Notes |
|------|--------|---------|-------|
| viridis 256 RGB floats | `BIDS/colormap` `option_d.py` (`cm_data`, 256 rows) | CC0 1.0 | `[VERIFIED: BIDS/colormap LICENSE.txt]` |
| vik (diverging) 256 RGB floats | `callumrollo/cmcrameri` `cmcrameri/cmaps/vik.txt` (256 lines) | MIT, "Copyright (c) 2020 Fabio Crameri" (Zenodo record also MIT) | Keep the copyright notice in a `THIRD_PARTY.md` `[VERIFIED: cmcrameri LICENSE, zenodo.org/records/1243862]` |
| font8x8_basic (128 glyphs x 8 bytes, LSB = leftmost pixel) | `dhepper/font8x8` `font8x8_basic.h` | Public Domain (states it derives from public-domain VGA fonts) | `[VERIFIED: font8x8 README + header]`; provenance caveat in Assumptions |

### Supporting
None. D-15 forbids further crates. `serde_urlencoded` arrives transitively through axum's `query` feature, so `Query<Vec<(String, String)>>` is available without a new direct dependency.

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| blake3 `pure` | default (asm/C SIMD) | Slightly faster hashing, but needs a C compiler on every cross target, and on aarch64 NEON C is compiled with no fallback. Hashing about 100 MB per continent costs well under 1 s either way `[ASSUMED]` |
| Crameri vik | hand-authored blue-white-brown ramp | No licence notice needed, but not perceptually uniform |
| font8x8 | hand-drawn 5x7 glyphs | No provenance question, but about 95 glyphs to author by hand and easy to get wrong |
| Exact EDT for shelf distance | implicit-field margin profile | EDT (Felzenszwalb-Huttenlocher) gives uniform shelf widths; the field profile is about 10 lines. Start with the field profile, which DEC-A14 allows to be simple |

**Installation (`Cargo.toml` excerpts; versions verified this session):**
```toml
# tethys-engine/Cargo.toml [dependencies]
blake3 = { version = "1.8.7", features = ["pure"] }
libm = "0.2.16"
serde = { version = "1.0.229", features = ["derive"] }
serde_json = "1.0.154"

# tethys-cli/Cargo.toml [dependencies]
tethys-engine = { path = "../tethys-engine" }
axum = { version = "0.8.9", default-features = false, features = ["tokio", "http1", "query", "json"] }
tokio = { version = "1.54", default-features = false, features = ["rt", "macros", "net"] }
png = "0.18.1"
clap = { version = "4.6.8", features = ["derive"] }
serde = { version = "1.0.229", features = ["derive"] }
serde_json = "1.0.154"
libm = "0.2.16"     # only if the render core wants log10/cos; optional
```
Probe result for this exact set (minus the path dependency): it compiled and ran on rustc 1.98.1 (Homebrew), the HTTP round trip returned `{"n":2}`, the PNG encode produced 73 bytes, the dependency tree has 145 lines and the release binary is 1,668,256 bytes. `[VERIFIED: local compile probe]`

## Package Legitimacy Audit

| Package | Registry | Age | Downloads (weekly) | Source Repo | Verdict | Disposition |
|---------|----------|-----|-----------|-------------|---------|-------------|
| tokio | crates.io | since 2016 | ~24.6M | github.com/tokio-rs/tokio | OK | Approved (D-15) |
| axum | crates.io | since 2021 | ~13.2M | github.com/tokio-rs/axum | OK | Approved (authorised) |
| serde | crates.io | since 2014 | ~34.4M | github.com/serde-rs/serde | OK | Approved (D-15) |
| serde_json | crates.io | since 2015 | ~34.6M | github.com/serde-rs/json | OK | Approved (D-15) |
| blake3 | crates.io | since 2019 | ~5.0M | github.com/BLAKE3-team/BLAKE3 | OK | Approved (D-15) |
| libm | crates.io | since 2018 | ~13.8M | github.com/rust-lang/compiler-builtins | OK | Approved (D-15) |
| png | crates.io | since 2015 | ~9.4M | github.com/image-rs/image-png | OK | Approved (D-15) |
| clap | crates.io | since 2015 | ~22.9M | github.com/clap-rs/clap | OK | Approved (D-15) |

Seam: `gsd-tools query package-legitimacy check --ecosystem crates ...` returned all `OK`, no postinstall (crates have no install scripts; blake3 has a `build.rs` that compiles C only when `pure` is off).
**Packages removed due to [SLOP] verdict:** none
**Packages flagged as suspicious [SUS]:** none
Vendored JS (Leaflet 1.9.4, htmx 2.0.11) is pinned by exact version from the npm registry or unpkg. The plan should record their sha256 in `THIRD_PARTY.md`.

## Architecture Patterns

### System Architecture Diagram

```
 CLI: tethys generate/render/layers/check-determinism        Browser
          |                                                   |  GET /?seed&k&stage&layer&cmap&min&max&log&hs&p.*
          v                                                   v
 +------------------- tethys-cli ------------------------------------------+
 | arg/query parse -> Params (defaults + JSON overrides, deny_unknown,     |
 |                    range-validated)                                     |
 |        |                                    axum (127.0.0.1, Host check)|
 |        |                                    Accept/HX-Request negotiation|
 |        v                                           | spawn_blocking+Mutex|
 |  Render core: layer f32 -> scale(lin/log, range) -> colour LUT          |
 |               x hillshade(relief height) -> RGBA -> [legend+scale (CLI)]|
 |               -> png encode ; sidecar JSON                              |
 +--------|----------------------------------------------|-----------------+
          v                                              v
 +------------------- tethys-engine (no I/O deps beyond std::fs) ----------+
 | continent_spec(seed,k): hash -> size, origin, jitter, shape, climate    |
 |        |                                                                |
 |        v   PIPELINE: &[&dyn Stage] = [crust, uplift, relief]            |
 | for stage: key = blake3(schema|name|code_ver|params|seed|k|input hashes)|
 |            cache hit? read file : run(inputs, params) -> layers         |
 |            -> validate finite + valid range -> write tmp -> rename      |
 |   crust:  Voronoi blocks + motion -> plate_id, base_height              |
 |   uplift: boundary class + belt profile -> uplift, boundary_type        |
 |   relief: base + uplift + amp * fbm -> height                           |
 +--------|----------------------------------------------------------------+
          v
   <out>/<seed>/k<X>_<Z>/continent.json, <stage>-<key16>.tmap ...   (hash-compared tree)
   timings -> stderr or --timings file OUTSIDE the continent tree
```

### Recommended Project Structure
```
Cargo.toml                 # [workspace] resolver = "3", members, [workspace.package] edition = "2024"
rust-toolchain.toml        # channel = "1.98.1", components = ["clippy", "rustfmt"]
THIRD_PARTY.md             # Leaflet, htmx, viridis, vik, font8x8 notices + sha256
tethys-engine/
  Cargo.toml               # [lints.clippy] disallowed_methods/types = "deny"
  clippy.toml              # determinism bans (engine only)
  src/lib.rs               # pub API: generate, continent_spec, PIPELINE, layers catalogue
  src/hash.rs              # splitmix64 + hash(seed,salt,cx,cz,i) + unit floats
  src/noise.rs             # gradient noise + fbm (floor/mul/add only)
  src/grid.rs              # flat Vec<f32>/Vec<u8> grids, dims
  src/continent.rs         # placement (D-08/D-09)
  src/params.rs            # per-stage param structs, overrides, validation, canonical bytes
  src/mapfile.rs           # header + layer table read/write, NaN/inf rejection
  src/pipeline.rs          # Stage trait, PIPELINE, cache key, runner, timings
  src/stages/{crust,uplift,relief}.rs
  src/determinism.rs       # compare trees (blake3 of every file), shuffled orders
  tests/                   # engine integration tests (criterion 5, closure, cache reuse)
tethys-cli/
  Cargo.toml
  src/main.rs              # clap: generate, layers, render, serve, check-determinism
  src/render/{mod,colormap,font,png_out}.rs   # one render core
  src/serve/{mod,html}.rs  # axum routes, negotiation, escaping
  assets/                  # htmx.min.js, leaflet.js, leaflet.css, app.js, app.css (include_bytes!)
  tests/determinism.rs     # spawns env!("CARGO_BIN_EXE_tethys") for fresh-process rerun
```
(File split is advisory. Merge where a file would be under about 40 lines; GSD Lean says do not split just to split.)

### Pattern 1: Toolchain pin that actually applies
**What:** `rust-toolchain.toml` with `channel = "1.98.1"`. Homebrew `cargo` at `/opt/homebrew/bin/cargo` comes first on PATH and ignores the file. It happens to be exactly 1.98.1 today (`cargo 1.98.1 (797e8a9bc 2026-08-05) (Homebrew)`). rustup 1.29.1 is installed, but its only toolchain is `stable` = rustc 1.89.0, and `~/.cargo/bin` (rustup proxies) sits after Homebrew on PATH. `[VERIFIED: local probe]`
**Recommendation:** Wave 0 runs `rustup toolchain install 1.98.1 --profile minimal -c clippy -c rustfmt`. All plan verification commands then call the rustup proxy explicitly: `~/.cargo/bin/cargo clippy ...` and `~/.cargo/bin/cargo test ...`, which read `rust-toolchain.toml`. If the install is not wanted, record that "the pin is enforced in CI (Phase 2); locally Homebrew 1.98.1 matches by coincidence" and add a one-line guard that fails when `rustc -V` does not start with `rustc 1.98.1`.

### Pattern 2: Stage contract + static pipeline (D-05)
```rust
// Sketch (names are proposals). Plain trait, static list, no registry.
pub struct LayerSpec { pub name: &'static str, pub units: &'static str, pub meaning: &'static str,
                       pub valid: (f32, f32), pub dtype: DType, pub signed: bool }
pub enum DType { F32, U8 }
pub trait Stage: Sync {
    fn name(&self) -> &'static str;
    fn code_version(&self) -> u32;
    fn inputs(&self) -> &'static [(&'static str, &'static str)];   // (stage, layer)
    fn outputs(&self) -> &'static [LayerSpec];
    fn run(&self, ctx: &StageCtx, inputs: &Inputs, params: &Params) -> Vec<Layer>;
}
pub static PIPELINE: &[&dyn Stage] = &[&crust::Crust, &uplift::Uplift, &relief::Relief];
```
Params: one document with a section per stage plus a `world` section (seed-independent globals: `metres_per_block`, `sea_level_m`, size range, grid spacing). A stage's cache key hashes `world` plus its own section only, so editing `relief.noise_amplitude` leaves the crust and uplift keys, and their files, untouched. That is the observable ENG-02 restart behaviour, and a test can assert it.

### Pattern 3: Map file (D-04), little-endian, length-prefixed (proposal)
```
magic        8  b"TETHYSMF"
schema       u32 (=1)
engine_ver   str (u16 len + utf8)       // env!("CARGO_PKG_VERSION") of tethys-engine
stage        str ; stage_code_ver u32
seed         u64 ; k_x i32 ; k_z i32
metres_per_cell f64 ; origin_x i64 ; origin_z i64 (blocks) ; width u32 ; height u32
param_hash   [u8;32] ; cache_key [u8;32]
n_inputs u16 ; repeat { stage str ; layer str ; blake3 [u8;32] }
n_layers u16 ; repeat { name str ; dtype u8 (0=f32,1=u8) ; offset u64 ; len u64 }
payload      layers row-major (z rows top=north, x cols left=west), LE
```
The reader validates the magic, the schema, `len == width*height*size_of(dtype)` with checked arithmetic, and `n_layers <= 64`, all before allocating (Security). Write payloads with `to_le_bytes` per element into a `BufWriter`. That needs no `bytemuck` (deferred) and costs only about 4M iterations per 16 MB layer.

### Pattern 4: Cache key without ambiguity
```rust
let mut h = blake3::Hasher::new();
h.update(b"tethys-cache-v1");
h.update(&SCHEMA_VERSION.to_le_bytes());
put_str(&mut h, stage.name());               // u64 len prefix + bytes
h.update(&stage.code_version().to_le_bytes());
put_bytes(&mut h, &canonical_params);        // serde_json::to_vec(&resolved world+stage section)
h.update(&seed.to_le_bytes()); h.update(&kx.to_le_bytes()); h.update(&kz.to_le_bytes());
for (s, l, file_hash) in inputs_in_declared_order { put_str(&mut h, s); put_str(&mut h, l); h.update(file_hash.as_bytes()); }
let key = h.finalize();
```
Path (proposal): `<out>/<seed>/k<X>_<Z>/<stage>-<first 16 hex of key>.tmap`, plus `continent.json` (schema-versioned placement metadata including the climate band). All path components are integers or hex. No user string ever enters a path.

### Pattern 5: Placement that cannot overlap (D-08/D-09)
`spacing` (world param, for example 20480 blocks) must be at least `size_max` (16384) plus a margin. For cell `(cx, cz)`: `size = lerp(size_min, size_max, u(hash(seed, SALT_SIZE, cx, cz, 0)))`, rounded to a multiple of 8 so dims are integral cells. `slack = (spacing - size) / 2`. `jitter = (2u - 1) * slack * jitter_frac`. `origin = cx*spacing + spacing/2 + jitter - size/2`. Each domain then lies strictly inside its own grid cell by construction, so `floor(block / spacing)` (computed with `i64::div_euclid`) finds the only candidate continent. Unit-test this over about 10,000 hashed cells, including negative ones. It is pure arithmetic and fast.

### Pattern 6: Plate-lite crust + uplift (D-11)
- **Seeds:** a jittered `n x n` grid of seeds inside the domain (proposal: n = 5, so 25 blocks; parameter `crust.blocks_per_side`), so lookups only scan the 3x3 neighbouring seed cells. Motion vector: hashed `(vx, vz)` in [-1,1]^2, normalised with `sqrt`, times a hashed speed. That avoids `sin/cos` entirely.
- **Per cell:** nearest seed `a`, second nearest `b`. The exact distance to the a|b bisector is `d = (|p-b|^2 - |p-a|^2) / (2 |b-a|)`, which uses only mul, add, div and one sqrt.
- **Classification per pair:** `n = (b-a)/|b-a|`, `v = v_b - v_a`, `closing = -dot(v, n)`, `shear = |cross(v, n)|`. Transform if `|closing| < transform_ratio * shear`, else convergent if `closing > 0`, else divergent. This is the standard approach `[ASSUMED]`: it matches vnovak404's boundary-class idea, re-derived here and not copied.
- **Belt profile (no `exp`):** `t = d / w` and `bump = (1 - t^2)^2` for `t < 1`, with `w = w0 * (0.5 + 0.5 * c)` and `U = U_max * c`, where `c = clamp(closing / v_ref, 0, 1)`. Divergent pairs give a shallow negative rift (`-R * c_div * bump`) and transform pairs give 0. Multiply by a land mask, `smoothstep` of the footprint field, so belts fade offshore.
- **Footprint:** the union (max) of a few hashed ellipses or superellipses as an implicit field `f`, multiplied by an edge window that forces `f` to ocean within `edge_margin` of the domain border. Map `f` through a piecewise margin profile: interior land about +50..300 m, coast at 0, shelf to about -150 m, slope, abyss about -3500 m. This makes the ocean ring a construction guarantee, which a test asserts: every cell within `edge_margin` has height below `sea_level_m`.
- **Optional `crust.boundary_warp_amplitude`:** a low-frequency warp of the Voronoi lookup coordinates, so belts are not straight polygon edges. It is a separate parameter, and the criterion-5 test sets it and `relief.noise_amplitude` to 0. `[ASSUMED: helpful for visuals; default could be off for the first slice]`

### Pattern 7: Render core shared by CLI and viewer
`render_layer(layer, spec, opts) -> Rgba` produces exactly W x H pixels, one per cell. `compose_with_legend(rgba, legend_info) -> Rgba` adds a right-hand strip with the colour bar, the min/max/units text and a scale bar in km (`metres_per_cell` from the header). Only the CLI calls it. The viewer serves the bare map PNG, which Leaflet bounds need, and a `/legend.png` produced by the same legend function. The colour map is chosen by `spec.signed`: signed layers use vik centred on 0 (symmetric range `[-m, m]` unless the user sets one), magnitudes use viridis. Categorical `u8` layers (`plate_id`, `boundary_type`) use a fixed or hashed palette, and log scale is refused for them.

### Anti-Patterns to Avoid
- **Copying vnovak404 code** (no licence). Implement splitmix64 from Vigna's public-domain `splitmix64.c` and write everything else fresh.
- **Burning the legend into the viewer's map image:** it breaks the cell-to-pixel mapping.
- **One global param hash in every stage key:** it defeats restart-from-stage.
- **A `HashMap` anywhere in output paths, or `serde_json` `preserve_order`:** the first is banned, and the second would pull in `indexmap` (deferred).
- **The reference's patterns:** tokio "full", image in the lib, POST-JSON API with base64 images, a TS/esbuild frontend (CONTEXT `code_context`).

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Cryptographic/content hashing | own hash for cache keys | `blake3` | Collision resistance; locked |
| exp/ln/pow/sin/cos | Taylor series | `libm` (`expf`, `logf`, `powf`, `sinf`, `cosf`) | Correct rounding behaviour, identical across arches |
| PNG/zlib | own deflate | `png` | CRCs, filters, compression |
| JSON | manual string building | `serde_json` | Escaping, float formatting (ryu), unknown-field errors |
| HTTP parsing | raw TCP | `axum` | Request smuggling, keep-alive, header limits |
| Arg parsing | manual `std::env::args` | `clap` derive | Help, validation |
| Map pan/zoom | canvas JS | Leaflet 1.9.4 `CRS.Simple` | Inertia, zoom snapping, click latlng |
| Colour map values | hand-tuned ramps | viridis (CC0), vik (MIT) tables | Perceptual uniformity is hard to eyeball |
| Glyph bitmaps | drawing 95 glyphs | font8x8_basic (public domain) | Error-prone by hand |

Deliberately hand-rolled by locked decision (D-04, D-12): splitmix64 hash, gradient noise, map container, plate-lite, HTML escaping (about 10 lines, five characters), atomic write (`tmp` + `rename`, because `tempfile` is avoided).

**Key insight:** what gets hand-rolled is exactly what determinism needs total control over. Everything at a boundary (hash, encoding, HTTP, UI) uses a proven crate or vendored asset.

## Common Pitfalls

### Pitfall 1: Non-deterministic float functions slip into the engine
**What goes wrong:** `f32::powf/exp/ln/sin/hypot/powi` give results that differ by platform or Rust version. std docs: "The precision of this function is non-deterministic. This means it varies by platform, Rust version, and can even differ within the same execution from one invocation to the next." `[VERIFIED: doc.rust-lang.org/std/primitive.f32.html]`
**How to avoid:** put `tethys-engine/clippy.toml` with both `f32::` and `f64::` entries for: `powi, powf, exp, exp2, exp_m1, ln, log, log2, log10, ln_1p, cbrt, hypot, sin, cos, tan, sin_cos, asin, acos, atan, atan2, sinh, cosh, tanh, asinh, acosh, atanh, mul_add`, plus `std::time::Instant::now` and `std::time::SystemTime::now`. Add `disallowed-types` `std::collections::HashMap` and `HashSet`, and `[lints.clippy] disallowed_methods = "deny"` and `disallowed_types = "deny"` in the engine `Cargo.toml`. Probe output: `error: use of a disallowed method 'f32::exp'`; the CLI crate was not flagged; `#[allow(clippy::disallowed_methods)]` on one fn suppressed `Instant::now`. `[VERIFIED: local clippy probe, clippy 0.1.98]` Do not put a `clippy.toml` at the repo root, because clippy walks up from each crate directory.
**Note:** `sqrt`, `floor`, `abs`, `min/max`, `round` and `trunc` are exact ("guaranteed to be the rounded infinite-precision result" / "always returns the precise result"). `mul_add` is in fact correctly rounded per std docs; the ban is a conservative choice that D-03 locks.
**Warning signs:** clippy errors in CI. Hashes differ between machines in Phase 2.

### Pitfall 2: NaN sneaks into outputs or JSON
**What goes wrong:** NaN bit patterns are non-deterministic (RFC 3514: "NaN generation is non-deterministic"), and `serde_json` serialises `f32::NAN` as `null` without complaint (probe printed `Ok("null")`). `[VERIFIED: RFC 3514 + local probe]`
**How to avoid:** the writer rejects non-finite values and values outside `LayerSpec.valid` (an error that names the stage, layer and cell). Param validation rejects non-finite numbers. Sidecar ranges are computed only over finite data.

### Pitfall 3: Timings or run logs break the byte-compare
**What goes wrong:** D-05 says timings are recorded, but D-07 compares "every file". A `timings.json` inside the continent tree differs on every run.
**How to avoid:** print timings to stderr and/or write `--timings <path>`, never inside `<out>/<seed>/k*/`. The determinism check writes only to fresh temporary directories it creates itself (for example under `<out>/.determinism/<order-n>/`) and compares relative path sets as well as hashes.

### Pitfall 4: Debug-build tests too slow at real sizes
**What goes wrong:** 9 continents x (3 orders + rerun) = 36 generations of 1-4M cells each. Debug builds are often 10-50x slower. `[ASSUMED]`
**How to avoid:** the integration test overrides the `world` size range (for example 512-1024 blocks) through the same params path. The phase gate runs `tethys check-determinism` in `--release` at default sizes. Optionally set `[profile.test] opt-level = 2`. Float results do not depend on the optimisation level, because Rust allows no fast-math or contraction (RFC 3514), so debug and release outputs must match. That is a useful cross-check.

### Pitfall 5: u64 seed loses precision in JavaScript
**What goes wrong:** `serde_json::json!({"seed": u64::MAX})` emits `18446744073709551615` (probe). JS `JSON.parse` rounds anything above 2^53. `[VERIFIED: local probe]`
**How to avoid:** serialise `seed` as a decimal string in every JSON (sidecar, page state, `continent.json`). Accept a string or integer on input. Hashes are written as hex strings.

### Pitfall 6: Negative coordinates floor wrongly
**What goes wrong:** `block / spacing` truncates toward zero for negatives, so block -1 lands in cell 0. The hash input `cx as u64` sign-extends inconsistently if mixed with `as u32`.
**How to avoid:** use `i64::div_euclid`, and hash with `(cx as u32 as u64) | ((cz as u32 as u64) << 32)`. Include negative k in the 3x3 test grid (for example k in {-1, 0, 1}^2).

### Pitfall 7: Stale cache after an algorithm change
**What goes wrong:** the cache key holds the stage code version, not a code hash, so editing a stage without bumping `code_version()` serves old files.
**How to avoid:** a rule in the plan ("bump `code_version` when output bytes change"), a `--no-cache` flag on `generate`, and determinism and criterion tests that always use fresh directories.

### Pitfall 8: Concurrent viewer requests write the same file
**What goes wrong:** two requests for an uncached stage both generate and write it, which can leave a torn file.
**How to avoid:** one `std::sync::Mutex` around pipeline generation inside `spawn_blocking`, plus write to `<file>.tmp-<pid>-<counter>` followed by `std::fs::rename`. The engine is single-threaded anyway.

### Pitfall 9: Block units leak into simulation (ENG-03)
**What goes wrong:** using block heights (1024, 320) or a metres-to-blocks factor inside stages.
**How to avoid:** horizontal blocks appear only in placement (`origin`, `size`, `blocks_per_cell = 8`). Every height layer is `units: "m"` relative to `sea_level_m`. Code review checks that no stage mentions build height.

### Pitfall 10: Leaflet coordinate order and Y direction
**What goes wrong:** `CRS.Simple` uses `[y, x]` ("Coordinates in `CRS.Simple` take the form of `[y, x]`"), and one map unit equals one pixel at zoom 0, so a 2048-cell image needs `minZoom < 0` ("we can set `minZoom` to values lower than zero"). `[VERIFIED: Leaflet crs-simple tutorial source]`
**How to avoid:** bounds `[[-H, 0], [0, W]]` (north at the top, so row z maps to lat = -z), `minZoom: -4`, `maxZoom: 4`, `zoomSnap: 0.25`, `maxBounds` padded. Click handler: `x = Math.floor(e.latlng.lng)`, `z = Math.floor(-e.latlng.lat)`, then ignore clicks outside `[0,W) x [0,H)`. Add `className: 'pixelated'` to the `imageOverlay` (the option exists in 1.9.4: "A custom class name to assign to the image") with CSS `.pixelated { image-rendering: pixelated; }`. Swap layers with `overlay.setUrl(url)` to keep pan and zoom. `[VERIFIED: leaflet-src.js 1.9.4]`

### Pitfall 11: Content negotiation and htmx
**What goes wrong:** htmx 2.0.11's `getHeaders` sets `HX-Request`, `HX-Trigger`, `HX-Trigger-Name`, `HX-Target` and `HX-Current-URL`, but no `Accept` header (XHR then sends `*/*`). `[VERIFIED: htmx.js 2.0.11 source]` A rule that serves JSON whenever `text/html` is absent would send JSON to htmx.
**How to avoid:** serve JSON only when `Accept` contains `application/json`. Otherwise serve HTML: a fragment if `HX-Request: true`, else the full page. Send `Vary: Accept, HX-Request`.

### Pitfall 12: Huge PNG or param-driven memory blow-up
**What goes wrong:** a URL like `p.world.size_max=10000000` allocates gigabytes.
**How to avoid:** every param has a validated range (for example size 256..=16384 blocks, `crust.blocks_per_side` 2..=12, amplitudes bounded). Out-of-range values give a 400 with the field name.

## Code Examples

### splitmix64 counter hash (re-implemented from Vigna's public-domain reference)
```rust
// Source: https://prng.di.unimi.it/splitmix64.c (public domain): constants 0x9e3779b97f4a7c15,
// 0xbf58476d1ce4e5b9, 0x94d049bb133111eb; shifts 30, 27, 31.
#[inline] pub fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}
#[inline] pub fn hash(seed: u64, salt: u64, cx: i32, cz: i32, i: u64) -> u64 {
    let c = (cx as u32 as u64) | ((cz as u32 as u64) << 32);
    splitmix64(splitmix64(splitmix64(seed ^ splitmix64(salt)) ^ c) ^ i)
}
#[inline] pub fn unit_f32(h: u64) -> f32 { (h >> 40) as f32 * (1.0 / 16_777_216.0) } // exact, [0,1)
```

### Gradient noise with polynomial fade only
```rust
// Quintic fade 6t^5 - 15t^4 + 10t^3: mul/add only. Gradients from the hash, normalised offline
// (e.g. 8 fixed unit vectors as const tables; no sin/cos).
fn fade(t: f32) -> f32 { t * t * t * (t * (t * 6.0 - 15.0) + 10.0) }
// fbm: sum octaves sequentially in a fixed order (deterministic reduction).
```

### Content negotiation + Host check (axum 0.8, verified feature set)
```rust
fn wants_json(h: &HeaderMap) -> bool {
    h.get(header::ACCEPT).and_then(|v| v.to_str().ok()).is_some_and(|a| a.contains("application/json"))
}
fn is_htmx(h: &HeaderMap) -> bool { h.get("hx-request").is_some_and(|v| v == "true") }
fn host_ok(h: &HeaderMap, port: u16) -> bool {
    matches!(h.get(header::HOST).and_then(|v| v.to_str().ok()),
             Some(x) if x == format!("127.0.0.1:{port}") || x == format!("localhost:{port}"))
}
// #[tokio::main(flavor = "current_thread")] + tokio::task::spawn_blocking(move || generate(...))
// Query extraction for arbitrary p.<stage>.<field>=<json scalar>: Query<Vec<(String, String)>>
```

### Viewer param overrides from the query string (proposal)
`p.relief.noise_amplitude=0` becomes `{"relief":{"noise_amplitude":0}}`. Parse each value with `serde_json::from_str::<Value>` and fall back to a JSON string, then deserialise through the same `#[serde(deny_unknown_fields, default)]` structs the CLI uses. Probe: a typo produced ``unknown field `alpah`, expected `zeta` or `alpha` ``. `[VERIFIED: local probe]`

### Lambert hillshade, sun NW at 45 degrees (sqrt only)
```rust
// x east, z south (row). Sun from NW, altitude 45 deg: L = normalize(-1, -1 (toward north = -z), sqrt(2))
// => L = (-0.5, -0.5, 0.70710678) in (x, z, up) with z pointing south.
let dzdx = (h[x+1] - h[x-1]) * ve / (2.0 * mpc);
let dzdz = (h[z+1] - h[z-1]) * ve / (2.0 * mpc);
let (nx, nz, ny) = (-dzdx, -dzdz, 1.0);
let s = ((nx * -0.5 + nz * -0.5 + ny * 0.707_106_78) / (nx*nx + nz*nz + 1.0).sqrt()).max(0.0);
let shade = ambient + (1.0 - ambient) * s;   // multiply into RGB
```
Sign convention check: a slope facing NW (height rising toward SE: dzdx > 0, dzdz > 0) gives nx, nz < 0, so the dot product with L is positive and the slope is lit. Correct. Hillshade source: the relief stage's `height`, generated on demand even when viewing an earlier stage (proposal). Edges use clamped neighbours.

### png 0.18 encode
```rust
let mut enc = png::Encoder::new(&mut buf, w, h);
enc.set_color(png::ColorType::Rgba); enc.set_depth(png::BitDepth::Eight);
enc.set_compression(png::Compression::Fast);
enc.write_header()?.write_image_data(&rgba)?;   // verified in probe
```

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| axum `/:param` routes | `/{param}`; `:` paths panic unless `without_v07_checks` | axum 0.8 | Use braces if any path captures (query strings preferred anyway) |
| Leaflet 1.x UMD | Leaflet 2.0 ESM (still beta.4, 2026-11-12) | ongoing | Stay on 1.9.4 (locked); 2.x would need ESM/import maps |
| htmx 1.x / 2.x XHR | htmx 4.0.2 published as `next` | 2026 | Stay on 2.0.11 `latest`; do not pick up `next` |
| png `Compression::Default/Best` | `NoCompression/Fastest/Fast/Balanced/High` | png 0.18 | Use `Fast` |

**Deprecated/outdated:** the research docs list `image` for PNG dumps and `toml`/`ron` for params. Both are superseded by D-13, D-15 and D-06.

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | Debug builds run 10-50x slower, so integration tests need small domain overrides | Pitfall 4 | Low: worst case slow CI; adjust profile |
| A2 | Hashing about 100 MB per continent with blake3 `pure` costs well under 1 s | Alternatives | Low: `pure` can be dropped later without changing hashes |
| A3 | Closing-rate/shear boundary classification and the `(1-t^2)^2` belt kernel give plausible belts | Pattern 6 | Medium: visuals may need tuning (DEC-A14 allows) |
| A4 | Default magnitudes: interior land +50..300 m, shelf break about -150 m (textbook break about 120-140 m), abyss about -3500 m (real abyssal plains are 4500-6000 m, but D-10 locks -3000..-4000), belt half-width about 6-12 km (40-75 cells at 20 m/block), peak uplift 2000-3500 m | Pattern 6 | Low: parameters, user-tunable |
| A5 | font8x8 "public domain" claim holds (derived from IBM VGA fonts the author describes as public domain) | Standard Stack | Low/Medium: swap to hand-drawn glyphs if the user objects |
| A6 | An optional boundary warp improves visuals without breaking ENG-07 when its amplitude is a separate parameter | Pattern 6 | Low |
| A7 | Hillshade always sourced from relief `height`, even when viewing earlier stages | Code Examples | Low: UX choice |
| A8 | Per continent generation at default size takes about 0.5-3 s release single-threaded | Pitfall 4 | Low: measurement is PERF-01 in Phase 3 |
| A9 | Leaflet's CSSOM inline styles and htmx with `allowEval:false`, `includeIndicatorStyles:false` work under a strict CSP | Security | Low: relax CSP if something breaks |

## Open Questions (RESOLVED)

All four questions are resolved: Q1-Q3 by user decisions recorded in CONTEXT.md (2026-11-18), Q4 by the planner adopting the recommendation.

1. **Install rustup toolchain 1.98.1 now, or record "pin enforced in CI only"?** (RESOLVED: D-16)
   - What we know: Homebrew rustc is 1.98.1 today; rustup's only toolchain is 1.89.0; the install needs network and about 300 MB `[ASSUMED size]`.
   - Recommendation: install it in Wave 0 and use `~/.cargo/bin/cargo` in plan commands. This is the user's call because it changes their machine.
   - Resolution: D-16. The user chose to install 1.98.1 via rustup and run every plan command through `~/.cargo/bin/cargo`; plan 01-01 Task 1 does the install and repairs the broken proxy link.
2. **Size override floor for tests:** whether `world.size_min` may go below about 4096 via override (for tests and previews) while defaults stay at 4k-16k. Recommendation: allow 256..=16384 via validated override; defaults 4096..16384. (RESOLVED: D-17)
   - Resolution: D-17. Defaults and every acceptance check, including the ENG-05 grid, keep the 4096-block minimum. A clearly labelled experimental/test-only override (`world.experimental_small_sizes`, floor 256) may exist, but no success criterion or acceptance test depends on it; full-size tests may run in release mode.
3. **`param_hash` in the sidecar:** the hash of the resolved full param document, or the stage cache key? Recommendation: emit both (`param_hash` = blake3 of the full resolved params JSON, `cache_key` = the stage key). (RESOLVED: D-18)
   - Resolution: D-18. The render sidecar carries both `param_hash` and `cache_key` (plan 01-05).
4. **Seed-string format on the CLI:** decimal u64 only, or also arbitrary strings hashed to u64? Recommendation: decimal u64 only in Phase 1. (RESOLVED: decimal u64)
   - Resolution: decimal u64 only in Phase 1. Seeds are parsed as strict decimal `u64` on the CLI (plan 01-01) and in viewer URLs (plan 01-06), and written as decimal strings in JSON (Pitfall 5). Exact seed format was left open in CONTEXT.md, so the planner adopted the recommendation.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| rustc/cargo (Homebrew) | build | yes | 1.98.1 (`/opt/homebrew/bin`, first on PATH) | — |
| clippy | ENG-04 enforcement | yes | 0.1.98 (Homebrew) | — |
| rustup | honour `rust-toolchain.toml` | yes, but no 1.98.1 toolchain (stable = 1.89.0) | 1.29.1 | Install 1.98.1, or rely on Homebrew 1.98.1 + version guard |
| Network to crates.io / unpkg | fetch crates and vendor assets once | yes (probes succeeded) | — | — |
| Rosetta (x86_64 run on this arm64 Mac) | optional early cross-arch hash check | no (`arch -x86_64 /bin/ls` failed) | — | Cross-arch check stays in Phase 2 CI (ENG-08) |
| A browser | manual viewer UAT | assumed | — | JSON twins are checked with curl |
| `sha256sum` | recording vendored asset hashes | yes (`/sbin/sha256sum`) | — | `shasum -a 256` |

**Missing dependencies with no fallback:** none.
**Missing with fallback:** rustup 1.98.1 toolchain; Rosetta.

## Test Strategy (proportional; Nyquist validation is disabled in config)

- **Unit (engine):** splitmix known values; `unit_f32` range; placement never crosses the grid cell and `div_euclid` gives the right cell for negatives (sweep about 10k cells); map-file round trip plus rejection of NaN, out-of-range values and bad lengths; cache key changes when any input changes and does not change when an unrelated stage's params change.
- **Integration (engine):** an edge ring of every continent below sea level; size within the configured range; criterion 5: with `relief.noise_amplitude = 0` (and warp 0), `height - base == uplift` exactly and max height on convergent belts is above 1000 m; changing `uplift.*` or `crust.*` params changes the set of cells with `uplift > 500 m`; ENG-02: a relief-only param change leaves crust and uplift files byte-identical (same path, same hash) and rewrites only relief.
- **Integration (CLI):** `tests/determinism.rs` runs the 3x3 grid (k in {-1,0,1}^2) with a small size override, 3 shuffled orders plus a fresh-process run of `env!("CARGO_BIN_EXE_tethys")`, then compares trees. The render smoke test checks that the PNG decodes to the expected dimensions and the sidecar has every VWR-01 key plus `schema_version`. Viewer tests bind `127.0.0.1:0`, use a std `TcpStream` client (the probe pattern; it needs no tokio `io-util`), and check JSON for `Accept: application/json`, a fragment for `HX-Request`, 400 on a bad param and 421/400 on a foreign Host.
- **Phase gate:** `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo run --release -p tethys-cli -- check-determinism --seed <S>` at default sizes, then manual viewer UAT (criteria 4 and 5).

## Security Domain

Security enforcement is enabled (ASVS L1, block on high).

### Applicable ASVS Categories

| ASVS Category | Applies | Standard Control |
|---------------|---------|-----------------|
| V1 Architecture | yes | Loopback-only server; engine has no network deps |
| V2 Authentication | no | Single-user local tool, loopback bind |
| V3 Session Management | no | Stateless GETs, no cookies |
| V4 Access Control | partial | Host-header allow-list against DNS rebinding; no bind-address flag in Phase 1 |
| V5 Input Validation | yes | serde `deny_unknown_fields` + per-field ranges; stage/layer names checked against `PIPELINE`; strict integer parse for seed, k, x, z; HTML escaping of every interpolated string |
| V6 Cryptography | no (blake3 used as content hash only) | `blake3` crate |
| V12 Files/Resources | yes | Paths built only from integers and hex; map-file reader validates sizes before allocating; atomic writes; `--out` is a local user path (create_dir_all, fixed filenames) |
| V13 API | yes | GET-only, read-only semantics apart from cache fill; JSON twins |
| V14 Configuration | yes | Headers: `Content-Security-Policy: default-src 'self'; img-src 'self' data:; style-src 'self'`, `X-Content-Type-Options: nosniff`, correct `Content-Type` per embedded asset; htmx `<meta name="htmx-config" content='{"allowEval":false,"allowScriptTags":false,"includeIndicatorStyles":false}'>` (config keys verified in htmx 2.0.11 source; `selfRequestsOnly` already defaults to `true`) |

### Known Threat Patterns for this stack

| Pattern | STRIDE | Standard Mitigation |
|---------|--------|---------------------|
| DNS rebinding from a malicious web page to 127.0.0.1 | Spoofing / Info disclosure | Reject requests whose `Host` is not `127.0.0.1:<port>` or `localhost:<port>` |
| CPU/memory DoS via params (huge size, many octaves) | DoS | Range validation; generation serialised by one mutex; bounded dims (16384 blocks / 8 = 2048 cells max side) |
| Path traversal via stage/layer/k strings | Tampering | Never interpolate request strings into paths; look up names in `PIPELINE` |
| Reflected XSS via echoed params in HTML | Tampering | Escape `& < > " '`; no inline scripts (CSP); values come from parsed numbers and known names |
| Malformed or hostile cache file causing huge allocation or panic | DoS | Header validation with checked math; `n_layers` cap; error, not panic |
| Torn writes from concurrent requests | Tampering (integrity) | tmp + rename; mutex |
| Supply chain (vendored JS) | Tampering | Exact versions, sha256 recorded in `THIRD_PARTY.md`, served from the binary |

## Sources

### Primary (HIGH confidence)
- crates.io API (versions, licences, features) for tokio, axum, serde, serde_json, blake3, libm, png, clap
- docs.rs: blake3 1.8.7 `Cargo.toml.orig` and `build.rs`; libm 0.2.16 `src/math/arch/mod.rs`; png 0.18.1 `Encoder`, `Compression`; axum 0.8.9 `Router`
- https://rust-lang.github.io/rfcs/3514-float-semantics.html; https://doc.rust-lang.org/std/primitive.f32.html; https://doc.rust-lang.org/cargo/reference/environment-variables.html
- npm registry (leaflet, htmx.org dist-tags and licences); unpkg leaflet@1.9.4 `leaflet-src.js`/`leaflet.css`; htmx.org@2.0.11 `dist/htmx.js`; Leaflet CRS.Simple tutorial source (unpkg leaflet@1.0.0 docs)
- https://prng.di.unimi.it/splitmix64.c (public domain)
- Local probes (scratchpad): clippy disallowed-methods/types scoping and deny; dependency compile/run; serde_json behaviour
- gsd-tools package-legitimacy seam (all OK); Gortex search (0 symbols)

### Secondary (MEDIUM confidence)
- BIDS/colormap LICENSE (CC0); cmcrameri LICENSE and vik.txt; https://zenodo.org/records/1243862 (MIT); dhepper/font8x8 README/header
- Continental margin figures: https://courses.ems.psu.edu/earth107/book/export/html/557, https://pressbooks.ccconline.org/introduction-to-oceanography/chapter/1-2-continental-margins/, https://rwu.pressbooks.pub/webboceanography/?p=28
- Leaflet examples index https://leafletjs.com/examples

### Tertiary (LOW confidence)
- Plate-boundary classification and belt kernel choices (training knowledge, re-derived, tagged `[ASSUMED]`)

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH (registry and compile verified)
- Architecture: HIGH for structure and determinism enforcement; MEDIUM for plate-lite specifics
- Pitfalls: HIGH (most reproduced by local probes or primary docs)

**Research date:** 2026-11-18
**Valid until:** 2026-12-18 (stable stack; recheck htmx/Leaflet tags if planning slips)
