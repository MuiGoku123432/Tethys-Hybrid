//! The plate history as a pure function of (spec, params) (RESEARCH Pattern 1), so
//! the stage and the report (D-22) see the same history. Coarse geometry follows
//! RESEARCH Pattern 6: n = ceil(side_m / coarse_cell_m) cells per side, each
//! side_m / n metres, so the coarse grid exactly covers the domain. Coordinates
//! below are in coarse cells; cell (i, j) has its centre at (i + 0.5, j + 0.5).
//!
//! Kinematics follow RESEARCH Pattern 3: the frame is fixed to the plate holding
//! the largest continental fragment, and each step's motion is scaled so that, at
//! the validated top speed `SPEED_LIMIT_MM_YR`, no domain point would move more
//! than `MAX_STEP_CELLS`. The scale is taken at that fixed top speed rather than at
//! `speed_max_mm_yr`, so applied displacement follows `speed_max_mm_yr` (at most
//! speed_max / SPEED_LIMIT_MM_YR cells per step). The Myr clock (ages) still
//! advances by `step_myr`, so kinematic rates are compressed while ages stay real;
//! the mean factor is reported as `History::compression`. The upper-plate regime
//! at subduction margins (KTD11) reads plate velocities in a separate
//! no-net-rotation frame (`nnr_frame`), recomputed every step.

use super::contact::{self, Overlap};
pub use super::contact::{
    AFTER_CONTACT_WINDOW_MYR, AfterContact, Consumer, ContactDiag, FIRM_CONTACT_KM,
    FIRM_CONTACT_SHARE, LATE_TRAVEL_KM, LENGTH_MIN_STEP_CELLS, NEAR_CONTACT_KM, NO_SOURCE,
    OVERLAP_BALANCE_TOLERANCE, OverlapBudget, Partner, ROOM_RADIUS_KM, STIFF_RADIUS_KM, StallSplit,
    TERRANE_SUTURE_M, THICKEN_CAP_M, THICKEN_RADIUS_KM, THICKEN_WIDENINGS, is_firm,
};
use super::features::{self, Feature, Features, HotspotTrack, Plume};
use super::history_params::{Contact, ContactMeasure, HistoryParams, Late, OverlapRule};
use super::late::{self, LateDiag, LateMotion};
use super::mantle::{self, Mantle, MantleDiag};
use super::physical::{PhysicalParams, Rules};
use super::plates::{
    Cell, Composite, GapRule, MAX_THICKNESS_M, NO_CELL, Plate, composite, composite_wrapped,
    composite_wrapped_logged, continental_fraction, suture_hole_cap_cells, transfer,
};
use super::rules::{
    self, AccretionParams, ArcParams, Boundaries, CollisionParams, CouplingParams, CoverParams,
    Episodes, MAX_WORLD_EVENTS, RegimeParams, RetroArcParams, RiftZone, StepCtx, TrenchLaw,
    TrenchParams,
};
pub use super::slabs::plume_count_band;
use super::slabs::{
    PLUME_LONGEST_WAVELENGTH_M, PLUME_SLAB_CLEARANCE_M, PlumeHead, PlumeRules, SlabLedger,
    SlabSource, SlabStall, pick_plume_sites, plume_density_layers,
};
use super::subduction::SubductionParams;
use super::weld::{PairSeen, WeldRules, WeldState};
pub use super::weld::{Weld, WeldKind};
use super::world_layout::{self, RELICT_SPAN_MYR, Relict};
use super::{
    REGIME_NEUTRAL_MM_YR_BOUNDS, REGIME_OFFSET_MM_YR_BOUNDS, SPEED_LIMIT_MM_YR, TectonicsParams,
    WEDGE_MAX_WIDTH_M_BOUNDS, WEDGE_TAPER_DEG_BOUNDS, arc_band_m_for, backarc_band_m_for,
    coarse_cells, edge_band_m_for, massif_reach_m_for, wedge_band_m_for,
};
use crate::continent::ContinentSpec;
use crate::hash::{hash, unit_f32};
use crate::noise;
use crate::params::{COARSE_CELL_BLOCKS, WORLD_METRES_PER_BLOCK};
use crate::stages::uplift::FULL_STRAIN;
use crate::torus::{self, wrap_offset, wrap_period};

const SALT_LAYOUT: u64 = 0x544c_4159; // "TLAY"
const SALT_FRAGMENT: u64 = 0x5446_5247; // "TFRG"
const SALT_EPOCH: u64 = 0x5445_504f; // "TEPO"
const SALT_RIFT: u64 = 0x5452_4654; // "TRFT"
const SALT_MICRO: u64 = 0x544d_4943; // "TMIC"
const SALT_WARP_U: u64 = 0x5457_5255; // "TWRU"
const SALT_WARP_V: u64 = 0x5457_5256; // "TWRV"

pub const OCEANIC: u8 = 1;
pub const CONTINENTAL: u8 = 2;
pub const INTERIOR: u8 = 0;
pub const CONVERGENT: u8 = 1;
pub const DIVERGENT: u8 = 2;
pub const TRANSFORM: u8 = 3;

/// Age given to continental crust at the start of the history.
pub(super) const CONTINENTAL_AGE_MYR: f64 = 1000.0;
/// Age of oceanic crust entering the domain from outside (Pitfall 3).
pub const EDGE_INFLOW_AGE_MYR: f64 = 120.0;
/// Largest displacement of any domain point in one step, in coarse cells.
pub const MAX_STEP_CELLS: f64 = 1.0;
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
/// Reach of the cubic B-spline upsampler, in coarse cells: oceanic crust this far
/// inside the edge band is reported no younger than `EDGE_INFLOW_AGE_MYR`, so the
/// upsampled band holds only old ocean.
pub(crate) const UPSAMPLE_REACH_CELLS: f64 = 2.5;
/// Nominal rates are clamped to the `closing_rate`/`shear_rate` valid range.
const RATE_LIMIT_MM_YR: f64 = 200.0;
/// `plate_edge_dist` ceiling, its `valid` maximum (only reached with no boundary).
const MAX_EDGE_DIST_M: f64 = 3.0e6;
/// Most plates, layout plus rift halves: `plate_id` is a u8 code with valid range
/// 0..=15, and the epoch hash reserves 16 slots per epoch.
pub const MAX_PLATES: usize = 16;
/// A rift split needs at least this many continental cells on each side.
const MIN_RIFT_CELLS: usize = 8;
/// A rift reaches breakup between 0.3 and 1.6 open half-cycles after it starts
/// (hashed); past 1.0 the half ends first and the rift fails.
const RIFT_BREAKUP_HALVES: (f64, f64) = (0.3, 1.6);
/// The final Wilson cycle's rift reaches breakup between these open half-cycles
/// after it starts (hashed). Both bounds stay below 1.0, so the last rift always
/// breaks up inside its open half and its new half has time to drift away and
/// come back in the final close half (user gap decision 2026-11-19).
const FINAL_RIFT_BREAKUP_HALVES: (f64, f64) = (0.3, 0.6);
/// Below this relative speed (mm/yr) two plates move as one (a failed rift's
/// halves), and their shared edge is not an active boundary.
const MIN_ACTIVE_RATE_MM_YR: f64 = 1e-9;
/// A rift line wanders from straight by up to this fraction of the continent's
/// extent (the square root of its cell count), over a wavelength of
/// `RIFT_WARP_WAVELENGTH_FRAC` of it (`RiftZone::offset`).
const RIFT_WARP_FRAC: f64 = 0.3;
const RIFT_WARP_WAVELENGTH_FRAC: f64 = 0.6;
/// Fragment outline domain warp, the approved Phase 1 outline style at coarse
/// scale: base wavelength and displacement as fractions of the domain side (real
/// lengths that scale with the fragments, D-17), octaves, and the Phase 1 coast
/// noise lacunarity and gain.
const OUTLINE_WARP_WAVELENGTH_FRAC: f64 = 0.35;
const OUTLINE_WARP_FRAC: f64 = 0.25;
const OUTLINE_WARP_OCTAVES: u32 = 3;
/// Distance from the edge band, as a fraction of the domain side, over which
/// the fragment outline is pulled inward (`continental_fragment`).
const EDGE_SOFT_FRAC: f64 = 0.15;
const OUTLINE_WARP_LACUNARITY: f64 = 2.0;
const OUTLINE_WARP_GAIN: f64 = 0.6;
/// Area of a microcontinent as a fraction of the domain (D-03).
const MICROCONTINENT_AREA_FRAC: f64 = 0.03;
/// The microplate reaches this many microcontinent radii: the microcontinent
/// plus a ring of its own ocean floor.
const MICROPLATE_REACH: f64 = 1.5;

/// `orogeny_type` code of a retro-arc fold-thrust belt: upper-plate crust a
/// subduction margin shortened behind its volcanic arc. It carries that
/// margin's Subduction event id; the arc itself is `EventKind::Subduction`'s
/// code.
pub const RETRO_ARC_CODE: u8 = 6;

/// `upper_plate_regime` codes (KTD11): the upper-plate regime of the nearest
/// subduction front, set from plate motion. 0 is no front within reach.
pub const REGIME_NONE: u8 = 0;
/// R above the neutral band: the upper plate shortens behind its arc.
pub const REGIME_SHORTENING: u8 = 1;
/// R within the neutral band: little net upper-plate deformation.
pub const REGIME_NEUTRAL: u8 = 2;
/// R below the neutral band: the upper plate extends behind its arc.
pub const REGIME_EXTENDING: u8 = 3;

/// The setting of a logged episode (D-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    Collision,
    Subduction,
    Rift,
    Transform,
    Accretion,
}

impl EventKind {
    /// The `orogeny_type` code a cell touched by this kind of episode carries.
    pub fn code(self) -> u8 {
        match self {
            EventKind::Collision => 1,
            EventKind::Subduction => 2,
            EventKind::Rift => 3,
            EventKind::Transform => 4,
            EventKind::Accretion => 5,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            EventKind::Collision => "collision",
            EventKind::Subduction => "subduction",
            EventKind::Rift => "rift",
            EventKind::Transform => "strike-slip",
            EventKind::Accretion => "accretion",
        }
    }
}

/// One logged episode: consecutive steps of one kind of contact between one plate
/// pair (RESEARCH Pattern 4). `id` is its index in `History::events` plus one, the
/// value cells carry in `event_id`: a u8 per tile, a u16 on the world
/// (`WorldHistory::events`), whose log runs past 255 episodes.
#[derive(Debug, Clone, PartialEq)]
pub struct Event<Id = u8> {
    pub id: Id,
    pub kind: EventKind,
    pub plates: (u8, u8),
    pub t_start_myr: f64,
    pub t_end_myr: f64,
    /// Highest per-step mean rate over the episode's front (mm/yr).
    pub peak_rate_mm_yr: f64,
}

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
    /// The episode log in creation order; ids are 1..=events.len() (at most 255).
    pub events: Vec<Event>,
    /// Episodes that found the 255-event log full and reused an existing id
    /// (REVIEW WR-02); 0 means every event id names its own episode.
    pub reused_episodes: u32,
    /// Id of the episode that last thickened, created or thinned the cell (0 none).
    pub event_id: Vec<u8>,
    /// `EventKind::code` of that episode, or `RETRO_ARC_CODE` for a retro-arc
    /// belt (0 none).
    pub orogeny_type: Vec<u8>,
    /// Myr since that episode last touched the cell (0 while active or where
    /// `orogeny_type` is 0).
    pub orogeny_age: Vec<f64>,
    /// Metres to the nearest active plate boundary cell (0 on boundary cells).
    pub plate_edge_dist: Vec<f64>,
    /// Extra seafloor depth of an active trench on the downgoing plate (m, D-05).
    pub trench_depth: Vec<f64>,
    /// Accumulated horizontal strain (shortening positive, extension negative).
    pub strain: Vec<f64>,
    /// Axial strike of the last orogeny in degrees [0, 180) from +x toward +z (0
    /// where `orogeny_type` is 0).
    pub fold_dir: Vec<f64>,
    /// Upper-plate regime from plate motion at the end of the history (KTD11,
    /// `REGIME_*` codes): on each active trench cell its own regime, and on its
    /// overriding plate, within the reach of the bands behind the arc, the
    /// regime of the nearest trench cell; `REGIME_NONE` elsewhere.
    pub upper_plate_regime: Vec<u8>,
    /// Upper-plate shortening accumulated behind subduction margins (km,
    /// KTD9), in the plate's own frame.
    pub shortening_km: Vec<f64>,
    /// Position in an active advancing wedge at the end of the history (KTD9):
    /// 0 at its arc-side edge rising toward 1 at its front; 0 outside.
    pub wedge_position: Vec<f64>,
    /// Myr since a rule last thickened the cell without restamping it
    /// (`deform_t`); the history length where none did.
    pub deform_age: Vec<f64>,
    /// Sediment cover above a nominal detachment (m, KTD13).
    pub cover_thickness: Vec<f64>,
    /// Position across its collision belt at the cell's last collision stamp
    /// (KTD16): 0 at the suture, 1 at the outermost cell its front stamped on
    /// that plate. Cells off collision belts take the value of the nearest
    /// collision cell, so the upsampled field reaches 1 at a belt's outer
    /// edge instead of blending toward the foreland (1 everywhere without a
    /// collision belt).
    pub belt_pos: Vec<f64>,
    /// Collision crust excess over the local collision ceiling's excess at
    /// the last collision stamp (KTD16), in 0..=1; off collision belts the
    /// nearest collision cell's (0 everywhere without a collision belt).
    pub belt_fill: Vec<f64>,
    /// Mean per-step kinematic compression: applied displacement over nominal
    /// displacement (1 means real speeds). The factor is fixed by the top speed
    /// `SPEED_LIMIT_MM_YR`, so it does not cancel `speed_max_mm_yr`: applied
    /// displacement scales with speed_max.
    pub compression: f64,
    /// Continental cells of the initial layout (fragments and microcontinent).
    pub initial_continental_cells: usize,
    /// Plate id of the microplate carrying the microcontinent, if the layout has one.
    pub microplate: Option<u8>,
}

/// The phase of one rift (D-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RiftState {
    /// The halves move as one while the zone thins toward breakup.
    Rifting,
    /// Broken up: the new half drifts away for the rest of the open half, and the
    /// gap rule fills the opening with new seafloor.
    Drifting,
    /// The open half ended before breakup: the halves move as one for good and
    /// the thinned crust stays continental with its rift memory.
    Failed,
    /// Drifting ended with the open half; the new half moves on its own.
    Done,
}

/// One rift: a parent plate split into itself and a new plate (`child`).
struct Rift {
    parent: usize,
    child: usize,
    zone: RiftZone,
    /// Breakup drift speed (mm/yr) and its global direction (set at breakup).
    drift_speed: f64,
    drift_dir: (f64, f64),
    /// Episode rate: axis strain rate x zone width (mm/yr).
    rate: f64,
    state: RiftState,
}

impl Rift {
    /// Whether the two halves move as one.
    fn welded(&self) -> bool {
        matches!(self.state, RiftState::Rifting | RiftState::Failed)
    }
}

/// The plate a plate moves with: itself, or the root of the welded halves it
/// belongs to (rifts are in creation order, so a parent's own weld comes first).
fn weld_root(plate: usize, rifts: &[Rift]) -> usize {
    rifts
        .iter()
        .find(|r| r.child == plate && r.welded())
        .map_or(plate, |r| weld_root(r.parent, rifts))
}

/// At the start of open half-cycle `cycle`, with hashed chance `rift_chance`,
/// splits the plate holding the most continental cells (ties to the lower rank)
/// along a hashed line through its continental centroid (D-03). The final Wilson
/// cycle always rifts, and it splits the `reference` plate, with breakup hashed
/// in `FINAL_RIFT_BREAKUP_HALVES`, so a half of the reference continent drifts
/// away and returns in the final close half (user gap decision 2026-11-19). The
/// new half gets the next rank; nothing happens at `MAX_PLATES` or when a side
/// would hold fewer than `MIN_RIFT_CELLS` continental cells. Breakup is hashed
/// between `RIFT_BREAKUP_HALVES` open halves away, which sets the axis strain rate.
fn try_split(
    plates: &mut Vec<Plate>,
    rifts: &mut Vec<Rift>,
    spec: &ContinentSpec,
    p: &TectonicsParams,
    cycle: u64,
    reference: usize,
    cell_m: f64,
) {
    let (seed, k) = (spec.seed, spec.k);
    let r = |j: u64| f64::from(unit_f32(hash(seed, SALT_RIFT, k.0, k.1, cycle * 8 + j)));
    let last = cycle + 1 == u64::from(p.wilson_cycles);
    if (!last && r(0) >= f64::from(p.rift_chance)) || plates.len() >= MAX_PLATES {
        return;
    }
    let parent = if last {
        reference
    } else {
        let mut best = (0usize, 0usize);
        for (i, plate) in plates.iter().enumerate() {
            let count = plate.continental_cells().len();
            if count > best.0 {
                best = (count, i);
            }
        }
        best.1
    };
    let cells = plates[parent].continental_cells();
    if cells.len() < 2 * MIN_RIFT_CELLS {
        return;
    }
    let count = cells.len() as f64;
    let point = (
        cells.iter().map(|c| c.0).sum::<f64>() / count,
        cells.iter().map(|c| c.1).sum::<f64>() / count,
    );
    let angle = std::f64::consts::PI * r(1);
    let normal = (libm::cos(angle), libm::sin(angle));
    let child = plates.len();
    let half = 0.5 * f64::from(p.cycle_myr);
    let (lo, hi) = if last {
        FINAL_RIFT_BREAKUP_HALVES
    } else {
        RIFT_BREAKUP_HALVES
    };
    let breakup_myr = (lo + (hi - lo) * r(2)) * half;
    let stretch = f64::from(p.continental_thickness_m) / f64::from(p.breakup_thickness_m);
    let strain = libm::log(stretch) / breakup_myr;
    let zone_m = f64::from(p.rift_zone_m);
    // The continent is about `extent` cells across.
    let extent = count.sqrt();
    let zone = RiftZone {
        plates: (parent, child),
        point,
        normal,
        warp: RIFT_WARP_FRAC * extent,
        warp_wavelength: RIFT_WARP_WAVELENGTH_FRAC * extent,
        warp_key: (seed, k, cycle),
        zone: zone_m / cell_m,
        strain,
        floor_m: f64::from(p.breakup_thickness_m),
    };
    let Some(half_plate) =
        plates[parent].split(child as u8, |bx, bz| zone.offset(bx, bz), MIN_RIFT_CELLS)
    else {
        return;
    };
    plates.push(half_plate);
    rifts.push(Rift {
        parent,
        child,
        zone,
        drift_speed: (0.3 + 0.7 * r(3)) * f64::from(p.speed_max_mm_yr),
        drift_dir: (0.0, 0.0),
        rate: strain * 2.0 * zone_m * 1e-3,
        state: RiftState::Rifting,
    });
}

/// Overrides the drawn motion of rift halves: welded halves copy their parent's
/// motion exactly (same pivot, so the same velocity field), and a drifting half
/// moves with its parent's velocity at its own pivot plus the drift away from the
/// split line.
fn apply_rift_motions<'a>(
    plates: &mut [Plate],
    rifts: impl IntoIterator<Item = &'a Rift>,
    km_per_cell: f64,
) {
    for r in rifts {
        let (vx, vz, omega) = match r.state {
            RiftState::Rifting | RiftState::Failed => {
                let p = &plates[r.parent];
                (p.vx, p.vz, p.omega)
            }
            RiftState::Drifting => {
                let (cx, cz) = plates[r.child].pivot_global();
                let (vx, vz) = plates[r.parent].velocity_at(cx, cz, km_per_cell);
                (
                    vx + r.drift_speed * r.drift_dir.0,
                    vz + r.drift_speed * r.drift_dir.1,
                    plates[r.parent].omega,
                )
            }
            RiftState::Done => continue,
        };
        let child = &mut plates[r.child];
        (child.vx, child.vz, child.omega) = (vx, vz, omega);
    }
}

/// The no-net-rotation frame of one step (KTD11): the mean rigid motion of all
/// plates, weighted by owned cell count. `draw_motions` pins the reference
/// continent at zero velocity, so velocities measured against the global frame
/// would make the reference's margins neutral by construction; measured
/// against this frame, every plate moves.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Frame {
    /// Velocity (mm/yr) at `centre` and angular velocity (rad/Myr).
    pub(super) vx: f64,
    pub(super) vz: f64,
    pub(super) omega: f64,
    /// Owned-cell centroid of all plates (global coarse cells).
    pub(super) centre: (f64, f64),
}

impl Frame {
    /// Frame velocity (mm/yr) at global point (x, z), the rigid motion
    /// v + omega x r with r in km from `centre`.
    pub(super) fn velocity_at(&self, x: f64, z: f64, km_per_cell: f64) -> (f64, f64) {
        let (rx, rz) = (
            (x - self.centre.0) * km_per_cell,
            (z - self.centre.1) * km_per_cell,
        );
        (self.vx - self.omega * rz, self.vz + self.omega * rx)
    }
}

/// The no-net-rotation frame of `plates` (KTD11): the angular velocity is the
/// mean of the plates' angular velocities and the velocity at the owned-cell
/// centroid is the mean of every owned cell's velocity, each plate weighted by
/// its owned cell count and summed in plate-index order. A plate's cell
/// velocities are linear in position, so its sum is its cell count times its
/// velocity at its own centroid. Removed and empty plates weigh nothing; rift
/// halves and newly split plates count from the step they own cells and move.
/// With no owned cell the frame is at rest.
pub(super) fn nnr_frame(plates: &[Plate], km_per_cell: f64) -> Frame {
    let (mut cells, mut sx, mut sz) = (0.0, 0.0, 0.0);
    let (mut svx, mut svz, mut somega) = (0.0, 0.0, 0.0);
    for plate in plates.iter().filter(|pl| !pl.removed) {
        let (mut count, mut cx, mut cz) = (0.0, 0.0, 0.0);
        for l in (0..plate.local.owned.len()).filter(|&l| plate.local.owned[l]) {
            let (bx, bz) = plate.cell_centre(l);
            let (x, z) = plate.to_global(bx, bz);
            count += 1.0;
            cx += x;
            cz += z;
        }
        if count == 0.0 {
            continue;
        }
        let (vx, vz) = plate.velocity_at(cx / count, cz / count, km_per_cell);
        cells += count;
        sx += cx;
        sz += cz;
        svx += count * vx;
        svz += count * vz;
        somega += count * plate.omega;
    }
    if cells == 0.0 {
        return Frame::default();
    }
    Frame {
        vx: svx / cells,
        vz: svz / cells,
        omega: somega / cells,
        centre: (sx / cells, sz / cells),
    }
}

/// One plate seed (coarse cells) and the age of its initial ocean floor (Myr).
struct Seed {
    x: f64,
    z: f64,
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
    let n = coarse_cells(spec, p);
    let cell_m = side_m / n as f64;
    let side = n as f64;
    let km_per_cell = cell_m / 1000.0;
    let edge_band = edge_band_m_for(side_m, p) / cell_m;
    let interior_band = edge_band + INTERIOR_MARGIN_CELLS;
    let (mut plates, reference) = layout(spec, p, n, interior_band);
    let initial_continental_cells = plates.iter().map(|pl| pl.continental_cells().len()).sum();
    let microplate = plates.iter().find(|pl| pl.micro).map(|pl| pl.rank);

    let dt = f64::from(p.step_myr);
    let steps = p.steps();
    let mut epoch = None;
    let mut compression = 0.0;
    let mut last: Option<Composite> = None;
    let mut book = Episodes::default();
    let StepRules {
        collision,
        arc,
        cover,
        accrete,
        transform_zone_m,
        relax_factor,
    } = step_rules(p, (side_m, cell_m), (spec.seed, spec.k), interior_band);
    // The initial continents are old crust (`CONTINENTAL_AGE_MYR`): their
    // platforms start with full cover.
    for plate in &mut plates {
        let local = &mut plate.local;
        for l in 0..local.owned.len() {
            if local.owned[l] && local.crust_type[l] == CONTINENTAL {
                local.cover[l] = cover.max_m;
            }
        }
    }
    let bounds_of = |plates: &[Plate], comp: &Composite| {
        classify(n, &comp.plate_id, p, false, |id, x, z| {
            plates[usize::from(id)].velocity_at(x, z, km_per_cell)
        })
    };
    let mut rifts: Vec<Rift> = Vec::new();
    let mut half_cycle = None;
    for step in 0..steps {
        let t = step as f64 * dt;
        let e = (t / f64::from(p.epoch_myr)).floor() as u64;
        if epoch != Some(e) {
            epoch = Some(e);
            draw_motions(&mut plates, spec, p, (e, t), reference, side, km_per_cell);
        }
        // Wilson half-cycles: even halves open, odd halves close (D-03).
        let half = (t / (0.5 * f64::from(p.cycle_myr))).floor() as u64;
        if half_cycle != Some(half) {
            half_cycle = Some(half);
            for r in &mut rifts {
                r.state = match r.state {
                    RiftState::Rifting => RiftState::Failed,
                    RiftState::Drifting => RiftState::Done,
                    s => s,
                };
            }
            if half.is_multiple_of(2) {
                try_split(
                    &mut plates,
                    &mut rifts,
                    spec,
                    p,
                    half / 2,
                    reference,
                    cell_m,
                );
            } else if half + 1 == 2 * u64::from(p.wilson_cycles) {
                // The final close half steers home at once, with the last rift's
                // drifting half now free (`draw_motions`).
                draw_motions(&mut plates, spec, p, (e, t), reference, side, km_per_cell);
            }
        }
        apply_rift_motions(&mut plates, &rifts, km_per_cell);
        let reach = plates
            .iter()
            .map(|pl| pl.max_displacement(dt, side, km_per_cell))
            .fold(0.0, f64::max);
        // Every drawn velocity is proportional to speed_max, so the reach the same
        // motion would have at the top speed is independent of speed_max. Scaling
        // to that reach keeps the one-cell cap and lets displacement follow speed.
        let top_reach = reach * (f64::from(SPEED_LIMIT_MM_YR) / f64::from(p.speed_max_mm_yr));
        let f = if top_reach > MAX_STEP_CELLS {
            MAX_STEP_CELLS / top_reach
        } else {
            1.0
        };
        compression += f;
        let moves: Vec<(f64, f64, f64)> = plates
            .iter()
            .map(|pl| {
                (
                    pl.omega * dt * f,
                    pl.vx * dt * f / km_per_cell,
                    pl.vz * dt * f / km_per_cell,
                )
            })
            .collect();
        let roots: Vec<usize> = (0..plates.len()).map(|i| weld_root(i, &rifts)).collect();
        // The weld group of the continental crust on each cell of the last
        // composite (usize::MAX: not continental).
        let crust_root: Option<Vec<usize>> = last.as_ref().map(|comp| {
            comp.plate_id
                .iter()
                .zip(&comp.crust_type)
                .map(|(&id, &t)| {
                    if t == CONTINENTAL {
                        roots[usize::from(id)]
                    } else {
                        usize::MAX
                    }
                })
                .collect()
        });
        let mut scale: Vec<f64> = plates
            .iter()
            .zip(&moves)
            .enumerate()
            .map(|(i, (pl, &m))| {
                if pl.continental {
                    let free = |x, z| open_to(crust_root.as_deref(), n, roots[i], x, z);
                    pl.wall_scale(m, side, interior_band, free)
                } else {
                    1.0
                }
            })
            .collect();
        // Welded halves share one transform, so they share the smallest scale.
        for (i, &root) in roots.iter().enumerate() {
            scale[root] = scale[root].min(scale[i]);
        }
        for (i, plate) in plates.iter_mut().enumerate() {
            let (m, s) = (moves[i], scale[roots[i]]);
            plate.advance(m.0 * s, m.1 * s, m.2 * s);
            plate.recentre(side);
        }
        let rule = GapRule {
            edge_band,
            thickness: f64::from(p.oceanic_thickness_m),
            birth_new: t + dt,
            birth_edge: t + dt - EDGE_INFLOW_AGE_MYR,
            suture_thickness: collision.base_m,
            suture_birth: -CONTINENTAL_AGE_MYR,
        };
        let mut comp = composite(&mut plates, n, &rule);
        let mut bounds = bounds_of(&plates, &comp);
        let ctx = StepCtx { n, cell_m, t, dt };
        // Terranes dock first, so the rules below see them on their new plate.
        if rules::accretion(&mut plates, &comp, &bounds, &ctx, &accrete, &mut book) {
            comp = composite(&mut plates, n, &rule);
            bounds = bounds_of(&plates, &comp);
        }
        // Strike-slip first: it changes no thickness, so the thickening and
        // thinning rules that follow keep the cell's memory.
        rules::transform(
            &mut plates,
            &comp,
            &bounds,
            &ctx,
            transform_zone_m,
            &mut book,
        );
        let collided = rules::collision(&mut plates, &comp, &bounds, &ctx, &collision, &mut book);
        // The no-net-rotation frame (KTD11), after `apply_rift_motions` and the
        // terrane transfers, so rift halves and split plates count from the
        // step they move.
        let frame = nnr_frame(&plates, km_per_cell);
        let foreland = rules::subduction(
            &mut plates,
            &comp,
            &bounds,
            &ctx,
            &arc,
            &frame,
            &collided,
            &mut book,
        );
        for r in rifts.iter_mut().filter(|r| r.state == RiftState::Rifting) {
            let pair = (plates[r.parent].rank, plates[r.child].rank);
            let id = book.contact(EventKind::Rift, pair, (t, t + dt), r.rate);
            if rules::rift(&mut plates, &r.zone, &ctx, id) <= r.zone.floor_m {
                r.state = RiftState::Drifting;
                let (nx, nz) = r.zone.normal;
                r.drift_dir = plates[r.parent].dir_to_global(nx, nz);
            }
        }
        rules::cover(&mut plates, &comp, &foreland, &ctx, &cover);
        rules::relax(&mut plates, relax_factor, collision.base_m, t + dt);
        book.end_step(t + dt);
        comp.refresh(&plates);
        last = Some(comp);
    }
    let t_end = steps as f64 * dt;
    let mut comp = last.unwrap_or_else(|| {
        let rule = GapRule {
            edge_band,
            thickness: f64::from(p.oceanic_thickness_m),
            birth_new: 0.0,
            birth_edge: -EDGE_INFLOW_AGE_MYR,
            suture_thickness: collision.base_m,
            suture_birth: -CONTINENTAL_AGE_MYR,
        };
        composite(&mut plates, n, &rule)
    });

    // Plates are stored in rank order, so a plate id indexes `plates`. The
    // boundaries and the regime read plate motion and crust type, never
    // thickness, so they hold before and after the margin taper.
    let bounds = bounds_of(&plates, &comp);
    let final_frame = nnr_frame(&plates, km_per_cell);
    let (upper_plate_regime, _) = rules::upper_plate_regime(
        &plates,
        &comp,
        &bounds,
        (n, cell_m),
        &arc,
        &final_frame,
        (&book, t_end),
    );
    let wedge_position = rules::wedge_position(
        &plates,
        &comp,
        &bounds,
        (n, cell_m),
        &arc,
        &final_frame,
        (&book, t_end),
    );
    taper_margins(
        &mut comp,
        n,
        collision.base_m,
        f64::from(p.margin_taper_m) / cell_m,
    );
    extend_belt_memory(&mut comp, n, collision.base_m);

    let floor_band = edge_band + UPSAMPLE_REACH_CELLS;
    let mut age = Vec::with_capacity(n * n);
    for j in 0..n {
        for i in 0..n {
            let c = j * n + i;
            let (x, z) = (i as f64 + 0.5, j as f64 + 0.5);
            let a = t_end - comp.birth[c];
            let in_band = x.min(z).min(side - x).min(side - z) < floor_band;
            age.push(if comp.crust_type[c] == OCEANIC && in_band {
                a.max(EDGE_INFLOW_AGE_MYR)
            } else {
                a
            });
        }
    }
    let boundary: Vec<bool> = bounds.kind.iter().map(|&k| k != INTERIOR).collect();
    let plate_edge_dist = rules::distance_transform(&boundary, n)
        .into_iter()
        .map(|d| (d * cell_m).min(MAX_EDGE_DIST_M))
        .collect();
    let trench = TrenchParams {
        width_m: f64::from(p.trench_width_m),
        depth_m: f64::from(p.trench_depth_m),
    };
    let trench_depth = rules::trench_depth(&comp, &bounds, (n, cell_m), &trench, &book);
    let orogeny_age = comp
        .orogeny
        .iter()
        .zip(&comp.orogeny_t)
        .map(|(&code, &t)| if code == 0 { 0.0 } else { t_end - t })
        .collect();
    let fold_dir = comp
        .orogeny
        .iter()
        .zip(&comp.fold)
        .map(|(&code, &fold)| if code == 0 { 0.0 } else { fold })
        .collect();
    // A cell never deformed without restamping counts as deformed before the
    // history began, so the younger of its orogeny and deformation ages is its
    // orogeny age.
    let deform_age = comp
        .deform_t
        .iter()
        .map(|&t| if t > 0.0 { t_end - t } else { t_end })
        .collect();
    let (belt_pos, belt_fill) = belt_fields(&comp, n);
    let reused_episodes = book.reused();
    History {
        n,
        cell_m,
        crust_type: comp.crust_type,
        thickness: comp.thickness,
        age,
        plate_id: comp.plate_id,
        boundary_type: bounds.kind,
        closing_rate: bounds.closing,
        shear_rate: bounds.shear,
        reused_episodes,
        events: book.into_events(),
        // The per-tile book is capped at `MAX_EVENTS`, so every id fits.
        event_id: comp
            .event
            .iter()
            .map(|&e| u8::try_from(e).expect("per-tile event ids stay within 255"))
            .collect(),
        orogeny_type: comp.orogeny,
        orogeny_age,
        plate_edge_dist,
        trench_depth,
        strain: comp.strain,
        fold_dir,
        upper_plate_regime,
        shortening_km: comp.shortening_km,
        wedge_position,
        deform_age,
        cover_thickness: comp.cover,
        belt_pos,
        belt_fill,
        compression: if steps == 0 {
            1.0
        } else {
            compression / steps as f64
        },
        initial_continental_cells,
        microplate,
    }
}

