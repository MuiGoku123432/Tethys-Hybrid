//! `read_cell` (D-10, VWR-04) on an 8192-block continent at 16 blocks per cell: stage and layer order,
//! cell-centre block coordinates, bounds naming the axis, idempotency, and the column
//! at a cell's centre block against the shared interpolant and the raster value.

use std::path::{Path, PathBuf};

use tethys_engine::column::{
    ColumnSettings, ContinentColumns, column_at, column_from_height, monotone_cubic,
};
use tethys_engine::mapfile::LayerData;
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{Request, Run, generate};
use tethys_engine::stages::PIPELINE;
use tethys_render::cell::{CellError, CellValue, read_cell};
use tethys_render::load_layer;
use tethys_render::profile::read_profile;

fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("render-cell")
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
        seed: 42,
        k: (0, 0),
        overrides,
        out_dir: out,
        through: None,
        no_cache: false,
    })
    .expect("generate succeeds")
}

#[test]
fn read_cell_lists_stages_and_layers_in_pipeline_order_at_the_cell_centre() {
    let run = generate_into(&fresh_dir("order"), &at_8192());
    let cell = read_cell(&run, 10, 20).expect("in-domain cell reads");
    let c = &run.continent;
    assert_eq!((cell.seed, cell.k, cell.x, cell.z), (42, (0, 0), 10, 20));
    // 16 blocks per cell: the centre block of cell 10 is 10 * 16 + 8 in.
    assert_eq!(cell.block_x, c.origin_x + 10 * 16 + 8);
    assert_eq!(cell.block_z, c.origin_z + 20 * 16 + 8);
    let names: Vec<&str> = cell.stages.iter().map(|s| s.stage).collect();
    let expected: Vec<&str> = PIPELINE.iter().map(|s| s.name()).collect();
    assert_eq!(names, expected);
    for (stage, got) in PIPELINE.iter().zip(&cell.stages) {
        let record = run
            .stages
            .iter()
            .find(|r| r.name == stage.name())
            .expect("stage ran");
        assert_eq!(got.code_version, stage.code_version(), "{}", stage.name());
        assert_eq!(got.cache_key, record.cache_key, "{}", stage.name());
        let layers: Vec<(&str, &str)> = got.layers.iter().map(|l| (l.name, l.units)).collect();
        let specs: Vec<(&str, &str)> = stage.outputs().iter().map(|s| (s.name, s.units)).collect();
        assert_eq!(layers, specs, "{}", stage.name());
    }
}

#[test]
fn read_cell_accepts_the_last_cell_and_rejects_one_past_naming_the_axis() {
    let run = generate_into(&fresh_dir("bounds"), &at_8192());
    let (w, h) = (run.continent.width_cells, run.continent.height_cells);
    assert!(read_cell(&run, w - 1, h - 1).is_ok());
    assert_eq!(
        read_cell(&run, w, 0),
        Err(CellError::OutOfDomain {
            axis: "x",
            message: format!("x {w} is outside the domain; valid 0..{w}"),
        })
    );
    assert_eq!(
        read_cell(&run, 0, h),
        Err(CellError::OutOfDomain {
            axis: "z",
            message: format!("z {h} is outside the domain; valid 0..{h}"),
        })
    );
}

#[test]
fn read_cell_is_idempotent_and_regeneration_reuses_every_stage() {
    let out = fresh_dir("idempotent");
    let overrides = at_8192();
    let first = generate_into(&out, &overrides);
    let a = read_cell(&first, 100, 200).expect("cell reads");
    let b = read_cell(&first, 100, 200).expect("cell reads");
    assert_eq!(a, b);
    let second = generate_into(&out, &overrides);
    assert_eq!(first.stages.len(), second.stages.len());
    for (r1, r2) in first.stages.iter().zip(&second.stages) {
        assert!(r2.cached, "{} is cached", r2.name);
        assert_eq!(r1.cache_key, r2.cache_key, "{}", r1.name);
        assert_eq!(r1.path, r2.path, "{} wrote no new map file", r1.name);
    }
    assert_eq!(read_cell(&second, 100, 200).expect("cell reads"), a);
}

#[test]
fn centre_block_column_is_the_interpolant_at_its_fractional_cell_coordinate() {
    let out = fresh_dir("centre-column");
    let overrides = at_8192();
    let run = generate_into(&out, &overrides);
    let c = &run.continent;
    let (x, z) = (300_u32, 250_u32);
    let cell = read_cell(&run, x, z).expect("cell reads");
    let raster = cell
        .stages
        .iter()
        .find(|s| s.stage == "relief")
        .and_then(|s| s.layers.iter().find(|l| l.name == "height"))
        .map(|l| match l.value {
            CellValue::F32(v) => v,
            CellValue::U8(_) => panic!("relief/height is not f32"),
        })
        .expect("relief/height");

    // A one-point line at the cell centre samples the cell's centre block.
    let (fx, fz) = (x as f32, z as f32);
    let s = ColumnSettings::default();
    let p = read_profile(&run, (fx, fz), (fx, fz), &s).expect("profile reads");
    assert_eq!(p.blocks[0], (cell.block_x, cell.block_z));

    // 16 blocks per cell: block 8 of the cell sits 0.5 / 16 past the centre.
    let (u, v) = (f64::from(x) + 0.5 / 16.0, f64::from(z) + 0.5 / 16.0);
    let (header, layer, _) = load_layer(&run, "relief", "height").expect("relief/height");
    let LayerData::F32(values) = &layer.data else {
        panic!("relief/height is not f32");
    };
    let (w, h) = (header.width as usize, header.height as usize);
    let interp = monotone_cubic(values, w, h, u, v);
    assert_eq!(p.heights[0], interp as f32);
    let columns = ContinentColumns::load(42, (0, 0), &overrides, &out).expect("columns load");
    let column = column_at(&columns, cell.block_x, cell.block_z, &s);
    assert_eq!(p.surface_y[0], column.surface_y);
    assert_eq!(
        column,
        column_from_height(interp - f64::from(c.sea_level_m), &s)
    );

    // Each pass of the interpolant stays between its neighbouring cell values, so
    // the centre block lies within the four cells around (u, v), raster value included.
    let at = |i: u32, j: u32| values[j as usize * w + i as usize];
    let corners = [at(x, z), at(x + 1, z), at(x, z + 1), at(x + 1, z + 1)];
    assert_eq!(corners[0], raster);
    let lo = corners.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = corners.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!(
        (f64::from(lo)..=f64::from(hi)).contains(&interp),
        "{interp} outside {lo}..={hi}"
    );
    let bound = corners
        .iter()
        .map(|&v| (v - raster).abs())
        .fold(0.0, f32::max);
    assert!((interp - f64::from(raster)).abs() <= f64::from(bound));
}
