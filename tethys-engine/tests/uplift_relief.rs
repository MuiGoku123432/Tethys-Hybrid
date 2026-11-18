//! Plate-lite uplift and relief (ENG-07, ROADMAP criterion 5) at full continent
//! size (D-17): belts rise on convergent boundaries, survive zero noise, move with
//! plate and uplift parameters and are never placed by noise; a relief-only change
//! restarts from the relief stage; the ocean ring holds on the final height.

use std::path::PathBuf;

use tethys_engine::mapfile::{self, LayerData};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{Request, Run, StageRecord, generate};
use tethys_engine::stages::PIPELINE;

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

/// Largest |v[a] - v[b]| over 4-adjacent cells a, b that both pass `keep`, with a.
fn max_adjacent_step(v: &[f32], w: usize, keep: impl Fn(usize) -> bool) -> (f32, usize) {
    let mut worst = (0.0f32, 0usize);
    for a in 0..v.len() {
        for b in [a + 1, a + w] {
            let wraps = b == a + 1 && b % w == 0;
            if wraps || b >= v.len() || !keep(a) || !keep(b) {
                continue;
            }
            let step = (v[a] - v[b]).abs();
            if step > worst.0 {
                worst = (step, a);
            }
        }
    }
    worst
}

/// UAT gap (test 2, item 3): belts are continuous across plate cells, so no land
/// cell pair steps by more than 250 m in uplift (about 3000 m before the fix).
#[test]
fn uplift_has_no_seams_on_land() {
    let out = fresh_dir("seams");
    let continents = [
        (1, at_4096("")),
        (2, at_4096("")),
        (3, at_4096("")),
        (42, Overrides::default()),
    ];
    for (seed, overrides) in &continents {
        let run = generate_at(*seed, (0, 0), overrides, &out);
        let sea = run.continent.sea_level_m;
        let w = run.continent.width_cells as usize;
        let base = f32_layer(&run, "crust", "base_height");
        let uplift = f32_layer(&run, "uplift", "uplift");
        let (step, cell) = max_adjacent_step(&uplift, w, |i| base[i] >= sea);
        assert!(
            step <= 250.0,
            "seed {seed}: land uplift steps {step} m at cell ({}, {})",
            cell % w,
            cell / w
        );
    }
}

/// D-11: the plate distance fields are distances to boundary segments, so they
/// are 1-Lipschitz: 4-adjacent cells differ by at most one cell width.
#[test]
fn plate_distance_layers_are_continuous() {
    let out = fresh_dir("plate-distances");
    for seed in [1, 2, 3] {
        let run = generate_at(seed, (0, 0), &at_4096(""), &out);
        let w = run.continent.width_cells as usize;
        let bound = (run.continent.metres_per_cell + 0.5) as f32;
        let all = f32_layer(&run, "crust", "boundary_dist");
        let (step, cell) = max_adjacent_step(&all, w, |_| true);
        assert!(
            step <= bound,
            "seed {seed}: boundary_dist steps {step} m at cell {cell}"
        );
        for layer in ["convergent_dist", "divergent_dist"] {
            let d = f32_layer(&run, "crust", layer);
            let (step, cell) = max_adjacent_step(&d, w, |i| d[i] < 1.0e7);
            assert!(
                step <= bound,
                "seed {seed}: {layer} steps {step} m at cell {cell}"
            );
        }
    }
}

