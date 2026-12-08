//! Rift floors (plan 02.7-07; KINEMATIC-REPLAN 7.1, 7.2 item 4; DEC-P25-20):
//! the subsidence a stretched continent's floor takes from its thinning, by
//! the uniform-stretching model of McKenzie (1978).
//!
//! A continent of crust `tc` over lithosphere `a` stretched by `beta` thins
//! both by `1 / beta`; hot asthenosphere rises into the gap. Air-loaded (the
//! floor stays land; the crust stage water-loads what falls below sea level):
//! - **initial (fault-controlled) subsidence**, at once:
//!   `S_i = a [(rho_m - rho_c)(tc / a)(1 - alpha T_m tc / (2 a)) - rho_m alpha T_m / 2]
//!   (1 - 1 / beta) / (rho_m (1 - alpha T_m))`;
//! - **thermal subsidence** as the lithosphere cools back to `a`:
//!   `S_t(t) = E_0 (beta / pi) sin(pi / beta) (1 - exp(-t / tau))`,
//!   `E_0 = 4 a alpha T_m / (pi^2 (1 - alpha T_m))`, `tau = a^2 / (pi^2 kappa)`.
//!
//! With `a` 125 km, `alpha` 3.28e-5 /K, `T_m` 1,333 C and `kappa` 8e-7 m2/s
//! (McKenzie's values; Allen and Allen 2013, ch. 3) `tau` is 62.8 Myr and
//! `E_0` 2,316 m. The densities are the crust stage's (`stages::crust::RHO_C`,
//! `RHO_M`). Fully cooled, `S_i + S_t(inf)` equals Airy isostasy on the thinned
//! crust within about 4 % for `beta` up to 3: the crust stage already floats
//! the thinned crust at that fully cooled level, so a young rift's floor
//! stands higher than Airy by the thermal subsidence still to come.
//!
//! **The setting** (`rifts.floor`, world-only, [`RiftParams`]): `legacy` (the
//! default on legacy and kinematic worlds) leaves today's floors; `stretch`
//! (the default under the proportional history, `--preset breathe`,
//! DEC-P25-26: [`section_in_force`]) gives every
//! continental rift cell the floor of [`floor_adjust_m`]: Airy on the
//! history's own crust before stretching (`t beta`, `beta` from the history's
//! extension, [`beta_of`]) less `S_i` and `S_t(age)`, against the crust the
//! broad pass floats (the thin sheet's): crust the sheet spread into the rift
//! after the history is taken back out, crust it spread out of a rift cell is
//! not put back. The crust stage adds it air-loaded before the sea
//! correction ([`floor_field`], sampled like the trench depth), so a floor
//! that falls below sea level takes the enclosed-water and inland-sea rules,
//! and then fills rift basins above sea level toward their spill point by age
//! (`stages::crust`'s rift fill, `fill_myr`): a tectonic rule standing in for
//! sediment supply until Phase 3. The section's canonical bytes enter the
//! world key (the `broad_rifts` stage) only when it is not legacy.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::params::{ParamError, resolve_section};
use crate::stages::crust::{RHO_C, RHO_M};

/// The world-only section the rift floor's fields live in.
pub const RIFTS_SECTION: &str = "rifts";
/// Code version of the rift floor, its stage entry in the world key.
pub const RIFTS_CODE_VERSION: u32 = 1;

/// How the broad pass draws rift floors (`rifts.floor`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FloorRule {
    /// Today's floors, bit for bit: Airy isostasy on the crust the broad pass
    /// floats, nothing else.
    #[default]
    Legacy,
    /// The stretching model's floor and the tectonic fill (`floor_adjust_m`,
    /// `stages::crust`'s rift fill).
    Stretch,
}

/// Whether rift flanks carry shoulders (`rifts.shoulders`, plan 02.7-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shoulders {
    /// No shoulders: today's flanks, bit for bit.
    #[default]
    Off,
    /// The flank profile of [`shoulder_field`] in the tectonic height and
    /// its matching rate in the kept uplift.
    On,
}

/// The world-only `rifts` section. Its canonical bytes enter the world key
/// (the `broad_rifts` stage) and the broad tiles' parameter hash only when it
/// is not legacy, so every legacy key and file stays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RiftParams {
    /// `legacy` (the default on legacy and kinematic worlds) or `stretch`
    /// (the default under the proportional history: [`section_in_force`]).
    pub floor: FloorRule,
    /// E-folding time of a rift basin's fill toward its spill point, Myr
    /// (the crust stage's rift-lake fill time, 60 Myr).
    pub fill_myr: f64,
    /// Rift shoulders (plan 02.7-08): `off` (the default on legacy and
    /// kinematic worlds) or `on` ([`shoulder_field`]; the default under the
    /// proportional history, DEC-P25-27: [`section_in_force`]).
    pub shoulders: Shoulders,
    /// Footwall shoulder crest of a rift 0 Myr old, m.
    pub shoulder_young_m: f64,
    /// Footwall shoulder crest a very old rift keeps, m.
    pub shoulder_old_m: f64,
    /// Hangingwall (flexural-margin) shoulder over the footwall shoulder.
    pub shoulder_hangingwall: f64,
    /// Flexural parameter of the broken plate, km: the profile falls to 0 at
    /// `pi / 2` of it from the border fault.
    pub shoulder_flex_km: f64,
    /// E-folding time of the young part of the crest, Myr (the lithosphere's
    /// thermal time constant, as the floor's thermal subsidence).
    pub shoulder_decay_myr: f64,
    /// Length of the border-fault segments, km: the footwall changes side
    /// along strike over about this distance.
    pub shoulder_segment_km: f64,
    /// Rock uplift rate at the crest of a young footwall shoulder, m/Myr;
    /// elsewhere in proportion to the shoulder's height.
    pub shoulder_rate_m_myr: f64,
    /// A rift-coded patch smaller than this carries no shoulders (a graben
    /// 25 km wide and one segment long), km2; a flank patch smaller than this
    /// (a hole in a rift) takes none.
    pub shoulder_min_rift_km2: f64,
}

