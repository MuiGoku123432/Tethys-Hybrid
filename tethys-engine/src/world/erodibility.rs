//! Erodibility classes by setting (plan 02.7-03; KINEMATIC-REPLAN 7.2 plan 3,
//! 7.4 Q4; DEC-P25-08, 17, 19). A diagnostic beside the coarse erosion
//! preview, never part of creation: it reads a created world (the kept
//! uplift's active epoch and the coarse history) and moves no world bit, key
//! or file. Its settings are the world-only `erodibility` section
//! ([`ErodibilityParams`], never in `TectonicsParams` and never hashed); only
//! `tethys report --world --preview-out` reads it.
//!
//! `erodibility.rule` picks the erodibility the preview runs with:
//! - `legacy` (the default): the uplift stage's own field, kept in the
//!   `uplift_epochs` sidecar, bit for bit (hard 0.5 on cratons and arc
//!   plutons, soft 2 on rift floors, foreland basins and passive-margin
//!   sediment, orogens banded by +/-30 % along their grain, 1 elsewhere);
//! - `classes`: the classes below, one value per class within 0.1-10, with
//!   sutures and fault zones weakened by a bounded multiplier.
//!
//! The classes (each broad cell, from the coarse history cell under its
//! centre, the mapping of plan 1's `report::uplift::setting_of`):
//! - **hard**: craton and platform land (no orogeny code) and collision
//!   cores (collision code, belt position up to `uplift.collision_fold_core`);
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
//!   the zone's axis) are `weak_factor` (2-3) times softer than their class.
//!
//! Output is the same for any thread count: every cell is computed on its own.

use serde::{Deserialize, Serialize};

use crate::par;
use crate::params::{
    COARSE_CELL_BLOCKS, Overrides, ParamError, WORLD_METRES_PER_BLOCK, resolve_section,
};
use crate::report::uplift::setting_of;
use crate::stages::tectonics::history::RETRO_ARC_CODE;
use crate::stages::uplift::UpliftParams;
use crate::world::World;

/// The world-only override section of the classes.
pub const ERODIBILITY_SECTION: &str = "erodibility";
/// Valid range of an erodibility (the uplift stage's `erodibility` layer).
pub const K_RANGE: (f32, f32) = (0.1, 10.0);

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
    /// Sutures and fault zones are this many times softer than their class
    /// (sheared, fractured rock; DEC-P25-08 asks 2-3 times), clamped to
    /// `K_RANGE`. Bounded to 1..=3; 1 switches the weakening off.
    pub weak_factor: f32,
    /// Half-width of a weakened suture or fault zone, metres: cells within
    /// this of the suture (belt position times the belt's band half-width)
    /// or of a strike-slip zone's axis (its band half-width less the cell's
    /// zone depth). 5 km either side, a 10 km zone; on the 4.8 km coarse
    /// grid a suture is one to three coarse cells wide.
    pub weak_half_width_m: f64,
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
        }
    }
}

