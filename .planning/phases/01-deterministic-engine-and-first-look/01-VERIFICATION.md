---
phase: 01-deterministic-engine-and-first-look
verified: 2026-11-18T20:30:00Z
status: human_needed
score: 4/5 must-haves verified
covered_files: [".planning/phases/01-deterministic-engine-and-first-look/01-01-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-01-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-02-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-02-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-03-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-03-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-04-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-04-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-05-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-05-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-06-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-06-SUMMARY.md", ".planning/phases/01-deterministic-engine-and-first-look/01-07-PLAN.md", ".planning/phases/01-deterministic-engine-and-first-look/01-07-SUMMARY.md", "Cargo.toml", "THIRD_PARTY.md", "rust-toolchain.toml", "tethys-cli/Cargo.toml", "tethys-cli/assets/app.css", "tethys-cli/assets/app.js", "tethys-cli/assets/htmx.min.js", "tethys-cli/assets/leaflet.css", "tethys-cli/assets/leaflet.js", "tethys-cli/src/main.rs", "tethys-cli/src/render.rs", "tethys-cli/src/render/tables.rs", "tethys-cli/src/serve.rs", "tethys-cli/tests/determinism.rs", "tethys-cli/tests/render.rs", "tethys-cli/tests/serve.rs", "tethys-engine/Cargo.toml", "tethys-engine/clippy.toml", "tethys-engine/src/continent.rs", "tethys-engine/src/determinism.rs", "tethys-engine/src/hash.rs", "tethys-engine/src/lib.rs", "tethys-engine/src/mapfile.rs", "tethys-engine/src/params.rs", "tethys-engine/src/pipeline.rs", "tethys-engine/src/stages.rs", "tethys-engine/src/stages/crust.rs", "tethys-engine/src/stages/relief.rs", "tethys-engine/src/stages/uplift.rs", "tethys-engine/tests/continent.rs", "tethys-engine/tests/uplift_relief.rs"]
covered_digest: "v4:sha256:03c96c342fdbd1ad549d8cb7423eaef4d6627a2f3de434210a8fd69e2a8a5808"
behavior_unverified: 1
overrides_applied: 0
re_verification:
  previous_status: human_needed
  previous_score: 4/5
  gaps_closed: []
  gaps_remaining: []
  regressions: []
  reason: "Report was stale after code-review fixes 0ed5cd1 (WR-01, serve.rs guard returns 403 for cross-site requests) and 5aca4ee (WR-02, app.js shows why the map failed to load)."
behavior_unverified_items:
  - truth: "ROADMAP criterion 4 (client side): in the viewer the user can step through stages keeping pan and zoom, set heat-map controls, and click a cell to fill the inspector"
    test: "Run `tethys serve --port 8787`, open /?seed=42&k=0,0&stage=relief&layer=height by typing the URL, step stages with Previous/Next, pan and zoom, change colour map, range, log and hillshade, then click a mountain-belt cell"
    expected: "The map keeps its pan and zoom across stage and layer changes, the legend updates, the address bar always holds a URL that reproduces the view, and the click fills #inspector with values for all 8 layers of crust, uplift and relief. No request from the page itself is refused with 403 by the new WR-01 guard."
    why_human: "app.js is wired (overlay.setUrl, history.replaceState, htmx.ajax GET /cell), and the server side is covered by 23 passing serve tests. No test the verifier can run executes the JavaScript in a browser, and only a real browser sets Sec-Fetch-Site/Origin on the page's own image, fetch and htmx requests."
