---
status: diagnosed
trigger: "Diagnose the 02.5 lithosphere spike's seed run: fragmented continental plate labels, continent below sea level in world.png, stalling 97 % and ~6,000 PCG per solve. Timebox 12:05-15:05 CST 2026-12-02. No engine redesign; diagnostic switches spike-only, defaults unchanged."
created: 2026-12-02T12:06:00-06:00
updated: 2026-12-02T13:58:00-06:00
---

## Current Focus

hypothesis: confirmed (see Resolution): fragments = per-cell contests (bug, pair_contests fixes); drowning = model GPE spreading (limit); stalling = slab length per cell reset at step 0 (bug, carry_slabs + coast_labels); passes = plate count / band area (limit)
test: done; awaiting p71-150myr (pieces every 10 Myr to 150 Myr) and p71-carry-20myr (carry alone)
expecting: table for 02.5-SPIKE.md "Seed run diagnosis"
next_action: run full.py on target/spike-02.5/diagnosis-seed/p71-150myr, fill section, append to 02.5-SPIKE.md, commit docs

## Symptoms

expected: plate outlines stay coherent; continent stays mostly land; plates move 20-100 mm/yr
actual: t150 labels salt-and-pepper inside continent; world.png almost all continental crust below sea level (world-t000 is one big land mass); stalled 23 % at 10 Myr, 77 % at 50, 97 % at 150 (71 plates); median 6,500 PCG per solve vs 1,100 for the two-plate contact test
errors: none (run completes)
reproduction: seed run, command in target/spike-02.5/gate-c/seed-1myr.log; outputs target/spike-02.5/gate-c/seed-1myr/seed/
started: first seed run (commits bd8092e, 6d25c4b)

## Eliminated

- hypothesis: fragments are inside the continent (as read from t150.png)
  evidence: final-mat.png and per-class pieces: land plates 208 pieces (51 plates), ocean plates 696 (20 plates); fragmented area = the remaining ocean
  timestamp: 12:12
- hypothesis: thickness bookkeeping / mass-balance error drowns the continent
  evidence: continental excess volume identical to 1e-7 at 150 Myr and exactly constant in every 1 Myr snapshot of p2/p8/p71 runs
  timestamp: 12:21
- hypothesis: jittering plates flip-flop whole-cell commits (remainder -0.5 after a commit) and churn gaps
  evidence: no reversals in 30 steps x 71 plates (snapshot shift detection) and 0 reversals in the trace
  timestamp: 12:39

## Evidence

- timestamp: 12:10
  checked: git log 6d25c4b vs seed-1myr.log
  found: seed-1myr ran with k_drag 4.0 (before calibration; its 8.88 mm/yr median is the calibration input). Current default k_drag 1.184 = Gate C's seed run (all-mac/seed, in progress at solve 113 at 12:12). A rerun of the seed-1myr command on HEAD needs --set lithosphere.k_drag=4.0.
  implication: diagnosis runs use current defaults (= Gate C seed); seed-1myr end state analysed as-is.
- timestamp: 12:12
  checked: final fields of seed-1myr (frag.py), final-mat.png render (material + label outlines)
  found: 71 plates, 904 wrapped 4-connected pieces (246 single-cell). Land-majority plates 51 -> 208 pieces; ocean plates 20 -> 696 pieces. The salt-and-pepper region is the remaining OCEAN (former ocean of t000), not the continent interior; t150.png colours both blue so it reads as continent.
  implication: Q1 is about ocean-plate labels.
- timestamp: 12:12
  checked: same fields, thickness and material
  found: continental cells 110,562 (75 % of domain; t0 ~55 %); continental thickness median 21.7 km (p10 18.5, p90 30.9); 99.1 % of continental cells below 33.35 km (sea level of elevation_m); only 971 cells above sea level. Sum of excess 1.047e9 km3 = ~81,150 cells x 35 km (consistent with 55 % land at 35 km: volume looks conserved). 27,115 ocean cells carry >1 km continental excess, ocean median thickness 13.3 km.
  implication: Q2 is real thinning by lateral spreading of the continent over the ocean, not the render.
