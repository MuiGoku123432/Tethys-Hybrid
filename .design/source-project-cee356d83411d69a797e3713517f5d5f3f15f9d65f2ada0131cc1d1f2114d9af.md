# Replan: improving the kinematic engine (proposal, 2026-12-02)

**Status: reviewed by the user 2026-12-02 (answers in section 6; recorded as DEC-P25-05 and DEC-P25-06).** Section 6 overrides sections 1-5 where they differ. **Section 7 (the uplift budget) is approved in direction by the user (2026-12-02, DEC-P25-08)**, and its eight recommendations are accepted. Final sign-off on the 02.7 plans waits for the 02.6 contact-rule flyover. Section 7 revises the 02.7 and 02.8 outlines in section 3. It follows the 02.5 no-go (DEC-P25-04). Source: the read-only audit of 2026-12-02 (02.4-SURVEY.md, the 02.1-02.4 flyover notes, 02.5-SPIKE.md and the code). Code line numbers are from that audit.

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
*Proposed revision: section 7.2 (three opening plans before the belt work).*
- The plate-free sheet (the `sheet` module carried from the spike) runs over continental crust, with kinematic plate velocities as boundary conditions where plates converge or pull apart.
- Belts, plateaus and rifts come from the sheet's strain and thickening, replacing the fixed collision, massif and wedge widths where the sheet runs.
- **First plan:** cost and coupling at the default width, against the creation ceiling (60 min, target 12-20 min, DEC-P25-03). It reports a progress readout if creation runs long.
- **Needs 02.6:** a sheet driven by frozen plates sees no convergence.
- **Carries:** the 02.4 open rows (uplift rate, slab basins, slow-plate swell width) re-measured on moving plates; the WR-02 remainder; where weak zones come from (old sutures and rifts).

### Phase 02.8: Interiors, foothills, belt edges, islands
*Proposed additions: section 7.3.*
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

## 7. The uplift budget (approved in direction 2026-12-02, DEC-P25-08; 02.7 plans signed off after the 02.6 flyover; nothing built)

Source: `.planning/research/2026-12-02-uplift-budget-findings.md` (tags M measured, S read, D abstract only, E judgement). It doesn't change 02.6.

### 7.1 What it changes and why
- **Uplift rate and rock strength act as one ratio.** River relief goes as (U/K)^(1/n), so uplift and erodibility are tuned together, never one alone.
- **Today's uplift is far too low (M).** It is 10-16 m/Myr where present and 0 on 34-53 % of land. Real active belts run at 1,000-5,000 m/Myr, and quiet land at 5-30 m/Myr. On the world path the rate is computed and then discarded.
- **Local relief saturates near 1,000-1,500 m over 10 km.** Summit height is body height (thick crust) plus capped local relief. Today's belts are the reverse: low bodies (median y 130-800) under tall tops (y 1,160-1,625).
- **Old belts need a residual uplift to survive 50-100 Myr.** Plain stream power flattens them in 1-10 Myr.
- **Rift shoulders are an unused source of walls.** Rift land is 18-26 % of land and flat today (M).
- **The belt work should be judged on eroded terrain.** So a coarse erosion preview comes before it.

