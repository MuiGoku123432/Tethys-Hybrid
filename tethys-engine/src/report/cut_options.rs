//! Alternative cuts of a finished world history (phase 02.6, analysis only):
//! where the playable square could go so that no continent is sliced by its
//! border. Nothing here is used by world creation; `world::cut` stays the
//! cut.
//!
//! A continent (a 4-connected piece of the caller's land mask of at least
//! `CONTINENT_KM2` on the wrapped coarse grid; since DEC-P25-07 the report
//! passes land above sea level, so a shelf or a crust link under water does
//! not join two landmasses) is sliced by a window when it has a cell in the
//! window but is not wholly inside the window's inner square (inside the
//! border band): the band's taper drowns what it meets, so a continent that
//! reaches the band loses a coast to the cut.

use crate::torus::wrap_offset;

use super::breathe::continents;

/// The candidate windows' offsets step by this many cells.
pub const SEARCH_STEP_CELLS: usize = 8;
/// The candidate windows' sides grow by this many cells.
pub const SIZE_STEP_CELLS: usize = 32;
/// The land band (DEC-P22-06) option (d) aims for first, as a share of the
/// window.
pub const LAND_BAND: (f64, f64) = (0.25, 0.35);

/// One window and what it does to the land.
#[derive(Debug, Clone, PartialEq)]
pub struct CutOption {
    /// Domain cell of its north-west cell, and its side in cells.
    pub offset: (usize, usize),
    pub side: usize,
    /// Continents with a cell in the window that are not wholly inside its
    /// inner square; and continents drowned whole by option (c).
    pub sliced: usize,
    pub drowned: usize,
    /// Whole area of the sliced continents, km2.
    pub sliced_km2: f64,
    /// Share of the window that is land (of the mask) and stays land: inside
    /// the inner square and not drowned.
    pub land_share: f64,
    /// Share of the window's land (of the mask) that is lost: in the band, or
    /// on a drowned continent.
    pub submerged_share: f64,
    /// Middle and rim land shares of the window (middle = central square of
    /// half its area) with the drowned land removed.
    pub middle: f64,
    pub rim: f64,
    /// The rule that picked the window (for the read-out).
    pub note: String,
}

impl CutOption {
    /// Middle over rim (infinite without rim land).
    pub fn ratio(&self) -> f64 {
        if self.rim > 0.0 {
            self.middle / self.rim
        } else {
            f64::INFINITY
        }
    }
}

/// Exact counts over wrapped rectangles of an `n` x `n` grid: a summed-area
/// table over the grid tiled to `2 n` a side.
pub(crate) struct Sums {
    n: usize,
    table: Vec<u32>,
}

impl Sums {
    pub(crate) fn new(values: &[u32], n: usize) -> Sums {
        let side = 2 * n + 1;
        let mut table = vec![0u32; side * side];
        for z in 0..2 * n {
            let mut row = 0u32;
            for x in 0..2 * n {
                row += values[(z % n) * n + x % n];
                table[(z + 1) * side + x + 1] = table[z * side + x + 1] + row;
            }
        }
        Sums { n, table }
    }

    /// Sum over the `w` x `h` rectangle (w, h at most n) whose north-west
    /// cell is (x, z), wrapped.
    pub(crate) fn rect(&self, x: usize, z: usize, w: usize, h: usize) -> u32 {
        let side = 2 * self.n + 1;
        let (x, z) = (x % self.n, z % self.n);
        let at = |i: usize, j: usize| self.table[j * side + i];
        at(x + w, z + h) + at(x, z) - at(x + w, z) - at(x, z + h)
    }
}

/// The smallest wrapped arc (start, length) of an `n`-cell circle holding
/// every occupied position.
pub(crate) fn covering_arc(occupied: &[bool]) -> (usize, usize) {
    let n = occupied.len();
    if occupied.iter().all(|&o| o) {
        return (0, n);
    }
    // The longest circular run of empty positions; the arc is the rest.
    let (mut best_len, mut best_end) = (0usize, 0usize);
    let start = occupied.iter().position(|&o| o).unwrap_or(0);
    let mut run = 0usize;
    for k in 1..=n {
        let i = (start + k) % n;
        if occupied[i] {
            if run > best_len {
                (best_len, best_end) = (run, i);
            }
            run = 0;
        } else {
            run += 1;
        }
    }
    (best_end, n - best_len)
}

