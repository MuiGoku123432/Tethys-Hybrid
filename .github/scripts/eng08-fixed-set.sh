#!/usr/bin/env bash
# ENG-08: generate the fixed comparison set with the full pipeline and write its blake3
# manifest. Shared by the CI `hashes` matrix and local runs.
#
# usage: eng08-fixed-set.sh <tethys-binary> <out-dir> <manifest-file>
#
# Per-tile set: seeds 1-4 at 8192 and 16384 blocks on k 0,0, plus seed 1 at k -1,2 at
# 8192 (negative-cell arithmetic). No --through: the last stage (erosion_preview) is
# hashed too. Sizes below 8192 are not used: tectonics.edge_band_m needs a side of at
# least 8192 blocks at the default 25 m/block.
#
# World set, under world/: seeds 1 and 2 as finite worlds at the narrowest width
# (100000 asked, snapped to 98,304 blocks): each world's sidecars and broad tiles and
# three regions at the fixed indices in WORLD_REGIONS. Ocean-only regions write no
# file, so the indices must hold land on both seeds; re-pick them (and recheck the
# count) when tuning moves the land.
set -euo pipefail

# Per-tile files in the manifest: 9 generates x (1 continent JSON + 5 stage .tmap
# files) = 54. Derived from the first real run (listing the tree), not guessed.
EXPECTED_FILES=54
# World files in the manifest (paths under world/): per seed 3 sidecars + 16 broad
# tiles + 3 regions = 22, for 2 seeds. Derived from the first real run.
EXPECTED_WORLD_FILES=44
WORLD_WIDTH=100000
WORLD_SEEDS="1 2"
# Re-picked in Phase 02.4: the physical engine moves the land, and at 98,304 blocks (8 x 8
# regions) seed 2 holds land in (3,5) but not in (3,2) or (4,4), which gave 42 world lines. The
# regions with land on both seeds were listed by building all 64 regions of each seed; (2,2),
# (2,5) and (3,5) are the picks nearest the old ones.
# Re-picked again after the 02.4 review follow-up (PHYSICAL_CODE_VERSION 8): seed 1 no longer
# holds land in (2,5); (2,4) is the nearest region with land on both seeds.
WORLD_REGIONS="2,2 2,4 3,5"

if [ "$#" -ne 3 ]; then
    echo "usage: $0 <tethys-binary> <out-dir> <manifest-file>" >&2
    exit 2
fi
tethys=$1
out=$2
manifest=$3

rm -rf "$out"
mkdir -p "$out"

generate() {
    local seed=$1 size=$2 k=$3 dest=$4
    local log="$out.generate.log"
    # Per-stage timings go to stderr; show them only when the generate fails.
    if ! "$tethys" generate --seed "$seed" "--k=$k" --out "$out/$dest" \
        --set "world.size_min_blocks=$size" --set "world.size_max_blocks=$size" \
        >/dev/null 2>"$log"; then
        cat "$log" >&2
        echo "generate failed: seed $seed size $size k $k" >&2
        exit 1
    fi
    rm -f "$log"
}

for size in 8192 16384; do
    for seed in 1 2 3 4; do
        generate "$seed" "$size" 0,0 "size-$size"
    done
done
generate 1 8192 -1,2 k-neg

world() {
    local seed=$1
    local log="$out.world.log"
    local only=()
    for index in $WORLD_REGIONS; do
        only+=(--only "$index")
    done
    # No free-space pause: CI disks hold little more than this set.
    if ! "$tethys" world regions --seed "$seed" --out "$out/world" \
        --set "world_map.world_width_blocks=$WORLD_WIDTH" --min-free-gb 0 "${only[@]}" \
        >"$log" 2>&1; then
        cat "$log" >&2
        echo "world regions failed: seed $seed" >&2
        exit 1
    fi
    rm -f "$log"
}

for seed in $WORLD_SEEDS; do
    world "$seed"
done

"$tethys" manifest --dir "$out" >"$manifest"

tile_lines=$(awk '$2 !~ /^world\//' "$manifest" | wc -l | tr -d '[:space:]')
world_lines=$(awk '$2 ~ /^world\//' "$manifest" | wc -l | tr -d '[:space:]')
if [ "$tile_lines" -ne "$EXPECTED_FILES" ] || [ "$world_lines" -ne "$EXPECTED_WORLD_FILES" ]; then
    echo "expected $EXPECTED_FILES per-tile and $EXPECTED_WORLD_FILES world lines," \
        "got $tile_lines and $world_lines" >&2
    exit 1
fi
echo "files: $tile_lines per-tile, $world_lines world"
