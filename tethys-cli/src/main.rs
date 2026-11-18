//! `tethys`: command-line front door to the Tethys engine.

mod serve;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use clap::{Args, Parser, Subcommand};
use tethys_engine::determinism::{GRID, check_determinism};
use tethys_engine::hex;
use tethys_engine::mapfile::{DType, LayerData};
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{Request, continent_dir, generate};
use tethys_engine::stages::PIPELINE;
use tethys_engine::{ENGINE_VERSION, SCHEMA_VERSION};
use tethys_render as render;

#[derive(Parser)]
#[command(name = "tethys", version, about = "Tethys deterministic world engine")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Place the continent for (seed, k) and run the stage pipeline, writing outputs
    /// under OUT/SEED/kX_Z/. Per-stage timings go to stderr.
    Generate(GenerateArgs),
    /// Generate the 3x3 grid k in {-1,0,1}^2 in shuffled visit orders plus a
    /// fresh-process rerun and compare the blake3 of every file (ENG-05).
    CheckDeterminism(CheckArgs),
    /// Render one stage layer as a heat-map PNG plus a JSON sidecar in OUT/.
    Render(RenderArgs),
    /// Write OUT/layers.json describing every stage and layer (from the stage specs).
    Layers(LayersArgs),
    /// Serve the viewer on 127.0.0.1 only: one stage layer as a pannable map, with an
    /// `Accept: application/json` twin for every URL.
    Serve(ServeArgs),
}

#[derive(Args)]
struct ServeArgs {
    /// Port on 127.0.0.1 (0 picks a free port; the actual one is printed).
    #[arg(long, default_value_t = 8787)]
    port: u16,
    /// Map-file cache root (same layout as `generate --out`).
    #[arg(long, default_value = "tethys-cache")]
    cache: PathBuf,
}

#[derive(Args)]
struct LayersArgs {
    /// Directory for layers.json.
    #[arg(long)]
    out: PathBuf,
}

/// Parameter override flags shared by every subcommand that generates.
#[derive(Args)]
struct OverrideArgs {
    /// JSON parameter overrides file: {"section": {"field": value}}.
    #[arg(long, value_name = "FILE")]
    params: Option<PathBuf>,
    /// Override one parameter (repeatable, applied after --params). Sizes below 4096
    /// blocks need world.experimental_small_sizes=true (experimental/test-only).
    #[arg(long = "set", value_name = "SECTION.FIELD=VALUE")]
    set: Vec<String>,
}

#[derive(Args)]
struct GenerateArgs {
    /// World seed (decimal u64).
    #[arg(long)]
    seed: u64,
    /// Continent grid cell as X,Z, e.g. 0,0 or -1,2.
    #[arg(long, value_parser = parse_k, allow_hyphen_values = true)]
    k: (i32, i32),
    /// Output root directory.
    #[arg(long, default_value = "tethys-cache")]
    out: PathBuf,
    #[command(flatten)]
    overrides: OverrideArgs,
    /// Stop after this stage (default: run the whole pipeline).
    #[arg(long, value_name = "STAGE")]
    through: Option<String>,
    /// Recompute every stage even when its cached map file exists.
    #[arg(long)]
    no_cache: bool,
}

#[derive(Args)]
struct CheckArgs {
    /// World seed (decimal u64).
    #[arg(long)]
    seed: u64,
    /// Output root; the check works in OUT/determinism-SEED/ (removed on success,
    /// kept on failure for inspection).
    #[arg(long, default_value = "target/determinism")]
    out: PathBuf,
    /// Number of shuffled visit orders.
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u8).range(2..=8))]
    orders: u8,
    #[command(flatten)]
    overrides: OverrideArgs,
}

