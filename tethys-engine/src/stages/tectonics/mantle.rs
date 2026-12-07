//! Layered-viscosity mantle flow on the wrapped coarse grid: density anomalies
//! in a stack of constant-viscosity layers become air-loaded dynamic
//! topography.
//!
//! Viscosity depends on depth only, so every horizontal Fourier mode decouples
//! and its flow depends on the wavenumber magnitude `k` alone. For each
//! distinct `k` of the solve grid a 4J x 4J linear system (J layers; free slip
//! at the top and bottom, velocity and stress continuous at every interface)
//! is solved once per source layer, in a basis of exponentials that only decay
//! away from each layer boundary (RESEARCH "The mantle kernel"). That gives a
//! kernel per (|k|, source layer): topography, surface speed, shear traction
//! under the lid and vertical velocity at the top of the deepest layer, per
//! 1 kg/m3 of layer-mean density anomaly. A solve is then one forward
//! transform per carrying layer, a multiply, and one inverse transform, all on
//! the periodic `MixedRadixFft`.

use crate::par::map_ranges;
use crate::pipeline::EngineError;
use crate::stages::crust::{MixedRadixFft, RHO_M};

// note: duplicates the private gravity constant of `crust::flexure` (two uses).
pub(crate) const G: f64 = 9.81;

/// One constant-viscosity layer of the mantle, depths below the surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Layer {
    pub(super) top_m: f64,
    pub(super) bottom_m: f64,
    pub(super) eta_pa_s: f64,
}

/// The default radial profile: lithosphere lid, asthenosphere, upper mantle,
/// transition zone and four lower-mantle layers (RESEARCH "Layer table"). The
/// viscosities are ASSUMED typical values (RESEARCH A1); only their contrasts
/// matter for topography (all of them times ten leaves it unchanged). Layer 0
/// carries no density: the plate's own weight is already in the thermal
/// seafloor depth, and counting it again would double count.
pub(super) const LAYERS: [Layer; 8] = [
    Layer {
        top_m: 0.0,
        bottom_m: 100e3,
        eta_pa_s: 1e23,
    },
    Layer {
        top_m: 100e3,
        bottom_m: 250e3,
        eta_pa_s: 1e20,
    },
    Layer {
        top_m: 250e3,
        bottom_m: 410e3,
        eta_pa_s: 1e21,
    },
    Layer {
        top_m: 410e3,
        bottom_m: 660e3,
        eta_pa_s: 1e21,
    },
    Layer {
        top_m: 660e3,
        bottom_m: 1000e3,
        eta_pa_s: 3e22,
    },
    Layer {
        top_m: 1000e3,
        bottom_m: 1500e3,
        eta_pa_s: 3e22,
    },
    Layer {
        top_m: 1500e3,
        bottom_m: 2000e3,
        eta_pa_s: 3e22,
    },
    Layer {
        top_m: 2000e3,
        bottom_m: 2890e3,
        eta_pa_s: 3e22,
    },
];

/// Coarse cells per solve cell at the default width: 19.2 km solve cells at
/// the 4.8 km coarse cell. The wavelengths of interest are 300 to 1,000 km, so
/// a transform of a quarter of the side loses nothing visible (D-22, RESEARCH
/// "Grid choice" and Open Question 9).
pub(super) const SOLVE_CELL_COARSE_CELLS: usize = 4;

/// A source layer whose top lies deeper than this many wavelengths per 2 pi
/// (`k` times depth) responds with less than e^-700, which underflows to
/// zero: its kernel is zero and its solve skipped.
const MAX_KZ: f64 = 700.0;

/// Kernel of one source layer at one wavenumber, per 1 kg/m3 of layer-mean
/// density anomaly: [air-loaded topography (m, positive up), surface speed
/// amplitude along k (m/s), shear traction on the lid base (Pa), vertical
/// velocity at the top of the deepest layer (m/s, positive down)].
type Kernel = [f64; 4];

/// A system the kernel solve could not factor (a zero or non-finite pivot).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Singular {
    k: f64,
}

/// The four fields of the solution in one layer as linear forms in its
/// coefficients (A, B, C, D): rows W, U, S, T, at distance `s` below the layer
/// top and `sp` above its bottom (both in units of 1/k). A and B decay
/// downward from the top, C and D upward from the bottom, so no exponential
/// exceeds one.
fn basis(s: f64, sp: f64) -> [[f64; 4]; 4] {
    let (es, ep) = (libm::exp(-s), libm::exp(-sp));
    [
        [es, s * es, ep, sp * ep],
        [-es, (1.0 - s) * es, ep, (sp - 1.0) * ep],
        [-2.0 * es, -2.0 * s * es, 2.0 * ep, 2.0 * sp * ep],
        [
            2.0 * es,
            2.0 * (s - 1.0) * es,
            2.0 * ep,
            2.0 * (sp - 1.0) * ep,
        ],
    ]
}

/// LU factors of a dense square matrix (row-major, `n` x `n`) with partial
/// pivoting in fixed order, and the row permutation.
pub(crate) struct Lu {
    n: usize,
    a: Vec<f64>,
    perm: Vec<usize>,
}

