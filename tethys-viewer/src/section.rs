//! The cross-section panel (D-25): the relief/height profile along the line drawn on
//! the map, painted with the egui `Painter` (no plotting crate).

use eframe::egui;
use tethys_engine::column::{ColumnSettings, column_from_height};
use tethys_render::format_value;
use tethys_render::profile::Profile;

use crate::worker::FieldError;

/// Min and max over the finite heights; `(0, 0)` when there are none.
fn height_range(heights: &[f32]) -> (f32, f32) {
    let mut finite = heights.iter().copied().filter(|v| v.is_finite());
    let Some(first) = finite.next() else {
        return (0.0, 0.0);
    };
    finite.fold((first, first), |(lo, hi), v| (lo.min(v), hi.max(v)))
}

/// Chart size for a fixed D-18 aspect: vertical pixels per metre = `exaggeration` x
/// horizontal pixels per metre. Fits the width of `avail`, and scales both axes down
/// together when the height would overflow.
// Pixel sizes go back to f32; they are bounded by `avail`.
#[allow(clippy::cast_possible_truncation)]
fn chart_size(avail: egui::Vec2, length_m: f64, span_m: f64, exaggeration: f64) -> egui::Vec2 {
    let (w, h) = (f64::from(avail.x), f64::from(avail.y));
    // A zero-length line (a click) still gets a finite chart.
    let tall = w * span_m * exaggeration / length_m.max(1.0);
    if tall <= h {
        egui::vec2(avail.x, tall as f32)
    } else {
        egui::vec2((w * h / tall) as f32, avail.y)
    }
}

/// A height label: metres, or with `block_units` the surface block y the column rule
/// builds there (default column settings).
// note: inspector::show_world maps height to y the same way.
fn height_label(h: f32, block_units: bool) -> String {
    if block_units {
        let y = column_from_height(f64::from(h), &ColumnSettings::default()).surface_y;
        format!("y {y}")
    } else {
        format!("{} m", format_value(h))
    }
}

/// Draws the profile with the D-18 `exaggeration` (vertical over horizontal scale), or
/// the worker's error. `block_units` labels heights as Minecraft block y.
pub fn show(
    ui: &mut egui::Ui,
    section: &Result<Profile, FieldError>,
    exaggeration: f64,
    block_units: bool,
) {
    let p = match section {
        Ok(p) => p,
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, &e.message);
            return;
        }
    };
    let (lo, hi) = height_range(&p.heights);
    ui.label(format!(
        "cross-section · {:.1} km · min {} · max {} · vertical x{exaggeration:.1}",
        p.length_m / 1000.0,
        height_label(lo, block_units),
        height_label(hi, block_units)
    ));
    // Sea level is always on the chart.
    let (bottom, top) = (lo.min(0.0), hi.max(0.0));
    let span = (top - bottom).max(1.0);
    let size = chart_size(
        ui.available_size(),
        p.length_m,
        f64::from(span),
        exaggeration,
    );
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    if rect.width() < 2.0 || rect.height() < 2.0 {
        return;
    }
    let painter = ui.painter_at(rect);
    let y = |v: f32| rect.bottom() - rect.height() * (v - bottom) / span;
    // Samples are at most 4096, exact in f32.
    #[allow(clippy::cast_precision_loss)]
    let last = (p.heights.len() - 1).max(1) as f32;
    #[allow(clippy::cast_precision_loss)]
    let points = p
        .heights
        .iter()
        .enumerate()
        .map(|(i, &v)| egui::pos2(rect.left() + rect.width() * i as f32 / last, y(v)))
        .collect();
    let sea = y(0.0);
    painter.line_segment(
        [egui::pos2(rect.left(), sea), egui::pos2(rect.right(), sea)],
        (1.0, egui::Color32::from_rgb(70, 130, 200)),
    );
    let text = ui.visuals().text_color();
    painter.line(points, (1.5, text));
    let font = egui::TextStyle::Small.resolve(ui.style());
    painter.text(
        rect.left_top() + egui::vec2(4.0, 2.0),
        egui::Align2::LEFT_TOP,
        height_label(top, block_units),
        font.clone(),
        text,
    );
    painter.text(
        rect.left_bottom() + egui::vec2(4.0, -2.0),
        egui::Align2::LEFT_BOTTOM,
        height_label(bottom, block_units),
        font,
        text,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_label_shows_metres_or_surface_y() {
        assert_eq!(height_label(700.0, false), "700 m");
        assert_eq!(height_label(700.0, true), "y 163");
        assert_eq!(height_label(0.0, true), "y 63");
    }

    #[test]
    fn height_range_skips_non_finite_values() {
        assert_eq!(height_range(&[3.0, f32::NAN, -2.0, 7.5]), (-2.0, 7.5));
        assert_eq!(height_range(&[f32::NAN]), (0.0, 0.0));
    }

    #[test]
    fn chart_size_fits_the_width_when_the_height_fits() {
        // 100 km line, 1 km of relief at x5: 1/100 * 5 = 0.05 of the width tall.
        let got = chart_size(egui::vec2(1000.0, 200.0), 100_000.0, 1000.0, 5.0);
        assert_eq!(got, egui::vec2(1000.0, 50.0));
    }

    #[test]
    fn chart_size_scales_both_axes_down_when_the_height_overflows() {
        // 10 km line, 2 km of relief at x5: as tall as the width; 200 px panel.
        let got = chart_size(egui::vec2(1000.0, 200.0), 10_000.0, 2000.0, 5.0);
        assert_eq!(got, egui::vec2(200.0, 200.0));
    }

    #[test]
    fn chart_size_survives_a_zero_length_line() {
        let got = chart_size(egui::vec2(1000.0, 200.0), 0.0, 1.0, 7.0);
        assert!(got.x.is_finite() && got.y.is_finite(), "{got:?}");
        assert!(got.x <= 1000.0 && got.y <= 200.0, "{got:?}");
    }
}
