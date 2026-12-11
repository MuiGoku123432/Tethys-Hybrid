# Phase 0 audit — engine simulation stages

Scope: `tethys-engine/src/stages/**`, `tethys-engine/src/erosion.rs`, and `pipeline.rs` / `params.rs` as they bear on the stages, plus `tethys-engine/tests/{tectonics,uplift_relief,continent}.rs`.
Branch `feat/kinematic-engine` at `49c22d4`. Read-only: nothing was built, run or modified, so there are no performance claims; complexity statements are analysis from the code.

**Evidence labels**

| Label | Meaning |
|---|---|
| **[VERIFIED]** | I read the code at the cited file:line myself. |
| **[VERIFIED-R]** | A delegated reader pass read the code at the cited line and reported it; I did not re-read that line. Seven reader passes covered every file in scope; I spot-checked their highest-impact claims (those are marked [VERIFIED]). |
| **[ASSUMPTION]** | Inferred, or outside what was read. |
| **[PROPOSAL]** | A recommendation, not a statement about the code. |

Paths are relative to `tethys-engine/src/` unless they start with `tests/`, `.planning/` or another crate name. Not read in full: test bodies of most files, `contact.rs:900-1353` (diagnostics), and everything under `world/` and `report/` except headers and call sites.

---

## 1. One-page summary

**What the engine is today.** Two generation paths share one rule set:

1. **Per-tile path** — the `PIPELINE` of five `Stage`s, `tectonics → crust → uplift → relief → erosion_preview` (`stages.rs:19-20`) **[VERIFIED]**. One square continent per jittered grid cell `k`, ringed by abyss (`continent.rs:1-5`, `:42-78`) **[VERIFIED]**. The planning docs call it an internal test harness kept byte for byte (`.planning/PROJECT.md:161`) **[VERIFIED-R]**. This is the path DESIGN.md §2 describes.
2. **World path** — not a `Stage` pipeline. `world::create_world_reporting` runs the world history, the cut, the broad pass and file writes (`world/mod.rs:408-457`) **[VERIFIED]**; regions are built afterwards. One finite square world per seed, simulated on a torus 1.5× the playable width (`params.rs:210-214`, `torus.rs:1-6`) **[VERIFIED]**. This is the path the mod's loading screen reports on (`world/mod.rs:335-353`) **[VERIFIED]**.

**The six findings that matter most**

1. **The tectonic history is time-stepped, but kinematic and rule-stamped.** Rigid plates carry body-frame crust rasters that are never resampled; each step re-gathers a global composite, classifies boundaries, and applies thickness rules (`tectonics/history.rs:2999-3154`, `:1290-1337`) **[VERIFIED]**. Velocities are scripted (dispersal → attractors → optional late re-roll), not solved. Crust thickness is the only vertical state; no surface elevation exists during the history.
2. **Everything after the history is a single static read-out of the present day.** Crust (isostasy + one flexure solve + about ten cosmetic stamps), uplift (a present-day rate by zone code), and relief (age smoothing + fold ridges + fbm noise) are closed-form, with no time loop **[VERIFIED-R]**, relief formula **[VERIFIED]** at `stages/relief.rs:362-375`.
3. **Real stream-power erosion code exists, and DESIGN.md does not know it.** `erosion.rs` is a tested implicit Braun–Willett solver with priority-flood routing, drainage-area accumulation, per-cell erodibility and uplift forcing, stepped in time (`erosion.rs:1-39`, `:171-234`, `:280-310`, `:412-470`) **[VERIFIED]**. It is used only by a report-time diagnostic (`world/preview.rs:1-7`) **[VERIFIED]**; no shipped height reads it.
4. **Shipped terrain is uneroded.** There is no hydrology state anywhere in generation: no lakes, basins, discharge, rivers or sediment transport. "Sediment" is a scalar `cover` proxy (`tectonics/rules.rs:2449-2486`) and "erosion" inside the history is an exponential decay of excess thickness (`rules.rs:2807-2827`) **[VERIFIED]**.
5. **More physics exists than DESIGN.md §2 states**: a layered-viscosity Stokes mantle solve driven by a slab-mass ledger, mantle-sited plumes with hotspot chains, a power-law thin viscous sheet with multigrid and conservative transport, and a spectral flexure solver **[VERIFIED-R]**, wiring **[VERIFIED]** at `history.rs:2906-2968`, `:3134-3151`.
6. **Closed-domain assumptions are structural, not incidental.** Per-tile: a walled box with one reference continent. World: a doubly periodic square torus with a single playable window, whole-grid tables, and stateless regions whose contract is "bytes depend only on world position" (`stages/region.rs:17-21`) **[VERIFIED]**. That contract is what makes seams disappear today, and it is incompatible with routed water or sediment crossing region borders.

**Bottom line for the design.** DESIGN.md's F0 description ("prescribed rigid plates and heuristic crust/relief fields") is right about the shipped terrain and wrong about what is in the repository. The honest baseline is: F0 terrain, plus F1-grade *components* (stream-power kernel, flexure kernel, thin sheet, mantle forcing, conservative advection) that are each tested in isolation and none of which is coupled in time to the others or to a persistent surface.

---

## 2. Module table

| Module | Lines | Live in world generation? | Time-resolved? | Verdict | Confidence |
|---|---|---|---|---|---|
| `tectonics/history.rs` (world driver) | 6786 | Yes | Yes, kinematic | REFACTOR | medium-high |
| `tectonics/history.rs` (per-tile `run`) | (same file) | No (harness only) | Yes, kinematic | REMOVE (after pins are retired) | medium |
| `tectonics/plates.rs` | 2601 | Yes | State carrier | REFACTOR | high |
| `tectonics/rules.rs` — EDT, `Episodes`, fronts, regime | 4758 | Yes | Per-step | RETAIN | high |
| `tectonics/rules.rs` — collision/arc/wedge/back-arc stamps | (same) | Yes | Per-step stamps | REFACTOR into rate sources | medium |
| `tectonics/rules.rs` — `relax`, `cover` | (same) | Yes | Per-step proxy | REPLACE | high |
| `tectonics/contact.rs` | 1353 | Only under `history.contact=proportional` | Per-step | REFACTOR | medium |
| `tectonics/weld.rs` | 243 | Only under proportional | Per-step events | RETAIN, add tests | medium |
| `tectonics/late.rs` (motion options) | 1147 | Only under proportional | One-off re-roll | REPLACE | medium-high |
| `tectonics/slabs.rs` | 1096 | Yes (default `Rules::Physical`) | Ledger accumulates | REFACTOR | medium |
| `tectonics/mantle.rs` | 1058 | Yes (default) | Instantaneous solve | RETAIN | high / medium on fit |
| `tectonics/subduction.rs` | 362 | Yes (default) | Stateless closures | RETAIN | high |
| `tectonics/features.rs` | 996 | Yes | Lagrangian records | RETAIN / REFACTOR | medium |
| `tectonics/world_layout.rs` | 979 | Yes | Static t=0 | REFACTOR | medium |
| `tectonics/history_params.rs` | 771 | Yes | n/a | REFACTOR (collapse switches) | high |
| `tectonics/physical.rs` | 238 | Yes | n/a | RETAIN | high |
| `tectonics.rs` (`WorldSampler`, params, tile `Stage`) | 1549 | Sampler yes; `Stage` no | n/a | REFACTOR | high |
| `sheet/{grid,solver,multigrid,transport,gpe,params,mod}.rs` | ~2800 | Only under proportional (`belts.body=sheet`) | Yes internally | REFACTOR | high |
| `sheet/setups.rs`, `sheet/measure.rs` | 1425 | No (CLI, tests) | n/a | RETAIN as harness, outside core | medium |
| `crust.rs` | 3614 | Yes | Static | REFACTOR (keep isostasy/Te, replace stamps) | high |
| `crust/flexure.rs` | 739 | Yes | Static, one solve | RETAIN | high / medium on Te blend |
| `uplift.rs` | 1411 | Yes | Static, present-day | REFACTOR | medium |
| `uplift/structure.rs` | 1028 | Yes | Static pattern | RETAIN as grain generator only | medium |
| `relief.rs` | 1723 | Yes | Static | REPLACE | high |
| `broad.rs` | 1667 | Yes | Static read-out | REFACTOR, leaning REPLACE | medium |
| `region.rs` | 568 | Yes | Stateless | REFACTOR | medium |
| `preview.rs` (`ErosionPreview` stage) | 789 | No (per-tile only, renders only) | Analytic proxy | REMOVE | high |
| `erosion.rs` | 736 | Diagnostic only | Yes | RETAIN as seed | high |
| `pipeline.rs` (`Stage`, keys, `Grid`) | 799 | Keys/specs yes | n/a | RETAIN (other audit owns it) | medium |

