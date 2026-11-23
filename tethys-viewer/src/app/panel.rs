//! The left controls panel and its keyboard steps (an `impl App` split out of app.rs).

use eframe::egui;
use tethys_engine::stages::PIPELINE;
use tethys_render::profile::vertical_exaggeration;
use tethys_render::{Cmap, format_value};

use super::App;
use crate::view::step;

const CMAPS: [Option<Cmap>; 5] = [
    None,
    Some(Cmap::Viridis),
    Some(Cmap::Vik),
    Some(Cmap::Categorical),
    Some(Cmap::Cyclic),
];

/// The cross-section's vertical exaggeration with the scales it comes from, such as
/// "x3.6 (25 m blocks / 7 m)" for 400 m cells of 16 blocks at 7 m per block.
fn exaggeration_readout(
    metres_per_cell: f64,
    blocks_per_cell: i64,
    vertical_m_per_block: f64,
) -> String {
    // Blocks per cell is at most 32, exact in f64; display values fit f32.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let (metres_per_block, vertical) = (
        (metres_per_cell / blocks_per_cell as f64) as f32,
        vertical_m_per_block as f32,
    );
    let exaggeration =
        vertical_exaggeration(metres_per_cell, blocks_per_cell, vertical_m_per_block);
    format!(
        "x{exaggeration:.1} ({} m blocks / {} m)",
        format_value(metres_per_block),
        format_value(vertical)
    )
}

impl App {
    fn field_error(&self, ui: &mut egui::Ui, field: &str) {
        if let Some(m) = self.field_errors.get(field) {
            ui.colored_label(ui.visuals().error_fg_color, egui::RichText::new(m).small());
        }
    }

    /// The left panel. Returns true when the shown view should be re-requested.
    pub(super) fn controls_panel(&mut self, ui: &mut egui::Ui) -> bool {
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
        ui.horizontal(|ui| {
            if ui.button("Regenerate").clicked() {
                self.regenerate();
            }
            let random = ui
                .button("Random seed")
                .on_hover_text("Pick a random seed and regenerate; k and parameters stay.");
            if random.clicked() {
                self.controls.randomize_seed();
                self.regenerate();
            }
        });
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
        ui.separator();

        // Display only (D-18, D-25): neither control requests a new view.
        ui.heading("Cross-section");
        ui.checkbox(
            &mut self.section_tool,
            "cross-section tool (drag draws a line; right/middle drag pans)",
        );
        ui.label(
            egui::RichText::new("Shift+drag draws a line too.")
                .small()
                .weak(),
        );
        ui.horizontal(|ui| {
            ui.add(
                egui::DragValue::new(&mut self.vertical_m_per_block)
                    .range(1.0..=50.0)
                    .speed(0.1)
                    .max_decimals(1),
            );
            ui.label("vertical m/block");
        });
        if let Some(sh) = &self.shown {
            ui.label(exaggeration_readout(
                sh.metres_per_cell,
                sh.blocks_per_cell,
                self.vertical_m_per_block,
            ));
        }
        ui.separator();

        egui::CollapsingHeader::new("Parameters").show(ui, |ui| {
            ui.label(
                egui::RichText::new("Edits apply on Regenerate.")
                    .small()
                    .weak(),
            );
            self.form.ui(ui);
            if ui.button("Regenerate").clicked() {
                self.regenerate();
            }
        });
        changed
    }

    /// `[` / `]` step the stage, `,` / `.` the layer; ignored while typing.
    pub(super) fn keyboard(&mut self, ui: &egui::Ui) -> bool {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exaggeration_readout_at_defaults_is_25_m_blocks_over_7_m() {
        assert_eq!(
            exaggeration_readout(400.0, 16, 7.0),
            "x3.6 (25 m blocks / 7 m)"
        );
        assert_eq!(
            exaggeration_readout(400.0, 8, 10.0),
            "x5.0 (50 m blocks / 10 m)"
        );
    }
}
