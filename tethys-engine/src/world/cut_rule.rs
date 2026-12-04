//! The cut rules (phase 02.6 plan 08, the world-only `cut` section): where
//! the playable square goes on the wrapped domain and how its border meets
//! the land. `legacy` is today's cut (`cut::choose_window`, the least
//! continental crust in the border band), bit for bit; the others are
//! options for the user, none a default.
//!
//! A continent is a 4-connected piece of land above sea level of at least
//! `report::world::CONTINENT_KM2` (DEC-P25-07; the coarse structural
//! elevation above 0 m, `stages::broad::domain_land_above_sea`). The window
//! keeps the playable square's side: the world's width sets it, so only the
//! position moves. The candidates are every offset in
//! `report::cut_options::SEARCH_STEP_CELLS` steps.
//!
//! - `no_slice` (b): the window that slices no continent (none with a cell in
//!   the window that is not wholly inside the border band's inner square);
//!   when none exists, the least continental land sliced. Then land nearest
//!   25-35 % of the square (whole points outside it), then land spread
//!   (middle/rim at most 1.2), then nearest today's window.
//! - `coast` (e): the border bends around the land. Every land piece (any
//!   size) with a cell in the window either lies wholly at least
//!   `COAST_EDGE_CELLS` inside the square's edge, and is kept whole (the band
//!   does not drown it), or is drowned whole. When the kept land holds more
//!   than 35 % of the square, kept continents reaching the band are drowned,
//!   smallest first, until it does not. The window's ranking is
//!   `cut.coast_rank` ([`CoastRank`]): `breakup` (default, plan 02.6-09,
//!   DEC-P25-14) ranks breakup and sea gaps first with land in 25-35 % as a
//!   condition; `land` is plan 02.6-08's (land nearest 25-35 % first).
//! - `spread` (f): among the windows slicing the least (as `no_slice`), land
//!   in 25-35 % first (else within `SPREAD_LAND_SLACK` points of the
//!   nearest), the `SPREAD_SHORTLIST` with the least middle/rim, and of those
//!   the one with the most coast facing open sea.

use serde::{Deserialize, Serialize};

use crate::noise::smoothstep;
use crate::report::breathe::{
    BREAKUP_LARGEST_SHARE, BREAKUP_MIN_CONTINENTS, median, open_coast, playable_grid,
};
use crate::report::cut_options::{CutOption, Field, LAND_BAND, Place, SEARCH_STEP_CELLS};
use crate::report::world::CONTINENT_KM2;
use crate::torus::{components, distance_transform, wrap_offset};

use super::cut::BorderShape;

/// Which cut the world takes (`cut.rule`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutRule {
    /// (a) Today's cut, bit for bit.
    #[default]
    Legacy,
    /// (b) No continent sliced, else the least sliced.
    NoSlice,
    /// (e) The border follows the coast: land kept whole or drowned whole.
    Coast,
    /// (f) Spread first among the least-sliced windows.
    Spread,
}

impl CutRule {
    pub const ALL: [CutRule; 4] = [
        CutRule::Legacy,
        CutRule::NoSlice,
        CutRule::Coast,
        CutRule::Spread,
    ];

    /// The read-out's letter.
    pub fn letter(self) -> &'static str {
        match self {
            CutRule::Legacy => "a",
            CutRule::NoSlice => "b",
            CutRule::Coast => "e",
            CutRule::Spread => "f",
        }
    }
}

/// How the coast rule ranks its windows (`cut.coast_rank`, read only under
/// `cut.rule = coast`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoastRank {
    /// Plan 02.6-09 (DEC-P25-14): breakup and sea gaps first, land in
    /// 25-35 % a condition. See [`coast`]'s ranking.
    #[default]
    Breakup,
    /// Plan 02.6-08's round 2: land nearest 25-35 % first, then the kept
    /// continents broken up, then spread, then the least continental land
    /// drowned, then nearest today's. It crowded seed 2444543505858278042
    /// (one continent of 84 % of the land).
    Land,
}

impl CoastRank {
    /// The read-out's words.
    pub fn words(self) -> &'static str {
        match self {
            CoastRank::Breakup => "breakup first",
            CoastRank::Land => "land first (plan 02.6-08)",
        }
    }
}

/// The world-only `cut` section (plan 02.6-08). Its canonical bytes enter
/// the world key's `cut` stage only when it is not the default, so every
/// legacy key stays. (Plan 02.6-09's `coast_rank` is part of the bytes of
/// every non-legacy cut, so plan 02.6-08's `no_slice`, `spread` and `coast`
/// worlds get new keys; plan 02.6-08's `coast` reproduces, same bytes, with
/// `cut.coast_rank=land`.)
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CutParams {
    /// `legacy` (default), `no_slice`, `coast` or `spread` ([`CutRule`]).
    pub rule: CutRule,
    /// The coast rule's window ranking: `breakup` (default) or `land`
    /// ([`CoastRank`]). Read only under `rule = coast`.
    pub coast_rank: CoastRank,
}

