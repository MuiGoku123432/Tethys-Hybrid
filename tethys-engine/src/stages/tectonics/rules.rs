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

use super::history::{CONTINENTAL, CONVERGENT, Event, EventKind};
use super::plates::{Composite, MAX_THICKNESS_M, NO_CELL, Plate};

/// The `event_id` layer is u8 and 0 means none, so the log holds at most 255
/// events (Pitfall 10). Once full, a new episode reuses the newest event with the
/// same kind and plate pair, else the newest of the same kind, else the newest.
pub(super) const MAX_EVENTS: usize = 255;
/// Crust thickening at the suture per km of nominal convergence. India-Asia closed
/// about 2500 km to double the crust under Tibet (35 to 70 km; findings section 2,
/// continent-continent collision), about 14 m per km; tuned only by the survey.
const COLLISION_M_PER_KM: f64 = 14.0;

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

/// An episode open in the previous or the current step.
struct Open {
    kind: EventKind,
    plates: (u8, u8),
    /// Index into `Episodes::events`.
    event: usize,
    seen: bool,
}

/// The episode book: consecutive steps of contact of one kind between one plate
/// pair are one event (RESEARCH Pattern 4).
#[derive(Default)]
pub(super) struct Episodes {
    events: Vec<Event>,
    open: Vec<Open>,
}

impl Episodes {
    /// Records a contact of `kind` between `plates` during the step [t0, t1] at
    /// `rate` mm/yr and returns the id of its event: the open episode is extended,
    /// or a new one opens with the next id (capped at `MAX_EVENTS`).
    pub(super) fn contact(
        &mut self,
        kind: EventKind,
        plates: (u8, u8),
        (t0, t1): (f64, f64),
        rate: f64,
    ) -> u8 {
        let event = match self
            .open
            .iter_mut()
            .find(|o| o.kind == kind && o.plates == plates)
        {
            Some(o) => {
                o.seen = true;
                o.event
            }
            None => {
                let event = self.open_event(kind, plates, t0);
                self.open.push(Open {
                    kind,
                    plates,
                    event,
                    seen: true,
                });
                event
            }
        };
        let e = &mut self.events[event];
        e.t_end_myr = e.t_end_myr.max(t1);
        e.peak_rate_mm_yr = e.peak_rate_mm_yr.max(rate);
        e.id
    }

    /// Index of the event a new episode writes to: a new event while the log has
    /// room, else the reused one (Pitfall 10).
    fn open_event(&mut self, kind: EventKind, plates: (u8, u8), t0: f64) -> usize {
        if self.events.len() < MAX_EVENTS {
            self.events.push(Event {
                id: (self.events.len() + 1) as u8,
                kind,
                plates,
                t_start_myr: t0,
                t_end_myr: t0,
                peak_rate_mm_yr: 0.0,
            });
            return self.events.len() - 1;
        }
        let newest = |same: &dyn Fn(&Event) -> bool| self.events.iter().rposition(same);
        newest(&|e| e.kind == kind && e.plates == plates)
            .or_else(|| newest(&|e| e.kind == kind))
            .unwrap_or(MAX_EVENTS - 1)
    }

    /// Closes every episode without contact this step.
    pub(super) fn end_step(&mut self) {
        self.open.retain(|o| o.seen);
        for o in &mut self.open {
            o.seen = false;
        }
    }

    pub(super) fn into_events(self) -> Vec<Event> {
        self.events
    }
}

