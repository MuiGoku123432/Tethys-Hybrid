# Tethys — Architecture & Scientific AI

> Earth should be our teacher, not our constraint.
>
> Infinite exploration. Finite computation. Believable geography. Unrestricted imagination.

**Revision:** 0.1 · **Date:** 2026-12-10 · **Status:** proposed architecture, for owner review  
**Companions:** `VISION.md` and `DESIGN.md` revision 0.3.  
**Audience:** project owner, software engineers, scientific collaborators and coding agents.

This document explains how the proposed Tethys engine works end to end, why scientific AI is useful, how it will be trained, and how Tethys Studio will allow us to experience the result without launching Minecraft. It supplements the existing documents rather than superseding them. If an interface, parameter or milestone conflicts with a later approved architecture decision record (ADR), reconcile the documents explicitly. All new interfaces, budgets and model architectures below are proposals, not implemented functionality or measured performance.

## 1. Executive architecture

Tethys is a procedural geographical engine with Minecraft as its first major consumer. The goal is not a geologically exact Earth or a random image that resembles one. It is a world whose mountains, rivers, islands, coastlines and climates have coherent causes, then interpreted at a deliberately dramatic and playable scale.

Three technologies cooperate, but have different jobs:

| System | Responsibility | Authority |
|---|---|---|
| Native Rust simulation | World identity, geological state, conservation, drainage, numerical evolution, caches and reproducible sampling | Authoritative |
| Scientific AI (NVIDIA PhysicsNeMo) | Approximate selected costly physical operators using validated, custom-trained models | Advisory until accepted by the coordinator |
| Conditional generative AI | Synthesize fine relief and morphology conditioned on coarse physical state | Optional, constrained refinement |
| Tethys Studio | Stream, render, explore and diagnose the same world at multiple scales | Read-only consumer of finalized state; experimental configuration editor |
| Minecraft / NeoForge | Materialize blocks, water, climate-derived biomes and supported ecosystem behavior | Game integration; not a second geology engine |

**The essential decision:** AI accelerates or enriches geology; it does not decide what the world is. A deterministic numerical backend must be able to generate a complete world independently of neural inference. A valid neural backend may eventually become a pinned default for new profiles, but must not be silently substituted within an existing world.

```mermaid
flowchart TD
    Seed[Seed + world profile + version pins] --> World[Hierarchical world scaffold]
    World --> Sim[Coupled geological coordinator]
    Sim --> Ops[Reference numerical operators]
    Sim --> ML[Optional trained surrogate operators]
    Ops --> Gate[Conservative update and validation]
    ML --> Gate
    Gate -->|next time step| Sim
    Gate -->|finalized region| Geo[Physical fields + geography graphs]
    Geo --> Art[Topology-aware artistic interpretation]
    Art --> Detail[Deterministic / optional learned local refinement]
    Detail --> Cache[Immutable region and refinement cache]
    Cache --> API[Shared spatial sampling and chunk API]
    API --> Studio[Tethys Studio: map, fly, walk, compare]
    API --> Game[NeoForge: Minecraft world generation]
    API --> CLI[CLI and agent diagnostics]
    Ref[Scientific simulators + observed Earth data] --> Data[Versioned training corpus]
    Data --> Train[Offline PhysicsNeMo / PyTorch training]
    Train --> Eval[Rollout, conservation, performance and export tests]
    Eval -->|approved pinned artifact| ML
    Eval -->|approved conditional model| Detail
```

Neither the camera nor a Minecraft chunk initiates a different geological history. They request data products from the same finalized generation profile.

## 2. Preserve what exists; replace what is limiting us

The baseline documented in revision 0.3 was inspected via the private repository README, workspace manifest and source listings. A later viewer manifest inspection confirms dependencies on `tethys-engine`, `tethys-render`, and `eframe` configured with `wgpu`. This is not a comprehensive source audit or a test run. The current working tree may differ from `main`.

| Existing asset | Proposed treatment |
|---|---|
| Rust engine, CLI, stage layers, map format and agent HTTP inspection | Preserve and extend versioned contracts. |
| Independent finite continents in an endless ocean | Preserve as legacy profile; introduce multi-landmass simulation domains. |
| Kinematic plate history, crust, uplift and fabric fields | Evaluate and reuse for initial forcing; replace ad hoc response where evidence warrants. |
| Sequential `tectonics → crust → uplift → relief → erosion_preview` | Keep for regression comparison. New coupled backend evolves persistent state over time. |
| Analytical erosion preview | Diagnostic baseline only; not physically validated teacher data. |
| NeoForge 1.21.1, JNI, shared column sampler | Preserve interface where possible; add batched queries and material/water contracts. |
| Determinism tests, cache pinning, map files | Maintain existing guarantees for legacy and deterministic reference profiles. |
| Current native viewer | Retain scientific inspection features; replace or extend presentation through a tested streaming renderer. |

Do not rewrite existing infrastructure merely because the terrain is disappointing. The audit should identify whether the weakness is the physical model, scale conversion, local sampling, rendering, or their interfaces. These are separate problems.

## 3. Infinite world through hierarchical finite domains

A mathematically infinite dynamic planet cannot be simulated on consumer hardware. Tethys instead creates an effectively infinite coordinate-addressable world within Minecraft's actual coordinate limits. Each simulation is finite, and the dependencies needed to finalize it are bounded.

| Level | State and responsibility | Typical data |
|---|---|---|
| L0 — scaffold | Seeded plate provinces, broad land/ocean propensity, persistent event identities, climate forcing, multiple plume tracks | Sparse graphs and deterministic coordinate functions |
| L1 — macroregion | Multiple continents, islands, ocean basins and shared tectonic history | Coarse grids, plate graphs, event schedules |
| L2 — watershed/coastal domain | Evolving regional geology, runoff, sediment, sea floor and coast | Finer fields, river graphs, marine fluxes |
| L3 — local refinement | Tributaries, terrain detail, cliffs, terraces, channels, habitat and selected 3D geometry | Tiled residual fields, masks, sparse volumes |
| L4 — playable world | Blocks, biome requests, fluid surfaces and collision | Chunk/section data and metadata |

