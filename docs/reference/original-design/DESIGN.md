# Tethys — Hybrid Geological Engine

**Technical design and migration proposal**  
*Coupled geological evolution · Scientific ML · Art-directed Minecraft geography*

| Version | Status | Date |
|---|---|---|
| 0.3 | Proposed architecture / research plan | 2026-12-10 |

Companion: [Product Vision](VISION.md). This design is a hypothesis-driven engineering proposal, not an approved implementation specification. Existing repository observations are distinguished from proposed changes. No existing repository files have been modified.

Revision 0.2 extends the 0.1 proposal with hierarchical infinite regions, island and coastal morphodynamics, multi-hotspot volcanism, an Americas analogue corpus, physical water rendering/gameplay contracts and compatibility-first biome integration. Revision 0.3 adds explicit terminal-basin water and dissolved-mineral budgets, evaporites, and inland salinity validation. Unvalidated interfaces below are proposed, not current APIs.

## 1. Executive decision

Retain Tethys's Rust engine and the existing world/continent, viewer, CLI, cache and JNI infrastructure. Introduce a second, versioned simulation backend that evolves persistent crust and surface state together, and migrate toward a hierarchy of finite geological regions in an effectively infinite multi-continent world. Preserve the legacy independent-continent path for comparison and existing saves. Build numerical reference operators before training neural surrogates. Use NVIDIA PhysicsNeMo as the offline training framework, not as the Minecraft runtime or as an assumed pretrained tectonics engine. Add a separate, topology-aware artistic interpretation and regional refinement pipeline.

The first milestone is a coherent mountain-to-coast watershed with actual descending water reaches and lake outlets that evolves in response to changing uplift, runoff and erodibility, can be inspected through the viewer, and can be compared to the current engine. Full mantle simulation and diffusion-based refinement are deliberately later research tracks.

## 2. Baseline: what exists today

The private Tethys repository's `main` README (blob `87103692c8f3a85b1420a617cd7763e0ab7264a3`), root `Cargo.toml` (blob `0fef0b891b5d9ab06765885f0a5494a136851930`) and engine source directory listing were inspected on 2026-12-10. These are documentation and structural observations, not a completed code audit or independently reproduced test run.

| Existing baseline | Proposed disposition |
|---|---|
| Endless ocean containing independently simulated finite continents | Preserve as legacy; replace the one-continent/one-domain assumption incrementally with shared regional boundary contracts. |
| `tectonics -> crust -> uplift -> relief -> erosion_preview` | Preserve as legacy backend; introduce coupled backend rather than insert a final erosion-only pass. |
| Rigid kinematic plate histories; crust thickness, age, grain and boundary information | Reuse as forcing and initialization; assess the existing rule-based crust response before replacing it. |
| `erosion_preview` is analytical and explicitly not the planned real erosion stage | Keep as diagnostic and baseline, never as training truth. |
| `tethys-engine`, `tethys-render`, `tethys-cli`, `tethys-viewer`, `tethys-jni`, `tethys-mod` | Retain public contracts; add internal modules or crates only when justified. |
| `.tmap` layers, `tethys generate`, `render`, `report`, `check-determinism`, `manifest`, `serve` | Extend for new fields, checkpoints, comparisons, metrics and model provenance. |
| Shared column function, Java 21 / NeoForge 1.21.1, one JNI call per chunk | Keep the chunk boundary and use it as an integration contract. |
| `world.pin` and cross-platform determinism CI, according to README | Extend pinning; do not silently alter old worlds or weaken cross-platform guarantees. |
| README default 50 m/block, 8-block cells (400 m); current documented height to Y=1024 | Re-evaluate through scale experiments. Earlier discussions of 5 m/block and Y=-512..2031 are alternatives, not current facts. |

