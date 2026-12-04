//! The finite world's starting layout on the wrapped domain: one seeded
//! supercontinent cut into many continental plates, a few ocean plates
//! around it, and one to
//! three attractor points the continents converge on after they disperse. Every
//! draw is keyed by the world salt, and every field tiles the torus, so the
//! layout has no seam.

use super::TectonicsParams;
use super::history::{CONTINENTAL, CONTINENTAL_AGE_MYR, OCEANIC};
use super::history_params::HistoryParams;
use super::plates::{Cell, Plate};
use crate::hash::{hash, unit_f32};
use crate::noise;
use crate::torus::{self, wrap_offset};
use crate::world::cut::planned_centre;

const SALT_PLATES: u64 = 0x5750_4c54; // "WPLT"
const SALT_LAND_PLATES: u64 = 0x574c_504c; // "WLPL"
const SALT_SUPER: u64 = 0x5753_5550; // "WSUP"
const SALT_ATTRACT: u64 = 0x5741_5454; // "WATT"
const SALT_CYCLE: u64 = 0x5743_5943; // "WCYC"
const SALT_OUTLINE_U: u64 = 0x574f_5755; // "WOWU"
const SALT_OUTLINE_V: u64 = 0x574f_5756; // "WOWV"
const SALT_BOUNDARY_U: u64 = 0x5742_5755; // "WBWU"
const SALT_BOUNDARY_V: u64 = 0x5742_5756; // "WBWV"
const SALT_RIFT: u64 = 0x5752_4654; // "WRFT"
const SALT_RELICT: u64 = 0x5752_4c43; // "WRLC"

/// Fewest and most plates seeded inside the supercontinent, and in the ocean
/// around it. Each continental plate carries one piece of the supercontinent
/// away when it disperses, so their count sets the size of the present day's
/// continents: at the default width a piece averages well under a million
/// km², about 40,000 x 60,000 blocks for the larger ones.
const LAND_PLATES: (usize, usize) = (42, 60);
const OCEAN_PLATES: (usize, usize) = (8, 12);
/// Fewest and most plates the world starts with.
pub const WORLD_PLATES_MIN: usize = LAND_PLATES.0 + OCEAN_PLATES.0;
pub const WORLD_PLATES_MAX: usize = LAND_PLATES.1 + OCEAN_PLATES.1;
/// Plate seeds keep at least this fraction of the mean seed spacing apart,
/// tried up to `SEED_TRIES` times each.
const SEED_SPACING: f64 = 0.6;
const SEED_TRIES: u64 = 64;
/// The supercontinent covers this fraction of the domain.
pub(super) const SUPERCONTINENT_AREA_FRAC: f64 = 0.55;
/// The supercontinent is a union of this many hashed ellipses around its centre.
const SUPER_ELLIPSES: u64 = 5;
/// Coastline warp: the coarsest octave repeats `OUTLINE_WARP_PERIOD` times
/// across the domain, each octave halves the wavelength down to about 3 cells
/// at the default width, and the warp moves a point by up to
/// `OUTLINE_WARP_FRAC` of the domain side.
const OUTLINE_WARP_PERIOD: i64 = 3;
const OUTLINE_WARP_OCTAVES: u32 = 8;
const OUTLINE_WARP_GAIN: f64 = 0.7;
const OUTLINE_WARP_FRAC: f64 = 0.18;
/// Plate boundary warp, so rift lines through the supercontinent wander
/// instead of running straight between plate seeds.
const BOUNDARY_WARP_PERIOD: i64 = 8;
const BOUNDARY_WARP_OCTAVES: u32 = 7;
const BOUNDARY_WARP_GAIN: f64 = 0.75;
const BOUNDARY_WARP_FRAC: f64 = 0.12;
/// How far the supercontinent has split at the present day: the one setting
/// that decides between a world of many continents and a supercontinent.
/// The share of the history spent dispersing is hashed in `continents` (the
/// rest converges), so most seeds stand late in the dispersal, their
/// continents apart with the first ones meeting again; one seed in
/// `supercontinent_chance` instead disperses for a share in `supercontinent`,
/// converges for most of its history and gathers a supercontinent.
pub(super) struct Breakup {
    pub continents: (f64, f64),
    pub supercontinent: (f64, f64),
    pub supercontinent_chance: f64,
}
pub(super) const BREAKUP: Breakup = Breakup {
    continents: (0.8, 0.9),
    supercontinent: (0.35, 0.5),
    supercontinent_chance: 0.1,
};
/// Most attractor points the continents converge on.
const ATTRACTORS_MAX: u32 = 3;
/// The planned playable window's half-side as a fraction of the domain side:
/// the domain is about 3/2 of the playable width.
pub(super) const WINDOW_HALF_FRAC: f64 = 1.0 / 3.0;
/// One to `ATTRACTORS_MAX` attractors lie within `ATTRACT_SPREAD_FRAC` of the
/// domain side of the planned window's centre on each axis, and one more
/// within `ATTRACT_OUTSIDE_SPREAD_FRAC` of the middle of the cropped-away
/// ocean (half the domain away on both axes). The continents nearest the
/// planned window's centre, up to the window's share of all continental
/// crust, converge on the window attractors and the rest on the outside one
/// (`history::assign_attractors`), so land tends to gather inside the window
/// or out in the cropped area and the window's border band, between the two,
/// tends to stay open sea.
const ATTRACT_SPREAD_FRAC: f64 = 0.15;
const ATTRACT_OUTSIDE_SPREAD_FRAC: f64 = 0.05;

