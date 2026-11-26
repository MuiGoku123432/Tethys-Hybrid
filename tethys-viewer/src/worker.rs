//! The background worker (D-08): one thread owns the generated run and does every
//! generate, layer load, hillshade, render and cell read, so the UI thread never
//! blocks. Queued jobs collapse to the newest job of each kind (view, cell, profile);
//! each outcome carries its request id.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use eframe::egui;
use tethys_engine::column::ColumnSettings;
use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{EngineError, LayerSpec, Request, Run, generate};
use tethys_render::cell::{CellError, CellValues};
use tethys_render::profile::Profile;
use tethys_render::view::View;
use tethys_render::{RenderError, Resolved};

/// An error for the UI, naming the control it belongs to when there is one.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldError {
    pub field: Option<String>,
    pub message: String,
}

impl FieldError {
    pub fn new(field: &str, message: impl Into<String>) -> Self {
        FieldError {
            field: Some(field.to_owned()),
            message: message.into(),
        }
    }
}

pub struct ViewJob {
    pub id: u64,
    pub view: View,
}

/// Read cell (x, z) of the run that `view` names (seed, k and overrides).
pub struct CellJob {
    pub id: u64,
    pub view: View,
    pub x: u32,
    pub z: u32,
}

/// The relief/height profile from `a` to `b` (cell-centre coordinates) of the run
/// `view` names (D-25).
pub struct ProfileJob {
    pub id: u64,
    pub view: View,
    pub a: (f32, f32),
    pub b: (f32, f32),
}

pub enum Job {
    View(ViewJob),
    Cell(CellJob),
    Profile(ProfileJob),
}

/// One rendered map, ready to upload as a texture.
pub struct Frame {
    pub image: egui::ColorImage,
    pub size: [usize; 2],
    pub resolved: Resolved,
    pub spec: &'static LayerSpec,
    pub stage: &'static str,
    pub metres_per_cell: f64,
    pub blocks_per_cell: i64,
    pub elapsed_ms: u128,
}

pub enum Outcome {
    View {
        id: u64,
        result: Result<Frame, FieldError>,
    },
    /// `key` names the run the values were read from.
    Cell {
        id: u64,
        key: GenKey,
        result: Result<CellValues, FieldError>,
    },
    /// `key` names the run the profile was read from.
    Profile {
        id: u64,
        key: GenKey,
        result: Result<Profile, FieldError>,
    },
}

/// What decides whether a new generate is needed: seed, k and the sorted overrides.
pub type GenKey = (u64, (i32, i32), Vec<(String, String)>);

pub fn gen_key(v: &View) -> GenKey {
    (v.seed, v.k, v.overrides_flat.clone())
}

struct Cached {
    key: GenKey,
    run: Run,
    /// The last hillshade and the source pair it was computed from.
    shade: Option<((&'static str, &'static str), Vec<f32>)>,
}

