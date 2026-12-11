# Tethys 2.0 architecture

The engine answers two different questions. “What happened to this watershed while the range rose?” requires a finite, evolving domain. “What occupies this block in this saved world?” requires a bounded read from an immutable snapshot. Designing the first as a chunk callback makes a long river prohibitively expensive. Designing the second as another run of the simulator makes an existing world depend on whatever hardware and models are installed today.

```mermaid
flowchart TD
  L0["L0 · coordinate scaffold and forcing"] --> H["L1 · bounded geological history"]
  H --> K["Validated checkpoint · rock, sediment, water, graph, time"]
  K --> R["L2 · basins, channel anchors and regional geography"]
  R --> D["L3 · deterministic or learned candidate"]
  D --> V["Validate parent agreement, topology, mass and playable occupancy"]
  V -->|accepted| P["Publish immutable snapshot"]
  V -->|invalid model output| F["Procedural fallback against the same parents"]
  F --> V
  P --> S["L4 · batch surface and volume reads"]
  S --> M["Minecraft server"]
  S --> T["Studio, CLI, headless and agent tools"]
  K --> T
```

A fallback is attempted once. Failure of the fallback ends the job without publishing. The clock runs within L1. Scientific replay reads validated checkpoints. The comparison UI may display private experiment artifacts with their validation state. A live-world consumer gets published authority only.

## What computes what

| Module | Input → output | Responsibility and isolation |
|---|---|---|
| World scaffold | Signed world address, seed, named streams, bounded forcing rules → province potential, climate forcing, event and hotspot candidates | Bounds each neighbourhood lookup. No exact coast, capture, basin area or prediction of past plate interaction until a domain evolves. |
| History | Domain, forcing over time, initial crust/bedrock, runoff and edge exchanges → versioned checkpoints and ledgers | Advances tectonic and surface processes on the same physical history. Owns topology and loads at the parent scale. |
| Regional geography | One checkpoint, boundary epoch, basin graph → regional channels, lake surfaces, shoreline and budgets | Computes non-local information inside a bounded parent first. A detail request cannot retrospectively change a committed outlet. If a fine process must affect later history, schedule it inside the next parent evolution or branch the experiment. |
| Refinement | Regional fields, pinned edge and playable transform → constrained detailed ground, materials and volumes | Compare interpolation, procedural and learned residual implementations. Keep scientific mass ledgers in physical units. Track transformed geometry separately and verify playable topology after quantization. |
| World store | Validated inputs and product artifacts → atomic binding and pinned snapshot | Owns persisted bytes, dependency graph and recovery. Owns no physical law. |
| Sampler | Pinned snapshot + window + fields or block box → typed batch | Owns field interpretation, versioned voxel mapping, validity and exact/preview semantics. No graphics or Java types. |
| Studio / Minecraft / CLI | Samples → interaction, captures, gameplay and test probes | Studio owns streaming and its camera. Minecraft owns game ticks, live edits and registries. A CLI opens the identical fixture the other clients inspect. |
| Offline ML | Licensed observations, synthetic histories and split manifest → evaluation report, model artifact and deployment contract | Python and GIS tools live here. A model earns a place in default generation on held-out worlds. No training dependency crosses into the game. |

## Why five levels

Treat the levels as ownership and resolution contracts. They do not imply five crates, five clocks, five models or five separate copies of every field. Tic-by-tic interleaving of independent region requests cannot define geological time. L1 computes the trunk and major sediment/water exchanges as it evolves. L2 may specialize at a checkpoint and L3 may add a tributary within its envelope. If a fine reach changes the outlet of an already published basin, the proposed result is invalid. Multirate fine-to-coarse coupling requires a bounded joint solve and a newly versioned parent history before publication. [Hierarchy](WORLD_HIERARCHY.md) · [Physical state and clock](GEOLOGICAL_SIMULATION.md)

The expensive unresolved case is a river that crosses independently simulated histories. Give siblings an immutable parent and the same boundary data, then remove the common drainage oracle and measure the cost/error separately. A larger shared parent is an honest engineering option if the independent version fails. [Boundary decision](decisions/0003-boundary-experiments.md)

## Proposed source layout as each client becomes real

```text
crates/tethys-core/        fixture reader, physical units, snapshot store and sampler
                          history/, hydrology/, refinement/ as the reference grows
crates/tethys-cli/         probe, validation, run and export commands
studio/                   Rust frontend and headless runner, depends on core
ml/                       Python acquisition, provenance, splits, training and evaluation
integrations/minecraft/   NeoForge Java project, thin Rust JNI bridge and game harness
fixtures/                 expanded immutable reference inputs and expected reports
docs/                     reviewed contracts, decisions, evidence, implementation plans
```

The tiny review fixture lives with its documentation until the first implementation promotes it to the test package under the same digest. Start with the reader and CLI. Extract a crate only when a second consumer or a measured deployment constraint justifies the interface. Core links neither the renderer, JVM nor Python. Both learned and procedural refinement use the same candidate validation path. Cross-language artifacts carry schemas and units independently of the serialization library.

## Decisions and detailed contracts

- [Independent implementation](decisions/0001-independent-foundation.md) · [Persist validated outputs](decisions/0002-persist-generated-worlds.md) · [Land-crossing experiment](decisions/0003-boundary-experiments.md) · [Default-path AI qualification](decisions/0004-constrained-ai.md) · [Shared history clock](decisions/0005-coupled-clock.md)
- [Storage, states and public sampler](STORAGE_AND_SAMPLING.md) · [Studio](TETHYS_STUDIO.md) · [Minecraft integration](MINECRAFT_INTEGRATION.md) · [Dataset use and credits](DATASETS_AND_LICENSING.md)
- [What is verified](research/EVIDENCE_AND_ASSUMPTIONS.md) · [Validation](VALIDATION.md) · [Remaining questions](OPEN_QUESTIONS.md) · [Illustrated architecture](visuals/field-guide.html#architecture)
