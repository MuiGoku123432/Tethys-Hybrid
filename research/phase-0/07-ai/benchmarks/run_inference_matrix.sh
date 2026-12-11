#!/usr/bin/env bash
# Drives bench_inference.py over the model/size/device matrix; one process per config.
# usage: run_inference_matrix.sh gpu|cpu  > results/inference_<gpu|cpu>.jsonl
set -u
cd "$(dirname "$0")"
MODELS="fno_compact fno_medium fno_compact_real fno_medium_real unet_small"
if [ "$1" = gpu ]; then
  for m in $MODELS; do for n in 256 512 1024 2048; do for amp in 0 1; do
    python bench_inference.py --model $m --n $n --device cuda --amp $amp 2>/dev/null | tail -1
  done; done; done
else
  for m in $MODELS; do for n in 256 512 1024; do
    taskset -c 0 python bench_inference.py --model $m --n $n --device cpu --threads 1 2>/dev/null | tail -1
    python bench_inference.py --model $m --n $n --device cpu --threads 32 2>/dev/null | tail -1
    taskset -c 0-15 python bench_inference.py --model $m --n $n --device cpu --threads 8 2>/dev/null | tail -1
  done; done
fi
