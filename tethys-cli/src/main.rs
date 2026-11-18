//! `tethys`: command-line front door to the Tethys engine.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use clap::{Args, Parser, Subcommand};
use tethys_engine::determinism::{GRID, check_determinism};
use tethys_engine::hex;
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{Request, continent_dir, generate};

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
