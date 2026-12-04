//! The late-history reorganisation (plan 02.6-07, `history.late`): options
//! that give every plate a new motion some 20-30 Myr before the present, in
//! place of today's pull to the attractors, so the present has converging,
//! diverging and sliding plate pairs spread across the map. Each option is
//! drawn once, at the reorganisation step, from the seed and the world as it
//! stands then; nothing is picked at random at run time. The contact rule and
//! the welds are untouched, so collisions on the new headings still slow,
//! thicken, return crust and weld.
//!
//! Also here: the classifier of a plate pair's relative motion (converging,
//! diverging, sliding), shared by option (B) and by the present pair-mix
//! field the report reads (`present_pairs`).
//!
//! The world is the wrapped n x n torus of coarse cells; velocities are
//! mm/yr in (x, z); a plate's rigid motion is a translation plus a spin about
//! its pivot (`Plate::velocity_at`), the planar form of an Euler pole.

use std::collections::BTreeMap;

use crate::hash::{hash, unit_f32};
use crate::torus::{components, neighbours4, open_land, wrap_offset};

use super::history_params::{Late, LatePlace};

const SALT_LATE: u64 = 0x574c_4154; // "WLAT"
const SALT_LATE_CENTRES: u64 = 0x574c_4345; // "WLCE"
const SALT_LATE_MIX: u64 = 0x574c_4d58; // "WLMX"

/// A plate pair's relative motion across their boundary, packed in
/// `present_pairs` as a 4-bit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PairClass {
    /// The plates close on each other across the boundary.
    Converging = 1,
    /// They move apart.
    Diverging = 2,
    /// They move along it.
    Sliding = 3,
    /// Their relative speed is under `STILL_MM_YR`.
    Still = 4,
}

impl PairClass {
    /// The class of a 4-bit code (`None` for 0, no boundary).
    pub fn from_code(code: u8) -> Option<PairClass> {
        match code {
            1 => Some(PairClass::Converging),
            2 => Some(PairClass::Diverging),
            3 => Some(PairClass::Sliding),
            4 => Some(PairClass::Still),
            _ => None,
        }
    }
}

/// Relative motion within this angle of the boundary line counts as
/// sliding, degrees. At 30 the classes split the circle of directions in
/// three equal parts (sliding: 30 degrees either side of the line in both
/// senses, 120 in all; converging and diverging 120 each), so a world of
/// uniformly random relative motions reads 1/3, 1/3, 1/3.
pub const SLIDE_DEG: f64 = 30.0;
/// Relative speed under which a pair counts as still, mm/yr: one tenth of
/// the 10 mm/yr floor of the motion band.
pub const STILL_MM_YR: f64 = 1.0;

/// The class of relative velocity `rel` = v_b - v_a (mm/yr) across a
/// boundary whose unit normal `normal` points from plate a to plate b: still
/// under `STILL_MM_YR`; sliding when the motion lies within `SLIDE_DEG` of the
/// boundary line; else converging when b closes on a (the normal component
/// is negative), diverging otherwise.
pub fn classify_pair(rel: (f64, f64), normal: (f64, f64)) -> PairClass {
    let speed = (rel.0 * rel.0 + rel.1 * rel.1).sqrt();
    if speed < STILL_MM_YR {
        return PairClass::Still;
    }
    let across = rel.0 * normal.0 + rel.1 * normal.1;
    if across.abs() < speed * libm::sin(SLIDE_DEG.to_radians()) {
        PairClass::Sliding
    } else if across < 0.0 {
        PairClass::Converging
    } else {
        PairClass::Diverging
    }
}

/// Half-width, cells, of the window over which `local_normal` estimates a
/// boundary's direction: 7 x 7 cells, about 34 km at the default width.
const NORMAL_REACH: i64 = 3;

/// The unit normal from plate `a` to plate `b` at the edge between cell `c`
/// (of `a`) and its neighbour, on the `n`-cell torus: the sum of the offsets
/// of the cells of `b` minus those of `a` within `NORMAL_REACH`, so a
/// diagonal boundary gets a diagonal normal; `fallback` (the edge's own axis)
/// when they cancel.
fn local_normal(
    plate_id: &[u8],
    n: usize,
    c: usize,
    (a, b): (u8, u8),
    fallback: (f64, f64),
) -> (f64, f64) {
    let (ci, cj) = ((c % n) as i64, (c / n) as i64);
    let wrap = |k: i64| k.rem_euclid(n as i64) as usize;
    // The window is centred on the edge's midpoint: half a cell along the
    // fallback axis.
    let (hx, hz) = (0.5 * fallback.0, 0.5 * fallback.1);
    let (mut sx, mut sz) = (0.0, 0.0);
    for dj in -NORMAL_REACH..=NORMAL_REACH + 1 {
        for di in -NORMAL_REACH..=NORMAL_REACH + 1 {
            let (ox, oz) = (di as f64 - hx, dj as f64 - hz);
            if ox.abs() > NORMAL_REACH as f64 + 0.5 || oz.abs() > NORMAL_REACH as f64 + 0.5 {
                continue;
            }
            let id = plate_id[wrap(cj + dj) * n + wrap(ci + di)];
            let s = if id == b {
                1.0
            } else if id == a {
                -1.0
            } else {
                0.0
            };
            sx += s * ox;
            sz += s * oz;
        }
    }
    let len = (sx * sx + sz * sz).sqrt();
    if len > 1e-9 {
        (sx / len, sz / len)
    } else {
        fallback
    }
}

