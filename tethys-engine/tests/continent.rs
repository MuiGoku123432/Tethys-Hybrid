//! generate: override sections, override key order and the continent file path.

use std::ffi::OsString;
use std::path::PathBuf;

use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{EngineError, Request, generate};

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
