//! Typed per-cell reader (D-10): the value of one cell in every layer of every stage,
//! read from the stage map files a run produced (DEC-A15). `tethys serve /cell` and
//! the native viewer's inspector both read cells through this.

use tethys_engine::mapfile::{self, LayerData};
use tethys_engine::pipeline::{EngineError, Run};
use tethys_engine::stages::PIPELINE;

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
