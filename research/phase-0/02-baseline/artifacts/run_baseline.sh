#!/usr/bin/env bash
# Phase-0 baseline: re-runs the performance and visual fixtures of
# research/phase-0/02-baseline/{performance-baseline,visual-quality-assessment}.md.
#
# usage (from anywhere):  artifacts/run_baseline.sh <section> [...]
#   build            cold-ish release build through scripts/gate.sh (cargo clean is NOT run)
#   tests            scripts/gate.sh test
#   continents       per-continent mode: generate + report for the 16 seeds, 3x repeats, 1-CPU runs
#   cont_renders     per-continent renders (every layer for 2 seeds, core layers for 16)
#   worlds_first     finite world, --preset breathe, seed 7401 alone
#   worlds_batches   the other worlds, 4-5 at a time (breathe x7, default x2, kinematic x2,
#                    world determinism, the 1-thread run)
#   worlds_alone     run-to-run variance, one at a time: 3x `world regions` seed 1 (default
#                    history), 2x seed 7401 (breathe)
#   determinism_cont check-determinism on the per-continent 3x3 grid
#   (worlds_breathe, worlds_variance, worlds_other, determinism: the same runs strictly one
#    at a time; not what the report's tables come from)
#   world_renders    world overviews, fixture region crops, block windows
#   chunkbench       builds and runs the out-of-tree chunk sampling benchmark
#   serve            `tethys serve` request latency
#   determinism      check-determinism (per-continent 3x3 and one finite world)
#   mod              tethys-mod gradle build (15 min cap)
#
# Bulky data goes to target/phase0/ (git-ignored); logs and curated images go beside this
# script. Timing sections must run alone on the machine, one after another.
set -uo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/../../../.." && pwd)
cd "$root"
P=target/phase0
L="$here/logs"
T=target/release/tethys
mkdir -p "$P" "$L"

BASE_SEEDS="7401 7402 7403 7404 7405 7406 7407 7408 7409 7410 7411 7412"   # 02.8-BASELINE.md
NEW_SEEDS="1 42 1337 20261210"                                              # not used by 02.8
CONT_SEEDS="$BASE_SEEDS $NEW_SEEDS"
WORLD_SEEDS="7401 7404 7408 7411 $NEW_SEEDS"

# m LABEL CMD...: run CMD under /usr/bin/time -v with stage timings on; stdout, stderr and
# the time report go to $L/LABEL.{out,err,time}.
m() {
    local label=$1
    shift
    echo "== $label: $*"
    { echo "# $(date -Is) load: $(cut -d' ' -f1-3 /proc/loadavg)"; echo "# cmd: $*";
      echo "# busiest other processes at start (pcpu comm):";
      ps -eo pcpu,comm --sort=-pcpu | sed -n 2,5p | sed 's/^/#   /'; } > "$L/$label.cmd"
    TETHYS_STAGE_TIMES=1 /usr/bin/time -v -o "$L/$label.time" "$@" > "$L/$label.out" 2> "$L/$label.err"
    local rc=$?
    echo "# exit: $rc; load at end: $(cut -d' ' -f1-3 /proc/loadavg)" >> "$L/$label.cmd"
    grep -E "Elapsed|Maximum resident" "$L/$label.time" | sed 's/^\s*/   /'
    return 0
}

sec_build() {
    /usr/bin/time -v scripts/gate.sh cargo build --release --locked > "$L/build.log" 2>&1
    tail -25 "$L/build.log"
}

sec_tests() {
    /usr/bin/time -v scripts/gate.sh test > "$L/test.log" 2>&1
    grep -E "^test result|Elapsed" "$L/test.log"
}

sec_continents() {
    local out=$P/cont
    for s in $CONT_SEEDS; do
        rm -rf "$out/$s"
        m "cont_gen_s$s" $T generate --seed "$s" --k 0,0 --out "$out"
        du -sb "$out/$s" | cut -f1 > "$L/cont_gen_s$s.bytes"
        # counted checks and statistics (determinism skipped here; see sec_determinism)
        m "cont_report_s$s" $T report --seed "$s" --k 0,0 --orders 0 --out "$out"
    done
    # run-to-run variance: 3 more cold generates of two seeds
    for s in 42 7401; do
        for r in 2 3 4; do
            m "cont_gen_s${s}_rep$r" $T generate --seed "$s" --k 0,0 --out "$out" --no-cache
        done
    done
    # one CPU (the engine sizes its row threads from the CPUs it may run on)
    for s in 42 7401 7404 1337; do
        m "cont_gen_s${s}_1cpu" taskset -c 2 $T generate --seed "$s" --k 0,0 --out "$out" --no-cache
    done
}

