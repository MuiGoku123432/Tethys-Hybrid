//! The plate history as a pure function of (spec, params) (RESEARCH Pattern 1), so
//! the stage and the report (D-22) see the same history. Coarse geometry follows
//! RESEARCH Pattern 6: n = ceil(side_m / coarse_cell_m) cells per side, each
//! side_m / n metres, so the coarse grid exactly covers the domain. Coordinates
//! below are in coarse cells; cell (i, j) has its centre at (i + 0.5, j + 0.5).

use super::TectonicsParams;
use crate::continent::ContinentSpec;
use crate::hash::{hash, unit_f32};

const SALT_LAYOUT: u64 = 0x544c_4159; // "TLAY"
const SALT_FRAGMENT: u64 = 0x5446_5247; // "TFRG"
const SALT_VELOCITY: u64 = 0x5456_454c; // "TVEL"

pub const OCEANIC: u8 = 1;
pub const CONTINENTAL: u8 = 2;
pub const INTERIOR: u8 = 0;
pub const CONVERGENT: u8 = 1;
pub const DIVERGENT: u8 = 2;
pub const TRANSFORM: u8 = 3;

/// Age given to continental crust at the start of the history.
const CONTINENTAL_AGE_MYR: f64 = 1000.0;
/// Fraction of a plate-seed slot the seed may move from the slot centre.
const SEED_JITTER: f64 = 0.8;
const ELLIPSES_PER_FRAGMENT: u32 = 3;
/// Bisection steps for the fragment scale that reaches the target area.
const SCALE_ITERATIONS: u32 = 40;
/// Largest fragment scale tried; at this scale the ellipses cover the domain.
const SCALE_MAX: f64 = 16.0;
/// Continental cell centres stay this many coarse cells beyond the edge band, so
/// nearest sampling and upsampling never put continental crust inside the band.
const INTERIOR_MARGIN_CELLS: f64 = 1.5;
/// Nominal rates are clamped to the `closing_rate`/`shear_rate` valid range.
const RATE_LIMIT_MM_YR: f64 = 200.0;

/// Coarse history fields, row-major n x n.
pub struct History {
    pub n: usize,
    /// Side of one coarse cell in metres.
    pub cell_m: f64,
    pub crust_type: Vec<u8>,
    /// Metres.
    pub thickness: Vec<f64>,
    /// Myr.
    pub age: Vec<f64>,
    pub plate_id: Vec<u8>,
    pub boundary_type: Vec<u8>,
    /// mm/yr, positive converges.
    pub closing_rate: Vec<f64>,
    /// mm/yr, positive left-lateral.
    pub shear_rate: Vec<f64>,
}

/// One plate at the start of the history: seed position (coarse cells) and nominal
/// velocity (mm/yr, equal to km/Myr).
struct Seed {
    x: f64,
    z: f64,
    vx: f64,
    vz: f64,
    ocean_age: f64,
}

/// One fragment ellipse; the axes are unscaled and the centre is
/// `fragment centre + s * (du, dv)` at scale `s`.
struct Ellipse {
    du: f64,
    dv: f64,
    a: f64,
    b: f64,
    /// Unit direction of the `a` axis.
    ou: f64,
    ov: f64,
}

struct Fragment {
    x: f64,
    z: f64,
    shapes: Vec<Ellipse>,
}

impl Fragment {
    /// Largest ellipse field at scale `s`: 1 at an ellipse centre, 0 on its rim.
    // note: same field shape as `crust::Ellipse::field`; two uses (crust.rs goes away
    // in plan 04), so no shared helper.
    fn field(&self, s: f64, x: f64, z: f64) -> f64 {
        self.shapes
            .iter()
            .map(|e| {
                let (du, dv) = (x - self.x - s * e.du, z - self.z - s * e.dv);
                let along = (du * e.ou + dv * e.ov) / (s * e.a);
                let across = (dv * e.ou - du * e.ov) / (s * e.b);
                1.0 - (along * along + across * across).sqrt()
            })
            .fold(f64::NEG_INFINITY, f64::max)
    }
}

