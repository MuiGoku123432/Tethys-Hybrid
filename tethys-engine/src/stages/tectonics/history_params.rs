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

use crate::params::ParamError;

/// Bumped whenever the code behind a non-legacy `history` setting changes a
/// world's bytes with the same parameters; part of the world key
/// (`world_history` stage) when the section is not the default.
///
/// (Plan 02.6-04's `history.overlap = stiff` is a new setting; it changes no
/// keep or cap world, so the version stays.)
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
    /// Cap that still stiffens (plan 02.6-04): the consumed crust thickens
    /// the continents within `contact::STIFF_RADIUS_KM` of the contact up to
    /// `MAX_THICKNESS_M` (the first two of `Keep`'s radii), and the rest goes
    /// back to the mantle and is reported, as under `Cap`. The returned
    /// volume still fills the belt in the contact factor's room term: it is
    /// spread exactly as `Keep` would spread it (out to 1,600 km), as a
    /// virtual fill (`Local::fill`) the room term counts with the thickness
    /// and that relaxes like it, so the contact stiffens as the belt fills,
    /// as under `Keep`, without the plateau.
    Stiff,
}

/// How the proportional contact rule measures a weld group's contact
/// (`history.contact_measure`, plan 02.6-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContactMeasure {
    /// Plan 02.6-02's measure: the share of the group's advancing
    /// continental front that runs into another continent
    /// (`contact::contact_share`). A short contact on a long front stays
    /// near 0, so a large plate ploughs through a small piece.
    #[default]
    Share,
    /// The length of the contact, km, against the fixed scale
    /// `contact_scale_km` (a contact of that length or more counts as a full
    /// head-on collision), divided by the group's drive: a group larger than
    /// `contact_drive_km2` brings proportionally more drive, so the same
    /// contact takes a smaller share of it (`contact::length_contact`).
    Length,
}

/// What replaces the pull to the centre in the late history
/// (`history.late`, plan 02.6-07). Since plan 02.6-08 (DEC-P25-13) the
/// default is `centres`, read only under `history.contact = proportional`
/// (as the terrane weld is): a world on the legacy contact rule runs today's
/// attractors whatever this says (`HistoryParams::late_in_force`).
///
/// Under `attractors` the continents converge on today's attractor points
/// from the end of dispersal (`world_layout::BREAKUP`, 80-90 % of the
/// history). Under every other value there is no attractor phase: dispersal
/// (and the free drift after the drift budget) runs on, and at
/// `history.late_myr` before the present (`none` excepted) every plate takes
/// a new motion drawn once from the seed and the world at that step
/// (`late::late_motions`), kept to the present.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Late {
    /// Today's convergence phase, bit for bit: the legacy value, and what
    /// every world on the legacy contact rule runs.
    Attractors,
    /// (r0) No late step: the plates keep the motion they have, dispersal
    /// and free drift continuing to the present.
    None,
    /// (A) New poles: every plate a new seeded heading, speed and spin.
    Poles,
    /// (B) Assigned boundary mix: each plate pair along a present boundary
    /// gets a class (converging, diverging, sliding) toward a target mix by
    /// boundary length in every quarter, then the plate velocities that best
    /// give those relative motions (least squares).
    Mix,
    /// (C) Slab pull: plates head toward the margins where their own ocean
    /// floor meets another plate's continent (a trench proxy) and away from
    /// young ridges, at a speed growing with their trench share.
    SlabPull,
    /// (D) Late centres: two or three new divergence centres spread across
    /// the map, away from the old supercontinent centre; every plate moves
    /// away from the nearest. The default (DEC-P25-13).
    #[default]
    Centres,
    /// (A)+(C): the slab-pull heading turned by a seeded angle and its speed
    /// blended with a seeded one (`late::POLES_PULL_*`).
    PolesPull,
    /// (D)+(C): half the centres heading, half the slab-pull heading.
    CentresPull,
}

