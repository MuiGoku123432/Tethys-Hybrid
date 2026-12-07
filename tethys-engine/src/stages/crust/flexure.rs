//! Spectral flexural isostasy on the coarse grid (D-10, D-14, RESEARCH Pattern 5).
//!
//! A thin elastic plate of flexural rigidity `D = E Te^3 / (12 (1 - nu^2))`
//! deflects under a line load as `w = q alpha^3 / (8 D) e^(-|x|/alpha)
//! (cos(|x|/alpha) + sin(|x|/alpha))` (gFlex theory,
//! gflex.readthedocs.io/en/stable/theory.html). In the wavenumber domain a
//! thickness anomaly dH becomes elevation `dH / (1 + R(k))` with
//! `R(k) = RHO_C / ((RHO_M - RHO_C) + D k^4 / g)`: Airy at long wavelengths,
//! rigid at short ones, with a moat (foreland basin) and a forebulge beside a
//! narrow load. Lower-crustal flow compensates short wavelengths locally, so
//! only a Gaussian low-pass of the load (standard deviation `flow_m`) takes the
//! flexural response and the rest stays Airy. The transform is a hand-written
//! iterative radix-2 FFT with a
//! fixed butterfly order and `libm` twiddles, so it is bit-identical on every
//! target (no FFT crate, RESEARCH A5).

use super::{AIRY, RHO_C, RHO_M};

/// Young's modulus of the lithosphere in Pa (RESEARCH A4, assumed).
const YOUNG_PA: f64 = 70e9;
/// Poisson's ratio of the lithosphere (RESEARCH A4, assumed).
const POISSON: f64 = 0.25;
/// Gravitational acceleration in m/s2.
const G: f64 = 9.81;

/// Flexural rigidity in N m of a plate of elastic thickness `te_m`.
fn rigidity(te_m: f64) -> f64 {
    YOUNG_PA * te_m * te_m * te_m / (12.0 * (1.0 - POISSON * POISSON))
}

/// Flexural parameter in metres of the filter's low-pass part
/// `RHO_C / (RHO_M + D k^4 / g)`: `(4 D / (RHO_M g))^(1/4)`.
pub(super) fn flexural_parameter_m(te_m: f64) -> f64 {
    (4.0 * rigidity(te_m) / (RHO_M * G)).sqrt().sqrt()
}

/// Elastic thickness in metres whose flexural parameter is `alpha_m`: the
/// inverse of `flexural_parameter_m`.
pub(super) fn te_for_flexural_parameter_m(alpha_m: f64) -> f64 {
    let rigidity = alpha_m * alpha_m * alpha_m * alpha_m * RHO_M * G / 4.0;
    libm::cbrt(rigidity * 12.0 * (1.0 - POISSON * POISSON) / YOUNG_PA)
}

/// The constant elastic thicknesses a blended solve runs at for a field
/// spanning `lo..=hi` metres: `solutions` values spaced evenly in log Te, with
/// both ends exact; only `lo` when the field is uniform.
pub(super) fn te_levels(lo: f64, hi: f64, solutions: usize) -> Vec<f64> {
    if hi <= lo || solutions < 2 {
        return vec![lo];
    }
    let span = libm::log(hi / lo);
    let last = solutions - 1;
    (0..solutions)
        .map(|k| match k {
            0 => lo,
            k if k == last => hi,
            k => lo * libm::exp(span * k as f64 / last as f64),
        })
        .collect()
}

/// Elevation in metres of an n x n thickness anomaly on a plate whose elastic
/// thickness varies by cell (`te_m`, metres, row-major), KTD14: the
/// constant-stiffness `flexural_elevation` runs once at each of `te_levels`
/// across the field's range, and each cell interpolates linearly in log Te
/// between the two solutions that bracket its own thickness (a cell at a
/// solution's thickness takes that solution exactly), then takes the lesser of
/// that and the weakest solution. Stiffness so widens and deepens moats but
/// never lifts a column: a constant-stiffness solution stands every load
/// narrower than its flexural wavelength near its uncompensated height
/// (`1 / (1 + R(k))` up to `1 / AIRY` times Airy), and a cell that takes a
/// stiff solution beside a weak, loaded neighbour would carry that height
/// onto unthickened crust. A uniform field runs one solve and returns it
/// unchanged, bit for bit. Cost is at most `solutions` constant-stiffness
/// solves.
pub(super) fn blended_flexural_elevation(
    delta_h: &[f64],
    te_m: &[f64],
    n: usize,
    cell_m: f64,
    flow_m: f64,
    solutions: usize,
) -> Vec<f64> {
    blend_solutions(te_m, n, solutions, |te| {
        flexural_elevation(delta_h, n, cell_m, te, flow_m)
    })
}

