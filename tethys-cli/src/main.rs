//! `tethys`: command-line front door to the Tethys engine.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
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
    /// JSON parameter overrides file: {"section": {"field": value}}.
    #[arg(long, value_name = "FILE")]
    params: Option<PathBuf>,
    /// Override one parameter (repeatable, applied after --params). Sizes below 4096
    /// blocks need world.experimental_small_sizes=true (experimental/test-only).
    #[arg(long = "set", value_name = "SECTION.FIELD=VALUE")]
    set: Vec<String>,
    /// Stop after this stage (default: run the whole pipeline).
    #[arg(long, value_name = "STAGE")]
    through: Option<String>,
    /// Recompute every stage even when its cached map file exists.
    #[arg(long)]
    no_cache: bool,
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
    }
}

fn build_overrides(args: &GenerateArgs) -> Result<Overrides, String> {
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
    let overrides = match build_overrides(args) {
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
