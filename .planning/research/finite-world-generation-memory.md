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

On the combined build a sample around 5 GB included `world_zones` and `zone_depth`. The kernel high-water mark was already reached during world creation and held through region generation. A stack sample identifies work underway and does not assign retained bytes to a particular allocation. At `da85b0e`, the measured gap to 4 GB was 1.45 GB on seed 1. The follow-up below tracks the peak through broad relief and region generation.

## Output verification

Seed 1 retained world key `b4615d5ac4a3b325`. Compared relative paths and file contents against the existing Phase 02.2 reference cache. All 49 broad tiles, all 202 generated region files and all three world metadata files were byte-identical. The other 54 regions were ocean-only. The fresh baseline and the first candidate also matched across all 52 files they wrote. The combined build passed 272 engine library tests, with three ignored, plus formatting and engine Clippy checks. A new test compares the distance-only result to the feature transform on all 512 possible 3 × 3 masks.

## Follow-up at the default world size

On seed 1, `tethys world regions --seed 1 --out "$RUN_DIR"` completed with a peak physical footprint of **3.81 GB** and maximum RSS of **4.57 GB**. It generated the world in 419.2 seconds and built all 202 land-bearing regions in 218.1 seconds. All 254 saved files matched the reference byte for byte. This meets the 3–4 GB physical-footprint target on one tested seed with the ordinary generation defaults.

Each row covers a fresh full-world run with all land-bearing regions. The `report --world` command defaults to four region workers. The ordinary `world regions` generation command defaults to one. Both commands accept `--workers 2`. The figures are for the standalone Rust process on Apple Silicon.

| Seed | Revision and command | Region workers | Peak physical footprint | Maximum RSS | Wall time |
| --- | --- | ---: | ---: | ---: | ---: |
| 1 | `219111b`, fresh control | 4 | 5.52 GB | 4.59 GB | 552.6 s |
| 1 | `219111b`, fresh control | 2 | 7.18 GB | 6.04 GB | 679.3 s |
| 1 | `ecf492f`, earlier release and reuse of crust buffers | 4 | 5.57 GB | 5.17 GB | 958.7 s¹ |
| 1 | `0eef1ba`, also using 512-cell calculation tiles | 4 | 5.56 GB | 4.46 GB | 536.0 s |
| 1 | `0eef1ba` | 2 | 4.30 GB | 4.36 GB | 537.9 s |
| 2444543505858278042 | `0eef1ba` | 2 | 4.28 GB | 4.70 GB | 528.4 s |
| 1 | `0eef1ba`, ordinary `world regions` | 1 (default) | **3.81 GB** | 4.57 GB | 637.4 s |

All rows except the last ran `report --world`, which also computes world statistics after generating the regions.

¹ The engine integration suite shared the machine during this run. Each configuration was measured once. The control reached a higher peak on the later two-worker run, already during world creation. The two-worker comparison on seed 1 shows 7.18 GB on the previous revision and 4.30 GB on the new one. More repetitions on an idle machine would be needed to estimate a typical saving.

`ecf492f` releases full-grid crust inputs after their final use, reuses elevation buffers, and flood-fills connected ocean from the grid edges before classifying inland water. Stack samples then showed concurrent relief tiles consuming substantial scratch space. `0eef1ba` computes those tiles in 512-cell squares with the existing smoothing margins. The broad cell size stays at 32 blocks and the persisted tile size stays at 1,024 cells.

The four-worker seed-1 run still peaked at 5.56 GB. Changing to two region workers on the same binary saved 1.26 GB. The region stage took 120.6 seconds with two workers and 100.4 seconds with four. Total elapsed times differed by 1.9 seconds. On the two-worker run, `proc_pid_rusage` recorded a 4.05 GB lifetime peak before the broad tiles had finished writing. The 4.30 GB peak arrived as the first region workers computed relief. Reducing their smoothing scratch space is the next measured opportunity. Both full runs with two workers are within 0.31 GB of the 4 GB target.

Each seed reproduced all 254 files byte for byte, including 49 broad tiles, 202 region files and 3 metadata files. Seed 1 matched both the fresh control and the original reference. The second seed matched the Phase 02.2 cache under key `07315683ede2b253`. All 36 seed-1 report lines after the output path and timings also matched the control, including the terrain statistics and seam checks. The crust and buffer changes passed 413 engine tests, with 22 ignored by the standard suite. On the final revision, the separately enabled integration test `broad_pass_repeats_and_its_tiles_match_the_whole_grid` passed, as did formatting and engine Clippy with warnings denied.

## Reproduction on macOS

Use distinct, empty output paths for each revision. Running one generator at a time also gives a cleaner timing comparison.

```sh
cargo build --locked --release --bin tethys
/usr/bin/time -l target/release/tethys report --world --seed 1 --out "$RUN_DIR"
```

Read `maximum resident set size` and `peak memory footprint` from `time` output. For the creation-only comparison add `--only 8,8`. Compare the complete `worlds/1/b4615d5ac4a3b325` directories recursively to check every generated file.