### 3.1 Boundary ownership

A compute tile is not a continent. Plates, mountain belts, rivers, islands and ocean basins may cross boundaries. Use canonical region IDs, deterministic parent descriptors and interface ownership. A region boundary contract records stable inlet/outlet IDs, channel elevations and discharge, signed water/sediment fluxes, lithology/fault traces, datum and dependency hashes. Both sides read the same contract regardless of which was requested first.

Use overlap halos for local operators, but do not confuse overlap with a solution to continental drainage. Major basins and plate events are resolved over a finite parent domain before child regions are finalized. Bound recursion by explicit parent/dependency levels; never generate an unbounded ring of neighboring regions to answer a local query. Finalized neighbors cannot be retroactively changed by exploration. Where global effects are approximated (e.g., distant ocean currents), document the closure and its error.

The first milestone should support a finite multi-landmass macroregion separated from others by deep ocean. Continuous cross-region land and watershed connections are a later acceptance gate, not an assumption. Keep an optional finite profile for experiments. Infinite generation does not mean infinite RAM, disk use, or real-time visibility.

### 3.2 Identity and generation lifecycle

A world profile includes seed, simulation/schema versions, scale settings, backend policy, model hashes, biome mapping version and feature settings. Every region artifact includes the profile hash, parent/boundary hashes, coordinates, units and operator provenance. Publish only validated complete outputs with atomic writes; interrupted jobs resume or discard partial results. Cache eviction removes reproducible derived products, never player edits or authoritative save state. Work queues deduplicate identical requests and prioritize spawn/nearby terrain over distant speculative tiles.

## 4. Persistent coupled physics

Tectonics and erosion must evolve together. A river that already exists when a mountain range rises can maintain its course, be diverted, or be captured. A coastline changes as sediment accumulates and sea level changes; a lake may grow, spill, dry or become saline. A snapshot-only pipeline cannot reproduce those histories faithfully.

### 4.1 Data representation

Maintain mostly 2.5D spatial fields plus graphs and sparse 3D volumes. A full 3D mantle and kilometer-resolution lithosphere everywhere are unnecessary for the playable product.

| State family | Example fields |
|---|---|
| Lithosphere | Plate ID, horizontal velocity, age, crust thickness, strain, fault fabric, lithology, rock uplift, subsidence |
| Interior/magmatism | Persistent thermal anomaly IDs, age, drift, melt/volcanic addition, heat flux proxies |
| Land and sediment | Bedrock elevation, surface elevation, sediment mass by class, porosity, erosion/deposition history |
| Climate and ice | Precipitation, temperature, wind, runoff, snow accumulation, ice thickness |
| Hydrology | Drainage graph, discharge, channel bed and water elevations, lakes, spill elevations, groundwater proxy |
| Marine and coastal | Bathymetry, sea-level datum, wave exposure, tidal range, marine sediment flux, shoreline and habitat masks |
| Inland chemistry | Lake water volume, dissolved mineral mass, solid evaporites, inflow/outflow concentration |
| Provenance | Seed stream, event IDs, timestep, solver/model version, uncertainty/validity flags |

Use explicit physical units and cell areas in simulation space; distinguish water from sediment and dry bulk mass from volume. At game sampling time use blocks and game coordinates. Avoid treating a height delta as mass without density, porosity and area conversion. Coarse simulation layers are not themselves voxel data.

### 4.2 Physics fidelity ladder

Start with kinematic plate motion plus reduced-order crustal response, flexural/isostatic adjustments and persistent geological material. This is real numerical evolution of simplified physical processes, not a full dynamically emerging plate system. Add regional thermomechanical operators only after testing their cost and geological value. Three-dimensional mantle convection and spontaneous plate formation are optional research and not release requirements.

The governing surface update can be expressed conceptually as:

```
change in bedrock = tectonic uplift - bedrock incision - glacial removal
change in sediment = transported inflow - transported outflow + weathering
                     + volcanic/depositional sources - mobilized/exported mass
surface = bedrock + sediment thickness
```

Horizontal crustal advection moves material and properties as well as topography; isostatic feedback responds to changing loads. An initial incision closure may use stream power `E = K Q^m S^n`, with discharge Q, slope S and lithology-dependent K; this is a reduced model, not a universal erosion law. The coefficient carries units appropriate to the exponent choices. Separate sediment-limited transport and slope processes when adding fidelity.

### 4.3 Coordinator and multirate timestepping

```text
initialize or load a validated regional checkpoint
while geological_time < final_time:
    resolve shared boundary forcing and event schedule
    propose plate motion, crustal deformation and volcanic additions
    conservatively advect material and apply tectonic updates
    recompute or interpolate climate/ice forcing as required
    repeat surface substeps until the geological interval is covered:
        route runoff; resolve lakes, outlets and marine receiving basins
        propose incision, hillslope transport, glacial and coastal fluxes
        account for water, solutes and sediment at domain interfaces
        validate and commit conservative deltas; retry smaller dt if needed
    update load/flexure response; refresh dependent routing as necessary
    validate coupled state and checkpoint the accepted time step
finalize geographical graphs, fields and provenance
```

This is an operator-splitting sketch. Compare different operator orders, step sizes and feedback iterations for convergence. Fast surface processes may subcycle beneath slow tectonic intervals; glacier and coastal operators use appropriate averaged forcing rather than simulating individual waves over geological ages. A neural operator plugs into the same proposal/commit protocol. No subsystem mutates shared state behind the coordinator.

### 4.4 Geography emerges from interacting systems

