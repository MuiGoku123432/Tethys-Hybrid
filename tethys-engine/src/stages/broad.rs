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
use crate::stages::relief::{self, ReliefInputs, ReliefParams};
use crate::stages::tectonics::features::FeatureKind;
use crate::stages::tectonics::history::{PresentFields, WorldHistory};
use crate::stages::tectonics::{WORLD_CODE_VERSION, WorldSampler, axial_components};
use crate::stages::uplift::{self, CellFrame, UpliftInputs, UpliftParams, Zones};
use crate::world::cut::{CUT_CODE_VERSION, Crop, border_taper};
use crate::{ENGINE_VERSION, grid::WindowSums};

/// Code version of the broad pass, its stage entry in the world key. It
/// changes when broad tiles or tables change for the same inputs.
pub const BROAD_CODE_VERSION: u32 = 2;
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
];

/// The resolved parameters of the stages the broad pass runs, with their
/// canonical bytes (crust, uplift and relief sections, in that order).
#[derive(Debug, Clone)]
pub struct BroadParams {
    pub crust: CrustParams,
    pub uplift: UpliftParams,
    pub relief: ReliefParams,
    pub bytes: Vec<u8>,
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
    /// Half-width of each uplift band in metres, by `zone_slot`.
    pub band_widths_m: Vec<f64>,
    /// Smoothing width of each belt's oldest land cell in metres, by event id.
    pub oldest_widths_m: Vec<f64>,
}

/// Runs the broad pass of `world` from its history `h` and crop.
pub fn broad_pass(
    world: &WorldSpec,
    h: &WorldHistory,
    crop: &Crop,
    p: &BroadParams,
) -> Result<Broad, EngineError> {
    broad_pass_tiled(world, h, crop, p, mapfile::TILE_CELLS as usize)
}

/// `broad_pass` with uplift and relief run on tiles of `tile_cells` (the
/// stored tile size in production); `usize::MAX` runs them once over the
/// whole grid, which the tiles must match bit for bit.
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

    // The coarse flexure, solved over the wrapped domain.
    let correction = crust::world_flexural_correction(
        &WorldFlexureInputs {
            continental: &h.continental_fraction,
            thickness: &present.thickness,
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

    let whole = Window::whole(cells);
    let code = sample_codes(&sampler, &at, whole);
    let codes = |field: &[u8]| code.iter().map(|&c| field[c as usize]).collect::<Vec<u8>>();
    let crust_type = codes(&h.crust_type);
    let orogeny = codes(&present.orogeny_type);
    let event: Vec<u16> = code.iter().map(|&c| present.event_id[c as usize]).collect();
    let orogeny_age = sample(&sampler, &at, whole, &present.orogeny_age);
    let wedge = sample(&sampler, &at, whole, &present.wedge_position);
    let deform_age = sample(&sampler, &at, whole, &present.deform_age);
    let taper: Vec<f32> = map_cells(whole, |x, z| {
        border_taper(world.geometry.playable_blocks, at.x(x), at.z(z)) as f32
    });

    let (mut elevation, low_cause) = {
        let boundary = codes(&h.boundary_type);
        drop(code);
        let inputs = BroadCrustInputs {
            crust_type: &crust_type,
            thickness: &sample(&sampler, &at, whole, &present.thickness),
            crust_age: &sample(&sampler, &at, whole, &h.age),
            orogeny_type: &orogeny,
            orogeny_age: &orogeny_age,
            trench_depth: &sample(&sampler, &at, whole, &present.trench_depth),
            boundary_type: &boundary,
            correction: &sample(&sampler, &at, whole, &correction),
            taper: &taper,
        };
        crust::broad_crust(&inputs, &grid, &p.crust)
    };
    let edifices = edifices(world, h, crop, &spec);
    crust::draw_edifices(&mut elevation, &grid, &edifices, &taper);
    drop(taper);

    let (zone_depth_m, band_widths_m) =
        uplift::world_zones(&orogeny, &orogeny_age, &wedge, &event, cells, mpc);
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
    let height = run_tiles(&ctx, tile_cells);
    Ok(Broad {
        spec,
        elevation,
        low_cause,
        zone_depth_m,
        height,
        band_widths_m,
        oldest_widths_m,
    })
}

/// Playable-block positions of broad cell centres along each axis.
struct Positions {
    origin: f64,
    cell: f64,
}

impl Positions {
    fn new(spec: &BroadSpec) -> Positions {
        Positions {
            origin: spec.origin as f64,
            cell: spec.cell_blocks as f64,
        }
    }

    fn x(&self, i: usize) -> f64 {
        self.origin + (i as f64 + 0.5) * self.cell
    }

    fn z(&self, j: usize) -> f64 {
        self.x(j)
    }
}

/// A rectangle of the broad grid, `x0..x1` by `z0..z1` cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Window {
    x0: usize,
    x1: usize,
    z0: usize,
    z1: usize,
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

    fn w(&self) -> usize {
        self.x1 - self.x0
    }

    fn h(&self) -> usize {
        self.z1 - self.z0
    }
}

