//! The control state behind the left panel and how it becomes a `View` (D-06, D-11,
//! VWR-03). Stage and layer lists come from PIPELINE; no names are written here.

use eframe::egui;
use tethys_engine::pipeline::Stage;
use tethys_engine::stages::PIPELINE;
use tethys_render::view::View;
use tethys_render::{Cmap, RenderOpts};

use crate::worker::FieldError;

/// What the controls show. Text fields stay text until a job is built from them.
pub struct Controls {
    pub seed: String,
    pub k: String,
    pub stage: usize,
    pub layer: usize,
    pub cmap: Option<Cmap>,
    pub min: String,
    pub max: String,
    pub log: bool,
    pub hillshade: bool,
}

impl Controls {
    /// Starts at the last PIPELINE stage and its first layer, hillshade on.
    pub fn new(seed: u64, k: (i32, i32)) -> Self {
        Controls {
            seed: seed.to_string(),
            k: format!("{},{}", k.0, k.1),
            stage: 0,
            layer: 0,
            cmap: None,
            min: String::new(),
            max: String::new(),
            log: false,
            hillshade: true,
        }
    }

    pub fn stage_def(&self) -> &'static dyn Stage {
        PIPELINE[self.stage]
    }

    pub fn select_stage(&mut self, i: usize) {
        self.stage = i;
    }

    pub fn select_layer(&mut self, i: usize) {
        self.layer = i;
    }

    pub fn render_opts(&self) -> Result<RenderOpts, FieldError> {
        Ok(RenderOpts {
            cmap: self.cmap,
            range: None,
            log: self.log,
            hillshade: self.hillshade,
        })
    }

    pub fn seed_k(&self) -> Result<(u64, (i32, i32)), FieldError> {
        Ok((0, (0, 0)))
    }

    pub fn view(
        &self,
        seed: u64,
        k: (i32, i32),
        overrides_flat: Vec<(String, String)>,
    ) -> Result<View, FieldError> {
        let stage = self.stage_def();
        Ok(View {
            seed,
            k,
            stage: stage.name(),
            layer: stage.outputs()[self.layer].name,
            render: self.render_opts()?,
            overrides_flat,
        })
    }
}

pub fn step(index: usize, _delta: isize, _len: usize) -> usize {
    index
}

pub fn next_scene_rect(current: egui::Rect, _old: Option<[usize; 2]>, _new: [usize; 2]) -> egui::Rect {
    current
}

#[cfg(test)]
mod tests {
    use super::*;
    use tethys_engine::mapfile::{DType, LayerData};
    use tethys_engine::pipeline::LayerSpec;
    use tethys_render::RenderError;

    fn controls(min: &str, max: &str) -> Controls {
        Controls {
            min: min.to_owned(),
            max: max.to_owned(),
            ..Controls::new(1, (0, 0))
        }
    }

    fn field_of(r: Result<RenderOpts, FieldError>) -> Option<String> {
        r.err().and_then(|e| e.field)
    }

    fn unsigned_spec() -> LayerSpec {
        LayerSpec {
            name: "test",
            units: "m",
            meaning: "test layer",
            valid: (-10_000.0, 10_000.0),
            dtype: DType::F32,
            signed: false,
        }
    }

    #[test]
    fn range_is_both_or_neither_and_finite() {
        assert_eq!(controls("", "").render_opts().unwrap().range, None);
        assert_eq!(
            controls("-100", "100").render_opts().unwrap().range,
            Some((-100.0, 100.0))
        );
        let e = controls("5", "").render_opts().unwrap_err();
        assert_eq!((e.field.as_deref(), e.message.as_str()), (Some("max"), "min given without max"));
        let e = controls("", "5").render_opts().unwrap_err();
        assert_eq!((e.field.as_deref(), e.message.as_str()), (Some("min"), "max given without min"));
        assert_eq!(field_of(controls("abc", "1").render_opts()).as_deref(), Some("min"));
        assert_eq!(field_of(controls("0", "inf").render_opts()).as_deref(), Some("max"));
    }

    #[test]
    fn equal_range_passes_here_and_is_refused_by_resolve() {
        let opts = controls("5", "5").render_opts().unwrap();
        let data = LayerData::F32(vec![1.0, 2.0]);
        let e = tethys_render::resolve(&unsigned_spec(), &data, &opts).unwrap_err();
        assert!(matches!(e, RenderError::BadRange(_)), "{e}");
        let flat = LayerData::F32(vec![3.0; 4]);
        let r = tethys_render::resolve(&unsigned_spec(), &flat, &controls("", "").render_opts().unwrap()).unwrap();
        assert_eq!(r.range, (3.0, 4.0));
    }

    #[test]
    fn step_clamps_without_wrapping() {
        assert_eq!(step(0, -1, 3), 0);
        assert_eq!(step(1, 1, 3), 2);
        assert_eq!(step(2, 1, 3), 2);
    }

    #[test]
    fn new_controls_start_at_the_last_stage_first_layer() {
        let c = Controls::new(7, (1, -2));
        assert_eq!((c.stage, c.layer), (PIPELINE.len() - 1, 0));
        assert!(c.hillshade);
        let v = c.view(7, (1, -2), Vec::new()).unwrap();
        assert_eq!(v.stage, PIPELINE[PIPELINE.len() - 1].name());
        assert_eq!(v.layer, PIPELINE[PIPELINE.len() - 1].outputs()[0].name);
    }

    #[test]
    fn stage_and_layer_changes_reset_colours_and_keep_hillshade() {
        for hillshade in [true, false] {
            let dirty = || Controls {
                cmap: Some(Cmap::Vik),
                min: "1".to_owned(),
                max: "2".to_owned(),
                log: true,
                hillshade,
                layer: 1,
                ..Controls::new(1, (0, 0))
            };
            let mut c = dirty();
            c.select_stage(0);
            assert_eq!((c.stage, c.layer), (0, 0));
            assert_eq!((c.cmap, c.min.as_str(), c.max.as_str(), c.log), (None, "", "", false));
            assert_eq!(c.hillshade, hillshade);

            let mut c = dirty();
            c.select_layer(0);
            assert_eq!(c.layer, 0);
            assert_eq!((c.cmap, c.min.as_str(), c.max.as_str(), c.log), (None, "", "", false));
            assert_eq!(c.hillshade, hillshade);
        }
    }

    #[test]
    fn seed_and_k_parse_strictly() {
        let with = |seed: &str, k: &str| Controls {
            seed: seed.to_owned(),
            k: k.to_owned(),
            ..Controls::new(1, (0, 0))
        };
        assert_eq!(with("42", "-1,0").seed_k(), Ok((42, (-1, 0))));
        for bad in ["4x2", "+5", ""] {
            let e = with(bad, "0,0").seed_k().unwrap_err();
            assert_eq!(e.field.as_deref(), Some("seed"), "{bad:?}");
        }
        assert_eq!(with("1", "1").seed_k().unwrap_err().field.as_deref(), Some("k"));
    }

    #[test]
    fn scene_rect_resets_only_when_the_size_changes() {
        let zoomed = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(30.0, 40.0));
        let full = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(512.0, 256.0));
        assert_eq!(next_scene_rect(zoomed, Some([512, 256]), [512, 256]), zoomed);
        assert_eq!(next_scene_rect(zoomed, None, [512, 256]), full);
        assert_eq!(next_scene_rect(zoomed, Some([256, 256]), [512, 256]), full);
    }
}
