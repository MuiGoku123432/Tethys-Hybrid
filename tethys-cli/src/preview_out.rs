//! `tethys report --world --preview-out DIR` (plans 02.7-02 to 02.7-04,
//! diagnostic only): the coarse erosion preview
//! (`tethys_engine::world::preview`) of the created world, with the
//! `preview` section's settings and the erodibility the world kept: the
//! `erodibility` section's rule, applied in the broad pass (plan 02.7-04;
//! the classes by default under the proportional history).
//! `--preview-what-ifs` runs it four times: off, background on, relict
//! floor on, both on (each switch at its section value, or its default when
//! the section leaves it at 0). `--preview-compare-pins` first runs the off
//! run with each other pin-back (`preview.pin`: `post`, `loop`,
//! `loop_rebound`). `--preview-intervals` adds the
//! longer-interval what-if (switches off, the world's erodibility).
//!
//! Under `erodibility.rule=legacy` it prints the erodibility audit (legacy
//! rock types beside the classes by setting) and draws the classes; under
//! `classes` the kept field is the classes already and only the weakened
//! sutures are read back. Prints one header line per run (grid, solver,
//! relief limit, pin-back, timing against the 2-minute budget), one line
//! per setting, the quiet-rock erosion, the what-if changes against off,
//! and the pin-backs side by side. Writes into DIR, per seed:
//! - `s<seed>_tectonic.f32` and `s<seed>_preview_<run>.f32` for the runs
//!   shown: `TPRV`, layout u32 (1), side u32, cell metres f32, then side x
//!   side f32 heights, row-major, little-endian;
//! - `s<seed>_side_by_side.png`: the uneroded tectonic height on the preview
//!   grid, then the runs shown (the other pin-back's baseline with
//!   `--preview-compare-pins`, then the off and both runs), each the
//!   playable square at `MAP_PX` pixels;
//! - `s<seed>_crop_belt.png` and `s<seed>_crop_rift.png`: the same panels,
//!   the erodibility classes (legacy rule), and for each off run shown the
//!   pits (red) and reversed reaches (orange) left on its final surface,
//!   over the window of `CROP_CELLS` cells holding the most land of the
//!   setting;
//! - `s<seed>_classes.png` (legacy rule): the erodibility classes over the
//!   square;
//! - `s<seed>_intervals.png` with `--preview-intervals`: the base run and
//!   each longer interval;
//! - with `--preview-drainage`, for the off run: `s<seed>_eroded_<run>.f32`
//!   (the solver's surface before the pin-back, m) and
//!   `s<seed>_area_<run>.f32` (its drainage area, km2, routed by
//!   `erosion::route` from the same base level), and the inputs
//!   `s<seed>_rate.f32` (m/Myr) and `s<seed>_erodibility.f32`, in the same
//!   layout.
//!
//! Nothing here changes a world.

use std::path::Path;
use std::time::Instant;

use tethys_engine::column::ColumnSettings;
use tethys_engine::params::{Overrides, WORLD_METRES_PER_BLOCK};
use tethys_engine::report::uplift::SETTINGS;
use tethys_engine::world::World;
use tethys_engine::world::erodibility::{
    self, ALTERNATING, Audit, CLASS_BITS, CLASSES, CORE, CRATON as CRATON_CLASS, ClassShares,
    ErodibilityParams, LEGACY, MIXED, Rule, SOFT, WEAK_FAULT, WEAK_SUTURE,
};
use tethys_engine::world::preview::{
    BACKGROUND_ON_M_MYR, CHANNEL_MIN_CELLS, CRATON, PIN_PASSES, Pin, Preview, PreviewInput,
    PreviewParams, RELICT, RELICT_FLOOR_ON_M_MYR, SMOOTH_PASSES, SettingPreview, WhatIf,
    lowpass_bands, run_preview, run_preview_long,
};
use tethys_engine::world::relief_cap;
use tethys_engine::world::residual;
use tethys_render as render;

/// Pixels along each side of a whole-square panel.
const MAP_PX: usize = 1024;
/// Pixels between panels.
const GAP_PX: usize = 8;
/// Preview cells along each side of a crop, and pixels per cell.
const CROP_CELLS: usize = 96;
const CROP_SCALE: usize = 4;
/// The preview's budget per world on 4 workers, seconds (KINEMATIC-REPLAN 7.4 Q7).
const BUDGET_S: f64 = 120.0;
const GAP: [u8; 3] = [255, 255, 255];
const PIT: [u8; 3] = [230, 20, 20];
const REVERSED: [u8; 3] = [255, 150, 0];
/// Colours of the erodibility classes (`CLASSES` order) and of the weakened
/// sutures and fault zones.
const CLASS_COLOURS: [[u8; 3]; 6] = [
    [200, 200, 200],
    [96, 112, 160],
    [120, 60, 150],
    [190, 170, 110],
    [110, 170, 90],
    [225, 150, 70],
];
const SUTURE: [u8; 3] = [220, 30, 30];
const FAULT: [u8; 3] = [230, 60, 210];
const SEA: [u8; 3] = [24, 44, 96];
/// `SETTINGS` index of collision and rift land, for the crops.
const COLLISION: usize = 0;
const RIFT: usize = 2;

/// One preview run and what it took.
struct Run {
    label: String,
    preview: Preview,
    solve_s: f64,
}

/// Which runs the report makes beyond the base one.
#[derive(Debug, Clone, Copy, Default)]
pub struct Runs<'a> {
    /// Off, background, relict floor and both.
    pub what_ifs: bool,
    /// The longer intervals, Myr.
    pub intervals: &'a [f64],
    /// The off run with the other pin-back first, as the baseline.
    pub compare_pins: bool,
    /// Also the off run with the young-collision residual on the kept rate
    /// (plan 02.7-05).
    pub residual: bool,
    /// Also the off run's solver surface and drainage area (plan 02.7-05
    /// checks).
    pub drainage: bool,
    /// The land-height variants (DEC-P25-34): the broad pass again on the
    /// same history with extra settings.
    pub variants: &'a [crate::land_height::Variant],
}