/// The `history` parameter section (world-only).
///
/// The dispersal settings (plan 02.6-03, options for the user to compare;
/// none is a default) shape where the supercontinent's pieces go. Today every
/// piece heads straight away from one centre, so the pieces converge on the
/// seam lines opposite it, pile up there and stall (02.6-FLYOVER-1). Each
/// setting's legacy value reproduces today's world bit for bit. The keys are
/// `history.dispersal.*` (flat fields: `--set` takes one dot after the
/// section).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HistoryParams {
    /// The contact rule in force.
    pub contact: Contact,
    /// The fate of consumed crust under the proportional contact rule.
    pub overlap: OverlapRule,
    /// (a) Share of the domain the starting landmass (or all of them
    /// together) covers, before its rifts open: legacy 0.55. A smaller
    /// landmass leaves more ocean for its pieces to spread into before they
    /// meet, at the cost of land: today 0.55 ends at 25-31 % continental
    /// crust (DEC-P22-06 wants 25-35 % land). Range 0.2-0.6.
    #[serde(rename = "dispersal.landmass")]
    pub landmass: f64,
    /// (b) How many starting landmasses share that area: 1 (legacy), 2 or
    /// 3, as far apart as the torus allows (`world_layout::landmass_centres`:
    /// two at half the side on both axes, three about 0.52 of the side apart),
    /// the area split exactly between them, each with its own hashed shape.
    /// Every piece disperses from the centre of the landmass nearest it, so
    /// pieces meet along the lines between landmasses instead of one far
    /// seam.
    #[serde(rename = "dispersal.landmasses")]
    pub landmasses: u8,
    /// (c) Drift budget: a piece stops dispersing once it has travelled this
    /// share of half the domain side (or once its continental centroid is
    /// within `DISPERSAL_SEAM_NEAR` of the far seam), and drifts freely and
    /// slowly from then on (its hashed heading at
    /// `history::FREE_DRIFT_SPEED` of the top speed) until convergence. 0
    /// (legacy) is no budget. Range 0-1; 0.4-0.6 ends dispersal well before
    /// the far seam for most pieces.
    #[serde(rename = "dispersal.budget")]
    pub budget: f64,
    /// (d) Swirl: every dispersing piece's heading turns by this many
    /// degrees from straight away from its centre (anticlockwise in x, z),
    /// so the pieces spiral out and pieces from opposite sides reach the far
    /// seam at different places instead of the same one. 0 (legacy). Range
    /// -80 to 80.
    #[serde(rename = "dispersal.swirl_deg")]
    pub swirl_deg: f64,
    /// (d) Sideways drift: every dispersing piece's heading gains a hashed
    /// sideways component of up to this share of its outward one (each piece
    /// its own, -1 to 1 times this), so neighbours fan out. 0 (legacy).
    /// Range 0-1 (1 turns a heading by up to 45 degrees).
    #[serde(rename = "dispersal.sideways")]
    pub sideways: f64,
    /// The contact residual under `history.overlap = stiff` (plan 02.6-04):
    /// the share of its step a plate keeps in a full head-on collision with
    /// fresh crust, which sets the contact factor's resistance
    /// (`contact::contact_factor_with`). Default `STIFF_RESIDUAL` (0.05, frozen
    /// by DEC-P25-10; plan 02.6-04 started at 0.1, half of keep's
    /// `contact::CONTACT_RESIDUAL`, 0.2): under keep with dispersal
    /// (c), 89-94 % of the crust the overlaps consume goes after a plate has
    /// travelled more than 200 km past its first contact, and the median plate
    /// travels 740-1,170 km from its first contact before it stalls. Range
    /// 0.01-0.2 (never 0: one cell of contact never stops a plate). Read only
    /// under `stiff`. It is part of every non-legacy section's canonical
    /// bytes, so plan 02.6-03's cached proportional worlds get new keys (same
    /// bytes); legacy worlds leave the section out and keep theirs.
    pub stiff_residual: f64,
    /// The radius, km, within which `history.overlap = stiff` thickens:
    /// one of keep's radii, 100 (default, `STIFF_RADIUS_DEFAULT_KM`, frozen
    /// by DEC-P25-10), 200 (plan 02.6-04's, `contact::STIFF_RADIUS_KM`) or
    /// 400. Read only under `stiff`.
    pub stiff_radius_km: f64,
    /// How the contact rule measures contact (plan 02.6-05): `share`
    /// (default, plan 02.6-02) or `length`. Read only under
    /// `history.contact = proportional`. Like the stiff settings, it is part
    /// of every non-legacy section's canonical bytes, so earlier proportional
    /// worlds get new keys (same bytes); legacy worlds keep theirs.
    pub contact_measure: ContactMeasure,
    /// Under `contact_measure = length`: the contact length, km, that counts
    /// as a full head-on collision for a group of up to `contact_drive_km2`
    /// (default `CONTACT_SCALE_KM`). Range 50-2,000.
    pub contact_scale_km: f64,
    /// Under `contact_measure = length`: the plate area, km2, whose drive the
    /// contact scale and the residual are set for (default
    /// `CONTACT_DRIVE_KM2`). A weld group of area A above it divides its
    /// contact by A / this (its drive, basal traction and the pull of its
    /// margins, grows with its area; the collision's resistance with the
    /// contact's length); groups at or below it take the contact as it is. 0
    /// turns the drive off (every group against the fixed scale). Range 0 or
    /// 10,000-100,000,000.
    pub contact_drive_km2: f64,
    /// The stranded-terrane weld (plan 02.6-06, VISION-REGISTER V28.009),
    /// km2 of continental crust: at a pair's first firm contact, a partner
    /// whose weld group holds less continent than this welds onto the
    /// overriding plate as land instead of being consumed (`weld`), and the
    /// crust consumed from such small partners before then thickens their
    /// suture only to `contact::TERRANE_SUTURE_M`. 0 is off; the default is
    /// `TERRANE_WELD_KM2` (250,000, about 500 km across; DEC-P25-11, plan
    /// 02.6-07; plan 02.6-06's default was 0). Range 0-10,000,000. Read only
    /// under `history.contact = proportional`, so a legacy world spelling
    /// out 0 still runs today's history (its key moves, its bytes do not).
    pub terrane_weld_km2: f64,
    /// The collision weld (plan 02.6-06), Myr: a pair that has had a firm
    /// contact and stood side by side, both groups slower than the speed
    /// rule's stall line, for this long welds into one plate (`weld`). 0
    /// (default) is off. Range 0-100. Read only under `history.contact =
    /// proportional`.
    pub collision_weld_myr: f64,
    /// What replaces the pull to the centre in the late history (plan
    /// 02.6-07): `attractors` (today's, the legacy rule's), `none`, `poles`,
    /// `mix`, `slab_pull`, `centres` (default since plan 02.6-08,
    /// DEC-P25-13), `poles_pull`, `centres_pull` ([`Late`]). Read only under
    /// `history.contact = proportional` ([`HistoryParams::late_in_force`]),
    /// so a legacy world spelling out another value still runs today's
    /// attractors (its key moves, its bytes do not).
    pub late: Late,
    /// The late reorganisation's start, Myr before the present (default
    /// `LATE_MYR`, 15 since plan 02.6-09, DEC-P25-14). Range 5-60. Read only when the late rule in force is
    /// neither `attractors` nor `none`.
    pub late_myr: f64,
    /// (Plan 02.6-10, option (a), fewer and larger pieces) The share of
    /// today's count of continental plates seeded in the supercontinent
    /// (`world_layout::LAND_PLATES`, 42-60): each carries one piece away, so
    /// at 0.5 the pieces are half as many (21-30) and twice as large, and
    /// there are fewer of them to collide and fuse. 1 (legacy) is today's
    /// count, bit for bit. Range 0.3-1.
    #[serde(rename = "dispersal.pieces")]
    pub pieces: f64,
    /// (Plan 02.6-10, options (b) and (c)) Where the late centres stand
    /// ([`LatePlace`]): `seeded` (legacy), `window` or `necks`. Read only when
    /// the late rule in force draws centres (`centres`, `centres_pull`).
    pub late_place: LatePlace,
}

