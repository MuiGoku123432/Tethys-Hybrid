//! The native legend (D-07): a colour bar sampled from the shared tables, or one swatch
//! per code, with tick values from the exact inverse of `tethys_render::colour_index`.

use eframe::egui;
use tethys_engine::pipeline::LayerSpec;
use tethys_render::Resolved;

/// The value that `colour_index` maps to fraction `t` of the colour bar.
pub fn value_at(_t: f64, _r: &Resolved) -> f64 {
    0.0
}

/// Five ticks from the bottom (t = 0) to the top (t = 1): `(t, label)`.
pub fn ticks(_r: &Resolved, _units: &str) -> Vec<(f64, String)> {
    Vec::new()
}

/// Integer codes in the range, ascending, at most one palette's worth (16).
pub fn swatches(_r: &Resolved) -> Vec<(i64, [u8; 3])> {
    Vec::new()
}

pub fn show(_ui: &mut egui::Ui, _r: &Resolved, _spec: &LayerSpec, _stage: &str) {}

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
