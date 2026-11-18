//! Plate-lite uplift and relief (ENG-07, ROADMAP criterion 5) at full continent
//! size (D-17): belts rise on convergent boundaries.

use std::path::PathBuf;

use tethys_engine::mapfile::{self, LayerData};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{Request, Run, StageRecord, generate};

/// Pins the continent to 4096 blocks (512 cells), inside the default range.
const SIZE_4096: &str = r#""world":{"size_min_blocks":4096,"size_max_blocks":4096}"#;

fn fresh_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("uplift_relief")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Override document: the 4096-block world plus `extra` sections (may be empty).
fn at_4096(extra: &str) -> Overrides {
    let json = if extra.is_empty() {
        format!("{{{SIZE_4096}}}")
    } else {
        format!("{{{SIZE_4096},{extra}}}")
    };
    Overrides::from_json_bytes(json.as_bytes()).expect("valid override document")
}

fn generate_at(seed: u64, k: (i32, i32), overrides: &Overrides, out: &PathBuf) -> Run {
    let req = Request {
        seed,
        k,
        overrides,
        out_dir: out,
        through: None,
        no_cache: false,
    };
    generate(&req).expect("generate succeeds")
}

fn stage<'a>(run: &'a Run, name: &str) -> &'a StageRecord {
    run.stages
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("stage {name} ran"))
}

fn f32_layer(run: &Run, stage_name: &str, layer: &str) -> Vec<f32> {
    let file = mapfile::read(&stage(run, stage_name).path).expect("map file reads");
    match file
        .layers
        .into_iter()
        .find(|l| l.name == layer)
        .map(|l| l.data)
    {
        Some(LayerData::F32(v)) => v,
        _ => panic!("{stage_name}/{layer} is an f32 layer"),
    }
}

fn u8_layer(run: &Run, stage_name: &str, layer: &str) -> Vec<u8> {
    let file = mapfile::read(&stage(run, stage_name).path).expect("map file reads");
    match file
        .layers
        .into_iter()
        .find(|l| l.name == layer)
        .map(|l| l.data)
    {
        Some(LayerData::U8(v)) => v,
        _ => panic!("{stage_name}/{layer} is a u8 layer"),
    }
}

fn max(values: &[f32]) -> f32 {
    values.iter().copied().fold(f32::NEG_INFINITY, f32::max)
}

#[test]
fn belts_rise_on_convergent_boundaries() {
    let out = fresh_dir("belts");
    for seed in [1, 2, 3] {
        let run = generate_at(seed, (0, 0), &at_4096(""), &out);
        let uplift = f32_layer(&run, "uplift", "uplift");
        let kind = u8_layer(&run, "uplift", "boundary_type");
        assert!(
            max(&uplift) > 1000.0,
            "seed {seed}: max uplift {}",
            max(&uplift)
        );
        for (i, (&u, &t)) in uplift.iter().zip(&kind).enumerate() {
            if u > 500.0 {
                assert_eq!(t, 1, "seed {seed}: cell {i} uplift {u} m is not convergent");
            }
        }
    }
}