/// `blended_flexural_elevation` on the wrapped world: each constant-stiffness
/// solve is `periodic_flexural_elevation`, over exactly the n x n domain with
/// no padding. `None` when n has a prime factor other than 2, 3 and 5.
pub(super) fn blended_periodic_flexural_elevation(
    delta_h: &[f64],
    te_m: &[f64],
    n: usize,
    cell_m: f64,
    flow_m: f64,
    solutions: usize,
) -> Option<Vec<f64>> {
    let fft = MixedRadixFft::new(n)?;
    Some(blend_solutions(te_m, n, solutions, |te| {
        periodic_flexural_elevation(delta_h, n, cell_m, te, flow_m, &fft)
    }))
}

/// The blend behind `blended_flexural_elevation`: `solve` runs once per level
/// of `te_levels`, and each cell interpolates in log Te between the two
/// solutions around its own thickness, never above the weakest.
fn blend_solutions(
    te_m: &[f64],
    n: usize,
    solutions: usize,
    solve: impl Fn(f64) -> Vec<f64>,
) -> Vec<f64> {
    debug_assert_eq!(te_m.len(), n * n);
    let lo = te_m.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = te_m.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let levels = te_levels(lo, hi, solutions);
    let solved: Vec<Vec<f64>> = levels.iter().map(|&te| solve(te)).collect();
    if levels.len() == 1 {
        return solved.into_iter().next().expect("one level");
    }
    let last = levels.len() - 1;
    (0..n * n)
        .map(|i| {
            let te = te_m[i].clamp(lo, hi);
            let j = levels[..last].iter().rposition(|&l| l <= te).unwrap_or(0);
            let (a, b) = (solved[j][i], solved[j + 1][i]);
            let blend = if te == levels[j + 1] {
                b
            } else {
                let t = libm::log(te / levels[j]) / libm::log(levels[j + 1] / levels[j]);
                a + t * (b - a)
            };
            blend.min(solved[0][i])
        })
        .collect()
}

/// The gain of the flexural filter at squared wavenumber `k2` (1/m²) for a
/// plate of rigidity over gravity `d_over_g` and lower-crustal flow length
/// `flow_m`.
fn filter_gain(k2: f64, d_over_g: f64, flow_m: f64) -> f64 {
    let r = RHO_C / ((RHO_M - RHO_C) + d_over_g * k2 * k2);
    let flexed = libm::exp(-0.5 * k2 * flow_m * flow_m);
    AIRY + (1.0 / (1.0 + r) - AIRY) * flexed
}

/// Elevation in metres of a thickness anomaly `delta_h` on the n x n wrapped
/// domain (metres, row-major, `cell_m` metres per cell) on a plate of
/// constant elastic thickness `te_m`: the same filter as `flexural_elevation`
/// applied by the scalar mixed-radix transform `fft` of size n, with no
/// padding, so a load beside the seam flexes the plate on the other side.
fn periodic_flexural_elevation(
    delta_h: &[f64],
    n: usize,
    cell_m: f64,
    te_m: f64,
    flow_m: f64,
    fft: &MixedRadixFft,
) -> Vec<f64> {
    let mut re = delta_h.to_vec();
    let mut im = vec![0.0; n * n];
    fft.transform2(&mut re, &mut im, false);
    let d_over_g = rigidity(te_m) / G;
    let dk = 2.0 * std::f64::consts::PI / (n as f64 * cell_m);
    let wavenumber = |i: usize| {
        let f = if i <= n / 2 {
            i as f64
        } else {
            i as f64 - n as f64
        };
        f * dk
    };
    for kz in 0..n {
        let ky = wavenumber(kz);
        for kx in 0..n {
            let kx_m = wavenumber(kx);
            let gain = filter_gain(kx_m * kx_m + ky * ky, d_over_g, flow_m);
            re[kz * n + kx] *= gain;
            im[kz * n + kx] *= gain;
        }
    }
    fft.transform2(&mut re, &mut im, true);
    re
}

