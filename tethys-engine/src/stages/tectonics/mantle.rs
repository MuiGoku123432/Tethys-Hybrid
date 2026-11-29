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
pub(super) const G: f64 = 9.81;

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
struct Lu {
    n: usize,
    a: Vec<f64>,
    perm: Vec<usize>,
}

impl Lu {
    /// Factors `a`, or `None` when a pivot is zero or not finite.
    fn factor(mut a: Vec<f64>, n: usize) -> Option<Lu> {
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
    fn solve(&self, b: &[f64]) -> Vec<f64> {
        let n = self.n;
        let mut x: Vec<f64> = self.perm.iter().map(|&p| b[p]).collect();
        for row in 1..n {
            let mut sum = x[row];
            for c in 0..row {
                sum -= self.a[row * n + c] * x[c];
            }
            x[row] = sum;
        }
        for row in (0..n).rev() {
            let mut sum = x[row];
            for c in row + 1..n {
                sum -= self.a[row * n + c] * x[c];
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
            fft,
            class,
            kernels,
        })
    }

    /// Air-loaded dynamic topography in metres (positive up) on the solve grid
    /// from layer-mean density anomalies in kg/m3, one `m` x `m` field per
    /// carrying layer (layers 1.. of `LAYERS`, shallowest first). The mean
    /// (`k = 0`) mode carries no flow and is dropped.
    pub(super) fn solve(&self, density: &[Vec<f64>]) -> Vec<f64> {
        let cells = self.m * self.m;
        assert_eq!(
            density.len(),
            CARRYING,
            "one density field per carrying layer"
        );
        let (mut acc_re, mut acc_im) = (vec![0.0; cells], vec![0.0; cells]);
        for (layer, field) in density.iter().enumerate() {
            assert_eq!(field.len(), cells, "density layer {layer} is the grid");
            if field.iter().all(|&v| v == 0.0) {
                continue;
            }
            let mut re = field.clone();
            let mut im = vec![0.0; cells];
            self.fft.transform2(&mut re, &mut im, false);
            for c in 0..cells {
                let h = self.kernels[self.class[c] as usize * CARRYING + layer][0];
                acc_re[c] += h * re[c];
                acc_im[c] += h * im[c];
            }
        }
        self.fft.transform2(&mut acc_re, &mut acc_im, true);
        acc_re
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
}
