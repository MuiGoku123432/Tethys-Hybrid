//! Tectonics stage (D-10, D-14, D-19): the coarse plate history writes seven
//! full-resolution layers whose codes, plate counts and repeat runs hold.
//! Every test pins `world.metres_per_block` (50) explicitly.

use std::collections::BTreeSet;
use std::path::PathBuf;

use tethys_engine::mapfile::{self, LayerData};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{Request, Run, StageRecord, generate};

/// A 4096-block continent (512 cells) at 50 m per block.
const WORLD_4096: &str =
    r#""world":{"size_min_blocks":4096,"size_max_blocks":4096,"metres_per_block":50}"#;

fn fresh_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("tectonics")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Override document: `world` plus `extra` sections (may be empty).
fn overrides(world: &str, extra: &str) -> Overrides {
    let json = if extra.is_empty() {
        format!("{{{world}}}")
    } else {
        format!("{{{world},{extra}}}")
    };
    Overrides::from_json_bytes(json.as_bytes()).expect("valid override document")
}

fn generate_at(seed: u64, overrides: &Overrides, out: &PathBuf, no_cache: bool) -> Run {
    let req = Request {
        seed,
        k: (0, 0),
        overrides,
        out_dir: out,
        through: Some("tectonics"),
        no_cache,
    };
    generate(&req).expect("generate succeeds")
}

fn tectonics(run: &Run) -> &StageRecord {
    run.stages
        .iter()
        .find(|s| s.name == "tectonics")
        .expect("tectonics ran")
}

fn layer(run: &Run, name: &str) -> LayerData {
    let file = mapfile::read(&tectonics(run).path).expect("map file reads");
    file.layers
        .into_iter()
        .find(|l| l.name == name)
        .map(|l| l.data)
        .unwrap_or_else(|| panic!("tectonics/{name} exists"))
}

fn u8_layer(run: &Run, name: &str) -> Vec<u8> {
    match layer(run, name) {
        LayerData::U8(v) => v,
        LayerData::F32(_) => panic!("tectonics/{name} is a u8 layer"),
    }
}

#[test]
fn every_layer_has_one_value_per_cell() {
    let out = fresh_dir("sizes");
    let run = generate_at(1, &overrides(WORLD_4096, ""), &out, false);
    let cells = (run.continent.width_cells * run.continent.height_cells) as usize;
    let file = mapfile::read(&tectonics(&run).path).expect("map file reads");
    let names: Vec<&str> = file.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "crust_type",
            "thickness",
            "crust_age",
            "plate_id",
            "boundary_type",
            "closing_rate",
            "shear_rate"
        ]
    );
    for l in &file.layers {
        let len = match &l.data {
            LayerData::F32(v) => v.len(),
            LayerData::U8(v) => v.len(),
        };
        assert_eq!(len, cells, "tectonics/{}", l.name);
    }
}

#[test]
fn crust_type_holds_both_codes_and_plate_count_is_in_range() {
    let out = fresh_dir("codes");
    for seed in [1, 2, 3] {
        let run = generate_at(seed, &overrides(WORLD_4096, ""), &out, false);
        let types: BTreeSet<u8> = u8_layer(&run, "crust_type").into_iter().collect();
        assert_eq!(types, BTreeSet::from([1, 2]), "seed {seed}");
        let plates: BTreeSet<u8> = u8_layer(&run, "plate_id").into_iter().collect();
        assert!(
            (4..=8).contains(&plates.len()),
            "seed {seed}: {} plates",
            plates.len()
        );
    }
}

#[test]
fn every_declared_boundary_code_appears_across_seeds() {
    let out = fresh_dir("boundaries");
    let mut seen = BTreeSet::new();
    for seed in 1..=8 {
        let run = generate_at(seed, &overrides(WORLD_4096, ""), &out, false);
        seen.extend(u8_layer(&run, "boundary_type"));
    }
    assert_eq!(seen, BTreeSet::from([0, 1, 2, 3]));
}

#[test]
fn a_no_cache_repeat_gives_the_same_file_hash() {
    let out = fresh_dir("repeat");
    let doc = overrides(WORLD_4096, "");
    let first = tectonics(&generate_at(7, &doc, &out, false)).file_hash;
    let second = generate_at(7, &doc, &out, true);
    assert!(!tectonics(&second).cached);
    assert_eq!(tectonics(&second).file_hash, first);
}
