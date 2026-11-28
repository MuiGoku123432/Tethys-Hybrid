# Finite-world generation speed

## Reproduce the comparison

Use separate worktrees for the memory baseline (`2047658`) and the optimized generator (`d2b29fa`). Build and run each revision serially. Use a fresh output directory each time. These measurements cover the standalone Rust generator on arm64 macOS 27.0 with rustc 1.100.0. Startup, world creation, region generation and all on-disk writes are included in elapsed time.

```sh
cargo build --release --locked --offline --bin tethys
/usr/bin/time -l target/release/tethys world regions --seed 1 --out "$fresh_dir"
```

The default configuration snaps to a 196,608-block world with 16 region cores per side. The benchmark retains the default region worker count of one. For seed 1 it builds 202 regions, skips 54 ocean-only regions and starts with zero cached regions. Compare the full sets of relative file paths and their uncompressed or compressed bytes exactly as written. On macOS, read `peak memory footprint` from `time -l` for the physical footprint in decimal GB. Maximum RSS is a different counter.

## Implementation

- Adjacent terrain fields sampled at the same coordinate share one displacement and one set of cubic spline weights. Each field keeps the original interpolation order. Independent row slices let the sampler write directly to the destination arrays.
- Plate gathering visits each plate's covered intervals on a row and resolves candidates in the original order. The wall calculation reuses the first result when all its factors are exactly one.
- The vertical distance transform finds the nearest occupied site in a column by scanning successive site midpoints. Midpoint ties keep the earlier padded site. The horizontal pass reuses precomputed wrapped indices.
- The broad crust pass writes continental share, thickness and age into their final arrays and samples trench depth alongside the flexure correction. This removes a whole-grid intermediate array of pairs.
