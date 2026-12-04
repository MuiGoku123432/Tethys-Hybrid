//! The welds of plan 02.6-06 (DEC-P25-10, VISION-REGISTER V28.009), world
//! path only, under the proportional contact rule.
//!
//! - **Stranded-terrane weld** (`history.terrane_weld_km2`): at a pair's first
//!   firm contact, a partner whose weld group holds less continental crust
//!   than the threshold welds onto the overriding plate as land instead of
//!   being consumed. Its continental cells move onto the overriding plate
//!   with their crust (`plates::transfer`, the docking path of terrane
//!   accretion); its ocean floor stays on its own plate and moves on. The
//!   overriding side is the weld group with more continental crust (ties to
//!   the lower plate id), and the receiving plate is the one of that group
//!   whose contact with the partner carried the most hits.
//! - **Collision weld** (`history.collision_weld_myr`): a pair of continents
//!   (both groups holding at least the wall rule's continent size; a speck of
//!   continental crust on an ocean plate is the terrane weld's) that has had
//!   a firm contact, whose continents have touched in every step since for
//!   the set time, and whose two groups both moved slower than the speed
//!   rule's stall line over that time, welds into one plate: every cell of the group
//!   with less continental crust moves onto the other's plate (the same
//!   transfer), ending the residual creep between them.
//!
//! Both welds act only on pairs that have been apart: a pair counts from the
//! first step after its continents were seen not touching, so the pieces of
//! the starting landmass, which start side by side, and a rift sliver still
//! against its parent are not welded back together before they ever parted
//! (as the history's `collisions` count only continents that had parted).
//! A pair's first firm contact is its first after that.
//!
//! The state here is carried from step to step and changes the history; the
//! weld records are also reported. Both welds off (their defaults), nothing
//! here runs and the history is bit for bit plan 02.6-05's.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::history::STALLED_MIN_NOMINAL_MM_YR;

/// The kind of a weld.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeldKind {
    /// A small partner welded on as land at its first firm contact.
    Terrane,
    /// A pair stalled in firm contact for the set time welded into one plate.
    Collision,
}

/// One weld of a world history.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weld {
    pub kind: WeldKind,
    /// History time at the end of the step it welded in, Myr, and of the
    /// pair's first firm contact.
    pub t_myr: f64,
    pub first_firm_myr: f64,
    /// The donor weld group's root plate and the receiving plate (ranks).
    pub donor: u8,
    pub receiver: u8,
    /// Continental crust moved onto the receiving plate, km2, and all the
    /// crust moved (the ocean floor too under the collision weld), km2.
    pub continental_km2: f64,
    pub owned_km2: f64,
    /// The receiving weld group's continental area before the weld, km2.
    pub receiver_km2: f64,
}

/// What the pair probe saw in one step (`history::pair_seen`).
#[derive(Debug, Default)]
pub(super) struct PairSeen {
    /// Weld-group pairs (lower root, higher root) in firm contact this step
    /// (`contact::is_firm` on the pair's own hits, either way), each with
    /// the plate pair (one in each group, lower group first) whose contact
    /// carried the most hits.
    pub(super) firm: BTreeMap<(usize, usize), (usize, usize)>,
    /// Each weld group's continental area at the start of the step, km2,
    /// indexed by its root (0 for plates that are not a root).
    pub(super) continental_km2: Vec<f64>,
}

/// A weld to make this step: move the donor group's continental cells (or
/// all its cells) onto `receiver`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Dock {
    pub(super) kind: WeldKind,
    pub(super) donor: usize,
    pub(super) receiver: usize,
    pub(super) first_firm_step: usize,
    pub(super) receiver_km2: f64,
}

/// The welds' state, carried from step to step.
#[derive(Debug, Default)]
pub(super) struct WeldState {
    /// Weld-group pairs, both holding continent, seen with their continents
    /// apart (not touching) at the end of some step.
    apart: BTreeSet<(usize, usize)>,
    /// Each weld-group pair's first firm step after it was apart.
    first_firm: BTreeMap<(usize, usize), usize>,
    /// The plate pair that carried the pair's contact at its last firm step.
    carrier: BTreeMap<(usize, usize), (usize, usize)>,
    /// The first step of each touching pair's current run of steps with its
    /// continents side by side.
    touching_from: BTreeMap<(usize, usize), usize>,
    /// Each plate's travel (cells) after each of the last steps, oldest
    /// first, `window + 1` of them (collision weld only).
    travel: VecDeque<Vec<f64>>,
    /// The welds made, in order.
    pub(super) done: Vec<Weld>,
}

/// The settings `WeldState::plan` reads: the terrane threshold (km2, 0 off),
/// the collision weld's window in steps (0 off) and the continental area
/// (km2) both its groups must hold, and the cell size (km) and step length
/// (Myr) that turn travel into speed.
#[derive(Debug, Clone, Copy)]
pub(super) struct WeldRules {
    pub(super) terrane_km2: f64,
    pub(super) window: usize,
    pub(super) continent_km2: f64,
    pub(super) km_per_cell: f64,
    pub(super) dt: f64,
}

