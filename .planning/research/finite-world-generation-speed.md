# Finite-world generation speed

## Minecraft gameplay

On arm64 macOS 27.0, the existing NeoForge 1.21.1 headless probe reached server-ready 7.6 seconds sooner on a fresh seed-1 save. It used the probe’s 98,304-block world, Java 21, and the host release JNI library. Run `./gradlew --offline --console=plain runProbeServer` from `tethys-mod` in a separate clean checkout per revision. The task replaces its own `run/probe/world` save. Read the server’s `Done` timestamp and the mod’s world-open log. Gradle build time is excluded.

| Measurement | Gameplay branch `5152b2c` | Integrated build `c3fd22c` |
| --- | ---: | ---: |
| Minecraft server-ready, one fresh launch each | 67.954 s | 60.366 s |
| Tethys world open, server log | 62 s | 55 s |
| Process peak resident memory at world open, server log | 2.4 GiB | 1.5 GiB |
| First exact chunk in an unbuilt region, median of three | 1,462 ms | 942 ms |
| Already-built chunk read, median of per-run p50s | 5.08 µs | 5.83 µs |
| Already-built chunk read, median of per-run p95s | 5.25 µs | 6.04 µs |

Both servers reported `verdict=PASS`. Their probe reports matched byte for byte, including spawn `(81680, 117, 26640)`, grass, ocean blocks, heightmaps and sampled biomes. All 34 Tethys cache files common to the two saves matched byte for byte. The optimized background builder had finished three additional regions by shutdown.

For the chunk measurements, start each JVM with a private copy of the same probe’s `world/tethys` cache containing the world pin, broad data and region inputs, with the detailed region files omitted. Open seed 1 through `TethysWorld` with the probe width and column settings `(5, 64, -512, 2031)`. At chunk `(5760, 384)`, check that `fillChunkLod` reports a coarse result, then time the first blocking `fillChunk`. For the warm route, warm up 128 calls on the starting chunk. Time 4,096 calls across a 32-by-32 chunk square in row-major order, repeating the square four times with reusable output arrays. The background builder runs normally. Run the builds in baseline, optimized, optimized, baseline, baseline, optimized order.

Cold measurements were 1,432, 1,462 and 1,702 ms on the gameplay baseline, and 976, 924 and 942 ms on the optimized build. Every route produced the same checksum over surface heights, water heights and materials (`c2edb003d1fd0001`). These measurements cover the mod’s real Java-to-Rust terrain read. Client frame times, server tick times, and the rest of Minecraft’s chunk pipeline require separate instrumentation. Warm reads cost about 0.75 µs more per call on this host.

## Default-width standalone generation

Use separate worktrees for the memory baseline (`2047658`) and the release generator (`de396c8`). Build and run each revision serially into a fresh directory using rustc 1.100.0. The default snaps to 196,608 blocks, with 16 region cores per side and one region worker.

```sh
cargo build --release --locked --offline --bin tethys
/usr/bin/time -l target/release/tethys world regions --seed 1 --out "$fresh_dir"
```

| Seed 1 | Memory baseline | Optimized release |
| --- | ---: | ---: |
| Elapsed | 1,060.41 s | 530.02 s |
| World creation | 810.4 s | 375.9 s |
| Region generation | 249.9 s | 153.8 s |
| CPU instructions retired | 21.30 trillion | 14.30 trillion |
| Peak physical footprint, decimal GB | 3.20 GB | 3.45 GB |

Each run built 202 regions, skipped 54 ocean-only regions and started with zero cached regions. All 254 relative paths and file contents matched. A second seed (`2444543505858278042`) on the same final terrain source, before enabling ThinLTO, also matched its 254 archived files. The earlier memory benchmark clocked 637.41 seconds on seed 1. Shared-host load affects elapsed time, so the 50% single-pair reduction should be read alongside the 33% reduction in instructions. The standalone physical footprint is the macOS `time -l` counter, while the game table reports JVM process RSS at world open.

## Implementation

- Terrain fields at the same coordinate share its noise displacement and cubic interpolation weights. Independent rows write directly into the corresponding output arrays, preserving each field’s arithmetic order.
- Plate gathering visits covered intervals on each row and resolves candidates in their original order. The wall calculation skips a redundant solve when all initial factors are exactly one.
- The vertical distance transform scans successive site midpoints and keeps the earlier padded site on a tie. The horizontal pass reuses wrapped indices.
- The broad crust pass writes continental share, thickness and age into their final arrays and samples trench depth alongside the flexure correction, eliminating a whole-grid intermediate array of pairs.
- Release builds use ThinLTO and one codegen unit. On identical intermediate source (`88da6d5`) this reduced elapsed time from 595.00 to 516.31 seconds and instructions from 16.26 to 14.34 trillion. Both runs matched all 254 reference files. After the broad crust change the final release measured 530.02 seconds and 3.45 GB, compared with 4.55 GB for the intermediate ThinLTO run.
