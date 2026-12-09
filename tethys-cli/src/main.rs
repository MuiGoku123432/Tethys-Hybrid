//! `tethys`: command-line front door to the Tethys engine.

mod blocks_out;
mod body_out;
mod breathe_out;
mod land_height;
mod preview_out;
mod rifts_out;
mod serve;
mod sheet;
mod uplift_out;
mod world_report;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use clap::{Args, Parser, Subcommand};
use tethys_engine::column::ColumnSettings;
use tethys_engine::determinism::{GRID, check_determinism, hash_tree};
use tethys_engine::hex;
use tethys_engine::params::Overrides;
use tethys_engine::params::{DETAIL_CELL_BLOCKS, REGION_CORE_CELLS, WORLD_METRES_PER_BLOCK};
use tethys_engine::pipeline::{
    BROAD_APRON_CELLS, Request, WorldDirs, WorldSpec, continent_dir, generate,
};
use tethys_engine::report::{self, Check, Statistics};
use tethys_engine::stages::PIPELINE;
use tethys_engine::stages::broad::{Broad, BroadFiles, BroadParams, broad_pass, write_broad};
use tethys_engine::stages::region::{RegionWorld, region_key_of, write_region};
use tethys_engine::stages::tectonics::features::FeatureKind;
use tethys_engine::stages::tectonics::history::{
    CONTINENTAL, CONVERGENT, DIVERGENT, EventKind, RETRO_ARC_CODE, TRANSFORM, WorldHistory,
};
use tethys_engine::stages::tectonics::world_history_with;
use tethys_engine::world;
use tethys_engine::world::cut::{BORDER_BAND_BLOCKS, Crop, band_cells, planned_offset_blocks};
use tethys_render as render;
use tethys_render::view::parse_k;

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
    /// Run the counted checks (coastal step, build top, enclosed-water causes, belts traced to
    /// events, criterion 5, determinism) for SEED at each K and print the event
    /// history; exits non-zero if any check fails.
    Report(ReportArgs),
    /// Render one stage layer as a heat-map PNG plus a JSON sidecar in OUT/.
    Render(RenderArgs),
    /// Write OUT/layers.json describing every stage and layer (from the stage specs).
    Layers(LayersArgs),
    /// Print `<blake3>  <path>` for every file under DIR, sorted by path with '/'
    /// separators, for comparing generated trees across platforms (ENG-08); fails on an
    /// empty tree.
    Manifest(ManifestArgs),
    /// Serve the agent twin on 127.0.0.1 only: JSON for every view and cell, PNG map and
    /// legend images (people use tethys-viewer).
    Serve(ServeArgs),
    /// Run the whole-world plate history for SEED on the wrapped domain, write a coarse
    /// world PNG and print the outline, travel and collision gate statistics.
    WorldTectonics(WorldTectonicsArgs),
    /// Run a landform setup of the plate-free thin sheet outside the world pipeline:
    /// report lines, PNGs and field dumps under --out (no world key, no cache).
    Sheet(sheet::SheetArgs),
    /// Create a finite world and build its regions in the background.
    #[command(subcommand)]
    World(WorldCmd),
    /// Inspect and prune the world cache.
    #[command(subcommand)]
    Cache(CacheCmd),
}

#[derive(Subcommand)]
enum WorldCmd {
    /// Create the world of SEED (world history, cut and broad pass) and write its broad
    /// files under OUT/worlds/SEED/KEY/.
    Generate(WorldGenerateArgs),
    /// Create the world of SEED, then build every region nearest the focus first into
    /// OUT/worlds/SEED/KEY/regions/. Regions already cached are kept, so a killed build
    /// resumes where it stopped; the builder pauses while the disk has less free space
    /// than --min-free-gb.
    Regions(WorldRegionsArgs),
}

#[derive(Subcommand)]
enum CacheCmd {
    /// Remove every cached world but the newest of each seed and print the bytes freed.
    Prune(CacheArgs),
    /// Print each cached world's size and region count, and the total.
    Size(CacheArgs),
}

#[derive(Args)]
struct CacheArgs {
    /// Cache root holding worlds/.
    #[arg(long, default_value = "tethys-cache")]
    out: PathBuf,
}

#[derive(Args)]
struct WorldGenerateArgs {
    /// World seed (decimal u64).
    #[arg(long)]
    seed: u64,
    /// Cache root: the world goes under OUT/worlds/SEED/KEY/.
    #[arg(long, default_value = "tethys-cache")]
    out: PathBuf,
    /// Threads for the row-parallel work (0: all available). Output does not depend on it.
    #[arg(long, default_value_t = 0)]
    threads: usize,
    #[command(flatten)]
    overrides: OverrideArgs,
}

#[derive(Args)]
struct WorldRegionsArgs {
    #[command(flatten)]
    world: WorldGenerateArgs,
    /// Regions built at once. Output does not depend on it.
    #[arg(long, default_value_t = 4)]
    workers: usize,
    /// Focus in playable blocks `X,Z` (default: the world centre); nearest regions
    /// build first.
    #[arg(long, value_parser = parse_focus, allow_hyphen_values = true)]
    focus: Option<(i64, i64)>,
    /// Pause before a region while the cache's disk has less free space than this (GiB).
    #[arg(long, default_value_t = 10)]
    min_free_gb: u64,
    /// Build only this region `X,Z` (repeatable); the others are left unbuilt.
    #[arg(long = "only", value_parser = parse_index)]
    only: Vec<(u32, u32)>,
}

/// A region index `X,Z`.
fn parse_index(s: &str) -> Result<(u32, u32), String> {
    let (x, z) = s
        .split_once(',')
        .ok_or_else(|| format!("expected X,Z, got {s:?}"))?;
    let n = |v: &str| {
        v.trim()
            .parse::<u32>()
            .map_err(|e| format!("bad region index {v:?}: {e}"))
    };
    Ok((n(x)?, n(z)?))
}

fn parse_focus(s: &str) -> Result<(i64, i64), String> {
    let (x, z) = s
        .split_once(',')
        .ok_or_else(|| format!("expected X,Z, got {s:?}"))?;
    let n = |v: &str| {
        v.trim()
            .parse::<i64>()
            .map_err(|e| format!("bad coordinate {v:?}: {e}"))
    };
    Ok((n(x)?, n(z)?))
}

