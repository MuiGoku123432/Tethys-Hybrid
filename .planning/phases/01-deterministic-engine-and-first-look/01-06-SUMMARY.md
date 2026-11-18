---
phase: 01-deterministic-engine-and-first-look
plan: 06
subsystem: viewer
status: complete
tags: [rust, axum, tokio, leaflet, viewer, crs-simple, content-negotiation, csp, dns-rebinding]

requires:
  - phase: 01-05
    provides: "render core (find_layer, load_layer, resolve, hillshade, render_layer, encode_png, sidecar) and main.rs layers_json()"
  - phase: 01-02
    provides: "generate runner with cache, temp-then-rename writes, all params resolved up front"
  - phase: 01-01
    provides: "Overrides::set, parse_k, SCHEMA_VERSION, hex"
provides:
  - "tethys serve [--port 8787] [--cache tethys-cache]: loopback-only axum viewer on a current-thread tokio runtime"
  - "GET / -> HTML page (Leaflet CRS.Simple imageOverlay) or JSON twin for Accept: application/json"
  - "GET /map.png -> bare one-pixel-per-cell PNG via render.rs, or its sidecar JSON"
  - "GET /assets/{leaflet.js|leaflet.css|app.js|app.css} from include_bytes!"
  - "Host allow-list middleware (421) plus CSP, nosniff and Vary on every response"
  - "app.js: stage/layer selects, previous/next stage, setUrl swaps keeping pan/zoom, canonical URL via replaceState"
affects: [01-07 heat-map controls and cell inspector (htmx fragments, legend.png), later phases adding stages (catalogue picks them up)]

actuals:
  tokens: 10500      # chars/4 over added lines of the plan diff, Cargo.lock and the vendored Leaflet files excluded (42002 chars)
  tasks: 2
  commits: 3
plan_head_before: ee55483f584d2d5c66847e27edda01da280438bb
plan_head_after: eb151c63f3b8cce1ecebb44573fdae93870bcf5c

tech-stack:
  added: [axum 0.8.9 (default-features off; tokio, http1, query, json), tokio 1.54.1 (default-features off; rt, macros, net), Leaflet 1.9.4 (vendored)]
  patterns:
    - "Viewer handlers do all engine and render work inside tokio::task::spawn_blocking; generate() runs under one std::sync::Mutex (poison recovered)"
    - "Canonical view URL: seed, k, stage, layer, then p.* pairs sorted by key; values encoded like encodeURIComponent with ',' literal (mirrored in app.js with a note: comment)"
    - "Errors: 400 JSON {error, field} (plain text without Accept: application/json); engine ParamError field passed through; 500 for anything else"
    - "Page state is the JSON twin in <script type=application/json id=state> with < > & written as \\u escapes; no inline script; app.js uses textContent only"

key-files:
  created:
    - tethys-cli/src/serve.rs
    - tethys-cli/assets/leaflet.js
    - tethys-cli/assets/leaflet.css
    - tethys-cli/assets/app.js
    - tethys-cli/assets/app.css
    - tethys-cli/tests/serve.rs
  modified:
    - tethys-cli/Cargo.toml
    - Cargo.lock
    - tethys-cli/src/main.rs
    - THIRD_PARTY.md

key-decisions:
  - "Runtime uses enable_all() rather than enable_io(): axum's accept-error backoff calls tokio::time::sleep, which panics without the time driver"
  - "Missing layer defaults to the requested stage's first output layer (relief -> height), so stage=crust alone is a valid view"
  - "Repeated query keys are a 400 naming the key, so every accepted URL has one canonical form"
  - "Host check requires exactly one Host header equal to 127.0.0.1:{port} or localhost:{port}"
  - "The relief/height hillshade glue is duplicated in serve.rs map_body and main.rs run_render with a note: comment (two uses, GSD Lean); both call render::hillshade"

patterns-established:
  - "Viewer integration tests spawn the real binary with --port 0, read the listening line for the port, and talk raw HTTP/1.1 over TcpStream asserting body length = Content-Length"

requirements-completed: [VWR-02]

