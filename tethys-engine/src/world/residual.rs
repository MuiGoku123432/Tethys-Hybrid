//! The young-collision closing-rate residual (plan 02.7-05; DEC-P25-13,
//! DEC-P25-18; proposed in 02.7-UPLIFT.md). Its settings are the world-only
//! `uplift_residual` section ([`ResidualParams`], never in `TectonicsParams`
//! and never hashed); off by default, on by default under
//! `history.contact = proportional` ([`ResidualParams::resolve_in_force`],
//! DEC-P25-23).
//!
//! Today's collision rate (`stages::uplift`) reads no closing rate, and the
//! frozen contact rule leaves collisions creeping at a few mm/yr (DEC-P25-10's
//! residual). A young collision keeps converging at a good share of its
//! plates' drawn speed (India still closes on Asia at a few cm/yr 50 Myr
//! after first contact), so the residual gives every collision still in
//! contact at the present the closing
//! `max(realised, (old + (young - old) exp(-t / fade_myr)) x nominal)` after
//! t Myr in contact: half the drawn closing at first contact, fading to the
//! frozen 0.05 from about 60 Myr. The closing feeds rock uplift by flux
//! balance, the crust carried in (`accreted_km` thick) leaving by erosion
//! over the belt's width: `closing x accreted / width`, at most `cap_m_myr`
//! (the top of the active class) so young belts cannot overshoot. A belt
//! cell takes the larger of its own rate and its belt's fed rate. It changes
//! only the uplift rate the world keeps (the `uplift_epochs` sidecar) and the
//! preview reads; no height, key or tile moves, and the plate motion is
//! untouched.

use serde::{Deserialize, Serialize};

use crate::params::{Overrides, ParamError, resolve_section};
use crate::stages::tectonics::history::{EventKind, WorldHistory};

/// The world-only override section of the residual.
pub const RESIDUAL_SECTION: &str = "uplift_residual";
/// The narrowest width a belt's fed rate is spread over, km: about the
/// narrowest collision belts of the 02.7 worlds (02.7-UPLIFT.md: 22-50 km).
/// Episodes whose band is a cell or two wide (no land in it) would otherwise
/// read as a 2 km belt at the cap.
pub const MIN_WIDTH_KM: f64 = 40.0;

/// Whether the residual is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Switch {
    #[default]
    Off,
    On,
}

/// The `uplift_residual` section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ResidualParams {
    /// `off` (default) or `on`.
    pub collision: Switch,
    /// Share of the drawn closing a collision keeps at first contact.
    pub young: f64,
    /// Share it fades to: DEC-P25-10's frozen stiff residual.
    pub old: f64,
    /// E-folding time of the fade, Myr.
    pub fade_myr: f64,
    /// Highest rate the residual gives a belt, m/Myr: the top of the active
    /// class (DEC-P25-18).
    pub cap_m_myr: f64,
    /// Thickness of the crust a closing carries into its belt, km: real belts
    /// accrete the upper 10-30 km and subduct the rest (02.7-UPLIFT.md).
    pub accreted_km: f64,
}

impl Default for ResidualParams {
    fn default() -> Self {
        Self {
            collision: Switch::Off,
            young: 0.5,
            old: 0.05,
            fade_myr: 15.0,
            cap_m_myr: 5000.0,
            accreted_km: 20.0,
        }
    }
}

impl ResidualParams {
    /// The `uplift_residual` section of `overrides` over the defaults,
    /// checked.
    pub fn resolve(overrides: &Overrides) -> Result<ResidualParams, ParamError> {
        let (p, _): (ResidualParams, _) =
            resolve_section(overrides.section(RESIDUAL_SECTION), RESIDUAL_SECTION)?;
        p.validate()?;
        Ok(p)
    }

