---
phase: "01"
slug: "deterministic-engine-and-first-look"
status: verified
# threats_open = count of OPEN threats at or above workflow.security_block_on severity (the blocking gate)
threats_open: 0
asvs_level: 1
created: "2026-11-18"
---

# Phase 01 — Security

> Per-phase security contract: threat register, accepted risks, and audit trail.

---

## Trust Boundaries

| Boundary | Description | Data Crossing |
|----------|-------------|---------------|
| CLI flags and params files to engine | `--params`, `--set`, `--out`, `--cache`, `--through` supplied by the local user | numeric world/stage parameters, output root path (low) |
| Disk to map-file reader | cached stage files re-read on restart and by the viewer | binary map files, possibly truncated or tampered (low) |
| Browser to loopback viewer | `tethys serve` on 127.0.0.1, GET only, no cookies | query parameters, Host header, cell coordinates (low) |
| Third-party sources to repo | crates.io crates, vendored Leaflet/htmx, colour-map and font tables | code and data embedded in the binary (supply chain) |

---

## Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation evidence | Status |
|-----------|----------|-----------|----------|-------------|---------------------|--------|
| T-01-01 | Denial of service | mapfile::read / decode | medium | mitigate | mapfile.rs checked_mul/checked_add length checks | closed |
| T-01-02 | Tampering | mapfile::write | medium | mitigate | write_atomic in mapfile.rs/pipeline.rs | closed |
| T-01-03 | Denial of service | WorldParams via --params, --set | medium | mitigate | ParamError/invalid_field validation in stage params | closed |
| T-01-04 | Tampering | continent_dir and continent file name | medium | mitigate | continent_dir built from integers + hex key (pipeline.rs) | closed |
| T-01-05 | Information disclosure | continent JSON | low | mitigate | write_atomic; no timestamps/paths in JSON | closed |
| T-01-06 | Elevation of privilege | ~/.cargo/bin/rustup link repair | low | accept | see Accepted Risks Log | closed (accepted) |
| T-01-07 | Tampering | check-determinism directory removal | medium | mitigate | determinism.rs removes only determinism-{seed}/order-{i} | closed |
| T-01-08 | Repudiation | compare_trees false pass | medium | mitigate | compare_trees path-set + hash; one-byte tamper test | closed |
| T-01-09 | Denial of service | disk use of 4 full-size trees (about 1-2 GB) | low | accept | see Accepted Risks Log | closed (accepted) |
| T-01-10 | Denial of service | crust seed scan (cells x seeds), relief octaves | medium | mitigate | blocks_per_side cap validated in crust.rs | closed |
| T-01-11 | Tampering | degenerate geometry producing NaN (zero seed separation, zero closing_ref) | medium | mitigate | mapfile.rs rejects non-finite values | closed |
| T-01-12 | Tampering | render output file names | medium | mitigate | names validated against PIPELINE | closed |
| T-01-13 | Tampering | embedded tables from raw.githubusercontent.com | medium | mitigate | sha256 per source in THIRD_PARTY.md | closed |
| T-01-14 | Denial of service | --min/--max/--log inputs | low | mitigate | render.rs:219 rejects non-finite/inverted; LogNotAllowed | closed |
| T-01-15 | Spoofing | Host header / DNS rebinding | high | mitigate | serve.rs Host check (421) + tests/serve.rs | closed |
| T-01-16 | Information disclosure | listener address | medium | mitigate | bind hard-coded to 127.0.0.1 (serve.rs) | closed |
| T-01-17 | Denial of service | params in query (sizes, octaves, plate count) | medium | mitigate | spawn_blocking + generation mutex, 400 naming field | closed |
| T-01-18 | Tampering | `/assets/{name}` path | medium | mitigate | include_bytes! fixed asset list (serve.rs) | closed |
| T-01-19 | Tampering | reflected XSS via echoed query values | medium | mitigate | html_escape + CSP header (serve.rs, tested) | closed |
| T-01-20 | Tampering | concurrent cache writes | medium | mitigate | concurrent_map_requests test: one cache file, no .tmp- leftovers | closed |
| T-01-21 | Tampering | inspector fragment (layer names, units, values) | medium | mitigate | html_escape on inspector fragment | closed |
| T-01-22 | Elevation of privilege | htmx eval / script execution in swapped content | medium | mitigate | serve.rs:33 allowEval/allowScriptTags false | closed |
| T-01-23 | Denial of service | x/z out of range causing an index panic | medium | mitigate | serve.rs:703 x/z bounds check before indexing | closed |
| T-01-24 | Denial of service | rapid clicks re-reading large map files | low | accept | see Accepted Risks Log | closed (accepted) |
| T-01-25 | Information disclosure | map-file header | low | mitigate | header has no timestamps/paths/hostnames | closed |
| T-01-26 | Denial of service | CrustParams via --params, --set | medium | mitigate | crust param range validation | closed |
| T-01-27 | Tampering | stage file names | medium | mitigate | UnknownStage rejected before any write | closed |
| T-01-28 | Denial of service | crust per-cell segment scan (cells x segments, at most about 3n^2 segments) | medium | mitigate | blocks_per_side cap; segment list built once | closed |
| T-01-29 | Tampering | degenerate geometry: zero-length segments, empty rate sums or a tiny blend length giving NaN | medium | mitigate | 1e-6 segment filter; rate_blend_m validated (crust.rs) | closed |
| T-01-30 | Tampering | stale cache serving pre-fix crust or uplift bytes | medium | mitigate | code_version in cache keys (crust/uplift/relief) | closed |
| T-01-31 | Denial of service | coast and warp noise per cell (coast_octaves + 2 x WARP_OCTAVES gradient evaluations) | medium | mitigate | coast_octaves validated 1..=8 (crust.rs) | closed |
| T-01-32 | Tampering | ocean-ring guarantee (ENG-06 closure) under extreme validated parameters | medium | mitigate | edge_band_is_abyss_by_construction test (crust.rs) | closed |
| T-01-33 | Denial of service | non-positive safe radius at experimental small sizes giving a division by zero and NaN | low | mitigate | MIN_SAFE_RADIUS clamp (crust.rs) | closed |
| T-01-SC | Tampering | crates.io installs; vendored Leaflet 1.9.4 and htmx 2.0.11 | high | mitigate | exact versions in Cargo.toml, Cargo.lock committed, blake3 pure; Leaflet/htmx sha256 in THIRD_PARTY.md | closed |

