//! The uplift budget (plan 02.7-01; KINEMATIC-REPLAN 7.2 plan 1, DEC-P25-08):
//! how much rock uplift a world hands to erosion, by setting, against the three
//! rate classes of the uplift-budget findings (background 5-30, moderate
//! 50-300, active 1,000-5,000 m/Myr), with the erodibility beside it and the
//! U/K ratio that sets river relief.
//!
//! It reads the uplift the broad pass kept (`world::uplift_epochs`, the active
//! epoch) on land (broad height above 0 m) over the playable square at the
//! broad cell. A cell's setting comes from the coarse history cell under its
//! centre (`setting_of`). The creep lines (DEC-P25-13) take every collision
//! episode still in contact on the history's last step and compare the rate
//! today's rule gives its belt with the rate its present closing could feed.
//! All of it is measurement and moves no world bit.

use crate::params::{COARSE_CELL_BLOCKS, WORLD_METRES_PER_BLOCK};
use crate::stages::tectonics::history::{EventKind, RETRO_ARC_CODE};
use crate::world::World;

/// The settings the budget is split by, in report order.
pub const SETTINGS: [&str; 6] = [
    "collision",
    "arc",
    "rift",
    "strike-slip",
    "craton or platform",
    "relict belt",
];

/// A belt (collision, terrane, arc or retro-arc code) whose episode ended
/// more than this long before the present is a relict belt: no convergence
/// reaches it inside the active epoch and the preview interval (10 Myr,
/// `uplift_epochs::ACTIVE_EPOCH_MYR`, DEC-P25-09).
pub const RELICT_AGE_MYR: f64 = 10.0;

/// Lower edges of the rate bins, m/Myr: below 0 (subsiding), 0 to 5 (0
/// included), background 5-30, 30-50, moderate 50-300, 300-1,000, active
/// 1,000-5,000, and 5,000 or more. Each bin is [edge, next edge).
pub const RATE_EDGES_M_MYR: [f32; 7] = [0.0, 5.0, 30.0, 50.0, 300.0, 1000.0, 5000.0];
/// Names of the rate bins.
pub const RATE_BINS: [&str; 8] = [
    "below 0",
    "0-5",
    "background 5-30",
    "30-50",
    "moderate 50-300",
    "300-1,000",
    "active 1,000-5,000",
    "5,000 or more",
];

/// The active class's centre, m/Myr: the geometric mean of 1,000 and 5,000.
/// River relief at n = 1 goes as U/K, so each setting's U/K over this (with
/// K = 1) is its relief relative to an active belt of plain rock.
pub const ACTIVE_CENTRE_M_MYR: f64 = 2236.07;

/// Crust thickness fed into a belt by its closing, km, for the creep-fed rate
/// (`CreepBelt::fed_m_myr`): the median continental crust of the approved
/// worlds is 35-40 km (02.6-CLOSE).
pub const FED_CRUST_KM: f64 = 35.0;

/// The proposed young-collision residual (DEC-P25-13): the share of a pair's
/// nominal closing that a collision keeps, `RESIDUAL_OLD` + (`RESIDUAL_YOUNG`
/// - `RESIDUAL_OLD`) exp(-t / `RESIDUAL_FADE_MYR`) after t Myr in contact.
///   `RESIDUAL_OLD` is DEC-P25-10's frozen stiff residual.
pub const RESIDUAL_YOUNG: f64 = 0.5;
pub const RESIDUAL_OLD: f64 = 0.05;
pub const RESIDUAL_FADE_MYR: f64 = 15.0;

/// Rate, erodibility and U/K over one setting's land cells.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettingBudget {
    pub cells: usize,
    /// p10, p50, p90 of the rate, m/Myr.
    pub rate: [f32; 3],
    /// Cells in each `RATE_BINS` bin.
    pub bins: [usize; 8],
    /// p10, p50, p90 of the erodibility.
    pub erodibility: [f32; 3],
    /// p10, p50, p90 of rate over erodibility, m/Myr.
    pub u_over_k: [f32; 3],
}

