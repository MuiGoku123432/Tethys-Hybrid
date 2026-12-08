//! The tectonic relief cap (plan 02.7-06; KINEMATIC-REPLAN 7.1, 7.2 item 4,
//! 7.4 Q5). Until Phase 3 erosion runs, the game shows the tectonic height
//! directly, so local relief above the belt body is capped in the tectonic
//! height; the preview (and later Phase 3) limits relief by threshold slopes
//! instead. When Phase 3 erosion runs, the cap retires: `relief.cap = legacy`
//! is that one switch.
//!
//! Its settings are world-only fields of the `relief` section
//! ([`CAP_FIELDS`], [`ReliefCapParams`]): the per-tile relief stage refuses
//! them, `world::WorldConfig::resolve` takes them out before the broad stages
//! resolve the rest. Their canonical bytes enter the world key (the
//! `broad_relief_cap` stage) and the broad tiles' parameter hash only when
//! `relief.cap` is not `legacy`, so every legacy key and file stays; the
//! default is `on` under the proportional history and `legacy` elsewhere
//! (below).
//!
//! The rule (`relief.cap = on`), on the broad pass's height (after uplift's
//! folds, relief's age smoothing and noise):
//! - **Body:** the surface (land, sea at sea level) smoothed by three box
//!   passes whose full width at half maximum is `cap_body_m` (40 km, the
//!   preview's pin-back body, `world::preview::smooth_box_cells`).
//! - **Local relief above the body:** the surface minus the body. Its floor is
//!   the least of it over the land cells of the `cap_window_m` window around
//!   each cell (10 km, the preview's relief window, `erosion::window_cells`),
//!   so the floor follows the body's slope and the body's own rise is never
//!   counted.
//! - **Land away from the sea only (plan 02.7-07, DEC-P25-25):** neither the
//!   sea nor the coastal strip is ever the floor. Only land at least one
//!   window's width (`cap_window_m`, 10 km: two window radii on the floor
//!   grid, a box) from any sea cell counts. With the sea alone left out (the
//!   first try), the low land at the shore still set the floor: a high coast
//!   falls to sea level through a few kilometres of land at the 800 m cell,
//!   and seed 7104 still lost 8,004 km3, 97 % of it within 10 km of the sea
//!   (`02.7-RIFTS.md`). So a high coast (a cliffed active margin) is measured
//!   only against land behind it and is not cut back toward the sea, while
//!   inland relief is capped as before. A window with no such land (within
//!   about 5 km of the sea, small islands, the open sea) has nothing to cap;
//!   its floor level is set `cap_relief_m` above the body, so wherever the
//!   floor level's B-spline reads it, it can only raise the level and lower
//!   less.
//! - **The floor level** `body + floor` is computed on a grid of
//!   [`FLOOR_FACTOR`] x [`FLOOR_FACTOR`] broad cells (1.6 km at the 800 m broad
//!   cell: the body from their mean, the floor from their lowest land cell)
//!   and kept as the `relief_cap_floor` world sidecar, so the broad tiles and
//!   the regions (400 m) cap against the same level, sampled by the cubic
//!   B-spline at their own cells.
//! - **The cap:** a land cell's height above the floor level, x, passes
//!   untouched up to the knee `cap_knee_m` (1,000 m); above it the surplus is
//!   removed smoothly, `knee + (cap - knee) tanh((x - knee) / (cap - knee))`,
//!   so no cell stands more than `cap_relief_m` (1,500 m) above the floor
//!   level. Measured over 10 km windows at the broad cell, the floor level's
//!   B-spline from the 1.6 km grid can let steep relief overshoot a little
//!   (under a tenth on a synthetic belt with 3 km folds). The surplus is removed, never moved into the body or a
//!   neighbour; no cell is raised; land is never lowered below sea level; sea
//!   cells are untouched.
//!
//! **Fold relief and the cap:** uplift's fold relief enters the height in the
//! relief stage (crest-to-trough `relief.fold_amplitude_m`, 800 m on young
//! belts) before the cap, so folds count toward local relief like the noise
//! and the age-smoothed body flanks; the cap reads only the final height and
//! cuts what stands above the knee, folds included. A young fold train alone
//! (800 m) stays under the knee; the cap binds where folds ride on steep
//! relief or other relief.
//!
//! Output is the same for any thread count: the body's sums are exact
//! (`grid::exact_box_sum`), the minimum is exact, and every cell is capped on
//! its own.
//!
//! **Default:** `on` under the proportional history (`--preset breathe`,
//! DEC-P25-25; [`section_in_force`]), written into the section before it is
//! resolved, so those worlds take the key of `relief.cap = on` spelled out;
//! `legacy` on legacy and kinematic worlds, whose keys stay.

