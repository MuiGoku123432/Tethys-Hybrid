//! `tethys report --world --uplift-out DIR` (plan 02.7-01, diagnostic only):
//! two maps of the playable square from the uplift the broad pass kept, about
//! `MAP_PX` pixels a side, each pixel the broad cell under its centre: land
//! coloured by rate class (`s<seed>_rate.png`) and by erodibility
//! (`s<seed>_erodibility.png`), sea in one colour. Nothing here changes a
//! world.

use std::path::Path;

use tethys_engine::report::uplift::rate_bin;
use tethys_engine::world::World;
use tethys_render as render;

/// Pixels along each side of a map.
const MAP_PX: usize = 1024;
const SEA: [u8; 3] = [24, 44, 84];
/// Exactly 0 m/Myr, apart from the 0-5 bin.
const ZERO: [u8; 3] = [140, 140, 140];
/// One colour per `report::uplift::RATE_BINS` bin: below 0, 0-5 (not 0),
/// background, 30-50, moderate, 300-1,000, active, 5,000 or more.
const RATE_COLOURS: [[u8; 3]; 8] = [
    [120, 170, 220],
    [205, 205, 205],
    [165, 215, 140],
    [215, 225, 120],
    [245, 200, 80],
    [240, 140, 50],
    [215, 40, 40],
    [150, 20, 120],
];
/// Erodibility on a log scale from 0.1 (hard) through 1 (plain) to 10 (soft).
const HARD: [u8; 3] = [50, 90, 175];
const PLAIN: [u8; 3] = [240, 240, 235];
const SOFT: [u8; 3] = [150, 90, 40];

/// Writes the rate-class and erodibility maps of `world` into `dir`; a world
/// that kept no uplift (a legacy history) writes nothing.
pub fn write(world: &World, dir: &Path) -> Result<(), String> {
    let Some([rate, erodibility, _]) = world.broad.uplift.as_ref().and_then(|u| u.present()) else {
        println!("uplift maps: none (this world kept no uplift: legacy history)");
        return Ok(());
    };
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let broad = &world.broad;
    let cells = broad.spec.cells as usize;
    let apron = (-broad.spec.origin / broad.spec.cell_blocks) as usize;
    let n = world.config.spec.geometry.broad_cells() as usize;
    let map = |colour: &dyn Fn(usize) -> [u8; 3]| {
        let mut pixels = Vec::with_capacity(MAP_PX * MAP_PX * 4);
        for pz in 0..MAP_PX {
            let z = apron + (2 * pz + 1) * n / (2 * MAP_PX);
            for px in 0..MAP_PX {
                let i = z * cells + apron + (2 * px + 1) * n / (2 * MAP_PX);
                let c = if broad.height[i] > 0.0 {
                    colour(i)
                } else {
                    SEA
                };
                pixels.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        render::Rgba {
            width: MAP_PX as u32,
            height: MAP_PX as u32,
            pixels,
        }
    };
    let rate_map = map(&|i| {
        if rate[i] == 0.0 {
            ZERO
        } else {
            RATE_COLOURS[rate_bin(rate[i])]
        }
    });
    let k_map = map(&|i| {
        let t = f64::from(erodibility[i]).log10().clamp(-1.0, 1.0);
        let (from, to, s) = if t < 0.0 {
            (PLAIN, HARD, -t)
        } else {
            (PLAIN, SOFT, t)
        };
        std::array::from_fn(|c| {
            (f64::from(from[c]) + s * (f64::from(to[c]) - f64::from(from[c]))).round() as u8
        })
    });
    let seed = world.config.spec.seed;
    for (name, image) in [("rate", rate_map), ("erodibility", k_map)] {
        let path = dir.join(format!("s{seed}_{name}.png"));
        let png = render::encode_png(&image).map_err(|e| e.to_string())?;
        std::fs::write(&path, png).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        println!("uplift map: {}", path.display());
    }
    Ok(())
}