#[derive(Args)]
struct WorldTectonicsArgs {
    /// World seed (decimal u64).
    #[arg(long)]
    seed: u64,
    /// Path of the coarse world PNG (one pixel per 4.8 km cell of the wrapped domain).
    #[arg(long)]
    out: PathBuf,
    /// Threads for the row-parallel work (0: all available). Output does not depend on it.
    #[arg(long, default_value_t = 0)]
    threads: usize,
    /// Optional path of a seafloor age PNG at the same scale: oceanic crust from
    /// white (0 Myr) through orange and red to dark blue (200 Myr and older),
    /// continental crust grey, arc volcanoes red, hotspot volcanoes cyan and
    /// plumes as white crosses.
    #[arg(long)]
    seafloor_out: Option<PathBuf>,
    /// Optional path of a crop PNG: the coarse world map with the chosen playable
    /// window outlined in white and the inner edge of its border band in magenta;
    /// prints the window offset and the continental crust the band drowns.
    #[arg(long)]
    crop_out: Option<PathBuf>,
    /// Optional path of a broad-pass PNG: after the cut, run the broad pass and draw
    /// the playable world at one pixel per broad cell, land tinted by height and
    /// ocean by depth, both hillshaded; prints the broad pass's time.
    #[arg(long)]
    broad_out: Option<PathBuf>,
    /// Optional directory to write the broad pass into: its tiles and its crop and
    /// table sidecars under DIR/worlds/SEED/KEY/ (needs --broad-out).
    #[arg(long, requires = "broad_out")]
    broad_dir: Option<PathBuf>,
    /// Regions to build after the broad pass: `all`, or a block of region indices
    /// `X0,Z0,X1,Z1` (inclusive). Ocean-only regions are skipped; prints each
    /// region's time. With --broad-dir the region files are written under the same
    /// world directory (needs --broad-out).
    #[arg(long, requires = "broad_out", value_parser = parse_regions)]
    regions: Option<RegionSelection>,
    /// Optional path of a PNG of the built regions stitched together, one pixel per
    /// 400 m cell, coloured and hillshaded like the broad image; skipped regions are
    /// drawn from the broad pass (needs a block in --regions).
    #[arg(long, requires = "regions")]
    regions_out: Option<PathBuf>,
    /// Optional path of a PNG of the same area from the broad pass at the same scale
    /// (each broad cell drawn as 2 x 2 pixels at 800 m), for comparison.
    #[arg(long, requires = "regions")]
    regions_broad_out: Option<PathBuf>,
    #[command(flatten)]
    overrides: OverrideArgs,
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
struct ManifestArgs {
    /// Directory to hash.
    #[arg(long)]
    dir: PathBuf,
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
    /// A named set of world settings, laid under --params and --set: any field
    /// they set wins over the preset's. `breathe` is the final 02.6 contact
    /// rule (history.contact=proportional history.overlap=stiff
    /// history.contact_measure=length history.dispersal.budget=0.5).
    #[arg(long, value_name = "NAME")]
    preset: Option<String>,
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
    /// Check a finite world instead: create it twice and build its regions from
    /// the north-west on one worker and from the south-east on --workers, then
    /// compare every file (the world's width comes from --set
    /// world_map.world_width_blocks=N).
    #[arg(long)]
    world: bool,
    /// With --world: workers of the second build.
    #[arg(long, default_value_t = 4, requires = "world")]
    workers: usize,
    /// With --world: build only this region `X,Z` (repeatable).
    #[arg(long = "only", value_parser = parse_index, requires = "world")]
    only: Vec<(u32, u32)>,
    #[command(flatten)]
    overrides: OverrideArgs,
}

#[derive(Args)]
struct ReportArgs {
    /// World seed (decimal u64).
    #[arg(long)]
    seed: u64,
    /// Continent grid cell as X,Z (repeatable), e.g. 0,0 or -1,2.
    #[arg(long = "k", value_parser = parse_k, allow_hyphen_values = true, default_value = "0,0")]
    k: Vec<(i32, i32)>,
    /// Output root; continents go to OUT/SEED/kX_Z/ as with `generate`.
    #[arg(long, default_value = "target/report")]
    out: PathBuf,
    /// Shuffled visit orders for the determinism check (0 skips it).
    #[arg(long, default_value_t = 2)]
    orders: usize,
    /// Report on a finite world instead: create it under OUT/worlds/, build its
    /// regions nearest the centre first, and print the world numbers (land
    /// share, continents, islands by type, hypsometry, seams, the swap
    /// statistic, time, memory and disk), each with the filter it is measured
    /// through. The width comes from --set world_map.world_width_blocks=N.
    #[arg(long, conflicts_with = "k")]
    world: bool,
    /// With --world: regions built at once.
    #[arg(long, default_value_t = 4, requires = "world")]
    workers: usize,
    /// With --world: build only this region `X,Z` (repeatable).
    #[arg(long = "only", value_parser = parse_index, requires = "world")]
    only: Vec<(u32, u32)>,
    /// With --world: pause before a region while the cache's disk has less free
    /// space than this (GiB).
    #[arg(long, default_value_t = 10, requires = "world")]
    min_free_gb: u64,
    /// With --world (diagnostic, phase 02.6): write renders of the continental
    /// crust on the wrapped domain (playable square, planned and
    /// supercontinent centres), the stall onsets and four alternative cuts
    /// into this directory, and print the cuts' numbers. Changes no world.
    #[arg(long, requires = "world")]
    breathe_out: Option<PathBuf>,
    /// With --world (diagnostic, plan 02.7-01): write maps of the playable
    /// square's land by uplift rate class and by erodibility into this
    /// directory (worlds off the legacy history only). Changes no world.
    #[arg(long, requires = "world")]
    uplift_out: Option<PathBuf>,
    /// With --world (diagnostic, plan 02.7-02): run the coarse erosion
    /// preview with the `preview` section's settings, print its numbers and
    /// write its height fields and renders into this directory (worlds off
    /// the legacy history only). Changes no world.
    #[arg(long, requires = "world")]
    preview_out: Option<PathBuf>,
    /// With --preview-out: run the preview four times, what-if switches off,
    /// background on, relict floor on and both on.
    #[arg(long, requires = "preview_out")]
    preview_what_ifs: bool,
    /// With --preview-out (plan 02.7-03, DEC-P25-19): also run the preview
    /// over each of these longer intervals, Myr (comma-separated, e.g.
    /// 30,100), switches off, with the erodibility held at the base run's
    /// and active belts uplifted only over their own active time. With
    /// --preview-what-ifs, also with the background on (DEC-P25-20).
    #[arg(long, value_delimiter = ',', requires = "preview_out")]
    preview_intervals: Vec<f64>,
    /// With --preview-out (plan 02.7-04): first run the preview (switches
    /// off) with each other pin-back (`preview.pin`: `post`, `loop`,
    /// `loop_rebound`), and print each in-loop one beside the post-step.
    #[arg(long, requires = "preview_out")]
    preview_compare_pins: bool,
    /// With --preview-out (plan 02.7-05): also run the preview (switches
    /// off) with the young-collision residual (`uplift_residual`) on the
    /// belts still in contact, and print it beside the off run. Under the
    /// proportional history the residual is on by default (DEC-P25-23), so
    /// the off run's kept rate already carries it.
    #[arg(long, requires = "preview_out")]
    preview_residual: bool,
    /// With --preview-out (plan 02.7-05 checks): also write the off run's
    /// solver surface before the pin-back (`s<seed>_eroded_<run>.f32`, m)
    /// and its drainage area routed as the solver routes
    /// (`s<seed>_area_<run>.f32`, km2), for the drainage overlays.
    #[arg(long, requires = "preview_out")]
    preview_drainage: bool,
    /// With --preview-out (DEC-P25-34, measure only): also run the broad
    /// pass again on this world's history and cut with these extra settings
    /// and print how high its land stands, by setting, beside this world's:
    /// NAME:SECTION.FIELD=VALUE[,SECTION.FIELD=VALUE...], repeatable. A
    /// setting that changes the history or the cut is refused. Changes no
    /// world.
    #[arg(long = "height-variant", value_name = "NAME:SETS", requires = "preview_out", value_parser = crate::land_height::parse_variant)]
    height_variant: Vec<crate::land_height::Variant>,
    /// With --world (diagnostic, plan 02.7-05): print every collision belt's
    /// body (peak, median and width from the history's thickness to the
    /// broad height) and the convergence it absorbed, and write them as
    /// `belts.csv` into this directory. Changes no world.
    #[arg(long, requires = "world")]
    body_out: Option<PathBuf>,
    /// With --world (diagnostic, plan 02.7-07): print the rift audit by rift
    /// age (rift land share, stretching, crust, the floor at each step,
    /// against the land around it and the stretching model) and write it as
    /// `s<seed>_rifts.csv` with the rift age and stretching fields into this
    /// directory. Changes no world.
    #[arg(long, requires = "world")]
    rifts_out: Option<PathBuf>,
    /// With --world (diagnostic, plan 02.8-02): build the block sample regions
    /// (one per setting, then hashed ones, beside any --only; without --only,
    /// instead of every region), and write a hillshade of one 1,024-block
    /// window per setting and `s<seed>_blocks.csv` of the block windows'
    /// numbers into this directory. The block-scale lines are printed
    /// whenever the sample regions are built. Changes no world.
    #[arg(long, requires = "world")]
    blocks_out: Option<PathBuf>,
    /// With --world (plan 02.7-05): keep the uplift rate, erodibility and
    /// fabric and write them as the `uplift_epochs` sidecar (worlds off the
    /// legacy history only), and print the uplift budget. --uplift-out and
    /// --preview-out ask for it too.
    #[arg(long, requires = "world")]
    keep_uplift: bool,
    #[command(flatten)]
    overrides: OverrideArgs,
}

#[derive(Args)]
struct RenderArgs {
    /// World seed (decimal u64).
    #[arg(long)]
    seed: u64,
    /// Continent grid cell as X,Z, e.g. 0,0 or -1,2.
    #[arg(long, value_parser = parse_k, allow_hyphen_values = true, required_unless_present = "world")]
    k: Option<(i32, i32)>,
    /// Stage name (see `tethys layers`).
    #[arg(long, required_unless_present = "world")]
    stage: Option<String>,
    /// Layer name within the stage.
    #[arg(long, required_unless_present = "world")]
    layer: Option<String>,
    /// Render the height of a finite world already in the cache (`tethys world
    /// generate`): the whole world downsampled from the broad pass, one broad
    /// chunk at the broad cell (--tile), or one region at 400 m (--region).
    #[arg(long, conflicts_with_all = ["k", "stage", "layer"])]
    world: bool,
    /// With --world: the broad chunk `X,Z` of 1,024 broad cells a side.
    #[arg(long, value_parser = parse_index, requires = "world", conflicts_with = "region")]
    tile: Option<(u32, u32)>,
    /// With --world: the region `X,Z` (built regions only).
    #[arg(long, value_parser = parse_index, requires = "world")]
    region: Option<(u32, u32)>,
    /// Directory for the PNG and its sidecar.
    #[arg(long)]
    out: PathBuf,
    /// Map-file cache root (same layout as `generate --out`).
    #[arg(long, default_value = "tethys-cache")]
    cache: PathBuf,
    #[command(flatten)]
    overrides: OverrideArgs,
    /// Colour map: elevation, viridis, vik, categorical or cyclic (default chosen from the layer
    /// spec).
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
    /// Skip the NW hillshade (on by default; computed from relief/height, or from the
    /// erosion preview's own heights when rendering that stage).
    #[arg(long)]
    no_hillshade: bool,
}

fn parse_cmap(s: &str) -> Result<render::Cmap, String> {
    render::Cmap::parse(s).ok_or_else(|| {
        format!("expected elevation, viridis, vik, categorical or cyclic, got {s:?}")
    })
}

fn main() -> ExitCode {
    match Cli::parse().cmd {
        Cmd::Generate(args) => run_generate(&args),
        Cmd::CheckDeterminism(args) => run_check_determinism(&args),
        Cmd::Report(args) => run_report(&args),
        Cmd::Layers(args) => match run_layers(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("error: {message}");
                ExitCode::FAILURE
            }
        },
        Cmd::Manifest(args) => match run_manifest(&args) {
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
        Cmd::Sheet(args) => match sheet::run_sheet(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("error: {message}");
                ExitCode::FAILURE
            }
        },
        Cmd::WorldTectonics(args) => match run_world_tectonics(&args) {
            Ok(passed) if passed => ExitCode::SUCCESS,
            Ok(_) => ExitCode::FAILURE,
            Err(message) => {
                eprintln!("error: {message}");
                ExitCode::FAILURE
            }
        },
        Cmd::World(cmd) => {
            let result = match cmd {
                WorldCmd::Generate(args) => run_world_generate(&args).map(|_| true),
                WorldCmd::Regions(args) => run_world_regions(&args),
            };
            match result {
                Ok(true) => ExitCode::SUCCESS,
                Ok(false) => ExitCode::FAILURE,
                Err(message) => {
                    eprintln!("error: {message}");
                    ExitCode::FAILURE
                }
            }
        }
        Cmd::Cache(cmd) => match run_cache(&cmd) {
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
    if let Some(name) = &args.preset {
        overrides.apply_preset(name).map_err(|e| e.to_string())?;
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

/// Sets the engine's row-parallel threads: `threads`, or with 0 the available
/// cores shared among `workers`.
fn set_threads(threads: usize, workers: usize) {
    let threads = match threads {
        0 => {
            std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
                / workers.max(1)
        }
        k => k,
    };
    tethys_engine::par::set_threads(threads.max(1));
}

/// Region build options with `workers` workers that pause below `min_free_gb`
/// GiB free.
fn build_options(workers: usize, min_free_gb: u64) -> world::BuildOptions {
    world::BuildOptions {
        workers,
        min_free_bytes: min_free_gb.saturating_mul(1 << 30),
        ..world::BuildOptions::default()
    }
}

/// Creates the world of `args` and prints its directory, time and region counts.
fn run_world_generate(args: &WorldGenerateArgs) -> Result<world::World, String> {
    set_threads(args.threads, 1);
    let overrides = build_overrides(&args.overrides)?;
    let config = world::WorldConfig::resolve(args.seed, &overrides).map_err(|e| e.to_string())?;
    if let Some(note) = config.spec.geometry.correction() {
        eprintln!("note: {note}");
    }
    let started = std::time::Instant::now();
    let world = world::create_world(&args.out, config).map_err(|e| e.to_string())?;
    println!(
        "world created in {:.1} s: {}",
        started.elapsed().as_secs_f64(),
        world.dirs.root.display()
    );
    Ok(world)
}

/// Creates the world of `args`, then builds its regions, printing each event;
/// returns whether no region failed.
fn run_world_regions(args: &WorldRegionsArgs) -> Result<bool, String> {
    let world = run_world_generate(&args.world)?;
    set_threads(args.world.threads, args.workers);
    let side = world.config.spec.geometry.regions_per_side();
    let centre = world.config.spec.geometry.playable_blocks / 2;
    let control = world::BuildControl::new(args.focus.unwrap_or((centre, centre)));
    let opts = build_options(args.workers, args.min_free_gb);
    let started = std::time::Instant::now();
    let events = |e: &world::BuildEvent| match e {
        world::BuildEvent::Built { index, .. } => println!(
            "region ({}, {}) built at {:.1} s",
            index.0,
            index.1,
            started.elapsed().as_secs_f64()
        ),
        _ => world_report::print_event(e),
    };
    let all = world::WorldRegions::new(&world);
    world::check_in_grid(&args.only, side).map_err(|e| format!("--only: {e}"))?;
    let only = world::OnlyRegions::new(&all, &args.only);
    let jobs: &dyn world::RegionJobs = if args.only.is_empty() { &all } else { &only };
    let summary =
        world::build_regions(jobs, &control, &opts, &events).map_err(|e| e.to_string())?;
    let skipped = if args.only.is_empty() {
        "ocean-only"
    } else {
        "ocean-only or not selected"
    };
    println!(
        "regions: {} ({side} a side): {} built in {:.1} s, {} cached, {} {skipped}, {} failed; \
         swept {} stale temp files",
        side * side,
        summary.built,
        started.elapsed().as_secs_f64(),
        summary.cached,
        summary.skipped,
        summary.failed.len(),
        summary.swept
    );
    Ok(summary.failed.is_empty())
}

fn run_cache(cmd: &CacheCmd) -> Result<(), String> {
    match cmd {
        CacheCmd::Size(args) => {
            let worlds = world::cache_size(&args.out).map_err(|e| e.to_string())?;
            for w in &worlds {
                println!(
                    "seed {} world {}: {} bytes, {} regions",
                    w.seed, w.key16, w.bytes, w.regions
                );
            }
            let total: u64 = worlds.iter().map(|w| w.bytes).sum();
            println!("{} worlds, {total} bytes", worlds.len());
        }
        CacheCmd::Prune(args) => {
            let removed = world::prune_worlds(&args.out).map_err(|e| e.to_string())?;
            for w in &removed {
                println!(
                    "removed seed {} world {}: {} bytes",
                    w.seed, w.key16, w.bytes
                );
            }
            let freed: u64 = removed.iter().map(|w| w.bytes).sum();
            println!("removed {} worlds, freed {freed} bytes", removed.len());
        }
    }
    Ok(())
}

/// Which regions `world-tectonics --regions` builds.
#[derive(Debug, Clone, Copy)]
enum RegionSelection {
    All,
    /// Inclusive block of region indices: (x0, z0, x1, z1).
    Block(u32, u32, u32, u32),
}

fn parse_regions(s: &str) -> Result<RegionSelection, String> {
    if s == "all" {
        return Ok(RegionSelection::All);
    }
    let v: Vec<u32> = s
        .split(',')
        .map(|p| p.trim().parse::<u32>())
        .collect::<Result<_, _>>()
        .map_err(|e| format!("expected `all` or X0,Z0,X1,Z1: {e}"))?;
    match v[..] {
        [x0, z0, x1, z1] if x0 <= x1 && z0 <= z1 => Ok(RegionSelection::Block(x0, z0, x1, z1)),
        _ => Err("expected `all` or X0,Z0,X1,Z1 with X0 <= X1 and Z0 <= Z1".to_owned()),
    }
}

/// Runs the world history, writes its PNG and prints the gate statistics; returns
/// whether the gate passed.
fn run_world_tectonics(args: &WorldTectonicsArgs) -> Result<bool, String> {
    let overrides = build_overrides(&args.overrides)?;
    let config = world::WorldConfig::resolve(args.seed, &overrides).map_err(|e| e.to_string())?;
    if let Some(note) = config.spec.geometry.correction() {
        eprintln!("note: {note}");
    }
    let (spec, tectonics, physical, broad_params) = (
        config.spec.clone(),
        config.tectonics.clone(),
        config.physical.clone(),
        config.broad.clone(),
    );
    set_threads(args.threads, 1);
    let started = std::time::Instant::now();
    let h = world_history_with(&spec, &tectonics, &physical, &config.history)
        .map_err(|e| e.to_string())?;
    let elapsed = started.elapsed();
    let gate = report::world_gate(&h);
    write_png(&args.out, &world_image(&h))?;
    if let Some(path) = &args.seafloor_out {
        write_png(path, &seafloor_image(&h))?;
    }
    if let Some(path) = &args.crop_out {
        let crop = world::crop_of(&h, &config);
        write_png(
            path,
            &crop_image(&h, &crop, spec.geometry.coarse_cells() as usize),
        )?;
        let planned = planned_offset_blocks(spec.salt, &spec.geometry);
        println!(
            "crop offset ({}, {}) blocks (planned ({}, {})), band continental {:.0} km2 of \
             {:.0} km2 playable (share {:.4}), playable continental share {:.3}, edge to land \
             {:.1} km",
            crop.offset_blocks.0,
            crop.offset_blocks.1,
            planned.0,
            planned.1,
            crop.band_continental_km2,
            crop.playable_continental_km2,
            crop.submerged_share(),
            crop.playable_continental_km2 / (spec.geometry.playable_blocks as f64 * 0.025).powi(2),
            crop.edge_to_land_km
        );
    }
    println!(
        "seed {} playable {} blocks, domain {} cells, {} steps ({} dispersing), {:.0} Myr",
        args.seed, spec.geometry.playable_blocks, h.n, h.steps, h.dispersal_steps, h.t_end_myr
    );
    println!("world tectonics {:.1} s", elapsed.as_secs_f64());
    println!(
        "land share {:.3}, landmasses {}, self-touching {}",
        gate.land_share, gate.landmasses, gate.self_touching
    );
    for (i, c) in gate.continents.iter().enumerate() {
        println!(
            "continent {i}: {:.0} km2, compactness {:.3}, transition {:.2} cells",
            c.area_km2, c.compactness, c.transition_cells
        );
    }
    println!(
        "median transition {:.2} cells (<= {}), compactness max {:.3} (<= {}) median {:.3} (<= {})",
        gate.median_transition_cells,
        report::GATE_TRANSITION_CELLS,
        gate.max_compactness,
        report::GATE_COMPACTNESS_MAX,
        gate.median_compactness,
        report::GATE_COMPACTNESS_MEDIAN
    );
    println!(
        "fastest travel {:.2} widths (continental {:.2}; >= {}), collisions {} (>= 1), compression {:.3}",
        gate.fastest_travel_widths,
        gate.fastest_continental_travel_widths,
        report::GATE_TRAVEL_WIDTHS,
        gate.collisions,
        h.compression
    );
    let travel: Vec<String> = h
        .plate_travel
        .iter()
        .zip(&h.plate_continental)
        .map(|(d, &c)| format!("{d:.2}{}", if c { "c" } else { "" }))
        .collect();
    println!("travel by plate (c: continental): {}", travel.join(" "));
    let cell_km2 = (h.cell_m / 1000.0) * (h.cell_m / 1000.0);
    let km2 = |inside: &dyn Fn(usize) -> bool| {
        (0..h.n * h.n).filter(|&c| inside(c)).count() as f64 * cell_km2
    };
    let rifted: Vec<String> = h
        .rifted
        .iter()
        .map(|&rank| {
            let area = km2(&|c| h.plate_id[c] == rank && h.crust_type[c] == CONTINENTAL);
            format!("plate {rank} {area:.0} km2")
        })
        .collect();
    println!(
        "events {}, rifted microcontinents: {}",
        h.events.len(),
        if rifted.is_empty() {
            "none".to_owned()
        } else {
            rifted.join(", ")
        }
    );
    let settings: Vec<String> = [
        EventKind::Collision,
        EventKind::Subduction,
        EventKind::Rift,
        EventKind::Transform,
        EventKind::Accretion,
    ]
    .iter()
    .map(|kind| (kind.as_str(), kind.code()))
    .chain([("retro-arc", RETRO_ARC_CODE)])
    .map(|(name, code)| format!("{name} {:.0}", km2(&|c| h.orogeny_type[c] == code)))
    .collect();
    println!("km2 by last setting: {}", settings.join(", "));
    let is_relict = |id: u16| {
        id != 0
            && h.events
                .get(usize::from(id) - 1)
                .is_some_and(|e| e.t_start_myr < 0.0)
    };
    let seeded = h.relict_seeded_km2;
    let carried = km2(&|c| h.crust_type[c] == CONTINENTAL && is_relict(h.event_id[c]));
    println!(
        "relict belts: {} seeded on {seeded:.0} km2 of continental crust; {carried:.0} km2 still carry them (share {:.3})",
        h.events.iter().filter(|e| e.t_start_myr < 0.0).count(),
        if seeded > 0.0 { carried / seeded } else { 0.0 },
    );
    let mut floor: Vec<f64> = (0..h.n * h.n)
        .filter(|&c| h.crust_type[c] != CONTINENTAL)
        .map(|c| h.age[c])
        .collect();
    floor.sort_by(f64::total_cmp);
    if !floor.is_empty() {
        let under = |myr: f64| floor.partition_point(|&a| a < myr) as f64 / floor.len() as f64;
        println!(
            "seafloor age: median {:.0} Myr, share under 50 Myr {:.3}, under 200 Myr {:.3}",
            floor[floor.len() / 2],
            under(50.0),
            under(200.0)
        );
    }
    let count = |kind: FeatureKind| h.features.iter().filter(|f| f.kind == kind).count();
    println!(
        "volcanoes: {} arc, {} hotspot from {} plumes",
        count(FeatureKind::Arc),
        count(FeatureKind::Hotspot),
        h.plumes.len()
    );
    if let Some(path) = &args.broad_out {
        let crop = world::crop_of(&h, &config);
        let started = std::time::Instant::now();
        let broad = broad_pass(&spec, &h, &crop, &broad_params).map_err(|e| e.to_string())?;
        let seconds = started.elapsed().as_secs_f64();
        write_png(path, &broad_image(&broad, &spec))?;
        let land =
            broad.height.iter().filter(|&&v| v >= 0.0).count() as f64 / broad.height.len() as f64;
        println!(
            "broad pass {seconds:.1} s: {} cells a side at {} m, land share of the broad grid \
             {land:.3}, {} band slots, {} belts",
            broad.spec.cells,
            broad.spec.cell_blocks * 25,
            broad.band_widths_m.len(),
            broad.oldest_widths_m.len()
        );
        let key = config.key();
        let written = match &args.broad_dir {
            Some(dir) => {
                let dirs = WorldDirs::new(dir, spec.seed, &key);
                let files = write_broad(&dirs, &key, &spec, &crop, &broad, &broad_params)
                    .map_err(|e| e.to_string())?;
                println!(
                    "broad files: {} tiles and {} sidecars under {}",
                    files.tiles.len(),
                    files.sidecars.len(),
                    dirs.root.display()
                );
                Some((dirs, files))
            }
            None => None,
        };
        let regions = RegionWorld::new(&spec, &h, &crop, &broad, &broad_params);
        let side = spec.geometry.regions_per_side();
        let ocean = (0..side * side)
            .filter(|&i| regions.ocean_only((i % side, i / side)))
            .count();
        println!(
            "regions: {} ({side} a side), ocean-only {ocean} (share {:.3})",
            side * side,
            ocean as f64 / f64::from(side * side)
        );
        if let Some(selection) = args.regions {
            build_regions(
                args,
                selection,
                &spec,
                &regions,
                &broad,
                &broad_params,
                written.as_ref().map(|(d, f)| (&key, d, f)),
            )?;
        }
    }
    let passed = gate.passes() && gate.self_touching == 0;
    println!("gate {}", if passed { "PASS" } else { "FAIL" });
    Ok(passed)
}

/// Builds the `selection` of regions of `spec` (row-major, ocean-only ones
/// skipped), printing each one's time; writes them when `written` holds the
/// world key, directories and broad files; draws `--regions-out` and
/// `--regions-broad-out` for a block.
fn build_regions(
    args: &WorldTectonicsArgs,
    selection: RegionSelection,
    spec: &WorldSpec,
    regions: &RegionWorld,
    broad: &Broad,
    p: &BroadParams,
    written: Option<(&[u8; 32], &WorldDirs, &BroadFiles)>,
) -> Result<(), String> {
    let side = spec.geometry.regions_per_side();
    let (x0, z0, x1, z1) = match selection {
        RegionSelection::All => (0, 0, side - 1, side - 1),
        RegionSelection::Block(x0, z0, x1, z1) => (x0, z0, x1, z1),
    };
    if x1 >= side || z1 >= side {
        return Err(format!("region indices run 0..{side} on each axis"));
    }
    let core = REGION_CORE_CELLS as usize;
    let (bw, bh) = ((x1 - x0 + 1) as usize, (z1 - z0 + 1) as usize);
    let stitch = args.regions_out.is_some();
    let mut mosaic = if stitch {
        vec![f32::NAN; bw * core * bh * core]
    } else {
        Vec::new()
    };
    let mut times = Vec::new();
    for z in z0..=z1 {
        for x in x0..=x1 {
            if regions.ocean_only((x, z)) {
                println!("region ({x}, {z}) ocean-only, skipped");
                continue;
            }
            let started = std::time::Instant::now();
            let layers = regions.region((x, z));
            let seconds = started.elapsed().as_secs_f64();
            times.push(seconds);
            println!("region ({x}, {z}) {seconds:.2} s");
            if let Some((world_key, dirs, files)) = written {
                let key = region_key_of(world_key, spec, files, (x, z));
                write_region(dirs, &key, spec, (x, z), &layers, p).map_err(|e| e.to_string())?;
            }
            if stitch {
                let (ox, oz) = ((x - x0) as usize * core, (z - z0) as usize * core);
                for r in 0..core {
                    let row = (oz + r) * bw * core + ox;
                    mosaic[row..row + core]
                        .copy_from_slice(&layers.height[r * core..(r + 1) * core]);
                }
            }
        }
    }
    if !times.is_empty() {
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        let max = times.iter().copied().fold(0.0, f64::max);
        println!(
            "built {} regions: mean {mean:.2} s, max {max:.2} s",
            times.len()
        );
    }
    if let Some(dirs) = written.map(|w| w.1) {
        println!("region files under {}", dirs.regions.display());
    }
    // The broad height under the block, each broad cell as 2 x 2 detail cells.
    let cells = broad.spec.cells as usize;
    let apron = BROAD_APRON_CELLS as usize;
    let per = (broad.spec.cell_blocks / DETAIL_CELL_BLOCKS) as usize;
    let (w, h) = (bw * core, bh * core);
    let broad_under: Vec<f32> = (0..w * h)
        .map(|i| {
            let (dx, dz) = (x0 as usize * core + i % w, z0 as usize * core + i / w);
            broad.height[(apron + dz / per) * cells + apron + dx / per]
        })
        .collect();
    let mpc = DETAIL_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK;
    if let Some(path) = &args.regions_out {
        for (v, b) in mosaic.iter_mut().zip(&broad_under) {
            if v.is_nan() {
                *v = *b;
            }
        }
        write_png(path, &shaded_image(&mosaic, w, h, mpc, (0, 0, w, h)))?;
    }
    if let Some(path) = &args.regions_broad_out {
        // Shade at the broad cell so the slopes read as the broad pass's.
        let mut shaded = shaded_image(
            &broad.height,
            cells,
            cells,
            broad.spec.cell_blocks as f64 * WORLD_METRES_PER_BLOCK,
            (
                apron + x0 as usize * core / per,
                apron + z0 as usize * core / per,
                w / per,
                h / per,
            ),
        );
        shaded = scale_image(&shaded, per);
        write_png(path, &shaded)?;
    }
    Ok(())
}

/// Encodes `image` as a PNG and writes it to `path`.
fn write_png(path: &Path, image: &render::Rgba) -> Result<(), String> {
    let png = render::encode_png(image).map_err(|e| e.to_string())?;
    std::fs::write(path, png).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// `image` with every pixel drawn as `k` x `k` pixels.
fn scale_image(image: &render::Rgba, k: usize) -> render::Rgba {
    let (w, h) = (image.width as usize, image.height as usize);
    let mut pixels = Vec::with_capacity(w * h * k * k * 4);
    for z in 0..h * k {
        for x in 0..w * k {
            let i = ((z / k) * w + x / k) * 4;
            pixels.extend_from_slice(&image.pixels[i..i + 4]);
        }
    }
    render::Rgba {
        width: (w * k) as u32,
        height: (h * k) as u32,
        pixels,
    }
}

/// The playable part of the broad pass (the apron cropped away), one pixel per
/// broad cell, coloured and hillshaded by `shaded_image`.
fn broad_image(broad: &Broad, spec: &WorldSpec) -> render::Rgba {
    let cells = broad.spec.cells as usize;
    let apron = BROAD_APRON_CELLS as usize;
    let side = spec.geometry.broad_cells() as usize;
    let mpc = broad.spec.cell_blocks as f64 * WORLD_METRES_PER_BLOCK;
    shaded_image(&broad.height, cells, cells, mpc, (apron, apron, side, side))
}

/// The `rect` (x, z, width, height in cells) of a `w` x `h` height field of
/// `mpc`-metre cells, one pixel per cell: land tinted from green through tan to
/// white with height, ocean from pale cyan on the shelf to dark blue in the
/// abyss, both hillshaded (the whole field is shaded, so the rect's edge cells
/// see their neighbours).
fn shaded_image(
    height: &[f32],
    w: usize,
    h: usize,
    mpc: f64,
    (rx, rz, rw, rh): (usize, usize, usize, usize),
) -> render::Rgba {
    let shade = render::hillshade(height, w as u32, h as u32, mpc);
    const LAND: [(f64, [f64; 3]); 5] = [
        (0.0, [70.0, 130.0, 70.0]),
        (500.0, [150.0, 170.0, 90.0]),
        (1500.0, [180.0, 150.0, 100.0]),
        (3000.0, [150.0, 120.0, 100.0]),
        (5000.0, [250.0, 250.0, 250.0]),
    ];
    const SEA: [(f64, [f64; 3]); 4] = [
        (0.0, [150.0, 210.0, 220.0]),
        (200.0, [90.0, 170.0, 200.0]),
        (3000.0, [30.0, 80.0, 160.0]),
        (6000.0, [10.0, 25.0, 80.0]),
    ];
    let mut pixels = Vec::with_capacity(rw * rh * 4);
    for z in rz..rz + rh {
        for x in rx..rx + rw {
            let i = z * w + x;
            let v = f64::from(height[i]);
            let (rgb, light) = if v >= 0.0 {
                (ramp(&LAND, v), f64::from(shade[i]))
            } else {
                (ramp(&SEA, -v), 0.6 + 0.4 * f64::from(shade[i]))
            };
            for c in rgb {
                pixels.push((c * light).round().clamp(0.0, 255.0) as u8);
            }
            pixels.push(255);
        }
    }
    render::Rgba {
        width: rw as u32,
        height: rh as u32,
        pixels,
    }
}

/// The colour at `v` on the piecewise-linear ramp `stops` (ascending keys),
/// held at the end colours outside them.
fn ramp(stops: &[(f64, [f64; 3])], v: f64) -> [f64; 3] {
    let k = stops.iter().rposition(|s| s.0 <= v).unwrap_or(0);
    if k + 1 == stops.len() {
        return stops[k].1;
    }
    let (a, b) = (stops[k], stops[k + 1]);
    let f = ((v - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    [0, 1, 2].map(|c| a.1[c] + f * (b.1[c] - a.1[c]))
}

/// The coarse world map: ocean blue, deeper with age; continental crust from
/// green to brown with thickness, blended across the coast by the continental
/// fraction; active plate boundaries over the ocean in red (convergent), yellow
/// (divergent) and white (transform).
fn world_image(h: &WorldHistory) -> render::Rgba {
    let n = h.n;
    let mut pixels = Vec::with_capacity(n * n * 4);
    for c in 0..n * n {
        let age = (h.age[c] / 200.0).clamp(0.0, 1.0);
        let ocean = [30.0 - 20.0 * age, 90.0 - 50.0 * age, 170.0 - 60.0 * age];
        let thick = ((h.thickness[c] - 30_000.0) / 30_000.0).clamp(0.0, 1.0);
        let land = [
            110.0 + 60.0 * thick,
            150.0 - 40.0 * thick,
            80.0 - 20.0 * thick,
        ];
        let f = h.continental_fraction[c];
        let mut rgb = [0u8; 3];
        for k in 0..3 {
            rgb[k] = (ocean[k] + f * (land[k] - ocean[k])).round() as u8;
        }
        if h.crust_type[c] != CONTINENTAL {
            rgb = match h.boundary_type[c] {
                CONVERGENT => [220, 40, 40],
                DIVERGENT => [240, 220, 60],
                TRANSFORM => [230, 230, 230],
                _ => rgb,
            };
        }
        pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    render::Rgba {
        width: n as u32,
        height: n as u32,
        pixels,
    }
}

/// The coarse world map with the playable window of `crop` (`m` coarse cells a
/// side) outlined in white and the inner edge of its border band in magenta,
/// both wrapped across the domain seam.
fn crop_image(h: &WorldHistory, crop: &Crop, m: usize) -> render::Rgba {
    let mut image = world_image(h);
    let n = h.n;
    let cell = tethys_engine::params::COARSE_CELL_BLOCKS;
    let (ox, oz) = (
        (crop.offset_blocks.0 / cell) as usize,
        (crop.offset_blocks.1 / cell) as usize,
    );
    let band = band_cells(BORDER_BAND_BLOCKS, cell);
    let mut ring = |inset: usize, rgb: [u8; 3]| {
        let (lo, hi) = (inset, m - 1 - inset);
        for k in lo..=hi {
            for (lx, lz) in [(k, lo), (k, hi), (lo, k), (hi, k)] {
                let c = ((oz + lz) % n) * n + (ox + lx) % n;
                image.pixels[4 * c..4 * c + 3].copy_from_slice(&rgb);
            }
        }
    };
    ring(0, [255, 255, 255]);
    ring(band, [255, 0, 255]);
    image
}

/// The seafloor age map: oceanic crust from white at 0 Myr through orange
/// (25 Myr) and red (60 Myr) to dark blue at 200 Myr and older; continental
/// crust grey; volcanoes and plumes marked over it.
fn seafloor_image(h: &WorldHistory) -> render::Rgba {
    const STOPS: [(f64, [f64; 3]); 5] = [
        (0.0, [255.0, 255.0, 240.0]),
        (25.0, [250.0, 160.0, 40.0]),
        (60.0, [200.0, 40.0, 40.0]),
        (120.0, [70.0, 30.0, 120.0]),
        (200.0, [10.0, 20.0, 70.0]),
    ];
    let n = h.n;
    let mut pixels = Vec::with_capacity(n * n * 4);
    for c in 0..n * n {
        let rgb = if h.crust_type[c] == CONTINENTAL {
            [128.0, 128.0, 128.0]
        } else {
            ramp(&STOPS, h.age[c].clamp(0.0, 200.0))
        };
        pixels.extend_from_slice(&[
            rgb[0].round() as u8,
            rgb[1].round() as u8,
            rgb[2].round() as u8,
            255,
        ]);
    }
    // Volcanoes over the floor: arc volcanoes red, hotspot volcanoes cyan,
    // plumes as white crosses.
    let mut put = |x: f64, z: f64, rgb: [u8; 3]| {
        let (i, j) = ((x as usize).min(n - 1), (z as usize).min(n - 1));
        let k = 4 * (j * n + i);
        pixels[k..k + 3].copy_from_slice(&rgb);
    };
    for f in &h.features {
        let rgb = match f.kind {
            FeatureKind::Arc => [255, 0, 0],
            FeatureKind::Hotspot => [0, 255, 255],
        };
        put(f.at.0, f.at.1, rgb);
    }
    let w = n as f64;
    for plume in &h.plumes {
        let (x, z) = plume.at;
        for d in -3..=3 {
            let d = f64::from(d);
            put((x + d).rem_euclid(w), z, [255, 255, 255]);
            put(x, (z + d).rem_euclid(w), [255, 255, 255]);
        }
    }
    render::Rgba {
        width: n as u32,
        height: n as u32,
        pixels,
    }
}

fn run_layers(args: &LayersArgs) -> Result<(), String> {
    let mut json =
        serde_json::to_vec_pretty(&render::catalogue::layers_json()).map_err(|e| e.to_string())?;
    json.push(b'\n');
    std::fs::create_dir_all(&args.out)
        .map_err(|e| format!("cannot create {}: {e}", args.out.display()))?;
    let path = args.out.join("layers.json");
    std::fs::write(&path, &json).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!("{}", path.display());
    Ok(())
}

fn run_manifest(args: &ManifestArgs) -> Result<(), String> {
    let hashes =
        hash_tree(&args.dir).map_err(|e| format!("cannot hash {}: {e}", args.dir.display()))?;
    if hashes.is_empty() {
        return Err(format!("no files under {}", args.dir.display()));
    }
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for (path, hash) in &hashes {
        writeln!(out, "{}  {path}", hex(hash))
            .map_err(|e| format!("cannot write manifest: {e}"))?;
    }
    out.flush()
        .map_err(|e| format!("cannot write manifest: {e}"))
}

fn run_render(args: &RenderArgs) -> Result<(), String> {
    if args.world {
        return run_render_world(args);
    }
    let (Some(k), Some(stage), Some(layer)) = (args.k, &args.stage, &args.layer) else {
        return Err("--k, --stage and --layer are required without --world".to_owned());
    };
    // Names are validated against PIPELINE before anything is generated or written,
    // and the file names below use only integers and those validated names (T-01-12).
    let (stage, spec) = render::find_layer(stage, layer).map_err(|e| e.to_string())?;
    let overrides = build_overrides(&args.overrides)?;
    let hillshade = !args.no_hillshade;
    // The hillshade source may be a different stage (relief/height for stages before
    // the erosion preview), so generate through whichever of the two comes later in
    // PIPELINE (Pitfall 8). Both names come from PIPELINE, so neither position is None.
    let through = if hillshade {
        let position = |name: &str| PIPELINE.iter().position(|s| s.name() == name);
        let source = render::hillshade_source(stage.name()).0;
        if position(source) > position(stage.name()) {
            source
        } else {
            stage.name()
        }
    } else {
        stage.name()
    };
    let req = Request {
        seed: args.seed,
        k,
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
        Some(
            render::hillshade_for(&run, stage.name(), header.width, header.height)
                .map_err(|e| e.to_string())?,
        )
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
        k.0,
        k.1,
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

/// `render --world`: the height of a cached world as a hillshaded PNG in OUT,
/// coloured on the whole world's range.
fn run_render_world(args: &RenderArgs) -> Result<(), String> {
    use render::world::{
        WorldFiles, chunk_tile, crop_apron, overview, region_image, resolve_world,
    };
    let overrides = build_overrides(&args.overrides)?;
    let config = world::WorldConfig::resolve(args.seed, &overrides).map_err(|e| e.to_string())?;
    let files = WorldFiles::open(&args.cache, &config.spec, config.key())
        .map_err(|e| e.to_string())?
        .ok_or_else(|| {
            format!(
                "world of seed {} is not in {}: run `tethys world generate` with the same \
                 settings first",
                args.seed,
                args.cache.display()
            )
        })?;
    let layout = files.layout();
    let broad = files.load_broad_heights().map_err(|e| e.to_string())?;
    let opts = render::RenderOpts {
        cmap: args.cmap,
        range: args.min.zip(args.max),
        log: args.log,
        hillshade: !args.no_hillshade,
    };
    let resolved = resolve_world(&layout, &broad, &opts).map_err(|e| e.to_string())?;
    let (img, name) = match (args.tile, args.region) {
        (Some(c), _) => {
            let side = layout.chunks_per_side(u32::MAX);
            if c.0 >= side || c.1 >= side {
                return Err(format!("--tile must be below {side},{side}"));
            }
            (
                crop_apron(&chunk_tile(&layout, &broad, c, u32::MAX, &resolved)),
                format!("s{}_world_broad_t{}_{}.png", args.seed, c.0, c.1),
            )
        }
        (None, Some(index)) => {
            let side = layout.regions_per_side;
            if index.0 >= side || index.1 >= side {
                return Err(format!("--region must be below {side},{side}"));
            }
            let img = region_image(&files, &layout, &broad, index, &resolved)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| {
                    format!(
                        "region {},{} is not built (or is ocean-only)",
                        index.0, index.1
                    )
                })?;
            (
                img,
                format!("s{}_world_r{}_{}.png", args.seed, index.0, index.1),
            )
        }
        (None, None) => (
            overview(&layout, &broad, u32::MAX, &resolved),
            format!("s{}_world_broad.png", args.seed),
        ),
    };
    let png = render::encode_png(&img).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&args.out)
        .map_err(|e| format!("cannot create {}: {e}", args.out.display()))?;
    let path = args.out.join(name);
    std::fs::write(&path, &png).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!("{}", path.display());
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
    if args.world {
        return world_report::check_world(
            args.seed,
            &args.out,
            args.workers,
            &args.only,
            &args.overrides,
        );
    }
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

fn print_check(check: &Check) {
    let verdict = if check.passed { "PASS" } else { "FAIL" };
    println!("{verdict} {}: {}", check.name, check.detail);
}

/// The terrain statistics as `stat NAME: ...` lines.
fn print_stats(stats: &Statistics) {
    let column = ColumnSettings::default();
    println!(
        "stat tallest_peak: {:.0} m above sea level at ({}, {}), surface y {} at {} m/block \
         (sea level y {})",
        stats.peak_m,
        stats.peak_cell.0,
        stats.peak_cell.1,
        stats.peak_y,
        column.vertical_m_per_block,
        column.sea_level_y
    );
    println!(
        "stat retro_arc_belts: {} cells, {:.0} km2",
        stats.retro_arc_cells, stats.retro_arc_km2
    );
    println!(
        "stat mean_slope: active orogenic land {:.4} m/m over {} cells, older than {:.0} Myr \
         {:.4} m/m over {} cells",
        stats.young_slope.mean,
        stats.young_slope.cells,
        report::OLD_BELT_MYR,
        stats.old_slope.mean,
        stats.old_slope.cells
    );
    println!(
        "stat peak_orogeny: orogeny code {} at the tallest peak",
        stats.peak_orogeny
    );
    let s = &stats.slope_classes;
    for (name, class, filter) in [
        (
            "foothill",
            s.foothill,
            format!("below {:.0} m", report::FOOTHILL_MAX_M),
        ),
        (
            "flank",
            s.flank,
            format!(
                "from {:.0} m, more than {:.0} m below the highest height within {:.0} m",
                report::FOOTHILL_MAX_M,
                report::CREST_DROP_M,
                report::CREST_RADIUS_M
            ),
        ),
        (
            "crest",
            s.crest,
            format!(
                "from {:.0} m, within {:.0} m of the highest height within {:.0} m",
                report::FOOTHILL_MAX_M,
                report::CREST_DROP_M,
                report::CREST_RADIUS_M
            ),
        ),
    ] {
        println!(
            "stat slope_{name}: median {:.1} deg physical, {:.1} deg in blocks (x{:.2}) over {} \
             cells; young orogenic land (orogeny or deformation age 0, four land neighbours) \
             {filter} above sea level, Euclidean radius",
            class.median_deg, class.median_block_deg, s.exaggeration, class.cells
        );
    }
    for (level, width) in report::BELT_WIDTH_LEVELS_M.iter().zip(&stats.belt_widths) {
        println!(
            "stat young_belt_width_{:.0}m: median {:.1} km, widest {:.1} km at ({}, {}) ({} \
             medial of {} cells); young orogenic land at least {level:.0} m above sea level; width twice the \
             Euclidean distance to its edge less one cell at the medial cells, median over all \
             cells by their nearest medial cell",
            level,
            width.median_m / 1000.0,
            width.max_m / 1000.0,
            width.widest_cell.0,
            width.widest_cell.1,
            width.medial_cells,
            width.cells
        );
    }
    let r = &stats.regimes;
    let all = r.cells.iter().sum::<usize>().max(1) as f64;
    println!(
        "stat regime_share: shortening {:.2}, neutral {:.2}, extending {:.2} of {} active trench \
         cells ({:.1} km cells, a proxy for margin length) in the coarse plate history",
        r.cells[0] as f64 / all,
        r.cells[1] as f64 / all,
        r.cells[2] as f64 / all,
        r.cells.iter().sum::<usize>(),
        r.cell_m / 1000.0
    );
    println!(
        "stat back_arc: {:.0} km2, {:.0} km2 below sea level; continental rift cells (orogeny \
         code 3) whose nearest subduction front is extending",
        stats.back_arc.km2, stats.back_arc.below_sea_km2
    );
    println!(
        "stat foreland: {:.0} km2, {:.0} km2 below sea level, median width {:.1} km, widest \
         {:.1} km at ({}, {}); continental cells whose flexural correction is below -{:.0} m, Euclidean width",
        stats.foreland.km2,
        stats.foreland.below_sea_km2,
        stats.foreland_width.median_m / 1000.0,
        stats.foreland_width.max_m / 1000.0,
        stats.foreland_width.widest_cell.0,
        stats.foreland_width.widest_cell.1,
        tethys_engine::stages::crust::FORELAND_MIN_M
    );
    let wd = &stats.wedges;
    println!(
        "stat wedge_vs_shortening: {} shortening trench cells ({} with a wedge), mean wedge width \
         {:.1} km below the median shortening {:.0} km, {:.1} km above; width to the farthest \
         active wedge cell with crust {:.0} m above normal, Euclidean from the arc-side edge",
        wd.segments,
        wd.with_wedge,
        wd.low_width_km,
        wd.median_shortening_km,
        wd.high_width_km,
        report::WEDGE_EXCESS_M
    );
    let fb = &stats.fold_band;
    println!(
        "stat collision_fold_band: {} transects, crest spacing median {:.1} km (p10 {:.1}, p90 \
         {:.1}) over {} spacings, crest-to-trough fold relief p10 {:.0} m, median {:.0} m, p90 \
         {:.0} m, max {:.0} m over {} crests; young collision cells (orogeny code 1, orogeny \
         age below {:.0} Myr) in the outer fold band (belt position at least \
         uplift.collision_fold_core), every {}th cell starting a transect normal to the fold \
         strike across a run of at least {:.0} km of band; profile is the fold term of height \
         (fold amplitude x age factor x uplift/fold_relief), crests are maxima at least {:.2} of \
         the fold amplitude high and highest within {:.1} km, relief is a crest above the mean \
         of the lowest points to its neighbouring crests or the run end",
        fb.transects,
        fb.spacing_m.p50 / 1000.0,
        fb.spacing_m.p10 / 1000.0,
        fb.spacing_m.p90 / 1000.0,
        fb.spacing_m.count,
        fb.relief_m.p10,
        fb.relief_m.p50,
        fb.relief_m.p90,
        fb.relief_m.max,
        fb.relief_m.count,
        report::FOLD_BAND_MAX_AGE_MYR,
        report::FOLD_BAND_STRIDE,
        report::FOLD_BAND_RUN_M / 1000.0,
        report::FOLD_CREST_FLOOR_FRAC,
        report::FOLD_CREST_REACH_M / 1000.0
    );
    let bj = &stats.boundary_jump.added_m;
    println!(
        "stat type_boundary_jump: added jump median {:.1} m, 99th percentile {:.1} m, largest \
         {:.1} m over {} pairs; 4-adjacent land pairs with a cell bordering land of the other \
         kind (orogenic code 1, 2, 5 or 6 against any other), jump in the age-smoothed surface \
         (fold and noise terms off) less the jump in crust elevation",
        bj.p50, bj.p99, bj.max, bj.count
    );
    let si = &stats.interiors;
    println!(
        "stat shortening_interior: crust p10 {:.1} km, median {:.1} km, p90 {:.1} km; surface \
         median {:.2} km, p90 {:.2} km above sea level, over {} cells; continental cells with \
         wedge position above 0 and at most {:.1}, nearest subduction front shortening, orogeny \
         code 2, 5 or 6 at orogeny or deformation age 0, accumulated shortening at least {:.0} km, \
         at least tectonics.margin_taper_m plus the 2.5-cell upsampling reach from oceanic crust \
         or crust thinner than normal (Euclidean)",
        si.thickness_m.p10 / 1000.0,
        si.thickness_m.p50 / 1000.0,
        si.thickness_m.p90 / 1000.0,
        si.surface_m.p50 / 1000.0,
        si.surface_m.p90 / 1000.0,
        si.thickness_m.count,
        report::INTERIOR_WEDGE_MAX,
        report::SUSTAINED_SHORTENING_KM
    );
}

fn run_report(args: &ReportArgs) -> ExitCode {
    if args.world {
        return world_report::run(args);
    }
    let determinism_orders = match args.orders {
        0 => None,
        1 => {
            eprintln!("error: --orders must be 0 or at least 2");
            return ExitCode::FAILURE;
        }
        n => Some(n),
    };
    let overrides = match build_overrides(&args.overrides) {
        Ok(overrides) => overrides,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::FAILURE;
        }
    };
    let report = match report::report(
        args.seed,
        &args.k,
        &overrides,
        &args.out,
        determinism_orders,
    ) {
        Ok(report) => report,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    for continent in &report.continents {
        println!("k={},{}", continent.k.0, continent.k.1);
        for check in &continent.checks {
            print_check(check);
        }
        print_stats(&continent.stats);
        println!("event id kind plates start_myr end_myr peak_mm_yr");
        for e in &continent.events {
            println!(
                "event {} {} {}-{} {:.1} {:.1} {:.1}",
                e.id,
                e.kind.as_str(),
                e.plates.0,
                e.plates.1,
                e.t_start_myr,
                e.t_end_myr,
                e.peak_rate_mm_yr
            );
        }
    }
    match &report.determinism {
        Some(check) => print_check(check),
        None => println!("SKIP determinism: --orders 0"),
    }
    let failed = report.failures().count();
    println!("checks failed: {failed}");
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
