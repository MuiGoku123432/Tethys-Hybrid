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
