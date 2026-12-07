//! Room to breathe (phase 02.6): how far apart a world's continents stand,
//! how its land spreads over the playable square, how its plates keep moving
//! and where they stall.
//!
//! The land measures are the plate-free ones of the parked 02.5 spike
//! (`spike-02.5-final`, `stages/lithosphere/measure.rs`), adapted to the world
//! history's present continental crust on the wrapped coarse grid. Each runs
//! on the whole wrapped domain and on the playable square lifted out of it
//! (`playable_grid`), where nothing is measured across the wrap. The speed
//! lines read `WorldHistory::motion_windows`, the onset lines the stall
//! onsets the history records; all of it is measurement and moves no world
//! bit.

use crate::stages::tectonics::HistoryParams;
use crate::stages::tectonics::history::{
    AfterContact, CONTINENTAL, Consumer, ContactDiag, MotionWindow, NEAR_CONTACT_KM, NO_SOURCE,
    OnsetPlate, OverlapBudget, Partner, STALLED_MIN_NOMINAL_MM_YR, STALLED_WALL_SCALE, StallOnset,
    StallSplit, Weld, WorldHistory,
};
use crate::stages::tectonics::late::{LateDiag, PairClass, quarter};
pub use crate::torus::open_land;
use crate::torus::{
    close_water, components, distance_transform, feature_transform, wrap_offset, wrap_period,
};
use crate::world::cut::planned_centre;

use super::world::CONTINENT_KM2;

/// Breakup: at least this many continents ...
pub const BREAKUP_MIN_CONTINENTS: usize = 3;
/// ... with the largest under this share of all land (DEC-P25-06).
pub const BREAKUP_LARGEST_SHARE: f64 = 0.5;
/// A coast faces open sea when the nearest other continent is at least this
/// far away (km): the sea-gap bar.
pub const OPEN_SEA_KM: f64 = 500.0;
/// The plate speeds the report compares against, mm/yr (Earth's plates).
pub const SPEED_BAND_MM_YR: (f64, f64) = (20.0, 100.0);
/// The motion bar's band, mm/yr (DEC-P25-10): at least `MOTION_BAR_SHARE` of
/// the plates in it over the last 10 Myr window. `SPEED_BAND_MM_YR` is
/// reported beside it.
pub const MOTION_BAND_MM_YR: (f64, f64) = (10.0, 100.0);
/// The motion bar: this share of the plates in `MOTION_BAND_MM_YR`.
pub const MOTION_BAR_SHARE: f64 = 0.5;
/// The stall bars (DEC-P25-06, counted as DEC-P25-10 says): stalls without a
/// firm collision under this share of the plates at `STALL_BAR_AT_MYR` and
/// at the end.
pub const STALL_BAR_EARLY: f64 = 0.25;
pub const STALL_BAR_END: f64 = 0.40;
/// History time of the early stall bar, Myr (the window ending nearest it).
pub const STALL_BAR_AT_MYR: f64 = 60.0;
/// Upper edges of the onset distance bins, as a share of half the domain side.
pub const ONSET_DISTANCE_EDGES: [f64; 4] = [0.25, 0.5, 0.75, 1.0];
/// Width of the onset time bins, Myr.
pub const ONSET_BIN_MYR: f64 = 10.0;

/// The nearest-rank `q` quantile of `values` (0 when empty).
fn quantile(values: &mut [f64], q: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    let rank = (q * values.len() as f64).ceil() as usize;
    values[rank.clamp(1, values.len()) - 1]
}

/// The continents of a land mask on the `m` x `m` torus of `cell_km` cells.
#[derive(Debug, Clone, PartialEq)]
pub struct Continents {
    /// Continent of each cell (`u32::MAX` off every continent), numbered in
    /// row-major order of each continent's first cell.
    pub id: Vec<u32>,
    /// Area of each continent (km2).
    pub area_km2: Vec<f64>,
    /// Area of all land, small islands included (km2).
    pub land_km2: f64,
}

impl Continents {
    /// The largest continent's share of all land (0 without land).
    pub fn largest_share(&self) -> f64 {
        let largest = self.area_km2.iter().copied().fold(0.0, f64::max);
        if self.land_km2 > 0.0 {
            largest / self.land_km2
        } else {
            0.0
        }
    }
}

/// The continents (4-connected land components of at least `CONTINENT_KM2`)
/// of `land` on the `m` x `m` torus.
pub fn continents(land: &[bool], m: usize, cell_km: f64) -> Continents {
    let cell_km2 = cell_km * cell_km;
    let (label, count) = components(land, m);
    let mut size = vec![0usize; count as usize];
    for &l in label.iter().filter(|&&l| l != u32::MAX) {
        size[l as usize] += 1;
    }
    let mut renumber = vec![u32::MAX; count as usize];
    let mut area_km2 = Vec::new();
    for (l, &cells) in size.iter().enumerate() {
        let area = cells as f64 * cell_km2;
        // A relative slack, so an area at the bar in exact arithmetic passes.
        if area >= CONTINENT_KM2 * (1.0 - 1e-9) {
            renumber[l] = area_km2.len() as u32;
            area_km2.push(area);
        }
    }
    Continents {
        id: label
            .iter()
            .map(|&l| {
                if l == u32::MAX {
                    u32::MAX
                } else {
                    renumber[l as usize]
                }
            })
            .collect(),
        area_km2,
        land_km2: land.iter().filter(|&&x| x).count() as f64 * cell_km2,
    }
}

/// Broken up: at least `BREAKUP_MIN_CONTINENTS` continents with the largest
/// under `BREAKUP_LARGEST_SHARE` of the land.
pub fn is_breakup(continents: usize, largest_share: f64) -> bool {
    continents >= BREAKUP_MIN_CONTINENTS && largest_share < BREAKUP_LARGEST_SHARE
}

/// The sea gaps between neighbouring continents.
#[derive(Debug, Clone, PartialEq)]
pub struct SeaGap {
    /// Median over continents of each one's smallest gap to a neighbour (km);
    /// `None` with fewer than two continents.
    pub median_km: Option<f64>,
    /// The smallest gap of all (km).
    pub worst_km: Option<f64>,
    /// Continents measured.
    pub continents: usize,
    /// Each continent's smallest gap to a neighbour (km), ascending.
    pub smallest_km: Vec<f64>,
}

/// The sea gaps of `land` on the `m` x `m` torus: every cell takes the
/// continent of its nearest continental cell (a Voronoi partition through
/// the wrapped feature transform); two continents are neighbours where their
/// regions touch (4 neighbours, both cells in `inside` when given), and their
/// gap is the least `dist_to_A + dist_to_B` over the touching cell pairs, in
/// km. Islands under `CONTINENT_KM2` are not continents and do not split a
/// gap.
pub fn sea_gap(land: &[bool], m: usize, cell_km: f64, inside: Option<&[bool]>) -> SeaGap {
    let found = continents(land, m, cell_km);
    let count = found.area_km2.len();
    if count < 2 {
        return SeaGap {
            median_km: None,
            worst_km: None,
            continents: count,
            smallest_km: Vec::new(),
        };
    }
    let mask: Vec<bool> = found.id.iter().map(|&id| id != u32::MAX).collect();
    let (dist, nearest) = feature_transform(&mask, m);
    let region: Vec<u32> = nearest.iter().map(|&c| found.id[c]).collect();
    let within = |c: usize| inside.is_none_or(|s| s[c]);
    let mut smallest = vec![f64::INFINITY; count];
    for c in (0..m * m).filter(|&c| within(c)) {
        let (i, j) = (c % m, c / m);
        for other in [j * m + (i + 1) % m, ((j + 1) % m) * m + i] {
            let (a, b) = (region[c], region[other]);
            if a != b && within(other) {
                let gap = (dist[c] + dist[other]) * cell_km;
                smallest[a as usize] = smallest[a as usize].min(gap);
                smallest[b as usize] = smallest[b as usize].min(gap);
            }
        }
    }
    let mut gaps: Vec<f64> = smallest.into_iter().filter(|g| g.is_finite()).collect();
    let worst = gaps.iter().copied().fold(f64::INFINITY, f64::min);
    SeaGap {
        median_km: (!gaps.is_empty()).then(|| median(&mut gaps)),
        worst_km: worst.is_finite().then_some(worst),
        continents: count,
        smallest_km: gaps,
    }
}

/// The median of `values` (the mean of the middle two for an even count; 0
/// when empty).
pub(crate) fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    let k = values.len();
    if k % 2 == 1 {
        values[k / 2]
    } else {
        0.5 * (values[k / 2 - 1] + values[k / 2])
    }
}

/// A square window on the `m` x `m` torus and its middle: the cells whose
/// centre lies within half of `side_cells` of `centre` (cells, wrapped; the
/// interval half open) on both axes, and among them the central square of
/// side `side_cells / sqrt(2)` (half the window's area).
pub fn window_cells(m: usize, centre: (f64, f64), side_cells: f64) -> (Vec<bool>, Vec<bool>) {
    let (half, inner) = (
        0.5 * side_cells,
        0.5 * side_cells / std::f64::consts::SQRT_2,
    );
    let mut window = vec![false; m * m];
    let mut middle = vec![false; m * m];
    for c in 0..m * m {
        let (x, y) = ((c % m) as f64 + 0.5, (c / m) as f64 + 0.5);
        let (dx, dy) = (
            wrap_offset(centre.0, x, m as f64),
            wrap_offset(centre.1, y, m as f64),
        );
        // Half-open, so a window of k cells holds k cells a side.
        let within = |d: f64, r: f64| (-r..r).contains(&d);
        window[c] = within(dx, half) && within(dy, half);
        middle[c] = within(dx, inner) && within(dy, inner);
    }
    (window, middle)
}

/// Land in the middle of a window against its rim.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LandSpread {
    /// Land share of the middle square (half the window's area).
    pub middle: f64,
    /// Land share of the rest of the window.
    pub rim: f64,
}

impl LandSpread {
    /// Middle over rim (infinite when the rim has no land).
    pub fn ratio(&self) -> f64 {
        if self.rim > 0.0 {
            self.middle / self.rim
        } else {
            f64::INFINITY
        }
    }
}

/// [`LandSpread`] of `land` in the window of [`window_cells`].
pub fn land_spread(land: &[bool], m: usize, centre: (f64, f64), side_cells: f64) -> LandSpread {
    let (window, middle) = window_cells(m, centre, side_cells);
    let share = |inside: &dyn Fn(usize) -> bool| {
        let (mut cells, mut wet) = (0usize, 0usize);
        for c in (0..m * m).filter(|&c| inside(c)) {
            cells += 1;
            wet += usize::from(land[c]);
        }
        if cells == 0 {
            0.0
        } else {
            wet as f64 / cells as f64
        }
    };
    LandSpread {
        middle: share(&|c| middle[c]),
        rim: share(&|c| window[c] && !middle[c]),
    }
}

/// The continental coast and how far it looks across the sea.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpenCoast {
    /// Continental coast cells measured.
    pub coast_cells: usize,
    /// Share of them whose nearest other continent is at least `OPEN_SEA_KM`
    /// away.
    pub open_share: f64,
    /// 10th percentile and median of that distance (km); `None` with a single
    /// continent (every coast is open).
    pub p10_km: Option<f64>,
    pub median_km: Option<f64>,
}

/// The coast cells of every continent of `land` (continent cells with a
/// 4-neighbour that is not land; in `inside` when given) and, for each, the
/// straight-line distance across water to the nearest cell of any other
/// continent on the `m` x `m` torus (centre to centre less one cell, so it
/// matches `sea_gap`); `None` without a coast cell.
pub fn open_coast(
    land: &[bool],
    m: usize,
    cell_km: f64,
    inside: Option<&[bool]>,
) -> Option<OpenCoast> {
    let found = continents(land, m, cell_km);
    let count = found.area_km2.len();
    let coast: Vec<usize> = (0..m * m)
        .filter(|&c| found.id[c] != u32::MAX && inside.is_none_or(|s| s[c]))
        .filter(|&c| crate::torus::neighbours4(c, m).iter().any(|&o| !land[o]))
        .collect();
    if coast.is_empty() {
        return None;
    }
    if count < 2 {
        return Some(OpenCoast {
            coast_cells: coast.len(),
            open_share: 1.0,
            p10_km: None,
            median_km: None,
        });
    }
    let mut distance = vec![f64::INFINITY; coast.len()];
    for k in 0..count as u32 {
        let others: Vec<bool> = found
            .id
            .iter()
            .map(|&id| id != u32::MAX && id != k)
            .collect();
        let dist = distance_transform(&others, m);
        for (d, &c) in distance.iter_mut().zip(&coast) {
            if found.id[c] == k {
                // Across the water: centre to centre less the two half
                // cells of land at either end.
                *d = (dist[c] - 1.0).max(0.0) * cell_km;
            }
        }
    }
    let open = distance.iter().filter(|&&d| d >= OPEN_SEA_KM).count();
    Some(OpenCoast {
        coast_cells: coast.len(),
        open_share: open as f64 / coast.len() as f64,
        p10_km: Some(quantile(&mut distance.clone(), 0.1)),
        median_km: Some(quantile(&mut distance, 0.5)),
    })
}

