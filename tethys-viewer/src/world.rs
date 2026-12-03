//! Finite-world mode's background work. A session thread creates the world
//! (or finds its broad files cached) and then runs the region builder, nearest
//! the focus the map sends first. A render thread draws the overview, broad
//! chunks and region tiles from the files on disk and reads world cells and
//! profiles, so neither the minutes of creation nor a region build blocks the
//! map.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::Instant;

use eframe::egui;
use tethys_engine::column::ColumnSettings;
use tethys_engine::params::{DETAIL_CELL_BLOCKS, REGION_CORE_CELLS};
use tethys_engine::pipeline::{EngineError, WorldDirs, sweep_tmp};
use tethys_engine::stages::broad::{broad_pass, write_broad};
use tethys_engine::stages::tectonics::world_history_with;
use tethys_engine::world::cut::Crop;
use tethys_engine::world::{
    BuildControl, BuildEvent, BuildOptions, BuildSummary, RegionJobs, RegionState, World,
    WorldConfig, WorldRegions, build_regions,
};
use tethys_render::cell::{CellError, WorldCellValues, read_world_cell};
use tethys_render::profile::{Profile, read_world_profile};
use tethys_render::world::{
    BroadGrid, BroadHeights, DetailSource, Fallback, Paint, WorldFiles, WorldLayout, WorldStage,
    WorldView, broad_region_tile, chunk_tile_over, overview_over, region_layer_grid,
    region_layer_tile, region_tile, resolve_world_view,
};
use tethys_render::{RenderOpts, Resolved, Rgba};

use crate::terrain::Surface;
use crate::worker::FieldError;

/// The steps of world creation, in order, as the creation panel names them.
pub const STAGES: [&str; 5] = ["cache", "tectonics", "cut", "broad pass", "broad files"];

/// What a session reports.
pub enum SessionEvent {
    /// Creation step `index` of [`STAGES`] started.
    Stage {
        index: usize,
    },
    /// The world's broad files are on disk: from the cache before creation
    /// runs again, or just written.
    Ready {
        files: Arc<WorldFiles>,
        from_cache: bool,
    },
    /// Creation finished; the region builder starts.
    Created,
    Failed {
        stage: &'static str,
        message: String,
    },
    Cancelled,
    Build(BuildEvent),
    BuildDone(Result<BuildSummary, String>),
}

/// One world being created and built on its own thread.
pub struct Session {
    pub control: Arc<BuildControl>,
    cancel: Arc<AtomicBool>,
    pub events: Receiver<SessionEvent>,
    handle: Option<JoinHandle<()>>,
}

impl Session {
    /// Starts creating and building `config` under cache root `out`, once
    /// `previous` (a stopped session's thread) has ended, so two worlds are
    /// never in memory at once.
    pub fn start(
        ctx: egui::Context,
        out: PathBuf,
        config: WorldConfig,
        previous: Option<JoinHandle<()>>,
    ) -> std::io::Result<Session> {
        let centre = config.spec.geometry.playable_blocks / 2;
        let control = Arc::new(BuildControl::new((centre, centre)));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, events) = mpsc::channel();
        let (c, k) = (Arc::clone(&control), Arc::clone(&cancel));
        let handle = std::thread::Builder::new()
            .name("tethys-world".to_owned())
            .spawn(move || {
                if let Some(previous) = previous {
                    let _ = previous.join();
                }
                let send = |e: SessionEvent| {
                    let _ = tx.send(e);
                    ctx.request_repaint();
                };
                run(&out, config, &c, &k, &send);
            })?;
        Ok(Session {
            control,
            cancel,
            events,
            handle: Some(handle),
        })
    }

    /// Asks the session to stop: no further creation step or region starts.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.control.cancel();
    }

    /// Cancels and hands back the thread, which ends after its current step.
    pub fn stop(mut self) -> Option<JoinHandle<()>> {
        self.cancel();
        self.handle.take()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn cores() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
}