/// Where the late reorganisation's divergence centres stand (`history.
/// late_place`, plan 02.6-10). Every plate moves away from the nearest
/// centre (`late::away_from_centres`), so plates on either side of the
/// bisector between two centres close on each other there: today's seeded
/// centres inside the planned window draw pieces together along those lines
/// and fuse them inside the playable square.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LatePlace {
    /// Today's: two or three seeded centres inside the planned window
    /// (`late::late_centres`), bit for bit.
    #[default]
    Seeded,
    /// (b) Keep them apart: one centre, the planned window's own centre.
    /// Every plate moves straight away from it, faster the further it
    /// stands (as dispersal does), so the pieces round the window spread
    /// apart like dots on an inflating balloon and the only bisector, where
    /// pieces close on each other, is the domain's far side, which the
    /// playable square leaves out.
    Window,
    /// (c) Re-rift the necks: today's seeded centres plus one on each of
    /// the largest land necks at the reorganisation (`late::neck_centres`):
    /// a narrow continental bridge between two large pieces. The plates on
    /// either side of a neck are nearest its centre and move apart from it,
    /// so a mass joined by a neck splits there with sea between the halves;
    /// the rest moves as under `seeded`. A neck inside one plate (a weld
    /// group merged into one) does not split: that needs a new rift.
    Necks,
}