impl Lu {
    /// Factors `a`, or `None` when a pivot is zero or not finite.
    pub(crate) fn factor(mut a: Vec<f64>, n: usize) -> Option<Lu> {
        let mut perm: Vec<usize> = (0..n).collect();
        for col in 0..n {
            let mut best = col;
            for row in col + 1..n {
                if a[row * n + col].abs() > a[best * n + col].abs() {
                    best = row;
                }
            }
            let pivot = a[best * n + col];
            if pivot == 0.0 || !pivot.is_finite() {
                return None;
            }
            if best != col {
                for c in 0..n {
                    a.swap(col * n + c, best * n + c);
                }
                perm.swap(col, best);
            }
            for row in col + 1..n {
                let f = a[row * n + col] / a[col * n + col];
                a[row * n + col] = f;
                for c in col + 1..n {
                    a[row * n + c] -= f * a[col * n + c];
                }
            }
        }
        Some(Lu { n, a, perm })
    }

    /// Solves `A x = b`.
    pub(crate) fn solve(&self, b: &[f64]) -> Vec<f64> {
        let n = self.n;
        let mut x: Vec<f64> = self.perm.iter().map(|&p| b[p]).collect();
        for row in 1..n {
            let mut sum = x[row];
            for (a, xc) in self.a[row * n..row * n + row].iter().zip(&x[..row]) {
                sum -= a * xc;
            }
            x[row] = sum;
        }
        for row in (0..n).rev() {
            let mut sum = x[row];
            for (a, xc) in self.a[row * n + row + 1..(row + 1) * n]
                .iter()
                .zip(&x[row + 1..n])
            {
                sum -= a * xc;
            }
            x[row] = sum / self.a[row * n + row];
        }
        x
    }
}

/// The kernel of every source layer of `layers` at wavenumber `k` (1/m), with
/// the vertical velocity read at the top of layer `w_layer`.
///
/// The stress rows are scaled by each layer's viscosity over the first
/// layer's: without it the matrix condition number is about 1e22 and the
/// answer is wrong beyond k z of about 15 (RESEARCH pitfall 8). Source layers
/// deeper than `MAX_KZ` get the zero kernel.
fn kernels_at(k: f64, layers: &[Layer], w_layer: usize) -> Result<Vec<Kernel>, Singular> {
    let count = layers.len();
    let delta: Vec<f64> = layers.iter().map(|l| k * (l.bottom_m - l.top_m)).collect();
    let eta0 = layers[0].eta_pa_s;
    let rel: Vec<f64> = layers.iter().map(|l| l.eta_pa_s / eta0).collect();
    let n = 4 * count;
    let mut m = vec![0.0; n * n];
    let mut put = |row: usize, col: usize, values: &[f64; 4], scale: f64| {
        for (c, v) in values.iter().enumerate() {
            m[row * n + col + c] = scale * v;
        }
    };
    let top = basis(0.0, delta[0]);
    put(0, 0, &top[0], 1.0);
    put(1, 0, &top[3], 1.0);
    for j in 0..count - 1 {
        let (here, next) = (basis(delta[j], 0.0), basis(0.0, delta[j + 1]));
        let row = 2 + 4 * j;
        for (r, (a, b)) in [
            (1.0, 1.0),
            (1.0, 1.0),
            (rel[j], rel[j + 1]),
            (rel[j], rel[j + 1]),
        ]
        .into_iter()
        .enumerate()
        {
            put(row + r, 4 * j, &here[r], a);
            put(row + r, 4 * j + 4, &next[r], -b);
        }
    }
    let bottom = basis(delta[count - 1], 0.0);
    let last = 2 + 4 * (count - 1);
    put(last, 4 * (count - 1), &bottom[0], 1.0);
    put(last + 1, 4 * (count - 1), &bottom[3], 1.0);
    let lu = Lu::factor(m, n).ok_or(Singular { k })?;

    let mut out = Vec::with_capacity(count);
    for src in 0..count {
        if k * layers[src].top_m > MAX_KZ {
            out.push([0.0; 4]);
            continue;
        }
        let mut f = vec![0.0; count];
        f[src] = G / (layers[src].eta_pa_s * k * k);
        let mut r = vec![0.0; n];
        r[0] = -f[0];
        r[1] = -f[0];
        for j in 0..count - 1 {
            let row = 2 + 4 * j;
            r[row] = f[j + 1] - f[j];
            r[row + 3] = rel[j + 1] * f[j + 1] - rel[j] * f[j];
        }
        r[last] = -f[count - 1];
        r[last + 1] = -f[count - 1];
        let x = lu.solve(&r);
        let (a, b, c, d) = (x[0], x[1], x[2], x[3]);
        let e0 = libm::exp(-delta[0]);
        let s0 = -2.0 * a + 2.0 * (c + d * delta[0]) * e0;
        let u0 = (-a + b) + (c - d + d * delta[0]) * e0;
        let t_base = 2.0 * (a - b + b * delta[0]) * e0 + 2.0 * (c - d) + f[0];
        let w = &x[4 * w_layer..4 * w_layer + 4];
        let w_top = w[0] + (w[2] + w[3] * delta[w_layer]) * libm::exp(-delta[w_layer]) + f[w_layer];
        out.push([-eta0 * k * s0 / (RHO_M * G), u0, eta0 * k * t_base, w_top]);
    }
    Ok(out)
}

/// The side of the solve grid for a domain of `n` coarse cells: `n` over the
/// largest of `SOLVE_CELL_COARSE_CELLS`, 2 and 1 that divides it into a size
/// whose only prime factors are 2, 3 and 5.
///
/// # Errors
///
/// When `n` itself has another prime factor.
pub(super) fn solve_cells(n: usize) -> Result<usize, EngineError> {
    [SOLVE_CELL_COARSE_CELLS, 2, 1]
        .into_iter()
        .filter(|&f| n.is_multiple_of(f))
        .map(|f| n / f)
        .find(|&m| MixedRadixFft::new(m).is_some())
        .ok_or_else(|| EngineError::Stage {
            stage: "tectonics",
            message: format!(
                "the mantle solve needs a domain of 2-3-5 smooth coarse cells, got {n}"
            ),
        })
}