fn run(
    out: &Path,
    config: WorldConfig,
    control: &BuildControl,
    cancel: &AtomicBool,
    send: &(dyn Fn(SessionEvent) + Sync),
) {
    // A cache hit shows the world at once; creation still runs, since regions
    // read the world history, which is not stored.
    let from_cache = match WorldFiles::open(out, &config.spec, config.key()) {
        Ok(Some(files)) => {
            send(SessionEvent::Ready {
                files: Arc::new(files),
                from_cache: true,
            });
            true
        }
        Ok(None) | Err(_) => false,
    };
    tethys_engine::par::set_threads(cores());
    let world = match create(out, config, cancel, send) {
        Ok(Some(world)) => world,
        Ok(None) => return send(SessionEvent::Cancelled),
        Err((stage, message)) => return send(SessionEvent::Failed { stage, message }),
    };
    if !from_cache {
        send(SessionEvent::Ready {
            files: Arc::new(WorldFiles::from_world(&world)),
            from_cache: false,
        });
    }
    send(SessionEvent::Created);
    let workers = cores().clamp(1, 4);
    tethys_engine::par::set_threads((cores() / workers).max(1));
    let opts = BuildOptions {
        workers,
        ..BuildOptions::default()
    };
    let summary = build(&WorldRegions::new(&world), control, &opts, send);
    send(SessionEvent::BuildDone(summary));
}

/// Runs creation step `index` of [`STAGES`], unless cancelled: reports its
/// start, and turns an error or a panic into the step's name and message.
fn step<T>(
    index: usize,
    cancel: &AtomicBool,
    send: &dyn Fn(SessionEvent),
    f: impl FnOnce() -> Result<T, EngineError>,
) -> Result<Option<T>, (&'static str, String)> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    send(SessionEvent::Stage { index });
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(v)) => Ok(Some(v)),
        Ok(Err(e)) => Err((STAGES[index], e.to_string())),
        Err(panic) => Err((STAGES[index], panic_text(panic.as_ref()))),
    }
}

fn panic_text(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panicked".to_owned())
}

/// Creates the world of `config` under `out` step by step (what
/// `tethys_engine::world::create_world` does, with each step reported).
/// `Ok(None)` when cancelled between steps.
pub fn create(
    out: &Path,
    config: WorldConfig,
    cancel: &AtomicBool,
    send: &dyn Fn(SessionEvent),
) -> Result<Option<World>, (&'static str, String)> {
    let key = config.key();
    let dirs = WorldDirs::new(out, config.spec.seed, &key);
    let made = step(0, cancel, send, || {
        dirs.create()?;
        sweep_tmp(&dirs.world)?;
        sweep_tmp(&dirs.broad)?;
        Ok(())
    })?;
    if made.is_none() {
        return Ok(None);
    }
    let Some(history) = step(1, cancel, send, || {
        world_history_with(
            &config.spec,
            &config.tectonics,
            &config.physical,
            &config.history,
        )
    })?
    else {
        return Ok(None);
    };
    let Some(crop) = step(2, cancel, send, || {
        Ok(Crop::from_history(&history, &config.spec.geometry))
    })?
    else {
        return Ok(None);
    };
    let Some(broad) = step(3, cancel, send, || {
        broad_pass(&config.spec, &history, &crop, &config.broad)
    })?
    else {
        return Ok(None);
    };
    let Some(files) = step(4, cancel, send, || {
        write_broad(&dirs, &key, &config.spec, &crop, &broad, &config.broad)
    })?
    else {
        return Ok(None);
    };
    Ok(Some(World {
        config,
        key,
        dirs,
        history,
        crop,
        broad,
        files,
    }))
}

/// Builds `jobs` nearest `control`'s focus first, forwarding every event.
pub fn build(
    jobs: &dyn RegionJobs,
    control: &BuildControl,
    opts: &BuildOptions,
    send: &(dyn Fn(SessionEvent) + Sync),
) -> Result<BuildSummary, String> {
    build_regions(jobs, control, opts, &|e| {
        send(SessionEvent::Build(e.clone()))
    })
    .map_err(|e| e.to_string())
}

