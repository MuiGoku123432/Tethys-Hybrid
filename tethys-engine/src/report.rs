//! The D-09 counted checks for generated continents and the D-22 event history,
//! re-derived on demand (D-21). Precursor of VWR-08: Phase 3 adds report.md,
//! images and river checks. Nothing is written into a continent directory beyond
//! what `generate` itself writes.

use std::cmp::Reverse;
use std::path::Path;

use serde::de::DeserializeOwned;

use crate::column::{ColumnSettings, column_from_height};
use crate::determinism::check_determinism;
use crate::grid::max_adjacent_step;
use crate::mapfile::{self, LayerData, MapFile};
use crate::params::Overrides;
use crate::pipeline::{EngineError, Request, Run, Stage, generate};
use crate::stages::relief::orogenic;
use crate::stages::tectonics::history::{Event, History};
use crate::stages::tectonics::{Tectonics, TectonicsParams, history_for};
use crate::stages::uplift::{Uplift, UpliftParams};

/// D-09 coastal-step limit per 400 m cell on `relief/height` within
/// [`COAST_BAND_CELLS`] of the coast. Set from the plan 11 seed survey
/// (2026-11-19, seeds 1-24 at k 0,0, default sizes) as
/// L = ceil(max(1.25 x S0 + 2 x `stages::crust::COAST_ROUGHNESS_MAX_M`,
/// 1.25 x S_cap) / 50) x 50 m, where S0 = 189 m and S_cap = 189 m are the survey
/// maxima at `crust.coast_roughness_m` 0 and 75 (the default roughness gives
/// 187 m). The reserve covers the full coast-roughness range.
///
/// Confirmed at 400 m at the 01.2 UAT (user decision, 2026-11-21). After the
/// 2026-11-20 tectonic compression the worst measured step is 227 m at default
/// size (seeds 1-24) and 261 m at 4096 blocks (seeds 1, 2, 3, 5, 8). A lower
/// limit needs the reserve above and the trench bound in `tests/continent.rs`
/// reworked first.
pub const COAST_STEP_LIMIT_M: f32 = 400.0;

/// Chebyshev distance from a coastline cell within which the coastal step is measured.
pub const COAST_BAND_CELLS: usize = 3;

/// A cell rising at least this fast (`uplift/uplift_rate`, m/Myr) is in a belt (D-09).
pub const BELT_RATE_M_PER_MYR: f32 = 200.0;

/// A cell whose crust is this much thicker than `tectonics.continental_thickness_m`
/// is in a belt (D-09), and high ground must stand on such crust (D-12).
pub const BELT_EXCESS_M: f32 = 5000.0;

/// Height from which a cell counts as high ground for criterion 5 (D-12).
pub const HIGH_GROUND_M: f32 = 1500.0;

/// Height of the range cells whose set a plate-speed change must move (criterion 5).
const RANGE_M: f32 = 1000.0;

/// Orogenic land older than this many Myr counts as an old belt in the slope
/// statistic; active belts are those at orogeny age 0.
pub const OLD_BELT_MYR: f32 = 300.0;

/// `tectonics/orogeny_type` code of a retro-arc fold-thrust belt.
const RETRO_ARC: u8 = 6;

/// Failing components named in a check's detail; the count is always given in full.
const NAMED_FAILURES: usize = 5;

/// Relief settings of criterion 5's zero-detail variant: noise, fold amplitude
/// and age smoothing all off, so height must equal crust elevation bit for bit.
const ZERO_DETAIL: [(&str, f32); 3] = [
    ("relief.noise_amplitude_m", 0.0),
    ("relief.fold_amplitude_m", 0.0),
    ("relief.smooth_width_old_m", 0.0),
];

/// The rule the zero-detail variant is judged by, as criterion 5's detail states it.
const ZERO_DETAIL_RULE: &str = "zero noise, zero fold amplitude and zero age smoothing give \
                                height equal to crust elevation bit for bit";