/// Side of the padded transform for an n x n field: the next power of two that
/// leaves at least 2 alpha of margin on each side between the field and its
/// periodic image.
pub(super) fn padded_size(n: usize, cell_m: f64, te_m: f64) -> usize {
    let margin = (2.0 * flexural_parameter_m(te_m) / cell_m).ceil() as usize;
    (n + 2 * margin).next_power_of_two()
}

/// Elevation in metres of an n x n thickness anomaly `delta_h` (metres,
/// row-major, `cell_m` metres per cell) on a plate of elastic thickness `te_m`
/// with lower-crustal flow length `flow_m`. The field is padded with the mean
/// of its border cells (the edge fade makes the border a near-uniform abyss, so
/// the periodic transform sees no seam), filtered by
/// `AIRY + (1 / (1 + R(k)) - AIRY) exp(-k^2 flow_m^2 / 2)`, and cropped back to
/// n x n. With `flow_m` 0 this is the pure flexural filter `1 / (1 + R(k))`.
pub(super) fn flexural_elevation(
    delta_h: &[f64],
    n: usize,
    cell_m: f64,
    te_m: f64,
    flow_m: f64,
) -> Vec<f64> {
    let size = padded_size(n, cell_m, te_m);
    let border: Vec<f64> = (0..n * n)
        .filter(|&i| {
            let (x, z) = (i % n, i / n);
            x == 0 || z == 0 || x + 1 == n || z + 1 == n
        })
        .map(|i| delta_h[i])
        .collect();
    let fill = border.iter().sum::<f64>() / border.len() as f64;
    let mut re = vec![fill; size * size];
    let mut im = vec![0.0; size * size];
    for z in 0..n {
        re[z * size..z * size + n].copy_from_slice(&delta_h[z * n..(z + 1) * n]);
    }
    fft2(&mut re, &mut im, size, false);
    let d_over_g = rigidity(te_m) / G;
    let dk = 2.0 * std::f64::consts::PI / (size as f64 * cell_m);
    let wavenumber = |i: usize| {
        let f = if i <= size / 2 {
            i as f64
        } else {
            i as f64 - size as f64
        };
        f * dk
    };
    for kz in 0..size {
        let ky = wavenumber(kz);
        for kx in 0..size {
            let kx_m = wavenumber(kx);
            let gain = filter_gain(kx_m * kx_m + ky * ky, d_over_g, flow_m);
            re[kz * size + kx] *= gain;
            im[kz * size + kx] *= gain;
        }
    }
    fft2(&mut re, &mut im, size, true);
    let mut out = Vec::with_capacity(n * n);
    for z in 0..n {
        out.extend_from_slice(&re[z * size..z * size + n]);
    }
    out
}

/// `(cos, sin)` of 2 pi j / n for j in 0..n/2, from `libm`.
fn twiddles(n: usize) -> Vec<(f64, f64)> {
    (0..n / 2)
        .map(|j| {
            let angle = 2.0 * std::f64::consts::PI * j as f64 / n as f64;
            (libm::cos(angle), libm::sin(angle))
        })
        .collect()
}

/// In-place iterative radix-2 complex FFT of length `re.len()` (a power of two):
/// bit-reversal permutation, then butterflies in a fixed order. The forward
/// transform uses e^(-i 2 pi jk/n); the inverse uses e^(+i ...) and scales by 1/n.
/// `tw` is `twiddles(n)`.
fn fft(re: &mut [f64], im: &mut [f64], tw: &[(f64, f64)], inverse: bool) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n && tw.len() == n / 2);
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = if bits == 0 {
            0
        } else {
            i.reverse_bits() >> (usize::BITS - bits)
        };
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let sign = if inverse { 1.0 } else { -1.0 };
    let mut len = 2;
    while len <= n {
        let half = len / 2;
        let stride = n / len;
        for start in (0..n).step_by(len) {
            for k in 0..half {
                let (c, s) = tw[k * stride];
                let s = sign * s;
                let (a, b) = (start + k, start + k + half);
                let vr = re[b] * c - im[b] * s;
                let vi = re[b] * s + im[b] * c;
                re[b] = re[a] - vr;
                im[b] = im[a] - vi;
                re[a] += vr;
                im[a] += vi;
            }
        }
        len *= 2;
    }
    if inverse {
        let scale = 1.0 / n as f64;
        for v in re.iter_mut().chain(im.iter_mut()) {
            *v *= scale;
        }
    }
}

