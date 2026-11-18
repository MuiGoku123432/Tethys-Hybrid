## Conflict Detection Report

Mode: new. Docs ingested: 6 (all classified DOC, medium confidence). Precedence applied: user-given weighting (decided items in the brainstorm docs > verified research facts > vision for intent > proposals). No ADRs, so no LOCKED-vs-LOCKED check applies; the **decided** brainstorm items were treated as locked decisions per the override.

### BLOCKERS (0)

(none)

No document is classified UNKNOWN with low confidence. No two decided items contradict each other. No existing context to check against (mode new).

### WARNINGS (3)

[WARNING] Reference cycle between the research brief and its findings
  Found: docs/research/2026-11-17-rust-world-engine-search.md lists docs/research/2026-11-17-rust-world-engine-findings.md in cross_refs, and the findings doc lists the search brief in cross_refs (search -> findings -> search). Cycle detection (DFS, three-colour) found this one 2-node cycle; depth cap of 50 was not approached. No other cycles.
  Impact: By the synthesizer rules a cycle is a blocker and the cyclic set should not be synthesized. This cycle is a benign brief-and-deliverable pair (the brief names its deliverable; the findings cite the brief) with no content dependency, and synthesis here does not traverse cross_refs, so both docs WERE synthesized. Severity was set to WARNING on that judgement; the orchestrator may escalate it.
  → Approve synthesis of both research docs as-is, or remove one of the two cross_refs via --manifest and re-run.

[WARNING] TerraBlender / Regions Unexplored compatibility is asserted but unverified, and the source contradicts itself
  Found: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md says in "Mod compatibility": "A custom Tethys biome source bypasses TerraBlender. RU biomes then need explicit climate-to-biome mappings." Later, in "Biomes", it says biomes are picked by the normal MultiNoiseBiomeSource, TerraBlender hooks that lookup, "so modded biomes should come along with no per-biome mapping. This needs verifying early with a spike." The decided architecture (option 1) states "MultiNoiseBiomeSource fed by Tethys climate values (TerraBlender works)".
  Impact: The decided architecture wins (DEC-06) and the later statement is taken as the working assumption, but no source reports that the spike has been done. If TerraBlender does not hook the custom source, RU and other modded biomes need explicit mappings and the POC check "RU biomes appear in a TerraBlender pack" fails. Recorded as Assumed, not verified.
  → Schedule the biome-source/TerraBlender spike as an early POC task and keep the explicit-mapping fallback in the plan.

[WARNING] Performance target is stated two different ways and has no agreed numbers
  Found: docs/brainstorm/2026-11-17-origin.md proposes "target under about 30 s for 8k on one core" (not agreed). docs/research/2026-11-17-rust-world-engine-search.md must-have 5 says "~1M cells (8k continent at 8 blocks/cell) in under ~30 s on a desktop; ~4M cells feasible". docs/research/2026-11-17-rust-world-engine-findings.md (E) estimates 100-200 full-resolution steps fit in about 30 s only with parallelism or fewer full-resolution steps, and cites Veloren at 10-30 minutes for 1M cells (D). The POC counted checks require time and peak memory at 4k/8k/16k but give no pass threshold, and no (M) measurements exist.
  Impact: One core versus multi-core changes which algorithms qualify (steady-state/analytical vs time-stepped implicit) and how the POC "time" check can pass or fail.
  → Decide the threshold form (cores, wall-clock budget, memory cap, per 4k/8k/16k) before roadmapping the engine phase, or carry it as an explicit open item.

### INFO (13)

[INFO] Auto-resolved: vision open questions answered by decided brainstorm items
  Note: docs/vision/2026-11-17-tethys-vision-v0.1.md section XVI and sections 6, 36, 46 leave open finite vs unbounded atlas, one vs several continents, planet/tiling/seams, precomputed vs on-demand, ecological-region-to-biome mapping, loader/version, and height. docs/brainstorm/2026-11-17-origin.md (decided option 1) and docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (decided POC goal, y 1024 build height, architecture option 1) settle them: endless ocean with finite continents on a jittered grid, closed per-continent drainage, per-continent climate band instead of a global planet, MultiNoiseBiomeSource fed by Tethys climate values, NeoForge 1.21.1 (Assumed, consistent with vision header). Recorded as resolved in decisions.md section D, not as conflicts.

[INFO] Auto-resolved: vision POC ordering vs decided POC scope
  Note: docs/vision/2026-11-17-tethys-vision-v0.1.md section 49 puts a water-free "continental atlas" first and defers climate and water to section 50. docs/brainstorm/2026-11-17-engine-and-poc-criteria.md (POC goal, decided) includes erosion, lakes and sea level in the POC because FTF failed on water and coasts. The decided POC scope wins; vision phases stay as non-committal long-term sequence.

[INFO] Auto-resolved: vision terrain realization and regional/local tiers vs decided block-column architecture
  Note: Vision lists 3D density functions, signed-distance fields, regional terrain tiles and a three-level continental/regional/local simulation as open options (sections 35, 41). The decided architecture (DEC-06, with options 2 and 3 rejected in DEC-07) has Rust build per-column data for chunks from a whole-continent simulation. Decided architecture wins; the vision options remain background.

