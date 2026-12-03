//! The world-only `history` parameter section (phase 02.6, DEC-P25-05): the
//! rules that move the world history's plates, re-tuned behind settings whose
//! legacy values reproduce today's Physical world bit for bit.
//!
//! It lives beside `TectonicsParams`, not in it: the per-tile cache keys hash
//! the whole tectonics section and are pinned, and the per-tile path never
//! reads this section. The world key hashes its canonical bytes as a stage of
//! its own (`world_history`) only when it differs from the default, so the
//! key of every legacy world, and so every cached legacy world, stays valid.

use serde::{Deserialize, Serialize};

/// Bumped whenever the code behind a non-legacy `history` setting changes a
/// world's bytes with the same parameters; part of the world key
/// (`world_history` stage) when the section is not the default.
///
/// 2: the collision rule no longer thickens at the nominal closing rate under
/// the proportional contact rule (plan 02.6-03).
pub const HISTORY_CODE_VERSION: u32 = 2;

/// How continents in contact hold each other back on the world path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Contact {
    /// Today's rule, bit for bit: a plate takes the first of the wall scales
    /// (1, 1/2, 1/4, 0) that puts no more of its continental crust on another
    /// continent than stands there now, so one newly overlapping cell stops
    /// it; welded rift halves take the smaller scale; overlapping continent is
    /// consumed by the gather (`Plate::wall_scale`, shared with the per-tile
    /// path).
    #[default]
    Legacy,
    /// The contact rule of phase 02.6: a plate slows in proportion to the
    /// share of its advancing continental front that runs into another
    /// continent, down to a small residual in a full head-on collision;
    /// welded halves share the factor of their combined front; continental
    /// crust consumed by an overlap thickens the receiving continent near the
    /// contact, volume for volume (`history::contact`).
    Proportional,
}

/// What becomes of continental crust an overlap consumes under the
/// proportional contact rule (`history.overlap`; the legacy contact rule
/// deletes it whatever this says).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlapRule {
    /// Plan 02.6-02's rule: every metre of consumed crust thickens the
    /// continents within `contact::THICKEN_RADIUS_KM` of the contact up to
    /// `MAX_THICKNESS_M`, and what finds no room spreads over twice the
    /// radius, up to `contact::THICKEN_WIDENINGS` times (1,600 km). Long
    /// collisions so grow plateaus at the cap.
    #[default]
    Keep,
    /// Thicken near the contact only: the consumed crust fills the
    /// continents within `contact::THICKEN_RADIUS_KM` up to
    /// `MAX_THICKNESS_M`, and the rest goes back to the mantle (on Earth the
    /// lower crust and mantle lithosphere of a long collision sink with the
    /// slab or delaminate). The returned volume is reported, so the budget
    /// still balances: placed + returned = lost.
    Cap,
}

/// The `history` parameter section (world-only).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HistoryParams {
    /// The contact rule in force.
    pub contact: Contact,
    /// The fate of consumed crust under the proportional contact rule.
    pub overlap: OverlapRule,
}

impl HistoryParams {
    /// Whether every setting has its legacy value: the world history is
    /// today's Physical (or Kinematic) one and the world key leaves the
    /// section out.
    pub fn is_legacy(&self) -> bool {
        *self == HistoryParams::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{Overrides, resolve_section};

    #[test]
    fn the_default_is_legacy_and_proportional_parses() {
        let (p, _) = resolve_section::<HistoryParams>(None, "history").expect("resolves");
        assert!(p.is_legacy());
        assert_eq!(p.contact, Contact::Legacy);
        let mut overrides = Overrides::default();
        overrides
            .set("history.contact", "proportional")
            .expect("valid");
        let (p, _) = resolve_section::<HistoryParams>(overrides.section("history"), "history")
            .expect("resolves");
        assert_eq!(p.contact, Contact::Proportional);
        assert_eq!(p.overlap, OverlapRule::Keep);
        assert!(!p.is_legacy());
        overrides.set("history.overlap", "cap").expect("valid");
        let (p, _) = resolve_section::<HistoryParams>(overrides.section("history"), "history")
            .expect("resolves");
        assert_eq!(p.overlap, OverlapRule::Cap);
    }

    #[test]
    fn unknown_fields_and_values_are_rejected() {
        let overrides =
            Overrides::from_json_bytes(br#"{"history":{"sideways":1}}"#).expect("parses");
        let err = resolve_section::<HistoryParams>(overrides.section("history"), "history")
            .expect_err("unknown field");
        assert_eq!(err.field, "history.sideways");
        let mut bad = Overrides::default();
        bad.set("history.contact", "sticky")
            .expect("parses as text");
        let err = resolve_section::<HistoryParams>(bad.section("history"), "history")
            .expect_err("not a contact rule");
        assert_eq!(err.field, "history.contact");
    }
}
