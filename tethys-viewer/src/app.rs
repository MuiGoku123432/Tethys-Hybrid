//! The eframe app: panels, the pan/zoom map and the status bar. Every engine and
//! render call happens on the worker; this side only sends jobs and shows results.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

use eframe::egui;
use tethys_engine::pipeline::LayerSpec;
use tethys_engine::stages::PIPELINE;
use tethys_render::{Cmap, Resolved};

use crate::legend;
use crate::view::{Controls, next_scene_rect, step};
use crate::worker::{self, FieldError, Frame, Job, Outcome, ViewJob};

/// Errors whose field names one of these controls are shown under it.
const CONTROL_FIELDS: [&str; 7] = ["seed", "k", "stage", "layer", "min", "max", "log"];
const CMAPS: [Option<Cmap>; 4] = [
    None,
    Some(Cmap::Viridis),
    Some(Cmap::Vik),
    Some(Cmap::Categorical),
];

/// The map metadata kept after its image went to the GPU.
struct Shown {
    size: [usize; 2],
    resolved: Resolved,
    spec: &'static LayerSpec,
    stage: &'static str,
    metres_per_cell: f64,
    elapsed_ms: u128,
}

pub struct App {
    jobs: Sender<Job>,
    outcomes: Receiver<Outcome>,
    next_id: u64,
    /// Id of the newest view request, and of the one the map currently shows.
    latest: u64,
    applied: u64,
    controls: Controls,
    /// Seed and k of the last Regenerate (the text fields apply only on Regenerate).
    seed: u64,
    k: (i32, i32),
    field_errors: BTreeMap<String, String>,
    shown: Option<Shown>,
    tex: Option<egui::TextureHandle>,
    scene_rect: egui::Rect,
    error: Option<String>,
    worker_stopped: bool,
    cache_text: String,
}

impl App {
    pub fn new(
        ctx: egui::Context,
        seed: u64,
        k: (i32, i32),
        cache: PathBuf,
    ) -> std::io::Result<App> {
        ctx.set_visuals(egui::Visuals::dark());
        let cache_text = std::path::absolute(&cache)
            .unwrap_or_else(|_| cache.clone())
            .display()
            .to_string();
        let (jobs, outcomes) = worker::spawn(ctx, cache)?;
        let mut app = App {
            jobs,
            outcomes,
            next_id: 0,
            latest: 0,
            applied: 0,
            controls: Controls::new(seed, k),
            seed,
            k,
            field_errors: BTreeMap::new(),
            shown: None,
            tex: None,
            scene_rect: egui::Rect::ZERO,
            error: None,
            worker_stopped: false,
            cache_text,
        };
        app.request_view();
        Ok(app)
    }

    /// Sends the controls' view to the worker; a control error is shown and nothing is
    /// sent.
    fn request_view(&mut self) {
        self.field_errors.clear();
        self.error = None;
        let view = match self.controls.view(self.seed, self.k, Vec::new()) {
            Ok(view) => view,
            Err(e) => return self.place_error(e),
        };
        self.next_id += 1;
        self.latest = self.next_id;
        let job = Job::View(ViewJob {
            id: self.latest,
            view,
        });
        if self.jobs.send(job).is_err() {
            self.worker_stopped = true;
        }
    }

    fn regenerate(&mut self) {
        match self.controls.seed_k() {
            Ok((seed, k)) => {
                (self.seed, self.k) = (seed, k);
                self.request_view();
            }
            Err(e) => {
                self.field_errors.clear();
                self.place_error(e);
            }
        }
    }

    /// Under its control when the field names one, otherwise in the status bar.
    fn place_error(&mut self, e: FieldError) {
        match e.field {
            Some(f) if CONTROL_FIELDS.contains(&f.as_str()) => {
                self.field_errors.insert(f, e.message);
            }
            _ => self.error = Some(e.message),
        }
    }

    fn field_error(&self, ui: &mut egui::Ui, field: &str) {
        if let Some(m) = self.field_errors.get(field) {
            ui.colored_label(ui.visuals().error_fg_color, egui::RichText::new(m).small());
        }
    }

