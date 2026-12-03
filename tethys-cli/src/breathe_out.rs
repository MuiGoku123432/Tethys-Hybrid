//! `tethys report --world --breathe-out DIR` (phase 02.6, diagnostic only):
//! renders of the world's continental crust on the wrapped domain with the
//! playable square and the planned and supercontinent centres marked, the
//! stall onsets as dots, and the four alternative cuts of
//! `report::cut_options` with their numbers. Nothing here changes a world.

use std::path::Path;

use tethys_engine::params::{COARSE_CELL_BLOCKS, WORLD_METRES_PER_BLOCK};
use tethys_engine::report::breathe::{
    Frame, Meeting, continental_land, converging, meeting, onset_point,
};
use tethys_engine::report::cut_options::{CutOption, cut_options, in_window};
use tethys_engine::world::World;
use tethys_engine::world::cut::{BORDER_BAND_BLOCKS, band_cells};
use tethys_render as render;

const OCEAN: [u8; 3] = [24, 44, 84];
const LAND: [u8; 3] = [206, 194, 160];
const BAND_LAND: [u8; 3] = [150, 120, 90];
const SLICED: [u8; 3] = [222, 64, 56];
const DROWNED: [u8; 3] = [110, 40, 40];
const SQUARE: [u8; 3] = [255, 255, 255];
const PLANNED: [u8; 3] = [255, 220, 40];
const SUPER: [u8; 3] = [240, 60, 220];
const DISPERSAL: [u8; 3] = [255, 150, 30];
const CONVERGENCE: [u8; 3] = [40, 220, 230];
const WRAPPED: [u8; 3] = [255, 30, 30];

/// An `n` x `n` image, north up (row z = domain z).
struct Canvas {
    n: usize,
    px: Vec<[u8; 3]>,
}

impl Canvas {
    fn new(n: usize) -> Canvas {
        Canvas {
            n,
            px: vec![OCEAN; n * n],
        }
    }

    fn set(&mut self, x: i64, z: i64, rgb: [u8; 3]) {
        let n = self.n as i64;
        self.px[(z.rem_euclid(n) * n + x.rem_euclid(n)) as usize] = rgb;
    }

    /// A cross of half-arm `r` at (x, z), wrapped.
    fn cross(&mut self, (x, z): (f64, f64), r: i64, rgb: [u8; 3]) {
        let (x, z) = (x as i64, z as i64);
        for d in -r..=r {
            for w in -1..=1 {
                self.set(x + d, z + w, rgb);
                self.set(x + w, z + d, rgb);
            }
        }
    }

    /// A filled disc of radius `r` at (x, z), wrapped.
    fn dot(&mut self, (x, z): (f64, f64), r: i64, rgb: [u8; 3]) {
        let (x, z) = (x as i64, z as i64);
        for dz in -r..=r {
            for dx in -r..=r {
                if dx * dx + dz * dz <= r * r {
                    self.set(x + dx, z + dz, rgb);
                }
            }
        }
    }

    /// The outline (2 px) of the `side` square whose north-west cell is
    /// `offset`, wrapped.
    fn square(&mut self, offset: (usize, usize), side: usize, rgb: [u8; 3]) {
        let (ox, oz, s) = (offset.0 as i64, offset.1 as i64, side as i64);
        for k in 0..s {
            for w in 0..2 {
                self.set(ox + k, oz + w, rgb);
                self.set(ox + k, oz + s - 1 - w, rgb);
                self.set(ox + w, oz + k, rgb);
                self.set(ox + s - 1 - w, oz + k, rgb);
            }
        }
    }

    fn write(&self, path: &Path) -> Result<(), String> {
        let img = render::Rgba {
            width: self.n as u32,
            height: self.n as u32,
            pixels: self
                .px
                .iter()
                .flat_map(|p| [p[0], p[1], p[2], 255])
                .collect(),
        };
        let png = render::encode_png(&img).map_err(|e| e.to_string())?;
        std::fs::write(path, png).map_err(|e| format!("cannot write {}: {e}", path.display()))
    }
}