human_verification:
  - test: "01-07 Task 2 deferred human check, steps 1-6. Run `~/.cargo/bin/cargo run --release -p tethys-cli -- serve --port 8787` and type http://127.0.0.1:8787/?seed=42&k=0,0&stage=relief&layer=height into the address bar. (2) Pan and zoom, step through crust, uplift and relief with Previous/Next, and switch layers. (3) Change the colour map, set a min/max range, turn on log for crust/boundary_dist, and toggle hillshade. Also turn on log for relief/height to provoke a refused render. (4) Click a cell on a mountain belt. (5) Add the override relief.noise_amplitude_m=0, then uplift.belt_half_width_m=3000 (or crust.blocks_per_side=5). (6) Run `curl -s -H 'Accept: application/json' \"{address bar URL}\"`."
    expected: "(1) The page loads with the relief height map. (2) Pan, zoom and stepping work across every stage and layer, with no 403 in the browser network panel. (3) The legend updates after each change and height legends read 'm'. The refused log render shows the server's reason in the status line (WR-02), not just 'Map image failed to load.' (4) The inspector lists every stage, with uplift above 0 and boundary_type 1. (5) With zero noise the ranges stay; the belt-width or plate-count change moves them. (6) curl returns the JSON twin."
    why_human: "Pan and zoom, legend legibility, the WR-02 status-line text, and whether the ranges visibly follow the uplift belts are visual or browser-only behaviours behind ROADMAP criteria 4 and 5."
  - test: "Judge the look of the ranges and coast: render relief/height for seed 42 at k 0,0 (default size) and for seed 1 at 4096 blocks with relief.noise_amplitude_m=0"
    expected: "The developer accepts how the belts look for a first look. The verifier re-rendered seed 42 on this commit and again saw belts with square or chevron-cut ends, and a coast cut straight along the right-hand edge where the edge-margin cap applies. Possible cause: the uplift kernel uses the nearest/second-nearest seed pair, so uplift jumps where the second-nearest seed changes. This does not break any criterion, but Phase 3 erosion will read this uplift layer."
    why_human: "Plausibility of the landform is aesthetic (01-02 D7 and 01-05 D7 are already marked human_judgment). No must-have sets a continuity requirement."
  - test: "Resolve the judgment-tier prohibitions: (a) no code copied from ~/repos/mine/rustApps/worldgen-reference (01-01, 01-02, 01-04); (b) acceptance seeds 1, 2, 3 were not swapped to make tests pass (01-04); (c) every embedded third-party file has an allowed licence and a THIRD_PARTY.md record (01-05, 01-06, 01-07); (d) the viewer has no second render or simulation path (01-05, 01-06, 01-07)."
    expected: "The developer confirms each one. Non-authoritative verifier judgment, carried forward and rechecked against the fix commits: (a) the only overlap is splitmix64, whose constants are fixed by Vigna's public-domain algorithm and whose source is cited in hash.rs. (b) git history shows `for seed in [1, 2, 3]` from the first commit with no change. (c) the fix commits added no vendored files. (d) the WR-01 change only adds a header check in `guard`; serve.rs still calls only crate::render and tethys_engine, and /cell still reads stage files with mapfile::read."
    why_human: "Judgment-tier prohibitions need explicit human resolution (ADR-550 D4). The verifier's verdicts above are advisory."
---

# Phase 1: Deterministic Engine and First Look Verification Report

**Phase Goal:** A developer can generate a bounded, deterministic continent for any `(seed, k)` and look at it stage by stage, from the CLI and in a local browser viewer.
**Verified:** 2026-11-18T20:30:00Z
**Status:** human_needed
**Re-verification:** Yes. The earlier report (same day, human_needed, 4/5) went stale when two code-review fix commits landed: 0ed5cd1 (WR-01) and 5aca4ee (WR-02). This run re-checks those commits for regressions and re-runs the phase gate. Earlier findings that still hold are carried forward.

## What changed since the last report

