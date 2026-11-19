//! The D-09 counted checks for generated continents and the D-22 event history,
//! re-derived on demand (D-21). Precursor of VWR-08: Phase 3 adds report.md,
//! images and river checks. Nothing is written into a continent directory beyond
//! what `generate` itself writes.

use std::path::Path;

use crate::grid::max_adjacent_step;
use crate::mapfile::{self, LayerData, MapFile};
use crate::params::Overrides;
use crate::pipeline::{EngineError, Request, Run, generate};
use crate::stages::tectonics::history::Event;

/// D-09 coastal-step limit per 400 m cell on `relief/height` within
/// [`COAST_BAND_CELLS`] of the coast; confirmed at UAT. Derived in plan 06 as
/// L = ceil(max(1.25 x S0 + 2 x `stages::crust::COAST_ROUGHNESS_MAX_M`,
/// 1.25 x S_cap) / 50) x 50 m with S0 = 171.3 m and S_cap = 174.9 m, which keeps
/// a reserve for the full coast-roughness range.
pub const COAST_STEP_LIMIT_M: f32 = 400.0;

/// Chebyshev distance from a coastline cell within which the coastal step is measured.
pub const COAST_BAND_CELLS: usize = 3;

/// One counted check: its name, whether it passed and the counted value behind it.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub name: &'static str,
    pub passed: bool,
    pub detail: String,
}

/// The checks and the re-derived event history for one continent.
#[derive(Debug, Clone)]
pub struct ContinentReport {
    pub k: (i32, i32),
    pub checks: Vec<Check>,
    pub events: Vec<Event>,
}

/// Every continent's report plus the determinism check, when it was run.
#[derive(Debug, Clone)]
pub struct Report {
    pub seed: u64,
    pub continents: Vec<ContinentReport>,
    pub determinism: Option<Check>,
}

impl Report {
    /// Every failed check, continents first, then determinism.
    pub fn failures(&self) -> impl Iterator<Item = &Check> {
        self.continents
            .iter()
            .flat_map(|c| &c.checks)
            .chain(&self.determinism)
            .filter(|c| !c.passed)
    }
}

/// Generates the continent for `seed` at each k in `ks` into `work_dir` (the usual
/// `{work_dir}/{seed}/kX_Z/` layout, reusing its cache) and runs the counted checks
/// on it.
///
/// # Errors
///
/// Any generate error, an unreadable map file or a missing layer.
pub fn report(
    seed: u64,
    ks: &[(i32, i32)],
    overrides: &Overrides,
    work_dir: &Path,
    determinism_orders: Option<usize>,
) -> Result<Report, EngineError> {
    let continents = ks
        .iter()
        .map(|&k| continent_report(seed, k, overrides, work_dir))
        .collect::<Result<Vec<_>, _>>()?;
    // Wired in the determinism task.
    let _ = determinism_orders;
    Ok(Report {
        seed,
        continents,
        determinism: None,
    })
}

fn continent_report(
    seed: u64,
    k: (i32, i32),
    overrides: &Overrides,
    work_dir: &Path,
) -> Result<ContinentReport, EngineError> {
    let run = generate(&Request {
        seed,
        k,
        overrides,
        out_dir: work_dir,
        through: None,
        no_cache: false,
    })?;
    let (w, h) = (
        run.continent.width_cells as usize,
        run.continent.height_cells as usize,
    );
    let relief = stage_file(&run, "relief")?;
    let height = f32_layer(&relief, "relief", "height", w * h)?;
    let checks = vec![coast_step(height, w, h, run.continent.sea_level_m)];
    Ok(ContinentReport {
        k,
        checks,
        events: Vec::new(),
    })
}

/// The map file `generate` wrote for `stage` in this run.
fn stage_file(run: &Run, stage: &'static str) -> Result<MapFile, EngineError> {
    let Some(record) = run.stages.iter().find(|r| r.name == stage) else {
        return Err(EngineError::Stage {
            stage,
            message: "stage was not generated in this run".to_owned(),
        });
    };
    Ok(mapfile::read(&record.path)?)
}