/// Runs the plate history for one continent.
pub fn run(spec: &ContinentSpec, p: &TectonicsParams) -> History {
    let side_m = f64::from(spec.width_cells) * spec.metres_per_cell;
    let n = ((side_m / f64::from(p.coarse_cell_m)).ceil() as usize).max(1);
    let cell_m = side_m / n as f64;
    let seeds = seeds(spec, p, n as f64);
    let fragments = fragments(spec, p, n as f64);
    let band = f64::from(p.edge_band_m) / cell_m + INTERIOR_MARGIN_CELLS;
    let scale = fragment_scale(&fragments, p, n, band);

    let mut crust_type = vec![OCEANIC; n * n];
    let mut plate_id = vec![0u8; n * n];
    let fragment_plate: Vec<u8> = fragments
        .iter()
        .map(|f| nearest_seed(&seeds, f.x, f.z))
        .collect();
    for j in 0..n {
        for i in 0..n {
            let (x, z) = (i as f64 + 0.5, j as f64 + 0.5);
            let c = j * n + i;
            plate_id[c] = nearest_seed(&seeds, x, z);
            if let Some(f) = continental_fragment(&fragments, scale, band, n as f64, x, z) {
                crust_type[c] = CONTINENTAL;
                plate_id[c] = fragment_plate[f];
            }
        }
    }
    let thickness = crust_type
        .iter()
        .map(|&t| {
            if t == CONTINENTAL {
                f64::from(p.continental_thickness_m)
            } else {
                f64::from(p.oceanic_thickness_m)
            }
        })
        .collect();
    let age = crust_type
        .iter()
        .zip(&plate_id)
        .map(|(&t, &id)| {
            if t == CONTINENTAL {
                CONTINENTAL_AGE_MYR
            } else {
                seeds[usize::from(id)].ocean_age
            }
        })
        .collect();
    let (boundary_type, closing_rate, shear_rate) = classify(n, &plate_id, p, |id, _, _| {
        let s = &seeds[usize::from(id)];
        (s.vx, s.vz)
    });
    History {
        n,
        cell_m,
        crust_type,
        thickness,
        age,
        plate_id,
        boundary_type,
        closing_rate,
        shear_rate,
    }
}

/// Plate count hashed in plates_min..=plates_max, then one jittered seed per slot
/// of a near-square grid (the last row spreads its seeds over the full width).
fn seeds(spec: &ContinentSpec, p: &TectonicsParams, side: f64) -> Vec<Seed> {
    let (seed, k) = (spec.seed, spec.k);
    let r = |i: u64| f64::from(unit_f32(hash(seed, SALT_LAYOUT, k.0, k.1, i)));
    let span = p.plates_max - p.plates_min + 1;
    let count = (p.plates_min + ((r(0) * f64::from(span)) as u32).min(span - 1)) as usize;
    let mut cols = 1;
    while cols * cols < count {
        cols += 1;
    }
    let rows = count.div_ceil(cols);
    let speed_max = f64::from(p.speed_max_mm_yr);
    (0..count)
        .map(|rank| {
            let (row, col) = (rank / cols, rank % cols);
            let in_row = if row + 1 == rows {
                count - row * cols
            } else {
                cols
            };
            let (slot_w, slot_h) = (side / in_row as f64, side / rows as f64);
            let base = 1 + 8 * rank as u64;
            let v = |i: u64| f64::from(unit_f32(hash(seed, SALT_VELOCITY, k.0, k.1, base + i)));
            // note: same hashed-direction normalisation as `crust::plates`; two uses
            // (crust.rs goes away in plan 04), so no shared helper.
            let (dx, dz) = (2.0 * v(0) - 1.0, 2.0 * v(1) - 1.0);
            let len = (dx * dx + dz * dz).sqrt();
            let (ux, uz) = if len < 1e-3 {
                (1.0, 0.0)
            } else {
                (dx / len, dz / len)
            };
            let speed = (0.2 + 0.8 * v(2)) * speed_max;
            Seed {
                x: (col as f64 + 0.5 + (r(base) - 0.5) * SEED_JITTER) * slot_w,
                z: (row as f64 + 0.5 + (r(base + 1) - 0.5) * SEED_JITTER) * slot_h,
                vx: ux * speed,
                vz: uz * speed,
                ocean_age: 20.0 + 130.0 * r(base + 2),
            }
        })
        .collect()
}

