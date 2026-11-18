---
phase: 01-deterministic-engine-and-first-look
plan: 07
subsystem: viewer
status: complete
tags: [rust, axum, htmx, leaflet, viewer, cell-inspector, heat-map, legend, canonical-url, overrides]

requires:
  - phase: 01-06
    provides: "tethys serve (parse_view, canonical_query, wants_json, html_escape, load_view, blocking, twin, map_body, asset list, guard middleware) and app.js stepping"
  - phase: 01-05
    provides: "render core: resolve, legend, hillshade, render_layer, encode_png, sidecar, Cmap::parse/as_str"
  - phase: 01-02
    provides: "generate runner, Run.stages[i].path/cache_key, mapfile::read"
provides:
  - "GET /cell?{view}&x&z: one cell's value in every layer of every PIPELINE stage, as JSON, an htmx table fragment (HX-Request) or a standalone page"
  - "GET /legend.png?{view}: render::legend strip at map height, or its sidecar JSON"
  - "View query keys cmap, min, max, log, hs mapped to RenderOpts; field-named 400s"
  - "Canonical URL order seed, k, stage, layer, cmap, min, max, log, hs, p.* sorted; twin gains render{colour_map, range, log, hillshade} and legend_url"
  - "Vendored htmx 2.0.11 at /assets/htmx.min.js with htmx-config allowEval/allowScriptTags/includeIndicatorStyles false"
  - "app.js: click-to-inspect via htmx.ajax, colour map/range/log/hillshade controls, legend, server error text on refused renders, override editor"
affects: [phase 1 verification and UAT (criteria 4 and 5), later phases adding stages (inspector and catalogue pick them up), Phase 2 block-zoom viewer work]

actuals:
  tokens: 9555       # chars/4 over added lines of the plan diff, vendored htmx.min.js excluded (38220 chars)
  tasks: 2
  commits: 3
plan_head_before: 1cc2573312d1c3d6d7f2c2bfe5a82e2e2fc3ea5c
plan_head_after: 6280d92e1ea6e61d535d5f06dbba28cf9bcadf3c

tech-stack:
  added: [htmx 2.0.11 (vendored, 0BSD)]
  patterns:
    - "Inspector HTML is rendered from the /cell JSON value, so fragment and JSON list identical values in identical order"
    - "f32 cell values go to JSON as the shortest decimal that reads back to the same f32 (f32 Display parsed as f64)"
    - "map.png and legend.png share one image_route(body fn) wrapper: parse_view, spawn_blocking, Accept-aware errors"
    - "Render options default to the CLI defaults (layer cmap/range, log off, hillshade on) and appear in the canonical URL only when they differ"

key-files:
  created:
    - tethys-cli/assets/htmx.min.js
  modified:
    - tethys-cli/src/serve.rs
    - tethys-cli/assets/app.js
    - tethys-cli/assets/app.css
    - tethys-cli/tests/serve.rs
    - THIRD_PARTY.md

key-decisions:
  - "Inspector table is built from the /cell JSON value (one data path), so HTML and JSON cannot disagree on values or order"
  - "/cell takes x and z off the query before parse_view, so the inspector accepts the full canonical view query (render keys and overrides included)"
  - "BadRange maps to a 400 naming min; a half range names the missing key (min without max -> max)"
  - "Changing stage or layer in the page resets colour map, range and log to the new layer's defaults; hillshade stays as chosen"
  - "The legend is as tall as the map, so it is shown at native size at the foot of the panel below the inspector rather than squeezed by max-height (labels were unreadable at 60vh for a 1630-cell map)"
  - "Panel widened to 300px and the inspector uses 11px text so the four-column table fits without horizontal scroll"

patterns-established:
  - "Headless Chrome over CDP (node WebSocket client) to drive a real click/control check of the viewer under the strict CSP"

requirements-completed: [VWR-02, VWR-03, VWR-04]

