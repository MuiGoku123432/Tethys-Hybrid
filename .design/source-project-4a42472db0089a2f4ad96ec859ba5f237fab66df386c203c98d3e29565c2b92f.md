//! Rigid plates with their own padded local rasters (RESEARCH Pattern 2). A plate
//! never resamples its crust: it moves as a rigid body (rotation `theta` about its
//! pivot, then translation), and the global composite is rebuilt every step by
//! gathering each global cell from every plate (Pitfall 1). Gaps become new
//! oceanic crust and overlaps consume crust by rule. Coordinates are coarse cells;
//! velocities are nominal mm/yr (km/Myr) and rotation rates rad/Myr.

use super::contact::Overlap;
use super::history::{CONTINENTAL, OCEANIC};
use super::rules;
use crate::torus;

/// Thickening cap for every rule (Tibet, the thickest crust today, is 60-75 km;
/// findings section 2, continent-continent collision).
pub(super) const MAX_THICKNESS_M: f64 = 75_000.0;
/// `Composite::local` value of a global cell with no local cell (cannot happen
/// while recentring keeps the domain preimage inside the raster).
pub(super) const NO_CELL: usize = usize::MAX;
/// A gap is written into the plate with the nearest owned local cell within this
/// many local cells.
const GAP_SEARCH_CELLS: i64 = 2;
/// Largest enclosed oceanic patch that `heal_sutures` closes, as a fraction of
/// the domain's cells (at least `MIN_SUTURE_HOLE_CELLS`). It covers the remnant
/// basin a closing ocean leaves between two sutured continents; a larger
/// enclosed sea stays oceanic and `crust` explains or raises it.
const MAX_SUTURE_HOLE_FRAC: f64 = 0.02;
const MIN_SUTURE_HOLE_CELLS: usize = 12;
/// Age at which a one-cell oceanic channel between continental crust is closed
/// by `heal_sutures`.
const SUTURE_CHANNEL_AGE_MYR: f64 = 30.0;
/// Largest enclosed oceanic patch that `heal_sutures` closes on the world
/// path, in km²: an absolute area, so a remnant basin heals while an inland
/// sea of 100,000 km² stays open whatever the world's size.
const MAX_SUTURE_HOLE_KM2: f64 = 20_000.0;
/// A raster is recentred when the domain preimage comes this close to its edge.
const RECENTRE_MARGIN_CELLS: f64 = 2.0;
/// Free cells a world plate's raster keeps around its owned cells: more than a
/// gap search plus one step's travel, so every gap fill lands inside the
/// raster. It is refitted to twice this when the owned cells come within it or
/// leave more than three times it.
pub(super) const GROW_MARGIN_CELLS: usize = 4;
/// Displacement fractions tried, in order, when a move would put continental crust
/// inside the edge band.
const WALL_SCALES: [f64; 4] = [1.0, 0.5, 0.25, 0.0];

/// A plate's wall-rule inputs at one step (`Plate::wall_probe`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct WallProbe {
    pub(super) continental: usize,
    pub(super) edge_cells: usize,
    pub(super) owned: usize,
    pub(super) on_other_now: usize,
    pub(super) on_other_next: usize,
}

/// A plate's crust in its own body frame: a `w` x `h` raster, row-major. Local
/// cell (li, lj) has its centre at body coordinates (li + ox + 0.5, lj + oz +
/// 0.5).
pub(super) struct Local {
    w: usize,
    h: usize,
    ox: i64,
    oz: i64,
    pub(super) owned: Vec<bool>,
    pub(super) crust_type: Vec<u8>,
    pub(super) thickness: Vec<f64>,
    /// Formation time in history Myr (negative for crust older than the history),
    /// so a cell's age is `t - birth` and needs no per-step update.
    pub(super) birth: Vec<f64>,
    /// Geological memory (D-02): the event id (0 none; at most 255 per tile,
    /// wider on the world) that last thickened, created or thinned the cell,
    /// its orogeny code (`EventKind::code`) and the history time of that touch
    /// in Myr. New crust has zeros.
    pub(super) event: Vec<u16>,
    pub(super) orogeny: Vec<u8>,
    pub(super) orogeny_t: Vec<f64>,
    /// History time in Myr of the last step in which a rule that records
    /// deformation without restamping (a retro-arc wedge on arc, collision or
    /// terrane crust, an arc on active collision or terrane crust) added
    /// thickness, so `relax` leaves that gain for the step; 0 for none.
    pub(super) deform_t: Vec<f64>,
    /// Accumulated horizontal strain (shortening positive, extension negative).
    pub(super) strain: Vec<f64>,
    /// Axial strike of the last orogeny in degrees [0, 180), in the body frame,
    /// so it turns with the plate.
    pub(super) fold: Vec<f64>,
    /// Upper-plate shortening accumulated behind subduction margins (km,
    /// KTD9): it sets the width of the advancing fold-thrust wedge.
    pub(super) shortening_km: Vec<f64>,
    /// Sediment cover above a nominal detachment (m, KTD13): it grows on
    /// stable platform and in basins and thins in eroding orogens.
    pub(super) cover: Vec<f64>,
    /// Position across its collision belt at the last collision stamp
    /// (KTD16): the distance from the suture over the stamping front's
    /// stamped extent on the cell's plate that step, 0 at the suture and 1 at
    /// the outermost cell the front stamped.
    pub(super) belt_pos: Vec<f64>,
    /// How full the cell's collision crust was at its last collision stamp
    /// (KTD16): excess thickness over the local collision ceiling's excess,
    /// in 0..=1.
    pub(super) belt_fill: Vec<f64>,
    /// Overlap thickening this cell received from consumed crust within
    /// `contact::NEAR_CONTACT_KM` of it, and from farther (metres, before any
    /// relaxation): a measurement of where the proportional contact rule's
    /// thickening lands (plan 02.6-04); always 0 under the legacy rule and on
    /// the per-tile path.
    pub(super) placed_near: Vec<f64>,
    pub(super) placed_far: Vec<f64>,
    /// Crust returned to the mantle under `history.overlap = stiff` that
    /// still fills the belt in the contact factor's room term (metres; it
    /// adds no thickness and no height): 0 under every other setting.
    pub(super) fill: Vec<f64>,
    /// The plate whose consumed crust placed most of this cell's overlap
    /// thickening (`contact::NO_SOURCE` for none) and the weight of that
    /// majority vote (metres): a measurement for plan 02.6-05's coast belts.
    pub(super) placed_src: Vec<u16>,
    pub(super) placed_src_w: Vec<f32>,
}

impl Local {
    /// A raster of `w` x `h` unowned cells with origin (ox, oz).
    fn empty(w: usize, h: usize, ox: i64, oz: i64) -> Local {
        let len = w * h;
        Local {
            w,
            h,
            ox,
            oz,
            owned: vec![false; len],
            crust_type: vec![OCEANIC; len],
            thickness: vec![0.0; len],
            birth: vec![0.0; len],
            event: vec![0; len],
            orogeny: vec![0; len],
            orogeny_t: vec![0.0; len],
            deform_t: vec![0.0; len],
            strain: vec![0.0; len],
            fold: vec![0.0; len],
            shortening_km: vec![0.0; len],
            cover: vec![0.0; len],
            belt_pos: vec![0.0; len],
            belt_fill: vec![0.0; len],
            placed_near: vec![0.0; len],
            placed_far: vec![0.0; len],
            fill: vec![0.0; len],
            placed_src: vec![super::contact::NO_SOURCE; len],
            placed_src_w: vec![0.0; len],
        }
    }

    /// Copies cell `s` of `src`, ownership, crust and memory, into cell `l`.
    fn copy_cell(&mut self, l: usize, src: &Local, s: usize) {
        self.owned[l] = src.owned[s];
        self.crust_type[l] = src.crust_type[s];
        self.thickness[l] = src.thickness[s];
        self.birth[l] = src.birth[s];
        self.event[l] = src.event[s];
        self.orogeny[l] = src.orogeny[s];
        self.orogeny_t[l] = src.orogeny_t[s];
        self.deform_t[l] = src.deform_t[s];
        self.strain[l] = src.strain[s];
        self.fold[l] = src.fold[s];
        self.shortening_km[l] = src.shortening_km[s];
        self.cover[l] = src.cover[s];
        self.belt_pos[l] = src.belt_pos[s];
        self.belt_fill[l] = src.belt_fill[s];
        self.placed_near[l] = src.placed_near[s];
        self.placed_far[l] = src.placed_far[s];
        self.fill[l] = src.fill[s];
        self.placed_src[l] = src.placed_src[s];
        self.placed_src_w[l] = src.placed_src_w[s];
    }

    /// For an unowned cell `l` lying between two owned cells across it (W and
    /// E, or N and S), with every owned 4-neighbour oceanic: the mean
    /// formation time of its owned 4-neighbours (W, E, N, S order). Such a
    /// cell is a hole in the plate's ocean floor, not its edge: a rotated
    /// raster sampled on the world grid skips cells, along lines, and crust
    /// written at grid points leaves them unowned inside the floor.
    fn ocean_hole(&self, l: usize) -> Option<f64> {
        if self.owned[l] {
            return None;
        }
        let (i, j) = (l % self.w, l / self.w);
        let neighbours = [
            (i > 0).then(|| l - 1),
            (i + 1 < self.w).then(|| l + 1),
            (j > 0).then(|| l - self.w),
            (j + 1 < self.h).then(|| l + self.w),
        ];
        let owned = neighbours.map(|k| k.filter(|&k| self.owned[k]));
        let across = (owned[0].is_some() && owned[1].is_some())
            || (owned[2].is_some() && owned[3].is_some());
        if !across {
            return None;
        }
        let (mut count, mut sum) = (0u32, 0.0);
        for k in owned.into_iter().flatten() {
            if self.crust_type[k] != OCEANIC {
                return None;
            }
            count += 1;
            sum += self.birth[k];
        }
        Some(sum / f64::from(count))
    }

    /// Makes cell `l` owned new oceanic crust with no memory.
    fn make_ocean(&mut self, l: usize, thickness: f64, birth: f64) {
        self.owned[l] = true;
        self.crust_type[l] = OCEANIC;
        self.thickness[l] = thickness;
        self.birth[l] = birth;
        self.event[l] = 0;
        self.orogeny[l] = 0;
        self.orogeny_t[l] = 0.0;
        self.deform_t[l] = 0.0;
        self.strain[l] = 0.0;
        self.fold[l] = 0.0;
        self.shortening_km[l] = 0.0;
        self.cover[l] = 0.0;
        self.belt_pos[l] = 0.0;
        self.belt_fill[l] = 0.0;
        self.placed_near[l] = 0.0;
        self.placed_far[l] = 0.0;
        self.fill[l] = 0.0;
        self.placed_src[l] = super::contact::NO_SOURCE;
        self.placed_src_w[l] = 0.0;
    }
}

/// Inclusive bounding box of body cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bounds {
    lo: (i64, i64),
    hi: (i64, i64),
}

impl Bounds {
    fn cell(i: i64, j: i64) -> Bounds {
        Bounds {
            lo: (i, j),
            hi: (i, j),
        }
    }

    fn with(self, i: i64, j: i64) -> Bounds {
        Bounds {
            lo: (self.lo.0.min(i), self.lo.1.min(j)),
            hi: (self.hi.0.max(i), self.hi.1.max(j)),
        }
    }

    /// The raster `(ox, w, oz, h)` holding the box with `pad` cells per side,
    /// no side longer than the world's `n` cells unless the box itself is,
    /// centred on the box where the world cuts the padding.
    fn raster(self, pad: usize, n: usize) -> (i64, usize, i64, usize) {
        let axis = |lo: i64, hi: i64| {
            let span = (hi - lo + 1) as usize;
            let len = (span + 2 * pad).min(n).max(span);
            (lo - ((len - span) / 2) as i64, len)
        };
        let (ox, w) = axis(self.lo.0, self.hi.0);
        let (oz, h) = axis(self.lo.1, self.hi.1);
        (ox, w, oz, h)
    }
}

/// Where a set of occupied positions around a circle starts when unwrapped as
/// one contiguous arc: just past its longest empty run (the first such run
/// from the first occupied position on a tie), or 0 when every position or
/// none is occupied.
fn unwrap_start(occupied: &[bool]) -> usize {
    let n = occupied.len();
    let Some(first) = occupied.iter().position(|&o| o) else {
        return 0;
    };
    let (mut best, mut run) = ((0usize, 0usize), 0usize);
    for k in 1..=n {
        let i = (first + k) % n;
        if occupied[i] {
            if run > best.0 {
                best = (run, i);
            }
            run = 0;
        } else {
            run += 1;
        }
    }
    best.1
}

/// Where a world plate's raster lies this step: the bounding box of the
/// raster, padded, under the plate's transform, in unwrapped world
/// coordinates, and the whole-period offsets a world point may need to land
/// in it.
#[derive(Clone, Copy)]
struct Footprint {
    lo: (f64, f64),
    hi: (f64, f64),
    kx: (i64, i64),
    kz: (i64, i64),
    period: f64,
}

