//! The eframe app: state, worker outcomes, the pan/zoom map and the status bar (the
//! left panel is in `app/panel.rs`). Every engine and render call happens on the
//! worker; this side only sends jobs and shows results.

pub(crate) mod panel;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

use eframe::egui;
use tethys_engine::params::ParamError;
use tethys_engine::pipeline::LayerSpec;
use tethys_render::Resolved;
use tethys_render::cell::CellValues;
use tethys_render::profile::{Profile, VERTICAL_M_PER_BLOCK_DEFAULT, vertical_exaggeration};
use tethys_render::view::View;

use crate::params::ParamForm;
use crate::view::{Controls, agent_url, cell_at, next_scene_rect, render_command};
use crate::worker::{self, CellJob, FieldError, Frame, Job, Outcome, ProfileJob, ViewJob, gen_key};
use crate::{inspector, legend, section};

/// Errors whose field names one of these controls are shown under it.
const CONTROL_FIELDS: [&str; 7] = ["seed", "k", "stage", "layer", "min", "max", "log"];

/// The map metadata kept after its image went to the GPU.
struct Shown {
    view: View,
    size: [usize; 2],
    resolved: Resolved,
    spec: &'static LayerSpec,
    stage: &'static str,
    metres_per_cell: f64,
    blocks_per_cell: i64,
    elapsed_ms: u128,
}

pub struct App {
    jobs: Sender<Job>,
    outcomes: Receiver<Outcome>,
    next_id: u64,
    /// Id of the newest view request, and of the one the map currently shows.
    latest: u64,
    applied: u64,
    /// The view of the newest request; it moves into `shown` with its frame.
    pending: Option<View>,
    /// Id of the newest cell request, and of the one the inspector shows.
    latest_cell: u64,
    applied_cell: u64,
    selected: Option<(u32, u32)>,
    inspected: Option<Result<CellValues, FieldError>>,
    hover: Option<(u32, u32)>,
    /// The cross-section line (D-25) in scene (cell) coordinates, start and end.
    section_drag: Option<(egui::Pos2, egui::Pos2)>,
    section: Option<Result<Profile, FieldError>>,
    /// Id of the newest profile request, and of the one the section panel shows.
    latest_profile: u64,
    applied_profile: u64,
    /// The explicit cross-section tool switch; holding Shift also enables the tool.
    section_tool: bool,
    /// D-18 vertical scale (metres per block), display only: it sets the profile
    /// aspect and never reaches the worker or `WorldParams` (ENG-03).
    vertical_m_per_block: f64,
    controls: Controls,
    /// Seed, k and overrides of the last Regenerate (the fields apply only on
    /// Regenerate).
    seed: u64,
    k: (i32, i32),
    overrides_flat: Vec<(String, String)>,
    form: ParamForm,
    field_errors: BTreeMap<String, String>,
    shown: Option<Shown>,
    tex: Option<egui::TextureHandle>,
    scene_rect: egui::Rect,
    error: Option<String>,
    worker_stopped: bool,
    cache: PathBuf,
    cache_text: String,
    agent_port: u16,
    /// The text last put on the clipboard.
    copied: Option<String>,
}

impl App {
    pub fn new(
        ctx: egui::Context,
        seed: u64,
        k: (i32, i32),
        cache: PathBuf,
        agent_port: u16,
    ) -> std::io::Result<App> {
        ctx.set_visuals(egui::Visuals::dark());
        let form = ParamForm::from_defaults().map_err(std::io::Error::other)?;
        let cache_text = std::path::absolute(&cache)
            .unwrap_or_else(|_| cache.clone())
            .display()
            .to_string();
        let (jobs, outcomes) = worker::spawn(ctx, cache.clone())?;
        let mut app = App {
            jobs,
            outcomes,
            next_id: 0,
            latest: 0,
            applied: 0,
            pending: None,
            latest_cell: 0,
            applied_cell: 0,
            selected: None,
            inspected: None,
            hover: None,
            section_drag: None,
            section: None,
            latest_profile: 0,
            applied_profile: 0,
            section_tool: false,
            vertical_m_per_block: VERTICAL_M_PER_BLOCK_DEFAULT,
            controls: Controls::new(seed, k),
            seed,
            k,
            overrides_flat: Vec::new(),
            form,
            field_errors: BTreeMap::new(),
            shown: None,
            tex: None,
            scene_rect: egui::Rect::ZERO,
            error: None,
            worker_stopped: false,
            cache,
            cache_text,
            agent_port,
            copied: None,
        };
        app.request_view();
        Ok(app)
    }

    /// Sends the controls' view to the worker; a control error is shown and nothing is
    /// sent.
    fn request_view(&mut self) {
        self.field_errors.clear();
        self.error = None;
        let view = match self
            .controls
            .view(self.seed, self.k, self.overrides_flat.clone())
        {
            Ok(view) => view,
            Err(e) => return self.place_error(e),
        };
        self.next_id += 1;
        self.latest = self.next_id;
        self.pending = Some(view.clone());
        let job = Job::View(ViewJob {
            id: self.latest,
            view,
        });
        if self.jobs.send(job).is_err() {
            self.worker_stopped = true;
        }
    }

