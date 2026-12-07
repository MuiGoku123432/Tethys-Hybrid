//! The coarse erosion preview (plan 02.7-02; KINEMATIC-REPLAN 7.2 plan 2, 7.4
//! Q2/Q7, 7.5; DEC-P25-08, 09, 17, 18). A diagnostic, never part of creation:
//! it reads a created world (the broad height and the kept uplift's active
//! epoch) and moves no world bit, key or file. Its settings are the
//! world-only `preview` section ([`PreviewParams`], never in
//! `TectonicsParams` and never hashed); only `tethys report --world
//! --preview-out` runs it.
//!
//! How it works (DEC-P25-09):
//! - **Grid:** the playable square resampled to about 3.2 km (`grid_km`):
//!   each preview cell is a whole block of broad cells (4 x 4 at the 800 m
//!   broad cell), its height their mean, its rate the mean of their rates
//!   clamped at 0 (rift floors' negative rates are not subsidence here;
//!   subsidence and sediment fill are Phase 3, DEC-P25-18), its erodibility
//!   their geometric mean, its setting plan 1's (`report::uplift::setting_of`)
//!   from the coarse history cell under its centre.
//! - **Boundary:** sea is base level. Cells whose mean height is at or below
//!   0 m and the grid's edge ring are fixed outlets at 0 m (the world's
//!   border band is ocean, so no wrap is needed).
//! - **Solver:** `erosion::run` (implicit stream power, n = 1 and m = 0.5 by
//!   default, pits routed over) with the relief limit from 1,500 m per 10 km
//!   window, uplift and erosion together over `interval_myr` (10) in `steps`
//!   (50) equal steps, from the tectonic height (the body).
//! - **Base erodibility** is set to match T: the reference active-belt basin
//!   ([`REF_BASIN_M`] long, Hack's law) reaches steady state in half of T
//!   ([`k_base_per_myr`]).
//! - **Pin-back:** the result smoothed over about 40 km is pinned back to the
//!   tectonic height smoothed the same way, on land. `preview.pin` picks
//!   where: `loop` (plan 02.7-04, DEC-P25-09 point 3) adds the
//!   post-step's correction of each step's surface as an uplift adjustment
//!   after the step, so the next step routes and incises the corrected
//!   surface ([`pin_step`]);
//!   `post` (the default until the user picks a scheme) corrects once after
//!   the run, as plans 2 and 3 did ([`pin_back`]). The report gives the
//!   correction and the pits and reversed reaches left on the final surface.
//! - **What-if switches** (preview only, off by default): a uniform background
//!   rate added on craton and platform land, and relict belts raised to a
//!   floor rate.
//!
//! Output is the same for any thread count: the solver runs on one thread,
//! and the resample and smoothing hand whole rows to threads (`par`).

use serde::{Deserialize, Serialize};

use crate::erosion::{self, Forcing, Grid, Outcome, Routing, Schedule, StreamPower};
use crate::par;
use crate::params::{
    COARSE_CELL_BLOCKS, Overrides, ParamError, WORLD_METRES_PER_BLOCK, resolve_section,
};
use crate::report::uplift::{SETTINGS, setting_of};
use crate::stages::tectonics::history::EventKind;
use crate::world::World;
use crate::world::uplift_epochs::ACTIVE_EPOCH_MYR;

/// The world-only override section of the preview.
pub const PREVIEW_SECTION: &str = "preview";
/// The background what-if's rate when switched on from the CLI, m/Myr: the
/// geometric centre of 02.8's background class 5-30 (KINEMATIC-REPLAN 7.3).
pub const BACKGROUND_ON_M_MYR: f64 = 12.25;
/// The relict what-if's floor when switched on from the CLI, m/Myr: the
/// moderate floor the old-orogen rule was meant to give (DEC-P25-18).
pub const RELICT_FLOOR_ON_M_MYR: f64 = 50.0;
/// The window local relief is limited over and measured on, metres.
pub const RELIEF_WINDOW_M: f64 = 10_000.0;
/// Length of the reference active-belt basin for the base erodibility,
/// metres: half the median belt width of the plan 1 worlds (75 km).
pub const REF_BASIN_M: f64 = 37_500.0;
/// Hack's law `A = HACK_KA x^HACK_H` (A in m2, x in m), Whipple and Tucker
/// (1999)'s values.
pub const HACK_KA: f64 = 6.69;
pub const HACK_H: f64 = 1.67;
/// Correction passes of the pin-back (`pin_back`).
pub const PIN_PASSES: usize = 4;
/// Box passes of the smoothing (`smooth`).
pub const SMOOTH_PASSES: usize = 3;
/// A channel cell drains at least this many preview cells.
pub const CHANNEL_MIN_CELLS: f64 = 10.0;
/// A cell is at steady state when its last-step erosion is at least this
/// share of its uplift.
pub const STEADY_SHARE: f64 = 0.9;
/// A cell is at the relief limit when its steepest downhill step is at least
/// this share of the limit.
pub const AT_LIMIT_SHARE: f64 = 0.99;
/// The active class's floor, m/Myr.
pub const ACTIVE_FLOOR_M_MYR: f32 = 1000.0;
/// `SETTINGS` index of collision land (in contact), of craton or platform
/// land, and of relict belts.
pub const COLLISION: usize = 0;
pub const CRATON: usize = 4;
pub const RELICT: usize = 5;

/// Where the pin-back runs (plan 02.7-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pin {
    /// Once after the run (plans 02.7-02 and 03): breaks drainage where
    /// the correction's gradient beats the river's. The default until the
    /// user picks the in-loop scheme (plan 02.7-04).
    #[default]
    Post,
    /// Inside the erosion loop, as an uplift adjustment after every step
    /// (DEC-P25-09 point 3): rivers route on the corrected surface, but the
    /// correction acts as an uplift equal to the mean erosion and pumps
    /// relief toward the limit (plan 02.7-04).
    Loop,
    /// The in-loop correction limited by isostatic rebound (DEC-P25-22): it
    /// lowers freely, but raises a cell only by `REBOUND_SHARE` of the net
    /// lowering the step made, smoothed over the pin-back's window
    /// ([`rebound_step`]).
    LoopRebound,
}

impl Pin {
    /// `post` or `loop`.
    pub fn name(self) -> &'static str {
        match self {
            Pin::Post => "post",
            Pin::Loop => "loop",
            Pin::LoopRebound => "loop_rebound",
        }
    }
}

/// The `preview` section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PreviewParams {
    /// Uplift and erosion run together over this long, ending at the
    /// present, Myr (DEC-P25-09's T).
    pub interval_myr: f64,
    /// Equal steps over the interval.
    pub steps: u32,
    /// Preview cell side, km (snapped to whole broad cells).
    pub grid_km: f64,
    /// Local relief per 10 km window, metres real.
    pub relief_10km_m: f64,
    /// Slope exponent n and area exponent m.
    pub n: f64,
    pub m: f64,
    /// Width the pin-back smooths over, km.
    pub smooth_km: f64,
    /// What-if: uniform rate added on craton and platform land, m/Myr; 0 off.
    pub background_m_per_myr: f64,
    /// What-if: relict belts raised to at least this rate, m/Myr; 0 off.
    pub relict_floor_m_per_myr: f64,
    /// Longer-interval what-if (`run_preview_long`): the step before the
    /// last `interval_myr`, Myr.
    pub long_step_myr: f64,
    /// Where the pin-back runs: `post` (default) or `loop`.
    pub pin: Pin,
    /// Standard deviation of the Gaussian low-pass laid on the alternating
    /// fold bands' log erodibility before the preview cell's geometric mean
    /// (plan 02.7-06, DEC-P25-24), km; 0 off. 1.6 km (half the 3.2 km
    /// preview cell): the 5 km bands (2.5 km half-wavelength at the 800 m
    /// broad cell), which the 3.2 km cell cannot hold, keep 13 % of their
    /// contrast (6 % after the cell's own 4 x 4 mean) instead of aliasing into
    /// a hatch 2-3 cells across; the 37 km stripes keep 96 % ([`lowpass_bands`]).
    pub band_lowpass_km: f64,
}

impl Default for PreviewParams {
    fn default() -> Self {
        Self {
            interval_myr: 10.0,
            steps: 50,
            grid_km: 3.2,
            relief_10km_m: 1500.0,
            n: 1.0,
            m: 0.5,
            smooth_km: 40.0,
            background_m_per_myr: 0.0,
            relict_floor_m_per_myr: 0.0,
            long_step_myr: 1.0,
            pin: Pin::Post,
            band_lowpass_km: 1.6,
        }
    }
}

impl PreviewParams {
    /// The `preview` section of `overrides` over the defaults, checked.
    pub fn resolve(overrides: &Overrides) -> Result<PreviewParams, ParamError> {
        let (p, _): (PreviewParams, _) =
            resolve_section(overrides.section(PREVIEW_SECTION), PREVIEW_SECTION)?;
        p.validate()?;
        Ok(p)
    }

    /// Checks every field's range.
    pub fn validate(&self) -> Result<(), ParamError> {
        let check = |field: &str, ok: bool, range: &str| {
            if ok {
                Ok(())
            } else {
                Err(ParamError {
                    field: format!("{PREVIEW_SECTION}.{field}"),
                    message: format!("must be {range}"),
                })
            }
        };
        check(
            "interval_myr",
            self.interval_myr > 0.0 && self.interval_myr <= 100.0,
            "in (0, 100]",
        )?;
        check("steps", (1..=10_000).contains(&self.steps), "in 1..=10000")?;
        check(
            "grid_km",
            (0.8..=12.8).contains(&self.grid_km),
            "in 0.8..=12.8",
        )?;
        check("relief_10km_m", self.relief_10km_m > 0.0, "positive")?;
        check("n", (0.5..=4.0).contains(&self.n), "in 0.5..=4")?;
        check("m", (0.1..=1.0).contains(&self.m), "in 0.1..=1")?;
        check(
            "smooth_km",
            (5.0..=400.0).contains(&self.smooth_km),
            "in 5..=400",
        )?;
        check(
            "background_m_per_myr",
            (0.0..=1000.0).contains(&self.background_m_per_myr),
            "in 0..=1000",
        )?;
        check(
            "relict_floor_m_per_myr",
            (0.0..=5000.0).contains(&self.relict_floor_m_per_myr),
            "in 0..=5000",
        )?;
        check(
            "long_step_myr",
            self.long_step_myr > 0.0 && self.long_step_myr <= 10.0,
            "in (0, 10]",
        )?;
        check(
            "band_lowpass_km",
            (0.0..=10.0).contains(&self.band_lowpass_km),
            "in 0..=10",
        )
    }
}