impl ErodibilityParams {
    /// The `erodibility` section of `overrides` over the defaults, checked.
    pub fn resolve(overrides: &Overrides) -> Result<ErodibilityParams, ParamError> {
        let (p, _): (ErodibilityParams, _) =
            resolve_section(overrides.section(ERODIBILITY_SECTION), ERODIBILITY_SECTION)?;
        p.validate()?;
        Ok(p)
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
    if flags & (WEAK_SUTURE | WEAK_FAULT) != 0 {
        k *= p.weak_factor;
    }
    (flags, k.clamp(K_RANGE.0, K_RANGE.1))
}

/// The classes over a world's whole broad grid (apron included), in the
/// layout of the kept uplift's planes.
#[derive(Debug, Clone, PartialEq)]
pub struct Classes {
    pub k: Vec<f32>,
    /// Class byte of each cell (`CLASS_BITS` and the weakening flags).
    pub flags: Vec<u8>,
}

/// The coarse history cell under broad cell `c` (whole-grid index) of
/// `world` along one axis: plan 1's mapping (`report::uplift::uplift_budget`).
fn coarse_of(world: &World, c: usize, offset: i64) -> usize {
    let spec = &world.broad.spec;
    let cb = spec.cell_blocks;
    let apron = -spec.origin / cb;
    let domain = world.config.spec.geometry.domain_blocks;
    let block = (c as i64 - apron) * cb + cb / 2 + offset;
    (block.rem_euclid(domain) / COARSE_CELL_BLOCKS) as usize
}

/// The classes of `world` with the values of `p`; `None` when it kept no
/// uplift (a legacy history).
pub fn classes(world: &World, p: &ErodibilityParams) -> Option<Classes> {
    let [rate, legacy, fabric] = world.broad.uplift.as_ref()?.present()?;
    let broad = &world.broad;
    let cells = broad.spec.cells as usize;
    let (ox, oz) = world.crop.offset_blocks;
    let present = &world.history.present;
    let hn = world.history.n;
    let up = &world.config.broad.uplift;
    let half = |event: u16| {
        broad
            .band_widths_m
            .get(usize::from(event))
            .copied()
            .filter(|&w| w > 0.0)
    };
    let rows = par::map_ranges(cells, |range| {
        let mut out = Vec::with_capacity(range.len() * cells);
        for z in range {
            let crow = coarse_of(world, z, oz) * hn;
            for x in 0..cells {
                let i = z * cells + x;
                let c = crow + coarse_of(world, x, ox);
                let code = present.orogeny_type[c];
                let event = present.event_id[c];
                let belt_pos = present.belt_pos[c];
                let suture_m = match (code, half(event)) {
                    (COLLISION_CODE, Some(w)) => belt_pos * w,
                    _ => f64::INFINITY,
                };
                let axis_m = match (code, half(event)) {
                    (STRIKE_SLIP_CODE, Some(w)) => (w - f64::from(broad.zone_depth_m[i])).max(0.0),
                    _ => f64::INFINITY,
                };
                out.push(classify(
                    &CellInputs {
                        code,
                        belt_pos,
                        suture_m,
                        axis_m,
                        legacy_k: legacy[i],
                        rate: rate[i],
                        low_cause: broad.low_cause[i],
                        fabric: fabric[i],
                    },
                    p,
                    up,
                ));
            }
        }
        out
    });
    Some(Classes {
        flags: rows.iter().map(|r| r.0).collect(),
        k: rows.iter().map(|r| r.1).collect(),
    })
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
        let crow = coarse_of(world, z, oz) * hn;
        for x in apron..apron + n {
            let i = z * cells + x;
            if broad.height[i] <= 0.0 {
                continue;
            }
            let c = crow + coarse_of(world, x, ox);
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
    fn the_weakening_multiplier_is_bounded() {
        let p = ErodibilityParams::default();
        let up = UpliftParams::default();
        // A suture in a collision core and a fault zone's axis are
        // weak_factor times softer than their class.
        let suture = CellInputs {
            belt_pos: 0.0,
            suture_m: 0.0,
            ..cell(COLLISION_CODE)
        };
        let (f, k) = classify(&suture, &p, &up);
        assert_eq!(f, CORE | WEAK_SUTURE);
        assert!((k - p.hard * p.weak_factor).abs() < 1e-6);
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
        // The factor is held to 1..=3, and the result to 0.1-10.
        for bad in [0.5, 3.5] {
            let q = ErodibilityParams {
                weak_factor: bad,
                ..p.clone()
            };
            assert!(q.validate().is_err(), "weak_factor {bad}");
        }
        let q = ErodibilityParams {
            soft: 5.0,
            weak_factor: 3.0,
            ..p.clone()
        };
        let soft_fault = CellInputs {
            low_cause: 3,
            ..fault
        };
        let (f, k) = classify(&soft_fault, &q, &up);
        assert_eq!(f, SOFT | WEAK_FAULT);
        assert_eq!(k, K_RANGE.1);
        for c in [suture, fault, soft_fault] {
            let host = classify(
                &CellInputs {
                    suture_m: f64::INFINITY,
                    axis_m: f64::INFINITY,
                    ..c
                },
                &q,
                &up,
            )
            .1;
            let ratio = classify(&c, &q, &up).1 / host;
            assert!((1.0..=3.0 + 1e-6).contains(&ratio), "ratio {ratio}");
        }
    }
}
