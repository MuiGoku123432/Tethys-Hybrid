//! The broad pass: the whole playable world, plus an apron, at the broad cell
//! (800 m by default), built after whole-world tectonics and the cut. It owns
//! everything non-local, so regions can read it instead of reaching past
//! their margins:
//!
//! - Crust over the whole broad grid at once: isostasy on the sampled
//!   thickness and seafloor age, flexure from a periodic solve on the coarse
//!   4.8 km domain grid, trenches, swell, open sea (the water connected to the
//!   border band), shelves and slopes, the border taper, and the island
//!   edifices of the history's volcanoes.
//! - The zone depth of every cell (an exact distance with no cap) and two
//!   per-event tables, both in metres: each band's half-width for uplift and
//!   each belt's oldest smoothing width for relief. Belts wider than twice a
//!   region's margin are common on the world, so no window could measure
//!   these itself.
//! - Uplift and relief at the broad cell, run tile by tile with a margin of
//!   `TILE_MARGIN_CELLS`, which covers their widest reach, reading the zone
//!   depth and the tables. Every window sum is exact and every noise site is
//!   keyed by the world salt at world positions, so the tiles agree with a
//!   computation over the whole grid bit for bit.
//!
//! Tectonic samples are taken where needed and never persisted. The broad
//! layers are stored as tiles of `mapfile::TILE_CELLS`, and the tables as
//! world sidecars.

use serde::de::DeserializeOwned;

use crate::mapfile::{self, DType, Header, Layer, LayerData, MapFile, WorldTile};
use crate::params::{COARSE_CELL_BLOCKS, Overrides, ParamError, WORLD_METRES_PER_BLOCK};
use crate::pipeline::{
    BROAD_APRON_CELLS, BroadSpec, EngineError, LayerSpec, Sidecar, Stage, WorldDirs, WorldSpec,
    WorldStageKey, world_key, write_sidecar,
};
use crate::stages::crust::{
    self, BroadCrustInputs, CrustParams, Edifice, WorldFlexureInputs, WorldGrid,
};
use crate::stages::region::{REGION_CODE_VERSION, REGION_STAGE};
use crate::stages::relief::{self, ReliefInputs, ReliefParams};
use crate::stages::tectonics::features::FeatureKind;
use crate::stages::tectonics::history::{CONTINENTAL, PresentFields, RETRO_ARC_CODE, WorldHistory};
use crate::stages::tectonics::{
    HISTORY_CODE_VERSION, PHYSICAL_CODE_VERSION, WORLD_CODE_VERSION, WorldSampler,
    axial_components, code_keys,
};
use crate::stages::uplift::{self, CellFrame, UpliftInputs, UpliftParams, Zones};
use crate::torus;
use crate::world::belts::{self, BELTS_CODE_VERSION, BeltParams, Body};
use crate::world::cut::{CUT_CODE_VERSION, Crop};
use crate::world::erodibility::{self, ClassSource, ErodibilityParams, Rule};
use crate::world::relief_cap::{self, Floor, RELIEF_CAP_CODE_VERSION, ReliefCapParams};
use crate::world::residual::{self, ResidualParams, Switch};
use crate::world::rifts::{self, RIFTS_CODE_VERSION, RiftParams};
use crate::world::seas::{SEAS_CODE_VERSION, SeaParams};
use crate::world::uplift_epochs::{UPLIFT_SIDECAR, UpliftEpochs};
use crate::{ENGINE_VERSION, grid::WindowSums};

/// Code version of the broad pass, its stage entry in the world key. It
/// changes when broad tiles or tables change for the same inputs.
pub const BROAD_CODE_VERSION: u32 = 12;
/// Name of the broad pass in the world key and in its tiles' headers.
pub const BROAD_STAGE: &str = "broad";
/// Names of the per-event table sidecars: each band's half-width (uplift) and
/// each belt's oldest smoothing width (relief), little-endian f64 metres.
pub const BAND_WIDTHS_SIDECAR: &str = "band_widths";
pub const OLDEST_WIDTHS_SIDECAR: &str = "oldest_widths";
/// Margin of the windows uplift and relief run on, in broad cells (102 km at
/// 800 m): more than relief's widest reach, the regional base plus the age
/// smoothing (about 90 km), and uplift's (at most 20 km).
pub const TILE_MARGIN_CELLS: usize = 128;

/// The broad layers stored in each tile, in order.
pub const BROAD_LAYERS: &[LayerSpec] = &[
    LayerSpec {
        name: "elevation",
        units: "m",
        meaning: "broad crust elevation (isostasy, periodic flexure, seafloor age, trenches, \
                  swell, coast roughness, shelf and slope, border band taper, island edifices) \
                  relative to the sea-level datum",
        valid: (-11_000.0, 9000.0),
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "low_cause",
        units: "code: 0 none, 1 thin crust, 2 foreland basin, 3 rift, 4 inland sea",
        meaning: "cause of an enclosed below-sea patch; an enclosed patch of at least \
                  10,000 km2 that no other cause explains is an inland sea kept at its depth",
        valid: (0.0, 4.0),
        dtype: DType::U8,
        signed: false,
    },
    LayerSpec {
        name: "zone_depth_m",
        units: "m",
        meaning: "depth of the cell inside its uplift zone, an exact distance to the zone's \
                  edge over the whole broad grid",
        valid: (0.0, 1.0e8),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "height",
        units: "m",
        meaning: "broad surface: the elevation with uplift's fold structure, relief's age \
                  smoothing and detail noise at the broad cell",
        valid: (-11_000.0, 12_000.0),
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "base_elevation",
        units: "m",
        meaning: "broad crust elevation before the island edifices are drawn, which regions \
                  draw again at their own cell",
        valid: (-11_000.0, 9000.0),
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "plateau",
        units: "1",
        meaning: "plateau strength, two kinds. Platform plateaus: the share of its shortfall \
                  to the target plateau top (1.5 to 2 km, varying with the seed) that the broad \
                  crust lifts the ground by at the cell (inland of the coast, away from \
                  convergent boundaries, where the low-frequency selector picks); where \
                  flat-lying sediment cover was lifted (the Phase 3 hint for flat strata and \
                  canyons). Back-arc plateau interiors: one minus the fold taper on retro-arc \
                  cells (orogeny code 6, folded rock) more than 50 km inside a wide belt, \
                  where fold ridges fade to nothing by 100 km; orogeny_type tells the two \
                  kinds apart. Both are pure functions of existing fields, so they can be \
                  recomputed",
        valid: (0.0, 1.0),
        dtype: DType::F32,
        signed: false,
    },
];

/// The resolved parameters of the stages the broad pass runs, with their
/// canonical bytes (crust, uplift and relief sections, in that order).
#[derive(Debug, Clone)]
pub struct BroadParams {
    pub crust: CrustParams,
    pub uplift: UpliftParams,
    pub relief: ReliefParams,
    pub bytes: Vec<u8>,
    /// The world-only `seas` section (plan 02.6-11, `world::seas`): how the
    /// broad pass draws inland seas. Not a per-tile section: `resolve` leaves
    /// it legacy and `world::WorldConfig::resolve` sets it.
    pub seas: SeaParams,
    /// Its canonical bytes when it is not legacy, else empty: hashed into
    /// the world key (the `broad_seas` stage) and the broad tiles' parameter
    /// hash only then, so legacy keys and files stay.
    pub seas_bytes: Vec<u8>,
    /// Whether the broad pass keeps the uplift stage's `uplift_rate`,
    /// `erodibility` and `fabric` and writes them as the `uplift_epochs`
    /// sidecar (plan 02.7-01). Not hashed: it adds a file and changes no
    /// byte of the others. `resolve` leaves it off and
    /// `world::WorldConfig::resolve` sets it off the legacy history.
    pub keep_uplift: bool,
    /// The world-only `erodibility` section (plan 02.7-04,
    /// `world::erodibility`): which erodibility the kept uplift carries,
    /// the uplift stage's own (legacy) or the classes. Not hashed: it changes
    /// only the `uplift_epochs` sidecar, which no key covers. `resolve`
    /// leaves it legacy and `world::WorldConfig::resolve` sets it.
    pub erodibility: ErodibilityParams,
    /// The world-only `uplift_residual` section (plan 02.7-05,
    /// `world::residual`): the young-collision closing-rate residual on the
    /// kept rate, off by default. Not hashed: it changes only the
    /// `uplift_epochs` sidecar. `resolve` leaves it off and
    /// `world::WorldConfig::resolve` sets it.
    pub residual: ResidualParams,
    /// The world-only `belts` section (plan 02.7-05, `world::belts`): how the
    /// belt bodies are made. `resolve` leaves it legacy and
    /// `world::WorldConfig::resolve` sets it.
    pub belts: BeltParams,
    /// Its canonical bytes when it is not legacy, else empty: hashed into the
    /// world key (the `broad_belts` stage) and the broad tiles' parameter
    /// hash only then, so legacy keys and files stay.
    pub belts_bytes: Vec<u8>,
    /// The world-only relief cap (plan 02.7-06, `world::relief_cap`): the
    /// `relief.cap*` fields. `resolve` leaves it legacy and
    /// `world::WorldConfig::resolve` sets it.
    pub relief_cap: ReliefCapParams,
    /// Its canonical bytes when the cap is on, else empty: hashed into the
    /// world key (the `broad_relief_cap` stage) and the broad tiles'
    /// parameter hash only then.
    pub relief_cap_bytes: Vec<u8>,
    /// The world-only `rifts` section (plan 02.7-07, `world::rifts`): how
    /// rift floors are drawn. `resolve` leaves it legacy and
    /// `world::WorldConfig::resolve` sets it.
    pub rifts: RiftParams,
    /// Its canonical bytes when it is not legacy, else empty: hashed into
    /// the world key (the `broad_rifts` stage) and the broad tiles'
    /// parameter hash only then.
    pub rifts_bytes: Vec<u8>,
}