/// Rank of the seed nearest to (x, z); ascending rank with strict less-than, so a
/// tie goes to the lower rank.
fn nearest_seed(seeds: &[Seed], x: f64, z: f64) -> u8 {
    let mut best = (f64::INFINITY, 0u8);
    for (rank, s) in seeds.iter().enumerate() {
        let d = (s.x - x) * (s.x - x) + (s.z - z) * (s.z - z);
        if d < best.0 {
            best = (d, rank as u8);
        }
    }
    best.1
}

/// 1..=fragments_max continental fragments, each a union of hashed ellipses around
/// a hashed centre (DEC-A14: shape mirrors the approved Phase 1 `crust::ellipses`).
fn fragments(spec: &ContinentSpec, p: &TectonicsParams, side: f64) -> Vec<Fragment> {
    let (seed, k) = (spec.seed, spec.k);
    let r = |i: u64| f64::from(unit_f32(hash(seed, SALT_FRAGMENT, k.0, k.1, i)));
    let count = 1 + ((r(0) * f64::from(p.fragments_max)) as u32).min(p.fragments_max - 1);
    (0..u64::from(count))
        .map(|f| {
            let base = 1 + 64 * f;
            let shapes = (0..u64::from(ELLIPSES_PER_FRAGMENT))
                .map(|e| {
                    let q = |i: u64| r(base + 2 + 8 * e + i);
                    let a = side * (0.10 + 0.10 * q(0));
                    let b = side * (0.06 + 0.06 * q(1));
                    let (ou, ov) = unit_dir(2.0 * q(2) - 1.0, 2.0 * q(3) - 1.0);
                    let (du, dv) = unit_dir(2.0 * q(4) - 1.0, 2.0 * q(5) - 1.0);
                    // Offset below the minor axis keeps the fragment centre inside
                    // every ellipse, so the union grows monotonically with scale.
                    let off = 0.6 * b * q(6);
                    Ellipse {
                        du: du * off,
                        dv: dv * off,
                        a,
                        b,
                        ou,
                        ov,
                    }
                })
                .collect();
            Fragment {
                x: side * (0.25 + 0.5 * r(base)),
                z: side * (0.25 + 0.5 * r(base + 1)),
                shapes,
            }
        })
        .collect()
}

fn unit_dir(dx: f64, dz: f64) -> (f64, f64) {
    let len = (dx * dx + dz * dz).sqrt();
    if len < 1e-3 {
        (1.0, 0.0)
    } else {
        (dx / len, dz / len)
    }
}

/// Index of the fragment covering (x, z) at scale `s` (largest field, ties to the
/// lower index), or `None` when no fragment covers it or it lies within `band`
/// cells of the domain border.
fn continental_fragment(
    fragments: &[Fragment],
    s: f64,
    band: f64,
    side: f64,
    x: f64,
    z: f64,
) -> Option<usize> {
    if x.min(z).min(side - x).min(side - z) < band || s <= 0.0 {
        return None;
    }
    let mut best = (0.0, None);
    for (f, fragment) in fragments.iter().enumerate() {
        let v = fragment.field(s, x, z);
        if v > best.0 {
            best = (v, Some(f));
        }
    }
    best.1
}

