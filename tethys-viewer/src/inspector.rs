//! The cell inspector below the legend (D-10): a stage | layer | value | units grid of
//! the values `tethys_render::cell::read_cell` (or, for a finite world,
//! `read_world_cell`) returned on the worker.

use eframe::egui;
use tethys_engine::column::{ColumnSettings, column_from_height};
use tethys_render::cell::{CellValue, CellValues, WorldCellValues, WorldSource};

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

/// The selected world position's values, read on the worker: the drawn height and
/// where it comes from, then each stored layer at that position. `block_units` adds
/// the surface block y the column rule builds from that height.
pub fn show_world(
    ui: &mut egui::Ui,
    selected: Option<(i64, i64)>,
    inspected: Option<&Result<WorldCellValues, FieldError>>,
    loading: bool,
    block_units: bool,
) {
    ui.separator();
    ui.horizontal(|ui| {
        ui.heading("Position");
        if loading {
            ui.spinner();
        }
    });
    let Some((x, z)) = selected else {
        ui.label("Click the map to inspect a position.");
        return;
    };
    let values = match inspected {
        Some(Ok(v)) => v,
        Some(Err(e)) => {
            ui.label(format!("block ({x}, {z})"));
            ui.colored_label(ui.visuals().error_fg_color, &e.message);
            return;
        }
        None => {
            ui.label(format!("block ({x}, {z})"));
            return;
        }
    };
    ui.label(format!(
        "block ({}, {}), detail cell ({}, {})",
        values.block_x, values.block_z, values.detail.0, values.detail.1
    ));
    let source = match values.source {
        WorldSource::Region((rx, rz)) => format!("region ({rx}, {rz})"),
        WorldSource::Broad => "broad pass (region not built)".to_owned(),
    };
    if block_units {
        // note: section::height_label maps height to y the same way.
        let y = column_from_height(f64::from(values.height), &ColumnSettings::default()).surface_y;
        ui.label(format!(
            "surface y {y} ({} m) from the {source}",
            values.height
        ));
    } else {
        ui.label(format!("height {} m from the {source}", values.height));
    }
    egui::Grid::new("world-inspector")
        .striped(true)
        .show(ui, |ui| {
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
