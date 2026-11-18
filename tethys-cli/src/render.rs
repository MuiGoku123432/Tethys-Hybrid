//! The one render core (D-13, DEC-A15): stage layer -> colour-mapped RGBA at one pixel
//! per cell -> PNG, plus the JSON sidecar. The CLI and the viewer both call these
//! functions; there is no second render path.

mod tables;

use std::fmt;

use serde_json::{Value, json};
use tethys_engine::mapfile::{self, Header, Layer, LayerData};
use tethys_engine::pipeline::{EngineError, LayerSpec, Run, Stage};
use tethys_engine::stages::{self, PIPELINE};
use tethys_engine::{ENGINE_VERSION, SCHEMA_VERSION, hex};

use tables::{FONT8X8_BASIC, VIK, VIRIDIS};

/// Fixed palette for u8 code layers, indexed by `value % 16`. Hand-picked, not derived
/// from any third-party palette.
const CATEGORICAL: [[u8; 3]; 16] = [
    [60, 60, 60],
    [220, 50, 50],
    [50, 110, 220],
    [60, 170, 80],
    [230, 160, 30],
    [150, 80, 190],
    [40, 190, 200],
    [240, 120, 180],
    [140, 100, 50],
    [180, 200, 60],
    [100, 100, 160],
    [250, 210, 80],
    [30, 120, 110],
    [200, 120, 100],
    [120, 180, 240],
    [230, 230, 230],
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmap {
    Viridis,
    Vik,
    Categorical,
}

impl Cmap {
    pub fn as_str(self) -> &'static str {
        match self {
            Cmap::Viridis => "viridis",
            Cmap::Vik => "vik",
            Cmap::Categorical => "categorical",
        }
    }

    pub fn parse(s: &str) -> Option<Cmap> {
        match s {
            "viridis" => Some(Cmap::Viridis),
            "vik" => Some(Cmap::Vik),
            "categorical" => Some(Cmap::Categorical),
            _ => None,
        }
    }
}

/// What the caller asked for; `None` means "use the layer's default".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderOpts {
    pub cmap: Option<Cmap>,
    pub range: Option<(f32, f32)>,
    pub log: bool,
    pub hillshade: bool,
}

/// The options actually used for one render, recorded in the sidecar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resolved {
    pub cmap: Cmap,
    pub range: (f32, f32),
    /// Min and max over the layer's finite values.
    pub data_range: (f32, f32),
    pub log: bool,
    pub hillshade: bool,
}

/// Row-major RGBA8 image; row 0 is north.
#[derive(Debug, Clone, PartialEq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug)]
pub enum RenderError {
    UnknownStage {
        name: String,
        valid: Vec<&'static str>,
    },
    UnknownLayer {
        stage: String,
        name: String,
        valid: Vec<&'static str>,
    },
    BadRange(String),
    LogNotAllowed(String),
    Engine(EngineError),
    Png(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::UnknownStage { name, valid } => write!(
                f,
                "unknown stage {name:?}; valid stages: {}",
                valid.join(", ")
            ),
            RenderError::UnknownLayer { stage, name, valid } => write!(
                f,
                "unknown layer {name:?} for stage {stage}; valid layers: {}",
                valid.join(", ")
            ),
            RenderError::BadRange(m) => write!(f, "bad range: {m}"),
            RenderError::LogNotAllowed(m) => write!(f, "log scale not allowed: {m}"),
            RenderError::Engine(e) => write!(f, "{e}"),
            RenderError::Png(m) => write!(f, "png encoding failed: {m}"),
        }
    }
}

impl std::error::Error for RenderError {}

impl From<EngineError> for RenderError {
    fn from(e: EngineError) -> Self {
        RenderError::Engine(e)
    }
}