coverage:
  - id: D1
    description: "tethys serve binds 127.0.0.1 only, prints the listening line, serves the HTML page with #map, CSP and nosniff"
    requirement: VWR-02
    verification:
      - kind: integration
        ref: "tethys-cli/tests/serve.rs#page_is_html_with_map_div_and_csp"
        status: pass
    human_judgment: false
  - id: D2
    description: "JSON twin for Accept: application/json with string seed, dimensions and every truths-list key; page_url reproduces the view; catalogue lists crust, uplift, relief; overrides_flat sorted"
    requirement: VWR-02
    verification:
      - kind: integration
        ref: "tethys-cli/tests/serve.rs#json_twin_has_string_seed_and_dimensions, #catalogue_lists_stages_and_page_url_reproduces_the_view, #twin_carries_sorted_overrides_flat_and_canonical_urls"
        status: pass
    human_judgment: false
  - id: D3
    description: "/map.png is a bare PNG at the twin's width x height (no legend) with a JSON sidecar sharing the twin's cache_key"
    requirement: VWR-02
    verification:
      - kind: integration
        ref: "tethys-cli/tests/serve.rs#map_png_matches_twin_dimensions_and_has_json_sidecar"
        status: pass
    human_judgment: false
  - id: D4
    description: "Foreign Host and wrong port get 421; 400/404/421 carry CSP and nosniff; page has no inline script"
    requirement: VWR-02
    verification:
      - kind: integration
        ref: "tethys-cli/tests/serve.rs#foreign_host_or_wrong_port_gets_421, #error_responses_carry_security_headers_and_page_has_no_inline_script"
        status: pass
    human_judgment: false
  - id: D5
    description: "Empty query uses defaults (seed 1, k 0,0, relief/height); malformed seed/k, unknown stage/layer/key and out-of-range params give 400 naming the field"
    requirement: VWR-02
    verification:
      - kind: integration
        ref: "tethys-cli/tests/serve.rs#empty_query_falls_back_to_defaults, #bad_query_values_return_400_naming_the_field"
        status: pass
    human_judgment: false
  - id: D6
    description: "Two concurrent /map.png requests for an uncached continent return identical 200 PNGs; one relief file, no .tmp- leftovers"
    requirement: VWR-02
    verification:
      - kind: integration
        ref: "tethys-cli/tests/serve.rs#concurrent_map_requests_return_identical_png_and_one_cache_file"
        status: pass
    human_judgment: false
  - id: D7
    description: "In a real browser the Leaflet map renders under the CSP, and the panel steps through stages and layers keeping pan/zoom with the address bar on the canonical URL"
    requirement: VWR-02
    verification:
      - kind: other
        ref: "headless Chrome screenshot of /?seed=42&stage=uplift&layer=uplift (map and panel rendered, DOM shows the pixelated imageOverlay at 512x512)"
        status: pass
    human_judgment: true
    rationale: "The screenshot proves initial render under the CSP; interactive stepping (select change, previous/next, pan/zoom retention) was not driven by an automated browser and needs a human click-through"

duration: 8min
completed: 2026-11-18
---

# Phase 1 Plan 06: `tethys serve` Viewer Summary

**`tethys serve` is a loopback-only axum viewer in the same binary as `render`. It shows any stage layer as one full-domain PNG in a Leaflet 1.9.4 `CRS.Simple` map with pixelated scaling. The PNG is rendered by the same `render.rs` functions as the CLI. Every view is a canonical GET URL that also answers JSON for `Accept: application/json`. Requests with a foreign Host get 421, and every response carries a strict CSP. Generation is serialised inside `spawn_blocking`.**

## Performance

- **Duration:** 8 min
- **Started:** 2026-11-18T17:25:28Z
- **Completed:** 2026-11-18T17:33:28Z
- **Tasks:** 2 (tracer + 1 TDD)
- **Files modified:** 10 (6 created, 4 modified)

## Accomplishments

- `tethys serve [--port 8787] [--cache tethys-cache]` binds only `127.0.0.1` (there is no flag to change that) on a current-thread tokio runtime. It prints `listening on http://127.0.0.1:{port}/`, and `--port 0` picks an ephemeral port.
- `GET /?seed=&k=&stage=&layer=&p.{section}.{field}=` returns the HTML page. The page holds `#map`, `#panel`, the state JSON in a non-executed script element, and only external scripts. With `Accept: application/json` the same URL returns the twin, with these keys: schema_version, seed (string), k, stage, layer, overrides, overrides_flat, param_hash, cache_key, width, height, metres_per_cell, map_url, page_url, catalogue (`crate::layers_json()`) and sidecar.
- `GET /map.png` returns the bare map at one pixel per cell, with hillshade on as in the CLI default. It goes through `render::load_layer`, `resolve`, `hillshade`, `render_layer` and `encode_png`. With `Accept: application/json` it returns the sidecar instead (`legend: false`).
- `GET /assets/{name}` serves only leaflet.js, leaflet.css, app.js and app.css, from `include_bytes!`. Any other name is a 404 and the filesystem is never consulted.
- A middleware returns 421 unless there is exactly one Host header equal to `127.0.0.1:{port}` or `localhost:{port}`. It adds CSP, `X-Content-Type-Options: nosniff` and `Vary: Accept, HX-Request` to every response.
- The `app.js` panel has seed and k inputs, which reload the page. It also has stage and layer selects and Previous/Next stage buttons. Those swap the overlay with `setUrl`, so pan and zoom are kept, and `replaceState` the canonical URL. Panel text uses `textContent` only.
- `cargo tree` shows no tower-http in tethys-cli and no axum or tokio in tethys-engine.

