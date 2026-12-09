//! The D-09 counted checks for generated continents and the D-22 event history,
//! re-derived on demand (D-21). Precursor of VWR-08: Phase 3 adds report.md,
//! images and river checks. Nothing is written into a continent directory beyond
//! what `generate` itself writes.

pub mod blocks;
pub mod body;
pub mod breathe;
pub mod cut_options;
pub mod interiors;
pub mod islands;
pub mod passes;
pub mod rifts;
pub mod uplift;
pub mod world;

use std::cmp::Reverse;
use std::path::Path;

use serde::de::DeserializeOwned;

use crate::column::{ColumnSettings, column_from_height};
use crate::determinism::check_determinism;
use crate::grid::max_adjacent_step;
use crate::mapfile::{self, LayerData, MapFile};
use crate::params::Overrides;
use crate::pipeline::{EngineError, Request, Run, Stage, generate};
use crate::stages::crust::{Crust, CrustParams, FORELAND_MIN_M, FlexureInputs, flexure_of};
use crate::stages::relief::{
    Relief, ReliefParams, SmoothingInputs, fold_metres, orogenic, smoothed_surface,
};
use crate::stages::tectonics::history::{
    CONTINENTAL, CONVERGENT, Event, History, OCEANIC, REGIME_EXTENDING, REGIME_NEUTRAL,
    REGIME_SHORTENING, UPSAMPLE_REACH_CELLS, WorldHistory,
};
use crate::stages::tectonics::rules::{distance_transform, feature_transform};
use crate::stages::tectonics::{Tectonics, TectonicsParams, history_for, wedge_band_m_for};
use crate::stages::uplift::{Uplift, UpliftParams};
use crate::torus;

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

/// `tectonics/orogeny_type` code of a rift (back-arc extension stamps it too).
const RIFT: u8 = 3;

/// Young orogenic land below this height above sea level is foothill in the
/// slope classes (U16).
pub const FOOTHILL_MAX_M: f32 = 1000.0;

/// Young orogenic land at or above [`FOOTHILL_MAX_M`] is crest where it stands
/// within [`CREST_DROP_M`] of the highest height within this Euclidean radius,
/// and flank otherwise.
pub const CREST_RADIUS_M: f64 = 2000.0;

/// See [`CREST_RADIUS_M`].
pub const CREST_DROP_M: f32 = 150.0;

/// Heights above sea level at which young belt width is measured.
pub const BELT_WIDTH_LEVELS_M: [f32; 2] = [1000.0, 2000.0];

/// A wedge cell counts toward a margin segment's realised width when its crust
/// is at least this much thicker than `tectonics.continental_thickness_m`.
pub const WEDGE_EXCESS_M: f64 = 1000.0;

/// `tectonics/orogeny_type` code of a collision orogen.
const COLLISION: u8 = 1;

/// Collision crust younger than this many Myr counts toward the fold-band
/// statistic (R20): young belts whose folds still carry most of their height.
pub const FOLD_BAND_MAX_AGE_MYR: f32 = 50.0;

/// Shortest run of fold-band cells a transect must cross for its crests to
/// count: room for two crests at the upper end of the 10-14 km target with
/// their tapered ends (as `tests/uplift_relief.rs` counts them).
pub const FOLD_BAND_RUN_M: f64 = 32_000.0;

/// A fold crest is the highest point of its profile within this distance
/// either way, so a flat crest top counts once.
pub const FOLD_CREST_REACH_M: f64 = 3200.0;

/// A fold crest stands at least this share of `relief.fold_amplitude_m`
/// above the profile's zero.
pub const FOLD_CREST_FLOOR_FRAC: f32 = 0.05;

/// Transects reach at most this many cells either way from their start.
const TRANSECT_STEPS: i64 = 100;

/// Every this many cells (row-major) a fold-band cell starts a transect.
pub const FOLD_BAND_STRIDE: usize = 5;

/// Accumulated upper-plate shortening (`tectonics/shortening_km`) from which
/// a wedge interior counts as sustained shortening (R22, AE11).
pub const SUSTAINED_SHORTENING_KM: f32 = 300.0;

/// Wedge interiors are the inner part of an active wedge: wedge position
/// above 0 and at most this (KTD20's flat ceiling covers the inner half).
pub const INTERIOR_WEDGE_MAX: f32 = 0.5;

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
    /// `tectonics/orogeny_type` at the tallest peak.
    pub peak_orogeny: u8,
    /// Slopes of young orogenic land by class (U16).
    pub slope_classes: SlopeClasses,
    /// Width of young orogenic land above each of [`BELT_WIDTH_LEVELS_M`].
    pub belt_widths: Vec<BandWidth>,
    /// Upper-plate regime share of the active trench (U16, KTD11).
    pub regimes: RegimeShare,
    /// Back-arc basins: continental rift cells behind an extending margin.
    pub back_arc: Area,
    /// Foreland moats: continental cells whose flexural correction is below
    /// `-crust::FORELAND_MIN_M`.
    pub foreland: Area,
    /// Width of the foreland moats.
    pub foreland_width: BandWidth,
    /// Realised wedge width against accumulated shortening (R15).
    pub wedges: WedgeShortening,
    /// Fold crests in collision fold bands (R20).
    pub fold_band: FoldBand,
    /// Age-smoothing jump at orogen / non-orogen boundaries (R21).
    pub boundary_jump: BoundaryJump,
    /// Sustained-shortening wedge interiors (R22).
    pub interiors: Interiors,
}

/// Nearest-rank percentiles of a set of values (index `(n - 1) x q`, rounded
/// down); all zero when the set is empty.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spread {
    pub count: usize,
    pub p10: f64,
    pub p50: f64,
    pub p90: f64,
    pub p99: f64,
    pub max: f64,
}

/// Fold crests in the outer fold band of young collision belts (R20): see
/// `fold_band` for the filter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoldBand {
    /// Transects that crossed at least [`FOLD_BAND_RUN_M`] of band.
    pub transects: usize,
    /// Distance between neighbouring crests on a transect, in metres.
    pub spacing_m: Spread,
    /// Crest height above the mean of the troughs either side, in metres.
    pub relief_m: Spread,
}

/// Age-smoothing correction jump where orogenic land meets land without an
/// orogeny (R21): see `boundary_jump`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundaryJump {
    /// |jump in the smoothed surface| - |jump in crust elevation|, metres,
    /// over the boundary pairs.
    pub added_m: Spread,
}

/// Crust and surface of sustained-shortening wedge interiors (R22, AE11):
/// see `interiors`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interiors {
    /// Crust thickness, in metres.
    pub thickness_m: Spread,
    /// `relief/height` above sea level, in metres.
    pub surface_m: Spread,
}

/// Slope of one class of cells: the median gradient as a physical angle and as
/// the angle the player sees in blocks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlopeClass {
    pub cells: usize,
    /// Median physical slope in degrees (gradient by central differences).
    pub median_deg: f64,
    /// The same slope in blocks: atan(tan(physical) x exaggeration).
    pub median_block_deg: f64,
}

/// Slopes of young orogenic land (orogenic code with orogeny or deformation age
/// 0), split into foothill, flank and crest ([`FOOTHILL_MAX_M`],
/// [`CREST_RADIUS_M`], [`CREST_DROP_M`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlopeClasses {
    pub foothill: SlopeClass,
    pub flank: SlopeClass,
    pub crest: SlopeClass,
    /// Vertical exaggeration in blocks: metres per block horizontally over
    /// metres per block vertically.
    pub exaggeration: f64,
}

/// Width of a set of cells, from the exact Euclidean distance to the nearest
/// cell outside it: at each medial cell (one whose distance is at least that of
/// its 8 neighbours) the width is twice its distance less one cell, exact for
/// a band an odd number of cells wide and one cell short for an even one. The
/// median is over the cells of the set, each taking the width at its nearest
/// medial cell (Euclidean), so it is the width of the band a typical cell
/// lies in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandWidth {
    /// Cells in the set.
    pub cells: usize,
    /// Medial cells the width is taken at.
    pub medial_cells: usize,
    /// Median over the set's cells of the width at the nearest medial cell,
    /// in metres.
    pub median_m: f64,
    /// Widest width, in metres.
    pub max_m: f64,
    /// Medial cell (x, z) of the widest width (lowest row-major index on a
    /// tie; (0, 0) when the set is empty).
    pub widest_cell: (usize, usize),
}

/// Active trench cells of the coarse plate history by upper-plate regime: a
/// count of 4 km cells, a proxy for margin length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegimeShare {
    /// Shortening, neutral, extending.
    pub cells: [usize; 3],
    /// Side of one history cell, in metres.
    pub cell_m: f64,
}

/// Area of a set of cells and the part of it below sea level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub cells: usize,
    pub km2: f64,
    pub below_sea_km2: f64,
}

