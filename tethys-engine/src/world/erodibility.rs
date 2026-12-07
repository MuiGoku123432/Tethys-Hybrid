//! Erodibility classes by setting (plans 02.7-03 and 02.7-04; KINEMATIC-REPLAN
//! 7.2 plan 3, 7.4 Q4; DEC-P25-08, 17, 19, 20). Its settings are the
//! world-only `erodibility` section ([`ErodibilityParams`], never in
//! `TectonicsParams` and never hashed).
//!
//! `erodibility.rule` picks the erodibility the world keeps (plan 02.7-04,
//! DEC-P25-20): the broad pass applies it to the uplift stage's fields it
//! keeps in the `uplift_epochs` sidecar ([`classes_over`], called from
//! `stages::broad`), so the preview and every later reader of the sidecar
//! run with it. The sidecar is outside the world key, the region keys and
//! the broad files, so no key or file but the sidecar moves; the stage's
//! own per-tile `erodibility` layer is untouched. Only worlds that keep
//! their uplift (off the legacy history) have the sidecar.
//! - `legacy`: the uplift stage's own field, bit for bit (hard 0.5 on
//!   cratons and arc plutons, soft 2 on rift floors, foreland basins and
//!   passive-margin sediment, orogens banded by +/-30 % along their grain, 1
//!   elsewhere);
//! - `classes`: the classes below, one value per class within 0.1-10, with
//!   sutures and fault zones weakened.
//!
//! The default is `classes` under the proportional history and `legacy`
//! otherwise ([`section_in_force`]); a section naming its rule keeps it.
//! Note: the rule is not in the world key, so two worlds differing only in
//! it share a cache directory, and the sidecar is the last creation's.
//!
//! The classes (each broad cell, from the coarse history cell under its
//! centre, the mapping of plan 1's `report::uplift::setting_of`):
//! - **hard**: craton and platform land (no orogeny code) and collision
//!   cores (collision code, belt position up to `uplift.collision_fold_core`).
//!   The core-to-flank edge is blended (plan 02.7-06, DEC-P25-24): the belt
//!   position is read as a continuous field (bilinear over the four coarse
//!   cells around the broad cell's centre that carry the same collision
//!   episode), and across `core_blend_m` (4.8 km, one history cell) centred on
//!   the core's edge the erodibility goes from the core's to the flank's
//!   geometrically, by a smoothstep ([`classify_blended`]); the class byte is
//!   the side of the edge the position falls on. `core_blend_m = 0` is the
//!   old step at the coarse cell under the centre, bit for bit;
//! - **mixed**: arcs, accreted terranes, rift shoulders and strike-slip zones;
//! - **alternating**: folded sedimentary belts (collision flanks beyond the
//!   core and retro-arc fold-thrust belts, of any age): hard and soft bands
//!   along the grain, on the uplift stage's own fold ridge, their contrast
//!   scaled by `fabric`;
//! - **soft**: basin fill (filled enclosed basins), rift fill (subsiding rift
//!   floors) and young sediment (what the legacy field already calls soft:
//!   passive-margin sediment and foreland fill);
//! - **weakened**: sutures (collision code, within `weak_half_width_m` of the
//!   suture) and fault zones (strike-slip code, within `weak_half_width_m` of
//!   the zone's axis) soften from the host belt's flank value (plan 02.7-04,
//!   DEC-P25-20): `weak_factor` (2-3) times the flank, held to `WEAK_RANGE`
//!   (1-3) and never harder than the cell's own class. A suture's flank is
//!   the alternating flank's geometric centre (`band_hard` x `band_soft`,
//!   about 0.95, so about 2.4), not the hard core it runs through; a fault
//!   zone's flank is its own class, the rock beside the axis.
//!
//! Output is the same for any thread count: every cell is computed on its own.

use serde::{Deserialize, Serialize};

use crate::par;
use crate::params::{
    COARSE_CELL_BLOCKS, Overrides, ParamError, WORLD_METRES_PER_BLOCK, resolve_section,
};
use crate::pipeline::BroadSpec;
use crate::report::uplift::setting_of;
use crate::stages::tectonics::history::{PresentFields, RETRO_ARC_CODE};
use crate::stages::tectonics::{Contact, HistoryParams};
use crate::stages::uplift::UpliftParams;
use crate::world::World;

/// The world-only override section of the classes.
pub const ERODIBILITY_SECTION: &str = "erodibility";
/// Valid range of an erodibility (the uplift stage's `erodibility` layer).
pub const K_RANGE: (f32, f32) = (0.1, 10.0);
/// A weakened suture or fault zone is held to this range (DEC-P25-20).
pub const WEAK_RANGE: (f32, f32) = (1.0, 3.0);

/// `tectonics/orogeny_type` codes the classes read.
const COLLISION_CODE: u8 = 1;
const ARC_CODE: u8 = 2;
const RIFT_CODE: u8 = 3;
const STRIKE_SLIP_CODE: u8 = 4;
const TERRANE_CODE: u8 = 5;
/// `crust/low_cause` codes of the enclosed basins the crust stage fills
/// (thin crust, foreland and rift basins; 4, an inland sea, stays water).
const BASIN_LOW_CAUSES: [u8; 3] = [1, 2, 3];