impl Footprint {
    fn of(plate: &Plate, pad: f64, period: f64) -> Footprint {
        let l = &plate.local;
        let (x0, z0) = (l.ox as f64 - pad, l.oz as f64 - pad);
        let (x1, z1) = (
            (l.ox + l.w as i64) as f64 + pad,
            (l.oz + l.h as i64) as f64 + pad,
        );
        let corners = [(x0, z0), (x1, z0), (x0, z1), (x1, z1)].map(|(x, z)| plate.to_global(x, z));
        let mut lo = corners[0];
        let mut hi = corners[0];
        for &(x, z) in &corners[1..] {
            lo = (lo.0.min(x), lo.1.min(z));
            hi = (hi.0.max(x), hi.1.max(z));
        }
        let whole = |v: f64| (v / period).floor() as i64;
        Footprint {
            lo,
            hi,
            kx: (whole(lo.0), whole(hi.0)),
            kz: (whole(lo.1), whole(hi.1)),
            period,
        }
    }

    /// Every image of world point (x, z), shifted by whole periods, that lies in
    /// the box, in row-major order of the shifts.
    fn images(self, x: f64, z: f64) -> impl Iterator<Item = (f64, f64)> {
        let f = self;
        (f.kz.0..=f.kz.1)
            .flat_map(move |kz| {
                (f.kx.0..=f.kx.1)
                    .map(move |kx| (x + kx as f64 * f.period, z + kz as f64 * f.period))
            })
            .filter(move |&(ix, iz)| ix >= f.lo.0 && ix < f.hi.0 && iz >= f.lo.1 && iz < f.hi.1)
    }
}

/// One entry of the torus gather's listing (`world_candidates`): cell, plate
/// and raster index of an owned raster cell landing on the cell.
struct Listed(usize, usize, usize);

impl Listed {
    fn cell(&self) -> usize {
        self.0
    }

    fn raster_index(&self) -> usize {
        self.2
    }
}

/// The torus gather's listing, cell by cell in row-major order: for each
/// cell, the owned raster cells of every plate image landing on it, in rank
/// order and within a plate by raster index, read from the plates as they
/// stand at the start of the gather; a cell with none is a gap. Rows are
/// listed on threads (`par::map_ranges`); the list does not depend on the
/// thread count.
fn world_candidates(plates: &[Plate], n: usize, feet: &[Footprint]) -> Vec<Listed> {
    crate::par::map_ranges(n, |rows| {
        let mut out = Vec::new();
        let mut row_images: Vec<RowImage> = Vec::new();
        let mut by_column: Vec<Vec<Listed>> = (0..n).map(|_| Vec::new()).collect();
        for j in rows {
            row_images.clear();
            for (p, foot) in feet.iter().enumerate() {
                foot.row_images(p, j as f64 + 0.5, &mut row_images);
            }
            for image in &row_images {
                let plate = &plates[image.plate];
                for (i, hits) in by_column
                    .iter_mut()
                    .enumerate()
                    .take(image.cols.end)
                    .skip(image.cols.start)
                {
                    let ix = (i as f64 + 0.5) + image.dx;
                    if ix < image.lo || ix >= image.hi {
                        continue;
                    }
                    let (bx, bz) = plate.to_local(ix, image.z);
                    if let Some(l) = plate.cell_at(bx, bz)
                        && plate.local.owned[l]
                    {
                        hits.push(Listed(j * n + i, image.plate, l));
                    }
                }
            }
            // Gather still resolves cells in raster order, then by plate and
            // local raster index, including overlapping periodic images.
            for hits in &mut by_column {
                hits.sort_unstable_by_key(|hit| (hit.1, hit.raster_index()));
                out.append(hits);
            }
        }
        out
    })
}

/// One whole-period image of a grid row that crosses a plate's footprint
/// (`Footprint::row_images`): world points (x, z) of the row land at
/// (x + `dx`, `z`), inside the footprint when that x is in `lo..hi`;
/// `cols` holds every grid column that can.
struct RowImage {
    plate: usize,
    z: f64,
    dx: f64,
    lo: f64,
    hi: f64,
    cols: std::ops::Range<usize>,
}

impl Footprint {
    /// Appends the images of the grid row at height `z` that may land in this
    /// footprint, for plate `plate`, in the order `images` yields them: for
    /// a cell centre x of the row, `images(x, z)` is exactly the entries whose
    /// x + dx lies in `lo..hi`. Each entry's columns are a superset of those,
    /// so the exact test still decides.
    fn row_images(self, plate: usize, z: f64, out: &mut Vec<RowImage>) {
        for kz in self.kz.0..=self.kz.1 {
            let iz = z + kz as f64 * self.period;
            if !(iz >= self.lo.1 && iz < self.hi.1) {
                continue;
            }
            for kx in self.kx.0..=self.kx.1 {
                let dx = kx as f64 * self.period;
                // Cell centres i + 0.5 with lo <= i + 0.5 + dx < hi, widened by
                // a column on each side against rounding.
                let first = (self.lo.0 - dx - 0.5).floor() - 1.0;
                let last = (self.hi.0 - dx - 0.5).ceil() + 1.0;
                let cols = first.max(0.0) as usize..(last.max(0.0) as usize).saturating_add(1);
                if cols.is_empty() {
                    continue;
                }
                out.push(RowImage {
                    plate,
                    z: iz,
                    dx,
                    lo: self.lo.0,
                    hi: self.hi.0,
                    cols,
                });
            }
        }
    }
}

/// `deg` wrapped into [0, 180): axial angles, where 0 and 180 are one strike.
/// `rem_euclid` can round a tiny negative up to exactly 180, and adding 0 turns
/// -0 into 0.
pub(super) fn wrap_axial(deg: f64) -> f64 {
    let w = crate::torus::wrap_period(deg, 180.0) + 0.0;
    if w >= 180.0 { 0.0 } else { w }
}

pub(super) struct Plate {
    pub(super) rank: u8,
    pub(super) continental: bool,
    /// The microplate carrying a microcontinent (D-03): its continental cells are
    /// a terrane that accretes instead of colliding.
    pub(super) micro: bool,
    /// Every cell was accreted to another plate; the plate never owns crust again
    /// and its rank is not reused.
    pub(super) removed: bool,
    theta: f64,
    cos_t: f64,
    sin_t: f64,
    tx: f64,
    tz: f64,
    /// Rotation centre in body coordinates (the plate seed).
    pivot: (f64, f64),
    pub(super) omega: f64,
    pub(super) vx: f64,
    pub(super) vz: f64,
    pub(super) local: Local,
    /// The world's side in cells when the plate moves on the wrapped world
    /// (the torus): its raster is sized to its extent, its translation wraps
    /// and it has no walls. `None` on the per-tile path.
    period: Option<f64>,
}

/// One crust cell to place in a plate raster at build time.
pub(super) struct Cell {
    pub(super) i: usize,
    pub(super) j: usize,
    pub(super) crust_type: u8,
    pub(super) thickness: f64,
    pub(super) birth: f64,
}

impl Plate {
    /// A plate at rest whose body frame is the global frame, holding `cells`, with
    /// a raster padded by n / 2 + 2 cells per side.
    pub(super) fn new(rank: u8, pivot: (f64, f64), n: usize, cells: &[Cell]) -> Plate {
        let pad = n / 2 + 2;
        let side = n + 2 * pad;
        let mut local = Local::empty(side, side, -(pad as i64), -(pad as i64));
        let mut continental = false;
        for c in cells {
            let l = (c.j + pad) * side + c.i + pad;
            local.owned[l] = true;
            local.crust_type[l] = c.crust_type;
            local.thickness[l] = c.thickness;
            local.birth[l] = c.birth;
            continental |= c.crust_type == CONTINENTAL;
        }
        Plate {
            rank,
            continental,
            micro: false,
            removed: false,
            theta: 0.0,
            cos_t: 1.0,
            sin_t: 0.0,
            tx: 0.0,
            tz: 0.0,
            pivot,
            omega: 0.0,
            vx: 0.0,
            vz: 0.0,
            local,
            period: None,
        }
    }

    /// A world plate at rest on the n x n torus holding `cells` (world cells,
    /// which may straddle the seam). Its body frame is the world frame
    /// unwrapped across the seam, so the plate is contiguous in it; it spins
    /// about the centroid of its cells, and its raster covers their extent plus
    /// `2 * GROW_MARGIN_CELLS` cells per side, never more than the world.
    pub(super) fn new_wrapped(rank: u8, n: usize, cells: &[Cell]) -> Plate {
        let (mut cols, mut rows) = (vec![false; n], vec![false; n]);
        for c in cells {
            cols[c.i] = true;
            rows[c.j] = true;
        }
        let (x0, z0) = (unwrap_start(&cols), unwrap_start(&rows));
        let unwrap = |k: usize, start: usize| start as i64 + (k + n - start) as i64 % n as i64;
        let body: Vec<(i64, i64)> = cells
            .iter()
            .map(|c| (unwrap(c.i, x0), unwrap(c.j, z0)))
            .collect();
        let (mut sx, mut sz) = (0.0, 0.0);
        for &(i, j) in &body {
            sx += i as f64 + 0.5;
            sz += j as f64 + 0.5;
        }
        let count = body.len().max(1) as f64;
        let bounds = body.iter().fold(None, |b: Option<Bounds>, &(i, j)| {
            Some(b.map_or(Bounds::cell(i, j), |b| b.with(i, j)))
        });
        let (ox, w, oz, h) = bounds.map_or((0, 1, 0, 1), |b| b.raster(2 * GROW_MARGIN_CELLS, n));
        let mut local = Local::empty(w, h, ox, oz);
        let mut continental = false;
        for (c, &(i, j)) in cells.iter().zip(&body) {
            let l = (j - oz) as usize * w + (i - ox) as usize;
            local.owned[l] = true;
            local.crust_type[l] = c.crust_type;
            local.thickness[l] = c.thickness;
            local.birth[l] = c.birth;
            continental |= c.crust_type == CONTINENTAL;
        }
        Plate {
            rank,
            continental,
            micro: false,
            removed: false,
            theta: 0.0,
            cos_t: 1.0,
            sin_t: 0.0,
            tx: 0.0,
            tz: 0.0,
            pivot: (sx / count, sz / count),
            omega: 0.0,
            vx: 0.0,
            vz: 0.0,
            local,
            period: Some(n as f64),
        }
    }

    /// Body coordinates of global point (x, z): the inverse rigid transform.
    pub(super) fn to_local(&self, x: f64, z: f64) -> (f64, f64) {
        let (dx, dz) = (x - self.pivot.0 - self.tx, z - self.pivot.1 - self.tz);
        (
            self.pivot.0 + self.cos_t * dx + self.sin_t * dz,
            self.pivot.1 - self.sin_t * dx + self.cos_t * dz,
        )
    }

    /// Global coordinates of body point (bx, bz) under rotation `(cos, sin)` and
    /// translation `(tx, tz)`.
    fn to_global_with(&self, bx: f64, bz: f64, rot: (f64, f64), t: (f64, f64)) -> (f64, f64) {
        let (dx, dz) = (bx - self.pivot.0, bz - self.pivot.1);
        (
            self.pivot.0 + t.0 + rot.0 * dx - rot.1 * dz,
            self.pivot.1 + t.1 + rot.1 * dx + rot.0 * dz,
        )
    }

    /// Global coordinates of body point (bx, bz) under the current transform.
    pub(super) fn to_global(&self, bx: f64, bz: f64) -> (f64, f64) {
        self.to_global_with(bx, bz, (self.cos_t, self.sin_t), (self.tx, self.tz))
    }

    /// Global position of the pivot.
    pub(super) fn pivot_global(&self) -> (f64, f64) {
        (self.pivot.0 + self.tx, self.pivot.1 + self.tz)
    }

    /// A global axial angle (degrees) in the body frame.
    pub(super) fn axial_to_body(&self, deg: f64) -> f64 {
        wrap_axial(deg - self.theta.to_degrees())
    }

    /// A body-frame axial angle (degrees) in the global frame.
    pub(super) fn axial_to_global(&self, deg: f64) -> f64 {
        wrap_axial(deg + self.theta.to_degrees())
    }

    /// A body-frame direction rotated into the global frame.
    pub(super) fn dir_to_global(&self, dx: f64, dz: f64) -> (f64, f64) {
        (
            self.cos_t * dx - self.sin_t * dz,
            self.sin_t * dx + self.cos_t * dz,
        )
    }