    /// Selects cell (x, z) of the map on screen and asks the worker for its values.
    fn request_cell(&mut self, x: u32, z: u32) {
        let Some(s) = &self.shown else { return };
        self.next_id += 1;
        self.latest_cell = self.next_id;
        self.selected = Some((x, z));
        let job = Job::Cell(CellJob {
            id: self.latest_cell,
            view: s.view.clone(),
            x,
            z,
        });
        if self.jobs.send(job).is_err() {
            self.worker_stopped = true;
        }
    }

    /// Asks the worker for the profile along scene line `a` to `b` of the map on screen.
    fn request_profile(&mut self, a: egui::Pos2, b: egui::Pos2) {
        let Some(s) = &self.shown else { return };
        self.next_id += 1;
        self.latest_profile = self.next_id;
        // Scene point (x, z) is a cell's top-left corner; profiles take cell centres.
        let centre = |p: egui::Pos2| (p.x - 0.5, p.y - 0.5);
        let job = Job::Profile(ProfileJob {
            id: self.latest_profile,
            view: s.view.clone(),
            a: centre(a),
            b: centre(b),
        });
        if self.jobs.send(job).is_err() {
            self.worker_stopped = true;
        }
    }

    /// After a new run: read the selected cell again, or drop it if the map shrank.
    fn reinspect(&mut self) {
        let (Some((x, z)), Some(s)) = (self.selected, &self.shown) else {
            return;
        };
        let [w, h] = s.size;
        if (x as usize) < w && (z as usize) < h {
            self.request_cell(x, z);
        } else {
            self.selected = None;
            self.inspected = None;
        }
    }

    /// Applies seed, k and the parameter form; a bad field is shown and nothing is
    /// sent.
    fn regenerate(&mut self) {
        self.field_errors.clear();
        self.form.clear_errors();
        let (seed, k) = match self.controls.seed_k() {
            Ok(seed_k) => seed_k,
            Err(e) => return self.place_error(e),
        };
        let flat = match self.form.overrides() {
            Ok((_, flat)) => flat,
            Err(e) => return self.form.place_error(e),
        };
        (self.seed, self.k, self.overrides_flat) = (seed, k, flat);
        self.request_view();
    }

    /// Under its control or parameter field when the field names one, otherwise in the
    /// status bar.
    fn place_error(&mut self, e: FieldError) {
        match e.field {
            Some(f) if CONTROL_FIELDS.contains(&f.as_str()) => {
                self.field_errors.insert(f, e.message);
            }
            Some(field) if self.form.owns(&field) => self.form.place_error(ParamError {
                field,
                message: e.message,
            }),
            _ => self.error = Some(e.message),
        }
    }

    fn apply_frame(&mut self, ctx: &egui::Context, frame: Frame, view: View) {
        let opts = egui::TextureOptions {
            // Crisp cells when zoomed in (D-05); smooth when zoomed out (no shimmer).
            magnification: egui::TextureFilter::Nearest,
            minification: egui::TextureFilter::Linear,
            ..egui::TextureOptions::NEAREST
        };
        match &mut self.tex {
            Some(t) => t.set(frame.image, opts),
            None => self.tex = Some(ctx.load_texture("map", frame.image, opts)),
        }
        let old = self.shown.as_ref().map(|s| s.size);
        self.scene_rect = next_scene_rect(self.scene_rect, old, frame.size);
        let old_key = self.shown.as_ref().map(|s| gen_key(&s.view));
        let new_run = old_key != Some(gen_key(&view));
        self.shown = Some(Shown {
            view,
            size: frame.size,
            resolved: frame.resolved,
            spec: frame.spec,
            stage: frame.stage,
            metres_per_cell: frame.metres_per_cell,
            blocks_per_cell: frame.blocks_per_cell,
            elapsed_ms: frame.elapsed_ms,
        });
        if new_run {
            self.reinspect();
            // The same line over the new run (endpoints clamp if the map shrank).
            if let Some((a, b)) = self.section_drag {
                self.request_profile(a, b);
            }
        }
    }