impl CutParams {
    /// Whether this is today's cut.
    pub fn is_legacy(&self) -> bool {
        *self == CutParams::default()
    }
}

/// Under `coast`, kept land lies at least this many coarse cells (about 58
/// km) inside the square's edge, and the keep and drown weights fall from 1
/// to 0 over the same distance: a shelf falls to the abyss over a continental
/// slope of about 5 km in 58 km (about 5 degrees), with no cliff at the edge.
pub const COAST_EDGE_CELLS: usize = 12;
/// Under `spread`, the windows of least middle/rim whose open coast is
/// measured.
pub const SPREAD_SHORTLIST: usize = 12;
/// The spread bar (DEC-P25-07): middle/rim at most this.
pub const SPREAD_BAR: f64 = 1.2;
/// Under `spread`, when no window has land in 25-35 %, the shortlist takes
/// windows up to this many points further outside it than the nearest.
pub const SPREAD_LAND_SLACK: i64 = 2;

/// A window a rule chose and what it does to the land.
#[derive(Debug, Clone, PartialEq)]
pub struct CutChoice {
    pub rule: CutRule,
    /// Domain cell of the window's north-west cell, and its side in cells.
    pub offset: (usize, usize),
    pub side: usize,
    /// Continents with a cell in the window not wholly inside the band's
    /// inner square, and not kept or drowned whole by `coast`; their area.
    pub sliced: usize,
    pub sliced_km2: f64,
    /// Under `coast`: continents drowned whole (area of each whole), and
    /// continents kept whole while reaching into the band.
    pub drowned: usize,
    pub drowned_km2: f64,
    pub kept_in_band: usize,
    /// Land above sea kept in the square after the border, as a share of the
    /// square (coarse cells; the band's land counts unless drowned whole or
    /// the band covers it, see `kept_share`).
    pub land_share: f64,
    /// Middle and rim land shares (middle = central square of half the
    /// area), on the same land.
    pub middle: f64,
    pub rim: f64,
    /// Coast facing open sea in the square, when measured (`spread`).
    pub open_coast: Option<f64>,
    /// Distance of the window's centre from today's, km.
    pub from_today_km: f64,
    pub note: String,
    /// The coast-following border (`coast` only).
    pub border: Option<BorderShape>,
    /// The coast rule's ranking (`coast` only).
    pub coast_rank: Option<CoastRank>,
}

impl CutChoice {
    /// Middle over rim (infinite without rim land).
    pub fn ratio(&self) -> f64 {
        if self.rim > 0.0 {
            self.middle / self.rim
        } else {
            f64::INFINITY
        }
    }
}

/// The land and today's window a rule chooses from.
pub struct CutInput<'a> {
    /// Land above sea level on the wrapped `n` x `n` coarse domain.
    pub land: &'a [bool],
    pub n: usize,
    /// The playable square's side and its border band, cells.
    pub side: usize,
    pub band: usize,
    /// Today's window (`cut::choose_window`).
    pub today: (usize, usize),
    pub cell_km: f64,
    /// The coast rule's ranking.
    pub coast_rank: CoastRank,
}

impl CutInput<'_> {
    fn offsets(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        (0..self.n).step_by(SEARCH_STEP_CELLS).flat_map(move |oz| {
            (0..self.n)
                .step_by(SEARCH_STEP_CELLS)
                .map(move |ox| (ox, oz))
        })
    }

    /// Distance of the window at `o` from today's, cells.
    fn distance_to_today(&self, o: (usize, usize)) -> f64 {
        let n = self.n as f64;
        libm::hypot(
            wrap_offset(self.today.0 as f64, o.0 as f64, n),
            wrap_offset(self.today.1 as f64, o.1 as f64, n),
        )
    }

    /// How far a land share lies outside `LAND_BAND`, in whole points (0
    /// inside it).
    fn band_gap(share: f64) -> i64 {
        (100.0 * (LAND_BAND.0 - share).max(share - LAND_BAND.1).max(0.0)).ceil() as i64
    }
}

/// The window and border of `rule` on `input`.
pub fn choose(rule: CutRule, input: &CutInput<'_>) -> CutChoice {
    match rule {
        CutRule::Legacy => legacy(input),
        CutRule::NoSlice => no_slice(input),
        CutRule::Coast => coast(input),
        CutRule::Spread => spread(input),
    }
}

fn from_option(rule: CutRule, input: &CutInput<'_>, o: &CutOption, note: String) -> CutChoice {
    CutChoice {
        rule,
        offset: o.offset,
        side: o.side,
        sliced: o.sliced,
        sliced_km2: o.sliced_km2,
        drowned: 0,
        drowned_km2: 0.0,
        kept_in_band: 0,
        land_share: o.land_share,
        middle: o.middle,
        rim: o.rim,
        open_coast: None,
        from_today_km: input.distance_to_today(o.offset) * input.cell_km,
        note,
        border: None,
        coast_rank: None,
    }
}