impl BroadParams {
    /// Resolves and validates the `crust`, `uplift` and `relief` sections of
    /// `overrides` by each stage's own rules.
    pub fn resolve(overrides: &Overrides) -> Result<BroadParams, ParamError> {
        fn section<T: DeserializeOwned>(
            stage: &dyn Stage,
            overrides: &Overrides,
            bytes: &mut Vec<u8>,
        ) -> Result<T, ParamError> {
            let canonical = stage.resolve_params(overrides.section(stage.name()))?;
            bytes.extend_from_slice(&(canonical.len() as u64).to_le_bytes());
            bytes.extend_from_slice(&canonical);
            serde_json::from_slice(&canonical).map_err(|e| ParamError {
                field: stage.name().to_owned(),
                message: format!("bad resolved parameters: {e}"),
            })
        }
        let mut bytes = Vec::new();
        Ok(BroadParams {
            crust: section(&crust::Crust, overrides, &mut bytes)?,
            uplift: section(&uplift::Uplift, overrides, &mut bytes)?,
            relief: section(&relief::Relief, overrides, &mut bytes)?,
            bytes,
            seas: SeaParams::default(),
            seas_bytes: Vec::new(),
            keep_uplift: false,
            erodibility: ErodibilityParams::default(),
            residual: ResidualParams::default(),
            belts: BeltParams::default(),
            belts_bytes: Vec::new(),
            relief_cap: ReliefCapParams::default(),
            relief_cap_bytes: Vec::new(),
            rifts: RiftParams::default(),
            rifts_bytes: Vec::new(),
        })
    }
}

impl Default for BroadParams {
    fn default() -> Self {
        BroadParams::resolve(&Overrides::default()).expect("defaults are valid")
    }
}

/// The broad world: its grid and layers (row-major over the whole broad grid,
/// apron included) and the per-event tables.
pub struct Broad {
    pub spec: BroadSpec,
    pub elevation: Vec<f32>,
    pub low_cause: Vec<u8>,
    pub zone_depth_m: Vec<f32>,
    pub height: Vec<f32>,
    /// The elevation before the island edifices are drawn.
    pub base_elevation: Vec<f32>,
    /// The platform-plateau strength of each cell, 0 to 1 (see the `plateau`
    /// layer spec).
    pub plateau: Vec<f32>,
    /// Half-width of each uplift band in metres, by `zone_slot`.
    pub band_widths_m: Vec<f64>,
    /// Smoothing width of each belt's oldest land cell in metres, by event id.
    pub oldest_widths_m: Vec<f64>,
    /// The uplift stage's rate, erodibility and fabric over the whole broad
    /// grid, when `BroadParams::keep_uplift` asks for them.
    pub uplift: Option<UpliftEpochs>,
    /// Width of each collision belt's body in km, by event id, when
    /// `belts.body` built one (plan 02.7-05); empty under the legacy body
    /// and on a world read back from its files (not persisted).
    pub body_widths_km: Vec<f64>,
    /// The coarse crust thickness the broad crust floated, m (n x n on the
    /// wrapped domain), when `belts.body` spread it; empty under the legacy
    /// body (the history's present thickness) and on a world read back from
    /// its files (not persisted).
    pub body_thickness_m: Vec<f64>,
    /// The relief cap's floor level (plan 02.7-06), when `relief.cap` is on:
    /// written and read back as the `relief_cap_floor` sidecar; the regions
    /// cap against it.
    pub relief_cap_floor: Option<Floor>,
    /// The height the cap removed from each broad cell, m, when it ran in
    /// this creation; empty otherwise and on a world read back (not
    /// persisted).
    pub relief_cap_removed: Vec<f32>,
}

/// Runs the broad pass of `world` from its history `h` and crop.
pub fn broad_pass(
    world: &WorldSpec,
    h: &WorldHistory,
    crop: &Crop,
    p: &BroadParams,
) -> Result<Broad, EngineError> {
    // Relief holds several scratch grids per worker. Subdivide large stored
    // tiles for calculation; each core still reads the full smoothing margin.
    let tile_cells = (mapfile::TILE_CELLS as usize).min(512);
    broad_pass_tiled(world, h, crop, p, tile_cells)
}