/// In-place 2D FFT of a `size` x `size` row-major field: every row, then every
/// column, in fixed order.
fn fft2(re: &mut [f64], im: &mut [f64], size: usize, inverse: bool) {
    let tw = twiddles(size);
    for z in 0..size {
        let row = z * size..(z + 1) * size;
        fft(&mut re[row.clone()], &mut im[row], &tw, inverse);
    }
    let (mut col_re, mut col_im) = (vec![0.0; size], vec![0.0; size]);
    for x in 0..size {
        for z in 0..size {
            col_re[z] = re[z * size + x];
            col_im[z] = im[z * size + x];
        }
        fft(&mut col_re, &mut col_im, &tw, inverse);
        for z in 0..size {
            re[z * size + x] = col_re[z];
            im[z * size + x] = col_im[z];
        }
    }
}

/// A scalar mixed-radix complex FFT of one size n whose only prime factors are
/// 2, 3 and 5, with no padding: the transform is periodic over exactly n
/// samples, as the wrapped world is. It is a Stockham autosort pass per
/// factor, with every sum in a fixed order and `libm` twiddles, so it is
/// bit-identical on every target. The forward transform uses e^(-i 2 pi jk/n);
/// the inverse uses e^(+i ...) and scales by 1/n. The radix-2 padded path
/// above stays for the per-tile grid.
pub(crate) struct MixedRadixFft {
    n: usize,
    /// Radices in the order the passes apply them.
    factors: Vec<usize>,
    /// `(cos, sin)` of 2 pi j / n for j in 0..n.
    tw: Vec<(f64, f64)>,
}

impl MixedRadixFft {
    /// The transform of size `n`, or `None` when `n` is zero or has a prime
    /// factor other than 2, 3 and 5.
    pub(crate) fn new(n: usize) -> Option<MixedRadixFft> {
        if n == 0 {
            return None;
        }
        let mut factors = Vec::new();
        let mut rest = n;
        for p in [2, 3, 5] {
            while rest.is_multiple_of(p) {
                factors.push(p);
                rest /= p;
            }
        }
        if rest != 1 {
            return None;
        }
        let tw = (0..n)
            .map(|j| {
                let angle = 2.0 * std::f64::consts::PI * j as f64 / n as f64;
                (libm::cos(angle), libm::sin(angle))
            })
            .collect();
        Some(MixedRadixFft { n, factors, tw })
    }

    /// In-place transform of `re` and `im`, each of length n.
    ///
    /// Each pass splits the current length `len` (stride `s`, so len s = n) by
    /// radix p into m = len / p: for every k < m and t < p,
    /// y[t s + k p s + q] = (sum over r of x[q + s (k + r m)] w_p^(r t)) w_len^(k t),
    /// a decimation in frequency whose output is already in natural order
    /// when the last pass ends.
    pub(crate) fn transform(&self, re: &mut [f64], im: &mut [f64], inverse: bool) {
        let n = self.n;
        assert!(
            re.len() == n && im.len() == n,
            "transform length is not {n}"
        );
        let sign = if inverse { 1.0 } else { -1.0 };
        let twiddle = |j: usize| {
            let (c, s) = self.tw[j];
            (c, sign * s)
        };
        let (mut xr, mut xi) = (re.to_vec(), im.to_vec());
        let (mut yr, mut yi) = (vec![0.0; n], vec![0.0; n]);
        let (mut len, mut s) = (n, 1usize);
        for &p in &self.factors {
            let m = len / p;
            for k in 0..m {
                for q in 0..s {
                    let mut ar = [0.0; 5];
                    let mut ai = [0.0; 5];
                    for r in 0..p {
                        ar[r] = xr[q + s * (k + r * m)];
                        ai[r] = xi[q + s * (k + r * m)];
                    }
                    for t in 0..p {
                        let (mut sr, mut si) = (0.0, 0.0);
                        for r in 0..p {
                            let (c, sn) = twiddle(((r * t) % p) * (n / p));
                            sr += ar[r] * c - ai[r] * sn;
                            si += ar[r] * sn + ai[r] * c;
                        }
                        let (c, sn) = twiddle(k * t * s);
                        let out = q + s * (p * k + t);
                        yr[out] = sr * c - si * sn;
                        yi[out] = sr * sn + si * c;
                    }
                }
            }
            std::mem::swap(&mut xr, &mut yr);
            std::mem::swap(&mut xi, &mut yi);
            len = m;
            s *= p;
        }
        let scale = if inverse { 1.0 / n as f64 } else { 1.0 };
        for i in 0..n {
            re[i] = xr[i] * scale;
            im[i] = xi[i] * scale;
        }
    }

