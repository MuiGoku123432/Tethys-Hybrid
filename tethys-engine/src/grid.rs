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
            let (t2, s) = (t * t, 1.0 - t);
            let t3 = t2 * t;
            let weights = [
                s * s * s / 6.0,
                (3.0 * t3 - 6.0 * t2 + 4.0) / 6.0,
                (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0,
                t3 / 6.0,
            ];
            (index, weights)
        })
        .collect();
    let mut rows = vec![0.0; n * w];
    for r in 0..n {
        for (x, (index, weights)) in taps.iter().enumerate() {
            rows[r * w + x] = blend(index.map(|k| coarse[r * n + k]), weights);
        }
    }
    let mut out = Vec::with_capacity(w * w);
    for (index, weights) in &taps {
        for x in 0..w {
            out.push(blend(index.map(|k| rows[k * w + x]), weights) as f32);
        }
    }
    out
}

/// `v[0] + sum(w[k] (v[k] - v[0]))`, clamped to the range of `v`.
fn blend(v: [f64; 4], w: &[f64; 4]) -> f64 {
    let mut acc = 0.0;
    let (mut lo, mut hi) = (v[0], v[0]);
    for k in 0..4 {
        acc += w[k] * (v[k] - v[0]);
        lo = lo.min(v[k]);
        hi = hi.max(v[k]);
    }
    (v[0] + acc).clamp(lo, hi)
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
}
