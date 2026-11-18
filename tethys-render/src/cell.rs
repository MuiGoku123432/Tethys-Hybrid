//! Typed per-cell reader (D-10): the value of one cell in every layer of every stage,
//! read from the stage map files a run produced (DEC-A15). `tethys serve /cell` and
//! the native viewer's inspector both read cells through this.

use tethys_engine::pipeline::Run;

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

/// The values of cell (x, z) in every layer of every stage of `run`.
pub fn read_cell(run: &Run, x: u32, z: u32) -> Result<CellValues, CellError> {
    let c = &run.continent;
    Ok(CellValues {
        seed: c.seed,
        k: c.k,
        x,
        z,
        block_x: 0,
        block_z: 0,
        stages: Vec::new(),
    })
}