/// One counted check: its name, whether it passed and the counted value behind it.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub name: &'static str,
    pub passed: bool,
    pub detail: String,
}

/// The checks, the terrain statistics and the re-derived event history for one
/// continent.
#[derive(Debug, Clone)]
pub struct ContinentReport {
    pub k: (i32, i32),
    pub checks: Vec<Check>,
    pub stats: Statistics,
    pub events: Vec<Event>,
}

/// Mean slope (|gradient| by central differences, metres per metre) over a set
/// of land cells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeanSlope {
    pub mean: f64,
    pub cells: usize,
}

/// Terrain statistics recorded per continent; they are measured, not judged.
#[derive(Debug, Clone, PartialEq)]
pub struct Statistics {
    /// Tallest `relief/height` above sea level, in metres.
    pub peak_m: f32,
    /// Cell (x, z) of the tallest height (lowest row-major index on a tie).
    pub peak_cell: (usize, usize),
    /// Surface block y of the tallest height under the default column settings
    /// ([`ColumnSettings::default`]), through the engine's column rule.
    pub peak_y: i32,
    /// Cells of retro-arc fold-thrust belts.
    pub retro_arc_cells: usize,
    /// Area of retro-arc fold-thrust belts, in km².
    pub retro_arc_km2: f64,
    /// Mean slope of active orogenic land (orogeny age 0).
    pub young_slope: MeanSlope,
    /// Mean slope of orogenic land older than [`OLD_BELT_MYR`].
    pub old_slope: MeanSlope,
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
/// `{work_dir}/{seed}/kX_Z/` layout, reusing its cache), runs the counted checks on
/// it and re-derives its event history. Criterion-5 variants are generated under
/// `{work_dir}/criterion5-{seed}/` and removed afterwards. With
/// `determinism_orders` Some(n), the 3x3 grid is generated in n visit orders under
/// `{work_dir}/determinism-{seed}/` (removed when it passes, kept otherwise).
///
/// # Errors
///
/// `determinism_orders` of Some(0) or Some(1), any generate error, an unreadable
/// map file or a missing layer.
pub fn report(
    seed: u64,
    ks: &[(i32, i32)],
    overrides: &Overrides,
    work_dir: &Path,
    determinism_orders: Option<usize>,
) -> Result<Report, EngineError> {
    if determinism_orders.is_some_and(|n| n < 2) {
        return Err(EngineError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "the determinism check needs at least 2 visit orders",
        )));
    }
    // Only these integer-named directories below work_dir are ever removed (T-01-07).
    let variant_dir = work_dir.join(format!("criterion5-{seed}"));
    let continents = ks
        .iter()
        .map(|&k| continent_report(seed, k, overrides, work_dir, &variant_dir, &ZERO_DETAIL))
        .collect::<Result<Vec<_>, _>>()?;
    if variant_dir.exists() {
        std::fs::remove_dir_all(&variant_dir)?;
    }
    let determinism = match determinism_orders {
        Some(orders) => Some(determinism(seed, overrides, work_dir, orders)?),
        None => None,
    };
    Ok(Report {
        seed,
        continents,
        determinism,
    })
}

