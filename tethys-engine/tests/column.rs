//! The column rule on a generated 8192-block continent at the default scale
//! (25 m blocks, 16 blocks per 400 m cell) (COL-01).

use std::path::PathBuf;
use std::sync::OnceLock;

use tethys_engine::column::{
    Column, ColumnSettings, ContinentColumns, Material, SAND_FLOOR_M, VERTICAL_M_PER_BLOCK_DEFAULT,
    column_at, column_from_height, covering_continent, find_spawn, monotone_cubic, ocean_column,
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
/// centre of such a cell to the centre of its diagonal neighbour take values within
/// those four cells (the interpolant does not overshoot), so the band holds there.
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

/// The relief height at block `(x, z)`, restating the block-to-sample mapping
/// (D-06): cell-centre coordinates `u = (x - origin_x + 0.5) / blocks_per_cell - 0.5`
/// over the independently read heights. The interpolant itself is pinned by the
/// synthetic-grid tests below.
fn height_at_block(fx: &Fixture, x: i64, z: i64) -> f64 {
    let width = fx.spec.width_cells as usize;
    let rows = fx.spec.height_cells as usize;
    let cell = fx.spec.blocks_per_cell as f64;
    let coord = |block: i64, origin: i64| ((block - origin) as f64 + 0.5) / cell - 0.5;
    let (u, v) = (coord(x, fx.spec.origin_x), coord(z, fx.spec.origin_z));
    monotone_cubic(&fx.heights, width, rows, u, v)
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
    assert_eq!(VERTICAL_M_PER_BLOCK_DEFAULT, 5.0);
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
            surface_y: -511,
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
fn default_settings_put_sea_level_at_y_63_and_5_m_per_block() {
    let s = ColumnSettings::default();
    assert_eq!(column_from_height(0.0, &s).surface_y, 63);
    assert_eq!(column_from_height(700.0, &s).surface_y, 203);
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
    // 5500 m at 5 m per block is 1100 blocks below the water surface at y 63.
    assert_eq!(ocean_column(&deep).surface_y, 63 - 1100);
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
    let bpc = fx.spec.blocks_per_cell;
    // Largest height step between horizontally adjacent cells, in metres.
    let max_cell_step = fx
        .heights
        .chunks(width)
        .flat_map(|row| row.windows(2).map(|w| f64::from((w[1] - w[0]).abs())))
        .fold(0.0_f64, f64::max);
    // Along x each row's monotone cubic has slope at most twice its cell step (knot
    // slopes are capped at twice the smaller adjacent step). The pass along z moves
    // by at most (1 + 2 * 4/27 * 4) times the largest change of its four row values:
    // the value weights sum to one, each slope weight is at most 4/27 and each knot
    // slope moves by at most 4 times an input change.
    let per_block_m = (1.0 + 32.0 / 27.0) * 2.0 * max_cell_step / bpc as f64;
    let allowed = (per_block_m / s.vertical_m_per_block).ceil() as i32 + 1;
    let z = fx.spec.origin_z + fx.spec.size_blocks / 2;
    let xs = fx.spec.origin_x..fx.spec.origin_x + fx.spec.size_blocks;
    let surfaces: Vec<i32> = xs
        .clone()
        .map(|x| column_at(&fx.columns, x, z, &s).surface_y)
        .collect();
    assert_eq!(surfaces.len(), 8192);
    let worst = surfaces
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .max()
        .expect("an 8192-block row");
    assert!(worst <= allowed, "step {worst} exceeds allowed {allowed}");

    // The per-block slope changes smoothly: next to a cell centre it bends no more
    // than twice the most it bends inside a cell. Straight-line sampling bends only
    // at cell centres and would fail this.
    let heights: Vec<f64> = xs.map(|x| height_at_block(fx, x, z)).collect();
    let slopes: Vec<f64> = heights.windows(2).map(|p| p[1] - p[0]).collect();
    let (mut at_centres, mut inside) = (0.0_f64, 0.0_f64);
    for (i, pair) in slopes.windows(2).enumerate() {
        let bend = (pair[1] - pair[0]).abs();
        // The bend centred on block i + 1 spans blocks i ..= i + 2; a cell centre
        // lies between blocks bpc/2 - 1 and bpc/2 of each cell.
        let block = (i as i64 + 1) % bpc;
        if block == bpc / 2 - 1 || block == bpc / 2 {
            at_centres = at_centres.max(bend);
        } else {
            inside = inside.max(bend);
        }
    }
    assert!(inside > 0.0, "the row is not flat");
    assert!(
        at_centres <= 2.0 * inside,
        "slope bends {at_centres} m at cell centres against {inside} m inside cells"
    );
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

/// `monotone_cubic` sampled every 1/16 cell over a `w` x `h` field, as
/// `(x, z, value)` triples.
fn sample_grid(values: &[f32], w: usize, h: usize) -> Vec<(f64, f64, f64)> {
    let steps = |n: usize| (0..=(n - 1) * 16).map(|s| s as f64 / 16.0);
    steps(h)
        .flat_map(|z| steps(w).map(move |x| (x, z)))
        .map(|(x, z)| (x, z, monotone_cubic(values, w, h, x, z)))
        .collect()
}

#[test]
fn interpolant_equals_the_cell_value_at_every_cell_centre() {
    let (w, h) = (7, 5);
    // Irregular values, deterministic.
    let values: Vec<f32> = (0..w * h)
        .map(|i| ((i * 7919) % 613) as f32 * 3.25 - 900.0)
        .collect();
    for j in 0..h {
        for i in 0..w {
            let got = monotone_cubic(&values, w, h, i as f64, j as f64);
            assert_eq!(got, f64::from(values[j * w + i]), "cell ({i}, {j})");
        }
    }
}

#[test]
fn interpolant_stays_within_the_corner_cells_on_a_sharp_step() {
    // A 1000 m cliff along x = 3 and z = 2: the quadrant x >= 3, z >= 2 is high,
    // plus a gentle run on the high side so slopes differ around each cell.
    let (w, h) = (8, 6);
    let values: Vec<f32> = (0..w * h)
        .map(|n| {
            let (i, j) = (n % w, n / w);
            if i >= 3 && j >= 2 {
                1000.0 + 5.0 * i as f32
            } else {
                0.0
            }
        })
        .collect();
    for (x, z, got) in sample_grid(&values, w, h) {
        let (i, j) = (
            (x.floor() as usize).min(w - 2),
            (z.floor() as usize).min(h - 2),
        );
        let corners = [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)]
            .map(|(a, b)| f64::from(values[b * w + a]));
        let lo = corners.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = corners.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (lo..=hi).contains(&got),
            "({x}, {z}) = {got} outside corner range {lo}..={hi}"
        );
    }
}

#[test]
fn interpolant_keeps_a_single_cell_peak_at_full_height_on_its_centre() {
    let (w, h) = (7, 7);
    let mut values = vec![0.0_f32; w * h];
    values[3 * w + 3] = 500.0;
    let samples = sample_grid(&values, w, h);
    let (x, z, top) = samples
        .iter()
        .copied()
        .fold((0.0, 0.0, f64::NEG_INFINITY), |best, s| {
            if s.2 > best.2 { s } else { best }
        });
    assert_eq!(top, 500.0, "peak is not shaved");
    assert_eq!((x, z), (3.0, 3.0), "maximum sits on the peak cell centre");
    assert!(
        samples.iter().all(|s| s.2 >= 0.0),
        "no undershoot around the peak"
    );
}

#[test]
fn per_block_slope_has_no_kink_at_cell_boundaries() {
    // A slope that steepens cell by cell (10 m * i^2): bilinear sampling bends
    // by the change in cell step at every cell centre it crosses.
    let (w, h, bpc) = (8, 3, 16_i64);
    let values: Vec<f32> = (0..w * h)
        .map(|n| {
            let i = (n % w) as f32;
            10.0 * i * i
        })
        .collect();
    // Block-centre coordinate as `column_at` computes it.
    let u = |b: i64| (b as f64 + 0.5) / bpc as f64 - 0.5;
    // Straight-line interpolation along the middle row, for comparison.
    let linear = |b: i64| {
        let (x, i) = (u(b), u(b).floor() as usize);
        let (a, c) = (f64::from(values[w + i]), f64::from(values[w + i + 1]));
        a + (c - a) * (x - i as f64)
    };
    let cubic = |b: i64| monotone_cubic(&values, w, h, u(b), 1.0);
    // Blocks from the centre of cell 1 to the centre of cell 6 keep clear of the
    // clamped edges.
    let blocks: Vec<i64> = (bpc + bpc / 2..6 * bpc + bpc / 2).collect();
    let largest_kink = |f: &dyn Fn(i64) -> f64| {
        let slopes: Vec<f64> = blocks.windows(2).map(|p| f(p[1]) - f(p[0])).collect();
        slopes
            .windows(2)
            .map(|s| (s[1] - s[0]).abs())
            .fold(0.0_f64, f64::max)
    };
    let (kink, bilinear_kink) = (largest_kink(&cubic), largest_kink(&linear));
    // Each cell centre sits halfway between two block centres, so the 20 m growth
    // in cell step bends the straight-line slope by 20 / 16 / 2 m twice.
    assert!((bilinear_kink - 0.625).abs() < 1e-9, "{bilinear_kink}");
    assert!(
        kink <= bilinear_kink / 3.0,
        "largest per-block slope change {kink} m against bilinear's {bilinear_kink} m"
    );
}