/// The tectonic rules' parameters for a `side_m` domain of `cell_m` cells,
/// shared by the per-tile history and the world step. `key` keys the rules'
/// noise; `band` is the accretion flood's edge band in cells (0 on the world,
/// which has no edges).
fn step_rules(
    p: &TectonicsParams,
    (side_m, cell_m): (f64, f64),
    key: (u64, (i32, i32)),
    band: f64,
) -> StepRules {
    let dt = f64::from(p.step_myr);
    let collision = CollisionParams {
        zone_m: f64::from(p.collision_zone_m),
        thickening: f64::from(p.collision_thickening),
        base_m: f64::from(p.continental_thickness_m),
        // User decision A1 (01.2-CRITICAL-TAPER-RESEARCH.md): the widened
        // half-width stops at the domain diagonal, never below the base zone.
        zone_max_m: {
            let zone_m = f64::from(p.collision_zone_m);
            zone_m.max((rules::ZONE_WIDEN_MAX * zone_m).min(std::f64::consts::SQRT_2 * side_m))
        },
        plateau_chance: f64::from(p.plateau_chance),
        key,
        nominal_thickening: true,
    };
    let (arc_distance_m, arc_width_m) = arc_band_m_for(side_m, p);
    let (retro_inner_m, wedge_cap_m) = wedge_band_m_for(side_m, p);
    let (arc_edge_m, backarc_width_m) = backarc_band_m_for(side_m, p);
    let massif_m = massif_reach_m_for(side_m, p);
    // The basin opens at the arc massif's inland edge (KTD12), and never
    // closer than one margin-collapse reach behind the arc band
    // (`taper_margins` ramps excess up from thinned crust over the upsampling
    // reach plus `margin_taper_m`), so collapse toward the basin leaves the
    // volcanic front its height on a small domain too (KTD12 risk check).
    let backarc_inner_m = (arc_distance_m + massif_m)
        .max(arc_edge_m + f64::from(p.margin_taper_m) + UPSAMPLE_REACH_CELLS * cell_m);
    let arc = ArcParams {
        distance_m: arc_distance_m,
        width_m: arc_width_m,
        base_m: f64::from(p.continental_thickness_m),
        massif_m,
        addition_m_per_myr: f64::from(p.arc_addition_km_per_myr) * 1000.0,
        cap_m: f64::from(p.arc_massif_cap_m),
        retro: RetroArcParams {
            coupling: CouplingParams {
                mean: f64::from(p.coupling_mean),
                contrast: f64::from(p.coupling_contrast),
                wavelength_cells: f64::from(p.coupling_wavelength_m) / cell_m,
                key,
            },
            inner_m: retro_inner_m,
            cap_m: wedge_cap_m,
            tan_taper: libm::tan(f64::from(p.wedge_taper_deg).to_radians()),
            gain: f64::from(p.shortening_gain),
            max_m: f64::from(p.retro_arc_max_thickness_m),
        },
        regime: RegimeParams {
            offset_mm_yr: f64::from(p.regime_offset_mm_yr),
            neutral_mm_yr: f64::from(p.regime_neutral_mm_yr),
            extension_per_mm_yr: f64::from(p.backarc_extension_per_mm_yr),
            backarc_inner_m,
            backarc_width_m,
            floor_m: f64::from(p.backarc_min_thickness_m),
        },
        law: TrenchLaw::Kinematic,
    };
    let cover = CoverParams {
        max_m: f64::from(p.cover_max_m),
        growth_myr: f64::from(p.cover_growth_myr),
        erosion_myr: f64::from(p.cover_erosion_myr),
        base_m: f64::from(p.continental_thickness_m),
    };
    let accrete = AccretionParams {
        thickness_m: f64::from(p.accrete_thickness_m),
        zone_m: f64::from(p.collision_zone_m),
        band,
    };
    let transform_zone_m = f64::from(p.transform_zone_m);
    let relax_factor = libm::exp(-dt / f64::from(p.relax_myr));
    StepRules {
        collision,
        arc,
        cover,
        accrete,
        transform_zone_m,
        relax_factor,
    }
}

/// Rule parameters of one history (`step_rules`).
struct StepRules {
    collision: CollisionParams,
    arc: ArcParams,
    cover: CoverParams,
    accrete: AccretionParams,
    transform_zone_m: f64,
    relax_factor: f64,
}

/// KTD16 belt position and fill: a collision cell's own record, and off
/// collision belts the record of the nearest collision cell (`feature_transform`
/// ties are fixed by the transform, not visit order).
fn belt_fields(comp: &Composite, n: usize) -> (Vec<f64>, Vec<f64>) {
    let collision = EventKind::Collision.code();
    let mask: Vec<bool> = comp.orogeny.iter().map(|&o| o == collision).collect();
    if !mask.contains(&true) {
        return (vec![1.0; n * n], vec![0.0; n * n]);
    }
    let (_, site) = if comp.wrapped {
        torus::feature_transform(&mask, n)
    } else {
        rules::feature_transform(&mask, n)
    };
    site.iter()
        .map(|&s| (comp.belt_pos[s], comp.belt_fill[s]))
        .unzip()
}

/// Margin collapse: ramps the excess thickness of continental crust above
/// `base_m` from zero within `UPSAMPLE_REACH_CELLS` of the nearest margin up to
/// its full value `taper` cells farther inland, excess x smoothstep((d -
/// UPSAMPLE_REACH_CELLS) / taper), d the exact distance in cells to the nearest
/// oceanic or thinned (below `base_m`, e.g. rifted) cell, the crust that lies
/// low enough to meet the sea. Thickened crust then never sits against the
/// ocean or a rifted basin: the upsampled field near a coast sees only normal
/// crust, and the excess gradient stays below 1.5 x excess / `taper`. Collision
/// memory is kept, so a margin cell may record an orogen it no longer carries.
///
fn taper_margins(comp: &mut Composite, n: usize, base_m: f64, taper: f64) {
    let margin: Vec<bool> = comp
        .crust_type
        .iter()
        .zip(&comp.thickness)
        .map(|(&t, &h)| t == OCEANIC || h < base_m)
        .collect();
    let dist = if comp.wrapped {
        torus::distance_transform(&margin, n)
    } else {
        rules::distance_transform(&margin, n)
    };
    for (c, thickness) in comp.thickness.iter_mut().enumerate() {
        if comp.crust_type[c] == CONTINENTAL && *thickness > base_m {
            let ramp = noise::smoothstep((dist[c] - UPSAMPLE_REACH_CELLS) / taper);
            *thickness = base_m + (*thickness - base_m) * ramp;
        }
    }
}

/// Belt memory covers the upsampling reach: a continental cell with no event,
/// at least `base_m` thick, that touches (8 neighbours) thickened collision or
/// retro-arc crust takes the event,
/// orogeny code, time and fold angle of the thickest such neighbour (the first
/// in row-major order on a tie). The full-resolution thickness is a smooth
/// upsampling of this grid, so beside a steep belt edge it stands high one cell
/// out, and that high ground must trace to the belt's event (criterion 5).
/// Thickness is not changed, and every donor is read before any cell is written.
fn extend_belt_memory(comp: &mut Composite, n: usize, base_m: f64) {
    let side = n as i64;
    let fills: Vec<(usize, usize)> = (0..n * n)
        .filter(|&c| {
            // Thinned crust cannot stand high, and collision memory is only ever
            // on crust at least `base_m` thick.
            comp.crust_type[c] == CONTINENTAL && comp.event[c] == 0 && comp.thickness[c] >= base_m
        })
        .filter_map(|c| {
            let (i, j) = ((c % n) as i64, (c / n) as i64);
            let mut donor: Option<usize> = None;
            for (ni, nj) in (-1..=1).flat_map(|dj| (-1..=1).map(move |di| (i + di, j + dj))) {
                let (ni, nj) = if comp.wrapped {
                    (ni.rem_euclid(side), nj.rem_euclid(side))
                } else if ni < 0 || nj < 0 || ni >= side || nj >= side {
                    continue;
                } else {
                    (ni, nj)
                };
                let nc = nj as usize * n + ni as usize;
                let belt = [EventKind::Collision.code(), RETRO_ARC_CODE];
                if comp.event[nc] != 0
                    && belt.contains(&comp.orogeny[nc])
                    && comp.thickness[nc] > base_m
                    && donor.is_none_or(|d| comp.thickness[nc] > comp.thickness[d])
                {
                    donor = Some(nc);
                }
            }
            donor.map(|d| (c, d))
        })
        .collect();
    let memory: Vec<(u16, u8, f64, f64)> = fills
        .iter()
        .map(|&(_, d)| {
            (
                comp.event[d],
                comp.orogeny[d],
                comp.orogeny_t[d],
                comp.fold[d],
            )
        })
        .collect();
    for (&(c, _), &(event, orogeny, orogeny_t, fold)) in fills.iter().zip(&memory) {
        comp.event[c] = event;
        comp.orogeny[c] = orogeny;
        comp.orogeny_t[c] = orogeny_t;
        comp.fold[c] = fold;
    }
}

/// Whether global point (x, z) is open to the continental crust of weld group
/// `root`: outside the grid, or not another group's continental crust in the last
/// composite (`crust_root`, `None` before the first step).
fn open_to(crust_root: Option<&[usize]>, n: usize, root: usize, x: f64, z: f64) -> bool {
    let Some(owners) = crust_root else {
        return true;
    };
    if x < 0.0 || z < 0.0 || x >= n as f64 || z >= n as f64 {
        return true;
    }
    let owner = owners[z as usize * n + x as usize];
    owner == usize::MAX || owner == root
}

/// The no-net-rotation frame on the torus: a flat torus has no rotation to
/// take out, so the frame is the plates' mean velocity, each plate's velocity
/// at its owned-cell centroid weighted by its owned cells and summed in plate
/// order. With no owned cell the frame is at rest.
fn wrapped_frame(plates: &[Plate], km_per_cell: f64) -> Frame {
    let (mut cells, mut svx, mut svz) = (0.0, 0.0, 0.0);
    for plate in plates.iter().filter(|pl| !pl.removed) {
        let (mut count, mut bx, mut bz) = (0.0, 0.0, 0.0);
        for l in (0..plate.local.owned.len()).filter(|&l| plate.local.owned[l]) {
            let (x, z) = plate.cell_centre(l);
            count += 1.0;
            bx += x;
            bz += z;
        }
        if count == 0.0 {
            continue;
        }
        let (x, z) = plate.to_global(bx / count, bz / count);
        let (vx, vz) = plate.velocity_at(x, z, km_per_cell);
        cells += count;
        svx += count * vx;
        svz += count * vz;
    }
    if cells == 0.0 {
        return Frame::default();
    }
    Frame {
        vx: svx / cells,
        vz: svz / cells,
        ..Frame::default()
    }
}

/// The continental crust of the last composite and each plate's move this
/// step, for asking whether a point will be free of other continents once
/// they have moved (`world_step`).
struct Ahead<'a> {
    roots: &'a [usize],
    n: usize,
    /// How far, in cells, a plate can move this step.
    reach: usize,
    /// Lowest and highest continental owner within `reach` cells of each
    /// cell (`usize::MAX` and 0 where none).
    near: Vec<(usize, usize)>,
    /// Each plate's pivot and nominal move (dtheta, dx, dz).
    pivots: Vec<(f64, f64)>,
    moves: &'a [(f64, f64, f64)],
}

impl<'a> Ahead<'a> {
    fn new(
        roots: &'a [usize],
        n: usize,
        plates: &[Plate],
        moves: &'a [(f64, f64, f64)],
        step_cells: f64,
    ) -> Self {
        let reach = step_cells.ceil() as usize;
        let span = |c: usize, d: usize| (c + n - reach % n + d) % n;
        // Lowest and highest owner along each row's window, then down columns,
        // rows on threads.
        let mut rows = vec![(usize::MAX, 0); n * n];
        crate::par::fill_runs(
            &mut rows,
            n,
            || (),
            |(), j, row| {
                for (i, out) in row.iter_mut().enumerate() {
                    for d in 0..=2 * reach {
                        let r = roots[j * n + span(i, d)];
                        if r != usize::MAX {
                            *out = (out.0.min(r), out.1.max(r));
                        }
                    }
                }
            },
        );
        let mut near = vec![(usize::MAX, 0); n * n];
        crate::par::fill_runs(
            &mut near,
            n,
            || (),
            |(), j, row| {
                for (i, out) in row.iter_mut().enumerate() {
                    for d in 0..=2 * reach {
                        let (lo, hi) = rows[span(j, d) * n + i];
                        *out = (out.0.min(lo), out.1.max(hi));
                    }
                }
            },
        );
        Ahead {
            roots,
            n,
            reach,
            near,
            pivots: plates.iter().map(Plate::pivot_global).collect(),
            moves,
        }
    }

    /// The cell holding unwrapped point (x, z).
    fn cell(&self, x: f64, z: f64) -> usize {
        let side = self.n as f64;
        let k = |v: f64| (crate::torus::wrap_period(v, side) as usize).min(self.n - 1);
        k(z) * self.n + k(x)
    }

    /// Whether unwrapped point (x, z) is open to plate `plate`'s continent
    /// after every other plate q has moved by `scale[q]` of its move: no
    /// continent that stands within `reach` cells of the point now covers it
    /// then.
    fn open(&self, plate: usize, scale: &[f64], x: f64, z: f64) -> bool {
        self.blocker(plate, scale, x, z).is_none()
    }

    /// The plate whose continent covers unwrapped point (x, z) after every
    /// other plate q has moved by `scale[q]` of its move (the first found),
    /// `None` when the point is open to plate `plate`'s continent (`open`).
    fn blocker(&self, plate: usize, scale: &[f64], x: f64, z: f64) -> Option<usize> {
        let n = self.n;
        let side = n as f64;
        let c = self.cell(x, z);
        let (lo, hi) = self.near[c];
        if lo == usize::MAX || (lo == plate && hi == plate) {
            return None;
        }
        let (i, j) = (c % n, c / n);
        // Plates already tested, as a bitset over plate ranks (at most 256).
        let mut seen = [0u64; 4];
        for dj in 0..=2 * self.reach {
            for di in 0..=2 * self.reach {
                let (ii, jj) = (
                    (i + n - self.reach % n + di) % n,
                    (j + n - self.reach % n + dj) % n,
                );
                let q = self.roots[jj * n + ii];
                if q == usize::MAX || q == plate || seen[q / 64] & (1 << (q % 64)) != 0 {
                    continue;
                }
                seen[q / 64] |= 1 << (q % 64);
                let (dtheta, dx, dz) = self.moves[q];
                let s = scale[q];
                let (px, pz) = self.pivots[q];
                let (rx, rz) = (wrap_offset(px, x, side), wrap_offset(pz, z, side));
                let (mx, mz) = (s * (dx - dtheta * rz), s * (dz + dtheta * rx));
                if self.roots[self.cell(x - mx, z - mz)] == q {
                    return Some(q);
                }
            }
        }
        None
    }
}

/// The slab ledger a physical-rules step deposits into, with its knobs.
type Slabs<'a> = Option<(&'a mut SlabLedger, &'a PhysicalParams)>;

/// What the proportional contact rule saw for every plate in the pass that
/// set its factor: its weld group's contact share, room, contact length (km)
/// and area (km2), in plate order.
#[derive(Debug, Default)]
struct Probed {
    share: Vec<f64>,
    room: Vec<f64>,
    length_km: Vec<f64>,
    area_km2: Vec<f64>,
}

/// One step of the world history on the `ctx.n`-cell torus, from `ctx.t` Myr,
/// with plates in rank order (a plate id indexes `plates`) and `last` the
/// previous step's composite. Plates move by wrapped translation and spin
/// about their own centroids, scaled so the point that would move farthest
/// moves exactly `step_cells`: the fastest plate sets the pace of the
/// history, and slower plates move in proportion. There are no walls, and a
/// continent still stops on another (`Plate::wall_scale`). Each plate's
/// applied translation, in cells, is added to its `travel`. The composite
/// gathers with wrapped indexing, boundaries are classified on wrapped
/// neighbours, and the rules run in `run`'s order, with the thinning of every
/// microcontinent rift in `rifts` after subduction; welded rift halves move
/// by the smaller of their two scales. Under `Contact::Proportional` the
/// contact factor of each weld group (`contact::contact_factor`) takes the
/// place of the wall scales, and the continental crust the gathers consume
/// under another continent thickens the crust around the contact
/// (`contact::thicken`); either way that crust is counted in `diag`.
/// Returns the refreshed composite, the step's kinematic compression factor
/// and, per plate, the share of its nominal step it was allowed (1 unless
/// the wall rule or the contact factor held it back).
fn world_step(
    plates: &mut [Plate],
    set: &StepRules,
    ctx: &StepCtx,
    p: &TectonicsParams,
    last: Option<&Composite>,
    (book, travel, rifts, features, slabs, diag): (
        &mut Episodes,
        &mut [f64],
        &mut [WorldRift],
        &mut Features,
        Slabs<'_>,
        &mut WallDiag,
    ),
    (step_cells, history): (f64, &HistoryParams),
) -> (Composite, f64, Vec<f64>) {
    let contact = history.contact;
    let (n, t, dt) = (ctx.n, ctx.t, ctx.dt);
    let side = n as f64;
    let km_per_cell = ctx.cell_m / 1000.0;
    let reach = plates
        .iter()
        .map(|pl| pl.max_displacement(dt, side, km_per_cell))
        .fold(0.0, f64::max);
    let f = if reach > 0.0 { step_cells / reach } else { 1.0 };
    let crust_root: Option<Vec<usize>> = last.map(|comp| {
        comp.plate_id
            .iter()
            .zip(&comp.crust_type)
            .map(|(&id, &t)| {
                if t == CONTINENTAL {
                    usize::from(id)
                } else {
                    usize::MAX
                }
            })
            .collect()
    });
    let nominal: Vec<(f64, f64, f64)> = plates
        .iter()
        .map(|pl| {
            (
                pl.omega * dt * f,
                pl.vx * dt * f / km_per_cell,
                pl.vz * dt * f / km_per_cell,
            )
        })
        .collect();
    // Continents stop on each other where they would be after this step, not
    // where they stand now: a plate following a faster one is not held back.
    // A first pass assumes every other plate moves in full, a second uses the
    // first pass's scales.
    let ahead = crust_root
        .as_deref()
        .map(|roots| Ahead::new(roots, n, plates, &nominal, step_cells));
    // A plate whose continental crust is smaller than `WALL_MIN_KM2` carries
    // a terrane, not a continent: it moves on and the terrane docks or is
    // overridden, as a speck of healed crust on an ocean plate should.
    let cell_km2 = km_per_cell * km_per_cell;
    let walled: Vec<bool> = plates
        .iter()
        .map(|pl| pl.continental && pl.continental_cell_count() as f64 * cell_km2 >= WALL_MIN_KM2)
        .collect();
    // Plates are independent here, so they are split across threads.
    let scales = |assumed: &[f64]| -> Vec<f64> {
        crate::par::map_ranges(plates.len(), |range| {
            range
                .map(|i| {
                    if !walled[i] {
                        return 1.0;
                    }
                    let free = |x, z| ahead.as_ref().is_none_or(|a| a.open(i, assumed, x, z));
                    plates[i].wall_scale(nominal[i], side, 0.0, free)
                })
                .collect()
        })
    };
    // Under the proportional rule, each plate's weld-group contact share,
    // room, contact length (km) and area (km2) in the pass that set its
    // factor (a measurement).
    let mut probed: Option<Probed> = None;
    // The welds of plan 02.6-06 (proportional rule only): what the pair
    // probe saw before the moves.
    let welding = contact == Contact::Proportional
        && (history.terrane_weld_km2 > 0.0 || history.collision_weld_myr > 0.0);
    let mut weld_seen: Option<PairSeen> = None;
    let second = match contact {
        Contact::Legacy => {
            let first = scales(&vec![1.0; plates.len()]);
            // If no plate was stopped, the second pass has the same input as the first.
            let mut second = if first.iter().all(|&scale| scale == 1.0) {
                first
            } else {
                scales(&first)
            };
            // Welded rift halves share one transform, so they share the smaller scale.
            for w in rifts.iter().filter(|w| w.rift.welded()) {
                let (a, b) = (w.rift.parent, w.rift.child);
                let s = second[a].min(second[b]);
                (second[a], second[b]) = (s, s);
            }
            second
        }
        Contact::Proportional => {
            // The same two passes, with the contact factor in place of the
            // wall scales: each weld group (a plate alone, or welded rift
            // halves, which share one transform) takes the factor of its
            // combined advancing front, so welded halves slow together and
            // never stop because one of them touched.
            let groups = weld_groups(plates.len(), rifts);
            // The room the crust around each contact has left, from the last
            // composite (the plates as they stand now).
            // Under `history.overlap = stiff` the room counts the belt's virtual
            // fill too: the returned volume still fills the belt.
            let stiff = history.overlap == OverlapRule::Stiff;
            let room = last.map(|comp| {
                let fill = stiff.then(|| contact::fill_field(plates, comp));
                contact::RoomField::new(comp, n, ctx.cell_m, set.collision.base_m, fill.as_deref())
            });
            let resistance = if stiff {
                contact::resistance_of(history.stiff_residual)
            } else {
                contact::CONTACT_RESISTANCE
            };
            // Each weld group's area, km2, from the cells its plates own in
            // the last composite (plan 02.6-05: the drive of the length
            // measure, and a measurement under the share).
            let mut owned_km2 = vec![0.0; plates.len()];
            if let Some(comp) = last {
                let mut cells = vec![0usize; plates.len()];
                for &id in &comp.plate_id {
                    if let Some(c) = cells.get_mut(usize::from(id)) {
                        *c += 1;
                    }
                }
                for (i, &c) in cells.iter().enumerate() {
                    owned_km2[groups[i]] += c as f64 * cell_km2;
                }
            }
            let measure = history.contact_measure;
            let factors = |assumed: &[f64]| -> (Vec<f64>, Probed) {
                let probes: Vec<(usize, usize, f64, f64)> =
                    crate::par::map_ranges(plates.len(), |range| {
                        range
                            .map(|i| {
                                let (Some(a), Some(room)) =
                                    (ahead.as_ref().filter(|_| walled[i]), room.as_ref())
                                else {
                                    return (0, 0, 0.0, 0.0);
                                };
                                let own = |x, z| a.roots[a.cell(x, z)] == i;
                                let free = |x, z| a.open(i, assumed, x, z);
                                let room = |x, z| room.room(x, z);
                                plates[i].contact_probe(nominal[i], own, free, room)
                            })
                            .collect()
                    });
                let mut sums = vec![(0usize, 0usize, 0.0, 0.0); plates.len()];
                for (i, &(front, hit, room_sum, length)) in probes.iter().enumerate() {
                    let g = &mut sums[groups[i]];
                    g.0 += front;
                    g.1 += hit;
                    g.2 += room_sum;
                    g.3 += length;
                }
                let mut seen = Probed::default();
                for i in 0..plates.len() {
                    let (front, hit, room_sum, length) = sums[groups[i]];
                    seen.share.push(contact::contact_share(front, hit));
                    seen.room.push(contact::contact_room(hit, room_sum));
                    seen.length_km.push(length * km_per_cell);
                    seen.area_km2.push(owned_km2[groups[i]]);
                }
                let factors = (0..plates.len())
                    .map(|i| {
                        let c = match measure {
                            ContactMeasure::Share => seen.share[i],
                            ContactMeasure::Length => contact::length_contact(
                                seen.length_km[i],
                                history.contact_scale_km,
                                seen.area_km2[i],
                                history.contact_drive_km2,
                            ),
                        };
                        contact::contact_factor_with(c, seen.room[i], resistance)
                    })
                    .collect();
                (factors, seen)
            };
            let (first, seen) = factors(&vec![1.0; plates.len()]);
            let (second, seen) = if first.iter().all(|&f| f == 1.0) {
                (None, seen)
            } else {
                let (second, seen) = factors(&first);
                (Some(second), seen)
            };
            if welding {
                // Who touches whom, firmly, with the other plates moved as in
                // the pass that set the factors (`first`, all 1 when it was
                // the only pass).
                let contacts = ahead
                    .as_ref()
                    .map(|a| pair_contacts(plates, &nominal, a, &first))
                    .unwrap_or_default();
                weld_seen = Some(pair_seen(&contacts, &groups, plates, km_per_cell));
            }
            probed = Some(seen);
            second.unwrap_or(first)
        }
    };
    if let Some(seen) = &probed {
        diag.contact.touch(&seen.share, travel);
    }
    // Diagnostic only: what the wall rule saw for each plate that has just
    // stalled, before anything moves.
    diag.stalled.resize(plates.len(), false);
    for i in 0..plates.len() {
        let moving = nominal[i].1.abs() + nominal[i].2.abs() > 0.0;
        let stalled = moving && second[i] < STALLED_WALL_SCALE;
        if stalled && !diag.stalled[i] && plates[i].continental_cell_count() > 0 {
            let free = |x, z| ahead.as_ref().is_none_or(|a| a.open(i, &second, x, z));
            let probe = plates[i].wall_probe(nominal[i], free);
            let blocking_cells = probe.on_other_next.saturating_sub(probe.on_other_now);
            let (blocker, contact) = if blocking_cells > 0 {
                onset_contact(&plates[i], i, nominal[i], ahead.as_ref(), &second)
            } else {
                (None, None)
            };
            let motion = |q: usize| OnsetPlate {
                rank: q as u8,
                centroid: continental_centroid(&plates[q])
                    .map(|(x, z)| (wrap_period(x, side), wrap_period(z, side))),
                velocity: (plates[q].vx, plates[q].vz),
            };
            diag.onsets.push(StallOnset {
                t_myr: t,
                blocking_cells,
                continental_cells: probe.continental,
                edge_cells: probe.edge_cells,
                owned_cells: probe.owned,
                plate: motion(i),
                blocker: blocker.map(motion),
                contact,
            });
        }
        diag.stalled[i] = stalled;
    }
    let moves: Vec<(f64, f64, f64)> = nominal
        .iter()
        .zip(&second)
        .map(|(m, &s)| (m.0 * s, m.1 * s, m.2 * s))
        .collect();
    for ((plate, m), moved) in plates.iter_mut().zip(moves).zip(travel.iter_mut()) {
        plate.advance(m.0, m.1, m.2);
        *moved += (m.1 * m.1 + m.2 * m.2).sqrt();
    }
    if let Some(seen) = &probed {
        let km2: Vec<f64> = plates
            .iter()
            .map(|pl| pl.continental_cell_count() as f64 * cell_km2)
            .collect();
        let nominal_mm_yr: Vec<f64> = plates
            .iter()
            .map(|pl| (pl.vx * pl.vx + pl.vz * pl.vz).sqrt())
            .collect();
        let groups = weld_groups(plates.len(), rifts);
        let mut members = vec![0usize; plates.len()];
        for &g in &groups {
            members[g] += 1;
        }
        let welded: Vec<bool> = groups.iter().map(|&g| members[g] > 1).collect();
        let step = (t / dt).round() as usize;
        diag.contact.push(
            step,
            travel,
            &second,
            &contact::StepLog {
                share: &seen.share,
                room: &seen.room,
                length_km: &seen.length_km,
                area_km2: &seen.area_km2,
                km2: &km2,
                nominal_mm_yr: &nominal_mm_yr,
                welded: &welded,
            },
        );
    }
    let rule = GapRule {
        edge_band: 0.0,
        thickness: f64::from(p.oceanic_thickness_m),
        birth_new: t + dt,
        birth_edge: t + dt,
        suture_thickness: set.collision.base_m,
        suture_birth: -CONTINENTAL_AGE_MYR,
    };
    let cap = suture_hole_cap_cells(ctx.cell_m);
    let bounds_of = |plates: &[Plate], comp: &Composite| {
        classify(n, &comp.plate_id, p, true, |id, x, z| {
            plates[usize::from(id)].velocity_at(x, z, km_per_cell)
        })
    };
    // Continental crust the gathers consume under another continent: deleted
    // under the legacy rule (only counted), thickening under the proportional.
    let mut overlaps: Vec<Overlap> = Vec::new();
    let mut comp = composite_wrapped_logged(
        plates,
        n,
        &rule,
        cap,
        last.map(|c| &c.plate_id[..]),
        Some(&mut overlaps),
    );
    // The gather consumed overlapped crust: volcanoes on it went down.
    features.prune(plates);
    let mut bounds = bounds_of(plates, &comp);
    if rules::accretion(plates, &comp, &bounds, ctx, &set.accrete, book) {
        // Docked terranes carry their volcanoes to the receiving plate.
        features.rehome(plates);
        comp = composite_wrapped_logged(
            plates,
            n,
            &rule,
            cap,
            Some(&comp.plate_id),
            Some(&mut overlaps),
        );
        features.prune(plates);
        bounds = bounds_of(plates, &comp);
    }
    if let Some(seen) = &weld_seen {
        let groups = weld_groups(plates.len(), rifts);
        let window = if history.collision_weld_myr > 0.0 {
            ((history.collision_weld_myr / dt).round() as usize).max(1)
        } else {
            0
        };
        // Group pairs whose continents stand side by side after the move.
        let mut touching = std::collections::BTreeSet::new();
        let mut pairs = std::collections::BTreeSet::new();
        continental_contacts(&comp, n, &mut pairs);
        for (a, b) in pairs {
            let (ga, gb) = (groups[usize::from(a)], groups[usize::from(b)]);
            if ga != gb {
                touching.insert((ga.min(gb), ga.max(gb)));
            }
        }
        let step = (t / dt).round() as usize;
        let rules = WeldRules {
            terrane_km2: history.terrane_weld_km2,
            window,
            continent_km2: WALL_MIN_KM2,
            km_per_cell,
            dt,
        };
        let docks = diag
            .welds
            .plan(step, seen, &groups, &touching, travel, rules);
        for d in &docks {
            let whole = d.kind == WeldKind::Collision;
            let (mut continental, mut owned) = (0usize, 0usize);
            for donor in (0..plates.len()).filter(|&q| groups[q] == d.donor) {
                let local = &plates[donor].local;
                let take: Vec<bool> = (0..local.owned.len())
                    .map(|l| local.owned[l] && (whole || local.crust_type[l] == CONTINENTAL))
                    .collect();
                continental += (0..take.len())
                    .filter(|&l| take[l] && local.crust_type[l] == CONTINENTAL)
                    .count();
                owned += take.iter().filter(|&&x| x).count();
                transfer(plates, donor, d.receiver, &take);
                if !plates[donor].local.owned.contains(&true) {
                    let gone = &mut plates[donor];
                    (gone.removed, gone.continental, gone.micro) = (true, false, false);
                }
                diag.contact.dock(donor, step);
            }
            diag.welds.done.push(Weld {
                kind: d.kind,
                t_myr: t + dt,
                first_firm_myr: d.first_firm_step as f64 * dt,
                donor: plates[d.donor].rank,
                receiver: plates[d.receiver].rank,
                continental_km2: continental as f64 * cell_km2,
                owned_km2: owned as f64 * cell_km2,
                receiver_km2: d.receiver_km2,
            });
        }
        if !docks.is_empty() {
            // The welded crust carries its volcanoes to the receiving plate.
            features.rehome(plates);
            comp = composite_wrapped_logged(
                plates,
                n,
                &rule,
                cap,
                Some(&comp.plate_id),
                Some(&mut overlaps),
            );
            features.prune(plates);
            bounds = bounds_of(plates, &comp);
        }
    }
    diag.overlap.lose(&overlaps);
    if contact == Contact::Proportional {
        // Consumption after a plate of the pair travelled far past its first
        // contact (a measurement).
        for o in &overlaps {
            let late = |i: usize| diag.contact.late(i, travel[i], km_per_cell);
            if late(o.loser) || late(o.winner) {
                diag.overlap.late_lost_cells += 1;
                diag.overlap.late_lost_m_cells += o.thickness_m;
            }
        }
        diag.contact.lose((t / dt).round() as usize, &overlaps);
        // Under the stranded-terrane weld, crust consumed from partners
        // under its threshold thickens their suture only modestly.
        let small: Option<Vec<bool>> = weld_seen
            .as_ref()
            .filter(|_| history.terrane_weld_km2 > 0.0)
            .map(|seen| {
                let groups = weld_groups(plates.len(), rifts);
                groups
                    .iter()
                    .map(|&g| {
                        let a = seen.continental_km2.get(g).copied().unwrap_or(0.0);
                        a > 0.0 && a < history.terrane_weld_km2
                    })
                    .collect()
            });
        let done = contact::thicken_with(
            plates,
            &comp,
            &overlaps,
            (n, ctx.cell_m),
            (history.overlap, history.stiff_radii()),
            small.as_deref().map(|s| (s, TERRANE_SUTURE_M)),
            &mut diag.contact.placement,
        );
        diag.overlap.thickened_m_cells += done.placed;
        match history.overlap {
            OverlapRule::Keep => diag.overlap.unplaced_m_cells += done.left,
            OverlapRule::Cap | OverlapRule::Stiff => diag.overlap.returned_m_cells += done.left,
        }
        diag.overlap.fill_m_cells += done.filled;
    }
    rules::transform(plates, &comp, &bounds, ctx, set.transform_zone_m, book);
    // Under the proportional rule the realised convergence overlaps the
    // continents and the overlap thickening above puts the consumed volume
    // back near the contact, so the collision rule adds no thickness of its
    // own: the belt is thickened once, by the volume really consumed. (The
    // other fix, scaling the rule's nominal closing rate by the realised
    // factor, would still add that realised convergence a second time on top
    // of the overlap volume, and its `COLLISION_M_PER_KM` flux is a stand-in
    // calibrated for stopped plates, not a volume anything lost; replacing
    // it keeps the budget exact: thickening placed = crust consumed.)
    let collision = CollisionParams {
        nominal_thickening: contact == Contact::Legacy,
        ..set.collision
    };
    let (collided, collision_added) =
        rules::collision_measured(plates, &comp, &bounds, ctx, &collision, book);
    diag.overlap.collision_m_cells += collision_added;
    let frame = wrapped_frame(plates, km_per_cell);
    let (foreland, volcanic, front) = rules::subduction_with_front(
        plates, &comp, &bounds, ctx, &set.arc, &frame, &collided, book,
    );
    if let Some((ledger, physical)) = slabs {
        // Slab mass follows the seafloor really consumed: the closing rate of the
        // plates as they moved this step (the wall rule's holds and the step's
        // compression factor included), not their nominal one (user decision
        // 2026-11-29: mass must be honest, push may stay nominal). Regime, dip
        // and trench speed stay nominal in 02.4.
        let realised = {
            let plates: &[Plate] = plates;
            classify(n, &comp.plate_id, p, true, |id, x, z| {
                let (vx, vz) = plates[usize::from(id)].velocity_at(x, z, km_per_cell);
                let k = f * second[usize::from(id)];
                (vx * k, vz * k)
            })
        };
        let sources: Vec<SlabSource> = front
            .iter()
            .map(|s| SlabSource {
                at: ((s.cell % n) as f64 + 0.5, (s.cell / n) as f64 + 0.5),
                landward: s.landward,
                closing_mm_yr: realised.closing[s.cell],
                stalled: second[usize::from(s.down)] < STALLED_WALL_SCALE,
                // The front cells are the downgoing plate's oceanic cells.
                age_myr: t - comp.birth[s.cell],
                dip_deg: s
                    .margin
                    .expect("the physical law runs whenever the ledger exists")
                    .dip_deg,
            })
            .collect();
        ledger.deposit(t, dt, &sources, f64::from(physical.slab_density_scale));
    }
    features.seed_arcs(plates, &comp, &volcanic, t + dt);
    features.drop_plumes(plates, &comp, (t, t + dt));
    for w in rifts
        .iter_mut()
        .filter(|w| w.rift.state == RiftState::Rifting)
    {
        let r = &mut w.rift;
        let pair = (plates[r.parent].rank, plates[r.child].rank);
        let id = book.contact(EventKind::Rift, pair, (t, t + dt), r.rate);
        if rules::rift(plates, &r.zone, ctx, id) <= r.zone.floor_m {
            r.state = RiftState::Drifting;
            let (nx, nz) = r.zone.normal;
            r.drift_dir = plates[r.parent].dir_to_global(nx, nz);
            w.until_myr = t + dt + MICRO_DRIFT_MYR;
        }
    }
    rules::cover(plates, &comp, &foreland, ctx, &set.cover);
    rules::relax(plates, set.relax_factor, set.collision.base_m, t + dt);
    if contact == Contact::Proportional && history.overlap == OverlapRule::Stiff {
        contact::relax_fill(plates, set.relax_factor, set.collision.base_m, t + dt);
    }
    book.end_step(t + dt);
    comp.refresh(plates);
    (comp, f, second)
}

