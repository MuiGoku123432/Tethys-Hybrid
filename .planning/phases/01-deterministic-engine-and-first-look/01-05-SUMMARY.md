---
phase: 01-deterministic-engine-and-first-look
plan: 05
subsystem: render
status: complete
tags: [rust, png, render-core, colour-maps, viridis, vik, font8x8, hillshade, legend, sidecar, layers-json]

requires:
  - phase: 01-02
    provides: "mapfile::read, Header, LayerData, Stage trait, LayerSpec, stages::find/PIPELINE, generate runner with --through and cache"
  - phase: 01-04
    provides: "PIPELINE = crust, uplift, relief with height/uplift/base_height layers and their specs"
  - phase: 01-01
    provides: "hex, SCHEMA_VERSION, ENGINE_VERSION, Overrides, build_overrides, parse_k"
provides:
  - "One render core in tethys-cli/src/render.rs: Cmap, RenderOpts, Resolved, Rgba, RenderError, find_layer, load_layer, resolve, render_layer, hillshade, legend, compose_with_legend, encode_png, sidecar, LEGEND_WIDTH, HILLSHADE_SOURCE"
  - "Embedded VIRIDIS, VIK and FONT8X8_BASIC tables (tethys-cli/src/render/tables.rs)"
  - "tethys render (PNG with burned-in legend + km scale bar, plus JSON sidecar with param_hash and cache_key)"
  - "tethys layers (layers.json from PIPELINE output specs) and main.rs layers_json() for plan 01-06"
  - "THIRD_PARTY.md provenance record"
affects: [01-06 viewer serve module, 01-07 viewer UI, later phases adding stages (layers.json picks them up automatically)]

actuals:
  tokens: 16470      # chars/4 over added lines of the plan diff, Cargo.lock excluded (65878 chars; tables.rs is generated)
  tasks: 3
  commits: 5
plan_head_before: 688b421bf176ad78f954320c8c57249b25886690
plan_head_after: bd9174c728163e1613438a2c1616e239400e337f

tech-stack:
  added: [png 0.18.1 (CLI crate only), serde_json 1.0.154 (now also a direct CLI dependency)]
  patterns:
    - "Validate stage/layer names against PIPELINE (render::find_layer) before generating or touching the filesystem; output names built only from integers and validated names"
    - "Colour index = round(clamp((v - lo) / (hi - lo), 0, 1) x 255), log10 variant when --log; NaN maps to index 0"
    - "Default cmap: u8 -> categorical, signed -> vik with [-m, m], else viridis with [min, max] widened to [v, v + 1] when flat"
    - "Hillshade: central differences over the real neighbour distance (edges clamped), VE 2.0, L = (-0.5, -0.5, 1/sqrt 2), shade = 0.35 + 0.65 x max(0, n.L)"
    - "Vendored data: download to target/vendor-src, convert with python3 -I target/vendor-tools/gen_tables.py, commit only the generated Rust plus THIRD_PARTY.md sha256"

key-files:
  created:
    - tethys-cli/src/render.rs
    - tethys-cli/src/render/tables.rs
    - tethys-cli/tests/render.rs
    - THIRD_PARTY.md
  modified:
    - tethys-cli/Cargo.toml
    - Cargo.lock
    - tethys-cli/src/main.rs

key-decisions:
  - "Render core lives only in tethys-cli/src/render.rs; the engine gained no image or text dependency (cargo tree check passes)"
  - "LEGEND_WIDTH = 240 px rather than about 200 so 14-character layer names (boundary_class) fit at text scale 2"
  - "Hillshade is always sourced from relief/height (A7); render generates through relief unless --no-hillshade"
  - "Table conversion uses round-half-up on the source decimal text (Decimal), not binary float rounding"
  - "Categorical palette is a hand-picked 16-colour list, so it needs no third-party record"
  - "Colour-bar end labels append units only when they are short (<= 6 chars, no spaces); long code-table units are word-wrapped above the bar instead"

patterns-established:
  - "The viewer (01-06/01-07) calls the same render.rs functions; it serves render_layer output bare and legend() as a separate image"
  - "Any new embedded third-party asset gets a THIRD_PARTY.md section with URL, commit seen, licence and sha256"

requirements-completed: [VWR-01, VWR-03]