/// The layered mantle on one `m` x `m` periodic solve grid: the kernel of
/// every (wavenumber magnitude, carrying layer) and the transform.
pub(super) struct Mantle {
    m: usize,
    cell_m: f64,
    fft: MixedRadixFft,
    /// For every cell of the grid, the index of its wavenumber magnitude in
    /// the sorted table of distinct ones.
    class: Vec<u32>,
    /// `kernels[class * CARRYING + (layer - 1)]`: layers 1.. carry density.
    kernels: Vec<Kernel>,
}

/// Layers that carry density (all but the lid).
const CARRYING: usize = LAYERS.len() - 1;

impl Mantle {
    /// The mantle of an `m` x `m` grid of `cell_m`-metre cells.
    ///
    /// # Errors
    ///
    /// When `m` is not 2-3-5 smooth, or a kernel system is singular.
    pub(super) fn new(m: usize, cell_m: f64) -> Result<Mantle, EngineError> {
        let fft = MixedRadixFft::new(m).ok_or_else(|| EngineError::Stage {
            stage: "tectonics",
            message: format!("the mantle solve grid of {m} cells is not 2-3-5 smooth"),
        })?;
        let signed = |i: usize| -> u64 { (if i <= m / 2 { i } else { m - i }) as u64 };
        let half = m / 2;
        let mut squares: Vec<u64> = Vec::new();
        for a in 0..=half {
            for b in a..=half {
                squares.push((a * a + b * b) as u64);
            }
        }
        squares.sort_unstable();
        squares.dedup();
        let class: Vec<u32> = (0..m * m)
            .map(|c| {
                let (a, b) = (signed(c % m), signed(c / m));
                squares
                    .binary_search(&(a * a + b * b))
                    .expect("every wavenumber magnitude is in the table") as u32
            })
            .collect();
        let side_m = m as f64 * cell_m;
        let rows = map_ranges(squares.len(), |range| {
            range
                .map(|q| {
                    if squares[q] == 0 {
                        return Ok(vec![[0.0; 4]; CARRYING]);
                    }
                    let k = 2.0 * std::f64::consts::PI * (squares[q] as f64).sqrt() / side_m;
                    kernels_at(k, &LAYERS, LAYERS.len() - 1).map(|mut all| all.split_off(1))
                })
                .collect()
        });
        let mut kernels = Vec::with_capacity(rows.len() * CARRYING);
        for row in rows {
            match row {
                Ok(row) => kernels.extend(row),
                Err(Singular { k }) => {
                    return Err(EngineError::Stage {
                        stage: "tectonics",
                        message: format!(
                            "the mantle layer table is singular at wavenumber {k:e} per metre"
                        ),
                    });
                }
            }
        }
        Ok(Mantle {
            m,
            cell_m,
            fft,
            class,
            kernels,
        })
    }

    /// The transform of layer `layer`'s density field (`layer` indexes the
    /// carrying layers) times the kernel `component`; `None` for a field of
    /// zeros.
    fn weighted_spectrum(
        &self,
        layer: usize,
        field: &[f64],
        component: usize,
    ) -> Option<(Vec<f64>, Vec<f64>)> {
        let cells = self.m * self.m;
        assert_eq!(field.len(), cells, "density layer {layer} is the grid");
        if field.iter().all(|&v| v == 0.0) {
            return None;
        }
        let mut re = field.to_vec();
        let mut im = vec![0.0; cells];
        self.fft.transform2(&mut re, &mut im, false);
        for c in 0..cells {
            let weight = self.kernels[self.class[c] as usize * CARRYING + layer][component];
            re[c] *= weight;
            im[c] *= weight;
        }
        Some((re, im))
    }

    /// The real field of a spectrum.
    fn invert(&self, mut re: Vec<f64>, mut im: Vec<f64>) -> Vec<f64> {
        self.fft.transform2(&mut re, &mut im, true);
        re
    }

    /// The sum over layers of the kernel `component` applied to `density`.
    fn solve_component(&self, density: &[Vec<f64>], component: usize) -> Vec<f64> {
        assert_eq!(
            density.len(),
            CARRYING,
            "one density field per carrying layer"
        );
        let cells = self.m * self.m;
        let (mut acc_re, mut acc_im) = (vec![0.0; cells], vec![0.0; cells]);
        for (layer, field) in density.iter().enumerate() {
            if let Some((re, im)) = self.weighted_spectrum(layer, field, component) {
                for c in 0..cells {
                    acc_re[c] += re[c];
                    acc_im[c] += im[c];
                }
            }
        }
        self.invert(acc_re, acc_im)
    }

    /// Air-loaded dynamic topography in metres (positive up) on the solve grid
    /// from layer-mean density anomalies in kg/m3, one `m` x `m` field per
    /// carrying layer (layers 1.. of `LAYERS`, shallowest first). The mean
    /// (`k = 0`) mode carries no flow and is dropped.
    pub(super) fn solve(&self, density: &[Vec<f64>]) -> Vec<f64> {
        self.solve_component(density, 0)
    }

