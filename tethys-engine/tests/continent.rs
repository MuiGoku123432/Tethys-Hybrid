//! generate: override sections, override key order, the continent file path and
//! stage map files reused from the cache.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use tethys_engine::mapfile::{self, LayerData};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{EngineError, Request, Run, StageRecord, generate};
use tethys_engine::stages::PIPELINE;

fn fresh_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("continent")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn overrides(json: &str) -> Overrides {
    Overrides::from_json_bytes(json.as_bytes()).expect("valid override document")
}

fn run(overrides: &Overrides, dir_name: &str) -> Result<PathBuf, EngineError> {
    let out = fresh_dir(dir_name);
    let req = Request {
        seed: 42,
        k: (0, 0),
        overrides,
        out_dir: &out,
        through: None,
        no_cache: false,
    };
    generate(&req).map(|run| run.continent_path)
}

fn file_name(overrides: &Overrides, dir_name: &str) -> OsString {
    let path = run(overrides, dir_name).expect("generate succeeds");
    path.file_name()
        .expect("continent file name")
        .to_os_string()
}

fn param_field(result: Result<PathBuf, EngineError>) -> String {
    match result {
        Err(EngineError::Param(e)) => e.field,
        other => panic!("expected a parameter error, got {other:?}"),
    }
}

#[test]
fn unknown_section_is_rejected_by_name() {
    let result = run(&overrides(r#"{"bogus":{"x":1}}"#), "unknown-section");
    assert_eq!(param_field(result), "bogus");
}

#[test]
fn unknown_world_field_is_rejected_by_name() {
    let result = run(&overrides(r#"{"world":{"bogus":1}}"#), "unknown-field");
    assert_eq!(param_field(result), "world.bogus");
}

#[test]
fn invalid_world_value_is_rejected_by_name() {
    let result = run(
        &overrides(r#"{"world":{"size_min_blocks":1024}}"#),
        "invalid-value",
    );
    assert_eq!(param_field(result), "world.size_min_blocks");
}

#[test]
fn empty_and_absent_overrides_give_the_same_path() {
    let absent = file_name(&Overrides::default(), "absent");
    let empty = file_name(&overrides("{}"), "empty");
    assert_eq!(absent, empty);
}

#[test]
fn override_key_order_does_not_change_the_path() {
    let a = file_name(
        &overrides(r#"{"world":{"jitter_frac":0.5,"sea_level_m":0}}"#),
        "order-a",
    );
    let b = file_name(
        &overrides(r#"{"world":{"sea_level_m":0,"jitter_frac":0.5}}"#),
        "order-b",
    );
    let c = file_name(
        &overrides(r#"{"world":{"jitter_frac":0.4,"sea_level_m":0}}"#),
        "order-c",
    );
    assert_eq!(a, b);
    assert_ne!(a, c);
}

fn generate_in(overrides: &Overrides, out: &Path, no_cache: bool) -> Run {
    let req = Request {
        seed: 42,
        k: (0, 0),
        overrides,
        out_dir: out,
        through: None,
        no_cache,
    };
    generate(&req).expect("generate succeeds")
}

fn crust(run: &Run) -> &StageRecord {
    run.stages
        .iter()
        .find(|s| s.name == "crust")
        .expect("crust stage ran")
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("continent dir exists")
        .map(|e| {
            e.expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn second_identical_run_reuses_the_cached_crust_file() {
    let out = fresh_dir("cache-reuse");
    let first = generate_in(&Overrides::default(), &out, false);
    let second = generate_in(&Overrides::default(), &out, false);
    let (a, b) = (crust(&first), crust(&second));
    assert!(!a.cached, "first run computes");
    assert!(b.cached, "second identical run is a cache hit");
    assert_eq!(a.path, b.path);
    assert_eq!(a.file_hash, b.file_hash);
    let bytes = std::fs::read(&b.path).expect("crust file");
    assert_eq!(*blake3::hash(&bytes).as_bytes(), b.file_hash);
}

#[test]
fn no_cache_recomputes_a_byte_identical_file() {
    let out = fresh_dir("no-cache");
    let first = generate_in(&Overrides::default(), &out, false);
    let before = std::fs::read(&crust(&first).path).expect("crust file");
    let again = generate_in(&Overrides::default(), &out, true);
    let rec = crust(&again);
    assert!(!rec.cached, "no_cache recomputes");
    assert_eq!(rec.file_hash, crust(&first).file_hash);
    assert_eq!(std::fs::read(&rec.path).expect("crust file"), before);
}

#[test]
fn changed_crust_parameter_adds_a_second_file_beside_the_first() {
    let out = fresh_dir("variant");
    let default = generate_in(&Overrides::default(), &out, false);
    let variant = generate_in(
        &overrides(r#"{"crust":{"land_height_m":300}}"#),
        &out,
        false,
    );
    let (a, b) = (crust(&default), crust(&variant));
    assert_ne!(a.cache_key, b.cache_key);
    assert!(a.path.exists() && b.path.exists());
    let dir = a.path.parent().expect("continent dir");
    let crust_files = names_in(dir)
        .into_iter()
        .filter(|n| n.starts_with("crust-") && n.ends_with(".tmap"))
        .count();
    assert_eq!(crust_files, 2);
}

#[test]
fn continent_dir_holds_only_continent_json_and_map_files() {
    let out = fresh_dir("only-outputs");
    let run = generate_in(&Overrides::default(), &out, false);
    generate_in(&Overrides::default(), &out, false);
    let dir = run.continent_path.parent().expect("continent dir");
    for name in names_in(dir) {
        let ok =
            (name.starts_with("continent-") && name.ends_with(".json")) || name.ends_with(".tmap");
        assert!(ok, "unexpected file {name}");
    }
}

#[test]
fn unknown_crust_field_is_rejected_by_name() {
    let result = run(
        &overrides(r#"{"crust":{"bogus":1}}"#),
        "unknown-crust-field",
    );
    assert_eq!(param_field(result), "crust.bogus");
}

#[test]
fn invalid_crust_value_is_rejected_by_name() {
    let result = run(
        &overrides(r#"{"crust":{"shape_count":0}}"#),
        "invalid-crust",
    );
    assert_eq!(param_field(result), "crust.shape_count");
}

/// WR-02: margin widths that leave no room for land fail instead of silently
/// returning an all-ocean continent.
#[test]
fn margins_that_leave_no_room_for_land_are_rejected() {
    let result = run(
        &overrides(
            r#"{"world":{"size_min_blocks":4096,"size_max_blocks":4096},
                "crust":{"shelf_width_m":50000,"slope_width_m":50000}}"#,
        ),
        "no-room-for-land",
    );
    match result {
        Err(EngineError::Stage { stage, message }) => {
            assert_eq!(stage, "crust");
            assert!(message.contains("no room for land"), "{message}");
        }
        other => panic!("expected a crust stage error, got {other:?}"),
    }
}

#[test]
fn empty_and_absent_overrides_give_the_same_stage_keys() {
    let absent = generate_in(&Overrides::default(), &fresh_dir("keys-absent"), false);
    let empty = generate_in(&overrides("{}"), &fresh_dir("keys-empty"), false);
    assert_eq!(crust(&absent).cache_key, crust(&empty).cache_key);
    assert_eq!(absent.param_hash, empty.param_hash);
}

#[test]
fn override_key_order_does_not_change_stage_keys() {
    let a = generate_in(
        &overrides(
            r#"{"world":{"jitter_frac":0.5,"sea_level_m":0},"crust":{"land_height_m":300,"shelf_depth_m":-150}}"#,
        ),
        &fresh_dir("keys-order-a"),
        false,
    );
    let b = generate_in(
        &overrides(
            r#"{"crust":{"shelf_depth_m":-150,"land_height_m":300},"world":{"sea_level_m":0,"jitter_frac":0.5}}"#,
        ),
        &fresh_dir("keys-order-b"),
        false,
    );
    assert_eq!(crust(&a).cache_key, crust(&b).cache_key);
    assert_eq!(a.param_hash, b.param_hash);
}

/// ENG-06/D-09 at default world sizes (D-17): every continent of the 3x3 grid has
/// abyss in its edge band and a plausible land fraction; heights are metres.
#[test]
fn every_continent_of_the_3x3_grid_is_closed_by_ocean() {
    let out = fresh_dir("closure");
    let margin = 0.12; // CrustParams::default().edge_margin_frac
    for kx in -1..=1 {
        for kz in -1..=1 {
            let req = Request {
                seed: 42,
                k: (kx, kz),
                overrides: &Overrides::default(),
                out_dir: &out,
                through: Some("crust"),
                no_cache: false,
            };
            let run = generate(&req).expect("generate succeeds");
            let file = mapfile::read(&crust(&run).path).expect("crust file reads");
            let h = &file.header;
            assert_eq!(h.metres_per_cell, 160.0, "20 m per block x 8");
            let sea = run.continent.sea_level_m;
            let LayerData::F32(heights) = &file.layers[0].data else {
                panic!("base_height is f32");
            };
            let (w, ht) = (h.width as usize, h.height as usize);
            let band = (margin * w as f64) as usize;
            let mut land = 0usize;
            for z in 0..ht {
                for x in 0..w {
                    let v = heights[z * w + x];
                    if v > sea {
                        land += 1;
                    }
                    let edge = x.min(w - 1 - x).min(z).min(ht - 1 - z);
                    if edge < band {
                        assert!(
                            v < sea - 1000.0,
                            "k=({kx},{kz}) cell ({x},{z}) in edge band has {v} m"
                        );
                    }
                }
            }
            let frac = land as f64 / (w * ht) as f64;
            assert!(
                (0.10..=0.75).contains(&frac),
                "k=({kx},{kz}) land fraction {frac}"
            );
        }
    }
}

/// One fixed continent for the coast tests, as crust base_height.
struct CoastCase {
    label: String,
    heights: Vec<f32>,
    w: usize,
    h: usize,
    metres_per_cell: f64,
    sea: f32,
}

impl CoastCase {
    fn land(&self) -> Vec<bool> {
        self.heights.iter().map(|&v| v > self.sea).collect()
    }
}

/// The 12 fixed coast continents: seed 42 over the 3x3 grid at default sizes and
/// seeds 1, 2, 3 at 4096 blocks, generated through crust.
fn coast_cases(dir_name: &str) -> Vec<CoastCase> {
    let out = fresh_dir(dir_name);
    let default = Overrides::default();
    let big = overrides(r#"{"world":{"size_min_blocks":4096,"size_max_blocks":4096}}"#);
    let mut cases: Vec<(u64, (i32, i32), &Overrides)> = Vec::new();
    for kx in -1..=1 {
        for kz in -1..=1 {
            cases.push((42, (kx, kz), &default));
        }
    }
    for seed in 1..=3 {
        cases.push((seed, (0, 0), &big));
    }
    cases
        .into_iter()
        .map(|(seed, k, overrides)| {
            let req = Request {
                seed,
                k,
                overrides,
                out_dir: &out,
                through: Some("crust"),
                no_cache: false,
            };
            let run = generate(&req).expect("generate succeeds");
            let file = mapfile::read(&crust(&run).path).expect("crust file reads");
            let LayerData::F32(heights) = &file.layers[0].data else {
                panic!("base_height is f32");
            };
            let case = CoastCase {
                label: format!("seed {seed} k=({},{})", k.0, k.1),
                heights: heights.clone(),
                w: file.header.width as usize,
                h: file.header.height as usize,
                metres_per_cell: file.header.metres_per_cell,
                sea: run.continent.sea_level_m,
            };
            // The coast metrics pass vacuously on an all-ocean continent, so every
            // case must have a plausible land fraction first.
            let land = case.land();
            let frac = land.iter().filter(|&&l| l).count() as f64 / land.len() as f64;
            assert!(
                (0.10..=0.75).contains(&frac),
                "{}: land fraction {frac:.3}",
                case.label
            );
            case
        })
        .collect()
}

/// Land cells with at least one 4-neighbour that is not land (outside counts as
/// not land).
fn coast_cells(land: &[bool], w: usize, h: usize) -> usize {
    let at = |x: isize, z: isize| {
        x >= 0
            && z >= 0
            && (x as usize) < w
            && (z as usize) < h
            && land[z as usize * w + x as usize]
    };
    let mut count = 0;
    for z in 0..h as isize {
        for x in 0..w as isize {
            if at(x, z) && !(at(x - 1, z) && at(x + 1, z) && at(x, z - 1) && at(x, z + 1)) {
                count += 1;
            }
        }
    }
    count
}

/// 4x4-majority mask cropped to multiples of 4: a block is land when at least 8
/// of its 16 cells are land.
fn majority4(land: &[bool], w: usize, h: usize) -> (Vec<bool>, usize, usize) {
    let (bw, bh) = (w / 4, h / 4);
    let mut out = Vec::with_capacity(bw * bh);
    for bz in 0..bh {
        for bx in 0..bw {
            let mut n = 0;
            for z in bz * 4..bz * 4 + 4 {
                for x in bx * 4..bx * 4 + 4 {
                    n += usize::from(land[z * w + x]);
                }
            }
            out.push(n >= 8);
        }
    }
    (out, bw, bh)
}

/// Longest run of consecutive lines with the same first-land distance; a line
/// with no land breaks the run.
fn longest_equal_run(firsts: impl Iterator<Item = Option<usize>>) -> usize {
    let (mut best, mut run, mut prev) = (0, 0, None);
    for first in firsts {
        run = match (first, prev) {
            (Some(a), Some(b)) if a == b => run + 1,
            (Some(_), _) => 1,
            (None, _) => 0,
        };
        prev = first;
        best = best.max(run);
    }
    best
}

/// Longest equal first-land run over the four sides (west, east, north, south).
fn longest_side_run(land: &[bool], w: usize, h: usize) -> usize {
    let row = |z: usize| (0..w).map(move |x| land[z * w + x]);
    let col = |x: usize| (0..h).map(move |z| land[z * w + x]);
    let west = longest_equal_run((0..h).map(|z| row(z).position(|l| l)));
    let east = longest_equal_run((0..h).map(|z| row(z).rev().position(|l| l)));
    let north = longest_equal_run((0..w).map(|x| col(x).position(|l| l)));
    let south = longest_equal_run((0..w).map(|x| col(x).rev().position(|l| l)));
    west.max(east).max(north).max(south)
}

/// UAT gap item 1: a fractal coast loses length under 4x4 majority coarsening;
/// smooth ellipse lobes do not (ratio about 1.0).
#[test]
fn coast_is_fractal_not_smooth_lobes() {
    let mut failures = Vec::new();
    for c in coast_cases("coast-fractal") {
        let land = c.land();
        let (coarse, bw, bh) = majority4(&land, c.w, c.h);
        let coarse_coast = coast_cells(&coarse, bw, bh);
        assert!(coarse_coast > 0, "{}: no coarse coast", c.label);
        let ratio = coast_cells(&land, c.w, c.h) as f64 / (4 * coarse_coast) as f64;
        let frac = land.iter().filter(|&&l| l).count() as f64 / land.len() as f64;
        println!(
            "{}: coast ratio {ratio:.3}, land fraction {frac:.3}",
            c.label
        );
        if ratio < 1.05 {
            failures.push(format!("{}: coast ratio {ratio:.3}", c.label));
        }
    }
    assert!(failures.is_empty(), "coast ratio below 1.05: {failures:?}");
}

/// UAT gap item 2: no side has a long straight coast where the edge cap cuts it.
#[test]
fn coast_never_runs_straight_along_a_domain_side() {
    let mut failures = Vec::new();
    for c in coast_cases("coast-straight") {
        let run = longest_side_run(&c.land(), c.w, c.h);
        let bound = 48.max(c.w / 16);
        println!("{}: longest equal run {run} (bound {bound})", c.label);
        if run > bound {
            failures.push(format!("{}: longest equal run {run} > {bound}", c.label));
        }
    }
    assert!(
        failures.is_empty(),
        "straight coast along a side: {failures:?}"
    );
}

/// UAT gap item 2: the smooth falloff keeps land clear of the edge margin plus the
/// shelf and slope widths, with 4 cells of slack.
#[test]
fn land_stays_clear_of_the_edge_margin() {
    let margin = 0.12; // CrustParams::default().edge_margin_frac
    let shelf = 4000.0; // CrustParams::default().shelf_width_m
    let slope = 3000.0; // CrustParams::default().slope_width_m
    let mut failures = Vec::new();
    for c in coast_cases("coast-margin") {
        let line = (margin * c.w as f64).floor() + (shelf + slope) / c.metres_per_cell;
        let land = c.land();
        let mut nearest = usize::MAX;
        for z in 0..c.h {
            for x in 0..c.w {
                if land[z * c.w + x] {
                    nearest = nearest.min(x.min(c.w - 1 - x).min(z).min(c.h - 1 - z));
                }
            }
        }
        assert_ne!(nearest, usize::MAX, "{}: no land", c.label);
        let slack = nearest as f64 - line;
        println!("{}: edge slack {slack:.2} cells", c.label);
        if slack < 4.0 {
            failures.push(format!("{}: edge slack {slack:.2} cells", c.label));
        }
    }
    assert!(
        failures.is_empty(),
        "land within 4 cells of the margin line: {failures:?}"
    );
}

#[test]
fn every_height_layer_is_in_metres() {
    for stage in PIPELINE {
        for spec in stage.outputs() {
            if spec.name.ends_with("height") {
                assert_eq!(spec.units, "m", "{}/{}", stage.name(), spec.name);
            }
        }
    }
}