    /// The section in force on a world of `history` (DEC-P25-23): under
    /// `history.contact = proportional` a section that does not name
    /// `collision` takes `collision = on`; a named value stays
    /// (`uplift_residual.collision=off` turns it off). Legacy and kinematic
    /// worlds keep the section as given (off by default). Never hashed, so no
    /// key moves with it.
    pub fn resolve_in_force(
        overrides: &Overrides,
        history: &crate::stages::tectonics::HistoryParams,
    ) -> Result<ResidualParams, ParamError> {
        use crate::stages::tectonics::Contact;
        let mut section = overrides.section(RESIDUAL_SECTION).cloned();
        if history.contact == Contact::Proportional {
            match &mut section {
                None => section = Some(serde_json::json!({ "collision": "on" })),
                Some(serde_json::Value::Object(map)) if !map.contains_key("collision") => {
                    map.insert("collision".to_owned(), serde_json::json!("on"));
                }
                // A section naming its switch, or not an object (refused
                // when it is resolved), stays as given.
                Some(_) => {}
            }
        }
        let (p, _): (ResidualParams, _) = resolve_section(section.as_ref(), RESIDUAL_SECTION)?;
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
                    field: format!("{RESIDUAL_SECTION}.{field}"),
                    message: format!("must be {range}"),
                })
            }
        };
        check("young", (0.0..=1.0).contains(&self.young), "in 0..=1")?;
        check(
            "old",
            (0.0..=self.young).contains(&self.old),
            "in 0..=young",
        )?;
        check(
            "fade_myr",
            self.fade_myr > 0.0 && self.fade_myr <= 500.0,
            "in (0, 500]",
        )?;
        check(
            "cap_m_myr",
            (0.0..=8000.0).contains(&self.cap_m_myr),
            "in 0..=8000",
        )?;
        check(
            "accreted_km",
            (1.0..=60.0).contains(&self.accreted_km),
            "in 1..=60",
        )
    }

    /// The share of its drawn closing a collision keeps after `contact_myr`
    /// in contact.
    pub fn share(&self, contact_myr: f64) -> f64 {
        self.old + (self.young - self.old) * libm::exp(-contact_myr / self.fade_myr)
    }
}

/// A collision still in contact at the present and the rate the residual
/// gives its belt.
#[derive(Debug, Clone, PartialEq)]
pub struct BeltResidual {
    pub event: u16,
    /// Time in contact, Myr.
    pub contact_myr: f64,
    /// Mean positive present closing over the pair's boundary as drawn,
    /// mm/yr (0 when the pair shares no boundary).
    pub nominal_mm_yr: f64,
    /// The closing realised over the last motion window, mm/yr.
    pub realised_mm_yr: f64,
    /// The residual's closing, mm/yr.
    pub closing_mm_yr: f64,
    /// The belt width it is spread over, km.
    pub width_km: f64,
    /// The fed rate, m/Myr, after the cap.
    pub rate_m_myr: f64,
}

/// Every collision episode still in contact on `h`'s last step with the
/// residual's closing and fed rate under `p`, each belt `width_km(event)`
/// wide (belts of no width get no rate). Plan 02.7-01's creep lines measure
/// the same closings (`report::uplift`).
pub fn belt_residuals(
    h: &WorldHistory,
    p: &ResidualParams,
    width_km: &dyn Fn(u16) -> f64,
) -> Vec<BeltResidual> {
    let present = &h.present;
    let dt = h.t_end_myr / h.steps.max(1) as f64;
    let share = |plate: u8| {
        h.plate_motion.get(usize::from(plate)).map_or(0.0, |m| {
            if m.nominal_mm_yr > 0.0 {
                m.realised_mm_yr / m.nominal_mm_yr
            } else {
                0.0
            }
        })
    };
    let n = h.n;
    h.events
        .iter()
        .filter(|e| e.kind == EventKind::Collision && e.t_end_myr >= h.t_end_myr - 0.5 * dt)
        .map(|e| {
            let (a, b) = e.plates;
            // The pair's boundary: cells of either plate with a 4-neighbour on
            // the other (`report::uplift::uplift_budget`).
            let (mut closing, mut cells) = (0.0, 0usize);
            for c in 0..n * n {
                let own = h.plate_id[c];
                if own != a && own != b {
                    continue;
                }
                let other = if own == a { b } else { a };
                let (x, z) = (c % n, c / n);
                let wrap = |v: usize, d: isize| (v as isize + d).rem_euclid(n as isize) as usize;
                let touches = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .any(|&(dx, dz)| h.plate_id[wrap(z, dz) * n + wrap(x, dx)] == other);
                if touches && present.closing_rate[c] > 0.0 {
                    closing += present.closing_rate[c];
                    cells += 1;
                }
            }
            let nominal = if cells > 0 {
                closing / cells as f64
            } else {
                0.0
            };
            let contact_myr = h.t_end_myr - e.t_start_myr;
            let realised = nominal * 0.5 * (share(a) + share(b));
            let kept = realised.max(p.share(contact_myr) * nominal);
            // A belt with no measured width (an episode with no band or body
            // left) gets none; a measured one is at least `MIN_WIDTH_KM`.
            let measured = width_km(e.id);
            let width = if measured > 0.0 {
                measured.max(MIN_WIDTH_KM)
            } else {
                0.0
            };
            let rate = if width > 0.0 {
                (kept * p.accreted_km * 1000.0 / width).min(p.cap_m_myr)
            } else {
                0.0
            };
            BeltResidual {
                event: e.id,
                contact_myr,
                nominal_mm_yr: nominal,
                realised_mm_yr: realised,
                closing_mm_yr: kept,
                width_km: width,
                rate_m_myr: rate,
            }
        })
        .collect()
}

