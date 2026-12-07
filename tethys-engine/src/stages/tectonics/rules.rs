//! Plate-interaction rules and the episode book (D-02, D-22, RESEARCH Pattern 4).
//! Each step, the history classifies the composite's boundaries, and the rules read
//! the fronts between plate pairs: a front is a set of boundary cells between one
//! pair of a given setting. Every front is a contact for the `Episodes` book, which
//! turns consecutive steps of contact into one logged event. Thickness changes come
//! from these plate interactions; distance from a front only tapers them (RESEARCH
//! anti-pattern "distance-field mountains"). Writes into plate memory go through
//! `Composite::local`, the local cell each global cell gathered, so they are
//! gathers at `to_local` and never scatters (RESEARCH Pattern 2). Loops run in
//! row-major global order, ties go to plate rank then cell index (D-19).

use super::history::{
    CONTINENTAL, CONVERGENT, Event, EventKind, Frame, OCEANIC, REGIME_EXTENDING, REGIME_NEUTRAL,
    REGIME_NONE, REGIME_SHORTENING, RETRO_ARC_CODE, TRANSFORM,
};
use super::plates::{Composite, Local, MAX_THICKNESS_M, NO_CELL, Plate, transfer, wrap_axial};
use super::subduction::{self, Margin, MarginInput, SubductionParams};
use crate::hash::{hash, splitmix64, unit_f32};
use crate::noise::{fbm, smoothstep};
use crate::torus::{self, wrap_offset};

/// The per-tile `event_id` layer is u8 and 0 means none, so a per-tile log
/// holds at most 255 events (Pitfall 10). Once full, a new episode reuses the
/// newest event with the same kind and plate pair, else the newest of the same
/// kind, else the newest; each reuse is counted (`Episodes::reused`, REVIEW
/// WR-02).
pub(super) const MAX_EVENTS: usize = 255;
/// The world's `event_id` is u16, so a world log holds up to 65,535 events
/// before it reuses ids.
pub(super) const MAX_WORLD_EVENTS: usize = u16::MAX as usize;
/// Crust thickening at the suture per km of nominal convergence. India-Asia closed
/// about 2500 km to double the crust under Tibet (35 to 70 km; findings section 2,
/// continent-continent collision), about 14 m per km; tuned only by the survey.
const COLLISION_M_PER_KM: f64 = 14.0;
/// Largest critical-taper widened collision half-width, as a multiple of
/// `collision_zone_m` (01.2-CRITICAL-TAPER-RESEARCH.md, 01.2-12 follow-up
/// decision; lowered from 2.0 on 2026-11-20 with the mountain-share target).
pub(super) const ZONE_WIDEN_MAX: f64 = 1.5;
/// Excess thickness at which an ended orogen relaxes at half its full rate
/// (`relax`): about 0.9 km of relief. Far above it the root decays with
/// `relax_myr`; below it the decay stalls, so a belt 250-400 Myr old still stands
/// several hundred metres to a kilometre high (the Appalachians and Urals are old
/// worn ranges, not plains; findings section 5).
pub(super) const RESIDUAL_EXCESS_M: f64 = 6000.0;
const SALT_PLATEAU: u64 = 0x504c_4154; // "PLAT"
/// Plate slots per front for the stamped extent of a collision (plate ids are
/// u8).
const PLATE_SLOTS: usize = 256;
/// A plateau-kind collision starts to grow its plateau once it has lasted
/// `PLATEAU_FROM_MYR` and has a full one at `PLATEAU_FULL_MYR` (the Tibetan
/// plateau has grown through the 45-50 Myr of the India-Asia collision).
const PLATEAU_FROM_MYR: f64 = 20.0;
const PLATEAU_FULL_MYR: f64 = 80.0;
/// A full plateau widens its collision zone by this fraction.
const PLATEAU_WIDEN: f64 = 1.5;
/// Plateau ceiling and thickening rate as a share of the crest's (Tibet stands
/// about 5 km against Himalayan crests of 7-8 km).
const PLATEAU_HEIGHT: f64 = 0.7;
/// Zone weight from which the plateau is level.
const PLATEAU_EDGE: f64 = 0.4;
/// Thickness a collision restores thinned crust toward at the edge of its zone:
/// the default `breakup_thickness_m`, the thinnest continental crust a rift
/// leaves.
const RESTORE_FLOOR_M: f64 = 15_000.0;
/// Excess over `base_m` a cell in the widened collision band (beyond the base
/// `collision_zone_m`) needs before it takes the collision memory, so young
/// widened belts do not re-stamp cratons, rifts and old orogens
/// (01.2-CRITICAL-TAPER-RESEARCH.md, 01.2-12 follow-up decision).
// note: mirrors `report::BELT_EXCESS_M`, the excess that defines "belt" and
// thickened crust in the report; stages do not import `crate::report`.
const WIDENED_STAMP_EXCESS_M: f64 = 5000.0;
/// Crust an island arc grows toward on an oceanic overriding plate; it stays
/// oceanic crust (Izu-Bonin arc crust is about 20 km; findings section 2,
/// ocean-ocean subduction).
const ISLAND_ARC_THICKNESS_M: f64 = 20_000.0;
/// Most crust the broad part of an arc massif adds above `base_m` (KTD10): the
/// rest of `ArcParams::cap_m` stands on the volcanic front alone. Massif cells
/// beyond the front then stay under the report's 5 km belt bar (thickened crust
/// must carry an event, and they take no arc record), with 1 km of margin for
/// the upsampled thickness.
// note: mirrors `report::BELT_EXCESS_M` (5 km), as `WIDENED_STAMP_EXCESS_M`
// does; stages do not import `crate::report`.
const MASSIF_EXCESS_M: f64 = 4000.0;
/// Closing rate at which an arc adds crust at its nominal magmatic rate
/// (`ArcParams::addition_m_per_myr`); faster subduction adds faster.
const ARC_REF_RATE_MM_YR: f64 = 50.0;
/// Excess thickness over `base_m` a retro-arc cell needs before it takes the
/// fold-thrust memory (orogeny code `RETRO_ARC_CODE`), about 170 m of relief, so
/// a weakly coupled margin segment that has barely thickened keeps only its
/// volcanic arc.
const RETRO_ARC_STAMP_EXCESS_M: f64 = 1000.0;
/// Closing rate at which a trench reaches its full `trench_depth_m` (D-05).
const TRENCH_FULL_RATE_MM_YR: f64 = 50.0;
/// An episode closes once its pair has had no contact for longer than this. The
/// coarse composite aliases: a front can vanish for a step or two while the plates
/// stay in contact, and closing on the first missing step would split one episode
/// into many and fill the 255-event log.
const EPISODE_GAP_MYR: f64 = 10.0;
/// Fronts with fewer cells are aliasing specks, not contacts: no event, no rule.
const MIN_FRONT_CELLS: usize = 3;
/// Radius, in cells, of the front neighbourhood whose principal axis is the local
/// strike (20 km at the default 4 km cells).
const FRONT_STRIKE_CELLS: i64 = 5;
/// Reach of the smoothing of the retro-arc wedge strike (`retro_wedge`): the
/// strike is the doubled-angle mean over the square of this half-side, so
/// fold ridges bend round the crease where two trench stretches meet instead
/// of changing direction from one cell to the next. At 16 km the folds still
/// met in chevrons there, and transects across them crossed fewer than three
/// ridges.
const RETRO_STRIKE_SMOOTH_M: f64 = 32_000.0;
/// Accumulated strain is clamped to the `strain` layer's valid range.
/// Tectonic compression of the wedge width law (`TectonicsParams` struct
/// note): zone widths are about a quarter of real ones, so W from KTD9's law
/// in real kilometres is scaled by this.
const WEDGE_WIDTH_COMPRESSION: f64 = 0.25;
/// Distance over which a wedge's thickening fades sideways, toward crust that
/// no shortening front pushes (`wedge_side_ceiling`): a neutral or extending
/// segment, the region of a front that does not shorten this plate, or land
/// with no front. Thrust belts die out along strike over lateral ramps and
/// transfer zones tens of kilometres long rather than at one fault, and the
/// Moho under an orogen's flank dips at tens of degrees, not as a step. Over
/// 40 km the full 35 km excess of a 70 km wedge falls at about 0.9 km of crust
/// per km, no steeper than the wedge's own fall toward its front over its
/// outer half (35 km over 20-60 km at the width caps), and at most about 4.4
/// km across one coarse cell (4 km at the default size), so upsampling leaves
/// no wedge-thick crust on the unthickened cells beside it.
const WEDGE_SIDE_TAPER_M: f64 = 40_000.0;
/// Most upper-plate shortening a cell records (km); the wedge width reaches
/// its cap long before.
pub(super) const SHORTENING_MAX_KM: f64 = 10_000.0;
/// Basins (rifts, back-arc basins and wedge forelands) approach this multiple
/// of the platform cover (KTD13).
const BASIN_COVER_FACTOR: f64 = 2.0;
/// Continental crust this far below the reference thickness is a basin for
/// the cover.
const BASIN_DEPTH_M: f64 = 1000.0;
/// Crust this far above the reference thickness erodes its cover at the full
/// rate and gains none (about 1.4 km of elevation).
const HINTERLAND_EXCESS_M: f64 = 10_000.0;
const STRAIN_MIN: f64 = -1.0;
const STRAIN_MAX: f64 = 4.0;

/// Per-step inputs shared by the rules.
pub(super) struct StepCtx {
    pub(super) n: usize,
    /// Side of one coarse cell in metres.
    pub(super) cell_m: f64,
    /// History time at the start of the step (Myr).
    pub(super) t: f64,
    /// Step length (Myr).
    pub(super) dt: f64,
}

impl StepCtx {
    /// History time at the end of the step: the time stamped into plate memory.
    fn t_end(&self) -> f64 {
        self.t + self.dt
    }
}

/// Boundary classification of one composite (see `history::classify`).
pub(super) struct Boundaries {
    pub(super) kind: Vec<u8>,
    /// mm/yr, positive converges.
    pub(super) closing: Vec<f64>,
    /// mm/yr, positive left-lateral.
    pub(super) shear: Vec<f64>,
    /// The other plate across the boundary (lowest rank among differing
    /// 4-neighbours); meaningless where `kind` is interior.
    pub(super) other: Vec<u8>,
}

/// An episode still open: its pair had contact within `EPISODE_GAP_MYR`.
struct Open {
    kind: EventKind,
    plates: (u8, u8),
    /// Index into `Episodes::events`.
    event: usize,
    /// End time of the last step with contact (Myr).
    last_t: f64,
    /// Half-width added to the base collision zone by critical-taper widening
    /// (m); 0.0 for a new episode.
    widen_m: f64,
}

/// The episode book: steps of contact of one kind between one plate pair, with
/// gaps of at most `EPISODE_GAP_MYR`, are one event (RESEARCH Pattern 4).
pub(super) struct Episodes {
    events: Vec<Event<u16>>,
    open: Vec<Open>,
    /// Episodes that found the log full and reused an existing id.
    reused: u32,
    /// Most events the log holds (`MAX_EVENTS` per tile, `MAX_WORLD_EVENTS`
    /// on the world).
    cap: usize,
}

impl Default for Episodes {
    /// The per-tile book, capped at `MAX_EVENTS`.
    fn default() -> Self {
        Episodes::with_cap(MAX_EVENTS)
    }
}

impl Episodes {
    /// An empty book holding at most `cap` events (1..=`MAX_WORLD_EVENTS`).
    pub(super) fn with_cap(cap: usize) -> Self {
        debug_assert!((1..=MAX_WORLD_EVENTS).contains(&cap));
        Episodes {
            events: Vec::new(),
            open: Vec::new(),
            reused: 0,
            cap,
        }
    }

    /// Records a contact of `kind` between `plates` during the step [t0, t1] at
    /// `rate` mm/yr and returns the id of its event: the open episode is extended,
    /// or a new one opens with the next id (capped at the book's `cap`).
    pub(super) fn contact(
        &mut self,
        kind: EventKind,
        plates: (u8, u8),
        (t0, t1): (f64, f64),
        rate: f64,
    ) -> u16 {
        let event = match self
            .open
            .iter_mut()
            .find(|o| o.kind == kind && o.plates == plates)
        {
            Some(o) => {
                o.last_t = t1;
                o.event
            }
            None => {
                let event = self.open_event(kind, plates, t0);
                self.open.push(Open {
                    kind,
                    plates,
                    event,
                    last_t: t1,
                    widen_m: 0.0,
                });
                event
            }
        };
        let e = &mut self.events[event];
        e.t_end_myr = e.t_end_myr.max(t1);
        e.peak_rate_mm_yr = e.peak_rate_mm_yr.max(rate);
        e.id
    }

    /// Logs an episode that ended before the history began, from `t_start` to
    /// `t_end` (both negative Myr), and returns its id. It is never open, so no
    /// later `contact` extends it; later steps can only restamp the cells that
    /// carry its id.
    pub(super) fn seed(
        &mut self,
        kind: EventKind,
        plates: (u8, u8),
        (t_start, t_end): (f64, f64),
    ) -> u16 {
        debug_assert!(t_start <= t_end);
        let event = self.open_event(kind, plates, t_start);
        self.events[event].t_end_myr = t_end;
        self.events[event].id
    }

    /// Index of the event a new episode writes to: a new event while the log has
    /// room, else the reused one (Pitfall 10).
    fn open_event(&mut self, kind: EventKind, plates: (u8, u8), t0: f64) -> usize {
        if self.events.len() < self.cap {
            self.events.push(Event {
                id: (self.events.len() + 1) as u16,
                kind,
                plates,
                t_start_myr: t0,
                t_end_myr: t0,
                peak_rate_mm_yr: 0.0,
            });
            return self.events.len() - 1;
        }
        self.reused = self.reused.saturating_add(1);
        let newest = |same: &dyn Fn(&Event<u16>) -> bool| self.events.iter().rposition(same);
        newest(&|e| e.kind == kind && e.plates == plates)
            .or_else(|| newest(&|e| e.kind == kind))
            .unwrap_or(self.cap - 1)
    }

    /// Closes every episode whose last contact ended more than `EPISODE_GAP_MYR`
    /// before `t` (the end of the step just run).
    pub(super) fn end_step(&mut self, t: f64) {
        self.open.retain(|o| t - o.last_t <= EPISODE_GAP_MYR);
    }

    /// How long (Myr) the open episode of `kind` between `plates` has run at
    /// time `t`; 0.0 when no such episode is open.
    fn duration(&self, kind: EventKind, plates: (u8, u8), t: f64) -> f64 {
        self.open
            .iter()
            .find(|o| o.kind == kind && o.plates == plates)
            .map_or(0.0, |o| (t - self.events[o.event].t_start_myr).max(0.0))
    }

    /// Widening (m) of the open episode of `kind` between `plates`; 0.0 when no
    /// such episode is open.
    fn widening(&self, kind: EventKind, plates: (u8, u8)) -> f64 {
        self.open
            .iter()
            .find(|o| o.kind == kind && o.plates == plates)
            .map_or(0.0, |o| o.widen_m)
    }

    /// Adds `dm` to the widening of the open episode of `kind` between `plates`,
    /// clamped to `max_m`; does nothing when no such episode is open.
    fn widen(&mut self, kind: EventKind, plates: (u8, u8), dm: f64, max_m: f64) {
        if let Some(o) = self
            .open
            .iter_mut()
            .find(|o| o.kind == kind && o.plates == plates)
        {
            o.widen_m = (o.widen_m + dm).min(max_m);
        }
    }

    /// The downgoing plate of the open Subduction episode between plates `a` and
    /// `b` (either order), so a trench keeps its polarity while it lasts.
    fn open_downgoing(&self, a: u8, b: u8) -> Option<u8> {
        self.open
            .iter()
            .find(|o| o.kind == EventKind::Subduction && (o.plates == (a, b) || o.plates == (b, a)))
            .map(|o| o.plates.0)
    }

    /// Episodes that found the log at its `cap` and reused an existing id; 0
    /// means every event id names its own episode.
    pub(super) fn reused(&self) -> u32 {
        self.reused
    }

    /// The per-tile log: its ids fit the per-tile u8 (`MAX_EVENTS`).
    pub(super) fn into_events(self) -> Vec<Event> {
        self.events
            .into_iter()
            .map(|e| Event {
                id: u8::try_from(e.id).expect("a per-tile log holds at most 255 events"),
                kind: e.kind,
                plates: e.plates,
                t_start_myr: e.t_start_myr,
                t_end_myr: e.t_end_myr,
                peak_rate_mm_yr: e.peak_rate_mm_yr,
            })
            .collect()
    }

    /// The world log, with u16 ids.
    pub(super) fn into_world_events(self) -> Vec<Event<u16>> {
        self.events
    }
}

/// One front: its plate pair, cell count and summed closing rate.
struct Front {
    plates: (u8, u8),
    cells: usize,
    closing: f64,
}

impl Front {
    fn rate(&self) -> f64 {
        self.closing / self.cells as f64
    }
}

/// The fronts of one setting on one composite: the front cells (`mask`), the
/// front each front cell belongs to (`front_at`, `usize::MAX` elsewhere) and the
/// fronts in order of first sight in row-major order.
struct Fronts {
    mask: Vec<bool>,
    front_at: Vec<usize>,
    list: Vec<Front>,
    /// The fronts lie on the wrapped world: windows around a front cell wrap
    /// across the seam instead of stopping at the box edge.
    wrapped: bool,
}

impl Fronts {
    fn new(n: usize, wrapped: bool) -> Fronts {
        Fronts {
            mask: vec![false; n * n],
            front_at: vec![usize::MAX; n * n],
            list: Vec::new(),
            wrapped,
        }
    }

    /// Adds front cell `c` of the pair `plates` with closing rate `closing`.
    fn add(&mut self, c: usize, plates: (u8, u8), closing: f64) {
        let f = match self.list.iter().position(|f| f.plates == plates) {
            Some(f) => f,
            None => {
                self.list.push(Front {
                    plates,
                    cells: 0,
                    closing: 0.0,
                });
                self.list.len() - 1
            }
        };
        self.list[f].cells += 1;
        self.list[f].closing += closing.max(0.0);
        self.mask[c] = true;
        self.front_at[c] = f;
    }

    /// Drops fronts with fewer than `MIN_FRONT_CELLS` cells (aliasing specks) and
    /// renumbers the rest in order.
    fn prune(mut self) -> Fronts {
        let mut index = vec![usize::MAX; self.list.len()];
        let mut kept = Vec::new();
        for (f, front) in self.list.into_iter().enumerate() {
            if front.cells >= MIN_FRONT_CELLS {
                index[f] = kept.len();
                kept.push(front);
            }
        }
        for (m, at) in self.mask.iter_mut().zip(self.front_at.iter_mut()) {
            if *m {
                *at = index[*at];
                *m = *at != usize::MAX;
            }
        }
        self.list = kept;
        self
    }

    /// Logs every front as a contact of `kind` and returns the event ids.
    fn contacts(&self, kind: EventKind, ctx: &StepCtx, book: &mut Episodes) -> Vec<u16> {
        self.list
            .iter()
            .map(|f| book.contact(kind, f.plates, (ctx.t, ctx.t_end()), f.rate()))
            .collect()
    }
}

/// The 4-neighbours of cell `c`, in the fixed order E, S, W, N: in-grid only
/// per tile, and across the seam too on the `wrapped` world.
fn neighbours(n: usize, c: usize, wrapped: bool) -> impl Iterator<Item = usize> {
    let (i, j) = ((c % n) as i64, (c / n) as i64);
    let [w, e, north, south] = torus::neighbours4(c, n);
    [(1i64, 0i64), (0, 1), (-1, 0), (0, -1)]
        .into_iter()
        .zip([e, south, w, north])
        .filter_map(move |((di, dj), nc)| {
            let (ni, nj) = (i + di, j + dj);
            (wrapped || (ni >= 0 && nj >= 0 && ni < n as i64 && nj < n as i64)).then_some(nc)
        })
}

/// The rows (or columns) of a window of half-side `r` around row `c`, in
/// unwrapped coordinates: clipped to the grid per tile, and running across
/// the seam on the `wrapped` world (`wrap_index` maps them back).
fn window(c: i64, r: i64, n: usize, wrapped: bool) -> std::ops::RangeInclusive<i64> {
    if wrapped {
        c - r..=c + r
    } else {
        (c - r).max(0)..=(c + r).min(n as i64 - 1)
    }
}

/// The grid row (or column) of unwrapped coordinate `k` (`window`), which
/// lies less than one grid side outside the grid.
fn wrap_index(k: i64, n: usize) -> usize {
    let side = n as i64;
    debug_assert!(-side <= k && k < 2 * side, "{k} is more than a side out");
    (if k < 0 {
        k + side
    } else if k >= side {
        k - side
    } else {
        k
    }) as usize
}

/// One plate-memory update.
struct Touch {
    plate: usize,
    /// Raster index in the plate.
    l: usize,
    /// Thickness change (m).
    add: f64,
    /// Strain change (shortening positive).
    strain: f64,
    /// The event id to stamp and the front's strike in global axial degrees
    /// (`None`: thickness and strain only).
    stamp: Option<(u16, f64)>,
    /// Deformation that does not restamp the cell: a positive `add` records the
    /// step end in `deform_t`, so `relax` leaves the gain for this step.
    hold: bool,
    /// Belt position and fill a collision stamp records (KTD16; `None`:
    /// leave them).
    belt: Option<(f64, f64)>,
}

/// Applies `touches` in (plate, raster index) order, once per local cell (the first
/// in row-major global order wins when rotation maps two global cells to one local
/// cell): adds the thickness change (capped at `MAX_THICKNESS_M`) and the strain
/// change (clamped to the layer range), and stamps the event id, orogeny code,
/// step end time and the strike as the fold angle in the plate's frame. A held
/// touch with a positive thickness change records the step end time as the
/// cell's deformation time. Returns the thickness added, metres x raster
/// cells, after the cap (a measurement).
fn stamp(plates: &mut [Plate], mut touches: Vec<Touch>, code: u8, t: f64) -> f64 {
    // Stable sort: equal keys keep row-major order, so dedup keeps the first.
    touches.sort_by_key(|tc| (tc.plate, tc.l));
    touches.dedup_by_key(|tc| (tc.plate, tc.l));
    let mut added = 0.0;
    for tc in touches {
        let fold = tc
            .stamp
            .map(|(_, strike)| plates[tc.plate].axial_to_body(strike));
        let (l, local) = (tc.l, &mut plates[tc.plate].local);
        let was = local.thickness[l];
        local.thickness[l] = (was + tc.add).min(MAX_THICKNESS_M);
        added += local.thickness[l] - was;
        local.strain[l] = accumulate(local.strain[l], tc.strain);
        if tc.hold && tc.add > 0.0 {
            local.deform_t[l] = t;
        }
        if let (Some((id, _)), Some(fold)) = (tc.stamp, fold) {
            local.event[l] = id;
            local.orogeny[l] = code;
            local.orogeny_t[l] = t;
            local.fold[l] = fold;
            if let Some((pos, fill)) = tc.belt {
                local.belt_pos[l] = pos;
                local.belt_fill[l] = fill;
            }
        }
    }
    added
}

/// Adds a strain increment to a cell's record, clamped to the layer range. An
/// increment of the opposite sense first releases the record (inversion: a rift
/// through an orogen collapses its shortening, a collision closing a rifted margin
/// undoes its extension), so the sign of the record is the sense of the last
/// straining episode and agrees with the cell's orogeny memory.
fn accumulate(strain: f64, inc: f64) -> f64 {
    let kept = if inc > 0.0 {
        strain.max(0.0)
    } else if inc < 0.0 {
        strain.min(0.0)
    } else {
        strain
    };
    (kept + inc).clamp(STRAIN_MIN, STRAIN_MAX)
}

/// Local strike of every front cell in global axial degrees from +x toward +z
/// (0 off the fronts): the principal axis of the cells of the same front within
/// `FRONT_STRIKE_CELLS`. A zone cell takes the strike at its nearest front cell, so
/// folds run along the front even past the end of a short suture, where the
/// perpendicular to the distance gradient would wrap them around it. An isolated
/// cell has no axis and gets 0 (atan2(0, 0)).
fn front_strikes(fr: &Fronts, n: usize, wanted: &[bool]) -> Vec<f64> {
    strikes_where(fr, n, wanted, |c| front_strike(fr, n, c))
}

