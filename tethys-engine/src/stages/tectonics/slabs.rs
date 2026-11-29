//! The slab ledger: lithosphere that subducted during the world history, kept
//! as mass that sinks into the mantle, and its rasterisation to the density
//! layers the mantle solve reads.
//!
//! Every step each trench front cell deposits the negative buoyancy of the
//! plate it swallows: the plate's half-space-cooling density excess times the
//! length subducted times the along-trench cell length. Deposits are summed
//! per (1 Myr bin, solve cell) in a sorted `Vec` (no maps), so the ledger's
//! size follows the trenches, not the step count. At query time each bin has
//! sunk by its age at the slab's sinking law, offset landward along its dip.
//! The ledger starts empty at t = 0: there is no synthetic pre-history (D-12).

use super::mantle::LAYERS;

/// Density excess of cold lithosphere over the mantle it sinks into, per
/// kelvin of mean cooling, as a mass per volume: rho_m x alpha x dT =
/// 3300 x 3e-5 x 1300 = 129 kg/m3 (standard constants, RESEARCH A2).
const SLAB_RHO_ALPHA_DT: f64 = 129.0;
/// Thermal diffusivity of the lithosphere, m2/s (RESEARCH A2).
const KAPPA_M2_S: f64 = 1e-6;
/// Plate age beyond which the thermal boundary layer stops thickening, Myr
/// (the usual half-space cooling cut-off).
const SLAB_AGE_CAP_MYR: f64 = 100.0;
/// Depth of the lid layer's base, m. Mass above it is already counted in the
/// seafloor depth, and is not placed (RESEARCH pitfall 5).
const LID_BASE_M: f64 = 100e3;
/// Depth of the upper mantle's base, m, where slabs slow down.
pub(super) const UPPER_MANTLE_BASE_M: f64 = 660e3;
/// Width of a ledger time bin, Myr.
const LEDGER_BIN_MYR: f64 = 1.0;
/// Seconds in a Myr (Julian years).
const SECONDS_PER_MYR: f64 = 3.15576e13;
/// Metres per Myr of 1 mm/yr.
const M_PER_MYR_PER_MM_YR: f64 = 1e3;

/// One trench cell's subduction during a step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct SlabSource {
    /// Centre of the front cell, in coarse cells.
    pub(super) at: (f64, f64),
    /// Unit vector from the trench into the overriding plate.
    pub(super) landward: (f64, f64),
    /// Closing rate, mm/yr.
    pub(super) closing_mm_yr: f64,
    /// Age of the downgoing crust at the trench, Myr.
    pub(super) age_myr: f64,
    /// Dip of the slab, degrees from horizontal.
    pub(super) dip_deg: f64,
}

/// Everything deposited into one (time bin, solve cell): mass and
/// mass-weighted sums of the properties that place it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bin {
    key: (u32, u32),
    mass: f64,
    x: f64,
    z: f64,
    landward: (f64, f64),
    closing_mm_yr: f64,
    dip_deg: f64,
}

/// Depth in metres a slab has sunk to `age_myr` after it left the surface,
/// closing at `closing_m_myr` along a dip of `dip_rad`: the closing rate's
/// vertical part until the 660 km boundary, then `slowdown` times slower
/// (RESEARCH "Sinking law").
fn sink_depth_m(age_myr: f64, closing_m_myr: f64, dip_rad: f64, slowdown: f64) -> f64 {
    let v = closing_m_myr * libm::sin(dip_rad);
    if v <= 0.0 {
        return 0.0;
    }
    let reach_myr = UPPER_MANTLE_BASE_M / v;
    if age_myr <= reach_myr {
        v * age_myr
    } else {
        UPPER_MANTLE_BASE_M + v / slowdown * (age_myr - reach_myr)
    }
}

/// Mass of a slab per metre of trench per metre of plate subducted, kg/m2:
/// the half-space cooling density excess integrated over the plate.
pub(super) fn mass_per_area_kg_m2(age_myr: f64) -> f64 {
    let age_s = age_myr.clamp(0.0, SLAB_AGE_CAP_MYR) * SECONDS_PER_MYR;
    SLAB_RHO_ALPHA_DT * 2.0 * (KAPPA_M2_S * age_s / std::f64::consts::PI).sqrt()
}