/// Every plate boundary of `plate_id` (n x n, wrapped) classed by the
/// relative motion across it: per cell, the class code of the edge to its
/// east neighbour in the low four bits and of the edge to its south
/// neighbour in the high four (0 where the neighbour is on the same plate).
/// `velocity(id, x, z)` is plate `id`'s velocity at point (x, z), mm/yr; the
/// boundary normal comes from `local_normal`. Each edge is one cell long, so
/// a diagonal boundary counts as a staircase, about 1.27 times its length
/// for every class alike.
pub fn present_pairs(
    plate_id: &[u8],
    n: usize,
    velocity: &dyn Fn(u8, f64, f64) -> (f64, f64),
) -> Vec<u8> {
    let mut out = vec![0u8; n * n];
    for c in 0..n * n {
        let [_, east, _, south] = neighbours4(c, n);
        let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
        let a = plate_id[c];
        for (shift, nb, axis) in [(0u8, east, (1.0, 0.0)), (4u8, south, (0.0, 1.0))] {
            let b = plate_id[nb];
            if b == a {
                continue;
            }
            let (mx, mz) = (x + 0.5 * axis.0, z + 0.5 * axis.1);
            let (va, vb) = (velocity(a, mx, mz), velocity(b, mx, mz));
            let normal = local_normal(plate_id, n, c, (a, b), axis);
            let class = classify_pair((vb.0 - va.0, vb.1 - va.1), normal);
            out[c] |= (class as u8) << shift;
        }
    }
    out
}

/// One plate's motion from the reorganisation to the present: velocity,
/// mm/yr, and spin (`Plate::omega`, mm/yr per km of radius).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LateMotion {
    pub vx: f64,
    pub vz: f64,
    pub omega: f64,
}

/// What the options read of one plate at the reorganisation.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlateState {
    /// Owned cells; 0 for a plate with no crust left.
    pub cells: f64,
    /// Centroid of its owned cells, and of its continental crust (coarse
    /// cells, wrapped means).
    pub centroid: (f64, f64),
    pub continental_centroid: Option<(f64, f64)>,
    /// Its pivot's reach to the farthest raster corner, km
    /// (`Plate::spin_reach`).
    pub reach_km: f64,
}

/// The world at the reorganisation step.
pub struct LateWorld<'a> {
    pub salt: u64,
    pub n: usize,
    /// Coarse cell side, km.
    pub km_per_cell: f64,
    /// The composite's plate id, crust type and crust age (Myr), n x n.
    pub plate_id: &'a [u8],
    pub continental: &'a [bool],
    pub age_myr: &'a [f64],
    pub plates: &'a [PlateState],
    /// The supercontinent's centre and the planned playable window's centre
    /// (coarse cells).
    pub old_centre: (f64, f64),
    pub window: (f64, f64),
    /// Where the centres of (D) stand (`history.late_place`, plan 02.6-10).
    pub place: LatePlace,
}

/// What the reorganisation drew, for the report.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LateDiag {
    pub late: Option<Late>,
    /// History time of the reorganisation, Myr.
    pub start_myr: f64,
    /// (D) the new divergence centres (coarse cells).
    pub centres: Vec<(f64, f64)>,
    /// (B) the boundary length (cells) assigned to each class (converging,
    /// diverging, sliding) and the length the solved velocities give each
    /// class, at the reorganisation.
    pub mix_assigned: [f64; 3],
    pub mix_solved: [f64; 3],
}

/// A unit draw keyed by the world salt, an option's salt and `i`.
fn draw(salt: u64, key: u64, i: u64) -> f64 {
    f64::from(unit_f32(hash(salt, key, 0, 0, i)))
}

/// Every plate's late motion under `late` (`None` for `attractors` and
/// `none`, which draw nothing), with what the report shows of it.
pub fn late_motions(late: Late, w: &LateWorld<'_>) -> Option<(Vec<LateMotion>, LateDiag)> {
    let mut diag = LateDiag {
        late: Some(late),
        ..LateDiag::default()
    };
    let motions = match late {
        Late::Attractors | Late::None => return None,
        Late::Poles => poles(w),
        Late::Mix => {
            let (m, assigned, solved) = mix(w, MIX_TARGET);
            diag.mix_assigned = assigned;
            diag.mix_solved = solved;
            m
        }
        Late::SlabPull => slab_pull(w),
        Late::Centres => {
            let centres = placed_centres(w);
            let m = away_from_centres(w, &centres);
            diag.centres = centres;
            m
        }
        Late::PolesPull => {
            let (a, c) = (poles(w), slab_pull(w));
            a.iter()
                .zip(&c)
                .enumerate()
                .map(|(i, (a, c))| poles_pull(w, i as u64, a, c))
                .collect()
        }
        Late::CentresPull => {
            let centres = placed_centres(w);
            let (d, c) = (away_from_centres(w, &centres), slab_pull(w));
            diag.centres = centres;
            d.iter()
                .zip(&c)
                .map(|(d, c)| LateMotion {
                    vx: 0.5 * (d.vx + c.vx),
                    vz: 0.5 * (d.vz + c.vz),
                    omega: 0.0,
                })
                .collect()
        }
    };
    Some((motions, diag))
}

/// (A) New poles: speeds from `POLES_MM_YR.0` to `.1`, half from a seeded
/// draw and half from the plate's size rank (the largest plate at the slow
/// end of that half, the smallest at the fast end), as Earth's large plates
/// are slower; headings seeded; spin up to `POLES_SPIN_SHARE` of the speed at
/// the farthest corner (twice the history's `SPIN_SHARE`: a new pole is a new
/// rotation, not only a new heading).
pub const POLES_MM_YR: (f64, f64) = (20.0, 80.0);
pub const POLES_SPIN_SHARE: f64 = 0.2;