| Desired geography | Minimal causal model | Later fidelity |
|---|---|---|
| Andes-like ranges, passes and foothills | Convergence, crustal deformation, spatial uplift, river incision | Regional thermo-mechanical deformation, heterogeneous rock |
| Colorado Plateau canyons | Layered rock, uplift, drainage integration, incision | Stratigraphic transport, capture and long-term basin histories |
| Alaska/Patagonia fjords | Ice flow/erosion, overdeepened valleys, sea inundation | Glacial sediment and sea-level cycles |
| PNW cliffs, bays and sea stacks | Rock resistance, uplift, wave exposure and slope retreat | Local 3D undercutting, collapse and fracture geometry |
| Mississippi-style deltas | River sediment budget, marine receiving basin, distributary avulsion | Wave/tide transport, subsidence and ecological feedback |
| Florida/Caribbean mangroves and lagoons | Warm intertidal habitat, salinity, sheltered low slope, sediment | Reef/barrier growth, tidal channel network and vegetation feedback |
| Salt lakes, playas and salars | Closed basin, water balance, mineral input, evaporation | Groundwater, solubility classes, evaporite dissolution and ancient shorelines |
| Hotspot island chains, Yellowstone analogues | Multiple persistent thermal anomalies, moving plates, magma addition | Melt/heat surrogates, caldera subsidence and geothermal placement |
| Rift fragments and archipelagos | Crustal extension, sea-level history, volcanism | Material deformation, reef/island subsidence |

Habitats are eligibility constraints rather than a fixed biome assignment. Mangrove conditions include temperature, substrate, salinity and inundation; salt marshes and fresh wetlands have different tolerances. Coastal cliffs and arches require different geometric representations: a heightfield can represent a steep face, but not an undercut or arch. Reserve sparse local volume generation for such cases. Multiple hotspots are independent persistent events, not random cones placed at the end.

## 5. Scientific AI: exactly what NVIDIA does

PhysicsNeMo is an open-source Python/PyTorch scientific machine-learning framework. It includes model architectures, training tooling and examples, not a ready-made Tethys geological model. NVIDIA PhysX (a conventional real-time physics engine) is a different product and is not our chosen geological AI framework.

We intend to train Tethys-specific weights offline using existing model architectures. The principal use is **surrogate modeling**: learn an approximate map from a physical state and its forcing to a numerical solution or state change. The model is not a language model, and it is not instructed with text prompts during world generation. No network service is needed in the mod.

### 5.1 Model families and adoption order

| Family | Candidate architecture | Inputs → outputs | Priority |
|---|---|---|---|
| Surface evolution | Compact Fourier Neural Operator (FNO), optionally physics-informed | Elevation, runoff, rock, uplift, boundaries, dt → bounded incision/transport or residual corrections | First pilot |
| Coastal morphodynamics | Conditional FNO or graph operator | River input, shelf, tide/wave forcing, sediment → redistribution flux proposal | Second pilot after reference |
| Lithosphere/deformation | MeshGraphNet or grid operator | Stress/strain, material, velocity, boundary conditions → deformation/vertical response | Later research |
| Geodynamics/interior | Neural operator | Thermal/density state, boundary forcing → flow/melt/uplift proxies | Advanced optional |
| Climate/cryosphere | Separate or shared neural operator where justified | Relief, wind, climate/ice state → precipitation/ice flux corrections | Later optional |
| Local morphology | Conditional diffusion or deterministic alternatives | Coarse relief, drainage, lithology, habitat, scale → constrained detail residual | Quality research, independent of dynamics |

This is six possible families, not a requirement for six independently trained networks. A CPU solver may be faster and more robust than an FNO; merge or discard models based on evidence. In particular, deterministic graph routing, lake topology, mass accounting and seed identities remain in Rust.

### 5.2 FNO, PINO, graph models and diffusion

An FNO processes spatial fields using learned spectral and local transformations. It is a reasonable starting point for structured regional grids; padding, masks and boundary handling are necessary because FFT-based layers may otherwise produce undesirable periodic interactions. Resolution transfer is a hypothesis to test, not guaranteed. A physics-informed neural operator (PINO) adds governing-equation or discrete physical residual terms to the learning objective. That improves incentives but does not guarantee exact conservation.

MeshGraphNet operates on nodes and edges, useful for nonuniform meshes and material geometry. It is not automatically superior to a regular grid or numerical deformation solver. A learned correction or initial guess for an existing solver can be more robust than replacing the entire solution.

Diffusion models are different. They learn a distribution and progressively denoise a sample to synthesize new plausible terrain. Terrain Diffusion / InfiniteDiffusion is a valuable reference for seeded, multiscale, random-access detail, but its existing model is not assumed to respect our drainage, rock or sea-level constraints. A Tethys conditional model would predict high-frequency relief residuals; it would not establish plate history or evolve physical time. Use Dendry-inspired local tributaries and numerical multiscale erosion as competing or complementary baselines.

### 5.3 Safe operator boundary

Illustrative contract, to adapt after audit:

```rust
trait EvolutionOperator {
    fn id(&self) -> OperatorIdentity;
    fn propose(&self, state: &StateView, forcing: &Forcing,
               interval: TimeInterval) -> Result<Proposal, OperatorError>;
}
// Proposal holds typed fluxes/deltas, domain masks, diagnostics and provenance.
// Only the coordinator can validate, reconcile and commit it.
```

Prefer edge fluxes or conservative corrections over predicting a free-form final heightmap. A shared face has one signed flux, applied oppositely to adjacent cells. Reject nonfinite values, unsupported resolution/schema, implausible motion, unbalanced interface flux, excessive corrections and out-of-distribution inputs. Retry a deterministic operator or smaller step before publication according to a pinned policy. Track rejected proposals and fallback frequency; too many fallbacks erase the benefit.

Use physics-informed training loss as a soft incentive and deterministic state validation as a hard boundary. Do not rely on a learned confidence score to certify correctness.

## 6. Data acquisition and training pipeline

Three different sources answer different questions. Observed Earth tells us what landforms look like, synthetic scientific simulations provide time-resolved input/output pairs, and equations define constraints. Modern LiDAR cannot provide direct labels for millions of years of tectonic evolution.

