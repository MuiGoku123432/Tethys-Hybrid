//! `tethys report` at default world sizes (D-21): the counted D-09 checks pass on
//! fixed seeds, the event table covers every event id on the map, and the
//! continent directory holds only what `generate` writes (D-22).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Instant;

use tethys_engine::column::{ColumnSettings, column_from_height};
use tethys_engine::mapfile::{self, LayerData};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{Request, generate};
use tethys_engine::report::report;

/// A fresh `CARGO_TARGET_TMPDIR/{name}` directory.
fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("clear work dir");
    }
    dir
}

fn tethys_report(args: &[&str], out: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tethys"))
        .arg("report")
        .args(args)
        .arg("--out")
        .arg(out)
        .output()
        .expect("spawn tethys report")
}

/// File names in `dir` that are neither `continent-*.json` nor `*.tmap`.
fn foreign_files(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .expect("read continent dir")
        .map(|e| {
            e.expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|n| {
            let continent = n.starts_with("continent-") && n.ends_with(".json");
            !(continent || n.ends_with(".tmap"))
        })
        .collect()
}

/// The `tectonics/event_id` codes on the continent in `dir`, zero excluded.
fn map_event_ids(dir: &Path) -> BTreeSet<u8> {
    let tectonics = std::fs::read_dir(dir)
        .expect("read continent dir")
        .map(|e| e.expect("dir entry").path())
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("tectonics-"))
        })
        .expect("tectonics map file");
    let file = mapfile::read(&tectonics).expect("read tectonics map file");
    let layer = file
        .layers
        .into_iter()
        .find(|l| l.name == "event_id")
        .expect("event_id layer");
    let LayerData::U8(ids) = layer.data else {
        panic!("event_id is not u8");
    };
    ids.into_iter().filter(|&id| id != 0).collect()
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "full-size report runs in release (D-17): cargo test --release -p tethys-cli --test report"
)]
fn report_passes_on_seed_1_with_determinism_and_lists_every_event() {
    let out = fresh_dir("report-it");
    let started = Instant::now();
    let output = tethys_report(&["--seed", "1", "--k", "0,0", "--orders", "2"], &out);
    let stdout = String::from_utf8_lossy(&output.stdout);
    println!("{stdout}");
    println!("wall time: {:.1} s", started.elapsed().as_secs_f64());
    assert!(
        output.status.success(),
        "report failed:\n{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    for name in [
        "coast_step",
        "build_top",
        "enclosed_water",
        "belts_traced",
        "criterion5",
        "determinism",
    ] {
        let pass = format!("PASS {name}: ");
        assert!(
            stdout.lines().any(|l| l.starts_with(&pass)),
            "{name}: {stdout}"
        );
    }
    assert!(stdout.lines().any(|l| l == "checks failed: 0"), "{stdout}");
    for stat in [
        "tallest_peak",
        "retro_arc_belts",
        "mean_slope",
        "peak_orogeny",
        "slope_foothill",
        "slope_flank",
        "slope_crest",
        "young_belt_width_1000m",
        "young_belt_width_2000m",
        "regime_share",
        "back_arc",
        "foreland",
        "wedge_vs_shortening",
        "collision_fold_band",
        "type_boundary_jump",
        "shortening_interior",
    ] {
        let line = format!("stat {stat}: ");
        assert!(
            stdout.lines().any(|l| l.starts_with(&line)),
            "{stat}: {stdout}"
        );
    }

    assert!(
        stdout
            .lines()
            .any(|l| l == "event id kind plates start_myr end_myr peak_mm_yr"),
        "{stdout}"
    );
    let rows: Vec<Vec<&str>> = stdout
        .lines()
        .filter(|l| l.starts_with("event ") && !l.starts_with("event id "))
        .map(|l| l.split(' ').collect())
        .collect();
    assert!(rows.iter().all(|r| r.len() == 7), "{rows:?}");
    let ids: Vec<u8> = rows
        .iter()
        .map(|r| r[1].parse().expect("event id"))
        .collect();
    let in_order: Vec<u8> = (1..=ids.len()).map(|i| i as u8).collect();
    assert_eq!(ids, in_order, "one row per event, in id order");

    let continent = out.join("1").join("k0_0");
    let table: BTreeSet<u8> = ids.into_iter().collect();
    let missing: Vec<u8> = map_event_ids(&continent)
        .difference(&table)
        .copied()
        .collect();
    assert!(
        missing.is_empty(),
        "event ids on the map but not in the table: {missing:?}"
    );
    assert_eq!(foreign_files(&continent), Vec::<String>::new());
    assert!(
        !out.join("determinism-1").exists(),
        "determinism trees removed"
    );
    assert!(
        !out.join("criterion5-1").exists(),
        "criterion-5 variants removed"
    );
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "full-size report runs in release (D-17): cargo test --release -p tethys-cli --test report"
)]
fn orders_0_skips_determinism_and_orders_1_is_rejected() {
    let out = fresh_dir("report-orders");
    let output = tethys_report(&["--seed", "1", "--orders", "1"], &out);
    assert!(!output.status.success(), "--orders 1 must fail");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("--orders must be 0 or at least 2"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let output = tethys_report(&["--seed", "1", "--orders", "0"], &out);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{stdout}");
    assert!(
        stdout.lines().any(|l| l == "SKIP determinism: --orders 0"),
        "{stdout}"
    );
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "full-size report runs in release (D-17): cargo test --release -p tethys-cli --test report"
)]
fn library_report_passes_on_seeds_2_and_3() {
    let out = fresh_dir("report-lib");
    for seed in [2, 3] {
        let r = report(seed, &[(0, 0)], &Overrides::default(), &out, None)
            .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let continent = &r.continents[0];
        for check in &continent.checks {
            println!("seed {seed}: {} {}", check.name, check.detail);
        }
        assert_eq!(continent.checks.len(), 5, "seed {seed}");
        assert!(!continent.events.is_empty(), "seed {seed}: event table");
        assert!(r.determinism.is_none(), "seed {seed}");
        let failed: Vec<_> = r.failures().collect();
        assert!(failed.is_empty(), "seed {seed}: {failed:?}");

        // The tallest-peak statistic is the highest relief/height above sea
        // level, taken to a block y by the column rule.
        let stats = &continent.stats;
        println!("seed {seed}: {stats:?}");
        let overrides = Overrides::default();
        let run = generate(&Request {
            seed,
            k: (0, 0),
            overrides: &overrides,
            out_dir: &out,
            through: None,
            no_cache: false,
        })
        .expect("cached generate");
        let relief = run
            .stages
            .iter()
            .find(|s| s.name == "relief")
            .expect("relief stage");
        let height = mapfile::read(&relief.path)
            .expect("read relief map file")
            .layers
            .into_iter()
            .find(|l| l.name == "height")
            .expect("height layer");
        let LayerData::F32(height) = height.data else {
            panic!("height is not f32");
        };
        let top = height.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let peak_m = top - run.continent.sea_level_m;
        assert_eq!(stats.peak_m, peak_m, "seed {seed}");
        let column = column_from_height(f64::from(peak_m), &ColumnSettings::default());
        assert_eq!(stats.peak_y, column.surface_y, "seed {seed}");
        assert!(stats.retro_arc_cells > 0, "seed {seed}: retro-arc belts");
        assert!(
            stats.young_slope.cells > 0 && stats.old_slope.cells > 0,
            "seed {seed}"
        );
    }
}

