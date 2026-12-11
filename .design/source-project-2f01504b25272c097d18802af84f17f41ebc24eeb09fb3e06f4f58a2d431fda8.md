---
schema_version: 1
open_count: 1
waived_count: 0
fixed_count: 4
total_count: 5
last_updated: 2026-12-03T06:33:03.900Z
---

# Broken Windows Ledger

> Cross-phase defect register. With `workflow.windows_enforce` enabled, `/gsd-ship` blocks while `open_count > 0`.
> Waive with `gsd-tools windows waive <id> "<reason>"` (reason required).
> Mark fixed with `gsd-tools windows fixed <id>`.

| id | phase | kind | file | line | description | status | reason | recorded_at | resolved_at |
|----|-------|------|------|------|-------------|--------|--------|-------------|-------------|
| 1 | 01.2 | unmet-truth | tethys-engine/src/report.rs |  | criterion5 fails on 11 of 24 survey seeds (collision-free continents: flat, or arc-only belts the fold-wavelength sub-test cannot see); open issue for 01.2 UAT, see 01.2-SURVEY.md | fixed |  | 2026-11-19T20:22:29.466Z | 2026-11-20T16:07:49.977Z |
| 2 | 01.2 | unmet-truth | tethys-engine/src/stages/tectonics/rules.rs |  | criterion5 speed part still moves 0 range cells at 4096 blocks on seed 2 (collision columns saturate at the tapered thickness ceiling at both speeds); needs a user decision (critical-taper or accept) | fixed |  | 2026-11-20T00:48:52.966Z | 2026-11-20T16:07:50.064Z |
| 3 | 01.2 | deviation | tethys-engine/tests/uplift_relief.rs |  | arcs_peak_along_their_volcanic_front fails after speed-scaled history (seed 4: 395/499 centred, needs 80%); handed to 01.2-14 Task 3 for re-pick | fixed |  | 2026-11-20T00:48:53.063Z | 2026-11-20T05:48:04.479Z |
| 4 | 01.2 | unmet-truth | tethys-engine/tests/tectonics.rs |  | fold_direction_follows_the_suture_strike_at_16k fails after the 01.2-14 final Wilson closure: seed 6 8920/11330 aligned, seed 7 about 6077/9393 (needs 80%); the returning half meets two plates at once and one 4-neighbour suture survives as a 4-48 cell remnant while its zone stamps 4600-5700 cells; override accepted 2026-11-20 (01.2-12-DIAGNOSIS, Decision (fold-direction override)): seed 6 8920/11330 and seed 7 6077/9393 at tectonics code_version 12 are non-blocking for the 01.2-15 survey; seeds 1-5 and 8 keep their counts; final acceptance after the 01.2-15 visual check of seeds 6 and 7 at 16k | fixed |  | 2026-11-20T05:48:04.578Z | 2026-11-22T01:48:59.333Z |
| 5 | 02.6 | deviation | tethys-engine/src/stages/tectonics/contact.rs |  | 02.6-02: room term added to the contact factor (residual alone consumed the world; balance needs it) | open |  | 2026-12-03T06:33:03.900Z |  |

````json
[
  {
    "id": 1,
    "kind": "unmet-truth",
    "phase": "01.2",
    "file": "tethys-engine/src/report.rs",
    "line": null,
    "description": "criterion5 fails on 11 of 24 survey seeds (collision-free continents: flat, or arc-only belts the fold-wavelength sub-test cannot see); open issue for 01.2 UAT, see 01.2-SURVEY.md",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-19T20:22:29.466Z",
    "resolved_at": "2026-11-20T16:07:49.977Z",
    "milestone": "v1.0"
  },
  {
    "id": 2,
    "kind": "unmet-truth",
    "phase": "01.2",
    "file": "tethys-engine/src/stages/tectonics/rules.rs",
    "line": null,
    "description": "criterion5 speed part still moves 0 range cells at 4096 blocks on seed 2 (collision columns saturate at the tapered thickness ceiling at both speeds); needs a user decision (critical-taper or accept)",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-20T00:48:52.966Z",
    "resolved_at": "2026-11-20T16:07:50.064Z",
    "milestone": "v1.0"
  },
  {
    "id": 3,
    "kind": "deviation",
    "phase": "01.2",
    "file": "tethys-engine/tests/uplift_relief.rs",
    "line": null,
    "description": "arcs_peak_along_their_volcanic_front fails after speed-scaled history (seed 4: 395/499 centred, needs 80%); handed to 01.2-14 Task 3 for re-pick",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-20T00:48:53.063Z",
    "resolved_at": "2026-11-20T05:48:04.479Z",
    "milestone": "v1.0"
  },
  {
    "id": 4,
    "kind": "unmet-truth",
    "phase": "01.2",
    "file": "tethys-engine/tests/tectonics.rs",
    "line": null,
    "description": "fold_direction_follows_the_suture_strike_at_16k fails after the 01.2-14 final Wilson closure: seed 6 8920/11330 aligned, seed 7 about 6077/9393 (needs 80%); the returning half meets two plates at once and one 4-neighbour suture survives as a 4-48 cell remnant while its zone stamps 4600-5700 cells; override accepted 2026-11-20 (01.2-12-DIAGNOSIS, Decision (fold-direction override)): seed 6 8920/11330 and seed 7 6077/9393 at tectonics code_version 12 are non-blocking for the 01.2-15 survey; seeds 1-5 and 8 keep their counts; final acceptance after the 01.2-15 visual check of seeds 6 and 7 at 16k",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-20T05:48:04.578Z",
    "resolved_at": "2026-11-22T01:48:59.333Z",
    "milestone": "v1.0"
  },
  {
    "id": 5,
    "kind": "deviation",
    "phase": "02.6",
    "file": "tethys-engine/src/stages/tectonics/contact.rs",
    "line": null,
    "description": "02.6-02: room term added to the contact factor (residual alone consumed the world; balance needs it)",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-12-03T06:33:03.900Z",
    "resolved_at": null,
    "milestone": "v1.0"
  }
]
````
