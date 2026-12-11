# The Living Watershed

Stand in the canyon in Studio and pin the camera. Rewind to the same physical position before uplift. Find the pre-existing through-flowing river, follow it as the belt rises, then return to the final landscape and walk to its outlet. Change the uplift history in a separate experiment and see whether the same headwaters are diverted or captured. An accepted refinement adds detail while preserving the evidence a player can see underfoot.

## The common handoff

The [fixture and sampling contract](../STORAGE_AND_SAMPLING.md) defines physical units in metres, signed extent, physical elapsed years, world/parent/edge/variant identity, field validity, checkpoint history and exact voxel probes. Start with the two authored checkpoint payloads. They let all tracks exercise a reader immediately. They do not supply training labels or evidence of geological evolution. Freeze a separate numerical fixture with baseline forcing, resolution, source, outputs, ledgers, reach lineage and monolithic gauges before any training or blind comparisons.

| Producer | Delivers | Consumer can start when… |
|---|---|---|
| Contract/CLI | Verified manifest, pinned read handle, surface/occupancy batches, JSON probes, negative control and connected positive control | All three tracks can load identical bytes, ask for an absent field and agree on coordinates at a shared face. |
| [A · Geological simulation](PHASE_1_SIMULATION.md) | Initial river and checkpoints before/during/after uplift; budgets and counterfactuals | B has validated conditioning fields and flags. C has dated history and a physical transect. Boundary workers have a complete finite oracle held separately from worker input. |
| [B · Scientific AI](PHASE_1_AI.md) | Locked evaluation split, two baselines and constrained fitted candidate; immutable variant digests and failure records | C can compare two views with identical camera and parent. A receives a diagnostic if no legal fine channel exists. A rejected model remains an experimental result. |
| [C · Studio](PHASE_1_STUDIO.md) | Exact/preview probes, walking and flying, timeline, headless paths, linked comparisons | A can diagnose route changes visually and B can submit blinded visual comparisons. Studio can begin on the authored fixture while the model and simulator are under development. |
| [Regional boundaries](PHASE_1_REGIONAL_BOUNDARIES.md) | Order/concurrency/restart matrix, signed exchanges and bounded-dependency reports | Phase 2 can choose between shared parents, independent histories and ocean separation using evidence. |

## Sequence and stopping points

1. **Contract proof.** Implement only the fixture reader, probe CLI and conformance tests described below. Preserve the deliberately broken stepped river as a negative oracle and include a separate passing river fixture. Return paths and values another reader can check by hand.
2. **Finite reference.** Implement uplift and route/basin probes, then add conservative sediment, evolving runoff and load response. Store accepted checkpoints and test split-history versus in-loop erosion, capture, spill, step size and resolution. In parallel, C0 can build an exact viewer input and B can build its evaluator against the contract fixtures. Gate data acquisition on source citations and a declared intended use.
3. **First boundary cut and walk.** Compare monolithic ground to two pinned siblings, perturb the seam and inspect flow and block connectivity after restart. Run the renderer bake-off on a common path. Walk and fly a deterministic canyon before judging learned detail.
4. **Learned comparison and independent boundaries.** Train the limited residual pilot after the numerical conditioning and leakage controls pass. Compare held-out geology, exaggerated scales and lowlands. Independently test an unshared drainage boundary under a fixed cost cap and changing distant runoff. A failure of this experiment does not invalidate the finite canyon.
5. **Review in Studio.** Hand the owner a named snapshot, camera, replay path, sectional plot, interval budgets, blinded refinement variants, worst failing cases and verdicts per track. Reopen the same world after a process restart. Defer Minecraft release claims to the separate dedicated-server gates. If the model fails, demonstrate the validated procedural terrain and report the learned-refinement objective as still open.

**Preparation policy (owner decision).** An explicit world-preparation wait is acceptable. Once the player starts walking or boating, prioritize uninterrupted traversal. Benchmark time-to-ready separately from frontier stalls, wrong/missing collision and live water gaps. Include a sustained path beyond initially loaded detail and a return trip after cache eviction. Precomputing the entire fixed camera path would hide the frontier cost. Numeric time, radius and disk ceilings remain to be set from measurements and owner experience.

## Recommended next implementation prompt

**Status, 2026-12-11:** implemented in `crates/tethys-core` and `crates/tethys-cli`, with `docs/fixtures/tiny-fall-v1` as the passing river fixture. Work is stopped at the contract review this prompt asks for. The [first reader's conventions](../STORAGE_AND_SAMPLING.md#what-the-first-reader-implements) list the choices to review.

> Implement only the first Tethys fixture reader and headless probe in Rust. Use the versioned manifest and literal payloads in docs/fixtures/tiny-reach-v1 and the exact semantics in docs/STORAGE_AND_SAMPLING.md. Expose batched surface and half-open volume queries. Verify payload hashes, field masks, negative coordinates, the gapped rock column, wet and dry cells, both checkpoints, outside-domain errors and unsupported schema/fields. Reject the authored disconnected river as a playable channel. Add a separate minimal passing face-connected channel with a hand-checked oracle. Reopen both through the same CLI and report reproducible commands and results. Stop at contract review before writing the watershed solver, training models or building Studio.

Completion here is a reproducible contract probe. Full durable concurrent world publication is the subsequent store milestone and must pass before game integration.