/// What the creation panel and banners show, from a session's events.
#[derive(Default)]
pub struct WorldStatus {
    /// The creation step running, as an index into [`STAGES`].
    pub stage: Option<usize>,
    pub started: Option<Instant>,
    /// The broad files are on disk and the map can draw.
    pub ready: bool,
    pub from_cache: bool,
    pub created: bool,
    pub failed: Option<(&'static str, String)>,
    pub cancelled: bool,
    /// Free and needed bytes while the builder waits for disk space.
    pub paused: Option<(u64, u64)>,
    pub space_unknown: Option<String>,
    pub build_done: Option<Result<BuildSummary, String>>,
}

fn gib(bytes: u64) -> f64 {
    bytes as f64 / f64::from(1u32 << 30)
}

impl WorldStatus {
    pub fn new(now: Instant) -> WorldStatus {
        WorldStatus {
            started: Some(now),
            ..WorldStatus::default()
        }
    }

    pub fn apply(&mut self, e: &SessionEvent) {
        match e {
            SessionEvent::Stage { index } => self.stage = Some(*index),
            SessionEvent::Ready { from_cache, .. } => {
                self.ready = true;
                self.from_cache = *from_cache;
            }
            SessionEvent::Created => {
                self.created = true;
                self.stage = None;
            }
            SessionEvent::Failed { stage, message } => {
                self.failed = Some((stage, message.clone()));
            }
            SessionEvent::Cancelled => self.cancelled = true,
            SessionEvent::Build(BuildEvent::Paused { free, need }) => {
                self.paused = Some((*free, *need));
            }
            SessionEvent::Build(BuildEvent::Resumed { .. }) => self.paused = None,
            SessionEvent::Build(BuildEvent::SpaceUnknown { reason }) => {
                self.space_unknown = Some(reason.clone());
            }
            SessionEvent::Build(_) => {}
            SessionEvent::BuildDone(summary) => {
                self.paused = None;
                self.build_done = Some(summary.clone());
            }
        }
    }

    /// Whether creation is still running.
    pub fn creating(&self) -> bool {
        !self.created && self.failed.is_none() && !self.cancelled
    }

    /// Share of the creation steps finished, for the stage-level bar.
    pub fn stage_fraction(&self) -> f32 {
        self.stage.map_or(0.0, |s| s as f32 / STAGES.len() as f32)
    }

    /// The error panel's text when creation failed: the failing step and its
    /// message.
    pub fn error_panel(&self) -> Option<String> {
        self.failed.as_ref().map(|(stage, message)| {
            format!("World creation failed in the {stage} stage:\n{message}")
        })
    }

    /// The low-disk banner while the builder is paused.
    pub fn low_disk_banner(&self) -> Option<String> {
        self.paused.map(|(free, need)| {
            format!(
                "Region building paused: {:.1} GiB free on the cache's disk, below the \
                 {:.1} GiB threshold. Free space (for example with `tethys cache prune`) and \
                 building resumes by itself; it checks again every 10 s.",
                gib(free),
                gib(need)
            )
        })
    }
}

/// Overall region progress: done and skipped over all regions, with the
/// failed ones listed.
#[derive(Debug, Default, PartialEq)]
pub struct Progress {
    pub finished: usize,
    pub total: usize,
    pub building: usize,
    pub failed: Vec<((u32, u32), String)>,
}

pub fn progress(states: &[RegionState], side: u32) -> Progress {
    let mut p = Progress {
        total: states.len(),
        ..Progress::default()
    };
    for (i, s) in states.iter().enumerate() {
        match s {
            RegionState::Done | RegionState::Skipped => p.finished += 1,
            RegionState::Building => p.building += 1,
            RegionState::Failed(e) => p
                .failed
                .push(((i as u32 % side, i as u32 / side), e.clone())),
            RegionState::Queued => {}
        }
    }
    p
}

/// A texture of the level-of-detail map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TileId {
    Overview,
    Chunk((u32, u32)),
    Region((u32, u32)),
}

