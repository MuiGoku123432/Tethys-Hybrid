//! Finite-world mode: the whole world on one zoomable map. While the world is
//! created the map shows each step with the time spent and a cancel button;
//! then it draws the overview, broad chunks and region tiles by zoom, fades in
//! regions as the builder finishes them, keeps the builder's focus on the view,
//! and shows region states, overall progress and the low-disk banner. Every
//! engine and render call runs on the session and render threads.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui;
use tethys_engine::params::{DETAIL_CELL_BLOCKS, REGION_CORE_CELLS};
use tethys_engine::world::{BuildEvent, RegionState, WorldConfig};
use tethys_render::cell::WorldCellValues;
use tethys_render::profile::{Profile, VERTICAL_M_PER_BLOCK_DEFAULT, vertical_exaggeration};
use tethys_render::world::{Level, WorldFiles, WorldLayout, WorldStage, WorldView};
use tethys_render::{RenderOpts, Resolved};

use crate::app::panel::{cmap_combo, stepped_combo};
use crate::params::ParamForm;
use crate::terrain::{Camera, Surface};
use crate::view::random_seed;
use crate::worker::FieldError;
use crate::world::{
    RenderJob, RenderOutcome, STAGES, Session, SessionEvent, TileId, WorldStatus, progress,
    spawn_renderer,
};
use crate::{inspector, legend, section};

/// A region tile fades in over this long when it first appears.
const FADE: Duration = Duration::from_millis(300);
/// Tile renders in flight at once, so the newest view is served soon.
const IN_FLIGHT: usize = 3;
/// Textures kept beyond those on screen.
const REGION_TEXTURES: usize = 48;
const CHUNK_TEXTURES: usize = 16;
const WIDTH_FIELD: &str = "world_map.world_width_blocks";

struct RegionTex {
    tex: egui::TextureHandle,
    since: Instant,
}

/// The world on screen.
struct Shown {
    files: Arc<WorldFiles>,
    layout: Option<WorldLayout>,
    resolved: Option<Resolved>,
    /// Region files found in the cache when the world opened, for the time
    /// before the builder reports states.
    cached: Vec<bool>,
}

pub struct WorldApp {
    out: PathBuf,
    out_text: String,
    seed_text: String,
    seed_error: Option<String>,
    form: ParamForm,
    session: Option<Session>,
    status: WorldStatus,
    states: Vec<RegionState>,
    polled: Option<Instant>,
    jobs: Sender<RenderJob>,
    outcomes: Receiver<RenderOutcome>,
    generation: u64,
    shown: Option<Shown>,
    overview: Option<egui::TextureHandle>,
    chunks: BTreeMap<(u32, u32), egui::TextureHandle>,
    regions: BTreeMap<(u32, u32), RegionTex>,
    /// Tiles on screen that must be drawn again (a neighbour was built).
    stale: BTreeSet<TileId>,
    in_flight: BTreeSet<TileId>,
    /// Tiles whose render failed in this generation; not asked for again
    /// until the next restyle, reopen or region build.
    failed: BTreeSet<TileId>,
    scene_rect: egui::Rect,
    /// None in atlas mode. While a snapshot is queued, retain its bounds so
    /// a newer world or render generation cannot leave a stale preview open.
    terrain_bounds: Option<[u32; 4]>,
    terrain_surface: Option<Result<Surface, FieldError>>,
    terrain_camera: Camera,
    opts: RenderOpts,
    /// The stage and layer the map shows.
    view: WorldView,
    overlay: bool,
    /// Heights shown as Minecraft block y beside metres (display only).
    block_units: bool,
    max_side: u32,
    focus: Option<(i64, i64)>,
    hover: Option<(i64, i64)>,
    next_id: u64,
    selected: Option<(i64, i64)>,
    latest_cell: u64,
    inspected: Option<Result<WorldCellValues, FieldError>>,
    cell_loading: bool,
    section_tool: bool,
    section_drag: Option<(egui::Pos2, egui::Pos2)>,
    latest_profile: u64,
    section: Option<Result<Profile, FieldError>>,
    error: Option<String>,
    worker_stopped: bool,
}