    /// Copies the view on screen as a `tethys serve` URL or a `tethys render` command
    /// (D-15); the viewer itself serves nothing.
    fn copy_group(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.shown else { return };
        ui.separator();
        ui.heading("Copy");
        let mut text = None;
        ui.horizontal(|ui| {
            if ui.button("Copy agent URL").clicked() {
                text = Some(agent_url(self.agent_port, &s.view));
            }
            if ui.button("Copy render command").clicked() {
                text = Some(render_command(&s.view, &self.cache));
            }
        });
        if let Some(text) = text {
            ui.ctx().copy_text(text.clone());
            self.copied = Some(text);
        }
        if let Some(t) = &self.copied {
            ui.label(egui::RichText::new(t.as_str()).monospace().small());
        }
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.worker_stopped {
                ui.colored_label(ui.visuals().error_fg_color, "worker stopped");
            } else if self.latest != self.applied {
                ui.spinner();
                ui.label("generating…");
            }
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            if let Some(s) = &self.shown {
                ui.label(format!(
                    "{}/{} · {} · {} m per cell · rendered in {} ms",
                    s.stage,
                    s.spec.name,
                    s.resolved.cmap.as_str(),
                    s.metres_per_cell,
                    s.elapsed_ms
                ));
            }
            if let Some((x, z)) = self.hover {
                ui.label(format!("cell ({x}, {z})"));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.weak(format!("cache: {}", self.cache_text));
            });
        });
    }

    fn map(&mut self, ui: &mut egui::Ui) {
        let (Some(tex), Some(shown)) = (&self.tex, &self.shown) else {
            ui.centered_and_justified(|ui| ui.label("no map yet"));
            return;
        };
        let [w, h] = shown.size;
        let size = egui::vec2(w as f32, h as f32);
        // Cross-section tool (D-25): primary drag draws the line, right/middle drag pans.
        let tool = self.section_tool || ui.input(|i| i.modifiers.shift);
        let pan = if tool {
            egui::DragPanButtons::SECONDARY | egui::DragPanButtons::MIDDLE
        } else {
            egui::DragPanButtons::all()
        };
        // About two screen pixels, in scene units (last frame's zoom).
        let line_width = 2.0 * self.scene_rect.width() / ui.available_width().max(1.0);
        let line = self.section_drag;
        let resp = egui::Scene::new()
            .zoom_range(0.05..=64.0)
            .max_inner_size(size)
            .scroll_zooms(true)
            .drag_pan_buttons(pan)
            .show(ui, &mut self.scene_rect, |ui| {
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().image(tex.id(), rect, uv, egui::Color32::WHITE);
                if let Some((a, b)) = line {
                    ui.painter()
                        .line_segment([a, b], (line_width, egui::Color32::from_rgb(255, 80, 40)));
                }
            })
            .response;
        // Scene positions are cell coordinates (RESEARCH Pattern 2).
        self.hover = resp.hover_pos().and_then(|p| cell_at(p, w, h));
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
            && let Some((x, z)) = resp.interact_pointer_pos().and_then(|p| cell_at(p, w, h))
        {
            self.request_cell(x, z);
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        loop {
            match self.outcomes.try_recv() {
                Ok(Outcome::View { id, result }) => {
                    // A slower, older job must not overwrite a newer view (Pitfall 4).
                    if id != self.latest {
                        continue;
                    }
                    self.applied = id;
                    match (result, self.pending.take()) {
                        (Ok(frame), Some(view)) => {
                            self.error = None;
                            self.form.clear_errors();
                            self.apply_frame(ctx, frame, view);
                        }
                        (Ok(_), None) => self.error = Some("frame without a view".to_owned()),
                        // The previous map stays visible.
                        (Err(e), _) => self.place_error(e),
                    }
                }
                Ok(Outcome::Cell { id, key, result }) => {
                    // Only the newest read, and only of the run on screen (Pitfall 4).
                    let current = self.shown.as_ref().map(|s| gen_key(&s.view));
                    if id != self.latest_cell || current != Some(key) {
                        continue;
                    }
                    self.applied_cell = id;
                    self.inspected = Some(result);
                }
                Ok(Outcome::Profile { id, key, result }) => {
                    // The same rule as cell reads (Pitfall 4).
                    let current = self.shown.as_ref().map(|s| gen_key(&s.view));
                    if id != self.latest_profile || current != Some(key) {
                        continue;
                    }
                    self.applied_profile = id;
                    self.section = Some(result);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.worker_stopped = true;
                    break;
                }
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let mut changed = self.keyboard(ui);
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        if let Some(result) = &self.section {
            // The section is accepted only for the run on screen, so its cell size is shown.
            let exaggeration = self.shown.as_ref().map_or(1.0, |s| {
                vertical_exaggeration(
                    s.metres_per_cell,
                    s.blocks_per_cell,
                    self.vertical_m_per_block,
                )
            });
            egui::Panel::bottom("section")
                .resizable(true)
                .default_size(220.0)
                .show(ui, |ui| {
                    if self.latest_profile != self.applied_profile {
                        ui.spinner();
                    }
                    section::show(ui, result, exaggeration, false);
                });
        }
        egui::Panel::left("controls")
            .resizable(true)
            .default_size(300.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    changed |= self.controls_panel(ui);
                    self.copy_group(ui);
                });
            });
        if let Some(s) = &self.shown {
            egui::Panel::right("legend")
                .resizable(true)
                .default_size(260.0)
                .show(ui, |ui| {
                    legend::show(ui, &s.resolved, s.spec, s.stage);
                    let loading = self.latest_cell != self.applied_cell;
                    inspector::show(ui, self.selected, self.inspected.as_ref(), loading);
                });
        }
        if changed {
            self.request_view();
        }
        egui::CentralPanel::default().show(ui, |ui| self.map(ui));
    }
}
