# Finite-world generation memory investigation

2026-11-27. The working target is 4 GB peak physical footprint for the standalone generator at the default world width, with identical terrain. All memory numbers below use decimal GB. The runs used an Apple Silicon Mac, release builds, the default 196,608-block playable width, and fresh output directories.

## Measurements

| Seed and workload | Revision or reference | Peak footprint | Maximum RSS | Wall time |
| --- | --- | ---: | ---: | ---: |
| Seed 1, full world and regions | Archived Phase 02.2 run (`target/u14/alt-time-1.txt`) | 7.48 GB | 5.29 GB | 484.7 s |
| Seed 1, full world and regions | `da85b0e`, both changes | 5.45 GB | 4.15 GB | 558.3 s |
| Seed 1, creation, selecting ocean-only region 8,8 | `b9aa73e`, current baseline | 6.98 GB | 4.51 GB | 473.1 s |
| Seed 1, same selected region | `b890c67`, plateau and grid lifetimes | 6.30 GB | 4.50 GB | 489.8 s |
| Seed 2, tectonic history, crop and overview only | `b9aa73e` | 2.26 GB | 2.14 GB | 448.7 s |

The full-world reduction against the archived run is 2.03 GB (27%). The two creation-only runs were measured afresh with the same CLI arguments. The selected region is ocean-only on seed 1, so both executed world creation and wrote zero region files. The new runs shared the machine with other benchmarks during parts of world creation. Treat elapsed times as observations; an isolated timing comparison is still needed. Physical footprint and RSS are distinct macOS process metrics. These runs cover the standalone Rust process.

## Where memory went

The default broad grid, including its border, is 6,400 × 6,400. Each full-grid `f32` layer occupies 164 MB. The first change delays sampling wedge position and deformation age until their first consumers. The land-ground average now keeps incoming and outgoing rows in a circular buffer and preserves the previous accumulation order.

Baseline stack samples above 5 GB included enclosed-water handling and the distance transform inside `broad_crust`. Distance-only callers previously paid for full grids of nearest-cell IDs as well as distances. The second change computes exact vertical distances in the output grid and applies the existing horizontal envelope to each row in place. Callers needing site IDs still use the feature transform, which now frees its column scratch before splitting the final result.

On the combined build a sample around 5 GB included `world_zones` and `zone_depth`. The kernel high-water mark was already reached during world creation and held through region generation. A stack sample identifies work underway and does not assign retained bytes to a particular allocation. The next experiment is to measure live grid sizes across the transition from crust and coast processing to uplift zones, then release or reuse the largest overlapping arrays. Another 1.45 GB of peak footprint must be removed on seed 1 to reach 4 GB. Seeds 2 and 2444543505858278042 still require full-world measurements on the optimized build.

## Output verification

Seed 1 retained world key `b4615d5ac4a3b325`. Compared relative paths and file contents against the existing Phase 02.2 reference cache. All 49 broad tiles, all 202 generated region files and all three world metadata files were byte-identical. The other 54 regions were ocean-only. The fresh baseline and the first candidate also matched across all 52 files they wrote. The combined build passed 272 engine library tests, with three ignored, plus formatting and engine Clippy checks. A new test compares the distance-only result to the feature transform on all 512 possible 3 × 3 masks.

## Reproduction on macOS

Use distinct, empty output paths for each revision. Running one generator at a time also gives a cleaner timing comparison.

```sh
cargo build --locked --release --bin tethys
/usr/bin/time -l target/release/tethys report --world --seed 1 --out "$RUN_DIR"
```

Read `maximum resident set size` and `peak memory footprint` from `time` output. For the creation-only comparison add `--only 8,8`. Compare the complete `worlds/1/b4615d5ac4a3b325` directories recursively to check every generated file.