/// Whether arc `(a, len)` lies inside `[from, from + span)` on the circle of
/// `n`.
pub(crate) fn arc_inside((a, len): (usize, usize), from: usize, span: usize, n: usize) -> bool {
    len <= span && (a + n - from % n) % n + len <= span
}

/// The window geometry and the land, prepared for counting.
pub(crate) struct Field {
    n: usize,
    band: usize,
    land: Sums,
    /// Per continent: its covering arcs on x and z, its cells, and a table
    /// of its cells per `block` x `block` block (exact for rectangles on the
    /// block lines).
    arcs: Vec<((usize, usize), (usize, usize))>,
    pub(crate) cells: Vec<Vec<usize>>,
    blocks: Vec<Sums>,
    block: usize,
    cell_km2: f64,
}

impl Field {
    pub(crate) fn new(land: &[bool], n: usize, cell_km: f64, band: usize) -> Field {
        let found = continents(land, n, cell_km);
        let count = found.area_km2.len();
        let block = if n.is_multiple_of(SEARCH_STEP_CELLS) {
            SEARCH_STEP_CELLS
        } else {
            1
        };
        let nb = n / block;
        let mut xs = vec![vec![false; n]; count];
        let mut zs = vec![vec![false; n]; count];
        let mut cells = vec![Vec::new(); count];
        let mut per = vec![vec![0u32; nb * nb]; count];
        for (c, &id) in found.id.iter().enumerate() {
            if id != u32::MAX {
                let k = id as usize;
                let (x, z) = (c % n, c / n);
                xs[k][x] = true;
                zs[k][z] = true;
                cells[k].push(c);
                per[k][(z / block) * nb + x / block] += 1;
            }
        }
        let ones: Vec<u32> = land.iter().map(|&l| u32::from(l)).collect();
        Field {
            n,
            band,
            land: Sums::new(&ones, n),
            arcs: xs
                .iter()
                .zip(&zs)
                .map(|(x, z)| (covering_arc(x), covering_arc(z)))
                .collect(),
            cells,
            blocks: per.iter().map(|v| Sums::new(v, nb)).collect(),
            block,
            cell_km2: cell_km * cell_km,
        }
    }

    /// Cells of continent `k` in the `w` x `h` wrapped rectangle at (x, z):
    /// from the block table when the rectangle lies on block lines, else
    /// counted cell by cell.
    pub(crate) fn count(&self, k: usize, (x, z): (usize, usize), w: usize, h: usize) -> u32 {
        let b = self.block;
        if [x, z, w, h].iter().all(|v| v.is_multiple_of(b)) {
            return self.blocks[k].rect(x / b, z / b, w / b, h / b);
        }
        let n = self.n;
        let rel = |v: usize, o: usize| (v + n - o % n) % n;
        self.cells[k]
            .iter()
            .filter(|&&c| rel(c % n, x) < w && rel(c / n, z) < h)
            .count() as u32
    }

    /// Per continent: wholly inside the inner square, wholly outside the
    /// window, or sliced.
    pub(crate) fn placement(&self, (ox, oz): (usize, usize), side: usize) -> Vec<Place> {
        let inner = side.saturating_sub(2 * self.band);
        (0..self.cells.len())
            .map(|k| {
                let (ax, az) = self.arcs[k];
                let (fx, fz) = (ox + self.band, oz + self.band);
                if arc_inside(ax, fx, inner, self.n) && arc_inside(az, fz, inner, self.n) {
                    Place::Inside
                } else if self.count(k, (ox, oz), side, side) == 0 {
                    Place::Outside
                } else {
                    Place::Sliced
                }
            })
            .collect()
    }

    /// Cells of the continents `places` marks sliced.
    pub(crate) fn sliced_cells(&self, places: &[Place]) -> usize {
        places
            .iter()
            .zip(&self.cells)
            .filter(|&(&p, _)| p == Place::Sliced)
            .map(|(_, c)| c.len())
            .sum()
    }