impl WorldApp {
    pub fn new(
        ctx: egui::Context,
        seed: u64,
        width: Option<i64>,
        out: PathBuf,
    ) -> std::io::Result<WorldApp> {
        ctx.set_visuals(egui::Visuals::dark());
        let mut form = ParamForm::for_world().map_err(std::io::Error::other)?;
        if let Some(width) = width {
            form.edit(WIDTH_FIELD, &width.to_string());
        }
        let out_text = std::path::absolute(&out)
            .unwrap_or_else(|_| out.clone())
            .display()
            .to_string();
        let (jobs, outcomes) = spawn_renderer(ctx.clone())?;
        let mut app = WorldApp {
            out,
            out_text,
            seed_text: seed.to_string(),
            seed_error: None,
            form,
            session: None,
            status: WorldStatus::new(Instant::now()),
            states: Vec::new(),
            polled: None,
            jobs,
            outcomes,
            generation: 0,
            shown: None,
            overview: None,
            chunks: BTreeMap::new(),
            regions: BTreeMap::new(),
            stale: BTreeSet::new(),
            in_flight: BTreeSet::new(),
            failed: BTreeSet::new(),
            scene_rect: egui::Rect::ZERO,
            terrain_bounds: None,
            terrain_surface: None,
            terrain_camera: Camera::default(),
            opts: RenderOpts {
                cmap: None,
                range: None,
                log: false,
                hillshade: true,
            },
            view: WorldView::default(),
            overlay: true,
            max_side: 2048,
            focus: None,
            hover: None,
            next_id: 0,
            selected: None,
            latest_cell: 0,
            inspected: None,
            cell_loading: false,
            section_tool: false,
            block_units: false,
            section_drag: None,
            latest_profile: 0,
            section: None,
            error: None,
            worker_stopped: false,
        };
        app.open(&ctx);
        Ok(app)
    }

    /// Opens the world of the seed field and parameter form: creates it, or
    /// shows it from the cache, and builds its regions.
    fn open(&mut self, ctx: &egui::Context) {
        self.seed_error = None;
        self.error = None;
        self.form.clear_errors();
        let text = self.seed_text.trim();
        let seed = match text.parse::<u64>() {
            Ok(seed) if text.bytes().all(|b| b.is_ascii_digit()) => seed,
            _ => {
                self.seed_error = Some(format!("expected a decimal u64, got {text:?}"));
                return;
            }
        };
        let overrides = match self.form.overrides() {
            Ok((overrides, _)) => overrides,
            Err(e) => return self.form.place_error(e),
        };
        let config = match WorldConfig::resolve(seed, &overrides) {
            Ok(config) => config,
            Err(e) => {
                let field = match &e {
                    tethys_engine::pipeline::EngineError::Param(p) => Some(p.clone()),
                    _ => None,
                };
                match field {
                    Some(p) if self.form.owns(&p.field) => self.form.place_error(p),
                    _ => self.error = Some(e.to_string()),
                }
                return;
            }
        };
        let previous = self.session.take().and_then(Session::stop);
        match Session::start(ctx.clone(), self.out.clone(), config, previous) {
            Ok(session) => self.session = Some(session),
            Err(e) => self.error = Some(format!("cannot start the world thread: {e}")),
        }
        self.status = WorldStatus::new(Instant::now());
        self.states.clear();
        self.shown = None;
        self.clear_tiles();
        self.selected = None;
        self.inspected = None;
        self.section = None;
        self.section_drag = None;
        self.scene_rect = egui::Rect::ZERO;
        self.focus = None;
    }

    fn clear_tiles(&mut self) {
        self.terrain_bounds = None;
        self.terrain_surface = None;
        self.generation += 1;
        self.overview = None;
        self.chunks.clear();
        self.regions.clear();
        self.stale.clear();
        self.in_flight.clear();
        self.failed.clear();
    }

    fn send(&mut self, job: RenderJob) {
        if self.jobs.send(job).is_err() {
            self.worker_stopped = true;
        }
    }

    /// New colours or layer: every tile is drawn again; the old ones stay
    /// until then. A stage change drops the region tiles that the new stage
    /// does not draw.
    fn restyle(&mut self, stage_changed: bool) {
        if self.shown.is_none() {
            return;
        }
        if stage_changed {
            let gone: Vec<(u32, u32)> = self
                .regions
                .keys()
                .copied()
                .filter(|&r| !self.draws_region(r))
                .collect();
            for r in gone {
                self.regions.remove(&r);
            }
        }
        self.generation += 1;
        self.in_flight.clear();
        self.failed.clear();
        self.stale.insert(TileId::Overview);
        self.stale
            .extend(self.chunks.keys().map(|&c| TileId::Chunk(c)));
        self.stale
            .extend(self.regions.keys().map(|&r| TileId::Region(r)));
        let job = RenderJob::Restyle {
            generation: self.generation,
            view: self.view,
            opts: self.opts,
        };
        self.send(job);
    }

