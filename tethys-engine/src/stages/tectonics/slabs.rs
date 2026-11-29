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
//!
//! The same module picks where plumes are born (strict upwelling maxima of a
//! slab-only solve, away from slabs and from each other) and rasterises the
//! buoyancy of a live plume, a head under the lid and a conduit through the
//! mantle, to the density layers the present solve adds to the slabs'.

use super::features::PLUMES;
use super::mantle::LAYERS;
use crate::torus::wrap_offset;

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
/// Seconds in a year.
const SECONDS_PER_YEAR: f64 = SECONDS_PER_MYR / 1e6;

/// A plume site must upwell faster than this share of the strongest upwelling
/// of the field (RESEARCH A5, ASSUMED).
const PLUME_W_MIN_FRAC: f64 = 0.5;
/// A plume site lies at least this far from any heavy slab column, m, at every
/// world width (RESEARCH A5, ASSUMED; user decision 2026-11-29).
pub(super) const PLUME_SLAB_CLEARANCE_M: f64 = 600e3;
/// Side of the default-width world, m (196,608 blocks of 37.5 m): the world the
/// plume count band of RESEARCH (3 to 8) was set for.
pub const DEFAULT_WORLD_SIDE_M: f64 = 7_372_800.0;
/// The plume pick sees the upwelling without modes longer than this, m: W at
/// 2,000 km depth has no real signal below about 1,000 km wavelength, and the
/// longest modes of a small world only say where its slabs are (user decision
/// 2026-11-29; 1,250 km, down from a first 1,600 km that left seed 2 with no
/// maximum outside the slab clearance).
pub(super) const PLUME_LONGEST_WAVELENGTH_M: f64 = 1250e3;
/// A solve cell holds a heavy slab column when its placed mass exceeds this
/// share of the largest column's (RESEARCH A5, ASSUMED).
const SLAB_COLUMN_FRAC: f64 = 0.1;
/// Standard deviation of a plume head along the plate's motion, m. The head
/// is a Gaussian of this width, centred one such width downstream (RESEARCH
/// A5, ASSUMED).
const PLUME_HEAD_ALONG_M: f64 = 300e3;
/// Standard deviation of a plume head across the plate's motion, m (RESEARCH
/// A5, ASSUMED).
const PLUME_HEAD_ACROSS_M: f64 = 150e3;
/// Rise speed of plume material in the conduit, 0.2 m/yr in m/s: the buoyancy
/// flux per unit rise speed is the deficit per metre of conduit (RESEARCH A5,
/// ASSUMED).
const PLUME_RISE_M_S: f64 = 0.2 / SECONDS_PER_YEAR;
/// Standard deviation of the conduit across its axis, m (RESEARCH A5,
/// ASSUMED).
const PLUME_CONDUIT_M: f64 = 60e3;
/// A plate slower than this, 20 mm/yr in m/s, is taken to move at this speed
/// in the head's mass, so a plate at rest cannot divide it by zero, and its
/// head is round: below it direction means nothing (user decision 2026-11-29).
pub(super) const PLUME_HEAD_FLOOR_M_S: f64 = 20e-3 / SECONDS_PER_YEAR;
/// Plate speed at and above which the head has its base size, 50 mm/yr in m/s.
/// A slower plate gives the head more mass (flux over speed), and the extra
/// goes into its area at a constant peak: both widths grow with the square
/// root of the mass ratio, so width rises before height (user decision
/// 2026-11-29).
const PLUME_HEAD_REFERENCE_M_S: f64 = 50e-3 / SECONDS_PER_YEAR;
/// A round head is this much wider than a stretched one of the same area:
/// with no downstream stretch the swell spreads in every direction instead
/// (tuned so the swell over a stalled plate is at least 1.5 times as wide as
/// over a fast one; user decision 2026-11-29).
const PLUME_ROUND_HEAD_WIDEN: f64 = 1.15;
/// A Gaussian is placed out to this many standard deviations.
const GAUSSIAN_REACH: f64 = 4.0;

/// The periodic solve grid a ledger or a plume is rasterised on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct SolveGrid {
    /// Cells a side.
    pub(super) m: usize,
    /// Metres per solve cell.
    pub(super) cell_m: f64,
    /// Coarse cells per solve cell.
    pub(super) factor: f64,
}