/// Myr between two plume checks: at each multiple of this, plumes are born at
/// the upwelling maxima of a slab-only solve.
const PLUME_CHECK_MYR: f64 = 10.0;

/// History steps at whose end a plume check runs: for k = 1, 2, ... while
/// `k x PLUME_CHECK_MYR` is at most `t_end`, the step whose end time is
/// nearest that multiple. Integers, so no step is skipped or doubled by
/// rounding in the loop.
fn plume_check_steps(dt: f64, steps: usize) -> Vec<usize> {
    let t_end = steps as f64 * dt;
    let mut out = Vec::new();
    let mut k = 1.0;
    while k * PLUME_CHECK_MYR <= t_end {
        let end = libm::round(k * PLUME_CHECK_MYR / dt) as usize;
        if end >= 1 && end <= steps {
            out.push(end - 1);
        }
        k += 1.0;
    }
    out
}

/// History steps at whose end a snapshot solve runs, oldest first: for each
/// k = 1..=`count`, the step whose end time is nearest `t_end - k x
/// snapshot_myr`. Integers from the step count, so no step is skipped or doubled
/// by rounding in the loop (RESEARCH pitfall 3). A snapshot before t = 0, or at
/// the last step (that is the present, snapshot 0), is dropped; entry `i` from
/// the end is then the snapshot `i + 1` spacings before the present as long as
/// the step is under half the spacing, which the 2 Myr floor of
/// `physical.snapshot_myr` guarantees at every world width.
fn snapshot_steps(dt: f64, steps: usize, snapshot_myr: f64, count: u32) -> Vec<usize> {
    let t_end = steps as f64 * dt;
    let mut out: Vec<usize> = (1..=count)
        .filter_map(|k| {
            let end = libm::round((t_end - f64::from(k) * snapshot_myr) / dt);
            (end >= 1.0 && end < steps as f64).then(|| end as usize - 1)
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Bounds of a plume's flux factor, its upwelling over the mean of its check's
/// sites. RESEARCH had 0.5 to 1.5; with the head's mass inversely proportional
/// to plate speed that spread alone is wider than the 400-800 m swell band, so
/// the factor is held to 0.85-1.15 (tuning round 2026-11-29).
const PLUME_FLUX_FACTOR: (f64, f64) = (0.85, 1.15);

/// One plume check at the end of a step (history time `t`): a slab-only solve,
/// its upwelling maxima, and every new plume added to `features` and
/// `plumes`. A plume's flux is `physical.plume_flux_kg_s` times its upwelling
/// over the mean of this check's sites, within `PLUME_FLUX_FACTOR`.
fn check_plumes(
    (ledger, mantle): (&SlabLedger, &Mantle),
    physical: &PhysicalParams,
    t: f64,
    (features, plumes): (&mut Features, &mut Vec<PlumeRecord>),
) {
    let slowdown = f64::from(physical.lower_mantle_slowdown);
    let upwelling = mantle.upwelling(&ledger.density_layers(t, slowdown));
    let band = mantle.band_pass(
        &upwelling,
        PLUME_LONGEST_WAVELENGTH_M,
        f64::from(physical.plume_filter_km) * 1e3,
    );
    let column = ledger.column_mass(t, slowdown);
    let live: Vec<(f64, f64)> = plumes.iter().map(|p| p.at).collect();
    let grid = ledger.grid();
    let rules = PlumeRules {
        separation_m: f64::from(physical.plume_separation_km) * 1e3,
        clearance_m: PLUME_SLAB_CLEARANCE_M,
        count: plume_count_band(grid.m as f64 * grid.cell_m),
    };
    let sites = pick_plume_sites((&band, &upwelling), &column, grid, &live, rules);
    if sites.is_empty() {
        return;
    }
    let mean = sites.iter().map(|s| s.1).sum::<f64>() / sites.len() as f64;
    for (at, w) in sites {
        let flux_kg_s = f64::from(physical.plume_flux_kg_s)
            * (w / mean).clamp(PLUME_FLUX_FACTOR.0, PLUME_FLUX_FACTOR.1);
        features.add_plume(Plume {
            at,
            phase_myr: t,
            born_myr: t,
            flux_kg_s,
        });
        plumes.push(PlumeRecord {
            at,
            born_myr: t,
            flux_kg_s,
            plate_mm_yr: 0.0,
            nominal_mm_yr: 0.0,
        });
    }
}

/// Every plate's nominal and realised motion over the window `motion` sums.
fn plate_motions(plates: &[Plate], comp: &Composite, motion: &[RecentMotion]) -> Vec<PlateMotion> {
    let mut owned = vec![0usize; plates.len()];
    for &id in &comp.plate_id {
        if let Some(count) = owned.get_mut(usize::from(id)) {
            *count += 1;
        }
    }
    plates
        .iter()
        .zip(motion)
        .zip(&owned)
        .map(|((plate, m), &cells)| {
            let nominal = (plate.vx * plate.vx + plate.vz * plate.vz).sqrt();
            PlateMotion {
                nominal_mm_yr: nominal,
                realised_mm_yr: nominal * m.realised_scale(),
                wall_scale: m.wall_scale(),
                cells,
                stalled: cells > 0
                    && nominal >= STALLED_MIN_NOMINAL_MM_YR
                    && m.wall_scale() < STALLED_WALL_SCALE,
            }
        })
        .collect()
}

/// The plates stalled over the window that ends at `t_myr`, and every
/// plate's realised motion over it.
fn stall_sample(
    t_myr: f64,
    plates: &[Plate],
    comp: &Composite,
    motion: &[RecentMotion],
) -> (StallSample, MotionWindow) {
    let mut sized = motion.to_vec();
    sized.resize(plates.len(), RecentMotion::default());
    let all = plate_motions(plates, comp, &sized);
    (
        StallSample {
            t_myr,
            stalled: all.iter().filter(|m| m.stalled).count(),
            plates: all.iter().filter(|m| m.cells > 0).count(),
        },
        MotionWindow {
            t_myr,
            realised_mm_yr: all.iter().map(|m| m.realised_mm_yr).collect(),
            owns_cells: all.iter().map(|m| m.cells > 0).collect(),
        },
    )
}

/// Seconds in a (Julian) year: mm/yr times 1e-3 over this is m/s.
const SECONDS_PER_YEAR: f64 = 365.25 * 86_400.0;

/// The plume heads of the present solve: each plume with the motion of the
/// plate over it at the end of the history.
fn plume_heads(
    plumes: &[PlumeRecord],
    plates: &[Plate],
    comp: &Composite,
    (n, km_per_cell): (usize, f64),
    realised: &[f64],
) -> Vec<PlumeHead> {
    plumes
        .iter()
        .map(|p| {
            let (x, z) = p.at;
            let c = (z as usize).min(n - 1) * n + (x as usize).min(n - 1);
            // The plate's nominal velocity at the plume, scaled by how much of
            // it the plate really moved over the recent window.
            let (mm_yr, share) = if comp.local[c] == NO_CELL {
                ((0.0, 0.0), 1.0)
            } else {
                let id = usize::from(comp.plate_id[c]);
                (
                    plates[id].velocity_at(x, z, km_per_cell),
                    realised.get(id).copied().unwrap_or(1.0),
                )
            };
            let scale = share * 1e-3 / SECONDS_PER_YEAR;
            PlumeHead {
                at: p.at,
                flux_kg_s: p.flux_kg_s,
                motion_m_s: (mm_yr.0 * scale, mm_yr.1 * scale),
            }
        })
        .collect()
}

/// The nominal velocity (mm/yr) of the plate over the plume's cell.
fn plate_nominal_at(
    plates: &[Plate],
    comp: &Composite,
    (x, z): (f64, f64),
    (n, km_per_cell): (usize, f64),
) -> (f64, f64) {
    let c = (z as usize).min(n - 1) * n + (x as usize).min(n - 1);
    if comp.local[c] == NO_CELL {
        (0.0, 0.0)
    } else {
        plates[usize::from(comp.plate_id[c])].velocity_at(x, z, km_per_cell)
    }
}

/// Layer-mean density anomalies (kg/m3), one field per carrying layer on the
/// ledger's solve grid, of the slabs in `ledger` and the plumes `heads` at `t`
/// Myr.
fn total_density(
    ledger: &SlabLedger,
    physical: &PhysicalParams,
    heads: &[PlumeHead],
    t: f64,
) -> Vec<Vec<f64>> {
    let slab = ledger.density_layers(t, f64::from(physical.lower_mantle_slowdown));
    let plume = plume_density_layers(heads, ledger.grid());
    slab.iter()
        .zip(&plume)
        .map(|(a, b)| a.iter().zip(b).map(|(x, y)| x + y).collect())
        .collect()
}

/// `fields` on the `m` x `m` solve grid sampled at the centres of the n x n
/// coarse cells with the periodic cubic B-spline, one output field each.
fn upsample_solve<const N: usize>(fields: [&[f64]; N], m: usize, n: usize) -> [Vec<f64>; N] {
    let cell_blocks = COARSE_CELL_BLOCKS as f64;
    let solve_blocks = cell_blocks * (n / m) as f64;
    let sampled = crate::par::map_ranges(n, |rows| {
        let mut out = Vec::with_capacity(rows.len() * n);
        for j in rows {
            for i in 0..n {
                out.push(torus::sample_bspline_fields(
                    fields,
                    m,
                    solve_blocks,
                    (i as f64 + 0.5) * cell_blocks,
                    (j as f64 + 0.5) * cell_blocks,
                ));
            }
        }
        out
    });
    std::array::from_fn(|k| sampled.iter().map(|cell| cell[k]).collect())
}

/// The air-loaded dynamic topography (m, positive up) of the slabs in
/// `ledger` and the plumes `heads` at `t_end` Myr on the n x n coarse grid:
/// one layered solve on the ledger's solve grid split by source, and the sum
/// sampled back with the periodic cubic B-spline.
fn dynamic_topography(
    (ledger, mantle): (&SlabLedger, &Mantle),
    physical: &PhysicalParams,
    heads: &[PlumeHead],
    t_end: f64,
    n: usize,
) -> (Vec<f64>, MantleDiag) {
    let slab = ledger.density_layers(t_end, f64::from(physical.lower_mantle_slowdown));
    let plume = plume_density_layers(heads, ledger.grid());
    let diag = mantle.solve_split(&slab, &plume);
    let field: Vec<f64> = diag
        .slab_m
        .iter()
        .zip(&diag.plume_m)
        .map(|(&a, &b)| f64::from(a) + f64::from(b))
        .collect();
    let [sampled] = upsample_solve([&field], ledger.solve_cells(), n);
    (sampled, diag)
}

/// The uplift rate, uplift age and basal traction of the present on the n x n
/// coarse grid: the present solve of the slabs and plume `heads` at `t_end`,
/// differenced against the `earlier` snapshot topographies (oldest first, each
/// on the solve grid) `physical.snapshot_myr` apart, and the lid-base traction
/// of the present solve.
fn uplift_and_traction(
    (ledger, mantle): (&SlabLedger, &Mantle),
    physical: &PhysicalParams,
    (heads, earlier): (&[PlumeHead], Vec<Vec<f64>>),
    t_end: f64,
    n: usize,
) -> UpliftFields {
    let density = total_density(ledger, physical, heads, t_end);
    let mut series = vec![mantle.solve(&density)];
    series.extend(earlier.into_iter().rev());
    let (rate, age) = mantle::uplift_rate_and_age(&series, f64::from(physical.snapshot_myr));
    let (tx, tz) = mantle.traction(&density);
    let [rate, age, tx, tz] = upsample_solve([&rate, &age, &tx, &tz], ledger.solve_cells(), n);
    UpliftFields {
        rate,
        age,
        traction: (
            tx.iter().map(|&v| v as f32).collect(),
            tz.iter().map(|&v| v as f32).collect(),
        ),
    }
}

/// What `uplift_and_traction` returns, on the n x n coarse grid.
struct UpliftFields {
    rate: Vec<f64>,
    age: Vec<f64>,
    traction: (Vec<f32>, Vec<f32>),
}

/// Largest displacement of any point in one world step, in coarse cells. Two
/// cells halves the step count against one: plates keep their crust in their
/// own frame and are never resampled, so a longer step does not blur outlines,
/// and continents still stop on each other because the wall test looks two
/// cells around every point (`Ahead`).
pub const WORLD_STEP_CELLS: f64 = 2.0;
/// On the world, a plate stops on other continents only when its own
/// continental crust covers at least this many km².
const WALL_MIN_KM2: f64 = 10_000.0;
/// Fastest plates travel about this many domain widths over the world
/// history: the step count is this many widths over `WORLD_STEP_CELLS`.
pub const WORLD_TRAVEL_WIDTHS: f64 = 1.5;
/// A converging continent slows as it comes within this fraction of the
/// domain side of its attractor, so it settles there instead of overshooting.
const ARRIVE_FRAC: f64 = 0.1;
/// Spin adds at most this share of a plate's speed at the farthest corner of
/// its raster, so turning varies rates along a boundary without dominating.
const SPIN_SHARE: f64 = 0.1;
/// Slowest dispersing continent, as a fraction of `speed_max_mm_yr`: the
/// pieces at the supercontinent's centre still drift.
const DISPERSE_MIN_SPEED: f64 = 0.2;
/// Speed of a piece whose dispersal ended on its drift budget
/// (`history.dispersal.budget`), as a fraction of `speed_max_mm_yr`: a slow,
/// free drift on its hashed heading (24 mm/yr at the default 60), inside
/// the 20-100 mm/yr band of Earth's plates, until convergence.
pub const FREE_DRIFT_SPEED: f64 = 0.4;
/// Largest heading wobble of a converging continent, in radians either side.
const CONVERGE_WOBBLE: f64 = std::f64::consts::FRAC_PI_6 * 0.5;
/// Plate motion is redrawn every time the fastest plate could have moved this
/// fraction of the domain side.
const STEER_FRAC: f64 = 0.02;
const SALT_WORLD_MOTION: u64 = 0x574d_4f54; // "WMOT"

/// Coarse fields and statistics of one world history on the wrapped domain,
/// row-major n x n.
pub struct WorldHistory {
    pub n: usize,
    /// Side of one coarse cell in metres.
    pub cell_m: f64,
    /// History steps, and how many of them dispersed before convergence.
    pub steps: usize,
    pub dispersal_steps: usize,
    /// History length (Myr).
    pub t_end_myr: f64,
    pub crust_type: Vec<u8>,
    /// Metres.
    pub thickness: Vec<f64>,
    /// Crust age in Myr. On oceanic crust it is the seafloor age: 0 at a
    /// spreading ridge, growing with distance from it.
    pub age: Vec<f64>,
    pub plate_id: Vec<u8>,
    pub boundary_type: Vec<u8>,
    /// Continental fraction 0..=1 of each cell, from the owning plate's
    /// never-resampled outline (`plates::continental_fraction`).
    pub continental_fraction: Vec<f64>,
    /// Distance each plate travelled, in domain widths, by rank.
    pub plate_travel: Vec<f64>,
    /// Whether each plate carried continental crust at the start.
    pub plate_continental: Vec<bool>,
    /// Plate pairs whose continents were apart when dispersal ended and later
    /// came into contact, ascending.
    pub collisions: Vec<(u8, u8)>,
    /// The points continents converged on (coarse cells).
    pub attractors: Vec<(f64, f64)>,
    /// Mean per-step kinematic compression (`History::compression`).
    pub compression: f64,
    /// Ranks of the plates microcontinent rifts tore off, in rift order.
    pub rifted: Vec<u8>,
    /// The episode log in creation order; ids are 1..=events.len(), up to
    /// `u16::MAX` on the world.
    pub events: Vec<Event<u16>>,
    /// Episodes that found the world's log full and reused an existing id; 0
    /// means every event id names its own episode.
    pub reused_episodes: u32,
    /// Id of the episode that last thickened, created or thinned the cell (0
    /// none), wide enough for every world episode.
    pub event_id: Vec<u16>,
    /// `EventKind::code` of that episode, or `RETRO_ARC_CODE` for a retro-arc
    /// belt (0 none).
    pub orogeny_type: Vec<u8>,
    /// Present-day arc and hotspot volcanoes carried on the plates, in id
    /// (creation) order.
    pub features: Vec<Feature>,
    /// The tracks the plumes' hotspot volcanoes left on continental crust,
    /// one per plume that left any, in plume order; empty under
    /// `Rules::Kinematic`. Recorded for the deferred volcanic landforms and
    /// drawn by nothing; not persisted in the history sidecar.
    pub hotspot_tracks: Vec<HotspotTrack>,
    /// The plumes, world-fixed (coarse cells): under `Rules::Kinematic` the
    /// hashed ones with birth and flux 0; under `Rules::Physical` the ones
    /// born during the history, in birth order.
    pub plumes: Vec<PlumeRecord>,
    /// Continental crust the relict belts were seeded on at t0, km2; 0 when
    /// none.
    pub relict_seeded_km2: f64,
    /// The present-day fields the broad and regional passes sample.
    pub present: PresentFields,
    /// What the subduction laws made of every present trench front cell, in
    /// row-major cell order; empty under `Rules::Kinematic`.
    pub margins: Vec<MarginRecord>,
    /// The present dynamic topography split by source (slabs, plumes) and by
    /// the mantle layer that drives it; `None` under `Rules::Kinematic`.
    pub mantle: Option<MantleDiag>,
    /// Every plate's nominal and realised motion over the last
    /// `RECENT_MOTION_MYR`, indexed by plate (rank order).
    pub plate_motion: Vec<PlateMotion>,
    /// Plates stalled in each full `RECENT_MOTION_MYR` window of the history,
    /// in time order, the last window ending at the present.
    pub stall_samples: Vec<StallSample>,
    /// Every plate's realised speed in the same windows: a measurement for
    /// stalled and slowed shares over time (it changes no history bit).
    pub motion_windows: Vec<MotionWindow>,
    /// Every moment a plate became stalled.
    pub stall_onsets: Vec<StallOnset>,
    /// The `history` rules the history ran under.
    pub history: HistoryParams,
    /// Continental crust the gathers consumed under another continent over
    /// the history and the thickening it became (none under the legacy
    /// rule): a measurement under the legacy rule (it changes no bit).
    pub overlap: OverlapBudget,
    /// Plan 02.6-04's diagnoses of the proportional contact rule (travel
    /// after first contact, where the thickening landed); `None` under the
    /// legacy rule. A measurement only.
    pub contact_diag: Option<contact::ContactDiag>,
    /// The supercontinent's centre (coarse cells) that dispersal pushes away
    /// from: a measurement for where stalls happen (it changes no history bit).
    pub supercontinent_centre: (f64, f64),
    /// Every starting landmass's centre, the supercontinent's first
    /// (`history.dispersal.landmasses`): each piece dispersed from the
    /// nearest. A measurement for the far-seam rings.
    pub dispersal_centres: Vec<(f64, f64)>,
    /// The world as convergence began; `None` when the history never
    /// converges. A measurement only.
    pub convergence_start: Option<ConvergenceStart>,
    /// How much of the slab mass was laid down by stalled downgoing plates;
    /// `None` under `Rules::Kinematic`.
    pub slab_stall: Option<SlabStall>,
    /// Every present plate boundary classed by the relative motion across it
    /// (`late::present_pairs`, codes `late::PairClass`): per cell, its east
    /// edge in the low four bits and its south edge in the high four, n x n.
    /// The velocities are each plate's nominal motion at the end of the
    /// history times its realised share over the last `RECENT_MOTION_MYR`
    /// window. A measurement only (plan 02.6-07).
    pub present_pairs: Vec<u8>,
    /// What the late reorganisation drew (`history.late`); `None` under
    /// `attractors` and `none`, or when the history is shorter than
    /// `history.late_myr`.
    pub late: Option<LateDiag>,
}

/// How a plate moved over the last `RECENT_MOTION_MYR` of the history.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlateMotion {
    /// Speed of the plate's translation as the rules draw it, mm/yr.
    pub nominal_mm_yr: f64,
    /// The same as the plate really moved: its mean displacement per step over
    /// the window, per Myr (the step's compression factor and any hold by the
    /// wall rule included), mm/yr.
    pub realised_mm_yr: f64,
    /// Mean share of its nominal step the wall rule allowed (1 when never held).
    pub wall_scale: f64,
    /// Cells the plate owns in the final composite (0 for a plate that is gone).
    pub cells: usize,
    /// Held back: it owns cells, its nominal speed is at least
    /// `STALLED_MIN_NOMINAL_MM_YR` and the wall rule allowed it under
    /// `STALLED_WALL_SCALE` of its step on average over the window.
    pub stalled: bool,
}

/// One 10 Myr window of the history: how many plates were stalled in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StallSample {
    /// History time at the end of the window, Myr.
    pub t_myr: f64,
    /// Plates stalled over the window (`PlateMotion::stalled`'s definition).
    pub stalled: usize,
    /// Plates owning cells at the end of the window.
    pub plates: usize,
}

/// Every plate's realised motion over one `RECENT_MOTION_MYR` window.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionWindow {
    /// History time at the end of the window, Myr.
    pub t_myr: f64,
    /// Realised speed of each plate over the window (`PlateMotion::
    /// realised_mm_yr`), mm/yr, in rank order.
    pub realised_mm_yr: Vec<f64>,
    /// Whether each plate owns cells at the end of the window.
    pub owns_cells: Vec<bool>,
}

/// The moment a plate became stalled (its wall share fell to 0 after a step
/// when it was not) and what the wall rule saw then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StallOnset {
    /// Step start, Myr.
    pub t_myr: f64,
    /// Continental cells of the plate that would stand on another continent
    /// one step further at the smallest scale the rule tries (a quarter step)
    /// and do not stand there now; 0 when the plate stalled with its welded
    /// partner.
    pub blocking_cells: usize,
    /// The plate's continental cells, cells on the edge of its continent and
    /// all its owned cells.
    pub continental_cells: usize,
    pub edge_cells: usize,
    pub owned_cells: usize,
    /// The stalled plate as it stood at the onset (a measurement only).
    pub plate: OnsetPlate,
    /// The plate whose continent covers most of the blocking cells; `None`
    /// when the plate stalled with its welded partner.
    pub blocker: Option<OnsetPlate>,
    /// Mean wrapped position of the blocking cells at the probe pose (coarse
    /// cells); `None` when none block.
    pub contact: Option<(f64, f64)>,
}

/// The world at the first convergence step, before it moved: a measurement
/// for how much crust the attractor phase moves.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvergenceStart {
    /// History time, Myr.
    pub t_myr: f64,
    /// Distance each plate had travelled by then, in domain widths, by rank
    /// (`WorldHistory::plate_travel`'s units).
    pub plate_travel: Vec<f64>,
    /// Whether each cell of the composite was continental crust, n x n.
    pub continental: Vec<bool>,
}

/// A plate at a stall onset: rank, continental centroid (wrapped, coarse
/// cells; `None` without continent) and its drawn velocity (vx, vz), mm/yr.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnsetPlate {
    pub rank: u8,
    pub centroid: Option<(f64, f64)>,
    pub velocity: (f64, f64),
}

/// The plate whose continent covers most of plate `i`'s blocking cells (the
/// continental cells that stand on another continent at the probe pose and
/// do not now) and the wrapped mean position of those cells; ties go to the
/// lower rank. A diagnostic: it changes nothing.
fn onset_contact(
    plate: &Plate,
    i: usize,
    step: (f64, f64, f64),
    ahead: Option<&Ahead<'_>>,
    scale: &[f64],
) -> (Option<usize>, Option<(f64, f64)>) {
    let Some(ahead) = ahead else {
        return (None, None);
    };
    let side = ahead.n as f64;
    let now = plate.continental_points(step, 0.0);
    let next = plate.continental_points(step, Plate::PROBE_SCALE);
    let mut by_plate: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
    let (mut sx, mut sz, mut count) = (0.0, 0.0, 0usize);
    for (&(x0, z0), &(x1, z1)) in now.iter().zip(&next) {
        if ahead.blocker(i, scale, x0, z0).is_some() {
            continue;
        }
        if let Some(q) = ahead.blocker(i, scale, x1, z1) {
            *by_plate.entry(q).or_default() += 1;
            sx += x1;
            sz += z1;
            count += 1;
        }
    }
    let blocker = by_plate
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
        .map(|(&q, _)| q);
    let contact = (count > 0).then(|| {
        let k = count as f64;
        (wrap_period(sx / k, side), wrap_period(sz / k, side))
    });
    (blocker, contact)
}

/// What `world_step` records about plates as the wall rule holds them.
#[derive(Debug, Default)]
struct WallDiag {
    /// Whether each plate was stalled in the previous step.
    stalled: Vec<bool>,
    onsets: Vec<StallOnset>,
    /// Continental crust consumed by overlaps and the thickening it became.
    overlap: OverlapBudget,
    /// What the proportional contact rule did, step by step (empty under the
    /// legacy rule).
    contact: contact::ContactLog,
    /// The welds' state (plan 02.6-06): not a diagnostic, it changes the
    /// history; untouched with both welds off.
    welds: WeldState,
}

/// One plate's contacts in a step (`pair_contacts`): its front cells and,
/// per partner plate, the hits and the contact length (cells).
type PairContact = (usize, Vec<(usize, usize, f64)>);

/// Each plate's contacts this step by partner (plan 02.6-06): the probe of
/// `Plate::contact_probe` with the partner kept. For every plate with
/// continental crust, its front cells (after its full nominal step, a
/// continental cell centre that leaves the plate's own continent or lands on
/// another's) and, per plate whose continent its front newly lands on with
/// the other plates moved by `assumed`, the hits and the contact length they
/// cross (cells; each hit over its step displacement, at least
/// `LENGTH_MIN_STEP_CELLS`). A probe: it changes nothing.
fn pair_contacts(
    plates: &[Plate],
    nominal: &[(f64, f64, f64)],
    a: &Ahead<'_>,
    assumed: &[f64],
) -> Vec<PairContact> {
    crate::par::map_ranges(plates.len(), |range| {
        range
            .map(|i| {
                let pl = &plates[i];
                if pl.continental_cell_count() == 0 {
                    return (0, Vec::new());
                }
                let now = pl.continental_points(nominal[i], 0.0);
                let next = pl.continental_points(nominal[i], 1.0);
                let mut front = 0;
                let mut by: std::collections::BTreeMap<usize, (usize, f64)> =
                    std::collections::BTreeMap::new();
                for (&(x0, z0), &(x1, z1)) in now.iter().zip(&next) {
                    let blocker = a.blocker(i, assumed, x1, z1);
                    if blocker.is_some() || a.roots[a.cell(x1, z1)] != i {
                        front += 1;
                        if let Some(q) = blocker
                            && a.open(i, assumed, x0, z0)
                        {
                            let d = ((x1 - x0) * (x1 - x0) + (z1 - z0) * (z1 - z0)).sqrt();
                            let e = by.entry(q).or_insert((0, 0.0));
                            e.0 += 1;
                            e.1 += 1.0 / d.max(LENGTH_MIN_STEP_CELLS);
                        }
                    }
                }
                (front, by.into_iter().map(|(q, (h, l))| (q, h, l)).collect())
            })
            .collect()
    })
}

/// The weld-group pairs in firm contact this step from `pair_contacts`: a
/// pair is firm when either group's hits on the other pass `is_firm` (share
/// of that group's front, or length on cells of `km_per_cell`), and each
/// group's continental area (km2) at the step's start.
fn pair_seen(
    contacts: &[PairContact],
    groups: &[usize],
    plates: &[Plate],
    km_per_cell: f64,
) -> PairSeen {
    use std::collections::BTreeMap;
    let cell_km2 = km_per_cell * km_per_cell;
    let mut continental_km2 = vec![0.0; plates.len()];
    for (i, pl) in plates.iter().enumerate() {
        continental_km2[groups[i]] += pl.continental_cell_count() as f64 * cell_km2;
    }
    let mut front = vec![0usize; plates.len()];
    for (i, (f, _)) in contacts.iter().enumerate() {
        front[groups[i]] += f;
    }
    // Hits and length one group puts on another, and hits per plate pair.
    let mut directed: BTreeMap<(usize, usize), (usize, f64)> = BTreeMap::new();
    // Keyed by (group pair, plate pair), each lower group first.
    type Carrier = ((usize, usize), (usize, usize));
    let mut carried: BTreeMap<Carrier, usize> = BTreeMap::new();
    for (i, (_, list)) in contacts.iter().enumerate() {
        for &(q, hits, length) in list {
            let (gi, gq) = (groups[i], groups[q]);
            if gi == gq {
                continue;
            }
            let e = directed.entry((gi, gq)).or_insert((0, 0.0));
            e.0 += hits;
            e.1 += length;
            let (pair, plates) = if gi < gq {
                ((gi, gq), (i, q))
            } else {
                ((gq, gi), (q, i))
            };
            *carried.entry((pair, plates)).or_insert(0) += hits;
        }
    }
    let mut firm: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
    for (&(gi, gq), &(hits, length)) in &directed {
        if is_firm(
            contact::contact_share(front[gi], hits),
            length * km_per_cell,
        ) {
            firm.insert((gi.min(gq), gi.max(gq)), (usize::MAX, usize::MAX));
        }
    }
    // The plate pair carrying most hits (ties to the lower plates).
    let mut most: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (&(pair, plates), &hits) in &carried {
        if let Some(slot) = firm.get_mut(&pair)
            && most.get(&pair).is_none_or(|&m| hits > m)
        {
            *slot = plates;
            most.insert(pair, hits);
        }
    }
    PairSeen {
        firm,
        continental_km2,
    }
}