/// Active shortening trench cells of the coarse history with continental crust
/// of another plate in the wedge reach, split at the median of the mean
/// accumulated shortening over that crust: the mean realised wedge width
/// (farthest cell inside an active wedge with crust [`WEDGE_EXCESS_M`] above
/// normal, behind the wedge's arc-side edge, Euclidean) below and above it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WedgeShortening {
    pub segments: usize,
    /// Segments with a realised width above zero.
    pub with_wedge: usize,
    pub median_shortening_km: f64,
    pub low_width_km: f64,
    pub high_width_km: f64,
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
    let history = history_for(&run.continent, &tectonics_json)?;
    let reused_episodes = history.reused_episodes;
    let events = history.events.clone();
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
        build_top(&base.height, w, sea, &ColumnSettings::default()),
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
    let crust_json = Crust.resolve_params(overrides.section("crust"))?;
    let crust: CrustParams = parse_params(&crust_json, "crust")?;
    let side_m = w as f64 * base.metres_per_cell;
    let (inner_m, cap_m) = wedge_band_m_for(side_m, &tectonics);
    let margins = MarginGrid::of(&history);
    let wedge_reach = WedgeReach {
        inner_m,
        cap_m,
        base_m: f64::from(tectonics.continental_thickness_m),
    };
    let relief: ReliefParams = parse_params(
        &Relief.resolve_params(overrides.section("relief"))?,
        "relief",
    )?;
    let uplift: UpliftParams = parse_params(
        &Uplift.resolve_params(overrides.section("uplift"))?,
        "uplift",
    )?;
    let stats = statistics(
        &base,
        &crust,
        &margins,
        &wedge_reach,
        &relief,
        uplift.collision_fold_core,
        &InteriorReach {
            base_m: tectonics.continental_thickness_m,
            margin_m: f64::from(tectonics.margin_taper_m)
                + UPSAMPLE_REACH_CELLS * f64::from(tectonics.coarse_cell_m),
        },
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
    event_id: Vec<u16>,
    orogeny_type: Vec<u8>,
    orogeny_age: Vec<f32>,
    crust_type: Vec<u8>,
    crust_age: Vec<f32>,
    deform_age: Vec<f32>,
    regime: Vec<u8>,
    wedge_position: Vec<f32>,
    shortening_km: Vec<f32>,
    fold_dir: Vec<f32>,
    belt_pos: Vec<f32>,
    fold_relief: Vec<f32>,
    metres_per_cell: f64,
    blocks_per_cell: i64,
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
            event_id: take_event_ids(&mut tectonics, cells)?,
            orogeny_type: take_u8(&mut tectonics, "tectonics", "orogeny_type", cells)?,
            orogeny_age: take_f32(&mut tectonics, "tectonics", "orogeny_age", cells)?,
            crust_type: take_u8(&mut tectonics, "tectonics", "crust_type", cells)?,
            crust_age: take_f32(&mut tectonics, "tectonics", "crust_age", cells)?,
            deform_age: take_f32(&mut tectonics, "tectonics", "deform_age", cells)?,
            regime: take_u8(&mut tectonics, "tectonics", "upper_plate_regime", cells)?,
            wedge_position: take_f32(&mut tectonics, "tectonics", "wedge_position", cells)?,
            shortening_km: take_f32(&mut tectonics, "tectonics", "shortening_km", cells)?,
            fold_dir: take_f32(&mut tectonics, "tectonics", "fold_dir", cells)?,
            belt_pos: take_f32(&mut tectonics, "tectonics", "belt_pos", cells)?,
            fold_relief: take_f32(&mut uplift, "uplift", "fold_relief", cells)?,
            metres_per_cell: run.continent.metres_per_cell,
            blocks_per_cell: run.continent.blocks_per_cell,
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
        LayerData::U16(v) => v.len(),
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
        LayerData::U8(_) | LayerData::U16(_) => Err(EngineError::Stage {
            stage,
            message: format!("layer {name} is not f32"),
        }),
    }
}