/// Starts the worker thread. It stops when either channel end is dropped.
pub fn spawn(
    ctx: egui::Context,
    cache: PathBuf,
) -> std::io::Result<(Sender<Job>, Receiver<Outcome>)> {
    let (job_tx, job_rx) = mpsc::channel();
    let (out_tx, out_rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("tethys-worker".to_owned())
        .spawn(move || work(&job_rx, &out_tx, &ctx, &cache))?;
    Ok((job_tx, out_rx))
}

fn work(jobs: &Receiver<Job>, outcomes: &Sender<Outcome>, ctx: &egui::Context, cache: &Path) {
    let mut cached: Option<Cached> = None;
    while let Ok(first) = jobs.recv() {
        let Batch {
            view,
            cell,
            profile,
        } = coalesce(std::iter::once(first).chain(jobs.try_iter()));
        // The view first, so cell and profile reads in the same batch reuse its run.
        if let Some(job) = view {
            let result = guarded(&mut cached, |c| run_view(&job, c, cache));
            if outcomes.send(Outcome::View { id: job.id, result }).is_err() {
                return;
            }
            ctx.request_repaint();
        }
        if let Some(job) = cell {
            let result = guarded(&mut cached, |c| run_cell(&job, c, cache));
            let outcome = Outcome::Cell {
                id: job.id,
                key: gen_key(&job.view),
                result,
            };
            if outcomes.send(outcome).is_err() {
                return;
            }
            ctx.request_repaint();
        }
        if let Some(job) = profile {
            let result = guarded(&mut cached, |c| run_profile(&job, c, cache));
            let outcome = Outcome::Profile {
                id: job.id,
                key: gen_key(&job.view),
                result,
            };
            if outcomes.send(outcome).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    }
}

/// Runs `f`, turning a panic into an error.
fn guarded<T>(
    cached: &mut Option<Cached>,
    f: impl FnOnce(&mut Option<Cached>) -> Result<T, FieldError>,
) -> Result<T, FieldError> {
    match catch_unwind(AssertUnwindSafe(|| f(cached))) {
        Ok(result) => result,
        Err(panic) => {
            // The run may be half-updated; drop it so the next job regenerates.
            *cached = None;
            let what = panic
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_owned());
            Err(FieldError {
                field: None,
                message: format!("worker panicked: {what}"),
            })
        }
    }
}

/// The newest job of each kind in a drained batch (latest wins).
#[derive(Default)]
struct Batch {
    view: Option<ViewJob>,
    cell: Option<CellJob>,
    profile: Option<ProfileJob>,
}

fn coalesce(jobs: impl IntoIterator<Item = Job>) -> Batch {
    let mut batch = Batch::default();
    for job in jobs {
        match job {
            Job::View(v) => batch.view = Some(v),
            Job::Cell(c) => batch.cell = Some(c),
            Job::Profile(p) => batch.profile = Some(p),
        }
    }
    batch
}

/// Generates when the generation key changed, then renders the requested layer.
fn run_view(job: &ViewJob, cached: &mut Option<Cached>, cache: &Path) -> Result<Frame, FieldError> {
    let start = Instant::now();
    let v = &job.view;
    let c = ensure_run(v, cached, cache)?;
    let (header, layer, spec) =
        tethys_render::load_layer(&c.run, v.stage, v.layer).map_err(render_error)?;
    let resolved = tethys_render::resolve(spec, &layer.data, &v.render).map_err(render_error)?;
    let shade = if v.render.hillshade {
        let source = tethys_render::hillshade_source(v.stage);
        if c.shade.as_ref().is_none_or(|(cached, _)| *cached != source) {
            let shade = tethys_render::hillshade_for(&c.run, v.stage, header.width, header.height)
                .map_err(render_error)?;
            c.shade = Some((source, shade));
        }
        c.shade.as_ref().map(|(_, shade)| shade.as_slice())
    } else {
        None
    };
    let rgba =
        tethys_render::render_layer(&layer.data, header.width, header.height, &resolved, shade);
    let size = [rgba.width as usize, rgba.height as usize];
    Ok(Frame {
        image: egui::ColorImage::from_rgba_unmultiplied(size, &rgba.pixels),
        size,
        resolved,
        spec,
        stage: v.stage,
        metres_per_cell: header.metres_per_cell,
        blocks_per_cell: c.run.continent.blocks_per_cell,
        elapsed_ms: start.elapsed().as_millis(),
    })
}

/// Reads cell (x, z) of the run `job.view` names through the shared reader (D-10).
fn run_cell(
    job: &CellJob,
    cached: &mut Option<Cached>,
    cache: &Path,
) -> Result<CellValues, FieldError> {
    let c = ensure_run(&job.view, cached, cache)?;
    tethys_render::cell::read_cell(&c.run, job.x, job.z).map_err(|e| match e {
        CellError::OutOfDomain { axis, message } => FieldError::new(axis, message),
        CellError::Internal(message) => FieldError {
            field: None,
            message,
        },
    })
}

/// Samples relief/height along the job's line through the shared helper (D-25) at
/// the blocks chunks build: every block up to `PROFILE_SAMPLES_MAX` samples, evenly
/// spaced blocks beyond it. Surface y uses the default column settings, the ones the
/// game builds with.
fn run_profile(
    job: &ProfileJob,
    cached: &mut Option<Cached>,
    cache: &Path,
) -> Result<Profile, FieldError> {
    let c = ensure_run(&job.view, cached, cache)?;
    tethys_render::profile::read_profile(&c.run, job.a, job.b, &ColumnSettings::default()).map_err(
        |e| FieldError {
            field: None,
            message: e.to_string(),
        },
    )
}

/// The cached run for `v`'s generation key, generating every stage when it changed.
fn ensure_run<'a>(
    v: &View,
    cached: &'a mut Option<Cached>,
    cache: &Path,
) -> Result<&'a mut Cached, FieldError> {
    let key = gen_key(v);
    if cached.as_ref().is_none_or(|c| c.key != key) {
        *cached = None;
        let mut overrides = Overrides::default();
        for (path, raw) in &v.overrides_flat {
            overrides
                .set(path, raw)
                .map_err(|e| engine_error(e.into()))?;
        }
        let run = generate(&Request {
            seed: v.seed,
            k: v.k,
            overrides: &overrides,
            out_dir: cache,
            // Every stage, so the inspector can read any of them.
            through: None,
            no_cache: false,
        })
        .map_err(engine_error)?;
        *cached = Some(Cached {
            key,
            run,
            shade: None,
        });
    }
    cached.as_mut().ok_or_else(|| FieldError {
        field: None,
        message: "no generated run".to_owned(),
    })
}