    /// Upward velocity in m/s at the top of the deepest layer (2,000 km) on
    /// the solve grid, from the same density fields as `solve`.
    pub(super) fn upwelling(&self, density: &[Vec<f64>]) -> Vec<f64> {
        let mut w = self.solve_component(density, 3);
        for v in &mut w {
            *v = -*v;
        }
        w
    }

    /// `field` (on the solve grid) with the modes of wavelength above
    /// `longest_m` removed (always including the mean) and the rest weighted by
    /// a Gaussian of standard deviation `sigma_m` in space, `exp(-(k sigma)^2 /
    /// 2)` in wavenumber: a band that keeps wavelengths from about
    /// `2 pi sigma` up to `longest_m`.
    pub(super) fn band_pass(&self, field: &[f64], longest_m: f64, sigma_m: f64) -> Vec<f64> {
        let m = self.m;
        let cells = m * m;
        assert_eq!(field.len(), cells, "the field is the solve grid");
        let side_m = m as f64 * self.cell_m;
        let signed = |i: usize| -> f64 { (if i <= m / 2 { i } else { m - i }) as f64 };
        let mut re = field.to_vec();
        let mut im = vec![0.0; cells];
        self.fft.transform2(&mut re, &mut im, false);
        for c in 0..cells {
            let (a, b) = (signed(c % m), signed(c / m));
            let index = (a * a + b * b).sqrt();
            let weight = if index == 0.0 || side_m / index > longest_m {
                0.0
            } else {
                let k = 2.0 * std::f64::consts::PI * index / side_m;
                libm::exp(-0.5 * k * k * sigma_m * sigma_m)
            };
            re[c] *= weight;
            im[c] *= weight;
        }
        self.invert(re, im)
    }

    /// Shear traction of the mantle flow on the base of the lid, in Pa on the
    /// solve grid, as (x, z) components, from the same density fields as
    /// `solve`: the traction kernel times `i k-hat` (RESEARCH "Basal drag for
    /// 02.5"). The mean mode carries none, and a component is zero where its
    /// axis index sits at the Nyquist frequency, because `i k-hat` is odd and a
    /// real field cannot hold that mode (RESEARCH pitfall 7).
    pub(super) fn traction(&self, density: &[Vec<f64>]) -> (Vec<f64>, Vec<f64>) {
        assert_eq!(
            density.len(),
            CARRYING,
            "one density field per carrying layer"
        );
        let (m, cells) = (self.m, self.m * self.m);
        let (mut sum_re, mut sum_im) = (vec![0.0; cells], vec![0.0; cells]);
        for (layer, field) in density.iter().enumerate() {
            if let Some((re, im)) = self.weighted_spectrum(layer, field, 2) {
                for c in 0..cells {
                    sum_re[c] += re[c];
                    sum_im[c] += im[c];
                }
            }
        }
        let signed = |i: usize| -> f64 {
            if i <= m / 2 {
                i as f64
            } else {
                i as f64 - m as f64
            }
        };
        let nyquist = |i: usize| m.is_multiple_of(2) && i == m / 2;
        // Multiplies the summed spectrum by `i k_axis / |k|` and inverts it.
        let component = |along_x: bool| -> Vec<f64> {
            let (mut re, mut im) = (vec![0.0; cells], vec![0.0; cells]);
            for c in 0..cells {
                let (a, b) = (c % m, c / m);
                let axis = if along_x { a } else { b };
                let (sa, sb) = (signed(a), signed(b));
                let length = (sa * sa + sb * sb).sqrt();
                if length == 0.0 || nyquist(axis) {
                    continue;
                }
                let direction = signed(axis) / length;
                re[c] = -direction * sum_im[c];
                im[c] = direction * sum_re[c];
            }
            self.invert(re, im)
        };
        (component(true), component(false))
    }

    /// The dynamic topography of two sources, each on its own and the layer
    /// that contributes most at every cell of their sum. `slab` and `plume`
    /// are density fields as for `solve`.
    pub(super) fn solve_split(&self, slab: &[Vec<f64>], plume: &[Vec<f64>]) -> MantleDiag {
        let cells = self.m * self.m;
        let slab_m = self.solve(slab);
        let plume_m = self.solve(plume);
        let mut best = vec![0.0_f64; cells];
        let mut dominant_layer = vec![0_u8; cells];
        for (layer, (a, b)) in slab.iter().zip(plume).enumerate() {
            let total: Vec<f64> = a.iter().zip(b).map(|(x, y)| x + y).collect();
            let Some((re, im)) = self.weighted_spectrum(layer, &total, 0) else {
                continue;
            };
            let own = self.invert(re, im);
            for c in 0..cells {
                if own[c].abs() > best[c] {
                    best[c] = own[c].abs();
                    dominant_layer[c] = layer as u8 + 1;
                }
            }
        }
        MantleDiag {
            m: self.m,
            cell_km: self.cell_m / 1000.0,
            slab_m: slab_m.iter().map(|&v| v as f32).collect(),
            plume_m: plume_m.iter().map(|&v| v as f32).collect(),
            dominant_layer,
        }
    }
}

/// Myr over which the uplift rate is a difference of dynamic topography
/// (RESEARCH "Rate and age"; the window is rounded to whole snapshots).
pub(super) const RATE_WINDOW_MYR: f64 = 20.0;

/// A cell counts as uplifted in a snapshot when its dynamic topography is at
/// least this many metres.
pub(super) const UPLIFT_THRESHOLD_M: f64 = 100.0;

