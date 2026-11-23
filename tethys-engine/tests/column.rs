//! The column rule on a generated 8192-block continent at the default scale
//! (25 m blocks, 16 blocks per 400 m cell) (COL-01).

use std::path::PathBuf;
use std::sync::OnceLock;

use tethys_engine::column::{
    Column, ColumnSettings, ContinentColumns, Material, SAND_FLOOR_M, VERTICAL_M_PER_BLOCK_DEFAULT,
    column_at, covering_continent, find_spawn, ocean_column,
};
use tethys_engine::continent::ContinentSpec;
use tethys_engine::mapfile::{self, LayerData};
use tethys_engine::params::{Overrides, WorldParams};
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
        for (field, value) in [
            ("world.size_min_blocks", "8192"),
            ("world.size_max_blocks", "8192"),
            ("world.metres_per_block", "25"),
            ("world.blocks_per_cell", "16"),
        ] {
            overrides.set(field, value).expect("valid override");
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
/// diagonal neighbours all satisfy `pick`, as (column, row). Blocks from the
/// centre of such a cell to the centre of its diagonal neighbour sample only those
/// four cells, so the band holds at those blocks.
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
/// cell-centre coordinates `u = (x - origin_x + 0.5) / blocks_per_cell - 0.5`,
/// bilinear mix.
fn height_at_block(fx: &Fixture, x: i64, z: i64) -> f64 {
    let width = fx.spec.width_cells as usize;
    let cell = fx.spec.blocks_per_cell as f64;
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
fn column_matches_relief_height_between_cell_centres() {
    let fx = fixture();
    assert_eq!(fx.spec.blocks_per_cell, 16);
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
    let bpc = fx.spec.blocks_per_cell;
    for (name, (i, j)) in cells {
        let x0 = fx.spec.origin_x + bpc * i64::try_from(i).expect("cell index");
        let z0 = fx.spec.origin_z + bpc * i64::try_from(j).expect("cell index");
        // With an even blocks per cell no block sits on a cell centre: offsets
        // bpc/2..bpc/2+bpc run from just past this centre to just before the next.
        for dz in bpc / 2..bpc / 2 + bpc {
            for dx in bpc / 2..bpc / 2 + bpc {
                let (x, z) = (x0 + dx, z0 + dz);
                let got = column_at(&fx.columns, x, z, &s);
                let want = expected_column(height_at_block(fx, x, z), sea, &s);
                assert_eq!(got, want, "{name} cell ({i}, {j}) offset ({dx}, {dz})");
            }
        }
        let centre = column_at(&fx.columns, x0 + bpc / 2, z0 + bpc / 2, &s);
        materials.push(centre.material);
    }
    assert_eq!(
        materials,
        [Material::Soil, Material::Gravel, Material::Sand],
        "the three bands cover soil, gravel and sand"
    );
    assert_eq!(VERTICAL_M_PER_BLOCK_DEFAULT, 7.0);
}

/// World parameters matching the fixture's 8192-block continents.
fn world_8192() -> WorldParams {
    WorldParams {
        metres_per_block: 25.0,
        blocks_per_cell: 16,
        size_min_blocks: 8192,
        size_max_blocks: 8192,
        ..WorldParams::default()
    }
}

#[test]
fn outside_domain_is_open_ocean_without_simulation() {
    assert_eq!(
        covering_continent(SEED, 0, 0, &WorldParams::default()),
        None
    );
    assert_eq!(
        ocean_column(&ColumnSettings::default()),
        Column {
            surface_y: -63,
            water_y: 63,
            material: Material::Gravel,
        }
    );
}

#[test]
fn domain_edge_is_half_open() {
    let spec = &fixture().spec;
    let world = world_8192();
    let (ox, oz, size) = (spec.origin_x, spec.origin_z, spec.size_blocks);
    let at = |x, z| covering_continent(SEED, x, z, &world);
    assert_eq!(at(ox, oz), Some((0, 0)));
    assert_eq!(at(ox + size - 1, oz + size - 1), Some((0, 0)));
    assert_eq!(at(ox - 1, oz), None);
    assert_eq!(at(ox, oz - 1), None);
    assert_eq!(at(ox + size, oz), None);
    assert_eq!(at(ox, oz + size), None);
}

#[test]
fn floor_clamp_applies_only_below_min_y() {
    let default = ColumnSettings::default();
    assert_eq!(ocean_column(&default).surface_y, default.min_y + 1);
    let deep = ColumnSettings {
        min_y: -2032,
        max_y: 2031,
        ..default
    };
    assert_eq!(deep.validate(), Ok(()));
    // 5500 m at 7 m per block is 786 blocks below the water surface at y 63.
    assert_eq!(ocean_column(&deep).surface_y, 63 - 786);
}

#[test]
fn validate_rejects_bad_settings() {
    let ok = ColumnSettings::default();
    assert_eq!(ok.validate(), Ok(()));
    let bad =
        |settings: ColumnSettings| settings.validate().expect_err("settings are invalid").field;
    for scale in [0.0, -7.0, f64::NAN, 100.5, f64::INFINITY] {
        let settings = ColumnSettings {
            vertical_m_per_block: scale,
            ..ok
        };
        assert_eq!(
            bad(settings),
            "column.vertical_m_per_block",
            "scale {scale}"
        );
    }
    assert_eq!(bad(ColumnSettings { min_y: 62, ..ok }), "column.min_y");
    assert_eq!(
        bad(ColumnSettings { max_y: 63, ..ok }),
        "column.sea_level_y"
    );
    assert_eq!(bad(ColumnSettings { max_y: 4000, ..ok }), "column.max_y");
}

#[test]
fn columns_are_continuous_across_chunk_borders() {
    let fx = fixture();
    let s = ColumnSettings::default();
    let width = fx.spec.width_cells as usize;
    // Largest height step between horizontally adjacent cells, in metres.
    let max_cell_step = fx
        .heights
        .chunks(width)
        .flat_map(|row| row.windows(2).map(|w| f64::from((w[1] - w[0]).abs())))
        .fold(0.0_f64, f64::max);
    let per_block = max_cell_step / fx.spec.blocks_per_cell as f64 / s.vertical_m_per_block;
    let allowed = per_block.ceil() as i32 + 1;
    let z = fx.spec.origin_z + fx.spec.size_blocks / 2;
    let surfaces: Vec<i32> = (fx.spec.origin_x..fx.spec.origin_x + fx.spec.size_blocks)
        .map(|x| column_at(&fx.columns, x, z, &s).surface_y)
        .collect();
    assert_eq!(surfaces.len(), 8192);
    let worst = surfaces
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .max()
        .expect("an 8192-block row");
    assert!(worst <= allowed, "step {worst} exceeds allowed {allowed}");
}

#[test]
fn find_spawn_is_dry_land_and_repeatable() {
    let fx = fixture();
    let s = ColumnSettings::default();
    let spawn = find_spawn(&fx.columns, &s).expect("seed 1 at the default scale has dry land");
    assert_eq!(find_spawn(&fx.columns, &s), Some(spawn));
    let column = column_at(&fx.columns, spawn.x, spawn.z, &s);
    assert_eq!(column.material, Material::Soil);
    assert_eq!(column.water_y, column.surface_y);
    assert_eq!(spawn.y, column.surface_y + 1);
}
