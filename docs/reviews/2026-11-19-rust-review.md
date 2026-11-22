# Rust review: Tethys workspace (2026-11-19)

Scope: all crates. That is `tethys-engine` (10.0k src lines + 3.0k test lines), `tethys-cli`, `tethys-render` and `tethys-viewer`, about 16k source lines plus 4.3k test lines. The review used the beautiful-rust `rust-review` skill. It was split across five parallel reviewers, and the top findings were spot-checked against the code by hand. I treated the workspace as **application code** (edition 2024, `publish = false`).

Tools:
- `cargo fmt --check` passes.
- `cargo test --workspace` passes in debug.
- `cargo test -- --ignored` fails one test (see M1).
- Pedantic clippy gives about 600 warnings. They are mostly numeric casts, doc backticks and float compares, so they are not itemised here.

Verdict: the code has strong determinism discipline. There is no `HashMap`, it uses `libm` transcendentals, fixed reduction orders and total-order keys, and `mapfile::decode` is safe against hostile input. The serve endpoint is hardened. The real problems are concentrated in a few places:
- cache-key coverage
- two kinematic/preview correctness bugs
- a test setup whose default run skips 34 of 81 engine integration tests and hides one failing test

## Must fix

| # | Where | Finding | Verified |
|---|---|---|---|
| M1 | `tethys-engine/tests/uplift_relief.rs:232` | `arcs_peak_along_their_volcanic_front` **fails** (395/499 transects centred, needs 80%). It is hidden by `cfg_attr(debug_assertions, ignore = "16k … release")`, so `cargo test` stays green while a phase criterion is red. It is tracked in WINDOWS.md for 01.2-14 Task 3, but the ignore reason doesn't say so. Fix: `#[ignore = "known failing since 01.2-12 …; re-pick in 01.2-14 Task 3"]`. | reviewer ran it |
| M2 | `pipeline.rs:188` vs `:276` | `ENGINE_VERSION` is written into every map-file header but is **not in the cache key**. After a version bump, a warm cache keeps old-header bytes while `no_cache` writes new ones. That file's blake3 feeds downstream `InputRef` hashes and keys, so the output tree depends on cache history. This breaks the "bytes depend only on (seed, k, params)" contract. Fix: `put(&mut h, ENGINE_VERSION.as_bytes())` next to `SCHEMA_VERSION`, plus a stale-version test. | yes |
| M3 | `stages/tectonics/history.rs:429` | **Removed (docked) plates still drive the step-compression factor.** `reach` folds `max_displacement` over all plates with no `!removed` filter. `draw_motions` keeps giving ghosts velocities, and as they drift their pivot-to-corner reach grows. That shrinks `f` for every live plate. Fix: `.filter(\|pl\| !pl.removed)` (and optionally zero the ghosts' motion). Changes output, so bump `code_version` to 11. | yes |
| M4 | `stages/preview.rs:182` (+`:254`) | **The erosion preview blurs the solved change when the solve grid matches the continent size.** `upsample_bspline` is approximating, and at `n == w` it samples t=0, giving weights 1/6, 2/3, 1/6. With the default `grid_cap` that covers every continent up to 8192 blocks, and 1-cell channels come out about ⅓ shallower. Fix: when `n == w`, pass `change` through unchanged. | yes |
| M5 | `tethys-viewer/src/app.rs:223`, `:406` | A rejected Regenerate commits the bad seed, k and overrides before the engine validates them. After that, every stage, layer or hillshade change re-sends the bad key and fails, so the map on screen can't be browsed. Fix: on a view error for a new gen key, restore `seed`, `k` and `overrides_flat` from `self.shown`. | reviewer |

## Should fix

**Correctness / robustness**
- S1 `preview.rs:192, :327`: preview treats `h <= sea` as sea. Everywhere else (relief, crust, report, tests) uses `>= sea` as land. Relief clamps noise-sunk land to exactly `sea`, which creates spurious inland outlets. This is reachable with `noise_taper_m = 0` or when amplitude ≫ taper.
- S2 `tectonics.rs:396` `history_for`: deserializes params without `validate()`, and `history::run` divides by `speed_max_mm_yr`. This is latent: today it only receives already-resolved bytes.
- S3 `pipeline.rs:257`: a cache hit trusts the file. A corrupt or truncated file (`write_atomic` doesn't fsync) fails `generate` permanently. `header.cache_key` and the layer dtypes are never checked, so a mismatch reaches the `panic!` in `Inputs::f32/u8`. Fix: on a decode error or mismatch, fall through and recompute.

**Errors**
- S4: `EngineError` (`pipeline.rs:77`), `MapFileError` (`mapfile.rs:159`) and `RenderError` (`tethys-render/src/lib.rs:144`) have empty `impl Error {}`, so `source()` drops the chain. `EngineError::Io` also loses the path. (C-GOOD-ERR)
- S5 `tethys-render/src/cell.rs:45, :82`: `CellError` has no `Display`/`Error`, and `Internal(String)` stringifies the mapfile error.
- S6 `determinism.rs:160`, `report.rs:101`: caller mistakes (`orders == 0`, `< 2`) are reported as fake I/O errors. Add `EngineError::InvalidArgument`.
- S7 `tethys-cli/src/main.rs:210, :218`: `--params` parse errors don't name the file, and `--set` errors don't name the item.
- S8 `main.rs:125`: `report --orders` has no upper bound and is checked by hand. Use `value_parser!(u8).range(0..=8)`, the same as `check-determinism`.

**Maintainability**
- S9: layer codes are redefined per stage as magic numbers (`crust.rs:63-75`, `uplift.rs:48-50, 213-221`; tests: `uplift_relief.rs:98-104` plus bare `1`/`2` in several tests). Import single `pub(crate)` constants or `EventKind::code()` instead.
- S10 `plates.rs:71-81, 456, 535, 581`: nine per-cell memory fields are copied by hand at 4–5 sites. A `CellMem` record with one get/set would stop a future field from being silently dropped.

**Tests**
- S11: the `cfg_attr(debug_assertions, ignore)` reason is stale. The dev profile already builds the engine at opt-level 3, and the 34 skipped tests take about 30–45 s per binary. Use plain `#[ignore = "slow …; --include-ignored"]` and document or CI-gate `cargo test -- --include-ignored`.
- S12: missing fast unit tests:
  - the new speed-scaling in `history::run`
  - the D-19 tie rules in `plates.rs` (`resolve`, `fill_gap`, `split`, `recentre`)
  - the uplift zone geometry (`zone_depth`, `box_sum`, `fault_kinematics`)
  - the criterion5 fast-uplift mask
- S13 `tests/preview.rs:192`: a wall-clock assert (`elapsed_ms <= 4000`) runs while parallel 16k tests share the cores, so it is flaky. Gate it behind an env var.
- S14: test dirs are never removed. `target/tmp` holds about **19 GB** (continent 9.7 G, uplift_relief 7.0 G, tectonics 2.4 G). Add an RAII `FreshDir` that keeps the directory only on failure.
- S15 `continent.rs:401…611`: five tests each regenerate the same 12 coast continents (60 crust runs). Share them through a `OnceLock`.
- S16 `tethys-render`: public fns have no `# Errors`/`# Panics` docs (`hillshade` panics on a length mismatch). `Cmap`, `RenderError` and `CellValue` are undocumented.

## Consider
- `mapfile::decode` accepts non-canonical files (overlapping or gapped offsets, trailing bytes, duplicate names). Check `encode(decode(b)) == b` on cache hits.
- `report.rs:606`: the determinism pass uses `trees_compared >= 1`; it should be `>= 2`.
- `report.rs:503`: `moved()` zips masks of unequal length silently. Add a `debug_assert_eq!`.
- `plates.rs:643`: `transfer` may overwrite crust the receiving plate already owns. Guard with `!dst.local.owned[l]`, or comment that it's intended.
- `history.rs:265, 676, 720, 913`: `len() as u8` depends on the distant `MAX_PLATES` bound. Use `u8::try_from(..).expect(..)`.
- `uplift.rs:285, 455`, `crust.rs:455`: an infinite distance transform becomes NaN with no guard. Unreachable today.
- `tethys-viewer/src/section.rs:69`: `heights.len() - 1` can underflow on the UI thread. `worker.rs:136`: stale cell or profile jobs force the worker to regenerate the old run.
- `/cell` decodes every layer of every stage per request (`cell.rs:82`), which is slow for hover. `serve` has unbounded cache growth, which is acceptable for 127.0.0.1.
- `#[allow]` without `reason =` at `pipeline.rs:369` and about 10 viewer sites. Prefer `#[expect(..., reason = "...")]`.
- Smaller items: duplicate box filters (`crust::box_mean` / `uplift::box_sum`), `classify` re-implements `rules::neighbours`, a `Vec` built only to count in `try_split`, `Failure::respond` re-parses its own JSON, `Overrides::set` turns malformed JSON into a string, and four public pipeline structs lack `Debug`.

## What's already good
- Determinism is designed in: there is no `HashMap`/`HashSet` anywhere, it uses counter-based splitmix hashing, `libm` twiddles and transcendentals, and fixed reduction orders. The priority-flood key keeps `Ord` and `Eq` consistent, and `serde_json` is built without `preserve_order`. The `disallowed_methods`/`disallowed_types` lints are set to deny.
- Canonical parameter bytes are serialised from the structs, so equivalent spellings can't change cache keys. Validation is table-driven and errors name the exact `section.field`.
- `mapfile::decode` uses checked arithmetic and validates before allocating. The writer rejects NaN with the stage, layer and index. All writes go through `write_atomic`.
- `serve` binds to 127.0.0.1 only, guards against DNS rebinding, guards Origin/Sec-Fetch-Site, builds paths only from integers, and catches panics in `spawn_blocking`.
- The tests check real physics: the gFlex closed form, Parsons-Sclater, Airy, and the tilted-plane steady state. The EDT is verified bit for bit against brute force. Engine tests use descriptive `expect` messages and collect all failures before asserting.
- The viewer worker collapses its queue, drops stale results by id and key, and turns panics into `FieldError`.

## Lints
Only `tethys-engine` has a `[lints.clippy]` table. A `[workspace.lints]` based on the BeautifulRust config (https://github.com/morganlinton/BeautifulRust, `lints/lints.toml` and `lints/clippy.toml`), with blanket pedantic cast noise turned off, would have caught these mechanically:
- the `#[allow]`s without a reason (`allow_attributes_without_reason`)
- the `as u8` rank casts (`cast_possible_truncation`)
- the `section.rs` underflow (`arithmetic_side_effects`)
- the missing `# Errors`/`# Panics` docs
