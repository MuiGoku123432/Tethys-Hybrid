//! The region pass: the world's final 400 m detail, one region at a time,
//! built after the broad pass. A region is a core of
//! `REGION_CORE_CELLS` detail cells a side, computed with a margin of
//! `REGION_MARGIN_CELLS` (102 km, more than relief's widest reach) and cropped
//! to the core.
//!
//! A region reads:
//! - the world history's coarse fields through the `WorldSampler`, at world
//!   positions under the world salt (codes nearest at a warped coordinate,
//!   continuous fields by the wrapped B-spline, fold direction by doubled
//!   angles);
//! - the broad pass's crust before the island edifices, zone depth and low
//!   cause, by a cubic B-spline (nearest for the code), then draws the
//!   history's island edifices again at the detail cell;
//! - the per-event tables, so no belt is measured in its own window.
//!
//! Every input of a cell depends only on the cell's world position, and
//! uplift and relief take exact window sums and world-keyed noise, so a
//! region's bytes depend only on the world and its index: one window over
//! several cores computes the same cores bit for bit, and regions built in
//! any order meet without a seam.
//!
//! A region with no land, no island edifice and no seafloor shallower than
//! `SHALLOW_SEAFLOOR_M` in its core is ocean-only: it is skipped, and the
//! broad pass serves it.

use crate::grid::{bspline_weights, clamped_blend};
use crate::mapfile::{self, DType, Header, Layer, LayerData, MapFile, WorldTile};
use crate::params::{DETAIL_CELL_BLOCKS, REGION_MARGIN_CELLS, WORLD_METRES_PER_BLOCK};
use crate::pipeline::{
    BroadSpec, EngineError, LayerSpec, RegionSpec, WorldDirs, WorldSpec, region_key,
};
use crate::stages::broad::{
    Broad, BroadFiles, BroadParams, Positions, Tables, Window, WindowLayers, map_cells,
    sample_codes, sample_fields, uplift_relief,
};
use crate::stages::crust::{EdificeWindow, draw_edifices_in};
use crate::stages::tectonics::history::WorldHistory;
use crate::stages::tectonics::{WorldSampler, axial_components, code_keys};
use crate::stages::uplift::CellFrame;
use crate::world::cut::Crop;
use crate::world::inputs::RegionInputs;
use crate::world::relief_cap;
use crate::{ENGINE_VERSION, grid::WindowSums};
use std::borrow::Cow;

/// Code version of the region pass, its stage entry in the world key. It
/// changes when region files change for the same inputs.
pub const REGION_CODE_VERSION: u32 = 10;
/// Name of the region pass in the world key and in its files' headers.
pub const REGION_STAGE: &str = "region";
/// A region whose core holds broad height at or above this (metres) is not
/// ocean-only.
pub const SHALLOW_SEAFLOOR_M: f32 = -200.0;
/// Broad cells past a window's edge that its cubic B-spline taps reach.
const BSPLINE_HALO_CELLS: i64 = 2;

/// The layers stored in each region file, in order.
pub const REGION_LAYERS: &[LayerSpec] = &[
    LayerSpec {
        name: "height",
        units: "m",
        meaning: "surface at the detail cell: the broad crust with the island edifices drawn \
                  again, uplift's fold structure, relief's age smoothing and detail noise",
        valid: (-11_000.0, 12_000.0),
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "orogeny_type",
        units: "code: 0 none, 1 collision, 2 arc, 3 rift, 4 strike-slip, 5 terrane, 6 retro-arc",
        meaning: "setting of the cell's last orogenic episode, from the world tectonics",
        valid: (0.0, 6.0),
        dtype: DType::U8,
        signed: false,
    },
    LayerSpec {
        name: "orogeny_age",
        units: "Myr",
        meaning: "age of the cell's last orogenic episode, from the world tectonics",
        valid: (0.0, 4000.0),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "fold_relief",
        units: "1",
        meaning: "uplift's fold relief at the detail cell, -0.5..0.5 of the fold amplitude",
        valid: (-0.5, 0.5),
        dtype: DType::F32,
        signed: true,
    },
];

/// The stored layers of a rectangle of detail cells, row-major, `w` x `h`
/// cells from world detail cell (`x0`, `z0`) (the playable world's
/// north-west corner is (0, 0)).
#[derive(Debug, Clone, PartialEq)]
pub struct CoreLayers {
    pub x0: i64,
    pub z0: i64,
    pub w: usize,
    pub h: usize,
    pub height: Vec<f32>,
    pub orogeny: Vec<u8>,
    pub orogeny_age: Vec<f32>,
    pub fold_relief: Vec<f32>,
}