/// `strike` at every front cell of `fr` that `wanted` marks (0 elsewhere): a
/// rule asks only for the front cells that are the nearest front cell of a
/// cell it stamps. Each cell reads only shared inputs, so rows run on threads.
fn strikes_where(
    fr: &Fronts,
    n: usize,
    wanted: &[bool],
    strike: impl Fn(usize) -> f64 + Sync,
) -> Vec<f64> {
    let mut out = vec![0.0; n * n];
    crate::par::fill_runs(
        &mut out,
        n,
        || (),
        |(), row, strikes| {
            for (i, out) in strikes.iter_mut().enumerate() {
                let c = row * n + i;
                if fr.mask[c] && wanted[c] {
                    *out = strike(c);
                }
            }
        },
    );
    out
}

/// The strike-stamping touches of a rule with each touch's nearest front cell
/// (`usize::MAX` for a touch that stamps nothing): the strikes are filled in
/// once the rule knows which front cells it needs (`strikes_where`).
fn fill_strikes(touches: &mut [Touch], sites: &[usize], strikes: &[f64]) {
    for (tc, &s) in touches.iter_mut().zip(sites) {
        if let Some((_, strike)) = &mut tc.stamp {
            *strike = strikes[s];
        }
    }
}

/// The front cells `sites` names (`usize::MAX` for none), as a mask.
fn wanted_sites(sites: &[usize], n: usize) -> Vec<bool> {
    let mut wanted = vec![false; n * n];
    for &s in sites.iter().filter(|&&s| s != usize::MAX) {
        wanted[s] = true;
    }
    wanted
}

/// `front_strikes` at front cell `c`.
fn front_strike(fr: &Fronts, n: usize, c: usize) -> f64 {
    let r = FRONT_STRIKE_CELLS;
    let (ci, cj) = ((c % n) as i64, (c / n) as i64);
    // The same front's cells within the reach, in row-major order, in
    // unwrapped coordinates.
    let cells = || {
        window(cj, r, n, fr.wrapped).flat_map(move |j| {
            window(ci, r, n, fr.wrapped).filter_map(move |i| {
                let o = wrap_index(j, n) * n + wrap_index(i, n);
                let near = (i - ci).pow(2) + (j - cj).pow(2) <= r * r;
                (near && fr.mask[o] && fr.front_at[o] == fr.front_at[c])
                    .then_some((i as f64, j as f64))
            })
        })
    };
    let (mut count, mut sx, mut sz) = (0usize, 0.0, 0.0);
    for (x, z) in cells() {
        count += 1;
        sx += x;
        sz += z;
    }
    let (mx, mz) = (sx / count as f64, sz / count as f64);
    let (mut sxx, mut szz, mut sxz) = (0.0, 0.0, 0.0);
    for (x, z) in cells() {
        sxx += (x - mx) * (x - mx);
        szz += (z - mz) * (z - mz);
        sxz += (x - mx) * (z - mz);
    }
    wrap_axial(0.5 * libm::atan2(2.0 * sxz, sxx - szz).to_degrees())
}

/// A suture with fewer cells than this within twice `FRONT_STRIKE_CELLS` is a
/// contact, not a line: two continents touching at a corner. (The tip of a long
/// suture still has about 2 x 2 x `FRONT_STRIKE_CELLS` cells in that reach.)
const SHORT_SUTURE_CELLS: usize = 10;

/// Strike of the suture at every collision front cell, in global axial degrees
/// (0 off the fronts): the principal axis of every suture cell of the front's
/// plate pair within `FRONT_STRIKE_CELLS`, where a suture cell is continental
/// crust of one plate of the pair with a continental 8-neighbour on the other.
/// `front_strikes` would read only the front's own cells, the convergent ones,
/// and along an oblique suture those are a scattered subset: the boundary
/// normal follows the raster's stair steps, so cells of one suture classify as
/// convergent, transform and divergent in turn, and the axis of the few
/// convergent ones in reach is noise. (Reading the nearest suture cell of any
/// pair instead was measured and is worse: at a junction it mixes sutures.)
///
/// A contact of fewer than `SHORT_SUTURE_CELLS` cells has no axis: the
/// principal axis of a 2 x 2 block is arbitrary. There folds run across the
/// line between the two plates' continental crust within twice the reach, the
/// direction the two blocks meet in.
fn suture_strikes(fr: &Fronts, comp: &Composite, n: usize, wanted: &[bool]) -> Vec<f64> {
    strikes_where(fr, n, wanted, |c| suture_strike(fr, comp, n, c))
}

/// `suture_strikes` at front cell `c`.
fn suture_strike(fr: &Fronts, comp: &Composite, n: usize, c: usize) -> f64 {
    let side = n as i64;
    let wrapped = fr.wrapped;
    let continental_of = |i: i64, j: i64, plate: u8| {
        (wrapped || (i >= 0 && j >= 0 && i < side && j < side)) && {
            let o = wrap_index(j, n) * n + wrap_index(i, n);
            comp.plate_id[o] == plate && comp.crust_type[o] == CONTINENTAL
        }
    };
    let r = FRONT_STRIKE_CELLS;
    {
        let (a, b) = fr.list[fr.front_at[c]].plates;
        let (ci, cj) = ((c % n) as i64, (c / n) as i64);
        // Suture cells within the reach, the count within twice the reach, and
        // the sums (x, z, count) of each plate's continental cells there.
        let mut cells = Vec::new();
        let mut in_wide_reach = 0usize;
        let mut crust = [(0.0, 0.0, 0.0); 2];
        for j in window(cj, 2 * r, n, wrapped) {
            for i in window(ci, 2 * r, n, wrapped) {
                let d2 = (i - ci).pow(2) + (j - cj).pow(2);
                if d2 > 4 * r * r {
                    continue;
                }
                let (which, other) = if continental_of(i, j, a) {
                    (0, b)
                } else if continental_of(i, j, b) {
                    (1, a)
                } else {
                    continue;
                };
                crust[which].0 += i as f64;
                crust[which].1 += j as f64;
                crust[which].2 += 1.0;
                let on_suture = (-1..=1)
                    .flat_map(|dj| (-1..=1).map(move |di| (di, dj)))
                    .any(|(di, dj)| continental_of(i + di, j + dj, other));
                if on_suture {
                    in_wide_reach += 1;
                    if d2 <= r * r {
                        cells.push((i as f64, j as f64));
                    }
                }
            }
        }
        if in_wide_reach < SHORT_SUTURE_CELLS {
            // A front cell is continental crust of one plate with a continental
            // neighbour on the other, so both plates have cells in reach.
            let [(ax, az, an), (bx, bz, bn)] = crust;
            let across = libm::atan2(bz / bn - az / an, bx / bn - ax / an);
            return wrap_axial(across.to_degrees() + 90.0);
        }
        let count = cells.len() as f64;
        let mx = cells.iter().map(|p| p.0).sum::<f64>() / count;
        let mz = cells.iter().map(|p| p.1).sum::<f64>() / count;
        let (mut sxx, mut szz, mut sxz) = (0.0, 0.0, 0.0);
        for (x, z) in cells {
            sxx += (x - mx) * (x - mx);
            szz += (z - mz) * (z - mz);
            sxz += (x - mx) * (z - mz);
        }
        wrap_axial(0.5 * libm::atan2(2.0 * sxz, sxx - szz).to_degrees())
    }
}

/// Collision parameters (`TectonicsParams` fields in f64).
pub(super) struct CollisionParams {
    /// Base half-width of the thickened zone either side of the suture (m),
    /// before critical-taper widening.
    pub(super) zone_m: f64,
    /// Multiplier on `COLLISION_M_PER_KM`.
    pub(super) thickening: f64,
    /// Reference continental thickness (m): rifted crust in the zone is restored
    /// toward it, and only crust above it carries the collision memory.
    pub(super) base_m: f64,
    /// Domain-relative bound on the widened half-width (m), never below `zone_m`.
    pub(super) zone_max_m: f64,
    /// Chance that a collision is the plateau kind, and the hash key (seed,
    /// continent cell) its draw uses.
    pub(super) plateau_chance: f64,
    pub(super) key: (u64, (i32, i32)),
    /// Whether the rule thickens the belt itself: the nominal closing rate
    /// times the step (and the restore of rifted crust toward `base_m`), the
    /// stand-in for the convergence of plates the wall rule stopped. True on
    /// the per-tile path and under `history.contact = legacy`; false under
    /// the proportional contact rule, where the plates' realised convergence
    /// already overlaps their continents and `contact::thicken` puts the
    /// consumed volume back near the contact, so the belt is thickened once.
    /// When false the rule still finds the fronts, logs the episodes and
    /// stamps the collision memory and strain on the crust the overlap
    /// thickened above `base_m`; it adds no thickness and never widens.
    pub(super) nominal_thickening: bool,
}

/// Continent-continent collision (findings section 2). The suture front is every
/// convergent boundary cell of continental crust with a continental 8-neighbour
/// (corner contact included) on the other plate. Each front's pair is a Collision contact. Continental cells of
/// either plate of the pair within the front's half-width W of that front (exact
/// Euclidean distance on the coarse composite) thicken by the pair's mean closing
/// rate x step x `COLLISION_M_PER_KM` x `thickening` x `zone_m` / W, tapered by
/// w = smoothstep(1 - d / W), and never above the tapered ceiling `base_m` +
/// (`MAX_THICKNESS_M` - `base_m`) x w, so the belt falls off toward the zone edge
/// rather than saturating into a plateau. Crust thinner than `base_m` (a rifted
/// margin closing again, the Wilson cycle) is first restored toward it by the
/// same taper, since shortening stacks the stretched margin.
///
/// W starts at `zone_m`. Thickening the ceiling clips is not lost: at the
/// gravitational thickness limit an orogen grows outward as a plateau (critical
/// taper; 01.2-CRITICAL-TAPER-RESEARCH.md P3/P4). After each step the clipped
/// share of a front's thickening times the base rule's excess area per step,
/// divided by `MAX_THICKNESS_M` - `base_m`, widens the open episode's W by mass
/// balance, up to `zone_max_m`; the factor `zone_m` / W spreads the same flux over
/// the wider profile, so widening is linear. W resets to `zone_m` when the
/// episode closes.
///
/// Within `zone_m`, cells that end above `base_m` take the event id, orogeny code
/// 1, the step end time and the local suture strike as their fold angle, so
/// collision memory always marks thickened crust, and shorten by the step's
/// convergence over W with the same taper (strain). Beyond `zone_m` a cell takes
/// that memory only once it ends `WIDENED_STAMP_EXCESS_M` above `base_m`, so the
/// widened band does not erase older records; an unstamped band cell keeps its
/// older `orogeny_t`, so `relax` decays the excess it gains. The overlap rule in
/// `plates::resolve` still consumes the loser's cells.
///
/// A stamped cell also records its position across the belt and its fill
/// (KTD16): `belt_pos` is its distance from the suture over the farthest
/// distance its front stamped on the cell's plate this step (0 at the suture,
/// 1 at the outermost stamped cell, so a widened belt's edge is 1 and each
/// flank is measured on its own), and `belt_fill` is its excess over `base_m`
/// as a share of the local ceiling's excess, clamped to 0..=1. Both are set
/// after the cell loop and carried with the plate like `shortening_km`.
///
/// Returns the collision zone of the step: every composite cell the rule
/// thickened or restored (true), so back-arc extension leaves crust that a
/// collision is shortening alone.
pub(super) fn collision(
    plates: &mut [Plate],
    comp: &Composite,
    bounds: &Boundaries,
    ctx: &StepCtx,
    p: &CollisionParams,
    book: &mut Episodes,
) -> Vec<bool> {
    collision_measured(plates, comp, bounds, ctx, p, book).0
}

/// [`collision`] that also returns the thickness it added, metres x raster
/// cells (after the `MAX_THICKNESS_M` cap): a measurement only, the same
/// arithmetic in the same order.
pub(super) fn collision_measured(
    plates: &mut [Plate],
    comp: &Composite,
    bounds: &Boundaries,
    ctx: &StepCtx,
    p: &CollisionParams,
    book: &mut Episodes,
) -> (Vec<bool>, f64) {
    let n = ctx.n;
    let mut touched = vec![false; n * n];
    let mut fr = Fronts::new(n, comp.wrapped);
    for c in 0..n * n {
        if bounds.kind[c] != CONVERGENT || comp.crust_type[c] != CONTINENTAL {
            continue;
        }
        let (own, other) = (comp.plate_id[c], bounds.other[c]);
        // Corner contact counts: `Plate::wall_scale` can halt a plate whose crust
        // meets the other continent only diagonally, and a plate steered
        // straight home would then never form a front.
        let (i, j) = ((c % n) as i64, (c / n) as i64);
        let mut touching = false;
        for nj in window(j, 1, n, comp.wrapped) {
            for ni in window(i, 1, n, comp.wrapped) {
                let nc = wrap_index(nj, n) * n + wrap_index(ni, n);
                touching |= comp.plate_id[nc] == other && comp.crust_type[nc] == CONTINENTAL;
            }
        }
        if !touching {
            continue;
        }
        fr.add(c, (own.min(other), own.max(other)), bounds.closing[c]);
    }
    let fr = fr.prune();
    if fr.list.is_empty() {
        return (touched, 0.0);
    }
    let ids = fr.contacts(EventKind::Collision, ctx, book);
    let fronts = &fr.list;
    // Half-widths at the start of the step; widening is applied after the cell
    // loop so every cell sees the same zone whatever the front order.
    let zone_m: Vec<f64> = fronts
        .iter()
        .map(|f| (p.zone_m + book.widening(EventKind::Collision, f.plates)).min(p.zone_max_m))
        .collect();
    let zone_cells: Vec<f64> = zone_m.iter().map(|z| z / ctx.cell_m).collect();
    let base_cells = p.zone_m / ctx.cell_m;
    // Some collisions grow a plateau behind the range (Tibet behind the
    // Himalaya): the strength-controlled kind of orogen (Wolf et al. 2022,
    // type 1; findings section 4). A wide plateau forms where the crust of one
    // plate is weak and stays a narrow high wedge where it is strong (Chen et
    // al. 2017), so the kind is a property of the plate pair: with hashed
    // chance `plateau_chance` one of the two plates, also hashed, is weak.
    // Only a front at least as long as its belt is wide grows one. On the weak
    // plate the zone widens by up to `PLATEAU_WIDEN` and its inner part fills
    // level at `PLATEAU_HEIGHT` of the crest, as the collision ages from
    // `PLATEAU_FROM_MYR` to `PLATEAU_FULL_MYR`. Per front: (growth 0..=1, weak
    // plate).
    let plateau: Vec<(f64, u8)> = fronts
        .iter()
        .map(|f| {
            let (seed, k) = p.key;
            let (a, b) = f.plates;
            let h = hash(
                seed,
                SALT_PLATEAU,
                k.0,
                k.1,
                (u64::from(a) << 8) | u64::from(b),
            );
            let weak = if splitmix64(h) & 1 == 0 { a } else { b };
            if f64::from(unit_f32(h)) >= p.plateau_chance || (f.cells as f64) < 2.0 * base_cells {
                return (0.0, weak);
            }
            let age = book.duration(EventKind::Collision, f.plates, ctx.t);
            let grown =
                smoothstep((age - PLATEAU_FROM_MYR) / (PLATEAU_FULL_MYR - PLATEAU_FROM_MYR));
            (grown, weak)
        })
        .collect();
    let reach = zone_cells
        .iter()
        .zip(&plateau)
        .map(|(z, (grown, _))| z * (1.0 + PLATEAU_WIDEN * grown))
        .fold(0.0, f64::max);
    let (dist, site) = front_transform(comp, &fr.mask, n, reach);
    // Per-front nominal and clipped thickening, summed in row-major order.
    let mut raw = vec![0.0; fronts.len()];
    let mut clipped = vec![0.0; fronts.len()];
    // Farthest stamped distance (cells) per front and plate (KTD16), and the
    // front of each touch, so belt positions are set after the cell loop.
    let mut extent = vec![0.0f64; fronts.len() * PLATE_SLOTS];
    let mut touch_front = Vec::new();
    let mut touch_site = Vec::new();
    let mut touches = Vec::new();
    for c in 0..n * n {
        let d = dist[c];
        if d >= reach || comp.crust_type[c] != CONTINENTAL || comp.local[c] == NO_CELL {
            continue;
        }
        let f = fr.front_at[site[c]];
        let (grown, weak) = plateau[f];
        let pl = if comp.plate_id[c] == weak { grown } else { 0.0 };
        let zone = zone_cells[f] * (1.0 + PLATEAU_WIDEN * pl);
        if d >= zone {
            continue;
        }
        // Continental crust of any plate inside the zone thickens: a third
        // plate sutured to the colliding pair is part of the same belt, and
        // leaving it out cuts the belt off in a cliff along its boundary.
        let (plate, l) = (usize::from(comp.plate_id[c]), comp.local[c]);
        let w = smoothstep(1.0 - d / zone);
        let now = plates[plate].local.thickness[l];
        // Nominal convergence this step in km (mm/yr x Myr).
        let shortening_km = fronts[f].rate() * ctx.dt;
        // The plateau's share of the crest: level where the zone weight is at
        // least `PLATEAU_EDGE`, falling to nothing at the zone edge.
        let top = pl * PLATEAU_HEIGHT * smoothstep((w / PLATEAU_EDGE).min(1.0));
        // The ceiling tapers with the zone weight too, so repeated steps build a
        // belt that falls off toward the zone edge; only a plateau levels off,
        // below the crest.
        let ceiling = p.base_m + (MAX_THICKNESS_M - p.base_m) * (w * w).max(top);
        // Thinned (rifted) crust is restored toward a thickness that rises with
        // the zone weight from `RESTORE_FLOOR_M` at the zone edge to `base_m`
        // from half weight inward. Restoring toward `base_m` everywhere
        // saturates over the steps and leaves a step in thickness at the zone
        // edge, a cliff where that edge is a rifted coast.
        let restore_to = RESTORE_FLOOR_M + (p.base_m - RESTORE_FLOOR_M) * (2.0 * w).min(1.0);
        let restore = (restore_to - now).max(0.0);
        // The base flux spread over the critical-taper widened profile; the
        // factor is exactly 1.0 while unwidened, and without it flux would grow
        // with width. A plateau thickens level at its share of the crest rate.
        let short =
            shortening_km * COLLISION_M_PER_KM * p.thickening * w.max(top) * (p.zone_m / zone_m[f]);
        // Under the proportional contact rule the overlap thickening is the
        // belt's only volume (`CollisionParams::nominal_thickening`).
        let (restore, short) = if p.nominal_thickening {
            (restore, short)
        } else {
            (0.0, 0.0)
        };
        let room = (ceiling - now).max(0.0);
        let add = (restore + short).min(room);
        raw[f] += short;
        // `short` is never negative: `Fronts::add` sums only positive closing.
        clipped[f] += (restore + short - room).clamp(0.0, short);
        // Strain goes with the collision memory: crust still below `base_m` is a
        // rifted margin being restored and keeps its rift record.
        let stamped = if d < base_cells {
            now + add > p.base_m
        } else {
            now + add >= p.base_m + WIDENED_STAMP_EXCESS_M
        };
        touched[c] = true;
        // KTD16: a stamp records the cell's distance (turned into a position
        // after the loop) and how full its crust is against the ceiling here.
        let belt = stamped.then(|| {
            let slot = f * PLATE_SLOTS + plate;
            extent[slot] = extent[slot].max(d);
            let cap = ceiling - p.base_m;
            let fill = if cap > 0.0 {
                ((now + add - p.base_m) / cap).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (d, fill)
        });
        touch_front.push(f);
        touch_site.push(if stamped { site[c] } else { usize::MAX });
        touches.push(Touch {
            plate,
            l,
            add,
            strain: if stamped {
                shortening_km * 1000.0 / zone_m[f] * w
            } else {
                0.0
            },
            stamp: stamped.then_some((ids[f], 0.0)),
            hold: false,
            belt,
        });
    }
    // Position across the belt: distance from the suture over the front's
    // stamped extent on the cell's plate, so the outermost stamped cell of a
    // widened belt is 1 and each flank is measured on its own.
    for (tc, &f) in touches.iter_mut().zip(&touch_front) {
        if let Some((d, fill)) = tc.belt {
            let far = extent[f * PLATE_SLOTS + tc.plate];
            let pos = if far > 0.0 { (d / far).min(1.0) } else { 0.0 };
            tc.belt = Some((pos, fill));
        }
    }
    for (f, front) in fronts.iter().enumerate() {
        if raw[f] > 0.0 {
            // The base rule's excess area per unit strike this step, both sides.
            let flux = front.rate() * ctx.dt * COLLISION_M_PER_KM * p.thickening * p.zone_m;
            let dm = clipped[f] / raw[f] * flux / (MAX_THICKNESS_M - p.base_m);
            book.widen(
                EventKind::Collision,
                front.plates,
                dm,
                p.zone_max_m - p.zone_m,
            );
        }
    }
    let strikes = suture_strikes(&fr, comp, n, &wanted_sites(&touch_site, n));
    fill_strikes(&mut touches, &touch_site, &strikes);
    let added = stamp(plates, touches, EventKind::Collision.code(), ctx.t_end());
    (touched, added)
}

/// Accretion parameters (`TectonicsParams` fields in f64, metres).
pub(super) struct AccretionParams {
    /// Oceanic crust thicker than this (an island arc or plateau) is a terrane.
    pub(super) thickness_m: f64,
    /// Reach of an island-arc terrane from its contact (the collision zone).
    pub(super) zone_m: f64,
    /// Island-arc cells closer than this many cells to the domain border stay
    /// oceanic: continental crust keeps out of the edge band.
    pub(super) band: f64,
}

/// Terrane accretion (D-02, D-03; findings section 2). A terrane is a
/// microcontinent cell (continental crust of the microplate) or oceanic crust
/// thicker than `thickness_m`. Where non-terrane continental crust of plate A
/// touches a terrane cell of plate B across a convergent boundary, the pair (A, B)
/// is an Accretion contact and the terrane docks instead of being consumed: a
/// microcontinent joins A as one block with its whole microplate, and an island
/// arc joins A with its terrane cells connected to the contact within `zone_m`
/// and at least `band` cells from the domain border.
/// Docked terrane cells become continental crust with their thickness kept and
/// take the event id, orogeny code 5 and the step end time. A microplate left
/// with no cells is removed. Returns whether any plate changed, so the history
/// rebuilds the composite.
pub(super) fn accretion(
    plates: &mut [Plate],
    comp: &Composite,
    bounds: &Boundaries,
    ctx: &StepCtx,
    p: &AccretionParams,
    book: &mut Episodes,
) -> bool {
    let n = ctx.n;
    let terrane: Vec<bool> = (0..n * n)
        .map(|c| match comp.crust_type[c] {
            CONTINENTAL => plates[usize::from(comp.plate_id[c])].micro,
            _ => comp.thickness[c] > p.thickness_m,
        })
        .collect();
    let mut fr = Fronts::new(n, comp.wrapped);
    for c in 0..n * n {
        if comp.crust_type[c] != CONTINENTAL || terrane[c] {
            continue;
        }
        let own = comp.plate_id[c];
        for nc in neighbours(n, c, comp.wrapped) {
            let other = comp.plate_id[nc];
            let converging = bounds.kind[c] == CONVERGENT || bounds.kind[nc] == CONVERGENT;
            if other != own && terrane[nc] && converging && !fr.mask[nc] {
                fr.add(nc, (own, other), bounds.closing[nc]);
            }
        }
    }
    // Not pruned: a terrane that touched only a speck would lose cells to the
    // overlap rule on the next step.
    if fr.list.is_empty() {
        return false;
    }
    let ids = fr.contacts(EventKind::Accretion, ctx, book);
    let zone = p.zone_m / ctx.cell_m;
    let (dist, site) = front_transform(comp, &fr.mask, n, zone);
    let side = n as f64;
    let inside = |c: usize| {
        let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
        x.min(z).min(side - x).min(side - z) >= p.band
    };
    for (f, front) in fr.list.iter().enumerate() {
        let (to, from) = (usize::from(front.plates.0), usize::from(front.plates.1));
        let micro = plates[from].micro;
        let mut take = vec![false; plates[from].local.owned.len()];
        if micro {
            take.copy_from_slice(&plates[from].local.owned);
        } else {
            // Island arc: flood the terrane cells of `from` from this front.
            let mut seen = vec![false; n * n];
            let mut stack: Vec<usize> = (0..n * n)
                .filter(|&c| fr.front_at[c] == f && inside(c))
                .collect();
            for &c in &stack {
                seen[c] = true;
            }
            while let Some(c) = stack.pop() {
                // On the world path an earlier docking may have grown this
                // plate's raster, so the cell is found again by position.
                let l = if comp.wrapped {
                    plates[from].owned_at(c, n)
                } else {
                    comp.local[c]
                };
                if l != NO_CELL {
                    take[l] = true;
                }
                for nc in neighbours(n, c, comp.wrapped) {
                    let near = dist[nc] <= zone && fr.front_at[site[nc]] == f && inside(nc);
                    if !seen[nc] && terrane[nc] && usize::from(comp.plate_id[nc]) == from && near {
                        seen[nc] = true;
                        stack.push(nc);
                    }
                }
            }
        }
        let t = ctx.t_end();
        for l in transfer(plates, from, to, &take) {
            let local = &mut plates[to].local;
            let docked = if micro {
                local.crust_type[l] == CONTINENTAL
            } else {
                local.thickness[l] > p.thickness_m
            };
            if docked {
                local.crust_type[l] = CONTINENTAL;
                local.event[l] = ids[f];
                local.orogeny[l] = EventKind::Accretion.code();
                local.orogeny_t[l] = t;
            }
        }
        if !plates[from].local.owned.contains(&true) {
            let gone = &mut plates[from];
            (gone.removed, gone.continental, gone.micro) = (true, false, false);
        }
    }
    true
}

/// Subduction fronts (findings section 2). Each convergent boundary cell of
/// oceanic crust votes for its own plate going down when the crust across is
/// continental or younger oceanic (equal ages: the higher rank goes down), else
/// for the other plate. One polarity holds per plate pair: the open Subduction
/// episode's, else the majority vote (a tie sends the higher rank down). The
/// trench is the downgoing plate's convergent oceanic cells against the other
/// plate, and the front's pair is (downgoing, overriding).
fn trench_fronts(n: usize, comp: &Composite, bounds: &Boundaries, book: &Episodes) -> Fronts {
    let mut cells: Vec<(usize, u8, u8)> = Vec::new();
    let mut votes: Vec<((u8, u8), i64)> = Vec::new();
    for c in 0..n * n {
        if bounds.kind[c] != CONVERGENT || comp.crust_type[c] != OCEANIC {
            continue;
        }
        let (own, other) = (comp.plate_id[c], bounds.other[c]);
        let mut across = neighbours(n, c, comp.wrapped).filter(|&nc| comp.plate_id[nc] == other);
        let Some(first) = across.next() else {
            continue;
        };
        let under_continent = comp.crust_type[first] == CONTINENTAL
            || across.any(|nc| comp.crust_type[nc] == CONTINENTAL);
        let older = comp.birth[c] < comp.birth[first]
            || (comp.birth[c] == comp.birth[first] && own > other);
        let own_down = under_continent || older;
        let pair = (own.min(other), own.max(other));
        // +1 votes for the lower rank going down.
        let vote = if own_down == (own == pair.0) { 1 } else { -1 };
        match votes.iter_mut().find(|(p, _)| *p == pair) {
            Some((_, v)) => *v += vote,
            None => votes.push((pair, vote)),
        }
        cells.push((c, own, other));
    }
    let downgoing = |a: u8, b: u8| {
        let pair = (a.min(b), a.max(b));
        book.open_downgoing(a, b).unwrap_or_else(|| {
            let score = votes.iter().find(|(p, _)| *p == pair).map_or(0, |v| v.1);
            if score > 0 { pair.0 } else { pair.1 }
        })
    };
    let mut fr = Fronts::new(n, comp.wrapped);
    for (c, own, other) in cells {
        if downgoing(own, other) == own {
            fr.add(c, (own, other), bounds.closing[c]);
        }
    }
    fr.prune()
}

const SALT_COUPLING: u64 = 0x4350_4c47; // "CPLG"
/// Octaves of the coupling noise: the coarsest carries the along-strike
/// wavelength, the second breaks up its regularity.
const COUPLING_OCTAVES: u32 = 2;

/// Subduction coupling texture (`TectonicsParams` fields in f64; the wavelength
/// in coarse cells), keyed by (seed, continent cell).
pub(super) struct CouplingParams {
    pub(super) mean: f64,
    pub(super) contrast: f64,
    pub(super) wavelength_cells: f64,
    pub(super) key: (u64, (i32, i32)),
}

/// Coupling texture of the margin of overriding plate `plate` at body point
/// (bx, bz): `mean` plus `contrast` times low-frequency noise in -1..1 keyed by
/// seed, continent cell and plate, never below zero. It scales the regime's
/// shortening and extension rates along strike (KTD11); `TectonicsParams`
/// keeps `contrast` below `mean`, so it never switches a margin off. The noise
/// lives in the plate's body frame, so a margin segment keeps its texture while
/// the plate moves, though the trench fronts are rebuilt every step.
fn coupling(p: &CouplingParams, plate: u8, bx: f64, bz: f64) -> f64 {
    let (seed, k) = p.key;
    let salt = SALT_COUPLING | (u64::from(plate) << 32);
    let (u, v) = (bx / p.wavelength_cells, bz / p.wavelength_cells);
    let noise = fbm(seed, salt, k, COUPLING_OCTAVES, 2.0, 0.5, u, v);
    (p.mean + p.contrast * noise).max(0.0)
}

/// Coupling texture of overriding plate `plate` at global point (x, z).
fn front_coupling(p: &CouplingParams, plate: &Plate, x: f64, z: f64) -> f64 {
    let (bx, bz) = plate.to_local(x, z);
    coupling(p, plate.rank, bx, bz)
}

/// Upper-plate regime parameters (`TectonicsParams` fields in f64; rates in
/// mm/yr, lengths in metres).
pub(super) struct RegimeParams {
    /// The offset `c` in R = Vup + 0.5 Vsub - c.
    pub(super) offset_mm_yr: f64,
    /// Half-width `delta` of the neutral band around R = 0.
    pub(super) neutral_mm_yr: f64,
    /// Back-arc stretching rate (1/Myr) per mm/yr of extension beyond the
    /// neutral band, at full coupling texture.
    pub(super) extension_per_mm_yr: f64,
    /// Distance from the trench to where the back-arc band starts: the arc
    /// massif's inland edge, never within one margin-collapse reach of the
    /// arc band (`history::run`).
    pub(super) backarc_inner_m: f64,
    pub(super) backarc_width_m: f64,
    /// Thinnest crust back-arc extension leaves (`backarc_min_thickness_m`).
    pub(super) floor_m: f64,
}

/// KTD11's kinematic criterion: R = Vup + 0.5 Vsub - `offset`, with Vup the
/// overriding plate's velocity on the trench normal (seaward positive) and Vsub
/// the downgoing plate's (trenchward positive), both already relative to the
/// no-net-rotation frame, and `landward` the unit trench normal pointing from
/// the downgoing plate into the overriding plate. Velocities in mm/yr.
pub(super) fn regime_r(
    v_over: (f64, f64),
    v_down: (f64, f64),
    landward: (f64, f64),
    offset: f64,
) -> f64 {
    let (v_up, v_sub) = trench_speeds(v_over, v_down, landward);
    v_up + 0.5 * v_sub - offset
}

/// The trench-normal speeds R is made of: Vup, the overriding plate's,
/// seaward positive, and Vsub, the downgoing plate's, trenchward positive.
fn trench_speeds(v_over: (f64, f64), v_down: (f64, f64), landward: (f64, f64)) -> (f64, f64) {
    let v_up = -(v_over.0 * landward.0 + v_over.1 * landward.1);
    let v_sub = v_down.0 * landward.0 + v_down.1 * landward.1;
    (v_up, v_sub)
}

/// The regime code of R with neutral half-band `neutral` (KTD11).
pub(super) fn regime_of(r: f64, neutral: f64) -> u8 {
    if r > neutral {
        REGIME_SHORTENING
    } else if r < -neutral {
        REGIME_EXTENDING
    } else {
        REGIME_NEUTRAL
    }
}

/// R at global point (x, z) of a trench between overriding plate `over` and
/// downgoing plate `down`, with both plates' velocities taken relative to
/// `frame`.
pub(super) fn front_r(
    plates: &[Plate],
    frame: &Frame,
    (over, down): (u8, u8),
    (x, z): (f64, f64),
    landward: (f64, f64),
    km_per_cell: f64,
    offset: f64,
) -> f64 {
    let (v_over, v_down) = front_velocities(plates, frame, (over, down), (x, z), km_per_cell);
    regime_r(v_over, v_down, landward, offset)
}

/// The velocities (mm/yr) of overriding plate `over` and downgoing plate
/// `down` at global point (x, z), relative to `frame`.
fn front_velocities(
    plates: &[Plate],
    frame: &Frame,
    (over, down): (u8, u8),
    (x, z): (f64, f64),
    km_per_cell: f64,
) -> ((f64, f64), (f64, f64)) {
    let (fx, fz) = frame.velocity_at(x, z, km_per_cell);
    let rel = |plate: u8| {
        let (vx, vz) = plates[usize::from(plate)].velocity_at(x, z, km_per_cell);
        (vx - fx, vz - fz)
    };
    (rel(over), rel(down))
}

/// What the world history keeps of one trench front cell per step: where it
/// is, the plates either side, the trench normal pointing into the overriding
/// plate, and the two speeds along it that R is made of (`trench_speeds`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FrontSample {
    /// Row-major cell index.
    pub(super) cell: usize,
    pub(super) down: u8,
    pub(super) over: u8,
    pub(super) landward: (f64, f64),
    /// Overriding plate's trench-normal speed, mm/yr, seaward positive.
    pub(super) v_up: f64,
    /// Downgoing plate's trench-normal speed, mm/yr, trenchward positive.
    pub(super) v_sub: f64,
    /// What the subduction laws made of the cell; `None` under
    /// `TrenchLaw::Kinematic`.
    pub(super) margin: Option<Margin>,
}

