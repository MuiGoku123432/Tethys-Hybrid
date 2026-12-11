# One world on disk, one terrain interface

**Normative for the first implementation.** A server can open generated terrain on another machine after removing every disposable cache and every trained model. A player can visit an adjacent new region later without changing a block of the first one. This is the engineering consequence of the [persistence decision](decisions/0002-persist-generated-worlds.md).

## Name the world, the work and its result separately

| Identity | Meaning |
|---|---|
| World lineage | Persistent save ID, initial seed and immutable generation specification. Two worlds made independently with the same seed can have different lineage IDs and different content. |
| Logical address | Lineage, generation-policy epoch, geological checkpoint/interval, hierarchy level, signed extent or edge/corner key and variant. Deduplicate concurrent work by this identity. Published live-world addresses stay bound. |
| Artifact digest | SHA-256 of the exact encoded bytes, with schema and representation metadata included directly or through a hashed manifest. An address becomes bound to this digest only after validation. |
| Read snapshot | Immutable root manifest pinning bindings, parent DAG, boundary versions, transform, materials, registry policy and all exact sampler inputs. A growing save can publish a later root that adds a neighbour. Existing bindings and already-written game chunks survive. |
| Experiment branch | A fork of a root with an explicit changed parameter, model or reconstruction. Rebuild affected descendants in dependency order into fresh addresses. A comparison or scrubbed checkpoint cannot retarget a live save. |

A geological checkpoint contains evolving state, graph and ledgers at one physical time. A sampling snapshot may reference a checkpoint plus higher-resolution fields accepted later. The playable world selects a checkpoint explicitly. A lake at year 0 and its downstream channel at year 1000 cannot occur in the same read. An event ID survives a reach migration via lineage records; an artifact digest changes on every changed encoding.

## Persistence and failure protocol