/// The weld group of every one of `plates` plates: the lowest plate welded to
/// it through a chain of welded rifts (itself when none).
fn weld_groups(plates: usize, rifts: &[WorldRift]) -> Vec<usize> {
    let mut group: Vec<usize> = (0..plates).collect();
    fn find(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    for w in rifts.iter().filter(|w| w.rift.welded()) {
        let (a, b) = (
            find(&mut group, w.rift.parent),
            find(&mut group, w.rift.child),
        );
        let (lo, hi) = (a.min(b), a.max(b));
        group[hi] = lo;
    }
    (0..plates).map(|i| find(&mut group, i)).collect()
}

/// The window, Myr, over which a plate's realised motion is averaged.
pub const RECENT_MOTION_MYR: f64 = 10.0;
/// A plate the wall rule allowed less than this share of its step on average is
/// stalled.
pub const STALLED_WALL_SCALE: f64 = 0.25;
/// A plate nominally slower than this, mm/yr, is at rest, not stalled.
pub const STALLED_MIN_NOMINAL_MM_YR: f64 = 5.0;

/// Sums of a plate's per-step motion over the window.
#[derive(Debug, Clone, Copy, Default)]
struct RecentMotion {
    wall: f64,
    realised: f64,
    steps: usize,
}

impl RecentMotion {
    /// Mean share of the nominal step the wall rule allowed (1 with no steps).
    fn wall_scale(&self) -> f64 {
        if self.steps == 0 {
            1.0
        } else {
            self.wall / self.steps as f64
        }
    }

    /// Mean realised share of the nominal step, the compression factor included.
    fn realised_scale(&self) -> f64 {
        if self.steps == 0 {
            1.0
        } else {
            self.realised / self.steps as f64
        }
    }
}

/// A mantle plume of a world history.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlumeRecord {
    /// World-fixed position in coarse cells.
    pub at: (f64, f64),
    /// History time it was born, Myr (0 for a hashed plume).
    pub born_myr: f64,
    /// Buoyancy flux in kg/s (0 for a hashed plume, which carries none).
    pub flux_kg_s: f64,
    /// Realised speed in mm/yr of the plate over the plume over the last
    /// `RECENT_MOTION_MYR` of the history (0 for a hashed plume and where no
    /// plate lies over it).
    pub plate_mm_yr: f64,
    /// The same plate's nominal speed, mm/yr.
    pub nominal_mm_yr: f64,
}

/// Which term of a margin's regime driver R is larger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// The upper plate's motion with the downgoing plate's share
    /// (`v_up + 0.5 v_sub`).
    UpperPlate,
    /// Slab rollback.
    Rollback,
}

/// One present trench front cell under the subduction laws (`Rules::Physical`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarginRecord {
    /// Row-major coarse cell.
    pub cell: usize,
    /// Overriding plate's trench-normal speed, mm/yr, seaward positive.
    pub v_up: f64,
    /// Downgoing plate's trench-normal speed, mm/yr, trenchward positive.
    pub v_sub: f64,
    /// Slab rollback speed, mm/yr.
    pub v_roll: f64,
    /// Trench velocity, mm/yr, seaward positive.
    pub v_trench: f64,
    /// Slab dip, degrees.
    pub dip_deg: f64,
    /// Distance from the trench to the arc, km.
    pub arc_km: f64,
    /// `upper_plate_regime` code of the front cell.
    pub regime: u8,
    /// The larger term of the cell's regime driver.
    pub cause: Cause,
    /// Plate indices of the overriding and the downgoing plate.
    pub over: u8,
    pub down: u8,
}

/// Present-day coarse fields of a world history in the form the per-tile
/// history hands its stages (`History`), row-major n x n on the wrapped
/// domain: thickness after the margin collapse, belt memory carried one cell
/// out, and every distance measured across the seam. They are what the broad
/// and regional passes sample; the history's own fields above stay as the
/// plates left them.
#[derive(Debug, Clone, PartialEq)]
pub struct PresentFields {
    /// Metres, after the margin collapse (`taper_margins`).
    pub thickness: Vec<f64>,
    /// The episode id of each cell, with belt memory carried to its
    /// neighbours (`extend_belt_memory`).
    pub event_id: Vec<u16>,
    pub orogeny_type: Vec<u8>,
    /// Myr since that episode last touched the cell (0 where none did).
    pub orogeny_age: Vec<f64>,
    /// Axial strike of the last orogeny in degrees [0, 180) (0 where none).
    pub fold_dir: Vec<f64>,
    /// mm/yr, positive converges.
    pub closing_rate: Vec<f64>,
    /// mm/yr, positive left-lateral.
    pub shear_rate: Vec<f64>,
    /// Metres to the nearest active plate boundary cell, across the seam.
    pub plate_edge_dist: Vec<f64>,
    /// Extra seafloor depth of an active trench on the downgoing plate (m).
    pub trench_depth: Vec<f64>,
    pub strain: Vec<f64>,
    pub upper_plate_regime: Vec<u8>,
    pub wedge_position: Vec<f64>,
    /// Myr since a rule last thickened the cell without restamping it.
    pub deform_age: Vec<f64>,
    /// Metres of sediment cover.
    pub cover_thickness: Vec<f64>,
    pub belt_pos: Vec<f64>,
    pub belt_fill: Vec<f64>,
    /// Air-loaded mantle dynamic topography in metres, positive up, from the
    /// layered Stokes solve over the slab ledger at the end of the history
    /// (`physical.rules = physical`); `None` under the kinematic rules, which
    /// use the swell noise instead.
    pub dynamic_topography_m: Option<Vec<f64>>,
    /// Uplift rate of the dynamic topography in m/Myr: its difference between
    /// the present solve and the one `RATE_WINDOW_MYR` earlier, over that
    /// window; `None` under the kinematic rules. Stored for Phase 3 erosion,
    /// read by nothing yet, and not persisted in the history sidecar.
    pub uplift_rate_m_myr: Option<Vec<f64>>,
    /// Myr the cell has been uplifted: `physical.snapshot_myr` times the
    /// consecutive snapshots, back from the present, at or above
    /// `UPLIFT_THRESHOLD_M`; `None` under the kinematic rules. Same status as
    /// the rate.
    pub uplift_age_myr: Option<Vec<f64>>,
    /// Shear traction of the mantle flow on the base of the lid in Pa, as (x,
    /// z) components, from the present solve; `None` under the kinematic
    /// rules. Stored for the lithosphere work of 02.5, read by nothing here
    /// and not persisted in the history sidecar.
    pub basal_traction_pa: Option<(Vec<f32>, Vec<f32>)>,
    /// Metres (at most 0) the ribbons of the hotspot tracks sink continental
    /// ground by (`features::track_sink_field`); `None` under the kinematic
    /// rules. The broad pass applies it on continental cells only, capped at
    /// half the ground's height; not persisted in the history sidecar.
    pub hotspot_sink_m: Option<Vec<f64>>,
}

impl PresentFields {
    /// The fields of `cells` cells of quiet ground: no episode, boundary,
    /// trench, strain or cover, and the belt position of ground without a
    /// collision belt (1).
    pub fn quiet(cells: usize) -> PresentFields {
        let zero = vec![0.0; cells];
        PresentFields {
            thickness: zero.clone(),
            event_id: vec![0; cells],
            orogeny_type: vec![0; cells],
            orogeny_age: zero.clone(),
            fold_dir: zero.clone(),
            closing_rate: zero.clone(),
            shear_rate: zero.clone(),
            plate_edge_dist: zero.clone(),
            trench_depth: zero.clone(),
            strain: zero.clone(),
            upper_plate_regime: vec![0; cells],
            wedge_position: zero.clone(),
            deform_age: zero.clone(),
            cover_thickness: zero.clone(),
            belt_pos: vec![1.0; cells],
            belt_fill: zero,
            dynamic_topography_m: None,
            uplift_rate_m_myr: None,
            uplift_age_myr: None,
            basal_traction_pa: None,
            hotspot_sink_m: None,
        }
    }
}

/// Share of the per-tile history length (`wilson_cycles` x `cycle_myr`) a
/// world history lasts: 150 Myr at the defaults. The fastest plates still
/// cross `WORLD_TRAVEL_WIDTHS` domain widths, so this sets the plates' speed
/// in mm/yr (about 70 for the fastest at the default width). Over 500 Myr
/// they crept at under 30 mm/yr: the seafloor of the present day was almost
/// all older than 200 Myr, with no ridge left to see, and every range was
/// old, worn and low.
pub const WORLD_HISTORY_SHARE: f64 = 0.3;

/// The world path shifts the shared `regime_offset_mm_yr` by this many mm/yr
/// (the shared default stays 20, which pins the per-tile cache keys), so
/// `--set tectonics.regime_offset_mm_yr` still steers the world relative to
/// the default. A lower offset raises R = Vup + 0.5 Vsub - offset, so more
/// subduction margins shorten their upper plate into retro-arc fold-thrust
/// belts and fewer stretch it into back-arc basins (RESEARCH Finding 5: at the
/// shared 20, extension covered as much continental crust as shortening). The
/// survey's iteration 3 sweep at 98,304 blocks ranked world offsets of 0, 10
/// and 20; 10 is the one that keeps every hard check (an offset of 0 tripped
/// the 98,304 seam test by 0.9 m at one edge).
const WORLD_REGIME_OFFSET_DELTA_MM_YR: f32 = -10.0;

/// The world path shifts the shared `regime_neutral_mm_yr` (half-width of the
/// neutral band around R = 0) by this many mm/yr, clamped to its validated range when added, so
/// `--set tectonics.regime_neutral_mm_yr` still steers the world relative to
/// the default. A narrower band turns neutral margins into shortening or
/// extension; see `WORLD_REGIME_OFFSET_DELTA_MM_YR` and the survey's iteration
/// 3 sweep.
const WORLD_REGIME_NEUTRAL_DELTA_MM_YR: f32 = -5.0;

/// The shared `wedge_taper_deg` default, the point the world taper map is
/// anchored at (it pins the per-tile cache keys, so it must match
/// `TectonicsParams::default`; a test checks that).
const WORLD_WEDGE_TAPER_SHARED_DEG: f32 = 7.0;

/// The world path shifts the shared `wedge_taper_deg` by this many degrees at
/// the shared default, so the default world taper is
/// `WORLD_WEDGE_TAPER_SHARED_DEG + WORLD_WEDGE_TAPER_DELTA_DEG`, 1.1 degrees.
/// `wedge_width_m` (rules.rs) is `WEDGE_WIDTH_COMPRESSION` x sqrt(2 S h / tan
/// taper), so a lower taper widens every retro-arc wedge: at 1.1 degrees (a
/// widen factor of 2.5) each wedge is 2.5 times as wide, and the level inner
/// half the wedge builds at the crust ceiling (PLATEAU-RESEARCH Finding 3)
/// reaches back-arc plateau size. Picked from the survey's Altiplano widening
/// sweep; it is a history change (world tectonics 8).
///
/// A user override still steers: `world_params` maps the validated range
/// `[1, 20]` linearly through (shared 7.0 -> 1.1) and (1.0 -> 1.0), so every
/// value stays distinct and the world taper never reaches the floor early. A
/// plain additive delta (7.0 - 5.9) floored at 1.0, and a plain scale (p x
/// 1.1 / 7.0) floored at 1.0, both collapse every shared value below 6.9
/// (respectively 6.4) to the same world, since the default sits only 0.1 above
/// the floor. The default stays `7.0 - 5.9` computed in f32, one ulp below the
/// literal 1.1, because the world key hashes it.
const WORLD_WEDGE_TAPER_DELTA_DEG: f32 = -5.9;

/// World taper in degrees per shared degree: the slope of the line from
/// (the lowest valid taper -> itself) to (shared default -> world default).
const WORLD_WEDGE_TAPER_SLOPE: f32 = (WORLD_WEDGE_TAPER_SHARED_DEG + WORLD_WEDGE_TAPER_DELTA_DEG
    - WEDGE_TAPER_DEG_BOUNDS.0)
    / (WORLD_WEDGE_TAPER_SHARED_DEG - WEDGE_TAPER_DEG_BOUNDS.0);

/// The world path shifts the shared `wedge_max_width_m` by this many metres,
/// clamped to its validated range when added, so `--set tectonics.wedge_max_width_m` still
/// steers the world relative to the shared 150 km. The cap moves with the taper
/// (see `WORLD_WEDGE_TAPER_DELTA_DEG`): at the shared 150 km it would cut the
/// widened wedges back. 375 km is the widen factor 2.5 cap.
/// The delta is additive: the floor is unreachable (the shared minimum 10 km
/// gives 235 km), so no low override collapses, and only shared values above
/// 375 km meet the 600 km validated limit.
const WORLD_WEDGE_MAX_WIDTH_DELTA_M: f32 = 225_000.0;

/// The tectonics parameters the world history runs with: the shared
/// parameters `p` with every world-only delta applied (the two
/// `WORLD_REGIME_*` shifts and the two `WORLD_WEDGE_*` shifts today). This is the single place world-only tuning
/// is applied: `run_world` runs on its output, and `WorldConfig::resolve`
/// serialises it into the bytes the world key hashes, so a change to any delta
/// moves the world key with no version bump. Add every new world-only delta
/// here and nowhere else. `step_myr` is not set here: `run_world` derives it
/// from the domain size, which the key already carries through the geometry.
pub fn world_params(p: &TectonicsParams) -> TectonicsParams {
    TectonicsParams {
        regime_offset_mm_yr: clamp_to(
            REGIME_OFFSET_MM_YR_BOUNDS,
            p.regime_offset_mm_yr + WORLD_REGIME_OFFSET_DELTA_MM_YR,
        ),
        regime_neutral_mm_yr: clamp_to(
            REGIME_NEUTRAL_MM_YR_BOUNDS,
            p.regime_neutral_mm_yr + WORLD_REGIME_NEUTRAL_DELTA_MM_YR,
        ),
        // The deviation from the shared default is scaled, not the value: at
        // the default it is exactly 0.0 x slope, so the result is the default
        // world taper to the bit.
        wedge_taper_deg: clamp_to(
            WEDGE_TAPER_DEG_BOUNDS,
            (WORLD_WEDGE_TAPER_SHARED_DEG + WORLD_WEDGE_TAPER_DELTA_DEG)
                + (p.wedge_taper_deg - WORLD_WEDGE_TAPER_SHARED_DEG) * WORLD_WEDGE_TAPER_SLOPE,
        ),
        wedge_max_width_m: clamp_to(
            WEDGE_MAX_WIDTH_M_BOUNDS,
            p.wedge_max_width_m + WORLD_WEDGE_MAX_WIDTH_DELTA_M,
        ),
        ..p.clone()
    }
}

/// `v` clamped into the inclusive `(lo, hi)` bounds `TectonicsParams::validate`
/// enforces, so a world delta never takes a valid shared value out of range.
fn clamp_to((lo, hi): (f32, f32), v: f32) -> f32 {
    v.clamp(lo, hi)
}

/// Steps of a world history on an n-cell domain (`WORLD_TRAVEL_WIDTHS`).
pub fn world_steps(n: usize) -> usize {
    (WORLD_TRAVEL_WIDTHS * n as f64 / WORLD_STEP_CELLS).ceil() as usize
}

/// Runs the world history on the n x n torus keyed by `salt`: one seeded
/// supercontinent splits along its plates' boundaries and disperses, then
/// the continents converge on one to three seeded attractor points
/// (`world_layout`). The history lasts `WORLD_HISTORY_SHARE` of
/// `wilson_cycles` x `cycle_myr` Myr over `world_steps(n)` steps, so ages and
/// every Myr rate keep their per-tile meaning while the fastest plate moves
/// `WORLD_STEP_CELLS` per step; the
/// share spent dispersing is seeded, which places the present day in the
/// cycle. Motion is redrawn every `STEER_FRAC` of the side in the
/// no-net-rotation frame with no reference plate.
pub fn run_world(
    salt: u64,
    n: usize,
    p: &TectonicsParams,
    physical: &PhysicalParams,
) -> WorldHistory {
    run_world_reporting(salt, n, p, physical, &HistoryParams::default(), &|_, _| {})
}

/// [`run_world`] that calls `on_step(done, steps)` at the end of every step.
/// It only reports: no arithmetic or order changes.
///
/// Under `Rules::Physical` the history also keeps a ledger of what its
/// trenches subducted and ends with one layered mantle solve over it
/// (`PresentFields::dynamic_topography_m`); under `Rules::Kinematic` nothing
/// in the loop or the fields differs from the history before the physical
/// engine.
///
/// # Panics
///
/// Under `Rules::Physical` when `n` has a prime factor other than 2, 3 and 5
/// (`world_history_reporting` checks it first).
pub fn run_world_reporting(
    salt: u64,
    n: usize,
    p: &TectonicsParams,
    physical: &PhysicalParams,
    history: &HistoryParams,
    on_step: &dyn Fn(usize, usize),
) -> WorldHistory {
    let cell_m = COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK;
    let km_per_cell = cell_m / 1000.0;
    let world = world_layout::layout(salt, n, p, history);
    let mut plates = world.plates;
    let steps = world_steps(n);
    let total_myr = WORLD_HISTORY_SHARE * f64::from(p.wilson_cycles) * f64::from(p.cycle_myr);
    let dt = total_myr / steps as f64;
    let dispersal_steps = (world.dispersal_frac * steps as f64).round() as usize;
    // The rules read the step length from the parameters (`relax`).
    let wp = TectonicsParams {
        step_myr: dt as f32,
        ..world_params(p)
    };
    // The side-fraction bounds on band widths keep a small per-tile domain's
    // belts inside it; the world has no box to fit, so its bands take their
    // absolute widths whatever its size.
    let mut set = step_rules(&wp, (f64::INFINITY, cell_m), (salt, (0, 0)), 0.0);
    if physical.rules == Rules::Physical {
        set.arc.law = TrenchLaw::Physical(SubductionParams::from(physical));
    }
    for plate in &mut plates {
        let local = &mut plate.local;
        for l in 0..local.owned.len() {
            if local.owned[l] && local.crust_type[l] == CONTINENTAL {
                local.cover[l] = set.cover.max_m;
            }
        }
    }
    let mut plate_continental: Vec<bool> = plates.iter().map(|pl| pl.continental).collect();
    let mut speed = world.speed;
    let mut travel = vec![0.0; plates.len()];
    let mut rifts: Vec<WorldRift> = Vec::new();
    let rift_steps = micro_rift_steps(salt, dispersal_steps);
    let mut book = Episodes::with_cap(MAX_WORLD_EVENTS);
    let relict_seeded_km2 = seed_relicts(&mut plates, &world.relict, &mut book, n, cell_m);
    // Kinematic worlds hash their plumes into place; physical ones grow them
    // during the history (`check_plumes`), so start with none.
    let hashed = if physical.rules == Rules::Physical {
        Vec::new()
    } else {
        features::plumes(salt, n)
    };
    let mut plumes: Vec<PlumeRecord> = hashed
        .iter()
        .map(|p| PlumeRecord {
            at: p.at,
            born_myr: p.born_myr,
            flux_kg_s: p.flux_kg_s,
            plate_mm_yr: 0.0,
            nominal_mm_yr: 0.0,
        })
        .collect();
    let mut features = Features::new(salt, n, cell_m, hashed);
    let mut last: Option<Composite> = None;
    let mut compression = 0.0;
    let steer = ((STEER_FRAC * n as f64 / WORLD_STEP_CELLS).ceil() as usize).max(1);
    let mut ledger = (physical.rules == Rules::Physical).then(|| {
        let m = mantle::solve_cells(n).expect("the world path checks the domain size");
        SlabLedger::new(n, m, cell_m)
    });
    let solver = ledger.as_ref().map(|ledger| {
        let solve_cell_m = cell_m * (n / ledger.solve_cells()) as f64;
        Mantle::new(ledger.solve_cells(), solve_cell_m)
            .expect("the world path checks the domain size")
    });
    let plume_checks = if physical.rules == Rules::Physical {
        plume_check_steps(dt, steps)
    } else {
        Vec::new()
    };
    let snapshots = if physical.rules == Rules::Physical {
        snapshot_steps(
            dt,
            steps,
            f64::from(physical.snapshot_myr),
            physical.snapshots,
        )
    } else {
        Vec::new()
    };
    // Dynamic topography on the solve grid at each snapshot step, oldest first.
    let mut earlier: Vec<Vec<f64>> = Vec::new();
    // Each plate's realised share of its nominal step over the last full
    // window of the loop, which the snapshot plume heads read (the final solve
    // reads the window that ends at the present).
    let mut window_realised: Vec<f64> = Vec::new();
    let recent_steps = ((RECENT_MOTION_MYR / dt).ceil() as usize).max(1);
    let mut motion: Vec<RecentMotion> = Vec::new();
    let mut stall_samples: Vec<StallSample> = Vec::new();
    let mut motion_windows: Vec<MotionWindow> = Vec::new();
    let mut diag = WallDiag::default();
    let mut phase = Phase::Dispersal(world.centres.clone());
    // Pieces whose dispersal ended on the drift budget (`history.dispersal.
    // budget`); all false without one.
    let mut freed = vec![false; plates.len()];
    let mut convergence_start: Option<ConvergenceStart> = None;
    let mut together: Vec<(u8, u8)> = Vec::new();
    let mut carried: Vec<bool> = plate_continental.clone();
    let mut contacts: std::collections::BTreeSet<(u8, u8)> = std::collections::BTreeSet::new();
    // The late reorganisation's step (`history.late` other than `attractors`
    // and `none`): `late_myr` before the present, never at step 0.
    let late = history.late_in_force();
    let late_step = match late {
        Late::Attractors | Late::None => None,
        _ => {
            let back = (history.late_myr / dt).round() as usize;
            (back < steps).then(|| steps - back)
        }
    };
    let mut late_diag: Option<LateDiag> = None;
    for step in 0..steps {
        let t = step as f64 * dt;
        let converging = step >= dispersal_steps;
        if Some(step) == late_step
            && let Some(comp) = &last
        {
            let drawn = late_reorganisation(
                &plates,
                comp,
                (salt, n, km_per_cell, t),
                (world.centre, world.window),
                (late, history.late_place),
            );
            if let Some((motions, mut d)) = drawn {
                d.start_myr = t;
                late_diag = Some(d);
                phase = Phase::Late(motions);
            }
        }
        if step == dispersal_steps {
            if let Some(comp) = &last {
                (together, carried) = continents_together(comp, n);
                convergence_start = Some(ConvergenceStart {
                    t_myr: t,
                    plate_travel: travel.iter().map(|&d| d / n as f64).collect(),
                    continental: comp.crust_type.iter().map(|&c| c == CONTINENTAL).collect(),
                });
            }
            // Under any other `history.late` there is no attractor phase:
            // dispersal and the free drift run on until the late step.
            if late == Late::Attractors {
                phase = Phase::Convergence(assign_attractors(
                    &plates,
                    &world.attractors,
                    world.window,
                    n,
                ));
            }
        }
        for (k, _) in rift_steps.iter().enumerate().filter(|&(_, &at)| at == step) {
            let draw = MicroRiftDraw {
                salt,
                index: k as u64,
                t,
            };
            if let Some(w) = micro_rift(&mut plates, &draw, &wp, n, cell_m) {
                let parent = w.rift.parent;
                speed.push(speed[parent]);
                travel.push(0.0);
                freed.push(freed[parent]);
                plate_continental.push(true);
                match &mut phase {
                    Phase::Convergence(targets) => targets.push(targets[parent]),
                    Phase::Late(motions) => motions.push(motions[parent]),
                    Phase::Dispersal(_) => {}
                }
                rifts.push(w);
                // The sliver carries its volcanoes off with it.
                features.rehome(&plates);
            }
        }
        for w in &mut rifts {
            if t >= w.until_myr {
                w.rift.state = match w.rift.state {
                    RiftState::Rifting => RiftState::Failed,
                    RiftState::Drifting => RiftState::Done,
                    s => s,
                };
            }
        }
        if step % steer == 0 || step == dispersal_steps || Some(step) == late_step {
            if let Phase::Dispersal(centres) = &phase
                && history.budget > 0.0
            {
                for (i, plate) in plates.iter().enumerate() {
                    let Some(at) = continental_centroid(plate) else {
                        continue;
                    };
                    let share = centre_share(centres, at, n as f64);
                    freed[i] |= dispersal_spent(travel[i], share, history.budget, n);
                }
            }
            let motion = WorldMotion {
                salt,
                phase: &phase,
                speed: &speed,
                speed_max: f64::from(p.speed_max_mm_yr),
                history,
                freed: &freed,
            };
            draw_world_motions(&mut plates, &motion, n, km_per_cell);
        }
        apply_rift_motions(&mut plates, rifts.iter().map(|w| &w.rift), km_per_cell);
        let ctx = StepCtx { n, cell_m, t, dt };
        let (comp, f, wall) = world_step(
            &mut plates,
            &set,
            &ctx,
            &wp,
            last.as_ref(),
            (
                &mut book,
                &mut travel,
                &mut rifts,
                &mut features,
                ledger.as_mut().map(|ledger| (ledger, physical)),
                &mut diag,
            ),
            (WORLD_STEP_CELLS, history),
        );
        compression += f;
        motion.resize(plates.len(), RecentMotion::default());
        for (m, &w) in motion.iter_mut().zip(&wall) {
            m.wall += w;
            m.realised += f * w;
            m.steps += 1;
        }
        // Windows of `recent_steps` steps end at the last step and every
        // `recent_steps` before it: count the plates stalled in each full one.
        let from_end = steps - (step + 1);
        if from_end.is_multiple_of(recent_steps) {
            if motion.iter().any(|m| m.steps >= recent_steps) {
                window_realised = motion.iter().map(RecentMotion::realised_scale).collect();
                let (sample, window) =
                    stall_sample((step + 1) as f64 * dt, &plates, &comp, &motion);
                stall_samples.push(sample);
                motion_windows.push(window);
            }
            if from_end > 0 {
                motion.iter_mut().for_each(|m| *m = RecentMotion::default());
            }
        }
        if converging {
            continental_contacts(&comp, n, &mut contacts);
        }
        if let (Some(ledger), Some(mantle)) = (&ledger, &solver)
            && plume_checks.binary_search(&step).is_ok()
        {
            check_plumes(
                (ledger, mantle),
                physical,
                (step + 1) as f64 * dt,
                (&mut features, &mut plumes),
            );
        }
        if let (Some(ledger), Some(mantle)) = (&ledger, &solver)
            && snapshots.binary_search(&step).is_ok()
        {
            let t_snapshot = (step + 1) as f64 * dt;
            let heads = plume_heads(&plumes, &plates, &comp, (n, km_per_cell), &window_realised);
            let density = total_density(ledger, physical, &heads, t_snapshot);
            earlier.push(mantle.solve(&density));
        }
        last = Some(comp);
        on_step(step + 1, steps);
    }
    let t_end = steps as f64 * dt;
    let comp = last.unwrap_or_else(|| {
        let rule = GapRule {
            edge_band: 0.0,
            thickness: f64::from(p.oceanic_thickness_m),
            birth_new: 0.0,
            birth_edge: 0.0,
            suture_thickness: set.collision.base_m,
            suture_birth: -CONTINENTAL_AGE_MYR,
        };
        composite_wrapped(&mut plates, n, &rule, suture_hole_cap_cells(cell_m), None)
    });
    let bounds = classify(n, &comp.plate_id, p, true, |id, x, z| {
        plates[usize::from(id)].velocity_at(x, z, km_per_cell)
    });
    let continental_fraction = continental_fraction(&plates, &comp, n);
    let (mut present, bounds_kind, margins) =
        present_fields(&plates, &comp, bounds, (n, cell_m), (p, &set), &book, t_end);
    motion.resize(plates.len(), RecentMotion::default());
    let realised: Vec<f64> = motion.iter().map(RecentMotion::realised_scale).collect();
    let plate_motion = plate_motions(&plates, &comp, &motion);
    let present_pairs = late::present_pairs(&comp.plate_id, n, &|id, x, z| {
        let i = usize::from(id);
        let (vx, vz) = plates[i].velocity_at(x, z, km_per_cell);
        let share = realised.get(i).copied().unwrap_or(1.0);
        (vx * share, vz * share)
    });
    let slab_stall = ledger
        .as_ref()
        .map(|ledger| ledger.stalled_masses(t_end, f64::from(physical.lower_mantle_slowdown)));
    let mut mantle_diag = None;
    if let (Some(ledger), Some(mantle)) = (&ledger, &solver) {
        let heads = plume_heads(&plumes, &plates, &comp, (n, km_per_cell), &realised);
        for (plume, head) in plumes.iter_mut().zip(&heads) {
            let (vx, vz) = head.motion_m_s;
            plume.plate_mm_yr = (vx * vx + vz * vz).sqrt() * SECONDS_PER_YEAR * 1e3;
            let (nx, nz) = plate_nominal_at(&plates, &comp, plume.at, (n, km_per_cell));
            plume.nominal_mm_yr = (nx * nx + nz * nz).sqrt();
        }
        let (field, diag) = dynamic_topography((ledger, mantle), physical, &heads, t_end, n);
        present.dynamic_topography_m = Some(field);
        mantle_diag = Some(diag);
        let uplift = uplift_and_traction((ledger, mantle), physical, (&heads, earlier), t_end, n);
        present.uplift_rate_m_myr = Some(uplift.rate);
        present.uplift_age_myr = Some(uplift.age);
        present.basal_traction_pa = Some(uplift.traction);
    }
    // A plate rifted off after dispersal ended was not apart from anything
    // then, so its contacts are not collisions of parted continents.
    let was_carried = |plate: u8| carried.get(usize::from(plate)).copied().unwrap_or(false);
    let collisions = contacts
        .into_iter()
        .filter(|pair| {
            was_carried(pair.0) && was_carried(pair.1) && together.binary_search(pair).is_err()
        })
        .collect();
    let rifted = rifts.iter().map(|w| plates[w.rift.child].rank).collect();
    let contact_diag = (history.contact == Contact::Proportional).then(|| {
        let placed = |near: bool| -> Vec<f64> {
            (0..n * n)
                .map(|c| {
                    let l = comp.local[c];
                    if l == NO_CELL {
                        return 0.0;
                    }
                    let local = &plates[usize::from(comp.plate_id[c])].local;
                    if near {
                        local.placed_near[l]
                    } else {
                        local.placed_far[l]
                    }
                })
                .collect()
        };
        let at = (dt, km_per_cell, recent_steps);
        let mut end_cells = vec![0usize; plates.len()];
        for (&id, &t) in comp.plate_id.iter().zip(&comp.crust_type) {
            if t == CONTINENTAL
                && let Some(c) = end_cells.get_mut(usize::from(id))
            {
                *c += 1;
            }
        }
        let cell_km2 = km_per_cell * km_per_cell;
        let end_km2 = |p: usize| end_cells.get(p).map_or(0.0, |&c| c as f64 * cell_km2);
        let rift_child = |p: usize| rifts.iter().any(|w| w.rift.child == p);
        contact::ContactDiag {
            after_contact: diag
                .contact
                .after_contact(&|c, _| c > 0.0, at, WALL_MIN_KM2),
            after_firm_contact: diag.contact.after_contact(
                &|c, _| c > contact::FIRM_CONTACT_SHARE,
                at,
                WALL_MIN_KM2,
            ),
            after_firm_length: diag
                .contact
                .after_contact(&contact::is_firm, at, WALL_MIN_KM2),
            stall_split: diag.contact.stall_split(&motion_windows, dt, recent_steps),
            firm_at_end: diag.contact.firm_at_end(&motion_windows, dt, recent_steps),
            partners: diag.contact.partners((dt, cell_km2), &end_km2, &rift_child),
            consumers: diag.contact.consumers((dt, cell_km2, km_per_cell)),
            welds: std::mem::take(&mut diag.welds.done),
            active_pairs: diag.contact.pairs_since(steps.saturating_sub(recent_steps)),
            placed_src: (0..n * n)
                .map(|c| {
                    let l = comp.local[c];
                    if l == NO_CELL {
                        return contact::NO_SOURCE;
                    }
                    plates[usize::from(comp.plate_id[c])].local.placed_src[l]
                })
                .collect(),
            placement: std::mem::take(&mut diag.contact.placement),
            placed_near_m: placed(true),
            placed_far_m: placed(false),
        }
    });
    let features = features.present(&plates);
    let mut hotspot_tracks = Vec::new();
    if physical.rules == Rules::Physical {
        let positions: Vec<((f64, f64), u8)> = plumes
            .iter()
            .map(|p| {
                let (x, z) = p.at;
                let c = (z as usize).min(n - 1) * n + (x as usize).min(n - 1);
                (p.at, comp.plate_id[c])
            })
            .collect();
        hotspot_tracks =
            features::continental_tracks(&features, &positions, &continental_fraction, n, t_end);
        present.hotspot_sink_m = Some(features::track_sink_field(&hotspot_tracks, n, cell_m));
    }
    WorldHistory {
        n,
        cell_m,
        steps,
        dispersal_steps,
        t_end_myr: t_end,
        age: comp.birth.iter().map(|&b| t_end - b).collect(),
        crust_type: comp.crust_type,
        thickness: comp.thickness,
        plate_id: comp.plate_id,
        boundary_type: bounds_kind,
        continental_fraction,
        plate_travel: travel.iter().map(|&d| d / n as f64).collect(),
        plate_continental,
        collisions,
        attractors: world.attractors,
        compression: if steps == 0 {
            1.0
        } else {
            compression / steps as f64
        },
        rifted,
        reused_episodes: book.reused(),
        events: book.into_world_events(),
        event_id: comp.event,
        orogeny_type: comp.orogeny,
        features,
        hotspot_tracks,
        plumes,
        relict_seeded_km2,
        present,
        margins,
        mantle: mantle_diag,
        plate_motion,
        stall_samples,
        motion_windows,
        stall_onsets: diag.onsets,
        history: history.clone(),
        overlap: diag.overlap,
        contact_diag,
        supercontinent_centre: world.centre,
        dispersal_centres: world.centres.clone(),
        convergence_start,
        slab_stall,
        present_pairs,
        late: late_diag,
    }
}