#[derive(Args)]
struct RenderArgs {
    /// World seed (decimal u64).
    #[arg(long)]
    seed: u64,
    /// Continent grid cell as X,Z, e.g. 0,0 or -1,2.
    #[arg(long, value_parser = parse_k, allow_hyphen_values = true)]
    k: (i32, i32),
    /// Stage name (see `tethys layers`).
    #[arg(long)]
    stage: String,
    /// Layer name within the stage.
    #[arg(long)]
    layer: String,
    /// Directory for the PNG and its sidecar.
    #[arg(long)]
    out: PathBuf,
    /// Map-file cache root (same layout as `generate --out`).
    #[arg(long, default_value = "tethys-cache")]
    cache: PathBuf,
    #[command(flatten)]
    overrides: OverrideArgs,
    /// Colour map: viridis, vik or categorical (default chosen from the layer spec).
    #[arg(long, value_parser = parse_cmap)]
    cmap: Option<render::Cmap>,
    /// Colour range minimum (requires --max).
    #[arg(long, requires = "max", allow_hyphen_values = true)]
    min: Option<f32>,
    /// Colour range maximum (requires --min).
    #[arg(long, requires = "min", allow_hyphen_values = true)]
    max: Option<f32>,
    /// log10 colour scaling (refused for code layers and ranges reaching 0 or below).
    #[arg(long)]
    log: bool,
    /// Skip the NW hillshade (on by default, always computed from relief/height).
    #[arg(long)]
    no_hillshade: bool,
}

fn parse_cmap(s: &str) -> Result<render::Cmap, String> {
    render::Cmap::parse(s).ok_or_else(|| format!("expected viridis, vik or categorical, got {s:?}"))
}

fn parse_k(s: &str) -> Result<(i32, i32), String> {
    let (x, z) = s
        .split_once(',')
        .ok_or_else(|| format!("expected X,Z, got {s:?}"))?;
    let parse = |v: &str| {
        v.trim()
            .parse::<i32>()
            .map_err(|e| format!("bad coordinate {v:?}: {e}"))
    };
    Ok((parse(x)?, parse(z)?))
}

fn main() -> ExitCode {
    match Cli::parse().cmd {
        Cmd::Generate(args) => run_generate(&args),
        Cmd::CheckDeterminism(args) => run_check_determinism(&args),
        Cmd::Layers(args) => match run_layers(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("error: {message}");
                ExitCode::FAILURE
            }
        },
        Cmd::Serve(args) => match serve::run(args.port, args.cache) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("error: {message}");
                ExitCode::FAILURE
            }
        },
        Cmd::Render(args) => match run_render(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("error: {message}");
                ExitCode::FAILURE
            }
        },
    }
}

fn build_overrides(args: &OverrideArgs) -> Result<Overrides, String> {
    let mut overrides = match &args.params {
        Some(path) => {
            let bytes = std::fs::read(path)
                .map_err(|e| format!("cannot read --params {}: {e}", path.display()))?;
            Overrides::from_json_bytes(&bytes).map_err(|e| e.to_string())?
        }
        None => Overrides::default(),
    };
    for item in &args.set {
        let (path, raw) = item
            .split_once('=')
            .ok_or_else(|| format!("invalid --set {item:?}: expected SECTION.FIELD=VALUE"))?;
        overrides.set(path, raw).map_err(|e| e.to_string())?;
    }
    Ok(overrides)
}