pub enum RenderJob {
    /// Draw layer `view` of world `files` from now on, coloured by `opts`.
    Open {
        generation: u64,
        files: Arc<WorldFiles>,
        view: WorldView,
        opts: RenderOpts,
    },
    /// A new layer or new colours for the same world.
    Restyle {
        generation: u64,
        view: WorldView,
        opts: RenderOpts,
    },
    Tile {
        generation: u64,
        tile: TileId,
        max_side: u32,
    },
    /// Snapshot of the atlas viewport, between inclusive detail-cell indices.
    Surface { generation: u64, bounds: [u32; 4] },
    /// The values at a playable block.
    Cell { id: u64, block: (i64, i64) },
    /// The profile between two playable blocks.
    Profile {
        id: u64,
        a: (i64, i64),
        b: (i64, i64),
    },
}

pub struct Opened {
    pub layout: WorldLayout,
    pub resolved: Resolved,
}

pub enum RenderOutcome {
    Opened {
        generation: u64,
        result: Result<Opened, FieldError>,
    },
    Tile {
        generation: u64,
        tile: TileId,
        result: Result<egui::ColorImage, FieldError>,
    },
    Surface {
        generation: u64,
        bounds: [u32; 4],
        result: Result<Surface, FieldError>,
    },
    Cell {
        id: u64,
        result: Result<WorldCellValues, FieldError>,
    },
    Profile {
        id: u64,
        result: Result<Profile, FieldError>,
    },
}

/// Region cores kept loaded on the render thread, per loaded layer.
const LOADED_REGIONS: usize = 32;

/// One region layer's cores loaded near the view, least recently used
/// unloaded beyond the budget.
struct RegionCache {
    layer: &'static str,
    loaded: BTreeMap<(u32, u32), Vec<f32>>,
    used: BTreeMap<(u32, u32), u64>,
    tick: u64,
}

impl RegionCache {
    fn new(layer: &'static str) -> RegionCache {
        RegionCache {
            layer,
            loaded: BTreeMap::new(),
            used: BTreeMap::new(),
            tick: 0,
        }
    }

    /// Loads every built region of `want` not loaded yet, then unloads the
    /// least recently used beyond the budget (never one of `want`).
    fn ensure(
        &mut self,
        files: &WorldFiles,
        want: &BTreeSet<(u32, u32)>,
    ) -> Result<(), EngineError> {
        self.tick += 1;
        for &index in want {
            if !self.loaded.contains_key(&index)
                && let Some(values) = files.load_region_layer(index, self.layer)?
            {
                self.loaded.insert(index, values);
            }
            if self.loaded.contains_key(&index) {
                self.used.insert(index, self.tick);
            }
        }
        while self.loaded.len() > LOADED_REGIONS.max(want.len()) {
            let Some((&oldest, _)) = self
                .used
                .iter()
                .filter(|(i, _)| !want.contains(i))
                .min_by_key(|(_, t)| **t)
            else {
                break;
            };
            self.used.remove(&oldest);
            self.loaded.remove(&oldest);
        }
        Ok(())
    }
}

struct Drawn {
    generation: u64,
    files: Arc<WorldFiles>,
    layout: WorldLayout,
    broad: BroadHeights,
    view: WorldView,
    /// The shown broad layer when it is not the height.
    broad_layer: Option<(&'static str, Vec<f32>)>,
    /// The shown region layer on the broad grid (NaN where not built), and
    /// how many regions were built when it was read.
    region_grid: Option<(&'static str, usize, Vec<f32>)>,
    /// Colours of the shown layer.
    resolved: Resolved,
    /// Colours of the broad height under a region layer with no data yet.
    height_resolved: Resolved,
    heights: RegionCache,
    /// The shown region layer when it is not the height.
    layer: Option<RegionCache>,
}

impl Drawn {
    /// The broad grid the overview and chunks draw: the shown broad layer,
    /// else the broad height.
    fn grid(&self) -> BroadGrid<'_> {
        match (&self.broad_layer, &self.region_grid) {
            (Some((_, values)), _) | (None, Some((_, _, values))) => {
                BroadGrid::new(&self.layout, values, self.view.nearest())
            }
            (None, None) => self.broad.as_grid(),
        }
    }

    /// What shows where the grid has no data: the broad height in dimmed
    /// grey under a region layer.
    fn under(&self) -> Option<(BroadGrid<'_>, Paint<'_>)> {
        (self.view.fallback() == Fallback::GreyedHeight).then(|| {
            (
                self.broad.as_grid(),
                Paint::new(&self.height_resolved, true, true),
            )
        })
    }

    fn built_regions(&self) -> usize {
        let side = self.layout.regions_per_side;
        (0..side * side)
            .filter(|i| self.files.region_built((i % side, i / side)))
            .count()
    }

    /// How the broad grid is coloured for the shown layer.
    fn broad_paint(&self) -> Paint<'_> {
        match self.view.fallback() {
            Fallback::BroadLayer => Paint::new(&self.resolved, self.view.shaded(), false),
            Fallback::BroadHeight => Paint::new(&self.resolved, true, false),
            Fallback::GreyedHeight => Paint::new(&self.resolved, false, false),
        }
    }