/// The late reorganisation's motions (`late::late_motions`) for the plates
/// and composite `comp` of the step at history time `t`, with the
/// supercontinent's and the planned window's centres; `None` under
/// `attractors` and `none`.
fn late_reorganisation(
    plates: &[Plate],
    comp: &Composite,
    (salt, n, km_per_cell, t): (u64, usize, f64, f64),
    (old_centre, window): ((f64, f64), (f64, f64)),
    (kind, place): (Late, super::LatePlace),
) -> Option<(Vec<LateMotion>, LateDiag)> {
    let side = n as f64;
    let tau = std::f64::consts::TAU;
    // Wrapped (circular) centroids of every plate's owned cells.
    let mut sums = vec![[0.0f64; 5]; plates.len()];
    for c in 0..n * n {
        let i = usize::from(comp.plate_id[c]);
        if comp.local[c] == NO_CELL || i >= sums.len() {
            continue;
        }
        let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
        let s = &mut sums[i];
        s[0] += 1.0;
        s[1] += libm::cos(tau * x / side);
        s[2] += libm::sin(tau * x / side);
        s[3] += libm::cos(tau * z / side);
        s[4] += libm::sin(tau * z / side);
    }
    let at = |c: f64, s: f64| (libm::atan2(s, c) / tau * side).rem_euclid(side);
    let states: Vec<late::PlateState> = plates
        .iter()
        .zip(&sums)
        .map(|(plate, s)| late::PlateState {
            cells: s[0],
            centroid: (at(s[1], s[2]), at(s[3], s[4])),
            continental_centroid: continental_centroid(plate),
            reach_km: plate.spin_reach() * km_per_cell,
        })
        .collect();
    let continental: Vec<bool> = comp.crust_type.iter().map(|&c| c == CONTINENTAL).collect();
    let age: Vec<f64> = comp.birth.iter().map(|&b| t - b).collect();
    let w = late::LateWorld {
        salt,
        n,
        km_per_cell,
        plate_id: &comp.plate_id,
        continental: &continental,
        age_myr: &age,
        plates: &states,
        old_centre,
        window,
        place,
    };
    late::late_motions(kind, &w)
}

/// Stamps the relict belts into the plates' memory at t0 and logs each as one
/// Collision episode that ended before the history began. A belt belongs to
/// the two plates holding most of its continental cells (one plate twice when
/// a single plate holds it all, ascending ranks), and a belt with no
/// continental cell gets no event. Each seeded cell takes the belt's excess
/// thickness (capped at `MAX_THICKNESS_M`) and its memory of an old collision
/// orogen: event, code, age, strike, full strain and position across the
/// belt, with no fold fill so no fresh foothills are zoned. At t0 a plate's
/// frame is the world's, so a local cell's centre, floored and wrapped, is its
/// world cell. Returns the continental crust seeded, km2.
fn seed_relicts(
    plates: &mut [Plate],
    relict: &Relict,
    book: &mut Episodes,
    n: usize,
    cell_m: f64,
) -> f64 {
    let world_cell = |plate: &Plate, l: usize| {
        let (x, z) = plate.cell_centre(l);
        let wrap = |v: f64| (v.floor() as i64).rem_euclid(n as i64) as usize;
        wrap(z) * n + wrap(x)
    };
    let mut held = vec![vec![0usize; plates.len()]; relict.belts.len()];
    for (rank, plate) in plates.iter().enumerate() {
        let local = &plate.local;
        for l in 0..local.owned.len() {
            if local.owned[l] && local.crust_type[l] == CONTINENTAL {
                let belt = relict.belt[world_cell(plate, l)];
                if belt != 0 {
                    held[usize::from(belt) - 1][rank] += 1;
                }
            }
        }
    }
    let event: Vec<Option<u16>> = relict
        .belts
        .iter()
        .zip(&held)
        .map(|(belt, held)| {
            // The plate with most cells, then the next most (ties to the
            // lower rank), or the same plate when it holds the whole belt.
            let mut first: Option<usize> = None;
            for (rank, &k) in held.iter().enumerate() {
                if k > 0 && first.is_none_or(|f| k > held[f]) {
                    first = Some(rank);
                }
            }
            let first = first?;
            let mut second = first;
            let mut best = 0;
            for (rank, &k) in held.iter().enumerate() {
                if rank != first && k > best {
                    best = k;
                    second = rank;
                }
            }
            let pair = (first.min(second) as u8, first.max(second) as u8);
            Some(book.seed(
                EventKind::Collision,
                pair,
                (-belt.age_myr - RELICT_SPAN_MYR, -belt.age_myr),
            ))
        })
        .collect();
    let mut seeded = 0usize;
    for plate in plates.iter_mut() {
        for l in 0..plate.local.owned.len() {
            if !plate.local.owned[l] || plate.local.crust_type[l] != CONTINENTAL {
                continue;
            }
            let c = world_cell(plate, l);
            let belt = usize::from(relict.belt[c]);
            let Some(id) = belt.checked_sub(1).and_then(|b| event[b]) else {
                continue;
            };
            let local = &mut plate.local;
            local.thickness[l] = (local.thickness[l] + relict.excess_m[c]).min(MAX_THICKNESS_M);
            local.event[l] = id;
            local.orogeny[l] = EventKind::Collision.code();
            local.orogeny_t[l] = -relict.belts[belt - 1].age_myr;
            local.fold[l] = relict.strike_deg[c];
            local.strain[l] = FULL_STRAIN;
            local.belt_pos[l] = relict.across[c];
            local.belt_fill[l] = 0.0;
            seeded += 1;
        }
    }
    seeded as f64 * (cell_m / 1000.0) * (cell_m / 1000.0)
}

/// The present-day fields of a finished world history (`PresentFields`), by
/// the per-tile history's own rules on the wrapped composite. Also hands back
/// the boundary kinds, which the history keeps as its own field.
fn present_fields(
    plates: &[Plate],
    comp: &Composite,
    bounds: Boundaries,
    (n, cell_m): (usize, f64),
    (p, set): (&TectonicsParams, &StepRules),
    book: &Episodes,
    t_end: f64,
) -> (PresentFields, Vec<u8>, Vec<MarginRecord>) {
    let km_per_cell = cell_m / 1000.0;
    let frame = wrapped_frame(plates, km_per_cell);
    let (upper_plate_regime, samples) = rules::upper_plate_regime(
        plates,
        comp,
        &bounds,
        (n, cell_m),
        &set.arc,
        &frame,
        (book, t_end),
    );
    let neutral = set.arc.regime.neutral_mm_yr;
    let margins = samples
        .iter()
        .filter_map(|s| {
            s.margin.map(|m| MarginRecord {
                cell: s.cell,
                v_up: s.v_up,
                v_sub: s.v_sub,
                v_roll: m.v_roll,
                v_trench: m.v_trench,
                dip_deg: m.dip_deg,
                arc_km: m.arc_m / 1000.0,
                regime: rules::regime_of(m.r, neutral),
                cause: m.cause,
                over: s.over,
                down: s.down,
            })
        })
        .collect();
    let wedge_position = rules::wedge_position(
        plates,
        comp,
        &bounds,
        (n, cell_m),
        &set.arc,
        &frame,
        (book, t_end),
    );
    let trench = TrenchParams {
        width_m: f64::from(p.trench_width_m),
        depth_m: f64::from(p.trench_depth_m),
    };
    let trench_depth = rules::trench_depth(comp, &bounds, (n, cell_m), &trench, book);
    let boundary: Vec<bool> = bounds.kind.iter().map(|&k| k != INTERIOR).collect();
    let plate_edge_dist = torus::distance_transform(&boundary, n)
        .into_iter()
        .map(|d| (d * cell_m).min(MAX_EDGE_DIST_M))
        .collect();
    // The margin collapse and belt memory change thickness and codes, so they
    // run on a copy of the fields they touch.
    let mut c = Composite {
        wrapped: true,
        plate_id: Vec::new(),
        local: Vec::new(),
        crust_type: comp.crust_type.clone(),
        thickness: comp.thickness.clone(),
        birth: Vec::new(),
        event: comp.event.clone(),
        orogeny: comp.orogeny.clone(),
        orogeny_t: comp.orogeny_t.clone(),
        deform_t: Vec::new(),
        strain: Vec::new(),
        fold: comp.fold.clone(),
        shortening_km: Vec::new(),
        cover: Vec::new(),
        belt_pos: comp.belt_pos.clone(),
        belt_fill: comp.belt_fill.clone(),
    };
    taper_margins(
        &mut c,
        n,
        set.collision.base_m,
        f64::from(p.margin_taper_m) / cell_m,
    );
    extend_belt_memory(&mut c, n, set.collision.base_m);
    let (belt_pos, belt_fill) = belt_fields(&c, n);
    let orogeny_age = c
        .orogeny
        .iter()
        .zip(&c.orogeny_t)
        .map(|(&code, &t)| if code == 0 { 0.0 } else { t_end - t })
        .collect();
    let fold_dir = c
        .orogeny
        .iter()
        .zip(&c.fold)
        .map(|(&code, &fold)| if code == 0 { 0.0 } else { fold })
        .collect();
    let deform_age = comp
        .deform_t
        .iter()
        .map(|&t| if t > 0.0 { t_end - t } else { t_end })
        .collect();
    let fields = PresentFields {
        thickness: c.thickness,
        event_id: c.event,
        orogeny_type: c.orogeny,
        orogeny_age,
        fold_dir,
        closing_rate: bounds.closing,
        shear_rate: bounds.shear,
        plate_edge_dist,
        trench_depth,
        strain: comp.strain.clone(),
        upper_plate_regime,
        wedge_position,
        deform_age,
        cover_thickness: comp.cover.clone(),
        belt_pos,
        belt_fill,
        dynamic_topography_m: None,
        uplift_rate_m_myr: None,
        uplift_age_myr: None,
        basal_traction_pa: None,
        hotspot_sink_m: None,
    };
    (fields, bounds.kind, margins)
}

const SALT_WORLD_RIFT: u64 = 0x5752_4654; // "WRFT"
/// Fewest and most microcontinent rifts a world history tries, at hashed
/// steps within `MICRO_RIFT_WINDOW` of its dispersal phase. Slivers tear off
/// while the supercontinent breaks up, as rifting goes with dispersal in the
/// cycle, and have broken up and drifted before convergence begins, so each
/// joins convergence with an attractor of its own. Rifting during
/// convergence left welded pairs stalled against converging continents: a
/// blocked sliver held its parent back for the whole weld.
const MICRO_RIFTS: (u64, u64) = (2, 4);
const MICRO_RIFT_WINDOW: (f64, f64) = (0.05, 0.6);
/// A rift tears a sliver off a continent at least this large (km²).
const MICRO_PARENT_MIN_KM2: f64 = 400_000.0;
/// The sliver's continental area is drawn in this range (km²), the size of
/// the Seychelles bank to Sri Lanka and twice over, and a rift whose warped
/// line leaves the sliver outside `MICRO_KEEP_KM2` does not happen.
const MICRO_AREA_KM2: (f64, f64) = (20_000.0, 150_000.0);
const MICRO_KEEP_KM2: (f64, f64) = (10_000.0, 200_000.0);
/// Myr from the start of rifting to breakup, hashed in this range; a rift
/// that has not broken up by twice its time fails and the halves stay welded.
const MICRO_BREAKUP_MYR: (f64, f64) = (15.0, 40.0);
/// After breakup the sliver drifts away from its parent for this long, then
/// moves on its own.
const MICRO_DRIFT_MYR: f64 = 40.0;
/// Drift speed away from the parent, as a fraction of `speed_max_mm_yr`.
const MICRO_DRIFT_SPEED: (f64, f64) = (0.2, 0.5);
/// The rift line wanders by this fraction of the sliver's extent (the square
/// root of its cell count), over this fraction of it along strike.
const MICRO_WARP_FRAC: f64 = 0.1;
const MICRO_WARP_WAVELENGTH_FRAC: f64 = 0.6;

/// One microcontinent rift of the world history and the time (Myr) its
/// current state ends: a rifting pair fails then, a drifting sliver moves on
/// its own.
struct WorldRift {
    rift: Rift,
    until_myr: f64,
}

/// The steps at which a world history keyed by `salt`, dispersing for
/// `steps` steps, tries its microcontinent rifts, in rift order.
fn micro_rift_steps(salt: u64, steps: usize) -> Vec<usize> {
    let r = |j: u64| f64::from(unit_f32(hash(salt, SALT_WORLD_RIFT, 0, 0, j)));
    let span = MICRO_RIFTS.1 - MICRO_RIFTS.0 + 1;
    let count = MICRO_RIFTS.0 + ((r(0) * span as f64) as u64).min(span - 1);
    let (lo, hi) = MICRO_RIFT_WINDOW;
    (0..count)
        .map(|k| ((lo + (hi - lo) * r(1 + k)) * steps as f64) as usize)
        .collect()
}

/// The draws of one microcontinent rift: the world salt, the rift's index
/// and the history time it starts at.
struct MicroRiftDraw {
    salt: u64,
    index: u64,
    t: f64,
}

/// Tears a microcontinent sliver off a large continent (R8 rifted pieces;
/// findings section 2, continental rift). The parent is hashed among the
/// plates whose continental crust covers at least `MICRO_PARENT_MIN_KM2`
/// (rank order). A hashed direction picks the margin: the rift line runs
/// across it, its normal along the direction, placed so the continental
/// cells beyond it cover a hashed area in `MICRO_AREA_KM2`, and wanders as a
/// tile rift's line does (`RiftZone::offset`). The continental cells beyond
/// the warped line move to a new plate (`Plate::split_off`) with the next
/// rank; the ocean floor stays with the parent, and the gap that opens
/// behind the sliver fills with new seafloor. Both halves thin across the
/// line until breakup, hashed in `MICRO_BREAKUP_MYR`, and the sliver then
/// drifts away (`apply_rift_motions`). Nothing happens, and `None` is
/// returned, when no plate is large enough, the world holds
/// `MAX_WORLD_PLATES`, or the sliver would fall outside `MICRO_KEEP_KM2`.
fn micro_rift(
    plates: &mut Vec<Plate>,
    draw: &MicroRiftDraw,
    p: &TectonicsParams,
    n: usize,
    cell_m: f64,
) -> Option<WorldRift> {
    let r = |j: u64| {
        f64::from(unit_f32(hash(
            draw.salt,
            SALT_WORLD_RIFT,
            1,
            0,
            draw.index * 8 + j,
        )))
    };
    if plates.len() >= super::MAX_WORLD_PLATES {
        return None;
    }
    let cell_km2 = (cell_m / 1000.0) * (cell_m / 1000.0);
    let large: Vec<usize> = (0..plates.len())
        .filter(|&i| {
            let pl = &plates[i];
            !pl.removed && pl.continental_cells().len() as f64 * cell_km2 >= MICRO_PARENT_MIN_KM2
        })
        .collect();
    if large.is_empty() {
        return None;
    }
    let parent = large[((r(0) * large.len() as f64) as usize).min(large.len() - 1)];
    let cells = plates[parent].continental_cells();
    let count = cells.len() as f64;
    let centroid = (
        cells.iter().map(|c| c.0).sum::<f64>() / count,
        cells.iter().map(|c| c.1).sum::<f64>() / count,
    );
    let angle = std::f64::consts::TAU * r(1);
    let normal = (libm::cos(angle), libm::sin(angle));
    let (lo, hi) = MICRO_AREA_KM2;
    let want = (((lo + (hi - lo) * r(2)) / cell_km2).round() as usize).clamp(1, cells.len() - 1);
    // The line lies between the `want`-th and the next cell along the normal.
    let mut along: Vec<f64> = cells
        .iter()
        .map(|&(x, z)| (x - centroid.0) * normal.0 + (z - centroid.1) * normal.1)
        .collect();
    along.sort_by(|a, b| b.total_cmp(a));
    let at = 0.5 * (along[want - 1] + along[want]);
    let extent = (want as f64).sqrt();
    let (b_lo, b_hi) = MICRO_BREAKUP_MYR;
    let breakup_myr = b_lo + (b_hi - b_lo) * r(3);
    let stretch = f64::from(p.continental_thickness_m) / f64::from(p.breakup_thickness_m);
    let strain = libm::log(stretch) / breakup_myr;
    let zone_m = f64::from(p.rift_zone_m);
    let child = plates.len();
    let zone = RiftZone {
        plates: (parent, child),
        point: (centroid.0 + at * normal.0, centroid.1 + at * normal.1),
        normal,
        warp: MICRO_WARP_FRAC * extent,
        warp_wavelength: MICRO_WARP_WAVELENGTH_FRAC * extent,
        warp_key: (draw.salt, (0, 0), draw.index),
        zone: zone_m / cell_m,
        strain,
        floor_m: f64::from(p.breakup_thickness_m),
    };
    let pl = &plates[parent];
    let take: Vec<bool> = (0..pl.local.owned.len())
        .map(|l| {
            pl.local.owned[l] && pl.local.crust_type[l] == CONTINENTAL && {
                let (bx, bz) = pl.cell_centre(l);
                zone.offset(bx, bz) > 0.0
            }
        })
        .collect();
    let area = take.iter().filter(|&&t| t).count() as f64 * cell_km2;
    if !(MICRO_KEEP_KM2.0..=MICRO_KEEP_KM2.1).contains(&area) {
        return None;
    }
    let half = plates[parent].split_off(child as u8, &take, n);
    plates.push(half);
    let (d_lo, d_hi) = MICRO_DRIFT_SPEED;
    Some(WorldRift {
        rift: Rift {
            parent,
            child,
            zone,
            drift_speed: (d_lo + (d_hi - d_lo) * r(4)) * f64::from(p.speed_max_mm_yr),
            drift_dir: (0.0, 0.0),
            rate: strain * 2.0 * zone_m * 1e-3,
            state: RiftState::Rifting,
        },
        until_myr: draw.t + 2.0 * breakup_myr,
    })
}

/// The part of the cycle the world is in.
enum Phase {
    /// The continents spread out from the supercontinent's centre (coarse
    /// cells), or with several starting landmasses each from the nearest of
    /// their centres.
    Dispersal(Vec<(f64, f64)>),
    /// The point each continental plate converges on (coarse cells).
    Convergence(Vec<Option<(f64, f64)>>),
    /// The late reorganisation (`history.late`, plan 02.6-07): every
    /// plate's motion drawn at its start, kept to the present.
    Late(Vec<LateMotion>),
}

/// Each plate's continental centroid and continental cell count, if it
/// carries continent.
fn continents(plates: &[Plate]) -> Vec<Option<((f64, f64), f64)>> {
    plates
        .iter()
        .map(|plate| {
            continental_centroid(plate).map(|c| (c, plate.continental_cells().len() as f64))
        })
        .collect()
}

/// The direction plate `i`'s continent is pushed while dispersing: the sum,
/// over every other continent, of the unit vector from it to this one on the
/// torus, weighted by its area over the distance between centroids (at least
/// one cell). Pieces of the supercontinent push apart and spread over the
/// world; `None` when the pushes cancel.
fn repulsion(pieces: &[Option<((f64, f64), f64)>], i: usize, side: f64) -> Option<(f64, f64)> {
    let ((cx, cz), _) = pieces[i]?;
    let (mut fx, mut fz) = (0.0, 0.0);
    for (j, piece) in pieces.iter().enumerate() {
        let Some(((ox, oz), area)) = *piece else {
            continue;
        };
        if j == i {
            continue;
        }
        let (dx, dz) = (wrap_offset(ox, cx, side), wrap_offset(oz, cz, side));
        let d = (dx * dx + dz * dz).sqrt().max(1.0);
        fx += area * dx / (d * d);
        fz += area * dz / (d * d);
    }
    let len = (fx * fx + fz * fz).sqrt();
    (len > 1e-12).then(|| (fx / len, fz / len))
}

/// What `draw_world_motions` steers by.
struct WorldMotion<'a> {
    salt: u64,
    phase: &'a Phase,
    speed: &'a [f64],
    speed_max: f64,
    /// The dispersal settings (swirl, sideways drift).
    history: &'a HistoryParams,
    /// Pieces whose dispersal ended on the drift budget.
    freed: &'a [bool],
}

/// The dispersal centre nearest `at` on the `side`-cell torus (ties to the
/// lower index); the only one under the legacy setting.
fn nearest_centre(centres: &[(f64, f64)], at: (f64, f64), side: f64) -> (f64, f64) {
    if centres.len() == 1 {
        return centres[0];
    }
    let mut best = (f64::INFINITY, centres[0]);
    for &c in centres {
        let (dx, dz) = (wrap_offset(c.0, at.0, side), wrap_offset(c.1, at.1, side));
        let d = dx * dx + dz * dz;
        if d < best.0 {
            best = (d, c);
        }
    }
    best.1
}

/// How far `at` lies from its nearest dispersal centre, as a share of half
/// the side: the larger wrapped axis offset, as the far-seam rings measure
/// it (`report::breathe::seam_ring`).
fn centre_share(centres: &[(f64, f64)], at: (f64, f64), side: f64) -> f64 {
    centres
        .iter()
        .map(|&c| {
            wrap_offset(c.0, at.0, side)
                .abs()
                .max(wrap_offset(c.1, at.1, side).abs())
        })
        .fold(f64::INFINITY, f64::min)
        / (0.5 * side)
}

/// Whether a piece's dispersal has ended on the drift `budget` (a share of
/// half the side; 0 is none) on an `n`-cell domain: it has travelled
/// `travel_cells` at least the budget, or its continental centroid stands
/// `share` of half the side from its centre, at least
/// `DISPERSAL_SEAM_NEAR`, near the far seam.
fn dispersal_spent(travel_cells: f64, share: f64, budget: f64, n: usize) -> bool {
    budget > 0.0
        && (travel_cells >= budget * 0.5 * n as f64
            || share >= super::history_params::DISPERSAL_SEAM_NEAR)
}

/// A dispersing piece's heading: `out`, the unit vector away from its
/// centre, turned by `swirl` radians (anticlockwise in x, z) and given a
/// sideways component `sideways` (-1..=1) of the outward one, then made unit
/// again. Unchanged when both are 0 (the legacy setting).
fn dispersal_heading(out: (f64, f64), swirl: f64, sideways: f64) -> (f64, f64) {
    let (mut hx, mut hz) = out;
    if swirl != 0.0 {
        let (c, s) = (libm::cos(swirl), libm::sin(swirl));
        (hx, hz) = (c * hx - s * hz, s * hx + c * hz);
    }
    if sideways != 0.0 {
        let (px, pz) = (-hz, hx);
        (hx, hz) = (hx + sideways * px, hz + sideways * pz);
        let len = (hx * hx + hz * hz).sqrt();
        (hx, hz) = (hx / len, hz / len);
    }
    (hx, hz)
}

/// Draws every plate's motion. A plate keeps its seeded speed (a fraction of
/// speed_max) for the whole history. While dispersing, a continental plate
/// heads straight away from the supercontinent's centre at `speed_max`
/// times its distance over the farthest piece's (at least
/// `DISPERSE_MIN_SPEED`), so the supercontinent spreads like a rising dome
/// and every piece parts from its neighbours (the repulsion only breaks a tie
/// at the centre).
/// The dispersal settings change this only when they are not legacy: with
/// several landmasses a piece heads away from the nearest centre; its
/// heading turns by the swirl and gains its hashed sideways share
/// (`dispersal_heading`); a piece whose drift budget is spent drifts on its
/// hashed heading at `FREE_DRIFT_SPEED`.
/// While converging, it heads for its attractor, turned by a hashed wobble and
/// slowing within `ARRIVE_FRAC` of the side. An oceanic plate keeps one hashed
/// heading for the whole history. Continental plates spin, within
/// `SPIN_SHARE`, while converging. The plates' area-weighted mean velocity
/// (`wrapped_frame`) is then taken out, so speeds are measured in the
/// no-net-rotation frame and no plate is a fixed reference.
fn draw_world_motions(plates: &mut [Plate], m: &WorldMotion, n: usize, km_per_cell: f64) {
    let side = n as f64;
    if let Phase::Late(motions) = m.phase {
        // The late reorganisation's motions, every plate, then the same
        // no-net-rotation frame as below.
        for (plate, late) in plates.iter_mut().zip(motions) {
            plate.vx = late.vx;
            plate.vz = late.vz;
            plate.omega = late.omega;
        }
        let frame = wrapped_frame(plates, km_per_cell);
        for plate in plates.iter_mut() {
            plate.vx -= frame.vx;
            plate.vz -= frame.vz;
        }
        return;
    }
    let pieces = continents(plates);
    // The farthest piece from the centre while dispersing, at least a cell.
    let spread = match m.phase {
        Phase::Dispersal(centres) => pieces
            .iter()
            .flatten()
            .map(|&((cx, cz), _)| {
                let centre = nearest_centre(centres, (cx, cz), side);
                let (dx, dz) = (
                    wrap_offset(centre.0, cx, side),
                    wrap_offset(centre.1, cz, side),
                );
                (dx * dx + dz * dz).sqrt()
            })
            .fold(1.0, f64::max),
        Phase::Convergence(_) | Phase::Late(_) => 1.0,
    };
    for (i, plate) in plates.iter_mut().enumerate() {
        let r = |j: u64| {
            f64::from(unit_f32(hash(
                m.salt,
                SALT_WORLD_MOTION,
                0,
                0,
                4 * i as u64 + j,
            )))
        };
        let mut speed = m.speed[i] * m.speed_max;
        let angle = std::f64::consts::TAU * r(0);
        let mut heading = (libm::cos(angle), libm::sin(angle));
        let mut spins = false;
        match (m.phase, pieces[i]) {
            (Phase::Dispersal(_), Some(_)) if m.freed[i] => {
                // The drift budget is spent: a slow free drift on the
                // plate's hashed heading.
                speed = FREE_DRIFT_SPEED * m.speed_max;
            }
            (Phase::Dispersal(centres), Some(((cx, cz), _))) => {
                // Homologous spreading: each piece moves straight away from
                // the supercontinent's centre at a speed in proportion to its
                // distance from it, so every pair of neighbours parts and no
                // piece runs into the one ahead of it.
                let centre = nearest_centre(centres, (cx, cz), side);
                let (dx, dz) = (
                    wrap_offset(centre.0, cx, side),
                    wrap_offset(centre.1, cz, side),
                );
                let d = (dx * dx + dz * dz).sqrt();
                if d > 1e-9 {
                    heading = (dx / d, dz / d);
                } else if let Some(push) = repulsion(&pieces, i, side) {
                    heading = push;
                }
                let h = m.history;
                if h.swirl_deg != 0.0 || h.sideways != 0.0 {
                    let sideways = if h.sideways != 0.0 {
                        h.sideways * (2.0 * r(3) - 1.0)
                    } else {
                        0.0
                    };
                    heading = dispersal_heading(heading, h.swirl_rad(), sideways);
                }
                speed = m.speed_max * (d / spread).clamp(DISPERSE_MIN_SPEED, 1.0);
            }
            (Phase::Convergence(targets), Some(((cx, cz), _))) => {
                spins = true;
                if let Some((ax, az)) = targets[i] {
                    let (dx, dz) = (wrap_offset(cx, ax, side), wrap_offset(cz, az, side));
                    let len = (dx * dx + dz * dz).sqrt();
                    speed *= (len / (ARRIVE_FRAC * side)).min(1.0);
                    if len > 1e-9 {
                        let w = (2.0 * r(1) - 1.0) * CONVERGE_WOBBLE;
                        let (cw, sw) = (libm::cos(w), libm::sin(w));
                        heading = ((cw * dx - sw * dz) / len, (sw * dx + cw * dz) / len);
                    }
                }
            }
            (Phase::Late(_), _) | (_, None) => {}
        }
        plate.vx = speed * heading.0;
        plate.vz = speed * heading.1;
        let reach_km = plate.spin_reach() * km_per_cell;
        plate.omega = if spins && reach_km > 0.0 {
            (2.0 * r(2) - 1.0) * SPIN_SHARE * speed / reach_km
        } else {
            0.0
        };
    }
    let frame = wrapped_frame(plates, km_per_cell);
    for plate in plates.iter_mut() {
        plate.vx -= frame.vx;
        plate.vz -= frame.vz;
    }
}

/// The point each plate converges on (`None` for a plate without continent).
/// The last of `attractors` lies out in the cropped-away ocean, the others in
/// the planned playable window centred on `window`. Continental plates are
/// ranked by how far their continental centroid lies from the window centre
/// (the larger wrapped axis offset, so the window's square shape counts; ties
/// to the lower rank). The nearest head for their nearest window attractor
/// (ties to the lower index), until they hold the window's share of the
/// domain's area of all continental crust; the rest head for the outside
/// attractor. The window so gathers about its fair share of land, and its
/// border band, between the two gatherings, tends to stay open sea.
fn assign_attractors(
    plates: &[Plate],
    attractors: &[(f64, f64)],
    window: (f64, f64),
    n: usize,
) -> Vec<Option<(f64, f64)>> {
    let side = n as f64;
    let half = world_layout::WINDOW_HALF_FRAC * side;
    let window_share = (2.0 * half / side) * (2.0 * half / side);
    let outside = attractors.len() - 1;
    let pieces: Vec<Option<((f64, f64), f64)>> = plates
        .iter()
        .map(|plate| {
            let centroid = continental_centroid(plate)?;
            Some((centroid, plate.continental_cells().len() as f64))
        })
        .collect();
    let total: f64 = pieces.iter().flatten().map(|&(_, area)| area).sum();
    let mut order: Vec<(f64, usize)> = pieces
        .iter()
        .enumerate()
        .filter_map(|(i, piece)| {
            let ((cx, cz), _) = (*piece)?;
            let d = wrap_offset(window.0, cx, side)
                .abs()
                .max(wrap_offset(window.1, cz, side).abs());
            Some((d, i))
        })
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut inside = vec![false; plates.len()];
    let mut gathered = 0.0;
    for &(_, i) in &order {
        let area = pieces[i].map_or(0.0, |(_, area)| area);
        if gathered + 0.5 * area > window_share * total {
            break;
        }
        inside[i] = true;
        gathered += area;
    }
    pieces
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            let ((cx, cz), _) = (*piece)?;
            if !inside[i] {
                return Some(attractors[outside]);
            }
            let mut best = (f64::INFINITY, 0);
            for (a, &(ax, az)) in attractors[..outside].iter().enumerate() {
                let (dx, dz) = (wrap_offset(cx, ax, side), wrap_offset(cz, az, side));
                let d = dx * dx + dz * dz;
                if d < best.0 {
                    best = (d, a);
                }
            }
            Some(attractors[best.1])
        })
        .collect()
}

/// Plate pairs whose continental crust shares a wrapped landmass on `comp`
/// (ascending), and which plates carry continental crust there.
fn continents_together(comp: &Composite, n: usize) -> (Vec<(u8, u8)>, Vec<bool>) {
    let land: Vec<bool> = comp.crust_type.iter().map(|&t| t == CONTINENTAL).collect();
    let (label, count) = torus::components(&land, n);
    let plates = comp.plate_id.iter().copied().max().map_or(0, usize::from) + 1;
    let mut on: Vec<Vec<bool>> = vec![vec![false; count as usize]; plates];
    let mut carried = vec![false; plates];
    for c in 0..n * n {
        if land[c] {
            let p = usize::from(comp.plate_id[c]);
            on[p][label[c] as usize] = true;
            carried[p] = true;
        }
    }
    let mut pairs = Vec::new();
    for a in 0..plates {
        for b in a + 1..plates {
            if on[a].iter().zip(&on[b]).any(|(&x, &y)| x && y) {
                pairs.push((a as u8, b as u8));
            }
        }
    }
    (pairs, carried)
}

/// Adds every pair of plates whose continental crust touches across a wrapped
/// 4-neighbour edge on `comp`, lower rank first.
fn continental_contacts(
    comp: &Composite,
    n: usize,
    pairs: &mut std::collections::BTreeSet<(u8, u8)>,
) {
    // Rows on threads, each range's pairs deduplicated, then merged in order.
    let found = crate::par::map_ranges(n, |rows| {
        let mut local = std::collections::BTreeSet::new();
        for c in rows.start * n..rows.end * n {
            if comp.crust_type[c] != CONTINENTAL {
                continue;
            }
            let a = comp.plate_id[c];
            for nc in torus::neighbours4(c, n) {
                let b = comp.plate_id[nc];
                if b != a && comp.crust_type[nc] == CONTINENTAL {
                    local.insert((a.min(b), a.max(b)));
                }
            }
        }
        local.into_iter().collect()
    });
    pairs.extend(found);
}

