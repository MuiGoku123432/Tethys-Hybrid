//! Cross-section sampling (D-25): heights along a straight line over a run's
//! relief/height, shared by the native viewer now and the agent twin later. Line
//! endpoints are cell-centre coordinates: (x, z) is the centre of cell (x, z). The
//! line is sampled at the blocks chunks build, through the same interpolant and
//! column rule, so the profile shows exactly what the game places.

pub use tethys_engine::column::VERTICAL_M_PER_BLOCK_DEFAULT;
use tethys_engine::column::{
    ColumnSettings, block_cell_coordinate, column_from_height, monotone_cubic,
};
use tethys_engine::mapfile::LayerData;
use tethys_engine::pipeline::{EngineError, Run};
use tethys_engine::world::sample::{block_height, world_column};

use crate::world::DetailSource;
use crate::{RenderError, load_layer};

/// Upper bound on the samples of one profile (T-01.2-05): a longer line is sampled
/// at this many evenly spaced blocks.
pub const PROFILE_SAMPLES_MAX: usize = 4096;

/// D-18 vertical exaggeration: horizontal metres per block over vertical metres per
/// block, `metres_per_cell / blocks_per_cell / vertical_m_per_block` (5.0 for
/// 400 m cells of 16 blocks at 5 m/block). Display only (cross-section aspect): it
/// never enters a cache key (ENG-03); Phase 2 applies its own chunk-time setting.
#[must_use]
// Blocks per cell is at most 32, exact in f64.
#[allow(clippy::cast_precision_loss)]
pub fn vertical_exaggeration(
    metres_per_cell: f64,
    blocks_per_cell: i64,
    vertical_m_per_block: f64,
) -> f64 {
    metres_per_cell / blocks_per_cell as f64 / vertical_m_per_block
}

/// Heights along a line from `a` to `b` (clamped cell-centre coordinates), sampled
/// at the blocks chunks build, in line order.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// Height in metres at each sampled block.
    pub heights: Vec<f32>,
    /// Surface block y at each sampled block, by the column rule chunks use.
    pub surface_y: Vec<i32>,
    /// World block (x, z) of each sample.
    pub blocks: Vec<(i64, i64)>,
    /// From the first sampled block to the last.
    pub length_m: f64,
    pub metres_per_cell: f64,
    pub a: (f32, f32),
    pub b: (f32, f32),
}

/// `p` clamped to the cell centres of a `w` x `h` map, 0..=w-1 and 0..=h-1.
fn clamp_point(p: (f32, f32), w: u32, h: u32) -> (f32, f32) {
    // Map sides are at most 16384 cells, exact in f32.
    #[allow(clippy::cast_precision_loss)]
    let (max_x, max_z) = ((w - 1) as f32, (h - 1) as f32);
    (p.0.clamp(0.0, max_x), p.1.clamp(0.0, max_z))
}

/// The block (counted from the map edge) holding cell-centre coordinate `p` on an
/// axis of `cells` cells: cell centre `i` lies in block `i * bpc + bpc / 2`.
// Block counts are at most 16384 cells of 32 blocks, exact in f64; NaN casts to 0.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn block_at(p: f32, blocks_per_cell: i64, cells: u32) -> i64 {
    let edge = ((f64::from(p) + 0.5) * blocks_per_cell as f64).floor() as i64;
    edge.clamp(0, i64::from(cells) * blocks_per_cell - 1)
}

/// Blocks from `a` to `b` inclusive: every block along the longer axis when that
/// is at most `PROFILE_SAMPLES_MAX` samples, otherwise `PROFILE_SAMPLES_MAX` evenly
/// spaced blocks, each rounded to the nearest block. Never fewer than two.
fn line_blocks(a: (i64, i64), b: (i64, i64)) -> Vec<(i64, i64)> {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let span = dx.unsigned_abs().max(dz.unsigned_abs());
    let n = usize::try_from(span)
        .map_or(PROFILE_SAMPLES_MAX, |s| s.saturating_add(1))
        .clamp(2, PROFILE_SAMPLES_MAX);
    // n is at most 4096.
    #[allow(clippy::cast_possible_wrap)]
    let last = (n - 1) as i64;
    // Nearest block to d * i / last, in exact integer arithmetic.
    let step = |d: i64, i: i64| (2 * d * i + last).div_euclid(2 * last);
    (0..=last)
        .map(|i| (a.0 + step(dx, i), a.1 + step(dz, i)))
        .collect()
}

