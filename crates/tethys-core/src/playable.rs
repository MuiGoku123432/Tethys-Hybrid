//! Playable-channel validation.
//!
//! A reader reproduces whatever a snapshot stores. This check decides whether the stored river
//! can be played: every flowing cell must hand its water to the next cell through a shared block
//! face, never across a diagonal gap, and the chain must end at a named outlet.

use serde::Serialize;

use crate::fixture::Snapshot;
use crate::sample::{FieldValue, Occupancy};

/// One reason a snapshot's water cannot be accepted as a playable channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Violation {
    /// The receiver is outside the snapshot's grid.
    ReceiverOutsideDomain {
        /// The flowing cell, as `[x, z]`.
        from: [i64; 2],
        /// Its receiver, as `[x, z]`.
        to: [i64; 2],
    },
    /// The receiver is not one of the four cells sharing a side with this cell.
    ReceiverNotAdjacent {
        /// The flowing cell, as `[x, z]`.
        from: [i64; 2],
        /// Its receiver, as `[x, z]`.
        to: [i64; 2],
    },
    /// The receiver holds no water.
    ReceiverDry {
        /// The flowing cell, as `[x, z]`.
        from: [i64; 2],
        /// Its receiver, as `[x, z]`.
        to: [i64; 2],
    },
    /// The water surface rises in the direction of flow.
    WaterClimbs {
        /// The flowing cell, as `[x, z]`.
        from: [i64; 2],
        /// Its receiver, as `[x, z]`.
        to: [i64; 2],
    },
    /// No fluid block of this cell shares a face with a fluid block of its receiver. The two
    /// water columns touch only along an edge, so the river is broken in play.
    NotFaceConnected {
        /// The flowing cell, as `[x, z]`.
        from: [i64; 2],
        /// Its receiver, as `[x, z]`.
        to: [i64; 2],
        /// The cell's fluid blocks, as `[lo, hi)`; `[0, 0]` if it has none.
        from_fluid_y: [i64; 2],
        /// The receiver's fluid blocks, as `[lo, hi)`; `[0, 0]` if it has none.
        to_fluid_y: [i64; 2],
    },
    /// Following receivers from this cell never reaches a named outlet.
    NoOutlet {
        /// The flowing cell, as `[x, z]`.
        from: [i64; 2],
    },
}

/// The verdict on one snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlayableReport {
    /// The fixture that was checked.
    pub fixture: String,
    /// The checkpoint that was checked.
    pub checkpoint: String,
    /// True when no violation was found.
    pub playable: bool,
    /// Flowing cells examined: wet cells that have a receiver.
    pub flowing_cells: usize,
    /// Every violation found, in grid order.
    pub violations: Vec<Violation>,
}

/// The `[lo, hi)` range of fluid blocks in a column, if it holds any.
fn fluid_range(snapshot: &Snapshot, x: i64, z: i64) -> Option<[i64; 2]> {
    let map = &snapshot.shared.mapping;
    let mut range: Option<[i64; 2]> = None;
    for y in map.min_y..map.max_y_exclusive {
        if snapshot.occupancy_at(x, y, z) == Occupancy::Fluid {
            range = Some(match range {
                None => [y, y + 1],
                Some([lo, _]) => [lo, y + 1],
            });
        }
    }
    range
}

/// Check every flowing cell of a snapshot. Still water with no receiver, such as a lake below
/// its spill level, is not a channel and is not examined.
pub fn validate_playable(snapshot: &Snapshot) -> PlayableReport {
    let grid = &snapshot.shared.grid;
    let mut violations = Vec::new();
    let mut flowing_cells = 0;
    for z in grid.xz_min[1]..grid.xz_max_exclusive[1] {
        for x in grid.xz_min[0]..grid.xz_max_exclusive[0] {
            let i = grid.index(x, z);
            let Some(top) = snapshot.data.water_top_m[i] else {
                continue;
            };
            let receiver = snapshot.receiver(x, z);
            if receiver == FieldValue::Absent {
                continue;
            }
            flowing_cells += 1;
            let from = [x, z];
            if snapshot.outlet(x, z).is_none() {
                violations.push(Violation::NoOutlet { from });
            }
            let FieldValue::Cell { x: nx, z: nz } = receiver else {
                continue;
            };
            let to = [nx, nz];
            if !grid.contains(nx, nz) {
                violations.push(Violation::ReceiverOutsideDomain { from, to });
                continue;
            }
            if (nx - x).abs() + (nz - z).abs() != 1 {
                violations.push(Violation::ReceiverNotAdjacent { from, to });
                continue;
            }
            let Some(next_top) = snapshot.data.water_top_m[grid.index(nx, nz)] else {
                violations.push(Violation::ReceiverDry { from, to });
                continue;
            };
            if next_top > top {
                violations.push(Violation::WaterClimbs { from, to });
            }
            // Fluid in a v1 column is one contiguous run, so two columns share a face exactly
            // when their fluid ranges overlap.
            match (fluid_range(snapshot, x, z), fluid_range(snapshot, nx, nz)) {
                (Some(a), Some(b)) if a[0] < b[1] && b[0] < a[1] => {}
                (a, b) => violations.push(Violation::NotFaceConnected {
                    from,
                    to,
                    from_fluid_y: a.unwrap_or([0, 0]),
                    to_fluid_y: b.unwrap_or([0, 0]),
                }),
            }
        }
    }
    PlayableReport {
        fixture: snapshot.shared.fixture_id.clone(),
        checkpoint: snapshot.checkpoint.id.clone(),
        playable: violations.is_empty(),
        flowing_cells,
        violations,
    }
}
