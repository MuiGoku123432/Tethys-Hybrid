---
gsd_state_version: "1.0"
milestone: v1.0
current_phase: "02.7"
current_phase_name: "Thin-sheet belts, plateaus and rifts"
status: waiting_for_user
stopped_at: "02.7 plan 06 done (relief cap; DEC-P25-23/24): pinned clippy lints fixed and scripts/gate.sh enforces the 1.98.1 toolchain (full gate passed); stripe fixes (class edge blended on a continuous belt position, fold bands low-passed before the preview mean); relief.cap = on built (world-only, legacy default, hashed only when on): lowers 0.75 % of land, 92 % of it within 10 km of the sea; tectonic relief below the preview (collision p90 970 vs 1,412 m), agreement within 20 % not met; seeds 2 / 7104 stay 18.3 / 18.2 % above 3 km; 02.7-RELIEF.md; waiting for the user (flyover)"
last_updated: "2026-12-07T23:35:00.000Z"
last_activity: 2026-12-07
last_activity_desc: "02.7-06 (relief cap) and the DEC-P25-24 toolchain job: 12 pinned-clippy needless_range_loop lints (+1 hidden) fixed (6187b93); scripts/gate.sh runs every gate step on rust-toolchain.toml 1.98.1 and fails on any other rustc/cargo/clippy/rustfmt, CI builds through it (1407fbe); full gate passed twice (796 then 804 passed, pins, ENG-08 98/98 vs 8282fb2, 54 per-tile = 02.4 base); stripe fixes (3f02fd5): erodibility.core_blend_m 4,800 m (bilinear belt position of the same episode, smoothstep geometric blend; 0 = old step), preview.band_lowpass_km 1.6 (Gaussian on alternating bands log k before the 4x4 mean); seed 7302: big k jumps 8.51 -> 6.13 % of cell pairs, hatch gone, 38 km stripes and rivers unchanged, no key moved; relief.cap (2a47211, a55a1a6, 1472107): body = surface smoothed 40 km, floor = least local relief over the 10 km window, cap 1,500 m above the floor level with a 1,000 m knee (tanh), removed never moved, floor on 1.6 km grid as relief_cap_floor sidecar read by regions; fifteen worlds: lowered 0.35-1.68 % of land (median 0.75 %), 92 % of removed volume within ~10 km of sea (trims high coasts); collision 10 km p90 tectonic 718-1,115 / preview 1,284-1,484 (under 1,500 in both); tectonic/preview medians collision 0.38/0.68, all land 0.45/0.65 (not within 20 %, a cap only removes); active class 2.5-7.7 % of land (median 4.6), collision in contact active median 55 %, belts at 5,000 cap 0-3 a world (20 of 298); seeds 2 / 7104 18.3 / 18.2 % above 3 km (not in 5-15); cap = 300 blocks per 400 across; summits collision p99 y 726-939, max y 949-1,141; creation 593 / 619 s alone (cap 0.4-0.8 s). Before: 02.7-05 checks (DEC-P25-23): defaults under history.contact = proportional: belts.body = sheet, uplift_residual.collision = on (strength 0.25; seed 1 key 065cfc35852ae5be -> c20a9a6b27654754 = plan 5 sheet key; legacy and kinematic keys unchanged; pins pass, ENG-08 98/98 with 54 per-tile lines; pinned clippy 0.1.98 has 12 pre-existing needless_range_loop errors, also at 84e5b7f, deferred); residual through the broad pass: collision land in contact active 90.4 / 52.5 / 81.0 % on seeds 1 / 7104 / 7302 (preview-residual 93.8 / 52.5 / 83.4), 1 / 1 / 0 episodes at the cap; stripes (seed 7302, rows 680-880, cols 480-680): 11-12 cells (37 km), ridges on hard collision-core strips, trunk rivers in folded flank strips (87-88 % of channels in valleys), same under legacy and sheet, orientation follows the belt; artefacts: class strips stepped at the 4.8 km history cell, moire of 5 km fold bands at 3.2 km, one-cell D8 comb; fixes proposed, not built; audit on 1.98.1: every body belt line identical on nine worlds, land above 3 km identical, only kept-uplift lines move (binary predated 29a55d2); land: square +0.2 to +0.6 points (median +0.4), domain +0.34 to +0.64 (+0.46), largest landmass unchanged, continental crust unchanged: the sheet adds land; creation 580.8 / 601.6 / 587.9 s alone (history 394, cut 51, sheet 124, rest 23 s); Phase 3 at 800 m 4.2-34 min single-threaded, 400 m whole square 18 min-4.8 h. Before: 02.7-05 done: audit (nine worlds): belts in contact are walls of capped crust (p90 68 km, raw Airy peak 5.3 km, 84 km wide at half peak), smoothing and flexure keep 99-102 % of the peak, the stiff rule returns 30-39 % of consumed crust; mechanism: the plate-free thin sheet after the history (chosen over a simpler rule; coupling into the history out of scope); belts.body = sheet (4.8 km cells, 20 Myr, strength 0.25 x b_ref, ocean 10 x, coast faces held; legacy default, hashed only when on): body p50 4,104 -> 2,801 m, width 99 -> 135 km, rho(absorbed, width) 0.04 -> 0.19 (thickened 0.36, young 0.41), land above 3 km after erosion 15.4-25.4 -> 7.6-18.3 % (median 20.4 -> 12.2, six of nine in 5-15), post correction p90 4,087 -> 2,600 m, p50 406 -> 610 m, gates unchanged, creation 656-737 s clean; uplift_residual.collision (off by default, cap 5,000): 34 of 53 young episodes active; uplift_epochs layout 2 quantised and written only when asked (156 MiB against 469); pins pass with defaults (ENG-08 98/98, 54 per-tile), workspace 796 passed. Before: 02.7-04 done (DEC-P25-22 branch (c)): loop_rebound built (raises only by rho_c / rho_m = 0.848 of the step's net lowering smoothed over 40 km; net lowering because the kept uplift_rate is total rock uplift with rebound included, so a steady belt earns none); seeds 1 / 7104 post | loop | loop_rebound: reversed reaches on channels 23.0/20.1 | 5.9/5.6 | 4.7/4.3 %, pits made by the correction 2.2/2.3 | 1.4/1.6 | 0.6/0.7 %, smoothed p99 118/133 | 52/61 | 4,233/3,904 m, solver window 1,500 | 2,810/2,092 | 2,980/4,451 m, drowned 1.3/1.2 | 2.5/2.4 | 5.9/5.7 %; every bar fails, post stays default, nine-world run skipped, retest the loop after plans 5 and 7; 02.7-PINBACK.md and SUMMARY written. Before: 02.7-04 (stopped before Task 3): erodibility classes kept by the broad pass behind world-only erodibility.rule (default classes under proportional, legacy otherwise; legacy is today's field: seed 7106 legacy preview lines equal plan 3's; no key moves); suture and fault weakening soften from the host belt's flank (sutures 0.949 x 2.5 = 2.37, held to 1-3): sutures in the lowest third of local relief 31.0 -> 44.4 % (seed 1) and 23.3 -> 34.2 % (7104) against collision land about 20 %; in-loop pin-back built (erosion::run_corrected; preview.pin = post | loop, default left post; --preview-compare-pins): on seeds 1 and 7104 the loop cuts reversed reaches on channel cells from 23.0 / 20.1 % to 5.9 / 5.6 % but misses every bar (pits 1.9 / 2.1 %, smoothed p99 52 / 61 m, solver window 2,810 / 2,092 m from land pushed below sea), pumps relief (all land p50 227 -> 481 and 393 -> 748 m, at the limit 6 -> 26 % and 13 -> 39 %, rifts 0 -> 31-34 % with no uplift), drowns 2.4 % of land, and the relief limit takes back 38 / 47 % of the correction; relaxed (1-5 Myr), sea-level floor, one-shot rate and down-only variants each miss other bars; pins pass with defaults (ENG-08 98/98, 54 per-tile). Before: 02.7-03: checked numbers (Reiners 2003 verified 0.03-0.33 mm/yr erosion; Lal 2004 unverified; Garzione 2008 partly verified; none sets a class value); audit: legacy hard 0.5 / plain 1 / soft 2 / banded 0.7-1.3, cratons only 4x harder than rift floors, legacy disagrees with the class list on 8.3 % of land (collision 34 %: cores banded, no suture or fault weakening); world-only erodibility section (rule legacy default, bit for bit; classes hard 0.15, mixed 0.8, alternating 0.3-3, soft 4, sutures and faults x2.5 within 5 km; never hashed, no key moved); nine worlds with --preset breathe: quiet rock 47.8 -> 12.5 m/Myr p50 (real 5-50), pin-back correction 781 -> 399 m, relief follows U/K across settings under both rules (rho 1.00; cell level 0.58 / 0.57), collision and arc unchanged, sutures in valleys 19.8 -> 23.7 % (weakened against the hard core, harder than the flanks: change before adopting); longer interval (K held at 10 Myr value, active belts limited to their active time): craton relief 192 / 189 / 65 m at 10 / 30 / 100 Myr, quiet rock 12.5 / 14.8 / 6.0 m/Myr, belts unchanged; runs 12.4-41.2 s each within 120 s; pins pass with defaults. Before: 02.7-02: coarse erosion preview (erosion.rs: Braun-Willett implicit stream power, n = 1, pits routed over, relief limit 1,500 m per 10 km = 9.4 deg at 3.2 km; world::preview: 1,536-cell 3.2 km grid, rate clamped at 0, K 0.889 /Myr matched to T, 40 km pin-back post-step; report flag --preview-out [--preview-what-ifs]; no key moved); nine worlds: 12.7-14.2 s per run (budget 120 s, no 6.4 km drop); erosion carves only collision belts (57 % at the limit, 10 km relief 474 -> 1,009 m) and arcs (23 %, 410 -> 717 m), 96 % of active land at steady state; cratons and platforms (174 m) and rifts (197 m) flat after erosion; switches: background 12.25 m/Myr +19 m relief on cratons, relict floor 50 m/Myr +14 m on relict belts, together 56 % of land; pin-back correction median +781 m (p90 4.35 km), reversed reaches on 21 % of channel cells, pits 2.3 %, 1.7 % of land drowned; pins pass with defaults. Before: 02.7-01: `--preset breathe` sets the four 02.6 settings (same overrides and world key as spelled out; seed 2 matches the 02.6 close-out run line for line); uplift_rate, erodibility and fabric kept as the uplift_epochs world sidecar (5 epoch slots, active epoch filled; only off the legacy history; no key moved); uplift budget on nine worlds (1, 2, 2444543505858278042, 7101-7106): 47.5 % of land at rate 0, 73.5 % under 5 m/Myr, 4.1 % active; cratons and platforms (40 %) all 0, relict belts (22 %) median 17 m/Myr, rifts (22 %) subside, arcs median 121, collisions in contact (1.7 %) median 884 (46 % active); creep median 1.65 mm/yr not read by the rule, 11 of 85 belts active (3 of 20 young); young-collision residual 0.05 + 0.45 exp(-t/15 Myr) proposed as a computed column, not built; pins pass with defaults. Before: 02.6-11: coast cut (breakup ranking) is the default under the proportional history (cut section written before resolve, so the key moves; legacy and kinematic unchanged); not-fused line is a reported number with an outlier flag: water under 50 km filled first, outlier when the largest landmass >= 82 % and (necks > 42 pts or sea-gap median < 150 km), 52 of 54 verdicts (misses option (a) 7110, 7111); inland seas get the open-sea shelf and slope with the floor capped at 2,000 m (world-only seas section, default shelf under proportional): 13 inland seas on 8 worlds (43,000-242,000 km2, medians -4.3 to -5.6 km) now have shelves and a floor at 2 km (medians -150 to -1,350 m, 22-68 % at shelf depth), land in the square unchanged to 0.01 %; pins pass with defaults. Before: 02.6-10: not-fused line calibrated on the survey verdict (largest >= 50 % and necks > 38 points or gap < 50 km: 18 of 18; proposed 60/25/50 17 of 18); baseline already not fused on 11 of 12 fresh seeds (7101-7112) and 12 of 12 held out (7201-7212); options (a) pieces 0.5 10/12, (b) late centre at window 11/12 (hold-out 8/12), (c) neck centres 11/12, (d) cut ranked not fused first 12/12 (hold-out 12/12, land -3 to 4 points), (e) low necks drowned 12/12 (cosmetic); holes = trapped ocean basins kept at -5.5 km with no shelf, fix proposed not built; nothing made default. Before: 02.6-09: history.late_myr defaults to 15 under proportional; coast cut ranked breakup and sea gaps first with land 25-35 % a condition (cut.coast_rank, plan 08 ranking kept as land): gaps 221 / 107 km, largest 59 / 84 %, no in-range window broken up on any tuning seed; 18-seed fresh survey: crowded like seed 2 1 of 18, guard median 70 %, land 25 % reachable on 8; tuning seeds optimistic on the guard; cut not made default. Before: 02.6-08: motion bar over plates not in firm collision (met 100 % on every seed) with its guard (68 / 82 %, missed at the median); (D) at 15 Myr not adopted by the stated rule, history.late defaults to centres at 20 Myr under proportional; cut.rule (legacy, no_slice, coast, spread) on three seeds: only the coast-following border slices no continent; nothing made default"
state_head: 1472107
progress:
  total_phases: 17
  completed_phases: 5
  total_plans: 78
  completed_plans: 78