fn continent_report(
    seed: u64,
    k: (i32, i32),
    overrides: &Overrides,
    work_dir: &Path,
    variant_dir: &Path,
    zero_detail: &[(&str, f32)],
) -> Result<ContinentReport, EngineError> {
    let run = generate(&Request {
        seed,
        k,
        overrides,
        out_dir: work_dir,
        through: None,
        no_cache: false,
    })?;
    let base = Rasters::load(&run)?;
    // The same canonical bytes generate hashed and the stage ran on (D-22).
    let tectonics_json = Tectonics.resolve_params(overrides.section("tectonics"))?;
    let tectonics: TectonicsParams = parse_params(&tectonics_json, "tectonics")?;
    let History {
        events,
        reused_episodes,
        ..
    } = history_for(&run.continent, &tectonics_json)?;
    let belt_thickness_m = tectonics.continental_thickness_m + BELT_EXCESS_M;
    let (w, h, sea) = (base.w, base.h, base.sea);
    let mut traced = belts_traced(
        &base.uplift_rate,
        &base.thickness,
        &base.event_id,
        w,
        h,
        belt_thickness_m,
        &events,
    );
    mark_saturation(&mut traced, reused_episodes);
    let checks = vec![
        coast_step(&base.height, w, h, sea),
        enclosed_water(&base.height, &base.low_cause, w, h, sea),
        traced,
        criterion5(
            seed,
            k,
            overrides,
            variant_dir,
            zero_detail,
            &base,
            &events,
            &tectonics,
        )?,
    ];
    let stats = statistics(
        &base.height,
        &base.orogeny_type,
        &base.orogeny_age,
        w,
        h,
        sea,
        base.metres_per_cell,
    );
    Ok(ContinentReport {
        k,
        checks,
        stats,
        events,
    })
}

fn parse_params<T: DeserializeOwned>(json: &[u8], stage: &'static str) -> Result<T, EngineError> {
    serde_json::from_slice(json).map_err(|e| EngineError::Stage {
        stage,
        message: format!("bad resolved parameters: {e}"),
    })
}

/// The layers the checks read, for one generated continent.
struct Rasters {
    w: usize,
    h: usize,
    sea: f32,
    height: Vec<f32>,
    elevation: Vec<f32>,
    low_cause: Vec<u8>,
    uplift_rate: Vec<f32>,
    thickness: Vec<f32>,
    event_id: Vec<u8>,
    orogeny_type: Vec<u8>,
    orogeny_age: Vec<f32>,
    metres_per_cell: f64,
}