    /// Splits the plate along the line where `offset` (a signed distance over body
    /// coordinates, `RiftZone::offset`) is zero (a rift, D-03): every owned cell
    /// whose centre lies on the positive side moves to a new plate of rank `rank` with the same rigid transform and
    /// motion, a lossless copy of its local cells and memory. Returns `None`, and
    /// changes nothing, when either side would keep fewer than `min_continental`
    /// continental cells.
    pub(super) fn split(
        &mut self,
        rank: u8,
        offset: impl Fn(f64, f64) -> f64,
        min_continental: usize,
    ) -> Option<Plate> {
        let positive = |plate: &Plate, l: usize| {
            let (bx, bz) = plate.cell_centre(l);
            offset(bx, bz) > 0.0
        };
        let mut counts = (0usize, 0usize);
        for l in 0..self.local.owned.len() {
            if self.local.owned[l] && self.local.crust_type[l] == CONTINENTAL {
                if positive(self, l) {
                    counts.1 += 1;
                } else {
                    counts.0 += 1;
                }
            }
        }
        if counts.0 < min_continental || counts.1 < min_continental {
            return None;
        }
        let mut local = Local::empty(self.local.w, self.local.h, self.local.ox, self.local.oz);
        for l in 0..self.local.owned.len() {
            if !self.local.owned[l] || !positive(self, l) {
                continue;
            }
            local.copy_cell(l, &self.local, l);
            self.local.owned[l] = false;
        }
        Some(Plate {
            rank,
            continental: true,
            micro: false,
            removed: false,
            theta: self.theta,
            cos_t: self.cos_t,
            sin_t: self.sin_t,
            tx: self.tx,
            tz: self.tz,
            pivot: self.pivot,
            omega: self.omega,
            vx: self.vx,
            vz: self.vz,
            local,
            period: self.period,
        })
    }

    /// Moves the owned cells marked in `take` (raster indices) of this world
    /// plate to a new world plate of rank `rank` with the same rigid transform
    /// and motion, a lossless copy of their local cells and memory, its raster
    /// fitted to them on the n x n torus. A rift that tears off a sliver uses
    /// this rather than `split`, which hands over the whole far side of the
    /// line, ocean floor included.
    pub(super) fn split_off(&mut self, rank: u8, take: &[bool], n: usize) -> Plate {
        let mut local = Local::empty(self.local.w, self.local.h, self.local.ox, self.local.oz);
        let mut continental = false;
        for (l, &taken) in take.iter().enumerate().take(self.local.owned.len()) {
            if self.local.owned[l] && taken {
                local.copy_cell(l, &self.local, l);
                continental |= self.local.crust_type[l] == CONTINENTAL;
                self.local.owned[l] = false;
            }
        }
        let mut child = Plate {
            rank,
            continental,
            micro: false,
            removed: false,
            theta: self.theta,
            cos_t: self.cos_t,
            sin_t: self.sin_t,
            tx: self.tx,
            tz: self.tz,
            pivot: self.pivot,
            omega: self.omega,
            vx: self.vx,
            vz: self.vz,
            local,
            period: self.period,
        };
        child.fit_raster(n);
        child
    }

    /// Raster index of the local cell containing body point (bx, bz), if inside.
    pub(super) fn cell_at(&self, bx: f64, bz: f64) -> Option<usize> {
        let li = bx.floor() as i64 - self.local.ox;
        let lj = bz.floor() as i64 - self.local.oz;
        if li < 0 || lj < 0 || li >= self.local.w as i64 || lj >= self.local.h as i64 {
            return None;
        }
        Some(lj as usize * self.local.w + li as usize)
    }

    /// Body coordinates of the centre of raster cell `l`.
    pub(super) fn cell_centre(&self, l: usize) -> (f64, f64) {
        let w = self.local.w;
        (
            (l % w) as f64 + self.local.ox as f64 + 0.5,
            (l / w) as f64 + self.local.oz as f64 + 0.5,
        )
    }

    /// Nominal velocity (mm/yr) at global point (x, z): v + omega x r, with r in km
    /// from the pivot (planar Euler pole).
    pub(super) fn velocity_at(&self, x: f64, z: f64, km_per_cell: f64) -> (f64, f64) {
        let (px, pz) = self.pivot_global();
        let (dx, dz) = match self.period {
            Some(w) => (torus::wrap_offset(px, x, w), torus::wrap_offset(pz, z, w)),
            None => (x - px, z - pz),
        };
        let (rx, rz) = (dx * km_per_cell, dz * km_per_cell);
        (self.vx - self.omega * rz, self.vz + self.omega * rx)
    }

    /// Largest displacement, in cells, of any domain point over `dt` Myr at the
    /// nominal motion: |v| dt plus |omega| dt times the farthest domain corner.
    /// A world plate spins about its own centroid, so its reach is the
    /// farthest corner of its raster instead.
    pub(super) fn max_displacement(&self, dt: f64, n: f64, km_per_cell: f64) -> f64 {
        let speed = (self.vx * self.vx + self.vz * self.vz).sqrt();
        speed * dt / km_per_cell + self.omega.abs() * dt * self.reach(n)
    }

    /// Distance, in cells, from a world plate's pivot to the farthest corner
    /// of its raster: how far a unit of spin moves its outermost cell.
    pub(super) fn spin_reach(&self) -> f64 {
        self.reach(0.0)
    }

    /// Distance from the pivot to the farthest corner of the n x n domain, or
    /// of the raster for a world plate.
    fn reach(&self, n: f64) -> f64 {
        let (px, pz) = self.pivot_global();
        let corners = match self.period {
            Some(_) => {
                let (x0, z0) = (self.local.ox as f64, self.local.oz as f64);
                let (x1, z1) = (x0 + self.local.w as f64, z0 + self.local.h as f64);
                let (bx, bz) = self.pivot;
                [(x0, z0), (x1, z0), (x0, z1), (x1, z1)].map(|(x, z)| (x - bx + px, z - bz + pz))
            }
            None => [(0.0, 0.0), (n, 0.0), (0.0, n), (n, n)],
        };
        corners
            .iter()
            .map(|&(x, z)| ((x - px) * (x - px) + (z - pz) * (z - pz)).sqrt())
            .fold(0.0, f64::max)
    }

    /// Body coordinates of every owned continental cell, in raster order.
    pub(super) fn continental_cells(&self) -> Vec<(f64, f64)> {
        (0..self.local.owned.len())
            .filter(|&l| self.local.owned[l] && self.local.crust_type[l] == CONTINENTAL)
            .map(|l| self.cell_centre(l))
            .collect()
    }

    /// Number of owned continental cells: the length of `continental_cells`.
    pub(super) fn continental_cell_count(&self) -> usize {
        (0..self.local.owned.len())
            .filter(|&l| self.local.owned[l] && self.local.crust_type[l] == CONTINENTAL)
            .count()
    }

    /// Raster index of the owned cell of this world plate under the centre of
    /// world cell `c` of the n x n torus (the lowest index if several images
    /// land on owned cells), or `NO_CELL`.
    pub(super) fn owned_at(&self, c: usize, n: usize) -> usize {
        let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
        Footprint::of(self, 0.0, n as f64)
            .images(x, z)
            .filter_map(|(ix, iz)| {
                let (bx, bz) = self.to_local(ix, iz);
                self.cell_at(bx, bz).filter(|&l| self.local.owned[l])
            })
            .min()
            .unwrap_or(NO_CELL)
    }

    /// Body coordinates of world point (x, z) on this world plate of the n x n
    /// torus: the first image of the point, in `Footprint::images` order, that
    /// lands on an owned cell, or `None`.
    pub(super) fn owned_body_at(&self, x: f64, z: f64, n: usize) -> Option<(f64, f64)> {
        Footprint::of(self, 0.0, n as f64)
            .images(x, z)
            .map(|(ix, iz)| self.to_local(ix, iz))
            .find(|&(bx, bz)| self.cell_at(bx, bz).is_some_and(|l| self.local.owned[l]))
    }

    /// The first of `WALL_SCALES` for which moving by (dtheta, dx, dz) times the
    /// scale puts no more continental cell centres within `band` cells of the
    /// domain border (Pitfall 2), and no more on another plate's continental crust
    /// (`free(x, z)` says whether a global point is open to this plate's
    /// continent), than stand there now. Continental crust is too buoyant to
    /// subduct, so a collision stops the plates instead of consuming crust; the
    /// collision rule keeps thickening at the nominal closing rate. Counting
    /// against the current pose keeps a sliver of docked terrane from freezing the
    /// plate, and 0 always passes. A world plate has no walls: only other
    /// continents stop it, and `free` is given unwrapped points.
    pub(super) fn wall_scale(
        &self,
        step: (f64, f64, f64),
        n: f64,
        band: f64,
        free: impl Fn(f64, f64) -> bool,
    ) -> f64 {
        let cells = self.continental_cells();
        // Cells (inside the band, on another continent) at scale `s`.
        let blocked = |s: f64| {
            let theta = self.theta + step.0 * s;
            let rot = (libm::cos(theta), libm::sin(theta));
            let t = (self.tx + step.1 * s, self.tz + step.2 * s);
            let mut count = (0usize, 0usize);
            for &(bx, bz) in &cells {
                let (x, z) = self.to_global_with(bx, bz, rot, t);
                count.0 +=
                    usize::from(self.period.is_none() && x.min(z).min(n - x).min(n - z) < band);
                count.1 += usize::from(!free(x, z));
            }
            count
        };
        let now = blocked(0.0);
        for s in WALL_SCALES {
            let (walls, others) = blocked(s);
            if walls <= now.0 && others <= now.1 {
                return s;
            }
        }
        0.0
    }

    /// What the wall rule sees for this plate's `step`: its continental cells,
    /// the ones on the edge of its continent (a 4-neighbour that is not owned
    /// continental crust), its owned cells, how many continental cell centres
    /// stand on another continent now, and how many would at the smallest scale
    /// the rule tries before 0. A diagnostic: it changes nothing.
    pub(super) fn wall_probe(
        &self,
        step: (f64, f64, f64),
        free: impl Fn(f64, f64) -> bool,
    ) -> WallProbe {
        let on_other = |s: f64| {
            self.continental_points(step, s)
                .into_iter()
                .filter(|&(x, z)| !free(x, z))
                .count()
        };
        let w = self.local.w;
        let continental = |l: usize| self.local.owned[l] && self.local.crust_type[l] == CONTINENTAL;
        let mut edge = 0;
        for l in (0..self.local.owned.len()).filter(|&l| continental(l)) {
            let (i, j) = (l % w, l / w);
            let inside = |di: i64, dj: i64| {
                let (ni, nj) = (i as i64 + di, j as i64 + dj);
                ni >= 0
                    && nj >= 0
                    && (ni as usize) < w
                    && (nj as usize) < self.local.h
                    && continental(nj as usize * w + ni as usize)
            };
            if !(inside(1, 0) && inside(-1, 0) && inside(0, 1) && inside(0, -1)) {
                edge += 1;
            }
        }
        WallProbe {
            continental: self.continental_cell_count(),
            edge_cells: edge,
            owned: self.local.owned.iter().filter(|&&o| o).count(),
            on_other_now: on_other(0.0),
            on_other_next: on_other(Self::PROBE_SCALE),
        }
    }

    /// Global (unwrapped) centres of the plate's continental cells after
    /// `scale` of `step` (dtheta, dx, dz), in the order of
    /// `continental_cells`. A diagnostic: it changes nothing.
    pub(super) fn continental_points(&self, step: (f64, f64, f64), scale: f64) -> Vec<(f64, f64)> {
        let theta = self.theta + step.0 * scale;
        let rot = (libm::cos(theta), libm::sin(theta));
        let t = (self.tx + step.1 * scale, self.tz + step.2 * scale);
        self.continental_cells()
            .iter()
            .map(|&(bx, bz)| self.to_global_with(bx, bz, rot, t))
            .collect()
    }

    /// What the proportional contact rule sees for this world plate's `step`
    /// (`history::contact`): of its continental cells after the full step,
    /// how many advance (their centre leaves the plate's own present
    /// continent, `own(x, z)` false, or lands on another continent,
    /// `free(x, z)` false), how many of those newly stand on another
    /// continent (not free after the step, free now), the `room(x, z)`
    /// left to thicken summed over those, and the contact length those hits
    /// cross, in cells: a hit cell that moves `d` cells over the step crosses
    /// `1 / d` cells of contact (`d` at least
    /// `contact::LENGTH_MIN_STEP_CELLS`; plan 02.6-05). Returns (front, hit,
    /// room sum, length); the closures are given unwrapped points. A probe: it changes nothing,
    /// and `wall_scale` stays the rule of the legacy setting and of the
    /// per-tile path.
    pub(super) fn contact_probe(
        &self,
        step: (f64, f64, f64),
        own: impl Fn(f64, f64) -> bool,
        free: impl Fn(f64, f64) -> bool,
        room: impl Fn(f64, f64) -> f64,
    ) -> (usize, usize, f64, f64) {
        let now = self.continental_points(step, 0.0);
        let next = self.continental_points(step, 1.0);
        let (mut front, mut hit, mut room_sum, mut length) = (0, 0, 0.0, 0.0);
        for (&(x0, z0), &(x1, z1)) in now.iter().zip(&next) {
            let blocked = !free(x1, z1);
            if blocked || !own(x1, z1) {
                front += 1;
                if blocked && free(x0, z0) {
                    hit += 1;
                    room_sum += room(x1, z1);
                    let d = ((x1 - x0) * (x1 - x0) + (z1 - z0) * (z1 - z0)).sqrt();
                    length += 1.0 / d.max(super::contact::LENGTH_MIN_STEP_CELLS);
                }
            }
        }
        (front, hit, room_sum, length)
    }