/// The uplift rate (m/Myr) and age (Myr) of every cell from solves of its
/// dynamic topography `snapshot_myr` apart: `snapshots[0]` is the present and
/// `snapshots[k]` the one `k` spacings earlier.
///
/// The rate is `(h_0 - h_m) / (m snapshot_myr)` with `m` the snapshots that
/// span `RATE_WINDOW_MYR`, within the ones there are. The age is
/// `snapshot_myr` times the consecutive snapshots from the present at or above
/// `UPLIFT_THRESHOLD_M`, at most as many as there are earlier snapshots. With
/// no earlier snapshot both are zero.
pub(super) fn uplift_rate_and_age(
    snapshots: &[Vec<f64>],
    snapshot_myr: f64,
) -> (Vec<f64>, Vec<f64>) {
    let Some(present) = snapshots.first() else {
        return (Vec::new(), Vec::new());
    };
    let earlier = snapshots.len() - 1;
    if earlier == 0 {
        return (vec![0.0; present.len()], vec![0.0; present.len()]);
    }
    let window = (libm::round(RATE_WINDOW_MYR / snapshot_myr) as usize).clamp(1, earlier);
    let span_myr = window as f64 * snapshot_myr;
    let rate = present
        .iter()
        .zip(&snapshots[window])
        .map(|(now, then)| (now - then) / span_myr)
        .collect();
    let age = (0..present.len())
        .map(|c| {
            let uplifted = snapshots
                .iter()
                .take_while(|h| h[c] >= UPLIFT_THRESHOLD_M)
                .count();
            snapshot_myr * uplifted.min(earlier) as f64
        })
        .collect();
    (rate, age)
}

/// The present dynamic topography split by source, on the `m` x `m` solve
/// grid (row-major, periodic): what the slabs and the plumes each contribute,
/// and which layer of the mantle contributes most at each cell.
#[derive(Debug, Clone, PartialEq)]
pub struct MantleDiag {
    /// Cells a side of the solve grid.
    pub m: usize,
    /// Kilometres per solve cell.
    pub cell_km: f64,
    /// Air-loaded topography of the slabs alone, metres, positive up.
    pub slab_m: Vec<f32>,
    /// Air-loaded topography of the plume heads and conduits alone, metres.
    pub plume_m: Vec<f32>,
    /// Index into the layer table (1 is the shallowest density-carrying
    /// layer) of the layer whose own contribution to the total is largest in
    /// magnitude; 0 where no layer contributes.
    pub dominant_layer: Vec<u8>,
}