/// The `side` x `side` playable square whose north-west cell is domain cell
/// `offset`, lifted out of the wrapped `n` x `n` domain onto a torus of
/// `2 side` cells: land outside the square is sea, and the padding is as wide
/// as the square, so nothing is measured across the wrap within one square
/// side. Returns the land, the cells of the square and the new side.
pub fn playable_grid(
    land: &[bool],
    n: usize,
    offset: (usize, usize),
    side: usize,
) -> (Vec<bool>, Vec<bool>, usize) {
    let m = 2 * side;
    let mut out = vec![false; m * m];
    let mut inside = vec![false; m * m];
    for j in 0..side {
        for i in 0..side {
            let (x, z) = ((offset.0 + i) % n, (offset.1 + j) % n);
            out[j * m + i] = land[z * n + x];
            inside[j * m + i] = true;
        }
    }
    (out, inside, m)
}

/// The land measures of one grid.
#[derive(Debug, Clone, PartialEq)]
pub struct Landscape {
    pub land_km2: f64,
    pub continents: usize,
    pub largest_share: f64,
    pub gap: SeaGap,
    pub coast: Option<OpenCoast>,
}

impl Landscape {
    /// Measures `land` on the `m` x `m` torus (only `inside` when given).
    pub fn of(land: &[bool], m: usize, cell_km: f64, inside: Option<&[bool]>) -> Landscape {
        let found = continents(land, m, cell_km);
        Landscape {
            land_km2: found.land_km2,
            continents: found.area_km2.len(),
            largest_share: found.largest_share(),
            gap: sea_gap(land, m, cell_km, inside),
            coast: open_coast(land, m, cell_km, inside),
        }
    }

    pub fn is_breakup(&self) -> bool {
        is_breakup(self.continents, self.largest_share)
    }
}

/// Stalled by the speed rule: a 10 Myr mean under `STALLED_MIN_NOMINAL_MM_YR`.
pub fn is_stalled(window_mean_mm_yr: f64) -> bool {
    window_mean_mm_yr < STALLED_MIN_NOMINAL_MM_YR
}

/// Slowed: a 10 Myr mean under `STALLED_WALL_SCALE` of the plate's own best
/// 10 Myr mean.
pub fn is_slowed(window_mean_mm_yr: f64, best_mm_yr: f64) -> bool {
    window_mean_mm_yr < STALLED_WALL_SCALE * best_mm_yr
}

/// One 10 Myr window by the speed rules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeedWindow {
    /// History time at the end of the window, Myr.
    pub t_myr: f64,
    /// Plates owning cells at its end.
    pub plates: usize,
    /// Of them, stalled (`is_stalled`) and slowed against their best window
    /// up to then (`is_slowed`).
    pub stalled: usize,
    pub slowed: usize,
}

/// The speed-rule stalled and slowed counts of every window.
pub fn speed_windows(windows: &[MotionWindow]) -> Vec<SpeedWindow> {
    let mut best: Vec<f64> = Vec::new();
    windows
        .iter()
        .map(|w| {
            best.resize(w.realised_mm_yr.len(), 0.0);
            for (b, &v) in best.iter_mut().zip(&w.realised_mm_yr) {
                *b = b.max(v);
            }
            let mut row = SpeedWindow {
                t_myr: w.t_myr,
                plates: 0,
                stalled: 0,
                slowed: 0,
            };
            for (p, &v) in w.realised_mm_yr.iter().enumerate() {
                if !w.owns_cells[p] {
                    continue;
                }
                row.plates += 1;
                row.stalled += usize::from(is_stalled(v));
                row.slowed += usize::from(is_slowed(v, best[p]));
            }
            row
        })
        .collect()
}

/// The speeds of the plates owning cells at the end of the history.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlateSpeeds {
    pub plates: usize,
    /// Over the last window: fastest, median, and plates inside
    /// `SPEED_BAND_MM_YR`.
    pub last_fastest: f64,
    pub last_median: f64,
    pub last_in_band: usize,
    /// Over the last window, plates inside `MOTION_BAND_MM_YR` (the motion
    /// bar).
    pub last_in_motion_band: usize,
    /// Over each plate's best window: the same.
    pub best_fastest: f64,
    pub best_median: f64,
    pub best_in_band: usize,
}

/// [`PlateSpeeds`] of the windows; `None` without a window.
pub fn plate_speeds(windows: &[MotionWindow]) -> Option<PlateSpeeds> {
    let last = windows.last()?;
    let owners: Vec<usize> = (0..last.realised_mm_yr.len())
        .filter(|&p| last.owns_cells[p])
        .collect();
    let mut now: Vec<f64> = owners.iter().map(|&p| last.realised_mm_yr[p]).collect();
    let mut best: Vec<f64> = owners
        .iter()
        .map(|&p| {
            windows
                .iter()
                .filter_map(|w| w.realised_mm_yr.get(p).copied())
                .fold(0.0, f64::max)
        })
        .collect();
    let within =
        |v: &[f64], (lo, hi): (f64, f64)| v.iter().filter(|&&s| (lo..=hi).contains(&s)).count();
    let in_band = |v: &[f64]| within(v, SPEED_BAND_MM_YR);
    Some(PlateSpeeds {
        plates: owners.len(),
        last_fastest: now.iter().copied().fold(0.0, f64::max),
        last_in_band: in_band(&now),
        last_in_motion_band: within(&now, MOTION_BAND_MM_YR),
        last_median: median(&mut now),
        best_fastest: best.iter().copied().fold(0.0, f64::max),
        best_in_band: in_band(&best),
        best_median: median(&mut best),
    })
}

/// The firm-collision guard (DEC-P25-13): the share of the plates in a firm
/// collision at the end should stay at about this at the median.
pub const FIRM_GUARD_SHARE: f64 = 0.6;

/// The motion bar as DEC-P25-13 reads it (plan 02.6-08): over the plates
/// owning cells at the end that are not in a firm collision over the last
/// window, the share moving in `MOTION_BAND_MM_YR`; with the firm-collision
/// guard and the all-plates readings beside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionBar {
    /// Plates owning cells at the end, and of them in a firm collision over
    /// the last window (`ContactDiag::firm_at_end`).
    pub plates: usize,
    pub firm: usize,
    /// Plates not in a firm collision, and of them in `MOTION_BAND_MM_YR`.
    pub free: usize,
    pub free_in_band: usize,
    /// Every plate in `MOTION_BAND_MM_YR` and in `SPEED_BAND_MM_YR` (the
    /// old readings).
    pub all_in_band: usize,
    pub all_in_speed_band: usize,
}

impl MotionBar {
    /// Share of the plates not in a firm collision moving in the band.
    pub fn free_share(&self) -> f64 {
        self.free_in_band as f64 / self.free.max(1) as f64
    }

    /// Share of all plates in a firm collision (the guard).
    pub fn firm_share(&self) -> f64 {
        self.firm as f64 / self.plates.max(1) as f64
    }

    /// Whether the bar holds: at least `MOTION_BAR_SHARE` of the plates not
    /// in a firm collision in the band.
    pub fn met(&self) -> bool {
        self.free > 0 && self.free_share() >= MOTION_BAR_SHARE
    }
}

/// The [`MotionBar`] of the last of `windows` with `firm` (per plate, in a
/// firm collision over that window); `None` without a window or without the
/// firm flags (the legacy contact rule logs no contact).
pub fn motion_bar(windows: &[MotionWindow], firm: &[bool]) -> Option<MotionBar> {
    let last = windows.last()?;
    if firm.is_empty() {
        return None;
    }
    let within = |v: f64, (lo, hi): (f64, f64)| (lo..=hi).contains(&v);
    let mut bar = MotionBar {
        plates: 0,
        firm: 0,
        free: 0,
        free_in_band: 0,
        all_in_band: 0,
        all_in_speed_band: 0,
    };
    for (p, &v) in last.realised_mm_yr.iter().enumerate() {
        if !last.owns_cells[p] {
            continue;
        }
        bar.plates += 1;
        let in_band = within(v, MOTION_BAND_MM_YR);
        bar.all_in_band += usize::from(in_band);
        bar.all_in_speed_band += usize::from(within(v, SPEED_BAND_MM_YR));
        if firm.get(p).copied().unwrap_or(false) {
            bar.firm += 1;
        } else {
            bar.free += 1;
            bar.free_in_band += usize::from(in_band);
        }
    }
    Some(bar)
}

/// One stall bar's window (DEC-P25-10): its plates, the speed-rule stalls,
/// and of them the firm collisions (`None` under the legacy contact rule,
/// which logs no contact, so every stall counts against the bar).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StallBar {
    /// History time at the end of the window, Myr.
    pub t_myr: f64,
    pub plates: usize,
    pub stalled: usize,
    pub firm: Option<usize>,
    /// The bar: stalls without a firm collision under this share.
    pub bar: f64,
}

impl StallBar {
    /// Stalls without a firm collision (every stall when firm is unknown).
    pub fn non_firm(&self) -> usize {
        self.stalled - self.firm.unwrap_or(0)
    }

    /// Share of the plates.
    pub fn share(&self, count: usize) -> f64 {
        count as f64 / self.plates.max(1) as f64
    }

    /// Whether the bar holds.
    pub fn met(&self) -> bool {
        self.share(self.non_firm()) < self.bar
    }
}

/// The two stall bars: the window ending nearest `STALL_BAR_AT_MYR` and the
/// last, from the stall split when the history logged one (proportional
/// rule) and from the speed windows otherwise.
pub fn stall_bars(windows: &[SpeedWindow], split: Option<&[StallSplit]>) -> Vec<StallBar> {
    let nearest = |times: &[f64]| {
        (0..times.len()).min_by(|&a, &b| {
            (times[a] - STALL_BAR_AT_MYR)
                .abs()
                .total_cmp(&(times[b] - STALL_BAR_AT_MYR).abs())
        })
    };
    let picks = |len: usize, early: Option<usize>| -> Vec<(usize, f64)> {
        let mut out = Vec::new();
        if let Some(k) = early {
            out.push((k, STALL_BAR_EARLY));
        }
        if len > 0 {
            out.push((len - 1, STALL_BAR_END));
        }
        out
    };
    match split {
        Some(rows) => {
            let times: Vec<f64> = rows.iter().map(|r| r.t_myr).collect();
            picks(rows.len(), nearest(&times))
                .into_iter()
                .map(|(k, bar)| StallBar {
                    t_myr: rows[k].t_myr,
                    plates: rows[k].plates,
                    stalled: rows[k].stalled,
                    firm: Some(rows[k].firm),
                    bar,
                })
                .collect()
        }
        None => {
            let times: Vec<f64> = windows.iter().map(|w| w.t_myr).collect();
            picks(windows.len(), nearest(&times))
                .into_iter()
                .map(|(k, bar)| StallBar {
                    t_myr: windows[k].t_myr,
                    plates: windows[k].plates,
                    stalled: windows[k].stalled,
                    firm: None,
                    bar,
                })
                .collect()
        }
    }
}

/// How two plates at a stall onset meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meeting {
    /// Closing, across the seam opposite the supercontinent's centre: pieces
    /// that dispersed from opposite sides meeting again across the wrap.
    Wrapped,
    /// Closing, the short way between them, not across that seam.
    Direct,
    /// Not closing along the line between them (one runs into the other's
    /// flank or a slower plate ahead).
    NotClosing,
}