use serde::{Deserialize, Serialize};

use crate::erosion;
use crate::grid::{bspline_weights, clamped_blend, exact_box_sum};
use crate::par;
use crate::params::{ParamError, resolve_section};
use crate::pipeline::Sidecar;
use crate::world::preview::smooth_box_cells;

/// The section the cap's fields live in (world-only fields of `relief`).
pub const RELIEF_SECTION: &str = "relief";
/// The world-only fields of the `relief` section.
pub const CAP_FIELDS: [&str; 5] = [
    "cap",
    "cap_relief_m",
    "cap_window_m",
    "cap_body_m",
    "cap_knee_m",
];
/// Code version of the cap, its stage entry in the world key (3: the floor
/// over land away from the sea, plan 02.7-07; 2 was land only).
pub const RELIEF_CAP_CODE_VERSION: u32 = 3;
/// Name of the floor level's world sidecar.
pub const RELIEF_CAP_SIDECAR: &str = "relief_cap_floor";
/// Broad cells a side per cell of the floor grid.
pub const FLOOR_FACTOR: usize = 2;
/// Box passes of the body's smoothing (as the preview's).
const BODY_PASSES: usize = 3;
/// Layout version of the sidecar's payload.
const SIDECAR_LAYOUT: u32 = 1;

/// The cap's fields as they are in force for `history`: under the
/// proportional history (`--preset breathe`) a section that does not name
/// `cap` takes `on` (DEC-P25-25), written into the section before it is
/// resolved, so the world key moves to that of `relief.cap = on` spelled
/// out; a named value stays, so `--set relief.cap=legacy` gives back the
/// uncapped height and key. Legacy and kinematic worlds keep the fields as
/// given (legacy by default).
pub fn section_in_force(
    fields: Option<&serde_json::Value>,
    history: &crate::stages::tectonics::HistoryParams,
) -> Option<serde_json::Value> {
    use crate::stages::tectonics::Contact;
    let mut fields = fields.cloned();
    if history.contact == Contact::Proportional {
        match &mut fields {
            None => fields = Some(serde_json::json!({ "cap": "on" })),
            Some(serde_json::Value::Object(map)) if !map.contains_key("cap") => {
                map.insert("cap".to_owned(), serde_json::json!("on"));
            }
            // Fields naming the cap, or not an object (refused when they are
            // resolved), stay as given.
            Some(_) => {}
        }
    }
    fields
}

/// Whether the tectonic height's local relief is capped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cap {
    /// Today's height, bit for bit.
    #[default]
    Legacy,
    /// Local relief above the body capped (the module's rule).
    On,
}

/// The cap's world-only fields of the `relief` section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ReliefCapParams {
    /// `legacy` (default) or `on`.
    pub cap: Cap,
    /// Local relief above the floor of a window is held under this, m real
    /// (KINEMATIC-REPLAN 7.4 Q5: 1,500 m per 10 km, the findings' cap).
    pub cap_relief_m: f64,
    /// Side of the window the floor is taken over, m.
    pub cap_window_m: f64,
    /// Full width at half maximum of the body's smoothing, m.
    pub cap_body_m: f64,
    /// Height above the floor passed untouched, m; the surplus above it is
    /// removed smoothly toward `cap_relief_m`.
    pub cap_knee_m: f64,
}

