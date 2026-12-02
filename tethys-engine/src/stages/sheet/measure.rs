//! What the landform setups measure (02.5 plan 07, RESEARCH sections 5 and
//! 6): the belt and its plateau, the intraplate range and the rift against
//! the locked go/no-go bars, and the Houseman and England (1986) measures of
//! the indenter. They measure the sheet's output; no setup names a landform.
//! The verdict logic is written once, here; the CLI only prints what these
//! functions return.

use crate::stages::crust::{RHO_C, RHO_M, RHO_W};
use crate::torus::{components, distance_transform, neighbours4, wrap_offset};

/// Reference thickness of the engine's isostasy (m): a column this thick
/// stands at sea level.
// note: `CrustParams::default().reference_thickness_m` in crust.rs (two uses:
// there and here).
const REFERENCE_THICKNESS_M: f64 = 33_350.0;

/// Elevation (m) of a column of crust `s_m` thick at the engine's isostasy:
/// the Airy factor times the excess over the reference thickness, water-loaded
/// below sea level.
// note: crust.rs `AIRY` and `water_loaded` (private there; two uses).
pub fn elevation_m(s_m: f64) -> f64 {
    let e = (RHO_M - RHO_C) / RHO_M * (s_m - REFERENCE_THICKNESS_M);
    if e < 0.0 {
        e * RHO_M / (RHO_M - RHO_W)
    } else {
        e
    }
}

/// Belt bar (02.5-CONTEXT.md "Go/no-go bars (user 2026-11-30)", D-04): the
/// belt is at least this wide (km).
pub const BELT_MIN_WIDTH_KM: f64 = 300.0;
/// Belt bar (D-04): its plateau, ground at least [`PLATEAU_MIN_ELEVATION_M`]
/// high, is at least this long across the belt (km).
pub const PLATEAU_MIN_KM: f64 = 200.0;
/// Belt bar (D-04): the plateau's ground is at least this high (m).
pub const PLATEAU_MIN_ELEVATION_M: f64 = 2_000.0;
/// Range bar (D-05): at least this far from the nearest plate boundary (km).
pub const RANGE_MIN_BOUNDARY_DISTANCE_KM: f64 = 500.0;
/// Range bar (D-05): it stands at least this high above the ground on both
/// sides (m).
pub const RANGE_MIN_RELIEF_M: f64 = 1_000.0;
/// Range bar (D-05): at least this long (km).
pub const RANGE_MIN_LENGTH_KM: f64 = 200.0;
/// Rift bar (D-06): crust thinned by at least this share.
pub const RIFT_MIN_THINNING: f64 = 0.30;
/// Rift bar (D-06): at least this wide (km).
pub const RIFT_MIN_WIDTH_KM: f64 = 50.0;
/// Rift bar (D-06): at least this long (km).
pub const RIFT_MIN_LENGTH_KM: f64 = 300.0;

/// A belt is continental crust thickened by at least this ratio (RESEARCH
/// section 6).
const BELT_MIN_THICKENING: f64 = 1.15;
/// Transects across a belt are this far apart along its contact (km).
const TRANSECT_SPACING_KM: f64 = 50.0;
/// A range candidate stands at least this high above the median of its
/// surroundings (m).
const RANGE_CANDIDATE_RELIEF_M: f64 = 500.0;
/// Side of the box the surroundings' median is taken over, and how far each
/// side of a crest its ground is looked for (km).
const RANGE_BOX_KM: f64 = 300.0;

/// Whether a measured value reaches a bar: inclusive, to rounding.
fn reaches(value: f64, bar: f64) -> bool {
    value >= bar - 1e-9 * bar.abs().max(1.0)
}

/// Whether a landform passes its bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Miss,
}

impl Verdict {
    fn of(pass: bool) -> Verdict {
        if pass { Verdict::Pass } else { Verdict::Miss }
    }

    /// `pass` or `miss`, as the report lines print it.
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Pass => "pass",
            Verdict::Miss => "miss",
        }
    }
}

/// The sheet fields a landform detector reads, on an `m` x `m` wrapped grid of
/// `cell_m` cells.
#[derive(Debug, Clone, Copy)]
pub struct SheetFields<'a> {
    pub m: usize,
    pub cell_m: f64,
    pub thickness_m: &'a [f64],
    pub initial_thickness_m: &'a [f64],
    pub continental: &'a [bool],
}