/// Blocks (counted from the map's north-west corner) along the line from `a` to
/// `b` and the height at each, by the interpolant chunk columns use
/// ([`monotone_cubic`] at the block centre, [`block_cell_coordinate`]). Endpoints
/// are clamped to the cell centres (0..=w-1, 0..=h-1) and taken to the block
/// holding them; the line is sampled at every block along its longer axis up to
/// `PROFILE_SAMPLES_MAX` samples, and at that many evenly spaced blocks beyond it.
///
/// # Panics
///
/// If the map is empty, `blocks_per_cell` is not positive, or
/// `values.len() != w * h`.
#[must_use]
pub fn sample_line(
    values: &[f32],
    w: u32,
    h: u32,
    blocks_per_cell: i64,
    a: (f32, f32),
    b: (f32, f32),
) -> Vec<((i64, i64), f64)> {
    assert!(w > 0 && h > 0, "empty map");
    assert!(blocks_per_cell > 0, "blocks per cell must be positive");
    let (wu, hu) = (w as usize, h as usize);
    assert_eq!(values.len(), wu * hu, "values do not match a {w} x {h} map");
    let (a, b) = (clamp_point(a, w, h), clamp_point(b, w, h));
    let block = |p: (f32, f32)| {
        (
            block_at(p.0, blocks_per_cell, w),
            block_at(p.1, blocks_per_cell, h),
        )
    };
    line_blocks(block(a), block(b))
        .into_iter()
        .map(|(x, z)| {
            let u = block_cell_coordinate(x, blocks_per_cell, wu);
            let v = block_cell_coordinate(z, blocks_per_cell, hu);
            ((x, z), monotone_cubic(values, wu, hu, u, v))
        })
        .collect()
}

/// The relief/height profile of `run` from `a` to `b` (cell-centre coordinates,
/// clamped to the map), sampled per block by [`sample_line`], with surface block y
/// under the column settings `s`.
pub fn read_profile(
    run: &Run,
    a: (f32, f32),
    b: (f32, f32),
    s: &ColumnSettings,
) -> Result<Profile, RenderError> {
    // The HILLSHADE_SOURCE pair: what the shaded map shows.
    let (header, layer, _) = load_layer(run, "relief", "height")?;
    // note: same error shape as `hillshade_for` (the other use).
    let LayerData::F32(values) = &layer.data else {
        return Err(RenderError::Engine(EngineError::Stage {
            stage: "relief",
            message: "relief/height is not an f32 layer".to_owned(),
        }));
    };
    let c = &run.continent;
    let (a, b) = (
        clamp_point(a, header.width, header.height),
        clamp_point(b, header.width, header.height),
    );
    let samples = sample_line(values, header.width, header.height, c.blocks_per_cell, a, b);
    let sea_level_m = f64::from(c.sea_level_m);
    let mut profile = Profile {
        heights: Vec::with_capacity(samples.len()),
        surface_y: Vec::with_capacity(samples.len()),
        blocks: Vec::with_capacity(samples.len()),
        length_m: 0.0,
        metres_per_cell: header.metres_per_cell,
        a,
        b,
    };
    for &((x, z), height) in &samples {
        // The interpolant stays within f32 cell values.
        #[allow(clippy::cast_possible_truncation)]
        profile.heights.push(height as f32);
        profile
            .surface_y
            .push(column_from_height(height - sea_level_m, s).surface_y);
        profile.blocks.push((c.origin_x + x, c.origin_z + z));
    }
    if let (Some(first), Some(last)) = (samples.first(), samples.last()) {
        let (dx, dz) = (last.0.0 - first.0.0, last.0.1 - first.0.1);
        // Block spans are at most 16384 cells of 32 blocks, exact in f64.
        #[allow(clippy::cast_precision_loss)]
        let blocks = (dx as f64).hypot(dz as f64);
        #[allow(clippy::cast_precision_loss)]
        let metres_per_block = header.metres_per_cell / c.blocks_per_cell as f64;
        profile.length_m = blocks * metres_per_block;
    }
    Ok(profile)
}

