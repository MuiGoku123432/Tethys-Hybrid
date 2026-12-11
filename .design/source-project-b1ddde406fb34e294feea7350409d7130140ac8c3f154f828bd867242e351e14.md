//! The generate entry point: resolves parameters, places the continent, writes its
//! versioned metadata under `{out}/{seed}/k{X}_{Z}/`, then runs the stages of
//! [`PIPELINE`] in order, each writing one keyed map file (D-04, D-05, D-06).
//!
//! It also holds the finite world's specs, keys and files: [`WorldSpec`],
//! [`BroadSpec`] and [`RegionSpec`], the [`Grid`] abstraction they share with
//! [`ContinentSpec`], the world and region keys, keyed sidecar files and the world
//! cache directory. None of it touches the per-tile bytes or keys.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::continent::{ContinentSpec, continent_spec};
use crate::hash::hash;
use crate::mapfile::{self, DType, Header, InputRef, Layer, LayerData, MapFile, MapFileError};
use crate::params::{
    COARSE_CELL_BLOCKS, DETAIL_CELL_BLOCKS, Overrides, ParamError, REGION_CORE_BLOCKS,
    REGION_CORE_CELLS, REGION_MARGIN_CELLS, WORLD_METRES_PER_BLOCK, WorldGeometry, WorldParams,
    resolve_section,
};
use crate::stages::PIPELINE;
use crate::{ENGINE_VERSION, SCHEMA_VERSION, hex, write_atomic};

/// One generate request.
pub struct Request<'a> {
    pub seed: u64,
    pub k: (i32, i32),
    pub overrides: &'a Overrides,
    pub out_dir: &'a Path,
    /// Last stage to run; `None` runs the whole pipeline.
    pub through: Option<&'a str>,
    /// Recompute every stage even when its keyed file exists.
    pub no_cache: bool,
}

/// What one stage did in a run.
#[derive(Debug, Clone)]
pub struct StageRecord {
    pub name: &'static str,
    pub cache_key: [u8; 32],
    pub path: PathBuf,
    pub file_hash: [u8; 32],
    pub cached: bool,
    pub elapsed_ms: u128,
}

/// What a generate run produced.
pub struct Run {
    pub continent: ContinentSpec,
    pub continent_path: PathBuf,
    pub stages: Vec<StageRecord>,
    /// blake3 of the full resolved parameter document (world plus every stage).
    pub param_hash: [u8; 32],
}

#[derive(Debug)]
pub enum EngineError {
    Param(ParamError),
    Io(std::io::Error),
    MapFile(MapFileError),
    UnknownStage {
        name: String,
        valid: Vec<&'static str>,
    },
    Stage {
        stage: &'static str,
        message: String,
    },
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EngineError::Param(e) => write!(f, "{e}"),
            EngineError::Io(e) => write!(f, "i/o error: {e}"),
            EngineError::MapFile(e) => write!(f, "{e}"),
            EngineError::UnknownStage { name, valid } => write!(
                f,
                "unknown stage {name:?}; valid stages: {}",
                valid.join(", ")
            ),
            EngineError::Stage { stage, message } => write!(f, "stage {stage}: {message}"),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<ParamError> for EngineError {
    fn from(e: ParamError) -> Self {
        EngineError::Param(e)
    }
}

impl From<std::io::Error> for EngineError {
    fn from(e: std::io::Error) -> Self {
        EngineError::Io(e)
    }
}

impl From<MapFileError> for EngineError {
    fn from(e: MapFileError) -> Self {
        EngineError::MapFile(e)
    }
}

/// Declares one output layer of a stage.
#[derive(Debug, Clone, Copy)]
pub struct LayerSpec {
    pub name: &'static str,
    pub units: &'static str,
    pub meaning: &'static str,
    /// Inclusive range every value must lie in; the writer rejects anything else.
    pub valid: (f32, f32),
    pub dtype: DType,
    pub signed: bool,
}

/// What a stage may read besides its inputs and parameters.
pub struct StageCtx<'a> {
    pub spec: &'a ContinentSpec,
    pub world: &'a WorldParams,
}