/// The ledger of one world history on an `n`-cell domain, rasterised onto an
/// `m`-cell solve grid.
pub(super) struct SlabLedger {
    n: usize,
    m: usize,
    cell_m: f64,
    /// Coarse cells per solve cell.
    factor: f64,
    /// Sorted by key.
    bins: Vec<Bin>,
}

impl SlabLedger {
    /// An empty ledger for a domain of `n` coarse cells of `cell_m` metres,
    /// solved on `m` cells a side (`m` divides `n`).
    pub(super) fn new(n: usize, m: usize, cell_m: f64) -> SlabLedger {
        assert!(
            m > 0 && n.is_multiple_of(m),
            "the solve grid {m} divides the domain {n}"
        );
        SlabLedger {
            n,
            m,
            cell_m,
            factor: (n / m) as f64,
            bins: Vec::new(),
        }
    }

    /// Cells a side of the solve grid.
    pub(super) fn solve_cells(&self) -> usize {
        self.m
    }

    /// Deposits the step from `t_myr` of length `dt_myr`: each source adds the
    /// plate it swallowed (closing rate times `dt_myr` long, along one cell),
    /// times `scale`.
    pub(super) fn deposit(&mut self, t_myr: f64, dt_myr: f64, sources: &[SlabSource], scale: f64) {
        let time_bin = libm::floor((t_myr + 0.5 * dt_myr) / LEDGER_BIN_MYR) as u32;
        for s in sources {
            let mass = s.closing_mm_yr.max(0.0)
                * M_PER_MYR_PER_MM_YR
                * dt_myr
                * mass_per_area_kg_m2(s.age_myr)
                * self.cell_m
                * scale;
            if mass <= 0.0 {
                continue;
            }
            let wrap = |v: f64| (libm::floor(v / self.factor) as i64).rem_euclid(self.m as i64);
            let cell = (wrap(s.at.1) as usize * self.m + wrap(s.at.0) as usize) as u32;
            let key = (time_bin, cell);
            let at = match self.bins.binary_search_by_key(&key, |b| b.key) {
                Ok(at) => at,
                Err(at) => {
                    self.bins.insert(
                        at,
                        Bin {
                            key,
                            mass: 0.0,
                            x: 0.0,
                            z: 0.0,
                            landward: (0.0, 0.0),
                            closing_mm_yr: 0.0,
                            dip_deg: 0.0,
                        },
                    );
                    at
                }
            };
            let bin = &mut self.bins[at];
            bin.mass += mass;
            bin.x += mass * s.at.0;
            bin.z += mass * s.at.1;
            bin.landward.0 += mass * s.landward.0;
            bin.landward.1 += mass * s.landward.1;
            bin.closing_mm_yr += mass * s.closing_mm_yr;
            bin.dip_deg += mass * s.dip_deg;
        }
    }

    /// Total mass deposited so far, kg.
    #[cfg(test)]
    fn deposited_kg(&self) -> f64 {
        self.bins.iter().map(|b| b.mass).sum()
    }

