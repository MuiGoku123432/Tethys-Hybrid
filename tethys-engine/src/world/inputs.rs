//! What the region pass reads of the world history, kept apart from the
//! history so a saved world reopens without running it again.
//!
//! The region pass reads 14 coarse fields (three codes and eleven continuous
//! fields) and the island edifices. [`RegionInputs`] holds exactly those, built
//! from a history ([`RegionInputs::from_history`]) or read back from the
//! `history` sidecar ([`RegionInputs::from_sidecar`]). The sidecar is written
//! only by the game session. It stays out of the broad files' sidecar list so
//! the region keys, the world manifest and the per-tile bytes do not move.

use crate::pipeline::{BroadSpec, Sidecar, WorldSpec};
use crate::stages::broad::edifices;
use crate::stages::crust::Edifice;
use crate::stages::tectonics::history::WorldHistory;
use crate::world::cut::Crop;

/// Name of the world sidecar holding the region pass's history inputs.
pub const HISTORY_SIDECAR: &str = "history";

/// Layout of the history sidecar's payload. A different value is never
/// trusted: the world is recreated and the sidecar written again.
const HISTORY_LAYOUT_VERSION: u32 = 1;

/// Bytes per cell of the 14 coarse arrays: crust type 1, event id 2, orogeny
/// type 1, then eleven f64.
const BYTES_PER_CELL: usize = 1 + 2 + 1 + 11 * 8;
/// Bytes of an edifice: four f64.
const EDIFICE_BYTES: usize = 4 * 8;
/// Bytes before the first array: layout version u32 and `n` u64.
const HEAD_BYTES: usize = 4 + 8;

/// The history fields the region pass reads, over the `n` x `n` coarse grid of
/// the wrapped domain, and the island edifices in the playable frame.
#[derive(Debug, Clone, PartialEq)]
pub struct RegionInputs {
    /// Coarse cells along the domain's side.
    pub n: usize,
    pub(crate) crust_type: Vec<u8>,
    pub(crate) event_id: Vec<u16>,
    pub(crate) orogeny_type: Vec<u8>,
    pub(crate) fold_dir: Vec<f64>,
    pub(crate) orogeny_age: Vec<f64>,
    pub(crate) wedge_position: Vec<f64>,
    pub(crate) deform_age: Vec<f64>,
    pub(crate) strain: Vec<f64>,
    pub(crate) closing_rate: Vec<f64>,
    pub(crate) shear_rate: Vec<f64>,
    pub(crate) plate_edge_dist: Vec<f64>,
    pub(crate) cover_thickness: Vec<f64>,
    pub(crate) belt_pos: Vec<f64>,
    pub(crate) belt_fill: Vec<f64>,
    /// In history list order: drawing is order-sensitive.
    pub(crate) edifices: Vec<Edifice>,
}

impl RegionInputs {
    /// The inputs of `h`, with the edifices placed through `crop` and kept if
    /// they reach the broad grid of `broad`.
    pub fn from_history(
        world: &WorldSpec,
        h: &WorldHistory,
        crop: &Crop,
        broad: &BroadSpec,
    ) -> RegionInputs {
        let hi = broad.origin + i64::from(broad.cells) * broad.cell_blocks;
        let p = &h.present;
        RegionInputs {
            n: h.n,
            crust_type: h.crust_type.clone(),
            event_id: p.event_id.clone(),
            orogeny_type: p.orogeny_type.clone(),
            fold_dir: p.fold_dir.clone(),
            orogeny_age: p.orogeny_age.clone(),
            wedge_position: p.wedge_position.clone(),
            deform_age: p.deform_age.clone(),
            strain: p.strain.clone(),
            closing_rate: p.closing_rate.clone(),
            shear_rate: p.shear_rate.clone(),
            plate_edge_dist: p.plate_edge_dist.clone(),
            cover_thickness: p.cover_thickness.clone(),
            belt_pos: p.belt_pos.clone(),
            belt_fill: p.belt_fill.clone(),
            edifices: edifices(world, h, crop, (broad.origin as f64, hi as f64)),
        }
    }

    /// The continuous fields, in sidecar order.
    fn floats(&self) -> [&Vec<f64>; 11] {
        [
            &self.fold_dir,
            &self.orogeny_age,
            &self.wedge_position,
            &self.deform_age,
            &self.strain,
            &self.closing_rate,
            &self.shear_rate,
            &self.plate_edge_dist,
            &self.cover_thickness,
            &self.belt_pos,
            &self.belt_fill,
        ]
    }

