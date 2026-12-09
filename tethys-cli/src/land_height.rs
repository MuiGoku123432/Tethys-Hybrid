//! How high the land stands, by setting, and where the height comes from
//! (DEC-P25-34, measure only). Printed by `tethys report --world
//! --preview-out DIR` beside the preview lines:
//!
//! - `land by setting, <field>`: per setting, its share of land, the median
//!   height, the shares below 500 m and 1,000 m and above 3 km (the 02.7
//!   close-out's measures), and its share of the land above 1,000 m;
//! - `land height parts, <setting>`: per setting, the crust thickness under
//!   the land (the history's, and the body the broad crust floated), its Airy
//!   height, the crust elevation the broad pass built before relief, what the
//!   relief stage and the relief cap added, and the share on a platform
//!   plateau;
//! - with `--height-variant NAME:SETS`, the broad pass run again on the same
//!   history and cut with the extra settings, and the same measures of its
//!   land beside this world's, with the median change on this world's land
//!   by setting.
//!
//! Land, settings and cells are those of the land-above-3-km line: 3.2 km
//! preview cells whose mean tectonic height is above 0 m, the setting from
//! the coarse history cell under the cell's centre. Nothing here changes a
//! world.

use std::time::Instant;

use tethys_engine::params::{COARSE_CELL_BLOCKS, Overrides};
use tethys_engine::report::uplift::SETTINGS;
use tethys_engine::stages::broad;
use tethys_engine::stages::crust::{RHO_C, RHO_M};
use tethys_engine::world::preview::PreviewInput;
use tethys_engine::world::{World, WorldConfig};

use crate::preview_out::{LandHeights, land_heights, pct};

/// Airy freeboard per metre of crust over the reference thickness.
const AIRY: f64 = (RHO_M - RHO_C) / RHO_M;
/// Platform-plateau strength at which a cell counts as on a plateau (the
/// report's `plateau` line counts land at 0.5 or more).
const PLATEAU_MIN: f32 = 0.5;

/// One `--height-variant`: a name and the settings laid over the world's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    pub name: String,
    pub sets: Vec<(String, String)>,
}

/// Parses `NAME:SECTION.FIELD=VALUE[,SECTION.FIELD=VALUE...]`.
pub fn parse_variant(raw: &str) -> Result<Variant, String> {
    let (name, rest) = raw
        .split_once(':')
        .filter(|(n, r)| !n.is_empty() && !r.is_empty())
        .ok_or_else(|| {
            format!("invalid --height-variant {raw:?}: expected NAME:SECTION.FIELD=VALUE[,...]")
        })?;
    let sets = rest
        .split(',')
        .map(|item| {
            item.split_once('=')
                .filter(|(p, _)| p.contains('.'))
                .map(|(p, v)| (p.to_owned(), v.to_owned()))
                .ok_or_else(|| {
                    format!("invalid --height-variant {raw:?}: {item:?} is not SECTION.FIELD=VALUE")
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Variant {
        name: name.to_owned(),
        sets,
    })
}

/// The mean of the broad-grid `field` (row-major, `cells` a side) over each
/// preview cell of `factor` x `factor` broad cells, the playable square
/// starting `apron` cells in, `side` preview cells a side: the same sum, in
/// the same order, as `PreviewInput`'s tectonic height.
pub fn preview_mean(
    field: &[f32],
    cells: usize,
    apron: usize,
    side: usize,
    factor: usize,
) -> Vec<f32> {
    let per_cell = (factor * factor) as f64;
    let mut out = Vec::with_capacity(side * side);
    for pz in 0..side {
        for px in 0..side {
            let mut h = 0.0f64;
            for bz in 0..factor {
                let row = (apron + pz * factor + bz) * cells + apron + px * factor;
                for v in &field[row..row + factor] {
                    h += f64::from(*v);
                }
            }
            out.push((h / per_cell) as f32);
        }
    }
    out
}

/// The coarse history cell under the centre of each preview cell, as
/// `PreviewInput` picks it for the setting.
fn coarse_cells(world: &World, side: usize, factor: usize) -> Vec<usize> {
    let cb = world.broad.spec.cell_blocks;
    let domain = world.config.spec.geometry.domain_blocks;
    let (ox, oz) = world.crop.offset_blocks;
    let hn = world.history.n;
    let coarse = |p: usize, offset: i64| {
        let span = factor as i64 * cb;
        let block = p as i64 * span + span / 2 + offset;
        (block.rem_euclid(domain) / COARSE_CELL_BLOCKS) as usize
    };
    let mut out = Vec::with_capacity(side * side);
    for pz in 0..side {
        let crow = coarse(pz, oz) * hn;
        for px in 0..side {
            out.push(crow + coarse(px, ox));
        }
    }
    out
}

/// The median of `v` (reordered), the mean of the two middle values for an
/// even count; NaN when empty.
fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    let mid = v.len() / 2;
    if v.len() % 2 == 1 {
        v[mid]
    } else {
        0.5 * (v[mid - 1] + v[mid])
    }
}

/// One setting's (or all land's) measures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SettingHeights {
    /// Share of all land, %.
    pub share: f64,
    pub heights: LandHeights,
    /// Share of the land above 1,000 m that is this setting's, %.
    pub of_high: f64,
}

/// All land, then each `SETTINGS` entry, on `height` over `land`.
pub fn by_setting(height: &[f32], land: &[bool], setting: &[u8]) -> Vec<SettingHeights> {
    let all = land.iter().filter(|&&l| l).count();
    let high = |of: &dyn Fn(usize) -> bool| {
        (0..height.len())
            .filter(|&i| land[i] && height[i] >= 1000.0 && of(i))
            .count()
    };
    let high_all = high(&|_| true);
    let mut out = vec![SettingHeights {
        share: pct(all, all),
        heights: land_heights(height, land),
        of_high: pct(high_all, high_all),
    }];
    for s in 0..SETTINGS.len() {
        let mine: Vec<bool> = land
            .iter()
            .zip(setting)
            .map(|(&l, &k)| l && usize::from(k) == s)
            .collect();
        let cells = mine.iter().filter(|&&m| m).count();
        out.push(SettingHeights {
            share: pct(cells, all),
            heights: land_heights(height, &mine),
            of_high: pct(high(&|i| mine[i]), high_all),
        });
    }
    out
}

fn names() -> impl Iterator<Item = &'static str> {
    std::iter::once("all land").chain(SETTINGS.iter().copied())
}