/// One collision episode still in contact on the history's last step.
#[derive(Debug, Clone, PartialEq)]
pub struct CreepBelt {
    pub event: u16,
    pub plates: (u8, u8),
    /// Time in contact at the present, Myr.
    pub contact_myr: f64,
    /// Mean positive closing over the pair's boundary cells as the plates
    /// are drawn (the history's present `closing_rate`), mm/yr; 0 when the
    /// pair shares no boundary (welded).
    pub nominal_mm_yr: f64,
    /// Mean of the two plates' realised over nominal speed over the last
    /// motion window.
    pub realised_share: f64,
    /// Whether either plate is in a firm collision at the end.
    pub firm: bool,
    /// Belt width, km: twice the uplift rules' band half-width of the
    /// episode (`Broad::band_widths_m`, the deepest cell of the merged orogen
    /// zone its cells lie in).
    pub width_km: f64,
    /// Broad land cells of the belt in the playable square.
    pub land_cells: usize,
    /// p50 and p90 of today's rate over them, m/Myr.
    pub rule_m_myr: [f32; 2],
}

impl CreepBelt {
    /// The closing the belt really has, mm/yr: nominal times realised share.
    pub fn closing_mm_yr(&self) -> f64 {
        self.nominal_mm_yr * self.realised_share
    }

    /// The rock uplift a closing of `closing_mm_yr` can feed at steady state
    /// (flux balance: the crust carried in, `FED_CRUST_KM` thick, leaves by
    /// erosion over the belt's width), m/Myr.
    pub fn fed_by(&self, closing_mm_yr: f64) -> f64 {
        if self.width_km <= 0.0 {
            return 0.0;
        }
        closing_mm_yr * 1000.0 * FED_CRUST_KM / self.width_km
    }

    /// The creep-fed rate: `fed_by` the closing the belt really has.
    pub fn fed_m_myr(&self) -> f64 {
        self.fed_by(self.closing_mm_yr())
    }

    /// The closing under the proposed young-collision residual: the larger
    /// of the realised closing and the residual's share of the nominal.
    pub fn proposed_mm_yr(&self) -> f64 {
        let share = RESIDUAL_OLD
            + (RESIDUAL_YOUNG - RESIDUAL_OLD) * libm::exp(-self.contact_myr / RESIDUAL_FADE_MYR);
        self.closing_mm_yr().max(self.nominal_mm_yr * share)
    }
}

/// A world's uplift budget.
#[derive(Debug, Clone, PartialEq)]
pub struct UpliftBudget {
    pub land_cells: usize,
    /// Land cells at rate exactly 0 and under 5 m/Myr (subsiding included).
    pub at_zero: usize,
    pub under_5: usize,
    /// All land, then each of `SETTINGS`.
    pub all: SettingBudget,
    pub settings: [SettingBudget; 6],
    /// Present collision belts, by event id.
    pub belts: Vec<CreepBelt>,
}

/// The `RATE_BINS` bin of `rate`.
pub fn rate_bin(rate: f32) -> usize {
    RATE_EDGES_M_MYR.iter().take_while(|&&e| rate >= e).count()
}

/// The `SETTINGS` index of a land cell from its present orogeny code and age:
/// collision (code 1) and accreted terrane (5) are collision, arc (2) and
/// retro-arc fold-thrust belt (6) are arc, each a relict belt instead once
/// older than `RELICT_AGE_MYR`; rift (3) and strike-slip (4) at any age; no
/// code is craton or platform.
pub fn setting_of(code: u8, age_myr: f64) -> usize {
    let relict = age_myr > RELICT_AGE_MYR;
    match code {
        1 | 5 if !relict => 0,
        2 | RETRO_ARC_CODE if !relict => 1,
        1 | 2 | 5 | RETRO_ARC_CODE => 5,
        3 => 2,
        4 => 3,
        _ => 4,
    }
}

/// p10, p50 and p90 of `values` (reordered); zeros when empty.
fn deciles(values: &mut [f32]) -> [f32; 3] {
    if values.is_empty() {
        return [0.0; 3];
    }
    [0.1, 0.5, 0.9].map(|q| {
        let k = ((values.len() - 1) as f64 * q).round() as usize;
        *values.select_nth_unstable_by(k, f32::total_cmp).1
    })
}

