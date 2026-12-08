//! Rift floors (plan 02.7-07; KINEMATIC-REPLAN 7.1, 7.2 item 4): what the
//! history records on rift land (age, stretching, thickness), the floor
//! height the world draws today at each step, and what isostasy and the
//! stretching model (`world::rifts`) imply for it.
//!
//! Every field is read on the playable square at the coarse history cell
//! (4.8 km), as the belt-body audit (`report::body`) reads it. A rift cell
//! carries the rift code (3: continental rifting and back-arc extension) on
//! continental crust, in the square, not drowned by the border (taper under
//! one half). It is rift land when the broad height averaged over its broad
//! cells is above sea level. Its age is the history's `orogeny_age` (Myr
//! since it was last thinned); `beta` is the stretching the history recorded,
//! `exp(-strain)` from its summed pure-shear extension (`tectonics::rules`
//! `thin`: each step adds `thinned / before - 1`, so the sum is about
//! `ln(thinned / before)`, at most `beta` e). The steps:
//! - **Airy, history:** Airy isostasy on the history's own thinned crust,
//!   `(1 - rho_c / rho_m)(t - t_ref)` (the crust stage's reference, 33.35 km
//!   at sea level), no flexure or other term;
//! - **Airy, body:** the same on the crust the broad pass floated (the thin
//!   sheet's, which spreads crust for 20 Myr after the history);
//! - **crust stage:** the broad crust elevation (`Broad::base_elevation`:
//!   isostasy, flexure, swell, plateaus, the enclosed-water and shelf rules);
//! - **height:** the final broad height (relief's age smoothing and aprons,
//!   folds, noise, the relief cap);
//! - **around:** the mean height of land without the rift code within
//!   [`AROUND_KM`] (a box), so `height - around` is how far the floor lies
//!   below the land beside it (negative: a trough);
//! - **McKenzie:** the floor the stretching model gives, `Airy(t beta) - S_i -
//!   S_t(age)` (pre-rift crust `t beta`), air-loaded.
//!
//! Plan 02.7-08: under `rifts.shoulders = on`, the shoulders
//! (`world::rifts::shoulder_field`) on the land of the square by the age of
//! the rift they stand beside: what they add (footwall and hangingwall
//! sides), their matching rate, and the final height of their crest (within
//! [`CREST_KM`] of the border fault) against the rift floor of the same age.
//!
//! Measurement only; moves no world bit.

use crate::params::COARSE_CELL_BLOCKS;
use crate::stages::crust::{RHO_C, RHO_M};
use crate::stages::tectonics::history::{CONTINENTAL, EventKind};
use crate::world::World;
use crate::world::rifts::{initial_subsidence_m, shoulder_field, thermal_subsidence_m};

/// Half-side of the box "around" is read over, km.
pub const AROUND_KM: f64 = 50.0;
/// Lower edges of the age bins, Myr (the last bin is open).
pub const AGE_BINS_MYR: [f64; 5] = [0.0, 10.0, 30.0, 60.0, 150.0];

/// One rift land cell of the square.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RiftCell {
    /// Index in the square (row-major, `side` x `side`).
    pub square: usize,
    pub age_myr: f64,
    pub beta: f64,
    pub thickness_history_m: f64,
    pub thickness_body_m: f64,
    pub airy_history_m: f64,
    pub airy_body_m: f64,
    pub crust_m: f64,
    pub height_m: f64,
    /// Mean height of non-rift land within `AROUND_KM`; NaN where none.
    pub around_m: f64,
    pub mckenzie_m: f64,
    /// Whether most of its broad cells are land in a filled rift basin
    /// (`low_cause` rift, above sea level: `rifts.floor = stretch`'s fill).
    pub filled: bool,
}

/// p10, p50 and p90 of a column over the cells of a bin.
pub type Spread = [f64; 3];

/// The audit's numbers over one age bin (or all rift land).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RiftBin {
    /// `[lo, hi)` Myr; `hi` infinite for the last bin.
    pub age_myr: (f64, f64),
    /// Rift land cells, and rift cells of the square below sea level.
    pub land: usize,
    pub drowned: usize,
    /// Rift land cells in a filled rift basin.
    pub filled: usize,
    pub age: Spread,
    pub beta: Spread,
    pub thickness_history_km: Spread,
    pub thickness_body_km: Spread,
    pub airy_history_m: Spread,
    pub airy_body_m: Spread,
    pub crust_m: Spread,
    pub height_m: Spread,
    pub around_m: Spread,
    /// height - around.
    pub below_around_m: Spread,
    pub mckenzie_m: Spread,
}

