//! The subduction module: per trench front cell, the trench velocity that
//! slab buoyancy and plate motion give, the upper-plate regime that follows
//! from it, the slab dip and where the arc sits.
//!
//! These are semi-analytic closures in the manner of Royden and Husson (2006)
//! and Heuret and Lallemand (2005): trench migration linear in slab buoyancy,
//! partly anchored to the upper plate and bounded. The structure and the
//! signs follow the cited abstracts; the coefficients are this project's own
//! and ASSUMED (RESEARCH "Evidence status", A7). Everything here is a pure
//! scalar law: it knows nothing of plates, so trench motion changes only the
//! regime, never plate geometry (D-19).

use super::history::Cause;
use super::mantle::G;
use super::physical::PhysicalParams;
use super::slabs::{UPPER_MANTLE_BASE_M, mass_per_area_kg_m2};

/// Share of the downgoing plate's trench-normal speed that counts toward the
/// regime: the 0.5 of the kinematic rule R = Vup + 0.5 Vsub - c.
pub(super) const SUB_PULL_SHARE: f64 = 0.5;
/// Most the buoyancy term moves the rollback speed from its offset, mm/yr
/// (RESEARCH: old slabs must not dominate, Heuret and Lallemand 2005 find no
/// age correlation).
pub(super) const ROLLBACK_CAP_MM_YR: f64 = 25.0;
/// Fastest the trench moves either way, mm/yr (Heuret and Lallemand 2005:
/// about 50 mm/yr).
pub(super) const TRENCH_SPEED_CAP_MM_YR: f64 = 50.0;
/// Slab age at which the buoyancy reference is taken, Myr.
const BUOYANCY_REF_AGE_MYR: f64 = 60.0;
/// Slab length at which the buoyancy reference is taken, m.
const BUOYANCY_REF_LENGTH_M: f64 = 400e3;
/// Metres of slab per mm/yr of closing over one Myr.
const M_PER_MM_YR_MYR: f64 = 1e3;
/// Slab depth under the arc, m, before the dip law adjusts it (England et al.
/// 2004, Syracuse and Abers 2006: about 100 km).
const ARC_DEPTH_M: f64 = 100e3;

/// The knobs of the subduction laws, from `PhysicalParams`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct SubductionParams {
    /// Buoyancy gain `k_B`: mm/yr of rollback per unit of relative slab
    /// buoyancy.
    pub(super) rollback_gain_mm_yr: f64,
    /// Anchoring `a` of the trench to the upper plate, 0 (free) to 1.
    pub(super) trench_anchor: f64,
    /// Share of the slab depth under the arc that places the arc (D-09).
    pub(super) arc_scale: f64,
    /// Base slab dip, degrees.
    pub(super) dip_base_deg: f64,
}

impl From<&PhysicalParams> for SubductionParams {
    fn from(p: &PhysicalParams) -> Self {
        SubductionParams {
            rollback_gain_mm_yr: f64::from(p.rollback_gain_mm_yr),
            trench_anchor: f64::from(p.trench_anchor),
            arc_scale: f64::from(p.arc_scale),
            dip_base_deg: f64::from(p.dip_base_deg),
        }
    }
}

/// What one front cell gives the laws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct MarginInput {
    /// Overriding plate's trench-normal speed, mm/yr, seaward positive.
    pub(super) v_up: f64,
    /// Downgoing plate's trench-normal speed, mm/yr, trenchward positive.
    pub(super) v_sub: f64,
    /// Closing rate at the cell, mm/yr.
    pub(super) closing_mm_yr: f64,
    /// Age of the downgoing crust at the trench, Myr.
    pub(super) age_myr: f64,
    /// Myr the subduction episode has run.
    pub(super) episode_myr: f64,
    /// The rollback speed with no buoyancy anomaly: the world's regime offset
    /// `c`, mm/yr.
    pub(super) offset_mm_yr: f64,
}

/// What the laws give one front cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Margin {
    /// Slab rollback speed, mm/yr.
    pub(super) v_roll: f64,
    /// Trench velocity, mm/yr, seaward positive, within the speed cap.
    pub(super) v_trench: f64,
    /// The regime driver: positive shortens the upper plate, negative stretches
    /// it (`regime_of`).
    pub(super) r: f64,
    /// Slab dip, degrees.
    pub(super) dip_deg: f64,
    /// Distance from the trench to the arc, m.
    pub(super) arc_m: f64,
    /// Which term of R is larger.
    pub(super) cause: Cause,
}

/// Slab buoyancy per metre of trench, N/m: the half-space-cooling mass per
/// area of a plate `age_myr` old, times gravity, times the slab `length_m`.
fn buoyancy(age_myr: f64, length_m: f64) -> f64 {
    mass_per_area_kg_m2(age_myr) * G * length_m
}

