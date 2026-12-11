#!/usr/bin/env bash
# Re-renders every row of fixtures.tsv into OUT (default: images/fixtures beside this script),
# so a later phase can put the same views side by side with these.
#
# usage: render_fixtures.sh [OUT_DIR]
# env:   TETHYS            the CLI to render with (default target/release/tethys)
#        BLOCKVIEW         the block-scale viewer (default target/phase0/chunkbench-target/release/blockview)
#        CONT_CACHE        per-continent cache root (default target/phase0/cont)
#        WORLD_CACHE_breathe / WORLD_CACHE_default
#                          finite-world cache roots (default target/phase0/cache-breathe, cache-default)
#
# Per-continent rows generate what they need. Finite-world rows read a world that is already in
# the cache (`tethys world regions --seed S [--preset breathe] --out CACHE`); block rows (wblk)
# open it through the game's session, which creates the world again when the cache was written
# by the CLI and holds no history sidecar (about 16 minutes, once per seed).
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/../../../.." && pwd)
cd "$root"
out=${1:-$here/images/fixtures}
T=${TETHYS:-target/release/tethys}
B=${BLOCKVIEW:-target/phase0/chunkbench-target/release/blockview}
cont=${CONT_CACHE:-target/phase0/cont}
tmp=target/phase0/fixture-tmp
mkdir -p "$out" "$tmp"
: > "$out/fixtures_blocks.jsonl"

while IFS=$'\t' read -r id mode seed preset layer view what; do
    case "$id" in ''|\#*) continue ;; esac
    presetarg=()
    wcache=target/phase0/cache-default
    if [ "$preset" != "-" ]; then
        presetarg=(--preset "$preset")
        var="WORLD_CACHE_$preset"
        wcache=${!var:-target/phase0/cache-$preset}
    else
        wcache=${WORLD_CACHE_default:-target/phase0/cache-default}
    fi
    case "$mode" in
        cont)
            stage=${layer%%/*}; lname=${layer##*/}
            "$T" render --seed "$seed" --k 0,0 --stage "$stage" --layer "$lname" --cache "$cont" --out "$tmp" > /dev/null
            src="$tmp/s${seed}_k0_0_${stage}_${lname}.png"
            if [ "$view" = full ]; then
                magick "$src" -resize 1100x1100 -quality 90 "$out/$id.jpg"
            else
                magick "$src" -crop "$view" +repage -filter point -resize 200% "$out/$id.png"
            fi
            ;;
        wover)
            "$T" render --world --seed "$seed" "${presetarg[@]}" --cache "$wcache" --out "$tmp" > /dev/null
            magick "$tmp/s${seed}_world_broad.png" -resize 1400x1400 -quality 90 "$out/$id.jpg"
            ;;
        wreg)
            "$T" render --world --seed "$seed" "${presetarg[@]}" --cache "$wcache" --region "$view" --out "$tmp" > /dev/null
            cp "$tmp/s${seed}_world_r${view/,/_}.png" "$out/$id.png"
            ;;
        wblk)
            IFS=, read -r x0 z0 size <<< "$view"
            extra=()
            [ "$preset" != "-" ] && extra=("preset=$preset")
            "$B" "$wcache" "$seed" "$x0" "$z0" "$size" "$tmp/$id.ppm" "${extra[@]}" \
                | sed "s/^{/{\"id\": \"$id\", /" >> "$out/fixtures_blocks.jsonl"
            magick "$tmp/$id.ppm" -quality 90 "$out/$id.jpg"
            ;;
        *) echo "unknown mode $mode in $id" >&2; exit 1 ;;
    esac
    echo "$id  $mode  seed $seed  $layer  $view  ($what)"
done < "$here/fixtures.tsv"