impl MantleDiag {
    /// The depth band of layer `layer` of the layer table, as (top, bottom) in
    /// kilometres; `None` for an index outside the table.
    pub fn band_km(layer: u8) -> Option<(f64, f64)> {
        LAYERS
            .get(usize::from(layer))
            .map(|l| (l.top_m / 1000.0, l.bottom_m / 1000.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO_PI: f64 = 2.0 * std::f64::consts::PI;

    fn rel(a: f64, b: f64) -> f64 {
        (a - b).abs() / b.abs().max(f64::MIN_POSITIVE)
    }

    /// A buried sheet of density in a uniform-viscosity column: closed form
    /// of the topography per 1 kg/m3, integrated over the sheet's thickness.
    #[test]
    fn uniform_viscosity_sheet_matches_the_closed_form() {
        let z1 = 100e3;
        for kz in [0.1, 1.0, 4.0, 16.0, 60.0, 300.0] {
            let k = kz / z1;
            let thickness = 0.2 / k;
            let z2 = z1 + thickness;
            let eta = 1e21;
            let layers = [
                Layer {
                    top_m: 0.0,
                    bottom_m: z1,
                    eta_pa_s: eta,
                },
                Layer {
                    top_m: z1,
                    bottom_m: z2,
                    eta_pa_s: eta,
                },
                Layer {
                    top_m: z2,
                    bottom_m: z2 + 60.0 / k,
                    eta_pa_s: eta,
                },
            ];
            let kernels = kernels_at(k, &layers, 2).expect("factors");
            let integral =
                (((2.0 + k * z1) * libm::exp(-k * z1)) - ((2.0 + k * z2) * libm::exp(-k * z2))) / k;
            let want = -integral / RHO_M;
            let got = kernels[1][0];
            assert!(got.is_finite(), "kz {kz}: {got}");
            assert!(rel(got, want) < 1e-5, "kz {kz}: {got:e} vs {want:e}");
        }
    }

    /// The golden kernel values of the Python reference (`ref_kernel.py`),
    /// 1 kg/m3 in the layer, default layer table.
    #[test]
    fn kernel_matches_the_reference_values() {
        let golden: [(f64, usize, Kernel); 5] = [
            (
                500.0,
                1,
                [
                    -19.68482745332629,
                    1.774803988711635e-13,
                    263859.1708844776,
                    7.596906805855923e-21,
                ],
            ),
            (
                1000.0,
                1,
                [
                    -29.75827698609037,
                    5.375227424361051e-13,
                    235107.2524614457,
                    3.76087837230455e-16,
                ],
            ),
            (
                1000.0,
                3,
                [
                    -4.371740370508649,
                    1.04321571340184e-13,
                    80005.08901289938,
                    7.223255618330099e-15,
                ],
            ),
            (
                3000.0,
                5,
                [
                    -4.915629154911309,
                    4.25119388648716e-13,
                    41622.99569671803,
                    1.345451190189897e-11,
                ],
            ),
            (
                7000.0,
                3,
                [
                    -34.16616881250452,
                    6.602649225566806e-12,
                    113677.1804908487,
                    1.024434148330682e-11,
                ],
            ),
        ];
        for (wavelength_km, layer, want) in golden {
            let k = TWO_PI / (wavelength_km * 1e3);
            let got = kernels_at(k, &LAYERS, LAYERS.len() - 1).expect("factors")[layer];
            for (name, (g, w)) in ["h", "U", "tau", "W"].iter().zip(got.iter().zip(want)) {
                assert!(
                    rel(*g, w) < 1e-9,
                    "{wavelength_km} km layer {layer} {name}: {g:e} vs {w:e}"
                );
            }
        }
    }

    #[test]
    fn topography_depends_on_viscosity_contrasts_only() {
        let k = TWO_PI / 1500e3;
        let slower: Vec<Layer> = LAYERS
            .iter()
            .map(|l| Layer {
                eta_pa_s: 10.0 * l.eta_pa_s,
                ..*l
            })
            .collect();
        let base = kernels_at(k, &LAYERS, 7).expect("factors");
        let tenfold = kernels_at(k, &slower, 7).expect("factors");
        for (layer, (a, b)) in base.iter().zip(&tenfold).enumerate() {
            assert!(
                rel(b[0], a[0]) < 1e-12,
                "layer {layer} h {:e} {:e}",
                a[0],
                b[0]
            );
            assert!(rel(10.0 * b[1], a[1]) < 1e-10, "layer {layer} U");
            assert!(rel(b[2], a[2]) < 1e-10, "layer {layer} tau");
            assert!(rel(10.0 * b[3], a[3]) < 1e-9, "layer {layer} W");
        }
    }

    /// A load inside the lid is held up isostatically: the air-loaded
    /// topography is the isostatic value, more so at longer wavelengths.
    #[test]
    fn a_lid_layer_load_is_isostatic() {
        let isostatic = -(LAYERS[0].bottom_m - LAYERS[0].top_m) / RHO_M;
        for (wavelength_km, want) in [(7000.0, 0.99), (1000.0, 1.03)] {
            let k = TWO_PI / (wavelength_km * 1e3);
            let h = kernels_at(k, &LAYERS, 7).expect("factors")[0][0];
            let ratio = h / isostatic;
            assert!(
                (ratio - want).abs() < 0.03,
                "{wavelength_km} km: ratio {ratio}"
            );
        }
    }

    #[test]
    fn the_solve_grid_is_a_smooth_divisor_of_the_domain() {
        assert_eq!(solve_cells(1536).expect("smooth"), 384);
        assert_eq!(solve_cells(160).expect("smooth"), 40);
        assert_eq!(solve_cells(6).expect("smooth"), 3);
        assert!(solve_cells(7).is_err());
    }

    /// One harmonic in one layer comes back as that harmonic times its
    /// kernel, and the whole solve has zero mean.
    #[test]
    fn a_single_harmonic_solves_to_its_kernel() {
        let (m, cell_m) = (48, 20e3);
        let mantle = Mantle::new(m, cell_m).expect("builds");
        let amplitude = 2.0;
        let mut density: Vec<Vec<f64>> = vec![vec![0.0; m * m]; CARRYING];
        for j in 0..m {
            for i in 0..m {
                density[1][j * m + i] =
                    amplitude * libm::cos(TWO_PI * 3.0 * (i as f64 + 0.5) / m as f64);
            }
        }
        let h = mantle.solve(&density);
        let k = TWO_PI * 3.0 / (m as f64 * cell_m);
        let kernel = kernels_at(k, &LAYERS, 7).expect("factors")[2][0];
        for (i, &got) in h.iter().take(m).enumerate() {
            let want = kernel * amplitude * libm::cos(TWO_PI * 3.0 * (i as f64 + 0.5) / m as f64);
            assert!(
                (got - want).abs() < 1e-9 * want.abs().max(1.0),
                "cell {i}: {got} vs {want}"
            );
        }
        let mean = h.iter().sum::<f64>() / h.len() as f64;
        assert!(mean.abs() < 1e-9, "mean {mean}");
    }

    /// A heavy blob depresses the surface above it and the response is finite.
    #[test]
    fn a_heavy_blob_depresses_the_surface_above_it() {
        let (m, cell_m) = (48, 20e3);
        let mantle = Mantle::new(m, cell_m).expect("builds");
        let mut density: Vec<Vec<f64>> = vec![vec![0.0; m * m]; CARRYING];
        density[2][(m / 2) * m + m / 2] = 50.0;
        let h = mantle.solve(&density);
        assert!(h.iter().all(|v| v.is_finite()));
        let centre = h[(m / 2) * m + m / 2];
        assert!(centre < 0.0, "centre {centre}");
        assert!(
            h.iter().all(|&v| v >= centre),
            "the minimum is under the blob"
        );
    }

    /// The solve is linear: slab plus plume equals the two solved apart, and a
    /// source in one layer has that layer as its dominant one.
    #[test]
    fn slab_and_plume_parts_sum_to_the_total() {
        let (m, cell_m) = (48, 20e3);
        let mantle = Mantle::new(m, cell_m).expect("builds");
        let mut slab: Vec<Vec<f64>> = vec![vec![0.0; m * m]; CARRYING];
        let mut plume: Vec<Vec<f64>> = vec![vec![0.0; m * m]; CARRYING];
        for (layer, (s, p)) in slab.iter_mut().zip(&mut plume).enumerate() {
            for c in 0..m * m {
                let (i, j) = ((c % m) as f64, (c / m) as f64);
                if layer % 2 == 1 {
                    s[c] = 3.0 * libm::sin(0.31 * i + 0.17 * j + layer as f64);
                }
                if layer % 3 != 1 {
                    p[c] = -2.0 * libm::cos(0.23 * i - 0.11 * j + layer as f64);
                }
            }
        }
        let sum: Vec<Vec<f64>> = slab
            .iter()
            .zip(&plume)
            .map(|(a, b)| a.iter().zip(b).map(|(x, y)| x + y).collect())
            .collect();
        let whole = mantle.solve(&sum);
        let diag = mantle.solve_split(&slab, &plume);
        for (c, &total) in whole.iter().enumerate().take(m * m) {
            let parts = f64::from(diag.slab_m[c]) + f64::from(diag.plume_m[c]);
            assert!(
                (parts - total).abs() < 1e-5 * total.abs().max(1.0),
                "cell {c}: {parts} vs {total}"
            );
        }
        assert_eq!(diag.m, m);
        assert!((diag.cell_km - 20.0).abs() < 1e-12);

        let mut one: Vec<Vec<f64>> = vec![vec![0.0; m * m]; CARRYING];
        one[2][(m / 2) * m + m / 2] = -40.0;
        let none: Vec<Vec<f64>> = vec![vec![0.0; m * m]; CARRYING];
        let diag = mantle.solve_split(&none, &one);
        let layer = 3_u8;
        let total = mantle.solve(&one);
        for (c, &d) in diag.dominant_layer.iter().enumerate() {
            if total[c].abs() > 1e-9 {
                assert_eq!(d, layer, "cell {c}");
            }
        }
        assert_eq!(MantleDiag::band_km(layer), Some((410.0, 660.0)));
        assert_eq!(MantleDiag::band_km(LAYERS.len() as u8), None);
    }

    /// A buoyant (light) deep blob drives the flow up above it, and the
    /// vertical velocity is the kernel's, signed upward.
    #[test]
    fn a_light_deep_blob_upwells_above_itself() {
        let (m, cell_m) = (48, 20e3);
        let mantle = Mantle::new(m, cell_m).expect("builds");
        let mut density: Vec<Vec<f64>> = vec![vec![0.0; m * m]; CARRYING];
        density[5][(m / 2) * m + m / 2] = -30.0;
        let w = mantle.upwelling(&density);
        let centre = w[(m / 2) * m + m / 2];
        assert!(centre > 0.0, "centre {centre}");
        assert!(w.iter().all(|&v| v <= centre), "the maximum is above it");
        let mean = w.iter().sum::<f64>() / w.len() as f64;
        assert!(mean.abs() < 1e-18, "mean {mean}");
    }

    /// The band keeps what lies between its two wavelengths and drops the
    /// longer modes and the mean.
    #[test]
    fn the_band_pass_drops_long_modes_and_smooths_short_ones() {
        let (m, cell_m) = (48, 20e3);
        let mantle = Mantle::new(m, cell_m).expect("builds");
        let side = m as f64 * cell_m;
        let mode = |cycles: f64| -> Vec<f64> {
            (0..m * m)
                .map(|c| 5.0 + libm::cos(TWO_PI * cycles * ((c % m) as f64 + 0.5) / m as f64))
                .collect()
        };
        let (longest, sigma) = (side / 2.5, 100e3);
        // One and two cycles are longer than the cutoff: only the mean (5) goes too.
        for cycles in [1.0, 2.0] {
            let out = mantle.band_pass(&mode(cycles), longest, sigma);
            assert!(out.iter().all(|v| v.abs() < 1e-9), "{cycles} cycles");
        }
        // Four cycles pass, scaled by the Gaussian weight, and the mean is gone.
        let out = mantle.band_pass(&mode(4.0), longest, sigma);
        let k = TWO_PI * 4.0 / side;
        let want = libm::exp(-0.5 * k * k * sigma * sigma);
        for (i, &v) in out.iter().take(m).enumerate() {
            let at = libm::cos(TWO_PI * 4.0 * (i as f64 + 0.5) / m as f64);
            assert!(
                (v - want * at).abs() < 1e-9,
                "cell {i}: {v} vs {}",
                want * at
            );
        }
    }

    /// One harmonic in one layer gives a traction that is its kernel times
    /// `i k-hat`: along the harmonic, a quarter cycle off, with no cross
    /// component, finite, zero mean, and empty at the Nyquist row and column.
    #[test]
    fn traction_of_a_single_harmonic_matches_its_kernel() {
        let (m, cell_m) = (48, 20e3);
        let mantle = Mantle::new(m, cell_m).expect("builds");
        let amplitude = 2.0;
        let mut density: Vec<Vec<f64>> = vec![vec![0.0; m * m]; CARRYING];
        let theta = |i: usize| TWO_PI * 3.0 * (i as f64 + 0.5) / m as f64;
        for j in 0..m {
            for i in 0..m {
                density[1][j * m + i] = amplitude * libm::cos(theta(i));
            }
        }
        let (tx, tz) = mantle.traction(&density);
        let k = TWO_PI * 3.0 / (m as f64 * cell_m);
        let kernel = kernels_at(k, &LAYERS, 7).expect("factors")[2][2];
        for (i, &got) in tx.iter().take(m).enumerate() {
            let want = -kernel * amplitude * libm::sin(theta(i));
            assert!(
                (got - want).abs() < 1e-9 * kernel.abs().max(1.0),
                "cell {i}: {got} vs {want}"
            );
        }
        assert!(tz.iter().all(|v| v.abs() < 1e-9 * kernel.abs()));
        for field in [&tx, &tz] {
            assert!(field.iter().all(|v| v.is_finite()));
            let mean = field.iter().sum::<f64>() / field.len() as f64;
            assert!(mean.abs() < 1e-9 * kernel.abs(), "mean {mean}");
        }
        // A cell of white noise has content at every mode: the Nyquist row of
        // the z component and column of the x component must still be empty.
        let mut noisy: Vec<Vec<f64>> = vec![vec![0.0; m * m]; CARRYING];
        for (c, v) in noisy[2].iter_mut().enumerate() {
            *v = libm::sin(1.7 * c as f64 + 0.3 * (c * c % 97) as f64);
        }
        let (nx, nz) = mantle.traction(&noisy);
        let spectrum = |field: &[f64]| {
            let (mut re, mut im) = (field.to_vec(), vec![0.0; m * m]);
            mantle.fft.transform2(&mut re, &mut im, false);
            re.iter()
                .zip(&im)
                .map(|(a, b)| (a * a + b * b).sqrt())
                .collect::<Vec<f64>>()
        };
        let (sx, sz) = (spectrum(&nx), spectrum(&nz));
        let peak = sx.iter().chain(&sz).fold(0.0_f64, |a, &b| a.max(b));
        assert!(peak > 0.0);
        for j in 0..m {
            assert!(sx[j * m + m / 2] < 1e-9 * peak, "x column row {j}");
        }
        for i in 0..m {
            assert!(sz[(m / 2) * m + i] < 1e-9 * peak, "z row column {i}");
        }
    }

    /// A heavy blob in layer 2 depresses the surface and drags the base of the
    /// lid toward it from every direction within 1,000 km.
    #[test]
    fn a_heavy_blob_depresses_and_its_traction_points_toward_it() {
        let (m, cell_m) = (48, 20e3);
        let mantle = Mantle::new(m, cell_m).expect("builds");
        let mut density: Vec<Vec<f64>> = vec![vec![0.0; m * m]; CARRYING];
        let centre = (m / 2, m / 2);
        density[2][centre.1 * m + centre.0] = 50.0;
        let h = mantle.solve(&density);
        assert!(h[centre.1 * m + centre.0] < 0.0);
        let (tx, tz) = mantle.traction(&density);
        let mut checked = 0;
        for c in 0..m * m {
            let (dx, dz) = (
                (c % m) as f64 - centre.0 as f64,
                (c / m) as f64 - centre.1 as f64,
            );
            let distance_km = (dx * dx + dz * dz).sqrt() * cell_m / 1e3;
            // The Nyquist row and column carry no traction by construction.
            let edge = dx.abs() == (m / 2) as f64 || dz.abs() == (m / 2) as f64;
            if edge || !(60.0..=1000.0).contains(&distance_km) {
                continue;
            }
            // The component along the direction to the blob is positive.
            let toward = -(tx[c] * dx + tz[c] * dz) / (dx * dx + dz * dz).sqrt();
            assert!(
                toward > 0.0,
                "cell ({dx}, {dz}) at {distance_km:.0} km: traction ({:e}, {:e})",
                tx[c],
                tz[c]
            );
            checked += 1;
        }
        assert!(checked > 100, "{checked} cells checked");
    }

    #[test]
    fn rate_is_the_snapshot_difference_over_the_window() {
        let at = |v: f64| vec![v, 2.0 * v];
        // Present, then 10, 20, 30 Myr earlier.
        let series = [at(300.0), at(250.0), at(100.0), at(40.0)];
        let (rate, _) = uplift_rate_and_age(&series, 10.0);
        // Window 20 Myr is two snapshots.
        assert_eq!(rate, vec![(300.0 - 100.0) / 20.0, (600.0 - 200.0) / 20.0]);
        // 30 Myr spacing: the window rounds to one snapshot.
        let (rate, _) = uplift_rate_and_age(&series, 30.0);
        assert_eq!(rate[0], (300.0 - 250.0) / 30.0);
        // Fewer snapshots than the window wants: the whole span there is.
        let (rate, _) = uplift_rate_and_age(&series[..2], 5.0);
        assert_eq!(rate[0], (300.0 - 250.0) / 5.0);
        let (rate, age) = uplift_rate_and_age(&series[..1], 10.0);
        assert_eq!((rate, age), (vec![0.0; 2], vec![0.0; 2]));
    }

    #[test]
    fn uplift_age_counts_consecutive_uplifted_snapshots() {
        // Per cell: heights at the present and 10, 20, 30, 40 Myr earlier.
        let heights: [[f64; 5]; 4] = [
            [150.0, 120.0, 100.0, 90.0, 400.0],
            [99.9, 500.0, 500.0, 500.0, 500.0],
            [-20.0, -30.0, -40.0, -50.0, -60.0],
            [200.0, 200.0, 200.0, 200.0, 200.0],
        ];
        let series: Vec<Vec<f64>> = (0..5)
            .map(|k| heights.iter().map(|cell| cell[k]).collect())
            .collect();
        let (_, age) = uplift_rate_and_age(&series, 10.0);
        // Three in a row (the threshold counts), none, none, and the cap of
        // four earlier snapshots.
        assert_eq!(age, vec![30.0, 0.0, 0.0, 40.0]);
    }
}
