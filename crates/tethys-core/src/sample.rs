//! Batched surface and volume queries on a pinned snapshot.

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

use crate::fixture::{Basin, BlockMapping, Grid, Snapshot};

/// Surface fields a v1 snapshot can answer when the manifest declares them.
const SURFACE_FIELDS: [&str; 6] = [
    "ground_m",
    "water_top_m",
    "water_body",
    "receiver",
    "discharge_m3_s",
    "basins",
];
/// Derived from `receiver`: the named outlet a wet cell finally drains to.
const DERIVED_OUTLET: &str = "outlet";
/// Volume fields a v1 snapshot can answer when the manifest declares them.
const VOLUME_FIELDS: [&str; 2] = ["solid_occupancy", "material"];

const FLUID_MATERIAL: &str = "fresh_water";

/// Why a read failed. A read never falls back to a default value.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ReadError {
    /// The request reaches outside the snapshot's domain. Nothing is extrapolated.
    OutsideDomain {
        /// What went wrong, for a person to read.
        message: String,
    },
    /// The snapshot does not carry this field, or cannot answer it for this kind of query.
    UnsupportedField {
        /// The field that was asked for.
        field: String,
        /// Why the snapshot cannot answer it.
        reason: String,
    },
    /// The request itself is not well formed.
    InvalidRequest {
        /// What went wrong, for a person to read.
        message: String,
    },
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutsideDomain { message } => write!(f, "outside domain: {message}"),
            Self::UnsupportedField { field, reason } => {
                write!(f, "unsupported field `{field}`: {reason}")
            }
            Self::InvalidRequest { message } => write!(f, "invalid request: {message}"),
        }
    }
}

impl std::error::Error for ReadError {}

/// A half-open window of cells, `[min, max_exclusive)` in x and z.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct XzWindow {
    /// The lowest cell, as `[x, z]`.
    pub min: [i64; 2],
    /// One past the highest cell, as `[x, z]`.
    pub max_exclusive: [i64; 2],
}

impl XzWindow {
    /// The window holding the single cell `(x, z)`.
    pub fn cell(x: i64, z: i64) -> Self {
        Self {
            min: [x, z],
            max_exclusive: [x + 1, z + 1],
        }
    }
}

/// A half-open box of blocks, `[min, max_exclusive)` in x, y and z.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BlockBox {
    /// The lowest block, as `[x, y, z]`.
    pub min: [i64; 3],
    /// One past the highest block, as `[x, y, z]`.
    pub max_exclusive: [i64; 3],
}

/// One requested value. `Absent` means the field exists but has no value at this cell, as with
/// water on dry land.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum FieldValue {
    /// A physical quantity, in the unit the field name states.
    Number(f64),
    /// A name, such as a water body.
    Text(String),
    /// Another cell of the grid, as a receiver.
    Cell {
        /// The cell's x coordinate.
        x: i64,
        /// The cell's z coordinate.
        z: i64,
    },
    /// A named outlet where water leaves the snapshot.
    Outlet {
        /// The outlet's name.
        outlet: String,
    },
    /// The basin occupying the cell.
    Basin(Basin),
    /// The field has no value at this cell.
    Absent,
}

impl FieldValue {
    /// The number, if this value is one.
    #[must_use]
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// The text, if this value is text.
    #[must_use]
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(s) => Some(s),
            _ => None,
        }
    }
}

/// One cell of a surface batch, holding exactly the requested fields.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SurfaceCell {
    /// The cell's x coordinate.
    pub x: i64,
    /// The cell's z coordinate.
    pub z: i64,
    /// The requested fields and their values at this cell.
    pub values: BTreeMap<String, FieldValue>,
}

impl SurfaceCell {
    /// The value of a requested field.
    pub fn get(&self, field: &str) -> Option<&FieldValue> {
        self.values.get(field)
    }
}

/// The answer to a surface query. Cells run z then x, x fastest.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SurfaceBatch {
    /// The fixture the answer came from.
    pub fixture: String,
    /// The checkpoint the answer came from.
    pub checkpoint: String,
    /// The window that was asked for.
    pub window: XzWindow,
    /// The fields that were asked for, without repeats.
    pub fields: Vec<String>,
    /// One entry per cell of the window.
    pub cells: Vec<SurfaceCell>,
}