coverage:
  - id: D1
    description: "tethys render --seed 42 --k 0,0 --stage relief --layer height writes a valid PNG and a sidecar with cache_key, param_hash, engine_version, schema_version and seed \"42\""
    requirement: VWR-01
    verification:
      - kind: e2e
        ref: "Task 1 verify: cargo run -p tethys-cli -- render ... --out target/p04-t1 --cache target/p04-cache (PNG signature 89504e470d0a1a0a, sidecar greps)"
        status: pass
      - kind: integration
        ref: "tethys-cli/tests/render.rs#relief_height_png_matches_sidecar_and_sidecar_has_every_key"
        status: pass
    human_judgment: false
  - id: D2
    description: "Colour scaling, symmetric vik default centred on 0, flat-layer widening, log refusal, non-ASCII '?' glyph, NW hillshade, legend/compose dimensions, metre labels"
    requirement: VWR-03
    verification:
      - kind: unit
        ref: "cargo test -p tethys-cli --bin tethys render (8 tests)"
        status: pass
    human_judgment: false
  - id: D3
    description: "uplift render with --min -500 --max 3000 records range [-500.0, 3000.0], legend true, hillshade true; --log on relief/height exits 1 naming log"
    requirement: VWR-03
    verification:
      - kind: e2e
        ref: "Task 2 verify commands (target/p04-t2)"
        status: pass
    human_judgment: false
  - id: D4
    description: "layers.json lists crust, uplift, relief in PIPELINE order with layers in declared order and full specs; height-like layers in m"
    requirement: VWR-01
    verification:
      - kind: integration
        ref: "tethys-cli/tests/render.rs#layers_json_lists_stages_in_pipeline_order_with_layer_specs, #height_like_layers_are_in_metres"
        status: pass
      - kind: e2e
        ref: "cargo run -p tethys-cli -- layers --out target/p04-t3"
        status: pass
    human_judgment: false
  - id: D5
    description: "Unknown stage or layer exits 1 listing valid names and writes no files; crust/boundary_class uses the categorical map"
    requirement: VWR-01
    verification:
      - kind: integration
        ref: "tethys-cli/tests/render.rs#unknown_layer_exits_1_lists_valid_names_and_writes_nothing, #crust_boundary_class_uses_categorical_colour_map"
        status: pass
    human_judgment: false
  - id: D6
    description: "ENG-05 regression with crust, uplift and relief in PIPELINE"
    verification:
      - kind: integration
        ref: "cargo test --release -p tethys-cli --test determinism (1 passed, 13.08 s)"
        status: pass
    human_judgment: false
  - id: D7
    description: "Legend readability (colour bar, labels, scale bar, hillshade) on the real relief render"
    verification:
      - kind: other
        ref: "target/p04-t2/s42_k0_0_relief_height.png inspected visually by the executor"
        status: pass
    human_judgment: true

duration: 9min
completed: 2026-11-18
---

# Phase 1 Plan 05: Render Core, `tethys render` and `tethys layers` Summary

**One render core in `tethys-cli/src/render.rs` turns any stage layer into a native-resolution heat-map PNG. It uses embedded viridis or vik tables, or a fixed categorical palette for code layers. It supports range, log and colour-map controls and multiplies in a NW Lambert hillshade from relief height. A 240 px legend strip is drawn in font8x8 with the colour bar, unit labels and a km scale bar. Every render writes a JSON sidecar that carries both `param_hash` and `cache_key`. `tethys layers` writes `layers.json` straight from the PIPELINE stage specs.**

## Performance

- **Duration:** 9 min
- **Started:** 2026-11-18T17:13:43Z
- **Completed:** 2026-11-18T17:22:40Z
- **Tasks:** 3 (tracer + 2 TDD)
- **Files modified:** 7 (4 created, 3 modified)

## Accomplishments

- `tethys render --seed S --k X,Z --stage ST --layer L --out DIR [--cache DIR] [--params F] [--set S.F=V] [--cmap viridis|vik|categorical] [--min F --max F] [--log] [--no-hillshade]` writes `DIR/s{S}_k{X}_{Z}_{ST}_{L}.png` (map plus legend strip) and a `.json` sidecar beside it. The sidecar holds schema_version, engine_version, seed (string), k, stage, stage_code_version, layer, units, meaning, range, data_range, colour_map, log, hillshade, hillshade_source, legend, param_hash, cache_key, width, height, metres_per_cell and png.
- `tethys layers --out DIR` writes `DIR/layers.json`: schema_version, engine_version, and the stages in PIPELINE order. Each stage has name, code_version and inputs, plus its layers with name, units, meaning, valid_range, dtype and signed.
- The engine is untouched. `cargo tree -p tethys-engine -e normal` shows no png, axum or tokio.
- The relief render (1630 x 1630 cells at 160 m/cell, so a 1870 x 1630 PNG) shows the vik ramp centred on sea level, the labels "3572 m" and "-3572 m", a "20 km" scale bar and visible NW shading on the uplift belts.