milestone_name: POC
---

# Project State

## Project Reference

See: .planning/PROJECT.md (updated 2026-11-21)

**Core value:** Geography first, terrain second: a seed becomes a whole continent whose landforms are consequences of simulated processes, and what the viewer inspects is exactly what Minecraft builds.
**Current focus:** Phase 02.7: plan 06 (relief cap) done: `relief.cap` built (legacy default), stripe fixes in, pinned toolchain enforced by `scripts/gate.sh`; the cap trims high coasts and little else on the sheet body, tectonic relief stays below the preview's, seeds 2 / 7104 stay at 18 % above 3 km (`02.7-RELIEF.md`); next: the user's flyover and decisions (keep the cap? land-only floor? block-scale value?), then plan 7. Before: plan 05 checks done (DEC-P25-23: sheet body and residual default under the proportional history; stripes are erodibility strips, not grid; audit holds on 1.98.1; the sheet adds land; creation 9.8 min, `.planning/CREATION-TIME.md`; `02.7-05-CHECKS.md`); next: the user reviews, then plan 6 (relief cap). Before: plan 05 complete (DEC-P25-21, 22): belt bodies from the plate-free thin sheet (`belts.body = sheet`, legacy default): the capped walls of the proportional contact rule spread into bodies of 2.8 km at the median in contact, 135 km wide, wider with absorbed convergence; land above 3 km after erosion falls to a median of 12.2 % (six of nine worlds in 5-15 %); young-collision residual and the smaller optional uplift sidecar built (02.7-BODY.md, fresh-seed contact sheet in `body/`); next: the user reviews (default the body? strength 0.25 or 0.2? residual on?), then plan 6 (relief cap). Before: Phase 02.7: plan 04 complete (DEC-P25-19 to 22): the erodibility classes are adopted in the broad pass with the suture fix (sutures in valleys 44 / 34 % against 31 / 23 %), and the pin-back can run in the loop (`loop`) or limited by Airy rebound (`loop_rebound`); both clear most reversed reaches but miss all four bars on seeds 1 and 7104, so `post` stays the default and the loop is retested after plans 5 and 7 (02.7-PINBACK.md); next: the user reviews, then plan 5 (body height). Before: plan 04 first stop: the in-loop pin-back fights the relief limit.

## Current Position

Phase: 02.7 (Thin-sheet belts) — plan 06 (relief cap) COMPLETE 2026-12-07; waiting for the user (flyover)
Plan 06 read-out: `.planning/phases/02.7-thin-sheet-belts/02.7-RELIEF.md` and `02.7-06-SUMMARY.md` (`tethys report --world --preset breathe --set relief.cap=on --preview-out DIR --preview-residual`; Part 1: pinned clippy lints fixed, `scripts/gate.sh` enforces rust-toolchain.toml, full gate passed (`02.7-05-CHECKS.md` addendum); stripe fixes: `erodibility.core_blend_m` 4,800 m, `preview.band_lowpass_km` 1.6, seed 7302 hatch gone, no key moved; cap: lowers 0.75 % of land, 92 % within 10 km of the sea; agreement within 20 % not met (tectonic smoother); active class median 4.6 % of land, belts at the 5,000 cap median 1; seeds 2 / 7104 18.3 / 18.2 %; cap 300 blocks per 400 across; commits 6187b93, 1407fbe, a99813c, 3f02fd5, 2a47211, a55a1a6, 1472107 and the docs commit; renders in `relief/`).

Phase: 02.7 (Thin-sheet belts) — plan 05 checks (DEC-P25-23) DONE 2026-12-07; waiting for the user before plan 6
Checks read-out: `.planning/phases/02.7-thin-sheet-belts/02.7-05-CHECKS.md` (defaults under the proportional history: `belts.body = sheet`, `uplift_residual.collision = on`, keys of proportional worlds move to the `belts.body=sheet` key, legacy and kinematic unchanged, all pins pass; residual through the broad pass matches `--preview-residual` per belt, collision land active 90.4 / 52.5 / 81.0 % on seeds 1 / 7104 / 7302; stripes on seed 7302 follow the rivers and the erodibility class strips (37 km), not the grid, same under both bodies, fixes proposed; audit numbers hold on 1.98.1; the sheet adds 0.2-0.6 points of land, does not drown; creation 9.7-10.0 min alone, ledger `.planning/CREATION-TIME.md`; renders in `body/checks/`; commits a3c24b3, 88a55c6 and the docs commit; deferred: pinned clippy 0.1.98 lints, `deferred-items.md`).

Phase: 02.7 (Thin-sheet belts) — plan 05 (belt body height) COMPLETE 2026-12-07; waiting for the user
Plan 05 read-out: `.planning/phases/02.7-thin-sheet-belts/02.7-BODY.md` and `02.7-05-SUMMARY.md` (`tethys report --world --preset breathe --set belts.body=sheet --body-out DIR --preview-out DIR --preview-residual`; audit cause: since 02.6 collision belts are walls of capped crust about 84 km wide, not smoothed away, with 30-39 % of consumed crust returned to the mantle; mechanism: the plate-free thin sheet after the history, GPE spreading on the 4.8 km cells for 20 Myr at strength 0.25, coast faces held, crust conserved to 1e-14; nine worlds before -> after: body in contact p50 4,104 -> 2,801 m, width 99 -> 135 km, rho(absorbed, width) 0.04 -> 0.19, land above 3 km after erosion median 20.4 -> 12.2 %, post correction p90 4,087 -> 2,600 m, gates unchanged, creation 656-737 s; residual: 34 of 53 young episodes active, 9 at the 5,000 cap; sidecar 156 MiB, written only when asked; commits b45dbbd, 16f083c, 73a2588, 29a55d2, 17e7cb1 and the docs commit; renders in `body/`).

Phase: 02.7 (Thin-sheet belts) — plan 04 (pin-back in the loop, classes adopted) COMPLETE 2026-12-06 (branch (c) of DEC-P25-22); waiting for the user
Plan 04 read-out: `.planning/phases/02.7-thin-sheet-belts/02.7-PINBACK.md` and `02.7-04-SUMMARY.md` (`tethys report --world --preset breathe --preview-out DIR --preview-compare-pins`; `preview.pin = post` (default) | `loop` | `loop_rebound`; seeds 1 / 7104 post | loop | loop_rebound: reversed reaches on channel cells 23.0/20.1 | 5.9/5.6 | 4.7/4.3 %, pits made by the correction 2.2/2.3 | 1.4/1.6 | 0.6/0.7 %, smoothed difference p99 118/133 | 52/61 | 4,233/3,904 m, largest window in the solver 1,500 | 2,810/2,092 | 2,980/4,451 m, at the limit 6/13 | 26/39 | 15/28 %, drowned 1.3/1.2 | 2.5/2.4 | 5.9/5.7 %; rebound share rho_c / rho_m 0.848 on net lowering (the kept rate already holds rebound); classes in the broad pass (default under proportional, no key moves), sutures 2.37 from the flank, suture valleys 31.0 -> 44.4 % and 23.3 -> 34.2 %; nine-world run skipped; commits 34ab2e8, 4f8939e, ebf1e80 and the docs commit; renders in `pinback/`).

Phase: 02.7 (Thin-sheet belts) — plan 03 (erodibility audit and classes) COMPLETE 2026-12-06; waiting for the user
Plan 03 read-out: `.planning/phases/02.7-thin-sheet-belts/02.7-ERODIBILITY.md` (`tethys report --world --preset breathe --preview-out DIR --set erodibility.rule=classes --preview-intervals 30,100`; classes hard 0.15, mixed 0.8, alternating 0.3-3 on the fold ridge by fabric, soft 4, sutures and fault zones x2.5 within 5 km; median of nine worlds, legacy -> classes: quiet rock 47.8 -> 12.5 m/Myr, pin-back correction 781 -> 399 m, 10 km relief all land 275 -> 314, collision 1,009 -> 1,012, arc 717 -> 746, relict 508 -> 570, craton 174 -> 192 m; U/K-relief rank correlation 1.00 / 1.00 across settings; sutures in the lowest third 19.8 -> 23.7 %; longer interval craton relief 192 / 189 / 65 m at 10 / 30 / 100 Myr; runs 12.4-41.2 s; renders in `erodibility/`; commits a6b8516, 1b93a4d, 814431f).