/// The `tectonics/event_id` layer widened to u16: u8 in a per-tile file, u16
/// in a world file.
fn take_event_ids(file: &mut MapFile, cells: usize) -> Result<Vec<u16>, EngineError> {
    match take(file, "tectonics", "event_id", cells)? {
        LayerData::U8(v) => Ok(v.into_iter().map(u16::from).collect()),
        LayerData::U16(v) => Ok(v),
        LayerData::F32(_) => Err(EngineError::Stage {
            stage: "tectonics",
            message: "layer event_id is not an id code".to_owned(),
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
        LayerData::F32(_) | LayerData::U16(_) => Err(EngineError::Stage {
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

/// Cells of `component` per event id, indexed by id (as long as the largest
/// id present plus one).
fn event_counts(component: &Component, ids: &[u16]) -> Vec<usize> {
    let len = component
        .cells
        .iter()
        .map(|&i| usize::from(ids[i]) + 1)
        .max()
        .unwrap_or(1);
    let mut counts = vec![0usize; len];
    for &i in &component.cells {
        counts[usize::from(ids[i])] += 1;
    }
    counts
}

/// The most frequent event id in `counts` (`event_counts`), the lowest on a
/// tie.
fn majority_event(counts: &[usize]) -> usize {
    (0..counts.len())
        .max_by_key(|&id| (counts[id], Reverse(id)))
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

fn logged(id: u16, events: &[Event]) -> bool {
    id != 0 && events.iter().any(|e| u16::from(e.id) == id)
}

/// D-09 belts traced to events: every belt (4-connected component of
/// [`belt_mask`]) has a non-zero majority `tectonics/event_id`, and every non-zero
/// id on it is in the event table.
fn belts_traced(
    uplift_rate: &[f32],
    thickness: &[f32],
    event_id: &[u16],
    w: usize,
    h: usize,
    belt_thickness_m: f32,
    events: &[Event],
) -> Check {
    let belts = components(&belt_mask(uplift_rate, thickness, belt_thickness_m), w, h);
    let cells: usize = belts.iter().map(|b| b.cells.len()).sum();
    let mut failures = Vec::new();
    for belt in &belts {
        let counts = event_counts(belt, event_id);
        let main = majority_event(&counts);
        let missing: Vec<String> = (1..counts.len())
            .filter(|&id| counts[id] > 0)
            .filter(|&id| u16::try_from(id).is_ok_and(|id| !logged(id, events)))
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
/// included); a plate-speed change moves the range cells and a fold-spacing
/// change moves the belts' fast-uplift cells (`uplift_rate` >=
/// [`BELT_RATE_M_PER_MYR`]); user gap decision 2026-11-19, 01.2-SURVEY option 3.
/// The fold-spacing variant changes both spacings that still lay out folds:
/// the interior `fold_wavelength_m` (terranes, retro-arc interiors) and the
/// collision foothill trains' `collision_cover_ratio` (KTD17: collisions no
/// longer use the interior train, which left the clause a handful of cells on
/// some seeds).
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
    let ratio = if uplift.collision_cover_ratio == 12.0 {
        8.0
    } else {
        12.0
    };
    let folded = variant(&[
        ("uplift.fold_wavelength_m", wavelength),
        ("uplift.collision_cover_ratio", ratio),
    ])?;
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
             fold_wavelength_m {} -> {wavelength} and collision_cover_ratio {} -> {ratio}: \
             {fast_moved} cells >= {BELT_RATE_M_PER_MYR:.0} m/Myr change",
            high.len(),
            stray.len(),
            tectonics.speed_max_mm_yr,
            uplift.fold_wavelength_m,
            uplift.collision_cover_ratio,
        ),
    })
}

/// The tallest peak, retro-arc area and active-versus-old mean slopes.
#[derive(Debug, Clone, PartialEq)]
struct Basics {
    peak_m: f32,
    peak_cell: (usize, usize),
    peak_y: i32,
    retro_arc_cells: usize,
    retro_arc_km2: f64,
    young_slope: MeanSlope,
    old_slope: MeanSlope,
}

/// The tallest peak and its block y, the area of retro-arc fold-thrust belts
/// and the mean slope of active versus old orogenic land. A slope is taken on
/// land cells away from the map edge whose four neighbours are land too.
fn basics(
    height: &[f32],
    orogeny_type: &[u8],
    orogeny_age: &[f32],
    w: usize,
    h: usize,
    sea: f32,
    metres_per_cell: f64,
) -> Basics {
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
            if let Some(slope) = gradient(height, w, h, sea, metres_per_cell, i) {
                into.0 += slope;
                into.1 += 1;
            }
        }
    }
    let mean = |(sum, cells): (f64, usize)| MeanSlope {
        mean: if cells == 0 { 0.0 } else { sum / cells as f64 },
        cells,
    };
    Basics {
        peak_m,
        peak_cell: (top % w, top / w),
        peak_y,
        retro_arc_cells,
        retro_arc_km2,
        young_slope: mean(young),
        old_slope: mean(old),
    }
}

/// Gradient magnitude (m/m, central differences) at cell `i` when it is land
/// away from the map edge and its four neighbours are land too.
fn gradient(height: &[f32], w: usize, h: usize, sea: f32, mpc: f64, i: usize) -> Option<f64> {
    let (x, z) = (i % w, i / w);
    if x == 0 || z == 0 || x + 1 >= w || z + 1 >= h {
        return None;
    }
    if [i, i - 1, i + 1, i - w, i + w]
        .iter()
        .any(|&j| height[j] <= sea)
    {
        return None;
    }
    let dx = f64::from(height[i + 1] - height[i - 1]) / (2.0 * mpc);
    let dz = f64::from(height[i + w] - height[i - w]) / (2.0 * mpc);
    Some(libm::sqrt(dx * dx + dz * dz))
}

/// The plate-history layers the margin statistics read (the coarse grid).
struct MarginGrid<'a> {
    n: usize,
    cell_m: f64,
    crust_type: &'a [u8],
    plate_id: &'a [u8],
    boundary_type: &'a [u8],
    trench_depth: &'a [f64],
    regime: &'a [u8],
    shortening_km: &'a [f64],
    wedge_position: &'a [f64],
    thickness: &'a [f64],
}

impl<'a> MarginGrid<'a> {
    fn of(h: &'a History) -> MarginGrid<'a> {
        MarginGrid {
            n: h.n,
            cell_m: h.cell_m,
            crust_type: &h.crust_type,
            plate_id: &h.plate_id,
            boundary_type: &h.boundary_type,
            trench_depth: &h.trench_depth,
            regime: &h.upper_plate_regime,
            shortening_km: &h.shortening_km,
            wedge_position: &h.wedge_position,
            thickness: &h.thickness,
        }
    }

    /// Active trench cells: convergent oceanic cells with a trench.
    fn trench(&self) -> Vec<bool> {
        (0..self.n * self.n)
            .map(|c| {
                self.boundary_type[c] == CONVERGENT
                    && self.crust_type[c] == OCEANIC
                    && self.trench_depth[c] > 0.0
            })
            .collect()
    }
}

/// Where the realised wedge width is measured: the wedge's arc-side edge and
/// width cap from the trench (`wedge_band_m_for`) and normal crust thickness.
struct WedgeReach {
    inner_m: f64,
    cap_m: f64,
    base_m: f64,
}

/// Every statistic of one continent.
fn statistics(
    base: &Rasters,
    crust: &CrustParams,
    margins: &MarginGrid,
    reach: &WedgeReach,
    relief: &ReliefParams,
    fold_core: f32,
    interior: &InteriorReach,
) -> Statistics {
    let (w, h, sea, mpc) = (base.w, base.h, base.sea, base.metres_per_cell);
    let b = basics(
        &base.height,
        &base.orogeny_type,
        &base.orogeny_age,
        w,
        h,
        sea,
        mpc,
    );
    let young = young_orogenic(&base.orogeny_type, &base.orogeny_age, &base.deform_age);
    let column = ColumnSettings::default();
    let exaggeration = mpc / base.blocks_per_cell as f64 / column.vertical_m_per_block;
    let slope_classes = slope_classes(&base.height, &young, w, h, sea, mpc, exaggeration);
    let belt_widths = BELT_WIDTH_LEVELS_M
        .iter()
        .map(|&level| {
            let above: Vec<bool> = (0..w * h)
                .map(|i| young[i] && base.height[i] - sea >= level)
                .collect();
            band_width(&above, w, mpc)
        })
        .collect();
    let back_arc: Vec<bool> = (0..w * h)
        .map(|i| {
            base.crust_type[i] == CONTINENTAL
                && base.orogeny_type[i] == RIFT
                && base.regime[i] == REGIME_EXTENDING
        })
        .collect();
    let flex = flexure_of(
        &FlexureInputs {
            crust_type: &base.crust_type,
            thickness: &base.thickness,
            crust_age: &base.crust_age,
            orogeny_type: &base.orogeny_type,
            orogeny_age: &base.orogeny_age,
            deform_age: &base.deform_age,
            upper_plate_regime: &base.regime,
        },
        w,
        mpc,
        crust,
    );
    let moat: Vec<bool> = (0..w * h)
        .map(|i| base.crust_type[i] == CONTINENTAL && flex.correction[i] < -FORELAND_MIN_M)
        .collect();
    Statistics {
        peak_m: b.peak_m,
        peak_cell: b.peak_cell,
        peak_y: b.peak_y,
        retro_arc_cells: b.retro_arc_cells,
        retro_arc_km2: b.retro_arc_km2,
        young_slope: b.young_slope,
        old_slope: b.old_slope,
        peak_orogeny: base.orogeny_type[b.peak_cell.1 * w + b.peak_cell.0],
        slope_classes,
        belt_widths,
        regimes: regime_share(margins),
        back_arc: area(&back_arc, &base.height, sea, mpc),
        foreland: area(&moat, &base.height, sea, mpc),
        foreland_width: band_width(&moat, w, mpc),
        wedges: wedge_shortening(margins, reach),
        fold_band: fold_band(
            &FoldLayers {
                orogeny_type: &base.orogeny_type,
                orogeny_age: &base.orogeny_age,
                belt_pos: &base.belt_pos,
                fold_dir: &base.fold_dir,
                fold_relief: &base.fold_relief,
            },
            w,
            h,
            mpc,
            relief,
            fold_core,
        ),
        boundary_jump: boundary_jump(
            &base.elevation,
            &smoothed_surface(
                &SmoothingInputs {
                    elevation: &base.elevation,
                    orogeny: &base.orogeny_type,
                    orogeny_age: &base.orogeny_age,
                    deform_age: &base.deform_age,
                    wedge_position: &base.wedge_position,
                    event: &base.event_id,
                    w,
                    h,
                    sea,
                },
                relief,
                mpc,
            ),
            &base.orogeny_type,
            w,
            h,
            sea,
        ),
        interiors: interiors(base, interior),
    }
}

/// Young orogenic cells: an orogenic code (`relief::orogenic`) whose orogeny
/// age or deformation age is 0, so old crust reactivated inside an active
/// wedge or massif counts as young, as relief treats it.
fn young_orogenic(orogeny_type: &[u8], orogeny_age: &[f32], deform_age: &[f32]) -> Vec<bool> {
    (0..orogeny_type.len())
        .map(|i| orogenic(orogeny_type[i]) && orogeny_age[i].min(deform_age[i]) == 0.0)
        .collect()
}

/// Median of `values` (the mean of the two middle values for an even count; 0
/// when empty), sorted in place.
fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    match values.len() {
        0 => 0.0,
        n if n % 2 == 1 => values[n / 2],
        n => 0.5 * (values[n / 2 - 1] + values[n / 2]),
    }
}

/// Slopes of the `young` land cells by class: foothill below
/// [`FOOTHILL_MAX_M`] above `sea`; above it, crest within [`CREST_DROP_M`] of
/// the highest height within [`CREST_RADIUS_M`] (a Euclidean disk), flank
/// otherwise. Cells without a gradient (`gradient`) are left out.
fn slope_classes(
    height: &[f32],
    young: &[bool],
    w: usize,
    h: usize,
    sea: f32,
    mpc: f64,
    exaggeration: f64,
) -> SlopeClasses {
    let r = CREST_RADIUS_M / mpc;
    let reach = r.floor() as isize;
    let disk: Vec<(isize, isize)> = (-reach..=reach)
        .flat_map(|dz| (-reach..=reach).map(move |dx| (dx, dz)))
        .filter(|&(dx, dz)| ((dx * dx + dz * dz) as f64) <= r * r)
        .collect();
    let (mut foothill, mut flank, mut crest) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..w * h {
        if !young[i] {
            continue;
        }
        let Some(slope) = gradient(height, w, h, sea, mpc, i) else {
            continue;
        };
        let deg = libm::atan(slope).to_degrees();
        if height[i] - sea < FOOTHILL_MAX_M {
            foothill.push(deg);
            continue;
        }
        let (x, z) = ((i % w) as isize, (i / w) as isize);
        let top = disk
            .iter()
            .map(|&(dx, dz)| (x + dx, z + dz))
            .filter(|&(a, b)| a >= 0 && b >= 0 && a < w as isize && b < h as isize)
            .map(|(a, b)| height[b as usize * w + a as usize])
            .fold(f32::NEG_INFINITY, f32::max);
        if height[i] >= top - CREST_DROP_M {
            crest.push(deg);
        } else {
            flank.push(deg);
        }
    }
    let class = |values: &mut Vec<f64>| {
        let deg = median(values);
        SlopeClass {
            cells: values.len(),
            median_deg: deg,
            median_block_deg: libm::atan(libm::tan(deg.to_radians()) * exaggeration).to_degrees(),
        }
    };
    SlopeClasses {
        foothill: class(&mut foothill),
        flank: class(&mut flank),
        crest: class(&mut crest),
        exaggeration,
    }
}

/// Width of the cells in `mask` on an n x n grid of `mpc`-metre cells (see
/// [`BandWidth`]; the grid border is not an edge, so a band running off the map
/// keeps its width).
fn band_width(mask: &[bool], n: usize, mpc: f64) -> BandWidth {
    let outside: Vec<bool> = mask.iter().map(|&m| !m).collect();
    let d = distance_transform(&outside, n);
    let medial: Vec<bool> = (0..n * n)
        .map(|i| {
            if !mask[i] || !d[i].is_finite() {
                return false;
            }
            let (x, z) = ((i % n) as isize, (i / n) as isize);
            (-1..=1)
                .flat_map(|dz| (-1..=1).map(move |dx| (x + dx, z + dz)))
                .filter(|&(a, b)| a >= 0 && b >= 0 && a < n as isize && b < n as isize)
                .all(|(a, b)| d[b as usize * n + a as usize] <= d[i])
        })
        .collect();
    let width_at = |i: usize| (2.0 * d[i] - 1.0) * mpc;
    let widest = (0..n * n)
        .filter(|&i| medial[i])
        .fold(None::<usize>, |best, i| match best {
            Some(b) if width_at(b) >= width_at(i) => Some(b),
            _ => Some(i),
        });
    let max_m = widest.map_or(0.0, width_at);
    // Every cell takes the width at its nearest medial cell, so a small spur
    // weighs by its own few cells, not as much as a whole belt.
    let (_, nearest) = feature_transform(&medial, n);
    let mut widths: Vec<f64> = (0..n * n)
        .filter(|&i| mask[i] && nearest[i] != usize::MAX)
        .map(|i| width_at(nearest[i]))
        .collect();
    BandWidth {
        cells: mask.iter().filter(|&&m| m).count(),
        medial_cells: medial.iter().filter(|&&m| m).count(),
        median_m: median(&mut widths),
        max_m,
        widest_cell: widest.map_or((0, 0), |i| (i % n, i / n)),
    }
}

/// Area of the cells in `mask` and of those below `sea`.
fn area(mask: &[bool], height: &[f32], sea: f32, mpc: f64) -> Area {
    let km2 = mpc * mpc / 1e6;
    let cells = mask.iter().filter(|&&m| m).count();
    let below = (0..mask.len())
        .filter(|&i| mask[i] && height[i] < sea)
        .count();
    Area {
        cells,
        km2: cells as f64 * km2,
        below_sea_km2: below as f64 * km2,
    }
}

/// Active trench cells by their own upper-plate regime.
fn regime_share(g: &MarginGrid) -> RegimeShare {
    let mut cells = [0; 3];
    for (c, trench) in g.trench().into_iter().enumerate() {
        if !trench {
            continue;
        }
        match g.regime[c] {
            REGIME_SHORTENING => cells[0] += 1,
            REGIME_NEUTRAL => cells[1] += 1,
            REGIME_EXTENDING => cells[2] += 1,
            _ => {}
        }
    }
    RegimeShare {
        cells,
        cell_m: g.cell_m,
    }
}

/// Realised wedge width against accumulated shortening (see
/// [`WedgeShortening`]). Every continental cell of another plate between the
/// wedge's arc-side edge and its width cap from the trench backs its nearest
/// active trench cell (exact Euclidean distance); a shortening trench cell is
/// a segment when any cell backs it.
fn wedge_shortening(g: &MarginGrid, reach: &WedgeReach) -> WedgeShortening {
    let n = g.n;
    let (inner, cap) = (reach.inner_m / g.cell_m, reach.cap_m / g.cell_m);
    let (dist, site) = feature_transform(&g.trench(), n);
    let (mut sum, mut count, mut width) = (vec![0.0; n * n], vec![0usize; n * n], vec![0.0; n * n]);
    for c in 0..n * n {
        let (d, t) = (dist[c], site[c]);
        if t == usize::MAX
            || g.regime[t] != REGIME_SHORTENING
            || g.crust_type[c] != CONTINENTAL
            || g.plate_id[c] == g.plate_id[t]
            || d < inner
            || d >= inner + cap
        {
            continue;
        }
        sum[t] += g.shortening_km[c];
        count[t] += 1;
        if g.wedge_position[c] > 0.0 && g.thickness[c] >= reach.base_m + WEDGE_EXCESS_M {
            width[t] = f64::max(width[t], (d - inner) * g.cell_m / 1000.0);
        }
    }
    let mut segments: Vec<(f64, f64)> = (0..n * n)
        .filter(|&t| count[t] > 0)
        .map(|t| (sum[t] / count[t] as f64, width[t]))
        .collect();
    segments.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = segments.len() / 2;
    let mean = |s: &[(f64, f64)]| {
        if s.is_empty() {
            0.0
        } else {
            s.iter().map(|v| v.1).sum::<f64>() / s.len() as f64
        }
    };
    WedgeShortening {
        segments: segments.len(),
        with_wedge: segments.iter().filter(|v| v.1 > 0.0).count(),
        median_shortening_km: segments.get(half).map_or(0.0, |v| v.0),
        low_width_km: mean(&segments[..half]),
        high_width_km: mean(&segments[half..]),
    }
}

/// Nearest-rank percentiles of `values` (see [`Spread`]), sorted in place.
fn spread(values: &mut [f64]) -> Spread {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    if n == 0 {
        return Spread::default();
    }
    let at = |q: f64| values[((n - 1) as f64 * q) as usize];
    Spread {
        count: n,
        p10: at(0.1),
        p50: at(0.5),
        p90: at(0.9),
        p99: at(0.99),
        max: values[n - 1],
    }
}

/// Cells on the straight line through cell `start` of a w x h grid in
/// direction `deg` (degrees from +x toward +z), nearest-cell sampled one cell
/// apart, in order, as far as `max_steps` either way while `keep` holds.
fn transect(
    start: usize,
    (w, h): (usize, usize),
    deg: f64,
    max_steps: i64,
    keep: &impl Fn(usize) -> bool,
) -> Vec<usize> {
    let (c, s) = (libm::cos(deg.to_radians()), libm::sin(deg.to_radians()));
    let (x0, z0) = ((start % w) as f64 + 0.5, (start / w) as f64 + 0.5);
    let cell = |t: i64| {
        let (x, z) = (x0 + t as f64 * c, z0 + t as f64 * s);
        if x < 0.0 || z < 0.0 || x >= w as f64 || z >= h as f64 {
            return None;
        }
        let j = z as usize * w + x as usize;
        keep(j).then_some(j)
    };
    let mut cells: Vec<usize> = (1..=max_steps).map_while(|t| cell(-t)).collect();
    cells.reverse();
    cells.push(start);
    cells.extend((1..=max_steps).map_while(cell));
    cells
}

/// Crests of `profile` (sample indices): rising from the previous sample,
/// above `floor`, the highest within `reach` samples either way, and not the
/// last sample (a run cut off while still rising is no crest).
fn crests(profile: &[f64], floor: f64, reach: usize) -> Vec<usize> {
    (1..profile.len().saturating_sub(1))
        .filter(|&k| {
            let window = &profile[k.saturating_sub(reach)..(k + reach + 1).min(profile.len())];
            profile[k] > floor
                && profile[k] > profile[k - 1]
                && window.iter().all(|&v| v <= profile[k])
        })
        .collect()
}

/// The layers the fold-band statistic reads.
struct FoldLayers<'a> {
    orogeny_type: &'a [u8],
    orogeny_age: &'a [f32],
    belt_pos: &'a [f32],
    fold_dir: &'a [f32],
    fold_relief: &'a [f32],
}

/// Fold crests in the outer band of young collision belts (R20). The band is
/// collision cells (orogeny code 1) younger than [`FOLD_BAND_MAX_AGE_MYR`]
/// with belt position at least `core` (`uplift.collision_fold_core`). Every
/// [`FOLD_BAND_STRIDE`]th cell (row-major) of the band starts a transect
/// normal to its fold strike, over the run of band cells around it (at most
/// [`TRANSECT_STEPS`] cells either way); only runs at least
/// [`FOLD_BAND_RUN_M`] long count. The profile is the fold term relief adds
/// to height (`relief::fold_metres`: fold amplitude x age factor x
/// `uplift/fold_relief`, gain 1 on collision cells). Crests are `crests`
/// above [`FOLD_CREST_FLOOR_FRAC`] of the fold amplitude within
/// [`FOLD_CREST_REACH_M`]; spacing is between neighbouring crests, and a
/// crest's relief is its height above the mean of the lowest profile value
/// on each side up to the neighbouring crest (or the run's end).
fn fold_band(
    l: &FoldLayers,
    w: usize,
    h: usize,
    mpc: f64,
    relief: &ReliefParams,
    core: f32,
) -> FoldBand {
    let band = |j: usize| {
        l.orogeny_type[j] == COLLISION
            && l.orogeny_age[j] < FOLD_BAND_MAX_AGE_MYR
            && l.belt_pos[j] >= core
    };
    let min_cells = libm::ceil(FOLD_BAND_RUN_M / mpc) as usize;
    let reach = (FOLD_CREST_REACH_M / mpc) as usize;
    let floor = f64::from(FOLD_CREST_FLOOR_FRAC * relief.fold_amplitude_m);
    let (mut transects, mut spacings, mut reliefs) = (0, Vec::new(), Vec::new());
    for i in (0..w * h).step_by(FOLD_BAND_STRIDE) {
        if !band(i) {
            continue;
        }
        let cells = transect(
            i,
            (w, h),
            f64::from(l.fold_dir[i]) + 90.0,
            TRANSECT_STEPS,
            &band,
        );
        if cells.len() < min_cells {
            continue;
        }
        transects += 1;
        let profile: Vec<f64> = cells
            .iter()
            .map(|&j| {
                fold_metres(
                    relief,
                    f64::from(l.orogeny_age[j]),
                    l.fold_relief[j],
                    1.0,
                    true,
                )
            })
            .collect();
        let top = crests(&profile, floor, reach);
        let lowest =
            |a: usize, b: usize| profile[a..=b].iter().copied().fold(f64::INFINITY, f64::min);
        for (n, &k) in top.iter().enumerate() {
            let left = lowest(if n == 0 { 0 } else { top[n - 1] }, k);
            let right = lowest(k, top.get(n + 1).copied().unwrap_or(profile.len() - 1));
            reliefs.push(profile[k] - 0.5 * (left + right));
        }
        spacings.extend(top.windows(2).map(|p| (p[1] - p[0]) as f64 * mpc));
    }
    FoldBand {
        transects,
        spacing_m: spread(&mut spacings),
        relief_m: spread(&mut reliefs),
    }
}

/// Age-smoothing jump where orogenic land meets land without an orogeny
/// (R21). Land cells (crust elevation and `surface` at or above `sea`) with a
/// land 4-neighbour of the other kind, one orogenic (`relief::orogenic`) and
/// one not, are boundary cells; over every 4-adjacent land pair with a
/// boundary cell in it, the jump in `surface` (the age-smoothed surface,
/// without fold and noise terms) less the jump in crust elevation.
fn boundary_jump(
    elevation: &[f32],
    surface: &[f32],
    orogeny: &[u8],
    w: usize,
    h: usize,
    sea: f32,
) -> BoundaryJump {
    let land = |i: usize| elevation[i] >= sea && surface[i] >= sea;
    let boundary: Vec<bool> = (0..w * h)
        .map(|i| {
            let (x, z) = (i % w, i / w);
            land(i)
                && [
                    (x > 0).then(|| i - 1),
                    (x + 1 < w).then(|| i + 1),
                    (z > 0).then(|| i - w),
                    (z + 1 < h).then(|| i + w),
                ]
                .into_iter()
                .flatten()
                .any(|j| land(j) && orogenic(orogeny[j]) != orogenic(orogeny[i]))
        })
        .collect();
    let mut added = Vec::new();
    for i in (0..w * h).filter(|&i| land(i)) {
        let (x, z) = (i % w, i / w);
        let right = (x + 1 < w).then_some(i + 1);
        let below = (z + 1 < h).then_some(i + w);
        for j in [right, below].into_iter().flatten() {
            if land(j) && (boundary[i] || boundary[j]) {
                added.push(f64::from(
                    (surface[j] - surface[i]).abs() - (elevation[j] - elevation[i]).abs(),
                ));
            }
        }
    }
    BoundaryJump {
        added_m: spread(&mut added),
    }
}

/// Normal crust thickness and the reach of tectonics' margin taper (thickened
/// crust ramps up over `margin_taper_m` beyond the upsampling reach from
/// oceanic or thinned crust), which interiors keep clear of.
struct InteriorReach {
    base_m: f32,
    margin_m: f64,
}

/// Sustained-shortening wedge interiors (R22): continental cells in the inner
/// part of an active wedge (wedge position above 0 and at most
/// [`INTERIOR_WEDGE_MAX`]) whose nearest subduction front is shortening, with
/// an arc, terrane or retro-arc code (2, 5, 6; collisions thicken by their
/// own rule) that is active (orogeny or deformation age 0), and at least
/// [`SUSTAINED_SHORTENING_KM`] of accumulated shortening, at least the
/// margin taper's reach (Euclidean) from oceanic crust or crust thinner than
/// normal, where tectonics collapses thickened crust by design.
fn interiors(r: &Rasters, reach: &InteriorReach) -> Interiors {
    let margin: Vec<bool> = (0..r.w * r.h)
        .map(|i| r.crust_type[i] == OCEANIC || r.thickness[i] < reach.base_m)
        .collect();
    let to_margin = distance_transform(&margin, r.w);
    let clear = reach.margin_m / r.metres_per_cell;
    let (mut thickness, mut surface) = (Vec::new(), Vec::new());
    for (i, &reach) in to_margin.iter().enumerate().take(r.w * r.h) {
        if r.crust_type[i] == CONTINENTAL
            && reach >= clear
            && r.regime[i] == REGIME_SHORTENING
            && r.wedge_position[i] > 0.0
            && r.wedge_position[i] <= INTERIOR_WEDGE_MAX
            && matches!(r.orogeny_type[i], 2 | 5 | 6)
            && r.orogeny_age[i].min(r.deform_age[i]) == 0.0
            && r.shortening_km[i] >= SUSTAINED_SHORTENING_KM
        {
            thickness.push(f64::from(r.thickness[i]));
            surface.push(f64::from(r.height[i] - r.sea));
        }
    }
    Interiors {
        thickness_m: spread(&mut thickness),
        surface_m: spread(&mut surface),
    }
}

/// Fails on any cell whose surface the column rule clamps at the build top:
/// a surface y of `sea_level_y - 1 + floor(height above sea /
/// vertical_m_per_block)` (`column::column_from_height` before its clamp) at
/// or above `max_y`. The detail names the highest unclamped y and its cell.
fn build_top(height: &[f32], w: usize, sea: f32, column: &ColumnSettings) -> Check {
    let y_of = |v: f32| {
        f64::from(column.sea_level_y - 1)
            + libm::floor(f64::from(v - sea) / column.vertical_m_per_block)
    };
    let mut top = 0;
    for (i, &v) in height.iter().enumerate() {
        if v > height[top] {
            top = i;
        }
    }
    let at_top = height
        .iter()
        .filter(|&&v| y_of(v) >= f64::from(column.max_y))
        .count();
    let highest = height
        .first()
        .map_or(f64::NEG_INFINITY, |_| y_of(height[top]));
    Check {
        name: "build_top",
        passed: at_top == 0,
        detail: format!(
            "{at_top} cells at or above the build top y {} (surface y {} + floor(height above sea \
             / {} m), before the column clamp); highest unclamped surface y {highest:.0} at ({}, {})",
            column.max_y,
            column.sea_level_y - 1,
            column.vertical_m_per_block,
            top % w.max(1),
            top / w.max(1)
        ),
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

/// Continents at least this large (km²) are judged by the world outline gate.
pub const GATE_CONTINENT_KM2: f64 = 200_000.0;
/// The median coastline transition width over judged continents is at most
/// this many coarse cells (9.6 km at 4.8 km cells).
pub const GATE_TRANSITION_CELLS: f64 = 2.0;
/// No judged continent of at least `GATE_COMPACTNESS_MAX_KM2` has an
/// isoperimetric compactness above this, and the median over every judged
/// continent is at most `GATE_COMPACTNESS_MEDIAN`. A square scores about
/// 0.785 and a disc 1.0.
pub const GATE_COMPACTNESS_MAX: f64 = 0.5;
/// Continents at least this large (km²) are held to `GATE_COMPACTNESS_MAX`.
/// Smaller judged continents (about 18,000-28,000 blocks across) may be
/// rounder, as real small continents and large islands are; they still count
/// toward the median (user decision 2026-11-25).
pub const GATE_COMPACTNESS_MAX_KM2: f64 = 500_000.0;
pub const GATE_COMPACTNESS_MEDIAN: f64 = 0.35;
/// The fastest plate travels at least this many domain widths.
pub const GATE_TRAVEL_WIDTHS: f64 = 1.0;

/// One judged continent's outline.
#[derive(Debug, Clone, PartialEq)]
pub struct ContinentOutline {
    pub area_km2: f64,
    /// 4 pi A / P², with P the smoothed contour length.
    pub compactness: f64,
    /// Cells between 10 % and 90 % continental per cell of contour.
    pub transition_cells: f64,
}

/// The statistics the world tectonics gate is judged on.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldGate {
    /// Continental crust over the whole wrapped domain.
    pub land_share: f64,
    /// Judged continents (at least `GATE_CONTINENT_KM2`), largest first.
    pub continents: Vec<ContinentOutline>,
    /// Landmasses of any size, inland seas filled.
    pub landmasses: usize,
    pub median_transition_cells: f64,
    /// Over judged continents of at least `GATE_COMPACTNESS_MAX_KM2`.
    pub max_compactness: f64,
    pub median_compactness: f64,
    pub fastest_travel_widths: f64,
    pub fastest_continental_travel_widths: f64,
    /// Plate pairs whose continents were apart after dispersal and collided.
    pub collisions: usize,
    /// Landmasses that reach around the torus and meet themselves.
    pub self_touching: usize,
}

impl WorldGate {
    /// Whether the outline, travel and collision measures all pass.
    pub fn passes(&self) -> bool {
        !self.continents.is_empty()
            && self.median_transition_cells <= GATE_TRANSITION_CELLS
            && self.max_compactness <= GATE_COMPACTNESS_MAX
            && self.median_compactness <= GATE_COMPACTNESS_MEDIAN
            && self.fastest_travel_widths >= GATE_TRAVEL_WIDTHS
            && self.collisions >= 1
    }
}

/// The world gate's statistics for `h`. Landmasses are wrapped 4-connected
/// components of continental crust with inland seas filled (every sea patch
/// but the largest counts as land), so a lake shore never shortens a
/// continent's outline score. Each outline is the marching-squares zero
/// contour of the landmasses' signed distance field after one 3 x 3 binomial
/// smoothing, so a staircase coast is measured as the line it stands for and
/// not along cell edges; each contour square's length goes to the landmass of
/// its most landward corner.
pub fn world_gate(h: &WorldHistory) -> WorldGate {
    let n = h.n;
    let cell_km2 = (h.cell_m / 1000.0) * (h.cell_m / 1000.0);
    let crust: Vec<bool> = h.crust_type.iter().map(|&t| t == CONTINENTAL).collect();
    let land_share = crust.iter().filter(|&&l| l).count() as f64 / (n * n) as f64;
    let land = fill_inland_seas(&crust, n);
    let (label, count) = torus::components(&land, n);
    let sdf = smooth_wrapped(&signed_distance(&land, n), n);
    let perimeter = contour_lengths(&sdf, &label, count as usize, n);
    let mut area = vec![0usize; count as usize];
    let mut band = vec![0usize; count as usize];
    for c in 0..n * n {
        if land[c] {
            area[label[c] as usize] += 1;
        }
        let f = h.continental_fraction[c];
        if f > 0.1 && f < 0.9 {
            let owner = if land[c] {
                Some(label[c])
            } else {
                torus::neighbours4(c, n)
                    .into_iter()
                    .find(|&nc| land[nc])
                    .map(|nc| label[nc])
            };
            if let Some(l) = owner {
                band[l as usize] += 1;
            }
        }
    }
    let mut continents: Vec<ContinentOutline> = (0..count as usize)
        .filter(|&l| area[l] as f64 * cell_km2 >= GATE_CONTINENT_KM2 && perimeter[l] > 0.0)
        .map(|l| ContinentOutline {
            area_km2: area[l] as f64 * cell_km2,
            compactness: 4.0 * std::f64::consts::PI * area[l] as f64
                / (perimeter[l] * perimeter[l]),
            transition_cells: band[l] as f64 / perimeter[l],
        })
        .collect();
    continents.sort_by(|a, b| b.area_km2.total_cmp(&a.area_km2));
    let mut widths: Vec<f64> = continents.iter().map(|o| o.transition_cells).collect();
    let mut shapes: Vec<f64> = continents.iter().map(|o| o.compactness).collect();
    let fastest = |only_continental: bool| {
        h.plate_travel
            .iter()
            .zip(&h.plate_continental)
            .filter(|&(_, &c)| c || !only_continental)
            .map(|(&d, _)| d)
            .fold(0.0, f64::max)
    };
    WorldGate {
        land_share,
        landmasses: count as usize,
        median_transition_cells: median(&mut widths),
        max_compactness: continents
            .iter()
            .filter(|o| o.area_km2 >= GATE_COMPACTNESS_MAX_KM2)
            .map(|o| o.compactness)
            .fold(0.0, f64::max),
        median_compactness: median(&mut shapes),
        continents,
        fastest_travel_widths: fastest(false),
        fastest_continental_travel_widths: fastest(true),
        collisions: h.collisions.len(),
        self_touching: self_touching(&land, &label, count as usize, n),
    }
}

/// `land` with every sea patch except the largest (the open ocean; ties to
/// the first in row-major order) turned to land.
fn fill_inland_seas(land: &[bool], n: usize) -> Vec<bool> {
    let sea: Vec<bool> = land.iter().map(|&l| !l).collect();
    let (label, count) = torus::components(&sea, n);
    let mut size = vec![0usize; count as usize];
    for &l in label.iter().filter(|&&l| l != u32::MAX) {
        size[l as usize] += 1;
    }
    let mut ocean = (0usize, u32::MAX);
    for (l, &s) in size.iter().enumerate() {
        if s > ocean.0 {
            ocean = (s, l as u32);
        }
    }
    land.iter()
        .zip(&label)
        .map(|(&l, &s)| l || s != ocean.1)
        .collect()
}

/// Signed distance in cells to the outline of `land` on the torus: negative
/// on land, positive at sea, zero half way between a coast cell and its
/// neighbour.
fn signed_distance(land: &[bool], n: usize) -> Vec<f64> {
    let sea: Vec<bool> = land.iter().map(|&l| !l).collect();
    let to_land = torus::distance_transform(land, n);
    let to_sea = torus::distance_transform(&sea, n);
    (0..n * n)
        .map(|c| {
            if land[c] {
                0.5 - to_sea[c]
            } else {
                to_land[c] - 0.5
            }
        })
        .collect()
}

/// One pass of the 3 x 3 binomial kernel (1 2 1 by 1 2 1, over 16) on the
/// torus, summed in a fixed order.
fn smooth_wrapped(field: &[f64], n: usize) -> Vec<f64> {
    let wrap = |k: usize, d: isize| (k as isize + d).rem_euclid(n as isize) as usize;
    let mut rows = vec![0.0; n * n];
    for j in 0..n {
        for i in 0..n {
            rows[j * n + i] =
                field[j * n + wrap(i, -1)] + 2.0 * field[j * n + i] + field[j * n + wrap(i, 1)];
        }
    }
    let mut out = vec![0.0; n * n];
    for j in 0..n {
        for i in 0..n {
            out[j * n + i] =
                (rows[wrap(j, -1) * n + i] + 2.0 * rows[j * n + i] + rows[wrap(j, 1) * n + i])
                    / 16.0;
        }
    }
    out
}

/// Zero-contour length of `sdf` per landmass, in cells, by marching squares
/// over every square of four cell centres on the torus, with crossings placed
/// by linear interpolation and saddles split by the square's mean. A square's
/// length goes to the landmass label of its lowest corner, if that corner is
/// labelled.
fn contour_lengths(sdf: &[f64], label: &[u32], count: usize, n: usize) -> Vec<f64> {
    let mut length = vec![0.0; count];
    for j in 0..n {
        for i in 0..n {
            let (i1, j1) = ((i + 1) % n, (j + 1) % n);
            let corners = [j * n + i, j * n + i1, j1 * n + i1, j1 * n + i];
            let v = corners.map(|c| sdf[c]);
            let square_corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
            let mut points: Vec<(f64, f64)> = Vec::with_capacity(4);
            for e in 0..4 {
                let (a, b) = (v[e], v[(e + 1) % 4]);
                if (a < 0.0) != (b < 0.0) {
                    let t = a / (a - b);
                    let (pa, pb) = (square_corners[e], square_corners[(e + 1) % 4]);
                    points.push((pa.0 + t * (pb.0 - pa.0), pa.1 + t * (pb.1 - pa.1)));
                }
            }
            let dist = |p: (f64, f64), q: (f64, f64)| {
                ((p.0 - q.0) * (p.0 - q.0) + (p.1 - q.1) * (p.1 - q.1)).sqrt()
            };
            let len = match points.len() {
                2 => dist(points[0], points[1]),
                4 => {
                    // Corner 0 inside or not decides which crossings pair up,
                    // with the mean telling whether the centre joins them.
                    let mean = 0.25 * (v[0] + v[1] + v[2] + v[3]);
                    if (mean < 0.0) == (v[0] < 0.0) {
                        dist(points[0], points[1]) + dist(points[2], points[3])
                    } else {
                        dist(points[3], points[0]) + dist(points[1], points[2])
                    }
                }
                _ => 0.0,
            };
            if len == 0.0 {
                continue;
            }
            let mut low = corners[0];
            for &c in &corners[1..] {
                if sdf[c] < sdf[low] {
                    low = c;
                }
            }
            if label[low] != u32::MAX {
                length[label[low] as usize] += len;
            }
        }
    }
    length
}

/// Landmasses that reach around the torus and meet themselves: walking the
/// landmass from its first cell and tracking unwrapped positions, some cell
/// is reached at two positions a whole number of widths apart.
fn self_touching(land: &[bool], label: &[u32], count: usize, n: usize) -> usize {
    let mut pos: Vec<Option<(i64, i64)>> = vec![None; n * n];
    let mut wraps = vec![false; count];
    let mut stack = Vec::new();
    for start in 0..n * n {
        if !land[start] || pos[start].is_some() {
            continue;
        }
        pos[start] = Some(((start % n) as i64, (start / n) as i64));
        stack.push(start);
        while let Some(c) = stack.pop() {
            let Some((x, z)) = pos[c] else { continue };
            for (dx, dz) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (ux, uz) = (x + dx, z + dz);
                let nc = (uz.rem_euclid(n as i64) as usize) * n + ux.rem_euclid(n as i64) as usize;
                if !land[nc] {
                    continue;
                }
                match pos[nc] {
                    None => {
                        pos[nc] = Some((ux, uz));
                        stack.push(nc);
                    }
                    Some(p) if p != (ux, uz) => wraps[label[nc] as usize] = true,
                    Some(_) => {}
                }
            }
        }
    }
    wraps.iter().filter(|&&w| w).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stages::tectonics::history::{EventKind, PresentFields};

    /// A world history of n x n 4.8 km cells holding `land` as continental
    /// crust with a sharp coast, one plate that travelled `travel` widths and
    /// `collisions` collisions.
    fn world_of(n: usize, land: &[bool], travel: f64, collisions: usize) -> WorldHistory {
        WorldHistory {
            n,
            cell_m: 4800.0,
            steps: 1,
            dispersal_steps: 0,
            t_end_myr: 1.0,
            crust_type: land
                .iter()
                .map(|&l| if l { CONTINENTAL } else { OCEANIC })
                .collect(),
            thickness: vec![0.0; n * n],
            age: vec![0.0; n * n],
            plate_id: vec![0; n * n],
            boundary_type: vec![0; n * n],
            continental_fraction: land.iter().map(|&l| f64::from(u8::from(l))).collect(),
            plate_travel: vec![travel],
            plate_continental: vec![true],
            collisions: vec![(0, 1); collisions],
            attractors: Vec::new(),
            compression: 1.0,
            rifted: Vec::new(),
            events: Vec::new(),
            reused_episodes: 0,
            event_id: vec![0; n * n],
            orogeny_type: vec![0; n * n],
            features: Vec::new(),
            hotspot_tracks: Vec::new(),
            plumes: Vec::new(),
            relict_seeded_km2: 0.0,
            present: PresentFields::quiet(n * n),
            margins: Vec::new(),
            mantle: None,
            plate_motion: Vec::new(),
            stall_samples: Vec::new(),
            motion_windows: Vec::new(),
            stall_onsets: Vec::new(),
            history: crate::stages::tectonics::HistoryParams::default(),
            overlap: crate::stages::tectonics::history::OverlapBudget::default(),
            contact_diag: None,
            supercontinent_centre: (0.0, 0.0),
            dispersal_centres: vec![(0.0, 0.0)],
            convergence_start: None,
            slab_stall: None,
            present_pairs: Vec::new(),
            late: None,
        }
    }

    fn sq(v: f64) -> f64 {
        v * v
    }

    fn world_mask(n: usize, inside: impl Fn(f64, f64) -> bool) -> Vec<bool> {
        (0..n * n)
            .map(|c| inside((c % n) as f64 + 0.5, (c / n) as f64 + 0.5))
            .collect()
    }

    #[test]
    fn the_outline_gate_scores_a_disc_and_a_square_as_blobs() {
        let n = 256;
        let disc = world_mask(n, |x, z| sq(x - 128.0) + sq(z - 128.0) < 60.0 * 60.0);
        let gate = world_gate(&world_of(n, &disc, 1.2, 1));
        assert_eq!(gate.continents.len(), 1);
        let c = gate.continents[0].compactness;
        assert!((c - 1.0).abs() < 0.05, "disc compactness {c}");
        assert!(gate.median_transition_cells <= GATE_TRANSITION_CELLS);
        assert!(!gate.passes(), "a disc is a blob");
        let square = world_mask(n, |x, z| {
            (x - 128.0).abs() < 50.0 && (z - 128.0).abs() < 50.0
        });
        let c = world_gate(&world_of(n, &square, 1.2, 1)).continents[0].compactness;
        assert!((c - 0.785).abs() < 0.03, "square compactness {c}");
    }

    #[test]
    fn the_outline_gate_passes_a_ragged_coast_and_fills_inland_seas() {
        let n = 256;
        // A disc with a deeply ragged rim: radius 40 to 80 cells over 12 lobes.
        let ragged = |x: f64, z: f64| {
            let (dx, dz) = (x - 128.0, z - 128.0);
            let angle = libm::atan2(dz, dx);
            (dx * dx + dz * dz).sqrt() < 60.0 + 20.0 * libm::sin(12.0 * angle)
        };
        let land = world_mask(n, ragged);
        let gate = world_gate(&world_of(n, &land, 1.2, 1));
        let c = gate.continents[0].compactness;
        assert!(c < GATE_COMPACTNESS_MEDIAN, "ragged compactness {c}");
        assert!(gate.passes());
        assert!(!world_gate(&world_of(n, &land, 0.9, 1)).passes(), "travel");
        assert!(
            !world_gate(&world_of(n, &land, 1.2, 0)).passes(),
            "collision"
        );
        // A lake inside the disc does not lower its score.
        let lake = world_mask(n, |x, z| {
            let disc = sq(x - 128.0) + sq(z - 128.0) < 60.0 * 60.0;
            disc && sq(x - 128.0) + sq(z - 128.0) >= 20.0 * 20.0
        });
        let c = world_gate(&world_of(n, &lake, 1.2, 1)).continents[0].compactness;
        assert!((c - 1.0).abs() < 0.05, "lake disc compactness {c}");
    }

    #[test]
    fn a_band_around_the_torus_touches_itself_and_a_seam_crosser_does_not() {
        let n = 128;
        let band = world_mask(n, |_, z| (40.0..60.0).contains(&z));
        let gate = world_gate(&world_of(n, &band, 1.2, 1));
        assert_eq!(gate.self_touching, 1);
        let crosser = world_mask(n, |x, z| {
            (x < 20.0 || x > 108.0) && (40.0..60.0).contains(&z)
        });
        assert_eq!(world_gate(&world_of(n, &crosser, 1.2, 1)).self_touching, 0);
    }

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
    fn belt_field(id: u8) -> (Vec<f32>, Vec<f32>, Vec<u16>) {
        let mut uplift = vec![0.0f32; 16 * 16];
        let mut event_id = vec![0u16; 16 * 16];
        for z in 2..12 {
            for x in 4..8 {
                uplift[z * 16 + x] = 500.0;
                event_id[z * 16 + x] = u16::from(id);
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
        let stats = basics(&height, &orogeny, &age, w, h, sea, 400.0);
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

    // U16 statistics on hand-built grids.

    /// A north-south ridge on a 41 x 41 grid of 400 m cells, sea at 0: from a
    /// 2500 m crest at x 20 it falls 100 m per cell (slope 0.25) to 1000 m at
    /// 15 cells out, then 25 m per cell (0.0625). Every cell is young orogenic
    /// land except column 30, which is not orogenic.
    fn ridge() -> (Vec<f32>, Vec<bool>) {
        let n: usize = 41;
        let height: Vec<f32> = (0..n * n)
            .map(|i| {
                let d = (i % n).abs_diff(20) as f32;
                if d <= 15.0 {
                    2500.0 - 100.0 * d
                } else {
                    1000.0 - 25.0 * (d - 15.0)
                }
            })
            .collect();
        let young = (0..n * n).map(|i| i % n != 30).collect();
        (height, young)
    }

    #[test]
    fn slope_classes_split_foothill_flank_and_crest_by_height_and_summit() {
        let (height, young) = ridge();
        let ex = 25.0 / 7.0;
        let s = slope_classes(&height, &young, 41, 41, 0.0, 400.0, ex);
        // Rows 1..40 have a gradient: 39 per column. Foothill: below 1000 m,
        // columns 1-4 and 36-39. Crest: within 150 m of the highest height
        // within 2 km, columns 19-21. Flank: columns 5-18 and 22-35 less the
        // non-orogenic column 30.
        assert_eq!(s.foothill.cells, 8 * 39, "{s:?}");
        assert_eq!(s.crest.cells, 3 * 39, "{s:?}");
        assert_eq!(s.flank.cells, 27 * 39, "{s:?}");
        let deg = |m: f64| libm::atan(m).to_degrees();
        assert!((s.foothill.median_deg - deg(0.0625)).abs() < 1e-9, "{s:?}");
        assert!((s.flank.median_deg - deg(0.25)).abs() < 1e-9, "{s:?}");
        // Crest: 0 at the crest line, 0.25 on its two sides.
        assert!((s.crest.median_deg - deg(0.25)).abs() < 1e-9, "{s:?}");
        // In blocks the slope is steepened by the exaggeration.
        assert!(
            (s.flank.median_block_deg - deg(0.25 * ex)).abs() < 1e-9,
            "{s:?}"
        );
        assert_eq!(s.exaggeration, ex);
    }

    #[test]
    fn young_orogenic_land_takes_the_younger_of_orogeny_and_deformation_age() {
        let codes = [0, 1, 2, 3, 4, 5, 6, 2];
        let orogeny_age = [0.0, 0.0, 300.0, 0.0, 0.0, 0.0, 0.0, 300.0];
        let deform_age = [0.0, 50.0, 0.0, 0.0, 0.0, 9.0, 0.0, 20.0];
        let young = young_orogenic(&codes, &orogeny_age, &deform_age);
        // Rift (3), strike-slip (4) and no orogeny are not orogenic; the old arc
        // reactivated at deformation age 0 is young, the one at 20 Myr is not.
        assert_eq!(young, [false, true, true, false, false, true, true, false]);
    }

    /// A mask of the cells of an n x n grid that `inside` holds.
    fn mask(n: usize, inside: impl Fn(usize, usize) -> bool) -> Vec<bool> {
        (0..n * n).map(|i| inside(i % n, i / n)).collect()
    }

    #[test]
    fn band_width_is_euclidean_across_a_band() {
        let n = 21;
        // 5 rows across the whole grid: exact.
        let w = band_width(&mask(n, |_, z| (8..13).contains(&z)), n, 400.0);
        assert_eq!((w.median_m, w.max_m), (2000.0, 2000.0), "{w:?}");
        assert_eq!(w.cells, 5 * n);
        assert_eq!(w.widest_cell, (0, 10), "{w:?}");
        // 4 rows: one cell short.
        let w = band_width(&mask(n, |_, z| (8..12).contains(&z)), n, 400.0);
        assert_eq!(w.median_m, 1200.0, "{w:?}");
        // A diagonal band 5 cells wide along x is 5 / sqrt(2) cells wide
        // across: the Euclidean width is within a fifth of a cell of it, where
        // a chessboard distance would give 3 cells and a city-block one 5.
        let w = band_width(&mask(n, |x, z| x.abs_diff(z) <= 2), n, 400.0);
        let across = 5.0 / std::f64::consts::SQRT_2 * 400.0;
        assert!((w.median_m - across).abs() < 0.2 * 400.0, "{w:?}");
        // A 9-row band with a 1-cell spur of 4 cells off it: the spur's
        // medial cells weigh by their own cells, so the median stays the band's.
        let w = band_width(
            &mask(n, |x, z| {
                (2..11).contains(&z) || (x == 10 && (11..15).contains(&z))
            }),
            n,
            400.0,
        );
        assert_eq!((w.median_m, w.max_m), (3600.0, 3600.0), "{w:?}");
        // No cells: zero width.
        let w = band_width(&vec![false; n * n], n, 400.0);
        assert_eq!((w.cells, w.medial_cells, w.median_m), (0, 0, 0.0));
    }

    #[test]
    fn area_counts_cells_and_the_part_below_sea() {
        let height = [10.0, -5.0, -5.0, 20.0];
        let a = area(&[true, true, false, true], &height, 0.0, 400.0);
        assert_eq!(a.cells, 3);
        assert!((a.km2 - 0.48).abs() < 1e-12, "{a:?}");
        assert!((a.below_sea_km2 - 0.16).abs() < 1e-12, "{a:?}");
    }

    /// Plate-history layers of a straight margin on a 20 x 20 grid of 4 km
    /// cells: a trench down column 2 (rows 0-9 shortening, 10-14 neutral, 15-19
    /// extending) on oceanic plate 0, continental plate 1 from column 3. Row z
    /// of the shortening rows carries z x 10 km of shortening and an active
    /// wedge with crust 2 km above normal from column 4 to 4 + z / 2.
    struct Margin {
        crust_type: Vec<u8>,
        plate_id: Vec<u8>,
        boundary_type: Vec<u8>,
        trench_depth: Vec<f64>,
        regime: Vec<u8>,
        shortening_km: Vec<f64>,
        wedge_position: Vec<f64>,
        thickness: Vec<f64>,
    }

    const MARGIN_N: usize = 20;
    const MARGIN_BASE_M: f64 = 35_000.0;

    fn margin() -> Margin {
        let n = MARGIN_N;
        let at = |f: &dyn Fn(usize, usize) -> f64| -> Vec<f64> {
            (0..n * n).map(|i| f(i % n, i / n)).collect()
        };
        let code = |f: &dyn Fn(usize, usize) -> u8| -> Vec<u8> {
            (0..n * n).map(|i| f(i % n, i / n)).collect()
        };
        let in_wedge = |x: usize, z: usize| z < 10 && (4..=4 + z / 2).contains(&x);
        Margin {
            crust_type: code(&|x, _| if x >= 3 { CONTINENTAL } else { OCEANIC }),
            plate_id: code(&|x, _| u8::from(x >= 3)),
            boundary_type: code(&|x, _| if x == 2 { CONVERGENT } else { 0 }),
            trench_depth: at(&|x, _| if x == 2 { 1000.0 } else { 0.0 }),
            regime: code(&|x, z| match (x, z) {
                (2, 0..10) => REGIME_SHORTENING,
                (2, 10..15) => REGIME_NEUTRAL,
                (2, _) => REGIME_EXTENDING,
                _ => 0,
            }),
            shortening_km: at(&|x, z| {
                if x >= 3 && z < 10 {
                    z as f64 * 10.0
                } else {
                    0.0
                }
            }),
            wedge_position: at(&|x, z| if in_wedge(x, z) { 0.5 } else { 0.0 }),
            thickness: at(&|x, z| MARGIN_BASE_M + if in_wedge(x, z) { 2000.0 } else { 0.0 }),
        }
    }

    fn grid(m: &Margin) -> MarginGrid<'_> {
        MarginGrid {
            n: MARGIN_N,
            cell_m: 4000.0,
            crust_type: &m.crust_type,
            plate_id: &m.plate_id,
            boundary_type: &m.boundary_type,
            trench_depth: &m.trench_depth,
            regime: &m.regime,
            shortening_km: &m.shortening_km,
            wedge_position: &m.wedge_position,
            thickness: &m.thickness,
        }
    }

    #[test]
    fn regime_share_counts_active_trench_cells_by_regime() {
        let mut m = margin();
        // A convergent continental cell is not trench.
        m.crust_type[5 * MARGIN_N + 2] = CONTINENTAL;
        let r = regime_share(&grid(&m));
        assert_eq!(r.cells, [9, 5, 5]);
        assert_eq!(r.cell_m, 4000.0);
    }

    #[test]
    fn wedge_width_is_split_at_the_median_shortening() {
        let m = margin();
        let reach = WedgeReach {
            inner_m: 8000.0,
            cap_m: 32_000.0,
            base_m: MARGIN_BASE_M,
        };
        let s = wedge_shortening(&grid(&m), &reach);
        // Ten shortening trench cells, each backed by its own row; widths
        // (z / 2) x 4 km behind the arc-side edge 2 cells from the trench.
        assert_eq!(s.segments, 10, "{s:?}");
        assert_eq!(s.with_wedge, 8, "{s:?}");
        assert_eq!(s.median_shortening_km, 50.0, "{s:?}");
        assert!((s.low_width_km - 3.2).abs() < 1e-9, "{s:?}");
        assert!((s.high_width_km - 12.8).abs() < 1e-9, "{s:?}");
        // A wedge cell of the trench's own plate or beyond the cap counts for
        // nothing.
        let mut far = margin();
        for z in 0..10 {
            for x in 12..MARGIN_N {
                far.wedge_position[z * MARGIN_N + x] = 0.5;
                far.thickness[z * MARGIN_N + x] = MARGIN_BASE_M + 2000.0;
            }
        }
        assert_eq!(wedge_shortening(&grid(&far), &reach), s);
    }

    /// A 512 x 512 continent of 400 m cells (204.8 km) with a 40 km wide belt
    /// of +10 km crust from x 200, an oceanic strip west of x 40, and rift
    /// cells: back-arc ones (continental, extending) and others that are not.
    #[test]
    fn foreland_and_back_arc_areas_follow_their_filters() {
        let (n, mpc) = (512, 400.0);
        let p = CrustParams::default();
        let base_m = f64::from(p.reference_thickness_m);
        let belt = |x: usize| (200..300).contains(&x);
        let mut r = Rasters {
            w: n,
            h: n,
            sea: 0.0,
            height: vec![100.0; n * n],
            elevation: vec![100.0; n * n],
            low_cause: vec![0; n * n],
            uplift_rate: vec![0.0; n * n],
            thickness: (0..n * n)
                .map(|i| (base_m + if belt(i % n) { 10_000.0 } else { 0.0 }) as f32)
                .collect(),
            event_id: vec![0; n * n],
            orogeny_type: (0..n * n)
                .map(|i| if belt(i % n) { 1 } else { 0 })
                .collect(),
            orogeny_age: vec![0.0; n * n],
            crust_type: (0..n * n)
                .map(|i| if i % n < 40 { OCEANIC } else { CONTINENTAL })
                .collect(),
            crust_age: vec![1000.0; n * n],
            deform_age: vec![1000.0; n * n],
            regime: vec![0; n * n],
            wedge_position: vec![0.0; n * n],
            shortening_km: vec![0.0; n * n],
            fold_dir: vec![0.0; n * n],
            belt_pos: vec![0.0; n * n],
            fold_relief: vec![0.0; n * n],
            metres_per_cell: mpc,
            blocks_per_cell: 16,
        };
        // Back-arc: 3 continental extending rift cells, one of them below sea.
        // Not back-arc: a rift cell with no regime, an extending oceanic rift
        // cell, an extending cell that is not a rift.
        for (x, z, code, regime) in [
            (100, 10, RIFT, REGIME_EXTENDING),
            (101, 10, RIFT, REGIME_EXTENDING),
            (102, 10, RIFT, REGIME_EXTENDING),
            (103, 10, RIFT, 0),
            (10, 10, RIFT, REGIME_EXTENDING),
            (104, 10, 0, REGIME_EXTENDING),
        ] {
            r.orogeny_type[z * n + x] = code;
            r.regime[z * n + x] = regime;
        }
        r.height[10 * n + 102] = -20.0;
        let m = margin();
        let reach = WedgeReach {
            inner_m: 8000.0,
            cap_m: 32_000.0,
            base_m: MARGIN_BASE_M,
        };
        let interior = InteriorReach {
            base_m: 35_000.0,
            margin_m: 34_000.0,
        };
        let s = statistics(
            &r,
            &p,
            &grid(&m),
            &reach,
            &ReliefParams::default(),
            0.4,
            &interior,
        );
        assert_eq!(s.back_arc.cells, 3, "{:?}", s.back_arc);
        assert!((s.back_arc.below_sea_km2 - 0.16).abs() < 1e-9);

        // The moat flanks the belt on continental crust only, and is the
        // flexure's correction below -FORELAND_MIN_M there.
        assert!(s.foreland.cells > 0, "{:?}", s.foreland);
        let flex = flexure_of(
            &FlexureInputs {
                crust_type: &r.crust_type,
                thickness: &r.thickness,
                crust_age: &r.crust_age,
                orogeny_type: &r.orogeny_type,
                orogeny_age: &r.orogeny_age,
                deform_age: &r.deform_age,
                upper_plate_regime: &r.regime,
            },
            n,
            mpc,
            &p,
        );
        let deep = |i: usize| flex.correction[i] < -FORELAND_MIN_M;
        let oceanic_deep = (0..n * n).filter(|&i| i % n < 40 && deep(i)).count();
        assert_eq!(
            s.foreland.cells,
            (0..n * n).filter(|&i| deep(i)).count() - oceanic_deep
        );
        let in_belt = (0..n * n).filter(|&i| belt(i % n) && deep(i)).count();
        assert!(
            in_belt * 10 < s.foreland.cells,
            "{in_belt} of {} moat cells under the belt",
            s.foreland.cells
        );
        assert!(s.foreland_width.median_m > 0.0, "{:?}", s.foreland_width);
        assert_eq!(s.peak_orogeny, 0);
        assert_eq!(s.regimes.cells, [10, 5, 5]);
    }

    // U20 statistics and the build-top check on hand-built grids.

    #[test]
    fn build_top_fails_on_one_clamped_cell_and_passes_without() {
        let column = ColumnSettings::default();
        let (w, sea) = (8, 10.0_f32);
        // 1968.2 x 5 m above sea is surface y 63 + 1968 = 2031, the build top
        // (a metre over the exact 1968 blocks, clear of f32 rounding).
        let mut height = vec![1000.0_f32; w * w];
        height[3 * w + 5] = sea + 9841.0;
        let check = build_top(&height, w, sea, &column);
        assert!(!check.passed, "{check:?}");
        assert!(
            check
                .detail
                .starts_with("1 cells at or above the build top y 2031"),
            "{check:?}"
        );
        assert!(
            check
                .detail
                .ends_with("highest unclamped surface y 2031 at (5, 3)"),
            "{check:?}"
        );
        // Two metres lower is y 2030: nothing is clamped.
        height[3 * w + 5] = sea + 9839.0;
        let check = build_top(&height, w, sea, &column);
        assert!(check.passed, "{check:?}");
        assert!(check.detail.starts_with("0 cells"), "{check:?}");
        assert!(check.detail.contains("y 2030 at (5, 3)"), "{check:?}");
    }

    /// A 200 x 40 grid of 400 m young collision cells with fold strike along
    /// z (transects run along rows). Columns 40.. are the outer band (belt
    /// position 0.8), with layout 0.25 cos(2 pi x / 30): crests 12 km apart,
    /// 400 m crest to trough at the default 800 m fold amplitude. Rows the
    /// filter must leave out carry 20-cell (8 km) folds: core cells (belt
    /// position 0.2) west of column 40, rows 30..35 of 60 Myr crust, rows
    /// 35.. whose band is only 60 cells (24 km) long.
    #[test]
    fn fold_band_measures_crest_spacing_and_relief_in_the_outer_band_only() {
        let (w, h, mpc) = (200, 40, 400.0);
        let mut l = (
            vec![COLLISION; w * h],
            vec![0.0_f32; w * h],
            vec![0.8_f32; w * h],
            vec![90.0_f32; w * h],
            vec![0.0_f32; w * h],
        );
        let wave = |x: usize, cells: f64| {
            (0.25 * libm::cos(2.0 * std::f64::consts::PI * x as f64 / cells)) as f32
        };
        for z in 0..h {
            for x in 0..w {
                let i = z * w + x;
                l.4[i] = wave(x, 30.0);
                if x < 40 {
                    l.2[i] = 0.2;
                    l.4[i] = wave(x, 20.0);
                }
                if (30..35).contains(&z) {
                    l.1[i] = 60.0;
                    l.4[i] = wave(x, 20.0);
                }
                if z >= 35 {
                    l.4[i] = wave(x, 20.0);
                    if x >= 100 {
                        l.0[i] = 0;
                    }
                }
            }
        }
        let layers = FoldLayers {
            orogeny_type: &l.0,
            orogeny_age: &l.1,
            belt_pos: &l.2,
            fold_dir: &l.3,
            fold_relief: &l.4,
        };
        let f = fold_band(&layers, w, h, mpc, &ReliefParams::default(), 0.4);
        // Rows 0..30: 160 band cells, every 5th a start.
        assert_eq!(f.transects, 30 * 160 / 5, "{f:?}");
        assert_eq!(
            (f.spacing_m.p10, f.spacing_m.p50, f.spacing_m.max),
            (12_000.0, 12_000.0, 12_000.0),
            "{f:?}"
        );
        // Crests stand 400 m above the troughs either side (a few at a run's
        // end, whose trough the run cuts off, stand lower).
        assert!((f.relief_m.p50 - 400.0).abs() < 1e-3, "{f:?}");
        assert!((f.relief_m.max - 400.0).abs() < 1e-3, "{f:?}");
        // Folds of older crust count at the relief stage's age factor: with
        // the whole band at 140 Myr (one e-folding) relief scales by 1/e.
        let old = vec![140.0_f32; w * h];
        let aged = fold_band(
            &FoldLayers {
                orogeny_age: &old,
                ..layers
            },
            w,
            h,
            mpc,
            &ReliefParams::default(),
            0.4,
        );
        assert_eq!(aged.transects, 0, "140 Myr is not young: {aged:?}");
        let p = ReliefParams {
            fold_age_decay_myr: 40.0,
            ..ReliefParams::default()
        };
        let at_40 = vec![40.0_f32; w * h];
        let decayed = fold_band(
            &FoldLayers {
                orogeny_age: &at_40,
                ..layers
            },
            w,
            h,
            mpc,
            &p,
            0.4,
        );
        let factor = libm::exp(-1.0);
        assert!(
            (decayed.relief_m.p50 - 400.0 * factor).abs() < 1e-3,
            "{decayed:?}"
        );
    }

    #[test]
    fn boundary_jump_counts_pairs_at_orogen_edges_on_land() {
        // 12 x 6, sea 0: a code-6 belt at 1000 m for x < 6, plain at 500 m
        // beyond, water in row 5.
        let (w, h) = (12, 6);
        let orogeny: Vec<u8> = (0..w * h).map(|i| if i % w < 6 { 6 } else { 0 }).collect();
        let elevation: Vec<f32> = (0..w * h)
            .map(|i| match (i % w, i / w) {
                (_, 5) => -100.0,
                (x, _) if x < 6 => 1000.0,
                _ => 500.0,
            })
            .collect();
        // No correction: nothing added.
        let flat = boundary_jump(&elevation, &elevation, &orogeny, w, h, 0.0);
        assert_eq!(flat.added_m.max, 0.0, "{flat:?}");
        // Boundary cells are columns 5 and 6 on rows 0..5; pairs touching
        // them: (4,5), (5,6), (6,7) along rows and the vertical pairs in
        // columns 5 and 6 (4 per column): 3 x 5 + 2 x 4 = 23.
        assert_eq!(flat.added_m.count, 23, "{flat:?}");
        // A 20 m step added at the boundary counts; one added between columns
        // 9 and 10, away from it, does not.
        let mut surface = elevation.clone();
        for z in 0..5 {
            for x in 6..w {
                surface[z * w + x] -= 20.0;
            }
            for x in 10..w {
                surface[z * w + x] -= 30.0;
            }
        }
        let j = boundary_jump(&elevation, &surface, &orogeny, w, h, 0.0);
        assert_eq!(j.added_m.count, 23, "{j:?}");
        assert_eq!(j.added_m.max, 20.0, "{j:?}");
        // Five of the 23 pairs are the (5,6) step.
        assert_eq!(j.added_m.p90, 20.0, "{j:?}");
        assert_eq!(j.added_m.p50, 0.0, "{j:?}");
    }

    /// A 4 x 4 continent whose cells each fail one clause of the
    /// sustained-shortening interior filter, except those named passing.
    #[test]
    fn interiors_follow_their_filter() {
        let n = 4;
        let mut r = Rasters {
            w: n,
            h: n,
            sea: 100.0,
            height: vec![3100.0; n * n],
            elevation: vec![0.0; n * n],
            low_cause: vec![0; n * n],
            uplift_rate: vec![0.0; n * n],
            thickness: vec![60_000.0; n * n],
            event_id: vec![0; n * n],
            orogeny_type: vec![6; n * n],
            orogeny_age: vec![0.0; n * n],
            crust_type: vec![CONTINENTAL; n * n],
            crust_age: vec![0.0; n * n],
            deform_age: vec![0.0; n * n],
            regime: vec![REGIME_SHORTENING; n * n],
            wedge_position: vec![0.3; n * n],
            shortening_km: vec![400.0; n * n],
            fold_dir: vec![0.0; n * n],
            belt_pos: vec![0.0; n * n],
            fold_relief: vec![0.0; n * n],
            metres_per_cell: 400.0,
            blocks_per_cell: 16,
        };
        // Passing cells: 0 (retro-arc), 1 (arc), 2 (terrane), 3 (old arc
        // reactivated: deformation age 0), 4 (wedge position 0.5).
        r.orogeny_type[1] = 2;
        r.orogeny_type[2] = 5;
        r.orogeny_age[3] = 80.0;
        r.wedge_position[4] = 0.5;
        // Failing cells, one clause each.
        r.crust_type[5] = OCEANIC;
        r.regime[6] = REGIME_NEUTRAL;
        r.wedge_position[7] = 0.0;
        r.wedge_position[8] = 0.6;
        r.orogeny_type[9] = 1;
        r.orogeny_type[10] = 0;
        r.orogeny_age[11] = 10.0;
        r.deform_age[11] = 2.0;
        r.shortening_km[12] = 299.0;
        r.regime[13] = REGIME_EXTENDING;
        r.orogeny_type[14] = 3;
        r.crust_type[15] = OCEANIC;
        for (i, t) in [
            (0, 55_000.0),
            (1, 57_000.0),
            (2, 59_000.0),
            (3, 61_000.0),
            (4, 70_000.0),
        ] {
            r.thickness[i] = t;
            r.height[i] = 100.0 + (t - 52_000.0) / 2.0;
        }
        let reach = |margin_m: f64| InteriorReach {
            base_m: 35_000.0,
            margin_m,
        };
        let s = interiors(&r, &reach(0.0));
        assert_eq!(s.thickness_m.count, 5, "{s:?}");
        assert_eq!(
            (s.thickness_m.p10, s.thickness_m.p50, s.thickness_m.max),
            (55_000.0, 59_000.0, 70_000.0),
            "{s:?}"
        );
        // Surface is above sea level.
        assert_eq!(
            (s.surface_m.p10, s.surface_m.max),
            (1500.0, 9000.0),
            "{s:?}"
        );
        // Two cells (800 m) clear of oceanic cells 5 (1, 1) and 15 (3, 3):
        // of the passing cells only cell 3 (3, 0), sqrt 5 cells away.
        let s = interiors(&r, &reach(800.0));
        assert_eq!(
            (s.thickness_m.count, s.thickness_m.max),
            (1, 61_000.0),
            "{s:?}"
        );
        // Crust thinner than normal is a margin too: cell 5 now fails no
        // clause and stands 2.83 cells from the thin cell 15, cells 0-4
        // stand 3-4.2 cells from it, and cell 15 is a margin itself.
        r.crust_type[5] = CONTINENTAL;
        r.crust_type[15] = CONTINENTAL;
        r.thickness[15] = 30_000.0;
        let s = interiors(&r, &reach(800.0));
        assert_eq!(s.thickness_m.count, 6, "{s:?}");
    }

    #[test]
    fn spread_takes_nearest_rank_percentiles() {
        let mut v: Vec<f64> = (1..=11).rev().map(f64::from).collect();
        let s = spread(&mut v);
        assert_eq!(
            (s.count, s.p10, s.p50, s.p90, s.max),
            (11, 2.0, 6.0, 10.0, 11.0)
        );
        assert_eq!(spread(&mut []), Spread::default());
    }
}
