//! The world-only `seas` section (plan 02.6-11, DEC-P25-16): how the broad
//! pass draws inland seas, the enclosed water it keeps at structural depth
//! (`stages::crust::LOW_CAUSE_INLAND_SEA`).
//!
//! On the proportional history the collisions that close round an ocean
//! trap its floor inside the land: remnant basins of 23,000-243,000 km2 at
//! the age-depth of old ocean, about -5.5 km, with trench rims to -8 km
//! (`02.6-FUSING.md`, Task 2). The broad pass builds shelves only on open
//! sea, so they drew as deep-blue holes with no shelf. Real remnant basins
//! are shallower and rimmed: the Black Sea is about 2.2 km deep with a flat,
//! sediment-filled floor behind its shelf, the South Caspian about 1 km.
//!
//! Under `inland = shelf` an inland sea gets the open sea's margin (the same
//! shelf and continental slope `fill_margins` builds below every coast, from
//! the inland sea's own coasts) and its floor no deeper than `inland_floor_m`
//! below sea level: the slope runs down from the shelf edge at the crust
//! section's `slope_deg` until it meets the floor, and the floor is flat
//! there (sediment fill), so no cell is deeper than the cap and there is no
//! cliff. Both only raise cells, so coasts and land are unchanged.

use serde::{Deserialize, Serialize};

/// Bumps when the drawing under a non-legacy `seas` section changes; part
/// of the world key only when the section is not the default.
pub const SEAS_CODE_VERSION: u32 = 1;

/// The default of `SeaParams::inland_floor_m`: a remnant basin's depth (the
/// Black Sea's floor lies at about 2,200 m, flat behind its slope).
pub const INLAND_FLOOR_M: f64 = 2000.0;

/// How the broad pass draws an inland sea (`seas.inland`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InlandSea {
    /// Today's drawing, bit for bit: the structural depth, no shelf. The
    /// section's default, and the drawing of every legacy and kinematic
    /// world.
    #[default]
    Legacy,
    /// The open sea's shelf and slope from the inland sea's own coasts, and
    /// the floor capped at `inland_floor_m`. The default under
    /// `history.contact = proportional` ([`section_in_force`]).
    Shelf,
}

/// The world-only `seas` section. Its canonical bytes enter the world key
/// (as the `broad_seas` stage, after the broad pass's) only when it is not
/// the default, so every legacy key stays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SeaParams {
    /// `legacy` (the section's default) or `shelf` ([`InlandSea`]). Under
    /// `history.contact = proportional` a section not naming it takes
    /// `shelf` ([`section_in_force`]).
    pub inland: InlandSea,
    /// Under `inland = shelf`: the deepest an inland sea's floor lies, m
    /// below sea level (default `INLAND_FLOOR_M`). Range 500-6,000.
    pub inland_floor_m: f64,
}

impl Default for SeaParams {
    fn default() -> SeaParams {
        SeaParams {
            inland: InlandSea::Legacy,
            inland_floor_m: INLAND_FLOOR_M,
        }
    }
}

impl SeaParams {
    /// Whether this is today's drawing (the section left out of the key).
    pub fn is_legacy(&self) -> bool {
        *self == SeaParams::default()
    }

    /// Checks the ranges.
    pub fn validate(&self) -> Result<(), crate::params::ParamError> {
        if !(500.0..=6000.0).contains(&self.inland_floor_m) {
            return Err(crate::params::ParamError {
                field: "seas.inland_floor_m".to_owned(),
                message: format!("must be within 500..=6000, got {}", self.inland_floor_m),
            });
        }
        Ok(())
    }

    /// The inland seas' floor cap, m below sea level, when they take the
    /// open sea's margin; `None` draws them as today.
    pub fn inland_floor(&self) -> Option<f64> {
        match self.inland {
            InlandSea::Legacy => None,
            InlandSea::Shelf => Some(self.inland_floor_m),
        }
    }
}

/// The `seas` overrides in force for a world whose history section is
/// `history`: under `history.contact = proportional` a section that does not
/// name `inland` takes `inland = shelf`; a named value stays
/// (`seas.inland=legacy` gives back today's drawing). Legacy and kinematic
/// worlds keep the section as given, so their drawing stays today's. As for
/// the cut (`cut_rule::section_in_force`), the default is written into the
/// section before it is resolved, so the world key moves with it.
pub fn section_in_force(
    section: Option<&serde_json::Value>,
    history: &crate::stages::tectonics::HistoryParams,
) -> Option<serde_json::Value> {
    use crate::stages::tectonics::Contact;
    let mut section = section.cloned();
    if history.contact == Contact::Proportional {
        match &mut section {
            None => section = Some(serde_json::json!({ "inland": "shelf" })),
            Some(serde_json::Value::Object(map)) if !map.contains_key("inland") => {
                map.insert("inland".to_owned(), serde_json::json!("shelf"));
            }
            // A section naming its drawing, or not an object (refused when
            // it is resolved), stays as given.
            Some(_) => {}
        }
    }
    section
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{Overrides, resolve_section};
    use crate::stages::tectonics::HistoryParams;

    #[test]
    fn the_section_defaults_to_legacy_and_shelf_under_the_proportional_history() {
        let (p, _) = resolve_section::<SeaParams>(None, "seas").expect("resolves");
        assert!(p.is_legacy());
        assert_eq!(p.inland_floor(), None);
        p.validate().expect("valid");

        let legacy = HistoryParams::default();
        let proportional = HistoryParams {
            contact: crate::stages::tectonics::Contact::Proportional,
            ..HistoryParams::default()
        };
        let none = section_in_force(None, &legacy);
        let (p, _) = resolve_section::<SeaParams>(none.as_ref(), "seas").expect("resolves");
        assert!(p.is_legacy());
        let on = section_in_force(None, &proportional);
        let (p, _) = resolve_section::<SeaParams>(on.as_ref(), "seas").expect("resolves");
        assert_eq!(p.inland_floor(), Some(INLAND_FLOOR_M));

        let mut named = Overrides::default();
        named.set("seas.inland", "legacy").expect("valid");
        let kept = section_in_force(named.section("seas"), &proportional);
        let (p, _) = resolve_section::<SeaParams>(kept.as_ref(), "seas").expect("resolves");
        assert!(p.is_legacy());

        let mut floor = Overrides::default();
        floor.set("seas.inland_floor_m", "1500").expect("valid");
        let f = section_in_force(floor.section("seas"), &proportional);
        let (p, _) = resolve_section::<SeaParams>(f.as_ref(), "seas").expect("resolves");
        assert_eq!(p.inland_floor(), Some(1500.0));
        let bad = SeaParams {
            inland_floor_m: 100.0,
            ..SeaParams::default()
        };
        assert_eq!(
            bad.validate().expect_err("out of range").field,
            "seas.inland_floor_m"
        );
    }
}