/// `broad_pass` with uplift and relief run on tiles of `tile_cells`.
/// `usize::MAX` runs them over the whole grid, which the tiles must match bit for bit.
pub fn broad_pass_tiled(
    world: &WorldSpec,
    h: &WorldHistory,
    crop: &Crop,
    p: &BroadParams,
    tile_cells: usize,
) -> Result<Broad, EngineError> {
    let spec = world.broad();
    let cells = spec.cells as usize;
    let mpc = WORLD_METRES_PER_BLOCK * spec.cell_blocks as f64;
    let grid = WorldGrid {
        salt: world.salt,
        cells,
        metres_per_cell: mpc,
        origin_m: spec.origin as f64 * WORLD_METRES_PER_BLOCK,
    };
    let sampler = WorldSampler::new(
        h.n,
        world.salt,
        crop.offset_blocks,
        world.geometry.domain_blocks,
    );
    let at = Positions::new(&spec);
    let present = &h.present;
    // Plan 02.7-05: the belt bodies (`world::belts`). Under the legacy body
    // the crust is the history's present thickness, bit for bit.
    let started = crate::timing::now();
    let body_thickness_m = match p.belts.body {
        Body::Legacy => Vec::new(),
        Body::Sheet => belts::spread(h, &p.belts).map_err(|message| EngineError::Stage {
            stage: BROAD_STAGE,
            message,
        })?,
    };
    let thickness: &[f64] = if body_thickness_m.is_empty() {
        &present.thickness
    } else {
        &body_thickness_m
    };
    let body_widths_km = if body_thickness_m.is_empty() {
        Vec::new()
    } else {
        belts::body_widths_km(h, thickness, f64::from(p.crust.reference_thickness_m))
    };
    crate::timing::lap("broad: belt bodies (sheet)", started);

    // The coarse flexure, solved over the wrapped domain.
    let started = crate::timing::now();
    let correction = crust::world_flexural_correction(
        &WorldFlexureInputs {
            continental: &h.continental_fraction,
            thickness,
            crust_age: &h.age,
            orogeny_type: &present.orogeny_type,
            orogeny_age: &present.orogeny_age,
            deform_age: &present.deform_age,
            upper_plate_regime: &present.upper_plate_regime,
        },
        h.n,
        h.cell_m,
        &p.crust,
    )
    .ok_or_else(|| EngineError::Stage {
        stage: BROAD_STAGE,
        message: format!("world domain of {} coarse cells is not 2-3-5 smooth", h.n),
    })?;
    crate::timing::lap("broad: world flexure", started);

    let started = crate::timing::now();
    let whole = Window::whole(cells);
    let keys = code_keys(&h.crust_type, &present.orogeny_type, &present.event_id);
    let code = sample_codes(&sampler, &keys, &at, whole);
    drop(keys);
    let codes = |field: &[u8]| code.iter().map(|&c| field[c as usize]).collect::<Vec<u8>>();
    let crust_type = codes(&h.crust_type);
    let orogeny = codes(&present.orogeny_type);
    let event: Vec<u16> = code.iter().map(|&c| present.event_id[c as usize]).collect();
    let orogeny_age = sample(&sampler, &at, whole, &present.orogeny_age);
    let taper: Vec<f32> = map_cells(whole, |x, z| {
        crop.taper(world.geometry.playable_blocks, at.x(x), at.z(z)) as f32
    });
    // Plan 02.7-07: under `rifts.floor = stretch`, the stretching model's
    // change to the rift floors on the domain, sampled as the trench depth.
    let rift_floor = p.rifts.stretches().then(|| {
        let field = rifts::floor_field(h, thickness);
        (sample(&sampler, &at, whole, &field), p.rifts.fill_myr)
    });
    // Plan 02.7-08: under `rifts.shoulders = on`, the rift shoulders and
    // their matching rate, sampled the same way; the rate faded by the border
    // band as the height is.
    let (rift_shoulder, shoulder_rate) = if p.rifts.has_shoulders() {
        let shoulders_started = crate::timing::now();
        let field = rifts::shoulder_field(h, &p.rifts, world.salt);
        crate::timing::lap("broad: rift shoulders (field)", shoulders_started);
        let mut rate = sample(&sampler, &at, whole, &field.rate_m_myr);
        for (r, &fade) in rate.iter_mut().zip(&taper) {
            *r *= 1.0 - fade;
        }
        (
            Some(sample(&sampler, &at, whole, &field.height_m)),
            Some(rate),
        )
    } else {
        (None, None)
    };

    let (mut elevation, low_cause, mut plateau) = {
        let boundary = codes(&h.boundary_type);
        drop(code);
        // The continental share, thickness and seafloor age come from smoothed
        // world fields, not the codes: one pass keeps only what the crust reads.
        let crust = world_crust(&h.crust_type, thickness, &h.age, h.n);
        let [share, thickness, crust_age] = map_layers(&at, whole, |x, z| {
            let [sdf, continental, oceanic, age] = sampler.continuous_fields(
                [
                    &crust.sdf,
                    &crust.thickness_cont,
                    &crust.thickness_ocean,
                    &crust.age_ocean,
                ],
                x,
                z,
            );
            let share = (0.5 - sdf * h.cell_m / WORLD_TYPE_RAMP_M).clamp(0.0, 1.0);
            let blend = share * continental + (1.0 - share) * oceanic;
            [share as f32, blend as f32, age as f32]
        });
        drop(crust);
        let [trench_depth, correction] =
            sample_fields(&sampler, &at, whole, [&present.trench_depth, &correction]);
        let dynamic_topography = present
            .dynamic_topography_m
            .as_ref()
            .map(|field| sample(&sampler, &at, whole, field));
        let hotspot_sink = present
            .hotspot_sink_m
            .as_ref()
            .map(|field| sample(&sampler, &at, whole, field));
        let inputs = BroadCrustInputs {
            share,
            thickness,
            crust_age,
            orogeny_type: &orogeny,
            orogeny_age: &orogeny_age,
            trench_depth,
            boundary_type: boundary,
            correction,
            dynamic_topography,
            hotspot_sink,
            taper: &taper,
            rift_floor,
            rift_shoulder,
        };
        crust::broad_crust(inputs, &grid, &p.crust, p.seas.inland_floor())
    };
    let hi = spec.origin + i64::from(spec.cells) * spec.cell_blocks;
    let edifices = edifices(world, h, crop, (spec.origin as f64, hi as f64));
    let base_elevation = elevation.clone();
    crust::draw_edifices(&mut elevation, &grid, &edifices, &taper);
    drop(taper);
    crate::timing::lap("broad: sampling, crust and edifices", started);

    let started = crate::timing::now();
    let wedge = sample(&sampler, &at, whole, &present.wedge_position);
    let (zone_depth_m, band_widths_m) =
        uplift::world_zones(&orogeny, &orogeny_age, &wedge, &event, cells, mpc);
    // Back-arc plateau interiors count as plateau where their folds fade.
    for ((strength, &code), &depth) in plateau.iter_mut().zip(&orogeny).zip(&zone_depth_m) {
        *strength = strength.max(1.0 - retro_arc_fold_taper(code, depth));
    }
    let deform_age = sample(&sampler, &at, whole, &present.deform_age);
    let oldest_widths_m = relief::oldest_widths(
        &elevation,
        &orogeny,
        &orogeny_age,
        &deform_age,
        &wedge,
        &event,
        (cells, cells),
        0.0,
        &p.relief,
    );

    let whole_layers = WholeLayers {
        crust_type: &crust_type,
        orogeny: &orogeny,
        event: &event,
        orogeny_age: &orogeny_age,
        wedge: &wedge,
        deform_age: &deform_age,
        elevation: &elevation,
        low_cause: &low_cause,
        zone_depth_m: &zone_depth_m,
    };
    let tables = Tables {
        band_widths_m: &band_widths_m,
        oldest_widths_m: &oldest_widths_m,
    };
    let (fold_cos, fold_sin) = axial_components(&present.fold_dir);
    let ctx = TileCtx {
        world,
        present,
        fold_cos,
        fold_sin,
        sampler: &sampler,
        at: &at,
        whole: &whole_layers,
        tables: &tables,
        cells,
        mpc,
        p,
    };
    crate::timing::lap("broad: zones and belt widths", started);
    let started = crate::timing::now();
    let (mut height, kept) = run_tiles(&ctx, tile_cells);
    crate::timing::lap("broad: uplift and relief tiles", started);
    // Plan 02.7-06: local relief above the body capped on the whole grid
    // (the body's reach is past the tiles' margin), against the floor level
    // the regions read back.
    let started = crate::timing::now();
    let (relief_cap_floor, relief_cap_removed) = if p.relief_cap.is_legacy() {
        (None, Vec::new())
    } else {
        let floor = relief_cap::floor_of(&height, cells, mpc, 0.0, &p.relief_cap);
        let removed = relief_cap::cap_broad(&mut height, cells, &floor, 0.0, &p.relief_cap);
        (Some(floor), removed)
    };
    crate::timing::lap("broad: relief cap", started);
    let started = crate::timing::now();
    // Plan 02.7-04: under `erodibility.rule=classes` the kept erodibility is
    // the classes, computed from the stage's own (legacy) field, rate and
    // fabric; under `legacy` it is the stage's field, untouched.
    let uplift = kept.map(|mut planes| {
        if p.erodibility.rule == Rule::Classes {
            let src = ClassSource {
                present,
                hn: h.n,
                spec: &spec,
                domain_blocks: world.geometry.domain_blocks,
                offset_blocks: crop.offset_blocks,
                band_widths_m: &band_widths_m,
                zone_depth_m: &zone_depth_m,
                low_cause: &low_cause,
                uplift: &p.uplift,
            };
            let classes = erodibility::classes_over(
                &src,
                [&planes[0], &planes[1], &planes[2]],
                &p.erodibility,
            );
            planes[1] = classes.k;
        }
        // Plan 02.7-05: the young-collision residual raises the kept rate on
        // the belts still in contact, each spread over its own width.
        if p.residual.collision == Switch::On {
            let belts = residual::belt_residuals(h, &p.residual, &|id| {
                residual::width_km(&body_widths_km, &band_widths_m, id)
            });
            residual::apply(&mut planes[0], &orogeny, &event, &belts);
        }
        // Plan 02.7-08: the rift shoulders' rate, where it is the larger.
        if let Some(rate) = &shoulder_rate {
            rifts::raise_rate(&mut planes[0], rate);
        }
        UpliftEpochs::active(&spec, planes)
    });
    crate::timing::lap("broad: kept uplift (classes, residual)", started);
    Ok(Broad {
        spec,
        elevation,
        low_cause,
        zone_depth_m,
        height,
        base_elevation,
        plateau,
        band_widths_m,
        oldest_widths_m,
        uplift,
        body_widths_km,
        body_thickness_m,
        relief_cap_floor,
        relief_cap_removed,
    })
}