    /// In-place 2D transform of an n x n row-major field: every row, then every
    /// column, in fixed order.
    pub(crate) fn transform2(&self, re: &mut [f64], im: &mut [f64], inverse: bool) {
        let n = self.n;
        for z in 0..n {
            let row = z * n..(z + 1) * n;
            self.transform(&mut re[row.clone()], &mut im[row], inverse);
        }
        let (mut col_re, mut col_im) = (vec![0.0; n], vec![0.0; n]);
        for x in 0..n {
            for z in 0..n {
                col_re[z] = re[z * n + x];
                col_im[z] = im[z * n + x];
            }
            self.transform(&mut col_re, &mut col_im, inverse);
            for z in 0..n {
                re[z * n + x] = col_re[z];
                im[z * n + x] = col_im[z];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::{hash, unit_f32};

    #[test]
    fn fft_of_a_unit_impulse_is_all_ones() {
        let n = 16;
        let (mut re, mut im) = (vec![0.0; n], vec![0.0; n]);
        re[0] = 1.0;
        fft(&mut re, &mut im, &twiddles(n), false);
        for k in 0..n {
            assert!((re[k] - 1.0).abs() < 1e-15, "re[{k}] = {}", re[k]);
            assert!(im[k].abs() < 1e-15, "im[{k}] = {}", im[k]);
        }
    }

    #[test]
    fn fft2_round_trip_returns_the_field() {
        let size = 64;
        let field: Vec<f64> = (0..size * size)
            .map(|i| -4000.0 + 9000.0 * f64::from(unit_f32(hash(3, 0x4646_5432, 0, 0, i as u64))))
            .collect();
        let max = field.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let (mut re, mut im) = (field.clone(), vec![0.0; size * size]);
        fft2(&mut re, &mut im, size, false);
        fft2(&mut re, &mut im, size, true);
        for i in 0..size * size {
            assert!(
                (re[i] - field[i]).abs() <= 1e-9 * max,
                "cell {i}: {} vs {}",
                re[i],
                field[i]
            );
            assert!(im[i].abs() <= 1e-9 * max, "cell {i}: imaginary {}", im[i]);
        }
    }

    fn random(n: usize, salt: u64) -> Vec<f64> {
        (0..n)
            .map(|i| -4000.0 + 9000.0 * f64::from(unit_f32(hash(6, salt, 0, 0, i as u64))))
            .collect()
    }

    #[test]
    fn mixed_radix_round_trip_returns_the_signal() {
        for n in [640, 1280, 768] {
            let fft = MixedRadixFft::new(n).expect("2-3-5 smooth");
            let (sig_re, sig_im) = (random(n, 1), random(n, 2));
            let (mut re, mut im) = (sig_re.clone(), sig_im.clone());
            fft.transform(&mut re, &mut im, false);
            fft.transform(&mut re, &mut im, true);
            let max = sig_re
                .iter()
                .chain(&sig_im)
                .fold(0.0f64, |m, v| m.max(v.abs()));
            for i in 0..n {
                let err = (re[i] - sig_re[i]).abs().max((im[i] - sig_im[i]).abs());
                assert!(err <= 1e-9 * max, "{n}: sample {i}: error {err}");
            }
        }
    }

    #[test]
    fn mixed_radix_matches_a_naive_dft() {
        let n = 1280;
        let fft = MixedRadixFft::new(n).expect("2-3-5 smooth");
        let (sig_re, sig_im) = (random(n, 3), random(n, 4));
        let (mut re, mut im) = (sig_re.clone(), sig_im.clone());
        fft.transform(&mut re, &mut im, false);
        let scale: f64 = sig_re.iter().chain(&sig_im).map(|v| v.abs()).sum();
        for q in 0..30u64 {
            let k = (hash(6, 5, 0, 0, q) % n as u64) as usize;
            let (mut want_re, mut want_im) = (0.0, 0.0);
            for j in 0..n {
                let angle = -2.0 * std::f64::consts::PI * ((j * k) % n) as f64 / n as f64;
                let (c, s) = (libm::cos(angle), libm::sin(angle));
                want_re += sig_re[j] * c - sig_im[j] * s;
                want_im += sig_re[j] * s + sig_im[j] * c;
            }
            let err = (re[k] - want_re).abs().max((im[k] - want_im).abs());
            assert!(err <= 1e-9 * scale, "frequency {k}: error {err}");
        }
    }

    #[test]
    fn mixed_radix_rejects_a_size_with_another_prime_factor() {
        assert!(MixedRadixFft::new(7).is_none());
        assert!(MixedRadixFft::new(7 * 64).is_none());
        assert!(MixedRadixFft::new(0).is_none());
        assert!(MixedRadixFft::new(1).is_some());
    }

    #[test]
    fn mixed_radix_2d_round_trip_is_bit_identical_across_two_runs() {
        let n = 60;
        let fft = MixedRadixFft::new(n).expect("2-3-5 smooth");
        let field = random(n * n, 7);
        let run = || {
            let (mut re, mut im) = (field.clone(), vec![0.0; n * n]);
            fft.transform2(&mut re, &mut im, false);
            let spectrum = (re.clone(), im.clone());
            fft.transform2(&mut re, &mut im, true);
            (spectrum, re, im)
        };
        let (first, second) = (run(), run());
        let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&first.0.0), bits(&second.0.0));
        assert_eq!(bits(&first.0.1), bits(&second.0.1));
        let max = field.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        for (i, &f) in field.iter().enumerate().take(n * n) {
            assert!((first.1[i] - f).abs() <= 1e-9 * max, "cell {i}");
            assert!(first.2[i].abs() <= 1e-9 * max, "cell {i}: imaginary");
        }
    }

    #[test]
    fn te_for_flexural_parameter_inverts_it() {
        for te in [5000.0, 6000.0, 17_700.0, 40_000.0, 80_000.0] {
            let back = te_for_flexural_parameter_m(flexural_parameter_m(te));
            assert!((back - te).abs() <= 1e-9 * te, "{te} -> {back}");
        }
    }

    #[test]
    fn te_levels_span_the_field_evenly_in_log_te() {
        assert_eq!(te_levels(6000.0, 6000.0, 4), vec![6000.0]);
        let l = te_levels(6000.0, 48_000.0, 4);
        assert_eq!((l.len(), l[0], l[3]), (4, 6000.0, 48_000.0));
        assert!(
            (l[1] - 12_000.0).abs() < 1e-6 && (l[2] - 24_000.0).abs() < 1e-6,
            "{l:?}"
        );
    }

    #[test]
    fn blend_takes_each_cells_own_solution_and_interpolates_between() {
        // A cell at the weakest solution's thickness takes it bit for bit; a
        // stiffer cell takes the lesser of its solution and the weakest; a cell
        // between two solutions is bracketed by them (or below the weakest);
        // a uniform field is the single solve bit for bit.
        let (n, cell_m, flow_m) = (64, 4000.0, 40_000.0);
        let dh: Vec<f64> = (0..n * n)
            .map(|i| {
                if (28..36).contains(&(i % n)) {
                    8000.0
                } else {
                    0.0
                }
            })
            .collect();
        let uniform = blended_flexural_elevation(&dh, &vec![9000.0; n * n], n, cell_m, flow_m, 4);
        let single = flexural_elevation(&dh, n, cell_m, 9000.0, flow_m);
        assert!(
            uniform
                .iter()
                .zip(&single)
                .all(|(a, b)| a.to_bits() == b.to_bits())
        );
        let te: Vec<f64> = (0..n * n)
            .map(|i| match i % n {
                x if x < 20 => 6000.0,
                x if x < 40 => 12_000.0,
                _ => 24_000.0,
            })
            .collect();
        let blended = blended_flexural_elevation(&dh, &te, n, cell_m, flow_m, 3);
        let at = |te: f64| flexural_elevation(&dh, n, cell_m, te, flow_m);
        let (soft, stiff) = (at(6000.0), at(24_000.0));
        for i in 0..n * n {
            match i % n {
                x if x < 20 => assert_eq!(blended[i].to_bits(), soft[i].to_bits()),
                x if x >= 40 => assert_eq!(blended[i].to_bits(), stiff[i].min(soft[i]).to_bits()),
                _ => {}
            }
        }
        let mid = at(12_000.0);
        let te_mid = vec![8485.0; n * n]
            .into_iter()
            .enumerate()
            .map(|(i, t)| {
                if i == 0 {
                    6000.0
                } else if i == 1 {
                    12_000.0
                } else {
                    t
                }
            })
            .collect::<Vec<_>>();
        let between = blended_flexural_elevation(&dh, &te_mid, n, cell_m, flow_m, 2);
        let (lo, hi) = (at(6000.0), mid);
        for i in 2..n * n {
            let (a, b) = (lo[i].min(hi[i]), lo[i].max(hi[i]).min(lo[i]));
            assert!(
                (a - 1e-9..=b + 1e-9).contains(&between[i]),
                "cell {i}: {} outside {a}..{b}",
                between[i]
            );
        }
    }

    #[test]
    fn uniform_anomaly_gives_the_airy_elevation() {
        let n = 40;
        let dh = vec![5000.0; n * n];
        let e = flexural_elevation(&dh, n, 4000.0, 20_000.0, 50_000.0);
        let airy = 5000.0 * (RHO_M - RHO_C) / RHO_M;
        for v in e {
            assert!((v - airy).abs() <= 1e-9 * airy, "{v} vs Airy {airy}");
        }
    }

    #[test]
    fn lower_crustal_flow_keeps_a_narrow_load_near_airy() {
        // A 3-cell-wide band of +10 km anomaly on 4 km cells: without flow it
        // stands far from its Airy height; with a 200 km flow length the
        // flexural part is low-passed away and it stays within 5 % of that gap.
        let (n, cell_m, te_m, load) = (128, 4000.0, 20_000.0, 10_000.0);
        let mut dh = vec![0.0; n * n];
        for z in 0..n {
            for x in n / 2 - 1..=n / 2 + 1 {
                dh[z * n + x] = load;
            }
        }
        let gap = |flow_m: f64| {
            flexural_elevation(&dh, n, cell_m, te_m, flow_m)
                .iter()
                .zip(&dh)
                .map(|(e, h)| (e - AIRY * h).abs())
                .fold(0.0f64, f64::max)
        };
        let (rigid, flowing) = (gap(0.0), gap(200_000.0));
        assert!(rigid > 0.2 * AIRY * load, "no flexural response: {rigid} m");
        assert!(
            flowing <= 0.05 * rigid,
            "{flowing} m vs {rigid} m without flow"
        );
    }

    #[test]
    fn line_load_moat_changes_sign_where_the_gflex_oracle_does() {
        // A one-cell-wide line of +1000 m anomaly along z at x = 128 on a
        // 256-wide grid of 4 km cells. Away from the load the elevation is minus
        // the plate deflection under the load RHO_C g dH, which for a line load
        // is q alpha^3 / (8 D) e^(-x/alpha) (cos + sin)(x/alpha) (gFlex): a moat
        // that changes sign at 3 pi / 4 alpha.
        let (n, cell_m, te_m, load) = (256, 4000.0, 20_000.0, 1000.0);
        let mut dh = vec![0.0; n * n];
        for z in 0..n {
            dh[z * n + n / 2] = load;
        }
        let e = flexural_elevation(&dh, n, cell_m, te_m, 0.0);
        let row = n / 2;
        let alpha = flexural_parameter_m(te_m);
        let profile = |x: usize| e[row * n + n / 2 + x];
        assert!(profile(1) < 0.0, "moat next to the load: {}", profile(1));
        let crossing = (1..n / 2 - 1)
            .find(|&x| profile(x) < 0.0 && profile(x + 1) >= 0.0)
            .expect("the moat changes sign");
        // Linear interpolation between cell centres.
        let (a, b) = (profile(crossing), profile(crossing + 1));
        let zero_m = (crossing as f64 + a / (a - b)) * cell_m;
        let want_m = 0.75 * std::f64::consts::PI * alpha;
        assert!(
            (zero_m - want_m).abs() <= cell_m,
            "sign change at {zero_m} m, oracle {want_m} m (alpha {alpha} m)"
        );
        // Shape: beyond the load's own cell the profile matches the closed form
        // within a few percent of the moat depth.
        let q = RHO_C * G * load * cell_m;
        let d = rigidity(te_m);
        let oracle = |x_m: f64| {
            let s = x_m / alpha;
            -q * alpha * alpha * alpha / (8.0 * d) * libm::exp(-s) * (libm::cos(s) + libm::sin(s))
        };
        let depth = oracle(cell_m).abs();
        for x in 2..60 {
            let got = profile(x);
            let want = oracle(x as f64 * cell_m);
            assert!(
                (got - want).abs() <= 0.05 * depth,
                "x = {x} cells: {got} m vs oracle {want} m"
            );
        }
    }
}
