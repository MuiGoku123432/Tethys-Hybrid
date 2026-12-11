#!/usr/bin/env python3
"""Phase-0 baseline: turns artifacts/logs/* into artifacts/metrics/*.json and markdown tables.

usage: collect.py            (run from anywhere; reads the logs beside it)

Every number comes from a log written by run_baseline.sh:
  LABEL.time  /usr/bin/time -v report (wall, user, sys, max RSS)
  LABEL.cmd   command line, load averages and busiest other processes at start
  LABEL.out / LABEL.err  the CLI's own stdout / stderr (stage times, report lines)
"""
import json
import re
import statistics
from pathlib import Path

HERE = Path(__file__).resolve().parent
LOGS = HERE / "logs"
OUT = HERE / "metrics"
OUT.mkdir(exist_ok=True)


def read(path):
    try:
        return path.read_text(errors="replace")
    except FileNotFoundError:
        return ""


def parse_time(label):
    t = read(LOGS / f"{label}.time")
    if not t:
        return None

    def grab(pattern, cast=float):
        m = re.search(pattern, t)
        return cast(m.group(1)) if m else None

    wall = grab(r"Elapsed \(wall clock\) time \(h:mm:ss or m:ss\): (\S+)", str)
    parts = [float(x) for x in wall.split(":")]
    wall_s = sum(p * 60 ** i for i, p in enumerate(reversed(parts)))
    cmd = read(LOGS / f"{label}.cmd")
    load = re.search(r"load: (\S+) (\S+) (\S+)", cmd)
    exit_code = re.search(r"# exit: (\d+)", cmd)
    load_end = re.search(r"load at end: (\S+)", cmd)
    command = re.search(r"# cmd: (.*)", cmd)
    busiest = re.findall(r"#\s+([\d.]+) (\S+)", cmd)
    return {
        "label": label,
        "cmd": command.group(1) if command else None,
        "exit": int(exit_code.group(1)) if exit_code else None,
        "wall_s": round(wall_s, 2),
        "user_s": grab(r"User time \(seconds\): (\S+)"),
        "sys_s": grab(r"System time \(seconds\): (\S+)"),
        "cpu_s": round((grab(r"User time \(seconds\): (\S+)") or 0) + (grab(r"System time \(seconds\): (\S+)") or 0), 2),
        "max_rss_mib": round(grab(r"Maximum resident set size \(kbytes\): (\d+)") / 1024, 1),
        "load1_start": float(load.group(1)) if load else None,
        "load1_end": float(load_end.group(1)) if load_end else None,
        "busiest_other": [f"{p}% {c}" for p, c in busiest[:2]],
    }


def labels(prefix):
    # a run still in progress has an empty .time file; leave it out
    return sorted({p.stem for p in LOGS.glob(f"{prefix}*.time") if p.stat().st_size > 0})


def summary(values):
    values = [v for v in values if v is not None]
    if not values:
        return None
    return {"n": len(values), "min": min(values), "p50": statistics.median(values), "max": max(values)}


# ---------------------------------------------------------------- per-continent mode
def continent_rows():
    rows = []
    for label in labels("cont_gen_s"):
        row = parse_time(label)
        m = re.match(r"cont_gen_s(\d+)(?:_(rep\d|1cpu))?$", label)
        row["seed"], row["variant"] = int(m.group(1)), m.group(2) or "first"
        err = read(LOGS / f"{label}.err")
        row["stage_ms"] = {n: int(ms) for n, ms in re.findall(r"^(\w+) [0-9a-f]{16} (\d+) ms computed", err, re.M)}
        b = read(LOGS / f"{label}.bytes").strip()
        row["cache_bytes"] = int(b) if b else None
        rows.append(row)
    return rows