fn legacy(input: &CutInput<'_>) -> CutChoice {
    let field = Field::new(input.land, input.n, input.cell_km, input.band);
    let none = vec![false; field.cells.len()];
    let o = field.measure(input.today, input.side, &none, String::new());
    from_option(
        CutRule::Legacy,
        input,
        &o,
        "today's cut: least continental crust in the border band".to_owned(),
    )
}

/// The windows slicing the least continental land at the band, measured.
fn least_sliced(input: &CutInput<'_>) -> (Vec<CutOption>, usize) {
    let field = Field::new(input.land, input.n, input.cell_km, input.band);
    let none = vec![false; field.cells.len()];
    let scored: Vec<((usize, usize), usize)> = input
        .offsets()
        .map(|o| (o, field.sliced_cells(&field.placement(o, input.side))))
        .collect();
    let least = scored.iter().map(|s| s.1).min().unwrap_or(0);
    let pool = scored
        .iter()
        .filter(|s| s.1 == least)
        .map(|&(o, _)| field.measure(o, input.side, &none, String::new()))
        .collect();
    (pool, least)
}

fn least_note(least: usize, cell_km: f64) -> String {
    if least == 0 {
        "a window slicing no continent".to_owned()
    } else {
        format!(
            "no window slices none; the least sliced, {:.0} km2",
            least as f64 * cell_km * cell_km
        )
    }
}

fn no_slice(input: &CutInput<'_>) -> CutChoice {
    let (pool, least) = least_sliced(input);
    let best = pool.iter().min_by(|p, q| {
        let key = |o: &CutOption| {
            (
                CutInput::band_gap(o.land_share),
                o.ratio() > SPREAD_BAR,
                input.distance_to_today(o.offset),
            )
        };
        let (a, b) = (key(p), key(q));
        a.0.cmp(&b.0)
            .then(a.1.cmp(&b.1))
            .then(a.2.total_cmp(&b.2))
            .then((p.offset.1, p.offset.0).cmp(&(q.offset.1, q.offset.0)))
    });
    match best {
        Some(o) => {
            let note = format!(
                "{}; then land nearest {:.0}-{:.0} %, spread, nearest today's ({} candidates)",
                least_note(least, input.cell_km),
                100.0 * LAND_BAND.0,
                100.0 * LAND_BAND.1,
                pool.len()
            );
            from_option(CutRule::NoSlice, input, o, note)
        }
        None => legacy(input),
    }
}

fn spread(input: &CutInput<'_>) -> CutChoice {
    let (pool, least) = least_sliced(input);
    // Land in range first: the windows whose land lies no more than
    // `SPREAD_LAND_SLACK` points further outside it than the nearest.
    let nearest = pool
        .iter()
        .map(|o| CutInput::band_gap(o.land_share))
        .min()
        .unwrap_or(0);
    let any_in_band = nearest == 0;
    let mut short: Vec<&CutOption> = pool
        .iter()
        .filter(|o| CutInput::band_gap(o.land_share) <= nearest + SPREAD_LAND_SLACK)
        .collect();
    short.sort_by(|p, q| {
        p.ratio()
            .total_cmp(&q.ratio())
            .then(
                input
                    .distance_to_today(p.offset)
                    .total_cmp(&input.distance_to_today(q.offset)),
            )
            .then((p.offset.1, p.offset.0).cmp(&(q.offset.1, q.offset.0)))
    });
    short.truncate(SPREAD_SHORTLIST);
    let measured: Vec<(&CutOption, f64)> = short
        .iter()
        .map(|&o| {
            let (grid, inside, m) = playable_grid(input.land, input.n, o.offset, o.side);
            let open =
                open_coast(&grid, m, input.cell_km, Some(&inside)).map_or(1.0, |c| c.open_share);
            (o, open)
        })
        .collect();
    let best = measured.iter().max_by(|p, q| {
        p.1.total_cmp(&q.1)
            .then(q.0.ratio().total_cmp(&p.0.ratio()))
    });
    match best {
        Some(&(o, open)) => {
            let note = format!(
                "{}; land in {:.0}-{:.0} % first{}; of the {} with the least middle/rim, the \
                 most coast facing open sea",
                least_note(least, input.cell_km),
                100.0 * LAND_BAND.0,
                100.0 * LAND_BAND.1,
                if any_in_band {
                    String::new()
                } else {
                    format!(" (none in range; within {SPREAD_LAND_SLACK} points of the nearest)")
                },
                measured.len()
            );
            let mut c = from_option(CutRule::Spread, input, o, note);
            c.open_coast = Some(open);
            c
        }
        None => legacy(input),
    }
}