coverage:
  - id: D1
    description: "/cell returns every stage's layers in PIPELINE and declared order: htmx fragment (no <html>, crust < uplift < relief, unit m), JSON matching catalogue order with code_version and cache_key, standalone page otherwise"
    requirement: VWR-04
    verification:
      - kind: integration
        ref: "tethys-cli/tests/serve.rs#cell_fragment_lists_every_stage_in_pipeline_order_with_units, #cell_json_lists_stages_and_layers_in_catalogue_order, #cell_without_htmx_or_json_is_a_standalone_page"
        status: pass
    human_judgment: false
  - id: D2
    description: "/cell bounds and validation: x=W-1/z=H-1 is 200, x=W or z=H is 400 naming the axis; missing, malformed, negative, fractional, empty or repeated x/z is 400 naming the field"
    requirement: VWR-04
    verification:
      - kind: integration
        ref: "tethys-cli/tests/serve.rs#cell_accepts_last_column_and_rejects_one_past_naming_the_axis, #cell_missing_or_malformed_coordinates_return_400_naming_the_field"
        status: pass
    human_judgment: false
  - id: D3
    description: "htmx 2.0.11 served as text/javascript from the binary, loaded before app.js, with the htmx-config meta tag; #inspector container on the page"
    requirement: VWR-04
    verification:
      - kind: integration
        ref: "tethys-cli/tests/serve.rs#htmx_is_served_as_javascript_and_configured_without_eval"
        status: pass
    human_judgment: false
  - id: D4
    description: "Render-option keys reach render::resolve: min/max range, cmap, hs=0 (different PNG, hillshade false); log on relief/height refused naming log; half ranges, non-finite or inverted ranges, unknown cmap and bad log/hs give field-named 400s"
    requirement: VWR-03
    verification:
      - kind: integration
        ref: "tethys-cli/tests/serve.rs#range_colour_map_and_hillshade_reach_the_sidecar, #log_scale_on_signed_height_is_refused_naming_log, #bad_render_options_return_400_naming_the_field"
        status: pass
    human_judgment: false
  - id: D5
    description: "/legend.png is a PNG as tall as the map with a sidecar twin (layer, units m, cache_key)"
    requirement: VWR-03
    verification:
      - kind: integration
        ref: "tethys-cli/tests/serve.rs#legend_png_is_as_tall_as_the_map_and_has_a_sidecar"
        status: pass
    human_judgment: false
  - id: D6
    description: "Keys in any order give the same twin; page_url, map_url and legend_url use the canonical order; render keys appear only when non-default; twin carries render{}"
    requirement: VWR-02
    verification:
      - kind: integration
        ref: "tethys-cli/tests/serve.rs#view_keys_in_any_order_give_the_same_twin_with_canonical_urls"
        status: pass
    human_judgment: false
  - id: D7
    description: "p.relief.noise_amplitude_m=0 changes param_hash and the relief cache_key while crust and uplift keys stay the same"
    requirement: VWR-02
    verification:
      - kind: integration
        ref: "tethys-cli/tests/serve.rs#noise_override_changes_relief_key_but_not_crust_or_uplift"
        status: pass
    human_judgment: false
  - id: D8
    description: "Phase gate: clippy clean, debug workspace tests, release determinism test, release check-determinism differences: 0"
    requirement: VWR-02
    verification:
      - kind: command
        ref: "cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace; cargo test --release -p tethys-cli --test determinism; cargo run --release -q -p tethys-cli -- check-determinism --seed 20261118 --out target/phase1-gate"
        status: pass
    human_judgment: false
  - id: D9
    description: "Criteria 4 and 5 in the browser: stepping, pan/zoom, colour map/range/log/hillshade with a legible legend, cell click at every stage, overrides moving the ranges, curl of the address bar URL returns the twin"
    requirement: VWR-03
    verification:
      - kind: other
        ref: "headless Chrome over CDP: map click filled #inspector with all 8 layers under the CSP; log on relief/height showed the server's 'log scale not allowed' text; range/hs/override add and remove updated the URL"
        status: pass
    human_judgment: true
    rationale: "Pan/zoom feel, legend legibility and whether the ranges visibly follow the uplift belts (criterion 5) are visual judgments; the six-step human check is queued for the end-of-phase UAT (01-UAT.md)"

duration: 15min
completed: 2026-11-18
---

# Phase 1 Plan 07: Cell Inspector, Heat-Map Controls and Overrides Summary

**Clicking a map cell now shows that cell's value in every layer of every stage. The values come from the stage map files on disk, are listed with units, and arrive as an htmx fragment or, for `Accept: application/json`, as JSON. Colour map, range, log scale and hillshade are URL keys. They go through the same `render.rs` path as `tethys render`, and the legend is served as its own map-height image. Parameter overrides can be added or removed in the page. Every view keeps one canonical, reproducible URL. The phase gate passes, ending with `differences: 0`.**