- timestamp: 12:13
  checked: mod.rs World::solve, plates.rs label_motions/classify, transport.rs claim_cells/label_gaps/Claim::beats
  found: rigid = Oceanic && !band (continental cells are never rigid); a label without a rigid plate moves by the mean sheet velocity of its cells, Omega 0; claims: continental beats oceanic, younger ocean beats older, ties lower label; dest material = old material at the dest cell (flip by excess thresholds), claim material = source cell's material; every land/ocean margin is an active boundary (plates_at_the_margins makes land and ocean plates distinct labels), so every margin has 2-cell bands at 1/30.
- timestamp: 12:15
  checked: forces.rs Column (GPE)
  found: continent closed form relative to 35 km; ridge-age ocean sits 2.25e12 N/m below the reference continent. Continental Gamma equals ridge-age ocean's only at S ~ 12 km (2081 (S^2 - 35000^2) = -2.25e12).
  implication: every margin pushes the continent oceanward until it thins far below 33.35 km; spreading is the model's GPE balance.
- timestamp: 12:20
  checked: diagnostics added (spike-only, defaults unchanged): lithosphere.seed_plates, lithosphere.snapshot_myr, lithosphere.tidy_labels, --dump-snapshots. Scratch builds target/diag-build{,2}. p71-30myr reproduces Gate C seed solve for solve (pcg 4784, 4420, 3332).
- timestamp: 12:21
  checked: seed-1myr end state volume
  found: sum of continental excess 1.0471459e9 km3 at 150 Myr = t0 81,159 cells x 35 km exactly (rel diff 0.0); S/q median 0.62
  implication: no mass-balance error; the crust really thinned 38 %.
- timestamp: 12:22
  checked: p2-30myr (2 plates) series + first-step analysis
  found: pieces constant 37 (= t0: land islands and seas) over 30 Myr; PCG 1293 -> ~150 per solve (2 s); both plates stalled (best 0.3 mm/yr: one wrapped ocean plate is locked). Dry cells 81,159 -> 64,981 after the FIRST 1 Myr solve: coast cells dist 1 median S 24.9 km, dist 2 30.8 km (the 1/30 bands); 15,547 of 17,749 drowned cells are suture cells (strength 0.2 = 62.5 % of land, 50,737 cells); cratons 608 cells (0.75 %), none drowned; continental excess piles to 66 km on ocean cells at the rigid edge.
  implication: drowning begins as an immediate margin-band collapse plus suture stretching; only 4.7 % thinning drowns a 35 km column (sea level at 33.35 km).
- timestamp: 12:30
  checked: p8-30myr (8 plates)
  found: pieces 57 -> 23 (fall), PCG 1,000-2,400 (median 1,402), all 8 stalled (best median 3.3 mm/yr). By strength class at 30 Myr: sutures dry 11 % (median S 32.5 km), plain 85 % dry (34.8 km), cratons 100 % dry. Volume conserved exactly.
- timestamp: 12:30
  checked: seed-1myr stalling by class (final majority)
  found: 51 land plates: all 51 stalled at end (208 pieces); 20 ocean plates: 18 stalled (696 pieces). Median speed at solve 0 already 8.1 mm/yr; PCG per 10 Myr window 3,052 -> 5,012 (20-29) -> 6,200-7,000 plateau from 30-40 Myr.
  implication: fragmentation cannot explain the stalling of the 51 clean land plates.
- timestamp: 12:35
  checked: byte-identity of defaults (target/release/tethys = 6d25c4b code vs diag build): indenter (64, width 100000, 4 Myr, 20 Myr) and seed (96, 12 Myr)
  found: every output file identical.
- timestamp: 12:38
  checked: p71-30myr (71 plates, k_drag 1.184, 1 Myr dumps): series, joint, changes, bands, commits
  found: pieces 208 (t0; 93 single cells; land 159 = islands) -> 177 (1) -> 164 (2) -> 285 (10) -> 403 (20) -> 533 (30). Ocean-plate pieces 49 -> 211 -> 311 -> 411 (per plate median 2 -> 10 -> 15 -> 22, max 38); land-plate pieces 159 -> 74 -> 92 -> 122 (median per plate 2.5 -> 1). PCG vs pieces Pearson r = 0.91 over 30 solves. 5,000-6,300 cells change label per 1 Myr step. Ocean in weak bands 11,102 -> 20,921 cells; rigid cells 55,195 -> 25,473; rigid pieces 61 -> 347. Fragments (pieces <= 5 cells) are young ocean: median age 2 Myr at t3 (43 % <= 1 Myr), 4 Myr at t10, against 89 / 77 Myr for the rest of the ocean. Dry cells 81,159 -> 61,194 (1 Myr) -> 40,052 (2) -> 23,756 (10) -> 11,760 (30); volume exact. Stalled 4 % / 17 % / 37 % at 10/20/30 Myr; best median 14.8 mm/yr.
