//! The level-of-detail world the viewer draws: region tiles with a one-cell
//! apron stitch into the same pixels as one window over both, an unbuilt
//! neighbour's apron comes from the broad pass, every texture fits the GPU
//! limit at every supported width, zooming walks the three draw levels, and the
//! world cell reader takes the region where it is built and the broad pass
//! where it is not.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tethys_engine::params::{DETAIL_CELL_BLOCKS, REGION_CORE_CELLS, WorldGeometry, WorldMapParams};
use tethys_engine::pipeline::{WorldDirs, WorldSpec};
use tethys_engine::stages::broad::{Broad, BroadParams, write_broad};
use tethys_engine::stages::region::{CoreLayers, region_key_of, write_region};
use tethys_engine::world::cut::Crop;
use tethys_render::cell::{CellValue, WorldSource, read_world_cell};
use tethys_render::world::{
    BroadHeights, DetailSource, Level, WorldFiles, WorldLayout, chunk_tile, crop_apron,
    detail_tile, overview, region_tile, resolve_world,
};
use tethys_render::{RenderOpts, Rgba};

const CORE: usize = REGION_CORE_CELLS as usize;

fn geometry(width: i64) -> WorldGeometry {
    WorldMapParams {
        world_width_blocks: width,
        ..WorldMapParams::default()
    }
    .geometry()
    .expect("a supported width")
}

fn opts(hillshade: bool) -> RenderOpts {
    RenderOpts {
        cmap: None,
        range: None,
        log: false,
        hillshade,
    }
}

/// A smooth broad surface over the whole broad grid (apron included):
/// ocean in the west, land rising to the east, with a gentle swell.
fn broad_of(layout: &WorldLayout) -> BroadHeights {
    let cells = layout.broad_grid_cells() as usize;
    let height = (0..cells * cells)
        .map(|i| {
            let (x, z) = ((i % cells) as f64, (i / cells) as f64);
            (-3000.0 + 1.5 * x + 400.0 * (z / 37.0).sin() * (x / 53.0).cos()) as f32
        })
        .collect();
    BroadHeights::new(layout, height)
}

/// Region detail with relief the broad pass lacks, at world detail cells.
fn region_of(index: (u32, u32)) -> Vec<f32> {
    (0..CORE * CORE)
        .map(|i| {
            let x = (index.0 as usize * CORE + i % CORE) as f64;
            let z = (index.1 as usize * CORE + i / CORE) as f64;
            (-2900.0 + 0.75 * x + 150.0 * (x / 3.0).sin() + 90.0 * (z / 5.0).cos()) as f32
        })
        .collect()
}

/// Pixels `x0..x0 + w` of every row of `img`.
fn columns(img: &Rgba, x0: u32, w: u32) -> Vec<u8> {
    let row = img.width as usize * 4;
    (0..img.height as usize)
        .flat_map(|z| {
            let start = z * row + x0 as usize * 4;
            img.pixels[start..start + w as usize * 4].iter().copied()
        })
        .collect()
}

#[test]
fn adjacent_region_tiles_with_aprons_stitch_to_one_window() {
    let layout = WorldLayout::new(&geometry(100_000));
    let broad = broad_of(&layout);
    let mut regions = BTreeMap::new();
    for index in [(2, 3), (3, 3)] {
        regions.insert(index, region_of(index));
    }
    let src = DetailSource::new(&layout, &broad, &regions);
    for hillshade in [true, false] {
        let r = resolve_world(&layout, &broad, &opts(hillshade)).unwrap();
        let west = crop_apron(&region_tile(&src, (2, 3), &r));
        let east = crop_apron(&region_tile(&src, (3, 3), &r));
        let (x0, z0) = (2 * CORE as i64, 3 * CORE as i64);
        let both = crop_apron(&detail_tile(&src, (x0, z0), (2 * CORE, CORE), &r));
        assert_eq!((west.width, west.height), (CORE as u32, CORE as u32));
        assert_eq!((both.width, both.height), (2 * CORE as u32, CORE as u32));
        let c = CORE as u32;
        assert!(
            columns(&both, 0, c) == west.pixels,
            "west tile, hs {hillshade}"
        );
        assert!(
            columns(&both, c, c) == east.pixels,
            "east tile, hs {hillshade}"
        );
    }
}

