//! Island features of the world history: discrete volcanoes carried on plates.
//! A 5-50 km island covers only a few 4.8 km coarse cells, so it would alias on
//! the grid; each volcano is instead a record placed in its plate's body frame,
//! which moves with the plate's rigid transform and is drawn later from its
//! type, size and age.
//!
//! - Arc volcanoes are seeded along the volcanic front of every active trench
//!   (the line `arc_distance_m` inland of it on the overriding plate), with
//!   gamma-distributed spacing.
//! - Hotspot plumes are fixed in the world frame and drop a volcano onto the
//!   plate passing over them at a set interval, so a moving plate carries a
//!   chain that ages away from the plume. Kinematic worlds place them by hash
//!   from the start; physical worlds add them during the history where the
//!   mantle solve upwells (`Features::add_plume`).
//! - A volcano whose crust is consumed at a trench is removed on that step; one
//!   whose crust passes to another plate (a docking terrane, a rifted sliver)
//!   moves with it.
//!
//! Every draw is salted hashing on the feature's id, ids count up in creation
//! order, and features are visited in id order, so the list is bit-identical
//! across runs and thread counts.

use super::plates::{Composite, NO_CELL, Plate};
use crate::hash::{hash, unit_f32};
use crate::torus::wrap_offset;

const SALT_PLUME: u64 = 0x5450_4c4d; // "TPLM"
const SALT_FEATURE: u64 = 0x5446_4541; // "TFEA"

/// Mean spacing of arc volcanoes along a volcanic front, in km (observed arcs:
/// about 50-80 km).
pub const ARC_SPACING_MEAN_KM: f64 = 65.0;
/// Shape of the gamma distribution of arc spacing: an integer, so a draw is the
/// sum of that many exponentials.
const ARC_SPACING_SHAPE: u64 = 4;
/// Arc spacing draws are capped at this multiple of the mean, which bounds how
/// far a new arc volcano looks for neighbours.
const ARC_SPACING_CAP: f64 = 3.0;
/// Edifice diameters in km, uniform in each range.
const ARC_SIZE_KM: (f64, f64) = (5.0, 25.0);
const HOTSPOT_SIZE_KM: (f64, f64) = (15.0, 50.0);
/// Plumes per world, inclusive.
pub(super) const PLUMES: (u64, u64) = (3, 8);
/// Myr between two volcanoes of one plume.
pub const PLUME_INTERVAL_MYR: f64 = 2.0;

/// How far below normal ground a hotspot track sinks once it is `TRACK_REF_MYR`
/// old, in metres (targets note "Tethys target for the track", corrected
/// 2026-11-29). Its 1,300 m is the total fall from the raised active end, most
/// of it the bulge going away, not a sink below normal ground.
pub const TRACK_SINK_TOTAL_M: f64 = 400.0;
/// Age in Myr at which a track has sunk by `TRACK_SINK_TOTAL_M` and stays.
pub const TRACK_SINK_REF_MYR: f64 = 16.0;
/// Half-width in metres of the sunken ribbon, a gaussian's 1/e distance (the
/// plain is about 100 km wide).
pub const TRACK_HALF_WIDTH_M: f64 = 50_000.0;
/// The ribbon is drawn out to this many half-widths and nothing beyond.
const TRACK_REACH: f64 = 3.0;
/// Volcanoes of one track closer than this to a younger one add nothing to the
/// ribbon: a plate at rest under a plume stacks them, and that ground is
/// still being heated, not cooling away.
const TRACK_MERGE_M: f64 = 10_000.0;

/// What made a volcano.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FeatureKind {
    /// A volcano of an island or continental arc above a subducting slab.
    Arc,
    /// A volcano dropped by a hotspot plume.
    Hotspot,
}

/// One present-day volcano of a world history.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feature {
    /// Creation order, the list's sort key.
    pub id: u32,
    pub kind: FeatureKind,
    /// Rank of the plate carrying it.
    pub plate: u8,
    /// Position in the carrying plate's body frame (coarse cells).
    pub body: (f64, f64),
    /// Present-day position on the wrapped world, in coarse cells, in [0, n).
    pub at: (f64, f64),
    /// History time of its birth, in Myr; its age is the history length minus
    /// this.
    pub birth_myr: f64,
    /// Edifice diameter in km.
    pub size_km: f64,
    /// Index of the plume that dropped it (a hotspot), in `WorldHistory::plumes`
    /// order; `NO_PLUME` for an arc volcano.
    pub plume: u16,
}

/// The `Feature::plume` of a volcano no plume dropped.
pub const NO_PLUME: u16 = u16::MAX;

/// A world-fixed mantle plume (coarse cells), dropping volcanoes every
/// `PLUME_INTERVAL_MYR` from `phase_myr` on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Plume {
    pub(super) at: (f64, f64),
    pub(super) phase_myr: f64,
    /// History time the plume was born, Myr; hashed plumes exist from 0.
    pub(super) born_myr: f64,
    /// Buoyancy flux, kg/s; hashed plumes carry none.
    pub(super) flux_kg_s: f64,
}