/// One land piece of the domain against a window.
#[derive(Debug, Clone, Copy, Default)]
struct Piece {
    cells: usize,
    /// Cells in the window.
    in_window: usize,
    /// A cell in the window less than `COAST_EDGE_CELLS` from its edge, or
    /// outside it.
    outside_keep: bool,
    /// A cell in the border band.
    in_band: bool,
}

impl Piece {
    fn touches(&self) -> bool {
        self.in_window > 0
    }
    fn fits(&self) -> bool {
        self.touches() && !self.outside_keep
    }
}

fn pieces(input: &CutInput<'_>, label: &[u32], count: usize, o: (usize, usize)) -> Vec<Piece> {
    let (n, m, e, b) = (input.n, input.side, COAST_EDGE_CELLS, input.band);
    let mut out = vec![Piece::default(); count];
    for (c, &l) in label.iter().enumerate() {
        if l == u32::MAX {
            continue;
        }
        let p = &mut out[l as usize];
        p.cells += 1;
        let lx = (c % n + n - o.0) % n;
        let lz = (c / n + n - o.1) % n;
        let inside = lx < m && lz < m;
        p.in_window += usize::from(inside);
        let deep = inside && (e..m - e).contains(&lx) && (e..m - e).contains(&lz);
        p.outside_keep |= !deep;
        p.in_band |= inside && !((b..m - b).contains(&lx) && (b..m - b).contains(&lz));
    }
    out
}