/// The initial plates: seeds, Voronoi ownership (ties to the lower rank), and
/// continental fragments owned by the plate holding each fragment centre, plus
/// the optional microplate (rank after the seeds) holding the microcontinent and
/// a ring of ocean. Returns the plates in rank order and the index of the
/// reference plate, the one holding the largest fragment.
fn layout(spec: &ContinentSpec, p: &TectonicsParams, n: usize, band: f64) -> (Vec<Plate>, usize) {
    let side = n as f64;
    let seeds = seeds(spec, p, side);
    let fragments = fragments(spec, p, side);
    let warped = outline_warp(spec, n, OUTLINE_WARP_FRAC);
    let scale = fragment_scale(&fragments, &warped, p, n, band);
    let fragment_plate: Vec<u8> = fragments
        .iter()
        .map(|f| nearest_seed(&seeds, f.x, f.z))
        .collect();
    let centre = |c: usize| ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
    let main: Vec<Option<usize>> = (0..n * n)
        .map(|c| continental_fragment(&fragments, scale, band, side, centre(c), warped[c]))
        .collect();
    let main_mask: Vec<bool> = main.iter().map(Option::is_some).collect();
    let micro = microcontinent(spec, p, n, band, &main_mask);
    let micro_rank = seeds.len() as u8;
    let mut cells: Vec<Vec<Cell>> = (0..=seeds.len()).map(|_| Vec::new()).collect();
    let mut fragment_cells = vec![0usize; fragments.len()];
    for (c, fragment) in main.iter().enumerate() {
        let (x, z) = centre(c);
        let (i, j) = (c % n, c / n);
        let continental = Cell {
            i,
            j,
            crust_type: CONTINENTAL,
            thickness: f64::from(p.continental_thickness_m),
            birth: -CONTINENTAL_AGE_MYR,
        };
        if let Some(f) = *fragment {
            fragment_cells[f] += 1;
            cells[usize::from(fragment_plate[f])].push(continental);
            continue;
        }
        let nearest = nearest_seed(&seeds, x, z);
        let ocean = Cell {
            i,
            j,
            crust_type: OCEANIC,
            thickness: f64::from(p.oceanic_thickness_m),
            birth: -seeds[usize::from(nearest)].ocean_age,
        };
        let inside = x.min(z).min(side - x).min(side - z) >= band;
        let (id, cell) = match micro.as_ref().map(|m| m.field(1.0, x, z)) {
            Some(v) if v > 0.0 && inside => (micro_rank, continental),
            Some(v) if v > 1.0 - MICROPLATE_REACH => (micro_rank, ocean),
            _ => (nearest, ocean),
        };
        cells[usize::from(id)].push(cell);
    }
    let mut largest = (0, 0usize);
    for (f, &count) in fragment_cells.iter().enumerate() {
        if count > largest.0 {
            largest = (count, usize::from(fragment_plate[f]));
        }
    }
    let mut plates: Vec<Plate> = seeds
        .iter()
        .zip(&cells)
        .enumerate()
        .map(|(rank, (s, cells))| Plate::new(rank as u8, (s.x, s.z), n, cells))
        .collect();
    if let Some(m) = &micro {
        let mut plate = Plate::new(micro_rank, (m.x, m.z), n, &cells[usize::from(micro_rank)]);
        plate.micro = true;
        plates.push(plate);
    }
    (plates, largest.1)
}

/// The optional microcontinent (D-03): with hashed chance
/// `microcontinent_chance`, one ellipse of `MICROCONTINENT_AREA_FRAC` of the
/// domain (hashed axis ratio 1..2 and orientation), centred on a hashed cell where
/// its microplate (`MICROPLATE_REACH` radii) stays a cell clear of the main
/// fragments and the whole ellipse stays outside the edge band. `None` when no
/// cell qualifies.
fn microcontinent(
    spec: &ContinentSpec,
    p: &TectonicsParams,
    n: usize,
    band: f64,
    main: &[bool],
) -> Option<Fragment> {
    let (seed, k) = (spec.seed, spec.k);
    let r = |i: u64| f64::from(unit_f32(hash(seed, SALT_MICRO, k.0, k.1, i)));
    if r(0) >= f64::from(p.microcontinent_chance) {
        return None;
    }
    let side = n as f64;
    let ratio = 1.0 + r(1);
    let a = (MICROCONTINENT_AREA_FRAC * side * side * ratio / std::f64::consts::PI).sqrt();
    let clear = MICROPLATE_REACH * a + 1.0;
    let dist = rules::distance_transform(main, n);
    let fits: Vec<usize> = (0..n * n)
        .filter(|&c| {
            let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
            dist[c] >= clear && x.min(z).min(side - x).min(side - z) >= band + a
        })
        .collect();
    let pick = ((r(3) * fits.len() as f64) as usize).min(fits.len().checked_sub(1)?);
    let c = fits[pick];
    let angle = std::f64::consts::PI * r(2);
    Some(Fragment {
        x: (c % n) as f64 + 0.5,
        z: (c / n) as f64 + 0.5,
        shapes: vec![Ellipse {
            du: 0.0,
            dv: 0.0,
            a,
            b: a / ratio,
            ou: libm::cos(angle),
            ov: libm::sin(angle),
        }],
    })
}

/// Draws every plate's nominal motion for epoch `e` (starting at time `t`) from the
/// seed, then moves to the continent-fixed frame (the reference plate never moves)
/// and applies the Wilson-cycle intent schedule (D-03, RESEARCH Pattern 3): each
/// cycle of cycle_myr is an open half then a close half, and an epoch takes the
/// intent of the half it starts in. In an open epoch every other continental plate
/// heads away from the reference continent's centre, in a close epoch toward it,
/// rotated by a hashed angle within +/- 45 degrees at a hashed 0.3..=1.0 x
/// speed_max. The microplate heads toward it in every epoch. Oceanic plates keep
/// their hashed directions.
///
/// The final close half overrides the epoch rule: from its first step (`run`
/// redraws at that boundary) every other continental plate, the microplate
/// included, heads straight at the reference continent's centre at speed_max
/// with no wobble and no rotation, so the history ends with a young
/// continent-continent collision (user gap decision 2026-11-19). Welded rift
/// halves still move with their parent (`apply_rift_motions`).
fn draw_motions(
    plates: &mut [Plate],
    spec: &ContinentSpec,
    p: &TectonicsParams,
    (e, t): (u64, f64),
    reference: usize,
    side: f64,
    km_per_cell: f64,
) {
    let (seed, k) = (spec.seed, spec.k);
    let speed_max = f64::from(p.speed_max_mm_yr);
    // Rotation adds at most half the top plate speed one domain side from the pivot,
    // enough to vary rates along a boundary without dominating the motion.
    let omega_max = 0.5 * speed_max / (side * km_per_cell);
    let mut speeds = Vec::with_capacity(plates.len());
    let mut wobble = Vec::with_capacity(plates.len());
    for plate in plates.iter_mut() {
        let base = (e * 16 + u64::from(plate.rank)) * 4;
        let r = |j: u64| f64::from(unit_f32(hash(seed, SALT_EPOCH, k.0, k.1, base + j)));
        let speed = (0.2 + 0.8 * r(0)) * speed_max;
        let angle = std::f64::consts::TAU * r(1);
        plate.vx = speed * libm::cos(angle);
        plate.vz = speed * libm::sin(angle);
        plate.omega = (2.0 * r(2) - 1.0) * omega_max;
        // A continental plate's intent speed is 0.3..=1.0 x speed_max, so every
        // half-cycle moves it (D-03).
        speeds.push((0.3 + 0.7 * r(0)) * speed_max);
        wobble.push((r(3) - 0.5) * std::f64::consts::FRAC_PI_2);
    }
    let (rvx, rvz, romega) = {
        let r = &plates[reference];
        (r.vx, r.vz, r.omega)
    };
    let (rpx, rpz) = plates[reference].pivot_global();
    for plate in plates.iter_mut() {
        let (px, pz) = plate.pivot_global();
        let (dx, dz) = ((px - rpx) * km_per_cell, (pz - rpz) * km_per_cell);
        plate.vx -= rvx - romega * dz;
        plate.vz -= rvz + romega * dx;
        plate.omega -= romega;
    }
    plates[reference].vx = 0.0;
    plates[reference].vz = 0.0;
    plates[reference].omega = 0.0;

    let cycle = f64::from(p.cycle_myr);
    let opening = t - (t / cycle).floor() * cycle < 0.5 * cycle;
    let homing = (t / (0.5 * cycle)).floor() as u64 + 1 == 2 * u64::from(p.wilson_cycles);
    let Some(anchor) = continental_centroid(&plates[reference]) else {
        return;
    };
    for (i, plate) in plates.iter_mut().enumerate() {
        if i == reference || !plate.continental {
            continue;
        }
        let Some(c) = continental_centroid(plate) else {
            continue;
        };
        let (mut dx, mut dz) = (c.0 - anchor.0, c.1 - anchor.1);
        let len = (dx * dx + dz * dz).sqrt();
        if len < 1e-9 {
            continue;
        }
        if homing {
            plate.vx = -speed_max * dx / len;
            plate.vz = -speed_max * dz / len;
            plate.omega = 0.0;
            continue;
        }
        // A microplate is a terrane on its way to docking: it always heads for
        // the reference continent.
        if !opening || plate.micro {
            (dx, dz) = (-dx, -dz);
        }
        let (cw, sw) = (libm::cos(wobble[i]), libm::sin(wobble[i]));
        let (ux, uz) = ((cw * dx - sw * dz) / len, (sw * dx + cw * dz) / len);
        plate.vx = speeds[i] * ux;
        plate.vz = speeds[i] * uz;
    }
}