/// How plate `a` meets plate `b` on the torus of `side` cells whose
/// supercontinent stood at `centre`: across the seam opposite the centre when
/// the shortest wrapped vector from a to b differs from the difference of
/// their offsets from the centre (each taken the short way) by a whole
/// period on some axis; closing when their relative velocity points along
/// that vector. `None` when either has no continental centroid.
pub fn meeting(centre: (f64, f64), a: &OnsetPlate, b: &OnsetPlate, side: f64) -> Option<Meeting> {
    let (pa, pb) = (a.centroid?, b.centroid?);
    let d = (wrap_offset(pa.0, pb.0, side), wrap_offset(pa.1, pb.1, side));
    let oa = (
        wrap_offset(centre.0, pa.0, side),
        wrap_offset(centre.1, pa.1, side),
    );
    let ob = (
        wrap_offset(centre.0, pb.0, side),
        wrap_offset(centre.1, pb.1, side),
    );
    let across =
        ((ob.0 - oa.0) - d.0).abs() > 0.5 * side || ((ob.1 - oa.1) - d.1).abs() > 0.5 * side;
    let closing = (a.velocity.0 - b.velocity.0) * d.0 + (a.velocity.1 - b.velocity.1) * d.1 > 0.0;
    Some(match (closing, across) {
        (true, true) => Meeting::Wrapped,
        (true, false) => Meeting::Direct,
        (false, _) => Meeting::NotClosing,
    })
}

/// Stall onsets of one phase of the history.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PhaseOnsets {
    pub count: usize,
    /// Stalled with a welded partner (no blocking cell of its own).
    pub welded: usize,
    /// Blocked onsets by `Meeting`: wrapped, direct, not closing, and with no
    /// centroid to classify.
    pub wrapped: usize,
    pub direct: usize,
    pub not_closing: usize,
    pub unclassified: usize,
    /// Onsets by distance of the contact (the plate's continental centroid
    /// when welded) from the supercontinent's centre, as a share of half the
    /// domain side, binned by `ONSET_DISTANCE_EDGES` (the last bin beyond the
    /// last edge).
    pub distance: [usize; 5],
    /// Onsets whose contact lies inside the planned playable window.
    pub in_window: usize,
}

/// Stall onsets by phase, position and time.
#[derive(Debug, Clone, PartialEq)]
pub struct OnsetPlaces {
    /// Dispersal, then convergence.
    pub phases: [PhaseOnsets; 2],
    /// Per `ONSET_BIN_MYR` bin from the start: its end time, onsets and
    /// wrapped meetings.
    pub by_time: Vec<(f64, usize, usize)>,
}

/// Where an onset happened: its contact, or the plate's centroid when welded.
pub fn onset_point(o: &StallOnset) -> Option<(f64, f64)> {
    o.contact.or(o.plate.centroid)
}

/// Whether time `t_myr` falls in convergence: from step `dispersal_steps`
/// on, of `steps` over `t_end_myr`.
pub fn converging(t_myr: f64, h: &WorldHistory) -> bool {
    let dt = h.t_end_myr / h.steps.max(1) as f64;
    (t_myr / dt).round() as usize >= h.dispersal_steps
}

/// [`OnsetPlaces`] of the history's onsets, with the planned playable window
/// of side `window_side` cells around `window_centre`.
pub fn onset_places(h: &WorldHistory, window_centre: (f64, f64), window_side: f64) -> OnsetPlaces {
    let side = h.n as f64;
    let centre = h.supercontinent_centre;
    let mut phases = [PhaseOnsets::default(); 2];
    let bins = (h.t_end_myr / ONSET_BIN_MYR).ceil().max(1.0) as usize;
    let mut by_time: Vec<(f64, usize, usize)> = (0..bins)
        .map(|k| ((k + 1) as f64 * ONSET_BIN_MYR, 0, 0))
        .collect();
    for o in &h.stall_onsets {
        let phase = &mut phases[usize::from(converging(o.t_myr, h))];
        let bin = &mut by_time[((o.t_myr / ONSET_BIN_MYR) as usize).min(bins - 1)];
        phase.count += 1;
        bin.1 += 1;
        match o.blocker.as_ref() {
            None => phase.welded += 1,
            Some(b) => match meeting(centre, &o.plate, b, side) {
                Some(Meeting::Wrapped) => {
                    phase.wrapped += 1;
                    bin.2 += 1;
                }
                Some(Meeting::Direct) => phase.direct += 1,
                Some(Meeting::NotClosing) => phase.not_closing += 1,
                None => phase.unclassified += 1,
            },
        }
        if let Some((x, z)) = onset_point(o) {
            let (dx, dz) = (
                wrap_offset(centre.0, x, side),
                wrap_offset(centre.1, z, side),
            );
            let share = (dx * dx + dz * dz).sqrt() / (0.5 * side);
            phase.distance[ONSET_DISTANCE_EDGES.partition_point(|&e| e <= share)] += 1;
            let half = 0.5 * window_side;
            let within = |c: f64, v: f64| (-half..half).contains(&wrap_offset(c, v, side));
            phase.in_window +=
                usize::from(within(window_centre.0, x) && within(window_centre.1, z));
        }
    }
    OnsetPlaces { phases, by_time }
}

/// How much continental crust the convergence (attractor) phase moved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConvergenceMove {
    /// History time convergence began, and the history's end, Myr.
    pub start_myr: f64,
    pub end_myr: f64,
    /// Continental plates owning cells in the last full window before
    /// convergence, and how many of them were not stalled (speed rule) in it.
    pub plates: usize,
    pub moving: usize,
    /// Mean distance travelled during convergence by the present continental
    /// crust (each plate's travel weighted by its present continental cells),
    /// km.
    pub mean_travel_km: f64,
    /// Shift of the centroid of the continental crust inside the planned
    /// window between the start of convergence and the present, km.
    pub window_shift_km: Option<f64>,
    /// Continental share of the planned window at the start and now.
    pub window_land: (f64, f64),
}

/// [`ConvergenceMove`] of the history (`None` when it never converged), with
/// the planned window of side `window_side` cells around `window_centre`.
pub fn convergence_move(
    h: &WorldHistory,
    window_centre: (f64, f64),
    window_side: f64,
) -> Option<ConvergenceMove> {
    let start = h.convergence_start.as_ref()?;
    let n = h.n;
    let side = n as f64;
    let km_per_cell = h.cell_m / 1000.0;
    let before = h
        .motion_windows
        .iter()
        .rev()
        .find(|w| w.t_myr <= start.t_myr + 1e-9);
    let (mut plates, mut moving) = (0, 0);
    if let Some(w) = before {
        for (p, &v) in w.realised_mm_yr.iter().enumerate() {
            if w.owns_cells[p] && h.plate_continental.get(p).copied().unwrap_or(false) {
                plates += 1;
                moving += usize::from(!is_stalled(v));
            }
        }
    }
    let mut cells = vec![0usize; h.plate_travel.len()];
    for (&id, &t) in h.plate_id.iter().zip(&h.crust_type) {
        if t == CONTINENTAL && usize::from(id) < cells.len() {
            cells[usize::from(id)] += 1;
        }
    }
    let (mut moved, mut weight) = (0.0, 0.0);
    for (p, &k) in cells.iter().enumerate() {
        let then = start.plate_travel.get(p).copied().unwrap_or(0.0);
        moved += k as f64 * (h.plate_travel[p] - then) * side * km_per_cell;
        weight += k as f64;
    }
    let (window, _) = window_cells(n, window_centre, window_side);
    let centroid = |land: &dyn Fn(usize) -> bool| {
        let (mut sx, mut sz, mut k, mut all) = (0.0, 0.0, 0usize, 0usize);
        for c in (0..n * n).filter(|&c| window[c]) {
            all += 1;
            if land(c) {
                sx += wrap_offset(window_centre.0, (c % n) as f64 + 0.5, side);
                sz += wrap_offset(window_centre.1, (c / n) as f64 + 0.5, side);
                k += 1;
            }
        }
        let share = k as f64 / all.max(1) as f64;
        ((k > 0).then(|| (sx / k as f64, sz / k as f64)), share)
    };
    let (c0, s0) = centroid(&|c| start.continental[c]);
    let (c1, s1) = centroid(&|c| h.crust_type[c] == CONTINENTAL);
    Some(ConvergenceMove {
        start_myr: start.t_myr,
        end_myr: h.t_end_myr,
        plates,
        moving,
        mean_travel_km: if weight > 0.0 { moved / weight } else { 0.0 },
        window_shift_km: c0
            .zip(c1)
            .map(|(a, b)| libm::hypot(a.0 - b.0, a.1 - b.1) * km_per_cell),
        window_land: (s0, s1),
    })
}

/// Upper edges of the far-seam rings, as a share of half the domain side: the
/// last ring (0.75-1) is the far seam, opposite the supercontinent's centre.
pub const SEAM_RING_EDGES: [f64; 4] = [0.25, 0.5, 0.75, 1.0];

/// The far-seam ring (0..=3) of domain point `at` around `centres` (the
/// dispersal centres; one under the legacy setting) on the `n`-cell torus:
/// its larger wrapped axis offset from the nearest centre over half the
/// side (square rings, so with one centre the four rings tile the torus and
/// the last one is the band along both seam lines opposite it; with several
/// the last ring is the ground farthest from every centre).
pub fn seam_ring(centres: &[(f64, f64)], at: (f64, f64), n: usize) -> usize {
    let side = n as f64;
    let d = centres
        .iter()
        .map(|centre| {
            wrap_offset(centre.0, at.0, side)
                .abs()
                .max(wrap_offset(centre.1, at.1, side).abs())
        })
        .fold(f64::INFINITY, f64::min)
        / (0.5 * side);
    SEAM_RING_EDGES
        .iter()
        .position(|&edge| d < edge)
        .unwrap_or(SEAM_RING_EDGES.len() - 1)
}

/// A plate as the history ends: rank, the wrapped centroid of its present
/// continental crust (`None` without any) and whether the speed rule calls it
/// stalled over the last window (`is_stalled`; false without a window).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EndPlate {
    pub rank: u8,
    pub centroid: Option<(f64, f64)>,
    pub stalled: bool,
}

/// Every plate that owns continental crust at the end of the history, by
/// rank. The centroid is the circular mean of its continental cells on each
/// axis, so a plate across the wrap is placed where its crust is.
pub fn end_plates(h: &WorldHistory) -> Vec<EndPlate> {
    let n = h.n;
    let side = n as f64;
    let tau = std::f64::consts::TAU;
    let plates = h
        .plate_id
        .iter()
        .map(|&p| usize::from(p) + 1)
        .max()
        .unwrap_or(0);
    // Per plate: cells and the sums of cos and sin of each axis angle.
    let mut sums = vec![(0usize, 0.0, 0.0, 0.0, 0.0); plates];
    for c in (0..n * n).filter(|&c| h.crust_type[c] == CONTINENTAL) {
        let (x, z) = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
        let s = &mut sums[usize::from(h.plate_id[c])];
        s.0 += 1;
        s.1 += libm::cos(tau * x / side);
        s.2 += libm::sin(tau * x / side);
        s.3 += libm::cos(tau * z / side);
        s.4 += libm::sin(tau * z / side);
    }
    let last = h.motion_windows.last();
    sums.iter()
        .enumerate()
        .filter(|(_, s)| s.0 > 0)
        .map(|(rank, s)| {
            let angle = |c: f64, si: f64| circular_mean(c, si, side);
            let stalled = last
                .and_then(|w| w.realised_mm_yr.get(rank))
                .is_some_and(|&v| is_stalled(v));
            EndPlate {
                rank: rank as u8,
                centroid: Some((angle(s.1, s.2), angle(s.3, s.4))),
                stalled,
            }
        })
        .collect()
}

/// The position on a circle of `side` whose angle is that of the summed unit
/// vectors (`cos_sum`, `sin_sum`) of a set of positions: their circular mean,
/// in [0, side).
pub fn circular_mean(cos_sum: f64, sin_sum: f64, side: f64) -> f64 {
    let tau = std::f64::consts::TAU;
    wrap_period(libm::atan2(sin_sum, cos_sum) / tau * side, side)
}

/// Where the land ends up against the far seam (DEC-P25-07): pile-up there
/// told apart from freezing there.
#[derive(Debug, Clone, PartialEq)]
pub struct FarSeam {
    /// Share of each ring's cells that is land above sea level, and of the
    /// whole domain.
    pub land: [f64; 4],
    pub land_mean: f64,
    /// The same for continental crust.
    pub crust: [f64; 4],
    pub crust_mean: f64,
    /// Plates owning continental crust at the end, and of them the ones whose
    /// continental centroid lies in the far-seam ring, moving and stalled by
    /// the speed rule over the last window.
    pub plates: usize,
    pub far_moving: usize,
    pub far_stalled: usize,
    /// All the plates stalled at the end, wherever they are.
    pub stalled: usize,
}