fn run_generate(args: &GenerateArgs) -> ExitCode {
    let overrides = match build_overrides(&args.overrides) {
        Ok(overrides) => overrides,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::FAILURE;
        }
    };
    let req = Request {
        seed: args.seed,
        k: args.k,
        overrides: &overrides,
        out_dir: &args.out,
        through: args.through.as_deref(),
        no_cache: args.no_cache,
    };
    match generate(&req) {
        Ok(run) => {
            for stage in &run.stages {
                eprintln!(
                    "{} {} {} ms {}",
                    stage.name,
                    &hex(&stage.cache_key)[..16],
                    stage.elapsed_ms,
                    if stage.cached { "cached" } else { "computed" }
                );
            }
            println!("{}", continent_dir(&args.out, args.seed, args.k).display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Every stage in PIPELINE order with its inputs and output layer specs, in declared
/// order (D-05). The viewer's serve module reuses this as `crate::layers_json()`.
fn layers_json() -> serde_json::Value {
    let stages: Vec<serde_json::Value> = PIPELINE
        .iter()
        .map(|stage| {
            let inputs: Vec<serde_json::Value> = stage
                .inputs()
                .iter()
                .map(|(s, l)| serde_json::json!({ "stage": s, "layer": l }))
                .collect();
            let layers: Vec<serde_json::Value> = stage
                .outputs()
                .iter()
                .map(|spec| {
                    serde_json::json!({
                        "name": spec.name,
                        "units": spec.units,
                        "meaning": spec.meaning,
                        "valid_range": [spec.valid.0, spec.valid.1],
                        "dtype": match spec.dtype {
                            DType::F32 => "f32",
                            DType::U8 => "u8",
                        },
                        "signed": spec.signed,
                    })
                })
                .collect();
            serde_json::json!({
                "name": stage.name(),
                "code_version": stage.code_version(),
                "inputs": inputs,
                "layers": layers,
            })
        })
        .collect();
    serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "engine_version": ENGINE_VERSION,
        "stages": stages,
    })
}

fn run_layers(args: &LayersArgs) -> Result<(), String> {
    let mut json = serde_json::to_vec_pretty(&layers_json()).map_err(|e| e.to_string())?;
    json.push(b'\n');
    std::fs::create_dir_all(&args.out)
        .map_err(|e| format!("cannot create {}: {e}", args.out.display()))?;
    let path = args.out.join("layers.json");
    std::fs::write(&path, &json).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!("{}", path.display());
    Ok(())
}

fn run_render(args: &RenderArgs) -> Result<(), String> {
    // Names are validated against PIPELINE before anything is generated or written,
    // and the file names below use only integers and those validated names (T-01-12).
    let (stage, spec) = render::find_layer(&args.stage, &args.layer).map_err(|e| e.to_string())?;
    let overrides = build_overrides(&args.overrides)?;
    let hillshade = !args.no_hillshade;
    // The hillshade source is relief/height, so generate through relief when it is on.
    let through = if hillshade { "relief" } else { stage.name() };
    let req = Request {
        seed: args.seed,
        k: args.k,
        overrides: &overrides,
        out_dir: &args.cache,
        through: Some(through),
        no_cache: false,
    };
    let run = generate(&req).map_err(|e| e.to_string())?;
    let (header, layer, _) =
        render::load_layer(&run, stage.name(), spec.name).map_err(|e| e.to_string())?;
    let opts = render::RenderOpts {
        cmap: args.cmap,
        range: args.min.zip(args.max),
        log: args.log,
        hillshade,
    };
    let resolved = render::resolve(spec, &layer.data, &opts).map_err(|e| e.to_string())?;
    let shade = if hillshade {
        let (hh, height, _) =
            render::load_layer(&run, "relief", "height").map_err(|e| e.to_string())?;
        let LayerData::F32(values) = &height.data else {
            return Err("relief/height is not an f32 layer".to_owned());
        };
        if (hh.width, hh.height) != (header.width, header.height) {
            return Err("relief/height dimensions differ from the rendered layer".to_owned());
        }
        Some(render::hillshade(
            values,
            hh.width,
            hh.height,
            hh.metres_per_cell,
        ))
    } else {
        None
    };
    let map = render::render_layer(
        &layer.data,
        header.width,
        header.height,
        &resolved,
        shade.as_deref(),
    );
    let strip = render::legend(
        &resolved,
        spec,
        stage.name(),
        header.metres_per_cell,
        header.height,
    );
    let png = render::encode_png(&render::compose_with_legend(&map, &strip))
        .map_err(|e| e.to_string())?;
    let base = format!(
        "s{}_k{}_{}_{}_{}",
        args.seed,
        args.k.0,
        args.k.1,
        stage.name(),
        spec.name
    );
    let png_name = format!("{base}.png");
    let sidecar = render::sidecar(&run, &header, spec, &resolved, &png_name, true);
    let mut json = serde_json::to_vec_pretty(&sidecar).map_err(|e| e.to_string())?;
    json.push(b'\n');
    std::fs::create_dir_all(&args.out)
        .map_err(|e| format!("cannot create {}: {e}", args.out.display()))?;
    let png_path = args.out.join(&png_name);
    let json_path = args.out.join(format!("{base}.json"));
    std::fs::write(&png_path, &png)
        .map_err(|e| format!("cannot write {}: {e}", png_path.display()))?;
    std::fs::write(&json_path, &json)
        .map_err(|e| format!("cannot write {}: {e}", json_path.display()))?;
    println!("{}", png_path.display());
    println!("{}", json_path.display());
    Ok(())
}

/// Spawns this executable as `generate` for every k in GRID into `out`, forwarding the
/// override flags, so the compared tree comes from fresh processes.
fn generate_fresh_processes(seed: u64, out: &Path, overrides: &OverrideArgs) -> Result<(), String> {
    let exe =
        std::env::current_exe().map_err(|e| format!("cannot locate tethys executable: {e}"))?;
    for (x, z) in GRID {
        let mut cmd = Command::new(&exe);
        cmd.arg("generate")
            .arg("--seed")
            .arg(seed.to_string())
            .arg(format!("--k={x},{z}"))
            .arg("--out")
            .arg(out);
        if let Some(params) = &overrides.params {
            cmd.arg("--params").arg(params);
        }
        for item in &overrides.set {
            cmd.arg("--set").arg(item);
        }
        let output = cmd
            .output()
            .map_err(|e| format!("cannot spawn {}: {e}", exe.display()))?;
        if !output.status.success() {
            return Err(format!(
                "fresh-process generate --k={x},{z} failed ({}): {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
    }
    Ok(())
}

fn run_check_determinism(args: &CheckArgs) -> ExitCode {
    let overrides = match build_overrides(&args.overrides) {
        Ok(overrides) => overrides,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::FAILURE;
        }
    };
    // Only this integer-named directory below --out is ever removed (T-01-07).
    let work = args.out.join(format!("determinism-{}", args.seed));
    let reset = || -> std::io::Result<()> {
        if work.exists() {
            std::fs::remove_dir_all(&work)?;
        }
        std::fs::create_dir_all(&work)
    };
    if let Err(e) = reset() {
        eprintln!("error: cannot prepare {}: {e}", work.display());
        return ExitCode::FAILURE;
    }
    let fresh = work.join("fresh");
    if let Err(message) = generate_fresh_processes(args.seed, &fresh, &args.overrides) {
        eprintln!("error: {message}");
        return ExitCode::FAILURE;
    }
    let extra = [("fresh-process".to_owned(), fresh)];
    let report = match check_determinism(
        args.seed,
        &overrides,
        &work,
        usize::from(args.orders),
        &extra,
    ) {
        Ok(report) => report,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    for (i, order) in report.orders.iter().enumerate() {
        let ks: Vec<String> = order.iter().map(|(x, z)| format!("{x},{z}")).collect();
        println!("order {i}: {}", ks.join(" "));
    }
    println!("files per tree: {}", report.files_per_tree);
    for d in &report.differences {
        println!("difference: {} {} ({})", d.tree, d.path, d.kind);
    }
    println!("differences: {}", report.differences.len());
    if report.differences.is_empty() {
        if let Err(e) = std::fs::remove_dir_all(&work) {
            eprintln!("warning: cannot remove {}: {e}", work.display());
        }
        ExitCode::SUCCESS
    } else {
        eprintln!("trees kept for inspection in {}", work.display());
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_k_accepts_negative_cells() {
        assert_eq!(parse_k("-1,0"), Ok((-1, 0)));
        assert_eq!(parse_k("3,-7"), Ok((3, -7)));
    }

    #[test]
    fn parse_k_rejects_malformed_input() {
        assert!(parse_k("1").is_err());
        assert!(parse_k("a,1").is_err());
    }
}