/// Playable-block positions of cell centres along each axis of a grid whose
/// cell (0, 0) starts at block `origin` (x, z).
pub(crate) struct Positions {
    origin: (f64, f64),
    cell: f64,
}

impl Positions {
    fn new(spec: &BroadSpec) -> Positions {
        Positions::window((spec.origin, spec.origin), spec.cell_blocks)
    }

    /// A grid of `cell`-block cells whose north-west corner is block `origin`.
    pub(crate) fn window(origin: (i64, i64), cell: i64) -> Positions {
        Positions {
            origin: (origin.0 as f64, origin.1 as f64),
            cell: cell as f64,
        }
    }

    pub(crate) fn x(&self, i: usize) -> f64 {
        self.origin.0 + (i as f64 + 0.5) * self.cell
    }

    pub(crate) fn z(&self, j: usize) -> f64 {
        self.origin.1 + (j as f64 + 0.5) * self.cell
    }
}

/// A rectangle of a grid, `x0..x1` by `z0..z1` cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Window {
    pub x0: usize,
    pub x1: usize,
    pub z0: usize,
    pub z1: usize,
}

impl Window {
    fn whole(cells: usize) -> Window {
        Window {
            x0: 0,
            x1: cells,
            z0: 0,
            z1: cells,
        }
    }

    pub(crate) fn w(&self) -> usize {
        self.x1 - self.x0
    }

    pub(crate) fn h(&self) -> usize {
        self.z1 - self.z0
    }
}

/// `f(x, z)` at every cell of `win` (broad-grid indices), row-major, with rows
/// split across threads.
pub(crate) fn map_cells<T: Copy + Default + Send>(
    win: Window,
    f: impl Fn(usize, usize) -> T + Sync,
) -> Vec<T> {
    let mut out = vec![T::default(); win.h() * win.w()];
    crate::par::fill_runs(
        &mut out,
        win.w(),
        || (),
        |_, z, row| {
            for (x, cell) in row.iter_mut().enumerate() {
                *cell = f(win.x0 + x, win.z0 + z);
            }
        },
    );
    out
}

pub(crate) fn sample(
    sampler: &WorldSampler,
    at: &Positions,
    win: Window,
    field: &[f64],
) -> Vec<f32> {
    map_cells(win, |x, z| {
        sampler.continuous(field, at.x(x), at.z(z)) as f32
    })
}

/// Sample several continuous layers into their final grids, sharing the warp
/// and spline taps per cell. Workers borrow disjoint rows of each output.
pub(crate) fn sample_fields<const N: usize>(
    sampler: &WorldSampler,
    at: &Positions,
    win: Window,
    fields: [&[f64]; N],
) -> [Vec<f32>; N] {
    map_layers(at, win, |x, z| {
        sampler.continuous_fields(fields, x, z).map(|v| v as f32)
    })
}

/// Write each cell's results straight into the separate layer grids.
fn map_layers<const N: usize>(
    at: &Positions,
    win: Window,
    values_at: impl Fn(f64, f64) -> [f32; N] + Sync,
) -> [Vec<f32>; N] {
    let width = win.w();
    let mut outputs = std::array::from_fn(|_| vec![0.0; width * win.h()]);
    if width == 0 {
        return outputs;
    }
    let mut layers = outputs.each_mut().map(|grid| grid.chunks_exact_mut(width));
    let mut rows: Vec<_> = (0..win.h())
        .map(|_| {
            layers
                .each_mut()
                .map(|layer| layer.next().expect("one row per layer"))
        })
        .collect();
    crate::par::fill_runs(
        &mut rows,
        1,
        || (),
        |_, j, row| {
            let z = at.z(win.z0 + j);
            for i in 0..width {
                let values = values_at(at.x(win.x0 + i), z);
                for (dest, value) in row[0].iter_mut().zip(values) {
                    dest[i] = value;
                }
            }
        },
    );
    outputs
}

/// Number of binomial passes over the world crust fields before the B-spline
/// samples them. One pass (standard deviation 0.71 coarse cells, 3.4 km)
/// rounds the cell staircase of the history into the B-spline and keeps a
/// 3-cell (14 km) isthmus as land; two passes drown it. More passes round
/// coasts further and move them inland where they are narrow.
const WORLD_CRUST_SMOOTH_PASSES: usize = 1;
/// Width in metres of the ramp from oceanic to continental share across the
/// smoothed outline. It is the width of the square box the broad crust averaged
/// the nearest crust code over before ((2 x 5 + 1) cells of 800 m), so a
/// straight coast keeps its place; a wider ramp blurs coasts into slopes, a
/// narrower one brings the staircase back.
const WORLD_TYPE_RAMP_M: f64 = 8_800.0;

/// The history's crust as smooth fields on the world grid (row-major, `n` a
/// side): the signed distance to the continental outline in cells (negative
/// inland, 0 at the edge between a continental and an oceanic cell) and the
/// thickness and seafloor age of each crust type, each type extended into the
/// other from its nearest cell so no value of one type leaks into the other's
/// field near a coast.
struct WorldCrust {
    sdf: Vec<f64>,
    thickness_cont: Vec<f64>,
    thickness_ocean: Vec<f64>,
    age_ocean: Vec<f64>,
}

/// The history's land above sea level on its coarse wrapped domain (phase
/// 02.6, analysis only; DEC-P25-07 counts a continent as land above sea
/// level for the cut): the structural elevation of every coarse cell
/// (`crust::structural_elevation_m`, the first step of the broad pass, on the
/// same smoothed crust fields and the same world flexure, read at the cell
/// centres instead of sampled at the broad cell) above 0 m. No swell, coast
/// roughness, border band, enclosed-water fill or shelf, so it is a coarse
/// proxy of the broad coastline, defined on the whole torus. `None` when the
/// domain is not 2-3-5 smooth (the flexure solve needs it).
pub fn domain_land_above_sea(h: &WorldHistory, p: &CrustParams) -> Option<Vec<bool>> {
    domain_structural_elevation_m(h, p).map(|e| e.iter().map(|&m| m > 0.0).collect())
}

/// The coarse structural elevation, metres, behind
/// [`domain_land_above_sea`] (land is above 0 m): analysis only, for the
/// plateau line. `None` when the domain is not 2-3-5 smooth.
pub fn domain_structural_elevation_m(h: &WorldHistory, p: &CrustParams) -> Option<Vec<f64>> {
    domain_structural_elevation_with(h, p, &h.present.thickness)
}

/// [`domain_structural_elevation_m`] on the crust `thickness` (m, n x n) in
/// place of the history's present thickness (plan 02.7-05: the belt bodies).
pub fn domain_structural_elevation_with(
    h: &WorldHistory,
    p: &CrustParams,
    thickness: &[f64],
) -> Option<Vec<f64>> {
    let present = &h.present;
    let correction = crust::world_flexural_correction(
        &WorldFlexureInputs {
            continental: &h.continental_fraction,
            thickness,
            crust_age: &h.age,
            orogeny_type: &present.orogeny_type,
            orogeny_age: &present.orogeny_age,
            deform_age: &present.deform_age,
            upper_plate_regime: &present.upper_plate_regime,
        },
        h.n,
        h.cell_m,
        p,
    )?;
    let crust = world_crust(&h.crust_type, thickness, &h.age, h.n);
    Some(
        (0..h.n * h.n)
            .map(|c| {
                let share = (0.5 - crust.sdf[c] * h.cell_m / WORLD_TYPE_RAMP_M).clamp(0.0, 1.0);
                let thickness =
                    share * crust.thickness_cont[c] + (1.0 - share) * crust.thickness_ocean[c];
                crust::structural_elevation_m(
                    share,
                    thickness,
                    crust.age_ocean[c],
                    correction[c],
                    present.dynamic_topography_m.as_ref().map(|d| d[c]),
                    present.hotspot_sink_m.as_ref().map(|s| s[c]),
                    present.trench_depth[c],
                    p,
                )
            })
            .collect(),
    )
}