Repository: [README](https://github.com/MuiGoku123432/Tethys/blob/main/README.md), [workspace](https://github.com/MuiGoku123432/Tethys/blob/main/Cargo.toml), [engine](https://github.com/MuiGoku123432/Tethys/tree/main/tethys-engine/src). Before code changes, inspect `.planning`, actual stage implementations, branch/local differences, tests, licensing and performance. The owner may have unpushed work that is not reflected here.

## 3. Architecture and authority boundaries

```mermaid
flowchart TD
  S[World seed and versioned configuration] --> P[Hierarchical world planner and shared regional boundaries]
  P --> C[Coupled evolution coordinator]
  C --> T[Tectonic, plume and deformation operators]
  C --> W[Climate and hydrology operators]
  C --> E[Erosion, transport and deposition]
  C --> I[Flexure, loading and rebound]
  C --> O[Marine, coastal and cryosphere operators]
  O --> V
  T --> V[Conservative state commit and validation]
  W --> V
  E --> V
  I --> V
  N[Optional neural surrogates] -. selected operator .-> C
  V -->|next geological step| C
  V -->|final snapshot| G[Geography graph and geological fields]
  G --> A[Artistic scale transform]
  A --> R[Regional refinement and hydrologic reconciliation]
  R --> B[Immutable generation cache]
  B --> J[Shared column and chunk sampler]
  J --> M[NeoForge Minecraft]
  B --> X[Climate and hydrology query API]
  X --> M
  X --> K[Optional biome, water and LOD adapters]
  B --> U[CLI and viewer]
  D[Offline reference simulations and PhysicsNeMo training] --> N
```

### Ownership and responsibilities

| Layer | Owns | Must not do |
|---|---|---|
| World/region planner | Seed, region/plate identity, shared boundary contracts and initial conditions | Generate independent chunk histories or equate continents with compute tiles. |
| Coupled coordinator | Simulation clock, ordered execution, adaptive steps, checkpoints | Let a neural model mutate shared state directly. |
| Reference physics | Deterministic state deltas and fluxes | Depend on Python, CUDA or viewer UI. |
| Neural backend | Bounded candidate operator output with diagnostics | Author topology, bypass conservation or modify saves implicitly. |
| Geography/scale | World-to-playable mapping, retained graph anchors and feature envelopes | Apply uncontrolled heightmap distortion. |
| Regional refinement | Local relief, channels and rock exposures consistent with coarse constraints | Override continent-scale water destinations or create tile seams. |
| Minecraft adapter | Blocks, climate queries, flow representation, water levels and compatibility adapters | Re-run geological history per chunk or allow another generator to overwrite authoritative drainage. |

Start as modules in `tethys-engine` (for example `evolution`, `surface`, `geography`, `refinement`) plus a standalone `research/` training directory. Extract `tethys-neural` only if dependency isolation demands a separate crate. Existing `tethys-render` and `tethys-viewer` should consume the same layer registry rather than create duplicate world state.

### Infinite regional architecture and boundary protocol

The product is effectively infinite within Minecraft's world limits; the simulation is not an infinite PDE domain. Compare three designs during M0: independent continents (legacy control), finite multi-landmass super-regions separated by deep ocean (first migration), and shared hierarchical regions supporting land/plate/water continuity across borders (target). Prefer the simplest variant that satisfies exploration and consistency. A finite planet is an optional future profile, not a prerequisite.

| Scale | Representation and responsibility |
|---|---|
| L0: world scaffold | Coordinate-addressable seeded plate provinces, motion/event schedule, plume IDs, climate forcing and broad ocean/land propensity. Shared across regions; no mandatory global allocation. |
| L1: geological macroregion | Finite coarse domain containing several landmasses, archipelagos and surrounding ocean floor; persistent tectonic, crust, basin and sediment state. |
| L2: watershed/coastal region | Refined terrain and coupled surface/ocean processes, conditioned by parent state and upstream contributions. |
| L3: local synthesis tile | Bounded refinement of drainage, cliffs, shores, rock strata, habitat and volumetric details; authoritative shared edge anchors. |
| L4: chunks | Immutable sampled block geometry, biomes, water surfaces and flow metadata. |

Canonical region IDs, global coordinate keys and independent random streams prevent generation-order effects. The same boundary/event identity must be obtainable from either side, without requiring the other region to have already generated. For the first migration use a bounded macroregion with explicit ocean outlets and multiple landmasses. For land-crossing boundaries, precompute the coarse directed drainage graph over a bounded parent catchment (or super-region), then allocate outlet/inlet IDs, water and sediment fluxes, channel profiles, lithology/fault traces and sea-level datum. Use a single canonical owner for shared interfaces, deterministic halos and a stable crop rule. For marine transport, exchange signed fluxes through the same boundary contract; a deep-ocean terminal sink is an explicitly accounted approximation.

Do not claim that overlap alone solves global hydrology. If a catchment or plate interaction exceeds the current planning horizon, resolve it at the parent level with a bounded approximation or expand a finite dependency domain before publication. Dependency traversal must terminate; avoid recursive generation of neighbors. Finalized borders cannot change when new regions are visited. Cache keys include parent and boundary hashes, and a two-region seam test must compare both visitation orders, restart behavior and parallel execution. Long-range currents, mantle dynamics and global conservation are approximated by shared forcing; exact planet-wide physics is not promised.

## 4. Simulation data model

The simulation coordinate space uses metres, years, explicit physical units and a declared projection/domain. Minecraft block coordinates are a separate representation. Timestep units, raster registration, cell areas, boundary conditions and missing-data conventions belong in the schema, not in undocumented constants.

| State family | Minimum fields / representation |
|---|---|
| Domain | Region/parent IDs, world seed, cell size/area, origin, domain mask, shared interface IDs and fluxes, ocean boundary, simulation time. |
| Crust | Plate ID, crust type/age/thickness, density or composition class, thermal proxy, accumulated strain, structural orientation, fault/event references. |
| Surface | Bedrock elevation, sediment thickness and density, surface elevation derived from them, rock erodibility and exposure, shoreline status. |
| Forcing | Horizontal and vertical displacement or velocities, runoff/precipitation, temperature, sea level, wind direction, rock strength parameters. |
| Hydrology | Flow receivers, discharge, drainage area, basin IDs, lake water level and outlet, ocean outlets, selected channel graph and reach IDs. |
| Inland lake chemistry | Basin hypsometry, water volume, level and wetted area, inflow and evaporation, groundwater exchange, spill flux, dissolved-solute mass, salinity, precipitated evaporite inventory and seasonal exposure. |
| Sediment | Bedrock erosion, entrainment, transport flux, deposited volume/mass by material class, export to marine sink, source/target provenance. |
| Interior/magmatism | Persistent hotspot/plume IDs, location/drift, age, thermal anomaly, melt flux, intrusive/extrusive partition, volcanic material and subsidence history. |
| Marine/coastal | Bathymetry, tidal range/exposure, wave direction/energy, salinity proxy, sediment class, coastal transport flux, shoreline and wetland/reef accretion. |
| Gameplay water | Reach ID and direction, bed and water surface elevations, width/depth, discharge/velocity proxy, lake/outlet IDs, cascade/drop markers, tidal or still-water classification. |
| Habitat | Temperature, moisture, inundation duration, substrate, salinity, wave exposure, elevation and ecological suitability; not hard-coded biome IDs. |
| Geology history | Tectonic events, deposition ages, simplified stratigraphic packages, erosion/exhumation records; sparse rather than dense 3D voxels. |
| Output and diagnostics | Metrics, field provenance, applied solver/model, accepted/rejected step, residuals and checkpoint identity. |

Use structure-of-arrays raster fields with typed identifiers and unit declarations; sparse graphs for channels and faults; compact sediment packages instead of storing every rock voxel. Derive cached fields from authoritative values (e.g. surface = bedrock + sediment thickness, with consistent datums). Track transport of sediment mass separately from thickness, including porosity/density if enabled. Invalid or non-finite fields are rejected before commit.

## 5. Coupled geological evolution

### 5.1 Fidelity strategy

- **F0 — existing:** prescribed rigid plates and heuristic crust/relief fields. This is a usable baseline but not the target physical model.
- **F1 — MVP:** time-resolved prescribed plate kinematics plus reduced-order crustal deformation, flexure/isostasy and evolving surface processes. Physical causality matters more than solving the full mantle.
- **F2 — research:** regional thermomechanical reference simulations (LaMEM/ASPECT) and calibrated numerical or neural deformation operators; compare against F1.
- **F3 — long-term:** dynamic mantle/lithosphere experiments if they measurably improve gameplay or geology. No commitment to emergent planet-scale plate motion on consumer hardware.

At F1, plate velocities and tectonic episodes are prescribed. Crust thickness and material fields respond to convergence, extension, shear, subduction and accretion. Uplift should emerge from the chosen reduced-order mechanical response rather than a static wall stamped onto a boundary. Collision and arc systems need distinct spatial footprints; foreland flexure, broad thickening, evolving fold-thrust wedges and basins must be explicitly tested. Retain persistent fields as material is advected, rather than resetting the surface each step.

### 5.2 Surface evolution equations

A conceptual bedrock/surface elevation balance is:

```
∂h/∂t + v_h · ∇h = U - E_f - E_g + D_h + A_s
E_f ≈ K Q^m S^n
```

`h` is surface elevation; `v_h` horizontal velocity; `U` vertical rock displacement rate including any explicitly modeled rebound; `E_f` fluvial incision; `E_g` glacial erosion; `D_h` a signed hillslope transport divergence; `A_s` deposition. This is a simplified elevation statement, not the final solver: separate bedrock and sediment updates, use conservative flux form where appropriate, define consistent units for `K`, and avoid double counting material transfer and isostasy. `Q` is discharge and `S` channel slope; alternative drainage-area parameterizations are allowed only with calibrated coefficients.

A river can cut into uplifted rock while the surrounding surface rises. If incision lags uplift, drainage can reorganize, pond or divert. Persistent topography, erodibility, discharge and changing outlets are necessary; never force all old river paths to remain. The Grand Canyon is an inspiration for drainage integration and incision, not a claim that one mechanism explains its entire history.

### 5.3 Coordinator algorithm

```text
initialize persistent state and geological event schedule
while time < end_time:
    choose dt from stability, forcing changes and error controls
    snapshot authoritative state
    compute plate motion and crustal displacement
    conservatively remap surface/material state under horizontal motion
    apply vertical forcing and update relative sea level
    refresh climate/runoff when required by topography or forcing changes
    subcycle surface evolution until dt elapsed:
        update drainage, lake outlets and discharge on current topography
        solve incision, hillslope flux, sediment transport and deposition
        update bedrock/sediment and enforce valid sink/flux boundaries
    update loading/flexural response and account for rebound once
    validate state and mass budgets; reject/retry with smaller dt if needed
    commit state, advance time and write scheduled diagnostics/checkpoint
finalize geography graph and geological field snapshot
```

Operator splitting is a starting choice, not a guarantee of sufficient coupling. Use convergence tests and compare different split orders or predictor/corrector iterations when feedback is strong. Geological macrosteps might be tens to hundreds of thousands of years in early experiments, with adaptive surface substeps; actual values depend on stability, rates and grid resolution. Update routing when topography changes enough to affect receivers; initially recompute each surface substep for correctness before optimizing. Checkpoint at event boundaries and configurable intervals. A checkpoint permits replay; it does not imply storing every timestep.

### 5.4 Hydrology and sediment

Use a lake-aware drainage algorithm (priority flood / depression hierarchy and deterministic flow routing) with explicit ocean, endorheic and spillway sinks. Do not fill every natural basin away. Accumulate runoff across the entire drainage domain in a stable order. Use a directed graph for upland flow; allow coastal distributaries via a dedicated multi-receiver mass-conserving representation rather than imposing a single-receiver tree at the delta. Preserve major graph IDs where feasible, but allow capture, rerouting and basin merging. Floodplains and channels have width and depth functions conditioned on discharge, gradient and material; apply minimum playable sizes only at the interpretation layer.

Separate sediment supply, transport capacity, storage and export. A source-to-sink balance must cover hillslope and channel movement, marine deposition, material leaving the domain and numerical error. In F1 use simplified bedrock/sediment eroders and transport limits, benchmark against established algorithms, and add compaction and stratigraphic detail later. A map of elevation alone is insufficient.

#### 5.4.1 Terminal basins, saline lakes and evaporites (revision 0.3)

Closed drainage is a persistent geological outcome, not a routing error. Preserve the depression hierarchy, spill saddles and catchment IDs under uplift, subsidence, erosion, deposition and climate change. An inland terminal basin can contain a permanent lake, intermittent playa, several connected lakes, or no standing water. Do not assume that absence of a surface outlet implies salinity: groundwater export and solute supply also matter.

Use a conservative reduced-order basin water/solute model before considering neural surrogates. For each basin, maintain a monotone hypsometric relationship between elevation, wetted area A(h), and volume V(h). At a hydrological substep, solve:

```text
 dV/dt = Qin + P*A(h) + G_in - E*A(h) - G_out - Qspill
 dM/dt = Jweathering + Jin + Jground_in - C*(G_out + Qspill)
         - Jprecipitate + Jredissolve
 C = M/V   (when V > minimum wet volume)
```

V is water volume (m³), M is dissolved-solute mass (kg), P and E are lake-surface precipitation and evaporation rates (m/time), Q and G are water fluxes (m³/time), J terms are solute fluxes (kg/time), and C is bulk solute concentration (kg/m³). Qin excludes direct lake precipitation; upstream solutes and local weathering must be counted without double counting. Evaporation removes water but not dissolved salt. Use bounded fluxes, adaptive substeps or implicit integration as required; prevent negative water or mineral inventories. A first well-mixed single-solute approximation is sufficient for fresh/brackish/saline transitions. At near-dry conditions, retain residual solute in a documented solid reservoir rather than divide by zero. Saturation-dependent precipitation and later dissolution transfer mass between dissolved and solid inventories. More detailed carbonate, gypsum and halite chemistry, groundwater-fed tufa or microbial color are optional later research, not guaranteed by bulk salinity.

- **Water and climate:** derive runoff, evaporation and groundwater proxies from basin climate, lithology and permeability; integrate wet/dry climate episodes and allow seasonal inundation as a separate exposure envelope. Never require full geological water volumes to be simulated per game tick.
- **Geology and geomorphology:** tectonic extension, subsidence, volcanism or drainage capture may create or reorganize basins. Track shoreline retreat, exposed playa, sediment/evaporite accumulation, ancient highstands and spillway incision where supported by the reference solver. A wet interval may reconnect a terminal basin to the ocean or another basin.
- **Artistic geography:** preserve basin capacity, outlet relationships, shoreline relief and distinct freshwater tributaries during compression. Recompute the transformed hydrological geometry; distinguish physical source-state volumes from gameplay-space approximations.
- **Minecraft representation:** expose water-body ID, freshwater/brackish/saline class, mineral substrate, wet/dry exposure, and habitat suitability through versioned query contracts. Use vanilla water and appropriate existing blocks as fallback; optional datapacks/mods may provide salt crusts, brines, specialized vegetation or appearance. No mandatory custom fluid, chemistry survival mechanic or live lake-level change is required. An inland saline lake is not automatically an ocean biome or tidal salt marsh.
- **AI:** include lake water balance, dissolved mass, salinity and sediment/evaporite fields in coupled landscape evolution training scenarios if the reference model supports them. Keep basin accounting, spill events and conservation deterministic. Train a specialized surrogate only if profiling or validation justifies it; no seventh neural model is required for initial support.
- **Data and analogues:** Utah Great Salt Lake / Bonneville, Death Valley playas, Mono Lake, and Bolivian Altiplano salars. Use USGS 3DEP and Landsat for elevation and shoreline-change observations, ERA5 for climate forcing, published lake-stage, discharge and salinity time series where available, and synthetic wet/dry and spillover scenarios for training. Check observational coverage, licenses and resolution before ingestion. Remote-sensing color is not direct salinity or mineral chemistry ground truth.

Reference starting points: [Utah Geological Survey — Great Salt Lake and Lake Bonneville](https://geology.utah.gov/popular/great-salt-lake/), [USGS — Great Salt Lake Earthshots](https://eros.usgs.gov/earthshots/great-salt-lake-utah), [USGS — Great Salt Lake, Utah](https://www.usgs.gov/publications/great-salt-lake-utah). These support the basic terminal-lake and evaporative concentration mechanisms; the proposed numerical contract and tolerances remain to be implemented and validated.

### 5.5 Climate, glaciation and coast

Start with latitude/temperature proxies, elevation lapse rates and simplified orographic moisture transport. Iterate with evolving topography and runoff; add seasonal/glacial history only when the core is stable. Treat glaciers as a separate flux/erosion operator with accumulation/ablation and elevation dependence, not a decorative valley noise filter.

At coasts, represent sea-level history, shelf geometry, marine sediment transport, wave-energy proxy and tidal exposure. Incrementally support: river-mouth deposition and distributaries; drowned valleys and estuarine geometry; low-gradient marsh suitability (inundation/salinity proxy, shelter, sediment supply); wave-driven barrier systems; glacially carved fjords. Distinguish geological formation from ecological suitability. Wave and tidal proxies need not be full ocean CFD. Do not label a feature as physically simulated before its governing process is implemented.

### 5.6 Island formation, plumes and magmatism

Land emerges wherever a physical surface rises above relative sea level; islands are not a separate noise mask. Multiple persistent seed-derived thermal anomalies can coexist and drift. At F1 prescribe anomaly trajectories and lifetimes independently of plate edges. Advect crust through the anomaly field, estimate melting from anomaly strength, lithospheric age/thickness and setting; conserve added volcanic material and distinguish broad uplift, intrusion and surface deposition. Erosion, flexure, thermal subsidence and sea-level change act on the growing edifice concurrently. Subduction magmatism uses slab geometry and convergence proxies, distinct from intraplate plumes. Do not imply a full mantle convection solution. Higher fidelity reference runs and learned melt/deformation operators are optional research.

| Origin | Process / validation |
|---|---|
| Hotspot chains | Plate moves past long-lived anomaly; age progression, edifice growth and subsidence tested (Hawaii analogue). |
| Continental hotspot | Distributed volcanic deposits, thermal uplift, caldera-scale collapse as a later reduced-order process, basalt provinces and rerouted drainage (Yellowstone / Columbia Plateau). |
| Oceanic arc | Subduction produces curved volcanic belt, trench and possible back-arc extension (Aleutians / Central America). |
| Rift fragments | Crust thins and separates, producing land fragments and intervening basins; avoid arbitrary island masks. |
| Drowned or glacial archipelagos | Erosion and relative sea-level history separate valleys and ridges into fjords, channels and islands. |
| Sedimentary and carbonate islands | Coastal sediment transport or reef accretion builds emergent islands, with accommodation and supply budgets. |

Island frequency, ocean crossing distances and volcanic intensity may be artistically tuned by changing geological prior distributions and playable scale. Preserve ordinary ocean and geographical contrast rather than filling every sea with islands.

### 5.7 Marine and coastal evolution

Add a conservative coastal/marine operator to the shared geological clock. Supply river discharge and grain-class sediment at river mouths; track storage, reworking and export along the coast. Use effective wave/tide/current forcing rather than second-by-second ocean CFD. Update relative sea level with eustatic history, loading, uplift/subsidence and deposition. Distinguish tidal flow (reversible) from the inland downstream graph. A reduced-order shoreline transport and deposition model is the first step; pyDeltaRCM, goSPL and Badlands are research references, not required dependencies.

| Feature family | Required mechanisms and acceptance evidence |
|---|---|
| Deltas | Sediment supply versus accommodation and marine export; distributary bifurcation/avulsion. Water and sediment partitions sum to input within tolerance. |
| Estuaries and lagoons | Drowned valleys or barriers/reef rims with restricted openings, salinity/inundation proxies and connected water surfaces. |
| Coastal plains, beaches and barriers | Low-gradient depositional surfaces; mobile sediment, wave exposure, longshore transport and overwash proxies. Landforms must respond to changed forcing. |
| Salt marsh and mangrove | Habitat suitability from inundation, shelter, substrate, salinity and temperature; optionally accretion feedback. Warm sheltered brackish/saline intertidal areas can support mangroves; temperate analogues may support marsh instead. |
| Fjords and glacial lakes | Ice accumulation/flow and overdeepened valleys, sills, hanging tributaries, marine inundation. No random coastline cuts labeled fjords. |
| PNW rocky coast | Uplift/subsidence, resistant and weak rock units, structural weaknesses, wave exposure, slope retreat and landslide sediment. Distinguish rocky headlands, bays, platforms, cliffs and beaches. |
| Atolls/reefs | Shallow warm-water carbonate growth, subsidence and marine exposure; keep later-stage and optional. |

Sea arches, stacks with undercut geometry, sea caves and overhangs require local volumetric representation. The 2.5D simulation supplies rock strength, fracture orientation, shoreline exposure and cliff geometry; a bounded implicit-density/SDF refinement generates local 3D geometry and checks stability and connectivity. Do not pretend an elevation raster can represent overhangs. Mangrove vegetation and biome assignment are downstream of habitat calculation; ecological feedback can modify sediment trapping only in an explicitly versioned later process.

## 6. NVIDIA PhysicsNeMo integration

PhysicsNeMo is a PyTorch-based scientific ML framework with reusable FNO, graph and diffusion architectures and training recipes [1–3]. It is not a ready-made tectonics simulator. The initial implementation uses custom weights trained on known reference operators; pretrained terrain-specific geology weights have not been identified or validated for this project.

### 6.1 Model selection and priority

| Candidate | Inputs → outputs | Gate / priority |
|---|---|---|
| Surface-evolution FNO | Gridded bedrock, sediment, runoff, erodibility, uplift, dt and boundaries → candidate erosion/deposition or flux corrections | First AI experiment; compare with simple U-Net and implicit numerical solver. |
| PINO-style surface model | Same fields plus differentiable governing residuals | Add only if it improves generalization/long rollouts; physics loss does not guarantee conservation. |
| Regional deformation model | Crust, forcing, structural/material fields and boundary context → displacement/stress proxies | Later; compare FNO for grids and MeshGraphNet for unstructured meshes. |
| Orographic model | Terrain, moisture, wind and temperature → precipitation field | Optional if deterministic climate approximation is inadequate or slow. |
| Mantle surrogate | Interior material/temperature and boundary state → flow or stress fields | Research only, after regional validation; not needed to ship. |
| Coastal morphodynamics operator | Terrain/bathymetry, river sediment/discharge, waves/tides, relative sea level, sediment class → conservative candidate transport/deposition fluxes | Second AI pilot after deterministic coastal baseline. |
| Glacier operator | Topography, temperature, snowfall, ice thickness → ice flux or erosion | Optional later climate/cryosphere family. |
| Plume/melt operator | Thermal anomaly, crust type/thickness, plate velocity, time → melt or uplift response | Advanced geodynamics research; not a separate required model. |
| Conditional diffusion | Coarse terrain plus graph/rock/scale masks → regional detail residual | Separate visual refinement track, not a time integrator. |

### 6.2 Operator contract

The neural backend predicts a proposed change, not an authoritative world state. Prefer conservative fluxes or residual corrections over unconstrained absolute heights. For an erosion experiment, preserve deterministic flow accumulation and topology; use the model to approximate a costly erosion or transport operation only. Provide upstream discharge and boundary context to avoid teaching a local patch to invent its upstream basin.

```rust
// Illustrative interface; adapt to repository types after source audit.
trait EvolutionOperator {
    fn identity(&self) -> OperatorIdentity;
    fn propose(&self, state: &StateView, forcing: &Forcing,
               dt_years: f64) -> Result<Proposal, OperatorError>;
}
// Coordinator validates/conservatively applies Proposal; operator cannot commit.
// Proposal: bounded fields, interface fluxes, diagnostics, model provenance.
```

Rejection triggers include nonfinite values, out-of-domain forcing, out-of-distribution indicators, invalid boundary flux, implausible displacement, unacceptable residual or correction magnitude, and unsupported input schema. Fall back to a deterministic operator before commit or retry a smaller timestep. Backend choice and any permitted fallback policy are part of the generation profile. Uncertainty scores are not a substitute for checks.

### 6.3 Training data and experiments

1. Implement and validate a deterministic toy surface-evolution solver; reproduce simple analytic and numerical cases.
2. Produce reference trajectories from Tethys and independent scientific codes where licensing permits. FastScape/Fastscapelib can supply efficient surface-process reference behavior [4–5]; LaMEM and ASPECT are candidates for regional deformation [6–8]. Do not train exclusively on the current analytical preview.
3. Sample entire scenario families (different convergence, uplift, rock strength, runoff, sea level, timestep, initial relief, boundaries). Record solver versions, parameters, grid spacing, units, random seed and provenance. Keep actual reference trajectories and their validation reports.
4. Extract 128×128 or 256×256 regional patches as a starting experiment, with halos, boundary masks, external basin inflow and multiscale context. Larger or whole-domain cases test long-range coupling. Split train/validation/test by complete trajectory and scenario/seed before patch extraction; prevent neighboring patches and successive steps leaking across splits.
5. Train a compact FNO first; compare to persistence, simple convolutional baseline and optimized Rust. Normalize channels from training-only statistics; preserve dimensional scaling. Combine field error, flux/residual errors and multi-step rollout losses. Weight rare coastal/river regions where appropriate without hiding global errors.
6. Evaluate one-step and long-run error, spatial spectra, elevation/slope distributions, river network connectivity, sediment budgets, sensitivity to changed forcing, seam behavior, and wall-clock cost including data movement and validation. Repeat on held-out regimes, resolutions and extreme cases. Escalate to independent reference data rather than mistaking reproduction of our own biases for geological truth.
7. Publish a model card, data manifest, evaluation report and portable artifact only after passing the gates. Use semantic schema/model version, hash, training code revision, normalization, supported ranges, runtime/operator requirements and license provenance.

A pilot dataset could begin with tens of diverse trajectories and a few hundred to a few thousand patches; expand based on learning curves and diversity, not a fixed target. Training times and acceleration are unknown until measured. Large high-fidelity 3D runs may require external compute; no large training spend is authorized by this design.

### 6.3.1 Model families, data sourcing and Americas corpus

Plan for up to six *families*, not six mandatory trained networks: interior/geodynamics; lithospheric deformation (including magmatism); surface evolution; climate/cryosphere; coastal morphodynamics; local conditional refinement. Start with one erosion surrogate. Add the coast surrogate only after its numerical reference exists. Combine operators when a single trained model is demonstrably better; keep other processes deterministic until a measured bottleneck or fidelity gap justifies ML. A single network should not be asked to infer every landform from a seed.

Separate observational data (spatial morphology and validation), synthetic time trajectories (supervised operator targets), and governing equations/residuals (physical constraints). Real DEMs are snapshots, not millions of years of measured evolution. Reference simulations and observations must not be treated as interchangeable truth.

| Dataset / provider | Fields and proposed use |
|---|---|
| [USGS 3DEP](https://www.usgs.gov/3d-elevation-program), [NOAA Digital Coast](https://coast.noaa.gov/dataviewer/) | Bare-earth elevation, coastal topobathymetry, lidar; PNW cliffs, Alaska valleys, Gulf/Florida marshes and beaches. |
| [GEBCO](https://www.gebco.net/data-products/gridded-bathymetry-data), [Copernicus DEM](https://dataspace.copernicus.eu/explore-data/data-collections/copernicus-contributing-missions/collections-description/COP-DEM) | Coarse global relief, shelves, basins, South American terrain; account for differing surface/bare-earth products. |
| [HydroSHEDS](https://www.hydrosheds.org/products) | Basin boundaries, reach networks and flow-related reference fields; validate graph topology, not historical incision. |
| [EarthByte](https://www.earthbyte.org/resources-page/), [GPlates](https://www.gplates.org/) | Reconstructed plate motions and boundaries, published geological reference fields; uncertain reconstructions are priors, not exact labels. |
| [ERA5](https://climate.copernicus.eu/climate-reanalysis) | Temperature, precipitation and wind climatology for climate forcing/validation. |
| [Global Mangrove Watch](https://www.globalmangrovewatch.org/), [GLIMS](https://nsidc.org/data/glims/data) | Observed mangrove extent and glacier outlines for habitat/cryosphere validation, not causal training targets by themselves. |
| [goSPL](https://gospl.readthedocs.io/en/latest/), [Badlands](https://badlands.readthedocs.io/en/latest/), [pyDeltaRCM](https://deltarcm.org/pyDeltaRCM/) | Synthetic evolution of surface, marine sediment, stratigraphy and river delta processes. Compare applicability, parameters and licenses before use. |

Corpus groups: Alaska/BC/PNW (fjords, temperate rocky coasts); Cascades/Rockies/Sierra Nevada (orogeny and passes); Yellowstone/Columbia Plateau (hotspot and basalt); Colorado Plateau/Basin and Range (incision and rifts); Great Salt Lake/Bonneville, Death Valley, Mono Lake and Bolivian Altiplano (terminal drainage, evaporation, evaporites and variable shorelines); Mississippi/Gulf (deltas and coastal plains); Florida/Caribbean/Central America (mangroves, reefs, islands); Amazon/Guiana (tropical watershed and escarpments); Andes/Atacama/Patagonia (arcs, high plateaus, rain shadows and glaciation). Hold out entire geographic provinces and synthetic scenario families; never put adjacent overlapping patches or steps from the same trajectory in both train and test. Use other continents as additional generalization tests. No map is copied directly into the world generator.

Proposed dataset pipeline: acquisition manifest → source-license review → CRS/vertical datum harmonization and resampling → validity masks and aligned multichannel fields → split by region/trajectory → patch extraction with halos and boundary context → versioned Zarr training shards → training/evaluation/model cards. Preserve raw source metadata (provider, product version, acquisition date, DOI/URL, resolution, license, units, nodata, transformation and checksums). Keep simulation-space and artistic-space datasets separate. Nearshore vertical datum alignment and coarse bathymetry uncertainty are especially important. For 256² cells × 16 total float32 channels, one sample is 4 MiB; 1,000 samples ≈3.9 GiB, 10,000 ≈39 GiB before metadata, extra time slices and compression. These are sizing examples, not training-set requirements. Download small pilot areas first; do not assume redistribution rights for data, derived weights or external solver code.

### 6.4 Hardware and deployment

| Platform | Role |
|---|---|
| RTX 4080 Super (16 GB VRAM) | Main offline CUDA training machine; use pinned Python/PyTorch/PhysicsNeMo environment, compact models, mixed precision only if validated, gradient accumulation and profiling as necessary. |
| M2 Max MacBook (32 GB unified RAM) | Rust development, reference dataset generation, inspection, visualization, small Metal/MPS-compatible experiments; CUDA-specific training operations may not run. |
| CPU-only Minecraft server | Supported reference runtime; inference optional and never requires Python/CUDA or a network call. |

Try export to a portable inference graph and a native Rust-compatible runtime (ONNX Runtime, Burn or another candidate). FNO FFT/complex operations and custom kernels may block standard export; run an export spike early. Options include supported real-valued spectral implementations, a simpler portable model, or offline-only neural preprocessing. No inference library has yet been selected. Measure CPU and GPU end-to-end wall time, memory and startup overhead. A trained model should not be shipped merely because GPU inference is fast in isolation.

## 7. Artistic geography and multiscale refinement

Scientific-space simulation, artistic interpretation and playable geometry are three different representations. Preserve the simulation as an inspectable source; scale is an explicit versioned transform, not a hidden alteration of scientific fields.

### 7.1 Topology-aware transformation

Extract a geography graph containing drainage divides, channel reaches/outlets, basin boundaries, coastline, ridge/saddle anchors, and material/structure regions. Apply an orientation-preserving coordinate warp or feature-aware mapping with bounded distortion. Retain adjacency and drainage destinations, monotonic channel profiles (excluding actual lake water surfaces), minimum widths, usable passes and coastal gradients. Keep an inverse mapping or lookup for geology queries. Recompute slopes, local routing and channel carving in gameplay coordinates, then reconcile shorelines and water surfaces. If a transform produces invalid topology, constrain it or reject it; do not silently accept disconnected rivers.

Physical mass budgets remain in simulation space. Artistic rescaling changes physical volumes, so the playable map must not be represented as an exact conservation solution; local geometric and hydrological consistency are separate acceptance tests.

### 7.2 Regional refinement options

- **Baseline A:** deterministic erosion amplification, inspired by Schott et al. [10], plus Dendry-style local branching and constrained hillslope profiles [9]. Do not claim Dendry alone solves global drainage; bind branches to coarse river anchors.
- **Experimental B:** conditional Terrain Diffusion/InfiniteDiffusion ideas [11]. Use coarse terrain, fixed major drainage, fault orientation, material/strata masks, climate, sediment and glacial history as conditioning. Retraining or architectural changes may be necessary; existing weights are not assumed compatible. Treat output as a bounded high-frequency residual and reproject constraints.
- **Comparison:** same coarse seeds, boundary conditions, viewing distance and gameplay scale; assess both physical metrics and blind visual ranking. Diffusion is optional, never a blocker to delivering physically informed landscapes.

Refinement tiles use a deterministic origin, halo, shared boundary anchor data and a defined crop/stitch rule. The engine should produce identical border geometry independent of visitation order, worker count and neighboring tile cache state. Test diagonal intersections and waterways crossing multiple tiles. Regional hydrology must receive the upstream context rather than operate as isolated local drainage.

## 8. Storage, deterministic execution and Minecraft integration

### 8.1 Reproducibility contract

The existing project advertises byte-identical cross-platform output. Do not assume floating-point GPU or ML inference can satisfy this. A standard CPU numerical profile remains the canonical release path. Experimental ML profiles have explicit immutable identities and may be limited to precomputed, content-addressed terrain artifacts until equivalent determinism is demonstrated. Quantization and fixed reduction order may help but require proof. A runtime fallback cannot silently generate different terrain for the same pinned profile; store the accepted artifacts and backend provenance or refuse mismatched generation. No world may mix two incompatible terrain policies by accident.

Cache key includes seed, continent/region ID, engine and schema versions, stage/operator identity, configuration hash, artistic profile, boundary/parent hashes and model artifact hash (if applicable). Use atomic writes and checksums; support cancellation, concurrent request deduplication, corruption detection and bounded cache retention. Keep save-owned world pins separate from disposable research caches. Existing worlds continue with the original backend and parameters or a user-approved explicit migration to a new world; do not rewrite generated chunks.

### 8.2 Runtime path

`world scaffold → prepare/cached macroregion → prepare/cached watershed/coast region → sample columns/densities, climate and water → one JNI chunk call → NeoForge block generation`.

Heavy preprocessing runs outside the chunk callback using a bounded worker queue with backpressure and progress reporting. Never return provisional terrain that later changes under a player. Prioritize spawn and adjacent regions, prefetch neighboring regions, provide a clear wait/prepare state and a configurable memory/disk budget. LOD integrations should sample the same final representation, not an unrelated heightmap. Minecraft's chosen dimension limits, noise/biome contracts, water placement, structures, caves, world border and compatibility with mods such as biome providers, seasons or river rendering require actual integration tests. A 2.5D geology model does not imply true overhangs/caves: use a later density/voxel layer constrained by surface geology.

### 8.3 Biome, climate and mod compatibility contracts

Tethys should be a terrain/geography authority, not a mandatory closed biome ecosystem. Separate physical climate/habitat from biome registry selection. Export an immutable query API with block/quart coordinates, schema version, normalized temperature/moisture, continentality, erosion/relief class, elevation/depth, local runoff, salinity, tidal exposure, substrate and slope. Keep physical units in the engine and document calibration to Minecraft climate coordinates; never blindly reuse geological erosion rate as vanilla's `erosion` noise parameter. The adapter selects registry biome keys using configurable rules or supported biome-provider hooks and calls standard feature/structure pipelines where possible. Preserve registry reload and save consistency; pin biome mapping/config and report missing required providers. No hard-coded numerical biome IDs, direct dependencies on every biome mod, or silent conversion of missing modded biomes in existing worlds.

Proposed compatibility levels: **native** (vanilla and explicitly supported integrations), **data-driven** (biome registry/tag mappings and documented overrides), **adapter required** (mods that alter biome-source or water/LOD contracts), and **conflicting** (two authoritative terrain or drainage generators). Use optional integration modules with loader/version checks; no mandatory external dependency for core generation. Modded feature placement must respect valid surface/heightmap/water queries and generation ordering. Datapack authors should be able to map habitat classes to biome keys/tags and tune weights without recompiling Rust. Test custom dimensions, vanilla biome fallback, structures, ores, vegetation and carvers separately; a successful launch is not compatibility evidence.

| Target | Integration approach / gate |
|---|---|
| Regions Unexplored (priority) | Verify actual version and registered biome injection path. Its project documentation states 0.6+ uses Lithostitched, older ≤0.5.9 TerraBlender. The 1.21.1 NeoForge 0.6.3 release is a candidate as of 2026-12-10. Prototype climate/habitat mapping and supported hook/datapack bridge; assert biome presence, sensible placement and normal features on dedicated server. |
| Other biome packs (Nature's Spirit, etc.) | Generic registry/tag profiles first; optional provider-specific adapters where needed. Verify versions and dependencies individually. |
| Seasons (e.g. Ecliptic Seasons/Serene Seasons) | Keep long-term climatology immutable for generation; expose seasonal context through supported adapter where available. Seasons may affect gameplay/appearance, not retroactively change terrain or biome identity. |
| Vegetation/structures and other gameplay mods | Use standard registries and generation phases, correct heightmaps, biome tags and spawn checks. Test elevated terrain, coast, submerged geometry and modified dimension bounds. |
| LOD (e.g. Voxy, later others) | Same final cached terrain/density representation; test version/platform compatibility, far-terrain correctness, water elevation and height limits. |
| Other terrain engines | Not assumed compatible in the same dimension; explicit ownership or separate dimensions required. |

### 8.4 Water geometry, currents and Streams Reflowing

Geological hydrology defines topology and long-term discharge; gameplay water requires a second, explicit representation. Store per-reach centerline, downstream neighbor(s), bed elevation, water-surface profile, width/depth, discharge and flow tangent. Determine lake levels from spill elevation or closed-basin water balance; ensure inflows meet the lake surface, outlets start at the proper spillway, and lake interiors remain approximately level. Channel water surfaces descend in the direction of flow; quantize to block steps only after continuous profiles and reconciliation. Preserve significant knickpoints, glacial hanging valleys and resistant rock drops as cascades or waterfalls. On ordinary slopes use smooth stepped channel geometry; avoid water climbing uphill, dangling water, disconnected reaches or universal sea-level water. Delta branches share consistent flow partitions and coastal tides may be represented as habitat/flow proxies rather than moving global sea level.

Provide two separate contracts: `HydrologyQuery` for immutable geological/gameplay water geometry and `FlowPresentation` for implementation-specific currents, particles, boat/entity/item motion and surface behavior. This avoids confusing a visual effect with actual flow. Example proposed interface (not existing API):

```text
water_at(x, z) -> {kind, reach_id, bed_y, surface_y, depth, downstream_vec,
                   discharge_class, velocity_class, lake_id, drop_id}
reach(id) -> {polyline, outlets, inflows, profile, cross_sections, boundary_ids}
```

Standalone baseline: native water placement and explicit falling-water blocks/cascades with safe block updates; where vanilla cannot sustain horizontal currents over source blocks, implement a bounded server-authoritative current layer or supported fluid integration, with client rendering optional. Use reach-based current fields rather than ticking every river block globally. Chunk crossing must preserve flow direction and height; handle player block changes with a documented local policy rather than re-simulating geology. Do not promise full fluid CFD, continuously simulated floods or navigability over every waterfall. Boats/items should actually move with the current where gameplay currents are enabled; calm lake interiors and uphill transport are separate tests.

Streams Reflowing is a strong candidate for the optional `FlowPresentation` adapter. Its published 1.21.1 NeoForge build and project description advertise terrain-following streams, lakes at variable heights, directional river flow and cascading water behavior. Its project also reports incompatibilities with Terrain Diffusion and Tellus; the claim of broad compatibility does not establish Tethys support. Inspect supported extension/config interfaces and licensing, contact the maintainer if a data-provider hook is needed. Disable its independent stream/lake carving where Tethys owns geometry; enable only compatible flow/presentation features. If external reach injection is unavailable, prototype compatible water/biome recognition or implement native current presentation. Do not copy proprietary mod code. No second generator may cut conflicting river paths or fill incompatible lake levels. Test vanilla/Tethys standalone, Streams Reflowing configured flow-only, Regions Unexplored alone, then all three together; pin exact JAR versions in test manifests.

### 8.5 Observability and tooling

Extend the current layer registry, `.tmap` and viewer rather than replacing them. Add simulation-time scrubbing via checkpoints, material/bedrock/sediment layers, drainage graph, discharge, erosion/deposition, uplift and coastal masks; compare baseline and candidate at identical camera, units and seed. Add diagnostics for mass budgets, solver fallbacks, residuals, model hash and runtime. CLI commands below are proposals, not existing interfaces:

```sh
tethys evolution run --seed 42 --profile coupled-reference
tethys evolution report --seed 42 --profile coupled-reference
tethys compare --baseline legacy --candidate coupled-reference --suite fixtures
tethys dataset export --suite reference-v1 --out research/data
```

Store run manifests, metrics JSON, maps, fixed camera captures and benchmark timing records. Provide the existing agent-readable views with the new state fields so automated analysis uses the same evidence as human review.

## 9. Validation and release criteria

Targets below are initial engineering proposals; derive tolerances from grid resolution, numerical precision and measured baseline. Do not misrepresent them as current results.

| Fixture | Required observation |
|---|---|
| Tilted plane with known outlet | All routed runoff reaches the expected outlet; no invalid flow cycles. |
| Depression with known spill | Lake persists and spills at correct saddle; no invented outlet. |
| Uplift versus incision | Changing relative rates changes valley incision and diversion behavior coherently. |
| Arc and collision cases | Broad uplift, characteristic differences, foothills and basin response; no narrow artificial wall dominating the range. |
| Rain shadow | Changing wind direction changes relative moisture and erosion consistently with terrain. |
| Sediment budget | Closed-domain mass accounted for; exported material explicitly measured. Proposed pilot relative residual ≤0.1% of gross mobilized mass where meaningful, with absolute tolerance for near-zero cases. |
| Delta/estuary | Discharge and sediment partitions conserve input; outlets connected; plausible coastal elevation and exposure. |
| Transform/refinement | No disconnected major reaches, boundary seams or invalid channel gradients; pass/shore widths verified in blocks. |
| Neural rollout | Compare errors and constraints over entire held-out trajectory, not just one-step RMSE; zero committed invalid states. |
| Determinism | Existing world pin semantics preserved; reference output hash agreement across supported platforms and visitation orders. |
| Gameplay | Fixed-seed travel and buildability tests, plus blind aesthetic comparisons; confirm actual game and viewer agree. |

Record baselines before optimization. Proposed AI adoption hurdle: demonstrate at least 2× end-to-end speedup of the targeted operator workflow OR a documented quality improvement with acceptable latency, without failing physics constraints, rollout stability or save determinism requirements. This is a go/no-go hypothesis, not a promised acceleration. Track continent preparation time, regional P50/P95 generation time, peak RAM/VRAM, cache size and chunk latency; set hard budgets from measured baseline and player experience. Use a holdout suite that includes both ordinary and unusual landscapes. Never optimize only a favorite seed.

### Additional validation fixtures for revision 0.2

| Fixture | Required checks |
|---|---|
| Multi-landmass regional ocean | More than one landmass, valid independent/cross-region basin outlets, deterministic archipelago generation. |
| Adjacent macroregion boundary | Both generation orders, parallel jobs and cold/warm cache produce identical shared interfaces; no ridge, river or shoreline discontinuity. |
| Hotspot track | Multiple active anomalies, moving plate, age-ordered volcanoes and accounted volcanic addition/subsidence. |
| Americas analogues | Blind held-out morphologies: PNW headlands/cliffs, Alaska fjords, Andes foothills, plateau canyon, Mississippi delta, Caribbean lagoon, Florida mangrove. Compare morphology statistics and screenshots without requiring geographic duplication. |
| Water gameplay | Headwater-to-ocean trek; descending channel surfaces, level lakes at distinct heights, spillways, confluences, waterfalls, actual item/boat current, no leakage or chunk-boundary resets. |
| Mod compatibility | Vanilla, Regions Unexplored + correct library, Streams Reflowing flow-only, combined pack; registry keys, biome placement, structures/features, save/reload, multiplayer and generation-order tests. |
| Terminal-basin water/solute budget | Analytical closed-basin cases conserve water and dissolved plus solid mineral mass; evaporation increases concentration at fixed solute mass; drying leaves deposits; rewetting can dissolve them; groundwater-export case can remain fresh; spillover exports water and solutes without creating artificial outlets. Verify gameplay shoreline and habitat classification across regional boundaries. |
| Coastal habitat | Warm sheltered tidal sediment supports mangrove eligibility; exposed cliff or freezing coast does not. Test changed wave exposure, tide, sediment and climate independently. |

## 10. Incremental migration roadmap

| Milestone | Work | Exit criteria |
|---|---|---|
| M0 — audit and preserve | Record current commit, branch/local changes, stage contracts, fixture seeds, viewer captures and performance. Preserve legacy profile. | Reproducible baseline and approved interfaces; no destructive rewrite. |
| M1 — persistent surface MVP | Implement time/state coordinator, deterministic uplift forcing, lake-aware routing and incision in a small domain. | Mountain-to-coast watershed evolves, passes analytic/routing tests and can be inspected over time. |
| M2 — coupled crust and sediment | Integrate existing kinematics as time-resolved forcing; reduced-order deformation, sediment and flexural feedback. | Arc/collision/uplift cases, closed mass accounting, stable long run, documented limitations. |
| M3 — playable geography | Topology-aware scale transform, deterministic refinement, viewer/game integration and water geometry. | Connected descending reaches, highland lake, outlet and waterfall in game; side-by-side traversal and visual review. |
| M3b — world hierarchy | Multi-landmass macroregion, shared edge contracts, bounded parent dependencies and caching. | Sail between landmasses; cross-region seam, generation order and dependency tests pass. |
| M3c — compatibility vertical slice | Climate/habitat query, data-driven biome mapping and standalone flow; Regions Unexplored and Streams Reflowing adapter experiments. | Version-pinned dedicated-server fixture with correct biome and water behavior; document unsupported modes. |
| M4 — coastal/climate depth | Orographic forcing, plumes/islands, deposition, deltas, estuaries, mangrove/marsh suitability, coastal cliffs; glacial, reef and barrier processes in later slices. | Source-to-sink and coastal tests pass; distinct landscapes appear without hand placement. |
| M4b — inland basin depth | Extend M1 lake routing with explicit water/solute budgets, seasonal exposure, evaporite substrates and habitat; can run in parallel with M4. | Fresh terminal lake, saline lake, playa and reconnecting spillover cases pass mass-balance tests and render correctly; no new mandatory neural model. |
| M5 — PhysicsNeMo pilot | Build dataset pipeline and train one compact erosion surrogate on 4080 Super; portable inference spike. | Independent held-out rollout, profiling, export evaluation, explicit keep/reject decision. Can start after M1 in parallel. |
| M6 — deformation/refinement research | Regional scientific reference simulations, neural deformation prototype and conditional diffusion comparison. | Each experiment independently clears its quality/cost gates or remains optional. |
| M7 — production hardening | Performance, cross-platform reproducibility, caching, mod compatibility, migration and distribution licenses. | Stable pinned release profile; no regressions against reference and gameplay fixtures. |

M1–M3 are the initial critical path; M3b/M3c establish world and integration contracts before broad rollout. M5 is a parallel experiment once the data contract and validated reference exist. M6 can fail without compromising the core product. No release depends on fully dynamic mantle tectonics.

### First implementation vertical slice (for Codex / development agent)

1. Read this design and `VISION.md`, existing `.planning` and repository sources. Produce a short current-state report with file/line references and disagreements before proposing edits.
2. Capture current determinism/report results, seed fixtures and viewer snapshots in a separate artifact directory. Do not change existing world generation defaults.
3. Propose one additive coupled-reference backend behind a feature/profile flag. Keep existing serialization and JNI APIs unchanged unless an explicit versioned extension is needed.
4. Write tests for analytic uplift, a sloping watershed, a spillable depression, and conservative sediment transport before implementing operators. Create a minimal 128×128 or 256×256 synthetic basin and export initial/final and intermediate fields to the existing viewer format.
5. Run numerical comparisons with and without concurrent uplift; show channel incision, drainage and mass accounting. Demonstrate altered behavior when uplift or runoff changes. Record runtime, residuals and known defects.
6. Stop for owner review of the maps and metrics before scaling up, adding models, or changing the production generator. Do not introduce training dependencies into the game runtime.

Suggested review loop for every milestone: research → explicit design and alternatives → minimal prototype → numerical and visual evidence → owner review → revised design → implementation → regression test. Track decisions as ADRs and avoid replacing the current planning system until inspected.

## 11. Risks, decisions and open questions

| Risk / decision | Response |
|---|---|
| Project becomes a research simulator instead of a game | Prioritize playable outcomes and stop at reduced-order fidelity where justified. |
| AI is slower than optimized numerical algorithms | Benchmark complete pipeline; keep deterministic alternative; consider quality-focused refinement instead. |
| Learned drift or broken physics | Multi-step tests, bounded proposals, conservation checks, OOD handling and deterministic fallback policy. |
| Global simulation cost and storage | Finite macroregions, bounded dependency graph, shared boundary contracts, coarse grids, adaptive substeps, sparse histories and tiled caches. Profile before optimizing. |
| Independent regions disagree | Canonical interface ownership, parent catchment graphs, boundary hashes, explicit exchange fluxes and generation-order tests. |
| Water mod conflicts or high tick cost | Single topology authority, standalone fallback, optional versioned presentation adapter, current-field profiling and dedicated-server tests. |
| Biome ecosystem incompatibility | Registry/tag and provider adapters, explicit mapping version, supported compatibility matrix, no unconditional claims. |
| Geographical compression destroys water geometry | Topology-aware mapping, graph anchors and gameplay-space hydrological reconciliation. |
| Insufficient independent training data | Generate controlled reference trajectories, document licensing and domain gaps; do not treat real DEMs as time histories. |
| Licensing conflicts | Repository README identifies all-rights-reserved licensing. Audit reference solvers, linked code, datasets and model weights before redistribution; external reference use does not automatically permit copying/linking. |
| Existing worlds become incompatible | Preserve legacy pins and caches; new profile/new worlds by default; no silent migration. |
| Current branch differs from reviewed README | M0 must inspect actual code and unpushed owner changes; revise this document before implementation. |

**Owner decisions still open:** world height and horizontal scale; exact continent/island size and spacing distribution, macroregion dependency horizon and exploration-time targets; initial coastal scope; optional finite world profile; water presentation and biome provider adapter choice; runtime memory/disk budget; model redistribution policy; final creative presets. Initial choices in this document are intentionally provisional. No external services, model downloads, training runs, source edits or commits were performed as part of this design.

## 12. References and research leads

Primary sources and project documentation consulted 2026-12-10; links are reference material, not claims of compatibility or permission to redistribute.

1. NVIDIA, [PhysicsNeMo framework overview](https://docs.nvidia.com/physicsnemo/latest/overview.html) — architecture families, physics ML and training/deployment tooling.
2. NVIDIA, [PhysicsNeMo repository](https://github.com/NVIDIA/physicsnemo) — model family selection and examples.
3. NVIDIA, [FNO API](https://docs.nvidia.com/physicsnemo/latest/physicsnemo/api/models/fnos.html) and [MeshGraphNet tutorial](https://docs.nvidia.com/physicsnemo/latest/user-guide/model_architecture/meshgraphnet.html) — candidate grid and graph surrogates.
4. [Fastscapelib documentation](https://fastscapelib.readthedocs.io/en/latest/) — landscape evolution building blocks.
5. [Fastscapelib flow routing](https://fastscapelib.readthedocs.io/en/latest/guide_flow.html) — graph-based flow routing reference.
6. [LaMEM/FastScape coupling documentation](https://unimainzgeo.github.io/LaMEM/dev/man/FastScape/) — persistent surface coupling and substepping.
7. *Coupling LaMEM 3.0.1 and FastScape 2.8.4 for self-consistent 3D thermo-mechanical and landscape evolution modeling* (2026), [Geoscientific Model Development](https://gmd.copernicus.org/articles/19/11189/2026/gmd-19-11189-2026.html).
8. Yuan et al. (2024), *Coordination between deformation, precipitation, and erosion during orogenic growth*, [Nature Communications](https://doi.org/10.1038/s41467-024-54690-4); [ASPECT](https://aspect.geodynamics.org/) — coupled numerical precedent and geodynamics reference.
9. Gaillard et al. (2019), *Dendry: A Procedural Model for Dendritic Patterns*, [ACM DOI](https://doi.org/10.1145/3306131.3317020) — local branching and terrain synthesis.
10. Schott et al. (2024), *Terrain Amplification using Multi-Scale Erosion*, [project page](https://h-schott.github.io/p/mserosion/) / [ACM DOI](https://doi.org/10.1145/3658200) — deterministic/physics-inspired refinement reference.
11. Goslin (2026), *InfiniteDiffusion: Bridging Learned Fidelity and Procedural Utility for Open-World Terrain Generation*, [project page](https://xandergos.github.io/terrain-diffusion/) / [ACM DOI](https://doi.org/10.1145/3799902.3811080) — learned multiscale generation and random access; conditional integration remains unproven.

12. [Regions Unexplored project page](https://modrinth.com/mod/regions-unexplored?version=1.21.1) and [CurseForge release listing](https://www.curseforge.com/minecraft/mc-mods/regions-unexplored) — version-dependent Lithostitched/TerraBlender integration; checked 2026-12-10.
13. [Streams Reflowing project page](https://modrinth.com/project/streams-reflowing) and [1.21.1 NeoForge 2.17.4 release](https://modrinth.com/mod/streams-reflowing/version/7KEOHG7c) — stated currents/cascades and version target; checked 2026-12-10. No Tethys integration has been tested.
14. [TerraBlender](https://modrinth.com/mod/TerraBlender) — optional older biome-provider integration research.
15. [goSPL](https://gospl.readthedocs.io/en/latest/), [Badlands](https://badlands.readthedocs.io/en/latest/), [pyDeltaRCM](https://deltarcm.org/pyDeltaRCM/) — coastal/landscape numerical reference candidates. Data providers and links are catalogued in §6.3.1; licenses, precise versions and suitability must be verified before acquisition/training.

---

**Decision rule:** Every implementation choice must ultimately serve the vision: *Earth should be our teacher, not our constraint.*
