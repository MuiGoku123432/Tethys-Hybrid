//! Rigid plates with their own padded local rasters (RESEARCH Pattern 2). A plate
//! never resamples its crust: it moves as a rigid body (rotation `theta` about its
//! pivot, then translation), and the global composite is rebuilt every step by
//! gathering each global cell from every plate (Pitfall 1). Gaps become new
//! oceanic crust and overlaps consume crust by rule. Coordinates are coarse cells;
//! velocities are nominal mm/yr (km/Myr) and rotation rates rad/Myr.

use super::history::{CONTINENTAL, OCEANIC};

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
/// A raster is recentred when the domain preimage comes this close to its edge.
const RECENTRE_MARGIN_CELLS: f64 = 2.0;
/// Displacement fractions tried, in order, when a move would put continental crust
/// inside the edge band.
const WALL_SCALES: [f64; 4] = [1.0, 0.5, 0.25, 0.0];

/// A plate's crust in its own body frame. Local cell (li, lj) has its centre at
/// body coordinates (li + ox + 0.5, lj + oz + 0.5).
pub(super) struct Local {
    side: usize,
    ox: i64,
    oz: i64,
    pub(super) owned: Vec<bool>,
    pub(super) crust_type: Vec<u8>,
    pub(super) thickness: Vec<f64>,
    /// Formation time in history Myr (negative for crust older than the history),
    /// so a cell's age is `t - birth` and needs no per-step update.
    pub(super) birth: Vec<f64>,
    /// Geological memory (D-02): the event id (1..=255, 0 none) that last
    /// thickened, created or thinned the cell, its orogeny code (`EventKind::code`)
    /// and the history time of that touch in Myr. New crust has zeros.
    pub(super) event: Vec<u8>,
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
}