impl SolveGrid {
    /// Metres per coarse cell.
    fn coarse_m(&self) -> f64 {
        self.cell_m / self.factor
    }

    /// Side of the periodic domain in coarse cells.
    fn world_cells(&self) -> f64 {
        self.m as f64 * self.factor
    }
}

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
    /// Whether the downgoing plate was stalled by the wall rule this step.
    pub(super) stalled: bool,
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
    /// Part of `mass` deposited while the downgoing plate was stalled.
    stalled_mass: f64,
}

/// The slab mass the ledger holds, and how much of it was deposited while its
/// downgoing plate was stalled, kg: over the placed depths (below the lid) and
/// over those above 660 km.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlabStall {
    /// (stalled, total) placed between 100 and 660 km.
    pub above_660_kg: (f64, f64),
    /// (stalled, total) placed anywhere below the lid.
    pub all_kg: (f64, f64),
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

    /// The solve grid the ledger rasterises onto.
    pub(super) fn grid(&self) -> SolveGrid {
        SolveGrid {
            m: self.m,
            cell_m: self.cell_m * self.factor,
            factor: self.factor,
        }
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
                            stalled_mass: 0.0,
                        },
                    );
                    at
                }
            };
            let bin = &mut self.bins[at];
            bin.mass += mass;
            if s.stalled {
                bin.stalled_mass += mass;
            }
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

    /// How much of the mass placed at `t_myr` was deposited while its
    /// downgoing plate was stalled (each bin's stalled share is spread like its
    /// mass over the layers it has sunk through).
    pub(super) fn stalled_masses(&self, t_myr: f64, slowdown: f64) -> SlabStall {
        let bottom_m = LAYERS[LAYERS.len() - 1].bottom_m;
        let (mut above, mut all) = ((0.0, 0.0), (0.0, 0.0));
        for bin in &self.bins {
            let closing = bin.closing_mm_yr / bin.mass * M_PER_MYR_PER_MM_YR;
            let dip = (bin.dip_deg / bin.mass).to_radians();
            let edge = f64::from(bin.key.0) * LEDGER_BIN_MYR;
            let old = (t_myr - edge).max(0.0);
            let young = (t_myr - edge - LEDGER_BIN_MYR).max(0.0);
            let z_lo = sink_depth_m(young, closing, dip, slowdown).min(bottom_m);
            let z_hi = sink_depth_m(old, closing, dip, slowdown).min(bottom_m);
            let share = |from: usize, to: usize| -> f64 {
                (from..to)
                    .map(|layer| {
                        let l = &LAYERS[layer + 1];
                        layer_share(
                            l.top_m.max(LID_BASE_M),
                            l.bottom_m,
                            (z_lo, z_hi),
                            layer + 2 == LAYERS.len(),
                        )
                    })
                    .sum()
            };
            let (up, everywhere) = (share(0, 3), share(0, LAYERS.len() - 1));
            above.0 += bin.stalled_mass * up;
            above.1 += bin.mass * up;
            all.0 += bin.stalled_mass * everywhere;
            all.1 += bin.mass * everywhere;
        }
        SlabStall {
            above_660_kg: above,
            all_kg: all,
        }
    }

    /// The placed mass in kg summed over every carrying layer, per solve cell,
    /// at `t_myr` (before any mean is removed).
    pub(super) fn column_mass(&self, t_myr: f64, slowdown: f64) -> Vec<f64> {
        let layers = self.raster(t_myr, slowdown);
        (0..self.m * self.m)
            .map(|c| layers.iter().map(|l| l[c]).sum())
            .collect()
    }

    /// One layer-mean density anomaly field in kg/m3 per carrying layer
    /// (layers 1.. of `LAYERS`, shallowest first) on the `m` x `m` solve grid
    /// at `t_myr`, each with its mean removed.
    pub(super) fn density_layers(&self, t_myr: f64, slowdown: f64) -> Vec<Vec<f64>> {
        mass_to_density(self.raster(t_myr, slowdown), self.grid().cell_m)
    }
}

/// Layer masses in kg per solve cell as layer-mean density anomalies in
/// kg/m3, each layer with its mean removed.
fn mass_to_density(mut layers: Vec<Vec<f64>>, solve_cell_m: f64) -> Vec<Vec<f64>> {
    let area = solve_cell_m * solve_cell_m;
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

/// Distances of one plume check, m, already scaled to the world's size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PlumeRules {
    /// Least distance between two plumes.
    pub(super) separation_m: f64,
    /// Least distance from a heavy slab column.
    pub(super) clearance_m: f64,
    /// Fewest and most plumes in the world (`plume_count_band`).
    pub(super) count: (usize, usize),
}

