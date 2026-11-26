//! Binary map container (D-04): one file per stage holding its named layers.
//!
//! Little-endian. Layout, in this fixed order:
//! magic `TETHYSMF`, schema u32, engine_version str, stage str, stage_code_version u32,
//! seed u64, k_x i32, k_z i32, metres_per_cell f64, origin_x i64, origin_z i64,
//! width u32, height u32, param_hash [u8; 32], cache_key [u8; 32],
//! (world files only: index_x u32, index_z u32),
//! n_inputs u16 then {stage str, layer str, file hash [u8; 32]} each,
//! n_layers u16 then {name str, dtype u8 (0 = f32, 1 = u8, 2 = u16), offset u64,
//! len u64} each, then the payloads, row-major (rows north to south, columns west
//! to east). A str is a u16 byte length followed by UTF-8. Offsets are absolute.
//! No field holds a timestamp, path or hostname.
//!
//! Per-tile files carry [`SCHEMA_VERSION`] and never hold u16 layers, so their
//! bytes are unchanged by the world format. World files carry
//! [`WORLD_FILE_VERSION`], the region or broad-tile index, and may hold u16 layers.
//! Grids wider than [`MAX_DIM`] are stored as tiles of [`TILE_CELLS`]
//! ([`cut_tile`], [`paste_tile`]).

use std::fmt;
use std::path::Path;

use crate::pipeline::LayerSpec;
use crate::{SCHEMA_VERSION, write_atomic};

pub const MAGIC: [u8; 8] = *b"TETHYSMF";

/// Header version of world files; kept far from the per-tile schema numbers.
pub const WORLD_FILE_VERSION: u32 = 101;

/// Side of one stored tile of a large world grid, in cells.
pub const TILE_CELLS: u32 = 1024;

/// Longest string field, in bytes.
const MAX_STR: usize = 256;
/// Most inputs or layers one file may declare.
const MAX_ENTRIES: usize = 64;
/// Largest map side, in cells.
pub const MAX_DIM: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DType {
    F32,
    U8,
    /// World files only.
    U16,
}

impl DType {
    fn code(self) -> u8 {
        match self {
            DType::F32 => 0,
            DType::U8 => 1,
            DType::U16 => 2,
        }
    }