### 7.2 Phase 02.7, revised: three opening plans, then the belts
Needs 02.6 (moving plates), because convergence is the source of belt uplift.
1. **Uplift rate kept on the world path and reported.**
   - The `uplift_rate`, `erodibility` and `fabric` fields (`tethys-engine/src/stages/uplift.rs`) are kept on the world path, not discarded.
   - New report lines: the share of land at rate 0; the rate distribution by setting (collision, arc, rift, strike-slip, craton or platform, relict belt); the erodibility distribution by setting.
   - No height change. Pins unchanged.
   - **Carried from 02.6 (DEC-P25-13, user 2026-12-04):** nearly all collisions creep at the frozen residual, about 1-4 mm/yr, at the present. Report the uplift rates belts get from that, and whether any belt reaches the active class. If none do, propose a residual that starts higher for young collisions and fades with time in contact (DEC-P25-10's residual is not reopened inside 02.6).
2. **Coarse erosion preview.**
   - Implicit O(n) stream power (Braun and Willett 2013, the solver the Phase 3 sources already recommend), on about a 3.2 km grid (about 2.4 M cells at the default width).
   - Deterministic: fixed receiver tie-breaks, `libm`, output independent of thread count (`par.rs`).
   - Reads U and K, plus epochs if 7.4 Q6 is accepted. It only has to rank uplift maps correctly; lakes, sediment and channel width stay in Phase 3.
   - A diagnostic, not part of creation. It writes a preview height field and a render that every later flyover shows beside the uneroded world.
   - It is the first piece of Phase 3's solver, not throwaway code.
   - **Relief limit from the start (user requirement, 2026-12-02; amended by DEC-P25-09).**
     - The limit is stated as **local relief per 10 km window, starting at 1,500 m real** (the findings' cap, section 2).
     - On the grid it is enforced as the equivalent cell-to-cell angle: about 10° at 3.2 km (about 560 m per step). The angle is derived from the 10 km relief and the grid spacing, so it scales when the spacing changes.
     - A 30-35° hillslope angle is not used: between 3.2 km cells it allows about 1,850 m per step and would never bind.
     - Without the limit, n = 1 with rates of 5-5,000 m/Myr gives needles where U/K is high and flats elsewhere. With it, surplus uplift past the cap becomes erosion rate, not height.
     - The report states the share of land at the limit by setting, and the measured 10 km relief, to confirm that the limit binds where it should.
   - Height and rate combine under 7.5, so height is never counted twice.
3. **Erodibility audit and classes by setting.**
   - Audit how the existing layer is assigned (today's range is 0.1-10).
   - Set classes:
     - hard: cratons and collision cores;
     - mixed: arcs;
     - alternating hard and soft along the grain: folded sedimentary belts;
     - soft: basin fill, rift fill and young sediment;
     - weakened: sutures and fault zones.
   - Report the class shares, and check that the preview's relief contrast follows U/K.
4. **Then the belt work** (the thin-sheet scope in section 3):
   - belt body height from thickening (isostasy), so summits stand on a high, wide body;
   - a cap on local relief above the body;
   - plateaus and rifts from the sheet's strain;
   - **rift shoulders** (an asymmetric flank profile, strong while the rift is young), since rifts are already in this phase's scope; they move to 02.8 only if they don't fit.
   - The 02.4 open rows (uplift rate, slab basins, slow-plate swell width) are re-measured here on moving plates, now with the rate kept (plan 1).

### 7.3 Phase 02.8 additions
- **Interiors (DEC-P25-22, 2026-12-06):** a background rate alone cannot give rough interiors (cratons settle near 180 m per 10 km on hard rock even at 100 Myr). No higher blanket rate: roughness comes from localized uplift from the intraplate findings (domes over plumes with life cycles, rift inversion, reactivated old belts). Plain and gentle hill country is the normal state of cratons.
- **A background uplift rate on all land.** Never zero above sea level: 5-30 m/Myr on cratons, platforms and old rifted margins.
- **Relict-belt residual uplift with age.**
  - Every belt records when convergence stopped and carries a decaying residual rate (the root's rebound) and resistant rock bands, so Appalachian-type ranges survive.
  - `uplift.rs` already decays the rate with orogeny age to an old-orogen floor. This item audits that floor against the moderate class and gives each belt its age.
- **Rift shoulders**, if they don't fit 02.7: a few hundred metres persisting on old margins. *02.7 built the young part (`rifts.shoulders`, on by default under `--preset breathe`, DEC-P25-27); the old-margin part moves here: the history keeps no record of rifted margins once the rift has become ocean. Route: a passive coast is continent beside ocean with no trench, and the ocean's age at the coast dates the breakup.*
- **Carried from the 02.7 close-out (DEC-P25-27, `02.7-CLOSEOUT.md`):** the land-height baseline (median land height, land below 500 m and 1,000 m, land above 3 km on the flyover seeds); over-tall plateaus on about a quarter of worlds (watched here, tuned after the POC); the mantle uplift rate (3-16 against 50-150 m/Myr) and the missing slab-driven high (the user decides whether to restate the rate target).
- **Record rift stretching in the history (DEC-P25-26):** the history records almost no stretching on rift land (beta 1.00 at the median, 1.02-1.06 at p90), so plan 7's `rifts.floor = stretch` sinking is mostly the thin sheet's spread crust taken back, not recorded extension. Planned beside rift inversion.
- Alongside the items already planned there: rift inversion, reactivated belts, domes with life cycles (intraplate findings), along-belt variation, fold grain, foothills and passes.

### 7.4 The eight open questions: recommendations (all accepted by the user 2026-12-02)

| # | Question | Recommendation | Why |
|---|---|---|---|
| 1 | Preview as the opening of 02.7, or its own phase? | **Opening of 02.7** (plan 2) | It exists to judge the belt work, and it needs moving plates (02.6) and the kept rate (plan 1). A separate phase adds a gate and a flyover and gains nothing. |
| 2 | n = 1 or nonlinear? | **n = 1 for the preview. n stays a parameter of the solver, and Phase 3 picks it by flyover.** | Relief is then linear in U/K, so a setting's contrast shows directly and the ranking is easy to read. The implicit solver can take n ≠ 1 later (Newton per node). The global n ≈ 2.4 is a field fit, not a look target. If Phase 3 goes nonlinear, class contrasts need widening, and the preview would show it. |
| 3 | Rate classes and units | **Adopt the three decades as starting values:** background 5-30, moderate 50-300, active 1,000-5,000 m/Myr. **Store m/Myr as f32**, the unit `uplift.rs` already uses. | It keeps the existing field and its consumers. Only the ratio U/K and the timing matter, so Earth-like absolute values cost nothing and keep the sources comparable. The classes are reviewed after the first preview flyover. |
| 4 | Erodibility range; fault-zone weakening now? | **Keep the existing 0.1-10 range** (already 100-fold, wider than the 1-30 the findings call enough). Spend the work on class assignment. **Yes to fault and suture weakening now**, as a bounded multiplier (about 2-3 times softer) in plan 3. | The history already knows sutures and fault zones, so it's cheap. It is what puts valleys along sutures, and it matters most while the preview judges the belts. |
| 5 | Where does the relief cap live? | **Both, on purpose, in two stages.** Until Phase 3 the game shows tectonic heights directly, so 02.7 caps local relief above the belt body in the tectonic height rule. The preview and Phase 3 use threshold slopes. When Phase 3 erosion runs, the tectonic cap retires and threshold slopes take over. | Without a tectonic cap, 02.7 belts still show spikes in the game. Without threshold slopes, erosion can't reproduce saturation. The preview flyover checks that both give similar relief. The cap's game-scale value is a vertical-mapping decision (findings section 2). |
| 6 | One uplift map or epochs? | **Epochs: 3-5 per world, from the tectonic history's deformation age.** Put them in the data format in plan 1 even if 02.7 fills only the active epoch. | Timing is one of the main look levers: rising fronts against rounded old ridges, canyons cut back into late plateaus. Epochs rule out the analytical solver, which the implicit choice already does. Fixing the format first avoids a world-key and format change later. |
| 7 | Preview grid and time budget | **3.2 km grid (about 2.4 M cells). At most 2 minutes per world on 4 workers, about 10 % of the 12-20 min creation target (DEC-P25-03).** Diagnostic only, never in creation. | The published fast-solver timings are 8-34 s for 1-4 M cells (Python with numba). A Rust implicit solver with routing should fit in 2 minutes for a few epochs and a few hundred steps. If it doesn't, the first plan reports it and drops to a 6.4 km grid rather than growing the budget. |
| 8 | Still unread | **A short reading task inside 02.7 plan 2, not a blocker:** Braun and Willett's own timings (needed to confirm the budget); Schott 2023's body and its MIT code, for the fast drainage-area approximation that could speed routing; a source for arc and plateau-interior rates before plan 3 fixes those classes. | None of them changes the order or the solver choice. The arc and plateau rates only refine class values. |

### 7.5 Decision: how heights and rates combine without counting height twice (DEC-P25-09, accepted by the user 2026-12-02 with amendments)

**The risk.** The tectonic height already contains past uplift: the body comes from thickening, and the folds from `fold_relief`. Adding U times the whole history on top would count that uplift twice. Applying U for an open-ended time would let the rate, not the tectonics, set the body height.

**Proposed rule:**
1. **The tectonic height owns the body (long wavelengths).** The preview starts from the tectonic height: body from thickening, plus the capped local relief and `fold_relief`, as the relief stage writes them today.
2. **The rate owns relief (short wavelengths), over one fixed interval.**
   - The preview applies rock uplift U and erosion together over a stated interval **T = 10 Myr ending at the present** (`preview.interval_myr`, default 10).
   - After the run, the preview's height smoothed over about 40 km is pinned back to the tectonic height smoothed the same way. The body never gains or loses anything from the rate.
   - Short wavelengths keep what U/K and the threshold slope carved.
   - The report states the size of that correction, as the median and p90 per setting. A large correction means T or the class rates are off.
   - **In the preview the pin-back is a post-step.** The report states how many pits (closed depressions) and reversed river reaches (receivers that end up higher than their donors) it creates, as counts and as a share of channel cells. A post-step can break drainage, and these numbers show how much it did.
3. **This stays true in Phase 3.** Full erosion uses the same split, with rebound added in the loop. **In Phase 3 the correction is applied inside the erosion loop as an adjustment to the uplift rate**, not as a post-step, so drainage stays valid at every step. This matches the existing rule in `uplift.rs` ("Phase 3 must apply only the rate") and the Phase 3 sources ("apply present-day rock uplift over an explicit modelled interval").

**Interiors are bounded.** Interior relief is bounded by the background rate times T: 5-30 m/Myr over 10 Myr gives 50-300 m. If interiors read flat at the first preview flyover, the two levers are the background rate class and T, in that order (raising T costs time on every world). Changing them is a flyover decision, not a silent retune.

**Why 10 Myr:**
- **Long enough for both looks.** Active belts (1,000-5,000 m/Myr) reach threshold, steady-state relief well inside it, so their look is set by U/K and θc, not by T. A belt that stopped converging 5 Myr ago still shows as transient, with a rounded upper part over steep lower reaches.
- **Short enough that the history still matters.** Background land (5-30 m/Myr) moves only 50-300 m, so cratons and platforms keep their tectonic shape. A dead belt is not worn flat inside the window: plain stream power takes 1-10 Myr, and the residual rate and hard bands slow that.
- **It matches the history's timing.** It equals one `motion_windows` window, so the last window's convergence and the preview interval describe the same time.
- **K is set to match T.** The base erodibility is set so the median active-belt basin reaches steady state in about half of T (5 Myr). The report gives the share of active land at steady state. Changing T means re-checking that.

**How it interacts with the epochs (Q6):**
- An epoch is a rate with a start and an end, from the history's deformation ages. The data format keeps every epoch of the history.
- The preview uses only the part of each epoch that overlaps the last 10 Myr. That gives at most 3-5 slices inside T, with boundaries at each cell's own convergence start or stop ages, which are continuous, not 10 Myr steps.
- Older epochs act on the preview only through what they left behind:
  - the tectonic height (body and capped relief);
  - the erodibility classes and fabric;
  - for relict belts, a residual rate inside T (02.8).
  They are not replayed. Replaying them would count their uplift twice, because the tectonic height already holds it.
- If Phase 3 later wants longer transient looks, such as a late plateau with canyons cut back far from its edges, T can grow. The re-anchoring of the body (rule 2) keeps that safe, at the cost of time.