/// The default of `HistoryParams::late_myr`: the reorganisation 15 Myr
/// before the present (DEC-P25-14, plan 02.6-09). Plates on new headings
/// that run into a continent re-stall within a few Myr (gaps of 100-300 km
/// at 20-80 mm/yr), so a short start leaves the least time to freeze again
/// before the motion bar's last 10 Myr window. Of the starts tested (15, 20
/// and 30 Myr), 15 is the only one passing the firm-collision guard at the
/// median over the three tuning seeds (59 % against 68 % at 20 Myr, plan
/// 02.6-08). Plan 02.6-08's default was 20; its worlds reproduce with
/// `history.late_myr=20` set.
pub const LATE_MYR: f64 = 15.0;

/// The default of `HistoryParams::terrane_weld_km2`: the stranded-terrane
/// weld joins the frozen contact rule at 250,000 km2 (DEC-P25-11). It is read
/// only under `history.contact = proportional`, so legacy and kinematic
/// worlds are unchanged; plan 02.6-06's welds-off worlds reproduce with
/// `history.terrane_weld_km2=0` set.
pub const TERRANE_WELD_KM2: f64 = 250_000.0;

/// The default of `HistoryParams::stiff_residual`: the frozen contact rule's
/// (DEC-P25-10, plan 02.6-05's round 2). Plan 02.6-04's default was 0.1;
/// its worlds reproduce with `history.stiff_residual=0.1` set.
pub const STIFF_RESIDUAL: f64 = 0.05;

/// The default of `HistoryParams::stiff_radius_km`: the frozen contact
/// rule's (DEC-P25-10). Plan 02.6-04's default was `contact::STIFF_RADIUS_KM`
/// (200 km); its worlds reproduce with `history.stiff_radius_km=200` set.
pub const STIFF_RADIUS_DEFAULT_KM: f64 = 100.0;

/// The default of `HistoryParams::contact_scale_km`: the frozen contact
/// rule's (DEC-P25-10, plan 02.6-05's round 2), a contact of 100 km giving
/// the full residual so a large plate that runs into a small piece slows
/// firmly. Plan 02.6-05's first default was 300 km (a third of a mean
/// plate's width, the Alpine arc's western end); its round-1 worlds
/// reproduce with `history.contact_scale_km=300` set.
pub const CONTACT_SCALE_KM: f64 = 100.0;

/// The default of `HistoryParams::contact_drive_km2`: a plate about 1,000
/// km across, a little above the mean plate of these worlds; only the
/// largest plates of a world reach several times it.
pub const CONTACT_DRIVE_KM2: f64 = 1_000_000.0;

impl Default for HistoryParams {
    fn default() -> HistoryParams {
        HistoryParams {
            contact: Contact::default(),
            overlap: OverlapRule::default(),
            landmass: super::world_layout::SUPERCONTINENT_AREA_FRAC,
            landmasses: 1,
            budget: 0.0,
            swirl_deg: 0.0,
            sideways: 0.0,
            stiff_residual: STIFF_RESIDUAL,
            stiff_radius_km: STIFF_RADIUS_DEFAULT_KM,
            contact_measure: ContactMeasure::default(),
            contact_scale_km: CONTACT_SCALE_KM,
            contact_drive_km2: CONTACT_DRIVE_KM2,
            terrane_weld_km2: TERRANE_WELD_KM2,
            collision_weld_myr: 0.0,
            late: Late::default(),
            late_myr: LATE_MYR,
            pieces: 1.0,
            late_place: LatePlace::default(),
        }
    }
}

/// A piece of the supercontinent stops dispersing (`budget`) once its
/// continental centroid is this far from its dispersal centre, as a share of
/// half the side (the larger wrapped axis offset; the far-seam ring starts at
/// 0.75), whatever it has travelled.
pub const DISPERSAL_SEAM_NEAR: f64 = 0.8;

impl HistoryParams {
    /// Whether every setting has its legacy value: the world history is
    /// today's Physical (or Kinematic) one and the world key leaves the
    /// section out.
    pub fn is_legacy(&self) -> bool {
        *self == HistoryParams::default()
    }