/// Plume sites for one check. Candidates are the strict maxima of `band` (the
/// upwelling with its longest modes removed and smoothed, on the solve grid,
/// row-major; ties go to the lower index) that rise faster than
/// `PLUME_W_MIN_FRAC` of the strongest, where the unfiltered `upwelling` is
/// positive (a plume stays inside the broad rising region), at least
/// `rules.clearance_m` from every cell whose slab `column` mass exceeds
/// `SLAB_COLUMN_FRAC` of the largest, and at least `rules.separation_m` from
/// each other and from the `existing` plumes (coarse cells, wrapped). The
/// strongest come first, up to `rules.count.1` plumes in all; when fewer than
/// `rules.count.0` would exist, the next best maxima are taken whatever their
/// strength (positivity, clearance and separation still hold), up to
/// `rules.count.0`. Returns (site in coarse cells, unfiltered upward speed).
pub(super) fn pick_plume_sites(
    (band, upwelling): (&[f64], &[f64]),
    column: &[f64],
    grid: SolveGrid,
    existing: &[(f64, f64)],
    rules: PlumeRules,
) -> Vec<((f64, f64), f64)> {
    let m = grid.m;
    assert_eq!(band.len(), m * m, "the band is the solve grid");
    assert_eq!(upwelling.len(), m * m, "the upwelling is the solve grid");
    assert_eq!(column.len(), m * m, "the slab column is the solve grid");
    let w_max = band.iter().copied().fold(0.0, f64::max);
    if w_max <= 0.0 {
        return Vec::new();
    }
    let c_max = column.iter().copied().fold(0.0, f64::max);
    let heavy = |c: usize| c_max > 0.0 && column[c] > SLAB_COLUMN_FRAC * c_max;
    let wrap = |v: i64| v.rem_euclid(m as i64) as usize;
    let cell = |i: i64, j: i64| wrap(j) * m + wrap(i);

    let mut maxima: Vec<(f64, usize)> = Vec::new();
    for c in 0..m * m {
        let w = band[c];
        if w <= 0.0 || upwelling[c] <= 0.0 {
            continue;
        }
        let (i, j) = ((c % m) as i64, (c / m) as i64);
        let strict = (-1..=1)
            .all(|dj| (-1..=1).all(|di| (di == 0 && dj == 0) || w > band[cell(i + di, j + dj)]));
        if strict {
            maxima.push((w, c));
        }
    }
    maxima.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));

    let clearance = rules.clearance_m;
    let reach = ((clearance / grid.cell_m).ceil() as i64).min(m as i64 / 2);
    let clear = |c: usize| {
        let (i, j) = ((c % m) as i64, (c / m) as i64);
        !(-reach..=reach).any(|dj| {
            (-reach..=reach).any(|di| {
                let d2 = (di * di + dj * dj) as f64 * grid.cell_m * grid.cell_m;
                d2 <= clearance * clearance && heavy(cell(i + di, j + dj))
            })
        })
    };
    let site = |c: usize| {
        (
            ((c % m) as f64 + 0.5) * grid.factor,
            ((c / m) as f64 + 0.5) * grid.factor,
        )
    };
    let (world, coarse_m) = (grid.world_cells(), grid.coarse_m());
    let apart = |at: (f64, f64), placed: &[(f64, f64)]| {
        placed.iter().all(|p| {
            let (dx, dz) = (
                wrap_offset(at.0, p.0, world) * coarse_m,
                wrap_offset(at.1, p.1, world) * coarse_m,
            );
            dx * dx + dz * dz >= rules.separation_m * rules.separation_m
        })
    };

    let mut placed: Vec<(f64, f64)> = existing.to_vec();
    let mut out: Vec<((f64, f64), f64)> = Vec::new();
    let strong = |w: f64| w > PLUME_W_MIN_FRAC * w_max;
    let mut take = |c: usize, placed: &mut Vec<(f64, f64)>| {
        let at = site(c);
        if apart(at, placed) && clear(c) {
            placed.push(at);
            out.push((at, upwelling[c]));
        }
    };
    for &(_, c) in maxima.iter().filter(|&&(w, _)| strong(w)) {
        if placed.len() >= rules.count.1 {
            break;
        }
        take(c, &mut placed);
    }
    for &(_, c) in maxima.iter().filter(|&&(w, _)| !strong(w)) {
        if placed.len() >= rules.count.0 {
            break;
        }
        take(c, &mut placed);
    }
    out
}