/// The what-if switches of one preview run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WhatIf {
    /// Added on craton and platform land, m/Myr; 0 off.
    pub background_m_myr: f64,
    /// Relict-belt floor, m/Myr; 0 off.
    pub relict_floor_m_myr: f64,
}

impl WhatIf {
    pub const OFF: WhatIf = WhatIf {
        background_m_myr: 0.0,
        relict_floor_m_myr: 0.0,
    };

    /// The switches the section sets.
    pub fn of(p: &PreviewParams) -> WhatIf {
        WhatIf {
            background_m_myr: p.background_m_per_myr,
            relict_floor_m_myr: p.relict_floor_m_per_myr,
        }
    }

    /// `off`, `background`, `relict` or `both`.
    pub fn name(&self) -> &'static str {
        match (self.background_m_myr > 0.0, self.relict_floor_m_myr > 0.0) {
            (false, false) => "off",
            (true, false) => "background",
            (false, true) => "relict",
            (true, true) => "both",
        }
    }
}

/// The preview's inputs on its grid.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewInput {
    pub grid: Grid,
    /// Broad cells per preview cell along each side.
    pub factor: usize,
    /// Mean tectonic (broad) height, m.
    pub height: Vec<f32>,
    /// Mean height above 0 m.
    pub land: Vec<bool>,
    /// Base level: not land, or on the grid's edge ring.
    pub fixed: Vec<bool>,
    /// Mean of the kept rate clamped at 0, m/Myr.
    pub rate: Vec<f32>,
    /// Geometric mean of the kept erodibility.
    pub erodibility: Vec<f32>,
    /// `SETTINGS` index from the coarse history cell under the centre.
    pub setting: Vec<u8>,
    /// Time in contact of the collision episode still in contact that the
    /// coarse history cell under the centre belongs to, Myr (plan 1's creep
    /// lines); negative off such episodes.
    pub contact_myr: Vec<f32>,
    /// Cells on a suture (at least half of their broad cells weakened as
    /// one, `world::erodibility`), for the valley count; none unless set.
    pub suture: Vec<bool>,
    /// The collision episode of the coarse history cell under the centre
    /// when it carries the collision code, else 0 (plan 02.7-05's residual).
    pub event: Vec<u16>,
}

impl PreviewInput {
    /// Resamples `world`'s playable square to the preview grid of `p`.
    ///
    /// # Errors
    ///
    /// When the world kept no uplift (a legacy history).
    pub fn from_world(world: &World, p: &PreviewParams) -> Result<PreviewInput, String> {
        Self::from_world_with(world, p, None)
    }

    /// [`PreviewInput::from_world`] with the erodibility `k` over the whole
    /// broad grid (the kept uplift's layout) in place of the kept one, when
    /// given (`world::erodibility::classes`).
    ///
    /// # Errors
    ///
    /// When the world kept no uplift (a legacy history), or `k` is not over
    /// the broad grid.
    pub fn from_world_with(
        world: &World,
        p: &PreviewParams,
        k: Option<&[f32]>,
    ) -> Result<PreviewInput, String> {
        let [rate, kept, _] = world
            .broad
            .uplift
            .as_ref()
            .and_then(|u| u.present())
            .ok_or("this world kept no uplift (legacy history): no preview")?;
        let erodibility = match k {
            Some(k) if k.len() != kept.len() => {
                return Err("the erodibility is not over the broad grid".to_owned());
            }
            Some(k) => k,
            None => kept.as_slice(),
        };
        let broad = &world.broad;
        let geometry = &world.config.spec.geometry;
        let cells = broad.spec.cells as usize;
        let cb = broad.spec.cell_blocks;
        let apron = (-broad.spec.origin / cb) as usize;
        let playable = geometry.broad_cells() as usize;
        let cell_m = cb as f64 * WORLD_METRES_PER_BLOCK;
        let factor = ((p.grid_km * 1000.0 / cell_m).round() as usize).max(1);
        let side = playable / factor;
        let domain = geometry.domain_blocks;
        let (ox, oz) = world.crop.offset_blocks;
        let present = &world.history.present;
        let hn = world.history.n;
        // Time in contact of every collision episode still in contact on the
        // history's last step, by event id (`report::uplift::uplift_budget`).
        let h = &world.history;
        let dt = h.t_end_myr / h.steps.max(1) as f64;
        let mut contact = vec![-1.0f32; usize::from(u16::MAX) + 1];
        for e in h
            .events
            .iter()
            .filter(|e| e.kind == EventKind::Collision && e.t_end_myr >= h.t_end_myr - 0.5 * dt)
        {
            contact[usize::from(e.id)] = (h.t_end_myr - e.t_start_myr) as f32;
        }
        let collision = EventKind::Collision.code();
        // note: plan 1's mapping (`report::uplift::uplift_budget`): the coarse
        // history cell under a block's position in the playable square.
        let coarse = |p: usize, offset: i64| {
            let span = factor as i64 * cb;
            let block = p as i64 * span + span / 2 + offset;
            (block.rem_euclid(domain) / COARSE_CELL_BLOCKS) as usize
        };
        let per_cell = (factor * factor) as f64;
        let rows = par::map_ranges(side, |range| {
            let mut out = Vec::with_capacity(range.len() * side);
            for pz in range {
                let crow = coarse(pz, oz) * hn;
                for px in 0..side {
                    let (mut h, mut u, mut lnk) = (0.0f64, 0.0f64, 0.0f64);
                    for bz in 0..factor {
                        let row = (apron + pz * factor + bz) * cells + apron + px * factor;
                        for i in row..row + factor {
                            h += f64::from(broad.height[i]);
                            u += f64::from(rate[i].max(0.0));
                            lnk += libm::log(f64::from(erodibility[i]).max(1e-3));
                        }
                    }
                    let c = crow + coarse(px, ox);
                    let setting = setting_of(present.orogeny_type[c], present.orogeny_age[c]);
                    let (contact_myr, event) = if present.orogeny_type[c] == collision {
                        (
                            contact[usize::from(present.event_id[c])],
                            present.event_id[c],
                        )
                    } else {
                        (-1.0, 0)
                    };
                    out.push((
                        (h / per_cell) as f32,
                        (u / per_cell) as f32,
                        libm::exp(lnk / per_cell) as f32,
                        setting as u8,
                        contact_myr,
                        event,
                    ));
                }
            }
            out
        });
        let grid = Grid {
            width: side,
            height: side,
            spacing_m: factor as f64 * cell_m,
        };
        let height: Vec<f32> = rows.iter().map(|r| r.0).collect();
        let land: Vec<bool> = height.iter().map(|&h| h > 0.0).collect();
        let fixed = (0..side * side)
            .map(|i| {
                let (x, z) = (i % side, i / side);
                !land[i] || x == 0 || z == 0 || x + 1 == side || z + 1 == side
            })
            .collect();
        Ok(PreviewInput {
            grid,
            factor,
            height,
            land,
            fixed,
            rate: rows.iter().map(|r| r.1).collect(),
            erodibility: rows.iter().map(|r| r.2).collect(),
            setting: rows.iter().map(|r| r.3).collect(),
            contact_myr: rows.iter().map(|r| r.4).collect(),
            suture: vec![false; side * side],
            event: rows.iter().map(|r| r.5).collect(),
        })
    }

    /// This input with the young-collision residual's fed rates (plan
    /// 02.7-05, `world::residual`) on its collision cells: each takes the
    /// larger of its mean rate and its belt's fed rate, as the broad pass
    /// does per broad cell under `uplift_residual.collision = on`.
    pub fn with_residual(&self, belts: &[crate::world::residual::BeltResidual]) -> PreviewInput {
        let mut out = self.clone();
        let code: Vec<u8> = self
            .event
            .iter()
            .map(|&e| {
                if e == 0 {
                    0
                } else {
                    EventKind::Collision.code()
                }
            })
            .collect();
        crate::world::residual::apply(&mut out.rate, &code, &self.event, belts);
        out
    }

    /// The rock uplift rate of every cell under `what_if`: the kept rate
    /// (clamped at 0 again, for inputs built by hand), plus the background on craton and platform land, and
    /// at least the floor on relict belts. 0 on base-level cells.
    pub fn uplift(&self, what_if: &WhatIf) -> Vec<f32> {
        (0..self.grid.cells())
            .map(|i| {
                if self.fixed[i] {
                    return 0.0;
                }
                let mut u = f64::from(self.rate[i].max(0.0));
                match usize::from(self.setting[i]) {
                    CRATON => u += what_if.background_m_myr,
                    RELICT => u = u.max(what_if.relict_floor_m_myr),
                    _ => {}
                }
                u as f32
            })
            .collect()
    }
}