/// The PIPELINE stage and output spec named `stage`/`layer`; unknown names list the
/// valid ones. Callers validate here before generating or touching the filesystem.
pub fn find_layer(
    stage: &str,
    layer: &str,
) -> Result<(&'static dyn Stage, &'static LayerSpec), RenderError> {
    let Some(s) = stages::find(stage) else {
        return Err(RenderError::UnknownStage {
            name: stage.to_owned(),
            valid: PIPELINE.iter().map(|s| s.name()).collect(),
        });
    };
    let Some(spec) = s.outputs().iter().find(|l| l.name == layer) else {
        return Err(RenderError::UnknownLayer {
            stage: s.name().to_owned(),
            name: layer.to_owned(),
            valid: s.outputs().iter().map(|l| l.name).collect(),
        });
    };
    Ok((s, spec))
}

/// Reads `stage/layer` from the stage map file this run produced (or found cached).
pub fn load_layer(
    run: &Run,
    stage: &str,
    layer: &str,
) -> Result<(Header, Layer, &'static LayerSpec), RenderError> {
    let (s, spec) = find_layer(stage, layer)?;
    let Some(record) = run.stages.iter().find(|r| r.name == s.name()) else {
        return Err(EngineError::Stage {
            stage: s.name(),
            message: "stage was not generated in this run".to_owned(),
        }
        .into());
    };
    let file = mapfile::read(&record.path).map_err(EngineError::from)?;
    let Some(found) = file.layers.into_iter().find(|l| l.name == spec.name) else {
        return Err(EngineError::Stage {
            stage: s.name(),
            message: format!("map file lacks layer {}", spec.name),
        }
        .into());
    };
    Ok((file.header, found, spec))
}

