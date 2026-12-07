//! Belt bodies (plan 02.7-05; KINEMATIC-REPLAN 7.1, 7.2 item 4; DEC-P25-08,
//! DEC-P25-21): how high and how wide each collision belt's body stands, at
//! every step from the history's crust thickness to the broad height, and how
//! much convergence each collision absorbed.
//!
//! Every field is read on the playable square at the coarse history cell
//! (4.8 km): the history's thickness, the three crust steps of
//! [`domain_body_steps`] (Airy on the raw thickness, the smoothed crust
//! fields, the world flexure), the broad height averaged over the broad cells
//! of each coarse cell, and the body, that height (sea at 0 m) smoothed to
//! [`BODY_SMOOTH_KM`] at half maximum, the preview's pin-back window. A belt is
//! one collision episode: its seed cells are the coarse cells of the square
//! that carry its event id and the collision code, less those the border
//! drowns (taper at least one half: the border band, and the land the coast
//! cut leaves out). Its peak is the p90 of a
//! field over the seeds, its median the p50; its width is that of the patch
//! at or above half the peak grown from the seeds ([`width_cells`]). The
//! absorbed convergence of a collision is the overlap thickening the
//! proportional contact rule placed from its pair's consumed crust within
//! [`ATTRIBUTE_KM`] of its seeds, over the crust it was cut from
//! ([`ABSORBED_CRUST_KM`]). All of it is measurement and moves no world bit.

use crate::erosion::Grid;
use crate::params::COARSE_CELL_BLOCKS;
use crate::stages::broad::domain_body_steps;
use crate::stages::tectonics::history::EventKind;
use crate::torus;
use crate::world::World;
use crate::world::preview::{smooth, smooth_box_cells};

/// The steps a belt's body is read at, in order.
pub const STEPS: [&str; 5] = [
    "raw Airy",
    "smoothed crust",
    "flexed",
    "broad height",
    "body",
];
/// Width at half maximum the body is smoothed to, km: the preview's pin-back
/// window (`preview.smooth_km`), so "body" means what the preview holds.
pub const BODY_SMOOTH_KM: f64 = 40.0;
/// A belt is measured when it has at least this many seed cells in the
/// square (about 230 km2).
pub const MIN_SEEDS: usize = 10;
/// The half-peak patch grows at most this far from the seeds, km, so a belt
/// on a plateau does not take the whole continent.
pub const REACH_KM: f64 = 300.0;
/// Overlap thickening counts toward the nearest belt within this distance,
/// km: twice the frozen stiff radius (`history.stiff_radius_km`, 100 km), so
/// a belt collects what its contact placed on both sides.
pub const ATTRIBUTE_KM: f64 = 200.0;
/// Thickness of the crust the overlaps consumed, km: the continental
/// thickness the history starts from (`tectonics.continental_thickness_m`).
/// Absorbed convergence is the placed volume over it.
pub const ABSORBED_CRUST_KM: f64 = 35.0;
/// Thickness the excess volume is counted above, m (the same 35 km).
pub const BASE_THICKNESS_M: f64 = 35_000.0;

/// One field of a belt: peak (p90 over the seeds), median and width.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StepBody {
    pub peak_m: f32,
    pub median_m: f32,
    pub width_km: f32,
}

/// One collision belt.
#[derive(Debug, Clone, PartialEq)]
pub struct BeltBody {
    pub event: u16,
    pub plates: (u8, u8),
    /// Still in contact on the history's last step.
    pub active: bool,
    /// Time the episode lasted, and since it ended, Myr.
    pub contact_myr: f64,
    pub ended_myr: f64,
    /// Seed cells in the square.
    pub seeds: usize,
    /// p90 and p50 over the seeds of the crust the broad pass floated (the
    /// belt bodies' under `belts.body = sheet`, else the history's), km.
    pub thickness_km: [f32; 2],
    /// p90 of the history's own thickness over the seeds, km.
    pub history_thickness_km: f32,
    /// The summit: p99 over the seeds of the highest broad cell of each
    /// seed's coarse cell, m (body plus local relief, before erosion).
    pub summit_m: f32,
    /// Each of `STEPS`, in order. The raw Airy step's width is the width at
    /// half the thickness excess over the reference that floats at sea level.
    pub steps: [StepBody; 5],
    /// Overlap thickening placed from the pair's consumed crust within
    /// `ATTRIBUTE_KM` of the seeds (before relaxation), km3.
    pub placed_km3: f64,
    /// `placed_km3` over `ABSORBED_CRUST_KM`: shortening times length, km2.
    pub absorbed_km2: f64,
    /// Present excess crust over `BASE_THICKNESS_M` on the cells nearest the
    /// belt within `ATTRIBUTE_KM`, km3.
    pub excess_km3: f64,
}