/// A belt with its plateau.
#[derive(Debug, Clone, PartialEq)]
pub struct Belt {
    pub width_km: f64,
    pub plateau_km: f64,
    pub transects: usize,
    /// The belt component's cells.
    pub cells: Vec<usize>,
    pub verdict: Verdict,
}

/// An intraplate range.
#[derive(Debug, Clone, PartialEq)]
pub struct Range {
    pub length_km: f64,
    pub relief_m: f64,
    pub distance_km: f64,
    pub cells: Vec<usize>,
    pub verdict: Verdict,
}

/// A rift.
#[derive(Debug, Clone, PartialEq)]
pub struct Rift {
    pub width_km: f64,
    pub length_km: f64,
    /// Largest thinning in the component, `1 - min(S / S_init)`.
    pub thinning: f64,
    pub cells: Vec<usize>,
    pub verdict: Verdict,
}

/// The median of `values` (the mean of the middle two for an even count);
/// zero when empty.
fn median(mut values: Vec<f64>) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        0.5 * (values[n / 2 - 1] + values[n / 2])
    }
}

/// A set of cells as offsets from its first cell (wrapped, in cells), with
/// their mean and principal axis (unit vector, from second moments).
struct Shape {
    anchor: (f64, f64),
    offsets: Vec<(f64, f64)>,
    mean: (f64, f64),
    axis: (f64, f64),
}

impl Shape {
    fn of(cells: &[usize], m: usize) -> Shape {
        let mf = m as f64;
        let anchor = ((cells[0] % m) as f64, (cells[0] / m) as f64);
        let offsets: Vec<(f64, f64)> = cells
            .iter()
            .map(|&c| {
                (
                    wrap_offset(anchor.0, (c % m) as f64, mf),
                    wrap_offset(anchor.1, (c / m) as f64, mf),
                )
            })
            .collect();
        let n = offsets.len() as f64;
        let mean = offsets
            .iter()
            .fold((0.0, 0.0), |acc, o| (acc.0 + o.0 / n, acc.1 + o.1 / n));
        let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
        for o in &offsets {
            let (dx, dy) = (o.0 - mean.0, o.1 - mean.1);
            sxx += dx * dx;
            syy += dy * dy;
            sxy += dx * dy;
        }
        let angle = 0.5 * libm::atan2(2.0 * sxy, sxx - syy);
        Shape {
            anchor,
            offsets,
            mean,
            axis: (libm::cos(angle), libm::sin(angle)),
        }
    }

    fn normal(&self) -> (f64, f64) {
        (-self.axis.1, self.axis.0)
    }

    /// Projections of the cells on the axis, relative to the mean.
    fn along(&self) -> Vec<f64> {
        self.offsets
            .iter()
            .map(|o| (o.0 - self.mean.0) * self.axis.0 + (o.1 - self.mean.1) * self.axis.1)
            .collect()
    }

    /// The point `t` cells along the axis from the mean, in grid coordinates.
    fn point(&self, t: f64) -> (f64, f64) {
        (
            self.anchor.0 + self.mean.0 + t * self.axis.0,
            self.anchor.1 + self.mean.1 + t * self.axis.1,
        )
    }
}

/// The cell nearest to the point `(x, y)` (cell centres at whole numbers),
/// wrapped.
fn nearest(m: usize, (x, y): (f64, f64)) -> usize {
    let wrap = |v: f64| (libm::round(v) as i64).rem_euclid(m as i64) as usize;
    wrap(y) * m + wrap(x)
}

/// The cells a line visits, one cell length apart: `from + k dir` for `k` in
/// `ks`.
fn line(m: usize, from: (f64, f64), dir: (f64, f64), ks: impl Iterator<Item = i64>) -> Vec<usize> {
    ks.map(|k| {
        let k = k as f64;
        nearest(m, (from.0 + k * dir.0, from.1 + k * dir.1))
    })
    .collect()
}

