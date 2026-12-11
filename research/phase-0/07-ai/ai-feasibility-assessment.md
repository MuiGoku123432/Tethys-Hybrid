# AI feasibility assessment: optional neural surrogates in Tethys (Phase 0, 07-ai)

Date: 2026-12-10. Research only; no existing repository file was modified.
Inputs reviewed: `VISION.md` 0.3 and `DESIGN.md` 0.3 (read in full, especially §6, §8.1, §9, M5/M6).
Companion: `experimental-training-plan.md`. Scripts and raw results: `benchmarks/` and `benchmarks/results/`.

**Labels.** **[VERIFIED: script]** = measured on this machine with that script in `benchmarks/`. **[VERIFIED: URL]** = read at that URL on 2026-12-10, either by me or by one of two research sub-agents I briefed for the literature and runtime surveys; I did not re-open every page they read. **[UNVERIFIED]** = search snippet only or page could not be opened. **[ASSUMPTION]** = not measured. **[PROPOSAL]** = recommendation.

## 1. Conclusion

No candidate in DESIGN §6.1 has earned a place in the generation path on the evidence gathered here. One candidate, learned refinement of the coarse simulation, is worth a gated experiment, and only as an offline or non-canonical layer unless a bit-exact inference kernel is proven.

The four findings that carry that conclusion:

1. **The first-priority candidate targets an operator that is not a bottleneck.** With routing kept numerical, as DESIGN §6.2 requires, the implicit stream-power solve costs 20–22 ms at 1024² on one core. A compact FNO on the RTX 4080 SUPER costs 24–28 ms end to end at the same size, and 1.5–2.2 s on one CPU thread **[VERIFIED: `bench_numerical.py`, `bench_inference.py`]**.
2. **The "≥2× end-to-end speedup" hurdle cannot be met by that candidate even in principle.** Routing plus accumulation are 64% of the measured numerical step at 1024². If the solve and the hillslope diffusion were replaced by something that cost nothing, the step would be 1.6× faster. Replacing the stream-power solve alone gives at most 1.09× **[VERIFIED: arithmetic on `numerical_fastscapelib*.json`]**.
3. **The only way to a large speedup is to replace routing too, and that is where learned models fail.** The one published FNO emulator of a stream-power model loses the valley network and needs sink-filling afterwards **[VERIFIED: https://esurf.copernicus.org/articles/13/563/2025/]**. Our toy run shows the same: after a 10-step rollout the predicted channel network matched the reference worse than simply keeping the initial network **[VERIFIED: `toy_learning.py`]**.
4. **Float inference was not bitwise reproducible on this single machine.** ONNX Runtime output changed with thread count for every exported model; PyTorch CPU output changed with thread count and with the CPU kernel set; GPU and CPU disagreed **[VERIFIED: `export_spike.py`]**. No mainstream runtime documents a cross-platform bitwise guarantee and several disclaim one (§4).

## 2. Measurements on this machine

Machine: Intel Core i9-14900F (24 cores, 32 threads), 62 GiB RAM, NVIDIA GeForce RTX 4080 SUPER 16,376 MiB, driver 620.73.04, Linux 7.3.6 (Fedora 44) **[VERIFIED: `results/environment.json`]**.
Software: CPython 3.12.13, torch 2.15.0+cu132, numpy 2.5.5, onnx 1.23.2, onnxruntime 1.32.0 (CPU wheel), onnxscript 0.7.2, neuraloperator 2.0.0, nvidia-physicsnemo 2.3.0, fastscapelib 0.3.0. The venv lives in the scratch directory and is 6.6 GiB.

Caveats that apply to every number below:

- Each configuration was run once. The machine was shared with other work (load average about 5 during the second numerical run), so treat differences under about 20% as noise.
- The numerical baseline is fastscapelib: a C++ core behind Python bindings, generic over grid types. It is not optimised Rust. It is the cost a surrogate must beat today and very likely an upper bound on what the engine's own solver would cost **[ASSUMPTION]**.
- Landlab was installed but not benchmarked (time box).
- All regeneration tables come from `benchmarks/make_tables.py`.

### 2.1 Numerical baseline

Setup: 400 m cells, dt = 20 kyr, K = 2e-5, m = 0.4, n = 1, uplift 1 mm/yr, random 0–1 m initial relief (worst case for pits), fixed-value borders, 100 steps, pinned to one core. Each step = flow routing with depression resolution, drainage-area accumulation, implicit stream-power solve, ADI hillslope diffusion. Ranges are the two runs **[VERIFIED: `bench_numerical.py`; `results/numerical_fastscapelib.json`, `results/numerical_fastscapelib_quiet.json`]**.

| Variant | Grid | Step total ms | Routing ms | Accumulate ms | SPL solve ms | Diffusion ms | 100 steps s | ns/cell/step |
|---|---|---|---|---|---|---|---|---|
| MST sink resolver + diffusion | 256² | 7.9–8.6 | 4.9–5.3 | 0.15–0.16 | 0.9–1.0 | 1.9–2.1 | 0.8–0.9 | 121–131 |
| MST sink resolver + diffusion | 512² | 46.2–50.5 | 29.5–32.7 | 0.92–0.93 | 4.5–4.8 | 11.0–11.7 | 4.6–5.0 | 176–192 |
| MST sink resolver + diffusion | 1024² | 239.9–261.1 | 149.1–159.8 | 4.36–4.94 | 20.3–22.0 | 64.9–72.8 | 24.0–26.1 | 229–249 |
| MST sink resolver + diffusion | 2048² | 1393.7–1545.8 | 796.9–873.3 | 25.21–28.94 | 92.8–102.8 | 471.4–532.5 | 139.4–154.6 | 332–369 |
| Priority-flood + diffusion | 1024² | 308.8–393.9 | 208.5–268.1 | 5.28–7.49 | 23.6–31.7 | 69.9–84.7 | 30.9–39.4 | 294–376 |
| MST, no diffusion | 1024² | 184.1–216.2 | 156.0–181.5 | 4.84–6.27 | 22.1–26.8 | — | 18.4–21.6 | 176–206 |

What the breakdown says:

- Routing dominates: 56–86% of the step depending on variant and grid. The implicit stream-power solve is 7–15%.
- The solve itself costs about 14–25 ns per cell. Per-cell cost of the whole step rises with grid size (121 → 369 ns), which looks like cache pressure rather than algorithmic growth **[ASSUMPTION]**.
- A 100-step evolution of a 1024² region takes 24–26 s on one core. Whether that is a player-facing problem depends on how many steps and what grid Tethys actually needs, which this study did not establish.

### 2.2 Surrogate inference

Models (`benchmarks/models.py`), 12 input channels, 2 output channels, batch 1:

- `fno_compact`: 4 layers, width 32, 12 modes, 2.4 M parameters, `torch.fft.rfft2`.
- `fno_compact_real`: the same operator with the truncated transform written as real matrix products (no FFT op, no complex dtype); agrees with `fno_compact` to 6.7e-8.
- `fno_medium`: width 64, 24 modes, 37.8 M parameters.
- `unet_small`: 3-level conv U-Net, 1.9 M parameters.

End-to-end = upload float32 input from host, forward, download output to host.

**GPU** **[VERIFIED: `bench_inference.py`, `results/inference_gpu.jsonl`]**

| Model | Grid | Forward ms fp32 | End-to-end ms fp32 | End-to-end ms fp16 autocast | Peak VRAM MiB fp32 | Peak VRAM MiB fp16 |
|---|---|---|---|---|---|---|
| fno_compact | 256² | 0.69 | 0.96 | 1.03 | 88 | 53 |
| fno_compact | 512² | 3.62 | 4.73 | 3.59 | 323 | 178 |
| fno_compact | 1024² | 24.23 | 28.40 | 25.45 | 1265 | 686 |
| fno_compact | 2048² | 102.06 | 124.61 | 112.22 | 5033 | 2715 |
| fno_compact_real | 1024² | 19.63 | 23.86 | 19.74 | 1266 | 686 |
| fno_medium | 256² | 1.51 | 1.80 | 1.68 | 233 | 224 |
| fno_medium | 1024² | 44.28 | 48.21 | 43.77 | 1530 | 1398 |
| fno_medium | 2048² | 182.36 | 205.27 | 186.83 | 5686 | 5159 |
| unet_small | 256² | 1.01 | 1.26 | 1.00 | 67 | 48 |
| unet_small | 512² | 3.61 | 4.71 | 3.12 | 309 | 170 |
| unet_small | 1024² | 17.76 | 21.71 | 14.56 | 959 | 659 |
| unet_small | 2048² | 78.42 | 100.89 | 73.89 | 3815 | 2615 |

In the FFT-based FNO the transform is kept in fp32 under autocast (half-precision cuFFT is limited to power-of-two sizes **[VERIFIED: https://docs.pytorch.org/docs/2.15/generated/torch.fft.rfft2.html]**), so fp16 helps it little.

**CPU, PyTorch** **[VERIFIED: `bench_inference.py`, `results/inference_cpu.jsonl`]**

| Model | Grid | 1 thread ms | 8 threads ms | 32 threads ms | Peak RSS MiB |
|---|---|---|---|---|---|
| fno_compact | 256² | 86 | 41 | 340 | 675 |
| fno_compact | 512² | 473 | 205 | 423 | 913 |
| fno_compact | 1024² | 2245 | 859 | 1112 | 1825 |
| fno_compact_real | 256² | 62 | 42 | 755 | 681 |
| fno_compact_real | 1024² | 1488 | 761 | 1394 | 1824 |
| fno_medium | 1024² | 4751 | 1821 | 1838 | 2409 |
| unet_small | 256² | 162 | 32 | 510 | 667 |
| unet_small | 512² | 792 | 197 | 622 | 920 |
| unet_small | 1024² | 4192 | 982 | 1284 | 1656 |

Using all 32 logical CPUs was slower than 8 threads in most cases on this hybrid P-core/E-core CPU. Peak RSS includes about 550–810 MiB that the process held before the first forward pass (PyTorch runtime, plus weights for the larger model).

### 2.3 Head to head

| Grid | Numerical full step, 1 core | of which SPL solve | FNO compact, GPU end-to-end | U-Net, GPU end-to-end | FNO compact, CPU 1 thread | U-Net, CPU 1 thread |
|---|---|---|---|---|---|---|
| 256² | 7.9–8.6 ms | 0.9–1.0 ms | 0.96 ms | 1.26 ms | 86 ms | 162 ms |
| 512² | 46–51 ms | 4.5–4.8 ms | 4.73 ms | 4.71 ms | 473 ms | 792 ms |
| 1024² | 240–261 ms | 20–22 ms | 28.4 ms | 21.7 ms | 2245 ms | 4192 ms |
| 2048² | 1394–1546 ms | 93–103 ms | 124.6 ms | 100.9 ms | not run | not run |

Reading it:

- On the GPU, one FNO inference costs about the same as the one-core stream-power solve at every size. It is 8–11× cheaper than the whole numerical step, but only a surrogate that also replaces routing could collect that, and it would be comparing a 320 W GPU with one CPU core running unoptimised reference code.
- On one CPU thread, the FNO is about 9–11× slower than the whole numerical step and about 60–110× slower than the solve it would replace. DESIGN §6.4 names the CPU-only server as a supported runtime.
- These are costs only. Nothing here says a model of this size is accurate enough.

### 2.4 Training throughput

Random data, one optimiser step at 256², AdamW + MSE **[VERIFIED: `bench_training.py`, `results/training_throughput*.json`]**. Largest batch that fit is shown; the next batch size up ran out of memory.

| Model | Precision | Batch | ms/iter | Samples/s | Peak VRAM MiB (allocated / reserved) |
|---|---|---|---|---|---|
| fno_compact | fp32 | 64 | 267.8 | 239 | 10799 / 12290 |
| fno_compact | fp16 autocast | any | fails | | |
| fno_compact_real | fp32 | 64 | 184.3 | 347 | 10817 / 11918 |
| fno_compact_real | fp16 autocast | 128 | 188.3 | 680 | 11078 / 12412 |
| fno_medium | fp32 | 32 | 252.1 | 127 | 7928 / 9692 |
| fno_medium_real | fp16 autocast | 64 | 186.6 | 343 | 8202 / 9602 |
| unet_small | fp32 | 64 | 246.7 | 259 | 10710 / 12184 |
| unet_small | fp16 autocast | 128 | 272.3 | 470 | 12098 / 14556 |

- Mixed-precision training of the complex-weight FNO fails in `GradScaler`: `"_amp_foreach_non_finite_check_and_unscale_cuda" not implemented for 'ComplexFloat'`. The real-valued form trains under autocast and was the fastest FNO variant here.
- **Extrapolation** (arithmetic from samples/s; excludes data loading, validation and rollout losses): one epoch of 10k samples is about 42 s for `fno_compact` fp32, 79 s for `fno_medium` fp32, 21 s for `unet_small` fp16. 100 epochs: about 70 min, 2.2 h and 35 min.
- These models train comfortably in 16 GB at 256². Hardware is not the constraint for 2D operators of this size.

### 2.5 Export and determinism spike

Input 1×12×256×256 float32 **[VERIFIED: `export_spike.py`, `export_dynamo_errors.py`; `results/export_spike.json`, `results/export_dynamo_errors.json`]**.

| Model | Legacy exporter (opset 17 and 20) | Dynamo exporter | ORT CPU max abs diff vs PyTorch | ORT CPU ms, 1 / 8 threads |
|---|---|---|---|---|
| fno_compact (rfft2, ours) | fails: `aten::fft_rfft2` not supported | fails: `slice_scatter does not support automatic differentiation for outputs with complex dtype` | — | — |
| neuraloperator 2.0.0 FNO | fails: `'dict' object has no attribute 'detach'` | fails: same `slice_scatter` complex error | — | — |
| PhysicsNeMo 2.3.0 FNO | fails: `aten::fft_rfft2` not supported | fails: no ONNX function for complex-valued `aten.einsum` | — | — |
| fno_compact_real | ok, 9.1 MiB | ok, 9.9 MiB | 1.0e-7 to 1.1e-7 | 92–136 / 46–67 |
| fno_medium_real | ok, 144 MiB | ok, 145 MiB | 1.1e-7 | 248–324 / 164–199 |
| unet_small | ok, 7.4 MiB | ok, 7.4 MiB | 7.5e-8 | 127–129 / 27–29 |

- No FFT-based FNO exported through `torch.onnx.export` with either exporter. PhysicsNeMo's own FNO metadata declares `onnx_cpu = False`, `onnx_gpu = False`, `amp = False` **[VERIFIED: `physicsnemo/models/fno/fno.py` in the installed 2.3.0 wheel]**. Its FFT module contains an export path that emits ONNX Runtime contrib ops `com.microsoft::Rfft/Irfft`, which ties the model to ORT **[VERIFIED: https://docs.nvidia.com/physicsnemo/latest/_modules/physicsnemo/nn/module/fft.html]**; this spike did not exercise that path.
- Because an FNO keeps only a few low modes, the transform can be written as a small dense matrix product. That form exported cleanly (ops: Conv, Einsum, Add, Sub, Mul, Neg, Gelu, Concat), needs no FFT operator in any runtime, and would be straightforward to hand-write in Rust. It bakes the grid size into the graph.
- ONNX Runtime CPU was within about 2× of PyTorch CPU in either direction for these models; it is not a route to closing the gap with the numerical solver.

**Determinism probes**

| Probe | fno_compact_real | unet_small | All six models |
|---|---|---|---|
| ORT CPU: bitwise identical across 1, 2, 8, 32 threads | no (2 distinct hashes, max abs 1.5e-8) | no (2 distinct hashes, max abs 7.5e-9) | no for every exported model |
| ORT CPU: same thread count, new session | identical | identical | identical |
| PyTorch CPU: 1 vs 32 threads | differs, 1.0e-7 | differs, 6.0e-8 | differs for all six |
| PyTorch CPU, 1 thread: default kernels vs SSE4.1-only (`ONEDNN_MAX_CPU_ISA`, `ATEN_CPU_CAPABILITY`, `MKL_ENABLE_INSTRUCTIONS`) | differs, 1.0e-7 | differs, 6.0e-8 | differs for all six |
| PyTorch CUDA: repeat run | identical | identical | identical |
| PyTorch CUDA vs CPU | differs, 4.0e-5 | differs, 8.0e-8 | differs for all six |

- The SSE4.1 probe is a stand-in for "a different CPU selects different kernels". It is not an ARM64 measurement; no ARM64 machine was available.
- The differences are small (output magnitudes were about 0.08–0.13), but the contract is byte identity, and a 1e-7 difference in elevation becomes a different block wherever a value sits on a quantisation boundary.
- The CUDA-vs-CPU gap for our FNO (4e-5 to 7e-5) and for the neuraloperator FNO (4.8e-3) is larger than rounding noise would suggest. I did not investigate the cause.

### 2.6 Toy learning test (indicative only, not a validation)

Setup: 64² grid, 24 fastscapelib trajectories (18 train, 6 test, split by trajectory), 198 training pairs, sample = (elevation, uplift field, log K) → elevation change over 100 kyr (5 numerical substeps). Each model trained for 150 s on the GPU. Dataset generation took 0.74 s **[VERIFIED: `toy_learning.py`, `results/toy_learning.json`]**.

| Metric (mean over 6 held-out trajectories) | FNO (w32, 12 modes) | U-Net small | Persistence | Uplift only, no erosion | Reference |
|---|---|---|---|---|---|
| One-step RMSE, m | 12.6 | 4.3 | 48.9 | 69.1 | 0 |
| 10-step rollout RMSE, m | 136.4 | 69.5 | 491.9 | 651.6 | 0 |
| Mean-elevation drift after 10 steps, m (reference change 415 m) | −40.0 (10% of change) | +6.0 (2.3%) | — | — | 0 |
| Spurious interior pits after 10 steps | 109 | 28 | — | — | 1.5 |
| Channel-mask IoU vs reference after numerical re-routing | 0.34 | 0.59 | 0.69 | — | 1 |

- Both models beat persistence on elevation error. That is the easy part: the regime is strongly transient and most of the change is smooth.
- Both do worse than persistence on the channel network after rollout, and both create many pits the reference does not have. This reproduces Roberts 2025 qualitatively.
- Mass is not conserved without a hard constraint.
- The small U-Net beat the FNO on every metric in this setup.
- Limits: 198 samples, one seed, tiny grid, no rollout loss, no drainage-area input, no tuning. It indicates where the difficulty lies; it does not show what a properly trained model could reach.

## 3. Research findings

### 3.1 PhysicsNeMo

| Question | Finding |
|---|---|
| Version and licence | 2.3.0, uploaded 2026-11-21; Apache-2.0; Python ≥3.11,<3.15; requires torch ≥2.13 **[VERIFIED: https://pypi.org/pypi/nvidia-physicsnemo/json]** |
| What it provides | FNO, DPOT, MeshGraphNet and variants, Transolver, DoMINO, FIGConvNet, AFNO, GraphCast, Pangu, FengWu, DLWP, diffusion U-Nets, DiT, TopoDiff; `physicsnemo.sym` for PDE residuals; datapipes; distributed training **[VERIFIED: https://github.com/NVIDIA/physicsnemo, https://docs.nvidia.com/physicsnemo/latest/overview.html]** |
| Install footprint | Core dependencies include `warp-lang`, `tensordict`, `timm`, `hydra-core`, `s3fs`, `h5py`. RAPIDS and DALI come only with the `cu12`/`cu13` extras; graph models need the `gnns` extra **[VERIFIED: PyPI JSON]** |
| Did it install and run here | Yes. Plain `pip install nvidia-physicsnemo` on Linux; its FNO ran on CPU and CUDA **[VERIFIED: `export_spike.py`]** |
| macOS / MPS / CPU-only | PyPI classifier says OS-independent; the install docs describe only Linux, Docker and CUDA extras and are silent on macOS and MPS **[VERIFIED: https://docs.nvidia.com/physicsnemo/latest/getting-started/installation.html]**. Not measured on Apple Silicon. |
| Closest examples | `cfd/darcy_fno`, `cfd/darcy_physics_informed` (PINO, DeepONet), `cfd/swe_nonlinear_pino`, `weather/corrdiff`, `weather/regional_weather_diffusion`, `weather/flood_modeling` **[VERIFIED: https://github.com/NVIDIA/physicsnemo/tree/main/examples]** |
| Landscape, erosion, tectonics, mantle, glacier examples or weights | None in the examples list. "Geophysics" there means full-waveform inversion and reservoir simulation. DESIGN's statement that no terrain-geology weights were identified stands for the repository; I did not search the NGC catalogue exhaustively. |
| CorrDiff | Regression U-Net plus diffusion on the residual. The recipe is marked deprecated in favour of `regional_weather_diffusion`. Quoted training: about 10 h on A100s for the mini dataset, about 5,000 A100 GPU-hours at continental-US scale; suggests at least about 50,000 samples for custom data **[VERIFIED: https://github.com/NVIDIA/physicsnemo/tree/main/examples/weather/corrdiff]**. The paper reports 128 H100s for 7 days, about 21,500 GPU-hours **[VERIFIED: https://arxiv.org/html/2309.15214v4]** |
| Export and deployment | The overview advertises "ONNX support" and links a `physicsnemo.deploy` page; that page returned 404 and the 2.3.0 wheel has no top-level `deploy` package **[VERIFIED: URL fetch; installed wheel listing]**. The FNO did not export with standard `torch.onnx.export` (§2.5). No TorchScript or TensorRT story is documented on the pages read. |
| DESIGN references [1]–[3] | All four URLs resolve and describe what DESIGN says they do **[VERIFIED]**. Reference [1]'s "deployment tooling" is weaker in practice than the wording suggests, per the row above. |

**Is it the right framework?** **[PROPOSAL]** Not for M5. The models M5 needs are about 170 lines of plain PyTorch (`benchmarks/models.py`), and the plain version exports where the framework's FNO does not. PhysicsNeMo's real value is in recipes this project would reach only at M6: conditional diffusion, MeshGraphNet on unstructured meshes, multi-GPU training. Adopt it then if the diffusion recipe saves work, not as the default for a single developer training a compact 2D operator. `neuraloperator` (MIT) is a lighter reference for FNO variants but has the same export limitation.

### 3.2 Neural surrogates in geomorphology and geodynamics

| Topic | What exists | Baseline and fairness |
|---|---|---|
| Stream-power LEM | One FNO paper (Roberts 2025): one-step map at Δt = 1 Myr, 128², Landlab data, a single synthetic setting. No quantitative error metrics; valleys smoothed or missing; sinks; disconnected D8 drainage unless filled; more training produced noise and negative topography **[VERIFIED: https://esurf.copernicus.org/articles/13/563/2025/]** | No measured speedup. The paper's own baselines: Landlab 24.3 s and FastScape 2.4 s for 50 Myr on a laptop. |
| Other LEM emulators | Nothing found for DeepONet, U-Net, GAN, diffusion or graph-network emulators of FastScape, goSPL, Badlands or Landlab with quantified rollout accuracy. A Badlands surrogate emulates the likelihood, not the terrain **[UNVERIFIED: https://gmd.copernicus.org/articles/13/2959/2020/]** | — |
| Flow routing as a learning target | Nothing found that learns drainage area or flow accumulation end to end as a replacement for the algorithm. Hydrography papers segment channels or directions with CNNs and then keep pit-filling and D8 for connectivity **[UNVERIFIED snippets]** | The numerical algorithms are linear or near-linear: Cordonnier et al. 2019 **[VERIFIED: https://esurf.copernicus.org/articles/7/549/2019/]**; serial Braun–Willett at 10,000² × 120 steps about 3,000 s, GPU version about 43× faster **[VERIFIED: https://ar5iv.labs.arxiv.org/html/1803.02977]** |
| Glacier flow (IGM) | 2022 CNN emulator: about 20× vs PISM hybrid, about 600× vs CfsFlow Stokes, about 1000× vs Elmer/Ice, on CPU, GPU a further 2–10×; velocity error under 9%; data 7–26 CPU-days, training 8–24 GPU-hours **[VERIFIED: Jouvet et al. 2022, Journal of Glaciology, Cambridge Core page]**. 2023 physics-informed version: about 140k-parameter CNN retrained online; without retraining the transient result was "very poor"; no headline speedup against their own solver **[VERIFIED: Jouvet & Cordonnier 2023, Cambridge Core page]** | The large factors are against Stokes solvers, which are genuinely expensive. Training cost excluded. IGM is GPL-3.0 and GPU-oriented **[VERIFIED: https://github.com/instructed-glacier-model/igm]** |
| Mantle convection | Agarwal 2021: 10,525 2D simulations for an autoencoder + LSTM **[VERIFIED: https://arxiv.org/abs/2108.10105v2]**. Agarwal 2025 hybrid: CNN replaces only the Stokes solve, numerical advection–diffusion kept, "up to 89×", hardware not stated in the abstract **[VERIFIED: https://arxiv.org/abs/2505.16041]** | Hundreds to thousands of reference simulations |
| ASPECT/LaMEM, thin-sheet, subduction surrogates | Nothing found with quantified speedups | — |
| Coastal morphodynamics | XBeach emulators exist **[UNVERIFIED]**; nothing found for pyDeltaRCM or Delft3D morphology | — |
| Terrain diffusion | Goslin's Terrain Diffusion: 0.66–1.72 s per 512² tile on an RTX 3090 Ti, about 2.2 GB VRAM, evaluated by FID only, no drainage-consistency metric **[VERIFIED: https://arxiv.org/html/2512.08309v3]** | Not a simulator |

**The structural problem.** Flow accumulation is a global, discontinuous function of topography: moving one cell across a divide reroutes a whole catchment. A smooth, band-limited network output cannot represent that, and the Roberts result and our toy run both show the symptom. The pattern that works in the literature is hybrid: keep the conservative and topological parts numerical and learn a local or elliptic sub-solve (IGM's velocity solve, Agarwal 2025's Stokes solve; List et al. 2024 find a network correcting a solver beats a pure network predictor **[VERIFIED: https://arxiv.org/abs/2402.12971]**). DESIGN §6.2 already adopts this pattern. The consequence it does not draw is that, in the surface model, the sub-solve left over after routing is the cheap part.

**Rollout stability, conservation, resolution.**

- Pushforward training and temporal bundling (Brandstetter et al. 2022) and PDE-Refiner (Lippe et al. 2023) address rollout drift; the latter costs several network passes per step **[VERIFIED: https://ar5iv.labs.arxiv.org/html/2202.03376, https://arxiv.org/abs/2308.05732]**.
- Hard conservation needs flux-form or projected outputs; a physics loss does not give it (DESIGN §6.1 says this correctly) **[VERIFIED: https://arxiv.org/abs/2302.11002]**.
- FNO "resolution invariance" has documented caveats: aliasing across discretisations (Bartolucci et al.) and discretisation mismatch error when training coarse and inferring fine **[VERIFIED: https://arxiv.org/abs/2305.19913, https://iclr.cc/virtual/2025/poster/30126]**.
- McGreivy & Hakim 2024: of 76 papers claiming an ML PDE solver beat a numerical method, 79% compared against a weak baseline; in 7 of 10 reproductions a stronger baseline beat the ML solver **[VERIFIED: https://arxiv.org/html/2407.07218v1]**. This is the reason every gate in the plan includes "numerical at a coarser timestep" as a control.

### 3.3 Rust runtimes without Python

| Runtime | State on 2026-12-10 | Relevance |
|---|---|---|
| `ort` (ONNX Runtime bindings) | 2.0.0-rc.15, still no stable 2.0; MIT OR Apache-2.0; binds ORT 1.31; CUDA, TensorRT, DirectML, CoreML, WebGPU providers **[VERIFIED: https://crates.io/api/v1/crates/ort, https://github.com/pykeio/ort/releases]** | Most complete. CPU library is 21–48 MB per platform uncompressed; the GPU Java artefact is 399 MB **[VERIFIED: Maven Central 1.32.0 jars]** |
| ONNX `DFT` in ORT | Listed for CPU, DirectML and WebGPU; no CUDA kernel (open issue since 2024-06); not in CoreML's supported list; a user reported it about 200× slower than PyTorch on CPU **[VERIFIED: https://raw.githubusercontent.com/microsoft/onnxruntime/main/docs/OperatorKernels.md, https://github.com/microsoft/onnxruntime/issues/21164, https://github.com/microsoft/onnxruntime/issues/32403]** | An FFT-based FNO in ORT is a poor path even if export worked |
| Burn | 0.22.1; CubeCL backends (CUDA, Metal, Vulkan, WebGPU) plus a pure-Rust "Flex" backend; has rfft/irfft; `burn-onnx` lists DFT, Conv, ConvTranspose, Einsum as supported **[VERIFIED: https://github.com/tracel-ai/burn/releases, https://github.com/tracel-ai/burn-onnx/blob/main/SUPPORTED-ONNX-OPS.md]** | Plausible pure-Rust route; docs silent on determinism |
| tract | 0.23.11; pure Rust; implements ONNX DFT/STFT **[VERIFIED: https://crates.io/api/v1/crates/tract-onnx, https://raw.githubusercontent.com/sonos/tract/main/onnx/src/ops/fft.rs]** | Smallest dependency; no determinism statement |
| candle | 0.11.1; ONNX evaluator lacks DFT and ConvTranspose **[VERIFIED: candle-onnx `eval.rs`]** | Would not load either benchmarked model as exported |
| wonnx | Last release 2023-09 **[VERIFIED: crates.io]** | Unmaintained |
| tch-rs / ExecuTorch | tch 0.27.0 needs libtorch; ExecuTorch needs a self-built C++ library **[VERIFIED: crates.io; ExecuTorch from a snippet]** | Heavy for a mod |

**Mod packaging.** Shipping ORT means native libraries per platform inside the JAR, roughly 100 MB across Linux, Windows and macOS for CPU only. A CUDA build adds hundreds of MB plus cuDNN, whose licence allows redistribution only as part of an application, with end-user terms consistent with NVIDIA's **[VERIFIED: https://docs.nvidia.com/deeplearning/cudnn/backend/latest/reference/eula.html]**. That needs legal review and is out of proportion for an optional feature. **[PROPOSAL]** If any inference ever runs in the engine, a hand-written kernel for one fixed small architecture is the proportionate choice.

## 4. Determinism

### 4.1 What the sources say

- PyTorch: results are "not guaranteed across PyTorch releases, individual commits, or different platforms" **[VERIFIED: https://docs.pytorch.org/docs/2.15/notes/randomness.html]**.
- cuDNN: "Across different architectures, no cuDNN routines guarantee bitwise reproducibility" **[VERIFIED: https://docs.nvidia.com/deeplearning/cudnn/backend/latest/developer/misc.html]**.
- ONNX Runtime: no cross-CPU, thread-count or version guarantee found in the docs; the only knob is "deterministic compute for GPU kernels where possible" **[VERIFIED: https://onnxruntime.ai/docs/api/java/ai/onnxruntime/OrtSession.SessionOptions.html]**.
- Integer quantisation is not automatically exact: the TFLite int8 spec says implementations may not be bit-exact **[VERIFIED: https://developers.google.com/edge/litert/models/quantization_spec]**. One preprint reports INT8 models byte-identical across ARM cores and argues x86 can differ because of saturating multiply-add **[VERIFIED: https://arxiv.org/abs/2607.23227]**.
- RepDL (Microsoft) gets bitwise-reproducible float32 across CPU and GPU with correctly rounded operations and fixed summation order; it is a Python research package covering a subset of ops **[VERIFIED: https://github.com/microsoft/RepDL]**. It shows the approach is possible, not that a library exists for Rust.
- Our own probes (§2.5) agree with all of this.

### 4.2 Policies

Standard Minecraft generates terrain on the server (integrated or dedicated) and sends chunks to clients, so client and server never need to agree on generated terrain **[ASSUMPTION about how the Tethys mod is used; not checked against the mod source]**. The exposure is elsewhere: regenerating a region after cache loss or on different hardware next to chunks already saved, sharing a seed between players, and the CI contract itself.

| Policy | What it means | Contract | Multiplayer and server implications | Cost |
|---|---|---|---|---|
| (i) Offline only, content-addressed artefacts | The network runs on the developer's or a server operator's machine; its output is stored and treated as data | Holds: the artefact is the truth, hashes are checked | Works for curated worlds or a server that persists what it generated. It cannot serve an effectively infinite world from a seed, which is the default product direction in VISION §2. The region cache stops being disposable and becomes part of the save. | Storage and distribution; no runtime dependency |
| (ii) Deterministic pure-Rust kernel on CPU | Fixed-order f32, no FMA contraction, no runtime SIMD dispatch, exact activation, same discipline as the engine | Holds if proven by cross-platform hashes; nothing found in the wild demonstrates this for x86-64 plus ARM64 | Same guarantees as the numerical path; works on a CPU-only server | Slower than the optimised CPU numbers in §2.2, which are already 9–10× the numerical step. Unmeasured. Restricts the architecture to simple conv nets or the real-valued FNO. |
| (iii) Non-canonical preview or accelerator | Network output is shown in the viewer or used as a first guess for a numerical solve, never written to a save | Holds: canonical output is numerical | No implication; a GPU is optional | Low. As a warm start it needs an iterative solver to warm; the implicit stream-power solve is direct, so there is little to accelerate. |
| (iv) Drop bitwise determinism for ML profiles | An ML profile is reproducible only on the same hardware and software | Broken for that profile | Seed sharing gives different worlds on different machines; a server migrated from x86 to ARM, or a cache rebuilt after a driver update, can produce seams against saved chunks unless every generated region is persisted, which collapses into (i) | Smallest engineering cost, largest product cost |

**[PROPOSAL]** Treat (iii) as free and always allowed. Treat (i) as the only acceptable way to put neural output into a world today. Decide on (ii) only after experiment E0b. Reject (iv): VISION §2 lists "trustworthy generation" as a pillar and DESIGN §8.1 forbids silent divergence.

## 5. Hardware feasibility

- **RTX 4080 SUPER:** compact and medium 2D FNOs and a small U-Net train within 16 GB at 256² at batch 32–128 (§2.4). Inference at 2048² needs 3.8–5.7 GiB in fp32 (§2.2). A CorrDiff-scale diffusion model is not in reach at the published budgets; a "mini" model might be **[ASSUMPTION]**.
- **M2 Max:** not measured. PyTorch main has a native MPS FFT (real-to-complex accepts float and half) **[VERIFIED: PyTorch source, `aten/src/ATen/native/mps/operations/FastFourierTransform.mm`]**; the AMP docs do not list MPS as an autocast device **[VERIFIED: https://docs.pytorch.org/docs/2.15/amp.html]**; MLX 0.32.5 has rfft2/irfft2 **[VERIFIED: https://ml-explore.github.io/mlx/build/html/python/fft.html]**. No published M2 Max vs 4080-class training comparison was found. Its honest role is Rust development, CPU dataset generation and the ARM64 leg of the determinism test.
- **Dataset generation** (extrapolation from §2.1): 1,000 trajectories × 100 steps at 256² is about 15 minutes on one core. That data is cheap to make is the same fact as the solver not being a bottleneck.

## 6. Verdict per DESIGN §6.1 candidate

| Candidate | Real numerical bottleneck? | Validated reference solver for data? | Determinism | Value to the player | Verdict |
|---|---|---|---|---|---|
| Surface-evolution FNO | No. The replaceable solve is 7–15% of the step and costs what one GPU inference costs | Yes (fastscapelib; later the Rust solver) | Float inference not reproducible; FFT form does not export | None visible: same terrain, at best slightly sooner | **Do not pursue as a speed play.** Close with experiment E1 or on this evidence |
| PINO-style surface model | Same | Same | Same | None | **No.** Depends on the row above; residual must cross non-differentiable routing |
| Regional deformation model | Unknown; no 3D solver in the project yet | Not yet (LaMEM/ASPECT runs do not exist here) | Offline only | Possibly better mountain belts, unproven | **Defer.** Research only after F2 reference runs exist |
| Orographic model | No. Linear FFT-based orographic models are cheap **[ASSUMPTION: not benchmarked here]** | Reanalysis exists, but is observational | Offline only | Low | **No** |
| Mantle surrogate | Not a shipped operator | No; published work used 10²–10⁴ simulations | Offline only | Indirect | **No.** Already "research only" in DESIGN |
| Coastal morphodynamics operator | Unknown until the deterministic coastal baseline exists | Not yet | Offline only | Potentially high, but the numerical version must come first | **Defer** |
| Glacier operator | Plausible. Higher-order ice flow is expensive, and IGM is the one clear success in this field | Not in the project; IGM is GPL-3.0 | Offline or preview; the 2023 method needs online retraining on a GPU | High if fjords and U-valleys are wanted | **Conditional.** Only if a numerical ice solver proves too slow; a shallow-ice solver may be enough |
| Plume/melt operator | No | No | — | Low | **No** |
| Conditional diffusion (refinement) | Not a speed question; it is a quality question | Self-supervised from the fine-resolution solver, plus DEMs for morphology | Sampling cannot be canonical; policy (i) or (iii) only | Potentially the highest: visible detail | **Worth a gated experiment**, after a deterministic regression version (E2) and against Baseline A |

## 7. Challenges to DESIGN.md

1. **§9 "≥2× end-to-end speedup of the targeted operator workflow" is not a meaningful hurdle for the surface operator.** Measured, the targeted operator is a minority of the step, so the hurdle is unreachable by replacing it and trivially reachable only by replacing routing, which §6.2 forbids for good reason. **[PROPOSAL]** Replace it with: the candidate must beat *the numerical solver run at a coarser timestep or grid* at equal error and equal hardware, on end-to-end time including validation.
2. **§6.1 puts the surface FNO first because it is the easiest to train, not because it is the most useful.** The reference solver is cheap, which makes data easy and the surrogate pointless. Order the candidates by measured bottleneck or by visible quality gain. On that ordering, refinement comes first and the surface FNO comes last.
3. **§1 and M5 name PhysicsNeMo as the training framework before any need for it is shown.** For M5 it adds dependencies and an FNO that does not export. **[PROPOSAL]** Rename M5 to a framework-neutral "neural pilot" and choose the framework per experiment.
4. **§6.4 treats export as a spike that might fail; it did fail for every FFT-based FNO tried.** The design should state the constraint directly: runtime models must be real-valued and built from operators the chosen kernel implements, which favours conv networks or the truncated-transform FNO.
5. **§8.1 says ML profiles "may be limited to precomputed, content-addressed artefacts".** For an effectively infinite seeded world that is not a limitation, it is a different product (curated or server-persisted worlds). The design should say which of the four policies in §4.2 applies, because the answer decides whether refinement can ever be part of default generation.
6. **§6.2's rejection-and-fallback loop has a determinism hole.** If a surrogate proposal is accepted on one machine and rejected on another because of a 1e-7 difference near a threshold, the two machines commit different states. Under policy (ii) the validation must also be bit-exact; under (i) the accept/reject decision must be stored in the artefact.
7. **§6.3 item 4 proposes training on 128² or 256² patches with halos.** For an FNO this conflicts with the tiling requirement in §7.2: spectral layers are global and periodic, so tile outputs are not independent of tile extent. A conv network with a halo at least its receptive field is seam-free by construction.
8. **The CPU-only server in §6.4 and the neural path do not fit together.** On one CPU thread the benchmarked networks are 9–20× slower than the whole numerical step at 256²–1024². "Inference optional" in practice means "inference absent" on that platform.
9. **What the design gets right and should keep:** numerical reference first; routing, conservation and commit authority stay deterministic; the surrogate proposes and the coordinator disposes; diffusion is a visual track, not a time integrator; M6 may fail without harming the product.

## 8. Where a neural component could earn its place

**[PROPOSAL]** In order:

1. **Nowhere, for the first playable milestones.** M1–M4 do not need it, and the measurements give no reason to start M5 "in parallel after M1".
2. **Learned refinement of coarse terrain**, first as a deterministic conv regression and only then as conditional diffusion, judged on blind visual comparison against the deterministic amplification baseline and on preserved drainage. This is a quality bet, not a performance bet.
3. **An emulator for a genuinely expensive solve**, if one appears. Glacier ice flow is the only candidate with published evidence, and only if the project needs more than shallow-ice physics.

## 9. Open questions

1. What grid size and step count does a real Tethys region preparation use, and how long does the current engine take? Without that, "is 25 s per 100 steps at 1024² a problem" has no answer.
2. Which determinism policy does the owner accept for a neural layer? (§4.2)
3. Can a fixed-order pure-Rust conv kernel be byte-identical on x86-64 and ARM64, and at what cost? (Experiment E0b)
4. How much faster than fastscapelib is, or will be, the engine's own routing and solve? If much faster, every ratio in §2.3 moves further against the surrogate.
5. Is the CUDA-vs-CPU disagreement of 4e-5 for the FNO a precision setting (for example TF32) or something else? Not investigated.
6. Licences: fastscapelib is GPL-3.0 **[VERIFIED: package metadata]** and IGM is GPL-3.0. Using them as offline references to generate training data for a closed-source project needs the owner's legal view; training only on the project's own Rust solver avoids the question.
7. The NGC catalogue was not searched exhaustively for pretrained terrain or geology models.

## 10. Files

| File | Purpose |
|---|---|
| `benchmarks/models.py` | FNO (FFT and real-valued) and U-Net definitions |
| `benchmarks/bench_numerical.py` | Numerical baseline |
| `benchmarks/bench_inference.py`, `run_inference_matrix.sh` | Inference latency and memory |
| `benchmarks/bench_training.py` | Training throughput |
| `benchmarks/export_spike.py`, `export_dynamo_errors.py` | ONNX export, ORT parity, determinism probes |
| `benchmarks/toy_learning.py` | Toy learning test |
| `benchmarks/make_tables.py` | Regenerates the tables above from `results/` |
| `benchmarks/results/*.json`, `*.jsonl` | Raw results, including `environment.json` |

The venv, exported ONNX files and the toy dataset are under `/tmp/claude-1000/s/455378919419/scratchpad/ai/` and are not in the repository.