/// Min and max over the finite values; `(0, 0)` when there are none.
fn finite_range(data: &LayerData) -> (f32, f32) {
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    let mut see = |v: f32| {
        if v.is_finite() {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    };
    match data {
        LayerData::F32(v) => v.iter().copied().for_each(&mut see),
        LayerData::U8(v) => v.iter().map(|&b| f32::from(b)).for_each(&mut see),
    }
    if lo > hi { (0.0, 0.0) } else { (lo, hi) }
}

/// Fills in defaults and validates the caller's options against the layer.
pub fn resolve(
    spec: &LayerSpec,
    data: &LayerData,
    opts: &RenderOpts,
) -> Result<Resolved, RenderError> {
    let data_range = finite_range(data);
    let is_code = matches!(data, LayerData::U8(_));
    let cmap = opts.cmap.unwrap_or(if is_code {
        Cmap::Categorical
    } else if spec.signed {
        Cmap::Vik
    } else {
        Cmap::Viridis
    });
    let range = match opts.range {
        Some((lo, hi)) => {
            if !lo.is_finite() || !hi.is_finite() || lo >= hi {
                return Err(RenderError::BadRange(format!(
                    "min {lo} and max {hi} must be finite with min below max"
                )));
            }
            (lo, hi)
        }
        None if spec.signed => {
            let m = data_range.0.abs().max(data_range.1.abs());
            if m > 0.0 { (-m, m) } else { (-1.0, 1.0) }
        }
        None => {
            let (lo, hi) = data_range;
            if lo < hi { (lo, hi) } else { (lo, lo + 1.0) }
        }
    };
    if opts.log {
        if is_code {
            return Err(RenderError::LogNotAllowed(format!(
                "log scale is refused for the u8 code layer {}",
                spec.name
            )));
        }
        if range.0 <= 0.0 {
            return Err(RenderError::LogNotAllowed(format!(
                "log scale needs a range minimum above 0, got [{}, {}]",
                range.0, range.1
            )));
        }
    }
    Ok(Resolved {
        cmap,
        range,
        data_range,
        log: opts.log,
        hillshade: opts.hillshade,
    })
}

/// Colour-table index for `v`: the range minimum maps to 0, the maximum to 255,
/// values outside clamp to the ends (log10 scaling when `r.log`).
fn colour_index(v: f32, r: &Resolved) -> u8 {
    let (lo, hi) = (f64::from(r.range.0), f64::from(r.range.1));
    let v = f64::from(v);
    let t = if r.log {
        if v > 0.0 {
            (v.log10() - lo.log10()) / (hi.log10() - lo.log10())
        } else {
            0.0
        }
    } else {
        (v - lo) / (hi - lo)
    };
    // NaN (non-finite input) falls to index 0.
    let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
    // t in [0, 1], so the rounded product fits in u8.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let i = (t * 255.0).round() as u8;
    i
}

fn categorical(v: f32) -> [u8; 3] {
    if !v.is_finite() {
        return CATEGORICAL[0];
    }
    // floor(v) mod 16 for an f32 code value.
    #[allow(clippy::cast_possible_truncation)]
    let i = (f64::from(v).floor() as i64).rem_euclid(16);
    CATEGORICAL[usize::try_from(i).unwrap_or(0)]
}

/// One pixel per cell, row 0 = north. `shade` (one factor per cell) multiplies RGB.
pub fn render_layer(data: &LayerData, w: u32, h: u32, r: &Resolved, shade: Option<&[f32]>) -> Rgba {
    let rgb_of = |v: f32| match r.cmap {
        Cmap::Categorical => categorical(v),
        Cmap::Viridis => VIRIDIS[usize::from(colour_index(v, r))],
        Cmap::Vik => VIK[usize::from(colour_index(v, r))],
    };
    let values: Box<dyn Iterator<Item = f32>> = match data {
        LayerData::F32(v) => Box::new(v.iter().copied()),
        LayerData::U8(v) => Box::new(v.iter().map(|&b| f32::from(b))),
    };
    let n = usize::try_from(u64::from(w) * u64::from(h)).unwrap_or(usize::MAX);
    let mut pixels = Vec::with_capacity(n.saturating_mul(4));
    for (i, v) in values.take(n).enumerate() {
        let rgb = rgb_of(v);
        let s = shade.and_then(|s| s.get(i)).copied().unwrap_or(1.0);
        for c in rgb {
            pixels.push(scale_channel(c, s));
        }
        pixels.push(255);
    }
    Rgba {
        width: w,
        height: h,
        pixels,
    }
}

fn scale_channel(c: u8, s: f32) -> u8 {
    if s == 1.0 {
        return c;
    }
    let v = (f32::from(c) * s).round().clamp(0.0, 255.0);
    // Clamped to [0, 255] above.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let out = v as u8;
    out
}

/// Width in pixels of the legend strip that `legend` draws.
pub const LEGEND_WIDTH: u32 = 240;
/// Share of light that reaches a surface facing away from the sun.
const AMBIENT: f64 = 0.35;
/// Heights are exaggerated this much before shading so gentle relief still reads.
const VERTICAL_EXAGGERATION: f64 = 2.0;

/// Draws `text` with the embedded 8x8 font at `scale`; chars outside ASCII draw '?'.
fn draw_text(img: &mut Rgba, x: u32, y: u32, scale: u32, text: &str, rgb: [u8; 3]) {
    let _ = (img, x, y, scale, text, rgb, FONT8X8_BASIC);
}

/// Per-cell shade factor from a NW sun at 45 degrees (Lambert, D-13).
pub fn hillshade(height: &[f32], w: u32, h: u32, metres_per_cell: f64) -> Vec<f32> {
    let _ = (w, h, metres_per_cell, AMBIENT, VERTICAL_EXAGGERATION);
    vec![1.0; height.len()]
}

/// "{value} {units}" label used at the colour-bar ends.
fn value_label(v: f32, units: &str) -> String {
    let _ = (v, units);
    String::new()
}

/// The legend strip: names, units, colour bar with max/min labels, and a km scale bar.
pub fn legend(
    r: &Resolved,
    spec: &LayerSpec,
    stage: &str,
    metres_per_cell: f64,
    map_height: u32,
) -> Rgba {
    let _ = (r, spec, stage, metres_per_cell, map_height);
    Rgba {
        width: 0,
        height: 0,
        pixels: Vec::new(),
    }
}

/// `map` with `legend` placed to its right.
pub fn compose_with_legend(map: &Rgba, legend: &Rgba) -> Rgba {
    let _ = legend;
    map.clone()
}

/// Encodes `img` as an 8-bit RGBA PNG.
pub fn encode_png(img: &Rgba) -> Result<Vec<u8>, RenderError> {
    let png_err = |e: png::EncodingError| RenderError::Png(e.to_string());
    let mut buf = Vec::new();
    let mut enc = png::Encoder::new(&mut buf, img.width, img.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    let mut writer = enc.write_header().map_err(png_err)?;
    writer.write_image_data(&img.pixels).map_err(png_err)?;
    writer.finish().map_err(png_err)?;
    Ok(buf)
}

/// The JSON sidecar for one rendered layer (VWR-01, D-18). Seeds are decimal strings
/// and hashes hex strings (Pitfall 5).
pub fn sidecar(
    run: &Run,
    header: &Header,
    spec: &LayerSpec,
    r: &Resolved,
    png_name: &str,
    legend: bool,
) -> Value {
    let cache_key = run
        .stages
        .iter()
        .find(|s| s.name == header.stage)
        .map_or(header.cache_key, |s| s.cache_key);
    json!({
        "schema_version": SCHEMA_VERSION,
        "engine_version": ENGINE_VERSION,
        "seed": header.seed.to_string(),
        "k": [header.k.0, header.k.1],
        "stage": header.stage,
        "stage_code_version": header.stage_code_version,
        "layer": spec.name,
        "units": spec.units,
        "meaning": spec.meaning,
        "range": [r.range.0, r.range.1],
        "data_range": [r.data_range.0, r.data_range.1],
        "colour_map": r.cmap.as_str(),
        "log": r.log,
        "hillshade": r.hillshade,
        "legend": legend,
        "param_hash": hex(&run.param_hash),
        "cache_key": hex(&cache_key),
        "width": header.width,
        "height": header.height,
        "metres_per_cell": header.metres_per_cell,
        "png": png_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tethys_engine::mapfile::DType;

    fn spec(signed: bool, dtype: DType, units: &'static str) -> LayerSpec {
        LayerSpec {
            name: "test",
            units,
            meaning: "test layer",
            valid: (-10_000.0, 10_000.0),
            dtype,
            signed,
        }
    }

    fn resolved(cmap: Cmap, range: (f32, f32), log: bool) -> Resolved {
        Resolved {
            cmap,
            range,
            data_range: range,
            log,
            hillshade: false,
        }
    }

    const NO_OPTS: RenderOpts = RenderOpts {
        cmap: None,
        range: None,
        log: false,
        hillshade: false,
    };

    #[test]
    fn scaling_maps_range_ends_and_clamps() {
        let r = resolved(Cmap::Viridis, (0.0, 10.0), false);
        assert_eq!(colour_index(0.0, &r), 0);
        assert_eq!(colour_index(10.0, &r), 255);
        assert_eq!(colour_index(-5.0, &r), 0);
        assert_eq!(colour_index(15.0, &r), 255);
        let r = resolved(Cmap::Viridis, (1.0, 100.0), true);
        assert!(matches!(colour_index(10.0, &r), 127 | 128));
    }

    #[test]
    fn signed_default_range_is_symmetric_vik_centred_on_zero() {
        let data = LayerData::F32(vec![-300.0, 1200.0, 0.0, 5.0]);
        let r = resolve(&spec(true, DType::F32, "m"), &data, &NO_OPTS).unwrap();
        assert_eq!(r.range, (-1200.0, 1200.0));
        assert_eq!(r.data_range, (-300.0, 1200.0));
        assert_eq!(r.cmap, Cmap::Vik);
        assert!(matches!(colour_index(0.0, &r), 127 | 128));
    }

    #[test]
    fn flat_layer_widens_range_and_renders() {
        let data = LayerData::F32(vec![5.0; 6]);
        let r = resolve(&spec(false, DType::F32, "m"), &data, &NO_OPTS).unwrap();
        assert_eq!(r.range, (5.0, 6.0));
        let img = render_layer(&data, 3, 2, &r, None);
        assert_eq!(img.pixels.len(), 3 * 2 * 4);
        assert_eq!(&img.pixels[..3], &VIRIDIS[0]);
        let zeros = LayerData::F32(vec![0.0; 4]);
        let r = resolve(&spec(true, DType::F32, "m"), &zeros, &NO_OPTS).unwrap();
        assert_eq!(r.range, (-1.0, 1.0));
    }

    #[test]
    fn log_is_refused_for_nonpositive_ranges_and_code_layers() {
        let log = RenderOpts {
            log: true,
            ..NO_OPTS
        };
        let height = LayerData::F32(vec![-300.0, 1200.0]);
        let e = resolve(&spec(true, DType::F32, "m"), &height, &log).unwrap_err();
        assert!(matches!(e, RenderError::LogNotAllowed(_)), "{e}");
        let codes = LayerData::U8(vec![1, 2, 3]);
        let e = resolve(&spec(false, DType::U8, "code"), &codes, &log).unwrap_err();
        assert!(matches!(e, RenderError::LogNotAllowed(_)), "{e}");
        let positive = LayerData::F32(vec![1.0, 100.0]);
        assert!(resolve(&spec(false, DType::F32, "m"), &positive, &log).is_ok());
    }

    #[test]
    fn draw_text_maps_non_ascii_to_question_mark() {
        let blank = || Rgba {
            width: 16,
            height: 16,
            pixels: vec![0; 16 * 16 * 4],
        };
        let mut accented = blank();
        let mut question = blank();
        draw_text(&mut accented, 0, 0, 1, "\u{e9}", [255, 255, 255]);
        draw_text(&mut question, 0, 0, 1, "?", [255, 255, 255]);
        assert_eq!(accented.pixels, question.pixels);
        assert_ne!(question.pixels, blank().pixels, "? glyph drew nothing");
    }

    #[test]
    fn hillshade_lights_north_west_facing_slopes() {
        let (w, h) = (5_u32, 5_u32);
        let plane = |sign: f32| -> Vec<f32> {
            (0..h)
                .flat_map(|z| (0..w).map(move |x| sign * 10.0 * (x + z) as f32))
                .collect()
        };
        // Rising toward the south-east = slope facing north-west, toward the sun.
        let lit = hillshade(&plane(1.0), w, h, 20.0);
        let dark = hillshade(&plane(-1.0), w, h, 20.0);
        assert!(lit[12] > dark[12], "lit {} dark {}", lit[12], dark[12]);
        let flat = hillshade(&[0.0; 25], w, h, 20.0);
        let expected = 0.35 + (1.0 - 0.35) * 0.707_106_78;
        for s in flat {
            assert!((f64::from(s) - expected).abs() < 1e-6, "flat shade {s}");
        }
    }

    #[test]
    fn legend_matches_map_height_and_compose_appends_strip() {
        let r = resolved(Cmap::Vik, (-1200.0, 1200.0), false);
        let s = spec(true, DType::F32, "m");
        let strip = legend(&r, &s, "relief", 160.0, 300);
        assert_eq!((strip.width, strip.height), (LEGEND_WIDTH, 300));
        assert_eq!(strip.pixels.len(), (LEGEND_WIDTH * 300 * 4) as usize);
        let map = render_layer(&LayerData::F32(vec![0.0; 50 * 300]), 50, 300, &r, None);
        let both = compose_with_legend(&map, &strip);
        assert_eq!((both.width, both.height), (50 + LEGEND_WIDTH, 300));
        assert_eq!(both.pixels.len(), ((50 + LEGEND_WIDTH) * 300 * 4) as usize);
    }

    #[test]
    fn height_legend_labels_show_metres() {
        assert_eq!(value_label(1200.0, "m"), "1200 m");
        assert_eq!(value_label(-3571.96, "m"), "-3572 m");
    }
}