/// Criterion 5 / D-11: with zero noise every height is exactly base + uplift, and
/// the ranges remain.
#[test]
fn zero_noise_height_is_base_plus_uplift_bit_for_bit() {
    let out = fresh_dir("zero-noise");
    let zero = at_4096(r#""relief":{"noise_amplitude_m":0}"#);
    for seed in [1, 2, 3] {
        let run = generate_at(seed, (0, 0), &zero, &out);
        let base = f32_layer(&run, "crust", "base_height");
        let uplift = f32_layer(&run, "uplift", "uplift");
        let height = f32_layer(&run, "relief", "height");
        for i in 0..height.len() {
            assert_eq!(
                height[i].to_bits(),
                (base[i] + uplift[i]).to_bits(),
                "seed {seed}: cell {i}"
            );
        }
        assert!(
            max(&height) > 1000.0,
            "seed {seed}: max height {}",
            max(&height)
        );
    }
}

/// Cells with uplift above 500 m.
fn belt_cells(run: &Run) -> Vec<usize> {
    let uplift = f32_layer(run, "uplift", "uplift");
    (0..uplift.len()).filter(|&i| uplift[i] > 500.0).collect()
}

/// Criterion 5 / D-11: changing plate or uplift parameters moves the ranges.
#[test]
fn ranges_move_with_plate_and_uplift_parameters() {
    let out = fresh_dir("moving-ranges");
    let baseline = generate_at(1, (0, 0), &at_4096(""), &out);
    let s0 = belt_cells(&baseline);
    assert!(!s0.is_empty(), "baseline has belts");

    let narrow = generate_at(
        1,
        (0, 0),
        &at_4096(r#""uplift":{"belt_half_width_m":3000}"#),
        &out,
    );
    assert_ne!(belt_cells(&narrow), s0, "belt_half_width_m moves belts");

    let plates = generate_at(
        1,
        (0, 0),
        &at_4096(r#""crust":{"blocks_per_side":5}"#),
        &out,
    );
    assert_ne!(belt_cells(&plates), s0, "blocks_per_side moves belts");

    let low = generate_at(
        1,
        (0, 0),
        &at_4096(r#""uplift":{"peak_uplift_m":1500}"#),
        &out,
    );
    let base_max = max(&f32_layer(&baseline, "uplift", "uplift"));
    let low_max = max(&f32_layer(&low, "uplift", "uplift"));
    assert!(low_max <= 1500.0, "peak_uplift_m caps uplift: {low_max}");
    assert!(low_max < base_max, "{low_max} < {base_max}");
}

/// ENG-07: default noise adds bounded detail, and every cell above 800 m sits on
/// an uplift belt, so noise never places a range.
#[test]
fn noise_perturbs_detail_but_never_places_ranges() {
    let out = fresh_dir("detail-only");
    let amplitude = 150.0; // ReliefParams::default().noise_amplitude_m
    for seed in [1, 2, 3] {
        let run = generate_at(seed, (0, 0), &at_4096(""), &out);
        let base = f32_layer(&run, "crust", "base_height");
        let uplift = f32_layer(&run, "uplift", "uplift");
        let height = f32_layer(&run, "relief", "height");
        let mut perturbed = 0usize;
        for i in 0..height.len() {
            let detail = height[i] - (base[i] + uplift[i]);
            assert!(
                detail.abs() <= amplitude + 0.01,
                "seed {seed}: cell {i} detail {detail} m"
            );
            if detail != 0.0 {
                perturbed += 1;
            }
            if height[i] > 800.0 {
                assert!(
                    uplift[i] > 300.0,
                    "seed {seed}: cell {i} height {} m with uplift {} m",
                    height[i],
                    uplift[i]
                );
            }
        }
        assert!(
            perturbed > height.len() / 2,
            "seed {seed}: noise touched only {perturbed} cells"
        );
    }
}

/// ENG-02: a relief-only change reuses the crust and uplift files and writes a
/// second relief file beside the first.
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
    for name in ["crust", "uplift"] {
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

/// D-10 / ENG-06: the ocean ring holds on the final height layer for the 3x3 grid
/// at default sizes.
#[test]
fn ocean_ring_holds_on_final_height() {
    let out = fresh_dir("ring");
    let margin = 0.12; // CrustParams::default().edge_margin_frac
    for kx in -1..=1 {
        for kz in -1..=1 {
            let run = generate_at(42, (kx, kz), &Overrides::default(), &out);
            let sea = run.continent.sea_level_m;
            let height = f32_layer(&run, "relief", "height");
            let (w, h) = (
                run.continent.width_cells as usize,
                run.continent.height_cells as usize,
            );
            let band = (margin * w as f64) as usize;
            for z in 0..h {
                for x in 0..w {
                    let edge = x.min(w - 1 - x).min(z).min(h - 1 - z);
                    let v = height[z * w + x];
                    if edge < band {
                        assert!(
                            v < sea - 1000.0,
                            "k=({kx},{kz}) cell ({x},{z}) in edge band has {v} m"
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
            if [
                "base_height",
                "boundary_dist",
                "convergent_dist",
                "divergent_dist",
                "uplift",
                "height",
            ]
            .contains(&spec.name)
            {
                assert_eq!(spec.units, "m", "{}/{}", stage.name(), spec.name);
                seen.push(spec.name);
            }
        }
    }
    seen.sort_unstable();
    assert_eq!(
        seen,
        [
            "base_height",
            "boundary_dist",
            "convergent_dist",
            "divergent_dist",
            "height",
            "uplift"
        ]
    );
}
