# Tethys Studio

Stand in a canyon, climb to the drainage divide, then return to the same camera before the range rose. A useful Studio answers two questions at that point. Where did the water go, and which checkpoint and model produced the stone under the player's feet?

## Product boundary

Studio explores published worlds, checkpoint snapshots and named experiment branches. Its tools can request generation and branch experiments. The engine validates and publishes every authoritative change. A missing field appears as unavailable with its reason. A coarse preview can guide a flight, while walking, section measurements, parity tests and scientific captures wait for exact data at the requested resolution. The source of truth for coordinates, sample availability, occupancy and persistence is the [shared contract](STORAGE_AND_SAMPLING.md).

Use the same camera for a terrain model and a Minecraft-style block view. The former exposes bedrock, sediment, water, flows and climate in physical units. The latter applies the fixture's versioned physical-to-block mapping and uses exact occupied spans for collision. Display the active transform and its units. Compare alternate scales from the same trail before selecting defaults. Extend water interaction to swimming and boating once the fixture supplies a traversable reach with water levels and a calibrated current. Studio traversal approximates the game until verified against a matched Minecraft recording.

## Renderer choice and experiment

Start the bake-off with a focused Rust wgpu renderer and egui controls. Existing experience with the original eframe app and CPU colour maps reduces integration risk. Its old image-based viewer supplies neither the streaming terrain renderer nor the occupancy representation needed here. wgpu exposes Metal, Vulkan and DX12 backends. The main risk is writing controller, culling, asset lifetime and capture infrastructure ourselves. Bevy supplies scheduling, scene and input machinery, including an upstream offscreen capture example. Both candidates still need the same Tethys tile selection, data and precision rules. [wgpu](https://wgpu.rs/) · [Bevy headless renderer](https://github.com/bevyengine/bevy/blob/main/examples/app/headless_renderer.rs)

Replay one fixed source and flight on each candidate, both as windowed and offscreen builds. Record engineering hours to first useful capture, clean/incremental build time, frame tails during unload/reload, upload stalls, peak host/device memory and platform-specific code. Choose Bevy if it passes the same data, headless and streaming gates and materially simplifies the maintained implementation. If both fail, keep the fixture and probe tool, identify the first failed gate and test a smaller renderer change. Godot with terrain plugins becomes worth a spike if block meshing or player interaction dominates total cost. It introduces a second host/runtime bridge and its capture path would need proving. VTK-based tools can serve cross-section exports. No engine selection follows from a weighted paper score.

## Data path

| Module | Input → result | Owns |
|---|---|---|
| Studio session | snapshot + camera + display settings → visible requests | Navigation, selected fields, named camera paths, comparison and timeline cursors |
| Tile scheduler | visible set + pinned snapshot + available bytes → ready buffers | Deduplication, cancellation, region-local priority, separate CPU/GPU budgets |
| Terrain presentation | sample batches → mesh and water buffers | Projection, scientific colour maps with unit-bearing legends, mesh skirts, optional visual smoothing |
| Graphics backend | camera-relative buffers → image | GPU resources, picking ray, shading, offscreen capture |
| Inspection interface | versioned commands → results | Same session actions for GUI, CLI and headless runs; machine-readable observations |

1. Start from a coarse tile. Split where its projected geometric error and visibility justify finer samples. Carry the parent until enough children are resident to cover its footprint. Give the near player's collision footprint priority over distant scenery. Neighbour LOD transitions must cover every shared edge. Use padded samples for normals and test stitch/morph geometry at each transition. Terrain LOD is a display choice independent of L0–L4 geological ownership. [CDLOD reference implementation](https://github.com/fstrugar/CDLOD)
2. Key each derived tile by snapshot, checkpoint, refinement variant, display transform, field or occupancy representation, level, signed coordinates and mesher version. Split data caching from GPU resource caching. Display style changes can reuse geometry. Keep the world address as an integer grid origin plus local offset. Subtract origins before converting to GPU floats, including far from the seed origin.
3. Bound outstanding requests, disk reads, retained CPU bytes and upload bytes per frame. Workers coalesce duplicate tile requests and observe cancellation at batch boundaries. A moved camera may reuse finished data by key. A stale completion must never populate an active tile slot for another revision. Log bytes, high-water marks, cancellation waste and starvation time for near tiles.
4. Surface tiles serve distant smooth relief. Near-field voxel meshes use solid and fluid occupancy, including interval gaps and overhangs where supported. Water geometry samples its own surface. Arrow direction encodes flow and its legend gives units. An unavailable current or stratum stays unavailable. Skirts, shading and interpolation affect presentation only.
5. Scrubbing selects a discrete checkpoint in elapsed geological years. Pin the whole frame to that checkpoint. Holding or coarsening a frame is preferable to mixing old geology with new water. A diff view binds two explicit revisions to a shared camera, units, colour ranges and probe location. A dependency change makes a new experiment branch, then validates descendants before publishing the branch. The previously opened world remains a valid target.

## Inspection beyond the first slice

List features by persistent reach, outlet and event IDs with a jump-to-camera action. Expose basin state, outlet and discharge when clicking a river. Sections sample a declared transect with a shared vertical datum and distinct material/water intervals. Record the source checkpoints used by each plotted point. Parameter editors should show the affected descendants and estimated job count before the user runs the experiment. The inspector can show changes in sediment flux, incision, or flow continuity beside screenshots. The [Phase 1 Studio plan](plans/PHASE_1_STUDIO.md) defines the smaller initial toolset and its acceptance path.
