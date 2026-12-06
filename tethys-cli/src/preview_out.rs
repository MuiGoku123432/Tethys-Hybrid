//! `tethys report --world --preview-out DIR` (plan 02.7-02, diagnostic only):
//! the coarse erosion preview (`tethys_engine::world::preview`) of the created
//! world, with the `preview` section's settings. `--preview-what-ifs` runs it
//! four times: off, background on, relict floor on, both on (each switch at
//! its section value, or its default when the section leaves it at 0).
//!
//! Prints one header line per run (grid, solver, relief limit, pin-back,
//! timing against the 2-minute budget), one line per setting, and the what-if
//! changes against off. Writes into DIR, per seed:
//! - `s<seed>_tectonic.f32` and `s<seed>_preview_<run>.f32` for the off and
//!   both runs: `TPRV`, layout u32 (1), side u32, cell metres f32, then
//!   side x side f32 heights, row-major, little-endian;
//! - `s<seed>_side_by_side.png`: the uneroded tectonic height on the preview
//!   grid, the preview, and the preview with both switches on, each the
//!   playable square at `MAP_PX` pixels;
//! - `s<seed>_crop_belt.png` and `s<seed>_crop_rift.png`: the same three, and
//!   the pits (red) and reversed reaches (orange) the pin-back created on the
//!   preview, over the window of `CROP_CELLS` cells holding the most land of
//!   the setting.
//!
//! Nothing here changes a world.

use std::path::Path;
use std::time::Instant;

use tethys_engine::params::Overrides;
use tethys_engine::report::uplift::SETTINGS;
use tethys_engine::world::World;
use tethys_engine::world::preview::{
    BACKGROUND_ON_M_MYR, CHANNEL_MIN_CELLS, CRATON, PIN_PASSES, Preview, PreviewInput,
    PreviewParams, RELICT, RELICT_FLOOR_ON_M_MYR, SMOOTH_PASSES, SettingPreview, WhatIf,
    run_preview,
};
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
/// `SETTINGS` index of collision and rift land, for the crops.
const COLLISION: usize = 0;
const RIFT: usize = 2;

/// Runs the preview of `world` and writes its files into `dir`.
pub fn write(
    world: &World,
    overrides: &Overrides,
    dir: &Path,
    what_ifs: bool,
    workers: usize,
) -> Result<(), String> {
    let p = PreviewParams::resolve(overrides).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let started = Instant::now();
    let input = PreviewInput::from_world(world, &p)?;
    let resample_s = started.elapsed().as_secs_f64();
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
    let mut runs: Vec<Preview> = Vec::new();
    for what_if in &variants {
        let t = Instant::now();
        let run = run_preview(&input, &p, what_if);
        let solve_s = t.elapsed().as_secs_f64();
        print_run(&input, &p, &run, resample_s, solve_s, workers);
        runs.push(run);
    }
    if let Some(off) = runs.iter().find(|r| r.what_if == WhatIf::OFF) {
        for run in runs.iter().filter(|r| r.what_if != WhatIf::OFF) {
            print_delta(off, run);
        }
    }

    let seed = world.config.spec.seed;
    let grid = input.grid;
    write_field(
        &dir.join(format!("s{seed}_tectonic.f32")),
        &input.height,
        grid.width,
        grid.spacing_m,
    )?;
    let shown: Vec<&Preview> = ["off", "both"]
        .iter()
        .filter_map(|name| runs.iter().find(|r| r.what_if.name() == *name))
        .collect();
    let shown = if shown.is_empty() {
        runs.iter().take(1).collect()
    } else {
        shown
    };
    for run in &shown {
        write_field(
            &dir.join(format!("s{seed}_preview_{}.f32", run.what_if.name())),
            &run.height,
            grid.width,
            grid.spacing_m,
        )?;
    }
    let side = grid.width;
    let shade = |h: &[f32]| render::hillshade(h, side as u32, side as u32, grid.spacing_m);
    let tectonic_shade = shade(&input.height);
    let shades: Vec<Vec<f32>> = shown.iter().map(|r| shade(&r.height)).collect();
    let mut panels = vec![panel(&input.height, &tectonic_shade, side)];
    panels.extend(
        shown
            .iter()
            .zip(&shades)
            .map(|(r, s)| panel(&r.height, s, side)),
    );
    save(
        &dir.join(format!("s{seed}_side_by_side.png")),
        &beside(&panels),
    )?;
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
                .map(|(r, s)| crop(&r.height, s, side, (x0, z0), None)),
        );
        crops.push(crop(
            &shown[0].height,
            &shades[0],
            side,
            (x0, z0),
            Some(&shown[0].pin_marks),
        ));
        let path = dir.join(format!("s{seed}_crop_{name}.png"));
        save(&path, &beside(&crops))?;
        println!(
            "preview crop {name}: preview cells x {x0}-{} z {z0}-{} ({:.0} km a side, the window \
             holding the most {} land); panels: tectonic, {}, then {} with the pin-back's pits \
             (red) and reversed reaches (orange) [{}]",
            x0 + CROP_CELLS - 1,
            z0 + CROP_CELLS - 1,
            CROP_CELLS as f64 * grid.spacing_m / 1000.0,
            SETTINGS[setting],
            shown
                .iter()
                .map(|r| r.what_if.name())
                .collect::<Vec<_>>()
                .join(", "),
            shown[0].what_if.name(),
            path.display()
        );
    }
    Ok(())
}

fn pct(k: usize, of: usize) -> f64 {
    100.0 * k as f64 / of.max(1) as f64
}

