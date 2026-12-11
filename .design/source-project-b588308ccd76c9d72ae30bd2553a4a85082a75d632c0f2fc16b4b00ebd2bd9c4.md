# World creation time ledger

What one world costs to create, stage by stage, against the budget, and what later phases are expected to
add. Later plans append rows to the tables below (one row per measured world, one per estimate); do not
rewrite earlier rows.

**Budget (DEC-P25-03):** hard ceiling 60 min at the default width, target 12-20 min (creation is a pregen
step). The 520 s history gate bar of the world tests is separate.

**How it is measured:** `TETHYS_STAGE_TIMES=1 tethys report --world --seed S --preset breathe --workers 4
--only 7,7 --only 8,8 --only 7,8 --only 8,7 --preview-out DIR --preview-residual --preview-drainage
--body-out DIR` (binary 88a55c6, pinned toolchain rustc 1.98.1). The `stage time:` lines (stderr) time the
world history, the cut, the broad pass and its sub-stages and the broad files; `creation:` is their sum as
the report clocks it; regions and the preview print their own times. Worlds are the default width (196,608
blocks playable, 1,536 history cells of 4.8 km, 6,144 broad cells of 800 m in the square).

## Measured worlds

Machine: Apple M2 Max, 12 cores, 32 GB, macOS. Creation runs on 12 threads (`--workers 4` splits the
threads only for the region builds, 4 workers x 3 threads); the preview solver is single-threaded by design.
**Nothing else ran:** the three worlds ran one after another with no other job of mine (no build, test or
world); `uptime` before each showed load averages falling from 2.8 to 1.5, the top processes being desktop
apps (WindowServer, coreaudiod, Creative Cloud) under 10 % CPU, and the Gortex daemon at 74 % CPU for a
moment before the third world (reindexing; logged in `target/02.7-checks/logs/ledger-load-*.txt`).

All times in seconds. Defaults since 02.7-05 checks: `belts.body = sheet`, `uplift_residual.collision = on`.

| date | plan | seed | world history | cut | broad: sheet body | broad: flexure | broad: sampling, crust, edifices | broad: zones, widths | broad: uplift and relief tiles | broad: kept uplift | broad pass total | broad files (I/O) | **creation** | regions (per-tile), 4 near the centre | preview, one run (solver) | notes |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-12-07 | 02.7-05 checks | 1 | 394.0 | 50.6 | 112.9 | 2.0 | 6.3 | 1.5 | 9.9 | 0.8 | 133.3 | 2.9 | **580.8** (9.7 min) | 1.7 (4 built) | 12.7 (12.6) | peak memory 6.74 GiB |
| 2026-12-07 | 02.7-05 checks | 7104 | 393.6 | 58.4 | 126.2 | 2.0 | 6.1 | 1.6 | 9.9 | 0.8 | 146.6 | 2.9 | **601.6** (10.0 min) | 0.9 (1 built, 3 ocean) | 13.6 (13.5) | 6.75 GiB |
| 2026-12-07 | 02.7-05 checks | 7302 | 390.2 | 50.4 | 123.6 | 2.0 | 6.2 | 1.5 | 10.3 | 0.8 | 144.5 | 2.9 | **587.9** (9.8 min) | 1.5 (4 built) | 13.4 (13.3) | 6.55 GiB |
| | | **median** | **393.6** | **50.6** | **123.6** | 2.0 | 6.2 | 1.5 | 9.9 | 0.8 | **144.5** | 2.9 | **587.9** (9.8 min) | | 13.4 | |
| 2026-12-07 | 02.7-06 (relief cap on, stripe fixes) | 1 | 399.7 | 51.5 | 117.7 | 2.0 | 6.3 | 1.6 | 9.8 | 0.8 | 138.5 | 3.6 | **593.3** (9.9 min) | 0.5 (1 built) | 14.2 (12.8; resample 1.4) | `--set relief.cap=on`; broad: relief cap 0.40 s (in the broad total); load averages 5.6 / 8.3 / 10.9 at the start (falling after a test run); peak memory 6.32 GiB |
| 2026-12-07 | 02.7-06 (relief cap on, stripe fixes) | 7104 | 401.5 | 60.6 | 131.2 | 2.1 | 6.3 | 1.6 | 10.5 | 0.9 | 153.0 | 3.5 | **618.7** (10.3 min) | 0 (ocean) | 14.9 (13.6; resample 1.3) | relief cap 0.51 s; load 5.1 / 6.0 / 7.9 at the start (seed 1 had just finished); 6.33 GiB |

- **Shares of creation (median):** history 67 %, sheet body 21 %, cut 9 %, the rest of the broad pass 4 %,
  files under 1 %.