/// A live volcano during the history: a `Feature` on a plate index, with the
/// spacing an arc volcano keeps clear around itself.
#[derive(Clone, Copy, Debug)]
struct Live {
    id: u32,
    kind: FeatureKind,
    plate: usize,
    body: (f64, f64),
    birth_myr: f64,
    size_km: f64,
    spacing_km: f64,
    plume: u16,
}

/// The volcanoes of one world history and the plumes that drop them.
pub(super) struct Features {
    salt: u64,
    n: usize,
    km_per_cell: f64,
    plumes: Vec<Plume>,
    live: Vec<Live>,
    next_id: u32,
}

/// A hashed uniform in [0, 1) for feature `id`, draw `k`.
fn draw(salt: u64, id: u32, k: u64) -> f64 {
    f64::from(unit_f32(hash(salt, SALT_FEATURE, id as i32, 0, k)))
}

/// Gamma-distributed arc spacing in km for feature `id`: the sum of
/// `ARC_SPACING_SHAPE` exponentials with mean `ARC_SPACING_MEAN_KM` in all,
/// capped at `ARC_SPACING_CAP` times the mean.
fn arc_spacing_km(salt: u64, id: u32) -> f64 {
    let theta = ARC_SPACING_MEAN_KM / ARC_SPACING_SHAPE as f64;
    let sum: f64 = (0..ARC_SPACING_SHAPE)
        .map(|k| -libm::log(1.0 - draw(salt, id, 2 + k)))
        .sum();
    (theta * sum).min(ARC_SPACING_CAP * ARC_SPACING_MEAN_KM)
}

/// The world's plumes: `PLUMES` of them at hashed points of the n x n world,
/// each starting at a hashed phase within one interval.
pub(super) fn plumes(salt: u64, n: usize) -> Vec<Plume> {
    let h = |k: u64| f64::from(unit_f32(hash(salt, SALT_PLUME, 0, 0, k)));
    let count = PLUMES.0 + (h(0) * (PLUMES.1 - PLUMES.0 + 1) as f64) as u64;
    (0..count)
        .map(|k| Plume {
            at: (h(1 + 3 * k) * n as f64, h(2 + 3 * k) * n as f64),
            phase_myr: h(3 + 3 * k) * PLUME_INTERVAL_MYR,
            born_myr: 0.0,
            flux_kg_s: 0.0,
        })
        .collect()
}

impl Features {
    pub(super) fn new(salt: u64, n: usize, cell_m: f64, plumes: Vec<Plume>) -> Features {
        Features {
            salt,
            n,
            km_per_cell: cell_m / 1000.0,
            plumes,
            live: Vec::new(),
            next_id: 0,
        }
    }

    /// Adds a plume that was born during the history. Pass `phase_myr` equal
    /// to `born_myr` so its first volcano falls one interval after birth and
    /// `drop_plumes` needs no special case.
    pub(super) fn add_plume(&mut self, plume: Plume) {
        self.plumes.push(plume);
    }