    /// Measures the window, drowning the continents `drown` marks.
    pub(crate) fn measure(
        &self,
        offset: (usize, usize),
        side: usize,
        drown: &[bool],
        note: String,
    ) -> CutOption {
        let (ox, oz) = offset;
        let b = self.band;
        let inner = side.saturating_sub(2 * b);
        let window_land = self.land.rect(ox, oz, side, side);
        let inner_land = self.land.rect(ox + b, oz + b, inner, inner);
        // Land of drowned continents inside the inner square.
        let drowned_inner: u32 = drown
            .iter()
            .enumerate()
            .filter(|&(_, &d)| d)
            .map(|(k, _)| self.count(k, (ox + b, oz + b), inner, inner))
            .sum();
        let kept = inner_land - drowned_inner;
        let cells = (side * side) as f64;
        // Middle square of half the window's area, centred.
        let mid = ((side as f64) / std::f64::consts::SQRT_2).round() as usize;
        let mo = (side - mid) / 2;
        let mut middle_land = self.land.rect(ox + mo, oz + mo, mid, mid);
        for (k, _) in drown.iter().enumerate().filter(|&(_, &d)| d) {
            middle_land -= self.count(k, (ox + mo, oz + mo), mid, mid);
        }
        // The rim keeps only what stays land: the band drowns.
        let rim_kept = kept - middle_land.min(kept);
        let rim_cells = cells - (mid * mid) as f64;
        let places = self.placement(offset, side);
        let sliced_cells = self.sliced_cells(&places);
        CutOption {
            offset,
            side,
            sliced: places.iter().filter(|&&p| p == Place::Sliced).count(),
            drowned: drown.iter().filter(|&&d| d).count(),
            sliced_km2: sliced_cells as f64 * self.cell_km2,
            land_share: f64::from(kept) / cells,
            submerged_share: if window_land > 0 {
                f64::from(window_land - inner_land + drowned_inner) / f64::from(window_land)
            } else {
                0.0
            },
            middle: f64::from(middle_land) / (mid * mid).max(1) as f64,
            rim: f64::from(rim_kept) / rim_cells.max(1.0),
            note,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Inside,
    Outside,
    Sliced,
}

/// The four cuts of the read-out on the continental `land` of the `n` x `n`
/// domain of `cell_km` cells, for a playable square of `side` cells today at
/// `today` with a border band of `band` cells. The candidate windows are
/// every side from `side` up to the domain in `SIZE_STEP_CELLS` steps at
/// every offset in `SEARCH_STEP_CELLS` steps.
///
/// - (a) today's window;
/// - (b) straddling continents kept wholly in: the candidate that slices the
///   least land (none when any candidate slices nothing), the
///   smallest such, nearest today's centre;
/// - (c) straddling continents kept wholly out: today's window with every
///   sliced continent drowned;
/// - (d) a spread term: among the candidates that slice no more land
///   than (b), the one with the least middle/rim ratio and a land share
///   in `LAND_BAND`, else with at least today's land share, else any.
pub fn cut_options(
    land: &[bool],
    n: usize,
    cell_km: f64,
    (today, side, band): ((usize, usize), usize, usize),
) -> [CutOption; 4] {
    let field = Field::new(land, n, cell_km, band);
    let none = vec![false; field.cells.len()];
    let a = field.measure(today, side, &none, "today's cut".to_owned());
    let sliced: Vec<bool> = field
        .placement(today, side)
        .iter()
        .map(|&p| p == Place::Sliced)
        .collect();
    let c = field.measure(
        today,
        side,
        &sliced,
        "today's window, sliced continents drowned".to_owned(),
    );
    let half = |s: usize| 0.5 * s as f64;
    let centre_of = |o: (usize, usize), s: usize| (o.0 as f64 + half(s), o.1 as f64 + half(s));
    let today_centre = centre_of(today, side);
    // Every candidate with the continental cells it slices.
    let mut candidates: Vec<((usize, usize), usize, usize)> = Vec::new();
    let mut size = side;
    while size <= n {
        for oz in (0..n).step_by(SEARCH_STEP_CELLS) {
            for ox in (0..n).step_by(SEARCH_STEP_CELLS) {
                let places = field.placement((ox, oz), size);
                candidates.push(((ox, oz), size, field.sliced_cells(&places)));
            }
        }
        size += SIZE_STEP_CELLS;
    }
    let least = candidates.iter().map(|c| c.2).min().unwrap_or(0);
    let distance = |o: (usize, usize), s: usize| {
        let (x, z) = centre_of(o, s);
        let (dx, dz) = (
            wrap_offset(today_centre.0, x, n as f64),
            wrap_offset(today_centre.1, z, n as f64),
        );
        libm::hypot(dx, dz)
    };
    let (bs, bd, bo) = candidates
        .iter()
        .filter(|c| c.2 == least)
        .map(|&(o, s, _)| (s, distance(o, s), o))
        .min_by(|p, q| {
            p.0.cmp(&q.0)
                .then(p.1.total_cmp(&q.1))
                .then((p.2.1, p.2.0).cmp(&(q.2.1, q.2.0)))
        })
        .unwrap_or((side, 0.0, today));
    let b = field.measure(
        bo,
        bs,
        &none,
        format!(
            "smallest window slicing the least land ({:.0} km2{}), {} of {} cells \
             a side, centre {:.0} km from today's",
            least as f64 * cell_km * cell_km,
            if least == 0 { ", none sliced" } else { "" },
            bs,
            side,
            bd * cell_km
        ),
    );
    let measured: Vec<CutOption> = candidates
        .iter()
        .filter(|c| c.2 <= least)
        .map(|&(o, s, _)| field.measure(o, s, &none, String::new()))
        .collect();
    let pick = |ok: &dyn Fn(&CutOption) -> bool| {
        measured
            .iter()
            .filter(|o| ok(o))
            .min_by(|p, q| {
                p.ratio()
                    .total_cmp(&q.ratio())
                    .then(p.side.cmp(&q.side))
                    .then((p.offset.1, p.offset.0).cmp(&(q.offset.1, q.offset.0)))
            })
            .cloned()
    };
    let scope = format!(
        "the windows slicing at most {:.0} km2",
        least as f64 * cell_km * cell_km
    );
    let d = pick(&|o| (LAND_BAND.0..=LAND_BAND.1).contains(&o.land_share))
        .map(|mut o| {
            o.note = format!(
                "least middle/rim of {scope} with land {:.0}-{:.0} %",
                100.0 * LAND_BAND.0,
                100.0 * LAND_BAND.1
            );
            o
        })
        .or_else(|| {
            pick(&|o| o.land_share >= a.land_share).map(|mut o| {
                o.note = format!(
                    "least middle/rim of {scope} with land at least today's {:.1} % (none in \
                     {:.0}-{:.0} %)",
                    100.0 * a.land_share,
                    100.0 * LAND_BAND.0,
                    100.0 * LAND_BAND.1
                );
                o
            })
        })
        .or_else(|| {
            pick(&|_| true).map(|mut o| {
                o.note = format!(
                    "least middle/rim of {scope} (none with land at least today's {:.1} %)",
                    100.0 * a.land_share
                );
                o
            })
        })
        .unwrap_or_else(|| b.clone());
    [a, b, c, d]
}

/// Whether domain cell `c` lies in the window at `offset` of `side` cells,
/// and whether in its band of `band` cells.
pub fn in_window(
    c: usize,
    n: usize,
    offset: (usize, usize),
    side: usize,
    band: usize,
) -> (bool, bool) {
    let rel = |v: usize, o: usize| (v + n - o % n) % n;
    let (x, z) = (rel(c % n, offset.0), rel(c / n, offset.1));
    let inside = x < side && z < side;
    let in_band = inside && (x < band || z < band || x >= side - band || z >= side - band);
    (inside, in_band)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL_KM: f64 = 10.0;

    fn mask(n: usize, rects: &[(usize, usize, usize, usize)]) -> Vec<bool> {
        let mut land = vec![false; n * n];
        for &(x0, z0, x1, z1) in rects {
            for z in z0..z1 {
                for x in x0..x1 {
                    land[(z % n) * n + x % n] = true;
                }
            }
        }
        land
    }

    #[test]
    fn covering_arcs_wrap() {
        let mut o = vec![false; 10];
        o[8] = true;
        o[9] = true;
        o[1] = true;
        assert_eq!(covering_arc(&o), (8, 4));
        assert!(arc_inside((8, 4), 7, 6, 10));
        assert!(!arc_inside((8, 4), 9, 6, 10));
        assert_eq!(covering_arc(&[true; 4]), (0, 4));
    }

    #[test]
    fn a_continent_across_the_border_is_sliced_and_options_avoid_it() {
        let n = 128;
        // Window of 64 cells at (0, 0), band 4. One continent wholly inside,
        // one across the east edge.
        let land = mask(n, &[(20, 20, 40, 40), (55, 20, 75, 40)]);
        let [a, b, c, d] = cut_options(&land, n, CELL_KM, ((0, 0), 64, 4));
        assert_eq!(a.sliced, 1);
        assert_eq!(a.sliced_km2, 400.0 * CELL_KM * CELL_KM);
        assert_eq!(c.drowned, 1);
        assert!(c.land_share < a.land_share);
        assert_eq!((b.sliced, b.side), (0, 64));
        assert_eq!(d.sliced, 0);
    }
}