impl Default for RiftParams {
    fn default() -> Self {
        Self {
            floor: FloorRule::Legacy,
            fill_myr: 60.0,
            shoulders: Shoulders::Off,
            shoulder_young_m: 1500.0,
            shoulder_old_m: 300.0,
            shoulder_hangingwall: 1.0 / 3.0,
            shoulder_flex_km: 40.0,
            shoulder_decay_myr: THERMAL_TAU_MYR,
            shoulder_segment_km: 100.0,
            shoulder_rate_m_myr: 1000.0,
            shoulder_min_rift_km2: 2500.0,
        }
    }
}

impl RiftParams {
    /// Whether this is today's floor and no shoulders (the section left out
    /// of the key).
    pub fn is_legacy(&self) -> bool {
        self.floor == FloorRule::Legacy && self.shoulders == Shoulders::Off
    }

    /// Whether the stretching model's floor and the fill are drawn.
    pub fn stretches(&self) -> bool {
        self.floor == FloorRule::Stretch
    }

    /// Whether rift flanks carry shoulders.
    pub fn has_shoulders(&self) -> bool {
        self.shoulders == Shoulders::On
    }

    /// The section `section` over the defaults, checked, with its canonical
    /// bytes.
    pub fn resolve(
        section: Option<&serde_json::Value>,
    ) -> Result<(RiftParams, Vec<u8>), ParamError> {
        let (p, bytes): (RiftParams, Vec<u8>) = resolve_section(section, RIFTS_SECTION)?;
        p.validate()?;
        Ok((p, bytes))
    }

    /// Checks the ranges.
    pub fn validate(&self) -> Result<(), ParamError> {
        let ranges = [
            ("fill_myr", self.fill_myr, 1.0, 1000.0),
            ("shoulder_young_m", self.shoulder_young_m, 0.0, 5000.0),
            ("shoulder_old_m", self.shoulder_old_m, 0.0, 5000.0),
            ("shoulder_hangingwall", self.shoulder_hangingwall, 0.0, 1.0),
            ("shoulder_flex_km", self.shoulder_flex_km, 5.0, 200.0),
            ("shoulder_decay_myr", self.shoulder_decay_myr, 1.0, 1000.0),
            (
                "shoulder_segment_km",
                self.shoulder_segment_km,
                10.0,
                1000.0,
            ),
            ("shoulder_rate_m_myr", self.shoulder_rate_m_myr, 0.0, 5000.0),
            (
                "shoulder_min_rift_km2",
                self.shoulder_min_rift_km2,
                0.0,
                100_000.0,
            ),
        ];
        for (field, v, lo, hi) in ranges {
            if !(lo..=hi).contains(&v) {
                return Err(ParamError {
                    field: format!("{RIFTS_SECTION}.{field}"),
                    message: format!("must be within {lo}..={hi}, got {v}"),
                });
            }
        }
        if self.shoulder_old_m > self.shoulder_young_m {
            return Err(ParamError {
                field: format!("{RIFTS_SECTION}.shoulder_old_m"),
                message: format!(
                    "must be at most shoulder_young_m ({}), got {}",
                    self.shoulder_young_m, self.shoulder_old_m
                ),
            });
        }
        Ok(())
    }
}

/// The section as it is in force for `history`: under the proportional
/// history (`--preset breathe`) a section that does not name `floor` takes
/// `stretch` (DEC-P25-26) and one that does not name `shoulders` takes `on`
/// (DEC-P25-27), each written into the section before it is resolved, so the
/// world key moves to that of `rifts.floor = stretch` and `rifts.shoulders =
/// on` spelled out; a named value stays, so `--set rifts.floor=legacy` gives
/// back today's floors and `--set rifts.shoulders=off` today's flanks. Legacy
/// and kinematic worlds keep the section as given (legacy floors and no
/// shoulders by default).
pub fn section_in_force(
    section: Option<&serde_json::Value>,
    history: &crate::stages::tectonics::HistoryParams,
) -> Option<serde_json::Value> {
    use crate::stages::tectonics::Contact;
    let mut section = section.cloned();
    if history.contact == Contact::Proportional {
        let section = section.get_or_insert_with(|| serde_json::json!({}));
        // A section that is not an object stays as given (refused when it is
        // resolved).
        if let serde_json::Value::Object(map) = section {
            for (field, value) in [("floor", "stretch"), ("shoulders", "on")] {
                if !map.contains_key(field) {
                    map.insert(field.to_owned(), serde_json::json!(value));
                }
            }
        }
    }
    section
}

