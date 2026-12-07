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
//! The planes are kept quantised (plan 02.7-05, the user 2026-12-05): the rate
//! as an i16 in steps of [`RATE_STEP_M_MYR`] (a non-zero rate keeps its sign),
//! the erodibility as a u8 in [`ERODIBILITY_STEPS_PER_OCTAVE`] steps an octave
//! round 1 (so 0.5, 1, 2 and 4 are kept exactly), the fabric as a u8 over
//! 0-1. The world in
//! memory carries the same quantised values the sidecar holds, so a world read
//! back from its files previews exactly as the one just created.
//!
//! The sidecar is written beside the broad tiles only when something asks for
//! it (`BroadParams::keep_uplift`: `tethys report --world` with
//! `--keep-uplift`, `--uplift-out` or `--preview-out`, and Phase 3), and only
//! for worlds whose `history` section is not legacy. It stays out of the broad
//! files' sidecar list: the world key, the region keys, the world manifest and
//! every legacy and kinematic world's files do not move.

use crate::pipeline::{BroadSpec, Sidecar};

/// Name of the world sidecar holding the kept uplift fields.
pub const UPLIFT_SIDECAR: &str = "uplift_epochs";

/// Layout of the payload: 2, quantised planes; 1, plan 02.7-01's f32 planes,
/// still read. Any other value is refused.
const UPLIFT_LAYOUT_VERSION: u32 = 2;
const UPLIFT_LAYOUT_F32: u32 = 1;

/// Epoch slots in every sidecar (KINEMATIC-REPLAN 7.4 Q6: 3-5 per world).
pub const EPOCH_SLOTS: usize = 5;

/// Span of the active epoch before the present, Myr: one `motion_windows`
/// window and the preview interval T (DEC-P25-09).
pub const ACTIVE_EPOCH_MYR: f32 = 10.0;

/// The fields of a filled epoch, in stored order.
pub const PLANES: [&str; 3] = ["uplift_rate", "erodibility", "fabric"];

/// Step of the stored rate, m/Myr: an i16 then spans -8,192 to 8,191.75
/// m/Myr, past the top of the active class (5,000) and the young-collision
/// residual's cap, and a quarter of a m/Myr is a fortieth of the background
/// class's floor (5 m/Myr).
pub const RATE_STEP_M_MYR: f32 = 0.25;
/// Steps of the stored erodibility per doubling: code 128 is 1, each step a
/// factor of 2^(1/32) (2.2 %), so the u8 spans 0.0625-15.6 round the classes'
/// 0.1-10 (KINEMATIC-REPLAN 7.4 Q4) and keeps every power of two exactly (the
/// legacy field's 0.5, 1 and 2, which the classes compare exactly).
pub const ERODIBILITY_STEPS_PER_OCTAVE: f64 = 32.0;

/// Bytes before the slot table: layout version u32, cells u32, origin i64,
/// cell blocks i64, slots u32, planes u32.
const HEAD_BYTES: usize = 4 + 4 + 8 + 8 + 4 + 4;
/// Bytes of one slot entry: start f32, end f32, filled u8.
const SLOT_BYTES: usize = 4 + 4 + 1;
/// Bytes per cell of a filled epoch: the rate i16, the erodibility and the
/// fabric u8.
const CELL_BYTES: usize = 2 + 1 + 1;