/// Shoulder cells add at least this much, m.
pub const SHOULDER_MIN_M: f64 = 10.0;
/// A shoulder cell within this distance of the border fault is its crest, km.
pub const CREST_KM: f64 = 10.0;

/// The shoulders over one age bin of the rift they stand beside (or all), on
/// land of the square.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShoulderBin {
    /// `[lo, hi)` Myr; `hi` infinite for the last bin.
    pub age_myr: (f64, f64),
    /// Shoulder land cells, and how many of them are on a footwall side
    /// (footwall weight at least one half).
    pub land: usize,
    pub footwall: usize,
    /// What the shoulder adds, m, on footwall and hangingwall cells (p10,
    /// p50, p90), and the largest.
    pub added_footwall_m: Spread,
    pub added_hangingwall_m: Spread,
    pub added_max_m: f64,
    /// The matching rate, m/Myr.
    pub rate_m_myr: Spread,
    /// Final height of crest cells, footwall and hangingwall, m.
    pub crest_footwall_m: Spread,
    pub crest_hangingwall_m: Spread,
}

/// The shoulders of one world.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShoulderAudit {
    /// One per `AGE_BINS_MYR`, then all.
    pub bins: Vec<ShoulderBin>,
    /// What the shoulder adds on each coarse cell of the square, m (0 off
    /// shoulders), row-major `side` x `side`.
    pub added_m: Vec<f64>,
}

/// The rift audit of one world.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RiftAudit {
    /// Coarse cells a side of the square.
    pub side: usize,
    /// Land cells of the square (broad height above sea level, not drowned by
    /// the border).
    pub land: usize,
    pub cells: Vec<RiftCell>,
    /// One per `AGE_BINS_MYR`, then all rift land.
    pub bins: Vec<RiftBin>,
    /// The rift cells of the square below sea level: their `beta` and the
    /// history's crust, km (p10, p50, p90).
    pub drowned_beta: Spread,
    pub drowned_thickness_km: Spread,
    /// Under `rifts.shoulders = on`, the shoulders.
    pub shoulders: Option<ShoulderAudit>,
}

/// p10, p50, p90 (nearest rank) of `v`, NaN-free; zeros when empty.
fn spread(mut v: Vec<f64>) -> Spread {
    v.retain(|x| x.is_finite());
    if v.is_empty() {
        return [0.0; 3];
    }
    v.sort_by(f64::total_cmp);
    [0.1, 0.5, 0.9].map(|q| v[((v.len() - 1) as f64 * q).round() as usize])
}

/// Mean of `values` over `mask` in the (2 r + 1)^2 box of each cell of a
/// `side` x `side` grid, clipped at the edge; NaN where the box holds none.
fn masked_box_mean(values: &[f64], mask: &[bool], side: usize, r: usize) -> Vec<f64> {
    // Summed-area tables of the masked values and of the mask.
    let w = side + 1;
    let (mut sum, mut count) = (vec![0.0f64; w * w], vec![0u32; w * w]);
    for z in 0..side {
        for x in 0..side {
            let i = z * side + x;
            let (v, k) = if mask[i] { (values[i], 1) } else { (0.0, 0) };
            let at = (z + 1) * w + x + 1;
            sum[at] = v + sum[at - 1] + sum[at - w] - sum[at - w - 1];
            count[at] = k + count[at - 1] + count[at - w] - count[at - w - 1];
        }
    }
    (0..side * side)
        .map(|i| {
            let (x, z) = (i % side, i / side);
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(side));
            let (z0, z1) = (z.saturating_sub(r), (z + r + 1).min(side));
            let rect = |t: &dyn Fn(usize) -> f64| {
                t(z1 * w + x1) - t(z0 * w + x1) - t(z1 * w + x0) + t(z0 * w + x0)
            };
            let k = rect(&|j| f64::from(count[j]));
            if k > 0.0 {
                rect(&|j| sum[j]) / k
            } else {
                f64::NAN
            }
        })
        .collect()
}

