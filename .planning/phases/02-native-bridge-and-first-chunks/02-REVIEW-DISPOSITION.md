---
phase: 02
review: 02-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: open
    title: "One panic during continent load poisons the slot permanently"
  - id: WR-02
    severity: warning
    disposition: open
    title: "Chunk fill derives column bounds from the noise settings, not the chunk it writes into"
  - id: WR-03
    severity: warning
    disposition: open
    title: "Extracted native is reused on file size alone, then passed to `System.load`"
  - id: WR-04
    severity: warning
    disposition: open
    title: "Spike climate stub is on the shipped biome path, and doubles native work"
  - id: WR-05
    severity: warning
    disposition: open
    title: "CI jobs have no timeout, and rustup-init is downloaded without a checksum"
  - id: WR-06
    severity: warning
    disposition: open
    title: "Java world tests depend on a warm cache that pins engine version"
  - id: IN-01
    severity: info
    disposition: open
    title: "`ContinentColumns` does not validate its own shape (agrees with prior audit item a)"
  - id: IN-02
    severity: info
    disposition: open
    title: "`tethys.native.path` loads any path (agrees with prior audit item b)"
  - id: IN-03
    severity: info
    disposition: open
    title: "Dev tooling reachable from the shipped mod and build script"
  - id: IN-04
    severity: info
    disposition: open
    title: "World pin comment says it pins \"the settings\"; column settings are not pinned"
  - id: IN-05
    severity: info
    disposition: open
    title: "Spawn can sit above the dimension when the peak is clamped"
  - id: IN-06
    severity: info
    disposition: open
    title: "Architecture mapping is loose and extracted natives accumulate"
open: 12
total: 12
recorded: 2026-11-23T03:56:33.609Z
---

# Phase 02: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | open | - |
| WR-02 | warning | open | - |
| WR-03 | warning | open | - |
| WR-04 | warning | open | - |
| WR-05 | warning | open | - |
| WR-06 | warning | open | - |
| IN-01 | info | open | - |
| IN-02 | info | open | - |
| IN-03 | info | open | - |
| IN-04 | info | open | - |
| IN-05 | info | open | - |
| IN-06 | info | open | - |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
