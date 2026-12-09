//! Dome candidates on interior land (plan 02.8-02, criterion 5). Measurement
//! only: nothing here changes a world.
//!
//! Interior land is land whose setting is craton or platform, or relict belt
//! (`uplift::SETTINGS` 4 and 5). Its broad height is averaged onto cells of
//! about `DOME_CELL_KM` (a cell counts when most of it is interior land), then
//! smoothed over boxes `DOME_INNER_KM` and `DOME_OUTER_KM` across, each box
//! averaging only interior cells (`grid::exact_box_sum`), so belts and the sea
//! do not raise or lower the reference. A dome candidate is a connected group
//! of interior cells standing above their `DOME_OUTER_KM` mean, at least
//! `DOME_RISE_M` above it somewhere. It counts as a dome when it spans
//! `DOME_ACROSS_KM` (the longer side of its bounding box) and is a level
//! upland inside: the median relief of `DOME_RELIEF_WINDOW_KM` windows at the
//! broad cell over it is at most `DOME_RELIEF_M` (the level-upland rule).

use super::components;
use super::passes::PlayableGrid;
use crate::grid::exact_box_sum;

/// Side of the averaging cell, km.
pub const DOME_CELL_KM: f64 = 4.0;
/// The near and far smoothing boxes, km across.
pub const DOME_INNER_KM: f64 = 100.0;
pub const DOME_OUTER_KM: f64 = 400.0;
/// A candidate stands at least this far above its far mean somewhere, m. A
/// proposal: the plan's 300 m would miss a 400 m dome 400 km across, which
/// stands only about 225 m above its own 400 km mean.
pub const DOME_RISE_M: f64 = 150.0;
/// A dome spans this range, km.
pub const DOME_ACROSS_KM: (f64, f64) = (200.0, 600.0);
/// Relief windows inside a dome are this wide, km ...
pub const DOME_RELIEF_WINDOW_KM: f64 = 10.0;
/// ... and their median relief is at most this, m.
pub const DOME_RELIEF_M: f64 = 300.0;
/// At most this many relief windows are read per candidate (evenly strided).
const RELIEF_SAMPLES: usize = 4096;

/// One dome candidate.
#[derive(Debug, Clone, PartialEq)]
pub struct DomeCandidate {
    pub across_km: f64,
    pub area_km2: f64,
    /// Largest height above the far mean, m.
    pub rise_m: f64,
    /// Median relief of the windows over it, m.
    pub relief_m: f64,
    /// Share of its interior land that is relict belt (the rest craton or
    /// platform).
    pub relict_share: f64,
}

impl DomeCandidate {
    pub fn is_dome(&self) -> bool {
        (DOME_ACROSS_KM.0..=DOME_ACROSS_KM.1).contains(&self.across_km)
            && self.relief_m <= DOME_RELIEF_M
    }
}