impl Rasters {
    fn load(run: &Run) -> Result<Rasters, EngineError> {
        let (w, h) = (
            run.continent.width_cells as usize,
            run.continent.height_cells as usize,
        );
        let cells = w * h;
        let mut tectonics = stage_file(run, "tectonics")?;
        let mut crust = stage_file(run, "crust")?;
        let mut uplift = stage_file(run, "uplift")?;
        let mut relief = stage_file(run, "relief")?;
        Ok(Rasters {
            w,
            h,
            sea: run.continent.sea_level_m,
            height: take_f32(&mut relief, "relief", "height", cells)?,
            elevation: take_f32(&mut crust, "crust", "elevation", cells)?,
            low_cause: take_u8(&mut crust, "crust", "low_cause", cells)?,
            uplift_rate: take_f32(&mut uplift, "uplift", "uplift_rate", cells)?,
            thickness: take_f32(&mut tectonics, "tectonics", "thickness", cells)?,
            event_id: take_u8(&mut tectonics, "tectonics", "event_id", cells)?,
            orogeny_type: take_u8(&mut tectonics, "tectonics", "orogeny_type", cells)?,
            orogeny_age: take_f32(&mut tectonics, "tectonics", "orogeny_age", cells)?,
            metres_per_cell: run.continent.metres_per_cell,
        })
    }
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

/// Moves layer `name` out of `file`, checking it has `cells` values.
fn take(
    file: &mut MapFile,
    stage: &'static str,
    name: &str,
    cells: usize,
) -> Result<LayerData, EngineError> {
    let Some(at) = file.layers.iter().position(|l| l.name == name) else {
        return Err(EngineError::Stage {
            stage,
            message: format!("map file lacks layer {name}"),
        });
    };
    let data = file.layers.swap_remove(at).data;
    let len = match &data {
        LayerData::F32(v) => v.len(),
        LayerData::U8(v) => v.len(),
    };
    if len != cells {
        return Err(EngineError::Stage {
            stage,
            message: format!("layer {name} has {len} cells, expected {cells}"),
        });
    }
    Ok(data)
}

fn take_f32(
    file: &mut MapFile,
    stage: &'static str,
    name: &str,
    cells: usize,
) -> Result<Vec<f32>, EngineError> {
    match take(file, stage, name, cells)? {
        LayerData::F32(v) => Ok(v),
        LayerData::U8(_) => Err(EngineError::Stage {
            stage,
            message: format!("layer {name} is not f32"),
        }),
    }
}

fn take_u8(
    file: &mut MapFile,
    stage: &'static str,
    name: &str,
    cells: usize,
) -> Result<Vec<u8>, EngineError> {
    match take(file, stage, name, cells)? {
        LayerData::U8(v) => Ok(v),
        LayerData::F32(_) => Err(EngineError::Stage {
            stage,
            message: format!("layer {name} is not u8"),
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

/// A 4-connected set of cells and whether it touches the domain edge.
struct Component {
    cells: Vec<usize>,
    touches_edge: bool,
}

impl Component {
    /// Mean cell position, rounded down.
    fn centroid(&self, w: usize) -> (usize, usize) {
        let n = self.cells.len().max(1);
        let x: usize = self.cells.iter().map(|&i| i % w).sum();
        let z: usize = self.cells.iter().map(|&i| i / w).sum();
        (x / n, z / n)
    }

    /// How many cells carry each code.
    fn histogram(&self, codes: &[u8]) -> [usize; 256] {
        let mut counts = [0usize; 256];
        for &i in &self.cells {
            counts[usize::from(codes[i])] += 1;
        }
        counts
    }
}

/// 4-connected components of the cells where `inside` holds, in row-major order of
/// their first cell, found by an iterative flood with an explicit stack.
// note: stages/crust.rs (explain_enclosed_water) floods below-sea patches the same
// way; two uses, so the copies stay separate.
fn components(inside: &[bool], w: usize, h: usize) -> Vec<Component> {
    let mut seen = vec![false; inside.len()];
    let mut stack = Vec::new();
    let mut out = Vec::new();
    for start in 0..inside.len() {
        if seen[start] || !inside[start] {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let mut component = Component {
            cells: Vec::new(),
            touches_edge: false,
        };
        while let Some(i) = stack.pop() {
            component.cells.push(i);
            let (x, z) = (i % w, i / w);
            component.touches_edge |= x == 0 || z == 0 || x + 1 == w || z + 1 == h;
            let neighbours = [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (z > 0).then(|| i - w),
                (z + 1 < h).then(|| i + w),
            ];
            for j in neighbours.into_iter().flatten() {
                if !seen[j] && inside[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        out.push(component);
    }
    out
}

/// The most common code among `counts`, the smaller code on a tie.
fn majority(counts: &[usize; 256]) -> u8 {
    (0..=u8::MAX)
        .max_by_key(|&c| (counts[usize::from(c)], Reverse(c)))
        .unwrap_or(0)
}

/// D-09 enclosed water: every below-sea patch that does not touch the domain edge
/// has at least half its cells tagged with a `crust/low_cause`.
fn enclosed_water(height: &[f32], low_cause: &[u8], w: usize, h: usize, sea: f32) -> Check {
    let below: Vec<bool> = height.iter().map(|&v| v < sea).collect();
    let patches: Vec<Component> = components(&below, w, h)
        .into_iter()
        .filter(|c| !c.touches_edge)
        .collect();
    let mut by_cause = [0usize; 256];
    let mut failures = Vec::new();
    for patch in &patches {
        let mut counts = patch.histogram(low_cause);
        let untagged = std::mem::take(&mut counts[0]);
        if 2 * untagged > patch.cells.len() {
            failures.push(patch);
        } else {
            by_cause[usize::from(majority(&counts))] += 1;
        }
    }
    let mut detail = format!(
        "{} enclosed patches (rift {}, foreland {}, thin crust {}), {} unexplained",
        patches.len(),
        by_cause[3],
        by_cause[2],
        by_cause[1],
        failures.len()
    );
    for patch in failures.iter().take(NAMED_FAILURES) {
        let (x, z) = patch.centroid(w);
        detail.push_str(&format!("; patch at ({x}, {z}) size {}", patch.cells.len()));
    }
    Check {
        name: "enclosed_water",
        passed: failures.is_empty(),
        detail,
    }
}

/// Cells in a belt: rising at least [`BELT_RATE_M_PER_MYR`] or on crust at least
/// `belt_thickness_m` thick.
fn belt_mask(uplift_rate: &[f32], thickness: &[f32], belt_thickness_m: f32) -> Vec<bool> {
    uplift_rate
        .iter()
        .zip(thickness)
        .map(|(&u, &t)| u >= BELT_RATE_M_PER_MYR || t >= belt_thickness_m)
        .collect()
}

fn logged(id: u8, events: &[Event]) -> bool {
    id != 0 && events.iter().any(|e| e.id == id)
}

/// D-09 belts traced to events: every belt (4-connected component of
/// [`belt_mask`]) has a non-zero majority `tectonics/event_id`, and every non-zero
/// id on it is in the event table.
fn belts_traced(
    uplift_rate: &[f32],
    thickness: &[f32],
    event_id: &[u8],
    w: usize,
    h: usize,
    belt_thickness_m: f32,
    events: &[Event],
) -> Check {
    let belts = components(&belt_mask(uplift_rate, thickness, belt_thickness_m), w, h);
    let cells: usize = belts.iter().map(|b| b.cells.len()).sum();
    let mut failures = Vec::new();
    for belt in &belts {
        let counts = belt.histogram(event_id);
        let main = majority(&counts);
        let missing: Vec<String> = (1..=u8::MAX)
            .filter(|&id| counts[usize::from(id)] > 0 && !logged(id, events))
            .map(|id| id.to_string())
            .collect();
        let why = match (main, missing.is_empty()) {
            (0, _) => "majority event id 0".to_owned(),
            (_, false) => format!("events {} not in the table", missing.join(", ")),
            _ => continue,
        };
        failures.push((belt, why));
    }
    let mut detail = format!(
        "{} belts ({cells} cells), {} untraced",
        belts.len(),
        failures.len()
    );
    for (belt, why) in failures.iter().take(NAMED_FAILURES) {
        let (x, z) = belt.centroid(w);
        detail.push_str(&format!(
            "; belt at ({x}, {z}) size {}: {why}",
            belt.cells.len()
        ));
    }
    Check {
        name: "belts_traced",
        passed: failures.is_empty(),
        detail,
    }
}

/// Fails `check` (belts_traced) when `reused` episodes found the event log full
/// and reused an id, since an id could then name the wrong episode (REVIEW WR-02).
fn mark_saturation(check: &mut Check, reused: u32) {
    if reused > 0 {
        check.passed = false;
        check.detail.push_str(&format!(
            "; event log saturated: {reused} episodes reused an id"
        ));
    }
}

/// Cells where two masks disagree.
fn moved(a: &[bool], b: &[bool]) -> usize {
    a.iter().zip(b).filter(|(x, y)| x != y).count()
}

/// Criterion 5 as restated in D-12 and for fold relief: with zero noise, zero
/// fold amplitude and zero age smoothing (the `zero_detail` relief settings)
/// `relief/height` equals `crust/elevation` bit for bit; high ground stands on
/// thickened crust with a logged event, judged on the full height (fold crests
/// included); a plate-speed change moves the range cells and a fold-wavelength
/// change moves the belts' fast-uplift cells (`uplift_rate` >=
/// [`BELT_RATE_M_PER_MYR`]); user gap decision 2026-11-19, 01.2-SURVEY option 3.
/// Variants are generated into `variant_dir`.
#[expect(
    clippy::too_many_arguments,
    reason = "the continent's identity, where variants go, the zero-detail settings and the \
              base continent's rasters, events and parameters are independent"
)]
fn criterion5(
    seed: u64,
    k: (i32, i32),
    overrides: &Overrides,
    variant_dir: &Path,
    zero_detail: &[(&str, f32)],
    base: &Rasters,
    events: &[Event],
    tectonics: &TectonicsParams,
) -> Result<Check, EngineError> {
    let variant = |fields: &[(&str, f32)]| -> Result<Rasters, EngineError> {
        let mut changed = overrides.clone();
        for &(field, value) in fields {
            changed.set(field, &value.to_string())?;
        }
        let run = generate(&Request {
            seed,
            k,
            overrides: &changed,
            out_dir: variant_dir,
            through: None,
            no_cache: false,
        })?;
        Rasters::load(&run)
    };
    let belt_thickness_m = tectonics.continental_thickness_m + BELT_EXCESS_M;

    // No detail terms: noise, fold relief and age smoothing all off.
    let flat = variant(zero_detail)?;
    let noisy = flat
        .height
        .iter()
        .zip(&flat.elevation)
        .filter(|(a, b)| a.to_bits() != b.to_bits())
        .count();

    let high: Vec<usize> = (0..base.height.len())
        .filter(|&i| base.height[i] >= HIGH_GROUND_M)
        .collect();
    let stray: Vec<usize> = high
        .iter()
        .copied()
        .filter(|&i| !(base.thickness[i] >= belt_thickness_m && logged(base.event_id[i], events)))
        .collect();
    let stray_at = stray
        .first()
        .map(|&i| format!(", first at ({}, {})", i % base.w, i / base.w))
        .unwrap_or_default();

    let speed = tectonics.speed_max_mm_yr * 2.0 / 3.0;
    let slow = variant(&[("tectonics.speed_max_mm_yr", speed)])?;
    let ranges = |r: &Rasters| -> Vec<bool> { r.height.iter().map(|&v| v >= RANGE_M).collect() };
    let ranges_moved = moved(&ranges(base), &ranges(&slow));

    let uplift_json = Uplift.resolve_params(overrides.section("uplift"))?;
    let uplift: UpliftParams = parse_params(&uplift_json, "uplift")?;
    let wavelength = if uplift.fold_wavelength_m == 7000.0 {
        5000.0
    } else {
        7000.0
    };
    let folded = variant(&[("uplift.fold_wavelength_m", wavelength)])?;
    let fast = |r: &Rasters| -> Vec<bool> {
        r.uplift_rate
            .iter()
            .map(|&u| u >= BELT_RATE_M_PER_MYR)
            .collect()
    };
    let fast_moved = moved(&fast(base), &fast(&folded));

    Ok(Check {
        name: "criterion5",
        passed: noisy == 0 && stray.is_empty() && ranges_moved > 0 && fast_moved > 0,
        detail: format!(
            "{ZERO_DETAIL_RULE}: {noisy} cells differ; high ground: {} cells >= \
             {HIGH_GROUND_M:.0} m, {} not on thickened crust with a logged event{stray_at}; \
             speed_max_mm_yr {} -> {speed}: {ranges_moved} cells >= {RANGE_M:.0} m change; \
             fold_wavelength_m {} -> {wavelength}: {fast_moved} cells >= \
             {BELT_RATE_M_PER_MYR:.0} m/Myr change",
            high.len(),
            stray.len(),
            tectonics.speed_max_mm_yr,
            uplift.fold_wavelength_m,
        ),
    })
}

/// The terrain statistics of one continent: the tallest peak and its block y,
/// the area of retro-arc fold-thrust belts and the mean slope of active versus
/// old orogenic land. A slope is taken on land cells away from the map edge
/// whose four neighbours are land too.
fn statistics(
    height: &[f32],
    orogeny_type: &[u8],
    orogeny_age: &[f32],
    w: usize,
    h: usize,
    sea: f32,
    metres_per_cell: f64,
) -> Statistics {
    let mut top = 0;
    for (i, &v) in height.iter().enumerate() {
        if v > height[top] {
            top = i;
        }
    }
    let peak_m = height[top] - sea;
    let peak_y = column_from_height(f64::from(peak_m), &ColumnSettings::default()).surface_y;

    let retro_arc_cells = orogeny_type.iter().filter(|&&c| c == RETRO_ARC).count();
    let retro_arc_km2 = retro_arc_cells as f64 * metres_per_cell * metres_per_cell / 1e6;

    let (mut young, mut old) = ((0.0, 0), (0.0, 0));
    for z in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let i = z * w + x;
            if !orogenic(orogeny_type[i]) {
                continue;
            }
            let into = if orogeny_age[i] == 0.0 {
                &mut young
            } else if orogeny_age[i] > OLD_BELT_MYR {
                &mut old
            } else {
                continue;
            };
            if [i, i - 1, i + 1, i - w, i + w]
                .iter()
                .any(|&j| height[j] <= sea)
            {
                continue;
            }
            let dx = f64::from(height[i + 1] - height[i - 1]) / (2.0 * metres_per_cell);
            let dz = f64::from(height[i + w] - height[i - w]) / (2.0 * metres_per_cell);
            into.0 += libm::sqrt(dx * dx + dz * dz);
            into.1 += 1;
        }
    }
    let mean = |(sum, cells): (f64, usize)| MeanSlope {
        mean: if cells == 0 { 0.0 } else { sum / cells as f64 },
        cells,
    };
    Statistics {
        peak_m,
        peak_cell: (top % w, top / w),
        peak_y,
        retro_arc_cells,
        retro_arc_km2,
        young_slope: mean(young),
        old_slope: mean(old),
    }
}

/// The 3x3 byte-identical determinism check (ENG-05) in `orders` visit orders,
/// in process, under `{work_dir}/determinism-{seed}/`, removed when it passes.
fn determinism(
    seed: u64,
    overrides: &Overrides,
    work_dir: &Path,
    orders: usize,
) -> Result<Check, EngineError> {
    let dir = work_dir.join(format!("determinism-{seed}"));
    let result = check_determinism(seed, overrides, &dir, orders, &[])?;
    let passed = result.trees_compared >= 1 && result.differences.is_empty();
    let mut detail = format!(
        "trees compared {}, files per tree {}, differences {}",
        result.trees_compared,
        result.files_per_tree,
        result.differences.len()
    );
    for d in result.differences.iter().take(NAMED_FAILURES) {
        detail.push_str(&format!("; {} {} ({})", d.tree, d.path, d.kind));
    }
    if passed {
        std::fs::remove_dir_all(&dir)?;
    } else {
        detail.push_str(&format!("; trees kept in {}", dir.display()));
    }
    Ok(Check {
        name: "determinism",
        passed,
        detail,
    })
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
    fn a_coastal_cliff_fails_and_is_named() {
        let check = coast_step(&cliff_field(5), W, H, 0.0);
        assert!(!check.passed, "{check:?}");
        assert!(
            check.detail.starts_with("max step 600 m at (4, 0)"),
            "{check:?}"
        );
    }

    #[test]
    fn a_cliff_outside_the_coast_band_passes() {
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
    fn an_unexplained_lake_fails_and_is_named() {
        let (height, low_cause) = lake_field(0);
        let check = enclosed_water(&height, &low_cause, 16, 16, 0.0);
        assert!(!check.passed, "{check:?}");
        assert!(check.detail.contains("(6, 6) size 9"), "{check:?}");
    }

    #[test]
    fn a_rift_lake_passes_and_border_water_is_ignored() {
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

    #[test]
    fn a_saturated_event_log_fails_belts_traced() {
        let (uplift, thickness, ids) = belt_field(7);
        let traced = belts_traced(&uplift, &thickness, &ids, 16, 16, 40_000.0, &[event(7)]);
        assert!(traced.passed, "{traced:?}");

        let mut unsaturated = traced.clone();
        mark_saturation(&mut unsaturated, 0);
        assert_eq!(unsaturated, traced);

        let mut saturated = traced;
        mark_saturation(&mut saturated, 3);
        assert!(!saturated.passed, "{saturated:?}");
        assert!(
            saturated
                .detail
                .contains("event log saturated: 3 episodes reused an id"),
            "{saturated:?}"
        );
    }

    /// A fresh directory under the system temp dir for one test.
    fn work_dir(test: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tethys-report-{}-{test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Criterion 5 judges its zero-detail variant bit for bit: a variant that
    /// leaves fold amplitude on fails it, so the rule cannot be restated
    /// silently; the variant with noise, fold amplitude and age smoothing all
    /// zero passes that part. Seed 1 at 8192 blocks has collision belts with folds.
    #[test]
    #[cfg_attr(debug_assertions, ignore = "two report runs run in release")]
    fn criterion5_fails_when_the_zero_detail_variant_keeps_fold_amplitude() {
        let overrides = Overrides::from_json_bytes(
            br#"{"world":{"size_min_blocks":8192,"size_max_blocks":8192,"metres_per_block":25,"blocks_per_cell":16}}"#,
        )
        .expect("valid override document");
        let dir = work_dir("criterion5-folds");
        let variant_dir = dir.join("criterion5-1");
        let keeps_folds: Vec<(&str, f32)> = ZERO_DETAIL
            .iter()
            .copied()
            .filter(|&(field, _)| field != "relief.fold_amplitude_m")
            .collect();
        assert_eq!(keeps_folds.len(), ZERO_DETAIL.len() - 1);
        let criterion5_of = |zero_detail: &[(&str, f32)]| -> Check {
            continent_report(1, (0, 0), &overrides, &dir, &variant_dir, zero_detail)
                .expect("report runs")
                .checks
                .into_iter()
                .find(|c| c.name == "criterion5")
                .expect("a criterion5 check")
        };
        let exact = format!("{ZERO_DETAIL_RULE}: 0 cells differ");

        let folded = criterion5_of(&keeps_folds);
        assert!(!folded.passed, "{folded:?}");
        assert!(folded.detail.starts_with(ZERO_DETAIL_RULE), "{folded:?}");
        assert!(!folded.detail.starts_with(&exact), "{folded:?}");

        let restated = criterion5_of(&ZERO_DETAIL);
        assert!(restated.passed, "{restated:?}");
        assert!(restated.detail.starts_with(&exact), "{restated:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The tallest peak is the highest height above sea level, converted to a
    /// block y through the column rule, and the slope means split active from
    /// old orogenic land.
    #[test]
    fn statistics_take_the_tallest_cell_through_the_column_rule() {
        // 8 x 8, sea at 10 m: land everywhere, a 4510 m peak at (5, 2), a 1-cell
        // retro-arc belt and active and old orogenic land on two rows.
        let (w, h, sea) = (8, 8, 10.0_f32);
        let mut height = vec![110.0_f32; w * h];
        height[2 * w + 5] = 4510.0;
        let mut orogeny = vec![0_u8; w * h];
        let mut age = vec![0.0_f32; w * h];
        for x in 1..w - 1 {
            orogeny[4 * w + x] = 1;
            orogeny[5 * w + x] = 2;
            age[5 * w + x] = 400.0;
        }
        orogeny[6 * w + 3] = 6;
        let stats = statistics(&height, &orogeny, &age, w, h, sea, 400.0);
        let column =
            crate::column::column_from_height(4500.0, &crate::column::ColumnSettings::default());
        assert_eq!(stats.peak_m, 4500.0);
        assert_eq!(stats.peak_cell, (5, 2));
        assert_eq!(stats.peak_y, column.surface_y);
        assert_eq!(stats.retro_arc_cells, 1);
        assert!((stats.retro_arc_km2 - 0.16).abs() < 1e-9, "{stats:?}");
        // Flat rows: zero slope over the cells away from the edge.
        assert_eq!(stats.young_slope.cells + stats.old_slope.cells, 13);
        assert_eq!(stats.old_slope.mean, 0.0);
    }
}
