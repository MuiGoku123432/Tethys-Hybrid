//! Elevation from crust, uplift rate and relief (ENG-07, ROADMAP criterion 5 as
//! restated by D-12): high ground stands on thickened crust, survives zero noise
//! bit for bit, moves with tectonics and uplift parameters and is never placed by
//! noise; a relief-only change restarts from the relief stage; the ocean ring
//! holds on the final height.

use std::path::PathBuf;

use tethys_engine::mapfile::{self, LayerData};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{Request, Run, StageRecord, generate};
use tethys_engine::stages::PIPELINE;
use tethys_engine::stages::crust::CrustParams;
use tethys_engine::stages::relief::ReliefParams;
use tethys_engine::stages::tectonics::TectonicsParams;

/// Pins the continent to 4096 blocks (512 cells), inside the default range.
const SIZE_4096: &str = r#""world":{"size_min_blocks":4096,"size_max_blocks":4096}"#;
/// Pins the continent to 16384 blocks (2048 cells); release only (D-17).
const SIZE_16384: &str = r#""world":{"size_min_blocks":16384,"size_max_blocks":16384}"#;

fn fresh_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("uplift_relief")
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

fn at_4096(extra: &str) -> Overrides {
    sized(SIZE_4096, extra)
}

fn at_16384(extra: &str) -> Overrides {
    sized(SIZE_16384, extra)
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

fn max(values: &[f32]) -> f32 {
    values.iter().copied().fold(f32::NEG_INFINITY, f32::max)
}

/// Criterion 5 / D-12: with zero noise every height is exactly the crust
/// elevation.
#[test]
fn zero_noise_height_is_crust_elevation_bit_for_bit() {
    let out = fresh_dir("zero-noise");
    let zero = at_4096(r#""relief":{"noise_amplitude_m":0}"#);
    for seed in [1, 2, 3] {
        let run = generate_at(seed, (0, 0), &zero, &out);
        let elevation = f32_layer(&run, "crust", "elevation");
        let height = f32_layer(&run, "relief", "height");
        for (i, (h, e)) in height.iter().zip(&elevation).enumerate() {
            assert_eq!(h.to_bits(), e.to_bits(), "seed {seed}: cell {i}");
        }
    }
}

/// Criterion 5 / D-12: the high ground stands on thickened crust. Every cell at
/// or above 1500 m lies on crust at least 5 km thicker than normal continental
/// crust.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn high_ground_stands_on_thickened_crust() {
    let out = fresh_dir("thickened");
    let thick = f64::from(TectonicsParams::default().continental_thickness_m) + 5000.0;
    for seed in [1, 2, 3] {
        let run = generate_at(seed, (0, 0), &at_16384(""), &out);
        let height = f32_layer(&run, "relief", "height");
        let thickness = f32_layer(&run, "tectonics", "thickness");
        let top = max(&height);
        println!("seed {seed}: max height {top} m");
        assert!(top > 1000.0, "seed {seed}: max height {top} m");
        for (i, (&h, &t)) in height.iter().zip(&thickness).enumerate() {
            if h >= 1500.0 {
                assert!(
                    f64::from(t) >= thick,
                    "seed {seed}: cell {i} at {h} m on {t} m crust"
                );
            }
        }
    }
}

/// Cells at or above 1000 m.
fn high_cells(run: &Run) -> Vec<usize> {
    let height = f32_layer(run, "relief", "height");
    (0..height.len()).filter(|&i| height[i] >= 1000.0).collect()
}

/// Criterion 5 / D-12: changing a tectonics parameter moves the ranges, and
/// changing an uplift parameter moves the uplift belts.
#[test]
#[cfg_attr(debug_assertions, ignore = "16k continents run in release (D-17)")]
fn ranges_move_with_tectonics_and_uplift_parameters() {
    let out = fresh_dir("moving-ranges");
    let baseline = generate_at(1, (0, 0), &at_16384(""), &out);
    let s0 = high_cells(&baseline);
    assert!(!s0.is_empty(), "baseline has high ground");

    let slow = generate_at(
        1,
        (0, 0),
        &at_16384(r#""tectonics":{"speed_max_mm_yr":40}"#),
        &out,
    );
    assert_ne!(high_cells(&slow), s0, "speed_max_mm_yr moves the ranges");

    let base_max = max(&f32_layer(&baseline, "uplift", "uplift_rate"));
    let half = generate_at(
        1,
        (0, 0),
        &at_16384(r#""uplift":{"uplift_per_closing":50}"#),
        &out,
    );
    let half_max = max(&f32_layer(&half, "uplift", "uplift_rate"));
    println!("max uplift rate {base_max} -> {half_max} m/Myr");
    assert!(base_max > 0.0, "baseline has an active convergent boundary");
    assert!(half_max < base_max, "{half_max} < {base_max}");
}

/// ENG-07 / Pitfall 7: default noise adds bounded detail, never moves a cell
/// across sea level and touches most cells.
#[test]
fn noise_perturbs_detail_but_never_crosses_sea_level() {
    let out = fresh_dir("detail-only");
    let amplitude = ReliefParams::default().noise_amplitude_m;
    for seed in [1, 2, 3] {
        let run = generate_at(seed, (0, 0), &at_4096(""), &out);
        let sea = run.continent.sea_level_m;
        let elevation = f32_layer(&run, "crust", "elevation");
        let height = f32_layer(&run, "relief", "height");
        let mut perturbed = 0usize;
        for (i, (&h, &e)) in height.iter().zip(&elevation).enumerate() {
            let detail = h - e;
            assert!(
                detail.abs() <= amplitude + 0.01,
                "seed {seed}: cell {i} detail {detail} m"
            );
            assert_eq!(h >= sea, e >= sea, "seed {seed}: cell {i} {e} -> {h} m");
            if detail != 0.0 {
                perturbed += 1;
            }
        }
        assert!(
            perturbed > height.len() / 2,
            "seed {seed}: noise touched only {perturbed} cells"
        );
    }
}

/// ENG-02: a relief-only change reuses the tectonics, crust and uplift files and
/// writes a second relief file beside the first.
#[test]
fn relief_only_change_restarts_from_relief() {
    let out = fresh_dir("restart");
    let first = generate_at(1, (0, 0), &at_4096(""), &out);
    let second = generate_at(
        1,
        (0, 0),
        &at_4096(r#""relief":{"noise_amplitude_m":50}"#),
        &out,
    );
    for name in ["tectonics", "crust", "uplift"] {
        let (a, b) = (stage(&first, name), stage(&second, name));
        assert!(b.cached, "{name} is reused");
        assert_eq!(a.path, b.path, "{name} path");
        assert_eq!(a.file_hash, b.file_hash, "{name} blake3");
    }
    let (a, b) = (stage(&first, "relief"), stage(&second, "relief"));
    assert!(!b.cached, "relief recomputes");
    assert_ne!(a.cache_key, b.cache_key);
    assert_ne!(a.path, b.path);
    assert!(a.path.exists() && b.path.exists());
}

/// D-15 / ENG-06: the ocean ring holds on the final height layer for the 3x3
/// grid at default sizes: every cell within a quarter of the edge fade band is
/// deeper than 4500 m.
#[test]
fn ocean_ring_holds_on_final_height() {
    let out = fresh_dir("ring");
    let ring_m = f64::from(CrustParams::default().edge_fade_m) / 4.0;
    for kx in -1..=1 {
        for kz in -1..=1 {
            let run = generate_at(42, (kx, kz), &Overrides::default(), &out);
            let sea = run.continent.sea_level_m;
            let mpc = run.continent.metres_per_cell;
            let height = f32_layer(&run, "relief", "height");
            let (w, h) = (
                run.continent.width_cells as usize,
                run.continent.height_cells as usize,
            );
            for z in 0..h {
                for x in 0..w {
                    let edge = x.min(w - 1 - x).min(z).min(h - 1 - z);
                    let v = height[z * w + x];
                    if (edge as f64 + 0.5) * mpc < ring_m {
                        assert!(
                            v < sea - 4500.0,
                            "k=({kx},{kz}) cell ({x},{z}) in the ring has {v} m"
                        );
                    }
                }
            }
        }
    }
}

/// ENG-03 / D-10: every height-like layer is in metres.
#[test]
fn metre_layers_declare_units_m() {
    let mut seen = Vec::new();
    for stage in PIPELINE {
        for spec in stage.outputs() {
            if ["elevation", "height", "thickness"].contains(&spec.name) {
                assert_eq!(spec.units, "m", "{}/{}", stage.name(), spec.name);
                seen.push(spec.name);
            }
        }
    }
    seen.sort_unstable();
    assert_eq!(seen, ["elevation", "height", "thickness"]);
}
