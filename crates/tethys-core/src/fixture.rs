//! Fixture manifest and payload loading.

use std::fmt::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The only manifest schema this reader accepts.
pub const SCHEMA_V1: &str = "tethys.fixture/1";

const GRID_ORDER_V1: &str = "z then x, x fastest";
const GRID_SAMPLE_V1: &str = "cell centre";

/// Why a fixture or checkpoint could not be opened.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum OpenError {
    /// A file could not be read.
    Io {
        /// The file that could not be read.
        path: String,
        /// What went wrong, for a person to read.
        message: String,
    },
    /// The manifest is not valid JSON or lacks a required field.
    MalformedManifest {
        /// What went wrong, for a person to read.
        message: String,
    },
    /// The manifest names a schema this reader does not implement.
    UnsupportedSchema {
        /// The schema the manifest names.
        found: String,
    },
    /// The manifest uses a grid or block mapping outside what the v1 reader implements.
    UnsupportedMapping {
        /// What went wrong, for a person to read.
        message: String,
    },
    /// A payload's bytes do not match the digest in the manifest. Nothing was decoded.
    CorruptArtifact {
        /// The payload file, relative to the fixture directory.
        file: String,
        /// The SHA-256 the manifest records, in lowercase hex.
        expected: String,
        /// The SHA-256 of the bytes on disk, in lowercase hex.
        actual: String,
    },
    /// A payload passed its digest but does not decode to the declared shape.
    MalformedPayload {
        /// The payload file, relative to the fixture directory.
        file: String,
        /// What went wrong, for a person to read.
        message: String,
    },
    /// The requested checkpoint is not in the manifest.
    UnknownCheckpoint {
        /// The checkpoint id that was asked for.
        id: String,
    },
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => write!(f, "cannot read {path}: {message}"),
            Self::MalformedManifest { message } => write!(f, "malformed manifest: {message}"),
            Self::UnsupportedSchema { found } => {
                write!(
                    f,
                    "unsupported schema {found}; this reader implements {SCHEMA_V1}"
                )
            }
            Self::UnsupportedMapping { message } => write!(f, "unsupported mapping: {message}"),
            Self::CorruptArtifact {
                file,
                expected,
                actual,
            } => {
                write!(
                    f,
                    "corrupt artifact {file}: expected sha256 {expected}, found {actual}"
                )
            }
            Self::MalformedPayload { file, message } => {
                write!(f, "malformed payload {file}: {message}")
            }
            Self::UnknownCheckpoint { id } => write!(f, "unknown checkpoint {id}"),
        }
    }
}

impl std::error::Error for OpenError {}

/// The horizontal sample grid: signed, half-open, one value per cell centre.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Grid {
    /// The lowest cell, as `[x, z]`.
    pub xz_min: [i64; 2],
    /// One past the highest cell, as `[x, z]`.
    pub xz_max_exclusive: [i64; 2],
    /// Distance between neighbouring cell centres, in metres.
    pub spacing_m: f64,
    /// The storage order of cells in each field array.
    pub order: String,
    /// Where in a cell its value applies.
    pub sample: String,
}

impl Grid {
    pub(crate) fn nx(&self) -> i64 {
        self.xz_max_exclusive[0] - self.xz_min[0]
    }

    pub(crate) fn nz(&self) -> i64 {
        self.xz_max_exclusive[1] - self.xz_min[1]
    }

    pub(crate) fn contains(&self, x: i64, z: i64) -> bool {
        x >= self.xz_min[0]
            && x < self.xz_max_exclusive[0]
            && z >= self.xz_min[1]
            && z < self.xz_max_exclusive[1]
    }

    /// Index of a cell that `contains` has accepted: z then x, x fastest.
    pub(crate) fn index(&self, x: i64, z: i64) -> usize {
        usize::try_from((z - self.xz_min[1]) * self.nx() + (x - self.xz_min[0]))
            .expect("a cell inside the grid has a non-negative index that fits usize")
    }

    /// The number of cells, or `None` if the extent is empty or too large to index.
    fn cell_count(&self) -> Option<usize> {
        let nx = self.xz_max_exclusive[0].checked_sub(self.xz_min[0])?;
        let nz = self.xz_max_exclusive[1].checked_sub(self.xz_min[1])?;
        if nx <= 0 || nz <= 0 {
            return None;
        }
        usize::try_from(nx.checked_mul(nz)?).ok()
    }
}

/// The named physical-to-block transform.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct BlockMapping {
    /// The name and version of this transform.
    pub id: String,
    /// Physical metres per block along x and z.
    pub horizontal_m_per_block: f64,
    /// Physical metres per block along y.
    pub vertical_m_per_block: f64,
    /// The physical position of block `(0, 0, 0)`, in metres.
    pub origin_m: [f64; 3],
    /// The lowest block y the snapshot covers.
    pub min_y: i64,
    /// One past the highest block y the snapshot covers.
    pub max_y_exclusive: i64,
}

