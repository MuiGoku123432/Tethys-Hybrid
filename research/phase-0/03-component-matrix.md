# Component preservation and replacement matrix

Synthesis of the three code audits in `01-existing-architecture/`. Branch `feat/kinematic-engine` at `49c22d4`.
Every verdict below is a **[PROPOSAL]**; the evidence column points at the audit section that holds the
`file:line` citations. Nothing here has been acted on.

Verdict meanings:

- **RETAIN**: keep as is; new work builds on it.
- **REFACTOR**: keep the algorithm or contract, change its shape (interfaces, state, keys).
- **REPLACE**: the role stays, the implementation does not serve the target; keep the old one only as the legacy profile.
- **REMOVE**: no role in the target path. "Remove" always means "after its byte pins are consciously retired", never silently.

## 1. What the matrix rests on

Three audit findings set the frame, and all three contradict DESIGN.md §2:

1. The shipped product is **one finite multi-continent world per seed** on a torus, not an endless ocean of
   independent continents. The per-continent pipeline is a test harness.
2. The engine holds **F1-grade components that are each tested and none coupled in time**: implicit
   stream-power erosion with priority-flood routing, spectral flexure, a power-law thin viscous sheet,
   a layered mantle solve, plumes with hotspot chains, conservative advection.
3. **Shipped terrain is uneroded**, and blocks are a bilinear blend of 400 m cells. No rivers, lakes,
   sediment, climate or biomes exist in generation output.

So the migration is mostly a **coupling and contract** job, not an algorithm-invention job.

## 2. Simulation components

Evidence: `01-existing-architecture/engine-stages.md` §2 (module table) and per-module sections.

| Component | Today | Verdict | Why | Confidence |
|---|---|---|---|---|
| `tectonics/plates.rs` | Rigid plates carrying body-frame crust rasters, never resampled | REFACTOR | Strongest asset: Lagrangian state carrier the coupled backend needs. Needs a surface field and a decision on where the surface lives (plate raster or fixed grid). | High |
| `tectonics/history.rs` world driver | Kinematic time loop; step is "fastest plate moves 2 cells", velocities renormalised | REFACTOR | Becomes the coordinator's tectonic clock. Rates are nominal today, so a physical clock is needed before erosion can share it. Moves every world's bytes. | Medium-high |
| `tectonics/history.rs` per-tile `run` | Harness only | REMOVE | No role once the per-tile pins are retired. | Medium |
| `tectonics/rules.rs` EDT, episodes, fronts, regime | Boundary classification per step | RETAIN | Correct role; forcing source for F1. | High |
| `tectonics/rules.rs` collision, arc, wedge stamps | Thickness stamped per step | REFACTOR | Turn stamps into rate sources so uplift emerges over time. | Medium |
| `tectonics/rules.rs` `relax`, `cover` | Exponential decay standing in for erosion; scalar sediment proxy | REPLACE | Real erosion and sediment make both redundant. | High |
| `tectonics/contact.rs`, `weld.rs` | Proportional contact, terrane welding (non-default) | REFACTOR / RETAIN | Useful behaviour behind a switch; needs tests and a default decision. | Medium |
| `tectonics/late.rs` | One-off late motion re-roll | REPLACE | A scripted patch for crowding; a clocked history should not need it. | Medium-high |
| `tectonics/slabs.rs`, `mantle.rs`, `subduction.rs`, `physical.rs` | Slab ledger, layered Stokes mantle, subduction closures (default on) | RETAIN (slabs REFACTOR) | Already supplies plume siting and slab forcing. DESIGN lists this as future work. | High |
| `tectonics/features.rs` | Lagrangian feature records (hotspot chains etc.) | RETAIN / REFACTOR | Basis for the DESIGN §4 "geology history" family. | Medium |
| `tectonics/world_layout.rs`, `history_params.rs` | Initial layout; many mode switches | REFACTOR | Collapse switches; layout must become addressable per macroregion. | High |
| `sheet/*` solver, multigrid, transport | Thin viscous sheet, conservative transport (non-default) | REFACTOR | Ready-made F1 deformation operator. The force-balanced *plate* use of it failed (DEC-P25-04); the belt-body use passed. | High |
| `sheet/setups.rs`, `measure.rs` | Test setups and measures | RETAIN | Harness, outside the core. | Medium |
| `crust.rs` | Static isostasy plus about ten cosmetic stamps | REFACTOR | Keep isostasy and elastic thickness; stamps go when history carries the surface. | High |
| `crust/flexure.rs` | Spectral flexure, one static solve | RETAIN | Needs calling per load increment, not rewriting. | High |
| `uplift.rs` | Present-day rate by zone code | REFACTOR | Becomes a time-resolved forcing field. | Medium |
| `uplift/structure.rs` | Static structural pattern | RETAIN | As rock-grain generator for erodibility only. | Medium |
| `relief.rs` | Age smoothing, fold ridges, fbm noise | REPLACE | This is the noise-dominated relief the vision rejects; eroded surface replaces it. | High |
| `broad.rs` | Whole-world 800 m read-out | REFACTOR, leaning REPLACE | Its role (the parent pass that decides everything non-local) is right; it is where routing and erosion must run. | Medium |
| `region.rs` | Stateless 400 m regions, halo and crop | REFACTOR | Contract "bytes depend only on world position" must admit parent-supplied channel anchors. | Medium |
| `stages/preview.rs` (`ErosionPreview`) | Analytic proxy, per-tile only | REMOVE | Superseded by `erosion.rs`. | High |
| `erosion.rs` | Tested implicit Braun–Willett solver, priority-flood routing; report-time only | RETAIN | Seed of M1. Lacks lakes, sediment, hillslope diffusion. | High |