/// The `land by setting` line's body: one part per row of `rows`.
pub fn format_rows(rows: &[SettingHeights]) -> String {
    names()
        .zip(rows)
        .map(|(name, r)| {
            let h = &r.heights;
            format!(
                "{name} {:.1} % of land, median {:.0} m, below 500 m {:.1} %, below 1,000 m {:.1} \
                 %, above 3 km {:.1} %, {:.1} % of the land at or above 1,000 m",
                r.share, h.median_m, h.below_500, h.below_1000, h.above_3000, r.of_high
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Prints `land by setting, <which>` for `height` on `input`'s land.
pub fn print_by_setting(input: &PreviewInput, height: &[f32], which: &str) {
    let rows = by_setting(height, &input.land, &input.setting);
    println!(
        "land by setting, {which}: {} [3.2 km preview cells; land as for land above 3 km; setting \
         = the coarse history cell under the cell's centre, as in the preview lines]",
        format_rows(&rows)
    );
}

/// Prints the `land height parts` lines: per setting, what the height is
/// built from.
pub fn print_parts(world: &World, input: &PreviewInput) {
    let b = &world.broad;
    let cells = b.spec.cells as usize;
    let apron = (-b.spec.origin / b.spec.cell_blocks) as usize;
    let (side, factor) = (input.grid.width, input.factor);
    let elevation = preview_mean(&b.elevation, cells, apron, side, factor);
    let plateau = preview_mean(&b.plateau, cells, apron, side, factor);
    let coarse = coarse_cells(world, side, factor);
    let history = &world.history.present.thickness;
    let body: &[f64] = if b.body_thickness_m.is_empty() {
        history
    } else {
        &b.body_thickness_m
    };
    let reference = f64::from(world.config.broad.crust.reference_thickness_m);
    // The same resampling as the preview's: the broad height through it
    // must give the preview's tectonic height bit for bit.
    let same = preview_mean(&b.height, cells, apron, side, factor)
        .iter()
        .zip(&input.height)
        .filter(|(a, b)| a.to_bits() == b.to_bits())
        .count();
    println!(
        "land height parts: the broad height resampled here equals the preview's tectonic \
         height on {same} of {} preview cells [check of the resampling the parts and variants use]",
        input.height.len()
    );
    for (s, name) in names().enumerate() {
        let of = |i: usize| input.land[i] && (s == 0 || usize::from(input.setting[i]) + 1 == s);
        let mut cols: [Vec<f64>; 5] = Default::default();
        let (mut cells_n, mut on_plateau) = (0usize, 0usize);
        for i in (0..input.height.len()).filter(|&i| of(i)) {
            cells_n += 1;
            let c = coarse[i];
            cols[0].push(history[c] / 1000.0);
            cols[1].push(body[c] / 1000.0);
            cols[2].push(AIRY * (body[c] - reference));
            cols[3].push(f64::from(elevation[i]));
            cols[4].push(f64::from(input.height[i]) - f64::from(elevation[i]));
            if plateau[i] >= PLATEAU_MIN {
                on_plateau += 1;
            }
        }
        let [t_hist, t_body, airy, crust, relief] = cols.map(|mut v| median(&mut v));
        println!(
            "land height parts, {name}: crust thickness p50 {t_hist:.1} km in the history, \
             {t_body:.1} km floated (the belt body); its Airy height p50 {airy:.0} m; crust \
             elevation p50 {crust:.0} m; relief stage and relief cap p50 {relief:+.0} m; on a \
             platform plateau {:.1} % [land cells as in the land by setting line; thickness of \
             the coarse history cell under the centre; Airy height = (thickness - {:.0} m \
             reference) x (rho_m - rho_c) / rho_m = {AIRY:.3}, before flexure, mantle and the \
             crust stage's other terms; crust elevation = the broad crust (isostasy, flexure, \
             dynamic topography, swells, margin shoulders, platform plateau lift, rift floors and \
             shoulders, edifices) before the relief stage; relief = tectonic height minus crust \
             elevation (age smoothing, folds, noise, the relief cap); plateau = platform-plateau \
             strength {PLATEAU_MIN} or more]",
            pct(on_plateau, cells_n),
            reference,
        );
    }
}

/// Whether `v` makes the same history and cut as `base`: only the broad
/// pass may differ.
fn same_history(base: &WorldConfig, v: &WorldConfig) -> bool {
    base.spec == v.spec
        && base.map_bytes == v.map_bytes
        && base.tectonics_bytes == v.tectonics_bytes
        && base.physical_bytes == v.physical_bytes
        && base.history_bytes == v.history_bytes
        && base.cut_bytes == v.cut_bytes
}

/// Runs each variant's broad pass on `world`'s history and cut and prints
/// its land beside `input`'s.
pub fn print_variants(
    world: &World,
    overrides: &Overrides,
    input: &PreviewInput,
    variants: &[Variant],
) -> Result<(), String> {
    let b = &world.broad;
    let cells = b.spec.cells as usize;
    let apron = (-b.spec.origin / b.spec.cell_blocks) as usize;
    let (side, factor) = (input.grid.width, input.factor);
    let base_land = pct(input.land.iter().filter(|&&l| l).count(), input.land.len());
    for v in variants {
        let mut o = overrides.clone();
        for (path, raw) in &v.sets {
            o.set(path, raw)
                .map_err(|e| format!("--height-variant {}: {e}", v.name))?;
        }
        let mut config = WorldConfig::resolve(world.config.spec.seed, &o)
            .map_err(|e| format!("--height-variant {}: {e}", v.name))?;
        if !same_history(&world.config, &config) {
            return Err(format!(
                "--height-variant {}: changes the history or the cut; only broad-pass settings \
                 can be run on the same history",
                v.name
            ));
        }
        // The crust section also reaches the coast cut (its drowned necks):
        // say whether a world made with these settings would be cut
        // elsewhere. The variant is measured on this world's cut either way.
        let cut = if tethys_engine::world::crop_of(&world.history, &config) == world.crop {
            "same"
        } else {
            "moves (measured on this world's cut)"
        };
        // The kept uplift moves no height (`BroadParams::keep_uplift`).
        config.broad.keep_uplift = false;
        let started = Instant::now();
        let vb = broad::broad_pass(&config.spec, &world.history, &world.crop, &config.broad)
            .map_err(|e| format!("--height-variant {}: {e}", v.name))?;
        let seconds = started.elapsed().as_secs_f64();
        let height = preview_mean(&vb.height, cells, apron, side, factor);
        drop(vb);
        let land: Vec<bool> = height.iter().map(|&h| h > 0.0).collect();
        let own = by_setting(&height, &land, &input.setting);
        let on_base = by_setting(&height, &input.land, &input.setting);
        let sets = v
            .sets
            .iter()
            .map(|(p, r)| format!("{p}={r}"))
            .collect::<Vec<_>>()
            .join(" ");
        println!(
            "land height variant {} ({sets}): broad pass {seconds:.1} s; the cut {cut}; land {:.1} % of the \
             square (this world {base_land:.1} %); its own land: {} [the broad pass again on \
             this world's history and cut with these settings; land = its preview cells above 0 \
             m; settings from the same history]",
            v.name,
            pct(land.iter().filter(|&&l| l).count(), land.len()),
            format_rows(&own),
        );
        let changes = names()
            .enumerate()
            .zip(&on_base)
            .map(|((s, name), r)| {
                let mut d: Vec<f64> = (0..height.len())
                    .filter(|&i| {
                        input.land[i] && (s == 0 || usize::from(input.setting[i]) + 1 == s)
                    })
                    .map(|i| f64::from(height[i]) - f64::from(input.height[i]))
                    .collect();
                let h = &r.heights;
                format!(
                    "{name} change p50 {:+.0} m, median {:.0} m, below 500 m {:.1} %, below \
                     1,000 m {:.1} %, above 3 km {:.1} %",
                    median(&mut d),
                    h.median_m,
                    h.below_500,
                    h.below_1000,
                    h.above_3000
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        println!(
            "land height variant {}, on this world's land: {changes} [the same cells as this \
             world's land by setting line; change = the variant's height minus this world's, per \
             cell]",
            v.name
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variant_reads_its_name_and_settings() {
        let v = parse_variant("flat:rifts.shoulders=off,belts.strength=0.5").unwrap();
        assert_eq!(v.name, "flat");
        assert_eq!(
            v.sets,
            vec![
                ("rifts.shoulders".to_owned(), "off".to_owned()),
                ("belts.strength".to_owned(), "0.5".to_owned())
            ]
        );
        for bad in ["flat", ":a.b=1", "flat:", "flat:shoulders=off", "flat:a.b"] {
            assert!(parse_variant(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_preview_mean_averages_each_block_of_broad_cells_inside_the_apron() {
        // 6 x 6 broad cells, apron 1, two preview cells of 2 x 2 a side.
        let field: Vec<f32> = (0..36).map(|i| i as f32).collect();
        let m = preview_mean(&field, 6, 1, 2, 2);
        // Cell (0, 0) holds broad (1..3, 1..3): 7, 8, 13, 14.
        assert_eq!(m, vec![10.5, 12.5, 22.5, 24.5]);
    }

    #[test]
    fn settings_split_land_and_the_high_land_by_share() {
        // Settings: 0 collision, 4 craton or platform; one sea cell.
        let h = [3500.0, 1200.0, 400.0, 800.0, -100.0];
        let land = [true, true, true, true, false];
        let setting = [0, 4, 4, 4, 0];
        let rows = by_setting(&h, &land, &setting);
        assert_eq!(rows.len(), SETTINGS.len() + 1);
        assert!((rows[0].share - 100.0).abs() < 1e-9);
        assert!((rows[1].share - 25.0).abs() < 1e-9);
        assert!((rows[5].share - 75.0).abs() < 1e-9);
        // Two land cells are at or above 1,000 m: one collision, one craton.
        assert!((rows[1].of_high - 50.0).abs() < 1e-9);
        assert!((rows[5].of_high - 50.0).abs() < 1e-9);
        assert!((rows[5].heights.median_m - 800.0).abs() < 1e-9);
        assert!((rows[5].heights.below_500 - 100.0 / 3.0).abs() < 1e-9);
        // A setting with no land: no median, no shares.
        assert!(rows[3].heights.median_m.is_nan() && rows[3].share == 0.0);
        let text = format_rows(&rows);
        assert!(
            text.starts_with("all land 100.0 % of land, median 1000 m"),
            "{text}"
        );
    }

    #[test]
    fn the_median_of_an_even_count_is_the_mean_of_the_middle_two() {
        assert_eq!(median(&mut [3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&mut [4.0, 1.0, 3.0, 2.0]), 2.5);
        assert!(median(&mut []).is_nan());
    }
}