def continent_reports():
    rows = []
    for label in labels("cont_report_s"):
        row = parse_time(label)
        row["seed"] = int(re.match(r"cont_report_s(\d+)", label).group(1))
        out = read(LOGS / f"{label}.out")
        row["checks"] = {name: verdict for verdict, name in re.findall(r"^(PASS|FAIL) (\w+):", out, re.M)}
        failed = re.search(r"checks failed: (\d+)", out)
        row["checks_failed"] = int(failed.group(1)) if failed else None

        def g(pattern, cast=float):
            m = re.search(pattern, out)
            return cast(m.group(1)) if m else None

        row["stats"] = {
            "tallest_peak_m": g(r"stat tallest_peak: (\d+) m"),
            "peak_surface_y": g(r"surface y (\d+) at"),
            "belts": g(r"belts_traced: (\d+) belts"),
            "enclosed_patches": g(r"enclosed_water: (\d+) enclosed"),
            "coast_step_max_m": g(r"coast_step: max step (\d+) m"),
            "mean_slope_active": g(r"active orogenic land ([\d.]+) m/m"),
            "mean_slope_old": g(r"older than \d+ Myr ([\d.]+) m/m"),
            "slope_foothill_deg": g(r"stat slope_foothill: median ([\d.]+) deg"),
            "slope_foothill_block_deg": g(r"stat slope_foothill: median [\d.]+ deg physical, ([\d.]+) deg"),
            "slope_flank_deg": g(r"stat slope_flank: median ([\d.]+) deg"),
            "slope_flank_block_deg": g(r"stat slope_flank: median [\d.]+ deg physical, ([\d.]+) deg"),
            "young_belt_width_1000m_km": g(r"young_belt_width_1000m: median ([\d.]+) km"),
            "young_belt_width_2000m_km": g(r"young_belt_width_2000m: median ([\d.]+) km"),
            "fold_spacing_km": g(r"crest spacing median ([\d.]+) km"),
            "fold_relief_m": g(r"fold relief p10 \d+ m, median (\d+) m"),
            "foreland_km2": g(r"stat foreland: (\d+) km2"),
            "events": len(re.findall(r"^event \d+ ", out, re.M)),
        }
        rows.append(row)
    return rows


# ---------------------------------------------------------------- finite-world mode
STAGE = re.compile(r"^stage time: (.+) ([\d.]+) s\s*$", re.M)


def world_row(label):
    row = parse_time(label)
    m = re.match(r"world_(\w+?)_(report|regions)_s(\d+)(?:_(rep\d|1thread))?$", label)
    row["mode"], row["command"], row["seed"], row["variant"] = m.group(1), m.group(2), int(m.group(3)), m.group(4) or ""
    out, err = read(LOGS / f"{label}.out"), read(LOGS / f"{label}.err")
    row["stage_s"] = {}
    for name, sec in STAGE.findall(err):
        row["stage_s"][name] = round(row["stage_s"].get(name, 0.0) + float(sec), 2)

    def g(pattern, cast=float, text=out):
        m = re.search(pattern, text)
        return cast(m.group(1).replace(",", "")) if m else None

    row["playable_blocks"] = g(r"world seed \d+: (\d+) blocks playable", int)
    row["domain_blocks"] = g(r"in a (\d+)-block wrapped domain", int)
    row["regions_per_side"] = g(r"(\d+) regions a side", int)
    row["creation_s"] = g(r"creation: ([\d.]+) s") or g(r"world created in ([\d.]+) s")
    row["creation_peak_mem"] = g(r"creation: [\d.]+ s .*?peak memory ([^\n]+)", str)
    m = re.search(r"regions: (\d+).*?: (\d+) built in ([\d.]+) s(?: on (\d+) workers)?, (\d+) cached", out)
    if m:
        row["regions_total"], row["regions_built"], row["regions_s"] = int(m.group(1)), int(m.group(2)), float(m.group(3))
        row["region_workers"] = int(m.group(4)) if m.group(4) else None
        row["regions_cached"] = int(m.group(5))
    row["ocean_only"] = g(r"(\d+) ocean-only", int)
    per = [float(x) for x in re.findall(r"region \(\d+, \d+\) built in ([\d.]+) s", out)]
    if not per:  # `world regions` prints cumulative finish times; no per-region duration
        per = []
    if per:
        per.sort()
        row["region_build_s"] = {
            "n": len(per), "min": per[0], "p50": statistics.median(per),
            "p95": per[int(round(0.95 * (len(per) - 1)))], "max": per[-1],
        }
    b = read(LOGS / f"{label}.bytes").strip()
    row["cache_bytes"] = int(b) if b else None
    row["disk_line"] = g(r"^(disk: [^\[\n]+)", str)
    return row, out


def first(pattern, text, cast=float):
    m = re.search(pattern, text, re.M)
    if not m:
        return None
    if cast is str:
        return m.group(1).strip()
    try:
        return cast(m.group(1).replace(",", ""))
    except ValueError:
        return m.group(1)