## 3. World, cache and tooling components

Evidence: `01-existing-architecture/world-and-infrastructure.md` §1 (component table) and per-component sections.

| Component | Today | Verdict | Why | Confidence |
|---|---|---|---|---|
| `hash.rs`, `noise.rs`, `par.rs`, `clippy.toml`, `determinism.rs` | Counter-based hashing, float and hash-API bans, order-independent threading | RETAIN | The determinism substrate; the project's most distinctive engineering asset. | High |
| `params.rs` override machinery | JSON overrides to canonical bytes to keys | RETAIN, with one fix | Some output-affecting settings are deliberately unhashed; fix before anything new reads them. | High |
| Per-tile `pipeline.rs` / `Stage` | Single-continent pipeline | RETAIN as legacy fixture | Do not extend. | High |
| World specs, `world_key`, `region_key` | One key covers the whole world, every parameter and code version | REFACTOR | Needs hierarchical, per-stage content-addressed keys. Today any bump invalidates everything and refuses old saves. | High |
| Halo-and-crop regions with parent-hash keys | Seam-free, order-independent, tested | RETAIN the pattern | Closest thing to DESIGN §3's boundary protocol. Works because the parent decides everything non-local. | High |
| `.tmap` | Dense single-time 2D rasters; no checksum, compression, time axis or graphs | REFACTOR | New header version with checksum, time axis and a sidecar for graphs. Keep old readers. | High |
| `column.rs` + `world/sample.rs` | Bilinear height to `(surface_y, water_y, material)` | REPLACE the contract | Cannot carry water surfaces above sea level, flow, strata or habitat. Keep as legacy sampler. | High |
| `world/mod.rs` region builder | Focus-ordered background queue on a fixed grid | REFACTOR | Generalise to sparse keyed jobs; add timeouts. | Medium-high |
| `world/session.rs` (`OpenWorld`) | About 1.1 GB of whole-world arrays (arithmetic from code); chunk threads block without timeout | REFACTOR heavily | Whole-world arrays cannot survive a multi-macroregion world. | High |
| `world/cut*.rs` | Picks the playable square on the torus | REMOVE from target path | Keep for the legacy profile. Its replacement is the macroregion outline. | Medium |
| `world.pin` | Accept-or-refuse | REFACTOR | "Existing worlds continue with the original backend" is impossible today. | High |
| `report*` | Large body of terrain metrics | RETAIN | Baseline and reusable measures. Lacks every hydrology metric. | High |
| `tethys-cli` | generate, report, render, serve, world, cache | RETAIN, extend | | High |
| `tethys-render` | CPU colour maps, hillshade, legends, LOD tile logic | RETAIN | Reused by Studio overlays. | High |
| `tethys serve` | Agent URLs with JSON twins, tested | RETAIN | Basis of Studio's agent API. | High |
| Two layer registries | Disjoint | REFACTOR | Merge into one before adding fields. | Medium |
| `tethys-viewer` 2D shell | egui atlas, panels, job pattern | REFACTOR | Reused as Studio's shell. | Medium |
| `tethys-viewer` 3D relief | CPU-projected `egui::Mesh`, no depth buffer | REPLACE | Not a basis for streaming 3D. | High |
| `tethys-jni` | 14 exports; two `fillChunk` calls plus `columnAt` | RETAIN discipline, REFACTOR surface | Needs water, flow and climate queries. | High |
| `TethysChunkGenerator` | `NoiseBasedChunkGenerator` subclass, direct Rust fill, zero noise router, empty surface pass | REFACTOR | Keep the subclass (biome libraries test for it); make the router truthful. See `08-minecraft/`. | High |
| `SpikeClimate` | Placeholder climate | REPLACE | | High |
| `tethys_dh` (Distant Horizons add-on) | Direct-from-Rust LOD provider | RETAIN | Built against DH 3.3.3; needs a version check. | Medium |
| CI workflow | Six-runner determinism manifest; no Rust tests or lints; does not trigger on this branch | RETAIN, fix | Cheap and urgent. | High |
| `scripts/gate.sh`, byte pins, ENG-08 | Pinned-toolchain gate | RETAIN | The migration's regression net. | High |