1. A coordinator resolves IDs, inputs, generation versions, scale and required boundary objects. Look up a committed binding first. In a transaction, claim missing work using a unique key and a renewable lease/fencing token. Shared contracts for siblings and independent regions have different keys. [Boundary ownership](WORLD_HIERARCHY.md)
2. A worker computes privately. Its manifest includes schema/reader range, engine and operator versions, params, seed and stream keys, parent and edge digests, CRS/datum/axis/spacing/quantization, field catalog and units, extent, elapsed time, model/weights digest or explicit absence, effective method, fallback reason and validation report. Write candidate data, validate checksums, topology, accounting and playable connectivity.
3. Publish artifacts and bindings atomically. For the first store, try one local SQLite database with immutable artifact blobs, snapshot roots and unique address bindings in the **same durable transaction**. Recheck dependency bindings and lease token. Only a complete root is readable. A losing writer reads the winner and discards its candidate. Concurrent commits adding distinct neighbouring addresses must rebase additions onto the latest compatible root or retry. Never replace prior bindings in a live lineage. Test the storage device assumptions at the supported durability setting. [SQLite atomic commit](https://www.sqlite.org/atomiccommit.html)
4. In a crash before commit, readers keep the old root. After commit but before acknowledgement, retry looks up the binding. An expired worker cannot publish after reassignment. Cancellation, disk-full, invalid inputs or failed fallback leave no partially visible child. A corrupt required blob yields an identified corruption error and recovery from a verified backup. Regeneration from a seed is insufficient to repair a save.
5. File-backed blobs can replace inline blobs when size measurements justify it. This needs durable write and rename, directory flush where supported, then transactional publication of references. Garbage collect only unreachable temporaries/blobs after accounting for all retained roots, open readers, staged commits and backups. Copy and restore an entire consistent root closure across machines as a test.
6. Keep versioned readers or migrate a copy and verify semantic sample equivalence before selecting it. Persist the playable representation **and** mapping semantics required to replay occupancy, fluid and material exactly. Unknown required schema/codec yields an unsupported-version error. Unknown optional diagnostic fields can be skipped. New generation must satisfy adjacent saved contracts with a compatible policy or fail explicitly. Every update path gets a world created by the previous supported release as a test input.

The authoritative set includes published field arrays, exact refinement/occupancy, checkpoints promised to the world, basin and reach graphs, boundary contracts, block/material mapping, and manifest/lineage. Model weights may be needed for new work. Reading old terrain must not require inference. Disposable data includes mesh LODs, textures, thumbnails, decoded pages and spatial indexes that can be reconstructed solely from saved authority with verified semantics. Simulation parameters and neural weights alone cannot serve as the world save. Minecraft separately owns player edits, structures, game fluids and persisted chunk state.

## Public query surface

Proposed language-neutral signatures describe behavior. Batch shapes cross Rust, the CLI and JNI without exposing simulation memory or rendering types.

```text
open_snapshot(world, root_digest, checkpoint, variant) -> Snapshot | OpenError
describe(snapshot) -> bounds, units, field catalog, transform, capabilities, provenance
sample_surface(snapshot, grid_window, spacing, fields, purpose) -> FieldBatch | ReadError
sample_volume(snapshot, half_open_block_box, fields) -> SpanBatch | ReadError
prepare(world, requested_addresses, budget) -> job with progress, cancellation, result(new_root_digest)
```

- A read never starts an implicit simulation. Exact terrain can return Pending (missing publication, with work key), OutsideDomain, UnsupportedField/Version, or CorruptArtifact. Prepare is explicit and independently scheduled. A successful job returns the new immutable root digest. A handle pinned to an older root will always give the same answer. Reopen the new root before retrying a previously pending address. A preview request may return a coarser, labelled sample with actual spacing, source digest, coverage and per-field validity. Preview is ineligible for physics, collision or permanent chunk decisions.
- Continuous coordinates use metres, x east, z south, y up from the named datum, with a separate named playable transform. Signed integer cells use half-open bounds and Euclidean floor division. In a raster with indices (i,j), sample centres at origin + ((i+.5)dx,(j+.5)dz), x fastest. No extrapolation across an unknown boundary. Field catalog identifies centring, shape, unit, range, missing mask, downsampling and precision. Never interpolate categorical lithologies, graph IDs or basin IDs as scalars.
- Ground is top of solid surface including deposits. Carry bedrock elevation, sediment thickness/mass, strata/material identity, climate, runoff and habitat fields with validity masks. Optional fields may be unavailable. Ground and water levels are independent. Return wet mask, water surface/stage, 2D downstream direction, discharge in m³/s and, when available, local velocity in m/s. A still lake has valid zero velocity. A dry cell has absent water fields. Discharge alone cannot determine velocity. Define year conversion for any rate changing units.
- A span contains x,z, integer [lo,hi) vertical range, occupancy (air/solid/fluid), material/fluid ID and available collision information. Return nonoverlapping sorted spans with complete coverage of the requested box or explicit missing-data state. This permits caves, overhangs, arches, bank undercuts, layered rock and water under a roof. The Phase 1 block convention uses a block centre test relative to stored surface and fluid bounds. Separate solid and fluid masks if an adapter supports waterlogged shapes. Final Minecraft shape or player edits may need the game registry and are outside the geological snapshot.
- A result identifies its source snapshot, actual transform and precision. Scientific meshes may smooth a sample for display. An exact voxel mesh, a pre-decoration server chunk and a CLI query at the same address must agree on occupied blocks and water, including negative coordinates and tile boundaries.

## What the first reader implements

`crates/tethys-core` opens a `tethys.fixture/1` directory and `crates/tethys-cli` builds the `tethys` probe over it (`describe`, `surface`, `volume`, `validate`; JSON on stdout; exit 1 for an unplayable channel, 2 for a typed error). The reader made these choices where this contract was silent. They are **proposals pending the owner's contract review**, not accepted semantics.

- **Occupancy.** A block is solid when its centre lies below the stored ground, and fluid when its centre lies between ground and water top. Explicit solid intervals replace the default column. This matches whole-number authored heights; fractional heights need a decision.
- **Derived `outlet`.** A surface field that follows receivers to the named outlet. It is offered whenever `receiver` is declared.
- **Fluid material.** Fluid spans report the material `fresh_water`.
- **Mapping.** Only the unit mapping is implemented: one metre per block, origin zero, vertical range within 32 bits. Any other manifest is refused as an unsupported mapping.
- **Playable channel.** A flowing cell must drain to one of its four side neighbours, that neighbour must be wet and no higher, the two water columns must share at least one block face, and the chain must reach a named outlet. Still water without a receiver is not examined.

[`tiny-fall-v1`](fixtures/tiny-fall-v1/manifest.json) is a second authored fixture: one row of four cells with ground 4, 3, 1, 1 m and water top 5, 5, 4, 2 m, so the fluid blocks are y 4, y 3–4, y 1–3 and y 1. Each cell shares a water face with the next, and the validator accepts it. `tiny-reach-v1` is rejected: three broken steps at c0 and two at c1, where the lowered bed at (-2,0) makes that cell's water two blocks tall.

## The authored fixture shipped here

[Manifest](fixtures/tiny-reach-v1/manifest.json) and its two small checkpoint payloads are the starting exchange format. It is a literal contract example, **not a computed watershed**. Each payload is immutable and hashed in the manifest. The scalar arrays have twelve cells. For this fixture only, the transform is one metre per block, integer surfaces lie on block faces, wet cells are fresh water from ground to water top, and the reach direction is +x. The depression has an authored spill threshold and one cubic metre of stored water. Receiver strings apply only to the four authored river cells. Dry-land routing, a full basin timestep, sediment, climate, habitat and velocity are intentionally unavailable. Unknown requested fields must have an explicit status. A v1 reader checks the digest before decoding. Later simulation fixtures use the same addressing, units and query semantics with additional declared fields, complete routing and history.

| Query | Expected answer |
|---|---|
| Surface at (-1,0), checkpoint c0 | Ground 3 m, water 4 m, reach brook, 1 m³/s, receiver (0,0). The reach crosses the x=0 child cut. |
| Surface at (0,0), c0 | Ground 2 m, water 3 m, same reach, next (1,0), ultimate outlet east-mouth. The stepped waterway also tests how drops connect vertically. |
| Column (-2,1), c0 over y=[-4,8) | Solid [-4,0), air [0,2), rock [2,6), air [6,8). A single top height cannot represent the lower gap. |
| Cell (0,2), either checkpoint | Ground 2 m, lake 3 m, stored volume 1 m³, below spill at 4 m. A still pool has zero discharge in this example. |
| First channel cell (-2,0) | At c0 ground 4 m, at c1 ground 3 m. Interleaving two pinned readers must give each its own values. |
| x=2, either checkpoint | Outside the authored domain. A missing climate field inside the domain yields UnsupportedField. |

The authored reach's one-block descending steps intentionally expose a diagonal fluid contact if a client simply fills between these surfaces. **It is a negative control for playable continuity.** The contract reader must reproduce it faithfully and the playable validator must reject the unbridged drops. The first implementation adds a separately versioned positive example with a certified face-connected channel/waterfall and verifies both. No published playable world may use the negative control as an accepted river.
