//! VWR-01 contract for `tethys render` and `tethys layers`, exercised through the real
//! binary: PNG dimensions, sidecar keys, unknown-name errors, categorical code layers
//! and layers.json generated from the stage output specs.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use tethys_engine::stages::PIPELINE;

/// Width of the legend strip `render` appends to the map (render::LEGEND_WIDTH).
const LEGEND_WIDTH: u64 = 240;

/// Pins the continent to 4096 blocks, inside the default size range (D-17).
const SIZE_4096: [&str; 4] = [
    "--set",
    "world.size_min_blocks=4096",
    "--set",
    "world.size_max_blocks=4096",
];

const SIDECAR_KEYS: [&str; 22] = [
    "schema_version",
    "engine_version",
    "seed",
    "k",
    "stage",
    "stage_code_version",
    "layer",
    "units",
    "meaning",
    "range",
    "data_range",
    "colour_map",
    "log",
    "hillshade",
    "hillshade_source",
    "legend",
    "param_hash",
    "cache_key",
    "width",
    "height",
    "metres_per_cell",
    "png",
];

/// An empty per-test directory under the cargo target tmpdir.
fn work_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("clear work dir");
    }
    std::fs::create_dir_all(&dir).expect("create work dir");
    dir
}

fn tethys(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tethys"))
        .args(args)
        .output()
        .expect("spawn tethys")
}

/// Runs `tethys render` for seed 42, k 0,0 at 4096 blocks, writing into `work/out`.
fn render(work: &Path, stage: &str, layer: &str) -> Output {
    render_with(work, stage, layer, &[])
}

/// `render` with `extra` arguments appended.
fn render_with(work: &Path, stage: &str, layer: &str, extra: &[&str]) -> Output {
    let out = work.join("out");
    let cache = work.join("cache");
    let mut args = vec![
        "render",
        "--seed",
        "42",
        "--k",
        "0,0",
        "--stage",
        stage,
        "--layer",
        layer,
        "--out",
        out.to_str().expect("utf-8 path"),
        "--cache",
        cache.to_str().expect("utf-8 path"),
    ];
    args.extend(SIZE_4096);
    args.extend(extra);
    tethys(&args)
}

fn read_json(path: &Path) -> Value {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_slice(&bytes).expect("valid UTF-8 JSON")
}

fn layers_json(work: &Path) -> Value {
    let out = work.join("layers");
    let output = tethys(&["layers", "--out", out.to_str().expect("utf-8 path")]);
    assert!(
        output.status.success(),
        "tethys layers failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    read_json(&out.join("layers.json"))
}

#[test]
fn layers_json_lists_stages_in_pipeline_order_with_layer_specs() {
    let doc = layers_json(&work_dir("render-it-layers-order"));
    assert!(doc["schema_version"].is_u64(), "{doc}");
    assert!(doc["engine_version"].is_string(), "{doc}");
    let stages = doc["stages"].as_array().expect("stages array");
    let names: Vec<&str> = stages.iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        ["tectonics", "crust", "uplift", "relief", "erosion_preview"]
    );
    for (stage, expected) in stages.iter().zip(PIPELINE) {
        assert_eq!(stage["code_version"], u64::from(expected.code_version()));
        assert!(stage["inputs"].is_array(), "{stage}");
        let layers = stage["layers"].as_array().expect("layers array");
        let got: Vec<&str> = layers.iter().map(|l| l["name"].as_str().unwrap()).collect();
        let want: Vec<&str> = expected.outputs().iter().map(|l| l.name).collect();
        assert_eq!(got, want, "layer order for {}", expected.name());
        for layer in layers {
            assert!(layer["units"].is_string(), "{layer}");
            assert!(layer["meaning"].is_string(), "{layer}");
            let range = layer["valid_range"].as_array().expect("valid_range");
            assert_eq!(range.len(), 2, "{layer}");
            assert!(range[0].as_f64().unwrap() <= range[1].as_f64().unwrap());
            assert!(
                matches!(layer["dtype"].as_str(), Some("f32" | "u8")),
                "{layer}"
            );
            assert!(layer["signed"].is_boolean(), "{layer}");
        }
    }
}

#[test]
fn height_like_layers_are_in_metres() {
    let doc = layers_json(&work_dir("render-it-layers-units"));
    let mut seen = Vec::new();
    for stage in doc["stages"].as_array().expect("stages") {
        for layer in stage["layers"].as_array().expect("layers") {
            let name = layer["name"].as_str().unwrap();
            if matches!(name, "elevation" | "height" | "thickness") {
                assert_eq!(layer["units"], "m", "{name}");
                seen.push(name.to_owned());
            }
        }
    }
    seen.sort();
    assert_eq!(seen, ["elevation", "height", "thickness"]);
}