/// Global centroid of a plate's continental cells, if it has any.
fn continental_centroid(plate: &Plate) -> Option<(f64, f64)> {
    let cells = plate.continental_cells();
    if cells.is_empty() {
        return None;
    }
    let (mut sx, mut sz) = (0.0, 0.0);
    for &(bx, bz) in &cells {
        let (x, z) = plate.to_global(bx, bz);
        sx += x;
        sz += z;
    }
    let count = cells.len() as f64;
    Some((sx / count, sz / count))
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
            Seed {
                x: (col as f64 + 0.5 + (r(base) - 0.5) * SEED_JITTER) * slot_w,
                z: (row as f64 + 0.5 + (r(base + 1) - 0.5) * SEED_JITTER) * slot_h,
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

// note: same hashed-direction normalisation as `crust::ellipses` and
// `crust::plates`; crust.rs goes away in plan 04, so no shared helper.
fn unit_dir(dx: f64, dz: f64) -> (f64, f64) {
    let len = (dx * dx + dz * dz).sqrt();
    if len < 1e-3 {
        (1.0, 0.0)
    } else {
        (dx / len, dz / len)
    }
}

/// Domain-warped coordinates of every coarse cell centre, where the fragment
/// outlines are evaluated (rule of three: `noise::fbm`); the displacement is at
/// most `amplitude_frac` of the side.
fn outline_warp(spec: &ContinentSpec, n: usize, amplitude_frac: f64) -> Vec<(f64, f64)> {
    let side = n as f64;
    let (amplitude, wavelength) = (amplitude_frac * side, OUTLINE_WARP_WAVELENGTH_FRAC * side);
    let fbm = |salt: u64, qx: f64, qz: f64| {
        noise::fbm(
            spec.seed,
            salt,
            spec.k,
            OUTLINE_WARP_OCTAVES,
            OUTLINE_WARP_LACUNARITY,
            OUTLINE_WARP_GAIN,
            qx,
            qz,
        )
    };
    (0..n * n)
        .map(|c| {
            let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
            let (qx, qz) = (x / wavelength, z / wavelength);
            (
                x + amplitude * fbm(SALT_WARP_U, qx, qz),
                z + amplitude * fbm(SALT_WARP_V, qx, qz),
            )
        })
        .collect()
}

/// Index of the fragment covering the cell centred at `at` at scale `s`, its
/// outline evaluated at the warped point `warped` (largest field, ties to the
/// lower index), or `None` when no fragment covers it or the centre lies within
/// `band` cells of the domain border.
fn continental_fragment(
    fragments: &[Fragment],
    s: f64,
    band: f64,
    side: f64,
    (x, z): (f64, f64),
    (wx, wz): (f64, f64),
) -> Option<usize> {
    let d = x.min(z).min(side - x).min(side - z);
    if d < band || s <= 0.0 {
        return None;
    }
    // Soft edge: the outline field falls by up to 1 (its largest value) toward
    // the band, so a large fragment bends away from the border instead of being
    // cut along it. The fall is measured to the circle inscribed in the domain,
    // at the warped point, so a fragment that fills the domain is a warped disc
    // and not a rounded square.
    let half = 0.5 * side;
    let round = half - ((wx - half) * (wx - half) + (wz - half) * (wz - half)).sqrt();
    let soft = EDGE_SOFT_FRAC * side;
    let pull = 1.0 - noise::smoothstep((d.min(round) - band) / soft);
    let mut best = (0.0, None);
    for (f, fragment) in fragments.iter().enumerate() {
        let v = fragment.field(s, wx, wz) - pull;
        if v > best.0 {
            best = (v, Some(f));
        }
    }
    best.1
}

/// Smallest fragment scale whose continental cell count reaches
/// continent_area_frac of the domain, by fixed-count bisection (the union grows
/// monotonically with scale); `SCALE_MAX` when the interior cannot hold that much.
fn fragment_scale(
    fragments: &[Fragment],
    warped: &[(f64, f64)],
    p: &TectonicsParams,
    n: usize,
    band: f64,
) -> f64 {
    let target = (f64::from(p.continent_area_frac) * (n * n) as f64).round() as usize;
    let count = |s: f64| {
        (0..n * n)
            .filter(|&c| {
                let at = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
                continental_fragment(fragments, s, band, n as f64, at, warped[c]).is_some()
            })
            .count()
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
/// nominal velocity in mm/yr at a cell centre. On the `wrapped` world the
/// neighbours across the seam count like any other.
fn classify(
    n: usize,
    plate_id: &[u8],
    p: &TectonicsParams,
    wrapped: bool,
    velocity: impl Fn(u8, f64, f64) -> (f64, f64) + Sync,
) -> Boundaries {
    let ratio = f64::from(p.transform_ratio);
    // Each cell reads only its neighbours, so rows run on threads; a cell is
    // (kind, closing, shear, other).
    let mut cells = vec![(INTERIOR, 0.0, 0.0, 0u8); n * n];
    crate::par::fill_runs(
        &mut cells,
        n,
        || (),
        |(), j, row| {
            for (i, out) in row.iter_mut().enumerate() {
                let c = j * n + i;
                let own = plate_id[c];
                let mut other: Option<u8> = None;
                let (mut nx, mut nz) = (0.0, 0.0);
                let mut first: Option<(f64, f64)> = None;
                for (di, dj) in [(1i64, 0i64), (0, 1), (-1, 0), (0, -1)] {
                    let (mut ni, mut nj) = (i as i64 + di, j as i64 + dj);
                    if wrapped {
                        (ni, nj) = (ni.rem_euclid(n as i64), nj.rem_euclid(n as i64));
                    } else if ni < 0 || nj < 0 || ni >= n as i64 || nj >= n as i64 {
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
                if dvx.abs() + dvz.abs() < MIN_ACTIVE_RATE_MM_YR {
                    // Welded rift halves: a seam, not an active boundary.
                    continue;
                }
                let cl = -(dvx * nx + dvz * nz);
                let sh = dvx * nz - dvz * nx;
                let kind = if cl.abs() < ratio * sh.abs() {
                    TRANSFORM
                } else if cl > 0.0 {
                    CONVERGENT
                } else {
                    DIVERGENT
                };
                *out = (
                    kind,
                    cl.clamp(-RATE_LIMIT_MM_YR, RATE_LIMIT_MM_YR),
                    sh.clamp(-RATE_LIMIT_MM_YR, RATE_LIMIT_MM_YR),
                    other,
                );
            }
        },
    );
    Boundaries {
        kind: cells.iter().map(|c| c.0).collect(),
        closing: cells.iter().map(|c| c.1).collect(),
        shear: cells.iter().map(|c| c.2).collect(),
        other: cells.iter().map(|c| c.3).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::continent::continent_spec;
    use crate::params::WorldParams;

    /// Continental mask of the layout's main fragments with the outline warp at
    /// `amplitude_frac` of the side, for a 16384-block continent at 50 m/block.
    fn fragment_mask(seed: u64, amplitude_frac: f64) -> (Vec<bool>, usize) {
        let world = WorldParams {
            metres_per_block: 50.0,
            blocks_per_cell: 8,
            size_min_blocks: 16384,
            size_max_blocks: 16384,
            ..WorldParams::default()
        };
        let spec = continent_spec(seed, (0, 0), &world);
        let p = TectonicsParams::default();
        let side_m = f64::from(spec.width_cells) * spec.metres_per_cell;
        let n = coarse_cells(&spec, &p);
        let band = edge_band_m_for(side_m, &p) / (side_m / n as f64) + INTERIOR_MARGIN_CELLS;
        let fragments = fragments(&spec, &p, n as f64);
        let warped = outline_warp(&spec, n, amplitude_frac);
        let scale = fragment_scale(&fragments, &warped, &p, n, band);
        let mask = (0..n * n)
            .map(|c| {
                let at = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
                continental_fragment(&fragments, scale, band, n as f64, at, warped[c]).is_some()
            })
            .collect();
        (mask, n)
    }

    /// Coast cells (land with a 4-neighbour that is sea or off the grid) over the
    /// square root of the land area: about 3.5 for a disc, larger for a less
    /// compact outline.
    fn shape_index(land: &[bool], n: usize) -> f64 {
        let at = |i: i64, j: i64| {
            i >= 0 && j >= 0 && i < n as i64 && j < n as i64 && land[j as usize * n + i as usize]
        };
        let mut coast = 0usize;
        for c in (0..n * n).filter(|&c| land[c]) {
            let (i, j) = ((c % n) as i64, (c / n) as i64);
            coast += usize::from(!(at(i - 1, j) && at(i + 1, j) && at(i, j - 1) && at(i, j + 1)));
        }
        let area = land.iter().filter(|&&l| l).count() as f64;
        coast as f64 / area.sqrt()
    }

    /// A plate of continental cells over columns `cols` and rows `rows` of a 40-cell
    /// grid, pivoting on `pivot`, moving at (vx, vz) mm/yr and omega rad/Myr.
    fn block_plate(
        rank: u8,
        cols: std::ops::Range<usize>,
        rows: std::ops::Range<usize>,
        pivot: (f64, f64),
        (vx, vz, omega): (f64, f64, f64),
    ) -> Plate {
        let cells: Vec<Cell> = rows
            .flat_map(|j| cols.clone().map(move |i| (i, j)))
            .map(|(i, j)| Cell {
                i,
                j,
                crust_type: CONTINENTAL,
                thickness: 35_000.0,
                birth: -1000.0,
            })
            .collect();
        let mut plate = Plate::new(rank, pivot, 40, &cells);
        (plate.vx, plate.vz, plate.omega) = (vx, vz, omega);
        plate
    }

    const KM: f64 = 4.0;

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    /// Plates that all share one rigid motion define that motion as the frame:
    /// every plate is at rest relative to it everywhere.
    #[test]
    fn nnr_frame_of_one_rigid_motion_is_that_motion() {
        let motion = (12.0, -7.0, 0.004);
        let pivot = (17.0, 23.0);
        let plates = [
            block_plate(0, 0..10, 0..40, pivot, motion),
            block_plate(1, 10..35, 5..20, pivot, motion),
            block_plate(2, 30..40, 25..40, pivot, motion),
        ];
        let frame = nnr_frame(&plates, KM);
        assert!((frame.omega - motion.2).abs() < 1e-12, "{frame:?}");
        for (x, z) in [(0.5, 0.5), (20.0, 31.0), (39.5, 2.5), (-10.0, 55.0)] {
            let v = plates[0].velocity_at(x, z, KM);
            assert!(close(frame.velocity_at(x, z, KM), v), "at ({x}, {z})");
        }
    }

    /// The frame is the owned-cell-weighted mean: equal plates moving
    /// oppositely cancel, and a plate three times larger pulls the mean three
    /// times harder.
    #[test]
    fn nnr_frame_weights_plates_by_owned_cells() {
        let equal = [
            block_plate(0, 0..20, 0..40, (10.0, 20.0), (20.0, 0.0, 0.0)),
            block_plate(1, 20..40, 0..40, (30.0, 20.0), (-20.0, 0.0, 0.0)),
        ];
        let frame = nnr_frame(&equal, KM);
        assert!(
            close(frame.velocity_at(3.0, 9.0, KM), (0.0, 0.0)),
            "{frame:?}"
        );
        let weighted = [
            block_plate(0, 0..30, 0..10, (15.0, 5.0), (0.0, 30.0, 0.0)),
            block_plate(1, 30..40, 0..10, (35.0, 5.0), (0.0, -30.0, 0.0)),
        ];
        let frame = nnr_frame(&weighted, KM);
        assert!(
            close(frame.velocity_at(3.0, 9.0, KM), (0.0, 15.0)),
            "{frame:?}"
        );
        // A spinning plate beside a resting one of equal size: half the spin.
        let spin = [
            block_plate(0, 0..20, 0..40, (10.0, 20.0), (0.0, 0.0, 0.01)),
            block_plate(1, 20..40, 0..40, (30.0, 20.0), (0.0, 0.0, 0.0)),
        ];
        assert!((nnr_frame(&spin, KM).omega - 0.005).abs() < 1e-12);
    }

    /// A rift half counts from the step it moves: split from its parent it
    /// shares the parent's motion and leaves the frame unchanged; once it
    /// drifts, the frame moves by its share of the drift. A removed plate
    /// weighs nothing.
    #[test]
    fn nnr_frame_counts_a_split_plate_from_the_step_it_moves() {
        let mut plates = vec![
            block_plate(0, 0..20, 0..40, (10.0, 20.0), (10.0, 0.0, 0.0)),
            block_plate(1, 20..40, 0..40, (30.0, 20.0), (-10.0, 0.0, 0.0)),
        ];
        let before = nnr_frame(&plates, KM);
        let child = plates[0]
            .split(2, |bx, _| 10.0 - bx, 1)
            .expect("split leaves both sides continental");
        plates.push(child);
        let welded = nnr_frame(&plates, KM);
        assert!(close(
            welded.velocity_at(5.0, 5.0, KM),
            before.velocity_at(5.0, 5.0, KM)
        ));
        // The child (columns 0..10, a quarter of all cells) drifts at -40 mm/yr.
        plates[2].vx = 10.0 - 40.0;
        let drifting = nnr_frame(&plates, KM);
        let (vx, _) = drifting.velocity_at(5.0, 5.0, KM);
        assert!((vx - (before.vx - 10.0)).abs() < 1e-9, "{drifting:?}");
        plates[1].removed = true;
        let (vx, _) = nnr_frame(&plates, KM).velocity_at(5.0, 5.0, KM);
        // Parent (columns 10..20) at +10 and child at -30, equal sizes.
        assert!(
            (vx - -10.0).abs() < 1e-9,
            "removed plate still counts: {vx}"
        );
    }

    /// The final composite of a straight margin (ocean west of column 10 going
    /// down at 50 mm/yr under a continent, 5 km cells, the rules' test margin)
    /// after `steps` subduction steps with the continent moving at `land_vx`
    /// mm/yr (+x away from the trench), the back-arc band placed as `run`
    /// places it.
    fn margin_after(land_vx: f64, steps: usize) -> Composite {
        const N: usize = 40;
        let (mut ocean, mut land) = (Vec::new(), Vec::new());
        for j in 0..N {
            for i in 0..N {
                let (crust_type, thickness, birth) = if i <= 9 {
                    (OCEANIC, 7000.0, 50.0)
                } else {
                    (CONTINENTAL, 35_000.0, -500.0)
                };
                let cell = Cell {
                    i,
                    j,
                    crust_type,
                    thickness,
                    birth,
                };
                if i <= 9 { &mut ocean } else { &mut land }.push(cell);
            }
        }
        let mut plates = vec![
            Plate::new(0, (5.0, 20.0), N, &ocean),
            Plate::new(1, (25.0, 20.0), N, &land),
        ];
        plates[1].vx = land_vx;
        let rule = GapRule {
            edge_band: 0.0,
            thickness: 7000.0,
            birth_new: 0.0,
            birth_edge: 0.0,
            suture_thickness: 35_000.0,
            suture_birth: -500.0,
        };
        let mut comp = composite(&mut plates, N, &rule);
        let mut bounds = Boundaries {
            kind: vec![INTERIOR; N * N],
            closing: vec![0.0; N * N],
            shear: vec![0.0; N * N],
            other: vec![0; N * N],
        };
        for j in 0..N {
            for (i, other) in [(9, 1), (10, 0)] {
                bounds.kind[j * N + i] = CONVERGENT;
                bounds.closing[j * N + i] = 50.0;
                bounds.other[j * N + i] = other;
            }
        }
        let arc = ArcParams {
            distance_m: 50_000.0,
            width_m: 10_000.0,
            base_m: 35_000.0,
            // About the 16384-block review domain's massif reach (0.66 x 100 km
            // less the 10 km band half-width: 55 km).
            massif_m: 50_000.0,
            addition_m_per_myr: 400.0,
            cap_m: 10_000.0,
            retro: RetroArcParams {
                coupling: CouplingParams {
                    mean: 1.0,
                    contrast: 0.0,
                    wavelength_cells: 100.0,
                    key: (1, (0, 0)),
                },
                inner_m: 40_000.0,
                cap_m: 60_000.0,
                tan_taper: libm::tan(6.0f64.to_radians()),
                gain: 0.7,
                max_m: 62_000.0,
            },
            regime: RegimeParams {
                offset_mm_yr: 0.0,
                neutral_mm_yr: 10.0,
                extension_per_mm_yr: 0.0005,
                // As `run` places it: the massif's inland edge (50 + 50 km),
                // beyond the arc band's inland edge (60 km) plus
                // `margin_taper_m` (24 km) and the upsampling reach (2.5 cells).
                backarc_inner_m: (50_000.0f64 + 50_000.0).max(60_000.0 + 24_000.0 + 2.5 * 5000.0),
                backarc_width_m: 40_000.0,
                floor_m: 15_000.0,
            },
            law: TrenchLaw::Kinematic,
        };
        let mut book = Episodes::default();
        for k in 0..steps {
            let ctx = StepCtx {
                n: N,
                cell_m: 5000.0,
                t: 100.0 + 2.0 * k as f64,
                dt: 2.0,
            };
            let frame = Frame::default();
            let collided = vec![false; N * N];
            rules::subduction(
                &mut plates,
                &comp,
                &bounds,
                &ctx,
                &arc,
                &frame,
                &collided,
                &mut book,
            );
            book.end_step(ctx.t + ctx.dt);
            comp.refresh(&plates);
        }
        comp
    }

    /// KTD12 risk check: beside an extending margin's back-arc basin the arc
    /// keeps its volcanic-front height. After margin collapse
    /// (`taper_margins`, 24 km on 5 km cells) the excess thickness at the arc
    /// front (column 19) on an extending margin (R = -30 mm/yr) is within 5
    /// percent of the same arc's on a neutral margin (R = 0). The basin opens at
    /// the arc massif's inland edge (KTD12), beyond one collapse reach behind
    /// the arc band; opened right at the band's inland edge, it pulled the
    /// front's excess down from 26 km to under 1 km (U12, before the massif's
    /// finite budget, which now caps the front's excess at 10 km).
    #[test]
    fn the_arc_front_beside_a_back_arc_basin_keeps_its_height() {
        let taper = 24_000.0 / 5000.0;
        let front = 20 * 40 + 19;
        let mut neutral = margin_after(0.0, 30);
        let mut extending = margin_after(30.0, 30);
        let basin = (20..40)
            .map(|col| extending.thickness[20 * 40 + col])
            .fold(f64::INFINITY, f64::min);
        assert!(basin < 33_000.0, "no basin behind the arc: {basin}");
        taper_margins(&mut neutral, 40, 35_000.0, taper);
        taper_margins(&mut extending, 40, 35_000.0, taper);
        let excess = |comp: &Composite| comp.thickness[front] - 35_000.0;
        let (base, kept) = (excess(&neutral), excess(&extending));
        println!(
            "arc front excess: neutral {base:.0} m, extending {kept:.0} m; basin {basin:.0} m"
        );
        assert!(base > 5000.0, "arc did not grow: {base}");
        assert!(
            (kept - base).abs() <= 0.05 * base,
            "neutral {base}, extending {kept}"
        );
    }

    /// Rule of three: fragment outlines are domain-warped with `noise::fbm`, so the
    /// initial continent is less compact than the plain ellipse union, on every
    /// seed 1..=8.
    #[test]
    fn fragment_outlines_are_warped() {
        for seed in 1..=8 {
            let (plain, n) = fragment_mask(seed, 0.0);
            let (warped, _) = fragment_mask(seed, OUTLINE_WARP_FRAC);
            let (a, b) = (shape_index(&plain, n), shape_index(&warped, n));
            println!("seed {seed}: shape index plain {a:.3}, warped {b:.3}");
            assert!(
                b > a,
                "seed {seed}: warped outline {b:.3} not rougher than plain {a:.3}"
            );
        }
    }

    /// Every coarse field and statistic of a world history, bit for bit.
    fn world_bits(h: &WorldHistory) -> Vec<u64> {
        let mut bits: Vec<u64> = Vec::new();
        bits.extend(h.crust_type.iter().map(|&v| u64::from(v)));
        bits.extend(h.plate_id.iter().map(|&v| u64::from(v)));
        bits.extend(h.boundary_type.iter().map(|&v| u64::from(v)));
        for field in [
            &h.thickness,
            &h.age,
            &h.continental_fraction,
            &h.plate_travel,
        ] {
            bits.extend(field.iter().map(|v| v.to_bits()));
        }
        bits.extend(
            h.collisions
                .iter()
                .map(|&(a, b)| u64::from(a) << 8 | u64::from(b)),
        );
        bits.push(h.compression.to_bits());
        for f in &h.features {
            bits.extend([u64::from(f.id), f.kind as u64, u64::from(f.plate)]);
            for v in [f.body.0, f.body.1, f.at.0, f.at.1, f.birth_myr, f.size_km] {
                bits.push(v.to_bits());
            }
        }
        // What the game's region pass reads (`RegionInputs`), the per-cell regime
        // and the episode log: every present-day field the pre-physical history
        // had (WR-04).
        let p = &h.present;
        for field in [
            &p.thickness,
            &p.orogeny_age,
            &p.fold_dir,
            &p.closing_rate,
            &p.shear_rate,
            &p.plate_edge_dist,
            &p.trench_depth,
            &p.strain,
            &p.wedge_position,
            &p.deform_age,
            &p.cover_thickness,
            &p.belt_pos,
            &p.belt_fill,
        ] {
            bits.extend(field.iter().map(|v| v.to_bits()));
        }
        for field in [
            &p.orogeny_type,
            &p.upper_plate_regime,
            &h.orogeny_type,
            &h.rifted,
        ] {
            bits.extend(field.iter().map(|&v| u64::from(v)));
        }
        for field in [&p.event_id, &h.event_id] {
            bits.extend(field.iter().map(|&v| u64::from(v)));
        }
        for e in &h.events {
            bits.extend([
                u64::from(e.id),
                e.kind as u64,
                u64::from(e.plates.0),
                u64::from(e.plates.1),
            ]);
            bits.extend([e.t_start_myr, e.t_end_myr, e.peak_rate_mm_yr].map(f64::to_bits));
        }
        bits
    }

    /// The physical engine's present fields, bit for bit (kept apart from
    /// `world_bits`, which is the frozen pre-physical field set).
    fn physical_bits(h: &WorldHistory) -> Vec<u64> {
        let mut bits: Vec<u64> = h
            .present
            .dynamic_topography_m
            .iter()
            .flatten()
            .map(|v| v.to_bits())
            .collect();
        for field in [
            &h.present.uplift_rate_m_myr,
            &h.present.uplift_age_myr,
            &h.present.hotspot_sink_m,
        ] {
            bits.extend(field.iter().flatten().map(|v| v.to_bits()));
        }
        if let Some((tx, tz)) = &h.present.basal_traction_pa {
            bits.extend(tx.iter().chain(tz).map(|v| u64::from(v.to_bits())));
        }
        for track in &h.hotspot_tracks {
            bits.push(u64::from(track.plume));
            for p in &track.points {
                bits.extend([p.at.0, p.at.1, p.age_myr].map(f64::to_bits));
            }
        }
        for m in &h.margins {
            bits.extend([m.cell as u64, u64::from(m.regime), m.cause as u64]);
            bits.extend(
                [m.v_up, m.v_sub, m.v_roll, m.v_trench, m.dip_deg, m.arc_km].map(f64::to_bits),
            );
        }
        for p in &h.plumes {
            bits.extend(
                [
                    p.at.0,
                    p.at.1,
                    p.born_myr,
                    p.flux_kg_s,
                    p.plate_mm_yr,
                    p.nominal_mm_yr,
                ]
                .map(f64::to_bits),
            );
        }
        for sample in &h.stall_samples {
            bits.extend([
                sample.t_myr.to_bits(),
                sample.stalled as u64,
                sample.plates as u64,
            ]);
        }
        for o in &h.stall_onsets {
            bits.push(o.t_myr.to_bits());
            bits.extend(
                [
                    o.blocking_cells,
                    o.continental_cells,
                    o.edge_cells,
                    o.owned_cells,
                ]
                .map(|v| v as u64),
            );
        }
        if let Some(st) = &h.slab_stall {
            bits.extend(
                [
                    st.above_660_kg.0,
                    st.above_660_kg.1,
                    st.all_kg.0,
                    st.all_kg.1,
                ]
                .map(f64::to_bits),
            );
        }
        for m in &h.plate_motion {
            bits.extend([m.nominal_mm_yr, m.realised_mm_yr, m.wall_scale].map(f64::to_bits));
            bits.extend([m.cells as u64, u64::from(m.stalled)]);
        }
        if let Some(diag) = &h.mantle {
            bits.push(diag.m as u64);
            bits.extend(diag.slab_m.iter().map(|v| u64::from(v.to_bits())));
            bits.extend(diag.plume_m.iter().map(|v| u64::from(v.to_bits())));
            bits.extend(diag.dominant_layer.iter().map(|&l| u64::from(l)));
        }
        bits
    }

    /// The snapshot steps are integers derived once from the step count: the
    /// step whose end time is nearest each spacing back from the end, oldest
    /// first, with those before t = 0 and the present dropped.
    #[test]
    fn snapshot_steps_are_integers_from_the_step_count() {
        let (dt, steps) = (0.125, 1200);
        let t_end = dt * steps as f64;
        let schedule = snapshot_steps(dt, steps, 10.0, 6);
        assert_eq!(schedule, snapshot_steps(dt, steps, 10.0, 6));
        assert_eq!(schedule.len(), 6);
        assert!(schedule.windows(2).all(|w| w[0] < w[1]));
        for (i, &step) in schedule.iter().enumerate() {
            let k = (schedule.len() - i) as f64;
            let end = (step + 1) as f64 * dt;
            assert!((end - (t_end - 10.0 * k)).abs() <= 0.5 * dt, "k {k}: {end}");
        }
        assert_eq!(schedule[5], 1119, "the latest is 10 Myr before the end");
        // 15 spacings fit before t = 0 exactly; the one at 0 and beyond go.
        assert_eq!(snapshot_steps(dt, steps, 10.0, 20).len(), 14);
        // A spacing under half a step would land on the present: dropped.
        assert!(snapshot_steps(1.0, 100, 0.4, 1).is_empty());
    }

    /// Also covers the feature list: bit-identical across runs and thread
    /// counts, sorted by id.
    #[test]
    fn a_world_history_is_bit_identical_across_runs_and_thread_counts() {
        let p = TectonicsParams::default();
        crate::par::set_threads(1);
        let physical = PhysicalParams::default();
        let one = run_world(31, 160, &p, &physical);
        crate::par::set_threads(8);
        let eight = run_world(31, 160, &p, &physical);
        crate::par::set_threads(1);
        assert!(one.steps > 0 && one.crust_type.contains(&CONTINENTAL));
        assert_eq!(world_bits(&one), world_bits(&eight));
        assert!(one.present.dynamic_topography_m.is_some());
        assert!(one.present.uplift_rate_m_myr.is_some() && one.present.basal_traction_pa.is_some());
        assert_eq!(physical_bits(&one), physical_bits(&eight));
        // The feature list is sorted by its stable key, the creation id.
        assert!(!one.features.is_empty());
        assert!(one.features.windows(2).all(|p| p[0].id < p[1].id));
    }

    /// blake3 of [`world_bits`], little-endian, as hex.
    fn world_bits_hash(h: &WorldHistory) -> String {
        let mut hasher = blake3::Hasher::new();
        for bit in world_bits(h) {
            hasher.update(&bit.to_le_bytes());
        }
        hasher.finalize().to_hex().to_string()
    }

    /// `world_bits_hash` of `run_world(salt, 160, defaults)` recorded on `main`
    /// before the physical engine existed (phase 02.4, re-recorded for the
    /// wider field set of WR-04: the present-day fields and the episode log
    /// too); `physical.rules = kinematic` must reproduce them for as long as
    /// the kinematic rules exist.
    const KINEMATIC_WORLD_BITS_N160: [(u64, &str); 3] = [
        (
            31,
            "540932e2526fe2ce92fe36e8c87b382cacf6afb6bb44b6b590a4f454bd4b33b0",
        ),
        (
            1,
            "aaafbe254edb696812b19bc833993dfcca5457ae84650b171b455ba349a82eaa",
        ),
        (
            7,
            "c09450a7005702bfc9840b6cd42434a95f67b385dce666bc20741e7de1fdef5e",
        ),
    ];

    #[test]
    fn kinematic_rules_match_the_pinned_baseline() {
        let p = TectonicsParams::default();
        let kinematic = PhysicalParams {
            rules: Rules::Kinematic,
            ..PhysicalParams::default()
        };
        crate::par::set_threads(1);
        let hashes: Vec<(u64, String)> = KINEMATIC_WORLD_BITS_N160
            .iter()
            .map(|&(salt, _)| (salt, world_bits_hash(&run_world(salt, 160, &p, &kinematic))))
            .collect();
        for ((salt, hash), (_, pinned)) in hashes.iter().zip(KINEMATIC_WORLD_BITS_N160) {
            assert_eq!(
                hash, pinned,
                "salt {salt}: kinematic world bits moved; all: {hashes:?}"
            );
        }
    }

    /// Two continents on a 96-cell torus, 20 cells apart, heading at each
    /// other at speed_max over an ocean plate at rest; steps run at
    /// `step_cells` until the first step after which their crust touches.
    /// Returns that step and the collision episodes the rules logged.
    fn head_on(step_cells: f64) -> (usize, usize) {
        let n = 96;
        let p = TectonicsParams::default();
        let block = |x0: usize| {
            move |i: usize, j: usize| (x0..x0 + 16).contains(&i) && (40..56).contains(&j)
        };
        let (west, east) = (block(20), block(56));
        let mut cells: Vec<Vec<Cell>> = vec![Vec::new(), Vec::new(), Vec::new()];
        for c in 0..n * n {
            let (i, j) = (c % n, c / n);
            let (k, crust, thickness) = if west(i, j) {
                (0, CONTINENTAL, 35_000.0)
            } else if east(i, j) {
                (1, CONTINENTAL, 35_000.0)
            } else {
                (2, OCEANIC, 7000.0)
            };
            cells[k].push(Cell {
                i,
                j,
                crust_type: crust,
                thickness,
                birth: -100.0,
            });
        }
        let mut plates: Vec<Plate> = cells
            .iter()
            .enumerate()
            .map(|(k, cells)| Plate::new_wrapped(k as u8, n, cells))
            .collect();
        plates[0].vx = 60.0;
        plates[1].vx = -60.0;
        let cell_m = 4800.0;
        let set = step_rules(&p, (n as f64 * cell_m, cell_m), (1, (0, 0)), 0.0);
        let mut book = Episodes::default();
        let mut travel = vec![0.0; plates.len()];
        let mut last = None;
        let mut touched = None;
        for step in 0..100 {
            let dt = f64::from(p.step_myr);
            let ctx = StepCtx {
                n,
                cell_m,
                t: step as f64 * dt,
                dt,
            };
            let (comp, _, _) = world_step(
                &mut plates,
                &set,
                &ctx,
                &p,
                last.as_ref(),
                (
                    &mut book,
                    &mut travel,
                    &mut [],
                    &mut Features::new(0, n, cell_m, Vec::new()),
                    None,
                    &mut WallDiag::default(),
                ),
                (step_cells, &HistoryParams::default()),
            );
            let mut pairs = std::collections::BTreeSet::new();
            continental_contacts(&comp, n, &mut pairs);
            if touched.is_none() && pairs.contains(&(0, 1)) {
                touched = Some(step);
            }
            last = Some(comp);
        }
        let collisions = book
            .into_events()
            .iter()
            .filter(|e| e.kind == EventKind::Collision && e.plates == (0, 1))
            .count();
        (touched.expect("the continents meet"), collisions)
    }

    /// Four 100-cell continents at growing distance from the planned window
    /// centre on a 90-cell domain (a 60-cell window, 4/9 of the domain): the
    /// nearest two hold 200 of the 400 continental cells, as near the
    /// window's 178-cell share as whole plates allow, and head for the window
    /// attractor; the third, though inside the window, and the fourth, out in
    /// the cropped area, head for the outside attractor.
    #[test]
    fn the_window_gathers_its_share_of_continents_nearest_its_centre() {
        let n = 90;
        let square = |x0: usize, z0: usize| {
            move |i: usize, j: usize| (x0..x0 + 10).contains(&i) && (z0..z0 + 10).contains(&j)
        };
        let shapes = [square(40, 40), square(55, 40), square(40, 60), square(0, 0)];
        let mut cells: Vec<Vec<Cell>> = (0..5).map(|_| Vec::new()).collect();
        for j in 0..n {
            for i in 0..n {
                let owner = shapes.iter().position(|inside| inside(i, j));
                let (k, crust_type) = owner.map_or((4, OCEANIC), |k| (k, CONTINENTAL));
                cells[k].push(Cell {
                    i,
                    j,
                    crust_type,
                    thickness: 35_000.0,
                    birth: -100.0,
                });
            }
        }
        let plates: Vec<Plate> = cells
            .iter()
            .enumerate()
            .map(|(k, cells)| Plate::new_wrapped(k as u8, n, cells))
            .collect();
        let (inner, outer) = ((45.0, 45.0), (0.0, 0.0));
        let targets = assign_attractors(&plates, &[inner, outer], inner, n);
        assert_eq!(
            targets,
            vec![Some(inner), Some(inner), Some(outer), Some(outer), None]
        );
    }

    #[test]
    fn a_head_on_collision_fires_at_two_cells_a_step_as_at_one() {
        let (one, logged_one) = head_on(1.0);
        let (two, logged_two) = head_on(2.0);
        // The 20-cell gap closes by 2 or 4 cells a step: contact after the
        // same distance (10 steps or 5; `head_on` counts from 0), with no
        // continent passing through the other, and the collision is logged.
        assert_eq!((one + 1, two + 1), (10, 5), "steps at 1 and 2 cells");
        assert!(
            logged_one >= 1 && logged_two >= 1,
            "{logged_one} {logged_two}"
        );
    }

    /// Plates meeting only across the seam: plate 0 on columns 0..8 moving
    /// east, plate 1 on columns 8..16 at rest.
    fn seam_bounds(wrapped: bool) -> Boundaries {
        let n = 16;
        let plate_id: Vec<u8> = (0..n * n).map(|c| u8::from(c % n >= 8)).collect();
        let velocity = |id: u8, _: f64, _: f64| if id == 0 { (50.0, 0.0) } else { (0.0, 0.0) };
        classify(n, &plate_id, &TectonicsParams::default(), wrapped, velocity)
    }

    #[test]
    fn world_boundaries_are_classified_across_the_seam() {
        let n = 16;
        let (boxed, wrapped) = (seam_bounds(false), seam_bounds(true));
        for j in 0..n {
            let (west, east) = (j * n, j * n + n - 1);
            assert_eq!(boxed.kind[west], INTERIOR, "row {j}");
            assert_eq!(boxed.kind[east], INTERIOR, "row {j}");
            // Plate 0 pulls away from the seam and runs into plate 1 at column 8.
            assert_eq!(wrapped.kind[west], DIVERGENT, "row {j}");
            assert_eq!(wrapped.kind[east], DIVERGENT, "row {j}");
            assert_eq!(wrapped.other[west], 1, "row {j}");
            assert_eq!(wrapped.other[east], 0, "row {j}");
            assert_eq!(wrapped.kind[j * n + 8], CONVERGENT, "row {j}");
            assert_eq!(boxed.kind[j * n + 8], CONVERGENT, "row {j}");
        }
    }

    /// 20 world plates on the default 1,536-cell domain: wrapped Voronoi cells
    /// around hashed seeds (ties to the lower index), the first six carrying a
    /// continent of radius 90 cells around their seed, moving at 20-60 mm/yr
    /// with a slow spin.
    fn world_plates(n: usize) -> Vec<Plate> {
        const PLATES: usize = 20;
        let unit = |salt: u64, k: usize| f64::from(unit_f32(hash(7, salt, 0, 0, k as u64)));
        let seeds: Vec<(f64, f64)> = (0..PLATES)
            .map(|k| (unit(1, k) * n as f64, unit(2, k) * n as f64))
            .collect();
        let w = n as f64;
        let mut cells: Vec<Vec<Cell>> = (0..PLATES).map(|_| Vec::new()).collect();
        for c in 0..n * n {
            let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
            let (mut best, mut d_best) = (0, f64::INFINITY);
            for (k, &(sx, sz)) in seeds.iter().enumerate() {
                let (dx, dz) = (
                    crate::torus::wrap_offset(sx, x, w),
                    crate::torus::wrap_offset(sz, z, w),
                );
                let d = dx * dx + dz * dz;
                if d < d_best {
                    (best, d_best) = (k, d);
                }
            }
            let land = best < 6 && d_best < 90.0 * 90.0;
            cells[best].push(Cell {
                i: c % n,
                j: c / n,
                crust_type: if land { CONTINENTAL } else { OCEANIC },
                thickness: if land { 35_000.0 } else { 7000.0 },
                birth: if land { -CONTINENTAL_AGE_MYR } else { -60.0 },
            });
        }
        cells
            .iter()
            .enumerate()
            .map(|(k, cells)| {
                let mut plate = Plate::new_wrapped(k as u8, n, cells);
                let speed = 20.0 + 40.0 * unit(3, k);
                let angle = std::f64::consts::TAU * unit(4, k);
                plate.vx = speed * libm::cos(angle);
                plate.vz = speed * libm::sin(angle);
                plate.omega = 0.002 * (unit(5, k) - 0.5);
                plate
            })
            .collect()
    }

    /// The baseline for the world tectonics speed budget: one world history
    /// step on the default 1,536-cell domain with 20 plates, timed. Run with
    /// `--ignored --nocapture` to see the time.
    #[test]
    #[ignore = "timing baseline; run explicitly"]
    // Wall-clock for the printed timing only; never read by the history.
    #[allow(clippy::disallowed_methods)]
    fn one_world_step_at_the_default_domain_is_timed() {
        let n = 1536;
        let cell_m = 4800.0;
        let p = TectonicsParams::default();
        let mut plates = world_plates(n);
        let set = step_rules(&p, (n as f64 * cell_m, cell_m), (7, (0, 0)), 0.0);
        let mut book = Episodes::default();
        let mut last = None;
        for step in 0..3 {
            let ctx = StepCtx {
                n,
                cell_m,
                t: f64::from(step) * f64::from(p.step_myr),
                dt: f64::from(p.step_myr),
            };
            let started = std::time::Instant::now();
            let mut travel = vec![0.0; plates.len()];
            let (comp, f, _) = world_step(
                &mut plates,
                &set,
                &ctx,
                &p,
                last.as_ref(),
                (
                    &mut book,
                    &mut travel,
                    &mut [],
                    &mut Features::new(0, n, cell_m, Vec::new()),
                    None,
                    &mut WallDiag::default(),
                ),
                (WORLD_STEP_CELLS, &HistoryParams::default()),
            );
            let elapsed = started.elapsed();
            eprintln!(
                "world step {step} at {n}^2 with 20 plates: {elapsed:.2?} (compression {f:.3})"
            );
            assert!(
                comp.local
                    .iter()
                    .all(|&l| l != super::super::plates::NO_CELL)
            );
            assert!(comp.crust_type.contains(&CONTINENTAL));
            last = Some(comp);
        }
    }

    /// A world of one square continent of about 1.1 million km² in an ocean
    /// on a 320-cell torus, both plates at rest.
    fn continent_world() -> (usize, Vec<Plate>) {
        let n = 320;
        let land = |i: usize, j: usize| (50..270).contains(&i) && (50..270).contains(&j);
        let mut cells: Vec<Vec<Cell>> = vec![Vec::new(), Vec::new()];
        for c in 0..n * n {
            let (i, j) = (c % n, c / n);
            let (k, crust_type, thickness) = if land(i, j) {
                (1, CONTINENTAL, 35_000.0)
            } else {
                (0, OCEANIC, 7000.0)
            };
            cells[k].push(Cell {
                i,
                j,
                crust_type,
                thickness,
                birth: -100.0,
            });
        }
        let plates = cells
            .iter()
            .enumerate()
            .map(|(k, cells)| Plate::new_wrapped(k as u8, n, cells))
            .collect();
        (n, plates)
    }

    /// R8 rifted pieces: a microcontinent rift on a large continent thins
    /// its line to breakup, and the sliver it tears off drifts away as a
    /// microcontinent of its own, 10,000-200,000 km², with no continental
    /// contact left with its parent.
    #[test]
    fn a_rift_tears_a_microcontinent_off_a_large_continent() {
        let (n, mut plates) = continent_world();
        let p = TectonicsParams {
            step_myr: 1.0,
            ..TectonicsParams::default()
        };
        let cell_m = 4800.0;
        let cell_km2 = 4.8 * 4.8;
        let draw = MicroRiftDraw {
            salt: 7,
            index: 0,
            t: 0.0,
        };
        let w = micro_rift(&mut plates, &draw, &p, n, cell_m).expect("the continent rifts");
        assert_eq!((w.rift.parent, w.rift.child), (1, 2));
        let sliver_km2 = plates[2].continental_cells().len() as f64 * cell_km2;
        assert!(
            (10_000.0..=200_000.0).contains(&sliver_km2),
            "sliver {sliver_km2:.0} km2"
        );
        let set = step_rules(&p, (f64::INFINITY, cell_m), (7, (0, 0)), 0.0);
        let mut book = Episodes::with_cap(MAX_WORLD_EVENTS);
        let mut travel = vec![0.0; plates.len()];
        let mut rifts = vec![w];
        let mut last = None;
        // Breakup comes before step 20 on this seed; the sliver then drifts 2 cells
        // a step, and stops well short of the far side of the 100-cell ocean.
        for step in 0..50 {
            apply_rift_motions(&mut plates, rifts.iter().map(|w| &w.rift), cell_m / 1000.0);
            let ctx = StepCtx {
                n,
                cell_m,
                t: f64::from(step),
                dt: 1.0,
            };
            let (comp, _, _) = world_step(
                &mut plates,
                &set,
                &ctx,
                &p,
                last.as_ref(),
                (
                    &mut book,
                    &mut travel,
                    &mut rifts,
                    &mut Features::new(0, n, cell_m, Vec::new()),
                    None,
                    &mut WallDiag::default(),
                ),
                (WORLD_STEP_CELLS, &HistoryParams::default()),
            );
            last = Some(comp);
        }
        assert_eq!(rifts[0].rift.state, RiftState::Drifting, "no breakup");
        let comp = last.expect("steps ran");
        let continental =
            |c: usize, plate: u8| comp.plate_id[c] == plate && comp.crust_type[c] == CONTINENTAL;
        let sliver = (0..n * n).filter(|&c| continental(c, 2)).count() as f64 * cell_km2;
        assert!(
            (10_000.0..=200_000.0).contains(&sliver),
            "present sliver {sliver:.0} km2"
        );
        let mut pairs = std::collections::BTreeSet::new();
        continental_contacts(&comp, n, &mut pairs);
        assert!(
            !pairs.contains(&(1, 2)),
            "the sliver still touches its parent"
        );
        assert!(
            book.into_world_events()
                .iter()
                .any(|e| e.kind == EventKind::Rift && e.plates == (1, 2)),
            "no rift episode logged"
        );
    }

    #[test]
    fn world_params_widen_the_wedge_and_clamp_to_valid_values() {
        let shared = TectonicsParams::default();
        assert_eq!(shared.wedge_taper_deg, 7.0);
        assert_eq!(shared.wedge_max_width_m, 150_000.0);
        let world = world_params(&shared);
        assert!(
            (world.wedge_taper_deg - 1.1).abs() < 1e-5,
            "{}",
            world.wedge_taper_deg
        );
        assert!((world.wedge_max_width_m - 375_000.0).abs() < 1e-3);
        // The anchor is the shared default.
        assert_eq!(WORLD_WEDGE_TAPER_SHARED_DEG, shared.wedge_taper_deg);
        // The lowest valid shared taper maps to the lowest valid world taper
        // (to within the f32 rounding of the slope).
        let low = TectonicsParams {
            wedge_taper_deg: 1.0,
            wedge_max_width_m: 12_000.0,
            ..TectonicsParams::default()
        };
        let clamped = world_params(&low);
        assert!((clamped.wedge_taper_deg - 1.0).abs() < 1e-6);
        assert!(clamped.wedge_max_width_m >= 10_000.0);
    }

    /// A user override of `wedge_taper_deg` always steers: a wider shared
    /// taper gives a strictly wider world taper across the whole valid range,
    /// and no two shared values collapse to one world (the additive floor used
    /// to flatten everything below 6.9 to 1.0).
    #[test]
    fn world_taper_overrides_steer_across_the_valid_range() {
        let world_taper = |t: f32| {
            world_params(&TectonicsParams {
                wedge_taper_deg: t,
                ..TectonicsParams::default()
            })
            .wedge_taper_deg
        };
        let shared: Vec<f32> = (0..=38).map(|i| 1.0 + 0.5 * i as f32).collect();
        for pair in shared.windows(2) {
            let (a, b) = (world_taper(pair[0]), world_taper(pair[1]));
            assert!(
                a < b,
                "shared {} -> {a}, shared {} -> {b}",
                pair[0],
                pair[1]
            );
        }
        for t in &shared {
            let w = world_taper(*t);
            assert!(
                (WEDGE_TAPER_DEG_BOUNDS.0..=WEDGE_TAPER_DEG_BOUNDS.1).contains(&w),
                "shared {t} -> {w}"
            );
        }
        // Spot values: 6.0 sits just below the default, 10.0 above it.
        assert!(world_taper(6.0) < world_taper(7.0));
        assert!(world_taper(7.0) < world_taper(10.0));
    }

    /// The world key hashes these four values, so the shared defaults must
    /// keep resolving to exactly these bits. 1.1 degrees is `7.0 - 5.9` in f32
    /// (0x3f8ccccc), one ulp below the literal 1.1f32, so it is pinned by bits
    /// and not by tolerance.
    #[test]
    fn world_params_of_the_defaults_are_bit_identical_to_the_pinned_values() {
        let world = world_params(&TectonicsParams::default());
        assert_eq!(world.regime_offset_mm_yr.to_bits(), 0x4120_0000); // 10.0
        assert_eq!(world.regime_neutral_mm_yr.to_bits(), 0x40a0_0000); // 5.0
        assert_eq!(world.wedge_taper_deg.to_bits(), 0x3f8c_cccc);
        assert_eq!(
            world.wedge_taper_deg.to_bits(),
            (7.0_f32 - 5.9_f32).to_bits()
        );
        assert_eq!(world.wedge_max_width_m.to_bits(), 0x48b7_1b00); // 375,000.0
    }

    /// A shared value `validate` accepts must give a world value it accepts, at
    /// both ends of every range the world deltas touch.
    #[test]
    fn world_params_stay_inside_the_validator_bounds_for_valid_shared_values() {
        for (offset, neutral, taper, width) in [
            (-100.0, 0.0, 1.0, 10_000.0),
            (-95.0, 50.0, 20.0, 600_000.0),
            (100.0, 25.0, 7.0, 500_000.0),
        ] {
            let shared = TectonicsParams {
                regime_offset_mm_yr: offset,
                regime_neutral_mm_yr: neutral,
                wedge_taper_deg: taper,
                wedge_max_width_m: width,
                ..TectonicsParams::default()
            };
            shared.validate().expect("the shared values are valid");
            world_params(&shared)
                .validate()
                .unwrap_or_else(|e| panic!("world_params({shared:?}) is invalid: {e}"));
        }
        let high = TectonicsParams {
            regime_offset_mm_yr: -95.0,
            wedge_max_width_m: 500_000.0,
            ..TectonicsParams::default()
        };
        let world = world_params(&high);
        assert_eq!(world.regime_offset_mm_yr, -100.0);
        assert_eq!(world.wedge_max_width_m, 600_000.0);
    }

    /// Continental blocks on an ocean plate on the `n`-cell torus: block k
    /// (half-open columns and rows) is plate k, 35 km thick; a cell two blocks
    /// cover belongs to both (an overlap); the ocean plate comes last.
    fn blocks(n: usize, shapes: &[(std::ops::Range<usize>, std::ops::Range<usize>)]) -> Vec<Plate> {
        let mut cells: Vec<Vec<Cell>> = (0..=shapes.len()).map(|_| Vec::new()).collect();
        for c in 0..n * n {
            let (i, j) = (c % n, c / n);
            let mut land = false;
            for (k, (cols, rows)) in shapes.iter().enumerate() {
                if cols.contains(&i) && rows.contains(&j) {
                    cells[k].push(Cell {
                        i,
                        j,
                        crust_type: CONTINENTAL,
                        thickness: 35_000.0,
                        birth: -100.0,
                    });
                    land = true;
                }
            }
            if !land {
                cells[shapes.len()].push(Cell {
                    i,
                    j,
                    crust_type: OCEANIC,
                    thickness: 7000.0,
                    birth: -100.0,
                });
            }
        }
        cells
            .iter()
            .enumerate()
            .map(|(k, cells)| Plate::new_wrapped(k as u8, n, cells))
            .collect()
    }

    /// Thickness summed over every owned continental raster cell, metres x
    /// cells.
    fn continental_volume(plates: &[Plate]) -> f64 {
        plates
            .iter()
            .flat_map(|pl| {
                (0..pl.local.owned.len())
                    .filter(|&l| pl.local.owned[l] && pl.local.crust_type[l] == CONTINENTAL)
                    .map(|l| pl.local.thickness[l])
            })
            .sum()
    }

    /// Two continents overlapping by two columns: the gather consumes the
    /// loser's 40 cells, and the proportional rule puts their volume back as
    /// thicker crust near the contact, not beyond the thickening radius.
    #[test]
    fn overlapping_continents_thicken_volume_for_volume() {
        let n = 96;
        let mut plates = blocks(n, &[(4..30, 20..40), (28..60, 20..40)]);
        let before = continental_volume(&plates);
        let rule = GapRule {
            edge_band: 0.0,
            thickness: 7000.0,
            birth_new: 0.0,
            birth_edge: 0.0,
            suture_thickness: 35_000.0,
            suture_birth: -CONTINENTAL_AGE_MYR,
        };
        let cell_m = 4800.0;
        let mut log = Vec::new();
        let comp = composite_wrapped_logged(
            &mut plates,
            n,
            &rule,
            suture_hole_cap_cells(cell_m),
            None,
            Some(&mut log),
        );
        assert_eq!(log.len(), 40, "two columns of 20 rows consumed");
        let lost: f64 = log.iter().map(|o| o.thickness_m).sum();
        assert!((continental_volume(&plates) - (before - lost)).abs() < 1e-6);
        let mut placement = Vec::new();
        let done = contact::thicken(
            &mut plates,
            &comp,
            &log,
            n,
            cell_m,
            (OverlapRule::Keep, 2),
            &mut placement,
        );
        let (placed, unplaced) = (done.placed, done.left);
        assert_eq!(unplaced, 0.0);
        assert!((placed - lost).abs() < 1e-6 * lost, "{placed} {lost}");
        // The placement measure accounts for every metre, all of it within
        // the 100 km radius, near the contact.
        assert!((placement.iter().sum::<f64>() - placed).abs() < 1e-6 * placed);
        assert!(placement.len() as f64 <= THICKEN_RADIUS_KM * 1000.0 / cell_m + 1.0);
        let near: f64 = plates
            .iter()
            .flat_map(|pl| pl.local.placed_near.iter())
            .sum();
        let far: f64 = plates
            .iter()
            .flat_map(|pl| pl.local.placed_far.iter())
            .sum();
        assert!(
            (near - placed).abs() < 1e-6 * placed && far == 0.0,
            "{near} {far}"
        );
        let after = continental_volume(&plates);
        assert!((after - before).abs() < 1e-9 * before, "{after} {before}");
        let thickness_at = |i: usize, j: usize| {
            let c = j * n + i;
            plates[usize::from(comp.plate_id[c])].local.thickness[comp.local[c]]
        };
        // Beside the suture the crust is thicker on both sides; 24 cells (115
        // km) away, past the 100 km radius, it is untouched.
        for i in [27, 30] {
            assert!(thickness_at(i, 30) > 36_000.0, "{}", thickness_at(i, 30));
        }
        assert_eq!(thickness_at(4, 30), 35_000.0);
        assert_eq!(thickness_at(53, 30), 35_000.0);
        assert!(
            plates
                .iter()
                .all(|pl| pl.local.thickness.iter().all(|&t| t <= MAX_THICKNESS_M))
        );
    }

    /// Two continents near the thickness cap overlapping by two columns:
    /// `cap` thickens only within the radius, up to the cap, and returns the
    /// rest to the mantle, so placed + returned = lost; `keep` widens and
    /// places more.
    #[test]
    fn the_overlap_cap_returns_what_finds_no_room_near_the_contact() {
        let n = 96;
        let cell_m = 4800.0;
        let rule = GapRule {
            edge_band: 0.0,
            thickness: 7000.0,
            birth_new: 0.0,
            birth_edge: 0.0,
            suture_thickness: 35_000.0,
            suture_birth: -CONTINENTAL_AGE_MYR,
        };
        let run = |overlap: OverlapRule| {
            let mut plates = blocks(n, &[(4..30, 20..40), (28..60, 20..40)]);
            for pl in &mut plates {
                for l in 0..pl.local.owned.len() {
                    if pl.local.crust_type[l] == CONTINENTAL {
                        pl.local.thickness[l] = MAX_THICKNESS_M - 500.0;
                    }
                }
            }
            let mut log = Vec::new();
            let comp = composite_wrapped_logged(
                &mut plates,
                n,
                &rule,
                suture_hole_cap_cells(cell_m),
                None,
                Some(&mut log),
            );
            let lost: f64 = log.iter().map(|o| o.thickness_m).sum();
            let done = contact::thicken(
                &mut plates,
                &comp,
                &log,
                n,
                cell_m,
                (overlap, 2),
                &mut Vec::new(),
            );
            let (placed, left) = (done.placed, done.left);
            assert!(
                plates
                    .iter()
                    .all(|pl| pl.local.thickness.iter().all(|&t| t <= MAX_THICKNESS_M))
            );
            (lost, placed, left)
        };
        let (lost, placed, returned) = run(OverlapRule::Cap);
        assert!(returned > 0.0, "nothing went back to the mantle");
        assert!(
            (placed + returned - lost).abs() <= OVERLAP_BALANCE_TOLERANCE * lost,
            "{placed} + {returned} against {lost}"
        );
        let mut budget = OverlapBudget {
            lost_m_cells: lost,
            thickened_m_cells: placed,
            returned_m_cells: returned,
            ..OverlapBudget::default()
        };
        assert!((budget.balance() - 1.0).abs() <= OVERLAP_BALANCE_TOLERANCE);
        assert!(budget.returned_share() > 0.0 && budget.returned_share() < 1.0);
        let (_, kept, unplaced) = run(OverlapRule::Keep);
        assert!(kept > placed, "keep widens: {kept} against {placed}");
        assert!((kept + unplaced - lost).abs() <= 1e-6 * lost);
        budget.returned_m_cells = 0.0;
        assert!(budget.balance() < 1.0);
    }

    /// Two continents near the thickness cap overlapping by two columns on a
    /// 192-cell torus, thickened under `overlap`: the plates after it, the
    /// composite refreshed from them, and the volume lost and what `thicken`
    /// did with it.
    fn near_cap_collision(
        overlap: OverlapRule,
        radii: usize,
    ) -> (Vec<Plate>, Composite, f64, contact::Thickened) {
        let n = 192;
        let cell_m = 4800.0;
        let rule = GapRule {
            edge_band: 0.0,
            thickness: 7000.0,
            birth_new: 0.0,
            birth_edge: 0.0,
            suture_thickness: 35_000.0,
            suture_birth: -CONTINENTAL_AGE_MYR,
        };
        let mut plates = blocks(n, &[(10..96, 80..110), (94..182, 80..110)]);
        for pl in &mut plates {
            for l in 0..pl.local.owned.len() {
                if pl.local.crust_type[l] == CONTINENTAL {
                    pl.local.thickness[l] = MAX_THICKNESS_M - 500.0;
                }
            }
        }
        let mut log = Vec::new();
        let mut comp = composite_wrapped_logged(
            &mut plates,
            n,
            &rule,
            suture_hole_cap_cells(cell_m),
            None,
            Some(&mut log),
        );
        let lost: f64 = log.iter().map(|o| o.thickness_m).sum();
        let done = contact::thicken(
            &mut plates,
            &comp,
            &log,
            n,
            cell_m,
            (overlap, radii),
            &mut Vec::new(),
        );
        comp.refresh(&plates);
        (plates, comp, lost, done)
    }

    /// `stiff` thickens only within 200 km of the contact, up to the cap,
    /// returns the rest (placed + returned = lost), and spreads the returned
    /// volume as a fill that leaves the room around the contact exactly as
    /// `keep`'s thickening does: a filled belt stiffens the contact the same.
    #[test]
    fn stiff_caps_near_the_contact_and_still_fills_the_belt() {
        let (n, cell_m) = (192, 4800.0);
        let (stiff, stiff_comp, lost, done) = near_cap_collision(OverlapRule::Stiff, 2);
        assert!(done.left > 0.0, "nothing went back to the mantle");
        assert!(
            (done.placed + done.left - lost).abs() <= OVERLAP_BALANCE_TOLERANCE * lost,
            "{} + {} against {lost}",
            done.placed,
            done.left
        );
        assert!(done.filled > 0.0 && done.filled <= done.left + 1e-6);
        let (keep, keep_comp, keep_lost, kept) = near_cap_collision(OverlapRule::Keep, 2);
        assert_eq!(lost, keep_lost);
        assert!(kept.placed > done.placed);
        // The thickness keep placed beyond 200 km is stiff's fill, cell for cell.
        let (stiff_total, keep_total): (f64, f64) = (
            stiff
                .iter()
                .flat_map(|pl| pl.local.fill.iter())
                .sum::<f64>()
                + done.placed,
            kept.placed,
        );
        assert!(
            (stiff_total - keep_total).abs() <= 1e-6 * keep_total,
            "{stiff_total} {keep_total}"
        );
        for (s, k) in stiff.iter().zip(&keep) {
            for l in 0..s.local.owned.len() {
                let (a, b) = (s.local.thickness[l] + s.local.fill[l], k.local.thickness[l]);
                assert!((a - b).abs() < 1e-6, "cell {l}: stiff {a}, keep {b}");
            }
        }
        // The room term around the contact: keep's thickness against stiff's
        // thickness plus fill.
        let base = 35_000.0;
        let keep_room = contact::RoomField::new(&keep_comp, n, cell_m, base, None);
        let fill = contact::fill_field(&stiff, &stiff_comp);
        let stiff_room = contact::RoomField::new(&stiff_comp, n, cell_m, base, Some(&fill));
        let bare_room = contact::RoomField::new(&stiff_comp, n, cell_m, base, None);
        for x in [60.0, 90.0, 95.0, 100.0, 130.0, 170.0] {
            let (k, s, b) = (
                keep_room.room(x, 95.0),
                stiff_room.room(x, 95.0),
                bare_room.room(x, 95.0),
            );
            assert!((k - s).abs() < 1e-9, "at {x}: keep {k}, stiff {s}");
            assert!(b >= s, "the fill fills: {b} {s}");
        }
        assert!(bare_room.room(95.0, 95.0) > stiff_room.room(95.0, 95.0));
        // Nothing thickens beyond 200 km (41.7 cells) of the consumed columns
        // 94 and 95 under stiff; keep reaches farther.
        let reach = contact::STIFF_RADIUS_KM * 1000.0 / cell_m;
        let beyond = |plates: &[Plate], comp: &Composite| {
            (0..n * n)
                .filter(|&c| {
                    let x = (c % n) as f64 + 0.5;
                    comp.crust_type[c] == CONTINENTAL && (x < 94.0 - reach || x > 96.0 + reach)
                })
                .map(|c| plates[usize::from(comp.plate_id[c])].local.thickness[comp.local[c]])
                .fold(0.0, f64::max)
        };
        assert_eq!(beyond(&stiff, &stiff_comp), MAX_THICKNESS_M - 500.0);
        // At 100 km (`history.stiff_radius_km`) it returns more.
        assert_eq!(contact::stiff_radii(100.0), Some(1));
        assert_eq!(contact::stiff_radii(150.0), None);
        let (_, _, _, narrow) = near_cap_collision(OverlapRule::Stiff, 1);
        assert!(narrow.left > done.left && narrow.placed < done.placed);
        assert!(beyond(&keep, &keep_comp) > MAX_THICKNESS_M - 500.0);
    }

    /// Plate 0 heads east into plate 1 at rest over `steps` steps at one cell a
    /// step under `contact`; returns, per step, the scales of plates 0 and 1,
    /// plate 0's travel and the overlap budget.
    fn collide(
        shapes: &[(std::ops::Range<usize>, std::ops::Range<usize>)],
        welded: bool,
        contact: Contact,
        steps: usize,
    ) -> Vec<(Vec<f64>, f64, OverlapBudget)> {
        let n = 128;
        let mut plates = blocks(n, shapes);
        let movers = if welded { 2 } else { 1 };
        for plate in plates.iter_mut().take(movers) {
            plate.vx = 60.0;
        }
        let p = TectonicsParams {
            step_myr: 1.0,
            ..TectonicsParams::default()
        };
        let cell_m = 4800.0;
        let set = step_rules(&p, (f64::INFINITY, cell_m), (3, (0, 0)), 0.0);
        let mut book = Episodes::with_cap(MAX_WORLD_EVENTS);
        let mut travel = vec![0.0; plates.len()];
        let mut rifts: Vec<WorldRift> = if welded {
            vec![WorldRift {
                rift: Rift {
                    parent: 0,
                    child: 1,
                    zone: RiftZone {
                        plates: (0, 1),
                        point: (0.0, 0.0),
                        normal: (1.0, 0.0),
                        warp: 0.0,
                        warp_wavelength: 1.0,
                        warp_key: (0, (0, 0), 0),
                        zone: 1.0,
                        strain: 0.0,
                        floor_m: 0.0,
                    },
                    drift_speed: 0.0,
                    drift_dir: (1.0, 0.0),
                    rate: 0.0,
                    state: RiftState::Failed,
                },
                until_myr: f64::INFINITY,
            }]
        } else {
            Vec::new()
        };
        let mut diag = WallDiag::default();
        let mut last = None;
        let mut out = Vec::new();
        for step in 0..steps {
            let ctx = StepCtx {
                n,
                cell_m,
                t: step as f64,
                dt: 1.0,
            };
            let (comp, _, scale) = world_step(
                &mut plates,
                &set,
                &ctx,
                &p,
                last.as_ref(),
                (
                    &mut book,
                    &mut travel,
                    &mut rifts,
                    &mut Features::new(0, n, cell_m, Vec::new()),
                    None,
                    &mut diag,
                ),
                (
                    1.0,
                    // Plan 02.6-02's harness: no weld (the terrane weld's
                    // default is 250,000 km2 since plan 02.6-07).
                    &HistoryParams {
                        contact,
                        terrane_weld_km2: 0.0,
                        ..HistoryParams::default()
                    },
                ),
            );
            out.push((scale, travel[0], diag.overlap));
            last = Some(comp);
        }
        out
    }

    /// `collide` without welded halves under the `history` rules `history`:
    /// plate 0 moves east at 60 mm/yr, the rest stand. Per step: the scales,
    /// plate 0's travel (cells) and the overlap budget.
    fn collide_under(
        shapes: &[(std::ops::Range<usize>, std::ops::Range<usize>)],
        history: &HistoryParams,
        steps: usize,
    ) -> Vec<(Vec<f64>, f64, OverlapBudget)> {
        let n = 128;
        let mut plates = blocks(n, shapes);
        plates[0].vx = 60.0;
        let p = TectonicsParams {
            step_myr: 1.0,
            ..TectonicsParams::default()
        };
        let cell_m = 4800.0;
        let set = step_rules(&p, (f64::INFINITY, cell_m), (3, (0, 0)), 0.0);
        let mut book = Episodes::with_cap(MAX_WORLD_EVENTS);
        let mut travel = vec![0.0; plates.len()];
        let mut diag = WallDiag::default();
        let mut last = None;
        let mut out = Vec::new();
        for step in 0..steps {
            let ctx = StepCtx {
                n,
                cell_m,
                t: step as f64,
                dt: 1.0,
            };
            let (comp, _, scale) = world_step(
                &mut plates,
                &set,
                &ctx,
                &p,
                last.as_ref(),
                (
                    &mut book,
                    &mut travel,
                    &mut [],
                    &mut Features::new(0, n, cell_m, Vec::new()),
                    None,
                    &mut diag,
                ),
                (1.0, history),
            );
            out.push((scale, travel[0], diag.overlap));
            last = Some(comp);
        }
        out
    }

    /// A long front (115 cells, 552 km) meeting a short block (8 cells, 38
    /// km) head on: by share the contact is 7 % of the front and the plate
    /// keeps most of its step; by length it is 38 % of a 100 km scale (the
    /// scale shrunk with the 614 km test domain) and the plate slows firmly.
    #[test]
    fn a_short_contact_on_a_long_front_slows_firmly_by_length() {
        let shapes = [(10..30, 6..121), (46..54, 60..68)];
        let share = HistoryParams {
            contact: Contact::Proportional,
            ..HistoryParams::default()
        };
        let length = HistoryParams {
            contact_measure: ContactMeasure::Length,
            contact_scale_km: 100.0,
            contact_drive_km2: 0.0,
            ..share.clone()
        };
        let first = |runs: &[(Vec<f64>, f64, OverlapBudget)]| {
            runs.iter()
                .map(|(s, _, _)| s[0])
                .find(|&s| s < 1.0)
                .expect("the plate met the block")
        };
        let (by_share, by_length) = (
            first(&collide_under(&shapes, &share, 30)),
            first(&collide_under(&shapes, &length, 30)),
        );
        // Share: 8 / 115 against keep's resistance 4: about 0.78.
        assert!(by_share > 0.72, "share {by_share}");
        // Length: 38 km over 100 km: about 0.40 on fresh crust.
        assert!(by_length < 0.5 && by_length > 0.2, "length {by_length}");
    }

    /// Two plates run head on, with the same 24-cell (115 km) front, into a
    /// wide continent under the length measure with a drive of 12,000 km2:
    /// the small one (20 x 24 cells, 11,059 km2) takes the full contact, the
    /// large one (60 x 24 cells, 33,178 km2) a third of it, so the large one
    /// travels further after its first contact.
    #[test]
    fn a_large_plate_in_a_long_head_on_collision_travels_further() {
        // Plan 02.6-05's rule, no weld: both movers are under the terrane
        // weld's default threshold.
        let history = HistoryParams {
            contact: Contact::Proportional,
            contact_measure: ContactMeasure::Length,
            contact_scale_km: 100.0,
            contact_drive_km2: 12_000.0,
            terrane_weld_km2: 0.0,
            ..HistoryParams::default()
        };
        let after_contact = |mover: std::ops::Range<usize>| {
            let shapes = [(mover, 20..44), (76..100, 4..60)];
            let runs = collide_under(&shapes, &history, 60);
            let k = runs
                .iter()
                .position(|(s, _, _)| s[0] < 1.0)
                .expect("the plate met the continent");
            let start = if k == 0 { 0.0 } else { runs[k - 1].1 };
            (runs.last().expect("steps ran").1 - start, runs[k].0[0])
        };
        let (small, small_factor) = after_contact(40..60);
        let (large, large_factor) = after_contact(0..60);
        assert!(large_factor > small_factor, "{large_factor} {small_factor}");
        assert!(
            large > 1.5 * small,
            "large {large} cells, small {small} cells"
        );
    }

    /// Under the share measure the length settings are never read: a world
    /// with other ones is the same step for step.
    #[test]
    fn the_share_measure_ignores_the_length_settings() {
        let shapes = [(10..34, 20..44), (50..74, 20..44)];
        let share = HistoryParams {
            contact: Contact::Proportional,
            terrane_weld_km2: 0.0,
            ..HistoryParams::default()
        };
        let other = HistoryParams {
            contact_scale_km: 77.0,
            contact_drive_km2: 0.0,
            ..share.clone()
        };
        assert_eq!(
            collide_under(&shapes, &share, 40),
            collide_under(&shapes, &other, 40)
        );
        // And it is plan 02.6-02's rule: the same as `collide`.
        let plain = collide(&shapes, false, Contact::Proportional, 40);
        assert_eq!(collide_under(&shapes, &share, 40), plain);
    }

    /// What `run_welds` returns.
    type WeldRun = (
        Vec<Plate>,
        WallDiag,
        Vec<(Vec<f64>, Vec<f64>, OverlapBudget)>,
    );

    /// Plates `movers` (plate, eastward mm/yr) move, the rest stand, for
    /// `steps` steps of `dt` Myr under `history` on the 128-cell test torus.
    /// Returns the plates, the history's records and, per step, the scales,
    /// every plate's travel (cells) and the overlap budget.
    fn run_welds(
        shapes: &[(std::ops::Range<usize>, std::ops::Range<usize>)],
        movers: &[(usize, f64)],
        history: &HistoryParams,
        (steps, dt): (usize, f64),
    ) -> WeldRun {
        let n = 128;
        let mut plates = blocks(n, shapes);
        for &(i, vx) in movers {
            plates[i].vx = vx;
        }
        let p = TectonicsParams {
            step_myr: dt as f32,
            ..TectonicsParams::default()
        };
        let cell_m = 4800.0;
        let set = step_rules(&p, (f64::INFINITY, cell_m), (3, (0, 0)), 0.0);
        let mut book = Episodes::with_cap(MAX_WORLD_EVENTS);
        let mut travel = vec![0.0; plates.len()];
        let mut diag = WallDiag::default();
        let mut last = None;
        let mut out = Vec::new();
        for step in 0..steps {
            let ctx = StepCtx {
                n,
                cell_m,
                t: step as f64 * dt,
                dt,
            };
            let (comp, _, scale) = world_step(
                &mut plates,
                &set,
                &ctx,
                &p,
                last.as_ref(),
                (
                    &mut book,
                    &mut travel,
                    &mut [],
                    &mut Features::new(0, n, cell_m, Vec::new()),
                    None,
                    &mut diag,
                ),
                (1.0, history),
            );
            out.push((scale, travel.clone(), diag.overlap));
            last = Some(comp);
        }
        (plates, diag, out)
    }

    /// The frozen contact rule (DEC-P25-10) with the welds given.
    fn frozen(terrane_weld_km2: f64, collision_weld_myr: f64) -> HistoryParams {
        HistoryParams {
            contact: Contact::Proportional,
            overlap: OverlapRule::Stiff,
            contact_measure: ContactMeasure::Length,
            terrane_weld_km2,
            collision_weld_myr,
            ..HistoryParams::default()
        }
    }

    /// Owned continental cells over all plates.
    fn continental_cells(plates: &[Plate]) -> usize {
        plates.iter().map(Plate::continental_cell_count).sum()
    }

    /// A long continent (20 x 40 cells, 18,432 km2) runs into a block of 8 x
    /// 8 cells (1,475 km2) at rest. With the stranded-terrane weld at 5,000
    /// km2 the block welds on at its first firm contact and keeps its crust;
    /// without it the contact consumes it.
    #[test]
    fn a_small_partner_welds_on_and_keeps_its_area() {
        let shapes = [(10..30, 20..60), (46..54, 36..44)];
        let before = continental_cells(&blocks(128, &shapes));
        let (on, on_diag, on_runs) =
            run_welds(&shapes, &[(0, 60.0)], &frozen(5000.0, 0.0), (40, 1.0));
        let (off, _, off_runs) = run_welds(&shapes, &[(0, 60.0)], &frozen(0.0, 0.0), (40, 1.0));
        // The block welds on; so may the few cells of suture crust the
        // ocean plate (2) holds at the contact, a speck under the threshold.
        let welds = &on_diag.welds.done;
        let block: Vec<&Weld> = welds.iter().filter(|w| w.donor == 1).collect();
        assert_eq!(block.len(), 1, "{welds:?}");
        assert!(
            welds
                .iter()
                .all(|w| w.kind == WeldKind::Terrane && w.receiver == 0)
        );
        assert!(
            welds.iter().all(|w| w.donor == 1 || w.donor == 2),
            "{welds:?}"
        );
        assert!(block[0].continental_km2 > 0.8 * 64.0 * 23.04, "{welds:?}");
        // The block now rides plate 0.
        assert_eq!(on[1].continental_cell_count(), 0);
        assert!(on[1].removed);
        assert!(on[0].continental_cell_count() + 8 >= before);
        let lost = |runs: &[(Vec<f64>, Vec<f64>, OverlapBudget)]| {
            runs.last().expect("steps ran").2.lost_cells
        };
        assert!(lost(&on_runs) <= 8, "welded, lost {}", lost(&on_runs));
        assert!(
            lost(&off_runs) >= 16,
            "not welded, lost {}",
            lost(&off_runs)
        );
        assert!(continental_cells(&on) + 8 >= before);
        assert!(continental_cells(&on) >= continental_cells(&off));
        // Welded on, the block moves with plate 0 and nothing stops it.
        let travel = |k: usize| on_runs[k].1[0];
        assert!(
            travel(39) - travel(34) > 4.5,
            "{} {}",
            travel(39),
            travel(34)
        );
    }

    /// A block that starts against the continent pushing it (never apart,
    /// as the pieces of the starting landmass are) is not welded on, though
    /// it is under the threshold and the contact is firm.
    #[test]
    fn pieces_that_never_parted_are_not_welded() {
        let shapes = [(10..30, 20..60), (30..38, 36..44)];
        let (_, diag, runs) = run_welds(&shapes, &[(0, 60.0)], &frozen(5000.0, 0.0), (20, 1.0));
        assert!(
            diag.welds.done.iter().all(|w| w.donor != 1),
            "{:?}",
            diag.welds.done
        );
        assert!(runs.last().expect("steps ran").2.lost_cells > 0);
    }

    /// A partner over the threshold is consumed as before, step for step,
    /// and with both welds off the frozen rule is unchanged.
    #[test]
    fn a_large_partner_is_consumed_as_before() {
        let shapes = [(10..30, 20..60), (46..54, 36..44)];
        let movers = [(0, 60.0)];
        // 100 km2: under the block (1,475 km2) and the ocean plate's few
        // cells of suture crust (184 km2).
        let (_, diag, large) = run_welds(&shapes, &movers, &frozen(100.0, 0.0), (40, 1.0));
        let (_, _, off) = run_welds(&shapes, &movers, &frozen(0.0, 0.0), (40, 1.0));
        assert!(diag.welds.done.is_empty());
        assert_eq!(large, off);
        assert!(off.last().expect("steps ran").2.lost_cells > 0);
        // Off is the plan 02.6-05 harness: the length rule with no weld.
        let plain = HistoryParams {
            contact: Contact::Proportional,
            overlap: OverlapRule::Stiff,
            contact_measure: ContactMeasure::Length,
            terrane_weld_km2: 0.0,
            ..HistoryParams::default()
        };
        let (_, _, before) = run_welds(&shapes, &movers, &plain, (40, 1.0));
        assert_eq!(before, off);
    }

    /// Two continents meet head on (28 x 24 and 24 x 24 cells) and the
    /// mover creeps at the residual, under the speed rule's stall line
    /// (steps of 0.1 Myr, so a full step is 48 mm/yr). With the collision
    /// weld at 1 Myr (10 steps) the smaller one welds onto the mover's plate
    /// after its stalled firm contact; then nothing more is consumed and the
    /// two move on as one plate at the full step.
    #[test]
    fn a_pair_stalled_in_firm_contact_welds_and_moves_as_one() {
        let shapes = [(6..34, 20..44), (50..74, 20..44)];
        let before = continental_cells(&blocks(128, &shapes));
        let (plates, diag, runs) = run_welds(&shapes, &[(0, 60.0)], &frozen(0.0, 1.0), (60, 0.1));
        let welds = &diag.welds.done;
        assert_eq!(welds.len(), 1, "{welds:?}");
        let w = welds[0];
        assert_eq!((w.kind, w.donor, w.receiver), (WeldKind::Collision, 1, 0));
        assert!(w.t_myr - w.first_firm_myr >= 1.0 - 1e-9, "{w:?}");
        let k = (w.t_myr / 0.1).round() as usize;
        assert!(k + 10 < 60, "welded too late to watch: {w:?}");
        assert!(plates[1].removed);
        assert!(plates[0].continental_cell_count() + 48 >= before);
        // Before the weld the mover crept; after it, nothing is consumed and
        // it moves its full step carrying the other.
        let (lost_at, lost_end) = (runs[k].2.lost_cells, runs[59].2.lost_cells);
        assert_eq!(lost_at, lost_end);
        let crept = runs[k - 1].1[0] - runs[k - 6].1[0];
        let moved = runs[59].1[0] - runs[54].1[0];
        assert!(crept < 1.0, "crept {crept}");
        assert!(moved > 4.5, "moved {moved}");
    }

    /// Head on, the proportional rule slows the moving continent but never
    /// stops it, every metre of crust the overlap consumes comes back as
    /// thickening, and the continent it runs into is not passed through.
    #[test]
    fn two_continents_meeting_conserve_crust_volume() {
        let shapes = [(10..34, 20..44), (50..74, 20..44)];
        let steps = collide(&shapes, false, Contact::Proportional, 40);
        let (_, _, budget) = steps.last().expect("steps ran");
        assert!(budget.lost_cells > 0, "the continents never overlapped");
        assert_eq!(budget.unplaced_m_cells, 0.0);
        assert!(
            (budget.thickened_m_cells - budget.lost_m_cells).abs() < 1e-6 * budget.lost_m_cells,
            "{budget:?}"
        );
        // 16 cells of ocean close in 16 steps; after that the mover keeps
        // moving, slowed to the residual while the belt has room and below
        // it as the belt fills, never to a stop.
        let slowed = steps[20..].iter().any(|(s, _, _)| s[0] < 1.0);
        assert!(slowed, "the contact never slowed the mover");
        for w in steps[16..].windows(2) {
            let (moved, scale) = (w[1].1 - w[0].1, w[1].0[0]);
            assert!(moved > 0.0, "the mover stopped");
            assert!(scale >= 1.0 / 81.0 - 1e-12, "{scale}");
        }
        assert!(
            steps[16..24]
                .iter()
                .any(|(s, _, _)| s[0] <= contact::CONTACT_RESIDUAL + 1e-12),
            "a full head-on contact on fresh crust leaves the residual"
        );
        // Over 24 steps at no more than half speed the mover cannot cross
        // the 24-cell continent ahead.
        assert!(steps[39].1 - steps[16].1 < 24.0);
    }

    /// Where a ray from `at` along `heading` first reaches the far seam of
    /// `centre` (larger wrapped axis offset half the side), wrapped.
    fn seam_arrival(
        centre: (f64, f64),
        at: (f64, f64),
        heading: (f64, f64),
        side: f64,
    ) -> (f64, f64) {
        let half = 0.5 * side;
        let (ox, oz) = (at.0 - centre.0, at.1 - centre.1);
        let reach = |o: f64, h: f64| {
            if h.abs() < 1e-12 {
                f64::INFINITY
            } else {
                ((half * h.signum()) - o) / h
            }
        };
        let t = reach(ox, heading.0).min(reach(oz, heading.1));
        (
            (at.0 + t * heading.0).rem_euclid(side),
            (at.1 + t * heading.1).rem_euclid(side),
        )
    }

    /// Radial dispersal sends pieces on opposite sides of the centre along
    /// an axis or a diagonal to one wrapped point of the far seam; a swirl,
    /// or sideways shares that do not cancel, send them to different points
    /// (two opposite pieces whose hashed shares are equal and opposite still
    /// meet: the sideways drift separates most pairs, not every pair).
    #[test]
    fn non_radial_headings_keep_opposite_pieces_apart_at_the_far_seam() {
        let side = 512.0;
        let centre = (100.0, 300.0);
        let gap = |a: (f64, f64), b: (f64, f64)| {
            let (dx, dz) = (wrap_offset(a.0, b.0, side), wrap_offset(a.1, b.1, side));
            (dx * dx + dz * dz).sqrt()
        };
        for k in 0..8 {
            let angle = std::f64::consts::FRAC_PI_4 * f64::from(k);
            let out = (libm::cos(angle), libm::sin(angle));
            let r = 60.0;
            let a = (centre.0 + r * out.0, centre.1 + r * out.1);
            let b = (centre.0 - r * out.0, centre.1 - r * out.1);
            let back = (-out.0, -out.1);
            let radial = gap(
                seam_arrival(centre, a, dispersal_heading(out, 0.0, 0.0), side),
                seam_arrival(centre, b, dispersal_heading(back, 0.0, 0.0), side),
            );
            assert!(radial < 1e-6, "angle {k}: radial pieces {radial} apart");
            assert_eq!(dispersal_heading(out, 0.0, 0.0), out);
            let swirl = 30f64.to_radians();
            let swirled = gap(
                seam_arrival(centre, a, dispersal_heading(out, swirl, 0.0), side),
                seam_arrival(centre, b, dispersal_heading(back, swirl, 0.0), side),
            );
            assert!(swirled > 20.0, "angle {k}: swirled pieces {swirled} apart");
            // Each piece draws its own share; these two do not cancel.
            let fanned = gap(
                seam_arrival(centre, a, dispersal_heading(out, 0.0, 0.5), side),
                seam_arrival(centre, b, dispersal_heading(back, 0.0, 0.2), side),
            );
            assert!(fanned > 20.0, "angle {k}: fanned pieces {fanned} apart");
            let h = dispersal_heading(out, swirl, 0.7);
            assert!(((h.0 * h.0 + h.1 * h.1).sqrt() - 1.0).abs() < 1e-12);
        }
    }

    /// The drift budget ends a piece's dispersal after its travel or near
    /// the far seam, never without a budget; a freed piece then drifts at
    /// `FREE_DRIFT_SPEED` on its hashed heading.
    /// `history.late` (plan 02.6-07): under `attractors` the late settings
    /// are never read (a world with another `late_myr` is the same bit for
    /// bit); `none` and an option change the late history, and an option
    /// draws its motions `late_myr` before the present.
    #[test]
    fn the_late_settings_leave_the_attractors_alone_and_change_the_late_history() {
        let p = TectonicsParams::default();
        let physical = PhysicalParams::default();
        let base = HistoryParams {
            contact: Contact::Proportional,
            overlap: OverlapRule::Stiff,
            contact_measure: ContactMeasure::Length,
            budget: 0.5,
            late: Late::Attractors,
            ..HistoryParams::default()
        };
        let run = |h: &HistoryParams| run_world_reporting(31, 160, &p, &physical, h, &|_, _| {});
        let today = run(&base);
        assert_eq!(base.late_in_force(), Late::Attractors);
        assert!(today.late.is_none());
        assert!(today.dispersal_steps < today.steps);
        let other_myr = run(&HistoryParams {
            late_myr: 45.0,
            ..base.clone()
        });
        assert_eq!(world_bits(&today), world_bits(&other_myr));
        let none = run(&HistoryParams {
            late: Late::None,
            ..base.clone()
        });
        assert!(none.late.is_none());
        assert_ne!(world_bits(&today), world_bits(&none));
        let poles = run(&HistoryParams {
            late: Late::Poles,
            ..base.clone()
        });
        let d = poles.late.as_ref().expect("the reorganisation drew");
        assert_eq!(d.late, Some(Late::Poles));
        assert!(
            (poles.t_end_myr - d.start_myr - base.late_myr).abs()
                < poles.t_end_myr / poles.steps as f64
        );
        assert_ne!(world_bits(&none), world_bits(&poles));
        assert_eq!(today.present_pairs.len(), 160 * 160);
        assert!(today.present_pairs.iter().any(|&c| c != 0));
    }

    /// The late phase sets every plate's drawn motion, less the
    /// no-net-rotation frame.
    #[test]
    fn the_late_phase_draws_the_reorganised_motions() {
        let mut plates = blocks(96, &[(30..40, 40..56), (56..66, 40..56)]);
        let motions = vec![
            LateMotion {
                vx: 30.0,
                vz: 0.0,
                omega: 0.0,
            },
            LateMotion {
                vx: 0.0,
                vz: -50.0,
                omega: 0.0,
            },
            LateMotion::default(),
        ];
        let phase = Phase::Late(motions.clone());
        let history = HistoryParams::default();
        let speed = vec![1.0, 1.0, 1.0];
        let freed = [false; 3];
        let motion = WorldMotion {
            salt: 9,
            phase: &phase,
            speed: &speed,
            speed_max: 60.0,
            history: &history,
            freed: &freed,
        };
        draw_world_motions(&mut plates, &motion, 96, 4.8);
        let frame = (-plates[2].vx, -plates[2].vz);
        for (plate, m) in plates.iter().zip(&motions) {
            assert!((plate.vx + frame.0 - m.vx).abs() < 1e-9);
            assert!((plate.vz + frame.1 - m.vz).abs() < 1e-9);
            assert_eq!(plate.omega, 0.0);
        }
    }

    #[test]
    fn the_drift_budget_switches_a_piece_to_free_drift() {
        let n = 1000;
        // 0.5 of half the side is 250 cells.
        assert!(!dispersal_spent(10_000.0, 0.95, 0.0, n));
        assert!(!dispersal_spent(249.0, 0.5, 0.5, n));
        assert!(dispersal_spent(250.0, 0.5, 0.5, n));
        assert!(dispersal_spent(0.0, 0.8, 0.5, n));
        let centres = [(0.0, 0.0), (500.0, 500.0)];
        assert!((centre_share(&centres, (450.0, 480.0), n as f64) - 0.1).abs() < 1e-12);
        assert_eq!(
            nearest_centre(&centres, (450.0, 480.0), n as f64),
            (500.0, 500.0)
        );
        assert_eq!(
            nearest_centre(&centres[..1], (450.0, 480.0), n as f64),
            (0.0, 0.0)
        );
        // Two pieces on a 96-cell domain dispersing from the middle; the
        // second's budget is spent.
        let mut plates = blocks(96, &[(30..40, 40..56), (56..66, 40..56)]);
        let phase = Phase::Dispersal(vec![(48.0, 48.0)]);
        let history = HistoryParams {
            budget: 0.5,
            ..HistoryParams::default()
        };
        // The ocean plate at rest, so the frame taken out is minus its
        // velocity after the draw.
        let speed = vec![1.0, 1.0, 0.0];
        let freed = [false, true, false];
        let motion = WorldMotion {
            salt: 9,
            phase: &phase,
            speed: &speed,
            speed_max: 60.0,
            history: &history,
            freed: &freed,
        };
        draw_world_motions(&mut plates, &motion, 96, 4.8);
        let frame = (-plates[2].vx, -plates[2].vz);
        let drawn = |pl: &Plate| (pl.vx + frame.0, pl.vz + frame.1);
        let (fx, fz) = drawn(&plates[1]);
        assert!(((fx * fx + fz * fz).sqrt() - FREE_DRIFT_SPEED * 60.0).abs() < 1e-6);
        // The other heads straight away from the centre (west).
        let (vx, vz) = drawn(&plates[0]);
        assert!(vx < 0.0 && vz.abs() < 1e-6 * vx.abs(), "{vx} {vz}");
    }

    /// Head on, a collision is thickened once: under the proportional rule
    /// the belt gains the volume the overlap consumed and nothing from the
    /// collision rule's nominal closing rate on top of it; under the legacy
    /// rule, which deletes the overlap, the nominal rate is the belt's only
    /// source.
    #[test]
    fn a_head_on_pair_gains_the_overlap_volume_once() {
        let shapes = [(10..34, 20..44), (50..74, 20..44)];
        let proportional = collide(&shapes, false, Contact::Proportional, 40);
        let (_, _, budget) = proportional.last().expect("steps ran");
        assert!(budget.lost_m_cells > 0.0, "the continents never overlapped");
        assert_eq!(budget.collision_m_cells, 0.0, "{budget:?}");
        let gained = budget.thickened_m_cells + budget.collision_m_cells;
        assert!(
            (gained - budget.lost_m_cells).abs() < 1e-6 * budget.lost_m_cells,
            "{budget:?}"
        );
        let legacy = collide(&shapes, false, Contact::Legacy, 40);
        let (_, _, budget) = legacy.last().expect("steps ran");
        assert_eq!(budget.thickened_m_cells, 0.0);
        assert!(budget.collision_m_cells > 0.0, "{budget:?}");
    }

    /// Welded halves side by side, heading east; only the southern one meets
    /// the continent ahead. On the proportional rule the halves share one
    /// factor and keep moving; on the legacy rule the pair stops, with
    /// today's scales (1, 1/2, 1/4 or 0) and no thickening. (Halves one
    /// behind the other pass through on the legacy rule: the trailing half
    /// moving into the leading one's cells counts as contact the leading one
    /// already has, which hides the new one. Kept as it is: legacy is pinned.)
    #[test]
    fn a_welded_pair_slows_together_and_does_not_stop() {
        let shapes = [(20..40, 20..44), (20..40, 44..68), (56..80, 44..68)];
        let proportional = collide(&shapes, true, Contact::Proportional, 36);
        for (s, _, _) in &proportional {
            assert_eq!(s[0], s[1], "welded halves share one factor");
        }
        assert!(proportional[16..].iter().any(|(s, _, _)| s[0] < 1.0));
        for w in proportional[16..].windows(2) {
            assert!(w[1].1 > w[0].1, "the welded pair stopped");
            assert!(w[1].0[0] >= 1.0 / 81.0 - 1e-12);
        }
        let legacy = collide(&shapes, true, Contact::Legacy, 36);
        for (s, _, budget) in &legacy {
            assert_eq!(s[0], s[1]);
            assert!([1.0, 0.5, 0.25, 0.0].contains(&s[0]), "{}", s[0]);
            assert_eq!(budget.thickened_m_cells, 0.0);
        }
        assert!(
            legacy.iter().any(|(s, _, _)| s[0] == 0.0),
            "the legacy pair never stopped"
        );
    }
}