/// R at every front cell of `fr` (0.0 elsewhere), and one `FrontSample` per
/// front cell in row-major order. The trench normal at a front
/// cell points into its overriding plate: the mean unit vector toward that
/// plate's cells within `FRONT_STRIKE_CELLS`, so it follows the trench's
/// curvature but not the raster's stair steps. A front cell with no such cell
/// in reach (never on a pruned front, whose cells touch the overriding plate)
/// faces +x.
///
/// Under `TrenchLaw::Kinematic` R is the constant-offset rule (`regime_r`);
/// under `TrenchLaw::Physical` it comes from the subduction laws
/// (`subduction::margin`), fed the cell's closing rate (`bounds`), the age of
/// its downgoing crust at `t` and how long its subduction episode in `book`
/// has run.
fn front_rs(
    plates: &[Plate],
    comp: &Composite,
    fr: &Fronts,
    frame: &Frame,
    (n, cell_m): (usize, f64),
    p: &ArcParams,
    (book, t, bounds): (&Episodes, f64, &Boundaries),
) -> (Vec<f64>, Vec<FrontSample>) {
    let offset = p.regime.offset_mm_yr;
    let r = FRONT_STRIKE_CELLS;
    let mut out = vec![0.0; n * n];
    let mut samples = Vec::new();
    for c in (0..n * n).filter(|&c| fr.mask[c]) {
        let (down, over) = fr.list[fr.front_at[c]].plates;
        let (ci, cj) = ((c % n) as i64, (c / n) as i64);
        let (mut sx, mut sz) = (0.0, 0.0);
        for j in window(cj, r, n, fr.wrapped) {
            for i in window(ci, r, n, fr.wrapped) {
                let (di, dj) = ((i - ci) as f64, (j - cj) as f64);
                let d2 = di * di + dj * dj;
                if d2 == 0.0 || d2 > (r * r) as f64 {
                    continue;
                }
                if comp.plate_id[wrap_index(j, n) * n + wrap_index(i, n)] == over {
                    let d = d2.sqrt();
                    sx += di / d;
                    sz += dj / d;
                }
            }
        }
        let len = (sx * sx + sz * sz).sqrt();
        let landward = if len > 0.0 {
            (sx / len, sz / len)
        } else {
            (1.0, 0.0)
        };
        let at = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
        let (v_over, v_down) = front_velocities(plates, frame, (over, down), at, cell_m / 1000.0);
        let (v_up, v_sub) = trench_speeds(v_over, v_down, landward);
        let margin = match &p.law {
            TrenchLaw::Kinematic => {
                out[c] = front_r(
                    plates,
                    frame,
                    (over, down),
                    at,
                    landward,
                    cell_m / 1000.0,
                    offset,
                );
                None
            }
            TrenchLaw::Physical(laws) => {
                let input = MarginInput {
                    v_up,
                    v_sub,
                    closing_mm_yr: bounds.closing[c].max(0.0),
                    age_myr: t - comp.birth[c],
                    episode_myr: book.duration(EventKind::Subduction, (down, over), t),
                    offset_mm_yr: offset,
                };
                let m = subduction::margin(&input, laws);
                out[c] = m.r;
                Some(m)
            }
        };
        samples.push(FrontSample {
            cell: c,
            down,
            over,
            landward,
            v_up,
            v_sub,
            margin,
        });
    }
    if let TrenchLaw::Physical(laws) = &p.law {
        smooth_arcs(&mut samples, fr, (n, cell_m), laws.arc_smooth_m);
    }
    (out, samples)
}

/// Smooths the arc distance of the physical margins along each trench (WR-03).
///
/// The law's closing rate comes from the raster, whose normal follows stair
/// steps along an oblique trench, and the arc depth is steep in it, so
/// neighbouring front cells would place the volcanic front several cells apart.
/// Each front cell's `Margin::arc_m` becomes the mean over the cells of its own
/// front within `smooth_m` (a disc on the raster, across the seam on the
/// wrapped world); then the arcs are limited to at most one cell between
/// neighbouring (8-connected) cells of the same front by taking the highest
/// one-cell-Lipschitz field below them, which is unique and so independent of
/// the order the cells are visited in. Does nothing for samples with no margin.
fn smooth_arcs(samples: &mut [FrontSample], fr: &Fronts, (n, cell_m): (usize, f64), smooth_m: f64) {
    let mut at = vec![u32::MAX; n * n];
    for (k, s) in samples.iter().enumerate() {
        at[s.cell] = k as u32;
    }
    // The sample of the same front at unwrapped grid position (i, j), if any.
    let same_front = |front: usize, i: i64, j: i64| -> Option<usize> {
        let c = wrap_index(j, n) * n + wrap_index(i, n);
        (at[c] != u32::MAX && fr.front_at[c] == front).then(|| at[c] as usize)
    };
    let radius = smooth_m / cell_m;
    let reach = radius.ceil() as i64;
    let arcs: Vec<f64> = samples
        .iter()
        .map(|s| s.margin.map_or(0.0, |m| m.arc_m / cell_m))
        .collect();
    let mut smooth = arcs.clone();
    for (k, s) in samples.iter().enumerate() {
        if s.margin.is_none() {
            continue;
        }
        let (ci, cj) = ((s.cell % n) as i64, (s.cell / n) as i64);
        let front = fr.front_at[s.cell];
        let (mut sum, mut count) = (0.0, 0usize);
        for j in window(cj, reach, n, fr.wrapped) {
            for i in window(ci, reach, n, fr.wrapped) {
                let (di, dj) = ((i - ci) as f64, (j - cj) as f64);
                if di * di + dj * dj > radius * radius {
                    continue;
                }
                if let Some(q) = same_front(front, i, j) {
                    sum += arcs[q];
                    count += 1;
                }
            }
        }
        smooth[k] = sum / count as f64;
    }
    // Neighbours: the eight cells around each sample on its own front.
    let neighbours: Vec<Vec<usize>> = samples
        .iter()
        .map(|s| {
            let (ci, cj) = ((s.cell % n) as i64, (s.cell / n) as i64);
            let front = fr.front_at[s.cell];
            let mut list = Vec::new();
            for j in window(cj, 1, n, fr.wrapped) {
                for i in window(ci, 1, n, fr.wrapped) {
                    if (i, j) != (ci, cj) {
                        list.extend(same_front(front, i, j));
                    }
                }
            }
            list
        })
        .collect();
    loop {
        let mut changed = false;
        for (k, list) in neighbours.iter().enumerate() {
            for &q in list {
                if smooth[k] > smooth[q] + 1.0 {
                    smooth[k] = smooth[q] + 1.0;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    for (s, &arc) in samples.iter_mut().zip(&smooth) {
        if let Some(m) = &mut s.margin {
            m.arc_m = arc * cell_m;
        }
    }
}

/// How a front cell's regime driver R is found.
pub(super) enum TrenchLaw {
    /// The constant offset rule R = Vup + 0.5 Vsub - c (`regime_r`): the
    /// per-tile path and `Rules::Kinematic`.
    Kinematic,
    /// The subduction laws (`subduction::margin`): the world path under
    /// `Rules::Physical`.
    Physical(SubductionParams),
}

/// Arc parameters (`TectonicsParams` fields in f64, metres).
pub(super) struct ArcParams {
    pub(super) distance_m: f64,
    pub(super) width_m: f64,
    /// Normal continental crust thickness, where a margin arc's goal starts.
    pub(super) base_m: f64,
    /// Reach of the arc massif inland of the volcanic front (KTD10,
    /// `massif_reach_m_for`); on the trench side it ends at the band edge.
    pub(super) massif_m: f64,
    /// Net magmatic addition at the volcanic front per Myr at
    /// `ARC_REF_RATE_MM_YR` closing (`arc_addition_km_per_myr` in metres).
    pub(super) addition_m_per_myr: f64,
    /// Most crust a margin arc adds above `base_m` at its volcanic front
    /// (`arc_massif_cap_m`).
    pub(super) cap_m: f64,
    pub(super) retro: RetroArcParams,
    pub(super) regime: RegimeParams,
    pub(super) law: TrenchLaw,
}

/// Upper-plate shortening parameters (`TectonicsParams` fields in f64, metres;
/// the arc-side edge and the width cap from `wedge_band_m_for`).
pub(super) struct RetroArcParams {
    pub(super) coupling: CouplingParams,
    /// Distance from the trench to the inland side of the arc band plus the
    /// offset: the wedge's arc-side edge.
    pub(super) inner_m: f64,
    /// Widest the wedge grows behind its arc-side edge; cells of the
    /// overriding plate within this reach accumulate shortening.
    pub(super) cap_m: f64,
    /// Tangent of the wedge's critical taper (`wedge_taper_deg`).
    pub(super) tan_taper: f64,
    /// Share of the regime's shortening rate taken up by the upper plate.
    pub(super) gain: f64,
    /// Crust thickness the wedge's ceiling reaches at its arc-side edge.
    pub(super) max_m: f64,
}

/// Subduction with arcs (findings section 2). Each trench's (downgoing,
/// overriding) pair is a Subduction contact. Overriding-plate cells whose
/// distance to that trench lies within `distance_m` +/- `width_m` are the
/// active volcanic front: they take the event id, orogeny code 2, the step end
/// time and the trench strike as their fold angle.
///
/// Arc crust comes from a finite magmatic budget spread over a broad massif
/// (KTD10). Every overriding-plate cell from the band's seaward edge to
/// `massif_m` inland of the front adds crust toward a goal above `base_m` of
/// `MASSIF_EXCESS_M` x smoothstep(1 - (off / reach)^2), with reach the band
/// half-width on the trench side and `massif_m` inland (a broad top with
/// shoulders), plus the rest of `cap_m` x smoothstep(1 - |off| / half) inside
/// the band (the volcanic front): `cap_m` at the front (`distance_m`), nothing
/// at either edge. Each step it adds `addition_m_per_myr` x closing rate /
/// `ARC_REF_RATE_MM_YR` x step x the goal's share of `cap_m`, never above the
/// goal, so a margin arc on normal crust stays near the Cascades' 40-45 km and
/// only shortening (`retro_wedge`) builds Andean roots. On oceanic crust (an
/// island arc) the goal is `ISLAND_ARC_THICKNESS_M`, above the accretion
/// threshold, so island arcs still dock as terranes; an island arc keeps to its
/// band, at the broad profile's rate. Massif cells outside the band thicken
/// without taking the arc record, under the report's belt bar, so uplift's
/// volcanic profile stays on the narrow front. A cell `back_arc` thinned this
/// step takes no addition (KTD12).
///
/// A cell in the band holding collision, terrane or retro-arc memory stamped
/// this step (an active belt) keeps its label and ceiling: the arc thickens it
/// the same way without restamping it, and a positive gain sets its
/// deformation time. Every other cell in the band, inactive belts included,
/// becomes arc crust, so an arc on an old docked terrane keeps its volcanic
/// front.
///
/// Deformation is separate from volcanism, and its sense comes from plate
/// motion (KTD11): every front cell takes R (`front_rs`) in the frame `frame`.
/// Behind the arc, `retro_wedge` shortens the overriding plate's continental
/// crust where R is above the neutral band and `back_arc` thins it where R is
/// below; a neutral segment keeps only its arc. `collided` is this step's
/// collision zone (`collision`), which back-arc extension leaves alone.
/// Back-arc extension runs first, so the massif can skip what it thinned; its
/// band lies beyond the massif and the wedge's cells (shortening fronts) are
/// not its cells (extending fronts), so the order changes nothing else.
///
/// Returns the step's foreland: every composite cell that accumulated
/// shortening without lying in a wedge (`retro_wedge`).
#[expect(
    clippy::too_many_arguments,
    reason = "plates, composite, boundaries, step, parameters, frame, collision zone and book are independent"
)]
pub(super) fn subduction(
    plates: &mut [Plate],
    comp: &Composite,
    bounds: &Boundaries,
    ctx: &StepCtx,
    p: &ArcParams,
    frame: &Frame,
    collided: &[bool],
    book: &mut Episodes,
) -> Vec<bool> {
    subduction_with_front(plates, comp, bounds, ctx, p, frame, collided, book).0
}

/// `subduction`, also returning the volcanic front: in row-major order, every
/// cell of the overriding plate within half a cell of `distance_m` from its
/// trench, where arc volcanoes rise.
#[expect(
    clippy::too_many_arguments,
    reason = "plates, composite, boundaries, step, parameters, frame, collision zone and book are independent"
)]
pub(super) fn subduction_with_front(
    plates: &mut [Plate],
    comp: &Composite,
    bounds: &Boundaries,
    ctx: &StepCtx,
    p: &ArcParams,
    frame: &Frame,
    collided: &[bool],
    book: &mut Episodes,
) -> (Vec<bool>, Vec<usize>, Vec<FrontSample>) {
    let n = ctx.n;
    let fr = trench_fronts(n, comp, bounds, book);
    if fr.list.is_empty() {
        return (vec![false; n * n], Vec::new(), Vec::new());
    }
    let ids = fr.contacts(EventKind::Subduction, ctx, book);
    let (r, samples) = front_rs(
        plates,
        comp,
        &fr,
        frame,
        (n, ctx.cell_m),
        p,
        (book, ctx.t_end(), bounds),
    );
    let shift = arc_shift_cells(p, &samples, (n, ctx.cell_m));
    let reach = arc_reach_cells(p, ctx.cell_m) + farthest_shift(&shift);
    let (dist, site) = front_transform(comp, &fr.mask, n, reach);
    let (short, ext) = regime_rates(plates, &fr, &r, n, p);
    let fronts = TrenchFronts {
        fr: &fr,
        ids: &ids,
        dist: &dist,
        site: &site,
        arc_shift: &shift,
        strike: BandStrike::new((&site, &dist), n, ctx.cell_m, comp.wrapped, reach),
    };
    back_arc(
        plates,
        comp,
        &fronts,
        ctx,
        &p.regime,
        (&ext, collided),
        book,
    );
    let (centre, half) = (p.distance_m / ctx.cell_m, p.width_m / ctx.cell_m);
    let inland = p.massif_m / ctx.cell_m;
    let mut touches = Vec::new();
    let mut touch_site = Vec::new();
    let mut volcanic = Vec::new();
    for c in 0..n * n {
        // Signed distance from the volcanic front, positive inland. Under the
        // physical law each front cell has its own arc distance.
        let off = dist[c] - (centre + shift.get(site[c]).copied().unwrap_or(0.0));
        // An island arc keeps to its band: only continental crust spreads a
        // massif (oceanic crust inland of the band is the arc's own plate).
        let continental = comp.crust_type[c] == CONTINENTAL;
        let reach = if off < 0.0 || !continental {
            half
        } else {
            inland
        };
        let l = comp.local[c];
        if off.abs() > reach || l == NO_CELL {
            continue;
        }
        let f = fr.front_at[site[c]];
        let over = fr.list[f].plates.1;
        if comp.plate_id[c] != over {
            continue;
        }
        if off.abs() <= 0.5 {
            volcanic.push(c);
        }
        let plate = usize::from(over);
        let local = &plates[plate].local;
        let thinned =
            local.orogeny[l] == EventKind::Rift.code() && local.orogeny_t[l] >= ctx.t_end();
        if thinned {
            continue;
        }
        let x = off / reach;
        let broad = smoothstep(1.0 - x * x);
        let (goal, w) = if continental {
            let massif = p.cap_m.min(MASSIF_EXCESS_M);
            let front = if off.abs() <= half {
                smoothstep(1.0 - off.abs() / half)
            } else {
                0.0
            };
            let excess = massif * broad + (p.cap_m - massif) * front;
            (p.base_m + excess, excess / p.cap_m)
        } else {
            (ISLAND_ARC_THICKNESS_M, broad)
        };
        let budget = p.addition_m_per_myr * fr.list[f].rate() / ARC_REF_RATE_MM_YR * ctx.dt * w;
        let add = budget.min((goal - local.thickness[l]).max(0.0));
        if off.abs() > half {
            // Massif beyond the volcanic front: crust only.
            touch_site.push(usize::MAX);
            touches.push(Touch {
                plate,
                l,
                add,
                strain: 0.0,
                stamp: None,
                hold: false,
                belt: None,
            });
            continue;
        }
        let belts = [
            EventKind::Collision.code(),
            EventKind::Accretion.code(),
            RETRO_ARC_CODE,
        ];
        let active_belt = belts.contains(&local.orogeny[l]) && local.orogeny_t[l] >= ctx.t_end();
        touch_site.push(if active_belt { usize::MAX } else { site[c] });
        touches.push(Touch {
            plate,
            l,
            add,
            strain: 0.0,
            stamp: (!active_belt).then_some((ids[f], 0.0)),
            hold: active_belt,
            belt: None,
        });
    }
    let strikes = front_strikes(&fr, n, &wanted_sites(&touch_site, n));
    fill_strikes(&mut touches, &touch_site, &strikes);
    stamp(plates, touches, EventKind::Subduction.code(), ctx.t_end());
    (
        retro_wedge(plates, comp, &fronts, ctx, p, &short),
        volcanic,
        samples,
    )
}