## Performance

- **Duration:** 15 min
- **Started:** 2026-11-18T17:36:32Z
- **Completed:** 2026-11-18T17:51:30Z
- **Tasks:** 2 (a tracer, then one TDD task)
- **Files modified:** 6 (1 created, 5 modified)

## Accomplishments

- **Cell endpoint.** `GET /cell?{view}&x&z` generates the full pipeline through the existing `generate_run` helper, which takes the generation mutex and runs inside `spawn_blocking`. It reads each PIPELINE stage file with `mapfile::read` and takes index `z*W+x` of each layer, in declared order.
  - The JSON has these keys: `schema_version`, `seed` (a string), `k`, `x`, `z`, `block_x` and `block_z` (the cell centre: origin + 8*x + 4), and `stages[{stage, code_version, cache_key, layers[{name, units, value}]}]`.
  - `HX-Request: true` gets a `<table class="cell">` fragment. Any other request gets a minimal standalone page.
- **Strict coordinates.** `x` and `z` must be u32. A value that is missing, malformed, repeated or out of range gets a 400 naming the field, and the bounds are checked before anything is indexed.
- **htmx.** htmx 2.0.11 is vendored and embedded with `include_bytes!`. The page sets `htmx-config` to `{"allowEval":false,"allowScriptTags":false,"includeIndicatorStyles":false}` and loads htmx before app.js. In app.js, a map click becomes `x = floor(lng)`, `z = floor(-lat)`; clicks outside the domain are ignored, and the rest call `htmx.ajax` into `#inspector`.
- **Render options.**
  - `cmap`, `min`/`max`, `log` and `hs` map to `RenderOpts` and go through `render::resolve`. `LogNotAllowed` becomes a 400 naming `log`, and `BadRange` a 400 naming `min`.
  - With `hs=0` the hillshade is not computed at all.
  - `GET /legend.png` calls `render::legend` at map height and then `encode_png`. With `Accept: application/json` it returns the sidecar instead.
- **Canonical URLs.** The key order is seed, k, stage, layer, cmap, min, max, log, hs, then the `p.*` keys sorted. Render keys appear only when they differ from the defaults. The twin gains `render{colour_map, range, log, hillshade}` (the resolved values) and `legend_url`.
- **app.js controls:**
  - Colour map select (auto, viridis, vik, categorical), min/max inputs with Apply and Reset, and Log and Hillshade checkboxes. Each change calls `overlay.setUrl`, swaps the legend `src` and calls `history.replaceState`.
  - When the overlay fails to load, app.js fetches the same URL as JSON and shows the server's reason with `textContent`.
  - An override editor lists `overrides_flat` with Remove buttons and accepts `section.field=value` through Add. Both use `location.assign`.

## Task Commits

1. **Task 1: Cell inspector as htmx fragment and JSON (tracer):** `96e94ce` (feat). Tracer gate: `HUMAN_VERIFY_MODE` is end-of-phase and the verify is automated-only, so I re-ran it instead of stopping. The serve tests passed 16/16 and clippy was clean, so expansion went ahead.
2. **Task 2: Heat-map controls, legend endpoint, overrides, phase gate (TDD)**
   - RED: `370ff99` (test)
   - GREEN: `6280d92` (feat)
   - REFACTOR: none

## TDD Gate Compliance

- **RED (`370ff99`):** the target was `range_colour_map_and_hillshade_reach_the_sidecar`. I ran it with `RUSTC_BOOTSTRAP=1 target/debug/deps/serve-05401dd61072a1d6 -Z unstable-options --format junit <target>`, which exited 101. `gsd-tools check tdd-red-evidence target/tdd-red/record-01-07-t2.json` returned `RED_EVIDENCE_OK` / `target_test_failed`.
  - **Semantic assessment:** valid RED. The target compiled, ran against the real server, and failed on its first planned assertion: the server returned 400 instead of 200 because `min` was still an unknown query parameter. There was no build, fixture or load fault.
  - Four other new tests also failed for the planned reasons: log refusal, bad render options, legend and canonical order.
  - **Already passing:** `noise_override_changes_relief_key_but_not_crust_or_uplift`. Override plumbing (01-06) and `/cell` cache keys (Task 1) already gave that behaviour, so the test pins it as a regression check.