    /// Shows `view` coloured by `opts`: loads its broad layer or starts its
    /// region cache when they change, and resolves the shared colours.
    fn style(&mut self, view: WorldView, opts: &RenderOpts) -> Result<(), FieldError> {
        let want = view.broad_layer();
        if want != self.broad_layer.as_ref().map(|(n, _)| *n) {
            self.broad_layer = None;
            if let Some(name) = want {
                let values = self.files.load_broad_layer(name).map_err(|e| engine(&e))?;
                self.broad_layer = Some((name, values));
            }
        }
        let want = view.region_layer();
        if want != self.layer.as_ref().map(|c| c.layer) {
            self.layer = want.map(RegionCache::new);
        }
        // Read again when the layer changes or more regions were built since.
        let built = if want.is_some() {
            self.built_regions()
        } else {
            0
        };
        if want != self.region_grid.as_ref().map(|(n, ..)| *n)
            || self
                .region_grid
                .as_ref()
                .is_some_and(|(_, b, _)| *b != built)
        {
            self.region_grid = None;
            if let Some(name) = want {
                let values =
                    region_layer_grid(&self.files, &self.layout, name).map_err(|e| engine(&e))?;
                self.region_grid = Some((name, built, values));
            }
        }
        self.view = view;
        let fail = |e: tethys_render::RenderError| message(&e.to_string());
        self.resolved = resolve_world_view(&self.layout, view, self.grid(), opts).map_err(fail)?;
        let height_opts = RenderOpts {
            cmap: None,
            ..*opts
        };
        self.height_resolved = resolve_world_view(
            &self.layout,
            WorldView::default(),
            self.broad.as_grid(),
            &height_opts,
        )
        .map_err(fail)?;
        Ok(())
    }

    /// Region `index` and the regions around it that exist.
    fn around(&self, (x, z): (u32, u32)) -> BTreeSet<(u32, u32)> {
        let side = self.layout.regions_per_side as i64;
        let mut out = BTreeSet::new();
        for dz in -1..=1 {
            for dx in -1..=1 {
                let (nx, nz) = (i64::from(x) + dx, i64::from(z) + dz);
                if (0..side).contains(&nx) && (0..side).contains(&nz) {
                    out.insert((nx as u32, nz as u32));
                }
            }
        }
        out
    }

    fn region_of_block(&self, (bx, bz): (i64, i64)) -> (u32, u32) {
        let core = i64::from(REGION_CORE_CELLS) * DETAIL_CELL_BLOCKS;
        let last = i64::from(self.layout.regions_per_side) - 1;
        let r = |b: i64| b.div_euclid(core).clamp(0, last) as u32;
        (r(bx), r(bz))
    }
}

