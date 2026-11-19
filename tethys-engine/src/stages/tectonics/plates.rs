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
}

pub(super) struct Plate {
    pub(super) rank: u8,
    pub(super) continental: bool,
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
        let mut local = Local {
            side,
            ox: -(pad as i64),
            oz: -(pad as i64),
            owned: vec![false; side * side],
            crust_type: vec![OCEANIC; side * side],
            thickness: vec![0.0; side * side],
            birth: vec![0.0; side * side],
            event: vec![0; side * side],
            orogeny: vec![0; side * side],
            orogeny_t: vec![0.0; side * side],
        };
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

    /// A body-frame direction rotated into the global frame.
    pub(super) fn dir_to_global(&self, dx: f64, dz: f64) -> (f64, f64) {
        (
            self.cos_t * dx - self.sin_t * dz,
            self.sin_t * dx + self.cos_t * dz,
        )
    }

    /// Splits the plate along the line through body point `point` with body normal
    /// `normal` (a rift, D-03): every owned cell whose centre lies on the positive
    /// side moves to a new plate of rank `rank` with the same rigid transform and
    /// motion, a lossless copy of its local cells and memory. Returns `None`, and
    /// changes nothing, when either side would keep fewer than `min_continental`
    /// continental cells.
    pub(super) fn split(
        &mut self,
        rank: u8,
        point: (f64, f64),
        normal: (f64, f64),
        min_continental: usize,
    ) -> Option<Plate> {
        let positive = |plate: &Plate, l: usize| {
            let (bx, bz) = plate.cell_centre(l);
            (bx - point.0) * normal.0 + (bz - point.1) * normal.1 > 0.0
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
        let len = self.local.owned.len();
        let mut local = Local {
            side: self.local.side,
            ox: self.local.ox,
            oz: self.local.oz,
            owned: vec![false; len],
            crust_type: vec![OCEANIC; len],
            thickness: vec![0.0; len],
            birth: vec![0.0; len],
            event: vec![0; len],
            orogeny: vec![0; len],
            orogeny_t: vec![0.0; len],
        };
        for l in 0..len {
            if !self.local.owned[l] || !positive(self, l) {
                continue;
            }
            local.owned[l] = true;
            local.crust_type[l] = self.local.crust_type[l];
            local.thickness[l] = self.local.thickness[l];
            local.birth[l] = self.local.birth[l];
            local.event[l] = self.local.event[l];
            local.orogeny[l] = self.local.orogeny[l];
            local.orogeny_t[l] = self.local.orogeny_t[l];
            self.local.owned[l] = false;
        }
        Some(Plate {
            rank,
            continental: true,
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
    /// scale keeps every continental cell centre at least `band` cells from the
    /// domain border (Pitfall 2). 0 always passes because the layout and every
    /// earlier step kept the invariant.
    pub(super) fn wall_scale(&self, step: (f64, f64, f64), n: f64, band: f64) -> f64 {
        let cells = self.continental_cells();
        for s in WALL_SCALES {
            let theta = self.theta + step.0 * s;
            let rot = (libm::cos(theta), libm::sin(theta));
            let t = (self.tx + step.1 * s, self.tz + step.2 * s);
            let inside = cells.iter().all(|&(bx, bz)| {
                let (x, z) = self.to_global_with(bx, bz, rot, t);
                x.min(z).min(n - x).min(n - z) >= band
            });
            if inside {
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
        let old = &self.local;
        let mut owned = vec![false; old.owned.len()];
        let mut crust_type = vec![OCEANIC; old.owned.len()];
        let mut thickness = vec![0.0; old.owned.len()];
        let mut birth = vec![0.0; old.owned.len()];
        let mut event = vec![0; old.owned.len()];
        let mut orogeny = vec![0; old.owned.len()];
        let mut orogeny_t = vec![0.0; old.owned.len()];
        for lj in 0..side {
            for li in 0..side {
                let (si, sj) = (li + sx, lj + sz);
                if si < 0 || sj < 0 || si >= side || sj >= side {
                    continue;
                }
                let (to, from) = ((lj * side + li) as usize, (sj * side + si) as usize);
                owned[to] = old.owned[from];
                crust_type[to] = old.crust_type[from];
                thickness[to] = old.thickness[from];
                birth[to] = old.birth[from];
                event[to] = old.event[from];
                orogeny[to] = old.orogeny[from];
                orogeny_t[to] = old.orogeny_t[from];
            }
        }
        self.local = Local {
            side: old.side,
            ox,
            oz,
            owned,
            crust_type,
            thickness,
            birth,
            event,
            orogeny,
            orogeny_t,
        };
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
            let local = &plates[usize::from(self.plate_id[c])].local;
            self.crust_type[c] = local.crust_type[l];
            self.thickness[c] = local.thickness[l];
            self.birth[c] = local.birth[l];
            self.event[c] = local.event[l];
            self.orogeny[c] = local.orogeny[l];
            self.orogeny_t[c] = local.orogeny_t[l];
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
        }
    }
    out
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
            for (p, plate) in plates.iter().enumerate() {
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
    (p, l)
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
