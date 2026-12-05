//! Raster operations on a wrapped (toroidal) n x n grid, row-major, cell
//! `c = z * n + x`. The finite world is simulated as a torus: a cell on the
//! east edge borders the west edge, and the north edge borders the south, so
//! every world stage uses these instead of rules that stop at the box edge.
//! Every loop runs in a fixed order, so results are bit-identical on every
//! target.

use crate::grid::{bspline_weights, clamped_blend};
use crate::stages::tectonics::rules;

/// The 4-neighbours of cell `c` on the torus, in west, east, north, south order.
#[inline]
pub fn neighbours4(c: usize, n: usize) -> [usize; 4] {
    let (x, z) = (c % n, c / n);
    [
        if x == 0 { c + n - 1 } else { c - 1 },
        if x + 1 == n { c + 1 - n } else { c + 1 },
        if z == 0 { c + n * n - n } else { c - n },
        if z + 1 == n { x } else { c + n },
    ]
}

/// `v.rem_euclid(period)` for a positive `period`, bit for bit, without the
/// float remainder call when `v` lies within one period of `0..period`: there
/// the remainder is `v`, `v + period` or `v - period`, each of which the
/// remainder would produce exactly (the subtraction is exact for
/// `period <= v < 2 period`).
#[inline]
pub fn wrap_period(v: f64, period: f64) -> f64 {
    if (0.0..period).contains(&v) {
        v
    } else if v < 0.0 && v > -period {
        v + period
    } else if v >= period && v < 2.0 * period {
        v - period
    } else {
        v.rem_euclid(period)
    }
}

/// The shortest signed offset from `from` to `to` on a circle of length
/// `period`: in `-period / 2..=period / 2`.
pub fn wrap_offset(from: f64, to: f64, period: f64) -> f64 {
    let d = wrap_period(to - from, period);
    if d > 0.5 * period { d - period } else { d }
}

/// Exact wrapped Euclidean distance, in cells, from every cell to the nearest
/// `mask` cell, and the index of that cell (`usize::MAX` and infinite distance
/// when the mask is empty). The distance across the seam counts like any
/// other: the lower envelope runs over each line laid out three times.
pub fn feature_transform(mask: &[bool], n: usize) -> (Vec<f64>, Vec<usize>) {
    rules::feature_transform_periodic(mask, n)
}

/// The distance half of [`feature_transform`].
pub fn distance_transform(mask: &[bool], n: usize) -> Vec<f64> {
    feature_transform(mask, n).0
}

/// 4-connected components of `mask` on the torus, so a patch crossing the seam
/// is one component. Returns each cell's label (`u32::MAX` outside the mask)
/// and the number of components. Labels count up in row-major order of each
/// component's first cell.
pub fn components(mask: &[bool], n: usize) -> (Vec<u32>, u32) {
    let mut label = vec![u32::MAX; n * n];
    let mut count = 0u32;
    let mut stack = Vec::new();
    for start in 0..n * n {
        if !mask[start] || label[start] != u32::MAX {
            continue;
        }
        label[start] = count;
        stack.push(start);
        while let Some(c) = stack.pop() {
            for nc in neighbours4(c, n) {
                if mask[nc] && label[nc] == u32::MAX {
                    label[nc] = count;
                    stack.push(nc);
                }
            }
        }
        count += 1;
    }
    (label, count)
}

/// `land` (m x m torus of `cell_km` cells) with its land bridges narrower
/// than `neck_km` cut: a morphological opening by a disc of radius `neck_km
/// / 2` plus half a cell (the distance from a cell centre to the edge of a
/// neighbouring sea cell). Erosion keeps a land cell whose centre lies more
/// than that radius from every sea cell's centre; dilation by the same disc
/// gives back every cell within the radius of a kept one. So a neck of k
/// cells (k x `cell_km` wide) survives only when k x `cell_km` exceeds
/// `neck_km`; the opening is land everywhere.
pub fn open_land(land: &[bool], m: usize, cell_km: f64, neck_km: f64) -> Vec<bool> {
    let radius = 0.5 * neck_km / cell_km + 0.5;
    let sea: Vec<bool> = land.iter().map(|&l| !l).collect();
    let to_sea = distance_transform(&sea, m);
    let core: Vec<bool> = to_sea.iter().map(|&d| d > radius).collect();
    let to_core = distance_transform(&core, m);
    land.iter()
        .zip(&to_core)
        .map(|(&l, &d)| l && d <= radius)
        .collect()
}

/// `land` (m x m torus of `cell_km` cells) with its water narrower than
/// `gap_km` filled: the morphological closing dual to [`open_land`], the
/// complement of the sea opened by the same disc (radius `gap_km / 2` plus
/// half a cell). A strait or channel of k sea cells is filled unless k x
/// `cell_km` exceeds `gap_km`, and so is any patch of water with no cell
/// further than the radius from land (a small lake); every land cell stays
/// land.
pub fn close_water(land: &[bool], m: usize, cell_km: f64, gap_km: f64) -> Vec<bool> {
    let sea: Vec<bool> = land.iter().map(|&l| !l).collect();
    open_land(&sea, m, cell_km, gap_km)
        .iter()
        .map(|&s| !s)
        .collect()
}