/// The width, km, a belt's fed rate is spread over: its body's width when
/// `belts.body` measured one (`body_widths_km`, by event id, 0 or absent
/// otherwise), else both flanks of the uplift rules' band (`band_widths_m`,
/// half-widths by event id), as plan 02.7-01's creep lines read it.
pub fn width_km(body_widths_km: &[f64], band_widths_m: &[f64], id: u16) -> f64 {
    match body_widths_km.get(usize::from(id)) {
        Some(&w) if w > 0.0 => w,
        _ => band_widths_m
            .get(usize::from(id))
            .map_or(0.0, |half| 2.0 * half / 1000.0),
    }
}

/// Raises `rate` (m/Myr, one value per cell) on every cell whose collision
/// code (`orogeny[i] == 1`) and event id (`event[i]`) name a belt of
/// `belts` to at least that belt's fed rate.
pub fn apply(rate: &mut [f32], orogeny: &[u8], event: &[u16], belts: &[BeltResidual]) {
    let mut fed = vec![0.0f32; usize::from(u16::MAX) + 1];
    for b in belts {
        fed[usize::from(b.event)] = b.rate_m_myr as f32;
    }
    let collision = EventKind::Collision.code();
    for ((r, &code), &id) in rate.iter_mut().zip(orogeny).zip(event) {
        if code == collision {
            *r = r.max(fed[usize::from(id)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_share_fades_from_half_to_the_frozen_residual() {
        let p = ResidualParams::default();
        assert!((p.share(0.0) - 0.5).abs() < 1e-12);
        assert!((p.share(15.0) - (0.05 + 0.45 / std::f64::consts::E)).abs() < 1e-12);
        assert!((p.share(200.0) - 0.05).abs() < 1e-5);
        assert_eq!(p.validate(), Ok(()));
        let bad = ResidualParams {
            old: 0.6,
            ..ResidualParams::default()
        };
        assert!(bad.validate().is_err());
    }

    #[test]
    fn apply_raises_only_the_belts_collision_cells_and_never_lowers() {
        let belts = [BeltResidual {
            event: 7,
            contact_myr: 0.0,
            nominal_mm_yr: 60.0,
            realised_mm_yr: 3.0,
            closing_mm_yr: 30.0,
            width_km: 200.0,
            rate_m_myr: 3000.0,
        }];
        let mut rate = [100.0f32, 4000.0, 100.0, 100.0];
        let orogeny = [1u8, 1, 2, 1];
        let event = [7u16, 7, 7, 8];
        apply(&mut rate, &orogeny, &event, &belts);
        assert_eq!(rate, [3000.0, 4000.0, 100.0, 100.0]);
    }
}