- **Against the budget:** creation is 9.7-10.0 min, under the 12 min end of the 12-20 min target, with 2-10
  min of room. (Plan 5's 11-12 min figure was measured with other jobs on the machine.)
- **Regions (per-tile):** a land region builds in about 1.5 s (4 at once on 4 workers in 1.5-1.7 s); the
  216 land regions of seed 1 would take about 216 / 4 x 1.6 = about 90 s if pregenerated. They are built on
  demand in the game today, so they are not in `creation`.
- **Preview:** 12.6-13.5 s per run (1,536 x 1,536 cells at 3.2 km, 50 steps over 10 Myr); a diagnostic, not
  part of creation. With `--preview-residual` it runs twice.
- **Not in creation:** the report's own diagnostics (breakup, fusing, cut options, the body audit and
  whole-domain land with `--body-out`) take about 3.5 min more per run (wall clock started-to-finished
  13.7-14.5 min).

## Estimates for later phases

### Phase 3 full erosion (estimate made 2026-12-07, 02.7-05 checks)

- **Solver:** the preview's implicit stream power (Braun and Willett 2013), which KINEMATIC-REPLAN 7.2 item 2
  names "the first piece of Phase 3's solver", with the pin-back moved inside the loop as an uplift-rate
  adjustment and rebound added (KINEMATIC-REPLAN 7.5 rule 3), plus lakes (Barnes et al. 2021 fill-spill-merge,
  `research/phase-3-erosion-sources.md`).
- **Resolution:** the Phase 3 sources plan erosion on the world's own grids: "the project runs a whole-world
  800 m broad pass and refines regions at 400 m" (`research/phase-3-erosion-sources.md`, committed text).
  Neither file fixes T or the step; the preview's T = 10 Myr in 50 steps is the only measured setting.
- **Measured cost to scale from:** 12.6-13.5 s (median 13.3 s) for 1,536^2 = 2.36 M cells x 50 steps, single
  thread: about 0.11 us per cell-step, routing included.
- **Scaling assumption:** cost per step grows as n log n (the per-step priority-flood routing is n log n; the
  Braun-Willett update is O(n)): factor (n / 2.36 M) x log n / log 2.36 M. Steps: low = the same 50 steps
  (the implicit n = 1 solver is unconditionally stable); high = steps grown with the inverse spacing so a
  knickpoint moves the same number of cells per step (Campforts and Govers 2015 on smeared breaks), 4x at
  800 m and 8x at 400 m. Lakes and the in-loop correction: x1 (low) to x2 (high). Single thread; Braun and
  Willett's basin-parallel update could divide it by several on 12 cores, not counted.

| date | phase | grid | cells (playable square) | steps over 10 Myr | single-thread estimate, low | high | added to creation, against today's 9.8 min | fits 12-20 min? |
|---|---|---|---|---|---|---|---|---|
| 2026-12-07 | 3 | 3.2 km (the preview, measured) | 2.36 M | 50 | 13 s | 13 s | +0.2 min | yes |
| 2026-12-07 | 3 | **800 m broad grid (planned whole-world grid)** | 37.7 M (6,144^2) | 50 - 200 | 4.2 min (50 steps, x1) | 34 min (200 steps, x2 for lakes and the in-loop correction) | +4 to +34 min | low end yes (14 min); high end only if parallel (about 5-8x on 12 cores) |
| 2026-12-07 | 3 | 400 m (the regional refinement, if run over the whole square) | 151 M (12,288^2) | 50 - 400 | 18 min | 4.8 h | +18 min to +4.8 h | no, single-threaded; 400 m belongs per region on demand |

- **Reading:** at the planned 800 m whole-world grid Phase 3 fits the 20 min end only with few steps or a
  parallel solver; 400 m over the whole square does not fit creation and should stay per region, built on
  demand like today's regions. Memory scales with cells: the 3.2 km preview holds a few hundred MB; 800 m is
  about 16x that (a few GB), 400 m about 64x.
- **What would firm this up:** one timed run of the preview solver at 800 m on a window (for example 1,536^2
  cells of 800 m, a quarter of the square's side) at 50 and 200 steps.

## Effect of later changes

### 02.7-06: the relief cap and the stripe fixes (2026-12-07)

- **The cap** (`relief.cap = on`, off by default): 0.40-0.77 s a world on the fifteen worlds (seeds 1 and 7104
  alone: 0.40 / 0.51 s), run once over the whole broad grid after the tiles, plus about 0.65 s to write its
  41 MB `relief_cap_floor` sidecar (broad files 3.5 s against 2.9 s). Regions cap each detail cell against the
  sidecar: no measurable cost (a land region still builds in about 0.5 s on 4 workers).
- **The stripe fixes:** the blended class edge adds under 0.1 s to the kept uplift (0.83-0.90 s against 0.8 s);
  the fold-band low-pass is preview-only and adds about 1.2 s to the preview's resample (1.3-1.4 s against
  0.1 s). Neither is in creation.
- **Creation** on seeds 1 and 7104 run one at a time: 593.3 and 618.7 s, against 580.8 and 601.6 s on 02.7-05;
  the +12 / +17 s is mostly the history (+5.7 / +7.9 s), the sheet body (+4.8 / +5.0 s) and the cut (+0.9 /
  +2.2 s), stages the cap and the fixes do not touch, with the machine's load at 5-6 at each start rather than
  1.5-2.8: noise, not cost. Creation stays under the 12-20 min target (9.9-10.3 min).
