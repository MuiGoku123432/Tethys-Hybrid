# Phase 2: Native Bridge and First Chunks - Discussion Log (Assumptions Mode)

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions captured in CONTEXT.md — this log preserves the analysis.

**Date:** 2026-11-21
**Phase:** 02-native-bridge-and-first-chunks
**Mode:** assumptions
**Areas analyzed:** Layout/packaging/CI, Column function and vertical mapping, Data residency and JNI boundary, NeoForge integration and BIO-01

## Assumptions Presented

### Layout, packaging and CI
| Assumption | Confidence | Evidence |
|------------|-----------|----------|
| `tethys-mod/` plus `tethys-jni` crate (engine + jni only) | Confident | 01-CONTEXT.md D-01, 01.1-CONTEXT.md D-03, DEC-P11-02 |
| Sable-style LZ4 zip, lazy extract + System.load on logical server | Likely | Sable 2.0.6 jar inspection (`Rapier3D`, `sable_rapier_binaries.zip.l4z`) |
| One pinned Docker image, zigbuild + xwin, panic=unwind | Likely | brainstorm engine-and-poc-criteria.md, rust-toolchain.toml, tethys-engine/Cargo.toml |
| ENG-08 via native-runner matrix + blake3 manifest diff | Likely | determinism.rs hash_tree/compare_trees, 01.2-VERIFICATION.md timing |

### Column function and vertical mapping
| Assumption | Confidence | Evidence |
|------------|-----------|----------|
| Column fn in tethys-engine, outside-domain = abyss ocean | Confident | continent.rs, crust.rs ABYSS_DEPTH_M, DEC-P11-02 |
| Bilinear over relief/height | Likely | tethys-render/src/profile.rs bilinear, grid.rs upsample_bspline |
| ColumnSettings per world (7 m/block, sea y 64) outside cache key | Likely | DEC-P12-03, profile.rs:15, params.rs Overrides |
| Sea-floor handling with min_y | Unclear | crust.rs:52 (5500 m → 786 blocks at 7 m/block), FTF preset min_y -256 |
| Minimal u8 materials, no strata, carvers off | Likely | DEC-06, Phase 5 scope |

### Data residency and JNI boundary
| Assumption | Confidence | Evidence |
|------------|-----------|----------|
| Simulate on first need via generate(through relief) into world save | Likely | pipeline.rs, measured 8k 1.6 s / 16k 4.1 s cold |
| One handle per world, per-continent once-init cache, batched fillChunk | Likely | DEC-A02, pipeline.rs EngineError |
| catch_unwind on every entry + panic self-test entry | Likely | PKG-02, success criterion 3 |
| Custom spawn on continent (0,0) | Confident | continent.rs:52-58, :121; FTF MixinSpawnFinder |

### NeoForge integration and BIO-01
| Assumption | Confidence | Evidence |
|------------|-----------|----------|
| Custom ChunkGenerator + world preset in `normal` tag, no overworld replacement | Likely | FTF world_preset JSON, DEC-D01 |
| BIO-01 spike with throwaway stub climate into overworld-preset multi_noise | Likely (outcome Unclear) | stages.rs PIPELINE (no climate), INGEST-CONFLICTS.md, FTF MixinClimateSampler |

## Corrections Made

No corrections. All assumptions were confirmed. Two open points were resolved by the user:

### Sea floor (was Unclear)
- **User choice:** Clamp, min_y -64, height 1088 (Recommended option). The slope and abyss clamp flat about 128 blocks below sea.

### macOS natives
- **User choice:** Try Docker first. If the macOS link or signing fails, fall back to GitHub macOS runners and record the deviation against PKG-01.

## External Research

Not run at discuss time. The analyzer's open technical questions (jni API, zigbuild macOS signing, xwin licence, ModDevGradle, TerraBlender hook, runner availability, Sable CI recipe) are listed in CONTEXT.md `<specifics>` for the plan-phase researcher. None of them changed a user decision.