## Task Commits

1. **Task 1: End-to-end `tethys serve` (tracer):** `dabe43e` (feat). The tracer gate re-ran all three automated verifies (serve tests 4/4, clippy clean, no tower-http) and they passed, so expansion went ahead. `HUMAN_VERIFY_MODE` is end-of-phase and the verify is automated-only, so no checkpoint was needed.
2. **Task 2: Stage/layer stepping, canonical URLs, validation, concurrency (TDD)**
   - RED: `d2f6951` (test)
   - GREEN: `eb151c6` (feat)
   - REFACTOR: none

## TDD Gate Compliance

- **RED (`d2f6951`):** the target was `twin_carries_sorted_overrides_flat_and_canonical_urls`. I ran it with `RUSTC_BOOTSTRAP=1 target/debug/deps/serve-05401dd61072a1d6 -Z unstable-options --format junit <target>`, which exited 101. `gsd_run check tdd-red-evidence target/tdd-red/record-01-06-t2.json` returned `RED_EVIDENCE_OK` / `target_test_failed`.
  - **Semantic assessment:** valid RED. The target compiled, ran against the real server, and failed on its planned assertion: `overrides_flat` was absent, so the twin had `Null`. There was no build, fixture or load fault.
  - **Already passing:** the other 5 new behaviour tests (defaults, field-named 400s, error-response headers, page_url round trip, concurrency). The plan's Task 1 action already specified `parse_view` validation, the generation mutex and the header middleware, and Task 1 implemented them.
- **GREEN (`eb151c6`):** 10/10 serve tests pass.
- The RED record and JUnit report are under `target/tdd-red/` (gitignored).

## Vendored Leaflet (sha256)

| File | Source | sha256 |
|------|--------|--------|
| `tethys-cli/assets/leaflet.js` | <https://unpkg.com/leaflet@1.9.4/dist/leaflet.js> | `db49d009c841f5ca34a888c96511ae936fd9f5533e90d8b2c4d57596f4e5641a` |
| `tethys-cli/assets/leaflet.css` | <https://unpkg.com/leaflet@1.9.4/dist/leaflet.css> | `a7837102824184820dfa198d1ebcd109ff6d0ff9a2672a074b9a1b4d147d04c6` |

Both files match the sha256 integrity values unpkg publishes in its `?meta` listing, and the leaflet.js banner reads "Leaflet 1.9.4". The licence is BSD-2-Clause, reproduced verbatim in THIRD_PARTY.md. The raw downloads stay in `target/vendor-src/leaflet-1.9.4/`.

## Debug-Profile Serve Test Run Time

`cargo test -p tethys-cli --test serve` (debug profile, already built): 10 passed, `finished in 0.24s`, 0.30 s wall. The engine and dependencies build at opt-level 3 under the workspace dev profile. The default view (seed 1) is a 755 x 755 cell continent, served in about 0.11 s cold.

## Gortex Reuse Check (GSD Lean)

- **Search:** before Task 1 I ran `search(symbols)` for "http server route handler html escape query string parse url percent encode content negotiation host header". It found no HTTP, escaping, percent-encoding or negotiation symbols. Only `parse_k`, `Overrides::set`, `render::sidecar`, `encode_png`, `generate` and `stages::find` came back.
- **Reused directly:** `crate::parse_k` (k), `Overrides::set` (p.* keys), `generate` (with `through: None`), `render::find_layer` (stage and layer validation), `render::load_layer`, `resolve`, `hillshade`, `render_layer`, `encode_png` and `sidecar`, `crate::layers_json()` (catalogue), `tethys_engine::stages::find` (first-layer default) and `SCHEMA_VERSION`. The plan mentions `load_overrides`, which does not exist. The CLI's `build_overrides` takes clap `OverrideArgs`, not query pairs, so the viewer applies `Overrides::set` per key, which is the same primitive.
- **Created fresh (no existing equivalent):** `serve::run`, `AppState`, `ViewQuery`, `BadRequest`, `Failure` (with `respond`), `engine_failure`, `render_failure`, `host_ok`, `guard`, `wants_json`, `parse_seed`, `parse_view`, `pct`, `canonical_query`, `html_escape`, `View`, `load_view`, `blocking`, `twin`, `page_html`, the handlers `page`, `map_png` (with `map_body`), `asset` and `not_found`, and the `ServeArgs` subcommand.
- **Deliberate two-place duplications, each marked with a `// note:` comment:**
  - The hillshade glue in `map_body` and `run_render`.
  - The canonical-query and encoding logic in `serve.rs` and `app.js`.
