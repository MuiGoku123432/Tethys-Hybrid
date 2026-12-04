//! `tethys report --world --breathe-out DIR` (phase 02.6, diagnostic only):
//! renders of the world's continental crust on the wrapped domain with the
//! playable square and the planned and supercontinent centres marked, the
//! stall onsets as dots, the land against the far seam (opposite the
//! supercontinent's centre) with the plates that end stalled, and the four
//! alternative cuts of `report::cut_options` with their numbers, a continent
//! counted as land above sea level. Nothing here changes a world.

use std::path::Path;

use tethys_engine::params::{COARSE_CELL_BLOCKS, WORLD_METRES_PER_BLOCK};
use tethys_engine::report::breathe::{
    Frame, Meeting, continental_land, converging, end_plates, meeting, onset_point, seam_ring,
};
use tethys_engine::report::cut_options::{CutOption, cut_options, in_window};
use tethys_engine::stages::tectonics::late::PairClass;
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
/// Land above sea level by far-seam ring, from the supercontinent's centre
/// out to the far seam.
const RINGS: [[u8; 3]; 4] = [
    [120, 200, 120],
    [200, 210, 110],
    [235, 160, 70],
    [230, 70, 70],
];
/// Continental crust below sea level (shelves), any ring.
const SHELF: [u8; 3] = [60, 80, 110];
const SEAM: [u8; 3] = [255, 255, 0];
const STALLED_END: [u8; 3] = [20, 20, 20];
const MOVING_END: [u8; 3] = [250, 250, 250];
/// The boundary map (plan 02.6-07): present plate boundaries by the
/// relative motion across them, over dimmed land (`late::PairClass` order).
const PAIR_COLOURS: [[u8; 3]; 4] = [
    [235, 50, 40],
    [40, 200, 240],
    [250, 210, 40],
    [150, 150, 150],
];
const DIM_LAND: [u8; 3] = [120, 112, 92];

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

    /// The far seam of `centre`: the two wrapped lines half the side away on
    /// each axis, 3 px wide.
    fn seam(&mut self, centre: (f64, f64), rgb: [u8; 3]) {
        let n = self.n as i64;
        let half = 0.5 * self.n as f64;
        let (sx, sz) = ((centre.0 + half) as i64, (centre.1 + half) as i64);
        for k in 0..n {
            for w in -1..=1 {
                self.set(sx + w, k, rgb);
                self.set(k, sz + w, rgb);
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

/// Writes the renders and prints the cut options of `world` into `dir`;
/// `sea_land` is the history's land above sea level on the coarse domain
/// (`stages::broad::domain_land_above_sea`).
pub fn write(world: &World, sea_land: &[bool], dir: &Path) -> Result<(), String> {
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

    // Where the land ends up against the far seam: land above sea level by
    // ring, shelves dim, the far seam yellow, the plates stalled at the end
    // black dots and the moving ones white, at their continental centroids.
    let centres = &h.dispersal_centres[..];
    let mut seam = Canvas::new(n);
    for (c, (&above, &crust)) in sea_land.iter().zip(&land).enumerate() {
        let at = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
        if above {
            seam.px[c] = RINGS[seam_ring(centres, at, n)];
        } else if crust {
            seam.px[c] = SHELF;
        }
    }
    // With one centre the far seam is its two opposite lines; with several
    // the last ring (red) is the farthest ground and each centre is crossed.
    if let [centre] = centres {
        seam.seam(*centre, SEAM);
    } else {
        for &centre in centres {
            seam.cross(centre, 10, SEAM);
        }
    }
    seam.square(offset, side, SQUARE);
    for p in end_plates(h) {
        let Some(at) = p.centroid else {
            continue;
        };
        seam.dot(at, 9, if p.stalled { MOVING_END } else { STALLED_END });
        seam.dot(at, 6, if p.stalled { STALLED_END } else { MOVING_END });
    }
    marks(&mut seam);
    seam.write(&dir.join(format!("s{seed}_far_seam.png")))?;

    // The boundary map: every present plate boundary coloured by the
    // relative motion across it (converging red, diverging cyan, sliding
    // yellow, still grey), 3 px wide, over dimmed land above sea level.
    let mut pairs = Canvas::new(n);
    for (c, &above) in sea_land.iter().enumerate() {
        if above {
            pairs.px[c] = DIM_LAND;
        } else if land[c] {
            pairs.px[c] = SHELF;
        }
    }
    if h.present_pairs.len() == n * n {
        for (c, &code) in h.present_pairs.iter().enumerate() {
            for edge in [code & 0xf, code >> 4] {
                if let Some(class) = PairClass::from_code(edge) {
                    let at = ((c % n) as f64 + 0.5, (c / n) as f64 + 0.5);
                    pairs.dot(at, 1, PAIR_COLOURS[class as usize - 1]);
                }
            }
        }
    }
    pairs.square(offset, side, SQUARE);
    marks(&mut pairs);
    pairs.write(&dir.join(format!("s{seed}_pairs.png")))?;
    write_fields(world, &dir.join(format!("s{seed}_fields.bin")))?;

    // The world's own cut (plan 02.6-08): land above sea level over the
    // domain, dimmed outside the playable square; inside it the land the
    // border keeps, and in dark red the land it drowns (the coarse structural
    // elevation pulled toward the abyss by the crop's taper, as the broad
    // pass pulls it).
    let elevation =
        tethys_engine::stages::broad::domain_structural_elevation_m(h, &world.config.broad.crust)
            .ok_or("the world domain is not 2-3-5 smooth")?;
    let floor = -tethys_engine::stages::crust::ABYSS_DEPTH_M;
    let playable = geometry.playable_blocks;
    let cell = COARSE_CELL_BLOCKS as f64;
    let mut cut = Canvas::new(n);
    for (c, &above) in sea_land.iter().enumerate() {
        let lx = (c % n + n - offset.0) % n;
        let lz = (c / n + n - offset.1) % n;
        let inside = lx < side && lz < side;
        cut.px[c] = if !inside {
            if above {
                DIM_LAND
            } else if land[c] {
                SHELF
            } else {
                OCEAN
            }
        } else {
            let t = world
                .crop
                .taper(playable, (lx as f64 + 0.5) * cell, (lz as f64 + 0.5) * cell);
            let e = elevation[c];
            let after = e + (floor - e) * t;
            match (above, after > 0.0) {
                (true, true) => LAND,
                (true, false) => DROWNED,
                _ if land[c] => SHELF,
                _ => OCEAN,
            }
        };
    }
    // Under another rule than today's (plan 02.6-09): today's window in
    // yellow and, under the coast rule, its other ranking's window in cyan
    // (breakup first's under plan 02.6-10's `fused`), under the world's own
    // square (white).
    if !world.config.cut.is_legacy() {
        use tethys_engine::world::cut_rule::{CoastRank, CutRule};
        let today = tethys_engine::world::cut_choice(h, &world.config, sea_land, CutRule::Legacy);
        cut.square(today.offset, side, PLANNED);
        if world.config.cut.rule == CutRule::Coast {
            let other = match world.config.cut.coast_rank {
                CoastRank::Breakup => CoastRank::Land,
                CoastRank::Land | CoastRank::Fused => CoastRank::Breakup,
            };
            let o = tethys_engine::world::cut_choice_ranked(
                h,
                &world.config,
                sea_land,
                CutRule::Coast,
                other,
            );
            cut.square(o.offset, side, CONVERGENCE);
        }
    }
    cut.square(offset, side, SQUARE);
    cut.write(&dir.join(format!("s{seed}_cut.png")))?;

    // Plan 02.6-10: the playable square after each cut the read-out
    // compares, at the coarse cell, so the cut-only options can be judged on
    // one history: the world's own (`own`), the coast rule under each
    // ranking (`e`, `e8`, `e10`) and, on a coast world drowning no necks,
    // the world's coast cut with necks drowned at each probe height
    // (`e_necks<m>`).
    let mut squares: Vec<(String, tethys_engine::world::cut::Crop)> =
        vec![("own".to_owned(), world.crop.clone())];
    {
        use tethys_engine::world::cut_rule::{CoastRank, CutRule};
        for rank in CoastRank::ALL {
            let c = tethys_engine::world::cut_choice_ranked(
                h,
                &world.config,
                sea_land,
                CutRule::Coast,
                rank,
            );
            squares.push((
                rank.letter().to_owned(),
                tethys_engine::world::crop_of_choice(h, &world.config, c),
            ));
        }
        if world.config.cut.rule == CutRule::Coast && world.config.cut.drown_necks_m == 0.0 {
            let own = tethys_engine::world::cut_choice(h, &world.config, sea_land, CutRule::Coast);
            for below in tethys_engine::report::world::NECK_PROBES_M {
                let (c, _) = tethys_engine::world::with_necks_drowned(
                    h,
                    &world.config,
                    &elevation,
                    own.clone(),
                    below,
                );
                squares.push((
                    format!("e_necks{below:.0}"),
                    tethys_engine::world::crop_of_choice(h, &world.config, c),
                ));
            }
        }
    }
    for (tag, crop) in &squares {
        write_square(
            &elevation,
            n,
            side,
            crop,
            (playable, floor),
            &dir.join(format!("s{seed}_sq_{tag}.png")),
        )?;
    }

    // The cut options count a continent as land above sea level (DEC-P25-07).
    let options = cut_options(sea_land, n, cell_km, (offset, side, band));
    let found = tethys_engine::report::breathe::continents(sea_land, n, cell_km);
    for (o, name) in options.iter().zip(["a", "b", "c", "d"]) {
        print_option(name, o, cell_km);
        let mut canvas = Canvas::new(n);
        for (c, &l) in sea_land.iter().enumerate() {
            if l {
                let (_, in_band) = in_window(c, n, o.offset, o.side, band);
                canvas.px[c] = if in_band { BAND_LAND } else { LAND };
            } else if land[c] {
                canvas.px[c] = SHELF;
            }
        }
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

/// The playable square of `crop` at the coarse cell (`side` cells of the
/// `n`-cell domain `elevation`): the structural elevation pulled toward
/// `floor` by the crop's taper at each cell centre, coloured on the render's
/// elevation scale and hillshaded as `tethys render` shades (no shelves,
/// swell or coast roughness: the broad pass adds those).
fn write_square(
    elevation: &[f64],
    n: usize,
    side: usize,
    crop: &tethys_engine::world::cut::Crop,
    (playable, floor): (i64, f64),
    path: &Path,
) -> Result<(), String> {
    let cell = COARSE_CELL_BLOCKS as f64;
    let (ox, oz) = (
        (crop.offset_blocks.0 / COARSE_CELL_BLOCKS) as usize,
        (crop.offset_blocks.1 / COARSE_CELL_BLOCKS) as usize,
    );
    let mut height = Vec::with_capacity(side * side);
    for lz in 0..side {
        for lx in 0..side {
            let e = elevation[((oz + lz) % n) * n + (ox + lx) % n];
            let t = crop.taper(playable, (lx as f64 + 0.5) * cell, (lz as f64 + 0.5) * cell);
            height.push((e + (floor - e) * t) as f32);
        }
    }
    let shade = render::hillshade(
        &height,
        side as u32,
        side as u32,
        cell * WORLD_METRES_PER_BLOCK,
    );
    let img = render::Rgba {
        width: side as u32,
        height: side as u32,
        pixels: height
            .iter()
            .zip(&shade)
            .flat_map(|(&e, &s)| {
                let c = render::elevation_colour(e);
                let k = |v: u8| (f32::from(v) * s).round() as u8;
                [k(c[0]), k(c[1]), k(c[2]), 255]
            })
            .collect(),
    };
    let png = render::encode_png(&img).map_err(|e| e.to_string())?;
    std::fs::write(path, png).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Dumps the coarse domain fields behind the straight-step diagnosis (plan
/// 02.6-04) to `path`: `TFLD`, n (u32), then n x n arrays, row-major,
/// little-endian: f32 history thickness, present thickness, coarse
/// structural elevation, overlap thickening placed near and far (0 under the
/// legacy rule), orogeny age, belt fill; u8 plate id, crust type, boundary
/// type, orogeny type. Diagnostic only.
fn write_fields(world: &World, path: &Path) -> Result<(), String> {
    let h = &world.history;
    let n = h.n;
    let elevation =
        tethys_engine::stages::broad::domain_structural_elevation_m(h, &world.config.broad.crust)
            .ok_or("the world domain is not 2-3-5 smooth")?;
    let zero = vec![0.0; n * n];
    let (near, far) = h
        .contact_diag
        .as_ref()
        .map_or((&zero, &zero), |d| (&d.placed_near_m, &d.placed_far_m));
    let mut out = Vec::with_capacity(8 + n * n * 32);
    out.extend_from_slice(b"TFLD");
    out.extend_from_slice(&(n as u32).to_le_bytes());
    for field in [
        &h.thickness,
        &h.present.thickness,
        &elevation,
        near,
        far,
        &h.present.orogeny_age,
        &h.present.belt_fill,
    ] {
        for &v in field.iter() {
            out.extend_from_slice(&(v as f32).to_le_bytes());
        }
    }
    for field in [
        &h.plate_id,
        &h.crust_type,
        &h.boundary_type,
        &h.present.orogeny_type,
    ] {
        out.extend_from_slice(field);
    }
    std::fs::write(path, out).map_err(|e| format!("cannot write {}: {e}", path.display()))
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
         continents sliced ({:.0} km2), {} drowned; land {:.1} % of the window, submerged {:.1} % of its \
         land; land spread middle {:.1} %, rim {:.1} %, ratio {:.2} [land above sea level of the \
         history on the coarse cells (DEC-P25-07; coarse structural elevation above 0 m: \
         isostasy, flexure and dynamic topography, no swell, no border taper); continent: a \
         4-connected piece of that land of at least 40000 km2; sliced: a continent with a cell \
         in the window, not wholly inside its inner square (inside the border band); land = in \
         the inner square, not drowned; submerged = in the band or drowned, over the window's \
         land; middle = central square of half the window's area; diagnostic only, today's cut \
         unchanged]",
        o.note,
        o.side,
        o.side as f64 * cell_km,
        o.offset.0,
        o.offset.1,
        o.sliced,
        o.sliced_km2,
        o.drowned,
        100.0 * o.land_share,
        100.0 * o.submerged_share,
        100.0 * o.middle,
        100.0 * o.rim,
        o.ratio()
    );
}