/// Writes the renders and prints the cut options of `world` into `dir`.
pub fn write(world: &World, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let h = &world.history;
    let n = h.n;
    let seed = world.config.spec.seed;
    let geometry = &world.config.spec.geometry;
    let (ox, oz) = world.crop.offset_blocks;
    let offset = (
        (ox / COARSE_CELL_BLOCKS) as usize,
        (oz / COARSE_CELL_BLOCKS) as usize,
    );
    let side = geometry.coarse_cells() as usize;
    let frame = Frame::new(world.config.spec.salt, n, offset, side);
    let band = band_cells(BORDER_BAND_BLOCKS, COARSE_CELL_BLOCKS);
    let land = continental_land(h);
    let cell_km = COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0;
    let base = |canvas: &mut Canvas, offset: (usize, usize), side: usize| {
        for (c, &l) in land.iter().enumerate() {
            if l {
                let (_, in_band) = in_window(c, n, offset, side, band);
                canvas.px[c] = if in_band { BAND_LAND } else { LAND };
            }
        }
    };
    let marks = |canvas: &mut Canvas| {
        canvas.cross(frame.planned, 14, PLANNED);
        canvas.cross(h.supercontinent_centre, 14, SUPER);
    };

    let mut field = Canvas::new(n);
    base(&mut field, offset, side);
    field.square(offset, side, SQUARE);
    marks(&mut field);
    field.write(&dir.join(format!("s{seed}_continental.png")))?;

    let mut onsets = Canvas::new(n);
    base(&mut onsets, offset, side);
    onsets.square(offset, side, SQUARE);
    for o in &h.stall_onsets {
        let Some(at) = onset_point(o) else {
            continue;
        };
        let wrapped = o
            .blocker
            .as_ref()
            .and_then(|b| meeting(h.supercontinent_centre, &o.plate, b, n as f64))
            == Some(Meeting::Wrapped);
        let colour = if converging(o.t_myr, h) {
            CONVERGENCE
        } else {
            DISPERSAL
        };
        if wrapped {
            onsets.dot(at, 5, WRAPPED);
        }
        onsets.dot(at, 3, colour);
    }
    marks(&mut onsets);
    onsets.write(&dir.join(format!("s{seed}_onsets.png")))?;

    let options = cut_options(&land, n, cell_km, (offset, side, band));
    for (option, name) in options.iter().zip(["a", "b", "c", "d"]) {
        let Some(o) = option else {
            println!(
                "cut option ({name}): none [no window up to the domain side slices no continent]"
            );
            continue;
        };
        print_option(name, o, cell_km);
        let mut canvas = Canvas::new(n);
        base(&mut canvas, o.offset, o.side);
        let found = tethys_engine::report::breathe::continents(&land, n, cell_km);
        let sliced = sliced_continents(&found.id, n, o, band);
        for (c, &id) in found.id.iter().enumerate() {
            if id != u32::MAX && sliced[id as usize] {
                canvas.px[c] = if name == "c" { DROWNED } else { SLICED };
            }
        }
        canvas.square(o.offset, o.side, SQUARE);
        marks(&mut canvas);
        canvas.write(&dir.join(format!("s{seed}_cut_{name}.png")))?;
    }
    Ok(())
}

/// Which continents `o` slices: a cell in its window, not wholly inside its
/// inner square (`report::cut_options`).
fn sliced_continents(id: &[u32], n: usize, o: &CutOption, band: usize) -> Vec<bool> {
    let count = id
        .iter()
        .filter(|&&k| k != u32::MAX)
        .map(|&k| k as usize + 1)
        .max()
        .unwrap_or(0);
    let (mut touches, mut beyond_inner) = (vec![false; count], vec![false; count]);
    for (c, &k) in id.iter().enumerate() {
        if k == u32::MAX {
            continue;
        }
        let (inside, in_band) = in_window(c, n, o.offset, o.side, band);
        touches[k as usize] |= inside;
        beyond_inner[k as usize] |= !inside || in_band;
    }
    touches
        .iter()
        .zip(&beyond_inner)
        .map(|(&a, &b)| a && b)
        .collect()
}

fn print_option(name: &str, o: &CutOption, cell_km: f64) {
    println!(
        "cut option ({name}): {}; window {} cells ({:.0} km) a side at domain cell ({}, {}); {} \
         continents sliced, {} drowned; land {:.1} % of the window, submerged {:.1} % of its \
         continental crust; land spread middle {:.1} %, rim {:.1} %, ratio {:.2} [continental \
         crust of the history on the coarse cells; sliced: a continent of at least 40000 km2 \
         with a cell in the window, not wholly inside its inner square (inside the border band); \
         land = continental crust in the inner square, not drowned; submerged = in the band or \
         drowned, over the window's continental crust; middle = central square of half the \
         window's area; diagnostic only, today's cut unchanged]",
        o.note,
        o.side,
        o.side as f64 * cell_km,
        o.offset.0,
        o.offset.1,
        o.sliced,
        o.drowned,
        100.0 * o.land_share,
        100.0 * o.submerged_share,
        100.0 * o.middle,
        100.0 * o.rim,
        o.ratio()
    );
}