| Commit | Files | Effect on the phase goal |
|--------|-------|--------------------------|
| 0ed5cd1 WR-01 | `tethys-cli/src/serve.rs`, `tethys-cli/tests/serve.rs` | New `same_origin(headers, port)` check in `guard`. It returns 403 when `Sec-Fetch-Site` is present and is not `same-origin` or `none`, or when `Origin` is present and is not `http://127.0.0.1:{port}` or `http://localhost:{port}`. `port` is the bound port (`listener.local_addr()`), so `--port 0` still works. The Host check (421) still runs first, and the CSP and nosniff headers are still added to every response, including the 403. Requests without these headers (curl, agents, the test client) pass, so the JSON twin from curl is unaffected. The page's own image, fetch and htmx requests are same-origin, so the viewer should be unaffected. Only a real browser can confirm this, so it is part of the human check. |
| 5aca4ee WR-02 | `tethys-cli/assets/app.js` | The overlay `error` handler now shows `HTTP {status}` for a non-JSON error body and `Map image failed to load: {err}` when the fetch fails. Before, it had an empty catch. `node --check` passes. This only changes the client error display. |

The engine is unchanged. `git diff 20cf497 -- tethys-cli tethys-engine Cargo.toml` is empty, so the working tree equals HEAD. A fresh `generate --seed 42 --k 0,0` gave the same keys as the earlier report: continent `28245031164272ed`, relief `1f417e11f32e9a3d`.

## Goal Achievement

### Observable Truths (ROADMAP Success Criteria)

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | `tethys` with a seed and k writes versioned per-continent map files for a closed 4k-16k continent surrounded by ocean, one file per stage, each with a schema version | ✓ VERIFIED | The verifier ran release `tethys generate --seed 42 --k 0,0 --out {tmp}`. It wrote `continent-28245031164272ed.json` and `crust-`, `uplift-` and `relief-{key16}.tmap`, each starting with the `TETHYSMF` magic. A second run reported all 3 stages `cached` with the same keys. The ocean-ring and placement tests pass in `tests/continent.rs` (15 passed). |
| 2 | 3x3 jittered grid in shuffled orders plus a rerun gives byte-identical files; the hash comparison reports no differences | ✓ VERIFIED | `cargo test --release -p tethys-cli --test determinism`: `grid_is_byte_identical_across_orders_and_processes` passed in 13.12 s. Release `tethys check-determinism --seed 7` printed 3 distinct visit orders, `files per tree: 36`, `differences: 0`, exit 0. |
| 3 | `tethys render ... --out dir/` writes a PNG with legend and scale plus a JSON sidecar, and `layers.json` lists name, units, meaning and valid range for every layer | ✓ VERIFIED | Release render of relief/height to a temp dir wrote `s42_k0_0_relief_height.png` and `.json`. The verifier viewed the PNG: vik colour bar, ±3572 m labels, units "m" and a "20 km" scale bar. The sidecar has cache_key, colour_map, engine_version, k, layer, param_hash, range, schema_version, seed "42" and stage. `tethys layers` wrote layers.json with name, units, meaning, valid_range, dtype and signed per layer. An unknown layer exits 1, lists the valid names and creates no output dir. |
| 4 | In the viewer: step stages, pan and zoom, heat map with legend, range, log and hillshade, click a cell for its values at every stage; the same address with `Accept: application/json` returns the twin | ⚠️ PRESENT_BEHAVIOR_UNVERIFIED | Server side: 23 serve tests pass. They cover the JSON twin, map.png, legend.png, /cell (fragment, JSON, standalone), render-option keys, log refusal, canonical order, Host 421, the new cross-site 403, security headers, concurrency and overrides. app.js is wired: `overlay.setUrl`, `history.replaceState`, and `htmx.ajax('GET','/cell?...')` into `#inspector`. No browser run, so this goes to the human check. The new guard adds one more browser-only item: confirm the page's own requests are not refused. |
| 5 | Heights in metres in layers and legends; ranges follow uplift belts, stay with zero noise, and move when uplift parameters change | ✓ VERIFIED (visual part goes to the human check) | `tests/uplift_relief.rs` passes (7 tests), including `zero_noise_height_is_base_plus_uplift_bit_for_bit`, `belts_rise_on_convergent_boundaries`, `ranges_move_with_plate_and_uplift_parameters` and `noise_perturbs_detail_but_never_places_ranges`. Height layers declare units "m" (layers.json `base_height` units "m"; sidecar `relief/height` units "m"). The rendered legend reads "m". |