---

## 3. The two paths and the mode matrix

### 3.1 Scale constants

| Quantity | Per-tile | World | Evidence |
|---|---|---|---|
| Metres per block | 25 (default, a setting 1..=100) | 25 (constant) | `params.rs:67`, `:154`, `:203` **[VERIFIED]** |
| Detail cell | 16 blocks = 400 m | 16 blocks = 400 m | `params.rs:69`, `:201` **[VERIFIED]** |
| Tectonic cell | ≈4 km (`coarse_cell_m`, 2–5 km) | 192 blocks = 4.8 km | `tectonics.rs:560` **[VERIFIED-R]**; `params.rs:199` **[VERIFIED]** |
| Broad cell | — | 32 or 64 blocks (800 m / 1.6 km) | `params.rs:183-186`, `:286-293` **[VERIFIED]** |
| Domain | 4,096–32,768 blocks square | playable 98,304–393,216 blocks; simulated torus 1.5× | `params.rs:80-84`, `:213-218` **[VERIFIED]** |
| Region | — | 768-cell core + 256-cell margin (102 km) | `params.rs:205-209` **[VERIFIED]** |

The README on both `main` and this branch says "50 m per block … 400 m cells of 8 blocks" (`README.md:121-122`); the code default on both is 25 m × 16 blocks (`params.rs:67-69`; `git show main:tethys-engine/src/params.rs` lines 67, 69) **[VERIFIED]**. The cell is 400 m either way; the README's block scale is stale.

### 3.2 Engine modes

| Axis | Values | Default | Notes |
|---|---|---|---|
| Path | per-tile / world | — | Separate entry points; shared rules with branches |
| `physical.rules` | `physical` / `kinematic` | `physical` (`physical.rs:23-32`) **[VERIFIED]** | `kinematic` is "accepted debt", pinned by hash tests |
| `history.contact` | `legacy` / `proportional` | `legacy` (`history_params.rs:28-44`) **[VERIFIED]** | `proportional` turns on `contact.rs`, `weld.rs`, `late.rs`, and by default the thin sheet, coast cut, relief cap, rift floors (`world/mod.rs:97-160`, `world/belts.rs:110-134`) **[VERIFIED]** |
| `history.overlap` | keep / cap / stiff | — | Proportional only **[VERIFIED-R]** |
| `history.late` | 8 variants | `centres`, but forced to `attractors` under legacy (`history_params.rs:440-447`) **[VERIFIED]** | |
| `belts.body` | legacy / sheet | sheet under proportional | |
| Preset `breathe` | sets the four proportional settings (`params.rs:343-351`) **[VERIFIED]** | off | |

So an all-default world runs **Physical + Legacy contact + Attractors + legacy belt bodies**, without the thin sheet. The planning docs treat the proportional set (`--preset breathe`) as where new defaults land (`.planning/KINEMATIC-REPLAN.md` §1, §4) **[VERIFIED-R]**. A grep of `tethys-jni/src`, `tethys-mod/src` and `tethys-viewer/src` for `breathe`, `apply_preset` and `proportional` found no setting of it **[VERIFIED]** (grep only); which configuration the shipped mod actually runs belongs to the other audit and is an open question below.

A fourth generation, a force-balanced plate-physics spike, was abandoned and parked on `spike/02.5-plate-physics` (`.planning/PROJECT.md:176`) **[VERIFIED-R]**.

---

## 4. Per-module detail

### 4.1 `tectonics/history.rs` — the plate history

**World driver** `run_world_reporting` (`history.rs:2881-3335`).

- **Grid and clock.** n×n torus of 4.8 km cells (`:2889`). `steps = ceil(1.5·n / 2)` (`:2845-2847`, constants `:2120`, `:2126`); `total_myr = 0.3 · wilson_cycles · cycle_myr` (`:2741`, `:2894`); `dt = total_myr / steps` (`:2895`) **[VERIFIED]**. The step count is set by domain width, not by physics. With the default 150 Myr and n = 1536 that is 1152 steps of about 0.13 Myr **[ASSUMPTION: arithmetic from those constants]**.
- **Per-step renormalisation.** `f = step_cells / reach` scales every plate's displacement so the fastest moves exactly 2 cells (`:1310-1314`, `:1328-1337`) **[VERIFIED]**. The Myr clock advances by `dt` regardless, so mm/yr values are nominal and applied displacement is not the time integral of the stated velocity.
- **Motion script.** Phases `Dispersal → Convergence(attractors) → Late` (`:2980`, `:3018-3037`, `:3002-3017`); motions are redrawn every `steer` steps (`:2944`, `:3069-3090`) **[VERIFIED]**. Attractors are 1–3 points inside the planned playable window plus one outside (`:4044-4103`) **[VERIFIED-R]**.
- **Step body** `world_step` (`:1290-1811`): nominal moves → look-ahead `Ahead` → two-pass wall scales (legacy) or contact factors (proportional) (`:1376-1499`) **[VERIFIED]** → advance → wrapped composite → accretion/welds → overlap thickening → transform, collision, subduction → slab ledger deposit → arc/plume volcano seeding → cover, relax **[VERIFIED-R]** (`:1542-1807`).
- **Physical-only extras** (`:2906-2968`, `:3134-3151`) **[VERIFIED]**: `TrenchLaw::Physical`; a `SlabLedger` and a `Mantle` solver; plume checks every 10 Myr; up to `physical.snapshots` earlier mantle solves; a final dynamic-topography solve.
- **Microcontinent rifts** at hashed steps (`:3038-3059`) **[VERIFIED]**; relict belts stamped at t = 0 (`:2923`).

**Per-tile driver** `run` (`:553-879`) **[VERIFIED-R]**: bounded box, `dt = step_myr` (default 2 Myr), up to 600 steps, frame fixed to the plate holding the largest continental fragment, displacement compressed to at most one cell per step (header `:7-16` **[VERIFIED]**), a forced final collision. No features, plumes, contact rule or welds.

**Advection scheme.** Neither semi-Lagrangian nor particle: each plate's raster is rigid in its own frame, only the pose changes, and the global grid is rebuilt by a gather each step (`plates.rs:1-6`, `:974-985`, `:1439-1568`) **[VERIFIED-R]**. Outlines therefore do not diffuse numerically.

**State persisted between steps** **[VERIFIED-R]** (`plates.rs:59-118`): per-plate crust type, thickness, birth time, event id, orogeny code and time, deformation time, strain, fold direction, shortening, cover, belt position/fill; plate poses and velocities; the previous composite; the `Episodes` book; rifts; and on the world path the feature list, slab ledger and weld state.

**Coupling that exists.** Plates → slab mass → mantle solve → plume sites and present dynamic topography (one-way). Contact geometry → plate speed factor. Slab age and episode duration → upper-plate regime.
**Coupling that does not exist.** Surface ↔ tectonics, erosion or deposition in the loop, hydrology, lakes, climate, sea-level change, flexure or isostasy during the history. `uplift_rate_m_myr` is "Stored for Phase 3 erosion, read by nothing yet" (`history.rs:2682-2686`) **[VERIFIED]**.

**Complexity (analysis).** Per step O(n²) for gather and classify, plus O(n² · reach) for `Ahead`, plus rule passes; steps scale with n, so the history is O(n³) in the domain side before the mantle solves.

