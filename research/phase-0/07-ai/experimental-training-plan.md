# Experimental training plan for optional neural components (Phase 0, 07-ai)

Date: 2026-12-10. Status: **[PROPOSAL]** for owner review. Nothing here is approved work.
Companion: `ai-feasibility-assessment.md` (same directory) holds the evidence; `benchmarks/` holds the scripts and raw JSON.

Labels: **[VERIFIED]** = measured on this machine with the named script, or read at the cited URL. **[ASSUMPTION]** = not measured. **[PROPOSAL]** = recommendation. Extrapolations are arithmetic from measured rates and are labelled as such.

## 0. Framing

The assessment's measurements change what is worth testing:

- The per-step numerical operator that DESIGN §6.1 nominates as the "first AI experiment" is not a bottleneck. A compact FNO on the RTX 4080 SUPER costs about as much as the implicit stream-power solve it would replace, and on one CPU thread it costs roughly 60–110× more **[VERIFIED: `bench_numerical.py`, `bench_inference.py`]**.
- A whole-landscape emulator that also replaces routing is where the only published attempt, and our own toy run, lose the drainage network **[VERIFIED: Roberts 2025; `toy_learning.py`]**.
- Floating-point inference was not bitwise stable across thread counts or CPU kernel sets even on this one machine **[VERIFIED: `export_spike.py`]**.

So the plan is ordered to answer the cheapest disqualifying questions first, and it treats "no neural component ships" as an acceptable outcome at every gate. Each stage needs explicit owner approval before the next one starts.

Machine roles:

| Machine | Role | Basis |
|---|---|---|
| Linux, i9-14900F, RTX 4080 SUPER 16 GB, 62 GB RAM | All training, all GPU inference measurements, dataset generation | **[VERIFIED]** specs in `benchmarks/results/environment.json` |
| Apple M2 Max 32 GB | Rust development, numerical dataset generation on CPU, and the ARM64 leg of the determinism test (E0b). Not a training machine in this plan. | **[ASSUMPTION]** nothing was measured on it. PyTorch has a native MPS FFT but the AMP docs do not list MPS as an autocast device, and no published M2 Max vs 4080-class training comparison was found (assessment §5) |
| CPU-only server | Must run the canonical numerical profile with no neural dependency | DESIGN §6.4, §8.1 |

Measured rates used for budgets (all **[VERIFIED]**, single run each, see assessment §2 for tables):

| Quantity | Value | Script |
|---|---|---|
| Numerical step, 256², one core (route + accumulate + SPL + diffusion) | about 9 ms | `bench_numerical.py` |
| Numerical step, 2048², one core | about 1.4 s | `bench_numerical.py` |
| FNO compact (2.4 M params) training at 256², fp32 | about 239 samples/s, 10.8 GiB at batch 64 | `bench_training.py` |
| FNO medium (37.8 M params) training at 256², fp32 | about 127 samples/s, 7.9 GiB at batch 32 | `bench_training.py` |
| U-Net small (1.9 M params) training at 256², fp16 autocast | about 480 samples/s, 6.1 GiB at batch 64 | `bench_training.py` |

Epoch-time arithmetic (**extrapolation**, random data, no data-loading cost included):

| Model | 1k samples | 10k samples | 100 epochs of 10k |
|---|---|---|---|
| FNO compact, fp32 | 4.2 s | 42 s | 70 min |
| FNO medium, fp32 | 7.9 s | 79 s | 2.2 h |
| U-Net small, fp16 | 2.1 s | 21 s | 35 min |

Dataset generation arithmetic (**extrapolation** from the fastscapelib rates; a Rust reference solver may differ):

| Dataset | Cost on one core | Storage at 16 float32 channels |
|---|---|---|
| 1,000 trajectories × 100 steps at 256² | about 15 min | 4 MiB per stored state (DESIGN §6.3.1 sizing) |
| 200 trajectories × 100 steps at 2048² (for refinement targets) | about 7.7 h; about 30 min across 16 processes if they scale | 256 MiB per stored state |

Compute and data are therefore not the limiting factor for any 2D experiment below. The limiting factors are determinism, drainage correctness and whether there is anything to gain.

## E0 — Export and determinism spike

Partly done in Phase 0. E0a is complete; E0b needs Rust work and an ARM64 machine.

### E0a (done) — can the model leave Python?