    /// Checks the dispersal settings' ranges.
    pub fn validate(&self) -> Result<(), ParamError> {
        let ranges = [
            ("dispersal.landmass", self.landmass, 0.2, 0.6),
            ("dispersal.landmasses", f64::from(self.landmasses), 1.0, 3.0),
            ("dispersal.budget", self.budget, 0.0, 1.0),
            ("dispersal.swirl_deg", self.swirl_deg, -80.0, 80.0),
            ("dispersal.sideways", self.sideways, 0.0, 1.0),
            ("stiff_residual", self.stiff_residual, 0.01, 0.2),
            ("contact_scale_km", self.contact_scale_km, 50.0, 2000.0),
            ("contact_drive_km2", self.contact_drive_km2, 0.0, 1e8),
            ("terrane_weld_km2", self.terrane_weld_km2, 0.0, 1e7),
            ("collision_weld_myr", self.collision_weld_myr, 0.0, 100.0),
            ("late_myr", self.late_myr, 5.0, 60.0),
            ("dispersal.pieces", self.pieces, 0.3, 1.0),
        ];
        if self.contact_drive_km2 > 0.0 && self.contact_drive_km2 < 10_000.0 {
            return Err(ParamError {
                field: "history.contact_drive_km2".to_owned(),
                message: format!(
                    "must be 0 (off) or within 10000..=100000000, got {}",
                    self.contact_drive_km2
                ),
            });
        }
        if self.stiff_radii_checked().is_none() {
            return Err(ParamError {
                field: "history.stiff_radius_km".to_owned(),
                message: format!("must be 100, 200 or 400, got {}", self.stiff_radius_km),
            });
        }
        for (name, v, lo, hi) in ranges {
            if !(lo..=hi).contains(&v) {
                return Err(ParamError {
                    field: format!("history.{name}"),
                    message: format!("must be within {lo}..={hi}, got {v}"),
                });
            }
        }
        Ok(())
    }

    fn stiff_radii_checked(&self) -> Option<usize> {
        super::contact::stiff_radii(self.stiff_radius_km)
    }

    /// How many of keep's radii `stiff` thickens over
    /// (`contact::stiff_radii`; 2 for a radius `validate` would refuse).
    pub fn stiff_radii(&self) -> usize {
        self.stiff_radii_checked().unwrap_or(2)
    }

    /// The late rule the history runs: `late` under the proportional
    /// contact rule, today's attractors under the legacy one (DEC-P25-13).
    pub fn late_in_force(&self) -> Late {
        match self.contact {
            Contact::Proportional => self.late,
            Contact::Legacy => Late::Attractors,
        }
    }