/// Thickness of the lithosphere before stretching, m (McKenzie 1978).
pub const LITHOSPHERE_M: f64 = 125_000.0;
/// Volumetric thermal expansion times the asthenosphere's temperature
/// (3.28e-5 /K x 1,333 C).
pub const ALPHA_TM: f64 = 3.28e-5 * 1333.0;
/// Thermal time constant of the lithosphere, `a^2 / (pi^2 kappa)`, Myr.
pub const THERMAL_TAU_MYR: f64 = 62.8;

/// Initial (syn-rift) subsidence of crust `tc_m` thick before stretching by
/// `beta` (at least 1), air-loaded, m.
pub fn initial_subsidence_m(beta: f64, tc_m: f64) -> f64 {
    let a = LITHOSPHERE_M;
    let stretched = 1.0 - 1.0 / beta.max(1.0);
    a * ((RHO_M - RHO_C) * (tc_m / a) * (1.0 - ALPHA_TM * tc_m / (2.0 * a))
        - RHO_M * ALPHA_TM / 2.0)
        * stretched
        / (RHO_M * (1.0 - ALPHA_TM))
}

/// Thermal subsidence's full amount, `E_0 (beta / pi) sin(pi / beta)`, m.
pub fn thermal_subsidence_full_m(beta: f64) -> f64 {
    let beta = beta.max(1.0);
    let e0 = 4.0 * LITHOSPHERE_M * ALPHA_TM / (PI * PI * (1.0 - ALPHA_TM));
    e0 * (beta / PI) * libm::sin(PI / beta)
}

/// Thermal subsidence `age_myr` after stretching by `beta`, m.
pub fn thermal_subsidence_m(beta: f64, age_myr: f64) -> f64 {
    thermal_subsidence_full_m(beta) * (1.0 - libm::exp(-age_myr.max(0.0) / THERMAL_TAU_MYR))
}

/// The stretching model's floor against the crust the broad pass floats, m
/// (positive raises): `Airy(t beta) - S_i - S_t(age) - Airy(max(t_used, t))`,
/// with `t` the history's thinned crust (`t beta` the crust before
/// stretching) and `t_used` the crust the broad pass floats (the thin
/// sheet's). Crust the sheet spread into the rift is taken back out; crust it
/// spread out of a rift cell is not put back (a rift-coded cell the history
/// thickened after its rifting, which the sheet then let collapse, keeps the
/// sheet's height). The reference thickness cancels. Air-loaded: the crust
/// stage water-loads what falls below sea level.
pub fn floor_adjust_m(beta: f64, age_myr: f64, t_history_m: f64, t_used_m: f64) -> f64 {
    let beta = beta.max(1.0);
    let pre = t_history_m * beta;
    let airy = (RHO_M - RHO_C) / RHO_M;
    airy * (pre - t_used_m.max(t_history_m))
        - initial_subsidence_m(beta, pre)
        - thermal_subsidence_m(beta, age_myr)
}

/// The history's stretching factor of a cell with summed extension
/// `strain` (negative): `exp(-strain)`, since each thinning step adds
/// `thinned / before - 1` (`tectonics::rules::thin`), about
/// `ln(thinned / before)`; 1 where the cell was not extended.
pub fn beta_of(strain: f64) -> f64 {
    libm::exp(-strain.min(0.0))
}

/// `floor_adjust_m` on every continental rift cell of the history's domain
/// (`n` x `n`), 0 elsewhere: `used` is the crust the broad pass floats.
pub fn floor_field(h: &crate::stages::tectonics::history::WorldHistory, used: &[f64]) -> Vec<f64> {
    use crate::stages::tectonics::history::{CONTINENTAL, EventKind};
    let present = &h.present;
    let rift = EventKind::Rift.code();
    (0..h.n * h.n)
        .map(|c| {
            if present.orogeny_type[c] == rift && h.crust_type[c] == CONTINENTAL {
                floor_adjust_m(
                    beta_of(present.strain[c]),
                    present.orogeny_age[c],
                    present.thickness[c],
                    used[c],
                )
            } else {
                0.0
            }
        })
        .collect()
}

/// Airy isostasy's subsidence of crust `tc_m` thinned by `beta`: what the
/// crust stage's floating of the thinned crust already holds, m.
pub fn airy_subsidence_m(beta: f64, tc_m: f64) -> f64 {
    (RHO_M - RHO_C) / RHO_M * tc_m * (1.0 - 1.0 / beta.max(1.0))
}