/// The upstream layers a stage declared, as (stage, layer, data).
pub struct Inputs<'a> {
    layers: Vec<(&'a str, &'a str, &'a Layer)>,
}

impl Inputs<'_> {
    /// The declared f32 input `stage/layer`. Panics if the stage did not declare it.
    pub fn f32(&self, stage: &str, layer: &str) -> &[f32] {
        match &self.get(stage, layer).data {
            LayerData::F32(v) => v,
            LayerData::U8(_) | LayerData::U16(_) => panic!("input {stage}/{layer} is not f32"),
        }
    }

    /// The declared u8 input `stage/layer`. Panics if the stage did not declare it.
    pub fn u8(&self, stage: &str, layer: &str) -> &[u8] {
        match &self.get(stage, layer).data {
            LayerData::U8(v) => v,
            LayerData::F32(_) | LayerData::U16(_) => panic!("input {stage}/{layer} is not u8"),
        }
    }

    fn get(&self, stage: &str, layer: &str) -> &Layer {
        self.layers
            .iter()
            .find(|(s, l, _)| *s == stage && *l == layer)
            .map(|(_, _, data)| *data)
            .unwrap_or_else(|| panic!("input {stage}/{layer} was not declared"))
    }
}

/// One simulation stage. Stages run in [`PIPELINE`] order.
pub trait Stage: Sync {
    fn name(&self) -> &'static str;
    /// Bump whenever this stage's output bytes change for the same inputs: the
    /// cache key holds this number, not a hash of the code (RESEARCH Pitfall 7).
    fn code_version(&self) -> u32;
    /// Upstream (stage, layer) pairs this stage reads, in a fixed order.
    fn inputs(&self) -> &'static [(&'static str, &'static str)];
    fn outputs(&self) -> &'static [LayerSpec];
    /// Canonical bytes of the stage's resolved, validated parameters.
    fn resolve_params(&self, section: Option<&serde_json::Value>) -> Result<Vec<u8>, ParamError>;
    /// Cross-checks resolved parameters against the continent spec before any I/O
    /// or cache lookup (D-20, WR-03). Errors name a `section.field`.
    fn check_spec(&self, _spec: &ContinentSpec, _params_json: &[u8]) -> Result<(), ParamError> {
        Ok(())
    }
    /// Computes the output layers, in declared output order.
    fn run(
        &self,
        ctx: &StageCtx,
        inputs: &Inputs,
        params_json: &[u8],
    ) -> Result<Vec<Layer>, EngineError>;
}

/// `{out}/{seed}/k{X}_{Z}`: every component below `out` is an integer.
pub fn continent_dir(out: &Path, seed: u64, k: (i32, i32)) -> PathBuf {
    out.join(seed.to_string()).join(format!("k{}_{}", k.0, k.1))
}

/// Stage cache key (D-06): blake3 over a domain tag, the schema version, the stage
/// name and code version, the canonical world and stage parameter bytes, seed, k
/// and each declared input's names and file hash, all length-prefixed.
pub fn cache_key(
    stage: &dyn Stage,
    world_bytes: &[u8],
    stage_bytes: &[u8],
    seed: u64,
    k: (i32, i32),
    inputs: &[InputRef],
) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"tethys-cache-v1");
    h.update(&SCHEMA_VERSION.to_le_bytes());
    put(&mut h, stage.name().as_bytes());
    h.update(&stage.code_version().to_le_bytes());
    put(&mut h, world_bytes);
    put(&mut h, stage_bytes);
    h.update(&seed.to_le_bytes());
    h.update(&k.0.to_le_bytes());
    h.update(&k.1.to_le_bytes());
    for input in inputs {
        put(&mut h, input.stage.as_bytes());
        put(&mut h, input.layer.as_bytes());
        h.update(&input.hash);
    }
    *h.finalize().as_bytes()
}