fn coast(input: &CutInput<'_>) -> CutChoice {
    let (n, m) = (input.n, input.side);
    let cell_km2 = input.cell_km * input.cell_km;
    let continent_cells = |cells: usize| cells as f64 * cell_km2 >= CONTINENT_KM2 * (1.0 - 1e-9);
    // The window: continents that cannot be kept whole (any cell under
    // `COAST_EDGE_CELLS` from the edge) are drowned; `rank_windows` picks it.
    let field = Field::new(input.land, n, input.cell_km, COAST_EDGE_CELLS);
    let gaps = match input.coast_rank {
        CoastRank::Breakup => continent_gaps(&field, n),
        CoastRank::Land => Vec::new(),
    };
    let scored: Vec<Window> = input
        .offsets()
        .map(|o| {
            let places = field.placement(o, m);
            let drowned: Vec<bool> = places.iter().map(|&p| p == Place::Sliced).collect();
            let lost: usize = places
                .iter()
                .enumerate()
                .filter(|&(_, &p)| p == Place::Sliced)
                .map(|(k, _)| field.count(k, o, m, m) as usize)
                .sum();
            let kept: Vec<usize> = places
                .iter()
                .enumerate()
                .filter(|&(_, &p)| p == Place::Inside)
                .map(|(k, _)| k)
                .collect();
            let sizes: Vec<usize> = kept.iter().map(|&k| field.cells[k].len()).collect();
            let total: usize = sizes.iter().sum();
            let largest = sizes.iter().copied().max().unwrap_or(0);
            let broken = kept.len() >= BREAKUP_MIN_CONTINENTS
                && (largest as f64) < BREAKUP_LARGEST_SHARE * total as f64;
            let option = field.measure(o, m, &drowned, String::new());
            // The largest kept continent's share of the land kept (islands
            // included, as the breakup lines read it).
            let land_cells = option.land_share * (m * m) as f64;
            let largest_share = if land_cells > 0.0 {
                (largest as f64 / land_cells).min(1.0)
            } else {
                1.0
            };
            let gap_median = if gaps.is_empty() {
                0.0
            } else {
                kept_gap_median(&gaps, &kept)
            };
            Window {
                option,
                broken,
                lost,
                continents: kept.len(),
                largest_share,
                gap_median,
            }
        })
        .collect();
    let least = scored.iter().map(|s| s.lost).min().unwrap_or(0);
    let (picked, ranking) = rank_windows(input, &scored);
    let best = picked.map_or(input.today, |w| w.option.offset);
    let best_lost = picked.map_or(0, |w| w.lost);
    // Every land piece, kept whole or drowned whole.
    let (label, count) = components(input.land, n);
    let mut ps = pieces(input, &label, count as usize, best);
    let mut keep: Vec<bool> = ps.iter().map(Piece::fits).collect();
    let area = (m * m) as f64;
    let kept_share = |keep: &[bool], ps: &[Piece]| {
        ps.iter()
            .zip(keep)
            .filter(|&(_, &k)| k)
            .map(|(p, _)| p.in_window)
            .sum::<usize>() as f64
            / area
    };
    // Too much land: drop kept continents reaching the band, smallest first.
    let mut droppable: Vec<usize> = (0..ps.len())
        .filter(|&k| keep[k] && ps[k].in_band && continent_cells(ps[k].cells))
        .collect();
    droppable.sort_by_key(|&k| (ps[k].cells, k));
    let mut dropped = 0usize;
    for k in droppable {
        if kept_share(&keep, &ps) <= LAND_BAND.1 {
            break;
        }
        keep[k] = false;
        ps[k].outside_keep = true;
        dropped += 1;
    }
    let drowned: Vec<bool> = ps
        .iter()
        .zip(&keep)
        .map(|(p, &k)| p.touches() && !k)
        .collect();
    // The weights over the window, on a grid padded so the distances do not
    // wrap across it.
    let pad = COAST_EDGE_CELLS + 2;
    let side = m + 2 * pad;
    let mut keep_mask = vec![false; side * side];
    let mut drown_mask = vec![false; side * side];
    let mut land_kept = vec![false; m * m];
    for lz in 0..m {
        for lx in 0..m {
            let c = ((best.1 + lz) % n) * n + (best.0 + lx) % n;
            let l = label[c];
            if l == u32::MAX {
                continue;
            }
            let at = (lz + pad) * side + lx + pad;
            if keep[l as usize] {
                keep_mask[at] = true;
                land_kept[lz * m + lx] = true;
            } else if drowned[l as usize] {
                drown_mask[at] = true;
            }
        }
    }
    let weights = |mask: &[bool]| -> Vec<u16> {
        let d = distance_transform(mask, side);
        let mut out = Vec::with_capacity(m * m);
        for lz in 0..m {
            for lx in 0..m {
                let dist = d[(lz + pad) * side + lx + pad];
                out.push(BorderShape::quantise(
                    1.0 - smoothstep(dist / COAST_EDGE_CELLS as f64),
                ));
            }
        }
        out
    };
    let border = BorderShape {
        side: m,
        keep: weights(&keep_mask),
        drown: weights(&drown_mask),
    };
    // Middle and rim of the kept land.
    let mid = ((m as f64) / std::f64::consts::SQRT_2).round() as usize;
    let mo = (m - mid) / 2;
    let in_mid =
        |lx: usize, lz: usize| (mo..mo + mid).contains(&lx) && (mo..mo + mid).contains(&lz);
    let (mut middle, mut rim) = (0usize, 0usize);
    for (c, &l) in land_kept.iter().enumerate() {
        if l {
            if in_mid(c % m, c / m) {
                middle += 1;
            } else {
                rim += 1;
            }
        }
    }
    let continents_where = |f: &dyn Fn(usize) -> bool| -> (usize, f64) {
        let ks: Vec<usize> = (0..ps.len())
            .filter(|&k| continent_cells(ps[k].cells) && f(k))
            .collect();
        (
            ks.len(),
            ks.iter().map(|&k| ps[k].cells as f64 * cell_km2).sum(),
        )
    };
    let (drowned_n, drowned_km2) = continents_where(&|k| drowned[k]);
    let (kept_in_band, _) = continents_where(&|k| keep[k] && ps[k].in_band);
    CutChoice {
        rule: CutRule::Coast,
        offset: best,
        side: m,
        sliced: 0,
        sliced_km2: 0.0,
        drowned: drowned_n,
        drowned_km2,
        kept_in_band,
        land_share: kept_share(&keep, &ps),
        middle: middle as f64 / (mid * mid).max(1) as f64,
        rim: rim as f64 / (area - (mid * mid) as f64).max(1.0),
        open_coast: None,
        from_today_km: input.distance_to_today(best) * input.cell_km,
        note: format!(
            "border follows the coast: land kept whole at least {COAST_EDGE_CELLS} cells inside \
             the edge or drowned whole; {ranking} ({:.0} km2 drowned in the window; least \
             possible {:.0} km2){}",
            best_lost as f64 * cell_km2,
            least as f64 * cell_km2,
            if dropped > 0 {
                format!("; {dropped} kept continents in the band drowned to bring land to 35 %")
            } else {
                String::new()
            }
        ),
        border: Some(border),
        coast_rank: Some(input.coast_rank),
    }
}

/// One candidate window of the coast rule and what its ranking reads.
struct Window {
    option: CutOption,
    /// Plan 02.6-08's breakup flag: at least `BREAKUP_MIN_CONTINENTS` kept
    /// with the largest under `BREAKUP_LARGEST_SHARE` of the kept continents.
    broken: bool,
    /// Continental cells drowned in the window.
    lost: usize,
    /// Continents kept whole, the largest's share of the land kept, and the
    /// median of each kept continent's smallest sea gap (cells, proxy of
    /// [`continent_gaps`]; 0 with fewer than two).
    continents: usize,
    largest_share: f64,
    gap_median: f64,
}