/// The cells of the largest 4-connected component of `mask` among those
/// `keep` accepts (by component label), ties to the lower label.
fn largest_component(mask: &[bool], m: usize, keep: impl Fn(u32) -> bool) -> Vec<usize> {
    let (labels, count) = components(mask, m);
    let mut sizes = vec![0usize; count as usize];
    for &l in &labels {
        if l != u32::MAX {
            sizes[l as usize] += 1;
        }
    }
    let best = (0..count)
        .filter(|&l| keep(l) && sizes[l as usize] > 0)
        .max_by(|&a, &b| sizes[a as usize].cmp(&sizes[b as usize]).then(b.cmp(&a)));
    match best {
        Some(b) => (0..m * m).filter(|&c| labels[c] == b).collect(),
        None => Vec::new(),
    }
}

/// The belt touching `contact` (the sheet cells along the contact faces):
/// the component of continental cells thickened by at least 15 % that touches
/// the contact; transects normal to the contact, one every 50 km over its
/// middle half; width = the run of the transect in the component, plateau =
/// the longest run in it at or above 2,000 m; the medians against the bar.
/// For a contact that is a line, the gradient of its distance transform is
/// the normal of its principal axis, which is what the transects follow.
pub fn belt(f: &SheetFields<'_>, contact: &[usize]) -> Belt {
    let m = f.m;
    let mask: Vec<bool> = (0..m * m)
        .map(|c| {
            f.continental[c]
                && reaches(
                    f.thickness_m[c] / f.initial_thickness_m[c],
                    BELT_MIN_THICKENING,
                )
        })
        .collect();
    let (labels, _) = components(&mask, m);
    let touching: Vec<u32> = contact
        .iter()
        .flat_map(|&c| std::iter::once(c).chain(neighbours4(c, m)))
        .filter_map(|c| (labels[c] != u32::MAX).then_some(labels[c]))
        .collect();
    let cells = largest_component(&mask, m, |l| touching.contains(&l));
    let miss = |cells: Vec<usize>| Belt {
        width_km: 0.0,
        plateau_km: 0.0,
        transects: 0,
        cells,
        verdict: Verdict::Miss,
    };
    if cells.is_empty() || contact.is_empty() {
        return miss(cells);
    }
    let target = labels[cells[0]];
    let in_belt = |c: usize| labels[c] == target;
    let shape = Shape::of(contact, m);
    let mut order: Vec<(f64, usize)> = shape.along().into_iter().zip(0..).collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let (lo, hi) = (order[0].0, order[order.len() - 1].0);
    let quarter = 0.25 * (hi - lo);
    let spacing = (TRANSECT_SPACING_KM * 1000.0 / f.cell_m).round().max(1.0) as usize;
    let starts: Vec<(f64, f64)> = order
        .iter()
        .filter(|(t, _)| *t >= lo + quarter && *t <= hi - quarter)
        .step_by(spacing)
        .map(|&(t, _)| shape.point(t))
        .collect();
    // The side of the contact the belt lies on.
    let normal = shape.normal();
    let count_side = |sign: f64| {
        starts
            .iter()
            .flat_map(|&s| line(m, s, (sign * normal.0, sign * normal.1), 1..4))
            .filter(|&c| in_belt(c))
            .count()
    };
    let sign = if count_side(-1.0) > count_side(1.0) {
        -1.0
    } else {
        1.0
    };
    let dir = (sign * normal.0, sign * normal.1);
    let km = f.cell_m / 1000.0;
    let (mut widths, mut plateaus) = (Vec::new(), Vec::new());
    for &s in &starts {
        let cells = line(m, s, dir, 0..m as i64);
        let first = cells.iter().take(4).position(|&c| in_belt(c));
        let Some(first) = first else {
            widths.push(0.0);
            plateaus.push(0.0);
            continue;
        };
        let run: Vec<usize> = cells[first..]
            .iter()
            .copied()
            .take_while(|&c| in_belt(c))
            .collect();
        let (mut best, mut current) = (0usize, 0usize);
        for &c in &run {
            if reaches(elevation_m(f.thickness_m[c]), PLATEAU_MIN_ELEVATION_M) {
                current += 1;
                best = best.max(current);
            } else {
                current = 0;
            }
        }
        widths.push(run.len() as f64 * km);
        plateaus.push(best as f64 * km);
    }
    let transects = widths.len();
    let (width_km, plateau_km) = (median(widths), median(plateaus));
    Belt {
        width_km,
        plateau_km,
        transects,
        cells,
        verdict: Verdict::of(
            transects > 0
                && reaches(width_km, BELT_MIN_WIDTH_KM)
                && reaches(plateau_km, PLATEAU_MIN_KM),
        ),
    }
}