    /// The smallest non-zero scale the wall rule tries: the pose `wall_probe`
    /// compares with the present one.
    pub(super) const PROBE_SCALE: f64 = WALL_SCALES[WALL_SCALES.len() - 2];

    /// Moves the plate rigidly: rotation about the moving pivot plus translation.
    /// A world plate's translation wraps into one period, so a plate that has
    /// travelled exactly one world width is where it started.
    pub(super) fn advance(&mut self, dtheta: f64, dx: f64, dz: f64) {
        self.theta += dtheta;
        self.cos_t = libm::cos(self.theta);
        self.sin_t = libm::sin(self.theta);
        self.tx += dx;
        self.tz += dz;
        if let Some(w) = self.period {
            // Adding 0 turns -0 into 0.
            self.tx = self.tx.rem_euclid(w) + 0.0;
            self.tz = self.tz.rem_euclid(w) + 0.0;
        }
    }

    /// Refits a world plate's raster around its owned cells (`Bounds::raster`
    /// with `2 * GROW_MARGIN_CELLS`) when they come within `GROW_MARGIN_CELLS`
    /// of its edge or leave more than three margins free. Cells keep their body
    /// coordinates: the copy only moves them in memory.
    fn fit_raster(&mut self, n: usize) {
        let w = self.local.w;
        let Some(owned) = (0..self.local.owned.len())
            .filter(|&l| self.local.owned[l])
            .map(|l| {
                (
                    self.local.ox + (l % w) as i64,
                    self.local.oz + (l / w) as i64,
                )
            })
            .fold(None, |b: Option<Bounds>, (i, j)| {
                Some(b.map_or(Bounds::cell(i, j), |b| b.with(i, j)))
            })
        else {
            return;
        };
        let current = (self.local.ox, self.local.w, self.local.oz, self.local.h);
        let (need, loose) = (
            owned.raster(GROW_MARGIN_CELLS, n),
            owned.raster(3 * GROW_MARGIN_CELLS, n),
        );
        let covers = |o: i64, len: usize, need_o: i64, need_len: usize| {
            o <= need_o && o + len as i64 >= need_o + need_len as i64
        };
        if covers(current.0, current.1, need.0, need.1)
            && covers(current.2, current.3, need.2, need.3)
            && current.1 <= loose.1
            && current.3 <= loose.3
        {
            return;
        }
        let (ox, w, oz, h) = owned.raster(2 * GROW_MARGIN_CELLS, n);
        self.reraster(ox, w, oz, h);
    }

    /// Moves the raster to `w` x `h` cells at origin (ox, oz), copying every
    /// cell the two rasters share; body coordinates do not change.
    fn reraster(&mut self, ox: i64, w: usize, oz: i64, h: usize) {
        let mut local = Local::empty(w, h, ox, oz);
        let old = &self.local;
        for lj in 0..h as i64 {
            let sj = lj + oz - old.oz;
            if sj < 0 || sj >= old.h as i64 {
                continue;
            }
            for li in 0..w as i64 {
                let si = li + ox - old.ox;
                if si < 0 || si >= old.w as i64 {
                    continue;
                }
                local.copy_cell(
                    (lj * w as i64 + li) as usize,
                    old,
                    (sj * old.w as i64 + si) as usize,
                );
            }
        }
        self.local = local;
    }

    /// Grows a world plate's raster, with `GROW_MARGIN_CELLS` to spare, so it
    /// holds body cells `cols` x `rows`; never wider than the world.
    fn grow_to(&mut self, cols: (i64, i64), rows: (i64, i64), n: usize) {
        let l = &self.local;
        let have = Bounds {
            lo: (l.ox, l.oz),
            hi: (l.ox + l.w as i64 - 1, l.oz + l.h as i64 - 1),
        };
        let want = have.with(cols.0, rows.0).with(cols.1, rows.1);
        if want == have {
            return;
        }
        let (ox, w, oz, h) = want.raster(GROW_MARGIN_CELLS, n);
        self.reraster(ox, w, oz, h);
    }

    /// Signed distance, in cells, from each raster cell centre to the plate's
    /// continental outline: negative on continental crust, positive off it,
    /// about zero half way between a coast cell and its neighbour. Computed from
    /// the reference raster, which is never resampled, so the outline stays as
    /// sharp as the day it formed.
    pub(super) fn continental_sdf(&self) -> Vec<f64> {
        let (w, h) = (self.local.w, self.local.h);
        let s = w.max(h);
        let mut land = vec![false; s * s];
        for l in 0..w * h {
            land[(l / w) * s + l % w] =
                self.local.owned[l] && self.local.crust_type[l] == CONTINENTAL;
        }
        let sea: Vec<bool> = land.iter().map(|&c| !c).collect();
        let to_land = rules::distance_transform(&land, s);
        let to_sea = rules::distance_transform(&sea, s);
        (0..w * h)
            .map(|l| {
                let c = (l / w) * s + l % w;
                if land[c] {
                    0.5 - to_sea[c]
                } else {
                    to_land[c] - 0.5
                }
            })
            .collect()
    }

    /// Bilinear value of raster `field` at body point (bx, bz), clamped to the
    /// raster's outermost cell centres.
    fn bilinear(&self, field: &[f64], bx: f64, bz: f64) -> f64 {
        let (w, h) = (self.local.w, self.local.h);
        let taps = |u: f64, len: usize| {
            let u = u.clamp(0.0, (len - 1) as f64);
            let k = (u.floor() as usize).min(len.saturating_sub(2));
            (k, (k + 1).min(len - 1), u - k as f64)
        };
        let (i0, i1, tx) = taps(bx - self.local.ox as f64 - 0.5, w);
        let (j0, j1, tz) = taps(bz - self.local.oz as f64 - 0.5, h);
        let row = |j: usize| field[j * w + i0] * (1.0 - tx) + field[j * w + i1] * tx;
        row(j0) * (1.0 - tz) + row(j1) * tz
    }

    /// Shifts the raster by whole cells (a lossless copy of everything near the
    /// domain) when the preimage of the n x n domain comes within
    /// `RECENTRE_MARGIN_CELLS` of the raster edge. Rotation stays in `theta` and is
    /// never resampled.
    pub(super) fn recentre(&mut self, n: f64) {
        let corners = [(0.0, 0.0), (n, 0.0), (0.0, n), (n, n)].map(|(x, z)| self.to_local(x, z));
        let lo_x = corners.iter().map(|c| c.0).fold(f64::INFINITY, f64::min);
        let hi_x = corners
            .iter()
            .map(|c| c.0)
            .fold(f64::NEG_INFINITY, f64::max);
        let lo_z = corners.iter().map(|c| c.1).fold(f64::INFINITY, f64::min);
        let hi_z = corners
            .iter()
            .map(|c| c.1)
            .fold(f64::NEG_INFINITY, f64::max);
        // Tile rasters are square.
        let side = self.local.w as i64;
        let fits = |lo: f64, hi: f64, o: i64| {
            lo - o as f64 >= RECENTRE_MARGIN_CELLS
                && (o + side) as f64 - hi >= RECENTRE_MARGIN_CELLS
        };
        if fits(lo_x, hi_x, self.local.ox) && fits(lo_z, hi_z, self.local.oz) {
            return;
        }
        let centred = |lo: f64, hi: f64| (0.5 * (lo + hi)).floor() as i64 - side / 2;
        let (ox, oz) = (centred(lo_x, hi_x), centred(lo_z, hi_z));
        let (sx, sz) = (ox - self.local.ox, oz - self.local.oz);
        let mut local = Local::empty(self.local.w, self.local.h, ox, oz);
        for lj in 0..side {
            for li in 0..side {
                let (si, sj) = (li + sx, lj + sz);
                if si < 0 || sj < 0 || si >= side || sj >= side {
                    continue;
                }
                let (to, from) = ((lj * side + li) as usize, (sj * side + si) as usize);
                local.copy_cell(to, &self.local, from);
            }
        }
        self.local = local;
    }

    /// Squared distance from body point (bx, bz) to the nearest owned local cell
    /// centre within `GAP_SEARCH_CELLS`, scanning in fixed raster order.
    fn nearest_owned(&self, bx: f64, bz: f64) -> Option<f64> {
        let (ci, cj) = (
            bx.floor() as i64 - self.local.ox,
            bz.floor() as i64 - self.local.oz,
        );
        let (w, h) = (self.local.w as i64, self.local.h as i64);
        let mut best: Option<f64> = None;
        for lj in cj - GAP_SEARCH_CELLS..=cj + GAP_SEARCH_CELLS {
            for li in ci - GAP_SEARCH_CELLS..=ci + GAP_SEARCH_CELLS {
                if li < 0 || lj < 0 || li >= w || lj >= h {
                    continue;
                }
                let l = (lj * w + li) as usize;
                if !self.local.owned[l] {
                    continue;
                }
                let (x, z) = self.cell_centre(l);
                let d = (x - bx) * (x - bx) + (z - bz) * (z - bz);
                if best.is_none_or(|b| d < b) {
                    best = Some(d);
                }
            }
        }
        best
    }
}

/// The global composite of one step, row-major n x n.
pub(super) struct Composite {
    /// Built on the wrapped world: every edge cell borders the opposite edge.
    pub(super) wrapped: bool,
    pub(super) plate_id: Vec<u8>,
    /// Raster index, in the owning plate, of the local cell each global cell
    /// gathered (`NO_CELL` if none). Rules write plate memory through it, so every
    /// write is a gather at `to_local` (RESEARCH Pattern 2).
    pub(super) local: Vec<usize>,
    pub(super) crust_type: Vec<u8>,
    pub(super) thickness: Vec<f64>,
    pub(super) birth: Vec<f64>,
    pub(super) event: Vec<u16>,
    pub(super) orogeny: Vec<u8>,
    pub(super) orogeny_t: Vec<f64>,
    pub(super) deform_t: Vec<f64>,
    pub(super) strain: Vec<f64>,
    /// The owning plate's fold angle in the global frame (degrees, [0, 180)).
    pub(super) fold: Vec<f64>,
    pub(super) shortening_km: Vec<f64>,
    pub(super) cover: Vec<f64>,
    pub(super) belt_pos: Vec<f64>,
    pub(super) belt_fill: Vec<f64>,
}

impl Composite {
    /// Re-reads every per-cell field from the owning plate's local cell, after the
    /// rules changed plate memory.
    /// Cells are independent, so they are split across threads in contiguous
    /// ranges (`par::threads`), with the same result for any thread count.
    pub(super) fn refresh(&mut self, plates: &[Plate]) {
        let len = self.plate_id.len();
        let workers = crate::par::threads().min(len.max(1));
        let per = len.div_ceil(workers.max(1)).max(1);
        let (mut rest, plate_id, local) = Fields::of(self);
        let mut parts = Vec::with_capacity(workers);
        let mut start = 0;
        while start < len {
            let take = per.min(len - start);
            let (head, tail) = rest.split_at(take);
            parts.push((start, head));
            rest = tail;
            start += take;
        }
        if parts.len() <= 1 {
            for (start, mut part) in parts {
                part.refresh(start, plate_id, local, plates);
            }
            return;
        }
        std::thread::scope(|scope| {
            for (start, mut part) in parts {
                scope.spawn(move || part.refresh(start, plate_id, local, plates));
            }
        });
    }
}

/// The per-cell fields `Composite::refresh` writes, as mutable slices over
/// one range of cells.
struct Fields<'a> {
    crust_type: &'a mut [u8],
    thickness: &'a mut [f64],
    birth: &'a mut [f64],
    event: &'a mut [u16],
    orogeny: &'a mut [u8],
    orogeny_t: &'a mut [f64],
    deform_t: &'a mut [f64],
    strain: &'a mut [f64],
    fold: &'a mut [f64],
    shortening_km: &'a mut [f64],
    cover: &'a mut [f64],
    belt_pos: &'a mut [f64],
    belt_fill: &'a mut [f64],
}

impl<'a> Fields<'a> {
    /// The fields of `comp`, and the plate ids and raster indices they are
    /// read through.
    fn of(comp: &'a mut Composite) -> (Fields<'a>, &'a [u8], &'a [usize]) {
        let fields = Fields {
            crust_type: &mut comp.crust_type,
            thickness: &mut comp.thickness,
            birth: &mut comp.birth,
            event: &mut comp.event,
            orogeny: &mut comp.orogeny,
            orogeny_t: &mut comp.orogeny_t,
            deform_t: &mut comp.deform_t,
            strain: &mut comp.strain,
            fold: &mut comp.fold,
            shortening_km: &mut comp.shortening_km,
            cover: &mut comp.cover,
            belt_pos: &mut comp.belt_pos,
            belt_fill: &mut comp.belt_fill,
        };
        (fields, &comp.plate_id, &comp.local)
    }