/// Everything regions read, gathered once per world: the world, the history
/// fields and edifices it reads ([`RegionInputs`]) and its broad pass, the
/// stage parameters, and the sampler through the crop.
pub struct RegionWorld<'a> {
    world: &'a WorldSpec,
    inputs: Cow<'a, RegionInputs>,
    broad: &'a Broad,
    p: &'a BroadParams,
    /// The crop, for the border taper of the edifices.
    crop: Crop,
    sampler: WorldSampler,
    /// The key every code layer votes on, per world cell (`code_keys`).
    keys: Vec<u32>,
    fold_cos: Vec<f64>,
    fold_sin: Vec<f64>,
}

impl<'a> RegionWorld<'a> {
    /// The regions of a world whose history is in memory: the inputs are
    /// copied out of `h`, then read exactly as [`RegionWorld::from_inputs`]
    /// reads them.
    pub fn new(
        world: &'a WorldSpec,
        h: &WorldHistory,
        crop: &Crop,
        broad: &'a Broad,
        p: &'a BroadParams,
    ) -> RegionWorld<'a> {
        let inputs = RegionInputs::from_history(world, h, crop, &broad.spec);
        RegionWorld::with_inputs(world, Cow::Owned(inputs), crop, broad, p)
    }

    /// The regions of a world whose history fields were read back from disk.
    pub fn from_inputs(
        world: &'a WorldSpec,
        inputs: &'a RegionInputs,
        crop: &Crop,
        broad: &'a Broad,
        p: &'a BroadParams,
    ) -> RegionWorld<'a> {
        RegionWorld::with_inputs(world, Cow::Borrowed(inputs), crop, broad, p)
    }

    fn with_inputs(
        world: &'a WorldSpec,
        inputs: Cow<'a, RegionInputs>,
        crop: &Crop,
        broad: &'a Broad,
        p: &'a BroadParams,
    ) -> RegionWorld<'a> {
        let (fold_cos, fold_sin) = axial_components(&inputs.fold_dir);
        let keys = code_keys(&inputs.crust_type, &inputs.orogeny_type, &inputs.event_id);
        let sampler = WorldSampler::new(
            inputs.n,
            world.salt,
            crop.offset_blocks,
            world.geometry.domain_blocks,
        );
        RegionWorld {
            world,
            inputs,
            broad,
            p,
            crop: crop.clone(),
            sampler,
            keys,
            fold_cos,
            fold_sin,
        }
    }

    /// Whether region `index` is ocean-only: no broad height at or above
    /// `SHALLOW_SEAFLOOR_M` (no land, no shallow seafloor) on the broad cells
    /// under its core, and no island edifice reaching into its core.
    pub fn ocean_only(&self, index: (u32, u32)) -> bool {
        let r = self.world.region(index);
        let spec = &self.broad.spec;
        let cells = spec.cells as usize;
        let core = |c0: i64| {
            let lo = c0 * DETAIL_CELL_BLOCKS;
            (lo, lo + i64::from(r.core_cells) * DETAIL_CELL_BLOCKS)
        };
        let ((bx0, bx1), (bz0, bz1)) = (core(r.core_x0), core(r.core_z0));
        let broad_cells = |lo: i64, hi: i64| {
            let k0 = (lo - spec.origin).div_euclid(spec.cell_blocks).max(0) as usize;
            let k1 = ((hi - spec.origin + spec.cell_blocks - 1).div_euclid(spec.cell_blocks)).max(0)
                as usize;
            k0.min(cells)..k1.min(cells)
        };
        let xs = broad_cells(bx0, bx1);
        let shallow = broad_cells(bz0, bz1).any(|z| {
            self.broad.height[z * cells + xs.start..z * cells + xs.end]
                .iter()
                .any(|&v| v >= SHALLOW_SEAFLOOR_M)
        });
        if shallow {
            return false;
        }
        let m = |b: i64| b as f64 * WORLD_METRES_PER_BLOCK;
        let reaches = |c: f64, r: f64, lo: i64, hi: i64| c + r > m(lo) && c - r < m(hi);
        !self
            .inputs
            .edifices
            .iter()
            .any(|v| reaches(v.x_m, v.radius_m, bx0, bx1) && reaches(v.z_m, v.radius_m, bz0, bz1))
    }

    /// The stored layers of region `index`: its core computed with its margin.
    pub fn region(&self, index: (u32, u32)) -> CoreLayers {
        let r = self.world.region(index);
        let side = r.core_cells as usize;
        self.core(
            (r.core_x0, r.core_z0),
            (side, side),
            REGION_MARGIN_CELLS as usize,
        )
    }

    /// The stored layers of the `w` x `h` detail cells from world detail cell
    /// `x0` (x, z), computed on a window `margin` cells wider on every side
    /// and cropped. A region is one core of `REGION_CORE_CELLS` with the
    /// region margin; a larger rectangle with the same margin computes the
    /// same values on every cell it shares with a region.
    pub fn core(&self, x0: (i64, i64), (w, h): (usize, usize), margin: usize) -> CoreLayers {
        let m = margin as i64;
        let origin = (x0.0 - m, x0.1 - m);
        let (ww, wh) = (w + 2 * margin, h + 2 * margin);
        let at = Positions::window(
            (origin.0 * DETAIL_CELL_BLOCKS, origin.1 * DETAIL_CELL_BLOCKS),
            DETAIL_CELL_BLOCKS,
        );
        let win = Window {
            x0: 0,
            x1: ww,
            z0: 0,
            z1: wh,
        };
        let (s, inp) = (&self.sampler, &*self.inputs);
        let code = sample_codes(s, &self.keys, &at, win);
        let codes = |field: &[u8]| code.iter().map(|&c| field[c as usize]).collect::<Vec<u8>>();
        let spec = &self.broad.spec;
        let broad_at = |field: &[f32]| -> Vec<f32> {
            map_cells(win, |x, z| {
                broad_bspline(field, spec, at.x(x), at.z(z)) as f32
            })
        };
        let mut elevation = broad_at(&self.broad.base_elevation);
        let taper: Vec<f32> = map_cells(win, |x, z| {
            self.crop
                .taper(self.world.geometry.playable_blocks, at.x(x), at.z(z)) as f32
        });
        let mpc = WORLD_METRES_PER_BLOCK * DETAIL_CELL_BLOCKS as f64;
        let metres = |c: i64| (c * DETAIL_CELL_BLOCKS) as f64 * WORLD_METRES_PER_BLOCK;
        draw_edifices_in(
            &mut elevation,
            &EdificeWindow {
                w: ww,
                h: wh,
                metres_per_cell: mpc,
                origin_m: (metres(origin.0), metres(origin.1)),
            },
            &self.inputs.edifices,
            &taper,
        );
        drop(taper);
        let (cos, sin) = (&self.fold_cos[..], &self.fold_sin[..]);
        let [
            orogeny_age,
            wedge,
            deform_age,
            strain,
            closing,
            shear,
            edge_dist,
            cover,
            belt_pos,
            belt_fill,
        ] = sample_fields(
            s,
            &at,
            win,
            [
                &inp.orogeny_age,
                &inp.wedge_position,
                &inp.deform_age,
                &inp.strain,
                &inp.closing_rate,
                &inp.shear_rate,
                &inp.plate_edge_dist,
                &inp.cover_thickness,
                &inp.belt_pos,
                &inp.belt_fill,
            ],
        );
        let layers = WindowLayers {
            crust_type: codes(&inp.crust_type),
            elevation,
            low_cause: map_cells(win, |x, z| {
                self.broad.low_cause[broad_nearest(spec, at.x(x), at.z(z))]
            }),
            zone_depth_m: broad_at(&self.broad.zone_depth_m),
            event: code.iter().map(|&c| inp.event_id[c as usize]).collect(),
            orogeny: codes(&inp.orogeny_type),
            orogeny_age: non_negative(orogeny_age),
            wedge,
            deform_age,
            strain,
            fold: map_cells(win, |x, z| s.axial((cos, sin), at.x(x), at.z(z)) as f32),
            closing,
            shear,
            edge_dist,
            cover,
            belt_pos,
            belt_fill,
        };
        drop(code);
        let frame = CellFrame {
            w: ww,
            h: wh,
            mpc,
            sea: 0.0,
            seed: self.world.salt,
            k: (0, 0),
            origin,
            sums: WindowSums::Exact,
        };
        let tables = Tables {
            band_widths_m: &self.broad.band_widths_m,
            oldest_widths_m: &self.broad.oldest_widths_m,
        };
        let (fold_relief, height) = uplift_relief(&layers, &frame, &tables, self.p);
        let crop = |field: &[f32]| -> Vec<f32> { crop_core(field, ww, margin, (w, h)) };
        let mut height = crop(&height);
        // Plan 02.7-06: the relief cap against the broad pass's floor level,
        // sampled at the detail cell, as the broad tiles were capped.
        if let (false, Some(floor)) = (
            self.p.relief_cap.is_legacy(),
            self.broad.relief_cap_floor.as_ref(),
        ) {
            for (i, v) in height.iter_mut().enumerate() {
                let (x, z) = (margin + i % w, margin + i / w);
                let level = floor.at(
                    broad_coordinate(spec, at.x(x)),
                    broad_coordinate(spec, at.z(z)),
                );
                *v = relief_cap::capped(*v, level, 0.0, &self.p.relief_cap);
            }
        }
        CoreLayers {
            x0: x0.0,
            z0: x0.1,
            w,
            h,
            height,
            orogeny: crop_core(&layers.orogeny, ww, margin, (w, h)),
            orogeny_age: crop(&layers.orogeny_age),
            fold_relief: crop(&fold_relief),
        }
    }
}

