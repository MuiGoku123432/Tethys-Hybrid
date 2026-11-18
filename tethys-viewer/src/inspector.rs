//! The cell inspector below the legend (D-10): a stage | layer | value | units grid of
//! the values `tethys_render::cell::read_cell` returned on the worker.

use eframe::egui;
use tethys_render::cell::{CellValue, CellValues};

use crate::worker::FieldError;

/// The selected cell's values at every stage, read on the worker (D-10). `loading` is
/// true while a newer read is in flight.
pub fn show(
    ui: &mut egui::Ui,
    selected: Option<(u32, u32)>,
    inspected: Option<&Result<CellValues, FieldError>>,
    loading: bool,
) {
    ui.separator();
    ui.horizontal(|ui| {
        ui.heading("Cell");
        if loading {
            ui.spinner();
        }
    });
    let Some((x, z)) = selected else {
        ui.label("Click the map to inspect a cell.");
        return;
    };
    let values = match inspected {
        Some(Ok(v)) => v,
        Some(Err(e)) => {
            ui.label(format!("cell ({x}, {z})"));
            ui.colored_label(ui.visuals().error_fg_color, &e.message);
            return;
        }
        None => {
            ui.label(format!("cell ({x}, {z})"));
            return;
        }
    };
    ui.label(format!(
        "cell ({}, {}), block ({}, {})",
        values.x, values.z, values.block_x, values.block_z
    ));
    egui::Grid::new("inspector").striped(true).show(ui, |ui| {
        for heading in ["stage", "layer", "value", "units"] {
            ui.strong(heading);
        }
        ui.end_row();
        for stage in &values.stages {
            for layer in &stage.layers {
                ui.label(stage.stage);
                ui.label(layer.name);
                ui.monospace(match layer.value {
                    CellValue::F32(v) => format!("{v}"),
                    CellValue::U8(v) => v.to_string(),
                });
                ui.label(layer.units);
                ui.end_row();
            }
        }
    });
}
