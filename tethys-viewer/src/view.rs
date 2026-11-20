//! The control state behind the left panel and how it becomes a `View` (D-06, D-11,
//! VWR-03). Stage and layer lists come from PIPELINE; no names are written here.

use std::path::Path;

use eframe::egui;
use tethys_engine::pipeline::Stage;
use tethys_engine::stages::PIPELINE;
use tethys_render::view::{View, parse_k};
use tethys_render::{Cmap, RenderOpts};

use crate::worker::FieldError;

/// A random u64 from std's randomly keyed hasher. Viewer-only: the engine bans
/// randomness, and a run still depends only on the seed it is given.
pub fn random_seed() -> u64 {
    use std::hash::{BuildHasher, RandomState};
    RandomState::new().hash_one(0u8)
}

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
            stage: PIPELINE.len() - 1,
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

    /// Moves to stage `i` and its first layer; colours go back to the layer defaults.
    pub fn select_stage(&mut self, i: usize) {
        self.stage = i.min(PIPELINE.len() - 1);
        self.layer = 0;
        self.reset_colours();
    }

    pub fn select_layer(&mut self, i: usize) {
        self.layer = i.min(self.stage_def().outputs().len().saturating_sub(1));
        self.reset_colours();
    }

    /// Colour map, range and log back to the layer defaults; hillshade is kept.
    fn reset_colours(&mut self) {
        self.cmap = None;
        self.min.clear();
        self.max.clear();
        self.log = false;
    }

    /// Both range fields or neither, each finite; whether min is below max is left
    /// to `tethys_render::resolve`.
    pub fn render_opts(&self) -> Result<RenderOpts, FieldError> {
        // note: mirrors tethys-cli serve.rs `parse_finite` and the min/max rule in
        // `parse_view` (the other use).
        let parse = |name: &str, s: &str| {
            let s = s.trim();
            if s.is_empty() {
                return Ok(None);
            }
            match s.parse::<f32>() {
                Ok(v) if v.is_finite() => Ok(Some(v)),
                _ => Err(FieldError::new(
                    name,
                    format!("expected a finite number, got {s:?}"),
                )),
            }
        };
        let range = match (parse("min", &self.min)?, parse("max", &self.max)?) {
            (Some(lo), Some(hi)) => Some((lo, hi)),
            (None, None) => None,
            (Some(_), None) => return Err(FieldError::new("max", "min given without max")),
            (None, Some(_)) => return Err(FieldError::new("min", "max given without min")),
        };
        Ok(RenderOpts {
            cmap: self.cmap,
            range,
            log: self.log,
            hillshade: self.hillshade,
        })
    }

    /// Puts a fresh random seed in the seed field; k and the parameter form stay.
    pub fn randomize_seed(&mut self) {
        self.seed = random_seed().to_string();
    }

    /// The seed and k fields: a strict decimal u64 and `X,Z`.
    pub fn seed_k(&self) -> Result<(u64, (i32, i32)), FieldError> {
        // note: mirrors tethys-cli serve.rs `parse_seed` (the other use).
        let s = self.seed.trim();
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return Err(FieldError::new(
                "seed",
                format!("expected a decimal u64, got {s:?}"),
            ));
        }
        let seed = s
            .parse::<u64>()
            .map_err(|e| FieldError::new("seed", format!("bad seed {s:?}: {e}")))?;
        let k = parse_k(&self.k).map_err(|m| FieldError::new("k", m))?;
        Ok((seed, k))
    }

    /// The view for the selected stage, layer and colours. Seed and k are passed in
    /// (the last regenerated ones) so typing in those fields changes nothing until
    /// Regenerate.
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

/// `index + delta` clamped to `0..len` (no wrap).
pub fn step(index: usize, delta: isize, len: usize) -> usize {
    index
        .saturating_add_signed(delta)
        .min(len.saturating_sub(1))
}

/// D-06: the view stays put unless the map size changed, then it shows the whole map.
pub fn next_scene_rect(
    current: egui::Rect,
    old: Option<[usize; 2]>,
    new: [usize; 2],
) -> egui::Rect {
    if old == Some(new) {
        return current;
    }
    let [w, h] = new;
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32))
}