/// Shortening and extension rates (mm/yr) beyond the neutral band at every
/// front cell of `fr` (0.0 elsewhere) from its R (`r`), scaled by the
/// coupling texture of its overriding plate (KTD11).
fn regime_rates(
    plates: &[Plate],
    fr: &Fronts,
    r: &[f64],
    n: usize,
    p: &ArcParams,
) -> (Vec<f64>, Vec<f64>) {
    let delta = p.regime.neutral_mm_yr;
    let (mut short, mut ext) = (vec![0.0; n * n], vec![0.0; n * n]);
    for c in (0..n * n).filter(|&c| fr.mask[c]) {
        let over = fr.list[fr.front_at[c]].plates.1;
        let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
        let texture = front_coupling(&p.retro.coupling, &plates[usize::from(over)], x, z);
        short[c] = (r[c] - delta).max(0.0) * texture;
        ext[c] = (-(r[c] + delta)).max(0.0) * texture;
    }
    (short, ext)
}

/// The upper-plate regime layer (KTD11) on the final composite: every front
/// cell takes the regime of its own R in the frame `frame`, and every cell of a
/// front's overriding plate within the reach of the retro-arc and back-arc
/// bands takes the regime of its nearest front cell; all other cells are
/// `REGIME_NONE`. `book` is the episode book after the last step, so the
/// trench polarity matches the arcs; `t` is the history's end time. Also
/// returns the front cells' samples in row-major order.
pub(super) fn upper_plate_regime(
    plates: &[Plate],
    comp: &Composite,
    bounds: &Boundaries,
    (n, cell_m): (usize, f64),
    p: &ArcParams,
    frame: &Frame,
    (book, t): (&Episodes, f64),
) -> (Vec<u8>, Vec<FrontSample>) {
    let mut out = vec![REGIME_NONE; n * n];
    let fr = trench_fronts(n, comp, bounds, book);
    if fr.list.is_empty() {
        return (out, Vec::new());
    }
    let (r, samples) = front_rs(plates, comp, &fr, frame, (n, cell_m), p, (book, t, bounds));
    let farthest = farthest_shift(&arc_shift_cells(p, &samples, (n, cell_m)));
    let (dist, site) = front_transform(comp, &fr.mask, n, arc_reach_cells(p, cell_m) + farthest);
    let reach = (p.retro.inner_m + p.retro.cap_m)
        .max(p.regime.backarc_inner_m + p.regime.backarc_width_m)
        / cell_m
        + farthest;
    for c in 0..n * n {
        let s = site[c];
        if fr.mask[c] {
            out[c] = regime_of(r[c], p.regime.neutral_mm_yr);
        } else if dist[c] <= reach && comp.plate_id[c] == fr.list[fr.front_at[s]].plates.1 {
            out[c] = regime_of(r[s], p.regime.neutral_mm_yr);
        }
    }
    (out, samples)
}

/// Farthest a trench's rules reach from the trench, in cells: the arc and its
/// massif, the back-arc band and the retro-arc wedge's width cap, plus the
/// band-strike smoothing window around the farthest of them (`BandStrike`).
fn arc_reach_cells(p: &ArcParams, cell_m: f64) -> f64 {
    let arc = p.distance_m + p.massif_m.max(p.width_m);
    let back_arc = p.regime.backarc_inner_m + p.regime.backarc_width_m;
    let wedge = p.retro.inner_m + p.retro.cap_m;
    arc.max(back_arc).max(wedge) / cell_m
        + std::f64::consts::SQRT_2 * band_strike_reach(cell_m) as f64
}

/// Per front cell, how far (cells) its arc lies beyond `p.distance_m`, from the
/// physical law's per-cell arc distance (`FrontSample::margin`); empty under
/// `TrenchLaw::Kinematic`, which keeps the scalar distance.
fn arc_shift_cells(p: &ArcParams, samples: &[FrontSample], (n, cell_m): (usize, f64)) -> Vec<f64> {
    if !matches!(p.law, TrenchLaw::Physical(_)) {
        return Vec::new();
    }
    let mut shift = vec![0.0; n * n];
    for s in samples {
        if let Some(m) = &s.margin {
            shift[s.cell] = (m.arc_m - p.distance_m) / cell_m;
        }
    }
    shift
}

/// How much farther than the scalar arc the farthest arc lies, in cells (0.0
/// when none does or the shifts are empty): the reach rules add it to
/// `arc_reach_cells`.
fn farthest_shift(shift: &[f64]) -> f64 {
    shift.iter().copied().fold(0.0, f64::max)
}

/// One step's trench fronts with their event ids, the distance (cells) from
/// every cell to the nearest front cell, that cell, and the strike of the bands
/// behind the arc.
struct TrenchFronts<'a> {
    fr: &'a Fronts,
    ids: &'a [u16],
    dist: &'a [f64],
    site: &'a [usize],
    /// Per front cell, how far (cells) its arc lies beyond the scalar
    /// `ArcParams::distance_m` (negative: nearer the trench), from the physical
    /// law; empty under `TrenchLaw::Kinematic`, where every arc is at
    /// `distance_m`.
    arc_shift: &'a [f64],
    strike: BandStrike,
}

/// Strike of the bands behind an arc (retro-arc and back-arc), in global axial
/// degrees. The band strike is normal to the direction from the nearest front
/// cell, so it follows the band (a line of equal distance to the trench) rather
/// than the principal axis of the few front cells near one site: a trench
/// classifies convergent only on part of its stair steps, and that axis swings
/// by tens of degrees between neighbouring sites, which turned retro-arc fold
/// trains oblique to their own belt. Where the nearest site jumps from one
/// trench stretch to another the band has a crease, so the strike is averaged
/// (as doubled angles) over `RETRO_STRIKE_SMOOTH_M`.
struct BandStrike {
    n: usize,
    reach: usize,
    /// The smoothing window wraps across the seam (the world).
    wrapped: bool,
    /// Per cell, the doubled-angle unit vector of the local band strike (zero
    /// where no front cell exists or the cell is a front cell).
    band: Vec<(f64, f64)>,
}

impl BandStrike {
    /// The band strike from each cell's nearest front cell `site`, the
    /// direction measured across the seam on the `wrapped` world, on every
    /// cell within `reach` cells of the fronts (`dist`; zero beyond, where no
    /// band or smoothing window reaches: `arc_reach_cells`).
    fn new(
        (site, dist): (&[usize], &[f64]),
        n: usize,
        cell_m: f64,
        wrapped: bool,
        reach: f64,
    ) -> BandStrike {
        let mut band = vec![(0.0, 0.0); n * n];
        crate::par::fill_runs(
            &mut band,
            n,
            || (),
            |(), j, row| {
                for (i, out) in row.iter_mut().enumerate() {
                    let c = j * n + i;
                    let s = site[c];
                    if s == usize::MAX || s == c || dist[c] > reach {
                        continue;
                    }
                    let (dx, dz) = if wrapped {
                        let side = n as f64;
                        (
                            wrap_offset((s % n) as f64, (c % n) as f64, side),
                            wrap_offset((s / n) as f64, (c / n) as f64, side),
                        )
                    } else {
                        (
                            (c % n) as f64 - (s % n) as f64,
                            (c / n) as f64 - (s / n) as f64,
                        )
                    };
                    let a = 2.0 * (libm::atan2(dz, dx) + 0.5 * std::f64::consts::PI);
                    *out = (libm::cos(a), libm::sin(a));
                }
            },
        );
        BandStrike {
            n,
            reach: band_strike_reach(cell_m),
            wrapped,
            band,
        }
    }

    /// The smoothed band strike at cell `c`.
    fn at(&self, c: usize) -> f64 {
        let (n, reach) = (self.n, self.reach as i64);
        let (i, j) = ((c % n) as i64, (c / n) as i64);
        let (mut sx, mut sz) = (0.0, 0.0);
        for jj in window(j, reach, n, self.wrapped) {
            for ii in window(i, reach, n, self.wrapped) {
                let (x, z) = self.band[wrap_index(jj, n) * n + wrap_index(ii, n)];
                sx += x;
                sz += z;
            }
        }
        wrap_axial(0.5 * libm::atan2(sz, sx).to_degrees())
    }
}

/// Half-side, in cells, of the band-strike smoothing window
/// (`RETRO_STRIKE_SMOOTH_M`).
fn band_strike_reach(cell_m: f64) -> usize {
    (RETRO_STRIKE_SMOOTH_M / cell_m).round().max(1.0) as usize
}

/// Width (m) of a critical-taper wedge grown by `shortening_km` of shortening
/// over a detachment `cover_m` deep, W = sqrt(2 S h / tan(taper)) (KTD9), times
/// `WEDGE_WIDTH_COMPRESSION` and never above `cap_m`. With no shortening or no
/// cover there is no wedge.
pub(super) fn wedge_width_m(shortening_km: f64, cover_m: f64, tan_taper: f64, cap_m: f64) -> f64 {
    let area_km2 = 2.0 * shortening_km.max(0.0) * cover_m.max(0.0) / 1000.0;
    (WEDGE_WIDTH_COMPRESSION * libm::sqrt(area_km2 / tan_taper) * 1000.0).min(cap_m)
}

/// The advancing wedges of one composite (KTD9).
struct Wedge {
    /// Overriding-plate continental cells behind a shortening front, within
    /// the width cap of the wedge's arc-side edge: they accumulate shortening.
    reach: Vec<bool>,
    /// Wedge cells: 1 - d / W at a cell d behind the arc-side edge, W the
    /// width of its strip's wedge; 0 outside a wedge.
    ramp: Vec<f64>,
}

/// The wedges behind the shortening fronts of `tf` (KTD9). `short` holds
/// every front cell's shortening rate (mm/yr, `regime_rates`); every cell
/// takes the rate of its nearest front cell. A cell of the overriding plate's
/// continental crust lies in reach when that rate is positive and its distance
/// d behind the arc-side edge (`RetroArcParams::inner_m` from the trench, plus
/// the front cell's arc shift under the physical law) is in 0..`cap_m`. Each cell in reach evaluates W (`wedge_width_m`) from its own
/// accumulated shortening and cover, and the law places it in the wedge when
/// d < W. A wedge is contiguous from its arc-side edge: within the strip of
/// cells sharing a nearest front cell, every cell in reach no farther than the
/// farthest cell the law places is a wedge cell, so crust whose cover an
/// eroding hinterland has thinned (a smaller W of its own) leaves no hole
/// behind the front. The ramp uses the strip's largest W, so it falls
/// steadily from the arc-side edge to the front along the strip.
fn wedge_geometry(
    comp: &Composite,
    tf: &TrenchFronts,
    short: &[f64],
    r: &RetroArcParams,
    (n, cell_m): (usize, f64),
) -> Wedge {
    let inner = r.inner_m / cell_m;
    let cap = r.cap_m / cell_m;
    let mut reach = vec![false; n * n];
    let mut behind = vec![0.0; n * n];
    // Per front cell: the farthest d the law places, and the largest W there.
    let mut front = vec![-1.0f64; n * n];
    let mut width = vec![0.0f64; n * n];
    for c in 0..n * n {
        let s = tf.site[c];
        if s == usize::MAX || comp.local[c] == NO_CELL || comp.crust_type[c] != CONTINENTAL {
            continue;
        }
        let d = tf.dist[c] - inner - tf.arc_shift.get(s).copied().unwrap_or(0.0);
        let over = tf.fr.list[tf.fr.front_at[s]].plates.1;
        if !(0.0..cap).contains(&d) || comp.plate_id[c] != over || short[s] <= 0.0 {
            continue;
        }
        reach[c] = true;
        behind[c] = d;
        let w = wedge_width_m(comp.shortening_km[c], comp.cover[c], r.tan_taper, r.cap_m) / cell_m;
        if d < w {
            front[s] = front[s].max(d);
            width[s] = width[s].max(w);
        }
    }
    let ramp = (0..n * n)
        .map(|c| {
            let s = tf.site[c];
            if reach[c] && behind[c] <= front[s] {
                1.0 - behind[c] / width[s]
            } else {
                0.0
            }
        })
        .collect();
    Wedge { reach, ramp }
}

/// The side ceiling of every cell (KTD20, `WEDGE_SIDE_TAPER_M`): crust
/// outside the wedge that no shortening front pushes is continental crust out
/// of reach whose nearest front cell (if any) does not shorten its plate as
/// the overriding plate: a neutral or extending segment, the region of
/// another front where the plate goes down or is not involved, or land with
/// no front. A cell at distance e from the nearest such crust, of thickness
/// T there, may stand no higher than max(T, `base_m`) + (`max_m` - `base_m`) x
/// min(1, e / `WEDGE_SIDE_TAPER_M`), so a wedge fades sideways toward its
/// lateral end instead of stepping down at one cell. The fore-arc and the land
/// beyond the width cap lie along a shortening strip and do not count: the
/// wedge tapers toward its front through its own ramp, and on the arc side it
/// meets the arc. Infinite everywhere when no such crust exists.
fn wedge_side_ceiling(
    comp: &Composite,
    tf: &TrenchFronts,
    short: &[f64],
    reach: &[bool],
    (base_m, max_m): (f64, f64),
    (n, cell_m): (usize, f64),
) -> Vec<f64> {
    let outside: Vec<bool> = (0..n * n)
        .map(|c| {
            if reach[c] || comp.local[c] == NO_CELL || comp.crust_type[c] != CONTINENTAL {
                return false;
            }
            let s = tf.site[c];
            s == usize::MAX
                || short[s] <= 0.0
                || tf.fr.list[tf.fr.front_at[s]].plates.1 != comp.plate_id[c]
        })
        .collect();
    // Beyond the taper the ceiling is at least `max_m`, above any wedge
    // ceiling, so only distances within it need to be exact.
    let taper = WEDGE_SIDE_TAPER_M / cell_m;
    let (dist, near) = front_transform(comp, &outside, n, taper);
    dist.iter()
        .zip(&near)
        .map(|(&d, &o)| {
            if o == usize::MAX {
                f64::INFINITY
            } else {
                comp.thickness[o].max(base_m) + (max_m - base_m) * (d / taper).min(1.0)
            }
        })
        .collect()
}

/// Passes of the water-fill that hands a wedge's clipped crust to cells still
/// below their ceilings, first within the strip and then within the front.
const FILL_PASSES: usize = 3;

/// A wedge cell that can take crust: its strip (an index into the supplies),
/// its front, its share weight (the ramp) and its room below its ceiling (m).
struct Sink {
    strip: usize,
    front: usize,
    weight: f64,
    room: f64,
}

/// The crust one strip delivers this step: its front and its area, the base
/// thickness times its shortening per unit strike, in metres of thickness
/// summed over cells (m2 per metre of strike over the cell width).
struct Supply {
    front: usize,
    area: f64,
}

/// Deposits each strip's crustal area on its sinks in proportion to their
/// weights, never above a sink's room. `sinks` are in row-major order, and the
/// weight sums run in that order; `order` lists them in (plate, cell) order
/// for the water-fill. Area clipped at the ceilings is water-filled in
/// proportion to weight into the strip's sinks still below their ceilings,
/// then into the rest of its front's sinks, up to `FILL_PASSES` passes each;
/// a strip with no sink sends all of its area to its front. Returns every
/// sink's thickness gain (m) and every front's residual area (same unit as
/// `Supply::area`): what found no room.
fn deposit(
    sinks: &[Sink],
    order: &[usize],
    supplies: &[Supply],
    fronts: usize,
) -> (Vec<f64>, Vec<f64>) {
    let mut sum = vec![0.0; supplies.len()];
    for sink in sinks {
        sum[sink.strip] += sink.weight;
    }
    let mut add: Vec<f64> = sinks
        .iter()
        .map(|sink| {
            if sum[sink.strip] > 0.0 {
                (supplies[sink.strip].area * sink.weight / sum[sink.strip]).min(sink.room)
            } else {
                0.0
            }
        })
        .collect();
    let mut left: Vec<f64> = supplies.iter().map(|s| s.area).collect();
    for (sink, &a) in sinks.iter().zip(&add) {
        left[sink.strip] -= a;
    }
    for l in &mut left {
        *l = l.max(0.0);
    }
    fill(sinks, order, &mut add, &mut left, |sink| sink.strip);
    let mut residual = vec![0.0; fronts];
    for (supply, l) in supplies.iter().zip(&left) {
        residual[supply.front] += l;
    }
    fill(sinks, order, &mut add, &mut residual, |sink| sink.front);
    (add, residual)
}

/// Water-fills the area `left` of every group (`group` of a sink) into the
/// group's sinks still below their ceilings, in proportion to weight, over up
/// to `FILL_PASSES` passes in `order`; what is handed out leaves `left`.
fn fill(
    sinks: &[Sink],
    order: &[usize],
    add: &mut [f64],
    left: &mut [f64],
    group: impl Fn(&Sink) -> usize,
) {
    for _ in 0..FILL_PASSES {
        let mut sum = vec![0.0; left.len()];
        for &k in order {
            let g = group(&sinks[k]);
            if left[g] > 0.0 && sinks[k].room > add[k] {
                sum[g] += sinks[k].weight;
            }
        }
        if sum.iter().all(|&s| s <= 0.0) {
            return;
        }
        let mut given = vec![0.0; left.len()];
        for &k in order {
            let g = group(&sinks[k]);
            if sum[g] > 0.0 && sinks[k].room > add[k] {
                let d = (left[g] * sinks[k].weight / sum[g]).min(sinks[k].room - add[k]);
                add[k] += d;
                given[g] += d;
            }
        }
        for (l, g) in left.iter_mut().zip(&given) {
            *l = (*l - g).max(0.0);
        }
    }
}

/// Upper-plate shortening behind the arc as an advancing fold-thrust wedge
/// (findings section 2: Andean-type margins shorten their upper plate into
/// retro-arc fold-thrust belts, such as the Subandean ranges, that widen as
/// shortening accumulates, while other margins keep only the arc). The wedge
/// geometry comes from `wedge_geometry`, at the shortening and cover the
/// cells hold at the start of the step.
///
/// The wedge keeps the crust it absorbs. Every strip (the cells in reach
/// sharing one nearest front cell) shortens by its front cell's rate x step x
/// `gain` (km) and delivers that shortening times `base_m` as crustal area per
/// unit strike. Each wedge cell of the strip takes that area x its ramp / the
/// strip's summed ramp x cell width, so crust follows each strip's own
/// shortening and wedge width. No cell rises above its ceiling `base_m` +
/// (`max_m` - `base_m`) x min(1, 2 x ramp): flat at `max_m` over the wedge's
/// inner half, then falling to `base_m` at the front, a high interior beside
/// the arc that steps down through foothills. Clipped area is water-filled
/// (`deposit`) into the strip's other cells below their ceilings, then the
/// rest of its front's; what still finds no room is the front's residual.
/// Strain rises by the thickening over the thickness (pure shear, as in
/// `rift`).
///
/// A cell holding no orogeny or a retro-arc one takes the event id, orogeny
/// code `RETRO_ARC_CODE`, the step end time and the band strike (`BandStrike`)
/// as its fold angle once it stands `RETRO_ARC_STAMP_EXCESS_M` above `base_m`
/// (or already carries the code); until then its older `orogeny_t` lets
/// `relax` wear down what it gained. Collision, arc and terrane crust inside
/// the wedge thickens the same way without being restamped, so the wedge has
/// no holes where it crosses old terranes and sutures and shortening margins
/// build thick arc roots, and a positive gain sets its deformation time. Rift
/// and strike-slip records keep their type, age and thickness and take no
/// crust; outside the wedge every record does, so shortening never makes an
/// old belt young.
///
/// All sums run in row-major order (the water-fill in (plate, cell) order),
/// and changes apply after the cell loop, so front order cannot change the
/// result. Every cell in reach then adds its strip's shortening this step to
/// its accumulated shortening, raised by its front's residual over the area
/// the front delivered: a wedge at its ceiling grows outward (critical
/// taper). Returns the foreland: cells in reach outside the wedge.
fn retro_wedge(
    plates: &mut [Plate],
    comp: &Composite,
    tf: &TrenchFronts,
    ctx: &StepCtx,
    p: &ArcParams,
    short: &[f64],
) -> Vec<bool> {
    let n = ctx.n;
    let r = &p.retro;
    if r.gain <= 0.0 {
        return vec![false; n * n];
    }
    let geo = wedge_geometry(comp, tf, short, r, (n, ctx.cell_m));
    let side = wedge_side_ceiling(
        comp,
        tf,
        short,
        &geo.reach,
        (p.base_m, r.max_m),
        (n, ctx.cell_m),
    );
    let fronts = tf.fr.list.len();
    // Compact strip index of every front cell with a cell in reach.
    let mut strip_of = vec![usize::MAX; n * n];
    let mut supplies: Vec<Supply> = Vec::new();
    // Candidate sinks in row-major order: (plate, local cell, composite cell, sink).
    let mut candidates: Vec<(usize, usize, usize, Sink)> = Vec::new();
    // (plate, local cell, front, shortening this step in km), row-major.
    let mut reached: Vec<(usize, usize, usize, f64)> = Vec::new();
    for c in (0..n * n).filter(|&c| geo.reach[c]) {
        let s = tf.site[c];
        let f = tf.fr.front_at[s];
        let (plate, l) = (usize::from(comp.plate_id[c]), comp.local[c]);
        // Upper-plate shortening this step in km (mm/yr x Myr).
        let short_km = short[s] * ctx.dt * r.gain;
        reached.push((plate, l, f, short_km));
        if strip_of[s] == usize::MAX {
            strip_of[s] = supplies.len();
            supplies.push(Supply {
                front: f,
                area: short_km * 1000.0 * p.base_m / ctx.cell_m,
            });
        }
        let ramp = geo.ramp[c];
        if ramp <= 0.0 {
            continue;
        }
        let local = &plates[plate].local;
        let code = local.orogeny[l];
        if code != 0 && code != RETRO_ARC_CODE && !matches!(code, 1 | 2 | 5) {
            continue;
        }
        let ceiling = (p.base_m + (r.max_m - p.base_m) * (2.0 * ramp).min(1.0)).min(side[c]);
        candidates.push((
            plate,
            l,
            c,
            Sink {
                strip: strip_of[s],
                front: f,
                weight: ramp,
                room: (ceiling - local.thickness[l]).max(0.0),
            },
        ));
    }
    // Once per local cell, the first in row-major order (as `stamp`); the
    // survivors keep row-major order, and `order` visits them by (plate, cell).
    let mut by_cell: Vec<usize> = (0..candidates.len()).collect();
    by_cell.sort_by_key(|&k| (candidates[k].0, candidates[k].1, k));
    let mut keep = vec![false; candidates.len()];
    let mut last = None;
    for &k in &by_cell {
        let key = (candidates[k].0, candidates[k].1);
        if last != Some(key) {
            keep[k] = true;
            last = Some(key);
        }
    }
    let mut index = vec![usize::MAX; candidates.len()];
    let mut cells = Vec::new();
    let mut sinks = Vec::new();
    for (k, (plate, l, c, sink)) in candidates.into_iter().enumerate() {
        if keep[k] {
            index[k] = sinks.len();
            cells.push((plate, l, c));
            sinks.push(sink);
        }
    }
    let order: Vec<usize> = by_cell
        .into_iter()
        .filter(|&k| keep[k])
        .map(|k| index[k])
        .collect();
    let (add, residual) = deposit(&sinks, &order, &supplies, fronts);
    let mut touches = Vec::new();
    for (&(plate, l, c), &add) in cells.iter().zip(&add) {
        let local = &plates[plate].local;
        let code = local.orogeny[l];
        let held = matches!(code, 1 | 2 | 5);
        let now = local.thickness[l];
        let f = tf.fr.front_at[tf.site[c]];
        let stamped =
            !held && (code == RETRO_ARC_CODE || now + add >= p.base_m + RETRO_ARC_STAMP_EXCESS_M);
        touches.push(Touch {
            plate,
            l,
            add,
            strain: add / now,
            stamp: stamped.then_some((tf.ids[f], tf.strike.at(c))),
            hold: held,
            belt: None,
        });
    }
    stamp(plates, touches, RETRO_ARC_CODE, ctx.t_end());
    let mut delivered = vec![0.0; fronts];
    for supply in &supplies {
        delivered[supply.front] += supply.area;
    }
    // Once per local cell, the first in row-major order (as `stamp`).
    reached.sort_by_key(|cell| (cell.0, cell.1));
    reached.dedup_by_key(|cell| (cell.0, cell.1));
    for (plate, l, f, short_km) in reached {
        let share = if delivered[f] > 0.0 {
            (residual[f] / delivered[f]).min(1.0)
        } else {
            0.0
        };
        let local = &mut plates[plate].local;
        local.shortening_km[l] =
            (local.shortening_km[l] + short_km * (1.0 + share)).min(SHORTENING_MAX_KM);
    }
    geo.reach
        .iter()
        .zip(&geo.ramp)
        .map(|(&reach, &ramp)| reach && ramp <= 0.0)
        .collect()
}