/// One checkpoint entry in the manifest.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Checkpoint {
    /// The checkpoint's name within its fixture.
    pub id: String,
    /// Simulated time since the first checkpoint, in years.
    pub elapsed_years: f64,
    /// The payload file, relative to the fixture directory.
    pub file: String,
    /// The SHA-256 of the payload file, in lowercase hex.
    pub sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
struct DefaultSolid {
    material: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Manifest {
    id: String,
    origin: String,
    grid: Grid,
    block_mapping: BlockMapping,
    default_solid: DefaultSolid,
    declared_fields: Vec<String>,
    checkpoints: Vec<Checkpoint>,
}

/// A depression with stored water and a spill threshold.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Basin {
    /// The basin's name.
    pub id: String,
    /// The cell the basin occupies, as `[x, z]`.
    pub cell_xz: [i64; 2],
    /// Water held in the basin, in cubic metres.
    pub stored_m3: f64,
    /// The water level at which the basin overflows, in metres.
    pub spill_y_m: f64,
    /// The outlet the basin drains to once it spills.
    pub outlet_id: String,
    /// Whether the basin is below, at or above its spill level.
    pub state: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct OccupancyOverride {
    pub xz: [i64; 2],
    pub solid_y_intervals: Vec<[i64; 2]>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Payload {
    pub ground_m: Vec<f64>,
    pub water_top_m: Vec<Option<f64>>,
    pub water_body: Vec<Option<String>>,
    pub receiver: Vec<Option<String>>,
    pub discharge_m3_s: Vec<Option<f64>>,
    #[serde(default)]
    pub occupancy_overrides: Vec<OccupancyOverride>,
    #[serde(default)]
    pub basins: Vec<Basin>,
}

#[derive(Debug)]
pub(crate) struct Shared {
    pub fixture_id: String,
    pub origin: String,
    pub grid: Grid,
    pub mapping: BlockMapping,
    pub solid_material: String,
    pub declared_fields: Vec<String>,
}

/// An opened fixture: a verified manifest and every checkpoint payload, digest-checked.
#[derive(Debug)]
pub struct Fixture {
    shared: Arc<Shared>,
    checkpoints: Vec<(Checkpoint, Arc<Payload>)>,
}

/// A read handle pinned to one checkpoint. It is immutable: the same query always gives the
/// same answer, whatever other handles are open.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub(crate) shared: Arc<Shared>,
    pub(crate) checkpoint: Checkpoint,
    pub(crate) data: Arc<Payload>,
}

fn io_error(path: &Path, error: &std::io::Error) -> OpenError {
    OpenError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(out, "{byte:02x}").expect("writing to a String cannot fail");
    }
    out
}

impl Fixture {
    /// Open the fixture in `dir`. Every payload is hashed and compared with the manifest before
    /// it is decoded, so a damaged file is reported as corrupt, never as different terrain.
    ///
    /// # Errors
    ///
    /// Returns an [`OpenError`] if a file cannot be read, the manifest is malformed or names
    /// an unsupported schema or mapping, a payload's digest does not match, or a payload does
    /// not decode to the declared shape.
    pub fn open(dir: impl AsRef<Path>) -> Result<Self, OpenError> {
        let dir = dir.as_ref();
        let manifest_path = dir.join("manifest.json");
        let bytes = std::fs::read(&manifest_path).map_err(|e| io_error(&manifest_path, &e))?;

        // Read the schema first, so an unknown schema is reported as such and not as a
        // missing-field error from a shape this reader does not know.
        let raw: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|e| OpenError::MalformedManifest {
                message: e.to_string(),
            })?;
        let schema = raw.get("schema").and_then(|s| s.as_str()).ok_or_else(|| {
            OpenError::MalformedManifest {
                message: "missing string field `schema`".into(),
            }
        })?;
        if schema != SCHEMA_V1 {
            return Err(OpenError::UnsupportedSchema {
                found: schema.to_string(),
            });
        }
        let manifest: Manifest =
            serde_json::from_value(raw).map_err(|e| OpenError::MalformedManifest {
                message: e.to_string(),
            })?;
        let cells = check_mapping(&manifest)?;
        let mut checkpoints = Vec::with_capacity(manifest.checkpoints.len());
        for checkpoint in &manifest.checkpoints {
            let path: PathBuf = dir.join(&checkpoint.file);
            let bytes = std::fs::read(&path).map_err(|e| io_error(&path, &e))?;
            let actual = hex(&Sha256::digest(&bytes));
            if actual != checkpoint.sha256 {
                return Err(OpenError::CorruptArtifact {
                    file: checkpoint.file.clone(),
                    expected: checkpoint.sha256.clone(),
                    actual,
                });
            }
            let payload: Payload =
                serde_json::from_slice(&bytes).map_err(|e| OpenError::MalformedPayload {
                    file: checkpoint.file.clone(),
                    message: e.to_string(),
                })?;
            check_payload(&manifest, &payload, cells).map_err(|message| {
                OpenError::MalformedPayload {
                    file: checkpoint.file.clone(),
                    message,
                }
            })?;
            checkpoints.push((checkpoint.clone(), Arc::new(payload)));
        }