/// The laws at one front cell.
///
/// With `rollback_gain_mm_yr` and `trench_anchor` both 0 the regime driver is
/// `v_up + 0.5 * v_sub - offset_mm_yr` to the bit, the kinematic rule.
pub(super) fn margin(input: &MarginInput, p: &SubductionParams) -> Margin {
    let dip_deg = p.dip_base_deg;
    let sin_dip = libm::sin(dip_deg.to_radians());
    let length_m = (UPPER_MANTLE_BASE_M / sin_dip)
        .min(input.closing_mm_yr.max(0.0) * input.episode_myr * M_PER_MM_YR_MYR);
    let relative =
        buoyancy(input.age_myr, length_m) / buoyancy(BUOYANCY_REF_AGE_MYR, BUOYANCY_REF_LENGTH_M);
    let anomaly =
        (p.rollback_gain_mm_yr * (relative - 1.0)).clamp(-ROLLBACK_CAP_MM_YR, ROLLBACK_CAP_MM_YR);
    let v_roll = input.offset_mm_yr + anomaly;
    let upper = input.v_up + SUB_PULL_SHARE * input.v_sub;
    let a = p.trench_anchor;
    // v_T = a v_up + (1 - a)(v_roll - phi v_sub); R = v_up - v_T. R is kept in
    // the factored form so the kinematic rule falls out bit for bit; the cap
    // bounds the trench velocity that is reported.
    let v_trench = (a * input.v_up + (1.0 - a) * (v_roll - SUB_PULL_SHARE * input.v_sub))
        .clamp(-TRENCH_SPEED_CAP_MM_YR, TRENCH_SPEED_CAP_MM_YR);
    let r = (1.0 - a) * (upper - v_roll);
    let cause = if upper.abs() >= v_roll.abs() {
        Cause::UpperPlate
    } else {
        Cause::Rollback
    };
    Margin {
        v_roll,
        v_trench,
        r,
        dip_deg,
        arc_m: p.arc_scale * ARC_DEPTH_M / libm::tan(dip_deg.to_radians()),
        cause,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINEMATIC: SubductionParams = SubductionParams {
        rollback_gain_mm_yr: 0.0,
        trench_anchor: 0.0,
        arc_scale: 0.5,
        dip_base_deg: 45.0,
    };
    const GAIN: SubductionParams = SubductionParams {
        rollback_gain_mm_yr: 10.0,
        ..KINEMATIC
    };

    fn input(v_up: f64, v_sub: f64) -> MarginInput {
        MarginInput {
            v_up,
            v_sub,
            closing_mm_yr: 50.0,
            age_myr: 60.0,
            episode_myr: 20.0,
            offset_mm_yr: 10.0,
        }
    }

    #[test]
    fn reduces_to_the_kinematic_rule() {
        let speeds = [-83.7, -30.0, -1.25, 0.0, 0.3, 17.0, 44.4, 120.0];
        for &v_up in &speeds {
            for &v_sub in &speeds {
                for (offset, age, episode) in
                    [(10.0, 60.0, 20.0), (0.0, 5.0, 0.0), (25.0, 140.0, 300.0)]
                {
                    let i = MarginInput {
                        offset_mm_yr: offset,
                        age_myr: age,
                        episode_myr: episode,
                        ..input(v_up, v_sub)
                    };
                    let m = margin(&i, &KINEMATIC);
                    let kinematic = v_up + 0.5 * v_sub - offset;
                    assert_eq!(
                        m.r.to_bits(),
                        kinematic.to_bits(),
                        "v_up {v_up}, v_sub {v_sub}, offset {offset}"
                    );
                }
            }
        }
    }

    #[test]
    fn rollback_grows_linearly_with_slab_buoyancy_and_is_capped() {
        let reference = buoyancy(BUOYANCY_REF_AGE_MYR, BUOYANCY_REF_LENGTH_M);
        // A long episode so the slab reaches the 660 km boundary at its dip.
        let long = |age_myr: f64| MarginInput {
            age_myr,
            episode_myr: 1000.0,
            ..input(0.0, 0.0)
        };
        let length = UPPER_MANTLE_BASE_M / libm::sin(45.0f64.to_radians());
        for age in [20.0, 40.0, 80.0, 100.0] {
            let relative = buoyancy(age, length) / reference;
            let m = margin(&long(age), &GAIN);
            let want = (GAIN.rollback_gain_mm_yr * (relative - 1.0)).clamp(-25.0, 25.0);
            assert!((m.v_roll - 10.0 - want).abs() < 1e-9, "age {age}");
        }
        // Equal steps in buoyancy give equal steps in rollback below the cap.
        let low = GAIN.rollback_gain_mm_yr * (buoyancy(40.0, length) / reference - 1.0);
        let high = GAIN.rollback_gain_mm_yr * (buoyancy(80.0, length) / reference - 1.0);
        assert!(low > -25.0 && high < 25.0 && high > low);
        let strong = SubductionParams {
            rollback_gain_mm_yr: 50.0,
            ..KINEMATIC
        };
        let capped = margin(&long(100.0), &strong);
        assert!((capped.v_roll - 10.0 - 25.0).abs() < 1e-9, "{capped:?}");
        let young = margin(&long(0.0), &strong);
        assert!((young.v_roll - 10.0 + 25.0).abs() < 1e-9, "{young:?}");
    }

    #[test]
    fn trench_velocity_is_clamped_to_50_mm_yr() {
        let anchored = SubductionParams {
            trench_anchor: 0.7,
            ..GAIN
        };
        for p in [KINEMATIC, GAIN, anchored] {
            for v_up in [-1000.0, -60.0, 0.0, 60.0, 1000.0] {
                for v_sub in [-1000.0, 0.0, 1000.0] {
                    let m = margin(&input(v_up, v_sub), &p);
                    assert!(
                        (-50.0..=50.0).contains(&m.v_trench),
                        "v_up {v_up}, v_sub {v_sub}: {}",
                        m.v_trench
                    );
                    assert!(m.r.is_finite() && m.arc_m.is_finite());
                }
            }
        }
    }

    #[test]
    fn regime_cause_names_the_larger_term() {
        // v_roll is the offset, 10 mm/yr, at the reference buoyancy of KINEMATIC.
        let upper = margin(&input(-20.0, 0.0), &KINEMATIC);
        assert_eq!(upper.cause, Cause::UpperPlate);
        let roll = margin(&input(2.0, 0.0), &KINEMATIC);
        assert_eq!(roll.cause, Cause::Rollback);
        // A tie goes to the upper plate.
        let tie = margin(&input(10.0, 0.0), &KINEMATIC);
        assert_eq!(tie.cause, Cause::UpperPlate);
    }
}