| Source | Fields | Role |
|---|---|---|
| USGS 3DEP, NOAA Digital Coast | Bare-earth DEM, coastal bathymetry/LiDAR, shoreline | PNW, Alaska, Gulf and Florida morphology |
| GEBCO, Copernicus DEM | Coarse topography/bathymetry | Ocean shelves and wider Americas corpus |
| HydroSHEDS | Catchments and reach networks | Drainage geometry validation |
| EarthByte/GPlates | Reconstructed plate history | Geological priors and forcing, not exact observations |
| ERA5 | Wind, temperature, precipitation | Climate conditioning and evaluation |
| Global Mangrove Watch, GLIMS/RGI | Habitat and glacier extents | Observed coverage and plausibility tests |
| FastScape, goSPL, Badlands | Landscape and sediment evolution | Synthetic reference trajectories |
| pyDeltaRCM | Delta morphodynamics | Controlled coastal evolution cases |
| LaMEM, ASPECT | Regional deformation, geodynamics | High-cost later reference simulations |
| Validated Tethys numerical backend | Customized forcing and game-relevant ranges | Main scalable pilot teacher, cross-check with independent sources |

The Americas are the artistic and geological reference library: Alaska/BC, PNW, Cascades, Rockies, Yellowstone, Colorado Plateau, Great Basin, Gulf, Caribbean, Amazon, Guiana Highlands, Andes, Atacama, Altiplano and Patagonia. Hold out entire provinces and scenario families. We are learning generalizable structures, not copying maps. Observational datasets cannot automatically label all causal variables; unknown channels need masks, independently sourced inputs or separate training objectives.

### 6.1 Dataset engineering

```text
source manifest + license review
  → raw immutable downloads / simulator outputs
  → CRS, vertical datum, units, nodata and time harmonization
  → scenario and geography split (before patch extraction)
  → tiled multichannel fields with halos and boundary metadata
  → versioned training shards + quality reports
  → offline training → held-out evaluation → model registry
```

Use GeoTIFF/NetCDF for source interchange and evaluate Zarr for chunked training storage. Preserve data provider, license/attribution, checksums, resolution, transformations, scenario seed, solver version, physical parameters, timestep, masks and normalizations. Never silently resample bathymetry to fine resolution and treat it as measured fine-scale data. Separate simulation-space and gameplay-space examples. Review redistribution terms for both sources and trained weights before shipping.

For 256 × 256 cells and 16 total float32 channels, one tensor sample is 4 MiB before metadata. 1,000 samples are about 3.9 GiB and 10,000 about 39 GiB, not counting additional targets/history frames. A pilot can be much smaller. Grow data by diversity and learning curves, not an arbitrary sample quota.

### 6.2 First experiment: coupled uplift/erosion surrogate

Build validated 128² or 256² numerical scenarios first. Vary rock resistance, precipitation, uplift magnitude/pattern, initial drainage, coastal base level, time step and domain size. Include zero forcing, strong incision, high uplift, closed basin and spillover cases. Archive complete trajectories and flux budgets. Split by whole trajectory, not random adjacent patches or timesteps.

Model input: current elevation, bedrock, sediment, uplift, runoff, deterministic upstream discharge, erodibility, lake/ocean masks, boundary fluxes, grid spacing and timestep. Initial target: a bounded incision or erosion correction; expand to sediment transport only if the pilot succeeds. Use coordinate/scale conditioning as necessary. Baselines: persistence, optimized deterministic solver, simple convolutional model and FNO. Train on normalized fields with training-set statistics only.

Example objective: `L = w_data L_field + w_flux L_flux + w_phys L_residual + w_roll L_rollout`. Tune weights on validation only; enforce exact constraints independently. Multi-step rollout training and independent long-horizon tests matter more than a beautiful one-step result. Examine rare channel/canyon cases, not only average RMSE.

### 6.3 Evaluation and go/no-go

Compare one-step errors, entire held-out trajectories, river connectivity, lake outlets, sediment mass budgets, shoreline distributions, terrain spectra, slope, valley geometry, sensitivity to physical inputs, boundary seams and reference-vs-model images in Studio. Test extreme forcing and out-of-distribution rejection. Run identical input on supported hardware; record model identity and inference settings. Benchmark full end-to-end cost including preprocessing, transfers, validation, fallback and caching, not a GPU kernel in isolation.

Initial adoption hypothesis from DESIGN 0.3: at least 2× end-to-end acceleration of the targeted workflow OR a documented quality gain within an approved resource budget, without invalid committed states or determinism violations. This is a decision gate, not a speed claim. If the solver already runs efficiently, keep it. A model may be useful only offline for generating high-quality cached regions or teacher data.

### 6.4 Hardware and model deployment

The RTX 4080 Super (16 GB VRAM) is suitable for compact regional model experiments with a pinned Linux CUDA/PyTorch/PhysicsNeMo environment. Start with small widths/batches, profile real VRAM, and use mixed precision or gradient accumulation only where numerically appropriate. A global high-fidelity 3D mantle surrogate is not assumed feasible on this device. The M2 Max MacBook (32 GB unified memory) remains useful for Rust, reference simulations, preprocessing, Studio and supported Metal/MPS experiments; CUDA-specific operators are not portable as-is. No large compute purchase is presumed.

Keep Python and training outside the Minecraft runtime. Try early export and test native inference (ONNX Runtime, Burn or alternative); spectral FFT/complex and custom operators may prevent straightforward export. Test actual operators instead of assuming every graph exports. A portable convolutional model or offline-only inference is an acceptable fallback.

Each shipped model artifact needs a card with immutable weights hash, architecture, schema and normalization, training manifest, supported physical domain, rollout/constraint results, precision, backend requirements, licensing and fallback contract. GPU/CPU ML may not be bit-identical across platforms. Preserve a strictly deterministic reference profile; for neural profiles, either demonstrate required identity with pinned arithmetic or freeze authoritative finalized products and define a separate supported reproducibility contract before shipping. Never promise same-seed cross-platform equality without testing it.

## 7. Artistic geography and fine-scale synthesis

