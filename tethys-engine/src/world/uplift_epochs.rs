//! The uplift the broad pass computes, kept on the world path (plan 02.7-01,
//! KINEMATIC-REPLAN 7.2 plan 1 and 7.4 Q6): `uplift_rate` (m/Myr),
//! `erodibility` and `fabric` (`stages::uplift`) over the whole broad grid,
//! apron included, in a format with room for `EPOCH_SLOTS` epochs.
//!
//! Only the active epoch (slot 0, the last `ACTIVE_EPOCH_MYR` ending at the
//! present) is filled now, with the present-day rule's three fields. A later
//! plan fills the older slots from the history's deformation ages: each slot
//! is a rate with a start and an end before the present, and the erosion
//! preview applies only the part of each that overlaps its interval
//! (DEC-P25-09). Unfilled slots carry their span and no data, so the format
//! does not change when they are filled.
//!
//! The sidecar is written beside the broad tiles only for worlds whose
//! `history` section is not legacy (`BroadParams::keep_uplift`), and it stays
//! out of the broad files' sidecar list: the world key, the region keys, the
//! world manifest and every legacy and kinematic world's files do not move.

use crate::pipeline::{BroadSpec, Sidecar};

/// Name of the world sidecar holding the kept uplift fields.
pub const UPLIFT_SIDECAR: &str = "uplift_epochs";

/// Layout of the payload; a different value is refused.
const UPLIFT_LAYOUT_VERSION: u32 = 1;

/// Epoch slots in every sidecar (KINEMATIC-REPLAN 7.4 Q6: 3-5 per world).
pub const EPOCH_SLOTS: usize = 5;

/// Span of the active epoch before the present, Myr: one `motion_windows`
/// window and the preview interval T (DEC-P25-09).
pub const ACTIVE_EPOCH_MYR: f32 = 10.0;

/// The fields of a filled epoch, in stored order.
pub const PLANES: [&str; 3] = ["uplift_rate", "erodibility", "fabric"];

/// Bytes before the slot table: layout version u32, cells u32, origin i64,
/// cell blocks i64, slots u32, planes u32.
const HEAD_BYTES: usize = 4 + 4 + 8 + 8 + 4 + 4;
/// Bytes of one slot entry: start f32, end f32, filled u8.
const SLOT_BYTES: usize = 4 + 4 + 1;

/// One epoch: its span in Myr before the present (`start_myr` older than
/// `end_myr`), and its fields over the broad grid when filled.
#[derive(Debug, Clone, PartialEq)]
pub struct Epoch {
    pub start_myr: f32,
    pub end_myr: f32,
    /// `uplift_rate`, `erodibility`, `fabric`, row-major over the broad grid.
    pub planes: Option<[Vec<f32>; 3]>,
}

/// The kept uplift of a world: the broad grid it covers and `EPOCH_SLOTS`
/// epochs, youngest first.
#[derive(Debug, Clone, PartialEq)]
pub struct UpliftEpochs {
    /// Cells along each side, apron included (the broad grid's).
    pub cells: u32,
    /// North-west corner on both axes, blocks.
    pub origin: i64,
    pub cell_blocks: i64,
    pub epochs: Vec<Epoch>,
}

impl UpliftEpochs {
    /// The active epoch's fields over the broad grid of `spec`; the older
    /// slots are empty, their spans the active one's successive multiples.
    pub fn active(spec: &BroadSpec, planes: [Vec<f32>; 3]) -> UpliftEpochs {
        let epochs = (0..EPOCH_SLOTS)
            .map(|slot| Epoch {
                start_myr: ACTIVE_EPOCH_MYR * (slot + 1) as f32,
                end_myr: ACTIVE_EPOCH_MYR * slot as f32,
                planes: None,
            })
            .collect::<Vec<_>>();
        let mut kept = UpliftEpochs {
            cells: spec.cells,
            origin: spec.origin,
            cell_blocks: spec.cell_blocks,
            epochs,
        };
        kept.epochs[0].planes = Some(planes);
        kept
    }

    /// The active epoch's fields.
    pub fn present(&self) -> Option<&[Vec<f32>; 3]> {
        self.epochs.first().and_then(|e| e.planes.as_ref())
    }

    /// The sidecar of the world keyed `key`. Payload, little-endian: the
    /// layout version u32, cells u32, origin i64, cell blocks i64, slots u32
    /// and planes u32; per slot its start and end f32 (Myr before the
    /// present) and a filled flag u8; then for each filled slot in slot
    /// order its `PLANES`, each `cells * cells` f32.
    pub fn sidecar(&self, key: [u8; 32]) -> Sidecar {
        let grid = (self.cells as usize).pow(2);
        let filled = self.epochs.iter().filter(|e| e.planes.is_some()).count();
        let mut payload = Vec::with_capacity(
            HEAD_BYTES + self.epochs.len() * SLOT_BYTES + filled * PLANES.len() * grid * 4,
        );
        payload.extend_from_slice(&UPLIFT_LAYOUT_VERSION.to_le_bytes());
        payload.extend_from_slice(&self.cells.to_le_bytes());
        payload.extend_from_slice(&self.origin.to_le_bytes());
        payload.extend_from_slice(&self.cell_blocks.to_le_bytes());
        payload.extend_from_slice(&(self.epochs.len() as u32).to_le_bytes());
        payload.extend_from_slice(&(PLANES.len() as u32).to_le_bytes());
        for e in &self.epochs {
            payload.extend_from_slice(&e.start_myr.to_le_bytes());
            payload.extend_from_slice(&e.end_myr.to_le_bytes());
            payload.push(u8::from(e.planes.is_some()));
        }
        for planes in self.epochs.iter().filter_map(|e| e.planes.as_ref()) {
            for plane in planes {
                payload.extend(plane.iter().flat_map(|v| v.to_le_bytes()));
            }
        }
        Sidecar {
            name: UPLIFT_SIDECAR.to_owned(),
            key,
            payload,
        }
    }

