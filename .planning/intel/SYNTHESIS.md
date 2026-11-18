# Synthesis Summary (entry point for gsd-roadmapper)

Mode: new. Precedence: user-given weighting because all six docs classified DOC. Decided brainstorm items = locked; verified research facts beat speculation; vision weighted for intent, principles, goals, non-goals, long-term scope but never overrides facts or concrete POC/architecture decisions (its open items are recorded as resolved where a brainstorm doc decided them).

## Doc counts by type
- DOC: 6 (ADR 0, SPEC 0, PRD 0, UNKNOWN 0)
  - docs/brainstorm/2026-11-17-origin.md
  - docs/brainstorm/2026-11-17-engine-and-poc-criteria.md
  - docs/research/2026-11-17-rust-world-engine-search.md
  - docs/research/2026-11-17-rust-world-engine-findings.md
  - docs/research/2026-11-17-resources-crates-and-datasets.md
  - docs/vision/2026-11-17-tethys-vision-v0.1.md

## Decisions (decisions.md)
- Locked (Decided): 7 (DEC-01 endless ocean with finite continents; DEC-02 rejected continent alternatives; DEC-03 Sable-style native packaging; DEC-04 POC build height y 1024; DEC-05 POC goal with Scenes A and C; DEC-06 Rust-builds-columns architecture; DEC-07 rejected architecture options 2 and 3). Sources: origin brainstorm and engine/POC-criteria brainstorm.
- Assumed: 20 (DEC-A01 to DEC-A20)
- Deferred: 5 (DEC-D01 to DEC-D05)
- Rejected for now (proposal level): egui viewer and Tauri-first (DEC-A07)
- Vision items resolved by decisions: listed in decisions.md section D

## Requirements (requirements.md)
No PRDs. 15 candidate requirements derived from user-attributed statements and POC success criteria: REQ-poc-looks-right, REQ-poc-traceable, REQ-poc-fixable, REQ-poc-counted-checks, REQ-poc-pregen-speed, REQ-poc-in-game-slice, REQ-geography-first, REQ-rivers-lakes-coasts, REQ-rock-strata, REQ-build-height, REQ-biomes-from-climate, REQ-mod-compat, REQ-ai-co-working, REQ-viewer-heatmaps-3d, REQ-engine-must-haves.

## Constraints (constraints.md)
No SPECs. 14 entries: protocol 3 (platform, JNI boundary, native packaging), nfr 9, api-contract 1, schema 1. Covers platform (NeoForge 1.21.1 / Java 21), JNI, packaging, height limits, scale figures, performance data points, determinism rules, licence rules, verified candidate-engine licences, gap-to-algorithm map, vnovak404 limitations, dataset licences, mod ecosystem, map-file/stage contract.

## Context (context.md)
12 topics: project intent and mission; principles to preserve; long-term scope; inspirations; why not FTF; research on engines; research on crates; research on datasets; land-water processes; F&F Terra test pack; Codex vision review; open questions (plus superseded origin question).

## Conflicts (detail: /Users/cfanch06/repos/mine/JavaApps/Tethys/.planning/INGEST-CONFLICTS.md)
- Blockers: 0
- Competing variants / warnings: 3 (research brief/findings reference cycle judged benign; TerraBlender/RU compatibility unverified and self-contradictory source; performance target stated two ways with no thresholds)
- Auto-resolved / info: 13

## Key intel for roadmapping
- Overarching goal (vision): geography-first, process-grounded, deterministic fictional continents for Minecraft.
- Locked shape: Rust engine (implied), JNI Sable-style packaging, finite continents in endless ocean, Rust builds block columns, y 1024, POC = one ~8k continent producing a fjord coast and a river-basin-to-sea scene, with viewer, counted checks and a small in-game slice.
- Early risks/spikes: TerraBlender biome-source spike; performance target and measurement; determinism across 6 targets; sub-cell features at 8 blocks per cell; oxscape gaps (no lake recording, no coast mask).

## Files
- /Users/cfanch06/repos/mine/JavaApps/Tethys/.planning/intel/decisions.md
- /Users/cfanch06/repos/mine/JavaApps/Tethys/.planning/intel/requirements.md
- /Users/cfanch06/repos/mine/JavaApps/Tethys/.planning/intel/constraints.md
- /Users/cfanch06/repos/mine/JavaApps/Tethys/.planning/intel/context.md
- /Users/cfanch06/repos/mine/JavaApps/Tethys/.planning/INGEST-CONFLICTS.md