/// An age field sampled with the smooth B-spline, with the tiny undershoot
/// below zero next to a zero cell removed: an age is never negative, and the
/// stored layer's range check rejects one that is.
fn non_negative(mut ages: Vec<f32>) -> Vec<f32> {
    for age in &mut ages {
        *age = age.max(0.0);
    }
    ages
}

/// The `w` x `h` cells of a `ww`-wide row-major window from (`margin`,
/// `margin`).
fn crop_core<T: Copy>(field: &[T], ww: usize, margin: usize, (w, h): (usize, usize)) -> Vec<T> {
    let mut out = Vec::with_capacity(w * h);
    for z in margin..margin + h {
        out.extend_from_slice(&field[z * ww + margin..z * ww + margin + w]);
    }
    out
}

/// Broad-cell coordinate of playable block `b` along an axis: broad cell `k`
/// is centred on `k`.
fn broad_coordinate(spec: &BroadSpec, b: f64) -> f64 {
    (b - spec.origin as f64) / spec.cell_blocks as f64 - 0.5
}

/// A broad layer at playable block (`x`, `z`) by the uniform cubic B-spline
/// over its 4 x 4 nearest broad cells (taps past the grid's edge reuse the
/// edge cell), each separable pass clamped to its taps' range, rows first.
/// The value depends only on the position.
fn broad_bspline(field: &[f32], spec: &BroadSpec, x: f64, z: f64) -> f64 {
    let cells = spec.cells as usize;
    let last = cells as i64 - 1;
    let taps = |u: f64| {
        let base = u.floor();
        let b = base as i64;
        (
            [b - 1, b, b + 1, b + 2].map(|k| k.clamp(0, last) as usize),
            bspline_weights(u - base),
        )
    };
    let (ix, wx) = taps(broad_coordinate(spec, x));
    let (iz, wz) = taps(broad_coordinate(spec, z));
    let rows = iz.map(|r| clamped_blend(ix.map(|c| f64::from(field[r * cells + c])), &wx));
    clamped_blend(rows, &wz)
}

