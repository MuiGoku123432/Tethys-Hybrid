#!/usr/bin/env python3
"""Per-continent comparison table: the built-in report's numbers beside tmapstats' (one row a seed).
Reads metrics/continent_reports.json and metrics/continent_terrain_stats.jsonl; writes
metrics/continent_metrics_table.md."""
import json, pathlib, statistics
M = pathlib.Path(__file__).resolve().parent / "metrics"
rep = {r["seed"]: r for r in json.load(open(M / "continent_reports.json")) if r.get("label", "").count("_") == 2}
ts = {}
for line in open(M / "continent_terrain_stats.jsonl"):
    r = json.loads(line)
    ts[(r["seed"], r["layer"])] = r
cols = ["seed", "extent km", "land %", "checks failed", "peak m", "belts", "enclosed water", "young belt width @1000 m km",
        "flank slope deg (blocks)", "fold spacing km", "land p50 m", "land p90 m", "flat %", "10 km relief p50 m",
        "axis share %", "straight coast %", "longest straight coast km", "preview land p50 m", "preview max m",
        "preview land <100 m %", "preview flat %"]
rows = []
for seed in sorted(rep):
    r, s = rep[seed], rep[seed]["stats"]
    h, p = ts[(seed, "height")], ts[(seed, "preview_height")]
    rows.append([seed, h["extent_km"], h["land_pct"], r["checks_failed"], s.get("tallest_peak_m"), s.get("belts"),
                 s.get("enclosed_patches"), s.get("young_belt_width_1000m_km"),
                 f'{s.get("slope_flank_deg")} ({s.get("slope_flank_block_deg")})', s.get("fold_spacing_km"),
                 h["land_height_m"]["p50"], h["land_height_m"]["p90"], h["flat_share_pct"], h["relief_10km_m"]["p50"],
                 h["gradient_axis_share_pct"], h["coast_straight"]["share_in_runs_ge_8km_pct"],
                 h["coast_straight"]["longest_run_km"], p["land_height_m"]["p50"], p["land_height_m"]["max"],
                 p["land_below_pct"]["100"], p["flat_share_pct"]])
out = ["| " + " | ".join(cols) + " |", "|" + "---|" * len(cols)]
for r in rows:
    out.append("| " + " | ".join("-" if v is None else str(v) for v in r) + " |")
num = lambda i: [r[i] for r in rows if isinstance(r[i], (int, float))]
out.append("| P50 | " + " | ".join(str(round(statistics.median(num(i)), 1)) if num(i) else "-" for i in range(1, len(cols))) + " |")
out.append("| min | " + " | ".join(str(min(num(i))) if num(i) else "-" for i in range(1, len(cols))) + " |")
out.append("| max | " + " | ".join(str(max(num(i))) if num(i) else "-" for i in range(1, len(cols))) + " |")
(M / "continent_metrics_table.md").write_text("\n".join(out) + "\n")
print("\n".join(out))
