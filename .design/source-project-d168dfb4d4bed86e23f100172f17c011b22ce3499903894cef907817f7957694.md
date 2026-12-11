# Track C · Explore the Living Watershed

**Outcome.** A single scripted camera path opens a watershed, descends into its canyon, switches to block occupancy, walks a measured route and jumps to the same reach before uplift. The operator can see water and sediment separately and compare the same camera under two refinements. Completion requires a published simulation checkpoint. A hand-authored input exists to unblock work on the reader.

## Inputs and dependencies

Start with the versioned [storage and sampler](../STORAGE_AND_SAMPLING.md) and the [watershed plan](PHASE_1_LIVING_WATERSHED.md). Use a tiny immutable authored fixture with a known shore, dry and wet cells, a changing checkpoint and a marked sample on each side of a tile edge. Include a negative-coordinate probe, a stepped bank and an occupancy gap. Tag this dataset as authored in the UI and capture metadata. Store expected values independently of the renderer. Track A later supplies pre-uplift, active-uplift and final snapshots of the same run. Track B can first supply a deterministic residual or identity comparison. A learned comparison requires a separately identified model output with validation results. An absent trained model appears as unavailable.

## Build sequence

| Gate | What to build | Demonstration that closes the gate |
|---|---|---|
| C0 · Reader | Load manifest, verify digests, enumerate checkpoints and fields, query exact block occupancy through L4 | Known probes including dry, lake and negative coordinates survive reopen. Corrupt or unsupported input returns a typed failure before rendering |
| C1 · Camera and backend | Run the [backend comparison](../TETHYS_STUDIO.md) with one common path and input, then select the renderer | Both candidates report coverage or a named failure on Linux, Windows and Apple Silicon. Include offscreen capture, a resize, close/reopen and a far-origin equivalent scene |
| C2 · Streaming | Draw parent while finer samples arrive. Add near block view, scientific mesh, collision and separate water | Repeated camera reversals cannot expose holes or stale tiles. Rendered voxel input bytes and collisions match L4 on both sides of each edge |
| C3 · History | Bind each frame, probe and legend to one checkpoint. Add overlay toggles, time scrub, orbit, fly and walk | Select a reach on the final snapshot. Jump backward and forward, observe the recorded change, reopen and remeasure. Inspect dry versus submerged material |
| C4 · Comparing passes | Fixed camera, field range and block transform for A/B plus signed residual view | Two sides identify source, refiner and validation state. A rejected model or missing field yields a factual diagnostic. Approved experiments can be captured headless |
| C5 · Player route | Flight → shoreline → canyon floor → walk upstream → inspect pre-uplift → return to present | Store the camera script, exact probes and capture sidecars; repeat without user input. Track A explains the observed course history and Track B publishes its accepted or rejected result |

## Script and evidence

Provide an in-process command dispatcher usable from a file or stdin by the CLI. The GUI uses the same commands for reproducible operations. A network listener is unnecessary for the first slice. Commands should expose open, list checkpoints, set checkpoint, set camera, set movement, advance fixed ticks, select mode/field, compare revisions, probe, await exact coverage with a deadline, capture and report counters. Record completion or timeout per command. Save source digest, checkpoint ID/time, camera position in the named frame, projection/FOV, block transform, tick count, viewport, field/units/colour range, model digest, visible level counts, backend/device and any provisional pixels. Agents can inspect the JSON response without interpreting an image.

One script measures an overview, a valley-mouth approach, a floor-level walk over a tile boundary, a side-by-side frame at active uplift and a return to overview. Keep one intentionally fast reversal to exercise cancelled jobs. Force a delayed child, a missing payload, and an obsolete completion during a scrub. Assert bounded queues, continued parent coverage, zero stale exact probes and a recoverable message for each injected failure. Enforce a hard deadline in automated captures and record pending tile keys when it expires.

For conformance, compare exact semantic samples between Rust CLI, post-cache Studio voxel buffers and, when available, a pre-decoration chunk dump from the dedicated server. Compare solid/fluid intervals, material IDs, block top and water top, current and outlet identity. Test plateau edge, both neighbouring chunk orientations, shore, channel and lake. Compare image baselines by backend family with a tolerance established from repeated capture. Compare stored values exactly where encoded as integers, and by the schema's tolerances for physical floats.

## Performance and creative review

Run the same path at a recorded 1080p viewport with cold and warm caches on the 4080 SUPER and M2 Max, plus a Windows run for packaging and device selection. Measure frame p50/p95/p99, time to first useful overview and exact walkable tile, peak CPU/GPU memory, asset read bytes, pending queue length and cancelled work. Repeat with output at the native display resolution. A software render can test correctness, while real hardware supplies frame timings. Accept numerical budgets after measuring C1 on the chosen path. Architectural gates already apply: bounded resident bytes, no synchronous generation on the frame loop, no drop through missing collision, no writes to the authoritative snapshot during capture.

Record travel time between shore, valley, pass and buildable ground, near/far sightlines, route blockage and the dimensions of any buildable terrace in blocks. Compare at least two scale transforms of the same physical terrain. The owner reviews paired paths to select a creative direction before a default scale is set.
