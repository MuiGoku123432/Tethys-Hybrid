# Replan: improving the kinematic engine (proposal, 2026-12-02)

**Status: reviewed by the user 2026-12-02 (answers in section 6; recorded as DEC-P25-05 and DEC-P25-06).** Section 6 overrides sections 1-5 where they differ. It follows the 02.5 no-go (DEC-P25-04). Source: the read-only audit of 2026-12-02 (02.4-SURVEY.md, the 02.1-02.4 flyover notes, 02.5-SPIKE.md and the code). Code line numbers are from that audit.

## 1. The decision to reopen: "the kinematic rule is not re-tuned"

- **Where it stands.**
  - `ROADMAP.md:467` (02.6 scope, user 2026-11-29): "The kinematic attractor rule is not re-tuned."
  - `ROADMAP.md:350` (the fallback): crowding and contact changes "in Physical mode only (Kinematic stays frozen as the baseline)".
  - Behind both is DEC-P24-01: `physical.rules = kinematic` reproduces the pre-02.4 world bit for bit.
- **Proposed new decision (DEC-P25-05, for the user to accept):**
  - The history rules (the contact or wall rule, dispersal, attractors, the start layout, the cut) may be re-tuned.
  - `physical.rules = kinematic` stays frozen and pinned as the pre-02.4 baseline.
  - Today's default (Physical: the 02.4 mantle and subduction on the kinematic history) is **pinned first** and stays selectable as the "legacy" setting, so every flyover has a reproducible "before".
  - New behaviour goes behind world-only settings in a new `history` section, never in `TectonicsParams`, because that struct is shared with the per-tile path.
- **What this touches:**
  - **Pins that must keep passing:** the Kinematic history hashes, `run_world` n=160, broad heights, the per-tile history, the tile bytes and keys, and the ENG-08 per-tile lines (02.4-SURVEY.md:429-448).
  - **New pins:** today's Physical.
  - **World keys:** every history change bumps a code version, so all cached worlds are rebuilt.
  - **Test bars that move:** the land-share band, the world tectonics gate, the border band (0.02 bar; Kinematic already fails it at 0.04-0.06), the microcontinent test, and two world_layout unit tests.
  - **Per-tile path:** `Plate::wall_scale` is shared with per-tile generation, so the new contact rule must be world-path only.

## 2. Audit: what makes kinematic worlds look wrong or cramped, ranked by the five rules

Rules: 1 horizon, 2 walls not spikes, 3 routes exist, 4 reads from the air, 5 room to breathe.