Phase: 02.7 (Thin-sheet belts) — plan 02 (coarse erosion preview) COMPLETE 2026-12-05; waiting for the user
Plan 02 read-out: `.planning/phases/02.7-thin-sheet-belts/02.7-PREVIEW.md` (`tethys report --world --preview-out DIR --preview-what-ifs`; implicit stream power on a 1,536 x 1,536 grid at 3.2 km, n 1, m 0.5, K 0.889 /Myr x erodibility, T 10 Myr in 50 steps, relief limit 9.4 deg / 530 m per step, pits routed over, 40 km pin-back; 12.7-14.2 s per run on 4 workers; median of nine worlds, switches off: at the relief limit collision 57 %, arc 23 %, relict 10 %, craton 0.5 %; 10 km relief p50 tectonic -> preview: collision 474 -> 1,009, arc 410 -> 717, relict 331 -> 508, rift 171 -> 197, craton 80 -> 174 m; erosion over T p50: craton 481 m, rift 817 m with no uplift; pin-back correction p50/p90 781/4,354 m, pits created 2.3 % and reversed reaches 21 % of channel cells, 1.7 % of land put at or below sea level; what-ifs: background +19 m relief on cratons (39.7 % of land touched), relict floor +14 m on relict belts (13.7 %), both 56.4 % of land; renders in `preview/`; commit e142b81).