/// Places the continent for `(seed, k)`, writes `continent-{key16}.json`, then runs
/// the pipeline through `req.through`, writing `{stage}-{key16}.tmap` per stage.
pub fn generate(req: &Request) -> Result<Run, EngineError> {
    let last = match req.through {
        None => PIPELINE.len() - 1,
        Some(name) => PIPELINE
            .iter()
            .position(|s| s.name() == name)
            .ok_or_else(|| EngineError::UnknownStage {
                name: name.to_owned(),
                valid: PIPELINE.iter().map(|s| s.name()).collect(),
            })?,
    };
    let allowed: Vec<&str> = std::iter::once("world")
        .chain(PIPELINE.iter().map(|s| s.name()))
        .collect();
    req.overrides.check_sections(&allowed)?;
    let (world, world_bytes): (WorldParams, Vec<u8>) =
        resolve_section(req.overrides.section("world"), "world")?;
    world.validate()?;
    let stage_bytes = PIPELINE
        .iter()
        .map(|s| s.resolve_params(req.overrides.section(s.name())))
        .collect::<Result<Vec<_>, _>>()?;
    let continent = continent_spec(req.seed, req.k, &world);
    // Every stage, not only those up to `through`, so validity never depends on
    // `--through` or on cache state (Pitfall 14); nothing is written before this.
    for (stage, params) in PIPELINE.iter().zip(&stage_bytes) {
        stage.check_spec(&continent, params)?;
    }

    let dir = continent_dir(req.out_dir, req.seed, req.k);
    std::fs::create_dir_all(&dir)?;
    let key = continent_key(&world_bytes, req.seed, req.k);
    let continent_path = dir.join(format!("continent-{}.json", &hex(key.as_bytes())[..16]));
    let mut bytes =
        serde_json::to_vec_pretty(&continent.to_json()).map_err(std::io::Error::from)?;
    bytes.push(b'\n');
    write_atomic(&continent_path, &bytes)?;

    let ctx = StageCtx {
        spec: &continent,
        world: &world,
    };
    // Outputs of this run, in-memory, whether computed or read from cache.
    let mut done: Vec<(&'static str, Vec<Layer>, [u8; 32])> = Vec::new();
    let mut records = Vec::new();
    for (stage, params) in PIPELINE.iter().zip(&stage_bytes).take(last + 1) {
        let start = now();
        let (inputs, input_refs) = gather_inputs(*stage, &done)?;
        let key = cache_key(*stage, &world_bytes, params, req.seed, req.k, &input_refs);
        let path = dir.join(format!("{}-{}.tmap", stage.name(), &hex(&key)[..16]));
        if !req.no_cache && path.exists() {
            let bytes = std::fs::read(&path)?;
            let file_hash = *blake3::hash(&bytes).as_bytes();
            let file = mapfile::decode(&bytes)?;
            records.push(StageRecord {
                name: stage.name(),
                cache_key: key,
                path,
                file_hash,
                cached: true,
                elapsed_ms: start.elapsed().as_millis(),
            });
            done.push((stage.name(), file.layers, file_hash));
            continue;
        }
        let layers = stage.run(&ctx, &inputs, params)?;
        let file = MapFile {
            header: Header {
                schema_version: SCHEMA_VERSION,
                engine_version: ENGINE_VERSION.to_owned(),
                stage: stage.name().to_owned(),
                stage_code_version: stage.code_version(),
                seed: req.seed,
                k: req.k,
                metres_per_cell: continent.metres_per_cell,
                origin_x: continent.origin_x,
                origin_z: continent.origin_z,
                width: continent.width_cells,
                height: continent.height_cells,
                param_hash: stage_param_hash(&world_bytes, params),
                cache_key: key,
                inputs: input_refs,
                world: None,
            },
            layers,
        };
        let file_hash = mapfile::write(&path, &file, stage.outputs())?;
        records.push(StageRecord {
            name: stage.name(),
            cache_key: key,
            path,
            file_hash,
            cached: false,
            elapsed_ms: start.elapsed().as_millis(),
        });
        done.push((stage.name(), file.layers, file_hash));
    }

    Ok(Run {
        continent,
        continent_path,
        stages: records,
        param_hash: document_hash(&world_bytes, &stage_bytes),
    })
}

/// The stage's declared inputs from this run's outputs, plus their file hashes.
fn gather_inputs<'a>(
    stage: &dyn Stage,
    done: &'a [(&'static str, Vec<Layer>, [u8; 32])],
) -> Result<(Inputs<'a>, Vec<InputRef>), EngineError> {
    let mut layers = Vec::new();
    let mut refs = Vec::new();
    for &(s, l) in stage.inputs() {
        let found = done
            .iter()
            .find(|(name, _, _)| *name == s)
            .and_then(|(_, ls, hash)| {
                ls.iter()
                    .find(|layer| layer.name == l)
                    .map(|layer| (layer, hash))
            });
        let Some((layer, hash)) = found else {
            return Err(EngineError::Stage {
                stage: stage.name(),
                message: format!("input {s}/{l} is not produced by an earlier stage"),
            });
        };
        layers.push((s, l, layer));
        refs.push(InputRef {
            stage: s.to_owned(),
            layer: l.to_owned(),
            hash: *hash,
        });
    }
    Ok((Inputs { layers }, refs))
}