/// What fills a run of blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Occupancy {
    /// Empty.
    Air,
    /// Rock or another solid material.
    Solid,
    /// Water.
    Fluid,
}

/// A vertical run `[lo, hi)` of blocks with one occupancy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Span {
    /// The lowest block y of the run.
    pub lo: i64,
    /// One past the highest block y of the run.
    pub hi: i64,
    /// What fills the run.
    pub occupancy: Occupancy,
    /// The material, when `material` was requested and the run is not air.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
}

/// One block column: sorted, non-overlapping spans that cover the requested vertical range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Column {
    /// The column's x coordinate.
    pub x: i64,
    /// The column's z coordinate.
    pub z: i64,
    /// The runs of the column, from the bottom up.
    pub spans: Vec<Span>,
}

/// The answer to a volume query. Columns run z then x, x fastest.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpanBatch {
    /// The fixture the answer came from.
    pub fixture: String,
    /// The checkpoint the answer came from.
    pub checkpoint: String,
    /// The box that was asked for.
    pub block_box: BlockBox,
    /// The fields that were asked for, without repeats.
    pub fields: Vec<String>,
    /// One entry per column of the box.
    pub columns: Vec<Column>,
}

/// What a snapshot is and what it can answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Description {
    /// The fixture's identifier.
    pub fixture: String,
    /// How the fixture was made, such as authored or simulated.
    pub origin: String,
    /// The checkpoint this handle is pinned to.
    pub checkpoint: String,
    /// Simulated time since the first checkpoint, in years.
    pub elapsed_years: f64,
    /// The SHA-256 of the checkpoint's payload, in lowercase hex.
    pub payload_sha256: String,
    /// The horizontal sample grid.
    pub grid: Grid,
    /// The physical-to-block transform.
    pub block_mapping: BlockMapping,
    /// Fields a surface query can ask for.
    pub surface_fields: Vec<String>,
    /// Fields a volume query can ask for.
    pub volume_fields: Vec<String>,
}

impl Snapshot {
    /// The checkpoint this handle is pinned to.
    pub fn checkpoint_id(&self) -> &str {
        &self.checkpoint.id
    }

    fn declares(&self, field: &str) -> bool {
        self.shared.declared_fields.iter().any(|f| f == field)
    }

    fn surface_fields(&self) -> Vec<String> {
        let mut fields: Vec<String> = SURFACE_FIELDS
            .into_iter()
            .filter(|f| self.declares(f))
            .map(str::to_owned)
            .collect();
        if self.declares("receiver") {
            fields.push(DERIVED_OUTLET.to_string());
        }
        fields
    }

    fn volume_fields(&self) -> Vec<String> {
        VOLUME_FIELDS
            .into_iter()
            .filter(|f| self.declares(f))
            .map(str::to_owned)
            .collect()
    }

    /// Bounds, units, fields and provenance of this snapshot.
    pub fn describe(&self) -> Description {
        Description {
            fixture: self.shared.fixture_id.clone(),
            origin: self.shared.origin.clone(),
            checkpoint: self.checkpoint.id.clone(),
            elapsed_years: self.checkpoint.elapsed_years,
            payload_sha256: self.checkpoint.sha256.clone(),
            grid: self.shared.grid.clone(),
            block_mapping: self.shared.mapping.clone(),
            surface_fields: self.surface_fields(),
            volume_fields: self.volume_fields(),
        }
    }

    fn check_fields(
        requested: &[&str],
        available: &[String],
        other_kind: &[String],
        other_name: &str,
    ) -> Result<Vec<String>, ReadError> {
        if requested.is_empty() {
            return Err(ReadError::InvalidRequest {
                message: "no fields requested".into(),
            });
        }
        let mut fields = Vec::with_capacity(requested.len());
        for field in requested {
            if !available.iter().any(|f| f == field) {
                let reason = if other_kind.iter().any(|f| f == field) {
                    format!("`{field}` is a {other_name} field")
                } else {
                    "not carried by this snapshot".to_string()
                };
                return Err(ReadError::UnsupportedField {
                    field: field.to_string(),
                    reason,
                });
            }
            if !fields.iter().any(|f| f == field) {
                fields.push(field.to_string());
            }
        }
        Ok(fields)
    }