Phase: 02.7 (Thin-sheet belts) — plan 01 (uplift report) COMPLETE 2026-12-05; waiting for the user
Plan 01 read-out: `.planning/phases/02.7-thin-sheet-belts/02.7-UPLIFT.md` (`--preset breathe`; `uplift_epochs` sidecar, 469 MiB per proportional world, no key moved; nine worlds: land at rate 0 median 47.5 % (worst 56.8 %), under 5 m/Myr 73.5 % (76.7 %), active 4.1 %; by setting p50: collision 884 (46 % active), arc 121, relict belt 17, rift -6, strike-slip 0, craton or platform 0; relief at n = 1 against an active belt: collision 0.39, arc 0.054, relict 0.008; creep median 1.65 mm/yr, 11 of 85 belts active by today's rule (3 of 20 young), belts median 75 km wide; young-collision residual proposed, not built; maps in `uplift/`).

Phase: 02.6 (Room to breathe) — plan 11 (close-out code) COMPLETE 2026-12-05; the orchestrator writes the 02.6 close-out
Plan 11 read-out: `.planning/phases/02.6-room-to-breathe/02.6-CLOSE-CODE.md` (`cut.rule = coast`, ranked breakup, default under `history.contact = proportional`; `fusing (playable square)` line: water under 50 km filled, outlier at largest >= 82 % and (necks > 42 points or gap median < 150 km), 52 of 54 verdicts, misses option (a) 7110 and 7111; world-only `seas` section: `seas.inland = shelf` (default under proportional) gives inland seas the open-sea shelf and 3-degree slope and caps their floor at `seas.inland_floor_m` = 2,000 m; 13 inland seas on 8 worlds (43,000-242,000 km2, medians -4.3 to -5.6 km) now have shelves and a floor at 2 km (medians -150 to -1,350 m, 22-68 % at shelf depth), land in the square unchanged to 0.01 %; sheet `close/inland_seas.png`).

Phase: 02.6 (Room to breathe) — plan 10 (not-fused measure, holes, fusing options) COMPLETE 2026-12-05; waiting for the user
Plan 10 read-out: `.planning/phases/02.6-room-to-breathe/02.6-FUSING.md` (fused = largest landmass >= 50 % and (necks > 38 points or sea-gap median < 50 km), 18 of 18 on the survey verdict; not fused out of 12 on 7101-7112: baseline 11, (a) `history.dispersal.pieces=0.5` 10, (b) `history.late_place=window` 11, (c) `history.late_place=necks` 11, (d) `cut.coast_rank=fused` 12, (e) `cut.drown_necks_m=500` 12; hold-out 7201-7212: baseline, (d), (e) 12, (b) 8; deep-blue holes are trapped ocean basins kept at about -5.5 km with no shelf by the inland-sea rule, fix proposed, not built; nothing made default).
Phase: 02.6 (Room to breathe) — plan 09 (late 15 Myr default, coast cut re-ranked, fresh-seed survey) COMPLETE 2026-12-04; waiting for the user
Plan 09 read-out: `.planning/phases/02.6-room-to-breathe/02.6-SURVEY.md` (`history.late_myr` 15 by default, seed 1 reproduces plan 08's (D) 15 Myr world; `cut.coast_rank = breakup` (default under `cut.rule = coast`) ranks land 25-35 % as a condition, >= 3 continents, then the rank sum of the largest share and the median smallest sea gap; three seeds: gap median 362 / 221 / 107 km, largest 59 / 57 / 84 %, land 20.4 / 28.4 / 25.9 %; no coast-cut window with >= 20 % land is broken up on any tuning seed; survey of 7001-7018: medians 6 continents, largest 56 %, gap 52 km, land 24.9 %, guard 70 %, motion bar met 18 / 18; crowded like seed 2 (largest >= 50 % and firm >= 75 %) 1 of 18; land 25-35 % reachable on 8 of 18; tuning seeds typical on consumption and land, optimistic on the guard (p11) and motion; cut not made default).
Phase: 02.6 (Room to breathe) — plan 08 (motion bar, (D) at 15 Myr, cut options) COMPLETE 2026-12-04; waiting for the user
Plan 08 read-out: `.planning/phases/02.6-room-to-breathe/02.6-CUT-OPTIONS.md` (motion bar now over plates not in a firm collision: 100 / 100 / 100 % met; guard, firm-collision share at the end, 68 / 82 / 59 %, missed at the median; (D) at 15 Myr failed the adoption rule (worst-seed bar 94 against 100, guard median 9 points better, not 10), so `history.late` defaults to `centres` at 20 Myr under the proportional rule; no window of any size slices no continent on any seed; `cut.rule` legacy / no_slice / coast / spread built, 15 worlds: only coast slices none (land 23-29 %, largest continent 39 / 56 / 84 %), no_slice and spread halve the slicing; no cut meets the room-to-breathe bars; recommendation: coast border, window ranking for the user; nothing made default).
Phase: 02.6 (Room to breathe) — plan 07 (late-history reorganisation options) COMPLETE 2026-12-04; waiting for the user
Plan 07 read-out: `.planning/phases/02.6-room-to-breathe/02.6-LATE-OPTIONS.md` (24 worlds: r0 none, r1 attractors, (A) poles, (B) mix, (C) slab_pull, (D) centres, (D)+(C), (D) at 30 Myr; motion 10-100 mm/yr median / worst: r1 21 / 21, r0 16 / 15, (D) 43 / 24, the rest 24-26 / 11-20; firm-collision stalls at the end (D) 47 / 71 %, r1 62 / 74 %; all three boundary kinds in every playable quarter on every run; (B), (C), (D)+(C) gather continents (largest playable 79-92 % on seed 2444); median crust 35.5-37.7 km everywhere, consumed medians 4.85-5.33 M km2 (r1 4.85); land above 3 km diagnostic only (DEC-P25-12); creation 426-457 s; nothing made default).
Plan 06 (weld step) COMPLETE 2026-12-04.
Plan 06 read-out: `.planning/phases/02.6-room-to-breathe/02.6-WELD.md` (terrane weld at 250,000 km2: consumed 4.78 / 5.26 / 4.85 M km2, land above 3 km 18.8 / 21.8 / 18.5 % of land, crust p50 35.9-37.2 km, travel tail 2-4 plates past 1,000 km, coast-belt microcontinent share 1-3 %; playable land 15-23 % (cut); motion 10-100 mm/yr 21-35 % missed; firm-collision stalls 44-49 % at 60 Myr, 51-74 % at the end; collision weld at 10 Myr re-welds starting pieces from early dispersal, 11-18 plates left, breakup fails on seed 1, 30 Myr round no better; mid-size islands not produced by the weld).
Read-out: `.planning/phases/02.6-room-to-breathe/02.6-LENGTH.md` (freeze test missed on both numbers on every seed: consumed 6.34 / 5.27 / 5.25 M km², land above 3 km 26.9 / 23.2 / 22.6 % of land; length 100 km: median travel after firm contact 61-84 km, 2-11 plates past 1,000 km; playable land 26.6-28.2 % met; median crust 36.9 km; stall bars worse (57 / 62 %); 94-100 % of stalls are firm collisions; coast belts mostly at sutures with both sides present, fully consumed pieces 0-10 %; stranded-terrane weld at first contact under 250,000 km² proposed, +0.9-3.1 points of land; remaining consumption is residual creep of stalled plates).
Plan 04 read-out:`.planning/phases/02.6-room-to-breathe/02.6-STIFF.md` (89-94 % of keep's consumption comes after 200 km of travel past first contact; the straight steps are the edge of keep's widened thickening inside one plate; stiff at 100 km and residual 0.05: land above 3 km 26-33 % of land (target 5-15), median crust 40 km (50 on seed 1), domain land 20-23 %, stall bars lost; belts at contacts visible but too wide and high).
Plan 03 read-out: `.planning/phases/02.6-room-to-breathe/02.6-DISPERSAL-OPTIONS.md` (recommended: `history.dispersal.budget = 0.5`, pile-up gone and both stall bars met at the median; runner-up landmass 0.50 + budget; overlap: keep recommended, cap halves the plateau but also the land; the double-thickening fix was 0.4 % of the volume).
Plan 02 read-out: `.planning/phases/02.6-room-to-breathe/02.6-FLYOVER-1.md` (bars before and after, far seam, stalls over time, thickening budget, creation time, renders, cut options on land above sea, proposed re-ranking: dispersal geometry next, then the cut with the attractors, then the overlap budget and land fraction). Plan 01 read-out: `02.6-BEFORE.md`.

Phase: 02.5 (Physical engine: lithosphere spike) — CLOSED, NO-GO 2026-12-02 (DEC-P25-04)
Plan: 1-7 complete; 08 partly run; 09 only the go/no-go
Previous: Phase 02.4 COMPLETE (5 of 5)
Status: Complete 2026-11-29 (approved: no worse than kinematic, architecture sound, three target rows open). Next: Phase 02.5 (not started)
U14 (more mountain ranges): plans 02.2-01 to 02.2-07 complete. 02.2-06 (Colorado platform plateaus, scaled lift to a 1.5-2 km target top, world key fix) and 02.2-07 (Altiplano: choice A, wedge widened 2.5 times via world_params, fold taper in wide retro-arc belts; world 8, broad 11, region 10) both had their flyovers approved on 2026-11-27. Next: Phase 02.2 close-out (verification)
Last activity: 2026-11-29 — Phase 02.4 flyover approved

Open behind this phase:
- Phase 02.1: U1–U20 done on `feat/terrain-quality-02.1` (unmerged, no PR); criterion 13 walk skipped by user 2026-11-24, deferred to finite-world terrain
- Phase 2: verification gaps_found; client-join check 3 still open

Work tracking note: Phases 02.1 and 02.2 are planned and executed with Compound Engineering (ce-brainstorm / ce-plan / ce-work), not GSD PLAN.md files. Their plan docs live in `docs/plans/`; surveys and records stay in `.planning/phases/`.

Progress: [███░░░░░░░] 33%

## Performance Metrics

**Velocity:**
- Total plans completed: 39
- Average duration: -
- Total execution time: 0.0 hours

**By Phase:**

| Phase | Plans | Total | Avg/Plan |
|-------|-------|-------|----------|
| 01 | 9 | - | - |
| 01.1 | 5 | - | - |
| 01.2 | 18 | - | - |
| 02.2 | 7 | - | - |

**Recent Trend:**
- Last 5 plans: -
- Trend: -

*Updated after each plan completion*
**Per-Plan Metrics:**

| Plan | Duration | Tasks | Files |
|------|----------|-------|-------|
| Phase 01 P01 | 7 min | 2 tasks | 14 files |
| Phase 01 P02 | 9 min | 3 tasks | 7 files |
| Phase 01 P03 | 5min | 2 tasks | 4 files |
| Phase 01 P04 | 6min | 2 tasks | 5 files |
| Phase 01 P05 | 9min | 3 tasks | 7 files |
| Phase 01 P06 | 8min | 2 tasks | 10 files |
| Phase 01 P07 | 15min | 2 tasks | 6 files |
| Phase 01 P08 | 7min | 2 tasks | 4 files |
| Phase 01 P09 | 13min | 2 tasks | 2 files |
| Phase 01.1 P01 | 7 min | 3 tasks | 13 files |
| Phase 01.1 P02 | 4 min | 2 tasks | 9 files |
| Phase 01.1 P03 | 10min | 3 tasks | 8 files |
| Phase 01.1 P04 | 10min | 3 tasks | 10 files |
| Phase 01.1 P05 | 5min | 2 tasks | 3 files |
| Phase 01.2 P01 | 27 min | 3 tasks | 12 files |
| Phase 01.2 P02 | 10min | 3 tasks | 7 files |
| Phase 01.2 P03 | 21min | 3 tasks | 5 files |
| Phase 01.2 P04 | multi-session | 2 tasks | 11 files |
| Phase 01.2 P05 | 37min | 3 tasks | 5 files |
| Phase 01.2 P06 | 66 min | 3 tasks | 8 files |
| Phase 01.2 P07 | 28min | 3 tasks | 3 files |
| Phase 01.2 P08 | 12min | 2 tasks | 5 files |
| Phase 01.2 P09 | 23min | 2 tasks | 5 files |
| Phase 01.2 P10 | 10min | 2 tasks | 8 files |
| Phase 01.2 P11 | 30min | 3 tasks | 6 files |
| Phase 01.2 P12 | 50min | 3 tasks | 3 files |
| Phase 01.2 P13 | 3min | 2 tasks | 3 files |
| Phase 01.2 P17 | 11 min | 3 tasks | 4 files |
| Phase 01.2 P14 | 40 min | 3 tasks | 5 files |
| Phase 01.2 P18 | multi-session | 3 tasks | 4 files |
| Phase 01.2 P15 | 16 min | 3 tasks | 6 files |
| Phase 01.2 P16 | 2 min | 2 tasks | 4 files |
| Phase 02 P01 | 25min | 2 tasks | 4 files |
| Phase 02 P02 | 20min | 3 tasks | 10 files |
| Phase 02 P03 | 25min | 2 tasks | 4 files |
| Phase 02 P04 | 15min | 2 tasks | 10 files |
| Phase 02 P05 | 25 min | 3 tasks | 7 files |
| Phase 02 P06 | 30min | 2 tasks | 10 files |
| Phase 02 P07 | ~40min | 3 tasks | 4 files |
| Phase 02 P08 | 40min | 2 tasks | 7 files |
| Phase 02 P09 | n/a | 3 tasks | 2 files |
| Phase 02.2 P01 | 72 min | 3 tasks | 4 files |
| Phase 02.2 P02 | 104 min | 3 tasks | 10 files |
| Phase 02.2 P03 | 85 min | 3 tasks | 4 files |
| Phase 02.2 P04 | 2h45m | 2 tasks | 6 files |
| Phase 02.2 P06 | about 3.5 h working (17 h wall clock) | 4 tasks | 12 files |
| Phase 02.2 P07 | 2.5h | 3 tasks | 5 files |
| Phase 02.3 P01 | 120 min | 2 tasks | 13 files |
| Phase 02.3 P02 | 50 min | 2 tasks | 9 files |
| Phase 02.3 P03 | 140 min | 2 tasks | 11 files |
| Phase 02.3 P04 | 48 min | 3 tasks | 15 files |
| Phase 02.3 P05 | 105 min | 3 tasks | 13 files |
| Phase 02.3 P06 | 40 min | 2 tasks | 9 files |
| Phase 02.4 P01 | 7h wall | 2 tasks | 22 files |
| Phase 02.4 P02 | 49 min | 2 tasks | 11 files |
| Phase 02.4 P03 | long | 2 tasks | 12 files |
| Phase 02.4 P04 | 2 h | 2 tasks | 11 files |
| Phase 02.5 P01 | 100min | 3 tasks | 6 files |
| Phase 02.5 P02 | 40 min | 2 tasks | 11 files |
| Phase 02.5 P03 | 45 min | 3 tasks | 13 files |
| Phase 02.5 P04 | 150m | 2 tasks | 7 files |
| Phase 02.5 P05 | 1h | 2 tasks | 8 files |
| Phase 02.5 P06 | 10h (5 default-width runs of 1.8 h side by side, three designs) | 2 tasks | 5 files |
| Phase 02.7 P01 | 1h40m (9 default-width worlds two at a time, two pin runs) | 4 tasks | 15 files |

## Accumulated Context

### Decisions

Full log with Decided/Assumed/Deferred/Rejected status is in PROJECT.md Key Decisions. Locked items shaping all work:

- [Init]: Endless ocean with finite closed continents; engine is Rust (library + CLI), Java mod is thin, JNI via `jni` crate, Sable-style 6-target packaging (DEC-01, DEC-03, DEC-A01, DEC-A02)
- [Init]: Rust builds block columns; viewer block zoom calls the same column function; all water explicit, no vanilla aquifers (DEC-06)
- [Init]: POC is the first real slice: built-for-real items from day one, no scene-specific code, no cherry-picked seed (DEC-05, DEC-A13, DEC-A14)
- [Init]: Speed check is measure-first (4k/8k/16k, no threshold); target set after Phase 3 (DEC-08)
- [Phase 01]: Default world params: metres_per_block 20.0, sea_level_m 0.0, size 4096..=16384 blocks, spacing 20480, jitter_frac 0.8
- [Phase 01]: WorldParams::validate caps spacing_blocks at 2^20 and rejects size_min > size_max (overflow and inverted-range guards)
- [Phase 01]: tethys generate --out defaults to tethys-cache; all cargo runs use ~/.cargo/bin/cargo on the 1.98.1 pin (rustup proxy link repaired)
- [Phase 01]: 01-02: Map files are TETHYSMF little-endian with u16-prefixed strings and absolute layer offsets; reader caps strings at 256 bytes, 64 inputs/layers, dims 1..=4096; MapFileError gained BadHeader
- [Phase 01]: 01-02: Stage cache key = blake3 over tethys-cache-v1, schema, stage name, code_version, world bytes, stage bytes, seed, k, input refs; files at {out}/{seed}/k{X}_{Z}/{stage}-{key16}.tmap; all stage params resolved and validated up front
- [Phase 01]: 01-02: CrustParams defaults unchanged from plan (shape_count 4, edge_margin_frac 0.12, land 250 m, rise 8000 m, shelf -150 m/4000 m, slope 3000 m, abyss -3500 m); 3x3 closure passed without tuning
- [Phase 01]: 01-02: A corrupt cached map file is an error (rerun with --no-cache), not a silent recompute
- [Phase 01]: check_determinism compares every order and fresh-process tree to order-0 by path set plus blake3; hash_tree rejects non-regular entries and non-UTF-8 names
- [Phase 01]: check-determinism prints differences before the final 'differences: N' line; work dir {out}/determinism-{seed} removed on success, kept on failure
- [Phase 01]: 01-04: plate-lite defaults kept untuned (4x4 plates, 3000 m peak, 6000 m half-width, 150 m noise); seeds 1, 2, 3 pass criterion 5 first time
- [Phase 01]: 01-04: relief noise lattice in f64 (floor/mul/add only) for precision at 16k blocks x 8 octaves; closing_rate clamped to [-4, 4]
- [Phase 01]: 01-05: Render core lives only in tethys-cli/src/render.rs (png + serde_json in the CLI crate; engine has no image/text deps); viewer must call find_layer/load_layer/resolve/render_layer/hillshade/legend/compose_with_legend/encode_png/sidecar
- [Phase 01]: 01-05: Legend strip is LEGEND_WIDTH = 240 px (not ~200) so 14-char layer names fit at text scale 2; text scale 2 when map height >= 1024
- [Phase 01]: 01-05: Hillshade always from relief/height (A7), AMBIENT 0.35, VERTICAL_EXAGGERATION 2.0, edge slopes divided by the real neighbour distance; render generates through relief unless --no-hillshade
- [Phase 01]: 01-05: Embedded tables converted with round-half-up(v x 255) on the source decimal text; categorical palette is a hand-picked 16-colour list (no third-party provenance)
- [Phase 01]: 01-06: tethys serve binds 127.0.0.1 only on a current-thread tokio runtime built with enable_all (axum accept backoff needs the time driver); Host allow-list returns 421, CSP/nosniff/Vary on every response
- [Phase 01]: 01-06: Viewer URLs are canonical (seed, k, stage, layer, then p.* sorted; encodeURIComponent with literal comma, mirrored in app.js); repeated query keys are 400; missing layer defaults to the stage's first output layer
- [Phase 01]: 01-06: Viewer engine/render work runs in spawn_blocking with generate() under one mutex; /map.png is the bare render_layer output (no legend) with hillshade on
- [Phase 01]: 01-07: /cell inspector HTML is rendered from the /cell JSON value, so fragment and JSON share one data path and order
- [Phase 01]: 01-07: Render keys cmap/min/max/log/hs appear in the canonical URL only when non-default; BadRange names min, a half range names the missing key
- [Phase 01]: 01-07: Legend (map-height image) is shown at native size below the inspector; changing stage or layer resets cmap/range/log, keeps hillshade
- [Phase 01]: Plate boundaries are exact Voronoi segments (crust v3); uplift v2 reads continuous convergent/divergent distance and blended-rate fields, so belts have no seams (land step <= 130 m); no defaults tuned, crust.rate_blend_m 4000
- [Phase 01]: 01-09: coast defaults tuned to coast_noise 2.5, coast_warp_frac 0.25, coast_wavelength_frac 0.15 after renders showed a squircle footprint at the planned values; FALLOFF_START kept at 0.7 (0.55 broke the closure land-fraction floor)
- [Phase 01]: 01-09: residual risk for UAT - at 4096 blocks the outline is still bounded by the rounded-square falloff on parts of W/E coasts; a real fix needs ellipse sizes scaled to r_safe or a tighter |fbm| bound (plan revision)
- [Phase 01 UAT]: Continent outline accepted as a working base (G-01-2 resolved by 01-08/01-09); plates and belts judged placeholders, so research-grounded rebuild inserted as Phase 01.2 before Phase 3 (DEC-P1-01)
- [Phase 01.1]: tethys-render: hillshade_for wraps the unreachable relief/height errors as EngineError::Stage, so their text gains the prefix 'stage relief: '
- [Phase 01.1]: serve keeps its local View (loaded layer); the shared view type is render::view::View inside ViewQuery { view, overrides }
- [Phase 01.1]: D-13: tethys serve / and /cell answer JSON with or without Accept (not 406); Vary is Accept; page_url key kept
- [Phase 01.1]: 01.1-03: Controls::view takes the last-regenerated seed/k so seed/k text applies only on Regenerate
- [Phase 01.1]: 01.1-03: keyboard stepping suppressed via egui Context::text_edit_focused (0.37 has no wants_keyboard_input)
- [Phase 01.1]: 01.1-04: parameter overrides apply only on Regenerate, like seed and k (App keeps the applied overrides_flat)
- [Phase 01.1]: 01.1-04: worker errors naming a parameter section or field go to the Parameters group (under the field, or at its top for a section)
- [Phase 01.1]: 01.1-04: controls panel moved to app/panel.rs (impl App) and the inspector to inspector.rs to keep app.rs readable
- [Phase 01.1]: DEC-A15 got an additive Phase 01.1 note (people: native viewer; agents: JSON from tethys serve) instead of reworded text
- [Phase 01.1]: README documents tethys-viewer flags as a table copied from --help so drift is checkable against the binary
- [Phase 01.1 UAT]: 10/10 passed; WR-01 (layer step after a failed Regenerate shows the parameter error, combos ahead of map) accepted for now; Nearest-in/Linear-out filtering (A2) and system fonts (A4) accepted; copied render command assumes `tethys` on PATH; trackpad pinch failure was a transient macOS fault (debug: .planning/debug/trackpad-pinch-zoom-not-working.md)
- [Phase 01.1 UAT]: user dislikes current terrain look -> Phase 01.2 scope
- [Phase 01.2]: tectonics.edge_band_m defaults to 16000 m while world.metres_per_block is 20; plan 04 must raise it to 40000 when 50 m/block becomes the default (0.2 x side check_spec limit)
- [Phase 01.2]: Oceanic crust within edge_band + 2.5 coarse cells is reported no younger than 120 Myr (output floor); plate memory keeps true ages
- [Phase 01.2]: History kinematics: one global per-step compression (about 0.02 at 16k), continent-fixed frame, wall clamp for continental plates; 16k tectonics costs about 0.5 s
- [Phase 01.2]: 01.2-02 Task 2 (open question 4): option-a for now - hillshade keeps fixed 2.0 vertical exaggeration everywhere (CLI, agent twin, viewer); D-18 vertical scale drives only the cross-section aspect. User may revisit.
- [Phase 01.2]: 01.2-02: D-18 vertical scale lives in tethys_render::profile::VERTICAL_M_PER_BLOCK_DEFAULT = 7.0 plus viewer field vertical_m_per_block (display only, never WorldParams/cache key, ENG-03)
- [Phase 01.2]: Plate-history episodes close after 10 Myr without contact and fronts under 3 cells are ignored (grid aliasing otherwise splits episodes and fills the 255-event log)
- [Phase 01.2]: One subduction polarity per plate pair: the open episode's, else a majority vote of front cells
- [Phase 01.2]: Rift halves move as one until breakup; a rift that misses breakup in its open half stays welded as a thin-crust scar and its seam is not an active boundary
- [Phase 01.2]: Collisions restore rifted crust toward continental_thickness_m and stamp orogeny code 1 only on crust above it
- [Phase 01.2]: D-23 amended (user decision 2026-11-19): fractal-ratio and straight-side coast tests retired (Phase 1 footprint-coast tests); coast roughness kept (cap 75 m, finest wavelength >= 4 cells), no fractal-ratio threshold asserted
- [Phase 01.2]: Coastal-step regression deferred to plan 01.2-06 (user decision 2026-11-19): coastal_steps_stay_below_1000_m is #[ignore] with measured ~1.1 km on 6/12 cases (Phase 1: 5.9 km); root cause tectonics thickening/ramps; plan 06 derives the D-09 limit and un-ignores it
- [Phase 01.2]: Crust type blended over a 4 km box (TYPE_BLEND_M) before isostasy so the nearest-upsampled crust_type staircase leaves no seam; uplift_per_closing bounded 0..=100
- [Phase 01.2]: Continental collisions brake instead of consuming crust (wall_scale counts landings on another weld group's continental crust); continental area is conserved
- [Phase 01.2]: A microcontinent docks as one block with its whole microplate, which disappears; island arcs dock within collision_zone_m outside the interior band
- [Phase 01.2]: accrete_thickness_m defaults to 15000 m because island arcs approach 20 km asymptotically
- [Phase 01.2]: Fold strike is the principal axis of the front around the nearest front cell, stored in the plate frame; fold_dir is upsampled by doubled angle only
- [Phase 01.2]: Strain goes with stamping memory and an opposite-sense episode releases the earlier record, so strain sign agrees with orogeny_type
- [Phase 01.2]: The microplate always heads for the reference continent so terranes dock
- [Phase 01.2]: Outline warp is checked on the initial layout's shape index; the planned 4x4-majority coast ratio rewards the staircase the code warp removes (seed 1: 1.1092 before, 1.1028 after)
- [Phase 01.2]: 01.2-06 option c (user, 2026-11-19): fix tectonics thick-crust-against-sea first, then flexure without ocean load, inside plan 06
- [Phase 01.2]: Tectonics margin collapse: continental excess zero within 2.5 coarse cells of oceanic or thinned crust, smoothstep ramp over margin_taper_m 30 km; collision ceiling tapers with zone weight (tectonics code_version 9)
- [Phase 01.2]: Flexural load is continental share x max(0, H - reference_thickness_m); ocean and normal crust stay Airy; crust.flow_length_m 100 km low-passes the flexural part (corrections -199..+592 m)
- [Phase 01.2]: Shelf and slope are a raise-only sediment profile at exact distance from land (shelf_depth_m -140, shelf_width_m 20 km, slope_deg 3), replacing the plan's shelf_floor_m band fill
- [Phase 01.2]: Proposed coastal-step report limit L = 400 m (S0 171.3 m, S_cap 174.9 m) for plan 08; at the cap, re-measured in plan 11
- [Phase 01.2]: Plan 07: fold-thrust trains drawn in 15-degree strike bins blended around fold_dir (projection on a varying axis shears ridges far from the origin); bands plunge out en echelon
- [Phase 01.2]: Plan 07: strike-slip bends use history kinematics, bend = closing / (|shear| tan 15 deg) summed over strike-slip cells within 20 km; the planned fold_dir-deviation classifier did not match the history's closing
- [Phase 01.2]: Plan 07: uplift zones are (setting, event) runs (orogens merged across events), one distance transform to zone edges; per-event half-width gives the medial coordinate for arcs, rifts, strike-slip
- [Phase 01.2]: Plan 07: erodibility precedence soft fills over craton hardness; orogen band factor 1 - band_contrast x (2 ridge - 1), crests hard
- [Phase 01.2]: 01.2-08: COAST_STEP_LIMIT_M = 400 m (plan-06 derived) lives in tethys_engine::report and is the single source for tests/continent.rs
- [Phase 01.2]: 01.2-08: tethys report generates criterion-5 variants under {out}/criterion5-{seed}/ and determinism trees under {out}/determinism-{seed}/, both removed on success; continent dirs hold only generate's files (D-22)
- [Phase 01.2]: 01.2-08: a belt's majority event id is the mode of tectonics/event_id over its 4-connected cells; --orders 0 skips determinism, 1 is rejected
- [Phase 01.2]: 01.2-09: erosion_preview grid_cap default stays 1024 (isolated 16k preview 1.3 s single-level, 1.5 s multigrid; under the 2 s rule)
- [Phase 01.2]: 01.2-09: preview rivers take base level at sea level; full-res land clamped to [sea, relief + max(uplift_rate,0) x time_myr]
- [Phase 01.2]: 01.2-09: preview defaults (K 2e-5, t 10 Myr) flatten low-uplift interiors; plan 11 survey tunes k_erod/time_myr
- [Phase 01.2]: 01.2-10: hillshade_source(stage) shades the erosion preview from its own preview_height (names from the engine stage); tethys render generates through the later of stage and source by PIPELINE position
- [Phase 01.2]: 01.2-10: layers with units exactly 'degrees (axial)' default to the hand-made Cmap::Cyclic over 0..180 when no cmap is given (OQ3 option a)
- [Phase 01.2]: Phase 01.2 plan 11: COAST_STEP_LIMIT_M stays 400 m from the 24-seed survey (S0 189 m, S_cap 189 m); confirm at UAT
- [Phase 01.2]: Phase 01.2 plan 11: criterion5 fails on 11 of 24 seeds (collision-free continents flat or arc-only); open issue for UAT with options in 01.2-SURVEY.md; no default changed, no seed swapped
- [Phase 01.2]: Phase 01.2 plan 11: k_erod 2e-5 and metres_per_block 50 unchanged; K sweep and 80 m/block comparison handed to UAT items 5 and 8; Driftworld not used (THIRD_PARTY unchanged)
- [Phase 01.2]: 01.2-12: History kinematics are speed-scaled (user choice): step factor taken at fixed top speed SPEED_LIMIT_MM_YR = 100 mm/yr, so applied displacement scales with speed_max_mm_yr; replaces plan-01 'one global per-step compression'. 4096 seed 2 still moves 0 range cells (collision ceiling saturation) - open, needs user decision.
- [Phase 01.2]: 01.2-13: criterion 5 fold-wavelength part counts cells with uplift_rate >= 200 m/Myr that change between fold_wavelength_m 5000 and 7000 (not the union belt mask; user gap decision 2026-11-19, SURVEY option 3); belts_traced keeps the union mask
- [Phase 01.2]: 01.2-17: Critical-taper widening (user follow-up decision 2026-11-19, bound A1) is in force on top of speed-scaled kinematics: thickening the tapered ceiling clips widens the open collision episode's half-width by mass balance, bounded by max(collision_zone_m, min(2 x collision_zone_m, SQRT_2 x side_m)); beyond the base zone only cells >= 5 km above base_m take collision memory; tectonics code_version 11. Seed 2 at 4096 criterion5 speed part 0 -> 120 cells.
- [Phase 01.2]: 01.2-14: Final Wilson cycle always rifts the reference plate (FINAL_RIFT_BREAKUP_HALVES (0.3, 0.6)); in the final close half every other continental plate heads straight at the reference continent at speed_max (no wobble, omega 0); all 29 tested histories end with a young collision; tectonics code_version 12.
- [Phase 01.2]: 01.2-14: Margin arcs grow toward ARC_THICKNESS_M = 65 km under the volcanic front with the goal tapered from continental_thickness_m at the band edge (SURVEY option 4); the untapered 65 km plateau spilled upsampled thick crust past its event memory (seed 9 criterion5).
- [Phase 01.2]: 01.2-14: rules::collision counts corner (8-neighbour) continental contact; a homing plate halted by wall_scale at a diagonal contact otherwise never collides (seed 3).
- [Phase 01.2]: 01.2-18: Merge fronts measured and dropped (no grouping rule fixes seeds 6/7: pile-up plates are their own weld roots, fronts never touch). Fold-direction override (user, 2026-11-20): seed 6 8920/11330 and seed 7 6077/9393 at tectonics code_version 12 are non-blocking for the 01.2-15 survey; seeds 1-5 and 8 keep their counts (verified); final acceptance pending the 01.2-15 visual check; WINDOWS entry 4 stays open.
- [Phase 01.2]: 01.2-15: WR-02 event-log saturation now fails belts_traced (History::reused_episodes > 0); outside the 2026-11-19 gap decisions, adds only a failure condition, tectonics output and code_version 12 unchanged, fold override baseline exact
- [Phase 01.2]: 01.2-16: criterion-5 gap closed in the records only after re-checking the 29 01.2-15 gap reports (no FAIL, seed 1 determinism PASS, seed 2 at 4096 speed move 18 cells); WINDOWS 1 and 2 fixed via gsd-tools; WINDOWS 4 (fold-direction override) stays open for the end-of-phase UAT (SURVEY item 10).
- [Phase 01.2]: Close-out UAT 2026-11-21 (session 3, engine d88f824, 13/13 passed): 2026-11-20 tectonic compression and rework accepted; COAST_STEP_LIMIT_M confirmed at 400 m; 50 m/block kept as an assumption to re-evaluate in Phase 2; k_erod 2e-5 kept (preview is temporary); WINDOWS entry 4 fixed. Details in 01.2-CONTEXT.md amendment 2026-11-21.
- [Phase 02]: 02-01: cell-centre block sampling is not exact at a cell value (u = i + 0.0625); tests restate the bilinear rule
- [Phase 02]: Java test framework: JUnit Jupiter 5.11.4 via junit-bom (test-only); lz4-java 1.8.0 test-only at Minecraft's version
- [Phase 02]: 02-03: EXPECTED_FILES=54 (9 generates x continent JSON + 5 stage tmap); macOS arm64 and Linux arm64 manifests byte-identical; CI image digest sha256:93ce27a8... is the multi-arch index digest
- [Phase 02]: 02-04: slf4j-api 2.0.9 added test-only at Minecraft's version; tethys-jni keeps exactly two direct deps (no log crate), payload-drop panics are leaked via mem::forget
- [Phase 02]: DEC-P2-01: continents simulated in-process on first need via pipeline::generate (through relief); native keeps only relief/height; <cacheDir>/world.pin (engine, schema, seed, resolved params) refuses a mismatch instead of re-simulating. One cache dir serves one seed.
- [Phase 02]: 02-06: level-type=tethys:tethys selects the mod world preset on a dedicated server unchanged (DedicatedServerProperties parses a ResourceLocation); no fallback needed
- [Phase 02]: 02-06: probe and checks accept a non-colliding block (air or snow layer) above the spawn in the finished world, since vanilla freeze_top_layer snows high peaks; strict air stays on getBaseColumn
- [Phase 02]: DEC-P2-02: natives cross-built by pinned Docker image (zig 0.16.0, cargo-zigbuild 0.24.1, cargo-xwin 0.23.1); D-04 fallback unused; CI natives + jni x6 green on first run
- [Phase 02]: DEC-P2-03: BIO-01 passes; BIO-02 uses the standard MultiNoise route with a Tethys Climate.Sampler (climate moves into the tethys:tethys noise router in Phase 4); Regions Unexplored 0.6.2 arrives via Lithostitched's biome injector, TerraBlender initialises the Tethys stem only with the overworld_regions tag
- [Phase 02]: DEC-P2-04: Phase 2 in-game review FAILED on terrain quality (shape, scale, old-vs-young ranges); biomes deferred to climate phase; DEC-P12-04 (50 m/block) deferred, still Assumed; terrain-quality phase(s) to be inserted before Phase 3
- [Phase 02.1]: Decisions DEC-P21-01 to DEC-P21-18 are recorded in PROJECT.md and the 02.1 plan (25 m per block at 16 blocks per 400 m cell; y 700 peak target dropped, DEC-P21-13; upper-plate regime from plate motion; finite-budget arc massifs; place-varying flexural stiffness; collision folds only in outer foothills; conserved wedge crust)
- [Phase 02.1]: 2026-11-24 (user): skip the U17–U20 walk; per-continent tiles look round and small, so rethink layout first. `feat/terrain-quality-02.1` stays unmerged; Phase 02.2 builds on it
- [Phase 02.2]: Finite world settled with the user 2026-11-24: one finite world per seed, width default 200k blocks (100k–400k configurable); tectonics on a wrapped domain; playable world ringed by ocean (in-game wrap after POC); one supercontinent cycle seeds the history; 800 m whole-world broad pass, 400 m regions refined in the background, nearest first
- [Phase 02.2]: Deferred until after the finite world (user wants both): world height to about y 2031; inland seas occasional, not on most big continents; islands and coasts refinement
- [Phase 02.2]: 02.2-01: range thresholds fixed for plans 02..04 (500/1000/1500/2000 m, 2,000 km2 floor, 100 km length, elongation 3, headline 1000 m); CLI world report test re-pointed to regions 6,1 and 6,2
- [Phase 02.2]: U14 iteration 1: relict orogens approved at the flyover; RELICT_CURL_RAD 0.015 per cell (0.15 spirals belts)
- [Phase 02.2]: Plan 02.2-05 (grid-artifact smoothing, from the user's flyover note) runs before 02.2-03 and 02.2-04
- [Phase 02.2]: Plan 02.2-03: rift shoulders approved at the plan constants (1,200 m crest, 40 km, 150 km fall); plateaus to be researched and planned after plan 04, more mountains deferred
- [Phase 02.2]: U14 iteration 3: world regime offset 10, neutral 5 (deltas -10, -5 on the world path); rule pick offset 0 tripped the 98,304 seam test by 0.9 m
- [Phase 02.2]: 02.2-06: plateau lift scaled to a 1.5-2 km target top over smooth land-only local ground; convergent band 180-280 km; world key hashes world_params
- [Phase 02.2]: 02.2-07: Altiplano choice A (shared crust ceiling kept), wedge widen factor 2.5 via world_params deltas (taper 1.1, cap 375 km), fold taper in world-only uplift_relief; world 8, broad 11, region 10; user approved the flyover
- [Phase 02.3]: OVERVIEW_MAX_SIDE and CHUNK_CELLS live in tethys-engine world::sample (re-exported from tethys-render::world); WorldLayout methods use them
- [Phase 02.3]: create keeps its signature: engine::prepare (override check and pin v2) on the JVM thread, OpenWorld::open on a 64 MiB-stack tethys-create thread
- [Phase 02.3]: OpenWorld::spawn (tracer rule) tries up to 16 nearest gentle-land cells; plan 05 replaces it with the continent census
- [Phase 02.3]: load_broad takes no BroadSpec argument; OpenWorld::open takes the log sink as &dyn Fn(&str) (not an Arc); reopen also rejects a history whose grid side differs from the world's coarse cells
- [Phase 02.3]: Saved finite worlds reopen from the history sidecar (world/history-<key16>.bin, layout version 1): 0.4 s at 98,304 blocks, 1.6 s at 196,608; the sidecar stays out of BroadFiles so ENG-08 and region keys do not move
- [Phase 02.3]: BuildControl::fail and OpenWorld::cancel_builder added: destroy cancels the builder before dropping the world (a blocked waiter holds an Arc, so Drop alone never cancels); BuilderState.queued counts regions not built yet
- [Phase 02.3]: Probe seed defaults to 2: seed 1 at the 98,304-block probe width spawns on a low coastal cell the spike climate sampler calls frozen_ocean; tethys.overrides writes the JSON double quote as %22 because run-config argument files swallow quotes
- [Phase 02.3]: Stage ids Reading 1, Tectonics 2, Cut 3, Broad 4, BroadFiles 5, HistoryFiles 6, Spawn 7; creation stages share one rising percent scale (history 0-90); the loading screen polls three JNI atomics and draws from a @Mod(dist = CLIENT) class
- [Phase 02.3]: The first-run hint is grey like the stage line; TethysProgress.snapshot makes no native call unless TethysWorld is inside its create
- [Phase 02.3]: Spawn rule: census_labelled over the playable broad land mask picks gentle continent cells (20-1500 m, 3x3 range <= 100 m) nearest the world centre, then a calm dry soil block (range <= 6 over +-8 blocks); islands are the fallback; thresholds only affect new worlds
- [Phase 02.3]: Open failures travel the vanilla start-failure path as IllegalStateException with tethys.error.old_save (TethysOldSaveException) or tethys.error.create_failed; full cause logged
- [Phase 02.3]: Probe seed default restored to 1: seed 1 now spawns on sparse_jungle land at 98,304 blocks and passes
- [Phase 02.3]: LOD reads never demand or wait: a region not Done is left to the broad pass and the exact flag is cleared (D-08)
- [Phase 02.3]: fillLodTile keeps the add-on patch signature in this repo; columnAt and fillChunk stay exact and may wait (D-07)
- [Phase 02.3]: DH re-requests (regenerateLeaf) a tile filled from the broad pass only when DH internals are present; DhInternals stays the only class naming them
- [Phase 02.4]: Physical rules are default; Kinematic reproduces the pre-phase engine bit for bit (pinned world bits, gate-seed histories, seed 1 broad heights)
- [Phase 02.4]: swell_at stays on in both modes; continental_swell_m is skipped when dynamic topography is present
- [Phase 02.4]: slab_density_scale default 0.15 kept: gate-seed extremes -576 to +141 m, land share unchanged to one decimal
- [Phase 02.4]: 02.4-02: R stays unclamped in factored form so zero gain and anchor reproduce the kinematic rule bit for bit; the 50 mm/yr cap bounds the reported trench velocity only
- [Phase 02.4]: 02.4-02: back-arc band inner edge shifts with each front cell's own arc distance; retro-arc wedge edge stays scalar
- [Phase 02.4]: 02.4-03: plumes emerge as strict upwelling maxima of a slab-only solve every 10 Myr; at the 98,304-block gate width the field is one mode (92 % of power at wavenumber 1), so each gate seed gets 1 plume, not 3-8 (MAN-02 count unmet; separation cannot fix it, high-passed maxima proposed)
- [Phase 02.4]: 02.4-03: plume head mass is flux x 4 sigma / plate speed with a 1 mm/yr floor, so a plume over a plate at rest peaks at +1,708 m on seed 1; flux cannot be lowered without breaking the 50 mm/yr unit band
- [Phase 02.4]: 02.4-03 follow-up (user 2026-11-29): plume pick reads a band-passed slab-only upwelling (modes above 1,600 km removed spectrally, 600 km Gaussian), needs positive raw upwelling; clearance and separation scale with the world side; MAN-02 met with 3, 5 and 3 plumes
- [Phase 02.4]: 02.4-03 follow-up (user 2026-11-29): plume head speed floored at 20 mm/yr, round and wider below it; 400-800 m swell target for plates faster than 30 mm/yr, up to 1,500 m (1.5x wider) for slower; seed 2 keeps one +371 m swell over a 59.7 mm/yr plate after the tuning round (flux 1,150, factor clamp 0.85-1.15)
- [Phase 02.4]: 02.4-03 follow-up 2 (user 2026-11-29): plume clearance 600 km and separation 1,800 km fixed in km at every width; plume count band scales with area (3-8 default, 1-2 at 98,304 blocks, min 1); plume head reads realised plate motion; fast-plate swell test tolerance 300 m; 78-87 % of plates are stalled at the present day on the gate seeds; subduction module reads nominal velocity (investigated, unchanged)
- [Phase 02.4]: 02.4-03 follow-up 3 (user 2026-11-29): slab deposits switch to realised closing (78-85 % of slab mass above 660 km was laid down by stalled plates); regime, dip and trench speed stay nominal in 02.4 (known limitation for 02.5/02.6); broad swell/basin lows now weak (dynamic topography minima -164/-322/-192 m), recorded not tuned; every gate seed has a surviving hotspot chain, none deferred
- [Phase 02.4]: 02.4-04: the uplift rate is a snapshot difference over about 20 Myr and measures 0.7-2.0 m/Myr (positive p99) on the gate seeds, far under the 50-150 target; snapshot_myr cannot reach it (any window 10-60 Myr gives p99 under 7), so no repair was applied
- [Phase 02.4]: 02.4-04: the hotspot track sink uses the nearest segment of the polyline after dropping volcanoes within 10 km of a younger one, so a plume over a plate at rest keeps its ground unsunk; sink capped at half the ground's height
- [Phase 02.4]: 02.4-04: Mantle::traction is a separate method over the tau kernel row (i k-hat, k=0 and axis Nyquist zeroed); rate, age, traction, tracks and sink are not in the history sidecar
- [Phase 02.5]: DEC-P25-01: 4 region workers by default, history gate bar 520 s, spike bar S = 507.8 s (user 2026-11-30)
- [Phase 02.5]: 02.5-02: the indenter is a conveyor of S0 sheet fed through the box wall, everything outside a 3,000 km box is a fixed zero-velocity frame (geometry assumed); preconditioner packs u + i v into one complex transform
- [Phase 02.5]: 02.5-03: budget grid 512 cells of 14.4 km with contrast cap 10 (P = 282 s against S = 507.8 s; 512 with cap 30 is 527 s); sheet and 384-cell mantle grid need a 4/3 resampling in plans 05 and 08
- [Phase 02.5]: 02.5-03: continental GPE body force -grad Gamma added to every sheet solve; spike timing is read by the CLI from SpikeEvent callbacks, the engine does no timing
- [Phase 02.5]: 02.5-04: plates are exact constraints in the sheet solve (reduced PCG, plate rows are the force balance); finite volume carries the crust excess over the oceanic base in plated runs
- [Phase 02.5]: 02.5-04: plate labels move by per-plate gathered displacement committed in whole cells; gaps take the nearest claimed cell's label; s_min_m 20 km above s_break_m 15 km
- [Phase 02.5]: Plan 02.5-05: compensation depth 300 km (not 150) so the 100 Myr thermal anomaly is inside the column; oceanic column cools including crust
- [Phase 02.5]: Plan 02.5-05: ridge push 4.0e12 N/m at 100 Myr; margin force of a continent on ocean is 2.25e12 N/m (ridge age) up to 6.3e12 (100 Myr), the plan's 1e12 bound is unreachable in its own model, flagged for plan 08
- [Phase 02.5]: Plan 02.5-05: slab length is the slab a cell swallowed in its episode (integral of closing), not closing x episode; trenches need relative motion from the last solve (first solve has none)
- [Phase 02.5]: 02.5-06: contact synthetic drive calibrated to ~50 mm/yr before contact (DRIVE_FACTOR 6.5 over the lone-plate drag force), because at 1 the plates crawl at 0.3 mm/yr against their own edge bands; plates 2,300 km, bounded fixed-force drive
- [Phase 02.5]: 02.5-06: contact test result at default width: plates speed up 1.6-2.6x at contact; small bar met in the wrong direction, large and scaling bars missed; LIT-05 left unchecked; go/no-go is the user's
- [Phase 02.5]: DEC-P25-02 (user 2026-12-01): plated solves clamp viscosity around a fixed reference (creep at 1e-15 /s, 2.75e27 Pa s), not the cells' geometric mean; the indenter keeps the mean
- [Phase 02.5]: Extension (user 2026-12-01): the spike is extended once, in gates with a stop after each: Gate A (today's solver: why the contact bars flip between 512 and 256, the contact test at 384 / cap 100 / 1 Myr with the ridge split, plan 07's landforms and Houseman-England at 384 / cap 100 / 1 Myr), Gate B (solver prototype), Gate C (last). After Gate C or any failed gate the answer is go or no-go, never another extension. The equal-age trench and capped drive are left open for 02.6 (unequal ocean ages, or a drive that does not fall when a plate subducts)
- [Phase 02.5]: Gate A PASS (2026-12-01): the 512/256 contact-bar flip is the calibrated drive's size, set by the 2-cell band width in km (controls: 1-cell bands at 256 behave like 512; the 512 drive at 256 removes the response); at 384 / cap 100 / 1 Myr with the ridge split the contact test meets all three bars (small 91/84 % raw, 91/91 % per drive), shapes hold, 1 Myr matches 0.5 Myr at 256; plan 07 at 384 / cap 100 / 1 Myr: belt, range and rift pass; 384 / cap 100 costs ~150 s per plated solve on today's solver (seed run ~6.3 h); Gate B not started
- [Phase 02.5]: DEC-P25-03 (user 2026-12-01): creation bar at most 60 min at the default width, ideally 12-20 min (worlds are pregenerated); Gate B kill line T_seed < 3,507.8 s (creation = 92.2 s + T_seed), ideal 627.8-1,107.8 s; per solve over 150 solves under 23.4 s, ideally 4.2-7.4 s; replaces the 508 s line for Gate B
- [Phase 02.5]: Gate B PASS (2026-12-02): multigrid + Anderson sheet solver (`lithosphere.solver = multigrid`, default stays fft, byte-identical) matches the default solver at 384 / cap 100 / 1 Myr (plate speeds within 6e-4, bars and belt lines identical, 1 vs 4 threads bit-identical); plated solve 150 s -> 8.8 s; measured creation 23.5 min at 1 Myr (T_seed 1,316 s), 12.6 min at 2 Myr (T_seed 663 s, bars and shapes hold at 2 Myr); Newton assessed, not built; 512 timing blocked by the session's permission check; Gate C not started
- [Phase 02.6]: 02.6-02: history.contact = legacy | proportional (world-only, keyed only when not legacy); proportional factor 1/(1 + 4c/A), room term A within 400 km added so the thickening can absorb the residual; overlap thickening within 100 km, balance tolerance 1 %; proportional is not the default
- [Phase 02.6]: 02.6-04: history.overlap = stiff (world-only): thickens within history.stiff_radius_km (100/200/400, default 200) up to the cap, returns the rest, spreads the returned volume as a virtual fill so thickness + fill = keep's thickness (the contact stiffens as under keep); history.stiff_residual (default 0.1, keep 0.2) sets the resistance under stiff only; tuned round 2 = residual 0.05, 100 km; not default
- [Phase 02.6]: 02.6-05: history.contact_measure = share | length (world-only, default share): length reads min(L / contact_scale_km, 1) x min(1, contact_drive_km2 / weld-group area), L = probe hits over their step displacement; defaults 300 km and 1,000,000 km2; tuned round 2 = 100 km; freeze test missed; not default
- [Phase 02.6]: 02.6-06: DEC-P25-10 frozen values are the defaults of the non-legacy sub-settings (stiff_residual 0.05, stiff_radius_km 100, contact_scale_km 100, drive 1,000,000; contact stays legacy); stall bars count stalls without a firm collision, firm-collision stalls reported with no ceiling, motion bar 10-100 mm/yr (20-100 beside); history.terrane_weld_km2 (welds a parted partner under the threshold onto the overriding plate at first firm contact via the accretion transfer, suture to 45 km) and history.collision_weld_myr (parted pair touching and stalled for the set time welds into one plate), both default off; collision weld not recommended (re-welds starting pieces)
- [Phase 02.6]: 02.6-07: history.terrane_weld_km2 defaults to 250,000 km2 (read only under proportional); history.late = attractors (legacy) | none | poles | mix | slab_pull | centres | poles_pull | centres_pull with history.late_myr (default 20): non-attractor values drop the attractor phase, dispersal and free drift run on, then every plate takes a motion drawn once at late_myr before the present; pair classes split at 30 degrees from the boundary line; active belt = plate and source plate still consuming in the last 10 Myr; recommended candidate (D) late centres at 20 Myr, not default
- [Phase 02.6]: 02.6-11: cut.rule = coast (coast_rank breakup) is the default under history.contact = proportional, written into the cut section before it is resolved (cut_rule::section_in_force) so the world key moves; the not-fused line is a reported number with an outlier flag (water under 50 km filled; largest >= 82 % and necks > 42 pts or gap median < 150 km; 52 of 54 verdicts); world-only seas section: seas.inland = shelf (default under proportional) gives inland seas the open-sea shelf and slope with the floor capped at seas.inland_floor_m = 2,000 m; legacy and kinematic worlds unchanged
- [Phase 02.6]: 02.6-03: under proportional the overlap thickening replaces the collision rule's nominal-rate thickening (it was 0.4 % of the volume); history.overlap = keep | cap and history.dispersal.{landmass, landmasses, budget, swirl_deg, sideways} are world-only options, legacy values bit for bit; none made default; recommended budget 0.5 with keep, user to decide
- [Phase 02.7]: 02.7-01: `--preset breathe` sets the four 02.6 settings; it sits under --params and --set (explicit fields win); same overrides and key as spelled out
- [Phase 02.7]: 02.7-01: uplift_rate, erodibility and fabric kept as the `uplift_epochs` world sidecar (5 epoch slots, active epoch = last 10 Myr filled), only off the legacy history and outside the broad sidecar list, so no key moves
- [Phase 02.7]: 02.7-04: erodibility.rule is applied by the broad pass to the kept uplift (uplift_epochs sidecar only, not hashed, no key moves); default classes under history.contact = proportional (erodibility::section_in_force), legacy elsewhere; the report reads the kept field (no legacy baseline or audit under classes)
- [Phase 02.7]: 02.7-04: weakened sutures and fault zones soften from the host belt's flank: sutures from the alternating flank's geometric centre (sqrt(0.3 x 3) = 0.949, x 2.5 = 2.37), fault zones from their own class; held to 1-3 and never harder than their class; weak_factor 1 = off
- [Phase 02.7]: 02.7-04: in-loop pin-back = the post-step's own correction (pin_back, 4 passes) added in full after each step's relief limit; built and selectable (preview.pin = loop) but the preview default stays post until the user picks a scheme
- [Phase 02.7]: 02.7-04: loop_rebound (DEC-P25-22) lowers freely and raises by at most rho_c / rho_m = 0.848 (stages::crust densities) of the step's net lowering, smoothed over the 40 km window; net lowering (erosion minus U dt) because the kept uplift_rate is a total rock-uplift rate calibrated on exhumation, rebound included, and the body holds none of it; smoothed because rebound is regional; both in-loop modes miss the bars, so post stays the default and the nine-world run is skipped
- [Phase 02.7]: 02.7-01: young-collision residual r(t) = 0.05 + 0.45 exp(-t/15 Myr) of nominal closing proposed as a computed column, not built (today's collision rate does not read closing; start to be set after belt widths)

### Pending Todos

None yet.

### Blockers/Concerns

- [Phase 2] TerraBlender / Regions Unexplored hooking a Tethys-fed `MultiNoiseBiomeSource` is unverified; spike BIO-01, keep explicit climate-to-biome mapping as fallback
- [Phase 2] Whether the column function reads map files or in-memory continent data at chunk time is undecided; record the choice in Phase 2
- [Phase 3] oxscape's erosion path records no lakes and has no coast mask; own code needed. Speed estimates are unmeasured (no (M) data)
- [Phase 5] At 8 blocks per cell, fjords, estuary channels and islets are only a few cells wide; chunk-time refinement needed
- [Phase 01.1] `renders/` (tethys render default output) is not in .gitignore
- [Phase 2] 50 m/block is an assumption (DEC-P12-04); re-evaluate by walking chunks. Re-judge old worn against young high ranges in game
- [Phase 3] Carried from the 01.2 UAT: interior swells are weak and no plateau was confirmed by eye; fold ridges in `uplift_rate` are a regular dashed stamp; real erosion strength (k_erod) is undecided
- [Phase 01.2] 27 code-review findings are open in 01.2-REVIEW-DISPOSITION.md (0 critical). WR-06 to WR-11 are untested paths at non-default parameters; WR-12 is the loosened tests accepted at UAT test 13. Lowering COAST_STEP_LIMIT_M below 400 m needs the roughness reserve and the trench bound in tests/continent.rs reworked first
- [Phase 02.7] Pin-back retest after plans 5 and 7 (DEC-P25-22): `loop` and `loop_rebound` miss all four bars because the tectonic body stands above what uplift and erosion hold on more than 90 % of land (post-step correction p50 355 / 606 m, p90 3.4 / 4.2 km on seeds 1 / 7104); rerun `--preview-compare-pins` on seeds 1 and 7104 once plan 5 (body height) and plan 7 (rift fill) shrink that correction
- New crates (oxscape, rayon, `libm`, blake3 and others) are candidates, not pre-approved; confirm at plan time per iterative-delivery
- Phase 2 in-game review failed (terrain looks wrong, scale wrong, old/young ranges blend); client-join check 3 (PKG-01 client half) not run - open until after terrain-quality phases
- [Phase 02.1] Criterion 13 (in-game walk) not passed: skipped by user decision, to be walked on finite-world terrain
- [Phase 02.2] Stop conditions from the plan: creation at 200k over 10 min or 16 GB after U12 measurement plus one tuning round; a 02.1 report check cannot stay green on the per-tile harness

### Roadmap Evolution

- 2026-12-07: User requested scheduling the Streams Reflowing integration spike. Added an opening Phase 02.8 interface/terrain feasibility test and a real-basin/confluence gate before Phase 3 detailed implementation planning. Outcomes must establish routing/channel ownership and Tethys viewer/block handoff; SR adoption remains undecided. Current Phase 02.7 work and phase numbering are unchanged. See ROADMAP.md and research/phase-3-erosion-sources.md. Runtime spike tests have not run.

- Phase 1.1 inserted after Phase 1: Native Rust desktop viewer (egui/eframe, user's recommendation) replacing the browser page as the human UI: stage/layer stepping, pan/zoom, heat-map controls, cell inspector, overrides, same render core; the axum JSON twin stays for agents (VWR-02). Runs after the Phase 1 continent gap closure. (URGENT)
- Phase 01.2 inserted after Phase 1: Tectonic Continent Base: research-grounded crust and uplift rebuild before Phase 3 erosion (from 01-UAT.md test 2 deferred follow-up) (URGENT)
- Phase 02.1 inserted after Phase 2: Terrain quality after the Phase 2 in-game review failed (DEC-P2-04): relief shape, horizontal scale (DEC-P12-04), old vs young ranges; also carries human check 3 (client join) once terrain passes (URGENT)
- Phase 02.2 inserted after Phase 02.1 (2026-11-24): Finite World, replacing per-continent tiles with one finite wrapped world per seed after the third 02.1 survey (planned in Compound Engineering)
- Phase 02.2.1 inserted after Phase 02.2: In-game world creation UI: Tethys world settings screen with live map preview and world creation told as a story (Portolan UI notes + FTF fork preset editor); maps deferred
- Phase 02.4 inserted after Phase 2: Mountain belts and Minecraft-scale relief: land too flat at block scale and uplift zones too narrow/short to survive Phase 3 erosion (measured 2026-11-28 during the 02.3 walk) (URGENT)
- Phases 02.4 to 02.8 re-scoped 2026-11-28 (user): the new engine section. The physical simulation route (the DEC-P12-01 fallback) replaces the earlier Phase 02.4 "Mountain belts and Minecraft-scale relief", whose goal, baseline and criteria move to Phase 02.7. 02.4 layered mantle and subduction, 02.5 lithosphere spike, 02.6 history swap, 02.7 belts, foothills and old ranges, 02.8 lithosphere with memory (optional). Four judging rules and the gameplay context are in ROADMAP Phase 02.4
- New engine section amended 2026-11-29 (user, at the 02.4 flyover): a fifth judging rule, "room to breathe", with spacing checks added to the Phase 02.6 gate; island arcs (V28.001) and mid-size islands (V28.009) promoted into Phase 02.7. Hotspot island polish, atolls, reefs and family V20 stay deferred

## Deferred Items

Items acknowledged and deferred at milestone close, most recent first:

| Category | Item | Status | Deferred At | Milestone |
|----------|------|--------|-------------|-----------|
| Tuning | Known high worlds: seeds 2 and 7104 at about 18 % of land above 3 km (band 5-15 %); sheet strength stays 0.25, 10 of 15 worlds in band accepted (DEC-P25-25) | Post-POC tuning | 2026-12-07 | v1.0 |
| Scope | Compatibility with F&F Terra pack, structures, LOD mods (DEC-D01) | Deferred | 2026-11-18 | v1.0 |
| Scope | Build height above y 1024 (DEC-D02) | Deferred | 2026-11-18 | v1.0 |
| Scope | FFM, Fabric, Tauri, MCP server (DEC-D03) | Deferred | 2026-11-18 | v1.0 |
| Scope | Landform families beyond POC, far-terrain, compat API (DEC-D04) | Deferred | 2026-11-18 | v1.0 |
| Scope | Background continent simulation trigger; open-ocean islands; real-dataset realism metrics | Deferred | 2026-11-18 | v1.0 |

## Session Continuity

Last session: 2026-12-07T03:05:00.000Z
Stopped at: Completed 02.7-04-PLAN.md (branch (c) of DEC-P25-22; waiting for the user)
Resume file: None
