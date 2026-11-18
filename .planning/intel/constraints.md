# Constraints (synthesized intel)

Provenance note: no SPECs exist in this ingest set. Entries below are technical constraints and verified facts stated in the sources (licences, platform limits, determinism rules, scale figures). Evidence tags from the research docs are preserved: (S) read in source, (D) from docs/metadata, (M) measured, (E) estimate. Verified facts (S, D) win over speculation elsewhere per the ingest precedence; (E) items are carried as estimates, not facts.

---

## Target platform: NeoForge 1.21.1, Java 21, FFM not final
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Engine"); docs/vision/2026-11-17-tethys-vision-v0.1.md (header)
- type: protocol
- content: Target is the F&F Terra pack (1.21.1 / NeoForge / Java 21). FFM is not final on that stack, so native calls use JNI. FFM only becomes an option on 26.1+ (Java 25).

## JNI boundary: panics must not cross
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Engine"); docs/research/2026-11-17-resources-crates-and-datasets.md (A1, A7)
- type: protocol
- content: A Rust panic crashes the JVM. Use `std::panic::catch_unwind` at the boundary; typed errors (`thiserror`) map to Java exceptions. JNI via the `jni` crate (0.22.4 (D)): a `long` handle plus primitive arrays. Per DEC-06 the fill is one batched JNI call per chunk returning per-column data.

## Native packaging (decided, DEC-03)
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Engine", Decided)
- type: protocol
- content: 6 targets ({mac, linux, windows} x {x86_64, aarch64}); Docker cross-builds on a pinned toolchain; one compressed archive in the jar; extracted and loaded at startup. Sable prior art: Docker plus `cargo zigbuild` / `cargo xwin`, LZ4 zip, extract to `.minecraft/.sable/natives/`, `System.load`. Rust is needed only on the generating side (dedicated server or singleplayer), not for joining clients.

## Vanilla world height and dimension limits
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Height")
- type: nfr
- content: Vanilla runs y -64..320. Portolan uses -64..2031. Dimension type allows up to 4064 total. POC target build top is about y 1024 (DEC-04). Taller worlds cost more chunk sections (memory, lighting, saving), Distant Horizons load, and break mods that assume 320.

## Resolution and scale figures
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Engine", "Land-water features", "Biomes"); docs/brainstorm/2026-11-17-origin.md
- type: nfr
- content: Maps at about 8 blocks per cell. 8k continent = about 1M cells; 16k = about 4M cells. Continent size range roughly 4k-16k (DEC-01); POC continent about 8k. Vanilla biome resolution is 4 blocks, so streams narrower than that stay in the surrounding biome. At 8 blocks per cell, narrow fjords, estuary channels and islets are only a few cells wide ("the maps can be right while the blocks are wrong"); the research notes a chunk-time refinement along recorded river and coast vectors as a design item (FINDINGS G11). Viewer raster example 2048x2048. Origin: shelf islands share parent continent's seabed and drainage; a 1k-squared island is cheap to simulate on demand.

## Performance targets and data points
- source: docs/brainstorm/2026-11-17-origin.md ("Proposed proof of concept"); docs/research/2026-11-17-rust-world-engine-search.md (must-have 5); docs/research/2026-11-17-rust-world-engine-findings.md (Veloren, "Speed budget")
- type: nfr
- content: Origin proposal (not agreed): standalone time at 4k, 8k, 16k with target under about 30 s for 8k on one core. Research brief must-have 5: about 1M cells under about 30 s on a desktop; about 4M cells feasible. Measured/documented data point (D): Veloren worldgen takes about 10-30 minutes for a 1024-squared map (1,048,576 cells (S), 100 erosion iterations (D)), which is 20-60x over the 30 s budget. Estimate (E): Rust at 1M cells about 0.05-0.3 s per implicit stream-power step on one core, so 100-200 steps fits 30 s only with parallelism or fewer full-resolution steps. No (M) measurements exist yet.