/// The steps from the history's crust thickness to the broad crust's
/// structural elevation on the coarse domain (plan 02.7-05's body audit,
/// analysis only), each in metres: `raw`, Airy isostasy on the history's own
/// thickness and continental fraction cell by cell, before any smoothing;
/// `smoothed`, the same rule on the smoothed world crust fields the broad
/// pass samples ([`WORLD_CRUST_SMOOTH_PASSES`] binomial passes, the type
/// ramp), still without flexure; `flexed`, with the world flexure added
/// ([`domain_structural_elevation_m`]). Dynamic topography, the hotspot sink
/// and trenches enter all three alike, so the differences are the smoothing
/// and the flexure. `None` when the domain is not 2-3-5 smooth.
pub struct DomainBodySteps {
    pub raw: Vec<f64>,
    pub smoothed: Vec<f64>,
    pub flexed: Vec<f64>,
}

/// The [`DomainBodySteps`] of history `h` under `p` on the crust `thickness`
/// (m, n x n: the history's present thickness, or the belt bodies'
/// `Broad::body_thickness_m`).
pub fn domain_body_steps(
    h: &WorldHistory,
    p: &CrustParams,
    thickness: &[f64],
) -> Option<DomainBodySteps> {
    let present = &h.present;
    let flexed = domain_structural_elevation_with(h, p, thickness)?;
    let crust = world_crust(&h.crust_type, thickness, &h.age, h.n);
    let column = |c: usize, share: f64, thickness: f64, age: f64| {
        crust::structural_elevation_m(
            share,
            thickness,
            age,
            0.0,
            present.dynamic_topography_m.as_ref().map(|d| d[c]),
            present.hotspot_sink_m.as_ref().map(|s| s[c]),
            present.trench_depth[c],
            p,
        )
    };
    let raw = (0..h.n * h.n)
        .map(|c| {
            column(
                c,
                h.continental_fraction[c],
                thickness[c],
                crust.age_ocean[c],
            )
        })
        .collect();
    let smoothed = (0..h.n * h.n)
        .map(|c| {
            let share = (0.5 - crust.sdf[c] * h.cell_m / WORLD_TYPE_RAMP_M).clamp(0.0, 1.0);
            let thickness =
                share * crust.thickness_cont[c] + (1.0 - share) * crust.thickness_ocean[c];
            column(c, share, thickness, crust.age_ocean[c])
        })
        .collect();
    Some(DomainBodySteps {
        raw,
        smoothed,
        flexed,
    })
}

/// The `WorldCrust` of a history's crust type, thickness and seafloor age,
/// each field smoothed `WORLD_CRUST_SMOOTH_PASSES` times. Where the history has
/// no continent or no ocean the fields keep their own values and the distance
/// is plus or minus `n` cells.
fn world_crust(crust_type: &[u8], thickness: &[f64], age: &[f64], n: usize) -> WorldCrust {
    let continental: Vec<bool> = crust_type.iter().map(|&c| c == CONTINENTAL).collect();
    let oceanic: Vec<bool> = continental.iter().map(|&c| !c).collect();
    let (to_ocean, ocean_at) = torus::feature_transform(&oceanic, n);
    let (to_land, land_at) = torus::feature_transform(&continental, n);
    let (empty_land, empty_ocean) = (land_at[0] == usize::MAX, ocean_at[0] == usize::MAX);
    let sdf: Vec<f64> = (0..n * n)
        .map(|c| match (continental[c], empty_land, empty_ocean) {
            (_, true, _) => n as f64,
            (_, _, true) => -(n as f64),
            (true, _, _) => 0.5 - to_ocean[c],
            (false, _, _) => to_land[c] - 0.5,
        })
        .collect();
    // A field's value at each cell: its own where `own`, else the nearest cell
    // of the other kind's, if any.
    let extend = |field: &[f64], own: &[bool], nearest: &[usize]| -> Vec<f64> {
        (0..n * n)
            .map(|c| {
                if own[c] || nearest[c] == usize::MAX {
                    field[c]
                } else {
                    field[nearest[c]]
                }
            })
            .collect()
    };
    let smooth = |mut field: Vec<f64>| {
        for _ in 0..WORLD_CRUST_SMOOTH_PASSES {
            field = binomial_wrapped(&field, n);
        }
        field
    };
    WorldCrust {
        sdf: smooth(sdf),
        thickness_cont: smooth(extend(thickness, &continental, &land_at)),
        thickness_ocean: smooth(extend(thickness, &oceanic, &ocean_at)),
        age_ocean: smooth(extend(age, &oceanic, &ocean_at)),
    }
}

// note: the same 3 x 3 binomial pass as `report::smooth_wrapped` (private, and
// that file holds the U4 gate statistics). Second use; extract on a third.
/// One pass of the 3 x 3 binomial kernel (1 2 1 by 1 2 1, over 16) on the
/// torus, summed in a fixed order.
fn binomial_wrapped(field: &[f64], n: usize) -> Vec<f64> {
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

/// The coarse cell every code layer reads at each cell of `win` (the vote of
/// `WorldSampler::code_cell` over `keys`, from `code_keys`).
pub(crate) fn sample_codes(
    sampler: &WorldSampler,
    keys: &[u32],
    at: &Positions,
    win: Window,
) -> Vec<u32> {
    map_cells(win, |x, z| sampler.code_cell(keys, at.x(x), at.z(z)) as u32)
}

/// The values of `whole` (row-major over the `cells`-wide broad grid) inside
/// `win`.
fn cut<T: Copy>(whole: &[T], cells: usize, win: Window) -> Vec<T> {
    let mut out = Vec::with_capacity(win.w() * win.h());
    for z in win.z0..win.z1 {
        out.extend_from_slice(&whole[z * cells + win.x0..z * cells + win.x1]);
    }
    out
}

/// The island edifices of the history's present-day volcanoes that reach the
/// square of playable blocks `lo..hi` on both axes, in feature id order: each drawn at its present position in the
/// playable frame (the domain position less the crop offset, wrapped to the
/// copy nearest the playable square), with a basal radius of half its
/// diameter and its summit from its size and age (`crust::edifice_summit_m`).
/// A hotspot volcano over continental crust (its coarse cell's continental
/// fraction at least one half) builds no shield: a plume under a continent
/// leaves a volcanic field, not an island.
pub(crate) fn edifices(
    world: &WorldSpec,
    h: &WorldHistory,
    crop: &Crop,
    (lo, hi): (f64, f64),
) -> Vec<Edifice> {
    let domain = world.geometry.domain_blocks as f64;
    let playable = world.geometry.playable_blocks as f64;
    let cell = COARSE_CELL_BLOCKS as f64;
    let place = |at: f64, offset: i64| {
        let p = crate::torus::wrap_period(at * cell - offset as f64, domain);
        // The copy of the position nearest the playable square's centre.
        if p - 0.5 * playable > 0.5 * domain {
            p - domain
        } else {
            p
        }
    };
    let n = h.n;
    let continental = |at: (f64, f64)| {
        let cell = |v: f64| (v.floor() as usize).min(n - 1);
        h.continental_fraction[cell(at.1) * n + cell(at.0)] >= 0.5
    };
    h.features
        .iter()
        .filter(|f| !(f.kind == FeatureKind::Hotspot && continental(f.at)))
        .filter_map(|f| {
            let (x, z) = (
                place(f.at.0, crop.offset_blocks.0),
                place(f.at.1, crop.offset_blocks.1),
            );
            let radius_m = 500.0 * f.size_km;
            let reach = radius_m / WORLD_METRES_PER_BLOCK;
            let inside = |v: f64| v + reach > lo && v - reach < hi;
            (inside(x) && inside(z)).then(|| Edifice {
                x_m: x * WORLD_METRES_PER_BLOCK,
                z_m: z * WORLD_METRES_PER_BLOCK,
                radius_m,
                summit_m: crust::edifice_summit_m(f.size_km, h.t_end_myr - f.birth_myr),
            })
        })
        .collect()
}

/// The whole-grid layers the tiles cut their windows from.
struct WholeLayers<'a> {
    crust_type: &'a [u8],
    orogeny: &'a [u8],
    event: &'a [u16],
    orogeny_age: &'a [f32],
    wedge: &'a [f32],
    deform_age: &'a [f32],
    elevation: &'a [f32],
    low_cause: &'a [u8],
    zone_depth_m: &'a [f32],
}

