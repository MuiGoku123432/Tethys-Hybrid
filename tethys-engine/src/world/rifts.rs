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
}

impl Default for RiftParams {
    fn default() -> Self {
        Self {
            floor: FloorRule::Legacy,
            fill_myr: 60.0,
        }
    }
}

impl RiftParams {
    /// Whether this is today's floor (the section left out of the key).
    pub fn is_legacy(&self) -> bool {
        self.floor == FloorRule::Legacy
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
        if !(1.0..=1000.0).contains(&self.fill_myr) {
            return Err(ParamError {
                field: format!("{RIFTS_SECTION}.fill_myr"),
                message: format!("must be within 1..=1000, got {}", self.fill_myr),
            });
        }
        Ok(())
    }
}

/// The section as it is in force for `history`: under the proportional
/// history (`--preset breathe`) a section that does not name `floor` takes
/// `stretch` (DEC-P25-26), written into the section before it is resolved,
/// so the world key moves to that of `rifts.floor = stretch` spelled out; a
/// named value stays, so `--set rifts.floor=legacy` gives back today's floors
/// and key. Legacy and kinematic worlds keep the section as given (legacy by
/// default).
pub fn section_in_force(
    section: Option<&serde_json::Value>,
    history: &crate::stages::tectonics::HistoryParams,
) -> Option<serde_json::Value> {
    use crate::stages::tectonics::Contact;
    let mut section = section.cloned();
    if history.contact == Contact::Proportional {
        match &mut section {
            None => section = Some(serde_json::json!({ "floor": "stretch" })),
            Some(serde_json::Value::Object(map)) if !map.contains_key("floor") => {
                map.insert("floor".to_owned(), serde_json::json!("stretch"));
            }
            // A section naming the floor, or not an object (refused when it
            // is resolved), stays as given.
            Some(_) => {}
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