    /// The left panel. Returns true when the shown view should be re-requested.
    fn controls_panel(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        let c = &mut self.controls;
        ui.heading("Continent");
        egui::Grid::new("continent").num_columns(2).show(ui, |ui| {
            ui.label("seed");
            ui.text_edit_singleline(&mut c.seed);
            ui.end_row();
            ui.label("k");
            ui.text_edit_singleline(&mut c.k);
            ui.end_row();
        });
        self.field_error(ui, "seed");
        self.field_error(ui, "k");
        if ui.button("Regenerate").clicked() {
            self.regenerate();
        }
        ui.separator();

        let c = &mut self.controls;
        ui.heading("Stage");
        let mut stage = c.stage;
        ui.horizontal(|ui| {
            if ui.button("◀").clicked() {
                stage = step(stage, -1, PIPELINE.len());
            }
            egui::ComboBox::from_id_salt("stage")
                .selected_text(PIPELINE[stage].name())
                .show_ui(ui, |ui| {
                    for (i, s) in PIPELINE.iter().enumerate() {
                        ui.selectable_value(&mut stage, i, s.name());
                    }
                });
            if ui.button("▶").clicked() {
                stage = step(stage, 1, PIPELINE.len());
            }
        });
        if stage != c.stage {
            c.select_stage(stage);
            changed = true;
        }
        self.field_error(ui, "stage");

        let c = &mut self.controls;
        ui.heading("Layer");
        let outputs = c.stage_def().outputs();
        let mut layer = c.layer;
        ui.horizontal(|ui| {
            if ui.button("◀").clicked() {
                layer = step(layer, -1, outputs.len());
            }
            egui::ComboBox::from_id_salt("layer")
                .selected_text(outputs[layer].name)
                .show_ui(ui, |ui| {
                    for (i, l) in outputs.iter().enumerate() {
                        ui.selectable_value(&mut layer, i, l.name);
                    }
                });
            if ui.button("▶").clicked() {
                layer = step(layer, 1, outputs.len());
            }
        });
        if layer != c.layer {
            c.select_layer(layer);
            changed = true;
        }
        ui.label(egui::RichText::new(outputs[c.layer].meaning).small().weak());
        self.field_error(ui, "layer");
        ui.separator();

        let c = &mut self.controls;
        ui.heading("Colour");
        let label = |m: Option<Cmap>| m.map_or("auto", Cmap::as_str);
        let mut cmap = c.cmap;
        egui::ComboBox::from_id_salt("cmap")
            .selected_text(label(cmap))
            .show_ui(ui, |ui| {
                for m in CMAPS {
                    ui.selectable_value(&mut cmap, m, label(m));
                }
            });
        if cmap != c.cmap {
            c.cmap = cmap;
            changed = true;
        }
        egui::Grid::new("range").num_columns(2).show(ui, |ui| {
            ui.label("min");
            ui.add(egui::TextEdit::singleline(&mut c.min).hint_text("auto"));
            ui.end_row();
            ui.label("max");
            ui.add(egui::TextEdit::singleline(&mut c.max).hint_text("auto"));
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.button("Apply").clicked() {
                changed = true;
            }
            if ui.button("Reset").clicked() {
                c.min.clear();
                c.max.clear();
                changed = true;
            }
        });
        self.field_error(ui, "min");
        self.field_error(ui, "max");
        let c = &mut self.controls;
        changed |= ui.checkbox(&mut c.log, "log scale").changed();
        self.field_error(ui, "log");
        let c = &mut self.controls;
        changed |= ui.checkbox(&mut c.hillshade, "hillshade").changed();
        changed
    }

    /// `[` / `]` step the stage, `,` / `.` the layer; ignored while typing.
    fn keyboard(&mut self, ui: &egui::Ui) -> bool {
        if ui.ctx().text_edit_focused() {
            return false;
        }
        let pressed = |key| ui.input(|i| i.key_pressed(key));
        let c = &mut self.controls;
        let (stage, layer) = (c.stage, c.layer);
        if pressed(egui::Key::OpenBracket) {
            c.select_stage(step(stage, -1, PIPELINE.len()));
        } else if pressed(egui::Key::CloseBracket) {
            c.select_stage(step(stage, 1, PIPELINE.len()));
        } else if pressed(egui::Key::Comma) {
            c.select_layer(step(layer, -1, c.stage_def().outputs().len()));
        } else if pressed(egui::Key::Period) {
            c.select_layer(step(layer, 1, c.stage_def().outputs().len()));
        }
        (c.stage, c.layer) != (stage, layer)
    }

    fn apply_frame(&mut self, ctx: &egui::Context, frame: Frame) {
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
        self.shown = Some(Shown {
            size: frame.size,
            resolved: frame.resolved,
            spec: frame.spec,
            stage: frame.stage,
            metres_per_cell: frame.metres_per_cell,
            elapsed_ms: frame.elapsed_ms,
        });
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
        egui::Scene::new()
            .zoom_range(0.05..=64.0)
            .max_inner_size(size)
            .scroll_zooms(true)
            .show(ui, &mut self.scene_rect, |ui| {
                let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().image(tex.id(), rect, uv, egui::Color32::WHITE);
            });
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
                    match result {
                        Ok(frame) => {
                            self.error = None;
                            self.apply_frame(ctx, frame);
                        }
                        // The previous map stays visible.
                        Err(e) => self.place_error(e),
                    }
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
        egui::Panel::left("controls")
            .resizable(true)
            .default_size(300.0)
            .show(ui, |ui| changed |= self.controls_panel(ui));
        if let Some(s) = &self.shown {
            egui::Panel::right("legend")
                .resizable(true)
                .default_size(260.0)
                .show(ui, |ui| legend::show(ui, &s.resolved, s.spec, s.stage));
        }
        if changed {
            self.request_view();
        }
        egui::CentralPanel::default().show(ui, |ui| self.map(ui));
    }
}