*Status: open · closed · open — below high threshold (non-blocking)*
*Severity: critical > high > medium > low — only open threats at or above workflow.security_block_on count toward threats_open*
*Disposition: mitigate (implementation required) · accept (documented risk) · transfer (third-party)*

Related hardening from code review (01-REVIEW-FIX.md): WR-01 refuses cross-site requests to the local viewer.

---

## Accepted Risks Log

| Risk ID | Threat Ref | Rationale | Accepted By | Date |
|---------|------------|-----------|-------------|------|
| AR-01 | T-01-06 | the link points at the Homebrew-managed rustup binary already on PATH; only done when the existing link is broken | planner (plan-time register), confirmed at UAT | 2026-11-18 |
| AR-02 | T-01-09 | local developer tool; work dir removed on success, kept on failure for inspection | planner (plan-time register), confirmed at UAT | 2026-11-18 |
| AR-03 | T-01-24 | local single-user tool; reads are serialised behind the generation mutex; caching reads in memory is out of scope until measured (PERF in Phase 3) | planner (plan-time register), confirmed at UAT | 2026-11-18 |

*Accepted risks do not resurface in future audit runs.*

---

## Security Audit Trail

| Audit Date | Threats Total | Closed | Open | Run By |
|------------|---------------|--------|------|--------|
| 2026-11-18 | 34 | 34 | 0 | /gsd-secure-phase 01 (orchestrator, L1 grep verification; auditor skipped per ASVS-1 short-circuit) |

---

## Sign-Off

- [x] All threats have a disposition (mitigate / accept / transfer)
- [x] Accepted risks documented in Accepted Risks Log
- [x] `threats_open: 0` confirmed
- [x] `status: verified` set in frontmatter

**Approval:** verified 2026-11-18