/// The erodibility `k` (`cells` x `cells`, the kept uplift's layout) with
/// the log erodibility of the `bands` cells (the alternating fold bands)
/// low-passed by a Gaussian of `sigma_cells` (truncated at 3 sigma), over the
/// bands cells only (normalised convolution, so no other class leaks in);
/// every other cell as given, and `k` itself for a sigma of 0. The 4 x 4
/// mean of the preview cell cannot hold bands under 2 preview cells long, so
/// without it the 5 km fold bands alias into a hatch (plan 02.7-05 checks,
/// section B). It belongs to the preview's resample, not to the kept
/// erodibility: Phase 3's 800 m grid resolves the bands. Row-parallel, the
/// same for any thread count.
pub fn lowpass_bands(k: &[f32], bands: &[bool], cells: usize, sigma_cells: f64) -> Vec<f32> {
    if sigma_cells <= 0.0 {
        return k.to_vec();
    }
    let radius = (3.0 * sigma_cells).ceil() as usize;
    let taps: Vec<f64> = (0..=2 * radius)
        .map(|j| {
            let d = j as f64 - radius as f64;
            libm::exp(-0.5 * d * d / (sigma_cells * sigma_cells))
        })
        .collect();
    // Numerator (weighted log erodibility) and weight of the bands cells.
    let num: Vec<f64> = k
        .iter()
        .zip(bands)
        .map(|(&v, &b)| {
            if b {
                libm::log(f64::from(v).max(1e-3))
            } else {
                0.0
            }
        })
        .collect();
    let den: Vec<f64> = bands.iter().map(|&b| f64::from(u8::from(b))).collect();
    let pass = |field: &[f64], along_rows: bool| -> Vec<f64> {
        par::map_ranges(cells, |range| {
            let mut out = Vec::with_capacity(range.len() * cells);
            for z in range {
                for x in 0..cells {
                    let mut acc = 0.0;
                    for (j, &w) in taps.iter().enumerate() {
                        let o = (if along_rows { x } else { z } + j).checked_sub(radius);
                        let Some(o) = o.filter(|&o| o < cells) else {
                            continue;
                        };
                        acc += w * if along_rows {
                            field[z * cells + o]
                        } else {
                            field[o * cells + x]
                        };
                    }
                    out.push(acc);
                }
            }
            out
        })
    };
    let (num, den) = (
        pass(&pass(&num, true), false),
        pass(&pass(&den, true), false),
    );
    k.iter()
        .enumerate()
        .map(|(i, &v)| {
            if bands[i] && den[i] > 0.0 {
                libm::exp(num[i] / den[i]) as f32
            } else {
                v
            }
        })
        .collect()
}

/// The base erodibility `K` (m^(1 - 2m) / Myr) at which the reference
/// active-belt basin, [`REF_BASIN_M`] long from a channel head one cell of
/// `spacing_m` below the divide, reaches steady state in half of
/// `interval_myr`: its n = 1 response time `integral dx / (K A(x)^m)` with
/// Hack's law `A = HACK_KA x^HACK_H` (KINEMATIC-REPLAN 7.5: "K is set to
/// match T").
pub fn k_base_per_myr(interval_myr: f64, spacing_m: f64, m: f64) -> f64 {
    let p = 1.0 - HACK_H * m;
    let head = spacing_m.min(REF_BASIN_M);
    let integral = if p.abs() < 1e-9 {
        libm::log(REF_BASIN_M / head)
    } else {
        (libm::pow(REF_BASIN_M, p) - libm::pow(head, p)) / p
    } / libm::pow(HACK_KA, m);
    integral / (0.5 * interval_myr)
}

/// The odd box width, in cells, whose `SMOOTH_PASSES` passes at `spacing_m`
/// have the full width at half maximum nearest `width_m`.
pub fn smooth_box_cells(width_m: f64, spacing_m: f64) -> usize {
    let fwhm = |w: usize| {
        let cells2 = (w * w - 1) as f64;
        2.354_820_045 * (SMOOTH_PASSES as f64 * cells2 / 12.0).sqrt() * spacing_m
    };
    let mut best = 1;
    let mut w = 3;
    while fwhm(w) <= 2.0 * width_m {
        if (fwhm(w) - width_m).abs() < (fwhm(best) - width_m).abs() {
            best = w;
        }
        w += 2;
    }
    best
}

/// One box pass of `box_cells` along every row of `values` (rows of
/// `width`): each value the mean of the in-grid values in its window.
fn box_rows(values: &[f64], width: usize, box_cells: usize) -> Vec<f64> {
    let half = box_cells / 2;
    let mut out = vec![0.0f64; values.len()];
    par::fill_runs(
        &mut out,
        width,
        || vec![0.0f64; width + 1],
        |prefix, k, run| {
            let row = &values[k * width..(k + 1) * width];
            for (x, v) in row.iter().enumerate() {
                prefix[x + 1] = prefix[x] + v;
            }
            for (x, o) in run.iter_mut().enumerate() {
                let (lo, hi) = (x.saturating_sub(half), (x + half).min(width - 1));
                *o = (prefix[hi + 1] - prefix[lo]) / (hi - lo + 1) as f64;
            }
        },
    );
    out
}

fn transpose(values: &[f64], width: usize, height: usize) -> Vec<f64> {
    let mut out = vec![0.0f64; values.len()];
    for z in 0..height {
        for x in 0..width {
            out[x * height + z] = values[z * width + x];
        }
    }
    out
}

/// `values` smoothed by `SMOOTH_PASSES` passes of a `box_cells` box along
/// both axes, renormalised at the grid's edge.
pub fn smooth(grid: &Grid, values: &[f64], box_cells: usize) -> Vec<f64> {
    let (w, h) = (grid.width, grid.height);
    let mut v = values.to_vec();
    for _ in 0..SMOOTH_PASSES {
        v = box_rows(&v, w, box_cells);
    }
    let mut t = transpose(&v, w, h);
    for _ in 0..SMOOTH_PASSES {
        t = box_rows(&t, h, box_cells);
    }
    transpose(&t, h, w)
}

/// The pin-back correction of `eroded` to `body` on `land`: added to the
/// eroded height on land, it makes the result smoothed by `smooth` equal to
/// the body smoothed the same way (sea, where both agree, is untouched).
/// `PIN_PASSES` passes of `c += smooth(body - (eroded + c))`; the residual
/// left falls with each pass, fastest at the longest wavelengths.
pub fn pin_back(
    grid: &Grid,
    body: &[f64],
    eroded: &[f64],
    land: &[bool],
    box_cells: usize,
) -> Vec<f64> {
    let n = grid.cells();
    let mut c = vec![0.0f64; n];
    for _ in 0..PIN_PASSES {
        let residual: Vec<f64> = (0..n)
            .map(|i| {
                if land[i] {
                    body[i] - eroded[i] - c[i]
                } else {
                    0.0
                }
            })
            .collect();
        let s = smooth(grid, &residual, box_cells);
        for (ci, si) in c.iter_mut().zip(s) {
            *ci += si;
        }
    }
    c
}

/// The in-loop pin-back (plan 02.7-04, DEC-P25-09 point 3), the solver's
/// per-step correction (`erosion::run_corrected`): after each step's relief
/// limit, the adjustment on land is the post-step's own correction of that
/// step's surface to the body, [`pin_back`] (`PIN_PASSES` passes of
/// `c += smooth(body - (z + c))`, each `SMOOTH_PASSES` box passes a side),
/// applied in full, not relaxed. Each step corrects only what that step
/// moved, so the next step routes and incises the corrected surface; the
/// last step's correction leaves the run's end pinned to the body. One
/// pass per step would leave up to a step's erosion in the smoothed
/// difference at the middle wavelengths; four leave a sixteenth of it.
pub fn pin_step<'a>(
    grid: &'a Grid,
    body: &'a [f64],
    land: &'a [bool],
    box_cells: usize,
) -> impl FnMut(&[f64], &mut [f64]) + 'a {
    move |z, adjust| {
        let s = pin_back(grid, body, z, land, box_cells);
        for ((a, si), &l) in adjust.iter_mut().zip(s).zip(land) {
            if l {
                *a = si;
            }
        }
    }
}

/// The solver run of one preview stretch: plain (`Pin::Post`, corrected
/// after the run by `measure`) or with the in-loop pin-back (`pin_step`).
#[allow(clippy::too_many_arguments)]
fn solve(
    input: &PreviewInput,
    p: &PreviewParams,
    law: &StreamPower,
    forcing: &Forcing,
    schedule: &Schedule,
    slope: f64,
    body: &[f64],
    z0: &[f64],
) -> Outcome {
    let grid = input.grid;
    match p.pin {
        Pin::Post => erosion::run(&grid, law, forcing, schedule, slope, z0),
        Pin::Loop => {
            let box_cells = smooth_box_cells(p.smooth_km * 1000.0, grid.spacing_m);
            let mut step = pin_step(&grid, body, &input.land, box_cells);
            erosion::run_corrected(&grid, law, forcing, schedule, slope, z0, Some(&mut step))
        }
        Pin::LoopRebound => {
            let box_cells = smooth_box_cells(p.smooth_km * 1000.0, grid.spacing_m);
            let mut step = rebound_step(&grid, body, &input.land, forcing.fixed, box_cells, z0);
            erosion::run_corrected(&grid, law, forcing, schedule, slope, z0, Some(&mut step))
        }
    }
}

/// The Airy rebound share of an eroded load (DEC-P25-22): when erosion
/// removes a thickness of crust, isostasy returns `rho_c / rho_m` of it
/// (2,800 / 3,300 = 0.848, `stages::crust`'s densities) and the surface
/// drops by the rest.
pub const REBOUND_SHARE: f64 = crate::stages::crust::RHO_C / crate::stages::crust::RHO_M;

