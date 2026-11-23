#!/usr/bin/env bash
# ENG-08: generate the fixed comparison set with the full pipeline and write its blake3
# manifest. Shared by the CI `hashes` matrix and local runs.
#
# usage: eng08-fixed-set.sh <tethys-binary> <out-dir> <manifest-file>
#
# Fixed set: seeds 1-4 at 8192 and 16384 blocks on k 0,0, plus seed 1 at k -1,2 at 8192
# (negative-cell arithmetic). No --through: the last stage (erosion_preview) is hashed
# too. Sizes below 8192 are not used: tectonics.edge_band_m needs a side of at least
# 8192 blocks at the default 25 m/block.
set -euo pipefail

# Files in the manifest: 9 generates x (1 continent JSON + 5 stage .tmap files) = 54.
# Derived from the first real run (listing the tree), not guessed.
EXPECTED_FILES=54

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

"$tethys" manifest --dir "$out" >"$manifest"

lines=$(wc -l <"$manifest" | tr -d '[:space:]')
if [ "$lines" -ne "$EXPECTED_FILES" ]; then
    echo "expected $EXPECTED_FILES lines, got $lines" >&2
    exit 1
fi
echo "files: $lines"