        Ok(Self {
            shared: Arc::new(Shared {
                fixture_id: manifest.id,
                origin: manifest.origin,
                grid: manifest.grid,
                mapping: manifest.block_mapping,
                solid_material: manifest.default_solid.material,
                declared_fields: manifest.declared_fields,
            }),
            checkpoints,
        })
    }

    /// The fixture's identifier.
    pub fn id(&self) -> &str {
        &self.shared.fixture_id
    }

    /// The checkpoints in manifest order.
    pub fn checkpoints(&self) -> impl Iterator<Item = &Checkpoint> {
        self.checkpoints.iter().map(|(c, _)| c)
    }

    /// Pin a read handle to one checkpoint.
    ///
    /// # Errors
    ///
    /// Returns [`OpenError::UnknownCheckpoint`] if the manifest has no checkpoint with this id.
    pub fn snapshot(&self, checkpoint_id: &str) -> Result<Snapshot, OpenError> {
        self.checkpoints
            .iter()
            .find(|(c, _)| c.id == checkpoint_id)
            .map(|(c, data)| Snapshot {
                shared: Arc::clone(&self.shared),
                checkpoint: c.clone(),
                data: Arc::clone(data),
            })
            .ok_or_else(|| OpenError::UnknownCheckpoint {
                id: checkpoint_id.to_string(),
            })
    }
}

/// Check the grid and block mapping against what the v1 reader implements, and return the
/// number of cells in the grid.
#[expect(
    clippy::float_cmp,
    reason = "the unit mapping is declared with exact literals, so exact comparison is the test"
)]
fn check_mapping(manifest: &Manifest) -> Result<usize, OpenError> {
    let unsupported = |message: String| OpenError::UnsupportedMapping { message };
    let grid = &manifest.grid;
    let cells = grid
        .cell_count()
        .ok_or_else(|| unsupported("grid extent is empty or too large".into()))?;
    if grid.order != GRID_ORDER_V1 {
        return Err(unsupported(format!("grid order `{}`", grid.order)));
    }
    if grid.sample != GRID_SAMPLE_V1 {
        return Err(unsupported(format!("grid sample `{}`", grid.sample)));
    }
    let map = &manifest.block_mapping;
    // The v1 reader implements only the unit mapping the authored fixtures use: one metre per
    // block on every axis, origin at zero, grid spacing one metre.
    if grid.spacing_m != 1.0
        || map.horizontal_m_per_block != 1.0
        || map.vertical_m_per_block != 1.0
        || map.origin_m != [0.0, 0.0, 0.0]
    {
        return Err(unsupported(format!(
            "block mapping `{}` is not the unit mapping",
            map.id
        )));
    }
    if map.min_y >= map.max_y_exclusive {
        return Err(unsupported(
            "block mapping has an empty vertical range".into(),
        ));
    }
    // Block heights are converted to f64 when sampling; the i32 range converts exactly.
    if i32::try_from(map.min_y).is_err() || i32::try_from(map.max_y_exclusive).is_err() {
        return Err(unsupported(
            "block mapping's vertical range exceeds 32 bits".into(),
        ));
    }
    Ok(cells)
}

fn check_payload(manifest: &Manifest, payload: &Payload, cells: usize) -> Result<(), String> {
    let lengths = [
        ("ground_m", payload.ground_m.len()),
        ("water_top_m", payload.water_top_m.len()),
        ("water_body", payload.water_body.len()),
        ("receiver", payload.receiver.len()),
        ("discharge_m3_s", payload.discharge_m3_s.len()),
    ];
    for (name, len) in lengths {
        if len != cells {
            return Err(format!("field `{name}` has {len} cells, expected {cells}"));
        }
    }
    if payload.ground_m.iter().any(|g| !g.is_finite()) {
        return Err("field `ground_m` holds a non-finite value".into());
    }
    for (i, water) in payload.water_top_m.iter().enumerate() {
        if let Some(top) = water
            && (!top.is_finite() || *top < payload.ground_m[i])
        {
            return Err(format!(
                "cell {i}: water top is below the ground or not finite"
            ));
        }
    }
    let map = &manifest.block_mapping;
    for over in &payload.occupancy_overrides {
        if !manifest.grid.contains(over.xz[0], over.xz[1]) {
            return Err(format!(
                "occupancy override at {:?} is outside the grid",
                over.xz
            ));
        }
        let mut previous_hi = map.min_y;
        for [lo, hi] in &over.solid_y_intervals {
            if lo >= hi || *lo < previous_hi || *hi > map.max_y_exclusive {
                return Err(format!(
                    "occupancy override at {:?} has unsorted, empty or out-of-range intervals",
                    over.xz
                ));
            }
            previous_hi = *hi;
        }
    }
    for basin in &payload.basins {
        if !manifest.grid.contains(basin.cell_xz[0], basin.cell_xz[1]) {
            return Err(format!("basin `{}` is outside the grid", basin.id));
        }
    }
    Ok(())
}