impl FarSeam {
    /// The far-seam ring's land share over the domain's (0 without land).
    pub fn land_pileup(&self) -> f64 {
        ratio(self.land[3], self.land_mean)
    }

    /// The far-seam ring's continental-crust share over the domain's.
    pub fn crust_pileup(&self) -> f64 {
        ratio(self.crust[3], self.crust_mean)
    }
}

fn ratio(a: f64, b: f64) -> f64 {
    if b > 0.0 { a / b } else { 0.0 }
}

/// The share of each far-seam ring's cells that `mask` holds, around
/// `centres` on the `n`-cell torus, and its share of the whole domain.
pub fn ring_shares(mask: &[bool], n: usize, centres: &[(f64, f64)]) -> ([f64; 4], f64) {
    let (mut cells, mut set) = ([0usize; 4], [0usize; 4]);
    for (c, &on) in mask.iter().enumerate().take(n * n) {
        let k = seam_ring(centres, ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5), n);
        cells[k] += 1;
        set[k] += usize::from(on);
    }
    (
        std::array::from_fn(|k| ratio(set[k] as f64, cells[k] as f64)),
        ratio(set.iter().sum::<usize>() as f64, (n * n) as f64),
    )
}

/// [`FarSeam`] of the history, with `sea_land` its land above sea level on
/// the coarse domain grid.
pub fn far_seam(h: &WorldHistory, sea_land: &[bool]) -> FarSeam {
    let n = h.n;
    let centres = &h.dispersal_centres[..];
    let (land, land_mean) = ring_shares(sea_land, n, centres);
    let (crust, crust_mean) = ring_shares(&continental_land(h), n, centres);
    let ends = end_plates(h);
    let far = |p: &&EndPlate| p.centroid.is_some_and(|at| seam_ring(centres, at, n) == 3);
    FarSeam {
        land,
        land_mean,
        crust,
        crust_mean,
        plates: ends.len(),
        far_moving: ends.iter().filter(far).filter(|p| !p.stalled).count(),
        far_stalled: ends.iter().filter(far).filter(|p| p.stalled).count(),
        stalled: ends.iter().filter(|p| p.stalled).count(),
    }
}

/// Heights above which the plateau line counts land, metres.
pub const PLATEAU_HEIGHTS_M: [f64; 3] = [1000.0, 2000.0, 3000.0];

/// How much of a world's land stands high, and how thick its continental
/// crust is (plan 02.6-03: overlap thickening turned piled continents into
/// plateaus). On the whole wrapped domain, from the coarse structural
/// elevation (`stages::broad::domain_structural_elevation_m`) and the
/// history's present crust thickness.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plateau {
    /// Share of the domain whose structural elevation is above 0 m.
    pub land_share: f64,
    /// Share of that land above each of `PLATEAU_HEIGHTS_M`.
    pub above: [f64; 3],
    /// Continental crust thickness, km: median, 90th percentile and largest
    /// (0 without continental crust).
    pub thickness_km: (f64, f64, f64),
}

impl Plateau {
    /// The plateau measure of `elevation_m` (n x n) and the history's crust.
    pub fn of(h: &WorldHistory, elevation_m: &[f64]) -> Plateau {
        let land: Vec<f64> = elevation_m.iter().copied().filter(|&e| e > 0.0).collect();
        let above = PLATEAU_HEIGHTS_M.map(|edge| {
            ratio(
                land.iter().filter(|&&e| e > edge).count() as f64,
                land.len() as f64,
            )
        });
        let mut thick: Vec<f64> = h
            .crust_type
            .iter()
            .zip(&h.thickness)
            .filter(|&(&t, _)| t == CONTINENTAL)
            .map(|(_, &m)| m / 1000.0)
            .collect();
        let max = thick.iter().copied().fold(0.0, f64::max);
        Plateau {
            land_share: ratio(land.len() as f64, elevation_m.len() as f64),
            above,
            thickness_km: (quantile(&mut thick, 0.5), quantile(&mut thick, 0.9), max),
        }
    }
}

/// How far continental plates travel after their first contact (plan
/// 02.6-04).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AfterContactStats {
    pub plates: usize,
    /// Travel from first contact to stall (or the present), km: median, 90th
    /// percentile and largest; the median time, Myr; the share that stalled.
    pub travel_km: (f64, f64, f64),
    pub time_myr: f64,
    pub stalled_share: f64,
    /// Median time of the first contact, Myr.
    pub first_t_myr: f64,
    /// Median over plates of the mean contact share and room while in
    /// contact.
    pub share: f64,
    pub room: f64,
    /// Median travel, km, of the plates below and above the median
    /// continental area at first contact, and below and above the median
    /// contact share.
    pub by_size_km: (f64, f64),
    pub by_share_km: (f64, f64),
    /// Median contact factor in each 10 Myr window after first contact
    /// (`AFTER_CONTACT_WINDOW_MYR`), with the plates that reach it.
    pub factor_windows: Vec<(f64, usize)>,
    /// Plates that travelled more than `TAIL_KM` (plan 02.6-05's tail).
    pub over_tail: usize,
    /// The `TAIL_LIST` longest travels: travel km, weld-group area km2 and
    /// continental area km2 at the start, mean contact length km.
    pub longest: Vec<(f64, f64, f64, f64)>,
    /// Median weld-group area at the start, km2, and median of the mean
    /// contact length while in contact, km.
    pub area_km2: f64,
    pub length_km: f64,
}

/// The travel past which a collision counts in the tail, km (plan 02.6-05:
/// the largest one or two collisions of a world may run to 1,000 km or more).
pub const TAIL_KM: f64 = 1000.0;
/// How many of the longest travels the tail lists.
pub const TAIL_LIST: usize = 3;

impl AfterContactStats {
    pub fn of(plates: &[AfterContact]) -> AfterContactStats {
        if plates.is_empty() {
            return AfterContactStats::default();
        }
        let col = |f: &dyn Fn(&AfterContact) -> f64| -> Vec<f64> { plates.iter().map(f).collect() };
        let mut travel = col(&|p| p.travel_km);
        let max = travel.iter().copied().fold(0.0, f64::max);
        let split = |key: &dyn Fn(&AfterContact) -> f64| {
            let mid = median(&mut col(key));
            let mut low: Vec<f64> = plates
                .iter()
                .filter(|p| key(p) <= mid)
                .map(|p| p.travel_km)
                .collect();
            let mut high: Vec<f64> = plates
                .iter()
                .filter(|p| key(p) > mid)
                .map(|p| p.travel_km)
                .collect();
            (median(&mut low), median(&mut high))
        };
        let longest = plates
            .iter()
            .map(|p| p.factor_windows.len())
            .max()
            .unwrap_or(0);
        AfterContactStats {
            plates: plates.len(),
            travel_km: (median(&mut travel.clone()), quantile(&mut travel, 0.9), max),
            time_myr: median(&mut col(&|p| p.time_myr)),
            stalled_share: ratio(
                plates.iter().filter(|p| p.stalled).count() as f64,
                plates.len() as f64,
            ),
            first_t_myr: median(&mut col(&|p| p.first_t_myr)),
            share: median(&mut col(&|p| p.mean_share)),
            room: median(&mut col(&|p| p.mean_room)),
            by_size_km: split(&|p| p.continental_km2),
            by_share_km: split(&|p| p.mean_share),
            factor_windows: (0..longest)
                .map(|k| {
                    let mut f: Vec<f64> = plates
                        .iter()
                        .filter_map(|p| p.factor_windows.get(k).copied())
                        .collect();
                    let count = f.len();
                    (median(&mut f), count)
                })
                .collect(),
            over_tail: plates.iter().filter(|p| p.travel_km > TAIL_KM).count(),
            longest: {
                let mut by: Vec<&AfterContact> = plates.iter().collect();
                by.sort_by(|a, b| b.travel_km.total_cmp(&a.travel_km));
                by.iter()
                    .take(TAIL_LIST)
                    .map(|p| (p.travel_km, p.area_km2, p.continental_km2, p.mean_length_km))
                    .collect()
            },
            area_km2: median(&mut col(&|p| p.area_km2)),
            length_km: median(&mut col(&|p| p.mean_length_km)),
        }
    }
}

/// Where the overlap thickening landed (plan 02.6-04).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Placement {
    /// Share of the placed volume within `NEAR_CONTACT_KM` of the consumed
    /// cell, and the distance's volume-weighted median, 90th percentile and
    /// largest, km.
    pub near_share: f64,
    pub distance_km: (f64, f64, f64),
    /// Share of the placed volume the present cells still hold.
    pub present_share: f64,
    /// Of the placed volume: the share on present coast cells facing open
    /// sea (land above sea, nearest other continent at least `OPEN_SEA_KM`
    /// away), and on land within `OPEN_COAST_BAND_KM` of such a coast.
    pub open_coast_share: f64,
    pub open_band_share: f64,
    /// Open-sea coast cells: how many, the share above 3,000 m, and of the
    /// placed volume on those high ones the share that came from beyond
    /// `NEAR_CONTACT_KM`; the same for the land within `OPEN_COAST_BAND_KM`.
    pub open_coast_cells: usize,
    pub open_coast_high: f64,
    pub open_coast_high_far: f64,
    pub open_band_high: f64,
    pub open_band_high_far: f64,
    /// Share of all present land above 3,000 m whose placed volume came from
    /// beyond `NEAR_CONTACT_KM` (volume-weighted).
    pub high_far: f64,
}

/// Width of the band inland of an open-sea coast the placement line also
/// measures, km.
pub const OPEN_COAST_BAND_KM: f64 = 100.0;
/// The height the placement line calls high, m (the plateau line's top).
pub const HIGH_M: f64 = 3000.0;

/// The coast cells of `land`'s continents (on the `m` x `m` torus of
/// `cell_km` cells) whose nearest other continent is at least `OPEN_SEA_KM`
/// away across the water (as `open_coast`; every coast with one continent).
pub fn open_coast_cells(land: &[bool], m: usize, cell_km: f64) -> Vec<bool> {
    let found = continents(land, m, cell_km);
    let count = found.area_km2.len() as u32;
    let mut open = vec![false; m * m];
    for (c, is_open) in open.iter_mut().enumerate() {
        *is_open =
            found.id[c] != u32::MAX && crate::torus::neighbours4(c, m).iter().any(|&o| !land[o]);
    }
    if count < 2 {
        return open;
    }
    for k in 0..count {
        let others: Vec<bool> = found
            .id
            .iter()
            .map(|&id| id != u32::MAX && id != k)
            .collect();
        let dist = distance_transform(&others, m);
        for c in 0..m * m {
            if open[c] && found.id[c] == k {
                open[c] = (dist[c] - 1.0).max(0.0) * cell_km >= OPEN_SEA_KM;
            }
        }
    }
    open
}

