//! The world-only `physical` parameter section: which rules drive the world
//! history's swells and regimes, and the knobs of the physical ones.
//!
//! It lives beside `TectonicsParams`, not in it: the per-tile cache keys hash
//! the whole tectonics section and are pinned, while the world key hashes this
//! section's canonical bytes as a stage of its own (`world_physical`).

use serde::{Deserialize, Serialize};

use crate::params::ParamError;

/// Bumped whenever the physical engine's code changes a world's bytes with the
/// same parameters; part of the world key (`world_physical` stage).
pub const PHYSICAL_CODE_VERSION: u32 = 8;

/// The allowed `physical.snapshots`: at least one earlier solve to difference
/// against, at most twelve so the extra solves stay inside the creation budget.
const SNAPSHOT_COUNT: std::ops::RangeInclusive<u32> = 1..=12;

/// Which rules make the world history's mantle swells and upper-plate regimes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rules {
    /// Dynamic topography from a layered-viscosity Stokes solve driven by the
    /// slab ledger replaces the continental swell noise.
    #[default]
    Physical,
    /// The pre-physical-engine rules, bit for bit: swell noise and the
    /// constant regime offset (the A/B switch, accepted debt until the
    /// physical rules win the flyover).
    Kinematic,
}

/// The `physical` parameter section (world-only).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PhysicalParams {
    /// The rules in force.
    pub rules: Rules,
    /// Share of a subducted slab's thermal mass anomaly the mantle solve sees:
    /// slab warming by diffusion, phase-change density effects and the
    /// reduction tomography finds, folded into one factor (RESEARCH A3).
    pub slab_density_scale: f32,
    /// How many times slower slabs sink below 660 km than above it (Ricard et
    /// al. 1993 find a tomography match for factors 2 to 5; RESEARCH A4).
    pub lower_mantle_slowdown: f32,
    /// Base slab dip in degrees (the dip law's `dip_0`; RESEARCH "Dip and arc
    /// distance").
    pub dip_base_deg: f32,
    /// How far the trench is anchored to the upper plate, 0 (free to roll back
    /// with the slab) to 1 (moves with the upper plate; the `a` of the trench
    /// velocity law).
    pub trench_anchor: f32,
    /// Rollback in mm/yr per unit of relative slab buoyancy (the `k_B` of the
    /// rollback law; at most 25 mm/yr of it ever applies).
    pub rollback_gain_mm_yr: f32,
    /// Share of the slab depth under the arc that places the arc: the arc sits
    /// at `arc_scale` x depth / tan(dip) from the trench (D-09).
    pub arc_scale: f32,
    /// Length in km along the trench over which each front cell's arc
    /// distance is averaged with its neighbours' before the volcanic front is
    /// placed (WR-03): the raw per-cell closing rate follows the raster's stair
    /// steps along an oblique trench, so unsmoothed arcs step by several cells
    /// between neighbouring front cells.
    pub arc_smooth_km: f32,
    /// Least distance in km between two plumes, and between a new plume and
    /// the existing ones (RESEARCH "Plume emergence" step 3), the same at every
    /// world width (user decision 2026-11-29; the plume count band scales with
    /// area instead).
    pub plume_separation_km: f32,
    /// Standard deviation in km of the smoothing applied to the upwelling
    /// before its maxima are taken (user decision 2026-11-29: the pick sees a
    /// band, the longest modes removed and the rest smoothed here).
    pub plume_filter_km: f32,
    /// Buoyancy flux of a plume in kg/s before its strength factor (Sleep
    /// 1990 puts hotspot fluxes at about 500 to 1,000 kg/s for the strong
    /// ones; RESEARCH "Plume emergence" step 4).
    pub plume_flux_kg_s: f32,
    /// Myr between the dynamic-topography snapshots whose differences give the
    /// uplift rate and age (D-16, D-22): the present solve plus `snapshots`
    /// earlier ones, `snapshot_myr` apart.
    pub snapshot_myr: f32,
    /// How many snapshot solves precede the present one; each costs well under
    /// a third of a second at the default width, and the cap keeps creation
    /// inside its time budget (D-16).
    pub snapshots: u32,
}

impl Default for PhysicalParams {
    fn default() -> Self {
        PhysicalParams {
            rules: Rules::Physical,
            slab_density_scale: 0.15,
            lower_mantle_slowdown: 4.0,
            dip_base_deg: 45.0,
            trench_anchor: 0.0,
            rollback_gain_mm_yr: 10.0,
            arc_scale: 0.5,
            arc_smooth_km: 50.0,
            plume_separation_km: 1800.0,
            plume_filter_km: 600.0,
            plume_flux_kg_s: 1150.0,
            snapshot_myr: 10.0,
            snapshots: 6,
        }
    }
}