/// Everything a tile of uplift and relief reads.
struct TileCtx<'a> {
    world: &'a WorldSpec,
    present: &'a PresentFields,
    /// Doubled-angle components of the coarse fold direction.
    fold_cos: Vec<f64>,
    fold_sin: Vec<f64>,
    sampler: &'a WorldSampler,
    at: &'a Positions,
    whole: &'a WholeLayers<'a>,
    tables: &'a Tables<'a>,
    cells: usize,
    mpc: f64,
    p: &'a BroadParams,
}

/// Most tiles computed at once: each holds a few hundred MB of working
/// fields, so this bounds the broad pass's peak memory.
const TILE_WORKERS: usize = 4;

/// Broad height over the whole grid, uplift and relief computed on tiles of
/// `tile_cells` (each with `TILE_MARGIN_CELLS` of margin, cut short at the
/// grid's edge) and cropped to their cores, up to `TILE_WORKERS` at once;
/// with `keep_uplift`, also the uplift rate, erodibility and fabric.
fn run_tiles(ctx: &TileCtx, tile_cells: usize) -> (Vec<f32>, Option<[Vec<f32>; 3]>) {
    let cells = ctx.cells;
    let side = cells.div_ceil(tile_cells.min(cells));
    let step = tile_cells.min(cells);
    let cores: Vec<Window> = (0..side * side)
        .map(|t| {
            let (tx, tz) = (t % side, t / side);
            Window {
                x0: tx * step,
                x1: ((tx + 1) * step).min(cells),
                z0: tz * step,
                z1: ((tz + 1) * step).min(cells),
            }
        })
        .collect();
    let workers = crate::par::threads()
        .clamp(1, TILE_WORKERS)
        .min(cores.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut done: Vec<(usize, TileOut)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let t = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(&core) = cores.get(t) else { break };
                        out.push((t, tile_height(ctx, core)));
                    }
                    out
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("a broad tile worker panicked"))
            .collect()
    });
    done.sort_by_key(|(t, _)| *t);
    let mut height = vec![0.0f32; cells * cells];
    let mut kept = ctx
        .p
        .keep_uplift
        .then(|| std::array::from_fn(|_| vec![0.0f32; cells * cells]));
    for (t, (part, part_kept)) in done {
        let core = cores[t];
        let paste = |whole: &mut [f32], part: &[f32]| {
            for (row, z) in (core.z0..core.z1).enumerate() {
                whole[z * cells + core.x0..z * cells + core.x1]
                    .copy_from_slice(&part[row * core.w()..(row + 1) * core.w()]);
            }
        };
        paste(&mut height, &part);
        if let (Some(kept), Some(part_kept)) = (kept.as_mut(), part_kept) {
            for (whole, part) in kept.iter_mut().zip(&part_kept) {
                paste(whole, part);
            }
        }
    }
    (height, kept)
}

/// A tile's height over its core and, with `keep_uplift`, its uplift rate,
/// erodibility and fabric.
type TileOut = (Vec<f32>, Option<[Vec<f32>; 3]>);

/// Uplift then relief over `core` and its margin, cropped to `core`.
fn tile_height(ctx: &TileCtx, core: Window) -> TileOut {
    let cells = ctx.cells;
    let m = TILE_MARGIN_CELLS;
    let win = Window {
        x0: core.x0.saturating_sub(m),
        x1: (core.x1 + m).min(cells),
        z0: core.z0.saturating_sub(m),
        z1: (core.z1 + m).min(cells),
    };
    let (s, at, wl) = (ctx.sampler, ctx.at, ctx.whole);
    let pf = ctx.present;
    let [
        strain,
        closing,
        shear,
        edge_dist,
        cover,
        belt_pos,
        belt_fill,
    ] = sample_fields(
        s,
        at,
        win,
        [
            &pf.strain,
            &pf.closing_rate,
            &pf.shear_rate,
            &pf.plate_edge_dist,
            &pf.cover_thickness,
            &pf.belt_pos,
            &pf.belt_fill,
        ],
    );
    let (cos, sin) = (&ctx.fold_cos[..], &ctx.fold_sin[..]);
    let layers = WindowLayers {
        crust_type: cut(wl.crust_type, cells, win),
        elevation: cut(wl.elevation, cells, win),
        low_cause: cut(wl.low_cause, cells, win),
        zone_depth_m: cut(wl.zone_depth_m, cells, win),
        event: cut(wl.event, cells, win),
        orogeny: cut(wl.orogeny, cells, win),
        orogeny_age: cut(wl.orogeny_age, cells, win),
        wedge: cut(wl.wedge, cells, win),
        deform_age: cut(wl.deform_age, cells, win),
        strain,
        fold: map_cells(win, |x, z| s.axial((cos, sin), at.x(x), at.z(z)) as f32),
        closing,
        shear,
        edge_dist,
        cover,
        belt_pos,
        belt_fill,
    };
    let frame = CellFrame {
        w: win.w(),
        h: win.h(),
        mpc: ctx.mpc,
        sea: 0.0,
        seed: ctx.world.salt,
        k: (0, 0),
        origin: (
            win.x0 as i64 - BROAD_APRON_CELLS,
            win.z0 as i64 - BROAD_APRON_CELLS,
        ),
        sums: WindowSums::Exact,
    };
    let (kept, _, height) = uplift_relief_kept(&layers, &frame, ctx.tables, ctx.p);
    let (ox, oz) = (core.x0 - win.x0, core.z0 - win.z0);
    let crop = |field: &[f32]| {
        let mut out = Vec::with_capacity(core.w() * core.h());
        for z in 0..core.h() {
            let row = (oz + z) * win.w() + ox;
            out.extend_from_slice(&field[row..row + core.w()]);
        }
        out
    };
    let kept = ctx
        .p
        .keep_uplift
        .then(|| [crop(&kept[0]), crop(&kept[1]), crop(&kept[2])]);
    (crop(&height), kept)
}

/// The layers uplift and relief read over one window of the world, one value
/// per cell of its frame: crust from the broad crust, codes and continuous
/// fields from the tectonics, and the zone depth in metres.
pub(crate) struct WindowLayers {
    pub crust_type: Vec<u8>,
    pub elevation: Vec<f32>,
    pub low_cause: Vec<u8>,
    pub zone_depth_m: Vec<f32>,
    pub event: Vec<u16>,
    pub orogeny: Vec<u8>,
    pub orogeny_age: Vec<f32>,
    pub wedge: Vec<f32>,
    pub deform_age: Vec<f32>,
    pub strain: Vec<f32>,
    pub fold: Vec<f32>,
    pub closing: Vec<f32>,
    pub shear: Vec<f32>,
    pub edge_dist: Vec<f32>,
    pub cover: Vec<f32>,
    pub belt_pos: Vec<f32>,
    pub belt_fill: Vec<f32>,
}

/// The world's per-event tables in metres: each uplift band's half-width (by
/// zone slot) and each belt's oldest smoothing width (by event id).
pub(crate) struct Tables<'a> {
    pub band_widths_m: &'a [f64],
    pub oldest_widths_m: &'a [f64],
}

/// Orogen-zone depth in metres (distance to the zone's edge) over which the
/// fold relief of a retro-arc cell fades: full folds within the first depth,
/// none beyond the second.
const RETRO_ARC_FOLD_TAPER_DEPTH_M: (f64, f64) = (50_000.0, 100_000.0);

/// How much of its fold relief a cell keeps, 0 to 1. Retro-arc cells (orogeny
/// code `RETRO_ARC_CODE`) deep inside a wide belt lose their fold ridges, so a
/// back-arc plateau reads flat between its fold-thrust flanks (the Altiplano
/// between the Western and Eastern Cordilleras; PLATEAU-RESEARCH Dossier #2).
/// Narrow belts, whose zone depth stays under 50 km, and every other code keep
/// their folds. It is smooth in the depth, so there is no step at a code
/// boundary.
pub(crate) fn retro_arc_fold_taper(code: u8, zone_depth_m: f32) -> f32 {
    if code != RETRO_ARC_CODE {
        return 1.0;
    }
    let (lo, hi) = RETRO_ARC_FOLD_TAPER_DEPTH_M;
    (1.0 - crate::noise::smoothstep((f64::from(zone_depth_m) - lo) / (hi - lo))) as f32
}