impl Placement {
    /// The placement measure of `d` on the `n`-cell domain of `cell_km`
    /// cells, with `elevation_m` the coarse structural elevation.
    pub fn of(d: &ContactDiag, n: usize, cell_km: f64, elevation_m: &[f64]) -> Placement {
        let total: f64 = d.placement.iter().sum();
        if total <= 0.0 {
            return Placement::default();
        }
        let near_bins = NEAR_CONTACT_KM / cell_km;
        let near: f64 = d
            .placement
            .iter()
            .enumerate()
            .filter(|&(k, _)| (k as f64) <= near_bins)
            .map(|(_, v)| v)
            .sum();
        let at = |q: f64| {
            let mut run = 0.0;
            for (k, v) in d.placement.iter().enumerate() {
                run += v;
                if run >= q * total {
                    return (k as f64 + 0.5) * cell_km;
                }
            }
            d.placement.len() as f64 * cell_km
        };
        let last = d.placement.iter().rposition(|&v| v > 0.0).unwrap_or(0);
        let land: Vec<bool> = elevation_m.iter().map(|&e| e > 0.0).collect();
        let coast = open_coast_cells(&land, n, cell_km);
        let to_coast = distance_transform(&coast, n);
        let band: Vec<bool> = (0..n * n)
            .map(|c| land[c] && to_coast[c] * cell_km <= OPEN_COAST_BAND_KM)
            .collect();
        let placed = |c: usize| d.placed_near_m[c] + d.placed_far_m[c];
        let sum = |inside: &dyn Fn(usize) -> bool, f: &dyn Fn(usize) -> f64| -> f64 {
            (0..n * n).filter(|&c| inside(c)).map(f).sum()
        };
        let high = |c: usize| elevation_m[c] > HIGH_M;
        let far_share = |inside: &dyn Fn(usize) -> bool| {
            ratio(sum(inside, &|c| d.placed_far_m[c]), sum(inside, &placed))
        };
        let count =
            |inside: &dyn Fn(usize) -> bool| (0..n * n).filter(|&c| inside(c)).count() as f64;
        Placement {
            near_share: near / total,
            distance_km: (at(0.5), at(0.9), (last as f64 + 0.5) * cell_km),
            present_share: sum(&|_| true, &placed) / total,
            open_coast_share: sum(&|c| coast[c], &placed) / total,
            open_band_share: sum(&|c| band[c], &placed) / total,
            open_coast_cells: count(&|c| coast[c]) as usize,
            open_coast_high: ratio(count(&|c| coast[c] && high(c)), count(&|c| coast[c])),
            open_coast_high_far: far_share(&|c| coast[c] && high(c)),
            open_band_high: ratio(count(&|c| band[c] && high(c)), count(&|c| band[c])),
            open_band_high_far: far_share(&|c| band[c] && high(c)),
            high_far: far_share(&|c| land[c] && high(c)),
        }
    }
}

/// Plan 02.6-04's contact diagnoses of a proportional world, with plan
/// 02.6-05's firm contact by share or length, stall split and coast belts.
#[derive(Debug, Clone, PartialEq)]
pub struct ContactReport {
    pub after_contact: AfterContactStats,
    pub after_firm_contact: AfterContactStats,
    pub after_firm_length: AfterContactStats,
    pub placement: Placement,
    pub stall_split: Vec<StallSplit>,
    pub coast_belts: CoastBelts,
    pub consumption: Consumption,
    /// Plan 02.6-06's welds, in order.
    pub welds: Vec<Weld>,
}

/// Who consumed the crust (plan 02.6-05): the plates under whose continents
/// overlaps consumed it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Consumption {
    /// Crust consumed under any continent, km2, and how many plates took it.
    pub total_km2: f64,
    pub plates: usize,
    /// The `CONSUMER_LIST` largest consumers.
    pub top: Vec<Consumer>,
    /// Share of the total under the `CONSUMER_LIST` largest; under weld
    /// groups larger than `drive_km2` at their first consumption; under
    /// plates whose continent was under `MICRO_KM2` then.
    pub top_share: f64,
    pub large_group_share: f64,
    pub small_continent_share: f64,
    pub drive_km2: f64,
}

/// How many of the largest consumers the consumption line lists.
pub const CONSUMER_LIST: usize = 5;

impl Consumption {
    /// The consumption of `d`, with groups above `drive_km2` counted as
    /// large (0: none).
    pub fn of(d: &ContactDiag, drive_km2: f64) -> Consumption {
        let total: f64 = d.consumers.iter().map(|c| c.consumed_km2).sum();
        let mut top: Vec<Consumer> = d.consumers.clone();
        top.sort_by(|a, b| b.consumed_km2.total_cmp(&a.consumed_km2));
        top.truncate(CONSUMER_LIST);
        let part = |f: &dyn Fn(&Consumer) -> bool| {
            ratio(
                d.consumers
                    .iter()
                    .filter(|c| f(c))
                    .map(|c| c.consumed_km2)
                    .sum(),
                total,
            )
        };
        Consumption {
            total_km2: total,
            plates: d.consumers.len(),
            top_share: ratio(top.iter().map(|c| c.consumed_km2).sum(), total),
            top,
            large_group_share: part(&|c| drive_km2 > 0.0 && c.area_km2 > drive_km2),
            small_continent_share: part(&|c| c.continental_km2 < MICRO_KM2),
            drive_km2,
        }
    }
}

/// Overlap thickening, m, from which a present land cell counts as belt
/// (plan 02.6-05's coast belts): about 1.6 km of Airy uplift.
pub const BELT_PLACED_M: f64 = 10_000.0;
/// Belt cells a consumed plate must have placed most of before the coast
/// belts list it as a belt of its own.
pub const BELT_MIN_CELLS: usize = 10;
/// Continental area at first loss under which a consumed plate counts as a
/// microcontinent, km2: about 500 km across, the middle of
/// VISION-REGISTER V28.009's mid-size islands (100-1,000 km across). Most
/// continental plates of these worlds hold well under 1,000,000 km2, so the
/// top of V28.009's range would call nearly every plate one.
pub const MICRO_KM2: f64 = 250_000.0;
/// The larger stranded-terrane threshold the weld estimate also gives, km2
/// (about 1,000 km across, the top of V28.009's range).
pub const TERRANE_LARGE_KM2: f64 = 1_000_000.0;
/// A consumed plate is mostly consumed when it lost at least this share of
/// its continental area at its first loss.
pub const MOSTLY_CONSUMED: f64 = 0.75;
/// Distance from a present suture within which a coast-belt cell counts as
/// still having both sides, km: twice the stiff radius.
pub const SUTURE_NEAR_KM: f64 = 200.0;
/// A consumed plate is fully consumed when it ends with less than this share
/// of its continental area at its first loss.
pub const FULLY_CONSUMED_LEFT: f64 = 0.1;

/// The belts on coasts facing open sea and what was on the other side of
/// them (plan 02.6-05).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CoastBelts {
    /// Present land cells within `OPEN_COAST_BAND_KM` of an open-sea coast
    /// with at least `BELT_PLACED_M` of overlap thickening, and their placed
    /// volume, km3.
    pub cells: usize,
    pub km3: f64,
    /// Every consumed plate that placed most of at least `BELT_MIN_CELLS` of
    /// them: its belt's cells and placed volume (km3), the plate, and the
    /// distance from the belt to the nearest present continental crust of
    /// that plate, km (`None` when none is left).
    pub belts: Vec<(usize, f64, Partner, Option<f64>)>,
    /// Shares of the coast-belt volume whose dominant source was fully
    /// consumed; a microcontinent (under `MICRO_KM2` at first loss); a rift
    /// sliver; with no recorded source.
    pub fully_consumed_share: f64,
    /// ... that lost at least `MOSTLY_CONSUMED` of its area at first loss.
    pub mostly_share: f64,
    pub micro_share: f64,
    pub sliver_share: f64,
    pub unattributed_share: f64,
    /// Share of the coast-belt volume within `SUTURE_NEAR_KM` of a present
    /// suture (continental crust of two plates side by side): the belt still
    /// has both sides; the rest faces where its other side was.
    pub paired_share: f64,
    /// Share of the coast-belt volume on the dominant source's own crust.
    pub own_share: f64,
    /// Over the whole world: consumed plates, the fully consumed among them,
    /// and of those the ones under `MICRO_KM2` and under
    /// `TERRANE_LARGE_KM2` at first loss, with the crust they lost, km2.
    pub partners: usize,
    pub fully: usize,
    pub weld_micro: (usize, f64),
    pub weld_large: (usize, f64),
    /// A weld at the first contact instead: every consumed plate under
    /// `MICRO_KM2` (and under `TERRANE_LARGE_KM2`) at first loss, fully
    /// consumed or not, with the crust it lost, km2, and its share of the
    /// coast-belt volume.
    pub weld_first_micro: (usize, f64, f64),
    pub weld_first_large: (usize, f64, f64),
    /// The domain's area, km2, and its present land (structural elevation
    /// above 0 m), km2.
    pub domain_km2: f64,
    pub land_km2: f64,
    /// Of the coast-belt volume, the share whose source is fully consumed
    /// and under `MICRO_KM2`, and under `TERRANE_LARGE_KM2`.
    pub weld_micro_belt_share: f64,
    pub weld_large_belt_share: f64,
}

impl CoastBelts {
    /// The coast belts of `d` on the `n`-cell domain of `cell_km` cells, with
    /// `elevation_m` the coarse structural elevation.
    pub fn of(h: &WorldHistory, d: &ContactDiag, cell_km: f64, elevation_m: &[f64]) -> CoastBelts {
        let n = h.n;
        let cell_km2 = cell_km * cell_km;
        let land: Vec<bool> = elevation_m.iter().map(|&e| e > 0.0).collect();
        let coast = open_coast_cells(&land, n, cell_km);
        let to_coast = distance_transform(&coast, n);
        let placed = |c: usize| d.placed_near_m[c] + d.placed_far_m[c];
        let belt: Vec<usize> = (0..n * n)
            .filter(|&c| {
                land[c] && to_coast[c] * cell_km <= OPEN_COAST_BAND_KM && placed(c) >= BELT_PLACED_M
            })
            .collect();
        let km3 = |m: f64| m / 1000.0 * cell_km2;
        let suture: Vec<bool> = (0..n * n)
            .map(|c| {
                h.crust_type[c] == CONTINENTAL
                    && crate::torus::neighbours4(c, n)
                        .iter()
                        .any(|&o| h.crust_type[o] == CONTINENTAL && h.plate_id[o] != h.plate_id[c])
            })
            .collect();
        let to_suture = distance_transform(&suture, n);
        let partner = |rank: u16| d.partners.iter().find(|p| u16::from(p.rank) == rank);
        let fully = |p: &Partner| p.end_km2 < FULLY_CONSUMED_LEFT * p.first_km2;
        let mut by: std::collections::BTreeMap<u16, (usize, f64)> = Default::default();
        let total: f64 = belt.iter().map(|&c| placed(c)).sum();
        for &c in &belt {
            let e = by.entry(d.placed_src[c]).or_default();
            e.0 += 1;
            e.1 += placed(c);
        }
        let share = |f: &dyn Fn(Option<&Partner>, u16) -> bool| {
            ratio(
                by.iter()
                    .filter(|&(&src, _)| f(partner(src), src))
                    .map(|(_, v)| v.1)
                    .sum(),
                total,
            )
        };
        let remnant = |rank: u8, src: u16| -> Option<f64> {
            let mask: Vec<bool> = (0..n * n)
                .map(|c| h.plate_id[c] == rank && h.crust_type[c] == CONTINENTAL)
                .collect();
            if !mask.iter().any(|&m| m) {
                return None;
            }
            let dist = distance_transform(&mask, n);
            belt.iter()
                .filter(|&&c| d.placed_src[c] == src)
                .map(|&c| dist[c] * cell_km)
                .min_by(f64::total_cmp)
        };
        let mut belts: Vec<(usize, f64, Partner, Option<f64>)> = by
            .iter()
            .filter(|&(&src, v)| src != NO_SOURCE && v.0 >= BELT_MIN_CELLS)
            .filter_map(|(&src, v)| partner(src).map(|p| (v.0, km3(v.1), *p, remnant(p.rank, src))))
            .collect();
        belts.sort_by(|a, b| b.1.total_cmp(&a.1));
        let weld = |max: f64| {
            let set: Vec<&Partner> = d
                .partners
                .iter()
                .filter(|p| fully(p) && p.first_km2 < max)
                .collect();
            (set.len(), set.iter().map(|p| p.lost_km2).sum::<f64>())
        };
        let weld_first = |max: f64| {
            let set: Vec<&Partner> = d.partners.iter().filter(|p| p.first_km2 < max).collect();
            (
                set.len(),
                set.iter().map(|p| p.lost_km2).sum::<f64>(),
                share(&|p, _| p.is_some_and(|p| p.first_km2 < max)),
            )
        };
        CoastBelts {
            cells: belt.len(),
            km3: km3(total),
            belts,
            fully_consumed_share: share(&|p, _| p.is_some_and(fully)),
            mostly_share: share(&|p, _| {
                p.is_some_and(|p| p.lost_km2 >= MOSTLY_CONSUMED * p.first_km2)
            }),
            micro_share: share(&|p, _| p.is_some_and(|p| p.first_km2 < MICRO_KM2)),
            sliver_share: share(&|p, _| p.is_some_and(|p| p.rift_child)),
            unattributed_share: share(&|p, src| src == NO_SOURCE || p.is_none()),
            paired_share: ratio(
                belt.iter()
                    .filter(|&&c| to_suture[c] * cell_km <= SUTURE_NEAR_KM)
                    .map(|&c| placed(c))
                    .sum(),
                total,
            ),
            own_share: ratio(
                belt.iter()
                    .filter(|&&c| u16::from(h.plate_id[c]) == d.placed_src[c])
                    .map(|&c| placed(c))
                    .sum(),
                total,
            ),
            partners: d.partners.len(),
            fully: d.partners.iter().filter(|p| fully(p)).count(),
            weld_micro: weld(MICRO_KM2),
            weld_large: weld(TERRANE_LARGE_KM2),
            weld_first_micro: weld_first(MICRO_KM2),
            weld_first_large: weld_first(TERRANE_LARGE_KM2),
            domain_km2: (n * n) as f64 * cell_km2,
            land_km2: land.iter().filter(|&&l| l).count() as f64 * cell_km2,
            weld_micro_belt_share: share(&|p, _| {
                p.is_some_and(|p| fully(p) && p.first_km2 < MICRO_KM2)
            }),
            weld_large_belt_share: share(&|p, _| {
                p.is_some_and(|p| fully(p) && p.first_km2 < TERRANE_LARGE_KM2)
            }),
        }
    }
}