/// Starts the render thread. It stops when either channel end is dropped.
pub fn spawn_renderer(
    ctx: egui::Context,
) -> std::io::Result<(Sender<RenderJob>, Receiver<RenderOutcome>)> {
    let (job_tx, job_rx) = mpsc::channel();
    let (out_tx, out_rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("tethys-world-render".to_owned())
        .spawn(move || render_loop(&job_rx, &out_tx, &ctx))?;
    Ok((job_tx, out_rx))
}

fn render_loop(jobs: &Receiver<RenderJob>, out: &Sender<RenderOutcome>, ctx: &egui::Context) {
    let mut drawn: Option<Drawn> = None;
    while let Ok(first) = jobs.recv() {
        // The newest cell and profile reads of a batch win; tiles of an older
        // world or colouring are dropped.
        let batch: Vec<RenderJob> = std::iter::once(first).chain(jobs.try_iter()).collect();
        let last_cell = batch
            .iter()
            .rposition(|j| matches!(j, RenderJob::Cell { .. }));
        let last_profile = batch
            .iter()
            .rposition(|j| matches!(j, RenderJob::Profile { .. }));
        for (i, job) in batch.into_iter().enumerate() {
            let outcome = match job {
                RenderJob::Open {
                    generation,
                    files,
                    view,
                    opts,
                } => {
                    let result = guarded(|| open(&mut drawn, generation, files, view, &opts));
                    RenderOutcome::Opened { generation, result }
                }
                RenderJob::Restyle {
                    generation,
                    view,
                    opts,
                } => {
                    let result = match drawn.as_mut() {
                        Some(d) => guarded(|| restyle(d, generation, view, &opts)),
                        None => Err(message("no world to draw")),
                    };
                    RenderOutcome::Opened { generation, result }
                }
                RenderJob::Tile {
                    generation,
                    tile,
                    max_side,
                } => {
                    let Some(d) = drawn.as_mut().filter(|d| d.generation == generation) else {
                        continue;
                    };
                    let result = guarded(|| tile_image(d, tile, max_side));
                    RenderOutcome::Tile {
                        generation,
                        tile,
                        result,
                    }
                }
                RenderJob::Surface { generation, bounds } => {
                    let Some(d) = drawn.as_mut().filter(|d| d.generation == generation) else {
                        continue;
                    };
                    let result = guarded(|| world_surface(d, bounds));
                    RenderOutcome::Surface {
                        generation,
                        bounds,
                        result,
                    }
                }
                RenderJob::Cell { id, block } => {
                    if Some(i) != last_cell {
                        continue;
                    }
                    let result = match drawn.as_ref() {
                        Some(d) => guarded(|| {
                            read_world_cell(&d.files, &d.broad, block).map_err(|e| match e {
                                CellError::OutOfDomain { axis, message } => {
                                    FieldError::new(axis, message)
                                }
                                CellError::Internal(m) => self::message(&m),
                            })
                        }),
                        None => Err(message("no world to read")),
                    };
                    RenderOutcome::Cell { id, result }
                }
                RenderJob::Profile { id, a, b } => {
                    if Some(i) != last_profile {
                        continue;
                    }
                    let result = match drawn.as_mut() {
                        Some(d) => guarded(|| world_profile(d, a, b)),
                        None => Err(message("no world to read")),
                    };
                    RenderOutcome::Profile { id, result }
                }
            };
            if out.send(outcome).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    }
}

fn message(m: &str) -> FieldError {
    FieldError {
        field: None,
        message: m.to_owned(),
    }
}

fn engine(e: &EngineError) -> FieldError {
    message(&e.to_string())
}

fn guarded<T>(f: impl FnOnce() -> Result<T, FieldError>) -> Result<T, FieldError> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|p| {
        Err(message(&format!(
            "render panicked: {}",
            panic_text(p.as_ref())
        )))
    })
}

fn open(
    drawn: &mut Option<Drawn>,
    generation: u64,
    files: Arc<WorldFiles>,
    view: WorldView,
    opts: &RenderOpts,
) -> Result<Opened, FieldError> {
    *drawn = None;
    let layout = files.layout();
    let broad = files.load_broad_heights().map_err(|e| engine(&e))?;
    let placeholder = resolve_world_view(&layout, WorldView::default(), broad.as_grid(), opts)
        .map_err(|e| message(&e.to_string()))?;
    let mut d = Drawn {
        generation,
        files,
        layout: layout.clone(),
        broad,
        view: WorldView::default(),
        broad_layer: None,
        region_grid: None,
        resolved: placeholder,
        height_resolved: placeholder,
        heights: RegionCache::new("height"),
        layer: None,
    };
    d.style(view, opts)?;
    let resolved = d.resolved;
    *drawn = Some(d);
    Ok(Opened { layout, resolved })
}

