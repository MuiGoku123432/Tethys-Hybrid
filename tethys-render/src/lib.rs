//! The one render core (D-13, DEC-A15): stage layer -> colour-mapped RGBA at one pixel
//! per cell -> PNG, plus the JSON sidecar. The CLI and the viewer both call these
//! functions; there is no second render path.

pub mod catalogue;
pub mod cell;
pub mod profile;
mod tables;
pub mod view;
pub mod world;

use std::fmt;
use std::sync::LazyLock;

use serde_json::{Value, json};
use tethys_engine::mapfile::{self, Header, Layer, LayerData};
use tethys_engine::pipeline::{EngineError, LayerSpec, Run, Stage};
use tethys_engine::stages::preview::ErosionPreview;
use tethys_engine::stages::{self, PIPELINE};
use tethys_engine::{ENGINE_VERSION, SCHEMA_VERSION, hex};

use tables::FONT8X8_BASIC;
pub use tables::{CYCLIC, VIK, VIRIDIS};

/// Fixed palette for u8 code layers, indexed by `value % 16`. Hand-picked, not derived
/// from any third-party palette.
pub const CATEGORICAL: [[u8; 3]; 16] = [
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

/// Metres relative to sea level. A common range keeps elevation colours
/// comparable across seeds and detail levels on the 2D map.
const ELEVATION_RANGE: (f32, f32) = (-8000.0, 8000.0);

static ELEVATION: LazyLock<[[u8; 3]; 256]> = LazyLock::new(|| {
    // Indices 127 and 128 straddle sea level: no muddy blend at the shore.
    let stops: &[(usize, [u8; 3])] = &[
        (0, [14, 41, 73]),
        (96, [36, 96, 132]),
        (127, [99, 168, 180]),
        (128, [83, 153, 94]),
        (139, [155, 181, 104]),
        (153, [222, 199, 111]),
        (171, [226, 154, 79]),
        (198, [202, 92, 61]),
        (255, [141, 48, 51]),
    ];
    std::array::from_fn(|i| {
        let pair = stops.windows(2).find(|pair| i <= pair[1].0).unwrap();
        let ((lo, a), (hi, b)) = (pair[0], pair[1]);
        let t = (i - lo) as f32 / (hi - lo) as f32;
        std::array::from_fn(|c| {
            (f32::from(a[c]) + (f32::from(b[c]) - f32::from(a[c])) * t).round() as u8
        })
    })
});

/// Unshaded RGB for a surface elevation on the default metre scale.
pub fn elevation_colour(metres: f32) -> [u8; 3] {
    let (lo, hi) = ELEVATION_RANGE;
    let t = (f64::from(metres) - f64::from(lo)) / f64::from(hi - lo);
    ELEVATION[usize::from(palette_index(t))]
}

/// Units string of an axial direction layer (tectonics/fold_dir): such layers default
/// to [`Cmap::Cyclic`] over 0..180 degrees (D-13).
pub const AXIAL_UNITS: &str = "degrees (axial)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmap {
    Elevation,
    Viridis,
    Vik,
    Categorical,
    /// The periodic [`CYCLIC`] table, for directions where the range ends meet.
    Cyclic,
}

impl Cmap {
    pub fn as_str(self) -> &'static str {
        match self {
            Cmap::Elevation => "elevation",
            Cmap::Viridis => "viridis",
            Cmap::Vik => "vik",
            Cmap::Categorical => "categorical",
            Cmap::Cyclic => "cyclic",
        }
    }

    /// The same continuous palette is used by the map and both legends.
    pub fn table(self) -> Option<&'static [[u8; 3]; 256]> {
        match self {
            Cmap::Elevation => Some(&ELEVATION),
            Cmap::Viridis => Some(&VIRIDIS),
            Cmap::Vik => Some(&VIK),
            Cmap::Cyclic => Some(&CYCLIC),
            Cmap::Categorical => None,
        }
    }

    pub fn parse(s: &str) -> Option<Cmap> {
        match s {
            "elevation" => Some(Cmap::Elevation),
            "viridis" => Some(Cmap::Viridis),
            "vik" => Some(Cmap::Vik),
            "categorical" => Some(Cmap::Categorical),
            "cyclic" => Some(Cmap::Cyclic),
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
        LayerData::U16(v) => v.iter().map(|&b| f32::from(b)).for_each(&mut see),
    }
    if lo > hi { (0.0, 0.0) } else { (lo, hi) }
}