/// Smallest fragment scale whose continental cell count reaches
/// continent_area_frac of the domain, by fixed-count bisection (the union grows
/// monotonically with scale); `SCALE_MAX` when the interior cannot hold that much.
fn fragment_scale(fragments: &[Fragment], p: &TectonicsParams, n: usize, band: f64) -> f64 {
    let target = (f64::from(p.continent_area_frac) * (n * n) as f64).round() as usize;
    let count = |s: f64| {
        let mut c = 0;
        for j in 0..n {
            for i in 0..n {
                let (x, z) = (i as f64 + 0.5, j as f64 + 0.5);
                if continental_fragment(fragments, s, band, n as f64, x, z).is_some() {
                    c += 1;
                }
            }
        }
        c
    };
    if count(SCALE_MAX) < target {
        return SCALE_MAX;
    }
    let (mut lo, mut hi) = (0.0, SCALE_MAX);
    for _ in 0..SCALE_ITERATIONS {
        let mid = 0.5 * (lo + hi);
        if count(mid) >= target {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    hi
}

/// Boundary classification on the composite (RESEARCH Pattern 4). A cell with a
/// 4-neighbour on another plate is a boundary cell. The other plate is the lowest
/// rank among the differing neighbours; the normal is the normalised sum of unit
/// offsets to all differing neighbours (fixed order E, S, W, N). With relative
/// velocity dv = v_other - v_self, closing = -(dv . n) and shear = dv x n, classed
/// by the Phase 1 rule (`crust::edges`). `velocity(plate, x, z)` gives a plate's
/// nominal velocity in mm/yr at a cell centre.
fn classify(
    n: usize,
    plate_id: &[u8],
    p: &TectonicsParams,
    velocity: impl Fn(u8, f64, f64) -> (f64, f64),
) -> (Vec<u8>, Vec<f64>, Vec<f64>) {
    let mut kind = vec![INTERIOR; n * n];
    let mut closing = vec![0.0; n * n];
    let mut shear = vec![0.0; n * n];
    let ratio = f64::from(p.transform_ratio);
    for j in 0..n {
        for i in 0..n {
            let c = j * n + i;
            let own = plate_id[c];
            let mut other: Option<u8> = None;
            let (mut nx, mut nz) = (0.0, 0.0);
            let mut first: Option<(f64, f64)> = None;
            for (di, dj) in [(1i64, 0i64), (0, 1), (-1, 0), (0, -1)] {
                let (ni, nj) = (i as i64 + di, j as i64 + dj);
                if ni < 0 || nj < 0 || ni >= n as i64 || nj >= n as i64 {
                    continue;
                }
                let id = plate_id[nj as usize * n + ni as usize];
                if id == own {
                    continue;
                }
                other = Some(other.map_or(id, |o| o.min(id)));
                nx += di as f64;
                nz += dj as f64;
                first.get_or_insert((di as f64, dj as f64));
            }
            let (Some(other), Some(first)) = (other, first) else {
                continue;
            };
            let len = (nx * nx + nz * nz).sqrt();
            let (nx, nz) = if len < 1e-9 {
                first
            } else {
                (nx / len, nz / len)
            };
            let (x, z) = (i as f64 + 0.5, j as f64 + 0.5);
            let (ax, az) = velocity(own, x, z);
            let (bx, bz) = velocity(other, x, z);
            let (dvx, dvz) = (bx - ax, bz - az);
            let cl = -(dvx * nx + dvz * nz);
            let sh = dvx * nz - dvz * nx;
            kind[c] = if cl.abs() < ratio * sh.abs() {
                TRANSFORM
            } else if cl > 0.0 {
                CONVERGENT
            } else {
                DIVERGENT
            };
            closing[c] = cl.clamp(-RATE_LIMIT_MM_YR, RATE_LIMIT_MM_YR);
            shear[c] = sh.clamp(-RATE_LIMIT_MM_YR, RATE_LIMIT_MM_YR);
        }
    }
    (kind, closing, shear)
}