fn restyle(
    d: &mut Drawn,
    generation: u64,
    view: WorldView,
    opts: &RenderOpts,
) -> Result<Opened, FieldError> {
    // The UI has moved to `generation` already: take it before the fallible
    // style so a failed restyle still answers that generation's tile jobs.
    d.generation = generation;
    d.style(view, opts)?;
    Ok(Opened {
        layout: d.layout.clone(),
        resolved: d.resolved,
    })
}

fn to_image(img: &Rgba) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &img.pixels)
}

fn tile_image(d: &mut Drawn, tile: TileId, max_side: u32) -> Result<egui::ColorImage, FieldError> {
    let img = match tile {
        TileId::Overview => {
            overview_over(&d.layout, d.grid(), max_side, d.broad_paint(), d.under())
        }
        TileId::Chunk(c) => {
            chunk_tile_over(&d.layout, d.grid(), c, max_side, d.broad_paint(), d.under())
        }
        TileId::Region(index) if d.view.stage == WorldStage::Broad => {
            broad_region_tile(&d.layout, d.grid(), index, d.broad_paint())
        }
        TileId::Region(index) => {
            let around = d.around(index);
            let not_built = || message(&format!("region ({}, {}) is not built", index.0, index.1));
            if let Some(cache) = d.layer.as_mut() {
                cache.ensure(&d.files, &around).map_err(|e| engine(&e))?;
                region_layer_tile(&d.layout, &cache.loaded, index, &d.resolved)
                    .ok_or_else(not_built)?
            } else {
                d.heights
                    .ensure(&d.files, &around)
                    .map_err(|e| engine(&e))?;
                if !d.heights.loaded.contains_key(&index) {
                    return Err(not_built());
                }
                let src = DetailSource::new(&d.layout, &d.broad, &d.heights.loaded);
                region_tile(&src, index, &d.resolved)
            }
        }
    };
    Ok(to_image(&img))
}

/// Large footprints use the broad map. Local footprints read at most nine
/// region cores, with the same broad fallback as the 2D detail tiles.
fn world_surface(d: &mut Drawn, [x0, z0, x1, z1]: [u32; 4]) -> Result<Surface, FieldError> {
    let size = [(x1 - x0 + 1) as usize, (z1 - z0 + 1) as usize];
    let metres = d.layout.detail_metres;
    let core = REGION_CORE_CELLS;
    let region_count = (x1 / core - x0 / core + 1) * (z1 / core - z0 / core + 1);
    if region_count > 9 {
        return Ok(Surface::sample(size, metres, |x, z| {
            d.broad
                .detail(i64::from(x0) + x as i64, i64::from(z0) + z as i64)
        }));
    }
    let mut want = BTreeSet::new();
    for z in z0 / core..=z1 / core {
        for x in x0 / core..=x1 / core {
            want.insert((x, z));
        }
    }
    d.heights.ensure(&d.files, &want).map_err(|e| engine(&e))?;
    let src = DetailSource::new(&d.layout, &d.broad, &d.heights.loaded);
    Ok(Surface::sample(size, metres, |x, z| {
        src.cell(i64::from(x0) + x as i64, i64::from(z0) + z as i64)
            .0
    }))
}

