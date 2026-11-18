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

use tables::{VIK, VIRIDIS};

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