/// The cell under scene point `p` on a `w` x `h` map: x = floor(px), z = floor(py), so
/// a point on a cell's left or top edge belongs to that cell. None when either
/// coordinate is not finite or the cell is outside `[0, w) x [0, h)`.
pub fn cell_at(p: egui::Pos2, w: usize, h: usize) -> Option<(u32, u32)> {
    if !p.x.is_finite() || !p.y.is_finite() {
        return None;
    }
    let (x, z) = (p.x.floor(), p.y.floor());
    if x < 0.0 || z < 0.0 || x >= w as f32 || z >= h as f32 {
        return None;
    }
    // Finite, non-negative and below a map side (at most 16384 cells), so both fit.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cell = (x as u32, z as u32);
    Some(cell)
}

/// The `tethys serve` URL of `v` on port `port` (D-15): the query is serve's own
/// `canonical_query`, so an agent loads exactly this view.
pub fn agent_url(port: u16, v: &View) -> String {
    format!(
        "http://127.0.0.1:{port}/?{}",
        tethys_render::view::canonical_query(v)
    )
}

/// The `tethys render` command that draws `v` from cache `cache`, every override
/// shell-quoted (Pitfall 9). Numbers that may be negative use `--flag=value`.
pub fn render_command(v: &View, cache: &Path) -> String {
    let mut parts = vec![
        format!("tethys render --seed {}", v.seed),
        format!("--k={},{}", v.k.0, v.k.1),
        format!("--stage {} --layer {} --out renders", v.stage, v.layer),
    ];
    if cache != Path::new("tethys-cache") {
        parts.push(format!("--cache {}", sh(&cache.to_string_lossy())));
    }
    if let Some(cmap) = v.render.cmap {
        parts.push(format!("--cmap {}", cmap.as_str()));
    }
    if let Some((lo, hi)) = v.render.range {
        parts.push(format!("--min={lo} --max={hi}"));
    }
    if v.render.log {
        parts.push("--log".to_owned());
    }
    if !v.render.hillshade {
        parts.push("--no-hillshade".to_owned());
    }
    for (key, value) in &v.overrides_flat {
        parts.push(format!("--set {}", sh(&format!("{key}={value}"))));
    }
    parts.join(" ")
}

