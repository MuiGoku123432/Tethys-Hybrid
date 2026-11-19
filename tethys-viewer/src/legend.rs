//! The native legend (D-07): a colour bar sampled from the shared tables, or one swatch
//! per code, with tick values from the exact inverse of `tethys_render::colour_index`.

use eframe::egui;
use tethys_engine::pipeline::LayerSpec;
use tethys_render::{CYCLIC, Cmap, Resolved, VIK, VIRIDIS, categorical, format_value, value_label};

/// Height of the colour bar in points.
const BAR_HEIGHT: f32 = 256.0;
const BAR_WIDTH: f32 = 20.0;
/// The categorical palette size; codes beyond it repeat colours.
const MAX_SWATCHES: usize = 16;

/// The value that `colour_index` maps to fraction `t` of the colour bar.
pub fn value_at(t: f64, r: &Resolved) -> f64 {
    let (lo, hi) = (f64::from(r.range.0), f64::from(r.range.1));
    if r.log {
        10_f64.powf(lo.log10() + t * (hi.log10() - lo.log10()))
    } else {
        lo + t * (hi - lo)
    }
}

/// Five ticks from the bottom (t = 0) to the top (t = 1): `(t, label)`.
pub fn ticks(r: &Resolved, units: &str) -> Vec<(f64, String)> {
    [0.0, 0.25, 0.5, 0.75, 1.0]
        .into_iter()
        .map(|t| {
            // Range ends are f32, so values between them are too.
            #[allow(clippy::cast_possible_truncation)]
            let v = value_at(t, r) as f32;
            (t, value_label(v, units))
        })
        .collect()
}

/// Integer codes in the range, ascending, at most one palette's worth (16).
pub fn swatches(r: &Resolved) -> Vec<(i64, [u8; 3])> {
    // Code layers are u8, so the rounded range ends fit in i64.
    #[allow(clippy::cast_possible_truncation)]
    let (lo, hi) = (r.range.0.ceil() as i64, r.range.1.floor() as i64);
    (lo..=hi)
        .take(MAX_SWATCHES)
        .map(|code| {
            // |code| is at most 2^24 here, exact in f32.
            #[allow(clippy::cast_precision_loss)]
            let v = code as f32;
            (code, categorical(v))
        })
        .collect()
}

fn colour([r, g, b]: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}

/// Draws the legend for the shown layer.
pub fn show(ui: &mut egui::Ui, r: &Resolved, spec: &LayerSpec, stage: &str) {
    ui.heading(format!("{stage}/{}", spec.name));
    ui.label(egui::RichText::new(spec.meaning).small());
    ui.label(format!("units: {}", spec.units));
    ui.add_space(8.0);
    match r.cmap {
        Cmap::Categorical => {
            for (code, rgb) in swatches(r) {
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, 2.0, colour(rgb));
                    ui.label(code.to_string());
                });
            }
        }
        Cmap::Viridis | Cmap::Vik | Cmap::Cyclic => {
            let table = match r.cmap {
                Cmap::Vik => &VIK,
                Cmap::Cyclic => &CYCLIC,
                _ => &VIRIDIS,
            };
            let font = egui::TextStyle::Body.resolve(ui.style());
            let text = ui.visuals().text_color();
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), BAR_HEIGHT),
                egui::Sense::hover(),
            );
            let painter = ui.painter_at(rect.expand(8.0));
            let slice = BAR_HEIGHT / 256.0;
            // Index 0 at the bottom, 255 at the top, like the render core's legend.
            for (i, rgb) in (0_u16..).zip(table) {
                let bottom = rect.bottom() - f32::from(i) * slice;
                let band = egui::Rect::from_min_max(
                    egui::pos2(rect.left(), bottom - slice),
                    egui::pos2(rect.left() + BAR_WIDTH, bottom),
                );
                painter.rect_filled(band.expand2(egui::vec2(0.0, 0.5)), 0.0, colour(*rgb));
            }
            for (t, label) in ticks(r, spec.units) {
                // t is in [0, 1].
                #[allow(clippy::cast_possible_truncation)]
                let y = rect.bottom() - t as f32 * (BAR_HEIGHT - slice) - slice / 2.0;
                let x = rect.left() + BAR_WIDTH;
                painter.line_segment([egui::pos2(x, y), egui::pos2(x + 4.0, y)], (1.0, text));
                painter.text(
                    egui::pos2(x + 8.0, y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    font.clone(),
                    text,
                );
            }
            if r.log {
                ui.label("log10 scale");
            }
        }
    }
    ui.add_space(8.0);
    let range = |(lo, hi): (f32, f32)| format!("{} to {}", format_value(lo), format_value(hi));
    ui.label(format!("range: {}", range(r.range)));
    ui.label(format!("data: {}", range(r.data_range)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use tethys_render::{Cmap, colour_index};

    fn resolved(cmap: Cmap, range: (f32, f32), log: bool) -> Resolved {
        Resolved {
            cmap,
            range,
            data_range: range,
            log,
            hillshade: false,
        }
    }

    #[test]
    fn value_at_is_the_exact_inverse_of_colour_index() {
        for r in [
            resolved(Cmap::Viridis, (-100.0, 3000.0), false),
            resolved(Cmap::Viridis, (1.0, 1000.0), true),
        ] {
            for t in [0.0, 0.25, 0.75, 1.0] {
                // Rounded t * 255 for these t is 0, 64, 191 or 255, all inside u8.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let want = (t * 255.0_f64).round() as u8;
                #[allow(clippy::cast_possible_truncation)]
                let v = value_at(t, &r) as f32;
                assert_eq!(colour_index(v, &r), want, "t {t} log {}", r.log);
            }
            #[allow(clippy::cast_possible_truncation)]
            let mid = value_at(0.5, &r) as f32;
            assert!(matches!(colour_index(mid, &r), 127 | 128), "log {}", r.log);
        }
    }

    #[test]
    fn ticks_ascend_from_bottom_to_top() {
        for r in [
            resolved(Cmap::Viridis, (-100.0, 3000.0), false),
            resolved(Cmap::Viridis, (1.0, 1000.0), true),
        ] {
            let ticks = ticks(&r, "m");
            assert_eq!(ticks.len(), 5);
            assert_eq!(ticks[0].0, 0.0);
            assert_eq!(ticks[4].0, 1.0);
            for pair in ticks.windows(2) {
                assert!(pair[0].0 < pair[1].0);
                assert!(value_at(pair[0].0, &r) < value_at(pair[1].0, &r));
            }
        }
        let linear = ticks(&resolved(Cmap::Viridis, (-100.0, 3000.0), false), "m");
        assert_eq!(linear[0].1, "-100 m");
        assert_eq!(linear[4].1, "3000 m");
    }

    #[test]
    fn swatches_list_codes_ascending_capped_at_sixteen() {
        let codes = swatches(&resolved(Cmap::Categorical, (0.0, 3.0), false));
        let want: Vec<(i64, [u8; 3])> = (0..=3)
            .map(|c| (c, tethys_render::categorical(c as f32)))
            .collect();
        assert_eq!(codes, want);
        let wide = swatches(&resolved(Cmap::Categorical, (0.0, 40.0), false));
        assert_eq!(wide.len(), 16);
        assert!(wide.windows(2).all(|p| p[0].0 < p[1].0));
    }
}
