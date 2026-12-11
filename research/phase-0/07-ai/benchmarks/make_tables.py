"""Prints the markdown tables used in ai-feasibility-assessment.md from results/*.json."""
import json, os
R = os.path.join(os.path.dirname(os.path.abspath(__file__)), "results")
L = lambda f: [json.loads(l) for l in open(os.path.join(R, f))]
J = lambda f: json.load(open(os.path.join(R, f)))
a, b = J("numerical_fastscapelib.json")["runs"], J("numerical_fastscapelib_quiet.json")["runs"]
rng = lambda x, y, f="{:.1f}": (f.format(min(x, y)) + "–" + f.format(max(x, y)))
print("### numerical (two runs, min–max of per-run means)\n| Variant | Grid | Step total ms | Routing ms | Accumulate ms | SPL solve ms | Diffusion ms | 100 steps s | ns/cell/step |\n|---|---|---|---|---|---|---|---|---|")
for x, y in zip(a, b):
    v = ("MST" if x["sink_resolver"] == "mst" else "priority-flood") + (" + diffusion" if x["diffusion"] else ", no diffusion")
    print(f"| {v} | {x['n']}² | " + " | ".join(rng(x[k], y[k], f) for k, f in [("total_ms_mean", "{:.1f}"), ("route_ms_mean", "{:.1f}"), ("accumulate_ms_mean", "{:.2f}"), ("spl_ms_mean", "{:.1f}"), ("diffusion_ms_mean", "{:.1f}"), ("evolution_wall_s", "{:.1f}"), ("ns_per_cell_step_mean", "{:.0f}")]) + " |")
g = {(r["model"], r["n"], r["amp_fp16"]): r for r in L("inference_gpu.jsonl")}
print("\n### GPU\n| Model | Params | Grid | Forward ms fp32 | End-to-end ms fp32 | End-to-end ms fp16 autocast | Peak VRAM MiB fp32 | Peak VRAM MiB fp16 |\n|---|---|---|---|---|---|---|---|")
for m in ["fno_compact", "fno_compact_real", "fno_medium", "fno_medium_real", "unet_small"]:
    for n in [256, 512, 1024, 2048]:
        x, y = g[(m, n, False)], g[(m, n, True)]
        print(f"| {m} | {x['params']/1e6:.1f} M | {n}² | {x['forward_ms_median']:.2f} | {x['end_to_end_ms_median']:.2f} | {y['end_to_end_ms_median']:.2f} | {x['peak_vram_alloc_mib']:.0f} | {y['peak_vram_alloc_mib']:.0f} |")
c = {(r["model"], r["n"], r["threads"]): r for r in L("inference_cpu.jsonl")}
print("\n### CPU\n| Model | Grid | 1 thread ms | 8 threads ms | 32 threads ms | Peak RSS MiB |\n|---|---|---|---|---|---|")
for m in ["fno_compact", "fno_compact_real", "fno_medium", "fno_medium_real", "unet_small"]:
    for n in [256, 512, 1024]:
        print(f"| {m} | {n}² | " + " | ".join(f"{c[(m, n, t)]['forward_ms_median']:.0f}" for t in [1, 8, 32]) + f" | {max(c[(m, n, t)]['peak_rss_mib'] for t in [1, 8, 32]):.0f} |")
print("\n### training\n| Model | Precision | Batch | ms/iter | Samples/s | Peak VRAM MiB (allocated / reserved) |\n|---|---|---|---|---|---|")
for f in ["training_throughput.json", "training_throughput_real_fno.json"]:
    for r in J(f)["runs"]:
        p = "fp16 autocast" if r["amp_fp16"] else "fp32"
        if r["ok"]:
            print(f"| {r['model']} | {p} | {r['batch']} | {1e3*r['s_per_iter_median']:.1f} | {r['samples_per_s']:.0f} | {r['peak_vram_alloc_mib']:.0f} / {r['peak_vram_reserved_mib']:.0f} |")
        else:
            print(f"| {r['model']} | {p} | {r['batch']} | failed: {r['error'].split(':')[0]} | | |")
e = J("export_spike.json")["models"]
print("\n### export\n| Model | Exporter | Export | ORT CPU max abs diff vs PyTorch | ORT ms 1 / 8 threads | Bitwise identical across 1/2/8/32 threads | Distinct hashes |\n|---|---|---|---|---|---|---|")
for m, d in e.items():
    for ex in ["legacy_opset17", "legacy_opset20", "dynamo"]:
        x = d[ex]
        if x["export_ok"]:
            print(f"| {m} | {ex} | ok ({x['file_mib']:.1f} MiB) | {x['ort_vs_torch_cpu_maxabs']:.1e} | {x['ort_cpu_ms_1thread']:.0f} / {x['ort_cpu_ms_8threads']:.0f} | {'yes' if x['ort_bitwise_identical_across_thread_counts'] else 'no'} | {len(set(x['ort_sha_by_threads'].values()))} |")
        else:
            print(f"| {m} | {ex} | fails: {x['error'][:95]} | | | | |")
print("\n### torch determinism\n| Model | CPU 1 vs 32 threads bitwise | max abs | CPU default vs SSE4.1-only kernels bitwise | max abs | CUDA repeat bitwise | CUDA vs CPU max abs |\n|---|---|---|---|---|---|---|")
yn = lambda v: "yes" if v else "no"
for m, d in e.items():
    print(f"| {m} | {yn(d['torch_cpu_bitwise_1_vs_32_threads'])} | {d['torch_cpu_maxabs_1_vs_32_threads']:.1e} | {yn(d['torch_cpu_1thread_bitwise_default_vs_sse41_kernels'])} | {d['torch_cpu_1thread_maxabs_default_vs_sse41_kernels']:.1e} | {yn(d['torch_cuda_bitwise_repeat'])} | {d['torch_cuda_vs_cpu_maxabs']:.1e} |")