/// Header `param_hash`: blake3 of the length-prefixed world then stage bytes.
fn stage_param_hash(world_bytes: &[u8], stage_bytes: &[u8]) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    put(&mut h, world_bytes);
    put(&mut h, stage_bytes);
    *h.finalize().as_bytes()
}

/// blake3 of the length-prefixed world bytes then each stage's name and bytes.
fn document_hash(world_bytes: &[u8], stage_bytes: &[Vec<u8>]) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    put(&mut h, world_bytes);
    for (stage, bytes) in PIPELINE.iter().zip(stage_bytes) {
        put(&mut h, stage.name().as_bytes());
        put(&mut h, bytes);
    }
    *h.finalize().as_bytes()
}

fn put(h: &mut blake3::Hasher, bytes: &[u8]) {
    h.update(&(bytes.len() as u64).to_le_bytes());
    h.update(bytes);
}

/// Wall-clock for stderr timings only; never read inside a stage (D-03).
#[allow(clippy::disallowed_methods)]
fn now() -> std::time::Instant {
    std::time::Instant::now()
}

/// blake3 over a domain tag, the schema version, the length-prefixed canonical
/// world bytes, the seed and k (D-06).
fn continent_key(world_bytes: &[u8], seed: u64, k: (i32, i32)) -> blake3::Hash {
    let mut h = blake3::Hasher::new();
    h.update(b"tethys-continent-v1");
    h.update(&SCHEMA_VERSION.to_le_bytes());
    h.update(&(world_bytes.len() as u64).to_le_bytes());
    h.update(world_bytes);
    h.update(&seed.to_le_bytes());
    h.update(&k.0.to_le_bytes());
    h.update(&k.1.to_le_bytes());
    h.finalize()
}

/// How a grid's noise and identity are keyed: per tile by `(seed, k)`, or across
/// the finite world by world coordinates under the world salt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridMode {
    Tile { seed: u64, k: (i32, i32) },
    World { salt: u64 },
}

/// A rectangular grid of square cells placed in block coordinates: what a stage's
/// computation needs to know about the area it covers, on either path.
pub trait Grid {
    fn mode(&self) -> GridMode;
    /// Side of one cell, in blocks.
    fn cell_blocks(&self) -> i64;
    fn metres_per_cell(&self) -> f64;
    /// North-west corner of the grid, in blocks.
    fn origin_blocks(&self) -> (i64, i64);
    fn width_cells(&self) -> u32;
    fn height_cells(&self) -> u32;
}

impl Grid for ContinentSpec {
    fn mode(&self) -> GridMode {
        GridMode::Tile {
            seed: self.seed,
            k: self.k,
        }
    }
    fn cell_blocks(&self) -> i64 {
        self.blocks_per_cell
    }
    fn metres_per_cell(&self) -> f64 {
        self.metres_per_cell
    }
    fn origin_blocks(&self) -> (i64, i64) {
        (self.origin_x, self.origin_z)
    }
    fn width_cells(&self) -> u32 {
        self.width_cells
    }
    fn height_cells(&self) -> u32 {
        self.height_cells
    }
}

const SALT_WORLD: u64 = 0x5752_4c44; // "WRLD"

/// Broad cells the broad grid extends beyond the playable edge on every side.
pub const BROAD_APRON_CELLS: i64 = 128;