fn poles(w: &LateWorld<'_>) -> Vec<LateMotion> {
    let live: Vec<usize> = (0..w.plates.len())
        .filter(|&i| w.plates[i].cells > 0.0)
        .collect();
    // Size rank among the live plates: 0 for the smallest, 1 the largest.
    let mut by_size = live.clone();
    by_size.sort_by(|&a, &b| {
        w.plates[a]
            .cells
            .total_cmp(&w.plates[b].cells)
            .then(a.cmp(&b))
    });
    let mut rank = vec![0.0; w.plates.len()];
    let span = (by_size.len().max(2) - 1) as f64;
    for (k, &i) in by_size.iter().enumerate() {
        rank[i] = k as f64 / span;
    }
    (0..w.plates.len())
        .map(|i| {
            if w.plates[i].cells <= 0.0 {
                return LateMotion::default();
            }
            let r = |j: u64| draw(w.salt, SALT_LATE, 4 * i as u64 + j);
            let speed = POLES_MM_YR.0
                + (POLES_MM_YR.1 - POLES_MM_YR.0) * (0.5 * r(1) + 0.5 * (1.0 - rank[i]));
            let angle = std::f64::consts::TAU * r(0);
            let reach = w.plates[i].reach_km;
            LateMotion {
                vx: speed * libm::cos(angle),
                vz: speed * libm::sin(angle),
                omega: if reach > 0.0 {
                    (2.0 * r(2) - 1.0) * POLES_SPIN_SHARE * speed / reach
                } else {
                    0.0
                },
            }
        })
        .collect()
}

/// A pair of plates (lower id first), the weight of their boundary and the
/// relative velocity (mm/yr) asked of it.
type WantedPair = ((u8, u8), f64, (f64, f64));

/// One boundary between two plates, summed over its edges.
#[derive(Debug, Clone, Copy, Default)]
struct PairEdge {
    /// Edges (cells of boundary).
    length: f64,
    /// Sum of the edges' axis normals from the lower plate to the higher.
    normal: (f64, f64),
    /// Sums of the circular coordinates of the edges, for the boundary's
    /// wrapped centre.
    cos_x: f64,
    sin_x: f64,
    cos_z: f64,
    sin_z: f64,
}

/// Every pair of plates sharing a boundary on `plate_id`, lower id first.
fn pair_edges(plate_id: &[u8], n: usize) -> BTreeMap<(u8, u8), PairEdge> {
    let mut out: BTreeMap<(u8, u8), PairEdge> = BTreeMap::new();
    let tau = std::f64::consts::TAU;
    for c in 0..n * n {
        let [_, east, _, south] = neighbours4(c, n);
        let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
        for (nb, axis) in [(east, (1.0, 0.0)), (south, (0.0, 1.0))] {
            let (a, b) = (plate_id[c], plate_id[nb]);
            if a == b {
                continue;
            }
            let sign = if a < b { 1.0 } else { -1.0 };
            let e = out.entry((a.min(b), a.max(b))).or_default();
            e.length += 1.0;
            e.normal.0 += sign * axis.0;
            e.normal.1 += sign * axis.1;
            let (mx, mz) = (x + 0.5 * axis.0, z + 0.5 * axis.1);
            e.cos_x += libm::cos(tau * mx / n as f64);
            e.sin_x += libm::sin(tau * mx / n as f64);
            e.cos_z += libm::cos(tau * mz / n as f64);
            e.sin_z += libm::sin(tau * mz / n as f64);
        }
    }
    out
}

impl PairEdge {
    fn unit_normal(&self) -> (f64, f64) {
        let len = (self.normal.0 * self.normal.0 + self.normal.1 * self.normal.1).sqrt();
        if len > 1e-9 {
            (self.normal.0 / len, self.normal.1 / len)
        } else {
            (1.0, 0.0)
        }
    }

    fn centre(&self, n: usize) -> (f64, f64) {
        let side = n as f64;
        let at =
            |c: f64, s: f64| (libm::atan2(s, c) / std::f64::consts::TAU * side).rem_euclid(side);
        (at(self.cos_x, self.sin_x), at(self.cos_z, self.sin_z))
    }
}

/// The quarter of the domain `at` lies in, split at the planned window's
/// centre lines and the lines opposite them (so each quarter holds one
/// quarter of the playable square): 0 north-west, 1 north-east, 2
/// south-west, 3 south-east.
pub fn quarter(window: (f64, f64), at: (f64, f64), side: f64) -> usize {
    let east = wrap_offset(window.0, at.0, side) >= 0.0;
    let south = wrap_offset(window.1, at.1, side) >= 0.0;
    usize::from(east) + 2 * usize::from(south)
}

/// (B)'s target mix by boundary length: converging, diverging, sliding.
pub const MIX_TARGET: [f64; 3] = [0.4, 0.3, 0.3];
/// The relative speed (B) asks of every assigned pair, mm/yr.
pub const MIX_MM_YR: f64 = 40.0;
/// Fastest plate (B) allows, mm/yr: faster solved plates are scaled back to
/// it.
pub const MIX_MAX_MM_YR: f64 = 90.0;
/// Weight pulling every plate's velocity toward rest in (B)'s least squares,
/// as a share of the mean boundary length per plate: it fixes the free common
/// translation and keeps plates with conflicting pairs from running away.
pub const MIX_RIDGE: f64 = 0.05;

