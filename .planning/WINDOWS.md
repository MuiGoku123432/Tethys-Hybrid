---
schema_version: 1
open_count: 3
waived_count: 0
fixed_count: 0
total_count: 3
last_updated: 2026-11-20T00:48:53.063Z
---

# Broken Windows Ledger

> Cross-phase defect register. With `workflow.windows_enforce` enabled, `/gsd-ship` blocks while `open_count > 0`.
> Waive with `gsd-tools windows waive <id> "<reason>"` (reason required).
> Mark fixed with `gsd-tools windows fixed <id>`.

| id | phase | kind | file | line | description | status | reason | recorded_at | resolved_at |
|----|-------|------|------|------|-------------|--------|--------|-------------|-------------|
| 1 | 01.2 | unmet-truth | tethys-engine/src/report.rs |  | criterion5 fails on 11 of 24 survey seeds (collision-free continents: flat, or arc-only belts the fold-wavelength sub-test cannot see); open issue for 01.2 UAT, see 01.2-SURVEY.md | open |  | 2026-11-19T20:22:29.466Z |  |
| 2 | 01.2 | unmet-truth | tethys-engine/src/stages/tectonics/rules.rs |  | criterion5 speed part still moves 0 range cells at 4096 blocks on seed 2 (collision columns saturate at the tapered thickness ceiling at both speeds); needs a user decision (critical-taper or accept) | open |  | 2026-11-20T00:48:52.966Z |  |
| 3 | 01.2 | deviation | tethys-engine/tests/uplift_relief.rs |  | arcs_peak_along_their_volcanic_front fails after speed-scaled history (seed 4: 395/499 centred, needs 80%); handed to 01.2-14 Task 3 for re-pick | open |  | 2026-11-20T00:48:53.063Z |  |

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
  },
  {
    "id": 2,
    "kind": "unmet-truth",
    "phase": "01.2",
    "file": "tethys-engine/src/stages/tectonics/rules.rs",
    "line": null,
    "description": "criterion5 speed part still moves 0 range cells at 4096 blocks on seed 2 (collision columns saturate at the tapered thickness ceiling at both speeds); needs a user decision (critical-taper or accept)",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-20T00:48:52.966Z",
    "resolved_at": null,
    "milestone": "v1.0"
  },
  {
    "id": 3,
    "kind": "deviation",
    "phase": "01.2",
    "file": "tethys-engine/tests/uplift_relief.rs",
    "line": null,
    "description": "arcs_peak_along_their_volcanic_front fails after speed-scaled history (seed 4: 395/499 centred, needs 80%); handed to 01.2-14 Task 3 for re-pick",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-20T00:48:53.063Z",
    "resolved_at": null,
    "milestone": "v1.0"
  }
]
````