| # | Problem | Evidence | Rules hurt | Measured today? | Size |
|---|---|---|---|---|---|
| P1 | **Stop-dead contact rule (the freeze).** One newly overlapping cell sets a plate's step to 0 (`plates.rs:43`, `810-842`). Welded rift partners stop with it (`history.rs:1338`). Overlapping continent is deleted, not thickened. | Stalled 11-19 % at 20 Myr, about 50 % at 50 Myr, 85-98 % at the end. The blocking contact is 0.2-0.3 % of the plate's continent. 29-36 % of stalls come from a welded partner. It also causes the 02.4 misses on uplift rate, slab basins and slow-plate swell width. | 5 high; 2 medium-high; 4 medium | `stalled plates` (step rule) yes. The speed-based stalled/slowed lines exist only in spike code | M-L (needs a mass rule: overlap turns into thickening) |
| P2 | **Radial dispersal on a wrapped world.** Pieces push straight away from the supercontinent's centre (`Phase::Dispersal(world.centre)`, `history.rs:2369`). On a torus they may meet again across the wrap. Dispersal lasts 0.8-0.9 of the history in 90 % of seeds. | The jam forms during dispersal (over half stalled by 50-60 Myr; convergence starts at 120-135 Myr). **That the stalls happen across the wrap is a guess, not measured.** | 5 high (inferred); 4 medium | No: stall onsets by phase and position are missing | S-M |
| P3 | **Attractors.** Window continents head for 1-3 points within ±1,100 km of the window centre (window half-width about 2,460 km). They were added in 02.2 to keep land out of the 150 km border band. | ROADMAP:467: "a pile-up with ocean-only regions round the rim". **No kinematic middle-against-rim number has ever been measured.** With most plates already frozen at 120 Myr, this phase may move little (a guess). | 5 high by design, size unmeasured; 4 low-medium | No: sea gap and land spread exist only in spike code | S, but tied to the border-band bar |
| P6 | **Belts narrow, with low bodies.** Fixed zone widths (collision 20-75 km, massif 100 km, wedge up to 150 km), and frozen collisions thickening in place. | 02.7 baseline: most belts 100-150 km wide, median body y 130-800 under tops of y 1,160-1,625. | 2 high; 1 and 4 medium | Partly: no belt width or body distribution line | L: phase (c) |
| P7 | **Flat at block scale.** Every 16×16 patch is a bilinear plane. | 57-63 % of land rises at most 1 block per 16; user: "far too much flatness". | 1 and 4 high | No | L: phase (d) |
| P9 | **Islands are cones only.** | Sliver islands 0; the microcontinent test fails. | 5 and 4 medium | `islands:` yes | M: phase (d) |
| P4 | **The cut frames the cluster.** The playable square goes where its border band holds the least land, which centres any cluster. | Code (`world/cut.rs:86-130`). | 5 low-medium | No | S-M |
| P5 | **Land fraction.** The "55 %" is the area *before* the opening rifts. Present continental crust is 25-33 % of the domain; land in the playable square is 18-31 % (Kinematic). | DEC-P22-06 band 25-35 %. Seeds 1 and 3 are under it in Kinematic. | 5 low-medium | `land share:` yes | S (constants); conflicts with DEC-P22-06 if lowered |
| P8 | **No foothills or foreland fold-thrust step.** | Wanted (V15.006, 02.7 scope). | 2 medium | No | M: phase (d) |
| P10 | **No pass metric.** | 02.7 SC4 asks for one. | 3 | No | M: phase (d) |
| P11 | **Seed instability.** Layouts diverge between modes on the same seed. | Seed 3: 8.9 % land against 18.2 %. | every flyover | `land share`, `continents` | Not a fix: compare over the seed set (median and worst), not seed by seed |

**What the audit changes in the order you gave.**
- **Freeze first.** The freeze (b) causes most of the crowding. Over half the plates are frozen long before attractors switch on, so attractor work (a) can't be judged on frozen plates.
- **Land fraction is not the lever.** It is already about Earth-like, and the 55 % is a pre-rift figure.
- **Proposal:** (a) and (b) become one phase, freeze first. (c) and (d) follow, because both need moving plates.

## 3. Proposed phases

Each phase replaces the dropped 02.6-02.8. Numbers are placeholders until the user approves; the ROADMAP gets rewritten after review.

