//! The generate entry point: resolves parameters, places the continent and writes
//! its versioned metadata under `{out}/{seed}/k{X}_{Z}/`.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::continent::{ContinentSpec, continent_spec};
use crate::params::{Overrides, ParamError, WorldParams, resolve_section};
use crate::{SCHEMA_VERSION, hex, write_atomic};

/// One generate request.
pub struct Request<'a> {
    pub seed: u64,
    pub k: (i32, i32),
    pub overrides: &'a Overrides,
    pub out_dir: &'a Path,
}

/// What a generate run produced.
pub struct Run {
    pub continent: ContinentSpec,
    pub continent_path: PathBuf,
}

#[derive(Debug)]
pub enum EngineError {
    Param(ParamError),
    Io(std::io::Error),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EngineError::Param(e) => write!(f, "{e}"),
            EngineError::Io(e) => write!(f, "i/o error: {e}"),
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

/// `{out}/{seed}/k{X}_{Z}`: every component below `out` is an integer.
pub fn continent_dir(out: &Path, seed: u64, k: (i32, i32)) -> PathBuf {
    out.join(seed.to_string()).join(format!("k{}_{}", k.0, k.1))
}

/// Places the continent for `(seed, k)` and writes `continent-{key16}.json`.
pub fn generate(req: &Request) -> Result<Run, EngineError> {
    req.overrides.check_sections(&["world"])?;
    let (world, world_bytes): (WorldParams, Vec<u8>) =
        resolve_section(req.overrides.section("world"), "world")?;
    world.validate()?;
    let continent = continent_spec(req.seed, req.k, &world);

    let dir = continent_dir(req.out_dir, req.seed, req.k);
    std::fs::create_dir_all(&dir)?;
    let key = continent_key(&world_bytes, req.seed, req.k);
    let continent_path = dir.join(format!("continent-{}.json", &hex(key.as_bytes())[..16]));

    let mut bytes =
        serde_json::to_vec_pretty(&continent.to_json()).map_err(std::io::Error::from)?;
    bytes.push(b'\n');
    write_atomic(&continent_path, &bytes)?;
    Ok(Run {
        continent,
        continent_path,
    })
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