#[test]
fn an_unbuilt_neighbour_lends_its_apron_from_the_broad_pass() {
    let layout = WorldLayout::new(&geometry(100_000));
    let broad = broad_of(&layout);
    let mut regions = BTreeMap::new();
    regions.insert((2, 3), region_of((2, 3)));
    let src = DetailSource::new(&layout, &broad, &regions);

    // The east apron column of region (2, 3) lies in unbuilt region (3, 3).
    let x = 3 * CORE as i64;
    for z in [3 * CORE as i64, 3 * CORE as i64 + 400] {
        let (height, from) = src.cell(x, z);
        assert_eq!(from, None);
        assert_eq!(height, broad.detail(x, z));
        // The broad pass is a smooth surface, not an empty one.
        assert!(height.is_finite() && height != 0.0);
    }
    // Inside the region the core is taken as it is.
    let (height, from) = src.cell(x - 1, 3 * CORE as i64);
    assert_eq!(from, Some((2, 3)));
    assert_eq!(height, region_of((2, 3))[CORE - 1]);

    let r = resolve_world(&layout, &broad, &opts(true)).unwrap();
    let tile = region_tile(&src, (2, 3), &r);
    let side = CORE as u32 + 2;
    assert_eq!((tile.width, tile.height), (side, side));
    for px in tile.pixels.as_chunks::<4>().0 {
        assert_eq!(px[3], 255, "a transparent pixel");
        assert_ne!(&px[..3], &[0, 0, 0], "a black pixel");
    }
    // A tile at the world's corner reaches past the playable edge into the
    // broad apron, which is drawn too.
    let corner = region_tile(&src, (0, 0), &r);
    assert!(
        corner
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|px| px[3] == 255 && px[..3] != [0, 0, 0])
    );
}

#[test]
fn the_overview_of_a_98304_world_fits_the_gpu_texture_limit() {
    let layout = WorldLayout::new(&geometry(100_000));
    assert_eq!(layout.detail_cells, 6144);
    let broad = broad_of(&layout);
    let r = resolve_world(&layout, &broad, &opts(true)).unwrap();
    for max_side in [2048, 4096, 8192, 16384] {
        let img = overview(&layout, &broad, max_side, &r);
        assert!(
            img.width <= max_side && img.height <= max_side,
            "{max_side}"
        );
        assert_eq!(img.width, layout.overview_side(max_side));
        assert_eq!(img.pixels.len(), (img.width * img.height * 4) as usize);
    }
    let chunk = chunk_tile(&layout, &broad, (2, 2), 2048, &r);
    assert!(chunk.width <= 2048 && chunk.height <= 2048);
}

#[test]
fn every_width_draws_through_the_three_levels_within_the_gpu_limit() {
    for width in [196_608, 393_216] {
        let layout = WorldLayout::new(&geometry(width));
        for max_side in [2048, 8192, 16384] {
            for side in layout.texture_sides(max_side) {
                assert!(side <= max_side, "{width}: texture {side} over {max_side}");
            }
            // Zoom in from the whole world on a 1,400-pixel window to 64
            // pixels a detail cell.
            let mut levels = Vec::new();
            let mut ppc = 1400.0 / layout.detail_cells as f32;
            while ppc <= 64.0 {
                let level = layout.level(ppc, max_side);
                if levels.last() != Some(&level) {
                    levels.push(level);
                }
                ppc *= 1.1;
            }
            assert_eq!(
                levels,
                [Level::Overview, Level::Broad, Level::Region],
                "{width} at {max_side}"
            );
        }
    }
}

fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("render-world")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Broad files and one region file of a 98,304-block world, written by the
/// engine's own writers from the synthetic surfaces above.
fn synthetic_world(out: &Path) -> (WorldSpec, [u8; 32], BroadHeights) {
    let spec = WorldSpec::new(9, geometry(100_000));
    let key = [7u8; 32];
    let layout = WorldLayout::new(&spec.geometry);
    let heights = broad_of(&layout);
    let n = spec.geometry.domain_coarse_cells() as usize;
    let crop = Crop::choose(&vec![0.0; n * n], &spec.geometry);
    let cells = heights.height.len();
    let broad = Broad {
        spec: spec.broad(),
        elevation: heights.height.clone(),
        low_cause: vec![0; cells],
        zone_depth_m: vec![0.0; cells],
        height: heights.height.clone(),
        base_elevation: heights.height.clone(),
        band_widths_m: Vec::new(),
        oldest_widths_m: Vec::new(),
    };
    let p = BroadParams::default();
    let dirs = WorldDirs::new(out, spec.seed, &key);
    let files = write_broad(&dirs, &key, &spec, &crop, &broad, &p).unwrap();
    let index = (1, 2);
    let core = CoreLayers {
        x0: i64::from(index.0) * CORE as i64,
        z0: i64::from(index.1) * CORE as i64,
        w: CORE,
        h: CORE,
        height: region_of(index),
        orogeny: vec![2; CORE * CORE],
        orogeny_age: vec![55.0; CORE * CORE],
        fold_relief: vec![0.25; CORE * CORE],
    };
    let region_key = region_key_of(&key, &spec, &files, index);
    write_region(&dirs, &region_key, &spec, index, &core, &p).unwrap();
    (spec, key, heights)
}