| Item | Result |
|---|---|
| FFT-based FNO (ours, neuraloperator 2.0.0, PhysicsNeMo 2.3.0) via `torch.onnx.export`, legacy and dynamo | All six attempts fail **[VERIFIED: `export_spike.py`, `export_dynamo_errors.py`]** |
| Real-valued truncated-DFT FNO (`FNO2dReal` in `models.py`) | Exports with both exporters, runs in ONNX Runtime CPU, max abs difference vs PyTorch 1.1e-7 **[VERIFIED]** |
| Conv U-Net control | Exports with both exporters, max abs difference 7.5e-8 **[VERIFIED]** |
| Bitwise identity across ORT thread counts | Fails for every exported model **[VERIFIED]** |

### E0b — is a bit-exact inference kernel affordable?

- **Hypothesis:** a hand-written pure-Rust f32 kernel (fixed loop order, no FMA contraction, no runtime SIMD dispatch, scalar `exp`/`erf` replaced by an activation with exact semantics such as ReLU or a table) produces byte-identical output on x86-64 and ARM64 for a small conv U-Net, at a cost that is tolerable for offline region preparation.
- **Work:**
  1. Implement conv3×3, conv-transpose 2×2, max-pool, concat and ReLU in the engine's existing deterministic float discipline. No new dependency.
  2. Load weights from a flat little-endian file exported by a 20-line Python script. No ONNX runtime in the engine.
  3. Hash outputs on Linux x86-64, Windows x86-64 and macOS ARM64 (the M2 Max, or a hosted ARM64 runner) at 1, 8 and all threads, with tile-parallel execution only (no intra-op parallel reductions).
  4. Measure single-thread latency at 256² and 512² and compare with the numerical step.
  5. As a comparison only, load the same model through `ort` and `tract` and record whether their output hashes match across the same machines.
- **Dataset / model:** none trained. Random fixed weights are enough.
- **Metrics:** output SHA-256 equality across the platform × thread matrix; ns per cell; peak RAM.
- **Budget:** no GPU time. Engineering effort only.
- **Kill criteria:**
  - Any hash mismatch that cannot be removed without soft-float → policy (ii) "deterministic in-engine inference" is dead; only policies (i) and (iii) remain (assessment §4).
  - Single-thread kernel cost above 10× the numerical operator it would stand in for at the same grid → in-engine inference is not worth carrying, even if exact.
- **Stays deterministic:** everything. This stage adds no neural output to any world.

**[ASSUMPTION]** A scalar fixed-order kernel will be slower than the BLAS-backed PyTorch CPU numbers we measured for the small U-Net at 256² (162 ms on one thread, 32 ms on eight). By how much is unknown until E0b step 4.

## E1 — Surrogate versus numerical baseline, properly controlled

Only worth running if the owner wants the DESIGN §6.1 "first AI experiment" closed with evidence rather than by argument. The Phase 0 toy already points to the answer.

- **Hypothesis H1a (operator replacement, DESIGN §6.2 contract):** with routing and accumulation kept numerical and supplied as input, a learned operator predicts the erosion/deposition increment at least as accurately as halving the numerical timestep would, at lower end-to-end cost than the optimised Rust solve.
- **Hypothesis H1b (step bundling):** one inference can replace N ≥ 20 numerical substeps including their re-routing, without losing drainage connectivity.
- **Prior from Phase 0:** H1a is already contradicted on cost. At 1024² the solve being replaced costs about 22 ms on one core, the FNO costs 24–28 ms on the GPU end to end and 0.8–2.2 s on CPU **[VERIFIED]**. H1b is the only route to a speedup and is where the toy lost the channel network.
- **Dataset:** 500 trajectories × 100 macro-steps at 256² from the Tethys Rust reference solver once M1 exists (fastscapelib is GPL-3.0 and stays a research-only cross-check). Scenario families per DESIGN §6.3 item 3. Split by whole trajectory and by scenario family. Generation: under 10 minutes on one core (**extrapolation**).
- **Models:** compact FNO (real-valued form), small U-Net, and two non-learned controls: (a) the numerical solver at a 2× and 4× larger timestep, (b) persistence and uplift-only.
- **Metrics:**
  - One-step RMSE and relative L2 against the reference, against all controls.
  - 10-, 50- and 100-step autoregressive rollout RMSE.
  - Radially averaged power spectrum ratio per wavenumber band.
  - Drainage connectivity: channel-mask IoU after numerical re-routing, count of spurious pits, fraction of area draining to the correct outlet.
  - Mass budget: drift of mean elevation relative to the reference change; residual against DESIGN §9's 0.1% pilot tolerance.
  - Seam behaviour: maximum discontinuity across a tile border when two overlapping tiles are inferred independently with a halo.
  - End-to-end wall time including host–device transfer and the validation pass, against the Rust solver on the same grid.