/// `f(x, z)` at every cell of `win` (broad-grid indices), row-major, with rows
/// split across threads.
fn map_cells<T: Send>(win: Window, f: impl Fn(usize, usize) -> T + Sync) -> Vec<T> {
    crate::par::map_ranges(win.h(), |rows| {
        let mut out = Vec::with_capacity(rows.len() * win.w());
        for z in rows {
            for x in win.x0..win.x1 {
                out.push(f(x, win.z0 + z));
            }
        }
        out
    })
}

fn sample(sampler: &WorldSampler, at: &Positions, win: Window, field: &[f64]) -> Vec<f32> {
    map_cells(win, |x, z| {
        sampler.continuous(field, at.x(x), at.z(z)) as f32
    })
}

fn sample_codes(sampler: &WorldSampler, at: &Positions, win: Window) -> Vec<u32> {
    map_cells(win, |x, z| sampler.code_cell(at.x(x), at.z(z)) as u32)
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
/// broad grid, in feature id order: each drawn at its present position in the
/// playable frame (the domain position less the crop offset, wrapped to the
/// copy nearest the playable square), with a basal radius of half its
/// diameter and its summit from its size and age (`crust::edifice_summit_m`).
/// A hotspot volcano over continental crust (its coarse cell's continental
/// fraction at least one half) builds no shield: a plume under a continent
/// leaves a volcanic field, not an island.
fn edifices(world: &WorldSpec, h: &WorldHistory, crop: &Crop, spec: &BroadSpec) -> Vec<Edifice> {
    let domain = world.geometry.domain_blocks as f64;
    let playable = world.geometry.playable_blocks as f64;
    let lo = spec.origin as f64;
    let hi = lo + f64::from(spec.cells) * spec.cell_blocks as f64;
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

struct Tables<'a> {
    band_widths_m: &'a [f64],
    oldest_widths_m: &'a [f64],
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
/// grid's edge) and cropped to their cores, up to `TILE_WORKERS` at once.
fn run_tiles(ctx: &TileCtx, tile_cells: usize) -> Vec<f32> {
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
    let mut done: Vec<(usize, Vec<f32>)> = std::thread::scope(|scope| {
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
    for (t, part) in done {
        let core = cores[t];
        for (row, z) in (core.z0..core.z1).enumerate() {
            height[z * cells + core.x0..z * cells + core.x1]
                .copy_from_slice(&part[row * core.w()..(row + 1) * core.w()]);
        }
    }
    height
}

/// Uplift then relief over `core` and its margin, cropped to `core`.
fn tile_height(ctx: &TileCtx, core: Window) -> Vec<f32> {
    let cells = ctx.cells;
    let m = TILE_MARGIN_CELLS;
    let win = Window {
        x0: core.x0.saturating_sub(m),
        x1: (core.x1 + m).min(cells),
        z0: core.z0.saturating_sub(m),
        z1: (core.z1 + m).min(cells),
    };
    let (s, at, wl) = (ctx.sampler, ctx.at, ctx.whole);
    let present_sample = |field: &[f64]| -> Vec<f32> { sample(s, at, win, field) };
    let event = cut(wl.event, cells, win);
    let orogeny = cut(wl.orogeny, cells, win);
    let orogeny_age = cut(wl.orogeny_age, cells, win);
    let wedge = cut(wl.wedge, cells, win);
    let deform_age = cut(wl.deform_age, cells, win);
    let elevation = cut(wl.elevation, cells, win);
    let strain = present_sample(&ctx.present.strain);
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
    let fold_relief = {
        let pf = ctx.present;
        let (cos, sin) = (&ctx.fold_cos[..], &ctx.fold_sin[..]);
        let fold: Vec<f32> = map_cells(win, |x, z| s.axial((cos, sin), at.x(x), at.z(z)) as f32);
        let zones = Zones {
            depth: cut(wl.zone_depth_m, cells, win)
                .iter()
                .map(|&d| f64::from(d) / ctx.mpc)
                .collect(),
            half: ctx
                .tables
                .band_widths_m
                .iter()
                .map(|&w| w / ctx.mpc)
                .collect(),
            events: ctx.tables.band_widths_m.len() / 2,
        };
        let inputs = UpliftInputs {
            crust_type: &cut(wl.crust_type, cells, win),
            elevation: &elevation,
            low_cause: &cut(wl.low_cause, cells, win),
            closing: &present_sample(&pf.closing_rate),
            shear: &present_sample(&pf.shear_rate),
            edge_dist: &present_sample(&pf.plate_edge_dist),
            event: &event,
            age: &orogeny_age,
            fold: &fold,
            strain: &strain,
            wedge_position: &wedge,
            cover: &present_sample(&pf.cover_thickness),
            deform_age: &deform_age,
            belt_pos: &present_sample(&pf.belt_pos),
            belt_fill: &present_sample(&pf.belt_fill),
            orogeny: &orogeny,
        };
        let [_, _, _, fold_relief] =
            uplift::uplift_layers(&inputs, &frame, Some(zones), &ctx.p.uplift);
        fold_relief
    };
    let height = relief::relief_height(
        &ReliefInputs {
            elevation: &elevation,
            orogeny: &orogeny,
            orogeny_age: &orogeny_age,
            deform_age: &deform_age,
            wedge_position: &wedge,
            strain: &strain,
            fold_relief: &fold_relief,
            event: &event,
        },
        &frame,
        Some(ctx.tables.oldest_widths_m),
        &ctx.p.relief,
    );
    let (ox, oz) = (core.x0 - win.x0, core.z0 - win.z0);
    let mut out = Vec::with_capacity(core.w() * core.h());
    for z in 0..core.h() {
        let row = (oz + z) * win.w() + ox;
        out.extend_from_slice(&height[row..row + core.w()]);
    }
    out
}

/// The world key of a world whose tectonics ran with parameter bytes
/// `tectonics` and whose broad pass runs with `p`: the world tectonics, the
/// cut and the broad pass, each with its code version and parameters.
pub fn broad_world_key(
    world: &WorldSpec,
    world_map_bytes: &[u8],
    tectonics: &[u8],
    p: &BroadParams,
) -> [u8; 32] {
    world_key(
        world.seed,
        &world.geometry,
        world_map_bytes,
        &[
            WorldStageKey {
                name: "world_tectonics",
                code_version: WORLD_CODE_VERSION,
                params: tectonics,
            },
            WorldStageKey {
                name: "cut",
                code_version: CUT_CODE_VERSION,
                params: &[],
            },
            WorldStageKey {
                name: BROAD_STAGE,
                code_version: BROAD_CODE_VERSION,
                params: &p.bytes,
            },
        ],
    )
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
    for sidecar in [
        crop.sidecar(*key),
        table_sidecar(BAND_WIDTHS_SIDECAR, *key, &broad.band_widths_m),
        table_sidecar(OLDEST_WIDTHS_SIDECAR, *key, &broad.oldest_widths_m),
    ] {
        let path = dirs.sidecar_path(&sidecar.name, key);
        let file_hash = write_sidecar(&path, &sidecar)?;
        sidecars.push((sidecar.name, path, file_hash));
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
    ];
    let param_hash = *blake3::hash(&p.bytes).as_bytes();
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