    /// The swirl in radians.
    pub fn swirl_rad(&self) -> f64 {
        self.swirl_deg.to_radians()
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
    fn dispersal_settings_parse_validate_and_leave_legacy_alone() {
        let mut overrides = Overrides::default();
        for (k, v) in [
            ("history.dispersal.landmass", "0.4"),
            ("history.dispersal.landmasses", "3"),
            ("history.dispersal.budget", "0.5"),
            ("history.dispersal.swirl_deg", "30"),
            ("history.dispersal.sideways", "0.5"),
        ] {
            overrides.set(k, v).expect("valid");
        }
        let (p, _) = resolve_section::<HistoryParams>(overrides.section("history"), "history")
            .expect("resolves");
        assert_eq!(
            (p.landmass, p.landmasses, p.budget, p.swirl_deg, p.sideways),
            (0.4, 3, 0.5, 30.0, 0.5)
        );
        assert!(!p.is_legacy());
        p.validate().expect("in range");
        let bad = HistoryParams {
            landmasses: 4,
            ..HistoryParams::default()
        };
        assert_eq!(
            bad.validate().expect_err("out of range").field,
            "history.dispersal.landmasses"
        );
        // Spelling out the legacy values keeps the section legacy.
        let mut same = Overrides::default();
        same.set("history.dispersal.landmass", "0.55")
            .expect("valid");
        same.set("history.dispersal.landmasses", "1")
            .expect("valid");
        let (p, _) =
            resolve_section::<HistoryParams>(same.section("history"), "history").expect("resolves");
        assert!(p.is_legacy());
        HistoryParams::default()
            .validate()
            .expect("legacy is valid");
    }

    #[test]
    fn stiff_and_its_residual_parse_and_validate() {
        let mut overrides = Overrides::default();
        overrides
            .set("history.contact", "proportional")
            .expect("valid");
        overrides.set("history.overlap", "stiff").expect("valid");
        let (p, _) = resolve_section::<HistoryParams>(overrides.section("history"), "history")
            .expect("resolves");
        assert_eq!(p.overlap, OverlapRule::Stiff);
        assert_eq!(p.stiff_residual, STIFF_RESIDUAL);
        p.validate().expect("in range");
        overrides
            .set("history.stiff_residual", "0.2")
            .expect("valid");
        let (p, _) = resolve_section::<HistoryParams>(overrides.section("history"), "history")
            .expect("resolves");
        assert_eq!(p.stiff_residual, 0.2);
        // Spelled out at its default it leaves the section legacy.
        let mut alone = Overrides::default();
        alone.set("history.stiff_residual", "0.05").expect("valid");
        alone.set("history.stiff_radius_km", "100").expect("valid");
        let (p, _) = resolve_section::<HistoryParams>(alone.section("history"), "history")
            .expect("resolves");
        assert!(p.is_legacy());
        let zero = HistoryParams {
            stiff_residual: 0.0,
            ..HistoryParams::default()
        };
        assert_eq!(
            zero.validate().expect_err("0 stops plates").field,
            "history.stiff_residual"
        );
    }

    #[test]
    fn the_contact_length_settings_parse_and_validate() {
        let mut overrides = Overrides::default();
        for (k, v) in [
            ("history.contact", "proportional"),
            ("history.contact_measure", "length"),
            ("history.contact_scale_km", "200"),
            ("history.contact_drive_km2", "2000000"),
        ] {
            overrides.set(k, v).expect("valid");
        }
        let (p, _) = resolve_section::<HistoryParams>(overrides.section("history"), "history")
            .expect("resolves");
        assert_eq!(p.contact_measure, ContactMeasure::Length);
        assert_eq!((p.contact_scale_km, p.contact_drive_km2), (200.0, 2e6));
        p.validate().expect("in range");
        // At their defaults they leave the section legacy.
        let mut alone = Overrides::default();
        alone
            .set("history.contact_measure", "share")
            .expect("valid");
        alone.set("history.contact_scale_km", "100").expect("valid");
        alone
            .set("history.contact_drive_km2", "1000000")
            .expect("valid");
        let (p, _) = resolve_section::<HistoryParams>(alone.section("history"), "history")
            .expect("resolves");
        assert!(p.is_legacy());
        for (bad, field) in [
            (
                HistoryParams {
                    contact_scale_km: 10.0,
                    ..HistoryParams::default()
                },
                "history.contact_scale_km",
            ),
            (
                HistoryParams {
                    contact_drive_km2: 5000.0,
                    ..HistoryParams::default()
                },
                "history.contact_drive_km2",
            ),
        ] {
            assert_eq!(bad.validate().expect_err("out of range").field, field);
        }
        HistoryParams {
            contact_drive_km2: 0.0,
            ..HistoryParams::default()
        }
        .validate()
        .expect("0 turns the drive off");
    }

    #[test]
    fn the_weld_settings_parse_validate_and_default_to_the_terrane_weld() {
        let p = HistoryParams::default();
        assert_eq!(
            (p.terrane_weld_km2, p.collision_weld_myr),
            (TERRANE_WELD_KM2, 0.0)
        );
        assert_eq!(TERRANE_WELD_KM2, 250_000.0);
        let mut overrides = Overrides::default();
        for (k, v) in [
            ("history.contact", "proportional"),
            ("history.terrane_weld_km2", "250000"),
            ("history.collision_weld_myr", "10"),
        ] {
            overrides.set(k, v).expect("valid");
        }
        let (p, _) = resolve_section::<HistoryParams>(overrides.section("history"), "history")
            .expect("resolves");
        assert_eq!(
            (p.terrane_weld_km2, p.collision_weld_myr),
            (250_000.0, 10.0)
        );
        p.validate().expect("in range");
        let mut alone = Overrides::default();
        alone
            .set("history.terrane_weld_km2", "250000")
            .expect("valid");
        alone.set("history.collision_weld_myr", "0").expect("valid");
        let (p, _) = resolve_section::<HistoryParams>(alone.section("history"), "history")
            .expect("resolves");
        assert!(p.is_legacy());
        // Plan 02.6-06's welds-off worlds spell out 0.
        let mut off = Overrides::default();
        off.set("history.terrane_weld_km2", "0").expect("valid");
        let (p, _) =
            resolve_section::<HistoryParams>(off.section("history"), "history").expect("resolves");
        assert_eq!(p.terrane_weld_km2, 0.0);
        assert!(!p.is_legacy());
        let bad = HistoryParams {
            collision_weld_myr: 200.0,
            ..HistoryParams::default()
        };
        assert_eq!(
            bad.validate().expect_err("out of range").field,
            "history.collision_weld_myr"
        );
    }

    #[test]
    fn the_late_settings_parse_validate_and_default_to_centres_under_proportional() {
        let p = HistoryParams::default();
        assert_eq!((p.late, p.late_myr), (Late::Centres, LATE_MYR));
        // DEC-P25-14: late centres start 15 Myr before the present.
        assert_eq!(LATE_MYR, 15.0);
        // The legacy contact rule runs today's attractors whatever `late`
        // says; the proportional rule runs `late`.
        assert_eq!(p.late_in_force(), Late::Attractors);
        let poles = HistoryParams {
            late: Late::Poles,
            ..HistoryParams::default()
        };
        assert_eq!(poles.late_in_force(), Late::Attractors);
        let proportional = HistoryParams {
            contact: Contact::Proportional,
            ..HistoryParams::default()
        };
        assert_eq!(proportional.late_in_force(), Late::Centres);
        assert_eq!(
            HistoryParams {
                late: Late::Attractors,
                ..proportional.clone()
            }
            .late_in_force(),
            Late::Attractors
        );
        for (text, late) in [
            ("attractors", Late::Attractors),
            ("none", Late::None),
            ("poles", Late::Poles),
            ("mix", Late::Mix),
            ("slab_pull", Late::SlabPull),
            ("centres", Late::Centres),
            ("poles_pull", Late::PolesPull),
            ("centres_pull", Late::CentresPull),
        ] {
            let mut overrides = Overrides::default();
            overrides.set("history.late", text).expect("valid");
            overrides.set("history.late_myr", "30").expect("valid");
            let (p, _) = resolve_section::<HistoryParams>(overrides.section("history"), "history")
                .expect("resolves");
            assert_eq!((p.late, p.late_myr), (late, 30.0));
            p.validate().expect("in range");
        }
        let mut alone = Overrides::default();
        alone.set("history.late", "centres").expect("valid");
        alone
            .set("history.late_myr", &LATE_MYR.to_string())
            .expect("valid");
        let (p, _) = resolve_section::<HistoryParams>(alone.section("history"), "history")
            .expect("resolves");
        assert!(p.is_legacy());
        let bad = HistoryParams {
            late_myr: 100.0,
            ..HistoryParams::default()
        };
        assert_eq!(
            bad.validate().expect_err("out of range").field,
            "history.late_myr"
        );
    }

    /// Plan 02.6-10's history options: `dispersal.pieces` (a) and
    /// `late_place` (b, c) parse and validate, and spelled out at their
    /// legacy values leave the section legacy.
    #[test]
    fn the_fusing_options_parse_validate_and_leave_legacy_alone() {
        let p = HistoryParams::default();
        assert_eq!((p.pieces, p.late_place), (1.0, LatePlace::Seeded));
        for (k, v) in [
            ("history.dispersal.pieces", "0.5"),
            ("history.late_place", "window"),
            ("history.late_place", "necks"),
        ] {
            let mut o = Overrides::default();
            o.set(k, v).expect("valid");
            let (p, _) = resolve_section::<HistoryParams>(o.section("history"), "history")
                .expect("resolves");
            assert!(!p.is_legacy(), "{k}={v}");
            p.validate().expect("in range");
        }
        let mut alone = Overrides::default();
        alone.set("history.dispersal.pieces", "1").expect("valid");
        alone.set("history.late_place", "seeded").expect("valid");
        let (p, _) = resolve_section::<HistoryParams>(alone.section("history"), "history")
            .expect("resolves");
        assert!(p.is_legacy());
        let bad = HistoryParams {
            pieces: 0.1,
            ..HistoryParams::default()
        };
        assert_eq!(
            bad.validate().expect_err("out of range").field,
            "history.dispersal.pieces"
        );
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