/// The rebound-limited in-loop pin-back (DEC-P25-22): [`pin_step`]'s
/// correction, kept where it lowers, but raising a cell by at most
/// `REBOUND_SHARE` times the step's net lowering (the surface at the step's
/// start minus its end, at least 0) smoothed over the pin-back's window.
///
/// - **Net lowering, not erosion:** erosion beyond what the cell's own
///   tectonic rate supplied in the step (erosion minus U dt). The kept
///   `uplift_rate` is a rock-uplift rate calibrated on measured exhumation
///   (the active and moderate classes, 1,000-5,000 and 50-300 m/Myr), which
///   already contains the isostatic response to erosion, so a belt at
///   steady state (erosion equal to U) earns no rebound; land with no rate
///   earns rebound on all of its erosion.
/// - **Smoothed, not the cell's own:** rebound is a regional flexural
///   response, and a cell's own incision is compensated over tens of km. A
///   per-cell cap would refill each valley by most of its own incision; the
///   smoothed cap lifts valleys and interfluves alike, so the mean surface
///   drops by `1 - REBOUND_SHARE` of the erosion and peaks rise, as Airy
///   isostasy does.
///
/// `z0` is the surface the run starts from. The step's erosion is its start
/// plus U dt minus its end, so erosion minus U dt, the net lowering, is the
/// start minus the end and needs no rate.
pub fn rebound_step<'a>(
    grid: &'a Grid,
    body: &'a [f64],
    land: &'a [bool],
    fixed: &'a [bool],
    box_cells: usize,
    z0: &[f64],
) -> impl FnMut(&[f64], &mut [f64]) + 'a {
    let mut inner = pin_step(grid, body, land, box_cells);
    let mut start = z0.to_vec();
    move |z, adjust| {
        inner(z, adjust);
        let lowered: Vec<f64> = (0..grid.cells())
            .map(|i| {
                if land[i] && !fixed[i] {
                    (start[i] - z[i]).max(0.0)
                } else {
                    0.0
                }
            })
            .collect();
        let cap = smooth(grid, &lowered, box_cells);
        for (i, a) in adjust.iter_mut().enumerate() {
            *a = a.min(REBOUND_SHARE * cap[i]);
            // The next step starts from this step's corrected surface.
            start[i] = z[i] + if fixed[i] { 0.0 } else { *a };
        }
    }
}

/// The preview's numbers over one setting's land (or all land).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettingPreview {
    pub cells: usize,
    /// Cells whose rate the what-if switches change.
    pub touched: usize,
    /// p50 and p90 of the rate the preview applies, m/Myr.
    pub rate: [f32; 2],
    /// Cells at the relief limit (steepest downhill step at
    /// `AT_LIMIT_SHARE` of it or more) at the end of the run.
    pub at_limit: usize,
    /// p50 and p90 of the local relief over the 10 km window, m: of the
    /// tectonic height and of the preview (after the pin-back).
    pub relief_tectonic: [f32; 2],
    pub relief_preview: [f32; 2],
    /// p50 and p90 of the erosion over the interval (start plus uplift minus
    /// the end, before the pin-back), m.
    pub erosion: [f32; 2],
    /// Share of the setting's erosion the relief limit did.
    pub limit_share: f64,
    /// p10, p50 and p90 of the pin-back correction, m.
    pub correction: [f32; 3],
    /// Cells draining at least `CHANNEL_MIN_CELLS` cells.
    pub channel: usize,
    /// Closed depressions (land cells below all eight neighbours) before and
    /// after the pin-back, those the pin-back created, and of them on
    /// channel cells.
    pub pits_before: usize,
    pub pits_after: usize,
    pub pits_created: usize,
    pub pits_created_channel: usize,
    /// Receivers higher than their donors: before the pin-back (routed over
    /// pits), created by it, and of those on channel cells.
    pub reversed_before: usize,
    pub reversed_created: usize,
    pub reversed_created_channel: usize,
    /// Pits on channel cells before and after the correction (the
    /// post-step, or the loop's last step).
    pub pits_before_channel: usize,
    pub pits_after_channel: usize,
    /// Receivers (of the solver's end surface) higher than their donors on
    /// the final surface: every reversed reach left, routed over or
    /// created, and of them on channel cells.
    pub reversed_after: usize,
    pub reversed_after_channel: usize,
    /// Sums over the setting, m: the height the relief limit removed over
    /// the run, and the positive parts of the in-loop correction (0 under
    /// `post`).
    pub limit_removed_sum: f64,
    pub correction_up_sum: f64,
    /// The tectonic uplift applied over the run, summed over the setting,
    /// m (beside `correction_up_sum`, the rebound under `loop_rebound`).
    pub uplift_sum: f64,
    /// p50 and p99 of |smoothed final surface - smoothed body| (the
    /// pin-back's smoothing), m.
    pub smoothed_diff: [f32; 2],
    /// Land the pin-back puts at or below 0 m (shown as sea).
    pub drowned: usize,
    /// Land in the active class and, of it, at steady state.
    pub active: usize,
    pub active_steady: usize,
    /// p50 and p90 of the rate over the erodibility, m/Myr, and its mean.
    pub u_over_k: [f32; 2],
    pub u_over_k_mean: f64,
    /// Spearman rank correlation of U/K and the preview's 10 km relief over
    /// the setting's uplifted land (rate above 0, off base level); 0 with
    /// fewer than 3 such cells.
    pub uk_relief_rho: f64,
    /// Cells in the lowest third of their 10 km window's range (after the
    /// pin-back): valleys at the window's scale.
    pub low_third: usize,
    /// Suture cells (`PreviewInput::suture`) and, of them, in the lowest
    /// third.
    pub suture: usize,
    pub suture_low_third: usize,
}

/// One preview run.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    pub what_if: WhatIf,
    /// The interval run, Myr, its steps, and the solver calls they took (a
    /// longer-interval run splits its steps where cells switch on).
    pub interval_myr: f64,
    pub steps: u32,
    pub segments: usize,
    /// p50 and p90 of the erosion rate (erosion over the interval) on craton
    /// and platform land with no uplift, m/Myr: quiet rock.
    pub quiet_m_myr: [f32; 2],
    /// Relief limit as a tangent, and the window it is measured over.
    pub limit_slope: f64,
    pub window_cells: usize,
    pub k_base_per_myr: f64,
    pub smooth_box_cells: usize,
    /// Where the pin-back ran.
    pub pin: Pin,
    /// The preview height after the pin-back (land), the tectonic height
    /// (sea), m.
    pub height: Vec<f32>,
    /// Land heights at the end of the solver before the pin-back (`post`)
    /// or before the last step's correction (`loop`), m.
    pub eroded: Vec<f32>,
    /// p90 over land of |smoothed result - smoothed body|, m.
    pub pin_residual_p90: f32,
    /// The largest local relief over the 10 km window on land, m: of the
    /// solver's surface (`eroded`) and of the final surface.
    pub window_relief_max_solver: f32,
    pub window_relief_max: f32,
    /// Bit 1 where a pit is left on the final surface, bit 2 a reversed
    /// reach (`SettingPreview::pits_after`, `reversed_after`); bit 4 where
    /// the correction created either.
    pub pin_marks: Vec<u8>,
    pub all: SettingPreview,
    pub settings: [SettingPreview; 6],
}

/// Nearest-rank quantiles of `values` (reordered); zeros when empty.
/// Ranks of `values` from 1, ties given their mean rank.
fn ranks(values: &[f32]) -> Vec<f64> {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|&a, &b| values[a].total_cmp(&values[b]).then(a.cmp(&b)));
    let mut r = vec![0.0f64; values.len()];
    let mut i = 0;
    while i < order.len() {
        let mut j = i;
        while j + 1 < order.len() && values[order[j + 1]] == values[order[i]] {
            j += 1;
        }
        for &k in &order[i..=j] {
            r[k] = (i + j) as f64 / 2.0 + 1.0;
        }
        i = j + 1;
    }
    r
}

/// Spearman rank correlation of `x` and `y`; 0 with fewer than 3 pairs or
/// a constant side.
fn spearman(x: &[f32], y: &[f32]) -> f64 {
    if x.len() < 3 {
        return 0.0;
    }
    let (rx, ry) = (ranks(x), ranks(y));
    let mean = (x.len() as f64 + 1.0) / 2.0;
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (a, b) in rx.iter().zip(&ry) {
        sxy += (a - mean) * (b - mean);
        sxx += (a - mean) * (a - mean);
        syy += (b - mean) * (b - mean);
    }
    if sxx > 0.0 && syy > 0.0 {
        sxy / (sxx * syy).sqrt()
    } else {
        0.0
    }
}

fn quantiles<const N: usize>(values: &mut [f32], qs: [f64; N]) -> [f32; N] {
    if values.is_empty() {
        return [0.0; N];
    }
    qs.map(|q| {
        let k = ((values.len() - 1) as f64 * q).round() as usize;
        *values.select_nth_unstable_by(k, f32::total_cmp).1
    })
}