/// The dome candidates of `g`, in row-major order of their first cell.
pub fn dome_candidates(g: &PlayableGrid) -> Vec<DomeCandidate> {
    let n = g.n;
    let f = ((DOME_CELL_KM / g.cell_km).round() as usize).max(1);
    let m = n / f;
    let cell_km = f as f64 * g.cell_km;
    let interior = |i: usize| g.land(i) && (g.setting[i] == 4 || g.setting[i] == 5);
    let mut weight = vec![0.0; m * m];
    let mut value = vec![0.0; m * m];
    // Interior and relict broad cells of each coarse cell.
    let mut counts = vec![(0u32, 0u32); m * m];
    for zc in 0..m {
        for xc in 0..m {
            let (mut count, mut sum) = (0usize, 0.0);
            for z in zc * f..(zc + 1) * f {
                for x in xc * f..(xc + 1) * f {
                    let i = z * n + x;
                    if interior(i) {
                        count += 1;
                        sum += f64::from(g.height[i]);
                        counts[zc * m + xc].1 += u32::from(g.setting[i] == 5);
                    }
                }
            }
            counts[zc * m + xc].0 = count as u32;
            if 2 * count > f * f {
                weight[zc * m + xc] = 1.0;
                value[zc * m + xc] = sum / count as f64;
            }
        }
    }
    let smooth = |km: f64| {
        let r = ((km / 2.0) / cell_km).round() as usize;
        let sums = exact_box_sum(&value, m, m, r);
        let counts = exact_box_sum(&weight, m, m, r);
        sums.iter()
            .zip(&counts)
            .map(|(&s, &c)| if c > 0.0 { s / c } else { 0.0 })
            .collect::<Vec<f64>>()
    };
    let (near, far) = (smooth(DOME_INNER_KM), smooth(DOME_OUTER_KM));
    let rise: Vec<f64> = near.iter().zip(&far).map(|(a, b)| a - b).collect();
    let up: Vec<bool> = (0..m * m)
        .map(|c| weight[c] > 0.0 && rise[c] > 0.0)
        .collect();
    let half = ((DOME_RELIEF_WINDOW_KM / 2.0) / g.cell_km).round() as usize;
    components(&up, m, m)
        .into_iter()
        .filter_map(|comp| {
            let peak = comp.cells.iter().map(|&c| rise[c]).fold(f64::MIN, f64::max);
            if peak < DOME_RISE_M {
                return None;
            }
            let (mut x0, mut x1, mut z0, mut z1) = (usize::MAX, 0, usize::MAX, 0);
            for &c in &comp.cells {
                let (x, z) = (c % m, c / m);
                (x0, x1, z0, z1) = (x0.min(x), x1.max(x), z0.min(z), z1.max(z));
            }
            let stride = comp.cells.len().div_ceil(RELIEF_SAMPLES);
            let mut reliefs: Vec<f32> = comp
                .cells
                .iter()
                .step_by(stride)
                .filter_map(|&c| {
                    let (cx, cz) = ((c % m) * f + f / 2, (c / m) * f + f / 2);
                    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                    for z in cz.saturating_sub(half)..=(cz + half).min(n - 1) {
                        for x in cx.saturating_sub(half)..=(cx + half).min(n - 1) {
                            let i = z * n + x;
                            if g.land(i) {
                                lo = lo.min(g.height[i]);
                                hi = hi.max(g.height[i]);
                            }
                        }
                    }
                    (hi >= lo).then_some(hi - lo)
                })
                .collect();
            reliefs.sort_by(f32::total_cmp);
            let relief_m = reliefs
                .get(reliefs.len().saturating_sub(1) / 2)
                .map_or(0.0, |&r| f64::from(r));
            let (all, relict) = comp.cells.iter().fold((0u64, 0u64), |(a, r), &c| {
                (a + u64::from(counts[c].0), r + u64::from(counts[c].1))
            });
            Some(DomeCandidate {
                across_km: ((x1 - x0).max(z1 - z0) + 1) as f64 * cell_km,
                area_km2: comp.cells.len() as f64 * cell_km * cell_km,
                rise_m: peak,
                relief_m,
                relict_share: if all > 0 {
                    relict as f64 / all as f64
                } else {
                    0.0
                },
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1,000 km square of 4 km interior cells at 500 m, plus `bump(x, z)`
    /// in km from the centre.
    fn grid(bump: impl Fn(f64, f64) -> f64) -> PlayableGrid {
        let n = 250;
        let mut height = Vec::with_capacity(n * n);
        for z in 0..n {
            for x in 0..n {
                let (dx, dz) = (
                    (x as f64 + 0.5) * 4.0 - 500.0,
                    (z as f64 + 0.5) * 4.0 - 500.0,
                );
                height.push((500.0 + bump(dx, dz)) as f32);
            }
        }
        PlayableGrid {
            n,
            cell_km: 4.0,
            height,
            code: vec![0; n * n],
            setting: vec![4; n * n],
        }
    }

    #[test]
    fn a_gaussian_dome_400_km_across_is_found_and_a_plain_is_not() {
        // 400 m high, sigma 100 km: 400 km across at two sigma either side.
        let g = grid(|x, z| 400.0 * libm::exp(-(x * x + z * z) / (2.0 * 100.0 * 100.0)));
        let found = dome_candidates(&g);
        assert_eq!(found.len(), 1, "{found:?}");
        let d = &found[0];
        assert!(d.is_dome(), "{d:?}");
        assert!(d.rise_m > DOME_RISE_M && d.rise_m < 400.0, "{}", d.rise_m);
        assert!(d.relief_m < 50.0, "{}", d.relief_m);
        assert_eq!(d.relict_share, 0.0);
        assert!(dome_candidates(&grid(|_, _| 0.0)).is_empty());
    }

    #[test]
    fn a_rough_bump_is_a_candidate_but_not_a_dome() {
        // The same dome with a 600 m checkerboard on 4 km cells.
        let mut g = grid(|x, z| 400.0 * libm::exp(-(x * x + z * z) / (2.0 * 100.0 * 100.0)));
        for (i, h) in g.height.iter_mut().enumerate() {
            if (i % 250 + i / 250) % 2 == 0 {
                *h += 600.0;
            }
        }
        let found = dome_candidates(&g);
        assert!(!found.is_empty());
        assert!(found.iter().all(|d| !d.is_dome()), "{found:?}");
    }
}
