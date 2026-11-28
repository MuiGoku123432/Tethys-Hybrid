//! The game's block columns are the viewer's: a finite world opened the way the mod
//! opens it (`OpenWorld`) gives, block for block, the columns the viewer's profile
//! reads back from the same files on disk, across a region seam and at the playable
//! edge. Creates a real world (minutes, several GB), so it is ignored by default:
//!
//! `cargo test --release -p tethys-render --test game_columns -- --ignored --nocapture`
//!
//! `TETHYS_GATE_SEED` (default 1) and `TETHYS_GATE_WIDTH` (default 100000, 98,304
//! playable blocks) pick the world.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

use tethys_engine::column::{Column, ColumnSettings, Material, ocean_column};
use tethys_engine::params::{DETAIL_CELL_BLOCKS, Overrides, REGION_CORE_BLOCKS, REGION_CORE_CELLS};
use tethys_engine::pipeline::EngineError;
use tethys_engine::report::world::{CensusGrid, SEA_LEVEL_M, census_labelled};
use tethys_engine::world::inputs::HISTORY_SIDECAR;
use tethys_engine::world::sample::{tap_cells, world_column};
use tethys_engine::world::session::OpenWorld;
use tethys_engine::world::{Progress, Stage, WorldConfig};
use tethys_render::profile::read_world_profile;
use tethys_render::world::{DetailSource, WorldFiles};

/// A fresh directory under the system temp dir, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("tethys-game-columns-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn env_or<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