// ---------------------------------------------------------------------------
// Rift shoulders (plan 02.7-08; KINEMATIC-REPLAN 7.2 item 4, 7.3).
//
// Extension unloads the lithosphere and the flanks of a rift rebound
// flexurally (Weissel and Karner 1989): a shoulder that stands highest at the
// border fault, faces the rift steeply and falls away gently behind it. The
// footwall of the border fault rises most; the hinged, flexural margin of the
// half-graben much less (Rosendahl 1987; Ebinger et al. 1987 on the East
// African half-grabens). Young flanks are also held up by the heat of
// stretching under them, which they lose on the lithosphere's thermal time
// constant; what stays on old margins is a few hundred metres (Gilchrist and
// Summerfield 1990: about 600 m on southern Africa's western margin more than
// 100 Myr after breakup, kept by erosion of the coast). The rule, per
// continental cell outside the rift code within reach of a rift's edge:
//
//   shoulder = crest(age) x side x profile(x),
//   crest(age) = old + (young - old) exp(-age / decay),
//   side = hangingwall + (1 - hangingwall) footwall,   footwall in 0..1,
//   profile(x) = exp(-x / alpha) cos(x / alpha) for x < pi alpha / 2, else 0,
//
// with `age` the rift's (Myr since it was last thinned), `x` the distance
// from the border fault (the rift edge, half a history cell beyond the rift
// cell's centre) and `alpha` the broken plate's flexural parameter
// (`(4 D / (rho_m g))^(1/4)`, 40 km for an elastic thickness near 15 km): the
// broken-plate deflection of Turcotte and Schubert (2014, ch. 3), cut at its
// first zero (63 km at 40 km), which keeps the crest within the first 50-100
// km of the fault. Which side is the footwall changes along strike every
// `segment` or so (the half-graben units of East Africa, 60-120 km): a
// periodic value-noise field of that wavelength over the wrapped domain, and
// the footwall is the side its slope climbs toward, smoothly blended where
// the slope runs along the rift (the accommodation zones). The history
// records almost no stretching on rift land (plan 7's audit, beta about 1),
// so the shoulder follows the rift's age, not its beta.
//
// The matching rate (the kept uplift's, so the preview carves the shoulders
// rather than wearing them away): `rate = shoulder x rate_young / young`, the
// young footwall crest in the active class (1,000 m/Myr) and old shoulders in
// the moderate class (the uplift findings' classes for young and late rift
// shoulders).
// ---------------------------------------------------------------------------

/// Salt of the shoulders' footwall lattice.
const SALT_SHOULDER: u64 = 0x5253_484c; // "RSHL"
/// How sharply the footwall side follows the lattice's slope: a slope of
/// 1 / (4 x gain) per segment across the rift already makes one side the
/// footwall, so the symmetric accommodation zones stay short against the
/// segments.
const FOOTWALL_GAIN: f64 = 2.0;

/// The broken-plate shoulder profile at `x_m` from the border fault, for a
/// flexural parameter of `flex_m`: 1 at the fault, 0 from `pi / 2` of it.
pub fn shoulder_profile(x_m: f64, flex_m: f64) -> f64 {
    let u = x_m.max(0.0) / flex_m;
    if u >= PI / 2.0 {
        0.0
    } else {
        libm::exp(-u) * libm::cos(u)
    }
}

/// The shoulder of a rift `age_myr` old, `x_m` from its border fault, on a
/// side that is `footwall` (0 hangingwall, 1 footwall) of it, m.
pub fn shoulder_height_m(p: &RiftParams, age_myr: f64, footwall: f64, x_m: f64) -> f64 {
    let young = p.shoulder_young_m - p.shoulder_old_m;
    let crest = p.shoulder_old_m + young * libm::exp(-age_myr.max(0.0) / p.shoulder_decay_myr);
    let side = p.shoulder_hangingwall + (1.0 - p.shoulder_hangingwall) * footwall.clamp(0.0, 1.0);
    crest * side * shoulder_profile(x_m, p.shoulder_flex_km * 1000.0)
}

/// The rock uplift rate that matches a shoulder of `height_m`, m/Myr.
pub fn shoulder_rate_m_myr(p: &RiftParams, height_m: f64) -> f64 {
    if p.shoulder_young_m > 0.0 {
        height_m * p.shoulder_rate_m_myr / p.shoulder_young_m
    } else {
        0.0
    }
}

/// Raises the kept uplift `rate` to the shoulders' `shoulder` rate where a
/// shoulder stands and its rate is the larger (a cell keeps its own rate
/// where that is higher, so a belt's rate is never added to twice; off
/// shoulders, a subsiding cell keeps its negative rate).
pub fn raise_rate(rate: &mut [f32], shoulder: &[f32]) {
    for (r, &s) in rate.iter_mut().zip(shoulder) {
        if s > 0.0 && s > *r {
            *r = s;
        }
    }
}

/// Value noise in -1..1 on a lattice of `m` x `m` points spread over the
/// wrapped `n` x `n` domain (periodic), at `(x, z)` in domain cells.
fn footwall_lattice(salt: u64, n: usize, m: usize, x: f64, z: f64) -> f64 {
    let s = n as f64 / m as f64;
    let (u, v) = (x / s, z / s);
    let (i0, j0) = (libm::floor(u), libm::floor(v));
    let (fu, fv) = (
        crate::noise::smoothstep(u - i0),
        crate::noise::smoothstep(v - j0),
    );
    let corner = |di: i64, dj: i64| {
        let i = (i0 as i64 + di).rem_euclid(m as i64);
        let j = (j0 as i64 + dj).rem_euclid(m as i64);
        2.0 * f64::from(crate::hash::unit_f32(crate::hash::hash(
            salt,
            SALT_SHOULDER,
            i as i32,
            j as i32,
            0,
        ))) - 1.0
    };
    let top = corner(0, 0) + fu * (corner(1, 0) - corner(0, 0));
    let bottom = corner(0, 1) + fu * (corner(1, 1) - corner(0, 1));
    top + fv * (bottom - top)
}