/// The intraplate range: relief = elevation minus the median elevation of a
/// 300 km box round each cell; the candidate is the largest continental
/// component standing at least 500 m above it. Along its principal axis, one
/// transect per cell normal to the axis: the crest (highest cell of the
/// component on the transect) qualifies when it stands at least 1,000 m above
/// the lowest ground within 300 km on both sides. Length = the longest run of
/// qualifying transects, relief = their median both-sides relief, distance =
/// the component's nearest approach to a `boundary` cell.
pub fn range(f: &SheetFields<'_>, boundary: &[bool]) -> Range {
    let m = f.m;
    let km = f.cell_m / 1000.0;
    let e: Vec<f64> = f.thickness_m.iter().map(|&s| elevation_m(s)).collect();
    let half = (0.5 * RANGE_BOX_KM * 1000.0 / f.cell_m).round() as i64;
    let mut window = Vec::with_capacity(((2 * half + 1) * (2 * half + 1)) as usize);
    let mut relief = vec![0.0; m * m];
    for j in 0..m as i64 {
        for i in 0..m as i64 {
            window.clear();
            for dj in -half..=half {
                for di in -half..=half {
                    window.push(e[nearest(m, ((i + di) as f64, (j + dj) as f64))]);
                }
            }
            let mid = window.len() / 2;
            window.select_nth_unstable_by(mid, f64::total_cmp);
            let c = j as usize * m + i as usize;
            relief[c] = e[c] - window[mid];
        }
    }
    let mask: Vec<bool> = (0..m * m)
        .map(|c| f.continental[c] && reaches(relief[c], RANGE_CANDIDATE_RELIEF_M))
        .collect();
    let cells = largest_component(&mask, m, |_| true);
    if cells.is_empty() {
        return Range {
            length_km: 0.0,
            relief_m: 0.0,
            distance_km: 0.0,
            cells,
            verdict: Verdict::Miss,
        };
    }
    let member: Vec<bool> = {
        let mut v = vec![false; m * m];
        for &c in &cells {
            v[c] = true;
        }
        v
    };
    let shape = Shape::of(&cells, m);
    let along = shape.along();
    let (lo, hi) = along
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), &t| (lo.min(t), hi.max(t)));
    let normal = shape.normal();
    let reach = (RANGE_BOX_KM * 1000.0 / f.cell_m).round() as i64;
    let across = m as i64 / 2;
    let mut transects: Vec<Option<f64>> = Vec::new();
    let mut t = libm::floor(lo);
    while t <= libm::ceil(hi) {
        let centre = shape.point(t);
        let cells_on = line(m, centre, normal, -across..=across);
        let crest = (0..cells_on.len())
            .filter(|&k| member[cells_on[k]])
            .max_by(|&a, &b| e[cells_on[a]].total_cmp(&e[cells_on[b]]).then(b.cmp(&a)));
        transects.push(crest.map(|k| {
            let top = e[cells_on[k]];
            let side = |sign: i64| {
                (1..=reach)
                    .map(|d| {
                        let p = (
                            centre.0 + (k as i64 - across + sign * d) as f64 * normal.0,
                            centre.1 + (k as i64 - across + sign * d) as f64 * normal.1,
                        );
                        e[nearest(m, p)]
                    })
                    .fold(f64::MAX, f64::min)
            };
            (top - side(-1)).min(top - side(1))
        }));
        t += 1.0;
    }
    let (mut best, mut best_run, mut run): (usize, Vec<f64>, Vec<f64>) =
        (0, Vec::new(), Vec::new());
    for r in transects.iter().chain(std::iter::once(&None)) {
        match r {
            Some(r) if reaches(*r, RANGE_MIN_RELIEF_M) => run.push(*r),
            _ => {
                if run.len() > best {
                    best = run.len();
                    best_run = std::mem::take(&mut run);
                } else {
                    run.clear();
                }
            }
        }
    }
    let relief_m = if best_run.is_empty() {
        transects.iter().flatten().fold(0.0f64, |a, &b| a.max(b))
    } else {
        median(best_run)
    };
    let length_km = best as f64 * km;
    let dt = distance_transform(boundary, m);
    let distance_km = cells.iter().map(|&c| dt[c]).fold(f64::MAX, f64::min) * km;
    Range {
        length_km,
        relief_m,
        distance_km,
        cells,
        verdict: Verdict::of(
            best > 0
                && reaches(length_km, RANGE_MIN_LENGTH_KM)
                && reaches(relief_m, RANGE_MIN_RELIEF_M)
                && reaches(distance_km, RANGE_MIN_BOUNDARY_DISTANCE_KM),
        ),
    }
}