- timestamp: 12:39
  checked: per-plate shift detection between 1 Myr snapshots; trace (reversals) of p71-150myr steps 0-1
  found: no reversals (0 of 448 ocean commits; 4 of 772 land); plates move steadily, most commit every step.
  implication: ELIMINATES the jitter / flip-flop commit hypothesis.
- timestamp: 12:39
  checked: trace step 0 and 1 of p71-150myr
  found: step 0: changed 6,263 (gap 1,316, sole claim 2,838, continental over ocean 1,468, younger ocean 479, continent tie 162), gap cells 2,546, commits 55; step 1: changed 6,140 (gap 1,146, sole 3,608, cont>ocean 227, younger 590, continent tie 569), gaps 2,743, commits 62.
- timestamp: 12:38
  checked: committed diagnostics 87d1ad1 (tests 76 passed, clippy -D warnings and fmt clean, defaults byte-identical)

- timestamp: 12:52
  checked: coordinator note (all-mac/seed = calibrated run, k_drag 1.184; Gate C reading: spreads under own GPE, no crust under 15 km, cratons islands, ocean shrinks); all-mac/seed report and fields; material flips in p71-30myr
  found: all-mac/seed: 584 pieces (ocean plates 409 / 21; land 175 / 50), continental 112,920 cells, median 20.1 km, 1,110 dry cells, volume 1.0471459e9 km3 (exact), ocean band 19,630 of 34,536 ocean cells, 533 rigid pieces; PCG per 10 Myr window 3,505 -> 4,599 -> 6,587 -> 7,511 (30-39) then 6,100-7,500. Flips 0-30 Myr: continental -> ocean (S < 15 km) 3,974 cells, ocean -> continental (excess >= 20 km) 23,877 cells; so some crust does fall under 15 km (at the spreading fronts), most does not (median 25 km at 30 Myr). Cratons 100 % dry, ocean 66,297 -> 46,394 cells by 30 Myr. Drowned share of the start's land at 30 Myr: 2 plates 23 %, 8: 57 %, 32: 76 %, 71: 86 %.
  implication: the GPE spreading needs moving ocean plates; with one locked ocean plate it stops after the first-solve margin collapse.
- timestamp: 12:44
  checked: plate-count runs 2/8/32/71, 30 Myr (table.py)
  found: pieces 0/10/20/30 Myr: 37/37/37/37; 57/26/23/23; 121/163/209/224; 208/285/403/533. PCG solve 0: 1,293 / 2,382 / 3,743 / 4,784. Median PCG solves 1-9/10-19/20-29: 247/169/144; 1,413/1,598/1,201; 2,713/2,940/3,950; 3,276/4,574/6,483. Stalled 10/20/30 Myr: 100/100/100 %; 88/100/100 %; 12/53/56 %; 4/17/37 %. Best 10 Myr median speed 0.3 / 3.3 / 10.4 / 14.8 mm/yr. (2-3 runs at once: 9.5-12.7 ms per PCG iteration.)
  implication: PCG scales with plate count from the first solve; stalling is worse with fewer plates (not fragment-driven).
- timestamp: 12:53
  checked: all-mac/seed end-of-run force lines (45 rigid plates)
  found: median |GPE| 6.2e17 N, |slab pull| 2.0e15 N (ratio 0.005), |boundary| 6.0e17 N, |drag| 2.2e15 N; speeds per 10 Myr window median 14.8, 9.8, 6.4, 4.6, 3.2, then 1.4-3.2 mm/yr.
- timestamp: 13:07
  checked: tidy_labels run (71 plates, labels forced to one piece per step), first 30 solves vs baseline
  found: pieces 71 at every step; PCG means per 10 Myr 2,998 / 4,227 / 5,705 vs baseline 3,372 / 4,883 / 6,479 (10-15 % less); churn 5,184 -> 3,337 cells per step vs 5,707 -> 4,750.
  implication: label fragments are a minor part of the PCG growth; most of the doubling has another cause (rigid-ocean loss / band length / viscosity field — not isolated).