/// Local relief of every land cell over the `window` x `window` cells
/// around it (sea at 0 m), m.
fn relief(grid: &Grid, z: &[f64], land: &[bool], window: usize) -> Vec<f32> {
    let (w, h) = (grid.width, grid.height);
    let half = window / 2;
    (0..grid.cells())
        .map(|i| {
            if !land[i] {
                return 0.0;
            }
            let (x, zz) = (i % w, i / w);
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for nz in zz.saturating_sub(half)..=(zz + half).min(h - 1) {
                for nx in x.saturating_sub(half)..=(x + half).min(w - 1) {
                    let v = z[nz * w + nx];
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
            (hi - lo) as f32
        })
        .collect()
}

/// Whether land cell `i` is below all its neighbours.
fn is_pit(grid: &Grid, z: &[f64], i: usize) -> bool {
    grid.neighbours(i).all(|(nb, _)| z[nb] > z[i])
}

/// Runs the preview on `input` with the solver settings of `p` and the
/// switches `what_if`.
pub fn run_preview(input: &PreviewInput, p: &PreviewParams, what_if: &WhatIf) -> Preview {
    let grid = input.grid;
    let uplift = input.uplift(what_if);
    let law = law_of(p, &grid);
    let slope = erosion::limit_slope(p.relief_10km_m, RELIEF_WINDOW_M, grid.spacing_m);
    let body = body_of(input);
    let out = solve(
        input,
        p,
        &law,
        &Forcing {
            uplift_m_myr: &uplift,
            erodibility: &input.erodibility,
            fixed: &input.fixed,
        },
        &Schedule {
            interval_myr: p.interval_myr,
            steps: p.steps,
        },
        slope,
        &body,
        &body,
    );
    let total_m = uplift
        .iter()
        .map(|&u| f64::from(u) * p.interval_myr)
        .collect();
    measure(
        input,
        p,
        what_if,
        Solved {
            uplift,
            total_m,
            body,
            out,
            k_per_myr: law.k_per_myr,
            slope,
            interval_myr: p.interval_myr,
            steps: p.steps,
            segments: 1,
        },
    )
}

/// The incision law of `p` on `grid`, its base K matched to `p`'s interval
/// (`k_base_per_myr`).
fn law_of(p: &PreviewParams, grid: &Grid) -> StreamPower {
    StreamPower {
        k_per_myr: k_base_per_myr(p.interval_myr, grid.spacing_m, p.m),
        m: p.m,
        n: p.n,
    }
}

/// The tectonic height on land, 0 m at sea: the body the solver starts from.
fn body_of(input: &PreviewInput) -> Vec<f64> {
    (0..input.grid.cells())
        .map(|i| {
            if input.land[i] {
                f64::from(input.height[i])
            } else {
                0.0
            }
        })
        .collect()
}

/// The time before the present from which each cell's rate applies in a
/// run of `interval_myr` (the longer-interval what-if, DEC-P25-19), Myr.
/// Land outside active belts takes its rate over the whole interval. An
/// active belt (collision land still in contact, `setting` collision, or a
/// cell whose rate is in the active class) takes it only over its own active
/// time: the last min(interval, its episode's time in contact) when it lies
/// in a collision episode still in contact (`contact_myr`), else the last
/// `ACTIVE_EPOCH_MYR` (the kept epoch); no uplift before.
pub fn on_time_myr(input: &PreviewInput, uplift: &[f32], interval_myr: f64) -> Vec<f64> {
    (0..input.grid.cells())
        .map(|i| {
            let active =
                usize::from(input.setting[i]) == COLLISION || uplift[i] >= ACTIVE_FLOOR_M_MYR;
            if !active {
                return interval_myr;
            }
            let own = if input.contact_myr[i] >= 0.0 {
                f64::from(input.contact_myr[i])
            } else {
                f64::from(ACTIVE_EPOCH_MYR)
            };
            own.min(interval_myr)
        })
        .collect()
}

/// The longer-interval what-if (DEC-P25-19, preview only): uplift and
/// erosion over `interval_myr` (longer than `p.interval_myr`), each cell's
/// rate applied from its `on_time_myr`. Erodibility is held at the base
/// run's: the base K stays matched to `p.interval_myr`, not to the longer
/// interval (`k_base_per_myr` scales with the interval and would cancel the
/// what-if). Steps: the last `p.interval_myr` in `p.steps` steps as the
/// base run, the time before it in equal steps of at most
/// `p.long_step_myr`. Each cell's switch-on time is snapped to the nearest
/// step boundary, and the solver runs once per stretch of steps over which
/// no cell switches on (`Preview::segments`), each from the last one's
/// heights.
pub fn run_preview_long(
    input: &PreviewInput,
    p: &PreviewParams,
    what_if: &WhatIf,
    interval_myr: f64,
) -> Preview {
    let grid = input.grid;
    let n = grid.cells();
    let uplift = input.uplift(what_if);
    let law = law_of(p, &grid);
    let slope = erosion::limit_slope(p.relief_10km_m, RELIEF_WINDOW_M, grid.spacing_m);
    let body = body_of(input);
    let fine = p.interval_myr.min(interval_myr);
    let early = interval_myr - fine;
    let early_steps = if early > 0.0 {
        libm::ceil(early / p.long_step_myr - 1e-9).max(1.0) as usize
    } else {
        0
    };
    let fine_steps = p.steps.max(1) as usize;
    // Step boundaries in Myr before the present, from the interval to 0.
    let mut bounds: Vec<f64> = (0..early_steps)
        .map(|k| interval_myr - early * k as f64 / early_steps as f64)
        .collect();
    bounds.extend((0..fine_steps).map(|k| fine - fine * k as f64 / fine_steps as f64));
    bounds.push(0.0);
    let total_steps = early_steps + fine_steps;
    // The first step each cell is uplifted in: its switch-on time snapped to
    // the nearest boundary.
    let on = on_time_myr(input, &uplift, interval_myr);
    let first: Vec<usize> = on
        .iter()
        .map(|&t| {
            let mut best = 0;
            for (k, &b) in bounds.iter().enumerate() {
                if (b - t).abs() < (bounds[best] - t).abs() {
                    best = k;
                }
            }
            best
        })
        .collect();
    let mut breaks: Vec<usize> = first.clone();
    breaks.extend([0, early_steps, total_steps]);
    breaks.sort_unstable();
    breaks.dedup();
    let mut z = body.clone();
    let mut removed = vec![0.0f64; n];
    let mut correction = vec![0.0f64; n];
    let mut correction_up = vec![0.0f64; n];
    let mut last: Option<Outcome> = None;
    let mut segments = 0;
    for pair in breaks.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a >= b || b > total_steps {
            continue;
        }
        let seg_uplift: Vec<f32> = (0..n)
            .map(|i| if first[i] <= a { uplift[i] } else { 0.0 })
            .collect();
        let out = solve(
            input,
            p,
            &law,
            &Forcing {
                uplift_m_myr: &seg_uplift,
                erodibility: &input.erodibility,
                fixed: &input.fixed,
            },
            &Schedule {
                interval_myr: bounds[a] - bounds[b],
                steps: (b - a) as u32,
            },
            slope,
            &body,
            &z,
        );
        for (r, o) in removed.iter_mut().zip(&out.limit_removed_m) {
            *r += o;
        }
        for i in 0..n {
            correction[i] += out.correction_m[i];
            correction_up[i] += out.correction_up_m[i];
        }
        z.clone_from(&out.height);
        last = Some(out);
        segments += 1;
    }
    let mut out = last.expect("a run has at least one step");
    out.limit_removed_m = removed;
    out.correction_m = correction;
    out.correction_up_m = correction_up;
    let total_m = (0..n)
        .map(|i| f64::from(uplift[i]) * bounds[first[i].min(total_steps)])
        .collect();
    measure(
        input,
        p,
        what_if,
        Solved {
            uplift,
            total_m,
            body,
            out,
            k_per_myr: law.k_per_myr,
            slope,
            interval_myr,
            steps: total_steps as u32,
            segments,
        },
    )
}

/// One solved run, for `measure`.
struct Solved {
    /// The rate applied (in the last step), m/Myr.
    uplift: Vec<f32>,
    /// Uplift over the run, m.
    total_m: Vec<f64>,
    body: Vec<f64>,
    out: Outcome,
    k_per_myr: f64,
    slope: f64,
    interval_myr: f64,
    steps: u32,
    segments: usize,
}

/// Whether each land cell lies in the lowest third of its `window` x
/// `window` cells' range of `z`.
fn low_third(grid: &Grid, z: &[f64], land: &[bool], window: usize) -> Vec<bool> {
    let (w, h) = (grid.width, grid.height);
    let half = window / 2;
    (0..grid.cells())
        .map(|i| {
            if !land[i] {
                return false;
            }
            let (x, zz) = (i % w, i / w);
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for nz in zz.saturating_sub(half)..=(zz + half).min(h - 1) {
                for nx in x.saturating_sub(half)..=(x + half).min(w - 1) {
                    let v = z[nz * w + nx];
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
            hi > lo && 3.0 * (z[i] - lo) < hi - lo
        })
        .collect()
}

/// The pin-back, relief and per-setting numbers of a solved run.
fn measure(input: &PreviewInput, p: &PreviewParams, what_if: &WhatIf, s: Solved) -> Preview {
    let grid = input.grid;
    let n = grid.cells();
    let uplift = &s.uplift;
    let base_uplift = input.uplift(&WhatIf::OFF);
    let slope = s.slope;
    let window = erosion::window_cells(RELIEF_WINDOW_M, grid.spacing_m);
    let body = &s.body;
    let out = &s.out;
    let box_cells = smooth_box_cells(p.smooth_km * 1000.0, grid.spacing_m);
    // The solver's surface, the correction the pin-back made and the final
    // surface: under `post` the run's end and the post-step's correction;
    // under `loop` the surface before the last step's correction and the
    // in-loop correction summed over the run.
    let (eroded, c, pinned): (&[f64], Vec<f64>, Vec<f64>) = match p.pin {
        Pin::Post => {
            let c = pin_back(&grid, body, &out.height, &input.land, box_cells);
            let pinned = (0..n)
                .map(|i| {
                    if input.land[i] {
                        out.height[i] + c[i]
                    } else {
                        0.0
                    }
                })
                .collect();
            (out.height.as_slice(), c, pinned)
        }
        Pin::Loop | Pin::LoopRebound => {
            let pinned = (0..n)
                .map(|i| if input.land[i] { out.height[i] } else { 0.0 })
                .collect();
            (out.uncorrected.as_slice(), out.correction_m.clone(), pinned)
        }
    };
    // The drainage of the solver's surface: the run's own under `post`;
    // under `loop` the run routed its corrected end, so it is routed here.
    let rerouted = (p.pin != Pin::Post).then(|| {
        let r = erosion::route(&grid, eroded, &input.fixed);
        let a = erosion::accumulate(&grid, &r);
        (r, a)
    });
    let (routing, area_m2): (&Routing, &[f64]) = match &rerouted {
        Some((r, a)) => (r, a),
        None => (&out.routing, &out.area_m2),
    };
    let smoothed_diff: Vec<f32> = {
        let sr = smooth(&grid, &pinned, box_cells);
        let sb = smooth(&grid, body, box_cells);
        (0..n).map(|i| (sr[i] - sb[i]).abs() as f32).collect()
    };
    let residual = {
        let mut r: Vec<f32> = (0..n)
            .filter(|&i| input.land[i])
            .map(|i| smoothed_diff[i])
            .collect();
        quantiles(&mut r, [0.9])[0]
    };
    let relief_t = relief(&grid, body, &input.land, window);
    let relief_p = relief(&grid, &pinned, &input.land, window);
    let relief_max = |r: &[f32]| r.iter().copied().fold(0.0f32, f32::max);
    let window_relief_max_solver = relief_max(&relief(&grid, eroded, &input.land, window));
    let window_relief_max = relief_max(&relief_p);
    let low = low_third(&grid, &pinned, &input.land, window);
    let channel_m2 = CHANNEL_MIN_CELLS * grid.spacing_m * grid.spacing_m;

    #[derive(Default)]
    struct Acc {
        s: SettingPreview,
        rate: Vec<f32>,
        relief_t: Vec<f32>,
        relief_p: Vec<f32>,
        erosion: Vec<f32>,
        correction: Vec<f32>,
        u_over_k: Vec<f32>,
        u_over_k_sum: f64,
        uplifted_uk: Vec<f32>,
        uplifted_relief: Vec<f32>,
        smoothed_diff: Vec<f32>,
        eroded_sum: f64,
        limit_sum: f64,
        correction_up_sum: f64,
    }
    let mut acc: [Acc; 7] = Default::default();
    let mut marks = vec![0u8; n];
    let mut quiet: Vec<f32> = Vec::new();
    for i in (0..n).filter(|&i| input.land[i]) {
        let u = uplift[i];
        // Erosion is what incision and the relief limit removed: start plus
        // uplift (and the in-loop correction) minus the end.
        let erosion_m = match p.pin {
            Pin::Post => body[i] + s.total_m[i] - eroded[i],
            Pin::Loop | Pin::LoopRebound => {
                body[i] + s.total_m[i] + out.correction_m[i] - out.height[i]
            }
        };
        let uplift_m = s.total_m[i];
        if usize::from(input.setting[i]) == CRATON && s.total_m[i] == 0.0 {
            quiet.push((erosion_m / s.interval_myr) as f32);
        }
        let uk = u / input.erodibility[i].max(1e-3);
        let channel = area_m2[i] >= channel_m2;
        let mut flags = SettingPreview {
            touched: usize::from(u != base_uplift[i]),
            ..SettingPreview::default()
        };
        let free = !input.fixed[i];
        if free {
            let steepest = grid
                .neighbours(i)
                .map(|(nb, d)| (eroded[i] - eroded[nb]) / d)
                .fold(f64::NEG_INFINITY, f64::max);
            flags.at_limit = usize::from(steepest >= AT_LIMIT_SHARE * slope);
            let (before, after) = (is_pit(&grid, eroded, i), is_pit(&grid, &pinned, i));
            flags.pits_before = usize::from(before);
            flags.pits_after = usize::from(after);
            flags.pits_created = usize::from(after && !before);
            flags.pits_created_channel = usize::from(after && !before && channel);
            flags.pits_before_channel = usize::from(before && channel);
            flags.pits_after_channel = usize::from(after && channel);
            let r = routing.receiver[i] as usize;
            if r != i {
                let up_before = eroded[r] > eroded[i];
                let up_after = pinned[r] > pinned[i];
                flags.reversed_before = usize::from(up_before);
                flags.reversed_created = usize::from(up_after && !up_before);
                flags.reversed_created_channel = usize::from(up_after && !up_before && channel);
                flags.reversed_after = usize::from(up_after);
                flags.reversed_after_channel = usize::from(up_after && channel);
            }
            if u >= ACTIVE_FLOOR_M_MYR {
                flags.active = 1;
                flags.active_steady =
                    usize::from(out.last_erosion_m_myr[i] >= STEADY_SHARE * f64::from(u));
            }
        }
        flags.channel = usize::from(channel);
        flags.drowned = usize::from(pinned[i] <= 0.0);
        marks[i] = u8::from(flags.pits_after == 1)
            | (u8::from(flags.reversed_after == 1) << 1)
            | (u8::from(flags.pits_created + flags.reversed_created > 0) << 2);
        for k in [0, 1 + usize::from(input.setting[i])] {
            let a = &mut acc[k];
            let s = &mut a.s;
            s.cells += 1;
            s.touched += flags.touched;
            s.at_limit += flags.at_limit;
            s.channel += flags.channel;
            s.pits_before += flags.pits_before;
            s.pits_after += flags.pits_after;
            s.pits_created += flags.pits_created;
            s.pits_created_channel += flags.pits_created_channel;
            s.reversed_before += flags.reversed_before;
            s.reversed_created += flags.reversed_created;
            s.reversed_created_channel += flags.reversed_created_channel;
            s.pits_before_channel += flags.pits_before_channel;
            s.pits_after_channel += flags.pits_after_channel;
            s.reversed_after += flags.reversed_after;
            s.reversed_after_channel += flags.reversed_after_channel;
            s.drowned += flags.drowned;
            s.active += flags.active;
            s.active_steady += flags.active_steady;
            s.low_third += usize::from(low[i]);
            s.suture += usize::from(input.suture[i]);
            s.suture_low_third += usize::from(input.suture[i] && low[i]);
            a.u_over_k.push(uk);
            a.u_over_k_sum += f64::from(uk);
            if u > 0.0 && free {
                a.uplifted_uk.push(uk);
                a.uplifted_relief.push(relief_p[i]);
            }
            a.rate.push(u);
            a.relief_t.push(relief_t[i]);
            a.relief_p.push(relief_p[i]);
            a.erosion.push(erosion_m as f32);
            a.correction.push(c[i] as f32);
            a.smoothed_diff.push(smoothed_diff[i]);
            a.eroded_sum += erosion_m.max(0.0);
            a.limit_sum += out.limit_removed_m[i];
            a.correction_up_sum += out.correction_up_m[i];
            a.s.uplift_sum += uplift_m;
        }
    }
    let finish = |mut a: Acc| {
        let mut s = a.s;
        s.rate = quantiles(&mut a.rate, [0.5, 0.9]);
        s.relief_tectonic = quantiles(&mut a.relief_t, [0.5, 0.9]);
        s.relief_preview = quantiles(&mut a.relief_p, [0.5, 0.9]);
        s.erosion = quantiles(&mut a.erosion, [0.5, 0.9]);
        s.correction = quantiles(&mut a.correction, [0.1, 0.5, 0.9]);
        s.u_over_k = quantiles(&mut a.u_over_k, [0.5, 0.9]);
        s.u_over_k_mean = a.u_over_k_sum / s.cells.max(1) as f64;
        s.uk_relief_rho = spearman(&a.uplifted_uk, &a.uplifted_relief);
        s.smoothed_diff = quantiles(&mut a.smoothed_diff, [0.5, 0.99]);
        s.limit_removed_sum = a.limit_sum;
        s.correction_up_sum = a.correction_up_sum;
        s.limit_share = if a.eroded_sum > 0.0 {
            (a.limit_sum / a.eroded_sum).min(1.0)
        } else {
            0.0
        };
        s
    };
    let mut it = acc.into_iter().map(finish);
    let all = it.next().unwrap_or_default();
    let settings: [SettingPreview; 6] = std::array::from_fn(|_| it.next().unwrap_or_default());
    debug_assert_eq!(SETTINGS.len(), settings.len());
    Preview {
        what_if: *what_if,
        interval_myr: s.interval_myr,
        steps: s.steps,
        segments: s.segments,
        quiet_m_myr: quantiles(&mut quiet, [0.5, 0.9]),
        limit_slope: slope,
        window_cells: window,
        k_base_per_myr: s.k_per_myr,
        smooth_box_cells: box_cells,
        pin: p.pin,
        height: (0..n)
            .map(|i| {
                if input.land[i] {
                    pinned[i] as f32
                } else {
                    input.height[i]
                }
            })
            .collect(),
        eroded: eroded.iter().map(|&v| v as f32).collect(),
        pin_residual_p90: residual,
        window_relief_max_solver,
        window_relief_max,
        pin_marks: marks,
        all,
        settings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fold bands 3 broad cells wide (2.4 km at 800 m, the 5 km fold train's
    /// half-wavelength) alternating 0.3 and 3 inside a strip, hard rock (0.15)
    /// beside it: the low-pass leaves the strip's geometric mean and no hatch
    /// in the 4 x 4 preview mean, and does not touch the hard rock.
    #[test]
    fn the_fold_bands_are_low_passed_before_the_preview_mean() {
        let cells = 96;
        let bands: Vec<bool> = (0..cells * cells).map(|i| i % cells < 64).collect();
        let k: Vec<f32> = (0..cells * cells)
            .map(|i| {
                let x = i % cells;
                if x >= 64 {
                    0.15
                } else if (x / 3) % 2 == 0 {
                    0.3
                } else {
                    3.0
                }
            })
            .collect();
        let mean4 = |k: &[f32], px: usize, pz: usize| {
            let mut s = 0.0f64;
            for z in 4 * pz..4 * pz + 4 {
                for x in 4 * px..4 * px + 4 {
                    s += libm::log(f64::from(k[z * cells + x]));
                }
            }
            libm::exp(s / 16.0)
        };
        // Preview cells wholly inside the strip, away from its edges.
        let spread = |k: &[f32]| {
            let v: Vec<f64> = (3..13).map(|px| mean4(k, px, 12)).collect();
            let (lo, hi) = v
                .iter()
                .fold((f64::INFINITY, 0.0f64), |(a, b), &x| (a.min(x), b.max(x)));
            hi / lo
        };
        let before = spread(&k);
        assert!(before > 1.5, "the hatch before: {before}");
        let low = lowpass_bands(&k, &bands, cells, 2.0);
        let after = spread(&low);
        // The hatch's log contrast falls to under a fifth.
        assert!(
            libm::log(after) < 0.2 * libm::log(before),
            "the hatch after: {after} (before {before})"
        );
        let centre = (0.3f64 * 3.0).sqrt();
        assert!((mean4(&low, 8, 12) / centre - 1.0).abs() < 0.1);
        for i in (0..cells * cells).filter(|&i| !bands[i]) {
            assert_eq!(low[i].to_bits(), k[i].to_bits());
        }
        assert_eq!(lowpass_bands(&k, &bands, cells, 0.0), k);
    }

    /// A synthetic island on a `side` grid at 3.2 km: a broad dome with a
    /// short ridge, a belt of each setting in bands.
    fn island(side: usize) -> PreviewInput {
        let grid = Grid {
            width: side,
            height: side,
            spacing_m: 3200.0,
        };
        let c = side as f64 / 2.0;
        let height: Vec<f32> = (0..side * side)
            .map(|i| {
                let (x, z) = ((i % side) as f64, (i / side) as f64);
                let (dx, dz) = (x - c, z - c);
                let r = (dx * dx + dz * dz).sqrt();
                let dome = 1800.0 - 60.0 * r;
                let ridge = 900.0 * libm::cos(x * 0.9) * libm::cos(z * 0.4);
                (dome + ridge.max(0.0)) as f32
            })
            .collect();
        let land: Vec<bool> = height.iter().map(|&h| h > 0.0).collect();
        let fixed = (0..side * side)
            .map(|i| {
                let (x, z) = (i % side, i / side);
                !land[i] || x == 0 || z == 0 || x + 1 == side || z + 1 == side
            })
            .collect();
        let setting: Vec<u8> = (0..side * side)
            .map(|i| ((i % side) * 6 / side) as u8)
            .collect();
        let rate = setting
            .iter()
            .map(|&s| [1500.0, 300.0, 0.0, 20.0, 0.0, 15.0][usize::from(s)])
            .collect();
        PreviewInput {
            grid,
            factor: 4,
            height,
            land,
            fixed,
            rate,
            erodibility: (0..side * side)
                .map(|i| 0.5 + (i % 7) as f32 * 0.25)
                .collect(),
            setting,
            contact_myr: vec![-1.0; side * side],
            suture: (0..side * side).map(|i| i % 11 == 0).collect(),
            event: vec![0; side * side],
        }
    }

    #[test]
    fn the_rank_correlation_reads_order_and_ties() {
        let x = [1.0f32, 2.0, 3.0, 4.0, 5.0];
        assert!((spearman(&x, &[10.0, 20.0, 30.0, 40.0, 50.0]) - 1.0).abs() < 1e-12);
        assert!((spearman(&x, &[5.0, 4.0, 3.0, 2.0, 1.0]) + 1.0).abs() < 1e-12);
        assert_eq!(ranks(&[3.0, 1.0, 3.0, 2.0]), vec![3.5, 1.0, 3.5, 2.0]);
        assert_eq!(spearman(&x, &[1.0; 5]), 0.0);
        assert_eq!(spearman(&x[..2], &x[..2]), 0.0);
    }

    #[test]
    fn the_long_run_at_the_base_interval_is_the_base_run() {
        let mut input = island(48);
        // Every active cell in contact longer than the interval: all cells
        // are uplifted from the start, one solver call, the same bytes.
        input.contact_myr.iter_mut().for_each(|c| *c = 40.0);
        let p = PreviewParams {
            steps: 10,
            ..PreviewParams::default()
        };
        let base = run_preview(&input, &p, &WhatIf::OFF);
        let long = run_preview_long(&input, &p, &WhatIf::OFF, p.interval_myr);
        assert_eq!(long.segments, 1);
        assert_eq!(base, long);
        assert!(base.all.suture > 0);
    }

    #[test]
    fn the_background_lifts_quiet_land_over_the_whole_longer_interval() {
        let input = island(48);
        let p = PreviewParams {
            steps: 10,
            long_step_myr: 5.0,
            ..PreviewParams::default()
        };
        let bg = WhatIf {
            background_m_myr: BACKGROUND_ON_M_MYR,
            relict_floor_m_myr: 0.0,
        };
        // Below the active class: craton and platform land is switched on
        // for the whole interval.
        let on = on_time_myr(&input, &input.uplift(&bg), 100.0);
        for i in (0..48 * 48).filter(|&i| usize::from(input.setting[i]) == CRATON) {
            assert_eq!(on[i], 100.0, "cell {i}");
        }
        let off = run_preview_long(&input, &p, &WhatIf::OFF, 100.0);
        let long = run_preview_long(&input, &p, &bg, 100.0);
        // No new switch-on time: the same steps and solver calls.
        assert_eq!((long.steps, long.segments), (off.steps, off.segments));
        assert_eq!(long.what_if, bg);
        let erosion = |r: &Preview| r.settings[CRATON].erosion[0];
        assert!(erosion(&long) > erosion(&off));
    }

    #[test]
    fn a_longer_interval_holds_k_and_limits_active_belts_to_their_own_time() {
        let mut input = island(48);
        let side = 48;
        // Collision land (setting 0, the first sixth of columns): half of it
        // in contact for 20 Myr, half in no episode still in contact.
        for i in 0..side * side {
            if input.setting[i] == 0 && (i / side) % 2 == 0 {
                input.contact_myr[i] = 20.0;
            }
        }
        let p = PreviewParams {
            steps: 10,
            long_step_myr: 5.0,
            ..PreviewParams::default()
        };
        let uplift = input.uplift(&WhatIf::OFF);
        let on = on_time_myr(&input, &uplift, 100.0);
        for i in 0..side * side {
            let want = match (input.setting[i], input.contact_myr[i] >= 0.0) {
                (0, true) => 20.0,
                (0, false) => 10.0,
                _ if uplift[i] >= ACTIVE_FLOOR_M_MYR => 10.0,
                _ => 100.0,
            };
            assert_eq!(on[i], want, "cell {i}");
        }
        let base = run_preview(&input, &p, &WhatIf::OFF);
        let long = run_preview_long(&input, &p, &WhatIf::OFF, 100.0);
        // K held at the base interval's, 90 Myr in 18 steps then the base 10.
        assert_eq!(long.k_base_per_myr, base.k_base_per_myr);
        assert_eq!(long.steps, 18 + 10);
        assert!(long.segments >= 3);
        // Quiet land erodes longer; active belts reach the same steady state.
        let quiet = |r: &Preview| r.settings[CRATON].erosion[0];
        assert!(quiet(&long) > quiet(&base));
        assert!(long.quiet_m_myr[0] >= 0.0 && long.quiet_m_myr[0] <= base.quiet_m_myr[0]);
    }

    #[test]
    fn the_base_erodibility_matches_half_the_interval() {
        // The reference basin's response time at that K is T / 2.
        let k = k_base_per_myr(10.0, 3200.0, 0.5);
        assert!((0.85..0.95).contains(&k), "K {k}");
        assert!((k_base_per_myr(20.0, 3200.0, 0.5) - k / 2.0).abs() < 1e-12);
        assert_eq!(smooth_box_cells(40_000.0, 3200.0), 11);
    }

    #[test]
    fn the_pin_back_leaves_the_smoothed_height_equal_to_the_body() {
        let input = island(96);
        let grid = input.grid;
        let n = grid.cells();
        let body: Vec<f64> = (0..n)
            .map(|i| {
                if input.land[i] {
                    f64::from(input.height[i])
                } else {
                    0.0
                }
            })
            .collect();
        // An eroded surface lower by a long-wavelength bowl (400 km) and a
        // short ripple.
        let eroded: Vec<f64> = (0..n)
            .map(|i| {
                if !input.land[i] {
                    return 0.0;
                }
                let (x, z) = ((i % 96) as f64 * 3.2, (i / 96) as f64 * 3.2);
                let long = 300.0 * (1.0 + libm::cos(x * std::f64::consts::TAU / 400.0));
                let short = 80.0 * libm::sin(z * std::f64::consts::TAU / 9.6);
                body[i] - long - short
            })
            .collect();
        let all_land = vec![true; n];
        let box_cells = smooth_box_cells(40_000.0, grid.spacing_m);
        // Everything land: the pinned smoothed height equals the body's to
        // well under 1 % of the long-wavelength difference (600 m).
        let land_body: Vec<f64> = (0..n)
            .map(|i| {
                let (x, z) = ((i % 96) as f64 * 3.2, (i / 96) as f64 * 3.2);
                1000.0 + 10.0 * x - 5.0 * z
            })
            .collect();
        let land_eroded: Vec<f64> = (0..n)
            .map(|i| {
                let (x, z) = ((i % 96) as f64 * 3.2, (i / 96) as f64 * 3.2);
                land_body[i]
                    - 300.0 * (1.0 + libm::cos(x * std::f64::consts::TAU / 400.0))
                    - 80.0 * libm::sin(z * std::f64::consts::TAU / 9.6)
            })
            .collect();
        let c = pin_back(&grid, &land_body, &land_eroded, &all_land, box_cells);
        let pinned: Vec<f64> = land_eroded.iter().zip(&c).map(|(e, c)| e + c).collect();
        let (sp, sb) = (
            smooth(&grid, &pinned, box_cells),
            smooth(&grid, &land_body, box_cells),
        );
        let worst = sp
            .iter()
            .zip(&sb)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f64::max);
        assert!(worst < 6.0, "smoothed result off the body by {worst} m");
        // The short ripple survives the pin-back.
        let ripple = (0..n)
            .map(|i| (pinned[i] - land_body[i]).abs())
            .fold(0.0, f64::max);
        assert!(ripple > 40.0);
        // On the island the correction stays on land and narrows the gap.
        let c = pin_back(&grid, &body, &eroded, &input.land, box_cells);
        let pinned: Vec<f64> = (0..n)
            .map(|i| if input.land[i] { eroded[i] + c[i] } else { 0.0 })
            .collect();
        let gap = |a: &[f64]| {
            let s = smooth(&grid, a, box_cells);
            let sb = smooth(&grid, &body, box_cells);
            (0..n)
                .filter(|&i| input.land[i])
                .map(|i| (s[i] - sb[i]).abs())
                .fold(0.0, f64::max)
        };
        assert!(gap(&pinned) < 0.1 * gap(&eroded));
    }

    #[test]
    fn one_and_many_threads_give_identical_previews() {
        let input = island(80);
        let what_if = WhatIf {
            background_m_myr: BACKGROUND_ON_M_MYR,
            relict_floor_m_myr: RELICT_FLOOR_ON_M_MYR,
        };
        for pin in [Pin::Post, Pin::Loop, Pin::LoopRebound] {
            let p = PreviewParams {
                steps: 12,
                pin,
                ..PreviewParams::default()
            };
            crate::par::set_threads(1);
            let one = run_preview(&input, &p, &what_if);
            crate::par::set_threads(4);
            let many = run_preview(&input, &p, &what_if);
            crate::par::set_threads(1);
            let bytes = |v: &Preview| -> Vec<u8> {
                v.height
                    .iter()
                    .chain(&v.eroded)
                    .flat_map(|h| h.to_le_bytes())
                    .collect()
            };
            assert_eq!(bytes(&one), bytes(&many), "pin {}", pin.name());
            assert_eq!(one, many);
            assert_eq!(one.pin, pin);
            // The switches touch craton and relict land only.
            assert!(one.settings[CRATON].touched > 0);
            assert_eq!(one.settings[0].touched, 0);
            assert!(one.all.cells > 0 && one.all.at_limit > 0);
            // The solver's surface meets the relief limit under either pin.
            assert!(
                one.window_relief_max_solver <= p.relief_10km_m as f32 + 0.01,
                "pin {}: {} m",
                pin.name(),
                one.window_relief_max_solver
            );
        }
        assert_eq!(what_if.name(), "both");
        assert_eq!(PreviewParams::default().pin, Pin::Post);
    }

    /// A tilted plane rising 10 m/km from a sea row at z = 0, with a
    /// long-wavelength body bump gentler than the tilt (no closed
    /// depression), every cell craton land with a small uplift.
    fn tilted_plane(side: usize) -> PreviewInput {
        let grid = Grid {
            width: side,
            height: side,
            spacing_m: 3200.0,
        };
        let height: Vec<f32> = (0..side * side)
            .map(|i| {
                let (x, z) = ((i % side) as f64 * 3.2, (i / side) as f64 * 3.2);
                if i / side == 0 {
                    return -100.0;
                }
                let tau = std::f64::consts::TAU;
                let bump = 150.0 * libm::cos(x * tau / 200.0) * libm::cos(z * tau / 300.0);
                (10.0 * z + 200.0 + bump) as f32
            })
            .collect();
        let land: Vec<bool> = height.iter().map(|&h| h > 0.0).collect();
        let fixed = (0..side * side)
            .map(|i| {
                let (x, z) = (i % side, i / side);
                !land[i] || x == 0 || z == 0 || x + 1 == side || z + 1 == side
            })
            .collect();
        PreviewInput {
            grid,
            factor: 4,
            height,
            land,
            fixed,
            rate: vec![20.0; side * side],
            erodibility: vec![1.0; side * side],
            setting: vec![CRATON as u8; side * side],
            contact_myr: vec![-1.0; side * side],
            suture: vec![false; side * side],
            event: vec![0; side * side],
        }
    }

    #[test]
    fn a_tilted_plane_with_a_long_body_bump_keeps_no_reversed_reach_in_the_loop() {
        let input = tilted_plane(96);
        let p = PreviewParams {
            steps: 25,
            pin: Pin::Loop,
            ..PreviewParams::default()
        };
        let looped = run_preview(&input, &p, &WhatIf::OFF);
        assert_eq!(looped.pin, Pin::Loop);
        let a = &looped.all;
        assert!(a.channel > 0 && a.correction[1] > 0.0);
        assert_eq!(a.reversed_after, 0, "reversed reaches left");
        assert_eq!(a.pits_after, 0, "pits left");
        assert_eq!(a.drowned, 0);
        // The same run with the post-step corrects the same land once.
        let post = run_preview(
            &input,
            &PreviewParams {
                pin: Pin::Post,
                ..p.clone()
            },
            &WhatIf::OFF,
        );
        assert_eq!(post.all.cells, a.cells);
        assert!(post.all.correction[1] > 0.0);
    }

    #[test]
    fn rebound_raises_only_by_its_share_of_the_smoothed_lowering() {
        let input = tilted_plane(48);
        let grid = input.grid;
        let n = grid.cells();
        let box_cells = smooth_box_cells(40_000.0, grid.spacing_m);
        let z0 = body_of(&input);
        let free = |i: usize| input.land[i] && !input.fixed[i];
        // Lowered by 100 m since the step's start, 1 km under the body: the
        // raise is the rebound share of the smoothed lowering, not the gap.
        let body: Vec<f64> = (0..n)
            .map(|i| if input.land[i] { z0[i] + 1000.0 } else { 0.0 })
            .collect();
        let z: Vec<f64> = (0..n)
            .map(|i| if free(i) { z0[i] - 100.0 } else { z0[i] })
            .collect();
        let lowered: Vec<f64> = (0..n).map(|i| if free(i) { 100.0 } else { 0.0 }).collect();
        let cap = smooth(&grid, &lowered, box_cells);
        let mut step = rebound_step(&grid, &body, &input.land, &input.fixed, box_cells, &z0);
        let mut adj = vec![0.0f64; n];
        step(&z, &mut adj);
        for i in (0..n).filter(|&i| free(i)) {
            assert!(
                adj[i] > 0.0 && adj[i] <= REBOUND_SHARE * cap[i] + 1e-9,
                "cell {i}"
            );
        }
        let mid = 24 * 48 + 24;
        assert!(
            (adj[mid] - REBOUND_SHARE * 100.0).abs() < 1.0,
            "{}",
            adj[mid]
        );
        assert!((REBOUND_SHARE - 2800.0 / 3300.0).abs() < 1e-12);
        // Standing above the body, the surface is lowered in full: the
        // pin-back's own correction.
        let low_body: Vec<f64> = (0..n)
            .map(|i| if input.land[i] { z0[i] - 500.0 } else { 0.0 })
            .collect();
        let mut step = rebound_step(&grid, &low_body, &input.land, &input.fixed, box_cells, &z0);
        let mut plain = pin_step(&grid, &low_body, &input.land, box_cells);
        let (mut a, mut b) = (vec![0.0f64; n], vec![0.0f64; n]);
        step(&z0, &mut a);
        plain(&z0, &mut b);
        assert!(a[mid] < -100.0);
        assert_eq!(a, b);
    }

    #[test]
    fn rebound_raises_less_than_the_loop() {
        let input = island(96);
        let run = |pin| {
            run_preview(
                &input,
                &PreviewParams {
                    steps: 25,
                    pin,
                    ..PreviewParams::default()
                },
                &WhatIf::OFF,
            )
        };
        let (looped, rebound) = (run(Pin::Loop), run(Pin::LoopRebound));
        assert_eq!(rebound.pin, Pin::LoopRebound);
        assert!(rebound.all.correction_up_sum > 0.0);
        assert!(rebound.all.correction_up_sum < looped.all.correction_up_sum);
        assert!(rebound.all.at_limit <= looped.all.at_limit);
        assert!(rebound.window_relief_max_solver <= 1500.01);
    }

    #[test]
    fn the_loop_leaves_the_smoothed_height_equal_to_the_body() {
        let input = island(96);
        let p = PreviewParams {
            steps: 50,
            pin: Pin::Loop,
            ..PreviewParams::default()
        };
        let looped = run_preview(&input, &p, &WhatIf::OFF);
        let post = run_preview(
            &input,
            &PreviewParams {
                pin: Pin::Post,
                ..p.clone()
            },
            &WhatIf::OFF,
        );
        // The 40 km smoothed height is the body's to within a few metres
        // under the loop, against kilometres of correction, and no worse
        // than after the post-step. (The p99 is set by a few specks of
        // fast collision land among the sea at the island's west edge.)
        let (l, q) = (&looped.all, &post.all);
        assert!(
            l.smoothed_diff[0] < 3.0,
            "loop p50 {} m",
            l.smoothed_diff[0]
        );
        assert!(
            l.smoothed_diff[1] < 15.0,
            "loop p99 {} m",
            l.smoothed_diff[1]
        );
        assert!(
            l.correction[2] > 1000.0,
            "loop correction p90 {}",
            l.correction[2]
        );
        assert!(l.smoothed_diff[1] <= q.smoothed_diff[1]);
        for s in &looped.settings[1..] {
            assert!(s.smoothed_diff[1] < 10.0, "p99 {} m", s.smoothed_diff[1]);
        }
    }

    #[test]
    fn negative_rates_clamp_and_the_switches_lift_only_their_settings() {
        let mut input = island(24);
        // Rift floors carry negative rates; the preview clamps them at 0.
        input.rate.iter_mut().for_each(|r| *r -= 100.0);
        let both = WhatIf {
            background_m_myr: 12.25,
            relict_floor_m_myr: 50.0,
        };
        let u = input.uplift(&both);
        for i in (0..input.grid.cells()).filter(|&i| !input.fixed[i]) {
            assert!(u[i] >= 0.0);
            match usize::from(input.setting[i]) {
                CRATON => assert!((u[i] - input.rate[i].max(0.0) - 12.25).abs() < 1e-4),
                RELICT => assert!(u[i] >= 50.0),
                _ => assert_eq!(u[i], input.rate[i].max(0.0)),
            }
        }
        let p = PreviewParams::default();
        assert_eq!(p.validate(), Ok(()));
        assert!(
            PreviewParams {
                steps: 0,
                ..p.clone()
            }
            .validate()
            .is_err()
        );
    }
}
