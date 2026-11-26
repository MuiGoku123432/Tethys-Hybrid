//! The one column rule: block position to surface y, water y and a material code.
//!
//! Chunk fill, base-height queries and the viewer's block zoom all sample through
//! this module (DEC-06). Heights stay in metres inside the engine; the mapping to
//! blocks is a chunk-time setting ([`ColumnSettings`]) that never enters
//! `WorldParams` or a cache key.

use std::path::Path;

use crate::continent::{continent_cell_for_block, continent_spec};
use crate::mapfile::{self, LayerData};
use crate::params::{Overrides, ParamError, WorldParams};
use crate::pipeline::{EngineError, Request, generate};
use crate::stages::crust;

/// Default D-18 vertical scale: metres of real height per Minecraft block.
pub const VERTICAL_M_PER_BLOCK_DEFAULT: f64 = 5.0;

/// Sea floor at or above this height relative to sea level is sand (the shelf
/// D-09 keeps real); deeper floor is gravel.
pub const SAND_FLOOR_M: f64 = -150.0;

/// Chunk-time mapping from metres to blocks. Never part of `WorldParams`, a stage
/// parameter section or any cache key (DEC-A08, DEC-P12-03).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnSettings {
    /// Metres of real height per block.
    pub vertical_m_per_block: f64,
    /// Block y of the sea surface: the highest water block is `sea_level_y - 1`.
    pub sea_level_y: i32,
    /// Lowest block y of the dimension.
    pub min_y: i32,
    /// Highest block y of the dimension.
    pub max_y: i32,
}

impl Default for ColumnSettings {
    /// Dimension y -512 ..= 2031 (height 2544) with the vanilla sea surface at
    /// y 64: 576 blocks below sea level, 1,967 above.
    fn default() -> Self {
        Self {
            vertical_m_per_block: VERTICAL_M_PER_BLOCK_DEFAULT,
            sea_level_y: 64,
            min_y: -512,
            max_y: 2031,
        }
    }
}

impl ColumnSettings {
    /// Checks the settings against the ranges the column rule relies on.
    ///
    /// # Errors
    ///
    /// A [`ParamError`] naming the first bad `column.FIELD`.
    pub fn validate(&self) -> Result<(), ParamError> {
        let error = |field: &str, message: &str| ParamError {
            field: format!("column.{field}"),
            message: message.to_owned(),
        };
        if !(1.0..=100.0).contains(&self.vertical_m_per_block) {
            return Err(error(
                "vertical_m_per_block",
                "must be a finite number in 1.0..=100.0",
            ));
        }
        if self.min_y > self.sea_level_y - 3 {
            return Err(error(
                "min_y",
                "must be at most sea_level_y - 3 so a wet column keeps a water block",
            ));
        }
        if self.sea_level_y > self.max_y {
            return Err(error("sea_level_y", "must not exceed max_y"));
        }
        if i64::from(self.max_y) - i64::from(self.min_y) + 1 > DIMENSION_HEIGHT_MAX {
            return Err(error(
                "max_y",
                "dimension height max_y - min_y + 1 must be at most 4064",
            ));
        }
        Ok(())
    }
}

/// Largest dimension height in blocks.
const DIMENSION_HEIGHT_MAX: i64 = 4064;

/// What caps the stone body of a column (D-10). Java maps the codes to blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Material {
    /// Soil and grass cap on land.
    Soil = 1,
    /// Sea floor at or above [`SAND_FLOOR_M`].
    Sand = 2,
    /// Sea floor below [`SAND_FLOOR_M`].
    Gravel = 3,
}

impl Material {
    /// The stable numeric code handed across the native boundary.
    #[must_use]
    pub fn code(self) -> u8 {
        self as u8
    }
}

/// One block column. Water fills `surface_y + 1 ..= water_y`, so
/// `water_y == surface_y` means a dry column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Column {
    /// Highest solid block y.
    pub surface_y: i32,
    /// Highest water block y, or `surface_y` when the column is dry.
    pub water_y: i32,
    /// Cap material of the solid column.
    pub material: Material,
}

/// Smooth value at cell-centre point (x, z): a separable monotone cubic Hermite
/// interpolant, rows along x first and then the four row values along z, with
/// neighbour indices clamped to the map.
///
/// Each one-dimensional pass stays within its two neighbouring values: knot slopes
/// are limited (Fritsch-Carlson family, harmonic mean of the adjacent steps, zero at
/// a local extreme and at the map edge), so a cliff does not overshoot and a
/// single-cell peak keeps its full height on its cell centre (bicubic overshoots and
/// B-spline smoothing shaves peaks). At a cell centre the value is the cell's value
/// exactly, and the slope is continuous across cell boundaries.
///
/// # Panics
///
/// If the map is empty or `values` is shorter than `w * h`.
#[must_use]
pub fn monotone_cubic(values: &[f32], w: usize, h: usize, x: f64, z: f64) -> f64 {
    let (x1, tx) = knot(x, w);
    let (z1, tz) = knot(z, h);
    let neighbours = |i: usize, n: usize| {
        [
            i.saturating_sub(1),
            i,
            (i + 1).min(n - 1),
            (i + 2).min(n - 1),
        ]
    };
    let (xs, zs) = (neighbours(x1, w), neighbours(z1, h));
    let rows = zs.map(|cz| hermite(xs.map(|cx| f64::from(values[cz * w + cx])), tx));
    hermite(rows, tz)
}