**Determinism.** f64 state; `libm` transcendentals; stateless `hash(seed, SALT, …)` draws with named salts (`:60-66`) **[VERIFIED]**; plate-rank ordering and `BTreeSet`/`BTreeMap` for pair sets (`:2987`) **[VERIFIED]**; `crate::par::map_ranges` only for per-plate independent maps with serial reductions afterwards (`:1354-1366`, `:1447-1454`) **[VERIFIED]**. A 1-vs-8-thread bit-identity test and pinned kinematic hashes exist (`:5183`, `:5231`) **[VERIFIED-R]**.

**Quality.** One file holds two drivers, layout generation, steering, classification, diagnostics and world-only tuning deltas. `world_step` is about 520 lines with tuple-packed arguments (`:1296-1304`) **[VERIFIED]**. `WorldHistory` carries roughly twenty measurement-only fields **[VERIFIED-R]**. 34 in-file tests, behavioural and determinism only.

**Verdict: REFACTOR** (medium-high). Keep the world driver's core as the kinematic forcing generator; split the file; expose per-step outputs through the existing `on_step` seam (`:3153`) **[PROPOSAL]**; replace the domain-derived step and renormalisation, the torus closure, and the window/attractor script. **REMOVE** the per-tile `run` once its pins are retired (medium).

### 4.2 `tectonics/plates.rs`

**[VERIFIED-R]** unless noted.

- `Plate` (`:461-485`): rank (u8), pose (θ, tx, tz, pivot), motion (ω rad/Myr, vx/vz mm/yr), a `Local` struct-of-arrays raster with 19 parallel vectors, and `period: Option<f64>` selecting box or torus.
- Planar rigid kinematics with a planar "Euler pole" at the pivot (`velocity_at`, `:748-756`); no sphere.
- `gather` builds the n×n `Composite` each step. No candidate → gap, filled with new oceanic crust. Several → `resolve` (`:2144-2176`): continental beats oceanic, incumbent keeps oceanic cells on the world, else younger ocean wins, ties to rank; **losers are un-owned** (`:2169-2173`) **[VERIFIED]**. That deletion is how subduction consumes crust; no mass is tracked.
- Suture healing converts enclosed ocean patches to continental crust (`:1679-1870`), which creates crust.
- `wall_scale` tries displacement fractions 1, ½, ¼, 0 (`:842-872`).
- `MAX_THICKNESS_M = 75_000` (`:15`); `Composite::plate_id: Vec<u8>` (`:1185`).

**Blockers.** u8 plate ids; square n×n; a single period for both axes; box-with-walls or torus only; no mass accounting for consumed, created or healed crust.

**Verdict: REFACTOR** (high). The body-frame raster with deterministic gather is the strongest reusable asset in the engine: new per-cell fields can ride in `Local` **[PROPOSAL]**. Needed: drop the per-tile branch, collapse the struct-of-arrays boilerplate (adding a field touches about six places), widen ids, generalise boundaries, add mass accounting.

### 4.3 `tectonics/rules.rs`

**[VERIFIED-R]** unless noted.

- **Boundary classification** lives in `history::classify` (`history.rs:4592-4671`): `closing = −(Δv·n)`, `shear = Δv×n`, transform if `|closing| < ratio·|shear|`, rates clamped to ±200 mm/yr.
- **`Episodes`** (`rules.rs:188-361`): merges per-step contacts of (kind, plate pair) into events with start/end and peak rate; caps 255 per tile, 65,535 on the world.
- **Collision** (`:823-1032`): within a width W of the front, `add = min(restore + rate·dt·14 m/km · thickening · w, ceiling − now)` with a smoothstep profile; critical-taper widening; hashed plateaus. Under proportional contact it only stamps memory and `contact.rs` places the volume.
- **Arc** (`:1644-1781`): band at a distance from the trench, addition rate scaled by closing rate against a 50 mm/yr reference, capped at a goal thickness; island arcs to 20 km on oceanic crust.
- **Regime** (`:1265-1292`): `R = V_up + 0.5·V_sub − offset` in a no-net-rotation frame.
- **Retro-arc wedge** (`:2249-2386`): `W = 0.25·sqrt(2·S·h / tan(taper))` with `WEDGE_WIDTH_COMPRESSION = 0.25` — zone widths are deliberately about a quarter of real ones (`:112-115`).
- **Rift / back-arc** (`:2717`): `thickness *= exp(−stretch)`.
- **`cover`** (`:2449-2486`) **[VERIFIED]**: per-cell relaxation toward a target, eroded by `exp(−e·dt/erosion_myr)` where `e` rises with excess thickness. Local scalar; nothing is transported.
- **`relax`** (`:2807-2827`) **[VERIFIED]**: on continental cells not deformed this step, excess thickness decays, slowing below `RESIDUAL_EXCESS_M`. This is the stand-in for erosion and collapse.
- **Exact Euclidean distance transforms** (`:2831-3034`), box and periodic, reused by crust, uplift, torus and reports.

**Quality.** 41 tests (EDT against brute force, episode book, Physical-with-zero-gain equals Kinematic, wedge mass keeping). Every rule carries branches for the path, contact and rules axes. Constants are tuned to compressed geometry and some mirror report thresholds (`:69-83`). `rules.rs` and `history.rs` import each other.

**Verdict: split.** RETAIN the EDT block, `Episodes`, fronts, polarity and regime (high). REFACTOR the collision/arc/wedge/back-arc stamps into rate sources for a stepper (medium) **[PROPOSAL]**. REPLACE `relax` and `cover` (high). REMOVE the Kinematic / Legacy / per-tile branches once an A/B winner is declared (medium).

### 4.4 `tectonics/contact.rs`, `weld.rs`, `late.rs`

**[VERIFIED-R]**. All three act only under `history.contact = proportional`, except `late::present_pairs`, a diagnostic that always runs.

- **`contact.rs`**: speed factor `1/(1 + k·c/A)` (`:68-70`) from contact share or length and a "room" field (windowed mean of remaining thickness headroom over ±400 km, `:98-174`). Overlapped continental thickness is redistributed within 100 km by a smoothstep kernel, capped at 75 km, with a tracked volume budget to 1 % (`:259-326`, `:367-528`). About half the file is measurement. **REFACTOR** (medium): keep the factor and the budget accounting; the kernel spreading is what a deformation operator should replace.
- **`weld.rs`**: terrane docking at first firm contact below 250,000 km², and an optional stalled-collision weld (`:128-242`). No in-file tests. **RETAIN, add tests** (medium).
- **`late.rs`**: a single re-draw of all plate motions 15 Myr before the present, in five flavours (poles, mix, slab-pull, centres, necks), aimed at a pleasing present-day boundary mix (`:1-8`). **REPLACE** the motion options (medium-high); a coupled backend needs continuous forcing, not a one-off re-roll. Keep `classify_pair` / `present_pairs`.

### 4.5 `tectonics/slabs.rs`, `mantle.rs`, `subduction.rs`, `physical.rs`

**[VERIFIED-R]** unless noted; liveness **[VERIFIED]** at `history.rs:2906-2968`.

- **`slabs.rs`**. A slab-mass ledger: per trench cell and step, mass = closing rate × dt × half-space-cooling mass per area (`129 · 2·sqrt(κ·age/π)` kg/m², age capped at 100 Myr) × cell width (`:231-277`, `:180-183`). Sinking is analytic (`v = closing·sin(dip)`, slowed below 660 km), not an advected field. Plume sites are picked at band-passed upwelling maxima, at least 600 km from heavy slab columns, 3–8 per default-sized world (`:445-543`). Plume heads and conduits are rasterised as Gaussian density deficits. 12 tests including mass conservation to 1e-9. **REFACTOR** (medium): keep the mass law and ledger; plume siting is slaved to slab geometry, which is not the design's "independent of plate edges".
- **`mantle.rs`**. Instantaneous layered-viscosity Stokes flow by propagator kernels: 8 constant-viscosity layers to 2890 km (`:38-79`), a 32×32 system per distinct |k|² with free-slip top and bottom (`:196-262`), FFT in and out. Outputs: dynamic topography, lid-base traction, upwelling. Periodic square, laterally uniform viscosity, zero mean. "Uplift rate" is a finite difference of snapshot solves (`:562-590`). 14 tests including a closed form and golden kernels from a Python reference. `basal_traction_pa` and the surface-speed kernel component are computed and never consumed. **RETAIN** (high on correctness, medium on fit because the spectral method is intrinsically periodic).
- **`subduction.rs`**. Stateless scalar closures per trench cell: dip, slab length, relative buoyancy, rollback velocity, regime, arc distance (`:128-186`); coefficients declared ASSUMED (`:8-9`). Trench motion changes only the regime, never geometry. **RETAIN** (high).
- **`physical.rs`**. Parameters and the `Rules` switch only. **RETAIN** (high).