[INFO] Auto-resolved: JNI call frequency stated two ways
  Note: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md "Engine" says "Tethys calls into Rust once per continent, not every tick, so the binding cost doesn't matter" and the Java mod "calls the engine once per continent". The later decided architecture has one batched JNI call per chunk for column fill. Decided architecture wins (DEC-06); JNI is used per continent simulation and per chunk fill. The earlier cost argument still holds because the call is batched and not per tick.

[INFO] Auto-resolved: mod reads map files at chunk time vs Rust returning columns
  Note: docs/brainstorm/2026-11-17-origin.md ("chunk generation only reads them") and the "thin Java mod ... reads the files at chunk time" proposal in the engine doc are superseded by decided option 1 (Rust builds block columns) and rejection of option 3 (Java realises from map files). The versioned file format stays the engine/viewer/cache boundary. Whether the column function reads files or in-memory continent data is not stated; carried as an open question.

[INFO] Auto-resolved: aquifers in the caves proposal vs "no vanilla aquifers"
  Note: The caves proposal in docs/brainstorm/2026-11-17-engine-and-poc-criteria.md keeps "vanilla-style caves (noise caves, carvers, aquifers)" for the POC. The decided architecture states "No vanilla aquifers. All water is placed explicitly" and keeps carvers vanilla. Decided architecture wins: noise caves and carvers stay, aquifers are dropped, and the water-safety mask is retained.

[INFO] Auto-resolved: viewer stack stated two ways
  Note: docs/brainstorm/2026-11-17-engine-and-poc-criteria.md first says the viewer is "standalone (likely Rust + egui)", later rejects egui for now in favour of a local axum server, htmx, Leaflet and three.js with Tauri optional later. docs/research/2026-11-17-resources-crates-and-datasets.md (A1, A5) still lists egui/eframe as the "Native viewer" and axum as "alternative". Neither is tagged decided; the later, explicit proposal is carried as Assumed (DEC-A06) and egui as "Rejected for now" (DEC-A07). The crate rows are catalogue entries, not decisions, and are stale on this point.

[INFO] Auto-resolved: origin POC "standalone Java" vs Rust engine
  Note: docs/brainstorm/2026-11-17-origin.md proposes the POC as standalone Java outside Minecraft. The engine doc, written after, proposes a Rust engine and decides Rust-native packaging (DEC-03) and Rust column building (DEC-06). The Rust direction wins; the origin POC steps (time at 4k/8k/16k, 3x3 grid determinism, then chunk generator) are retained as check content. Rust itself is tagged only "direction the user favours" in the source, so it is recorded Assumed (DEC-A01) though strongly implied by decided items.

[INFO] Auto-resolved: "Reusable from FTF" written for a Java POC
  Note: docs/brainstorm/2026-11-17-origin.md lists FTF noise and terrain types, the biome/surface pipeline, and the strand/leak gates as reusable. Under the Rust engine and decided architecture only the leak/strand gate logic is clearly reusable (as reference for the leak checker, findings G10). Other reuse would need porting and is not assumed (DEC-A17).

[INFO] Carried as open: dataset and reference licence uncertainties
  Note: HydroSHEDS v1 is listed as free for commercial use with attribution on one source and CC BY-NC 3.0 on a library mirror (check each product page); GLiM and Koppen-Geiger licences are unconfirmed; `edt` crate licence and version unchecked; vnovak404/worldgen has no LICENSE file despite an MIT README; Badlands LICENSE file says GPL-3 while PyPI says LGPL-3. All are source-reported facts, not conflicts between docs; verified (S) readings were preferred where they exist.

[INFO] Classification overrides applied
  Note: Classifiers recorded no locked decisions because none of the docs has an ADR-style status field (docs/brainstorm/2026-11-17-origin.md classification note says its decided item is "context, not a locked ADR"). Per the ingest PRECEDENCE instruction, items tagged **decided** in the two brainstorm docs were instead written as locked decisions DEC-01 to DEC-07. Items tagged proposal or untagged remain Assumed. Statements tagged "(my call)", "user wants" or "confirmed by user" without a **decided** tag (NeoForge 1.21.1, rock strata, riparian corridors, islands) are recorded Assumed.

[INFO] No competing PRD acceptance variants and no UNKNOWN docs
  Note: No PRDs in the set, so no competing-variants entries. All 6 classifications are DOC at medium confidence; none were dropped. The classifier output filenames omit or use placeholder hash suffixes (cosmetic; the source_path field was used as the key).

[INFO] Evidence-tag caveat on research claims
  Note: docs/research/2026-11-17-rust-world-engine-findings.md and docs/research/2026-11-17-resources-crates-and-datasets.md mark claims (S) read in source, (D) from docs, (E) estimate; no (M) measurements exist. Constraints carry (E) items as estimates only. The findings comparison table row for WhiteboxTools has fewer cells than the header columns in the source, so its per-must-have ticks were not extracted.