/// One finite world. Block coordinates put the playable square's north-west
/// corner at (0, 0), x east and z south.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldSpec {
    pub seed: u64,
    pub geometry: WorldGeometry,
    /// Keys every world-coordinate noise site, so the world path never shares
    /// noise with the per-tile path.
    pub salt: u64,
}

impl WorldSpec {
    pub fn new(seed: u64, geometry: WorldGeometry) -> Self {
        Self {
            seed,
            geometry,
            salt: hash(seed, SALT_WORLD, 0, 0, 0),
        }
    }

    /// The region at `index` (column, row) of the region grid.
    pub fn region(&self, index: (u32, u32)) -> RegionSpec {
        let core = i64::from(REGION_CORE_CELLS);
        RegionSpec {
            index,
            salt: self.salt,
            core_x0: i64::from(index.0) * core,
            core_z0: i64::from(index.1) * core,
            core_cells: REGION_CORE_CELLS,
            margin_cells: REGION_MARGIN_CELLS,
        }
    }

    /// Every region, row by row from the north-west.
    pub fn regions(&self) -> Vec<RegionSpec> {
        let n = self.geometry.regions_per_side();
        (0..n)
            .flat_map(|z| (0..n).map(move |x| (x, z)))
            .map(|index| self.region(index))
            .collect()
    }

    /// The broad grid: the playable world plus its apron, at the broad cell.
    pub fn broad(&self) -> BroadSpec {
        let cell = self.geometry.broad_cell_blocks;
        BroadSpec {
            salt: self.salt,
            cell_blocks: cell,
            origin: -BROAD_APRON_CELLS * cell,
            cells: (self.geometry.broad_cells() + 2 * BROAD_APRON_CELLS) as u32,
        }
    }
}

/// One region: a core of detail cells computed with a margin around it, then
/// cropped to the core. Windows are in world detail cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionSpec {
    pub index: (u32, u32),
    pub salt: u64,
    /// North-west corner of the core.
    pub core_x0: i64,
    pub core_z0: i64,
    pub core_cells: u32,
    pub margin_cells: u32,
}

impl Grid for RegionSpec {
    fn mode(&self) -> GridMode {
        GridMode::World { salt: self.salt }
    }
    fn cell_blocks(&self) -> i64 {
        DETAIL_CELL_BLOCKS
    }
    fn metres_per_cell(&self) -> f64 {
        WORLD_METRES_PER_BLOCK * DETAIL_CELL_BLOCKS as f64
    }
    /// The whole computed window, margin included.
    fn origin_blocks(&self) -> (i64, i64) {
        let m = i64::from(self.margin_cells);
        (
            (self.core_x0 - m) * DETAIL_CELL_BLOCKS,
            (self.core_z0 - m) * DETAIL_CELL_BLOCKS,
        )
    }
    fn width_cells(&self) -> u32 {
        self.core_cells + 2 * self.margin_cells
    }
    fn height_cells(&self) -> u32 {
        self.core_cells + 2 * self.margin_cells
    }
}

/// The broad grid, square, stored as tiles of [`mapfile::TILE_CELLS`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BroadSpec {
    pub salt: u64,
    pub cell_blocks: i64,
    /// North-west corner on both axes, in blocks (negative: the apron).
    pub origin: i64,
    /// Cells along each side, apron included.
    pub cells: u32,
}

impl BroadSpec {
    /// Stored tiles along each side.
    pub fn tiles_per_side(&self) -> u32 {
        mapfile::tiles_per_side(self.cells)
    }
}

impl Grid for BroadSpec {
    fn mode(&self) -> GridMode {
        GridMode::World { salt: self.salt }
    }
    fn cell_blocks(&self) -> i64 {
        self.cell_blocks
    }
    fn metres_per_cell(&self) -> f64 {
        WORLD_METRES_PER_BLOCK * self.cell_blocks as f64
    }
    fn origin_blocks(&self) -> (i64, i64) {
        (self.origin, self.origin)
    }
    fn width_cells(&self) -> u32 {
        self.cells
    }
    fn height_cells(&self) -> u32 {
        self.cells
    }
}

/// One world stage's identity in the world key.
#[derive(Debug, Clone, Copy)]
pub struct WorldStageKey<'a> {
    pub name: &'a str,
    pub code_version: u32,
    /// Canonical bytes of the stage's resolved parameters.
    pub params: &'a [u8],
}