/// Index of the broad cell holding playable block (`x`, `z`), clamped to the
/// grid.
fn broad_nearest(spec: &BroadSpec, x: f64, z: f64) -> usize {
    let cells = spec.cells as usize;
    let k = |b: f64| ((broad_coordinate(spec, b) + 0.5).floor().max(0.0) as usize).min(cells - 1);
    k(z) * cells + k(x)
}

/// The broad tiles a region's window reads, with its B-spline halo, in
/// row-major tile order.
pub fn broad_tiles_under(spec: &BroadSpec, region: &RegionSpec) -> Vec<(u32, u32)> {
    let side = spec.tiles_per_side();
    let tile = i64::from(mapfile::TILE_CELLS);
    let m = i64::from(region.margin_cells);
    let span = |c0: i64| {
        let lo = (c0 - m) * DETAIL_CELL_BLOCKS;
        let hi = (c0 + i64::from(region.core_cells) + m) * DETAIL_CELL_BLOCKS;
        let k0 = (lo - spec.origin).div_euclid(spec.cell_blocks) - BSPLINE_HALO_CELLS;
        let k1 = (hi - spec.origin - 1).div_euclid(spec.cell_blocks) + BSPLINE_HALO_CELLS;
        let t = |k: i64| (k.clamp(0, i64::from(spec.cells) - 1) / tile) as u32;
        t(k0)..=t(k1).min(side - 1)
    };
    let xs = span(region.core_x0);
    span(region.core_z0)
        .flat_map(|z| xs.clone().map(move |x| (x, z)))
        .collect()
}