    /// The first `k` cells and the rest.
    fn split_at(self, k: usize) -> (Fields<'a>, Fields<'a>) {
        let (crust_type, crust_type2) = self.crust_type.split_at_mut(k);
        let (thickness, thickness2) = self.thickness.split_at_mut(k);
        let (birth, birth2) = self.birth.split_at_mut(k);
        let (event, event2) = self.event.split_at_mut(k);
        let (orogeny, orogeny2) = self.orogeny.split_at_mut(k);
        let (orogeny_t, orogeny_t2) = self.orogeny_t.split_at_mut(k);
        let (deform_t, deform_t2) = self.deform_t.split_at_mut(k);
        let (strain, strain2) = self.strain.split_at_mut(k);
        let (fold, fold2) = self.fold.split_at_mut(k);
        let (shortening_km, shortening_km2) = self.shortening_km.split_at_mut(k);
        let (cover, cover2) = self.cover.split_at_mut(k);
        let (belt_pos, belt_pos2) = self.belt_pos.split_at_mut(k);
        let (belt_fill, belt_fill2) = self.belt_fill.split_at_mut(k);
        (
            Fields {
                crust_type,
                thickness,
                birth,
                event,
                orogeny,
                orogeny_t,
                deform_t,
                strain,
                fold,
                shortening_km,
                cover,
                belt_pos,
                belt_fill,
            },
            Fields {
                crust_type: crust_type2,
                thickness: thickness2,
                birth: birth2,
                event: event2,
                orogeny: orogeny2,
                orogeny_t: orogeny_t2,
                deform_t: deform_t2,
                strain: strain2,
                fold: fold2,
                shortening_km: shortening_km2,
                cover: cover2,
                belt_pos: belt_pos2,
                belt_fill: belt_fill2,
            },
        )
    }

    /// `Composite::refresh` over these cells, the first being cell `start`.
    fn refresh(&mut self, start: usize, plate_id: &[u8], local: &[usize], plates: &[Plate]) {
        for k in 0..self.crust_type.len() {
            let c = start + k;
            let l = local[c];
            if l == NO_CELL {
                continue;
            }
            let plate = &plates[usize::from(plate_id[c])];
            let src = &plate.local;
            self.crust_type[k] = src.crust_type[l];
            self.thickness[k] = src.thickness[l];
            self.birth[k] = src.birth[l];
            self.event[k] = src.event[l];
            self.orogeny[k] = src.orogeny[l];
            self.orogeny_t[k] = src.orogeny_t[l];
            self.deform_t[k] = src.deform_t[l];
            self.strain[k] = src.strain[l];
            self.fold[k] = plate.axial_to_global(src.fold[l]);
            self.shortening_km[k] = src.shortening_km[l];
            self.cover[k] = src.cover[l];
            self.belt_pos[k] = src.belt_pos[l];
            self.belt_fill[k] = src.belt_fill[l];
        }
    }
}

/// What new crust a gap receives.
pub(super) struct GapRule {
    /// Gaps closer than this many cells to the domain border are edge inflow.
    pub(super) edge_band: f64,
    pub(super) thickness: f64,
    /// Formation time of new seafloor (age 0 now).
    pub(super) birth_new: f64,
    /// Formation time of edge inflow, which is old ocean (Pitfall 3).
    pub(super) birth_edge: f64,
    /// Thickness and formation time of the continental crust that closes a
    /// suture hole (`heal_sutures`).
    pub(super) suture_thickness: f64,
    pub(super) suture_birth: f64,
}

/// Rebuilds the global composite by gather, in fixed row-major global order and
/// plate rank order (D-19). Zero candidates is a gap: new oceanic crust written
/// into the plate with the nearest owned local cell within two cells (ties to the
/// lower rank). Several candidates is an overlap: continental beats oceanic, the
/// younger oceanic beats the older, and between continents the lower rank keeps
/// the cell; every loser's local cell is consumed. Collision thickening is not
/// applied here: `rules::collision` spreads it over the collision zone.
pub(super) fn composite(plates: &mut [Plate], n: usize, rule: &GapRule) -> Composite {
    let mut out = gather(plates, n, rule, None, None, None);
    heal_sutures(plates, &mut out, n, rule);
    out
}

/// The global composite of world plates on the n x n torus: `composite` with
/// wrapped indexing. Each raster is refitted to its plate first, then each
/// world cell gathers from every image of itself, a whole number of periods
/// away, that lands on a plate's raster, in rank order (several images on one
/// plate in raster order). There are no walls and no edge inflow: every gap is
/// new seafloor, filled once overlaps are resolved (`fill_world_gaps`).
/// Between oceanic crust the plate that held the cell in `last`, the previous
/// composite's plate ids, keeps it (`resolve`). Suture holes heal on wrapped
/// components of at most `hole_cap_cells`; only a patch reaching a cell no
/// plate could fill is open sea short of that size.
pub(super) fn composite_wrapped(
    plates: &mut [Plate],
    n: usize,
    rule: &GapRule,
    hole_cap_cells: usize,
    last: Option<&[u8]>,
) -> Composite {
    composite_wrapped_logged(plates, n, rule, hole_cap_cells, last, None)
}

/// [`composite_wrapped`] that appends to `log` every continental raster cell
/// the gather consumes under another plate's continental crust (an
/// `Overlap`, in row-major order of the world cell). Logging reads only: the
/// composite is the same.
pub(super) fn composite_wrapped_logged(
    plates: &mut [Plate],
    n: usize,
    rule: &GapRule,
    hole_cap_cells: usize,
    last: Option<&[u8]>,
    log: Option<&mut Vec<Overlap>>,
) -> Composite {
    for plate in plates.iter_mut() {
        plate.fit_raster(n);
    }
    let pad = (GAP_SEARCH_CELLS + 1) as f64;
    let feet: Vec<Footprint> = plates
        .iter()
        .map(|plate| Footprint::of(plate, pad, n as f64))
        .collect();
    let mut out = gather(plates, n, rule, Some(&feet), last, log);
    heal_wrapped(plates, &mut out, n, rule, hole_cap_cells);
    out
}

/// Cells in the world path's suture-hole cap (`MAX_SUTURE_HOLE_KM2`) on coarse
/// cells of `cell_m` metres.
pub(super) fn suture_hole_cap_cells(cell_m: f64) -> usize {
    let cell_km2 = (cell_m / 1000.0) * (cell_m / 1000.0);
    ((MAX_SUTURE_HOLE_KM2 / cell_km2) as usize).max(MIN_SUTURE_HOLE_CELLS)
}

/// The gather of `composite`, before healing: per-tile with `feet` `None`,
/// on the torus with each plate's footprint otherwise. With `log`, every
/// continental loser of an overlap whose winner is continental too is
/// appended to it.
fn gather(
    plates: &mut [Plate],
    n: usize,
    rule: &GapRule,
    feet: Option<&[Footprint]>,
    last: Option<&[u8]>,
    mut log: Option<&mut Vec<Overlap>>,
) -> Composite {
    let mut out = Composite {
        wrapped: feet.is_some(),
        plate_id: vec![0; n * n],
        local: vec![NO_CELL; n * n],
        crust_type: vec![OCEANIC; n * n],
        thickness: vec![0.0; n * n],
        birth: vec![0.0; n * n],
        event: vec![0; n * n],
        orogeny: vec![0; n * n],
        orogeny_t: vec![0.0; n * n],
        deform_t: vec![0.0; n * n],
        strain: vec![0.0; n * n],
        fold: vec![0.0; n * n],
        shortening_km: vec![0.0; n * n],
        cover: vec![0.0; n * n],
        belt_pos: vec![0.0; n * n],
        belt_fill: vec![0.0; n * n],
    };
    let side = n as f64;
    let mut candidates: Vec<(usize, usize)> = Vec::with_capacity(plates.len());
    // On the torus every cell's candidates are listed first, from the plates
    // as they stand, across threads; the loop below then drops any a resolve
    // earlier in the loop consumed.
    let listed = feet.map(|feet| world_candidates(plates, n, feet));
    let mut cursor = 0;
    let mut gaps = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let (x, z) = (i as f64 + 0.5, j as f64 + 0.5);
            candidates.clear();
            match &listed {
                None => {
                    for (p, plate) in plates.iter().enumerate() {
                        let (bx, bz) = plate.to_local(x, z);
                        if let Some(l) = plate.cell_at(bx, bz)
                            && plate.local.owned[l]
                        {
                            candidates.push((p, l));
                        }
                    }
                }
                Some(listed) => {
                    let c = j * n + i;
                    while cursor < listed.len() && listed[cursor].cell() == c {
                        let Listed(_, p, l) = listed[cursor];
                        if plates[p].local.owned[l] {
                            candidates.push((p, l));
                        }
                        cursor += 1;
                    }
                }
            }
            let c = j * n + i;
            let (p, l) = match candidates.len() {
                0 if listed.is_some() => {
                    // Filled once every overlap is resolved, below; so is a
                    // cell whose candidates were all consumed earlier.
                    gaps.push(c);
                    continue;
                }
                0 => {
                    let edge = x.min(z).min(side - x).min(side - z) < rule.edge_band;
                    let birth = if edge {
                        rule.birth_edge
                    } else {
                        rule.birth_new
                    };
                    let (p, l) = fill_gap(plates, x, z, rule.thickness, birth);
                    out.plate_id[c] = plates[p].rank;
                    out.local[c] = l;
                    out.thickness[c] = rule.thickness;
                    out.birth[c] = birth;
                    continue;
                }
                1 => candidates[0],
                _ => {
                    let won = resolve(plates, &candidates, last.map(|ids| ids[c]));
                    if let Some(log) = log.as_deref_mut()
                        && plates[won.0].local.crust_type[won.1] == CONTINENTAL
                    {
                        for &(p, l) in candidates.iter().filter(|&&pl| pl != won) {
                            if plates[p].local.crust_type[l] == CONTINENTAL {
                                log.push(Overlap {
                                    cell: c,
                                    thickness_m: plates[p].local.thickness[l],
                                    loser: p,
                                    winner: won.0,
                                });
                            }
                        }
                    }
                    won
                }
            };
            out.plate_id[c] = plates[p].rank;
            out.local[c] = l;
            if listed.is_some() {
                // Copied below, across threads, by `refresh`.
                continue;
            }
            let local = &plates[p].local;
            out.crust_type[c] = local.crust_type[l];
            out.thickness[c] = local.thickness[l];
            out.birth[c] = local.birth[l];
            out.event[c] = local.event[l];
            out.orogeny[c] = local.orogeny[l];
            out.orogeny_t[c] = local.orogeny_t[l];
            out.deform_t[c] = local.deform_t[l];
            out.strain[c] = local.strain[l];
            out.fold[c] = plates[p].axial_to_global(local.fold[l]);
            out.shortening_km[c] = local.shortening_km[l];
            out.cover[c] = local.cover[l];
            out.belt_pos[c] = local.belt_pos[l];
            out.belt_fill[c] = local.belt_fill[l];
        }
    }
    if let Some(feet) = feet {
        fill_world_gaps(plates, &mut out, n, rule, feet, &gaps);
        out.refresh(plates);
    }
    out
}

/// Cells around a world gap searched for the nearest gathered cell, in each
/// direction: two steps of travel at `WORLD_STEP_CELLS` open at most four
/// cells between diverging plates.
const GAP_NEAREST_CELLS: i64 = 4;

/// Fills the world gather's `gaps` (row-major) once every overlap is
/// resolved. A raster hole in a plate's ocean floor (`Local::ocean_hole`)
/// goes back to that plate. Any other gap joins the plate of the nearest
/// gathered cell within `GAP_NEAREST_CELLS` (ties to the first in row-major
/// order of the offsets), written at the image of the gap beside that cell,
/// so new seafloor accretes to the edge it opened beside rather than to crust
/// that lost its overlap this step; failing that, `gap_target`'s rule. Only
/// winners of this gather are read, so the order gaps are filled in changes
/// nothing but which of two gaps on one raster cell writes it.
fn fill_world_gaps(
    plates: &mut [Plate],
    out: &mut Composite,
    n: usize,
    rule: &GapRule,
    feet: &[Footprint],
    gaps: &[usize],
) {
    let w = n as f64;
    let wrap = |k: i64| k.rem_euclid(n as i64) as usize;
    // Every gap is placed before any is written, so a hole is judged on the
    // floor as gathered and new seafloor never passes for a hole's rim.
    let mut placed = Vec::with_capacity(gaps.len());
    for &c in gaps {
        let (i, j) = ((c % n) as i64, (c / n) as i64);
        let (x, z) = (i as f64 + 0.5, j as f64 + 0.5);
        let hole = plates.iter().enumerate().find_map(|(p, plate)| {
            feet[p]
                .images(x, z)
                .find(|&(ix, iz)| {
                    let (bx, bz) = plate.to_local(ix, iz);
                    plate
                        .cell_at(bx, bz)
                        .is_some_and(|l| plate.local.ocean_hole(l).is_some())
                })
                .map(|at| (p, at))
        });
        let mut nearest: Option<(i64, usize)> = None;
        if hole.is_none() {
            for dj in -GAP_NEAREST_CELLS..=GAP_NEAREST_CELLS {
                for di in -GAP_NEAREST_CELLS..=GAP_NEAREST_CELLS {
                    let s = wrap(j + dj) * n + wrap(i + di);
                    let d = di * di + dj * dj;
                    if out.local[s] != NO_CELL
                        && d <= GAP_NEAREST_CELLS * GAP_NEAREST_CELLS
                        && nearest.is_none_or(|b| d < b.0)
                    {
                        nearest = Some((d, s));
                    }
                }
            }
        }
        let beside = nearest.map(|(_, s)| {
            let p = usize::from(out.plate_id[s]);
            let plate = &plates[p];
            let (gx, gz) = {
                let (bx, bz) = plate.cell_centre(out.local[s]);
                plate.to_global(bx, bz)
            };
            (
                p,
                (
                    gx + torus::wrap_offset(gx, x, w),
                    gz + torus::wrap_offset(gz, z, w),
                ),
            )
        });
        let (p, at) = hole
            .or(beside)
            .unwrap_or_else(|| gap_target(plates, feet, x, z));
        let plate = &plates[p];
        let (bx, bz) = plate.to_local(at.0, at.1);
        let l = plate.cell_at(bx, bz).unwrap_or(NO_CELL);
        let birth = if l == NO_CELL {
            rule.birth_new
        } else {
            plate.local.ocean_hole(l).unwrap_or(rule.birth_new)
        };
        placed.push((c, p, l, birth));
    }
    for (c, p, l, birth) in placed {
        // Two gaps can land on one raster cell; the first wrote it.
        if l != NO_CELL && !plates[p].local.owned[l] {
            plates[p].local.make_ocean(l, rule.thickness, birth);
        }
        out.plate_id[c] = plates[p].rank;
        out.local[c] = l;
        // Read again from the plate by `refresh` unless no raster held it.
        out.thickness[c] = rule.thickness;
        out.birth[c] = rule.birth_new;
    }
}