    /// The mass in kg of every carrying layer's solve cell at `t_myr`, before
    /// the means are removed. Each bin sits at the depth its age has sunk it
    /// to (its two time edges bound the depth interval the mass is spread
    /// over), `min(depth, 660 km) / tan(dip)` landward of its trench, and is
    /// split bilinearly over the four nearest solve cells. Mass above the lid
    /// base is not placed.
    fn raster(&self, t_myr: f64, slowdown: f64) -> Vec<Vec<f64>> {
        let cells = self.m * self.m;
        let mut out = vec![vec![0.0; cells]; LAYERS.len() - 1];
        let domain_m = self.n as f64 * self.cell_m;
        let solve_m = self.cell_m * self.factor;
        let bottom_m = LAYERS[LAYERS.len() - 1].bottom_m;
        for bin in &self.bins {
            let mean = |v: f64| v / bin.mass;
            let norm = (bin.landward.0 * bin.landward.0 + bin.landward.1 * bin.landward.1).sqrt();
            let landward = if norm > 0.0 {
                (bin.landward.0 / norm, bin.landward.1 / norm)
            } else {
                (0.0, 0.0)
            };
            let closing = mean(bin.closing_mm_yr) * M_PER_MYR_PER_MM_YR;
            let dip = mean(bin.dip_deg).to_radians();
            let edge = f64::from(bin.key.0) * LEDGER_BIN_MYR;
            let old = (t_myr - edge).max(0.0);
            let young = (t_myr - edge - LEDGER_BIN_MYR).max(0.0);
            let z_lo = sink_depth_m(young, closing, dip, slowdown).min(bottom_m);
            let z_hi = sink_depth_m(old, closing, dip, slowdown).min(bottom_m);
            let offset = (0.5 * (z_lo + z_hi)).min(UPPER_MANTLE_BASE_M) / libm::tan(dip);
            let x = mean(bin.x) * self.cell_m + landward.0 * offset;
            let z = mean(bin.z) * self.cell_m + landward.1 * offset;
            let (u, v) = (
                x.rem_euclid(domain_m) / solve_m - 0.5,
                z.rem_euclid(domain_m) / solve_m - 0.5,
            );
            let (iu, iv) = (libm::floor(u), libm::floor(v));
            let (fu, fv) = (u - iu, v - iv);
            let m = self.m as i64;
            let at = |i: f64, j: f64| {
                (j as i64).rem_euclid(m) as usize * self.m + (i as i64).rem_euclid(m) as usize
            };
            let corners = [
                (at(iu, iv), (1.0 - fu) * (1.0 - fv)),
                (at(iu + 1.0, iv), fu * (1.0 - fv)),
                (at(iu, iv + 1.0), (1.0 - fu) * fv),
                (at(iu + 1.0, iv + 1.0), fu * fv),
            ];
            for (layer, field) in out.iter_mut().enumerate() {
                let l = &LAYERS[layer + 1];
                let share = layer_share(
                    l.top_m.max(LID_BASE_M),
                    l.bottom_m,
                    (z_lo, z_hi),
                    layer + 2 == LAYERS.len(),
                );
                if share > 0.0 {
                    for (cell, w) in corners {
                        field[cell] += bin.mass * share * w;
                    }
                }
            }
        }
        out
    }

    /// One layer-mean density anomaly field in kg/m3 per carrying layer
    /// (layers 1.. of `LAYERS`, shallowest first) on the `m` x `m` solve grid
    /// at `t_myr`, each with its mean removed.
    pub(super) fn density_layers(&self, t_myr: f64, slowdown: f64) -> Vec<Vec<f64>> {
        let area = (self.cell_m * self.factor) * (self.cell_m * self.factor);
        let mut layers = self.raster(t_myr, slowdown);
        for (field, l) in layers.iter_mut().zip(&LAYERS[1..]) {
            let volume = area * (l.bottom_m - l.top_m);
            for v in field.iter_mut() {
                *v /= volume;
            }
            let mean = field.iter().sum::<f64>() / field.len() as f64;
            for v in field.iter_mut() {
                *v -= mean;
            }
        }
        layers
    }
}

