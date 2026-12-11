"""Surrogate forward-pass latency + peak memory. One configuration per process
(so thread counts and peak RSS are clean); run_all.sh drives the matrix.

  python bench_inference.py --model fno_compact --n 512 --device cuda --amp 0
  python bench_inference.py --model unet_small --n 512 --device cpu --threads 1

Reports: pure forward latency (median), end-to-end latency including
host->device upload of the float32 input and device->host download of the
output, peak VRAM (torch allocator) or peak process RSS.
"""
import argparse, json, os, resource, statistics, sys, time

ap = argparse.ArgumentParser()
ap.add_argument("--model", required=True)
ap.add_argument("--n", type=int, required=True)
ap.add_argument("--device", default="cuda")
ap.add_argument("--threads", type=int, default=0)
ap.add_argument("--amp", type=int, default=0)
ap.add_argument("--reps", type=int, default=0)
a = ap.parse_args()
if a.device == "cpu" and a.threads:
    os.environ["OMP_NUM_THREADS"] = str(a.threads)
    os.environ["MKL_NUM_THREADS"] = str(a.threads)

import numpy as np
import torch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from models import build, n_params

if a.device == "cpu" and a.threads:
    torch.set_num_threads(a.threads)
    torch.set_num_interop_threads(1)

torch.manual_seed(0)
dev = torch.device(a.device)
model = build(a.model).to(dev).eval()
x_np = np.random.default_rng(0).standard_normal((1, 12, a.n, a.n), dtype=np.float32)
rss0 = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024


def sync():
    if dev.type == "cuda":
        torch.cuda.synchronize()


def fwd(x):
    with torch.inference_mode():
        if a.amp:
            with torch.autocast(dev.type, dtype=torch.float16):
                return model(x)
        return model(x)


res = {"model": a.model, "params": n_params(model), "n": a.n, "device": a.device, "amp_fp16": bool(a.amp),
       "threads": (torch.get_num_threads() if a.device == "cpu" else None), "torch": torch.__version__}
try:
    x = torch.from_numpy(x_np).to(dev)
    for _ in range(3):
        fwd(x)
    sync()
    if dev.type == "cuda":
        torch.cuda.reset_peak_memory_stats()
    t0 = time.perf_counter(); fwd(x); sync(); probe = time.perf_counter() - t0
    reps = a.reps or int(max(5, min(100, 4.0 / max(probe, 1e-4))))
    pure, e2e = [], []
    for _ in range(reps):
        t0 = time.perf_counter(); y = fwd(x); sync(); pure.append(time.perf_counter() - t0)
    for _ in range(reps):
        t0 = time.perf_counter()
        xd = torch.from_numpy(x_np).to(dev)
        y = fwd(xd).float().cpu().numpy()
        e2e.append(time.perf_counter() - t0)
    res.update(reps=reps, forward_ms_median=1e3 * statistics.median(pure), forward_ms_min=1e3 * min(pure),
               forward_ms_p90=1e3 * sorted(pure)[int(0.9 * (reps - 1))],
               end_to_end_ms_median=1e3 * statistics.median(e2e), ok=True,
               out_finite=bool(np.isfinite(y).all()))
    if dev.type == "cuda":
        res["peak_vram_alloc_mib"] = torch.cuda.max_memory_allocated() / 2**20
        res["peak_vram_reserved_mib"] = torch.cuda.max_memory_reserved() / 2**20
    else:
        res["peak_rss_mib"] = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / 1024
        res["rss_before_model_run_mib"] = rss0
except Exception as e:  # record failures verbatim, never fake
    res.update(ok=False, error=f"{type(e).__name__}: {str(e)[:400]}")
print(json.dumps(res))