/// The body audit of a world.
#[derive(Debug, Clone, PartialEq)]
pub struct BodyAudit {
    pub belts: Vec<BeltBody>,
    /// Coarse cell side, km.
    pub cell_km: f64,
    /// Of the continental crust the overlaps consumed: the share placed as
    /// thickening, the share returned to the mantle, and of that the share
    /// still counted as the stiff rule's virtual fill.
    pub placed_share: f64,
    pub returned_share: f64,
    pub fill_share: f64,
}

/// Nearest-rank quantile of `values` (reordered); 0 when empty.
fn quantile(values: &mut [f64], q: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let k = ((values.len() - 1) as f64 * q).round() as usize;
    *values.select_nth_unstable_by(k, f64::total_cmp).1
}

/// The width, in cells, of the patch of `field` (m x m, row-major) at or
/// above `threshold` grown from `seeds` through 4-neighbours, at most `reach`
/// steps from a seed: four times the mean distance of its cells to the
/// patch's edge (the distance to the nearest cell outside, less half a
/// cell). A straight strip `w` cells wide reads `w`. 0 when no seed is at or
/// above the threshold.
pub fn width_cells(field: &[f64], m: usize, seeds: &[usize], threshold: f64, reach: usize) -> f64 {
    let mut depth = vec![u32::MAX; m * m];
    let mut queue = std::collections::VecDeque::new();
    for &s in seeds {
        if field[s] >= threshold && depth[s] == u32::MAX {
            depth[s] = 0;
            queue.push_back(s);
        }
    }
    if queue.is_empty() {
        return 0.0;
    }
    let (mut x0, mut x1, mut z0, mut z1) = (m, 0, m, 0);
    let mut cells = Vec::new();
    while let Some(c) = queue.pop_front() {
        cells.push(c);
        let (x, z) = (c % m, c / m);
        (x0, x1, z0, z1) = (x0.min(x), x1.max(x), z0.min(z), z1.max(z));
        if depth[c] as usize >= reach {
            continue;
        }
        let next = [
            (x > 0).then(|| c - 1),
            (x + 1 < m).then(|| c + 1),
            (z > 0).then(|| c - m),
            (z + 1 < m).then(|| c + m),
        ];
        for nb in next.into_iter().flatten() {
            if depth[nb] == u32::MAX && field[nb] >= threshold {
                depth[nb] = depth[c] + 1;
                queue.push_back(nb);
            }
        }
    }
    // The patch in a square box with a ring of outside cells around it.
    let side = (x1 - x0).max(z1 - z0) + 3;
    let mut outside = vec![true; side * side];
    for &c in &cells {
        let (x, z) = (c % m - x0 + 1, c / m - z0 + 1);
        outside[z * side + x] = false;
    }
    let d = crate::stages::tectonics::rules::distance_transform(&outside, side);
    let sum: f64 = cells
        .iter()
        .map(|&c| d[(c / m - z0 + 1) * side + c % m - x0 + 1] - 0.5)
        .sum();
    4.0 * sum / cells.len() as f64
}

/// Spearman rank correlation of `x` and `y` (ties at their mean rank); 0
/// with fewer than 3 pairs or a constant side.
pub fn spearman(x: &[f64], y: &[f64]) -> f64 {
    fn ranks(v: &[f64]) -> Vec<f64> {
        let mut order: Vec<usize> = (0..v.len()).collect();
        order.sort_by(|&a, &b| v[a].total_cmp(&v[b]).then(a.cmp(&b)));
        let mut r = vec![0.0; v.len()];
        let mut i = 0;
        while i < order.len() {
            let mut j = i;
            while j + 1 < order.len() && v[order[j + 1]] == v[order[i]] {
                j += 1;
            }
            for &k in &order[i..=j] {
                r[k] = (i + j) as f64 / 2.0 + 1.0;
            }
            i = j + 1;
        }
        r
    }
    if x.len() < 3 || x.len() != y.len() {
        return 0.0;
    }
    let (rx, ry) = (ranks(x), ranks(y));
    let mean = (x.len() as f64 + 1.0) / 2.0;
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (a, b) in rx.iter().zip(&ry) {
        sxy += (a - mean) * (b - mean);
        sxx += (a - mean) * (a - mean);
        syy += (b - mean) * (b - mean);
    }
    if sxx > 0.0 && syy > 0.0 {
        sxy / (sxx * syy).sqrt()
    } else {
        0.0
    }
}