/// Class codes, the low bits of a cell's class byte.
pub const NONE: u8 = 0;
pub const CRATON: u8 = 1;
pub const CORE: u8 = 2;
pub const MIXED: u8 = 3;
pub const ALTERNATING: u8 = 4;
pub const SOFT: u8 = 5;
/// The class code bits of a class byte.
pub const CLASS_BITS: u8 = 0x0f;
/// Flags of a class byte: weakened as a suture, weakened as a fault zone.
pub const WEAK_SUTURE: u8 = 0x10;
pub const WEAK_FAULT: u8 = 0x20;
/// Names of the class codes, in code order.
pub const CLASSES: [&str; 6] = [
    "none",
    "hard craton or platform",
    "hard collision core",
    "mixed",
    "alternating",
    "soft",
];
/// The legacy field's rock types (`stages::uplift`'s `Rock`), as read back
/// from its values: hard (`uplift.hard_k`), plain (1), soft (`uplift.soft_k`)
/// and banded (anything else).
pub const LEGACY: [&str; 4] = ["hard", "plain", "soft", "banded"];
/// The class each legacy rock type stands for, for the disagreement count.
const LEGACY_AS_CLASS: [[u8; 2]; 4] = [
    [CRATON, CORE],
    [MIXED, MIXED],
    [SOFT, SOFT],
    [ALTERNATING, ALTERNATING],
];

/// Which erodibility the preview runs with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    /// The uplift stage's field, bit for bit.
    #[default]
    Legacy,
    /// The classes by setting.
    Classes,
}

/// The `erodibility` section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ErodibilityParams {
    pub rule: Rule,
    /// Hard: cratons, platforms and collision cores. Shield gneiss and
    /// granite and high-grade belt cores resist stream incision about an
    /// order of magnitude better than sedimentary rock (stream-power K
    /// spans one to two orders of magnitude across lithologies), and 0.15
    /// brings quiet craton land from the legacy 48 m/Myr of erosion toward
    /// the 5-50 m/Myr real range (findings section 3; checked on the
    /// preview).
    pub hard: f32,
    /// Mixed: arcs (hard plutons and lavas beside soft tuff and
    /// volcaniclastics), accreted terranes, rift shoulders and strike-slip
    /// zones. 0.8: near the geometric centre of hard and soft, a little
    /// under plain rock, as crystalline rock is in the mix.
    pub mixed: f32,
    /// Alternating bands of folded sedimentary belts: the hard (sandstone,
    /// limestone ridges, on fold crests) and soft (shale valleys, in
    /// synclines) band values at full fabric. 0.3 and 3: a tenfold contrast
    /// across the grain, as ridge-and-valley belts carry; their geometric
    /// centre (0.95) is about plain rock.
    pub band_hard: f32,
    pub band_soft: f32,
    /// Soft: basin and rift fill and young sediment, weakly lithified. 4:
    /// about five times plain rock and 27 times hard.
    pub soft: f32,
    /// Sutures and fault zones are this many times softer than their host
    /// belt's flank (sheared, fractured rock; DEC-P25-08 asks 2-3 times),
    /// held to `WEAK_RANGE` and never harder than their own class
    /// (DEC-P25-20). Bounded to 1..=3; 1 switches the weakening off.
    pub weak_factor: f32,
    /// Half-width of a weakened suture or fault zone, metres: cells within
    /// this of the suture (belt position times the belt's band half-width)
    /// or of a strike-slip zone's axis (its band half-width less the cell's
    /// zone depth). 5 km either side, a 10 km zone; on the 4.8 km coarse
    /// grid a suture is one to three coarse cells wide.
    pub weak_half_width_m: f64,
    /// Width of the blend across the collision core's edge, metres of belt
    /// position (belt position times the belt's band half-width), centred on
    /// the edge (plan 02.7-06). 4,800 m: one history cell, so the class no
    /// longer steps at the history's 4.8 km cells. 0 is the old step.
    pub core_blend_m: f64,
}

impl Default for ErodibilityParams {
    fn default() -> Self {
        Self {
            rule: Rule::Legacy,
            hard: 0.15,
            mixed: 0.8,
            band_hard: 0.3,
            band_soft: 3.0,
            soft: 4.0,
            weak_factor: 2.5,
            weak_half_width_m: 5000.0,
            core_blend_m: 4800.0,
        }
    }
}

/// The `erodibility` section in force on a world of `history`: under the
/// proportional history a section that names no rule takes `classes`
/// (plan 02.7-04, DEC-P25-20); otherwise the section as given (legacy by
/// default, so legacy and kinematic worlds keep today's field).
pub fn section_in_force(
    section: Option<&serde_json::Value>,
    history: &HistoryParams,
) -> Option<serde_json::Value> {
    let mut section = section.cloned();
    if history.contact == Contact::Proportional {
        match &mut section {
            None => section = Some(serde_json::json!({ "rule": "classes" })),
            Some(serde_json::Value::Object(map)) if !map.contains_key("rule") => {
                map.insert("rule".to_owned(), serde_json::json!("classes"));
            }
            // A section naming its rule, or not an object (refused when it
            // is resolved), stays as given.
            Some(_) => {}
        }
    }
    section
}

impl ErodibilityParams {
    /// The `erodibility` section of `overrides` over the defaults, checked.
    pub fn resolve(overrides: &Overrides) -> Result<ErodibilityParams, ParamError> {
        Self::resolve_section(overrides.section(ERODIBILITY_SECTION))
    }

    /// The section in force on a world of `history` (`section_in_force`),
    /// over the defaults, checked.
    pub fn resolve_in_force(
        overrides: &Overrides,
        history: &HistoryParams,
    ) -> Result<ErodibilityParams, ParamError> {
        let section = section_in_force(overrides.section(ERODIBILITY_SECTION), history);
        Self::resolve_section(section.as_ref())
    }