/// The plume count band of a world of side `side_m`: the default world's 3 to 8
/// scaled by area (side over the default side, squared) and rounded to the
/// nearest whole plume, never below 1, with the upper end never below the lower
/// (a 98,304-block world, a quarter of the area, gets 1 to 2).
pub fn plume_count_band(side_m: f64) -> (usize, usize) {
    let ratio = side_m / DEFAULT_WORLD_SIDE_M;
    let area = ratio * ratio;
    let scaled = |n: u64| libm::round(n as f64 * area) as usize;
    let lo = scaled(PLUMES.0).max(1);
    (lo, scaled(PLUMES.1).max(lo))
}

/// A live plume as the present solve sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PlumeHead {
    /// Position in coarse cells.
    pub(super) at: (f64, f64),
    /// Buoyancy flux, kg/s.
    pub(super) flux_kg_s: f64,
    /// Velocity of the plate over the plume, m/s along the grid axes.
    pub(super) motion_m_s: (f64, f64),
}

/// Adds `mass` to `field` as a Gaussian of standard deviations
/// (`along`, `across`) m about `centre_m`, with its long axis along the unit
/// vector `dir`, out to `GAUSSIAN_REACH` deviations. The weights are
/// normalised over the cells reached, so exactly `mass` is added.
fn splat(
    field: &mut [f64],
    grid: SolveGrid,
    (centre_m, dir): ((f64, f64), (f64, f64)),
    (along, across): (f64, f64),
    mass: f64,
) {
    let m = grid.m;
    let side_m = m as f64 * grid.cell_m;
    let reach = ((GAUSSIAN_REACH * along.max(across) / grid.cell_m).ceil() as i64).max(1);
    let (ci, cj) = (
        libm::floor(centre_m.0 / grid.cell_m) as i64,
        libm::floor(centre_m.1 / grid.cell_m) as i64,
    );
    let weight = |c: usize| {
        let (x, z) = (
            ((c % m) as f64 + 0.5) * grid.cell_m,
            ((c / m) as f64 + 0.5) * grid.cell_m,
        );
        let (dx, dz) = (
            wrap_offset(centre_m.0, x, side_m),
            wrap_offset(centre_m.1, z, side_m),
        );
        let (a, b) = (dx * dir.0 + dz * dir.1, -dx * dir.1 + dz * dir.0);
        libm::exp(-0.5 * (a * a / (along * along) + b * b / (across * across)))
    };
    let cells: Vec<usize> = if 2 * reach + 1 >= m as i64 {
        (0..m * m).collect()
    } else {
        let at = |i: i64| i.rem_euclid(m as i64) as usize;
        (-reach..=reach)
            .flat_map(|dj| (-reach..=reach).map(move |di| (di, dj)))
            .map(|(di, dj)| at(cj + dj) * m + at(ci + di))
            .collect()
    };
    let weights: Vec<f64> = cells.iter().map(|&c| weight(c)).collect();
    let total: f64 = weights.iter().sum();
    if total <= 0.0 {
        return;
    }
    for (&c, w) in cells.iter().zip(&weights) {
        field[c] += mass * w / total;
    }
}