#[test]
#[ignore = "creates a real finite world: minutes and several GB"]
fn game_columns_equal_viewer_profile_columns() {
    let seed: u64 = env_or("TETHYS_GATE_SEED", 1);
    let width: i64 = env_or("TETHYS_GATE_WIDTH", 100_000);
    let settings = ColumnSettings::default();
    let overrides = Overrides::from_json_bytes(
        format!(r#"{{"world_map":{{"world_width_blocks":{width}}}}}"#).as_bytes(),
    )
    .expect("valid overrides");
    let dir = TempDir::new();

    // The game side, as the mod opens it.
    let started = Instant::now();
    let reports = Mutex::new(Vec::new());
    let game = OpenWorld::open(
        &dir.0,
        seed,
        &overrides,
        settings,
        &|p| reports.lock().expect("progress sink").push(p),
        &|m| println!("log: {m}"),
    )
    .expect("world creation");
    println!("creation: {:.1} s", started.elapsed().as_secs_f64());
    // Creation reports a percent that never falls and ends at 100, in the stage order.
    let reports = reports.into_inner().expect("progress sink");
    let percents: Vec<u32> = reports.iter().map(|p| p.percent()).collect();
    println!("progress: {} reports", percents.len());
    assert!(
        percents.windows(2).all(|w| w[0] <= w[1]),
        "the creation percent fell"
    );
    assert_eq!(percents.last(), Some(&100), "creation did not end at 100");
    let first_of = |stage: Stage| reports.iter().position(|p| p.stage == stage);
    let order: Vec<_> = [
        Stage::Tectonics,
        Stage::Cut,
        Stage::Broad,
        Stage::BroadFiles,
        Stage::HistoryFiles,
    ]
    .iter()
    .map(|&s| first_of(s).expect("every creation stage reports"))
    .collect();
    assert!(
        order.windows(2).all(|w| w[0] < w[1]),
        "stage order {order:?}"
    );
    let steps = reports
        .iter()
        .filter(|p| p.stage == Stage::Tectonics && p.total > 1)
        .count();
    assert!(steps > 1, "the history reports per step, saw {steps}");
    let config = WorldConfig::resolve(seed, &overrides).expect("resolved world");
    let side = config.spec.geometry.regions_per_side();
    let playable = config.spec.geometry.playable_blocks;

    // (a) A chunk inside region (3, 2) (the spawn's chunk where the world has no such
    // region), and the spawn's own chunk.
    let spawn = game.spawn().expect("a spawn");
    println!("spawn: {},{},{}", spawn.x, spawn.y, spawn.z);
    let chunk_of = |block: i64| i32::try_from(block.div_euclid(16)).expect("chunk index");
    let mut chunks = vec![(chunk_of(spawn.x), chunk_of(spawn.z))];
    let core = REGION_CORE_BLOCKS;
    let seam_row = 2 * core + core / 2;
    if side > 4 {
        chunks.insert(0, (chunk_of(3 * core + core / 2), chunk_of(seam_row)));
    }
    let mut game_chunks = Vec::new();
    for &(cx, cz) in &chunks {
        let columns = game.fill_chunk(cx, cz).expect("chunk columns");
        assert_eq!(columns.len(), 256);
        for (i, column) in columns.iter().enumerate() {
            let (x, z) = (
                i64::from(cx) * 16 + (i as i64 % 16),
                i64::from(cz) * 16 + (i as i64 / 16),
            );
            let single = game.column(x, z).expect("column");
            assert_eq!(*column, single, "fill_chunk and column differ at {x},{z}");
        }
        game_chunks.push(((cx, cz), columns));
    }

    // (b) Blocks across the x seam between region (3, 2) and its east neighbour: 32
    // blocks, and a wide row whose bilinear taps cross the seam both ways. And the four
    // seams of the spawn's region, 32 blocks across each.
    let seam_x = 4 * core;
    let row = |x0: i64, x1: i64, z: i64| -> Vec<(i64, i64)> { (x0..x1).map(|x| (x, z)).collect() };
    let column_of =
        |z0: i64, z1: i64, x: i64| -> Vec<(i64, i64)> { (z0..z1).map(|z| (x, z)).collect() };
    let (spawn_rx, spawn_rz) = (spawn.x / core, spawn.z / core);
    let mut rows: Vec<(String, Vec<(i64, i64)>)> = vec![
        (
            "seam (3,2)|(4,2)".to_owned(),
            row(seam_x - 16, seam_x + 16, seam_row),
        ),
        (
            "wide row over (3,2)|(4,2)".to_owned(),
            row(seam_x - 600, seam_x + 600, seam_row),
        ),
    ];
    for (name, dx, dz) in [
        ("east", 1, 0),
        ("west", 0, 0),
        ("south", 0, 1),
        ("north", 0, 0),
    ] {
        let horizontal = name == "east" || name == "west";
        let seam = if horizontal {
            (spawn_rx + dx) * core
        } else {
            (spawn_rz + dz) * core
        };
        if seam <= 16 || seam >= playable - 16 {
            continue;
        }
        let blocks = if horizontal {
            row(seam - 16, seam + 16, spawn.z)
        } else {
            column_of(seam - 16, seam + 16, spawn.x)
        };
        rows.push((format!("spawn region {name} seam"), blocks));
    }
    // (c) The edges of the playable square on one row.
    rows.push((
        "playable edges".to_owned(),
        [-1, 0, playable - 1, playable]
            .into_iter()
            .map(|x| (x, playable / 2))
            .collect(),
    ));
    // The game computes every row before the viewer reads the files, so every region a
    // row needs is on disk by then.
    let game_rows: Vec<Vec<Column>> = rows
        .iter()
        .map(|(_, blocks)| {
            blocks
                .iter()
                .map(|&(x, z)| game.column(x, z).expect("column"))
                .collect()
        })
        .collect();

    // The viewer side, built independently from disk the way the viewer does.
    let key = config.key();
    let files = WorldFiles::open(&dir.0, &config.spec, key)
        .expect("readable world files")
        .expect("the game wrote every broad file");
    let layout = files.layout();
    let broad = files.load_broad_heights().expect("broad heights");
    let mut regions = BTreeMap::new();
    for index in (0..side * side).map(|i| (i % side, i / side)) {
        if let Some(heights) = files.load_region_height(index).expect("region file") {
            regions.insert(index, heights);
        }
    }
    println!(
        "regions on disk: {} of {}; (3,2) {}, (4,2) {}",
        regions.len(),
        side * side,
        regions.contains_key(&(3, 2)),
        regions.contains_key(&(4, 2)),
    );
    assert!(!regions.is_empty(), "the game built no region");
    let viewer = DetailSource::new(&layout, &broad, &regions);

    // (e) The spawn rule, checked independently: a census of the playable broad heights read from
    // the files labels the continents, and the spawn is a dry soil block of a continent cell.
    let started = Instant::now();
    let n = layout.broad_cells as usize;
    let apron = i64::from(layout.broad_apron);
    let cell_blocks = config.spec.geometry.broad_cell_blocks;
    let land: Vec<bool> = (0..n * n)
        .map(|i| broad.grid(apron + (i % n) as i64, apron + (i / n) as i64) > SEA_LEVEL_M)
        .collect();
    let never = vec![false; n * n];
    let (census, labels) = census_labelled(&CensusGrid {
        w: n,
        h: n,
        cell_blocks,
        land: &land,
        continental: &never,
        rifted: &never,
        volcanoes: &[],
    });
    println!(
        "census: {:.1} s, {} continents, largest {:.0} km2",
        started.elapsed().as_secs_f64(),
        census.continents.len(),
        census.continents.first().map_or(0.0, |c| c.area_km2),
    );
    let spawn_cell = (
        usize::try_from(spawn.x / cell_blocks).expect("spawn cell x"),
        usize::try_from(spawn.z / cell_blocks).expect("spawn cell z"),
    );
    let label = labels[spawn_cell.1 * n + spawn_cell.0];
    println!("spawn cell {spawn_cell:?} is on continent {label}");
    assert_ne!(label, u32::MAX, "the spawn is not on a continent cell");
    let at_spawn = world_column(&viewer, (spawn.x, spawn.z), &settings);
    assert_eq!(at_spawn.material, Material::Soil, "spawn is not soil");
    assert_eq!(at_spawn.water_y, at_spawn.surface_y, "spawn is not dry");
    assert_eq!(
        spawn.y,
        at_spawn.surface_y + 1,
        "spawn y is not the first air block"
    );
    assert_eq!(
        game.spawn().expect("a spawn"),
        spawn,
        "the spawn moved between calls"
    );

    let (mut compared, mut seams_between_built) = (0_usize, 0_usize);
    let mut check = |x: i64, z: i64, game: &Column| {
        let seen = world_column(&viewer, (x, z), &settings);
        assert_eq!(game.surface_y, seen.surface_y, "surface_y at {x},{z}");
        assert_eq!(game.water_y, seen.water_y, "water_y at {x},{z}");
        assert_eq!(game.material, seen.material, "material at {x},{z}");
        compared += 1;
    };

    // Whole chunks: game fill_chunk against the viewer's column rule.
    for ((cx, cz), columns) in &game_chunks {
        for (i, column) in columns.iter().enumerate() {
            let (x, z) = (
                i64::from(*cx) * 16 + (i as i64 % 16),
                i64::from(*cz) * 16 + (i as i64 / 16),
            );
            check(x, z, column);
        }
        // And the viewer's profile, row by row through the chunk.
        for row in 0..16 {
            let (x0, z) = (i64::from(*cx) * 16, i64::from(*cz) * 16 + row);
            let profile = read_world_profile(&viewer, (x0, z), (x0 + 15, z), &settings);
            assert_eq!(profile.blocks.len(), 16);
            for (&(x, z), &surface_y) in profile.blocks.iter().zip(&profile.surface_y) {
                let column = game.column(x, z).expect("column");
                assert_eq!(column.surface_y, surface_y, "profile surface_y at {x},{z}");
            }
        }
    }

    // The rows, through the profile (where the line is straight and inside the square)
    // and the column rule.
    for ((name, blocks), columns) in rows.iter().zip(&game_rows) {
        let inside = blocks
            .iter()
            .all(|&(x, z)| (0..playable).contains(&x) && (0..playable).contains(&z));
        if inside {
            let (a, b) = (blocks[0], blocks[blocks.len() - 1]);
            let profile = read_world_profile(&viewer, a, b, &settings);
            assert_eq!(profile.blocks.len(), blocks.len(), "{name}");
            for ((&(x, z), &surface_y), column) in
                profile.blocks.iter().zip(&profile.surface_y).zip(columns)
            {
                assert_eq!(
                    column.surface_y, surface_y,
                    "{name}: profile surface_y at {x},{z}"
                );
            }
        }
        for (&(x, z), column) in blocks.iter().zip(columns) {
            if x < 0 || z < 0 || x >= playable || z >= playable {
                assert_eq!(
                    *column,
                    ocean_column(&settings),
                    "{name}: outside at {x},{z}"
                );
            }
            check(x, z, column);
        }
        let region_of = |&(x, z): &(i64, i64)| {
            let index = |v: i64| u32::try_from(v.div_euclid(core)).unwrap_or(u32::MAX);
            (index(x), index(z))
        };
        let (first, last) = (region_of(&blocks[0]), region_of(&blocks[blocks.len() - 1]));
        let both_built = regions.contains_key(&first) && regions.contains_key(&last);
        println!("{name}: regions {first:?} and {last:?}, both built: {both_built}");
        if both_built && first != last {
            seams_between_built += 1;
        }
    }
    assert_eq!(playable % DETAIL_CELL_BLOCKS, 0);
    println!("seams between two built regions: {seams_between_built}");

    println!("compared blocks: {compared}");
    assert!(compared >= 1_000, "only {compared} blocks compared");

    // (d) Reopen: the saved world is read back, not created again. One built region
    // file is deleted first; the reopened game builds it again, byte for byte, and
    // every column of the first session comes back the same.
    let lost = *regions.keys().next().expect("a built region");
    let lost_path = files.region_path(lost);
    let saved = dir.0.join("saved-region.tmap");
    std::fs::copy(&lost_path, &saved).expect("keep the region's bytes");
    std::fs::remove_file(&lost_path).expect("delete the region file");
    let history = files.dirs.sidecar_path(HISTORY_SIDECAR, &key);
    let history_written = std::fs::metadata(&history)
        .expect("the game wrote the history sidecar")
        .modified()
        .expect("modification time");
    drop(game);

    let started = Instant::now();
    let read = Mutex::new(Vec::new());
    let reopened = OpenWorld::open(
        &dir.0,
        seed,
        &overrides,
        settings,
        &|p| read.lock().expect("progress sink").push(p),
        &|m| panic!("reopen fell back to creation: {m}"),
    )
    .expect("world reopen");
    let read = read.into_inner().expect("progress sink");
    assert!(
        read.iter().all(|p| p.stage == Stage::Reading),
        "a reopen reports only reading: {read:?}"
    );
    assert_eq!(read.last().map(Progress::percent), Some(100));
    println!("reopen: {:.1} s", started.elapsed().as_secs_f64());
    let history_now = std::fs::metadata(&history)
        .expect("the history sidecar is still there")
        .modified()
        .expect("modification time");
    assert_eq!(history_written, history_now, "the world was created again");

    assert_eq!(
        reopened.spawn().expect("a spawn"),
        spawn,
        "the spawn moved after a reopen"
    );

    // The warm-up builds every region the spawn area reads and reports Spawn from 0 to n of n.
    let started = Instant::now();
    let warmed = Mutex::new(Vec::new());
    reopened
        .warm((spawn.x, spawn.z), 512, &|p| {
            warmed.lock().expect("progress sink").push(p);
        })
        .expect("warm");
    println!("warm: {:.1} s", started.elapsed().as_secs_f64());
    let warmed = warmed.into_inner().expect("progress sink");
    let total = warmed.last().expect("warm reports").total;
    assert!(
        warmed
            .iter()
            .all(|p| p.stage == Stage::Spawn && p.total == total)
    );
    assert_eq!(warmed.first().map(|p| p.done), Some(0));
    assert_eq!(warmed.last().map(|p| p.done), Some(total));
    assert!(warmed.windows(2).all(|w| w[0].done <= w[1].done));
    let needed = {
        let (xs, zs) = (
            tap_cells(spawn.x - 512, spawn.x + 512),
            tap_cells(spawn.z - 512, spawn.z + 512),
        );
        let core = i64::from(REGION_CORE_CELLS);
        let index =
            |v: i64| u32::try_from(v.clamp(0, i64::from(side) * core - 1) / core).expect("index");
        let mut needed = Vec::new();
        for rz in index(zs.0)..=index(zs.1) {
            for rx in index(xs.0)..=index(xs.1) {
                needed.push((rx, rz));
            }
        }
        needed
    };
    let on_disk = needed.iter().filter(|&&i| files.region_built(i)).count();
    println!(
        "warm: {total} regions reported, {on_disk} of {} read files exist",
        needed.len()
    );
    assert_eq!(
        on_disk as u64, total,
        "a region the spawn area reads is not built"
    );
    assert!(
        files.region_built((
            u32::try_from(spawn.x / core).expect("region"),
            u32::try_from(spawn.z / core).expect("region")
        )),
        "the spawn's own region is not built"
    );
    for radius in [-1, playable + 1] {
        let refused = reopened.warm((spawn.x, spawn.z), radius, &|_| {});
        assert!(
            matches!(refused, Err(EngineError::Param(_))),
            "radius {radius}: {refused:?}"
        );
    }

    let started = Instant::now();
    let mut reopen_compared = 0_usize;
    for ((cx, cz), columns) in &game_chunks {
        let again = reopened.fill_chunk(*cx, *cz).expect("chunk columns");
        assert_eq!(&again, columns, "chunk {cx},{cz} differs after reopen");
        reopen_compared += again.len();
    }
    for ((name, blocks), columns) in rows.iter().zip(&game_rows) {
        for (&(x, z), column) in blocks.iter().zip(columns) {
            let again = reopened.column(x, z).expect("column");
            assert_eq!(again, *column, "{name}: {x},{z} differs after reopen");
            reopen_compared += 1;
        }
    }
    println!(
        "columns after reopen: {reopen_compared} equal, {:.1} s",
        started.elapsed().as_secs_f64()
    );
    let (lx, lz) = (
        i64::from(lost.0) * core + core / 2,
        i64::from(lost.1) * core + core / 2,
    );
    reopened
        .column(lx, lz)
        .expect("a column of the lost region");
    assert_eq!(
        std::fs::read(&lost_path).expect("the region was built again"),
        std::fs::read(&saved).expect("saved bytes"),
        "region {lost:?} differs after it was built again"
    );
}