/// The knot at or below `p` (clamped to `0..n`) and the fraction past it.
fn knot(p: f64, n: usize) -> (usize, f64) {
    // Negative p and NaN cast to 0; the index is then capped at n - 1.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let i = (p.floor() as usize).min(n - 1);
    #[allow(clippy::cast_precision_loss)]
    let t = (p - i as f64).clamp(0.0, 1.0);
    (i, t)
}

/// Monotone cubic Hermite value at fraction `t` between `p[1]` and `p[2]`, with
/// `p[0]` and `p[3]` setting the knot slopes.
fn hermite(p: [f64; 4], t: f64) -> f64 {
    let (m1, m2) = (
        limited_slope(p[1] - p[0], p[2] - p[1]),
        limited_slope(p[2] - p[1], p[3] - p[2]),
    );
    let s = 1.0 - t;
    // Written from p[1] so t = 0 returns p[1] exactly and a flat run stays flat.
    p[1] + (p[2] - p[1]) * t * t * (3.0 - 2.0 * t) + m1 * t * s * s - m2 * t * t * s
}

/// Knot slope from the steps on either side: their harmonic mean when they share a
/// sign, else zero. It never exceeds twice the smaller step, which keeps each
/// segment monotone.
fn limited_slope(before: f64, after: f64) -> f64 {
    if before * after > 0.0 {
        2.0 * before * after / (before + after)
    } else {
        0.0
    }
}

/// One continent's `relief/height` with its placement: all a column query needs.
#[derive(Debug, Clone, PartialEq)]
pub struct ContinentColumns {
    origin_x: i64,
    origin_z: i64,
    width: usize,
    height: usize,
    blocks_per_cell: i64,
    sea_level_m: f64,
    heights: Vec<f32>,
}

impl ContinentColumns {
    /// Generates (or loads from the cache) continent `k` of `seed` through the
    /// relief stage and keeps only `relief/height` (D-11).
    ///
    /// # Errors
    ///
    /// Any [`EngineError`] from the pipeline or from reading the cached map file,
    /// and `EngineError::Stage` when `relief/height` is missing or not f32.
    pub fn load(
        seed: u64,
        k: (i32, i32),
        overrides: &Overrides,
        out_dir: &Path,
    ) -> Result<Self, EngineError> {
        let run = generate(&Request {
            seed,
            k,
            overrides,
            out_dir,
            through: Some("relief"),
            no_cache: false,
        })?;
        // note: the same lookup as `tethys_render::load_layer`, which needs render types.
        let stage_error = |message: &str| EngineError::Stage {
            stage: "relief",
            message: message.to_owned(),
        };
        let record = run
            .stages
            .iter()
            .find(|s| s.name == "relief")
            .ok_or_else(|| stage_error("run has no relief record"))?;
        let file = mapfile::read(&record.path)?;
        let layer = file
            .layers
            .into_iter()
            .find(|l| l.name == "height")
            .ok_or_else(|| stage_error("relief has no height layer"))?;
        let LayerData::F32(heights) = layer.data else {
            return Err(stage_error("relief/height is not an f32 layer"));
        };
        Ok(Self {
            origin_x: run.continent.origin_x,
            origin_z: run.continent.origin_z,
            width: run.continent.width_cells as usize,
            height: run.continent.height_cells as usize,
            blocks_per_cell: run.continent.blocks_per_cell,
            sea_level_m: f64::from(run.continent.sea_level_m),
            heights,
        })
    }
}

/// The continent whose square domain contains block `(x, z)`, if any. The domain is
/// half-open: `origin <= block < origin + size_blocks` on both axes. Pure, with no
/// simulation (D-06).
#[must_use]
pub fn covering_continent(seed: u64, x: i64, z: i64, world: &WorldParams) -> Option<(i32, i32)> {
    let k = continent_cell_for_block(x, z, world);
    let spec = continent_spec(seed, k, world);
    let inside = |block: i64, origin: i64| (origin..origin + spec.size_blocks).contains(&block);
    (inside(x, spec.origin_x) && inside(z, spec.origin_z)).then_some(k)
}

/// The column of open ocean outside every continent's domain, at
/// [`crust::ABYSS_DEPTH_M`] below sea level (D-06).
#[must_use]
pub fn ocean_column(s: &ColumnSettings) -> Column {
    column_from_height(-crust::ABYSS_DEPTH_M, s)
}