fn layer<'f>(
    file: &'f MapFile,
    stage: &'static str,
    name: &str,
    cells: usize,
) -> Result<&'f LayerData, EngineError> {
    let found = file
        .layers
        .iter()
        .find(|l| l.name == name)
        .ok_or_else(|| EngineError::Stage {
            stage,
            message: format!("map file lacks layer {name}"),
        })?;
    let len = match &found.data {
        LayerData::F32(v) => v.len(),
        LayerData::U8(v) => v.len(),
    };
    if len != cells {
        return Err(EngineError::Stage {
            stage,
            message: format!("layer {name} has {len} cells, expected {cells}"),
        });
    }
    Ok(&found.data)
}

fn f32_layer<'f>(
    file: &'f MapFile,
    stage: &'static str,
    name: &str,
    cells: usize,
) -> Result<&'f [f32], EngineError> {
    match layer(file, stage, name, cells)? {
        LayerData::F32(v) => Ok(v),
        LayerData::U8(_) => Err(EngineError::Stage {
            stage,
            message: format!("layer {name} is not f32"),
        }),
    }
}

/// Cells within [`COAST_BAND_CELLS`] (Chebyshev) of a coastline cell, a cell with a
/// 4-neighbour on the other side of `sea`.
fn coast_band(height: &[f32], w: usize, h: usize, sea: f32) -> Vec<bool> {
    let land = |i: usize| height[i] >= sea;
    let coast: Vec<bool> = (0..w * h)
        .map(|i| {
            let (x, z) = (i % w, i / w);
            [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (z > 0).then(|| i - w),
                (z + 1 < h).then(|| i + w),
            ]
            .into_iter()
            .flatten()
            .any(|j| land(j) != land(i))
        })
        .collect();
    // A Chebyshev disc is a square, so the dilation separates into rows then columns.
    let r = COAST_BAND_CELLS;
    let rows: Vec<bool> = (0..w * h)
        .map(|i| {
            let (x, z) = (i % w, i / w);
            (x.saturating_sub(r)..=(x + r).min(w - 1)).any(|xx| coast[z * w + xx])
        })
        .collect();
    (0..w * h)
        .map(|i| {
            let (x, z) = (i % w, i / w);
            (z.saturating_sub(r)..=(z + r).min(h - 1)).any(|zz| rows[zz * w + x])
        })
        .collect()
}

/// D-09 coastal step: the largest 4-adjacent step of `height` over pairs inside
/// the coast band, against [`COAST_STEP_LIMIT_M`].
fn coast_step(height: &[f32], w: usize, h: usize, sea: f32) -> Check {
    let band = coast_band(height, w, h, sea);
    let cells = band.iter().filter(|&&b| b).count();
    let (step, at) = max_adjacent_step(height, w, |i| band[i]);
    Check {
        name: "coast_step",
        passed: step <= COAST_STEP_LIMIT_M,
        detail: format!(
            "max step {step:.0} m at ({}, {}) over {cells} coast-band cells, limit {COAST_STEP_LIMIT_M:.0} m",
            at % w,
            at / w
        ),
    }
}

/// D-09 enclosed water (stub).
fn enclosed_water(height: &[f32], low_cause: &[u8], w: usize, h: usize, sea: f32) -> Check {
    let _ = (height, low_cause, w, h, sea);
    todo!("enclosed_water")
}