Neither mantle nor slabs feeds plate velocity. Dynamic topography enters elevation additively (`stages/crust.rs:1832-1837`) **[VERIFIED]**.

### 4.6 `tectonics/features.rs`

**[VERIFIED-R]**; header **[VERIFIED]** (`features.rs:1-21`).

Volcanoes are records in plate body frames, not raster cells. Arc volcanoes are seeded along active volcanic fronts with gamma-distributed spacing (mean 65 km). Hotspot plumes are **fixed in the world frame** and drop a volcano every 2 Myr onto the plate overhead, so a moving plate carries an age-progressive chain. Kinematic worlds hash 3–8 plumes at t = 0; physical worlds add them during the history where the mantle solve upwells. Volcanoes are pruned at trenches and re-homed on docking or rifting. Continental hotspot tracks are recorded and "drawn by nothing" beyond a subsidence ribbon (`history.rs:2196-2200`) **[VERIFIED]**. Downstream, `broad::edifices` stamps island cones for arc and oceanic-hotspot volcanoes (`broad.rs:970-1012`).

**Verdict: RETAIN / REFACTOR** (medium). The Lagrangian feature list is a sound base for the design's persistent plume IDs; the edifice itself is a stamped bell with an age-linear drowning rule, with no flexure, erosion or volume accounting.

### 4.7 `tectonics/world_layout.rs`, `history_params.rs`, `tectonics.rs`

**[VERIFIED-R]**.

- **`world_layout.rs`**: the t = 0 state on the torus. One supercontinent as a union of five warped ellipses covering exactly 55 % of the domain (`:44-54`, `:569-606`), or 2–3 landmasses at fixed torus offsets (`:496-518`); 42–60 land plate seeds and 8–12 ocean seeds by rejection sampling; warped-Voronoi ownership; pre-opened rifts; 35 km continental and 7 km oceanic crust; 6–10 stamped relict belts. **REFACTOR** (medium): a good initial-condition generator once the window/attractor logic and the fixed land share of a finite domain are removed.
- **`history_params.rs`**: 18 world-only fields, mostly A/B switches bound by "legacy reproduces bit for bit". It does not expose step size or duration. **REFACTOR** (high): collapse to the chosen rule set.
- **`tectonics.rs`**: layer specs (21 per-tile layers), `TectonicsParams` (46 fields), band-width helpers for small tiles, the world entry point, `WorldSampler` (torus B-spline with a field warp; codes by a 16-tap vote; samples depend only on world position, `:976-1179`), and the per-tile `Stage`. **REFACTOR** (high): keep `WorldSampler` and the axial-angle helpers.

### 4.8 `sheet/*` — thin viscous sheet

**[VERIFIED-R]**; role in the stage list **[VERIFIED]** (`stages.rs:10-11`).

- **Equations.** Vertically integrated power-law thin viscous sheet (England–McKenzie form): `A w = −div S + C w` with `Sxx = 2H(2exx+eyy)` etc. (`sheet/grid.rs:78-105`); effective viscosity `H = ½·B̃·E^((1−n)/n)`, n = 3 by default; uniform basal drag; viscosity contrast capped (`sheet/solver.rs:312-389`, `sheet/params.rs:76-91`). The module doc states the source papers were read at abstract level only (`sheet/mod.rs:25-26`).
- **Discretisation.** Staggered MAC grid, 2m² unknowns, square and periodic; m in 16..=1536 and 2-3-5 smooth.
- **Solve.** Either damped Picard with FFT-preconditioned PCG (default for the CLI), or Anderson-accelerated Picard with PCG preconditioned by a Galerkin multigrid V-cycle (used by the world), dense LU at the coarsest level. Non-convergence is a hard error.
- **Time integration.** Quasi-static momentum solve per step, then flux-form minmod-limited upwind transport of thickness with CFL 0.5 sub-stepping (`sheet/transport.rs:19-99`). Persistent state: thickness, a passive initial-thickness tracer, warm-start velocity and viscosity.
- **Forcing.** Gravitational potential energy `ΔΓ = ½·g·ρc·(1−ρc/ρm)·(S²−S0²)` (`sheet/gpe.rs:17-19`); prescribed face velocities through the `Frame` trait (`sheet/mod.rs:142-157`).
- **Use in the world.** A one-shot 20 Myr GPE spreading of the history's final crust, 2 Myr per solve, run after the history (`world/belts.rs:101-102`, `:330`), only when `belts.body = sheet`.
- **Tests.** 39, the strongest numerical set in scope: operator symmetry, a manufactured solution with second-order convergence (`sheet/solver.rs:791-862`), exact preconditioner inverse, mass conservation to 1e-12.

**Blockers.** Periodicity is baked into every stencil, the FFT preconditioner, the prolongation and the transport; a single crust layer with a uniform 35 km reference; no source-term hook; the world path treats ocean as reference-thickness crust and seals coasts.

**Verdict: REFACTOR** (high). This is a ready reduced-order deformation operator for DESIGN §5.1 F1 **[PROPOSAL]**: `Frame::fix_faces(t)` is already the hook for prescribed plate velocities in time. `setups.rs` and `measure.rs` are benchmark and go/no-go tooling: **RETAIN** outside the core (medium).

### 4.9 `crust.rs` and `crust/flexure.rs`

**[VERIFIED-R]** unless noted.

- **Inputs/outputs.** Reads tectonic thickness, age, type and memory; emits `elevation`, `low_cause`, `te_m`. Thickness, age and type are not built here.
- **Isostasy.** `dh = thickness + (1−share)·oceanic_offset − reference`; densities 2800 / 3300 / 1030 kg/m³; `AIRY = (ρm−ρc)/ρm`; reference thickness 33,350 m (`crust.rs:49-55`, `:257`, `:864-868`). Seafloor depth by Parsons–Sclater per tile (`:789-794`) and Stein-and-Stein on the world (`:1371-1378`).
- **Elastic thickness.** `Te = young + (old−young)(1−exp(−age/100 Myr))`, 6–40 km, gated by thickness (`:900-912`).
- **Flexure.** Thin elastic plate in the spectral domain: `D = E·Te³ / (12(1−ν²))`, gain `AIRY + (1/(1+R) − AIRY)·exp(−k²·flow²/2)` with `R = ρc / ((ρm−ρc) + D·k⁴/g)` (`crust/flexure.rs:140-147`) **[VERIFIED]**. Variable Te is approximated by blending S = 4 constant-Te solves in log Te (`:109-138`). Hand-written radix-2 and mixed-radix 2/3/5 FFTs; padded per tile, periodic on the world. **Solved once per run.** The load is continental thickening only; the moat is air-filled.
- **Stamps layered on top** (`crust.rs`): interior swell noise, coast roughness, edge fade to −5500 m, enclosed-water labelling with formula depths, shelf and slope profiles by distance to land, passive-margin shoulders, platform plateaus, foreland plain clamp at 80 m, rift-basin fill by a priority-flood spill level (`:2058-2157`), volcano edifices.
- **Two near-duplicate paths**, with `structural_elevation_m` deliberately copied "so the broad pass's bytes cannot move" (`:1749-1751`).

**Blockers.** `debug_assert_eq!(w, h, "continents are square")` (`:474`); open sea defined as water connected to the grid edge; Te capped by the domain side; world sea level hard-coded to 0; margin age ignored because "every margin of the supercontinent opens at the start" (`:1466-1468`).

**Verdicts.** `crust.rs`: **REFACTOR** (high) — keep isostasy, Te and the seafloor curves as the t0 construction and per-step isostatic term; replace the stamp layers with processes. `flexure.rs`: **RETAIN** (high for the kernel, medium for the Te blend), with the load generalised to rock + sediment + water and an explicit boundary policy **[PROPOSAL]**.