/// The mass deficit in kg of every plume in `heads`, per carrying layer and
/// solve cell (negative: plume material is light).
///
/// The head sits in the first carrying layer (100-250 km): an anisotropic
/// Gaussian centred one along-width downstream of the plume, with total
/// deficit `flux x 4 sigma_along / plate speed` (the deficit per metre of
/// track is the flux over the speed), the speed floored at
/// `PLUME_HEAD_FLOOR_M_S`. Over a plate slower than the floor the head is a
/// round Gaussian on the plume, and for every plate slower than 50 mm/yr both
/// widths are scaled up so the extra mass spreads out rather than piling up. The conduit runs through the layers
/// below, each holding `flux / rise speed` per metre of its thickness in a
/// Gaussian of `PLUME_CONDUIT_M` about the plume (RESEARCH "Plume emergence"
/// step 5).
fn plume_mass_layers(heads: &[PlumeHead], grid: SolveGrid) -> Vec<Vec<f64>> {
    let mut out = vec![vec![0.0; grid.m * grid.m]; LAYERS.len() - 1];
    let coarse_m = grid.coarse_m();
    for head in heads {
        let (vx, vz) = head.motion_m_s;
        let speed = (vx * vx + vz * vz).sqrt();
        let dir = if speed > 0.0 {
            (vx / speed, vz / speed)
        } else {
            (1.0, 0.0)
        };
        let plate_speed = speed.max(PLUME_HEAD_FLOOR_M_S);
        let at = (head.at.0 * coarse_m, head.at.1 * coarse_m);
        let head_mass = head.flux_kg_s * 4.0 * PLUME_HEAD_ALONG_M / plate_speed;
        // Slower than the reference plate the head holds more mass, and the
        // extra goes into width (area at a constant peak) before height.
        let widen = (PLUME_HEAD_REFERENCE_M_S / plate_speed).max(1.0).sqrt();
        if speed >= PLUME_HEAD_FLOOR_M_S {
            let (along, across) = (PLUME_HEAD_ALONG_M * widen, PLUME_HEAD_ACROSS_M * widen);
            let centre = (at.0 + along * dir.0, at.1 + along * dir.1);
            splat(
                &mut out[0],
                grid,
                (centre, dir),
                (along, across),
                -head_mass,
            );
        } else {
            // Direction means nothing at this speed: a round head on the plume.
            let radius =
                (PLUME_HEAD_ALONG_M * PLUME_HEAD_ACROSS_M).sqrt() * widen * PLUME_ROUND_HEAD_WIDEN;
            splat(&mut out[0], grid, (at, dir), (radius, radius), -head_mass);
        }
        let per_metre = head.flux_kg_s / PLUME_RISE_M_S;
        for (field, l) in out.iter_mut().zip(&LAYERS[1..]).skip(1) {
            splat(
                field,
                grid,
                (at, (1.0, 0.0)),
                (PLUME_CONDUIT_M, PLUME_CONDUIT_M),
                -per_metre * (l.bottom_m - l.top_m),
            );
        }
    }
    out
}