/// Wedge position on the final composite (KTD9): on every wedge cell of a
/// front active at the end of the history, its distance behind the arc-side
/// edge over its strip's wedge width (0 at the arc-side edge, toward 1 at the
/// front); 0 elsewhere. `book` is the episode book after the last step, so the
/// trench polarity matches the arcs; `t` is the history's end time.
pub(super) fn wedge_position(
    plates: &[Plate],
    comp: &Composite,
    bounds: &Boundaries,
    (n, cell_m): (usize, f64),
    p: &ArcParams,
    frame: &Frame,
    (book, t): (&Episodes, f64),
) -> Vec<f64> {
    let fr = trench_fronts(n, comp, bounds, book);
    if fr.list.is_empty() || p.retro.gain <= 0.0 {
        return vec![0.0; n * n];
    }
    let (r, samples) = front_rs(plates, comp, &fr, frame, (n, cell_m), p, (book, t, bounds));
    let shift = arc_shift_cells(p, &samples, (n, cell_m));
    let reach = arc_reach_cells(p, cell_m) + farthest_shift(&shift);
    let (dist, site) = front_transform(comp, &fr.mask, n, reach);
    let (short, _) = regime_rates(plates, &fr, &r, n, p);
    let tf = TrenchFronts {
        fr: &fr,
        ids: &[],
        dist: &dist,
        site: &site,
        arc_shift: &shift,
        strike: BandStrike::new((&site, &dist), n, cell_m, comp.wrapped, reach),
    };
    wedge_geometry(comp, &tf, &short, &p.retro, (n, cell_m))
        .ramp
        .into_iter()
        .map(|ramp| if ramp > 0.0 { 1.0 - ramp } else { 0.0 })
        .collect()
}

/// Sediment-cover parameters (`TectonicsParams` fields in f64; metres, Myr).
pub(super) struct CoverParams {
    /// Cover a stable platform approaches (basins approach
    /// `BASIN_COVER_FACTOR` times this).
    pub(super) max_m: f64,
    /// E-folding time of cover growth toward its target.
    pub(super) growth_myr: f64,
    /// E-folding time of cover loss on crust `HINTERLAND_EXCESS_M` or more
    /// above `base_m`.
    pub(super) erosion_myr: f64,
    pub(super) base_m: f64,
}

/// Sediment cover, once per step on every owned cell (KTD13). Oceanic crust
/// carries none (new seafloor starts bare and the history does not track
/// pelagic cover). On continental crust the cover approaches `max_m` on stable
/// platform and `BASIN_COVER_FACTOR` x `max_m` in basins, crust more than
/// `BASIN_DEPTH_M` below `base_m` (rifts and back-arc basins) or a wedge's
/// foreland (`foreland`, the composite cells `retro_wedge` returned), with
/// e-folding time `growth_myr`. Thickened crust erodes: with h its excess over
/// `base_m`, a share e = min(h / `HINTERLAND_EXCESS_M`, 1) of the growth is
/// withheld and the cover thins by exp(-e x step / `erosion_myr`), so orogen
/// hinterlands lose cover and their low fronts keep it.
pub(super) fn cover(
    plates: &mut [Plate],
    comp: &Composite,
    foreland: &[bool],
    ctx: &StepCtx,
    p: &CoverParams,
) {
    let mut basin_of: Vec<Vec<bool>> = plates
        .iter()
        .map(|pl| vec![false; pl.local.owned.len()])
        .collect();
    for (c, _) in foreland.iter().enumerate().filter(|&(_, &f)| f) {
        if comp.local[c] != NO_CELL {
            basin_of[usize::from(comp.plate_id[c])][comp.local[c]] = true;
        }
    }
    let grow = 1.0 - libm::exp(-ctx.dt / p.growth_myr);
    for (plate, foreland) in plates.iter_mut().zip(&basin_of) {
        let local = &mut plate.local;
        for l in (0..local.owned.len()).filter(|&l| local.owned[l]) {
            if local.crust_type[l] != CONTINENTAL {
                local.cover[l] = 0.0;
                continue;
            }
            let thickness = local.thickness[l];
            let basin = foreland[l] || thickness < p.base_m - BASIN_DEPTH_M;
            let target = if basin {
                BASIN_COVER_FACTOR * p.max_m
            } else {
                p.max_m
            };
            let eroding = ((thickness - p.base_m) / HINTERLAND_EXCESS_M).clamp(0.0, 1.0);
            let h = local.cover[l];
            let grown = h + (target - h).max(0.0) * grow * (1.0 - eroding);
            local.cover[l] = grown * libm::exp(-eroding * ctx.dt / p.erosion_myr);
        }
    }
}

/// Back-arc extension behind an extending margin (KTD12; findings section 2:
/// where the upper plate moves away from the trench, the crust behind the arc
/// stretches into a rift or basin, such as the Sea of Japan or the Aegean).
/// `ext` holds every front cell's extension rate (mm/yr): minus R minus the
/// neutral band times the coupling texture (`subduction`), zero on shortening
/// and neutral segments; every cell takes the rate of its nearest front cell.
/// Continental cells of the overriding plate whose distance to the trench lies
/// in the back-arc band (from `backarc_inner_m`, the arc massif's inland edge,
/// `backarc_width_m` wide) thin through `thin`, the per-cell thinning `rift`
/// uses, with stretch `extension_per_mm_yr` x rate x step x w, w =
/// smoothstep(1 - off / half) across the band, never below `floor_m`; they
/// take orogeny code 3, the step end time and the band strike (`BandStrike`)
/// as their fold angle. Cells in this step's collision zone (`collided`), or
/// holding collision or terrane memory stamped within `EPISODE_GAP_MYR` (an
/// episode still open, though its front may have vanished for a step), keep
/// their crust and memory: a collision shortening the upper plate wins over the
/// margin's extension. Each (downgoing, overriding) pair with at least one thinned
/// cell is one Rift contact for the step, so the event log grows by episodes,
/// not by cells; its rate is the mean extension rate over its cells.
fn back_arc(
    plates: &mut [Plate],
    comp: &Composite,
    tf: &TrenchFronts,
    ctx: &StepCtx,
    p: &RegimeParams,
    (ext, collided): (&[f64], &[bool]),
    book: &mut Episodes,
) {
    let n = ctx.n;
    if p.extension_per_mm_yr <= 0.0 || p.backarc_width_m <= 0.0 {
        return;
    }
    let half = 0.5 * p.backarc_width_m / ctx.cell_m;
    let middle = p.backarc_inner_m / ctx.cell_m + half;
    let active = [EventKind::Collision.code(), EventKind::Accretion.code()];
    // (front, plate, local cell, stretch, global strike), row-major.
    let mut cuts: Vec<(usize, usize, usize, f64, f64)> = Vec::new();
    let mut rates = vec![(0.0, 0usize); tf.fr.list.len()];
    for (c, &hit) in collided.iter().enumerate().take(n * n) {
        let s = tf.site[c];
        // The band starts as far beyond the massif as its front cell's arc is
        // beyond the scalar arc distance.
        let off = (tf.dist[c] - (middle + tf.arc_shift.get(s).copied().unwrap_or(0.0))).abs();
        let l = comp.local[c];
        if off >= half || l == NO_CELL || comp.crust_type[c] != CONTINENTAL {
            continue;
        }
        let f = tf.fr.front_at[s];
        let over = tf.fr.list[f].plates.1;
        let rate = ext[s];
        if comp.plate_id[c] != over || rate <= 0.0 || hit {
            continue;
        }
        let plate = usize::from(over);
        let local = &plates[plate].local;
        // A collision front can vanish for a step or two while the plates stay
        // in contact (`EPISODE_GAP_MYR`); its crust stays protected meanwhile.
        if active.contains(&local.orogeny[l]) && local.orogeny_t[l] >= ctx.t_end() - EPISODE_GAP_MYR
        {
            continue;
        }
        let w = smoothstep(1.0 - off / half);
        let stretch = p.extension_per_mm_yr * rate * ctx.dt * w;
        cuts.push((f, plate, l, stretch, tf.strike.at(c)));
        rates[f].0 += rate;
        rates[f].1 += 1;
    }
    let ids: Vec<Option<u16>> = tf
        .fr
        .list
        .iter()
        .zip(&rates)
        .map(|(front, &(sum, count))| {
            (count > 0).then(|| {
                let rate = sum / count as f64;
                book.contact(EventKind::Rift, front.plates, (ctx.t, ctx.t_end()), rate)
            })
        })
        .collect();
    // Once per local cell, the first in row-major order (as `stamp`).
    cuts.sort_by_key(|cut| (cut.1, cut.2));
    cuts.dedup_by_key(|cut| (cut.1, cut.2));
    for (f, plate, l, stretch, strike) in cuts {
        let Some(id) = ids[f] else { continue };
        let fold = plates[plate].axial_to_body(strike);
        thin(
            &mut plates[plate].local,
            l,
            stretch,
            p.floor_m,
            (id, fold),
            ctx.t_end(),
        );
    }
}

/// Trench parameters (`TectonicsParams` fields in f64, metres).
pub(super) struct TrenchParams {
    pub(super) width_m: f64,
    pub(super) depth_m: f64,
}

/// Extra seafloor depth of the active trenches (D-05) on the final composite: on
/// oceanic cells of the downgoing plate within `width_m` of its trench,
/// `depth_m` x (1 - smoothstep(d / width_m)) x min(1, closing / 50 mm/yr), so the
/// axis sits at the front and the taper is continuous; 0 elsewhere. `book` is the
/// episode book after the last step, so the trench polarity matches the arcs.
pub(super) fn trench_depth(
    comp: &Composite,
    bounds: &Boundaries,
    (n, cell_m): (usize, f64),
    p: &TrenchParams,
    book: &Episodes,
) -> Vec<f64> {
    let mut out = vec![0.0; n * n];
    let fr = trench_fronts(n, comp, bounds, book);
    if fr.list.is_empty() {
        return out;
    }
    let width = p.width_m / cell_m;
    let (dist, site) = front_transform(comp, &fr.mask, n, width);
    for c in 0..n * n {
        if dist[c] >= width || comp.crust_type[c] != OCEANIC {
            continue;
        }
        let front = &fr.list[fr.front_at[site[c]]];
        if comp.plate_id[c] != front.plates.0 {
            continue;
        }
        let scale = (front.rate() / TRENCH_FULL_RATE_MM_YR).min(1.0);
        out[c] = p.depth_m * (1.0 - smoothstep(dist[c] / width)) * scale;
    }
    out
}

/// One rift zone (findings section 2, continental rift): a line in the shared body
/// frame of the parent plate and its new half, which move as one while rifting.
pub(super) struct RiftZone {
    /// The plate indices of the parent and the new half.
    pub(super) plates: (usize, usize),
    /// A point on the split line and its unit normal, in body coordinates (cells).
    pub(super) point: (f64, f64),
    pub(super) normal: (f64, f64),
    /// The split line wanders from the straight line by up to `warp` cells over
    /// about `warp_wavelength` cells along strike, by noise keyed on `warp_key`
    /// (seed, continent cell, rift index), so a rift is not a ruled line.
    pub(super) warp: f64,
    pub(super) warp_wavelength: f64,
    pub(super) warp_key: (u64, (i32, i32), u64),
    /// Half-width of the thinning zone in cells.
    pub(super) zone: f64,
    /// Stretching rate at the axis (1/Myr): thickness falls by exp(-strain x dt).
    pub(super) strain: f64,
    /// Thickness at which the crust breaks up (m); thinning stops there.
    pub(super) floor_m: f64,
}

const SALT_RIFT_WARP: u64 = 0x5257_5250; // "RWRP"

impl RiftZone {
    /// Signed offset, in cells, of body point (bx, bz) from the warped split
    /// line, positive on the `normal` side.
    pub(super) fn offset(&self, bx: f64, bz: f64) -> f64 {
        let (dx, dz) = (bx - self.point.0, bz - self.point.1);
        let across = dx * self.normal.0 + dz * self.normal.1;
        let along = dz * self.normal.0 - dx * self.normal.1;
        let (seed, k, rift) = self.warp_key;
        let wander = fbm(
            seed,
            SALT_RIFT_WARP,
            k,
            3,
            2.0,
            0.5,
            along / self.warp_wavelength,
            rift as f64 * 7.31 + 0.5,
        );
        across - self.warp * wander
    }
}

/// Continental rifting (findings section 2: rift valleys are 30-60 km wide, about
/// the thickness of the stretched crust). Continental cells of both halves within
/// `zone` of the split line thin by exp(-strain x dt x w), with w =
/// smoothstep(1 - d / zone), never below `floor_m`, add the matching extension
/// (thinned / before - 1, negative) to their strain after releasing any earlier
/// shortening (see `accumulate`), and take the event id,
/// orogeny code 3, the step end time and the rift strike as their fold angle. Each plate updates its own local cells (both share
/// one body frame), so no global field is involved. Returns the thinnest crust
/// within one cell of the axis (infinite if none), which the history compares with
/// `floor_m` for breakup.
pub(super) fn rift(plates: &mut [Plate], z: &RiftZone, ctx: &StepCtx, id: u16) -> f64 {
    let mut axis = f64::INFINITY;
    // The rift line in the shared body frame runs along (-normal.z, normal.x).
    let fold = wrap_axial(libm::atan2(z.normal.0, -z.normal.1).to_degrees());
    for p in [z.plates.0, z.plates.1] {
        for l in 0..plates[p].local.owned.len() {
            let local = &plates[p].local;
            if !local.owned[l] || local.crust_type[l] != CONTINENTAL {
                continue;
            }
            let (bx, bz) = plates[p].cell_centre(l);
            let d = z.offset(bx, bz).abs();
            if d >= z.zone {
                continue;
            }
            let w = smoothstep(1.0 - d / z.zone);
            let thinned = thin(
                &mut plates[p].local,
                l,
                z.strain * ctx.dt * w,
                z.floor_m,
                (id, fold),
                ctx.t_end(),
            );
            if d < 1.0 {
                axis = axis.min(thinned);
            }
        }
    }
    axis
}

/// Extensional thinning of one local cell, shared by `rift` and `back_arc`
/// (KTD12): crust thicker than `floor_m` thins by exp(-`stretch`), never below
/// `floor_m`, and adds the matching extension (thinned / before - 1, negative)
/// to its strain after releasing any earlier shortening (`accumulate`); the cell
/// then takes the event id, orogeny code 3, time `t` and the fold angle (body
/// frame) of `stamp`. Returns the thickness after thinning.
fn thin(local: &mut Local, l: usize, stretch: f64, floor_m: f64, stamp: (u16, f64), t: f64) -> f64 {
    if local.thickness[l] > floor_m {
        let before = local.thickness[l];
        let thinned = (before * libm::exp(-stretch)).max(floor_m);
        local.thickness[l] = thinned;
        // Pure shear: crust thins by the factor the zone stretches by.
        local.strain[l] = accumulate(local.strain[l], thinned / before - 1.0);
    }
    // Extension through shortened crust collapses that shortening, also once
    // the crust has reached the floor.
    local.strain[l] = local.strain[l].min(0.0);
    local.event[l] = stamp.0;
    local.orogeny[l] = EventKind::Rift.code();
    local.orogeny_t[l] = t;
    local.fold[l] = stamp.1;
    local.thickness[l]
}

/// Strike-slip boundaries (findings section 2, transform). Transform boundary
/// cells between a pair are a Transform contact (rate: mean |shear|). Continental
/// cells of either plate within `zone_m` of that front that carry no collision,
/// terrane or rift memory take the event id, orogeny code 4, the step end time and the fault
/// strike as their fold angle; thickness does not change (the structure is
/// drawn in uplift, D-04).
pub(super) fn transform(
    plates: &mut [Plate],
    comp: &Composite,
    bounds: &Boundaries,
    ctx: &StepCtx,
    zone_m: f64,
    book: &mut Episodes,
) {
    let n = ctx.n;
    let mut fr = Fronts::new(n, comp.wrapped);
    for c in 0..n * n {
        if bounds.kind[c] == TRANSFORM {
            let (own, other) = (comp.plate_id[c], bounds.other[c]);
            fr.add(c, (own.min(other), own.max(other)), bounds.shear[c].abs());
        }
    }
    let fr = fr.prune();
    if fr.list.is_empty() {
        return;
    }
    let ids = fr.contacts(EventKind::Transform, ctx, book);
    let zone = zone_m / ctx.cell_m;
    let (dist, site) = front_transform(comp, &fr.mask, n, zone);
    let mut touches = Vec::new();
    let mut touch_site = Vec::new();
    let strike_slip = EventKind::Transform.code();
    for c in 0..n * n {
        if dist[c] >= zone || comp.local[c] == NO_CELL {
            continue;
        }
        // A fault zone is recorded on continental crust. Ocean floor keeps no
        // fault memory (stamping it painted most of the sea floor as
        // strike-slip over a history). A fault through a collision belt, a
        // terrane or a rift leaves that crust what it is; a margin that turns
        // from subduction to strike-slip (an arc) takes the newer setting.
        let keeps = [0, strike_slip, EventKind::Subduction.code()];
        if comp.crust_type[c] != CONTINENTAL || !keeps.contains(&comp.orogeny[c]) {
            continue;
        }
        let f = fr.front_at[site[c]];
        let (a, b) = fr.list[f].plates;
        let own = comp.plate_id[c];
        if own == a || own == b {
            touch_site.push(site[c]);
            touches.push(Touch {
                plate: usize::from(own),
                l: comp.local[c],
                add: 0.0,
                strain: 0.0,
                stamp: Some((ids[f], 0.0)),
                hold: false,
                belt: None,
            });
        }
    }
    let strikes = front_strikes(&fr, n, &wanted_sites(&touch_site, n));
    fill_strikes(&mut touches, &touch_site, &strikes);
    stamp(plates, touches, strike_slip, ctx.t_end());
}

/// Orogen relaxation (D-02; findings section 2: old ranges wear down while young
/// ones stay high). On every owned continental cell the step's rules neither
/// stamped nor deformed (`orogeny_t` and `deform_t` before `t`, the step end),
/// the excess thickness above `base_m` decays by `factor`, exp(-step_myr /
/// relax_myr) computed once per run. Oceanic crust and active cells are not
/// relaxed.
pub(super) fn relax(plates: &mut [Plate], factor: f64, base_m: f64, t: f64) {
    for plate in plates.iter_mut() {
        let local = &mut plate.local;
        for l in 0..local.owned.len() {
            let worn = local.owned[l]
                && local.crust_type[l] == CONTINENTAL
                && local.thickness[l] > base_m
                && local.orogeny_t[l] < t
                && local.deform_t[l] < t;
            if worn {
                // The loss slows as the excess falls below
                // `RESIDUAL_EXCESS_M`, so an old belt keeps a low root (a worn
                // range) instead of going flat. The slowing is smooth in the
                // excess, so a crest stays above its flanks.
                let excess = local.thickness[l] - base_m;
                let share = excess / (excess + RESIDUAL_EXCESS_M);
                local.thickness[l] = base_m + excess * (1.0 - (1.0 - factor) * share);
            }
        }
    }
}

/// Exact Euclidean distance, in cells, from every cell of an n x n grid to the
/// nearest `mask` cell (infinite when the mask is empty).
pub(crate) fn distance_transform(mask: &[bool], n: usize) -> Vec<f64> {
    // Two vertical sweeps give the exact distance to a site in each column.
    // The horizontal envelope can then overwrite that same grid, one row at a time.
    let mut distance = vec![f64::INFINITY; n * n];
    for i in 0..distance.len() {
        if mask[i] {
            distance[i] = 0.0;
        } else if i >= n {
            distance[i] = distance[i - n] + 1.0;
        }
    }
    for i in (0..distance.len().saturating_sub(n)).rev() {
        distance[i] = distance[i].min(distance[i + n] + 1.0);
    }
    let scratch = || (vec![0.0; n], vec![0usize; n], Envelope::new(n));
    crate::par::fill_runs(&mut distance, n, scratch, |(cost, arg, env), _, row| {
        for (cost, &vertical) in cost.iter_mut().zip(row.iter()) {
            *cost = vertical * vertical;
        }
        if env.transform(cost, row, arg) {
            for value in row {
                *value = value.sqrt();
            }
        }
    });
    distance
}

/// Exact Euclidean distance transform (Felzenszwalb and Huttenlocher 2012): a 1D
/// lower envelope of parabolas down every column, then along every row, on squared
/// distances that stay exact integers in f64 (add, mul and div only; one sqrt per
/// cell at the end). Returns the distance in cells and the index of the nearest
/// mask cell (`usize::MAX` when the mask is empty). Ties between equally near mask
/// cells are broken by the envelope's fixed scan order.
pub(crate) fn feature_transform(mask: &[bool], n: usize) -> (Vec<f64>, Vec<usize>) {
    envelope_transform(mask, n, 0)
}

/// The wrapped (toroidal) form of [`feature_transform`]: distance is measured
/// across the seam as well, so the result does not depend on where the grid
/// starts. Each column and then each row is laid out three times end to end
/// and the lower envelope runs over the tripled line; the middle copy is read
/// back. A nearest site is never more than n / 2 away along a line, so it
/// always lies inside the tripled line. Squared distances stay exact integers
/// in f64, as in the box form.
pub(crate) fn feature_transform_periodic(mask: &[bool], n: usize) -> (Vec<f64>, Vec<usize>) {
    envelope_transform(mask, n, n)
}

/// The wrapped feature transform for callers that only read cells within
/// `reach` cells of the mask: each line is extended by `reach` (plus one)
/// cells of its wrapped continuation on both sides instead of two whole
/// copies. A mask cell within `reach` of a cell lies within `reach` of it
/// along both axes, so wherever the nearest mask cell is within `reach` the
/// distance is exactly the wrapped one; farther away it is the distance to
/// some mask cell, not necessarily the nearest. Line work grows by 2 `reach`
/// / n over the box form rather than tripling.
pub(crate) fn feature_transform_wrapped_within(
    mask: &[bool],
    n: usize,
    reach: f64,
) -> (Vec<f64>, Vec<usize>) {
    let pad = if reach.is_finite() {
        (reach.max(0.0).ceil() as usize + 1).min(n)
    } else {
        n
    };
    envelope_transform(mask, n, pad)
}

/// The feature transform a rule on `comp` uses: the box form per tile, and on
/// the wrapped world the wrapped form, exact within `reach` cells
/// (`feature_transform_wrapped_within`).
fn front_transform(
    comp: &Composite,
    mask: &[bool],
    n: usize,
    reach: f64,
) -> (Vec<f64>, Vec<usize>) {
    if comp.wrapped {
        feature_transform_wrapped_within(mask, n, reach)
    } else {
        feature_transform(mask, n)
    }
}