    fn check_window(&self, window: XzWindow) -> Result<(), ReadError> {
        if window.min[0] >= window.max_exclusive[0] || window.min[1] >= window.max_exclusive[1] {
            return Err(ReadError::InvalidRequest {
                message: "empty window".into(),
            });
        }
        let grid = &self.shared.grid;
        if !grid.contains(window.min[0], window.min[1])
            || !grid.contains(window.max_exclusive[0] - 1, window.max_exclusive[1] - 1)
        {
            return Err(ReadError::OutsideDomain {
                message: format!(
                    "window x [{}, {}) z [{}, {}) is not inside x [{}, {}) z [{}, {})",
                    window.min[0],
                    window.max_exclusive[0],
                    window.min[1],
                    window.max_exclusive[1],
                    grid.xz_min[0],
                    grid.xz_max_exclusive[0],
                    grid.xz_min[1],
                    grid.xz_max_exclusive[1],
                ),
            });
        }
        Ok(())
    }

    /// Where a cell drains: the next cell, or a named outlet.
    pub(crate) fn receiver(&self, x: i64, z: i64) -> FieldValue {
        match &self.data.receiver[self.shared.grid.index(x, z)] {
            None => FieldValue::Absent,
            Some(text) => parse_receiver(text),
        }
    }

    /// Follow receivers from a cell to its named outlet. `None` if the cell has no receiver,
    /// the chain leaves the grid, or it loops.
    pub(crate) fn outlet(&self, x: i64, z: i64) -> Option<String> {
        let grid = &self.shared.grid;
        let (mut x, mut z) = (x, z);
        for _ in 0..=(grid.nx() * grid.nz()) {
            match self.receiver(x, z) {
                FieldValue::Outlet { outlet } => return Some(outlet),
                FieldValue::Cell { x: nx, z: nz } if grid.contains(nx, nz) => (x, z) = (nx, nz),
                _ => return None,
            }
        }
        None
    }

    fn surface_value(&self, field: &str, x: i64, z: i64) -> FieldValue {
        let i = self.shared.grid.index(x, z);
        let number = |v: Option<f64>| v.map_or(FieldValue::Absent, FieldValue::Number);
        match field {
            "ground_m" => FieldValue::Number(self.data.ground_m[i]),
            "water_top_m" => number(self.data.water_top_m[i]),
            "discharge_m3_s" => number(self.data.discharge_m3_s[i]),
            "water_body" => self.data.water_body[i]
                .clone()
                .map_or(FieldValue::Absent, FieldValue::Text),
            "receiver" => self.receiver(x, z),
            DERIVED_OUTLET => self
                .outlet(x, z)
                .map_or(FieldValue::Absent, |outlet| FieldValue::Outlet { outlet }),
            "basins" => self
                .data
                .basins
                .iter()
                .find(|b| b.cell_xz == [x, z])
                .map_or(FieldValue::Absent, |b| FieldValue::Basin(b.clone())),
            _ => unreachable!("check_fields accepted an unknown surface field"),
        }
    }

    /// Read the requested fields for every cell in `window`.
    ///
    /// # Errors
    ///
    /// Returns [`ReadError::InvalidRequest`] for an empty window or field list,
    /// [`ReadError::UnsupportedField`] for a field this snapshot cannot answer as a surface
    /// field, and [`ReadError::OutsideDomain`] if the window is not wholly inside the grid.
    pub fn sample_surface(
        &self,
        window: XzWindow,
        fields: &[&str],
    ) -> Result<SurfaceBatch, ReadError> {
        let fields = Self::check_fields(
            fields,
            &self.surface_fields(),
            &self.volume_fields(),
            "volume",
        )?;
        self.check_window(window)?;
        let mut cells = Vec::new();
        for z in window.min[1]..window.max_exclusive[1] {
            for x in window.min[0]..window.max_exclusive[0] {
                let values = fields
                    .iter()
                    .map(|f| (f.clone(), self.surface_value(f, x, z)))
                    .collect();
                cells.push(SurfaceCell { x, z, values });
            }
        }
        Ok(SurfaceBatch {
            fixture: self.shared.fixture_id.clone(),
            checkpoint: self.checkpoint.id.clone(),
            window,
            fields,
            cells,
        })
    }