/// The key of region `index` of the world keyed `world_key`, whose broad pass
/// wrote `broad`: the world key, the world sidecars and the broad tiles under
/// the region's window, each with its file hash.
pub fn region_key_of(
    world_key: &[u8; 32],
    world: &WorldSpec,
    broad: &BroadFiles,
    index: (u32, u32),
) -> [u8; 32] {
    let sidecars: Vec<(&str, [u8; 32])> = broad
        .sidecars
        .iter()
        .map(|(name, _, hash)| (name.as_str(), *hash))
        .collect();
    let under = broad_tiles_under(&world.broad(), &world.region(index));
    let tiles: Vec<((u32, u32), [u8; 32])> = broad
        .tiles
        .iter()
        .filter(|(t, _, _)| under.contains(t))
        .map(|(t, _, hash)| (*t, *hash))
        .collect();
    region_key(world_key, index, &sidecars, &tiles)
}

/// Writes the stored layers of region `index` under `dirs.regions`, keyed by
/// its region key `key`, returning the path and the file's blake3.
pub fn write_region(
    dirs: &WorldDirs,
    key: &[u8; 32],
    world: &WorldSpec,
    index: (u32, u32),
    core: &CoreLayers,
    p: &BroadParams,
) -> Result<(std::path::PathBuf, [u8; 32]), EngineError> {
    std::fs::create_dir_all(&dirs.regions)?;
    let file = MapFile {
        header: Header {
            schema_version: mapfile::WORLD_FILE_VERSION,
            engine_version: ENGINE_VERSION.to_owned(),
            stage: REGION_STAGE.to_owned(),
            stage_code_version: REGION_CODE_VERSION,
            seed: world.seed,
            k: (0, 0),
            metres_per_cell: WORLD_METRES_PER_BLOCK * DETAIL_CELL_BLOCKS as f64,
            origin_x: core.x0 * DETAIL_CELL_BLOCKS,
            origin_z: core.z0 * DETAIL_CELL_BLOCKS,
            width: core.w as u32,
            height: core.h as u32,
            param_hash: *blake3::hash(&p.bytes).as_bytes(),
            cache_key: *key,
            inputs: Vec::new(),
            world: Some(WorldTile { index }),
        },
        layers: vec![
            Layer {
                name: REGION_LAYERS[0].name.to_owned(),
                data: LayerData::F32(core.height.clone()),
            },
            Layer {
                name: REGION_LAYERS[1].name.to_owned(),
                data: LayerData::U8(core.orogeny.clone()),
            },
            Layer {
                name: REGION_LAYERS[2].name.to_owned(),
                data: LayerData::F32(core.orogeny_age.clone()),
            },
            Layer {
                name: REGION_LAYERS[3].name.to_owned(),
                data: LayerData::F32(core.fold_relief.clone()),
            },
        ],
    };
    let path = dirs.region_path(index, key);
    let hash = mapfile::write(&path, &file, REGION_LAYERS)?;
    Ok((path, hash))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sampled_age_never_falls_below_zero() {
        let ages = non_negative(vec![-5.7e-14, -8e-24, 0.0, 12.5, 3999.0]);
        assert_eq!(ages, vec![0.0, 0.0, 0.0, 12.5, 3999.0]);
        assert!(ages.iter().all(|a| a.is_sign_positive()));
    }

    fn spec() -> BroadSpec {
        BroadSpec {
            salt: 1,
            cell_blocks: 32,
            origin: -4096,
            cells: 3328,
        }
    }

    #[test]
    fn broad_bspline_keeps_a_constant_and_reproduces_a_ramp() {
        let spec = spec();
        let cells = spec.cells as usize;
        let constant = vec![-3800.5f32; cells * cells];
        assert_eq!(broad_bspline(&constant, &spec, 1000.0, 2000.0), -3800.5);
        // 3 m per broad cell along x: the cubic B-spline reproduces a line.
        let ramp: Vec<f32> = (0..cells * cells)
            .map(|i| 3.0 * (i % cells) as f32)
            .collect();
        let x = 5000.0;
        let want = 3.0 * broad_coordinate(&spec, x);
        assert!((broad_bspline(&ramp, &spec, x, 7000.0) - want).abs() < 1e-6);
    }

    #[test]
    fn broad_nearest_takes_the_cell_holding_the_block() {
        let spec = spec();
        let cells = spec.cells as usize;
        // Block -4096 opens cell 0; block 0 opens cell 128.
        assert_eq!(broad_nearest(&spec, -4096.0, -4096.0), 0);
        assert_eq!(broad_nearest(&spec, 0.5, -4096.0), 128);
        assert_eq!(broad_nearest(&spec, 31.9, 32.5), 129 * cells + 128);
        assert_eq!(broad_nearest(&spec, 1e9, 1e9), cells * cells - 1);
    }
}