/// The rift audit of `world` (module docs).
pub fn rift_audit(world: &World) -> RiftAudit {
    let h = &world.history;
    let present = &h.present;
    let n = h.n;
    let geometry = &world.config.spec.geometry;
    let m = geometry.coarse_cells() as usize;
    let (ox, oz) = (
        (world.crop.offset_blocks.0 / COARSE_CELL_BLOCKS) as usize,
        (world.crop.offset_blocks.1 / COARSE_CELL_BLOCKS) as usize,
    );
    let dom = |s: usize| ((s / m + oz) % n) * n + (s % m + ox) % n;
    let body: &[f64] = if world.broad.body_thickness_m.is_empty() {
        &present.thickness
    } else {
        &world.broad.body_thickness_m
    };
    let t_ref = f64::from(world.config.broad.crust.reference_thickness_m);
    let airy = |t: f64| (RHO_M - RHO_C) / RHO_M * (t - t_ref);

    // The broad height and crust elevation averaged over the broad cells
    // whose centres lie in each coarse cell of the square.
    let broad = &world.broad;
    let cells = broad.spec.cells as usize;
    let cb = broad.spec.cell_blocks;
    let apron = (-broad.spec.origin / cb) as usize;
    let nb = geometry.broad_cells() as usize;
    let mut sums = vec![[0.0f64; 2]; m * m];
    let mut count = vec![0u32; m * m];
    let mut basin = vec![0u32; m * m];
    const LOW_CAUSE_RIFT: u8 = 3;
    for z in 0..nb {
        let j = ((z as i64 * cb + cb / 2) / COARSE_CELL_BLOCKS) as usize;
        for x in 0..nb {
            let i = ((x as i64 * cb + cb / 2) / COARSE_CELL_BLOCKS) as usize;
            if i < m && j < m {
                let b = (apron + z) * cells + apron + x;
                let s = &mut sums[j * m + i];
                s[0] += f64::from(broad.height[b]);
                s[1] += f64::from(broad.base_elevation[b]);
                count[j * m + i] += 1;
                if broad.low_cause[b] == LOW_CAUSE_RIFT && broad.height[b] > 0.0 {
                    basin[j * m + i] += 1;
                }
            }
        }
    }
    let mean = |s: usize, k: usize| {
        if count[s] > 0 {
            sums[s][k] / f64::from(count[s])
        } else {
            0.0
        }
    };
    let height: Vec<f64> = (0..m * m).map(|s| mean(s, 0)).collect();
    let playable = geometry.playable_blocks;
    let centre = |k: usize| (k as i64 * COARSE_CELL_BLOCKS + COARSE_CELL_BLOCKS / 2) as f64;
    let kept: Vec<bool> = (0..m * m)
        .map(|s| world.crop.taper(playable, centre(s % m), centre(s / m)) < 0.5)
        .collect();
    let rift_code = EventKind::Rift.code();
    let rift: Vec<bool> = (0..m * m)
        .map(|s| {
            let c = dom(s);
            kept[s] && present.orogeny_type[c] == rift_code && h.crust_type[c] == CONTINENTAL
        })
        .collect();
    let land: Vec<bool> = (0..m * m).map(|s| kept[s] && height[s] > 0.0).collect();
    let quiet: Vec<bool> = (0..m * m).map(|s| land[s] && !rift[s]).collect();
    let r = (AROUND_KM * 1000.0 / h.cell_m).round() as usize;
    let around = masked_box_mean(&height, &quiet, m, r);

    let mut out = Vec::new();
    let mut drowned_ages = Vec::new();
    let (mut drowned_beta, mut drowned_km) = (Vec::new(), Vec::new());
    for s in 0..m * m {
        if !rift[s] {
            continue;
        }
        let c = dom(s);
        let age = present.orogeny_age[c].max(0.0);
        if !land[s] {
            drowned_ages.push(age);
            drowned_beta.push(libm::exp(-present.strain[c].min(0.0)));
            drowned_km.push(present.thickness[c] / 1000.0);
            continue;
        }
        let beta = libm::exp(-present.strain[c].min(0.0));
        let t = present.thickness[c];
        let pre = t * beta;
        out.push(RiftCell {
            square: s,
            age_myr: age,
            beta,
            thickness_history_m: t,
            thickness_body_m: body[c],
            airy_history_m: airy(t),
            airy_body_m: airy(body[c]),
            crust_m: mean(s, 1),
            height_m: height[s],
            around_m: around[s],
            mckenzie_m: airy(pre)
                - initial_subsidence_m(beta, pre)
                - thermal_subsidence_m(beta, age),
            filled: 2 * basin[s] > count[s],
        });
    }

    let bin = |lo: f64, hi: f64| {
        let of: Vec<&RiftCell> = out
            .iter()
            .filter(|c| c.age_myr >= lo && c.age_myr < hi)
            .collect();
        let col = |f: &dyn Fn(&RiftCell) -> f64| spread(of.iter().map(|c| f(c)).collect());
        RiftBin {
            age_myr: (lo, hi),
            land: of.len(),
            drowned: drowned_ages.iter().filter(|&&a| a >= lo && a < hi).count(),
            filled: of.iter().filter(|c| c.filled).count(),
            age: col(&|c| c.age_myr),
            beta: col(&|c| c.beta),
            thickness_history_km: col(&|c| c.thickness_history_m / 1000.0),
            thickness_body_km: col(&|c| c.thickness_body_m / 1000.0),
            airy_history_m: col(&|c| c.airy_history_m),
            airy_body_m: col(&|c| c.airy_body_m),
            crust_m: col(&|c| c.crust_m),
            height_m: col(&|c| c.height_m),
            around_m: col(&|c| c.around_m),
            below_around_m: col(&|c| c.height_m - c.around_m),
            mckenzie_m: col(&|c| c.mckenzie_m),
        }
    };
    let mut bins: Vec<RiftBin> = AGE_BINS_MYR
        .iter()
        .enumerate()
        .map(|(k, &lo)| {
            bin(
                lo,
                AGE_BINS_MYR.get(k + 1).copied().unwrap_or(f64::INFINITY),
            )
        })
        .collect();
    bins.push(bin(0.0, f64::INFINITY));

    // Plan 02.7-08: the shoulders, from the same field the broad pass drew.
    let rifts = &world.config.broad.rifts;
    let shoulders = rifts.has_shoulders().then(|| {
        let f = shoulder_field(h, rifts, world.config.spec.salt);
        let added_m: Vec<f64> = (0..m * m)
            .map(|s| if kept[s] { f.height_m[dom(s)] } else { 0.0 })
            .collect();
        let on: Vec<usize> = (0..m * m)
            .filter(|&s| land[s] && added_m[s] >= SHOULDER_MIN_M)
            .collect();
        let sbin = |lo: f64, hi: f64| {
            let of: Vec<usize> = on
                .iter()
                .copied()
                .filter(|&s| {
                    let a = f.age_myr[dom(s)];
                    a >= lo && a < hi
                })
                .collect();
            let fw = |s: usize| f.footwall[dom(s)] >= 0.5;
            let crest = |s: usize| f.distance_m[dom(s)] <= CREST_KM * 1000.0;
            let col = |keep: &dyn Fn(usize) -> bool, v: &dyn Fn(usize) -> f64| {
                spread(of.iter().copied().filter(|&s| keep(s)).map(v).collect())
            };
            ShoulderBin {
                age_myr: (lo, hi),
                land: of.len(),
                footwall: of.iter().filter(|&&s| fw(s)).count(),
                added_footwall_m: col(&fw, &|s| added_m[s]),
                added_hangingwall_m: col(&|s| !fw(s), &|s| added_m[s]),
                added_max_m: of.iter().map(|&s| added_m[s]).fold(0.0, f64::max),
                rate_m_myr: col(&|_| true, &|s| f.rate_m_myr[dom(s)]),
                crest_footwall_m: col(&|s| fw(s) && crest(s), &|s| height[s]),
                crest_hangingwall_m: col(&|s| !fw(s) && crest(s), &|s| height[s]),
            }
        };
        let mut bins: Vec<ShoulderBin> = AGE_BINS_MYR
            .iter()
            .enumerate()
            .map(|(k, &lo)| {
                sbin(
                    lo,
                    AGE_BINS_MYR.get(k + 1).copied().unwrap_or(f64::INFINITY),
                )
            })
            .collect();
        bins.push(sbin(0.0, f64::INFINITY));
        ShoulderAudit { bins, added_m }
    });
    RiftAudit {
        side: m,
        land: land.iter().filter(|&&l| l).count(),
        cells: out,
        bins,
        drowned_beta: spread(drowned_beta),
        drowned_thickness_km: spread(drowned_km),
        shoulders,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_masked_box_mean_counts_only_the_mask() {
        let side = 5;
        let values: Vec<f64> = (0..25).map(f64::from).collect();
        let mask: Vec<bool> = (0..25).map(|i| i % 2 == 0).collect();
        let m = masked_box_mean(&values, &mask, side, 1);
        // Cell 6's box holds cells 0, 1, 2, 5, 6, 7, 10, 11, 12; even: 0, 2, 6, 10, 12.
        assert!((m[6] - 30.0 / 5.0).abs() < 1e-12, "{}", m[6]);
        let none = masked_box_mean(&values, &[false; 25], side, 1);
        assert!(none.iter().all(|v| v.is_nan()));
        assert_eq!(spread(vec![f64::NAN, 3.0, 1.0, 2.0]), [1.0, 2.0, 3.0]);
    }
}