def world_metrics(out):
    """The quantitative terrain lines of `tethys report --world` (the text in brackets, which
    says what each line is measured through, is kept in the raw .out log)."""
    s = lambda p: first(p, out, str)
    f = lambda p: first(p, out, float)
    met = {
        "land_share_pct": f(r"^land share: ([\d.]+) %"),
        "continents": f(r"^continents: (\d+)"),
        "islands": s(r"^islands: ([^\[\n]+)"),
        "hypsometry": s(r"^hypsometry: ([^\[\n]+)"),
        "land_hypsometry": s(r"^land hypsometry: ([^\[\n]+)"),
        "ranges": [x.strip() for x in re.findall(r"^(ranges at [^\[\n]+)", out, re.M)],
        "level_upland": s(r"^(level upland: [^\[\n]+)"),
        "plateau": s(r"^(plateau: [^\[\n]+)"),
        "headroom": s(r"^(headroom: [^\[\n]+)"),
        "grid_steps": s(r"^(grid steps: [^\[\n]+)"),
        "seams": s(r"^(seams: [^\[\n]+)"),
        "swap": s(r"^(swap: [^\[\n]+)"),
        "landmasses_by_size": s(r"^landmasses by size: ([^\[\n]+)"),
        "mid_size_islands": s(r"^(mid-size islands[^\[\n]+)"),
        "arc_chains": s(r"^(arc chains: [^\[\n]+)"),
        "long_belts": s(r"^(long belts: [^\[\n]+)"),
        "passes_young": s(r"^(passes, young belts: [^\[\n]+)"),
        "passes_relict": s(r"^(passes, relict belts: [^\[\n]+)"),
        "fronts_young": s(r"^(fronts, young belts: [^\[\n]+)"),
        "fronts_relict": s(r"^(fronts, relict belts: [^\[\n]+)"),
        "domes": s(r"^(domes: [^\[\n]+)"),
        "blocks": s(r"^(blocks: [^\[\n]+)"),
        "blocks_by_setting": {n: v.strip() for n, v in re.findall(r"^blocks, ([^:]+): ([^\[\n]+)", out, re.M)},
        "plumes": s(r"^(plumes: [^\[\n]+)"),
        "hotspot_tracks": s(r"^(hotspot tracks: [^\[\n]+)"),
        "chains": s(r"^(chains: [^\[\n]+)"),
        "uplift_budget": s(r"^(uplift budget: [^\[\n]+)"),
        "land_height_lines": [x.strip() for x in re.findall(r"^(land height[^\[\n]+)", out, re.M)],
        "preview_lines": [x.strip()[:400] for x in re.findall(r"^(preview[^\n]+)", out, re.M)][:40],
    }
    return met


