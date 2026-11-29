//! `tethys-viewer`: the native desktop viewer (D-01). It shows what the shared render
//! core draws; generation and rendering run on background threads (D-08).
//!
//! By default it opens one finite world and flies over it at every level of detail.
//! `--tile` (or giving `--k`) opens the per-tile continent view instead, a developer
//! mode.

mod app;
mod inspector;
mod legend;
mod params;
mod section;
mod terrain;
mod view;
mod worker;
mod world;
mod world_app;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use eframe::egui;
use tethys_render::view::parse_k;

#[derive(Parser)]
#[command(name = "tethys-viewer", version, about = "Tethys native viewer")]
struct Args {
    /// Inspect the float32 height layer of a saved .tmap directly in 3D.
    #[arg(long, conflicts_with_all = ["tile", "k", "width", "seed", "cache"])]
    terrain: Option<PathBuf>,
    /// A second aligned .tmap to inspect using the same camera and scale.
    #[arg(long, requires = "terrain")]
    compare: Option<PathBuf>,
    /// World seed (decimal u64).
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// World width in blocks, 100000..=400000 (snapped to whole regions; default
    /// 200000, which snaps to 196608).
    #[arg(long, conflicts_with_all = ["tile", "k"])]
    width: Option<i64>,
    /// Map-file cache root, shared with `tethys world` and `tethys generate`.
    #[arg(long, default_value = "tethys-cache")]
    cache: PathBuf,
    /// Developer mode: the per-tile continent view of grid cell `--k` (0,0 when not
    /// given).
    #[arg(long)]
    tile: bool,
    /// Continent grid cell as X,Z, e.g. 0,0 or -1,2; opens the per-tile view.
    #[arg(long, value_parser = parse_k, allow_hyphen_values = true)]
    k: Option<(i32, i32)>,
    /// Port of a `tethys serve` the copied agent URLs point at (per-tile mode; the
    /// viewer itself opens no socket).
    #[arg(long, default_value_t = 8787)]
    agent_port: u16,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let saved = match args.terrain.as_deref() {
        Some(path) => match terrain::SavedApp::open(path, args.compare.as_deref()) {
            Ok(app) => Some(app),
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        },
        None => None,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tethys")
            .with_inner_size([1400.0, 900.0]),
        ..Default::default()
    };
    // The event loop must own the main thread on macOS (Pitfall 8).
    let result = eframe::run_native(
        "tethys-viewer",
        options,
        Box::new(move |cc| -> Result<Box<dyn eframe::App>, _> {
            if let Some(app) = saved {
                Ok(Box::new(app))
            } else if args.tile || args.k.is_some() {
                let app = app::App::new(
                    cc.egui_ctx.clone(),
                    args.seed,
                    args.k.unwrap_or((0, 0)),
                    args.cache,
                    args.agent_port,
                )?;
                Ok(Box::new(app))
            } else {
                let app = world_app::WorldApp::new(
                    cc.egui_ctx.clone(),
                    args.seed,
                    args.width,
                    args.cache,
                )?;
                Ok(Box::new(app))
            }
        }),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