    fn on_session(&mut self, e: SessionEvent) {
        self.status.apply(&e);
        match e {
            SessionEvent::Ready { files, .. } => {
                let side = files.spec.geometry.regions_per_side();
                let cached = (0..side * side)
                    .map(|i| files.region_built((i % side, i / side)))
                    .collect();
                self.clear_tiles();
                self.shown = Some(Shown {
                    files: Arc::clone(&files),
                    layout: None,
                    resolved: None,
                    cached,
                });
                let job = RenderJob::Open {
                    generation: self.generation,
                    files,
                    view: self.view,
                    opts: self.opts,
                };
                self.send(job);
            }
            SessionEvent::Build(BuildEvent::Built { index, .. }) => {
                self.failed.clear();
                // Its neighbours' aprons came from the broad pass: draw them again.
                for dz in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let (x, z) = (i64::from(index.0) + dx, i64::from(index.1) + dz);
                        if x < 0 || z < 0 {
                            continue;
                        }
                        let n = (x as u32, z as u32);
                        if n != index && self.regions.contains_key(&n) {
                            self.stale.insert(TileId::Region(n));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn on_render(&mut self, ctx: &egui::Context, o: RenderOutcome) {
        let opts = egui::TextureOptions {
            magnification: egui::TextureFilter::Nearest,
            minification: egui::TextureFilter::Linear,
            ..egui::TextureOptions::NEAREST
        };
        match o {
            RenderOutcome::Opened { generation, result } => {
                if generation != self.generation {
                    return;
                }
                match result {
                    Ok(opened) => {
                        if let Some(s) = &mut self.shown {
                            if s.layout.is_none() {
                                let n = opened.layout.detail_cells as f32;
                                self.scene_rect =
                                    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(n, n));
                            }
                            s.layout = Some(opened.layout);
                            s.resolved = Some(opened.resolved);
                        }
                    }
                    Err(e) => self.error = Some(e.message),
                }
            }
            RenderOutcome::Tile {
                generation,
                tile,
                result,
            } => {
                if generation != self.generation {
                    return;
                }
                self.in_flight.remove(&tile);
                self.stale.remove(&tile);
                let image = match result {
                    Ok(image) => image,
                    Err(e) => {
                        self.error = Some(e.message);
                        self.failed.insert(tile);
                        return;
                    }
                };
                match tile {
                    TileId::Overview => {
                        self.overview = Some(ctx.load_texture("world-overview", image, opts));
                    }
                    TileId::Chunk(c) => {
                        let tex = ctx.load_texture(format!("chunk-{}-{}", c.0, c.1), image, opts);
                        self.chunks.insert(c, tex);
                    }
                    TileId::Region(r) => {
                        let since = self
                            .regions
                            .get(&r)
                            .map_or_else(Instant::now, |old| old.since);
                        let tex = ctx.load_texture(format!("region-{}-{}", r.0, r.1), image, opts);
                        self.regions.insert(r, RegionTex { tex, since });
                    }
                }
            }
            RenderOutcome::Surface {
                generation,
                bounds,
                result,
            } => {
                if generation == self.generation && self.terrain_bounds == Some(bounds) {
                    self.terrain_surface = Some(result);
                }
            }
            RenderOutcome::Cell { id, result } => {
                if id == self.latest_cell {
                    self.cell_loading = false;
                    self.inspected = Some(result);
                }
            }
            RenderOutcome::Profile { id, result } => {
                if id == self.latest_profile {
                    self.section = Some(result);
                }
            }
        }
    }

    fn region_done(&self, index: (u32, u32)) -> bool {
        let Some(s) = &self.shown else { return false };
        let side = s.files.spec.geometry.regions_per_side();
        let i = (index.1 * side + index.0) as usize;
        match self.states.get(i) {
            Some(state) => *state == RegionState::Done,
            None => s.cached.get(i).copied().unwrap_or(false),
        }
    }

    /// Whether the map draws a detail tile for region `index`: every region
    /// for a broad layer, built ones for a region layer.
    fn draws_region(&self, index: (u32, u32)) -> bool {
        self.view.stage == WorldStage::Broad || self.region_done(index)
    }

    fn request_cell(&mut self, block: (i64, i64)) {
        self.next_id += 1;
        self.latest_cell = self.next_id;
        self.selected = Some(block);
        self.cell_loading = true;
        let job = RenderJob::Cell {
            id: self.latest_cell,
            block,
        };
        self.send(job);
    }

    fn request_profile(&mut self, a: egui::Pos2, b: egui::Pos2) {
        self.next_id += 1;
        self.latest_profile = self.next_id;
        let job = RenderJob::Profile {
            id: self.latest_profile,
            a: block_of(a),
            b: block_of(b),
        };
        self.send(job);
    }

    fn panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("World");
        egui::Grid::new("world").num_columns(2).show(ui, |ui| {
            ui.label("seed");
            ui.text_edit_singleline(&mut self.seed_text);
            ui.end_row();
        });
        if let Some(e) = &self.seed_error {
            ui.colored_label(ui.visuals().error_fg_color, egui::RichText::new(e).small());
        }
        ui.horizontal(|ui| {
            if ui
                .button("Open")
                .on_hover_text("Create this world, or show it from the cache.")
                .clicked()
            {
                self.open(ui.ctx());
            }
            if ui.button("Random seed").clicked() {
                self.seed_text = random_seed().to_string();
                self.open(ui.ctx());
            }
        });
        ui.separator();
        if self.terrain_bounds.is_none() {
            ui.heading("Display");
            let (restyle, stage_changed) = self.layer_controls(ui);
            let restyle = ui.checkbox(&mut self.opts.hillshade, "hillshade").changed() || restyle;
            ui.checkbox(&mut self.overlay, "region states");
            ui.checkbox(&mut self.block_units, "Minecraft units")
            .on_hover_text("Show heights as block y (25 m blocks, 5 m per block up, sea at y 64, floor y -512).");
            if self.overlay {
                ui.label(
                egui::RichText::new(
                    "grey: queued · yellow: building · red: failed · blue: ocean-only (broad pass)",
                )
                .small(),
            );
            }
            if restyle {
                self.restyle(stage_changed);
            }
            ui.horizontal(|ui| {
                ui.toggle_value(&mut self.section_tool, "Cross-section")
                    .on_hover_text("Drag on the map to draw a profile (or hold Shift).");
            });
            ui.separator();
        }
        self.progress_group(ui);
        ui.separator();
        egui::CollapsingHeader::new("Parameters").show(ui, |ui| {
            ui.label(
                egui::RichText::new("Applied with Open. The width snaps to whole regions.").small(),
            );
            self.form.ui(ui);
        });
    }

    /// The stage, layer and colour map dropdowns. Returns whether the map
    /// must be drawn again and whether the stage changed.
    fn layer_controls(&mut self, ui: &mut egui::Ui) -> (bool, bool) {
        ui.label("stage");
        let mut stage = WorldStage::ALL
            .iter()
            .position(|s| *s == self.view.stage)
            .unwrap_or(0);
        let names = WorldStage::ALL.map(WorldStage::name);
        let stage_changed = stepped_combo(ui, "world-stage", &mut stage, &names);
        if stage_changed {
            self.view = self.view.with_stage(WorldStage::ALL[stage]);
        }
        ui.label("layer");
        let mut layer = self.view.layer;
        let names: Vec<&str> = self.view.stage.layers().iter().map(|l| l.name).collect();
        let layer_changed = stepped_combo(ui, "world-layer", &mut layer, &names);
        if layer_changed {
            self.view = WorldView::new(self.view.stage, layer);
        }
        if stage_changed || layer_changed {
            // A new layer starts from its own default colours.
            self.opts.cmap = None;
        }
        ui.label(egui::RichText::new(self.view.spec().meaning).small().weak());
        if self.view.region_layer().is_some() {
            ui.label(
                egui::RichText::new("Grey: region not built yet (broad height shown).").small(),
            );
        }
        ui.label("colour");
        let cmap_changed = cmap_combo(ui, "world-cmap", &mut self.opts.cmap);
        (
            stage_changed || layer_changed || cmap_changed,
            stage_changed,
        )
    }

    fn progress_group(&self, ui: &mut egui::Ui) {
        ui.heading("Regions");
        let Some(s) = &self.shown else {
            ui.label("waiting for the world");
            return;
        };
        let side = s.files.spec.geometry.regions_per_side();
        ui.label(format!(
            "{} blocks a side, {side} x {side} regions",
            s.files.spec.geometry.playable_blocks
        ));
        if self.states.is_empty() {
            let cached = s.cached.iter().filter(|c| **c).count();
            ui.label(format!(
                "{cached} regions cached; the builder starts once the world history is ready"
            ));
            return;
        }
        let p = progress(&self.states, side);
        let fraction = p.finished as f32 / p.total.max(1) as f32;
        ui.add(
            egui::ProgressBar::new(fraction)
                .show_percentage()
                .text(format!("{} of {} done or ocean-only", p.finished, p.total)),
        );
        if p.building > 0 {
            ui.label(format!("{} building", p.building));
        }
        if !p.failed.is_empty() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("{} failed:", p.failed.len()),
            );
            for ((x, z), e) in &p.failed {
                ui.label(egui::RichText::new(format!("({x}, {z}): {e}")).small());
            }
        }
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.worker_stopped {
                ui.colored_label(ui.visuals().error_fg_color, "render thread stopped");
            }
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            if self.status.ready && self.status.creating() {
                ui.spinner();
                ui.label("recreating the world history to build the remaining regions…");
            }
            if let Some(reason) = &self.status.space_unknown {
                ui.label(format!("free space not checked: {reason}"));
            }
            if let (Some(s), Some(layout)) = (
                &self.shown,
                self.shown.as_ref().and_then(|s| s.layout.as_ref()),
            ) {
                let ppc = ui.ctx().content_rect().width() / self.scene_rect.width().max(1.0);
                let level = match layout.level(ppc, self.max_side) {
                    Level::Overview => "overview",
                    Level::Broad => "broad pass, 800 m",
                    Level::Region => "regions, 400 m",
                };
                ui.label(format!("seed {} · {level}", s.files.spec.seed));
            }
            if let Some((x, z)) = self.hover {
                ui.label(format!("block ({x}, {z})"));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.weak(format!("cache: {}", self.out_text));
            });
        });
    }

    /// The creation panel: each step with the time spent, a stage-level bar and
    /// a cancel button; or the error panel naming the failing step.
    fn creation(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.25);
            if let Some(text) = self.status.error_panel() {
                ui.heading("World creation failed");
                ui.colored_label(ui.visuals().error_fg_color, text);
                ui.label("Change the seed or parameters and press Open to try again.");
                return;
            }
            if self.status.cancelled {
                ui.heading("World creation cancelled");
                ui.label("Press Open to start again.");
                return;
            }
            ui.heading("Creating the world");
            let elapsed = self.status.started.map_or(0, |t| t.elapsed().as_secs());
            for (i, name) in STAGES.iter().enumerate() {
                let mark = match self.status.stage {
                    Some(s) if s > i => "done",
                    Some(s) if s == i => "running",
                    _ => "",
                };
                ui.label(format!("{name} {mark}"));
            }
            ui.add(
                egui::ProgressBar::new(self.status.stage_fraction())
                    .desired_width(320.0)
                    .text(format!("{elapsed} s")),
            );
            ui.label(
                egui::RichText::new(
                    "Tectonics takes most of the time: about a minute at 98,304 blocks, \
                     about 5 minutes at the default width.",
                )
                .small(),
            );
            if ui.button("Cancel").clicked()
                && let Some(s) = &self.session
            {
                s.cancel();
            }
        });
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }

    fn request_surface(&mut self, n: u32) {
        let last = (n - 1) as f32;
        let axis = |lo: f32, hi: f32| {
            let start = lo.floor().clamp(0.0, last - 1.0) as u32;
            let end = (hi.ceil() - 1.0).clamp(start as f32 + 1.0, last) as u32;
            (start, end)
        };
        let (x0, x1) = axis(self.scene_rect.left(), self.scene_rect.right());
        let (z0, z1) = axis(self.scene_rect.top(), self.scene_rect.bottom());
        let bounds = [x0, z0, x1, z1];
        self.terrain_bounds = Some(bounds);
        self.terrain_surface = None;
        self.send(RenderJob::Surface {
            generation: self.generation,
            bounds,
        });
    }

    fn map(&mut self, ui: &mut egui::Ui) {
        if let Some(banner) = self.status.low_disk_banner() {
            ui.colored_label(ui.visuals().warn_fg_color, banner);
        }
        let layout = self.shown.as_ref().and_then(|s| s.layout.clone());
        let Some(layout) = layout else {
            if self.status.ready {
                ui.centered_and_justified(|ui| ui.spinner());
            } else {
                self.creation(ui);
            }
            return;
        };
        let n = layout.detail_cells as f32;
        let world = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(n, n));
        let ppc = ui.available_width() / self.scene_rect.width().max(1.0);
        let level = layout.level(ppc, self.max_side);
        let view = self.scene_rect.intersect(world);
        let now = Instant::now();
        let (draw, wanted) = self.plan(&layout, level, view, now);
        let tool = self.section_tool || ui.input(|i| i.modifiers.shift);
        let pan = if tool {
            egui::DragPanButtons::SECONDARY | egui::DragPanButtons::MIDDLE
        } else {
            egui::DragPanButtons::all()
        };
        let px = self.scene_rect.width() / ui.available_width().max(1.0);
        let overlay = self.overlay.then(|| self.overlay_rects(&layout, view));
        let line = self.section_drag;
        let resp = egui::Scene::new()
            .zoom_range(0.01..=64.0)
            .max_inner_size(world.size())
            .scroll_zooms(true)
            .drag_pan_buttons(pan)
            .show(ui, &mut self.scene_rect, |ui| {
                let painter = ui.painter();
                for (id, rect, uv, tint) in &draw {
                    painter.image(*id, *rect, *uv, *tint);
                }
                for (rect, colour, fill) in overlay.iter().flatten() {
                    if *fill {
                        painter.rect_filled(*rect, 0.0, colour.gamma_multiply(0.25));
                    }
                    painter.rect_stroke(*rect, 0.0, (2.0 * px, *colour), egui::StrokeKind::Inside);
                }
                if let Some((a, b)) = line {
                    painter.line_segment([a, b], (2.0 * px, egui::Color32::from_rgb(255, 80, 40)));
                }
            })
            .response;
        if draw.iter().any(|d| d.3.a() < 255) {
            ui.ctx().request_repaint();
        }
        for tile in wanted {
            if self.in_flight.len() >= IN_FLIGHT {
                break;
            }
            if self.failed.contains(&tile) {
                continue;
            }
            if self.in_flight.insert(tile) {
                let job = RenderJob::Tile {
                    generation: self.generation,
                    tile,
                    max_side: self.max_side,
                };
                self.send(job);
            }
        }
        self.evict(&layout, view);
        // The builder takes the region nearest the middle of the view next.
        let c = view.center();
        let focus = block_of(c);
        if self.focus != Some(focus)
            && let Some(s) = &self.session
        {
            s.control.set_focus(focus);
            self.focus = Some(focus);
        }
        self.hover = resp
            .hover_pos()
            .filter(|p| world.contains(*p))
            .map(block_of);
        if tool {
            let primary = egui::PointerButton::Primary;
            if resp.drag_started_by(primary)
                && let Some(p) = resp.interact_pointer_pos()
            {
                self.section_drag = Some((p, p));
            } else if resp.dragged_by(primary)
                && let (Some(p), Some((a, _))) = (resp.interact_pointer_pos(), self.section_drag)
            {
                self.section_drag = Some((a, p));
            }
            if resp.drag_stopped_by(primary)
                && let Some((a, b)) = self.section_drag
            {
                self.request_profile(a, b);
            }
        }
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos().filter(|p| world.contains(*p))
        {
            self.request_cell(block_of(p));
        }
    }

    /// What to draw this frame, back to front, and the tiles to request,
    /// most wanted first: the overview, then chunks and regions in view
    /// nearest its middle (missing ones before stale ones).
    #[allow(clippy::type_complexity)]
    fn plan(
        &self,
        layout: &WorldLayout,
        level: Level,
        view: egui::Rect,
        now: Instant,
    ) -> (
        Vec<(egui::TextureId, egui::Rect, egui::Rect, egui::Color32)>,
        Vec<TileId>,
    ) {
        let mut draw = Vec::new();
        let mut missing = Vec::new();
        let mut stale = Vec::new();
        let full = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        match &self.overview {
            Some(tex) => {
                let side = layout.overview_side(self.max_side)
                    * layout.overview_factor(self.max_side)
                    * layout.per;
                let rect = egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(side as f32, side as f32),
                );
                draw.push((tex.id(), rect, full, egui::Color32::WHITE));
                if self.stale.contains(&TileId::Overview) {
                    stale.push(TileId::Overview);
                }
            }
            None => missing.push(TileId::Overview),
        }
        let centre = view.center();
        let by_distance = |rect: egui::Rect| (rect.center() - centre).length();
        if level >= Level::Broad {
            let per = layout.per as f32;
            let mut chunks = Vec::new();
            let side = layout.chunks_per_side(self.max_side);
            for cz in 0..side {
                for cx in 0..side {
                    let (x0, z0, w, h) = layout.chunk_rect((cx, cz), self.max_side);
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(x0 as f32 * per, z0 as f32 * per),
                        egui::vec2(w as f32 * per, h as f32 * per),
                    );
                    if rect.intersects(view) {
                        chunks.push(((cx, cz), rect, inset(w + 2, h + 2)));
                    }
                }
            }
            chunks.sort_by(|a, b| by_distance(a.1).total_cmp(&by_distance(b.1)));
            for (c, rect, uv) in chunks {
                match self.chunks.get(&c) {
                    Some(tex) => {
                        draw.push((tex.id(), rect, uv, egui::Color32::WHITE));
                        if self.stale.contains(&TileId::Chunk(c)) {
                            stale.push(TileId::Chunk(c));
                        }
                    }
                    None => missing.push(TileId::Chunk(c)),
                }
            }
        }
        if level == Level::Region {
            let core = REGION_CORE_CELLS as f32;
            let mut regions = Vec::new();
            for z in 0..layout.regions_per_side {
                for x in 0..layout.regions_per_side {
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(x as f32 * core, z as f32 * core),
                        egui::vec2(core, core),
                    );
                    if rect.intersects(view) && self.draws_region((x, z)) {
                        regions.push(((x, z), rect));
                    }
                }
            }
            regions.sort_by(|a, b| by_distance(a.1).total_cmp(&by_distance(b.1)));
            let uv = inset(REGION_CORE_CELLS + 2, REGION_CORE_CELLS + 2);
            for (r, rect) in regions {
                match self.regions.get(&r) {
                    Some(t) => {
                        let fade = (now - t.since).as_secs_f32() / FADE.as_secs_f32();
                        let tint = egui::Color32::WHITE.gamma_multiply(fade.min(1.0));
                        draw.push((t.tex.id(), rect, uv, tint));
                        if self.stale.contains(&TileId::Region(r)) {
                            stale.push(TileId::Region(r));
                        }
                    }
                    None => missing.push(TileId::Region(r)),
                }
            }
        }
        missing.extend(stale);
        (draw, missing)
    }

    /// Outlines for regions in view by state (done regions get none).
    fn overlay_rects(
        &self,
        layout: &WorldLayout,
        view: egui::Rect,
    ) -> Vec<(egui::Rect, egui::Color32, bool)> {
        let core = REGION_CORE_CELLS as f32;
        let side = layout.regions_per_side;
        let mut out = Vec::new();
        for (i, state) in self.states.iter().enumerate() {
            let (x, z) = (i as u32 % side, i as u32 / side);
            let rect = egui::Rect::from_min_size(
                egui::pos2(x as f32 * core, z as f32 * core),
                egui::vec2(core, core),
            );
            if !rect.intersects(view) {
                continue;
            }
            let style = match state {
                RegionState::Queued => Some((egui::Color32::from_gray(150), true)),
                RegionState::Building => Some((egui::Color32::from_rgb(240, 200, 40), true)),
                RegionState::Failed(_) => Some((egui::Color32::from_rgb(230, 50, 50), true)),
                RegionState::Skipped => Some((egui::Color32::from_rgb(70, 120, 220), false)),
                RegionState::Done => None,
            };
            if let Some((colour, fill)) = style {
                out.push((rect, colour, fill));
            }
        }
        out
    }

    /// Drops textures off screen beyond the budgets, farthest first.
    fn evict(&mut self, layout: &WorldLayout, view: egui::Rect) {
        let centre = view.center();
        let core = REGION_CORE_CELLS as f32;
        let region_centre =
            |(x, z): (u32, u32)| egui::pos2((x as f32 + 0.5) * core, (z as f32 + 0.5) * core);
        if self.regions.len() > REGION_TEXTURES {
            let mut far: Vec<_> = self
                .regions
                .keys()
                .map(|&r| ((region_centre(r) - centre).length(), r))
                .collect();
            far.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (_, r) in far.into_iter().take(self.regions.len() - REGION_TEXTURES) {
                self.regions.remove(&r);
                self.stale.remove(&TileId::Region(r));
            }
        }
        if self.chunks.len() > CHUNK_TEXTURES {
            let per = layout.per as f32;
            let mut far: Vec<_> = self
                .chunks
                .keys()
                .map(|&c| {
                    let (x0, z0, w, h) = layout.chunk_rect(c, self.max_side);
                    let mid = egui::pos2(
                        (x0 as f32 + w as f32 / 2.0) * per,
                        (z0 as f32 + h as f32 / 2.0) * per,
                    );
                    ((mid - centre).length(), c)
                })
                .collect();
            far.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (_, c) in far.into_iter().take(self.chunks.len() - CHUNK_TEXTURES) {
                self.chunks.remove(&c);
                self.stale.remove(&TileId::Chunk(c));
            }
        }
    }
}