## Task Commits

1. **Task 1: End-to-end `tethys render` (tracer):** `f9c4354` (feat). The tracer gate re-ran the automated verify end to end: it passed, so expansion went ahead.
2. **Task 2: Legend, scale bar, font8x8, hillshade, log and range controls (TDD)**
   - RED: `f7ccf33` (test)
   - GREEN: `6133398` (feat)
   - REFACTOR: none
3. **Task 3: `tethys layers` and render integration tests (TDD)**
   - RED: `6241b1d` (test)
   - GREEN: `bd9174c` (feat)
   - REFACTOR: none

## TDD Gate Compliance

- **Task 2 RED (`f7ccf33`):** target `render::tests::hillshade_lights_north_west_facing_slopes`. I ran `RUSTC_BOOTSTRAP=1 <tethys test bin> -Z unstable-options --format junit hillshade_lights_north_west_facing_slopes`; it exited 101. `gsd_run check tdd-red-evidence target/tdd-red/record-01-05-t2.json` returned `RED_EVIDENCE_OK` / `target_test_failed`. Semantic assessment: a valid RED. The target compiled, ran, and failed on its planned assertion (`lit 1 dark 1`), because the stub hillshade returned 1.0 everywhere. There was no build or fixture fault. In the full RED run, 4 of 8 tests failed on planned assertions: hillshade, draw_text ("? glyph drew nothing"), legend dimensions, and the metre label. The other 4 (scaling/clamping, symmetric vik default, flat widening, log refusal) passed already, because Task 1 had implemented `resolve` and `colour_index`.
- **Task 2 GREEN (`6133398`):** 8/8 unit tests pass.
- **Task 3 RED (`6241b1d`):** target `layers_json_lists_stages_in_pipeline_order_with_layer_specs`. I ran it with the libtest JUnit formatter on the integration test binary; it exited 101. The classifier returned `RED_EVIDENCE_OK` / `target_test_failed` (record `target/tdd-red/record-01-05-t3.json`). Semantic assessment: a valid RED. The test ran the real binary and failed on its `tethys layers` success assertion (`unrecognized subcommand 'layers'`). The 3 render-contract tests passed already, on Task 1 and 2 code.
- **Task 3 GREEN (`bd9174c`):** 5/5 integration tests pass.
- Both RED records are under `target/tdd-red/`, which is gitignored.

## Embedded Data (sha256 of downloaded sources)

| Table | Source | Licence | sha256 |
|-------|--------|---------|--------|
| `VIRIDIS` | BIDS/colormap `option_d.py` (commit `bfd574b3acba`, 2015-08-11) | CC0 1.0 | `b07e28b8ce320eee6ba859c77db2d4416f1946d65ca796a976de9bcb917ed87b` |
| `VIK` | callumrollo/cmcrameri `cmcrameri/cmaps/vik.txt` (commit `b41870a0d249`, 2020-05-06) | MIT, Copyright (c) 2020 Fabio Crameri | `60c2abfbffdfd9e7567cfeea1387bfe270eb036efe7262fdd7bf713058bacae2` |
| `FONT8X8_BASIC` | dhepper/font8x8 `font8x8_basic.h` (commit `4876b7049060`, 2019-06-11) | Public domain (A5) | `49d8df366296b203ca3211bc0672cf2a762135bf12710735b6292756b19dffd5` |

The raw downloads stay in `target/vendor-src/` and the converter in `target/vendor-tools/gen_tables.py` (run with `python3 -I`). Neither is committed. THIRD_PARTY.md reproduces the upstream cmcrameri MIT licence verbatim.

## Release Determinism Regression (ENG-05)

`cargo test --release -p tethys-cli --test determinism` gave `test result: ok. 1 passed` in 13.08 s, with crust, uplift and relief all in PIPELINE.

## Gortex Reuse Check (GSD Lean)