/// Uplift then relief over one window of the world at its frame's cell,
/// reading the zone depth and the per-event tables instead of measuring the
/// window: its fold relief and its height. The broad tiles and the regions
/// share it, so both run the same rules. The fold relief is tapered inside
/// wide retro-arc belts (`retro_arc_fold_taper`) before relief reads it.
pub(crate) fn uplift_relief(
    l: &WindowLayers,
    frame: &CellFrame,
    tables: &Tables,
    p: &BroadParams,
) -> (Vec<f32>, Vec<f32>) {
    let (_, fold_relief, height) = uplift_relief_kept(l, frame, tables, p);
    (fold_relief, height)
}

/// [`uplift_relief`] that also returns the uplift stage's other layers:
/// `uplift_rate`, `erodibility` and `fabric`, the fields the world path keeps
/// (plan 02.7-01). The same arithmetic in the same order.
fn uplift_relief_kept(
    l: &WindowLayers,
    frame: &CellFrame,
    tables: &Tables,
    p: &BroadParams,
) -> ([Vec<f32>; 3], Vec<f32>, Vec<f32>) {
    let mpc = frame.mpc;
    let zones = Zones {
        depth: l.zone_depth_m.iter().map(|&d| f64::from(d) / mpc).collect(),
        half: tables.band_widths_m.iter().map(|&w| w / mpc).collect(),
        events: tables.band_widths_m.len() / 2,
    };
    let inputs = UpliftInputs {
        crust_type: &l.crust_type,
        elevation: &l.elevation,
        low_cause: &l.low_cause,
        closing: &l.closing,
        shear: &l.shear,
        edge_dist: &l.edge_dist,
        event: &l.event,
        age: &l.orogeny_age,
        fold: &l.fold,
        strain: &l.strain,
        wedge_position: &l.wedge,
        cover: &l.cover,
        deform_age: &l.deform_age,
        belt_pos: &l.belt_pos,
        belt_fill: &l.belt_fill,
        orogeny: &l.orogeny,
    };
    let [rate, erodibility, fabric, mut fold_relief] =
        uplift::uplift_layers(&inputs, frame, Some(zones), &p.uplift);
    for ((fold, &code), &depth) in fold_relief.iter_mut().zip(&l.orogeny).zip(&l.zone_depth_m) {
        *fold *= retro_arc_fold_taper(code, depth);
    }
    let height = relief::relief_height(
        &ReliefInputs {
            elevation: &l.elevation,
            orogeny: &l.orogeny,
            orogeny_age: &l.orogeny_age,
            deform_age: &l.deform_age,
            wedge_position: &l.wedge,
            strain: &l.strain,
            fold_relief: &fold_relief,
            event: &l.event,
        },
        frame,
        Some(tables.oldest_widths_m),
        &p.relief,
    );
    ([rate, erodibility, fabric], fold_relief, height)
}

/// The world key of a world whose tectonics ran with parameter bytes
/// `tectonics` and `physical` (the canonical bytes of the `physical`
/// section) and whose broad pass and regions run with `p`: the world
/// tectonics, the physical engine, the cut, the broad pass and the region
/// pass, each with its code version and parameters (the regions run the broad
/// pass's uplift and relief parameters, so their entry carries none of its
/// own).
pub fn broad_world_key(
    world: &WorldSpec,
    world_map_bytes: &[u8],
    tectonics: &[u8],
    physical: &[u8],
    p: &BroadParams,
) -> [u8; 32] {
    broad_world_key_with_history(world, world_map_bytes, tectonics, physical, None, p)
}

/// [`broad_world_key`] with the canonical bytes of a non-legacy `history`
/// section, hashed as the `world_history` stage after `world_physical`;
/// `None` (the legacy section) leaves the stage out, so the key is the one
/// `broad_world_key` gives.
pub fn broad_world_key_with_history(
    world: &WorldSpec,
    world_map_bytes: &[u8],
    tectonics: &[u8],
    physical: &[u8],
    history: Option<&[u8]>,
    p: &BroadParams,
) -> [u8; 32] {
    broad_world_key_with_cut(
        world,
        world_map_bytes,
        tectonics,
        physical,
        history,
        None,
        p,
    )
}

/// [`broad_world_key_with_history`] with the canonical bytes of a non-legacy
/// `cut` section (plan 02.6-08) as the `cut` stage's parameters; `None` (the
/// legacy section) leaves them empty, so the key is the one
/// `broad_world_key_with_history` gives.
pub fn broad_world_key_with_cut(
    world: &WorldSpec,
    world_map_bytes: &[u8],
    tectonics: &[u8],
    physical: &[u8],
    history: Option<&[u8]>,
    cut: Option<&[u8]>,
    p: &BroadParams,
) -> [u8; 32] {
    let mut stages = vec![
        WorldStageKey {
            name: "world_tectonics",
            code_version: WORLD_CODE_VERSION,
            params: tectonics,
        },
        WorldStageKey {
            name: "world_physical",
            code_version: PHYSICAL_CODE_VERSION,
            params: physical,
        },
    ];
    if let Some(history) = history {
        stages.push(WorldStageKey {
            name: "world_history",
            code_version: HISTORY_CODE_VERSION,
            params: history,
        });
    }
    stages.extend([
        WorldStageKey {
            name: "cut",
            code_version: CUT_CODE_VERSION,
            params: cut.unwrap_or(&[]),
        },
        WorldStageKey {
            name: BROAD_STAGE,
            code_version: BROAD_CODE_VERSION,
            params: &p.bytes,
        },
        WorldStageKey {
            name: REGION_STAGE,
            code_version: REGION_CODE_VERSION,
            params: &[],
        },
    ]);
    // Plan 02.6-11: a non-legacy `seas` section, after the region stage so
    // every legacy key keeps its stage list.
    if !p.seas_bytes.is_empty() {
        stages.push(WorldStageKey {
            name: "broad_seas",
            code_version: SEAS_CODE_VERSION,
            params: &p.seas_bytes,
        });
    }
    // Plan 02.7-05: a non-legacy `belts` section, last, for the same reason.
    if !p.belts_bytes.is_empty() {
        stages.push(WorldStageKey {
            name: "broad_belts",
            code_version: BELTS_CODE_VERSION,
            params: &p.belts_bytes,
        });
    }
    // Plan 02.7-06: the relief cap when on, last, for the same reason.
    if !p.relief_cap_bytes.is_empty() {
        stages.push(WorldStageKey {
            name: "broad_relief_cap",
            code_version: RELIEF_CAP_CODE_VERSION,
            params: &p.relief_cap_bytes,
        });
    }
    // Plan 02.7-07: a non-legacy `rifts` section, last, for the same reason.
    if !p.rifts_bytes.is_empty() {
        stages.push(WorldStageKey {
            name: "broad_rifts",
            code_version: RIFTS_CODE_VERSION,
            params: &p.rifts_bytes,
        });
    }
    world_key(world.seed, &world.geometry, world_map_bytes, &stages)
}

/// A per-event table as a world sidecar: little-endian f64 metres.
fn table_sidecar(name: &str, key: [u8; 32], table: &[f64]) -> Sidecar {
    Sidecar {
        name: name.to_owned(),
        key,
        payload: table.iter().flat_map(|v| v.to_le_bytes()).collect(),
    }
}

/// Reads a per-event table back from its sidecar.
pub fn table_from_sidecar(sidecar: &Sidecar) -> Result<Vec<f64>, mapfile::MapFileError> {
    if !sidecar.payload.len().is_multiple_of(8) {
        return Err(mapfile::MapFileError::Truncated);
    }
    Ok(sidecar
        .payload
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| f64::from_le_bytes(*b))
        .collect())
}

/// What `write_broad` wrote: each tile's path and file hash in row-major tile
/// order, and each table sidecar's path and file hash.
pub struct BroadFiles {
    pub tiles: Vec<((u32, u32), std::path::PathBuf, [u8; 32])>,
    pub sidecars: Vec<(String, std::path::PathBuf, [u8; 32])>,
}