def world_table_row(key, out):
    """One comparison row of the terrain numbers `tethys report --world` prints."""
    f = lambda p: first(p, out, float)
    lh = dict((a, float(b)) for a, b in re.findall(r"(\d+\.\.\d+ m|above 3000 m) ([\d.]+) %", first(r"^land hypsometry: ([^\[\n]+)", out, str) or ""))
    below500 = lh.get("0..200 m", 0) + lh.get("200..500 m", 0) if lh else None
    row = {
        "world": key,
        "land_pct": f(r"^land share: ([\d.]+) %"),
        "continents": f(r"^continents: (\d+)"),
        "islands": f(r"^islands: (\d+)"),
        "arc_islands": f(r"^islands: \d+: arc (\d+)"),
        "midsize_offshore": f(r"^mid-size islands[^:]*: (\d+) offshore"),
        "land_below_500_pct": round(below500, 1) if below500 is not None else None,
        "land_above_3000_pct": lh.get("above 3000 m"),
        "collision_belt_max_m": f(r"^headroom: .*?collision \d+ km2,? median \d+ m,? 99th percentile \d+ m,? max (\d+) m"),
        "retro_arc_belt_max_m": f(r"^headroom: .*?retro-arc \d+ km2,? median \d+ m,? 99th percentile \d+ m,? max (\d+) m"),
        "level_upland_pct": f(r"^level upland: \d+ km2 \(([\d.]+) % of land\)"),
        "ranges_1000m": f(r"^ranges at 1000 m: (\d+)"),
        "longest_range_1000m_km": f(r"^ranges at 1000 m: \d+, total \d+ km, longest (\d+) km"),
        "young_belts": f(r"^long belts: (\d+) young"),
        "relict_belts": f(r"^long belts: \d+ young, (\d+) relict"),
        "young_no_crossing_pct": f(r"^passes, young belts: .*?with no land crossing \(([\d.]+) %\)"),
        "young_low_pass_pct": f(r"^passes, young belts: .*?\(([\d.]+) % of crossings\)"),
        "young_pass_over_crest_p50": f(r"^passes, young belts: .*?pass/crest p10/p50/p90 [\d.]+/([\d.]+)/"),
        "young_grade_p50_pct": f(r"^passes, young belts: .*?grade p50/p90 ([\d.]+)/"),
        "young_front_500m_km": f(r"^fronts, young belts: .*?\+500 m at p50/p90 (\d+)/"),
        "young_front_2000m_km": f(r"^fronts, young belts: .*?\+2,000 m at (\d+)/"),
        "foreland_p50_m": f(r"^fronts, young belts: .*?foreland p50 (\d+) m"),
        "arc_chain_above_sea_p50_pct": f(r"^arc chains: .*?share above sea p50 ([\d.]+) %"),
        "domes": f(r"^domes: (\d+) of"),
        "blk_gentle_1_per_16_pct": f(r"^blocks, all land: .*?gentle at most 1 per 16 ([\d.]+) %"),
        "blk_gentle_2_per_16_pct": f(r"^blocks, all land: .*?at most 2 per 16 ([\d.]+) %"),
        "blk_relief_64_p50": f(r"^blocks, all land: .*?relief p50 within 64 blocks (\d+)"),
        "blk_steps": first(r"^blocks, all land: .*?steps 0/1/2/3\+ ([\d./]+) %", out, str),
        "blk_cell_relief": first(r"^blocks, all land: .*?16-block cell p50/p90 ([\d/]+)", out, str),
        "blk_craton_gentle_pct": f(r"^blocks, craton or platform: .*?gentle at most 1 per 16 ([\d.]+) %"),
        "blk_collision_gentle_pct": f(r"^blocks, collision: .*?gentle at most 1 per 16 ([\d.]+) %"),
        "axis_alignment_land": f(r"^grid steps: .*?axis alignment: land ([\d.-]+)"),
        "axis_alignment_coast": f(r"^grid steps: .*?coast ([\d.-]+) \["),
        "seams_over_bar": first(r"^seams: \d+ shared edges, (\d+) over the bar", out, float),
        "seam_excess_max_m": f(r"^seams: .*?excess max ([\d.]+) m"),
        "preview_median_tectonic_m": f(r"how high the land stands: tectonic median (\d+) m"),
        "preview_median_eroded_m": f(r"how high the land stands: .*?preview median (\d+) m"),
        "preview_pits_on_channels_pct": f(r"^preview classes off, all land: .*?pits left on channels \d+ \(([\d.]+) % of channel"),
        "preview_reversed_on_channels_pct": f(r"^preview classes off, all land: .*?reversed reaches left \d+ \(\d+ on channels, ([\d.]+) %"),
        "preview_relief10_tect_p50": f(r"^preview classes off, all land: .*?10 km relief p50/p90 tectonic (\d+)/"),
        "preview_relief10_prev_p50": f(r"^preview classes off, all land: .*?preview (\d+)/\d+ m; erosion"),
        "plumes": f(r"^plumes: (\d+)"),
        "hotspot_volcanoes": f(r"^plumes: .*?(\d+) hotspot volcanoes"),
    }
    return row