- Before Task 1 I ran `search(symbols)` for "colour map png encode render layer legend hillshade bitmap font sidecar json". It found no render, colour-map, PNG, font or hillshade symbols. Only engine mapfile, pipeline and params symbols came back.
- Reused directly: `tethys_engine::hex` (sidecar hashes), `stages::find` and `PIPELINE` (name validation, layers.json), `mapfile::read` (load_layer), `generate` with `through` (cache-backed generation), `build_overrides` and `parse_k` (main.rs). The plan asked for a `load_overrides` extraction "if it is not already shared". `build_overrides(&OverrideArgs)` already served generate and check-determinism, so render reuses it and no new function was added.
- Created fresh, with no existing equivalent: `Cmap`, `RenderOpts`, `Resolved`, `Rgba`, `RenderError`, `find_layer`, `load_layer`, `resolve`, `render_layer`, `hillshade`, `legend`, `compose_with_legend`, `encode_png`, `sidecar`, the private `finite_range`, `colour_index`, `categorical`, `scale_channel`, `fill_rect`, `draw_text`, `format_value`, `value_label` and `wrap`, plus `layers_json` and `run_layers` in main.rs.
- `find_layer` is public beyond the plan's export list. It has two genuine uses: main.rs validates names before generating, and `load_layer` calls it. The viewer will need the same pre-validation.
- Post-change `change(detect)` saw only the uncommitted `.planning/config.json`, because all code was already committed and detect reads the working tree. Graph-side verification of the committed symbols is therefore limited to the reuse searches above. Edits were made with Write and scripted replacements, not Gortex `edit`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `--cmap` flag wired in Task 1 instead of Task 2**
- **Found during:** Task 1
- **Issue:** `Cmap::parse` (a Task 1 artifact) had no caller, and `clippy -D warnings` failed on dead code.
- **Fix:** Added `--cmap` to `render` in Task 1. Task 2 added the remaining flags.
- **Files modified:** tethys-cli/src/main.rs
- **Commit:** f9c4354

**2. [Rule 1 - Bug] Legend strip width 240 px rather than about 200 px**
- **Found during:** Task 2
- **Issue:** At text scale 2 (maps of 1024 rows or more), a 200 px strip fits only 11 characters. That clips names such as `boundary_class` (14).
- **Fix:** `LEGEND_WIDTH = 240`. Long unit descriptions are word-wrapped.
- **Files modified:** tethys-cli/src/render.rs, tethys-cli/tests/render.rs (the test constant matches)
- **Commit:** 6133398, 6241b1d

**3. [Rule 2 - Missing] `find_layer` public helper and `HILLSHADE_SOURCE` constant**
- **Found during:** Task 1 / Task 2
- **Issue:** Unknown names must fail before anything is generated or written (T-01-12, the edge case "writes no PNG or sidecar"). The sidecar's `hillshade_source` also needs a single source of truth.
- **Fix:** Added `render::find_layer` (used by main.rs and `load_layer`) and `render::HILLSHADE_SOURCE = "relief/height"`. The sidecar writes `null` for it when hillshade is off.
- **Commit:** f9c4354, 6133398

**4. [Rule 1 - Bug] Hillshade edge slopes divide by the real neighbour distance**
- **Found during:** Task 2
- **Issue:** The research snippet always divides by 2 x metres_per_cell. With clamped edge neighbours that halves the slope on border cells.
- **Fix:** Each slope is divided by (neighbour index span x metres_per_cell): 2 inside, 1 at edges, and slope 0 for a 1-cell dimension.
- **Commit:** 6133398

**5. [Clippy] `0.707_106_78` replaced by `std::f64::consts::FRAC_1_SQRT_2`** (clippy `approx_constant`). The value is the same light vector.

**Orchestrator-directed:** commits are on `main`. The guard's `git.base-branch --is-protected main` returned true, but the orchestrator acknowledged this and directed commits on `main` (branching_strategy none), as in plans 01-01 to 01-04.

## Known Stubs

None. The Task 2 RED stubs were all replaced in GREEN, and a scan for TODO, FIXME, placeholder, `todo!` and `unimplemented!` in the changed files found nothing.

## Threat Flags

None. No network endpoint, auth path or schema change was added. File writes go only to `--out` (names built from integers and validated PIPELINE names) and to the existing `--cache` layout.

## Notes for Plans 01-06 / 01-07

- Serve the bare `render_layer` output for Leaflet, and `legend(...)` as `/legend.png`. Never compose the legend into the map image (anti-pattern).
- `layers_json()` is a private fn in main.rs, reachable as `crate::layers_json()` from a `serve` module declared in main.rs.
- `hillshade` panics if `height.len() != w * h`. Pass relief/height dimensions straight from its header, as main.rs does after its dimension check.
- `render.rs` is 764 lines, about 250 of them unit tests. That is above the 300-line advisory, but the module has one cohesive responsibility, so I did not split it.

## Self-Check: PASSED

- FOUND: tethys-cli/src/render.rs, tethys-cli/src/render/tables.rs, tethys-cli/tests/render.rs, THIRD_PARTY.md
- FOUND commits: f9c4354, f7ccf33, 6133398, 6241b1d, bd9174c
- `cargo clippy --workspace --all-targets -- -D warnings` clean. `cargo test --workspace`: 10 + 5 CLI tests, 43 + 15 + 7 engine tests, all pass (the determinism test is release-only). The release determinism test passes.
