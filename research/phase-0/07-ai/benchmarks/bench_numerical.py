"""Numerical baseline: implicit stream-power step incl. flow routing + depression handling.

fastscapelib (C++ core, Python bindings): SingleFlowRouter + MSTSinkResolver,
flow accumulation, implicit SPLEroder, optional DiffusionADIEroder.
Run pinned to one core:  taskset -c 0 python bench_numerical.py --out results/numerical_fastscapelib.json

This is a Python-wrapped C++ reference, NOT optimised Rust; it is the cost a
surrogate has to beat, and an upper bound on what a tuned Rust kernel should cost.
"""
import argparse, json, os, platform, statistics, time

os.environ.setdefault("OMP_NUM_THREADS", "1")
import numpy as np
import fastscapelib as fs


def run(n, nsteps, dx=400.0, dt=2e4, k=2e-5, m=0.4, uplift=1e-3, diffusion=True, seed=0, sink="mst"):
    rng = np.random.default_rng(seed)
    grid = fs.RasterGrid.from_length([n, n], [n * dx, n * dx], fs.NodeStatus.FIXED_VALUE)
    ops = [fs.SingleFlowRouter()]
    if sink == "mst":
        ops.append(fs.MSTSinkResolver())
    elif sink == "pflood":
        ops = [fs.PFloodSinkResolver(), fs.SingleFlowRouter()]
    graph = fs.FlowGraph(grid, ops)
    spl = fs.SPLEroder(graph, k_coef=k, area_exp=m, slope_exp=1, tolerance=1e-5)
    dif = fs.DiffusionADIEroder(grid, 0.01) if diffusion else None
    h = rng.random(grid.shape)  # random initial relief: worst case for pits
    up = np.full(grid.shape, uplift)
    up[0, :] = up[-1, :] = up[:, 0] = up[:, -1] = 0.0
    t = {"route": [], "accumulate": [], "spl": [], "diffusion": [], "total": []}
    for _ in range(nsteps):
        t0 = time.perf_counter()
        hu = h + dt * up
        graph.update_routes(hu)
        t1 = time.perf_counter()
        area = graph.accumulate(1.0)
        t2 = time.perf_counter()
        e = spl.erode(hu, area, dt)
        t3 = time.perf_counter()
        d = dif.erode(hu - e, dt) if dif is not None else 0.0
        t4 = time.perf_counter()
        h = hu - e - d
        t5 = time.perf_counter()
        t["route"].append(t1 - t0)
        t["accumulate"].append(t2 - t1)
        t["spl"].append(t3 - t2)
        t["diffusion"].append(t4 - t3)
        t["total"].append(t5 - t0)
    out = {"n": n, "cells": n * n, "nsteps": nsteps, "sink_resolver": sink, "diffusion": diffusion,
           "evolution_wall_s": sum(t["total"]), "final_mean_elev_m": float(h.mean()), "final_max_elev_m": float(h.max())}
    for key, v in t.items():
        out[f"{key}_ms_mean"] = 1e3 * statistics.fmean(v)
        out[f"{key}_ms_median"] = 1e3 * statistics.median(v)
        out[f"{key}_ms_first"] = 1e3 * v[0]
        out[f"{key}_ms_last10_mean"] = 1e3 * statistics.fmean(v[-10:])
    out["ns_per_cell_step_mean"] = 1e9 * statistics.fmean(t["total"]) / (n * n)
    return out


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--sizes", type=int, nargs="+", default=[256, 512, 1024, 2048])
    ap.add_argument("--steps", type=int, default=100)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    res = {"library": "fastscapelib", "version": fs.__version__, "numpy": np.__version__,
           "python": platform.python_version(), "affinity": sorted(os.sched_getaffinity(0)),
           "params": "dx=400 m, dt=2e4 yr, K=2e-5, m=0.4, n=1, U=1e-3 m/yr, D=0.01 m2/yr, random initial relief 0-1 m, fixed-value borders",
           "runs": []}
    for sink in ["mst", "pflood"]:
        for n in a.sizes:
            r = run(n, a.steps, sink=sink)
            print(json.dumps(r))
            res["runs"].append(r)
    # no-diffusion variant, MST only
    for n in a.sizes:
        r = run(n, a.steps, diffusion=False)
        print(json.dumps(r))
        res["runs"].append(r)
    json.dump(res, open(a.out, "w"), indent=1)