- **Budget on the 4080:** 3 models × 3 seeds × about 1 h each ≈ 9 GPU-hours (**extrapolation** from throughput; includes headroom for rollout-loss training, which multiplies cost by the unroll length).
- **Kill criteria (any one):**
  - Does not beat "numerical at 2× timestep" on rollout RMSE at equal or lower wall time.
  - Channel IoU after 10 steps at or below the persistence control (the toy failed this: 0.34 and 0.59 against 0.69).
  - Spurious pits more than 2× the reference count after rollout.
  - Mass drift above 1% of the reference change over 100 steps without a hard projection step.
  - No end-to-end speedup on the GPU against single-thread Rust for H1a, or below 2× for H1b.
- **Stays deterministic:** canonical worlds use the numerical operator. Surrogate output is never committed to a save in this stage.

**[PROPOSAL]** If E1 is skipped, record the Phase 0 evidence as the decision and move DESIGN §6.1 row 1 to "not pursued".

## E2 — Deterministic learned refinement (super-resolution of the coarse simulation)

This is the first candidate that could show a quality gain rather than a speed gain, and it is the natural stepping stone to the diffusion track.

- **Hypothesis:** a conv-only regression network that maps coarse simulated terrain plus conditioning (drainage area, receiver direction, erodibility, uplift, climate) to a bounded high-frequency residual produces local relief that blind reviewers prefer to deterministic Baseline A (DESIGN §7.2), while preserving the coarse drainage graph after re-projection.
- **Why conv and not FNO:** a conv net has a finite receptive field (about 100 cells for the benchmarked U-Net, hand calculation, **[ASSUMPTION]** to confirm in E0b), so tiles inferred with a halo of that size are seam-free by construction and independent of visitation order. An FNO's spectral layers are global and periodic, so a tile's output depends on the whole tile.
- **Dataset:** self-supervised from the numerical solver. Run the reference at fine resolution (2048², 50 m cells), coarsen by 4× or 8×, learn the residual. 200 fine trajectories × a few saved states gives about 12,800 non-overlapping 256² patches per saved state. Generation about 7.7 core-hours (**extrapolation**). Real DEM patches are a second, separately licensed source for morphology statistics only (DESIGN §6.3.1), not for supervised time evolution.
- **Model:** small to medium U-Net (2–20 M parameters), trained with fp16 autocast.
- **Metrics:** spectra against fine reference; slope and curvature distributions; channel IoU and outlet agreement after carving and re-routing in gameplay space; no change to coarse water destinations; seam discontinuity exactly zero with halo; blind A/B against Baseline A on unseen seeds; inference cost per 256² tile on CPU through the E0b kernel.
- **Budget on the 4080:** about 35 min per 100 epochs of 10k samples for the small U-Net (**extrapolation**); allow 20 GPU-hours for the sweep.
- **Kill criteria:**
  - Not preferred to Baseline A in blind comparison on held-out seeds.
  - Any coarse river rerouted to a different outlet after re-projection.
  - Regression output visibly smooth (spectral deficit above the cutoff) with no better option than moving to diffusion — in that case the result is "regression is insufficient", not "ship it".
  - E0b failed and the owner rejects policy (i)/(iii).
- **Stays deterministic:** coarse simulation, routing, water surfaces, the re-projection step, and (if E0b passed) the inference kernel itself.

## E3 — Expensive physics where a reference solver exists

Run only if profiling of the numerical engine shows a real bottleneck. Current candidates, in order of evidence:

| Candidate | Evidence | Condition to start |
|---|---|---|
| Glacier ice flow | IGM reports about 20× (vs PISM hybrid) to about 1000× (vs Elmer/Ice Stokes) on CPU, velocity error under 9%, with 7–26 CPU-days of data generation and 8–24 GPU-hours training. The 2023 physics-informed version needs online retraining and a GPU **[VERIFIED: Jouvet et al. 2022; Jouvet & Cordonnier 2023]** | Tethys has a numerical ice-flow operator (shallow-ice or higher order) and profiling shows it dominates region preparation. A shallow-ice solver may already be cheap enough. |
| 3D regional deformation (LaMEM/ASPECT) | No published surrogate with quantified speedup found **[VERIFIED: literature search, assessment §3]** | F2 reference runs exist (DESIGN §5.1). External compute likely; outside this plan. |