The physical world and playable world are two representations of the same geography, not two unrelated generators. Preserve topology and cause while adjusting distances, relief, feature widths and frequency. The Americas provide the inspiration; no single Earth scale is mandatory. The existing README scale (50 m/block, 8-block coarse cells and documented Y=1024 terrain) is a baseline to evaluate, not a commitment. Earlier 5 m/block and Y=-512..2031 discussions are candidate profiles, subject to game and performance tests.

Transform geographic graphs and feature envelopes rather than only stretching pixels. Preserve lake outlets, river confluences, drainage divides, ridge saddles, island connectivity, coastal exposure and relative climate gradients. Then recompute gameplay-space channel beds, lake surfaces, slope stability and local drainage. Reconcile sediment accounting in physical space separately from decorative game geometry. Intentionally increase the frequency of islands and dramatic coastal settings via geological forcing distributions and artistic policy, not arbitrary islands stamped after simulation.

Use deterministic multiscale erosion and branching tributaries as the first refinement backend. A conditional diffusion model can add small-scale residuals around protected anchors. Inputs may include coarse elevation, signed distance to rivers, water-surface profile, ridge/fault orientation, lithology, sediment, ice and coast masks. Generate overlapping tiles with canonical seeded noise and shared edge conditioning. Freeze or constrain major channels, lakes and coastlines; reject or repair local changes that obstruct them. Evaluate tile-order invariance and halo/crop seams. Fine-scale neural detail must be cached; never run a large diffusion sampler for each block.

Reserve sparse volumetric features for caves, coastal arches, undercut cliffs and similar geometry. A heightfield cannot express multiple elevations at one X/Z. Use a shared voxel/material sampler or compact implicit geometry, not separate viewer-only shapes.

## 8. Tethys Studio — the development environment

Studio is a first-class product and a critical engineering dependency. The current viewer's diagnostics are valuable, but a fixed orbit mesh and map snapshot do not answer whether a valley is enjoyable to explore, whether a mountain pass is traversable, or whether a waterfall looks believable at player height.

**Product goal:** perform most geological iteration, aesthetic review and terrain regression work without starting Minecraft. The standalone renderer is not a Minecraft clone and cannot automatically reproduce arbitrary Java mod feature placement, lighting, entity physics or structure generation. Its fidelity contract covers Tethys-owned base terrain and explicitly supported presentation features.

### 8.1 Continuous exploration experience

| Mode | Purpose | Shared features |
|---|---|---|
| Atlas | Browse multiple continents, islands, plates, and major rivers | Same seed and coordinates; click-to-travel |
| Regional 3D | Seamless terrain flight from high altitude to valley scale | Streaming LOD, overlays, bookmarks |
| First person | Walk, fly, and later swim/boat through player-scale terrain | Real collision for loaded detailed geometry, water level and flow visualization |
| Voxel preview | Show exact Tethys-owned base block geometry near camera | Material colors/textures, caves when implemented, water geometry |
| Scientific laboratory | Inspect fields, units, cross-sections, drainage, salinity, provenance | Timeline, graphs, layer masks, event IDs |
| Compare | Compare legacy/reference/AI variants at identical coordinates | Linked cameras, difference layers, error heatmaps, synchronized timelines |

Switch camera modes without changing the selected world. Atlas and 3D should share coordinate transforms, bookmarks and selection state; first-person starts from a safe point on confirmed terrain. Camera speed scales with altitude; mouse capture is reversible. Provide teleport by game coordinate, feature search (e.g., a salt lake or coastal pass) and repeatable camera paths. Do not require generating all regions or a Minecraft save for any of these actions.

### 8.2 Architecture and integration boundary

```mermaid
flowchart LR
    Core[Engine + immutable region store] --> Query[Spatial sampler and typed field API]
    Query --> A[Atlas tiles and analysis layers]
    Query --> L[Terrain tile and LOD scheduler]
    Query --> V[Exact near-field voxel section builder]
    L --> R[GPU terrain renderer]
    V --> R
    V --> C[Near-field collision]
    R --> F[Fly / walk / scientific view]
    C --> F
    Query --> D[Diagnostics and headless capture API]
    Query --> J[JNI chunk / climate / water adapters]
    J --> M[Minecraft]
```

A shared sampling contract is the important dependency, not the choice of renderer. Existing `tethys-engine`, `tethys-render`, `tethys-cli`, `tethys-viewer` and `tethys-jni` should be audited before creating new crates. Keep renderer and camera dependencies out of the simulation library. Consider a separate `tethys-studio` application while retaining the existing eframe layer inspector until its replacement achieves parity. `tethys-render` may host backend-independent color maps, analysis products and snapshot metadata, not a duplicate geography implementation.

Illustrative query interfaces (not existing APIs):

```rust
trait WorldQuery {
    fn region_status(&self, key: RegionKey) -> RegionStatus;
    fn sample_surface(&self, request: SurfaceTileRequest) -> Result<SurfaceTile>;
    fn sample_section(&self, key: SectionKey) -> Result<VoxelSection>;
    fn water_at(&self, pos: WorldPos) -> Result<Option<WaterSample>>;
    fn climate_at(&self, pos: WorldPos) -> Result<ClimateSample>;
    fn inspect(&self, pos: WorldPos, fields: &[FieldId]) -> Result<FieldReport>;
}
```

Requests include profile and artifact identity. APIs batch tile or section queries, not one JNI/IPC operation per voxel. Section keys use signed integer coordinates and mathematical floor division for negatives. GPU vertices are camera-relative, while world positions retain integer coordinates or appropriate high-precision representations. Results are immutable and versioned. No callback from a renderer may directly mutate geological state.

### 8.3 Dynamic terrain streaming and LOD

Separate computational LOD (what resolution the physical simulator calculates) from rendering LOD (what the camera can see). A distant mountain is not a separately generated mountain. Build low-resolution summaries from the same authoritative terrain fields. For example, near geometry uses exact voxels; middle distance uses simplified geometry; far distance uses tiled elevation and material summaries. Geometry clipmaps or a screen-error-driven quadtree are candidate far-field renderers. Decide based on prototypes, not theoretical performance alone.