    /// The live volcano count.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.live.len()
    }

    /// Whether volcano `f`'s crust is still owned by its plate.
    fn on_crust(f: &Live, plates: &[Plate]) -> bool {
        let plate = &plates[f.plate];
        plate
            .cell_at(f.body.0, f.body.1)
            .is_some_and(|l| plate.local.owned[l])
    }

    /// Removes every volcano whose crust its plate no longer owns: after a
    /// gather that is crust consumed under another plate at a trench.
    pub(super) fn prune(&mut self, plates: &[Plate]) {
        self.live.retain(|f| Self::on_crust(f, plates));
    }

    /// Moves every volcano whose crust its plate no longer owns to the plate
    /// that owns crust at its world position now, at the same world position;
    /// one nobody owns is removed. Called after crust changed hands without a
    /// gather (a terrane docking, a sliver rifted off), so the new owner is the
    /// crust's new plate.
    pub(super) fn rehome(&mut self, plates: &[Plate]) {
        let n = self.n;
        self.live.retain_mut(|f| {
            if Self::on_crust(f, plates) {
                return true;
            }
            let (x, z) = plates[f.plate].to_global(f.body.0, f.body.1);
            let found = plates.iter().enumerate().find_map(|(p, plate)| {
                (p != f.plate)
                    .then(|| plate.owned_body_at(x, z, n))
                    .flatten()
                    .map(|body| (p, body))
            });
            match found {
                Some((p, body)) => {
                    (f.plate, f.body) = (p, body);
                    true
                }
                None => false,
            }
        });
    }

    /// Present-day world position of a live volcano, in [0, n).
    fn world_at(&self, f: &Live, plates: &[Plate]) -> (f64, f64) {
        let w = self.n as f64;
        let (x, z) = plates[f.plate].to_global(f.body.0, f.body.1);
        (x.rem_euclid(w) + 0.0, z.rem_euclid(w) + 0.0)
    }

    fn push(
        &mut self,
        kind: FeatureKind,
        plate: usize,
        body: (f64, f64),
        (birth_myr, plume): (f64, u16),
    ) {
        let id = self.next_id;
        self.next_id += 1;
        let (lo, hi) = match kind {
            FeatureKind::Arc => ARC_SIZE_KM,
            FeatureKind::Hotspot => HOTSPOT_SIZE_KM,
        };
        let spacing_km = match kind {
            FeatureKind::Arc => arc_spacing_km(self.salt, id),
            FeatureKind::Hotspot => 0.0,
        };
        self.live.push(Live {
            id,
            kind,
            plate,
            body,
            birth_myr,
            size_km: lo + draw(self.salt, id, 1) * (hi - lo),
            spacing_km,
            plume,
        });
    }

    /// Seeds arc volcanoes on the volcanic-front cells `front` (row-major, each
    /// owned by the overriding plate in `comp`) at history time `t`: a front
    /// cell gets a volcano when it lies at least the spacing of every arc
    /// volcano within reach away from it. Walking a front in order, each
    /// volcano is followed by the next one its own gamma-drawn spacing on, so
    /// the spacing along a front is gamma-distributed.
    pub(super) fn seed_arcs(
        &mut self,
        plates: &[Plate],
        comp: &Composite,
        front: &[usize],
        t: f64,
    ) {
        if front.is_empty() {
            return;
        }
        let n = self.n;
        let w = n as f64;
        let reach = ARC_SPACING_CAP * ARC_SPACING_MEAN_KM / self.km_per_cell;
        // Buckets at least `reach` wide, so a 3 x 3 block of them holds every
        // volcano within reach; one bucket when the world is too small.
        let nb = ((w / reach).floor() as usize).max(1);
        let bucket = |v: f64| ((v * nb as f64 / w) as usize).min(nb - 1);
        let mut grid: Vec<Vec<(f64, f64, f64)>> = vec![Vec::new(); nb * nb];
        for f in self.live.iter().filter(|f| f.kind == FeatureKind::Arc) {
            let (x, z) = self.world_at(f, plates);
            grid[bucket(z) * nb + bucket(x)].push((x, z, f.spacing_km));
        }
        let km = self.km_per_cell;
        for &c in front {
            let l = comp.local[c];
            if l == NO_CELL {
                continue;
            }
            let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
            let (bi, bj) = (bucket(x), bucket(z));
            let span = |b: usize| -> Vec<usize> {
                if nb < 3 {
                    (0..nb).collect()
                } else {
                    vec![(b + nb - 1) % nb, b, (b + 1) % nb]
                }
            };
            let crowded = span(bj).into_iter().any(|gj| {
                span(bi).into_iter().any(|gi| {
                    grid[gj * nb + gi].iter().any(|&(fx, fz, spacing)| {
                        let (dx, dz) = (wrap_offset(x, fx, w) * km, wrap_offset(z, fz, w) * km);
                        dx * dx + dz * dz < spacing * spacing
                    })
                })
            });
            if crowded {
                continue;
            }
            let p = usize::from(comp.plate_id[c]);
            let Some(body) = plates[p].owned_body_at(x, z, n) else {
                continue;
            };
            self.push(FeatureKind::Arc, p, body, (t, NO_PLUME));
            let spacing = self.live.last().map_or(0.0, |f| f.spacing_km);
            grid[bj * nb + bi].push((x, z, spacing));
        }
    }

    /// Drops a hotspot volcano from every plume whose interval comes due in
    /// (t0, t1] onto the plate owning the plume's cell in `comp`, born at t1.
    pub(super) fn drop_plumes(&mut self, plates: &[Plate], comp: &Composite, (t0, t1): (f64, f64)) {
        let n = self.n;
        for k in 0..self.plumes.len() {
            let plume = self.plumes[k];
            let due = |t: f64| libm::floor((t - plume.phase_myr) / PLUME_INTERVAL_MYR);
            if due(t1) <= due(t0) {
                continue;
            }
            let (x, z) = plume.at;
            let c = (z as usize).min(n - 1) * n + (x as usize).min(n - 1);
            if comp.local[c] == NO_CELL {
                continue;
            }
            let p = usize::from(comp.plate_id[c]);
            if let Some(body) = plates[p].owned_body_at(x, z, n) {
                self.push(FeatureKind::Hotspot, p, body, (t1, k as u16));
            }
        }
    }

    /// The present-day volcanoes, in id order.
    pub(super) fn present(&self, plates: &[Plate]) -> Vec<Feature> {
        self.live
            .iter()
            .map(|f| Feature {
                id: f.id,
                kind: f.kind,
                plate: plates[f.plate].rank,
                body: f.body,
                at: self.world_at(f, plates),
                birth_myr: f.birth_myr,
                size_km: f.size_km,
                plume: f.plume,
            })
            .collect()
    }
}

/// One point of a hotspot track: where a hotspot volcano lies now and how old
/// it is.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackPoint {
    /// Present-day position on the wrapped world, coarse cells.
    pub at: (f64, f64),
    /// Rank of the plate that carries it (for the plume's own point, the plate
    /// over the plume now). The sunken ribbon joins two consecutive points only
    /// when they share this.
    pub plate: u8,
    /// Myr between its birth and the end of the history.
    pub age_myr: f64,
}