/// D-09 belts traced to events (stub).
fn belts_traced(
    uplift_rate: &[f32],
    thickness: &[f32],
    event_id: &[u8],
    w: usize,
    h: usize,
    belt_thickness_m: f32,
    events: &[Event],
) -> Check {
    let _ = (
        uplift_rate,
        thickness,
        event_id,
        w,
        h,
        belt_thickness_m,
        events,
    );
    todo!("belts_traced")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::tectonics::history::EventKind;

    const W: usize = 32;
    const H: usize = 16;

    /// Sea (-100 m) for x < 4, a 50 m coastal strip, then a 650 m plateau from
    /// `plateau_x`: a 600 m step between columns `plateau_x - 1` and `plateau_x`.
    fn cliff_field(plateau_x: usize) -> Vec<f32> {
        (0..W * H)
            .map(|i| match i % W {
                x if x < 4 => -100.0,
                x if x < plateau_x => 50.0,
                _ => 650.0,
            })
            .collect()
    }

    #[test]
    fn coast_step_fails_on_a_coastal_cliff_and_names_the_cell() {
        let check = coast_step(&cliff_field(5), W, H, 0.0);
        assert!(!check.passed, "{check:?}");
        assert!(
            check.detail.starts_with("max step 600 m at (4, 0)"),
            "{check:?}"
        );
    }

    #[test]
    fn coast_step_ignores_a_cliff_outside_the_coast_band() {
        let check = coast_step(&cliff_field(24), W, H, 0.0);
        assert!(check.passed, "{check:?}");
        assert!(check.detail.starts_with("max step 150 m"), "{check:?}");
    }

    /// 16 x 16 land at 100 m with a 3 x 3 below-sea patch at x, z in 5..8 coded
    /// `cause`, and an uncoded below-sea column on the west border.
    fn lake_field(cause: u8) -> (Vec<f32>, Vec<u8>) {
        let mut height = vec![100.0f32; 16 * 16];
        let mut low_cause = vec![0u8; 16 * 16];
        for z in 0..16 {
            height[z * 16] = -50.0;
        }
        for z in 5..8 {
            for x in 5..8 {
                height[z * 16 + x] = -50.0;
                low_cause[z * 16 + x] = cause;
            }
        }
        (height, low_cause)
    }

    #[test]
    fn enclosed_water_fails_on_an_unexplained_patch_and_names_it() {
        let (height, low_cause) = lake_field(0);
        let check = enclosed_water(&height, &low_cause, 16, 16, 0.0);
        assert!(!check.passed, "{check:?}");
        assert!(check.detail.contains("(6, 6) size 9"), "{check:?}");
    }

    #[test]
    fn enclosed_water_passes_a_rift_patch_and_ignores_border_water() {
        let (height, low_cause) = lake_field(3);
        let check = enclosed_water(&height, &low_cause, 16, 16, 0.0);
        assert!(check.passed, "{check:?}");
        assert!(check.detail.starts_with("1 enclosed patches"), "{check:?}");
        assert!(check.detail.contains("rift 1"), "{check:?}");
    }

    fn event(id: u8) -> Event {
        Event {
            id,
            kind: EventKind::Collision,
            plates: (0, 1),
            t_start_myr: 0.0,
            t_end_myr: 10.0,
            peak_rate_mm_yr: 30.0,
        }
    }

    /// A 4 x 10 belt at 500 m/Myr whose cells carry `id`, on a 16 x 16 field.
    fn belt_field(id: u8) -> (Vec<f32>, Vec<f32>, Vec<u8>) {
        let mut uplift = vec![0.0f32; 16 * 16];
        let mut event_id = vec![0u8; 16 * 16];
        for z in 2..12 {
            for x in 4..8 {
                uplift[z * 16 + x] = 500.0;
                event_id[z * 16 + x] = id;
            }
        }
        (uplift, vec![35_000.0; 16 * 16], event_id)
    }

    #[test]
    fn belts_trace_to_a_logged_event() {
        let (uplift, thickness, ids) = belt_field(7);
        let check = belts_traced(&uplift, &thickness, &ids, 16, 16, 40_000.0, &[event(7)]);
        assert!(check.passed, "{check:?}");
        assert!(check.detail.starts_with("1 belts"), "{check:?}");
    }

    #[test]
    fn belts_fail_on_a_missing_event_or_no_event() {
        let (uplift, thickness, ids) = belt_field(7);
        let check = belts_traced(&uplift, &thickness, &ids, 16, 16, 40_000.0, &[event(1)]);
        assert!(!check.passed, "missing event: {check:?}");
        let (uplift, thickness, ids) = belt_field(0);
        let check = belts_traced(&uplift, &thickness, &ids, 16, 16, 40_000.0, &[event(7)]);
        assert!(!check.passed, "no event: {check:?}");
        assert!(check.detail.contains("(5, 6)"), "{check:?}");
    }
}