impl Local {
    /// A raster of `side` x `side` unowned cells with origin (ox, oz).
    fn empty(side: usize, ox: i64, oz: i64) -> Local {
        let len = side * side;
        Local {
            side,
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
    }
}

/// `deg` wrapped into [0, 180): axial angles, where 0 and 180 are one strike.
/// `rem_euclid` can round a tiny negative up to exactly 180, and adding 0 turns
/// -0 into 0.
pub(super) fn wrap_axial(deg: f64) -> f64 {
    let w = deg.rem_euclid(180.0) + 0.0;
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
        let mut local = Local::empty(side, -(pad as i64), -(pad as i64));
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
        let mut local = Local::empty(self.local.side, self.local.ox, self.local.oz);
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
        })
    }

    /// Raster index of the local cell containing body point (bx, bz), if inside.
    fn cell_at(&self, bx: f64, bz: f64) -> Option<usize> {
        let li = bx.floor() as i64 - self.local.ox;
        let lj = bz.floor() as i64 - self.local.oz;
        let side = self.local.side as i64;
        if li < 0 || lj < 0 || li >= side || lj >= side {
            return None;
        }
        Some(lj as usize * self.local.side + li as usize)
    }

    /// Body coordinates of the centre of raster cell `l`.
    pub(super) fn cell_centre(&self, l: usize) -> (f64, f64) {
        let side = self.local.side;
        (
            (l % side) as f64 + self.local.ox as f64 + 0.5,
            (l / side) as f64 + self.local.oz as f64 + 0.5,
        )
    }

    /// Nominal velocity (mm/yr) at global point (x, z): v + omega x r, with r in km
    /// from the pivot (planar Euler pole).
    pub(super) fn velocity_at(&self, x: f64, z: f64, km_per_cell: f64) -> (f64, f64) {
        let (px, pz) = self.pivot_global();
        let (rx, rz) = ((x - px) * km_per_cell, (z - pz) * km_per_cell);
        (self.vx - self.omega * rz, self.vz + self.omega * rx)
    }

    /// Largest displacement, in cells, of any domain point over `dt` Myr at the
    /// nominal motion: |v| dt plus |omega| dt times the farthest domain corner.
    pub(super) fn max_displacement(&self, dt: f64, n: f64, km_per_cell: f64) -> f64 {
        let (px, pz) = self.pivot_global();
        let reach = [(0.0, 0.0), (n, 0.0), (0.0, n), (n, n)]
            .iter()
            .map(|&(x, z)| ((x - px) * (x - px) + (z - pz) * (z - pz)).sqrt())
            .fold(0.0, f64::max);
        let speed = (self.vx * self.vx + self.vz * self.vz).sqrt();
        speed * dt / km_per_cell + self.omega.abs() * dt * reach
    }

    /// Body coordinates of every owned continental cell, in raster order.
    pub(super) fn continental_cells(&self) -> Vec<(f64, f64)> {
        (0..self.local.owned.len())
            .filter(|&l| self.local.owned[l] && self.local.crust_type[l] == CONTINENTAL)
            .map(|l| self.cell_centre(l))
            .collect()
    }

    /// The first of `WALL_SCALES` for which moving by (dtheta, dx, dz) times the
    /// scale puts no more continental cell centres within `band` cells of the
    /// domain border (Pitfall 2), and no more on another plate's continental crust
    /// (`free(x, z)` says whether a global point is open to this plate's
    /// continent), than stand there now. Continental crust is too buoyant to
    /// subduct, so a collision stops the plates instead of consuming crust; the
    /// collision rule keeps thickening at the nominal closing rate. Counting
    /// against the current pose keeps a sliver of docked terrane from freezing the
    /// plate, and 0 always passes.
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
                count.0 += usize::from(x.min(z).min(n - x).min(n - z) < band);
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

    /// Moves the plate rigidly: rotation about the moving pivot plus translation.
    pub(super) fn advance(&mut self, dtheta: f64, dx: f64, dz: f64) {
        self.theta += dtheta;
        self.cos_t = libm::cos(self.theta);
        self.sin_t = libm::sin(self.theta);
        self.tx += dx;
        self.tz += dz;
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
        let side = self.local.side as i64;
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
        let mut local = Local::empty(self.local.side, ox, oz);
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
        let side = self.local.side as i64;
        let mut best: Option<f64> = None;
        for lj in cj - GAP_SEARCH_CELLS..=cj + GAP_SEARCH_CELLS {
            for li in ci - GAP_SEARCH_CELLS..=ci + GAP_SEARCH_CELLS {
                if li < 0 || lj < 0 || li >= side || lj >= side {
                    continue;
                }
                let l = (lj * side + li) as usize;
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
    pub(super) plate_id: Vec<u8>,
    /// Raster index, in the owning plate, of the local cell each global cell
    /// gathered (`NO_CELL` if none). Rules write plate memory through it, so every
    /// write is a gather at `to_local` (RESEARCH Pattern 2).
    pub(super) local: Vec<usize>,
    pub(super) crust_type: Vec<u8>,
    pub(super) thickness: Vec<f64>,
    pub(super) birth: Vec<f64>,
    pub(super) event: Vec<u8>,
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
    pub(super) fn refresh(&mut self, plates: &[Plate]) {
        for c in 0..self.plate_id.len() {
            let l = self.local[c];
            if l == NO_CELL {
                continue;
            }
            let plate = &plates[usize::from(self.plate_id[c])];
            let local = &plate.local;
            self.crust_type[c] = local.crust_type[l];
            self.thickness[c] = local.thickness[l];
            self.birth[c] = local.birth[l];
            self.event[c] = local.event[l];
            self.orogeny[c] = local.orogeny[l];
            self.orogeny_t[c] = local.orogeny_t[l];
            self.deform_t[c] = local.deform_t[l];
            self.strain[c] = local.strain[l];
            self.fold[c] = plate.axial_to_global(local.fold[l]);
            self.shortening_km[c] = local.shortening_km[l];
            self.cover[c] = local.cover[l];
            self.belt_pos[c] = local.belt_pos[l];
            self.belt_fill[c] = local.belt_fill[l];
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
    let mut out = Composite {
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
    for j in 0..n {
        for i in 0..n {
            let (x, z) = (i as f64 + 0.5, j as f64 + 0.5);
            candidates.clear();
            for (p, plate) in plates.iter().enumerate() {
                let (bx, bz) = plate.to_local(x, z);
                if let Some(l) = plate.cell_at(bx, bz)
                    && plate.local.owned[l]
                {
                    candidates.push((p, l));
                }
            }
            let c = j * n + i;
            let (p, l) = match candidates.len() {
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
                _ => resolve(plates, &candidates),
            };
            let local = &plates[p].local;
            out.plate_id[c] = plates[p].rank;
            out.local[c] = l;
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
    heal_sutures(plates, &mut out, n, rule);
    out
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
    // A healed cell joins the crust around it: the mean thickness of its
    // continental 4-neighbours and the memory of the thickest one (the first in
    // W, E, N, S order on a tie), so a hole closed inside a belt is belt. A cell
    // with no continental neighbour (the inside of a remnant basin) is plain
    // crust. Every fill is read before any is written.
    let fills: Vec<(usize, f64, Option<usize>)> = enclosed
        .into_iter()
        .map(|c| {
            let mut rim = (0.0, 0usize, None::<usize>);
            for nc in [c - 1, c + 1, c - n, c + n] {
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
    event: u8,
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
    plate.local.owned[l] = true;
    plate.local.crust_type[l] = OCEANIC;
    plate.local.thickness[l] = thickness;
    plate.local.birth[l] = birth;
    plate.local.event[l] = 0;
    plate.local.orogeny[l] = 0;
    plate.local.orogeny_t[l] = 0.0;
    plate.local.deform_t[l] = 0.0;
    plate.local.strain[l] = 0.0;
    plate.local.fold[l] = 0.0;
    plate.local.shortening_km[l] = 0.0;
    plate.local.cover[l] = 0.0;
    plate.local.belt_pos[l] = 0.0;
    plate.local.belt_fill[l] = 0.0;
    (p, l)
}

/// Moves the local cells of plate `from` flagged in `take` into plate `to` (a
/// terrane docking, D-02). Every `to` raster cell around the terrane gathers at
/// `to_local`: when its centre falls on a taken, owned cell of `from`, it gets a
/// copy of that cell's crust and memory, so the terrane arrives without holes
/// (RESEARCH Pattern 2). Then every taken cell is released from `from`. Returns
/// the `to` raster indices written, in raster order.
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
    // The terrane's bounding box in the receiving raster, padded by two cells.
    let corners =
        [(lo.0, lo.1), (hi.0, lo.1), (lo.0, hi.1), (hi.0, hi.1)].map(|(x, z)| dst.to_local(x, z));
    let side = dst.local.side as i64;
    let span = |axis: fn(&(f64, f64)) -> f64, origin: i64| {
        let lo = corners.iter().map(axis).fold(f64::INFINITY, f64::min);
        let hi = corners.iter().map(axis).fold(f64::NEG_INFINITY, f64::max);
        let first = (lo.floor() as i64 - origin - 2).max(0);
        let last = (hi.floor() as i64 - origin + 2).min(side - 1);
        first..=last
    };
    let (cols, rows) = (span(|c| c.0, dst.local.ox), span(|c| c.1, dst.local.oz));
    for lj in rows {
        for li in cols.clone() {
            let l = (lj * side + li) as usize;
            let (bx, bz) = dst.cell_centre(l);
            let (x, z) = dst.to_global(bx, bz);
            let (sx, sz) = src.to_local(x, z);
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

/// Overlap rule with ties to (plate rank, cell index); `candidates` is in rank
/// order. Consumes every loser's local cell and returns the winner.
fn resolve(plates: &mut [Plate], candidates: &[(usize, usize)]) -> (usize, usize) {
    let continental = candidates
        .iter()
        .copied()
        .find(|&(p, l)| plates[p].local.crust_type[l] == CONTINENTAL);
    let winner = continental.unwrap_or_else(|| {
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