/// The world at the start of its history.
pub(super) struct WorldLayout {
    /// The plates in rank order, each holding its share of the supercontinent
    /// and its own ocean floor.
    pub(super) plates: Vec<Plate>,
    /// The points continents converge on (coarse cells): the window
    /// attractors, then the outside attractor last.
    pub(super) attractors: Vec<(f64, f64)>,
    /// The planned playable window's centre (coarse cells).
    pub(super) window: (f64, f64),
    /// The supercontinent's centre (coarse cells), which its pieces spread
    /// away from while dispersing.
    pub(super) centre: (f64, f64),
    /// The centre of every starting landmass, `centre` first
    /// (`history.dispersal.landmasses`; one under the legacy setting): each
    /// piece disperses from the nearest.
    pub(super) centres: Vec<(f64, f64)>,
    /// Each plate's speed as a fraction of `speed_max_mm_yr`, kept for the
    /// whole history: 0.3 to 1, most plates fast.
    pub(super) speed: Vec<f64>,
    /// Share of the history spent dispersing.
    pub(super) dispersal_frac: f64,
    /// The inherited collision belts seeded inside the supercontinent, before
    /// the rifts that split it (`relict_belts`).
    pub(super) relict: Relict,
}

/// The starting layout of the world keyed by `salt` on the n x n torus,
/// with the starting landmass(es) of the `history` dispersal settings.
pub(super) fn layout(
    salt: u64,
    n: usize,
    p: &TectonicsParams,
    history: &HistoryParams,
) -> WorldLayout {
    let side = n as f64;
    let r = |key: u64, i: u64| f64::from(unit_f32(hash(salt, key, 0, 0, i)));
    let centre = (side * r(SALT_SUPER, 0), side * r(SALT_SUPER, 1));
    let centres = landmass_centres(centre, side, usize::from(history.landmasses));
    let land = if centres.len() == 1 {
        supercontinent(salt, n, centre, history.landmass)
    } else {
        landmasses(salt, n, &centres, history.landmass)
    };
    let relict = relict_belts(salt, n, &land);
    let seeds = plate_seeds(salt, n, &land, land_plates(history.pieces));
    let mut owner = plate_owners(salt, n, &seeds);
    // The warped boundaries can cut a plate into pieces; each joins the
    // plate along its rim, so every plate is one piece of the torus, then
    // each plate's land is one piece of the supercontinent.
    join_exclaves(&vec![true; n * n], &mut owner, n, seeds.len());
    join_exclaves(&land, &mut owner, n, seeds.len());
    let land = open_rifts(salt, &land, &owner, n);
    let mut cells: Vec<Vec<Cell>> = (0..seeds.len()).map(|_| Vec::new()).collect();
    for c in 0..n * n {
        let rank = owner[c];
        let cell = if land[c] {
            Cell {
                i: c % n,
                j: c / n,
                crust_type: CONTINENTAL,
                thickness: f64::from(p.continental_thickness_m),
                birth: -CONTINENTAL_AGE_MYR,
            }
        } else {
            Cell {
                i: c % n,
                j: c / n,
                crust_type: OCEANIC,
                thickness: f64::from(p.oceanic_thickness_m),
                birth: -seeds[rank].ocean_age,
            }
        };
        cells[rank].push(cell);
    }
    let plates = cells
        .iter()
        .enumerate()
        .map(|(rank, cells)| Plate::new_wrapped(rank as u8, n, cells))
        .collect();
    let speed = (0..seeds.len() as u64)
        .map(|k| {
            let u = r(SALT_PLATES, 1000 + k);
            1.0 - 0.7 * u * u
        })
        .collect();
    let count =
        1 + ((r(SALT_ATTRACT, 0) * f64::from(ATTRACTORS_MAX)) as u32).min(ATTRACTORS_MAX - 1);
    let window = planned_centre(salt, n);
    let outside = (window.0 + 0.5 * side, window.1 + 0.5 * side);
    let attractors = (0..=u64::from(count))
        .map(|a| {
            let (centre, spread) = if a < u64::from(count) {
                (window, ATTRACT_SPREAD_FRAC)
            } else {
                (outside, ATTRACT_OUTSIDE_SPREAD_FRAC)
            };
            let near = |c: f64, u: f64| (c + (2.0 * u - 1.0) * spread * side).rem_euclid(side);
            (
                near(centre.0, r(SALT_ATTRACT, 1 + 2 * a)),
                near(centre.1, r(SALT_ATTRACT, 2 + 2 * a)),
            )
        })
        .collect();
    let (lo, hi) = if r(SALT_CYCLE, 1) < BREAKUP.supercontinent_chance {
        BREAKUP.supercontinent
    } else {
        BREAKUP.continents
    };
    WorldLayout {
        plates,
        attractors,
        window,
        centre,
        centres,
        speed,
        dispersal_frac: lo + (hi - lo) * r(SALT_CYCLE, 0),
        relict,
    }
}

/// One plate seed (coarse cells) and the age of its initial ocean floor (Myr).
struct Seed {
    x: f64,
    z: f64,
    ocean_age: f64,
}