### Phase 02.6: Room to breathe (crowding and the freeze)
1. **Measure and pin first (no engine change):**
   - Move the spike's measures into `tethys report --world` for every mode:
     - sea gap (median and worst between continents of at least 40,000 km²);
     - land spread (middle against rim);
     - speed-based stalled (10 Myr mean under 5 mm/yr) and slowed (under 25 % of the plate's own best), over time;
     - plate speeds against 20-100 mm/yr.
   - Add the missing "coast facing open sea" share, and stall onsets by phase (dispersal or convergence) and by position.
   - Pin today's Physical.
   - Run the "before" on seeds 1, 2 and 2444543505858278042 at the default width.
   - This settles the two guesses above (stalls across the wrap; attractors moving little) before any change.
2. **Contact rule:**
   - Plates slow in proportion to the contact instead of stopping (world path only).
   - Overlapping continent turns into thickening and belt widening instead of being deleted.
   - Welded partners slow with the plate, not stop.
3. **Dispersal geometry and start layout:** headings that don't run into each other across the wrap (several centres, or ridge-driven pushes), and the opening rift widths and supercontinent shape.
4. **Attractors and the cut:** spread out or remove the attractors, and add a spread term to the window choice. This goes together with a user decision on the border-band bar.
5. **Land fraction:** only if the flyover asks for more sea, and against DEC-P22-06.
6. **End:** a flyover on the three seeds, before (legacy pinned) and after, judged on the five rules, with the numbers beside it.

### Phase 02.7: Thin-sheet belts, plateaus and rifts on kinematic plate motion
- The plate-free sheet (the `sheet` module carried from the spike) runs over continental crust, with kinematic plate velocities as boundary conditions where plates converge or pull apart.
- Belts, plateaus and rifts come from the sheet's strain and thickening, replacing the fixed collision, massif and wedge widths where the sheet runs.
- **First plan:** cost and coupling at the default width, against the creation ceiling (60 min, target 12-20 min, DEC-P25-03). It reports a progress readout if creation runs long.
- **Needs 02.6:** a sheet driven by frozen plates sees no convergence.
- **Carries:** the 02.4 open rows (uplift rate, slab basins, slow-plate swell width) re-measured on moving plates; the WR-02 remainder; where weak zones come from (old sutures and rifts).

### Phase 02.8: Interiors, foothills, belt edges, islands
- Relief below the 16-block cell, and the interior swell decision (`swell_at`).
- Foothills and the foreland fold-thrust step, and belt edges rising as walls from flat ground.
- Mid-size continental islands (micro-rifts, terrane transfer) beside the arc and hotspot cones.
- Passes and a pass metric (rule 3), and cliffed active coasts where they fit.
- Carries the old 02.7 goal and its baseline numbers.

### Phase 02.9 (optional): Strength with memory
The old 02.8 (strength that weakens with strain and heals), now applied to the sheet.

## 4. How every phase is judged
- **Flyover:** at least three seeds (1, 2, 2444543505858278042) at the default width, before and after, judged by the user against the five rules.
- **Numbers support it and don't replace it:** median and worst over the seed set, with whole-world renders kept out of `renders/`.
- **"Before" stays selectable:**
  - `physical.rules = kinematic` (pre-02.4, frozen);
  - the legacy setting (today's Physical, pinned in 02.6 plan 1);
  - the new behaviour behind the world-only `history` settings until a flyover makes it the default.
- **Disk:** about 2.4 GB per world, about 14.5 GB for a three-seed before/after. Prune after each flyover.

## 5. Decisions needed from the user before building
1. Accept DEC-P25-05 as worded in section 1: Kinematic frozen, today's Physical pinned as legacy, re-tuning behind world-only settings.
2. Merge (a) and (b) into one phase with the freeze first, and run the measure-only plan before any change?
3. Room-to-breathe bars for 02.6, proposed as starting points, judged as median and worst over the three seeds:
   - stalled (speed rule) under 25 % at 60 Myr and under 40 % at the end;
   - sea gap median at least 500 km;
   - land spread ratio middle/rim at most 1.2.
4. The border band: relax the 0.02 bar, or change the cut, when land spreads toward the rim?
5. Land fraction: keep DEC-P22-06's 25-35 % band?
6. Phase numbering: reuse 02.6-02.9 as above, or new numbers?

## 6. User answers (2026-12-02)
1. DEC-P25-05 accepted as worded.
2. (a) and (b) merged, freeze first, the measure-only plan before any change.
3. The three bars accepted as starting points, plus a **breakup bar** (at least 3 continents of 40,000 km2 or more, the largest under 50 % of the land, because the middle-to-rim ratio passes on a single blob) and a **floor on the worst sea gap** (number proposed from the "before" measurements). All bars are revisited after the measure-only step.
4. **Change the cut, don't only relax the bar.** The intent stays: no continent sliced by the border. After the measure step, options with renders (for example straddling continents kept wholly in or wholly out).
5. Keep the 25-35 % land band (DEC-P22-06).
6. Reuse 02.6-02.9; mark the old 02.6-02.8 scopes superseded and fix references to them (spacing checks, islands now in 02.8).
7. **Change to 02.6:** a three-seed flyover right after the contact rule (step 2), before the dispersal and attractor work; the remaining steps are re-ranked from what it shows.
8. Go ahead with the measure-only plan once the thin-sheet carry-over reports byte-identical; stop after the "before" numbers and renders.