/// The size of the 4-connected component (wrapped across the `n` x `n`
/// domain's edges) of `mask` holding each cell, 0 off the mask; found in
/// row-major order by an explicit stack.
fn component_sizes(mask: &[bool], n: usize) -> Vec<u32> {
    let mut label = vec![u32::MAX; n * n];
    let mut sizes: Vec<u32> = Vec::new();
    let mut stack = Vec::new();
    for s in 0..n * n {
        if !mask[s] || label[s] != u32::MAX {
            continue;
        }
        let id = sizes.len() as u32;
        label[s] = id;
        stack.push(s);
        let mut count = 0u32;
        while let Some(c) = stack.pop() {
            count += 1;
            let (x, z) = (c % n, c / n);
            for next in [
                z * n + (x + 1) % n,
                z * n + (x + n - 1) % n,
                ((z + 1) % n) * n + x,
                ((z + n - 1) % n) * n + x,
            ] {
                if mask[next] && label[next] == u32::MAX {
                    label[next] = id;
                    stack.push(next);
                }
            }
        }
        sizes.push(count);
    }
    label
        .iter()
        .map(|&l| if l == u32::MAX { 0 } else { sizes[l as usize] })
        .collect()
}

/// The shoulders on the history's domain (`n` x `n`, wrapped), per cell.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShoulderField {
    /// Air-loaded shoulder, m (0 off shoulders).
    pub height_m: Vec<f64>,
    /// Matching rock uplift rate, m/Myr (0 off shoulders).
    pub rate_m_myr: Vec<f64>,
    /// Age of the rift whose edge is nearest, Myr (NaN off shoulders).
    pub age_myr: Vec<f64>,
    /// 1 on the footwall side, 0 on the hangingwall side (NaN off).
    pub footwall: Vec<f64>,
    /// Distance from the border fault, m (NaN off shoulders).
    pub distance_m: Vec<f64>,
}