/// Present plate-boundary length by the relative motion across it (plan
/// 02.6-07), km, in the order converging, diverging, sliding, still
/// (`late::PairClass`), over the whole domain, the playable square, each
/// quarter of the playable square and each quarter of the domain (split at
/// the playable square's centre lines and the lines opposite them, so each
/// domain quarter holds one quarter of the square; `late::quarter`, 0
/// north-west, 1 north-east, 2 south-west, 3 south-east). An edge counts
/// where the cell on its west or north side stands.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PairMix {
    pub domain: [f64; 4],
    pub playable: [f64; 4],
    pub playable_quarters: [[f64; 4]; 4],
    pub domain_quarters: [[f64; 4]; 4],
}

impl PairMix {
    /// The mix of `h.present_pairs` in `frame`, edges of `cell_km`.
    pub fn of(h: &WorldHistory, frame: &Frame, cell_km: f64) -> PairMix {
        let n = h.n;
        let side = n as f64;
        let centre = frame.playable_centre(n);
        let mut mix = PairMix::default();
        if h.present_pairs.len() != n * n {
            return mix;
        }
        for (c, &code) in h.present_pairs.iter().enumerate() {
            if code == 0 {
                continue;
            }
            let (x, z) = (c % n, c / n);
            let at = (x as f64 + 0.5, z as f64 + 0.5);
            let q = quarter(centre, at, side);
            let inside = (x + n - frame.offset.0) % n < frame.side
                && (z + n - frame.offset.1) % n < frame.side;
            for edge in [code & 0xf, code >> 4] {
                let Some(class) = PairClass::from_code(edge) else {
                    continue;
                };
                let k = class as usize - 1;
                mix.domain[k] += cell_km;
                mix.domain_quarters[q][k] += cell_km;
                if inside {
                    mix.playable[k] += cell_km;
                    mix.playable_quarters[q][k] += cell_km;
                }
            }
        }
        mix
    }

    /// Each class's share of `lengths` (all four classes together).
    pub fn shares(lengths: &[f64; 4]) -> [f64; 4] {
        let total: f64 = lengths.iter().sum();
        lengths.map(|l| ratio(l, total))
    }
}

/// Belts still active at the present against relict ones (plan 02.6-07): a
/// belt cell is present continental crust with at least `BELT_PLACED_M` of
/// overlap thickening; it is active when the pair of its plate and the plate
/// whose consumed crust placed most of its thickening (`placed_src`) still
/// consumed crust between them in the last `RECENT_MOTION_MYR` window
/// (`ContactDiag::active_pairs`), relict otherwise. Cells and placed volume,
/// km3, over the whole domain and the playable square.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ActiveBelts {
    pub cells: usize,
    pub km3: f64,
    pub active_cells: usize,
    pub active_km3: f64,
    pub playable_km3: f64,
    pub playable_active_km3: f64,
    /// Active pairs at the present.
    pub pairs: usize,
}

impl ActiveBelts {
    pub fn of(h: &WorldHistory, d: &ContactDiag, frame: &Frame, cell_km: f64) -> ActiveBelts {
        let n = h.n;
        let cell_km2 = cell_km * cell_km;
        let mut out = ActiveBelts {
            pairs: d.active_pairs.len(),
            ..ActiveBelts::default()
        };
        for c in 0..n * n {
            if h.crust_type[c] != CONTINENTAL {
                continue;
            }
            let placed = d.placed_near_m[c] + d.placed_far_m[c];
            if placed < BELT_PLACED_M {
                continue;
            }
            let km3 = placed / 1000.0 * cell_km2;
            let (own, src) = (u16::from(h.plate_id[c]), d.placed_src[c]);
            let active = src != NO_SOURCE
                && d.active_pairs
                    .binary_search(&(own.min(src), own.max(src)))
                    .is_ok();
            let (x, z) = (c % n, c / n);
            let inside = (x + n - frame.offset.0) % n < frame.side
                && (z + n - frame.offset.1) % n < frame.side;
            out.cells += 1;
            out.km3 += km3;
            if inside {
                out.playable_km3 += km3;
            }
            if active {
                out.active_cells += 1;
                out.active_km3 += km3;
                if inside {
                    out.playable_active_km3 += km3;
                }
            }
        }
        out
    }
}

/// The room-to-breathe numbers of one world.
#[derive(Debug, Clone, PartialEq)]
pub struct BreatheReport {
    /// Coarse cell size, km.
    pub cell_km: f64,
    /// Over the whole wrapped domain and over the playable square.
    pub domain: Landscape,
    pub playable: Landscape,
    /// Land spread over the playable square, and over the planned window
    /// (the planned centre, the same side).
    pub spread_playable: LandSpread,
    pub spread_planned: LandSpread,
    pub windows: Vec<SpeedWindow>,
    pub speeds: Option<PlateSpeeds>,
    /// The motion bar over the plates not in a firm collision, with its
    /// guard (DEC-P25-13); `None` under the legacy contact rule.
    pub motion: Option<MotionBar>,
    pub onsets: OnsetPlaces,
    pub convergence: Option<ConvergenceMove>,
    /// The `history` rules the history ran under, and the continental crust
    /// its overlaps consumed with the thickening that became of it.
    pub history: HistoryParams,
    pub overlap: OverlapBudget,
    /// High land and crust thickness on the whole domain.
    pub plateau: Plateau,
    /// Land and crust against the far seam, and the plates that end there.
    pub far_seam: FarSeam,
    /// Land above sea level by the same measures as `domain` and `playable`
    /// (DEC-P25-07: for the cut a continent is land above sea level).
    pub sea_domain: Landscape,
    pub sea_playable: Landscape,
    /// Plan 02.6-04's contact diagnoses; `None` under the legacy rule.
    pub contact: Option<ContactReport>,
    /// Plan 02.6-07: the present pair mix, the active belts (`None` under
    /// the legacy rule) and the late reorganisation's draw.
    pub pair_mix: PairMix,
    pub active_belts: Option<ActiveBelts>,
    pub late: Option<LateDiag>,
}

/// Where the playable square and the planned window sit, in domain coarse
/// cells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Domain cell of the playable square's north-west cell.
    pub offset: (usize, usize),
    /// Its side, cells.
    pub side: usize,
    /// The planned window's centre (`planned_centre`).
    pub planned: (f64, f64),
}

impl Frame {
    /// The frame of a world keyed by `salt` whose playable square starts at
    /// `offset` and has `side` cells, on an `n`-cell domain.
    pub fn new(salt: u64, n: usize, offset: (usize, usize), side: usize) -> Frame {
        Frame {
            offset,
            side,
            planned: planned_centre(salt, n),
        }
    }

    /// The playable square's centre on the `n`-cell domain.
    pub fn playable_centre(&self, n: usize) -> (f64, f64) {
        let half = 0.5 * self.side as f64;
        let side = n as f64;
        (
            wrap_period(self.offset.0 as f64 + half, side),
            wrap_period(self.offset.1 as f64 + half, side),
        )
    }
}

/// The playable square's land after the cut (plan 02.6-08): land above sea
/// level on the coarse cells, with the crop's border taper applied as the
/// broad pass applies it (pulled toward the abyss), measured as the
/// room-to-breathe bars measure the square.
#[derive(Debug, Clone, PartialEq)]
pub struct AfterCut {
    pub landscape: Landscape,
    pub spread: LandSpread,
    /// Share of the square that stays land.
    pub land_share: f64,
    /// Plans 02.6-10 and 02.6-11's not-fused measure on the same land.
    pub fusing: Fusing,
}

/// "Not fused" (plan 02.6-10, DEC-P25-15): land bridges narrower than this
/// are cut, km.
pub const NECK_KM: f64 = 50.0;
/// Water narrower than this does not separate landmasses, km (plan 02.6-11,
/// DEC-P25-16): the measure first fills it ([`close_water`]), so pieces a
/// strait of 1-10 coarse cells apart read as one mass.
pub const SEPARATING_KM: f64 = 50.0;
/// The outlier flag (plan 02.6-11, DEC-P25-16: a reported number, not a bar
/// or gate) needs the largest landmass, narrow water filled, to hold at
/// least this share of the land.
///
/// The three thresholds are calibrated on all 54 of the user's verdicts so
/// far, at the 4.8 km cells: the 18 survey worlds 7001-7018 (DEC-P25-15:
/// 7007, 7009 and 7011-7014 not approved), the 24 baseline worlds 7101-7112
/// and 7201-7212 (all approved) and option (a) on 7101-7112 (7110 and 7111
/// not approved; DEC-P25-16). Each threshold sits in the middle of the gap
/// between the groups on its measure: every not-approved survey world holds
/// at least 86 % once narrow water is filled (7009) and the approved
/// world nearest under it with a gap under the gap threshold holds 77 %
/// (option (a) 7112); necks hold at most 40 points on an approved world
/// (baseline 7110) and 44 and 46 on 7011 and 7014, the two not-approved
/// worlds only the necks mark; approved worlds of at least 82 % have sea-gap
/// medians of at least 185 km (7010) and the not-approved 7012 has 111. This
/// flags all 6 not-approved survey worlds and no approved world: 52 of 54.
/// The two misses are option (a)'s 7110 and 7111, disliked as overbuilt, not
/// fused (largest 60 % and 80 %, gaps 78 and 684 km).
pub const OUTLIER_LARGEST_SHARE: f64 = 0.82;
/// ... and either its necks to hold more than this many points of its share
/// (largest share less the largest piece's share after the necks are cut)
pub const OUTLIER_NECK_POINTS: f64 = 42.0;
/// ... or the median of each continent's smallest sea gap to be under this,
/// km (no gap, one continent, reads as 0).
pub const OUTLIER_GAP_KM: f64 = 150.0;

/// How fused the land of a square is (plans 02.6-10 and 02.6-11): one
/// sprawling mass with thin cracks for seas, or separate pieces with water
/// between them. Every measure but `raw_largest_share` reads the land with
/// water narrower than `SEPARATING_KM` filled.
#[derive(Debug, Clone, PartialEq)]
pub struct Fusing {
    /// The largest continent's share of all land as it stands (as
    /// `Landscape`, plan 02.6-10's largest).
    pub raw_largest_share: f64,
    /// The share of the land the filled water adds.
    pub filled_land: f64,
    /// Continents with narrow water filled.
    pub continents: usize,
    /// With narrow water filled: the largest continent's share of that land.
    pub largest_share: f64,
    /// After the necks are then cut ([`open_land`]): the largest piece's
    /// share of the land left.
    pub opened_share: f64,
    /// The share of the (filled) land the cut necks leave.
    pub opened_land: f64,
    /// Median of each continent's smallest sea gap with narrow water filled
    /// (as `Landscape`), km; `None` with fewer than two continents.
    pub gap_median_km: Option<f64>,
}

impl Fusing {
    /// The points of the largest landmass's share its necks hold.
    pub fn neck_points(&self) -> f64 {
        100.0 * (self.largest_share - self.opened_share)
    }

    /// The outlier flag, "likely reads as one mass": the largest landmass
    /// holds at least `OUTLIER_LARGEST_SHARE` of the land, and its necks
    /// hold more than `OUTLIER_NECK_POINTS` points or the sea-gap median is
    /// under `OUTLIER_GAP_KM` (no gap reads as 0). Reported, never a gate.
    pub fn is_outlier(&self) -> bool {
        self.largest_share >= OUTLIER_LARGEST_SHARE
            && (self.neck_points() > OUTLIER_NECK_POINTS
                || self.gap_median_km.unwrap_or(0.0) < OUTLIER_GAP_KM)
    }
}