### 4.10 `uplift.rs` and `uplift/structure.rs`

**[VERIFIED-R]**.

`uplift_rate` is a **present-day** rate field in m/Myr built by rule from orogeny codes: orogens `max(3000·exp(−age/40 Myr), 50) · shape · fold modulation · noise`; arcs 800; rifts 600 (negative = subsidence); strike-slip 500 (`uplift.rs:195-216`, `:897-1003`). Belt geometry comes from a distance transform to zone-code edges and the tectonics belt stamps. `erodibility` is by class in 0.1..=10 (`:1013-1025`). `Setting::None` gives zero (`:896`): there is no intraplate or plume uplift term. The world path keeps the rate, erodibility and fabric in a sidecar with five epoch slots, of which only the present one is filled (`world/uplift_epochs.rs:1-12`) **[VERIFIED]**.

`structure.rs` is procedural pattern: half-cosine fold trains in 12 strike bins, foothill wavelengths 8–20 km chosen by cover thickness, half-graben polarity per 30 km segment. `fold_relief` built from it is added directly to height by relief, so it is painted topography. The owner has already decided ridges should come from erosion and rock hardness (`.planning/PROJECT.md:211`) **[VERIFIED-R]**.

**Verdicts.** `uplift.rs`: **REFACTOR** (medium) — keep the erodibility classes and the per-setting envelopes as a forcing template evaluated through time; the unfilled epoch slots anticipate this. `structure.rs`: **RETAIN** only as a lithologic-grain generator (medium); remove its role as a height or rate modulator.

### 4.11 `relief.rs`

`v = s + taper·(fold + noise)` where `s` is the age-smoothed crust elevation, with a guard that no term moves a cell across sea level (`relief.rs:362-375`) **[VERIFIED]**. Age smoothing spreads the excess above a regional base by box-blur kernels whose width grows with orogeny age (to 20 km at 400 Myr); folds are 800 m × an age decay × the fold layout; noise is 150 m fbm at 6 km wavelength, five octaves **[VERIFIED-R]** (`:287-518`, `:662-847`). It is a diffusion look-alike driven by an age parameter, with a 320-line doc comment recording patched artefacts. Exact window sums make a window bit-identical to the whole grid (`:1067-1078`, test `:1621-1722`).

**Verdict: REPLACE** (high). Old-range lowering, ridges and valleys are what coupled erosion should produce. The window-equals-whole technique and blur helpers are worth keeping.

### 4.12 `broad.rs` and `region.rs`

Headers **[VERIFIED]** (`broad.rs:1-24`, `region.rs:1-25`); internals **[VERIFIED-R]**.

- **`broad.rs`**: one pass over the whole playable square plus a 128-cell apron at the broad cell. Samples the finished history through `WorldSampler`, runs world flexure, `broad_crust`, edifices, whole-grid zone depths and per-event tables, then uplift and relief tile by tile with a 128-cell margin. Optional relief cap and kept-uplift sidecar. Sea level is 0.0. `BroadParams` has accreted five plan-specific switches with conditional key hashing. Two in-file tests. **REFACTOR, leaning REPLACE** (medium).
- **`region.rs`**: 400 m detail for a 768-cell core with a 256-cell margin, recomputed from scratch per region: history fields resampled, broad base elevation by clamped cubic B-spline, edifices redrawn, the same uplift and relief function, then crop. Ocean-only regions are skipped. Seams are avoided because every input is a pure function of world position, not because any boundary state is shared. **REFACTOR** (medium): the margin-crop-key machinery suits refinement of a coarse evolved state; the per-region physics goes with relief.

### 4.13 `erosion.rs` and the two "previews"

There are **three** different things called an erosion preview. DESIGN.md knows only the first.

| Item | What it is | Consumed by |
|---|---|---|
| `stages/preview.rs` `ErosionPreview` | Per-tile pipeline stage. Analytic n = 1 response-time solution (Steer 2021): `tau = ∫ dl / (K·A^m)`, `z = z_R + U·(min(tau,t) − min(tau_R,t))`; multigrid levels from 128 cells to a cap of 1024, 8 routing passes per level; Barnes priority-flood pit fill for routing (`preview.rs:1-17` **[VERIFIED]**, `:340-393`, `:464-502` **[VERIFIED-R]**) | Renders only. "no stage reads it" (`preview.rs:4`) **[VERIFIED]** |
| `erosion.rs` | General implicit stream-power solver, see below | `world/preview.rs`, CLI images, two helper calls |
| `world/preview.rs` | World-path diagnostic that drives `erosion::run` on a ~3.2 km resample of the playable square for 10 Myr in 50 steps, sea and the edge ring fixed at 0 m, with a "pin-back" to the tectonic height (`world/preview.rs:1-41`) **[VERIFIED]** | `tethys report --world --preview-out` only; "moves no world bit, key or file" |

**`erosion.rs` in detail** **[VERIFIED]**:

- Law `E = K·A^m·S^n`, K in `m^(1−2m)/Myr` times a per-cell erodibility; time in Myr (`:1-8`, `:90-98`).
- **Routing** (`route`, `:171-222`): priority flood from `fixed` base-level cells on a `BinaryHeap` keyed by (height bits, cell index); the receiver is the steepest-descent neighbour among cells already closed, ties to the lower index. Single-receiver D8. Pits are routed over toward their spill; they are not filled and hold no lakes (`:12-16`).
- **Drainage area** (`accumulate`, `:225-234`): reverse flood order, uniform runoff.
- **Incision** (`incise`, `:280-310`): implicit, outlets upward. n = 1: `z = (z_t + F·z_r)/(1+F)`, `F = K·k·A^m·dt / L`. n ≠ 1: bracketed Newton, at most 60 iterations, tolerance 1e-12 (`:250-277`). A cell not above its receiver is only uplifted.
- **Relief limit** (`limit_relief`, `:317-374`): two-pass chamfer lowering so no step exceeds a slope; removed height is counted and discarded. A threshold-slope proxy, not hillslope diffusion.
- **Loop** (`run_corrected`, `:412-470`): fixed equal steps; each step routes, accumulates, incises, limits, and optionally applies a caller's height correction.
- **Complexity (analysis)**: O(steps · N log N).
- **Tests** (5): analytic steady state for n = 1 and n = 2, relief limit, correction, pits drain (`:539-707`).
- **Determinism**: single thread, fixed loops, total-order key (`:163-166`), `libm::pow`.

**Present**: receivers, flood order, drainage area, outlets, stream-power incision, uplift forcing, erodibility, time stepping.
**Absent**: discharge or precipitation, multiple-flow routing, depression hierarchy, lakes, basin labels, river objects, sediment transport and deposition, hillslope diffusion, flexural or isostatic response, sea-level change, bedrock/sediment layers, periodic or shared boundaries.

**Verdicts.** `erosion.rs`: **RETAIN as the seed of the surface operator** (high). `stages/preview.rs`: **REMOVE** (high) — superseded, per-tile only, consumed only by renders; its Barnes pit fill is the one part worth lifting.

### 4.14 `pipeline.rs` and `params.rs` (as they bear on the stages)

**[VERIFIED]**.

- `Stage` trait: name, `code_version`, declared inputs and outputs, canonical parameter bytes, `check_spec`, `run` (`pipeline.rs:156-179`). Cache key = blake3 over schema, stage name and version, world and stage parameter bytes, seed, k, and each input's file hash (`:186-213`). Only the per-tile path uses it.
- `Grid` trait with `GridMode::{Tile{seed,k}, World{salt}}` (`:399-418`) abstracts noise keying across the two paths.
- World, region and sidecar keys (`:590-651`) chain content hashes; this is close to DESIGN §8.1's cache-key list but has no parent or boundary hash because regions have no boundary state.
- Parameters are JSON overrides over Rust defaults with canonical serialised bytes (`params.rs:1-6`, `:469-509`).

The `Stage` trait is single-shot: `run(ctx, inputs, params) → layers`. It has no notion of time, state or checkpoints, so the coupled coordinator cannot be "one more stage" **[PROPOSAL]**: it needs its own contract beside this one.

---

