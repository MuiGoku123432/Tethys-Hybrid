//! `tethys report --world --blocks-out DIR` (plan 02.8-02): per world, a
//! hillshade of one 1,024 x 1,024-block window per setting
//! (`s<seed>_blocks_<setting>.png`, the elevation colours under a north-west
//! sun at 25 m per block, from the surface the game builds) and
//! `s<seed>_blocks.csv` of every kept block window's numbers. Changes no
//! world.

use std::fmt::Write as _;
use std::path::Path;

use tethys_engine::column::ColumnSettings;
use tethys_engine::params::{DETAIL_CELL_BLOCKS, REGION_CORE_CELLS, WORLD_METRES_PER_BLOCK};
use tethys_engine::report::blocks::{self, BlockScale, BuiltRegions};
use tethys_engine::report::uplift::SETTINGS;
use tethys_engine::world::World;
use tethys_render as render;

/// Side of a hillshade window, blocks.
const SHADE_BLOCKS: usize = 1024;

/// Writes the window table and the hillshades of `scale` into `dir`.
pub fn write(world: &World, scale: &BlockScale, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let seed = world.config.spec.seed;
    let mut csv = String::from(
        "seed,window,region_x,region_z,block_x,block_z,setting,land_share,gentle_1_per_16,\
         gentle_2_per_16,relief_64_p50,relief_window,step_0,step_1,step_2,step_3_up,steepest,\
         relief_400,high_share\n",
    );
    for (k, w) in scale.windows.iter().enumerate() {
        writeln!(
            csv,
            "{seed},{k},{},{},{},{},{},{:.4},{:.4},{:.4},{:.1},{},{:.4},{:.4},{:.4},{:.4},{},{},{:.4}",
            w.region.0,
            w.region.1,
            w.at.0,
            w.at.1,
            SETTINGS[w.setting].replace(' ', "_"),
            w.land_share,
            w.gentle[0],
            w.gentle[1],
            w.relief_tile_p50,
            w.relief,
            w.steps[0],
            w.steps[1],
            w.steps[2],
            w.steps[3],
            w.steepest,
            w.cap_relief,
            w.high_share
        )
        .expect("string");
    }
    let path = dir.join(format!("s{seed}_blocks.csv"));
    std::fs::write(&path, csv).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!("blocks table: {}", path.display());

    let built = BuiltRegions::read(world, &scale.built).map_err(|e| e.to_string())?;
    let sea_y = ColumnSettings::default().sea_level_y - 1;
    let metres_per_block = ColumnSettings::default().vertical_m_per_block;
    let core = i64::from(REGION_CORE_CELLS) * DETAIL_CELL_BLOCKS;
    let margin = DETAIL_CELL_BLOCKS;
    for (s, name) in SETTINGS.iter().enumerate() {
        // The first kept window filed under this setting, widened about its
        // centre and held inside its region's core.
        let Some(w) = scale.windows.iter().find(|w| w.setting == s) else {
            println!("blocks hillshade, {name}: none (no window of this setting)");
            continue;
        };
        let half = (blocks::WINDOW_BLOCKS / 2) as i64;
        let side = SHADE_BLOCKS as i64;
        let corner = (i64::from(w.region.0) * core, i64::from(w.region.1) * core);
        let place =
            |at: i64, lo: i64| (at + half - side / 2).clamp(lo + margin, lo + core - margin - side);
        let origin = (place(w.at.0, corner.0), place(w.at.1, corner.1));
        let sq = built.square(world, w.region, origin, SHADE_BLOCKS);
        let metres: Vec<f32> = sq
            .surface_y
            .iter()
            .map(|&y| ((y - sea_y) as f64 * metres_per_block) as f32)
            .collect();
        let shade = render::hillshade(
            &metres,
            SHADE_BLOCKS as u32,
            SHADE_BLOCKS as u32,
            WORLD_METRES_PER_BLOCK,
        );
        let mut pixels = Vec::with_capacity(SHADE_BLOCKS * SHADE_BLOCKS * 4);
        for (&m, &f) in metres.iter().zip(&shade) {
            let c = render::elevation_colour(m);
            pixels.extend(c.iter().map(|&v| (f32::from(v) * f).round() as u8));
            pixels.push(255);
        }
        let image = render::Rgba {
            width: SHADE_BLOCKS as u32,
            height: SHADE_BLOCKS as u32,
            pixels,
        };
        let path = dir.join(format!("s{seed}_blocks_{}.png", name.replace(' ', "_")));
        let png = render::encode_png(&image).map_err(|e| e.to_string())?;
        std::fs::write(&path, png).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        println!(
            "blocks hillshade, {name}: {} [{SHADE_BLOCKS} blocks square from block ({}, {}) in \
             region ({}, {}), around window {} filed under this setting]",
            path.display(),
            origin.0,
            origin.1,
            w.region.0,
            w.region.1,
            scale
                .windows
                .iter()
                .position(|x| std::ptr::eq(x, w))
                .unwrap_or(0)
        );
    }
    Ok(())
}
