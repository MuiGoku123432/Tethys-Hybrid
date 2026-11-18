# Phase 1: Deterministic Engine and First Look - Discussion Log (Assumptions Mode)

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions captured in CONTEXT.md — this log preserves the analysis.

**Date:** 2026-11-18
**Phase:** 01-deterministic-engine-and-first-look
**Mode:** assumptions
**Areas analyzed:** Repo and crate layout; Map-file format, stage contract and caching; Continent placement, scale and uplift; Render core and viewer

## Assumptions Presented

### Repo and crate layout
| Assumption | Confidence | Evidence |
|------------|-----------|----------|
| Cargo workspace, `tethys-engine` lib + `tethys-cli` bin; JNI crate and mod in Phase 2 | Likely | PROJECT.md DEC-A01, licensing constraints; worldgen-reference/Cargo.toml |
| Viewer is `tethys serve` in the same binary | Likely | DEC-A15; VWR-02 |
| Edition 2024, pinned toolchain, clippy disallowed-methods for ENG-04 | Likely | ENG-04; findings G9; reference elevation.rs |

### Map-file format, stage contract and caching
| Assumption | Confidence | Evidence |
|------------|-----------|----------|
| Own minimal binary container, one file per stage, raw LE f32, no NaN | Likely | ROADMAP Phase 1 SC1; intel/constraints.md |
| Plain Rust stage trait, ordered static list, generated layers.json | Likely | ENG-02, VWR-01; iterative-delivery simplicity |
| blake3 cache key incl. stage code version; JSON params | Likely | ENG-02; VWR-02; ROADMAP SC5 |
| ENG-05 check as CLI subcommand + integration test; single-threaded | Likely | ROADMAP SC2; DEC-A15 |

### Continent placement, scale and uplift
| Assumption | Confidence | Evidence |
|------------|-----------|----------|
| k = (cellX, cellZ), one continent per cell | Unclear | DEC-01, ENG-06; k never defined in docs |
| Size = simulated domain side | Unclear | PROJECT.md scale note vs ROADMAP SC1 wording |
| 1 block = 1 m, low peaks | Unclear | ENG-03, DEC-A08; compression open in vision |
| Geometric uplift belts, no plate sim | Likely | ENG-07, ROADMAP SC5, DEC-A14, findings G7 |
| Hand-written splitmix64 + noise, libm, no rayon | Likely | determinism constraints; resources doc |

### Render core and viewer
| Assumption | Confidence | Evidence |
|------------|-----------|----------|
| Render core in CLI crate, embedded colour tables, png crate, bitmap-font legend | Likely | VWR-01, VWR-03; brainstorm viewer spec |
| axum on localhost, vendored htmx/Leaflet via include_bytes!, imageOverlay, GET + Accept negotiation | Likely | DEC-A06; VWR-02, VWR-04 |

## Corrections Made

### k encoding
- **Original assumption:** k = (cellX, cellZ) (Unclear)
- **User correction:** "not sure what K is" — delegated. Claude explained k as the continent's address and locked (cellX, cellZ).

### Continent size
- **Original assumption:** domain side (Unclear)
- **User correction:** sizing need not be strict; delegated. Locked as domain side with loose seeded 4k–16k.

### Horizontal scale
- **Original assumption:** 1 block = 1 m, low peaks
- **User correction:** make it a parameter; default compressed "so we get some good variation". Locked ~20 m/block default (10–30 m planner discretion).

### Repo layout
- **Original assumption:** workspace at repo root
- **User correction:** keep engine and CLI in a folder like `tethys-rust/` to separate from the Java project (root acceptable if cleaner). First locked as a `tethys-rust/` workspace; the user then changed their mind: crates `tethys-engine/` and `tethys-cli/` sit at the repo root with a root workspace `Cargo.toml`, and the mod goes in `tethys-mod/`.

### Uplift model
- **Original assumption:** geometric belts, no plate simulation
- **User correction:** asked "why no plate simulation?". After explanation (DEC-A14 allows simple stage algorithms; uplift layer is the replaceable contract; full sim is large and awkward on one closed continent), user chose **plate-lite**: Voronoi crustal blocks with motion vectors and convergent-boundary belts.

## External Research

Not run in discuss; the analyzer's research topics (blake3 build/pure feature, libm bit-identity, Leaflet 1.9 vs 2.x, htmx licence and header negotiation, asset licences, uplift defaults) were handed to gsd-phase-researcher via CONTEXT.md canonical refs.
