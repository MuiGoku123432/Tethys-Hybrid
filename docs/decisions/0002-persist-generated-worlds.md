# A world owns its validated generated terrain

**Owner decision.** Generate once, validate, then store the authoritative result. Different machines may produce different fresh worlds from the same seed. Every supported reader of an existing world must recover its published topology, physical fields and playable geometry. Runtime upgrades must preserve the interpretation of the stored representation.

The old whole-world pin and byte-identical replay contract made unsupported numerical and inference backends a save-compatibility issue. Persist the output, boundary contracts and dependency provenance. Cache eviction affects cost. Discarding authority is data loss. [Storage and sampling](../STORAGE_AND_SAMPLING.md)