    /// What fills block `(x, y, z)`. The Phase 1 convention is a block-centre test against the
    /// stored ground and water surfaces; explicit solid intervals replace the default column.
    pub(crate) fn occupancy_at(&self, x: i64, y: i64, z: i64) -> Occupancy {
        let i = self.shared.grid.index(x, z);
        let centre = block_centre(y);
        let solid = match self
            .data
            .occupancy_overrides
            .iter()
            .find(|o| o.xz == [x, z])
        {
            Some(over) => over
                .solid_y_intervals
                .iter()
                .any(|[lo, hi]| y >= *lo && y < *hi),
            None => centre < self.data.ground_m[i],
        };
        if solid {
            return Occupancy::Solid;
        }
        match self.data.water_top_m[i] {
            Some(top) if centre > self.data.ground_m[i] && centre < top => Occupancy::Fluid,
            _ => Occupancy::Air,
        }
    }

    /// Read sorted, non-overlapping spans that cover every column of `block_box`. A column can
    /// hold several solid runs, so gaps, overhangs and water under a roof are representable.
    ///
    /// # Errors
    ///
    /// Returns [`ReadError::InvalidRequest`] for an empty box or field list,
    /// [`ReadError::UnsupportedField`] for a field this snapshot cannot answer as a volume
    /// field, and [`ReadError::OutsideDomain`] if the box is not wholly inside the snapshot.
    pub fn sample_volume(
        &self,
        block_box: BlockBox,
        fields: &[&str],
    ) -> Result<SpanBatch, ReadError> {
        let fields = Self::check_fields(
            fields,
            &self.volume_fields(),
            &self.surface_fields(),
            "surface",
        )?;
        let [x0, y0, z0] = block_box.min;
        let [x1, y1, z1] = block_box.max_exclusive;
        if y0 >= y1 {
            return Err(ReadError::InvalidRequest {
                message: "empty vertical range".into(),
            });
        }
        self.check_window(XzWindow {
            min: [x0, z0],
            max_exclusive: [x1, z1],
        })?;
        let map = &self.shared.mapping;
        if y0 < map.min_y || y1 > map.max_y_exclusive {
            return Err(ReadError::OutsideDomain {
                message: format!(
                    "y [{y0}, {y1}) is not inside y [{}, {})",
                    map.min_y, map.max_y_exclusive
                ),
            });
        }
        let with_material = fields.iter().any(|f| f == "material");
        let material = |occupancy| match occupancy {
            Occupancy::Solid if with_material => Some(self.shared.solid_material.clone()),
            Occupancy::Fluid if with_material => Some(FLUID_MATERIAL.to_string()),
            _ => None,
        };
        let mut columns = Vec::new();
        for z in z0..z1 {
            for x in x0..x1 {
                let mut spans: Vec<Span> = Vec::new();
                for y in y0..y1 {
                    let occupancy = self.occupancy_at(x, y, z);
                    match spans.last_mut() {
                        Some(last) if last.occupancy == occupancy => last.hi = y + 1,
                        _ => spans.push(Span {
                            lo: y,
                            hi: y + 1,
                            occupancy,
                            material: material(occupancy),
                        }),
                    }
                }
                columns.push(Column { x, z, spans });
            }
        }
        Ok(SpanBatch {
            fixture: self.shared.fixture_id.clone(),
            checkpoint: self.checkpoint.id.clone(),
            block_box,
            fields,
            columns,
        })
    }
}

/// The height of a block's centre in the unit mapping.
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "block y lies in the mapping's vertical range, which opening a fixture limits to i32"
)]
fn block_centre(y: i64) -> f64 {
    y as f64 + 0.5
}

/// A receiver is `"x,z"` for a cell, or any other text for a named outlet.
fn parse_receiver(text: &str) -> FieldValue {
    if let Some((x, z)) = text.split_once(',')
        && let (Ok(x), Ok(z)) = (x.trim().parse(), z.trim().parse())
    {
        return FieldValue::Cell { x, z };
    }
    FieldValue::Outlet {
        outlet: text.to_string(),
    }
}