- **GREEN (`6280d92`):** 22/22 serve tests pass.
- The RED record and JUnit report are in `target/tdd-red/` (gitignored).

## Vendored htmx (sha256)

| File | Source | sha256 |
|------|--------|--------|
| `tethys-cli/assets/htmx.min.js` | <https://unpkg.com/htmx.org@2.0.11/dist/htmx.min.js> | `d6fdc75f204e6bdefa99b69bf1e6d4ac69b8a364f77929f45c13476b4000f717` |

The file is 52,182 bytes and contains `version:"2.0.11"`. Its hash matches the integrity unpkg publishes in `?meta` (`sha256-1v3HXyBOa976mbab8ebUrGm4o2T3eSn0XBNHa0AA9xc=`, which decodes to the same hex). The licence is 0BSD, reproduced verbatim in THIRD_PARTY.md. The raw download stays in `target/vendor-src/htmx-2.0.11/`.

## Phase Gate Results

| Command | Result |
|---------|--------|
| `cargo clippy --workspace --all-targets -- -D warnings` | clean (`Finished`, no warning or error lines) |
| `cargo test --workspace` (debug) | all targets ok: cli unit 12, render 5, serve 22, engine unit 43, continent 15, uplift_relief 7; determinism ignored in debug |
| `cargo test --release -p tethys-cli --test determinism` | `test result: ok. 1 passed` (13.09 s) |
| `cargo run --release -q -p tethys-cli -- check-determinism --seed 20261118 --out target/phase1-gate` | last line `differences: 0` (36 files per tree) |
| `cargo fmt --all -- --check` | clean |

## Browser Check (automated, headless Chrome over CDP)

This ran against `tethys serve --port 8797` (debug build). The server and Chrome were stopped afterwards.

- A click at the map centre filled `#inspector` with all 8 layers in PIPELINE order. The table read "cell (815, 815), block (11237, 11903)", with crust base_height 250 m and relief height 262.33 m. This confirms htmx works under the strict CSP with no CSP console errors.
- Turning on log for relief/height showed `log: log scale not allowed: log scale needs a range minimum above 0, got [-3571.9626, 3571.9626]` in the panel.
- Log on crust/boundary_dist rendered with no error.
- Range -500..3000 with hillshade off updated the address bar to `?seed=42&k=0,0&stage=relief&layer=height&min=-500&max=3000&hs=0`.
- Adding `relief.noise_amplitude_m=0` navigated to `...&p.relief.noise_amplitude_m=0`, and Remove navigated back.
- Panel `scrollWidth` equals `clientWidth`, so there is no horizontal overflow.

## Human Check (criteria 4 and 5): deferred to end-of-phase UAT

`workflow.human_verify_mode` is `end-of-phase`, so the six-step human check in Task 2 `<verify><human-check>` goes to the end-of-phase UAT (`01-UAT.md`) instead of a mid-run checkpoint, and the developer records each step's outcome there. To run it, start `~/.cargo/bin/cargo run --release -p tethys-cli -- serve --port 8787` and open <http://127.0.0.1:8787/?seed=42&k=0,0&stage=relief&layer=height>.

## Gortex Reuse Check (GSD Lean)

- **Search:** before Task 1 I ran `search(symbols)` for "cell value at index read all stage map files inspector legend query render options". It found `render::legend`, `compose_with_legend`, `render::load_layer`, `serve::load_view`, `serve::map_body`, `mapfile::read` and `pipeline::cache_key`. None of them reads one cell across all stages.
- **Extended rather than duplicated:**
  - `parse_view`: it gained the render keys and `ViewQuery.render: RenderOpts`, reusing the render core's type instead of four parallel fields.
  - `canonical_query`, `render_failure` (the `LogNotAllowed` and `BadRange` arms), `twin`, `map_body` (optional hillshade), `page_html` and the asset match list.
  - `load_view` was split into `generate_run` plus the layer load, so `/cell` shares the mutex-guarded generation.
  - `map_png` became a thin wrapper over the new `image_route`, which `legend_png` shares.