**Score:** 4/5 truths verified (1 present, behavior-unverified)

### Plan must-haves (merged, regression check)

All 7 plans' frontmatter must-haves were re-checked with `verify.artifacts` and `verify.key-links`: artifacts 35/35 and key links 23/23 pass. The earlier per-plan findings still hold because the engine and render code did not change:

- **01-01 to 01-04 (engine):** pinned toolchain, clippy determinism bans, splitmix64, placement, map-file format, cache keys, restart from a stage, single-threaded determinism check, plate-lite crust, uplift and relief. These files are unchanged since the last report, and their tests pass (engine unit tests 43, continent 15, uplift_relief 7).
- **01-05 (render):** unchanged. Render tests pass (5), and the spot-checks above were re-run.
- **01-06 (serve):** the must-have "every response, including 400, 404 and 421, carries CSP and nosniff" still holds. The new 403 path goes through the same header code, and `cross_site_requests_get_403_and_generate_nothing` asserts the CSP on the 403. The Host 421 must-have still holds: the check runs first and `foreign_host_or_wrong_port_gets_421` passes. Binding 127.0.0.1 only, `spawn_blocking`, the generation mutex and the fixed asset list are unchanged.
- **01-07 (inspector, controls, overrides):** server must-haves pass. The browser half of criteria 4 and 5 is the deferred `<human-check>` of Task 2 (see Human Verification).
- Phase gate must-have (01-07): clippy clean, debug workspace tests pass, release determinism test passes, and `check-determinism` reports `differences: 0`. All four were re-run in this verification (see Spot-Checks).

### Required Artifacts

| Artifact | Expected | Status | Details |
|----------|----------|--------|---------|
| `rust-toolchain.toml`, `Cargo.toml` | pin 1.98.1, resolver 3 | ✓ VERIFIED | unchanged |
| `tethys-engine/clippy.toml` + `[lints.clippy]` | determinism bans | ✓ VERIFIED | unchanged; clippy `-D warnings` clean |
| `tethys-engine/src/**` | engine, map files, stages, determinism | ✓ VERIFIED | unchanged since the last report; called by the CLI and serve |
| `tethys-cli/src/render.rs`, `render/tables.rs` | one render core | ✓ VERIFIED | unchanged; used by `run_render` and serve |
| `tethys-cli/src/serve.rs` | viewer + guard | ✓ VERIFIED | WR-01 check added in `guard`; routes unchanged |
| `tethys-cli/assets/app.js` | client | ✓ VERIFIED | WR-02 error display; `node --check` OK; still contains `CRS.Simple`, `htmx.ajax`, `map.png` |
| `tethys-cli/tests/serve.rs` | viewer tests | ✓ VERIFIED | 23 tests (was 22), including the new cross-site test |
| `THIRD_PARTY.md`, vendored assets | provenance | ✓ VERIFIED | not touched by the fix commits |

### Key Link Verification

| From | To | Via | Status |
|------|----|-----|--------|
| main.rs generate / render / layers / check-determinism | pipeline, render, PIPELINE, determinism | subcommands | ✓ WIRED |
| serve.rs | render::*, pipeline generate (spawn_blocking), mapfile::read | map_body, legend_body, cell | ✓ WIRED |
| serve.rs `guard` | every route | `middleware::from_fn_with_state(..., guard)` layer | ✓ WIRED (403 path tested) |
| app.js | /map.png, /legend.png, /cell | overlay.setUrl, legend src, htmx.ajax | ✓ WIRED (browser behaviour not exercised) |

### Data-Flow Trace (Level 4)

| Artifact | Data | Source | Real data | Status |
|----------|------|--------|-----------|--------|
| /map.png, /legend.png | layer pixels | `generate` → stage .tmap → `render::load_layer` | Yes | ✓ FLOWING |
| /cell | per-stage values | run stage paths → `mapfile::read` | Yes | ✓ FLOWING |
| app.js status line on map error | error text | `fetch(url, Accept: application/json)` → server `error`/`field`, or `HTTP {status}` | Yes | ✓ FLOWING (display is browser-only) |

