//! Typed per-cell reader (D-10): the value of one cell in every layer of every stage,
//! read from the stage map files a run produced (DEC-A15). `tethys serve /cell` and
//! the native viewer's inspector both read cells through this; a finite world's
//! cells are read by world position through [`read_world_cell`].

use tethys_engine::mapfile::{self, LayerData};
use tethys_engine::params::{DETAIL_CELL_BLOCKS, REGION_CORE_CELLS};
use tethys_engine::pipeline::{EngineError, LayerSpec, Run};
use tethys_engine::stages::PIPELINE;
use tethys_engine::stages::broad::{BROAD_LAYERS, BROAD_STAGE};
use tethys_engine::stages::region::{REGION_LAYERS, REGION_STAGE};

use crate::world::{BroadHeights, WorldFiles};

/// One cell's values: stages in PIPELINE order, layers in declared output order.
#[derive(Debug, Clone, PartialEq)]
pub struct CellValues {
    pub seed: u64,
    pub k: (i32, i32),
    pub x: u32,
    pub z: u32,
    /// Block coordinates of the cell centre.
    pub block_x: i64,
    pub block_z: i64,
    pub stages: Vec<StageCell>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StageCell {
    pub stage: &'static str,
    pub code_version: u32,
    pub cache_key: [u8; 32],
    pub layers: Vec<LayerCell>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayerCell {
    pub name: &'static str,
    pub units: &'static str,
    pub value: CellValue,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CellValue {
    F32(f32),
    U8(u8),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CellError {
    /// `axis` (`x` or `z`) is outside the continent; `message` names the valid range.
    OutOfDomain {
        axis: &'static str,
        message: String,
    },
    Internal(String),
}

/// The values of cell (x, z) in every layer of every stage of `run`, read from the
/// stage map files the run produced: stages in PIPELINE order, layers in declared
/// output order.
pub fn read_cell(run: &Run, x: u32, z: u32) -> Result<CellValues, CellError> {
    let c = &run.continent;
    if x >= c.width_cells {
        return Err(CellError::OutOfDomain {
            axis: "x",
            message: format!("x {x} is outside the domain; valid 0..{}", c.width_cells),
        });
    }
    if z >= c.height_cells {
        return Err(CellError::OutOfDomain {
            axis: "z",
            message: format!("z {z} is outside the domain; valid 0..{}", c.height_cells),
        });
    }
    let index = usize::try_from(u64::from(z) * u64::from(c.width_cells) + u64::from(x))
        .map_err(|e| CellError::Internal(e.to_string()))?;
    let mut stages = Vec::with_capacity(PIPELINE.len());
    for stage in PIPELINE {
        let Some(record) = run.stages.iter().find(|r| r.name == stage.name()) else {
            return Err(CellError::Internal(format!(
                "stage {} was not generated in this run",
                stage.name()
            )));
        };
        let file = mapfile::read(&record.path)
            .map_err(|e| CellError::Internal(EngineError::from(e).to_string()))?;
        if (file.header.width, file.header.height) != (c.width_cells, c.height_cells) {
            return Err(CellError::Internal(format!(
                "stage {} dimensions differ from the continent",
                stage.name()
            )));
        }
        let mut layers = Vec::with_capacity(stage.outputs().len());
        for spec in stage.outputs() {
            let value = file
                .layers
                .iter()
                .find(|l| l.name == spec.name)
                .and_then(|l| match &l.data {
                    LayerData::F32(v) => v.get(index).map(|&v| CellValue::F32(v)),
                    LayerData::U8(v) => v.get(index).map(|&b| CellValue::U8(b)),
                    // Only world files hold u16 layers; this per-tile reader never meets one.
                    LayerData::U16(v) => v.get(index).map(|&b| CellValue::F32(f32::from(b))),
                });
            let Some(value) = value else {
                return Err(CellError::Internal(format!(
                    "map file for {} lacks layer {} at cell ({x}, {z})",
                    stage.name(),
                    spec.name
                )));
            };
            layers.push(LayerCell {
                name: spec.name,
                units: spec.units,
                value,
            });
        }
        stages.push(StageCell {
            stage: stage.name(),
            code_version: file.header.stage_code_version,
            cache_key: record.cache_key,
            layers,
        });
    }
    // Block coordinates of the cell centre.
    let bpc = c.blocks_per_cell;
    let block_x = c.origin_x + i64::from(x) * bpc + bpc / 2;
    let block_z = c.origin_z + i64::from(z) * bpc + bpc / 2;
    Ok(CellValues {
        seed: c.seed,
        k: c.k,
        x,
        z,
        block_x,
        block_z,
        stages,
    })
}

/// Where a world cell's drawn height comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldSource {
    /// The built region at this index.
    Region((u32, u32)),
    /// The broad pass (the region is not built, or never will be).
    Broad,
}

/// One world position's values: the height the viewer draws there, and every
/// stored layer at it, the region's (when built) then the broad pass's.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldCellValues {
    pub seed: u64,
    /// The block asked for, in playable blocks from the north-west corner.
    pub block_x: i64,
    pub block_z: i64,
    /// The world detail cell holding it.
    pub detail: (i64, i64),
    pub source: WorldSource,
    pub height: f32,
    pub stages: Vec<StageCell>,
}

/// The values at playable block `block` of the world in `files`: the drawn
/// height (the region's detail cell where that region is built, the broad
/// pass under `broad` otherwise), the region file's layers at the cell when
/// built, and the broad tile's layers at the broad cell holding the block.
pub fn read_world_cell(
    files: &WorldFiles,
    broad: &BroadHeights,
    (block_x, block_z): (i64, i64),
) -> Result<WorldCellValues, CellError> {
    let g = &files.spec.geometry;
    for (axis, v) in [("x", block_x), ("z", block_z)] {
        if !(0..g.playable_blocks).contains(&v) {
            return Err(CellError::OutOfDomain {
                axis,
                message: format!(
                    "block {axis} {v} is outside the world; valid 0..{}",
                    g.playable_blocks
                ),
            });
        }
    }
    let internal = |e: EngineError| CellError::Internal(e.to_string());
    let (dx, dz) = (
        block_x.div_euclid(DETAIL_CELL_BLOCKS),
        block_z.div_euclid(DETAIL_CELL_BLOCKS),
    );
    let core = i64::from(REGION_CORE_CELLS);
    let index = ((dx / core) as u32, (dz / core) as u32);
    let mut stages = Vec::new();
    let mut drawn = None;
    if let Some(file) = files.read_region(index).map_err(internal)? {
        let i = ((dz % core) * core + dx % core) as usize;
        let stage = stage_cell(REGION_STAGE, REGION_LAYERS, &file, i)?;
        drawn = stage.layers.iter().find_map(|l| match (l.name, l.value) {
            ("height", CellValue::F32(v)) => Some(v),
            _ => None,
        });
        stages.push(stage);
    }
    let bspec = files.spec.broad();
    let cell = |b: i64| ((b - bspec.origin).div_euclid(bspec.cell_blocks)) as u32;
    let (file, (lx, lz)) = files
        .read_broad_tile((cell(block_x), cell(block_z)))
        .map_err(internal)?;
    let i = (lz * file.header.width + lx) as usize;
    stages.push(stage_cell(BROAD_STAGE, BROAD_LAYERS, &file, i)?);
    let (source, height) = match drawn {
        Some(h) => (WorldSource::Region(index), h),
        None => (WorldSource::Broad, broad.detail(dx, dz)),
    };
    Ok(WorldCellValues {
        seed: files.spec.seed,
        block_x,
        block_z,
        detail: (dx, dz),
        source,
        height,
        stages,
    })
}

/// Cell `i` of every layer `specs` names in `file`.
fn stage_cell(
    stage: &'static str,
    specs: &'static [LayerSpec],
    file: &mapfile::MapFile,
    i: usize,
) -> Result<StageCell, CellError> {
    let mut layers = Vec::with_capacity(specs.len());
    for spec in specs {
        let value = file
            .layers
            .iter()
            .find(|l| l.name == spec.name)
            .and_then(|l| match &l.data {
                LayerData::F32(v) => v.get(i).map(|&v| CellValue::F32(v)),
                LayerData::U8(v) => v.get(i).map(|&b| CellValue::U8(b)),
                LayerData::U16(v) => v.get(i).map(|&b| CellValue::F32(f32::from(b))),
            })
            .ok_or_else(|| {
                CellError::Internal(format!(
                    "{stage} file lacks layer {} at cell {i}",
                    spec.name
                ))
            })?;
        layers.push(LayerCell {
            name: spec.name,
            units: spec.units,
            value,
        });
    }
    Ok(StageCell {
        stage,
        code_version: file.header.stage_code_version,
        cache_key: file.header.cache_key,
        layers,
    })
}