impl Default for ReliefCapParams {
    fn default() -> Self {
        Self {
            cap: Cap::Legacy,
            cap_relief_m: 1500.0,
            cap_window_m: 10_000.0,
            cap_body_m: 40_000.0,
            cap_knee_m: 1000.0,
        }
    }
}

impl ReliefCapParams {
    /// Whether the cap is off (today's height).
    pub fn is_legacy(&self) -> bool {
        self.cap == Cap::Legacy
    }

    /// The cap's fields `fields` (an object holding only `CAP_FIELDS`, or
    /// none) over the defaults, checked, with their canonical bytes.
    pub fn resolve(
        fields: Option<&serde_json::Value>,
    ) -> Result<(ReliefCapParams, Vec<u8>), ParamError> {
        let (p, bytes): (ReliefCapParams, Vec<u8>) = resolve_section(fields, RELIEF_SECTION)?;
        p.validate()?;
        Ok((p, bytes))
    }

    /// Checks every field's range.
    pub fn validate(&self) -> Result<(), ParamError> {
        let check = |field: &str, ok: bool, range: &str| {
            if ok {
                Ok(())
            } else {
                Err(ParamError {
                    field: format!("{RELIEF_SECTION}.{field}"),
                    message: format!("must be {range}"),
                })
            }
        };
        check(
            "cap_relief_m",
            (200.0..=5000.0).contains(&self.cap_relief_m),
            "in 200..=5000",
        )?;
        check(
            "cap_window_m",
            (2000.0..=50_000.0).contains(&self.cap_window_m),
            "in 2000..=50000",
        )?;
        check(
            "cap_body_m",
            (10_000.0..=200_000.0).contains(&self.cap_body_m),
            "in 10000..=200000",
        )?;
        check(
            "cap_knee_m",
            self.cap_knee_m >= 0.0 && self.cap_knee_m < self.cap_relief_m,
            "at least 0 and below cap_relief_m",
        )
    }
}

/// The floor level the cap reads: body plus the floor of the local relief
/// above it, on a grid of `factor` x `factor` broad cells.
#[derive(Debug, Clone, PartialEq)]
pub struct Floor {
    pub factor: usize,
    /// Floor cells a side.
    pub side: usize,
    /// Row-major, m.
    pub values: Vec<f32>,
}

impl Floor {
    /// The floor level at broad-cell coordinate (`u`, `v`) (broad cell `i`'s
    /// centre at `i`) by the uniform cubic B-spline over the 4 x 4 nearest
    /// floor cells (taps past the edge reuse the edge cell), each separable
    /// pass clamped to its taps' range, rows first. Depends only on the
    /// position.
    pub fn at(&self, u: f64, v: f64) -> f64 {
        let f = self.factor as f64;
        let last = self.side as i64 - 1;
        let taps = |c: f64| {
            let q = (c + 0.5) / f - 0.5;
            let base = q.floor();
            let b = base as i64;
            (
                [b - 1, b, b + 1, b + 2].map(|k| k.clamp(0, last) as usize),
                bspline_weights(q - base),
            )
        };
        let (ix, wx) = taps(u);
        let (iz, wz) = taps(v);
        let rows =
            iz.map(|r| clamped_blend(ix.map(|c| f64::from(self.values[r * self.side + c])), &wx));
        clamped_blend(rows, &wz)
    }

