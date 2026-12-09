# Spike Manifest

## Ideas

### dh-rust-lod
Feed Distant Horizons far-terrain LODs directly from the Rust engine's column data
(`TethysWorld.fillChunk` / `columnAt` over JNI) through DH's world-generator override API, so far
LODs do not go through Minecraft's chunk generation. Pulls DEC-D01 forward as a spike only; LOD
support stays deferred until a phase takes it on.

**Requirements:**

- Distant Horizons only; Voxy has no supported ingest API on NeoForge 1.21.1.
- Use the `API_DATA_SOURCES` / `generateLod` path (DH API 4.0.0 or newer; the pack's DH 3.3.2 has it).
- Data-point Y must be relative to the level's min build height.
- Features come from DH's regular features path (no structures), applied after the Rust terrain; the user accepted that on 2026-11-22.

**Built (2026-11-23):** the hybrid became the optional add-on mod `tethys_dh` in
`tethys-mod/src/dh`, at the user's request. `build.gradle` now compiles that, not the spike sources,
so the "How to Run" commands in 001 and 002 start the add-on (`-Ptethys.dhMode=hybrid|terrain|off`;
the spike's `vanilla`, `dhMaxDetail` and `dhYRelative` switches are gone). The spike sources stay as
the record of what was run.

## Spikes

| # | Idea | Name | Type | Validates | Verdict | Tags |
|---|------|------|------|-----------|---------|------|
| 001 | dh-rust-lod | dh-rust-lod | standard | Given DH 3.3.3 and Tethys on NeoForge 1.21.1, when an override fills DH data sources from the Rust column function, then DH stores them without vanilla chunk generation, faster than its default path | PARTIAL | distant-horizons, lod, jni, neoforge, DEC-D01 |
| 002 | dh-rust-lod | dh-hybrid-features | standard | Given the 001 override, when Rust tiles are flagged for regeneration and repeat requests go to DH's own generator, then terrain appears from Rust first and DH's features pass replaces it afterwards, nearest first | PARTIAL | distant-horizons, lod, hybrid, features, internal-api, DEC-D01 |
| 003 | sr-interface | sr-interface | standard | Given Streams Reflowing 2.17.5 and a synthetic Y-junction sampler, when SR plans through its public interfaces, then the viewer can show the same channels the game builds (DEC-P25-24); plus SR compatibility findings (DEC-P25-30) | LATER | streams-reflowing, rivers, third-party, compatibility, DEC-P25-24, DEC-P25-30 |