    fn size(self) -> usize {
        match self {
            DType::F32 => 4,
            DType::U8 => 1,
            DType::U16 => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LayerData {
    F32(Vec<f32>),
    U8(Vec<u8>),
    /// World files only.
    U16(Vec<u16>),
}

impl LayerData {
    pub fn dtype(&self) -> DType {
        match self {
            LayerData::F32(_) => DType::F32,
            LayerData::U8(_) => DType::U8,
            LayerData::U16(_) => DType::U16,
        }
    }

    fn len(&self) -> usize {
        match self {
            LayerData::F32(v) => v.len(),
            LayerData::U8(v) => v.len(),
            LayerData::U16(v) => v.len(),
        }
    }

    /// An all-zero layer of the same dtype.
    fn zeros(&self, len: usize) -> LayerData {
        match self {
            LayerData::F32(_) => LayerData::F32(vec![0.0; len]),
            LayerData::U8(_) => LayerData::U8(vec![0; len]),
            LayerData::U16(_) => LayerData::U16(vec![0; len]),
        }
    }

    /// Copies `len` values from `src[src_at..]` to `self[dst_at..]`. Panics if
    /// the dtypes differ.
    fn copy_run(&mut self, dst_at: usize, src: &LayerData, src_at: usize, len: usize) {
        match (self, src) {
            (LayerData::F32(d), LayerData::F32(s)) => {
                d[dst_at..dst_at + len].copy_from_slice(&s[src_at..src_at + len]);
            }
            (LayerData::U8(d), LayerData::U8(s)) => {
                d[dst_at..dst_at + len].copy_from_slice(&s[src_at..src_at + len]);
            }
            (LayerData::U16(d), LayerData::U16(s)) => {
                d[dst_at..dst_at + len].copy_from_slice(&s[src_at..src_at + len]);
            }
            _ => panic!("tile layer dtype does not match the grid layer"),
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

/// What only a world file's header carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldTile {
    /// The region index, or the broad tile index, of this file.
    pub index: (u32, u32),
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
    /// `Some` exactly when `schema_version` is [`WORLD_FILE_VERSION`].
    pub world: Option<WorldTile>,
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
        if h.world.is_none() && layer.data.dtype() == DType::U16 {
            return Err(MapFileError::BadLayerTable(format!(
                "layer {}: u16 layers belong to world files only",
                layer.name
            )));
        }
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
    if let Some(world) = h.world {
        out.extend_from_slice(&world.index.0.to_le_bytes());
        out.extend_from_slice(&world.index.1.to_le_bytes());
    }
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
            LayerData::U16(v) => v
                .iter()
                .for_each(|x| out.extend_from_slice(&x.to_le_bytes())),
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

/// Decodes a map file, validating magic, schema, string lengths, entry counts,
/// dims and every layer's length and offset before allocating any payload.
/// Hostile or truncated input gives an error, never a panic.
pub fn decode(bytes: &[u8]) -> Result<MapFile, MapFileError> {
    let mut r = Reader { bytes, pos: 0 };
    if r.take(8)? != MAGIC {
        return Err(MapFileError::BadMagic);
    }
    let schema_version = r.u32()?;
    let is_world = match schema_version {
        SCHEMA_VERSION => false,
        WORLD_FILE_VERSION => true,
        other => return Err(MapFileError::BadSchema(other)),
    };
    let engine_version = r.str()?;
    let stage = r.str()?;
    let stage_code_version = r.u32()?;
    let seed = r.u64()?;
    let k = (r.i32()?, r.i32()?);
    let metres_per_cell = f64::from_le_bytes(r.array()?);
    let origin_x = r.i64()?;
    let origin_z = r.i64()?;
    let width = r.u32()?;
    let height = r.u32()?;
    check_dims(width, height)?;
    let param_hash = r.array()?;
    let cache_key = r.array()?;
    let world = if is_world {
        Some(WorldTile {
            index: (r.u32()?, r.u32()?),
        })
    } else {
        None
    };
    let n_inputs = usize::from(r.u16()?);
    if n_inputs > MAX_ENTRIES {
        return Err(MapFileError::BadHeader(format!(
            "{n_inputs} inputs, at most {MAX_ENTRIES}"
        )));
    }
    let mut inputs = Vec::with_capacity(n_inputs);
    for _ in 0..n_inputs {
        inputs.push(InputRef {
            stage: r.str()?,
            layer: r.str()?,
            hash: r.array()?,
        });
    }

    let n_layers = usize::from(r.u16()?);
    if n_layers > MAX_ENTRIES {
        return Err(MapFileError::BadLayerTable(format!(
            "{n_layers} layers, at most {MAX_ENTRIES}"
        )));
    }
    let cells = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| MapFileError::BadHeader("dims overflow".to_owned()))?;
    let mut table = Vec::with_capacity(n_layers);
    for _ in 0..n_layers {
        let name = r.str()?;
        let dtype = match r.u8()? {
            0 => DType::F32,
            1 => DType::U8,
            2 if is_world => DType::U16,
            other => {
                return Err(MapFileError::BadLayerTable(format!(
                    "layer {name}: unknown dtype {other}"
                )));
            }
        };
        let offset = r.u64()?;
        let len = r.u64()?;
        let expected = cells
            .checked_mul(dtype.size())
            .ok_or_else(|| MapFileError::BadLayerTable("layer size overflow".to_owned()))?;
        if usize::try_from(len).ok() != Some(expected) {
            return Err(MapFileError::BadLayerTable(format!(
                "layer {name}: {len} bytes, expected {expected}"
            )));
        }
        let end = offset
            .checked_add(len)
            .ok_or_else(|| MapFileError::BadLayerTable(format!("layer {name}: offset overflow")))?;
        if end > bytes.len() as u64 {
            return Err(MapFileError::Truncated);
        }
        table.push((name, dtype, offset as usize, expected));
    }

    let layers = table
        .into_iter()
        .map(|(name, dtype, offset, len)| {
            let raw = &bytes[offset..offset + len];
            let data = match dtype {
                DType::F32 => LayerData::F32(
                    raw.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|c| f32::from_le_bytes(*c))
                        .collect(),
                ),
                DType::U8 => LayerData::U8(raw.to_vec()),
                DType::U16 => LayerData::U16(
                    raw.as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| u16::from_le_bytes(*c))
                        .collect(),
                ),
            };
            Layer { name, data }
        })
        .collect();
    Ok(MapFile {
        header: Header {
            schema_version,
            engine_version,
            stage,
            stage_code_version,
            seed,
            k,
            metres_per_cell,
            origin_x,
            origin_z,
            width,
            height,
            param_hash,
            cache_key,
            inputs,
            world,
        },
        layers,
    })
}

/// Reads and decodes the map file at `path`.
pub fn read(path: &Path) -> Result<MapFile, MapFileError> {
    decode(&std::fs::read(path)?)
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
    let expected = if h.world.is_some() {
        WORLD_FILE_VERSION
    } else {
        SCHEMA_VERSION
    };
    if h.schema_version != expected {
        return Err(MapFileError::BadHeader(format!(
            "schema version {} where {expected} is required",
            h.schema_version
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
        LayerData::U16(v) => v
            .iter()
            .enumerate()
            .try_for_each(|(i, &x)| check(i, f32::from(x))),
    }
}

/// Tiles of [`TILE_CELLS`] needed to cover `cells` along one side.
pub fn tiles_per_side(cells: u32) -> u32 {
    cells.div_ceil(TILE_CELLS)
}

/// Tile `index` of a `width` x `height` grid, as `(x0, z0, w, h)` in cells; edge
/// tiles are cut short by the grid's edge.
pub fn tile_rect(width: u32, height: u32, index: (u32, u32)) -> (u32, u32, u32, u32) {
    let x0 = index.0 * TILE_CELLS;
    let z0 = index.1 * TILE_CELLS;
    (
        x0,
        z0,
        TILE_CELLS.min(width - x0),
        TILE_CELLS.min(height - z0),
    )
}

/// The cells of tile `index` of every layer of a `width` x `height` grid.
pub fn cut_tile(layers: &[Layer], width: u32, height: u32, index: (u32, u32)) -> Vec<Layer> {
    let (x0, z0, w, h) = tile_rect(width, height, index);
    let (w, h) = (w as usize, h as usize);
    layers
        .iter()
        .map(|layer| {
            let mut data = layer.data.zeros(w * h);
            for row in 0..h {
                let src = (z0 as usize + row) * width as usize + x0 as usize;
                data.copy_run(row * w, &layer.data, src, w);
            }
            Layer {
                name: layer.name.clone(),
                data,
            }
        })
        .collect()
}

/// Writes tile `index` back into every layer of a `width` x `height` grid; the
/// inverse of [`cut_tile`]. Panics if the layers do not match in count or dtype.
pub fn paste_tile(
    layers: &mut [Layer],
    width: u32,
    height: u32,
    index: (u32, u32),
    tile: &[Layer],
) {
    assert_eq!(layers.len(), tile.len(), "tile layer count");
    let (x0, z0, w, h) = tile_rect(width, height, index);
    let (w, h) = (w as usize, h as usize);
    for (layer, part) in layers.iter_mut().zip(tile) {
        for row in 0..h {
            let dst = (z0 as usize + row) * width as usize + x0 as usize;
            layer.data.copy_run(dst, &part.data, row * w, w);
        }
    }
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u16).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

/// Bounds-checked little-endian cursor; every short read is `Truncated`.
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], MapFileError> {
        let end = self.pos.checked_add(n).ok_or(MapFileError::Truncated)?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or(MapFileError::Truncated)?;
        self.pos = end;
        Ok(slice)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], MapFileError> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn u8(&mut self) -> Result<u8, MapFileError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, MapFileError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32, MapFileError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn u64(&mut self) -> Result<u64, MapFileError> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    fn i32(&mut self) -> Result<i32, MapFileError> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    fn i64(&mut self) -> Result<i64, MapFileError> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    fn str(&mut self) -> Result<String, MapFileError> {
        let len = usize::from(self.u16()?);
        if len > MAX_STR {
            return Err(MapFileError::BadHeader(format!(
                "string of {len} bytes, at most {MAX_STR}"
            )));
        }
        String::from_utf8(self.take(len)?.to_vec())
            .map_err(|_| MapFileError::BadHeader("string is not UTF-8".to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    const SPECS: &[LayerSpec] = &[
        LayerSpec {
            name: "h",
            units: "m",
            meaning: "test height",
            valid: (-10.0, 10.0),
            dtype: DType::F32,
            signed: true,
        },
        LayerSpec {
            name: "id",
            units: "",
            meaning: "test category",
            valid: (0.0, 9.0),
            dtype: DType::U8,
            signed: false,
        },
    ];

    fn sample() -> MapFile {
        MapFile {
            header: Header {
                schema_version: crate::SCHEMA_VERSION,
                engine_version: "0.1.0".to_owned(),
                stage: "test".to_owned(),
                stage_code_version: 3,
                seed: u64::MAX,
                k: (-1, 2),
                metres_per_cell: 160.0,
                origin_x: -20_000,
                origin_z: 40_000,
                width: 3,
                height: 2,
                param_hash: [7; 32],
                cache_key: [9; 32],
                inputs: vec![InputRef {
                    stage: "up".to_owned(),
                    layer: "base".to_owned(),
                    hash: [5; 32],
                }],
                world: None,
            },
            layers: vec![
                Layer {
                    name: "h".to_owned(),
                    data: LayerData::F32(vec![-1.5, 0.0, 1.0, 2.0, 3.0, 9.5]),
                },
                Layer {
                    name: "id".to_owned(),
                    data: LayerData::U8(vec![0, 1, 2, 3, 4, 9]),
                },
            ],
        }
    }

    fn sample_bytes() -> Vec<u8> {
        encode(&sample(), SPECS).expect("sample encodes")
    }

    /// Byte position of the n_layers field in `sample_bytes()`.
    fn layer_table_pos() -> usize {
        let h = sample().header;
        let fixed = 8 + 4 + 4 + 8 + 4 + 4 + 8 + 8 + 8 + 4 + 4 + 32 + 32;
        let strs = 2 + h.engine_version.len() + 2 + h.stage.len();
        let inputs: usize = h
            .inputs
            .iter()
            .map(|i| 2 + i.stage.len() + 2 + i.layer.len() + 32)
            .sum();
        fixed + strs + 2 + inputs
    }

    fn temp_dir(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("tethys-mapfile-{}-{test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    /// Writes `file`, expects an error, and checks the directory stayed empty.
    fn rejected(file: &MapFile, test: &str) -> MapFileError {
        let dir = temp_dir(test);
        let err = write(&dir.join("x.tmap"), file, SPECS).expect_err("write must fail");
        let left = std::fs::read_dir(&dir).expect("read dir").count();
        assert_eq!(left, 0, "no final or temp file may remain");
        let _ = std::fs::remove_dir_all(&dir);
        err
    }

    fn set_h(file: &mut MapFile, index: usize, value: f32) {
        if let LayerData::F32(v) = &mut file.layers[0].data {
            v[index] = value;
        }
    }

    #[test]
    fn encode_then_decode_round_trips() {
        let decoded = decode(&sample_bytes()).expect("decodes");
        assert_eq!(decoded, sample());
    }

    #[test]
    fn write_then_read_round_trips_and_returns_blake3() {
        let dir = temp_dir("round-trip");
        let path = dir.join("x.tmap");
        let hash = write(&path, &sample(), SPECS).expect("writes");
        let bytes = std::fs::read(&path).expect("file exists");
        assert_eq!(&bytes[..8], b"TETHYSMF");
        assert_eq!(hash, *blake3::hash(&bytes).as_bytes());
        assert_eq!(read(&path).expect("reads"), sample());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nan_is_rejected_naming_stage_layer_and_index() {
        let mut file = sample();
        set_h(&mut file, 2, f32::NAN);
        match rejected(&file, "nan") {
            MapFileError::NonFinite {
                stage,
                layer,
                index,
            } => assert_eq!((stage.as_str(), layer.as_str(), index), ("test", "h", 2)),
            other => panic!("expected NonFinite, got {other:?}"),
        }
    }

    #[test]
    fn infinity_is_rejected() {
        let mut file = sample();
        set_h(&mut file, 4, f32::INFINITY);
        assert!(matches!(
            rejected(&file, "inf"),
            MapFileError::NonFinite { index: 4, .. }
        ));
    }

    #[test]
    fn out_of_range_values_are_rejected() {
        let mut file = sample();
        set_h(&mut file, 1, 10.5);
        assert!(matches!(
            rejected(&file, "range-f32"),
            MapFileError::OutOfRange { index: 1, .. }
        ));
        let mut file = sample();
        file.layers[1].data = LayerData::U8(vec![0, 1, 2, 3, 4, 10]);
        match rejected(&file, "range-u8") {
            MapFileError::OutOfRange { layer, index, .. } => {
                assert_eq!((layer.as_str(), index), ("id", 5));
            }
            other => panic!("expected OutOfRange, got {other:?}"),
        }
    }

    #[test]
    fn empty_bad_magic_and_wrong_schema_are_rejected() {
        assert!(matches!(decode(&[]), Err(MapFileError::Truncated)));
        let mut bytes = sample_bytes();
        bytes[0] = b'X';
        assert!(matches!(decode(&bytes), Err(MapFileError::BadMagic)));
        let mut bytes = sample_bytes();
        bytes[8..12].copy_from_slice(&2u32.to_le_bytes());
        assert!(matches!(decode(&bytes), Err(MapFileError::BadSchema(2))));

        let dir = temp_dir("empty");
        let path = dir.join("empty.tmap");
        std::fs::write(&path, b"").expect("write empty");
        assert!(read(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn truncated_files_are_rejected() {
        let bytes = sample_bytes();
        // Valid prefix first, so a stub that always errors cannot pass vacuously.
        assert!(decode(&bytes).is_ok());
        for cut in [5, 11, 60, layer_table_pos() + 1, bytes.len() - 1] {
            assert!(
                matches!(decode(&bytes[..cut]), Err(MapFileError::Truncated)),
                "cut at {cut}"
            );
        }
    }

    #[test]
    fn oversized_layer_table_is_rejected() {
        let mut bytes = sample_bytes();
        let pos = layer_table_pos();
        assert_eq!(&bytes[pos..pos + 2], &2u16.to_le_bytes());
        bytes[pos..pos + 2].copy_from_slice(&65u16.to_le_bytes());
        assert!(matches!(
            decode(&bytes),
            Err(MapFileError::BadLayerTable(_))
        ));
    }

    #[test]
    fn wrong_layer_length_or_offset_past_end_is_rejected() {
        // First layer entry: n_layers u16, name str "h", dtype u8, offset u64, len u64.
        let entry = layer_table_pos() + 2 + 2 + 1 + 1;
        let mut bytes = sample_bytes();
        bytes[entry + 8..entry + 16].copy_from_slice(&28u64.to_le_bytes());
        assert!(matches!(
            decode(&bytes),
            Err(MapFileError::BadLayerTable(_))
        ));
        let mut bytes = sample_bytes();
        bytes[entry..entry + 8].copy_from_slice(&(u64::MAX - 4).to_le_bytes());
        assert!(decode(&bytes).is_err());
    }
}