/// The smallest sea gap between every two continents of `field`, in cells:
/// the wrapped distance from one continent's nearest cell to the other's,
/// less one cell (two continents one sea cell apart are one cell apart, as
/// the sea-gap lines count it). It stands in for the report's sea gap
/// (`report::breathe::sea_gap`, which reads only neighbouring regions)
/// so that each window's kept continents can be read without measuring the
/// window: whatever the window drowns, the gaps between the continents it
/// keeps stay these.
fn continent_gaps(field: &Field, n: usize) -> Vec<Vec<f64>> {
    let count = field.cells.len();
    let mut gaps = vec![vec![f64::INFINITY; count]; count];
    for k in 0..count {
        let mut mask = vec![false; n * n];
        for &c in &field.cells[k] {
            mask[c] = true;
        }
        let d = distance_transform(&mask, n);
        for j in (0..count).filter(|&j| j != k) {
            let least = field.cells[j]
                .iter()
                .map(|&c| d[c])
                .fold(f64::INFINITY, f64::min);
            gaps[k][j] = (least - 1.0).max(0.0);
        }
    }
    gaps
}

/// The median over the `kept` continents of each one's smallest gap to
/// another kept continent (0 with fewer than two).
fn kept_gap_median(gaps: &[Vec<f64>], kept: &[usize]) -> f64 {
    if kept.len() < 2 {
        return 0.0;
    }
    let mut smallest: Vec<f64> = kept
        .iter()
        .map(|&k| {
            kept.iter()
                .filter(|&&j| j != k)
                .map(|&j| gaps[k][j])
                .fold(f64::INFINITY, f64::min)
        })
        .collect();
    median(&mut smallest)
}