/// Closes suture holes. Where two continents meet at an angle the suture is a
/// staircase, and the gather leaves uncovered cells and slits at its steps. The
/// gap rule fills them with new oceanic crust: thin holes inside a collision
/// belt, which the collision rule skips and the margin taper treats as a coast.
/// Every 4-connected oceanic patch of at most `MAX_SUTURE_HOLE_FRAC` of the
/// domain that does not touch the domain border becomes continental crust of the owning
/// plates instead. A rift ocean opens along the whole split line, so it reaches
/// the open sea and is never a hole. Patches are found in row-major order by an
/// iterative flood. Every cell is chosen from the composite as gathered, so the
/// result does not depend on the visit order.
// note: same enclosed-patch flood as `crust::explain_enclosed_water`, which
// floods elevations on the full grid; two uses, so no shared helper.
fn heal_sutures(plates: &mut [Plate], comp: &mut Composite, n: usize, rule: &GapRule) {
    let cap = ((MAX_SUTURE_HOLE_FRAC * (n * n) as f64) as usize).max(MIN_SUTURE_HOLE_CELLS);
    let mut seen = vec![false; n * n];
    let mut enclosed = Vec::new();
    let (mut stack, mut cells) = (Vec::new(), Vec::new());
    for start in 0..n * n {
        if seen[start] || comp.crust_type[start] != OCEANIC {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        cells.clear();
        let mut open = false;
        while let Some(c) = stack.pop() {
            let (i, j) = (c % n, c / n);
            open |= i == 0 || j == 0 || i + 1 == n || j + 1 == n || comp.local[c] == NO_CELL;
            if cells.len() <= cap {
                cells.push(c);
            }
            let neighbours = [
                (i > 0).then(|| c - 1),
                (i + 1 < n).then(|| c + 1),
                (j > 0).then(|| c - n),
                (j + 1 < n).then(|| c + n),
            ];
            for nc in neighbours.into_iter().flatten() {
                if !seen[nc] && comp.crust_type[nc] == OCEANIC {
                    seen[nc] = true;
                    stack.push(nc);
                }
            }
        }
        if !open && cells.len() <= cap {
            enclosed.extend_from_slice(&cells);
        }
    }
    // A one-cell channel between continental crust that has stayed that narrow
    // for `SUTURE_CHANNEL_AGE_MYR` is a suture too: two continents stopped a
    // cell apart. A rift ocean is wider than one cell long before that age.
    let old = rule.birth_new - SUTURE_CHANNEL_AGE_MYR;
    for c in 0..n * n {
        let (i, j) = (c % n, c / n);
        let inside = i > 0 && j > 0 && i + 1 < n && j + 1 < n;
        if !inside
            || comp.crust_type[c] != OCEANIC
            || comp.local[c] == NO_CELL
            || comp.birth[c] > old
        {
            continue;
        }
        let continental = |nc: usize| comp.crust_type[nc] == CONTINENTAL;
        if (continental(c - 1) && continental(c + 1)) || (continental(c - n) && continental(c + n))
        {
            enclosed.push(c);
        }
    }
    close_holes(plates, comp, n, rule, enclosed);
}

/// `heal_sutures` on the torus: every wrapped 4-connected oceanic patch of at
/// most `cap` cells with no cell left unfilled (`NO_CELL`) heals where its
/// floor is old (young floor only in specks), and so does
/// every old one-cell channel between the continents of two plates, wherever
/// it lies.
fn heal_wrapped(plates: &mut [Plate], comp: &mut Composite, n: usize, rule: &GapRule, cap: usize) {
    let water: Vec<bool> = comp.crust_type.iter().map(|&t| t == OCEANIC).collect();
    let (label, count) = torus::components(&water, n);
    let (mut size, mut open) = (vec![0usize; count as usize], vec![false; count as usize]);
    for (c, &lab) in label.iter().enumerate().take(n * n) {
        if let Some(k) = (lab != u32::MAX).then_some(lab as usize) {
            size[k] += 1;
            open[k] |= comp.local[c] == NO_CELL;
        }
    }
    // A patch of floor older than `SUTURE_CHANNEL_AGE_MYR` heals up to `cap`:
    // a remnant basin of a closing ocean is old floor. Young floor enclosed by
    // land heals only in specks of `MIN_SUTURE_HOLE_CELLS` (the slits of a
    // suture's staircase); a longer patch is a rift opening between pieces of
    // a breaking continent and stays sea, where healing it would weld the
    // pieces back together step after step.
    let old = rule.birth_new - SUTURE_CHANNEL_AGE_MYR;
    let mut enclosed: Vec<usize> = (0..n * n)
        .filter(|&c| {
            let k = label[c] as usize;
            let limit = if comp.birth[c] <= old {
                cap
            } else {
                MIN_SUTURE_HOLE_CELLS
            };
            label[c] != u32::MAX && !open[k] && size[k] <= limit
        })
        .collect();
    for c in 0..n * n {
        if comp.crust_type[c] != OCEANIC || comp.local[c] == NO_CELL || comp.birth[c] > old {
            continue;
        }
        let [w, e, north, south] = torus::neighbours4(c, n);
        let continental = |nc: usize| comp.crust_type[nc] == CONTINENTAL;
        // A suture channel lies between two continents. Between two coasts of
        // one plate it is an inlet of that coastline, which the gather never
        // opens, and closing those step after step would fill every bay.
        let channel = |a: usize, b: usize| {
            continental(a) && continental(b) && comp.plate_id[a] != comp.plate_id[b]
        };
        if channel(w, e) || channel(north, south) {
            enclosed.push(c);
        }
    }
    close_holes(plates, comp, n, rule, enclosed);
}

/// Turns every `enclosed` cell into continental crust of its owning plate.
fn close_holes(
    plates: &mut [Plate],
    comp: &mut Composite,
    n: usize,
    rule: &GapRule,
    enclosed: Vec<usize>,
) {
    // A healed cell joins the crust around it: the mean thickness of its
    // continental 4-neighbours and the memory of the thickest one (the first in
    // W, E, N, S order on a tie), so a hole closed inside a belt is belt. A cell
    // with no continental neighbour (the inside of a remnant basin) is plain
    // crust. Every fill is read before any is written.
    let fills: Vec<(usize, f64, Option<usize>)> = enclosed
        .into_iter()
        .map(|c| {
            let mut rim = (0.0, 0usize, None::<usize>);
            // West, east, north, south: off the border, c - 1, c + 1, c - n, c + n.
            for nc in torus::neighbours4(c, n) {
                if comp.crust_type[nc] != CONTINENTAL {
                    continue;
                }
                rim.0 += comp.thickness[nc];
                rim.1 += 1;
                if rim.2.is_none_or(|d| comp.thickness[nc] > comp.thickness[d]) {
                    rim.2 = Some(nc);
                }
            }
            let thickness = if rim.1 == 0 {
                rule.suture_thickness
            } else {
                rim.0 / rim.1 as f64
            };
            // Only crust at least `suture_thickness` thick carries belt memory:
            // a hole closed inside thinned crust is plain thinned crust.
            (
                c,
                thickness,
                rim.2.filter(|_| thickness >= rule.suture_thickness),
            )
        })
        .collect();
    let memory: Vec<Memory> = fills
        .iter()
        .map(|&(_, _, donor)| {
            donor.map_or(Memory::default(), |d| Memory {
                event: comp.event[d],
                orogeny: comp.orogeny[d],
                orogeny_t: comp.orogeny_t[d],
                deform_t: comp.deform_t[d],
                strain: comp.strain[d],
                fold: comp.fold[d],
                shortening_km: comp.shortening_km[d],
                cover: comp.cover[d],
                belt_pos: comp.belt_pos[d],
                belt_fill: comp.belt_fill[d],
            })
        })
        .collect();
    for (&(c, thickness, _), m) in fills.iter().zip(&memory) {
        let Memory {
            event,
            orogeny,
            orogeny_t,
            deform_t,
            strain,
            fold,
            shortening_km,
            cover,
            belt_pos,
            belt_fill,
        } = *m;
        // Plates are stored in rank order, so a plate id indexes `plates`.
        let plate = &mut plates[usize::from(comp.plate_id[c])];
        let l = comp.local[c];
        plate.continental = true;
        let body_fold = plate.axial_to_body(fold);
        let local = &mut plate.local;
        local.crust_type[l] = CONTINENTAL;
        local.thickness[l] = thickness;
        local.birth[l] = rule.suture_birth;
        local.event[l] = event;
        local.orogeny[l] = orogeny;
        local.orogeny_t[l] = orogeny_t;
        local.deform_t[l] = deform_t;
        local.strain[l] = strain;
        local.fold[l] = body_fold;
        local.shortening_km[l] = shortening_km;
        local.cover[l] = cover;
        local.belt_pos[l] = belt_pos;
        local.belt_fill[l] = belt_fill;
        comp.crust_type[c] = CONTINENTAL;
        comp.thickness[c] = thickness;
        comp.birth[c] = rule.suture_birth;
        comp.event[c] = event;
        comp.orogeny[c] = orogeny;
        comp.orogeny_t[c] = orogeny_t;
        comp.deform_t[c] = deform_t;
        comp.strain[c] = strain;
        comp.fold[c] = fold;
        comp.shortening_km[c] = shortening_km;
        comp.cover[c] = cover;
        comp.belt_pos[c] = belt_pos;
        comp.belt_fill[c] = belt_fill;
    }
}

/// The plate memory a healed suture cell takes from its donor (global fold
/// angle); all zero without a donor.
#[derive(Clone, Copy, Default)]
struct Memory {
    event: u16,
    orogeny: u8,
    orogeny_t: f64,
    deform_t: f64,
    strain: f64,
    fold: f64,
    shortening_km: f64,
    cover: f64,
    belt_pos: f64,
    belt_fill: f64,
}

/// Writes new oceanic crust at global (x, z) into the plate with the nearest owned
/// local cell within two cells (ties to the lower rank), falling back to the plate
/// whose pivot is nearest. Returns the plate index and the written raster index
/// (`NO_CELL` if the point falls outside that plate's raster).
fn fill_gap(plates: &mut [Plate], x: f64, z: f64, thickness: f64, birth: f64) -> (usize, usize) {
    let mut best: Option<(f64, usize)> = None;
    for (p, plate) in plates.iter().enumerate() {
        let (bx, bz) = plate.to_local(x, z);
        if let Some(d) = plate.nearest_owned(bx, bz)
            && best.is_none_or(|b| d < b.0)
        {
            best = Some((d, p));
        }
    }
    let p = best.map_or_else(
        || {
            let mut nearest = (f64::INFINITY, 0);
            for (p, plate) in plates.iter().enumerate().filter(|(_, pl)| !pl.removed) {
                let (px, pz) = plate.pivot_global();
                let d = (px - x) * (px - x) + (pz - z) * (pz - z);
                if d < nearest.0 {
                    nearest = (d, p);
                }
            }
            nearest.1
        },
        |b| b.1,
    );
    let plate = &mut plates[p];
    let (bx, bz) = plate.to_local(x, z);
    let Some(l) = plate.cell_at(bx, bz) else {
        return (p, NO_CELL);
    };
    plate.local.make_ocean(l, thickness, birth);
    (p, l)
}

/// Where `fill_gap`'s rule puts new seafloor for the world gap at (x, z), as
/// the plate and the image of the point in it: each plate is searched at
/// every image of the point in its footprint; failing that, the nearest pivot
/// among plates whose raster holds an image (`covering_pivot`); failing that,
/// the plate whose pivot is nearest across the seam, at the image nearest that
/// pivot.
fn gap_target(plates: &[Plate], feet: &[Footprint], x: f64, z: f64) -> (usize, (f64, f64)) {
    let mut best: Option<(f64, usize, (f64, f64))> = None;
    for (p, plate) in plates.iter().enumerate() {
        for at in feet[p].images(x, z) {
            let (bx, bz) = plate.to_local(at.0, at.1);
            if let Some(d) = plate.nearest_owned(bx, bz)
                && best.is_none_or(|b| d < b.0)
            {
                best = Some((d, p, at));
            }
        }
    }
    best.or_else(|| covering_pivot(plates, feet, x, z))
        .map_or_else(
            || {
                let mut nearest = (f64::INFINITY, 0, (x, z));
                for (p, plate) in plates.iter().enumerate().filter(|(_, pl)| !pl.removed) {
                    let (px, pz) = plate.pivot_global();
                    let w = plate.period.unwrap_or(f64::INFINITY);
                    let (dx, dz) = (torus::wrap_offset(px, x, w), torus::wrap_offset(pz, z, w));
                    let d = dx * dx + dz * dz;
                    if d < nearest.0 {
                        nearest = (d, p, (px + dx, pz + dz));
                    }
                }
                (nearest.1, nearest.2)
            },
            |b| (b.1, b.2),
        )
}

/// For a world gap with no owned cell within `GAP_SEARCH_CELLS`: the plate,
/// among those with an image of (x, z) inside their raster, whose pivot is
/// nearest that image (ties to the lower rank), with that image, so the new
/// seafloor has a raster cell to go to. `None` when no raster holds the
/// point. Without this a patch no plate is near stays unfilled step after
/// step, bounded by the raster edge of the plate nearest by pivot.
fn covering_pivot(
    plates: &[Plate],
    feet: &[Footprint],
    x: f64,
    z: f64,
) -> Option<(f64, usize, (f64, f64))> {
    let mut best: Option<(f64, usize, (f64, f64))> = None;
    for (p, plate) in plates.iter().enumerate().filter(|(_, pl)| !pl.removed) {
        for at in feet[p].images(x, z) {
            let (bx, bz) = plate.to_local(at.0, at.1);
            if plate.cell_at(bx, bz).is_none() {
                continue;
            }
            let (px, pz) = plate.pivot_global();
            let d = (at.0 - px) * (at.0 - px) + (at.1 - pz) * (at.1 - pz);
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, p, at));
            }
        }
    }
    best
}