### Behavioral Spot-Checks

| Behavior | Command | Result | Status |
|----------|---------|--------|--------|
| Clippy clean | `cargo clippy --workspace --all-targets -- -D warnings` | exit 0, 0 warnings | ✓ PASS |
| Formatting | `cargo fmt --all -- --check` | exit 0 | ✓ PASS |
| Debug suite (single run) | `cargo test --workspace` | 105 passed, 1 ignored (release-only determinism); serve 23 including `cross_site_requests_get_403_and_generate_nothing` | ✓ PASS |
| Release determinism test | `cargo test --release -p tethys-cli --test determinism` | 1 passed, 13.12 s | ✓ PASS |
| CLI determinism | release `tethys check-determinism --seed 7` | `differences: 0`, exit 0 | ✓ PASS |
| Generate + cache | release `generate --seed 42 --k 0,0 --out {tmp}` twice | computed, then cached; keys equal to the previous report | ✓ PASS |
| Missing --k | `tethys generate --seed 1` | exit 2 | ✓ PASS |
| Render + sidecar + layers | release `render ... relief height`, `layers` | PNG with legend and scale, sidecar and layers.json as specified | ✓ PASS |
| Unknown layer | `render ... --layer bogus` | exit 1, lists `height`, no output dir | ✓ PASS |
| app.js syntax | `node --check tethys-cli/assets/app.js` | OK | ✓ PASS |
| Browser interaction | n/a (verifier starts no servers) | n/a | ? SKIP → human |

All spot-check output went to the session scratchpad. `git status` shows no new files in the repository.

### Probe Execution

No `scripts/*/tests/probe-*.sh` exist, and no plan declares one. Step 7c does not apply.

### Requirements Coverage

| Requirement | Source Plan | Status | Evidence |
|-------------|-------------|--------|----------|
| ENG-01 | 01-01, 01-02 | ✓ SATISFIED | Versioned continent JSON + `.tmap` files; sidecar and layers.json carry schema_version 1 |
| ENG-02 | 01-02, 01-04 | ✓ SATISFIED | Stage inputs/outputs declared; blake3 cache keys; cached rerun re-observed; restart tests pass |
| ENG-03 | 01-01, 01-02, 01-04 | ✓ SATISFIED | metres_per_cell 160 in sidecar; stages unchanged since the earlier check that found no block constants |
| ENG-04 | 01-01, 01-02, 01-04 | ✓ SATISFIED | clippy bans clean; engine unchanged |
| ENG-05 | 01-03 | ✓ SATISFIED | Release test and CLI both report 0 differences |
| ENG-06 | 01-01, 01-02 | ✓ SATISFIED | Placement and ocean-ring tests pass |
| ENG-07 | 01-04 | ✓ SATISFIED | uplift_relief tests pass |
| VWR-01 | 01-05 | ✓ SATISFIED | Spot-check plus 5 render tests |
| VWR-02 | 01-06, 01-07 | ✓ SATISFIED (server) / ? browser | Same render code; addressable URLs; JSON twin. One full-domain imageOverlay instead of "PNG layer tiles", per D-14 (tile pyramid deferred). The WR-01 guard does not affect curl/agent JSON clients. |
| VWR-03 | 01-05, 01-07 | ✓ SATISFIED (server) / ? browser | cmap, min, max, log, hs keys tested |
| VWR-04 | 01-07 | ✓ SATISFIED (server) / ? browser | /cell fragment, JSON and standalone page tested |

Orphaned requirements: none. All 11 IDs mapped to Phase 1 in REQUIREMENTS.md appear in plan frontmatter.

### Anti-Patterns Found