sec_cont_renders() {
    local out=$P/renders/cont cache=$P/cont
    mkdir -p "$out"
    local core="relief:height erosion_preview:preview_height crust:elevation uplift:uplift_rate \
        tectonics:plate_id tectonics:orogeny_type tectonics:thickness tectonics:boundary_type"
    for s in $CONT_SEEDS; do
        for sl in $core; do
            $T render --seed "$s" --k 0,0 --stage "${sl%%:*}" --layer "${sl##*:}" --cache "$cache" --out "$out" > /dev/null
        done
    done
    # every layer for two seeds
    $T layers --out "$P/layers" > /dev/null
    local all
    all=$(python3 - "$P/layers/layers.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
print(" ".join(f"{s['name']}:{l['name']}" for s in d["stages"] for l in s["layers"]))
PY
)
    for s in 42 7401; do
        for sl in $all; do
            $T render --seed "$s" --k 0,0 --stage "${sl%%:*}" --layer "${sl##*:}" --cache "$cache" --out "$out" > /dev/null \
                || echo "render failed: $s $sl"
        done
    done
    # one timed render
    m "cont_render_s42_relief" $T render --seed 42 --k 0,0 --stage relief --layer height --cache "$cache" --out "$P/renders/timed"
}

sec_worlds_breathe() {
    for s in $WORLD_SEEDS; do
        m "world_breathe_report_s$s" $T report --world --seed "$s" --preset breathe --workers 4 \
            --out "$P/cache-breathe" --preview-out "$P/preview/breathe"
        $T cache size --out "$P/cache-breathe" > "$L/world_breathe_cache_size.txt"
    done
}

sec_worlds_variance() {
    for r in 1 2 3; do
        rm -rf "$P/var"
        m "world_default_regions_s1_rep$r" $T world regions --seed 1 --out "$P/var"
        du -sb "$P/var" | cut -f1 > "$L/world_default_regions_s1_rep$r.bytes"
    done
    for r in 1 2 3; do
        rm -rf "$P/var"
        m "world_breathe_regions_s7401_rep$r" $T world regions --seed 7401 --preset breathe --out "$P/var"
        du -sb "$P/var" | cut -f1 > "$L/world_breathe_regions_s7401_rep$r.bytes"
    done
    rm -rf "$P/var"
}

sec_worlds_other() {
    # default history (physical rules, legacy contact): the world a plain `tethys world generate` makes
    for s in 1 42 7401; do
        m "world_default_report_s$s" $T report --world --seed "$s" --workers 4 --out "$P/cache-default"
    done
    # the pre-physical-engine rules
    for s in 1 42; do
        m "world_kinematic_report_s$s" $T report --world --seed "$s" --workers 4 \
            --set physical.rules=kinematic --out "$P/cache-kinematic"
    done
    # one thread, one worker
    rm -rf "$P/var1"
    m "world_default_regions_s1_1thread" $T world regions --seed 1 --threads 1 --workers 1 --out "$P/var1"
    rm -rf "$P/var1"
}