/// Rates, erodibilities and U/K of one group of cells, before the deciles.
#[derive(Default)]
struct Samples {
    rate: Vec<f32>,
    k: Vec<f32>,
    uk: Vec<f32>,
    bins: [usize; 8],
}

impl Samples {
    fn push(&mut self, rate: f32, k: f32) {
        self.rate.push(rate);
        self.k.push(k);
        self.uk.push(rate / k);
        self.bins[rate_bin(rate)] += 1;
    }

    fn budget(mut self) -> SettingBudget {
        SettingBudget {
            cells: self.rate.len(),
            rate: deciles(&mut self.rate),
            bins: self.bins,
            erodibility: deciles(&mut self.k),
            u_over_k: deciles(&mut self.uk),
        }
    }
}

/// The uplift budget of `world`; `None` when its broad pass kept no uplift
/// (a legacy history).
pub fn uplift_budget(world: &World) -> Option<UpliftBudget> {
    let [rate, erodibility, _] = world.broad.uplift.as_ref()?.present()?;
    let h = &world.history;
    let present = &h.present;
    let geometry = &world.config.spec.geometry;
    let broad = &world.broad;
    let cells = broad.spec.cells as usize;
    let cb = broad.spec.cell_blocks;
    let apron = (-broad.spec.origin / cb) as usize;
    let n = geometry.broad_cells() as usize;
    let domain = geometry.domain_blocks;
    let (ox, oz) = world.crop.offset_blocks;
    // note: the world report's own mapping (`report::world::world_report`),
    // repeated: the coarse history cell under a playable broad cell's centre.
    let coarse = |c: usize, offset: i64| {
        let block = c as i64 * cb + cb / 2 + offset;
        (block.rem_euclid(domain) / COARSE_CELL_BLOCKS) as usize
    };

    // Present collision episodes and their belt (coarse cells of the event).
    let dt = h.t_end_myr / h.steps.max(1) as f64;
    let open: Vec<_> = h
        .events
        .iter()
        .filter(|e| e.kind == EventKind::Collision && e.t_end_myr >= h.t_end_myr - 0.5 * dt)
        .collect();
    let belt_of = |c: usize| -> Option<usize> {
        if present.orogeny_type[c] != EventKind::Collision.code() {
            return None;
        }
        open.iter().position(|e| e.id == present.event_id[c])
    };
    let mut belt_rates: Vec<Vec<f32>> = vec![Vec::new(); open.len()];

    let mut all = Samples::default();
    let mut by_setting: [Samples; 6] = Default::default();
    let (mut at_zero, mut under_5) = (0, 0);
    for z in 0..n {
        let row = coarse(z, oz) * h.n;
        for x in 0..n {
            let i = (apron + z) * cells + apron + x;
            if broad.height[i] <= 0.0 {
                continue;
            }
            let c = row + coarse(x, ox);
            let (u, k) = (rate[i], erodibility[i]);
            at_zero += usize::from(u == 0.0);
            under_5 += usize::from(u < 5.0);
            all.push(u, k);
            by_setting[setting_of(present.orogeny_type[c], present.orogeny_age[c])].push(u, k);
            if let Some(b) = belt_of(c) {
                belt_rates[b].push(u);
            }
        }
    }

    let firm = h.contact_diag.as_ref().map(|d| &d.firm_at_end);
    let share = |p: u8| {
        h.plate_motion.get(usize::from(p)).map_or(0.0, |m| {
            if m.nominal_mm_yr > 0.0 {
                m.realised_mm_yr / m.nominal_mm_yr
            } else {
                0.0
            }
        })
    };
    let belts = open
        .iter()
        .zip(belt_rates)
        .map(|(e, mut rates)| {
            let (a, b) = e.plates;
            // The pair's boundary: cells of either plate with a 4-neighbour
            // on the other.
            let (mut closing, mut closing_cells) = (0.0, 0usize);
            for c in 0..h.n * h.n {
                let own = h.plate_id[c];
                if own != a && own != b {
                    continue;
                }
                let other = if own == a { b } else { a };
                let (x, z) = (c % h.n, c / h.n);
                let wrap = |v: usize, d: isize| (v as isize + d).rem_euclid(h.n as isize) as usize;
                let touches = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .any(|&(dx, dz)| h.plate_id[wrap(z, dz) * h.n + wrap(x, dx)] == other);
                if touches && present.closing_rate[c] > 0.0 {
                    closing += present.closing_rate[c];
                    closing_cells += 1;
                }
            }
            let rule = deciles(&mut rates);
            CreepBelt {
                event: e.id,
                plates: e.plates,
                contact_myr: h.t_end_myr - e.t_start_myr,
                nominal_mm_yr: if closing_cells > 0 {
                    closing / closing_cells as f64
                } else {
                    0.0
                },
                realised_share: 0.5 * (share(a) + share(b)),
                firm: firm.is_some_and(|f| {
                    f.get(usize::from(a)).copied().unwrap_or(false)
                        || f.get(usize::from(b)).copied().unwrap_or(false)
                }),
                // The uplift rules' own band half-width of the episode (its
                // zone slot is its event id), both flanks.
                width_km: broad
                    .band_widths_m
                    .get(usize::from(e.id))
                    .map_or(0.0, |half| 2.0 * half / 1000.0),
                land_cells: rates.len(),
                rule_m_myr: [rule[1], rule[2]],
            }
        })
        .collect();

    Some(UpliftBudget {
        land_cells: all.rate.len(),
        at_zero,
        under_5,
        all: all.budget(),
        settings: by_setting.map(Samples::budget),
        belts,
    })
}