impl WeldState {
    /// The welds of step `step`, after its moves and gathers: `seen` from the
    /// pair probe before the moves, `groups` each plate's weld-group root,
    /// `touching` the group pairs whose continents stand side by side after
    /// the step,
    /// `travel` each plate's travel (cells) after the step's move.
    pub(super) fn plan(
        &mut self,
        step: usize,
        seen: &PairSeen,
        groups: &[usize],
        touching: &BTreeSet<(usize, usize)>,
        travel: &[f64],
        rules: WeldRules,
    ) -> Vec<Dock> {
        let area = |g: usize| seen.continental_km2.get(g).copied().unwrap_or(0.0);
        // The overriding group: more continental crust, ties to the lower id.
        let sides = |(lo, hi): (usize, usize)| {
            if area(lo) >= area(hi) {
                (lo, hi)
            } else {
                (hi, lo)
            }
        };
        let carrier_in = |carrier: Option<&(usize, usize)>, pair: (usize, usize), g: usize| {
            carrier
                .map(|&(a, b)| if g == pair.0 { a } else { b })
                .filter(|&p| groups.get(p) == Some(&g))
                .unwrap_or(g)
        };
        // Pairs of continent-holding groups apart now (`touching` is after
        // the step; a pair touching for the first time was apart before).
        let roots: Vec<usize> = (0..seen.continental_km2.len())
            .filter(|&g| seen.continental_km2[g] > 0.0)
            .collect();
        for (k, &a) in roots.iter().enumerate() {
            for &b in &roots[k + 1..] {
                if !touching.contains(&(a, b)) {
                    self.apart.insert((a, b));
                }
            }
        }
        let mut terranes = Vec::new();
        for (&pair, &plates) in &seen.firm {
            if !self.apart.contains(&pair) {
                continue;
            }
            self.carrier.insert(pair, plates);
            if self.first_firm.contains_key(&pair) {
                continue;
            }
            self.first_firm.insert(pair, step);
            let (over, under) = sides(pair);
            if rules.terrane_km2 > 0.0 && area(under) > 0.0 && area(under) < rules.terrane_km2 {
                terranes.push(Dock {
                    kind: WeldKind::Terrane,
                    donor: under,
                    receiver: carrier_in(Some(&plates), pair, over),
                    first_firm_step: step,
                    receiver_km2: area(over),
                });
            }
        }
        terranes.sort_by(|a, b| {
            area(a.donor)
                .total_cmp(&area(b.donor))
                .then(a.donor.cmp(&b.donor))
                .then(a.receiver.cmp(&b.receiver))
        });
        let mut collisions = Vec::new();
        if rules.window > 0 {
            self.travel.push_back(travel.to_vec());
            while self.travel.len() > rules.window + 1 {
                self.travel.pop_front();
            }
            self.touching_from.retain(|pair, _| touching.contains(pair));
            for &pair in touching {
                self.touching_from.entry(pair).or_insert(step);
            }
            let full = self.travel.len() == rules.window + 1;
            let speed = |g: usize| -> Option<f64> {
                let (then, now) = (self.travel.front()?, travel);
                let moved = now.get(g)? - then.get(g)?;
                Some(moved * rules.km_per_cell / (rules.window as f64 * rules.dt))
            };
            let stalled = |g: usize| speed(g).is_some_and(|v| v < STALLED_MIN_NOMINAL_MM_YR);
            for (&pair, &first) in &self.first_firm {
                let Some(&from) = self.touching_from.get(&pair) else {
                    continue;
                };
                let held = step + 1 - first.max(from);
                let continents = area(pair.0).min(area(pair.1)) >= rules.continent_km2;
                if full && held >= rules.window && stalled(pair.0) && stalled(pair.1) {
                    let (over, under) = sides(pair);
                    if continents {
                        collisions.push(Dock {
                            kind: WeldKind::Collision,
                            donor: under,
                            receiver: carrier_in(self.carrier.get(&pair), pair, over),
                            first_firm_step: first,
                            receiver_km2: area(over),
                        });
                    }
                }
            }
        }
        // Each group welds at most once a step, as donor or receiver; the
        // rest wait for the next step.
        let mut involved: BTreeSet<usize> = BTreeSet::new();
        let mut out = Vec::new();
        for d in terranes.into_iter().chain(collisions) {
            let receiving = groups.get(d.receiver).copied().unwrap_or(d.receiver);
            if involved.contains(&d.donor) || involved.contains(&receiving) {
                continue;
            }
            involved.insert(d.donor);
            involved.insert(receiving);
            out.push(d);
        }
        out
    }
}