/// The column and row passes of the feature transforms. Each line is laid out
/// with `pad` cells of its wrapped continuation before and after it (0 for the
/// box form, n for the fully wrapped one) and its own n cells read back from
/// the middle. Lines are independent, so they are split across threads
/// (`par::map_ranges`) with identical results for any thread count.
fn envelope_transform(mask: &[bool], n: usize, pad: usize) -> (Vec<f64>, Vec<usize>) {
    let len = n + 2 * pad;
    // Line position q holds cell (q + n - pad mod n) mod n.
    let shift = n - pad % n;
    let axis: Vec<usize> = (0..len).map(|q| (q + shift) % n).collect();
    let scratch = || {
        (
            vec![f64::INFINITY; len],
            vec![0.0; len],
            vec![0usize; len],
            Envelope::new(len),
        )
    };
    // Run i holds column i: its squared distances and nearest rows.
    let mut columns = vec![(f64::INFINITY, usize::MAX); n * n];
    crate::par::fill_runs(&mut columns, n, Vec::new, |sites, i, out| {
        sites.clear();
        sites.extend((0..len).filter(|&q| mask[axis[q] * n + i]));
        // All column sites have zero cost. Their boundaries are midpoints,
        // and the earlier padded site wins an exact tie as in the envelope.
        let mut start = 0;
        for (k, &site) in sites.iter().enumerate() {
            let end = sites.get(k + 1).map_or(n, |&next| {
                (site.midpoint(next) + 1).saturating_sub(pad).min(n)
            });
            for (j, value) in out[start..end].iter_mut().enumerate() {
                let delta = (pad + start + j).abs_diff(site) as f64;
                *value = (delta * delta, axis[site]);
            }
            start = end;
        }
    });
    let mut rows = vec![(f64::INFINITY, usize::MAX); n * n];
    crate::par::fill_runs(&mut rows, n, scratch, |(f, d, arg, env), j, out| {
        for (q, v) in f.iter_mut().enumerate() {
            *v = columns[axis[q] * n + j].0;
        }
        if env.transform(f, d, arg) {
            for (i, o) in out.iter_mut().enumerate() {
                let col = axis[arg[pad + i]];
                *o = (d[pad + i].sqrt(), columns[col * n + j].1 * n + col);
            }
        }
    });
    drop(columns);
    rows.into_iter().unzip()
}

/// Scratch space for the 1D squared-distance transform.
struct Envelope {
    v: Vec<usize>,
    z: Vec<f64>,
}

impl Envelope {
    fn new(n: usize) -> Envelope {
        Envelope {
            v: vec![0; n],
            z: vec![0.0; n + 1],
        }
    }

