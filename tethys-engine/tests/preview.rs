//! Erosion preview (D-08, D-24): last in the pipeline and read by no stage;
//! outlets keep their height; land stays under its uplifted initial height and
//! mostly changes; repeat runs are bit-identical; the cost at 16k is bounded.

use std::path::PathBuf;

use tethys_engine::mapfile::{self, LayerData};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{Request, Run, StageRecord, generate};
use tethys_engine::stages::PIPELINE;
use tethys_engine::stages::preview::PreviewParams;

/// Pins the continent to 8192 blocks (512 cells of 400 m), inside the default range.
const SIZE_8192: &str = r#""world":{"size_min_blocks":8192,"size_max_blocks":8192,"metres_per_block":25,"blocks_per_cell":16}"#;
/// Pins the continent to 32768 blocks (2048 cells of 400 m); release only (D-17).
const SIZE_32768: &str = r#""world":{"size_min_blocks":32768,"size_max_blocks":32768,"metres_per_block":25,"blocks_per_cell":16}"#;

fn fresh_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("preview")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Override document: the `size` world section plus `extra` sections (may be empty).
fn sized(size: &str, extra: &str) -> Overrides {
    let json = if extra.is_empty() {
        format!("{{{size}}}")
    } else {
        format!("{{{size},{extra}}}")
    };
    Overrides::from_json_bytes(json.as_bytes()).expect("valid override document")
}

fn generate_at(seed: u64, overrides: &Overrides, out: &PathBuf, no_cache: bool) -> Run {
    let req = Request {
        seed,
        k: (0, 0),
        overrides,
        out_dir: out,
        through: None,
        no_cache,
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

/// (relief height, uplift rate, preview height) of one run.
fn surfaces(run: &Run) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    (
        f32_layer(run, "relief", "height"),
        f32_layer(run, "uplift", "uplift_rate"),
        f32_layer(run, "erosion_preview", "preview_height"),
    )
}

#[test]
fn no_stage_reads_the_erosion_preview() {
    assert_eq!(PIPELINE.last().map(|s| s.name()), Some("erosion_preview"));
    for stage in PIPELINE {
        for &(input_stage, layer) in stage.inputs() {
            assert_ne!(
                input_stage,
                "erosion_preview",
                "{} reads erosion_preview/{layer}",
                stage.name()
            );
        }
    }
}

#[test]
fn preview_layer_says_preview_and_not_phase_3() {
    let preview = PIPELINE.last().expect("pipeline is not empty");
    let layer = &preview.outputs()[0];
    assert_eq!(layer.name, "preview_height");
    assert_eq!(layer.units, "m");
    assert!(
        layer.meaning.starts_with("PREVIEW ONLY"),
        "{}",
        layer.meaning
    );
    assert!(
        layer.meaning.contains("not the Phase 3 erosion"),
        "{}",
        layer.meaning
    );
}

#[test]
fn sea_cells_keep_their_relief_height_exactly() {
    let out = fresh_dir("sea-cells");
    let run = generate_at(3, &sized(SIZE_8192, ""), &out, false);
    let sea = run.continent.sea_level_m;
    let (relief, _, preview) = surfaces(&run);
    let mut sea_cells = 0;
    for (i, (&r, &p)) in relief.iter().zip(&preview).enumerate() {
        if r <= sea {
            sea_cells += 1;
            assert_eq!(p.to_bits(), r.to_bits(), "sea cell {i}: {r} became {p}");
        }
    }
    assert!(sea_cells > 0, "the ocean ring has sea cells");
}

#[test]
fn land_stays_under_its_uplifted_height_and_mostly_changes() {
    let out = fresh_dir("land-bounds");
    let run = generate_at(3, &sized(SIZE_8192, ""), &out, false);
    let sea = run.continent.sea_level_m;
    let t = PreviewParams::default().time_myr;
    let (relief, rate, preview) = surfaces(&run);
    let (mut land, mut changed) = (0usize, 0usize);
    for i in 0..relief.len() {
        if relief[i] <= sea {
            continue;
        }
        land += 1;
        let top = relief[i] + rate[i].max(0.0) * t + 1.0;
        assert!(
            preview[i] <= top,
            "cell {i}: preview {} above relief {} + uplift {} x {t} Myr",
            preview[i],
            relief[i],
            rate[i]
        );
        if preview[i] != relief[i] {
            changed += 1;
        }
    }
    assert!(
        2 * changed > land,
        "only {changed} of {land} land cells changed"
    );
}

#[test]
fn two_uncached_generates_write_the_same_preview_file() {
    let overrides = sized(SIZE_8192, "");
    let first = generate_at(5, &overrides, &fresh_dir("repeat-a"), true);
    let second = generate_at(5, &overrides, &fresh_dir("repeat-b"), true);
    let (a, b) = (
        stage(&first, "erosion_preview"),
        stage(&second, "erosion_preview"),
    );
    assert!(!a.cached && !b.cached);
    assert_eq!(a.file_hash, b.file_hash);
}

/// The preview's own cost at 16k: upstream stages come from the cache (a warm
/// run with another preview time), so only the preview recomputes and its
/// record times it alone (D-24, research open question 6).
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn preview_alone_at_16k_runs_in_bounded_time() {
    let out = fresh_dir("cost-16k");
    generate_at(
        1,
        &sized(SIZE_32768, r#""erosion_preview":{"time_myr":5}"#),
        &out,
        false,
    );
    let run = generate_at(1, &sized(SIZE_32768, ""), &out, false);
    assert!(
        stage(&run, "relief").cached,
        "upstream comes from the cache"
    );
    let preview = stage(&run, "erosion_preview");
    assert!(!preview.cached);
    println!("erosion_preview at 32768 blocks: {} ms", preview.elapsed_ms);
    assert!(
        preview.elapsed_ms <= 4000,
        "preview took {} ms",
        preview.elapsed_ms
    );
}

/// Seeds 1..=3 at 16k: the preview lies in its layer range, sea cells keep
/// their relief height and a second uncached run is bit-identical.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn full_size_previews_are_in_range_keep_outlets_and_repeat() {
    let overrides = sized(SIZE_32768, "");
    let valid = PIPELINE.last().expect("pipeline is not empty").outputs()[0].valid;
    for seed in 1..=3 {
        let first = generate_at(
            seed,
            &overrides,
            &fresh_dir(&format!("full-{seed}-a")),
            true,
        );
        let sea = first.continent.sea_level_m;
        let (relief, _, preview) = surfaces(&first);
        for (i, (&r, &p)) in relief.iter().zip(&preview).enumerate() {
            assert!(
                (valid.0..=valid.1).contains(&p),
                "seed {seed} cell {i}: {p}"
            );
            if r <= sea {
                assert_eq!(p.to_bits(), r.to_bits(), "seed {seed} sea cell {i}");
            }
        }
        let second = generate_at(
            seed,
            &overrides,
            &fresh_dir(&format!("full-{seed}-b")),
            true,
        );
        assert_eq!(
            stage(&first, "erosion_preview").file_hash,
            stage(&second, "erosion_preview").file_hash,
            "seed {seed}"
        );
        let _ = std::fs::remove_dir_all(fresh_dir(&format!("full-{seed}-a")));
        let _ = std::fs::remove_dir_all(fresh_dir(&format!("full-{seed}-b")));
    }
}
