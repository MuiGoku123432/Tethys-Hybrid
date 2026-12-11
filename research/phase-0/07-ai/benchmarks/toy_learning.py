"""TOY indicative learning test (NOT a validation). ~10 minutes total.

Data: fastscapelib trajectories at 64^2 (dx=400 m). Each macro-step = 5 implicit
SPL+diffusion steps of dt=2e4 yr (1e5 yr). Sample = (h_t, U, log10 K) -> h_{t+1}-h_t.
Split by whole trajectory. Models: compact FNO and small U-Net, each trained for
a fixed wall-clock budget on the GPU. Metrics on held-out trajectories:
one-step RMSE vs persistence, 10-step autoregressive rollout RMSE, mean-elevation
(mass) drift, spurious pits, and channel-network IoU after numerical re-routing.
"""
import argparse, json, os, sys, time
import numpy as np
import torch
import fastscapelib as fs

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from models import FNO2d, UNetSmall, n_params

ap = argparse.ArgumentParser()
ap.add_argument("--out", required=True)
ap.add_argument("--data", required=True, help="scratch .npz path for the dataset (kept out of the repo)")
ap.add_argument("--n", type=int, default=64)
ap.add_argument("--traj", type=int, default=24)
ap.add_argument("--budget_s", type=float, default=150.0)
a = ap.parse_args()
N, DX, DT, SUB, SPIN, NPAIR = a.n, 400.0, 2e4, 5, 5, 11


def smooth_field(rng, n, lo, hi, cut=4):
    f = np.fft.rfft2(rng.standard_normal((n, n)))
    ky = np.fft.fftfreq(n)[:, None] * n
    kx = np.fft.rfftfreq(n)[None, :] * n
    f *= np.exp(-(ky**2 + kx**2) / (2 * cut**2))
    g = np.fft.irfft2(f, s=(n, n))
    g = (g - g.min()) / (g.max() - g.min())
    return lo + (hi - lo) * g


class Solver:
    def __init__(self, n):
        self.grid = fs.RasterGrid.from_length([n, n], [n * DX, n * DX], fs.NodeStatus.FIXED_VALUE)
        self.graph = fs.FlowGraph(self.grid, [fs.SingleFlowRouter(), fs.MSTSinkResolver()])
        self.dif = fs.DiffusionADIEroder(self.grid, 0.01)

    def step(self, h, up, k, nsub=1):
        spl = fs.SPLEroder(self.graph, k_coef=float(k), area_exp=0.4, slope_exp=1, tolerance=1e-5)
        for _ in range(nsub):
            hu = h + DT * up
            self.graph.update_routes(hu)
            area = self.graph.accumulate(1.0)
            e = spl.erode(hu, area, DT)
            h = hu - e - self.dif.erode(hu - e, DT)
        return h

    def area(self, h):
        self.graph.update_routes(h)
        return self.graph.accumulate(1.0)


def gen(seed):
    rng = np.random.default_rng(seed)
    up = smooth_field(rng, N, 0.2e-3, 2e-3)
    up[0, :] = up[-1, :] = up[:, 0] = up[:, -1] = 0.0
    k = 10 ** rng.uniform(-5, -4.3)
    s = Solver(N)
    h = rng.random((N, N))
    h = s.step(h, up, k, SPIN)
    states = [h]
    for _ in range(NPAIR):
        h = s.step(h, up, k, SUB)
        states.append(h)
    return np.stack(states), up, k


t0 = time.perf_counter()
if os.path.exists(a.data):
    d = np.load(a.data); H, U, K = d["H"], d["U"], d["K"]; gen_s = float(d["gen_s"])
else:
    out = [gen(s) for s in range(a.traj)]
    H = np.stack([o[0] for o in out]); U = np.stack([o[1] for o in out]); K = np.array([o[2] for o in out])
    gen_s = time.perf_counter() - t0
    np.savez(a.data, H=H, U=U, K=K, gen_s=gen_s)
ntr = int(0.75 * a.traj)
h_scale = float(H[:ntr].std())
dh_scale = float(np.diff(H[:ntr], axis=1).std())
print(f"dataset: {a.traj} traj x {NPAIR} pairs, gen {gen_s:.1f}s, h_scale {h_scale:.1f} m, dh_scale {dh_scale:.2f} m")


def feats(h, up, k):  # numpy [.., N, N] -> [.., 3, N, N]
    return np.stack([h / h_scale, up / 1e-3, np.broadcast_to(np.log10(k) + 4.65, h.shape)], axis=-3).astype(np.float32)


def pairs(idx):
    X, Y = [], []
    for i in idx:
        for t in range(NPAIR):
            X.append(feats(H[i, t], U[i], K[i])); Y.append(((H[i, t + 1] - H[i, t]) / dh_scale)[None].astype(np.float32))
    return torch.tensor(np.stack(X)), torch.tensor(np.stack(Y))


dev = torch.device("cuda")
Xtr, Ytr = (t.to(dev) for t in pairs(range(ntr)))
test_idx = list(range(ntr, a.traj))


def pits(h):
    c = h[1:-1, 1:-1]
    nb = [h[1 + dy : h.shape[0] - 1 + dy, 1 + dx : h.shape[1] - 1 + dx] for dy in (-1, 0, 1) for dx in (-1, 0, 1) if (dy, dx) != (0, 0)]
    return int(np.all([c < q for q in nb], axis=0).sum())