impl PhysicalParams {
    /// Range checks naming `physical.{field}`. NaN fails every range check.
    ///
    /// # Errors
    ///
    /// The first field outside its range.
    pub fn validate(&self) -> Result<(), ParamError> {
        let ranges: [(&str, f32, f32, f32); 11] = [
            ("slab_density_scale", self.slab_density_scale, 0.0, 1.0),
            (
                "lower_mantle_slowdown",
                self.lower_mantle_slowdown,
                1.0,
                10.0,
            ),
            ("dip_base_deg", self.dip_base_deg, 20.0, 80.0),
            ("trench_anchor", self.trench_anchor, 0.0, 1.0),
            ("rollback_gain_mm_yr", self.rollback_gain_mm_yr, 0.0, 50.0),
            ("arc_scale", self.arc_scale, 0.1, 2.0),
            ("arc_smooth_km", self.arc_smooth_km, 5.0, 200.0),
            (
                "plume_separation_km",
                self.plume_separation_km,
                300.0,
                5000.0,
            ),
            ("plume_filter_km", self.plume_filter_km, 100.0, 2000.0),
            ("plume_flux_kg_s", self.plume_flux_kg_s, 0.0, 5000.0),
            ("snapshot_myr", self.snapshot_myr, 2.0, 30.0),
        ];
        for (field, value, lo, hi) in ranges {
            if !(lo..=hi).contains(&value) {
                return Err(ParamError {
                    field: format!("physical.{field}"),
                    message: format!("must be finite and in {lo}..={hi}"),
                });
            }
        }
        if !SNAPSHOT_COUNT.contains(&self.snapshots) {
            return Err(ParamError {
                field: "physical.snapshots".to_owned(),
                message: format!(
                    "must be in {}..={}",
                    SNAPSHOT_COUNT.start(),
                    SNAPSHOT_COUNT.end()
                ),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{Overrides, resolve_section};

    #[test]
    fn defaults_pass_validation() {
        PhysicalParams::default().validate().expect("defaults pass");
    }

    #[test]
    fn nan_fails_range_checks() {
        for field in 0..11 {
            let mut p = PhysicalParams::default();
            match field {
                0 => p.slab_density_scale = f32::NAN,
                1 => p.lower_mantle_slowdown = f32::NAN,
                2 => p.dip_base_deg = f32::NAN,
                3 => p.trench_anchor = f32::NAN,
                4 => p.rollback_gain_mm_yr = f32::NAN,
                5 => p.arc_scale = f32::NAN,
                6 => p.arc_smooth_km = f32::NAN,
                7 => p.plume_separation_km = f32::NAN,
                8 => p.plume_filter_km = f32::NAN,
                9 => p.plume_flux_kg_s = f32::NAN,
                _ => p.snapshot_myr = f32::NAN,
            }
            let err = p.validate().expect_err("NaN is out of range");
            assert!(err.field.starts_with("physical."), "{err:?}");
        }
        let low = PhysicalParams {
            dip_base_deg: 10.0,
            ..PhysicalParams::default()
        };
        assert_eq!(low.validate().unwrap_err().field, "physical.dip_base_deg");
        for arc_smooth_km in [4.9, 200.1] {
            let smooth = PhysicalParams {
                arc_smooth_km,
                ..PhysicalParams::default()
            };
            assert_eq!(
                smooth.validate().unwrap_err().field,
                "physical.arc_smooth_km"
            );
        }
        for snapshots in [0, 13] {
            let many = PhysicalParams {
                snapshots,
                ..PhysicalParams::default()
            };
            assert_eq!(many.validate().unwrap_err().field, "physical.snapshots");
        }
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let overrides =
            Overrides::from_json_bytes(br#"{"physical":{"sideways":1}}"#).expect("parses");
        let err = resolve_section::<PhysicalParams>(overrides.section("physical"), "physical")
            .expect_err("unknown field");
        assert_eq!(err.field, "physical.sideways");
    }

    #[test]
    fn rules_parse_from_snake_case_text() {
        let mut overrides = Overrides::default();
        overrides.set("physical.rules", "kinematic").expect("valid");
        let (p, _) = resolve_section::<PhysicalParams>(overrides.section("physical"), "physical")
            .expect("resolves");
        assert_eq!(p.rules, Rules::Kinematic);
        let mut bad = Overrides::default();
        bad.set("physical.rules", "sideways")
            .expect("parses as text");
        let err = resolve_section::<PhysicalParams>(bad.section("physical"), "physical")
            .expect_err("not a rule");
        assert_eq!(err.field, "physical.rules");
    }
}