- **Graph-side verification:** edits were made with Write and scripted replacements, not Gortex `edit`, and post-commit `change(detect)` was not run, because detect reads the working tree and all code was committed. Graph-side verification of the new symbols is therefore limited to the reuse search above.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Runtime built with `enable_all()` instead of `enable_io()`**
- **Found during:** Task 1
- **Issue:** axum 0.8.9's `serve` calls `tokio::time::sleep` to back off after an accept error, and hyper-util enables tokio's `time` feature anyway. With only the IO driver, that path would panic ("timers are disabled").
- **Fix:** `new_current_thread().enable_all()`. No new crate features were added.
- **Files modified:** tethys-cli/src/serve.rs
- **Commit:** dabe43e

**2. [Rule 2 - Missing] Repeated query keys and multiple Host headers rejected**
- **Found during:** Task 1
- **Issue:** if the last value won, `?seed=1&seed=2` would be accepted with no single canonical form. Multiple Host headers would make the allow-list ambiguous (T-01-15).
- **Fix:** a repeated key is a 400 naming the key. `host_ok` requires exactly one Host value.
- **Commit:** dabe43e

**3. [Rule 2 - Missing] Layer default follows the requested stage**
- **Found during:** Task 1
- **Issue:** a fixed `height` default would make `?stage=crust` a 400, because crust has no height layer.
- **Fix:** a missing `layer` means the stage's first output layer. For relief that is `height`, so the plan's default view is unchanged.
- **Commit:** dabe43e

**4. [Plan text] State JSON escaping**
- **Issue:** the plan's "every `<` written as `<`" lost its escape when rendered.
- **Fix:** I implemented it as `<`. `>` and `&` are also escaped, as `>` and `&`, and the result is still valid JSON.

**5. [Rule 2 - Missing] Address bar canonicalised on load**
- **Issue:** a page opened from a hand-typed URL (for example `k=1, 2`) would show the non-canonical form.
- **Fix:** app.js `replaceState`s `state.page_url` at start-up, so the address bar always holds the canonical, reproducible URL.
- **Commit:** eb151c6

**Total deviations:** 5 (1 bug, 3 missing-critical, 1 plan-text clarification). **Impact:** small and local to serve.rs and app.js. No API beyond the plan's surface.

**Orchestrator-directed:** commits are on `main`, with branching_strategy none. The protected-branch warning was acknowledged by the orchestrator.

## Known Stubs

None. A scan of serve.rs, app.js, app.css and tests/serve.rs for TODO, FIXME, placeholder, `todo!` and `unimplemented!` found nothing.

## Threat Flags

None beyond the plan's threat model. The new network endpoint is the planned loopback viewer (T-01-15 to T-01-20 mitigated as registered). It uses GET only, sets no cookies, and writes only into the `--cache` layout through the engine.

## Notes for Plan 01-07

- `Vary: Accept, HX-Request` is already sent. The htmx fragment branch (an `HX-Request: true` check) and `/legend.png` (`render::legend`) are not built yet.
- `ViewQuery` currently accepts only seed, k, stage, layer and p.*. Plan 01-07's cmap, min, max, log and hillshade keys need adding to `parse_view` and `canonical_query`. Until then they are 400s ("unknown query parameter").
- Once htmx is vendored, add its entry to the `asset` match and to THIRD_PARTY.md.
- serve.rs is 513 lines, about 25 of them unit tests, which is above the 300-line advisory. It has one responsibility (the HTTP front door) and I did not split it. Plan 01-07 may move the handlers into a `serve/` directory if it grows much further.

## Self-Check: PASSED

- FOUND: tethys-cli/src/serve.rs, tethys-cli/assets/leaflet.js, tethys-cli/assets/leaflet.css, tethys-cli/assets/app.js, tethys-cli/assets/app.css, tethys-cli/tests/serve.rs
- FOUND commits: dabe43e, d2f6951, eb151c6. `gsd_run check evaluation-scope --plan 01-06 --commits-only` resolved all three.
- `cargo clippy --workspace --all-targets -- -D warnings` is clean.
- `cargo test --workspace` passes: CLI 12 unit, 5 render, 10 serve; engine 43 + 15 + 7. The determinism test is ignored in debug, as before.
- All acceptance greps pass: 127.0.0.1 bind, spawn_blocking, include_bytes!, CRS.Simple, pixelated, setUrl, replaceState, no `.innerHTML =`, no experimental_small_sizes in tests, the THIRD_PARTY.md Leaflet record, and no axum or tokio in tethys-engine.