#[test]
fn relief_height_png_matches_sidecar_and_sidecar_has_every_key() {
    let work = work_dir("render-it-relief");
    let output = render(&work, "relief", "height");
    assert!(
        output.status.success(),
        "render failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let out = work.join("out");
    let sidecar = read_json(&out.join("s42_k0_0_relief_height.json"));
    for key in SIDECAR_KEYS {
        assert!(sidecar.get(key).is_some(), "sidecar lacks {key}: {sidecar}");
    }
    assert_eq!(sidecar["seed"], "42");
    assert_eq!(sidecar["units"], "m");
    for key in ["param_hash", "cache_key"] {
        let hex = sidecar[key].as_str().expect("hex string");
        assert!(
            hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
            "{key} = {hex}"
        );
    }

    let file = std::fs::File::open(out.join("s42_k0_0_relief_height.png")).expect("open png");
    let reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .expect("decodable png");
    let info = reader.info();
    let width = sidecar["width"].as_u64().unwrap();
    let height = sidecar["height"].as_u64().unwrap();
    assert_eq!(u64::from(info.height), height);
    assert_eq!(u64::from(info.width), width + LEGEND_WIDTH);
}

#[test]
fn unknown_layer_exits_1_lists_valid_names_and_writes_nothing() {
    let work = work_dir("render-it-unknown");
    let output = render(&work, "relief", "no_such_layer");
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("height"), "stderr: {stderr}");
    let output = render(&work, "no_such_stage", "height");
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("crust") && stderr.contains("relief"),
        "stderr: {stderr}"
    );
    let out = work.join("out");
    let written = std::fs::read_dir(&out).map_or(0, |d| d.count());
    assert_eq!(written, 0, "files written to {}", out.display());
}

#[test]
fn tectonics_boundary_type_uses_categorical_colour_map() {
    let work = work_dir("render-it-categorical");
    let output = render(&work, "tectonics", "boundary_type");
    assert!(
        output.status.success(),
        "render failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let sidecar = read_json(
        &work
            .join("out")
            .join("s42_k0_0_tectonics_boundary_type.json"),
    );
    assert_eq!(sidecar["colour_map"], "categorical");
}

/// Renders `stage/layer` with hillshade on and returns its sidecar.
fn shaded_sidecar(dir: &str, stage: &str, layer: &str) -> Value {
    let work = work_dir(dir);
    let output = render(&work, stage, layer);
    assert!(
        output.status.success(),
        "render {stage}/{layer} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    read_json(
        &work
            .join("out")
            .join(format!("s42_k0_0_{stage}_{layer}.json")),
    )
}

#[test]
fn erosion_preview_renders_with_hillshade_from_its_own_heights() {
    let sidecar = shaded_sidecar(
        "render-it-preview-hillshade",
        "erosion_preview",
        "preview_height",
    );
    assert_eq!(sidecar["stage"], "erosion_preview");
    assert_eq!(sidecar["hillshade"], true);
    assert_eq!(
        sidecar["hillshade_source"],
        "erosion_preview/preview_height"
    );
}

#[test]
fn stages_before_the_preview_keep_relief_hillshade() {
    let sidecar = shaded_sidecar("render-it-tectonics-hillshade", "tectonics", "crust_type");
    assert_eq!(sidecar["stage"], "tectonics");
    assert_eq!(sidecar["hillshade_source"], "relief/height");
}

#[test]
fn fold_direction_defaults_to_the_cyclic_colour_map_over_0_to_180() {
    let sidecar = shaded_sidecar("render-it-fold-dir", "tectonics", "fold_dir");
    assert_eq!(sidecar["colour_map"], "cyclic", "{sidecar}");
    assert_eq!(
        sidecar["range"],
        serde_json::json!([0.0, 180.0]),
        "{sidecar}"
    );
}

#[test]
fn cmap_cyclic_is_accepted_on_a_scalar_layer() {
    let work = work_dir("render-it-cmap-cyclic");
    let output = render_with(&work, "relief", "height", &["--cmap", "cyclic"]);
    assert!(
        output.status.success(),
        "render --cmap cyclic failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let sidecar = read_json(&work.join("out").join("s42_k0_0_relief_height.json"));
    assert_eq!(sidecar["colour_map"], "cyclic");
}