## Determinism: byte-identical output across targets
- source: docs/research/2026-11-17-rust-world-engine-findings.md (G9); docs/research/2026-11-17-resources-crates-and-datasets.md (A1, A2, A4, A7)
- type: nfr
- content: Same `(seed, k)` must give byte-identical files in any visit order and across the 6 targets (counted check). Rules: no fast-math; pure-Rust `libm` (0.2.16 (D)) for pow/exp/ln, because platform libm can differ by an ulp (E); fixed-order reductions with no rayon float `sum` in arbitrary order; ordered maps only (`indexmap` 2.14.2; never iterate a `HashMap` into output); pin the RNG algorithm (`rand_xoshiro` 0.8.1 with SplitMix64 or `rand_chacha` 0.10.0; never `StdRng`; pin `rand_distr` since sampling algorithms can change); avoid FMA / `mul_add` in SIMD; break height-sort ties by cell index; CI hashes every stage file on all targets (`blake3`). Verified findings (S): oxscape calls platform `powf` (cross-machine risk) and uses seeded ChaCha20 in examples; fastlem hard-codes seeds to 0 via `rand::StdRng` (not stable across `rand` versions).

## Licence rule for anything shipped in natives
- source: docs/research/2026-11-17-resources-crates-and-datasets.md (Part A header)
- type: nfr
- content: MIT, Apache-2.0, BSD, ISC, Zlib and CC0 are fine. MPL-2.0 is fine if files are kept unmodified or modified ones are published (file-level copyleft). Avoid LGPL/GPL. `priority-queue` is LGPL-3.0+ OR MPL-2.0: take it under MPL-2.0 if needed. Dataset-ingest crates (`gdal`, `tiff`, etc.) are dev tools only, never shipped.

## Verified licences and status of candidate engines (S unless noted)
- source: docs/research/2026-11-17-rust-world-engine-findings.md (section 1)
- type: nfr
- content: oxscape (Rust) MIT OR Apache-2.0, last activity 2026-11-13, implicit stream-incision, ~15k lines, `unsafe_code = "forbid"`, but erosion path has no lake recording (epsilon fill removes depressions), edge-cell base level only, no coast mask in erosion, crates 0.x published 2025-12-31 (D), likely single maintainer (adoption risk). fastlem MPL-2.0, 2025-01-15, single-threaded, lakes removed not recorded. Veloren world sim GPL-3.0, 2026-11-10 (reference only). fastscapelib GPL-3.0, 2025-06-25 (reference only; closest design). Landlab MIT, 2026-11-17 (`LakeMapperBarnes` MIT but `PriorityFloodFlowRouter` loads GPL `richdem` at runtime; port LakeMapperBarnes instead). StreamPowerErosion (Schott 2023) MIT but GPU-only (OpenGL compute shader, no CPU path). Badlands: GPL-3 LICENSE file (S) while PyPI says LGPL-3 (D); goSPL GPL-3 (D). WhiteboxTools MIT; oxigeo Apache-2.0; hydro-analysis MIT. RichDEM GPL-3; Barnes2013-Depressions has no licence file. WorldEngine MIT with plates via platec (LGPL). vnovak404/worldgen: README says MIT, no LICENSE file (cannot be treated as licensed). Excluded on sight (D, not read in source): `proof-engine`, `symbios-ground`, `terr`. No candidate is both permissive and meets bounded-domain + implicit erosion + recorded lakes together.

