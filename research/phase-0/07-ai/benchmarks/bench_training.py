"""Training THROUGHPUT only (random data, no learning claims): seconds/iteration
and peak VRAM for one optimizer step (forward + MSE + backward + AdamW) at 256^2.

  python bench_training.py --out results/training_throughput.json
"""
import argparse, json, os, statistics, sys, time
import torch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from models import build, n_params

ap = argparse.ArgumentParser()
ap.add_argument("--out", required=True)
ap.add_argument("--n", type=int, default=256)
ap.add_argument("--models", nargs="+", default=["fno_compact", "fno_medium", "unet_small"])
a = ap.parse_args()
dev = torch.device("cuda")
runs = []
for name in a.models:
    for amp in [0, 1]:
        for bs in [4, 8, 16, 32, 64, 128]:
            torch.cuda.empty_cache(); torch.cuda.reset_peak_memory_stats()
            r = {"model": name, "n": a.n, "batch": bs, "amp_fp16": bool(amp)}
            try:
                torch.manual_seed(0)
                model = build(name).to(dev).train()
                r["params"] = n_params(model)
                opt = torch.optim.AdamW(model.parameters(), 1e-3)
                scaler = torch.amp.GradScaler("cuda", enabled=bool(amp))
                x = torch.randn(bs, 12, a.n, a.n, device=dev)
                y = torch.randn(bs, 2, a.n, a.n, device=dev)
                ts = []
                for i in range(25):
                    t0 = time.perf_counter()
                    opt.zero_grad(set_to_none=True)
                    with torch.autocast("cuda", dtype=torch.float16, enabled=bool(amp)):
                        loss = torch.nn.functional.mse_loss(model(x).float(), y)
                    scaler.scale(loss).backward()
                    scaler.step(opt); scaler.update()
                    torch.cuda.synchronize()
                    if i >= 5:
                        ts.append(time.perf_counter() - t0)
                r.update(ok=True, s_per_iter_median=statistics.median(ts), samples_per_s=bs / statistics.median(ts),
                         peak_vram_alloc_mib=torch.cuda.max_memory_allocated() / 2**20,
                         peak_vram_reserved_mib=torch.cuda.max_memory_reserved() / 2**20,
                         loss_finite=bool(torch.isfinite(loss)))
                del model, opt, x, y, loss
            except Exception as e:
                r.update(ok=False, error=f"{type(e).__name__}: {str(e)[:300]}")
                model = opt = x = y = loss = None
            print(json.dumps(r)); runs.append(r)
            if not r["ok"]:
                break
json.dump({"torch": torch.__version__, "gpu": torch.cuda.get_device_name(0), "runs": runs}, open(a.out, "w"), indent=1)