/// Uniform cubic B-spline value of an n x n periodic field at world position
/// (`x`, `z`), in blocks from the field's origin, with `cell_blocks` blocks per
/// cell. Cell k's centre sits at (k + 0.5) `cell_blocks`. Taps wrap across the
/// seam, so the surface is as smooth there as anywhere inside. The same
/// weights and clamped blend as `grid::upsample_bspline` (along x first, then
/// z): a constant field samples to exactly that constant.
pub fn sample_bspline(field: &[f64], n: usize, cell_blocks: f64, x: f64, z: f64) -> f64 {
    sample_bspline_fields([field], n, cell_blocks, x, z)[0]
}

/// Sample co-located layers with the same periodic spline indices and weights.
pub(crate) fn sample_bspline_fields<const N: usize>(
    fields: [&[f64]; N],
    n: usize,
    cell_blocks: f64,
    x: f64,
    z: f64,
) -> [f64; N] {
    let taps = |p: f64| -> ([usize; 4], [f64; 4]) {
        let u = p / cell_blocks - 0.5;
        let base = u.floor();
        let t = u - base;
        let base = base as i64;
        let n = n as i64;
        let indices = [base - 1, base, base + 1, base + 2];
        let index = if base >= 1 && base < n - 2 {
            indices.map(|k| k as usize)
        } else {
            indices.map(|k| k.rem_euclid(n) as usize)
        };
        (index, bspline_weights(t))
    };
    let (xi, xw) = taps(x);
    let (zi, zw) = taps(z);
    let offsets = zi.map(|r| r * n);
    let [a, b, c, d] = xi;
    fields.map(|field| {
        let rows = offsets.map(|r| {
            clamped_blend(
                [field[r + a], field[r + b], field[r + c], field[r + d]],
                &xw,
            )
        });
        clamped_blend(rows, &zw)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::{hash, unit_f32};

    fn random_mask(n: usize, salt: u64, density: f32) -> Vec<bool> {
        (0..n * n)
            .map(|c| unit_f32(hash(11, salt, 0, 0, c as u64)) < density)
            .collect()
    }

    /// Brute-force wrapped Euclidean distance to the nearest mask cell.
    fn brute(mask: &[bool], n: usize) -> Vec<f64> {
        let w = n as f64;
        (0..n * n)
            .map(|c| {
                let (x, z) = ((c % n) as f64, (c / n) as f64);
                (0..n * n)
                    .filter(|&s| mask[s])
                    .map(|s| {
                        let dx = wrap_offset(x, (s % n) as f64, w);
                        let dz = wrap_offset(z, (s / n) as f64, w);
                        (dx * dx + dz * dz).sqrt()
                    })
                    .fold(f64::INFINITY, f64::min)
            })
            .collect()
    }

    #[test]
    fn wrap_period_equals_rem_euclid_bit_for_bit() {
        let mut values = vec![
            0.0,
            -0.0,
            1e-300,
            -1e-300,
            -1e-17,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ];
        for period in [180.0, 1536.0, 0.1, 7.3] {
            for k in -3..=3 {
                let edge = f64::from(k) * period;
                for d in [0.0, 1e-12, -1e-12, f64::EPSILON, -f64::EPSILON] {
                    values.push(edge + d);
                }
                values.push(edge.next_up());
                values.push(edge.next_down());
            }
        }
        for c in 0..20_000u64 {
            values.push((f64::from(unit_f32(hash(2, 0x5750, 0, 0, c))) - 0.4) * 9000.0);
        }
        for period in [180.0, 1536.0, 0.1, 7.3] {
            for &v in &values {
                let (a, b) = (wrap_period(v, period), v.rem_euclid(period));
                assert!(
                    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()),
                    "{v} mod {period}: {a} vs {b}"
                );
            }
        }
    }

    #[test]
    fn neighbours_wrap_at_every_edge() {
        let n = 5;
        assert_eq!(neighbours4(0, n), [4, 1, 20, 5]);
        assert_eq!(neighbours4(24, n), [23, 20, 19, 4]);
        assert_eq!(neighbours4(12, n), [11, 13, 7, 17]);
        for n in [1, 2, 3, 7] {
            for c in 0..n * n {
                let (x, z) = (c % n, c / n);
                let want = [
                    z * n + (x + n - 1) % n,
                    z * n + (x + 1) % n,
                    ((z + n - 1) % n) * n + x,
                    ((z + 1) % n) * n + x,
                ];
                assert_eq!(neighbours4(c, n), want, "n {n} cell {c}");
            }
        }
    }

    #[test]
    fn a_seed_at_the_corner_is_one_cell_from_both_sides_of_the_seam() {
        let n = 64;
        let mut mask = vec![false; n * n];
        mask[0] = true;
        let dist = distance_transform(&mask, n);
        assert_eq!(dist[63], 1.0);
        assert_eq!(dist[1], 1.0);
        assert_eq!(dist[63 * n], 1.0);
        assert_eq!(dist[63 * n + 63], 2.0f64.sqrt());
    }

    #[test]
    fn distance_transform_equals_wrapped_brute_force() {
        for (n, salt, density) in [(48, 1, 0.01), (60, 2, 0.004), (60, 3, 0.2)] {
            let mask = random_mask(n, salt, density);
            assert!(mask.iter().any(|&m| m), "{n}: empty mask");
            let (dist, site) = feature_transform(&mask, n);
            let want = brute(&mask, n);
            for c in 0..n * n {
                assert_eq!(dist[c].to_bits(), want[c].to_bits(), "{n}: cell {c}");
                assert!(mask[site[c]], "{n}: cell {c}: site is not a mask cell");
                let dx = wrap_offset((c % n) as f64, (site[c] % n) as f64, n as f64);
                let dz = wrap_offset((c / n) as f64, (site[c] / n) as f64, n as f64);
                let dd = (dx * dx + dz * dz).sqrt();
                assert_eq!(
                    dd.to_bits(),
                    dist[c].to_bits(),
                    "{n}: cell {c}: site distance"
                );
            }
        }
    }

    #[test]
    fn an_empty_mask_is_infinitely_far() {
        let (dist, site) = feature_transform(&[false; 36], 6);
        assert!(dist.iter().all(|d| d.is_infinite()));
        assert!(site.iter().all(|&s| s == usize::MAX));
    }

    #[test]
    fn a_blob_crossing_the_seam_is_one_component() {
        let n = 32;
        let mut mask = vec![false; n * n];
        // Straddles the west-east seam and the north-south seam at the corner.
        for z in [30, 31, 0, 1] {
            for x in [30, 31, 0, 1] {
                mask[z * n + x] = true;
            }
        }
        // A separate blob in the middle.
        for z in 14..17 {
            for x in 14..17 {
                mask[z * n + x] = true;
            }
        }
        let (label, count) = components(&mask, n);
        assert_eq!(count, 2);
        assert_eq!(label[0], 0);
        for c in [1, 30, 31, n, 30 * n + 30, 31 * n + 1] {
            assert_eq!(label[c], 0, "cell {c}");
        }
        assert_eq!(label[15 * n + 15], 1);
        assert_eq!(label[5 * n + 5], u32::MAX);
    }

    #[test]
    fn the_bspline_is_continuous_across_the_seam() {
        let (n, cell) = (16, 192.0);
        let field: Vec<f64> = (0..n * n)
            .map(|c| -4000.0 + 9000.0 * f64::from(unit_f32(hash(4, 0x5445, 0, 0, c as u64))))
            .collect();
        let half = 1e-3;
        let jump = |x: f64, z: f64| {
            let a = sample_bspline(&field, n, cell, x - half, z);
            let b = sample_bspline(&field, n, cell, x + half, z);
            (a - b).abs()
        };
        let mut seam = 0.0f64;
        let mut inside = 0.0f64;
        for k in 0..4 * n {
            let z = (k as f64 + 0.37) * cell / 4.0;
            seam = seam.max(jump(0.0, z));
            for b in 1..n {
                inside = inside.max(jump(b as f64 * cell, z));
            }
        }
        assert!(inside > 0.0);
        assert!(seam <= inside, "seam jump {seam} > inside jump {inside}");
        // Wrapping a whole period lands on the same surface.
        let period = n as f64 * cell;
        for (x, z) in [(0.0, 0.0), (17.5, 3000.25), (-5.0, 100.0)] {
            let a = sample_bspline(&field, n, cell, x, z);
            let b = sample_bspline(&field, n, cell, x + period, z - period);
            assert!((a - b).abs() <= 1e-9 * 9000.0, "({x},{z}): {a} vs {b}");
        }
    }

    #[test]
    fn a_constant_field_samples_to_that_constant() {
        let field = vec![-1234.5; 8 * 8];
        for (x, z) in [(0.0, 0.0), (-1.0, 7.0), (1535.9, 2.0)] {
            assert_eq!(sample_bspline(&field, 8, 192.0, x, z), -1234.5);
        }
    }

    #[test]
    fn outputs_are_bit_identical_across_two_runs() {
        let n = 60;
        let mask = random_mask(n, 9, 0.01);
        let (d1, s1) = feature_transform(&mask, n);
        let (d2, s2) = feature_transform(&mask, n);
        assert_eq!(s1, s2);
        assert!(d1.iter().zip(&d2).all(|(a, b)| a.to_bits() == b.to_bits()));
        assert_eq!(components(&mask, n), components(&mask, n));
    }
}
