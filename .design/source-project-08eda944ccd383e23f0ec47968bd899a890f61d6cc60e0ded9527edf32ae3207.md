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
/// Slab depth under the arc, m, at the reference closing rate (England et al.
/// 2004, Syracuse and Abers 2006: about 100 km).
const ARC_DEPTH_M: f64 = 100e3;
/// How much shallower the arc's slab depth gets, m, per mm/yr of closing above
/// the reference (the depth under arcs falls with descent speed).
const ARC_DEPTH_M_PER_MM_YR: f64 = 500.0;
/// Range of the slab depth under the arc, m (England et al. 2004: about
/// 60-200 km observed, 100-130 km typical).
const ARC_DEPTH_RANGE_M: (f64, f64) = (70e3, 150e3);
/// Range of the arc distance, m: the validated bounds of `arc_distance_m`.
const ARC_DISTANCE_RANGE_M: (f64, f64) = (20e3, 300e3);
/// Range of the slab dip, degrees.
const DIP_RANGE_DEG: (f64, f64) = (20.0, 80.0);
/// Dip gained per Myr of slab age above the reference (Cruciani et al. 2005:
/// age and rate together correlate with dip; coefficient ASSUMED).
pub(super) const DIP_AGE_DEG_PER_MYR: f64 = 0.15;
/// Dip lost per mm/yr of closing above the reference (coefficient ASSUMED).
pub(super) const DIP_RATE_DEG_PER_MM_YR: f64 = 0.2;
/// Dip lost per mm/yr of seaward-positive upper-plate velocity: an advancing
/// upper plate flattens the slab (Lallemand et al. 2005 find dip follows the
/// upper plate's absolute motion; coefficient ASSUMED).
pub(super) const DIP_UPPER_DEG_PER_MM_YR: f64 = 0.25;
/// Closing rate at which the rate terms vanish, mm/yr.
pub(super) const DIP_REF_RATE_MM_YR: f64 = 50.0;
/// Slab age at which the age term vanishes, Myr.
pub(super) const DIP_REF_AGE_MYR: f64 = 60.0;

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
    /// Length along the trench, m, over which the per-cell arc distance is
    /// averaged before the volcanic front is placed (`rules::smooth_arcs`).
    pub(super) arc_smooth_m: f64,
    /// Base slab dip, degrees.
    pub(super) dip_base_deg: f64,
}