/// Width and height of the PNG at `path`, from its header.
fn png_size(path: &Path) -> (u32, u32) {
    let bytes = std::fs::read(path).expect("read png");
    let be = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().expect("4 bytes"));
    (be(16), be(20))
}

/// `tethys report --world` on seed 1 at 98,304 blocks with two neighbouring
/// regions prints every world number, each followed by its filter in
/// brackets: land share, continents, islands by type, hypsometry, the seam
/// statistic over their one shared edge, the swap statistic over their 8 km
/// windows, and creation time, memory and disk. `tethys render --world` then
/// draws the whole world, one broad chunk and one region from that cache.
#[test]
#[ignore = "a 98,304-block world creation and two regions; run with --ignored"]
fn the_world_report_prints_every_number_with_its_filter_and_the_world_renders() {
    let out = fresh_dir("report-world");
    let width = "world_map.world_width_blocks=100000";
    let output = Command::new(env!("CARGO_BIN_EXE_tethys"))
        .args(["report", "--world", "--seed", "1", "--set", width])
        .args(["--only", "6,1", "--only", "6,2", "--workers", "2", "--out"])
        .arg(&out)
        .output()
        .expect("spawn tethys report --world");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let line = |prefix: &str| {
        stdout
            .lines()
            .find(|l| l.starts_with(prefix))
            .unwrap_or_else(|| panic!("no {prefix:?} line in:\n{stdout}"))
            .to_owned()
    };
    assert!(line("creation: ").contains(" s "), "{stdout}");
    assert!(
        line("regions: 64 (2 selected): 2 built").contains("ocean-only"),
        "{stdout}"
    );
    for prefix in [
        "land share: ",
        "continents: ",
        "islands: ",
        "hypsometry: ",
        "ranges at 500 m: ",
        "ranges at 1000 m: ",
        "ranges at 1500 m: ",
        "ranges at 2000 m: ",
        "land hypsometry: ",
        "grid steps: ",
        "upland by last setting at 1000 m: ",
        "upper-plate regime on continental crust: ",
        "regime cause: ",
        "slab dip: ",
        "dynamic topography: ",
        "uplift rate: ",
        "hotspot tracks: ",
        "plumes: ",
        "stalled plates: ",
        "stalled plates over time: ",
        "stalled trench: ",
        "slab mass deposited while stalled: ",
        "stall onsets: ",
        "chains: ",
        "swells: ",
        "swell: ",
        "level upland: ",
        "plateau: ",
        "headroom: ",
    ] {
        assert!(line(prefix).ends_with(']'), "{prefix}: {stdout}");
    }
    assert!(line("seams: 1 shared edges").ends_with(']'), "{stdout}");
    // 38 x 38 windows of 20 detail cells in each 768-cell core.
    assert!(line("swap: 2888 windows").contains("tolerance"), "{stdout}");
    assert!(line("disk: ").contains("2 region files"), "{stdout}");

    let images = out.join("images");
    for (extra, size) in [
        // 3,072 broad cells a side, two to an overview pixel.
        (&[][..], (1536, 1536)),
        (&["--tile", "1,0"][..], (1024, 1024)),
        (&["--region", "6,2"][..], (768, 768)),
    ] {
        let render = Command::new(env!("CARGO_BIN_EXE_tethys"))
            .args([
                "render", "--world", "--seed", "1", "--set", width, "--cache",
            ])
            .arg(&out)
            .arg("--out")
            .arg(&images)
            .args(extra)
            .output()
            .expect("spawn tethys render --world");
        let printed = String::from_utf8_lossy(&render.stdout);
        assert!(
            render.status.success(),
            "{extra:?}: {}",
            String::from_utf8_lossy(&render.stderr)
        );
        assert_eq!(png_size(Path::new(printed.trim())), size, "{extra:?}");
    }
    let _ = std::fs::remove_dir_all(&out);
}
