# What the architecture rests on

Use the current owner instructions first, then recorded owner answers, verified experimental results and actual source, product vision, proposed architecture and finally historical plans. For deployable decisions the relevant evidence is the configured code path, stored output and player-visible result. A numerical solver in an archive and a render of its output do not establish that Minecraft sampled its river.

## Source record

Archive documents, tests and figures are accessible at [research revision 743f5d7](https://github.com/MuiGoku123432/Tethys-Hybrid/tree/743f5d79e04b045161dec9ff359a29a2b99198c8/research/phase-0). The recorded engine under test was [49c22d4](https://github.com/MuiGoku123432/Tethys-Hybrid/tree/49c22d4daabb73afeba38cb443e2b8e5088d5f39). Working-copy owner answers, architecture HTML and some benchmark logs postdate the research commit. Content digests identify those inputs precisely. The short Phase 0 summaries in this branch travel without access to the archive.

| Source at review | SHA-256 | What weight it has |
|---|---|---|
| Original Product Vision v0.3, VISION.md | e09266fa04bd3696505393a873354507ed5909d98441b36881543934bd60a308 | Player journey, landform and Americas catalogue, art direction. Proposed scale examples and migration clauses yield to later choices. |
| Original DESIGN.md | 4f93dce72f3d1ce32c703e79fd4fe9bc15bbfc30998f9f4c1e4c541d4991e9e2 | Candidate mechanisms for coupled evolution, real inland water chemistry, coasts, scale and integrations. |
| Original ARCHITECTURE_AND_AI.md | aa70ecb11a5e58318d1e5c444f0ea670c895c03b6dc1407fff33ce204ff2044a | Proposed operators, finite levels and Studio workload. Framework, model count, hardware estimates and initial surrogate ranking need experiments. |
| Design conversation, “AI physics engine options”, 14 owner turns | ff198053e1b61d617e72433a3e3bc49a3ef89e1dc7689f4287ced54fb1f09c8e | Owner turns 05/11/15/17/19/21/25 establish concurrent erosion, magical but reachable scenery, islands, hotspots, multiple continents, mangroves, flowing water, mod compatibility, saline lakes and first-person zoom. Assistant replies supply alternatives. |
| Amended 12-open-questions.md | 304002d1cecb9896683c4070e9ffda18c1c1c60f3632c2f8b8f44ab54f609f76 | Owner Q1–5 and Q9–12 supersede in-place migration, calibration-only data, frozen profiles, cross-device fresh-world byte pins and indefinite ML deferral. The current brief selects the first AI experiment. |
| tethys-new-architecture.src.html / rendered HTML | 180882cf234f5dfa339a014594ce753cccc3afdb4b3f645139175b6160b50a9c / 90cd2c1f5f38aef5d43e9c1c02dbe89377e64b27738455beddf1e70f3bf58aee | Prior visual proposal shows shared clock, boundary cases and richer sampler. Its “any chunk, in any order” headline is a hypothesis for independent histories. |
| Phase 0 working logs and tracked results | Per-input digests in extracts | [Numerical, ML and chunk measurements](phase-0-measurements.json) · [Additional region preparation WIP](region-preparation-runs.json) |
| Original .planning record | Pinned engineering sources in inventory | Force-balanced plates, pin-back trials, feature probes, JNI packaging and tension between metric passes and the owner's flyovers are lessons, not project workflow. [Inventory](LEGACY_COMPONENT_INVENTORY.md) |

## Claims and how they can be overturned

| Status | Claim | Consequence / next observation |
|---|---|---|
| Owner decision | Prepare explicitly, prioritize continuous walking and boating. The training corpus has no commercial-only filter. Cite sources and notify the owner about material terms and uncertainties. | Measure preparation versus travel separately. Record use-specific permissions before making a model release claim. |
| Verified implementation | Legacy finite-world sampling chooses broad versus resident regional heights. The block-column representation carries top height, water height and a cap material. | Compare post-readback occupancy for the same fixture in each consumer. A scientific display alone does not qualify a client. [Legacy sampler](https://github.com/MuiGoku123432/Tethys-Hybrid/blob/49c22d4daabb73afeba38cb443e2b8e5088d5f39/tethys-engine/src/world/sample.rs) |
| Measured experiment | The single-core implicit incision kernel was competitive with the tested GPU FNO at 1024². In the toy rollout drainage degraded even when elevation error improved. | A hardware race on one operator is insufficient reason to discard scientific ML. Evaluate added detail, constrained performance, export and held-out topology. [Conditions and results](PHASE_0_SYNTHESIS.md) |
| Qualitative archive observation | Seed 42 relief and erosion preview represent different paths. The twelve scored environments have no complete example under the audit's own criteria. | Inspect ground at player height, side by side with its checkpoint, along registered routes and ordinary lowlands. |
| Verified computation distinction | A shared finite parent can supply the same face to both siblings. Independently closed histories have no such common basin solution by construction. | Explicitly account for how far upstream each job read, the worst dependency and any oracle leakage. |
| Proposed architecture | Eulerian reference state, prescribed forcing, physical time, finite parent then regional refinement; local SQLite atomic binding; wgpu/egui candidate; compact CNN residual. | Each choice has an alternative and an experiment in its chapter. None is a measured performance result for 2.0. |
| Assumption | A feasible domain/scale family exists where constrained detail survives projection and a bounded independent edge gives convincing flow. | Register limits in advance. Report corrections, fallbacks, lost reaches, unresolved jobs and dependency growth. |
| Open research | Non-local capture, solute/sediment transfer, realistic pass width after quantization, macroregional cold cost and far Minecraft semantic reads. | Preserve failures as fixtures. Expand only once relevant analytical, spatial and player tests agree. [Open questions](../OPEN_QUESTIONS.md) |

## Compact preparation evidence

In the working-copy logs three default seed-1 `world regions` runs took 586.12–592.27 seconds wall time. A separate single-thread, single-worker run took 1756.61 seconds. The command includes creation and region work. These observations give an order of cost on the archival workload. They cannot set the new world's preparation budget or isolate thread scaling under controlled conditions. The extract includes commands, peak RSS, recorded bytes and exact file hashes. [Underlying observations](region-preparation-runs.json)

## Independent architecture review

A separate reviewer compared the assembled architecture, all Phase 1 track plans, fixture, evidence extract and visual guide against the owner decisions. The review identified an implicit shared-parent assumption in the edge key for separately simulated histories. The revised protocol uses world-lineage, absolute lattice geometry, common epoch and rule identity at rendezvous. The review also found an ambiguous retry against an immutable snapshot, an underspecified visual panel gate and a frontier test that only failed an immediate pause. The specifications now require reopening the newly published root, registering panel minima and inconclusive outcomes, and failing any compulsory wait over the declared sustained traversal route.

The reviewer checked the eight tracked numerical inputs and five local chunk logs named in the main extract against their hashes (13 total), plus both authored fixture payloads. A six-neighbour block search found four disconnected river components at c0 and three at c1, as expected for the negative control. The renderer review exercised three history steps at desktop and phone widths. These checks establish document, data and presentation consistency. Physics, model quality, travel latency and game compatibility remain experiments.