# What was actually run for the baseline report: the world history is close to one thread wide
# (see performance-baseline.md), so the seeds that are not part of the run-to-run variance set
# ran three or four at a time. The variance set (sec_worlds_alone) ran one at a time.
breathe_report() {
    m "world_breathe_report_s$1" $T report --world --seed "$1" --preset breathe --workers 4 \
        --out "$P/cache-breathe" --preview-out "$P/preview/breathe"
}
default_report() {
    m "world_default_report_s$1" $T report --world --seed "$1" --workers 4 --out "$P/cache-default"
}
kinematic_report() {
    m "world_kinematic_report_s$1" $T report --world --seed "$1" --workers 4 \
        --set physical.rules=kinematic --out "$P/cache-kinematic"
}
sec_worlds_batches() {
    # (seed 7401 breathe ran alone first: sec_worlds_first)
    breathe_report 7404 & breathe_report 7408 & breathe_report 7411 & breathe_report 1 & wait
    breathe_report 42 & breathe_report 1337 & breathe_report 20261210 & default_report 42 & wait
    kinematic_report 42 & default_report 7401 & kinematic_report 1 &
    # world determinism at the smallest width (98,304 blocks), two regions
    m "determinism_world_s42" $T check-determinism --world --seed 42 --preset breathe \
        --set world_map.world_width_blocks=100000 --only 3,3 --only 4,4 --out "$P/determinism" &
    m "world_default_regions_s1_1thread" $T world regions --seed 1 --threads 1 --workers 1 --out "$P/var1" &
    wait
    du -sb "$P/var1" | cut -f1 > "$L/world_default_regions_s1_1thread.bytes"
    rm -rf "$P/var1"
    $T cache size --out "$P/cache-breathe" > "$L/world_breathe_cache_size.txt"
    $T cache size --out "$P/cache-default" > "$L/world_default_cache_size.txt"
    $T cache size --out "$P/cache-kinematic" > "$L/world_kinematic_cache_size.txt"
}
sec_worlds_first() {
    breathe_report 7401
}
sec_worlds_alone() {
    for r in 1 2 3; do
        rm -rf "$P/var"
        m "world_default_regions_s1_rep$r" $T world regions --seed 1 --out "$P/var"
        du -sb "$P/var" | cut -f1 > "$L/world_default_regions_s1_rep$r.bytes"
    done
    for r in 1 2; do
        rm -rf "$P/var"
        m "world_breathe_regions_s7401_rep$r" $T world regions --seed 7401 --preset breathe --workers 4 --out "$P/var"
        du -sb "$P/var" | cut -f1 > "$L/world_breathe_regions_s7401_rep$r.bytes"
    done
    rm -rf "$P/var"
}
sec_determinism_cont() {
    m "determinism_cont_s42" $T check-determinism --seed 42 --out "$P/determinism"
}

sec_determinism() {
    m "determinism_cont_s42" $T check-determinism --seed 42 --out "$P/determinism"
    m "determinism_world_s42" $T check-determinism --world --seed 42 --preset breathe \
        --only 7,7 --only 8,8 --out "$P/determinism"
}

sec_chunkbench() {
    CARGO_TARGET_DIR=$P/chunkbench-target scripts/gate.sh cargo build --release \
        --manifest-path "$here/chunkbench/Cargo.toml" > "$L/chunkbench_build.log" 2>&1 || { tail "$L/chunkbench_build.log"; return 1; }
    local b=$P/chunkbench-target/release/chunkbench
    for s in 1 7401 7411; do
        m "chunk_warm_s$s" $b "$P/cache-breathe" "$s" warm preset=breathe
        # cold: the same world without its region files
        rm -rf "$P/cold"; mkdir -p "$P/cold"
        cp -r "$P/cache-breathe/worlds" "$P/cold/" 2>/dev/null
        find "$P/cold/worlds" -mindepth 1 -maxdepth 1 ! -name "$s" -exec rm -rf {} +
        find "$P/cold/worlds/$s" -type d -name regions -exec sh -c 'rm -rf "$1"/*' _ {} \;
        m "chunk_cold_s$s" $b "$P/cold" "$s" cold preset=breathe
    done
    rm -rf "$P/cold"
}

sec_serve() {
    local port=18787
    $T serve --port $port --cache "$P/cont" > "$L/serve.out" 2>&1 &
    local pid=$!
    sleep 1
    : > "$L/serve_latency.txt"
    local u
    for u in "/?seed=42&k=0,0&stage=relief&layer=height" \
             "/map.png?seed=42&k=0,0&stage=relief&layer=height" \
             "/cell?seed=42&k=0,0&x=800&z=800" \
             "/legend.png?seed=42&k=0,0&stage=relief&layer=height"; do
        for i in 1 2 3 4 5; do
            curl -s -o /dev/null -w "%{http_code} %{time_total} %{size_download} $u\n" "http://127.0.0.1:$port$u" >> "$L/serve_latency.txt"
        done
    done
    kill $pid
    cat "$L/serve_latency.txt"
}

sec_mod() {
    ( cd tethys-mod && timeout 900 /usr/bin/time -v ./gradlew --console=plain build ) > "$L/mod_build.log" 2>&1
    echo "exit: $?" >> "$L/mod_build.log"
    tail -30 "$L/mod_build.log"
}

for section in "$@"; do
    "sec_$section"
done