/// The body audit of `world`; `None` when its domain is not 2-3-5 smooth (the
/// flexure needs it).
pub fn body_audit(world: &World) -> Option<BodyAudit> {
    let h = &world.history;
    let present = &h.present;
    let n = h.n;
    let geometry = &world.config.spec.geometry;
    let m = geometry.coarse_cells() as usize;
    let cell_km = h.cell_m / 1000.0;
    let (ox, oz) = (
        (world.crop.offset_blocks.0 / COARSE_CELL_BLOCKS) as usize,
        (world.crop.offset_blocks.1 / COARSE_CELL_BLOCKS) as usize,
    );
    // The domain cell under square cell (i, j).
    let dom = |s: usize| ((s / m + oz) % n) * n + (s % m + ox) % n;
    // The crust the broad pass floated: the belt bodies' when `belts.body`
    // spread it, else the history's own.
    let crust_m: &[f64] = if world.broad.body_thickness_m.is_empty() {
        &present.thickness
    } else {
        &world.broad.body_thickness_m
    };
    let steps = domain_body_steps(h, &world.config.broad.crust, crust_m)?;

    // The broad height averaged over the broad cells whose centres lie in
    // each coarse cell of the square.
    let broad = &world.broad;
    let cells = broad.spec.cells as usize;
    let cb = broad.spec.cell_blocks;
    let apron = (-broad.spec.origin / cb) as usize;
    let nb = geometry.broad_cells() as usize;
    let (mut sum, mut count) = (vec![0.0f64; m * m], vec![0u32; m * m]);
    let mut top = vec![f64::MIN; m * m];
    for z in 0..nb {
        let j = ((z as i64 * cb + cb / 2) / COARSE_CELL_BLOCKS) as usize;
        for x in 0..nb {
            let i = ((x as i64 * cb + cb / 2) / COARSE_CELL_BLOCKS) as usize;
            if i < m && j < m {
                let v = f64::from(broad.height[(apron + z) * cells + apron + x]);
                sum[j * m + i] += v;
                count[j * m + i] += 1;
                top[j * m + i] = top[j * m + i].max(v);
            }
        }
    }
    let height: Vec<f64> = sum
        .iter()
        .zip(&count)
        .map(|(&s, &k)| if k > 0 { s / f64::from(k) } else { 0.0 })
        .collect();
    let grid = Grid {
        width: m,
        height: m,
        spacing_m: h.cell_m,
    };
    let at_sea_zero: Vec<f64> = height.iter().map(|&v| v.max(0.0)).collect();
    let body = smooth(
        &grid,
        &at_sea_zero,
        smooth_box_cells(BODY_SMOOTH_KM * 1000.0, h.cell_m),
    );
    let square = |field: &[f64]| (0..m * m).map(|s| field[dom(s)]).collect::<Vec<f64>>();
    let fields: [Vec<f64>; 5] = [
        square(&steps.raw),
        square(&steps.smoothed),
        square(&steps.flexed),
        height,
        body,
    ];

    // Seeds: collision-coded cells of each collision episode, on the domain.
    let collision = EventKind::Collision.code();
    let events: Vec<_> = h
        .events
        .iter()
        .filter(|e| e.kind == EventKind::Collision)
        .collect();
    let seed_mask: Vec<bool> = (0..n * n)
        .map(|c| present.orogeny_type[c] == collision && present.event_id[c] != 0)
        .collect();
    // Placed overlap thickening and present excess, by the nearest seed's
    // event within `ATTRIBUTE_KM`.
    let mut placed = vec![0.0f64; usize::from(u16::MAX) + 1];
    let mut excess = vec![0.0f64; usize::from(u16::MAX) + 1];
    let plates_of = |id: u16| {
        h.events
            .get(usize::from(id).wrapping_sub(1))
            .map(|e| (u16::from(e.plates.0), u16::from(e.plates.1)))
    };
    if seed_mask.iter().any(|&s| s) {
        let (distance, nearest) = torus::feature_transform(&seed_mask, n);
        let reach = ATTRIBUTE_KM / cell_km;
        let diag = h.contact_diag.as_ref();
        for c in 0..n * n {
            if distance[c] > reach {
                continue;
            }
            let id = present.event_id[nearest[c]];
            if h.crust_type[c] == crate::stages::tectonics::history::CONTINENTAL {
                excess[usize::from(id)] += (crust_m[c] - BASE_THICKNESS_M).max(0.0);
            }
            if let (Some(d), Some((a, b))) = (diag, plates_of(id)) {
                let src = d.placed_src[c];
                if src == a || src == b {
                    placed[usize::from(id)] += d.placed_near_m[c] + d.placed_far_m[c];
                }
            }
        }
    }
    let cell_km2 = cell_km * cell_km;

    let dt = h.t_end_myr / h.steps.max(1) as f64;
    let reach = (REACH_KM / cell_km).round() as usize;
    // Seeds the border drowns (the border band, and under the coast cut the
    // land it leaves out) are not part of the world's belts.
    let playable = geometry.playable_blocks;
    let centre = |k: usize| (k as i64 * COARSE_CELL_BLOCKS + COARSE_CELL_BLOCKS / 2) as f64;
    let mut seeds_of: Vec<Vec<usize>> = vec![Vec::new(); usize::from(u16::MAX) + 1];
    for s in 0..m * m {
        let c = dom(s);
        if seed_mask[c] && world.crop.taper(playable, centre(s % m), centre(s / m)) < 0.5 {
            seeds_of[usize::from(present.event_id[c])].push(s);
        }
    }
    let belts = events
        .iter()
        .filter(|e| seeds_of[usize::from(e.id)].len() >= MIN_SEEDS)
        .map(|e| {
            let seeds = &seeds_of[usize::from(e.id)];
            let mut thick: Vec<f64> = seeds.iter().map(|&s| crust_m[dom(s)]).collect();
            let thickness_km = [
                (quantile(&mut thick, 0.9) / 1000.0) as f32,
                (quantile(&mut thick, 0.5) / 1000.0) as f32,
            ];
            let mut own: Vec<f64> = seeds.iter().map(|&s| present.thickness[dom(s)]).collect();
            let history_thickness_km = (quantile(&mut own, 0.9) / 1000.0) as f32;
            let mut tops: Vec<f64> = seeds.iter().map(|&s| top[s]).collect();
            let summit_m = quantile(&mut tops, 0.99) as f32;
            let steps = std::array::from_fn(|k| {
                let f = &fields[k];
                let mut v: Vec<f64> = seeds.iter().map(|&s| f[s]).collect();
                let (peak, median) = (quantile(&mut v, 0.9), quantile(&mut v, 0.5));
                let width = if peak > 0.0 {
                    width_cells(f, m, seeds, 0.5 * peak, reach) * cell_km
                } else {
                    0.0
                };
                StepBody {
                    peak_m: peak as f32,
                    median_m: median as f32,
                    width_km: width as f32,
                }
            });
            let placed_km3 = placed[usize::from(e.id)] / 1000.0 * cell_km2;
            BeltBody {
                event: e.id,
                plates: e.plates,
                active: e.t_end_myr >= h.t_end_myr - 0.5 * dt,
                contact_myr: e.t_end_myr - e.t_start_myr,
                ended_myr: (h.t_end_myr - e.t_end_myr).max(0.0),
                seeds: seeds.len(),
                thickness_km,
                history_thickness_km,
                summit_m,
                steps,
                placed_km3,
                absorbed_km2: placed_km3 / ABSORBED_CRUST_KM,
                excess_km3: excess[usize::from(e.id)] / 1000.0 * cell_km2,
            }
        })
        .collect();
    let o = &h.overlap;
    let share = |v: f64| {
        if o.lost_m_cells > 0.0 {
            v / o.lost_m_cells
        } else {
            0.0
        }
    };
    Some(BodyAudit {
        belts,
        cell_km,
        placed_share: share(o.thickened_m_cells),
        returned_share: share(o.returned_m_cells),
        fill_share: share(o.fill_m_cells),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_reads_its_own_width_and_the_reach_bounds_it() {
        let m = 64;
        // A strip 9 cells wide along z, at or above the threshold.
        let field: Vec<f64> = (0..m * m)
            .map(|c| {
                if (20..29).contains(&(c % m)) {
                    1.0
                } else {
                    0.0
                }
            })
            .collect();
        let seeds: Vec<usize> = (0..m).map(|z| z * m + 24).collect();
        let w = width_cells(&field, m, &seeds, 0.5, 100);
        assert!((w - 9.0).abs() < 0.6, "{w}");
        // Reach 2 keeps 5 cells across.
        let w = width_cells(&field, m, &seeds, 0.5, 2);
        assert!((w - 5.0).abs() < 0.6, "{w}");
        // No seed at the threshold: no patch.
        assert_eq!(width_cells(&field, m, &seeds, 2.0, 100), 0.0);
    }

    #[test]
    fn spearman_reads_order_not_size() {
        let x = [1.0, 2.0, 3.0, 4.0];
        assert!((spearman(&x, &[10.0, 20.0, 300.0, 4000.0]) - 1.0).abs() < 1e-12);
        assert!((spearman(&x, &[4.0, 3.0, 2.0, 1.0]) + 1.0).abs() < 1e-12);
        assert_eq!(spearman(&x[..2], &[1.0, 2.0]), 0.0);
    }
}