/// Writes the broad layers of `broad` as tiles under `dirs.broad` and its
/// tables and crop as sidecars under `dirs.world`, all keyed by the world
/// key `key`.
pub fn write_broad(
    dirs: &WorldDirs,
    key: &[u8; 32],
    world: &WorldSpec,
    crop: &Crop,
    broad: &Broad,
    p: &BroadParams,
) -> Result<BroadFiles, EngineError> {
    dirs.create()?;
    let mut sidecars = Vec::new();
    // Plan 02.7-06: the relief cap's floor level last, only when the cap is
    // on, so legacy worlds keep their sidecars and region keys.
    let cap_floor = broad.relief_cap_floor.as_ref().map(|f| f.sidecar(*key));
    for sidecar in [
        crop.sidecar(*key),
        table_sidecar(BAND_WIDTHS_SIDECAR, *key, &broad.band_widths_m),
        table_sidecar(OLDEST_WIDTHS_SIDECAR, *key, &broad.oldest_widths_m),
    ]
    .into_iter()
    .chain(cap_floor)
    {
        let path = dirs.sidecar_path(&sidecar.name, key);
        let file_hash = write_sidecar(&path, &sidecar)?;
        sidecars.push((sidecar.name, path, file_hash));
    }
    // Kept out of `sidecars`, which the region keys hash (`uplift_epochs`).
    if let Some(uplift) = &broad.uplift {
        write_sidecar(
            &dirs.sidecar_path(UPLIFT_SIDECAR, key),
            &uplift.sidecar(*key),
        )?;
    }
    let spec = &broad.spec;
    let layers = vec![
        Layer {
            name: BROAD_LAYERS[0].name.to_owned(),
            data: LayerData::F32(broad.elevation.clone()),
        },
        Layer {
            name: BROAD_LAYERS[1].name.to_owned(),
            data: LayerData::U8(broad.low_cause.clone()),
        },
        Layer {
            name: BROAD_LAYERS[2].name.to_owned(),
            data: LayerData::F32(broad.zone_depth_m.clone()),
        },
        Layer {
            name: BROAD_LAYERS[3].name.to_owned(),
            data: LayerData::F32(broad.height.clone()),
        },
        Layer {
            name: BROAD_LAYERS[4].name.to_owned(),
            data: LayerData::F32(broad.base_elevation.clone()),
        },
        Layer {
            name: BROAD_LAYERS[5].name.to_owned(),
            data: LayerData::F32(broad.plateau.clone()),
        },
    ];
    let param_hash = if p.seas_bytes.is_empty()
        && p.belts_bytes.is_empty()
        && p.relief_cap_bytes.is_empty()
        && p.rifts_bytes.is_empty()
    {
        *blake3::hash(&p.bytes).as_bytes()
    } else {
        let mut all = p.bytes.clone();
        all.extend_from_slice(&p.seas_bytes);
        all.extend_from_slice(&p.belts_bytes);
        all.extend_from_slice(&p.relief_cap_bytes);
        all.extend_from_slice(&p.rifts_bytes);
        *blake3::hash(&all).as_bytes()
    };
    let mut tiles = Vec::new();
    let side = spec.tiles_per_side();
    for tz in 0..side {
        for tx in 0..side {
            let (x0, z0, w, h) = mapfile::tile_rect(spec.cells, spec.cells, (tx, tz));
            let file = MapFile {
                header: Header {
                    schema_version: mapfile::WORLD_FILE_VERSION,
                    engine_version: ENGINE_VERSION.to_owned(),
                    stage: BROAD_STAGE.to_owned(),
                    stage_code_version: BROAD_CODE_VERSION,
                    seed: world.seed,
                    k: (0, 0),
                    metres_per_cell: WORLD_METRES_PER_BLOCK * spec.cell_blocks as f64,
                    origin_x: spec.origin + i64::from(x0) * spec.cell_blocks,
                    origin_z: spec.origin + i64::from(z0) * spec.cell_blocks,
                    width: w,
                    height: h,
                    param_hash,
                    cache_key: *key,
                    inputs: Vec::new(),
                    world: Some(WorldTile { index: (tx, tz) }),
                },
                layers: mapfile::cut_tile(&layers, spec.cells, spec.cells, (tx, tz)),
            };
            let path = dirs.broad_tile_path(BROAD_STAGE, (tx, tz), key);
            let file_hash = mapfile::write(&path, &file, BROAD_LAYERS)?;
            tiles.push(((tx, tz), path, file_hash));
        }
    }
    Ok(BroadFiles { tiles, sidecars })
}

#[cfg(test)]
mod tests {
    use super::*;

    const OCEANIC: u8 = 1;

    /// A world `n` a side: continental where `land(x, z)`, with the thickness
    /// and age of each type.
    fn world(n: usize, land: impl Fn(usize, usize) -> bool) -> (Vec<u8>, Vec<f64>, Vec<f64>) {
        let (mut kind, mut thickness, mut age) = (Vec::new(), Vec::new(), Vec::new());
        for z in 0..n {
            for x in 0..n {
                let l = land(x, z);
                kind.push(if l { CONTINENTAL } else { OCEANIC });
                thickness.push(if l { 36_000.0 } else { 7_000.0 });
                age.push(if l { 1_000.0 } else { 60.0 });
            }
        }
        (kind, thickness, age)
    }

    #[test]
    fn world_crust_keeps_a_straight_coast_and_extends_each_type() {
        let n = 48;
        // (a) A straight coast at x = 24.
        let (kind, thickness, age) = world(n, |x, _| x < 24);
        let crust = world_crust(&kind, &thickness, &age, n);
        for z in 0..n {
            assert!(crust.sdf[z * n + 23] < 0.0, "row {z}");
            assert!(crust.sdf[z * n + 24] > 0.0, "row {z}");
        }
        for c in 0..n * n {
            assert!((crust.thickness_cont[c] - 36_000.0).abs() < 1e-9);
            assert!((crust.thickness_ocean[c] - 7_000.0).abs() < 1e-9);
            assert!((crust.age_ocean[c] - 60.0).abs() < 1e-9);
        }

        // (b) A lone oceanic cell inside land still has continental thickness.
        let (kind, thickness, age) = world(n, |x, z| (x, z) != (20, 20));
        let crust = world_crust(&kind, &thickness, &age, n);
        assert!((crust.thickness_cont[20 * n + 20] - 36_000.0).abs() < 1e-9);

        // (c) With no ocean every field keeps its own value.
        let (kind, thickness, age) = world(n, |_, _| true);
        let crust = world_crust(&kind, &thickness, &age, n);
        for c in 0..n * n {
            assert!((crust.sdf[c] + n as f64).abs() < 1e-9);
            assert!((crust.thickness_cont[c] - thickness[c]).abs() < 1e-9);
            assert!((crust.thickness_ocean[c] - thickness[c]).abs() < 1e-9);
            assert!((crust.age_ocean[c] - age[c]).abs() < 1e-9);
        }
    }

    #[test]
    fn retro_arc_folds_fade_into_wide_belt_interiors_and_nothing_else_changes() {
        // Every other code keeps its folds at any depth.
        for code in (0..=7u8).filter(|&c| c != RETRO_ARC_CODE) {
            for depth in [0.0f32, 49_000.0, 75_000.0, 100_000.0, 400_000.0] {
                assert_eq!(retro_arc_fold_taper(code, depth), 1.0, "code {code}");
            }
        }
        // Retro-arc cells: full folds to 50 km, none from 100 km, never rising.
        assert_eq!(retro_arc_fold_taper(RETRO_ARC_CODE, 0.0), 1.0);
        assert_eq!(retro_arc_fold_taper(RETRO_ARC_CODE, 50_000.0), 1.0);
        assert_eq!(retro_arc_fold_taper(RETRO_ARC_CODE, 100_000.0), 0.0);
        assert_eq!(retro_arc_fold_taper(RETRO_ARC_CODE, 250_000.0), 0.0);
        let mut last = 1.0f32;
        for step in 0..=300 {
            let t = retro_arc_fold_taper(RETRO_ARC_CODE, step as f32 * 500.0);
            assert!((0.0..=1.0).contains(&t), "step {step}: {t}");
            assert!(t <= last, "step {step}: {t} rose above {last}");
            last = t;
        }
        let mid = retro_arc_fold_taper(RETRO_ARC_CODE, 75_000.0);
        assert!(mid > 0.4 && mid < 0.6, "mid {mid}");
        // A fold scaled by a taper of zero is exactly zero, which relief skips.
        assert_eq!(
            1234.5f32 * retro_arc_fold_taper(RETRO_ARC_CODE, 120_000.0),
            0.0
        );
    }
}