/// Fills in defaults and validates the caller's options against the layer. Code
/// layers default to categorical, [`AXIAL_UNITS`] layers to cyclic over 0..180,
/// surface elevations to the elevation palette, other signed layers to vik over
/// a symmetric range, and the rest to viridis.
pub fn resolve(
    spec: &LayerSpec,
    data: &LayerData,
    opts: &RenderOpts,
) -> Result<Resolved, RenderError> {
    let data_range = finite_range(data);
    let is_code = matches!(data, LayerData::U8(_));
    let axial_default = opts.cmap.is_none() && spec.units == AXIAL_UNITS;
    let cmap = opts.cmap.unwrap_or(if is_code {
        Cmap::Categorical
    } else if axial_default {
        Cmap::Cyclic
    } else if spec.units == "m"
        && matches!(
            spec.name,
            "height" | "elevation" | "base_elevation" | "preview_height"
        )
    {
        Cmap::Elevation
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
        None if cmap == Cmap::Elevation => ELEVATION_RANGE,
        None if axial_default => (0.0, 180.0),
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
pub fn colour_index(v: f32, r: &Resolved) -> u8 {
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
    palette_index(t)
}

fn palette_index(t: f64) -> u8 {
    // NaN (non-finite input) falls to index 0.
    let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
    // t in [0, 1], so the rounded product fits in u8.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let i = (t * 255.0).round() as u8;
    i
}

pub fn categorical(v: f32) -> [u8; 3] {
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
    let table = r.cmap.table();
    let rgb_of = |v: f32| match table {
        Some(table) => table[usize::from(colour_index(v, r))],
        None => categorical(v),
    };
    let values: Box<dyn Iterator<Item = f32>> = match data {
        LayerData::F32(v) => Box::new(v.iter().copied()),
        LayerData::U8(v) => Box::new(v.iter().map(|&b| f32::from(b))),
        LayerData::U16(v) => Box::new(v.iter().map(|&b| f32::from(b))),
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
/// The default hillshade stage/layer (research A7); [`hillshade_source`] names the pair
/// for a given stage.
pub const HILLSHADE_SOURCE: &str = "relief/height";
/// Share of light that reaches a surface facing away from the sun.
const AMBIENT: f64 = 0.35;
/// Heights are exaggerated this much before shading so gentle relief still reads.
const VERTICAL_EXAGGERATION: f64 = 2.0;

const LEGEND_BG: [u8; 3] = [24, 24, 24];
const LEGEND_FG: [u8; 3] = [235, 235, 235];
const LEGEND_PAD: u32 = 8;
/// Scale-bar lengths tried, longest first.
const SCALE_KM: [u32; 7] = [100, 50, 20, 10, 5, 2, 1];

/// Fills a rectangle with opaque `rgb`, clipped to the image.
fn fill_rect(img: &mut Rgba, x: u32, y: u32, w: u32, h: u32, rgb: [u8; 3]) {
    let x_end = x.saturating_add(w).min(img.width);
    let y_end = y.saturating_add(h).min(img.height);
    for yy in y..y_end {
        for xx in x..x_end {
            let i = (yy as usize * img.width as usize + xx as usize) * 4;
            img.pixels[i..i + 3].copy_from_slice(&rgb);
            img.pixels[i + 3] = 255;
        }
    }
}

/// Draws `text` with the embedded 8x8 font at `scale`; chars outside ASCII draw '?'.
fn draw_text(img: &mut Rgba, x: u32, y: u32, scale: u32, text: &str, rgb: [u8; 3]) {
    let advance = 8_u32.saturating_mul(scale);
    let mut cx = x;
    for c in text.chars() {
        let code = if c.is_ascii() {
            c as usize
        } else {
            usize::from(b'?')
        };
        for (row, bits) in (0_u32..).zip(FONT8X8_BASIC[code]) {
            for col in 0..8_u32 {
                if bits >> col & 1 == 1 {
                    let px = cx.saturating_add(col * scale);
                    let py = y.saturating_add(row * scale);
                    fill_rect(img, px, py, scale, scale, rgb);
                }
            }
        }
        cx = cx.saturating_add(advance);
    }
}

/// Per-cell shade factor from a NW sun at 45 degrees (Lambert, D-13): central
/// differences with clamped edge neighbours, shade = AMBIENT + (1 - AMBIENT) x max(0,
/// n . L). Panics if `height.len() != w * h`.
pub fn hillshade(height: &[f32], w: u32, h: u32, metres_per_cell: f64) -> Vec<f32> {
    let (w, h) = (w as usize, h as usize);
    assert_eq!(height.len(), w * h, "hillshade: height is not w x h");
    // Light vector in (x east, z south, up): sun in the north-west, 45 degrees up.
    let (lx, lz, ly) = (-0.5, -0.5, std::f64::consts::FRAC_1_SQRT_2);
    let at = |x: usize, z: usize| f64::from(height[z * w + x]);
    let slope = |a: f64, b: f64, cells: usize| {
        if cells == 0 {
            0.0
        } else {
            (b - a) * VERTICAL_EXAGGERATION / (cells as f64 * metres_per_cell)
        }
    };
    let mut out = Vec::with_capacity(w * h);
    for z in 0..h {
        let (zn, zs) = (z.saturating_sub(1), (z + 1).min(h - 1));
        for x in 0..w {
            let (xw, xe) = (x.saturating_sub(1), (x + 1).min(w - 1));
            let dzdx = slope(at(xw, z), at(xe, z), xe - xw);
            let dzdz = slope(at(x, zn), at(x, zs), zs - zn);
            let (nx, nz) = (-dzdx, -dzdz);
            let s = ((nx * lx + nz * lz + ly) / (nx * nx + nz * nz + 1.0).sqrt()).max(0.0);
            // Shade lies in [AMBIENT, 1], well inside f32.
            #[allow(clippy::cast_possible_truncation)]
            out.push((AMBIENT + (1.0 - AMBIENT) * s) as f32);
        }
    }
    out
}

/// The stage/layer pair whose heights shade a render of `stage` (D-24). The erosion
/// preview is shaded from its own heights so it reads as eroded terrain; every other
/// stage uses the [`HILLSHADE_SOURCE`] pair. The preview's names come from its stage
/// definition, so a rename in the engine cannot desynchronise the two.
pub fn hillshade_source(stage: &str) -> (&'static str, &'static str) {
    let preview: &dyn Stage = &ErosionPreview;
    match preview.outputs().first() {
        Some(layer) if stage == preview.name() => (preview.name(), layer.name),
        _ => ("relief", "height"),
    }
}

/// The hillshade for a `width` x `height` render of `stage` in `run`, computed from
/// the [`hillshade_source`] pair for that stage. The one setup shared by `tethys
/// render`, `tethys serve` and the native viewer.
///
/// # Errors
///
/// Fails when the source pair was not generated in `run`, is not an f32 layer, or its
/// dimensions differ from `width` x `height`.
pub fn hillshade_for(
    run: &Run,
    stage: &str,
    width: u32,
    height: u32,
) -> Result<Vec<f32>, RenderError> {
    let (source_stage, source_layer) = hillshade_source(stage);
    let (hh, layer, _) = load_layer(run, source_stage, source_layer)?;
    let source_error = |problem: &str| {
        RenderError::Engine(EngineError::Stage {
            stage: source_stage,
            message: format!("hillshade source {source_stage}/{source_layer} {problem}"),
        })
    };
    let LayerData::F32(values) = &layer.data else {
        return Err(source_error("is not an f32 layer"));
    };
    if (hh.width, hh.height) != (width, height) {
        return Err(source_error("dimensions differ from the rendered layer"));
    }
    Ok(hillshade(values, hh.width, hh.height, hh.metres_per_cell))
}

/// Compact number for legend labels; never prints "-0".
pub fn format_value(v: f32) -> String {
    let v = if v == 0.0 { 0.0 } else { v };
    let a = v.abs();
    if a >= 100.0 || v.fract() == 0.0 {
        format!("{v:.0}")
    } else if a >= 1.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.3}")
    }
}

/// "{value} {units}" label used at the colour-bar ends; long unit descriptions (code
/// tables) are shown in the wrapped units text instead.
pub fn value_label(v: f32, units: &str) -> String {
    let value = format_value(v);
    if units.is_empty() || units.len() > 6 || units.contains(char::is_whitespace) {
        value
    } else {
        format!("{value} {units}")
    }
}

/// Greedy word wrap to `max_chars` per line; words longer than a line are split.
fn wrap(text: &str, max_chars: usize) -> Vec<String> {
    let max_chars = max_chars.max(1);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let chars: Vec<char> = word.chars().collect();
        for piece in chars.chunks(max_chars) {
            let piece: String = piece.iter().collect();
            if line.is_empty() {
                line = piece;
            } else if line.chars().count() + 1 + piece.chars().count() <= max_chars {
                line.push(' ');
                line.push_str(&piece);
            } else {
                lines.push(std::mem::replace(&mut line, piece));
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The legend strip: names, units, colour bar (top = range max) with max/min labels,
/// "log" when log scaling is on, and a km scale bar measured in map pixels.
pub fn legend(
    r: &Resolved,
    spec: &LayerSpec,
    stage: &str,
    metres_per_cell: f64,
    map_height: u32,
) -> Rgba {
    let width = LEGEND_WIDTH;
    let mut img = Rgba {
        width,
        height: map_height,
        pixels: [LEGEND_BG[0], LEGEND_BG[1], LEGEND_BG[2], 255]
            .repeat(width as usize * map_height as usize),
    };
    let s = if map_height >= 1024 { 2 } else { 1 };
    let (ch, lh, pad) = (8 * s, 10 * s, LEGEND_PAD);
    let max_chars = ((width - 2 * pad) / ch) as usize;

    let mut lines = vec![stage.to_owned(), spec.name.to_owned()];
    lines.extend(wrap(spec.units, max_chars));
    if r.log {
        lines.push("log".to_owned());
    }
    let mut y = pad;
    for line in &lines {
        draw_text(&mut img, pad, y, s, line, LEGEND_FG);
        y += lh;
    }
    let bar_top = y + lh / 2;

    // Scale bar block at the bottom: label below a bar of thickness 3s.
    let label_y = map_height.saturating_sub(pad + ch);
    let sb_y = label_y.saturating_sub(2 * s + 3 * s);
    let avail = f64::from(width - 2 * pad);
    if metres_per_cell.is_finite() && metres_per_cell > 0.0 {
        let px = |km: u32| f64::from(km) * 1000.0 / metres_per_cell;
        let km = SCALE_KM
            .into_iter()
            .find(|&km| px(km) <= avail)
            .unwrap_or(1);
        // Bounded by `avail` (or by one km at absurd scales), so it fits in u32.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let len = px(km).round().clamp(1.0, avail) as u32;
        fill_rect(&mut img, pad, sb_y, len, 3 * s, LEGEND_FG);
        draw_text(&mut img, pad, label_y, s, &format!("{km} km"), LEGEND_FG);
    }

    let bar_bottom = sb_y.saturating_sub(lh);
    if bar_bottom > bar_top + 1 {
        let bar_w = 16 * s;
        let span = f64::from(bar_bottom - 1 - bar_top);
        for yy in bar_top..bar_bottom {
            let t = 1.0 - f64::from(yy - bar_top) / span;
            // t in [0, 1], so the index fits in u8.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let idx = usize::from((t * 255.0).round() as u8);
            let rgb = match r.cmap.table() {
                Some(table) => table[idx],
                None => {
                    let (lo, hi) = (f64::from(r.range.0), f64::from(r.range.1));
                    // Range values are f32, so the interpolated value is too.
                    #[allow(clippy::cast_possible_truncation)]
                    let v = (lo + t * (hi - lo)).round() as f32;
                    categorical(v)
                }
            };
            fill_rect(&mut img, pad, yy, bar_w, 1, rgb);
        }
        let label_x = pad + bar_w + 6;
        let max_label = value_label(r.range.1, spec.units);
        let min_label = value_label(r.range.0, spec.units);
        draw_text(&mut img, label_x, bar_top, s, &max_label, LEGEND_FG);
        draw_text(
            &mut img,
            label_x,
            bar_bottom.saturating_sub(ch),
            s,
            &min_label,
            LEGEND_FG,
        );
        if r.cmap == Cmap::Cyclic {
            // The mid label (90 for 0..180 degrees) shows where the colour wheel turns.
            let mid = r.range.0 + (r.range.1 - r.range.0) / 2.0;
            let mid_y = (bar_top + bar_bottom) / 2;
            let mid_label = value_label(mid, spec.units);
            draw_text(
                &mut img,
                label_x,
                mid_y.saturating_sub(ch / 2),
                s,
                &mid_label,
                LEGEND_FG,
            );
        }
    }
    img
}

/// `map` with `legend` placed to its right (rows below a shorter image are black).
pub fn compose_with_legend(map: &Rgba, legend: &Rgba) -> Rgba {
    let width = map.width + legend.width;
    let height = map.height.max(legend.height);
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    let row = |img: &Rgba, y: u32, out: &mut Vec<u8>| {
        let n = img.width as usize * 4;
        if y < img.height {
            let start = y as usize * n;
            out.extend_from_slice(&img.pixels[start..start + n]);
        } else {
            out.extend(std::iter::repeat_n([0, 0, 0, 255], img.width as usize).flatten());
        }
    };
    for y in 0..height {
        row(map, y, &mut pixels);
        row(legend, y, &mut pixels);
    }
    Rgba {
        width,
        height,
        pixels,
    }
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
        "hillshade_source": if r.hillshade {
            let (stage, layer) = hillshade_source(&header.stage);
            Value::from(format!("{stage}/{layer}"))
        } else {
            Value::Null
        },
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
    fn elevation_maps_share_the_3d_colours_at_sea_level_and_in_the_highlands() {
        let heights = vec![-6000.0, -0.1, 0.0, 750.0, 4000.0, 7000.0];
        let data = LayerData::F32(heights.clone());
        for name in ["height", "elevation", "base_elevation", "preview_height"] {
            let layer = LayerSpec {
                name,
                ..spec(true, DType::F32, "m")
            };
            let r = resolve(&layer, &data, &NO_OPTS).unwrap();
            assert_eq!(r.cmap, Cmap::Elevation);
            let image = render_layer(&data, heights.len() as u32, 1, &r, None);
            for (y, pixel) in heights.iter().zip(image.pixels.as_chunks::<4>().0) {
                assert_eq!(&pixel[..3], &elevation_colour(*y));
            }
            let manual = RenderOpts {
                cmap: Some(Cmap::Vik),
                ..NO_OPTS
            };
            assert_eq!(resolve(&layer, &data, &manual).unwrap().cmap, Cmap::Vik);
        }
        let [_, g, b] = elevation_colour(-0.1);
        assert!(b > g);
        let [r, g, _] = elevation_colour(0.0);
        assert!(g > r);
        let [r, g, _] = elevation_colour(7000.0);
        assert!(r > g);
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
        let expected = 0.35 + (1.0 - 0.35) * std::f64::consts::FRAC_1_SQRT_2;
        for s in flat {
            assert!((f64::from(s) - expected).abs() < 1e-6, "flat shade {s}");
        }
    }

    #[test]
    fn hillshade_source_is_the_preview_itself_and_relief_for_every_other_stage() {
        let preview: &dyn Stage = &ErosionPreview;
        assert_eq!(
            hillshade_source(preview.name()),
            (preview.name(), preview.outputs()[0].name)
        );
        for stage in PIPELINE.iter().filter(|s| s.name() != preview.name()) {
            let (s, l) = hillshade_source(stage.name());
            assert_eq!(
                format!("{s}/{l}"),
                HILLSHADE_SOURCE,
                "stage {}",
                stage.name()
            );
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
    fn cyclic_parses_and_prints_as_cyclic() {
        assert_eq!(Cmap::parse("cyclic"), Some(Cmap::Cyclic));
        assert_eq!(Cmap::Cyclic.as_str(), "cyclic");
    }

    #[test]
    fn axial_layers_default_to_cyclic_over_0_to_180_unless_a_map_is_given() {
        let data = LayerData::F32(vec![10.0, 95.0, 170.0]);
        let axial = spec(false, DType::F32, AXIAL_UNITS);
        let r = resolve(&axial, &data, &NO_OPTS).unwrap();
        assert_eq!((r.cmap, r.range), (Cmap::Cyclic, (0.0, 180.0)));
        let viridis = RenderOpts {
            cmap: Some(Cmap::Viridis),
            ..NO_OPTS
        };
        let r = resolve(&axial, &data, &viridis).unwrap();
        assert_eq!(r.cmap, Cmap::Viridis);
        let r = resolve(&spec(false, DType::F32, "degrees"), &data, &NO_OPTS).unwrap();
        assert_eq!(
            r.cmap,
            Cmap::Viridis,
            "only the exact axial units pick cyclic"
        );
    }

    #[test]
    fn cyclic_renders_from_the_cyclic_table_and_its_ends_match() {
        let r = resolved(Cmap::Cyclic, (0.0, 180.0), false);
        let img = render_layer(&LayerData::F32(vec![0.0, 180.0]), 2, 1, &r, None);
        assert_eq!(&img.pixels[..3], &CYCLIC[0]);
        assert_eq!(&img.pixels[4..7], &CYCLIC[255]);
        let strip = legend(
            &r,
            &spec(false, DType::F32, AXIAL_UNITS),
            "tectonics",
            400.0,
            300,
        );
        assert_eq!((strip.width, strip.height), (LEGEND_WIDTH, 300));
    }

    #[test]
    fn height_legend_labels_show_metres() {
        assert_eq!(value_label(1200.0, "m"), "1200 m");
        assert_eq!(value_label(-3571.96, "m"), "-3572 m");
    }
}