    /// d[q] = min over p of (q - p)^2 + f[p], with arg[q] the minimising p, over the
    /// finite entries of `f`. Returns false (outputs untouched) when none is finite.
    fn transform(&mut self, f: &[f64], d: &mut [f64], arg: &mut [usize]) -> bool {
        let n = f.len();
        let mut k = 0usize;
        let mut any = false;
        for q in 0..n {
            if !f[q].is_finite() {
                continue;
            }
            let qf = q as f64;
            if !any {
                any = true;
                self.v[0] = q;
                self.z[0] = f64::NEG_INFINITY;
                self.z[1] = f64::INFINITY;
                continue;
            }
            loop {
                let p = self.v[k];
                let pf = p as f64;
                let s = ((f[q] + qf * qf) - (f[p] + pf * pf)) / (2.0 * qf - 2.0 * pf);
                // z[0] is -inf, so this never pops past k = 0.
                if s <= self.z[k] {
                    k -= 1;
                    continue;
                }
                k += 1;
                self.v[k] = q;
                self.z[k] = s;
                self.z[k + 1] = f64::INFINITY;
                break;
            }
        }
        if !any {
            return false;
        }
        let mut k = 0usize;
        for q in 0..n {
            let qf = q as f64;
            while self.z[k + 1] < qf {
                k += 1;
            }
            let p = self.v[k];
            let dq = qf - p as f64;
            d[q] = dq * dq + f[p];
            arg[q] = p;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::tectonics::history::INTERIOR;
    use crate::stages::tectonics::plates::{
        Cell, GapRule, composite, composite_wrapped, suture_hole_cap_cells,
    };

    #[test]
    fn world_neighbours_wrap_in_the_same_order() {
        assert_eq!(neighbours(4, 5, false).collect::<Vec<_>>(), [6, 9, 4, 1]);
        assert_eq!(neighbours(4, 5, true).collect::<Vec<_>>(), [6, 9, 4, 1]);
        assert_eq!(neighbours(4, 0, false).collect::<Vec<_>>(), [1, 4]);
        assert_eq!(neighbours(4, 0, true).collect::<Vec<_>>(), [1, 4, 3, 12]);
    }

    /// Brute-force distance and nearest site (ties to the lower index).
    fn brute(mask: &[bool], n: usize) -> Vec<f64> {
        (0..n * n)
            .map(|c| {
                let (i, j) = ((c % n) as f64, (c / n) as f64);
                (0..n * n)
                    .filter(|&s| mask[s])
                    .map(|s| {
                        let (si, sj) = ((s % n) as f64, (s / n) as f64);
                        ((si - i) * (si - i) + (sj - j) * (sj - j)).sqrt()
                    })
                    .fold(f64::INFINITY, f64::min)
            })
            .collect()
    }

    #[test]
    fn distance_only_matches_feature_distances_for_every_three_by_three_mask() {
        for bits in 0u16..512 {
            let mask: Vec<_> = (0..9).map(|i| bits & (1 << i) != 0).collect();
            assert_eq!(distance_transform(&mask, 3), feature_transform(&mask, 3).0);
        }
    }

    #[test]
    fn vertical_ties_choose_the_earlier_site_in_the_padded_column() {
        let mut mask = [false; 16];
        mask[4] = true;
        mask[12] = true;
        for pad in 0..=4 {
            let (distance, site) = envelope_transform(&mask, 4, pad);
            assert_eq!(distance[0], 1.0);
            assert_eq!(site[0], if pad == 0 { 4 } else { 12 });
            assert_eq!((distance[8], site[8]), (1.0, 4));
        }
    }

    #[test]
    fn feature_transform_is_exact() {
        let n = 23;
        let mask: Vec<bool> = (0..n * n)
            .map(|c| (c * 7919 + 13) % 41 == 0 || c == 5 * n + 17)
            .collect();
        let (dist, site) = feature_transform(&mask, n);
        let want = brute(&mask, n);
        for c in 0..n * n {
            assert_eq!(dist[c].to_bits(), want[c].to_bits(), "cell {c}");
            assert!(
                mask[site[c]],
                "cell {c}: site {} is not a mask cell",
                site[c]
            );
            let (i, j, si, sj) = (c % n, c / n, site[c] % n, site[c] / n);
            let (dx, dz) = (si as f64 - i as f64, sj as f64 - j as f64);
            let dd = (dx * dx + dz * dz).sqrt();
            assert_eq!(dd.to_bits(), dist[c].to_bits(), "cell {c}: site distance");
        }
    }

    /// The coupling texture belongs to the overriding plate's body frame: a body
    /// point keeps its texture after the plate rotates and moves (the trench
    /// masks are rebuilt every step, the plate frame is not), and it varies
    /// along the margin and between plates. It scales the regime's rates and
    /// never switches a margin off: with the default mean and contrast it stays
    /// within mean +/- contrast, above zero.
    // U12 restatement: was coupling in 0..=1 at mean 0.4, contrast 1.5, where
    // a clamped zero switched segments off; the frame, variation and per-plate
    // checks are unchanged.
    #[test]
    fn coupling_follows_the_overriding_plate() {
        let p = CouplingParams {
            mean: 1.0,
            contrast: 0.6,
            wavelength_cells: 30.0,
            key: (7, (1, -2)),
        };
        let mut plate = Plate::new(3, (20.0, 20.0), 40, &[]);
        let body: Vec<(f64, f64)> = (0..12)
            .map(|k| (4.5 + 3.0 * f64::from(k), 12.5 + 1.5 * f64::from(k)))
            .collect();
        let at = |plate: &Plate| -> Vec<f64> {
            body.iter()
                .map(|&(bx, bz)| {
                    let (x, z) = plate.to_global(bx, bz);
                    front_coupling(&p, plate, x, z)
                })
                .collect()
        };
        let before = at(&plate);
        plate.advance(0.35, 6.25, -3.5);
        let after = at(&plate);
        for (k, (a, b)) in before.iter().zip(&after).enumerate() {
            assert!((a - b).abs() < 1e-9, "point {k}: {a} then {b}");
            assert!((0.4..=1.6).contains(a) && *a > 0.0, "point {k}: {a}");
        }
        let (lo, hi) = before.iter().fold((f64::INFINITY, 0.0f64), |(lo, hi), &v| {
            (lo.min(v), hi.max(v))
        });
        assert!(hi - lo > 0.1, "coupling barely varies: {lo}..{hi}");
        let other = Plate::new(4, (20.0, 20.0), 40, &[]);
        assert_ne!(before, at(&other), "two plates share one coupling field");
    }

    #[test]
    fn empty_mask_is_infinitely_far() {
        let (dist, site) = feature_transform(&[false; 16], 4);
        assert!(dist.iter().all(|d| d.is_infinite()));
        assert!(site.iter().all(|&s| s == usize::MAX));
    }

    #[test]
    fn episodes_merge_consecutive_steps_and_split_after_a_gap() {
        let mut book = Episodes::default();
        let pair = (0, 1);
        let contact = |book: &mut Episodes, t: f64, rate: f64| {
            book.contact(EventKind::Collision, pair, (t, t + 2.0), rate)
        };
        assert_eq!(contact(&mut book, 0.0, 10.0), 1);
        book.end_step(2.0);
        // A missing step within EPISODE_GAP_MYR keeps the episode open.
        book.end_step(4.0);
        assert_eq!(contact(&mut book, 4.0, 30.0), 1);
        book.end_step(6.0);
        for t in [8.0, 10.0, 12.0, 14.0, 16.0, 18.0] {
            book.end_step(t);
        }
        assert_eq!(contact(&mut book, 18.0, 5.0), 2);
        let events = book.into_events();
        assert_eq!(events.len(), 2);
        assert_eq!((events[0].t_start_myr, events[0].t_end_myr), (0.0, 6.0));
        assert_eq!(events[0].peak_rate_mm_yr, 30.0);
        assert_eq!(events[1].t_start_myr, 18.0);
    }

    #[test]
    fn a_seeded_episode_keeps_its_times_and_is_never_extended() {
        let mut book = Episodes::with_cap(MAX_WORLD_EVENTS);
        let pair = (0, 1);
        assert_eq!(book.seed(EventKind::Collision, pair, (-350.0, -300.0)), 1);
        assert_eq!(book.seed(EventKind::Collision, pair, (-700.0, -650.0)), 2);
        assert_eq!(
            book.contact(EventKind::Collision, pair, (0.0, 0.5), 10.0),
            3
        );
        let events = book.into_world_events();
        assert_eq!(events.len(), 3);
        assert_eq!(
            (events[0].t_start_myr, events[0].t_end_myr),
            (-350.0, -300.0)
        );
        assert_eq!(
            (events[1].t_start_myr, events[1].t_end_myr),
            (-700.0, -650.0)
        );
        assert_eq!((events[2].t_start_myr, events[2].t_end_myr), (0.0, 0.5));
    }

    /// Critical-taper widening lives on the open episode: it accumulates, clamps
    /// at its bound and starts again at 0 when a later episode opens.
    #[test]
    fn episode_widening_accumulates_clamps_and_closes_with_the_episode() {
        let mut book = Episodes::default();
        let pair = (0, 1);
        book.contact(EventKind::Collision, pair, (0.0, 2.0), 40.0);
        book.end_step(2.0);
        assert_eq!(book.widening(EventKind::Collision, pair), 0.0);
        assert_eq!(book.widening(EventKind::Collision, (0, 2)), 0.0);
        assert_eq!(book.widening(EventKind::Subduction, pair), 0.0);
        book.widen(EventKind::Collision, pair, 3000.0, 10_000.0);
        book.widen(EventKind::Collision, pair, 3000.0, 10_000.0);
        assert_eq!(book.widening(EventKind::Collision, pair), 6000.0);
        book.widen(EventKind::Collision, pair, 9000.0, 10_000.0);
        assert_eq!(book.widening(EventKind::Collision, pair), 10_000.0);
        // No contact for longer than EPISODE_GAP_MYR closes the episode.
        for t in [4.0, 6.0, 8.0, 10.0, 12.0, 14.0] {
            book.end_step(t);
        }
        book.contact(EventKind::Collision, pair, (14.0, 16.0), 40.0);
        assert_eq!(book.widening(EventKind::Collision, pair), 0.0);
    }

    /// Pitfall 10: 300 distinct episodes keep the log at 255 and reuse the newest
    /// event of the same kind and pair, else the newest of the same kind; every
    /// episode opened on a full log is counted (REVIEW WR-02).
    #[test]
    fn event_log_is_capped_at_255_with_reuse() {
        let mut book = Episodes::default();
        let mut opened_on_full_log = 0u32;
        for k in 0..300u32 {
            let pair = ((k % 16) as u8, (k / 16) as u8);
            let t = f64::from(k) * 20.0;
            if book.events.len() == MAX_EVENTS {
                opened_on_full_log += 1;
            } else {
                assert_eq!(book.reused(), 0, "episode {k}: the log still has room");
            }
            let id = book.contact(EventKind::Collision, pair, (t, t + 1.0), 1.0);
            book.end_step(t + 1.0 + 2.0 * EPISODE_GAP_MYR);
            assert!(usize::from(id) <= MAX_EVENTS && id >= 1);
            if k == 255 {
                // Pair (15, 15) is new: the newest Collision event is reused.
                assert_eq!(id, 255);
            }
        }
        assert_eq!(book.reused(), opened_on_full_log);
        // Pair (0, 1) (k = 16) exists: it is reused, not a new id.
        let id = book.contact(EventKind::Collision, (0, 1), (9000.0, 9001.0), 9.0);
        assert_eq!(id, 17);
        assert_eq!(book.reused(), opened_on_full_log + 1);
        let events = book.into_events();
        assert_eq!(events.len(), MAX_EVENTS);
        assert_eq!(events[16].t_end_myr, 9001.0);
        for (k, e) in events.iter().enumerate() {
            assert_eq!(usize::from(e.id), k + 1);
        }
    }

    /// The world's book keeps going past 255 episodes: 1,000 separate
    /// episodes of 300 plate pairs and four kinds take ids 1..=1000, one each,
    /// with no reuse.
    #[test]
    fn the_world_event_log_keeps_distinct_ids_past_255() {
        let mut book = Episodes::with_cap(MAX_WORLD_EVENTS);
        let kinds = [
            EventKind::Collision,
            EventKind::Subduction,
            EventKind::Rift,
            EventKind::Transform,
        ];
        for k in 0..1000u32 {
            let pair = ((k % 20) as u8, (k / 20 % 15) as u8);
            let t = f64::from(k) * 20.0;
            let kind = kinds[(k / 300) as usize];
            let id = book.contact(kind, pair, (t, t + 1.0), 1.0);
            assert_eq!(u32::from(id), k + 1, "episode {k}");
            book.end_step(t + 1.0 + 2.0 * EPISODE_GAP_MYR);
        }
        assert_eq!(book.reused(), 0);
        let events = book.into_world_events();
        assert_eq!(events.len(), 1000);
        for (k, e) in events.iter().enumerate() {
            assert_eq!(usize::from(e.id), k + 1);
        }
    }

    // A straight subduction margin: oceanic plate 0 west of column
    // `TRENCH_COL + 1` goes down under continental plate 1 at 50 mm/yr, on
    // 5 km cells. The arc band (50 +/- 10 km) covers columns 17-21; the
    // wedge's arc-side edge is 40 km from the trench (column 17) and its
    // width cap 60 km (to column 29); the back-arc band (from 60 km, 40 km
    // wide) covers columns 21-29. The rules run in the global frame
    // (`Frame::default()`), so the plates' own velocities set R: by default
    // the continent moves west (trenchward) at 30 mm/yr and the ocean east at
    // 40 mm/yr, R = 30 + 20 = 50 mm/yr, a shortening margin. The continent
    // carries `COVER_M` of cover and, by default, the shortening of a mature
    // margin (`MATURE_KM`), whose wedge fills the cap.
    const N: usize = 40;
    const TRENCH_COL: usize = 9;
    const BASE_M: f64 = 35_000.0;
    const STEP: StepCtx = StepCtx {
        n: N,
        cell_m: 5000.0,
        t: 100.0,
        dt: 5.0,
    };
    const T_END: f64 = 105.0;
    const RELAX: f64 = 0.9;
    const COVER_M: f64 = 4000.0;
    /// Accumulated shortening whose wedge (`wedge_width_m` at `COVER_M` and a
    /// 6 degree taper: 89 km) fills the 60 km cap.
    const MATURE_KM: f64 = 1000.0;

    fn margin() -> (Vec<Plate>, Composite, Boundaries) {
        margin_moving(-30.0, 40.0)
    }

    /// The straight mature margin with the continent moving at `land_vx` and
    /// the ocean at `ocean_vx` (mm/yr, +x is east, away from the ocean).
    fn margin_moving(land_vx: f64, ocean_vx: f64) -> (Vec<Plate>, Composite, Boundaries) {
        margin_with(land_vx, ocean_vx, MATURE_KM)
    }

    /// The straight margin moving as in `margin_moving`, its continent
    /// carrying `shortening_km` of accumulated shortening.
    fn margin_with(
        land_vx: f64,
        ocean_vx: f64,
        shortening_km: f64,
    ) -> (Vec<Plate>, Composite, Boundaries) {
        let (mut ocean, mut land) = (Vec::new(), Vec::new());
        for j in 0..N {
            for i in 0..N {
                let (crust_type, thickness, birth) = if i <= TRENCH_COL {
                    (OCEANIC, 7000.0, 50.0)
                } else {
                    (CONTINENTAL, BASE_M, -500.0)
                };
                let cell = Cell {
                    i,
                    j,
                    crust_type,
                    thickness,
                    birth,
                };
                if i <= TRENCH_COL {
                    ocean.push(cell);
                } else {
                    land.push(cell);
                }
            }
        }
        let mut plates = vec![
            Plate::new(0, (5.0, 20.0), N, &ocean),
            Plate::new(1, (25.0, 20.0), N, &land),
        ];
        plates[0].vx = ocean_vx;
        plates[1].vx = land_vx;
        let land = &mut plates[1].local;
        for l in (0..land.owned.len()).filter(|&l| land.owned[l]) {
            land.cover[l] = COVER_M;
            land.shortening_km[l] = shortening_km;
        }
        let rule = GapRule {
            edge_band: 0.0,
            thickness: 7000.0,
            birth_new: T_END,
            birth_edge: T_END,
            suture_thickness: BASE_M,
            suture_birth: -500.0,
        };
        let comp = composite(&mut plates, N, &rule);
        let mut bounds = Boundaries {
            kind: vec![INTERIOR; N * N],
            closing: vec![0.0; N * N],
            shear: vec![0.0; N * N],
            other: vec![0; N * N],
        };
        for j in 0..N {
            for (i, other) in [(TRENCH_COL, 1), (TRENCH_COL + 1, 0)] {
                let c = j * N + i;
                bounds.kind[c] = CONVERGENT;
                bounds.closing[c] = 50.0;
                bounds.other[c] = other;
            }
        }
        (plates, comp, bounds)
    }

    /// The test margin's arc, with a massif no wider than the arc band
    /// (`massif_params` gives a broad one).
    fn arc_params() -> ArcParams {
        ArcParams {
            distance_m: 50_000.0,
            width_m: 10_000.0,
            base_m: BASE_M,
            massif_m: 10_000.0,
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
                backarc_inner_m: 60_000.0,
                backarc_width_m: 40_000.0,
                floor_m: 15_000.0,
            },
            law: TrenchLaw::Kinematic,
        }
    }

    /// The test margin's arc on a massif reaching `massif_m` inland of the
    /// front, the back-arc band starting at the massif's inland edge, as
    /// `history::run` places it.
    fn massif_params(massif_m: f64) -> ArcParams {
        let mut p = arc_params();
        p.massif_m = massif_m;
        p.regime.backarc_inner_m = p.distance_m + massif_m;
        p
    }

    /// Writes plate-1 memory on every cell of column `col` in rows `rows`.
    fn set_memory(
        plates: &mut [Plate],
        comp: &Composite,
        col: usize,
        rows: std::ops::Range<usize>,
        (thickness, event, orogeny, orogeny_t): (f64, u16, u8, f64),
    ) {
        for j in rows {
            let l = comp.local[j * N + col];
            let local = &mut plates[1].local;
            local.thickness[l] = thickness;
            local.event[l] = event;
            local.orogeny[l] = orogeny;
            local.orogeny_t[l] = orogeny_t;
        }
    }

    /// Plate-1 (thickness, event, orogeny, orogeny_t, deform_t) at a cell.
    fn memory(plates: &[Plate], comp: &Composite, c: usize) -> (f64, u16, u8, f64, f64) {
        let (l, local) = (comp.local[c], &plates[1].local);
        (
            local.thickness[l],
            local.event[l],
            local.orogeny[l],
            local.orogeny_t[l],
            local.deform_t[l],
        )
    }

    fn run_margin(plates: &mut [Plate], comp: &Composite, bounds: &Boundaries) {
        let mut book = Episodes::default();
        let frame = Frame::default();
        let collided = vec![false; N * N];
        subduction(
            plates,
            comp,
            bounds,
            &STEP,
            &arc_params(),
            &frame,
            &collided,
            &mut book,
        );
    }

    /// One subduction step on the margin moving as given, under `law`: the
    /// bits of every continental cell's thickness, memory and shortening.
    fn step_under(law: TrenchLaw, land_vx: f64, ocean_vx: f64) -> Vec<u64> {
        let (mut plates, comp, bounds) = margin_moving(land_vx, ocean_vx);
        let mut p = arc_params();
        // The scalar arc sits at the physical law's 20 km lower bound, so a
        // margin whose law changes only the regime keeps its arc.
        p.distance_m = 20_000.0;
        p.law = law;
        let mut book = Episodes::default();
        let collided = vec![false; N * N];
        subduction(
            &mut plates,
            &comp,
            &bounds,
            &STEP,
            &p,
            &Frame::default(),
            &collided,
            &mut book,
        );
        let local = &plates[1].local;
        let mut bits = Vec::new();
        for l in 0..local.owned.len() {
            bits.extend([
                local.thickness[l].to_bits(),
                u64::from(local.event[l]),
                u64::from(local.orogeny[l]),
                local.orogeny_t[l].to_bits(),
                local.shortening_km[l].to_bits(),
            ]);
        }
        bits
    }

    /// With no rollback gain and no anchoring the subduction laws are the
    /// kinematic rule: one step on a shortening and on an extending margin
    /// leaves the same bits either way.
    #[test]
    fn a_physical_margin_with_zero_gain_matches_the_kinematic_margin() {
        // A steep dip and the smallest arc scale clamp the arc to 20 km.
        let zero = SubductionParams {
            rollback_gain_mm_yr: 0.0,
            trench_anchor: 0.0,
            arc_scale: 0.1,
            arc_smooth_m: 50_000.0,
            dip_base_deg: 80.0,
        };
        for (land_vx, ocean_vx) in [(-30.0, 40.0), (30.0, 0.0), (0.0, 10.0)] {
            let kinematic = step_under(TrenchLaw::Kinematic, land_vx, ocean_vx);
            let physical = step_under(TrenchLaw::Physical(zero), land_vx, ocean_vx);
            assert_eq!(kinematic, physical, "land {land_vx}, ocean {ocean_vx}");
        }
        // The laws are not a no-op: a buoyancy gain moves a neutral margin.
        let gain = SubductionParams {
            rollback_gain_mm_yr: 40.0,
            ..zero
        };
        assert_ne!(
            step_under(TrenchLaw::Kinematic, 0.0, 10.0),
            step_under(TrenchLaw::Physical(gain), 0.0, 10.0),
        );
    }

    /// Under the physical law each front cell places its volcanic front at its
    /// own arc distance, not the scalar `distance_m` (50 km here): with a
    /// shallow dip the arc sits farther inland, and the arc reach follows it.
    #[test]
    fn a_physical_margin_places_its_volcanic_front_at_its_own_arc_distance() {
        let shallow = SubductionParams {
            rollback_gain_mm_yr: 0.0,
            trench_anchor: 0.0,
            arc_scale: 0.5,
            // Short, so the tile's tilted edge rows stay out of the inner rows.
            arc_smooth_m: 10_000.0,
            dip_base_deg: 40.0,
        };
        let (mut plates, comp, bounds) = margin();
        let mut p = arc_params();
        p.law = TrenchLaw::Physical(shallow);
        let mut book = Episodes::default();
        let (_, volcanic, samples) = subduction_with_front(
            &mut plates,
            &comp,
            &bounds,
            &STEP,
            &p,
            &Frame::default(),
            &vec![false; N * N],
            &mut book,
        );
        // Away from the tile's edge rows, where the trench normal tilts, a
        // straight margin has one arc distance.
        let inner = |c: usize| (10..N - 10).contains(&(c / N));
        let arc_m = samples
            .iter()
            .find(|s| s.cell / N == N / 2)
            .and_then(|s| s.margin)
            .expect("physical samples carry margins")
            .arc_m;
        assert!(
            samples
                .iter()
                .filter(|s| inner(s.cell))
                .all(|s| s.margin.is_some_and(|m| (m.arc_m - arc_m).abs() < 1e-6)),
            "a straight margin has one arc distance"
        );
        // The trench is column 9 and the cells are 5 km: the front sits
        // `arc_m / 5 km` columns inland, well beyond the scalar 50 km.
        assert!(arc_m > 60_000.0, "{arc_m}");
        let want = TRENCH_COL as f64 + arc_m / STEP.cell_m;
        assert!(!volcanic.is_empty());
        for &c in volcanic.iter().filter(|&&c| inner(c)) {
            let col = (c % N) as f64;
            assert!((col - want).abs() <= 1.0, "column {col}, wanted {want}");
        }
    }

    /// Along a trench neighbouring front cells' arc distances differ by at most
    /// one cell (WR-03). An oblique trench's raster normal follows stair steps,
    /// so the closing rate the laws see swings from cell to cell; here every
    /// other row of the margin closes at 0 and 150 mm/yr, which alone put the
    /// arcs several cells apart. Smoothed, none are more than one cell apart
    /// and the volcanic front follows.
    #[test]
    fn along_a_trench_neighbouring_arcs_differ_by_at_most_one_cell() {
        let (slow, fast) = (0.0, 150.0);
        let laws = SubductionParams {
            rollback_gain_mm_yr: 10.0,
            trench_anchor: 0.0,
            arc_scale: 0.5,
            arc_smooth_m: 50_000.0,
            dip_base_deg: 45.0,
        };
        // The premise: the raw laws' arcs are far apart for the two rates.
        let raw = |closing_mm_yr: f64| {
            let input = MarginInput {
                v_up: 0.0,
                v_sub: 0.0,
                closing_mm_yr,
                age_myr: 55.0,
                episode_myr: 20.0,
                offset_mm_yr: 0.0,
            };
            subduction::margin(&input, &laws).arc_m / STEP.cell_m
        };
        assert!(
            (raw(slow) - raw(fast)).abs() > 3.0,
            "{} {}",
            raw(slow),
            raw(fast)
        );

        let (mut plates, comp, mut bounds) = margin();
        for j in 0..N {
            for i in [TRENCH_COL, TRENCH_COL + 1] {
                bounds.closing[j * N + i] = if j % 2 == 0 { slow } else { fast };
            }
        }
        let mut p = arc_params();
        p.law = TrenchLaw::Physical(laws);
        let (_, volcanic, samples) = subduction_with_front(
            &mut plates,
            &comp,
            &bounds,
            &STEP,
            &p,
            &Frame::default(),
            &vec![false; N * N],
            &mut Episodes::default(),
        );
        assert!(samples.len() >= N);
        let arcs: Vec<(usize, f64)> = samples
            .iter()
            .map(|s| {
                (
                    s.cell,
                    s.margin.expect("physical margin").arc_m / STEP.cell_m,
                )
            })
            .collect();
        let mut widest: f64 = 0.0;
        for &(a, arc_a) in &arcs {
            for &(b, arc_b) in &arcs {
                let near = (a % N).abs_diff(b % N) <= 1 && (a / N).abs_diff(b / N) <= 1;
                if a != b && near {
                    widest = widest.max((arc_a - arc_b).abs());
                }
            }
        }
        assert!(widest <= 1.0 + 1e-9, "widest step {widest} cells");
        // The volcanic front is placed from them: neighbouring rows' fronts are
        // within a cell of each other, plus the band's half-cell rounding.
        let col = |j: usize| {
            volcanic
                .iter()
                .find(|&&c| c / N == j && c % N > TRENCH_COL + 1)
                .map(|&c| c % N)
        };
        let mut compared = 0;
        for j in 1..N - 1 {
            if let (Some(a), Some(b)) = (col(j), col(j + 1)) {
                assert!(a.abs_diff(b) <= 2, "rows {j}, {}: {a} then {b}", j + 1);
                compared += 1;
            }
        }
        assert!(compared > N / 2, "{compared} row pairs compared");
    }

    /// Under the physical law the retro-arc wedge moves with its own arc (WR-02):
    /// the wedge's arc-side edge keeps its offset from the arc, so with a
    /// shallow dip the arc and the wedge both lie inland of where the scalar
    /// distance puts them. Under the kinematic law the wedge starts where it
    /// always did (column 17 of this margin).
    #[test]
    fn the_physical_wedge_moves_with_its_own_arc() {
        let first_column = |law: TrenchLaw| -> (usize, f64) {
            let (plates, comp, bounds) = margin();
            let mut p = arc_params();
            p.law = law;
            let book = Episodes::default();
            let fr = trench_fronts(N, &comp, &bounds, &book);
            let (_, samples) = front_rs(
                &plates,
                &comp,
                &fr,
                &Frame::default(),
                (N, STEP.cell_m),
                &p,
                (&book, STEP.t + STEP.dt, &bounds),
            );
            let arc_m = samples
                .iter()
                .find(|s| s.cell / N == N / 2)
                .and_then(|s| s.margin)
                .map_or(p.distance_m, |m| m.arc_m);
            let field = wedge_position(
                &plates,
                &comp,
                &bounds,
                (N, STEP.cell_m),
                &p,
                &Frame::default(),
                (&book, STEP.t + STEP.dt),
            );
            let col = (0..N)
                .find(|&i| field[(N / 2) * N + i] > 0.0)
                .expect("a mature shortening margin has a wedge");
            (col, arc_m)
        };
        let (kinematic_col, scalar_arc) = first_column(TrenchLaw::Kinematic);
        let shallow = SubductionParams {
            rollback_gain_mm_yr: 0.0,
            trench_anchor: 0.0,
            arc_scale: 0.5,
            arc_smooth_m: 10_000.0,
            dip_base_deg: 40.0,
        };
        let (physical_col, arc_m) = first_column(TrenchLaw::Physical(shallow));
        let moved = (arc_m - scalar_arc) / STEP.cell_m;
        assert!(moved > 3.0, "the shallow arc is {moved} cells inland");
        let wanted = kinematic_col as f64 + moved;
        assert!(
            (physical_col as f64 - wanted).abs() <= 1.0,
            "wedge from column {physical_col}, wanted {wanted}"
        );
    }

    /// Shortening reaches older arc crust inside its band: the cell thickens and
    /// keeps its arc code, event id and age, and records the deformation time.
    #[test]
    fn shortening_thickens_old_arc_crust_without_restamping_it() {
        let (mut plates, comp, bounds) = margin();
        // Column 24 is 75 km from the trench: in the shortening band, past the arc.
        set_memory(&mut plates, &comp, 24, 0..N, (BASE_M, 7, 2, 60.0));
        run_margin(&mut plates, &comp, &bounds);
        let (thickness, event, orogeny, orogeny_t, deform_t) = memory(&plates, &comp, 20 * N + 24);
        assert!(
            thickness > BASE_M + 500.0,
            "old arc crust gained {thickness}"
        );
        assert_eq!((event, orogeny, orogeny_t), (7, 2, 60.0));
        assert_eq!(deform_t, T_END);
    }

    /// An arc cell the shortening band has left behind keeps its added crust
    /// through the step it last thickened and relaxes from the next step on.
    #[test]
    fn deformed_arc_crust_relaxes_only_after_its_last_thickening() {
        let (mut plates, comp, bounds) = margin();
        set_memory(&mut plates, &comp, 24, 0..N, (BASE_M, 7, 2, 60.0));
        run_margin(&mut plates, &comp, &bounds);
        let c = 20 * N + 24;
        let thickened = memory(&plates, &comp, c).0;
        relax(&mut plates, RELAX, BASE_M, T_END);
        assert_eq!(
            memory(&plates, &comp, c).0,
            thickened,
            "relaxed while deforming"
        );
        relax(&mut plates, RELAX, BASE_M, T_END + STEP.dt);
        let worn = memory(&plates, &comp, c).0;
        assert!(
            worn < thickened && worn > BASE_M,
            "no relaxation after the band left: {thickened} then {worn}"
        );
    }

    /// The arc does not relabel collision or terrane crust stamped this step: it
    /// thickens it toward the arc's goal and records the deformation time, and
    /// the cell keeps its code and event id.
    #[test]
    fn arc_thickens_active_collision_and_terrane_crust_without_relabelling() {
        let (mut plates, comp, bounds) = margin();
        // Column 19 is the volcanic front, 50 km from the trench.
        set_memory(&mut plates, &comp, 19, 0..20, (40_000.0, 3, 1, T_END));
        set_memory(&mut plates, &comp, 19, 20..N, (40_000.0, 4, 5, T_END));
        run_margin(&mut plates, &comp, &bounds);
        for (row, event, code) in [(10, 3, 1), (30, 4, 5)] {
            let (thickness, e, o, t, deform_t) = memory(&plates, &comp, row * N + 19);
            assert_eq!((e, o, t), (event, code, T_END), "row {row}: label changed");
            assert!(thickness > 40_000.0, "row {row}: arc added nothing");
            assert_eq!(deform_t, T_END, "row {row}");
        }
    }

    /// Active collision crust the arc cannot thicken further (already above the
    /// arc's goal) keeps its label but records no deformation, so it relaxes on
    /// the first step nothing stamps it.
    #[test]
    fn active_collision_crust_the_arc_adds_nothing_to_still_relaxes() {
        let (mut plates, comp, bounds) = margin();
        set_memory(&mut plates, &comp, 19, 0..N, (70_000.0, 3, 1, T_END));
        run_margin(&mut plates, &comp, &bounds);
        let c = 20 * N + 19;
        let (thickness, event, orogeny, _, deform_t) = memory(&plates, &comp, c);
        assert_eq!((thickness, event, orogeny), (70_000.0, 3, 1));
        assert_eq!(deform_t, 0.0);
        relax(&mut plates, RELAX, BASE_M, T_END + STEP.dt);
        assert!(memory(&plates, &comp, c).0 < 70_000.0, "did not relax");
    }

    /// Inactive collision, terrane or retro-arc crust under an active arc band
    /// becomes arc crust at age 0, as before: an arc on an old docked terrane
    /// keeps its volcanic front.
    #[test]
    fn arc_stamps_inactive_belts_under_its_band() {
        let (mut plates, comp, bounds) = margin();
        set_memory(&mut plates, &comp, 19, 0..14, (40_000.0, 3, 1, 60.0));
        set_memory(&mut plates, &comp, 19, 14..27, (40_000.0, 4, 5, 60.0));
        set_memory(
            &mut plates,
            &comp,
            19,
            27..N,
            (40_000.0, 5, RETRO_ARC_CODE, 100.0),
        );
        run_margin(&mut plates, &comp, &bounds);
        for row in [7, 20, 33] {
            let (thickness, event, orogeny, orogeny_t, _) = memory(&plates, &comp, row * N + 19);
            assert_eq!((orogeny, orogeny_t), (2, T_END), "row {row}");
            assert!(![3, 4, 5].contains(&event), "row {row}: kept event {event}");
            assert!(thickness > 40_000.0, "row {row}");
        }
    }

    const DELTA: f64 = 10.0;

    /// A plate at rest in the global frame over columns `cols` of the 40-cell
    /// grid, moving at `vx` mm/yr.
    fn strip(rank: u8, cols: std::ops::Range<usize>, vx: f64) -> Plate {
        let cells: Vec<Cell> = (0..N)
            .flat_map(|j| cols.clone().map(move |i| (i, j)))
            .map(|(i, j)| Cell {
                i,
                j,
                crust_type: CONTINENTAL,
                thickness: BASE_M,
                birth: -500.0,
            })
            .collect();
        let mid = 0.5 * (cols.start + cols.end) as f64;
        let mut plate = Plate::new(rank, (mid, 20.0), N, &cells);
        plate.vx = vx;
        plate
    }

    /// KTD11 on hand-built motions, in the global frame: an overriding plate
    /// moving trenchward shortens, one moving away extends, and a pair whose
    /// Vup + 0.5 Vsub equals the offset (or a pair at rest with no offset) is
    /// neutral. The downgoing plate's trenchward motion counts at half weight.
    #[test]
    fn regime_follows_hand_built_plate_motion() {
        // Overriding plate 1 east of the trench, downgoing plate 0 west of it:
        // the landward normal is +x.
        let r_of = |over_vx: f64, down_vx: f64, offset: f64| {
            let plates = [strip(0, 0..10, down_vx), strip(1, 10..40, over_vx)];
            front_r(
                &plates,
                &Frame::default(),
                (1, 0),
                (10.0, 20.5),
                (1.0, 0.0),
                5.0,
                offset,
            )
        };
        assert_eq!(regime_of(r_of(-30.0, 0.0, 0.0), DELTA), REGIME_SHORTENING);
        assert_eq!(regime_of(r_of(30.0, 0.0, 0.0), DELTA), REGIME_EXTENDING);
        assert_eq!(regime_of(r_of(0.0, 0.0, 0.0), DELTA), REGIME_NEUTRAL);
        // Vup 10 plus half of Vsub 30 is 25: neutral at an offset of 25,
        // shortening without it.
        assert!(r_of(-10.0, 30.0, 25.0).abs() < 1e-9);
        assert_eq!(regime_of(r_of(-10.0, 30.0, 25.0), DELTA), REGIME_NEUTRAL);
        assert_eq!(regime_of(r_of(-10.0, 30.0, 0.0), DELTA), REGIME_SHORTENING);
        assert!((r_of(0.0, 40.0, 0.0) - 20.0).abs() < 1e-9, "half weight");
        // Only the trench-normal component counts.
        let plates = [strip(0, 0..10, 0.0), strip(1, 10..40, 0.0)];
        let mut moved = plates;
        moved[1].vz = 50.0;
        let r = front_r(
            &moved,
            &Frame::default(),
            (1, 0),
            (10.0, 20.5),
            (1.0, 0.0),
            5.0,
            0.0,
        );
        assert!(r.abs() < 1e-9, "trench-parallel motion gave R {r}");
    }

    /// The reference continent is at rest in the global frame (`draw_motions`
    /// pins it), so in that frame its margins would be neutral. In the
    /// no-net-rotation frame it moves against the mean of all plates: with
    /// the other plates drifting east, its western trench shortens and its
    /// eastern trench extends.
    #[test]
    fn the_reference_continent_takes_any_regime_in_the_nnr_frame() {
        // Ocean west (0..10), reference continent (10..20), ocean east
        // (20..30) at rest; a plate twice as large (30..40 is 10 columns,
        // moving at 160) drifts east. The frame moves east at 40 mm/yr.
        let plates = [
            strip(0, 0..10, 0.0),
            strip(1, 10..20, 0.0),
            strip(2, 20..30, 0.0),
            strip(3, 30..40, 160.0),
        ];
        let frame = crate::stages::tectonics::history::nnr_frame(&plates, 5.0);
        let at = |down: u8, x: f64, landward: (f64, f64), frame: &Frame| {
            front_r(&plates, frame, (1, down), (x, 20.5), landward, 5.0, 0.0)
        };
        let global = Frame::default();
        assert_eq!(
            regime_of(at(0, 10.0, (1.0, 0.0), &global), DELTA),
            REGIME_NEUTRAL
        );
        assert_eq!(
            regime_of(at(2, 20.0, (-1.0, 0.0), &global), DELTA),
            REGIME_NEUTRAL
        );
        let west = at(0, 10.0, (1.0, 0.0), &frame);
        let east = at(2, 20.0, (-1.0, 0.0), &frame);
        assert_eq!(regime_of(west, DELTA), REGIME_SHORTENING, "west R {west}");
        assert_eq!(regime_of(east, DELTA), REGIME_EXTENDING, "east R {east}");
    }

    /// Runs `steps` subduction steps from history time 100 Myr on `plates`,
    /// refreshing the composite after each, and returns the episode book.
    fn run_steps(
        plates: &mut [Plate],
        comp: &mut Composite,
        bounds: &Boundaries,
        steps: usize,
    ) -> Episodes {
        run_steps_from(plates, comp, bounds, (0, steps), &arc_params())
    }

    /// `run_steps` with arc parameters `p`, from step `first` (history time
    /// 100 Myr plus `first` steps).
    fn run_steps_from(
        plates: &mut [Plate],
        comp: &mut Composite,
        bounds: &Boundaries,
        (first, steps): (usize, usize),
        p: &ArcParams,
    ) -> Episodes {
        let mut book = Episodes::default();
        for k in first..first + steps {
            let ctx = StepCtx {
                t: STEP.t + k as f64 * STEP.dt,
                ..STEP
            };
            let collided = vec![false; N * N];
            subduction(
                plates,
                comp,
                bounds,
                &ctx,
                p,
                &Frame::default(),
                &collided,
                &mut book,
            );
            book.end_step(ctx.t_end());
            comp.refresh(plates);
        }
        book
    }

    /// AE8, KTD12: an extending margin (the continent moving away from the
    /// trench at 30 mm/yr, R = -30) thins a back-arc band behind its arc into
    /// code-3 crust with negative strain and forms no fold-thrust belt; the arc
    /// keeps its code. Three steps log one Rift episode for the (downgoing,
    /// overriding) pair, beside the Subduction one.
    #[test]
    fn an_extending_margin_thins_a_back_arc_band_and_forms_no_belt() {
        let (mut plates, mut comp, bounds) = margin_moving(30.0, 0.0);
        let book = run_steps(&mut plates, &mut comp, &bounds, 3);
        assert!(!comp.orogeny.contains(&RETRO_ARC_CODE), "fold-thrust cells");
        for col in 22..=28 {
            let (thickness, _, orogeny, orogeny_t, _) = memory(&plates, &comp, 20 * N + col);
            assert_eq!(
                (orogeny, orogeny_t),
                (3, T_END + 2.0 * STEP.dt),
                "column {col}"
            );
            assert!(thickness < BASE_M, "column {col}: {thickness}");
            assert!(comp.strain[20 * N + col] < 0.0, "column {col}");
        }
        assert_eq!(comp.orogeny[20 * N + 19], 2, "arc front relabelled");
        assert_eq!(comp.orogeny[20 * N + 32], 0, "thinned past the band");
        let events = book.into_events();
        let kinds: Vec<(EventKind, (u8, u8))> = events.iter().map(|e| (e.kind, e.plates)).collect();
        assert_eq!(
            kinds,
            [(EventKind::Subduction, (0, 1)), (EventKind::Rift, (0, 1))]
        );
    }

    /// A neutral margin (R = 5 mm/yr, inside the 10 mm/yr band) keeps only its
    /// arc: nothing behind the arc thickens, thins or takes a code, and it
    /// accumulates no shortening, so it forms no wedge (KTD9).
    // U10: the margin starts with no accumulated shortening (it was the
    // mature margin, whose wedge would not form either without a rate), and
    // the shortening record is checked to stay zero.
    #[test]
    fn a_neutral_margin_keeps_only_its_arc() {
        let (mut plates, mut comp, bounds) = margin_with(0.0, 10.0, 0.0);
        let book = run_steps(&mut plates, &mut comp, &bounds, 3);
        assert!(
            comp.shortening_km.iter().all(|&s| s == 0.0),
            "a neutral margin accumulated shortening"
        );
        for col in 22..=30 {
            let c = 20 * N + col;
            assert_eq!(comp.orogeny[c], 0, "column {col}");
            assert_eq!(comp.thickness[c], BASE_M, "column {col}");
        }
        assert_eq!(comp.orogeny[20 * N + 19], 2);
        assert_eq!(book.into_events().len(), 1, "only the Subduction episode");
    }

    /// The full-domain arc of the default parameters on the test margin: band
    /// 50 +/- 10 km, massif reaching `massif_reach_m_for` (90 km) inland of
    /// the front, addition rate and cap from the defaults.
    fn default_massif() -> ArcParams {
        let d = crate::stages::tectonics::TectonicsParams::default();
        let mut p = massif_params(crate::stages::tectonics::massif_reach_m_for(1.0e7, &d));
        p.addition_m_per_myr = f64::from(d.arc_addition_km_per_myr) * 1000.0;
        p.cap_m = f64::from(d.arc_massif_cap_m);
        p
    }

    /// R13, KTD10: a neutral margin (R = 5 mm/yr) on normal continental crust
    /// adds a finite magmatic budget: after 200 Myr no overriding-plate cell
    /// stands above 47 km (the Cascades' 40-45 km), though the volcanic front
    /// has grown well above normal crust.
    #[test]
    fn a_neutral_margin_arc_stays_under_cascades_thickness() {
        let (mut plates, mut comp, bounds) = margin_with(0.0, 10.0, 0.0);
        run_steps_from(&mut plates, &mut comp, &bounds, (0, 40), &default_massif());
        let thickest = (0..N * N)
            .filter(|&c| comp.plate_id[c] == 1)
            .map(|c| comp.thickness[c])
            .fold(0.0, f64::max);
        let front = comp.thickness[20 * N + 19];
        println!("neutral margin: thickest {thickest:.0} m, front {front:.0} m");
        assert!(thickest < 47_000.0, "arc crust reached {thickest} m");
        assert!(front > BASE_M + 5000.0, "front grew only to {front} m");
    }

    /// R13, KTD10: at full domain size the massif is broad under a narrow
    /// front. On a neutral margin after 200 Myr, the crust standing 1 km or
    /// more above normal along row 20 spans at least three times the code-2
    /// volcanic front; massif cells beyond the front gain crust under the
    /// 5 km belt bar without taking an orogeny record, and the front is the
    /// crest.
    #[test]
    fn the_massif_is_several_times_wider_than_the_volcanic_front() {
        let (mut plates, mut comp, bounds) = margin_with(0.0, 10.0, 0.0);
        run_steps_from(&mut plates, &mut comp, &bounds, (0, 40), &default_massif());
        let row = |col: usize| 20 * N + col;
        let front_cols = (0..N).filter(|&col| comp.orogeny[row(col)] == 2).count();
        let massif_cols = (0..N)
            .filter(|&col| comp.thickness[row(col)] >= BASE_M + 1000.0)
            .count();
        let t: Vec<f64> = (TRENCH_COL..N)
            .map(|col| comp.thickness[row(col)])
            .collect();
        println!("front {front_cols} columns, massif {massif_cols} columns: {t:?}");
        assert!(front_cols > 0);
        assert!(
            massif_cols >= 3 * front_cols,
            "massif {massif_cols} columns, front {front_cols}"
        );
        for col in (0..N).filter(|&col| comp.orogeny[row(col)] != 2) {
            let t = comp.thickness[row(col)];
            assert!(t < BASE_M + MASSIF_EXCESS_M + 1e-6, "column {col}: {t} m");
        }
        assert_eq!(comp.orogeny[row(26)], 0, "massif cell took a code");
        assert!(comp.thickness[row(26)] > BASE_M + 2000.0);
        let crest = (0..N)
            .max_by(|&a, &b| comp.thickness[row(a)].total_cmp(&comp.thickness[row(b)]))
            .expect("non-empty row");
        assert_eq!(crest, 19, "crest off the volcanic front");
    }

    /// R13, KTD10, KTD12: on an extending margin (R = -30 mm/yr) the back-arc
    /// basin stays behind the massif: after 60 Myr the band beyond the
    /// massif's inland edge holds code-3 crust below normal thickness, the
    /// massif itself holds none, and the front keeps its arc code and
    /// growth.
    #[test]
    fn an_extending_margin_keeps_its_basin_behind_the_massif() {
        let p = massif_params(40_000.0);
        let (mut plates, mut comp, bounds) = margin_moving(30.0, 0.0);
        run_steps_from(&mut plates, &mut comp, &bounds, (0, 12), &p);
        let row = |col: usize| 20 * N + col;
        // The massif's inland edge is 90 km from the trench: column 27.5.
        for col in 29..=34 {
            assert_eq!(comp.orogeny[row(col)], 3, "column {col}");
            assert!(comp.thickness[row(col)] < BASE_M, "column {col}");
        }
        for col in 10..=27 {
            assert_ne!(comp.orogeny[row(col)], 3, "column {col} in the massif");
        }
        assert_eq!(comp.orogeny[row(19)], 2);
        assert!(comp.thickness[row(19)] > BASE_M + 5000.0);
    }

    /// KTD12: massif addition skips cells back-arc extension thinned in the
    /// same step. With the back-arc band moved inside the massif (from 70 km),
    /// the overlapping cells thin exactly as they do with no magmatic addition
    /// at all, while the massif cells short of the band still gain crust.
    #[test]
    fn massif_addition_skips_cells_thinned_this_step() {
        let run = |addition: f64| {
            let mut p = massif_params(40_000.0);
            p.regime.backarc_inner_m = 70_000.0;
            p.addition_m_per_myr = addition;
            let (mut plates, mut comp, bounds) = margin_moving(30.0, 0.0);
            run_steps_from(&mut plates, &mut comp, &bounds, (0, 6), &p);
            comp
        };
        let (with, without) = (run(400.0), run(0.0));
        // Columns 24-27 lie 72.5-87.5 km from the trench: massif and band.
        for col in 24..=27 {
            let c = 20 * N + col;
            assert_eq!(with.orogeny[c], 3, "column {col}");
            assert_eq!(with.thickness[c], without.thickness[c], "column {col}");
        }
        let c = 20 * N + 22;
        assert!(with.thickness[c] > without.thickness[c], "massif lost");
    }

    /// R13, KTD8, KTD9: only shortening builds an Andean root: on the mature
    /// shortening margin the wedge's high interior overlaps the arc, and after
    /// 60 Myr arc crust stands above 55 km there.
    #[test]
    fn a_shortening_margin_builds_a_thick_arc_root() {
        let (mut plates, mut comp, bounds) = margin();
        run_steps_from(&mut plates, &mut comp, &bounds, (0, 12), &default_massif());
        let thickest_arc = (17..=21)
            .map(|col| 20 * N + col)
            .filter(|&c| comp.orogeny[c] == 2)
            .map(|c| comp.thickness[c])
            .fold(0.0, f64::max);
        println!("shortening margin: thickest arc crust {thickest_arc:.0} m");
        assert!(thickest_arc > 55_000.0, "arc crust {thickest_arc} m");
    }

    /// Shortening follows R minus the neutral band: a continent moving
    /// trenchward faster thickens the band behind its arc more.
    #[test]
    fn shortening_grows_with_r() {
        let gain_at = |land_vx: f64| {
            let (mut plates, comp, bounds) = margin_moving(land_vx, 0.0);
            run_margin(&mut plates, &comp, &bounds);
            memory(&plates, &comp, 20 * N + 24).0 - BASE_M
        };
        let (slow, fast) = (gain_at(-15.0), gain_at(-40.0));
        assert!(slow > 0.0 && fast > 2.0 * slow, "slow {slow}, fast {fast}");
        assert_eq!(gain_at(-5.0), 0.0, "neutral margin shortened");
    }

    /// KTD9's width law: W = sqrt(2 S h / tan(taper)), compressed, grows with
    /// shortening and cover, is wider at a lower taper, stops at the cap and
    /// is zero without shortening or cover.
    #[test]
    fn wedge_width_follows_shortening_cover_and_taper() {
        let tan6 = libm::tan(6.0f64.to_radians());
        let w = |s: f64, h: f64| wedge_width_m(s, h, tan6, 1.0e9);
        assert_eq!(w(0.0, 4000.0), 0.0);
        assert_eq!(w(500.0, 0.0), 0.0);
        // 2 x 100 km x 4 km / tan 6 deg is 7611 km2: 87.2 km, a quarter 21.8 km.
        assert!(
            (w(100.0, 4000.0) - 21_809.0).abs() < 5.0,
            "{}",
            w(100.0, 4000.0)
        );
        assert!((w(400.0, 4000.0) / w(100.0, 4000.0) - 2.0).abs() < 1e-9);
        assert!((w(100.0, 16_000.0) / w(100.0, 4000.0) - 2.0).abs() < 1e-9);
        let tan4 = libm::tan(4.0f64.to_radians());
        assert!(wedge_width_m(100.0, 4000.0, tan4, 1.0e9) > w(100.0, 4000.0));
        assert_eq!(wedge_width_m(1.0e4, 4000.0, tan6, 60_000.0), 60_000.0);
    }

    /// The farthest column of row 20 beyond the arc band (column 21) whose
    /// crust stands at least 1000 m above `BASE_M`, as km beyond the arc band
    /// (0 when none does): the realised width of the belt behind the arc.
    fn realised_width_km(comp: &Composite) -> f64 {
        (22..N)
            .filter(|&col| comp.thickness[20 * N + col] >= BASE_M + 1000.0)
            .map(|col| (col - 21) as f64 * STEP.cell_m / 1000.0)
            .fold(0.0, f64::max)
    }

    /// R15, KTD9: a margin stepped at constant shortening (R = 12 mm/yr, 2
    /// beyond the neutral band) from no accumulated shortening grows a belt
    /// whose realised width keeps growing over 60, 100 and 150 Myr: the wedge
    /// advances as shortening accumulates, where a fixed band fills to its own
    /// width and stops.
    // The wedge keeps the crust it absorbs, so at 10 mm/yr beyond the band it
    // reached the width cap within 60 Myr (35 km after 12, 20 and 30 steps);
    // the slower margin keeps widening over the whole run (5, 10 and 20 km).
    #[test]
    fn a_constant_shortening_margin_widens_its_belt() {
        let (mut plates, mut comp, bounds) = margin_with(-12.0, 0.0, 0.0);
        let mut widths = Vec::new();
        let mut done = 0;
        for steps in [12, 20, 30] {
            run_steps_from(
                &mut plates,
                &mut comp,
                &bounds,
                (done, steps - done),
                &arc_params(),
            );
            done = steps;
            widths.push(realised_width_km(&comp));
        }
        println!("realised widths after 12, 20 and 30 steps: {widths:?} km");
        assert!(
            widths[0] < widths[1] && widths[1] < widths[2],
            "widths {widths:?}"
        );
        assert!(widths[2] >= 2.0 * widths[0].max(5.0), "widths {widths:?}");
    }

    /// R14, KTD9: across a mature wedge the crust stands flat at the ceiling
    /// over the wedge's inner half and thins steadily from there to the front
    /// along the trench normal, also on a row that crosses an embedded old
    /// terrane; the terrane thickens without restamping (its code, event id
    /// and age stay).
    #[test]
    fn wedge_thickness_falls_from_the_arc_to_the_front_across_an_old_terrane() {
        let (mut plates, mut comp, bounds) = margin();
        set_memory(&mut plates, &comp, 25, 15..25, (BASE_M, 9, 5, 60.0));
        comp.refresh(&plates);
        run_steps(&mut plates, &mut comp, &bounds, 12);
        for row in [10, 20] {
            let t: Vec<f64> = (0..N).map(|col| comp.thickness[row * N + col]).collect();
            println!("row {row}: {:?}", &t[17..N]);
            for col in 20..N - 1 {
                assert!(
                    t[col + 1] <= t[col] + 1e-6,
                    "row {row}: column {} at {} m stands above column {col} at {} m",
                    col + 1,
                    t[col + 1],
                    t[col]
                );
            }
            assert!(t[20] > BASE_M + 10_000.0, "row {row}: interior {}", t[20]);
            // The wedge spans columns 17-28 (60 km); its inner half stands
            // flat at the ceiling.
            for (col, &v) in t.iter().enumerate().take(24).skip(18) {
                assert!(
                    (v - 62_000.0).abs() < 1.0,
                    "row {row}: inner column {col} at {v} m"
                );
            }
        }
        let (thickness, event, orogeny, orogeny_t, deform_t) = memory(&plates, &comp, 20 * N + 25);
        assert_eq!((event, orogeny, orogeny_t), (9, 5, 60.0));
        assert!(thickness > BASE_M + 1000.0, "terrane gained {thickness}");
        assert!(deform_t > 0.0);
    }

    /// The test margin's parameters with no magmatic addition, so every
    /// thickness change behind the arc comes from the wedge.
    fn wedge_only_params() -> ArcParams {
        let mut p = arc_params();
        p.addition_m_per_myr = 0.0;
        p
    }

    /// Runs one subduction step with arc parameters `p` and returns, per
    /// row of the continent, the thickness gained across strike times the
    /// cell width (m2 per metre of strike) and the shortening the row's
    /// arc-side wedge cell (column 18) added this step (km).
    fn one_wedge_step(
        plates: &mut [Plate],
        comp: &Composite,
        bounds: &Boundaries,
        p: &ArcParams,
    ) -> Vec<(f64, f64)> {
        let before = (
            plates[1].local.thickness.clone(),
            plates[1].local.shortening_km.clone(),
        );
        let mut book = Episodes::default();
        let collided = vec![false; N * N];
        subduction(
            plates,
            comp,
            bounds,
            &STEP,
            p,
            &Frame::default(),
            &collided,
            &mut book,
        );
        let after = &plates[1].local;
        (0..N)
            .map(|row| {
                let gained = (TRENCH_COL + 1..N)
                    .map(|col| {
                        let l = comp.local[row * N + col];
                        (after.thickness[l] - before.0[l]) * STEP.cell_m
                    })
                    .sum();
                let l = comp.local[row * N + 18];
                (gained, after.shortening_km[l] - before.1[l])
            })
            .collect()
    }

    /// A wedge keeps the crust its shortening absorbs: on a straight mature
    /// margin shortening at a constant 2 mm/yr beyond the neutral band (R =
    /// 12 mm/yr), so that no cell reaches its ceiling, the middle row delivers
    /// 0.7 x 2 mm/yr x 5 Myr = 7 km of shortening, and every row gains across
    /// strike the continental base thickness times the shortening it
    /// delivered within 1 % (the rows near the margin's ends, whose front
    /// cells see a bent trench, deliver less); none of it is sent to widening.
    #[test]
    fn a_wedge_keeps_the_crust_its_shortening_absorbs() {
        let (mut plates, comp, bounds) = margin_with(-12.0, 0.0, MATURE_KM);
        let rows = one_wedge_step(&mut plates, &comp, &bounds, &wedge_only_params());
        println!(
            "gained per row (1e6 m2 per m) {:?}",
            rows.iter()
                .map(|r| (r.0 / 1e5).round() / 10.0)
                .collect::<Vec<_>>(),
        );
        println!(
            "base thickness x delivered per row {:?}",
            rows.iter()
                .map(|r| (BASE_M * r.1 / 1e2).round() / 10.0)
                .collect::<Vec<_>>(),
        );
        assert!(
            (rows[20].1 - 0.7 * 2.0 * STEP.dt).abs() < 1e-9,
            "shortening {} km",
            rows[20].1
        );
        for (row, &(gained, short_km)) in rows.iter().enumerate() {
            let expected = BASE_M * short_km * 1000.0;
            assert!(
                (gained - expected).abs() <= 0.01 * expected,
                "row {row}: gained {gained} m2 per m, expected {expected}"
            );
        }
    }

    /// Where the ceilings clip, the wedge sends what finds no room to
    /// widening: on the mature margin shortening at 40 mm/yr beyond the band
    /// (140 km in one step, far more crust than the wedge has room for), the
    /// crust the margin gains across strike plus the residual its shortening
    /// record took as widening share equals the base thickness times the
    /// shortening it delivered within 1 %.
    #[test]
    fn clipped_wedge_crust_goes_to_widening() {
        let (mut plates, comp, bounds) = margin();
        let rows = one_wedge_step(&mut plates, &comp, &bounds, &wedge_only_params());
        let delivered_km = 0.7 * 40.0 * STEP.dt;
        // The middle row delivered `delivered_km` and recorded it raised by
        // the front's widening share.
        let share = rows[20].1 / delivered_km - 1.0;
        assert!(share > 0.5 && share < 1.0, "share {share}");
        let gained: f64 = rows.iter().map(|r| r.0).sum();
        let delivered: f64 = rows
            .iter()
            .map(|r| BASE_M * r.1 / (1.0 + share) * 1000.0)
            .sum();
        let kept = gained / delivered;
        println!("share {share:.4}, kept {kept:.4}");
        assert!(
            (kept + share - 1.0).abs() < 0.01,
            "kept {kept}, share {share}"
        );
    }

    /// A front whose cells all stand at their ceilings deposits nothing, and
    /// its whole area becomes widening share: after one step the mature
    /// margin's wedge is full, and the next step adds no crust behind the arc
    /// while every reached cell records twice its shortening.
    #[test]
    fn a_full_wedge_sends_all_its_crust_to_widening() {
        let (mut plates, mut comp, bounds) = margin();
        let p = wedge_only_params();
        one_wedge_step(&mut plates, &comp, &bounds, &p);
        comp.refresh(&plates);
        let rows = one_wedge_step(&mut plates, &comp, &bounds, &p);
        assert!(
            rows.iter().all(|r| r.0 == 0.0),
            "gained {:?}",
            rows.iter().map(|r| r.0).collect::<Vec<_>>()
        );
        let delivered_km = 0.7 * 40.0 * STEP.dt;
        assert!(
            (rows[20].1 - 2.0 * delivered_km).abs() < 1e-9,
            "shortening {}",
            rows[20].1
        );
    }

    /// Crust follows each strip's own shortening and wedge width: on a slow
    /// margin whose coupling texture varies along strike and whose middle
    /// rows carry a narrow young wedge (100 km of shortening: 22 km wide)
    /// between full ones, no cell reaches its ceiling and every row gains the
    /// base thickness times its own delivered shortening within 1 %.
    // The grid-edge rows 0 and 39 see a trench bent by the edge and fall in
    // the neutral band (they deliver nothing), so they are crust no front
    // pushes and the wedge tapers sideways toward them over
    // `WEDGE_SIDE_TAPER_M` (8 rows). The narrow wedge used to run to row 39,
    // where its few cells hold a strip's whole deposit and now clip under the
    // side ceiling, so it sits in rows 10-29, more than 8 rows from either
    // end. No cell clips, which is this test's premise.
    #[test]
    fn each_strip_keeps_its_own_shortening() {
        let (mut plates, comp, bounds) = margin_with(-12.0, 0.0, MATURE_KM);
        for row in 10..30 {
            for col in TRENCH_COL + 1..N {
                let l = comp.local[row * N + col];
                plates[1].local.shortening_km[l] = 100.0;
            }
        }
        let mut comp = comp;
        comp.refresh(&plates);
        let mut p = wedge_only_params();
        p.retro.coupling.contrast = 0.6;
        p.retro.coupling.wavelength_cells = 8.0;
        let rows = one_wedge_step(&mut plates, &comp, &bounds, &p);
        let delivered: Vec<f64> = rows.iter().map(|r| r.1).collect();
        println!("delivered per row {delivered:.1?}");
        let (lo, hi) = delivered[4..N - 4]
            .iter()
            .fold((f64::MAX, 0.0f64), |(lo, hi), &d| (lo.min(d), hi.max(d)));
        assert!(
            hi > 1.25 * lo,
            "shortening barely varies along strike: {lo}..{hi}"
        );
        for (row, &(gained, short_km)) in rows.iter().enumerate() {
            let expected = BASE_M * short_km * 1000.0;
            assert!(
                (gained - expected).abs() <= 0.01 * expected,
                "row {row}: gained {gained} m2 per m, expected {expected}"
            );
        }
    }

    /// A strip of a single cell (at a concave corner of a trench, a front cell
    /// may own one wedge cell) gets no spike: it rises only to its own
    /// ceiling, and the rest of its area goes to its front's other cells in
    /// proportion to their ramps, within their rooms; area that finds no room
    /// anywhere is the front's residual.
    #[test]
    fn a_single_cell_strip_fills_only_to_its_ceiling() {
        let sink = |strip, front, weight, room| Sink {
            strip,
            front,
            weight,
            room,
        };
        // Strip 0: one cell with 2 km of room and 30 km of area. Strip 1 on
        // the same front: three cells. Strip 2: another front, no room.
        let sinks = [
            sink(0, 0, 0.9, 2000.0),
            sink(1, 0, 1.0, 9000.0),
            sink(1, 0, 0.5, 9000.0),
            sink(1, 0, 0.25, 9000.0),
            sink(2, 1, 1.0, 0.0),
        ];
        let supplies = [
            Supply {
                front: 0,
                area: 30_000.0,
            },
            Supply {
                front: 0,
                area: 3500.0,
            },
            Supply {
                front: 1,
                area: 1000.0,
            },
        ];
        let order: Vec<usize> = (0..sinks.len()).collect();
        let (add, residual) = deposit(&sinks, &order, &supplies, 2);
        println!("add {add:?}, residual {residual:?}");
        assert_eq!(add[0], 2000.0);
        for (k, s) in sinks.iter().enumerate() {
            assert!(
                add[k] <= s.room,
                "sink {k} at {} above room {}",
                add[k],
                s.room
            );
        }
        // Strip 1's own share is 2000, 1000 and 500 m; the corner's 28 km of
        // excess fills it to 9 km at most.
        assert_eq!(&add[1..4], &[9000.0, 9000.0, 9000.0]);
        let deposited: f64 = add.iter().sum();
        let area: f64 = supplies.iter().map(|s| s.area).sum();
        assert!((deposited + residual[0] + residual[1] - area).abs() < 1e-6);
        assert!(
            (residual[0] - (33_500.0 - 29_000.0)).abs() < 1e-6,
            "{residual:?}"
        );
        assert_eq!(residual[1], 1000.0);
    }

    /// A long-lived strong margin at the default ceiling builds a broad high
    /// interior: after 60 Myr the wedge's inner half on the mature margin
    /// stands between 55 and 70 km.
    #[test]
    fn a_long_lived_strong_margin_builds_a_high_interior() {
        let (mut plates, mut comp, bounds) = margin();
        let mut p = arc_params();
        p.retro.max_m = f64::from(
            crate::stages::tectonics::TectonicsParams::default().retro_arc_max_thickness_m,
        );
        run_steps_from(&mut plates, &mut comp, &bounds, (0, 12), &p);
        for col in 18..24 {
            let t = comp.thickness[20 * N + col];
            assert!((55_000.0..=70_000.0).contains(&t), "column {col}: {t} m");
        }
    }

    /// A wedge tapers sideways toward crust no shortening front pushes: the
    /// continent rotates (vx -20 mm/yr at row 20, omega -20/97.5 mm/yr per km
    /// about row 20), so R falls along the trench from 40 mm/yr at row 0 to 0
    /// at row 39, and rows 30-39 lie in the neutral band, out of every wedge's
    /// reach. Over 30 Myr the shortening rows fill toward the ceiling (the
    /// front-wide water-fill also tops up the weakly shortening rows next to
    /// the neutral segment), yet behind the arc-side edge (columns 17 on) no
    /// cell stands more than 5 km above or below its neighbour along strike:
    /// at most 1 km of crust per km, the steepness of the wedge's own taper
    /// toward its front. Crust the side taper turns away still goes to the
    /// front's other cells or to widening, so the strongly shortening rows
    /// keep a high interior.
    #[test]
    fn a_wedge_tapers_toward_unshortened_crust_along_strike() {
        let (mut plates, mut comp, bounds) = margin_with(-20.0, 0.0, MATURE_KM);
        plates[1].omega = -20.0 / 97.5;
        run_steps_from(
            &mut plates,
            &mut comp,
            &bounds,
            (0, 6),
            &wedge_only_params(),
        );
        for row in [0, 10, 20, 26, 28, 29, 30, 31, 32, 34] {
            let t: Vec<f64> = (17..N)
                .map(|col| (comp.thickness[row * N + col] / 100.0).round() / 10.0)
                .collect();
            println!("row {row}: {t:?}");
        }
        assert!(
            comp.thickness[5 * N + 20] > 60_000.0,
            "interior {}",
            comp.thickness[5 * N + 20]
        );
        assert!(
            (17..N).all(|col| comp.thickness[35 * N + col] == BASE_M),
            "the neutral segment gained crust"
        );
        for row in 0..N - 1 {
            for col in 17..N {
                let (a, b) = (
                    comp.thickness[row * N + col],
                    comp.thickness[(row + 1) * N + col],
                );
                assert!(
                    (a - b).abs() <= 5000.0,
                    "rows {row}-{}, column {col}: {a} m beside {b} m",
                    row + 1
                );
            }
        }
    }

    /// Side of the wrapped test world, and the columns of its trench (the
    /// ocean's last column) in the margin that sits clear of the seam.
    const WN: usize = 96;
    const WORLD_TRENCH_COL: usize = 47;

    /// A straight mature margin on the WN-cell torus, as `margin`: an ocean
    /// strip 40 columns wide whose last column is the trench, shifted `shift`
    /// columns east (wrapping), and continent on every other column. Only the
    /// trench and the land beside it are convergent.
    fn world_margin(shift: usize) -> (Vec<Plate>, Composite, Boundaries) {
        let first_ocean = WORLD_TRENCH_COL + 1 - 40;
        let ocean_col = |i: usize| (i + WN - shift) % WN;
        let (mut ocean, mut land) = (Vec::new(), Vec::new());
        for j in 0..WN {
            for i in 0..WN {
                let col = ocean_col(i);
                let is_ocean = (first_ocean..=WORLD_TRENCH_COL).contains(&col);
                let (crust_type, thickness, birth) = if is_ocean {
                    (OCEANIC, 7000.0, 50.0)
                } else {
                    (CONTINENTAL, BASE_M, -500.0)
                };
                let cell = Cell {
                    i,
                    j,
                    crust_type,
                    thickness,
                    birth,
                };
                if is_ocean {
                    ocean.push(cell);
                } else {
                    land.push(cell);
                }
            }
        }
        let mut plates = vec![
            Plate::new_wrapped(0, WN, &ocean),
            Plate::new_wrapped(1, WN, &land),
        ];
        plates[0].vx = 40.0;
        plates[1].vx = -30.0;
        let local = &mut plates[1].local;
        for l in (0..local.owned.len()).filter(|&l| local.owned[l]) {
            local.cover[l] = COVER_M;
            local.shortening_km[l] = MATURE_KM;
        }
        let rule = GapRule {
            edge_band: 0.0,
            thickness: 7000.0,
            birth_new: T_END,
            birth_edge: T_END,
            suture_thickness: BASE_M,
            suture_birth: -500.0,
        };
        let comp = composite_wrapped(
            &mut plates,
            WN,
            &rule,
            suture_hole_cap_cells(STEP.cell_m),
            None,
        );
        let mut bounds = Boundaries {
            kind: vec![INTERIOR; WN * WN],
            closing: vec![0.0; WN * WN],
            shear: vec![0.0; WN * WN],
            other: vec![0; WN * WN],
        };
        for j in 0..WN {
            for (col, other) in [(WORLD_TRENCH_COL, 1), (WORLD_TRENCH_COL + 1, 0)] {
                let c = j * WN + (col + shift) % WN;
                bounds.kind[c] = CONVERGENT;
                bounds.closing[c] = 50.0;
                bounds.other[c] = other;
            }
        }
        (plates, comp, bounds)
    }

    /// Runs `steps` subduction steps on a wrapped margin and returns the
    /// composite after the last.
    fn run_world_margin(shift: usize, steps: usize) -> Composite {
        let (mut plates, mut comp, bounds) = world_margin(shift);
        let mut book = Episodes::default();
        for k in 0..steps {
            let ctx = StepCtx {
                n: WN,
                t: STEP.t + k as f64 * STEP.dt,
                ..STEP
            };
            subduction(
                &mut plates,
                &comp,
                &bounds,
                &ctx,
                &arc_params(),
                &Frame::default(),
                &vec![false; WN * WN],
                &mut book,
            );
            book.end_step(ctx.t_end());
            comp.refresh(&plates);
        }
        comp
    }

    /// The seam is invisible to the margin rules on the world: a convergent
    /// margin whose arc and retro-arc wedge straddle the seam builds, cell
    /// for cell, the same arc and wedge (thickness, code, event and strain)
    /// as the same margin placed clear of the seam.
    #[test]
    fn a_margin_straddling_the_seam_builds_the_same_wedge_as_when_centred() {
        // The wedge stands 13-19 cells inland of the trench, so this shift
        // puts the trench on column WN - 16 and the wedge across the seam.
        let shift = WN - 16 - WORLD_TRENCH_COL;
        let centred = run_world_margin(0, 6);
        let seam = run_world_margin(shift, 6);
        let wedge_cols: Vec<usize> = (0..WN)
            .filter(|&i| seam.orogeny[20 * WN + i] == RETRO_ARC_CODE)
            .collect();
        assert!(
            wedge_cols.contains(&(WN - 1)) && wedge_cols.contains(&1),
            "the seam case's wedge does not straddle the seam: {wedge_cols:?}"
        );
        for c in 0..WN * WN {
            let (i, j) = (c % WN, c / WN);
            let s = j * WN + (i + shift) % WN;
            assert_eq!(
                (
                    centred.thickness[c].to_bits(),
                    centred.orogeny[c],
                    centred.event[c],
                    centred.strain[c].to_bits()
                ),
                (
                    seam.thickness[s].to_bits(),
                    seam.orogeny[s],
                    seam.event[s],
                    seam.strain[s].to_bits()
                ),
                "cell ({i}, {j})"
            );
        }
    }
}