## 5. Determinism techniques

| Technique | Where | Label |
|---|---|---|
| Counter-based hashing (splitmix64) as the only randomness; 24-bit exact unit floats | `hash.rs:1-27` | [VERIFIED] |
| Named salts per decision; world noise keyed by a world salt so it never shares draws with the per-tile path | `history.rs:60-66`, `pipeline.rs:444-466` | [VERIFIED] |
| Hand-written gradient noise using floor, multiply and add only | `noise.rs:1-4` | [VERIFIED] |
| `libm` for transcendentals; clippy `disallowed_methods` / `disallowed_types` set to deny for the engine crate (bans std transcendentals, `mul_add`, clocks, `HashMap`/`HashSet`) | `tethys-engine/Cargo.toml` `[lints.clippy]` [VERIFIED]; `tethys-engine/clippy.toml` | [VERIFIED-R] |
| Threading only through `par::map_ranges` / `fill_runs`: contiguous ranges, outputs joined in item order, float reductions left to the caller in fixed order; no rayon | `par.rs:1-83` | [VERIFIED] |
| Fixed loop order; ties to lower cell index or plate rank; total-order heap keys on float bits | `erosion.rs:36-38`, `:163-166` | [VERIFIED] |
| Exact window sums so a window equals the whole grid bit for bit | `relief.rs:1067-1078` | [VERIFIED-R] |
| Hand-written FFTs with fixed butterfly order | `crust/flexure.rs:266-451` | [VERIFIED-R] |
| Visit-order checks: 3×3 tiles in shuffled orders; world regions in two orders with different worker counts | `determinism.rs:1-8` | [VERIFIED] |
| Pinned toolchain; six-runner CI comparing manifests | `rust-toolchain.toml`, `.github/workflows/ci.yml` | [VERIFIED-R] |

Two gaps **[VERIFIED-R]**: CI builds the CLI and compares output manifests but does not run `cargo test`, clippy or fmt, so the determinism lints and all Rust tests are enforced only by a local `scripts/gate.sh`; and CI triggers on `main` and `gsd/**`, so `feat/kinematic-engine` gets no automatic run.

The discipline is strong and worth carrying over unchanged. It is also a real constraint on the design: adaptive time steps with reject-and-retry (DESIGN §5.3), iterative solvers with tolerance-based stopping, and priority queues are all compatible with it only if every stopping decision is itself deterministic **[PROPOSAL]**. The thin sheet already shows the pattern (tolerance-stopped Picard and PCG with thread-count bit-identity tests).

---

## 6. Test coverage

Counts **[VERIFIED-R]** by `grep -c '#\[test\]'`: 300 unit tests under `stages/`, 5 in `erosion.rs`; integration tests: tectonics 51, world 54, uplift_relief 35, continent 25, column 12, preview 7.

- **The three integration files in scope exercise only the per-tile path** (`pipeline::generate` at `k = (0,0)` or the 3×3 grid). None touches `world::`, `sheet`, `erosion` or the thread setting.
- What they assert: byte identity and cache behaviour; schema and parameter pins; golden hashes of the per-tile history; geometry and rule-consistency checks (the stamped rules produce their own stamped geometry); existence of features across seeds; acceptance bands fitted to named seeds.
- What they do not assert: mass or volume conservation (the nearest is "continental cell count ≥ 99 % of initial", `tests/tectonics.rs:1172`); convergence under grid refinement or timestep halving; comparison with an analytic solution; anything about hydrology, sediment, climate, sea-level change, hotspots or islands.
- Five bars are parked as unconditional `#[ignore]` with measured failures recorded (`tests/tectonics.rs:1690`, `:1924`, `:2383`; `tests/uplift_relief.rs:624`, `:1629`). Most large-size tests are release-only.
- A large block of `uplift_relief.rs` tests fold spacing and fold fade, which the owner has decided to retire as a mechanism **[ASSUMPTION that the tests go with it]**.

Numerical-quality tests do exist, as unit tests of the components the design can reuse: analytic stream-power steady states (`erosion.rs:539`, `:548`), a manufactured solution with convergence order (`sheet/solver.rs:791`), thickness conservation (`sheet/transport.rs:115`), slab mass conservation (`slabs.rs:706`), crust volume conservation at a collision (`history.rs:6498`), mantle closed forms and golden kernels, and a flexure line-load check against a gFlex oracle (`crust/flexure.rs:694`).

**Reading.** The reusable numerics are the well-tested part. The rule stack is covered by regression and seed-fitted acceptance tests that pin behaviour rather than validate physics.

---

## 7. Against DESIGN.md §4 — state families

| State family | Today | Evidence |
|---|---|---|
| **Domain** | **Partial.** Seed, cell size, origin and grid dims exist per tile and per world; cache keys chain content hashes. No region/parent IDs, no shared interface IDs or fluxes, no simulation-time field, no domain mask beyond the crop. | `pipeline.rs:283-300`, `:590-651` [VERIFIED] |
| **Crust** | **Exists, richest family.** Plate id, crust type (binary), age, thickness, accumulated strain, shortening, fold direction, event references, orogeny type and age. No density or composition class beyond the binary type; the only thermal proxy is age. | `plates.rs:59-118` [VERIFIED-R]; `README.md:115` layer list [VERIFIED] |
| **Surface** | **Absent as state.** One elevation field, constructed at the end. No bedrock/sediment split, no sediment thickness. Erodibility exists as a derived class field. | `relief.rs:362-375` [VERIFIED]; `uplift.rs:1013-1025` [VERIFIED-R] |
| **Forcing** | **Partial.** Rigid plate velocities per step; a present-day uplift rate; dynamic topography and its rate. No precipitation, temperature, wind or sea-level history. Sea level is the constant 0 on the world. | `history.rs:2682-2686`, `region.rs:330` [VERIFIED] |
| **Hydrology** | **Absent from generation.** Receivers and drainage area exist only inside the diagnostics. No discharge, basin IDs, lake levels, outlets or channel graph. | `erosion.rs:119-129` [VERIFIED] |
| **Inland lake chemistry** | **Absent.** Enclosed below-sea patches get a cause label and a formula depth. | `crust.rs:616-714` [VERIFIED-R] |
| **Sediment** | **Absent.** Proxies only: scalar `cover`, an 80 m foreland-plain clamp, formula basin fill, shelf profile. No flux, no budget, no provenance. | `rules.rs:2449-2486` [VERIFIED]; `crust.rs:1384`, `:2058-2157` [VERIFIED-R] |
| **Interior/magmatism** | **Partial, more than the design assumes.** World-fixed plumes with birth time and flux, plate-carried volcano records with age, hotspot tracks, slab ledger. No melt flux partition, no volcanic volume accounting, no thermal subsidence beyond an age-linear drowning rule. | `features.rs:1-21`, `history.rs:2931-2941` [VERIFIED] |
| **Marine/coastal** | **Absent as process.** Bathymetry from an age–depth law plus stamped shelf and slope. No waves, tides, salinity, sediment class or coastal transport. | `crust.rs:726-794`, `:1371-1378` [VERIFIED-R] |
| **Gameplay water** | **Absent** in the stages. | — |
| **Habitat** | **Absent.** A `climate_band` scalar is stored per continent, "used from Phase 4". | `continent.rs:35-36` [VERIFIED] |
| **Geology history** | **Partial.** Event log with kinds, plate pairs, start/end times and peak rate; per-cell orogeny and deformation ages. No deposition ages or stratigraphic packages. | `rules.rs:188-361` [VERIFIED-R] |
| **Output and diagnostics** | **Exists, extensive** for the present model (measurement fields, reports). No accepted/rejected step records or residuals because there is no coordinator. | `history.rs:2150-2263` [VERIFIED-R] |

## 8. Against DESIGN.md §5 — subsections