/// Cubic smoothstep of `x` clamped to 0..=1.
fn smoothstep(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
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

/// Index of `plates` in `fronts`, adding it on first sight (row-major order).
fn front_of(fronts: &mut Vec<Front>, plates: (u8, u8)) -> usize {
    if let Some(f) = fronts.iter().position(|f| f.plates == plates) {
        return f;
    }
    fronts.push(Front {
        plates,
        cells: 0,
        closing: 0.0,
    });
    fronts.len() - 1
}

/// Whether a 4-neighbour of cell `c` belongs to plate `other` and satisfies `pred`.
fn neighbour_where(
    n: usize,
    c: usize,
    comp: &Composite,
    other: u8,
    pred: impl Fn(usize) -> bool,
) -> bool {
    let (i, j) = (c % n, c / n);
    [(1i64, 0i64), (0, 1), (-1, 0), (0, -1)]
        .iter()
        .any(|&(di, dj)| {
            let (ni, nj) = (i as i64 + di, j as i64 + dj);
            if ni < 0 || nj < 0 || ni >= n as i64 || nj >= n as i64 {
                return false;
            }
            let nc = nj as usize * n + ni as usize;
            comp.plate_id[nc] == other && pred(nc)
        })
}

/// One plate-memory update: plate index, raster index, thickness change in metres
/// and event id.
type Touch = (usize, usize, f64, u8);

/// Applies `touches` in (plate, raster index) order, once per local cell (the first
/// in row-major global order wins when rotation maps two global cells to one local
/// cell): adds the thickness change (capped at `MAX_THICKNESS_M`) and stamps the
/// event id, orogeny code and step end time.
fn stamp(plates: &mut [Plate], mut touches: Vec<Touch>, code: u8, t: f64) {
    // Stable sort: equal keys keep row-major order, so dedup keeps the first.
    touches.sort_by_key(|&(p, l, _, _)| (p, l));
    touches.dedup_by_key(|&mut (p, l, _, _)| (p, l));
    for (p, l, add, id) in touches {
        let local = &mut plates[p].local;
        local.thickness[l] = (local.thickness[l] + add).min(MAX_THICKNESS_M);
        local.event[l] = id;
        local.orogeny[l] = code;
        local.orogeny_t[l] = t;
    }
}

/// Collision parameters (`TectonicsParams` fields in f64).
pub(super) struct CollisionParams {
    /// Half-width of the thickened zone either side of the suture (m).
    pub(super) zone_m: f64,
    /// Multiplier on `COLLISION_M_PER_KM`.
    pub(super) thickening: f64,
}

/// Continent-continent collision (findings section 2). The suture front is every
/// convergent boundary cell of continental crust with a continental 4-neighbour on
/// the other plate. Each front's pair is a Collision contact. Continental cells of
/// either plate of the pair within `zone_m` of that front (exact Euclidean
/// distance on the coarse composite) thicken by the pair's mean closing rate x
/// step x `COLLISION_M_PER_KM` x `thickening`, tapered by smoothstep(1 - d /
/// zone_m), and take the event id, orogeny code 1 and the step end time. The
/// overlap rule in `plates::resolve` still consumes the loser's cells.
pub(super) fn collision(
    plates: &mut [Plate],
    comp: &Composite,
    bounds: &Boundaries,
    ctx: &StepCtx,
    p: &CollisionParams,
    book: &mut Episodes,
) {
    let n = ctx.n;
    let mut mask = vec![false; n * n];
    let mut front_at = vec![usize::MAX; n * n];
    let mut fronts: Vec<Front> = Vec::new();
    for c in 0..n * n {
        if bounds.kind[c] != CONVERGENT || comp.crust_type[c] != CONTINENTAL {
            continue;
        }
        let (own, other) = (comp.plate_id[c], bounds.other[c]);
        if !neighbour_where(n, c, comp, other, |nc| comp.crust_type[nc] == CONTINENTAL) {
            continue;
        }
        let f = front_of(&mut fronts, (own.min(other), own.max(other)));
        fronts[f].cells += 1;
        fronts[f].closing += bounds.closing[c].max(0.0);
        mask[c] = true;
        front_at[c] = f;
    }
    if fronts.is_empty() {
        return;
    }
    let ids: Vec<u8> = fronts
        .iter()
        .map(|f| {
            book.contact(
                EventKind::Collision,
                f.plates,
                (ctx.t, ctx.t_end()),
                f.rate(),
            )
        })
        .collect();
    let (dist, site) = feature_transform(&mask, n);
    let zone = p.zone_m / ctx.cell_m;
    let mut touches = Vec::new();
    for c in 0..n * n {
        let d = dist[c];
        if d >= zone || comp.crust_type[c] != CONTINENTAL || comp.local[c] == NO_CELL {
            continue;
        }
        let f = front_at[site[c]];
        let (a, b) = fronts[f].plates;
        let own = comp.plate_id[c];
        if own != a && own != b {
            continue;
        }
        let add = fronts[f].rate()
            * ctx.dt
            * COLLISION_M_PER_KM
            * p.thickening
            * smoothstep(1.0 - d / zone);
        touches.push((usize::from(own), comp.local[c], add, ids[f]));
    }
    stamp(plates, touches, EventKind::Collision.code(), ctx.t_end());
}

/// Exact Euclidean distance transform (Felzenszwalb and Huttenlocher 2012): a 1D
/// lower envelope of parabolas down every column, then along every row, on squared
/// distances that stay exact integers in f64 (add, mul and div only; one sqrt per
/// cell at the end). Returns the distance in cells and the index of the nearest
/// mask cell (`usize::MAX` when the mask is empty). Ties between equally near mask
/// cells are broken by the envelope's fixed scan order.
fn feature_transform(mask: &[bool], n: usize) -> (Vec<f64>, Vec<usize>) {
    let mut col_sq = vec![f64::INFINITY; n * n];
    let mut col_row = vec![usize::MAX; n * n];
    let mut f = vec![f64::INFINITY; n];
    let mut d = vec![0.0; n];
    let mut arg = vec![0usize; n];
    let mut env = Envelope::new(n);
    for i in 0..n {
        for (j, fj) in f.iter_mut().enumerate() {
            *fj = if mask[j * n + i] { 0.0 } else { f64::INFINITY };
        }
        if env.transform(&f, &mut d, &mut arg) {
            for j in 0..n {
                col_sq[j * n + i] = d[j];
                col_row[j * n + i] = arg[j];
            }
        }
    }
    let mut dist = vec![f64::INFINITY; n * n];
    let mut site = vec![usize::MAX; n * n];
    for j in 0..n {
        f.copy_from_slice(&col_sq[j * n..(j + 1) * n]);
        if env.transform(&f, &mut d, &mut arg) {
            for i in 0..n {
                let col = arg[i];
                dist[j * n + i] = d[i].sqrt();
                site[j * n + i] = col_row[j * n + col] * n + col;
            }
        }
    }
    (dist, site)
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
    fn distance_transform_is_exact() {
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
        assert_eq!(
            book.contact(EventKind::Collision, pair, (0.0, 2.0), 10.0),
            1
        );
        book.end_step();
        assert_eq!(
            book.contact(EventKind::Collision, pair, (2.0, 4.0), 30.0),
            1
        );
        book.end_step();
        book.end_step();
        assert_eq!(book.contact(EventKind::Collision, pair, (6.0, 8.0), 5.0), 2);
        let events = book.into_events();
        assert_eq!(events.len(), 2);
        assert_eq!((events[0].t_start_myr, events[0].t_end_myr), (0.0, 4.0));
        assert_eq!(events[0].peak_rate_mm_yr, 30.0);
        assert_eq!(events[1].t_start_myr, 6.0);
    }

    /// Pitfall 10: 300 distinct episodes keep the log at 255 and reuse the newest
    /// event of the same kind and pair, else the newest of the same kind.
    #[test]
    fn event_log_is_capped_at_255_with_reuse() {
        let mut book = Episodes::default();
        for k in 0..300u32 {
            let pair = ((k % 16) as u8, (k / 16) as u8);
            let id = book.contact(EventKind::Collision, pair, (0.0, 1.0), 1.0);
            book.end_step();
            assert!(usize::from(id) <= MAX_EVENTS && id >= 1);
            if k == 255 {
                // Pair (15, 15) is new: the newest Collision event is reused.
                assert_eq!(id, 255);
            }
        }
        // Pair (0, 1) (k = 16) exists: it is reused, not a new id.
        let id = book.contact(EventKind::Collision, (0, 1), (5.0, 6.0), 9.0);
        assert_eq!(id, 17);
        let events = book.into_events();
        assert_eq!(events.len(), MAX_EVENTS);
        assert_eq!(events[16].t_end_myr, 6.0);
        for (k, e) in events.iter().enumerate() {
            assert_eq!(usize::from(e.id), k + 1);
        }
    }
}
