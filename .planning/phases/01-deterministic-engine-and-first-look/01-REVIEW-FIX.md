---
phase: 01-deterministic-engine-and-first-look
fixed_at: 2026-11-18T18:05:00Z
review_path: .planning/phases/01-deterministic-engine-and-first-look/01-REVIEW.md
iteration: 1
findings_in_scope: 2
fixed: 2
skipped: 0
status: all_fixed
---

# Phase 01: Code Review Fix Report

**Fixed at:** 2026-11-18T18:05:00Z
**Source review:** .planning/phases/01-deterministic-engine-and-first-look/01-REVIEW.md
**Iteration:** 1

**Summary:**
- Findings in scope: 2 (fix_scope critical_warning: WR-01, WR-02; IN-01 and IN-02 are out of scope)
- Fixed: 2
- Skipped: 0

## Fixed Issues

### WR-01: Any website the user visits can drive unbounded generation and cache growth on the local viewer

**Files modified:** `tethys-cli/src/serve.rs`, `tethys-cli/tests/serve.rs`
**Commit:** 0ed5cd1
**Applied fix:** Added `same_origin(headers, port)` to `serve.rs`. `guard` now returns 403 ("forbidden: cross-site requests are refused") in two cases: `Sec-Fetch-Site` is present and is neither `same-origin` nor `none`, or `Origin` is present and is neither `http://127.0.0.1:{port}` nor `http://localhost:{port}`. A Host that fails the check still gets 421, and that check runs first. Every response, including the 403, still carries the security headers. `same-site` is refused too, so another dev server on localhost cannot drive generation either. Clients that send neither header (curl, the test client) still pass. New test `cross_site_requests_get_403_and_generate_nothing`:
- `Sec-Fetch-Site: cross-site`, `Sec-Fetch-Site: same-site`, `Origin: http://evil.example` and `Origin: null` on `/map.png` each get 403 with the CSP header.
- No continent directory is written to the cache.
- `same-origin`, `none` and the server's own Origin get 200.

I confirmed the test fails on the pre-fix `serve.rs`.

### WR-02: Empty catch hides why the map failed to load

**Files modified:** `tethys-cli/assets/app.js`
**Commit:** 5aca4ee
**Applied fix:** In the overlay `error` handler, `resp.json()` now has its own `.catch` that returns `{ error: 'HTTP ' + status }`, so plain-text 403/404/421 bodies show their status. The empty final `.catch(function () {})` now writes `Map image failed to load: <err>` to the status line, but only if the view has not changed since the request. I kept the server error paths unchanged.

## Verification

All checks ran in the isolated worktree (`.claude/worktrees/rf-01-73626-*`, branch `gsd-reviewfix/01-73626`), using an APFS clone of the main `target/`. The worktree source equals `main` at 5aca4ee after the fast-forward, so the results can be reproduced from the main checkout.
- `cargo fmt --all -- --check`: clean (after WR-01).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean after each fix.
- `cargo test --workspace`: all suites pass after each fix (serve suite 23 passed, including the new test).
- `node --check tethys-cli/assets/app.js`: OK.
- WR-02 has no automated browser test. The error-path display was checked by inspection only.

---

_Fixed: 2026-11-18T18:05:00Z_
_Fixer: Claude (gsd-code-fixer)_
_Iteration: 1_