    fn resolve_section(
        section: Option<&serde_json::Value>,
    ) -> Result<ErodibilityParams, ParamError> {
        let (p, _): (ErodibilityParams, _) = resolve_section(section, ERODIBILITY_SECTION)?;
        p.validate()?;
        Ok(p)
    }

    /// The flank value a weakened suture softens from: the alternating
    /// flank's geometric centre, its mean along the grain at any fabric.
    pub fn flank(&self) -> f32 {
        (f64::from(self.band_hard) * f64::from(self.band_soft)).sqrt() as f32
    }

    /// Checks every field's range.
    pub fn validate(&self) -> Result<(), ParamError> {
        let check = |field: &str, ok: bool, range: &str| {
            if ok {
                Ok(())
            } else {
                Err(ParamError {
                    field: format!("{ERODIBILITY_SECTION}.{field}"),
                    message: format!("must be {range}"),
                })
            }
        };
        let k_ok = |k: f32| (K_RANGE.0..=K_RANGE.1).contains(&k);
        for (field, k) in [
            ("hard", self.hard),
            ("mixed", self.mixed),
            ("band_hard", self.band_hard),
            ("band_soft", self.band_soft),
            ("soft", self.soft),
        ] {
            check(field, k_ok(k), "in 0.1..=10")?;
        }
        check(
            "band_soft",
            self.band_soft >= self.band_hard,
            "at least band_hard",
        )?;
        check(
            "weak_factor",
            (1.0..=3.0).contains(&self.weak_factor),
            "in 1..=3",
        )?;
        check(
            "weak_half_width_m",
            (0.0..=50_000.0).contains(&self.weak_half_width_m),
            "in 0..=50000",
        )?;
        check(
            "core_blend_m",
            (0.0..=50_000.0).contains(&self.core_blend_m),
            "in 0..=50000",
        )
    }
}

/// What the classes read of one broad cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellInputs {
    /// Present `orogeny_type` code (0 none).
    pub code: u8,
    /// Belt position (0 suture, 1 stamped edge).
    pub belt_pos: f64,
    /// Distance from its belt's suture, m (collision code; infinite off it).
    pub suture_m: f64,
    /// Distance from its zone's axis, m (strike-slip code; infinite off it).
    pub axis_m: f64,
    /// The legacy erodibility.
    pub legacy_k: f32,
    /// The kept rate, m/Myr (negative subsides).
    pub rate: f32,
    pub low_cause: u8,
    /// Strength of the structural grain, 0..=1.
    pub fabric: f32,
}

/// The legacy rock type (`LEGACY` index) of a legacy erodibility `k`.
pub fn legacy_rock(k: f32, up: &UpliftParams) -> usize {
    if k == up.hard_k {
        0
    } else if k == 1.0 {
        1
    } else if k == up.soft_k {
        2
    } else {
        3
    }
}

/// The alternating band value of a folded sedimentary cell. Its phase is the
/// uplift stage's own fold ridge (crests hard, synclines soft, as the legacy
/// banding), read back from the legacy banded value `1 - c (2 ridge - 1)`
/// with c `uplift.band_contrast`; a value off that range has no ridge
/// (centre). Its contrast scales with `fabric`: at full fabric a crest is
/// `band_hard` and a syncline `band_soft`, with none it is their geometric
/// centre. The bands are as wide as the fold trains' half-wavelengths
/// (`uplift.fold_wavelength_m` 5 km inside belts, the foothill and collision
/// trains 8-20 km toward their fronts).
pub fn band_k(c: &CellInputs, p: &ErodibilityParams, up: &UpliftParams) -> f32 {
    let contrast = f64::from(up.band_contrast);
    let dev = f64::from(c.legacy_k) - 1.0;
    let ridge = if contrast > 0.0 && dev.abs() <= contrast * (1.0 + 1e-4) {
        (0.5 - dev / (2.0 * contrast)).clamp(0.0, 1.0)
    } else {
        0.5
    };
    // -1 on a crest (hard) to +1 in a syncline (soft).
    let side = f64::from(c.fabric).clamp(0.0, 1.0) * (1.0 - 2.0 * ridge);
    let (hard, soft) = (f64::from(p.band_hard), f64::from(p.band_soft));
    (libm::sqrt(hard * soft) * libm::pow(soft / hard, 0.5 * side)) as f32
}

/// The class byte (class code and weakening flags) and erodibility of one
/// cell under the classes.
pub fn classify(c: &CellInputs, p: &ErodibilityParams, up: &UpliftParams) -> (u8, f32) {
    let legacy_soft = c.legacy_k == up.soft_k;
    let class = match c.code {
        COLLISION_CODE if c.belt_pos <= f64::from(up.collision_fold_core) => CORE,
        COLLISION_CODE | RETRO_ARC_CODE => ALTERNATING,
        ARC_CODE | TERRANE_CODE | STRIKE_SLIP_CODE => MIXED,
        RIFT_CODE if c.rate < 0.0 || legacy_soft => SOFT,
        RIFT_CODE => MIXED,
        _ => CRATON,
    };
    // Basin fill and young sediment soften any class but a collision core;
    // a banded orogen's legacy value equals `soft_k` only by chance.
    let basin = BASIN_LOW_CAUSES.contains(&c.low_cause);
    let sediment = legacy_soft && !matches!(c.code, COLLISION_CODE | TERRANE_CODE | RETRO_ARC_CODE);
    let class = if class != CORE && (basin || sediment) {
        SOFT
    } else {
        class
    };
    let mut k = match class {
        CRATON | CORE => p.hard,
        MIXED => p.mixed,
        SOFT => p.soft,
        _ => band_k(c, p, up),
    };
    let mut flags = class;
    if c.code == COLLISION_CODE && c.suture_m <= p.weak_half_width_m {
        flags |= WEAK_SUTURE;
    }
    if c.code == STRIKE_SLIP_CODE && c.axis_m <= p.weak_half_width_m {
        flags |= WEAK_FAULT;
    }
    // Weakening softens from the host belt's flank (DEC-P25-20): a suture
    // from the alternating flank's centre, not the hard core it runs
    // through; a fault zone from its own class. Held to `WEAK_RANGE`, never
    // harder than the cell's class.
    if flags & (WEAK_SUTURE | WEAK_FAULT) != 0 && p.weak_factor > 1.0 {
        let flank = if flags & WEAK_SUTURE != 0 {
            p.flank()
        } else {
            k
        };
        k = k.max((flank * p.weak_factor).clamp(WEAK_RANGE.0, WEAK_RANGE.1));
    }
    (flags, k.clamp(K_RANGE.0, K_RANGE.1))
}

