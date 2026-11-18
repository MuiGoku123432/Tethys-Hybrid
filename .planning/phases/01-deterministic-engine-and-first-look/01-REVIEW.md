---
phase: 01-deterministic-engine-and-first-look
reviewed: 2026-11-18T00:00:00Z
depth: quick
files_reviewed: 29
files_reviewed_list:
  - .gitignore
  - Cargo.toml
  - rust-toolchain.toml
  - THIRD_PARTY.md
  - tethys-cli/Cargo.toml
  - tethys-cli/assets/app.css
  - tethys-cli/assets/app.js
  - tethys-cli/src/main.rs
  - tethys-cli/src/render.rs
  - tethys-cli/src/render/tables.rs
  - tethys-cli/src/serve.rs
  - tethys-cli/tests/determinism.rs
  - tethys-cli/tests/render.rs
  - tethys-cli/tests/serve.rs
  - tethys-engine/Cargo.toml
  - tethys-engine/clippy.toml
  - tethys-engine/src/continent.rs
  - tethys-engine/src/determinism.rs
  - tethys-engine/src/hash.rs
  - tethys-engine/src/lib.rs
  - tethys-engine/src/mapfile.rs
  - tethys-engine/src/params.rs
  - tethys-engine/src/pipeline.rs
  - tethys-engine/src/stages.rs
  - tethys-engine/src/stages/crust.rs
  - tethys-engine/src/stages/relief.rs
  - tethys-engine/src/stages/uplift.rs
  - tethys-engine/tests/continent.rs
  - tethys-engine/tests/uplift_relief.rs
findings:
  critical: 0
  warning: 2
  info: 2
  total: 4
status: issues_found
---

# Phase 01: Code Review Report

**Reviewed:** 2026-11-18T00:00:00Z
**Depth:** quick
**Files Reviewed:** 29
**Status:** issues_found

## Narrative Findings (AI reviewer)

## Summary

This was a quick-depth review: I ran pattern scans for hardcoded secrets, dangerous sinks (`eval`, `innerHTML`, `Command::new`, `unsafe`), debug artifacts (`console.log`, `TODO`/`FIXME`, `dbg!`, `todo!`), empty catch blocks, ignored `Result`s, `unwrap`/`expect`/`panic!` in non-test code, `#[allow]` attributes, network binds and narrowing casts. Then I read the code around each hit. The vendored bundles (leaflet.js, leaflet.css, htmx.min.js) and Cargo.lock were out of scope. Call chains were not traced across files, so logic bugs that need deep tracing may remain.

Checks that came back clean:
- No hardcoded secrets.
- No `unsafe` blocks.
- No debug artifacts or TODO markers.
- `/assets/{name}` uses an allow-list, so it cannot be used for path traversal.
- The server binds only to 127.0.0.1 and checks the Host header against DNS rebinding.
- The HTML builders escape their output: `html_escape` covers the five special characters, and the state JSON escapes `<`, `>` and `&` before going into a `<script type="application/json">`.
- htmx runs with `allowEval:false` and `allowScriptTags:false`.
- `Command::new` in `main.rs` re-runs the current executable with separate arguments, with no shell involved.
- `clippy.toml` bans the non-deterministic f32/f64 transcendental functions, `mul_add`, wall-clock reads and HashMap/HashSet. The one `#[allow(clippy::disallowed_methods)]` is only for a timing value that goes to stderr.
- World params are bounds-checked in `WorldParams::validate`.

The main concern: the Host-header guard does not stop other websites from sending requests to the viewer, and every distinct URL starts an expensive generation that is cached with no limit.

## Warnings

### WR-01: Any website the user visits can drive unbounded generation and cache growth on the local viewer

**File:** `tethys-cli/src/serve.rs:159-198` (guard), `tethys-cli/src/serve.rs:126-150` (routes), `tethys-cli/src/main.rs:45` (fixed default port 8787)