/// A count hashed in `lo..=hi` from unit draw `u`.
/// The range the count of continental plates is drawn from under
/// `history.dispersal.pieces` (plan 02.6-10, option (a)): `LAND_PLATES`
/// itself at 1 (legacy, bit for bit), else each end scaled by `pieces` and
/// rounded, at least 2.
pub(super) fn land_plates(pieces: f64) -> (usize, usize) {
    if pieces == 1.0 {
        return LAND_PLATES;
    }
    let scaled = |k: usize| ((k as f64 * pieces).round() as usize).max(2);
    (scaled(LAND_PLATES.0), scaled(LAND_PLATES.1))
}

fn count_in(u: f64, (lo, hi): (usize, usize)) -> usize {
    let span = hi - lo + 1;
    lo + ((u * span as f64) as usize).min(span - 1)
}

/// Plate seeds: first a hashed count in `land_plates` (`LAND_PLATES` under the
/// legacy `history.dispersal.pieces`) on cells of the
/// supercontinent `land`, then a hashed count in `OCEAN_PLATES` on cells off
/// it. Each seed keeps at least `SEED_SPACING` of its group's mean spacing
/// from the seeds of its group before it (the first of `SEED_TRIES` hashed
/// cells that does, or the last tried). Free placement, unlike a grid, gives
/// plate boundaries, and so rift lines, at every angle; seeding the
/// supercontinent densely cuts it into many continents of different sizes.
fn plate_seeds(salt: u64, n: usize, land: &[bool], land_plates: (usize, usize)) -> Vec<Seed> {
    let side = n as f64;
    let r = |key: u64, i: u64| f64::from(unit_f32(hash(salt, key, 0, 0, i)));
    let on_land: Vec<usize> = (0..n * n).filter(|&c| land[c]).collect();
    let off_land: Vec<usize> = (0..n * n).filter(|&c| !land[c]).collect();
    let groups = [
        (SALT_LAND_PLATES, &on_land, land_plates),
        (SALT_PLATES, &off_land, OCEAN_PLATES),
    ];
    let mut seeds: Vec<Seed> = Vec::new();
    for (key, cells, range) in groups {
        if cells.is_empty() {
            continue;
        }
        let count = count_in(r(key, 0), range);
        let min_gap = SEED_SPACING * (cells.len() as f64 / count as f64).sqrt();
        let first = seeds.len();
        for k in 0..count as u64 {
            let mut at = (0.0, 0.0);
            for t in 0..SEED_TRIES {
                let u = r(key, 1 + k * SEED_TRIES + t);
                let c = cells[((u * cells.len() as f64) as usize).min(cells.len() - 1)];
                at = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
                let clear = seeds[first..].iter().all(|s| {
                    let (dx, dz) = (wrap_offset(s.x, at.0, side), wrap_offset(s.z, at.1, side));
                    dx * dx + dz * dz >= min_gap * min_gap
                });
                if clear {
                    break;
                }
            }
            seeds.push(Seed {
                x: at.0,
                z: at.1,
                ocean_age: 20.0 + 130.0 * r(key, 100_000 + k),
            });
        }
    }
    seeds
}

/// The centre of cell `c` moved by a periodic fractal warp of up to
/// `frac` of the side (salts `salts`, coarsest octave `period` times across).
fn warped(
    salt: u64,
    n: usize,
    c: usize,
    salts: (u64, u64),
    (period, octaves, gain, frac): (i64, u32, f64, f64),
) -> (f64, f64) {
    let side = n as f64;
    let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
    let at = (x / side, z / side);
    (
        x + frac * side * noise::periodic_fbm((salt, salts.0), period, octaves, gain, at),
        z + frac * side * noise::periodic_fbm((salt, salts.1), period, octaves, gain, at),
    )
}

/// Each cell's plate: the seed nearest to the cell's warped centre on the
/// torus (ties to the lower rank).
fn plate_owners(salt: u64, n: usize, seeds: &[Seed]) -> Vec<usize> {
    let side = n as f64;
    let shape = (
        BOUNDARY_WARP_PERIOD,
        BOUNDARY_WARP_OCTAVES,
        BOUNDARY_WARP_GAIN,
        BOUNDARY_WARP_FRAC,
    );
    (0..n * n)
        .map(|c| {
            let (wx, wz) = warped(salt, n, c, (SALT_BOUNDARY_U, SALT_BOUNDARY_V), shape);
            let mut best = (f64::INFINITY, 0);
            for (rank, s) in seeds.iter().enumerate() {
                let (dx, dz) = (wrap_offset(s.x, wx, side), wrap_offset(s.z, wz, side));
                let d = dx * dx + dz * dz;
                if d < best.0 {
                    best = (d, rank);
                }
            }
            best.1
        })
        .collect()
}