fn print_run(
    input: &PreviewInput,
    p: &PreviewParams,
    run: &Preview,
    resample_s: f64,
    solve_s: f64,
    workers: usize,
) {
    let g = input.grid;
    let total = resample_s + solve_s;
    let name = run.what_if.name();
    let step_m = run.limit_slope * g.spacing_m;
    println!(
        "preview {name}: {total:.1} s ({resample_s:.1} s resample, {solve_s:.1} s solver) on \
         {workers} workers, budget {BUDGET_S:.0} s: {}; grid {} x {} at {:.0} m ({} broad cells); \
         T {} Myr in {} steps; n {}, m {}, K {:.3} /Myr x erodibility; relief limit {:.0} m per \
         {} x {} window ({:.1} km): {:.1} deg, {:.0} m per step; background {} m/Myr on craton \
         and platform land, relict floor {} m/Myr; pin-back residual p90 {:.1} m [rate = the kept \
         active-epoch rate clamped at 0 (rift floors do not subside here), mean over the broad \
         cells; erodibility their geometric mean; sea and the grid edge are base level at 0 m; \
         pits routed over (priority flood), not filled; K so the reference active basin ({:.1} \
         km, Hack's law) reaches steady state in T / 2; pin-back: {} passes of correction by \
         {} passes of a {}-cell box ({:.0} km at half maximum), on land]",
        if total <= BUDGET_S { "within" } else { "OVER" },
        g.width,
        g.height,
        g.spacing_m,
        input.factor,
        p.interval_myr,
        p.steps,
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
        PIN_PASSES,
        SMOOTH_PASSES,
        run.smooth_box_cells,
        2.354_820_045
            * (SMOOTH_PASSES as f64 * ((run.smooth_box_cells.pow(2) - 1) as f64) / 12.0).sqrt()
            * g.spacing_m
            / 1000.0,
    );
    let land = run.all.cells;
    let rows =
        std::iter::once(("all land", &run.all)).chain(SETTINGS.iter().copied().zip(&run.settings));
    for (setting, s) in rows {
        print_setting(name, setting, s, land);
    }
}

fn print_setting(name: &str, setting: &str, s: &SettingPreview, land: usize) {
    println!(
        "preview {name}, {setting}: {:.1} % of land; touched by the switches {:.1} %; rate p50/p90 \
         {:.0}/{:.0} m/Myr; at the relief limit {:.1} %; 10 km relief p50/p90 tectonic {:.0}/{:.0} \
         m, preview {:.0}/{:.0} m; erosion over T p50/p90 {:.0}/{:.0} m ({:.0} % by the relief \
         limit); pin-back correction p10/p50/p90 {:.0}/{:.0}/{:.0} m; channel cells {}; pits \
         {} before, {} after, {} created ({} on channels, {:.2} % of channel cells); reversed \
         reaches {} routed over before, {} created ({} on channels, {:.2} % of channel cells); \
         put at or below sea level by the pin-back {:.2} %; active land at steady state {} of {} [shares of the setting's land; channel = drains \
         {CHANNEL_MIN_CELLS:.0} or more preview cells; pit = land below all 8 neighbours; \
         reversed = receiver higher than its donor; steady = last-step erosion at least 0.9 of \
         the rate]",
        pct(s.cells, land),
        pct(s.touched, s.cells),
        s.rate[0],
        s.rate[1],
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
    );
}

/// The what-if run's change against off on all land, cratons and platforms,
/// and relict belts.
fn print_delta(off: &Preview, run: &Preview) {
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
            "preview {} - off, {setting}: touched {:.1} % of the setting ({:.1} % of land); \
             erosion p50/p90 {:+.0}/{:+.0} m; 10 km relief p50/p90 {:+.0}/{:+.0} m; at the relief \
             limit {:+.1} points [differences of the two runs' quantiles]",
            run.what_if.name(),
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

/// The whole square at `MAP_PX` pixels, each the cell under its centre.
fn panel(height: &[f32], shade: &[f32], side: usize) -> render::Rgba {
    let mut pixels = Vec::with_capacity(MAP_PX * MAP_PX * 4);
    for pz in 0..MAP_PX {
        let z = (2 * pz + 1) * side / (2 * MAP_PX);
        for px in 0..MAP_PX {
            let i = z * side + (2 * px + 1) * side / (2 * MAP_PX);
            let c = shaded(height[i], shade[i]);
            pixels.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    render::Rgba {
        width: MAP_PX as u32,
        height: MAP_PX as u32,
        pixels,
    }
}

/// The `CROP_CELLS` window at `(x0, z0)`, each cell `CROP_SCALE` pixels; with
/// `marks`, land in grey and the pin-back's pits and reversed reaches in
/// colour.
fn crop(
    height: &[f32],
    shade: &[f32],
    side: usize,
    (x0, z0): (usize, usize),
    marks: Option<&[u8]>,
) -> render::Rgba {
    let px_side = CROP_CELLS * CROP_SCALE;
    let mut pixels = Vec::with_capacity(px_side * px_side * 4);
    for pz in 0..px_side {
        let z = z0 + pz / CROP_SCALE;
        for px in 0..px_side {
            let i = z * side + x0 + px / CROP_SCALE;
            let c = match marks {
                None => shaded(height[i], shade[i]),
                Some(m) if m[i] & 1 == 1 => PIT,
                Some(m) if m[i] & 2 == 2 => REVERSED,
                Some(_) if height[i] > 0.0 => {
                    let g = (180.0 * shade[i]).round() as u8;
                    [g, g, g]
                }
                Some(_) => shaded(height[i], shade[i]),
            };
            pixels.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    render::Rgba {
        width: px_side as u32,
        height: px_side as u32,
        pixels,
    }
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
