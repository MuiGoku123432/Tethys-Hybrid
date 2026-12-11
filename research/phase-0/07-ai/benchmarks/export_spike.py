"""E0 spike: ONNX export (legacy TorchScript exporter and dynamo exporter) of
FNO variants + U-Net control, ONNX Runtime CPU parity/latency, and determinism
probes (thread count, repeated runs, restricted CPU instruction set, GPU).

  python export_spike.py --work /scratch/export --out results/export_spike.json
  python export_spike.py --dump MODEL OUT.npy     (internal: used for ISA probe)
"""
import argparse, hashlib, json, os, subprocess, sys, time, traceback, statistics

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
N = 256


def make(name):
    import torch
    from models import build, FNO2dReal
    torch.manual_seed(0)
    if name.endswith("_real"):
        return FNO2dReal.from_complex(build(name[: -len("_real")])).eval()
    if name == "neuralop_fno":
        from neuralop.models import FNO
        return FNO(n_modes=(12, 12), in_channels=12, out_channels=2, hidden_channels=32, n_layers=4).eval()
    if name == "physicsnemo_fno":
        from physicsnemo.models.fno import FNO
        return FNO(in_channels=12, out_channels=2, dimension=2, latent_channels=32, num_fno_layers=4,
                   num_fno_modes=12, padding=8).eval()
    return build(name).eval()


def inp():
    import numpy as np
    return np.random.default_rng(1).standard_normal((1, 12, N, N), dtype=np.float32)


if len(sys.argv) > 1 and sys.argv[1] == "--dump":
    import numpy as np, torch
    if len(sys.argv) > 4:
        torch.set_num_threads(int(sys.argv[4]))
    with torch.inference_mode():
        y = make(sys.argv[2])(torch.from_numpy(inp())).numpy()
    np.save(sys.argv[3], y)
    sys.exit(0)

ap = argparse.ArgumentParser()
ap.add_argument("--work", required=True)
ap.add_argument("--out", required=True)
a = ap.parse_args()
os.makedirs(a.work, exist_ok=True)

import numpy as np, torch, onnx, onnxruntime as ort

sha = lambda arr: hashlib.sha256(np.ascontiguousarray(arr).tobytes()).hexdigest()[:16]
x_np = inp()
x = torch.from_numpy(x_np)
report = {"torch": torch.__version__, "onnx": onnx.__version__, "onnxruntime": ort.__version__,
          "ort_providers_available": ort.get_available_providers(), "input": f"1x12x{N}x{N} float32", "models": {}}


def ort_run(path, threads, reps=1, providers=("CPUExecutionProvider",)):
    so = ort.SessionOptions()
    so.intra_op_num_threads = threads
    so.inter_op_num_threads = 1
    s = ort.InferenceSession(path, so, providers=list(providers))
    name = s.get_inputs()[0].name
    s.run(None, {name: x_np})
    ts = []
    for _ in range(reps):
        t0 = time.perf_counter(); y = s.run(None, {name: x_np})[0]; ts.append(time.perf_counter() - t0)
    return y, 1e3 * statistics.median(ts), s.get_providers()


