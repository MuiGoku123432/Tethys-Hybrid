//! generate: override sections, override key order, the continent file path and
//! stage map files reused from the cache.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use tethys_engine::continent::continent_spec;
use tethys_engine::grid::max_adjacent_step;
use tethys_engine::mapfile::{self, LayerData};
use tethys_engine::params::{Overrides, WorldParams};
use tethys_engine::pipeline::{EngineError, Request, Run, Stage, StageRecord, generate};
use tethys_engine::report::COAST_STEP_LIMIT_M;
use tethys_engine::stages::PIPELINE;
use tethys_engine::stages::crust::{
    COAST_ROUGHNESS_MAX_M, Crust, CrustParams, edge_fade_m_for, seafloor_depth_m,
};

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
    stage(run, "crust")
}

fn stage<'run>(run: &'run Run, name: &str) -> &'run StageRecord {
    run.stages
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("{name} stage ran"))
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
        &overrides(r#"{"crust":{"coast_roughness_m":40}}"#),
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
        &overrides(r#"{"crust":{"coast_octaves":0}}"#),
        "invalid-crust",
    );
    assert_eq!(param_field(result), "crust.coast_octaves");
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
            r#"{"world":{"jitter_frac":0.5,"sea_level_m":0},"crust":{"coast_roughness_m":40,"edge_fade_m":30000}}"#,
        ),
        &fresh_dir("keys-order-a"),
        false,
    );
    let b = generate_in(
        &overrides(
            r#"{"crust":{"edge_fade_m":30000,"coast_roughness_m":40},"world":{"sea_level_m":0,"jitter_frac":0.5}}"#,
        ),
        &fresh_dir("keys-order-b"),
        false,
    );
    assert_eq!(crust(&a).cache_key, crust(&b).cache_key);
    assert_eq!(a.param_hash, b.param_hash);
}

/// The named f32 layer of a map file.
fn f32_named(file: &mapfile::MapFile, name: &str) -> Vec<f32> {
    match file.layers.iter().find(|l| l.name == name).map(|l| &l.data) {
        Some(LayerData::F32(v)) => v.clone(),
        _ => panic!("{name} is an f32 layer"),
    }
}

/// The named u8 layer of a map file.
fn u8_named(file: &mapfile::MapFile, name: &str) -> Vec<u8> {
    match file.layers.iter().find(|l| l.name == name).map(|l| &l.data) {
        Some(LayerData::U8(v)) => v.clone(),
        _ => panic!("{name} is a u8 layer"),
    }
}

/// Distance in metres from cell (x, z)'s centre to the nearest domain side.
fn border_distance_m(x: usize, z: usize, w: usize, h: usize, metres_per_cell: f64) -> f64 {
    (x.min(w - 1 - x).min(z).min(h - 1 - z) as f64 + 0.5) * metres_per_cell
}

/// ENG-06/D-15 at default world sizes (D-17): every continent of the 3x3 grid is
/// deep abyss within a quarter of the edge fade band and has a plausible land
/// fraction (IN-06 floor 0.10); the world is 25 m per block, 16 blocks per cell.
#[test]
fn every_continent_of_the_3x3_grid_is_closed_by_ocean() {
    let out = fresh_dir("closure");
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
            assert_eq!(h.metres_per_cell, 400.0, "25 m per block x 16");
            let sea = run.continent.sea_level_m;
            let heights = f32_named(&file, "elevation");
            let (w, ht) = (h.width as usize, h.height as usize);
            // The fade band of this continent (narrower on a small domain).
            let ring_m =
                edge_fade_m_for(w as f64 * h.metres_per_cell, &CrustParams::default()) / 4.0;
            let mut land = 0usize;
            for z in 0..ht {
                for x in 0..w {
                    let v = heights[z * w + x];
                    if v > sea {
                        land += 1;
                    }
                    if border_distance_m(x, z, w, ht, h.metres_per_cell) < ring_m {
                        assert!(
                            v < sea - 4500.0,
                            "k=({kx},{kz}) cell ({x},{z}) in the ring has {v} m"
                        );
                    }
                }
            }
            let frac = land as f64 / (w * ht) as f64;
            println!("k=({kx},{kz}): {w} cells, land fraction {frac:.3}");
            assert!(
                (0.10..=0.75).contains(&frac),
                "k=({kx},{kz}) land fraction {frac}"
            );
        }
    }
}