    /// The history sidecar of the world keyed `key`. Payload, little-endian:
    /// layout version u32, `n` u64, crust type (u8), event id (u16), orogeny
    /// type (u8), then eleven f64 fields (`fold_dir`, `orogeny_age`,
    /// `wedge_position`, `deform_age`, `strain`, `closing_rate`, `shear_rate`,
    /// `plate_edge_dist`, `cover_thickness`, `belt_pos`, `belt_fill`) each of
    /// `n * n` cells, the edifice count u32, and four f64 per edifice (`x_m`,
    /// `z_m`, `radius_m`, `summit_m`).
    pub fn sidecar(&self, key: [u8; 32]) -> Sidecar {
        let cells = self.n * self.n;
        let mut payload = Vec::with_capacity(
            HEAD_BYTES + cells * BYTES_PER_CELL + 4 + self.edifices.len() * EDIFICE_BYTES,
        );
        payload.extend_from_slice(&HISTORY_LAYOUT_VERSION.to_le_bytes());
        payload.extend_from_slice(&(self.n as u64).to_le_bytes());
        payload.extend_from_slice(&self.crust_type);
        payload.extend(self.event_id.iter().flat_map(|v| v.to_le_bytes()));
        payload.extend_from_slice(&self.orogeny_type);
        for field in self.floats() {
            payload.extend(field.iter().flat_map(|v| v.to_le_bytes()));
        }
        payload.extend_from_slice(&(self.edifices.len() as u32).to_le_bytes());
        for e in &self.edifices {
            for v in [e.x_m, e.z_m, e.radius_m, e.summit_m] {
                payload.extend_from_slice(&v.to_le_bytes());
            }
        }
        Sidecar {
            name: HISTORY_SIDECAR.to_owned(),
            key,
            payload,
        }
    }