/// [`Fusing`] of `land` (m x m torus of `cell_km` cells, gaps measured only
/// between `inside` cells when given) whose continents `landscape` measured
/// as they stand: water narrower than `SEPARATING_KM` filled
/// ([`close_water`]) and the continents measured again, then the necks cut
/// by [`open_land`] at `NECK_KM` and the largest 4-connected piece of what
/// is left (any size) taken as a share of what is left.
pub fn fusing(
    land: &[bool],
    m: usize,
    cell_km: f64,
    inside: Option<&[bool]>,
    landscape: &Landscape,
) -> Fusing {
    let filled = close_water(land, m, cell_km, SEPARATING_KM);
    let joined = Landscape::of(&filled, m, cell_km, inside);
    let opened = open_land(&filled, m, cell_km, NECK_KM);
    let (label, count) = components(&opened, m);
    let mut size = vec![0usize; count as usize];
    for &l in label.iter().filter(|&&l| l != u32::MAX) {
        size[l as usize] += 1;
    }
    let left: usize = size.iter().sum();
    let before = land.iter().filter(|&&l| l).count();
    let all = filled.iter().filter(|&&l| l).count();
    let share = |a: usize, b: usize| if b > 0 { a as f64 / b as f64 } else { 0.0 };
    Fusing {
        raw_largest_share: landscape.largest_share,
        filled_land: share(all - before, before),
        continents: joined.continents,
        largest_share: joined.largest_share,
        opened_share: share(size.iter().copied().max().unwrap_or(0), left),
        opened_land: share(left, all),
        gap_median_km: joined.gap.median_km,
    }
}

/// [`AfterCut`] of the coarse structural elevation `elevation_m` (n x n)
/// for the square of `side` cells at `offset`, with `taper(lx, lz)` the
/// crop's taper at the square's cell (lx, lz) centre and `floor_m` the depth
/// it pulls toward.
pub fn after_cut(
    elevation_m: &[f64],
    n: usize,
    (offset, side): ((usize, usize), usize),
    taper: &dyn Fn(usize, usize) -> f64,
    floor_m: f64,
    cell_km: f64,
) -> AfterCut {
    let m = 2 * side;
    let mut land = vec![false; m * m];
    let mut inside = vec![false; m * m];
    let mut kept = 0usize;
    for lz in 0..side {
        for lx in 0..side {
            let e = elevation_m[((offset.1 + lz) % n) * n + (offset.0 + lx) % n];
            let after = e + (floor_m - e) * taper(lx, lz);
            let l = after > 0.0;
            land[lz * m + lx] = l;
            inside[lz * m + lx] = true;
            kept += usize::from(l);
        }
    }
    let half = 0.5 * side as f64;
    let landscape = Landscape::of(&land, m, cell_km, Some(&inside));
    AfterCut {
        fusing: fusing(&land, m, cell_km, Some(&inside), &landscape),
        landscape,
        spread: land_spread(&land, m, (half, half), side as f64),
        land_share: kept as f64 / (side * side).max(1) as f64,
    }
}

/// The present continental crust of the history, n x n.
pub fn continental_land(h: &WorldHistory) -> Vec<bool> {
    h.crust_type.iter().map(|&t| t == CONTINENTAL).collect()
}