/// POSIX shell quoting: values made only of ASCII letters, digits and `_.,:/=+-` stay
/// as they are; anything else is single-quoted with each `'` written as `'\''`.
fn sh(v: &str) -> String {
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"_.,:/=+-".contains(&b);
    if !v.is_empty() && v.bytes().all(safe) {
        return v.to_owned();
    }
    format!("'{}'", v.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tethys_engine::mapfile::{DType, LayerData};
    use tethys_engine::pipeline::LayerSpec;
    use tethys_render::RenderError;

    #[test]
    fn randomize_seed_gives_a_valid_new_seed_and_keeps_k() {
        let mut c = Controls::new(42, (-1, 2));
        c.randomize_seed();
        let (first, k) = c.seed_k().unwrap();
        assert_eq!(k, (-1, 2));
        // Two draws matching would need a 1-in-2^64 collision.
        c.randomize_seed();
        assert_ne!(c.seed_k().unwrap().0, first);
    }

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
        assert_eq!(
            (e.field.as_deref(), e.message.as_str()),
            (Some("max"), "min given without max")
        );
        let e = controls("", "5").render_opts().unwrap_err();
        assert_eq!(
            (e.field.as_deref(), e.message.as_str()),
            (Some("min"), "max given without min")
        );
        assert_eq!(
            field_of(controls("abc", "1").render_opts()).as_deref(),
            Some("min")
        );
        assert_eq!(
            field_of(controls("0", "inf").render_opts()).as_deref(),
            Some("max")
        );
    }

    #[test]
    fn equal_range_passes_here_and_is_refused_by_resolve() {
        let opts = controls("5", "5").render_opts().unwrap();
        let data = LayerData::F32(vec![1.0, 2.0]);
        let e = tethys_render::resolve(&unsigned_spec(), &data, &opts).unwrap_err();
        assert!(matches!(e, RenderError::BadRange(_)), "{e}");
        let flat = LayerData::F32(vec![3.0; 4]);
        let r = tethys_render::resolve(
            &unsigned_spec(),
            &flat,
            &controls("", "").render_opts().unwrap(),
        )
        .unwrap();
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
            assert_eq!(
                (c.cmap, c.min.as_str(), c.max.as_str(), c.log),
                (None, "", "", false)
            );
            assert_eq!(c.hillshade, hillshade);

            let mut c = dirty();
            c.select_layer(0);
            assert_eq!(c.layer, 0);
            assert_eq!(
                (c.cmap, c.min.as_str(), c.max.as_str(), c.log),
                (None, "", "", false)
            );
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
        assert_eq!(
            with("1", "1").seed_k().unwrap_err().field.as_deref(),
            Some("k")
        );
    }

    #[test]
    fn scene_rect_resets_only_when_the_size_changes() {
        let zoomed = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(30.0, 40.0));
        let full = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(512.0, 256.0));
        assert_eq!(
            next_scene_rect(zoomed, Some([512, 256]), [512, 256]),
            zoomed
        );
        assert_eq!(next_scene_rect(zoomed, None, [512, 256]), full);
        assert_eq!(next_scene_rect(zoomed, Some([256, 256]), [512, 256]), full);
    }

    fn relief_view() -> View {
        View {
            seed: 42,
            k: (0, 0),
            stage: "relief",
            layer: "height",
            render: RenderOpts {
                cmap: Some(Cmap::Vik),
                range: None,
                log: false,
                hillshade: false,
            },
            overrides_flat: vec![
                ("world.size_max_blocks".to_owned(), "4096".to_owned()),
                ("world.size_min_blocks".to_owned(), "4096".to_owned()),
            ],
        }
    }

    #[test]
    fn agent_url_is_the_serve_canonical_url() {
        assert_eq!(
            agent_url(8787, &relief_view()),
            "http://127.0.0.1:8787/?seed=42&k=0,0&stage=relief&layer=height&cmap=vik&hs=0\
             &p.world.size_max_blocks=4096&p.world.size_min_blocks=4096"
        );
    }

    #[test]
    fn render_command_reproduces_the_view() {
        let base = "tethys render --seed 42 --k=0,0 --stage relief --layer height --out renders";
        let sets = "--set world.size_max_blocks=4096 --set world.size_min_blocks=4096";
        let v = relief_view();
        assert_eq!(
            render_command(&v, Path::new("tethys-cache")),
            format!("{base} --cmap vik --no-hillshade {sets}")
        );

        let mut ranged = relief_view();
        ranged.render.range = Some((-50.0, 50.0));
        ranged.render.log = true;
        assert_eq!(
            render_command(&ranged, Path::new("tethys-cache")),
            format!("{base} --cmap vik --min=-50 --max=50 --log --no-hillshade {sets}")
        );

        assert_eq!(
            render_command(&v, Path::new("my cache")),
            format!("{base} --cache 'my cache' --cmap vik --no-hillshade {sets}")
        );

        let mut plain = relief_view();
        plain.k = (-1, 2);
        plain.render = RenderOpts {
            cmap: None,
            range: None,
            log: false,
            hillshade: true,
        };
        plain.overrides_flat.clear();
        assert_eq!(
            render_command(&plain, Path::new("tethys-cache")),
            "tethys render --seed 42 --k=-1,2 --stage relief --layer height --out renders"
        );
    }

    #[test]
    fn sh_quotes_anything_outside_the_safe_set() {
        assert_eq!(
            sh("relief.noise_amplitude_m=0"),
            "relief.noise_amplitude_m=0"
        );
        assert_eq!(sh(""), "''");
        assert_eq!(
            sh("world.note=x'; rm -rf ~"),
            "'world.note=x'\\''; rm -rf ~'"
        );
    }

    #[test]
    fn cell_at_floors_inside_the_map_and_rejects_the_rest() {
        let at = |x: f32, y: f32| cell_at(egui::pos2(x, y), 64, 64);
        assert_eq!(at(10.0, 20.0), Some((10, 20)));
        assert_eq!(at(10.5, 20.999), Some((10, 20)));
        assert_eq!(at(0.0, 0.0), Some((0, 0)));
        assert_eq!(at(63.999, 63.999), Some((63, 63)));
        for (x, y) in [
            (64.0, 0.0),
            (0.0, 64.0),
            (-0.001, 0.0),
            (0.0, -0.001),
            (f32::NAN, 1.0),
            (1.0, f32::INFINITY),
        ] {
            assert_eq!(at(x, y), None, "({x}, {y})");
        }
    }
}