/// The world key: blake3 over a domain tag, the schema version, the seed, the
/// snapped geometry and the fixed grid sizes, the `world_map` section bytes, and
/// each world stage's name, code version and parameter bytes, all length-prefixed.
pub fn world_key(
    seed: u64,
    geometry: &WorldGeometry,
    world_map_bytes: &[u8],
    stages: &[WorldStageKey],
) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"tethys-world-v1");
    h.update(&SCHEMA_VERSION.to_le_bytes());
    h.update(&seed.to_le_bytes());
    for v in [
        geometry.playable_blocks,
        geometry.domain_blocks,
        geometry.broad_cell_blocks,
        COARSE_CELL_BLOCKS,
        DETAIL_CELL_BLOCKS,
        REGION_CORE_BLOCKS,
        i64::from(REGION_MARGIN_CELLS),
    ] {
        h.update(&v.to_le_bytes());
    }
    put(&mut h, world_map_bytes);
    h.update(&(stages.len() as u64).to_le_bytes());
    for stage in stages {
        put(&mut h, stage.name.as_bytes());
        h.update(&stage.code_version.to_le_bytes());
        put(&mut h, stage.params);
    }
    *h.finalize().as_bytes()
}

/// The region key: blake3 over a domain tag, the world key, the region index,
/// each named world sidecar's file hash and each broad tile under the region's
/// window with its file hash, all in the caller's fixed order. A region's bytes
/// depend only on what this key covers.
pub fn region_key(
    world_key: &[u8; 32],
    index: (u32, u32),
    sidecars: &[(&str, [u8; 32])],
    broad_tiles: &[((u32, u32), [u8; 32])],
) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"tethys-region-v1");
    h.update(world_key);
    h.update(&index.0.to_le_bytes());
    h.update(&index.1.to_le_bytes());
    h.update(&(sidecars.len() as u64).to_le_bytes());
    for (name, file_hash) in sidecars {
        put(&mut h, name.as_bytes());
        h.update(file_hash);
    }
    h.update(&(broad_tiles.len() as u64).to_le_bytes());
    for (tile, file_hash) in broad_tiles {
        h.update(&tile.0.to_le_bytes());
        h.update(&tile.1.to_le_bytes());
        h.update(file_hash);
    }
    *h.finalize().as_bytes()
}

pub const SIDECAR_MAGIC: [u8; 8] = *b"TETHYSSC";

/// A world output that is not a grid (feature lists, the event log, per-event
/// tables, the crop offset). Its file's blake3 is chained into later keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sidecar {
    pub name: String,
    /// Key of the world that produced it.
    pub key: [u8; 32],
    pub payload: Vec<u8>,
}