/// The profile of a finite world from playable block `a` to block `b`
/// (clamped to the world), over the heights the viewer draws (`src`): each
/// block's height is bilinear between the detail cells around its centre.
/// Sampled at every block along the longer axis up to `PROFILE_SAMPLES_MAX`
/// samples, and at that many evenly spaced blocks beyond it. World heights are
/// relative to sea level, so surface y comes from them directly.
pub fn read_world_profile(
    src: &DetailSource,
    a: (i64, i64),
    b: (i64, i64),
    s: &ColumnSettings,
) -> Profile {
    let detail_blocks = tethys_engine::params::DETAIL_CELL_BLOCKS;
    let last = i64::from(src.layout().detail_cells) * detail_blocks - 1;
    let clamp = |p: (i64, i64)| (p.0.clamp(0, last), p.1.clamp(0, last));
    let (a, b) = (clamp(a), clamp(b));
    // Detail-cell-centre coordinate of a block's centre.
    #[allow(clippy::cast_precision_loss)]
    let centre = |v: i64| (v as f64 + 0.5) / detail_blocks as f64 - 0.5;
    let blocks = line_blocks(a, b);
    let mut profile = Profile {
        heights: Vec::with_capacity(blocks.len()),
        surface_y: Vec::with_capacity(blocks.len()),
        blocks: Vec::with_capacity(blocks.len()),
        length_m: 0.0,
        metres_per_cell: src.layout().detail_metres,
        #[allow(clippy::cast_possible_truncation)]
        a: (centre(a.0) as f32, centre(a.1) as f32),
        #[allow(clippy::cast_possible_truncation)]
        b: (centre(b.0) as f32, centre(b.1) as f32),
    };
    for (x, z) in blocks {
        profile.heights.push(block_height(src, (x, z)));
        profile
            .surface_y
            .push(world_column(src, (x, z), s).surface_y);
        profile.blocks.push((x, z));
    }
    // World spans are at most 393,216 blocks, exact in f64.
    #[allow(clippy::cast_precision_loss)]
    let span = ((b.0 - a.0) as f64).hypot((b.1 - a.1) as f64);
    profile.length_m = span * tethys_engine::params::WORLD_METRES_PER_BLOCK;
    profile
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An 8x8 field whose value is its x index.
    fn ramp() -> Vec<f32> {
        (0..64_u8).map(|i| f32::from(i % 8)).collect()
    }

    fn heights(samples: &[((i64, i64), f64)]) -> Vec<f64> {
        samples.iter().map(|&(_, v)| v).collect()
    }

    #[test]
    fn sample_line_of_a_constant_field_is_that_constant() {
        let field = vec![123.5_f32; 64];
        let got = sample_line(&field, 8, 8, 16, (0.3, 1.7), (6.2, 5.9));
        assert_eq!(got.len(), 96, "every block along x, 12 to 107");
        assert!(got.iter().all(|&(_, v)| v == 123.5), "{got:?}");
    }

    #[test]
    fn sample_line_at_one_block_per_cell_returns_the_cell_values() {
        // One block per cell puts every block centre on a cell centre.
        let got = sample_line(&ramp(), 8, 8, 1, (0.0, 3.0), (7.0, 3.0));
        assert_eq!(heights(&got), vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
        let blocks: Vec<_> = got.iter().map(|&(b, _)| b).collect();
        assert_eq!(blocks, (0..8).map(|x| (x, 3)).collect::<Vec<_>>());
    }

    #[test]
    fn sample_line_samples_every_block_at_the_interpolant() {
        // 16 blocks per cell: cell centre 1 lies in block 24, cell centre 3 in 56.
        let got = sample_line(&ramp(), 8, 8, 16, (1.0, 2.0), (3.0, 2.0));
        assert_eq!(got.len(), 33);
        for (i, &((x, z), v)) in got.iter().enumerate() {
            assert_eq!((x, z), (24 + i as i64, 40));
            let u = block_cell_coordinate(x, 16, 8);
            assert_eq!(v, monotone_cubic(&ramp(), 8, 8, u, 2.0 + 0.5 / 16.0));
        }
        // Block 24 sits 0.5 / 16 past the centre of cell 1, inside the ramp step.
        assert!(got[0].1 > 1.0 && got[0].1 < 2.0, "{}", got[0].1);
    }

    #[test]
    fn sample_line_clamps_endpoints_to_the_edge_blocks() {
        let got = sample_line(&ramp(), 8, 8, 4, (-50.0, -3.0), (90.0, 40.0));
        // Off-map endpoints land on the edge cell centres, blocks 2 and 30.
        assert_eq!(got.first().unwrap().0, (2, 2));
        assert_eq!(got.last().unwrap().0, (30, 30));
        assert_eq!(got.len(), 29);
        // A single point still gives two samples.
        let point = sample_line(&ramp(), 8, 8, 4, (3.0, 3.0), (3.0, 3.0));
        assert_eq!(point.len(), 2);
        assert_eq!(point[0], point[1]);
    }

    #[test]
    fn sample_line_caps_a_long_line_at_evenly_spaced_blocks() {
        // 200 cells of 32 blocks: 6368 blocks between the outer cell centres.
        let field: Vec<f32> = (0..200_u8).map(f32::from).collect();
        let got = sample_line(&field, 200, 1, 32, (0.0, 0.0), (199.0, 0.0));
        assert_eq!(got.len(), PROFILE_SAMPLES_MAX);
        assert_eq!(got.first().unwrap().0, (16, 16));
        assert_eq!(got.last().unwrap().0, (6384, 16));
        for pair in got.windows(2) {
            let step = pair[1].0.0 - pair[0].0.0;
            assert!((1..=2).contains(&step), "step {step}");
        }
    }

    #[test]
    fn vertical_m_per_block_default_is_seven() {
        assert_eq!(VERTICAL_M_PER_BLOCK_DEFAULT, 5.0);
    }

    #[test]
    fn vertical_exaggeration_is_metres_per_block_over_vertical_scale() {
        // 400 m cells of 16 blocks are 25 m blocks; of 8 blocks, 50 m blocks.
        assert_eq!(vertical_exaggeration(400.0, 16, 7.0), 25.0 / 7.0);
        assert_eq!(vertical_exaggeration(400.0, 8, 7.0), 50.0 / 7.0);
        assert_eq!(vertical_exaggeration(640.0, 8, 7.0), 80.0 / 7.0);
        // Doubling the vertical scale halves the exaggeration.
        assert_eq!(vertical_exaggeration(400.0, 16, 14.0), 25.0 / 14.0);
    }
}
