//! Tethys core: the first contract reader.
//!
//! Opens a versioned fixture, verifies each payload digest before decoding it, and answers
//! batched surface and volume queries from a pinned, immutable snapshot. The semantics follow
//! `docs/STORAGE_AND_SAMPLING.md`. A read never starts a simulation.

mod fixture;
mod playable;
mod sample;

pub use fixture::{Basin, BlockMapping, Checkpoint, Fixture, Grid, OpenError, SCHEMA_V1, Snapshot};
pub use playable::{PlayableReport, Violation, validate_playable};
pub use sample::{
    BlockBox, Column, Description, FieldValue, Occupancy, ReadError, Span, SpanBatch, SurfaceBatch,
    SurfaceCell, XzWindow,
};