| § | Topic | Exists | Partially exists | Absent |
|---|---|---|---|---|
| 5.1 | Fidelity F0/F1 | Time-resolved prescribed kinematics with persistent, advected crust fields. A reduced-order deformation operator (thin sheet). Flexure and isostasy kernels. | Crust thickness responds to convergence, extension, accretion — by stamped rules, with widths compressed about 4×. The thin sheet runs once after the history, not within it. Collision and arc have distinct footprints by rule. | Uplift emerging from a mechanical response during the history. Foreland flexure evolving in time. A surface that persists through the history. |
| 5.2 | Surface equations | `E = K·A^m·S^n` implicit solver with uplift term (drainage-area form, uniform runoff). | Threshold-slope relief limit standing in for hillslope processes. | Horizontal advection of the surface (`v_h·∇h`), discharge-based `Q`, glacial erosion, hillslope flux divergence, deposition, bedrock/sediment separation. |
| 5.3 | Coordinator | A fixed-step history loop with a per-step hook. A fixed-step erosion loop with a per-step correction hook (`erosion.rs:155-160`). | — | Adaptive dt, snapshot/commit/reject, sub-cycling, checkpoints, mass-budget validation, a shared clock between tectonics and surface. |
| 5.4 | Hydrology and sediment | Priority-flood routing, single-receiver, deterministic; drainage-area accumulation in stable order. | Pits routed over (erosion.rs) or filled (preview.rs) as a routing device only. Rift-basin spill levels by priority flood in `crust.rs`. | Depression hierarchy, explicit endorheic and spillway sinks, lakes, multi-receiver deltas, channel width/depth, any sediment supply/capacity/storage/export. |
| 5.4.1 | Terminal basins, salinity | — | Enclosed-water labelling with causes (`low_cause`) and inland seas kept above 10,000 km². | Hypsometry, water and solute budgets, evaporites — all of it. Salt flats are a listed deferred item. |
| 5.5 | Climate, glaciation, coast | — | A stored per-continent `climate_band` scalar. Stamped shelf, slope and coast roughness. | Temperature, lapse rate, orographic moisture, glaciers, sea-level history, wave or tide proxies. |
| 5.6 | Islands, plumes, magmatism | Multiple persistent world-fixed plumes; plates advected over them leave age-progressive volcano chains; arc volcanoes along trenches; microcontinent rifting; terrane accretion. | Plume sites are derived from slab-driven upwelling (kept away from slabs but not independent of the plate system) or hashed under the kinematic rules. Plumes do not drift. Edifices are stamped bells with age-linear drowning. Continental hotspot tracks are recorded but undrawn. | Melt estimation, conserved volcanic volume, thermal uplift swell tied to each plume's history, calderas, flood basalts, drowned/glacial archipelagos, carbonate islands. Islands, interiors and coasts are explicitly deferred post-POC. |
| 5.7 | Marine and coastal evolution | — | — | Everything. |

Deferral evidence: `.planning/STATE.md:403-420`, `.planning/PROJECT.md:212-213` **[VERIFIED-R]**. Notably the owner has already recorded "erosion inside the tectonic history (stream power plus isostatic rebound on the history grid)" as a Phase 3 research item (commit `1c0669f`, DEC-P25-40) — which is DESIGN §5.3 in one line.

---

## 9. Hard-wired assumptions that block the vision

| Assumption | Evidence | Label |
|---|---|---|
| **One continent per domain** (per-tile): one square per grid cell, strictly inside it; frame fixed to the largest fragment; forced final collision | `continent.rs:1-5`; `history.rs:7-16` | [VERIFIED] |
| **Closed box** (per-tile): edge inflow band of old ocean, edge fade to −5500 m, "open sea" = connected to the grid edge | `history.rs:77-78`; `crust.rs:59`, `:634-638` | [VERIFIED] / [VERIFIED-R] |
| **Doubly periodic square torus** (world): plates, composite, flexure, mantle, thin sheet, sampler | `torus.rs:1-6`; `params.rs:222-224` | [VERIFIED] |
| **Finite world**: playable width 100,000–400,000 blocks, snapped to 8–32 region cores; simulated domain 1.5× | `params.rs:213-218`, `:275-300` | [VERIFIED] |
| **Single playable window**: attractors, late centres and the crop all reference it | `history.rs:3005-3011`; `world_layout.rs:181-198` | [VERIFIED] / [VERIFIED-R] |
| **Land is a fixed share of the domain**: supercontinent = 55 % of cells; starting landmasses 1..=3 | `world_layout.rs:44`; `history_params.rs:166-174`, `:392` | [VERIFIED-R] / [VERIFIED] |
| **Grid sizes**: tile ≤ 2048 cells (map-file limit); world coarse grid ≤ 3072 and 2-3-5 smooth for the FFTs; sheet ≤ 1536 | `params.rs:79`, `:125-134`, `:222-224`; `tectonics.rs:229` | [VERIFIED] / [VERIFIED-R] |
| **Fixed cells**: 4.8 km tectonic, 800 m broad, 400 m detail as constants | `params.rs:199-209` | [VERIFIED] |
| **History length and step tied to domain width** | `history.rs:2845-2847`, `:2894-2895` | [VERIFIED] |
| **Velocities renormalised per step** to a cell displacement | `history.rs:1310-1314` | [VERIFIED] |
| **Plate ids u8** (≤ 16 per tile, ≤ 255 world); event ids u8/u16 | `history.rs:99-101`; `plates.rs:1185` | [VERIFIED] / [VERIFIED-R] |
| **Sea level constant**: datum parameter per tile, literal 0.0 on the world | `params.rs:47`; `region.rs:330` | [VERIFIED] |
| **No surface during the history; no bedrock/sediment split anywhere** | §7 | — |
| **Zone widths compressed ~4×** in the tectonic rules | `rules.rs:112-115` | [VERIFIED-R] |
| **Whole-grid tables** (zone depths, per-event widths) measured once over the finite world | `broad.rs:11-15` | [VERIFIED] |
| **Stateless regions**: bytes depend only on world position; nothing can cross a region border beyond the 102 km margin | `region.rs:17-21` | [VERIFIED] |
| **No uplift off plate-boundary zone codes** | `uplift.rs:896` | [VERIFIED-R] |
| **Coast = crust-type isoline plus stamps**; no coastal process | `broad.rs:419`, `:729` | [VERIFIED-R] |

The decisive one for DESIGN §3's regional hierarchy is the last-but-three: today's seamlessness is bought by statelessness. Drainage area, lakes and sediment flux are non-local by nature, so the design's parent-catchment and shared-interface protocol replaces this contract rather than extending it.

---

## 10. Quality as a foundation

**Strengths**
- Determinism discipline is consistent across every file read, with lint enforcement and bit-identity tests.
- The numerical kernels (erosion, sheet, transport, flexure, mantle, EDT) are small, layered, and tested against analytic or manufactured solutions.
- The plate carrier (body-frame rasters, deterministic gather, torus images) is a diffusion-free advection scheme with tests.
- Parameters, keys and cache contracts are explicit and versioned.

**Weaknesses**
- **Add-alongside debt.** Four mode axes, each bound by "legacy reproduces bit for bit". Rules carry branches for all of them; `BroadParams` and `HistoryParams` are stacks of plan-specific switches with conditional key hashing. Copied functions exist specifically so bytes cannot move (`crust.rs:1749-1751`).
- **Two paths, one of them a harness.** The per-tile `Stage` pipeline is what `PIPELINE`, the README and DESIGN.md describe, and what most integration tests cover; the world path is what ships.
- **Very large files** mixing concerns (`history.rs` 6786 lines, `rules.rs` 4758, `crust.rs` 3614), with diagnostics interleaved in engine structs.
- **Tuned-rule stack.** Relief, uplift and the crust stamps are heuristics tuned on named seeds, with long comments recording patched artefacts.
- **Stage coupling.** `rules.rs` ↔ `history.rs` circular imports; `history.rs` imports a constant from `uplift.rs`; `sheet` borrows `Lu` and `G` from `tectonics::mantle`; `region.rs` is tied to `broad.rs` internals.
- **Computed but unconsumed**: `basal_traction_pa`, the mantle surface-speed kernel, `uplift_rate_m_myr` / `uplift_age_myr` (reports only), hotspot tracks, epoch slots 1–4.

**What can serve as forcing or initialisation for a coupled backend (DESIGN F1)** **[PROPOSAL]**