- timestamp: 12:55
  checked: pair_contests switch built (diag-build4), unit test passes; clippy/fmt clean; committed 506ab04 (77 tests, byte-identical defaults)
- timestamp: 13:13
  checked: tidy run solves 30-35 vs baseline
  found: tidy 6,551-7,397 vs baseline 6,861-7,649: no difference at the plateau
- timestamp: 13:16
  checked: band cells (offline replica of classify's 2-cell band) vs PCG, pooled over 2/8/32/71-plate runs at 3, 6, ..., 27 Myr (36 points)
  found: r = 0.972, PCG ~ 0.281 x band cells + 157. p2: bands 7,185 -> 728 cells (margin ocean cells turn continental, the label boundary no longer has ocean on either side), PCG 1,293 -> ~150; p8 ~3,670 cells, ~1,300 PCG; p32 9,935-14,354, 2,400-3,950; p71 11,268-21,471, 3,000-7,000.
  implication: the pass count is set by the area of 1/30 bands, i.e. the total length of active (ocean) plate boundaries; plate count sets it at t0, boundary roughening and fragments grow it.
- timestamp: 13:15
  checked: plate force lines at solve 0 (merge-check runs, 1 solve) vs 30 Myr and 150 Myr
  found: solve 0 (32-plate start, 10 rigid plates): median slab pull 4.0e18 N, GPE 9.8e17, drag 3.1e17; 8-plate: slab 1.6e18, GPE 5.2e17. At 30 Myr (71 plates): slab 7.7e15, GPE 6.8e17, drag 1.7e16; 150 Myr: slab 2.0e15, GPE 6.2e17, drag 2.2e15.
  implication: the plates start slab-driven (the ring) and lose ~99.8 % of the slab pull within 30 Myr.
- timestamp: 13:16
  checked: coast faces on a label boundary over time (p2, p71 1 Myr dumps); forces.rs trench_forces (subducted_m per cell, reset when the cell is not a downgoing trench cell); plates.rs:510 (active only if labels differ and one side ocean)
  found: t0 2,918 of 3,024 coast faces on a label boundary (the slab ring); after the first 1 Myr solve 928 (71 plates) / 155 (2 plates), 552 at 5 Myr, 303 at 10, 209 at 30. Step 0 turns 2,703 margin ocean cells continental (the collapse puts >= 20 km of excess on them) and they keep the ocean plate's label, so the coast moves inside the ocean plate and the land/ocean label boundary has continental crust on both sides: inactive, no band, no trench, no slab pull.
  implication: the slab ring is switched off by the first solve's margin collapse; a likely primary cause of the stalling (bug: labels do not follow the coast). Testing with coast_labels switch (diag-build5).
- timestamp: 13:29
  checked: coast_labels run (71 plates, 20 Myr; committed 90c4a8f, 78 tests, byte-identical defaults)
  found: coast faces on a label boundary 406 at 10 Myr, 267 at 20 (baseline 303, 263): the boundary still leaves the coast, now mostly because land-plate labels spread over ocean (coast inside a land-plate label 1,776 faces at 10 Myr, baseline 1,551; at 1 Myr baseline: 1,097 coast faces inside ocean-plate labels and 1,434 land/ocean label faces with continent on both sides). Speeds 15.4 / 9.3 mm/yr per 10 Myr window (baseline 14.8 / 9.8), stalled 4 % / 14 % (baseline 4 / 17 %), slab pull median 4.8e15 N at 20 Myr. PCG same as baseline (7,213 at 19). Pieces higher (490-560 by 8 Myr).
  implication (pair run below): -
- timestamp: 13:39
  checked: pair_contests run (71 plates, 20 Myr)
  found: pieces 208 -> 99 (10 Myr) -> 111 (20) vs baseline 285 / 403; ocean-plate pieces 49 -> 35 -> 43 vs 211 / 311; single cells 7 / 20 vs 109 / 162; band cells 11,904 / 12,256 vs 14,927 / 19,013; PCG means 3,158 / 4,372 vs 3,372 / 4,883 (17-19: 5,026-5,329 vs 5,446-5,717); stalled 4 / 18 % (baseline 4 / 17); speeds 14.9 / 9.7 (14.8 / 9.8); slab pull median 2.4e15 N at 20 Myr.
  implication: CONFIRMS per-cell contests as the fragmentation cause (fix works); fragments/bands are not what doubles the PCG within a run, and do not drive stalling.
- timestamp: 13:42
  checked: slab trace of the base run (trace_labels, solves 0-10; p71-slabtrace-stopped.log); ring downgoing cells vs t1 material
  found: solve 0: 2,918 trench faces, 1,970 cells with 400 km slab, total slab pull 9.7e19 N; solve 1: 1,604 faces, mean slab 21 km (max 441), 3.6e18 N; solves 2-10: 1,450-1,570 faces, mean 20-34 km, 3.7-5.9e18 N. 1,830 of the ring's 1,970 downgoing cells (93 %) are continental after step 0. forces.rs trench_forces l.369-379 (6d25c4b): subducted_m reset to 0 when the cell is not a downgoing cell.
  implication: ROOT CAUSE of the stalling (main part): slab length is per cell and is discarded when the trench moves; the margin collapse moves the whole ring at step 0.
- timestamp: 13:55
  checked: carry_slabs + coast_labels run (20 Myr; d7cde73)
  found: total slab pull 4.4e19 (solve 1), 3.0e19 (5), 4.6e19 (10), 6.0e19 N (19); mean slab 214 / 179 / 270 / 606 km. Median speed per window 16.1 / 12.8 mm/yr (p90 27.0 / 34.2) vs baseline 14.8 / 9.8 (26.2 / 22.6); fastest best 59.4 vs 30.4; stalled 4 / 8 % vs 4 / 17 %; slowed 0 / 0; median plate slab pull at 20 Myr 2.1e17 N vs 2.4-7.7e15. PCG unchanged (5,799 at 19).
  implication: CONFIRMED: the lost slab pull is the main stall cause and a bookkeeping bug; plates still slow somewhat (continent collapse, untested).
- timestamp: 14:05
  checked: carry_slabs alone (20 Myr)
  found: total slab pull 3.1e19 (solve 1, mean slab 175 km), 1.9e19 (5), 4.0e19 (10), 6.5e19 N (19, mean 566 km); median speed 16.6 / 14.7 mm/yr (p90 27.5 / 38.4); fastest 64.4; stalled 6 % / 6 %; median plate slab pull at 20 Myr 1.3e17 N.
  implication: carry_slabs alone is the stall fix; coast_labels not needed.
- (coast run) implication: ELIMINATES "stranded margin boundary" as the main stall cause (relabelling accreted cells changes nothing measurable); the slab pull collapse has another cause. Next: slab trace (trench count, slab lengths per solve; forces.rs subducted_m per cell resets when the downgoing cell changes).

## Resolution

root_cause: (1) fragments: per-cell overlap contests in transport.rs (Claim::beats younger-ocean rule) with age-0 gap cells and pieces riding their parent's motion, no connectivity rule — bug; pair_contests fixes it (pieces 99/111 vs 285/403 at 10/20 Myr). (2) drowning: real GPE spreading of a rootless continental column (2.25e12 N/m above ridge ocean) through 0.2 sutures (62.5 % of land) and 1/30 margin bands, needing moving ocean plates; volume exact; sea level 33.35 km vs 35 km start — model limit. (3) stalling: slab ring's pull discarded at step 0 — trench slab length kept per cell (forces.rs trench_forces) and reset when the downgoing cell changes; step 0's margin collapse turns 93 % of the ring's downgoing cells continental — bug; carry_slabs alone keeps the pull (6.5e19 N at 19 Myr vs ~5e18; median speed 14.7 vs 9.8 mm/yr in 10-19 Myr; stalled 6 % vs 17 % at 20 Myr); coast_labels adds nothing. (4) passes: level set by plate count (band area, r 0.97 pooled); doubling within run survives both label fixes — solver/layout limit, cause of growth not isolated.
fix: none applied to defaults (diagnosis only); spike-only switches committed: 87d1ad1, 506ab04, 90c4a8f, d7cde73
verification: 20-41 Myr runs of each switch (see Evidence); defaults byte-identical after each commit; lithosphere tests 78 passed
files_changed: [tethys-cli/src/spike.rs, tethys-engine/src/stages/lithosphere/{mod,params,setups,transport,forces}.rs]
