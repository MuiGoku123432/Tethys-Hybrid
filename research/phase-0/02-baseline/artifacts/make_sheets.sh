#!/usr/bin/env bash
# Contact sheets of the per-continent renders (4 seeds a sheet), from target/phase0/renders/cont.
# usage: make_sheets.sh OUT_DIR LAYER...   (LAYER like relief_height)
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/../../../.." && pwd)
R=$root/target/phase0/renders/cont
out=$1; shift
mkdir -p "$out"
for layer in "$@"; do
    for grp in "7401 7402 7403 7404" "7405 7406 7407 7408" "7409 7410 7411 7412" "1 42 1337 20261210"; do
        files=()
        for s in $grp; do files+=("$R/s${s}_k0_0_${layer}.png"); done
        n=${grp// /_}
        magick montage -label '%t' "${files[@]}" -tile 2x2 -geometry 800x700+4+4 \
            -background '#222' -fill white -quality 88 "$out/cont_${layer}_s$n.jpg"
    done
done