/// The coast rule's pick among `scored`, and the ranking in words.
///
/// Under `CoastRank::Breakup` (plan 02.6-09, DEC-P25-14):
/// 1. **Land is a condition**: only windows whose land kept lies in
///    25-35 % of the square (`LAND_BAND`) take part. When none does, the
///    windows nearest the band (fewest whole points outside it) take part
///    instead, and the note says so.
/// 2. **Breakup tier**: of those, the windows keeping at least
///    `BREAKUP_MIN_CONTINENTS` continents whole rank first (when none does,
///    all take part).
/// 3. **Breakup and sea gaps, equal weight**: each window takes its rank by
///    the largest kept continent's share of the land kept (smaller first)
///    and its rank by the median of each kept continent's smallest sea gap
///    ([`continent_gaps`], larger first); a window's rank is the number of
///    windows strictly better on that measure. The least sum of the two
///    ranks wins.
/// 4. Ties: spread (middle/rim at most `SPREAD_BAR` first), then the least
///    continental land drowned, then nearest today's, then the offset.
///
/// Under `CoastRank::Land`, plan 02.6-08's round 2: land nearest 25-35 %
/// (whole points outside), then plan 02.6-08's breakup flag, then spread,
/// then the least land drowned, then nearest today's.
fn rank_windows<'a>(input: &CutInput<'_>, scored: &'a [Window]) -> (Option<&'a Window>, String) {
    let ties = |p: &Window, q: &Window| {
        (p.option.ratio() > SPREAD_BAR)
            .cmp(&(q.option.ratio() > SPREAD_BAR))
            .then(p.lost.cmp(&q.lost))
            .then(
                input
                    .distance_to_today(p.option.offset)
                    .total_cmp(&input.distance_to_today(q.option.offset)),
            )
            .then(
                (p.option.offset.1, p.option.offset.0).cmp(&(q.option.offset.1, q.option.offset.0)),
            )
    };
    let band = format!("{:.0}-{:.0} %", 100.0 * LAND_BAND.0, 100.0 * LAND_BAND.1);
    if input.coast_rank == CoastRank::Land {
        let picked = scored.iter().min_by(|p, q| {
            CutInput::band_gap(p.option.land_share)
                .cmp(&CutInput::band_gap(q.option.land_share))
                .then((!p.broken).cmp(&!q.broken))
                .then_with(|| ties(p, q))
        });
        return (
            picked,
            format!(
                "ranked land first (plan 02.6-08): the window with land nearest {band}, then the \
                 continents kept broken up, then spread, then the least continental land \
                 drowned, then nearest today's"
            ),
        );
    }
    let nearest = scored
        .iter()
        .map(|w| CutInput::band_gap(w.option.land_share))
        .min()
        .unwrap_or(0);
    let pool: Vec<&Window> = scored
        .iter()
        .filter(|w| CutInput::band_gap(w.option.land_share) == nearest)
        .collect();
    let tier = pool.iter().any(|w| w.continents >= BREAKUP_MIN_CONTINENTS);
    let pool: Vec<&Window> = pool
        .into_iter()
        .filter(|w| !tier || w.continents >= BREAKUP_MIN_CONTINENTS)
        .collect();
    // Rank = how many windows are strictly better on the measure.
    let mut by_largest: Vec<f64> = pool.iter().map(|w| w.largest_share).collect();
    by_largest.sort_by(f64::total_cmp);
    let mut by_gap: Vec<f64> = pool.iter().map(|w| w.gap_median).collect();
    by_gap.sort_by(f64::total_cmp);
    let score = |w: &Window| {
        let smaller = by_largest.partition_point(|&v| v < w.largest_share);
        let wider = by_gap.len() - by_gap.partition_point(|&v| v <= w.gap_median);
        smaller + wider
    };
    let picked = pool
        .iter()
        .copied()
        .min_by(|p, q| score(p).cmp(&score(q)).then_with(|| ties(p, q)));
    let cell_km = input.cell_km;
    let words = format!(
        "ranked breakup first: windows with land in {band}{}, of those the ones keeping at \
         least {BREAKUP_MIN_CONTINENTS} continents whole{} ({} windows), then the least sum of \
         two ranks, equal weight: the largest kept continent's share of the land kept (smaller \
         first) and the median of each kept continent's smallest sea gap (larger first; gap: \
         nearest cells less one cell, km), then spread, then the least continental land \
         drowned, then nearest today's; the pick keeps {} continents, largest {:.0} % of the \
         land, gap median {:.0} km",
        if nearest == 0 {
            String::new()
        } else {
            format!(" (none in range: the nearest, {nearest} points outside)")
        },
        if tier {
            ""
        } else {
            " (none does: all of them)"
        },
        pool.len(),
        picked.map_or(0, |w| w.continents),
        100.0 * picked.map_or(0.0, |w| w.largest_share),
        picked.map_or(0.0, |w| w.gap_median) * cell_km,
    );
    (picked, words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::cut::{band_cells, border_taper, choose_window};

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

    fn input(
        land: &[bool],
        n: usize,
        side: usize,
        band: usize,
        today: (usize, usize),
    ) -> CutInput<'_> {
        CutInput {
            land,
            n,
            side,
            band,
            today,
            cell_km: CELL_KM,
            coast_rank: CoastRank::default(),
        }
    }

    #[test]
    fn the_cut_section_parses_and_the_default_is_legacy() {
        use crate::params::{Overrides, resolve_section};
        let (p, bytes) = resolve_section::<CutParams>(None, "cut").expect("resolves");
        assert!(p.is_legacy());
        assert_eq!(p.rule, CutRule::Legacy);
        assert!(!bytes.is_empty());
        for (text, rule) in [
            ("no_slice", CutRule::NoSlice),
            ("coast", CutRule::Coast),
            ("spread", CutRule::Spread),
        ] {
            let mut o = Overrides::default();
            o.set("cut.rule", text).expect("valid");
            let (p, _) = resolve_section::<CutParams>(o.section("cut"), "cut").expect("resolves");
            assert_eq!(p.rule, rule);
            assert_eq!(p.coast_rank, CoastRank::Breakup);
            assert!(!p.is_legacy());
        }
        // Plan 02.6-08's coast ranking stays selectable.
        let mut o = Overrides::default();
        o.set("cut.rule", "coast").expect("valid");
        o.set("cut.coast_rank", "land").expect("valid");
        let (p, _) = resolve_section::<CutParams>(o.section("cut"), "cut").expect("resolves");
        assert_eq!((p.rule, p.coast_rank), (CutRule::Coast, CoastRank::Land));
        // Spelled out at its default it leaves the section legacy.
        let mut alone = Overrides::default();
        alone.set("cut.coast_rank", "breakup").expect("valid");
        let (p, _) = resolve_section::<CutParams>(alone.section("cut"), "cut").expect("resolves");
        assert!(p.is_legacy());
    }

    /// (e) ranked breakup first (plan 02.6-09): with two windows whose land
    /// is in 25-35 %, it takes the one with four continents wide apart over
    /// the fuller one, a large continent with two small ones close by.
    #[test]
    fn coast_ranks_a_broken_up_window_with_wide_gaps_over_a_crowded_one() {
        let (n, m) = (320, 128);
        // Broken up: four continents of 34 x 34 cells (1,156 cells of 100
        // km2), 30 cells apart, 28.2 % of the window together; any three
        // are 21 %, under the band. The inner square (12 cells in) holds
        // all four only at offset (8, 8).
        let broken = [
            (20, 20, 54, 54),
            (84, 20, 118, 54),
            (20, 84, 54, 118),
            (84, 84, 118, 118),
        ];
        // Crowded and fuller: a continent of 64 x 64 and two of 20 x 21, 2
        // cells from it: 30.1 % of the window, the largest 83 % of it.
        let crowded = [(180, 20, 244, 84), (246, 20, 266, 41), (180, 86, 200, 107)];
        let rects: Vec<_> = broken.iter().chain(&crowded).copied().collect();
        let land = mask(n, &rects);
        let mut at = input(&land, n, m, 4, (180, 8));
        let c = choose(CutRule::Coast, &at);
        assert_eq!(c.coast_rank, Some(CoastRank::Breakup));
        assert_eq!(c.offset, (8, 8), "{c:?}");
        assert!((0.25..=0.35).contains(&c.land_share), "{c:?}");
        assert!(c.note.contains("keeps 4 continents"), "{}", c.note);
        // Plan 02.6-08's ranking stays available and runs.
        at.coast_rank = CoastRank::Land;
        let e8 = choose(CutRule::Coast, &at);
        assert_eq!(e8.coast_rank, Some(CoastRank::Land));
        assert!(e8.note.contains("land first"), "{}", e8.note);
    }

    /// `legacy` reports today's window and nothing else.
    #[test]
    fn the_legacy_rule_keeps_todays_window() {
        let n = 128;
        let land = mask(n, &[(20, 20, 40, 40), (55, 20, 75, 40)]);
        let c = choose(CutRule::Legacy, &input(&land, n, 64, 4, (0, 0)));
        assert_eq!((c.offset, c.side, c.sliced), ((0, 0), 64, 1));
        assert!(c.border.is_none());
    }

    /// (b) finds the one window that slices nothing: two continents 40 cells
    /// apart that fit together in a 64-cell window only one way (on the
    /// 8-cell grid) once the band is clear.
    #[test]
    fn no_slice_finds_a_window_slicing_nothing() {
        let n = 128;
        // Continents (416 cells of 100 km2 each) at x 20-36 and 60-76 (z
        // 40-66): together 56 cells across, so the window's inner square (64
        // - 2 x 4 = 56) holds both only at x offset 16.
        let land = mask(n, &[(20, 40, 36, 66), (60, 40, 76, 66)]);
        // Today's window slices the east continent.
        let today = (0, 16);
        let a = choose(CutRule::Legacy, &input(&land, n, 64, 4, today));
        assert!(a.sliced > 0);
        let b = choose(CutRule::NoSlice, &input(&land, n, 64, 4, today));
        assert_eq!(b.sliced, 0, "{b:?}");
        assert_eq!(b.offset.0, 16, "{b:?}");
        assert!(b.border.is_none());
        let f = choose(CutRule::Spread, &input(&land, n, 64, 4, today));
        assert_eq!(f.sliced, 0, "{f:?}");
    }

    /// (e): every land cell in the window is kept with no taper at all, or
    /// belongs to a piece drowned whole; the edge is abyssal and the band
    /// falls smoothly where no land is kept.
    #[test]
    fn coast_keeps_or_drowns_each_piece_whole() {
        let (n, m) = (160, 128);
        let band = band_cells(6000, 192).min(31);
        // A continent into the band but clear of the edge, one through the
        // edge of every window that holds the first whole, a small island in
        // the band, and a continent inside.
        let land = mask(
            n,
            &[
                (40, 16, 70, 40),
                (60, 60, 90, 80),
                (100, 100, 104, 104),
                (0, 0, 2, 160),
            ],
        );
        let fraction: Vec<f64> = land.iter().map(|&l| f64::from(u8::from(l))).collect();
        let today = choose_window(&fraction, n, m, band).offset;
        let c = choose(CutRule::Coast, &input(&land, n, m, band, today));
        let shape = c.border.as_ref().expect("coast draws a border");
        assert_eq!((shape.side, c.sliced), (m, 0));
        let (label, _) = components(&land, n);
        let cell = 192.0;
        let playable = m as i64 * 192;
        let taper = |lx: usize, lz: usize| {
            let (x, z) = ((lx as f64 + 0.5) * cell, (lz as f64 + 0.5) * cell);
            shape.taper(border_taper(playable, x, z), x, z)
        };
        // Per piece: the taper at its cells in the window.
        let mut seen: std::collections::BTreeMap<u32, (f64, f64)> = Default::default();
        for lz in 0..m {
            for lx in 0..m {
                let d = ((c.offset.1 + lz) % n) * n + (c.offset.0 + lx) % n;
                if label[d] == u32::MAX {
                    continue;
                }
                let t = taper(lx, lz);
                let e = seen.entry(label[d]).or_insert((f64::INFINITY, 0.0));
                *e = (e.0.min(t), e.1.max(t));
            }
        }
        assert!(!seen.is_empty());
        for (piece, (lo, hi)) in &seen {
            let kept = *hi == 0.0;
            let drowned = *lo > 0.95;
            assert!(
                kept || drowned,
                "piece {piece} cut by the border: {lo}..{hi}"
            );
        }
        // The edge is abyssal all round.
        for k in 0..m {
            for (lx, lz) in [(k, 0), (k, m - 1), (0, k), (m - 1, k)] {
                assert!(taper(lx, lz) > 0.9, "edge ({lx}, {lz}): {}", taper(lx, lz));
            }
        }
    }
}