/// The flank's share of the blend at belt position `pos` across a collision
/// core's edge at `core`, over `ramp` (belt-position units) centred on it: 0
/// in the core, 1 in the flank, a smoothstep between; a step at the edge for
/// a ramp of 0.
pub fn core_blend_share(pos: f64, core: f64, ramp: f64) -> f64 {
    if ramp <= 0.0 {
        return if pos <= core { 0.0 } else { 1.0 };
    }
    let t = ((pos - core) / ramp + 0.5).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// [`classify`] with the collision core's edge blended over `ramp` (belt
/// position units, centred on `uplift.collision_fold_core`): inside the ramp
/// a collision cell's erodibility is the core's and the flank's (each with
/// its weakening) mixed geometrically by [`core_blend_share`], and its class
/// byte is the side of the edge it falls on. Off the ramp, for other codes
/// and for a ramp of 0, it is [`classify`].
pub fn classify_blended(
    c: &CellInputs,
    ramp: f64,
    p: &ErodibilityParams,
    up: &UpliftParams,
) -> (u8, f32) {
    let own = classify(c, p, up);
    if c.code != COLLISION_CODE || ramp <= 0.0 {
        return own;
    }
    let core = f64::from(up.collision_fold_core);
    let s = core_blend_share(c.belt_pos, core, ramp);
    if s <= 0.0 || s >= 1.0 {
        return own;
    }
    let side = |belt_pos: f64| classify(&CellInputs { belt_pos, ..*c }, p, up).1;
    let (k_core, k_flank) = (f64::from(side(core)), f64::from(side(core + ramp)));
    let k = libm::exp((1.0 - s) * libm::log(k_core) + s * libm::log(k_flank)) as f32;
    (own.0, k.clamp(K_RANGE.0, K_RANGE.1))
}

/// The bilinear mean of the belt positions of the four coarse cells around a
/// point, each `(weight, same episode, position)`, over those of the same
/// collision episode; `None` when none is.
pub fn blend_belt_pos(corners: [(f64, bool, f64); 4]) -> Option<f64> {
    let (mut sum, mut weight) = (0.0, 0.0);
    for (w, same, pos) in corners {
        if same {
            sum += w * pos;
            weight += w;
        }
    }
    (weight > 0.0).then(|| sum / weight)
}

/// The classes over a world's whole broad grid (apron included), in the
/// layout of the kept uplift's planes.
#[derive(Debug, Clone, PartialEq)]
pub struct Classes {
    pub k: Vec<f32>,
    /// Class byte of each cell (`CLASS_BITS` and the weakening flags).
    pub flags: Vec<u8>,
}

/// What the classes read of a world besides the kept uplift: the coarse
/// history's present fields and the broad pass's grid, zones and basins.
#[derive(Clone, Copy)]
pub struct ClassSource<'a> {
    pub present: &'a PresentFields,
    /// Coarse cells along each side of the history's domain.
    pub hn: usize,
    pub spec: &'a BroadSpec,
    pub domain_blocks: i64,
    /// The crop's offset on the domain, blocks.
    pub offset_blocks: (i64, i64),
    /// Half-width of each uplift band, m, by zone slot.
    pub band_widths_m: &'a [f64],
    pub zone_depth_m: &'a [f32],
    pub low_cause: &'a [u8],
    pub uplift: &'a UpliftParams,
}

