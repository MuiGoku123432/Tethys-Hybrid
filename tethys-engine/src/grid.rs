//! Raster helpers shared by stages. Rule of three: the coarse-to-full upsampler is
//! used by tectonics now, by crust flexure (plan 06) and by the erosion preview
//! (plan 09).

/// Uniform cubic B-spline upsampling of an n x n coarse field (row-major) to w x w
/// (RESEARCH Pattern 6). Full cell x sits at coarse coordinate
/// (x + 0.5) n / w - 0.5, where coarse cell k is at k; taps outside the field
/// reuse the edge cell. The weights are non-negative and sum to one, and each
/// separable pass is clamped to the range of its four taps, so every output lies
/// inside the coarse field's min..=max and a constant field stays exactly constant
/// (Pitfall 6). Taps are blended in fixed order.
pub(crate) fn upsample_bspline(coarse: &[f64], n: usize, w: usize) -> Vec<f32> {
    let taps: Vec<([usize; 4], [f64; 4])> = (0..w)
        .map(|x| {
            let u = (x as f64 + 0.5) * n as f64 / w as f64 - 0.5;
            let base = u.floor();
            let t = u - base;
            let base = base as i64;
            let last = n as i64 - 1;
            let index = [base - 1, base, base + 1, base + 2].map(|k| k.clamp(0, last) as usize);
            (index, bspline_weights(t))
        })
        .collect();
    let mut rows = vec![0.0; n * w];
    for r in 0..n {
        for (x, (index, weights)) in taps.iter().enumerate() {
            rows[r * w + x] = clamped_blend(index.map(|k| coarse[r * n + k]), weights);
        }
    }
    let mut out = Vec::with_capacity(w * w);
    for (index, weights) in &taps {
        for x in 0..w {
            out.push(clamped_blend(index.map(|k| rows[k * w + x]), weights) as f32);
        }
    }
    out
}

/// Mean of a w x w full field (row-major) over each cell of an n x n coarse grid.
/// Full cell x belongs to coarse cell floor((x + 0.5) n / w), the cell its centre
/// falls in. Sums accumulate in fixed row-major order, so the result is
/// bit-identical on every platform. Two users: crust flexure and the erosion
/// preview (plan 09).
pub(crate) fn downsample_mean(full: &[f32], w: usize, n: usize) -> Vec<f64> {
    let coarse_of = |x: usize| ((2 * x + 1) * n) / (2 * w);
    let mut sum = vec![0.0f64; n * n];
    let mut count = vec![0u32; n * n];
    for z in 0..w {
        let row = coarse_of(z) * n;
        for x in 0..w {
            let k = row + coarse_of(x);
            sum[k] += f64::from(full[z * w + x]);
            count[k] += 1;
        }
    }
    sum.iter()
        .zip(&count)
        .map(|(&s, &c)| if c == 0 { 0.0 } else { s / f64::from(c) })
        .collect()
}

/// Largest |v[a] - v[b]| over 4-adjacent cells a, b of a `w`-wide row-major
/// field that both pass `keep`, with a (the first of the pair in row-major
/// order); (0, 0) when no pair passes. The D-09 coastal-step metric, shared by
/// the tests and the report.
pub fn max_adjacent_step(v: &[f32], w: usize, keep: impl Fn(usize) -> bool) -> (f32, usize) {
    let mut worst = (0.0f32, 0usize);
    for a in 0..v.len() {
        for b in [a + 1, a + w] {
            let wraps = b == a + 1 && b % w == 0;
            if wraps || b >= v.len() || !keep(a) || !keep(b) {
                continue;
            }
            let step = (v[a] - v[b]).abs();
            if step > worst.0 {
                worst = (step, a);
            }
        }
    }
    worst
}