/// (B) Assigned boundary mix toward `target`. Every pair of plates sharing a
/// boundary is assigned a class, in a seeded order, to the class whose share
/// of the boundary length in the pair's quarter (`quarter` of the boundary's
/// wrapped centre) is furthest below its target; it then asks for a relative
/// velocity of `MIX_MM_YR` toward the other plate (converging), away from it
/// (diverging) or along the boundary in a seeded sense (sliding). The plate
/// velocities minimise the length-weighted squared misfit of every pair's
/// relative velocity plus `MIX_RIDGE` times the squared velocities, solved
/// exactly (Cholesky) per axis. No spin. Returns the motions, the assigned
/// length per class and the length the solved motions give each class.
fn mix(w: &LateWorld<'_>, target: [f64; 3]) -> (Vec<LateMotion>, [f64; 3], [f64; 3]) {
    let side = w.n as f64;
    let count = w.plates.len();
    let edges = pair_edges(w.plate_id, w.n);
    let mut pairs: Vec<((u8, u8), PairEdge)> = edges.into_iter().collect();
    pairs.sort_by_key(|&((a, b), _)| {
        (
            hash(w.salt, SALT_LATE_MIX, i32::from(a), i32::from(b), 0),
            a,
            b,
        )
    });
    let mut total = [0.0; 4];
    for (_, e) in &pairs {
        total[quarter(w.window, e.centre(w.n), side)] += e.length;
    }
    let mut assigned_q = [[0.0; 3]; 4];
    let mut assigned = [0.0; 3];
    let mut wanted: Vec<WantedPair> = Vec::with_capacity(pairs.len());
    for &((a, b), e) in &pairs {
        let q = quarter(w.window, e.centre(w.n), side);
        let mut best = (f64::NEG_INFINITY, 0usize);
        for k in 0..3 {
            let deficit = target[k] * total[q] - assigned_q[q][k];
            if deficit > best.0 {
                best = (deficit, k);
            }
        }
        let k = best.1;
        assigned_q[q][k] += e.length;
        assigned[k] += e.length;
        let nrm = e.unit_normal();
        let rel = match k {
            0 => (-MIX_MM_YR * nrm.0, -MIX_MM_YR * nrm.1),
            1 => (MIX_MM_YR * nrm.0, MIX_MM_YR * nrm.1),
            _ => {
                let sense = if hash(w.salt, SALT_LATE_MIX, i32::from(a), i32::from(b), 1) & 1 == 0 {
                    1.0
                } else {
                    -1.0
                };
                (-sense * MIX_MM_YR * nrm.1, sense * MIX_MM_YR * nrm.0)
            }
        };
        wanted.push(((a, b), e.length, rel));
    }
    let velocities = solve_relative(count, &wanted, MIX_RIDGE);
    let motions: Vec<LateMotion> = velocities
        .iter()
        .enumerate()
        .map(|(i, &(vx, vz))| {
            if w.plates[i].cells <= 0.0 {
                return LateMotion::default();
            }
            let s = (vx * vx + vz * vz).sqrt();
            let k = if s > MIX_MAX_MM_YR {
                MIX_MAX_MM_YR / s
            } else {
                1.0
            };
            LateMotion {
                vx: k * vx,
                vz: k * vz,
                omega: 0.0,
            }
        })
        .collect();
    let mut solved = [0.0; 3];
    for &((a, b), e) in &pairs {
        let (va, vb) = (motions[usize::from(a)], motions[usize::from(b)]);
        match classify_pair((vb.vx - va.vx, vb.vz - va.vz), e.unit_normal()) {
            PairClass::Converging => solved[0] += e.length,
            PairClass::Diverging => solved[1] += e.length,
            PairClass::Sliding => solved[2] += e.length,
            PairClass::Still => {}
        }
    }
    (motions, assigned, solved)
}

/// The velocities v (mm/yr, per plate) minimising sum over `wanted` pairs
/// (a, b, weight, rel) of weight |v_b - v_a - rel|^2 plus `ridge` times the
/// mean weight per plate times sum |v_i|^2: a weighted graph Laplacian plus a
/// ridge, solved per axis by Cholesky (positive definite for any ridge above
/// 0). Deterministic: a fixed order of every operation.
fn solve_relative(count: usize, wanted: &[WantedPair], ridge: f64) -> Vec<(f64, f64)> {
    if count == 0 {
        return Vec::new();
    }
    let total: f64 = wanted.iter().map(|w| w.1).sum();
    let lambda = ridge * (2.0 * total / count as f64).max(1.0);
    let mut m = vec![0.0; count * count];
    let (mut bx, mut bz) = (vec![0.0; count], vec![0.0; count]);
    for i in 0..count {
        m[i * count + i] = lambda;
    }
    for &((a, b), weight, rel) in wanted {
        let (a, b) = (usize::from(a), usize::from(b));
        if a >= count || b >= count {
            continue;
        }
        m[a * count + a] += weight;
        m[b * count + b] += weight;
        m[a * count + b] -= weight;
        m[b * count + a] -= weight;
        bx[b] += weight * rel.0;
        bx[a] -= weight * rel.0;
        bz[b] += weight * rel.1;
        bz[a] -= weight * rel.1;
    }
    let l = cholesky(&m, count);
    let vx = cholesky_solve(&l, count, &bx);
    let vz = cholesky_solve(&l, count, &bz);
    vx.into_iter().zip(vz).collect()
}

/// The lower Cholesky factor of the `k` x `k` symmetric positive definite
/// row-major matrix `m`.
fn cholesky(m: &[f64], k: usize) -> Vec<f64> {
    let mut l = vec![0.0; k * k];
    for i in 0..k {
        for j in 0..=i {
            let mut s = m[i * k + j];
            for p in 0..j {
                s -= l[i * k + p] * l[j * k + p];
            }
            l[i * k + j] = if i == j {
                s.max(1e-12).sqrt()
            } else {
                s / l[j * k + j]
            };
        }
    }
    l
}

fn cholesky_solve(l: &[f64], k: usize, b: &[f64]) -> Vec<f64> {
    let mut y = vec![0.0; k];
    for i in 0..k {
        let mut s = b[i];
        for p in 0..i {
            s -= l[i * k + p] * y[p];
        }
        y[i] = s / l[i * k + i];
    }
    let mut x = vec![0.0; k];
    for i in (0..k).rev() {
        let mut s = y[i];
        for p in i + 1..k {
            s -= l[p * k + i] * x[p];
        }
        x[i] = s / l[i * k + i];
    }
    x
}

/// (C) Slab pull. Speeds from `PULL_MM_YR.0` (no trench: ridge push and
/// drag only) to `.1` (a trench share of `PULL_FULL_SHARE` of the plate's
/// boundary or more), as on Earth plates with attached slabs move fastest.
/// A trench edge is one where the plate's own ocean floor meets another
/// plate's continent (the ocean floor goes down there); a ridge edge one
/// where its ocean floor younger than `RIDGE_YOUNG_MYR` meets another plate's
/// ocean floor. The heading is the sum of the unit normals of its trench
/// edges (toward the other plate) less `RIDGE_PUSH` times those of its ridge
/// edges (so away from the ridge); a plate with neither, or whose sum
/// cancels, keeps a seeded heading at the slow end.
pub const PULL_MM_YR: (f64, f64) = (20.0, 80.0);
pub const PULL_FULL_SHARE: f64 = 0.3;
pub const RIDGE_YOUNG_MYR: f64 = 15.0;
pub const RIDGE_PUSH: f64 = 0.5;