// note: mirrors tethys-cli serve.rs `engine_failure`/`render_failure` (the other use);
// the viewer places the field next to its control instead of in a 400 body.
fn engine_error(e: EngineError) -> FieldError {
    match e {
        EngineError::Param(p) => {
            let message = p.to_string();
            FieldError::new(&p.field, message)
        }
        EngineError::UnknownStage { .. } => FieldError::new("stage", e.to_string()),
        other => FieldError {
            field: None,
            message: other.to_string(),
        },
    }
}

fn render_error(e: RenderError) -> FieldError {
    match e {
        RenderError::Engine(e) => engine_error(e),
        RenderError::UnknownStage { .. } => FieldError::new("stage", e.to_string()),
        RenderError::UnknownLayer { .. } => FieldError::new("layer", e.to_string()),
        RenderError::LogNotAllowed(_) => FieldError::new("log", e.to_string()),
        RenderError::BadRange(_) => FieldError::new("min", e.to_string()),
        other => FieldError {
            field: None,
            message: other.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tethys_engine::stages::PIPELINE;
    use tethys_render::RenderOpts;

    fn job(id: u64, overrides: &[(&str, &str)], hillshade: bool) -> ViewJob {
        let stage = PIPELINE[PIPELINE.len() - 1];
        ViewJob {
            id,
            view: View {
                seed: 42,
                k: (0, 0),
                stage: stage.name(),
                layer: stage.outputs()[0].name,
                render: RenderOpts {
                    cmap: None,
                    range: None,
                    log: false,
                    hillshade,
                },
                overrides_flat: overrides
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                    .collect(),
            },
        }
    }

    /// A per-test cache directory, cleared before use and removed on drop.
    struct TempCache(PathBuf);

    impl TempCache {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("tethys-viewer-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            TempCache(dir)
        }
    }

    impl Drop for TempCache {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const SIZE_8K: [(&str, &str); 2] = [
        ("world.size_max_blocks", "8192"),
        ("world.size_min_blocks", "8192"),
    ];

    fn cell(id: u64, overrides: &[(&str, &str)], x: u32, z: u32) -> CellJob {
        CellJob {
            id,
            view: job(id, overrides, true).view,
            x,
            z,
        }
    }

    fn profile(id: u64, overrides: &[(&str, &str)], a: (f32, f32), b: (f32, f32)) -> ProfileJob {
        ProfileJob {
            id,
            view: job(id, overrides, true).view,
            a,
            b,
        }
    }

    fn ids(batch: Batch) -> (Option<u64>, Option<u64>, Option<u64>) {
        (
            batch.view.map(|j| j.id),
            batch.cell.map(|j| j.id),
            batch.profile.map(|j| j.id),
        )
    }

    #[test]
    fn coalesce_keeps_the_newest_view_job() {
        let jobs = [1, 2, 3].map(|id| Job::View(job(id, &[], true)));
        assert_eq!(ids(coalesce(jobs)), (Some(3), None, None));
        assert_eq!(ids(coalesce(Vec::new())), (None, None, None));
    }

    #[test]
    fn coalesce_keeps_the_newest_view_and_the_newest_cell_job() {
        let jobs = vec![
            Job::View(job(1, &[], true)),
            Job::Cell(cell(2, &[], 0, 0)),
            Job::View(job(3, &[], true)),
            Job::Cell(cell(4, &[], 0, 0)),
        ];
        assert_eq!(ids(coalesce(jobs)), (Some(3), Some(4), None));
        assert_eq!(
            ids(coalesce(vec![Job::Cell(cell(1, &[], 0, 0))])),
            (None, Some(1), None)
        );
    }

    #[test]
    fn coalesce_keeps_the_newest_profile_job_beside_view_and_cell() {
        let line = ((0.0, 0.0), (5.0, 5.0));
        let jobs = vec![
            Job::Profile(profile(1, &[], line.0, line.1)),
            Job::View(job(2, &[], true)),
            Job::Cell(cell(3, &[], 0, 0)),
            Job::Profile(profile(4, &[], line.0, line.1)),
            Job::View(job(5, &[], true)),
        ];
        assert_eq!(ids(coalesce(jobs)), (Some(5), Some(3), Some(4)));
    }

    #[test]
    fn profile_job_samples_every_block_of_the_line() {
        let cache = TempCache::new("worker-profile");
        let mut cached = None;
        // 90 cells along x at 16 blocks per cell: 1440 blocks, 1441 samples.
        let job = profile(1, &SIZE_8K, (10.0, 20.0), (100.0, 50.0));
        let got = run_profile(&job, &mut cached, &cache.0).unwrap();
        assert_eq!(got.heights.len(), 1441);
        assert_eq!(got.blocks.len(), 1441);

        let run = &cached.as_ref().unwrap().run;
        let c = &run.continent;
        assert_eq!(c.blocks_per_cell, 16);
        // The centre of cell 10 lies in block 10 * 16 + 8.
        assert_eq!(got.blocks[0], (c.origin_x + 168, c.origin_z + 328));
        let (header, layer, _) = tethys_render::load_layer(run, "relief", "height").unwrap();
        let tethys_engine::mapfile::LayerData::F32(values) = &layer.data else {
            panic!("relief/height is not f32");
        };
        let (w, h) = (header.width as usize, header.height as usize);
        // Block 8 of a 16-block cell sits 0.5 / 16 past the cell centre.
        let start = tethys_engine::column::monotone_cubic(
            values,
            w,
            h,
            10.0 + 0.5 / 16.0,
            20.0 + 0.5 / 16.0,
        );
        #[allow(clippy::cast_possible_truncation)]
        let start = start as f32;
        assert_eq!(got.heights[0], start);
        assert!(got.length_m > 0.0);
    }

    #[test]
    fn run_cell_reads_every_stage_and_names_the_axis_outside_the_map() {
        let cache = TempCache::new("worker-cell");
        let mut cached = None;
        let values = run_cell(&cell(1, &SIZE_8K, 10, 20), &mut cached, &cache.0).unwrap();
        assert_eq!((values.x, values.z), (10, 20));
        let stages: Vec<_> = values.stages.iter().map(|s| s.stage).collect();
        let pipeline: Vec<_> = PIPELINE.iter().map(|s| s.name()).collect();
        assert_eq!(stages, pipeline);
        for (got, stage) in values.stages.iter().zip(PIPELINE) {
            assert_eq!(got.layers.len(), stage.outputs().len(), "{}", got.stage);
        }

        let width = cached.as_ref().unwrap().run.continent.width_cells;
        let e = run_cell(&cell(2, &SIZE_8K, width, 0), &mut cached, &cache.0).unwrap_err();
        assert_eq!(e.field.as_deref(), Some("x"), "{}", e.message);
    }

    #[test]
    fn view_job_renders_the_generated_continent() {
        let cache = TempCache::new("worker");
        let mut cached = None;
        let shaded = run_view(&job(1, &SIZE_8K, true), &mut cached, &cache.0).unwrap();
        let continent = &cached.as_ref().unwrap().run.continent;
        let cells = [
            continent.width_cells as usize,
            continent.height_cells as usize,
        ];
        assert_eq!(shaded.size, cells);
        assert_eq!(shaded.image.size, shaded.size);
        assert!(shaded.resolved.hillshade);

        let flat = run_view(&job(2, &SIZE_8K, false), &mut cached, &cache.0).unwrap();
        assert!(!flat.resolved.hillshade);
        assert_eq!(flat.size, cells);
        assert_ne!(flat.image.pixels, shaded.image.pixels);
    }

    #[test]
    fn bad_world_override_names_its_field() {
        let cache = TempCache::new("worker-bad");
        let mut cached = None;
        let Err(e) = run_view(
            &job(1, &[("world.size_min_blocks", "1024")], true),
            &mut cached,
            &cache.0,
        ) else {
            panic!("a 1024-block minimum was accepted");
        };
        assert_eq!(
            e.field.as_deref(),
            Some("world.size_min_blocks"),
            "{}",
            e.message
        );
    }
}