| Need | Existing source |
|---|---|
| Plate id, rigid velocity field, crust age and type as functions of time | `plates.rs` gather + `Plate::velocity_at`, per step |
| Boundary kinematics (closing and shear rates, polarity, regime) | `history::classify`, `rules::trench_fronts`, regime `R`, `subduction::margin` |
| Event schedule | `Episodes` |
| Initial plates, crust, relict belts | `world_layout::layout` |
| Crustal thickening as a rate source | collision/arc/wedge rules, re-expressed as rates; or the thin sheet driven by prescribed face velocities |
| Mantle-driven vertical forcing through time | `SlabLedger` + `Mantle` snapshots (already 10 Myr cadence) |
| Plume positions, birth, flux | `PlumeRecord`, `Features` |
| Initial surface | `crust.rs` isostasy, Te and seafloor curves |
| Flexural response per step | `crust/flexure.rs` kernel with a generalised load |
| Fluvial incision and routing | `erosion.rs` |
| Conservative advection of a thickness-like field | `sheet/transport.rs` |
| Erodibility classes | `uplift.rs`, `world/erodibility.rs` |

The unsolved part is not any one operator. It is that the history's step is a displacement quantum with renormalised velocities, so before anything is coupled to it the history needs a physical clock on which rates mean what they say.

---

## 11. Where DESIGN.md is wrong, outdated, or duplicates existing work

### 11.1 Baseline errors (§2 and §5.1)

1. **"Endless ocean containing independently simulated finite continents"** describes the per-tile harness. The shipped path is one finite square world per seed on a torus, with several continents from a supercontinent break-up (`params.rs:174-235`, `world/mod.rs:408-457`) **[VERIFIED]**. The "one-continent/one-domain assumption" the design plans to remove incrementally is already gone from the live path; what remains is "one finite periodic world".
2. **`tectonics → crust → uplift → relief → erosion_preview`** is the per-tile `PIPELINE` only. The world path is history → cut → broad pass → regions and does not use the `Stage` trait.
3. **"`erosion_preview` is analytical and explicitly not the planned real erosion stage"** is true of `stages/preview.rs` and misses `erosion.rs`, a time-stepped implicit stream-power solver with tests, and `world/preview.rs`, which runs it on the world. The design's M1 first step ("implement and validate a deterministic toy surface-evolution solver; reproduce simple analytic … cases", §6.3 item 1) is substantially done.
4. **"Rigid kinematic plate histories; crust thickness, age, grain and boundary information"** omits the slab ledger, the layered Stokes mantle solve and dynamic topography, mantle-sited plumes with hotspot chains, the thin viscous sheet, the spectral flexure solver, and the proportional contact rule with a volume budget.
5. **"README default 50 m/block, 8-block cells (400 m)"** — the README says so, but the code default is 25 m/block and 16-block cells on both `main` and this branch (`params.rs:67-69`) **[VERIFIED]**. The 400 m cell is right.
6. **F0 "prescribed rigid plates and heuristic crust/relief fields"** is accurate for shipped terrain, but F1's first clause ("time-resolved prescribed plate kinematics") already exists, and "reduced-order crustal deformation" and "flexure/isostasy" exist as uncoupled components.
7. **§5.6 "At F1 prescribe anomaly trajectories … independently of plate edges"** is presented as new. Multiple world-fixed plumes with plate-carried age-progressive chains exist; what is new is drift, independence from slab geometry, melt and volume accounting, and continental expression.
8. **§2 "world.pin and cross-platform determinism CI, according to README"** — CI compares output manifests across six runners but runs no Rust tests or lints, and does not trigger on this branch **[VERIFIED-R]**.
9. **Risk table "Current branch differs from reviewed README"** — confirmed: 232 commits, and the entire world path, mantle, slabs, sheet and `erosion.rs` generation of work is invisible from the README's stage list.

### 11.2 Duplication, conflict and reuse

| Design proposal | Existing work | Relation |
|---|---|---|
| Toy surface solver with analytic tests (§6.3.1, §10 slice step 4) | `erosion.rs` + its five tests | **Reuse.** Extend rather than rewrite. |
| Priority-flood lake-aware routing (§5.4) | `erosion::route` (route-over), `preview::receivers` (Barnes fill), `crust::fill_rift_basins` (spill levels) | **Reuse and unify.** Three separate priority floods exist; none keeps a depression hierarchy. |
| Reduced-order deformation operator (§5.1), FNO deformation surrogate (§6.1) | `sheet/*` | **Reuse as the numerical reference** the design says must precede any surrogate. |
| Flexure and rebound once per macro-step (§5.3) | `crust/flexure.rs` | **Reuse**; the load definition and boundary policy change. |
| Mantle surrogate "research only" (§6.1) | `mantle.rs` | A cheap deterministic mantle response already ships; a surrogate would be replacing something that is not a bottleneck **[ASSUMPTION: no timing was measured here]**. |
| `EvolutionOperator::propose` + coordinator commit (§6.2) | `erosion::Correction` hook; `sheet::Frame` trait | **Compatible precedent**: both are caller-supplied per-step forcing with the loop keeping ownership of state. |
| Cache key with parent and boundary hashes (§8.1) | `pipeline::region_key` chaining world key, sidecar and broad-tile hashes | **Extend.** |
| Adaptive dt with reject/retry (§5.3) | Fixed equal steps everywhere; bit-identical outputs required | **Tension**, resolvable if step control is a deterministic function of state. |
| Finite macroregion with explicit ocean outlets as first migration (§3) | The finite world with an ocean border band is exactly this, on a torus | **Reuse as the M3b starting point**; the torus is the obstacle to adjacency. |
| "Preserve legacy independent-continent path for comparison" (§1) | The repo already carries per-tile, kinematic, legacy-contact and proportional variants under byte-identity pins | **Conflict with maintainability.** Adding a coupled backend as a fifth pinned variant compounds the debt in §10. Decide which variants survive before adding one. |
| Fold ridges and noise as refinement (§7.2 Baseline A) | `uplift/structure.rs` + `relief.rs` | The owner has already rejected fold texture as the source of ridges; do not carry it into Baseline A. |
| "Erosion inside the history" as M1/M2 | Owner's DEC-P25-40 defers exactly this to Phase 3 research, with "no height tuning before rivers" | **Aligned in direction, different in sequencing.** The planning system and DESIGN §10 need reconciling. |

---

## 12. Open questions for the owner

1. **Which configuration is the product baseline?** All-default (Physical + legacy contact, no thin sheet) or `--preset breathe` (proportional contact, sheet bodies, coast cut, relief cap)? Nothing in the JNI, mod or viewer sources sets the preset. The comparison baseline for M0 depends on the answer.
2. **Can the per-tile path be retired?** It is the harness for 111 integration tests and several pins, but it is also the source of roughly a third of `plates.rs` and a branch in every rule.
3. **Can the byte-identity pins on legacy and kinematic worlds be dropped** when the coupled backend starts? They are the reason functions are copied instead of shared.
4. **Torus or open regions?** Mantle, flexure, the FFT sheet path and the sampler are spectral or periodic by construction. Does the first coupled milestone stay on the finite torus world (cheap, reuses everything) and defer adjacency, or is shared-boundary adjacency a requirement from M1?
5. **What clock should the history run on?** Today the step is two cells of the fastest plate and velocities are renormalised each step. Coupling surface processes needs physical rates. Is changing this acceptable given it moves every world's bytes?
6. **Where does the surface live during the history?** On the plate body-frame rasters (advects for free, 4.8 km), or on a fixed grid remapped each step (DESIGN §5.3's "conservatively remap")? The first reuses `plates.rs`; the second needs a new conservative remap.
7. **Is the 4× width compression in the tectonic rules intended to survive** once VISION §5's explicit artistic scale transform exists? Two scale distortions in different layers will be hard to reason about.
8. **Should plumes become independent of slab geometry**, as DESIGN §5.6 says, or is the existing mantle-derived siting the preferred causal story?
9. **How do DEC-P25-40/41 (erosion in the history and islands deferred post-POC) relate to DESIGN §10's M1–M2?** Is the 02.8 POC still to be finished first as the "clean baseline"?
10. **Is the README's 50 m/block a stale number or an intended change** not yet made in code?
