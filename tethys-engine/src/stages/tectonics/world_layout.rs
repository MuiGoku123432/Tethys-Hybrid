//! The finite world's starting layout on the wrapped domain: one seeded
//! supercontinent, 10 to 20 plates seeded across the whole domain, and one to
//! three attractor points the continents converge on after they disperse. Every
//! draw is keyed by the world salt, and every field tiles the torus, so the
//! layout has no seam.

use super::TectonicsParams;
use super::history::{CONTINENTAL, CONTINENTAL_AGE_MYR, OCEANIC};
use super::plates::{Cell, Plate};
use crate::hash::{hash, unit_f32};
use crate::noise;
use crate::torus::{self, wrap_offset};
use crate::world::cut::planned_centre;

const SALT_PLATES: u64 = 0x5750_4c54; // "WPLT"
const SALT_SUPER: u64 = 0x5753_5550; // "WSUP"
const SALT_ATTRACT: u64 = 0x5741_5454; // "WATT"
const SALT_CYCLE: u64 = 0x5743_5943; // "WCYC"
const SALT_OUTLINE_U: u64 = 0x574f_5755; // "WOWU"
const SALT_OUTLINE_V: u64 = 0x574f_5756; // "WOWV"
const SALT_BOUNDARY_U: u64 = 0x5742_5755; // "WBWU"
const SALT_BOUNDARY_V: u64 = 0x5742_5756; // "WBWV"

/// Fewest and most plates the world starts with.
pub const WORLD_PLATES_MIN: usize = 10;
pub const WORLD_PLATES_MAX: usize = 20;
/// Plate seeds keep at least this fraction of the mean seed spacing apart,
/// tried up to `SEED_TRIES` times each.
const SEED_SPACING: f64 = 0.6;
const SEED_TRIES: u64 = 64;
/// The supercontinent covers this fraction of the domain.
pub(super) const SUPERCONTINENT_AREA_FRAC: f64 = 0.30;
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
const BOUNDARY_WARP_PERIOD: i64 = 4;
const BOUNDARY_WARP_OCTAVES: u32 = 7;
const BOUNDARY_WARP_GAIN: f64 = 0.65;
const BOUNDARY_WARP_FRAC: f64 = 0.12;
/// Share of the history spent dispersing, hashed in this range; the rest
/// converges. Where the present day falls in the cycle follows from it.
const DISPERSAL_FRAC: (f64, f64) = (0.3, 0.55);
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
    /// Each plate's speed as a fraction of `speed_max_mm_yr`, kept for the
    /// whole history: 0.3 to 1, most plates fast.
    pub(super) speed: Vec<f64>,
    /// Share of the history spent dispersing.
    pub(super) dispersal_frac: f64,
}

/// The starting layout of the world keyed by `salt` on the n x n torus.
pub(super) fn layout(salt: u64, n: usize, p: &TectonicsParams) -> WorldLayout {
    let side = n as f64;
    let r = |key: u64, i: u64| f64::from(unit_f32(hash(salt, key, 0, 0, i)));
    let centre = (side * r(SALT_SUPER, 0), side * r(SALT_SUPER, 1));
    let land = supercontinent(salt, n, centre);
    let seeds = plate_seeds(salt, side);
    let mut owner = plate_owners(salt, n, &seeds);
    join_exclaves(&land, &mut owner, n, seeds.len());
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
    let (lo, hi) = DISPERSAL_FRAC;
    WorldLayout {
        plates,
        attractors,
        window,
        speed,
        dispersal_frac: lo + (hi - lo) * r(SALT_CYCLE, 0),
    }
}

/// One plate seed (coarse cells) and the age of its initial ocean floor (Myr).
struct Seed {
    x: f64,
    z: f64,
    ocean_age: f64,
}

/// Plate count hashed in `WORLD_PLATES_MIN..=WORLD_PLATES_MAX`, then hashed
/// seeds anywhere on the torus, each at least `SEED_SPACING` of the mean
/// spacing from the seeds before it (the first of `SEED_TRIES` hashed points
/// that is, or the last tried). Free placement, unlike a grid, gives plate
/// boundaries, and so rift lines, at every angle.
fn plate_seeds(salt: u64, side: f64) -> Vec<Seed> {
    let r = |i: u64| f64::from(unit_f32(hash(salt, SALT_PLATES, 0, 0, i)));
    let span = WORLD_PLATES_MAX - WORLD_PLATES_MIN + 1;
    let count = WORLD_PLATES_MIN + ((r(0) * span as f64) as usize).min(span - 1);
    let min_gap = SEED_SPACING * side / (count as f64).sqrt();
    let mut seeds: Vec<Seed> = Vec::with_capacity(count);
    for rank in 0..count as u64 {
        let mut at = (0.0, 0.0);
        for t in 0..SEED_TRIES {
            let base = 1 + 4 * (rank * SEED_TRIES + t);
            at = (side * r(base), side * r(base + 1));
            let clear = seeds.iter().all(|s| {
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
            ocean_age: 20.0 + 130.0 * r(100_000 + rank),
        });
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

/// The supercontinent mask: a union of `SUPER_ELLIPSES` hashed ellipses
/// around `centre`, evaluated at each cell's warped centre, at the scale that
/// covers `SUPERCONTINENT_AREA_FRAC` of the domain (cells whose cover scale
/// is at most the target cell's are land, so ties all fall on the same side).
fn supercontinent(salt: u64, n: usize, centre: (f64, f64)) -> Vec<bool> {
    let side = n as f64;
    let r = |i: u64| f64::from(unit_f32(hash(salt, SALT_SUPER, 0, 0, i)));
    let shapes: Vec<Ellipse> = (0..SUPER_ELLIPSES)
        .map(|e| {
            let q = |i: u64| r(16 + 8 * e + i);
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
    let scale: Vec<f64> = (0..n * n)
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
        .collect();
    let mut sorted = scale.clone();
    sorted.sort_by(f64::total_cmp);
    let target = ((SUPERCONTINENT_AREA_FRAC * (n * n) as f64).round() as usize).clamp(1, n * n);
    let cut = sorted[target - 1];
    scale.iter().map(|&s| s <= cut).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attractors_gather_in_the_window_and_one_in_the_cropped_ocean() {
        let n = 160;
        let side = n as f64;
        let p = TectonicsParams::default();
        for salt in 0..24u64 {
            let (cx, cz) = planned_centre(salt, n);
            let world = layout(salt, n, &p);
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
        let world = layout(11, n, &p);
        assert!((WORLD_PLATES_MIN..=WORLD_PLATES_MAX).contains(&world.plates.len()));
        assert!((2..=ATTRACTORS_MAX as usize + 1).contains(&world.attractors.len()));
        let land: usize = world
            .plates
            .iter()
            .map(|pl| pl.continental_cells().len())
            .sum();
        let frac = land as f64 / (n * n) as f64;
        assert!(
            (frac - SUPERCONTINENT_AREA_FRAC).abs() < 0.01,
            "land {frac}"
        );
        // The supercontinent is shared by several plates, so dispersal splits it.
        let carriers = world.plates.iter().filter(|pl| pl.continental).count();
        assert!(carriers >= 2, "{carriers} continental plates");
        let again = layout(11, n, &p);
        for (a, b) in world.plates.iter().zip(&again.plates) {
            assert_eq!(a.continental_cells(), b.continental_cells());
        }
    }
}