impl<'a> ClassSource<'a> {
    /// The source of a created `world`.
    pub fn of_world(world: &'a World) -> ClassSource<'a> {
        ClassSource {
            present: &world.history.present,
            hn: world.history.n,
            spec: &world.broad.spec,
            domain_blocks: world.config.spec.geometry.domain_blocks,
            offset_blocks: world.crop.offset_blocks,
            band_widths_m: &world.broad.band_widths_m,
            zone_depth_m: &world.broad.zone_depth_m,
            low_cause: &world.broad.low_cause,
            uplift: &world.config.broad.uplift,
        }
    }

    /// The coarse history cell under broad cell `c` (whole-grid index) along
    /// one axis: plan 1's mapping (`report::uplift::uplift_budget`).
    fn coarse_of(&self, c: usize, offset: i64) -> usize {
        let cb = self.spec.cell_blocks;
        let apron = -self.spec.origin / cb;
        let block = (c as i64 - apron) * cb + cb / 2 + offset;
        (block.rem_euclid(self.domain_blocks) / COARSE_CELL_BLOCKS) as usize
    }

    /// The continuous coarse coordinate (coarse cell `i`'s centre at `i`) of
    /// broad cell `c`'s centre along one axis, on the same mapping.
    fn coarse_pos(&self, c: usize, offset: i64) -> f64 {
        let cb = self.spec.cell_blocks;
        let apron = -self.spec.origin / cb;
        let block = (c as i64 - apron) * cb + cb / 2 + offset;
        block.rem_euclid(self.domain_blocks) as f64 / COARSE_CELL_BLOCKS as f64 - 0.5
    }

    /// The belt position of collision episode `event` at broad cell (`x`,
    /// `z`)'s centre: bilinear over the four coarse cells around it that
    /// carry the collision code and the episode ([`blend_belt_pos`]), on the
    /// wrapped domain.
    fn belt_pos_at(&self, x: usize, z: usize, event: u16) -> Option<f64> {
        let hn = self.hn as i64;
        let (u, v) = (
            self.coarse_pos(x, self.offset_blocks.0),
            self.coarse_pos(z, self.offset_blocks.1),
        );
        let (u0, v0) = (u.floor(), v.floor());
        let (tu, tv) = (u - u0, v - v0);
        let corner = |dx: i64, dz: i64, w: f64| {
            let cx = (u0 as i64 + dx).rem_euclid(hn) as usize;
            let cz = (v0 as i64 + dz).rem_euclid(hn) as usize;
            let c = cz * self.hn + cx;
            let same =
                self.present.orogeny_type[c] == COLLISION_CODE && self.present.event_id[c] == event;
            (w, same, self.present.belt_pos[c])
        };
        blend_belt_pos([
            corner(0, 0, (1.0 - tu) * (1.0 - tv)),
            corner(1, 0, tu * (1.0 - tv)),
            corner(0, 1, (1.0 - tu) * tv),
            corner(1, 1, tu * tv),
        ])
    }
}

/// The classes of `world` with the values of `p`, read from its kept uplift
/// as the legacy field; `None` when it kept no uplift (a legacy history).
/// Only meaningful on a world whose kept field is legacy
/// (`erodibility.rule=legacy`); the weakening flags hold on any world.
pub fn classes(world: &World, p: &ErodibilityParams) -> Option<Classes> {
    let [rate, legacy, fabric] = world.broad.uplift.as_ref()?.present()?;
    Some(classes_over(
        &ClassSource::of_world(world),
        [rate, legacy, fabric],
        p,
    ))
}

/// The classes over the whole broad grid of `src` from the uplift stage's
/// `uplift_rate`, legacy `erodibility` and `fabric` there, with the values
/// of `p`. Each broad cell is classed from the coarse history cell under its
/// centre, with the collision core's edge blended over `p.core_blend_m` on
/// the continuous belt position ([`classify_blended`]); every cell is
/// computed on its own, so the result is the same for any thread count.
pub fn classes_over(src: &ClassSource, kept: [&[f32]; 3], p: &ErodibilityParams) -> Classes {
    let [rate, legacy, fabric] = kept;
    let cells = src.spec.cells as usize;
    let (ox, oz) = src.offset_blocks;
    let present = src.present;
    let hn = src.hn;
    let up = src.uplift;
    let half = |event: u16| {
        src.band_widths_m
            .get(usize::from(event))
            .copied()
            .filter(|&w| w > 0.0)
    };
    let rows = par::map_ranges(cells, |range| {
        let mut out = Vec::with_capacity(range.len() * cells);
        for z in range {
            let crow = src.coarse_of(z, oz) * hn;
            for x in 0..cells {
                let i = z * cells + x;
                let c = crow + src.coarse_of(x, ox);
                let code = present.orogeny_type[c];
                let event = present.event_id[c];
                let suture_m = match (code, half(event)) {
                    (COLLISION_CODE, Some(w)) => present.belt_pos[c] * w,
                    _ => f64::INFINITY,
                };
                // Plan 02.7-06: the core's edge on the continuous position.
                let (belt_pos, ramp) = match (code, half(event)) {
                    (COLLISION_CODE, Some(w)) if p.core_blend_m > 0.0 => (
                        src.belt_pos_at(x, z, event).unwrap_or(present.belt_pos[c]),
                        p.core_blend_m / w,
                    ),
                    _ => (present.belt_pos[c], 0.0),
                };
                let axis_m = match (code, half(event)) {
                    (STRIKE_SLIP_CODE, Some(w)) => (w - f64::from(src.zone_depth_m[i])).max(0.0),
                    _ => f64::INFINITY,
                };
                out.push(classify_blended(
                    &CellInputs {
                        code,
                        belt_pos,
                        suture_m,
                        axis_m,
                        legacy_k: legacy[i],
                        rate: rate[i],
                        low_cause: src.low_cause[i],
                        fabric: fabric[i],
                    },
                    ramp,
                    p,
                    up,
                ));
            }
        }
        out
    });
    Classes {
        flags: rows.iter().map(|r| r.0).collect(),
        k: rows.iter().map(|r| r.1).collect(),
    }
}

/// Legacy rock types and classes over one setting's land (or all land).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClassShares {
    pub cells: usize,
    /// Cells of each `LEGACY` rock type and of each `CLASSES` code.
    pub legacy: [usize; 4],
    pub classes: [usize; 6],
    /// Cells weakened as a suture and as a fault zone.
    pub suture: usize,
    pub fault: usize,
    /// Cells whose legacy rock type is not the one their class stands for
    /// (`LEGACY_AS_CLASS`; weakening aside).
    pub disagree: usize,
    /// p10, p50 and p90 of the legacy erodibility and of the classes'.
    pub legacy_k: [f32; 3],
    pub classes_k: [f32; 3],
}