| Band (provisional) | Representation | Sampling |
|---|---|---|
| 0–128 blocks | Exact voxel sections; collision around player | 1 block |
| 128–512 blocks | Greedy voxel mesh or simplified surface | 1–4 blocks |
| 512–2,048 blocks | Terrain tiles / simplified water | 4–16 blocks |
| 2,048–8,192 blocks | Regional terrain and material aggregates | 16–64 blocks |
| Beyond | Coarse terrain pyramid and atlas | Adaptive screen-space error |

These bands are proposed experiments, not measured or hard requirements. Choose transition distance based on frame time, screen-space error, feature visibility and hardware. Prefer power-of-two alignment and consistent shared edge samples. Use stitching or morph transitions to prevent cracks; design the voxel-to-heightfield transition separately from heightfield-to-heightfield transitions. Preserve silhouettes, important channels and coastlines in far meshes. Smooth-mode shading and voxel-mode rendering can share the same sampling data without claiming pixel-identical visuals.

**Streaming lifecycle:** camera → desired tiles at a target error → prioritize visible and near/collision work → resolve region readiness → sample immutable data → worker-thread mesh → upload within per-frame budget → replace parent LOD only once child data is complete → evict by memory budget. Use a coarse parent as a fallback, cancellation tokens and revision IDs to prevent stale results after teleport or parameter changes. Never block the render thread waiting for a geological simulation or neural model. Bound job queues and reserve resources for foreground requests. Maintain separate CPU, disk and GPU caches keyed by artifact, coordinates, LOD, format, material registry and renderer version.

Near collisions are generated from exact block occupancy; do not let the player walk on an approximate far-field mesh or fall through unloaded chunks. During an unavailable tile, pause walking safely, switch to flight or report pending terrain. Flying may continue using parent LOD. Water surfaces and current fields must stream alongside terrain; don't render water as a universal plane at sea level.

### 8.4 Renderer selection

| Candidate | Advantage | Main engineering risk |
|---|---|---|
| Existing eframe/wgpu | Native, existing diagnostic tools, no new engine | Immersive navigation, collision, materials and streaming largely our responsibility |
| Bevy | Rust-native scene/rendering ecosystem, ECS, direct access to data | Need custom or integrated voxel and far terrain streaming, editor UI and collision |
| Godot + Voxel Tools | Game controls, scene system, voxel streaming and collision already available | Native boundary and build packaging; blocky LOD less mature than smooth LOD per Voxel Tools docs |
| Custom wgpu | Maximum control over GPU memory and clipmaps | Highest maintenance and game-engine work |

Recommend a small, identical-data Bevy and Godot vertical-slice bakeoff; retain the existing diagnostic app as a control. Do not choose solely on language preference. Godot Voxel Tools distinguishes `VoxelTerrain` for blocky streaming from `VoxelLodTerrain` for multiresolution terrain; exact blocky LOD support needs testing, particularly at transitions. Bevy may be attractive for architectural cohesion, but a rendering library is not a complete terrain streaming solution. Both should run on Apple Silicon and Windows/Linux targets only after actual packaging tests. Evaluate project/dependency licenses before integration.

Bakeoff criteria: time to first terrain, continuous zoom, near geometry parity, distant view quality, water, player collision, CPU/GPU memory, P95 frame time, camera teleport, native integration overhead, development effort and cross-platform build. Suggested starting performance targets (not validated): 60 FPS for ordinary traversal on the 4080 Super and M2 Max at a documented resolution/preset, no render-thread simulation stalls, bounded memory during a 20-minute flyover, and coarse parent visibility within seconds after a cold request where parent data exists. Record actual cold generation separately. Measure rather than hide latency.

### 8.5 Scientific and AI observability

Studio must make cause inspectable. Provide physical and game coordinate readouts, unit-aware layer legends, geological time slider with checkpoint selection, uplift and erosion rates, watershed tracing, discharge and channel profile plots, bedrock cross-sections, sea-level change, salinity, coastal exposure, and plate/hotspot histories. History storage should use selected checkpoints or compressed deltas; do not retain every full state indefinitely.

A comparison run fixes seed, profile, scenario, time, viewport, camera transform, scale, material palette and lighting. Render A/B and difference layers; label reference vs AI and expose model hashes, correction/rejection statistics, seam errors and mass budget. A screenshot is evidence of appearance, not proof of physical correctness. Link each capture to its machine-readable metrics and state hashes. Distinguish approximated fields, missing data and final outputs visually.

Extend the existing CLI/agent API for headless camera captures, tile sampling, feature discovery, deterministic traversal routes, benchmark traces and export of coordinates. Example proposed commands (names are provisional):

```text
tethys studio --seed 42 --profile coupled-reference
tethys capture --profile coupled-reference --camera fixtures/valley.json
tethys compare --a coupled-reference --b erosion-ai --scenario uplift-river
tethys find --feature saline-lake --seed 42 --region 0,0
```

Use a local-only endpoint by default with explicit permissions for remote access. Agent requests should be rate-limited and use the same job scheduler, not spawn unlimited simulations. Parameter editing creates a new experimental profile or draft and invalidates dependent artifacts, not the opened production save. Export approved configuration and evidence with the resulting profile hash.

### 8.6 Vertical slice and acceptance

Use a single small cached mountain-to-coast fixture initially. Generate an atlas tile, stream toward a valley, switch to first-person, walk over exact terrain, observe a lake outlet and descend to a coastal environment. Use current engine terrain first to decouple rendering work from the coupled-backend schedule, then repeat against the numerical reference simulation. Verify voxel occupancy and water surfaces with the existing Minecraft integration at selected coordinate fixtures; third-party decorations are explicitly out of scope for initial parity.

Acceptance: zoom without re-opening a separate static map; no visible gaps at LOD transitions on the fixture; camera/collision never uses wrong-world data; exact base geometry at sampled coordinates; memory stays bounded on a repeatable route; rendering remains responsive while work is pending; capture and compare produce reproducible metadata. Run on both primary development machines. This is an early milestone in parallel with the coupled solver, not a cosmetic feature added after all physics work is complete.

