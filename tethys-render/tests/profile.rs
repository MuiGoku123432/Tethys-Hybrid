//! The cross-section shows what chunks build: on an 8192-block continent at 16
//! blocks per cell, every profile sample is the column chunks place at that block,
//! for a short line (every block) and a line past the sample cap (evenly spaced
//! blocks); and the default vertical exaggeration is 25 m blocks over 7 m.

use std::path::{Path, PathBuf};

use tethys_engine::column::{
    ColumnSettings, ContinentColumns, VERTICAL_M_PER_BLOCK_DEFAULT, column_at, monotone_cubic,
};
use tethys_engine::continent::continent_spec;
use tethys_engine::mapfile::LayerData;
use tethys_engine::params::{Overrides, WorldParams};
use tethys_engine::pipeline::{Request, Run, generate};
use tethys_render::load_layer;
use tethys_render::profile::{PROFILE_SAMPLES_MAX, Profile, read_profile, vertical_exaggeration};

const SEED: u64 = 42;

fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("render-profile")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn at_8192() -> Overrides {
    let mut overrides = Overrides::default();
    for (field, value) in [
        ("world.size_min_blocks", "8192"),
        ("world.size_max_blocks", "8192"),
        ("world.metres_per_block", "25"),
        ("world.blocks_per_cell", "16"),
    ] {
        overrides.set(field, value).expect("valid override");
    }
    overrides
}

fn generate_into(out: &Path, overrides: &Overrides) -> Run {
    generate(&Request {
        seed: SEED,
        k: (0, 0),
        overrides,
        out_dir: out,
        through: None,
        no_cache: false,
    })
    .expect("generate succeeds")
}

/// Asserts every sample of `p` is the column chunks build at its block.
fn assert_matches_chunk_columns(run: &Run, out: &Path, overrides: &Overrides, p: &Profile) {
    let s = ColumnSettings::default();
    let columns = ContinentColumns::load(SEED, (0, 0), overrides, out).expect("columns load");
    let (header, layer, _) = load_layer(run, "relief", "height").expect("relief/height");
    let LayerData::F32(values) = &layer.data else {
        panic!("relief/height is not f32");
    };
    let (w, h) = (header.width as usize, header.height as usize);
    let c = &run.continent;
    let bpc = c.blocks_per_cell as f64;
    assert_eq!(p.heights.len(), p.blocks.len());
    assert_eq!(p.surface_y.len(), p.blocks.len());
    for (i, &(x, z)) in p.blocks.iter().enumerate() {
        let column = column_at(&columns, x, z, &s);
        assert_eq!(
            p.surface_y[i], column.surface_y,
            "sample {i} at block ({x}, {z})"
        );
        // The block's fractional cell coordinate: 16 is even, so no block sits on a
        // cell centre and the height is the interpolant between centres.
        let u = (((x - c.origin_x) as f64 + 0.5) / bpc - 0.5).clamp(0.0, (w - 1) as f64);
        let v = (((z - c.origin_z) as f64 + 0.5) / bpc - 0.5).clamp(0.0, (h - 1) as f64);
        let expected = monotone_cubic(values, w, h, u, v) as f32;
        assert_eq!(p.heights[i], expected, "sample {i} at block ({x}, {z})");
    }
}

#[test]
fn short_profile_samples_every_block_and_matches_chunk_columns() {
    let out = fresh_dir("short");
    let overrides = at_8192();
    let run = generate_into(&out, &overrides);
    let c = &run.continent;
    // 60 cells along x and 20 along z from the centre of cell (200, 230):
    // 960 blocks along the major axis, so 961 samples, one per block.
    let p = read_profile(
        &run,
        (200.0, 230.0),
        (260.0, 250.0),
        &ColumnSettings::default(),
    )
    .expect("profile reads");
    assert_eq!(p.blocks.len(), 961);
    // Cell centre 200 (16 blocks per cell) lies in block 200 * 16 + 8.
    assert_eq!(p.blocks[0], (c.origin_x + 3208, c.origin_z + 3688));
    assert_eq!(p.blocks[960], (c.origin_x + 4168, c.origin_z + 4008));
    for pair in p.blocks.windows(2) {
        assert_eq!(pair[1].0 - pair[0].0, 1, "every block along x");
        assert!((0..=1).contains(&(pair[1].1 - pair[0].1)));
    }
    let lo = p.heights.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = p.heights.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!(hi - lo > 100.0, "the line crosses relief: {lo}..{hi} m");
    assert_eq!(p.length_m, 960.0_f64.hypot(320.0) * 25.0);
    assert_matches_chunk_columns(&run, &out, &overrides, &p);
}

#[test]
fn long_profile_caps_at_evenly_spaced_blocks_and_matches_chunk_columns() {
    let out = fresh_dir("long");
    let overrides = at_8192();
    let run = generate_into(&out, &overrides);
    let c = &run.continent;
    let (w, h) = (c.width_cells as f32, c.height_cells as f32);
    // Corner to corner of the continent: 8176 blocks along each axis.
    let p = read_profile(
        &run,
        (0.0, 0.0),
        (w - 1.0, h - 1.0),
        &ColumnSettings::default(),
    )
    .expect("profile reads");
    assert_eq!(p.blocks.len(), PROFILE_SAMPLES_MAX);
    assert_eq!(p.blocks[0], (c.origin_x + 8, c.origin_z + 8));
    let last = (c.origin_x + 8184, c.origin_z + 8184);
    assert_eq!(p.blocks[PROFILE_SAMPLES_MAX - 1], last);
    // 8176 blocks over 4095 steps: every step is 1 or 2 blocks.
    for pair in p.blocks.windows(2) {
        let step = pair[1].0 - pair[0].0;
        assert!((1..=2).contains(&step), "step {step}");
        assert_eq!(pair[1].1 - pair[0].1, step, "the diagonal stays diagonal");
    }
    assert_matches_chunk_columns(&run, &out, &overrides, &p);
}

#[test]
fn default_vertical_exaggeration_is_25_m_blocks_over_7_m() {
    let spec = continent_spec(SEED, (0, 0), &WorldParams::default());
    let got = vertical_exaggeration(
        spec.metres_per_cell,
        spec.blocks_per_cell,
        VERTICAL_M_PER_BLOCK_DEFAULT,
    );
    assert_eq!(got, 25.0 / 7.0);
    assert!((got - 3.6).abs() < 0.05, "{got}");
}