/// The audit of a world's erodibility: by `report::uplift::SETTINGS`, on
/// land (broad height above 0 m) over the playable square at the broad cell.
#[derive(Debug, Clone, PartialEq)]
pub struct Audit {
    pub all: ClassShares,
    pub settings: [ClassShares; 6],
}

fn deciles(values: &mut [f32]) -> [f32; 3] {
    if values.is_empty() {
        return [0.0; 3];
    }
    [0.1, 0.5, 0.9].map(|q| {
        let k = ((values.len() - 1) as f64 * q).round() as usize;
        *values.select_nth_unstable_by(k, f32::total_cmp).1
    })
}

/// The audit of `world`'s legacy erodibility beside `classes`; `None` when
/// it kept no uplift.
pub fn audit(world: &World, classes: &Classes) -> Option<Audit> {
    let [_, legacy, _] = world.broad.uplift.as_ref()?.present()?;
    let src = ClassSource::of_world(world);
    let broad = &world.broad;
    let cells = broad.spec.cells as usize;
    let apron = (-broad.spec.origin / broad.spec.cell_blocks) as usize;
    let n = world.config.spec.geometry.broad_cells() as usize;
    let (ox, oz) = world.crop.offset_blocks;
    let present = &world.history.present;
    let hn = world.history.n;
    let up = &world.config.broad.uplift;
    #[derive(Default)]
    struct Acc {
        s: ClassShares,
        legacy_k: Vec<f32>,
        classes_k: Vec<f32>,
    }
    let mut acc: [Acc; 7] = Default::default();
    for z in apron..apron + n {
        let crow = src.coarse_of(z, oz) * hn;
        for x in apron..apron + n {
            let i = z * cells + x;
            if broad.height[i] <= 0.0 {
                continue;
            }
            let c = crow + src.coarse_of(x, ox);
            let setting = setting_of(present.orogeny_type[c], present.orogeny_age[c]);
            let rock = legacy_rock(legacy[i], up);
            let flags = classes.flags[i];
            let class = flags & CLASS_BITS;
            for a in [0, 1 + setting] {
                let a = &mut acc[a];
                a.s.cells += 1;
                a.s.legacy[rock] += 1;
                a.s.classes[usize::from(class)] += 1;
                a.s.suture += usize::from(flags & WEAK_SUTURE != 0);
                a.s.fault += usize::from(flags & WEAK_FAULT != 0);
                a.s.disagree += usize::from(!LEGACY_AS_CLASS[rock].contains(&class));
                a.legacy_k.push(legacy[i]);
                a.classes_k.push(classes.k[i]);
            }
        }
    }
    let finish = |mut a: Acc| {
        let mut s = a.s;
        s.legacy_k = deciles(&mut a.legacy_k);
        s.classes_k = deciles(&mut a.classes_k);
        s
    };
    let mut it = acc.into_iter().map(finish);
    let all = it.next().unwrap_or_default();
    let settings = std::array::from_fn(|_| it.next().unwrap_or_default());
    Some(Audit { all, settings })
}

/// The class byte of every cell of the preview grid of `factor` broad cells
/// a side (`side` cells a side over the playable square): the most common
/// class among its broad cells (ties to the lower code), with a weakening
/// flag where at least half of them carry it.
pub fn preview_flags(world: &World, classes: &Classes, factor: usize, side: usize) -> Vec<u8> {
    let broad = &world.broad;
    let cells = broad.spec.cells as usize;
    let apron = (-broad.spec.origin / broad.spec.cell_blocks) as usize;
    let per_cell = factor * factor;
    par::map_ranges(side, |range| {
        let mut out = Vec::with_capacity(range.len() * side);
        for pz in range {
            for px in 0..side {
                let mut count = [0usize; 6];
                let (mut suture, mut fault) = (0, 0);
                for bz in 0..factor {
                    let row = (apron + pz * factor + bz) * cells + apron + px * factor;
                    for &f in &classes.flags[row..row + factor] {
                        count[usize::from((f & CLASS_BITS).min(SOFT))] += 1;
                        suture += usize::from(f & WEAK_SUTURE != 0);
                        fault += usize::from(f & WEAK_FAULT != 0);
                    }
                }
                let mut best = 0;
                for (k, &c) in count.iter().enumerate() {
                    if c > count[best] {
                        best = k;
                    }
                }
                let mut b = best as u8;
                if 2 * suture >= per_cell {
                    b |= WEAK_SUTURE;
                }
                if 2 * fault >= per_cell {
                    b |= WEAK_FAULT;
                }
                out.push(b);
            }
        }
        out
    })
}