    /// The floor as the world sidecar keyed `key`: layout, factor and side
    /// (u32 each), then the values (f32), little-endian.
    pub fn sidecar(&self, key: [u8; 32]) -> Sidecar {
        let mut payload = Vec::with_capacity(12 + 4 * self.values.len());
        for v in [SIDECAR_LAYOUT, self.factor as u32, self.side as u32] {
            payload.extend_from_slice(&v.to_le_bytes());
        }
        for v in &self.values {
            payload.extend_from_slice(&v.to_le_bytes());
        }
        Sidecar {
            name: RELIEF_CAP_SIDECAR.to_owned(),
            key,
            payload,
        }
    }

    /// Reads the floor back from its sidecar.
    pub fn from_sidecar(sidecar: &Sidecar) -> Result<Floor, String> {
        let p = &sidecar.payload;
        let word = |i: usize| -> Result<u32, String> {
            p.get(4 * i..4 * i + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .ok_or_else(|| "relief_cap_floor: truncated header".to_owned())
        };
        if word(0)? != SIDECAR_LAYOUT {
            return Err(format!("relief_cap_floor: unknown layout {}", word(0)?));
        }
        let (factor, side) = (word(1)? as usize, word(2)? as usize);
        if factor == 0 || p.len() != 12 + 4 * side * side {
            return Err("relief_cap_floor: payload does not match its side".to_owned());
        }
        let values = p[12..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        Ok(Floor {
            factor,
            side,
            values,
        })
    }
}

/// Box mean of `values` (`w` x `w`) over the (2 `radius` + 1)^2 window,
/// clipped at the grid's edge, from exact sums.
fn box_mean(values: &[f64], w: usize, radius: usize) -> Vec<f64> {
    let sums = exact_box_sum(values, w, w, radius);
    let span = |i: usize| ((i + radius + 1).min(w) - i.saturating_sub(radius)) as f64;
    sums.iter()
        .enumerate()
        .map(|(i, &s)| s / (span(i % w) * span(i / w)))
        .collect()
}

/// Least of `values` (`w` x `w`) over the (2 `radius` + 1)^2 window, clipped
/// at the grid's edge: rows, then columns.
fn box_min(values: &[f64], w: usize, radius: usize) -> Vec<f64> {
    let rows = par::map_ranges(w, |range| {
        let mut out = Vec::with_capacity(range.len() * w);
        for z in range {
            let row = &values[z * w..(z + 1) * w];
            for x in 0..w {
                let (lo, hi) = (x.saturating_sub(radius), (x + radius + 1).min(w));
                out.push(row[lo..hi].iter().copied().fold(f64::INFINITY, f64::min));
            }
        }
        out
    });
    par::map_ranges(w, |range| {
        let mut out = Vec::with_capacity(range.len() * w);
        for z in range {
            let (lo, hi) = (z.saturating_sub(radius), (z + radius + 1).min(w));
            for x in 0..w {
                out.push(
                    (lo..hi)
                        .map(|r| rows[r * w + x])
                        .fold(f64::INFINITY, f64::min),
                );
            }
        }
        out
    })
}

/// The floor level of `height` (`cells` x `cells` broad cells of `mpc`
/// metres, sea level `sea`) under `p`: body plus the floor of the local
/// relief above it, on the [`FLOOR_FACTOR`] grid.
pub fn floor_of(height: &[f32], cells: usize, mpc: f64, sea: f32, p: &ReliefCapParams) -> Floor {
    let (blocks, body) = blocks_and_body(height, cells, mpc, sea, p);
    let side = cells.div_ceil(FLOOR_FACTOR);
    let spacing = mpc * FLOOR_FACTOR as f64;
    let window = erosion::window_cells(p.cap_window_m, spacing) / 2;
    // Floor cells within one window's width of a cell holding sea: the
    // coastal strip, which never sets the floor (the module's rule).
    let sea_held: Vec<f64> = blocks
        .iter()
        .map(|b| if b.2 { -1.0 } else { 0.0 })
        .collect();
    let coastal = box_min(&sea_held, side, 2 * window);
    // A floor cell with no land, or in the coastal strip, holds infinity, so
    // only land away from the sea is ever the floor of a window.
    let above: Vec<f64> = blocks
        .iter()
        .zip(&body)
        .zip(&coastal)
        .map(|((b, &m), &c)| if c < 0.0 { f64::INFINITY } else { b.1 - m })
        .collect();
    let floor = box_min(&above, side, window);
    Floor {
        factor: FLOOR_FACTOR,
        side,
        values: body
            .iter()
            .zip(&floor)
            .map(|(&b, &m)| {
                // A window with no land: nothing to cap (the module's rule).
                let m = if m.is_finite() { m } else { p.cap_relief_m };
                (b + m) as f32
            })
            .collect(),
    }
}

/// The body alone (the surface smoothed over `cap_body_m`) on the floor
/// grid, in the floor's layout: what the local relief is measured above.
pub fn body_of(height: &[f32], cells: usize, mpc: f64, sea: f32, p: &ReliefCapParams) -> Floor {
    let (_, body) = blocks_and_body(height, cells, mpc, sea, p);
    Floor {
        factor: FLOOR_FACTOR,
        side: cells.div_ceil(FLOOR_FACTOR),
        values: body.iter().map(|&b| b as f32).collect(),
    }
}

/// The mean surface (land, sea at `sea`), the lowest land (infinity where
/// none) and whether any is sea, of each floor cell's broad cells, and the
/// body: the means
/// smoothed by `BODY_PASSES` box passes whose full width at half maximum is
/// `cap_body_m`.
fn blocks_and_body(
    height: &[f32],
    cells: usize,
    mpc: f64,
    sea: f32,
    p: &ReliefCapParams,
) -> (Vec<(f64, f64, bool)>, Vec<f64>) {
    let f = FLOOR_FACTOR;
    let side = cells.div_ceil(f);
    let surface = |x: usize, z: usize| f64::from(height[z * cells + x].max(sea));
    // Mean surface, lowest land and whether any sea, of each floor cell's
    // broad cells.
    let blocks = par::map_ranges(side, |range| {
        let mut out = Vec::with_capacity(range.len() * side);
        for bz in range {
            for bx in 0..side {
                let (mut sum, mut low, mut n, mut wet) = (0.0f64, f64::INFINITY, 0usize, false);
                for z in bz * f..((bz + 1) * f).min(cells) {
                    for x in bx * f..((bx + 1) * f).min(cells) {
                        let s = surface(x, z);
                        sum += s;
                        if height[z * cells + x] > sea {
                            low = low.min(s);
                        } else {
                            wet = true;
                        }
                        n += 1;
                    }
                }
                out.push((sum / n as f64, low, wet));
            }
        }
        out
    });
    let spacing = mpc * f as f64;
    let radius = smooth_box_cells(p.cap_body_m, spacing) / 2;
    let mut body: Vec<f64> = blocks.iter().map(|b| b.0).collect();
    for _ in 0..BODY_PASSES {
        body = box_mean(&body, side, radius);
    }
    (blocks, body)
}

/// Height `h` capped against floor level `floor` (sea level `sea`): see the
/// module's rule. Sea cells and land within the knee are returned as given.
pub fn capped(h: f32, floor: f64, sea: f32, p: &ReliefCapParams) -> f32 {
    if h <= sea {
        return h;
    }
    let x = f64::from(h) - floor;
    if x <= p.cap_knee_m {
        return h;
    }
    let span = p.cap_relief_m - p.cap_knee_m;
    let kept = p.cap_knee_m + span * libm::tanh((x - p.cap_knee_m) / span);
    ((floor + kept) as f32).max(sea).min(h)
}

/// Caps `height` (`cells` x `cells` broad cells, sea level `sea`) against
/// `floor`; returns the height each cell lost, m.
pub fn cap_broad(
    height: &mut [f32],
    cells: usize,
    floor: &Floor,
    sea: f32,
    p: &ReliefCapParams,
) -> Vec<f32> {
    let out = par::map_ranges(cells, |range| {
        let mut out = Vec::with_capacity(range.len() * cells);
        for z in range {
            for x in 0..cells {
                let h = height[z * cells + x];
                let v = capped(h, floor.at(x as f64, z as f64), sea, p);
                out.push((v, h - v));
            }
        }
        out
    });
    for (h, &(v, _)) in height.iter_mut().zip(&out) {
        *h = v;
    }
    out.iter().map(|&(_, lost)| lost).collect()
}

/// What the cap removed over the playable square.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CapSummary {
    /// Land cells (capped height above 0 m) and of them those the cap lowered.
    pub land: usize,
    pub capped: usize,
    /// p50, p90 and largest height removed over the lowered cells, m.
    pub removed: [f32; 3],
    /// Volume removed, km3.
    pub volume_km3: f64,
}

/// The cap's summary over the `n` x `n` playable cells from `apron` of a
/// `cells`-wide broad grid of `mpc` metres.
pub fn summary(
    removed: &[f32],
    height: &[f32],
    cells: usize,
    (apron, n): (usize, usize),
    mpc: f64,
) -> CapSummary {
    let mut s = CapSummary::default();
    let mut lost = Vec::new();
    let mut volume = 0.0f64;
    for z in apron..apron + n {
        for x in apron..apron + n {
            let i = z * cells + x;
            if height[i] <= 0.0 {
                continue;
            }
            s.land += 1;
            if removed[i] > 0.0 {
                s.capped += 1;
                lost.push(removed[i]);
                volume += f64::from(removed[i]);
            }
        }
    }
    if !lost.is_empty() {
        let pick = |q: f64, v: &mut [f32]| {
            let k = ((v.len() - 1) as f64 * q).round() as usize;
            *v.select_nth_unstable_by(k, f32::total_cmp).1
        };
        s.removed = [
            pick(0.5, &mut lost),
            pick(0.9, &mut lost),
            lost.iter().copied().fold(0.0, f32::max),
        ];
    }
    s.volume_km3 = volume * mpc * mpc * 1e-9;
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const MPC: f64 = 800.0;

    /// A broad body: a ridge along z, `peak_m` high, Gaussian across x with
    /// standard deviation `sigma_m`, on a plain at 200 m.
    fn body(cells: usize, peak_m: f64, sigma_m: f64) -> Vec<f32> {
        let mid = cells as f64 / 2.0;
        (0..cells * cells)
            .map(|i| {
                let dx = ((i % cells) as f64 - mid) * MPC;
                (200.0 + peak_m * libm::exp(-0.5 * (dx / sigma_m) * (dx / sigma_m))) as f32
            })
            .collect()
    }

    /// The largest window range of `v - body` over interior cells, the body
    /// sampled at each broad cell.
    fn window_relief(v: &[f32], body: &Floor, cells: usize, radius: usize) -> f32 {
        let d: Vec<f32> = v
            .iter()
            .enumerate()
            .map(|(i, a)| a - body.at((i % cells) as f64, (i / cells) as f64) as f32)
            .collect();
        let mut worst = 0.0f32;
        for z in radius + 60..cells - radius - 60 {
            for x in radius + 60..cells - radius - 60 {
                let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
                for nz in z - radius..=z + radius {
                    for nx in x - radius..=x + radius {
                        lo = lo.min(d[nz * cells + nx]);
                        hi = hi.max(d[nz * cells + nx]);
                    }
                }
                worst = worst.max(hi - lo);
            }
        }
        worst
    }

    fn on() -> ReliefCapParams {
        ReliefCapParams {
            cap: Cap::On,
            ..ReliefCapParams::default()
        }
    }

    #[test]
    fn the_cap_is_legacy_by_default_and_checks_its_fields() {
        let (p, _) = ReliefCapParams::resolve(None).expect("defaults resolve");
        assert!(p.is_legacy());
        assert_eq!(p, ReliefCapParams::default());
        let (p, _) = ReliefCapParams::resolve(Some(&serde_json::json!({ "cap": "on" })))
            .expect("on resolves");
        assert_eq!(p.cap, Cap::On);
        for bad in [
            serde_json::json!({ "cap_knee_m": 1500.0 }),
            serde_json::json!({ "cap_relief_m": 100.0 }),
            serde_json::json!({ "cap_window_m": 1000.0 }),
            serde_json::json!({ "cap_body_m": 5000.0 }),
            serde_json::json!({ "cap_size": 1.0 }),
        ] {
            assert!(ReliefCapParams::resolve(Some(&bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn tall_folds_on_a_belt_are_capped_and_the_body_is_untouched() {
        let cells = 256;
        let p = on();
        // A belt body 3 km high and about 140 km wide, alone: nothing moves.
        let plain = body(cells, 3000.0, 30_000.0);
        let floor = floor_of(&plain, cells, MPC, 0.0, &p);
        let mut same = plain.clone();
        let lost = cap_broad(&mut same, cells, &floor, 0.0, &p);
        assert!(lost.iter().all(|&l| l == 0.0));
        assert_eq!(
            same.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            plain.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "the body alone is untouched, bit for bit"
        );
        // Folds 3 km crest to trough at a 5 km wavelength across the belt's
        // core: about 3 km of local relief per 10 km before the cap.
        let mid = cells as f64 / 2.0;
        let folded: Vec<f32> = plain
            .iter()
            .enumerate()
            .map(|(i, &h)| {
                let dx = ((i % cells) as f64 - mid) * MPC;
                let core = libm::exp(-0.5 * (dx / 20_000.0) * (dx / 20_000.0));
                h + (1500.0 * core * libm::sin(2.0 * std::f64::consts::PI * dx / 5000.0)) as f32
            })
            .collect();
        let radius = erosion::window_cells(p.cap_window_m, MPC) / 2;
        // Relief above the body the cap measures from (the folded surface
        // smoothed over 40 km).
        let reference = body_of(&folded, cells, MPC, 0.0, &p);
        let before = window_relief(&folded, &reference, cells, radius);
        assert!(before > 2500.0, "folds before the cap: {before}");
        let floor = floor_of(&folded, cells, MPC, 0.0, &p);
        let mut capped_h = folded.clone();
        let lost = cap_broad(&mut capped_h, cells, &floor, 0.0, &p);
        let after = window_relief(&capped_h, &reference, cells, radius);
        // No cell stands more than the cap above the floor level; measured
        // over 10 km windows on the broad cells, the floor level's B-spline
        // from the 1.6 km grid lets these extreme folds (3 km crest to
        // trough) overshoot by under a tenth (1,640 m).
        assert!(
            after <= p.cap_relief_m as f32 * 1.1,
            "local relief above the body after the cap: {after}"
        );
        for (i, &v) in capped_h.iter().enumerate() {
            let level = floor.at((i % cells) as f64, (i / cells) as f64);
            assert!(f64::from(v) - level <= p.cap_relief_m + 1e-3);
        }
        // Removed, never added: no cell rises, troughs keep their height.
        for ((&a, &b), &l) in capped_h.iter().zip(&folded).zip(&lost) {
            assert!(a <= b && l >= 0.0 && (b - a - l).abs() < 1e-3);
        }
        assert!(lost.iter().any(|&l| l > 500.0));
    }

    #[test]
    fn sea_stays_and_land_never_drowns() {
        let p = on();
        assert_eq!(capped(-50.0, -4000.0, 0.0, &p), -50.0);
        // A cell 3 km above a floor deep below sea level keeps land.
        let v = capped(400.0, -3000.0, 0.0, &p);
        assert!((0.0..=400.0).contains(&v), "{v}");
        // Within the knee: as given.
        assert_eq!(capped(1900.0, 1000.0, 0.0, &p), 1900.0);
        // Far above: just under the cap.
        let v = capped(9000.0, 1000.0, 0.0, &p);
        assert!(v > 2499.0 && v <= 2500.0, "{v}");
    }

    /// Plan 02.7-07 (DEC-P25-25): the floor is taken over land away from the
    /// sea. A plateau 2.5 km high falling to deep sea through a 3.2 km ramp
    /// of land keeps its coast bit for bit (with the sea, or the ramp's low
    /// land, as floor the rim stood 2.5 km above it and was cut); a spike far
    /// inland on the same plateau is still lowered. Every floor value is
    /// finite, also over the open sea.
    #[test]
    fn a_high_coast_is_not_cut_and_an_inland_spike_still_is() {
        let cells = 256;
        let p = on();
        let coast_x = 64usize;
        let (sx, sz) = (190.0f64, 128.0f64);
        let height: Vec<f32> = (0..cells * cells)
            .map(|i| {
                let (x, z) = ((i % cells) as f64, (i / cells) as f64);
                if (x as usize) < coast_x {
                    return -2000.0;
                }
                let r2 = ((x - sx) * (x - sx) + (z - sz) * (z - sz)) * MPC * MPC;
                // A ramp of land from 10 m at the shore to the plateau over
                // four cells (3.2 km).
                let ramp = ((x - coast_x as f64 + 1.0) / 4.0).min(1.0);
                (10.0 + 2490.0 * ramp + 3000.0 * libm::exp(-0.5 * r2 / (1500.0 * 1500.0))) as f32
            })
            .collect();
        let floor = floor_of(&height, cells, MPC, 0.0, &p);
        assert!(floor.values.iter().all(|v| v.is_finite()));
        let mut capped_h = height.clone();
        let lost = cap_broad(&mut capped_h, cells, &floor, 0.0, &p);
        // The coast and the plateau within 20 km of it: untouched.
        for z in 0..cells {
            for x in coast_x..coast_x + 25 {
                let i = z * cells + x;
                assert_eq!(
                    capped_h[i].to_bits(),
                    height[i].to_bits(),
                    "cell ({x}, {z})"
                );
            }
        }
        // The spike's top is lowered, to at most the cap above its floor.
        let top = 128 * cells + 190;
        assert!(lost[top] > 500.0, "the spike lost {}", lost[top]);
        assert!(f64::from(capped_h[top]) - floor.at(190.0, 128.0) <= p.cap_relief_m + 1e-3);
        // The sea is untouched.
        assert!(lost[..coast_x].iter().all(|&l| l == 0.0));

        // The same ramp with the sea replaced by a lowland at sea level (land,
        // so no coast within reach): the floor drops to the lowland and the
        // rim is cut, as plan 6's rule cut every high coast and as a front
        // above an inland plain still is.
        let beach: Vec<f32> = height
            .iter()
            .map(|&h| if h < 0.0 { 0.5 } else { h })
            .collect();
        let floor = floor_of(&beach, cells, MPC, 0.0, &p);
        let mut cut = beach.clone();
        let lost = cap_broad(&mut cut, cells, &floor, 0.0, &p);
        let rim = lost[128 * cells + coast_x..128 * cells + coast_x + 12]
            .iter()
            .copied()
            .fold(0.0f32, f32::max);
        assert!(rim > 300.0, "the rim lost {rim}");
    }

    #[test]
    fn the_floor_round_trips_through_its_sidecar() {
        let cells = 64;
        let h = body(cells, 2000.0, 10_000.0);
        let floor = floor_of(&h, cells, MPC, 0.0, &on());
        assert_eq!(floor.side, 32);
        let back = Floor::from_sidecar(&floor.sidecar([7; 32])).expect("reads back");
        assert_eq!(back, floor);
        let mut bad = floor.sidecar([7; 32]);
        bad.payload.pop();
        assert!(Floor::from_sidecar(&bad).is_err());
    }
}