    /// Reads the inputs back from their sidecar, for the world keyed `key`.
    ///
    /// # Errors
    ///
    /// The reason, when the sidecar is not the history sidecar of this world, has
    /// another layout version, or its payload is not exactly the size its
    /// header and edifice count give. No partial data is ever returned.
    pub fn from_sidecar(sidecar: &Sidecar, key: &[u8; 32]) -> Result<RegionInputs, String> {
        if sidecar.name != HISTORY_SIDECAR {
            return Err(format!("sidecar {:?} is not the history", sidecar.name));
        }
        if sidecar.key != *key {
            return Err("history sidecar belongs to another world key".to_owned());
        }
        let p = &sidecar.payload;
        let head = p
            .get(..HEAD_BYTES)
            .ok_or("history sidecar is shorter than its header")?;
        let version = u32::from_le_bytes(head[..4].try_into().unwrap_or_default());
        if version != HISTORY_LAYOUT_VERSION {
            return Err(format!(
                "history sidecar has layout version {version}, this engine reads {HISTORY_LAYOUT_VERSION}"
            ));
        }
        let n = u64::from_le_bytes(head[4..].try_into().unwrap_or_default());
        let cells = usize::try_from(n)
            .ok()
            .and_then(|n| n.checked_mul(n))
            .ok_or("history sidecar grid size overflows")?;
        let arrays_end = cells
            .checked_mul(BYTES_PER_CELL)
            .and_then(|b| b.checked_add(HEAD_BYTES))
            .ok_or("history sidecar grid size overflows")?;
        let count_end = arrays_end
            .checked_add(4)
            .ok_or("history sidecar grid size overflows")?;
        let count = p
            .get(arrays_end..count_end)
            .ok_or("history sidecar is shorter than its arrays")?;
        let count = u32::from_le_bytes(count.try_into().unwrap_or_default()) as usize;
        let want = count
            .checked_mul(EDIFICE_BYTES)
            .and_then(|b| b.checked_add(count_end))
            .ok_or("history sidecar edifice count overflows")?;
        if p.len() != want {
            return Err(format!(
                "history sidecar holds {} bytes, its header says {want}",
                p.len()
            ));
        }

        let mut at = HEAD_BYTES;
        let mut take = |len: usize| {
            let part = &p[at..at + len];
            at += len;
            part
        };
        let crust_type = take(cells).to_vec();
        let event_id = take(cells * 2)
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        let orogeny_type = take(cells).to_vec();
        let mut float = || -> Vec<f64> {
            take(cells * 8)
                .as_chunks::<8>()
                .0
                .iter()
                .map(|b| f64::from_le_bytes(*b))
                .collect()
        };
        let (fold_dir, orogeny_age, wedge_position, deform_age) =
            (float(), float(), float(), float());
        let (strain, closing_rate, shear_rate, plate_edge_dist) =
            (float(), float(), float(), float());
        let (cover_thickness, belt_pos, belt_fill) = (float(), float(), float());
        let edifices = p[count_end..]
            .as_chunks::<EDIFICE_BYTES>()
            .0
            .iter()
            .map(|b| {
                let v = |k: usize| {
                    f64::from_le_bytes(b[8 * k..8 * k + 8].try_into().unwrap_or_default())
                };
                Edifice {
                    x_m: v(0),
                    z_m: v(1),
                    radius_m: v(2),
                    summit_m: v(3),
                }
            })
            .collect();
        Ok(RegionInputs {
            n: n as usize,
            crust_type,
            event_id,
            orogeny_type,
            fold_dir,
            orogeny_age,
            wedge_position,
            deform_age,
            strain,
            closing_rate,
            shear_rate,
            plate_edge_dist,
            cover_thickness,
            belt_pos,
            belt_fill,
            edifices,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Inputs over a 3 x 3 grid where every array holds distinct values.
    fn synthetic() -> RegionInputs {
        let cells = 9;
        let f = |salt: f64| {
            (0..cells)
                .map(|i| salt + i as f64 * 0.37)
                .collect::<Vec<f64>>()
        };
        RegionInputs {
            n: 3,
            crust_type: (0..cells as u8).collect(),
            event_id: (0..cells as u16).map(|i| 300 * i + 7).collect(),
            orogeny_type: (0..cells as u8).map(|i| i % 7).collect(),
            fold_dir: f(1.0),
            orogeny_age: f(2.0),
            wedge_position: f(3.0),
            deform_age: f(4.0),
            strain: f(5.0),
            closing_rate: f(6.0),
            shear_rate: f(-7.0),
            plate_edge_dist: f(8.0),
            cover_thickness: f(9.0),
            belt_pos: f(10.0),
            belt_fill: f(11.0),
            edifices: vec![
                Edifice {
                    x_m: 1.5,
                    z_m: -2.5,
                    radius_m: 30_000.0,
                    summit_m: 1200.25,
                },
                Edifice {
                    x_m: 9e6,
                    z_m: 1e-3,
                    radius_m: 12.0,
                    summit_m: -40.0,
                },
            ],
        }
    }

    const KEY: [u8; 32] = [7; 32];

    #[test]
    fn inputs_round_trip_through_their_sidecar_bit_for_bit() {
        let inputs = synthetic();
        let sidecar = inputs.sidecar(KEY);
        assert_eq!(sidecar.name, HISTORY_SIDECAR);
        let back = RegionInputs::from_sidecar(&sidecar, &KEY).expect("reads back");
        assert_eq!(back, inputs);
        assert_eq!(back.sidecar(KEY).payload, sidecar.payload);
    }

    #[test]
    fn a_sidecar_that_is_not_this_worlds_current_layout_is_refused_by_name() {
        let good = synthetic().sidecar(KEY);
        let refused = |sidecar: &Sidecar, key: &[u8; 32]| {
            RegionInputs::from_sidecar(sidecar, key).expect_err("must be refused")
        };

        assert!(refused(&good, &[8; 32]).contains("another world"));

        let mut other_name = good.clone();
        other_name.name = "crop".to_owned();
        assert!(refused(&other_name, &KEY).contains("not the history"));

        let mut other_layout = good.clone();
        other_layout.payload[0] = 2;
        assert!(refused(&other_layout, &KEY).contains("layout version 2"));

        let mut short = good.clone();
        short.payload.pop();
        assert!(refused(&short, &KEY).contains("bytes"));

        let mut long = good.clone();
        long.payload.push(0);
        assert!(refused(&long, &KEY).contains("bytes"));

        let mut empty = good.clone();
        empty.payload.truncate(5);
        assert!(refused(&empty, &KEY).contains("shorter than its header"));

        // A grid size whose arrays cannot fit is refused, not allocated.
        let mut huge = good;
        huge.payload[4..12].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(refused(&huge, &KEY).contains("overflows"));
    }
}
