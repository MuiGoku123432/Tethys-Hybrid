//! Binary map container (D-04): one file per stage holding its named layers.
//!
//! Little-endian. Layout, in this fixed order:
//! magic `TETHYSMF`, schema u32, engine_version str, stage str, stage_code_version u32,
//! seed u64, k_x i32, k_z i32, metres_per_cell f64, origin_x i64, origin_z i64,
//! width u32, height u32, param_hash [u8; 32], cache_key [u8; 32],
//! n_inputs u16 then {stage str, layer str, file hash [u8; 32]} each,
//! n_layers u16 then {name str, dtype u8 (0 = f32, 1 = u8), offset u64, len u64} each,
//! then the payloads, row-major (rows north to south, columns west to east).
//! A str is a u16 byte length followed by UTF-8. Offsets are absolute.
//! No field holds a timestamp, path or hostname.

use std::fmt;
use std::path::Path;

use crate::pipeline::LayerSpec;
use crate::write_atomic;

pub const MAGIC: [u8; 8] = *b"TETHYSMF";

/// Longest string field, in bytes.
const MAX_STR: usize = 256;
/// Most inputs or layers one file may declare.
const MAX_ENTRIES: usize = 64;
/// Largest width or height, in cells.
const MAX_DIM: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DType {
    F32,
    U8,
}

impl DType {
    fn code(self) -> u8 {
        match self {
            DType::F32 => 0,
            DType::U8 => 1,
        }
    }

