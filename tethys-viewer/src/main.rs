//! `tethys-viewer`: the native desktop viewer (D-01). It shows what the shared render
//! core draws; generation and rendering run on a background worker (D-08).

mod app;
mod inspector;
mod legend;
mod params;
mod section;
mod view;
mod worker;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use eframe::egui;
use tethys_render::view::parse_k;

#[derive(Parser)]
#[command(name = "tethys-viewer", version, about = "Tethys native viewer")]
struct Args {
    /// World seed (decimal u64).
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Continent grid cell as X,Z, e.g. 0,0 or -1,2.
    #[arg(long, value_parser = parse_k, allow_hyphen_values = true, default_value = "0,0")]
    k: (i32, i32),
    /// Map-file cache root, shared with `tethys serve` and `tethys generate`.
    #[arg(long, default_value = "tethys-cache")]
    cache: PathBuf,
    /// Port of a `tethys serve` the copied agent URLs point at (the viewer itself
    /// opens no socket).
    #[arg(long, default_value_t = 8787)]
    agent_port: u16,
}

fn main() -> ExitCode {
    let args = Args::parse();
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
        Box::new(|cc| {
            let app = app::App::new(
                cc.egui_ctx.clone(),
                args.seed,
                args.k,
                args.cache,
                args.agent_port,
            )?;
            Ok(Box::new(app))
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