fn slab_pull(w: &LateWorld<'_>) -> Vec<LateMotion> {
    let n = w.n;
    let count = w.plates.len();
    let mut pull = vec![(0.0, 0.0); count];
    let mut trench = vec![0.0; count];
    let mut perimeter = vec![0.0; count];
    for c in 0..n * n {
        let [_, east, _, south] = neighbours4(c, n);
        for (nb, axis) in [(east, (1.0, 0.0)), (south, (0.0, 1.0))] {
            let (a, b) = (w.plate_id[c], w.plate_id[nb]);
            if a == b {
                continue;
            }
            // Each side of the edge in turn, its normal toward the other.
            for (own, oc, nc, sign) in [(a, c, nb, 1.0), (b, nb, c, -1.0)] {
                let i = usize::from(own);
                if i >= count {
                    continue;
                }
                perimeter[i] += 1.0;
                let nrm = (sign * axis.0, sign * axis.1);
                if !w.continental[oc] && w.continental[nc] {
                    trench[i] += 1.0;
                    pull[i].0 += nrm.0;
                    pull[i].1 += nrm.1;
                } else if !w.continental[oc]
                    && !w.continental[nc]
                    && w.age_myr[oc] < RIDGE_YOUNG_MYR
                {
                    pull[i].0 -= RIDGE_PUSH * nrm.0;
                    pull[i].1 -= RIDGE_PUSH * nrm.1;
                }
            }
        }
    }
    (0..count)
        .map(|i| {
            if w.plates[i].cells <= 0.0 {
                return LateMotion::default();
            }
            let share = if perimeter[i] > 0.0 {
                trench[i] / perimeter[i]
            } else {
                0.0
            };
            let speed =
                PULL_MM_YR.0 + (PULL_MM_YR.1 - PULL_MM_YR.0) * (share / PULL_FULL_SHARE).min(1.0);
            let (px, pz) = pull[i];
            let len = (px * px + pz * pz).sqrt();
            let heading = if len > 1e-9 {
                (px / len, pz / len)
            } else {
                let angle = std::f64::consts::TAU * draw(w.salt, SALT_LATE, 4 * i as u64 + 3);
                (libm::cos(angle), libm::sin(angle))
            };
            LateMotion {
                vx: speed * heading.0,
                vz: speed * heading.1,
                omega: 0.0,
            }
        })
        .collect()
}

/// (A)+(C): the slab-pull heading turned by a seeded angle of up to
/// `POLES_PULL_TURN_DEG` either side, at the mean of the two speeds, with
/// (A)'s spin: the trenches set the broad sense, the seed varies it.
pub const POLES_PULL_TURN_DEG: f64 = 45.0;

fn poles_pull(w: &LateWorld<'_>, i: u64, a: &LateMotion, c: &LateMotion) -> LateMotion {
    let (sa, sc) = (
        (a.vx * a.vx + a.vz * a.vz).sqrt(),
        (c.vx * c.vx + c.vz * c.vz).sqrt(),
    );
    if sc <= 0.0 {
        return *a;
    }
    let turn = (2.0 * draw(w.salt, SALT_LATE, 4 * i + 3) - 1.0) * POLES_PULL_TURN_DEG.to_radians();
    let (ct, st) = (libm::cos(turn), libm::sin(turn));
    let (hx, hz) = (c.vx / sc, c.vz / sc);
    let speed = 0.5 * (sa + sc);
    LateMotion {
        vx: speed * (ct * hx - st * hz),
        vz: speed * (st * hx + ct * hz),
        omega: a.omega * speed / sa.max(1e-9),
    }
}

/// (D) How many late centres: 2 or 3, seeded.
pub const CENTRES_COUNT: (usize, usize) = (2, 3);
/// The centres stand at least this share of the side apart from each other
/// and from the old supercontinent centre (wrapped distance).
pub const CENTRES_APART: f64 = 0.25;
pub const CENTRES_FROM_OLD: f64 = 0.2;
/// Candidates drawn inside the planned window (its half-side
/// `world_layout::WINDOW_HALF_FRAC`, so the new boundaries form on the map),
/// the first that keep the distances taken.
const CENTRES_TRIES: u64 = 256;
/// Speeds away from the nearest centre, mm/yr: from `.0` at the centre to
/// `.1` at `CENTRES_REACH` of the side and beyond (homologous, as dispersal:
/// neighbours on the same side of a centre part).
pub const CENTRES_MM_YR: (f64, f64) = (20.0, 70.0);
pub const CENTRES_REACH: f64 = 0.25;

fn wrapped_distance(a: (f64, f64), b: (f64, f64), side: f64) -> f64 {
    let (dx, dz) = (wrap_offset(a.0, b.0, side), wrap_offset(a.1, b.1, side));
    (dx * dx + dz * dz).sqrt()
}

/// (D)'s centres: a seeded count in `CENTRES_COUNT`, each the first seeded
/// candidate inside the planned window at least `CENTRES_APART` of the side
/// from the centres taken and `CENTRES_FROM_OLD` from the old supercontinent
/// centre; if none of `CENTRES_TRIES` qualifies, the candidate farthest from
/// them all.
pub fn late_centres(w: &LateWorld<'_>) -> Vec<(f64, f64)> {
    let side = w.n as f64;
    let half = super::world_layout::WINDOW_HALF_FRAC * side;
    let span = CENTRES_COUNT.1 - CENTRES_COUNT.0 + 1;
    let count = CENTRES_COUNT.0
        + ((draw(w.salt, SALT_LATE_CENTRES, 0) * span as f64) as usize).min(span - 1);
    let mut centres: Vec<(f64, f64)> = Vec::with_capacity(count);
    let mut key = 1u64;
    for _ in 0..count {
        let mut best: Option<((f64, f64), f64)> = None;
        let mut taken = None;
        for _ in 0..CENTRES_TRIES {
            let at = (
                (w.window.0 + (2.0 * draw(w.salt, SALT_LATE_CENTRES, key) - 1.0) * half)
                    .rem_euclid(side),
                (w.window.1 + (2.0 * draw(w.salt, SALT_LATE_CENTRES, key + 1) - 1.0) * half)
                    .rem_euclid(side),
            );
            key += 2;
            let from_old = wrapped_distance(at, w.old_centre, side);
            let from_taken = centres
                .iter()
                .map(|&c| wrapped_distance(at, c, side))
                .fold(f64::INFINITY, f64::min);
            if from_old >= CENTRES_FROM_OLD * side && from_taken >= CENTRES_APART * side {
                taken = Some(at);
                break;
            }
            let score = from_old.min(from_taken);
            if best.is_none_or(|b| score > b.1) {
                best = Some((at, score));
            }
        }
        if let Some(at) = taken.or(best.map(|b| b.0)) {
            centres.push(at);
        }
    }
    centres
}