- **Reused directly:** `wants_json`, `html_escape`, `blocking`, `Failure`/`engine_failure`, `render::legend`, `render::encode_png`, `render::sidecar`, `Cmap::parse`/`as_str`, `mapfile::read`, `stages::PIPELINE`, `BLOCKS_PER_CELL` and `hex`.
- **Created fresh (no existing equivalent):** `HTMX_CONFIG`, `Pairs`, `parse_finite`, `parse_flag`, `generate_run`, `is_htmx`, `parse_coord`, `split_cell`, `f32_json`, `cell_json`, `cell_table`, `cell_page`, `cell`, `legend_body`, `image_route` and `legend_png`.
- **Deliberate two-place duplications:**
  - The canonical query order, now including render keys, lives in both `serve.rs` and `app.js`. The existing `// note:` comment was updated.
  - The hillshade glue in `map_body` and `run_render` was kept, with its note.
- **How edits were made:** all source edits went through Gortex `edit` (batch/write). `change(impact)` on `load_view`, `parse_view`, `asset` and `page_html` showed the impact confined to `serve.rs`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Legend unreadable when scaled to max-height**
- **Found during:** Task 2 (headless browser check)
- **Issue:** the plan says to scale the legend to the panel with max-height. The legend is as tall as the map: 240 x 1630 for seed 42's 1630-cell continent. At 60vh it shrank to about 70 px wide and its 8x8-font labels could not be read. Legibility is one of criterion 4's human checks.
- **Fix:** the legend sits in its own block at the foot of the panel, below the inspector, at native size (`max-width: 100%`, no max-height). The panel is 300 px wide so the 240 px legend is never scaled down.
- **Files modified:** tethys-cli/assets/app.js, tethys-cli/assets/app.css
- **Commit:** 6280d92

**2. [Rule 1 - Bug] Inspector table overflowed the panel horizontally**
- **Found during:** Task 2 (headless browser check)
- **Issue:** the long code-layer unit strings forced horizontal scrolling. Wrapping every cell made the stage and layer names break mid-word.
- **Fix:** only the units column wraps anywhere (with a 5em minimum), and the table uses 11 px text. Panel `scrollWidth` now equals `clientWidth`.
- **Files modified:** tethys-cli/assets/app.css
- **Commit:** 6280d92

**3. [Rule 3 - Blocking] `#panel` became a container for `#controls` and `#inspector`**
- **Found during:** Task 1
- **Issue:** app.js builds the panel by appending children to `#panel`. A server-rendered `#inspector` inside it would have ended up above the controls.
- **Fix:** the page renders `<div id="panel"><div id="controls"></div><div id="inspector"></div></div>`, and app.js builds its controls inside `#controls`.
- **Files modified:** tethys-cli/src/serve.rs, tethys-cli/assets/app.js
- **Commit:** 96e94ce

**Total deviations:** 3 auto-fixed (2 Rule 1, 1 Rule 3). **Impact:** layout only. The URL, JSON and HTTP contracts are exactly as planned.

## Issues Encountered

- The first `curl` to unpkg timed out once (TLS recv timeout). A retry a moment later succeeded, and the precondition (unpkg reachable) held.

## Known Stubs

None. The only "placeholder" in the changed files is the override input's HTML placeholder hint `relief.noise_amplitude_m=0`.

## Threat Flags

None. The new surface is `/cell` and `/legend.png`, both covered by T-01-21 to T-01-24 and T-01-SC, and both sit behind the existing Host-check and CSP middleware.
- **T-01-21:** every interpolated string in the inspector goes through `html_escape`.
- **T-01-22:** the htmx config is set as planned.
- **T-01-23:** coordinates are bounds-checked before indexing.
- **T-01-SC:** the htmx sha256 is recorded.

## Next Phase Readiness

All 7 Phase 1 plans have summaries. The phase is ready for verification and the end-of-phase UAT (criteria 4 and 5).

## Self-Check: PASSED

- FOUND: tethys-cli/assets/htmx.min.js, tethys-cli/src/serve.rs, tethys-cli/assets/app.js, tethys-cli/assets/app.css, tethys-cli/tests/serve.rs, THIRD_PARTY.md
- FOUND commits: 96e94ce, 370ff99, 6280d92 (evaluation-scope for 01-07 resolves all three on this branch)
- Acceptance greps: `htmx.ajax` in app.js, `allowEval` in serve.rs, `legend.png` in serve.rs, `replaceState` in app.js, `htmx 2.0.11` / `0BSD` / the sha256 in THIRD_PARTY.md