def evaluate(model):
    model.eval()
    solver = Solver(N)
    cell = DX * DX
    r = {"one_step_rmse_m": [], "persist_one_step_rmse_m": [], "uplift_only_one_step_rmse_m": [], "uplift_only_roll10_rmse_m": [], "roll10_rmse_m": [], "persist_roll10_rmse_m": [],
         "roll10_mean_elev_drift_m": [], "ref_mean_elev_change_10_m": [], "pits_pred": [], "pits_ref": [],
         "channel_iou_roll10": [], "channel_iou_persist": [], "roll_rmse_by_step_m": []}
    with torch.inference_mode():
        for i in test_idx:
            for t in range(NPAIR):
                x = torch.tensor(feats(H[i, t], U[i], K[i]))[None].to(dev)
                pred = H[i, t] + model(x)[0, 0].cpu().numpy().astype(np.float64) * dh_scale
                r["one_step_rmse_m"].append(float(np.sqrt(((pred - H[i, t + 1]) ** 2).mean())))
                r["persist_one_step_rmse_m"].append(float(np.sqrt(((H[i, t] - H[i, t + 1]) ** 2).mean())))
                # trivial physics-free baseline: apply uplift, no erosion at all
                r["uplift_only_one_step_rmse_m"].append(float(np.sqrt(((H[i, t] + U[i] * SUB * DT - H[i, t + 1]) ** 2).mean())))
            h = H[i, 0].copy(); by = []
            for t in range(10):
                x = torch.tensor(feats(h, U[i], K[i]))[None].to(dev)
                h = h + model(x)[0, 0].cpu().numpy().astype(np.float64) * dh_scale
                by.append(float(np.sqrt(((h - H[i, t + 1]) ** 2).mean())))
            ref = H[i, 10]
            r["roll_rmse_by_step_m"].append(by)
            r["roll10_rmse_m"].append(by[-1])
            r["persist_roll10_rmse_m"].append(float(np.sqrt(((H[i, 0] - ref) ** 2).mean())))
            r["uplift_only_roll10_rmse_m"].append(float(np.sqrt(((H[i, 0] + 10 * U[i] * SUB * DT - ref) ** 2).mean())))
            r["roll10_mean_elev_drift_m"].append(float(h.mean() - ref.mean()))
            r["ref_mean_elev_change_10_m"].append(float(ref.mean() - H[i, 0].mean()))
            r["pits_pred"].append(pits(h)); r["pits_ref"].append(pits(ref))
            thr = 50 * cell
            cr = solver.area(ref) > thr
            cp = solver.area(h) > thr
            c0 = solver.area(H[i, 0]) > thr
            r["channel_iou_roll10"].append(float((cr & cp).sum() / max(1, (cr | cp).sum())))
            r["channel_iou_persist"].append(float((cr & c0).sum() / max(1, (cr | c0).sum())))
    s = {k: (float(np.mean(v)) if k != "roll_rmse_by_step_m" else np.mean(np.array(v), axis=0).tolist()) for k, v in r.items()}
    s["roll10_abs_mass_drift_frac_of_ref_change"] = float(
        np.mean(np.abs(r["roll10_mean_elev_drift_m"])) / max(1e-9, np.mean(np.abs(r["ref_mean_elev_change_10_m"]))))
    return s


def train(model, budget):
    model.to(dev).train()
    opt = torch.optim.AdamW(model.parameters(), 2e-3, weight_decay=1e-5)
    g = torch.Generator(device=dev).manual_seed(0)
    t0 = time.perf_counter(); it = 0; loss = None
    while time.perf_counter() - t0 < budget:
        idx = torch.randint(0, Xtr.shape[0], (16,), device=dev, generator=g)
        x, y = Xtr[idx], Ytr[idx]
        kk = it % 8  # D4 augmentation (operator is equivariant on a square fixed-border domain)
        if kk >= 4:
            x, y = x.flip(-1), y.flip(-1)
        x, y = torch.rot90(x, kk % 4, (-2, -1)), torch.rot90(y, kk % 4, (-2, -1))
        for gparam in opt.param_groups:
            gparam["lr"] = 2e-3 * 0.5 * (1 + np.cos(np.pi * min(1.0, (time.perf_counter() - t0) / budget)))
        opt.zero_grad(set_to_none=True)
        loss = torch.nn.functional.mse_loss(model(x), y)
        loss.backward(); opt.step(); it += 1
    return it, float(loss.detach())


res = {"label": "TOY indicative result, not a validation", "n": N, "trajectories": a.traj, "train_traj": ntr,
       "test_traj": len(test_idx), "train_pairs": int(Xtr.shape[0]), "macro_step_years": SUB * DT,
       "dataset_generation_s": gen_s, "h_scale_m": h_scale, "dh_scale_m": dh_scale, "budget_s_per_model": a.budget_s,
       "torch": torch.__version__, "fastscapelib": fs.__version__, "models": {}}
for name, mk in {"fno_w32_m12": lambda: FNO2d(3, 1, 32, 12, 4), "unet_small": lambda: UNetSmall(3, 1, 32)}.items():
    torch.manual_seed(0)
    model = mk()
    it, last = train(model, a.budget_s)
    ev = evaluate(model)
    ev.update(params=n_params(model), train_iters=it, last_train_loss_norm=last)
    res["models"][name] = ev
    print(name, json.dumps(ev))
json.dump(res, open(a.out, "w"), indent=1)