- **Hypothesis (glacier):** a physics-informed conv emulator of the ice-flow velocity solve, with mass conservation enforced by the numerical thickness update, is cheaper than the numerical velocity solve at equal thickness error.
- **Metrics:** velocity and thickness error against the numerical solver; ice volume conservation; rollout over a full glacial cycle; end-to-end cost including the numerical thickness update.
- **Kill criteria:** shallow-ice numerical solve already under the region-preparation budget; emulator needs online retraining (which requires a GPU and autograd at runtime); GPL-3.0 code would have to be linked.
- **Stays deterministic:** thickness update and erosion law. The emulator output is offline or preview only unless E0b passed.

## E4 — Conditional residual diffusion for regional detail

Gated on E2 showing that regression is too smooth and that conditioning preserves drainage.

- **Hypothesis:** a conditional residual diffusion model (CorrDiff pattern: regression mean plus diffusion residual) adds plausible high-frequency relief that blind reviewers prefer to both Baseline A and the E2 regression, with drainage constraints re-projected afterwards.
- **Cost evidence:** CorrDiff's published training used about 21,500 H100 GPU-hours; the PhysicsNeMo "mini" recipe quotes about 10 hours on A100s; the recipe is marked deprecated in favour of `regional_weather_diffusion`. Terrain Diffusion reports 0.66–1.72 s per 512² tile on an RTX 3090 Ti at about 2.2 GB VRAM **[VERIFIED: URLs in assessment §3]**.
- **Budget on the 4080:** **[ASSUMPTION]** a "mini"-scale model is feasible in tens of GPU-hours. This is not derived from a measurement here; the first task of E4 would be a throughput benchmark of the chosen diffusion U-Net at 256², the same way `bench_training.py` did for the FNO.
- **Determinism:** sampling is float GPU inference with seeded noise. It cannot be canonical under the byte-identical contract. Output must be either a shipped content-addressed artefact (policy i) or a non-canonical visual layer (policy iii).
- **Kill criteria:** not preferred to E2 output; any change to major drainage after re-projection; training cost estimate above the owner's budget after the throughput benchmark; licence of training DEMs or pretrained weights incompatible with redistribution.
- **Framework:** this is the one stage where PhysicsNeMo's diffusion utilities might save real work. Decide after reading `regional_weather_diffusion`, not before.

## What is explicitly not planned

| DESIGN §6.1 candidate | Reason |
|---|---|
| PINO-style surface model | Depends on E1 passing; the residual would have to be written through a non-differentiable routing step |
| Orographic model | The numerical alternative (a linear FFT-based orographic model) is cheap; no bottleneck shown |
| Mantle surrogate, plume/melt operator | No reference solver in the project; published surrogates need 10² to 10⁴ simulations |
| Coastal morphodynamics operator | No numerical reference yet; no published pyDeltaRCM/Delft3D morphology emulator found |

## Gate summary

| Stage | Question | Cost | Stop if |
|---|---|---|---|
| E0a | Can any model leave Python? | Done | — (real-valued FNO and U-Net can; FFT FNOs cannot) |
| E0b | Can inference be byte-identical across x86-64 and ARM64? | Rust engineering, no GPU | Hash mismatch, or kernel over 10× the numerical operator |
| E1 | Does a surrogate beat a coarser numerical timestep? | about 9 GPU-hours | Any kill criterion; toy evidence already negative |
| E2 | Does learned refinement beat deterministic amplification? | about 20 GPU-hours | Not preferred blind, or drainage changed |
| E3 | Is there an expensive operator worth emulating? | Depends on profiling | No measured bottleneck |
| E4 | Is diffusion detail worth a non-canonical layer? | Tens of GPU-hours, unmeasured | Not preferred to E2, or cost/licence |

## Open decisions for the owner

1. Which determinism policy is acceptable for a neural layer: shipped artefacts only, a bit-exact in-engine kernel, or a non-canonical visual layer? E2 and E4 are designed differently under each.
2. Whether to run E1 at all, or to close DESIGN §6.1 row 1 on the Phase 0 evidence.
3. Whether the Rust reference solver (M1) should be the only training-data source, given fastscapelib's GPL-3.0 licence and the project's all-rights-reserved licence.
4. Whether an ARM64 CI runner can stand in for the M2 Max in E0b.