impl From<&PhysicalParams> for SubductionParams {
    fn from(p: &PhysicalParams) -> Self {
        SubductionParams {
            rollback_gain_mm_yr: f64::from(p.rollback_gain_mm_yr),
            trench_anchor: f64::from(p.trench_anchor),
            arc_scale: f64::from(p.arc_scale),
            arc_smooth_m: f64::from(p.arc_smooth_km) * 1000.0,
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

/// Slab dip in degrees at a front cell: the base dip, steeper for older slabs,
/// shallower for faster convergence and for an upper plate advancing on the
/// trench (D-10), within 20 to 80 degrees.
fn slab_dip_deg(input: &MarginInput, base_deg: f64) -> f64 {
    (base_deg + DIP_AGE_DEG_PER_MYR * (input.age_myr - DIP_REF_AGE_MYR)
        - DIP_RATE_DEG_PER_MM_YR * (input.closing_mm_yr - DIP_REF_RATE_MM_YR)
        - DIP_UPPER_DEG_PER_MM_YR * input.v_up)
        .clamp(DIP_RANGE_DEG.0, DIP_RANGE_DEG.1)
}

/// Distance in metres from the trench to the arc: `arc_scale` times the slab
/// depth under the arc over tan(dip) (D-09, D-20), within 20 to 300 km.
fn arc_distance_m(closing_mm_yr: f64, dip_deg: f64, arc_scale: f64) -> f64 {
    let depth = (ARC_DEPTH_M - ARC_DEPTH_M_PER_MM_YR * (closing_mm_yr - DIP_REF_RATE_MM_YR))
        .clamp(ARC_DEPTH_RANGE_M.0, ARC_DEPTH_RANGE_M.1);
    (arc_scale * depth / libm::tan(dip_deg.to_radians()))
        .clamp(ARC_DISTANCE_RANGE_M.0, ARC_DISTANCE_RANGE_M.1)
}

/// The laws at one front cell.
///
/// With `rollback_gain_mm_yr` and `trench_anchor` both 0 the regime driver is
/// `v_up + 0.5 * v_sub - offset_mm_yr` to the bit, the kinematic rule.
pub(super) fn margin(input: &MarginInput, p: &SubductionParams) -> Margin {
    let dip_deg = slab_dip_deg(input, p.dip_base_deg);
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
        arc_m: arc_distance_m(input.closing_mm_yr, dip_deg, p.arc_scale),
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
        arc_smooth_m: 50e3,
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
        // The slab's length along its own dip, which the dip law sets from age.
        let length = |age_myr: f64| {
            let dip = slab_dip_deg(&long(age_myr), GAIN.dip_base_deg);
            UPPER_MANTLE_BASE_M / libm::sin(dip.to_radians())
        };
        for age in [20.0, 40.0, 80.0, 100.0] {
            let relative = buoyancy(age, length(age)) / reference;
            let m = margin(&long(age), &GAIN);
            let want = (GAIN.rollback_gain_mm_yr * (relative - 1.0)).clamp(-25.0, 25.0);
            assert!((m.v_roll - 10.0 - want).abs() < 1e-9, "age {age}");
        }
        // Rollback follows buoyancy linearly below the cap: the same buoyancy
        // step gives the same rollback step.
        let roll = |b: f64| GAIN.rollback_gain_mm_yr * (b / reference - 1.0);
        let (b1, b2) = (buoyancy(40.0, length(40.0)), buoyancy(80.0, length(80.0)));
        assert!(roll(b1) > -25.0 && roll(b2) < 25.0 && roll(b2) > roll(b1));
        let mid = 0.5 * (b1 + b2);
        assert!((roll(mid) - 0.5 * (roll(b1) + roll(b2))).abs() < 1e-9);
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
    fn dip_follows_age_rate_and_upper_plate_motion() {
        let dip = |age_myr: f64, closing_mm_yr: f64, v_up: f64| {
            let i = MarginInput {
                age_myr,
                closing_mm_yr,
                ..input(v_up, 0.0)
            };
            slab_dip_deg(&i, 45.0)
        };
        assert_eq!(
            dip(60.0, 50.0, 0.0),
            45.0,
            "all terms vanish at the references"
        );
        assert!(
            dip(100.0, 50.0, 0.0) > dip(60.0, 50.0, 0.0),
            "older is steeper"
        );
        assert!(
            dip(60.0, 90.0, 0.0) < dip(60.0, 50.0, 0.0),
            "faster is shallower"
        );
        assert!(
            dip(60.0, 50.0, 30.0) < dip(60.0, 50.0, 0.0),
            "an advancing upper plate flattens the slab"
        );
        assert!(dip(60.0, 50.0, -30.0) > dip(60.0, 50.0, 0.0));
        assert_eq!(dip(1000.0, 0.0, -1000.0), 80.0);
        assert_eq!(dip(0.0, 1000.0, 1000.0), 20.0);
    }

    #[test]
    fn arc_distance_varies_with_dip() {
        let arc = |dip: f64| arc_distance_m(50.0, dip, 0.5);
        assert!((arc(45.0) - 50e3).abs() < 1e-6, "{}", arc(45.0));
        let mut last = f64::INFINITY;
        for dip in [25.0, 30.0, 40.0, 50.0, 60.0, 70.0] {
            let d = arc(dip);
            assert!(d < last, "dip {dip}: {d} not below {last}");
            last = d;
        }
        // Faster convergence reaches the arc's depth sooner; the bounds hold.
        assert!(arc_distance_m(100.0, 45.0, 0.5) < arc(45.0));
        assert_eq!(arc_distance_m(50.0, 80.0, 0.1), 20e3);
        assert_eq!(arc_distance_m(50.0, 20.0, 2.0), 300e3);
        // The arc shifts with the dip law end to end.
        let steep = margin(&input(-30.0, 0.0), &KINEMATIC);
        let flat = margin(&input(30.0, 0.0), &KINEMATIC);
        assert!(steep.dip_deg > flat.dip_deg && steep.arc_m < flat.arc_m);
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