    /// Reads the kept uplift back from its sidecar, for the world keyed
    /// `key`.
    ///
    /// # Errors
    ///
    /// The reason, when the sidecar is not this world's uplift sidecar, has
    /// another layout or plane count, or is not exactly the size its header
    /// gives. No partial data is ever returned.
    pub fn from_sidecar(sidecar: &Sidecar, key: &[u8; 32]) -> Result<UpliftEpochs, String> {
        if sidecar.name != UPLIFT_SIDECAR {
            return Err(format!("sidecar {:?} is not the uplift", sidecar.name));
        }
        if sidecar.key != *key {
            return Err("uplift sidecar belongs to another world key".to_owned());
        }
        let p = &sidecar.payload;
        let head = p
            .get(..HEAD_BYTES)
            .ok_or("uplift sidecar is shorter than its header")?;
        let u32_at =
            |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().unwrap_or_default());
        let i64_at =
            |at: usize| i64::from_le_bytes(head[at..at + 8].try_into().unwrap_or_default());
        let version = u32_at(0);
        if version != UPLIFT_LAYOUT_VERSION {
            return Err(format!(
                "uplift sidecar has layout version {version}, this engine reads {UPLIFT_LAYOUT_VERSION}"
            ));
        }
        let (cells, origin, cell_blocks) = (u32_at(4), i64_at(8), i64_at(16));
        let (slots, planes) = (u32_at(24) as usize, u32_at(28) as usize);
        if planes != PLANES.len() {
            return Err(format!(
                "uplift sidecar holds {planes} planes per epoch, this engine reads {}",
                PLANES.len()
            ));
        }
        let table_end = slots
            .checked_mul(SLOT_BYTES)
            .and_then(|b| b.checked_add(HEAD_BYTES))
            .ok_or("uplift sidecar slot count overflows")?;
        let table = p
            .get(HEAD_BYTES..table_end)
            .ok_or("uplift sidecar is shorter than its slot table")?;
        let grid = (cells as usize)
            .checked_mul(cells as usize)
            .ok_or("uplift sidecar grid size overflows")?;
        let slot_info: Vec<(f32, f32, bool)> = table
            .as_chunks::<SLOT_BYTES>()
            .0
            .iter()
            .map(|b| {
                let f =
                    |at: usize| f32::from_le_bytes(b[at..at + 4].try_into().unwrap_or_default());
                (f(0), f(4), b[8] != 0)
            })
            .collect();
        let filled = slot_info.iter().filter(|s| s.2).count();
        let want = filled
            .checked_mul(PLANES.len() * 4)
            .and_then(|b| b.checked_mul(grid))
            .and_then(|b| b.checked_add(table_end))
            .ok_or("uplift sidecar grid size overflows")?;
        if p.len() != want {
            return Err(format!(
                "uplift sidecar holds {} bytes, its header says {want}",
                p.len()
            ));
        }
        let mut at = table_end;
        let mut plane = || -> Vec<f32> {
            let part = &p[at..at + grid * 4];
            at += grid * 4;
            part.as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect()
        };
        let epochs = slot_info
            .into_iter()
            .map(|(start_myr, end_myr, is_filled)| Epoch {
                start_myr,
                end_myr,
                planes: is_filled.then(|| [plane(), plane(), plane()]),
            })
            .collect();
        Ok(UpliftEpochs {
            cells,
            origin,
            cell_blocks,
            epochs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_uplift_sidecar_round_trips_with_only_the_active_epoch_filled() {
        let spec = BroadSpec {
            salt: 7,
            cell_blocks: 32,
            origin: -64,
            cells: 3,
        };
        let plane = |salt: f32| (0..9).map(|i| salt + i as f32 * 0.25).collect::<Vec<f32>>();
        let kept = UpliftEpochs::active(&spec, [plane(-12.5), plane(0.5), plane(0.0)]);
        assert_eq!(kept.epochs.len(), EPOCH_SLOTS);
        assert_eq!(
            (kept.epochs[0].start_myr, kept.epochs[0].end_myr),
            (ACTIVE_EPOCH_MYR, 0.0)
        );
        assert!(kept.epochs[1..].iter().all(|e| e.planes.is_none()));
        let key = [3u8; 32];
        let sidecar = kept.sidecar(key);
        // Header, slot table and one filled epoch of three 3 x 3 planes.
        assert_eq!(
            sidecar.payload.len(),
            HEAD_BYTES + EPOCH_SLOTS * SLOT_BYTES + 3 * 9 * 4
        );
        assert_eq!(UpliftEpochs::from_sidecar(&sidecar, &key), Ok(kept.clone()));
        assert!(UpliftEpochs::from_sidecar(&sidecar, &[4u8; 32]).is_err());
        let mut short = sidecar.clone();
        short.payload.pop();
        assert!(UpliftEpochs::from_sidecar(&short, &key).is_err());
        assert_eq!(kept.present().map(|p| p[0][1]), Some(-12.25));
    }
}