for name in ["fno_compact", "fno_compact_real", "fno_medium_real", "neuralop_fno", "physicsnemo_fno", "unet_small"]:
    m = {}
    report["models"][name] = m
    try:
        model = make(name)
    except Exception as e:
        m["build_error"] = f"{type(e).__name__}: {str(e)[:300]}"
        continue
    with torch.no_grad():  # no_grad (not inference_mode): cached tensors must stay exportable
        ref = model(x).numpy()
        torch.set_num_threads(1); y1 = model(x).numpy()
        torch.set_num_threads(32); y32 = model(x).numpy(); y32b = model(x).numpy()
    m["torch_cpu_sha_1thread"] = sha(y1)
    m["torch_cpu_bitwise_1_vs_32_threads"] = bool(np.array_equal(y1, y32))
    m["torch_cpu_maxabs_1_vs_32_threads"] = float(np.abs(y1 - y32).max())
    m["torch_cpu_bitwise_repeat_32_threads"] = bool(np.array_equal(y32, y32b))
    m["output_abs_max"] = float(np.abs(ref).max())
    if name == "fno_compact_real":
        with torch.no_grad():
            yc = make("fno_compact")(x).numpy()
        m["maxabs_vs_complex_fft_fno"] = float(np.abs(yc - ref).max())
    if torch.cuda.is_available():
        try:
            with torch.no_grad():
                mc = make(name).cuda()  # fresh instance (same seed => same weights); avoids CPU-cached grids
                g1 = mc(x.cuda()).cpu().numpy(); g2 = mc(x.cuda()).cpu().numpy(); del mc
            m["torch_cuda_bitwise_repeat"] = bool(np.array_equal(g1, g2))
            m["torch_cuda_vs_cpu_maxabs"] = float(np.abs(g1 - ref).max())
            m["torch_cuda_vs_cpu_bitwise"] = bool(np.array_equal(g1, ref))
        except Exception as ex:
            m["torch_cuda_probe_error"] = f"{type(ex).__name__}: {str(ex)[:300]}"
    # restricted instruction set probe (proxy for "a different CPU's kernels")
    try:
        outs = {}
        for tag, env in {"default": {}, "sse41_only": {"ONEDNN_MAX_CPU_ISA": "SSE41", "ATEN_CPU_CAPABILITY": "default",
                                                       "MKL_ENABLE_INSTRUCTIONS": "SSE4_2"}}.items():
            p = os.path.join(a.work, f"{name}_{tag}.npy")
            subprocess.run([sys.executable, __file__, "--dump", name, p, "1"], check=True,
                           env={**os.environ, **env}, capture_output=True)
            outs[tag] = np.load(p)
        m["torch_cpu_1thread_bitwise_default_vs_sse41_kernels"] = bool(np.array_equal(outs["default"], outs["sse41_only"]))
        m["torch_cpu_1thread_maxabs_default_vs_sse41_kernels"] = float(np.abs(outs["default"] - outs["sse41_only"]).max())
    except Exception as e:
        m["isa_probe_error"] = f"{type(e).__name__}: {str(e)[:300]}"

    for exporter in ["legacy_opset17", "legacy_opset20", "dynamo"]:
        e = {}
        m[exporter] = e
        path = os.path.join(a.work, f"{name}_{exporter}.onnx")
        try:
            t0 = time.perf_counter()
            if exporter == "dynamo":
                torch.onnx.export(model, (x,), path, dynamo=True, input_names=["x"], output_names=["y"])
            else:
                torch.onnx.export(model, (x,), path, dynamo=False, opset_version=int(exporter[-2:]),
                                  input_names=["x"], output_names=["y"])
            e["export_ok"] = True
            e["export_s"] = time.perf_counter() - t0
        except Exception as ex:
            e["export_ok"] = False
            e["error"] = f"{type(ex).__name__}: " + " | ".join(str(ex).strip().splitlines()[:6])[:700]
            continue
        try:
            mp = onnx.load(path)
            ops = {}
            for nd in mp.graph.node:
                ops[nd.op_type] = ops.get(nd.op_type, 0) + 1
            for f in mp.functions:
                for nd in f.node:
                    ops["fn:" + nd.op_type] = ops.get("fn:" + nd.op_type, 0) + 1
            e["opset"] = {o.domain or "ai.onnx": o.version for o in mp.opset_import}
            e["op_histogram"] = ops
            data = path + ".data"
            e["file_mib"] = (os.path.getsize(path) + (os.path.getsize(data) if os.path.exists(data) else 0)) / 2**20
            y1, lat1, prov = ort_run(path, 1, reps=10)
            e["ort_cpu_ok"] = True
            e["ort_vs_torch_cpu_maxabs"] = float(np.abs(y1 - ref).max())
            e["ort_vs_torch_cpu_bitwise"] = bool(np.array_equal(y1, ref))
            e["ort_cpu_ms_1thread"] = lat1
            hashes = {1: sha(y1)}
            for th in [2, 8, 32]:
                yt, lat, _ = ort_run(path, th, reps=10)
                hashes[th] = sha(yt)
                e[f"ort_cpu_ms_{th}threads"] = lat
                e[f"ort_maxabs_1_vs_{th}_threads"] = float(np.abs(yt - y1).max())
            y1b, _, _ = ort_run(path, 1)
            e["ort_sha_by_threads"] = hashes
            e["ort_bitwise_identical_across_thread_counts"] = len(set(hashes.values())) == 1
            e["ort_bitwise_identical_repeat_new_session"] = bool(np.array_equal(y1, y1b))
            if "CUDAExecutionProvider" in ort.get_available_providers():
                try:
                    yg, latg, prov = ort_run(path, 1, reps=10, providers=("CUDAExecutionProvider", "CPUExecutionProvider"))
                    e["ort_cuda"] = {"providers_used": prov, "ms": latg, "maxabs_vs_ort_cpu": float(np.abs(yg - y1).max())}
                except Exception as ex:
                    e["ort_cuda"] = {"error": str(ex)[:300]}
        except Exception as ex:
            e["ort_cpu_ok"] = False
            e["ort_error"] = f"{type(ex).__name__}: " + " | ".join(str(ex).strip().splitlines()[:4])[:600]
    print(name, json.dumps(m)[:3000], flush=True)

json.dump(report, open(a.out, "w"), indent=1)
