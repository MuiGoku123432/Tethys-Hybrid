---
schema_version: 1
open_count: 1
waived_count: 0
fixed_count: 0
total_count: 1
last_updated: 2026-11-19T20:22:29.466Z
---

# Broken Windows Ledger

> Cross-phase defect register. With `workflow.windows_enforce` enabled, `/gsd-ship` blocks while `open_count > 0`.
> Waive with `gsd-tools windows waive <id> "<reason>"` (reason required).
> Mark fixed with `gsd-tools windows fixed <id>`.

| id | phase | kind | file | line | description | status | reason | recorded_at | resolved_at |
|----|-------|------|------|------|-------------|--------|--------|-------------|-------------|
| 1 | 01.2 | unmet-truth | tethys-engine/src/report.rs |  | criterion5 fails on 11 of 24 survey seeds (collision-free continents: flat, or arc-only belts the fold-wavelength sub-test cannot see); open issue for 01.2 UAT, see 01.2-SURVEY.md | open |  | 2026-11-19T20:22:29.466Z |  |

````json
[
  {
    "id": 1,
    "kind": "unmet-truth",
    "phase": "01.2",
    "file": "tethys-engine/src/report.rs",
    "line": null,
    "description": "criterion5 fails on 11 of 24 survey seeds (collision-free continents: flat, or arc-only belts the fold-wavelength sub-test cannot see); open issue for 01.2 UAT, see 01.2-SURVEY.md",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-19T20:22:29.466Z",
    "resolved_at": null,
    "milestone": "v1.0"
  }
]
````