/// The hotspot volcanoes one plume left on continental crust, youngest first.
/// Recorded for the deferred volcanic landforms (D-08): nothing draws it, and
/// only its sunken ribbon (`track_sink_field`) reaches the elevation.
#[derive(Debug, Clone, PartialEq)]
pub struct HotspotTrack {
    /// Index of the plume in `WorldHistory::plumes`.
    pub plume: u16,
    pub points: Vec<TrackPoint>,
}

/// The hotspot tracks on continental crust: for each plume (in order) that
/// dropped a volcano now on continental crust, those volcanoes youngest first
/// with their age at `t_end`, led by the plume's own position at age 0 when it
/// sits on continental crust. Oceanic hotspot volcanoes and arc volcanoes are
/// left out. `plumes` are the plume positions in coarse cells and
/// `continental_fraction` the n x n field. Each plume comes with the rank of
/// the plate over it now (`TrackPoint::plate` of its own point).
pub(super) fn continental_tracks(
    features: &[Feature],
    plumes: &[((f64, f64), u8)],
    continental_fraction: &[f64],
    n: usize,
    t_end: f64,
) -> Vec<HotspotTrack> {
    // note: the continental test (fraction at least 0.5 under the cell) repeats
    // broad.rs `edifices` (second use).
    let continental = |(x, z): (f64, f64)| {
        let cell = (z as usize).min(n - 1) * n + (x as usize).min(n - 1);
        continental_fraction[cell] >= 0.5
    };
    plumes
        .iter()
        .enumerate()
        .filter_map(|(k, &(plume_at, plume_plate))| {
            let mut points: Vec<TrackPoint> = features
                .iter()
                .rev()
                .filter(|f| {
                    f.kind == FeatureKind::Hotspot && usize::from(f.plume) == k && continental(f.at)
                })
                .map(|f| TrackPoint {
                    at: f.at,
                    plate: f.plate,
                    // A volcano born at the last step can come out a rounding
                    // error past the end of the history.
                    age_myr: (t_end - f.birth_myr).max(0.0),
                })
                .collect();
            if points.is_empty() {
                return None;
            }
            if continental(plume_at) {
                points.insert(
                    0,
                    TrackPoint {
                        at: plume_at,
                        plate: plume_plate,
                        age_myr: 0.0,
                    },
                );
            }
            Some(HotspotTrack {
                plume: k as u16,
                points,
            })
        })
        .collect()
}

/// Metres a track of age `age_myr` has sunk below normal ground `distance_m`
/// from its line (at most 0): `TRACK_SINK_TOTAL_M` times the square root of
/// the age over `TRACK_SINK_REF_MYR` (half-space cooling, RESEARCH A8), held
/// from that age on, across a gaussian ribbon of half-width
/// `TRACK_HALF_WIDTH_M`.
pub(super) fn track_sink_m(age_myr: f64, distance_m: f64) -> f64 {
    let age = age_myr.clamp(0.0, TRACK_SINK_REF_MYR);
    let across = distance_m / TRACK_HALF_WIDTH_M;
    -TRACK_SINK_TOTAL_M * (age / TRACK_SINK_REF_MYR).sqrt() * libm::exp(-across * across)
}