    fn size(self) -> usize {
        match self {
            DType::F32 => 4,
            DType::U8 => 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LayerData {
    F32(Vec<f32>),
    U8(Vec<u8>),
}

impl LayerData {
    pub fn dtype(&self) -> DType {
        match self {
            LayerData::F32(_) => DType::F32,
            LayerData::U8(_) => DType::U8,
        }
    }

    fn len(&self) -> usize {
        match self {
            LayerData::F32(v) => v.len(),
            LayerData::U8(v) => v.len(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub name: String,
    pub data: LayerData,
}

/// One upstream layer a stage read, with the blake3 of the file it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputRef {
    pub stage: String,
    pub layer: String,
    pub hash: [u8; 32],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    pub schema_version: u32,
    pub engine_version: String,
    pub stage: String,
    pub stage_code_version: u32,
    pub seed: u64,
    pub k: (i32, i32),
    pub metres_per_cell: f64,
    /// North-west corner of the domain, in blocks.
    pub origin_x: i64,
    pub origin_z: i64,
    pub width: u32,
    pub height: u32,
    pub param_hash: [u8; 32],
    pub cache_key: [u8; 32],
    pub inputs: Vec<InputRef>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapFile {
    pub header: Header,
    pub layers: Vec<Layer>,
}

#[derive(Debug)]
pub enum MapFileError {
    NonFinite {
        stage: String,
        layer: String,
        index: usize,
    },
    OutOfRange {
        stage: String,
        layer: String,
        index: usize,
        value: f32,
    },
    BadMagic,
    BadSchema(u32),
    Truncated,
    BadHeader(String),
    BadLayerTable(String),
    Io(std::io::Error),
}

impl fmt::Display for MapFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MapFileError::NonFinite {
                stage,
                layer,
                index,
            } => write!(f, "{stage}/{layer}: non-finite value at cell {index}"),
            MapFileError::OutOfRange {
                stage,
                layer,
                index,
                value,
            } => write!(
                f,
                "{stage}/{layer}: value {value} at cell {index} is outside the valid range"
            ),
            MapFileError::BadMagic => write!(f, "not a Tethys map file (bad magic)"),
            MapFileError::BadSchema(v) => write!(f, "unsupported map-file schema version {v}"),
            MapFileError::Truncated => write!(f, "map file is truncated"),
            MapFileError::BadHeader(m) => write!(f, "bad map-file header: {m}"),
            MapFileError::BadLayerTable(m) => write!(f, "bad map-file layer table: {m}"),
            MapFileError::Io(e) => write!(f, "map-file i/o error: {e}"),
        }
    }
}

impl std::error::Error for MapFileError {}

impl From<std::io::Error> for MapFileError {
    fn from(e: std::io::Error) -> Self {
        MapFileError::Io(e)
    }
}

/// Encodes `file` after checking its layers against `specs`: same names in the
/// same order, matching dtype, `width * height` values, every value finite and
/// inside `spec.valid`.
pub fn encode(file: &MapFile, specs: &[LayerSpec]) -> Result<Vec<u8>, MapFileError> {
    let h = &file.header;
    check_header(h)?;
    if file.layers.len() != specs.len() {
        return Err(MapFileError::BadLayerTable(format!(
            "{} layers given, {} declared",
            file.layers.len(),
            specs.len()
        )));
    }
    let cells = h.width as usize * h.height as usize;
    for (layer, spec) in file.layers.iter().zip(specs) {
        check_layer(&h.stage, layer, spec, cells)?;
    }

    let mut out = Vec::new();
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&h.schema_version.to_le_bytes());
    put_str(&mut out, &h.engine_version);
    put_str(&mut out, &h.stage);
    out.extend_from_slice(&h.stage_code_version.to_le_bytes());
    out.extend_from_slice(&h.seed.to_le_bytes());
    out.extend_from_slice(&h.k.0.to_le_bytes());
    out.extend_from_slice(&h.k.1.to_le_bytes());
    out.extend_from_slice(&h.metres_per_cell.to_le_bytes());
    out.extend_from_slice(&h.origin_x.to_le_bytes());
    out.extend_from_slice(&h.origin_z.to_le_bytes());
    out.extend_from_slice(&h.width.to_le_bytes());
    out.extend_from_slice(&h.height.to_le_bytes());
    out.extend_from_slice(&h.param_hash);
    out.extend_from_slice(&h.cache_key);
    out.extend_from_slice(&(h.inputs.len() as u16).to_le_bytes());
    for input in &h.inputs {
        put_str(&mut out, &input.stage);
        put_str(&mut out, &input.layer);
        out.extend_from_slice(&input.hash);
    }

    out.extend_from_slice(&(file.layers.len() as u16).to_le_bytes());
    let table_len: usize = file.layers.iter().map(|l| 2 + l.name.len() + 17).sum();
    let mut offset = (out.len() + table_len) as u64;
    for layer in &file.layers {
        let len = (layer.data.len() * layer.data.dtype().size()) as u64;
        put_str(&mut out, &layer.name);
        out.push(layer.data.dtype().code());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        offset += len;
    }
    for layer in &file.layers {
        match &layer.data {
            LayerData::F32(v) => v
                .iter()
                .for_each(|x| out.extend_from_slice(&x.to_le_bytes())),
            LayerData::U8(v) => out.extend_from_slice(v),
        }
    }
    Ok(out)
}

/// Encodes and writes `file` through the temp-then-rename helper, returning the
/// blake3 of the bytes written. Nothing is left at `path` on error.
pub fn write(path: &Path, file: &MapFile, specs: &[LayerSpec]) -> Result<[u8; 32], MapFileError> {
    let bytes = encode(file, specs)?;
    write_atomic(path, &bytes)?;
    Ok(*blake3::hash(&bytes).as_bytes())
}

fn check_header(h: &Header) -> Result<(), MapFileError> {
    let strings = [h.engine_version.as_str(), h.stage.as_str()]
        .into_iter()
        .chain(
            h.inputs
                .iter()
                .flat_map(|i| [i.stage.as_str(), i.layer.as_str()]),
        );
    for s in strings {
        if s.len() > MAX_STR {
            return Err(MapFileError::BadHeader(format!(
                "string longer than {MAX_STR} bytes"
            )));
        }
    }
    if h.inputs.len() > MAX_ENTRIES {
        return Err(MapFileError::BadHeader(format!(
            "more than {MAX_ENTRIES} inputs"
        )));
    }
    check_dims(h.width, h.height)
}

fn check_dims(width: u32, height: u32) -> Result<(), MapFileError> {
    if !(1..=MAX_DIM).contains(&width) || !(1..=MAX_DIM).contains(&height) {
        return Err(MapFileError::BadHeader(format!(
            "dims {width}x{height} outside 1..={MAX_DIM}"
        )));
    }
    Ok(())
}

fn check_layer(
    stage: &str,
    layer: &Layer,
    spec: &LayerSpec,
    cells: usize,
) -> Result<(), MapFileError> {
    if layer.name != spec.name || layer.name.len() > MAX_STR {
        return Err(MapFileError::BadLayerTable(format!(
            "layer {:?} where {:?} is declared",
            layer.name, spec.name
        )));
    }
    if layer.data.dtype() != spec.dtype || layer.data.len() != cells {
        return Err(MapFileError::BadLayerTable(format!(
            "layer {} has the wrong dtype or {} values for {cells} cells",
            layer.name,
            layer.data.len()
        )));
    }
    let (lo, hi) = spec.valid;
    let check = |index: usize, value: f32| {
        if !value.is_finite() {
            return Err(MapFileError::NonFinite {
                stage: stage.to_owned(),
                layer: layer.name.clone(),
                index,
            });
        }
        if !(lo..=hi).contains(&value) {
            return Err(MapFileError::OutOfRange {
                stage: stage.to_owned(),
                layer: layer.name.clone(),
                index,
                value,
            });
        }
        Ok(())
    };
    match &layer.data {
        LayerData::F32(v) => v.iter().enumerate().try_for_each(|(i, &x)| check(i, x)),
        LayerData::U8(v) => v
            .iter()
            .enumerate()
            .try_for_each(|(i, &x)| check(i, f32::from(x))),
    }
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u16).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}