/// The UV rectangle that leaves out a one-texel apron of a `w` x `h` texture.
fn inset(w: u32, h: u32) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(1.0 / w as f32, 1.0 / h as f32),
        egui::pos2(1.0 - 1.0 / w as f32, 1.0 - 1.0 / h as f32),
    )
}

/// The playable block under scene point `p` (scene units are detail cells).
fn block_of(p: egui::Pos2) -> (i64, i64) {
    let b = |v: f32| (f64::from(v) * DETAIL_CELL_BLOCKS as f64).floor() as i64;
    (b(p.x), b(p.y))
}

impl eframe::App for WorldApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut events = Vec::new();
        if let Some(s) = &self.session {
            events.extend(s.events.try_iter());
        }
        for e in events {
            self.on_session(e);
        }
        loop {
            match self.outcomes.try_recv() {
                Ok(o) => self.on_render(ctx, o),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.worker_stopped = true;
                    break;
                }
            }
        }
        // Region states for the overlay and progress, a few times a second.
        if let Some(s) = &self.session
            && self
                .polled
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(200))
        {
            self.states = s.control.states();
            self.polled = Some(Instant::now());
            if self.status.created && self.status.build_done.is_none() {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
        self.max_side = ctx.input(|i| i.max_texture_side) as u32;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        if self.terrain_bounds.is_none()
            && let Some(result) = &self.section
        {
            let metres = result.as_ref().map_or(400.0, |p| p.metres_per_cell);
            let exaggeration =
                vertical_exaggeration(metres, DETAIL_CELL_BLOCKS, VERTICAL_M_PER_BLOCK_DEFAULT);
            egui::Panel::bottom("section")
                .resizable(true)
                .default_size(220.0)
                .show(ui, |ui| {
                    section::show(ui, result, exaggeration, self.block_units)
                });
        }
        egui::Panel::left("controls")
            .resizable(true)
            .default_size(300.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.panel(ui));
            });
        if self.shown.is_some() && self.terrain_bounds.is_none() {
            egui::Panel::right("inspector")
                .resizable(true)
                .default_size(300.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        if let Some(r) = self.shown.as_ref().and_then(|s| s.resolved.as_ref()) {
                            legend::show(ui, r, self.view.spec(), self.view.stage.name());
                        }
                        inspector::show_world(
                            ui,
                            self.selected,
                            self.inspected.as_ref(),
                            self.cell_loading,
                            self.block_units,
                            (self.view.stage.name(), self.view.spec().name),
                        );
                    });
                });
        }
        egui::CentralPanel::default().show(ui, |ui| {
            let Some(layout) = self.shown.as_ref().and_then(|s| s.layout.as_ref()) else {
                self.map(ui);
                return;
            };
            let n = layout.detail_cells;
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(self.terrain_bounds.is_none(), "Map")
                    .clicked()
                {
                    self.terrain_bounds = None;
                    self.terrain_surface = None;
                }
                if ui
                    .selectable_label(self.terrain_bounds.is_some(), "3D relief")
                    .on_hover_text("Orbit the elevations inside the current map viewport.")
                    .clicked()
                {
                    self.request_surface(n);
                }
                if self.terrain_bounds.is_none() && ui.button("Fit world").clicked() {
                    self.scene_rect =
                        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(n as f32));
                }
            });
            if self.terrain_bounds.is_some() {
                self.terrain_camera.toolbar(ui);
                match &self.terrain_surface {
                    Some(Ok(surface)) => {
                        self.terrain_camera.draw(ui, surface, None, surface.range())
                    }
                    Some(Err(e)) => {
                        ui.colored_label(ui.visuals().error_fg_color, &e.message);
                    }
                    None => {
                        ui.spinner();
                    }
                }
            } else {
                self.map(ui);
            }
        });
    }
}