#[test]
fn the_world_cell_reader_takes_the_region_where_built_and_the_broad_pass_elsewhere() {
    let out = fresh_dir("cell");
    let (spec, key, heights) = synthetic_world(&out);
    let files = WorldFiles::open(&out, &spec, key)
        .unwrap()
        .expect("every broad file is in the cache");
    assert!(files.region_built((1, 2)));
    assert!(!files.region_built((5, 5)));
    let broad = files.load_broad_heights().unwrap();
    assert!(broad.height == heights.height);

    // Detail cell (10, 20) of region (1, 2), at its centre block.
    let (dx, dz) = (CORE as i64 + 10, 2 * CORE as i64 + 20);
    let block = (dx * DETAIL_CELL_BLOCKS + 8, dz * DETAIL_CELL_BLOCKS + 8);
    let cell = read_world_cell(&files, &broad, block).unwrap();
    assert_eq!(cell.source, WorldSource::Region((1, 2)));
    assert_eq!(cell.height, region_of((1, 2))[20 * CORE + 10]);
    let region = cell.stages.iter().find(|s| s.stage == "region").unwrap();
    let orogeny = region
        .layers
        .iter()
        .find(|l| l.name == "orogeny_age")
        .unwrap();
    assert_eq!(orogeny.value, CellValue::F32(55.0));
    assert!(cell.stages.iter().any(|s| s.stage == "broad"));

    // A cell of unbuilt region (5, 5) reads the broad pass.
    let (dx, dz) = (5 * CORE as i64 + 300, 5 * CORE as i64 + 7);
    let block = (dx * DETAIL_CELL_BLOCKS + 8, dz * DETAIL_CELL_BLOCKS + 8);
    let cell = read_world_cell(&files, &broad, block).unwrap();
    assert_eq!(cell.source, WorldSource::Broad);
    assert_eq!(cell.height, broad.detail(dx, dz));
    assert!(cell.stages.iter().all(|s| s.stage != "region"));

    // Outside the playable world names the axis.
    assert!(read_world_cell(&files, &broad, (-1, 5)).is_err());
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn a_world_profile_samples_the_drawn_heights_block_by_block() {
    use tethys_engine::column::ColumnSettings;
    use tethys_render::profile::read_world_profile;
    let layout = WorldLayout::new(&geometry(100_000));
    let broad = broad_of(&layout);
    let mut regions = BTreeMap::new();
    regions.insert((0, 0), region_of((0, 0)));
    let src = DetailSource::new(&layout, &broad, &regions);
    // From the centre block of detail cell (10, 10) east across region (0, 0)
    // into unbuilt region (1, 0): every block, 25 m apart.
    let (a, b) = ((10 * 16 + 8, 10 * 16 + 8), (900 * 16 + 8, 10 * 16 + 8));
    let p = read_world_profile(&src, a, b, &ColumnSettings::default());
    // 14,241 blocks along the line: 4,096 evenly spaced samples.
    assert_eq!(p.blocks.len(), 4096);
    assert_eq!(p.blocks[0], a);
    // Block 8 of a 16-block cell sits 0.5 / 16 past the cell centre.
    let c = 10.0 + 0.5 / 16.0;
    assert_eq!(p.heights[0], src.height_at(c, c));
    assert_eq!(src.cell(10, 10).1, Some((0, 0)));
    assert_eq!(*p.blocks.last().unwrap(), b);
    assert_eq!(
        *p.heights.last().unwrap(),
        src.height_at(900.0 + 0.5 / 16.0, c)
    );
    assert_eq!(src.cell(900, 10).1, None);
    assert!((p.length_m - 890.0 * 16.0 * 25.0).abs() < 1e-9);
}