/// Sidecar bytes, little-endian: magic `TETHYSSC`, schema u32, name (u16 length
/// then UTF-8), key [u8; 32], payload length u64, payload.
pub fn encode_sidecar(sidecar: &Sidecar) -> Result<Vec<u8>, MapFileError> {
    let name = sidecar.name.as_bytes();
    let name_len = u16::try_from(name.len())
        .map_err(|_| MapFileError::BadHeader("sidecar name too long".to_owned()))?;
    let mut out = Vec::with_capacity(8 + 4 + 2 + name.len() + 32 + 8 + sidecar.payload.len());
    out.extend_from_slice(&SIDECAR_MAGIC);
    out.extend_from_slice(&SCHEMA_VERSION.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(name);
    out.extend_from_slice(&sidecar.key);
    out.extend_from_slice(&(sidecar.payload.len() as u64).to_le_bytes());
    out.extend_from_slice(&sidecar.payload);
    Ok(out)
}

/// Decodes sidecar bytes; truncated or trailing bytes are an error.
pub fn decode_sidecar(bytes: &[u8]) -> Result<Sidecar, MapFileError> {
    let mut pos: usize = 0;
    let mut take = |n: usize| -> Result<&[u8], MapFileError> {
        let end = pos.checked_add(n).ok_or(MapFileError::Truncated)?;
        let slice = bytes.get(pos..end).ok_or(MapFileError::Truncated)?;
        pos = end;
        Ok(slice)
    };
    if take(8)? != SIDECAR_MAGIC {
        return Err(MapFileError::BadMagic);
    }
    let schema = u32::from_le_bytes(take(4)?.try_into().unwrap_or_default());
    if schema != SCHEMA_VERSION {
        return Err(MapFileError::BadSchema(schema));
    }
    let name_len = usize::from(u16::from_le_bytes(take(2)?.try_into().unwrap_or_default()));
    let name = String::from_utf8(take(name_len)?.to_vec())
        .map_err(|_| MapFileError::BadHeader("sidecar name is not UTF-8".to_owned()))?;
    let key: [u8; 32] = take(32)?.try_into().unwrap_or_default();
    let len = u64::from_le_bytes(take(8)?.try_into().unwrap_or_default());
    let len = usize::try_from(len).map_err(|_| MapFileError::Truncated)?;
    let payload = take(len)?.to_vec();
    if pos != bytes.len() {
        return Err(MapFileError::BadHeader(
            "trailing bytes after sidecar payload".to_owned(),
        ));
    }
    Ok(Sidecar { name, key, payload })
}

/// Writes a sidecar through the temp-then-rename helper, returning the blake3 of
/// the bytes written.
pub fn write_sidecar(path: &Path, sidecar: &Sidecar) -> Result<[u8; 32], MapFileError> {
    let bytes = encode_sidecar(sidecar)?;
    write_atomic(path, &bytes)?;
    Ok(*blake3::hash(&bytes).as_bytes())
}

/// Reads and decodes the sidecar at `path`.
pub fn read_sidecar(path: &Path) -> Result<Sidecar, MapFileError> {
    decode_sidecar(&std::fs::read(path)?)
}

/// The cache directory of one world: `{out}/worlds/{seed}/{key16}/` holding
/// `world/` (sidecars and coarse files), `broad/` (broad tiles) and `regions/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldDirs {
    pub root: PathBuf,
    pub world: PathBuf,
    pub broad: PathBuf,
    pub regions: PathBuf,
}

impl WorldDirs {
    pub fn new(out: &Path, seed: u64, world_key: &[u8; 32]) -> Self {
        let root = out
            .join("worlds")
            .join(seed.to_string())
            .join(&hex(world_key)[..16]);
        Self {
            world: root.join("world"),
            broad: root.join("broad"),
            regions: root.join("regions"),
            root,
        }
    }

    /// Creates the three subdirectories.
    pub fn create(&self) -> std::io::Result<()> {
        for dir in [&self.world, &self.broad, &self.regions] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    /// `world/{name}-{key16}.bin`.
    pub fn sidecar_path(&self, name: &str, key: &[u8; 32]) -> PathBuf {
        self.world.join(format!("{name}-{}.bin", &hex(key)[..16]))
    }

    /// `broad/{stage}-t{x}_{z}-{key16}.tmap`.
    pub fn broad_tile_path(&self, stage: &str, tile: (u32, u32), key: &[u8; 32]) -> PathBuf {
        self.broad.join(format!(
            "{stage}-t{}_{}-{}.tmap",
            tile.0,
            tile.1,
            &hex(key)[..16]
        ))
    }

    /// `regions/r{x}_{z}-{key16}.tmap`.
    pub fn region_path(&self, index: (u32, u32), key: &[u8; 32]) -> PathBuf {
        self.regions
            .join(format!("r{}_{}-{}.tmap", index.0, index.1, &hex(key)[..16]))
    }
}

/// Removes the temp files that the temp-then-rename helper leaves behind when
/// a process dies between write and rename (`{name}.tmp-{pid}-{n}`) from
/// `dir`, not recursing. Returns how many it removed; a missing `dir` holds
/// none. Run it on start, before any writer in `dir` is running.
pub fn sweep_tmp(dir: &Path) -> std::io::Result<u64> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    };
    let mut removed = 0;
    for entry in entries {
        let entry = entry?;
        if entry.file_name().to_string_lossy().contains(".tmp-") && entry.file_type()?.is_file() {
            std::fs::remove_file(entry.path())?;
            removed += 1;
        }
    }
    Ok(removed)
}