/// Gives every piece of a plate's continental crust that is cut off from the
/// plate's largest piece but touches other land to the plate that holds most
/// of the land along its rim (ties to the lower rank), so each plate carries
/// one connected piece of the supercontinent and dispersal does not drag
/// slivers through its neighbours. Rounds repeat until no such piece is left
/// (at most `plates` rounds); pieces with no land around them stay as islands.
fn join_exclaves(land: &[bool], owner: &mut [usize], n: usize, plates: usize) {
    for _ in 0..plates {
        let mut changed = false;
        for p in 0..plates {
            let mine: Vec<bool> = (0..n * n).map(|c| land[c] && owner[c] == p).collect();
            let (label, count) = torus::components(&mine, n);
            if count < 2 {
                continue;
            }
            let mut size = vec![0usize; count as usize];
            for &l in label.iter().filter(|&&l| l != u32::MAX) {
                size[l as usize] += 1;
            }
            let mut main = (0usize, 0u32);
            for (l, &s) in size.iter().enumerate() {
                if s > main.0 {
                    main = (s, l as u32);
                }
            }
            // Rim counts per (piece, neighbouring plate).
            let mut rim = vec![vec![0usize; plates]; count as usize];
            for (c, &l) in label.iter().enumerate() {
                if l == u32::MAX || l == main.1 {
                    continue;
                }
                for nc in torus::neighbours4(c, n) {
                    if land[nc] && owner[nc] != p {
                        rim[l as usize][owner[nc]] += 1;
                    }
                }
            }
            let to: Vec<Option<usize>> = rim
                .iter()
                .map(|counts| {
                    let mut best = (0usize, None);
                    for (q, &k) in counts.iter().enumerate() {
                        if k > best.0 {
                            best = (k, Some(q));
                        }
                    }
                    best.1
                })
                .collect();
            for (c, &l) in label.iter().enumerate() {
                if l != u32::MAX
                    && let Some(q) = to[l as usize]
                {
                    owner[c] = q;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// Cells of land kept clear on each side of a boundary between two plates'
/// pieces of the supercontinent at the start, at least and at most: the
/// continents stop on each other's crust within two cells of it
/// (`history::Ahead`), so pieces that started touching could never part.
/// Between the two the width follows periodic noise (`RIFT_NOISE_PERIOD`
/// times across the domain, `RIFT_NOISE_OCTAVES` octaves of gain
/// `RIFT_NOISE_GAIN`), so a rifted margin
/// has promontories and embayments instead of following the plate boundary.
const RIFT_HALF_CELLS: (i64, i64) = (2, 22);
/// Domain side, in coarse cells, at which the widest rift is
/// `RIFT_HALF_CELLS.1`: the default width's. Plate counts do not change with
/// the world's width, so pieces scale with the domain and so does the widest
/// rift (never below `RIFT_HALF_CELLS.0`).
const RIFT_REFERENCE_CELLS: f64 = 1536.0;
const RIFT_NOISE_PERIOD: i64 = 32;
const RIFT_NOISE_OCTAVES: u32 = 5;
const RIFT_NOISE_GAIN: f64 = 0.7;

/// The supercontinent as it begins to break up: every land cell within its
/// rift half-width (`RIFT_HALF_CELLS`, on both axes) of land owned by another
/// plate becomes sea, so the pieces start apart along narrow, irregular
/// rifts.
fn open_rifts(salt: u64, land: &[bool], owner: &[usize], n: usize) -> Vec<bool> {
    let side = n as f64;
    let lo = RIFT_HALF_CELLS.0;
    let hi = ((RIFT_HALF_CELLS.1 as f64 * side / RIFT_REFERENCE_CELLS).round() as i64).max(lo);
    let wrap = |k: i64| k.rem_euclid(n as i64) as usize;
    (0..n * n)
        .map(|c| {
            if !land[c] {
                return false;
            }
            let (i, j) = ((c % n) as i64, (c / n) as i64);
            let at = ((i as f64 + 0.5) / side, (j as f64 + 0.5) / side);
            let u = 0.5
                + noise::periodic_fbm(
                    (salt, SALT_RIFT),
                    RIFT_NOISE_PERIOD,
                    RIFT_NOISE_OCTAVES,
                    RIFT_NOISE_GAIN,
                    at,
                );
            let r = lo + ((hi - lo) as f64 * u.clamp(0.0, 1.0)).round() as i64;
            !(-r..=r).any(|dj| {
                (-r..=r).any(|di| {
                    let s = wrap(j + dj) * n + wrap(i + di);
                    land[s] && owner[s] != owner[c]
                })
            })
        })
        .collect()
}

/// One supercontinent ellipse in units of the supercontinent's scale: its
/// centre offset from the supercontinent centre, half-axes and the unit
/// direction of its `a` axis.
struct Ellipse {
    du: f64,
    dv: f64,
    a: f64,
    b: f64,
    ou: f64,
    ov: f64,
}

impl Ellipse {
    /// The smallest scale at which the ellipse, grown with its centre offset
    /// about the supercontinent centre, covers offset (dx, dz). Every centre
    /// lies inside its own ellipse, so a ray from the supercontinent centre
    /// stays inside up to this scale's boundary and the union grows
    /// monotonically with scale.
    fn cover_scale(&self, dx: f64, dz: f64) -> f64 {
        let (pa, pc) = (
            (dx * self.ou + dz * self.ov) / self.a,
            (dz * self.ou - dx * self.ov) / self.b,
        );
        let (oa, oc) = (
            (self.du * self.ou + self.dv * self.ov) / self.a,
            (self.dv * self.ou - self.du * self.ov) / self.b,
        );
        // q = 1 / scale solves |q p - o| = 1 in the ellipse's unit frame.
        let qa = pa * pa + pc * pc;
        if qa == 0.0 {
            return 0.0;
        }
        let qb = pa * oa + pc * oc;
        let qc = oa * oa + oc * oc - 1.0;
        let q = (qb + (qb * qb - qa * qc).sqrt()) / qa;
        1.0 / q
    }
}

/// Offsets of the starting landmasses' centres from the first, as shares of
/// the side, for 1, 2 and 3 landmasses: as far apart as the square torus
/// allows. Two sit half the side apart on both axes (0.71 of the side);
/// three at (0, 0), (1/8, 1/2) and (1/2, 1/8), at least 0.515 of the side
/// from each other (the best of a 48 x 48 grid search for the smallest
/// pairwise distance).
const LANDMASS_OFFSETS: [&[(f64, f64)]; 3] = [
    &[(0.0, 0.0)],
    &[(0.0, 0.0), (0.5, 0.5)],
    &[(0.0, 0.0), (0.125, 0.5), (0.5, 0.125)],
];

/// The centres (coarse cells) of `count` (1 to 3) starting landmasses on the
/// `side`-cell torus, the first at `centre`.
pub(super) fn landmass_centres(centre: (f64, f64), side: f64, count: usize) -> Vec<(f64, f64)> {
    LANDMASS_OFFSETS[count.clamp(1, 3) - 1]
        .iter()
        .map(|&(u, v)| {
            if u == 0.0 && v == 0.0 {
                centre
            } else {
                (
                    (centre.0 + u * side).rem_euclid(side),
                    (centre.1 + v * side).rem_euclid(side),
                )
            }
        })
        .collect()
}

/// Several starting landmasses (`history.dispersal.landmasses`): every cell
/// belongs to the landmass whose shape (`cover_scales`, landmass `m` with
/// its own hashed ellipses) covers it at the smallest scale (ties to the
/// lower index), and each landmass takes, of its own cells, the ones of
/// smallest scale (ties to the lower cell) up to its exact share of
/// `frac` of the domain.
fn landmasses(salt: u64, n: usize, centres: &[(f64, f64)], frac: f64) -> Vec<bool> {
    landmass_ids(salt, n, centres, frac)
        .iter()
        .map(|&id| id > 0)
        .collect()
}

/// [`landmasses`] with each land cell's landmass: its index plus one, 0 for
/// sea.
fn landmass_ids(salt: u64, n: usize, centres: &[(f64, f64)], frac: f64) -> Vec<u8> {
    let k = centres.len();
    let scales: Vec<Vec<f64>> = centres
        .iter()
        .enumerate()
        .map(|(m, &c)| cover_scales(salt, n, c, m as u64))
        .collect();
    let total = ((frac * (n * n) as f64).round() as usize).clamp(1, n * n);
    let mut mine: Vec<Vec<(f64, usize)>> = vec![Vec::new(); k];
    for c in 0..n * n {
        let mut best = (f64::INFINITY, 0);
        for (m, s) in scales.iter().enumerate() {
            if s[c] < best.0 {
                best = (s[c], m);
            }
        }
        mine[best.1].push((best.0, c));
    }
    let mut land = vec![0u8; n * n];
    for (m, cells) in mine.iter_mut().enumerate() {
        let want = total * (m + 1) / k - total * m / k;
        cells.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for &(_, c) in cells.iter().take(want) {
            land[c] = m as u8 + 1;
        }
    }
    land
}

/// The supercontinent mask: a union of `SUPER_ELLIPSES` hashed ellipses
/// around `centre`, evaluated at each cell's warped centre, at the scale that
/// covers `frac` of the domain (`SUPERCONTINENT_AREA_FRAC` under the legacy
/// setting; cells whose cover scale is at most the target cell's are land,
/// so ties all fall on the same side).
fn supercontinent(salt: u64, n: usize, centre: (f64, f64), frac: f64) -> Vec<bool> {
    let scale = cover_scales(salt, n, centre, 0);
    let mut sorted = scale.clone();
    sorted.sort_by(f64::total_cmp);
    let target = ((frac * (n * n) as f64).round() as usize).clamp(1, n * n);
    let cut = sorted[target - 1];
    scale.iter().map(|&s| s <= cut).collect()
}

/// Hash index offset of landmass `m`'s ellipses: landmass 0 keeps today's.
const LANDMASS_HASH_STRIDE: u64 = 1000;

/// Every cell's cover scale of landmass `m`'s shape around `centre`: the
/// smallest scale at which one of its `SUPER_ELLIPSES` hashed ellipses
/// covers the cell's warped centre (`Ellipse::cover_scale`).
fn cover_scales(salt: u64, n: usize, centre: (f64, f64), m: u64) -> Vec<f64> {
    let side = n as f64;
    let r = |i: u64| f64::from(unit_f32(hash(salt, SALT_SUPER, 0, 0, i)));
    let shapes: Vec<Ellipse> = (0..SUPER_ELLIPSES)
        .map(|e| {
            let q = |i: u64| r(LANDMASS_HASH_STRIDE * m + 16 + 8 * e + i);
            let a = 1.0 + 2.0 * q(0);
            let b = 0.35 + 0.35 * q(1);
            let angle = std::f64::consts::PI * q(2);
            let along = std::f64::consts::TAU * q(3);
            // Offset below the minor axis keeps the supercontinent centre
            // inside every ellipse (`Ellipse::cover_scale`).
            let off = 0.9 * b * q(4);
            Ellipse {
                du: off * libm::cos(along),
                dv: off * libm::sin(along),
                a,
                b,
                ou: libm::cos(angle),
                ov: libm::sin(angle),
            }
        })
        .collect();
    let shape = (
        OUTLINE_WARP_PERIOD,
        OUTLINE_WARP_OCTAVES,
        OUTLINE_WARP_GAIN,
        OUTLINE_WARP_FRAC,
    );
    (0..n * n)
        .map(|c| {
            let (wx, wz) = warped(salt, n, c, (SALT_OUTLINE_U, SALT_OUTLINE_V), shape);
            let (dx, dz) = (
                wrap_offset(centre.0, wx, side),
                wrap_offset(centre.1, wz, side),
            );
            shapes
                .iter()
                .map(|e| e.cover_scale(dx, dz))
                .fold(f64::INFINITY, f64::min)
        })
        .collect()
}

/// Domain side, in coarse cells, at which the relict belt count is
/// `RELICT_BELTS`: the default width's. The count scales with the domain's
/// area (the belts' own size does not), never below one belt.
const RELICT_REFERENCE_CELLS: f64 = 1536.0;
/// Fewest and most inherited collision belts seeded in the supercontinent at
/// the reference width (RESEARCH Pattern 1 starting value). The history runs
/// 150 Myr from nothing, so without them no range older than the history
/// exists today; more belts raise the share of continental interior that
/// stands as an old range.
const RELICT_BELTS: (usize, usize) = (6, 10);
/// A belt's length in cells (about 740 to 1,840 km at 4.8 km). Longer belts
/// read as one range across a continent but are more likely to be cut by a
/// rift.
const RELICT_LENGTH_CELLS: (f64, f64) = (154.0, 384.0);
/// A belt's half-width in cells (40 to 100 km). The smoothstep profile
/// across it must stay wide: a narrow belt makes a crust step that shows as
/// a wall (RESEARCH Pitfall 1).
const RELICT_HALF_WIDTH_CELLS: (f64, f64) = (8.0, 21.0);
/// Crust thickness the belt adds at its crest (m, RESEARCH Pattern 1
/// starting value). `relax` decays about half of it over the history, so
/// 12 to 20 km at t0 leaves about 0.7 to 1.5 km of elevation today. Lower
/// values give lower old ranges and less risk to micro-rift breakup
/// (RESEARCH Pitfall 3).
const RELICT_EXCESS_M: (f64, f64) = (12_000.0, 20_000.0);
/// A belt's orogeny age before the history began (Myr), stored as
/// `orogeny_t = -age`. Older belts read as older to the relief's age
/// smoothing, which lowers and rounds them.
const RELICT_AGE_MYR: (f64, f64) = (250.0, 700.0);
/// Length of the seeded collision event, ending at the belt's age (Myr).
pub(super) const RELICT_SPAN_MYR: f64 = 50.0;
/// Share of a belt's length over which each end tapers to nothing, so a belt
/// dies out along strike instead of ending in a wall.
const RELICT_END_TAPER_FRAC: f64 = 0.2;
/// Heading change per cell walked is twice this many radians times a slow
/// noise value in [-1, 1]. RESEARCH Pattern 1 started at 0.15, which turns a
/// 250-cell belt through several radians (measured: net turns of 1 to 20
/// rad, loops and spirals); 0.015 gives net turns of a few tenths of a
/// radian to about one, long arcs like an old orogen. Higher values curl
/// belts harder.
const RELICT_CURL_RAD: f64 = 0.015;
/// Share of a belt's crest height that slow noise along the belt can take
/// away, so the crest rises and falls instead of staying level.
const RELICT_CREST_NOISE: f64 = 0.4;

/// One seeded relict belt.
pub(super) struct RelictBelt {
    /// Age of the belt's orogeny before the history began (Myr).
    pub(super) age_myr: f64,
}

/// The relict belts rasterised on the world grid (row-major, n x n).
pub(super) struct Relict {
    pub(super) belts: Vec<RelictBelt>,
    /// 0 for no belt, else the index in `belts` plus one.
    pub(super) belt: Vec<u16>,
    /// Crust thickness the belt adds (m); 0 where `belt` is 0.
    pub(super) excess_m: Vec<f64>,
    /// Axial strike of the belt at its nearest centre-line cell, in degrees
    /// [0, 180) from +x toward +z.
    pub(super) strike_deg: Vec<f64>,
    /// Distance from the centre line over the half-width: 0 on the centre
    /// line, 1 at the edge.
    pub(super) across: Vec<f64>,
}

/// Hashed relict belts on the supercontinent `land` (the world grid before
/// the rifts that split it). Each belt starts on a hashed land cell and
/// walks one cell per step along a heading that drifts with slow noise, so it
/// curves; the centre line is rasterised on the torus, and the belt's
/// excess falls from the crest over its half-width as a smoothstep, tapers
/// to nothing at both ends and varies slowly along strike. Where belts cross,
/// the larger excess wins, which keeps the field continuous.
fn relict_belts(salt: u64, n: usize, land: &[bool]) -> Relict {
    let side = n as f64;
    let cells = n * n;
    let draw = |i: u64| f64::from(unit_f32(hash(salt, SALT_RELICT, 0, 0, i)));
    let between = |(lo, hi): (f64, f64), u: f64| lo + (hi - lo) * u;
    let scale = side / RELICT_REFERENCE_CELLS;
    let wanted = count_in(draw(0), RELICT_BELTS) as f64 * scale * scale;
    let count = (wanted.round() as usize).max(1);
    let wrap = |v: f64| (v.floor() as i64).rem_euclid(n as i64) as usize;
    let mut out = Relict {
        belts: Vec::new(),
        belt: vec![0; cells],
        excess_m: vec![0.0; cells],
        strike_deg: vec![0.0; cells],
        across: vec![0.0; cells],
    };
    for k in 0..count as u64 {
        let base = 1 + 1000 * k;
        let length = between(RELICT_LENGTH_CELLS, draw(base)).round() as usize;
        let half = between(RELICT_HALF_WIDTH_CELLS, draw(base + 1));
        let crest_m = between(RELICT_EXCESS_M, draw(base + 2));
        let age_myr = between(RELICT_AGE_MYR, draw(base + 3));
        let mut heading = std::f64::consts::TAU * draw(base + 4);
        let start = (0..SEED_TRIES)
            .map(|t| ((draw(base + 10 + t) * cells as f64) as usize).min(cells - 1))
            .find(|&c| land[c]);
        let Some(start) = start else { continue };
        // Centre-line cells in walk order, each with its strike, arc
        // position and crest-noise factor; a cell walked twice keeps its
        // first.
        let mut mask = vec![false; cells];
        let mut line: Vec<(usize, f64, f64, f64)> = Vec::new();
        let (mut x, mut z) = ((start % n) as f64 + 0.5, (start / n) as f64 + 0.5);
        for step in 0..length {
            let c = wrap(z) * n + wrap(x);
            if !mask[c] {
                mask[c] = true;
                let strike = heading.to_degrees().rem_euclid(180.0);
                let strike = if strike >= 180.0 { 0.0 } else { strike };
                let at = (((c % n) as f64 + 0.5) / side, ((c / n) as f64 + 0.5) / side);
                let u = (0.5 + noise::periodic_fbm((salt, SALT_RELICT + 100 + k), 8, 2, 0.5, at))
                    .clamp(0.0, 1.0);
                line.push((c, strike, step as f64 / length as f64, u));
            }
            x += libm::cos(heading);
            z += libm::sin(heading);
            let at = ((x / side).rem_euclid(1.0), (z / side).rem_euclid(1.0));
            heading += 2.0
                * RELICT_CURL_RAD
                * noise::periodic_fbm((salt, SALT_RELICT + 1 + k), 16, 3, 0.5, at);
        }
        line.sort_by_key(|e| e.0);
        let (dist, nearest) = torus::feature_transform(&mask, n);
        drop(mask);
        let id = out.belts.len() as u16 + 1;
        for c in 0..cells {
            let d = dist[c];
            if d >= half {
                continue;
            }
            let Ok(at) = line.binary_search_by_key(&nearest[c], |e| e.0) else {
                continue;
            };
            let (_, strike, s, u) = line[at];
            let excess = crest_m
                * noise::smoothstep(1.0 - d / half)
                * noise::smoothstep(s.min(1.0 - s) / RELICT_END_TAPER_FRAC)
                * (1.0 - RELICT_CREST_NOISE * u);
            if excess > out.excess_m[c] {
                out.belt[c] = id;
                out.excess_m[c] = excess;
                out.strike_deg[c] = strike;
                out.across[c] = d / half;
            }
        }
        out.belts.push(RelictBelt { age_myr });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two or three landmasses stand apart and split the area exactly; one
    /// at the legacy share is today's supercontinent.
    #[test]
    fn several_landmasses_stand_apart_and_split_the_area_exactly() {
        let n = 160;
        let side = n as f64;
        let salt = 5;
        for k in 2..=3usize {
            let centres = landmass_centres((37.0, 151.0), side, k);
            assert_eq!(centres.len(), k);
            for a in 0..k {
                for b in a + 1..k {
                    let (dx, dz) = (
                        wrap_offset(centres[a].0, centres[b].0, side),
                        wrap_offset(centres[a].1, centres[b].1, side),
                    );
                    let d = (dx * dx + dz * dz).sqrt() / side;
                    assert!(d >= 0.515 - 1e-9, "{k} landmasses: {a}-{b} {d}");
                }
            }
            let frac = 0.4;
            let ids = landmass_ids(salt, n, &centres, frac);
            let total = (frac * (n * n) as f64).round() as usize;
            assert_eq!(ids.iter().filter(|&&id| id > 0).count(), total);
            assert_eq!(
                landmasses(salt, n, &centres, frac),
                ids.iter().map(|&id| id > 0).collect::<Vec<bool>>()
            );
            // Each landmass holds its exact share, and nearly all of it lies
            // nearer its own centre than any other.
            for m in 0..k {
                let want = total * (m + 1) / k - total * m / k;
                let cells: Vec<usize> = (0..n * n).filter(|&c| ids[c] == m as u8 + 1).collect();
                assert_eq!(cells.len(), want, "{k} landmasses: landmass {m}");
                let own = cells
                    .iter()
                    .filter(|&&c| {
                        let at = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
                        let d = |q: usize| {
                            let (dx, dz) = (
                                wrap_offset(centres[q].0, at.0, side),
                                wrap_offset(centres[q].1, at.1, side),
                            );
                            dx * dx + dz * dz
                        };
                        (0..k).all(|q| d(m) <= d(q))
                    })
                    .count();
                let share = own as f64 / want as f64;
                assert!(
                    share > 0.9,
                    "{k} landmasses: landmass {m} {share} near its centre"
                );
            }
        }
        let one = landmass_centres((37.0, 151.0), side, 1);
        assert_eq!(one, vec![(37.0, 151.0)]);
        let p = TectonicsParams::default();
        let smaller = HistoryParams {
            landmass: 0.4,
            landmasses: 2,
            ..HistoryParams::default()
        };
        let world = layout(salt, n, &p, &smaller);
        assert_eq!(world.centres.len(), 2);
        let land: usize = world
            .plates
            .iter()
            .map(|pl| pl.continental_cells().len())
            .sum();
        assert!(land as f64 <= 0.4 * (n * n) as f64, "land {land}");
    }

    #[test]
    fn relict_belts_are_smooth_repeatable_and_wrap() {
        let n = 256;
        let land = vec![true; n * n];
        let a = relict_belts(7, n, &land);
        let b = relict_belts(7, n, &land);
        assert_eq!(a.belt, b.belt);
        assert_eq!(a.excess_m, b.excess_m);
        assert_eq!(a.strike_deg, b.strike_deg);
        assert_eq!(a.across, b.across);
        assert!(!a.belts.is_empty(), "no belt seeded");
        for id in 1..=a.belts.len() as u16 {
            assert!(a.belt.contains(&id), "belt {id} has no cell");
        }
        for c in 0..n * n {
            let on = a.belt[c] != 0;
            assert_eq!(on, a.excess_m[c] > 0.0, "cell {c}");
            assert!((0.0..=RELICT_EXCESS_M.1).contains(&a.excess_m[c]));
            if on {
                assert!(
                    (0.0..180.0).contains(&a.strike_deg[c]),
                    "strike {}",
                    a.strike_deg[c]
                );
                assert!((0.0..=1.0).contains(&a.across[c]), "across {}", a.across[c]);
            }
        }
        // 0.9 km of crust per km over a 4.8 km cell (RESEARCH Pitfall 1).
        let step_max = 4_320.0;
        for c in 0..n * n {
            let (i, j) = (c % n, c / n);
            for nc in [j * n + (i + 1) % n, ((j + 1) % n) * n + i] {
                let d = (a.excess_m[c] - a.excess_m[nc]).abs();
                assert!(d <= step_max, "cells {c}, {nc}: {d} m");
            }
        }
    }

    #[test]
    fn attractors_gather_in_the_window_and_one_in_the_cropped_ocean() {
        let n = 160;
        let side = n as f64;
        let p = TectonicsParams::default();
        for salt in 0..24u64 {
            let (cx, cz) = planned_centre(salt, n);
            let world = layout(salt, n, &p, &HistoryParams::default());
            assert_eq!(world.window, (cx, cz));
            let last = world.attractors.len() - 1;
            assert!(last >= 1, "salt {salt}: no window attractor");
            for (k, &(ax, az)) in world.attractors.iter().enumerate() {
                let (shift, spread) = if k < last {
                    (0.0, ATTRACT_SPREAD_FRAC)
                } else {
                    (0.5 * side, ATTRACT_OUTSIDE_SPREAD_FRAC)
                };
                for (a, c) in [(ax, cx + shift), (az, cz + shift)] {
                    let d = wrap_offset(c, a, side).abs();
                    assert!(d <= spread * side + 1e-9, "salt {salt} attractor {k}: {d}");
                }
            }
        }
    }

    #[test]
    fn the_layout_seeds_plates_a_supercontinent_and_attractors() {
        let n = 160;
        let p = TectonicsParams::default();
        let world = layout(11, n, &p, &HistoryParams::default());
        assert!((WORLD_PLATES_MIN..=WORLD_PLATES_MAX).contains(&world.plates.len()));
        assert_eq!(world.centres, vec![world.centre]);
        assert!((2..=ATTRACTORS_MAX as usize + 1).contains(&world.attractors.len()));
        let land: usize = world
            .plates
            .iter()
            .map(|pl| pl.continental_cells().len())
            .sum();
        // The supercontinent's area less its opening rifts, which take about
        // half of it on this 160-cell domain (pieces about ten cells across,
        // rifts at least two cells each side).
        let frac = land as f64 / (n * n) as f64;
        assert!(
            frac <= SUPERCONTINENT_AREA_FRAC && frac > 0.3 * SUPERCONTINENT_AREA_FRAC,
            "land {frac}"
        );
        // The supercontinent is shared by several plates, so dispersal splits it.
        let carriers = world.plates.iter().filter(|pl| pl.continental).count();
        assert!(carriers >= 2, "{carriers} continental plates");
        let again = layout(11, n, &p, &HistoryParams::default());
        for (a, b) in world.plates.iter().zip(&again.plates) {
            assert_eq!(a.continental_cells(), b.continental_cells());
        }
    }

    /// Plan 02.6-10, option (a): `history.dispersal.pieces` scales the count
    /// of continental plates; 1 is today's range itself, and a layout with
    /// fewer pieces is as deterministic as today's.
    #[test]
    fn fewer_pieces_seed_fewer_continental_plates() {
        assert_eq!(land_plates(1.0), LAND_PLATES);
        assert_eq!(land_plates(0.5), (21, 30));
        assert_eq!(land_plates(0.3), (13, 18));
        let n = 160;
        let p = TectonicsParams::default();
        let carriers = |h: &HistoryParams| {
            layout(11, n, &p, h)
                .plates
                .iter()
                .filter(|pl| pl.continental)
                .count()
        };
        let half = HistoryParams {
            pieces: 0.5,
            ..HistoryParams::default()
        };
        let (today, fewer) = (carriers(&HistoryParams::default()), carriers(&half));
        assert!(fewer < today, "{fewer} against {today}");
        let (a, b) = (layout(11, n, &p, &half), layout(11, n, &p, &half));
        assert_eq!(a.plates.len(), b.plates.len());
        for (x, y) in a.plates.iter().zip(&b.plates) {
            assert_eq!(x.continental_cells(), y.continental_cells());
        }
    }
}