/// A world spawn point: block position with `y` one above the surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spawn {
    /// Block x.
    pub x: i64,
    /// Block y, the first air block above the soil surface.
    pub y: i32,
    /// Block z.
    pub z: i64,
}

/// The dry cell-centre block nearest the domain centre, ties to the lower row-major
/// cell index; `None` when every cell centre is wet (D-14). Deterministic, O(cells),
/// used once per world.
#[must_use]
pub fn find_spawn(c: &ContinentColumns, s: &ColumnSettings) -> Option<Spawn> {
    let cell = c.blocks_per_cell;
    let half = |cells: usize| i64::try_from(cells).expect("cell count fits i64") * cell / 2;
    let (centre_x, centre_z) = (c.origin_x + half(c.width), c.origin_z + half(c.height));
    let mut best: Option<(i64, Spawn)> = None;
    for j in 0..c.height {
        for i in 0..c.width {
            let x = c.origin_x + i64::try_from(i).expect("cell index fits i64") * cell + cell / 2;
            let z = c.origin_z + i64::try_from(j).expect("cell index fits i64") * cell + cell / 2;
            let column = column_at(c, x, z, s);
            if column.water_y != column.surface_y {
                continue;
            }
            let distance = (x - centre_x).pow(2) + (z - centre_z).pow(2);
            // Strictly less: scanning in row-major order keeps the lower index on a tie.
            if best.is_none_or(|(d, _)| distance < d) {
                let y = column.surface_y + 1;
                best = Some((distance, Spawn { x, y, z }));
            }
        }
    }
    best.map(|(_, spawn)| spawn)
}

/// The cell-centre coordinate of the centre of the block `offset` blocks past the
/// continent origin along one axis, clamped to the outer cell centres
/// `0..=cells-1`: `(offset + 0.5) / blocks_per_cell - 0.5`.
#[must_use]
// Offsets and cell counts are at most 16384 cells of 32 blocks, exact in f64.
#[allow(clippy::cast_precision_loss)]
pub fn block_cell_coordinate(offset: i64, blocks_per_cell: i64, cells: usize) -> f64 {
    ((offset as f64 + 0.5) / blocks_per_cell as f64 - 0.5).clamp(0.0, (cells - 1) as f64)
}

/// The column at block `(x, z)` of a loaded continent, sampling `relief/height`
/// with [`monotone_cubic`] at the block centre in cell-centre coordinates.
#[must_use]
pub fn column_at(c: &ContinentColumns, x: i64, z: i64, s: &ColumnSettings) -> Column {
    let u = block_cell_coordinate(x - c.origin_x, c.blocks_per_cell, c.width);
    let v = block_cell_coordinate(z - c.origin_z, c.blocks_per_cell, c.height);
    let h = monotone_cubic(&c.heights, c.width, c.height, u, v);
    column_from_height(h - c.sea_level_m, s)
}

/// The column for height `h_rel_m` metres above (or below) sea level.
#[must_use]
// The value is clamped to the dimension's y range before the cast, so it fits i32.
#[allow(clippy::cast_possible_truncation)]
pub fn column_from_height(h_rel_m: f64, s: &ColumnSettings) -> Column {
    let base = f64::from(s.sea_level_y - 1);
    let y = (base + (h_rel_m / s.vertical_m_per_block).floor())
        .clamp(f64::from(s.min_y + 1), f64::from(s.max_y));
    let surface_y = y as i32;
    if h_rel_m >= 0.0 {
        Column {
            surface_y,
            water_y: surface_y,
            material: Material::Soil,
        }
    } else {
        Column {
            surface_y,
            water_y: s.sea_level_y - 1,
            material: if h_rel_m >= SAND_FLOOR_M {
                Material::Sand
            } else {
                Material::Gravel
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4 x 4 continent at the origin whose cells are `heights` (row-major).
    fn synthetic(heights: Vec<f32>) -> ContinentColumns {
        ContinentColumns {
            origin_x: 0,
            origin_z: 0,
            width: 4,
            height: 4,
            blocks_per_cell: 8,
            sea_level_m: 0.0,
            heights,
        }
    }

    #[test]
    fn find_spawn_breaks_ties_by_lower_row_major_index() {
        // Cells (1, 1) and (2, 2) are the two dry cells; both lie 4 blocks from the
        // domain centre (16, 16) on each axis, so they tie and (1, 1) wins.
        let mut heights = vec![-100.0_f32; 16];
        heights[5] = 100.0;
        heights[10] = 100.0;
        let spawn =
            find_spawn(&synthetic(heights), &ColumnSettings::default()).expect("a dry cell exists");
        assert_eq!((spawn.x, spawn.z), (12, 12));
    }

    #[test]
    fn find_spawn_on_an_all_sea_map_is_none() {
        let sea = synthetic(vec![-100.0; 16]);
        assert_eq!(find_spawn(&sea, &ColumnSettings::default()), None);
    }
}
