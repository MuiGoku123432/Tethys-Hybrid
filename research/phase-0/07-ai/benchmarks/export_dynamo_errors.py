"""Captures the root-cause line of dynamo-exporter failures for the FFT-based FNOs
(export_spike.py stores only the head of the message). Also tries a float64-free
'view_as_real' variant is NOT attempted here: see FNO2dReal for the working route."""
import json, os, re, sys, torch
sys.argv = [sys.argv[0]]
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
import importlib.util
spec = importlib.util.spec_from_file_location("es", os.path.join(HERE, "export_spike.py"))
src = open(os.path.join(HERE, "export_spike.py")).read().split("if len(sys.argv) > 1")[0]
ns = {"__file__": os.path.join(HERE, "export_spike.py")}; exec(src, ns)
out = {}
x = torch.from_numpy(ns["inp"]())
for name in ["fno_compact", "neuralop_fno", "physicsnemo_fno"]:
    try:
        torch.onnx.export(ns["make"](name), (x,), f"/tmp/claude-1000/s/455378919419/scratchpad/ai/export/{name}_dbg.onnx", dynamo=True)
        out[name] = "exported"
    except Exception as e:
        chain, c = [], e
        while c is not None:
            chain.append(f"{type(c).__name__}: " + re.sub(r"\x1b\[[0-9;]*m", "", str(c)).strip().splitlines()[0][:300] + " ... " + re.sub(r"\x1b\[[0-9;]*m", "", str(c)).strip().splitlines()[-1][:300])
            c = c.__cause__ or c.__context__
        out[name] = chain
json.dump(out, open(os.path.join(HERE, "results/export_dynamo_errors.json"), "w"), indent=1)
print(json.dumps(out, indent=1))