/// The shoulders of every continental rift of `h` (the module's rule):
/// every continental cell outside the rift code within reach of a rift
/// cell's edge takes the shoulder of the nearest edge (ties to the lower
/// cell index). Rift patches under `shoulder_min_rift_km2` are not rifts
/// here, and flank patches under it (holes in a rift) take no shoulder.
/// `salt` seeds the footwall lattice.
pub fn shoulder_field(
    h: &crate::stages::tectonics::history::WorldHistory,
    p: &RiftParams,
    salt: u64,
) -> ShoulderField {
    use crate::stages::tectonics::history::{CONTINENTAL, EventKind};
    let (n, cell) = (h.n, h.cell_m);
    let present = &h.present;
    let code = EventKind::Rift.code();
    let coded: Vec<bool> = (0..n * n)
        .map(|c| present.orogeny_type[c] == code && h.crust_type[c] == CONTINENTAL)
        .collect();
    // Rift-coded specks too small to be a rift carry no shoulders and count
    // as flank; so do flank patches too small to be more than a hole in a
    // rift (they stay as they are).
    let min_cells = libm::ceil(p.shoulder_min_rift_km2 * 1e6 / (cell * cell)) as u32;
    let sizes = component_sizes(&coded, n);
    let rift: Vec<bool> = (0..n * n)
        .map(|c| coded[c] && sizes[c] >= min_cells)
        .collect();
    let flank: Vec<bool> = (0..n * n)
        .map(|c| !rift[c] && h.crust_type[c] == CONTINENTAL)
        .collect();
    let flank_sizes = component_sizes(&flank, n);
    let flank: Vec<bool> = (0..n * n)
        .map(|c| flank[c] && flank_sizes[c] >= min_cells)
        .collect();
    let flex = p.shoulder_flex_km * 1000.0;
    let reach = PI / 2.0 * flex + cell / 2.0;
    let r = libm::ceil(reach / cell) as i64;
    let segment_cells = p.shoulder_segment_km * 1000.0 / cell;
    let lattice = ((n as f64 / segment_cells).round() as usize).max(1);
    let wrap = |v: i64| v.rem_euclid(n as i64) as usize;
    // The nearest rift edge of every flank cell: squared distance in cells,
    // the edge's index and the step from it.
    let mut best = vec![(i64::MAX, u32::MAX, 0i16, 0i16); n * n];
    for e in 0..n * n {
        if !rift[e] {
            continue;
        }
        let (ex, ez) = ((e % n) as i64, (e / n) as i64);
        let edge = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|&(dx, dz)| !rift[wrap(ez + dz) * n + wrap(ex + dx)]);
        if !edge {
            continue;
        }
        for dz in -r..=r {
            for dx in -r..=r {
                let d2 = dx * dx + dz * dz;
                if (d2 as f64) * cell * cell > reach * reach {
                    continue;
                }
                let t = wrap(ez + dz) * n + wrap(ex + dx);
                if !flank[t] {
                    continue;
                }
                if d2 < best[t].0 {
                    best[t] = (d2, e as u32, dx as i16, dz as i16);
                }
            }
        }
    }
    let mut out = ShoulderField {
        height_m: vec![0.0; n * n],
        rate_m_myr: vec![0.0; n * n],
        age_myr: vec![f64::NAN; n * n],
        footwall: vec![f64::NAN; n * n],
        distance_m: vec![f64::NAN; n * n],
    };
    let seg_m = n as f64 / lattice as f64 * cell;
    for (t, &(d2, e, dx, dz)) in best.iter().enumerate() {
        if e == u32::MAX {
            continue;
        }
        let e = e as usize;
        let (ex, ez) = ((e % n) as f64, (e / n) as f64);
        let slope = |ox: f64, oz: f64| {
            footwall_lattice(salt, n, lattice, ex + ox, ez + oz)
                - footwall_lattice(salt, n, lattice, ex - ox, ez - oz)
        };
        // The lattice's slope across one cell, per metre, along the step from
        // the edge to the flank cell, scaled by the segment: of order +-1
        // where the slope runs across the rift, 0 where it runs along it.
        let len = libm::sqrt(d2 as f64);
        let (ux, uz) = (f64::from(dx) / len, f64::from(dz) / len);
        let climb = (ux * slope(0.5, 0.0) + uz * slope(0.0, 0.5)) / cell * seg_m;
        let footwall = crate::noise::smoothstep(0.5 + FOOTWALL_GAIN * climb);
        let x = (len * cell - cell / 2.0).max(0.0);
        let age = present.orogeny_age[e].max(0.0);
        let height = shoulder_height_m(p, age, footwall, x);
        out.height_m[t] = height;
        out.rate_m_myr[t] = shoulder_rate_m_myr(p, height);
        out.age_myr[t] = age;
        out.footwall[t] = footwall;
        out.distance_m[t] = x;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mckenzie_numbers_match_the_published_ones() {
        // E_0 of 2,316 m air-loaded (3.2 km under water, McKenzie 1978).
        let e0 = 4.0 * LITHOSPHERE_M * ALPHA_TM / (PI * PI * (1.0 - ALPHA_TM));
        assert!((e0 - 2316.0).abs() < 2.0, "{e0}");
        // No stretching, no subsidence.
        assert_eq!(initial_subsidence_m(1.0, 35_000.0), 0.0);
        assert!(thermal_subsidence_m(1.0, 100.0).abs() < 1e-9);
        // beta 2 on 35 km crust: about 1.3 km at once, 1.5 km more as it cools.
        let si = initial_subsidence_m(2.0, 35_000.0);
        assert!((1250.0..1400.0).contains(&si), "{si}");
        let full = thermal_subsidence_full_m(2.0);
        assert!((full - e0 * 2.0 / PI).abs() < 1e-9);
        // Half the thermal part after tau ln 2.
        let half = thermal_subsidence_m(2.0, THERMAL_TAU_MYR * libm::log(2.0));
        assert!((half - full / 2.0).abs() < 1e-6);
    }

    #[test]
    fn the_floor_follows_the_stretching_and_its_age() {
        let (t, beta) = (25_000.0, 1.4);
        // On the history's own crust: a young rift stands higher than Airy by
        // the thermal subsidence still to come; a very old one is Airy's.
        let young = floor_adjust_m(beta, 0.0, t, t);
        assert!(young > 500.0, "{young}");
        let old = floor_adjust_m(beta, 2000.0, t, t);
        assert!((young - old - thermal_subsidence_full_m(beta)).abs() < 1.0);
        assert!(
            old.abs() < 0.06 * airy_subsidence_m(beta, t * beta),
            "{old}"
        );
        assert!(floor_adjust_m(beta, 30.0, t, t) < young);
        // Crust the sheet spread into the rift is taken back out.
        let spread = floor_adjust_m(beta, 30.0, t, t + 5000.0);
        let airy = (RHO_M - RHO_C) / RHO_M;
        assert!((floor_adjust_m(beta, 30.0, t, t) - spread - airy * 5000.0).abs() < 1e-6);
        // Crust the sheet spread out of a thickened rift cell is not put back.
        assert_eq!(
            floor_adjust_m(beta, 30.0, t, t - 8000.0),
            floor_adjust_m(beta, 30.0, t, t)
        );
        assert!(floor_adjust_m(1.0, 10.0, 60_000.0, 41_000.0).abs() < 1e-9);
        // Not stretched: only the spread crust moves the floor.
        assert!(floor_adjust_m(1.0, 10.0, t, t).abs() < 1e-9);
        assert_eq!(beta_of(0.3), 1.0);
        assert!((beta_of(-0.5) - libm::exp(0.5)).abs() < 1e-12);
        let (p, bytes) = RiftParams::resolve(None).expect("defaults resolve");
        assert!(p.is_legacy() && !bytes.is_empty());
        let (p, _) = RiftParams::resolve(Some(&serde_json::json!({ "floor": "stretch" })))
            .expect("stretch resolves");
        assert_eq!(p.floor, FloorRule::Stretch);
        for bad in [
            serde_json::json!({ "fill_myr": 0.0 }),
            serde_json::json!({ "floor": "sink" }),
            serde_json::json!({ "depth": 1.0 }),
        ] {
            assert!(RiftParams::resolve(Some(&bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_shoulder_profile_height_and_rate_follow_the_rule() {
        let p = RiftParams::default();
        let flex = p.shoulder_flex_km * 1000.0;
        assert_eq!(shoulder_profile(0.0, flex), 1.0);
        assert_eq!(shoulder_profile(-5.0, flex), 1.0);
        assert_eq!(shoulder_profile(PI / 2.0 * flex, flex), 0.0);
        assert_eq!(shoulder_profile(200_000.0, flex), 0.0);
        let mut last = 1.0;
        for k in 1..63 {
            let v = shoulder_profile(f64::from(k) * 1000.0, flex);
            assert!(v < last && v >= 0.0, "{k} km: {v}");
            last = v;
        }
        // The young footwall crest, the old one, the hangingwall's share and
        // the decay time.
        assert!((shoulder_height_m(&p, 0.0, 1.0, 0.0) - 1500.0).abs() < 1e-9);
        assert!((shoulder_height_m(&p, 1e6, 1.0, 0.0) - 300.0).abs() < 1e-6);
        assert!((shoulder_height_m(&p, 0.0, 0.0, 0.0) - 500.0).abs() < 1e-9);
        let tau = shoulder_height_m(&p, p.shoulder_decay_myr, 1.0, 0.0);
        assert!((tau - (300.0 + 1200.0 / std::f64::consts::E)).abs() < 1e-9);
        // The rate: 1,000 m/Myr at the young footwall crest, in proportion.
        assert!((shoulder_rate_m_myr(&p, 1500.0) - 1000.0).abs() < 1e-9);
        assert!((shoulder_rate_m_myr(&p, 300.0) - 200.0).abs() < 1e-9);
        let mut rate = vec![-50.0f32, 10.0, 2000.0, -80.0];
        raise_rate(&mut rate, &[0.0, 100.0, 1000.0, 40.0]);
        assert_eq!(rate, vec![-50.0, 100.0, 2000.0, 40.0]);
        // The section: shoulders off by default, and on is not legacy.
        let (d, _) = RiftParams::resolve(None).expect("defaults");
        assert!(!d.has_shoulders() && d.is_legacy());
        let (s, _) = RiftParams::resolve(Some(&serde_json::json!({ "shoulders": "on" })))
            .expect("shoulders resolve");
        assert!(s.has_shoulders() && !s.stretches() && !s.is_legacy());
        for bad in [
            serde_json::json!({ "shoulder_old_m": 2000.0 }),
            serde_json::json!({ "shoulder_hangingwall": 1.5 }),
            serde_json::json!({ "shoulder_flex_km": 1.0 }),
            serde_json::json!({ "shoulders": "yes" }),
        ] {
            assert!(RiftParams::resolve(Some(&bad)).is_err(), "{bad}");
        }
    }

    /// A world history of `n` x `n` 4.8 km continental cells with a rift band
    /// of columns `rift` `age_myr` old.
    fn rift_world(
        n: usize,
        rift: std::ops::Range<usize>,
        age_myr: f64,
    ) -> crate::stages::tectonics::history::WorldHistory {
        use crate::stages::tectonics::history::{
            CONTINENTAL, EventKind, OverlapBudget, PresentFields, WorldHistory,
        };
        let mut present = PresentFields::quiet(n * n);
        for c in 0..n * n {
            if rift.contains(&(c % n)) {
                present.orogeny_type[c] = EventKind::Rift.code();
                present.orogeny_age[c] = age_myr;
            }
        }
        WorldHistory {
            n,
            cell_m: 4800.0,
            steps: 1,
            dispersal_steps: 0,
            t_end_myr: 1.0,
            crust_type: vec![CONTINENTAL; n * n],
            thickness: vec![35_000.0; n * n],
            age: vec![0.0; n * n],
            plate_id: vec![0; n * n],
            boundary_type: vec![0; n * n],
            continental_fraction: vec![1.0; n * n],
            plate_travel: vec![0.0],
            plate_continental: vec![true],
            collisions: Vec::new(),
            attractors: Vec::new(),
            compression: 1.0,
            rifted: Vec::new(),
            events: Vec::new(),
            reused_episodes: 0,
            event_id: vec![0; n * n],
            orogeny_type: vec![0; n * n],
            features: Vec::new(),
            hotspot_tracks: Vec::new(),
            plumes: Vec::new(),
            relict_seeded_km2: 0.0,
            present,
            margins: Vec::new(),
            mantle: None,
            plate_motion: Vec::new(),
            stall_samples: Vec::new(),
            motion_windows: Vec::new(),
            stall_onsets: Vec::new(),
            history: crate::stages::tectonics::HistoryParams::default(),
            overlap: OverlapBudget::default(),
            contact_diag: None,
            supercontinent_centre: (0.0, 0.0),
            dispersal_centres: vec![(0.0, 0.0)],
            convergence_start: None,
            slab_stall: None,
            present_pairs: Vec::new(),
            late: None,
        }
    }

    #[test]
    fn shoulders_stand_outside_the_rift_higher_on_the_footwall_and_fade_with_age() {
        let n = 128;
        let p = RiftParams {
            shoulders: Shoulders::On,
            ..RiftParams::default()
        };
        let young = shoulder_field(&rift_world(n, 60..68, 2.0), &p, 7);
        let again = shoulder_field(&rift_world(n, 60..68, 2.0), &p, 7);
        let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<u64>>();
        assert_eq!(bits(&young.height_m), bits(&again.height_m));
        assert_eq!(bits(&young.footwall), bits(&again.footwall));
        let reach = libm::ceil((PI / 2.0 * 40_000.0 + 2400.0) / 4800.0) as usize;
        let (mut footwall_rows, mut flipped, mut max) = (0, [0usize; 2], 0.0f64);
        for z in 0..n {
            let row = |x: usize| young.height_m[z * n + x];
            for x in 60..68 {
                assert_eq!(row(x), 0.0, "inside the rift");
            }
            for x in (0..60 - reach).chain(68 + reach..n) {
                assert_eq!(row(x), 0.0, "beyond reach at {x}");
            }
            let (left, right) = (row(59), row(68));
            assert!(left > 0.0 && right > 0.0, "row {z}: {left} / {right}");
            // Each flank falls away from the fault.
            assert!(row(52) < left && row(76) < right);
            let (hi, lo) = (left.max(right), left.min(right));
            if hi >= 2.0 * lo {
                footwall_rows += 1;
                flipped[usize::from(left > right)] += 1;
            }
            max = max.max(hi);
            for x in [59, 68] {
                let c = z * n + x;
                let f = young.footwall[c];
                assert!((0.0..=1.0).contains(&f));
                let h = shoulder_height_m(&p, 2.0, f, young.distance_m[c]);
                assert!((young.height_m[c] - h).abs() < 1e-9);
                assert!((young.rate_m_myr[c] - h * 1000.0 / 1500.0).abs() < 1e-9);
                assert_eq!(young.distance_m[c], 2400.0);
            }
        }
        // Asymmetric on most of the rift, with the footwall on each side
        // somewhere along it; the crest under the young footwall's 1,500 m.
        assert!(
            footwall_rows > n / 2,
            "{footwall_rows} of {n} rows asymmetric"
        );
        assert!(flipped[0] > 0 && flipped[1] > 0, "{flipped:?}");
        assert!(max > 1200.0 && max <= 1500.0, "{max}");
        // An old rift keeps a few hundred metres.
        let old = shoulder_field(&rift_world(n, 60..68, 140.0), &p, 7);
        let old_max = old.height_m.iter().copied().fold(0.0, f64::max);
        assert!((300.0..600.0).contains(&old_max), "{old_max}");
        // The lattice wraps with the domain.
        let m = 6;
        for (x, z) in [(0.3, 1.7), (17.2, 99.9), (127.6, 4.0)] {
            let a = footwall_lattice(7, n, m, x, z);
            let b = footwall_lattice(7, n, m, x + n as f64, z - n as f64);
            assert!((a - b).abs() < 1e-12 && (-1.0..=1.0).contains(&a));
        }
    }

    #[test]
    fn specks_of_rift_code_and_holes_in_a_rift_carry_no_shoulders() {
        use crate::stages::tectonics::history::EventKind;
        let n = 128;
        let p = RiftParams {
            shoulders: Shoulders::On,
            ..RiftParams::default()
        };
        // A lone rift-coded cell and a 3 x 3 patch: under 2,500 km2.
        let mut h = rift_world(n, 0..0, 2.0);
        for c in [20 * n + 20, 90 * n + 30] {
            h.present.orogeny_type[c] = EventKind::Rift.code();
        }
        for z in 70..73 {
            for x in 100..103 {
                h.present.orogeny_type[z * n + x] = EventKind::Rift.code();
            }
        }
        let f = shoulder_field(&h, &p, 7);
        assert!(
            f.height_m.iter().all(|&v| v == 0.0),
            "a speck made a shoulder"
        );
        // A 2 x 2 hole inside a rift band takes none; the band's flanks do.
        let mut h = rift_world(n, 60..68, 2.0);
        for z in 50..52 {
            for x in 62..64 {
                h.present.orogeny_type[z * n + x] = 0;
            }
        }
        let f = shoulder_field(&h, &p, 7);
        for z in 50..52 {
            for x in 62..64 {
                assert_eq!(f.height_m[z * n + x], 0.0, "the hole at {x}, {z}");
            }
        }
        assert!(f.height_m[50 * n + 59] > 0.0 && f.height_m[50 * n + 68] > 0.0);
        // Component sizes wrap across the domain's edges.
        let mut ring = vec![false; 16];
        for x in [0, 3] {
            ring[x] = true;
        }
        let sizes = component_sizes(&ring, 4);
        assert_eq!((sizes[0], sizes[3], sizes[1]), (2, 2, 0));
    }

    #[test]
    fn fully_cooled_mckenzie_is_airy_on_the_thinned_crust() {
        for beta in [1.1, 1.5, 2.0, 3.0] {
            let total = initial_subsidence_m(beta, 35_000.0) + thermal_subsidence_full_m(beta);
            let airy = airy_subsidence_m(beta, 35_000.0);
            assert!(
                (total - airy).abs() <= 0.06 * airy,
                "beta {beta}: {total} against {airy}"
            );
        }
    }
}