/// Broad cell side in metres of `world`.
pub fn broad_cell_m(world: &World) -> f64 {
    world.broad.spec.cell_blocks as f64 * WORLD_METRES_PER_BLOCK
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(code: u8) -> CellInputs {
        CellInputs {
            code,
            belt_pos: 1.0,
            suture_m: f64::INFINITY,
            axis_m: f64::INFINITY,
            legacy_k: 1.0,
            rate: 0.0,
            low_cause: 0,
            fabric: 1.0,
        }
    }

    #[test]
    fn the_legacy_rule_is_the_default_and_reads_the_kept_field() {
        let p = ErodibilityParams::resolve(&Overrides::default()).expect("defaults resolve");
        assert_eq!(p.rule, Rule::Legacy);
        assert_eq!(p, ErodibilityParams::default());
        let mut o = Overrides::default();
        o.set("erodibility.rule", "classes").expect("a rule sets");
        assert_eq!(
            ErodibilityParams::resolve(&o)
                .expect("classes resolve")
                .rule,
            Rule::Classes
        );
        // The legacy rock types read back the uplift stage's values exactly.
        let up = UpliftParams::default();
        assert_eq!(legacy_rock(up.hard_k, &up), 0);
        assert_eq!(legacy_rock(1.0, &up), 1);
        assert_eq!(legacy_rock(up.soft_k, &up), 2);
        assert_eq!(legacy_rock(1.21, &up), 3);
    }

    #[test]
    fn each_class_lands_in_its_range_on_a_synthetic_layout() {
        let p = ErodibilityParams::default();
        let up = UpliftParams::default();
        let class = |c: &CellInputs| classify(c, &p, &up);
        // Craton and platform land, and a collision core: hard.
        assert_eq!(class(&cell(0)), (CRATON, p.hard));
        let core = CellInputs {
            belt_pos: 0.3,
            ..cell(COLLISION_CODE)
        };
        assert_eq!(class(&core), (CORE, p.hard));
        // Arcs, terranes, rift shoulders and strike-slip zones: mixed.
        for code in [ARC_CODE, TERRANE_CODE, RIFT_CODE, STRIKE_SLIP_CODE] {
            assert_eq!(class(&cell(code)), (MIXED, p.mixed), "code {code}");
        }
        // Subsiding rift floors, filled basins and margin sediment: soft.
        let floor = CellInputs {
            rate: -50.0,
            ..cell(RIFT_CODE)
        };
        assert_eq!(class(&floor), (SOFT, p.soft));
        let basin = CellInputs {
            low_cause: 2,
            ..cell(0)
        };
        assert_eq!(class(&basin), (SOFT, p.soft));
        let margin = CellInputs {
            legacy_k: up.soft_k,
            ..cell(0)
        };
        assert_eq!(class(&margin), (SOFT, p.soft));
        // Folded belts alternate along the grain between the band values.
        let c = up.band_contrast;
        let crest = CellInputs {
            legacy_k: 1.0 - c,
            ..cell(RETRO_ARC_CODE)
        };
        let syncline = CellInputs {
            legacy_k: 1.0 + c,
            ..cell(COLLISION_CODE)
        };
        let (fc, kc) = class(&crest);
        let (fs, ks) = class(&syncline);
        assert_eq!((fc, fs), (ALTERNATING, ALTERNATING));
        assert!((kc - p.band_hard).abs() < 1e-4, "crest {kc}");
        assert!((ks - p.band_soft).abs() < 1e-4, "syncline {ks}");
        // No fabric: the geometric centre of the bands.
        let flat = CellInputs {
            fabric: 0.0,
            ..crest
        };
        let centre = (p.band_hard * p.band_soft).sqrt();
        assert!((class(&flat).1 - centre).abs() < 1e-4);
        // Every class is inside 0.1-10.
        for k in [p.hard, p.mixed, p.soft, kc, ks] {
            assert!((K_RANGE.0..=K_RANGE.1).contains(&k));
        }
    }

    #[test]
    fn the_weakening_softens_from_the_flank_and_is_held_to_one_to_three() {
        let p = ErodibilityParams::default();
        let up = UpliftParams::default();
        // A suture through a collision core softens from the alternating
        // flank's centre (0.95 x 2.5, about 2.4), not from the hard core.
        let suture = CellInputs {
            belt_pos: 0.0,
            suture_m: 0.0,
            ..cell(COLLISION_CODE)
        };
        let (f, k) = classify(&suture, &p, &up);
        assert_eq!(f, CORE | WEAK_SUTURE);
        assert!((p.flank() - 0.949).abs() < 1e-3);
        assert!((k - p.flank() * p.weak_factor).abs() < 1e-6, "suture {k}");
        // A fault zone's axis softens from its own class (mixed).
        let fault = CellInputs {
            axis_m: 2000.0,
            ..cell(STRIKE_SLIP_CODE)
        };
        let (f, k) = classify(&fault, &p, &up);
        assert_eq!(f, MIXED | WEAK_FAULT);
        assert!((k - p.mixed * p.weak_factor).abs() < 1e-6);
        // Beyond the half-width there is no weakening.
        let far = CellInputs {
            axis_m: p.weak_half_width_m + 1.0,
            ..fault
        };
        assert_eq!(classify(&far, &p, &up), (MIXED, p.mixed));
        // The factor is held to 1..=3, and 1 switches the weakening off.
        for bad in [0.5, 3.5] {
            let q = ErodibilityParams {
                weak_factor: bad,
                ..p.clone()
            };
            assert!(q.validate().is_err(), "weak_factor {bad}");
        }
        let off = ErodibilityParams {
            weak_factor: 1.0,
            ..p.clone()
        };
        assert_eq!(classify(&suture, &off, &up), (CORE | WEAK_SUTURE, p.hard));
        // The weakened value is held to 1-3 and never harder than its class:
        // a fault zone on soft fill stays soft.
        let q = ErodibilityParams {
            weak_factor: 3.0,
            ..p.clone()
        };
        let soft_fault = CellInputs {
            low_cause: 3,
            ..fault
        };
        assert_eq!(classify(&soft_fault, &q, &up), (SOFT | WEAK_FAULT, p.soft));
        for c in [suture, fault] {
            let k = classify(&c, &q, &up).1;
            assert!((WEAK_RANGE.0..=WEAK_RANGE.1).contains(&k), "weakened {k}");
        }
    }

    #[test]
    fn a_suture_through_a_hard_core_is_softer_than_the_flanks_beside_it() {
        let p = ErodibilityParams::default();
        let up = UpliftParams::default();
        let suture = CellInputs {
            belt_pos: 0.0,
            suture_m: 0.0,
            ..cell(COLLISION_CODE)
        };
        let core = CellInputs {
            belt_pos: 0.3,
            ..cell(COLLISION_CODE)
        };
        let ks = classify(&suture, &p, &up).1;
        let kc = classify(&core, &p, &up).1;
        assert!(ks > kc, "suture {ks} against core {kc}");
        // The flanks beside it along the grain at any fabric: softer than
        // their crests and middles and than their mean (the crest and
        // syncline's geometric centre). Only a full-fabric syncline band
        // (up to 3) is softer than the suture (about 2.4).
        let c = up.band_contrast;
        for fabric in [0.0, 0.5, 1.0] {
            let band = |legacy_k: f32| {
                classify(
                    &CellInputs {
                        legacy_k,
                        fabric,
                        ..cell(COLLISION_CODE)
                    },
                    &p,
                    &up,
                )
                .1
            };
            let (crest, middle, syncline) = (band(1.0 - c), band(1.0), band(1.0 + c));
            let mean = (crest * syncline).sqrt();
            for kf in [crest, middle, mean] {
                assert!(ks > kf, "suture {ks} against flank {kf} at fabric {fabric}");
            }
        }
        // Plan 3's rule left it at the core times 2.5, harder than the
        // flank's centre.
        assert!(kc * p.weak_factor < p.flank());
    }

    #[test]
    fn the_core_to_flank_edge_blends_over_the_ramp_and_zero_is_the_step() {
        let p = ErodibilityParams::default();
        let up = UpliftParams::default();
        let core = f64::from(up.collision_fold_core);
        let ramp = 0.2;
        let at = |belt_pos: f64, ramp: f64| {
            classify_blended(
                &CellInputs {
                    belt_pos,
                    ..cell(COLLISION_CODE)
                },
                ramp,
                &p,
                &up,
            )
        };
        // Off the ramp: the plain classes.
        let (fc, kc) = at(core - ramp, ramp);
        let (fa, ka) = at(core + ramp, ramp);
        assert_eq!((fc, kc), (CORE, p.hard));
        assert_eq!(fa, ALTERNATING);
        // Across it: monotone, continuous, the class the side of the edge.
        let mut last = kc;
        let steps = 200;
        for i in 0..=steps {
            let pos = core - ramp / 2.0 + ramp * f64::from(i) / f64::from(steps);
            let (f, k) = at(pos, ramp);
            assert!(k >= last - 1e-6, "monotone at {pos}");
            assert!(
                k - last <= 0.05 * (ka - kc),
                "no step at {pos}: {last} -> {k}"
            );
            assert_eq!(f, if pos <= core { CORE } else { ALTERNATING });
            last = k;
        }
        assert!((last - ka).abs() < 1e-3);
        // At the edge: the geometric mean of the two.
        let mid = at(core, ramp).1;
        assert!((f64::from(mid) - (f64::from(kc) * f64::from(ka)).sqrt()).abs() < 1e-3);
        // A ramp of 0 is the old step, bit for bit, for every code.
        for code in [0, COLLISION_CODE, ARC_CODE, RETRO_ARC_CODE] {
            for pos in [0.0, core - 0.01, core, core + 0.01, 1.0] {
                let c = CellInputs {
                    belt_pos: pos,
                    ..cell(code)
                };
                assert_eq!(classify_blended(&c, 0.0, &p, &up), classify(&c, &p, &up));
            }
        }
        // Other codes ignore the ramp.
        assert_eq!(
            classify_blended(&cell(ARC_CODE), ramp, &p, &up),
            classify(&cell(ARC_CODE), &p, &up)
        );
        assert_eq!(core_blend_share(core, core, 0.0), 0.0);
        assert_eq!(core_blend_share(core + 1e-9, core, 0.0), 1.0);
    }

    #[test]
    fn the_belt_position_blends_over_its_own_episode_only() {
        // Halfway between a core cell (0.1) and a flank cell (0.9) of the
        // same episode: 0.5; a corner of another episode is left out.
        let pos = blend_belt_pos([
            (0.25, true, 0.1),
            (0.25, true, 0.9),
            (0.25, true, 0.1),
            (0.25, false, 0.0),
        ])
        .expect("three corners");
        assert!((pos - (0.1 + 0.9 + 0.1) / 3.0).abs() < 1e-12);
        assert_eq!(blend_belt_pos([(0.25, false, 0.5); 4]), None);
    }

    #[test]
    fn the_rule_defaults_to_classes_under_the_proportional_history_only() {
        let o = Overrides::default();
        let legacy = HistoryParams::default();
        let proportional = HistoryParams {
            contact: Contact::Proportional,
            ..HistoryParams::default()
        };
        let rule = |o: &Overrides, h: &HistoryParams| {
            ErodibilityParams::resolve_in_force(o, h)
                .expect("resolves")
                .rule
        };
        assert_eq!(rule(&o, &legacy), Rule::Legacy);
        assert_eq!(rule(&o, &proportional), Rule::Classes);
        // A section naming its rule keeps it; one setting another field
        // still takes the default rule.
        let mut named = Overrides::default();
        named
            .set("erodibility.rule", "legacy")
            .expect("a rule sets");
        assert_eq!(rule(&named, &proportional), Rule::Legacy);
        let mut other = Overrides::default();
        other.set("erodibility.soft", "3").expect("a value sets");
        let p = ErodibilityParams::resolve_in_force(&other, &proportional).expect("resolves");
        assert_eq!((p.rule, p.soft), (Rule::Classes, 3.0));
        assert_eq!(rule(&other, &legacy), Rule::Legacy);
    }
}