/// The rift: the largest component of continental cells thinned to at most
/// 0.70 of their initial thickness; length = its extent along its principal
/// axis, width = the median over transects normal to the axis (one per cell)
/// of the run in the component through the axis.
pub fn rift(f: &SheetFields<'_>) -> Rift {
    let m = f.m;
    let km = f.cell_m / 1000.0;
    let ratio: Vec<f64> = (0..m * m)
        .map(|c| f.thickness_m[c] / f.initial_thickness_m[c])
        .collect();
    let mask: Vec<bool> = (0..m * m)
        .map(|c| f.continental[c] && reaches(1.0 - ratio[c], RIFT_MIN_THINNING))
        .collect();
    let cells = largest_component(&mask, m, |_| true);
    if cells.is_empty() {
        return Rift {
            width_km: 0.0,
            length_km: 0.0,
            thinning: 0.0,
            cells,
            verdict: Verdict::Miss,
        };
    }
    let mut member = vec![false; m * m];
    for &c in &cells {
        member[c] = true;
    }
    let shape = Shape::of(&cells, m);
    let along = shape.along();
    let (lo, hi) = along
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), &t| (lo.min(t), hi.max(t)));
    let length_km = (hi - lo + 1.0) * km;
    let normal = shape.normal();
    let across = m as i64 / 2;
    let mut widths = Vec::new();
    let mut t = libm::floor(lo);
    while t <= libm::ceil(hi) {
        let cells_on = line(m, shape.point(t), normal, -across..=across);
        let mid = across as usize;
        let inside = |k: usize| member[cells_on[k]];
        // The run through the axis, or the longest run on the transect.
        let run = if inside(mid) {
            let up = (mid..cells_on.len()).take_while(|&k| inside(k)).count();
            let down = (0..mid).rev().take_while(|&k| inside(k)).count();
            up + down
        } else {
            let (mut best, mut current) = (0, 0);
            for k in 0..cells_on.len() {
                current = if inside(k) { current + 1 } else { 0 };
                best = best.max(current);
            }
            best
        };
        if run > 0 {
            widths.push(run as f64 * km);
        }
        t += 1.0;
    }
    let width_km = median(widths);
    let thinning = 1.0 - cells.iter().map(|&c| ratio[c]).fold(f64::MAX, f64::min);
    Rift {
        width_km,
        length_km,
        thinning,
        cells,
        verdict: Verdict::of(
            reaches(width_km, RIFT_MIN_WIDTH_KM) && reaches(length_km, RIFT_MIN_LENGTH_KM),
        ),
    }
}

// ---------------------------------------------------------------------------
// Houseman and England (1986) measures on the indenter (RESEARCH section 5).

/// Strain rates `(exx, eyy, exy)` of every cell from cell-centre velocities
/// `(cu, cv)` by central differences on the wrapped grid.
fn centre_strain_rates(m: usize, cell_m: f64, (cu, cv): (&[f64], &[f64])) -> Vec<(f64, f64, f64)> {
    let at = |f: &[f64], i: usize, j: usize| f[j * m + i];
    let h = 2.0 * cell_m;
    (0..m * m)
        .map(|c| {
            let (i, j) = (c % m, c / m);
            let (ip, im) = ((i + 1) % m, (i + m - 1) % m);
            let (jp, jm) = ((j + 1) % m, (j + m - 1) % m);
            let exx = (at(cu, ip, j) - at(cu, im, j)) / h;
            let eyy = (at(cv, i, jp) - at(cv, i, jm)) / h;
            let exy = 0.5 * ((at(cu, i, jp) - at(cu, i, jm)) + (at(cv, ip, j) - at(cv, im, j))) / h;
            (exx, eyy, exy)
        })
        .collect()
}