## 9. Minecraft, water and biome compatibility

The common sampling contract is shared by Studio and Minecraft. JNI requests a chunk or batch of sections from Rust; Tethys does not perform geological simulation inside the game tick. Climate and habitat fields supply temperature, moisture, continentality proxies, substrate, elevation, salinity, inundation, river proximity and other signals. A Java-side mapping resolves registered biome keys and tags using the installed mod set; missing mods resolve to vanilla-safe fallbacks. Do not hardcode third-party biome IDs in the physics engine.

| Integration | Direction |
|---|---|
| Regions Unexplored / Nature's Spirit / Biomes O' Plenty | Version-aware biome providers and datapack mappings; preserve standard generation hooks and verify actual mod APIs |
| Lithostitched / TerraBlender | Investigate version-dependent integration, no blanket assumption of compatibility |
| Streams Reflowing | Explicit adapter for flow rendering/behavior if feasible; single water topology authority |
| Ecliptic Seasons / Serene Seasons | Separate long-term climate from runtime season state; seasonal presentation must not silently regenerate world |
| Voxy / other LOD systems | Render consistent geometry at distance; test actual supported versions |
| Vanilla structures and feature mods | Preserve registry semantics, height queries, biome placement and normal generation contracts |

Geological hydrology defines a river network with downstream bed and water elevations, discharge and directional current. Lakes are level connected bodies with inflows/outflows at real heights; waterfalls and cascades handle drops; distributaries split according to accounted flow. Closed lakes can be fresh, saline or intermittent, depending on water and mineral budgets. Use a native game-space representation plus optional adapters for actual boat/item/entity current. Vanilla fluid updates must not flood an entire valley or erase intended elevations. Define update ownership, multiplayer synchronization, chunk border consistency and performance budgets explicitly. Third-party flow behavior is not automatic: verify Streams Reflowing's relevant version and APIs, and provide a standalone fallback if necessary.

Base parity means Tethys-owned blocks, occupancy, material identities and water geometry at identical coordinates and profiles. Studio cannot guarantee Java mod decoration, runtime redstone or mobs. An optional in-game capture/export test fixture can compare generated chunks with Studio data without requiring full world development for every algorithm change.

## 10. Packaging and engineering organization

Proposed conceptual modules; avoid premature crate proliferation:

```text
tethys-engine/
  world/            # scaffold, domains, boundary contracts, identity
  evolution/        # state, clock, coordinator, proposals, checkpoints
  physics/          # reference operators, drainage, coast, interior
  geography/        # feature graphs and game-scale transformation
  refinement/       # local detail and sparse volumetric geometry
  sampling/         # batch queries, chunks, material and water contracts
tethys-render/      # shared analysis/render metadata and color maps
tethys-cli/         # generation, tests, metrics, captures and agent API
tethys-viewer/      # current diagnostics; preserve during prototype
tethys-studio/      # optional new interactive front end after bakeoff
tethys-neural/      # optional isolated inference backend if needed
tethys-jni/         # native game bridge
tethys-mod/         # NeoForge and compatibility adapters
research/
  references/      # primary sources, reproducible reference cases
  datasets/        # manifests, adapters, preprocessing (not raw data in Git)
  training/        # Python environment and experiment configs
  models/          # model cards and artifact registry, weights via release store
  benchmarks/      # reference cases and quality/performance reports
docs/
  adr/             # reviewed architectural decisions
```

Modules are suggestions, not instructions to create empty directories or move existing source files blindly. A typed schema and stable contracts matter more than directory layout. Keep training dependencies isolated, lock simulator versions and environment hashes, keep datasets out of ordinary Git history, and ensure code, data and model licensing are reviewed individually. Maintain changelog and artifact migration policy; legacy worlds keep their profile pins. New backend changes require a new generation profile and explicit user selection; no silent changes to existing chunks.

## 11. Execution plan and checkpoints

| Milestone | Deliverable | Stop / acceptance condition |
|---|---|---|
| M0 — Audit | Baseline, actual source inventory, architecture alternatives and ADR proposals | Owner approves interfaces and research scope before major production changes |
| M1A — Coupled numerical fixture | Persistent uplift/erosion/lakes/routing testbed | Analytic and budget tests, timeline captures, meaningful response to varying forcing |
| M1B — Studio bakeoff | Same fixture explored with candidate viewers | Choose renderer from measured parity, responsiveness, memory and effort |
| M2 — Reference engine | Coupled crust/sediment, feedback and stable state | Long-run validation, no invalid commits |
| M3 — Playable geography | Scale transform, refinement, block/water sampling and first-person preview | Identical base terrain fixtures in Studio/game; water geometry and traversal review |
| M3b — Multi-landmass regions | Hierarchical finite domains, shared boundary ownership | Multi-continent exploration and order/restart/seam tests |
| M3c — Compatibility slice | Climate/biome and water adapter | Pinned-version dedicated-server and vanilla fallback tests |
| M4 — Geography expansion | Coastal, volcanic, inland saline, climate and glacial cases | Feature-specific physics, budget and aesthetic fixtures |
| M5 — Neural pilot (parallel after M1A) | Dataset pipeline and first PhysicsNeMo surrogate | Held-out rollout, speed/quality gate, export and reproducibility decision |
| M6 — Advanced AI | Optional coastal/deformation/diffusion research | Adopt only demonstrated gains |
| M7 — Product hardening | Save/version policy, optimization, compatible mod matrix | Release profile passes all required regression and player-facing tests |

M1A and M1B can work on a common immutable fixture contract in parallel. M5 can start as soon as a validated numerical reference and input/output schema exist. Do not delay initial playable visual evaluation until training succeeds, and do not make full dynamic mantle simulation a release gate. Schedule actual work through existing planning tooling after audit rather than inventing calendar deadlines.

### 11.1 First actionable work package

