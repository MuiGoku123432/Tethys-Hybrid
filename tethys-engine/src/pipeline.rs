//! The generate entry point: resolves parameters, places the continent, writes its
//! versioned metadata under `{out}/{seed}/k{X}_{Z}/`, then runs the stages of
//! [`PIPELINE`] in order, each writing one keyed map file (D-04, D-05, D-06).

use std::fmt;
use std::path::{Path, PathBuf};

use crate::continent::{ContinentSpec, continent_spec};
use crate::mapfile::{self, DType, Header, InputRef, Layer, LayerData, MapFile, MapFileError};
use crate::params::{Overrides, ParamError, WorldParams, resolve_section};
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
            LayerData::U8(_) => panic!("input {stage}/{layer} is not f32"),
        }
    }

    /// The declared u8 input `stage/layer`. Panics if the stage did not declare it.
    pub fn u8(&self, stage: &str, layer: &str) -> &[u8] {
        match &self.get(stage, layer).data {
            LayerData::U8(v) => v,
            LayerData::F32(_) => panic!("input {stage}/{layer} is not u8"),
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