**Issue:** `host_ok` only defends against DNS rebinding. Suppose a cross-site page embeds `<img src="http://127.0.0.1:8787/map.png?seed=N&k=0,0&p.relief.noise_amplitude_m=X">`. The browser sends `Host: 127.0.0.1:8787`, so the request passes `guard`. Nothing checks `Origin` or `Sec-Fetch-Site`.

Each distinct seed, k or override value runs the full pipeline (`generate_run`, under `gen_lock`). The resulting `.tmap` and continent files are written permanently into `tethys-cache`, with no eviction. While `tethys serve` is running, a malicious or compromised page can:
- burn CPU,
- fill the disk under the cache root,
- and, because `gen_lock` runs one generation at a time, starve the user's own requests.

The port is easy to guess because the default is fixed at 8787. The page cannot read the responses (no CORS, and the images are tainted), so the impact is denial of service and disk exhaustion, not data leakage.

**Fix:** In `guard`, refuse any request that a browser marks as cross-site. Optionally, also check `Origin` when it is present:
```rust
fn same_origin(headers: &HeaderMap, port: u16) -> bool {
    // Browsers send Sec-Fetch-Site on every request; "none" = typed URL / bookmark.
    if let Some(site) = headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()) {
        if site != "same-origin" && site != "none" {
            return false;
        }
    }
    match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        None => true,
        Some(o) => o == format!("http://127.0.0.1:{port}") || o == format!("http://localhost:{port}"),
    }
}
// in guard: if host_ok(..) && same_origin(req.headers(), st.port) { next.run(req).await } else { 403/421 }
```
Add a test to `tethys-cli/tests/serve.rs` that sends `Sec-Fetch-Site: cross-site` with a valid Host and expects a refusal.

### WR-02: Empty catch hides why the map failed to load

**File:** `tethys-cli/assets/app.js:341-354`

**Issue:** When the overlay image fails, the handler fetches the same URL as JSON to show the server's reason. Two cases end up in the empty `.catch(function () {})`:
- the follow-up response is not JSON. A 500 from `Failure::Internal`, a 421 from `guard` and a 404 from `not_found` all return plain text, so `resp.json()` rejects;
- the network fetch itself fails.

The user only ever sees "Map image failed to load." with no reason and no console trace. This makes internal errors (for example the panics in IN-02) invisible in the UI.

**Fix:** At least show the status, and log the error:
```js
fetch(url, { headers: { Accept: 'application/json' } })
  .then(function (resp) {
    return resp.json().catch(function () {
      return { error: 'HTTP ' + resp.status };
    });
  })
  .then(function (body) { /* existing */ })
  .catch(function (err) {
    if (url === '/map.png?' + query(view)) status.textContent = 'Map image failed to load: ' + err;
  });
```
Alternatively, make every server error path (`not_found`, the 421 from `guard`, `Failure::Internal`) honour `Accept: application/json`.

## Info

### IN-01: CSP does not stop the viewer being framed by another site

**File:** `tethys-cli/src/serve.rs:27`

**Issue:** `default-src` does not cover `frame-ancestors`, and no `X-Frame-Options` header is sent. Any site can therefore load the viewer in an iframe. The impact is low (clickjacking onto the override controls), but it is a cheap fix.

**Fix:** `const CSP: &str = "default-src 'self'; img-src 'self' data:; style-src 'self'; frame-ancestors 'none'";`

### IN-02: Panics in the engine's public `Inputs` API

**File:** `tethys-engine/src/pipeline.rs:122-143`

**Issue:** `Inputs::f32`, `Inputs::u8` and `Inputs::get` panic when an input was not declared or has the wrong type. These are programmer errors and are documented, but the API is public. In the server, such a panic happens inside `spawn_blocking`. It comes back as a `JoinError` and is turned into an opaque 500 ("generation task failed"), and WR-02 then hides that 500 in the UI. The tests currently cover all declared inputs, so this is a robustness note, not a live bug.

**Fix:** Either keep the panics and add a test that every stage's `inputs()` declaration matches its reads, or make these accessors return `Result<_, StageError>` and propagate the error.

---

_Reviewed: 2026-11-18T00:00:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: quick_