fn world_profile(d: &mut Drawn, a: (i64, i64), b: (i64, i64)) -> Result<Profile, FieldError> {
    // Every region the line passes and those around them, for the bilinear
    // reads across region edges.
    let mut want = BTreeSet::new();
    let n = 1024;
    for i in 0..=n {
        let t = |p: i64, q: i64| p + (q - p) * i / n;
        let index = d.region_of_block((t(a.0, b.0), t(a.1, b.1)));
        want.extend(d.around(index));
    }
    d.heights.ensure(&d.files, &want).map_err(|e| engine(&e))?;
    let src = DetailSource::new(&d.layout, &d.broad, &d.heights.loaded);
    Ok(read_world_profile(&src, a, b, &ColumnSettings::default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;
    use std::time::Duration;
    use tethys_engine::params::Overrides;

    fn config() -> WorldConfig {
        let mut overrides = Overrides::default();
        overrides
            .set("world_map.world_width_blocks", "100000")
            .unwrap();
        WorldConfig::resolve(1, &overrides).unwrap()
    }

    #[test]
    fn a_failure_during_creation_shows_the_error_panel_naming_the_stage() {
        // A cache root that is a file: the cache step cannot make the world's
        // directories.
        let file = std::env::temp_dir().join(format!("tethys-viewer-world-{}", std::process::id()));
        std::fs::write(&file, b"not a directory").unwrap();
        let events = StdMutex::new(Vec::new());
        let send = |e: SessionEvent| events.lock().unwrap().push(e);
        let cancel = AtomicBool::new(false);
        let Err((stage, message)) = create(&file, config(), &cancel, &send) else {
            panic!("creation under a file succeeded");
        };
        let _ = std::fs::remove_file(&file);
        assert_eq!(stage, "cache");

        let mut status = WorldStatus::new(Instant::now());
        for e in events.lock().unwrap().iter() {
            status.apply(e);
        }
        assert_eq!(status.stage, Some(0));
        status.apply(&SessionEvent::Failed { stage, message });
        assert!(!status.creating());
        let panel = status.error_panel().expect("an error panel");
        assert!(panel.contains("the cache stage"), "{panel}");
    }

    #[test]
    fn creation_cancelled_before_a_step_does_not_run_it() {
        let cancel = AtomicBool::new(true);
        let send = |_: SessionEvent| {};
        let dir = std::env::temp_dir().join(format!("tethys-viewer-cancel-{}", std::process::id()));
        assert!(matches!(create(&dir, config(), &cancel, &send), Ok(None)));
        assert!(!dir.exists());
    }

    /// Regions that build instantly into a scratch directory.
    struct Instant4(PathBuf);

    impl RegionJobs for Instant4 {
        fn side(&self) -> u32 {
            2
        }
        fn dir(&self) -> &Path {
            &self.0
        }
        fn cached(&self, _: (u32, u32)) -> bool {
            false
        }
        fn skipped(&self, _: (u32, u32)) -> bool {
            false
        }
        fn build(&self, index: (u32, u32)) -> Result<PathBuf, EngineError> {
            Ok(self.0.join(format!("r{}_{}", index.0, index.1)))
        }
    }

    #[test]
    fn a_low_disk_pause_shows_the_banner() {
        let dir = std::env::temp_dir().join(format!("tethys-viewer-pause-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let jobs = Instant4(dir.clone());
        let control = BuildControl::new((0, 0));
        // More free space than any disk has: the builder pauses at once.
        let opts = BuildOptions {
            workers: 1,
            min_free_bytes: u64::MAX,
            recheck: Duration::from_millis(20),
        };
        let (tx, rx) = mpsc::channel();
        let summary = std::thread::scope(|s| {
            let builder = s.spawn(|| {
                build(&jobs, &control, &opts, &|e| {
                    let _ = tx.send(e);
                })
            });
            let mut status = WorldStatus::new(Instant::now());
            loop {
                let e = rx.recv_timeout(Duration::from_secs(10)).expect("an event");
                status.apply(&e);
                if status.paused.is_some() {
                    break;
                }
            }
            let banner = status.low_disk_banner().expect("a banner");
            assert!(banner.contains("GiB free"), "{banner}");
            assert!(banner.contains("threshold"), "{banner}");
            assert!(banner.contains("tethys cache prune"), "{banner}");
            control.cancel();
            builder.join().unwrap()
        });
        let _ = std::fs::remove_dir_all(&dir);
        let summary = summary.unwrap();
        assert!(summary.cancelled);
        assert_eq!(summary.built, 0);
    }

    #[test]
    fn progress_counts_done_and_skipped_and_lists_failures() {
        let states = vec![
            RegionState::Done,
            RegionState::Skipped,
            RegionState::Building,
            RegionState::Failed("boom".to_owned()),
            RegionState::Queued,
            RegionState::Queued,
        ];
        let p = progress(&states, 3);
        assert_eq!((p.finished, p.total, p.building), (2, 6, 1));
        assert_eq!(p.failed, vec![((0, 1), "boom".to_owned())]);
    }
}