/// The share of a mass spread over depths `span` that lies in `[top, bottom)`;
/// a span of no thickness is a point mass, and everything at or below the
/// bottom of the deepest layer (`deepest`) lies in it.
fn layer_share(top: f64, bottom: f64, span: (f64, f64), deepest: bool) -> f64 {
    let (lo, hi) = span;
    if hi - lo <= 1e-6 {
        let inside = lo >= top && (lo < bottom || deepest);
        return if inside { 1.0 } else { 0.0 };
    }
    ((hi.min(bottom) - lo.max(top)).max(0.0)) / (hi - lo)
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = 200;
    const CELL_M: f64 = 4800.0;

    fn source(at: (f64, f64), dip_deg: f64) -> SlabSource {
        SlabSource {
            at,
            landward: (1.0, 0.0),
            closing_mm_yr: 50.0,
            age_myr: 60.0,
            dip_deg,
        }
    }

    fn total(layers: &[Vec<f64>]) -> f64 {
        layers.iter().flatten().sum()
    }

    #[test]
    fn rasterisation_conserves_mass() {
        for dip in [45.0, 90.0] {
            let mut ledger = SlabLedger::new(N, 50, CELL_M);
            for step in 0..10 {
                let t = f64::from(step) * 0.2;
                let sources = [
                    source((20.5, 30.5), dip),
                    source((21.5, 30.5), dip),
                    source((190.5, 100.5), dip),
                    source((100.5, 199.5), dip),
                ];
                ledger.deposit(t, 0.2, &sources, 0.15);
            }
            let placed = total(&ledger.raster(120.0, 4.0));
            let deposited = ledger.deposited_kg();
            assert!(deposited > 0.0);
            assert!(
                (placed - deposited).abs() < 1e-9 * deposited,
                "dip {dip}: {placed:e} vs {deposited:e}"
            );
        }
        // Still inside the lid: nothing is placed, and a mean-free density is zero.
        let mut young = SlabLedger::new(N, 50, CELL_M);
        young.deposit(0.0, 0.2, &[source((20.5, 30.5), 45.0)], 1.0);
        assert_eq!(total(&young.raster(0.3, 4.0)), 0.0);
        assert!(
            young
                .density_layers(0.3, 4.0)
                .iter()
                .flatten()
                .all(|&v| v == 0.0)
        );
    }

    #[test]
    fn a_deposit_sinks_along_its_dip_then_slows_below_660_km() {
        let (closing, dip) = (50e3, 45.0_f64.to_radians());
        let v = closing * libm::sin(dip);
        let reach = UPPER_MANTLE_BASE_M / v;
        assert!((sink_depth_m(reach, closing, dip, 4.0) - UPPER_MANTLE_BASE_M).abs() < 1e-6);
        assert!(
            (sink_depth_m(0.5 * reach, closing, dip, 4.0) - 0.5 * UPPER_MANTLE_BASE_M).abs() < 1e-6
        );
        let below = sink_depth_m(reach + 10.0, closing, dip, 4.0) - UPPER_MANTLE_BASE_M;
        assert!((below - 10.0 * v / 4.0).abs() < 1e-6, "{below}");

        let mut ledger = SlabLedger::new(N, 50, CELL_M);
        ledger.deposit(0.0, 0.1, &[source((20.5, 30.5), 45.0)], 1.0);
        let layers = ledger.raster(10.5, 4.0);
        // 9.5 to 10.5 Myr at 35.4 km/Myr: 336 to 371 km, inside the 250-410 km layer.
        let deposited = ledger.deposited_kg();
        assert!((layers[1].iter().sum::<f64>() - deposited).abs() < 1e-9 * deposited);
        let solve_m = CELL_M * 4.0;
        let mean_x: f64 = layers[1]
            .iter()
            .enumerate()
            .map(|(c, &mass)| mass * ((c % 50) as f64 + 0.5) * solve_m)
            .sum::<f64>()
            / deposited;
        let depth =
            0.5 * (sink_depth_m(9.5, closing, dip, 4.0) + sink_depth_m(10.5, closing, dip, 4.0));
        let want = 20.5 * CELL_M + depth / libm::tan(dip);
        assert!((mean_x - want).abs() < 1.0, "{mean_x} vs {want}");
        // Past 660 km it is in the lower mantle layers and no further inland.
        let deep = ledger.raster(60.5, 4.0);
        assert!(deep[3..].iter().flatten().sum::<f64>() > 0.99 * deposited);
    }

    #[test]
    fn a_ledger_wraps_across_the_seam() {
        let mut ledger = SlabLedger::new(N, 50, CELL_M);
        let mut src = source((199.5, 30.5), 45.0);
        src.landward = (1.0, 0.0);
        ledger.deposit(0.0, 0.1, &[src], 1.0);
        let layers = ledger.raster(10.5, 4.0);
        let deposited = ledger.deposited_kg();
        assert!((total(&layers) - deposited).abs() < 1e-9 * deposited);
        let wrapped: f64 = layers[1]
            .iter()
            .enumerate()
            .filter(|(c, _)| c % 50 < 25)
            .map(|(_, v)| v)
            .sum();
        assert!(
            wrapped > 0.99 * deposited,
            "the slab dipped across the seam"
        );
    }
}