/// Second invariant of the strain rate (1/s) of every cell, with the vertical
/// rate from incompressibility: `E^2 = exx^2 + eyy^2 + ezz^2 + 2 exy^2`.
pub fn strain_rate_invariant(m: usize, cell_m: f64, velocity: (&[f64], &[f64])) -> Vec<f64> {
    centre_strain_rates(m, cell_m, velocity)
        .into_iter()
        .map(|(exx, eyy, exy)| {
            let ezz = -(exx + eyy);
            (exx * exx + eyy * eyy + ezz * ezz + 2.0 * exy * exy).sqrt()
        })
        .collect()
}

/// L20 (km): how far ahead of the indenter's front (the west face of column
/// `front`) the axial velocity along `row` falls to 20 % of the indenter
/// speed `u0`, linearly interpolated between cell centres.
pub fn l20_km(m: usize, cell_m: f64, cu: &[f64], (row, front): (usize, usize), u0: f64) -> f64 {
    let target = 0.2 * u0;
    let mut previous = (0.0, u0);
    for k in 0..m - front {
        let x = (k as f64 + 0.5) * cell_m;
        let u = cu[row * m + front + k];
        if u < target {
            let (x0, u0) = previous;
            let share = if (u0 - u).abs() > 0.0 {
                (u0 - target) / (u0 - u)
            } else {
                0.0
            };
            return (x0 + share * (x - x0)) / 1000.0;
        }
        previous = (x, u);
    }
    f64::NAN
}

/// Flatness of the thickened zone ahead of the indenter along `row` from
/// column `front`: the contiguous run of cells with `S > 1.2 S0` that starts
/// within 4 cells of the front (the last step carried some of the indenter's
/// own sheet past its last prescribed position), and the share of it whose axial thickness gradient is under 10
/// % of the run's largest (central differences). Returns `(share, cells)`.
pub fn flatness(
    m: usize,
    thickness: &[f64],
    s0: f64,
    (row, front): (usize, usize),
) -> (f64, usize) {
    let thick = |i: usize| thickness[row * m + i] > 1.2 * s0;
    let start = (front..(front + 4).min(m)).find(|&i| thick(i)).unwrap_or(m);
    let profile: Vec<f64> = (start..m)
        .take_while(|&i| thick(i))
        .map(|i| thickness[row * m + i])
        .collect();
    if profile.len() < 3 {
        return (0.0, profile.len());
    }
    let slope: Vec<f64> = (0..profile.len())
        .map(|k| {
            let (a, b) = (k.saturating_sub(1), (k + 1).min(profile.len() - 1));
            ((profile[b] - profile[a]) / (b - a) as f64).abs()
        })
        .collect();
    let top = slope.iter().copied().fold(0.0f64, f64::max);
    let flat = slope.iter().filter(|&&g| g < 0.1 * top).count();
    (flat as f64 / profile.len() as f64, profile.len())
}