/// The stored code of a rate, m/Myr (clamped to the i16 range); a rate under
/// half a step keeps its sign as one step, so subsiding cells stay below 0.
fn rate_code(rate: f32) -> i16 {
    let q = (rate / RATE_STEP_M_MYR).round();
    let q = if q == 0.0 && rate != 0.0 {
        rate.signum()
    } else {
        q
    };
    q.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

/// The rate of a stored code, m/Myr.
fn rate_of(code: i16) -> f32 {
    f32::from(code) * RATE_STEP_M_MYR
}

/// The stored code of an erodibility (clamped to the u8's span).
fn erodibility_code(k: f32) -> u8 {
    let steps = ERODIBILITY_STEPS_PER_OCTAVE * libm::log2(f64::from(k).max(1e-6));
    (steps.round() + 128.0).clamp(0.0, 255.0) as u8
}

/// The erodibility of a stored code.
fn erodibility_of(code: u8) -> f32 {
    libm::exp2((f64::from(code) - 128.0) / ERODIBILITY_STEPS_PER_OCTAVE) as f32
}

/// The stored code of a fabric strength (clamped to 0-1).
fn fabric_code(f: f32) -> u8 {
    (f.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The fabric strength of a stored code.
fn fabric_of(code: u8) -> f32 {
    f32::from(code) / 255.0
}

/// `planes` as the sidecar keeps them: each value through its stored code.
pub fn quantised(planes: [Vec<f32>; 3]) -> [Vec<f32>; 3] {
    let [rate, k, fabric] = planes;
    [
        rate.into_iter().map(|v| rate_of(rate_code(v))).collect(),
        k.into_iter()
            .map(|v| erodibility_of(erodibility_code(v)))
            .collect(),
        fabric
            .into_iter()
            .map(|v| fabric_of(fabric_code(v)))
            .collect(),
    ]
}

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
    /// The active epoch's fields over the broad grid of `spec`, quantised as
    /// the sidecar keeps them ([`quantised`]); the older slots are empty,
    /// their spans the active one's successive multiples.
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
        kept.epochs[0].planes = Some(quantised(planes));
        kept
    }

    /// The active epoch's fields.
    pub fn present(&self) -> Option<&[Vec<f32>; 3]> {
        self.epochs.first().and_then(|e| e.planes.as_ref())
    }

    /// The sidecar of the world keyed `key`. Payload, little-endian: the
    /// layout version u32 (2), cells u32, origin i64, cell blocks i64, slots
    /// u32 and planes u32; per slot its start and end f32 (Myr before the
    /// present) and a filled flag u8; then for each filled slot in slot
    /// order the rate (`cells * cells` i16 in steps of [`RATE_STEP_M_MYR`]),
    /// the erodibility (u8, `2^((code - 128) / 32)`) and the fabric (u8,
    /// `code / 255`).
    pub fn sidecar(&self, key: [u8; 32]) -> Sidecar {
        let grid = (self.cells as usize).pow(2);
        let filled = self.epochs.iter().filter(|e| e.planes.is_some()).count();
        let mut payload = Vec::with_capacity(
            HEAD_BYTES + self.epochs.len() * SLOT_BYTES + filled * CELL_BYTES * grid,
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
        for [rate, k, fabric] in self.epochs.iter().filter_map(|e| e.planes.as_ref()) {
            payload.extend(rate.iter().flat_map(|&v| rate_code(v).to_le_bytes()));
            payload.extend(k.iter().map(|&v| erodibility_code(v)));
            payload.extend(fabric.iter().map(|&v| fabric_code(v)));
        }
        Sidecar {
            name: UPLIFT_SIDECAR.to_owned(),
            key,
            payload,
        }
    }

    /// Reads the kept uplift back from its sidecar, for the world keyed
    /// `key`. A layout 1 sidecar (f32 planes) is read and quantised.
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
        let cell_bytes = match version {
            UPLIFT_LAYOUT_VERSION => CELL_BYTES,
            UPLIFT_LAYOUT_F32 => PLANES.len() * 4,
            _ => {
                return Err(format!(
                    "uplift sidecar has layout version {version}, this engine reads \
                     {UPLIFT_LAYOUT_F32} and {UPLIFT_LAYOUT_VERSION}"
                ));
            }
        };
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
            .checked_mul(cell_bytes)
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
        let mut take = |bytes: usize| {
            let part = &p[at..at + grid * bytes];
            at += grid * bytes;
            part
        };
        let mut epoch_planes = || -> [Vec<f32>; 3] {
            if version == UPLIFT_LAYOUT_F32 {
                let mut f32s = || -> Vec<f32> {
                    take(4)
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|b| f32::from_le_bytes(*b))
                        .collect()
                };
                let planes = [f32s(), f32s(), f32s()];
                return quantised(planes);
            }
            let rate = take(2)
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| rate_of(i16::from_le_bytes(*b)))
                .collect();
            let k = take(1).iter().map(|&c| erodibility_of(c)).collect();
            let fabric = take(1).iter().map(|&c| fabric_of(c)).collect();
            [rate, k, fabric]
        };
        let epochs = slot_info
            .into_iter()
            .map(|(start_myr, end_myr, is_filled)| Epoch {
                start_myr,
                end_myr,
                planes: is_filled.then(&mut epoch_planes),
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

    fn spec() -> BroadSpec {
        BroadSpec {
            salt: 7,
            cell_blocks: 32,
            origin: -64,
            cells: 3,
        }
    }

    #[test]
    fn the_uplift_sidecar_round_trips_with_only_the_active_epoch_filled() {
        let plane = |salt: f32| (0..9).map(|i| salt + i as f32 * 0.25).collect::<Vec<f32>>();
        let kept = UpliftEpochs::active(&spec(), [plane(-12.5), plane(0.5), plane(0.0)]);
        assert_eq!(kept.epochs.len(), EPOCH_SLOTS);
        assert_eq!(
            (kept.epochs[0].start_myr, kept.epochs[0].end_myr),
            (ACTIVE_EPOCH_MYR, 0.0)
        );
        assert!(kept.epochs[1..].iter().all(|e| e.planes.is_none()));
        let key = [3u8; 32];
        let sidecar = kept.sidecar(key);
        // Header, slot table and one filled epoch of 4 bytes a cell.
        assert_eq!(
            sidecar.payload.len(),
            HEAD_BYTES + EPOCH_SLOTS * SLOT_BYTES + CELL_BYTES * 9
        );
        assert_eq!(UpliftEpochs::from_sidecar(&sidecar, &key), Ok(kept.clone()));
        assert!(UpliftEpochs::from_sidecar(&sidecar, &[4u8; 32]).is_err());
        let mut short = sidecar.clone();
        short.payload.pop();
        assert!(UpliftEpochs::from_sidecar(&short, &key).is_err());
        // Quarter-step rates are kept exactly.
        assert_eq!(kept.present().map(|p| p[0][1]), Some(-12.25));
    }

    #[test]
    fn the_quantised_planes_stay_within_their_steps() {
        let rates = [
            -321.4f32, -0.1, 0.0, 4.9, 12.25, 884.13, 4999.9, 5000.0, 9000.0,
        ];
        let ks = [0.1f32, 0.15, 0.3, 0.7, 0.8, 0.949, 1.3, 2.37, 10.0];
        let fabrics = [0.0f32, 0.123, 0.5, 1.0, 1.5];
        let [r, k, f] = quantised([rates.to_vec(), ks.to_vec(), fabrics.to_vec()]);
        for (q, v) in r.iter().zip(rates) {
            let v = v.min(8191.75);
            // Half a step, or a whole one for a rate under half a step.
            let bound = if v.abs() < 0.5 * RATE_STEP_M_MYR {
                RATE_STEP_M_MYR
            } else {
                0.5 * RATE_STEP_M_MYR
            };
            assert!((q - v).abs() <= bound, "{v} -> {q}");
        }
        // A small non-zero rate keeps its sign.
        assert_eq!((r[1], r[2]), (-RATE_STEP_M_MYR, 0.0));
        // Powers of two are kept exactly.
        let [_, exact, _] = quantised([vec![0.0; 4], vec![0.5, 1.0, 2.0, 4.0], vec![0.0; 4]]);
        assert_eq!(exact, [0.5, 1.0, 2.0, 4.0]);
        let ratio = libm::exp2f(0.5 / 32.0);
        for (q, v) in k.iter().zip(ks) {
            assert!(
                q / v <= ratio * 1.000_01 && v / q <= ratio * 1.000_01,
                "{v} -> {q}"
            );
        }
        for (q, v) in f.iter().zip(fabrics) {
            assert!(
                (q - v.clamp(0.0, 1.0)).abs() <= 0.5 / 255.0 + 1e-6,
                "{v} -> {q}"
            );
        }
        // Quantising twice changes nothing.
        let again = quantised([r.clone(), k.clone(), f.clone()]);
        assert_eq!(again, [r, k, f]);
    }

    #[test]
    fn a_layout_1_sidecar_is_read_and_quantised() {
        let planes = [
            vec![1.1f32, -3.3, 2000.07, 0.0, 5.0, 6.0, 7.0, 8.0, 9.0],
            vec![0.15f32; 9],
            vec![0.33f32; 9],
        ];
        let key = [5u8; 32];
        let mut payload = Vec::new();
        payload.extend_from_slice(&UPLIFT_LAYOUT_F32.to_le_bytes());
        payload.extend_from_slice(&3u32.to_le_bytes());
        payload.extend_from_slice(&(-64i64).to_le_bytes());
        payload.extend_from_slice(&32i64.to_le_bytes());
        payload.extend_from_slice(&1u32.to_le_bytes());
        payload.extend_from_slice(&3u32.to_le_bytes());
        payload.extend_from_slice(&10f32.to_le_bytes());
        payload.extend_from_slice(&0f32.to_le_bytes());
        payload.push(1);
        for plane in &planes {
            payload.extend(plane.iter().flat_map(|v| v.to_le_bytes()));
        }
        let old = Sidecar {
            name: UPLIFT_SIDECAR.to_owned(),
            key,
            payload,
        };
        let read = UpliftEpochs::from_sidecar(&old, &key).expect("layout 1 is read");
        assert_eq!(read.present(), Some(&quantised(planes)));
    }
}