/// The layer-mean density anomalies in kg/m3 (each layer with its mean
/// removed) of the plumes in `heads` on `grid`, one field per carrying layer.
pub(super) fn plume_density_layers(heads: &[PlumeHead], grid: SolveGrid) -> Vec<Vec<f64>> {
    mass_to_density(plume_mass_layers(heads, grid), grid.cell_m)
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
            stalled: false,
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

    /// Mass laid down while the downgoing plate was stalled is tracked through
    /// the sinking: with one stalled and one free deposit of equal mass, half the
    /// placed mass is stalled, whatever depth it has reached.
    #[test]
    fn stalled_deposits_are_tracked_through_the_layers() {
        let mut ledger = SlabLedger::new(N, 50, CELL_M);
        let mut stalled = source((20.5, 30.5), 45.0);
        stalled.stalled = true;
        let free = source((90.5, 80.5), 45.0);
        ledger.deposit(0.0, 0.1, &[stalled, free], 1.0);
        // 10.5 Myr in, both are in the 250-410 km layer; 2 Myr in, still in the lid.
        let st = ledger.stalled_masses(10.5, 4.0);
        let deposited = ledger.deposited_kg();
        assert!((st.all_kg.1 - deposited).abs() < 1e-9 * deposited);
        assert!((st.all_kg.0 - 0.5 * deposited).abs() < 1e-9 * deposited);
        assert!((st.above_660_kg.0 - st.all_kg.0).abs() < 1e-9 * deposited);
        let early = ledger.stalled_masses(2.0, 4.0);
        assert_eq!(early.all_kg, (0.0, 0.0), "nothing is below the lid yet");
        // Far below 660 km the mass is no longer above it.
        let late = ledger.stalled_masses(60.5, 4.0);
        assert!(late.above_660_kg.1 < 0.01 * late.all_kg.1);
        assert!((late.all_kg.0 - 0.5 * late.all_kg.1).abs() < 1e-9 * deposited);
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

    fn grid(m: usize) -> SolveGrid {
        SolveGrid {
            m,
            cell_m: 20e3,
            factor: 4.0,
        }
    }

    /// Spikes of the given heights at (i, j) cells on an otherwise still field.
    fn spikes(m: usize, at: &[((usize, usize), f64)]) -> Vec<f64> {
        let mut w = vec![0.0; m * m];
        for &((i, j), h) in at {
            w[j * m + i] = h;
        }
        w
    }

    /// The sites of a field that is its own band, at the 600 km clearance.
    fn pick(
        w: &[f64],
        column: &[f64],
        g: SolveGrid,
        existing: &[(f64, f64)],
        separation_m: f64,
    ) -> Vec<((f64, f64), f64)> {
        let rules = PlumeRules {
            separation_m,
            clearance_m: PLUME_SLAB_CLEARANCE_M,
            count: (PLUMES.0 as usize, PLUMES.1 as usize),
        };
        pick_plume_sites((w, w), column, g, existing, rules)
    }

    fn apart_m(a: (f64, f64), b: (f64, f64), g: SolveGrid) -> f64 {
        let world = g.world_cells();
        let (dx, dz) = (wrap_offset(a.0, b.0, world), wrap_offset(a.1, b.1, world));
        (dx * dx + dz * dz).sqrt() * g.coarse_m()
    }

    #[test]
    fn plume_sites_are_separated_capped_and_deterministic() {
        let m = 80;
        let g = grid(m);
        // A lattice of identical peaks every 8 cells (160 km), in exact integers.
        let w: Vec<f64> = (0..m * m)
            .map(|c| {
                let tent = |v: usize| (5 - (v % 8).min(8 - v % 8)) as f64;
                tent(c % m) * tent(c / m)
            })
            .collect();
        let column = vec![0.0; m * m];
        let existing = [(150.0, 150.0), (200.5, 40.5)];
        let sep = 300e3;
        let sites = pick(&w, &column, g, &existing, sep);
        assert_eq!(sites, pick(&w, &column, g, &existing, sep));
        // Capped: two existing plumes and six more make eight.
        assert_eq!(sites.len(), PLUMES.1 as usize - existing.len());
        let mut all: Vec<(f64, f64)> = existing.to_vec();
        all.extend(sites.iter().map(|s| s.0));
        for (a, pa) in all.iter().enumerate() {
            for pb in &all[a + 1..] {
                assert!(apart_m(*pa, *pb, g) >= sep, "{pa:?} {pb:?}");
            }
        }
        // Equal peaks: the lower index goes first.
        assert_eq!(sites[0].0, (0.5 * g.factor, 0.5 * g.factor));
        assert!(sites.iter().all(|s| s.1 > 0.0));
    }

    #[test]
    fn no_plume_rises_within_the_slab_clearance() {
        let m = 200;
        let g = grid(m);
        let w = spikes(m, &[((50, 50), 1.0), ((150, 150), 0.9), ((100, 50), 0.8)]);
        // A heavy slab column 200 km from the first peak and 800 km from the third.
        let mut column = vec![0.0; m * m];
        column[50 * m + 60] = 1.0;
        let sites = pick(&w, &column, g, &[], 300e3);
        let at = |i: usize, j: usize| ((i as f64 + 0.5) * 4.0, (j as f64 + 0.5) * 4.0);
        let found: Vec<(f64, f64)> = sites.iter().map(|s| s.0).collect();
        assert_eq!(found, vec![at(150, 150), at(100, 50)]);
    }

    #[test]
    fn too_few_maxima_above_the_threshold_fall_back_to_the_best_maxima() {
        let m = 200;
        let g = grid(m);
        let w = spikes(
            m,
            &[
                ((20, 20), 1.0),
                ((80, 20), 0.3),
                ((140, 20), 0.25),
                ((20, 100), 0.2),
                ((80, 100), 0.15),
            ],
        );
        let column = vec![0.0; m * m];
        let sites = pick(&w, &column, g, &[], 300e3);
        let speeds: Vec<f64> = sites.iter().map(|s| s.1).collect();
        assert_eq!(speeds, vec![1.0, 0.3, 0.25], "fills to the minimum only");
        // One plume already there: two more make the minimum.
        let sites = pick(&w, &column, g, &[(700.0, 700.0)], 300e3);
        let speeds: Vec<f64> = sites.iter().map(|s| s.1).collect();
        assert_eq!(speeds, vec![1.0, 0.3]);
        // A still field has nothing to pick.
        assert!(pick(&vec![0.0; m * m], &column, g, &[], 300e3).is_empty());
    }

    /// A band maximum is a site only where the unfiltered upwelling rises, and
    /// the band, not the raw field, finds the maxima.
    #[test]
    fn a_site_needs_a_rising_unfiltered_upwelling() {
        let m = 200;
        let g = grid(m);
        let band = spikes(m, &[((50, 50), 1.0), ((150, 150), 0.9)]);
        let mut raw = vec![0.5; m * m];
        raw[50 * m + 50] = -0.2;
        let column = vec![0.0; m * m];
        let rules = PlumeRules {
            separation_m: 300e3,
            clearance_m: PLUME_SLAB_CLEARANCE_M,
            count: (PLUMES.0 as usize, PLUMES.1 as usize),
        };
        let sites = pick_plume_sites((&band, &raw), &column, g, &[], rules);
        assert_eq!(sites.len(), 1);
        assert_eq!(sites[0].0, ((150.0 + 0.5) * 4.0, (150.0 + 0.5) * 4.0));
        assert_eq!(sites[0].1, 0.5, "the unfiltered speed is returned");
    }

    /// The count band follows the world's area from the default 3 to 8, never
    /// under 1, with the top never under the bottom.
    #[test]
    fn the_plume_count_band_scales_with_area() {
        assert_eq!(plume_count_band(DEFAULT_WORLD_SIDE_M), (3, 8));
        // Half the side, a quarter of the area: 0.75 and 2 round to 1 and 2.
        assert_eq!(plume_count_band(0.5 * DEFAULT_WORLD_SIDE_M), (1, 2));
        // Twice the side, four times the area.
        assert_eq!(plume_count_band(2.0 * DEFAULT_WORLD_SIDE_M), (12, 32));
        // A small world still gets one.
        assert_eq!(plume_count_band(0.1 * DEFAULT_WORLD_SIDE_M), (1, 1));
        let (lo, hi) = plume_count_band(0.3 * DEFAULT_WORLD_SIDE_M);
        assert!(lo >= 1 && hi >= lo, "{lo} {hi}");
    }

    #[test]
    fn plume_head_mass_follows_flux_over_plate_speed() {
        let g = SolveGrid {
            m: 96,
            cell_m: 19.2e3,
            factor: 4.0,
        };
        let head = |mm_yr: f64| PlumeHead {
            at: (200.0, 200.0),
            flux_kg_s: 750.0,
            motion_m_s: (mm_yr * 1e-3 / SECONDS_PER_YEAR, 0.0),
        };
        let mass_at = |mm_yr: f64| {
            let layers = plume_mass_layers(&[head(mm_yr)], g);
            (layers[0].iter().sum::<f64>(), layers[2].iter().sum::<f64>())
        };
        let (slow, conduit) = mass_at(25.0);
        let (fast, conduit_fast) = mass_at(50.0);
        let (floored, at_floor) = (mass_at(5.0).0, mass_at(20.0).0);
        assert!(
            (floored - at_floor).abs() < 1e-9 * at_floor.abs(),
            "floored at 20 mm/yr"
        );
        let want = -750.0 * 4.0 * PLUME_HEAD_ALONG_M / (25e-3 / SECONDS_PER_YEAR);
        assert!((slow - want).abs() < 1e-9 * want.abs(), "{slow:e} {want:e}");
        assert!((fast - 0.5 * slow).abs() < 1e-9 * slow.abs());
        // The conduit does not depend on the plate: flux / rise speed per metre.
        let layer = &LAYERS[3];
        let want = -750.0 / PLUME_RISE_M_S * (layer.bottom_m - layer.top_m);
        assert!((conduit - want).abs() < 1e-9 * want.abs());
        assert_eq!(conduit, conduit_fast);
        // A plate slower than the floor is taken at 20 mm/yr, and the field stays finite.
        let rest = plume_mass_layers(
            &[PlumeHead {
                motion_m_s: (0.0, 0.0),
                ..head(0.0)
            }],
            g,
        );
        assert!(rest.iter().flatten().all(|v| v.is_finite()));
        let floor = -750.0 * 4.0 * PLUME_HEAD_ALONG_M / PLUME_HEAD_FLOOR_M_S;
        assert!((rest[0].iter().sum::<f64>() - floor).abs() < 1e-9 * floor.abs());
        // Densities have their means removed.
        let density = plume_density_layers(&[head(50.0)], g);
        for field in &density {
            let mean = field.iter().sum::<f64>() / field.len() as f64;
            assert!(mean.abs() < 1e-12, "{mean}");
        }
    }

    /// Peak (m), half-maximum equivalent diameter (km) and half-maximum extent
    /// (km) along and across the plate's motion of the swell of one default
    /// plume under a plate moving `mm_yr` along x on the 384-cell solve grid.
    fn swell_of(mm_yr: f64) -> (f64, f64, f64, f64) {
        use super::super::mantle::Mantle;
        use super::super::physical::PhysicalParams;
        let g = SolveGrid {
            m: 384,
            cell_m: 19.2e3,
            factor: 4.0,
        };
        let head = PlumeHead {
            at: (768.0, 768.0),
            flux_kg_s: f64::from(PhysicalParams::default().plume_flux_kg_s),
            motion_m_s: (mm_yr * 1e-3 / SECONDS_PER_YEAR, 0.0),
        };
        let mantle = Mantle::new(g.m, g.cell_m).expect("builds");
        let h = mantle.solve(&plume_density_layers(&[head], g));
        let peak = h.iter().copied().fold(f64::MIN, f64::max);
        let half: Vec<usize> = (0..h.len()).filter(|&c| h[c] >= 0.5 * peak).collect();
        let area_km2 = half.len() as f64 * (g.cell_m / 1e3) * (g.cell_m / 1e3);
        let diameter_km = 2.0 * (area_km2 / std::f64::consts::PI).sqrt();
        let extent = |axis: fn(usize, usize) -> usize| {
            let (lo, hi) = half.iter().fold((usize::MAX, 0), |(lo, hi), &c| {
                let v = axis(c, g.m);
                (lo.min(v), hi.max(v))
            });
            (hi - lo + 1) as f64 * g.cell_m / 1e3
        };
        (
            peak,
            diameter_km,
            extent(|c, m| c % m),
            extent(|c, m| c / m),
        )
    }

    /// Covers the hotspot swell target (D-04): one default plume under a plate
    /// moving 50 mm/yr raises 400-800 m of topography over 300-600 km, drawn
    /// out downstream, and a plate a little over the 30 mm/yr line keeps the
    /// peak in the band.
    #[test]
    fn a_plume_head_raises_a_swell_in_the_target_band() {
        let (peak, diameter_km, along, across) = swell_of(50.0);
        eprintln!(
            "plume swell at 50 mm/yr: peak {peak:.0} m, diameter {diameter_km:.0} km, \
             {along:.0} x {across:.0} km"
        );
        assert!((400.0..=800.0).contains(&peak), "peak {peak:.0} m");
        assert!(
            (300.0..=600.0).contains(&diameter_km),
            "diameter {diameter_km:.0} km"
        );
        assert!(
            along > across,
            "stretched downstream: {along:.0} km along, {across:.0} km across"
        );
        let (peak, ..) = swell_of(32.0);
        assert!((400.0..=800.0).contains(&peak), "32 mm/yr peak {peak:.0} m");
    }

    /// Covers the slow-plate case: over a plate below the 20 mm/yr floor the
    /// head is round and wider, so the swell is no more than 1,500 m high and
    /// at least 1.5 times as wide as over a fast plate.
    #[test]
    fn a_plume_over_a_slow_plate_makes_a_round_wider_swell() {
        let (_, fast_diameter, ..) = swell_of(50.0);
        let (peak, diameter_km, along, across) = swell_of(5.0);
        eprintln!(
            "plume swell at 5 mm/yr: peak {peak:.0} m, diameter {diameter_km:.0} km, \
             {along:.0} x {across:.0} km (fast {fast_diameter:.0} km)"
        );
        assert!(peak <= 1500.0, "peak {peak:.0} m");
        assert!(
            diameter_km >= 1.5 * fast_diameter,
            "diameter {diameter_km:.0} km against {fast_diameter:.0} km"
        );
        assert!(
            (along - across).abs() <= 0.1 * along.max(across),
            "round: {along:.0} x {across:.0} km"
        );
    }
}
