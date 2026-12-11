# Scientific AI

**Owner direction.** Train Tethys-specific models with real geography and validated simulations. Use the qualified model by default within its validated geological and scale range. Record any per-tile fallback separately. A working procedural path proves safe generation. Meeting the default-AI product goal also requires a qualified model. Keep the durable product of generation playable on a CPU-only server. The first question is whether a model adds recognizable local landforms to a geologically constrained watershed. It need not accelerate incision to be valuable. [Phase 1 experiment](plans/PHASE_1_AI.md)

## What the archive measured

At 1024², implicit incision took 20.3–22.0 ms on one i9-14900F core. In the same grid size, the compact Fourier neural operator (FNO) took 28.40 ms on an RTX 4080 SUPER with transfers, or 23.86 ms with its real-valued transform, FP32 batch one. The full numerical step also paid for routing, accumulation and diffusion. Comparing inference against the full 240–261 ms would credit the network for work it would still have to do. In the 64² toy rollout the FNO predicted a substantially better elevation field than persistence while losing more channels. Six held-out trajectories suffice to identify a failure mode. They cannot establish the limit of learned geomorphology. [Evidence and run conditions](research/PHASE_0_SYNTHESIS.md#what-the-ai-spikes-measured)

The runtime spike exported the small convolutional model through ONNX. FFT-based FNO variants failed on the tested exporters. Changing thread counts changed output bits. Persisted results let us accept small cross-device variations in a candidate *before* publication while requiring exact recovery of the committed bytes afterwards. A GPU inference benchmark establishes neither inference quality nor export parity on Apple Silicon. [Archived observations](research/phase-0-measurements.json)

## Model interface and authority

A refinement request identifies an immutable parent snapshot, extent with halo, level/spacing, physical units, scale transform, conditioning schema, boundary digest and required output lattice. Resolve bedrock and surface, sediment, resistance, uplift, structural orientation, runoff/climate, area and flow direction, channel/basin IDs, lake and coast constraints from this snapshot. Compute derivatives using declared spacing. Distinguish unavailable, measured and modeled channels with validity masks. The model sees conditioning arrays, masks and spacing. It returns a height **residual in metres** at the requested fine spacing. It cannot write to simulation storage or reinterpret parent water and material identities.

1. Upsample a parent-consistent base. Infer on a fixed window lattice with context, drop padding and bind shared edges to the immutable boundary samples. Record receptive field and halo in fine cells. Test corners, flats and watershed divides as well as ordinary edges.
2. Project the residual onto the allowed detail. Pin channel crossings, divide/outlet assignments, lake spill controls and fixed water levels. Enforce the parent aggregation rule on unconstrained degrees of freedom. Preserve the explicit dry/wet masks where the parent defines exact occupancy. Allow fine shoreline or tributary geometry only inside the designated refinement envelope. Record displacement, area touched and unresolved constraints. Conflicting anchors make the candidate infeasible.
3. Route the resulting ground and test the playable voxelization independently, including every pinned reach joining its declared successor, terminal basins and connected wet channels across tile edges. A line that looks continuous in a render can end against a solid block. Report infeasibility with an offending edge, cell and parent ID.
4. Publish only validated output. If a field is missing beyond the model's training contract, the weights cannot load, the device runs out of memory, correction exceeds its registered bound, or any hard check fails, run the deterministic refiner against the **same** parent and check it too. If both fail, return a generation error and leave the region unpublished. Preserve current and neighboring committed terrain. Competing writers resolve through the world's commit protocol. [Storage and sampling](STORAGE_AND_SAMPLING.md)

For each result record requested and effective method, model/weights digest, training manifest digest, inference backend and precision, normalization, supported scale range, input hashes, correction metrics, rejection reason and fallback identity. Include model and fallback identity in scientific experiment records even when rendering a disposable comparison. An old save reads the committed result without training dependencies, weights or a GPU.

## Training and deployment choices

| Candidate | Useful experiment | Evidence that would change the choice |
|---|---|---|
| Ordinary interpolation and deterministic refinement | Quantify the gain from extra geometry, then from a network. The procedural competitor anchors tributary branching and adds resistant ridges inside a constrained envelope. | A stronger procedural result raises the model's comparison bar. |
| Compact convolutional residual regression | Primary trial. Train in PyTorch against paired fine and coarse fields. Local convolutions have bounded context and the archived U-Net exported. | Failure on held-out geology or exaggerated scale prompts investigation of conditioning/target mismatch before adding parameters. |
| Conditional residual diffusion | Try only for a named deficiency after regression, such as implausibly smooth branching hillslopes at similar elevations. Condition on the same scaffold. Key stochastic noise by absolute location, model and sample seed. | Blind preference must survive projection and cost must include every denoising step. Record ablation at equal time and multiple seeds. |
| Spectral operator / physics-informed loss | Test only on a measured dynamics bottleneck with a cheaper coarse numerical comparator at comparable error. Boundary padding, phase error, conservation and hardware are part of the comparison. | Better time to validated result on a supported workload and acceptable rollout/flux errors. |
| Graph-based model | Candidate for changing plate meshes or reach-flux corrections when topology and an independent reference exist. Parent solver owns connectivity. | Better accuracy at useful scale than the measured sparse solver, including graph construction and transfer. |

NVIDIA PhysicsNeMo offers PyTorch modules and recipes for operators, graph networks and diffusion. Use a recipe when it answers the experiment and fits the machine. It supplies no Tethys-specific fitted model in this plan. Begin regression in plain PyTorch. Try a pinned ONNX graph with the CPU execution provider for native inference, then measure device-specific alternatives with identical fixtures. Keep offline Python training, GIS dependencies and CUDA outside the mod. No serving dependency on a cloud API. [NVIDIA framework overview](https://docs.nvidia.com/physicsnemo/latest/overview.html) · [ONNX Runtime providers](https://onnxruntime.ai/docs/execution-providers/)

## Later scientific operators

| Process | Proposed prediction and reference | Independent failure test |
|---|---|---|
| Crustal deformation | Increment or initial guess versus converged thin-sheet solve | Shortening, thickness/volume and residual under unseen forcing |
| Glacial evolution | Conservative ice flux versus shallow-ice reference | Nonnegative thickness, accumulation/ablation budget and terminus advance/retreat |
| Coupled erosion and sediment | Face flux or correction versus finer reference at a common time | Mass, branch capture, channel persistence and multi-step drift |
| Coastal evolution | Alongshore/offshore sediment flux versus a basin with imposed river and tide | Delta growth, sediment destination, closed shoreline budget |
| Climate approximation | Precipitation correction versus numerical orographic/rain-shadow reference | Water budget, leeward gradients, transfer to reversed prevailing wind |
| Volcanic morphology | Edifice detail conditioned on event, material and age | Volume, footprint and chronological chain continuity |

For any of these, first attribute the bottleneck or visible deficiency and establish a numerical baseline, held-out forcing, a domain of validity, physical checks and an affordable fallback. A loss penalty can improve learning. The published state must independently pass the corresponding invariant. A published neural-operator experiment on landscape evolution discusses the difficulty of capturing valley networks. [Roberts, Earth Surface Dynamics](https://esurf.copernicus.org/articles/13/563/2025/)
