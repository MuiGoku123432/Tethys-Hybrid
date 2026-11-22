//! The column rule on a generated 4096-block continent (COL-01).

use std::path::PathBuf;
use std::sync::OnceLock;

use tethys_engine::column::{
    Column, ColumnSettings, ContinentColumns, Material, SAND_FLOOR_M, VERTICAL_M_PER_BLOCK_DEFAULT,
    column_at,
};
use tethys_engine::continent::{BLOCKS_PER_CELL, ContinentSpec};
use tethys_engine::mapfile::{self, LayerData};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{Request, generate};

const SEED: u64 = 1;

/// One generated continent shared by every test in this file.
struct Fixture {
    columns: ContinentColumns,
    spec: ContinentSpec,
    /// `relief/height`, read independently of `ContinentColumns::load`.
    heights: Vec<f32>,
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("column");
        let _ = std::fs::remove_dir_all(&out);
        let mut overrides = Overrides::default();
        for field in ["world.size_min_blocks", "world.size_max_blocks"] {
            overrides.set(field, "4096").expect("valid override");
        }
        let columns =
            ContinentColumns::load(SEED, (0, 0), &overrides, &out).expect("column load succeeds");
        let run = generate(&Request {
            seed: SEED,
            k: (0, 0),
            overrides: &overrides,
            out_dir: &out,
            through: Some("relief"),
            no_cache: false,
        })
        .expect("generate succeeds");
        let record = run
            .stages
            .iter()
            .find(|s| s.name == "relief")
            .expect("relief record");
        let file = mapfile::read(&record.path).expect("relief map file");
        let layer = file
            .layers
            .into_iter()
            .find(|l| l.name == "height")
            .expect("height layer");
        let LayerData::F32(heights) = layer.data else {
            panic!("relief/height is not f32");
        };
        Fixture {
            columns,
            spec: run.continent,
            heights,
        }
    })
}

/// The column rule written out from the plan's formula, independent of the engine.
fn expected_column(h_m: f64, sea_level_m: f64, s: &ColumnSettings) -> Column {
    let rel = h_m - sea_level_m;
    let surface_y = (i64::from(s.sea_level_y) - 1 + (rel / s.vertical_m_per_block).floor() as i64)
        .clamp(i64::from(s.min_y) + 1, i64::from(s.max_y)) as i32;
    if rel >= 0.0 {
        Column {
            surface_y,
            water_y: surface_y,
            material: Material::Soil,
        }
    } else {
        Column {
            surface_y,
            water_y: s.sea_level_y - 1,
            material: if rel >= SAND_FLOOR_M {
                Material::Sand
            } else {
                Material::Gravel
            },
        }
    }
}

/// The first cell (row-major) whose height and the heights of its right, lower and
/// diagonal neighbours all satisfy `pick`, as (column, row). The centre block of
/// such a cell samples only those four cells, so the band holds at the block.
fn first_cell(heights: &[f32], width: usize, pick: impl Fn(f32) -> bool) -> (usize, usize) {
    let rows = heights.len() / width;
    (0..rows - 1)
        .flat_map(|j| (0..width - 1).map(move |i| (i, j)))
        .find(|&(i, j)| {
            [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)]
                .iter()
                .all(|&(a, b)| pick(heights[b * width + a]))
        })
        .expect("a cell matching the height band exists")
}

/// The relief height at block `(x, z)`, restating the sampling rule (D-06):
/// cell-centre coordinates `u = (x - origin_x + 0.5) / 8 - 0.5`, bilinear mix.
fn height_at_block(fx: &Fixture, x: i64, z: i64) -> f64 {
    let width = fx.spec.width_cells as usize;
    let cell = BLOCKS_PER_CELL as f64;
    let coord = |block: i64, origin: i64| ((block - origin) as f64 + 0.5) / cell - 0.5;
    let (u, v) = (coord(x, fx.spec.origin_x), coord(z, fx.spec.origin_z));
    let (i, j) = (u.floor() as usize, v.floor() as usize);
    let (du, dv) = (u - i as f64, v - j as f64);
    let at = |a: usize, b: usize| f64::from(fx.heights[b * width + a]);
    let top = at(i, j) * (1.0 - du) + at(i + 1, j) * du;
    let bottom = at(i, j + 1) * (1.0 - du) + at(i + 1, j + 1) * du;
    top * (1.0 - dv) + bottom * dv
}

#[test]
fn column_matches_relief_height_at_cell_centres() {
    let fx = fixture();
    let s = ColumnSettings::default();
    let width = fx.spec.width_cells as usize;
    let sea = f64::from(fx.spec.sea_level_m);
    let cells = [
        ("land", first_cell(&fx.heights, width, |h| h > 500.0)),
        ("gravel", first_cell(&fx.heights, width, |h| h < -200.0)),
        (
            "sand",
            first_cell(&fx.heights, width, |h| (-140.0..-10.0).contains(&h)),
        ),
    ];
    let mut materials = Vec::new();
    for (name, (i, j)) in cells {
        let x = fx.spec.origin_x + BLOCKS_PER_CELL * i64::try_from(i).expect("cell index") + 4;
        let z = fx.spec.origin_z + BLOCKS_PER_CELL * i64::try_from(j).expect("cell index") + 4;
        let got = column_at(&fx.columns, x, z, &s);
        let want = expected_column(height_at_block(fx, x, z), sea, &s);
        assert_eq!(got, want, "{name} cell ({i}, {j})");
        materials.push(got.material);
    }
    assert_eq!(
        materials,
        [Material::Soil, Material::Gravel, Material::Sand],
        "the three bands cover soil, gravel and sand"
    );
    assert_eq!(VERTICAL_M_PER_BLOCK_DEFAULT, 7.0);
}
