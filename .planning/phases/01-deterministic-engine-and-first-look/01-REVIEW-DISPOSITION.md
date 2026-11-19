---
phase: 01
review: 01-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: fixed
    title: "Coast acceptance tests pass on a continent with no land"
  - id: WR-02
    severity: warning
    disposition: fixed
    title: "Validation accepts margin widths that silently produce a continent with no land"
  - id: IN-01
    severity: info
    disposition: open
    title: "`boundary_type` spec advertises code 3 (transform), which uplift no longer emits"
  - id: IN-02
    severity: info
    disposition: open
    title: "Tests hardcode `CrustParams` and `ReliefParams` defaults that are publicly reachable"
  - id: IN-03
    severity: info
    disposition: open
    title: "Edge-margin clearance is verified only on crust `base_height`, not on the final height"
  - id: IN-04
    severity: info
    disposition: open
    title: "Misleading field name when `speed_max` is NaN"
  - id: WR-03
    severity: warning
    disposition: fixed
    title: "The margin rejection runs inside `Crust::run`, after `continent-*.json` is written, and a cache hit skips it"
  - id: IN-05
    severity: info
    disposition: fixed
    title: "The regression test only covers an extreme far below the cutoff"
  - id: IN-06
    severity: info
    disposition: fixed
    title: "The 0.15 cutoff guarantees some land, not plausible land"
open: 4
total: 9
recorded: 2026-11-18T22:55:00.000Z
---

# Phase 01: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | fixed | 01-REVIEW-FIX.md |
| WR-02 | warning | fixed | 01-REVIEW-FIX.md |
| IN-01 | info | open | - |
| IN-02 | info | open | - |
| IN-03 | info | open | - |
| IN-04 | info | open | - |
| WR-03 | warning | fixed | 01.2-01-PLAN.md (check_spec pre-flight), 01.2-04/06-PLAN.md |
| IN-05 | info | fixed | 01.2-01-PLAN.md (check_spec pre-flight), 01.2-04/06-PLAN.md |
| IN-06 | info | fixed | 01.2-01-PLAN.md (check_spec pre-flight), 01.2-04/06-PLAN.md |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