/// Moves the local cells of plate `from` flagged in `take` into plate `to` (a
/// terrane docking, D-02). Every `to` raster cell around the terrane gathers at
/// `to_local`: when its centre falls on a taken, owned cell of `from`, it gets a
/// copy of that cell's crust and memory, so the terrane arrives without holes
/// (RESEARCH Pattern 2). Then every taken cell is released from `from`. Returns
/// the `to` raster indices written, in raster order. On the world path the
/// terrane arrives at its image nearest `to`'s pivot, and `to`'s raster grows
/// first when the terrane reaches past it, so earlier raster indices of `to`
/// no longer apply.
pub(super) fn transfer(plates: &mut [Plate], from: usize, to: usize, take: &[bool]) -> Vec<usize> {
    assert_ne!(from, to, "a plate cannot accrete onto itself");
    let (src, dst) = if from < to {
        let (a, b) = plates.split_at_mut(to);
        (&mut a[from], &mut b[0])
    } else {
        let (a, b) = plates.split_at_mut(from);
        (&mut b[0], &mut a[to])
    };
    let taken: Vec<usize> = (0..take.len())
        .filter(|&l| take[l] && src.local.owned[l])
        .collect();
    let (mut lo, mut hi) = (
        (f64::INFINITY, f64::INFINITY),
        (f64::NEG_INFINITY, f64::NEG_INFINITY),
    );
    for &l in &taken {
        let (bx, bz) = src.cell_centre(l);
        let (x, z) = src.to_global(bx, bz);
        lo = (lo.0.min(x), lo.1.min(z));
        hi = (hi.0.max(x), hi.1.max(z));
    }
    let mut written = Vec::new();
    if taken.is_empty() {
        return written;
    }
    // Whole periods that move the terrane to its image nearest the receiving
    // plate (none per tile).
    let shift = dst.period.map_or((0.0, 0.0), |w| {
        let (px, pz) = dst.pivot_global();
        let whole = |c: f64, p: f64| ((p - c - torus::wrap_offset(c, p, w)) / w).round() * w;
        (
            whole(0.5 * (lo.0 + hi.0), px),
            whole(0.5 * (lo.1 + hi.1), pz),
        )
    });
    let (lo, hi) = (
        (lo.0 + shift.0, lo.1 + shift.1),
        (hi.0 + shift.0, hi.1 + shift.1),
    );
    // The terrane's bounding box in the receiving raster, padded by two cells.
    let corners =
        [(lo.0, lo.1), (hi.0, lo.1), (lo.0, hi.1), (hi.0, hi.1)].map(|(x, z)| dst.to_local(x, z));
    let body = |axis: fn(&(f64, f64)) -> f64| {
        let lo = corners.iter().map(axis).fold(f64::INFINITY, f64::min);
        let hi = corners.iter().map(axis).fold(f64::NEG_INFINITY, f64::max);
        (lo.floor() as i64 - 2, hi.floor() as i64 + 2)
    };
    let (body_cols, body_rows) = (body(|c| c.0), body(|c| c.1));
    if let Some(w) = dst.period {
        dst.grow_to(body_cols, body_rows, w as usize);
    }
    let (w, h) = (dst.local.w as i64, dst.local.h as i64);
    let span = |(first, last): (i64, i64), origin: i64, len: i64| {
        (first - origin).max(0)..=(last - origin).min(len - 1)
    };
    let cols = span(body_cols, dst.local.ox, w);
    let rows = span(body_rows, dst.local.oz, h);
    for lj in rows {
        for li in cols.clone() {
            let l = (lj * w + li) as usize;
            let (bx, bz) = dst.cell_centre(l);
            let (x, z) = dst.to_global(bx, bz);
            let (sx, sz) = src.to_local(x - shift.0, z - shift.1);
            if let Some(s) = src.cell_at(sx, sz)
                && take[s]
                && src.local.owned[s]
            {
                dst.local.copy_cell(l, &src.local, s);
                written.push(l);
            }
        }
    }
    for l in taken {
        src.local.owned[l] = false;
    }
    written
}

/// Continental fraction, 0..=1, of every cell of a world composite: the owning
/// plate's `continental_sdf` sampled bilinearly at the cell centre's body
/// point and mapped to 0..1 across one cell around the outline. Because the
/// reference is never resampled, a coast stays one cell wide however far the
/// plate has turned. A cell no plate could fill reads its crust type.
pub(super) fn continental_fraction(plates: &[Plate], comp: &Composite, n: usize) -> Vec<f64> {
    let sdf: Vec<Option<Vec<f64>>> = plates
        .iter()
        .map(|plate| plate.continental.then(|| plate.continental_sdf()))
        .collect();
    (0..n * n)
        .map(|c| {
            let p = usize::from(comp.plate_id[c]);
            let l = comp.local[c];
            let crust = f64::from(u8::from(comp.crust_type[c] == CONTINENTAL));
            let (Some(field), false) = (&sdf[p], l == NO_CELL) else {
                return crust;
            };
            let plate = &plates[p];
            // The image of the cell centre beside the raster cell it gathered.
            let (cx, cz) = plate.cell_centre(l);
            let (gx, gz) = plate.to_global(cx, cz);
            let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
            let w = plate.period.unwrap_or(f64::INFINITY);
            let at = (
                gx + torus::wrap_offset(gx, x, w),
                gz + torus::wrap_offset(gz, z, w),
            );
            let (bx, bz) = plate.to_local(at.0, at.1);
            (0.5 - plate.bilinear(field, bx, bz)).clamp(0.0, 1.0)
        })
        .collect()
}