/// The four uniform cubic B-spline weights at fraction `t` in 0..1 past the
/// second tap: non-negative and summing to one. Shared by the box-edge
/// upsampler here and the wrapped sampler in `torus`.
pub(crate) fn bspline_weights(t: f64) -> [f64; 4] {
    let (t2, s) = (t * t, 1.0 - t);
    let t3 = t2 * t;
    [
        s * s * s / 6.0,
        (3.0 * t3 - 6.0 * t2 + 4.0) / 6.0,
        (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0,
        t3 / 6.0,
    ]
}

/// `v[0] + sum(w[k] (v[k] - v[0]))`, clamped to the range of `v`.
pub(crate) fn clamped_blend(v: [f64; 4], w: &[f64; 4]) -> f64 {
    let mut acc = 0.0;
    let (mut lo, mut hi) = (v[0], v[0]);
    for k in 0..4 {
        acc += w[k] * (v[k] - v[0]);
        lo = lo.min(v[k]);
        hi = hi.max(v[k]);
    }
    (v[0] + acc).clamp(lo, hi)
}

/// How a stage takes sums over square windows of a grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowSums {
    /// Float prefix sums from the grid's own origin: the per-tile rule, whose
    /// rounding depends on where the grid starts.
    Prefix,
    /// Exact fixed-point sums (`exact_box_sum`): a window's sum depends only
    /// on the values inside it, never on where the grid starts, so a region
    /// or broad tile computed with a margin matches the whole world bit for
    /// bit (the world path).
    Exact,
}

/// Fixed-point scale of `exact_box_sum`: values are counted in units of
/// 2^-24 (about 6e-8), so every partial sum is an exact integer.
const EXACT_SCALE: f64 = 16_777_216.0;