def main():
    cont = continent_rows()
    reports = continent_reports()
    (OUT / "continent_timings.json").write_text(json.dumps(cont, indent=1))
    (OUT / "continent_reports.json").write_text(json.dumps(reports, indent=1))

    worlds, metrics = [], {}
    for label in labels("world_"):
        row, out = world_row(label)
        worlds.append(row)
        if row["command"] == "report":
            metrics[f"{row['mode']}_s{row['seed']}"] = world_metrics(out)
    table = []
    for label in labels("world_"):
        row, out = world_row(label)
        if row["command"] == "report":
            table.append(world_table_row(f"{row['mode']} s{row['seed']}", out))
    (OUT / "world_terrain_table.json").write_text(json.dumps(table, indent=1))
    if table:
        cols = list(table[0])
        lines = ["| " + " | ".join(cols) + " |", "|" + "---|" * len(cols)]
        for r in table:
            lines.append("| " + " | ".join("-" if r[c] is None else str(r[c]) for c in cols) + " |")
        (OUT / "world_terrain_table.md").write_text("\n".join(lines) + "\n")
    (OUT / "world_timings.json").write_text(json.dumps(worlds, indent=1))
    (OUT / "world_metrics.json").write_text(json.dumps(metrics, indent=1))

    others = [parse_time(l) for l in labels("chunk_") + labels("determinism_") + labels("cont_render")]
    (OUT / "other_timings.json").write_text(json.dumps(others, indent=1))

    # ---- markdown
    md = []
    md.append("### Per-continent mode, first cold generate per seed\n")
    md.append("| seed | exit | wall s | cpu s (user+sys) | peak RSS MiB | cache MiB | tectonics ms | crust ms | uplift ms | relief ms | erosion_preview ms | load1 at start |")
    md.append("|---|---|---|---|---|---|---|---|---|---|---|---|")
    firsts = [r for r in cont if r["variant"] == "first"]
    for r in sorted(firsts, key=lambda r: r["seed"]):
        st = r["stage_ms"]
        mb = f"{r['cache_bytes'] / 2**20:.0f}" if r["cache_bytes"] else "-"
        md.append(f"| {r['seed']} | {r['exit']} | {r['wall_s']:.2f} | {r['cpu_s']:.1f} | {r['max_rss_mib']:.0f} | {mb} | "
                  + " | ".join(str(st.get(k, "-")) for k in ["tectonics", "crust", "uplift", "relief", "erosion_preview"])
                  + f" | {r['load1_start']} |")
    for key, name in [("wall_s", "wall s"), ("cpu_s", "cpu s"), ("max_rss_mib", "peak RSS MiB")]:
        s = summary([r[key] for r in firsts])
        if s:
            md.append(f"\n{name}: min {s['min']:.2f}, P50 {s['p50']:.2f}, max {s['max']:.2f} (n = {s['n']})")
    md.append("\n### Per-continent mode, repeats and one-CPU runs\n")
    md.append("| seed | variant | wall s | cpu s | peak RSS MiB | load1 at start |")
    md.append("|---|---|---|---|---|---|")
    for r in sorted(cont, key=lambda r: (r["seed"], r["variant"])):
        if r["variant"] != "first" or r["seed"] in (42, 7401, 7404, 1337):
            md.append(f"| {r['seed']} | {r['variant']} | {r['wall_s']:.2f} | {r['cpu_s']:.1f} | {r['max_rss_mib']:.0f} | {r['load1_start']} |")

    md.append("\n### Finite-world mode\n")
    md.append("| label | exit | wall s | cpu s | peak RSS MiB | creation s | regions built | regions s | workers | region build s min/P50/P95/max | load1 start/end |")
    md.append("|---|---|---|---|---|---|---|---|---|---|---|")
    for r in worlds:
        rb = r.get("region_build_s")
        rbs = f"{rb['min']:.1f}/{rb['p50']:.1f}/{rb['p95']:.1f}/{rb['max']:.1f} (n={rb['n']})" if rb else "-"
        md.append(f"| {r['label']} | {r['exit']} | {r['wall_s']:.1f} | {r['cpu_s']:.0f} | {r['max_rss_mib']:.0f} | {r.get('creation_s')} | "
                  f"{r.get('regions_built')} | {r.get('regions_s')} | {r.get('region_workers')} | {rbs} | {r['load1_start']}/{r['load1_end']} |")
    md.append("\n### Finite-world stage times (TETHYS_STAGE_TIMES, s)\n")
    names = []
    for r in worlds:
        for n in r["stage_s"]:
            if n not in names:
                names.append(n)
    md.append("| label | " + " | ".join(names) + " |")
    md.append("|---|" + "---|" * len(names))
    for r in worlds:
        md.append(f"| {r['label']} | " + " | ".join(str(r["stage_s"].get(n, "-")) for n in names) + " |")
    (OUT / "tables.md").write_text("\n".join(md) + "\n")
    print((OUT / "tables.md").read_text())


if __name__ == "__main__":
    main()