/// Broad cell side in km of `world`, for the budget's areas.
pub fn broad_cell_km(world: &World) -> f64 {
    world.broad.spec.cell_blocks as f64 * WORLD_METRES_PER_BLOCK / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_fall_in_their_class_bins_and_codes_in_their_settings() {
        let bins: Vec<usize> = [
            -1.0, 0.0, 4.9, 5.0, 29.0, 40.0, 50.0, 299.0, 300.0, 1000.0, 4999.0, 5000.0,
        ]
        .map(rate_bin)
        .to_vec();
        assert_eq!(bins, [0, 1, 1, 2, 2, 3, 4, 4, 5, 6, 6, 7]);
        assert_eq!(setting_of(1, 0.0), 0);
        assert_eq!(setting_of(5, 10.0), 0);
        assert_eq!(setting_of(1, 10.5), 5);
        assert_eq!(setting_of(RETRO_ARC_CODE, 3.0), 1);
        assert_eq!(setting_of(2, 50.0), 5);
        assert_eq!(setting_of(3, 80.0), 2);
        assert_eq!(setting_of(4, 0.0), 3);
        assert_eq!(setting_of(0, 0.0), 4);
    }

    #[test]
    fn a_creeping_belt_feeds_little_and_the_young_residual_fades_to_the_old() {
        let belt = |contact_myr: f64| CreepBelt {
            event: 1,
            plates: (0, 1),
            contact_myr,
            nominal_mm_yr: 60.0,
            realised_share: 0.05,
            firm: true,
            width_km: 200.0,
            land_cells: 10,
            rule_m_myr: [0.0, 0.0],
        };
        let old = belt(200.0);
        // 3 mm/yr over a 200 km belt of 35 km crust: 525 m/Myr.
        assert!((old.fed_m_myr() - 525.0).abs() < 1e-9);
        assert!((old.proposed_mm_yr() - 3.0).abs() < 1e-3);
        let young = belt(0.0);
        assert!((young.proposed_mm_yr() - 30.0).abs() < 1e-9);
        assert!(young.fed_by(young.proposed_mm_yr()) > 5000.0);
    }

    #[test]
    fn deciles_pick_the_nearest_rank() {
        let mut v: Vec<f32> = (0..11).map(|i| i as f32).collect();
        assert_eq!(deciles(&mut v), [1.0, 5.0, 9.0]);
        assert_eq!(deciles(&mut []), [0.0; 3]);
    }
}