- **The thirteen others,** two at a time: 605-710 s (median 675 s).

### 02.7-07: the relief cap over land away from the sea (default) and the rift floors (2026-12-08)

- **The cap**, now on by default under `--preset breathe`: 0.51-0.57 s a world (seeds 1 and 7104 with the defaults;
  0.40-0.77 s in plan 6), plus its 41 MB `relief_cap_floor` sidecar in the broad files (about 0.65 s). The floor
  over land away from the sea adds one box minimum on the 1.6 km floor grid, under 0.1 s. Every proportional world
  now pays it: about 1 s of creation.
- **`rifts.floor = stretch`** (not a default): the floor field on the 4.8 km domain, its sampling onto the broad grid
  and the basin fill add about 1-1.5 s to the broad crust stage ("sampling, crust and edifices" 7.5-8.7 s on fourteen worlds (13.3 s on seed 7104, beside the full gate)
  against 6.9-7.9 s with the defaults); the fill itself, one priority flood over the 800 m broad grid,
  takes 0.86-1.26 s and raises 63,500-159,000 broad cells a world.
- **Creation** of the fifteen rift-floor worlds, two at a time and partly beside the full gate: 593-721 s, median 623 s (10.4 min). The
  rift floors are not visible against the noise of two worlds and a gate sharing the machine.
- **Not in creation:** the rift audit (`--rifts-out`) takes under 1 s.

### 02.7-08: rift floors default, rift shoulders, and the batch concurrency benchmark (2026-12-08)

- **Rift floors** (`rifts.floor = stretch`, now default under `--preset breathe`): as measured in 02.7-07, about
  1-1.5 s of the broad crust stage (the basin fill 0.9-1.3 s). Every proportional world now pays it.
- **Rift shoulders** (`rifts.shoulders = on`, not a default): the shoulder field on the 4.8 km domain (two patch
  labellings and one splat of every rift edge over 14 cells) takes 0.10-0.19 s ("broad: rift shoulders (field)"),
  plus a second B-spline sampling (the rate) inside "sampling, crust and edifices"; under 0.5 s a world in all. The
  rift audit recomputes the field for the report (not in creation).
- **Batch concurrency benchmark (the user's batch rule, 2026-12-08):** one `tethys report --world` process per
  seed, `--preset breathe --set rifts.shoulders=on`, default threads and region workers, `xargs -P N` starting the
  next seed as each finishes; the same eight seeds (1, 2, 2444543505858278042, 7101-7105) at each level; binary
  f8a6601. Not an idle machine: the Gortex daemon (5.7-6.3 GB), Safari, the Codex app and WindowServer held about
  14 GB, and 16 GB of swap was already in use before the first level.

| concurrency | seeds | wall time for the set | per world: wall p50 (range) | creation p50 (range), s | world history, s | sheet body, s | peak memory per process (max RSS), GiB p50 / max | swap used, start -> end | swap-outs, pages of 16 KB | result |
|---|---|---|---|---|---|---|---|---|---|---|
| 4 | 8 of 8, exit 0 | **54.1 min** | 26.4 (25.0-27.8) min | 1,305 (1,221-1,347) | 505-535 | 590-739 | 5.6 / 6.3 | 15.6 -> 19.0 GB | 1.89 M over 54 min (bursts of up to 0.36 M a minute in the sheet stage) | **fastest; used for the other 19 seeds** |
| 6 | 0 of 8 (stopped at 21.6 min) | - | - | - | 801-827 (1.6x level 4's) | - | 3.5-4.1 when stopped | 18.9 -> 20.9 GB | 3.62 M in 21.6 min, 0.54 M a minute out and 0.36 M in at the sheet stage | **failed: heavy swapping** (load 35) |
| 8 | 0 of 8 (stopped at 37.3 min) | - | - | - | none finished at 37 min (over 4x level 4's) | - | - | 20.3 -> 17.4 GB | 0.08 M | **stopped: could not finish first** (its histories alone outlasted level 4's whole set budget) |

- **Reading:** the history is CPU-bound and already saturates the 12 cores at 4 worlds (6 worlds take 1.6x as long
  each); the sheet body is where memory peaks and where the swapping comes. At 4 the set's throughput (54 min for
  eight, 6.8 min a world with the report and preview) is about that of two at a time (plans 6-7: about 14 min a
  world with the report, two at once, about 7 min a world). With 14 GB held by other apps, 4 is the most this machine takes; the 12-20 min creation target is
  measured one world at a time, not in a batch.
- **The rest of the batch** (7401-7412, 7106, 7201-7206) at concurrency 4: 116.2 min for 19 worlds. With the
  benchmark's level 4 (kept as results) the plan's 27 worlds took 170.3 min (6.3 min a world, report and preview
  included), every seed exit 0; the stopped levels 6 and 8 cost 58.9 min more. Creation under 4 at once 714-1,486 s
  (the last worlds ran beside the full gate); peak memory per process 4.4-6.4 GiB (max RSS).
