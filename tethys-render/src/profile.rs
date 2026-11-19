//! Cross-section sampling (D-25): heights along a straight line over a run's
//! relief/height, shared by the native viewer now and the agent twin later. Line
//! endpoints are cell-centre coordinates: (x, z) is the centre of cell (x, z).

use tethys_engine::continent::BLOCKS_PER_CELL;
use tethys_engine::mapfile::LayerData;
use tethys_engine::pipeline::{EngineError, Run};

use crate::{RenderError, load_layer};

/// Upper bound on the samples of one profile (T-01.2-05).
pub const PROFILE_SAMPLES_MAX: usize = 4096;

/// Default D-18 vertical scale: metres of real height per Minecraft block.
pub const VERTICAL_M_PER_BLOCK_DEFAULT: f64 = 7.0;

/// D-18 vertical exaggeration: horizontal metres per block over vertical metres per
/// block, `metres_per_cell / BLOCKS_PER_CELL / vertical_m_per_block` (about 7.1 for
/// 400 m cells at 7 m/block). Display only (cross-section aspect): it never enters
/// `WorldParams` or a cache key (ENG-03); Phase 2 applies its own chunk-time setting.
#[must_use]
// BLOCKS_PER_CELL is 8, exact in f64.
#[allow(clippy::cast_precision_loss)]
pub fn vertical_exaggeration(metres_per_cell: f64, vertical_m_per_block: f64) -> f64 {
    metres_per_cell / BLOCKS_PER_CELL as f64 / vertical_m_per_block
}

/// Heights along a line from `a` to `b` (clamped cell-centre coordinates).
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// Evenly spaced from `a` to `b` inclusive, in metres.
    pub heights: Vec<f32>,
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

/// Bilinear value at cell-centre point (x, z), neighbour indices clamped to the map.
fn bilinear(values: &[f32], w: usize, h: usize, x: f64, z: f64) -> f64 {
    // x and z are clamped to [0, w-1] and [0, h-1] (or NaN, which casts to 0).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (x0, z0) = (x.floor() as usize, z.floor() as usize);
    let (x0, z0) = (x0.min(w - 1), z0.min(h - 1));
    let (x1, z1) = ((x0 + 1).min(w - 1), (z0 + 1).min(h - 1));
    #[allow(clippy::cast_precision_loss)]
    let (fx, fz) = (x - x0 as f64, z - z0 as f64);
    let at = |cx: usize, cz: usize| f64::from(values[cz * w + cx]);
    let top = at(x0, z0) + (at(x1, z0) - at(x0, z0)) * fx;
    let bottom = at(x0, z1) + (at(x1, z1) - at(x0, z1)) * fx;
    top + (bottom - top) * fz
}

/// `samples` values of the `w` x `h` field `values` (row-major) evenly spaced from
/// `a` to `b` inclusive, by bilinear interpolation. Endpoints are clamped to the cell
/// centres (0..=w-1, 0..=h-1) and `samples` to 2..=`PROFILE_SAMPLES_MAX`.
///
/// # Panics
///
/// If the map is empty or `values.len() != w * h`.
#[must_use]
// Counts are at most 4096 (exact in f64); a bilinear mix of f32 values goes back to f32.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub fn sample_line(
    values: &[f32],
    w: u32,
    h: u32,
    a: (f32, f32),
    b: (f32, f32),
    samples: usize,
) -> Vec<f32> {
    assert!(w > 0 && h > 0, "empty map");
    let (wu, hu) = (w as usize, h as usize);
    assert_eq!(values.len(), wu * hu, "values do not match a {w} x {h} map");
    let (a, b) = (clamp_point(a, w, h), clamp_point(b, w, h));
    let n = samples.clamp(2, PROFILE_SAMPLES_MAX);
    let last = (n - 1) as f64;
    (0..n)
        .map(|i| {
            // Weighted so the endpoints and evenly spaced integer steps are exact.
            let (s, t) = ((n - 1 - i) as f64, i as f64);
            let x = (f64::from(a.0) * s + f64::from(b.0) * t) / last;
            let z = (f64::from(a.1) * s + f64::from(b.1) * t) / last;
            bilinear(values, wu, hu, x, z) as f32
        })
        .collect()
}

/// The relief/height profile of `run` from `a` to `b` (cell-centre coordinates,
/// clamped to the map) with `samples` points (clamped to 2..=`PROFILE_SAMPLES_MAX`).
pub fn read_profile(
    run: &Run,
    a: (f32, f32),
    b: (f32, f32),
    samples: usize,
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
    let (a, b) = (
        clamp_point(a, header.width, header.height),
        clamp_point(b, header.width, header.height),
    );
    let heights = sample_line(values, header.width, header.height, a, b, samples);
    let cells = f64::from(b.0 - a.0).hypot(f64::from(b.1 - a.1));
    Ok(Profile {
        heights,
        length_m: cells * header.metres_per_cell,
        metres_per_cell: header.metres_per_cell,
        a,
        b,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An 8x8 field whose value is its x index.
    fn ramp() -> Vec<f32> {
        (0..64_u8).map(|i| f32::from(i % 8)).collect()
    }

    #[test]
    fn sample_line_of_a_constant_field_is_that_constant() {
        let field = vec![123.5_f32; 64];
        let got = sample_line(&field, 8, 8, (0.3, 1.7), (6.2, 5.9), 17);
        assert_eq!(got.len(), 17);
        assert!(got.iter().all(|&v| v == 123.5), "{got:?}");
    }

    #[test]
    fn sample_line_along_a_row_of_an_x_ramp_returns_the_x_indices() {
        let got = sample_line(&ramp(), 8, 8, (0.0, 3.0), (7.0, 3.0), 8);
        assert_eq!(got, vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
    }

    #[test]
    fn sample_line_clamps_endpoints_and_the_sample_count() {
        // Off-map endpoints land on the edge cell centres.
        let got = sample_line(&ramp(), 8, 8, (-50.0, -3.0), (90.0, 40.0), 2);
        assert_eq!(got, vec![0.0, 7.0]);
        for n in [0, 1] {
            assert_eq!(
                sample_line(&ramp(), 8, 8, (0.0, 0.0), (7.0, 0.0), n).len(),
                2
            );
        }
        let many = sample_line(&ramp(), 8, 8, (0.0, 0.0), (7.0, 7.0), 1_000_000);
        assert_eq!(many.len(), PROFILE_SAMPLES_MAX);
        assert_eq!((many[0], many[PROFILE_SAMPLES_MAX - 1]), (0.0, 7.0));
    }

    #[test]
    fn vertical_m_per_block_default_is_seven() {
        assert_eq!(VERTICAL_M_PER_BLOCK_DEFAULT, 7.0);
    }

    #[test]
    fn vertical_exaggeration_is_metres_per_block_over_vertical_scale() {
        // 400 m cells are 50 m blocks; 640 m cells are 80 m blocks (8 blocks per cell).
        assert_eq!(vertical_exaggeration(400.0, 7.0), 50.0 / 7.0);
        assert_eq!(vertical_exaggeration(640.0, 7.0), 80.0 / 7.0);
        // Doubling the vertical scale halves the exaggeration.
        assert_eq!(vertical_exaggeration(400.0, 14.0), 50.0 / 14.0);
    }
}