## Reference gaps: algorithm and paper mapping
- source: docs/research/2026-11-17-rust-world-engine-findings.md (section 3, gaps G1-G11)
- type: nfr
- content: G1 lake-aware implicit erosion with recorded lakes (Cordonnier, Bovy & Braun 2019; Barnes, Lehman & Mulla 2014; Braun & Willett 2013). G2 arbitrary coast as base level plus sea-level change (mark cells below sea level as base level each step; erode at low stand then raise and re-label). G3 sediment and deposition (Yuan et al. 2019; Shobe et al. 2017 SPACE). G4 glacial carving (Hergarten 2021; Cordonnier et al. 2023 heavy). G5 strata (Cordonnier et al. 2018; Landlab Lithology). G6 climate (Smith & Barstad 2004 orographic precipitation via FFT; lapse rate plus latitude). G7 uplift/plates (no permissive plate simulator; start from vnovak404 boundary classification). G8 speed (steady-state, coarse-to-fine, parallel levels). G9 determinism. G10 leak checker re-run after every height-changing stage, per-stage outputs. G11 sub-cell features via chunk-time refinement (Génevaux et al. 2013).

## Reference implementation vnovak404/worldgen: verified limitations
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Reference: vnovak404/worldgen"); docs/research/2026-11-17-rust-world-engine-findings.md
- type: nfr
- content: About 3k lines, 13 commits, last commit 2026-02, cloned to `~/repos/mine/rustApps/worldgen-reference/`, not adopted. Assessment read from source and sample images, not run locally: no erosion; priority flood fills every depression (no lakes); D8 gives straight 45-degree rivers; valleys carved and blurred after drainage computed without recheck (can reopen pits and leaks, the FTF failure mode); wrapping planet, not bounded. Worth borrowing: viewer pattern, `Grid<T>`, splitmix hashing, per-stage timings, rayon.

## Dataset licences (calibration data)
- source: docs/research/2026-11-17-resources-crates-and-datasets.md (Part B)
- type: nfr
- content: HydroSHEDS v2 CC-BY 4.0; classic v1 free for non-commercial and commercial use with attribution, but one library mirror lists v1 as CC BY-NC 3.0, so check each product page. Copernicus DEM free with attribution (GLO-30 Public withholds some countries; surface model including buildings and vegetation). USGS 3DEP public domain. Natural Earth public domain. GEBCO public domain (attribution asked). GLiM licence not confirmed. Koppen-Geiger open, confirm on gloh2o.org. One Earth Bioregions CC BY-NC 4.0 (internal reference only). RESOLVE Ecoregions 2017 CC-BY 4.0 (commercially safe alternative). NRCS GDS and NPS pages US government. Derived stats in repo, raw downloads in git-ignored cache.

## Mod ecosystem constraints (F&F Terra pack, 409 jars)
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Compatibility test set")
- type: api-contract
- content: Custom Tethys biome source bypasses TerraBlender as a source, though DEC-06 asserts TerraBlender works via `MultiNoiseBiomeSource` (needs spike). Jigsaw structures ask the generator for height before placing. Structure terrain adaptation (beardifier) can dig through or dam a river. Worldgen-relevant mods: TerraBlender, Regions Unexplored, Geophilic, biomereplacer; YUNG's suite, CTOV, Create Structures Arise, Sparse Structures, Lithostitched, MineColonies/Structurize; Distant Horizons, Xaero's World Map, BlueMap, Chunky; Create Aeronautics on Sable, Create Submarine, cc_deepseas; Ecliptic Seasons, FallingTree, Still Life West. LOD mods call the generator for far chunks. FTF custom is currently in the pack; Tethys would replace it in the overworld.

## Map file format and stage contract (day-one)
- source: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md ("Engine", "Not building just for the POC", "Built for AI co-working")
- type: schema
- content: Versioned map-file format; every stage has named inputs and outputs and each output is saved; map files, JSON sidecars and reports carry a schema version; sidecar fields: layer, units, range, colour map, stage, seed, k, parameter hash, engine version; `layers.json` catalogue (name, units, meaning, valid range). Per-stage params in toml/ron, hash params plus inputs with blake3 to name cached stage outputs (E). Candidate encodings: `bytemuck` + `serde`/`postcard`, `lz4_flex`, `memmap2`, optionally `zarrs` (E). Exact format is not specified in any source.