/// Runs the preview of `world` and writes its files into `dir`.
pub fn write(
    world: &World,
    overrides: &Overrides,
    dir: &Path,
    asked: Runs,
    workers: usize,
) -> Result<(), String> {
    let Runs {
        what_ifs,
        intervals,
        compare_pins,
        residual: with_residual,
        drainage,
        variants: height_variants,
    } = asked;
    let p = PreviewParams::resolve(overrides).map_err(|e| e.to_string())?;
    // The erodibility the world kept (plan 02.7-04): its rule was applied in
    // the broad pass.
    let e = world.config.broad.erodibility.clone();
    if let Some(t) = intervals
        .iter()
        .find(|&&t| !(t > p.interval_myr && t <= 1000.0))
    {
        return Err(format!(
            "--preview-intervals: {t} Myr must be above preview.interval_myr ({}) and at most \
             1000",
            p.interval_myr
        ));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    // The preview runs with the kept field, the rule's. Under the legacy rule
    // the classes are measured beside it (the audit) and drawn; under the
    // classes rule the kept field is the classes, and only the weakening
    // flags and the class codes (which read no legacy value) are read back,
    // for the sutures and the fold bands.
    let started = Instant::now();
    let classes =
        erodibility::classes(world, &e).ok_or("this world kept no uplift: no erodibility")?;
    let classes_s = started.elapsed().as_secs_f64();
    // Plan 02.7-06: the fold bands low-passed before the preview cell's
    // geometric mean, so the 5 km bands do not alias into a hatch.
    let started = Instant::now();
    let [_, kept_k, _] = world
        .broad
        .uplift
        .as_ref()
        .and_then(|u| u.present())
        .ok_or("this world kept no uplift (legacy history): no preview")?;
    let bands: Vec<bool> = classes
        .flags
        .iter()
        .map(|f| f & CLASS_BITS == ALTERNATING)
        .collect();
    let sigma_cells = p.band_lowpass_km * 1000.0 / erodibility::broad_cell_m(world);
    let low_k = lowpass_bands(kept_k, &bands, world.broad.spec.cells as usize, sigma_cells);
    let mut input = PreviewInput::from_world_with(world, &p, Some(&low_k))?;
    let resample_s = started.elapsed().as_secs_f64();
    println!(
        "preview fold bands: log erodibility low-passed by a Gaussian of sigma {:.1} km ({:.1} \
         broad cells, truncated at 3 sigma) over the {} alternating broad cells ({:.1} % of the \
         broad grid) before the {} x {} geometric mean; 0 is off [plan 02.7-06: the 5 km fold \
         bands keep 13 % of their contrast, the 37 km stripes 96 %]",
        p.band_lowpass_km,
        sigma_cells,
        bands.iter().filter(|&&b| b).count(),
        100.0 * bands.iter().filter(|&&b| b).count() as f64 / bands.len().max(1) as f64,
        input.factor,
        input.factor
    );
    let flags = erodibility::preview_flags(world, &classes, input.factor, input.grid.width);
    input.suture = flags.iter().map(|f| f & WEAK_SUTURE != 0).collect();
    let drawn = e.rule == Rule::Legacy;
    if drawn {
        if let Some(audit) = erodibility::audit(world, &classes) {
            print_audit(&audit, &e, classes_s);
        }
    } else {
        print_kept_classes(&e);
    }
    let active = &input;
    let rule = match e.rule {
        Rule::Legacy => "legacy",
        Rule::Classes => "classes",
    };
    // The other pin-backs, each run (switches off) before the base runs.
    let others: Vec<Pin> = [Pin::Post, Pin::Loop, Pin::LoopRebound]
        .into_iter()
        .filter(|&q| q != p.pin)
        .collect();
    let compare_label = |pin: Pin| format!("{rule} off pin={}", pin.name());
    let off_label_of = |pin: Pin| {
        if pin == p.pin {
            format!("{rule} off")
        } else {
            compare_label(pin)
        }
    };

    let variants = if what_ifs {
        let on = |v: f64, default: f64| if v > 0.0 { v } else { default };
        let (bg, floor) = (
            on(p.background_m_per_myr, BACKGROUND_ON_M_MYR),
            on(p.relict_floor_m_per_myr, RELICT_FLOOR_ON_M_MYR),
        );
        vec![
            WhatIf::OFF,
            WhatIf {
                background_m_myr: bg,
                relict_floor_m_myr: 0.0,
            },
            WhatIf {
                background_m_myr: 0.0,
                relict_floor_m_myr: floor,
            },
            WhatIf {
                background_m_myr: bg,
                relict_floor_m_myr: floor,
            },
        ]
    } else {
        vec![WhatIf::of(&p)]
    };
    let mut runs: Vec<Run> = Vec::new();
    let mut run = |label: String, input: &PreviewInput, f: &dyn Fn(&PreviewInput) -> Preview| {
        let t = Instant::now();
        let preview = f(input);
        let solve_s = t.elapsed().as_secs_f64();
        print_run(&label, input, &p, &preview, resample_s, solve_s, workers);
        runs.push(Run {
            label,
            preview,
            solve_s,
        });
    };
    if compare_pins {
        for &pin in &others {
            let q = PreviewParams { pin, ..p.clone() };
            run(compare_label(pin), active, &|i| {
                run_preview(i, &q, &WhatIf::OFF)
            });
        }
    }
    for what_if in &variants {
        run(format!("{rule} {}", what_if.name()), active, &|i| {
            run_preview(i, &p, what_if)
        });
    }
    // Plan 02.7-05: the off run with the young-collision residual's fed
    // rates on the belts still in contact.
    if with_residual {
        let rp = residual::ResidualParams {
            collision: residual::Switch::On,
            ..world.config.broad.residual.clone()
        };
        let belts = residual::belt_residuals(&world.history, &rp, &|id| {
            residual::width_km(&world.broad.body_widths_km, &world.broad.band_widths_m, id)
        });
        for b in &belts {
            println!(
                "preview residual belt {}: in contact {:.0} Myr; closing {:.1} mm/yr drawn, {:.2} \
                 realised, {:.2} kept (share {:.3}); width {:.0} km; fed {:.0} m/Myr [closing = \
                 max(realised, ({} + ({} - {}) exp(-t / {} Myr)) x drawn); fed = kept closing x \
                 {} km of accreted crust / width, at most {:.0} m/Myr; width = the body's when \
                 belts.body built one, else both flanks of the uplift band]",
                b.event,
                b.contact_myr,
                b.nominal_mm_yr,
                b.realised_mm_yr,
                b.closing_mm_yr,
                rp.share(b.contact_myr),
                b.width_km,
                b.rate_m_myr,
                rp.old,
                rp.young,
                rp.old,
                rp.fade_myr,
                rp.accreted_km,
                rp.cap_m_myr
            );
        }
        let raised = active.with_residual(&belts);
        run(format!("{rule} residual"), &raised, &|i| {
            run_preview(i, &p, &WhatIf::OFF)
        });
    }
    // With the what-ifs the background is also run over each longer
    // interval (DEC-P25-20): it is below the active class, so quiet craton
    // and platform land is uplifted at it over the whole interval.
    let mut interval_ifs = vec![WhatIf::OFF];
    if what_ifs {
        interval_ifs.extend(
            variants
                .iter()
                .copied()
                .filter(|w| w.name() == "background"),
        );
    }
    for what_if in &interval_ifs {
        for &t in intervals {
            run(format!("{rule} {} {t} Myr", what_if.name()), active, &|i| {
                run_preview_long(i, &p, what_if, t)
            });
        }
    }
    // Plan 02.7-06: with the relief cap on, what it removed, and the off
    // run once more from the uncapped tectonic height (the capped height
    // plus what the cap removed), so one world gives both.
    let uncapped = relief_cap_report(world, &input);
    if let Some(u) = &uncapped {
        run(format!("{rule} uncapped"), u, &|i| {
            run_preview(i, &p, &WhatIf::OFF)
        });
    }
    print_summits(world, &input, "capped");
    if let Some(u) = &uncapped {
        print_summits(world, u, "uncapped");
    }
    // DEC-P25-34: how high the land stands by setting, and its parts.
    crate::land_height::print_by_setting(&input, &input.height, "tectonic");
    let off_run = runs.iter().find(|r| r.label == format!("{rule} off"));
    if let Some(r) = off_run {
        crate::land_height::print_by_setting(&input, &r.preview.height, "preview");
    }
    crate::land_height::print_parts(world, &input);
    // DEC-P25-35: the means, so the crust budget is visible.
    crate::land_height::print_means(world, &input, off_run.map(|r| r.preview.height.as_slice()));
    crate::land_height::print_variants(world, overrides, &input, height_variants)?;
    let base = |label: &str| runs.iter().find(|r| r.label == label);
    // Each what-if run against the rule's off run over the same interval.
    for r in runs
        .iter()
        .filter(|r| r.label.starts_with(rule) && r.preview.what_if != WhatIf::OFF)
    {
        if let Some(off) = base(&off_label(&r.label, &r.preview.what_if)) {
            print_delta(&off.preview, &r.preview, &r.label);
        }
    }
    if let (Some(off), Some(on)) = (
        base(&format!("{rule} off")),
        base(&format!("{rule} residual")),
    ) {
        print_delta(&off.preview, &on.preview, &format!("{rule} residual"));
        let active = |r: &Preview| pct(r.all.active, r.all.cells);
        let collision = |r: &Preview| {
            let s = &r.settings[tethys_engine::world::preview::COLLISION];
            pct(s.active, s.cells)
        };
        println!(
            "preview {rule} residual - off: land in the active class {:.1} -> {:.1} %, collision \
             land (in contact) in the active class {:.1} -> {:.1} % [rate at or above 1,000 \
             m/Myr, shares of land and of the setting's land]",
            active(&off.preview),
            active(&on.preview),
            collision(&off.preview),
            collision(&on.preview)
        );
    }
    // Each in-loop pin-back beside the post-step.
    if let Some(post) = base(&off_label_of(Pin::Post)) {
        for pin in [Pin::Loop, Pin::LoopRebound] {
            if let Some(other) = base(&off_label_of(pin)) {
                print_pins(
                    &post.preview,
                    &other.preview,
                    &format!("{rule} off pins post | {}", pin.name()),
                );
            }
        }
    }
    let total: f64 = resample_s + classes_s + runs.iter().map(|r| r.solve_s).sum::<f64>();
    println!(
        "preview timing: {total:.1} s for {} runs ({resample_s:.1} s resample, {classes_s:.1} s \
         erodibility classes and audit, solver {}) on {workers} workers [the 2-minute budget is \
         per run; this is all of them]",
        runs.len(),
        runs.iter()
            .map(|r| format!(
                "{} {:.1} s in {} steps",
                r.label, r.solve_s, r.preview.steps
            ))
            .collect::<Vec<_>>()
            .join(", ")
    );

    let seed = world.config.spec.seed;
    let grid = input.grid;
    write_field(
        &dir.join(format!("s{seed}_tectonic.f32")),
        &input.height,
        grid.width,
        grid.spacing_m,
    )?;
    if let Some(u) = &uncapped {
        write_field(
            &dir.join(format!("s{seed}_tectonic_uncapped.f32")),
            &u.height,
            grid.width,
            grid.spacing_m,
        )?;
    }
    // The square and crops show the other pin-back's baseline (with
    // --preview-compare-pins), then the rule's off and both runs; the
    // intervals render shows the rule's off run and the longer intervals.
    let mut shown: Vec<&Run> = Vec::new();
    if compare_pins {
        for &pin in &others {
            shown.extend(base(&compare_label(pin)));
        }
    }
    for name in ["off", "both", "residual"] {
        shown.extend(base(&format!("{rule} {name}")));
    }
    if shown.is_empty() {
        shown.extend(runs.first());
    }
    let long: Vec<&Run> = runs.iter().filter(|r| r.label.ends_with("Myr")).collect();
    for r in shown.iter().chain(&long) {
        write_field(
            &dir.join(format!("s{seed}_preview_{}.f32", r.label.replace(' ', "_"))),
            &r.preview.height,
            grid.width,
            grid.spacing_m,
        )?;
    }
    // The off run's solver surface and its drainage, routed from the same
    // base level as the solver routes (`erosion::route`).
    if drainage && let Some(r) = base(&format!("{rule} off")) {
        let label = r.label.replace(' ', "_");
        let z: Vec<f64> = r.preview.eroded.iter().map(|&v| f64::from(v)).collect();
        let routing = tethys_engine::erosion::route(&grid, &z, &input.fixed);
        let area: Vec<f32> = tethys_engine::erosion::accumulate(&grid, &routing)
            .iter()
            .map(|&a| (a / 1e6) as f32)
            .collect();
        write_field(
            &dir.join(format!("s{seed}_eroded_{label}.f32")),
            &r.preview.eroded,
            grid.width,
            grid.spacing_m,
        )?;
        write_field(
            &dir.join(format!("s{seed}_area_{label}.f32")),
            &area,
            grid.width,
            grid.spacing_m,
        )?;
        // The run's inputs on the preview grid: the rate (m/Myr) and the
        // erodibility multiplier.
        write_field(
            &dir.join(format!("s{seed}_rate.f32")),
            &input.rate,
            grid.width,
            grid.spacing_m,
        )?;
        write_field(
            &dir.join(format!("s{seed}_erodibility.f32")),
            &input.erodibility,
            grid.width,
            grid.spacing_m,
        )?;
    }
    let side = grid.width;
    let shade = |h: &[f32]| render::hillshade(h, side as u32, side as u32, grid.spacing_m);
    let tectonic_shade = shade(&input.height);
    let shades: Vec<Vec<f32>> = shown.iter().map(|r| shade(&r.preview.height)).collect();
    let mut panels = vec![panel(&input.height, &tectonic_shade, side)];
    panels.extend(
        shown
            .iter()
            .zip(&shades)
            .map(|(r, s)| panel(&r.preview.height, s, side)),
    );
    save(
        &dir.join(format!("s{seed}_side_by_side.png")),
        &beside(&panels),
    )?;
    println!(
        "preview side by side: panels tectonic, {} [pin-back per run: {}; the post-step makes \
         false lakes and reversed reaches, the loop corrects inside the steps]",
        shown
            .iter()
            .map(|r| r.label.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        shown
            .iter()
            .map(|r| r.preview.pin.name())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let class_colour = |i: usize| -> [u8; 3] {
        if !input.land[i] {
            return SEA;
        }
        let f = flags[i];
        let c = if f & WEAK_SUTURE != 0 {
            SUTURE
        } else if f & WEAK_FAULT != 0 {
            FAULT
        } else {
            CLASS_COLOURS[usize::from(f & CLASS_BITS).min(5)]
        };
        let s = 0.55 + 0.45 * tectonic_shade[i];
        c.map(|v| (f32::from(v) * s).round().min(255.0) as u8)
    };
    if drawn {
        save(
            &dir.join(format!("s{seed}_classes.png")),
            &panel_of(side, MAP_PX, class_colour),
        )?;
    }
    for (setting, name) in [(COLLISION, "belt"), (RIFT, "rift")] {
        let Some((x0, z0)) = densest(&input, setting) else {
            println!("preview crop {name}: none (no {} land)", SETTINGS[setting]);
            continue;
        };
        let mut crops = vec![crop(&input.height, &tectonic_shade, side, (x0, z0), None)];
        crops.extend(
            shown
                .iter()
                .zip(&shades)
                .map(|(r, s)| crop(&r.preview.height, s, side, (x0, z0), None)),
        );
        if drawn {
            crops.push(crop_of(side, (x0, z0), class_colour));
        }
        // The pits and reversed reaches left on each off run's final
        // surface (the pin-backs' comparison).
        let marked: Vec<usize> = (0..shown.len())
            .filter(|&k| shown[k].preview.what_if == WhatIf::OFF)
            .collect();
        for &k in &marked {
            crops.push(crop(
                &shown[k].preview.height,
                &shades[k],
                side,
                (x0, z0),
                Some(&shown[k].preview.pin_marks),
            ));
        }
        let path = dir.join(format!("s{seed}_crop_{name}.png"));
        save(&path, &beside(&crops))?;
        println!(
            "preview crop {name}: preview cells x {x0}-{} z {z0}-{} ({:.0} km a side, the window \
             holding the most {} land); panels: tectonic, {}{}, then {} with the pits (red) and \
             reversed reaches (orange) left on the final surface [{}]",
            x0 + CROP_CELLS - 1,
            z0 + CROP_CELLS - 1,
            CROP_CELLS as f64 * grid.spacing_m / 1000.0,
            SETTINGS[setting],
            shown
                .iter()
                .map(|r| r.label.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            if drawn {
                ", the erodibility classes"
            } else {
                ""
            },
            marked
                .iter()
                .map(|&k| shown[k].label.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            path.display()
        );
    }
    // One intervals render per switch set run over the longer intervals:
    // off, and the background with the what-ifs (DEC-P25-20).
    for (name, file) in [("off", "intervals"), ("background", "intervals_background")] {
        let prefix = format!("{rule} {name} ");
        let longer: Vec<&Run> = long
            .iter()
            .copied()
            .filter(|r| r.label.starts_with(&prefix))
            .collect();
        if longer.is_empty() {
            continue;
        }
        let mut intervals: Vec<&Run> = base(&format!("{rule} {name}")).into_iter().collect();
        intervals.extend(longer);
        let panels: Vec<render::Rgba> = intervals
            .iter()
            .map(|r| panel(&r.preview.height, &shade(&r.preview.height), side))
            .collect();
        save(&dir.join(format!("s{seed}_{file}.png")), &beside(&panels))?;
        println!(
            "preview {file}: panels {} [quiet land eroded (and lifted by any background) over the \
             whole interval, active belts uplifted over their own active time only; erodibility \
             held at the {} Myr run's; pin-back {}]",
            intervals
                .iter()
                .map(|r| r.label.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            p.interval_myr,
            p.pin.name()
        );
    }
    Ok(())
}

/// The label of the off run `label`'s what-if run is measured against: the
/// same rule and interval with the switches off (`classes background 30 Myr`
/// against `classes off 30 Myr`).
fn off_label(label: &str, what_if: &WhatIf) -> String {
    label.replacen(what_if.name(), "off", 1)
}

/// Block y of the surface at `metres` above sea on the default column
/// mapping (`tethys_engine::column`, about 5 m a block, sea surface y 64).
fn block_y(metres: f64) -> f64 {
    let c = ColumnSettings::default();
    f64::from(c.sea_level_y - 1) + (metres / c.vertical_m_per_block).floor()
}

/// Plan 02.7-06: with `relief.cap = on`, prints what the cap removed (over
/// the playable square at the broad cell, and by setting on the preview
/// grid) and returns `input` with the uncapped tectonic height (the capped
/// height plus the mean removed over each preview cell); `None` when the cap
/// is off.
fn relief_cap_report(world: &World, input: &PreviewInput) -> Option<PreviewInput> {
    let cap = &world.config.broad.relief_cap;
    let removed = &world.broad.relief_cap_removed;
    if cap.is_legacy() || removed.is_empty() {
        println!("relief cap: legacy (off) [relief.cap]");
        return None;
    }
    let broad = &world.broad;
    let cells = broad.spec.cells as usize;
    let apron = (-broad.spec.origin / broad.spec.cell_blocks) as usize;
    let n = world.config.spec.geometry.broad_cells() as usize;
    let mpc = erodibility::broad_cell_m(world);
    let s = relief_cap::summary(removed, &broad.height, cells, (apron, n), mpc);
    println!(
        "relief cap: on, {:.0} m per {:.0} km window above the body ({:.0} km), knee {:.0} m: \
         lowered {} of {} land broad cells ({:.2} %), removed p50/p90/max {:.0}/{:.0}/{:.0} m, \
         {:.1} km3; the cap in blocks: {:.0} blocks of height per {:.0} blocks across (about \
         {:.0} m a block up, {:.0} m a block across) [playable square, 800 m broad cells; \
         removed = height the cap took, never moved]",
        cap.cap_relief_m,
        cap.cap_window_m / 1000.0,
        cap.cap_body_m / 1000.0,
        cap.cap_knee_m,
        s.capped,
        s.land,
        pct(s.capped, s.land),
        s.removed[0],
        s.removed[1],
        s.removed[2],
        s.volume_km3,
        cap.cap_relief_m / ColumnSettings::default().vertical_m_per_block,
        cap.cap_window_m / WORLD_METRES_PER_BLOCK,
        ColumnSettings::default().vertical_m_per_block,
        WORLD_METRES_PER_BLOCK,
    );
    let side = input.grid.width;
    let f = input.factor;
    let mut out = input.clone();
    let mut by_setting = vec![(0usize, 0usize, Vec::new()); SETTINGS.len()];
    for pz in 0..side {
        for px in 0..side {
            let mut sum = 0.0f64;
            for bz in 0..f {
                let row = (apron + pz * f + bz) * cells + apron + px * f;
                sum += removed[row..row + f]
                    .iter()
                    .map(|&v| f64::from(v))
                    .sum::<f64>();
            }
            let i = pz * side + px;
            let mean = sum / (f * f) as f64;
            out.height[i] = (f64::from(out.height[i]) + mean) as f32;
            if input.land[i] {
                let e = &mut by_setting[usize::from(input.setting[i])];
                e.0 += 1;
                if mean > 0.0 {
                    e.1 += 1;
                    e.2.push(mean as f32);
                }
            }
        }
    }
    for (setting, (land, touched, mut m)) in SETTINGS.iter().zip(by_setting) {
        m.sort_by(f32::total_cmp);
        let q = |p: f64| {
            m.get(((m.len().max(1) - 1) as f64 * p).round() as usize)
                .copied()
                .unwrap_or(0.0)
        };
        println!(
            "relief cap, {setting}: {:.2} % of the setting's land preview cells lowered, mean \
             removed over them p50/p90/max {:.0}/{:.0}/{:.0} m [3.2 km preview cells]",
            pct(touched, land),
            q(0.5),
            q(0.9),
            m.last().copied().unwrap_or(0.0)
        );
    }
    Some(out)
}

/// Plan 02.7-06: summit heights of the tectonic height `input` (labelled
/// `which`) in metres and block y: the highest land on the 3.2 km preview
/// grid by setting (p99 and max) and at the 800 m broad cell (capped only).
fn print_summits(world: &World, input: &PreviewInput, which: &str) {
    let mut by: Vec<Vec<f32>> = vec![Vec::new(); SETTINGS.len() + 1];
    for (i, &h) in input.height.iter().enumerate() {
        if input.land[i] {
            by[0].push(h);
            by[1 + usize::from(input.setting[i])].push(h);
        }
    }
    let names = std::iter::once("all land").chain(SETTINGS.iter().copied());
    let parts: Vec<String> = names
        .zip(by.iter_mut())
        .map(|(name, v)| {
            v.sort_by(f32::total_cmp);
            let p99 = v
                .get(((v.len().max(1) - 1) as f64 * 0.99).round() as usize)
                .copied()
                .unwrap_or(0.0);
            let max = v.last().copied().unwrap_or(0.0);
            format!(
                "{name} p99 {p99:.0} m (y {:.0}), max {max:.0} m (y {:.0})",
                block_y(f64::from(p99)),
                block_y(f64::from(max))
            )
        })
        .collect();
    let mut broad_line = String::new();
    if which == "capped" {
        let b = &world.broad;
        let cells = b.spec.cells as usize;
        let apron = (-b.spec.origin / b.spec.cell_blocks) as usize;
        let n = world.config.spec.geometry.broad_cells() as usize;
        let mut land: Vec<f32> = (apron..apron + n)
            .flat_map(|z| (apron..apron + n).map(move |x| z * cells + x))
            .map(|i| b.height[i])
            .filter(|&h| h > 0.0)
            .collect();
        land.sort_by(f32::total_cmp);
        let q = |p: f64| {
            land.get(((land.len().max(1) - 1) as f64 * p).round() as usize)
                .copied()
                .unwrap_or(0.0)
        };
        let max = land.last().copied().unwrap_or(0.0);
        broad_line = format!(
            "; 800 m broad cells: p99 {:.0} m (y {:.0}), p99.9 {:.0} m (y {:.0}), max {max:.0} m \
             (y {:.0})",
            q(0.99),
            block_y(f64::from(q(0.99))),
            q(0.999),
            block_y(f64::from(q(0.999))),
            block_y(f64::from(max))
        );
    }
    println!(
        "summits, tectonic {which}: {}{broad_line} [3.2 km preview cells on land; y = sea surface y \
         63 + metres / 5, the default column mapping, build top y 2031]",
        parts.join("; ")
    );
}

pub(crate) fn pct(k: usize, of: usize) -> f64 {
    100.0 * k as f64 / of.max(1) as f64
}

/// How high the land stands on one height field (the 02.7 close-out,
/// DEC-P25-27), over the cells `land` marks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LandHeights {
    /// Median height of the land cells, m (the mean of the two middle
    /// values when the count is even); NaN with no land.
    pub(crate) median_m: f64,
    /// Land below 500 m, % of land.
    pub(crate) below_500: f64,
    /// Land below 1,000 m, % of land.
    pub(crate) below_1000: f64,
    /// Land above 3 km, % of land (DEC-P25-12).
    pub(crate) above_3000: f64,
}

/// The heights of `h` on the cells `land` marks: the same land and the same
/// strict thresholds as the land-above-3-km line.
pub(crate) fn land_heights(h: &[f32], land: &[bool]) -> LandHeights {
    let mut v: Vec<f32> = h
        .iter()
        .zip(land)
        .filter(|&(_, &l)| l)
        .map(|(&x, _)| x)
        .collect();
    let all = v.len();
    let count = |test: &dyn Fn(f32) -> bool| v.iter().filter(|&&x| test(x)).count();
    let (below_500, below_1000, above_3000) = (
        pct(count(&|x| x < 500.0), all),
        pct(count(&|x| x < 1000.0), all),
        pct(count(&|x| x > 3000.0), all),
    );
    let median_m = if all == 0 {
        f64::NAN
    } else {
        let mid = all / 2;
        let (lower, &mut upper, _) = v.select_nth_unstable_by(mid, f32::total_cmp);
        if all % 2 == 1 {
            f64::from(upper)
        } else {
            let below = lower.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            0.5 * (f64::from(below) + f64::from(upper))
        }
    };
    LandHeights {
        median_m,
        below_500,
        below_1000,
        above_3000,
    }
}

fn print_audit(a: &Audit, e: &ErodibilityParams, seconds: f64) {
    println!(
        "erodibility: rule {:?}; classes hard {} (cratons, platforms, collision cores), mixed {} \
         (arcs, terranes, rift shoulders, strike-slip zones), alternating {}-{} along the grain \
         (collision flanks, retro-arc belts; the fold ridge's phase, contrast by fabric), soft {} \
         (basin and rift fill, margin and foreland sediment); sutures and fault zones {}x softer \
         within {:.0} km; measured in {seconds:.1} s [land at the broad cell over the playable \
         square; the legacy rock type read back from the kept value]",
        e.rule,
        e.hard,
        e.mixed,
        e.band_hard,
        e.band_soft,
        e.soft,
        e.weak_factor,
        e.weak_half_width_m / 1000.0,
    );
    let rows =
        std::iter::once(("all land", &a.all)).chain(SETTINGS.iter().copied().zip(&a.settings));
    for (setting, s) in rows {
        print_shares(setting, s, a.all.cells);
    }
}

/// The kept erodibility under `erodibility.rule=classes`.
fn print_kept_classes(e: &ErodibilityParams) {
    println!(
        "erodibility: rule {:?}, applied in the broad pass (the kept uplift carries the classes): \
         hard {} (cratons, platforms, collision cores), mixed {} (arcs, terranes, rift \
         shoulders, strike-slip zones), alternating {}-{} along the grain (collision flanks, \
         retro-arc belts), soft {} (basin and rift fill, margin and foreland sediment); sutures \
         and fault zones within {:.0} km soften from the host belt's flank ({:.2} for a suture) \
         times {}, held to 1-3 and never harder than their class [no audit: the legacy field is \
         not kept under this rule]",
        e.rule,
        e.hard,
        e.mixed,
        e.band_hard,
        e.band_soft,
        e.soft,
        e.weak_half_width_m / 1000.0,
        e.flank(),
        e.weak_factor,
    );
}

fn print_shares(setting: &str, s: &ClassShares, land: usize) {
    let legacy = LEGACY
        .iter()
        .zip(&s.legacy)
        .map(|(n, &c)| format!("{n} {:.1}", pct(c, s.cells)))
        .collect::<Vec<_>>()
        .join(", ");
    let classes = [CRATON_CLASS, CORE, MIXED, ALTERNATING, SOFT]
        .iter()
        .map(|&k| {
            format!(
                "{} {:.1}",
                CLASSES[usize::from(k)],
                pct(s.classes[usize::from(k)], s.cells)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    println!(
        "erodibility {setting}: {:.1} % of land; legacy {legacy} %, K p10/p50/p90 \
         {:.2}/{:.2}/{:.2}; classes {classes} %, weakened suture {:.1} %, fault {:.1} %, K \
         p10/p50/p90 {:.2}/{:.2}/{:.2}; legacy disagrees with the class list on {:.1} %",
        pct(s.cells, land),
        s.legacy_k[0],
        s.legacy_k[1],
        s.legacy_k[2],
        pct(s.suture, s.cells),
        pct(s.fault, s.cells),
        s.classes_k[0],
        s.classes_k[1],
        s.classes_k[2],
        pct(s.disagree, s.cells),
    );
}

fn print_run(
    label: &str,
    input: &PreviewInput,
    p: &PreviewParams,
    run: &Preview,
    resample_s: f64,
    solve_s: f64,
    workers: usize,
) {
    let g = input.grid;
    let total = resample_s + solve_s;
    let step_m = run.limit_slope * g.spacing_m;
    println!(
        "preview {label}: {total:.1} s ({resample_s:.1} s resample, {solve_s:.1} s solver) on \
         {workers} workers, budget {BUDGET_S:.0} s: {}; grid {} x {} at {:.0} m ({} broad cells); \
         T {} Myr in {} steps ({} solver calls); n {}, m {}, K {:.3} /Myr x erodibility; relief \
         limit {:.0} m per {} x {} window ({:.1} km): {:.1} deg, {:.0} m per step; background {} \
         m/Myr on craton and platform land, relict floor {} m/Myr; pin-back residual p90 {:.1} m \
         [rate = the kept active-epoch rate clamped at 0 (rift floors do not subside here), mean \
         over the broad cells; erodibility their geometric mean; sea and the grid edge are base \
         level at 0 m; pits routed over (priority flood), not filled; K so the reference active \
         basin ({:.1} km, Hack's law) reaches steady state in {} Myr / 2; pin-back: {} passes of \
         correction by {} passes of a {}-cell box ({:.0} km at half maximum), on land]",
        if total <= BUDGET_S { "within" } else { "OVER" },
        g.width,
        g.height,
        g.spacing_m,
        input.factor,
        run.interval_myr,
        run.steps,
        run.segments,
        p.n,
        p.m,
        run.k_base_per_myr,
        p.relief_10km_m,
        run.window_cells,
        run.window_cells,
        run.window_cells as f64 * g.spacing_m / 1000.0,
        run.limit_slope.atan().to_degrees(),
        step_m,
        run.what_if.background_m_myr,
        run.what_if.relict_floor_m_myr,
        run.pin_residual_p90,
        tethys_engine::world::preview::REF_BASIN_M / 1000.0,
        p.interval_myr,
        PIN_PASSES,
        SMOOTH_PASSES,
        run.smooth_box_cells,
        2.354_820_045
            * (SMOOTH_PASSES as f64 * ((run.smooth_box_cells.pow(2) - 1) as f64) / 12.0).sqrt()
            * g.spacing_m
            / 1000.0,
    );
    println!(
        "preview {label}, pin-back {}: largest 10 km window relief {:.0} m in the solver, {:.0} m \
         at the end; smoothed difference p50/p99 {:.1}/{:.1} m on land [{}]",
        run.pin.name(),
        run.window_relief_max_solver,
        run.window_relief_max,
        run.all.smoothed_diff[0],
        run.all.smoothed_diff[1],
        match run.pin {
            Pin::Post => "post: the correction once after the run",
            Pin::Loop => {
                "loop: the post-step's correction of each step's surface added after the step's \
                 relief limit, before the next step's routing and incision; the solver's surface \
                 is the end before the last step's correction"
            }
            Pin::LoopRebound => {
                "loop_rebound: the loop's correction, lowering freely but raising by at most \
                 rho_c / rho_m (0.848) of the step's net lowering smoothed over the pin-back's \
                 window; the body is not held where erosion outruns uplift"
            }
        }
    );
    println!(
        "preview {label}, quiet rock: craton and platform land with no uplift erodes p50/p90 \
         {:.1}/{:.1} m/Myr over the {} Myr [erosion over the interval / interval; the real range \
         is 5-50 m/Myr]",
        run.quiet_m_myr[0], run.quiet_m_myr[1], run.interval_myr
    );
    // Plan 02.7-05 (DEC-P25-12, 21): the share of land above 3 km, judged
    // after erosion.
    let above = |h: &[f32]| land_heights(h, &input.land).above_3000;
    println!(
        "preview {label}, land above 3 km: tectonic {:.1} %, preview {:.1} %, the solver's \
         surface before the pin-back {:.1} % of land [land = preview cells whose mean tectonic \
         height is above 0 m; target 5-15 % of land, judged after erosion (DEC-P25-12)]",
        above(&input.height),
        above(&run.height),
        above(&run.eroded)
    );
    // The 02.7 close-out (DEC-P25-27): how high the land stands, on the same
    // land and fields as the line above.
    let (t, e) = (
        land_heights(&input.height, &input.land),
        land_heights(&run.height, &input.land),
    );
    println!(
        "preview {label}, how high the land stands: tectonic median {:.0} m, below 500 m {:.1} \
         %, below 1,000 m {:.1} %; preview median {:.0} m, below 500 m {:.1} %, below 1,000 m \
         {:.1} % of land [land as for land above 3 km; tectonic = the uneroded height, preview \
         = after the erosion preview]",
        t.median_m, t.below_500, t.below_1000, e.median_m, e.below_500, e.below_1000
    );
    let land = run.all.cells;
    let rows =
        std::iter::once(("all land", &run.all)).chain(SETTINGS.iter().copied().zip(&run.settings));
    for (setting, s) in rows {
        print_setting(label, setting, s, land);
    }
}

fn print_setting(label: &str, setting: &str, s: &SettingPreview, land: usize) {
    println!(
        "preview {label}, {setting}: {:.1} % of land; touched by the switches {:.1} %; rate \
         p50/p90 {:.0}/{:.0} m/Myr; U/K p50/p90 {:.0}/{:.0} m/Myr, mean {:.1}; U/K-relief rank correlation on uplifted land \
         {:.2}; at the relief limit \
         {:.1} %; 10 km relief p50/p90 tectonic {:.0}/{:.0} m, preview {:.0}/{:.0} m; erosion over \
         T p50/p90 {:.0}/{:.0} m ({:.0} % by the relief limit); pin-back correction p10/p50/p90 \
         {:.0}/{:.0}/{:.0} m; channel cells {}; pits {} before, {} after, {} created ({} on \
         channels, {:.2} % of channel cells); reversed reaches {} routed over before, {} created \
         ({} on channels, {:.2} % of channel cells); put at or below sea level by the pin-back \
         {:.2} %; active land at steady state {} of {}; in the lowest third of local relief {:.1} \
         %; suture cells {}, of them in the lowest third {} ({:.1} %); pits left on channels {} \
         ({:.2} % of channel cells; {} before the correction); reversed reaches left {} ({} on \
         channels, {:.2} % of channel cells); smoothed difference p50/p99 {:.1}/{:.1} m; relief \
         limit removed {:.0} m, the in-loop correction raised {:.0} m and tectonic uplift {:.0} m \
         per cell over the run [shares of the setting's land; channel = drains {CHANNEL_MIN_CELLS:.0} or more preview \
         cells; pit = land below all 8 neighbours; reversed = receiver (of the solver's surface) \
         higher than its donor; created = by the correction (post-step, or the loop's last \
         step); left = on the final surface; steady = last-step erosion at least 0.9 of the \
         rate; lowest third = below a third of the 10 km window's range]",
        pct(s.cells, land),
        pct(s.touched, s.cells),
        s.rate[0],
        s.rate[1],
        s.u_over_k[0],
        s.u_over_k[1],
        s.u_over_k_mean,
        s.uk_relief_rho,
        pct(s.at_limit, s.cells),
        s.relief_tectonic[0],
        s.relief_tectonic[1],
        s.relief_preview[0],
        s.relief_preview[1],
        s.erosion[0],
        s.erosion[1],
        100.0 * s.limit_share,
        s.correction[0],
        s.correction[1],
        s.correction[2],
        s.channel,
        s.pits_before,
        s.pits_after,
        s.pits_created,
        s.pits_created_channel,
        pct(s.pits_created_channel, s.channel),
        s.reversed_before,
        s.reversed_created,
        s.reversed_created_channel,
        pct(s.reversed_created_channel, s.channel),
        pct(s.drowned, s.cells),
        s.active_steady,
        s.active,
        pct(s.low_third, s.cells),
        s.suture,
        s.suture_low_third,
        pct(s.suture_low_third, s.suture),
        s.pits_after_channel,
        pct(s.pits_after_channel, s.channel),
        s.pits_before_channel,
        s.reversed_after,
        s.reversed_after_channel,
        pct(s.reversed_after_channel, s.channel),
        s.smoothed_diff[0],
        s.smoothed_diff[1],
        s.limit_removed_sum / s.cells.max(1) as f64,
        s.correction_up_sum / s.cells.max(1) as f64,
        s.uplift_sum / s.cells.max(1) as f64,
    );
}

/// The post-step and the in-loop pin-back of the same run side by side
/// (plan 02.7-04), by setting.
fn print_pins(post: &Preview, looped: &Preview, label: &str) {
    let rows = std::iter::once(("all land", &post.all, &looped.all)).chain(
        SETTINGS
            .iter()
            .copied()
            .zip(post.settings.iter().zip(&looped.settings))
            .map(|(n, (a, b))| (n, a, b)),
    );
    for (setting, a, b) in rows {
        // The relief limit's extra removal under the loop, against the
        // height the in-loop correction added: the correction the limit
        // took back.
        let fought = if b.correction_up_sum > 0.0 {
            100.0 * (b.limit_removed_sum - a.limit_removed_sum) / b.correction_up_sum
        } else {
            0.0
        };
        println!(
            "preview {label}, {setting}: channel cells {} | {}; pits on channels \
             {:.2} % created, {:.2} % left | {:.2} % left ({:+} beyond the post run's solver's own); \
             reversed reaches on channels {:.2} % created, {:.2} % left | {:.2} % left; drowned \
             {:.2} | {:.2} %; smoothed difference p50/p99 {:.1}/{:.1} | {:.1}/{:.1} m; 10 km relief \
             p50/p90 {:.0}/{:.0} | {:.0}/{:.0} m; at the relief limit {:.1} | {:.1} %; erosion over \
             T p50/p90 {:.0}/{:.0} | {:.0}/{:.0} m; correction p50/p90 {:.0}/{:.0} | {:.0}/{:.0} m; \
             relief limit removed {:.0} | {:.0} m per cell; the limit took back {fought:.1} % of the \
             in-loop correction; in-loop raise {:.0} m against tectonic uplift {:.0} m per cell \
             [shares of channel cells; left = on the final surface; the loop's \
             correction is summed over its steps]",
            a.channel,
            b.channel,
            pct(a.pits_created_channel, a.channel),
            pct(a.pits_after_channel, a.channel),
            pct(b.pits_after_channel, b.channel),
            b.pits_after_channel as i64 - a.pits_before_channel as i64,
            pct(a.reversed_created_channel, a.channel),
            pct(a.reversed_after_channel, a.channel),
            pct(b.reversed_after_channel, b.channel),
            pct(a.drowned, a.cells),
            pct(b.drowned, b.cells),
            a.smoothed_diff[0],
            a.smoothed_diff[1],
            b.smoothed_diff[0],
            b.smoothed_diff[1],
            a.relief_preview[0],
            a.relief_preview[1],
            b.relief_preview[0],
            b.relief_preview[1],
            pct(a.at_limit, a.cells),
            pct(b.at_limit, b.cells),
            a.erosion[0],
            a.erosion[1],
            b.erosion[0],
            b.erosion[1],
            a.correction[1],
            a.correction[2],
            b.correction[1],
            b.correction[2],
            a.limit_removed_sum / a.cells.max(1) as f64,
            b.limit_removed_sum / b.cells.max(1) as f64,
            b.correction_up_sum / b.cells.max(1) as f64,
            b.uplift_sum / b.cells.max(1) as f64,
        );
    }
}

/// The what-if run's change against off on all land, cratons and platforms,
/// and relict belts.
fn print_delta(off: &Preview, run: &Preview, label: &str) {
    for (setting, a, b) in [
        ("all land", &off.all, &run.all),
        (
            SETTINGS[CRATON],
            &off.settings[CRATON],
            &run.settings[CRATON],
        ),
        (
            SETTINGS[RELICT],
            &off.settings[RELICT],
            &run.settings[RELICT],
        ),
    ] {
        println!(
            "preview {label} - off, {setting}: touched {:.1} % of the setting ({:.1} % of land); \
             erosion p50/p90 {:+.0}/{:+.0} m; 10 km relief p50/p90 {:+.0}/{:+.0} m; at the relief \
             limit {:+.1} points [differences of the two runs' quantiles]",
            pct(b.touched, b.cells),
            pct(b.touched, run.all.cells),
            b.erosion[0] - a.erosion[0],
            b.erosion[1] - a.erosion[1],
            b.relief_preview[0] - a.relief_preview[0],
            b.relief_preview[1] - a.relief_preview[1],
            pct(b.at_limit, b.cells) - pct(a.at_limit, a.cells),
        );
    }
}

fn write_field(path: &Path, height: &[f32], side: usize, spacing_m: f64) -> Result<(), String> {
    let mut bytes = Vec::with_capacity(16 + height.len() * 4);
    bytes.extend_from_slice(b"TPRV");
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&(side as u32).to_le_bytes());
    bytes.extend_from_slice(&(spacing_m as f32).to_le_bytes());
    bytes.extend(height.iter().flat_map(|h| h.to_le_bytes()));
    std::fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!("preview field: {}", path.display());
    Ok(())
}

fn shaded(height: f32, shade: f32) -> [u8; 3] {
    let c = render::elevation_colour(height);
    c.map(|v| (f32::from(v) * shade).round() as u8)
}

/// The whole square at `px` pixels, each the colour of the cell under its
/// centre.
fn panel_of(side: usize, px: usize, colour: impl Fn(usize) -> [u8; 3]) -> render::Rgba {
    let mut pixels = Vec::with_capacity(px * px * 4);
    for pz in 0..px {
        let z = (2 * pz + 1) * side / (2 * px);
        for pxi in 0..px {
            let c = colour(z * side + (2 * pxi + 1) * side / (2 * px));
            pixels.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    render::Rgba {
        width: px as u32,
        height: px as u32,
        pixels,
    }
}

/// The whole square at `MAP_PX` pixels in the elevation colours.
fn panel(height: &[f32], shade: &[f32], side: usize) -> render::Rgba {
    panel_of(side, MAP_PX, |i| shaded(height[i], shade[i]))
}

/// The `CROP_CELLS` window at `(x0, z0)`, each cell `CROP_SCALE` pixels of
/// its colour.
fn crop_of(
    side: usize,
    (x0, z0): (usize, usize),
    colour: impl Fn(usize) -> [u8; 3],
) -> render::Rgba {
    let px_side = CROP_CELLS * CROP_SCALE;
    let mut pixels = Vec::with_capacity(px_side * px_side * 4);
    for pz in 0..px_side {
        let z = z0 + pz / CROP_SCALE;
        for px in 0..px_side {
            let c = colour(z * side + x0 + px / CROP_SCALE);
            pixels.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    render::Rgba {
        width: px_side as u32,
        height: px_side as u32,
        pixels,
    }
}

/// The `CROP_CELLS` window at `(x0, z0)` in the elevation colours; with
/// `marks`, land in grey and the pin-back's pits and reversed reaches in
/// colour.
fn crop(
    height: &[f32],
    shade: &[f32],
    side: usize,
    at: (usize, usize),
    marks: Option<&[u8]>,
) -> render::Rgba {
    crop_of(side, at, |i| match marks {
        None => shaded(height[i], shade[i]),
        Some(m) if m[i] & 1 == 1 => PIT,
        Some(m) if m[i] & 2 == 2 => REVERSED,
        Some(_) if height[i] > 0.0 => {
            let g = (180.0 * shade[i]).round() as u8;
            [g, g, g]
        }
        Some(_) => shaded(height[i], shade[i]),
    })
}

/// Panels of equal height side by side, `GAP_PX` apart.
fn beside(panels: &[render::Rgba]) -> render::Rgba {
    let h = panels.iter().map(|p| p.height).max().unwrap_or(0) as usize;
    let w = panels.iter().map(|p| p.width as usize).sum::<usize>()
        + GAP_PX * panels.len().saturating_sub(1);
    let mut pixels = vec![255u8; w * h * 4];
    for row in 0..h {
        for x in 0..w {
            let at = (row * w + x) * 4;
            pixels[at..at + 3].copy_from_slice(&GAP);
        }
    }
    let mut x0 = 0;
    for p in panels {
        let pw = p.width as usize;
        for row in 0..p.height as usize {
            let src = &p.pixels[row * pw * 4..(row + 1) * pw * 4];
            let at = (row * w + x0) * 4;
            pixels[at..at + pw * 4].copy_from_slice(src);
        }
        x0 += pw + GAP_PX;
    }
    render::Rgba {
        width: w as u32,
        height: h as u32,
        pixels,
    }
}

fn save(path: &Path, image: &render::Rgba) -> Result<(), String> {
    let png = render::encode_png(image).map_err(|e| e.to_string())?;
    std::fs::write(path, png).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!("preview render: {}", path.display());
    Ok(())
}

/// The top-left cell of the `CROP_CELLS` window holding the most land of
/// `setting` (ties to the lower index); `None` when there is none.
fn densest(input: &PreviewInput, setting: usize) -> Option<(usize, usize)> {
    let side = input.grid.width;
    if side < CROP_CELLS {
        return None;
    }
    let mut sum = vec![0u32; (side + 1) * (side + 1)];
    for z in 0..side {
        for x in 0..side {
            let i = z * side + x;
            let hit = u32::from(input.land[i] && usize::from(input.setting[i]) == setting);
            sum[(z + 1) * (side + 1) + x + 1] =
                hit + sum[z * (side + 1) + x + 1] + sum[(z + 1) * (side + 1) + x]
                    - sum[z * (side + 1) + x];
        }
    }
    let at = |x: usize, z: usize| sum[z * (side + 1) + x];
    let mut best: Option<((usize, usize), u32)> = None;
    for z in 0..=side - CROP_CELLS {
        for x in 0..=side - CROP_CELLS {
            let count = at(x + CROP_CELLS, z + CROP_CELLS) + at(x, z)
                - at(x + CROP_CELLS, z)
                - at(x, z + CROP_CELLS);
            if count > 0 && best.is_none_or(|(_, b)| count > b) {
                best = Some(((x, z), count));
            }
        }
    }
    best.map(|(xz, _)| xz)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 02.7 close-out: the median and the shares read only land cells,
    /// with strict thresholds, and the median of an even count is the mean
    /// of the two middle values.
    #[test]
    fn land_heights_read_only_land_with_strict_thresholds() {
        // Sea cells (false) are deep or high so a leak would show.
        let h = [
            -4000.0, 100.0, 499.0, 500.0, 999.0, 9000.0, 1000.0, 2500.0, 3000.0, 3500.0,
        ];
        let land = [false, true, true, true, true, false, true, true, true, true];
        let s = land_heights(&h, &land);
        // Land: 100, 499, 500, 999, 1000, 2500, 3000, 3500 (eight cells).
        assert!((s.median_m - 999.5).abs() < 1e-9, "{s:?}");
        assert!((s.below_500 - 25.0).abs() < 1e-9, "{s:?}");
        assert!((s.below_1000 - 50.0).abs() < 1e-9, "{s:?}");
        assert!((s.above_3000 - 12.5).abs() < 1e-9, "{s:?}");
        // An odd count takes the middle value; no land gives NaN and 0 %.
        let odd = land_heights(&h[1..4], &land[1..4]);
        assert_eq!(odd.median_m, 499.0);
        let none = land_heights(&h, &[false; 10]);
        assert!(none.median_m.is_nan() && none.below_500 == 0.0 && none.above_3000 == 0.0);
    }

    #[test]
    fn a_what_if_run_is_measured_against_off_over_its_own_interval() {
        let bg = WhatIf {
            background_m_myr: BACKGROUND_ON_M_MYR,
            relict_floor_m_myr: 0.0,
        };
        assert_eq!(
            off_label("classes background 30 Myr", &bg),
            "classes off 30 Myr"
        );
        assert_eq!(off_label("legacy background", &bg), "legacy off");
        assert_eq!(
            off_label("classes off 100 Myr", &WhatIf::OFF),
            "classes off 100 Myr"
        );
    }
}