/// Share of the dissipation, over `cells`, in cells deforming by
/// transcurrent (strike-slip) faulting style: the vertical strain rate is the
/// intermediate principal rate. Dissipation per cell goes as
/// `E^((1 + n) / n)` (the power law at uniform strength).
pub fn transcurrent_share(
    m: usize,
    cell_m: f64,
    velocity: (&[f64], &[f64]),
    n_exp: f64,
    cells: &[usize],
) -> f64 {
    let rates = centre_strain_rates(m, cell_m, velocity);
    let (mut strike_slip, mut total) = (0.0, 0.0);
    for &c in cells {
        let (exx, eyy, exy) = rates[c];
        let ezz = -(exx + eyy);
        let e = (exx * exx + eyy * eyy + ezz * ezz + 2.0 * exy * exy).sqrt();
        if e == 0.0 {
            continue;
        }
        let phi = libm::pow(e, (1.0 + n_exp) / n_exp);
        let mean = 0.5 * (exx + eyy);
        let radius = (0.25 * (exx - eyy) * (exx - eyy) + exy * exy).sqrt();
        total += phi;
        if ezz > mean - radius && ezz < mean + radius {
            strike_slip += phi;
        }
    }
    if total > 0.0 {
        strike_slip / total
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 256 x 256 grid of 10 km cells, all continental, 35 km thick at the
    /// start, with `thick` setting the thickness of chosen cells.
    struct Synthetic {
        m: usize,
        s: Vec<f64>,
        s0: Vec<f64>,
        continental: Vec<bool>,
    }

    impl Synthetic {
        fn new(base_m: f64) -> Synthetic {
            let m = 256;
            Synthetic {
                m,
                s: vec![base_m; m * m],
                s0: vec![35_000.0; m * m],
                continental: vec![true; m * m],
            }
        }

        /// Sets the cells of columns `xs` and rows `ys` (shifted by `shift`
        /// columns, wrapped) to `value`.
        fn set(
            &mut self,
            xs: std::ops::Range<i64>,
            ys: std::ops::Range<i64>,
            shift: i64,
            value: f64,
        ) {
            let m = self.m as i64;
            for y in ys {
                for x in xs.clone() {
                    let c = (y.rem_euclid(m) * m + (x + shift).rem_euclid(m)) as usize;
                    self.s[c] = value;
                }
            }
        }

        fn fields(&self) -> SheetFields<'_> {
            SheetFields {
                m: self.m,
                cell_m: 10_000.0,
                thickness_m: &self.s,
                initial_thickness_m: &self.s0,
                continental: &self.continental,
            }
        }

        /// The cells of column `x + shift` over rows `ys`.
        fn column(&self, x: i64, ys: std::ops::Range<i64>, shift: i64) -> Vec<usize> {
            let m = self.m as i64;
            ys.map(|y| (y * m + (x + shift).rem_euclid(m)) as usize)
                .collect()
        }
    }

    /// Thickness (m) that stands at `e` metres (e >= 0).
    fn thickness_at(e: f64) -> f64 {
        REFERENCE_THICKNESS_M + e * RHO_M / (RHO_M - RHO_C)
    }

    /// A belt box of `width` columns from column 100 (shifted), the first
    /// `plateau` of them at 47 km (above 2,000 m), the rest at 42 km, over rows
    /// 80..120; the contact is column 100.
    fn belt_box(width: i64, plateau: i64, shift: i64) -> Belt {
        let mut g = Synthetic::new(35_000.0);
        g.set(100..100 + plateau, 80..120, shift, 47_000.0);
        g.set(100 + plateau..100 + width, 80..120, shift, 42_000.0);
        let contact = g.column(100, 80..120, shift);
        belt(&g.fields(), &contact)
    }

    #[test]
    fn a_plateau_box_passes_the_belt_bar() {
        let b = belt_box(32, 22, 0);
        assert_eq!(
            (b.width_km, b.plateau_km, b.verdict),
            (320.0, 220.0, Verdict::Pass),
            "{b:?}"
        );
        assert!(b.transects >= 3);
        let narrow = belt_box(28, 22, 0);
        assert_eq!((narrow.width_km, narrow.verdict), (280.0, Verdict::Miss));
        let low = belt_box(32, 18, 0);
        assert_eq!((low.plateau_km, low.verdict), (180.0, Verdict::Miss));
    }

    /// A ridge along rows 100..100+`rows` at column 150 (shifted): a Gaussian
    /// of sigma 3 cells standing `relief` metres above 500 m ground, the
    /// ground east of column 154 at `east` metres; boundary cells in column
    /// 150 - `distance` cells.
    fn ridge(rows: i64, relief: f64, east: f64, distance: i64, shift: i64) -> Range {
        let mut g = Synthetic::new(thickness_at(500.0));
        for x in 130..175 {
            let dx = (x - 150) as f64;
            let ground = if x > 154 { east } else { 500.0 };
            let top = 500.0 + relief * libm::exp(-dx * dx / 18.0);
            g.set(
                x..x + 1,
                100..100 + rows,
                shift,
                thickness_at(top.max(ground)),
            );
        }
        g.set(155..200, 60..170, shift, thickness_at(east));
        let mut boundary = vec![false; g.m * g.m];
        for c in g.column(150 - distance, 0..256, shift) {
            boundary[c] = true;
        }
        range(&g.fields(), &boundary)
    }

    #[test]
    fn a_gaussian_ridge_with_both_sides_relief_passes_the_range_bar() {
        let r = ridge(25, 1_100.0, 500.0, 60, 0);
        assert_eq!(r.verdict, Verdict::Pass, "{r:?}");
        assert_eq!(r.length_km, 250.0, "{r:?}");
        assert!((r.relief_m - 1_100.0).abs() < 1e-6, "{r:?}");
        assert!(r.distance_km >= 500.0, "{r:?}");
        let near = ridge(25, 1_100.0, 500.0, 45, 0);
        assert!(
            near.distance_km < 500.0 && near.verdict == Verdict::Miss,
            "{near:?}"
        );
        let one_side = ridge(25, 1_100.0, 700.0, 60, 0);
        assert!(
            one_side.relief_m < 1_000.0 && one_side.verdict == Verdict::Miss,
            "{one_side:?}"
        );
    }

    /// A trough of `width` columns from column 120 (shifted), rows 100..100 +
    /// `length`, thinned to `ratio` of 35 km.
    fn trough(width: i64, length: i64, ratio: f64, shift: i64) -> Rift {
        let mut g = Synthetic::new(35_000.0);
        g.set(120..120 + width, 100..100 + length, shift, 35_000.0 * ratio);
        rift(&g.fields())
    }

    #[test]
    fn a_thinning_trough_passes_the_rift_bar() {
        let r = trough(8, 35, 0.65, 0);
        assert_eq!(
            (r.width_km, r.length_km, r.verdict),
            (80.0, 350.0, Verdict::Pass),
            "{r:?}"
        );
        assert!((r.thinning - 0.35).abs() < 1e-12);
        assert_eq!(trough(4, 35, 0.65, 0).verdict, Verdict::Miss);
        assert_eq!(trough(8, 35, 0.75, 0).verdict, Verdict::Miss);
    }

    #[test]
    fn components_crossing_the_seam_are_measured_whole() {
        // Shifts that put each feature across column 0.
        let (b0, b1) = (belt_box(32, 22, 0), belt_box(32, 22, 140));
        assert_eq!((b0.width_km, b0.plateau_km), (b1.width_km, b1.plateau_km));
        let (r0, r1) = (
            ridge(25, 1_100.0, 500.0, 60, 0),
            ridge(25, 1_100.0, 500.0, 60, 106),
        );
        assert_eq!(
            (r0.length_km, r0.distance_km),
            (r1.length_km, r1.distance_km)
        );
        assert!((r0.relief_m - r1.relief_m).abs() < 1e-9);
        let (t0, t1) = (trough(8, 35, 0.65, 0), trough(8, 35, 0.65, 132));
        assert_eq!((t0.width_km, t0.length_km), (t1.width_km, t1.length_km));
    }

    #[test]
    fn values_at_the_bar_pass() {
        let b = belt_box(30, 20, 0);
        assert_eq!(
            (b.width_km, b.plateau_km, b.verdict),
            (300.0, 200.0, Verdict::Pass),
            "{b:?}"
        );
        // A flat-topped ridge 3 cells wide standing exactly 1,000 m above its
        // ground, 20 rows long, exactly 50 cells from the boundary.
        let mut g = Synthetic::new(thickness_at(500.0));
        g.set(149..152, 100..120, 0, thickness_at(1_500.0));
        let mut boundary = vec![false; g.m * g.m];
        for c in g.column(99, 0..256, 0) {
            boundary[c] = true;
        }
        let r = range(&g.fields(), &boundary);
        assert_eq!(
            (r.length_km, r.distance_km, r.verdict),
            (200.0, 500.0, Verdict::Pass),
            "{r:?}"
        );
        assert!((r.relief_m - 1_000.0).abs() < 1e-6, "{r:?}");
        let t = trough(5, 30, 0.70, 0);
        assert_eq!(
            (t.width_km, t.length_km, t.verdict),
            (50.0, 300.0, Verdict::Pass),
            "{t:?}"
        );
    }
}