/// (D)'s centres where `w.place` puts them (plan 02.6-10): today's seeded
/// ones ([`late_centres`]), the planned window's centre alone (`window`), or
/// today's plus one on each of the largest necks ([`neck_centres`]).
pub fn placed_centres(w: &LateWorld<'_>) -> Vec<(f64, f64)> {
    match w.place {
        LatePlace::Seeded => late_centres(w),
        LatePlace::Window => vec![w.window],
        LatePlace::Necks => {
            let mut centres = late_centres(w);
            centres.extend(neck_centres(w));
            centres
        }
    }
}

/// `history.late_place = necks` (plan 02.6-10, option (c)): land bridges
/// narrower than this are necks, km. Twice the "not fused" measure's
/// `NECK_KM`: 15 Myr before the present the bridges the measure later cuts
/// are still closing, and a bridge of 100 km between pieces of 250,000 km2 or
/// more (each at least 500 km across) is still a neck.
pub const LATE_NECK_KM: f64 = 100.0;
/// A neck counts when the second-largest piece it joins holds at least this
/// much continental crust, km2: the stranded-terrane weld's size
/// (`TERRANE_WELD_KM2`), so a neck that only ties on a terrane, which welds
/// anyway, is left alone.
pub const LATE_NECK_PIECE_KM2: f64 = 250_000.0;
/// At most this many neck centres, the necks with the largest smaller piece
/// first (the most land a split would part), each at least
/// `LATE_NECKS_APART` of the side from those taken.
pub const LATE_NECKS_MAX: usize = 3;
pub const LATE_NECKS_APART: f64 = 0.1;

/// The centres of the largest necks of the continental crust at the
/// reorganisation: the continental mask opened at `LATE_NECK_KM`
/// (`torus::open_land`) falls into pieces; a neck is a 4-connected patch of
/// what the opening removed that touches (4-neighbours) two or more pieces.
/// Each neck is scored by the cells of the second-largest piece it touches,
/// kept when that is at least `LATE_NECK_PIECE_KM2`; the best
/// `LATE_NECKS_MAX` at least `LATE_NECKS_APART` of the side apart give their
/// wrapped centroid (ties: the neck whose first cell comes first in row-major
/// order). Deterministic from the world at the step; no draw.
pub fn neck_centres(w: &LateWorld<'_>) -> Vec<(f64, f64)> {
    let n = w.n;
    let opened = open_land(w.continental, n, w.km_per_cell, LATE_NECK_KM);
    let (piece, pieces) = components(&opened, n);
    let mut size = vec![0usize; pieces as usize];
    for &p in piece.iter().filter(|&&p| p != u32::MAX) {
        size[p as usize] += 1;
    }
    let neck: Vec<bool> = w
        .continental
        .iter()
        .zip(&opened)
        .map(|(&c, &o)| c && !o)
        .collect();
    let (label, count) = components(&neck, n);
    let mut touched: Vec<std::collections::BTreeSet<u32>> =
        vec![std::collections::BTreeSet::new(); count as usize];
    let tau = std::f64::consts::TAU;
    let side = n as f64;
    // Per neck: cells and circular sums of x and z (wrapped centroid).
    let mut sums = vec![[0.0f64; 5]; count as usize];
    for (c, &l) in label.iter().enumerate() {
        if l == u32::MAX {
            continue;
        }
        for nc in neighbours4(c, n) {
            if piece[nc] != u32::MAX {
                touched[l as usize].insert(piece[nc]);
            }
        }
        let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
        let s = &mut sums[l as usize];
        s[0] += 1.0;
        s[1] += libm::cos(tau * x / side);
        s[2] += libm::sin(tau * x / side);
        s[3] += libm::cos(tau * z / side);
        s[4] += libm::sin(tau * z / side);
    }
    let cell_km2 = w.km_per_cell * w.km_per_cell;
    let at = |c: f64, s: f64| (libm::atan2(s, c) / tau * side).rem_euclid(side);
    // (score, label): the second-largest touched piece, cells.
    let mut necks: Vec<(usize, u32)> = touched
        .iter()
        .enumerate()
        .filter_map(|(l, t)| {
            let mut sizes: Vec<usize> = t.iter().map(|&p| size[p as usize]).collect();
            sizes.sort_unstable_by(|a, b| b.cmp(a));
            let second = *sizes.get(1)?;
            (second as f64 * cell_km2 >= LATE_NECK_PIECE_KM2).then_some((second, l as u32))
        })
        .collect();
    necks.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut centres: Vec<(f64, f64)> = Vec::new();
    for (_, l) in necks {
        if centres.len() == LATE_NECKS_MAX {
            break;
        }
        let s = sums[l as usize];
        let c = (at(s[1], s[2]), at(s[3], s[4]));
        if centres
            .iter()
            .all(|&t| wrapped_distance(c, t, side) >= LATE_NECKS_APART * side)
        {
            centres.push(c);
        }
    }
    centres
}