/// The sunken ribbons of `tracks` on the n x n coarse grid of `cell_m`-metre
/// cells, in metres (at most 0; 0 beyond `TRACK_REACH` half-widths of every
/// track).
///
/// Each track is a polyline through its points youngest first, dropping a
/// point within `TRACK_MERGE_M` of the last one kept, and drawn only between
/// consecutive points on the same plate (a track is one plume's, so
/// the other half of WR-01 holds by construction); a track left with one point is that point. A cell takes `track_sink_m` at
/// the age interpolated along its nearest segment (the youngest on a tie) and its
/// distance to it. Tracks combine by the deeper sink, never the sum.
pub(super) fn track_sink_field(tracks: &[HotspotTrack], n: usize, cell_m: f64) -> Vec<f64> {
    let side = n as f64;
    let merge = TRACK_MERGE_M / cell_m;
    let reach = TRACK_REACH * TRACK_HALF_WIDTH_M / cell_m;
    let mut out: Vec<f64> = vec![0.0; n * n];
    for track in tracks {
        let mut kept: Vec<&TrackPoint> = Vec::new();
        for point in &track.points {
            let far = kept.last().is_none_or(|last| {
                let dx = wrap_offset(last.at.0, point.at.0, side);
                let dz = wrap_offset(last.at.1, point.at.1, side);
                dx * dx + dz * dz >= merge * merge
            });
            if far {
                kept.push(point);
            }
        }
        // A lone point is a segment of length 0. Volcanoes on different plates
        // are not joined: the plume dropped them on whichever plate was over
        // it, and plates have moved apart since.
        let segments: Vec<(&TrackPoint, &TrackPoint)> = if kept.len() == 1 {
            vec![(kept[0], kept[0])]
        } else {
            kept.windows(2)
                .filter(|w| w[0].plate == w[1].plate)
                .map(|w| (w[0], w[1]))
                .collect()
        };
        // Per cell: the nearest segment's distance (cells) and the age there.
        let mut nearest: Vec<(f64, f64)> = vec![(f64::INFINITY, 0.0); n * n];
        for (a, b) in segments {
            let step = (
                wrap_offset(a.at.0, b.at.0, side),
                wrap_offset(a.at.1, b.at.1, side),
            );
            let length_sq = step.0 * step.0 + step.1 * step.1;
            // The cells from `reach` before the segment's lower corner to
            // `reach` past its upper one, at most one lap of the world.
            let span = |from: f64, delta: f64| -> (i64, usize) {
                let lo = (from + delta.min(0.0) - reach).floor() as i64;
                let width = (delta.abs() + 2.0 * reach).ceil() as usize + 1;
                (lo, width.min(n))
            };
            let ((x0, nx), (z0, nz)) = (span(a.at.0, step.0), span(a.at.1, step.1));
            for dz in 0..nz {
                let j = (z0 + dz as i64).rem_euclid(n as i64) as usize;
                for dx in 0..nx {
                    let i = (x0 + dx as i64).rem_euclid(n as i64) as usize;
                    let r = (
                        wrap_offset(a.at.0, i as f64 + 0.5, side),
                        wrap_offset(a.at.1, j as f64 + 0.5, side),
                    );
                    let t = if length_sq == 0.0 {
                        0.0
                    } else {
                        ((r.0 * step.0 + r.1 * step.1) / length_sq).clamp(0.0, 1.0)
                    };
                    let (ex, ez) = (r.0 - t * step.0, r.1 - t * step.1);
                    let distance = (ex * ex + ez * ez).sqrt();
                    let cell = &mut nearest[j * n + i];
                    if distance < cell.0 {
                        *cell = (distance, a.age_myr + t * (b.age_myr - a.age_myr));
                    }
                }
            }
        }
        for (sink, &(distance, age)) in out.iter_mut().zip(&nearest) {
            if distance <= reach {
                *sink = (*sink).min(track_sink_m(age, distance * cell_m));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::tectonics::history::{CONTINENTAL, OCEANIC};
    use crate::stages::tectonics::plates::{
        Cell, GapRule, composite_wrapped, suture_hole_cap_cells,
    };

    const CELL_M: f64 = 4800.0;

    fn plate(rank: u8, n: usize, cells: &[(usize, usize)], crust_type: u8) -> Plate {
        let cells: Vec<Cell> = cells
            .iter()
            .map(|&(i, j)| Cell {
                i,
                j,
                crust_type,
                thickness: if crust_type == CONTINENTAL {
                    35_000.0
                } else {
                    7000.0
                },
                birth: -200.0,
            })
            .collect();
        Plate::new_wrapped(rank, n, &cells)
    }

    fn all(n: usize) -> Vec<(usize, usize)> {
        (0..n * n).map(|c| (c % n, c / n)).collect()
    }

    fn compose(plates: &mut [Plate], n: usize, t: f64) -> Composite {
        let rule = GapRule {
            edge_band: 0.0,
            thickness: 7000.0,
            birth_new: t,
            birth_edge: t,
            suture_thickness: 35_000.0,
            suture_birth: -500.0,
        };
        composite_wrapped(plates, n, &rule, suture_hole_cap_cells(CELL_M), None)
    }

    /// Covers the hotspot chain: an ocean plate moving at a constant (1, 0.5)
    /// cells per 0.5 Myr step over one plume leaves a volcano every
    /// `PLUME_INTERVAL_MYR`, all on one straight line through the plume along
    /// the motion, each older one farther along it.
    #[test]
    fn a_plate_over_a_plume_leaves_a_straight_chain_aging_along_its_motion() {
        let n = 120;
        let mut plates = vec![plate(0, n, &all(n), OCEANIC)];
        let plume = (30.5, 60.5);
        let mut features = Features::new(
            7,
            n,
            CELL_M,
            vec![Plume {
                at: plume,
                phase_myr: 0.0,
                born_myr: 0.0,
                flux_kg_s: 0.0,
            }],
        );
        let dt = 0.5;
        for step in 0..40 {
            let t = f64::from(step) * dt;
            plates[0].advance(0.0, 1.0, 0.5);
            let comp = compose(&mut plates, n, t + dt);
            features.prune(&plates);
            features.drop_plumes(&plates, &comp, (t, t + dt));
        }
        let chain = features.present(&plates);
        assert_eq!(chain.len(), 10);
        let w = n as f64;
        let along: Vec<(f64, f64)> = chain
            .iter()
            .map(|f| {
                assert_eq!(f.kind, FeatureKind::Hotspot);
                let (dx, dz) = (
                    wrap_offset(plume.0, f.at.0, w),
                    wrap_offset(plume.1, f.at.1, w),
                );
                // Off the line through the plume along (1, 0.5).
                assert!((dx * 0.5 - dz).abs() < 1e-6, "{dx}, {dz}");
                (f.birth_myr, dx)
            })
            .collect();
        for pair in along.windows(2) {
            // Ids count up, so births do; the younger lies nearer the plume.
            assert!(pair[1].0 > pair[0].0 && pair[1].1 < pair[0].1, "{along:?}");
            assert!((pair[0].1 - pair[1].1 - 4.0).abs() < 1e-6, "{along:?}");
        }
    }

    /// Covers a plume born during the history: it drops nothing before its
    /// birth, then a chain along the plate's motion whose volcanoes are older
    /// the farther they lie from it.
    #[test]
    fn an_emergent_plume_leaves_a_chain_aging_along_plate_motion() {
        let n = 120;
        let mut plates = vec![plate(0, n, &all(n), OCEANIC)];
        let plume = (30.5, 60.5);
        let born = 10.0;
        let mut features = Features::new(7, n, CELL_M, Vec::new());
        let dt = 0.5;
        for step in 0..60 {
            let t = f64::from(step) * dt;
            plates[0].advance(0.0, 1.0, 0.5);
            let comp = compose(&mut plates, n, t + dt);
            features.prune(&plates);
            features.drop_plumes(&plates, &comp, (t, t + dt));
            if t + dt < born {
                assert_eq!(features.len(), 0, "step {step}: nothing before birth");
            }
            if (t + dt - born).abs() < 1e-9 {
                features.add_plume(Plume {
                    at: plume,
                    phase_myr: born,
                    born_myr: born,
                    flux_kg_s: 750.0,
                });
            }
        }
        let chain = features.present(&plates);
        // Volcanoes at 12, 14, ... 30 Myr.
        assert_eq!(chain.len(), 10);
        assert!(chain.iter().all(|f| f.birth_myr > born));
        let w = n as f64;
        let along: Vec<(f64, f64)> = chain
            .iter()
            .map(|f| {
                let (dx, dz) = (
                    wrap_offset(plume.0, f.at.0, w),
                    wrap_offset(plume.1, f.at.1, w),
                );
                assert!((dx * 0.5 - dz).abs() < 1e-6, "{dx}, {dz}");
                (f.birth_myr, dx)
            })
            .collect();
        for pair in along.windows(2) {
            assert!(pair[1].0 > pair[0].0 && pair[1].1 < pair[0].1, "{along:?}");
        }
    }

    /// Covers arc spacing: along a straight 2,000 km volcanic front, the
    /// spacing between consecutive arc volcanoes has a mean of 50-80 km.
    #[test]
    fn arc_volcanoes_along_a_2000_km_front_are_50_to_80_km_apart_on_average() {
        let n = 600;
        let mut plates = vec![plate(0, n, &all(n), OCEANIC)];
        let comp = compose(&mut plates, n, 0.0);
        let cells = (2_000_000.0 / CELL_M) as usize;
        let front: Vec<usize> = (0..cells).map(|i| 300 * n + i).collect();
        let mut features = Features::new(11, n, CELL_M, Vec::new());
        features.seed_arcs(&plates, &comp, &front, 0.0);
        let arcs = features.present(&plates);
        assert!(arcs.iter().all(|f| f.kind == FeatureKind::Arc));
        let gaps: Vec<f64> = arcs
            .windows(2)
            .map(|p| (p[1].at.0 - p[0].at.0) * CELL_M / 1000.0)
            .collect();
        let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
        assert!(
            (50.0..=80.0).contains(&mean),
            "mean {mean} km over {gaps:?}"
        );
        // Seeding the same front again adds nothing: every cell is crowded.
        features.seed_arcs(&plates, &comp, &front, 1.0);
        assert_eq!(features.len(), arcs.len());
    }

    /// Covers removal at a trench: a volcano on an ocean plate moving one
    /// cell a step into a continent at rest goes on the step its cell is
    /// consumed under the continent, and not before.
    #[test]
    fn a_volcano_carried_onto_a_trench_goes_on_the_step_its_cell_subducts() {
        let n = 60;
        let strip: Vec<(usize, usize)> =
            (0..n).flat_map(|j| (30..40).map(move |i| (i, j))).collect();
        let ocean: Vec<(usize, usize)> = all(n)
            .into_iter()
            .filter(|&(i, _)| !(30..40).contains(&i))
            .collect();
        let mut plates = vec![
            plate(0, n, &ocean, OCEANIC),
            plate(1, n, &strip, CONTINENTAL),
        ];
        let mut features = Features::new(3, n, CELL_M, Vec::new());
        let body = plates[0].owned_body_at(25.5, 30.5, n).expect("ocean there");
        features.push(FeatureKind::Hotspot, 0, body, (0.0, 0));
        let mut gone_at = None;
        for step in 1..=10 {
            plates[0].advance(0.0, 1.0, 0.0);
            compose(&mut plates, n, f64::from(step));
            let consumed = !Features::on_crust(&features.live[0], &plates);
            features.prune(&plates);
            if consumed {
                assert_eq!(features.len(), 0, "step {step}");
                gone_at = Some(step);
                break;
            }
            assert_eq!(features.len(), 1, "step {step}");
        }
        // 25.5 + 5 cells lands on the continent's first column.
        assert_eq!(gone_at, Some(5));
    }

    /// A volcano on crust that passes to another plate, a rifted sliver,
    /// moves with that crust instead of being removed.
    #[test]
    fn a_volcano_on_a_rifted_sliver_moves_to_the_sliver() {
        let n = 40;
        let mut plates = vec![plate(0, n, &all(n), OCEANIC)];
        let mut features = Features::new(5, n, CELL_M, Vec::new());
        let at = (5.5, 20.5);
        let body = plates[0].owned_body_at(at.0, at.1, n).expect("owned");
        features.push(FeatureKind::Arc, 0, body, (0.0, NO_PLUME));
        let take: Vec<bool> = (0..plates[0].local.owned.len())
            .map(|l| plates[0].cell_centre(l).0 < 10.0)
            .collect();
        let sliver = plates[0].split_off(1, &take, n);
        plates.push(sliver);
        features.rehome(&plates);
        let moved = features.present(&plates);
        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].plate, 1);
        assert!((moved[0].at.0 - at.0).abs() < 1e-9 && (moved[0].at.1 - at.1).abs() < 1e-9);
    }

    #[test]
    fn a_continental_track_sinks_with_the_square_root_of_age() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(close(track_sink_m(16.0, 0.0), -400.0));
        assert!(close(track_sink_m(4.0, 0.0), -200.0));
        assert!(close(track_sink_m(32.0, 0.0), -400.0), "held after 16 Myr");
        assert!(close(track_sink_m(0.0, 0.0), 0.0));
        assert!(close(
            track_sink_m(16.0, TRACK_HALF_WIDTH_M),
            -400.0 / std::f64::consts::E
        ));
    }

    fn volcano(id: u32, kind: FeatureKind, at: (f64, f64), birth_myr: f64, plume: u16) -> Feature {
        Feature {
            id,
            kind,
            plate: 0,
            body: at,
            at,
            birth_myr,
            size_km: 20.0,
            plume,
        }
    }

    /// One track per plume that left a hotspot volcano on continental crust,
    /// youngest first with age = history end - birth, led by the plume's own
    /// position when that is continental; oceanic and arc volcanoes are left out.
    #[test]
    fn hotspot_tracks_record_position_and_age_per_point() {
        let n = 100;
        // The west half is continental.
        let continental_fraction: Vec<f64> = (0..n * n)
            .map(|c| if c % n < 50 { 1.0 } else { 0.0 })
            .collect();
        let hotspot = FeatureKind::Hotspot;
        let features = [
            volcano(0, hotspot, (10.5, 10.5), 100.0, 0),
            volcano(1, hotspot, (12.5, 10.5), 120.0, 0),
            volcano(2, hotspot, (70.5, 10.5), 130.0, 0),
            volcano(3, FeatureKind::Arc, (20.5, 20.5), 140.0, NO_PLUME),
            volcano(4, hotspot, (80.5, 50.5), 140.0, 1),
            volcano(5, hotspot, (30.5, 40.5), 140.0, 2),
            volcano(6, hotspot, (31.5, 40.5), 148.0, 2),
        ];
        let plumes = [((14.5, 10.5), 0), ((80.5, 50.5), 0), ((32.0, 41.0), 0)];
        let tracks = continental_tracks(&features, &plumes, &continental_fraction, n, 150.0);
        let point = |at: (f64, f64), age_myr: f64| TrackPoint {
            at,
            plate: 0,
            age_myr,
        };
        assert_eq!(
            tracks,
            vec![
                HotspotTrack {
                    plume: 0,
                    points: vec![
                        point((14.5, 10.5), 0.0),
                        point((12.5, 10.5), 30.0),
                        point((10.5, 10.5), 50.0),
                    ],
                },
                HotspotTrack {
                    plume: 2,
                    points: vec![
                        point((32.0, 41.0), 0.0),
                        point((31.5, 40.5), 2.0),
                        point((30.5, 40.5), 10.0),
                    ],
                },
            ]
        );
    }

    /// A volcano born at the end of the history, a rounding error past it, has
    /// age 0, never a tiny negative age behind the plume's own point.
    #[test]
    fn a_track_age_is_never_negative() {
        let n = 10;
        let continental_fraction = vec![1.0; n * n];
        let features = [volcano(
            0,
            FeatureKind::Hotspot,
            (2.5, 2.5),
            150.0 + 3.0e-14,
            0,
        )];
        let tracks = continental_tracks(
            &features,
            &[((4.5, 4.5), 0)],
            &continental_fraction,
            n,
            150.0,
        );
        let ages: Vec<f64> = tracks[0].points.iter().map(|p| p.age_myr).collect();
        assert_eq!(ages, vec![0.0, 0.0]);
    }

    /// The ribbon takes the law at the age along the nearest segment and the
    /// distance to it; tracks combine by the deeper value; a plate at rest
    /// stacks volcanoes on its plume and leaves that ground unsunk.
    #[test]
    fn the_sink_ribbon_follows_the_track_polyline() {
        let (n, cell_m) = (120, 4800.0);
        let at = |i: usize, j: usize| j * n + i;
        let point = |x: f64, z: f64, age_myr: f64| TrackPoint {
            at: (x, z),
            plate: 0,
            age_myr,
        };
        let line = |plume: u16, points: Vec<TrackPoint>| HotspotTrack { plume, points };
        let one = vec![line(
            0,
            vec![point(10.5, 30.5, 0.0), point(30.5, 30.5, 16.0)],
        )];
        let field = track_sink_field(&one, n, cell_m);
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        // On the line half way along: age 8.
        assert!(close(field[at(20, 30)], track_sink_m(8.0, 0.0)));
        // Five cells to the side of it.
        assert!(close(field[at(20, 35)], track_sink_m(8.0, 5.0 * cell_m)));
        // Past the old end: that end's age, the distance to it.
        assert!(close(field[at(35, 30)], track_sink_m(16.0, 5.0 * cell_m)));
        // Past the young end: age 0, no sink.
        assert!(close(field[at(5, 30)], 0.0));
        // Beyond three half-widths: nothing, and nothing is ever above 0.
        assert_eq!(field[at(20, 90)], 0.0);
        assert!(field.iter().all(|&v| v <= 0.0));

        // The same line again under another plume, and a second one crossing
        // it that runs older: the deeper wins, never the sum.
        let again = vec![
            line(0, one[0].points.clone()),
            line(1, one[0].points.clone()),
        ];
        assert_eq!(track_sink_field(&again, n, cell_m), field);
        let across = line(2, vec![point(20.5, 20.5, 12.0), point(20.5, 40.5, 16.0)]);
        let crossing = track_sink_field(std::slice::from_ref(&across), n, cell_m);
        let both = track_sink_field(&[one[0].clone(), across], n, cell_m);
        for c in 0..n * n {
            assert_eq!(both[c], field[c].min(crossing[c]), "cell {c}");
        }
        assert!(
            both[at(20, 30)] < field[at(20, 30)],
            "the older crossing is deeper"
        );

        // A track over the seam: eight cells long, half way is age 8.
        let seam = vec![line(
            0,
            vec![point(118.5, 30.5, 0.0), point(6.5, 30.5, 16.0)],
        )];
        let wrapped = track_sink_field(&seam, n, cell_m);
        assert!(close(wrapped[at(2, 30)], track_sink_m(8.0, 0.0)));

        // Volcanoes stacked on the plume of a plate at rest: the youngest
        // keeps the ground unsunk.
        let stacked = vec![line(
            0,
            vec![
                point(60.5, 60.5, 0.0),
                point(60.5, 60.6, 10.0),
                point(60.6, 60.5, 40.0),
            ],
        )];
        assert_eq!(track_sink_field(&stacked, n, cell_m)[at(60, 60)], 0.0);
    }
    /// A hotspot track is drawn only between consecutive volcanoes on the same
    /// plate (WR-01): the plume dropped them on whichever plate was over it, and
    /// the plates have since moved apart, so no sink lies between them. The
    /// points stay recorded.
    #[test]
    fn no_sink_is_drawn_between_volcanoes_on_different_plates() {
        let (n, cell_m) = (160, 4800.0);
        let at = |i: usize, j: usize| j * n + i;
        let point = |x: f64, plate: u8, age_myr: f64| TrackPoint {
            at: (x, 30.5),
            plate,
            age_myr,
        };
        let line = |points: Vec<TrackPoint>| HotspotTrack { plume: 0, points };
        // Two pairs: plate 3 carries the young pair, plate 5 the old pair, 80
        // cells apart.
        let split = line(vec![
            point(10.5, 3, 0.0),
            point(20.5, 3, 8.0),
            point(100.5, 5, 40.0),
            point(110.5, 5, 48.0),
        ]);
        let field = track_sink_field(std::slice::from_ref(&split), n, cell_m);
        // Each pair has its own segment...
        assert!(field[at(15, 30)] < 0.0 && field[at(105, 30)] < 0.0);
        // ...and the gap between the pairs is level ground, beyond the ribbon's
        // reach of either end (3 half-widths of 50 km = 31 cells).
        for i in 53..=68 {
            assert_eq!(field[at(i, 30)], 0.0, "column {i}");
        }
        // The same points on one plate are joined across the gap.
        let joined = line(
            split
                .points
                .iter()
                .cloned()
                .map(|mut p| {
                    p.plate = 3;
                    p
                })
                .collect(),
        );
        let both = track_sink_field(std::slice::from_ref(&joined), n, cell_m);
        assert!(both[at(60, 30)] < 0.0, "one plate: joined");
        assert_eq!(split.points.len(), 4, "every point stays recorded");
    }
}