1. Read `VISION.md`, `DESIGN.md`, this companion and the actual `.planning` history; record commit, local differences and unresolved contradictions.
2. Inventory the current engine, renderer, sampler, map format, JNI boundaries and tests by file/line. Reproduce baseline outputs and capture fixed seeds, timing, memory and failures. No algorithm rewrite yet.
3. Agree on a minimal immutable reference fixture schema with elevation, uplift, bedrock, sediment, runoff, drainage and water surfaces. Preserve original stage outputs.
4. Research and propose the coupled coordinator and a bounded reference operator. Implement an isolated prototype only after review, with tests written first. Export time checkpoints to current layer formats where feasible.
5. In parallel, propose Studio rendering options and run small identical-input prototypes: atlas → regional flyover → exact voxel walk. Measure actual numbers, demonstrate parity and recommend an engine.
6. Establish training manifest and experiment configuration; train only after the teacher is validated and a specific bottleneck or fidelity objective exists. Report negative results as useful evidence.
7. Review visuals and metrics together. Approve or revise before scaling, replacing production backends or adding new model families.

## 12. Risks and decisions requiring owner review

| Risk | Decision / mitigation |
|---|---|
| AI reproduces flawed teacher | Independent numerical and observational validation, held-out scenarios, no training on analytical preview as truth |
| AI slower on consumer CPUs | Benchmark complete workflow; deterministic or offline-only route |
| Long rollout drifts | Multi-step training/testing, bounded flux proposals, conservative fallback |
| Nondeterministic inference | Separate reference profile; pin artifacts and prove neural generation contract before release |
| World boundaries create discontinuities | Finite parent planning, canonical interfaces, two-order/restart tests |
| Viewer becomes a second generator | One sampling authority, parity tests, render-only caches |
| Viewer project grows into full game engine | Restrict to exploration, visualization and diagnostics; use a proven engine if bakeoff supports it |
| Unrealistic feature density or vertical relief | Artistic presets, traversal fixtures, blind reviews and scale experiments |
| Compatibility failures | Explicit versioned adapters, ordinary Minecraft contracts, fallback and pinned modpack tests |
| Dataset/model licensing and compute | Manifest, limited pilot downloads, license review and owner approval before large spend |

Open decisions: target game height and physical-to-block scale; regional dimensions and planning horizon; artist presets; preferred renderer after prototype; latency/disk/RAM targets; first AI operator objective; which trained models may ship; exact runtime determinism contract; specific mod versions. No model was trained, renderer benchmarked, or repository code changed for this document. The architectural diagrams and interfaces are hypotheses pending the audit.

## 13. Primary references and implementation leads

Current framework and renderer references checked 2026-12-10. Scientific and data leads are carried from revision 0.3; verify precise versions, claims, applicability and licensing during M0. A linked project is not an endorsed dependency.

- [Existing Tethys README](https://github.com/MuiGoku123432/Tethys/blob/main/README.md), [workspace](https://github.com/MuiGoku123432/Tethys/blob/main/Cargo.toml), [viewer manifest](https://github.com/MuiGoku123432/Tethys/blob/main/tethys-viewer/Cargo.toml).
- [NVIDIA PhysicsNeMo overview](https://docs.nvidia.com/physicsnemo/latest/overview.html), [model architecture selection](https://docs.nvidia.com/physicsnemo/26.11/user-guide/model_architectures.html), [MeshGraphNet tutorial](https://docs.nvidia.com/physicsnemo/latest/user-guide/model_architecture/meshgraphnet.html), [source and examples](https://github.com/NVIDIA/physicsnemo).
- [FastScapelib](https://fastscapelib.readthedocs.io/en/latest/), [LaMEM/FastScape coupling](https://unimainzgeo.github.io/LaMEM/dev/man/FastScape/), [ASPECT](https://aspect.geodynamics.org/), [coupled deformation/precipitation/erosion research](https://doi.org/10.1038/s41467-024-54690-4).
- [goSPL](https://gospl.readthedocs.io/en/latest/), [Badlands](https://badlands.readthedocs.io/en/latest/), [pyDeltaRCM](https://deltarcm.org/pyDeltaRCM/).
- [Dendry](https://doi.org/10.1145/3306131.3317020), [Terrain Amplification using Multi-Scale Erosion](https://h-schott.github.io/p/mserosion/), [Terrain Diffusion](https://github.com/xandergos/terrain-diffusion).
- [Losasso & Hoppe, Geometry clipmaps (2004)](https://hhoppe.com/proj/geomclipmap/), [GPU-based clipmaps (2005)](https://developer.nvidia.com/gpugems/gpugems2/part-i-geometric-complexity/chapter-2-terrain-rendering-using-gpu-based-geometry), [Bevy](https://bevy.org/), [Voxel Tools overview](https://voxel-tools.readthedocs.io/en/latest/overview/), [VoxelLodTerrain limitations](https://voxel-tools.readthedocs.io/en/latest/api/VoxelLodTerrain/).
- [USGS 3DEP](https://www.usgs.gov/3d-elevation-program), [NOAA Digital Coast](https://coast.noaa.gov/dataviewer/), [GEBCO](https://www.gebco.net/data-products/gridded-bathymetry-data), [HydroSHEDS](https://www.hydrosheds.org/products), [EarthByte](https://www.earthbyte.org/resources-page/), [GPlates](https://www.gplates.org/), [ERA5](https://climate.copernicus.eu/climate-reanalysis), [Global Mangrove Watch](https://www.globalmangrovewatch.org/), [GLIMS](https://nsidc.org/data/glims/data).
- [Regions Unexplored](https://modrinth.com/mod/regions-unexplored?version=1.21.1), [Streams Reflowing](https://modrinth.com/project/streams-reflowing), [TerraBlender](https://modrinth.com/mod/TerraBlender).

---

**Design principle:** The numerical engine establishes the world, AI helps it evolve or refine more effectively, artistic direction makes it worth exploring, and Studio makes the result observable before it ever reaches Minecraft.