/// Every plate moving away from the nearest of `centres` (its continental
/// centroid if it has continent, else its centroid), at a speed growing with
/// the distance (`CENTRES_MM_YR`, `CENTRES_REACH`); no spin.
fn away_from_centres(w: &LateWorld<'_>, centres: &[(f64, f64)]) -> Vec<LateMotion> {
    let side = w.n as f64;
    w.plates
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if p.cells <= 0.0 || centres.is_empty() {
                return LateMotion::default();
            }
            let at = p.continental_centroid.unwrap_or(p.centroid);
            let mut best = (f64::INFINITY, centres[0]);
            for &c in centres {
                let d = wrapped_distance(c, at, side);
                if d < best.0 {
                    best = (d, c);
                }
            }
            let (d, c) = best;
            let (dx, dz) = (wrap_offset(c.0, at.0, side), wrap_offset(c.1, at.1, side));
            let heading = if d > 1e-9 {
                (dx / d, dz / d)
            } else {
                let angle = std::f64::consts::TAU * draw(w.salt, SALT_LATE, 4 * i as u64 + 3);
                (libm::cos(angle), libm::sin(angle))
            };
            let speed = CENTRES_MM_YR.0
                + (CENTRES_MM_YR.1 - CENTRES_MM_YR.0) * (d / (CENTRES_REACH * side)).min(1.0);
            LateMotion {
                vx: speed * heading.0,
                vz: speed * heading.1,
                omega: 0.0,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pair_classifier_reads_head_on_apart_and_sideways() {
        // Plate b east of plate a: the normal from a to b points east.
        let east = (1.0, 0.0);
        // b moving west into a: converging.
        assert_eq!(classify_pair((-40.0, 0.0), east), PairClass::Converging);
        // b moving east away: diverging.
        assert_eq!(classify_pair((40.0, 0.0), east), PairClass::Diverging);
        // b moving north along the boundary: sliding.
        assert_eq!(classify_pair((0.0, -40.0), east), PairClass::Sliding);
        // 20 degrees off the boundary line is still sliding, 40 is not.
        let at = |deg: f64| {
            let r = deg.to_radians();
            (-40.0 * libm::sin(r), 40.0 * libm::cos(r))
        };
        assert_eq!(classify_pair(at(20.0), east), PairClass::Sliding);
        assert_eq!(classify_pair(at(40.0), east), PairClass::Converging);
        assert_eq!(classify_pair((0.3, 0.2), east), PairClass::Still);
    }

    /// Two plates split by a vertical line at x = 8 on a 16-cell torus (and
    /// at the wrap): `present_pairs` classes both boundaries by the motion.
    #[test]
    fn present_pairs_class_every_edge_of_a_boundary() {
        let n = 16;
        let plate_id: Vec<u8> = (0..n * n).map(|c| u8::from(c % n >= 8)).collect();
        // Plate 1 moving west: closing on plate 0 across x = 8, opening
        // across the wrap at x = 0.
        let v = |id: u8, _: f64, _: f64| if id == 1 { (-30.0, 0.0) } else { (0.0, 0.0) };
        let pairs = present_pairs(&plate_id, n, &v);
        let east = |c: usize| PairClass::from_code(pairs[c] & 0xf);
        for z in 0..n {
            assert_eq!(east(z * n + 7), Some(PairClass::Converging));
            assert_eq!(east(z * n + 15), Some(PairClass::Diverging));
            assert_eq!(east(z * n + 3), None);
            assert_eq!(pairs[z * n + 3] >> 4, 0);
        }
    }

    /// A 4 x 4 grid of square plates on a 64-cell torus.
    fn grid_world(n: usize, k: usize) -> (Vec<u8>, Vec<PlateState>) {
        let size = n / k;
        let plate_id: Vec<u8> = (0..n * n)
            .map(|c| ((c / n / size) * k + (c % n) / size) as u8)
            .collect();
        let plates = (0..k * k)
            .map(|p| {
                let (px, pz) = ((p % k) as f64, (p / k) as f64);
                let centre = ((px + 0.5) * size as f64, (pz + 0.5) * size as f64);
                PlateState {
                    cells: (size * size) as f64,
                    centroid: centre,
                    continental_centroid: Some(centre),
                    reach_km: 100.0,
                }
            })
            .collect();
        (plate_id, plates)
    }

    fn world<'a>(
        salt: u64,
        n: usize,
        plate_id: &'a [u8],
        continental: &'a [bool],
        age: &'a [f64],
        plates: &'a [PlateState],
    ) -> LateWorld<'a> {
        LateWorld {
            salt,
            n,
            km_per_cell: 4.8,
            plate_id,
            continental,
            age_myr: age,
            plates,
            old_centre: (0.0, 0.0),
            window: (n as f64 / 2.0, n as f64 / 2.0),
            place: LatePlace::Seeded,
        }
    }

    /// Plan 02.6-10: two continents of 110 x 110 cells (4.8 km, about 280,000
    /// km2 each) joined by a neck 8 cells (38 km) wide and 30 long: one neck
    /// centre, on the neck; the continents apart, none. `seeded` keeps
    /// today's centres, `window` takes the window's centre alone, `necks`
    /// adds the neck's to today's, and every placement is deterministic.
    #[test]
    fn late_centres_stand_where_the_place_says() {
        let n = 300;
        let blobs = |neck: bool| -> Vec<bool> {
            (0..n * n)
                .map(|c| {
                    let (x, z) = (c % n, c / n);
                    let blob = (20..130).contains(&z)
                        && ((20..130).contains(&x) || (160..270).contains(&x));
                    blob || (neck && (130..160).contains(&x) && (70..78).contains(&z))
                })
                .collect()
        };
        let (plate_id, plates) = grid_world(n, 4);
        let age = vec![50.0; n * n];
        let joined = blobs(true);
        let w = world(7, n, &plate_id, &joined, &age, &plates);
        let necks = neck_centres(&w);
        assert_eq!(necks.len(), 1, "{necks:?}");
        let (x, z) = necks[0];
        assert!(
            (x - 145.0).abs() < 2.0 && (z - 74.0).abs() < 2.0,
            "{necks:?}"
        );
        assert_eq!(neck_centres(&w), necks);
        let apart = blobs(false);
        assert!(neck_centres(&world(7, n, &plate_id, &apart, &age, &plates)).is_empty());

        let seeded = late_centres(&w);
        assert_eq!(placed_centres(&w), seeded);
        let window = LateWorld {
            place: LatePlace::Window,
            ..world(7, n, &plate_id, &joined, &age, &plates)
        };
        assert_eq!(placed_centres(&window), vec![(150.0, 150.0)]);
        let with_necks = LateWorld {
            place: LatePlace::Necks,
            ..world(7, n, &plate_id, &joined, &age, &plates)
        };
        let mut want = seeded.clone();
        want.extend(necks);
        assert_eq!(placed_centres(&with_necks), want);
        assert_eq!(placed_centres(&with_necks), placed_centres(&with_necks));
    }

    #[test]
    fn every_option_is_deterministic_for_a_seed() {
        let n = 64;
        let (plate_id, plates) = grid_world(n, 4);
        let continental: Vec<bool> = (0..n * n).map(|c| (c % n) % 16 < 8).collect();
        let age: Vec<f64> = (0..n * n).map(|c| (c % 7) as f64 * 5.0).collect();
        for late in [
            Late::Poles,
            Late::Mix,
            Late::SlabPull,
            Late::Centres,
            Late::PolesPull,
            Late::CentresPull,
        ] {
            let w = world(7, n, &plate_id, &continental, &age, &plates);
            let a = late_motions(late, &w).expect("draws");
            let b = late_motions(late, &w).expect("draws");
            assert_eq!(a, b, "{late:?}");
            let other = world(8, n, &plate_id, &continental, &age, &plates);
            let c = late_motions(late, &other).expect("draws");
            if matches!(
                late,
                Late::Poles | Late::Mix | Late::Centres | Late::PolesPull
            ) {
                assert_ne!(a.0, c.0, "{late:?} follows the seed");
            }
            for m in &a.0 {
                let s = (m.vx * m.vx + m.vz * m.vz).sqrt();
                assert!(s <= 100.0, "{late:?} {s}");
            }
        }
        let w = world(7, n, &plate_id, &continental, &age, &plates);
        assert!(late_motions(Late::Attractors, &w).is_none());
        assert!(late_motions(Late::None, &w).is_none());
    }

    /// (B) on a 4 x 4 grid of plates (32 boundaries of 16 edges each, 8 to a
    /// quarter): the assignment hits 40 / 30 / 30 within one pair per
    /// quarter, and the solved velocities give each class within 15 points of
    /// its target share of the boundary length.
    #[test]
    fn the_mix_hits_its_target_on_a_grid_of_plates() {
        let n = 64;
        let (plate_id, plates) = grid_world(n, 4);
        let continental = vec![false; n * n];
        let age = vec![50.0; n * n];
        for salt in [1u64, 2, 3] {
            let w = world(salt, n, &plate_id, &continental, &age, &plates);
            let (motions, assigned, solved) = mix(&w, MIX_TARGET);
            let total: f64 = assigned.iter().sum();
            assert_eq!(total, 32.0 * 16.0);
            for k in 0..3 {
                assert!(
                    (assigned[k] / total - MIX_TARGET[k]).abs() <= 4.0 * 16.0 / total + 1e-9,
                    "salt {salt} class {k}: assigned {assigned:?}"
                );
                assert!(
                    (solved[k] / total - MIX_TARGET[k]).abs() <= 0.15,
                    "salt {salt} class {k}: solved {solved:?}, assigned {assigned:?}"
                );
            }
            assert!(motions.iter().any(|m| m.vx != 0.0 || m.vz != 0.0));
        }
    }

    #[test]
    fn the_late_centres_stand_apart_and_away_from_the_old_centre() {
        let n = 1536;
        let (plate_id, plates) = (vec![0u8; n * n], vec![PlateState::default()]);
        let continental = vec![false; n * n];
        let age = vec![0.0; n * n];
        let side = n as f64;
        for salt in 1u64..=20 {
            let mut w = world(salt, n, &plate_id, &continental, &age, &plates);
            w.old_centre = (100.0, 900.0);
            w.window = (800.0, 700.0);
            let centres = late_centres(&w);
            assert!((2..=3).contains(&centres.len()), "salt {salt}");
            for (i, &a) in centres.iter().enumerate() {
                assert!(wrapped_distance(a, w.old_centre, side) >= CENTRES_FROM_OLD * side);
                for &b in &centres[i + 1..] {
                    assert!(
                        wrapped_distance(a, b, side) >= CENTRES_APART * side,
                        "salt {salt}"
                    );
                }
            }
        }
    }

    /// An oceanic plate whose ocean floor meets a continent on its east is
    /// pulled east, fast; a continental plate with no trench drifts slowly.
    #[test]
    fn slab_pull_heads_for_the_trench() {
        let n = 32;
        // Plate 0: x 0..16, oceanic; plate 1: x 16..32, continental on
        // 16..24 and old ocean floor on 24..32, so plate 0's only trench is
        // its east edge.
        let plate_id: Vec<u8> = (0..n * n).map(|c| u8::from(c % n >= 16)).collect();
        let continental: Vec<bool> = (0..n * n).map(|c| (16..24).contains(&(c % n))).collect();
        let age = vec![60.0; n * n];
        let state = PlateState {
            cells: 512.0,
            centroid: (8.0, 16.0),
            continental_centroid: None,
            reach_km: 100.0,
        };
        let plates = vec![state, state];
        let w = world(3, n, &plate_id, &continental, &age, &plates);
        let m = slab_pull(&w);
        assert!(m[0].vx > 0.0 && m[0].vz.abs() < 1e-9, "{:?}", m[0]);
        assert!((m[0].vx - PULL_MM_YR.1).abs() < 1e-9);
        let s1 = (m[1].vx * m[1].vx + m[1].vz * m[1].vz).sqrt();
        assert!((s1 - PULL_MM_YR.0).abs() < 1e-9, "{s1}");
    }
}
