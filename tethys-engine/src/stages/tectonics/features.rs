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
}