/// Overlap rule with ties to (plate rank, cell index); `candidates` is in rank
/// order. Consumes every loser's local cell and returns the winner. On the
/// world, `incumbent` is the plate that held the cell in the previous
/// composite: between oceanic crust it keeps the cell, so a plate moving into
/// another's ocean floor goes down under it whatever the ages, and a speck of
/// young floor cannot plough through older floor of another plate.
fn resolve(
    plates: &mut [Plate],
    candidates: &[(usize, usize)],
    incumbent: Option<u8>,
) -> (usize, usize) {
    let continental = candidates
        .iter()
        .copied()
        .find(|&(p, l)| plates[p].local.crust_type[l] == CONTINENTAL);
    let held = || {
        incumbent.and_then(|rank| {
            candidates
                .iter()
                .copied()
                .find(|&(p, _)| plates[p].rank == rank)
        })
    };
    let winner = continental.or_else(held).unwrap_or_else(|| {
        let mut best = candidates[0];
        for &(p, l) in &candidates[1..] {
            if plates[p].local.birth[l] > plates[best.0].local.birth[best.1] {
                best = (p, l);
            }
        }
        best
    });
    for &(p, l) in candidates {
        if (p, l) != winner {
            plates[p].local.owned[l] = false;
        }
    }
    winner
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4.8 km coarse cell, the world grid's.
    const CELL_M: f64 = 4800.0;

    fn cell(i: usize, j: usize, crust_type: u8, birth: f64) -> Cell {
        let thickness = if crust_type == CONTINENTAL {
            35_000.0
        } else {
            7000.0
        };
        Cell {
            i,
            j,
            crust_type,
            thickness,
            birth,
        }
    }

    /// Continental cells over world columns `cols` and rows `rows`, each taken
    /// modulo `n`, so a range past `n` crosses the seam.
    fn block(
        n: usize,
        cols: std::ops::Range<usize>,
        rows: std::ops::Range<usize>,
    ) -> Vec<(usize, usize)> {
        rows.flat_map(|j| cols.clone().map(move |i| (i % n, j % n)))
            .collect()
    }

    /// A world plate of continental crust on `cells`.
    fn land(rank: u8, n: usize, cells: &[(usize, usize)]) -> Plate {
        let cells: Vec<Cell> = cells
            .iter()
            .map(|&(i, j)| cell(i, j, CONTINENTAL, -500.0))
            .collect();
        Plate::new_wrapped(rank, n, &cells)
    }

    /// A world plate of young ocean on every cell not in `except`. Its floor is
    /// younger than any gap fill in these tests, so it wins every oceanic
    /// overlap and the moving plates never grow ocean of their own.
    fn ocean(rank: u8, n: usize, except: &[(usize, usize)]) -> Plate {
        let mut taken = vec![false; n * n];
        for &(i, j) in except {
            taken[j * n + i] = true;
        }
        let cells: Vec<Cell> = (0..n * n)
            .filter(|&c| !taken[c])
            .map(|c| cell(c % n, c / n, OCEANIC, 1.0e9))
            .collect();
        Plate::new_wrapped(rank, n, &cells)
    }

    fn rule(t: f64) -> GapRule {
        GapRule {
            edge_band: 0.0,
            thickness: 7000.0,
            birth_new: t,
            birth_edge: t,
            suture_thickness: 35_000.0,
            suture_birth: -500.0,
        }
    }

    fn compose(plates: &mut [Plate], n: usize, t: f64) -> Composite {
        composite_wrapped(plates, n, &rule(t), suture_hole_cap_cells(CELL_M), None)
    }

    fn continental_cells(comp: &Composite) -> usize {
        comp.crust_type
            .iter()
            .filter(|&&t| t == CONTINENTAL)
            .count()
    }

    fn reference_continent(plate: &Plate) -> Vec<(u64, u64)> {
        plate
            .continental_cells()
            .into_iter()
            .map(|(x, z)| (x.to_bits(), z.to_bits()))
            .collect()
    }

    /// Every field of two composites, bit for bit.
    fn assert_same(a: &Composite, b: &Composite) {
        assert_eq!(a.plate_id, b.plate_id);
        assert_eq!(a.crust_type, b.crust_type);
        assert_eq!(a.event, b.event);
        assert_eq!(a.orogeny, b.orogeny);
        for (x, y) in [
            (&a.thickness, &b.thickness),
            (&a.birth, &b.birth),
            (&a.orogeny_t, &b.orogeny_t),
            (&a.strain, &b.strain),
            (&a.fold, &b.fold),
            (&a.cover, &b.cover),
        ] {
            assert!(x.iter().zip(y).all(|(p, q)| p.to_bits() == q.to_bits()));
        }
    }

    #[test]
    fn a_plate_translated_by_one_domain_width_is_bit_identical() {
        let n = 48;
        let square = block(n, 40..52, 10..22);
        let mut plates = vec![ocean(0, n, &square), land(1, n, &square)];
        let start = compose(&mut plates, n, 1.0);
        for (dx, dz) in [(48.0, 0.0), (0.0, -48.0), (-48.0, 48.0)] {
            plates[1].advance(0.0, dx, dz);
            assert_eq!(plates[1].tx.to_bits(), 0.0f64.to_bits(), "({dx},{dz})");
            assert_eq!(plates[1].tz.to_bits(), 0.0f64.to_bits(), "({dx},{dz})");
            assert_same(&compose(&mut plates, n, 1.0), &start);
        }
    }

    /// Covers seafloor age at a spreading ridge. Two plates of ocean floor
    /// older than the history split along x = 30 of a 60-cell torus and
    /// spread at one cell a step to each side, turning slightly in opposite
    /// senses so their rasters sample the world grid obliquely. After 12
    /// steps of 1 Myr, along every row away from the north-south seam the
    /// floor is youngest at the ridge,
    /// within one step of 0 Myr, and grows older with distance on both sides
    /// out to the floor older than the history (a dip of at most one step is
    /// allowed): no young speck sits inside older floor.
    #[test]
    fn seafloor_age_grows_away_from_a_spreading_ridge_on_both_sides() {
        let n = 60;
        let old = |cols: std::ops::Range<usize>| -> Vec<Cell> {
            cols.flat_map(|i| (0..n).map(move |j| cell(i, j, OCEANIC, -100.0)))
                .collect()
        };
        let mut plates = vec![
            Plate::new_wrapped(0, n, &old(0..30)),
            Plate::new_wrapped(1, n, &old(30..60)),
        ];
        let steps = 12;
        let mut comp = compose(&mut plates, n, 0.0);
        for step in 0..steps {
            plates[0].advance(0.01, -1.0, 0.0);
            plates[1].advance(-0.01, 1.0, 0.0);
            comp = compose(&mut plates, n, f64::from(step + 1));
        }
        let t_end = f64::from(steps);
        // Each plate is a full-height band, so turning shears it against its
        // own image across the north-south seam and opens floor there; rows
        // near that seam are left out.
        for j in 10..50 {
            let age: Vec<f64> = (0..n).map(|i| t_end - comp.birth[j * n + i]).collect();
            // The ridge: the row's youngest cell away from the converging seam.
            let ridge = (10..50)
                .min_by(|&a, &b| age[a].total_cmp(&age[b]))
                .expect("cells");
            assert!(age[ridge] <= 1.0, "row {j}: ridge age {}", age[ridge]);
            let young = |i: usize| age[i] < t_end;
            for i in ridge + 1..50 {
                if !young(i) {
                    break;
                }
                assert!(age[i] + 1.0 >= age[i - 1], "row {j} east: {age:?}");
            }
            for i in (10..ridge).rev() {
                if !young(i) {
                    break;
                }
                assert!(age[i] + 1.0 >= age[i + 1], "row {j} west: {age:?}");
            }
            assert!(
                age[ridge + 8] >= 4.0 && age[ridge - 8] >= 4.0,
                "row {j}: {age:?}"
            );
        }
    }

    /// Covers coherent plate ownership on the world: a 2 x 2 speck of young
    /// ocean floor on its own plate, moving a cell a step through another
    /// plate's older floor, goes down under that floor within two steps
    /// instead of ploughing a trail of new seafloor behind it.
    #[test]
    fn a_young_speck_does_not_plough_through_older_floor() {
        let n = 60;
        let speck = block(n, 20..22, 30..32);
        let mut taken = vec![false; n * n];
        for &(i, j) in &speck {
            taken[j * n + i] = true;
        }
        let floor: Vec<Cell> = (0..n * n)
            .filter(|&c| !taken[c])
            .map(|c| cell(c % n, c / n, OCEANIC, -100.0))
            .collect();
        let young: Vec<Cell> = speck
            .iter()
            .map(|&(i, j)| cell(i, j, OCEANIC, 0.0))
            .collect();
        let mut plates = vec![
            Plate::new_wrapped(0, n, &floor),
            Plate::new_wrapped(1, n, &young),
        ];
        let mut last = composite_wrapped(&mut plates, n, &rule(0.0), 12, None);
        for step in 1..=10 {
            plates[1].advance(0.0, 1.0, 0.0);
            last = composite_wrapped(
                &mut plates,
                n,
                &rule(f64::from(step)),
                12,
                Some(&last.plate_id),
            );
        }
        assert!(!last.plate_id.contains(&1), "the speck survived");
        let formed = last.birth.iter().filter(|&&b| b > 0.0).count();
        assert!(formed < 8, "{formed} cells of new floor");
    }

    #[test]
    fn a_plate_crossing_the_seam_keeps_its_full_area() {
        let n = 64;
        let square = block(n, 50..60, 20..30);
        let mut plates = vec![ocean(0, n, &square), land(1, n, &square)];
        let reference = reference_continent(&plates[1]);
        // 300 steps cross the east-west seam about twice and the north-south
        // seam once.
        for step in 0..300 {
            plates[1].advance(0.0, 0.37, 0.23);
            let comp = compose(&mut plates, n, step as f64);
            assert_eq!(continental_cells(&comp), 100, "step {step}");
            let on_plate = (0..n * n)
                .filter(|&c| comp.plate_id[c] == 1 && comp.crust_type[c] == CONTINENTAL)
                .count();
            assert_eq!(on_plate, 100, "step {step}");
        }
        assert_eq!(reference_continent(&plates[1]), reference);
    }

    /// Mean width, in cells, of the band between 10 % and 90 % continental
    /// along an outline `length` cells long: the cells in the band over the
    /// length. A coast resolved to one cell gives about 0.8 at any angle, and a
    /// blurred one proportionally more.
    fn transition_width(fraction: &[f64], length: f64) -> f64 {
        let band = fraction.iter().filter(|&&f| f > 0.1 && f < 0.9).count();
        band as f64 / length
    }

    #[test]
    fn a_spinning_circle_keeps_its_outline() {
        let n = 96;
        let centre = (48.0, 48.0);
        let disc: Vec<(usize, usize)> = (0..n * n)
            .map(|c| (c % n, c / n))
            .filter(|&(i, j)| {
                let (x, z) = (i as f64 + 0.5 - centre.0, j as f64 + 0.5 - centre.1);
                x * x + z * z < 20.0 * 20.0
            })
            .collect();
        let mut plates = vec![ocean(0, n, &disc), land(1, n, &disc)];
        let reference = reference_continent(&plates[1]);
        let start = compose(&mut plates, n, 0.0);
        let mut widest = 0.0f64;
        // New seafloor stays age 0, so no notch in the pixel outline is ever an
        // old channel for `heal_sutures` to close.
        for _ in 0..180 {
            plates[1].advance(2.0f64.to_radians(), 0.0, 0.0);
            let comp = compose(&mut plates, n, 0.0);
            let fraction = continental_fraction(&plates, &comp, n);
            let width = transition_width(&fraction, 2.0 * std::f64::consts::PI * 20.0);
            widest = widest.max(width);
        }
        assert!(widest <= 1.0, "transition width {widest} cells");
        let end = compose(&mut plates, n, 0.0);
        assert_eq!(end.crust_type, start.crust_type);
        assert_eq!(reference_continent(&plates[1]), reference);
    }

    #[test]
    fn plates_overlapping_at_the_seam_resolve_as_in_the_interior() {
        let n = 64;
        let compose_at = |offset: usize| {
            let a = block(n, 20 + offset..30 + offset, 20 + offset..30 + offset);
            let b = block(n, 25 + offset..35 + offset, 25 + offset..35 + offset);
            let mut plates = vec![land(0, n, &a), land(1, n, &b), ocean(2, n, &[])];
            compose(&mut plates, n, 1.0)
        };
        let inside = compose_at(0);
        let seam = compose_at(32);
        // The overlap is lower rank's in the interior.
        assert_eq!(inside.plate_id[27 * n + 27], 0);
        for c in 0..n * n {
            let (i, j) = (c % n, c / n);
            let moved = ((j + 32) % n) * n + (i + 32) % n;
            assert_eq!(seam.plate_id[moved], inside.plate_id[c], "cell {c}");
            assert_eq!(seam.crust_type[moved], inside.crust_type[c], "cell {c}");
        }
    }

    #[test]
    fn accretion_past_the_raster_edge_grows_it_without_shifting_cells() {
        let n = 64;
        let mut plates = vec![
            land(0, n, &block(n, 10..20, 10..20)),
            ocean(1, n, &block(n, 10..32, 10..20)),
            land(2, n, &block(n, 20..32, 10..20)),
        ];
        let body_x_end = |plate: &Plate| plate.local.ox + plate.local.w as i64;
        assert!(
            body_x_end(&plates[0]) < 32,
            "the terrane starts inside the raster"
        );
        let before: Vec<((f64, f64), f64)> = (0..plates[0].local.owned.len())
            .filter(|&l| plates[0].local.owned[l])
            .map(|l| (plates[0].cell_centre(l), plates[0].local.thickness[l]))
            .collect();
        let take = plates[2].local.owned.clone();
        let written = transfer(&mut plates, 2, 0, &take);
        assert_eq!(written.len(), 120);
        assert!(body_x_end(&plates[0]) >= 32, "the raster grew");
        for &((bx, bz), thickness) in &before {
            let l = plates[0].cell_at(bx, bz).expect("inside");
            assert!(plates[0].local.owned[l]);
            assert_eq!(plates[0].cell_centre(l), (bx, bz));
            assert_eq!(plates[0].local.thickness[l], thickness);
        }
        let comp = compose(&mut plates, n, 1.0);
        for (i, j) in block(n, 10..32, 10..20) {
            assert_eq!(comp.plate_id[j * n + i], 0, "({i},{j})");
            assert_eq!(comp.crust_type[j * n + i], CONTINENTAL, "({i},{j})");
        }
    }

    #[test]
    fn a_plate_raster_is_sized_to_its_extent() {
        let n = 1280;
        // 405 x 405 cells, 10 % of the domain, across the seam.
        let side = 405;
        let plate = land(0, n, &block(n, 1100..1100 + side, 1000..1000 + side));
        let len = plate.local.owned.len();
        let bound = (side + 4 * GROW_MARGIN_CELLS) * (side + 4 * GROW_MARGIN_CELLS);
        assert!(len <= bound, "{len} raster cells for a {side}-cell plate");
        assert!(len * 8 < n * n, "{len} of {} domain cells", n * n);
    }

    #[test]
    fn healing_closes_suture_holes_and_keeps_inland_seas() {
        let n = 200;
        // A continent 160 cells across the east-west seam holding a 15 x 14
        // cell hole (4,838 km²) across the seam and a 66 x 66 cell sea
        // (100,362 km²).
        let continent = block(n, 150..310, 20..180);
        let hole = block(n, 193..208, 40..54);
        let sea = block(n, 220..286, 60..126);
        let mut water = vec![false; n * n];
        for &(i, j) in hole.iter().chain(&sea) {
            water[j * n + i] = true;
        }
        let cells: Vec<Cell> = continent
            .iter()
            .map(|&(i, j)| {
                let t = if water[j * n + i] {
                    OCEANIC
                } else {
                    CONTINENTAL
                };
                cell(i, j, t, -100.0)
            })
            .collect();
        let mut plates = vec![ocean(0, n, &continent), Plate::new_wrapped(1, n, &cells)];
        assert!(hole.len() < suture_hole_cap_cells(CELL_M));
        assert!(sea.len() > suture_hole_cap_cells(CELL_M));
        let comp = compose(&mut plates, n, 1.0);
        for (i, j) in hole {
            assert_eq!(comp.crust_type[j * n + i], CONTINENTAL, "hole ({i},{j})");
        }
        for (i, j) in sea {
            assert_eq!(comp.crust_type[j * n + i], OCEANIC, "sea ({i},{j})");
        }
    }
}
#[cfg(test)]
mod row_image_tests {
    use super::*;

    /// The torus gather lists a row's plate images once per row
    /// (`Footprint::row_images`); per cell they must be exactly the images
    /// `Footprint::images` yields, in the same order.
    #[test]
    fn row_images_give_each_cell_its_footprint_images() {
        let n = 64usize;
        let period = n as f64;
        let boxes = [
            ((-10.3, -5.2), (20.7, 70.1)),
            ((30.5, 50.0), (100.2, 140.9)),
            ((-70.0, -3.0), (-1.0, 10.0)),
            ((0.0, 0.0), (64.0, 64.0)),
            ((-0.5, 12.25), (128.5, 40.0)),
        ];
        for (lo, hi) in boxes {
            let whole = |v: f64| (v / period).floor() as i64;
            let foot = Footprint {
                lo,
                hi,
                kx: (whole(lo.0), whole(hi.0)),
                kz: (whole(lo.1), whole(hi.1)),
                period,
            };
            for j in 0..n {
                let z = j as f64 + 0.5;
                let mut rows = Vec::new();
                foot.row_images(0, z, &mut rows);
                for i in 0..n {
                    let x = i as f64 + 0.5;
                    let expected: Vec<(f64, f64)> = foot.images(x, z).collect();
                    let listed: Vec<(f64, f64)> = rows
                        .iter()
                        .filter(|r| r.cols.contains(&i) && x + r.dx >= r.lo && x + r.dx < r.hi)
                        .map(|r| (x + r.dx, r.z))
                        .collect();
                    assert_eq!(listed, expected, "cell ({i}, {j}) in box {lo:?}..{hi:?}");
                }
            }
        }
    }
}