/// Sum of `values` over the (2 `radius` + 1)^2 box around each cell of a
/// `w` x `h` grid, clipped at its border, taken exactly: each value is rounded
/// to a whole number of `EXACT_SCALE` units, the integer prefix sums along
/// rows and the running sums down columns are exact, and the window sum is
/// converted back once. The result for a cell depends only on the values in its window.
/// Values must be finite and within about 1e8 in magnitude, which keeps every
/// sum of a 4,096-cell line inside i64.
pub(crate) fn exact_box_sum(values: &[f64], w: usize, h: usize, radius: usize) -> Vec<f64> {
    debug_assert_eq!(values.len(), w * h);
    let units: Vec<i64> = values
        .iter()
        .map(|&v| {
            debug_assert!(v.is_finite() && v.abs() < 1e8, "{v}");
            (v * EXACT_SCALE).round() as i64
        })
        .collect();
    let window = |i: usize, len: usize| (i.saturating_sub(radius), (i + radius + 1).min(len));
    let mut rows = vec![0i64; w * h];
    let mut prefix = vec![0i64; w + 1];
    for z in 0..h {
        for x in 0..w {
            prefix[x + 1] = prefix[x] + units[z * w + x];
        }
        for x in 0..w {
            let (lo, hi) = window(x, w);
            rows[z * w + x] = prefix[hi] - prefix[lo];
        }
    }
    // Sweep the rows in order, keeping each column's sum over the rows of the
    // current window: rows entering it are added, rows leaving it subtracted.
    let mut out = vec![0.0; w * h];
    let mut column = vec![0i64; w];
    let (mut added, mut removed) = (0, 0);
    for z in 0..h {
        let (lo, hi) = window(z, h);
        for r in added..hi {
            for (c, &v) in column.iter_mut().zip(&rows[r * w..(r + 1) * w]) {
                *c += v;
            }
        }
        for r in removed..lo {
            for (c, &v) in column.iter_mut().zip(&rows[r * w..(r + 1) * w]) {
                *c -= v;
            }
        }
        (added, removed) = (hi, lo);
        for (o, &c) in out[z * w..(z + 1) * w].iter_mut().zip(&column) {
            *o = c as f64 / EXACT_SCALE;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::{hash, unit_f32};

    #[test]
    fn upsampled_values_stay_inside_the_coarse_range() {
        let n = 9;
        let coarse: Vec<f64> = (0..n * n)
            .map(|i| -3000.0 + 9000.0 * f64::from(unit_f32(hash(5, 0x4752_4944, 0, 0, i as u64))))
            .collect();
        let lo = coarse.iter().copied().fold(f64::INFINITY, f64::min) as f32;
        let hi = coarse.iter().copied().fold(f64::NEG_INFINITY, f64::max) as f32;
        let full = upsample_bspline(&coarse, n, 64);
        assert_eq!(full.len(), 64 * 64);
        for v in full {
            assert!((lo..=hi).contains(&v), "{v} outside {lo}..={hi}");
        }
    }

    #[test]
    fn a_constant_field_upsamples_to_exactly_that_constant() {
        let coarse = vec![7000.3; 6 * 6];
        let full = upsample_bspline(&coarse, 6, 50);
        assert!(full.iter().all(|&v| v == 7000.3f64 as f32));
    }

    #[test]
    fn largest_adjacent_step_skips_row_wraps_and_filtered_cells() {
        // 3 x 2: the largest difference (9 -> 0) straddles the row wrap, so 1 -> 9
        // wins; without cell 2 the largest is 3 -> 7.
        let v = [0.0f32, 1.0, 9.0, 0.0, 3.0, 7.0];
        assert_eq!(max_adjacent_step(&v, 3, |_| true), (8.0, 1));
        assert_eq!(max_adjacent_step(&v, 3, |i| i != 2), (4.0, 4));
        assert_eq!(max_adjacent_step(&v, 3, |i| i == 0), (0.0, 0));
    }

    #[test]
    fn a_constant_field_downsamples_to_that_constant() {
        let full = vec![-2500.25f32; 50 * 50];
        let coarse = downsample_mean(&full, 50, 6);
        assert_eq!(coarse.len(), 36);
        assert!(coarse.iter().all(|&v| v == -2500.25));
    }

    #[test]
    fn downsample_then_upsample_keeps_a_smooth_ramp() {
        // A ramp of 3 m per full cell along x; one coarse cell is 64 / 8 = 8 full
        // cells, so its slope is 24 m. The round trip stays within that slope
        // away from the clamped first and last coarse cells.
        let (w, n) = (64, 8);
        let ramp = |x: usize| 3.0 * x as f64;
        let full: Vec<f32> = (0..w * w).map(|i| ramp(i % w) as f32).collect();
        let back = upsample_bspline(&downsample_mean(&full, w, n), n, w);
        let slope = 3.0 * (w / n) as f64;
        for z in 0..w {
            for x in w / n..w - w / n {
                let err = (f64::from(back[z * w + x]) - ramp(x)).abs();
                assert!(err <= slope, "({x},{z}): error {err} m");
            }
        }
    }

    #[test]
    fn exact_box_sums_do_not_depend_on_where_the_grid_starts() {
        let (w, h, r) = (40, 30, 3);
        let v: Vec<f64> = (0..w * h)
            .map(|i| -3000.0 + 9000.0 * f64::from(unit_f32(hash(9, 0x4558_4354, 0, 0, i as u64))))
            .collect();
        let whole = exact_box_sum(&v, w, h, r);
        // A window of the grid starting at (11, 7), 20 x 15 cells: its inner
        // cells, `r` from its edge, see the same sums as on the whole grid.
        let (x0, z0, sw, sh) = (11, 7, 20, 15);
        let sub: Vec<f64> = (0..sw * sh)
            .map(|i| v[(z0 + i / sw) * w + x0 + i % sw])
            .collect();
        let part = exact_box_sum(&sub, sw, sh, r);
        for z in r..sh - r {
            for x in r..sw - r {
                let (a, b) = (part[z * sw + x], whole[(z0 + z) * w + x0 + x]);
                assert_eq!(a.to_bits(), b.to_bits(), "({x}, {z})");
            }
        }
        let ones = exact_box_sum(&vec![1.0; w * h], w, h, r);
        assert_eq!(ones[0], 16.0);
        assert_eq!(ones[10 * w + 10], 49.0);
    }

    #[test]
    fn exact_box_sums_match_a_brute_force_sum_over_each_clipped_window() {
        let (w, h) = (13, 9);
        let v: Vec<f64> = (0..w * h)
            .map(|i| -3000.0 + 9000.0 * f64::from(unit_f32(hash(11, 0x4252_5554, 0, 0, i as u64))))
            .collect();
        let units: Vec<i64> = v
            .iter()
            .map(|&x| (x * EXACT_SCALE).round() as i64)
            .collect();
        for r in [0, 1, 2, 4, 9, 13, 20] {
            let fast = exact_box_sum(&v, w, h, r);
            for z in 0..h {
                for x in 0..w {
                    let mut sum = 0i64;
                    for zz in z.saturating_sub(r)..(z + r + 1).min(h) {
                        for xx in x.saturating_sub(r)..(x + r + 1).min(w) {
                            sum += units[zz * w + xx];
                        }
                    }
                    let brute = sum as f64 / EXACT_SCALE;
                    assert_eq!(
                        fast[z * w + x].to_bits(),
                        brute.to_bits(),
                        "r {r} ({x}, {z})"
                    );
                }
            }
        }
    }
}