## 4. DESIGN.md proposals that already exist

DESIGN.md lists these as future work. Each exists in some form, so the design should reuse, not rebuild:

| DESIGN proposal | What exists | Gap |
|---|---|---|
| §5.1 flexure and isostasy | `crust/flexure.rs`, variable elastic thickness | Not time-stepped |
| §5.1 reduced-order deformation | `sheet/*` thin viscous sheet | Non-default; no asymmetric wedge front |
| §5.6 multiple drifting hotspots | Mantle-sited plumes with hotspot chains | No edifice growth, subsidence or caldera model |
| §5.2 stream-power incision | `erosion.rs` | Diagnostic only; no lakes, sediment or diffusion |
| §3 finite multi-landmass super-region | The shipped world | Exactly one per seed; hard edge to abyss |
| §3 boundary hashes and stable crop | Region keys and halo-and-crop | Parent level only |
| §8.3 Regions Unexplored bridge | BIO-01 spike passed with RU 0.6.2 | Noise router still zero |
| §8.4 Streams Reflowing assessment | Spike 003, verdict LATER (DEC-P25-31) | Author's API docs appeared 2026-12-09 |
| LOD integration | `tethys_dh` | DESIGN names Voxy, which has no generator API |
| M1 toy solver and analytic tests | `erosion.rs` tests | |

## 5. Mode debt

The stages audit counts four byte-pinned generation modes today (per-tile; world kinematic; world physical;
world proportional/`breathe`). DESIGN proposes a fifth behind a profile flag. **[PROPOSAL]** Before adding a
coupled backend, decide which single configuration is "legacy" and retire the per-tile pins. Otherwise every
future change pays for five regression surfaces. This is an owner decision (`12-open-questions.md` Q3).