/// [`BreatheReport`] of the history in `frame`, with `elevation_m` the
/// history's coarse structural elevation on the domain grid
/// (`stages::broad::domain_structural_elevation_m`; land above sea level is
/// above 0 m).
pub fn breathe_report(h: &WorldHistory, frame: &Frame, elevation_m: &[f64]) -> BreatheReport {
    let n = h.n;
    let sea_land: Vec<bool> = elevation_m.iter().map(|&e| e > 0.0).collect();
    let sea_land = &sea_land[..];
    let cell_km = h.cell_m / 1000.0;
    let land = continental_land(h);
    let (square, inside, m) = playable_grid(&land, n, frame.offset, frame.side);
    let (sea_square, sea_inside, _) = playable_grid(sea_land, n, frame.offset, frame.side);
    let side = frame.side as f64;
    BreatheReport {
        cell_km,
        domain: Landscape::of(&land, n, cell_km, None),
        playable: Landscape::of(&square, m, cell_km, Some(&inside)),
        spread_playable: land_spread(&land, n, frame.playable_centre(n), side),
        spread_planned: land_spread(&land, n, frame.planned, side),
        windows: speed_windows(&h.motion_windows),
        speeds: plate_speeds(&h.motion_windows),
        motion: h
            .contact_diag
            .as_ref()
            .and_then(|d| motion_bar(&h.motion_windows, &d.firm_at_end)),
        onsets: onset_places(h, frame.planned, side),
        convergence: convergence_move(h, frame.planned, side),
        history: h.history.clone(),
        overlap: h.overlap,
        plateau: Plateau::of(h, elevation_m),
        far_seam: far_seam(h, sea_land),
        sea_domain: Landscape::of(sea_land, n, cell_km, None),
        sea_playable: Landscape::of(&sea_square, m, cell_km, Some(&sea_inside)),
        contact: h.contact_diag.as_ref().map(|d| ContactReport {
            after_contact: AfterContactStats::of(&d.after_contact),
            after_firm_contact: AfterContactStats::of(&d.after_firm_contact),
            after_firm_length: AfterContactStats::of(&d.after_firm_length),
            placement: Placement::of(d, n, cell_km, elevation_m),
            stall_split: d.stall_split.clone(),
            coast_belts: CoastBelts::of(h, d, cell_km, elevation_m),
            consumption: Consumption::of(d, h.history.contact_drive_km2),
            welds: d.welds.clone(),
        }),
        pair_mix: PairMix::of(h, frame, cell_km),
        active_belts: h
            .contact_diag
            .as_ref()
            .map(|d| ActiveBelts::of(h, d, frame, cell_km)),
        late: h.late.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An `m` x `m` mask with the given rectangles (x0, z0, x1, z1 half open)
    /// set.
    fn mask(m: usize, rects: &[(usize, usize, usize, usize)]) -> Vec<bool> {
        let mut land = vec![false; m * m];
        for &(x0, z0, x1, z1) in rects {
            for z in z0..z1 {
                for x in x0..x1 {
                    land[(z % m) * m + x % m] = true;
                }
            }
        }
        land
    }

    // 10 km cells: a continent needs 400 cells, a 20 x 20 square.
    const CELL_KM: f64 = 10.0;

    /// Plan 02.6-10: two blobs (56 % and 44 % of the land) joined by a 20
    /// km neck read as one mass held by its neck (the neck holds over
    /// `OUTLIER_NECK_POINTS` of the largest landmass's share, an outlier);
    /// the same blobs 80 km apart do not.
    #[test]
    fn a_narrow_neck_fuses_and_a_strait_does_not() {
        const CELL: f64 = 5.0;
        let m = 300;
        // 64 x 64 and 50 x 64 cells (320 and 250 km); the neck is 4 cells (20
        // km) wide and 16 long, so the blobs stand 80 km apart either way.
        let joined = mask(
            m,
            &[(20, 20, 84, 84), (84, 40, 100, 44), (100, 20, 150, 84)],
        );
        let apart = mask(m, &[(20, 20, 84, 84), (100, 20, 150, 84)]);
        let read = |land: &[bool]| fusing(land, m, CELL, None, &Landscape::of(land, m, CELL, None));

        let f = read(&joined);
        assert!((f.largest_share - 1.0).abs() < 1e-9, "{f:?}");
        assert!((f.raw_largest_share - 1.0).abs() < 1e-9, "{f:?}");
        // The neck is cut and the corners rounded; the larger blob is left.
        assert!((0.53..0.58).contains(&f.opened_share), "{f:?}");
        assert!(f.neck_points() > OUTLIER_NECK_POINTS, "{f:?}");
        assert!(f.is_outlier(), "{f:?}");

        let g = read(&apart);
        assert_eq!(g.continents, 2, "{g:?}");
        assert!((0.55..0.57).contains(&g.largest_share), "{g:?}");
        assert!(g.neck_points().abs() < 3.0, "{g:?}");
        assert_eq!(g.gap_median_km, Some(80.0));
        assert!(g.filled_land < 0.01, "{g:?}");
        assert!(!g.is_outlier(), "{g:?}");

        // A neck just wider than `NECK_KM` (11 cells, 55 km) is not cut; one
        // just narrower (9 cells, 45 km) is.
        let wide = mask(
            m,
            &[(20, 20, 84, 84), (84, 40, 100, 51), (100, 20, 150, 84)],
        );
        assert!(read(&wide).neck_points() < 1.0);
        let narrow = mask(
            m,
            &[(20, 20, 84, 84), (84, 40, 100, 49), (100, 20, 150, 84)],
        );
        assert!(read(&narrow).neck_points() > 30.0);
    }

    /// Plan 02.6-11 (DEC-P25-16): water narrower than `SEPARATING_KM` does
    /// not separate. Two blobs 30 km apart read as one landmass (the strait
    /// is filled: one continent holding all the land, no sea gap, an
    /// outlier); 80 km apart they read as two; a strait just wider than 50 km
    /// (11 cells, 55 km) separates and one just narrower (9 cells, 45 km)
    /// does not.
    #[test]
    fn narrow_water_does_not_separate() {
        const CELL: f64 = 5.0;
        let m = 300;
        let read = |land: &[bool]| fusing(land, m, CELL, None, &Landscape::of(land, m, CELL, None));
        // 64 x 64 and 50 x 64 cells; the second blob starts `gap` cells east.
        let blobs = |gap: usize| mask(m, &[(20, 20, 84, 84), (84 + gap, 20, 134 + gap, 84)]);

        let near = read(&blobs(6));
        assert_eq!(near.continents, 1, "{near:?}");
        assert!((near.largest_share - 1.0).abs() < 1e-9, "{near:?}");
        assert!(near.raw_largest_share < 0.57, "{near:?}");
        assert_eq!(near.gap_median_km, None);
        // The strait filled is 6 x 64 cells, about 5 % of the land.
        assert!((0.04..0.06).contains(&near.filled_land), "{near:?}");
        // Filled whole, the strait is no neck.
        assert!(near.neck_points().abs() < 1.0, "{near:?}");
        assert!(near.is_outlier(), "{near:?}");

        let far = read(&blobs(16));
        assert_eq!(far.continents, 2, "{far:?}");
        assert!((0.55..0.57).contains(&far.largest_share), "{far:?}");
        assert_eq!(far.gap_median_km, Some(80.0));
        assert!(!far.is_outlier(), "{far:?}");

        assert_eq!(read(&blobs(11)).continents, 2);
        assert_eq!(read(&blobs(9)).continents, 1);
    }

    #[test]
    fn two_squares_at_a_known_gap() {
        let m = 200;
        // 20 x 20 squares, the second 50 cells east of the first's east edge.
        let land = mask(m, &[(10, 10, 30, 30), (80, 10, 100, 30)]);
        let gap = sea_gap(&land, m, CELL_KM, None);
        assert_eq!(gap.continents, 2);
        assert_eq!(gap.worst_km, Some(500.0));
        assert_eq!(gap.median_km, Some(500.0));
        assert_eq!(gap.smallest_km, vec![500.0, 500.0]);
        // A small island in between does not split the gap.
        let mut island = land.clone();
        island[20 * m + 55] = true;
        assert_eq!(sea_gap(&island, m, CELL_KM, None).worst_km, Some(500.0));
        // One continent has no gap.
        let one = mask(m, &[(10, 10, 30, 30)]);
        assert_eq!(sea_gap(&one, m, CELL_KM, None).median_km, None);
    }

    #[test]
    fn a_wrapped_gap_is_measured_across_the_wrap() {
        let m = 200;
        // Squares at the west and east edges: 30 cells apart across the seam,
        // 150 the long way round.
        let land = mask(m, &[(0, 50, 20, 70), (150, 50, 170, 70)]);
        let gap = sea_gap(&land, m, CELL_KM, None);
        assert_eq!(gap.worst_km, Some(300.0));
        // Lifted out as a playable square (no wrap), the gap is the long way.
        let (square, inside, side) = playable_grid(&land, m, (0, 0), m);
        let flat = sea_gap(&square, side, CELL_KM, Some(&inside));
        assert_eq!(flat.worst_km, Some(1300.0));
    }

    #[test]
    fn a_single_blob_fails_breakup_and_three_pass() {
        let m = 200;
        let blob = mask(m, &[(20, 20, 120, 120)]);
        let one = Landscape::of(&blob, m, CELL_KM, None);
        assert_eq!(one.continents, 1);
        assert!(!one.is_breakup(), "one continent is not a breakup");
        let three = mask(
            m,
            &[(10, 10, 40, 40), (100, 10, 130, 40), (10, 100, 40, 130)],
        );
        let l = Landscape::of(&three, m, CELL_KM, None);
        assert_eq!(l.continents, 3);
        assert!((l.largest_share - 1.0 / 3.0).abs() < 1e-12);
        assert!(l.is_breakup());
        // Three continents with one holding over half the land fail.
        let lopsided = mask(
            m,
            &[(10, 10, 80, 80), (100, 10, 125, 35), (10, 100, 35, 125)],
        );
        assert!(!Landscape::of(&lopsided, m, CELL_KM, None).is_breakup());
        // A bar value passes: exactly 40,000 km2 is a continent.
        let at = mask(m, &[(10, 10, 30, 30)]);
        assert_eq!(continents(&at, m, CELL_KM).area_km2, vec![40_000.0]);
    }

    #[test]
    fn middle_and_rim_split_the_window_in_half() {
        let m = 96;
        let (window, middle) = window_cells(m, (48.0, 48.0), 64.0);
        let w = window.iter().filter(|&&x| x).count();
        let k = middle.iter().filter(|&&x| x).count();
        assert_eq!(w, 64 * 64);
        assert!((k as f64 / w as f64 - 0.5).abs() < 0.03, "{k} of {w}");
        // Land only in the middle: all middle, no rim, an infinite ratio.
        let spread = land_spread(&middle, m, (48.0, 48.0), 64.0);
        assert_eq!((spread.middle, spread.rim), (1.0, 0.0));
        assert!(spread.ratio().is_infinite());
        // Land everywhere: ratio 1.
        let all = vec![true; m * m];
        assert_eq!(land_spread(&all, m, (48.0, 48.0), 64.0).ratio(), 1.0);
    }

    #[test]
    fn coast_faces_open_sea_by_the_distance_to_the_other_continent() {
        let m = 200;
        // 50 cells (500 km) between the facing coasts: the facing coasts are
        // exactly at the bar, every other coast farther.
        let land = mask(m, &[(10, 10, 30, 30), (80, 10, 100, 30)]);
        let coast = open_coast(&land, m, CELL_KM, None).expect("coast");
        assert_eq!(coast.coast_cells, 2 * 76);
        assert_eq!(coast.open_share, 1.0);
        assert_eq!(coast.p10_km, Some(500.0));
        // 40 cells apart: the facing coasts are closed, the far ones open.
        let near = mask(m, &[(10, 10, 30, 30), (70, 10, 90, 30)]);
        let c = open_coast(&near, m, CELL_KM, None).expect("coast");
        assert!(c.open_share < 1.0 && c.open_share > 0.0, "{c:?}");
        assert_eq!(c.p10_km, Some(400.0));
        // A single continent: every coast is open.
        let one = open_coast(&mask(m, &[(10, 10, 30, 30)]), m, CELL_KM, None).expect("coast");
        assert_eq!((one.open_share, one.median_km), (1.0, None));
    }

    fn window(t: f64, speeds: &[f64]) -> MotionWindow {
        MotionWindow {
            t_myr: t,
            realised_mm_yr: speeds.to_vec(),
            owns_cells: vec![true; speeds.len()],
        }
    }

    #[test]
    fn speed_rules_count_stalled_and_slowed_per_window() {
        let windows = [
            window(10.0, &[60.0, 40.0, 4.0]),
            window(20.0, &[14.0, 9.0, 4.0]),
            window(30.0, &[4.9, 30.0, 5.0]),
        ];
        let rows = speed_windows(&windows);
        // Window 1: plate 2 under 5 mm/yr; nobody under a quarter of its best.
        assert_eq!((rows[0].stalled, rows[0].slowed), (1, 0));
        // Window 2: 14 is under 15 (a quarter of 60), 9 is under 10.
        assert_eq!((rows[1].stalled, rows[1].slowed), (1, 2));
        // Window 3: 4.9 stalled and slowed, exactly 5 is neither stalled nor
        // slowed (best 5).
        assert_eq!((rows[2].stalled, rows[2].slowed), (1, 1));
        let s = plate_speeds(&windows).expect("speeds");
        assert_eq!((s.last_fastest, s.last_median), (30.0, 5.0));
        assert_eq!((s.best_fastest, s.best_median), (60.0, 40.0));
        assert_eq!((s.last_in_band, s.best_in_band), (1, 2));
        // In window 3 only 30 is in either band; had window 2 been last,
        // 10-100 mm/yr takes its 14 and 20-100 nothing.
        assert_eq!(s.last_in_motion_band, 1);
        let wide = plate_speeds(&windows[..2]).expect("speeds");
        assert_eq!((wide.last_in_band, wide.last_in_motion_band), (0, 1));
    }

    /// The motion bar of DEC-P25-13 reads only the plates not in a firm
    /// collision; the guard is the firm share of all plates, and the old
    /// all-plates readings stay beside it.
    #[test]
    fn the_motion_bar_leaves_out_plates_in_a_firm_collision() {
        let mut last = window(100.0, &[2.0, 3.0, 40.0, 15.0, 8.0, 120.0, 25.0]);
        // Plate 6 owns no cells at the end: never counted.
        last.owns_cells[6] = false;
        let windows = [window(90.0, &[50.0; 7]), last];
        // Plates 0, 1 (stalled) and 2 (moving) in a firm collision.
        let firm = [true, true, true, false, false, false, false];
        let bar = motion_bar(&windows, &firm).expect("bar");
        assert_eq!((bar.plates, bar.firm, bar.free), (6, 3, 3));
        // Free plates 15, 8 and 120: only 15 is in 10-100.
        assert_eq!(bar.free_in_band, 1);
        assert!(!bar.met());
        assert!((bar.firm_share() - 0.5).abs() < 1e-12);
        // All plates: 40 and 15 in 10-100, 40 in 20-100.
        assert_eq!((bar.all_in_band, bar.all_in_speed_band), (2, 1));
        // With plate 4 at 12 mm/yr, two of three free plates move: met.
        let mut faster = windows.clone();
        faster[1].realised_mm_yr[4] = 12.0;
        let bar = motion_bar(&faster, &firm).expect("bar");
        assert_eq!(bar.free_in_band, 2);
        assert!(bar.met());
        // No flags (legacy) or no window: no bar.
        assert!(motion_bar(&windows, &[]).is_none());
        assert!(motion_bar(&[], &firm).is_none());
    }

    /// The stall bars count only stalls without a firm collision; without a
    /// stall split (legacy) every stall counts.
    #[test]
    fn stall_bars_leave_out_firm_collisions() {
        let windows: Vec<SpeedWindow> = [10.0, 50.0, 70.0, 140.0]
            .iter()
            .map(|&t| SpeedWindow {
                t_myr: t,
                plates: 10,
                stalled: 6,
                slowed: 0,
            })
            .collect();
        let legacy = stall_bars(&windows, None);
        assert_eq!(legacy.len(), 2);
        // 50 and 70 are both 10 from 60: the first wins.
        assert_eq!((legacy[0].t_myr, legacy[1].t_myr), (50.0, 140.0));
        assert_eq!((legacy[0].non_firm(), legacy[0].met()), (6, false));
        let split: Vec<StallSplit> = windows
            .iter()
            .map(|w| StallSplit {
                t_myr: w.t_myr,
                plates: 10,
                stalled: 6,
                firm: 5,
                ..StallSplit::default()
            })
            .collect();
        let bars = stall_bars(&windows, Some(&split));
        assert_eq!((bars[0].non_firm(), bars[0].firm), (1, Some(5)));
        assert!(bars[0].met() && bars[1].met());
        assert_eq!((bars[0].bar, bars[1].bar), (STALL_BAR_EARLY, STALL_BAR_END));
    }

    fn plate(at: (f64, f64), v: (f64, f64)) -> OnsetPlate {
        OnsetPlate {
            rank: 0,
            centroid: Some(at),
            velocity: v,
        }
    }

    #[test]
    fn land_only_along_the_far_seam_fills_only_the_last_ring() {
        let n = 40;
        let centre = (10.0, 10.0);
        // The far seam is the column and the row half the side (20 cells)
        // from the centre: x = 30 and z = 30. Land on the two columns either
        // side of x = 30, every row.
        let land: Vec<bool> = (0..n * n).map(|c| (29..31).contains(&(c % n))).collect();
        let (shares, mean) = ring_shares(&land, n, &[centre]);
        assert_eq!(&shares[..3], &[0.0, 0.0, 0.0]);
        assert!(shares[3] > 0.0);
        assert!((mean - 2.0 / 40.0).abs() < 1e-12);
        // The last ring holds 7/16 of the torus, so land only there piles up
        // by 16/7 over the domain mean.
        let pileup = shares[3] / mean;
        assert!((pileup - 16.0 / 7.0).abs() < 1e-9, "{pileup}");
        // Land ringing the centre instead is all in the first ring.
        let near: Vec<bool> = (0..n * n)
            .map(|c| (8..12).contains(&(c % n)) && (8..12).contains(&(c / n)))
            .collect();
        let (shares, _) = ring_shares(&near, n, &[centre]);
        assert!(shares[0] > 0.0 && shares[1..].iter().all(|&s| s == 0.0));
        // With a second centre on the old far seam part of that land is
        // near a centre, and the farthest ground lies between the two.
        let (shares, _) = ring_shares(&land, n, &[centre, (30.0, 30.0)]);
        assert!(shares[0] > 0.0, "{shares:?}");
        assert_eq!(seam_ring(&[centre, (30.0, 30.0)], (30.5, 10.5), n), 3);
    }

    #[test]
    fn far_seam_rings_wrap_across_the_edge() {
        let n = 40;
        // 1.5 cells west of the centre across the edge: the first ring.
        assert_eq!(seam_ring(&[(1.0, 1.0)], (39.5, 1.0), n), 0);
        // 20.5 cells east is 19.5 west across the wrap: 0.975 of half the
        // side, the far seam.
        assert_eq!(seam_ring(&[(1.0, 1.0)], (21.5, 1.0), n), 3);
        // The larger axis offset decides: 6 east and 12 south is 0.6.
        assert_eq!(seam_ring(&[(1.0, 1.0)], (7.0, 13.0), n), 2);
        // A plate's cells either side of the edge average to the edge.
        let tau = std::f64::consts::TAU;
        let xs = [0.5, 1.5, 38.5, 39.5];
        let (c, s) = xs.iter().fold((0.0, 0.0), |(c, s), &x| {
            (c + libm::cos(tau * x / 40.0), s + libm::sin(tau * x / 40.0))
        });
        let mean = circular_mean(c, s, 40.0);
        assert!(mean < 1e-9 || (40.0 - mean) < 1e-9, "{mean}");
    }

    #[test]
    fn meetings_across_the_far_seam_are_wrapped() {
        let side = 100.0;
        let centre = (50.0, 50.0);
        // Pieces that dispersed east and west from the centre meet at x = 0,
        // across the seam opposite the centre: wrapped.
        let east = plate((95.0, 50.0), (30.0, 0.0));
        let west = plate((5.0, 50.0), (-30.0, 0.0));
        assert_eq!(meeting(centre, &east, &west, side), Some(Meeting::Wrapped));
        // Two pieces closing near the centre: direct.
        let a = plate((45.0, 50.0), (10.0, 0.0));
        let b = plate((55.0, 50.0), (-10.0, 0.0));
        assert_eq!(meeting(centre, &a, &b, side), Some(Meeting::Direct));
        // Parting pieces are not closing.
        let c = plate((45.0, 50.0), (-10.0, 0.0));
        assert_eq!(meeting(centre, &c, &b, side), Some(Meeting::NotClosing));
        // Without a centroid there is nothing to classify.
        let none = OnsetPlate {
            rank: 1,
            centroid: None,
            velocity: (0.0, 0.0),
        };
        assert_eq!(meeting(centre, &a, &none, side), None);
    }
}