| File | Line | Pattern | Severity | Impact |
|------|------|---------|----------|--------|
| (all phase source files) | - | TBD/FIXME/XXX/TODO/HACK/todo!/unimplemented! | - | none found |
| `tethys-cli/assets/app.js` | 341-361 | empty catch (WR-02) | resolved | Now shows `HTTP {status}` or the fetch error |
| `tethys-cli/src/serve.rs` | 175-209 | no Origin/Sec-Fetch-Site check (WR-01) | resolved | 403 path added and tested |
| `tethys-cli/src/serve.rs` | 175-188 | `same-site` is refused, so a page on `127.0.0.1:{port}` that navigates to `localhost:{port}` (or the reverse) gets 403 | ℹ️ Info | Intended by the fix (blocks other localhost dev servers). Opening the viewer by a link from another site also gets 403; typing or bookmarking the URL works. |
| `tethys-cli/src/serve.rs` | CSP const | no `frame-ancestors` (review IN-01, open) | ℹ️ Info | Clickjacking surface; not a goal issue |
| `tethys-engine/src/pipeline.rs` | `Inputs` accessors | panicking accessors (review IN-02, open) | ℹ️ Info | Robustness only |
| `tethys-engine/src/pipeline.rs` | cache-hit path | the decoded header's cache_key is not compared to the expected key | ℹ️ Info | A file renamed by hand into a key slot would be trusted; carried forward from the last report |

### Human Verification Required

#### 1. End-of-phase browser check (criteria 4 and 5; 01-07 Task 2)

**Test:** Run `~/.cargo/bin/cargo run --release -p tethys-cli -- serve --port 8787` and type `http://127.0.0.1:8787/?seed=42&k=0,0&stage=relief&layer=height` into the address bar. Pan and zoom, and step stages and layers. Change the colour map, range, log (crust/boundary_dist) and hillshade. Turn on log for relief/height to provoke a refused render. Click a belt cell. Add `relief.noise_amplitude_m=0`, then `uplift.belt_half_width_m=3000`. Run curl on the address-bar URL with `Accept: application/json`.
**Expected:** Everything works with no 403 in the network panel. Pan and zoom are kept across stage changes, legends read "m", and the refused log render shows the server's reason in the status line. The inspector lists all stages. Ranges stay at zero noise and move with the override. curl returns the twin.
**Why human:** Visual and interactive behaviour. No test runs the browser JS, and only a browser sends real Sec-Fetch-Site and Origin headers to the new guard.

#### 2. Landform look (advisory, carried forward)

**Test:** Look at relief/height renders: seed 42 at the default size, and seed 1 at 4096 blocks with zero noise.
**Expected:** The developer accepts the look. Re-observed on this commit: square or chevron-cut belt ends and a straight-cut coast along one edge. A likely cause is that uplift jumps where the second-nearest plate seed changes. Worth deciding before Phase 3 erosion reads the uplift layer.
**Why human:** Aesthetic plausibility; no must-have sets a continuity requirement.

#### 3. Judgment-tier prohibitions

**Test:** Confirm: (a) no reference-code copying, (b) no seed swapping, (c) licences and THIRD_PARTY records, (d) no second render path.
**Expected:** The verifier's advisory verdicts are all "no violation". The fix commits do not change (a) to (c), and the WR-01 change does not add a render path (d).
**Why human:** Judgment-tier prohibitions need explicit human resolution.

### Gaps Summary

No blocking gaps and no regressions. The two review fixes are confined to the viewer's request guard and client error display. The 01-06 must-haves still hold: headers on every response, Host 421 checked first, and the bound port used for the Origin comparison. Clippy, fmt, the full debug suite (105 passed, including the new cross-site test), the release determinism test and the CLI determinism check all pass. Fresh generate output matches the cache keys recorded before the fixes, which confirms the engine output did not change. The phase goal is achieved on the CLI and engine side, and on the viewer's server side. What remains is the planned end-of-phase human browser check for criteria 4 and 5. It should now also confirm that the WR-01 guard does not refuse the page's own requests, and that WR-02 shows refusal reasons.

---

_Verified: 2026-11-18T20:30:00Z_
_Verifier: Claude (gsd-verifier)_