/// One fixed continent for the coast tests, as crust elevation.
struct CoastCase {
    label: String,
    heights: Vec<f32>,
    low_cause: Vec<u8>,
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
/// seeds 1, 2, 3 at 16384 blocks, generated through crust. (At 25 m per block an
/// 8192-block continent is 205 km across, and its history can thin all of its
/// continental crust below sea level; the land floor is asserted at 16k-32k.)
fn coast_cases(dir_name: &str) -> Vec<CoastCase> {
    coast_cases_in(&fresh_dir(dir_name), None)
}

/// `coast_cases` generated into `out` (kept, so the tectonics files come from
/// the cache), with `crust.coast_roughness_m` set when `roughness` is given.
fn coast_cases_in(out: &Path, roughness: Option<f32>) -> Vec<CoastCase> {
    let section = roughness
        .map(|r| format!(r#","crust":{{"coast_roughness_m":{r}}}"#))
        .unwrap_or_default();
    let default = overrides(&format!(r#"{{"world":{{}}{section}}}"#));
    let big = overrides(&format!(
        r#"{{"world":{{"size_min_blocks":16384,"size_max_blocks":16384,"metres_per_block":25,"blocks_per_cell":16}}{section}}}"#
    ));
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
                out_dir: out,
                through: Some("crust"),
                no_cache: false,
            };
            let run = generate(&req).expect("generate succeeds");
            let file = mapfile::read(&crust(&run).path).expect("crust file reads");
            let case = CoastCase {
                label: format!("seed {seed} k=({},{})", k.0, k.1),
                heights: f32_named(&file, "elevation"),
                low_cause: u8_named(&file, "low_cause"),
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

/// D-15: the edge fade keeps land out of the outer half of the fade band.
#[test]
fn no_land_within_half_the_edge_fade_band() {
    let clear_m = f64::from(CrustParams::default().edge_fade_m) / 2.0;
    let mut failures = Vec::new();
    for c in coast_cases("coast-margin") {
        let land = c.land();
        let mut nearest = f64::INFINITY;
        for z in 0..c.h {
            for x in 0..c.w {
                if land[z * c.w + x] {
                    nearest = nearest.min(border_distance_m(x, z, c.w, c.h, c.metres_per_cell));
                }
            }
        }
        println!("{}: nearest land {nearest:.0} m from the border", c.label);
        if nearest < clear_m {
            failures.push(format!("{}: land {nearest:.0} m from the border", c.label));
        }
    }
    assert!(
        failures.is_empty(),
        "land within {clear_m} m of the border: {failures:?}"
    );
}

/// 4-connected cell distance to the coastline (cells with a 4-neighbour on the
/// other side of sea level), by breadth-first search from the coastline.
fn coast_distance(land: &[bool], w: usize, h: usize) -> Vec<u32> {
    let mut dist = vec![u32::MAX; land.len()];
    let mut queue = std::collections::VecDeque::new();
    let neighbours = |i: usize| {
        let (x, z) = (i % w, i / w);
        [
            (x > 0).then(|| i - 1),
            (x + 1 < w).then(|| i + 1),
            (z > 0).then(|| i - w),
            (z + 1 < h).then(|| i + w),
        ]
        .into_iter()
        .flatten()
    };
    for i in 0..land.len() {
        if neighbours(i).any(|j| land[j] != land[i]) {
            dist[i] = 0;
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        for j in neighbours(i) {
            if dist[j] == u32::MAX {
                dist[j] = dist[i] + 1;
                queue.push_back(j);
            }
        }
    }
    dist
}

/// D-23 cliff regression (Phase 1 measured 5.9 km): no 4-adjacent elevation
/// step within 3 cells of the coastline exceeds 1000 m (plan 04 handoff; the
/// D-09 limit itself is `coastal_steps_stay_within_the_limit_at_every_roughness`).
#[test]
fn coastal_steps_stay_below_1000_m() {
    let mut failures = Vec::new();
    for c in coast_cases("coast-step") {
        let dist = coast_distance(&c.land(), c.w, c.h);
        let (step, cell) = max_adjacent_step(&c.heights, c.w, |i| dist[i] <= 3);
        println!(
            "{}: max coastal step {step:.1} m at ({}, {})",
            c.label,
            cell % c.w,
            cell / c.w
        );
        if step > 1000.0 {
            failures.push(format!("{}: coastal step {step:.1} m", c.label));
        }
    }
    assert!(failures.is_empty(), "coastal cliffs: {failures:?}");
}

/// 4-connected components of the cells where `below` holds that do not touch the
/// domain edge, each as a list of cell indices.
fn enclosed_components(below: &[bool], w: usize, h: usize) -> Vec<Vec<usize>> {
    let mut seen = vec![false; below.len()];
    let mut out = Vec::new();
    for start in 0..below.len() {
        if !below[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let (mut stack, mut cells, mut edge) = (vec![start], Vec::new(), false);
        while let Some(i) = stack.pop() {
            cells.push(i);
            let (x, z) = (i % w, i / w);
            edge |= x == 0 || z == 0 || x + 1 == w || z + 1 == h;
            let neighbours = [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (z > 0).then(|| i - w),
                (z + 1 < h).then(|| i + w),
            ];
            for j in neighbours.into_iter().flatten() {
                if below[j] && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        if !edge {
            out.push(cells);
        }
    }
    out
}

/// D-09 "explained or absent": every enclosed below-sea patch carries a cause on
/// all of its cells, so none is left unexplained (unexplained patches were raised
/// above sea), and every other cell has no cause.
#[test]
fn enclosed_water_is_explained_or_absent() {
    let mut failures = Vec::new();
    for c in coast_cases("coast-low-cause") {
        let below: Vec<bool> = c.heights.iter().map(|&v| v < c.sea).collect();
        let patches = enclosed_components(&below, c.w, c.h);
        let mut enclosed = vec![false; below.len()];
        for patch in &patches {
            for &i in patch {
                enclosed[i] = true;
            }
        }
        let unexplained = patches
            .iter()
            .filter(|patch| patch.iter().any(|&i| c.low_cause[i] == 0))
            .count();
        let stray = (0..below.len())
            .filter(|&i| !enclosed[i] && c.low_cause[i] != 0)
            .count();
        let raised = c.heights.iter().filter(|&&v| v == c.sea + 1.0).count();
        println!(
            "{}: {} enclosed patches ({} cells), {unexplained} unexplained, \
             {stray} stray causes, {raised} cells at sea + 1 m",
            c.label,
            patches.len(),
            patches.iter().map(Vec::len).sum::<usize>()
        );
        if unexplained > 0 || stray > 0 {
            failures.push(format!(
                "{}: {unexplained} unexplained patches, {stray} stray causes",
                c.label
            ));
        }
    }
    assert!(failures.is_empty(), "enclosed water: {failures:?}");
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

/// Open sea of a coast case: below-sea cells not in an enclosed patch.
fn open_sea(c: &CoastCase) -> Vec<bool> {
    let below: Vec<bool> = c.heights.iter().map(|&v| v < c.sea).collect();
    let mut open = below.clone();
    for patch in enclosed_components(&below, c.w, c.h) {
        for i in patch {
            open[i] = false;
        }
    }
    open
}

fn median(mut v: Vec<f32>) -> f32 {
    assert!(!v.is_empty(), "median of no values");
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

/// D-10 shelf: the median elevation of open-sea cells 3 to 6 km from the coast
/// (past the 2.7 km ramp down from the shore, inside all but the narrowest
/// active-margin shelves) lies in -200..=-80 m. Until 2026-11-20 this read
/// continental-crust cells within 30 km; on a small domain's finer history grid
/// the submerged continental fringe is only the ramp.
#[test]
fn thinned_margins_become_a_shelf() {
    let mut failures = Vec::new();
    for c in coast_cases("coast-shelf") {
        let open = open_sea(&c);
        let dist = coast_distance(&c.land(), c.w, c.h);
        let band = (3000.0 / c.metres_per_cell) as u32..=(6000.0 / c.metres_per_cell) as u32;
        let shelf: Vec<f32> = (0..c.heights.len())
            .filter(|&i| open[i] && band.contains(&dist[i]))
            .map(|i| c.heights[i] - c.sea)
            .collect();
        let cells = shelf.len();
        let m = median(shelf);
        println!("{}: shelf median {m:.0} m over {cells} cells", c.label);
        if !(-200.0..=-80.0).contains(&m) {
            failures.push(format!("{}: shelf median {m:.0} m", c.label));
        }
    }
    assert!(failures.is_empty(), "no shelf: {failures:?}");
}

/// D-10 slope: the median gradient over open-sea cells at -2000..=-200 m, away
/// from the D-15 edge-fade band (an artificial closure, not a margin), lies
/// between 0.5 and 8 degrees.
#[test]
fn margins_have_a_continuous_slope() {
    let fade_m = f64::from(CrustParams::default().edge_fade_m);
    let mut failures = Vec::new();
    for c in coast_cases("coast-slope") {
        let open = open_sea(&c);
        let cell = c.metres_per_cell as f32;
        let mut slopes = Vec::new();
        for z in 1..c.h - 1 {
            for x in 1..c.w - 1 {
                let i = z * c.w + x;
                let e = c.heights[i] - c.sea;
                let inside = border_distance_m(x, z, c.w, c.h, c.metres_per_cell) > fade_m;
                if open[i] && inside && (-2000.0..=-200.0).contains(&e) {
                    let gx = (c.heights[i + 1] - c.heights[i - 1]) / (2.0 * cell);
                    let gz = (c.heights[i + c.w] - c.heights[i - c.w]) / (2.0 * cell);
                    slopes.push(libm::atanf((gx * gx + gz * gz).sqrt()).to_degrees());
                }
            }
        }
        let cells = slopes.len();
        let m = median(slopes);
        println!(
            "{}: slope median {m:.2} degrees over {cells} cells",
            c.label
        );
        if !(0.5..=8.0).contains(&m) {
            failures.push(format!("{}: slope median {m:.2} degrees", c.label));
        }
    }
    assert!(failures.is_empty(), "no slope: {failures:?}");
}

/// D-09 coastal step: on every coast case the largest 4-adjacent step over pairs
/// within 3 cells of the coastline stays within `COAST_STEP_LIMIT_M` with coast
/// roughness off (S0), at the default (60 m) and at `COAST_ROUGHNESS_MAX_M`
/// (S_cap), so no valid roughness breaches the limit. Prints every value and
/// the proposed report limit L = ceil(max(1.25 S0 + 2 x cap, 1.25 S_cap) / 50) x 50.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "36 crust runs up to 16k run in release (D-17)"
)]
fn coastal_steps_stay_within_the_limit_at_every_roughness() {
    let out = fresh_dir("coast-step-limit");
    let settings = [
        0.0,
        CrustParams::default().coast_roughness_m,
        COAST_ROUGHNESS_MAX_M,
    ];
    let mut worst = [0.0f32; 3];
    let mut failures = Vec::new();
    for (k, &roughness) in settings.iter().enumerate() {
        for c in coast_cases_in(&out, Some(roughness)) {
            let dist = coast_distance(&c.land(), c.w, c.h);
            let (step, cell) = max_adjacent_step(&c.heights, c.w, |i| dist[i] <= 3);
            println!(
                "roughness {roughness} m, {}: max coastal step {step:.1} m at ({}, {})",
                c.label,
                cell % c.w,
                cell / c.w
            );
            worst[k] = worst[k].max(step);
            if step > COAST_STEP_LIMIT_M {
                failures.push(format!("{}: {step:.1} m at roughness {roughness}", c.label));
            }
        }
    }
    let [s0, default, s_cap] = worst;
    let reserve = 2.0 * COAST_ROUGHNESS_MAX_M;
    let proposed = ((1.25 * s0 + reserve).max(1.25 * s_cap) / 50.0).ceil() * 50.0;
    println!(
        "S0 {s0:.1} m, default {default:.1} m, S_cap {s_cap:.1} m: proposed limit {proposed} m"
    );
    assert!(failures.is_empty(), "coastal cliffs: {failures:?}");
    assert!(
        proposed <= COAST_STEP_LIMIT_M,
        "proposed limit {proposed} m"
    );
}

/// D-20: crust's spec check pins `edge_fade_m` at 0.2 x the 204800 m side of a
/// 4096-block continent (40960 m passes, 40961 m fails before any file is
/// written).
#[test]
fn edge_fade_is_pinned_at_a_fifth_of_the_side() {
    let at = |fade: f32| {
        overrides(&format!(
            r#"{{"world":{{"size_min_blocks":4096,"size_max_blocks":4096,"metres_per_block":50,"blocks_per_cell":8}},"crust":{{"edge_fade_m":{fade}}}}}"#
        ))
    };
    run(&at(40_960.0), "fade-at-limit").expect("40960 m passes");
    let out = fresh_dir("fade-above-limit");
    let req = Request {
        seed: 42,
        k: (0, 0),
        overrides: &at(40_961.0),
        out_dir: &out,
        through: None,
        no_cache: false,
    };
    match generate(&req) {
        Err(EngineError::Param(e)) => assert_eq!(e.field, "crust.edge_fade_m"),
        Err(other) => panic!("expected a parameter error, got {other}"),
        Ok(_) => panic!("expected a parameter error, generate succeeded"),
    }
    assert!(
        !out.exists(),
        "a failing spec check wrote {}",
        out.display()
    );
}

/// D-20, T-01.2-13: a flexure cell size whose padded transform would exceed
/// 1024 cells fails the spec check naming `crust.flexure_cell_m` (878.9 m on a
/// 32768-block continent needs 2048; 879.0 m fits in 1024, on the 6 km plate
/// `te_old_m` = `te_young_m`). The stiffest blended solve sets the size: at
/// the default `te_old_m` 879.0 m is rejected too, and the default 4000 m
/// fits. The check is called directly.
#[test]
fn flexure_transform_size_is_pinned_at_1024() {
    let world = WorldParams {
        metres_per_block: 25.0,
        blocks_per_cell: 16,
        size_min_blocks: 32_768,
        size_max_blocks: 32_768,
        ..WorldParams::default()
    };
    let spec = continent_spec(42, (0, 0), &world);
    let check_at = |cell: f32, te_old_m: f32| {
        let p = CrustParams {
            flexure_cell_m: cell,
            te_old_m,
            ..CrustParams::default()
        };
        Crust.check_spec(&spec, &serde_json::to_vec(&p).expect("params serialise"))
    };
    let young = CrustParams::default().te_young_m;
    let check = |cell: f32| check_at(cell, young);
    assert_eq!(check(879.0), Ok(()));
    let err = check(878.9).expect_err("2048-cell transform is rejected");
    assert_eq!(err.field, "crust.flexure_cell_m");
    assert!(err.message.contains("1024"), "{}", err.message);
    let old = CrustParams::default().te_old_m;
    let err = check_at(879.0, old).expect_err("the stiffest solve needs 2048");
    assert_eq!(err.field, "crust.flexure_cell_m");
    assert_eq!(check_at(4000.0, old), Ok(()));
}

/// One 32768-block continent (2048 cells of 400 m) of `seed` generated through crust into `out`
/// with the given crust override section (may be empty).
fn generate_16k(seed: u64, crust_section: &str, out: &Path) -> Run {
    let crust = if crust_section.is_empty() {
        String::new()
    } else {
        format!(r#","crust":{{{crust_section}}}"#)
    };
    let doc = overrides(&format!(
        r#"{{"world":{{"size_min_blocks":32768,"size_max_blocks":32768,"metres_per_block":25,"blocks_per_cell":16}}{crust}}}"#
    ));
    let req = Request {
        seed,
        k: (0, 0),
        overrides: &doc,
        out_dir: out,
        through: Some("crust"),
        no_cache: false,
    };
    generate(&req).expect("generate succeeds")
}

/// D-10, D-14 (plan 06 Task 1, seed 2 has a collision belt at 16k): crust
/// elevation is at least 50 m below the near-Airy elevation (`flow_length_m` at
/// its 400 km cap, where the flexural part is low-passed away) somewhere within
/// 300 km of the belt (crust thicker than 50 km): a foreland moat. And
/// `crust.te_young_m` 12000 changes the crust file hash (flexure stiffness is
/// wired).
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn flexure_digs_a_moat_beside_the_belt_at_16k() {
    let out = fresh_dir("flexure-16k");
    let flexed = generate_16k(2, "", &out);
    let airy = generate_16k(2, r#""flow_length_m":400000"#, &out);
    let stiffer = generate_16k(2, r#""te_young_m":12000"#, &out);
    assert_ne!(
        crust(&flexed).file_hash,
        crust(&stiffer).file_hash,
        "te_young_m does not change crust"
    );
    let e = f32_named(
        &mapfile::read(&crust(&flexed).path).expect("crust"),
        "elevation",
    );
    let a = f32_named(
        &mapfile::read(&crust(&airy).path).expect("crust"),
        "elevation",
    );
    let tectonics = mapfile::read(&stage(&flexed, "tectonics").path).expect("tectonics");
    let thickness = f32_named(&tectonics, "thickness");
    let w = tectonics.header.width as usize;
    let mpc = tectonics.header.metres_per_cell;
    // Belt cells sampled every 8 cells (3.2 km) bound the distance well enough.
    let belt: Vec<(f64, f64)> = (0..thickness.len())
        .filter(|&i| {
            thickness[i] > 50_000.0 && (i % w).is_multiple_of(8) && (i / w).is_multiple_of(8)
        })
        .map(|i| ((i % w) as f64, (i / w) as f64))
        .collect();
    assert!(!belt.is_empty(), "seed 2 has no belt");
    let reach = 300_000.0 / mpc;
    let mut deepest = 0.0f32;
    for i in (0..e.len()).filter(|&i| (i % w).is_multiple_of(4) && (i / w).is_multiple_of(4)) {
        let below = e[i] - a[i];
        if below < deepest {
            let (x, z) = ((i % w) as f64, (i / w) as f64);
            if belt
                .iter()
                .any(|&(bx, bz)| ((bx - x) * (bx - x) + (bz - z) * (bz - z)).sqrt() <= reach)
            {
                deepest = below;
            }
        }
    }
    println!("seed 2: deepest moat {deepest:.1} m below the near-Airy elevation");
    assert!(deepest <= -50.0, "moat only {deepest} m");
}

/// D-05: trenches deepen the seafloor along active subduction fronts. On seed 1
/// at 16k, the deepest oceanic trench cell (tectonics trench_depth > 0, away
/// from the edge-fade band) is at least 1500 m below the age-depth elevation of
/// its crust, and the trench is continuous: its own 4-adjacent step between
/// trench cells stays within half the step limit. (The total elevation step
/// there is printed; it also holds the seafloor-age step where young and old
/// crust meet at the plate boundary, about 390 m on this seed without the
/// trench, which is outside the coastal check.)
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn trenches_deepen_the_seafloor_at_16k() {
    let out = fresh_dir("trench-16k");
    let run = generate_16k(1, "", &out);
    let e = f32_named(
        &mapfile::read(&crust(&run).path).expect("crust"),
        "elevation",
    );
    let tectonics = mapfile::read(&stage(&run, "tectonics").path).expect("tectonics");
    let trench = f32_named(&tectonics, "trench_depth");
    let age = f32_named(&tectonics, "crust_age");
    let crust_type = u8_named(&tectonics, "crust_type");
    let (w, h) = (
        tectonics.header.width as usize,
        tectonics.header.height as usize,
    );
    let mpc = tectonics.header.metres_per_cell;
    let fade_m = f64::from(CrustParams::default().edge_fade_m);
    let sea = run.continent.sea_level_m;
    let in_trench = |i: usize| {
        let inside = border_distance_m(i % w, i / w, w, h, mpc) > fade_m;
        trench[i] > 0.0 && crust_type[i] == 1 && inside
    };
    let deepest = (0..e.len())
        .filter(|&i| in_trench(i))
        .map(|i| e[i] - (sea - seafloor_depth_m(f64::from(age[i])) as f32))
        .fold(0.0f32, f32::min);
    let (step, _) = max_adjacent_step(&e, w, in_trench);
    let (trench_step, _) = max_adjacent_step(&trench, w, in_trench);
    println!(
        "seed 1: trench {deepest:.0} m below age depth; largest step {step:.1} m, \
         of the trench itself {trench_step:.1} m"
    );
    assert!(deepest <= -1500.0, "trench only {deepest} m deep");
    assert!(
        trench_step <= COAST_STEP_LIMIT_M / 2.0,
        "trench step {trench_step} m"
    );
}
